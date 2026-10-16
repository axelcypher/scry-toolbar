//! Reading the JSON lines of the programs.
//!
//! Both programs print one JSON object per line. The parsers take what they know and ignore the
//! rest: unknown event types, fields of other types, lines that are not JSON. Nothing in the
//! output is executed or interpreted beyond these fields.
//!
//! **Claude Code** (`--output-format stream-json --verbose --include-partial-messages`):
//! `system`/`init` (with `session_id`), `stream_event` with `content_block_delta`/`text_delta`
//! (the text as it is written), `assistant` (a complete message; used only when its text was
//! not streamed), `rate_limit_event` and finally `result` (`subtype`, `is_error`, `result`,
//! `session_id`). Messages of subagents (`parent_tool_use_id` set) are skipped.
//!
//! **Codex** (`exec --json`): `thread.started` (`thread_id`), `item.completed` with items of
//! type `agent_message` (a whole message, there are no deltas) or `error` (a warning, e.g.
//! about the configuration; not a failure), `turn.completed`, `turn.failed` and `error`.

use std::collections::HashSet;

use serde_json::Value;

/// What a line said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Parsed {
    /// The session (Claude) or thread (Codex) id.
    Session(String),
    /// More answer text.
    Delta(String),
    /// Something the user should know, the answer continues.
    Warning {
        code: Option<&'static str>,
        text: String,
    },
    /// An error the program reported; it fails the question if no answer follows.
    Error(String),
    /// The answer is complete; `text` is the program's own copy of it, if it has one.
    Done { text: Option<String> },
    /// The program reported a failed answer.
    Failed { kind: Failure, message: String },
}

/// Category of a failure the program reported.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    NotLoggedIn,
    RateLimited,
    /// The program started a tool it was not allowed: a command or a file change without
    /// `ai.codex_read_files`.
    ToolUsed,
    Other,
}

/// Classifies an error text of either program. Used only where the program gives no
/// structured reason (a status code, an error type): HTTP status codes count only as whole
/// numbers next to "status", "HTTP" or "code" (or followed by their reason phrase), and the
/// phrases are specific, so "byte 14290" or a URL with "/login" in it say nothing.
pub fn classify(text: &str) -> Failure {
    let t = text.to_lowercase();
    if let Some(kind) = statuses(&t).into_iter().find_map(status_failure) {
        return kind;
    }
    const LOGIN: &[&str] = &[
        "not logged in",
        "run /login",
        "run codex login",
        "run `codex login`",
        "invalid api key",
        "authentication_error",
        "authentication_failed",
        "authentication failed",
        "oauth token has expired",
        "token has expired",
        "could not be refreshed",
        "refresh token has expired",
        "refresh token is invalid",
        "invalid refresh token",
        "not authenticated",
        "sign in again",
        "log in again",
    ];
    const LIMIT: &[&str] = &[
        "usage limit",
        "rate limit",
        "rate_limit",
        "rate-limited",
        "hit your limit",
        "too many requests",
        "quota exceeded",
        "exceeded your quota",
        "insufficient_quota",
    ];
    if LOGIN.iter().any(|p| t.contains(p)) {
        Failure::NotLoggedIn
    } else if LIMIT.iter().any(|p| t.contains(p)) {
        Failure::RateLimited
    } else {
        Failure::Other
    }
}

/// The failure an HTTP status stands for.
fn status_failure(status: u16) -> Option<Failure> {
    match status {
        401 | 403 => Some(Failure::NotLoggedIn),
        429 => Some(Failure::RateLimited),
        _ => None,
    }
}

/// HTTP status codes a (lower-case) text names: a whole three-digit number right after "status",
/// "http" or "code" (one word may come between: "status code 429"), or right before its reason
/// phrase ("401 unauthorized", "429 too many requests").
fn statuses(t: &str) -> Vec<u16> {
    let words: Vec<&str> = t
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let code = |w: &str| -> Option<u16> {
        (w.len() == 3)
            .then(|| w.parse::<u16>().ok())
            .flatten()
            .filter(|n| (100..=599).contains(n))
    };
    let mut found: Vec<(usize, u16)> = Vec::new();
    for (i, w) in words.iter().enumerate() {
        if matches!(*w, "status" | "http" | "code") {
            let next =
                (i + 1..(i + 3).min(words.len())).find_map(|j| code(words[j]).map(|n| (j, n)));
            if let Some(hit) = next {
                found.push(hit);
            }
        } else if let Some(n) = code(w) {
            let reason = words.get(i + 1).copied();
            if matches!(
                (n, reason),
                (401, Some("unauthorized")) | (403, Some("forbidden")) | (429, Some("too"))
            ) {
                found.push((i, n));
            }
        }
    }
    // "status code 503" names the number twice.
    found.sort_by_key(|(i, _)| *i);
    found.dedup_by_key(|(i, _)| *i);
    found.into_iter().map(|(_, n)| n).collect()
}

/// A parser for one program's output.
pub trait StreamParser: Send {
    /// Reads one line (without the line break).
    fn line(&mut self, line: &str) -> Vec<Parsed>;
}

fn str_at<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(Value::as_str)
}

/// The parser for Claude Code.
#[derive(Debug, Default)]
pub struct ClaudeParser {
    /// Messages whose text arrived as deltas (their `assistant` copy is not used again).
    streamed: HashSet<String>,
    message: Option<String>,
    /// The text block the last delta belonged to (message, index).
    block: Option<(Option<String>, i64)>,
    wrote: bool,
    rejected: bool,
    /// The structured error of a message (`"error": "authentication_failed"`, …).
    error: Option<Failure>,
}

impl ClaudeParser {
    pub fn new() -> Self {
        Self::default()
    }

    /// Text of a new block is separated from the text before it by an empty line.
    fn text(&mut self, block: (Option<String>, i64), text: &str) -> Option<Parsed> {
        if text.is_empty() {
            return None;
        }
        let mut out = String::new();
        if self.wrote && self.block.as_ref() != Some(&block) {
            out.push_str("\n\n");
        }
        out.push_str(text);
        self.block = Some(block);
        self.wrote = true;
        Some(Parsed::Delta(out))
    }

    fn stream_event(&mut self, event: &Value) -> Vec<Parsed> {
        match str_at(event, "type") {
            Some("message_start") => {
                self.message = event
                    .get("message")
                    .and_then(|m| str_at(m, "id"))
                    .map(str::to_owned);
                Vec::new()
            }
            Some("content_block_delta") => {
                let delta = event.get("delta");
                if delta.and_then(|d| str_at(d, "type")) != Some("text_delta") {
                    return Vec::new();
                }
                let Some(text) = delta.and_then(|d| str_at(d, "text")) else {
                    return Vec::new();
                };
                if let Some(id) = &self.message {
                    self.streamed.insert(id.clone());
                }
                let index = event.get("index").and_then(Value::as_i64).unwrap_or(0);
                self.text((self.message.clone(), index), text)
                    .into_iter()
                    .collect()
            }
            _ => Vec::new(),
        }
    }

    fn assistant(&mut self, v: &Value) -> Vec<Parsed> {
        let Some(message) = v.get("message") else {
            return Vec::new();
        };
        // A synthetic message about a failed request names its reason.
        match str_at(v, "error") {
            Some("authentication_failed") => self.error = Some(Failure::NotLoggedIn),
            Some("rate_limit") => self.error = Some(Failure::RateLimited),
            Some(_) => self.error = self.error.or(Some(Failure::Other)),
            None => {}
        }
        let id = str_at(message, "id").map(str::to_owned);
        if id.as_ref().is_some_and(|id| self.streamed.contains(id)) {
            return Vec::new();
        }
        let Some(content) = message.get("content").and_then(Value::as_array) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for (index, block) in content.iter().enumerate() {
            if str_at(block, "type") == Some("text")
                && let Some(text) = str_at(block, "text")
            {
                let index = i64::try_from(index).unwrap_or(i64::MAX);
                out.extend(self.text((id.clone(), index), text));
            }
        }
        out
    }

    fn result(&mut self, v: &Value) -> Vec<Parsed> {
        let mut out = Vec::new();
        if let Some(id) = str_at(v, "session_id") {
            out.push(Parsed::Session(id.to_owned()));
        }
        let subtype = str_at(v, "subtype").unwrap_or("success");
        let is_error = v.get("is_error").and_then(Value::as_bool).unwrap_or(false);
        let text = str_at(v, "result").map(str::to_owned);
        if !is_error && subtype == "success" {
            out.push(Parsed::Done { text });
            return out;
        }
        let mut message = text.unwrap_or_default();
        if let Some(errors) = v.get("errors").and_then(Value::as_array) {
            for e in errors.iter().filter_map(Value::as_str) {
                if !message.is_empty() {
                    message.push_str("; ");
                }
                message.push_str(e);
            }
        }
        if message.trim().is_empty() {
            message = subtype.replace('_', " ");
        }
        // The structured reasons first: the status of the API, the error type of the message,
        // a rejected rate limit; the text only when none of them says anything.
        let status = v
            .get("api_error_status")
            .and_then(Value::as_u64)
            .and_then(|s| u16::try_from(s).ok())
            .and_then(status_failure);
        let kind = status
            .or(self.error.filter(|k| *k != Failure::Other))
            .or(self.rejected.then_some(Failure::RateLimited))
            .unwrap_or_else(|| classify(&message));
        out.push(Parsed::Failed { kind, message });
        out
    }
}

impl StreamParser for ClaudeParser {
    fn line(&mut self, line: &str) -> Vec<Parsed> {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            return Vec::new();
        };
        // Output of subagents is not part of the answer.
        if v.get("parent_tool_use_id").is_some_and(|p| !p.is_null()) {
            return Vec::new();
        }
        match str_at(&v, "type") {
            Some("system") if str_at(&v, "subtype") == Some("init") => str_at(&v, "session_id")
                .map(|s| Parsed::Session(s.to_owned()))
                .into_iter()
                .collect(),
            Some("stream_event") => v
                .get("event")
                .map(|e| self.stream_event(e))
                .unwrap_or_default(),
            Some("assistant") => self.assistant(&v),
            Some("rate_limit_event") => {
                let status = v.get("rate_limit_info").and_then(|i| str_at(i, "status"));
                match status {
                    Some("rejected") => {
                        self.rejected = true;
                        Vec::new()
                    }
                    Some("allowed_warning") => vec![Parsed::Warning {
                        code: Some("rate-limit-near"),
                        text: "the usage limit is nearly reached".to_owned(),
                    }],
                    _ => Vec::new(),
                }
            }
            Some("result") => self.result(&v),
            _ => Vec::new(),
        }
    }
}

/// The Codex items an answer consists of: text, reasoning, web searches, its plan and warnings.
/// Every other item (a command, a file change, an MCP tool, a sub-agent, a kind a newer Codex
/// adds) fails the question, and Scry ends the program at once: the switches in
/// [`crate::args`] are not a guarantee (`unified_exec` stays on in Codex 0.160.1).
const CODEX_ANSWER_ITEMS: [&str; 5] = [
    "agent_message",
    "reasoning",
    "web_search",
    "todo_list",
    "error",
];
/// With `ai.codex_read_files`, commands are allowed as well (in the read-only sandbox).
const CODEX_FILE_ITEMS: [&str; 1] = ["command_execution"];

/// The parser for Codex.
#[derive(Debug, Default)]
pub struct CodexParser {
    wrote: bool,
    /// Commands are allowed (`ai.codex_read_files`).
    file_access: bool,
}

impl CodexParser {
    /// A parser for a run without file access: any item but an answer's fails the question.
    pub fn new() -> Self {
        Self::default()
    }

    /// A parser for a run with or without file access (`ai.codex_read_files`).
    pub fn with_file_access(file_access: bool) -> Self {
        Self {
            file_access,
            ..Self::default()
        }
    }

    fn forbidden(&self, item: &Value) -> Option<Parsed> {
        let kind = str_at(item, "type").unwrap_or("(none)");
        let allowed = CODEX_ANSWER_ITEMS.contains(&kind)
            || (self.file_access && CODEX_FILE_ITEMS.contains(&kind));
        (!allowed).then(|| Parsed::Failed {
            kind: Failure::ToolUsed,
            message: if self.file_access {
                format!("Codex started a {kind} item, which Scry does not allow")
            } else {
                format!("Codex started a {kind} item although it has no file access")
            },
        })
    }
}

impl StreamParser for CodexParser {
    fn line(&mut self, line: &str) -> Vec<Parsed> {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            return Vec::new();
        };
        match str_at(&v, "type") {
            Some("thread.started") => str_at(&v, "thread_id")
                .map(|s| Parsed::Session(s.to_owned()))
                .into_iter()
                .collect(),
            Some("item.started") => v
                .get("item")
                .and_then(|item| self.forbidden(item))
                .into_iter()
                .collect(),
            Some("item.completed") => {
                let Some(item) = v.get("item") else {
                    return Vec::new();
                };
                if let Some(stop) = self.forbidden(item) {
                    return vec![stop];
                }
                match str_at(item, "type") {
                    Some("agent_message") => {
                        let Some(text) = str_at(item, "text").filter(|t| !t.is_empty()) else {
                            return Vec::new();
                        };
                        let mut out = String::new();
                        if self.wrote {
                            out.push_str("\n\n");
                        }
                        out.push_str(text);
                        self.wrote = true;
                        vec![Parsed::Delta(out)]
                    }
                    // Warnings such as an unrecognised setting in config.toml.
                    Some("error") => str_at(item, "message")
                        .map(|m| Parsed::Warning {
                            code: None,
                            text: m.to_owned(),
                        })
                        .into_iter()
                        .collect(),
                    _ => Vec::new(),
                }
            }
            Some("turn.completed") => vec![Parsed::Done { text: None }],
            Some("turn.failed") => {
                let message = v
                    .get("error")
                    .and_then(|e| str_at(e, "message"))
                    .unwrap_or("the turn failed")
                    .to_owned();
                vec![Parsed::Failed {
                    kind: classify(&message),
                    message,
                }]
            }
            Some("error") => str_at(&v, "message")
                .map(|m| Parsed::Error(m.to_owned()))
                .into_iter()
                .collect(),
            _ => Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed(p: &mut dyn StreamParser, lines: &[&str]) -> Vec<Parsed> {
        lines.iter().flat_map(|l| p.line(l)).collect()
    }

    #[test]
    fn classification() {
        assert_eq!(
            classify("Not logged in · Please run /login"),
            Failure::NotLoggedIn
        );
        assert_eq!(
            classify("Invalid API key · Please run /login"),
            Failure::NotLoggedIn
        );
        assert_eq!(
            classify("You've hit your limit · resets 3pm"),
            Failure::RateLimited
        );
        assert_eq!(
            classify("unexpected status 429 Too Many Requests"),
            Failure::RateLimited
        );
        assert_eq!(classify("model overloaded"), Failure::Other);
        assert_eq!(
            classify(
                "unexpected status 401 Unauthorized: Your access token could not be refreshed"
            ),
            Failure::NotLoggedIn
        );
        assert_eq!(classify("HTTP 403 Forbidden"), Failure::NotLoggedIn);
        assert_eq!(classify("error code: 429"), Failure::RateLimited);
        assert_eq!(classify("status code 429"), Failure::RateLimited);
        assert_eq!(classify("You exceeded your quota"), Failure::RateLimited);
    }

    #[test]
    fn numbers_and_words_inside_other_text_do_not_classify() {
        for other in [
            "failed to parse the response at byte 14290",
            "line 401 of the response is broken",
            "4290 tokens left; 1429 used",
            "see https://example.internal/login for details",
            "GET /api/v1/login?next=/x returned an unexpected body",
            "unauthorized_client is not a known value",
            "stream ended at offset 403",
            "the recursion limit reached 50",
            "status: ok (took 429 ms)",
        ] {
            assert_eq!(classify(other), Failure::Other, "{other}");
        }
        assert_eq!(statuses("status 200, then status code 503"), [200, 503]);
    }

    #[test]
    fn claude_structured_reasons_come_before_the_text() {
        // The type of the synthetic message decides, whatever the text says.
        let mut p = ClaudeParser::new();
        let out = feed(
            &mut p,
            &[
                r#"{"type":"assistant","message":{"id":"m","content":[{"type":"text","text":"Request failed"}]},"error":"authentication_failed"}"#,
                r#"{"type":"result","subtype":"success","is_error":true,"result":"Request failed at byte 4290"}"#,
            ],
        );
        assert!(matches!(
            out.last(),
            Some(Parsed::Failed {
                kind: Failure::NotLoggedIn,
                ..
            })
        ));
        // The status of the API comes first of all.
        let mut p = ClaudeParser::new();
        let out = feed(
            &mut p,
            &[
                r#"{"type":"assistant","message":{"id":"m","content":[]},"error":"authentication_failed"}"#,
                r#"{"type":"result","subtype":"success","is_error":true,"result":"x","api_error_status":429}"#,
            ],
        );
        assert!(matches!(
            out.last(),
            Some(Parsed::Failed {
                kind: Failure::RateLimited,
                ..
            })
        ));
        // A server error with a number in its text stays a plain failure.
        let mut p = ClaudeParser::new();
        let out = feed(
            &mut p,
            &[
                r#"{"type":"assistant","message":{"id":"m","content":[]},"error":"server_error"}"#,
                r#"{"type":"result","subtype":"success","is_error":true,"result":"API Error: 14290 bytes","api_error_status":500}"#,
            ],
        );
        assert!(matches!(
            out.last(),
            Some(Parsed::Failed {
                kind: Failure::Other,
                ..
            })
        ));
    }

    #[test]
    fn claude_assistant_messages_count_only_when_not_streamed() {
        let mut p = ClaudeParser::new();
        let out = feed(
            &mut p,
            &[
                r#"{"type":"assistant","message":{"id":"m1","content":[{"type":"text","text":"Hi"},{"type":"tool_use","name":"WebSearch"},{"type":"text","text":"there"}]}}"#,
                r#"{"type":"assistant","message":{"id":"m2","content":"not a list"}}"#,
                r#"{"type":"assistant"}"#,
            ],
        );
        assert_eq!(
            out,
            [
                Parsed::Delta("Hi".into()),
                Parsed::Delta("\n\nthere".into())
            ]
        );
    }

    #[test]
    fn claude_subagents_and_other_deltas_are_skipped() {
        let mut p = ClaudeParser::new();
        let out = feed(
            &mut p,
            &[
                r#"{"type":"stream_event","parent_tool_use_id":"t1","event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"sub"}}}"#,
                r#"{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"input_json_delta","partial_json":"{"}}}"#,
                r#"{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"thinking_delta","thinking":"hmm"}}}"#,
                r#"{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":""}}}"#,
            ],
        );
        assert!(out.is_empty(), "{out:?}");
    }

    #[test]
    fn claude_errors_are_classified() {
        let mut p = ClaudeParser::new();
        let out = feed(
            &mut p,
            &[
                r#"{"type":"result","subtype":"success","is_error":true,"result":"Not logged in · Please run /login","session_id":"s1"}"#,
            ],
        );
        assert_eq!(out[0], Parsed::Session("s1".into()));
        assert!(matches!(
            &out[1],
            Parsed::Failed {
                kind: Failure::NotLoggedIn,
                ..
            }
        ));

        let mut p = ClaudeParser::new();
        let out = feed(
            &mut p,
            &[
                r#"{"type":"rate_limit_event","rate_limit_info":{"status":"rejected"}}"#,
                r#"{"type":"result","subtype":"error_during_execution","is_error":true,"errors":["request failed"]}"#,
            ],
        );
        assert_eq!(
            out,
            [Parsed::Failed {
                kind: Failure::RateLimited,
                message: "request failed".into()
            }]
        );

        let mut p = ClaudeParser::new();
        let out = feed(
            &mut p,
            &[
                r#"{"type":"result","subtype":"error_max_turns","is_error":true,"api_error_status":null}"#,
            ],
        );
        assert_eq!(
            out,
            [Parsed::Failed {
                kind: Failure::Other,
                message: "error max turns".into()
            }]
        );
        let mut p = ClaudeParser::new();
        let out = feed(
            &mut p,
            &[
                r#"{"type":"result","subtype":"success","is_error":true,"result":"API Error","api_error_status":429}"#,
            ],
        );
        assert!(matches!(
            &out[0],
            Parsed::Failed {
                kind: Failure::RateLimited,
                ..
            }
        ));
        let mut p = ClaudeParser::new();
        let out = feed(
            &mut p,
            &[r#"{"type":"rate_limit_event","rate_limit_info":{"status":"allowed_warning"}}"#],
        );
        assert!(matches!(
            &out[0],
            Parsed::Warning {
                code: Some("rate-limit-near"),
                ..
            }
        ));
    }

    #[test]
    fn codex_events() {
        // With file access a command item is skipped; without it fails the question (see
        // `codex_without_file_access_fails_at_a_command_or_file_change`).
        let mut p = CodexParser::with_file_access(true);
        let out = feed(
            &mut p,
            &[
                r#"{"type":"turn.failed","error":{"message":"You've hit your usage limit."}}"#,
                r#"{"type":"turn.failed"}"#,
                r#"{"type":"error","message":"stream disconnected"}"#,
                r#"{"type":"item.completed","item":{"type":"command_execution","command":"ls"}}"#,
                r#"{"type":"item.completed","item":{"type":"agent_message","text":""}}"#,
                r#"{"type":"item.completed"}"#,
            ],
        );
        assert_eq!(
            out,
            [
                Parsed::Failed {
                    kind: Failure::RateLimited,
                    message: "You've hit your usage limit.".into()
                },
                Parsed::Failed {
                    kind: Failure::Other,
                    message: "the turn failed".into()
                },
                Parsed::Error("stream disconnected".into()),
            ]
        );
    }

    #[test]
    fn codex_items_other_than_an_answer_fail_the_question() {
        let item = |kind: &str| {
            format!(r#"{{"type":"item.started","item":{{"id":"item_0","type":"{kind}"}}}}"#)
        };
        let fails = |p: &mut CodexParser, line: &str| {
            matches!(
                p.line(line).as_slice(),
                [Parsed::Failed {
                    kind: Failure::ToolUsed,
                    ..
                }]
            )
        };
        // A sub-agent, an MCP tool, a file change and a kind a newer Codex may add fail always.
        for kind in [
            "collab_tool_call",
            "mcp_tool_call",
            "file_change",
            "brand_new_tool",
        ] {
            assert!(fails(&mut CodexParser::new(), &item(kind)), "{kind}");
            assert!(
                fails(&mut CodexParser::with_file_access(true), &item(kind)),
                "{kind}"
            );
        }
        // A command only with file access.
        assert!(fails(&mut CodexParser::new(), &item("command_execution")));
        assert!(
            CodexParser::with_file_access(true)
                .line(&item("command_execution"))
                .is_empty()
        );
        // An item without a type is no answer either.
        assert!(fails(
            &mut CodexParser::new(),
            r#"{"type":"item.completed","item":{"id":"x"}}"#
        ));
        // The parts of an answer pass.
        for kind in [
            "agent_message",
            "reasoning",
            "web_search",
            "todo_list",
            "error",
        ] {
            assert!(!fails(&mut CodexParser::new(), &item(kind)), "{kind}");
        }
    }
}

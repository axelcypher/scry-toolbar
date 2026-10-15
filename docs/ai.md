# AI tools: Claude Code and Codex

Scry can ask [Claude Code](https://docs.anthropic.com/en/docs/claude-code) and
[Codex](https://github.com/openai/codex) from the launcher. It does so only through their
official command line programs (`claude.exe`, `codex.exe`), signed in with **your own login**.
Scry never reads, copies or stores their credentials, never passes credentials to them, and has
no API keys of its own.

Every question uses your subscription or account with the provider. Whether the provider's terms
allow using its command line program this way is for you to check.

## Asking

| Input | Asks |
|---|---|
| `cc <question>` | Claude Code |
| `cx <question>` | Codex |
| `ai <question>` | the default program (`ai.default_tool`; the other one when it is switched off) |

Typing sends nothing: the result row only says "Ask Claude Code: …". **Enter** sends the
question and opens the answer view:

* The answer streams in (Claude Code word by word, Codex message by message) and is shown as
  Markdown, sanitised like the preview: no HTML, no scripts, no images; links are shown as text
  with their address as tooltip and open nothing.
* A spinner shows that the program is working. **Esc** cancels a running answer (the program
  and everything it started are ended); a second **Esc** goes back to the search, with the
  question still in the box.
* The box below the answer takes a **follow-up question** (Enter). It continues the same
  session of the program (see below).
* **Ctrl+C** copies the last answer (when no text is selected), **Ctrl+Shift+C** the whole
  conversation as Markdown, **Ctrl+T** opens the conversation in a terminal, **Ctrl+N** starts a
  new question with the same program. The buttons at the bottom do the same.
* Hiding the launcher does not stop an answer: it keeps running and is shown when the launcher
  opens again. A finished answer is shown again too, until the launcher resets its search (after
  a minute).

One question runs per program: a new question to the same program cancels the one before.
Results of the AI keywords are not remembered as recently used, do not rank, and are not written
to the audit log (asking changes no system).

## What is sent, and where the programs run

* Sent is only what you type: the question and the follow-ups. With `keep_sessions = false`, a
  follow-up also carries the earlier questions and answers of the conversation (the newest ones,
  shortened), because the program kept no session.
* The program runs in a neutral, empty folder, `%LOCALAPPDATA%\Scry\ai`
  (or `ai.working_dir`), with your environment. Scry starts it directly, without `cmd.exe` or
  PowerShell, with the question as one argument after `--`, and with stdin closed.
* Nothing of the conversation is written to disk by Scry. Conversations live in memory (the last
  eight) and are gone when Scry quits. Scry's log records only lengths, durations, exit codes and
  error codes, never a question or an answer. The programs themselves keep their sessions in
  their own folders (see below).

## Tool policy

The programs may answer, not act.

**Claude Code** runs as

```text
claude -p --output-format stream-json --verbose --include-partial-messages
       --tools WebSearch --allowedTools WebSearch
       --disallowedTools Bash,PowerShell,Edit,Write,MultiEdit,NotebookEdit,Task
       --strict-mcp-config [--model <model>] [--resume <session>] [--no-session-persistence]
       -- <question>
```

* `--tools WebSearch` leaves web search as the only built-in tool: no shell, no reading or
  writing files.
* `--allowedTools WebSearch` lets web search run without a permission prompt (print mode cannot
  ask).
* `--disallowedTools …` denies the tools that run commands or change files, should `--tools` be
  ignored.
* `--strict-mcp-config` without `--mcp-config` loads none of your MCP servers, whose tools may
  control other systems.

**Codex** runs as

```text
codex exec --json --skip-git-repo-check --ignore-user-config --sandbox read-only -C <folder>
           -c approval_policy="never" -c features.<name>=false … [-m <model>] [--ephemeral]
           -- <question>
codex exec resume --json --skip-git-repo-check --ignore-user-config -c sandbox_mode="read-only"
           -c approval_policy="never" -c features.<name>=false … <thread> -- <question>
```

* Commands the agent runs stay in the **read-only sandbox**: they can read what you can read, but
  not change files or reach the network. `approval_policy="never"` makes anything that would need
  an approval fail instead of waiting.
* `--ignore-user-config` leaves out `~/.codex/config.toml` (MCP servers, profiles, …); your
  login is still used.
* `features.apps`, `browser_use`, `browser_use_external`, `computer_use`, `in_app_browser` and
  `in_app_local_automation` are switched off. A feature name a Codex version does not know is
  ignored; Codex may say so, which appears as a warning under the answer.
* `exec resume` has no `--sandbox` or `-C` option; the sandbox is set through
  `sandbox_mode`, the folder is the working folder of the process.

## Sessions and "Open in terminal"

With `keep_sessions = true` (the default) the programs keep their sessions as they always do
(Claude Code under `%USERPROFILE%\.claude\projects\`, Codex under `%USERPROFILE%\.codex\sessions\`;
Scry does not read those folders). A follow-up passes the session id the program reported
(`--resume <id>`, `exec resume <id>`), and **Open in terminal** continues the conversation
interactively in a new console window:

* in Windows Terminal (`wt.exe -d <folder> <program> …`) when it is installed, otherwise in a new
  console window of the program itself;
* Claude Code: `claude.exe --resume <session>`, Codex: `codex.exe resume <thread>`, both in the
  same working folder (Claude Code finds its sessions by folder). Your own settings, tools and
  permissions apply there: it is your normal interactive program.

Session ids are used only when they consist of letters, digits, `-` and `_`. The command line is
built by the backend from the conversation; the user interface only names the conversation.

With `keep_sessions = false`, Claude Code gets `--no-session-persistence` and Codex `--ephemeral`;
follow-ups send the earlier exchange along, and "Open in terminal" is not offered.

## Limits

| Limit | Value |
|---|---|
| Time per answer | `ai.timeout` (5 minutes; 10 s – 60 min); then the program is ended |
| Question (with the earlier exchange) | 24 000 characters (a Windows command line holds 32 767) |
| Answer | 1 million characters; the rest is left out with a warning |
| One line of output | 4 MB; a longer line is skipped with a warning |
| All output of one answer | 64 MB; beyond, the program is ended |
| Conversations kept | 8, each with up to 50 questions |

When a question is cancelled, times out or ends, Scry ends the program and every process it
started (a Windows job object with "kill on close"); processes do not survive Scry either.

## Finding the programs

Set `ai.claude.path` / `ai.codex.path` (Settings → AI → "Browse …"), or leave them empty to look
on `PATH`:

* Claude Code: `claude.exe` (the native build, e.g. from WinGet or `claude install`).
* Codex: `codex.exe` on `PATH`; with an npm installation (`npm i -g @openai/codex`), `PATH` holds
  only the scripts `codex.cmd` and `codex.ps1`, and Scry uses the native program inside the npm
  package next to them (`node_modules\@openai\codex\node_modules\@openai\codex-win32-x64\vendor\
  x86_64-pc-windows-msvc\bin\codex.exe`, arm64 accordingly).

Scry never starts `.cmd`, `.bat` or `.ps1` files: they run through a shell that would interpret
characters of the question (`&`, `|`, `%`). If only such a script is found, the launcher says so
with a hint. The settings page "AI" shows for each program whether it was found, where, and its
version (it runs `--version`, nothing else).

## Troubleshooting

| Message | What to do |
|---|---|
| … is not signed in | Run `claude` once in a terminal and sign in (`/login`), or `codex login`. Scry does not sign in for you. |
| The usage limit is reached | Wait for the limit to reset (the program's own message says when). |
| … was not found | Install the program or set its path under Settings → AI. |
| Only a script was found | Install the native build, or set the path of the `.exe`. |
| No answer within the time limit | Raise `ai.timeout`, or ask a shorter question. |
| … ended with an error | The program's own error output is shown below the message. |
| A warning about an unrecognised setting (Codex) | Comes from Codex's own configuration check; the answer is not affected. |

## Configuration

See [`[ai]`](configuration.md#ai) and the settings page "AI".

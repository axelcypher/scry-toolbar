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
  Markdown, sanitised like the preview. Answers are text from outside (the programs read web
  pages), so what is shown loads nothing and navigates nowhere:
  * only text elements of HTML (paragraphs, headings, lists, tables, code, quotes, emphasis);
    no SVG, no MathML, no scripts, styles, frames, forms or media;
  * no attribute that loads or acts (`href`, `src`, `srcset`, `background`, `poster`, `ping`,
    `style`, `formaction`, `xlink:href`, event handlers, …);
  * an image is shown as its alt text and not loaded;
  * a link is shown as text with its address as tooltip; it opens nothing. Addresses open only
    through the actions of results, in your default browser.

  Behind the filter, the launcher's content security policy loads no image from the network
  (`img-src` allows only Scry's own pages, `data:` and Scry's icon protocol), and a navigation
  guard cancels every navigation of a Scry window away from Scry's own pages.
* A spinner shows that the program is working; it stops with the program's final event (the
  program is given a few seconds to exit in the background). **Esc** cancels a running answer
  (the program and everything it started are ended); a second **Esc** goes back to the search,
  with the question still in the box.
* The box below the answer takes a **follow-up question** (Enter). It continues the same
  session of the program (see below). If Scry refuses a follow-up (longer than the limit, the
  program switched off meanwhile, 50 questions reached), it is taken back: the reason is shown
  above the box and the text stays in it.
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
  shortened), because the program kept no session. Only if you allow Codex to read files
  (`ai.codex_read_files`, off by default) does Codex also send the files it reads (see below).
* Without `ai.working_dir`, the programs run in an empty folder of Scry's own,
  `%LOCALAPPDATA%\Scry\ai`. A folder of your own (`ai.working_dir`) is not empty: project files
  of the programs in it (such as `AGENTS.md`, `.codex\` or `.claude\`) may apply to the
  questions. A conversation keeps the folder of its first question: follow-ups and "Open in
  terminal" stay in it even if `ai.working_dir` changes meanwhile (the programs find their
  sessions by folder).
* Scry starts the program directly, without `cmd.exe` or PowerShell, with the question as one
  argument after `--`, with stdin closed and with your environment.
* Nothing of the conversation is written to disk by Scry. Conversations live in memory (the last
  eight) and are gone when Scry quits. Scry's log records only lengths, durations, exit codes and
  error codes, never a question or an answer. The programs themselves keep their sessions in
  their own folders (see below).

## Tool policy

The programs may answer, not act, and by default neither of them reads a file of yours.

**Claude Code** runs as

```text
claude -p --output-format stream-json --verbose --include-partial-messages
       --tools WebSearch --allowedTools WebSearch
       --disallowedTools Bash,PowerShell,REPL,Edit,Write,MultiEdit,NotebookEdit,Read,Glob,Grep,WebFetch,Task,Agent
       --strict-mcp-config --no-chrome --safe-mode
       [--no-session-persistence] [--model <model>] [--resume <session>] -- <question>
```

* `--tools WebSearch` leaves web search as the only built-in tool: no shell, no reading or
  writing files.
* `--allowedTools WebSearch` lets web search run without a permission prompt (print mode cannot
  ask).
* `--disallowedTools …` denies the tools that run commands or code, read or change files, fetch
  pages or start agents, should `--tools` ever be ignored.
* `--strict-mcp-config` without `--mcp-config` loads none of your MCP servers, whose tools may
  control other systems.
* `--no-chrome` keeps the browser integration off, whatever your settings say.
* `--safe-mode` starts without your customisations: hooks (shell commands your settings run on
  events, which would see the question), plugins, skills, `CLAUDE.md`, custom agents and
  commands, output styles. By the program's help, sign-in, model selection, built-in tools and
  permissions work normally in safe mode, and policy settings of an administrator still apply.

  Why safe mode and not the alternatives: `--setting-sources` and `--restricted` leave out your
  settings files as a whole, and with them settings your sign-in may depend on (for example an
  `apiKeyHelper` or environment variables for a gateway). `--bare` reads no OAuth login at all.
  Safe mode is the only option that keeps your hooks and plugins out while, by its own
  description, leaving the login alone. Whether a login that depends on such settings really
  keeps working in safe mode can only be seen in a real run; if it does not, sign-in fails with
  the usual "not signed in" message and nothing else happens.

**Codex** runs as

```text
codex exec --json --skip-git-repo-check --ignore-user-config --ignore-rules
           --sandbox read-only -C <folder> -c approval_policy="never" -c features.<name>=false …
           [--ephemeral] [-m <model>] -- <question>
codex exec resume --json --skip-git-repo-check --ignore-user-config --ignore-rules
           -c sandbox_mode="read-only" -c approval_policy="never" -c features.<name>=false …
           [--ephemeral] [-m <model>] <thread> -- <question>
```

* `--ignore-user-config` leaves out `~/.codex/config.toml` (MCP servers, profiles, …); your
  login is still used. A local check with codex-cli 0.160.1 (a temporary `CODEX_HOME` with an
  unknown key in its `config.toml`, no question sent) confirms it: with the option,
  `--strict-config` no longer rejects the file, because it is not loaded.
* `--ignore-rules` leaves out your and your projects' execution policy rules (`.rules` files),
  which could allow commands without asking.
* `approval_policy="never"` makes anything that would need an approval fail instead of waiting.
* Always switched off (`-c features.<name>=false`): `apps`, `browser_use`,
  `browser_use_external`, `computer_use`, `in_app_browser`, `in_app_local_automation` (they act
  outside the sandbox), `hooks` (your hooks run commands), `memories` (Codex would keep notes
  across sessions, also with `--ephemeral`), `shell_snapshot` (it runs your shell profile),
  `multi_agent` (sub-agents), `daemon_auto_start` (the turn would run in a background app server
  outside Scry's job object), `plugins`, `remote_plugin`, `plugin_sharing`,
  `skill_mcp_dependency_install` (they bring tools and MCP servers) and `code_mode_host`.
  `codex features list` with the same overrides shows all of them as off (codex-cli 0.160.1).
* **No file access by default:** `shell_tool`, `unified_exec` and `view_image` are switched off
  as well, so that Codex answers like Claude Code, from its own knowledge and its web search.
  This is not proven: `codex features list` with the same overrides shows `shell_tool`,
  `view_image`, `hooks`, `memories` and the other features as off, but `unified_exec`, the newer
  form of the shell, stays listed as on in 0.160.1 whatever the override says, and the bundled
  models use it as their shell. Whether `shell_tool = false` removes the command tool anyway
  only a real run shows.
* **The safety net** is an allow list: an answer consists of `agent_message`, `reasoning`,
  `web_search`, `todo_list` and `error` items. Any other item — a command
  (`command_execution`), a file change, an MCP tool call, a sub-agent (`collab_tool_call`), a
  kind a newer Codex adds — fails the question with `tool-used`, and Scry ends Codex and
  everything it started at once (already at `item.started`); with `ai.codex_read_files`, commands
  are allowed, the rest still is not. What Codex wrote before stays visible, marked as failed.
  A command that already ran may have read something; Codex sends that to the provider only with
  its next request, which ending it should prevent — this is unchecked against a real run. The
  conversation then forgets Codex's session: a follow-up starts a new one with only the
  completed exchanges, and "Open in terminal" is not offered for it.
* With **`ai.codex_read_files = true`** Codex gets its shell back, inside the **read-only
  sandbox**: its commands cannot change files or reach the network, but **they can read any file
  your account can read, including keys (`~/.ssh`), browser profiles and other programs'
  credential files, and Codex sends what it reads to the provider**. Allow it only if you want
  Codex to look at files, and keep in mind that a web page it finds can ask it to read others.
* A feature name a Codex version does not know is ignored; Codex may say so, which appears as a
  warning under the answer.
* `exec resume` has no `--sandbox` or `-C` option; the sandbox is set through
  `sandbox_mode`, the folder is the working folder of the process (the conversation's folder).

## Sessions and "Open in terminal"

With `keep_sessions = true` (the default) the programs keep their sessions as they always do
(Claude Code under `%USERPROFILE%\.claude\projects\`, Codex under `%USERPROFILE%\.codex\sessions\`;
Scry does not read those folders). A follow-up passes the session id the program reported
(`--resume <id>`, `exec resume <id>`), and **Open in terminal** continues the conversation
interactively in a new console window:

* in Windows Terminal (`wt.exe -d <folder> <program> …`) when it is installed, otherwise in a new
  console window of the program itself;
* Claude Code: `claude.exe --resume <session>`, Codex: `codex.exe resume <thread>`, both in the
  folder of the conversation (Claude Code finds its sessions by folder). Your own settings,
  tools and permissions apply there: it is your normal interactive program.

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

The program is started suspended and runs only once it is in a Windows job object with "kill
on close", so nothing it starts escapes the job. When a question is cancelled, times out or
ends, Scry ends the program and every process it started; processes do not survive Scry either.
If the program cannot be put into a job object, it is ended before it ran and the question fails
("cannot run the program in a job object"). Once the program has exited, output is read for
one more second; a helper it left behind that keeps the output open does not hold up the
answer (it is ended with the job).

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

## Error messages

Scry tells "not signed in" and "usage limit" apart from other errors by what the programs report
in structured form first: the API status of Claude Code's result (`api_error_status`), the
error type of its messages (`authentication_failed`, `rate_limit`) and a rejected rate limit
event. Only without these does it look at the text, for specific phrases ("not logged in",
"run /login", "usage limit", …) and HTTP status codes that stand as whole numbers next to
"status", "HTTP" or "code" ("unexpected status 429"); a number such as "byte 14290" or an
address with `/login` in it says nothing.

| Code | Meaning |
|---|---|
| `not-found`, `script-only` | The program is not installed, or only its npm script was found (Scry starts no scripts). |
| `not-logged-in` | Sign in once in a terminal (`claude`, `codex login`). |
| `rate-limited` | The usage limit of your subscription is reached. |
| `tool-used` | Codex started a command, a file change or another tool it is not allowed; Scry ended it at once (see [tool policy](#tool-policy)). |
| `timeout` | No answer within `ai.timeout`; the program was ended. |
| `failed`, `exit-code`, `bad-output` | The program reported an error, ended with one, or printed something Scry does not understand; the detail says what. |

## Troubleshooting

| Message | What to do |
|---|---|
| … is not signed in | Run `claude` once in a terminal and sign in (`/login`), or `codex login`. Scry does not sign in for you. |
| The usage limit is reached | Wait for the limit to reset (the program's own message says when). |
| … was not found | Install the program or set its path under Settings → AI. |
| Only a script was found | Install the native build, or set the path of the `.exe`. |
| No answer within the time limit | Raise `ai.timeout`, or ask a shorter question. |
| … ended with an error | The program's own error output is shown below the message. |
| Could not be started (job object) | Windows refused to put the program into a job object; Scry does not run it outside one. Restart Scry; if it persists, check whether a security tool restricts job objects. |
| A warning about an unrecognised setting (Codex) | Codex's own configuration check; the answer is not affected. With `--ignore-user-config` your `config.toml` is not loaded (see above); the recorded test output that shows such a warning for `config.toml` most likely comes from a run without the option. |

## What only a real run shows

Scry's tests use a stand-in program and recorded output; these points need a real question with
your login:

* that `--tools WebSearch`, `--safe-mode` and `--no-chrome` leave Claude Code with web search
  only, without hooks, plugins or the browser integration, and that your login keeps working in
  safe mode;
* that Codex with `shell_tool=false` really offers no command and no file tool (also with the
  model-specific tools a model may bring), and still answers; that `memories=false` writes no
  notes; whether the read-only sandbox of Codex works on Windows without a one-time setup
  (with `ai.codex_read_files`);
* whether `daemon_auto_start` (left on) makes `codex exec` use an app server of yours that is
  already running, outside Scry's job object;
* that `wt.exe -d <folder> <program> --resume <id>` passes the options to the program;
* that the formats of the programs' output still match the recordings.

## Configuration

See [`[ai]`](configuration.md#ai) and the settings page "AI".

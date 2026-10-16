# scryctl

`scryctl` is Scry's command line. It comes with the installer, which puts Scry's folder on
`PATH`. Most commands ask the running `scry.exe` over its named pipe ([IPC](#ipc)); `secrets` and
`config check` work without it.

| Command | Does |
|---|---|
| `scryctl show [QUERY…]` | Shows the launcher, with `QUERY` typed in (`scryctl show px web`). |
| `scryctl settings [SECTION]` | Opens the settings window, optionally at a section (`integrations`, `secrets`, `vault`, `ai`, …). |
| `scryctl reload` | Reads `scry.toml` again; prints the notes of the reload. |
| `scryctl status` | The health of the homelab as the launcher's status line shows it, with the worst problems. |
| `scryctl status --json` | The same as JSON (counts, worst health, problems), for scripts. |
| `scryctl status --bar` | One short line for a status bar: `OK`, `2 Störungen`, `1 unbekannt`, … in Scry's language. See [Tessera bar](tessera.md). |
| `scryctl ping` | Whether Scry runs, and its version. |
| `scryctl secrets list` | Scry's entries in the Windows Credential Manager (names only). |
| `scryctl secrets set NAME` | Stores a value under `NAME` (starting with `scry/`). Typed without echo, or piped: `Get-Content token.txt \| scryctl secrets set scry/proxmox`. Refer to it in `scry.toml` as `credman:scry/proxmox`. |
| `scryctl secrets delete NAME` | Deletes one of Scry's entries. |
| `scryctl config check [FILE]` | Checks `scry.toml` (default: the file Scry reads, see [configuration](configuration.md)) and prints every diagnostic with line and key. |

Values are never printed. Like the settings window, `scryctl` writes and deletes only entries
whose name starts with `scry/`; other programs' credentials stay out of reach.

## Exit codes

| Code | Meaning |
|---|---|
| 0 | Done. `status` exits with 0 also when systems have problems: the problems are its output. |
| 1 | Failed: Scry refused the request, a reload found an invalid file, `config check` found errors, the Credential Manager failed. The reason is on stderr. |
| 2 | Wrong usage (an unknown command, a name without `scry/`). |
| 3 | Scry is not running (for this user, in this session). |

## IPC

`scry.exe` serves a named pipe `\\.\pipe\scry-<session>-<user SID>`: one per user and Windows
session, so two users on one PC (or one user in two sessions) each reach their own Scry.

* Only the user and `SYSTEM` may open it (DACL), processes below medium integrity (sandboxes)
  cannot (mandatory label), and clients on other computers are rejected.
* Scry creates the first instance of the name only. If another process took the name before,
  Scry's server does not start (logged as "IPC unavailable"), instead of sharing requests with
  that process.
* `scryctl` connects with the identification level only (Scry cannot act as the caller) and
  first checks that the server process runs as the same user at medium integrity or above.
* One JSON document per line, a request at most 64 KiB, an answer at most 1 MiB, one request
  per connection. A client has 5 s to send its request; `scryctl` waits at most 5 s for the
  answer.

Requests (`{"type": …}`): `ping`, `status`, `show` (`query`), `settings` (`section`), `reload`.
Answers: `pong` (`version`, `protocol`), `status` (the report `scryctl status --json` prints),
`ok` (`message`), `error` (`code`, `message`). The protocol version is 1; the types live in
`crates/ipc` (`scry-ipc`).

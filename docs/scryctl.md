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
| `scryctl ping` | Whether Scry runs, and its version (`Scry 0.1.0 (build 177) is running …`; without a build number for a local build). |
| `scryctl secrets list` | Scry's entries in the Windows Credential Manager (names only). |
| `scryctl secrets set NAME` | Stores a value under `NAME` (starting with `scry/`). Typed without echo in a Windows console, or piped (the first line counts): `Get-Content token.txt \| scryctl secrets set scry/proxmox`. In Windows PowerShell 5.1 set `$OutputEncoding = [Text.UTF8Encoding]::new()` first, otherwise characters beyond ASCII are lost in the pipe. A running Scry forgets values it read from Vault with the old credential. Refer to it in `scry.toml` as `credman:scry/proxmox`. |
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
  cannot open it at all, neither to write nor to read (mandatory label "no write up, no read
  up"), and clients on other computers are rejected. The server also checks each client: a
  client whose token shows another user or a lower integrity is refused with an error; a client
  with more rights than Scry (an elevated `scryctl`, `SYSTEM`) is served.
* Scry creates the first instance of the name only. If another process took the name before,
  Scry's server does not start (logged as "IPC unavailable"), instead of sharing requests with
  that process.
* `scryctl` connects with the identification level only (Scry cannot act as the caller) and
  first checks that the server process runs as the same user at medium integrity or above.
* One JSON document per line, a request at most 64 KiB, an answer at most 1 MiB, one request
  per connection. Eight requests are answered at once; up to 32 connections wait for their turn,
  more are closed at once, and nothing a client does ends the server. A connection has 5 s from
  connecting to get its turn and send its request. A client
  has 5 s to send its request; `scryctl` waits at most 5 s for the answer and tries again while
  the server closes connections it has no room for.
* An elevated Scry (started "as administrator") is not reached by an unelevated `scryctl`: the
  client cannot read the token of the server process and refuses. Scry does not need to run
  elevated.

Requests (`{"type": …}`): `ping`, `status`, `show` (`query`), `settings` (`section`), `reload`,
`secrets-changed`.
Answers: `pong` (`version`: the SemVer version, `protocol`, and `build`: the build number, absent for a local build), `status` (the report `scryctl status --json` prints),
`ok` (`message`), `error` (`code`, `message`). The protocol version is 1; the types live in
`crates/ipc` (`scry-ipc`).

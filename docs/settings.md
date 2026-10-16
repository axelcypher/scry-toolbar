# The settings window

Open it with `Ctrl+,` in the launcher, `>settings`, the tray menu or `scry.exe --settings`; it
opens centred on the monitor the launcher uses. Everything here is stored in `scry.toml`; editing
the file by hand works just as well and the window follows such changes. The window follows the
language and theme of Scry and of Windows while it is open. A tiling window manager may resize it
into a tile; let it float instead (for tessera: `float-rule exe scry.exe`).

## Saving

Changes are collected until you press **Save** (or `Ctrl+S`); **Discard** drops them. Only the
values you changed are written, so comments, line endings and the layout of the rest of the file
stay as they were (entries written inline, `services = [{ … }]`, stay inline). Before writing,
Scry checks the result: a change that adds an error is not saved, even if it fixes another one,
and the new errors are listed above the form; mistakes that were in the file before do not block
saving. Warnings of the saved configuration are listed as well. The previous file is kept as
`scry.toml.bak`. A save that would leave the file exactly as it is says so instead of "Saved":
for example when the only change is a cleared field that the file does not set (it keeps its
default either way). The window then shows the file again, so nothing is left unsaved and closing
or quitting asks no more. Clearing a field usually brings back its default; the fallback web
search is the exception: cleared, it is switched off (`fallback = ""`), and "Default "g"" next to
it brings the default back. An entry of a list of tables that Scry could not load (an
integration, a web search engine, an Obsidian vault; see Diagnostics) is not shown; edits of the
other entries land on the right ones in the file, and a change that would replace or remove the
whole list, and with it the hidden entry, is refused until the entry is fixed.

If `scry.toml` was changed elsewhere (by hand, another program) while you have unsaved changes,
a bar says so: **Reload** shows the file as it is now and drops your changes. Saving in that
state is refused, so a change made elsewhere is never overwritten.

Closing the window with unsaved changes asks first: **Save and close**, **Discard and close** or
**Cancel**. Quitting Scry (tray menu or `>quit`) asks the same in the settings window, which comes
to the front: **Save and quit**, **Discard and quit** or **Cancel**.

Problems in `scry.toml` and errors of the window's actions (credentials, Vault check, certificate)
appear in the language of the window; the few messages without a translation stay English.

## Sections

| Section | Content |
|---|---|
| General | Language, hotkey (click the field and press the combination), autostart (the only switch for it; a note appears if it is on here but Windows disabled Scry in the Task Manager, and if the entry could not be written; switched off here, the entry is removed), monitor, fullscreen behaviour, log level |
| Appearance | Theme, accent colour (empty = Windows accent), backdrop (Mica, acrylic, blur), size, animations, status line, preview |
| Search | Time limits, delay for remote systems, number of results, ranking by use, fallback web search |
| Actions | When to ask before running an action, audit log and its retention |
| Sources | Per-source settings: on/off, keyword, taking part without keyword, weight, number of results, read-only |
| Local sources | What each source found right now (Everything running or where Scry would start it, vaults with their number of notes and the ones that cannot be reached, number of applications), refreshed every few seconds. Web search engines (a list: add, edit, remove, move up and down), files (Everything path, excluded folders, text preview), applications (extra folders, hidden names), Obsidian (vault detection, more vaults, full text, excluded folders). Folders and Everything.exe can be chosen with "Browse …" in Windows' own dialog; in path lists only Enter ends an entry, so a comma can be part of a path |
| Integrations | Homelab systems, one card per instance (this phase: web applications with health check) |
| AI | Claude Code and Codex: for each, whether it was found, where and in which version (the saved settings are checked when the page opens, after saving and with "Check again"; Scry runs only `--version`), its path ("Browse …"), model and whether it is offered; default program, time limit, working folder, keeping sessions. In the Codex section: "Codex may read files" (off by default), with the warning that Codex can then read any file your account can read, including keys and other programs' credential files, and sends what it reads to the provider. A note says that Scry uses your own login of the official programs and never reads their credentials, and that every question uses your subscription. See [AI tools](ai.md) |
| Credentials | Scry's entries in the Windows Credential Manager (`scry/…`): create, replace, delete; values are never shown. Other programs' entries are neither shown nor changeable |
| Vault | Optional HashiCorp Vault for `vault:` references, with a connection check of the saved configuration (save edits first) |
| Diagnostics | Problems in `scry.toml` with line and key |
| Audit log | Actions that changed systems: time, system, result, action, outcome |
| About | Version, folders, autostart state, clear history |

## Credentials in forms

A field that needs a credential holds a reference, never the value: choose where the value is
kept and its name there.

| Source | Name | Where the value comes from |
|---|---|---|
| Windows Credential Manager (default) | e.g. `scry/proxmox` | The generic credential of that name in Windows' own credential store. **Store value…** creates it; it appears only for names that start with `scry/`, because Scry writes no other entries. The page "Credentials" lists, replaces and deletes them. |
| Environment variable | e.g. `SCRY_PROXMOX_TOKEN` (letters, digits, `_`) | A Windows environment variable of the Scry process, read at start; restart Scry after changing it. |
| HashiCorp Vault | e.g. `kv/scry/proxmox#token` | A field of a KV secret; needs the connection on the page "Vault". The Vault connection's own token and secret ID cannot come from Vault, so the field offers only the other two sources. |

A name that does not fit the source is shown as a problem at the field at once; choosing another
source does not carry over a name that does not fit it. When saving is refused, the status line
names the field ("Integrations › Home Assistant › „ha“ › Token") and the reason.

## Certificates

For an integration on `https://`, **Fetch certificate** shows the certificate the server
presents and whether Windows trusts it. For a self-signed certificate (Proxmox, OPNsense, a NAS
on its IP address), **Trust this certificate** stores its fingerprint in the entry
(`tls.fingerprint_sha256`), so exactly this certificate is accepted. A result belongs to the
address it was fetched for; after changing the address, fetch it again.

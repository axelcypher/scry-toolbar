# The settings window

Open it with `Ctrl+,` in the launcher, `>settings`, the tray menu or `scry.exe --settings`; it
opens centred on the monitor the launcher uses. Everything here is stored in `scry.toml`; editing
the file by hand works just as well and the window follows such changes. The window follows the
language and theme of Scry and of Windows while it is open. A tiling window manager may resize it
into a tile; let it float instead (for tessera: `float-rule exe scry.exe`).

The window is laid out like Castellan's PC window (Latinum Glas, sidebar apps take Castellan as
the reference): no Windows caption; the sidebar starts with Scry's mark and name (its head moves the window), the page column
with a 40 px strip that moves the window (double-click maximizes) and holds the window buttons
(44 × 36, close red under the pointer). Closing through the button asks first with unsaved
changes, like closing from the taskbar. Snap layouts on the maximize button are not offered
(Win+Z and dragging to the screen edge still work).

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
or quitting asks no more. Clearing a field brings back its default; the fallback search is chosen
from a list whose first entries are "Default (g)" and "Off" (`fallback = ""`). An entry of a list of tables that Scry could not load (an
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

## Fields

A form shows only the fields that have an effect for the entry:

- **Depending on other settings.** The Vault token appears with token sign-in, Role ID, Secret
  ID and AppRole mount with AppRole; TLS settings only for `https://` addresses; the half-life of
  frequently used results only while they are preferred. A web application's check interval,
  time limit and TLS, and the path and status codes of its check, only while the health check
  runs. On the AI page, nothing but the switch while the AI tools are off; the default program
  only while both programs are offered; a program's path and model only while it is offered;
  reading files (and its warning) only while Codex is offered. The retention of the audit log
  always applies: old entries are removed even with the log switched off.
- **Depending on the system.** The access mode (read-only) only where actions change something.
  For a search source the backend says so (`changes` in the source's description): the system
  commands, the window switcher, Scry's own commands (clear history, quit) and the integrations
  Proxmox VE, Komodo, Kubernetes, Argo CD, Home Assistant, OPNsense and UniFi. A web application
  has no keyword of its own: all of them are one source, whose keyword is set under **Sources**.
- **Advanced.** Rarely needed fields (keyword, access mode, check interval, time limit, TLS of an
  integration; namespace, cache, time limit, TLS of Vault) are folded under **Advanced**.
- **Set, but without effect.** A value in `scry.toml` that has no effect for the entry (a token
  left over with AppRole sign-in, TLS settings of an `http://` address) is listed apart with
  **Remove**, instead of being hidden or shown as if it mattered. A value equal to the default
  is not listed.

Values from a known set are chosen, not typed: the log level, the fallback search (the keywords
of the sources Scry runs and of the web search engines), Home Assistant domains; **Other
value…** allows anything else, and a value outside the set stays selectable as "own value".
The default is the first entry of such a list and is not offered a second time. A source that is
switched off is no fallback and is not offered. A list with defaults (Home Assistant domains)
shows them while it is empty, marked as defaults; the first change turns them into a list of
your own, and **Default** brings them back.

Durations are a number and a unit (milliseconds to days). A unit chosen for an empty field writes
nothing until a number is typed. The allowed range is shown next to the field (`100 ms–30 s`);
a value outside it is marked. A field whose default depends on the system (check interval and
time limit of an integration) says so instead of showing a number. Lists of numbers (the status
codes of a health check) take whole numbers only, in their range (100–599).

Values Scry finds by itself are shown under the field ("Found automatically: …") and need no
input: `Everything.exe`, the programs of Claude Code and Codex, the default accent colour while
no own colour is set (white, black in the light theme; Windows' accent colour is not used).
Integrations are added from one list ("Add an integration"); only systems with entries get a
section. Vault, like the integrations, can fetch the certificate of an `https://` address and
trust it (pinning its fingerprint).

## Sections

| Section | Content |
|---|---|
| General | Language, hotkey (click the field and press the combination), autostart (the only switch for it; a note appears if it is on here but Windows disabled Scry in the Task Manager, and if the entry could not be written; switched off here, the entry is removed), monitor, fullscreen behaviour, log level |
| Appearance | Theme, accent colour (white unless one of its own is chosen), backdrop (Mica, acrylic, blur), size, animations, status line, preview |
| Search | Time limits, delay for remote systems, number of results, ranking by use, fallback web search |
| Actions | When to ask before running an action, audit log and its retention |
| Sources | Per-source settings: on/off, keyword, taking part without keyword, weight, number of results, read-only |
| Local sources | What each source found right now (Everything running or where Scry would start it, vaults with their number of notes and the ones that cannot be reached, number of applications), refreshed every few seconds. Web search engines (a list: add, edit, remove, move up and down), files (Everything path, excluded folders, text preview), applications (extra folders, hidden names), Obsidian (vault detection, more vaults, full text, excluded folders). Folders and Everything.exe can be chosen with "Browse …" in Windows' own dialog; in path lists only Enter ends an entry, so a comma can be part of a path |
| Integrations | Homelab systems, one card per instance (this phase: web applications with health check) |
| AI | Claude Code and Codex: for each, whether it was found, where and in which version (the saved settings are checked when the page opens, after saving and with "Check again"; Scry runs only `--version`), its path ("Browse …"), model and whether it is offered; default program, time limit, working folder, keeping sessions. In the Codex section: "Codex may read files" (off by default), with the warning that Codex can then read any file your account can read, including keys and other programs' credential files, and sends what it reads to the provider. A note says that Scry uses your own login of the official programs and never reads their credentials, and that every question uses your subscription. See [AI tools](ai.md) |
| Credentials | At the top the area **Credentials**, the same in every Latinum app: "Scry needs these entries in the Windows Credential Manager. Castellan creates them from Vault when its automatic sync is on. Without Castellan you can store a value here by hand." One row per entry of Scry's app list: purpose, entry name (monospace), source in Vault `<mount>/<path>#<field>` (dimmed), state **Present** (accent) or **Missing** (warning colour) and **Store value…** (masked input; writes the generic credential with user `latinum`, UTF-16LE; only names of Scry's current app list, the backend refuses others). **Check again** reads the states again; so do opening the page and storing. Below, Scry's own entries (`scry/…`, referenced as `credman:scry/…`): create, replace, delete. Values are never shown; other programs' entries are neither shown nor changeable |
| Vault | Optional HashiCorp Vault for `vault:` references, with a connection check of the saved configuration (save edits first) |
| Updates | Quick choice of what is offered (Off, Releases, Prereleases); a status card with the installed version, the version found (highlighted) or "up to date (checked …)", what the updater is doing (with a progress bar while downloading), the last error with a link to the release page, the access line (whether a token from `latinum/github/releases` is used, never the token; without one, the `cmdkey` command), "Check now", "Install x.y.z …" and "Release page"; the check interval. "Install …", the tray entry and the notification open a confirmation with the installed and the new version and the release notes; a copy not installed with the MSI (or running elevated) gets the release page instead. See [installation](installation.md#automatic-updates) |
| Diagnostics | Problems in `scry.toml` with line and key, and what follows from the configuration: integrations that cannot be set up, `vault:` references read from Vault itself (deprecated), credential fields in conflict (entry names that differ only in case, reported at each field) and entries the app list for Castellan leaves out over its limits |
| Audit log | Actions that changed systems: time, system, result, action, outcome |
| About | Version, folders, autostart state, clear history |

## Credentials in forms

A field that needs a credential holds a reference, never the value: choose where the value is
kept and its name there. Left empty, a field with a standard reads the standard entry of the
Windows Credential Manager and shows its Vault source as placeholder: "Default:
apps/server/proxmox/api-scry#TOKEN_SECRET" (German "Standard: …"; `{name}` is replaced by the
entry's name, see [standard paths](integrations.md#standard-paths-of-the-credentials)); the
entry name with `/` appears only in the area "Credentials". Such an empty field has the source
"HashiCorp Vault", so the shown default typed in is that default. The text fields `token_id`
(Proxmox VE, Backup Server) and `username` (Synology) show their standard the same way. Once a
source is chosen, the field shows an example name for it instead.

| Source | Name | Where the value comes from |
|---|---|---|
| Windows Credential Manager (default without a standard) | e.g. `scry/proxmox` | The generic credential of that name in Windows' own credential store. **Store value…** creates it; it appears only for names that start with `scry/`, because Scry writes no other entries. The page "Credentials" lists, replaces and deletes them. A name under the rule (`apps/<path>/<FIELD>`, see [configuration](configuration.md)) counts as the Vault field `apps/<path>#<FIELD>`: the field says that Castellan creates it, and a value by hand goes in the area "Credentials". Any other name under `apps/` (for example the shown default `apps/<path>#<FIELD>`) is refused with both forms that work. |
| Environment variable | e.g. `SCRY_PROXMOX_TOKEN` (letters, digits, `_`) | A Windows environment variable of the Scry process, read at start; restart Scry after changing it. |
| HashiCorp Vault | e.g. `apps/server/proxmox/api-scry#TOKEN` | A field of a KV secret. Scry reads the Credential Manager entry named after it (`apps/server/proxmox/api-scry/TOKEN`), which Castellan fills; the entry is listed in the area "Credentials". Only while it is missing and the page "Vault" is set up does Scry read Vault itself (deprecated). The Vault connection's own token and secret ID cannot come from Vault, so the field offers only the other two sources. |

A name that does not fit the source is shown as a problem at the field at once; choosing another
source does not carry over a name that does not fit it. When saving is refused, the status line
names the field ("Integrations › Home Assistant › „ha“ › Token") and the reason.

## Certificates

For an integration on `https://`, **Fetch certificate** shows the certificate the server
presents and whether Windows trusts it. For a self-signed certificate (Proxmox, OPNsense, a NAS
on its IP address), **Trust this certificate** stores its fingerprint in the entry
(`tls.fingerprint_sha256`), so exactly this certificate is accepted. A result belongs to the
address it was fetched for; after changing the address, fetch it again.

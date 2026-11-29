# Using the launcher

Press the hotkey (`Alt+Space` by default, see [`general.hotkey`](configuration.md#general)) and
type. Results appear while you type: local ones at once, those of remote systems a moment later
(a spinner shows that something is still loading). Press the hotkey again or `Esc` to close.

The launcher opens on the monitor with the mouse cursor (`general.position`). While a game or
video runs in fullscreen, the hotkey is ignored by default (`general.fullscreen`); a maximised
window is not fullscreen. An empty launcher shows the results you used recently. Opened again
within a minute, it keeps the last search and runs it again, so states are current.

It hides when another window becomes active (`general.hide_on_blur`), except for the moment
right after it appeared, when Windows may briefly hand the focus elsewhere.

## Keys

| Key | Action |
|---|---|
| `↑` `↓`, `Ctrl+N` `Ctrl+P`, `Ctrl+J` `Ctrl+K` | Select the next / previous result |
| `PageDown` `PageUp` | Move a page |
| `Enter` | Run the default action of the selected result (held down, it runs once) |
| `Ctrl+Enter`, `Shift+Enter` | Run its second / third action, or the one its source sets for the key (Twitch); nothing happens if it has none |
| `Alt+1` … `Alt+9` | Run the default action of result 1–9 (the numbers appear while `Alt` is held) |
| `Tab` | Open the action panel of the selected result (type to filter, `Enter` to run) |
| Shortcut of an action (e.g. `Ctrl+C`) | Run that action directly (`Ctrl+C` copies selected text when there is a selection) |
| `Shift+Delete` | Remove a recently used result from the history |
| `Ctrl+I` | Show or hide the details: the preview of the selected result, and why sources failed |
| `Ctrl+R` | Search again |
| `Ctrl+,` | Open the settings |
| `Esc` | Close the action panel or a confirmation, then clear the search, then hide |

Holding a key down repeats only moving the selection (arrows, `PageDown`/`PageUp`). Everything
else happens once per press: a held `Alt+1` or action shortcut runs the action once, a held `Tab`
opens the panel once, a held `Shift+Delete` forgets one result.

The mouse works too: moving it over a row selects it, a click runs the default action and a
middle click nothing, unless the result's source sets other actions for them (Twitch: one setting
per way to open).

**The selection while results arrive.** Sources answer one after another, and a result that
ranks higher pushes the others down. A new input starts at the top, and the top stays selected
while its results come in. Only a selection you chose yourself (arrow keys, page keys, `Alt+1`…,
moving the mouse) follows its result, and so does the result of an open action panel or a
pending confirmation. A row that comes under a resting pointer (the list or the window grows
under it) is not chosen: the pointer has to move, and the first move after it entered the window,
after the launcher was shown and after new results only tells Scry where it is. While the action
panel or a confirmation is open, the mouse selects no other row; when the panel's result drops
out of the list, the panel closes.

**Recently used.** The empty launcher lists results you used recently. They are copies kept
from when you used them; before they are shown, their source may bring them up to date (Twitch
gives a channel the actions its entry sets now, so Enter does what *Enter opens* says).
*Show recently used* (settings, *Search*; `search.recent`) switches the list off.

## Keywords

A keyword limits a search to one source: `px web` searches only Proxmox for "web"; the source
appears as a chip in front of the search box. Type `?` to see every keyword, `>` for Scry's own
commands:

| Command (`>`) | |
|---|---|
| Settings | Opens the settings window |
| Reload configuration | Reads `scry.toml` again (also happens automatically when it changes) |
| Open configuration file / folder, Open logs | |
| Show audit log | Settings, section audit log |
| Clear history | Forgets recently used results and the learned ranking |
| Quit Scry | Ends the program (the tray icon menu offers the same); with unsaved settings, the settings window asks first |

## Sources

Without a keyword every source that takes part in global searches answers; a keyword limits the
search to one. Keywords, weights and taking part without keyword can be changed per source
under [`[providers.<id>]`](configuration.md#providersid).

| Source | Keyword | What it finds |
|---|---|---|
| Applications | – | Start menu programs, Store apps and shell entries (File Explorer, Control Panel) |
| Files | `f` | Files and folders through Everything |
| Obsidian | `o` | Notes of your vaults |
| Calculator | `=` | Arithmetic, functions, percentages, unit and base conversion |
| Web search | `g`, `ddg`, `gh`, `yt`, `wiki`, `maps` | A web search for the rest of the input |
| System | `sys` | Lock, sleep, restart …, Windows settings pages and tools |
| Windows | `w` | The open windows |
| PowerShell | `ps` | Runs the rest of the input as a PowerShell command in a new tab of Warp |
| Command Prompt | `cmd` | Runs the rest of the input as a cmd command in a new tab of Warp |
| Recently copied | `cb` | What Scry copied in this session |
| Status | `!` | The checks of the homelab systems: `!` alone what needs attention, `! *` all of them, `! text` the matching ones |
| Web applications | `web` | The service catalogue (`[[integrations.services]]`) |
| Homelab systems | `px`, `pbs`, `ko`, `dk`, `gl`, `k8s`, `argo` | Proxmox VE, Proxmox Backup Server, Komodo, Docker, Glances, Kubernetes, Argo CD; each instance can have its own keyword |
| Twitch | `tw` | The followed channels that are live ([Twitch](integrations.md#twitch-twitch)) |
| AI tools | `cc`, `cx`, `ai` | A question to Claude Code, Codex or the default one; sent only on Enter (see [AI tools](ai.md)) |

**Applications.** Programs from the Start menu (yours and the machine's) and the Apps folder,
with their own icons. Enter starts the program; further actions run it as administrator,
open its file location and copy its path. Uninstallers of other programs ("Uninstall …",
`unins000.exe`) and read-me files are left out, uninstaller tools are not; more folders and
exclusions are set under [`[apps]`](configuration.md#apps). The list is read in the background
at start-up, again a few seconds after something changed in the Start menu folders (a program
was installed or removed), on `>reload`, and at the next search once it is older than ten
minutes.

**Files (`f`).** File and folder search uses [Everything](https://www.voidtools.com/) by
voidtools, which must be installed and running. Searches without a keyword ask Everything from
three characters on and show up to 8 results; `f <text>` shows up to 50 and accepts Everything's
search syntax (`ext:pdf`, `*.log`, `"exact phrase"`) in Everything's order. Without the keyword
that order is kept only with a search function (`ext:`, `path:`, `size:`); otherwise the file
names must match the text, so `2*3` or `10:30` do not fill the list with files. Enter opens the
file or folder; further actions show it in Explorer and copy its path or name. The preview shows
path, size and modification date, or the beginning of small text files (`files.preview_text`;
not for files on network shares or mapped network drives, which could block). Folders listed
under `files.exclude` are left out (prefix match, case-insensitive). If Everything is not
running, `f` offers to start it in the background (the path comes from `files.everything` or
the default install folder) or opens the download page.

**Obsidian (`o`).** Notes of the vaults Obsidian knows (and those under
[`[obsidian]`](configuration.md#obsidian)), by title, alias, tag (`#idee`) and path, and with
`obsidian.full_text` by their text, with an excerpt. `o` alone lists the notes changed last.
Enter opens the note in Obsidian; further actions copy a `[[link]]`, show the file in Explorer
and copy its path. The index follows changes in the vault within a few seconds. Vaults are
looked for and read in the background, so a vault on a share that is offline does not hold up
the start: it is tried again every minute, and `o …` names it while it cannot be reached. While
the vaults are read for the first time, `o` says so.

**Calculator (`=`).** `=2*(3+4)`, `=sqrt 2`, `=15% of 80`, `=0x1F`, `=5 km in mi`,
`=100 °F in °C`, `=2 GB in MiB`. Functions of one argument work without parentheses
(`sqrt 2`, `sin pi`). Decimal marks follow the interface language: in English `1.5` and
`1,000`; in German `1,5` and `1.000`, and `1.5` as well (a dot followed by exactly three digits
groups thousands when one to three digits without a leading zero come before it: `1.000`, but
`0.125` is a decimal). Unit conversions show four decimals. Obvious results also appear without
`=`. Enter copies the result; "Copy calculation" copies `2*(3+4) = 14`.

**Web search.** `g weather berlin` searches Google. The engines and their keywords are set under
[`[web]`](configuration.md#web); an engine with `global = true` is offered at the end of every
search. When nothing matches, the fallback engine (`search.fallback`) is offered.

**System (`sys`).** Lock, sleep, hibernate (only when hibernation is enabled), sign out,
restart, shut down and empty the recycle bin, plus about 35 Windows settings pages (display,
sound, volume mixer, Bluetooth, Wi-Fi, Windows Update, installed apps, …) and classic tools such
as Task Manager, Device Manager, Services, Event Viewer and Disk Management. German and English
names as well as common synonyms ("reboot", "logoff", "standby") find an entry. Sign out,
restart, shut down and emptying the recycle bin ask for confirmation (unless
`actions.confirm = "never"`); lock and sleep do so only under `actions.confirm = "changes"`.

**Windows (`w`).** The open application windows, front to back; Enter switches to a window, the
action panel closes it (the program may ask to save first). Window results are not remembered
and not written to the audit log.

**Recently copied (`cb`).** The last 20 texts Scry copied (calculation results, paths, links), to
copy them again. They are kept in memory only, never on disk, and are gone when Scry quits or the
history is cleared. Windows' own clipboard history is `Win+V`.

**Status (`!`) and homelab systems.** `!` lists the checks of the homelab systems that need
attention (or "everything fine"), `! *` every check, `! text` searches every check; Enter opens the check in the
system's web interface. The systems themselves answer under their keywords (`px web`,
`k8s apps`, …) with their objects and actions; what each one finds, does and checks is described
in [Homelab integrations](integrations.md). Results that come from a system which stopped
answering carry the badge *stale*.

**AI tools (`cc`, `cx`, `ai`).** `cc how do I …` shows "Ask Claude Code: how do I …"; typing
sends nothing. Enter sends the question to the program, with your own login, and opens the
answer view instead of the results: the answer streams in as Markdown (text only: nothing in it
loads an image or opens a page; links show their address as tooltip), a box below takes
follow-up questions, `Ctrl+C` copies the answer, `Ctrl+Shift+C` the conversation, `Ctrl+T`
continues it in a terminal and `Ctrl+N` asks something new. A follow-up Scry refuses (too long,
the program switched off) is taken back, with the reason above the box and the text still in
it. `Esc` cancels a running answer, a second `Esc` goes back to the search. An answer keeps
running while the launcher is hidden. How the programs are started and what they may do:
[AI tools](ai.md).

Results that describe a moment (a calculation, a web search, an open window, a question to an
AI tool) are not remembered as recently used.

**PowerShell and cmd.** `ps Get-Service w*` or `cmd dir /s *.log` shows the command as one
result ("PowerShell · Warp"); Enter runs it in a new tab of [Warp](https://www.warp.dev), in
Warp's active window (Warp starts if it is not running; Warp Preview is used when only it is
installed). The output stays and the tab can be used on; it starts in Warp's folder for new
tabs. Further action: copy the command. Only with the keyword: a search without it never offers
to run anything. The keywords take the whole input, so `ps remote play` is a PowerShell
command, not a search for the app; change them under
[`[providers.<id>]`](configuration.md#providersid) (sources `powershell` and `cmd`) if that is
in the way (`>` is taken by Scry's own commands).

How it works: Scry writes a tab config into Warp's folder (`%APPDATA%\warp\Warp\data\tab_configs`,
file `scry-run-<time>-<n>.toml`, its only pane runs the command) and opens
`warp://tab_config/<name>`. It removes the file half a minute later (Warp lists every tab
config in its "+" menu; one left over because Scry ended is removed by the next run) and never
touches other tab configs. PowerShell commands run in Warp's shell as typed. cmd commands run
as `cmd.exe /d /s /c '<command>'`: in a single-quoted string PowerShell changes nothing, and cmd
gets the line as typed, with its quotes, `^`, `|`, `&` and `%VAR%`. Both assume PowerShell as
Warp's shell (the default on Windows; with PowerShell 7 and `$PSNativeCommandArgumentPassing`
set to `Standard`, quotes inside a cmd command are passed differently). A command must be a
single line of at most 4000 characters without control characters and without `{{` (Warp
would take it for a parameter of the tab config); otherwise the result says why and only
copying is offered. Without Warp's folder (Warp not installed, or never started) the launcher
says so.

Each command is a result of its own (its id is made from the command), so Enter, and a
confirmation, always apply to the command shown. Running a command changes the system: it is
hidden in read-only mode and recorded in the audit log, **with the command as typed, for the
audit retention (90 days by default)**, so a password typed into a command stays there; it is
not remembered as a recent result. It runs without asking under the default `confirm =
"dangerous"`; with `confirm = "changes"` (see [Confirmation](#confirmation)) Scry asks before
every command.

## Confirmation

Actions that change something carry a risk level. Dangerous ones (stop, reboot, delete), and with
[`actions.confirm = "changes"`](configuration.md#actions) all changing ones, ask first: a bar
appears under the results; `Enter` confirms, `Esc` cancels. A held or bouncing `Enter` does not
answer: the key has to be released and pressed again after a moment, and nothing new starts
while an action is still running. The confirmation belongs to exactly that action of that result
and expires after two minutes. Results of systems in read-only mode offer only actions that
change nothing.

## Messages

* A short message after an action appears at the bottom ("Copied", "VM 100 is starting").
* Sources that failed or did not answer in time are listed at the bottom with their name; hover,
  click or press `Ctrl+I` for the reason (e.g. "credentials were rejected").
* Screen readers announce the number of results after each search.
* A hotkey that another program already uses, and errors in the configuration, are shown under
  the search box; the configuration link opens the diagnostics in the settings.

## Preview

From a width of 900 (see [`appearance.width`](configuration.md#appearance)) the preview of the
selected result appears next to the list when `appearance.preview` is on. In a narrower window,
`Ctrl+I` shows it. The preview is no taller than the list (*Visible results* rows); a longer one,
such as a long note, scrolls inside it.

The window is as tall as its content and stays on the monitor's work area (without the
taskbar), also when it opens on another monitor: growing past its bottom edge, it moves up as
far as needed and back when it shrinks; when even the whole work area is too little, the list
and the preview, or the answer of an AI tool, get less room. Many failing sources (`Ctrl+I`)
scroll in their own area. Without Mica or acrylic support (Windows 10), the windows draw an
opaque background.

## Tray icon

Left click opens the launcher; the menu offers the settings, reload and quit, in the language of
the user interface. Starting `scry.exe`
again shows the running instance (`scry.exe <text>` opens it with that search, `scry.exe
--settings` opens the settings).

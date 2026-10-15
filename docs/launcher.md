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
| `Ctrl+Enter`, `Shift+Enter` | Run its second / third action; nothing happens if it has none |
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

The mouse works too: hovering selects, a click runs the default action.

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
`Ctrl+I` shows it. Without Mica or acrylic support (Windows 10), the windows draw an opaque
background.

## Tray icon

Left click opens the launcher; the menu offers the settings, reload and quit, in the language of
the user interface. Starting `scry.exe`
again shows the running instance (`scry.exe <text>` opens it with that search, `scry.exe
--settings` opens the settings).

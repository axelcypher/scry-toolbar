# Using the launcher

Press the hotkey (`Alt+Space` by default, see [`general.hotkey`](configuration.md#general)) and
type. Results appear while you type: local ones at once, those of remote systems a moment later
(a spinner shows that something is still loading). Press the hotkey again or `Esc` to close.

The launcher opens on the monitor with the mouse cursor (`general.position`). While a game or
video runs in fullscreen, the hotkey is ignored by default (`general.fullscreen`). An empty
launcher shows the results you used recently.

## Keys

| Key | Action |
|---|---|
| `↑` `↓`, `Ctrl+N` `Ctrl+P`, `Ctrl+J` `Ctrl+K` | Select the next / previous result |
| `PageDown` `PageUp` | Move a page |
| `Enter` | Run the default action of the selected result |
| `Ctrl+Enter`, `Shift+Enter` | Run its second / third action |
| `Alt+1` … `Alt+9` | Run the default action of result 1–9 (the numbers appear while `Alt` is held) |
| `Tab` | Open the action panel of the selected result (type to filter, `Enter` to run) |
| Shortcut of an action (e.g. `Ctrl+C`) | Run that action directly (`Ctrl+C` copies selected text when there is a selection) |
| `Shift+Delete` | Remove a recently used result from the history |
| `Ctrl+R` | Search again |
| `Ctrl+,` | Open the settings |
| `Esc` | Close the action panel or a confirmation, then clear the search, then hide |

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
| Quit Scry | Ends the program (the tray icon menu offers the same) |

## Confirmation

Actions that change something carry a risk level. Dangerous ones (stop, reboot, delete), and with
[`actions.confirm = "changes"`](configuration.md#actions) all changing ones, ask first: a bar
appears under the results; `Enter` confirms, `Esc` cancels. The confirmation belongs to exactly
that action of that result and expires after two minutes. Results of systems in read-only mode
offer only actions that change nothing.

## Messages

* A short message after an action appears at the bottom ("Copied", "VM 100 is starting").
* Sources that failed or did not answer in time are listed at the bottom with their name; hover
  for the reason (e.g. "credentials were rejected").
* A hotkey that another program already uses, and errors in the configuration, are shown under
  the search box; the configuration link opens the diagnostics in the settings.

## Tray icon

Left click opens the launcher; the menu offers the settings, reload and quit. Starting `scry.exe`
again shows the running instance (`scry.exe <text>` opens it with that search, `scry.exe
--settings` opens the settings).

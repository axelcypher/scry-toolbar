# Tessera bar

The [Tessera](https://github.com/axelcypher/tessera-wm) bar shows Scry's status with a `custom`
widget: the bar runs `scryctl status --bar` and shows its line. Add to `tessera.toml`:

```toml
[bar]
right = ["scry", "clock"]

[bar.widgets.scry]
type = "custom"
command = "scryctl status --bar"
interval_ms = 30000
format = "Scry {output}"
tooltip = "Homelab: {output}"
on_click = "exec scry"
on_right_click = "exec scry --settings"
```

What the widget shows:

| Scry | Widget |
|---|---|
| Everything answered and is fine | `Scry OK` |
| Problems (degraded or down) | `Scry 2 Störungen` / `Scry 2 problems` |
| Nothing wrong yet, but not every system answered | `Scry 1 unbekannt` / `Scry 1 unknown` |
| No system with a status configured | `Scry keine Systeme` / `Scry no systems` |
| Scry is not running | hidden (`scryctl` exits with 3, and Tessera hides a `custom` widget whose command fails) |

The language is Scry's (`appearance.language`). A click shows the launcher, a right click opens
the settings: a second start of `scry` hands over to the running Scry. (`exec scryctl …` would
work as well, but Tessera starts console programs with a console window of their own, which
would flash up on every click; `scry` is a window program.)

The status changes only as often as Scry polls the systems, so an interval of 30 s is plenty;
`scryctl` answers in a few milliseconds, and Tessera runs `custom` commands without a console
window.

Notes:

* Tessera finds `scryctl` on `PATH` (the installer adds Scry's folder). Without the installer,
  write the full path: `command = "C:\\Tools\\Scry\\scryctl.exe status --bar"`.
* For details beyond the short line (which system, why), use `scryctl status` in a console or
  the launcher's status line.
* Both programs speak over per-user named pipes with the same conventions (see
  [scryctl › IPC](scryctl.md#ipc)); Scry does not talk to Tessera's own pipe.

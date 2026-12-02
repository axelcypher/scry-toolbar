# Trying Scry

The installer is built with [`scripts/release.ps1`](releasing.md) (see
[installation](installation.md)). For a quick try without installing, build `scry.exe` and start
it directly.

## Build

Requirements as in the [README](../README.md#development). In PowerShell, from the repository root:

```powershell
cd ui; npm ci; npm run build; cd ..
cd app; npx --prefix ../ui tauri build --no-bundle; cd ..
```

If the build stops at `beforeBuildCommand` (npm cannot find `ui`), the UI is already built by the
first line; skip the hook:

```powershell
cd app; npx --prefix ../ui tauri build --no-bundle --config '{\"build\":{\"beforeBuildCommand\":\"\"}}'; cd ..
```

The program lands in `target\release\scry.exe` (or under `CARGO_TARGET_DIR`). It is unsigned, so
SmartScreen may ask once.

## First start

1. Start `scry.exe`. It stays in the tray; `Alt+Space` opens the launcher
   ([general.hotkey](configuration.md#general)).
2. Local sources work without configuration: applications, files (needs
   [Everything](https://www.voidtools.com/) running), Obsidian vaults Obsidian knows, calculator,
   web search, system commands, open windows.
3. Homelab systems: open the settings (tray menu or `settings` in the launcher), page
   "Integrations". Store passwords and tokens on the page "Credentials" (they go into the Windows
   Credential Manager as `scry/…`) and refer to them as `credman:scry/<name>`. Every entry has a
   "Check connection" button. Use read-only accounts first; see
   [integrations.md](integrations.md) for the permissions each system needs.
4. The configuration file is `%APPDATA%\Scry\scry.toml`; the launcher command "Open logs" shows the
   log folder. To try Scry without touching your real configuration, set `SCRY_CONFIG_DIR` to an
   empty folder before starting it.

## AI tools

Type `ai <question>` (or `cc` / `cx` for Claude Code / Codex) in the launcher; the settings page
"AI" checks that the programs are found and switches them off. They run with your own login;
check that your subscription terms allow this use. The automated tests use a
stand-in program; these points can only be checked with a real question:

- Claude Code with `--safe-mode`: your login still works, and it answers using web search only.
- Codex without its shell tool: it still answers, and asking it to read a local file either
  gets no command at all or ends at once with "tool-used" (Codex 0.160.1 reports
  `unified_exec` as always on; see [ai.md](ai.md)).
- An answer with a link or an image shows text only and loads nothing.
- Follow-up questions continue the conversation; "Open in terminal" resumes it.

## Known gaps

The open review points are listed under "Offene Punkte" in
[reviews/README.md](reviews/README.md). Test builds and releases are signed with the Latinum
certificate ([releasing](releasing.md#code-signing)); that a signed build passes the checks of
`packaging/sign.ps1` only shows on the Windows runner, not in a test.

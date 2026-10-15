# The settings window

Open it with `Ctrl+,` in the launcher, `>settings`, the tray menu or `scry.exe --settings`.
Everything here is stored in `scry.toml`; editing the file by hand works just as well and the
window follows such changes.

## Saving

Changes are collected until you press **Save** (or `Ctrl+S`); **Discard** drops them. Only the
values you changed are written, so comments and the layout of the rest of the file stay as they
were. Before writing, Scry checks the result: a change that would make the configuration invalid
is not saved, and the reasons are listed above the form. The previous file is kept as
`scry.toml.bak`.

## Sections

| Section | Content |
|---|---|
| General | Language, hotkey (click the field and press the combination), autostart, monitor, fullscreen behaviour, log level |
| Appearance | Theme, accent colour (empty = Windows accent), backdrop (Mica, acrylic, blur), size, animations, status line, preview |
| Search | Time limits, delay for remote systems, number of results, ranking by use, fallback web search |
| Actions | When to ask before running an action, audit log and its retention |
| Sources | Per-source settings: on/off, keyword, taking part without keyword, weight, number of results, read-only |
| Integrations | Homelab systems, one card per instance (this phase: web applications with health check) |
| Credentials | Scry's entries in the Windows Credential Manager (`scry/…`): create, replace, delete; values are never shown |
| Vault | Optional HashiCorp Vault for `vault:` references, with a connection check |
| Diagnostics | Problems in `scry.toml` with line and key |
| Audit log | Actions that changed systems: time, system, result, action, outcome |
| About | Version, folders, autostart, clear history |

## Credentials in forms

A field that needs a credential holds a reference, never the value: choose the source
(Credential Manager, Vault or environment variable) and the name. For the Credential Manager,
**Store value…** saves the secret under that name directly.

## Certificates

For an integration on `https://`, **Fetch certificate** shows the certificate the server
presents and whether Windows trusts it. For a self-signed certificate (Proxmox, OPNsense, a NAS
on its IP address), **Trust this certificate** stores its fingerprint in the entry
(`tls.fingerprint_sha256`), so exactly this certificate is accepted.

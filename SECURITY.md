# Security

Scry holds credentials for homelab systems that can start, stop and reconfigure machines.
Its design rules:

- **No secrets in files Scry writes.** The configuration contains only references
  (`credman:`, `vault:`, `env:`); a value that looks like a pasted credential is rejected.
- **Secrets in memory are wiped** when dropped (`SecretString`, zeroised) and have no `Display`;
  logs and error messages are redacted (URL credentials, sensitive query parameters, headers,
  known secret values).
- **TLS is verified** against the Windows certificate store, an additional CA file, or a pinned
  SHA-256 fingerprint. Skipping verification is possible but reported as a warning.
- **Actions are described by providers and executed by the engine**: the user interface only
  sends an item id and an action id, resolved against the engine's own result list, so a
  compromised web view cannot start arbitrary programs. Read-only integrations are enforced in the
  engine, dangerous actions need explicit confirmation, and everything that changes a system is
  written to the audit log.
- **AI tools** are used only through their official command line programs with the user's own
  login; Scry never reads, copies or stores their credentials.

## Reporting a vulnerability

This is a personal project. Please open a private security advisory on the GitHub repository
rather than a public issue.

# Security

Scry holds credentials for homelab systems that can start, stop and reconfigure machines.
Its design rules:

- **No secrets in files Scry writes.** The configuration contains only references
  (`credman:`, `vault:`, `env:`); a value that looks like a pasted credential is rejected.
- **Secrets in memory are wiped** when dropped (`SecretString`, zeroised) and have no `Display`;
  intermediate buffers of the Credential Manager are wiped as well. Buffers inside the HTTP stack
  (request bodies, responses) are not under Scry's control and are not wiped.
- **Errors carry no secrets.** Network errors are built without the request URL (only the
  host); every HTTP client registers the credentials of its connection and removes them from all
  of its errors, including error bodies that echo a token; credential headers are marked
  sensitive. Configuration diagnostics never quote a rejected secret value. Log lines use
  redacted URLs.
- **TLS is verified** against the Windows certificate store, an additional CA file, or a pinned
  SHA-256 fingerprint. Skipping verification is possible but reported as a warning.
- **Actions are described by providers and executed by the engine**: the user interface only
  sends an item id and an action id, resolved against the engine's own result list, so a
  compromised web view cannot start arbitrary programs. Results of remote systems may only open
  web addresses. Read-only modes are enforced in the engine (also when forced by the
  configuration). Actions that need confirmation run only with a one-time token bound to that
  item and action. Everything that changes a system is written to the audit log before it runs;
  without a writable audit log it does not run. Scry's own commands (settings, reload, quit)
  change no system and are not recorded.
- **Each window gets only the commands it needs.** Every backend command has its own
  permission; the launcher, which shows data of other systems, may only search, run actions
  through the engine and size its window. The settings window may in addition edit the
  configuration and Scry's own credentials: only Credential Manager entries starting with
  `scry/` can be listed, written or deleted, other programs' entries stay out of reach, and the
  backend checks the prefix itself. Certificates can only be inspected for `https://`
  addresses.
- **AI tools** are used only through their official command line programs with the user's own
  login; Scry never reads, copies or stores their credentials.

## Reporting a vulnerability

This is a personal project. Please open a private security advisory on the GitHub repository
rather than a public issue.

# Changelog

## Unreleased

### Phase 1 – Foundation

- Workspace with strict lints (no `unwrap`/`expect`, documented `unsafe`), CI and dependency checks.
- `scry-config`: configuration model with JSON schema, tolerant loading (per section and entry)
  with line-accurate diagnostics, semantic validation with clamping, secret references that
  reject plaintext, live reload, service catalogue entries.
- `scry-secrets`: Windows Credential Manager (UTF-16/UTF-8 compatible), HashiCorp Vault KV v2
  with token and AppRole sign-in, caching and seal detection, environment variables.
- `scry-net`: HTTP client with Windows trust store, extra CA files, certificate pinning,
  certificate inspection, retries of idempotent requests only, classified errors.
- `scry-core`: provider interface, keyword routing, fuzzy ranking with frecency, concurrent
  streaming search with deadlines, cancellation and remote debounce, fallback search, recent
  results, action risk levels with confirmation, read-only enforcement, audit log.

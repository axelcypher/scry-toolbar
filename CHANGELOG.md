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

#### Review round 2 (findings of phase-1-attempt-1)

- Concurrent searches: generation and cancellation token are assigned atomically (P1-M3).
- Network errors no longer contain request URLs; registered connection secrets are removed from
  every error, credential headers are marked sensitive, bodies are size-limited (P1-M2, P1-N10).
- Remote providers may only open http(s) addresses; programs and local files are refused and
  dropped from their results (P1-M5).
- Invalid integration values are really reset when the diagnostic says so; names are trimmed
  (P1-M1, P1-N11).
- Panicking providers are reported as failed; no provider stays pending in the final update (P1-M4).
- Confirmation is a one-time token bound to item and action; the audit log records actions before
  they run and refuses to run without it; results on screen are checked against reconfigured
  providers; `[providers.<id>] mode` can force read-only (P1-N4, P1-N5, P1-N6).
- Frecency half-life and audit retention follow the configuration; `Engine::maintain` prunes (P1-N7).
- Secret buffers are wiped; nested AppRole mounts; warning for plain-http Vault (P1-N8, P1-N9).
- Diagnostics never quote rejected secret values; suggestions for unknown keys inside sections;
  `log_level` is validated; case-insensitive matching (P1-N1, P1-N3, P1-N11, P1-M6).
- Architecture documentation matches the code (P1-M6); reviewer tests adopted (P1-N12).

//! Semantic validation after deserialization.
//!
//! Values outside their range are clamped (warning). Entries that cannot work are removed
//! (error). The configuration that comes out is always usable.

use std::collections::HashMap;
use std::time::Duration;

use crate::duration::Dur;
use crate::integrations::CommonFieldsMut;
use crate::load::{Effect, LoadContext, Seg, Severity, Text};
use crate::model::{Config, ConfirmPolicy, VaultAuthMethod};
use crate::secret_ref::SecretRef;
use crate::standard;
use crate::types::Tls;

/// Validates a configuration built in code (e.g. by the settings window) and returns the
/// diagnostics. The configuration is repaired in place like after loading.
pub fn validate_config(config: &mut Config) -> Vec<crate::load::Diagnostic> {
    let mut ctx = LoadContext::detached();
    validate(config, &mut ctx, true);
    ctx.diagnostics
}

pub(crate) fn validate(config: &mut Config, ctx: &mut LoadContext<'_>, integrations: bool) {
    general(config, ctx);
    appearance(config, ctx);
    search(config, ctx);
    actions(config, ctx);
    vault(config, ctx);
    local(config, ctx);
    ai(config, ctx);
    update(config, ctx);
    providers(config, ctx);
    if integrations {
        config.integrations.validate(ctx);
    }
    keywords(config, ctx);
    credential_entries(config, ctx);
}

fn general(config: &mut Config, ctx: &mut LoadContext<'_>) {
    if let Err(msg) = check_log_filter(&config.general.log_level) {
        ctx.warn(
            &["general", "log_level"],
            Text::coded("invalid-log-level", format!("{msg}; \"info\" is used"))
                .arg("value", &config.general.log_level),
        );
        config.general.log_level = "info".to_owned();
    }
}

/// Checks a log filter: comma-separated directives `level` or `target=level`.
pub fn check_log_filter(filter: &str) -> Result<(), String> {
    const LEVELS: &[&str] = &["trace", "debug", "info", "warn", "error", "off"];
    if filter.trim().is_empty() {
        return Err("empty log level".to_owned());
    }
    for directive in filter.split(',').map(str::trim).filter(|d| !d.is_empty()) {
        let (target, level) = match directive.rsplit_once('=') {
            Some((t, l)) => (Some(t.trim()), l.trim()),
            None => (None, directive),
        };
        let level_ok = LEVELS.contains(&level.to_ascii_lowercase().as_str());
        let target_ok = target.is_none_or(|t| {
            !t.is_empty()
                && t.chars()
                    .all(|c| c.is_alphanumeric() || matches!(c, '_' | ':' | '-'))
        });
        if !level_ok || !target_ok {
            return Err(format!(
                "{directive:?} is not a log directive (examples: \"info\", \"scry_core=debug,info\")"
            ));
        }
    }
    Ok(())
}

fn appearance(config: &mut Config, ctx: &mut LoadContext<'_>) {
    let a = &mut config.appearance;
    clamp(ctx, &["appearance", "width"], &mut a.width, 480, 1600);
    clamp(
        ctx,
        &["appearance", "visible_results"],
        &mut a.visible_results,
        3,
        20,
    );
    if !a.font_scale.is_finite() {
        ctx.warn(
            &["appearance", "font_scale"],
            Text::coded("not-a-number", "not a number; 1.0 is used").arg("used", "1.0"),
        );
        a.font_scale = 1.0;
    }
    clamp_f32(
        ctx,
        &["appearance", "font_scale"],
        &mut a.font_scale,
        0.8,
        1.5,
    );
}

fn search(config: &mut Config, ctx: &mut LoadContext<'_>) {
    let s = &mut config.search;
    clamp_dur(
        ctx,
        &["search", "timeout"],
        &mut s.timeout,
        Dur::millis(100),
        Dur::secs(30),
    );
    clamp_dur(
        ctx,
        &["search", "remote_debounce"],
        &mut s.remote_debounce,
        Dur::millis(0),
        Dur::secs(1),
    );
    clamp(ctx, &["search", "max_results"], &mut s.max_results, 10, 500);
    clamp_dur(
        ctx,
        &["search", "frecency_half_life"],
        &mut s.frecency_half_life,
        Dur::secs(86_400),
        Dur::secs(365 * 86_400),
    );
    if !s.fallback.is_empty()
        && let Err(msg) = check_keyword(&s.fallback)
    {
        ctx.warn(
            &["search", "fallback"],
            Text::coded(
                "invalid-fallback",
                format!("{msg}; the fallback is disabled"),
            )
            .arg("keyword", &s.fallback),
        );
        s.fallback.clear();
    }
}

fn actions(config: &mut Config, ctx: &mut LoadContext<'_>) {
    let a = &mut config.actions;
    if a.confirm == ConfirmPolicy::Never {
        ctx.warn(
            &["actions", "confirm"],
            Text::coded(
                "confirm-never",
                "\"never\" runs stop, reboot and delete actions without asking",
            ),
        );
    }
    clamp_dur(
        ctx,
        &["actions", "audit_retention"],
        &mut a.audit_retention,
        Dur::secs(86_400),
        Dur::secs(3650 * 86_400),
    );
}

fn update(config: &mut Config, ctx: &mut LoadContext<'_>) {
    clamp(
        ctx,
        &["update", "interval_hours"],
        &mut config.update.interval_hours,
        crate::update::MIN_UPDATE_INTERVAL_HOURS,
        crate::update::MAX_UPDATE_INTERVAL_HOURS,
    );
}

fn vault(config: &mut Config, ctx: &mut LoadContext<'_>) {
    let Some(v) = config.vault.as_mut() else {
        return;
    };
    // The first error that switches Vault off; the effect is named there.
    let mut disabled_by: Option<usize> = None;
    let mut disable = |ctx: &mut LoadContext<'_>| {
        disabled_by.get_or_insert(ctx.diagnostics.len().saturating_sub(1));
    };
    let host = v.url.as_url().host_str().unwrap_or_default().to_owned();
    if v.url.as_url().scheme() == "http"
        && !matches!(host.as_str(), "localhost" | "127.0.0.1" | "::1" | "[::1]")
    {
        ctx.warn(
            &["vault", "url"],
            Text::coded(
                "vault-plain-http",
                "http:// sends the Vault token unencrypted over the network; use https://",
            ),
        );
    }
    match v.auth {
        VaultAuthMethod::Token => match &v.token {
            None => {
                ctx.error(
                    &["vault", "token"],
                    Text::coded(
                        "vault-token-missing",
                        "auth = \"token\" needs `token`, e.g. \"credman:scry/vault\"",
                    ),
                );
                disable(ctx);
            }
            Some(SecretRef::Vault { .. }) => {
                ctx.error(
                    &["vault", "token"],
                    Text::coded(
                        "vault-token-from-vault",
                        "the Vault token cannot itself come from Vault",
                    ),
                );
                disable(ctx);
            }
            Some(_) => {}
        },
        VaultAuthMethod::Approle => {
            if v.role_id.as_deref().is_none_or(|r| r.trim().is_empty()) {
                ctx.error(
                    &["vault", "role_id"],
                    Text::coded(
                        "approle-role-id-missing",
                        "auth = \"approle\" needs `role_id`",
                    ),
                );
                disable(ctx);
            }
            match &v.secret_id {
                None => {
                    ctx.error(
                        &["vault", "secret_id"],
                        Text::coded(
                            "approle-secret-id-missing",
                            "auth = \"approle\" needs `secret_id`",
                        ),
                    );
                    disable(ctx);
                }
                Some(SecretRef::Vault { .. }) => {
                    ctx.error(
                        &["vault", "secret_id"],
                        Text::coded(
                            "approle-secret-id-from-vault",
                            "the AppRole secret id cannot itself come from Vault",
                        ),
                    );
                    disable(ctx);
                }
                Some(_) => {}
            }
        }
    }
    clamp_dur(
        ctx,
        &["vault", "cache_ttl"],
        &mut v.cache_ttl,
        Dur::secs(0),
        Dur::secs(86_400),
    );
    clamp_dur(
        ctx,
        &["vault", "timeout"],
        &mut v.timeout,
        Dur::secs(1),
        Dur::secs(60),
    );
    let errors_before_tls = ctx.diagnostics.len();
    if !tls(ctx, &[Seg::Key("vault"), Seg::Key("tls")], &v.tls) {
        // `tls` reports the unusable value first.
        disabled_by.get_or_insert(errors_before_tls);
    }
    if let Some(index) = disabled_by {
        if let Some(d) = ctx.diagnostics.get_mut(index) {
            d.add_effect(Effect::VaultDisabled);
        }
        config.vault = None;
    }
}

/// Web search engines and Obsidian vaults.
fn local(config: &mut Config, ctx: &mut LoadContext<'_>) {
    const ENGINES: &str = "web.engines";
    let mut seen: Vec<String> = Vec::new();
    let loaded = config.web.engines.len();
    let mut keep = Vec::with_capacity(loaded);
    for e in std::mem::take(&mut config.web.engines) {
        // The engine's place in the file: entries left out while loading come before it. A
        // skipped engine is recorded as well, so the settings window keeps editing the right
        // entry of the file (see `EntryPositions`).
        let at = ctx.positions.file_index(ENGINES, keep.len());
        let path = |key: &'static str| {
            vec![
                Seg::Key("web"),
                Seg::Key("engines"),
                Seg::Index(at),
                Seg::Key(key),
            ]
        };
        let keyword = e.keyword.trim().to_lowercase();
        let problem = match check_keyword(&keyword) {
            Err(msg) => Some(("keyword", format!("{msg}; the engine is skipped"))),
            Ok(()) if seen.contains(&keyword) => Some((
                "keyword",
                format!("another engine already uses \"{keyword}\"; this one is skipped"),
            )),
            Ok(()) => crate::local::check_engine_url(&e.url)
                .err()
                .map(|msg| ("url", format!("{msg}; the engine is skipped"))),
        };
        if let Some((key, message)) = problem {
            ctx.push(Severity::Error, &path(key), message);
            ctx.positions.skip(ENGINES, keep.len(), loaded);
            continue;
        }
        seen.push(keyword.clone());
        keep.push(crate::local::WebEngine { keyword, ..e });
    }
    config.web.engines = keep;
    // Only the form of the path is checked: looking at the folder can take about 20 seconds for a
    // share that is offline, and loading runs at start-up. The indexer checks the folder in the
    // background, tries it again later and tells in the search when it cannot be reached.
    for (i, vault) in config.obsidian.vaults.iter().enumerate() {
        let same = |p: &std::path::Path| {
            let norm = |p: &std::path::Path| {
                p.to_string_lossy()
                    .replace('/', "\\")
                    .trim_end_matches('\\')
                    .to_lowercase()
            };
            norm(p) == norm(&vault.path)
        };
        if config.obsidian.vaults[..i].iter().any(|v| same(&v.path)) {
            let at = ctx.positions.file_index("obsidian.vaults", i);
            ctx.push(
                Severity::Warning,
                &[
                    Seg::Key("obsidian"),
                    Seg::Key("vaults"),
                    Seg::Index(at),
                    Seg::Key("path"),
                ],
                Text::coded(
                    "vault-duplicate",
                    format!(
                        "{} is listed twice; the vault is read once",
                        vault.path.display()
                    ),
                )
                .arg("path", vault.path.display()),
            );
        }
        if !vault.path.is_absolute() {
            // The vault's place in the file (an entry left out while loading comes before it).
            let at = ctx.positions.file_index("obsidian.vaults", i);
            ctx.push(
                Severity::Warning,
                &[
                    Seg::Key("obsidian"),
                    Seg::Key("vaults"),
                    Seg::Index(at),
                    Seg::Key("path"),
                ],
                Text::coded(
                    "vault-path-relative",
                    format!(
                        "{} is not a full path (like C:\\Notes or \\\\server\\share\\Notes); the vault is not found",
                        vault.path.display()
                    ),
                )
                .arg("path", vault.path.display()),
            );
        }
    }
}

/// The AI tools: time limit, working folder, program paths and model names. Only the form of the
/// paths is checked (loading runs at start-up and must not wait for the disk); finding the
/// programs is the job of `scry-ai`.
fn ai(config: &mut Config, ctx: &mut LoadContext<'_>) {
    let a = &mut config.ai;
    clamp_dur(
        ctx,
        &["ai", "timeout"],
        &mut a.timeout,
        Dur::secs(10),
        Dur::secs(3600),
    );
    if let Some(dir) = &a.working_dir
        && !dir.is_absolute()
    {
        ctx.warn(
            &["ai", "working_dir"],
            Text::coded(
                "ai-working-dir-relative",
                format!(
                    "{} is not a full path; the empty folder in Scry's data folder is used",
                    dir.display()
                ),
            )
            .arg("path", dir.display()),
        );
        a.working_dir = None;
    }
    for (key, tool) in [("claude", &mut a.claude), ("codex", &mut a.codex)] {
        if let Some(path) = &tool.path {
            let exe = path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("exe"));
            if !path.is_absolute() {
                ctx.warn(
                    &["ai", key, "path"],
                    Text::coded(
                        "ai-path-relative",
                        format!(
                            "{} is not a full path; the program is looked for on PATH",
                            path.display()
                        ),
                    )
                    .arg("path", path.display()),
                );
                tool.path = None;
            } else if !exe {
                ctx.warn(
                    &["ai", key, "path"],
                    Text::coded(
                        "ai-path-not-exe",
                        format!(
                            "{} is not a program (.exe); Scry never starts scripts such as \
                             .cmd or .ps1 files",
                            path.display()
                        ),
                    )
                    .arg("path", path.display()),
                );
            }
        }
        if let Some(model) = &tool.model
            && let Err(msg) = crate::ai::check_model(model)
        {
            ctx.warn(
                &["ai", key, "model"],
                Text::coded(
                    "ai-invalid-model",
                    format!("{msg}; the program's own choice is used"),
                )
                .arg("model", model),
            );
            tool.model = None;
        }
    }
    if a.enabled && !a.tool(a.default_tool).enabled {
        let other = match a.effective_default() {
            Some(crate::ai::AiToolKind::Claude) => "claude",
            Some(crate::ai::AiToolKind::Codex) => "codex",
            None => "",
        };
        if !other.is_empty() {
            ctx.warn(
                &["ai", "default_tool"],
                Text::coded(
                    "ai-default-disabled",
                    format!("the default tool is switched off; \"ai\" asks {other}"),
                )
                .arg("tool", other),
            );
        }
    }
}

fn providers(config: &mut Config, ctx: &mut LoadContext<'_>) {
    for (id, p) in &mut config.providers {
        if let Some(k) = &p.keyword
            && let Err(msg) = check_keyword(k)
        {
            ctx.push(
                Severity::Error,
                &[Seg::Key("providers"), Seg::Key(id), Seg::Key("keyword")],
                Text::coded(
                    "invalid-provider-keyword",
                    format!("{msg}; the provider keeps its default keyword"),
                )
                .arg("keyword", k),
            );
            p.keyword = None;
        }
        if let Some(w) = &mut p.weight {
            if !w.is_finite() {
                *w = 1.0;
            }
            let path = [Seg::Key("providers"), Seg::Key(id), Seg::Key("weight")];
            clamp_f32_path(ctx, &path, w, 0.1, 3.0);
        }
        if let Some(m) = &mut p.max_results {
            let path = [Seg::Key("providers"), Seg::Key(id), Seg::Key("max_results")];
            clamp_path(ctx, &path, m, 1, 200);
        }
    }
}

/// Reports keywords used by more than one provider or integration instance.
fn keywords(config: &Config, ctx: &mut LoadContext<'_>) {
    /// Who uses a keyword first: a provider (by id) or an integration entry (type and name).
    enum Owner {
        Provider(String),
        Entry(&'static str, String),
    }
    let mut seen: HashMap<String, Owner> = HashMap::new();
    let mut entries: Vec<(String, Vec<Seg<'_>>, Owner)> = Vec::new();
    for (id, p) in &config.providers {
        if let Some(k) = &p.keyword {
            entries.push((
                k.to_lowercase(),
                vec![Seg::Key("providers"), Seg::Key(id), Seg::Key("keyword")],
                Owner::Provider(id.clone()),
            ));
        }
    }
    for (kind, i, c) in config.integrations.all_common() {
        if let Some(k) = c.keyword {
            // The entry's place in the file, not in the loaded list.
            let at = ctx.positions.file_index(&format!("integrations.{kind}"), i);
            entries.push((
                k.to_lowercase(),
                vec![
                    Seg::Key("integrations"),
                    Seg::Key(kind),
                    Seg::Index(at),
                    Seg::Key("keyword"),
                ],
                Owner::Entry(kind, c.name.to_owned()),
            ));
        }
    }
    for (keyword, path, owner) in entries {
        if let Some(first) = seen.get(&keyword) {
            let text = match first {
                Owner::Provider(id) => Text::coded(
                    "keyword-shared-provider",
                    format!(
                        "keyword \"{keyword}\" is also used by provider `{id}`; both take part \
                         in its searches"
                    ),
                )
                .arg("id", id),
                Owner::Entry(kind, name) => Text::coded(
                    "keyword-shared-entry",
                    format!(
                        "keyword \"{keyword}\" is also used by {kind} \"{name}\"; both take part \
                         in its searches"
                    ),
                )
                .arg("kind", kind)
                .arg("name", name),
            };
            ctx.push(Severity::Warning, &path, text.arg("keyword", &keyword));
        } else {
            seen.insert(keyword, owner);
        }
    }
}

/// Reports each field of a [`standard::Conflict`] at the field: its Credential Manager entry
/// differs from another field's only in case but has another Vault source, or it is the entry of
/// the update token. None of these fields is read (an error, so the settings window does not save
/// a new one).
fn credential_entries(config: &Config, ctx: &mut LoadContext<'_>) {
    for conflict in standard::conflicts(config) {
        let sources = conflict.sources().join(", ");
        for u in &conflict.uses {
            let at = ctx
                .positions
                .file_index(&format!("integrations.{}", u.kind), u.index);
            let path = [
                Seg::Key("integrations"),
                Seg::Key(u.kind),
                Seg::Index(at),
                Seg::Key(u.field),
            ];
            let text = if conflict.is_update_token() {
                Text::coded(
                    "credential-entry-reserved",
                    format!(
                        "the entry \"{}\" of the Windows Credential Manager is reserved for the \
                         update token; this field ({}) is not read: use another Vault path",
                        conflict.target,
                        u.source.display()
                    ),
                )
                .arg("source", u.source.display())
            } else {
                Text::coded(
                    "credential-entry-conflict",
                    format!(
                        "the entry \"{}\" of the Windows Credential Manager is named with \
                         different Vault sources ({sources}); entry names ignore case, so none of \
                         these fields is read: write the same Vault field the same way",
                        conflict.target
                    ),
                )
                .arg("sources", &sources)
            };
            ctx.push(Severity::Error, &path, text.arg("target", &conflict.target));
        }
    }
}

/// Validates the common fields of an integration entry. Returns `false` if the entry cannot be
/// used. `names` collects the names seen so far for this type.
pub(crate) fn integration_common(
    ctx: &mut LoadContext<'_>,
    kind: &str,
    index: usize,
    common: CommonFieldsMut<'_>,
    names: &mut Vec<String>,
) -> bool {
    let base = [Seg::Key("integrations"), Seg::Key(kind), Seg::Index(index)];
    let with = |key: &'static str| {
        let mut p = base.to_vec();
        p.push(Seg::Key(key));
        p
    };
    // Surrounding spaces are not part of the name (it becomes part of result ids).
    let trimmed = common.name.trim().to_owned();
    if trimmed != *common.name {
        *common.name = trimmed;
    }
    let name = common.name.as_str();
    if let Err(msg) = check_name(name) {
        ctx.push(
            Severity::Error,
            &with("name"),
            Text::coded("invalid-name", format!("{msg}; the entry is skipped")).arg("name", name),
        );
        return false;
    }
    let lower = name.to_lowercase();
    if names.contains(&lower) {
        ctx.push(
            Severity::Error,
            &with("name"),
            Text::coded(
                "duplicate-name",
                format!("another {kind} entry is already called \"{name}\"; this one is skipped"),
            )
            .arg("kind", kind)
            .arg("name", name),
        );
        return false;
    }
    names.push(lower);
    // Invalid optional values are reset, so the integration falls back to its type's default.
    if let Some(k) = common.keyword.as_deref()
        && let Err(msg) = check_keyword(k)
    {
        ctx.push(
            Severity::Warning,
            &with("keyword"),
            Text::coded(
                "invalid-entry-keyword",
                format!("{msg}; the type's keyword is used"),
            )
            .arg("keyword", k),
        );
        *common.keyword = None;
    }
    if let Some(p) = *common.poll_interval
        && (p.get() < Duration::from_secs(10) || p.get() > Duration::from_secs(86_400))
    {
        ctx.push(
            Severity::Warning,
            &with("poll_interval"),
            Text::coded(
                "poll-interval-range",
                "must be between 10s and 1d; the type's default is used",
            ),
        );
        *common.poll_interval = None;
    }
    if let Some(t) = *common.timeout
        && (t.get() < Duration::from_secs(1) || t.get() > Duration::from_secs(120))
    {
        ctx.push(
            Severity::Warning,
            &with("timeout"),
            Text::coded(
                "entry-timeout-range",
                "must be between 1s and 120s; the type's default is used",
            ),
        );
        *common.timeout = None;
    }
    let name = common.name.clone();

    let mut tls_path = base.to_vec();
    tls_path.push(Seg::Key("tls"));
    let reported = ctx.diagnostics.len();
    if !tls(ctx, &tls_path, common.tls) {
        // `tls` reports the unusable value first.
        if let Some(d) = ctx.diagnostics.get_mut(reported) {
            d.add_effect(Effect::EntrySkipped(&name));
        }
        return false;
    }
    true
}

/// Returns `false` if the TLS options are unusable.
fn tls(ctx: &mut LoadContext<'_>, path: &[Seg<'_>], tls: &Tls) -> bool {
    let with = |key: &'static str| {
        let mut p = path.to_vec();
        p.push(Seg::Key(key));
        p
    };
    let mut ok = true;
    if let Some(Err(msg)) = tls.fingerprint_bytes() {
        ctx.push(
            Severity::Error,
            &with("fingerprint_sha256"),
            Text::coded("invalid-fingerprint", msg),
        );
        ok = false;
    }
    if let Some(ca) = &tls.ca_file
        && !ca.is_file()
    {
        ctx.push(
            Severity::Warning,
            &with("ca_file"),
            Text::coded(
                "ca-file-missing",
                format!(
                    "{} does not exist; only the Windows certificate store is trusted",
                    ca.display()
                ),
            )
            .arg("file", ca.display()),
        );
    }
    if tls.insecure_skip_verify {
        ctx.push(
            Severity::Warning,
            &with("insecure_skip_verify"),
            Text::coded(
                "tls-insecure",
                "certificate checks are off: anyone in the network path can read the \
                 credentials; prefer fingerprint_sha256",
            ),
        );
    }
    ok
}

/// Instance names become part of result ids and keywords.
pub(crate) fn check_name(name: &str) -> Result<(), String> {
    if name.is_empty() {
        return Err("the name is empty".to_owned());
    }
    if name.chars().count() > 64 {
        return Err("the name is longer than 64 characters".to_owned());
    }
    if !name
        .chars()
        .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.' | ' '))
    {
        return Err(format!(
            "the name {name:?} may only contain letters, digits, spaces, '-', '_' and '.'"
        ));
    }
    Ok(())
}

/// Keywords: 1–16 characters without whitespace or quotes.
pub fn check_keyword(keyword: &str) -> Result<(), String> {
    if keyword.is_empty() {
        return Err("the keyword is empty".to_owned());
    }
    if keyword.chars().count() > 16 {
        return Err(format!(
            "the keyword {keyword:?} is longer than 16 characters"
        ));
    }
    if keyword
        .chars()
        .any(|c| c.is_whitespace() || c.is_control() || matches!(c, '"' | '\''))
    {
        return Err(format!(
            "the keyword {keyword:?} must not contain spaces or quotes"
        ));
    }
    Ok(())
}

fn clamp<T: PartialOrd + Copy + std::fmt::Display>(
    ctx: &mut LoadContext<'_>,
    path: &[&str],
    v: &mut T,
    lo: T,
    hi: T,
) {
    let segs: Vec<Seg<'_>> = path.iter().map(|s| Seg::Key(s)).collect();
    clamp_path(ctx, &segs, v, lo, hi);
}

fn clamp_path<T: PartialOrd + Copy + std::fmt::Display>(
    ctx: &mut LoadContext<'_>,
    path: &[Seg<'_>],
    v: &mut T,
    lo: T,
    hi: T,
) {
    let fixed = if *v < lo {
        lo
    } else if *v > hi {
        hi
    } else {
        return;
    };
    ctx.push(
        Severity::Warning,
        path,
        Text::coded(
            "out-of-range",
            format!("{} is outside {lo}–{hi}; {fixed} is used", *v),
        )
        .arg("value", *v)
        .arg("min", lo)
        .arg("max", hi)
        .arg("used", fixed),
    );
    *v = fixed;
}

fn clamp_f32(ctx: &mut LoadContext<'_>, path: &[&str], v: &mut f32, lo: f32, hi: f32) {
    let segs: Vec<Seg<'_>> = path.iter().map(|s| Seg::Key(s)).collect();
    clamp_f32_path(ctx, &segs, v, lo, hi);
}

fn clamp_f32_path(ctx: &mut LoadContext<'_>, path: &[Seg<'_>], v: &mut f32, lo: f32, hi: f32) {
    clamp_path(ctx, path, v, lo, hi);
}

fn clamp_dur(ctx: &mut LoadContext<'_>, path: &[&str], v: &mut Dur, lo: Dur, hi: Dur) {
    clamp(ctx, path, v, lo, hi);
}

#[cfg(test)]
mod tests {
    use crate::load::{Severity, load_str};

    #[test]
    fn update_defaults_and_repairs() {
        let l = load_str("");
        assert_eq!(l.config.update, crate::Update::default());
        assert!(l.config.update.enabled);
        assert_eq!(l.config.update.channel, crate::UpdateChannel::Stable);
        let l = load_str("[update]\nchannel = \"prerelease\"\ninterval_hours = 0\n");
        assert_eq!(l.config.update.channel, crate::UpdateChannel::Prerelease);
        assert_eq!(l.config.update.interval_hours, 1);
        assert!(
            l.diagnostics
                .iter()
                .any(|d| d.path == "update.interval_hours" && d.code == Some("out-of-range")),
            "{:?}",
            l.diagnostics
        );
        let l = load_str("[update]\ninterval_hours = 1000\n");
        assert_eq!(l.config.update.interval_hours, 720);
    }

    #[test]
    fn ai_defaults_and_repairs() {
        let l = load_str("");
        let ai = &l.config.ai;
        assert!(ai.enabled && ai.keep_sessions && ai.claude.enabled && ai.codex.enabled);
        // Codex gets no file access unless the user allows it.
        assert!(!ai.codex_read_files);
        assert_eq!(ai.timeout.get().as_secs(), 300);
        assert!(ai.claude.model.is_none() && ai.codex.path.is_none());

        let claude = crate::test_abs(r"Users\me\claude.cmd");
        let l = load_str(&format!(
            r#"[ai]
timeout = "1s"
working_dir = 'relative\dir'
default_tool = "codex"
[ai.claude]
path = '{claude}'
model = "-h"
[ai.codex]
enabled = false
path = "codex.exe"
"#,
        ));
        let codes: Vec<_> = l
            .diagnostics
            .iter()
            .map(|d| (d.path.as_str(), d.code.unwrap_or_default()))
            .collect();
        assert_eq!(
            codes,
            [
                ("ai.timeout", "out-of-range"),
                ("ai.working_dir", "ai-working-dir-relative"),
                ("ai.claude.path", "ai-path-not-exe"),
                ("ai.claude.model", "ai-invalid-model"),
                ("ai.codex.path", "ai-path-relative"),
                ("ai.default_tool", "ai-default-disabled"),
            ],
            "{:#?}",
            l.diagnostics
        );
        assert!(
            l.diagnostics
                .iter()
                .all(|d| d.severity == Severity::Warning)
        );
        let ai = &l.config.ai;
        assert_eq!(ai.timeout.get().as_secs(), 10);
        assert!(ai.working_dir.is_none() && ai.claude.model.is_none() && ai.codex.path.is_none());
        // A script path is kept (for Codex, the program next to an npm shim is used); Scry
        // refuses to start the script itself.
        assert!(ai.claude.path.is_some());
        assert_eq!(ai.effective_default(), Some(crate::AiToolKind::Claude));
    }

    #[test]
    fn a_typo_in_ai_costs_only_its_key() {
        let l =
            load_str("[ai]\nkeep_session = false\ntimeout = \"2m\"\n[ai.codex]\nmodle = \"x\"\n");
        assert_eq!(l.config.ai.timeout.get().as_secs(), 120);
        let paths: Vec<_> = l.diagnostics.iter().map(|d| d.path.as_str()).collect();
        assert_eq!(
            paths,
            ["ai.keep_session", "ai.codex.modle"],
            "{:#?}",
            l.diagnostics
        );
    }

    #[test]
    fn local_sources_have_working_defaults() {
        let l = load_str("");
        let keywords: Vec<_> = l
            .config
            .web
            .engines
            .iter()
            .map(|e| e.keyword.as_str())
            .collect();
        assert_eq!(keywords, ["g", "ddg", "gh", "yt", "wiki", "maps"]);
        assert!(l.config.obsidian.auto_detect && l.config.obsidian.full_text);
        assert!(l.config.files.preview_text);
        assert!(l.config.apps.exclude.is_empty());
    }

    #[test]
    fn web_engines_are_checked_one_by_one() {
        let l = load_str(
            "[[web.engines]]\nkeyword = \"G\"\nname = \"Google\"\nurl = \"https://www.google.com/search?q={query}\"\n\
             [[web.engines]]\nkeyword = \"g\"\nname = \"Again\"\nurl = \"https://example.internal/?q={query}\"\n\
             [[web.engines]]\nkeyword = \"nq\"\nname = \"No placeholder\"\nurl = \"https://example.internal/\"\n\
             [[web.engines]]\nkeyword = \"ftp\"\nname = \"Wrong scheme\"\nurl = \"ftp://example.internal/{query}\"\n\
             [[web.engines]]\nkeyword = \"has space\"\nname = \"Bad keyword\"\nurl = \"https://example.internal/?q={query}\"\n\
             [[web.engines]]\nkeyword = \"ok\"\nname = \"Fine\"\nurl = \"https://example.internal/?q={query}\"\nglobal = true\n",
        );
        let kept: Vec<_> = l
            .config
            .web
            .engines
            .iter()
            .map(|e| e.keyword.as_str())
            .collect();
        assert_eq!(kept, ["g", "ok"], "{:#?}", l.diagnostics);
        let errors: Vec<_> = l
            .diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .map(|d| d.path.as_str())
            .collect();
        assert_eq!(
            errors,
            [
                "web.engines[1].keyword",
                "web.engines[2].url",
                "web.engines[3].url",
                "web.engines[4].keyword"
            ]
        );
        assert!(l.config.web.engines[1].global);
        // An explicitly empty list means no engines at all.
        assert!(
            load_str("[web]\nengines = []\n")
                .config
                .web
                .engines
                .is_empty()
        );
    }

    #[test]
    fn a_mistake_costs_only_its_key_or_entry() {
        // An engine without a name is skipped; the user's other engine stays (not the defaults).
        let l = load_str(
            "[[web.engines]]\nkeyword = \"ddg\"\nname = \"DuckDuckGo\"\nurl = \"https://duckduckgo.com/?q={query}\"\n\
             [[web.engines]]\nkeyword = \"x\"\nurl = \"https://example.internal/?q={query}\"\n",
        );
        let kept: Vec<_> = l
            .config
            .web
            .engines
            .iter()
            .map(|e| e.keyword.as_str())
            .collect();
        assert_eq!(kept, ["ddg"], "{:#?}", l.diagnostics);
        assert_eq!(l.diagnostics[0].path, "web.engines[1]");
        assert_eq!(l.diagnostics[0].severity, Severity::Error);
        // A typo keeps the exclusions and the other keys.
        let l =
            load_str("[files]\nexclude = ['C:\\Privat']\npreview = false\npreview_text = false\n");
        assert_eq!(
            l.config.files.exclude,
            [r"C:\Privat"],
            "{:#?}",
            l.diagnostics
        );
        assert!(!l.config.files.preview_text);
        assert_eq!(l.diagnostics[0].path, "files.preview");
        assert_eq!(l.diagnostics[0].severity, Severity::Warning);
        // A wrong type drops only that key.
        let l = load_str("[obsidian]\nfull_text = \"yes\"\nexclude_folders = [\"Privat\"]\n");
        assert_eq!(l.config.obsidian.exclude_folders, ["Privat"]);
        assert!(
            l.config.obsidian.full_text,
            "the default for the broken key"
        );
        assert_eq!(l.diagnostics[0].path, "obsidian.full_text");
        // A section that is no table at all falls back to its defaults.
        let l = load_str("files = 3\n");
        assert!(l.config.files.preview_text);
        assert!(
            l.diagnostics[0].message.contains("defaults"),
            "{:?}",
            l.diagnostics
        );
    }

    #[test]
    fn vault_paths_are_checked_without_touching_the_disk() {
        // A missing folder is no mistake of the file (a share may be offline); the indexer looks
        // for it in the background. A relative path is.
        // A share path (UNC) is a full path only on Windows; elsewhere a mounted share stands in.
        let share = if cfg!(windows) {
            r"\\192.0.2.1\vault"
        } else {
            "/mnt/192.0.2.1/vault"
        };
        let gone = if cfg!(windows) {
            "C:/does/not/exist"
        } else {
            "/does/not/exist"
        };
        let text = format!(
            "[[obsidian.vaults]]\npath = '{gone}'\nname = \"Gone\"\n\
             [[obsidian.vaults]]\npath = '{share}'\n\
             [[obsidian.vaults]]\npath = 'Notes'\n"
        );
        let l = load_str(&text);
        assert_eq!(l.config.obsidian.vaults.len(), 3, "kept");
        assert_eq!(l.diagnostics.len(), 1, "{:#?}", l.diagnostics);
        assert_eq!(l.diagnostics[0].path, "obsidian.vaults[2].path");
        assert_eq!(l.diagnostics[0].severity, Severity::Warning);
    }

    #[test]
    fn out_of_range_values_are_clamped() {
        let l = load_str(
            "[appearance]\nwidth = 100\nfont_scale = 9.0\n[search]\ntimeout = \"1ms\"\nmax_results = 9999\n",
        );
        assert_eq!(l.config.appearance.width, 480);
        assert!((l.config.appearance.font_scale - 1.5).abs() < f32::EPSILON);
        assert_eq!(l.config.search.timeout.to_string(), "100ms");
        assert_eq!(l.config.search.max_results, 500);
        assert_eq!(l.diagnostics.len(), 4, "{:#?}", l.diagnostics);
        assert!(
            l.diagnostics
                .iter()
                .all(|d| d.severity == Severity::Warning)
        );
        assert_eq!(l.diagnostics[0].line, Some(2));
        assert!(l.diagnostics[0].message.contains("outside 480–1600"));
    }

    #[test]
    fn vault_needs_credentials() {
        let l = load_str("[vault]\nurl = \"https://v.example.internal\"\n");
        assert!(l.config.vault.is_none());
        assert!(l.diagnostics[0].message.contains("needs `token`"));
        assert!(l.diagnostics[0].message.ends_with("Vault is disabled"));

        let l =
            load_str("[vault]\nurl = \"https://v.example.internal\"\ntoken = \"vault:kv/x#t\"\n");
        assert!(l.config.vault.is_none());
        assert!(
            l.diagnostics[0]
                .message
                .contains("cannot itself come from Vault")
        );

        let l = load_str(
            "[vault]\nurl = \"https://v.example.internal\"\nauth = \"approle\"\nrole_id = \"r\"\nsecret_id = \"credman:scry/approle\"\n",
        );
        assert!(l.config.vault.is_some(), "{:?}", l.diagnostics);
    }

    #[test]
    fn bad_fingerprint_disables_vault() {
        let l = load_str(
            "[vault]\nurl = \"https://v.example.internal\"\ntoken = \"credman:t\"\n[vault.tls]\nfingerprint_sha256 = \"abc\"\n",
        );
        assert!(l.config.vault.is_none());
        assert_eq!(l.diagnostics[0].path, "vault.tls.fingerprint_sha256");
    }

    #[test]
    fn insecure_tls_warns() {
        let l = load_str(
            "[vault]\nurl = \"https://v.example.internal\"\ntoken = \"credman:t\"\n[vault.tls]\ninsecure_skip_verify = true\n",
        );
        assert!(l.config.vault.is_some());
        assert_eq!(l.diagnostics[0].severity, Severity::Warning);
        assert_eq!(l.diagnostics[0].line, Some(5));
    }

    #[test]
    fn provider_keyword_checks() {
        let l = load_str(
            "[providers.files]\nkeyword = \"a b\"\n[providers.apps]\nkeyword = \"x\"\n[providers.calc]\nkeyword = \"X\"\nweight = 50.0\n",
        );
        assert!(l.config.providers["files"].keyword.is_none());
        assert_eq!(l.config.providers["calc"].weight, Some(3.0));
        let msgs: Vec<_> = l.diagnostics.iter().map(|d| d.message.as_str()).collect();
        assert!(
            msgs.iter().any(|m| m.contains("must not contain spaces")),
            "{msgs:?}"
        );
        assert!(
            msgs.iter()
                .any(|m| m.contains("also used by provider `apps`")),
            "{msgs:?}"
        );
    }

    #[test]
    fn log_filters() {
        for ok in ["info", "scry_core=debug,info", "WARN", " off "] {
            assert!(super::check_log_filter(ok).is_ok(), "{ok}");
        }
        for bad in ["", "verbose", "scry=loud", "=info", "a b=info"] {
            assert!(super::check_log_filter(bad).is_err(), "{bad}");
        }
        let l = load_str("[general]\nlog_level = \"verbose\"\n");
        assert_eq!(l.config.general.log_level, "info");
        assert_eq!(l.diagnostics[0].line, Some(2));
    }

    #[test]
    fn plain_http_vault_warns() {
        let l = load_str(
            "[vault]\nurl = \"http://vault.example.internal:8200\"\ntoken = \"credman:t\"\n",
        );
        assert!(l.config.vault.is_some());
        assert!(
            l.diagnostics[0].message.contains("unencrypted"),
            "{:?}",
            l.diagnostics
        );
        let l = load_str("[vault]\nurl = \"http://127.0.0.1:8200\"\ntoken = \"credman:t\"\n");
        assert!(l.diagnostics.is_empty());
    }

    #[test]
    fn unknown_keys_in_sections_get_suggestions() {
        let l = load_str("[general]\nautostrat = true\n");
        assert!(
            l.diagnostics[0]
                .message
                .contains("did you mean `autostart`"),
            "{}",
            l.diagnostics[0].message
        );
        let l = load_str("[general]\nzzzzzz = 1\n");
        assert!(
            l.diagnostics[0].message.contains("known keys:"),
            "{}",
            l.diagnostics[0].message
        );
    }
    #[test]
    fn never_confirm_warns() {
        let l = load_str("[actions]\nconfirm = \"never\"\n");
        assert_eq!(l.diagnostics.len(), 1);
    }

    #[test]
    fn repairs_have_codes_and_values() {
        let l = load_str("[appearance]\nwidth = 100\n");
        let d = &l.diagnostics[0];
        assert_eq!(d.code, Some("out-of-range"));
        let args: Vec<_> = d.args.iter().map(|(k, v)| (*k, v.as_str())).collect();
        assert_eq!(
            args,
            [
                ("max", "1600"),
                ("min", "480"),
                ("used", "480"),
                ("value", "100")
            ]
        );

        // The error that switches Vault off names it, not a warning reported after it.
        let l = load_str(
            "[vault]\nurl = \"https://v.example.internal\"\ntimeout = \"5m\"\n[vault.tls]\ninsecure_skip_verify = true\n",
        );
        let codes: Vec<_> = l.diagnostics.iter().map(|d| d.code).collect();
        assert_eq!(
            codes,
            [
                Some("vault-token-missing"),
                Some("out-of-range"),
                Some("tls-insecure")
            ]
        );
        assert_eq!(l.diagnostics[0].effects, ["vault-disabled"]);
        assert!(l.diagnostics[1].effects.is_empty());

        let l = load_str(
            "[providers.files]\nkeyword = \"x\"\n[providers.calc]\nkeyword = \"X\"\n[[integrations.services]]\nname = \"a\"\nurl = \"https://a.example.internal\"\nkeyword = \"x\"\n",
        );
        let shared: Vec<_> = l
            .diagnostics
            .iter()
            .filter(|d| d.code == Some("keyword-shared-provider"))
            .collect();
        assert_eq!(shared.len(), 2, "{:#?}", l.diagnostics);
        assert_eq!(shared[0].args["id"], "files");
        assert_eq!(shared[0].args["keyword"], "x");

        let l = load_str(
            "[[integrations.services]]\nname = \"a\"\nurl = \"https://a.example.internal\"\ntls = { fingerprint_sha256 = \"abc\", insecure_skip_verify = true }\n",
        );
        assert_eq!(l.diagnostics[0].code, Some("invalid-fingerprint"));
        assert_eq!(l.diagnostics[0].effects, ["entry-skipped"]);
        assert_eq!(l.diagnostics[0].args["entry"], "a");
    }

    #[test]
    fn validate_config_on_code_built_config() {
        let mut c = crate::Config::default();
        c.appearance.visible_results = 99;
        let d = super::validate_config(&mut c);
        assert_eq!(c.appearance.visible_results, 20);
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].line, None);
    }
}

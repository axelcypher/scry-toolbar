// Which fields a form shows, in which group, and where a field takes its choices from.
//
// The schema says what may be written into scry.toml; these rules say what is worth showing:
// a field only appears where it has an effect for this entry (no "mode" for a system without
// actions, no token for AppRole sign-in, no TLS settings for an http:// address), and a value
// that is set but has no effect is listed apart so it can be removed.

import type { FieldInfo } from './schema';
import type { FormContext } from './context';
import type { TextKey } from './texts';

/**
 * The integration types whose results have actions that change the system (`mode` matters).
 * The same as `actions: true` in the `Kind` of each module of `crates/integrations` (a test
 * compares them).
 */
const WITH_ACTIONS = new Set([
  'ArgoCdConfig',
  'HomeAssistantConfig',
  'KomodoConfig',
  'KubernetesConfig',
  'OpnsenseConfig',
  'ProxmoxConfig',
  'UnifiConfig',
]);

/** The integration entry types (`[[integrations.<kind>]]`). */
export function isIntegration(type: string): boolean {
  return type.endsWith('Config') && type !== 'AiTool';
}

/**
 * What the type of an entry does not say about it. For the settings of a search source:
 * whether its actions change something (`ProviderInfo.changes` from the backend), so that its
 * read-only mode hides anything.
 */
export interface Facts {
  changes?: boolean;
}

type Entry = Record<string, unknown>;

const text = (v: unknown): string => (typeof v === 'string' ? v.trim() : '');

/** TLS settings only matter for https:// addresses (an empty optional address is https). */
function usesTls(entry: Entry, urlOptional: boolean): boolean {
  const url = text(entry.url).toLowerCase();
  return url.startsWith('https://') || (urlOptional && url === '');
}

/** Whether a switch `key` of `entry` is on (`on` when unset). */
const on = (entry: Entry | undefined, key = 'enabled'): boolean => entry?.[key] !== false;

/** Fields of a type that never apply. */
function never(type: string): string[] {
  // All web applications are one search source: its keyword is set under "Sources".
  if (type === 'ServiceConfig') return ['keyword', 'mode'];
  // Twitch has a fixed https address, no status to poll and nothing to change.
  if (type === 'TwitchConfig') return ['mode', 'poll_interval', 'tls'];
  if (isIntegration(type) && !WITH_ACTIONS.has(type)) return ['mode'];
  return [];
}

/** Whether `key` applies to `entry` of `type` (fields not listed always apply). */
function applies(type: string, key: string, entry: Entry, facts: Facts): boolean {
  if (type === 'ProviderSettings' && key === 'mode') return facts.changes === true;
  if (type === 'Vault') {
    const approle = entry.auth === 'approle';
    if (key === 'token') return !approle;
    if (key === 'role_id' || key === 'secret_id' || key === 'approle_mount') return approle;
    if (key === 'tls') return usesTls(entry, false);
  }
  // A web application is only ever asked by its health check: without one, the interval, the
  // time limit and TLS have nothing to apply to.
  if (type === 'ServiceConfig' && ['poll_interval', 'timeout', 'tls'].includes(key)) {
    return on(entry.health as Entry | undefined) && (key !== 'tls' || usesTls(entry, false));
  }
  if (type === 'HealthCheck' && (key === 'path' || key === 'expect_status')) return on(entry);
  // Chatterino's path matters only when it is the chat.
  if (type === 'TwitchConfig' && key === 'chatterino') return entry.chat === 'chatterino';
  if (isIntegration(type) && key === 'tls') return usesTls(entry, type === 'GithubConfig');
  // The half-life weighs past choices: without "prefer frequently used" there are none to weigh.
  if (type === 'Search' && key === 'frecency_half_life') return entry.frecency !== false;
  if (type === 'Ai' && key !== 'enabled') {
    // Without the AI tools, none of their settings does anything.
    if (!on(entry)) return false;
    const claude = on(entry.claude as Entry | undefined);
    const codex = on(entry.codex as Entry | undefined);
    // The default program only chooses between two programs that are both offered.
    if (key === 'default_tool') return claude && codex;
    // Reading files is a setting of Codex: it applies only while Codex is offered.
    if (key === 'codex_read_files') return codex;
  }
  // The program and the model of a tool that is not offered are never used.
  if (type === 'AiTool' && (key === 'path' || key === 'model')) return on(entry);
  return true;
}

/** Fields shown under "Advanced" (folded) rather than with the main ones. */
function advanced(type: string): string[] {
  if (type === 'Vault') return ['namespace', 'cache_ttl', 'timeout', 'tls'];
  if (isIntegration(type)) return ['keyword', 'mode', 'poll_interval', 'timeout', 'tls'];
  return [];
}

export interface Arranged {
  main: FieldInfo[];
  advanced: FieldInfo[];
  /** Set in the file, but without effect for this entry. */
  unused: FieldInfo[];
}

/** Set in the file with a value of its own (a value equal to the default changes nothing). */
function isSet(f: FieldInfo, v: unknown): boolean {
  if (v === undefined || v === null) return false;
  if (Array.isArray(v) && v.length === 0 && f.default === undefined) return false;
  return f.default === undefined || JSON.stringify(v) !== JSON.stringify(f.default);
}

/** Splits the fields of an entry into what is shown, folded and set without effect. */
export function arrange(type: string, fields: FieldInfo[], entry: Entry, facts: Facts = {}): Arranged {
  const out: Arranged = { main: [], advanced: [], unused: [] };
  const fold = advanced(type);
  const skip = never(type);
  for (const f of fields) {
    const shown = !skip.includes(f.key) && applies(type, f.key, entry, facts);
    if (!shown) {
      if (isSet(f, entry[f.key])) out.unused.push(f);
    } else if (fold.includes(f.key)) {
      out.advanced.push(f);
    } else {
      out.main.push(f);
    }
  }
  return out;
}

export interface Choice {
  value: string;
  label: string;
}

/** Where a field takes its values from: a fixed set or what Scry knows. */
export interface Choices {
  options: Choice[];
  /** Another value may be typed (shown as "Other …"). */
  custom: boolean;
  /** Text for the empty value, when it has a meaning of its own. */
  empty?: TextKey;
  /** For a list: what applies while it is empty. The first choice starts from these. */
  defaults?: string[];
}

const LOG_LEVELS = ['error', 'warn', 'info', 'debug', 'trace'];

/**
 * The Home Assistant domains searched when the list is empty (`DEFAULT_DOMAINS` in
 * `crates/integrations/src/homeassistant.rs`; a test compares them).
 */
export const HA_DEFAULT_DOMAINS = [
  'light',
  'switch',
  'fan',
  'cover',
  'climate',
  'media_player',
  'scene',
  'script',
  'automation',
  'input_boolean',
  'lock',
  'vacuum',
];

/** Home Assistant entity domains that can be searched (the defaults first). */
export const HA_DOMAINS = [
  ...HA_DEFAULT_DOMAINS,
  'button',
  'input_button',
  'number',
  'input_number',
  'select',
  'input_select',
  'sensor',
  'binary_sensor',
  'camera',
  'person',
  'device_tracker',
  'alarm_control_panel',
  'humidifier',
  'water_heater',
  'siren',
  'valve',
  'lawn_mower',
  'update',
];

/**
 * The keywords the search knows: of the sources Scry runs and of the web search engines. A
 * source that is switched off answers nothing, so its keyword is no fallback.
 */
function keywords(ctx: FormContext): Choice[] {
  const seen = new Map<string, string>();
  for (const p of ctx.providers()) {
    if (p.enabled && p.keyword) seen.set(p.keyword, `${p.keyword} – ${p.info.name}`);
  }
  const web = (ctx.config().web as Entry | undefined)?.engines;
  if (Array.isArray(web)) {
    for (const e of web as Entry[]) {
      const k = text(e.keyword);
      if (k && !seen.has(k)) seen.set(k, `${k} – ${text(e.name) || k}`);
    }
  }
  return [...seen.entries()].map(([value, label]) => ({ value, label })).sort((a, b) => a.value.localeCompare(b.value));
}

/** The choices of a field, or `null` for a free text field. */
export function choicesOf(type: string, key: string, ctx: FormContext): Choices | null {
  if (type === 'General' && key === 'log_level') {
    return { options: LOG_LEVELS.map((l) => ({ value: l, label: l })), custom: true };
  }
  if (type === 'Search' && key === 'fallback') {
    return { options: keywords(ctx), custom: true, empty: 'empty.off' };
  }
  if (type === 'HomeAssistantConfig' && key === 'domains') {
    return { options: HA_DOMAINS.map((d) => ({ value: d, label: d })), custom: true, defaults: HA_DEFAULT_DOMAINS };
  }
  return null;
}

/** A value Scry found by itself for an empty field (shown instead of "not set"). */
export function detectedOf(type: string, key: string, ctx: FormContext): string | null {
  if (type === 'Files' && key === 'everything') return ctx.localStatus()?.everything.program ?? null;
  return null;
}

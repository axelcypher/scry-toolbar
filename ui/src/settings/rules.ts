// Which fields a form shows, in which group, and where a field takes its choices from.
//
// The schema says what may be written into scry.toml; these rules say what is worth showing:
// a field only appears where it has an effect for this entry (no "mode" for a system without
// actions, no token for AppRole sign-in, no TLS settings for an http:// address), and a value
// that is set but has no effect is listed apart so it can be removed.

import type { FieldInfo } from './schema';
import type { FormContext } from './context';
import type { TextKey } from './texts';

/** The integration types whose results have actions that change the system (`mode` matters). */
const WITH_ACTIONS = new Set([
  'ArgoCdConfig',
  'HomeAssistantConfig',
  'KomodoConfig',
  'KubernetesConfig',
  'OpnsenseConfig',
  'ProxmoxConfig',
  'UnifiConfig',
]);

/** Keys of the integration kinds with such actions (`[[integrations.<key>]]`). */
const KEYS_WITH_ACTIONS = new Set(['argocd', 'homeassistant', 'komodo', 'kubernetes', 'opnsense', 'proxmox', 'unifi']);

/**
 * Whether the search source `id` has actions that change something, so its read-only mode
 * matters: the system commands, and the instances (`<kind>.<name>`) of integrations with
 * actions. Applications, files, notes, the calculator and web searches only open or copy.
 */
export function sourceChangesSystems(id: string): boolean {
  if (id === 'system') return true;
  const dot = id.indexOf('.');
  return dot > 0 && KEYS_WITH_ACTIONS.has(id.slice(0, dot));
}

/** The integration entry types (`[[integrations.<kind>]]`). */
export function isIntegration(type: string): boolean {
  return type.endsWith('Config') && type !== 'AiTool';
}

type Entry = Record<string, unknown>;

const text = (v: unknown): string => (typeof v === 'string' ? v.trim() : '');

/** TLS settings only matter for https:// addresses (an empty optional address is https). */
function usesTls(entry: Entry, urlOptional: boolean): boolean {
  const url = text(entry.url).toLowerCase();
  return url.startsWith('https://') || (urlOptional && url === '');
}

/** Whether a service's health check runs (the default is on). */
function healthOn(entry: Entry): boolean {
  const health = entry.health as Entry | null | undefined;
  return health?.enabled !== false;
}

/** Fields of a type that never apply. */
function never(type: string): string[] {
  if (isIntegration(type) && !WITH_ACTIONS.has(type)) return ['mode'];
  return [];
}

/** Whether `key` applies to `entry` of `type` (fields not listed always apply). `subject` names
 * what the entry is about where the type alone does not say (the id of a search source). */
function applies(type: string, key: string, entry: Entry, subject?: string): boolean {
  if (type === 'ProviderSettings' && key === 'mode') return subject !== undefined && sourceChangesSystems(subject);
  if (type === 'Vault') {
    const approle = entry.auth === 'approle';
    if (key === 'token') return !approle;
    if (key === 'role_id' || key === 'secret_id' || key === 'approle_mount') return approle;
    if (key === 'tls') return usesTls(entry, false);
  }
  if (isIntegration(type) && key === 'tls') return usesTls(entry, type === 'GithubConfig');
  // How long the audit log is kept matters only while there is one.
  if (type === 'Actions' && key === 'audit_retention') return entry.audit_log !== false;
  // The half-life weighs past choices: without "prefer frequently used" there are none to weigh.
  if (type === 'Search' && key === 'frecency_half_life') return entry.frecency !== false;
  // Reading files is a setting of Codex: it applies only while Codex is switched on.
  if (type === 'Ai' && key === 'codex_read_files') return (entry.codex as Entry | undefined)?.enabled !== false;
  if (type === 'ServiceConfig' && ['poll_interval', 'timeout', 'tls'].includes(key)) {
    return healthOn(entry) && (key !== 'tls' || usesTls(entry, false));
  }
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
  return f.default === undefined || JSON.stringify(v) !== JSON.stringify(f.default);
}

/** Splits the fields of an entry into what is shown, folded and set without effect. */
export function arrange(type: string, fields: FieldInfo[], entry: Entry, subject?: string): Arranged {
  const out: Arranged = { main: [], advanced: [], unused: [] };
  const fold = advanced(type);
  const skip = never(type);
  for (const f of fields) {
    const shown = !skip.includes(f.key) && applies(type, f.key, entry, subject);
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

/** Where a text field takes its values from: a fixed set or what Scry knows. */
export interface Choices {
  options: Choice[];
  /** Another value may be typed (shown as "Other …"). */
  custom: boolean;
  /** Text for the empty value, when it has a meaning of its own. */
  empty?: TextKey;
}

const LOG_LEVELS = ['error', 'warn', 'info', 'debug', 'trace'];

/** Home Assistant entity domains that can be searched (the defaults first). */
export const HA_DOMAINS = [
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

/** The keywords the search knows: of the sources Scry runs and of the web search engines. */
function keywords(ctx: FormContext): Choice[] {
  const seen = new Map<string, string>();
  for (const p of ctx.providers()) {
    if (p.keyword) seen.set(p.keyword, `${p.keyword} – ${p.info.name}`);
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
    return { options: HA_DOMAINS.map((d) => ({ value: d, label: d })), custom: true };
  }
  return null;
}

/** A value Scry found by itself for an empty field (shown instead of "not set"). */
export function detectedOf(type: string, key: string, ctx: FormContext): string | null {
  if (type === 'Files' && key === 'everything') return ctx.localStatus()?.everything.program ?? null;
  return null;
}

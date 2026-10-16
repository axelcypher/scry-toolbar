// Where a diagnostic points, in words: `integrations.homeassistant[0].token` becomes
// "Integrationen › Home Assistant › „ha“ › Token", with the labels of the settings window.

import type { Lang } from '../lib/i18n';
import type { JsonSchema } from '../lib/ipc';
import { fieldLabel } from './labels';
import { resolve, unwrapOptional } from './schema';
import { tx, type TextKey } from './texts';

type Segment = string | number;

function segments(path: string): Segment[] {
  const out: Segment[] = [];
  for (const m of path.matchAll(/([^.[\]]+)|\[(\d+)\]/g)) {
    out.push(m[2] !== undefined ? Number(m[2]) : m[1]!);
  }
  return out;
}

/** The name of the `$defs` type a node refers to, after unwrapping `Option<T>`. */
function typeName(node: JsonSchema): string | null {
  const inner = unwrapOptional(node).inner;
  return inner.$ref?.replace('#/$defs/', '') ?? null;
}

/** Labels of the sections at the top of the file (their names in the navigation; the local
 * sources share a page). */
const SECTIONS: Record<string, TextKey[]> = {
  general: ['nav.general'],
  appearance: ['nav.appearance'],
  search: ['nav.search'],
  actions: ['nav.actions'],
  providers: ['nav.providers'],
  integrations: ['nav.integrations'],
  vault: ['nav.vault'],
  ai: ['nav.ai'],
  web: ['nav.local', 'local.web'],
  files: ['nav.local', 'local.files'],
  apps: ['nav.local', 'local.apps'],
  obsidian: ['nav.local', 'local.obsidian'],
};

/** Names of sources (`[providers.<id>]`) that have a label of their own. */
const PROVIDERS: Record<string, TextKey> = {
  web: 'local.web',
  files: 'local.files',
  apps: 'local.apps',
  obsidian: 'local.obsidian',
};

/**
 * `path` of a diagnostic in the words of the settings window. Entries of a list are named by
 * their `name` in `config` where they have one. Unknown parts stay as they are.
 */
export function describePath(path: string, root: JsonSchema | null, config: unknown, lang: Lang): string {
  if (!root || path === '') return path;
  const parts: string[] = [];
  let node: JsonSchema | null = root;
  let type = root.title ?? 'Config';
  let value: unknown = config;
  let previous: string | null = null;
  for (const seg of segments(path)) {
    if (typeof seg === 'number') {
      const name = (value as Record<string, unknown>[] | undefined)?.[seg]?.name;
      parts.push(typeof name === 'string' && name !== '' ? (lang === 'de' ? `„${name}“` : `"${name}"`) : tx('entry.n', { n: seg + 1 }));
      value = (value as unknown[] | undefined)?.[seg];
      const items: JsonSchema | undefined = node ? resolve(unwrapOptional(node).inner, root).items : undefined;
      node = items ?? null;
      type = (items && typeName(items)) ?? type;
      continue;
    }
    const section = parts.length === 0 ? SECTIONS[seg] : undefined;
    const provider = previous === 'providers' ? PROVIDERS[seg] : undefined;
    if (section) parts.push(...section.map((k) => tx(k)));
    else if (previous === 'providers') parts.push(provider ? tx(provider) : seg);
    else parts.push(fieldLabel(type, seg, lang));
    previous = seg;
    value = (value as Record<string, unknown> | undefined)?.[seg];
    const props: Record<string, JsonSchema> | undefined = node ? resolve(unwrapOptional(node).inner, root).properties : undefined;
    const next: JsonSchema | undefined = props?.[seg];
    node = next ?? null;
    if (next) type = typeName(next) ?? type;
  }
  return parts.join(' › ');
}

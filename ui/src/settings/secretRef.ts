// Secret references (`credman:<name>`, `env:<NAME>`, `vault:<mount>/<path>#<field>`): splitting,
// the sources a field may use, and what is wrong with one. The rules are those of
// `scry_config::SecretRef`, so a problem shows at the field before saving.

import type { TextKey } from './texts';

export type SecretScheme = 'credman' | 'env' | 'vault';

const SCHEMES: readonly SecretScheme[] = ['credman', 'env', 'vault'];

/** The sources a field of `type` may use: the Vault connection's own sign-in cannot come from Vault. */
export function secretSchemes(type: string): SecretScheme[] {
  return type === 'Vault' ? ['credman', 'env'] : [...SCHEMES];
}

/**
 * The Vault source an empty credential field reads, as the field shows it (the rule shared by
 * the Latinum apps): its standard (`apps/server/{name}/api-scry#TOKEN`) with the instance name
 * (`apps/server/k3s/api-scry#TOKEN`), as `scry_config::standard`. Castellan fills the entry of
 * the same name with `/` for `#`, which only the page "Credentials" shows. `{name}` stays while
 * the name is still empty; `null` for a name that cannot be part of a path (no standard then).
 */
export function standardSource(standard: string, name: string): string | null {
  let source = standard;
  if (standard.includes('{name}')) {
    const n = name.trim();
    if (n !== '') {
      if (n === '.' || n === '..' || !/^[A-Za-z0-9_.-]+$/.test(n)) return null;
      source = standard.replace('{name}', n);
    }
  }
  return source;
}

const SEGMENT = /^[A-Za-z0-9_.-]+$/;
const segmentOk = (s: string): boolean => SEGMENT.test(s) && s !== '.' && s !== '..';

/**
 * The Vault source (`apps/<path>#<FIELD>`) of a Credential Manager name under the rule shared by
 * the Latinum apps (`apps/<path>/<FIELD>`: first part exactly `apps`, at least three parts, path
 * 1–8 parts not starting with `data/`, field at most 64 characters, each part of
 * `[A-Za-z0-9_.-]`, at most 256 characters), as `scry_config::standard::credman_source`. Castellan
 * fills such an entry; any other name has none (`null`) and is kept by hand.
 */
export function credmanRuleSource(name: string): string | null {
  const parts = name.split('/');
  if (name.length > 256 || parts.length < 3 || parts[0] !== 'apps') return null;
  const field = parts[parts.length - 1] ?? '';
  const path = parts.slice(1, -1);
  if (path.length > 8 || (path.length > 1 && path[0] === 'data') || field.length > 64) return null;
  return path.every(segmentOk) && segmentOk(field) ? `apps/${path.join('/')}#${field}` : null;
}

/** Splits a reference; a value without a known source gives `scheme: null`. */
export function splitSecretRef(value: string): { scheme: SecretScheme | null; rest: string } {
  const i = value.indexOf(':');
  if (i < 0) return { scheme: null, rest: '' };
  const scheme = value.slice(0, i).trim().toLowerCase();
  return {
    scheme: (SCHEMES as readonly string[]).includes(scheme) ? (scheme as SecretScheme) : null,
    rest: value.slice(i + 1).trim(),
  };
}

/** What is wrong with `rest` for `scheme` (a text key), or null. */
export function secretRefProblem(scheme: SecretScheme, rest: string): TextKey | null {
  const r = rest.trim();
  switch (scheme) {
    case 'credman':
      if (r === '') return 'secret.problem.credman-empty';
      // As `scry_config::SecretRef`: at most 256 bytes of UTF-8, no control characters
      // (`char::is_control`: U+0000–U+001F and U+007F–U+009F).
      // eslint-disable-next-line no-control-regex
      if (new TextEncoder().encode(r).length > 256 || /[\u0000-\u001f\u007f-\u009f]/.test(r)) {
        return 'secret.problem.credman-long';
      }
      // A name under `apps/` is an entry Castellan fills: only under the rule. The Vault source
      // as the empty field shows it (`apps/<path>#<FIELD>`) names no such entry.
      if (/^apps[/#]/i.test(r) && credmanRuleSource(r) === null) return 'secret.problem.credman-apps';
      return null;
    case 'env':
      return /^[A-Za-z_][A-Za-z0-9_]*$/.test(r) ? null : 'secret.problem.env-name';
    case 'vault': {
      const hash = r.lastIndexOf('#');
      if (hash < 0 || r.slice(hash + 1).trim() === '') return 'secret.problem.vault-field';
      const segments = r
        .slice(0, hash)
        .split('/')
        .filter((s) => s.trim() !== '');
      // The HTTP API form `kv/data/<path>` names the same secret.
      const path = segments.length > 2 && segments[1] === 'data' ? segments.slice(2) : segments.slice(1);
      if (segments.length === 0 || path.length === 0) return 'secret.problem.vault-path';
      if (path.some((s) => s === '.' || s === '..')) return 'secret.problem.vault-dots';
      return null;
    }
  }
}

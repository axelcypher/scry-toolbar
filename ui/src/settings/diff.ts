// Turns an edited copy of the configuration into the edit operations the backend applies to
// scry.toml (see scry_config::edit). Only what changed is sent, so the comments and layout of
// everything else in the file stay untouched.

import type { EditOp, PathSegment } from '../lib/ipc';

type Json = null | boolean | number | string | Json[] | { [key: string]: Json };

function isObject(v: unknown): v is Record<string, unknown> {
  return typeof v === 'object' && v !== null && !Array.isArray(v);
}

function isEmpty(v: unknown): boolean {
  return v === undefined || v === null || v === '';
}

function isUnset(v: unknown): boolean {
  return v === undefined || v === null;
}

/**
 * Deep equality for JSON values, as [`diffOps`] sees them: a missing key and `null` are the same
 * (both mean "not set"), an empty text is a value of its own (`fallback = ""` switches the
 * fallback off).
 */
export function equal(a: unknown, b: unknown): boolean {
  if (a === b) return true;
  if (Array.isArray(a) && Array.isArray(b)) {
    return a.length === b.length && a.every((v, i) => equal(v, b[i]));
  }
  if (isObject(a) && isObject(b)) {
    const keys = new Set([...Object.keys(a), ...Object.keys(b)]);
    for (const k of keys) {
      if (!equal(isUnset(a[k]) ? undefined : a[k], isUnset(b[k]) ? undefined : b[k])) return false;
    }
    return true;
  }
  return false;
}

/** Removes empty values (undefined, null, '') recursively; the file only keeps what is set. */
export function prune(v: unknown): unknown {
  if (Array.isArray(v)) return v.map(prune);
  if (isObject(v)) {
    const out: Record<string, unknown> = {};
    for (const [k, val] of Object.entries(v)) {
      if (!isEmpty(val)) out[k] = prune(val);
    }
    return out;
  }
  return v;
}

/**
 * Edit operations that turn `before` into `after`.
 *
 * * Scalars and arrays of scalars are set as a whole when they differ.
 * * Objects are compared key by key; a key that became unset (`null`) is removed, so its default
 *   applies again. An empty text is a value: the form sends it only where empty switches
 *   something off (`search.fallback`).
 * * Arrays of objects (integration entries) are compared entry by entry; extra entries are
 *   appended, missing ones removed from the end backwards (so indices stay valid).
 */
export function diffOps(before: unknown, after: unknown, path: PathSegment[] = []): EditOp[] {
  if (equal(before, after)) return [];
  if (isUnset(after)) return path.length ? [{ path }] : [];
  // An empty text where nothing was set changes nothing.
  if (after === '' && isUnset(before)) return [];
  if (isObject(before) && isObject(after)) {
    const ops: EditOp[] = [];
    const keys = new Set([...Object.keys(before), ...Object.keys(after)]);
    for (const k of keys) {
      ops.push(...diffOps(before[k], after[k], [...path, k]));
    }
    return ops;
  }
  if (
    Array.isArray(before) &&
    Array.isArray(after) &&
    after.length > 0 &&
    after.every(isObject) &&
    before.every(isObject)
  ) {
    const ops: EditOp[] = [];
    const common = Math.min(before.length, after.length);
    for (let i = 0; i < common; i++) ops.push(...diffOps(before[i], after[i], [...path, i]));
    for (let i = common; i < after.length; i++) ops.push({ path: [...path, i], value: prune(after[i]) as Json });
    for (let i = before.length - 1; i >= after.length; i--) ops.push({ path: [...path, i] });
    return ops;
  }
  // The last entry of a list was removed: write an empty list. Dropping the key would bring back
  // the defaults of lists that have some (the built-in web search engines).
  return [{ path, value: prune(after) as Json }];
}

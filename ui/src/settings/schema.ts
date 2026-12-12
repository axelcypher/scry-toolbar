// Interpretation of the JSON schema of scry.toml for the generated forms.

import type { JsonSchema } from '../lib/ipc';

export interface EnumOption {
  value: string;
  description?: string;
}

export type FieldKind =
  | { kind: 'bool' }
  | { kind: 'enum'; options: EnumOption[]; type?: string }
  | { kind: 'integer'; min?: number; max?: number }
  | { kind: 'number'; min?: number; max?: number }
  | { kind: 'string' }
  | { kind: 'duration' }
  | { kind: 'hotkey' }
  | { kind: 'color' }
  | { kind: 'secret' }
  | { kind: 'url' }
  /** A list of texts, or of whole numbers (`expect_status`) with their range. */
  | { kind: 'list'; item?: { kind: 'integer'; min?: number; max?: number } }
  | { kind: 'objects'; schema: JsonSchema; type: string }
  | { kind: 'object'; schema: JsonSchema; type?: string }
  | { kind: 'unknown' };

export interface FieldInfo {
  key: string;
  field: FieldKind;
  /** The value may be left empty (`Option<T>` or a default exists). */
  optional: boolean;
  required: boolean;
  description?: string;
  default?: unknown;
  /** An empty text switches the feature off (`fallback = ""`) instead of restoring the default. */
  emptyDisables?: boolean;
  /** A path (or a list of paths): chosen in a dialog, or typed inside a vault (`relative`). */
  path?: 'folder' | 'program' | 'relative';
  /** The range of a duration the loader accepts (`["100ms", "30s"]`). */
  range?: [string, string];
  /** A credential field: its standard source in Vault (`apps/server/{name}/api-scry#TOKEN`). */
  standard?: string;
}

/** Follows `$ref`s into `$defs` of `root`. */
export function resolve(schema: JsonSchema, root: JsonSchema): JsonSchema {
  let current = schema;
  for (let i = 0; i < 16 && current.$ref; i++) {
    const name = current.$ref.replace('#/$defs/', '');
    const target = root.$defs?.[name];
    if (!target) break;
    // Keep the description and default of the referencing node.
    current = { ...target, description: current.description ?? target.description, default: current.default ?? target.default, title: name };
  }
  return current;
}

/** Splits `Option<T>` (`anyOf: [T, null]` or `type: [t, "null"]`) into T and nullability. */
export function unwrapOptional(schema: JsonSchema): { inner: JsonSchema; nullable: boolean } {
  if (schema.anyOf && schema.anyOf.length === 2) {
    const other = schema.anyOf.find((s) => s.type !== 'null');
    if (other && schema.anyOf.some((s) => s.type === 'null')) {
      return { inner: { ...other, description: schema.description ?? other.description }, nullable: true };
    }
  }
  if (Array.isArray(schema.type) && schema.type.includes('null')) {
    const rest = schema.type.filter((t) => t !== 'null');
    return { inner: { ...schema, type: rest.length === 1 ? rest[0] : rest }, nullable: true };
  }
  return { inner: schema, nullable: false };
}

function enumOptions(schema: JsonSchema): EnumOption[] | null {
  const out: EnumOption[] = [];
  const collect = (s: JsonSchema): boolean => {
    if (s.enum) {
      for (const v of s.enum) if (typeof v === 'string') out.push({ value: v });
      return true;
    }
    if (typeof s.const === 'string') {
      out.push({ value: s.const, ...(s.description ? { description: s.description } : {}) });
      return true;
    }
    return false;
  };
  if (schema.oneOf && schema.oneOf.every(collect)) return out;
  if (schema.enum) {
    collect(schema);
    return out;
  }
  return null;
}

const SPECIAL: Record<string, FieldKind['kind']> = {
  Duration: 'duration',
  Hotkey: 'hotkey',
  Color: 'color',
  SecretRef: 'secret',
  HttpUrl: 'url',
};

/** The kind of form field for a schema node. */
export function kindOf(schema: JsonSchema, root: JsonSchema): { field: FieldKind; nullable: boolean } {
  const { inner, nullable } = unwrapOptional(schema);
  const refName = inner.$ref?.replace('#/$defs/', '');
  if (refName && SPECIAL[refName]) {
    return { field: { kind: SPECIAL[refName] } as FieldKind, nullable };
  }
  const s = resolve(inner, root);
  const options = enumOptions(s);
  if (options) return { field: { kind: 'enum', options, ...(s.title ? { type: s.title } : {}) }, nullable };
  const type = Array.isArray(s.type) ? s.type[0] : s.type;
  switch (type) {
    case 'boolean':
      return { field: { kind: 'bool' }, nullable };
    case 'integer':
      return { field: { kind: 'integer', ...(s.minimum !== undefined ? { min: s.minimum } : {}), ...(s.maximum !== undefined ? { max: s.maximum } : {}) }, nullable };
    case 'number':
      return { field: { kind: 'number', ...(s.minimum !== undefined ? { min: s.minimum } : {}), ...(s.maximum !== undefined ? { max: s.maximum } : {}) }, nullable };
    case 'string':
      return { field: { kind: 'string' }, nullable };
    case 'array': {
      // A list of tables (web engines, vaults) gets its own editor; anything else is a list of
      // texts or of whole numbers.
      const item = s.items ? resolve(unwrapOptional(s.items).inner, root) : undefined;
      if (item && (item.type === 'object' || item.properties) && item.title) {
        return { field: { kind: 'objects', schema: item, type: item.title }, nullable };
      }
      if (item?.type === 'integer') {
        const range = { ...(item.minimum !== undefined ? { min: item.minimum } : {}), ...(item.maximum !== undefined ? { max: item.maximum } : {}) };
        return { field: { kind: 'list', item: { kind: 'integer', ...range } }, nullable };
      }
      return { field: { kind: 'list' }, nullable };
    }
    case 'object':
      return { field: { kind: 'object', schema: s, ...(s.title ? { type: s.title } : {}) }, nullable };
    default:
      return { field: { kind: 'unknown' }, nullable };
  }
}

/** The fields of an object schema, in declaration order. */
export function fieldsOf(objectSchema: JsonSchema, root: JsonSchema): FieldInfo[] {
  const s = resolve(objectSchema, root);
  const required = new Set(s.required ?? []);
  return Object.entries(s.properties ?? {}).map(([key, prop]) => {
    const { field, nullable } = kindOf(prop, root);
    const info: FieldInfo = {
      key,
      field,
      optional: nullable || prop.default !== undefined || !required.has(key),
      required: required.has(key),
    };
    const description = prop.description ?? unwrapOptional(prop).inner.description;
    if (description) info.description = description;
    if (prop.default !== undefined) info.default = prop.default;
    if (prop['x-empty-disables'] === true) info.emptyDisables = true;
    if (prop['x-path']) info.path = prop['x-path'];
    if (prop['x-range']) info.range = prop['x-range'];
    if (prop['x-standard']) info.standard = prop['x-standard'];
    return info;
  });
}

/** Default values of an object schema (for new entries). */
export function defaultsOf(objectSchema: JsonSchema, root: JsonSchema): Record<string, unknown> {
  const out: Record<string, unknown> = {};
  for (const f of fieldsOf(objectSchema, root)) {
    if (f.default !== undefined) out[f.key] = structuredClone(f.default);
  }
  return out;
}

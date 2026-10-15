import { readFileSync } from 'node:fs';
import { resolve as resolvePath } from 'node:path';
import { describe, expect, it } from 'vitest';
import type { JsonSchema } from '../lib/ipc';
import { defaultsOf, fieldsOf, kindOf } from './schema';

// The real schema generated from the Rust model.
const root = JSON.parse(
  readFileSync(resolvePath(import.meta.dirname, '../../../schema/scry.schema.json'), 'utf8'),
) as JsonSchema;

const field = (section: string, key: string) =>
  fieldsOf(root.$defs![section]!, root).find((f) => f.key === key)!;

describe('schema interpretation', () => {
  it('recognises special value types', () => {
    expect(field('General', 'hotkey').field.kind).toBe('hotkey');
    expect(field('Search', 'timeout').field.kind).toBe('duration');
    expect(field('ServiceConfig', 'url').field.kind).toBe('url');
    const accent = field('Appearance', 'accent');
    expect(accent.field.kind).toBe('color');
    expect(accent.optional).toBe(true);
    expect(field('Vault', 'token').field.kind).toBe('secret');
  });

  it('collects enum options with descriptions', () => {
    const theme = field('Appearance', 'theme').field;
    expect(theme.kind).toBe('enum');
    if (theme.kind !== 'enum') return;
    expect(theme.options.map((o) => o.value).sort()).toEqual(['dark', 'light', 'system']);
    expect(theme.options.find((o) => o.value === 'system')?.description).toMatch(/Windows/);
  });

  it('knows numbers, lists, objects and required keys', () => {
    expect(field('Appearance', 'width').field.kind).toBe('integer');
    expect(field('Appearance', 'font_scale').field.kind).toBe('number');
    expect(field('ServiceConfig', 'aliases').field.kind).toBe('list');
    expect(field('ServiceConfig', 'tls').field.kind).toBe('object');
    expect(field('ServiceConfig', 'name').required).toBe(true);
    expect(field('ServiceConfig', 'poll_interval').optional).toBe(true);
  });

  it('provides defaults for new entries', () => {
    const d = defaultsOf(root.$defs!.ServiceConfig!, root);
    expect(d.enabled).toBe(true);
    expect(d.mode).toBe('full');
  });

  it('treats unknown shapes as unknown', () => {
    expect(kindOf({}, root).field.kind).toBe('unknown');
  });
});

describe('lists of tables', () => {
  it('get their own editor', () => {
    const root = JSON.parse(readFileSync(resolvePath(import.meta.dirname, '../../../schema/scry.schema.json'), 'utf8'));
    const web = fieldsOf(root.$defs.Web, root);
    expect(web.find((f) => f.key === 'engines')?.field).toMatchObject({ kind: 'objects', type: 'WebEngine' });
    const files = fieldsOf(root.$defs.Files, root);
    expect(files.find((f) => f.key === 'exclude')?.field.kind).toBe('list');
  });
});

import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';
import { fieldHelp, fieldLabel, fields } from './labels';

const schema = JSON.parse(readFileSync(resolve(import.meta.dirname, '../../../schema/scry.schema.json'), 'utf8'));

describe('labels', () => {
  it('every field of the schema has a German label and help text', () => {
    const missing: string[] = [];
    for (const [type, def] of Object.entries<{ properties?: Record<string, unknown> }>(schema.$defs)) {
      for (const key of Object.keys(def.properties ?? {})) {
        const entry = fields[`${type}.${key}`];
        if (!entry?.label.de || !entry.help?.de || !entry.help.en) missing.push(`${type}.${key}`);
      }
    }
    expect(missing).toEqual([]);
  });

  it('never mixes English schema descriptions into German', () => {
    expect(fieldHelp('Unknown', 'x', 'de', 'English text')).toBeUndefined();
    expect(fieldHelp('Unknown', 'x', 'en', 'English text')).toBe('English text');
    expect(fieldLabel('Unknown', 'some_key', 'de')).toBe('some key');
  });
});

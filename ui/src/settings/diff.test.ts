import { describe, expect, it } from 'vitest';
import { diffOps, equal, prune } from './diff';

describe('diffOps', () => {
  it('sends nothing for unchanged values', () => {
    const c = { general: { hotkey: 'Alt+Space', autostart: true } };
    expect(diffOps(c, structuredClone(c))).toEqual([]);
  });

  it('sets changed scalars by their path', () => {
    const before = { general: { hotkey: 'Alt+Space', autostart: true }, appearance: { width: 760 } };
    const after = { general: { hotkey: 'Ctrl+Space', autostart: true }, appearance: { width: 900 } };
    expect(diffOps(before, after)).toEqual([
      { path: ['general', 'hotkey'], value: 'Ctrl+Space' },
      { path: ['appearance', 'width'], value: 900 },
    ]);
  });

  it('removes keys that became empty and adds new sections whole', () => {
    const before = { appearance: { accent: '#ff0000' } };
    const after = { appearance: { accent: null }, vault: { url: 'https://v', token: 'credman:t', namespace: '' } };
    expect(diffOps(before, after)).toEqual([
      { path: ['appearance', 'accent'] },
      { path: ['vault'], value: { url: 'https://v', token: 'credman:t' } },
    ]);
  });

  it('diffs integration entries one by one', () => {
    const a = { name: 'a', url: 'https://a' };
    const b = { name: 'b', url: 'https://b' };
    const c = { name: 'c', url: 'https://c' };
    const before = { integrations: { services: [a, b, c] } };
    // Edit the first, drop the last two, nothing else.
    const after = { integrations: { services: [{ ...a, url: 'https://a2' }] } };
    expect(diffOps(before, after)).toEqual([
      { path: ['integrations', 'services', 0, 'url'], value: 'https://a2' },
      { path: ['integrations', 'services', 2] },
      { path: ['integrations', 'services', 1] },
    ]);
    // Append one.
    expect(diffOps({ integrations: { services: [a] } }, { integrations: { services: [a, b] } })).toEqual([
      { path: ['integrations', 'services', 1], value: b },
    ]);
    // Remove all: an empty list (a missing key would bring back the defaults of some lists).
    expect(diffOps({ integrations: { services: [a] } }, { integrations: { services: [] } })).toEqual([
      { path: ['integrations', 'services'], value: [] },
    ]);
  });

  it('keeps an empty text as a value, and only a cleared one', () => {
    // `fallback = ""` switches the fallback off; removing the key would bring back "g".
    expect(diffOps({ search: { fallback: 'ddg' } }, { search: { fallback: '' } })).toEqual([
      { path: ['search', 'fallback'], value: '' },
    ]);
    // Unset (null) removes the key; an empty text where nothing was set changes nothing.
    expect(diffOps({ search: { fallback: 'ddg' } }, { search: { fallback: null } })).toEqual([{ path: ['search', 'fallback'] }]);
    // An empty text is a value also where nothing was set (as `equal` sees it).
    expect(diffOps({ s: {} }, { s: { note: '' } })).toEqual([{ path: ['s', 'note'], value: '' }]);
  });

  it('sets string lists as a whole', () => {
    expect(diffOps({ s: { aliases: ['x'] } }, { s: { aliases: ['x', 'y'] } })).toEqual([
      { path: ['s', 'aliases'], value: ['x', 'y'] },
    ]);
  });
});

describe('helpers', () => {
  it('treats unset and missing as equal, but not an empty text', () => {
    expect(equal({ a: 1, b: null }, { a: 1 })).toBe(true);
    // `fallback = ""` is a value: it differs from an unset key.
    expect(equal({ a: 1, b: '' }, { a: 1 })).toBe(false);
    expect(equal({ a: [1, 2] }, { a: [1, 2] })).toBe(true);
    expect(equal({ a: [1, 2] }, { a: [2, 1] })).toBe(false);
  });

  it('prunes empty values', () => {
    expect(prune({ a: '', b: null, c: { d: undefined, e: 1 } })).toEqual({ c: { e: 1 } });
  });
});

// Reviewer-Tests Phase 2, Nachtrag (Versuch 19): Latinum Glas.
//
// Übernommen aus den Gegenproben des Berichts docs/reviews/phase-2-attempt-19.md (P2v19-M1, N3):
// Jede feste Schriftgröße folgt der Einstellung *Schriftgröße* (`--font-scale`); ohne eigene
// Farbe gilt der monochrome Standard-Akzent mit passender Schrift; `scry` zeigt das App-Symbol.

import { readFileSync, readdirSync, statSync } from 'node:fs';
import { join, relative, resolve } from 'node:path';
import { render } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import Icon from '../lib/Icon.svelte';
import { applyTheme, contrastText } from '../lib/theme';
import type { UiState } from '../lib/types';

const src = resolve(import.meta.dirname, '..');

function files(dir: string): string[] {
  return readdirSync(dir).flatMap((name) => {
    const p = join(dir, name);
    if (statSync(p).isDirectory()) return files(p);
    return /\.(svelte|css)$/.test(name) ? [p] : [];
  });
}

describe('Latinum Glas', () => {
  it('jede feste Schriftgröße folgt der Einstellung Schriftgröße', () => {
    const bad: string[] = [];
    for (const file of files(src)) {
      const css = readFileSync(file, 'utf8');
      for (const m of css.matchAll(/font-size:\s*([^;}"]+)[;}"]/g)) {
        const v = m[1]!.trim();
        if (/\dpx\b/.test(v) && !v.includes('--font-scale')) bad.push(`${relative(src, file)}: ${v}`);
      }
    }
    expect(bad).toEqual([]);
  });

  it('ohne gültige Farbe gilt der Standard-Akzent des Schemas, mit lesbarer Schrift darauf', () => {
    const ui = { accent: 'kaputt', theme: 'dark', backdrop: 'none', animations: false, language: 'de', font_scale: 1 } as unknown as UiState;
    const root = document.createElement('div');
    applyTheme(ui, root);
    expect(root.style.getPropertyValue('--accent')).toBe('#f2f2f2');
    expect(root.style.getPropertyValue('--accent-text')).toBe('#161616');
    applyTheme({ ...ui, theme: 'light' }, root);
    expect(root.style.getPropertyValue('--accent')).toBe('#1f1f1f');
    expect(root.style.getPropertyValue('--accent-text')).toBe('#ffffff');
    expect(contrastText('#f2f2f2')).toBe('#161616');
  });

  it('das eingebaute Symbol scry ist das App-Symbol (Kristallkugel)', () => {
    const { container } = render(Icon, { icon: { type: 'builtin', value: 'scry' }, size: 20 });
    const svg = container.querySelector('svg');
    expect(svg?.getAttribute('viewBox')).toBe('26 25 56 56');
    expect(svg?.querySelector('circle[r="17.6"]')).not.toBeNull();
  });
});

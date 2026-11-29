// Reviewer-Tests Phase 2 (Launcher shell), Versuch 16 (Nachtrag, Zuletzt verwendet aus,
// Vorschauhöhe). Übernommen aus review-tests/phase-2-attempt-16.test.ts (Bericht:
// docs/reviews/phase-2-attempt-16.md), geprüfter Stand a557f2a. Die Tests zu den Befunden (vorher
// mit dem Präfix `befund_`: P2v16-M1, N1, N2) bestehen nach der Behebung.
//
// Angepasst: Der Test zu M1 erkennt die Begrenzung jetzt an der abgeleiteten Grenze `listMax`
// (`min(${rows}, …px)`, seit Versuch 18 `fillMax`: `min(${base}, …px)`), die die Oberfläche
// aus der vom Backend gemeldeten Höhe bildet; dazu
// begrenzt `scry_win::monitor::fit` das Fenster auf den Arbeitsbereich.
// Die Layout-Messung des Reviewers (headless Edge) bleibt unter review-tests/.

import { render, screen, waitFor } from '@testing-library/svelte';
import { emit } from '@tauri-apps/api/event';
import { mockIPC } from '@tauri-apps/api/mocks';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { beforeEach, describe, expect, it } from 'vitest';
import type { Ranked, SearchUpdate, UiState } from '../lib/types';
import Launcher from '../launcher/Launcher.svelte';
import { fields } from '../settings/labels';
import schema from '../../../schema/scry.schema.json';

const repo = resolve(import.meta.dirname, '../../..');
const read = (p: string) => readFileSync(resolve(repo, p), 'utf8');

const ui: UiState = {
  version: '0.1.0',
  version_label: '0.1.0',
  language: 'de',
  theme: 'dark',
  accent: '#7c5cff',
  system_accent: '#7c5cff',
  backdrop: 'mica',
  width: 760,
  visible_results: 5,
  font_scale: 1,
  animations: false,
  status_line: false,
  preview: true,
  hotkey: 'Alt+Space',
  hotkey_error: null,
  diagnostics: [],
};

const row = (id: string): Ranked => ({
  item: {
    id,
    title: id,
    actions: [{ id: 'open', title: 'Open', risk: 'safe', kind: { type: 'open', target: 'https://x' } }],
  },
  provider: 'o',
  provider_name: 'Obsidian',
  score: 1,
  confirm_default: false,
});

const update = (generation: number, raw: string, items: Ranked[]): SearchUpdate => ({
  generation,
  query: { raw, text: raw, keyword: null, generation },
  items,
  providers: [],
  scope: [],
  fallback: false,
  done: true,
});

let searches: string[];
beforeEach(() => {
  searches = [];
  mockIPC(
    (cmd, args) => {
      if (cmd === 'ui_state_get') return ui;
      if (cmd === 'status_get') return { empty: true, worst: null, ok: 0, degraded: 0, down: 0, unknown: 0, problems: [], text: 'Scry' };
      if (cmd === 'search') searches.push((args as { query: string }).query);
      return null;
    },
    { shouldMockEvents: true },
  );
});

describe('Review P2v16: Zuletzt verwendet ausschaltbar', () => {
  it('Gegenprobe: das Feld steht im Schema (Standard an) und hat Beschriftung und Hilfe', () => {
    const search = (schema as unknown as { definitions?: Record<string, { properties: Record<string, { type: string; default: unknown }> }>; $defs?: Record<string, { properties: Record<string, { type: string; default: unknown }> }> });
    const defs = search.$defs ?? search.definitions ?? {};
    expect(defs.Search!.properties.recent).toMatchObject({ type: 'boolean', default: true });
    expect(fields['Search.recent']!.label.de).toBe('Zuletzt verwendet anzeigen');
    expect(fields['Search.recent']!.help?.en).toContain('Clear history');
  });

  it('Gegenprobe: ein leerer Stand bei leerer Eingabe zeigt nur das Suchfeld', async () => {
    const { container } = render(Launcher);
    await screen.findByRole('combobox');
    await waitFor(() => expect(searches).toContain(''));
    await emit('search-update', update(1, '', []));
    await new Promise((r) => setTimeout(r, 20));
    expect(container.querySelector('.body')).toBeNull();
    expect(container.querySelector('.empty')).toBeNull();
    expect(container.querySelector('.footer')).toBeNull();
    expect(screen.queryByText('Zuletzt verwendet')).toBeNull();
  });

  it('N1: die Hilfe nennt den Befehl so, wie er im Launcher heißt', () => {
    // app/src/builtin.rs: tr(l, "Verlauf löschen", "Clear history")
    const builtin = read('app/src/builtin.rs');
    const m = builtin.match(/"clear-history",\s*tr\(l, "([^"]+)", "([^"]+)"\)/);
    expect(m).not.toBeNull();
    const [, de, en] = m as RegExpMatchArray;
    expect(fields['Search.recent']!.help?.en).toContain(en);
    expect(fields['Search.recent']!.help?.de).toContain(de);
  });
});

describe('Review P2v16: Höhe von Liste und Vorschau', () => {
  it('Gegenprobe: die gemeinsame Grenze folgt `visible_results` und einer Änderung der Einstellung', async () => {
    const { container } = render(Launcher);
    await screen.findByRole('combobox');
    await emit('search-update', update(1, '', [row('o:1')]));
    await screen.findAllByRole('option');
    const body = container.querySelector('.body') as HTMLElement;
    expect(body.style.getPropertyValue('--list-max')).toBe('calc(var(--row-height) * 5 + 12px)');
    await emit('config-changed', { ...ui, visible_results: 12 });
    await waitFor(() =>
      expect((container.querySelector('.body') as HTMLElement).style.getPropertyValue('--list-max')).toBe(
        'calc(var(--row-height) * 12 + 12px)',
      ),
    );
  });

  it('Gegenprobe: die Liste nutzt dieselbe Grenze wie die Vorschau', () => {
    const css = read('ui/src/launcher/Launcher.svelte');
    expect(css).toMatch(/\.results \{[^}]*max-height: var\(--list-max\)/);
  });

  it('N2: der Fehlerbereich (Strg+I bei gescheiterten Quellen) ist begrenzt und scrollt', () => {
    // Gemessen: 12 gescheiterte Quellen machen den Bereich 216 px hoch, das Fenster 763 px.
    const css = read('ui/src/launcher/Launcher.svelte');
    expect(css).toMatch(/\.problems \{[^}]*max-height:/);
    expect(css).toMatch(/\.problems \{[^}]*overflow-y: auto/);
  });

  it('M1: die größte Fensterhöhe reicht für die größte erlaubte Liste', () => {
    // app/src/launcher.rs: MAX_HEIGHT = 900. visible_results erlaubt 20 Zeilen: Liste
    // 20 * 52 + 12 = 1052 px, mit Suchfeld, Statuszeile und Fußzeile 1171 px (gemessen).
    // Das Fenster wird auf 900 px gekappt, die Fußzeile abgeschnitten; nach unten ist das
    // Fenster auch nicht gegen den Arbeitsbereich des Monitors begrenzt.
    const launcher = read('app/src/launcher.rs');
    const max = Number(launcher.match(/const MAX_HEIGHT: f64 = ([\d.]+);/)?.[1]);
    const model = read('crates/config/src/model.rs');
    const rows = Number(model.match(/rows visible without scrolling \(3–(\d+)\)/)?.[1]);
    expect(rows).toBe(20);
    const needed = 56 + 26 + rows * 52 + 12 + 1 + 34 + 2;
    // Erfüllt, wenn das Fenster groß genug werden darf oder die Liste die verfügbare Höhe kennt.
    const bounded = /min\(\$\{base\}, \$\{Math\.max\(available - chrome/.test(read('ui/src/launcher/Launcher.svelte'));
    expect(max >= needed || bounded).toBe(true);
  });
});

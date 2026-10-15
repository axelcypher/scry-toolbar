// Reviewer-Tests Phase 2, Nachtrag (Versuch 7), Oberfläche.
//
// Gehört nach ui/src/review/phase-2-attempt-7.test.ts. Bericht: docs/reviews/phase-2-attempt-7.md.
//
// Geprüfter Stand: 7711a03. Sie prüfen die Behebung von P2v6-N1 (`diffOps` schreibt einen leeren
// Text auch dort, wo nichts gesetzt war) und P2v6-N2 (Knopf „Ausschalten“ neben der Ersatzsuche)
// im Zusammenspiel mit dem Fenster: ungespeicherter Zustand, Verwerfen, Speichern. Dazu prüfen
// sie, ob das, was `diffOps` schreibt, den Entwurf auch ergibt. Tests mit dem Präfix `befund_`
// beschreiben das ERWARTETE Verhalten und schlagen mit diesem Stand fehl; sie belegen Befunde im
// Bericht.

import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { mockIPC } from '@tauri-apps/api/mocks';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { setLanguage } from '../lib/i18n';
import type { EditOp, SettingsSnapshot } from '../lib/ipc';
import type { UiState } from '../lib/types';
import { diffOps, equal } from '../settings/diff';
import Settings from '../settings/Settings.svelte';

const repo = resolve(import.meta.dirname, '../../..');
const schema = JSON.parse(readFileSync(resolve(repo, 'schema/scry.schema.json'), 'utf8'));

const ui: UiState = {
  version: '0.1.0',
  language: 'en',
  theme: 'dark',
  accent: '#7c5cff',
  backdrop: 'mica',
  width: 760,
  visible_results: 8,
  font_scale: 1,
  animations: false,
  status_line: true,
  preview: true,
  hotkey: 'Alt+Space',
  hotkey_error: null,
  diagnostics: [],
};

type Call = { cmd: string; args: Record<string, unknown> };
let calls: Call[];
let search: Record<string, unknown>;

function snapshot(): SettingsSnapshot {
  return {
    config: {
      version: 1,
      general: { language: 'en', hotkey: 'Alt+Space', autostart: false, hide_on_blur: true, position: 'cursor-monitor', fullscreen: 'ignore', log_level: 'info' },
      appearance: { theme: 'system', backdrop: 'mica', width: 760, visible_results: 8, font_scale: 1, animations: true, status_line: true, preview: true },
      search: { timeout: '1500ms', remote_debounce: '120ms', max_results: 100, frecency: true, frecency_half_life: '14d', fallback: 'g', ...search },
      actions: { confirm: 'dangerous', audit_log: true, audit_retention: '90d' },
      integrations: {},
    },
    schema,
    diagnostics: [],
    revision: 'r1',
    config_file: 'C:/x/scry.toml',
    data_dir: 'C:/x',
    log_dir: 'C:/x/logs',
    autostart: { state: 'off', error: null },
  };
}

beforeEach(() => {
  calls = [];
  search = {};
  mockIPC(
    (cmd, args) => {
      calls.push({ cmd, args: (args ?? {}) as Record<string, unknown> });
      switch (cmd) {
        case 'ui_state_get':
          return ui;
        case 'settings_load':
          return snapshot();
        case 'settings_save':
          return { result: 'saved', diagnostics: [] };
        case 'providers':
          return [];
        default:
          return null;
      }
    },
    { shouldMockEvents: true },
  );
});

afterEach(() => {
  ui.language = 'en';
  setLanguage('en');
});

const cmds = (name: string) => calls.filter((c) => c.cmd === name);
const lastDirty = () => cmds('settings_dirty').at(-1)?.args.dirty;
const defaultButton = () => screen.queryByRole('button', { name: 'Default "g"' });
const offButton = () => screen.queryByRole('button', { name: 'Switch off' });
const saveButton = () => screen.queryByRole('button', { name: 'Save' });

async function searchPage(): Promise<HTMLInputElement> {
  render(Settings);
  await fireEvent.click(await screen.findByRole('button', { name: 'Search' }));
  return (await screen.findByLabelText('Fallback')) as HTMLInputElement;
}

async function savedOps(): Promise<unknown> {
  await fireEvent.click(saveButton()!);
  await waitFor(() => expect(cmds('settings_save').length).toBe(1));
  return cmds('settings_save')[0]!.args.ops;
}

describe('Knopf „Ausschalten“ (Nachprüfung P2v6-N2)', () => {
  it('bei der Voreinstellung: nur „Ausschalten“; der Klick schaltet ab und speichert ""', async () => {
    const field = await searchPage();
    expect(defaultButton()).toBeNull();
    expect(offButton()).toBeTruthy();
    await fireEvent.click(offButton()!);
    expect(field.value).toBe('');
    expect(field.placeholder).toBe('empty: off');
    expect(offButton()).toBeNull();
    expect(defaultButton()).toBeTruthy();
    await waitFor(() => expect(lastDirty()).toBe(true));
    expect(await savedOps()).toEqual([{ path: ['search', 'fallback'], value: '' }]);
  });

  it('aus in der Datei: „Voreinstellung“, dann „Ausschalten“ führt ohne zweite Eingabe zurück, nichts ungespeichert', async () => {
    search = { fallback: '' };
    const field = await searchPage();
    expect(offButton()).toBeNull();
    await fireEvent.click(defaultButton()!);
    expect(field.placeholder).toBe('g');
    await waitFor(() => expect(lastDirty()).toBe(true));
    await fireEvent.click(offButton()!);
    expect(field.placeholder).toBe('empty: off');
    await waitFor(() => expect(lastDirty()).toBe(false));
    expect(saveButton()).toBeNull();
  });

  it('ein eigenes Keyword: beide Knöpfe; „Ausschalten“ speichert ""', async () => {
    search = { fallback: 'ddg' };
    await searchPage();
    expect(defaultButton()).toBeTruthy();
    expect(offButton()).toBeTruthy();
    await fireEvent.click(offButton()!);
    expect(await savedOps()).toEqual([{ path: ['search', 'fallback'], value: '' }]);
  });

  it('gewöhnliche Textfelder haben keinen Knopf „Ausschalten“', async () => {
    render(Settings);
    await fireEvent.click(await screen.findByRole('button', { name: 'Search' }));
    await screen.findByLabelText('Fallback');
    expect(screen.queryAllByRole('button', { name: 'Switch off' })).toHaveLength(1);
  });
});

/** Wendet Operationen auf eine Kopie an, wie `scry_config::edit` sie auf die Datei anwendet. */
function apply(before: unknown, ops: EditOp[]): unknown {
  const root = structuredClone(before ?? {}) as Record<string, unknown>;
  for (const op of ops) {
    let node = root as Record<string | number, unknown>;
    for (const seg of op.path.slice(0, -1)) {
      node[seg] ??= {};
      node = node[seg] as Record<string | number, unknown>;
    }
    const last = op.path.at(-1)!;
    if ('value' in op) node[last] = structuredClone(op.value);
    else delete node[last];
  }
  return root;
}

describe('Was diffOps schreibt, ergibt den Entwurf (P2v6-N1)', () => {
  const roundTrip = (a: unknown, b: unknown) => expect(equal(apply(a, diffOps(a, b)), b)).toBe(true);

  it('bestehende Abschnitte, leere Texte, null, Listen', () => {
    roundTrip({ s: {} }, { s: { fallback: '' } });
    roundTrip({ s: { fallback: null } }, { s: { fallback: '' } });
    roundTrip({ s: { fallback: '' } }, { s: { fallback: null } });
    roundTrip({ s: { fallback: 'g' } }, { s: { fallback: '' } });
    roundTrip({ s: { a: 1, b: 'x' } }, { s: { a: 2 } });
    roundTrip({ l: ['a'] }, { l: [] });
    roundTrip(
      { i: { services: [{ name: 'a', url: 'https://a.example.internal', keyword: 'k' }] } },
      { i: { services: [{ name: 'a', url: 'https://a.example.internal' }] } },
    );
  });

  // Seit 7711a03 ist ein leerer Text ein Wert, auch wo nichts gesetzt war, und `equal` und
  // `diffOps` halten dasselbe für „geändert“. In einem Abschnitt oder Eintrag, der neu
  // hinzukommt, entfernt `prune` den leeren Text aber (`diff.ts:42-51`, `:85`, `:91`): Das
  // Fenster speichert dann etwas anderes als den Entwurf. Heute nicht erreichbar (das einzige
  // Feld mit `x-empty-disables` ist `search.fallback`, und `search` ist immer da).
  it('befund_ ein leerer Text in einem neuen Abschnitt bleibt erhalten', () => {
    roundTrip({}, { s: { fallback: '' } });
  });
});

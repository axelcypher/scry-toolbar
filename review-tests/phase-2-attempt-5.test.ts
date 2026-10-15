// Reviewer-Tests Phase 2, Nachtrag (Versuch 5), Oberfläche.
//
// Gehört nach: ui/src/review/phase-2-attempt-5.test.ts. Ausführen: Datei dorthin kopieren,
// `cd ui; npx vitest run src/review/phase-2-attempt-5.test.ts`, danach wieder entfernen.
//
// Geprüfter Stand: a5ffbe6. Sie prüfen den neuen Knopf „Voreinstellung“ der Ersatzsuche
// (P2v4-N1), den kein Test anklickt: Wann er erscheint, was er speichert. Tests mit dem Präfix
// `befund_` beschreiben das ERWARTETE Verhalten und schlagen mit diesem Stand fehl; sie belegen
// Befunde in docs/reviews/phase-2-attempt-5.md.

import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { mockIPC } from '@tauri-apps/api/mocks';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { setLanguage } from '../lib/i18n';
import type { SettingsSnapshot } from '../lib/ipc';
import type { UiState } from '../lib/types';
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
const defaultButton = () => screen.queryByRole('button', { name: 'Default "g"' });

async function searchPage(): Promise<HTMLInputElement> {
  render(Settings);
  await fireEvent.click(await screen.findByRole('button', { name: 'Search' }));
  return (await screen.findByLabelText('Fallback')) as HTMLInputElement;
}

describe('Ersatzsuche: zurück zur Voreinstellung (Nachprüfung P2v4-N1)', () => {
  it('bei der Voreinstellung gibt es keinen Knopf', async () => {
    await searchPage();
    expect(defaultButton()).toBeNull();
  });

  // Der Hauptfall von P2v4-N1: Die Ersatzsuche ist aus (`fallback = ""`), der Knopf soll sie
  // wieder einschalten. Er setzt den Wert auf `null`; `equal` in `diff.ts:30` behandelt `''` und
  // `null` aber gleich. Das Fenster sieht keine Änderung, es gibt nichts zu speichern, und der
  // Knopf bleibt ohne Wirkung stehen.
  it('befund_ abgeschaltet in der Datei: der Knopf schaltet die Ersatzsuche wieder ein', async () => {
    search = { fallback: '' };
    await searchPage();
    await fireEvent.click(defaultButton()!);
    await fireEvent.click(await screen.findByRole('button', { name: 'Save' }));
    await waitFor(() => expect(cmds('settings_save').length).toBe(1));
    expect(cmds('settings_save')[0]!.args.ops).toEqual([{ path: ['search', 'fallback'] }]);
  });

  it('ein anderes Keyword: der Knopf entfernt den Schlüssel', async () => {
    search = { fallback: 'ddg' };
    const field = await searchPage();
    expect(field.value).toBe('ddg');
    await fireEvent.click(defaultButton()!);
    await fireEvent.click(await screen.findByRole('button', { name: 'Save' }));
    await waitFor(() => expect(cmds('settings_save').length).toBe(1));
    expect(cmds('settings_save')[0]!.args.ops).toEqual([{ path: ['search', 'fallback'] }]);
  });

  it('Knopf, dann wieder das alte Keyword: nichts zu speichern', async () => {
    search = { fallback: 'ddg' };
    const field = await searchPage();
    await fireEvent.click(defaultButton()!);
    expect(await screen.findByRole('button', { name: 'Save' })).toBeTruthy();
    await fireEvent.change(field, { target: { value: 'ddg' } });
    await waitFor(() => expect(screen.queryByRole('button', { name: 'Save' })).toBeNull());
  });

  // Nach dem Klick ist der Wert `null` (Schlüssel entfernen, also „g“). Das Feld ist dann leer,
  // sein Platzhalter sagt „empty: off“, und der Knopf bleibt stehen: Das Fenster zeigt „aus“,
  // gemeint und gespeichert wird die Voreinstellung (`Field.svelte:24-25`, `:249`).
  it('befund_ nach dem Klick zeigt das Feld die Voreinstellung, nicht „aus“', async () => {
    search = { fallback: 'ddg' };
    const field = await searchPage();
    await fireEvent.click(defaultButton()!);
    await waitFor(() => expect(defaultButton()).toBeNull());
    expect(field.value === 'g' || field.placeholder === 'g').toBe(true);
  });
});

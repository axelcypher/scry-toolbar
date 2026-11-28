// Reviewer-Tests Phase 2, Nachtrag (Versuch 5), Oberfläche.
//
// Übernommen aus review-tests/phase-2-attempt-5.test.ts (Bericht:
// docs/reviews/phase-2-attempt-5.md).
//
// Geprüfter Stand: a5ffbe6. Sie prüfen den Knopf „Voreinstellung“ der Ersatzsuche (P2v4-N1):
// wann er erscheint, was er speichert. Die Tests, die P2v5-M1 und N1 belegten (vorher mit dem
// Präfix `befund_`), bestehen nach der Behebung und tragen das Präfix nicht mehr.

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
  version_label: '0.1.0',
  language: 'en',
  theme: 'dark',
  accent: '#7c5cff',
  system_accent: '#7c5cff',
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
// Angepasst nach der UI-Politur (Zweig ui-polish): Die Ersatzsuche ist ein Auswahlfeld; „zurück
// zur Voreinstellung“ ist die Option „Default (g)“ statt eines Knopfs. Geprüft wird dasselbe.
const DEFAULT = '(default)';

async function searchPage(): Promise<HTMLSelectElement> {
  render(Settings);
  await fireEvent.click(await screen.findByRole('button', { name: 'Search' }));
  return (await screen.findByLabelText('Fallback')) as HTMLSelectElement;
}

describe('Ersatzsuche: zurück zur Voreinstellung (Nachprüfung P2v4-N1)', () => {
  it('bei der Voreinstellung zeigt das Feld „Default (g)“', async () => {
    search = { fallback: null };
    const field = await searchPage();
    expect(field.value).toBe(DEFAULT);
    expect(field.selectedOptions[0]?.textContent?.trim()).toBe('Default (g)');
  });

  // Der Hauptfall von P2v4-N1: Die Ersatzsuche ist aus (`fallback = ""`), die Voreinstellung soll
  // sie wieder einschalten (der Schlüssel wird entfernt).
  it('abgeschaltet in der Datei: die Voreinstellung schaltet die Ersatzsuche wieder ein', async () => {
    search = { fallback: '' };
    const field = await searchPage();
    await fireEvent.change(field, { target: { value: DEFAULT } });
    await fireEvent.click(await screen.findByRole('button', { name: 'Save' }));
    await waitFor(() => expect(cmds('settings_save').length).toBe(1));
    expect(cmds('settings_save')[0]!.args.ops).toEqual([{ path: ['search', 'fallback'] }]);
  });

  it('ein anderes Keyword: die Voreinstellung entfernt den Schlüssel', async () => {
    search = { fallback: 'ddg' };
    const field = await searchPage();
    expect(field.value).toBe('ddg');
    await fireEvent.change(field, { target: { value: DEFAULT } });
    await fireEvent.click(await screen.findByRole('button', { name: 'Save' }));
    await waitFor(() => expect(cmds('settings_save').length).toBe(1));
    expect(cmds('settings_save')[0]!.args.ops).toEqual([{ path: ['search', 'fallback'] }]);
  });

  it('Voreinstellung, dann wieder das alte Keyword: nichts zu speichern', async () => {
    search = { fallback: 'ddg' };
    const field = await searchPage();
    await fireEvent.change(field, { target: { value: DEFAULT } });
    expect(await screen.findByRole('button', { name: 'Save' })).toBeTruthy();
    // Das alte Keyword ist keines der bekannten: über „Other value…“ eingetippt.
    await fireEvent.change(field, { target: { value: '(other)' } });
    const typed = (await screen.findByLabelText('Fallback')) as HTMLInputElement;
    await fireEvent.change(typed, { target: { value: 'ddg' } });
    await waitFor(() => expect(screen.queryByRole('button', { name: 'Save' })).toBeNull());
  });

  it('nach der Wahl zeigt das Feld die Voreinstellung, nicht „aus“', async () => {
    search = { fallback: 'ddg' };
    const field = await searchPage();
    await fireEvent.change(field, { target: { value: DEFAULT } });
    expect(field.value).toBe(DEFAULT);
  });
});

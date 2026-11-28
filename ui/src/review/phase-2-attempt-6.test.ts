// Reviewer-Tests Phase 2, Nachtrag (Versuch 6), Oberfläche.
//
// Übernommen aus review-tests/phase-2-attempt-6.test.ts (Bericht: docs/reviews/phase-2-attempt-6.md).
// Der Test zu P2v6-N1 (vorher mit dem Präfix `befund_`) besteht nach der Behebung.
//
// Geprüfter Stand: 6bf841b. Sie prüfen die Behebung von P2v5-M1 und N1 (der Knopf
// „Voreinstellung“ der Ersatzsuche bei `fallback = ""`) im Zusammenspiel mit dem übrigen Ablauf
// des Fensters: ungespeicherter Zustand, Verwerfen, Frage beim Schließen, weitere Änderungen.
// Dazu prüfen sie, ob `equal` und `diffOps` nach der Änderung von `equal` noch dasselbe für
// „geändert“ halten. Tests mit dem Präfix `befund_` beschreiben das ERWARTETE Verhalten und
// schlagen mit diesem Stand fehl; sie belegen Befunde in docs/reviews/phase-2-attempt-6.md.

import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { emit } from '@tauri-apps/api/event';
import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { mockIPC } from '@tauri-apps/api/mocks';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { setLanguage } from '../lib/i18n';
import type { SettingsSnapshot } from '../lib/ipc';
import type { UiState } from '../lib/types';
import { diffOps, equal } from '../settings/diff';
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
const lastDirty = () => cmds('settings_dirty').at(-1)?.args.dirty;
const saveButton = () => screen.queryByRole('button', { name: 'Save' });

// Angepasst nach der UI-Politur (Zweig ui-polish): Die Ersatzsuche ist ein Auswahlfeld mit
// „Default (g)“, „Off“ und den bekannten Schlüsselwörtern statt eines Textfelds mit zwei Knöpfen.
// Geprüft wird dasselbe: aus in der Datei, zurück zur Voreinstellung, Verwerfen, Schließen.
const DEFAULT = '(default)';
const OFF = '(off)';

async function searchPage(): Promise<HTMLSelectElement> {
  render(Settings);
  await fireEvent.click(await screen.findByRole('button', { name: 'Search' }));
  return (await screen.findByLabelText('Fallback')) as HTMLSelectElement;
}

describe('Ersatzsuche aus in der Datei (Nachprüfung P2v5-M1, N1)', () => {
  it('Voreinstellung gewählt, dann Verwerfen: wieder „aus“, nichts ungespeichert', async () => {
    search = { fallback: '' };
    const field = await searchPage();
    expect(field.value).toBe(OFF);
    await fireEvent.change(field, { target: { value: DEFAULT } });
    expect(saveButton()).toBeTruthy();
    await waitFor(() => expect(lastDirty()).toBe(true));
    expect(field.value).toBe(DEFAULT);
    await fireEvent.click(screen.getByRole('button', { name: 'Discard' }));
    await waitFor(() => expect(saveButton()).toBeNull());
    await waitFor(() => expect(lastDirty()).toBe(false));
    expect(((await screen.findByLabelText('Fallback')) as HTMLSelectElement).value).toBe(OFF);
  });

  it('Voreinstellung gewählt, dann Schließen: „Speichern und schließen“ schickt das Entfernen', async () => {
    search = { fallback: '' };
    const field = await searchPage();
    await fireEvent.change(field, { target: { value: DEFAULT } });
    await emit('settings-close-requested', { quit: false });
    await fireEvent.click(await screen.findByRole('button', { name: 'Save and close' }));
    await waitFor(() => expect(cmds('settings_close').length).toBe(1));
    expect(cmds('settings_save')).toHaveLength(1);
    expect(cmds('settings_save')[0]!.args.ops).toEqual([{ path: ['search', 'fallback'] }]);
    expect(cmds('settings_close')[0]!.args).toEqual({ quit: false });
  });

  it('Voreinstellung gewählt und eine zweite Änderung: beide Operationen, keine mehr', async () => {
    search = { fallback: '' };
    const field = await searchPage();
    await fireEvent.change(field, { target: { value: DEFAULT } });
    await fireEvent.click(screen.getByRole('button', { name: 'General' }));
    await fireEvent.click(await screen.findByLabelText('Start with Windows'));
    await fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(cmds('settings_save').length).toBe(1));
    const ops = cmds('settings_save')[0]!.args.ops as unknown[];
    expect(ops).toHaveLength(2);
    expect(ops).toContainEqual({ path: ['search', 'fallback'] });
    expect(ops).toContainEqual({ path: ['general', 'autostart'], value: true });
  });

  it('eine andere Änderung allein: die abgeschaltete Ersatzsuche bleibt unberührt', async () => {
    search = { fallback: '' };
    await searchPage();
    await fireEvent.click(screen.getByRole('button', { name: 'General' }));
    await fireEvent.click(await screen.findByLabelText('Start with Windows'));
    await fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(cmds('settings_save').length).toBe(1));
    expect(cmds('settings_save')[0]!.args.ops).toEqual([{ path: ['general', 'autostart'], value: true }]);
  });

  it('„Aus“ gewählt: gespeichert wird der leere Text', async () => {
    const field = await searchPage();
    await fireEvent.change(field, { target: { value: OFF } });
    expect(field.value).toBe(OFF);
    await fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(cmds('settings_save').length).toBe(1));
    expect(cmds('settings_save')[0]!.args.ops).toEqual([{ path: ['search', 'fallback'], value: '' }]);
  });

  it('„Aus“, dann wieder Voreinstellung: kein leerer Text wird gespeichert', async () => {
    const field = await searchPage();
    await fireEvent.change(field, { target: { value: OFF } });
    await fireEvent.change(field, { target: { value: DEFAULT } });
    expect(field.value).toBe(DEFAULT);
    // Die Datei setzt `fallback` nicht; geschickt wird höchstens das Entfernen (Antwort
    // „unverändert“), nie ein leerer Text.
    const save = saveButton();
    if (save) {
      await fireEvent.click(save);
      await waitFor(() => expect(cmds('settings_save').length).toBe(1));
      expect(cmds('settings_save')[0]!.args.ops).toEqual([{ path: ['search', 'fallback'] }]);
    }
  });
});

describe('equal und diffOps halten dasselbe für geändert', () => {
  const same = (a: unknown, b: unknown) => expect(diffOps(a, b).length === 0).toBe(equal(a, b));

  it('Werte, Listen, Integrationseinträge', () => {
    same({ a: 1 }, { a: 1 });
    same({ a: 1, b: null }, { a: 1 });
    same({ a: 1 }, { a: 1, b: null });
    same({ s: { fallback: '' } }, { s: { fallback: null } });
    same({ s: { fallback: '' } }, { s: { fallback: '' } });
    same({ s: { fallback: 'g' } }, { s: { fallback: '' } });
    same({ l: ['a', 'b'] }, { l: ['b', 'a'] });
    same({ l: [] }, { l: null });
    same(
      { i: { services: [{ name: 'a', url: 'https://a.example.internal', keyword: null }] } },
      { i: { services: [{ name: 'a', url: 'https://a.example.internal' }] } },
    );
    same(
      { i: { services: [{ name: 'a', url: 'https://a.example.internal' }] } },
      { i: { services: [{ name: 'a', url: 'https://a.example.internal', keyword: 'k' }] } },
    );
  });

  // `diffOps` sagt ausdrücklich: „An empty text where nothing was set changes nothing“
  // (`diff.ts:67-68`). `equal` hält seit 6bf841b einen leeren Text, wo nichts gesetzt war, für
  // eine Änderung (`diff.ts:34`). Dann gilt das Fenster als ungespeichert, `save()` findet aber
  // keine Operation (`Settings.svelte`, `ops.length === 0`) und lässt den Zustand stehen.
  it('ein leerer Text, wo nichts gesetzt war', () => {
    same({ s: {} }, { s: { fallback: '' } });
    same({ s: { fallback: null } }, { s: { fallback: '' } });
  });
});

// Reviewer-Tests Phase 2, Nachtrag (Versuch 4), Oberfläche.
//
// Übernommen aus review-tests/phase-2-attempt-4.test.ts (Bericht:
// docs/reviews/phase-2-attempt-4.md). Angepasst: der deutsche Hilfetext der Ersatzsuche nennt die
// Voreinstellung (P2v4-N1).
//
// Alle Tests bestanden mit dem Stand ebd9475. Sie prüfen die Behebungen aus a8fa257 an Stellen,
// die die übernommenen Tests nicht abdecken:
// - P2v3-M1: Eine in der Datei abgeschaltete Ersatzsuche bleibt aus, wenn anderes gespeichert
//   wird; Ein- und wieder Ausschalten ohne Speichern hinterlässt nichts; gewöhnliche Textfelder
//   entfernen ihren Schlüssel beim Leeren weiterhin (die Änderung in `diff.ts` betrifft nur `''`).
// - P2v3-N1: Wiederholungen von `Escape` und `Tab` im Aktionspanel schließen es nicht, verlassen
//   aber auch nicht das Panel (Fokuswechsel unterdrückt); ein neuer Druck schließt es.
// - P2v3-N2: Nach „Nichts zu speichern“ ist das Fenster sauber, „Speichern und schließen“
//   schließt; lässt sich die Datei danach nicht lesen, bleibt das Fenster offen.
// - Phase-3-Änderung an `Field.svelte`: In gewöhnlichen Listen (Aliasse, Tags) beendet ein Komma
//   weiterhin den Eintrag.

import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { emit } from '@tauri-apps/api/event';
import { mockIPC } from '@tauri-apps/api/mocks';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { setLanguage } from '../lib/i18n';
import type { SettingsSnapshot } from '../lib/ipc';
import type { Action, Ranked, SearchUpdate, UiState } from '../lib/types';
import Launcher from '../launcher/Launcher.svelte';
import { diffOps } from '../settings/diff';
import Field from '../settings/Field.svelte';
import { fieldsOf } from '../settings/schema';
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

const action = (id: string): Action => ({
  id,
  title: id,
  risk: 'change',
  kind: { type: 'invoke', command: id, args: null },
});

const row = (id: string, actions: Action[]): Ranked => ({
  item: { id, title: id, actions },
  provider: 'ha',
  provider_name: 'Home Assistant',
  score: 1,
  confirm_default: false,
});

const update = (generation: number, items: Ranked[]): SearchUpdate => ({
  generation,
  query: { raw: 'light', text: 'light', keyword: null, generation },
  items,
  providers: [],
  scope: [],
  fallback: false,
  done: true,
});

type Call = { cmd: string; args: Record<string, unknown> };
let calls: Call[];
let handler: (cmd: string, args: Record<string, unknown>) => unknown;

beforeEach(() => {
  calls = [];
  handler = () => null;
  mockIPC(
    (cmd, args) => {
      const a = (args ?? {}) as Record<string, unknown>;
      calls.push({ cmd, args: a });
      if (cmd === 'ui_state_get') return ui;
      return handler(cmd, a);
    },
    { shouldMockEvents: true },
  );
});

afterEach(() => {
  ui.language = 'en';
  setLanguage('en');
});

const cmds = (name: string) => calls.filter((c) => c.cmd === name);

function snapshot(search: Record<string, unknown>): SettingsSnapshot {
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

/** Einstellungsfenster mit `search` aus der Datei; Speichern liefert `saveResult`. */
function settingsWith(search: Record<string, unknown>, saveResult: unknown = { result: 'saved', diagnostics: [] }): void {
  handler = (cmd) => {
    switch (cmd) {
      case 'settings_load':
        return snapshot(search);
      case 'settings_save':
        return saveResult;
      case 'providers':
        return [];
      default:
        return null;
    }
  };
}

async function searchPage(): Promise<void> {
  render(Settings);
  await fireEvent.click(await screen.findByRole('button', { name: 'Search' }));
}

const saveButton = () => screen.queryByRole('button', { name: 'Save' });

// ---------------------------------------------------------------------------------------------
// Nachprüfung P2v3-M1: Ersatzsuche abschalten
// ---------------------------------------------------------------------------------------------

describe('fallback web search (Nachprüfung P2v3-M1)', () => {
  // Angepasst nach der UI-Politur (Zweig ui-polish): Die Ersatzsuche ist ein Auswahlfeld
  // („Default (g)“, „Off“, bekannte Schlüsselwörter, „Other value…“), Dauern sind Zahl und
  // Einheit. Geprüft wird dasselbe wie vorher.
  it('a fallback switched off in the file shows as off and stays off when something else is saved', async () => {
    settingsWith({ fallback: '' });
    await searchPage();
    const field = (await screen.findByLabelText('Fallback')) as HTMLSelectElement;
    expect(field.value).toBe('(off)');
    expect(saveButton()).toBeNull();

    const timeout = screen.getByLabelText('Timeout per source') as HTMLInputElement;
    await fireEvent.input(timeout, { target: { value: '2000' } });
    await fireEvent.click(await screen.findByRole('button', { name: 'Save' }));
    await waitFor(() => expect(cmds('settings_save').length).toBe(1));
    // Nur das geänderte Feld; das leere Keyword bleibt unberührt in der Datei.
    expect(cmds('settings_save')[0]!.args.ops).toEqual([{ path: ['search', 'timeout'], value: '2000ms' }]);
  });

  it('switching the fallback on and off again before saving leaves nothing to save', async () => {
    settingsWith({ fallback: '' });
    await searchPage();
    const field = (await screen.findByLabelText('Fallback')) as HTMLSelectElement;
    await fireEvent.change(field, { target: { value: '(default)' } });
    expect(await screen.findByRole('button', { name: 'Save' })).toBeTruthy();
    await fireEvent.change(field, { target: { value: '(off)' } });
    await waitFor(() => expect(saveButton()).toBeNull());
    // Ein anderes Keyword, über „Other value…“ eingetippt, wird geschrieben.
    await fireEvent.change(field, { target: { value: '(other)' } });
    const typed = (await screen.findByLabelText('Fallback')) as HTMLInputElement;
    await fireEvent.change(typed, { target: { value: 'ddg' } });
    await fireEvent.click(await screen.findByRole('button', { name: 'Save' }));
    await waitFor(() => expect(cmds('settings_save').length).toBe(1));
    expect(cmds('settings_save')[0]!.args.ops).toEqual([{ path: ['search', 'fallback'], value: 'ddg' }]);
  });

  it('clearing an ordinary field still removes its key, so the default applies', async () => {
    settingsWith({ timeout: '3s' });
    await searchPage();
    const timeout = (await screen.findByLabelText('Timeout per source')) as HTMLInputElement;
    expect(timeout.value).toBe('3');
    await fireEvent.input(timeout, { target: { value: '' } });
    await fireEvent.click(await screen.findByRole('button', { name: 'Save' }));
    await waitFor(() => expect(cmds('settings_save').length).toBe(1));
    expect(cmds('settings_save')[0]!.args.ops).toEqual([{ path: ['search', 'timeout'] }]);
  });

  // Angepasst nach P2v6-N1: Ein leerer Text ist auch dort ein Wert, wo nichts gesetzt war, so wie
  // `equal` es sieht (vorher keine Operation, aber „ungespeichert“).
  it('diffOps: unset removes, an empty text is a value, also where nothing was set', () => {
    expect(diffOps({ a: { x: 'v' } }, { a: { x: null } })).toEqual([{ path: ['a', 'x'] }]);
    expect(diffOps({ a: { x: 'v' } }, { a: { x: undefined } })).toEqual([{ path: ['a', 'x'] }]);
    expect(diffOps({ a: { x: 'v' } }, { a: { x: '' } })).toEqual([{ path: ['a', 'x'], value: '' }]);
    expect(diffOps({ a: {} }, { a: { x: '' } })).toEqual([{ path: ['a', 'x'], value: '' }]);
    expect(diffOps({ a: { x: '' } }, { a: { x: '' } })).toEqual([]);
  });

  it('the mark is read from the schema, and only the fallback carries it', () => {
    const marked: string[] = [];
    for (const [name, def] of Object.entries(schema.$defs as Record<string, { properties?: Record<string, unknown> }>)) {
      for (const f of fieldsOf(def as never, schema)) if (f.emptyDisables) marked.push(`${name}.${f.key}`);
    }
    expect(marked).toEqual(['Search.fallback']);
  });

  it('German: the field offers „Aus“ and names the default', async () => {
    // Das Fenster übernimmt die Sprache aus `ui_state_get`.
    ui.language = 'de';
    settingsWith({ fallback: '' });
    render(Settings);
    await fireEvent.click(await screen.findByRole('button', { name: 'Suche' }));
    const field = (await screen.findByLabelText('Ersatzsuche')) as HTMLSelectElement;
    expect(field.value).toBe('(off)');
    const labels = [...field.options].map((o) => o.textContent?.trim());
    expect(labels).toContain('Aus');
    expect(labels).toContain('Standard (g)');
  });
});

// ---------------------------------------------------------------------------------------------
// Nachprüfung P2v3-N1: gehaltene Tasten im Aktionspanel
// ---------------------------------------------------------------------------------------------

describe('action panel and held keys (Nachprüfung P2v3-N1)', () => {
  async function openPanel(): Promise<HTMLElement> {
    render(Launcher);
    await screen.findByRole('combobox');
    await waitFor(() => expect(cmds('search').length).toBeGreaterThan(0));
    await emit('search-update', update(1, [row('light', [action('toggle'), action('on')])]));
    await screen.findAllByRole('option');
    await fireEvent.keyDown(window, { key: 'Tab' });
    expect(await screen.findByRole('dialog', { name: 'Actions' })).toBeTruthy();
    return screen.getByPlaceholderText('Find action…');
  }

  it('a held Escape does not close the panel, a new press does', async () => {
    const filter = await openPanel();
    await fireEvent.keyDown(filter, { key: 'Escape', repeat: true });
    expect(screen.queryByRole('dialog')).not.toBeNull();
    await fireEvent.keyDown(filter, { key: 'Escape' });
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
  });

  it('a repeated Tab keeps the focus in the panel; a new Tab closes it', async () => {
    const filter = await openPanel();
    // `false`: preventDefault, der Fokus wandert also nicht aus dem Filterfeld.
    expect(await fireEvent.keyDown(filter, { key: 'Tab', repeat: true })).toBe(false);
    expect(screen.queryByRole('dialog')).not.toBeNull();
    await fireEvent.keyDown(filter, { key: 'Tab' });
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
  });

  it('a held Enter in the panel runs the action once', async () => {
    const filter = await openPanel();
    await fireEvent.keyDown(filter, { key: 'Enter' });
    await fireEvent.keyDown(filter, { key: 'Enter', repeat: true });
    await fireEvent.keyDown(filter, { key: 'Enter', repeat: true });
    await waitFor(() => expect(cmds('execute').length).toBeGreaterThan(0));
    expect(cmds('execute').length).toBe(1);
  });
});

// ---------------------------------------------------------------------------------------------
// Nachprüfung P2v3-N2: Speichern ohne Wirkung
// ---------------------------------------------------------------------------------------------

describe('a save without effect (Nachprüfung P2v3-N2)', () => {
  it('leaves a clean window: nothing unsaved, the backend is told so', async () => {
    settingsWith({}, { result: 'unchanged' });
    render(Settings);
    await fireEvent.click(await screen.findByLabelText('Start with Windows'));
    await waitFor(() => expect(cmds('settings_dirty').at(-1)?.args).toEqual({ dirty: true }));
    await fireEvent.click(await screen.findByRole('button', { name: 'Save' }));
    await waitFor(() => expect(screen.getByRole('status')).toHaveTextContent('Nothing to save'));
    // Die Datei wurde neu gelesen: das Feld zeigt den Wert der Datei, nichts ist offen.
    expect(screen.getByLabelText('Start with Windows')).not.toBeChecked();
    expect(saveButton()).toBeNull();
    await waitFor(() => expect(cmds('settings_dirty').at(-1)?.args).toEqual({ dirty: false }));
    expect(cmds('settings_load').length).toBe(2);
  });

  it('"Save and close" closes the window after it', async () => {
    settingsWith({}, { result: 'unchanged' });
    render(Settings);
    await fireEvent.click(await screen.findByLabelText('Start with Windows'));
    await emit('settings-close-requested', { quit: false });
    await fireEvent.click(await screen.findByRole('button', { name: 'Save and close' }));
    await waitFor(() => expect(cmds('settings_close').length).toBe(1));
    expect(cmds('settings_close')[0]!.args).toEqual({ quit: false });
  });

  it('when the file cannot be read again, the window stays open and says why', async () => {
    let loads = 0;
    handler = (cmd) => {
      switch (cmd) {
        case 'settings_load':
          loads += 1;
          if (loads > 1) throw { code: 'read', message: 'access denied' };
          return snapshot({});
        case 'settings_save':
          return { result: 'unchanged' };
        case 'providers':
          return [];
        default:
          return null;
      }
    };
    render(Settings);
    await fireEvent.click(await screen.findByLabelText('Start with Windows'));
    await emit('settings-close-requested', { quit: true });
    await fireEvent.click(await screen.findByRole('button', { name: 'Save and quit' }));
    await waitFor(() => expect(screen.getByRole('status')).toHaveTextContent('access denied'));
    expect(cmds('settings_close').length).toBe(0);
    // Die Bearbeitung ist noch da.
    expect(screen.getByLabelText('Start with Windows')).toBeChecked();
  });
});

// ---------------------------------------------------------------------------------------------
// Phase-3-Änderung an Field.svelte: gewöhnliche Listen
// ---------------------------------------------------------------------------------------------

describe('lists of texts after the path change of phase 3', () => {
  it('a comma still ends an entry in an ordinary list (tags of a service)', async () => {
    const info = fieldsOf(schema.$defs.ServiceConfig, schema).find((f) => f.key === 'tags')!;
    expect(info.path).toBeUndefined();
    render(Field, { props: { info, type: 'ServiceConfig', value: [], root: schema } });
    const input = screen.getByPlaceholderText('Add') as HTMLInputElement;
    await fireEvent.input(input, { target: { value: 'media' } });
    await fireEvent.keyDown(input, { key: ',' });
    expect(screen.getByText('media')).toBeTruthy();
    expect(input.value).toBe('');
    expect(screen.queryByRole('button', { name: 'Browse …' })).toBeNull();
  });
});

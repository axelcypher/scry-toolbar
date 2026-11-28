// Reviewer-Tests Phase 2, Nachtrag (Versuch 3), Oberfläche.
//
// Übernommen aus review-tests/phase-2-attempt-3.test.ts. Die Tests, die die Befunde P2v3-M1 und
// P2v3-N1 belegten (vorher mit dem Präfix `befund_`), bestehen nach der Behebung und tragen das
// Präfix nicht mehr. Der Test zu „Speichern ohne Wirkung“ ist an die Behebung von P2v3-N2
// angepasst. Bericht: docs/reviews/phase-2-attempt-3.md.

import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { emit } from '@tauri-apps/api/event';
import { mockIPC } from '@tauri-apps/api/mocks';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { setLanguage } from '../lib/i18n';
import type { SettingsSnapshot } from '../lib/ipc';
import type { Action, Diagnostic, Ranked, SearchUpdate, UiState } from '../lib/types';
import Launcher from '../launcher/Launcher.svelte';
import { diffOps } from '../settings/diff';
import { fieldHelp } from '../settings/labels';
import { diagnosticText } from '../settings/messages';
import Settings from '../settings/Settings.svelte';
import Diagnostics from '../settings/pages/Diagnostics.svelte';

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

afterEach(() => setLanguage('en'));

const cmds = (name: string) => calls.filter((c) => c.cmd === name);
const pause = (ms: number) => new Promise((r) => setTimeout(r, ms));

function snapshot(search: Record<string, unknown>, autostart: SettingsSnapshot['autostart'] = { state: 'off', error: null }, general: Record<string, unknown> = {}): SettingsSnapshot {
  return {
    config: {
      version: 1,
      general: { language: 'en', hotkey: 'Alt+Space', autostart: false, hide_on_blur: true, position: 'cursor-monitor', fullscreen: 'ignore', log_level: 'info', ...general },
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
    autostart,
  };
}

// ---------------------------------------------------------------------------------------------
// Neuer Befund: Ersatzsuche lässt sich im Einstellungsfenster nicht abschalten
// ---------------------------------------------------------------------------------------------

describe('fallback web search', () => {
  /**
   * P2v3-M1: Der Hilfetext verspricht „leer schaltet sie ab“ (wie `model.rs` und
   * `configuration.md`: `fallback = ""`). Ein geleertes Feld wird in `diff.ts` aber zur
   * Entfernen-Operation; ohne den Schlüssel gilt wieder die Voreinstellung "g". Steht ein eigenes
   * Keyword in der Datei, meldet das Fenster „Gespeichert“, und danach sucht Scry mit "g".
   */
  it('clearing_the_fallback_disables_it', () => {
    // Angepasst nach der UI-Politur: „Off“ ist eine Option des Auswahlfelds, die Hilfe nennt sie.
    expect(fieldHelp('Search', 'fallback', 'en')).toContain('"Off" switches that off');
    const before = snapshot({ fallback: 'ddg' }).config;
    const after = structuredClone(before);
    (after.search as Record<string, unknown>).fallback = '';
    expect(diffOps(before, after)).toEqual([{ path: ['search', 'fallback'], value: '' }]);
  });

  it('clearing_the_fallback_in_the_window_writes_an_empty_keyword', async () => {
    let sent: unknown = null;
    handler = (cmd, a) => {
      switch (cmd) {
        case 'settings_load':
          return snapshot({ fallback: 'ddg' });
        case 'settings_save':
          sent = a.ops;
          return { result: 'saved', diagnostics: [] };
        case 'providers':
          return [];
        default:
          return null;
      }
    };
    render(Settings);
    await fireEvent.click(await screen.findByRole('button', { name: 'Search' }));
    const field = (await screen.findByLabelText('Fallback')) as HTMLInputElement;
    expect(field.value).toBe('ddg');
    await fireEvent.change(field, { target: { value: '' } });
    await fireEvent.click(await screen.findByRole('button', { name: 'Save' }));
    await waitFor(() => expect(sent).not.toBeNull());
    expect(sent).toEqual([{ path: ['search', 'fallback'], value: '' }]);
  });
});

// ---------------------------------------------------------------------------------------------
// Neuer Befund: gehaltenes Tab öffnet das Aktionspanel und schließt es wieder
// ---------------------------------------------------------------------------------------------

describe('held keys (Nachprüfung P2v2-N1)', () => {
  async function launcherWith(items: Ranked[]): Promise<HTMLElement> {
    render(Launcher);
    const box = await screen.findByRole('combobox');
    await waitFor(() => expect(cmds('search').length).toBeGreaterThan(0));
    await emit('search-update', update(1, items));
    await screen.findAllByRole('option');
    return box;
  }

  /**
   * P2v3-N1: `docs/launcher.md` sagt „a held `Tab` opens the panel once“. Der Launcher ignoriert
   * die Wiederholung, das Panel aber nicht: Die erste Wiederholung landet im Filterfeld des
   * Panels, und dort schließt `Tab` das Panel ohne Blick auf `e.repeat`.
   */
  it('held_tab_opens_the_action_panel_once', async () => {
    await launcherWith([row('light', [action('toggle'), action('on')])]);
    await fireEvent.keyDown(window, { key: 'Tab' });
    expect(await screen.findByRole('dialog', { name: 'Actions' })).toBeTruthy();
    // The panel focuses its filter, so the repetitions of the held key arrive there.
    const filter = screen.getByPlaceholderText('Find action…');
    await fireEvent.keyDown(filter, { key: 'Tab', repeat: true });
    await fireEvent.keyDown(filter, { key: 'Tab', repeat: true });
    expect(screen.queryByRole('dialog')).not.toBeNull();
  });

  it('a held arrow key still moves the selection', async () => {
    const box = await launcherWith([row('a', [action('x')]), row('b', [action('x')]), row('c', [action('x')])]);
    await fireEvent.keyDown(box, { key: 'ArrowDown' });
    await fireEvent.keyDown(box, { key: 'ArrowDown', repeat: true });
    const options = screen.getAllByRole('option');
    expect(options[2]).toHaveAttribute('aria-selected', 'true');
  });

  it('a held Ctrl+, opens the settings once', async () => {
    const box = await launcherWith([row('a', [action('x')])]);
    await fireEvent.keyDown(box, { key: ',', ctrlKey: true });
    await fireEvent.keyDown(box, { key: ',', ctrlKey: true, repeat: true });
    await fireEvent.keyDown(box, { key: ',', ctrlKey: true, repeat: true });
    await pause(10);
    expect(cmds('settings_open').length).toBe(1);
  });
});

// ---------------------------------------------------------------------------------------------
// Nachprüfung: Beenden, Speichern ohne Wirkung, Autostart, Diagnosen
// ---------------------------------------------------------------------------------------------

describe('settings window (Nachprüfung P2v2-M1, N3, N4, N5)', () => {
  function withSave(result: unknown): void {
    handler = (cmd) => {
      switch (cmd) {
        case 'settings_load':
          return snapshot({});
        case 'settings_save':
          return result;
        case 'providers':
          return [];
        default:
          return null;
      }
    };
  }

  // Angepasst nach P2v3-N2: Eine Speicherung ohne Wirkung zeigt die Datei wieder an und gilt beim
  // Beenden als Antwort (vorher blieb das Formular ungespeichert, und Beenden scheiterte).
  it('a save without effect is not reported as saved, shows the file again and quits', async () => {
    withSave({ result: 'unchanged' });
    render(Settings);
    await fireEvent.click(await screen.findByLabelText('Start with Windows'));
    await emit('settings-close-requested', { quit: true });
    await fireEvent.click(await screen.findByRole('button', { name: 'Save and quit' }));
    await waitFor(() => expect(screen.getByRole('status')).toHaveTextContent('Nothing to save'));
    expect(screen.getByRole('status')).not.toHaveTextContent(/^Saved/);
    await waitFor(() => expect(cmds('settings_close').length).toBe(1));
    expect(cmds('settings_close')[0]!.args).toEqual({ quit: true });
  });

  it('discarding before quitting quits', async () => {
    withSave({ result: 'saved', diagnostics: [] });
    render(Settings);
    await fireEvent.click(await screen.findByLabelText('Start with Windows'));
    await emit('settings-close-requested', { quit: true });
    await fireEvent.click(await screen.findByRole('button', { name: 'Discard and quit' }));
    await waitFor(() => expect(cmds('settings_close').length).toBe(1));
    expect(cmds('settings_close')[0]!.args).toEqual({ quit: true });
  });

  it('shows a failed autostart write, and the Task Manager note only while autostart is on', async () => {
    handler = (cmd) =>
      cmd === 'settings_load'
        ? snapshot({}, { state: 'disabled-by-user', error: null }, { autostart: false })
        : cmd === 'providers'
          ? []
          : null;
    const first = render(Settings);
    await screen.findByLabelText('Start with Windows');
    expect(screen.queryByText(/Task Manager/)).toBeNull();
    await fireEvent.click(screen.getByLabelText('Start with Windows'));
    expect(await screen.findByText(/Task Manager/)).toBeTruthy();
    first.unmount();

    handler = (cmd) =>
      cmd === 'settings_load' ? snapshot({}, { state: 'off', error: 'access denied' }, { autostart: true }) : cmd === 'providers' ? [] : null;
    render(Settings);
    expect(await screen.findByText('The autostart entry could not be changed: access denied')).toBeTruthy();
  });

  it('diagnostics are shown in German with their effect', async () => {
    setLanguage('de');
    const d: Diagnostic = {
      severity: 'error',
      path: 'integrations.services[1].url',
      line: 7,
      message: 'unsupported scheme; the entry "b" is skipped',
      code: 'invalid-value',
      effects: ['entry-skipped'],
      args: { detail: 'unsupported scheme', entry: 'b' },
    };
    render(Diagnostics, { props: { diagnostics: [d] } });
    expect(await screen.findByText('Ungültiger Wert: unsupported scheme; der Eintrag „b“ wird übersprungen')).toBeTruthy();
    // Without a translation of an effect the English text stays complete.
    expect(diagnosticText({ ...d, effects: ['brand-new'] })).toBe(d.message);
  });
});

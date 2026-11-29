// Reviewer-Tests Phase 2, Versuch 2 (Oberfläche).
//
// Übernommen nach der Behebung der Befunde: Inhalt unverändert, nur das Präfix `befund_` ist
// entfernt (die Tests bestehen jetzt).
//
// Gehört nach: ui/src/review/phase-2-attempt-2.test.ts (Vitest nimmt src/**/*.test.ts auf).
// Ausführen: Datei dorthin kopieren, `cd ui; npx vitest run src/review/phase-2-attempt-2.test.ts`,
// danach wieder entfernen.
//
// Die früheren `befund_`-Tests beschreiben das ERWARTETE Verhalten und schlagen mit dem Stand
// 0282eeb fehl; sie belegen Befunde im Bericht docs/reviews/phase-2-attempt-2.md. Die übrigen Tests
// sichern Verhalten ab, das bereits stimmt (Nachprüfung der Behebungen aus Versuch 1).

import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { emit } from '@tauri-apps/api/event';
import { mockIPC } from '@tauri-apps/api/mocks';
import { beforeEach, describe, expect, it } from 'vitest';
import { setLanguage } from '../lib/i18n';
import { api, settingsApi, type SettingsSnapshot } from '../lib/ipc';
import type { Action, Ranked, SearchUpdate, UiState } from '../lib/types';
import Launcher from '../launcher/Launcher.svelte';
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

const action = (id: string, risk: Action['risk'], shortcut?: string): Action => ({
  id,
  title: id,
  risk,
  kind: { type: 'invoke', command: id, args: null },
  ...(shortcut ? { shortcut } : {}),
});

const row = (id: string, title: string, actions: Action[]): Ranked => ({
  item: { id, title, actions },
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

const cmds = (name: string) => calls.filter((c) => c.cmd === name);
const pause = (ms: number) => new Promise((r) => setTimeout(r, ms));

async function launcherWith(items: Ranked[]): Promise<void> {
  render(Launcher);
  await screen.findByRole('combobox');
  await waitFor(() => expect(cmds('search').length).toBeGreaterThan(0));
  await emit('search-update', update(1, items));
  await screen.findAllByRole('option');
}

describe('Launcher: gehaltene Tasten (P2v2-N1)', () => {
  // Ein Schalter (z. B. Licht, ab Phase 5) ohne Rückfrage: confirm = "dangerous" ist Standard.
  const toggle = () => row('ha:light', 'Living room', [action('toggle', 'change', 'Ctrl+T')]);

  it('held_alt_number_runs_the_action_once', async () => {
    handler = (cmd) => (cmd === 'execute' ? { close: false, refresh: false } : null);
    await launcherWith([toggle()]);
    await fireEvent.keyDown(window, { key: '1', altKey: true });
    await waitFor(() => expect(cmds('execute').length).toBe(1));
    await pause(20); // the first run has finished
    // Auto-repeat of the held keys (Windows: after ~500 ms, then ~30 per second).
    await fireEvent.keyDown(window, { key: '1', altKey: true, repeat: true });
    await pause(20);
    await fireEvent.keyDown(window, { key: '1', altKey: true, repeat: true });
    await pause(20);
    expect(cmds('execute').length).toBe(1);
  });

  it('held_action_shortcut_runs_once', async () => {
    handler = (cmd) => (cmd === 'execute' ? { close: false, refresh: false } : null);
    await launcherWith([toggle()]);
    await fireEvent.keyDown(window, { key: 't', ctrlKey: true });
    await waitFor(() => expect(cmds('execute').length).toBe(1));
    expect(cmds('execute')[0]!.args).toMatchObject({ actionId: 'toggle' });
    await pause(20);
    await fireEvent.keyDown(window, { key: 't', ctrlKey: true, repeat: true });
    await pause(20);
    expect(cmds('execute').length).toBe(1);
  });

  it('held Enter runs once (Nachprüfung P2-M3)', async () => {
    handler = (cmd) => (cmd === 'execute' ? { close: false, refresh: false } : null);
    await launcherWith([toggle()]);
    await fireEvent.keyDown(window, { key: 'Enter' });
    await waitFor(() => expect(cmds('execute').length).toBe(1));
    await pause(20);
    await fireEvent.keyDown(window, { key: 'Enter', repeat: true });
    await pause(20);
    expect(cmds('execute').length).toBe(1);
  });
});

describe('Launcher: Bestätigung (Nachprüfung P2-M3)', () => {
  it('a press right after a quick release does not confirm, a later one does', async () => {
    handler = (cmd, a) => {
      if (cmd !== 'execute') return null;
      if (a.confirmation) return { close: false, refresh: false };
      // The question arrives only after Enter was already released.
      return pause(30).then(() => {
        throw { error: 'confirmation-required', message: 'Stop?', risk: 'dangerous', prompt: 'Stop?', token: 'tok-9' };
      });
    };
    await launcherWith([row('px:1', 'web', [action('open', 'safe'), action('vm.stop', 'dangerous')])]);
    await fireEvent.keyDown(window, { key: 'Enter', ctrlKey: true });
    await fireEvent.keyUp(window, { key: 'Enter', ctrlKey: true });
    await screen.findByRole('alertdialog');
    // Bounce: pressed again at once.
    await fireEvent.keyDown(window, { key: 'Enter' });
    await fireEvent.keyUp(window, { key: 'Enter' });
    await pause(20);
    expect(cmds('execute').filter((c) => c.args.confirmation).length).toBe(0);
    await pause(320);
    await fireEvent.keyDown(window, { key: 'Enter' });
    await waitFor(() => expect(cmds('execute').filter((c) => c.args.confirmation).length).toBe(1));
    expect(cmds('execute').at(-1)!.args).toMatchObject({ actionId: 'vm.stop', confirmation: 'tok-9' });
  });
});

describe('Fensterrechte der Oberfläche (P2v2-N7)', () => {
  const capability = (name: string): Set<string> =>
    new Set(
      (JSON.parse(readFileSync(resolve(repo, 'app/capabilities', name), 'utf8')).permissions as string[])
        .filter((p) => p.startsWith('allow-'))
        .map((p) => p.slice('allow-'.length).replaceAll('-', '_')),
    );

  async function commandsOf(fns: Record<string, (...args: never[]) => Promise<unknown>>): Promise<Set<string>> {
    for (const f of Object.values(fns)) {
      await (f as (...args: unknown[]) => Promise<unknown>)('x', 'y', null, 'z').catch(() => {});
    }
    return new Set(calls.map((c) => c.cmd));
  }

  it('every_launcher_command_is_granted_to_the_launcher', async () => {
    const used = await commandsOf(api);
    const granted = capability('launcher.json');
    expect([...used].filter((c) => !granted.has(c))).toEqual([]);
  });

  it('every settings command is granted to the settings window', async () => {
    const used = await commandsOf(settingsApi);
    const granted = capability('settings.json');
    expect([...used].filter((c) => !granted.has(c))).toEqual([]);
  });
});

describe('Einstellungen: Speichern mit gleichzeitigem config-changed (Nachprüfung P2-M8)', () => {
  const snapshot = (revision: string, autostart: boolean): SettingsSnapshot => ({
    config: {
      version: 1,
      general: { language: 'en', hotkey: 'Alt+Space', autostart, hide_on_blur: true, position: 'cursor-monitor', fullscreen: 'ignore', log_level: 'info' },
      appearance: { theme: 'system', backdrop: 'mica', width: 760, visible_results: 8, font_scale: 1, animations: true, status_line: true, preview: true },
      search: { timeout: '1500ms', remote_debounce: '120ms', max_results: 100, frecency: true, frecency_half_life: '14d', fallback: 'g' },
      actions: { confirm: 'dangerous', audit_log: true, audit_retention: '90d' },
      integrations: {},
    },
    schema,
    diagnostics: [],
    revision,
    config_file: 'C:/x/scry.toml',
    data_dir: 'C:/x',
    log_dir: 'C:/x/logs',
    autostart: { state: 'off', error: null },
  });

  it('the event the own save causes does not report a change made elsewhere', async () => {
    setLanguage('en');
    let current = snapshot('r1', true);
    handler = (cmd) => {
      switch (cmd) {
        case 'settings_load':
          return current;
        case 'settings_save':
          // As in the app: the backend writes, reloads and emits before it answers.
          current = snapshot('r2', false);
          void emit('config-changed', { ...ui, language: 'en' });
          return { result: 'saved', diagnostics: [] };
        case 'providers':
          return [];
        default:
          return null;
      }
    };
    render(Settings);
    await fireEvent.click(await screen.findByLabelText('Start with Windows'));
    await fireEvent.click(await screen.findByRole('button', { name: 'Save' }));
    await waitFor(() => expect(screen.getByRole('status')).toHaveTextContent('Saved'));
    await pause(50);
    expect(screen.queryByRole('alert')).toBeNull();
    expect(screen.queryByRole('button', { name: 'Save' })).toBeNull();
    expect(screen.getByLabelText('Start with Windows')).not.toBeChecked();
  });
});

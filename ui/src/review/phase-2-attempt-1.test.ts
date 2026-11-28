// Reviewer-Tests Phase 2, Versuch 1 (Oberfläche).
//
// Übernommen nach der Behebung der Befunde: Inhalt unverändert, nur das Präfix `befund_` ist
// entfernt (die Tests bestehen jetzt).
//
// Gehört nach: ui/src/review/phase-2-attempt-1.test.ts (Vitest nimmt src/**/*.test.ts auf).
// Ausführen: Datei dorthin kopieren, `cd ui; npx vitest run src/review`, danach wieder entfernen.
//
// Die früheren `befund_`-Tests beschreiben das ERWARTETE Verhalten und schlagen mit dem Stand
// 8a14a19 fehl; sie belegen die Befunde im Bericht docs/reviews/phase-2-attempt-1.md. Die übrigen
// Tests sichern Verhalten ab, das bereits stimmt.
//
// Wichtig: Diese Datei muss ein eigenes Modul-Umfeld haben (eigene Datei), damit `lib/i18n` mit
// seinem Startwert ('de') geladen wird – nur so zeigt sich P2-H1.

import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { emit } from '@tauri-apps/api/event';
import { mockIPC } from '@tauri-apps/api/mocks';
import { beforeEach, describe, expect, it } from 'vitest';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import type { Ranked, SearchUpdate, UiState } from '../lib/types';
import Launcher from '../launcher/Launcher.svelte';
import Settings from '../settings/Settings.svelte';
import { diffOps } from '../settings/diff';
import { setLanguage } from '../lib/i18n';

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

const row = (id: string, title: string, extra: Partial<Ranked['item']> = {}): Ranked => ({
  item: {
    id,
    title,
    actions: [
      { id: 'open', title: 'Open', risk: 'safe', kind: { type: 'open', target: 'https://x' } },
      { id: 'vm.stop', title: 'Stop', risk: 'dangerous', kind: { type: 'invoke', command: 'vm.stop', args: null } },
    ],
    ...extra,
  },
  provider: 'px',
  provider_name: 'Proxmox',
  score: 1,
  confirm_default: false,
});

const update = (generation: number, items: Ranked[], extra: Partial<SearchUpdate> = {}): SearchUpdate => ({
  generation,
  query: { raw: 'web', text: 'web', keyword: null, generation },
  items,
  providers: [],
  scope: [],
  fallback: false,
  done: true,
  ...extra,
});

type Call = { cmd: string; args: Record<string, unknown> };
let calls: Call[];
let executeImpl: (args: Record<string, unknown>) => unknown;
let uiDelay = 0;

const schema = JSON.parse(readFileSync(resolve(import.meta.dirname, '../../../schema/scry.schema.json'), 'utf8'));

beforeEach(() => {
  // Startwert des Moduls (frisch geladen): Deutsch.
  setLanguage('de');
  calls = [];
  uiDelay = 0;
  executeImpl = () => ({ close: false, refresh: false });
  mockIPC(
    async (cmd, args) => {
      calls.push({ cmd, args: (args ?? {}) as Record<string, unknown> });
      switch (cmd) {
        case 'ui_state_get':
          if (uiDelay) await new Promise((r) => setTimeout(r, uiDelay));
          return ui;
        case 'execute':
          return executeImpl((args ?? {}) as Record<string, unknown>);
        case 'settings_load':
          return {
            config: { version: 1, general: { language: 'en', hotkey: 'Alt+Space', autostart: false }, integrations: {} },
            schema,
            diagnostics: [],
            config_file: 'C:/x/scry.toml',
            data_dir: 'C:/x',
            log_dir: 'C:/x/logs',
            autostart: { state: 'off', error: null },
          };
        case 'providers':
          return [];
        default:
          return null;
      }
    },
    { shouldMockEvents: true },
  );
});

const cmds = (name: string) => calls.filter((c) => c.cmd === name);

describe('P2-H1: Sprache wird nicht reaktiv übernommen', () => {
  it('settings_navigation_follows_the_language_of_the_backend', async () => {
    uiDelay = 20; // Antwort kommt (wie in der App) nach dem ersten Rendern
    render(Settings);
    await waitFor(() => expect(cmds('ui_state_get').length).toBe(1));
    await new Promise((r) => setTimeout(r, 60));
    // Englische Oberfläche: die Navigation muss "General" zeigen, nicht "Allgemein".
    expect(screen.queryByRole('button', { name: 'General' })).not.toBeNull();
  });

  it('launcher_search_box_label_follows_the_language', async () => {
    uiDelay = 20;
    render(Launcher);
    const input = await screen.findByRole('combobox');
    await new Promise((r) => setTimeout(r, 60));
    expect(input).toHaveAttribute('aria-label', 'Search…');
  });
});

describe('Launcher', () => {
  async function ready() {
    render(Launcher);
    await screen.findByRole('combobox');
    await waitFor(() => expect(cmds('search').length).toBeGreaterThan(0));
    await waitFor(() => expect(cmds('ui_state_get').length).toBe(1));
  }

  it('holding_enter_does_not_confirm_a_dangerous_action', async () => {
    // P2-M3: Tastenwiederholung (gehaltenes Enter) bestätigt die gefährliche Aktion sofort.
    let n = 0;
    executeImpl = (args) => {
      n++;
      if (!args.confirmation) {
        throw { error: 'confirmation-required', message: 'Stop?', risk: 'dangerous', prompt: 'Stop "web"?', token: `t${n}` };
      }
      return { close: false, refresh: false, message: 'stopping' };
    };
    await ready();
    await emit('search-update', update(1, [row('px:1', 'web', { actions: [
      { id: 'vm.stop', title: 'Stop', risk: 'dangerous', kind: { type: 'invoke', command: 'vm.stop', args: null } },
    ] })]));
    await screen.findAllByRole('option');
    await fireEvent.keyDown(window, { key: 'Enter' });
    await screen.findByRole('alertdialog');
    // Auto-Repeat des weiterhin gedrückten Enter:
    await fireEvent.keyDown(window, { key: 'Enter', repeat: true });
    await new Promise((r) => setTimeout(r, 20));
    expect(cmds('execute').filter((c) => c.args.confirmation).length).toBe(0);
  });

  it('reopening_after_a_cancelled_search_does_not_spin_forever', async () => {
    // P2-M4: Ausblenden bricht die Suche ab (kein abschließendes Update); innerhalb von 60 s
    // wieder geöffnet, bleibt der Zustand "pending" stehen und es wird nicht neu gesucht.
    await ready();
    await emit('search-update', update(3, [row('px:1', 'web')], {
      done: false,
      providers: [{ id: 'px', name: 'Proxmox', state: 'pending' }] as unknown as SearchUpdate['providers'],
    }));
    await screen.findAllByRole('option');
    const before = cmds('search').length;
    await emit('launcher-hidden', null);
    await emit('launcher-shown', { reset: false, query: null });
    await new Promise((r) => setTimeout(r, 20));
    expect(cmds('search').length).toBeGreaterThan(before);
  });

  it('duplicate_badges_do_not_break_the_result_list', async () => {
    // P2-M5: Badges sind nach ihrem Text geschlüsselt; zwei gleiche Texte (Daten eines Systems)
    // werfen each_key_duplicate, danach rendert die Liste keine neuen Ergebnisse mehr.
    await ready();
    const errors: unknown[] = [];
    const onError = (e: ErrorEvent) => {
      errors.push(e.error);
      e.preventDefault();
    };
    window.addEventListener('error', onError);
    try {
      await emit('search-update', update(1, [row('px:1', 'web-01', { badges: [{ text: 'up', tone: 'ok' }, { text: 'up', tone: 'ok' }] })]));
      await new Promise((r) => setTimeout(r, 20));
      await emit('search-update', update(2, [row('px:2', 'next result')]));
      await new Promise((r) => setTimeout(r, 20));
    } catch (e) {
      errors.push(e);
    } finally {
      window.removeEventListener('error', onError);
    }
    expect(errors).toEqual([]);
    // Die Zeile mit den doppelten Badges muss beide Badges zeigen.
    await emit('search-update', update(3, [row('px:3', 'web-03', { badges: [{ text: 'up', tone: 'ok' }, { text: 'up', tone: 'ok' }] })]));
    await new Promise((r) => setTimeout(r, 20));
    expect(screen.queryAllByText('up').length).toBe(2);
  });

  it('ctrl_enter_without_second_action_does_not_run_the_default', async () => {
    // P2-N: Ctrl+Enter soll die zweite Aktion ausführen; fehlt sie, darf nicht die erste laufen.
    await ready();
    await emit('search-update', update(1, [row('px:1', 'web', { actions: [
      { id: 'open', title: 'Open', risk: 'safe', kind: { type: 'open', target: 'https://x' } },
    ] })]));
    await screen.findAllByRole('option');
    await fireEvent.keyDown(window, { key: 'Enter', ctrlKey: true });
    await new Promise((r) => setTimeout(r, 20));
    expect(cmds('execute').length).toBe(0);
  });

  it('keeps older updates out and runs Alt+2 on the second row', async () => {
    await ready();
    await emit('search-update', update(7, [row('px:a', 'alpha'), row('px:b', 'beta')]));
    await emit('search-update', update(6, [row('px:old', 'old')]));
    await screen.findByText('beta');
    expect(screen.queryByText('old')).toBeNull();
    await fireEvent.keyDown(window, { key: '2', altKey: true });
    await waitFor(() => expect(cmds('execute').length).toBe(1));
    expect(cmds('execute')[0]!.args).toMatchObject({ itemId: 'px:b', actionId: 'open' });
  });

  it('markdown previews contain no links, images or scripts', async () => {
    const { renderMarkdown } = await import('../lib/markdown');
    const html = renderMarkdown('[x](javascript:alert(1)) ![i](https://t.example/p.gif) <img src=x onerror=alert(1)> <script>alert(1)</script> <a href="file:///c:/">f</a>');
    expect(html).not.toMatch(/href|<img|<script|onerror/i);
  });
});

describe('Einstellungen: Diff', () => {
  it('removing a middle entry edits the following entries and drops the last', () => {
    const a = { name: 'a', url: 'https://a' };
    const b = { name: 'b', url: 'https://b' };
    const c = { name: 'c', url: 'https://c' };
    const ops = diffOps({ integrations: { services: [a, b, c] } }, { integrations: { services: [a, c] } });
    // Index-basiert: Eintrag 1 wird zu "c" umgeschrieben, Eintrag 2 entfernt. Kommentare von "b"
    // bleiben damit an "c" hängen (siehe P2-N-Befund zu index-basierten Änderungen).
    expect(ops).toEqual([
      { path: ['integrations', 'services', 1, 'name'], value: 'c' },
      { path: ['integrations', 'services', 1, 'url'], value: 'https://c' },
      { path: ['integrations', 'services', 2] },
    ]);
  });
});

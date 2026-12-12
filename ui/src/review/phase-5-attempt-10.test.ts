// Reviewer-Tests Phase 5 (Network, home and services), Versuch 10 (Nachtrag, Twitch: Cavea,
// eine Einstellung je Öffnungsweg, Client-ID aus Vault).
//
// Übernommen aus review-tests/phase-5-attempt-10.test.ts (Bericht:
// docs/reviews/phase-5-attempt-10.md). Geprüfter Stand: 571bee8. Alle Tests sind Gegenproben: Mittelklick in der Ergebniszeile, Rückfrage bei einer Geste auf eine riskante Aktion,
// Tasten im gefilterten Aktionsmenü und das Speichern der Einstellungen je Öffnungsweg.

import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { createEvent, fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { emit } from '@tauri-apps/api/event';
import { mockIPC } from '@tauri-apps/api/mocks';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { setLanguage } from '../lib/i18n';
import type { Action, Ranked, SearchUpdate, UiState } from '../lib/types';
import ActionPanel from '../launcher/ActionPanel.svelte';
import Launcher from '../launcher/Launcher.svelte';
import ResultRow from '../launcher/ResultRow.svelte';
import Integrations from '../settings/pages/Integrations.svelte';

const schema = JSON.parse(readFileSync(resolve(import.meta.dirname, '../../../schema/scry.schema.json'), 'utf8'));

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

const act = (id: string, risk: Action['risk'] = 'safe'): Action => ({
  id,
  title: id,
  risk,
  kind: { type: 'invoke', command: id, args: null },
});

type Call = { cmd: string; args: Record<string, unknown> };
let calls: Call[];
let executeImpl: (args: Record<string, unknown>) => unknown;
let handlers: Record<string, (args: Record<string, unknown>) => unknown>;

beforeEach(() => {
  setLanguage('en');
  calls = [];
  handlers = {};
  executeImpl = () => ({ close: true, refresh: false });
  mockIPC(
    (cmd, args) => {
      const a = (args ?? {}) as Record<string, unknown>;
      calls.push({ cmd, args: a });
      if (cmd === 'ui_state_get') return ui;
      if (cmd === 'status_get') return { empty: true, worst: null, ok: 0, degraded: 0, down: 0, unknown: 0, problems: [], text: 'Scry' };
      if (cmd === 'execute') return executeImpl(a);
      const h = handlers[cmd];
      return h ? h(a) : null;
    },
    { shouldMockEvents: true },
  );
});

const cmds = (name: string) => calls.filter((c) => c.cmd === name);

const update = (generation: number, items: Ranked[]): SearchUpdate => ({
  generation,
  query: { raw: '', text: '', keyword: null, generation },
  items,
  providers: [],
  scope: [],
  fallback: false,
  done: true,
});

describe('Ergebniszeile: Mittelklick', () => {
  const ranked: Ranked = {
    item: { id: 'tw:1', title: 'streamer', actions: [act('watch'), act('browser')], gestures: { middle_click: 'browser' } },
    provider: 'tw',
    provider_name: 'Twitch',
    score: 1,
    confirm_default: false,
  };

  it('verhindert das Scrollen per Mausrad, ruft nur beim Mittelklick onmiddle, beim Klick nur onrun', async () => {
    const onrun = vi.fn();
    const onmiddle = vi.fn();
    render(ResultRow, { props: { ranked, query: '', selected: true, index: 0, onselect: vi.fn(), onrun, onmiddle } });
    const row = screen.getByRole('option');
    const middleDown = createEvent.mouseDown(row, { button: 1 });
    await fireEvent(row, middleDown);
    expect(middleDown.defaultPrevented).toBe(true);
    const leftDown = createEvent.mouseDown(row, { button: 0 });
    await fireEvent(row, leftDown);
    expect(leftDown.defaultPrevented).toBe(false);
    await fireEvent(row, new MouseEvent('auxclick', { button: 1, bubbles: true }));
    expect(onmiddle).toHaveBeenCalledTimes(1);
    expect(onrun).not.toHaveBeenCalled();
    await fireEvent.click(row);
    expect(onrun).toHaveBeenCalledTimes(1);
    expect(onmiddle).toHaveBeenCalledTimes(1);
    // Rechte Taste und „Zurück“-Taste der Maus sind kein Mittelklick.
    await fireEvent(row, new MouseEvent('auxclick', { button: 2, bubbles: true }));
    await fireEvent(row, new MouseEvent('auxclick', { button: 3, bubbles: true }));
    expect(onmiddle).toHaveBeenCalledTimes(1);
  });
});

describe('Launcher: Geste auf eine riskante Aktion', () => {
  it('ein Klick auf eine Geste mit Rückfrage bestätigt genau diese Aktion, nicht die erste', async () => {
    let first = true;
    executeImpl = () => {
      if (first) {
        first = false;
        throw { error: 'confirmation-required', message: 'Restart?', risk: 'change', prompt: 'Restart?', token: 'tok-9' };
      }
      return { close: false, refresh: false, message: 'restarting' };
    };
    render(Launcher);
    await screen.findByRole('combobox');
    await waitFor(() => expect(cmds('search').length).toBeGreaterThan(0));
    const ranked: Ranked = {
      item: { id: 'px:1', title: 'web', actions: [act('open'), act('vm.restart', 'change')], gestures: { click: 'vm.restart' } },
      provider: 'px',
      provider_name: 'Proxmox',
      score: 1,
      confirm_default: false,
    };
    await emit('search-update', update(1, [ranked]));
    const [row] = await screen.findAllByRole('option');
    await fireEvent.click(row!);
    await screen.findByRole('alertdialog');
    expect(cmds('execute')[0]!.args).toMatchObject({ itemId: 'px:1', actionId: 'vm.restart', confirmation: null });
    await new Promise((r) => setTimeout(r, 320));
    await fireEvent.keyDown(window, { key: 'Enter' });
    await waitFor(() => expect(cmds('execute').length).toBe(2));
    expect(cmds('execute')[1]!.args).toMatchObject({ itemId: 'px:1', actionId: 'vm.restart', confirmation: 'tok-9' });
  });
});

describe('Aktionsmenü: Tasten beim Filtern', () => {
  it('Strg/Umschalt+↵ bleiben beim Filtern an der Aktion, die sie ausführen', async () => {
    const actions = [act('watch'), act('browser'), act('cavea'), act('chat')];
    render(ActionPanel, { props: { actions, gestures: { ctrl_enter: 'cavea', shift_enter: 'browser' }, onrun: vi.fn(), onclose: vi.fn() } });
    const all = screen.getAllByRole('option').map((o) => o.querySelector('kbd')?.textContent);
    expect(all).toEqual(['↵', 'Shift+↵', 'Ctrl+↵', '']);
    await userEvent.type(screen.getByRole('textbox'), 'cav');
    const left = screen.getAllByRole('option');
    expect(left.map((o) => o.querySelector('.label')?.textContent)).toEqual(['cavea']);
    expect(left[0]!.querySelector('kbd')?.textContent).toBe('Ctrl+↵');
  });
});

describe('Einstellungen: je Öffnungsweg ein Programm', () => {
  it('speichert die Wahl als Wert und entfernt sie bei „ungesetzt“', async () => {
    handlers.twitch_state = () => ({ login: 'viewer', streamlink: null, cavea: null, chatterino: null });
    const saved = { twitch: [{ name: 'me' }] };
    const value: Record<string, unknown[]> = structuredClone(saved);
    const r = render(Integrations, { props: { schema, value, saved } });
    await fireEvent.click(screen.getByRole('button', { name: /^\s*me/ }));
    // Ohne client_id kein Pflichtfeld mehr: Der Standard steht als Platzhalter da.
    const cid = screen.getByLabelText(/Client ID/) as HTMLInputElement;
    // Seit der Zugangsdaten-Regel vom 29.11. zeigt der Platzhalter die Vault-Quelle mit "#".
    expect(cid.placeholder).toBe('Default: apps/windows/scry/oauth#CLIENT_ID');
    const click = screen.getByLabelText('A click opens') as HTMLSelectElement;
    await fireEvent.change(click, { target: { value: 'cavea' } });
    const middle = screen.getByLabelText('A middle click opens') as HTMLSelectElement;
    await fireEvent.change(middle, { target: { value: 'browser' } });
    await waitFor(() => expect(click.value).toBe('cavea'));
    await fireEvent.change(click, { target: { value: '' } });
    await waitFor(() => expect(click.value).toBe(''));
    expect(middle.value).toBe('browser');
    r.unmount();
  });
});

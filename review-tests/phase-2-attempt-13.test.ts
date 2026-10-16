// Reviewer-Tests Phase 2, Nachtrag (Versuch 13), Oberfläche: Auswahl beim Suchen.
//
// Geprüfter Stand: 6c4f295 (Zweig launcher-selection). Gehört nach
// ui/src/review/phase-2-attempt-13.test.ts. Tests mit dem Präfix `befund_` beschreiben das
// ERWARTETE Verhalten und schlagen mit diesem Stand fehl; sie belegen Befunde in
// docs/reviews/phase-2-attempt-13.md. Die übrigen Tests sind Gegenproben und bestehen.

import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { emit } from '@tauri-apps/api/event';
import { mockIPC } from '@tauri-apps/api/mocks';
import { beforeEach, describe, expect, it } from 'vitest';
import type { Ranked, SearchUpdate, UiState } from '../lib/types';
import Launcher from '../launcher/Launcher.svelte';

const ui: UiState = {
  version: '0.1.0',
  language: 'en',
  theme: 'dark',
  accent: '#7c5cff',
  system_accent: '#7c5cff',
  backdrop: 'mica',
  width: 760,
  visible_results: 8,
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
    title: `web ${id}`,
    actions: [
      { id: 'open', title: 'Open', risk: 'safe', kind: { type: 'open', target: 'https://x' } },
      { id: 'vm.stop', title: 'Stop', risk: 'dangerous', kind: { type: 'invoke', command: 'vm.stop', args: null } },
    ],
  },
  provider: 'px',
  provider_name: 'Proxmox',
  score: 1,
  confirm_default: false,
});

const upd = (generation: number, raw: string, ids: string[], extra: Partial<SearchUpdate> = {}): SearchUpdate => ({
  generation,
  query: { raw, text: raw.trim(), keyword: null, generation },
  items: ids.map((id) => row(id)),
  providers: [],
  scope: [],
  fallback: false,
  done: true,
  ...extra,
});

type Call = { cmd: string; args: Record<string, unknown> };
let calls: Call[];
let executeImpl: (args: Record<string, unknown>) => unknown;

beforeEach(() => {
  calls = [];
  executeImpl = () => ({ close: false, refresh: false });
  mockIPC(
    (cmd, args) => {
      calls.push({ cmd, args: (args ?? {}) as Record<string, unknown> });
      if (cmd === 'ui_state_get') return ui;
      if (cmd === 'status_get') return { empty: true, worst: null, ok: 0, degraded: 0, down: 0, unknown: 0, problems: [], text: 'Scry' };
      if (cmd === 'execute') return executeImpl((args ?? {}) as Record<string, unknown>);
      return null;
    },
    { shouldMockEvents: true },
  );
});

const cmds = (name: string) => calls.filter((c) => c.cmd === name);
const options = () => [...document.querySelectorAll<HTMLElement>('#results [role="option"]')];
const selectedId = () => options().find((o) => o.getAttribute('aria-selected') === 'true')?.getAttribute('data-id');

async function typed(text: string, gen: number, ids: string[]) {
  render(Launcher);
  const input = await screen.findByRole('combobox');
  await waitFor(() => expect(cmds('search').length).toBeGreaterThan(0));
  await userEvent.type(input, text);
  await emit('search-update', upd(gen, text, ids));
  await waitFor(() => expect(options()).toHaveLength(ids.length));
  return input;
}

describe('Gegenproben', () => {
  it('nach dem Anzeigen: die erste Bewegung merkt sich nur die Stelle, die zweite wählt', async () => {
    await typed('web', 1, ['a', 'b', 'c']);
    await emit('launcher-hidden', null);
    await emit('launcher-shown', { reset: false, query: null });
    await emit('search-update', upd(2, 'web', ['a', 'b', 'c']));
    await waitFor(() => expect(selectedId()).toBe('a'));
    // Das Fenster erscheint unter dem Zeiger: Windows meldet eine Bewegung an der Stelle.
    await fireEvent.mouseMove(options()[2]!, { clientX: 300, clientY: 260 });
    expect(selectedId()).toBe('a');
    // Eine echte Bewegung danach wählt sofort (kein zweites Verschlucken).
    await fireEvent.mouseMove(options()[2]!, { clientX: 301, clientY: 260 });
    expect(selectedId()).toBe('c');
  });

  it('Zeiger ruht im Fenster außerhalb der Liste (Suchfeld): eine darunter wachsende Zeile wählt nichts', async () => {
    const input = await typed('web', 1, ['a', 'b']);
    // Ohne Verlassen des Fensters: das Fenster kennt die Stelle über dem Suchfeld.
    await fireEvent.mouseMove(input, { clientX: 300, clientY: 20 });
    await emit('search-update', upd(1, 'web', ['z', 'y', 'a', 'b']));
    await waitFor(() => expect(options()).toHaveLength(4));
    await fireEvent.mouseMove(options()[3]!, { clientX: 300, clientY: 20 });
    expect(selectedId()).toBe('z');
  });

  it('mouseout zwischen zwei Zeilen setzt den Zeiger nicht zurück', async () => {
    await typed('web', 1, ['a', 'b', 'c']);
    await fireEvent.mouseMove(options()[0]!, { clientX: 10, clientY: 10 });
    await fireEvent.mouseOut(options()[0]!, { relatedTarget: options()[1]! });
    await fireEvent.mouseMove(options()[1]!, { clientX: 10, clientY: 40 });
    expect(selectedId()).toBe('b');
  });

  it('eine Mausbewegung vor dem ersten Ergebnis der neuen Eingabe zählt nicht für sie', async () => {
    const input = await typed('web', 1, ['a', 'b']);
    await fireEvent.mouseMove(options()[0]!, { clientX: 10, clientY: 10 });
    await userEvent.type(input, 'x');
    await fireEvent.mouseMove(options()[1]!, { clientX: 10, clientY: 40 });
    expect(selectedId()).toBe('b');
    await emit('search-update', upd(2, 'webx', ['p', 'q']));
    await waitFor(() => expect(selectedId()).toBe('p'));
    await emit('search-update', upd(2, 'webx', ['n', 'o', 'p', 'q']));
    await waitFor(() => expect(options()).toHaveLength(4));
    expect(selectedId()).toBe('n');
  });

  it('Bild ab schließt eine offene Rückfrage', async () => {
    executeImpl = () => {
      throw { error: 'confirmation-required', message: 'p', risk: 'dangerous', prompt: 'p', token: 't' };
    };
    await typed('web', 1, ['a', 'b', 'c']);
    await fireEvent.keyDown(window, { key: 'Enter', ctrlKey: true });
    await fireEvent.keyUp(window, { key: 'Enter' });
    await screen.findByRole('alertdialog');
    await fireEvent.keyDown(window, { key: 'PageDown' });
    expect(screen.queryByRole('alertdialog')).toBeNull();
  });

  it('offenes Panel folgt seinem Ergebnis auch nach einer Bewegung und weiteren Ergebnissen', async () => {
    await typed('web', 1, ['a', 'b']);
    await fireEvent.keyDown(window, { key: 'ArrowDown' });
    await fireEvent.keyDown(window, { key: 'Tab' });
    const panel = await screen.findByRole('dialog');
    await emit('search-update', upd(1, 'web', ['z', 'y', 'a', 'b']));
    await waitFor(() => expect(options()).toHaveLength(4));
    expect(selectedId()).toBe('b');
    await fireEvent.keyDown(panel.querySelector('input')!, { key: 'Enter' });
    await waitFor(() => expect(cmds('execute').length).toBe(1));
    expect(cmds('execute')[0]!.args).toMatchObject({ itemId: 'b', actionId: 'open' });
  });
});

describe('Befunde', () => {
  it('befund_P2v13_M1: der Weg der Maus zum offenen Aktionspanel wechselt dessen Ergebnis nicht', async () => {
    await typed('web', 1, ['a', 'b', 'c']);
    // Der Zeiger ist im Fenster bekannt (er ruht über Zeile a).
    await fireEvent.mouseMove(options()[0]!, { clientX: 400, clientY: 70 });
    await fireEvent.keyDown(window, { key: 'Tab' });
    const panel = await screen.findByRole('dialog');
    // Auf dem Weg zum Panel (rechts unten, über den Zeilen) streift der Zeiger Zeile c.
    await fireEvent.mouseMove(options()[2]!, { clientX: 500, clientY: 150 });
    const open = screen.queryByRole('dialog');
    if (open) {
      await fireEvent.keyDown(panel.querySelector('input')!, { key: 'Enter' });
      await waitFor(() => expect(cmds('execute').length).toBe(1));
      // Das Panel wurde für „a“ geöffnet.
      expect(cmds('execute')[0]!.args).toMatchObject({ itemId: 'a' });
    }
  });

  it('befund_P2v13_N1: eine Meldung beim Anzeigen vor `launcher-shown` wählt keine Zeile (Zeiger beim Verbergen vergessen)', async () => {
    await typed('web', 1, ['a', 'b', 'c']);
    // Der Zeiger war im Fenster (über Zeile a); beim Verbergen kam kein `mouseout`.
    await fireEvent.mouseMove(options()[0]!, { clientX: 300, clientY: 70 });
    await emit('launcher-hidden', null);
    // `launcher::show` ruft `w.show()` vor `emit("launcher-shown")`: die Bewegung, die Windows
    // beim Erscheinen unter dem (inzwischen bewegten) Zeiger erzeugt, kann vorher ankommen.
    await fireEvent.mouseMove(options()[2]!, { clientX: 300, clientY: 260 });
    await emit('launcher-shown', { reset: false, query: null });
    await emit('search-update', upd(2, 'web', ['n', 'a', 'b', 'c']));
    await waitFor(() => expect(options()).toHaveLength(4));
    expect(selectedId()).toBe('n');
  });

  it('befund_P2v13_N2: ohne `mouseout` wählt eine Zeile, die unter den Zeiger wächst, sich weiter selbst', async () => {
    await typed('web', 1, ['a', 'b']);
    // Zeiger zuletzt im Fenster über Zeile b gesehen, dann nach unten aus dem Fenster bewegt,
    // ohne dass ein `mouseout` mit `relatedTarget === null` ankam.
    await fireEvent.mouseMove(options()[1]!, { clientX: 300, clientY: 110 });
    await emit('search-update', upd(1, 'web', ['z', 'y', 'a', 'b']));
    await waitFor(() => expect(options()).toHaveLength(4));
    // Das Fenster ist gewachsen; Windows meldet die Stelle des ruhenden Zeigers.
    await fireEvent.mouseMove(options()[3]!, { clientX: 300, clientY: 260 });
    await emit('search-update', upd(1, 'web', ['x', 'z', 'y', 'a', 'b']));
    await waitFor(() => expect(options()).toHaveLength(5));
    expect(selectedId()).toBe('x');
  });

  it('befund_P2v13_N3: fällt das Ergebnis des offenen Panels heraus, führt Enter nichts auf einem anderen aus', async () => {
    await typed('web', 1, ['a', 'b', 'c']);
    await fireEvent.keyDown(window, { key: 'ArrowDown' });
    await fireEvent.keyDown(window, { key: 'ArrowDown' });
    await fireEvent.keyDown(window, { key: 'Tab' });
    const panel = await screen.findByRole('dialog');
    // Bessere Ergebnisse verdrängen „c“ über `max_results`.
    await emit('search-update', upd(1, 'web', ['z', 'y', 'a', 'b']));
    await waitFor(() => expect(options()).toHaveLength(4));
    if (screen.queryByRole('dialog')) {
      await fireEvent.keyDown(panel.querySelector('input')!, { key: 'Enter' });
    }
    await new Promise((r) => setTimeout(r, 20));
    expect(cmds('execute').filter((c) => c.args.itemId !== 'c')).toHaveLength(0);
  });
});

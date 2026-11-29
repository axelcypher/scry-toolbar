// Reviewer-Tests Phase 2, Nachtrag (Versuch 12), Oberfläche: Auswahl beim Suchen.
//
// Übernommen aus review-tests/phase-2-attempt-12.test.ts (Bericht: docs/reviews/phase-2-attempt-12.md),
// geprüfter Stand 51ff6e9. Die Tests zu den Befunden (vorher mit dem Präfix `befund_`:
// P2v12-M1, M2, N1) bestehen nach der Behebung; die übrigen sind Gegenproben.
//
// Angepasst: Im Test zu P2v12-M2 verlässt der Zeiger vorher das Fenster (siehe dort). Seit
// P2v13-N2 zeichnet nach einem Update das erste Mausereignis nur auf (Mausgegenprobe).

import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { emit } from '@tauri-apps/api/event';
import { mockIPC } from '@tauri-apps/api/mocks';
import { beforeEach, describe, expect, it } from 'vitest';
import type { Ranked, SearchUpdate, UiState } from '../lib/types';
import Launcher from '../launcher/Launcher.svelte';
import { nextSelection } from '../launcher/logic';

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
  status_line: false,
  preview: true,
  hotkey: 'Alt+Space',
  hotkey_error: null,
  diagnostics: [],
};

const row = (id: string, risk: 'safe' | 'dangerous' = 'safe'): Ranked => ({
  item: {
    id,
    title: `web ${id}`,
    actions: [
      { id: 'open', title: 'Open', risk: 'safe', kind: { type: 'open', target: 'https://x' } },
      { id: 'vm.stop', title: 'Stop', risk, kind: { type: 'invoke', command: 'vm.stop', args: null } },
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
  executeImpl = () => ({ close: true, refresh: false });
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
// Nur die Ergebniszeilen (das Aktionspanel hat eigene Optionen).
const options = () => [...document.querySelectorAll<HTMLElement>('#results [role="option"]')];
const selectedId = () => options().find((o) => o.getAttribute('aria-selected') === 'true')?.getAttribute('data-id');

async function setup() {
  render(Launcher);
  const input = await screen.findByRole('combobox');
  await waitFor(() => expect(cmds('search').length).toBeGreaterThan(0));
  return input;
}

async function typed(text: string, gen: number, ids: string[]) {
  const input = await setup();
  await userEvent.type(input, text);
  await emit('search-update', upd(gen, text, ids));
  await waitFor(() => expect(options()).toHaveLength(ids.length));
  return input;
}

describe('Gegenproben', () => {
  it('nextSelection: gleiche Eingabe mit Keyword, unbewegt oben, bewegt folgt', () => {
    const a = upd(1, 'px web', ['px:a', 'px:b']);
    const b = upd(1, 'px web', ['px:c', 'px:a', 'px:b']);
    expect(nextSelection(a, 1, b, false)).toBe(0);
    expect(nextSelection(a, 1, b, true)).toBe(2);
    // Ein Leerzeichen mehr ist eine andere Eingabe (raw ist der gesendete Text, unverändert).
    expect(nextSelection(a, 1, upd(2, 'px web ', ['px:c', 'px:a', 'px:b']), true)).toBe(0);
  });

  it('Nachlieferung ohne Bewegung: oben bleibt gewählt, auch beim Ersatz', async () => {
    await typed('web', 1, ['l:1', 'l:2']);
    await emit('search-update', upd(1, 'web', ['r:1', 'r:2', 'l:1', 'l:2']));
    await waitFor(() => expect(options()).toHaveLength(4));
    expect(selectedId()).toBe('r:1');
    await emit('search-update', upd(1, 'web', ['f:1'], { fallback: true }));
    await waitFor(() => expect(options()).toHaveLength(1));
    expect(selectedId()).toBe('f:1');
  });

  it('Wiederanzeigen ohne Zurücksetzen behält eine gewählte Zeile', async () => {
    await typed('web', 1, ['a', 'b', 'c']);
    await fireEvent.keyDown(window, { key: 'ArrowDown' });
    await fireEvent.keyDown(window, { key: 'ArrowDown' });
    expect(selectedId()).toBe('c');
    await emit('launcher-hidden', null);
    await emit('launcher-shown', { reset: false, query: null });
    await emit('search-update', upd(2, 'web', ['a', 'b', 'c']));
    await waitFor(() => expect(selectedId()).toBe('c'));
    // Ctrl+R mit gewählter Zeile: sie bleibt, auch wenn etwas davor kommt.
    await fireEvent.keyDown(window, { key: 'r', ctrlKey: true });
    await emit('search-update', upd(3, 'web', ['z', 'a', 'b', 'c']));
    await waitFor(() => expect(selectedId()).toBe('c'));
  });

  it('Wiederanzeigen mit Zurücksetzen und Esc beginnen oben', async () => {
    const input = await typed('web', 1, ['a', 'b', 'c']);
    await fireEvent.keyDown(window, { key: 'ArrowDown' });
    await fireEvent.keyDown(window, { key: 'Escape' });
    expect((input as HTMLInputElement).value).toBe('');
    await emit('search-update', upd(2, '', ['x', 'y', 'z']));
    await waitFor(() => expect(selectedId()).toBe('x'));
    await emit('search-update', upd(2, '', ['w', 'x', 'y', 'z']));
    await waitFor(() => expect(selectedId()).toBe('w'));
    await fireEvent.keyDown(window, { key: 'ArrowDown' });
    await emit('launcher-shown', { reset: true, query: null });
    await emit('search-update', upd(3, '', ['w', 'x', 'y', 'z']));
    await waitFor(() => expect(selectedId()).toBe('w'));
  });

  it('Maus: echte Bewegung wählt, Bewegung an derselben Stelle nach Scrollen nicht', async () => {
    await typed('web', 1, ['a', 'b', 'c']);
    // Angepasst (P2v13-N2): nach einem Update zeichnet das erste Mausereignis nur auf; eine echte
    // Bewegung besteht aus vielen.
    await fireEvent.mouseMove(options()[2]!, { clientX: 9, clientY: 200 });
    await fireEvent.mouseMove(options()[2]!, { clientX: 10, clientY: 200 });
    expect(selectedId()).toBe('c');
    await fireEvent.keyDown(window, { key: 'ArrowUp' });
    await fireEvent.keyDown(window, { key: 'ArrowUp' });
    expect(selectedId()).toBe('a');
    // Die Liste scrollt unter dem ruhenden Zeiger: dieselbe Stelle wählt nichts.
    await fireEvent.mouseMove(options()[1]!, { clientX: 10, clientY: 200 });
    expect(selectedId()).toBe('a');
    // Ein Pixel weiter: gewählt.
    await fireEvent.mouseMove(options()[1]!, { clientX: 11, clientY: 200 });
    expect(selectedId()).toBe('b');
  });

  it('Bestätigung bleibt an ihre Zeile gebunden, auch wenn oben etwas dazukommt', async () => {
    let first = true;
    executeImpl = () => {
      if (first) {
        first = false;
        throw { error: 'confirmation-required', message: 'p', risk: 'dangerous', prompt: 'p', token: 't-1' };
      }
      return { close: false, refresh: false };
    };
    await typed('web', 1, ['a', 'b']);
    await fireEvent.keyDown(window, { key: 'Enter', ctrlKey: true });
    await fireEvent.keyUp(window, { key: 'Enter' });
    await screen.findByRole('alertdialog');
    await emit('search-update', upd(1, 'web', ['z', 'a', 'b']));
    await waitFor(() => expect(options()).toHaveLength(3));
    await new Promise((r) => setTimeout(r, 320));
    await fireEvent.keyDown(window, { key: 'Enter' });
    await waitFor(() => expect(cmds('execute').length).toBe(2));
    expect(cmds('execute')[1]!.args).toMatchObject({ itemId: 'a', actionId: 'vm.stop', confirmation: 't-1' });
  });
});

describe('Befunde', () => {
  it('P2v12_M1: das offene Aktionspanel wechselt nicht still zu einem neuen obersten Ergebnis', async () => {
    await typed('web', 1, ['a', 'b']);
    await fireEvent.keyDown(window, { key: 'Tab' });
    const filter = await screen.findByRole('dialog');
    // Eine langsamere Quelle liefert ein besseres Ergebnis nach, während das Panel offen ist.
    await emit('search-update', upd(1, 'web', ['z', 'a', 'b']));
    await waitFor(() => expect(options()).toHaveLength(3));
    await fireEvent.keyDown(filter.querySelector('input')!, { key: 'Enter' });
    await waitFor(() => expect(cmds('execute').length).toBe(1));
    // Das Panel wurde für „a“ geöffnet; ausgeführt werden muss „a“.
    expect(cmds('execute')[0]!.args).toMatchObject({ itemId: 'a', actionId: 'open' });
  });

  it('P2v12_M1: Alt+Zahl mit Rückfrage – die markierte Zeile bleibt die gefragte', async () => {
    executeImpl = () => {
      throw { error: 'confirmation-required', message: 'p', risk: 'dangerous', prompt: 'p', token: 't-2' };
    };
    await typed('web', 1, ['a', 'b']);
    await fireEvent.keyDown(window, { key: '2', altKey: true });
    await screen.findByRole('alertdialog');
    expect(selectedId()).toBe('b');
    await emit('search-update', upd(1, 'web', ['z', 'a', 'b']));
    await waitFor(() => expect(options()).toHaveLength(3));
    expect(selectedId()).toBe('b');
  });

  it('P2v12_M2: eine Zeile, die unter einen ruhenden Zeiger wächst, wird nicht gewählt', async () => {
    // Der Zeiger ruht unterhalb des Fensters; es hat nie eine Zeile berührt. Das Fenster wächst
    // nach unten (`launcher::resize` hält die Oberkante), die neue letzte Zeile liegt unter dem
    // Zeiger, Windows/WebView melden eine Mausbewegung an dieser Stelle.
    await typed('web', 1, ['a', 'b']);
    // Angepasst: `userEvent.type` klickt ins Suchfeld und setzt den Zeiger damit ins Fenster.
    // Im beschriebenen Fall ruht er außerhalb: er hat das Fenster verlassen.
    await fireEvent.mouseOut(document.body, { relatedTarget: null });
    await emit('search-update', upd(1, 'web', ['z', 'y', 'a', 'b']));
    await waitFor(() => expect(options()).toHaveLength(4));
    await fireEvent.mouseMove(options()[3]!, { clientX: 300, clientY: 260 });
    await emit('search-update', upd(1, 'web', ['x', 'z', 'y', 'a', 'b']));
    await waitFor(() => expect(options()).toHaveLength(5));
    // Erwartet: oben bleibt gewählt. Mit diesem Stand steht die Auswahl am Ende der Liste.
    expect(selectedId()).toBe('x');
  });

  it('P2v12_N1: eine Pfeiltaste vor dem ersten Ergebnis der neuen Eingabe lässt spätere Ergebnisse nicht die Auswahl mitnehmen', async () => {
    const input = await typed('web', 1, ['a', 'b']);
    await userEvent.type(input, 'x');
    // Noch zeigt die Liste „web“; der Nutzer drückt ↓, dann kommt „webx“.
    await fireEvent.keyDown(window, { key: 'ArrowDown' });
    await emit('search-update', upd(2, 'webx', ['p', 'q']));
    await waitFor(() => expect(selectedId()).toBe('p'));
    await emit('search-update', upd(2, 'webx', ['n', 'o', 'p', 'q']));
    await waitFor(() => expect(options()).toHaveLength(4));
    // Die Auswahl der neuen Eingabe stand oben, ohne Bewegung in dieser Eingabe: sie bleibt oben.
    expect(selectedId()).toBe('n');
  });
});

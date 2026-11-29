// Reviewer-Tests (P2v14), übernommen aus review-tests/phase-2-attempt-14.test.ts (Bericht: docs/reviews/phase-2-attempt-14.md).
// Die Tests zu den Befunden (vorher mit dem Präfix `befund_`) bestehen nach der Behebung;
// die übrigen sind Gegenproben. Kopf des Reviewers:
//
// Reviewer-Tests Phase 2, Nachtrag (Versuch 14), Oberfläche: Zuletzt verwendet und Aktionspanel.
//
// Geprüfter Stand: 8f9bb6e (Zweig recent-and-panel). Gehört nach
// ui/src/review/phase-2-attempt-14.test.ts. Tests mit dem Präfix `befund_` beschreiben das
// ERWARTETE Verhalten und schlagen mit diesem Stand fehl; sie belegen Befunde in
// docs/reviews/phase-2-attempt-14.md. Die übrigen Tests sind Gegenproben und bestehen.

import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { emit } from '@tauri-apps/api/event';
import { mockIPC } from '@tauri-apps/api/mocks';
import { beforeEach, describe, expect, it } from 'vitest';
import type { Ranked, SearchUpdate, UiState } from '../lib/types';
import Launcher from '../launcher/Launcher.svelte';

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
  it('offene Rückfrage: die Maus wählt keine andere Zeile, Enter bestätigt die eigene', async () => {
    let first = true;
    executeImpl = () => {
      if (first) {
        first = false;
        throw { error: 'confirmation-required', message: 'p', risk: 'dangerous', prompt: 'p', token: 't-1' };
      }
      return { close: false, refresh: false };
    };
    await typed('web', 1, ['a', 'b', 'c']);
    await fireEvent.mouseMove(options()[0]!, { clientX: 10, clientY: 10 });
    await fireEvent.keyDown(window, { key: 'Enter', ctrlKey: true });
    await fireEvent.keyUp(window, { key: 'Enter' });
    await screen.findByRole('alertdialog');
    await fireEvent.mouseMove(options()[2]!, { clientX: 10, clientY: 90 });
    await fireEvent.mouseMove(options()[2]!, { clientX: 11, clientY: 91 });
    expect(selectedId()).toBe('a');
    expect(screen.queryByRole('alertdialog')).not.toBeNull();
    await new Promise((r) => setTimeout(r, 400));
    await fireEvent.keyDown(window, { key: 'Enter' });
    await waitFor(() => expect(cmds('execute').length).toBe(2));
    expect(cmds('execute')[1]!.args).toMatchObject({ itemId: 'a', actionId: 'vm.stop', confirmation: 't-1' });
  });

  it('nach dem Schließen des Panels wählt die Maus wieder', async () => {
    await typed('web', 1, ['a', 'b', 'c']);
    await fireEvent.keyDown(window, { key: 'Tab' });
    const panel = await screen.findByRole('dialog');
    await fireEvent.keyDown(panel.querySelector('input')!, { key: 'Escape' });
    expect(screen.queryByRole('dialog')).toBeNull();
    await fireEvent.mouseMove(options()[2]!, { clientX: 10, clientY: 90 });
    await fireEvent.mouseMove(options()[2]!, { clientX: 11, clientY: 91 });
    expect(selectedId()).toBe('c');
  });

  it('ein Update, das das Ergebnis des Panels behält, lässt das Panel offen', async () => {
    await typed('web', 1, ['a', 'b']);
    await fireEvent.keyDown(window, { key: 'ArrowDown' });
    await fireEvent.keyDown(window, { key: 'Tab' });
    await screen.findByRole('dialog');
    await emit('search-update', upd(1, 'web', ['z', 'a', 'b']));
    await waitFor(() => expect(options()).toHaveLength(3));
    expect(screen.queryByRole('dialog')).not.toBeNull();
    expect(selectedId()).toBe('b');
  });

  it('Panel nach Schließen und Wiederöffnen gilt dem neuen Ergebnis', async () => {
    await typed('web', 1, ['a', 'b', 'c']);
    await fireEvent.keyDown(window, { key: 'Tab' });
    let panel = await screen.findByRole('dialog');
    await fireEvent.keyDown(panel.querySelector('input')!, { key: 'Escape' });
    await fireEvent.keyDown(window, { key: 'ArrowDown' });
    await fireEvent.keyDown(window, { key: 'Tab' });
    panel = await screen.findByRole('dialog');
    // „a“ fällt heraus, „b“ (das Ergebnis des neuen Panels) bleibt: das Panel bleibt offen.
    await emit('search-update', upd(1, 'web', ['b', 'c']));
    await waitFor(() => expect(options()).toHaveLength(2));
    expect(screen.queryByRole('dialog')).not.toBeNull();
    await fireEvent.keyDown(panel.querySelector('input')!, { key: 'Enter' });
    await waitFor(() => expect(cmds('execute').length).toBe(1));
    expect(cmds('execute')[0]!.args).toMatchObject({ itemId: 'b' });
  });
});

describe('Befunde', () => {
  it('P2v14_N2: schließt sich das Panel, weil sein Ergebnis wegfällt, hat das Suchfeld wieder den Fokus', async () => {
    const input = await typed('web', 1, ['a', 'b', 'c']);
    await fireEvent.keyDown(window, { key: 'ArrowDown' });
    await fireEvent.keyDown(window, { key: 'ArrowDown' });
    await fireEvent.keyDown(window, { key: 'Tab' });
    const panel = await screen.findByRole('dialog');
    expect(document.activeElement).toBe(panel.querySelector('input'));
    await emit('search-update', upd(1, 'web', ['z', 'y', 'a', 'b']));
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    // Wer weitertippt, tippt ins Suchfeld (sonst geht die Eingabe ins Leere).
    expect(document.activeElement).toBe(input);
  });
});

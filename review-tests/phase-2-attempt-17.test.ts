// Reviewer-Tests Phase 2 (Launcher shell), Versuch 17 (Nachtrag, Fenster auf dem Bildschirm).
// Geprüfter Stand: 3a2c367 (Zweig launcher-fit). Gehört nach
// ui/src/review/phase-2-attempt-17.test.ts. Tests mit dem Präfix `befund_` beschreiben das
// ERWARTETE Verhalten und schlagen mit diesem Stand fehl; sie belegen Befunde in
// docs/reviews/phase-2-attempt-17.md. Die übrigen Tests sind Gegenproben und bestehen.
//
// jsdom misst nichts: Die Tests ersetzen den ResizeObserver durch einen, der auf Zuruf meldet, und
// geben `main.launcher` und `.body` feste Höhen (getBoundingClientRect). Die echte Messung in
// headless Edge liegt daneben: review-tests/phase-2-attempt-17-layout.{sh,ts}.

import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { emit } from '@tauri-apps/api/event';
import { mockIPC } from '@tauri-apps/api/mocks';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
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
  visible_results: 12,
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
    title: id,
    actions: [{ id: 'open', title: 'Open', risk: 'safe', kind: { type: 'open', target: 'https://x' } }],
  },
  provider: 'o',
  provider_name: 'Obsidian',
  score: 1,
  confirm_default: false,
});

const askRow: Ranked = {
  item: {
    id: 'ai.claude:ask',
    title: 'Ask Claude Code: why?',
    actions: [
      { id: 'ai.ask', title: 'Ask', risk: 'safe', kind: { type: 'invoke', command: 'ai.ask', args: { tool: 'claude', question: 'why?' } } },
    ],
  },
  provider: 'ai.claude',
  provider_name: 'Claude Code',
  score: 1,
  confirm_default: false,
};

const update = (items: Ranked[]): SearchUpdate => ({
  generation: 1,
  query: { raw: 'x', text: 'x', keyword: null, generation: 1 },
  items,
  providers: [],
  scope: [],
  fallback: false,
  done: true,
});

// Heights jsdom reports (CSS px), per element.
let heights: { root: number; body: number };
// What `launcher_resize` answers: the height the window can have on its monitor.
let available: number;
let resizes: number;

const observers: Array<() => void> = [];
const fire = () => {
  for (const o of observers) o();
};
const StubRO = globalThis.ResizeObserver;
const rect = HTMLElement.prototype.getBoundingClientRect;

beforeEach(() => {
  heights = { root: 0, body: 0 };
  available = 0;
  resizes = 0;
  observers.length = 0;
  globalThis.ResizeObserver = class {
    constructor(private cb: ResizeObserverCallback) {}
    observe(): void {
      observers.push(() => this.cb([], this as unknown as ResizeObserver));
    }
    unobserve(): void {}
    disconnect(): void {}
  } as unknown as typeof ResizeObserver;
  HTMLElement.prototype.getBoundingClientRect = function (this: HTMLElement) {
    const h = this.matches('main.launcher') ? heights.root : this.matches('.body') ? heights.body : 0;
    return { x: 0, y: 0, top: 0, left: 0, right: 0, bottom: h, width: 0, height: h, toJSON: () => ({}) } as DOMRect;
  };
  mockIPC(
    (cmd) => {
      if (cmd === 'ui_state_get') return ui;
      if (cmd === 'status_get') return { empty: true, worst: null, ok: 0, degraded: 0, down: 0, unknown: 0, problems: [], text: 'Scry' };
      if (cmd === 'launcher_resize') {
        resizes += 1;
        return available;
      }
      if (cmd === 'ai_ask') return 7;
      return null;
    },
    { shouldMockEvents: true },
  );
});

afterEach(() => {
  globalThis.ResizeObserver = StubRO;
  HTMLElement.prototype.getBoundingClientRect = rect;
});

const listMax = () => (document.querySelector('.body') as HTMLElement | null)?.style.getPropertyValue('--list-max');

async function results(items: Ranked[]) {
  render(Launcher);
  await screen.findByRole('combobox');
  await emit('search-update', update(items));
  await screen.findAllByRole('option');
}

describe('Review P2v17: der Launcher bleibt auf dem Bildschirm', () => {
  it('Gegenprobe: ohne bekannte Höhe gilt nur visible_results', async () => {
    available = 0;
    await results([row('a')]);
    heights = { root: 700, body: 500 };
    fire();
    await waitFor(() => expect(resizes).toBeGreaterThan(0));
    expect(listMax()).toBe('calc(var(--row-height) * 12 + 12px)');
  });

  it('Gegenprobe: die Liste bekommt den Platz ohne den Rest (Suchfeld, Hinweise, Fußzeile)', async () => {
    available = 693;
    await results([row('a')]);
    // 760 hoch, davon 610 Liste: der Rest ist 150, die Liste darf 693 - 150 = 543.
    heights = { root: 760, body: 610 };
    fire();
    await waitFor(() => expect(listMax()).toBe('min(calc(var(--row-height) * 12 + 12px), 543px)'));
    // Die nächste Messung (das Fenster ist kürzer, der Rest gleich) ändert nichts: kein Schwingen.
    heights = { root: 694, body: 544 };
    fire();
    await waitFor(() => expect(resizes).toBe(2));
    expect(listMax()).toBe('min(calc(var(--row-height) * 12 + 12px), 543px)');
  });

  it('Gegenprobe: bei sehr wenig Platz bleiben der Liste 60 px', async () => {
    available = 300;
    await results([row('a')]);
    heights = { root: 700, body: 100 };
    fire();
    await waitFor(() => expect(listMax()).toBe('min(calc(var(--row-height) * 12 + 12px), 60px)'));
  });

  it('befund_M1: auch die Antwortansicht der KI richtet sich nach der verfügbaren Höhe', async () => {
    // Gemessen (headless Edge): 12 Zeilen bei 693 px verfügbar (Full HD, 150 %) ergeben eine
    // Antwortansicht von 786 px; Rückfrage und Fußzeile liegen unter der Fensterkante.
    available = 693;
    await results([askRow]);
    heights = { root: 700, body: 600 };
    fire();
    await waitFor(() => expect(resizes).toBeGreaterThan(0));
    await fireEvent.keyDown(window, { key: 'Enter' });
    await screen.findByRole('region', { name: 'Answer of Claude Code' });
    const log = document.querySelector('.log') as HTMLElement;
    // Nur `visible_results` (12 × 52 + 40) wäre zu hoch für 693 px; die Grenze muss die verfügbare
    // Höhe kennen.
    expect(log.style.maxHeight).not.toBe('calc(var(--row-height) * 12 + 40px)');
  });

  it('befund_N1: beim Anzeigen fragt die Oberfläche die verfügbare Höhe neu (anderer Monitor)', async () => {
    available = 1400;
    await results([row('a')]);
    heights = { root: 760, body: 610 };
    fire();
    await waitFor(() => expect(resizes).toBeGreaterThan(0));
    const before = resizes;
    // Der Launcher erscheint auf einem anderen Monitor; der Inhalt ist gleich hoch, also meldet
    // der ResizeObserver nichts. Ohne neue Frage bleibt die Höhe des alten Monitors stehen.
    available = 693;
    await emit('launcher-shown', { reset: false, query: null });
    await new Promise((r) => setTimeout(r, 50));
    expect(resizes).toBeGreaterThan(before);
  });
});

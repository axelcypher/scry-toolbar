// Reviewer-Tests Phase 2 (Launcher shell), Versuch 18 (Nachtrag, Fenster auf dem Bildschirm,
// KI-Antwort). Geprüfter Stand: 5692437 (Zweig launcher-fit-2). Gehört nach
// ui/src/review/phase-2-attempt-18.test.ts. Alle Tests sind Gegenproben und bestehen; sie prüfen
// Werte, die der übernommene M1-Test aus Versuch 17 (nur „nicht mehr die alte Grenze“) und die
// Tests des Autors nicht festlegen: die Grenze der Antwortansicht aus `available − Rest`, den
// Rest nach dem Wechsel zwischen Suche und Antwort, den Rand des füllenden Teils und den leeren
// Launcher ohne `[data-fill]`.
//
// jsdom misst nichts: Die Tests ersetzen den ResizeObserver durch einen, der auf Zuruf meldet,
// geben `main.launcher`, `.body` und `.log` feste Höhen (getBoundingClientRect) und, wo nötig,
// einen Rand (getComputedStyle). Die echte Messung in headless Edge liegt daneben:
// review-tests/phase-2-attempt-18-layout.{sh,ts}.

import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { emit } from '@tauri-apps/api/event';
import { mockIPC } from '@tauri-apps/api/mocks';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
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
let heights: { root: number; body: number; log: number };
// Top and bottom border of the filling part (`[data-fill]`), CSS px.
let fillBorders: { top: string; bottom: string } | null;
// What `launcher_resize` answers: the height the window can have on its monitor.
let available: number;
let sent: number[];

const observers: Array<() => void> = [];
const fire = () => {
  for (const o of observers) o();
};
const StubRO = globalThis.ResizeObserver;
const rect = HTMLElement.prototype.getBoundingClientRect;
const computed = window.getComputedStyle;

beforeEach(() => {
  heights = { root: 0, body: 0, log: 0 };
  fillBorders = null;
  available = 0;
  sent = [];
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
    const h = this.matches('main.launcher')
      ? heights.root
      : this.matches('.body')
        ? heights.body
        : this.matches('.log')
          ? heights.log
          : 0;
    return { x: 0, y: 0, top: 0, left: 0, right: 0, bottom: h, width: 0, height: h, toJSON: () => ({}) } as DOMRect;
  };
  vi.spyOn(window, 'getComputedStyle').mockImplementation((el: Element, pseudo?: string | null) => {
    const style = computed.call(window, el, pseudo);
    if (fillBorders && el instanceof HTMLElement && el.hasAttribute('data-fill')) {
      return new Proxy(style, {
        get(target, prop) {
          if (prop === 'borderTopWidth') return fillBorders?.top;
          if (prop === 'borderBottomWidth') return fillBorders?.bottom;
          const v = Reflect.get(target, prop) as unknown;
          return typeof v === 'function' ? (v as (...a: unknown[]) => unknown).bind(target) : v;
        },
      });
    }
    return style;
  });
  mockIPC(
    (cmd, args) => {
      if (cmd === 'ui_state_get') return ui;
      if (cmd === 'status_get') return { empty: true, worst: null, ok: 0, degraded: 0, down: 0, unknown: 0, problems: [], text: 'Scry' };
      if (cmd === 'launcher_resize') {
        sent.push((args as { height: number }).height);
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
  vi.restoreAllMocks();
});

const listMax = () => (document.querySelector('.body') as HTMLElement | null)?.style.getPropertyValue('--list-max');
const logMax = () => (document.querySelector('.log') as HTMLElement | null)?.style.maxHeight;

async function results(items: Ranked[]) {
  render(Launcher);
  await screen.findByRole('combobox');
  await emit('search-update', update(items));
  await screen.findAllByRole('option');
}

async function openAnswer() {
  await fireEvent.keyDown(window, { key: 'Enter' });
  await screen.findByRole('region', { name: 'Answer of Claude Code' });
}

describe('Review P2v18: die Antwortansicht der KI bleibt auf dem Bildschirm', () => {
  it('Gegenprobe: das Log bekommt die verfügbare Höhe ohne Kopf, Rückfrage und Fußzeile', async () => {
    available = 693;
    await results([askRow]);
    heights = { root: 200, body: 100, log: 0 };
    fire();
    await waitFor(() => expect(sent.length).toBeGreaterThan(0));
    await openAnswer();
    // Antwortansicht 790 hoch, davon 664 Log: der Rest ist 126, das Log darf 693 - 126 = 567.
    heights = { root: 790, body: 0, log: 664 };
    fire();
    await waitFor(() => expect(logMax()).toBe('min(calc(var(--row-height) * 12 + 40px), 567px)'));
    // Die nächste Messung (Log gekürzt, Rest gleich) ändert nichts: kein Schwingen.
    const before = sent.length;
    heights = { root: 693, body: 0, log: 567 };
    fire();
    await waitFor(() => expect(sent.length).toBe(before + 1));
    expect(logMax()).toBe('min(calc(var(--row-height) * 12 + 40px), 567px)');
    expect(sent.at(-1)).toBe(693);
  });

  it('Gegenprobe: der Rest wird nach dem Wechsel aus der Antwortansicht neu gemessen, nicht aus der Suche übernommen', async () => {
    available = 693;
    await results([askRow]);
    // Suche: Rest 84 (Suchfeld und Fußzeile).
    heights = { root: 684, body: 600, log: 0 };
    fire();
    await waitFor(() => expect(listMax()).toBe('min(calc(var(--row-height) * 12 + 12px), 609px)'));
    await openAnswer();
    // Gleich nach dem Wechsel gilt noch der Rest der Suche (ein Bild lang).
    expect(logMax()).toBe('min(calc(var(--row-height) * 12 + 40px), 609px)');
    heights = { root: 735, body: 0, log: 609 };
    fire();
    // Rest der Antwortansicht 126: 693 - 126 = 567.
    await waitFor(() => expect(logMax()).toBe('min(calc(var(--row-height) * 12 + 40px), 567px)'));
  });

  it('Gegenprobe: zurück zur Suche gilt wieder der Rest der Suche', async () => {
    available = 693;
    await results([askRow]);
    heights = { root: 200, body: 100, log: 0 };
    fire();
    await waitFor(() => expect(sent.length).toBeGreaterThan(0));
    await openAnswer();
    heights = { root: 693, body: 0, log: 567 };
    fire();
    await waitFor(() => expect(logMax()).toBe('min(calc(var(--row-height) * 12 + 40px), 567px)'));
    // Die Antwort ist fertig; Escape führt zurück zur Suche (statt abzubrechen).
    await emit('ai-event', { type: 'started', conversation: 7, turn: 0, tool: 'claude' });
    await emit('ai-event', { type: 'done', conversation: 7, turn: 0, text: 'ok', session_id: 's' });
    await fireEvent.keyDown(window, { key: 'Escape' });
    await waitFor(() => expect(document.querySelector('.log')).toBeNull());
    await emit('search-update', update([askRow]));
    await screen.findAllByRole('option');
    heights = { root: 690, body: 606, log: 0 };
    fire();
    await waitFor(() => expect(listMax()).toBe('min(calc(var(--row-height) * 12 + 12px), 609px)'));
  });

  it('Gegenprobe: ohne bekannte Höhe bleibt das Log bei visible_results', async () => {
    available = 0;
    await results([askRow]);
    heights = { root: 200, body: 100, log: 0 };
    fire();
    await waitFor(() => expect(sent.length).toBeGreaterThan(0));
    await openAnswer();
    heights = { root: 790, body: 0, log: 664 };
    fire();
    await waitFor(() => expect(sent.at(-1)).toBe(790));
    expect(logMax()).toBe('calc(var(--row-height) * 12 + 40px)');
  });
});

describe('Review P2v18: Messung des füllenden Teils', () => {
  it('Gegenprobe: der Rand von .body zählt zum Rest (die Liste ist 1 px kürzer als ohne Abzug)', async () => {
    available = 693;
    fillBorders = { top: '1px', bottom: '0px' };
    await results([row('a')]);
    // 760 hoch, .body 611 mit 1 px Rand: Liste 610, Rest 150, Liste darf 543.
    heights = { root: 760, body: 611, log: 0 };
    fire();
    await waitFor(() => expect(listMax()).toBe('min(calc(var(--row-height) * 12 + 12px), 543px)'));
  });

  it('Gegenprobe: ein unlesbarer Rand (leer) wird als 0 gezählt, nicht als NaN', async () => {
    available = 693;
    fillBorders = { top: '', bottom: 'medium' };
    await results([row('a')]);
    heights = { root: 760, body: 610, log: 0 };
    fire();
    await waitFor(() => expect(listMax()).toBe('min(calc(var(--row-height) * 12 + 12px), 543px)'));
  });

  it('Gegenprobe: der leere Launcher (kein [data-fill]) fragt nach seiner Höhe und rechnet ohne Fehler', async () => {
    available = 693;
    render(Launcher);
    await screen.findByRole('combobox');
    expect(document.querySelector('[data-fill]')).toBeNull();
    heights = { root: 84, body: 0, log: 0 };
    fire();
    await waitFor(() => expect(sent.at(-1)).toBe(84));
    // Danach kommen Ergebnisse: der Rest ist jetzt ohne die Liste gemessen.
    await emit('search-update', update([row('a')]));
    await screen.findAllByRole('option');
    heights = { root: 720, body: 636, log: 0 };
    fire();
    await waitFor(() => expect(listMax()).toBe('min(calc(var(--row-height) * 12 + 12px), 609px)'));
  });

  it('Gegenprobe: beim Anzeigen auf einem größeren Monitor wächst die Liste wieder auf visible_results', async () => {
    available = 693;
    await results([row('a')]);
    heights = { root: 760, body: 610, log: 0 };
    fire();
    await waitFor(() => expect(listMax()).toBe('min(calc(var(--row-height) * 12 + 12px), 543px)'));
    available = 1400;
    heights = { root: 693, body: 543, log: 0 };
    await emit('launcher-shown', { reset: false, query: null });
    await waitFor(() => expect(listMax()).toBe('min(calc(var(--row-height) * 12 + 12px), 1250px)'));
  });
});

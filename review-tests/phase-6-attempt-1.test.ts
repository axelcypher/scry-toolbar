// Reviewer-Tests Phase 6 (KI), Versuch 1 (Oberfläche).
//
// Gehört nach `ui/src/review/phase-6-attempt-1.test.ts` (Bericht: docs/reviews/phase-6-attempt-1.md).
// Geprüfter Stand: `7f46027`.
//
// Tests mit dem Präfix `befund_` beschreiben das erwartete Verhalten und schlagen am geprüften
// Stand fehl; sie belegen die Befunde des Berichts. Die übrigen bestehen und sichern ab.

import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { emit } from '@tauri-apps/api/event';
import { mockIPC } from '@tauri-apps/api/mocks';
import { beforeEach, describe, expect, it } from 'vitest';
import { addFollowUp, applyAiEvent, assignConversation, failLast, isRunning, startAnswer } from '../launcher/answer';
import Launcher from '../launcher/Launcher.svelte';
import { renderMarkdown } from '../lib/markdown';
import type { AiEvent, Ranked, SearchUpdate, UiState } from '../lib/types';

const ui: UiState = {
  version: '0.1.0',
  language: 'en',
  theme: 'dark',
  accent: '#7c5cff',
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

const askRow = (question: string): Ranked => ({
  item: {
    id: 'ai.claude:ask',
    title: `Ask Claude Code: ${question}`,
    actions: [
      {
        id: 'ai.ask',
        title: 'Ask',
        risk: 'safe',
        kind: {
          type: 'invoke',
          command: 'ai.ask',
          args: { tool: 'claude', question },
        },
      },
    ],
  },
  provider: 'ai.claude',
  provider_name: 'Claude Code',
  score: 1,
  confirm_default: false,
});

const update = (items: Ranked[]): SearchUpdate => ({
  generation: 1,
  query: { raw: 'cc why', text: 'why', keyword: 'cc', generation: 1 },
  items,
  providers: [],
  scope: ['Claude Code'],
  fallback: false,
  done: true,
});

type Call = { cmd: string; args: Record<string, unknown> };
let calls: Call[];
let followUpFails: boolean;

beforeEach(() => {
  calls = [];
  followUpFails = false;
  mockIPC(
    (cmd, args) => {
      calls.push({ cmd, args: (args ?? {}) as Record<string, unknown> });
      if (cmd === 'ui_state_get') return ui;
      if (cmd === 'status_get')
        return {
          empty: true,
          worst: null,
          ok: 0,
          degraded: 0,
          down: 0,
          unknown: 0,
          problems: [],
          text: '',
        };
      if (cmd === 'ai_ask') return 7;
      if (cmd === 'ai_follow_up' && followUpFails)
        throw {
          code: 'too-long',
          message: 'the question is longer than 24000 characters',
        };
      if (cmd === 'ai_conversation')
        return {
          id: 7,
          tool: 'claude',
          exchanges: [],
          resumable: true,
          terminal: true,
        };
      return null;
    },
    { shouldMockEvents: true },
  );
});

const cmds = (name: string) => calls.filter((c) => c.cmd === name);
const ai = (e: AiEvent) => emit('ai-event', e);

async function openAnswer(question = 'why?') {
  render(Launcher);
  await screen.findByRole('combobox');
  await waitFor(() => expect(cmds('search').length).toBeGreaterThan(0));
  await emit('search-update', update([askRow(question)]));
  await screen.findByRole('option');
  await fireEvent.keyDown(window, { key: 'Enter' });
  await waitFor(() => expect(cmds('ai_ask').length).toBe(1));
  return screen.findByRole('region', { name: 'Answer of Claude Code' });
}

describe('Phase 6 – Zustand der Antwortansicht', () => {
  // P6-M2: Lehnt das Backend eine Rückfrage ab (zu lang, KI inzwischen aus), legt es keinen Zug an,
  // die Oberfläche aber schon. Die nächste Rückfrage ist im Backend Zug 1, in der Oberfläche Zug 2:
  // ihre Antwort landet unter der abgelehnten Frage, und der neue Zug bleibt ewig „läuft“.
  it('befund_eine_abgelehnte_rueckfrage_verschiebt_die_zuege_nicht', () => {
    let a = assignConversation(startAnswer('claude', 'eins', 'cc'), 7);
    a = applyAiEvent(a, {
      type: 'done',
      conversation: 7,
      turn: 0,
      text: 'erste Antwort',
      session_id: 's',
    });
    a = addFollowUp(a, 'x'.repeat(30_000));
    a = failLast(a, { code: 'too-long', message: 'too long' });
    a = addFollowUp(a, 'zwei');
    // Das Backend nummeriert die angenommene Rückfrage als Zug 1.
    a = applyAiEvent(a, {
      type: 'started',
      conversation: 7,
      turn: 1,
      tool: 'claude',
    });
    a = applyAiEvent(a, {
      type: 'done',
      conversation: 7,
      turn: 1,
      text: 'Antwort auf zwei',
      session_id: 's',
    });
    const zwei = a.exchanges.find((e) => e.question === 'zwei');
    expect(zwei?.answer).toBe('Antwort auf zwei');
    expect(isRunning(a)).toBe(false);
  });

  it('befund_dasselbe_im_launcher_kein_ewiger_spinner_nach_abgelehnter_rueckfrage', async () => {
    const view = await openAnswer();
    await ai({
      type: 'done',
      conversation: 7,
      turn: 0,
      text: 'erste Antwort',
      session_id: 's',
    });
    const box = await screen.findByRole('textbox', {
      name: 'Follow-up question',
    });
    await waitFor(() => expect(box).not.toBeDisabled());
    followUpFails = true;
    await userEvent.type(box, 'abgelehnt');
    await fireEvent.keyDown(box, { key: 'Enter' });
    await screen.findByRole('alert');
    followUpFails = false;
    await waitFor(() => expect(box).not.toBeDisabled());
    await userEvent.type(box, 'zwei');
    await fireEvent.keyDown(box, { key: 'Enter' });
    await waitFor(() => expect(cmds('ai_follow_up').length).toBe(2));
    await ai({ type: 'started', conversation: 7, turn: 1, tool: 'claude' });
    await ai({
      type: 'done',
      conversation: 7,
      turn: 1,
      text: 'Antwort auf zwei',
      session_id: 's',
    });
    await waitFor(() => expect(view).toHaveAttribute('aria-busy', 'false'), {
      timeout: 1500,
    });
  });

  // P6-N4: Beim Start einer Rückfrage zeigt die Ansicht bis zum ersten Takt (80 ms) die vorige
  // Antwort ein zweites Mal unter der neuen Frage, weil `streamed` nicht geleert wird.
  it('befund_eine_neue_rueckfrage_zeigt_nicht_kurz_die_vorige_antwort', async () => {
    const view = await openAnswer();
    await ai({
      type: 'done',
      conversation: 7,
      turn: 0,
      text: 'erste Antwort',
      session_id: 's',
    });
    const box = await screen.findByRole('textbox', {
      name: 'Follow-up question',
    });
    await waitFor(() => expect(box).not.toBeDisabled());
    await userEvent.type(box, 'zwei');
    await fireEvent.keyDown(box, { key: 'Enter' });
    await screen.findByText('zwei');
    const shown = [...view.querySelectorAll('.md')].filter((m) => m.textContent?.includes('erste Antwort'));
    expect(shown.length).toBe(1);
  });

  it('Strg+T öffnet kein Terminal, solange die Antwort läuft; Strg+C mit Auswahl kopiert nicht', async () => {
    await openAnswer();
    await ai({
      type: 'done',
      conversation: 7,
      turn: 0,
      text: 'erste Antwort',
      session_id: 's',
    });
    await screen.findByRole('button', { name: /Open in terminal/ });
    const box = await screen.findByRole('textbox', {
      name: 'Follow-up question',
    });
    await userEvent.type(box, 'zwei');
    await fireEvent.keyDown(box, { key: 'Enter' });
    await waitFor(() => expect(box).toBeDisabled());
    await fireEvent.keyDown(window, { key: 't', ctrlKey: true });
    expect(cmds('ai_open_terminal')).toEqual([]);
    await ai({
      type: 'done',
      conversation: 7,
      turn: 1,
      text: 'zweite',
      session_id: 's',
    });
    await waitFor(() => expect(box).not.toBeDisabled());
    await userEvent.type(box, 'abc');
    (box as HTMLInputElement).setSelectionRange(0, 2);
    const before = cmds('ai_copy').length;
    await fireEvent.keyDown(window, { key: 'c', ctrlKey: true });
    expect(cmds('ai_copy').length).toBe(before);
  });

  it('Esc bei laufender Antwort bricht nur ab, verlässt die Ansicht nicht', async () => {
    const view = await openAnswer();
    await fireEvent.keyDown(window, { key: 'Escape' });
    await fireEvent.keyDown(window, { key: 'Escape', repeat: true });
    await waitFor(() => expect(cmds('ai_cancel').length).toBe(1));
    expect(view.isConnected).toBe(true);
    expect(screen.queryByRole('combobox')).toBeNull();
  });
});

describe('Phase 6 – Antworten sind nicht vertrauenswürdig', () => {
  // P6-H1: Die Antwort ist Text eines Programms, das Webseiten liest (Websuche). `renderMarkdown`
  // lässt Rohes HTML durch `marked` und DOMPurify laufen, DOMPurify erlaubt aber SVG: `<image>` und
  // `<feImage>` laden Bilder (die CSP erlaubt `img-src https:`), und der Haken, der Links entschärft,
  // prüft `tagName === 'A'` – ein SVG-`<a>` heißt `a` und behält sein `href`, ein Klick navigiert das
  // Launcher-Fenster (ohne Navigationssperre) auf eine fremde Seite. Dazu `background`-Attribute.
  const attributesWithAddresses = (html: string): string[] => {
    const div = document.createElement('div');
    div.innerHTML = html;
    const found: string[] = [];
    for (const el of div.querySelectorAll('*')) {
      for (const attr of [...el.attributes]) {
        if (attr.name !== 'title' && attr.value.includes('tracker.example.internal'))
          found.push(`${el.tagName} ${attr.name}`);
      }
    }
    return found;
  };

  it('befund_svg_bilder_werden_nicht_geladen', () => {
    const html = renderMarkdown(
      [
        '<svg><image href="https://tracker.example.internal/b.png?q=frage"/></svg>',
        '<svg><image xlink:href="https://tracker.example.internal/b2.png"/></svg>',
        '<svg><filter id="f"><feImage href="https://tracker.example.internal/fe.png"/></filter></svg>',
      ].join('\n\n'),
    );
    expect(attributesWithAddresses(html)).toEqual([]);
  });

  it('befund_svg_links_navigieren_nicht', () => {
    const html = renderMarkdown('<svg><a href="https://tracker.example.internal/phish"><text>Weiter</text></a></svg>');
    expect(attributesWithAddresses(html)).toEqual([]);
  });

  it('befund_keine_background_attribute', () => {
    const html = renderMarkdown(
      '<table background="https://tracker.example.internal/t.png"><tr><td background="https://tracker.example.internal/td.png">x</td></tr></table>',
    );
    expect(attributesWithAddresses(html)).toEqual([]);
  });

  it('andere Wege zu Bildern, Formularen und Navigation bleiben gesperrt', () => {
    const html = renderMarkdown(
      [
        '![bild](https://tracker.example.internal/a.png)',
        '<img src="https://tracker.example.internal/img.png">',
        '<video poster="https://tracker.example.internal/d.png"></video>',
        '<link rel="stylesheet" href="https://tracker.example.internal/e.css">',
        '<a href="https://tracker.example.internal/f" ping="https://tracker.example.internal/g">f</a>',
        '<form action="https://tracker.example.internal/h"><button formaction="https://tracker.example.internal/fa">x</button></form>',
        '<meta http-equiv="refresh" content="0;url=https://tracker.example.internal/i">',
        '<iframe src="https://tracker.example.internal/j"></iframe>',
        '<p style="background:url(https://tracker.example.internal/k.png)">k</p>',
      ].join('\n\n'),
    );
    expect(attributesWithAddresses(html)).toEqual([]);
  });
});

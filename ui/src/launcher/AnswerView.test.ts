import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { emit } from '@tauri-apps/api/event';
import { mockIPC } from '@tauri-apps/api/mocks';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { aiErrorText, setLanguage } from '../lib/i18n';
import type { AiEvent, ConversationView, Ranked, SearchUpdate, UiState } from '../lib/types';
import Launcher from './Launcher.svelte';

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

const askRow = (question: string, tool: 'claude' | 'codex' = 'claude'): Ranked => ({
  item: {
    id: `ai.${tool}:ask`,
    title: `Ask ${tool === 'claude' ? 'Claude Code' : 'Codex'}: ${question}`,
    actions: [{ id: 'ai.ask', title: 'Ask', risk: 'safe', kind: { type: 'invoke', command: 'ai.ask', args: { tool, question } } }],
  },
  provider: `ai.${tool}`,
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
let lang: 'en' | 'de';
/** What `ai_follow_up` does (returns the turn, or throws). */
let followUp: (args: Record<string, unknown>) => unknown;
let conversation: ConversationView;

beforeEach(() => {
  calls = [];
  lang = 'en';
  followUp = () => cmds('ai_follow_up').length;
  conversation = { id: 7, tool: 'claude', exchanges: [], resumable: true, terminal: true };
  mockIPC(
    (cmd, args) => {
      calls.push({ cmd, args: (args ?? {}) as Record<string, unknown> });
      if (cmd === 'ui_state_get') return { ...ui, language: lang };
      if (cmd === 'status_get') return { empty: true, worst: null, ok: 0, degraded: 0, down: 0, unknown: 0, problems: [], text: '' };
      if (cmd === 'ai_ask') return 7;
      if (cmd === 'ai_conversation') return conversation;
      if (cmd === 'ai_follow_up') return followUp((args ?? {}) as Record<string, unknown>);
      return null;
    },
    { shouldMockEvents: true },
  );
});

afterEach(() => setLanguage('en'));

const cmds = (name: string) => calls.filter((c) => c.cmd === name);
const ai = (e: AiEvent) => emit('ai-event', e);

async function openAnswer(question = 'why is the sky blue?') {
  render(Launcher);
  const input = await screen.findByRole('combobox');
  await waitFor(() => expect(cmds('search').length).toBeGreaterThan(0));
  await emit('search-update', update([askRow(question)]));
  await screen.findByRole('option');
  await fireEvent.keyDown(window, { key: 'Enter' });
  await waitFor(() => expect(cmds('ai_ask').length).toBe(1));
  return input;
}

describe('answer view', () => {
  it('typing only searches; nothing is asked before Enter', async () => {
    render(Launcher);
    const input = await screen.findByRole('combobox');
    await userEvent.type(input, 'cc what time is it');
    await emit('search-update', update([askRow('what time is it')]));
    await screen.findByRole('option');
    expect(cmds('ai_ask')).toEqual([]);
    expect(cmds('execute')).toEqual([]);
  });

  it('Enter asks through ai_ask, not through the engine, and streams the answer', async () => {
    await openAnswer();
    expect(cmds('ai_ask')[0]!.args).toEqual({ tool: 'claude', question: 'why is the sky blue?' });
    expect(cmds('execute')).toEqual([]);
    const view = await screen.findByRole('region', { name: 'Answer of Claude Code' });
    expect(view).toHaveAttribute('aria-busy', 'true');
    expect(screen.getByText('why is the sky blue?')).toBeTruthy();
    expect(screen.getByRole('status')).toHaveTextContent('Claude Code is answering…');
    await ai({ type: 'started', conversation: 7, turn: 0, tool: 'claude' });
    await ai({ type: 'delta', conversation: 7, turn: 0, text: 'Because of **Rayleigh** ' });
    await ai({ type: 'delta', conversation: 7, turn: 0, text: 'scattering.' });
    await waitFor(() => expect(view.querySelector('.md strong')?.textContent).toBe('Rayleigh'));
    await waitFor(() => expect(view.querySelector('.md')?.textContent).toContain('scattering.'));
    await ai({ type: 'done', conversation: 7, turn: 0, text: 'Because of **Rayleigh** scattering.', session_id: 's' });
    await waitFor(() => expect(view).toHaveAttribute('aria-busy', 'false'));
    // The follow-up box takes the keyboard once the answer is complete.
    await waitFor(() => expect(screen.getByRole('textbox', { name: 'Follow-up question' })).toHaveFocus());
  });

  it('answers are sanitised Markdown', async () => {
    await openAnswer();
    await ai({
      type: 'done',
      conversation: 7,
      turn: 0,
      text: 'ok <script>window.hacked = 1</script><img src=x onerror="alert(1)"> [link](https://example.internal)',
      session_id: null,
    });
    const view = await screen.findByRole('region', { name: 'Answer of Claude Code' });
    await waitFor(() => expect(view.querySelector('.md')?.textContent).toContain('ok'));
    expect(view.querySelector('script')).toBeNull();
    expect(view.querySelector('img')).toBeNull();
    const link = view.querySelector('.md .link');
    expect(link?.getAttribute('href')).toBeNull();
    expect(link?.getAttribute('title')).toBe('https://example.internal');
  });

  it('Esc cancels a running answer, a second Esc goes back to the results', async () => {
    await openAnswer();
    await fireEvent.keyDown(window, { key: 'Escape' });
    await waitFor(() => expect(cmds('ai_cancel')).toEqual([{ cmd: 'ai_cancel', args: { conversation: 7 } }]));
    await ai({ type: 'failed', conversation: 7, turn: 0, error: { code: 'cancelled', message: 'cancelled' } });
    expect(await screen.findByRole('alert')).toHaveTextContent('Cancelled.');
    expect(screen.queryByRole('combobox')).toBeNull();
    await fireEvent.keyDown(window, { key: 'Escape' });
    await screen.findByRole('combobox');
    expect(cmds('ai_cancel').length).toBe(1);
    expect(screen.queryByRole('region', { name: 'Answer of Claude Code' })).toBeNull();
  });

  it('copies, follows up and opens the terminal for its conversation', async () => {
    await openAnswer();
    await ai({ type: 'done', conversation: 7, turn: 0, text: 'first answer', session_id: 's-1' });
    const box = await screen.findByRole('textbox', { name: 'Follow-up question' });
    await waitFor(() => expect(box).toHaveFocus());
    await fireEvent.keyDown(window, { key: 'c', ctrlKey: true });
    await waitFor(() => expect(cmds('ai_copy').at(-1)!.args).toEqual({ conversation: 7, what: 'answer' }));
    expect(await screen.findByText('Copied')).toBeTruthy();
    await fireEvent.keyDown(window, { key: 'C', ctrlKey: true, shiftKey: true });
    await waitFor(() => expect(cmds('ai_copy').at(-1)!.args).toEqual({ conversation: 7, what: 'exchange' }));

    await userEvent.type(box, 'and why red at sunset?');
    await fireEvent.keyDown(box, { key: 'Enter' });
    await waitFor(() =>
      expect(cmds('ai_follow_up')).toEqual([
        { cmd: 'ai_follow_up', args: { conversation: 7, question: 'and why red at sunset?' } },
      ]),
    );
    expect(screen.getByText('and why red at sunset?')).toBeTruthy();
    expect(box).toBeDisabled();
    await ai({ type: 'done', conversation: 7, turn: 1, text: 'second answer', session_id: 's-1' });
    await waitFor(() => expect(box).not.toBeDisabled());

    const terminal = await screen.findByRole('button', { name: /Open in terminal/ });
    await fireEvent.click(terminal);
    await waitFor(() => expect(cmds('ai_open_terminal')).toEqual([{ cmd: 'ai_open_terminal', args: { conversation: 7 } }]));
  });

  it('a running answer survives hiding the launcher; a finished one goes with a reset', async () => {
    await openAnswer();
    await ai({ type: 'delta', conversation: 7, turn: 0, text: 'still working' });
    await emit('launcher-hidden', null);
    await emit('launcher-shown', { reset: true, query: null });
    const view = await screen.findByRole('region', { name: 'Answer of Claude Code' });
    await waitFor(() => expect(view.querySelector('.md')?.textContent).toContain('still working'));
    expect(cmds('ai_cancel')).toEqual([]);
    await ai({ type: 'done', conversation: 7, turn: 0, text: 'still working, done', session_id: null });
    // Shown again soon after: the answer is still there.
    await emit('launcher-shown', { reset: false, query: null });
    expect(screen.getByRole('region', { name: 'Answer of Claude Code' })).toBeTruthy();
    // After a while (reset): back to the search.
    await emit('launcher-shown', { reset: true, query: null });
    await screen.findByRole('combobox');
  });

  it('a new question starts from the keyword of the program', async () => {
    const input = await openAnswer();
    await ai({ type: 'done', conversation: 7, turn: 0, text: 'a', session_id: null });
    await fireEvent.keyDown(window, { key: 'n', ctrlKey: true });
    const box = (await screen.findByRole('combobox')) as HTMLInputElement;
    expect(box.value).toBe('cc ');
    expect(cmds('search').at(-1)!.args.query).toBe('cc ');
    void input;
  });

  it('speaks German, including the hint for a missing login', async () => {
    lang = 'de';
    await openAnswer();
    await waitFor(() => expect(screen.getByRole('status')).toHaveTextContent('Claude Code antwortet …'));
    await ai({ type: 'failed', conversation: 7, turn: 0, error: { code: 'not-logged-in', message: 'not signed in', detail: 'Not logged in · Please run /login' } });
    expect(await screen.findByRole('alert')).toHaveTextContent(
      'Claude Code ist nicht angemeldet. Einmal in einem Terminal „claude“ ausführen und anmelden.',
    );
    expect(screen.getByRole('textbox', { name: 'Rückfrage' })).toBeTruthy();
    expect(screen.getByRole('button', { name: /Antwort kopieren/ })).toBeDisabled();
  });

  it('a refused follow-up is taken back, says why and keeps its text; the next one gets its own answer', async () => {
    await openAnswer();
    await ai({ type: 'done', conversation: 7, turn: 0, text: 'first answer', session_id: 's-1' });
    const box = (await screen.findByRole('textbox', { name: 'Follow-up question' })) as HTMLInputElement;
    await waitFor(() => expect(box).not.toBeDisabled());
    followUp = () => {
      throw { code: 'too-long', message: 'the question is longer than 24000 characters' };
    };
    await userEvent.type(box, 'far too long');
    await fireEvent.keyDown(box, { key: 'Enter' });
    expect(await screen.findByRole('alert')).toHaveTextContent(/too long/i);
    const view = screen.getByRole('region', { name: 'Answer of Claude Code' });
    // The refused question is no exchange of the conversation; the box holds it again.
    expect(view.querySelectorAll('.question')).toHaveLength(1);
    expect(box.value).toBe('far too long');
    expect(box).not.toBeDisabled();
    expect(view).toHaveAttribute('aria-busy', 'false');

    followUp = () => 1;
    await userEvent.clear(box);
    await userEvent.type(box, 'shorter');
    await fireEvent.keyDown(box, { key: 'Enter' });
    await waitFor(() => expect(cmds('ai_follow_up')).toHaveLength(2));
    // The error is gone with the new follow-up.
    await waitFor(() => expect(screen.queryByRole('alert')).toBeNull());
    await ai({ type: 'delta', conversation: 7, turn: 1, text: 'second ' });
    await ai({ type: 'done', conversation: 7, turn: 1, text: 'second answer', session_id: 's-1' });
    await waitFor(() => expect(view).toHaveAttribute('aria-busy', 'false'));
    const questions = [...view.querySelectorAll('.question')].map((q) => q.textContent);
    expect(questions).toEqual(['why is the sky blue?', 'shorter']);
    const answers = [...view.querySelectorAll('.md')].map((m) => m.textContent?.trim());
    expect(answers).toEqual(['first answer', 'second answer']);
  });

  it('a follow-up whose turn disagrees with the backend takes the backend view', async () => {
    await openAnswer();
    await ai({ type: 'done', conversation: 7, turn: 0, text: 'first answer', session_id: 's-1' });
    const box = await screen.findByRole('textbox', { name: 'Follow-up question' });
    await waitFor(() => expect(box).not.toBeDisabled());
    // The backend counts three questions already (the view missed one).
    followUp = () => 2;
    conversation = {
      ...conversation,
      exchanges: [
        { question: 'why is the sky blue?', answer: 'first answer', state: 'done' },
        { question: 'missed', answer: 'missed answer', state: 'done' },
        { question: 'next', answer: '', state: 'running' },
      ],
    };
    await userEvent.type(box, 'next');
    await fireEvent.keyDown(box, { key: 'Enter' });
    const view = screen.getByRole('region', { name: 'Answer of Claude Code' });
    await waitFor(() => expect(view.querySelectorAll('.question')).toHaveLength(3));
    await ai({ type: 'done', conversation: 7, turn: 2, text: 'its own answer', session_id: 's-1' });
    await waitFor(() => expect(view).toHaveAttribute('aria-busy', 'false'));
    expect(view.querySelectorAll('.md')[2]?.textContent).toContain('its own answer');
  });

  it('after a forbidden tool the terminal is no longer offered', async () => {
    await openAnswer();
    await ai({ type: 'done', conversation: 7, turn: 0, text: 'first', session_id: 's' });
    expect(await screen.findByRole('button', { name: /Open in terminal/ })).toBeTruthy();
    conversation = { ...conversation, terminal: false };
    await ai({ type: 'failed', conversation: 7, turn: 0, error: { code: 'tool-used', message: 'x' } });
    await waitFor(() => expect(screen.queryByRole('button', { name: /Open in terminal/ })).toBeNull());
  });

  it('a refused question shows why', async () => {
    mockIPC(
      (cmd, args) => {
        calls.push({ cmd, args: (args ?? {}) as Record<string, unknown> });
        if (cmd === 'ui_state_get') return ui;
        if (cmd === 'ai_ask') throw { code: 'not-found', message: 'claude.exe was not found on PATH' };
        return null;
      },
      { shouldMockEvents: true },
    );
    await openAnswer();
    expect(await screen.findByRole('alert')).toHaveTextContent('Claude Code was not found.');
  });
});

describe('AI texts', () => {
  const repo = resolve(import.meta.dirname, '../../..');

  it('every error code of scry-ai and of the platform has a German text', () => {
    setLanguage('de');
    const source = readFileSync(resolve(repo, 'crates/ai/src/error.rs'), 'utf8');
    const body = source.slice(source.indexOf('pub fn as_str'), source.indexOf('/// A failed question'));
    const codes = [...body.matchAll(/=> "([a-z-]+)"/g)].map((m) => m[1]!);
    expect(codes.length).toBe(17);
    const platform = ['not-found', 'clipboard-busy', 'timeout', 'unavailable', 'failed'].map((k) => `platform.${k}`);
    for (const code of [...codes, ...platform]) {
      const text = aiErrorText({ code, message: 'ENGLISH' }, 'codex');
      // Without the program's own words, "failed" and "spawn" name the English message instead.
      if (code !== 'failed' && code !== 'spawn') expect(text, code).not.toContain('ENGLISH');
      expect(text, code).not.toMatch(/:$/);
      expect(text, code).not.toMatch(/\{\w+\}/);
    }
    expect(aiErrorText({ code: 'brand-new', message: 'english', detail: 'd' }, 'claude')).toBe('english: d');
    expect(aiErrorText({ code: 'not-logged-in', message: 'x' }, 'codex')).toContain('„codex login“');
  });
});

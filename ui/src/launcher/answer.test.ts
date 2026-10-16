import { describe, expect, it } from 'vitest';
import type { Action, AiEvent } from '../lib/types';
import {
  addFollowUp,
  applyAiEvent,
  askOf,
  assignConversation,
  confirmFollowUp,
  failLast,
  fromConversation,
  hasAnswer,
  isRunning,
  startAnswer,
} from './answer';

const ask = (args: unknown): Action => ({
  id: 'ai.ask',
  title: 'Ask',
  risk: 'safe',
  kind: { type: 'invoke', command: 'ai.ask', args },
});

describe('answer state', () => {
  it('recognises ask actions only with a tool and a question', () => {
    expect(askOf(ask({ tool: 'claude', question: 'why?' }))).toEqual({ tool: 'claude', question: 'why?' });
    expect(askOf(ask({ tool: 'codex', question: 'x' }))?.tool).toBe('codex');
    expect(askOf(ask({ tool: 'other', question: 'x' }))).toBeNull();
    expect(askOf(ask({ tool: 'claude', question: '  ' }))).toBeNull();
    expect(askOf(ask(null))).toBeNull();
    expect(askOf({ id: 'open', title: 'Open', risk: 'safe', kind: { type: 'open', target: 'https://x' } })).toBeNull();
    expect(askOf({ ...ask({}), kind: { type: 'invoke', command: 'vm.stop', args: { tool: 'claude', question: 'x' } } })).toBeNull();
    expect(askOf(undefined)).toBeNull();
  });

  it('keeps events that arrive before the conversation is known', () => {
    let a = startAnswer('claude', ' q ', 'cc');
    expect(a.exchanges[0]!.question).toBe('q');
    expect(isRunning(a)).toBe(true);
    a = applyAiEvent(a, { type: 'started', conversation: 4, turn: 0, tool: 'claude' });
    a = applyAiEvent(a, { type: 'delta', conversation: 4, turn: 0, text: 'Hel' });
    expect(a.exchanges[0]!.answer).toBe('');
    a = assignConversation(a, 4);
    expect(a.exchanges[0]!.answer).toBe('Hel');
    expect(a.pending).toEqual([]);
    a = applyAiEvent(a, { type: 'delta', conversation: 4, turn: 0, text: 'lo' });
    // Another conversation's events change nothing.
    a = applyAiEvent(a, { type: 'delta', conversation: 3, turn: 0, text: 'other' });
    expect(a.exchanges[0]!.answer).toBe('Hello');
    a = applyAiEvent(a, { type: 'done', conversation: 4, turn: 0, text: 'Hello!', session_id: 's-1' });
    expect(a.exchanges[0]).toMatchObject({ answer: 'Hello!', status: 'done' });
    expect(a.sessionId).toBe('s-1');
    expect(isRunning(a)).toBe(false);
    expect(hasAnswer(a)).toBe(true);
  });

  it('forgets the session after a forbidden tool, but not after other failures', () => {
    let a = assignConversation(startAnswer('codex', 'one', null), 1);
    a = applyAiEvent(a, { type: 'done', conversation: 1, turn: 0, text: 'first', session_id: 't' });
    a = addFollowUp(a, 'two');
    a = applyAiEvent(a, { type: 'failed', conversation: 1, turn: 1, error: { code: 'timeout', message: 'x' } });
    expect(a.sessionId).toBe('t');
    a = addFollowUp(a, 'three');
    a = applyAiEvent(a, { type: 'failed', conversation: 1, turn: 2, error: { code: 'tool-used', message: 'x' } });
    expect(a.sessionId).toBeNull();
    expect(a.exchanges[2]!.status).toBe('failed');
  });

  it('follow-ups are further turns; late deltas after the end are ignored', () => {
    let a = assignConversation(startAnswer('codex', 'one', null), 1);
    a = applyAiEvent(a, { type: 'done', conversation: 1, turn: 0, text: 'first', session_id: 't' });
    a = addFollowUp(a, 'two');
    expect(a.exchanges).toHaveLength(2);
    expect(isRunning(a)).toBe(true);
    const events: AiEvent[] = [
      { type: 'warning', conversation: 1, turn: 1, code: 'truncated', text: 'cut' },
      { type: 'failed', conversation: 1, turn: 1, error: { code: 'cancelled', message: 'cancelled' } },
      { type: 'delta', conversation: 1, turn: 1, text: 'late' },
      { type: 'delta', conversation: 1, turn: 7, text: 'unknown turn' },
    ];
    for (const e of events) a = applyAiEvent(a, e);
    expect(a.exchanges[1]).toMatchObject({ status: 'failed', answer: '', error: { code: 'cancelled' } });
    expect(a.exchanges[0]!.answer).toBe('first');
    expect(a.warnings).toEqual([{ code: 'truncated', text: 'cut' }]);
  });

  it('a refused question fails its exchange', () => {
    const a = failLast(startAnswer('claude', 'q', null), { code: 'disabled', message: 'off' });
    expect(a.exchanges[0]).toMatchObject({ status: 'failed', error: { code: 'disabled' } });
    expect(hasAnswer(a)).toBe(false);
  });

  it('a refused follow-up is taken back; the next one gets the next turn', () => {
    let a = assignConversation(startAnswer('claude', 'one', 'cc'), 3);
    a = applyAiEvent(a, { type: 'done', conversation: 3, turn: 0, text: 'first', session_id: 's' });
    a = addFollowUp(a, ' refused ');
    expect(isRunning(a)).toBe(true);
    a = failLast(a, { code: 'disabled', message: 'off' });
    expect(a.exchanges).toHaveLength(1);
    expect(a.exchanges[0]).toMatchObject({ status: 'done', answer: 'first' });
    expect(a.refused).toEqual({ question: 'refused', error: { code: 'disabled', message: 'off' } });
    expect(isRunning(a)).toBe(false);
    a = addFollowUp(a, 'two');
    expect(a.refused).toBeNull();
    // Events may come before `ai_follow_up` returned.
    a = applyAiEvent(a, { type: 'delta', conversation: 3, turn: 1, text: 'tw' });
    a = confirmFollowUp(a, 1)!;
    expect(a.exchanges[1]).toMatchObject({ question: 'two', answer: 'tw', unconfirmed: false });
    // A confirmed follow-up that fails later stays, failed.
    a = failLast(a, { code: 'timeout', message: 'slow' });
    expect(a.exchanges[1]).toMatchObject({ status: 'failed', error: { code: 'timeout' } });
  });

  it('a turn that disagrees asks for the backend view', () => {
    const a = addFollowUp(assignConversation(startAnswer('codex', 'one', null), 3), 'two');
    expect(confirmFollowUp(a, 2)).toBeNull();
    expect(confirmFollowUp(a, null)?.exchanges[1]?.unconfirmed).toBe(false);
    const b = fromConversation(a, {
      id: 3,
      tool: 'codex',
      resumable: true,
      terminal: false,
      exchanges: [
        { question: 'one', answer: 'a', state: 'done' },
        { question: 'x', answer: '', state: 'failed', error: { code: 'cancelled', message: 'cancelled' } },
        { question: 'two', answer: 'b', state: 'running' },
      ],
    });
    expect(b.exchanges.map((e) => [e.question, e.status])).toEqual([
      ['one', 'done'],
      ['x', 'failed'],
      ['two', 'running'],
    ]);
    expect(b.exchanges[1]!.error?.code).toBe('cancelled');
    expect(isRunning(b)).toBe(true);
  });
});

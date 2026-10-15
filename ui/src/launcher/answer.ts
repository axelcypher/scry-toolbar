// State of the answer view: one conversation with Claude Code or Codex, built from `ai-event`s.
// Pure functions, so the view and the launcher stay simple and the order of events is tested.

import type { Action, AiEvent, AiFailure, AiTool } from '../lib/types';

export interface Exchange {
  question: string;
  /** The answer so far (streamed), or the complete one. */
  answer: string;
  status: 'running' | 'done' | 'failed';
  error?: AiFailure;
}

export interface Answer {
  tool: AiTool;
  /** `null` until `ai_ask` returned the conversation. */
  conversation: number | null;
  /** The keyword the question was asked with (for "new question"). */
  keyword: string | null;
  exchanges: Exchange[];
  warnings: { code?: string; text: string }[];
  sessionId: string | null;
  /** Events that arrived before the conversation was known. */
  pending: AiEvent[];
}

/** Most events kept while the conversation is not known yet. */
const PENDING_MAX = 2000;

/** The question an "ask" result describes, if `action` is one (`ai.ask` with tool and question). */
export function askOf(action: Action | undefined): { tool: AiTool; question: string } | null {
  if (!action || action.kind.type !== 'invoke' || action.kind.command !== 'ai.ask') return null;
  const args = action.kind.args as { tool?: unknown; question?: unknown } | null;
  const tool = args?.tool;
  const question = args?.question;
  if ((tool !== 'claude' && tool !== 'codex') || typeof question !== 'string' || !question.trim()) return null;
  return { tool, question };
}

export function startAnswer(tool: AiTool, question: string, keyword: string | null): Answer {
  return {
    tool,
    conversation: null,
    keyword,
    exchanges: [{ question: question.trim(), answer: '', status: 'running' }],
    warnings: [],
    sessionId: null,
    pending: [],
  };
}

/** `ai_ask` returned: the conversation is known; events that came first are applied now. */
export function assignConversation(a: Answer, conversation: number): Answer {
  let next: Answer = { ...a, conversation, pending: [] };
  for (const e of a.pending) next = applyAiEvent(next, e);
  return next;
}

/** `ai_ask` or `ai_follow_up` itself failed: the last question failed. */
export function failLast(a: Answer, error: AiFailure): Answer {
  const exchanges = a.exchanges.slice();
  const last = exchanges.at(-1);
  if (last) exchanges[exchanges.length - 1] = { ...last, status: 'failed', error };
  return { ...a, exchanges };
}

export function addFollowUp(a: Answer, question: string): Answer {
  return {
    ...a,
    warnings: [],
    exchanges: [...a.exchanges, { question: question.trim(), answer: '', status: 'running' }],
  };
}

export function isRunning(a: Answer | null): boolean {
  return a?.exchanges.at(-1)?.status === 'running';
}

/** The last answer that has text (for "copy"). */
export function hasAnswer(a: Answer): boolean {
  return a.exchanges.some((e) => e.answer.trim() !== '');
}

export function applyAiEvent(a: Answer, e: AiEvent): Answer {
  if (a.conversation === null) {
    return a.pending.length < PENDING_MAX ? { ...a, pending: [...a.pending, e] } : a;
  }
  if (e.conversation !== a.conversation) return a;
  const current = a.exchanges[e.turn];
  if (!current) return a;
  const set = (patch: Partial<Exchange>): Exchange[] => {
    const exchanges = a.exchanges.slice();
    exchanges[e.turn] = { ...current, ...patch };
    return exchanges;
  };
  switch (e.type) {
    case 'started':
      return { ...a, exchanges: set({ status: 'running' }) };
    case 'delta':
      if (current.status !== 'running') return a;
      return { ...a, exchanges: set({ answer: current.answer + e.text }) };
    case 'warning':
      return { ...a, warnings: [...a.warnings, { code: e.code, text: e.text }].slice(-5) };
    case 'done':
      return {
        ...a,
        sessionId: e.session_id ?? a.sessionId,
        exchanges: set({ answer: e.text, status: 'done', error: undefined }),
      };
    case 'failed':
      return { ...a, exchanges: set({ status: 'failed', error: e.error }) };
  }
}

// State of the answer view: one conversation with Claude Code or Codex, built from `ai-event`s.
// Pure functions, so the view and the launcher stay simple and the order of events is tested.
//
// The events name their turn, the index of the question in the backend's conversation. The view
// keeps the same list: a follow-up is shown at once, but until `ai_follow_up` returned it is
// "unconfirmed"; refused, it is taken back (the backend added no turn), so the next follow-up gets
// the next index on both sides. The turn `ai_follow_up` returns is checked against it; should
// they ever disagree, the launcher rebuilds the view from `ai_conversation`.

import type { Action, AiEvent, AiFailure, AiTool, ConversationView } from '../lib/types';

export interface Exchange {
  question: string;
  /** The answer so far (streamed), or the complete one. */
  answer: string;
  status: 'running' | 'done' | 'failed';
  error?: AiFailure;
  /** A follow-up the backend has not taken yet (`ai_follow_up` has not returned). */
  unconfirmed?: boolean;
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
  /** The last follow-up the backend refused, and why (shown at the follow-up box). */
  refused: { question: string; error: AiFailure } | null;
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
    refused: null,
  };
}

/** `ai_ask` returned: the conversation is known; events that came first are applied now. */
export function assignConversation(a: Answer, conversation: number): Answer {
  let next: Answer = { ...a, conversation, pending: [] };
  for (const e of a.pending) next = applyAiEvent(next, e);
  return next;
}

/** `ai_ask` or `ai_follow_up` itself failed. A first question stays, failed (there is nothing
 *  else to show). A follow-up the backend never took is taken back: it has no turn there, and
 *  the next follow-up must get the index the backend gives it. Its error is kept in `refused`. */
export function failLast(a: Answer, error: AiFailure): Answer {
  const exchanges = a.exchanges.slice();
  const last = exchanges.at(-1);
  if (!last) return a;
  if (last.unconfirmed) {
    exchanges.pop();
    return { ...a, exchanges, refused: { question: last.question, error } };
  }
  exchanges[exchanges.length - 1] = { ...last, status: 'failed', error };
  return { ...a, exchanges };
}

/** A follow-up, shown at once; it is the backend's once `ai_follow_up` returned
 *  ([`confirmFollowUp`]). */
export function addFollowUp(a: Answer, question: string): Answer {
  return {
    ...a,
    warnings: [],
    refused: null,
    exchanges: [...a.exchanges, { question: question.trim(), answer: '', status: 'running', unconfirmed: true }],
  };
}

/** `ai_follow_up` returned `turn`. `null` if that is not the index of the follow-up in the view:
 *  the view no longer matches the backend and is rebuilt from `ai_conversation`. Without a turn
 *  (`null`: a backend that does not say), the follow-up is taken as it is. */
export function confirmFollowUp(a: Answer, turn: number | null | undefined): Answer | null {
  const index = a.exchanges.length - 1;
  const last = a.exchanges[index];
  if (!last?.unconfirmed || (typeof turn === 'number' && index !== turn)) return null;
  const exchanges = a.exchanges.slice();
  exchanges[index] = { ...last, unconfirmed: false };
  return { ...a, exchanges };
}

/** The questions and answers as the backend keeps them (after the turns disagreed). */
export function fromConversation(a: Answer, view: ConversationView): Answer {
  return {
    ...a,
    conversation: view.id,
    pending: [],
    exchanges: view.exchanges.map((e) => ({
      question: e.question,
      answer: e.answer,
      status: e.state,
      error: e.state === 'failed' ? e.error : undefined,
    })),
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
      return {
        ...a,
        // After a forbidden tool the backend forgets the session (it may hold what the tool
        // read): no terminal for it, and a follow-up starts a new one.
        sessionId: e.error.code === 'tool-used' ? null : a.sessionId,
        exchanges: set({ status: 'failed', error: e.error }),
      };
  }
}

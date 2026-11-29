// Pure launcher logic: update ordering, selection, keyboard commands, highlighting.

import type { Action, Gestures, Item, Ranked, SearchUpdate } from '../lib/types';

/** Keeps the newest generation; an older update arriving late is ignored. */
export function applyUpdate(current: SearchUpdate | null, incoming: SearchUpdate): SearchUpdate | null {
  if (current && incoming.generation < current.generation) return current;
  return incoming;
}

/**
 * Index to select after the list changed: the previously selected item if it is still there,
 * otherwise the same position (clamped), otherwise 0.
 */
export function keepSelection(previous: Ranked[], index: number, next: Ranked[]): number {
  if (next.length === 0) return 0;
  const id = previous[index]?.item.id;
  if (id !== undefined) {
    const found = next.findIndex((r) => r.item.id === id);
    if (found >= 0) return found;
  }
  return Math.min(Math.max(index, 0), next.length - 1);
}

/**
 * Index to select after the list changed. A new input starts at the top, and the top stays
 * selected while the same input fills in (sources answer one after another, and a result that
 * ranks higher pushes the others down). Only when the user moved the selection (`moved`) does it
 * follow the chosen result (`keepSelection`); otherwise it would wander down the list with it.
 */
export function nextSelection(previous: SearchUpdate | null, index: number, next: SearchUpdate, moved: boolean): number {
  if (!moved || !previous || previous.query.raw !== next.query.raw) return 0;
  return keepSelection(previous.items, index, next.items);
}

/** Pause before a confirmation question accepts Enter (protects against a double press). */
export const CONFIRM_DELAY_MS = 300;

/**
 * Whether Enter may answer a confirmation question now: no action is running, Enter was released
 * if it was down when the question appeared, and the question has been visible for a moment.
 */
export function canConfirm(c: { armedAt: number; needsRelease: boolean }, now: number, executing: boolean): boolean {
  return !executing && !c.needsRelease && now - c.armedAt >= CONFIRM_DELAY_MS;
}

/** A way of opening a result besides plain Enter. */
export type Gesture = keyof Gestures;

/** The action a way runs when the result names none: its position in the list (none for a middle click). */
const DEFAULT_POSITION: Record<Gesture, number | undefined> = {
  click: 0,
  ctrl_enter: 1,
  shift_enter: 2,
  middle_click: undefined,
};

/**
 * The action a way of opening runs. A result may name one for it (the Twitch entry sets what each
 * way opens); otherwise a click runs the first action like Enter, Ctrl/Shift+Enter the
 * second/third, and a middle click nothing. A named action the result does not have keeps the
 * default, as the engine does when it drops actions (`Item::retain_actions`).
 */
export function gestureAction(item: Pick<Item, 'actions' | 'gestures'>, gesture: Gesture): Action | undefined {
  const id = item.gestures?.[gesture];
  const named = id === undefined || id === null ? undefined : item.actions.find((a) => a.id === id);
  if (named) return named;
  const at = DEFAULT_POSITION[gesture];
  return at === undefined ? undefined : item.actions[at];
}

/** The action of the `run` command: 0 Enter, 1 Ctrl+Enter, 2 Shift+Enter. */
export function runTarget(item: Pick<Item, 'actions' | 'gestures'>, action: number): Action | undefined {
  if (action === 1) return gestureAction(item, 'ctrl_enter');
  if (action === 2) return gestureAction(item, 'shift_enter');
  return item.actions[action];
}

/**
 * The key shown next to each action of the action panel: its own shortcut, else Enter on the
 * first and Ctrl/Shift+Enter on the actions they run (by position, since ids may repeat in
 * hand-made data). An action two keys run shows both.
 */
export function actionKeys(actions: Action[], gestures?: Gestures): string[] {
  const keys: string[][] = actions.map((a) => (a.shortcut ? [a.shortcut] : []));
  const position = (action: Action | undefined): number => (action === undefined ? -1 : actions.indexOf(action));
  const item = { actions, gestures };
  const runs: [number, string][] = [
    [actions.length > 0 ? 0 : -1, '↵'],
    [position(runTarget(item, 1)), 'Ctrl+↵'],
    [position(runTarget(item, 2)), 'Shift+↵'],
  ];
  for (const [at, key] of runs) {
    if (at >= 0 && !actions[at]!.shortcut) keys[at]!.push(key);
  }
  return keys.map((k) => k.join(' '));
}

/** The keys of a keyboard event that matter here. */
export interface KeyInput {
  key: string;
  ctrlKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
  metaKey: boolean;
}

export type Command =
  | { type: 'move'; by: number }
  | { type: 'page'; by: number }
  | { type: 'run'; action: number }
  | { type: 'run-nth'; index: number }
  | { type: 'toggle-actions' }
  | { type: 'escape' }
  | { type: 'settings' }
  | { type: 'refresh' }
  | { type: 'forget' }
  | { type: 'shortcut'; actionId: string }
  | { type: 'details' }
  | { type: 'none' };

/** Context that changes what keys mean. */
export interface KeyContext {
  /** Actions of the selected result (for their own shortcuts). */
  actions: Action[];
  /** The search box has a text selection (Ctrl+C copies text, not the result). */
  hasTextSelection: boolean;
}

/** Normalises a shortcut like "ctrl + shift + c" to "Ctrl+Shift+C". */
export function normaliseShortcut(s: string): string {
  const parts = s.split('+').map((p) => p.trim()).filter(Boolean);
  const mods = new Set(parts.slice(0, -1).map((p) => p.toLowerCase()));
  const key = parts.at(-1) ?? '';
  const order = ['ctrl', 'alt', 'shift', 'win'];
  const named = order.filter((m) => mods.has(m)).map((m) => m[0]!.toUpperCase() + m.slice(1));
  return [...named, key.length === 1 ? key.toUpperCase() : key].join('+');
}

/** The shortcut string of a key event, in the same form. */
export function eventShortcut(e: KeyInput): string {
  const mods: string[] = [];
  if (e.ctrlKey) mods.push('Ctrl');
  if (e.altKey) mods.push('Alt');
  if (e.shiftKey) mods.push('Shift');
  if (e.metaKey) mods.push('Win');
  const key = e.key.length === 1 ? e.key.toUpperCase() : e.key;
  return [...mods, key].join('+');
}

/**
 * Whether the automatic repetition of a held key repeats the command. Only moving the selection
 * does; running, toggling, forgetting or closing happens once per press, so a key held a little
 * too long cannot run an action twice or toggle a light back off.
 */
export function repeatsWhileHeld(cmd: Command): boolean {
  return cmd.type === 'move' || cmd.type === 'page';
}

/** Maps a key event to a launcher command. */
export function keyToCommand(e: KeyInput, ctx: KeyContext): Command {
  const plain = !e.ctrlKey && !e.altKey && !e.metaKey;
  // A result's own shortcuts win over the defaults (but Ctrl+C keeps copying selected text).
  const combo = eventShortcut(e);
  const own = ctx.actions.find((a) => a.shortcut && normaliseShortcut(a.shortcut) === combo);
  if (own && !(combo === 'Ctrl+C' && ctx.hasTextSelection)) {
    return { type: 'shortcut', actionId: own.id };
  }
  switch (e.key) {
    case 'ArrowDown':
      return { type: 'move', by: 1 };
    case 'ArrowUp':
      return { type: 'move', by: -1 };
    case 'PageDown':
      return { type: 'page', by: 1 };
    case 'PageUp':
      return { type: 'page', by: -1 };
    case 'Enter':
      if (e.ctrlKey) return { type: 'run', action: 1 };
      if (e.shiftKey) return { type: 'run', action: 2 };
      return { type: 'run', action: 0 };
    case 'Tab':
      return plain ? { type: 'toggle-actions' } : { type: 'none' };
    case 'Escape':
      return { type: 'escape' };
    case 'Delete':
      return e.shiftKey ? { type: 'forget' } : { type: 'none' };
    default:
      break;
  }
  if (e.ctrlKey && !e.altKey) {
    if (e.key === 'n' || e.key === 'j') return { type: 'move', by: 1 };
    if (e.key === 'p' || e.key === 'k') return { type: 'move', by: -1 };
    if (e.key === ',') return { type: 'settings' };
    if (e.key === 'r') return { type: 'refresh' };
    if (e.key === 'i') return { type: 'details' };
  }
  if (e.altKey && !e.ctrlKey && /^[1-9]$/.test(e.key)) {
    return { type: 'run-nth', index: Number(e.key) - 1 };
  }
  return { type: 'none' };
}

export interface Segment {
  text: string;
  hit: boolean;
}

/**
 * Splits `text` into segments, marking the characters that match the query words in order
 * (case and accents ignored), similar to the engine's fuzzy matching.
 */
export function highlight(text: string, query: string): Segment[] {
  const fold = (s: string): string => s.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase();
  const words = query.split(/\s+/).filter(Boolean).map(fold);
  if (words.length === 0 || text.length === 0) return [{ text, hit: false }];
  const chars = [...text];
  const folded = chars.map((c) => fold(c));
  const hits = new Array<boolean>(chars.length).fill(false);
  for (const word of words) {
    // Prefer a contiguous match; otherwise match characters in order.
    const joined = folded.join('');
    const at = joined.indexOf(word);
    if (at >= 0 && folded.every((c) => c.length === 1)) {
      for (let i = at; i < at + word.length; i++) hits[i] = true;
      continue;
    }
    // Characters in order; marked only if the whole word was found.
    const found: number[] = [];
    let pos = 0;
    for (const ch of word) {
      while (pos < folded.length && folded[pos] !== ch) pos++;
      if (pos >= folded.length) break;
      found.push(pos);
      pos++;
    }
    if (found.length === [...word].length) {
      for (const i of found) hits[i] = true;
    }
  }
  const out: Segment[] = [];
  chars.forEach((c, i) => {
    const hit = hits[i] ?? false;
    const last = out.at(-1);
    if (last && last.hit === hit) last.text += c;
    else out.push({ text: c, hit });
  });
  return out;
}

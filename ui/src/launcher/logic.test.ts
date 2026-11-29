import { describe, expect, it } from 'vitest';
import type { Action, Ranked, SearchUpdate } from '../lib/types';
import {
  actionKeys,
  applyUpdate,
  eventShortcut,
  gestureAction,
  highlight,
  keepSelection,
  keyToCommand,
  nextSelection,
  normaliseShortcut,
  repeatsWhileHeld,
  runTarget,
  type KeyInput,
} from './logic';

const ranked = (id: string): Ranked => ({
  item: { id, title: id, actions: [] },
  provider: 'p',
  provider_name: 'P',
  score: 1,
  confirm_default: false,
});

const update = (generation: number): SearchUpdate => ({
  generation,
  query: { raw: '', text: '', keyword: null, generation },
  items: [],
  providers: [],
  scope: [],
  fallback: false,
  done: false,
});

const key = (k: string, mods: Partial<KeyInput> = {}): KeyInput => ({
  key: k,
  ctrlKey: false,
  altKey: false,
  shiftKey: false,
  metaKey: false,
  ...mods,
});

const ctx = (actions: Action[] = [], hasTextSelection = false) => ({ actions, hasTextSelection });

describe('applyUpdate', () => {
  it('keeps the newest generation', () => {
    const a = update(2);
    expect(applyUpdate(null, a)).toBe(a);
    expect(applyUpdate(a, update(1))).toBe(a);
    const b = update(2);
    expect(applyUpdate(a, b)).toBe(b);
    const c = update(3);
    expect(applyUpdate(a, c)).toBe(c);
  });
});

describe('keepSelection', () => {
  it('follows the selected item and clamps otherwise', () => {
    const before = [ranked('a'), ranked('b'), ranked('c')];
    expect(keepSelection(before, 1, [ranked('x'), ranked('b')])).toBe(1);
    expect(keepSelection(before, 1, [ranked('b'), ranked('x')])).toBe(0);
    expect(keepSelection(before, 2, [ranked('x')])).toBe(0);
    expect(keepSelection(before, 1, [])).toBe(0);
    expect(keepSelection([], 5, [ranked('a'), ranked('b')])).toBe(1);
  });
});

describe('nextSelection', () => {
  const of = (raw: string, ids: string[]): SearchUpdate => ({
    ...update(1),
    query: { raw, text: raw, keyword: null, generation: 1 },
    items: ids.map(ranked),
  });

  it('keeps the top while the same input fills in, unless the user moved', () => {
    // Remote results arrive and rank above the local ones: the top stays selected.
    const local = of('immi', ['photos', 'immich-app']);
    const more = of('immi', ['immich.vm', 'immich.ct', 'photos', 'immich-app']);
    expect(nextSelection(local, 0, more, false)).toBe(0);
    // The user chose "immich-app": it is followed down the list.
    expect(nextSelection(local, 1, more, true)).toBe(3);
  });

  it('starts at the top for another input, also after moving', () => {
    expect(nextSelection(of('im', ['a', 'b', 'c']), 2, of('imm', ['c', 'a']), true)).toBe(0);
    expect(nextSelection(null, 3, of('x', ['a', 'b']), true)).toBe(0);
  });
});

describe('keyToCommand', () => {
  it('maps navigation and actions', () => {
    expect(keyToCommand(key('ArrowDown'), ctx())).toEqual({ type: 'move', by: 1 });
    expect(keyToCommand(key('n', { ctrlKey: true }), ctx())).toEqual({ type: 'move', by: 1 });
    expect(keyToCommand(key('Enter'), ctx())).toEqual({ type: 'run', action: 0 });
    expect(keyToCommand(key('Enter', { ctrlKey: true }), ctx())).toEqual({ type: 'run', action: 1 });
    expect(keyToCommand(key('Tab'), ctx())).toEqual({ type: 'toggle-actions' });
    expect(keyToCommand(key('3', { altKey: true }), ctx())).toEqual({ type: 'run-nth', index: 2 });
    expect(keyToCommand(key('Delete', { shiftKey: true }), ctx())).toEqual({ type: 'forget' });
    expect(keyToCommand(key(',', { ctrlKey: true }), ctx())).toEqual({ type: 'settings' });
    expect(keyToCommand(key('a'), ctx())).toEqual({ type: 'none' });
  });

  it('gives result shortcuts priority, except Ctrl+C on selected text', () => {
    const copy: Action = { id: 'copy-url', title: 'Copy', risk: 'safe', kind: { type: 'copy', text: 'x' }, shortcut: 'ctrl+c' };
    expect(keyToCommand(key('c', { ctrlKey: true }), ctx([copy]))).toEqual({ type: 'shortcut', actionId: 'copy-url' });
    expect(keyToCommand(key('c', { ctrlKey: true }), ctx([copy], true))).toEqual({ type: 'none' });
  });
});

describe('repeatsWhileHeld', () => {
  it('lets only moving repeat', () => {
    expect(repeatsWhileHeld({ type: 'move', by: 1 })).toBe(true);
    expect(repeatsWhileHeld({ type: 'page', by: -1 })).toBe(true);
    for (const cmd of [
      { type: 'run', action: 0 },
      { type: 'run-nth', index: 0 },
      { type: 'shortcut', actionId: 'toggle' },
      { type: 'forget' },
      { type: 'toggle-actions' },
      { type: 'details' },
      { type: 'escape' },
      { type: 'refresh' },
      { type: 'settings' },
    ] as const) {
      expect(repeatsWhileHeld(cmd), cmd.type).toBe(false);
    }
  });
});

describe('shortcuts', () => {
  it('normalises both sides the same way', () => {
    expect(normaliseShortcut('shift + ctrl + k')).toBe('Ctrl+Shift+K');
    expect(eventShortcut(key('k', { ctrlKey: true, shiftKey: true }))).toBe('Ctrl+Shift+K');
    expect(normaliseShortcut('Alt+Enter')).toBe(eventShortcut(key('Enter', { altKey: true })));
  });
});

describe('highlight', () => {
  it('marks contiguous and scattered matches, ignoring case and accents', () => {
    expect(highlight('Docker host', 'dock')).toEqual([
      { text: 'Dock', hit: true },
      { text: 'er host', hit: false },
    ]);
    const segs = highlight('Küche Licht', 'kuche');
    expect(segs[0]).toEqual({ text: 'Küche', hit: true });
    const scattered = highlight('vm-docker-02', 'vd2');
    expect(scattered.filter((s) => s.hit).map((s) => s.text).join('')).toBe('vd2');
    expect(highlight('abc', '')).toEqual([{ text: 'abc', hit: false }]);
    // A word that does not match completely marks nothing.
    expect(highlight('new result', 'web')).toEqual([{ text: 'new result', hit: false }]);
  });
});

describe('ways of opening', () => {
  const act = (id: string, shortcut?: string): Action => ({
    id,
    title: id,
    risk: 'safe',
    kind: { type: 'invoke', command: id, args: null },
    ...(shortcut ? { shortcut } : {}),
  });
  const actions = [act('watch'), act('browser'), act('cavea'), act('chat'), act('copy-url', 'Ctrl+C')];

  it('runs the defaults when the result names nothing', () => {
    const item = { actions };
    expect(gestureAction(item, 'click')?.id).toBe('watch');
    expect(gestureAction(item, 'ctrl_enter')?.id).toBe('browser');
    expect(gestureAction(item, 'shift_enter')?.id).toBe('cavea');
    expect(gestureAction(item, 'middle_click')).toBeUndefined();
    expect(runTarget(item, 0)?.id).toBe('watch');
    expect(runTarget(item, 1)?.id).toBe('browser');
    expect(runTarget(item, 2)?.id).toBe('cavea');
    expect(runTarget({ actions: actions.slice(0, 1) }, 1)).toBeUndefined();
    expect(gestureAction({ actions: [] }, 'click')).toBeUndefined();
  });

  it('runs what the result names, and the default for an action it does not have', () => {
    const item = { actions, gestures: { click: 'cavea', middle_click: 'browser', ctrl_enter: 'chat', shift_enter: 'gone' } };
    expect(gestureAction(item, 'click')?.id).toBe('cavea');
    expect(gestureAction(item, 'middle_click')?.id).toBe('browser');
    expect(runTarget(item, 1)?.id).toBe('chat');
    expect(runTarget(item, 2)?.id).toBe('cavea');
    expect(gestureAction({ actions, gestures: { middle_click: 'gone' } }, 'middle_click')).toBeUndefined();
    // Enter stays the first action.
    expect(runTarget(item, 0)?.id).toBe('watch');
  });

  it('shows the keys next to the actions they run', () => {
    expect(actionKeys(actions)).toEqual(['↵', 'Ctrl+↵', 'Shift+↵', '', 'Ctrl+C']);
    expect(actionKeys(actions, { ctrl_enter: 'chat', shift_enter: 'chat' })).toEqual(['↵', '', '', 'Ctrl+↵ Shift+↵', 'Ctrl+C']);
    // An action's own shortcut wins; Enter on the first never moves.
    expect(actionKeys(actions, { ctrl_enter: 'copy-url', shift_enter: 'watch' })).toEqual(['↵ Shift+↵', '', '', '', 'Ctrl+C']);
    expect(actionKeys([])).toEqual([]);
  });
});

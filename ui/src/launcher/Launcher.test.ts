import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { emit } from '@tauri-apps/api/event';
import { mockIPC } from '@tauri-apps/api/mocks';
import { beforeEach, describe, expect, it } from 'vitest';
import { setLanguage } from '../lib/i18n';
import type { Ranked, SearchUpdate, UiState } from '../lib/types';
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
  status_line: true,
  preview: true,
  hotkey: 'Alt+Space',
  hotkey_error: null,
  diagnostics: [],
};

const row = (id: string, title: string, risk: 'safe' | 'dangerous' = 'safe'): Ranked => ({
  item: {
    id,
    title,
    actions: [
      { id: 'open', title: 'Open', risk: 'safe', kind: { type: 'open', target: 'https://x' } },
      { id: 'vm.stop', title: 'Stop', risk, kind: { type: 'invoke', command: 'vm.stop', args: null } },
    ],
  },
  provider: 'px',
  provider_name: 'Proxmox',
  score: 1,
  confirm_default: false,
});

const update = (generation: number, items: Ranked[], extra: Partial<SearchUpdate> = {}): SearchUpdate => ({
  generation,
  query: { raw: 'web', text: 'web', keyword: null, generation },
  items,
  providers: [],
  scope: [],
  fallback: false,
  done: true,
  ...extra,
});

type Call = { cmd: string; args: Record<string, unknown> };
let calls: Call[];
let statusLine: unknown = { empty: true, worst: null, ok: 0, degraded: 0, down: 0, unknown: 0, problems: [], text: 'Scry' };
let executeImpl: (args: Record<string, unknown>) => unknown;

beforeEach(() => {
  calls = [];
  executeImpl = () => ({ close: true, refresh: false });
  mockIPC(
    (cmd, args) => {
      calls.push({ cmd, args: (args ?? {}) as Record<string, unknown> });
      if (cmd === 'ui_state_get') return ui;
      if (cmd === 'status_get') return statusLine;
      if (cmd === 'execute') return executeImpl((args ?? {}) as Record<string, unknown>);
      return null;
    },
    { shouldMockEvents: true },
  );
});

const cmds = (name: string) => calls.filter((c) => c.cmd === name);

async function setup() {
  render(Launcher);
  const input = await screen.findByRole('combobox');
  await waitFor(() => expect(cmds('search').length).toBeGreaterThan(0));
  return input;
}

describe('Launcher', () => {
  it('searches while typing', async () => {
    const input = await setup();
    expect(cmds('search')[0]!.args.query).toBe('');
    await userEvent.type(input, 'web');
    expect(cmds('search').at(-1)!.args.query).toBe('web');
  });

  it('shows results, moves the selection and runs the default action', async () => {
    const input = await setup();
    await userEvent.type(input, 'web');
    await emit('search-update', update(1, [row('px:1', 'web-01'), row('px:2', 'web-02')]));
    await screen.findAllByRole('option');
    const options = screen.getAllByRole('option');
    expect(options[0]).toHaveAttribute('aria-selected', 'true');
    await fireEvent.keyDown(window, { key: 'ArrowDown' });
    expect(screen.getAllByRole('option')[1]).toHaveAttribute('aria-selected', 'true');
    await fireEvent.keyDown(window, { key: 'Enter' });
    await waitFor(() => expect(cmds('execute').length).toBe(1));
    expect(cmds('execute')[0]!.args).toMatchObject({ itemId: 'px:2', actionId: 'open', confirmation: null, query: 'web' });
  });

  it('runs what a click, a middle click and Ctrl/Shift+Enter are set to', async () => {
    await setup();
    const plain = row('px:1', 'web-01');
    const named: Ranked = {
      ...row('tw:1', 'streamer'),
      item: { ...row('tw:1', 'streamer').item, gestures: { click: 'vm.stop', middle_click: 'open', shift_enter: 'open' } },
    };
    await emit('search-update', update(1, [plain, named]));
    await screen.findAllByRole('option');
    const [first, second] = screen.getAllByRole('option');
    // Without gestures: a click runs the first action, a middle click nothing.
    await fireEvent.click(first!);
    await waitFor(() => expect(cmds('execute').length).toBe(1));
    expect(cmds('execute')[0]!.args).toMatchObject({ itemId: 'px:1', actionId: 'open' });
    await fireEvent(first!, new MouseEvent('auxclick', { button: 1, bubbles: true }));
    await new Promise((r) => setTimeout(r, 20));
    expect(cmds('execute').length).toBe(1);
    // With gestures: what the result names.
    await fireEvent.click(second!);
    await waitFor(() => expect(cmds('execute').length).toBe(2));
    expect(cmds('execute')[1]!.args).toMatchObject({ itemId: 'tw:1', actionId: 'vm.stop' });
    await fireEvent(second!, new MouseEvent('auxclick', { button: 1, bubbles: true }));
    await waitFor(() => expect(cmds('execute').length).toBe(3));
    expect(cmds('execute')[2]!.args).toMatchObject({ itemId: 'tw:1', actionId: 'open' });
    // A right click (button 2) is no middle click.
    await fireEvent(second!, new MouseEvent('auxclick', { button: 2, bubbles: true }));
    await new Promise((r) => setTimeout(r, 20));
    expect(cmds('execute').length).toBe(3);
    // Shift+Enter on the selected result runs its named action, Ctrl+Enter keeps the default.
    await fireEvent.keyDown(window, { key: 'ArrowDown' });
    await fireEvent.keyDown(window, { key: 'Enter', shiftKey: true });
    await waitFor(() => expect(cmds('execute').length).toBe(4));
    expect(cmds('execute')[3]!.args).toMatchObject({ itemId: 'tw:1', actionId: 'open' });
    await fireEvent.keyDown(window, { key: 'Enter', ctrlKey: true });
    await waitFor(() => expect(cmds('execute').length).toBe(5));
    expect(cmds('execute')[4]!.args).toMatchObject({ itemId: 'tw:1', actionId: 'vm.stop' });
  });

  it('keeps the top selected while results arrive; a chosen one is followed', async () => {
    const input = await setup();
    await userEvent.type(input, 'web');
    const selectedId = () => screen.getAllByRole('option').find((o) => o.getAttribute('aria-selected') === 'true')?.getAttribute('data-id');
    // Local results first, then remote ones that rank above them.
    await emit('search-update', update(1, [row('local:1', 'web-local'), row('local:2', 'web-other')]));
    await screen.findAllByRole('option');
    // The pointer rests on the first row; then another row slides under it (the browser reports
    // a move at the same place): that chooses nothing.
    await fireEvent.mouseMove(screen.getAllByRole('option')[0]!, { clientX: 5, clientY: 10 });
    await fireEvent.mouseMove(screen.getAllByRole('option')[1]!, { clientX: 5, clientY: 10 });
    expect(selectedId()).toBe('local:1');
    await emit('search-update', update(1, [row('px:1', 'web-01'), row('px:2', 'web-02'), row('local:1', 'web-local'), row('local:2', 'web-other')]));
    await waitFor(() => expect(screen.getAllByRole('option')).toHaveLength(4));
    expect(selectedId()).toBe('px:1');
    // Chosen with the keys: followed when more results push it down.
    await fireEvent.keyDown(window, { key: 'ArrowDown' });
    expect(selectedId()).toBe('px:2');
    await emit('search-update', update(1, [row('px:0', 'web-00'), row('px:1', 'web-01'), row('px:2', 'web-02')]));
    await waitFor(() => expect(selectedId()).toBe('px:2'));
    // Typing on starts at the top again.
    await userEvent.type(input, 'x');
    await emit('search-update', update(2, [row('px:2', 'web-02'), row('px:1', 'web-01')], { query: { raw: 'webx', text: 'webx', keyword: null, generation: 2 } }));
    await waitFor(() => expect(selectedId()).toBe('px:2'));
    expect(screen.getAllByRole('option')[0]).toHaveAttribute('aria-selected', 'true');
  });

  it('a long preview is no taller than the result list', async () => {
    const input = await setup();
    await userEvent.type(input, 'note');
    const long = { ...row('o:1', 'Long note'), item: { ...row('o:1', 'Long note').item, preview: { type: 'markdown' as const, value: Array.from({ length: 200 }, (_, i) => `Line ${i}`).join('\n\n') } } };
    await emit('search-update', update(1, [long]));
    await screen.findAllByRole('option');
    await fireEvent.keyDown(window, { key: 'i', ctrlKey: true });
    const preview = await screen.findByRole('complementary');
    // List and preview share one limit, `visible_results` rows; the preview scrolls inside it.
    const body = preview.closest('.body') as HTMLElement;
    expect(body.style.getPropertyValue('--list-max')).toBe('calc(var(--row-height) * 8 + 12px)');
    const { readFileSync } = await import('node:fs');
    const { resolve } = await import('node:path');
    const css = readFileSync(resolve(import.meta.dirname, 'Preview.svelte'), 'utf8');
    expect(css).toMatch(/\.preview \{[^}]*max-height: var\(--list-max/);
    expect(css).toMatch(/\.preview \{[^}]*overflow-y: auto/);
  });

  it('shortens the list when the monitor has less room than the visible results need', async () => {
    // A ResizeObserver that reports at once (the stub of the test setup never does).
    const Stub = globalThis.ResizeObserver;
    globalThis.ResizeObserver = class {
      constructor(private cb: ResizeObserverCallback) {}
      observe(): void {
        this.cb([], this as unknown as ResizeObserver);
      }
      unobserve(): void {}
      disconnect(): void {}
    } as unknown as typeof ResizeObserver;
    try {
      mockIPC(
        (cmd, args) => {
          calls.push({ cmd, args: (args ?? {}) as Record<string, unknown> });
          if (cmd === 'ui_state_get') return ui;
          if (cmd === 'status_get') return statusLine;
          // The backend says how tall the window may be on its monitor.
          if (cmd === 'launcher_resize') return 300;
          return null;
        },
        { shouldMockEvents: true },
      );
      const input = await setup();
      await userEvent.type(input, 'web');
      await emit('search-update', update(1, [row('px:1', 'web-01')]));
      await screen.findAllByRole('option');
      await waitFor(() => expect(cmds('launcher_resize').length).toBeGreaterThan(0));
      const body = document.querySelector('.body') as HTMLElement;
      // jsdom measures nothing (the rest of the launcher is 0 px tall here).
      await waitFor(() => expect(body.style.getPropertyValue('--list-max')).toBe('min(calc(var(--row-height) * 8 + 12px), 300px)'));
    } finally {
      globalThis.ResizeObserver = Stub;
    }
  });

  it('ignores updates of older searches', async () => {
    await setup();
    await emit('search-update', update(5, [row('px:new', 'new result')]));
    await emit('search-update', update(4, [row('px:old', 'old result')]));
    await screen.findByText('new result');
    expect(screen.queryByText('old result')).toBeNull();
  });

  it('asks for confirmation and sends the token on Enter', async () => {
    let first = true;
    executeImpl = () => {
      if (first) {
        first = false;
        throw { error: 'confirmation-required', message: 'Stop “web”?', risk: 'dangerous', prompt: 'Stop “web”?', token: 'tok-1' };
      }
      return { close: false, refresh: true, message: 'stopping' };
    };
    await setup();
    await emit('search-update', update(1, [row('px:1', 'web', 'dangerous')]));
    await screen.findAllByRole('option');
    await fireEvent.keyDown(window, { key: 'Enter', ctrlKey: true });
    expect(await screen.findByRole('alertdialog')).toHaveTextContent('Stop "web"?');
    // Enter still down: neither a repeat nor a second press confirms yet.
    await fireEvent.keyDown(window, { key: 'Enter', repeat: true });
    await fireEvent.keyUp(window, { key: 'Enter' });
    await fireEvent.keyDown(window, { key: 'Enter' });
    await fireEvent.keyUp(window, { key: 'Enter' });
    expect(cmds('execute').length).toBe(1);
    // After a moment, a fresh press confirms.
    await new Promise((r) => setTimeout(r, 320));
    await fireEvent.keyDown(window, { key: 'Enter' });
    await waitFor(() => expect(cmds('execute').length).toBe(2));
    expect(cmds('execute')[1]!.args).toMatchObject({ actionId: 'vm.stop', confirmation: 'tok-1' });
    expect(await screen.findByText('stopping')).toBeTruthy();
    expect(screen.queryByRole('alertdialog')).toBeNull();
  });

  it('cancels a confirmation with Escape', async () => {
    executeImpl = () => {
      throw { error: 'confirmation-required', message: 'p', risk: 'dangerous', prompt: 'p', token: 't' };
    };
    await setup();
    await emit('search-update', update(1, [row('px:1', 'web', 'dangerous')]));
    await screen.findAllByRole('option');
    await fireEvent.keyDown(window, { key: 'Enter', ctrlKey: true });
    await screen.findByRole('alertdialog');
    await fireEvent.keyDown(window, { key: 'Escape' });
    expect(screen.queryByRole('alertdialog')).toBeNull();
    expect(cmds('launcher_hide').length).toBe(0);
  });

  it('shows errors in words', async () => {
    executeImpl = () => {
      throw { error: 'read-only', message: 'PX is read-only', provider: 'PX' };
    };
    await setup();
    await emit('search-update', update(1, [row('px:1', 'web')]));
    await screen.findAllByRole('option');
    await fireEvent.keyDown(window, { key: 'Enter' });
    expect(await screen.findByText('PX is read-only.')).toBeTruthy();
  });

  it('clears the query with Escape, then hides', async () => {
    const input = await setup();
    await userEvent.type(input, 'x');
    await fireEvent.keyDown(window, { key: 'Escape' });
    expect((input as HTMLInputElement).value).toBe('');
    expect(cmds('launcher_hide').length).toBe(0);
    await fireEvent.keyDown(window, { key: 'Escape' });
    await waitFor(() => expect(cmds('launcher_hide').length).toBe(1));
  });

  it('reports failing sources in the footer', async () => {
    await setup();
    await emit(
      'search-update',
      update(1, [row('px:1', 'web')], {
        providers: [{ id: 'px', name: 'Proxmox', state: 'failed', ms: 3, error: { kind: 'unauthorized', message: 'token rejected' } }],
      }),
    );
    expect(await screen.findByTitle('token rejected')).toHaveTextContent('Proxmox: error');
  });
});

describe('Launcher details and wording', () => {
  it('shows why sources failed with Ctrl+I', async () => {
    await setup();
    await emit(
      'search-update',
      update(1, [row('px:1', 'web')], {
        providers: [{ id: 'px', name: 'Proxmox', state: 'failed', ms: 3, error: { kind: 'unauthorized', message: 'token rejected' } }],
      }),
    );
    await screen.findAllByRole('option');
    expect(screen.queryByRole('region', { name: 'Sources with problems' })).toBeNull();
    await fireEvent.keyDown(window, { key: 'i', ctrlKey: true });
    expect(await screen.findByRole('region', { name: 'Sources with problems' })).toHaveTextContent('Proxmox: token rejected');
  });

  it('announces the number of results', async () => {
    await setup();
    await emit('search-update', update(1, [row('px:1', 'web-01'), row('px:2', 'web-02')]));
    await waitFor(() => expect(screen.getByText('2 results')).toBeTruthy());
    expect(screen.getByText('2 results')).toHaveAttribute('aria-live', 'polite');
  });

  it('words the standard copy message and hotkey problems', async () => {
    executeImpl = () => ({ close: false, refresh: false, message: 'Copied', code: 'copied' });
    ui.hotkey_error = { code: 'in-use', hotkey: 'Alt+Space', detail: null };
    try {
      await setup();
      expect(await screen.findByText('Hotkey Alt+Space is used by another program')).toBeTruthy();
      await emit('search-update', update(1, [row('px:1', 'web')]));
      await screen.findAllByRole('option');
      await fireEvent.keyDown(window, { key: 'Enter' });
      expect(await screen.findByText('Copied')).toBeTruthy();
    } finally {
      ui.hotkey_error = null;
    }
  });

  it('words why a source failed by its category', async () => {
    const german = { ...ui, language: 'de' as const };
    mockIPC(
      (cmd, args) => {
        calls.push({ cmd, args: (args ?? {}) as Record<string, unknown> });
        return cmd === 'ui_state_get' ? german : null;
      },
      { shouldMockEvents: true },
    );
    await setup();
    await emit(
      'search-update',
      update(1, [row('px:1', 'web')], {
        providers: [{ id: 'px', name: 'Proxmox', state: 'failed', ms: 3, error: { kind: 'unavailable', message: 'Proxmox: cannot reach pve' } }],
      }),
    );
    try {
      expect(await screen.findByTitle('Nicht erreichbar: Proxmox: cannot reach pve')).toHaveTextContent('Proxmox: Fehler');
    } finally {
      setLanguage('en');
    }
  });

  it('labels the settings button in the user language', async () => {
    await setup();
    expect(await screen.findByRole('button', { name: 'Settings' })).toBeTruthy();
  });
});

describe('Launcher held keys', () => {
  it('moves on while an arrow is held, but forgets, toggles and runs once', async () => {
    executeImpl = () => ({ close: false, refresh: false });
    await setup();
    await emit('search-update', update(1, [row('px:1', 'web-01'), row('px:2', 'web-02'), row('px:3', 'web-03')]));
    await screen.findAllByRole('option');
    await fireEvent.keyDown(window, { key: 'ArrowDown' });
    await fireEvent.keyDown(window, { key: 'ArrowDown', repeat: true });
    expect(screen.getAllByRole('option')[2]).toHaveAttribute('aria-selected', 'true');
    // The query is empty, so these are recent results Shift+Delete forgets.
    await fireEvent.keyDown(window, { key: 'Delete', shiftKey: true });
    await fireEvent.keyDown(window, { key: 'Delete', shiftKey: true, repeat: true });
    await fireEvent.keyDown(window, { key: 'Delete', shiftKey: true, repeat: true });
    await waitFor(() => expect(cmds('forget').length).toBe(1));
    // Tab held: the panel opens once instead of flickering open and shut (the repetitions arrive
    // in the panel's filter).
    await fireEvent.keyDown(window, { key: 'Tab' });
    expect(await screen.findByRole('dialog', { name: 'Actions' })).toBeTruthy();
    await fireEvent.keyDown(screen.getByPlaceholderText('Find action…'), { key: 'Tab', repeat: true });
    expect(screen.queryByRole('dialog', { name: 'Actions' })).not.toBeNull();
    await fireEvent.keyDown(screen.getByPlaceholderText('Find action…'), { key: 'Escape' });
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    await fireEvent.keyDown(window, { key: '2', altKey: true });
    await fireEvent.keyDown(window, { key: '2', altKey: true, repeat: true });
    await new Promise((r) => setTimeout(r, 20));
    expect(cmds('execute').length).toBe(1);
    expect(cmds('execute')[0]!.args).toMatchObject({ itemId: 'px:2' });
  });
});

describe('Launcher platform errors', () => {
  it('words them by code', async () => {
    executeImpl = () => {
      throw { error: 'platform', message: 'not found (C:/x.exe)', code: 'not-found', target: 'C:/x.exe' };
    };
    await setup();
    await emit('search-update', update(1, [row('px:1', 'web')]));
    await screen.findAllByRole('option');
    await fireEvent.keyDown(window, { key: 'Enter' });
    expect(await screen.findByText('Not found: C:/x.exe')).toBeTruthy();
    executeImpl = () => {
      throw { error: 'platform', message: 'Windows refused: Zugriff verweigert', code: 'failed', target: 'C:/y.exe', detail: 'Zugriff verweigert' };
    };
    await fireEvent.keyUp(window, { key: 'Enter' });
    await fireEvent.keyDown(window, { key: 'Enter' });
    expect(await screen.findByText('Windows could not run the action: Zugriff verweigert (C:/y.exe)')).toBeTruthy();
  });
});

describe('Launcher confirmation wording', () => {
  it('does not repeat the action when it is the item', async () => {
    executeImpl = () => {
      throw { error: 'confirmation-required', message: 'Restart?', risk: 'dangerous', prompt: 'x', token: 't' };
    };
    await setup();
    await emit(
      'search-update',
      update(1, [
        {
          ...row('system:cmd/restart', 'Restart'),
          item: {
            id: 'system:cmd/restart',
            title: 'Restart',
            actions: [{ id: 'restart', title: 'Restart', risk: 'dangerous', kind: { type: 'invoke', command: 'restart', args: null } }],
          },
        },
      ]),
    );
    await screen.findAllByRole('option');
    await fireEvent.keyDown(window, { key: 'Enter' });
    const dialog = await screen.findByRole('alertdialog');
    expect(dialog).toHaveTextContent('Dangerous action: Restart?');
    expect(dialog).not.toHaveTextContent('Restart "Restart"');
  });
});

describe('Launcher status line', () => {
  it('shows the homelab health and opens the problems', async () => {
    statusLine = {
      empty: false,
      worst: 'down',
      ok: 12,
      degraded: 1,
      down: 1,
      unknown: 0,
      problems: [{ source: 'Proxmox', title: 'pve2', health: 'down', detail: 'node offline' }],
      text: 'Scry – 2 problems',
    };
    try {
      const input = await setup();
      const line = await screen.findByRole('button', { name: 'Show problems (!)' });
      expect(line).toHaveTextContent('Homelab: 2 problem(s)');
      expect(line).toHaveTextContent('pve2 – node offline');
      expect(line).toHaveTextContent('12 ok · 1 degraded · 1 down');
      await fireEvent.click(line);
      expect((input as HTMLInputElement).value).toBe('!');
      expect(cmds('search').at(-1)!.args.query).toBe('!');
      // Changes arrive as events.
      await emit('status-changed', { ...(statusLine as object), worst: 'ok', degraded: 0, down: 0, problems: [] });
      expect(await screen.findByText('Homelab: everything is fine')).toBeTruthy();
    } finally {
      statusLine = { empty: true, worst: null, ok: 0, degraded: 0, down: 0, unknown: 0, problems: [], text: 'Scry' };
    }
  });

  it('stays hidden without systems', async () => {
    await setup();
    await new Promise((r) => setTimeout(r, 20));
    expect(screen.queryByRole('button', { name: 'Show problems (!)' })).toBeNull();
  });
});

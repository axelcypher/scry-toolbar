import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { emit } from '@tauri-apps/api/event';
import { mockIPC, mockWindows } from '@tauri-apps/api/mocks';
import { beforeEach, describe, expect, it } from 'vitest';
import { setLanguage } from '../lib/i18n';
import WindowButtons from './WindowButtons.svelte';

describe('window strip', () => {
  let calls: string[];

  beforeEach(() => {
    setLanguage('de');
    calls = [];
    mockWindows('settings');
    mockIPC((cmd) => {
      calls.push(cmd);
      return cmd === 'plugin:window|is_maximized' ? false : null;
    });
  });

  it('minimizes, maximizes and closes its own window', async () => {
    const { container } = render(WindowButtons);
    // The free part of the strip moves the window.
    expect(container.querySelector('[data-tauri-drag-region]')).not.toBeNull();
    await fireEvent.click(screen.getByRole('button', { name: 'Minimieren' }));
    await fireEvent.click(screen.getByRole('button', { name: 'Maximieren' }));
    // Closing asks the backend, which asks the user first with unsaved changes.
    await fireEvent.click(screen.getByRole('button', { name: 'Schließen' }));
    await waitFor(() =>
      expect(calls).toEqual(expect.arrayContaining(['plugin:window|minimize', 'plugin:window|toggle_maximize', 'plugin:window|close'])),
    );
  });
});

describe('window strip, more', () => {
  it('shows "Restore" once the window is maximized and follows resizing', async () => {
    setLanguage('de');
    let max = false;
    mockWindows('settings');
    mockIPC((cmd) => (cmd === 'plugin:window|is_maximized' ? max : null), { shouldMockEvents: true });
    render(WindowButtons);
    await screen.findByRole('button', { name: 'Maximieren' });
    max = true;
    await emit('tauri://resize', { width: 1, height: 1 });
    await waitFor(() => expect(screen.getByRole('button', { name: 'Wiederherstellen' })).toBeTruthy());
  });

  it('works without Tauri: the buttons do nothing and nothing fails (a page shown alone)', async () => {
    setLanguage('de');
    const errors: unknown[] = [];
    const onErr = (e: unknown): void => void errors.push(e);
    process.on('unhandledRejection', onErr);
    render(WindowButtons);
    screen.getByRole('button', { name: 'Schließen' }).click();
    screen.getByRole('button', { name: 'Minimieren' }).click();
    await new Promise((r) => setTimeout(r, 10));
    process.off('unhandledRejection', onErr);
    expect(errors).toEqual([]);
  });

  it('lets the pointer through the mark to the drag region of the sidebar head', () => {
    const css = readFileSync(resolve(import.meta.dirname, 'settings.css'), 'utf8');
    expect(css).toMatch(/\.brand\s*>\s*\*\s*\{\s*pointer-events:\s*none;/);
    const svelte = readFileSync(resolve(import.meta.dirname, 'Settings.svelte'), 'utf8');
    expect(svelte).toMatch(/class="brand" data-tauri-drag-region/);
  });
});

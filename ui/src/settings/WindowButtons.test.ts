import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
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

describe('window strip without Tauri', () => {
  it('still shows its buttons (a page shown alone)', () => {
    setLanguage('de');
    const { container } = render(WindowButtons);
    expect(container.querySelectorAll('button.window-button')).toHaveLength(3);
  });
});

import { fireEvent, render, screen } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { setLanguage } from '../lib/i18n';
import type { Action } from '../lib/types';
import ActionPanel from './ActionPanel.svelte';

const action = (id: string, title: string, risk: Action['risk'] = 'safe'): Action => ({
  id,
  title,
  risk,
  kind: { type: 'invoke', command: id, args: null },
});

const actions = [action('open', 'Open'), action('copy-url', 'Copy URL'), action('vm.stop', 'Stop', 'dangerous')];

beforeEach(() => setLanguage('en'));

describe('ActionPanel', () => {
  it('filters, moves and runs the selected action', async () => {
    const onrun = vi.fn();
    render(ActionPanel, { props: { actions, onrun, onclose: vi.fn() } });
    const filter = screen.getByLabelText('Find action…');
    expect(screen.getAllByRole('option')).toHaveLength(3);
    await fireEvent.input(filter, { target: { value: 'sto' } });
    expect(screen.getAllByRole('option')).toHaveLength(1);
    expect(screen.getByText('dangerous')).toBeTruthy();
    await fireEvent.input(filter, { target: { value: '' } });
    await fireEvent.keyDown(filter, { key: 'ArrowDown' });
    await fireEvent.keyDown(filter, { key: 'Enter' });
    expect(onrun).toHaveBeenCalledWith(actions[1]);
  });

  it('runs once for a held Enter and closes on Escape or Tab', async () => {
    const onrun = vi.fn();
    const onclose = vi.fn();
    render(ActionPanel, { props: { actions, onrun, onclose } });
    const filter = screen.getByLabelText('Find action…');
    await fireEvent.keyDown(filter, { key: 'Enter', repeat: true });
    expect(onrun).not.toHaveBeenCalled();
    await fireEvent.keyDown(filter, { key: 'Escape' });
    await fireEvent.keyDown(filter, { key: 'Tab' });
    expect(onclose).toHaveBeenCalledTimes(2);
  });

  it('shows Ctrl/Shift+Enter next to the actions the result names for them', () => {
    render(ActionPanel, { props: { actions, gestures: { ctrl_enter: 'vm.stop', shift_enter: 'open' }, onrun: vi.fn(), onclose: vi.fn() } });
    const keys = screen.getAllByRole('option').map((o) => o.querySelector('kbd')?.textContent);
    expect(keys).toEqual(['↵ Shift+↵', '', 'Ctrl+↵']);
  });

  it('shows default keys by position and survives repeated ids', () => {
    const twice = [action('open', 'Open'), action('open', 'Open again')];
    render(ActionPanel, { props: { actions: twice, onrun: vi.fn(), onclose: vi.fn() } });
    expect(screen.getAllByRole('option')).toHaveLength(2);
    expect(screen.getByText('Ctrl+↵')).toBeTruthy();
  });
});

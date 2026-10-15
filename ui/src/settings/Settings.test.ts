import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { mockIPC } from '@tauri-apps/api/mocks';
import { beforeEach, describe, expect, it } from 'vitest';
import type { SettingsSnapshot } from '../lib/ipc';
import Settings from './Settings.svelte';

const schema = JSON.parse(readFileSync(resolve(import.meta.dirname, '../../../schema/scry.schema.json'), 'utf8'));

const snapshot = (): SettingsSnapshot => ({
  config: {
    version: 1,
    general: { language: 'en', hotkey: 'Alt+Space', autostart: true, hide_on_blur: true, position: 'cursor-monitor', fullscreen: 'ignore', log_level: 'info' },
    appearance: { theme: 'system', backdrop: 'mica', width: 760, visible_results: 8, font_scale: 1, animations: true, status_line: true, preview: true },
    search: { timeout: '1500ms', remote_debounce: '120ms', max_results: 100, frecency: true, frecency_half_life: '14d', fallback: 'g' },
    actions: { confirm: 'dangerous', audit_log: true, audit_retention: '90d' },
    integrations: {},
  },
  schema,
  diagnostics: [],
  config_file: 'C:/x/scry.toml',
  data_dir: 'C:/x',
  log_dir: 'C:/x/logs',
  autostart: { state: 'off', error: null },
});

type Call = { cmd: string; args: Record<string, unknown> };
let calls: Call[];
let saveResult: unknown;

beforeEach(() => {
  calls = [];
  saveResult = { result: 'saved', diagnostics: [] };
  mockIPC(
    (cmd, args) => {
      calls.push({ cmd, args: (args ?? {}) as Record<string, unknown> });
      switch (cmd) {
        case 'settings_load':
          return snapshot();
        case 'settings_save':
          return saveResult;
        case 'ui_state_get':
          return { language: 'en', theme: 'dark', accent: '#7c5cff', backdrop: 'mica', font_scale: 1, animations: false, version: '0.1.0', diagnostics: [] };
        case 'providers':
          return [];
        default:
          return null;
      }
    },
    { shouldMockEvents: true },
  );
});

describe('Settings', () => {
  it('saves only what changed', async () => {
    render(Settings);
    const autostart = await screen.findByLabelText('Start with Windows');
    expect(autostart).toBeChecked();
    await fireEvent.click(autostart);
    const save = await screen.findByRole('button', { name: 'Save' });
    await fireEvent.click(save);
    await waitFor(() => expect(calls.some((c) => c.cmd === 'settings_save')).toBe(true));
    const ops = calls.find((c) => c.cmd === 'settings_save')!.args.ops;
    expect(ops).toEqual([{ path: ['general', 'autostart'], value: false }]);
    expect(await screen.findByRole('status')).toHaveTextContent('Saved');
  });

  it('shows why a change was refused', async () => {
    saveResult = {
      result: 'invalid',
      diagnostics: [{ severity: 'error', path: 'appearance.width', line: 3, message: 'out of range' }],
    };
    render(Settings);
    await fireEvent.click(await screen.findByRole('button', { name: /Appearance/ }));
    const width = await screen.findByLabelText('Width');
    await fireEvent.input(width, { target: { value: '5000' } });
    await fireEvent.click(await screen.findByRole('button', { name: 'Save' }));
    expect(await screen.findByText('out of range')).toBeTruthy();
    expect(screen.getByRole('status')).toHaveTextContent('Not saved');
  });

  it('discards edits', async () => {
    render(Settings);
    const autostart = await screen.findByLabelText('Start with Windows');
    await fireEvent.click(autostart);
    await fireEvent.click(await screen.findByRole('button', { name: 'Discard' }));
    expect(screen.queryByRole('button', { name: 'Save' })).toBeNull();
    expect(screen.getByLabelText('Start with Windows')).toBeChecked();
  });
});

import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { mockIPC } from '@tauri-apps/api/mocks';
import { beforeEach, describe, expect, it } from 'vitest';
import type { LocalStatus, SettingsSnapshot } from '../lib/ipc';
import { setLanguage } from '../lib/i18n';
import Settings from './Settings.svelte';

const schema = JSON.parse(readFileSync(resolve(import.meta.dirname, '../../../schema/scry.schema.json'), 'utf8'));

const engines = [
  { keyword: 'g', name: 'Google', url: 'https://www.google.com/search?q={query}', global: false },
  { keyword: 'ddg', name: 'DuckDuckGo', url: 'https://duckduckgo.com/?q={query}', global: false },
];

const snapshot = (): SettingsSnapshot => ({
  config: {
    version: 1,
    general: { language: 'en' },
    web: { engines: structuredClone(engines) },
    files: { exclude: [], preview_text: true },
    apps: {},
    obsidian: { auto_detect: true, full_text: true },
    integrations: {},
  },
  schema,
  diagnostics: [],
  revision: 'r1',
  config_file: 'C:/x/scry.toml',
  data_dir: 'C:/x',
  log_dir: 'C:/x/logs',
  autostart: { state: 'off', error: null },
});

const status: LocalStatus = {
  everything: { running: false, program: 'C:\\Program Files\\Everything\\Everything.exe' },
  obsidian: { indexing: false, vaults: [{ name: 'Notes', path: 'C:\\Notes', notes: 3 }], unreachable: ['\\\\nas\\vault'] },
  apps: { reading: false, count: 12 },
};

type Call = { cmd: string; args: Record<string, unknown> };
let calls: Call[];
let picked: string | null;

beforeEach(() => {
  setLanguage('en');
  calls = [];
  picked = 'C:\\Daten, alt';
  mockIPC(
    (cmd, args) => {
      calls.push({ cmd, args: (args ?? {}) as Record<string, unknown> });
      switch (cmd) {
        case 'settings_load':
          return snapshot();
        case 'settings_save':
          return { result: 'saved', diagnostics: [] };
        case 'local_status':
          return status;
        case 'settings_pick_path':
          return picked;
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

async function openLocalSources(): Promise<HTMLElement> {
  const { container } = render(Settings);
  await fireEvent.click(await screen.findByRole('button', { name: 'Local sources' }));
  await screen.findByText('Files (Everything)');
  return container;
}

describe('local sources page', () => {
  it('shows what each source found', async () => {
    await openLocalSources();
    expect(await screen.findByText(/Everything is not running; Scry starts it when needed: C:\\Program Files/)).toBeTruthy();
    expect(screen.getByText('Vaults: 1, notes: 3 (Notes)')).toBeTruthy();
    expect(screen.getByText('Not reachable, tried again every minute: \\\\nas\\vault')).toBeTruthy();
    expect(screen.getByText('Applications found: 12')).toBeTruthy();
  });

  it('chooses folders in a dialog, and a comma stays part of a path', async () => {
    const container = await openLocalSources();
    const input = container.querySelector<HTMLInputElement>('#f-Files-exclude')!;
    // A comma is part of the name; Enter ends the entry.
    await fireEvent.input(input, { target: { value: 'C:\\A, B' } });
    await fireEvent.keyDown(input, { key: ',' });
    await fireEvent.keyDown(input, { key: 'Enter' });
    const browse = input.closest('.field')!.querySelector<HTMLButtonElement>('button.ghost:not([aria-label])')!;
    await fireEvent.click(browse);
    await waitFor(() => expect(calls.some((c) => c.cmd === 'settings_pick_path')).toBe(true));
    expect(calls.find((c) => c.cmd === 'settings_pick_path')!.args).toEqual({ kind: 'folder', title: 'Excluded folders' });
    await fireEvent.click(await screen.findByRole('button', { name: 'Save' }));
    await waitFor(() => expect(calls.some((c) => c.cmd === 'settings_save')).toBe(true));
    expect(calls.find((c) => c.cmd === 'settings_save')!.args.ops).toEqual([
      { path: ['files', 'exclude'], value: ['C:\\A, B', 'C:\\Daten, alt'] },
    ]);
  });

  it('a cancelled dialog changes nothing', async () => {
    picked = null;
    const container = await openLocalSources();
    const field = container.querySelector('#f-Files-everything')!.closest('.field')!;
    await fireEvent.click(field.querySelector<HTMLButtonElement>('button.ghost')!);
    await waitFor(() => expect(calls.some((c) => c.cmd === 'settings_pick_path')).toBe(true));
    expect(calls.find((c) => c.cmd === 'settings_pick_path')!.args).toEqual({ kind: 'program', title: 'Everything.exe' });
    expect(screen.queryByRole('button', { name: 'Save' })).toBeNull();
  });

  it('moves search engines up and down', async () => {
    await openLocalSources();
    await fireEvent.click(screen.getByRole('button', { name: 'Move down: Google' }));
    expect((screen.getByRole('button', { name: 'Move up: DuckDuckGo' }) as HTMLButtonElement).disabled).toBe(true);
    await fireEvent.click(await screen.findByRole('button', { name: 'Save' }));
    await waitFor(() => expect(calls.some((c) => c.cmd === 'settings_save')).toBe(true));
    const ops = calls.find((c) => c.cmd === 'settings_save')!.args.ops as { path: unknown[]; value: unknown }[];
    // Entry by entry: the first is now DuckDuckGo, the second Google.
    expect(ops).toContainEqual({ path: ['web', 'engines', 0, 'keyword'], value: 'ddg' });
    expect(ops).toContainEqual({ path: ['web', 'engines', 1, 'keyword'], value: 'g' });
  });
});

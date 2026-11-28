import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { emit } from '@tauri-apps/api/event';
import { mockIPC } from '@tauri-apps/api/mocks';
import { beforeEach, describe, expect, it } from 'vitest';
import type { SettingsSnapshot } from '../lib/ipc';
import { setLanguage } from '../lib/i18n';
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
  revision: 'r1',
  config_file: 'C:/x/scry.toml',
  data_dir: 'C:/x',
  log_dir: 'C:/x/logs',
  autostart: { state: 'off', error: null },
});

type Call = { cmd: string; args: Record<string, unknown> };
let calls: Call[];
let saveResult: unknown;
let current: () => SettingsSnapshot;

beforeEach(() => {
  // A fresh window starts in German until the backend says otherwise.
  setLanguage('de');
  calls = [];
  saveResult = { result: 'saved', diagnostics: [] };
  current = snapshot;
  mockIPC(
    (cmd, args) => {
      calls.push({ cmd, args: (args ?? {}) as Record<string, unknown> });
      switch (cmd) {
        case 'settings_load':
          return current();
        case 'settings_save':
          return saveResult;
        case 'ui_state_get':
          return { language: 'en', theme: 'dark', accent: '#7c5cff', backdrop: 'mica', font_scale: 1, animations: false, version: '0.1.0', diagnostics: [] };
        case 'providers':
          return [];
        case 'update_status':
          return {
            current: '0.1.0', enabled: true, channel: 'stable', interval_hours: 6, activity: 'idle',
            available: { version: '0.2.0', tag: 'v0.2.0', name: 'Scry 0.2.0', notes: '', page: 'https://github.com/axelcypher/scry-toolbar/releases/tag/v0.2.0', published_at: null, prerelease: false, installer: 'Scry-0.2.0-windows-x64.msi', installer_size: 1 },
            last_check: null, next_check: null, last_error: null, install_error: null, downloaded: 0, total: null,
            installable: true, elevated: false, token: null, token_target: 'latinum/github/releases', checks: 0, installs: 0,
            releases_page: 'https://github.com/axelcypher/scry-toolbar/releases', repository: 'axelcypher/scry-toolbar',
          };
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
    // The status names the field in the words of the window, and why.
    expect(screen.getByRole('status')).toHaveTextContent('Not saved – Appearance › Width: out of range');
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

const cmds = (name: string) => calls.filter((c) => c.cmd === name);

async function editAutostart(): Promise<void> {
  render(Settings);
  await fireEvent.click(await screen.findByLabelText('Start with Windows'));
  await screen.findByRole('button', { name: 'Save' });
}

describe('Settings: saving', () => {
  it('sends the revision it loaded and reports a conflict', async () => {
    saveResult = { result: 'conflict' };
    await editAutostart();
    await fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(cmds('settings_save').length).toBe(1));
    expect(cmds('settings_save')[0]!.args.revision).toBe('r1');
    expect(await screen.findByRole('alert')).toHaveTextContent('changed elsewhere');
    expect(screen.getByRole('status')).toHaveTextContent('Not saved');
    // Reloading discards the edit and shows the file as it is now.
    const loads = cmds('settings_load').length;
    await fireEvent.click(screen.getByRole('button', { name: 'Reload' }));
    await waitFor(() => expect(cmds('settings_load').length).toBe(loads + 1));
    expect(screen.queryByRole('alert')).toBeNull();
    expect(screen.queryByRole('button', { name: 'Save' })).toBeNull();
  });

  it('lists the warnings of the saved configuration', async () => {
    saveResult = {
      result: 'saved',
      diagnostics: [{ severity: 'warning', path: 'vault.url', line: 2, message: 'plain http' }],
    };
    await editAutostart();
    await fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    expect(await screen.findByText('plain http')).toBeTruthy();
    expect(screen.getByRole('status')).toHaveTextContent('Saved, with 1 note(s)');
  });

  it('words failures by their code', async () => {
    saveResult = { result: 'failed', code: 'io', message: 'cannot write C:/x/scry.toml: access denied' };
    await editAutostart();
    await fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    expect(await screen.findByRole('status')).toHaveTextContent(
      'the file cannot be accessed (cannot write C:/x/scry.toml: access denied)',
    );
  });

  it('explains why a list with entries that could not be loaded is not replaced', async () => {
    saveResult = { result: 'failed', code: 'skipped-entries', message: 'integrations.services: …' };
    await editAutostart();
    await fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    expect(await screen.findByRole('status')).toHaveTextContent('this list has entries Scry could not load');
  });

  it('does not report a save that changed nothing as saved, and shows the file again', async () => {
    saveResult = { result: 'unchanged' };
    await editAutostart();
    await fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    const status = await screen.findByRole('status');
    expect(status).toHaveTextContent('Nothing to save: the file already says this');
    expect(status).not.toHaveTextContent(/^Saved/);
    // The form shows the file again: the field has its effective value, nothing is left unsaved.
    expect(screen.getByLabelText('Start with Windows')).toBeChecked();
    expect(screen.queryByRole('button', { name: 'Save' })).toBeNull();
  });

  it('clears the fallback search to switch it off', async () => {
    current = () => {
      const s = snapshot();
      (s.config.search as Record<string, unknown>).fallback = 'ddg';
      return s;
    };
    render(Settings);
    await fireEvent.click(await screen.findByRole('button', { name: /Search/ }));
    // „Off“ ist eine Option des Auswahlfelds (UI-Politur).
    const field = (await screen.findByLabelText('Fallback')) as HTMLSelectElement;
    await fireEvent.change(field, { target: { value: '(off)' } });
    expect(field.value).toBe('(off)');
    await fireEvent.click(await screen.findByRole('button', { name: 'Save' }));
    await waitFor(() => expect(calls.some((c) => c.cmd === 'settings_save')).toBe(true));
    expect(calls.find((c) => c.cmd === 'settings_save')!.args.ops).toEqual([{ path: ['search', 'fallback'], value: '' }]);
  });

  it('words refused changes in German from their codes', async () => {
    saveResult = {
      result: 'invalid',
      diagnostics: [
        {
          severity: 'error',
          path: 'general.hotkey',
          line: 3,
          message: 'unknown key `hotkye` (did you mean `hotkey`?); the whole section uses its defaults',
          code: 'unknown-key-did-you-mean',
          effects: ['section-defaults'],
          args: { key: 'hotkye', suggestion: 'hotkey' },
        },
        { severity: 'error', path: 'x', line: null, message: 'something only English', code: 'brand-new' },
      ],
    };
    render(Settings);
    await screen.findByLabelText('Start with Windows');
    await emit('config-changed', { language: 'de', theme: 'dark', accent: '#7c5cff', backdrop: 'mica', font_scale: 1, animations: false, version: '0.1.0', diagnostics: [] });
    await fireEvent.click(await screen.findByLabelText('Mit Windows starten'));
    await fireEvent.click(await screen.findByRole('button', { name: 'Speichern' }));
    expect(
      await screen.findByText(
        'Unbekannter Schlüssel `hotkye` (gemeint ist wohl `hotkey`); der ganze Abschnitt verwendet seine Voreinstellungen',
      ),
    ).toBeTruthy();
    // Unknown codes keep the English text.
    expect(screen.getByText('something only English')).toBeTruthy();
  });

  it('tells the backend about unsaved changes', async () => {
    await editAutostart();
    await waitFor(() => expect(cmds('settings_dirty').at(-1)?.args.dirty).toBe(true));
    await fireEvent.click(screen.getByRole('button', { name: 'Discard' }));
    await waitFor(() => expect(cmds('settings_dirty').at(-1)?.args.dirty).toBe(false));
  });

  it('shows a file changed elsewhere instead of dropping the edits', async () => {
    await editAutostart();
    current = () => ({ ...snapshot(), revision: 'r2' });
    await emit('config-changed', { language: 'en', theme: 'dark', accent: '#7c5cff', backdrop: 'mica', font_scale: 1, animations: false, version: '0.1.0', diagnostics: [] });
    expect(await screen.findByRole('alert')).toHaveTextContent('changed elsewhere');
    // The edit is still there.
    expect(screen.getByRole('button', { name: 'Save' })).toBeTruthy();
  });
});

describe('Settings: quitting', () => {
  it('asks before Scry quits and quits after saving', async () => {
    await editAutostart();
    await emit('settings-close-requested', { quit: true });
    const dialog = await screen.findByRole('alertdialog');
    expect(dialog).toHaveTextContent('Save the changes before Scry quits?');
    await fireEvent.click(screen.getByRole('button', { name: 'Save and quit' }));
    await waitFor(() => expect(cmds('settings_close').length).toBe(1));
    expect(cmds('settings_save').length).toBe(1);
    expect(cmds('settings_close')[0]!.args).toEqual({ quit: true });
  });

  it('can discard and quit, or stay', async () => {
    await editAutostart();
    await emit('settings-close-requested', { quit: true });
    await fireEvent.click(await screen.findByRole('button', { name: 'Cancel' }));
    expect(cmds('settings_close').length).toBe(0);
    // Closing the window afterwards only closes it.
    await emit('settings-close-requested', { quit: false });
    expect(await screen.findByRole('alertdialog')).toHaveTextContent('Save the changes before closing?');
    await fireEvent.click(screen.getByRole('button', { name: 'Discard and close' }));
    await waitFor(() => expect(cmds('settings_close').length).toBe(1));
    expect(cmds('settings_close')[0]!.args).toEqual({ quit: false });
    await emit('settings-close-requested', { quit: true });
    await fireEvent.click(await screen.findByRole('button', { name: 'Discard and quit' }));
    await waitFor(() => expect(cmds('settings_close').length).toBe(2));
    expect(cmds('settings_close')[1]!.args).toEqual({ quit: true });
    expect(cmds('settings_save').length).toBe(0);
  });

  it('does not quit when saving fails', async () => {
    saveResult = { result: 'conflict' };
    await editAutostart();
    await emit('settings-close-requested', { quit: true });
    await fireEvent.click(await screen.findByRole('button', { name: 'Save and quit' }));
    expect(await screen.findByRole('alert')).toHaveTextContent('changed elsewhere');
    expect(cmds('settings_close').length).toBe(0);
  });
});

describe('Settings: closing', () => {
  it('asks before closing and can save first', async () => {
    await editAutostart();
    await emit('settings-close-requested', null);
    const dialog = await screen.findByRole('alertdialog');
    expect(dialog).toHaveTextContent('Unsaved changes');
    await fireEvent.click(screen.getByRole('button', { name: 'Save and close' }));
    await waitFor(() => expect(cmds('settings_close').length).toBe(1));
    expect(cmds('settings_save').length).toBe(1);
  });

  it('can discard and close, or stay', async () => {
    await editAutostart();
    await emit('settings-close-requested', null);
    await fireEvent.click(await screen.findByRole('button', { name: 'Cancel' }));
    expect(screen.queryByRole('alertdialog')).toBeNull();
    expect(cmds('settings_close').length).toBe(0);
    await emit('settings-close-requested', null);
    await fireEvent.click(await screen.findByRole('button', { name: 'Discard and close' }));
    await waitFor(() => expect(cmds('settings_close').length).toBe(1));
    expect(cmds('settings_save').length).toBe(0);
  });

  it('does not close when saving fails', async () => {
    saveResult = { result: 'invalid', diagnostics: [{ severity: 'error', path: 'general.hotkey', line: 1, message: 'bad hotkey' }] };
    await editAutostart();
    await emit('settings-close-requested', null);
    await fireEvent.click(await screen.findByRole('button', { name: 'Save and close' }));
    expect(await screen.findByText('bad hotkey')).toBeTruthy();
    expect(cmds('settings_close').length).toBe(0);
  });
});

describe('Settings: language and notices', () => {
  it('follows the language of the backend, also when it changes', async () => {
    render(Settings);
    expect(await screen.findByRole('button', { name: 'General' })).toBeTruthy();
    expect(screen.getByRole('navigation')).toHaveAttribute('aria-label', 'Sections');
    await emit('config-changed', { language: 'de', theme: 'dark', accent: '#7c5cff', backdrop: 'mica', font_scale: 1, animations: false, version: '0.1.0', diagnostics: [] });
    expect(await screen.findByRole('button', { name: 'Allgemein' })).toBeTruthy();
    expect(screen.getByLabelText('Mit Windows starten')).toBeTruthy();
    expect(screen.getByRole('heading', { level: 1 })).toHaveTextContent('Allgemein');
  });

  it('explains an autostart that Windows switched off', async () => {
    current = () => ({ ...snapshot(), autostart: { state: 'disabled-by-user', error: null } });
    render(Settings);
    expect(await screen.findByText(/Task Manager/)).toBeTruthy();
    // Only while "Start with Windows" is on: otherwise there is nothing to switch on there.
    await fireEvent.click(screen.getByLabelText('Start with Windows'));
    expect(screen.queryByText(/Task Manager/)).toBeNull();
  });

  it('says nothing about Windows when autostart is off here', async () => {
    current = () => {
      const s = snapshot();
      return {
        ...s,
        config: { ...s.config, general: { ...(s.config.general as object), autostart: false } },
        autostart: { state: 'disabled-by-user', error: null },
      };
    };
    render(Settings);
    await screen.findByLabelText('Start with Windows');
    expect(screen.queryByText(/Task Manager/)).toBeNull();
  });

  it('shows why the autostart entry could not be written', async () => {
    current = () => ({ ...snapshot(), autostart: { state: 'off', error: 'Zugriff verweigert (os error 5)' } });
    render(Settings);
    expect(await screen.findByText(/The autostart entry could not be changed: Zugriff verweigert/)).toBeTruthy();
  });

  it('shows a file that cannot be read instead of loading forever', async () => {
    current = () => {
      throw { code: 'read', message: 'cannot read C:/x/scry.toml: access denied' };
    };
    render(Settings);
    expect(await screen.findByRole('status')).toHaveTextContent('cannot read C:/x/scry.toml: access denied');
  });

  it('records a hotkey and saves it', async () => {
    render(Settings);
    const button = await screen.findByLabelText('Hotkey');
    await fireEvent.click(button);
    expect(button).toHaveTextContent('Press a key combination');
    await fireEvent.keyDown(button, { key: 'k', code: 'KeyK', ctrlKey: true, shiftKey: true });
    expect(button).toHaveTextContent('Ctrl+Shift+K');
    await fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(cmds('settings_save').length).toBe(1));
    expect(cmds('settings_save')[0]!.args.ops).toEqual([{ path: ['general', 'hotkey'], value: 'Ctrl+Shift+K' }]);
  });
});

describe('Settings: local sources', () => {
  it('edits lists of tables such as web search engines', async () => {
    current = () => ({
      ...snapshot(),
      config: { ...snapshot().config, web: { engines: [{ keyword: 'g', name: 'Google', url: 'https://www.google.com/search?q={query}' }] } },
    });
    render(Settings);
    await fireEvent.click(await screen.findByRole('button', { name: /Local sources/ }));
    expect(await screen.findByText('Google')).toBeTruthy();
    await fireEvent.click(screen.getByRole('button', { name: /Search engines: add entry/ }));
    await fireEvent.change(screen.getAllByLabelText(/^Keyword/).at(-1)!, { target: { value: 'ddg' } });
    await fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(cmds('settings_save').length).toBe(1));
    const ops = cmds('settings_save')[0]!.args.ops as { path: (string | number)[]; value?: unknown }[];
    // A new entry is written as a whole.
    expect(ops).toHaveLength(1);
    expect(ops[0]!.path).toEqual(['web', 'engines', 1]);
    expect(ops[0]!.value).toMatchObject({ keyword: 'ddg' });
    // After saving (and reloading), the list shows the file again; removing an entry is one operation.
    expect(await screen.findByRole('status')).toHaveTextContent('Saved');
    await fireEvent.click(await screen.findByRole('button', { name: 'Remove: Google' }));
    await fireEvent.click(await screen.findByRole('button', { name: 'Save' }));
    await waitFor(() => expect(cmds('settings_save').length).toBe(2));
    // The only entry is gone: an empty list, so the built-in engines do not come back.
    expect(cmds('settings_save')[1]!.args.ops).toEqual([{ path: ['web', 'engines'], value: [] }]);
  });
});

describe('Settings: updates', () => {
  it('opens the confirmation of the update offered from the tray or the notification', async () => {
    render(Settings);
    await screen.findByLabelText('Start with Windows');
    await emit('settings-section', 'updates:confirm');
    expect(await screen.findByRole('dialog', { name: 'Install Scry 0.2.0?' })).toBeTruthy();
    expect(screen.getByRole('heading', { level: 1 })).toHaveTextContent('Updates');
    // Saving the quick choice writes the section [update].
    await fireEvent.click(screen.getByRole('button', { name: 'Later' }));
    await fireEvent.click(screen.getByRole('radio', { name: /Prereleases/ }));
    await fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(cmds('settings_save').length).toBe(1));
    expect(cmds('settings_save')[0]!.args.ops).toEqual([{ path: ['update'], value: { enabled: true, channel: 'prerelease' } }]);
  });
});

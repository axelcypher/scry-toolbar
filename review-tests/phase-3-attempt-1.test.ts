// Reviewer-Tests Phase 3, Versuch 1 (Oberfläche).
//
// Gehört nach: ui/src/review/phase-3-attempt-1.test.ts. Ausführen: Datei dorthin kopieren,
// `cd ui; npx vitest run src/review/phase-3-attempt-1.test.ts`, danach wieder entfernen.
//
// Alle Tests hier bestehen mit dem Stand 31c4a55; sie sichern die Oberfläche der lokalen Quellen
// ab. Der Test „sends index-based operations for the built-in engines“ zeigt die Operationen, mit
// denen das Speichern im Backend scheitert (P3-H2, belegt in phase-3-attempt-1.rs).

import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { mockIPC } from '@tauri-apps/api/mocks';
import { beforeEach, describe, expect, it } from 'vitest';
import Icon from '../lib/Icon.svelte';
import { setLanguage } from '../lib/i18n';
import type { SettingsSnapshot } from '../lib/ipc';
import Settings from '../settings/Settings.svelte';

const schema = JSON.parse(readFileSync(resolve(import.meta.dirname, '../../../schema/scry.schema.json'), 'utf8'));

/** What `settings_load` returns for a scry.toml without [web]: the effective list. */
const builtInEngines = [
  { keyword: 'g', name: 'Google', url: 'https://www.google.com/search?q={query}' },
  { keyword: 'ddg', name: 'DuckDuckGo', url: 'https://duckduckgo.com/?q={query}' },
  { keyword: 'gh', name: 'GitHub', url: 'https://github.com/search?q={query}&type=repositories' },
  { keyword: 'yt', name: 'YouTube', url: 'https://www.youtube.com/results?search_query={query}' },
  { keyword: 'wiki', name: 'Wikipedia', url: 'https://de.wikipedia.org/w/index.php?search={query}' },
  { keyword: 'maps', name: 'Google Maps', url: 'https://www.google.com/maps/search/{query}' },
];

const snapshot = (): SettingsSnapshot => ({
  config: {
    version: 1,
    general: { language: 'de', hotkey: 'Alt+Space', autostart: false, hide_on_blur: true, position: 'cursor-monitor', fullscreen: 'ignore', log_level: 'info' },
    appearance: { theme: 'system', backdrop: 'mica', width: 760, visible_results: 8, font_scale: 1, animations: true, status_line: true, preview: true },
    search: { timeout: '1500ms', remote_debounce: '120ms', max_results: 100, frecency: true, frecency_half_life: '14d', fallback: 'g' },
    actions: { confirm: 'dangerous', audit_log: true, audit_retention: '90d' },
    web: { engines: builtInEngines },
    files: { preview_text: true },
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

type Call = { cmd: string; args: Record<string, unknown> };
let calls: Call[];

beforeEach(() => {
  setLanguage('de');
  calls = [];
  mockIPC(
    (cmd, args) => {
      calls.push({ cmd, args: (args ?? {}) as Record<string, unknown> });
      switch (cmd) {
        case 'settings_load':
          return snapshot();
        case 'settings_save':
          return { result: 'saved', diagnostics: [] };
        case 'ui_state_get':
          return { language: 'de', theme: 'dark', accent: '#7c5cff', backdrop: 'mica', font_scale: 1, animations: false, version: '0.1.0', diagnostics: [] };
        case 'providers':
          return [];
        default:
          return null;
      }
    },
    { shouldMockEvents: true },
  );
});

describe('Icons of local results', () => {
  it('loads file icons through scry-icon and falls back to the generic icon', async () => {
    const { container } = render(Icon, { props: { icon: { type: 'file', value: 'C:\\Tools\\app.exe' }, size: 20 } });
    const img = container.querySelector('img');
    expect(img?.getAttribute('src')).toMatch(/^http:\/\/scry-icon\.localhost\/\?s=\d+&t=C%3A%5CTools%5Capp\.exe$/);
    await fireEvent.error(img!);
    expect(container.querySelector('img')).toBeNull();
    expect(container.querySelector('svg')).not.toBeNull();
  });

  it('never loads file:, http: or share addresses as image URLs', () => {
    for (const value of ['file://host.example.internal/s/x.png', 'http://host.example.internal/x.png', '\\\\host.example.internal\\s\\x.png']) {
      const { container, unmount } = render(Icon, { props: { icon: { type: 'url', value } } });
      expect(container.querySelector('img')).toBeNull();
      unmount();
    }
  });
});

describe('Lokale Quellen (German)', () => {
  it('shows German headings, labels and help texts and the effective engine list', async () => {
    render(Settings);
    await fireEvent.click(await screen.findByRole('button', { name: /Lokale Quellen/ }));
    for (const h of ['Websuche', 'Dateien (Everything)', 'Anwendungen', 'Obsidian']) {
      expect(screen.getByRole('heading', { name: h })).toBeTruthy();
    }
    expect(screen.getByText('Suchmaschinen')).toBeTruthy();
    expect(screen.getAllByText('Ausgeschlossene Ordner')).toHaveLength(2);
    expect(screen.getByText('Volltextsuche')).toBeTruthy();
    expect(screen.getByText('Den Anfang kleiner Textdateien in der Vorschau zeigen.')).toBeTruthy();
    for (const name of builtInEngines.map((e) => e.name)) expect(screen.getByText(name)).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Entfernen: Google Maps' })).toBeTruthy();
  });

  it('opens one entry at a time and edits it in place', async () => {
    render(Settings);
    await fireEvent.click(await screen.findByRole('button', { name: /Lokale Quellen/ }));
    const wiki = screen.getByRole('button', { name: 'Wikipedia' });
    await fireEvent.click(wiki);
    expect(wiki).toHaveAttribute('aria-expanded', 'true');
    await fireEvent.click(screen.getByRole('button', { name: 'YouTube' }));
    expect(wiki).toHaveAttribute('aria-expanded', 'false');
    expect(screen.getAllByLabelText(/^Adresse/)).toHaveLength(1);
  });

  it('sends index-based operations for the built-in engines (input of P3-H2)', async () => {
    render(Settings);
    await fireEvent.click(await screen.findByRole('button', { name: /Lokale Quellen/ }));
    await fireEvent.click(screen.getByRole('button', { name: 'Suchmaschinen: Eintrag hinzufügen' }));
    await fireEvent.change(screen.getByLabelText(/^Keyword/), { target: { value: 'sp' } });
    await fireEvent.change(screen.getByLabelText(/^Name/), { target: { value: 'Startpage' } });
    await fireEvent.change(screen.getByLabelText(/^Adresse/), { target: { value: 'https://www.startpage.com/do/search?q={query}' } });
    await fireEvent.click(screen.getByRole('button', { name: 'Speichern' }));
    await waitFor(() => expect(calls.some((c) => c.cmd === 'settings_save')).toBe(true));
    const ops = calls.find((c) => c.cmd === 'settings_save')!.args.ops as { path: (string | number)[] }[];
    // A file without [web] has no engines array: index 6 cannot be applied there.
    expect(ops.map((o) => o.path)).toEqual([['web', 'engines', 6]]);
  });
});

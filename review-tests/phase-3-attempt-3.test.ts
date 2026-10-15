// Reviewer-Tests Phase 3, Versuch 3 (Nachtrag, Oberfläche).
//
// Gehört nach: ui/src/review/phase-3-attempt-3.test.ts. Ausführen: Datei dorthin kopieren,
// `cd ui; npx vitest run src/review/phase-3-attempt-3.test.ts`, danach wieder entfernen.
//
// Alle Tests hier bestehen mit dem Stand a5ffbe6. Sie sichern die Behebung von P3v2-N6 in der
// Oberfläche ab (die Statusabfrage überlappt nicht, auch nicht bei einer hängenden Antwort, und
// endet mit der Seite) sowie das neue Feld `files.instance`.

import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { mockIPC } from '@tauri-apps/api/mocks';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { setLanguage } from '../lib/i18n';
import type { LocalStatus, SettingsSnapshot } from '../lib/ipc';
import Settings from '../settings/Settings.svelte';

const schema = JSON.parse(readFileSync(resolve(import.meta.dirname, '../../../schema/scry.schema.json'), 'utf8'));

const snapshot = (): SettingsSnapshot => ({
  config: {
    version: 1,
    general: { language: 'de' },
    web: { engines: [{ keyword: 'g', name: 'Google', url: 'https://www.google.com/search?q={query}', global: false }] },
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

const ready: LocalStatus = {
  everything: { running: true, program: null },
  obsidian: { indexing: false, vaults: [{ name: 'Notizen', path: 'C:\\Notizen', notes: 7 }], unreachable: [] },
  apps: { reading: false, count: 3 },
};

type Call = { cmd: string; args: Record<string, unknown> };
let calls: Call[];
/** Antworten auf `local_status`, die noch ausstehen (die Abfrage „hängt“, bis man sie auflöst). */
let pending: Array<(s: LocalStatus) => void>;
let hang: boolean;
let fail: boolean;

beforeEach(() => {
  setLanguage('de');
  calls = [];
  pending = [];
  hang = false;
  fail = false;
  mockIPC(
    (cmd, args) => {
      calls.push({ cmd, args: (args ?? {}) as Record<string, unknown> });
      switch (cmd) {
        case 'settings_load':
          return snapshot();
        case 'local_status':
          if (fail) throw { code: 'failed', message: 'kaputt' };
          if (hang) return new Promise<LocalStatus>((r) => pending.push(r));
          return ready;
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

afterEach(() => {
  vi.useRealTimers();
});

const statusCalls = (): number => calls.filter((c) => c.cmd === 'local_status').length;

async function openLocal(): Promise<void> {
  render(Settings);
  await fireEvent.click(await screen.findByRole('button', { name: 'Lokale Quellen' }));
  await screen.findByText('Dateien (Everything)');
}

describe('Statusabfrage ohne Überlappung (Nachprüfung P3v2-N6)', () => {
  it('eine hängende Abfrage wird nicht durch weitere überholt; nach der Antwort geht es weiter', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
    hang = true;
    await openLocal();
    await waitFor(() => expect(statusCalls()).toBe(1));
    await vi.advanceTimersByTimeAsync(20_000);
    expect(statusCalls()).toBe(1);
    // Die Antwort kommt: drei Sekunden später folgt die nächste Abfrage.
    hang = false;
    pending.shift()!(ready);
    expect(await screen.findByText('Everything läuft.')).toBeTruthy();
    await vi.advanceTimersByTimeAsync(2_000);
    expect(statusCalls()).toBe(1);
    await vi.advanceTimersByTimeAsync(1_200);
    await waitFor(() => expect(statusCalls()).toBe(2));
  });

  it('wer die Seite verlässt, während eine Abfrage läuft, löst danach keine weitere aus', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
    hang = true;
    await openLocal();
    await waitFor(() => expect(statusCalls()).toBe(1));
    await fireEvent.click(screen.getByRole('button', { name: 'Allgemein' }));
    pending.shift()!(ready);
    await vi.advanceTimersByTimeAsync(30_000);
    expect(statusCalls()).toBe(1);
  });

  it('nach einem Fehler wird weiter abgefragt, und der Fehler verschwindet mit der nächsten Antwort', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
    fail = true;
    await openLocal();
    expect(await screen.findByText(/kaputt/)).toBeTruthy();
    fail = false;
    await vi.advanceTimersByTimeAsync(3_100);
    await waitFor(() => expect(statusCalls()).toBe(2));
    await waitFor(() => expect(screen.queryByText(/kaputt/)).toBeNull());
  });
});

describe('Everything-Instanz (P3v2-N5)', () => {
  it('das Feld hat eine deutsche Beschriftung und Hilfe; ein Eintrag wird als files.instance gespeichert', async () => {
    await openLocal();
    const field = (await screen.findByLabelText('Everything-Instanz')) as HTMLInputElement;
    expect(screen.getByText(/Name der Instanz \(Option -instance\)/)).toBeTruthy();
    await fireEvent.change(field, { target: { value: '1.5a' } });
    await fireEvent.click(await screen.findByRole('button', { name: 'Speichern' }));
    await waitFor(() => expect(calls.some((c) => c.cmd === 'settings_save')).toBe(true));
    const save = calls.find((c) => c.cmd === 'settings_save')!;
    expect(save.args.ops).toEqual([{ path: ['files', 'instance'], value: '1.5a' }]);
  });
});

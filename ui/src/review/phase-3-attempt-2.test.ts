// Reviewer-Tests Phase 3, Versuch 2 (Oberfläche).
//
// Übernommen aus review-tests/phase-3-attempt-2.test.ts (Bericht:
// docs/reviews/phase-3-attempt-2.md). Angepasst: die Abfrage des Status (P3v2-N6, die nächste
// Abfrage folgt erst auf die Antwort).
//
// Alle Tests hier bestanden mit dem Stand ebd9475. Sie sichern die neuen Teile der Seite „Lokale
// Quellen“ ab (Status je Quelle, Abfrage nur bei offener Seite, „Durchsuchen …“, Fehlerfälle) und
// prüfen die deutschen Texte. Die Befunde dieser Runde liegen im Backend (phase-3-attempt-2.rs).

import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { mockIPC } from '@tauri-apps/api/mocks';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { setLanguage } from '../lib/i18n';
import type { LocalStatus, SettingsSnapshot } from '../lib/ipc';
import LocalStatusLine from '../settings/pages/LocalStatus.svelte';
import Settings from '../settings/Settings.svelte';

const schema = JSON.parse(readFileSync(resolve(import.meta.dirname, '../../../schema/scry.schema.json'), 'utf8'));

const snapshot = (): SettingsSnapshot => ({
  config: {
    version: 1,
    general: { language: 'de' },
    web: { engines: [{ keyword: 'g', name: 'Google', url: 'https://www.google.com/search?q={query}', global: false }] },
    files: { exclude: ['C:\\Privat'], preview_text: true },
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
let statusFails: boolean;
let pickResult: string | null | Error;

beforeEach(() => {
  setLanguage('de');
  calls = [];
  statusFails = false;
  pickResult = null;
  mockIPC(
    (cmd, args) => {
      calls.push({ cmd, args: (args ?? {}) as Record<string, unknown> });
      switch (cmd) {
        case 'settings_load':
          return snapshot();
        case 'local_status':
          if (statusFails) throw { code: 'failed', message: 'kaputt' };
          return ready;
        case 'settings_pick_path':
          if (pickResult instanceof Error) throw { code: 'failed', message: pickResult.message };
          return pickResult;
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

async function openLocal(): Promise<HTMLElement> {
  const { container } = render(Settings);
  await fireEvent.click(await screen.findByRole('button', { name: 'Lokale Quellen' }));
  await screen.findByText('Dateien (Everything)');
  return container;
}

describe('Status der lokalen Quellen', () => {
  // Angepasst nach der Behebung von P3v2-N6: Die nächste Abfrage wird erst nach der Antwort
  // geplant (`setTimeout` statt `setInterval`), so dass sich Abfragen nicht überlappen.
  it('fragt den Status nur, solange die Seite offen ist', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
    await openLocal();
    await waitFor(() => expect(statusCalls()).toBe(1));
    await vi.advanceTimersByTimeAsync(3100);
    await waitFor(() => expect(statusCalls()).toBe(2));
    await vi.advanceTimersByTimeAsync(3100);
    await waitFor(() => expect(statusCalls()).toBe(3));
    // Ein anderer Bereich: keine Abfragen mehr.
    await fireEvent.click(screen.getByRole('button', { name: 'Allgemein' }));
    const before = statusCalls();
    await vi.advanceTimersByTimeAsync(30_000);
    expect(statusCalls()).toBe(before);
  });

  it('zeigt den Stand auf Deutsch', async () => {
    await openLocal();
    expect(await screen.findByText('Everything läuft.')).toBeTruthy();
    expect(screen.getByText('Vaults: 1, Notizen: 7 (Notizen)')).toBeTruthy();
    expect(screen.getByText('Anwendungen gefunden: 3')).toBeTruthy();
  });

  it('meldet einen fehlgeschlagenen Status, statt still nichts zu zeigen', async () => {
    statusFails = true;
    await openLocal();
    expect(await screen.findByText(/^Status nicht verfügbar:/)).toBeTruthy();
  });

  it('beim ersten Indexieren steht „wird indexiert“, nicht „kein Vault“', () => {
    const indexing: LocalStatus = {
      everything: { running: false, program: null },
      obsidian: { indexing: true, vaults: [], unreachable: [] },
      apps: { reading: true, count: 0 },
    };
    render(LocalStatusLine, { props: { status: indexing, source: 'obsidian' } });
    expect(screen.getByText('Vaults werden indexiert …')).toBeTruthy();
    expect(screen.queryByText('Kein Vault gefunden.')).toBeNull();
  });

  it('Everything fehlt und Anwendungen werden gelesen', () => {
    const s: LocalStatus = {
      everything: { running: false, program: null },
      obsidian: { indexing: false, vaults: [], unreachable: ['\\\\nas.example.internal\\vault'] },
      apps: { reading: true, count: 0 },
    };
    const files = render(LocalStatusLine, { props: { status: s, source: 'files' } });
    expect(screen.getByText('Everything ist nicht installiert oder wurde nicht gefunden.')).toBeTruthy();
    files.unmount();
    const apps = render(LocalStatusLine, { props: { status: s, source: 'apps' } });
    expect(screen.getByText('Anwendungen werden gelesen …')).toBeTruthy();
    apps.unmount();
    render(LocalStatusLine, { props: { status: s, source: 'obsidian' } });
    expect(screen.getByText('Nicht erreichbar, wird jede Minute erneut versucht: \\\\nas.example.internal\\vault')).toBeTruthy();
    expect(screen.queryByText('Kein Vault gefunden.')).toBeNull();
  });
});

describe('Durchsuchen …', () => {
  it('ein schon vorhandener Ordner wird nicht doppelt eingetragen', async () => {
    pickResult = 'C:\\Privat';
    const container = await openLocal();
    const field = container.querySelector('#f-Files-exclude')!.closest('.field')!;
    await fireEvent.click(field.querySelector<HTMLButtonElement>('button.ghost:not([aria-label])')!);
    await waitFor(() => expect(calls.some((c) => c.cmd === 'settings_pick_path')).toBe(true));
    // Nichts geändert: kein Speichern-Knopf.
    expect(screen.queryByRole('button', { name: 'Speichern' })).toBeNull();
    expect(field.querySelectorAll('.chip').length).toBe(1);
  });

  it('ein Fehler des Dialogs erscheint am Feld', async () => {
    pickResult = new Error('kein Dialog');
    const container = await openLocal();
    const field = container.querySelector('#f-Files-everything')!.closest('.field')!;
    await fireEvent.click(field.querySelector<HTMLButtonElement>('button.ghost')!);
    await waitFor(() => expect(field.querySelector('.help.error')).not.toBeNull());
  });

  it('Pfadfelder haben den deutschen Platzhalter, Enter beendet den Eintrag', async () => {
    const container = await openLocal();
    const input = container.querySelector<HTMLInputElement>('#f-Apps-extra_folders')!;
    // Angepasst nach der UI-Politur: kürzer, damit der Hinweis ins Feld passt.
    expect(input.placeholder).toBe('Pfad, dann Enter');
    await fireEvent.input(input, { target: { value: 'D:\\Tools, portabel' } });
    await fireEvent.keyDown(input, { key: ',' });
    expect(input.value).toBe('D:\\Tools, portabel');
    await fireEvent.keyDown(input, { key: 'Enter' });
    expect(input.closest('.field')!.querySelector('.chip')!.textContent).toContain('D:\\Tools, portabel');
  });
});

// Reviewer-Tests Phase 7, Versuch 4 (Nachtrag: Auto-Update), Oberfläche der Seite „Updates“.
//
// Übernommen aus review-tests/phase-7-attempt-4.test.ts (Abnahme Phase 7, Versuch 4; Bericht:
// docs/reviews/phase-7-attempt-4.md). Geprüfter Stand: `6201399`.
// Alle Tests waren Gegenproben. Angepasst an die Behebung von P7v4-N3: Eine Kopie, die nicht
// installieren kann, nennt auf dem Knopf die Release-Seite statt „installieren“, der Status kennt
// `restart_required`, und die Übersetzung wird für jeden Code geprüft, den der Rust-Code setzt.

import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { mockIPC } from '@tauri-apps/api/mocks';
import { beforeEach, describe, expect, it } from 'vitest';
import type { ReleaseInfo, UpdateStatus } from '../lib/ipc';
import { setLanguage } from '../lib/i18n';
import Updates from '../settings/pages/Updates.svelte';
import { backendCodes } from '../settings/testing/backendCodes';
import { problemText, problemTexts } from '../settings/updates';

const schema = JSON.parse(readFileSync(resolve(import.meta.dirname, '../../../schema/scry.schema.json'), 'utf8'));

const release = (): ReleaseInfo => ({
  version: '0.2.0',
  tag: 'v0.2.0',
  name: 'Scry 0.2.0',
  notes: 'Notizen',
  page: 'https://github.com/axelcypher/scry-toolbar/releases/tag/v0.2.0',
  published_at: null,
  prerelease: false,
  installer: 'Scry-0.2.0-windows-x64.msi',
  installer_size: 4 * 1024 * 1024,
});

const base = (): UpdateStatus => ({
  current: '0.1.0',
  enabled: true,
  channel: 'stable',
  interval_hours: 6,
  activity: 'idle',
  available: null,
  last_check: null,
  next_check: null,
  last_error: null,
  install_error: null,
  restart_required: null,
  downloaded: 0,
  total: null,
  installable: true,
  elevated: false,
  token: null,
  token_target: 'latinum/github/releases',
  checks: 0,
  installs: 0,
  releases_page: 'https://github.com/axelcypher/scry-toolbar/releases',
  repository: 'axelcypher/scry-toolbar',
});

let calls: { cmd: string; args: Record<string, unknown> }[];
let status: UpdateStatus;

beforeEach(() => {
  setLanguage('de');
  calls = [];
  status = base();
  mockIPC(
    (cmd, args) => {
      calls.push({ cmd, args: (args ?? {}) as Record<string, unknown> });
      return cmd === 'update_status' ? status : null;
    },
    { shouldMockEvents: true },
  );
});

const value = () => ({ enabled: true, channel: 'stable', interval_hours: 6 });
const cmds = (name: string) => calls.filter((c) => c.cmd === name);

describe('Phase 7, Versuch 4: Seite Updates', () => {
  it('zeigt ohne bekannten Zugang keinen cmdkey-Befehl und nie ein Token', async () => {
    render(Updates, { props: { schema, value: value() } });
    expect(await screen.findByText('Ob ein Token hinterlegt ist, zeigt die nächste Prüfung.')).toBeTruthy();
    expect(screen.queryByText(/cmdkey/)).toBeNull();
  });

  it('zeigt einen Download ohne bekannte Größe mit offenem Balken', async () => {
    status = { ...base(), available: release(), activity: 'downloading', downloaded: 1024 * 1024, total: null };
    render(Updates, { props: { schema, value: value() } });
    expect(await screen.findByText('Lade herunter … 1,0 MiB')).toBeTruthy();
    expect(screen.getByRole('progressbar')).not.toHaveAttribute('aria-valuenow');
    expect(screen.getByRole('button', { name: /0\.2\.0 installieren/ })).toBeDisabled();
  });

  it('schließt die Bestätigung mit Escape, ohne zu installieren', async () => {
    status = { ...base(), available: release() };
    render(Updates, { props: { schema, confirm: true, value: value() } });
    expect(await screen.findByRole('dialog')).toBeTruthy();
    await fireEvent.keyDown(window, { key: 'Escape' });
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(cmds('update_install')).toHaveLength(0);
  });

  it('öffnet für eine erhöhte, installierte Kopie nur die Release-Seite', async () => {
    status = { ...base(), available: release(), elevated: true };
    render(Updates, { props: { schema, value: value() } });
    const opener = await screen.findByRole('button', { name: '0.2.0 auf der Release-Seite …' });
    expect(screen.queryByRole('button', { name: /0\.2\.0 installieren/ })).toBeNull();
    await fireEvent.click(opener);
    const dialog = screen.getByRole('dialog', { name: 'Scry 0.2.0 ist verfügbar' });
    expect(within(dialog).getByText(/Administratorrechten/)).toBeTruthy();
    expect(within(dialog).queryByRole('button', { name: 'Jetzt installieren' })).toBeNull();
    await fireEvent.click(within(dialog).getByRole('button', { name: 'Release-Seite öffnen' }));
    await waitFor(() => expect(cmds('update_open_page')[0]?.args).toEqual({ url: release().page }));
  });

  it('übersetzt jeden Fehler mit genau den Werten, die das Backend mitschickt', () => {
    // Werte, die `updater.rs`, `http.rs`, `token.rs` und `win.rs` je Code setzen.
    const args: Record<string, Record<string, string>> = {
      network: { detail: 'x' },
      'bad-status': { status: '500' },
      'rate-limited': { status: '403' },
      'repo-private': { target: 't' },
      'token-no-access': { repository: 'r' },
      'token-invalid': { target: 't' },
      'token-unreadable': { target: 't', detail: 'd' },
      'not-offered': { version: '1', available: '2' },
      'not-installable': { version: '1', page: 'p' },
      'checksum-missing': { file: 'f' },
      'download-failed': { file: 'f', status: '404' },
      'redirect-refused': { file: 'f', host: 'h' },
      'too-large': { max: '64' },
      'size-mismatch': { size: '1', expected: '2' },
      'checksum-mismatch': { expected: 'e', actual: 'a' },
      changed: { path: 'p' },
      'installer-failed': { code: '1603', log: 'l' },
      'installer-not-run': { detail: 'd' },
      'bad-file-name': { name: 'n' },
      io: { path: 'p', detail: 'd' },
    };
    // Jeder Code mit Text und jeder Code, den der Rust-Code setzt (ein neuer ohne Text fällt auf).
    for (const code of new Set([...Object.keys(problemTexts), ...backendCodes()])) {
      const text = problemText({ code, message: 'ENGLISH', args: args[code] ?? {} });
      expect(text, code).not.toBe('ENGLISH');
      expect(text, code).not.toMatch(/\{\w+\}/);
    }
  });
});

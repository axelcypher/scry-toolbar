import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { mockIPC } from '@tauri-apps/api/mocks';
import { beforeEach, describe, expect, it } from 'vitest';
import type { ReleaseInfo, UpdateStatus } from '../../lib/ipc';
import { setLanguage } from '../../lib/i18n';
import Updates from './Updates.svelte';

const schema = JSON.parse(readFileSync(resolve(import.meta.dirname, '../../../../schema/scry.schema.json'), 'utf8'));

const release = (): ReleaseInfo => ({
  version: '0.2.0',
  tag: 'v0.2.0',
  name: 'Scry 0.2.0',
  notes: '## Neu\n- Updates aus der App',
  page: 'https://github.com/axelcypher/scry-toolbar/releases/tag/v0.2.0',
  published_at: '2026-11-20T10:00:00Z',
  prerelease: false,
  installer: 'Scry-0.2.0-windows-x64.msi',
  installer_size: 8 * 1024 * 1024,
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

type Call = { cmd: string; args: Record<string, unknown> };
let calls: Call[];
let status: UpdateStatus;
let failInstall: unknown;
let uiState: { version: string; version_label: string } | null;

beforeEach(() => {
  setLanguage('de');
  calls = [];
  status = base();
  failInstall = null;
  uiState = null;
  mockIPC(
    (cmd, args) => {
      calls.push({ cmd, args: (args ?? {}) as Record<string, unknown> });
      switch (cmd) {
        case 'update_status':
          return status;
        case 'ui_state_get':
          return uiState;
        case 'update_install':
          if (failInstall) throw failInstall;
          return null;
        default:
          return null;
      }
    },
    { shouldMockEvents: true },
  );
});

const cmds = (name: string) => calls.filter((c) => c.cmd === name);
const value = () => ({ enabled: true, channel: 'stable', interval_hours: 6 });

describe('Updates page', () => {
  it('chooses what is offered with three cards', async () => {
    const r = render(Updates, { props: { schema, value: value() } });
    const releases = screen.getByRole('radio', { name: /Releases/ });
    expect(releases).toHaveAttribute('aria-checked', 'true');
    await fireEvent.click(screen.getByRole('radio', { name: /Vorabversionen/ }));
    expect(screen.getByRole('radio', { name: /Vorabversionen/ })).toHaveAttribute('aria-checked', 'true');
    await fireEvent.click(screen.getByRole('radio', { name: /^Aus/ }));
    expect(screen.getByRole('radio', { name: /^Aus/ })).toHaveAttribute('aria-checked', 'true');
    // The interval is the one other setting on the page.
    expect(screen.getByText(/Prüfintervall/)).toBeTruthy();
    r.unmount();
  });

  it('shows the installed version, that it is up to date and the missing token', async () => {
    status = { ...base(), last_check: 1_795_000_000, token: false };
    render(Updates, { props: { schema, value: value() } });
    expect(await screen.findByText('Scry 0.1.0')).toBeTruthy();
    expect(screen.getByText(/^Aktuell \(geprüft /)).toBeTruthy();
    expect(screen.getByText(/Kein Token hinterlegt/)).toBeTruthy();
    expect(screen.getByText('cmdkey /generic:latinum/github/releases /user:token /pass')).toBeTruthy();
  });

  it('says that a token is used, never which', async () => {
    status = { ...base(), token: true };
    render(Updates, { props: { schema, value: value() } });
    expect(await screen.findByText('Token aus der Anmeldeinformationsverwaltung (latinum/github/releases) wird genutzt.')).toBeTruthy();
  });

  it('shows the last error in German with the release page', async () => {
    status = {
      ...base(),
      last_error: { code: 'repo-private', message: 'GitHub does not show…', args: { target: 'latinum/github/releases' } },
    };
    render(Updates, { props: { schema, value: value() } });
    expect(
      await screen.findByText(
        'Die letzte Prüfung ist fehlgeschlagen: Das Repository ist privat: Token in der Anmeldeinformationsverwaltung unter latinum/github/releases hinterlegen.',
      ),
    ).toBeTruthy();
    await fireEvent.click(screen.getAllByRole('button', { name: /Release-Seite/ })[0]!);
    await waitFor(() => expect(cmds('update_open_page')[0]?.args).toEqual({ url: base().releases_page }));
  });

  it('checks on request', async () => {
    render(Updates, { props: { schema, value: value() } });
    await fireEvent.click(await screen.findByRole('button', { name: /Jetzt prüfen/ }));
    await waitFor(() => expect(cmds('update_check').length).toBe(1));
  });

  it('shows the build number of a test build next to the installed version', async () => {
    uiState = { version: '0.1.0', version_label: '0.1.0 (build 27)' };
    status = { ...base(), available: release() };
    render(Updates, { props: { schema, value: value() } });
    expect(await screen.findByText('Scry 0.1.0 (build 27)')).toBeTruthy();
    // The updater compares the SemVer version only: 0.2.0 is offered to build 27 of 0.1.0.
    expect(screen.getByText('Scry 0.2.0 ist verfügbar.')).toBeTruthy();
    await fireEvent.click(screen.getByRole('button', { name: /0\.2\.0 installieren/ }));
    const dialog = screen.getByRole('dialog', { name: 'Scry 0.2.0 installieren?' });
    expect(within(dialog).getByText('Installiert ist Scry 0.1.0 (build 27).')).toBeTruthy();
  });

  it('shows the download with a progress bar', async () => {
    status = { ...base(), available: release(), activity: 'downloading', downloaded: 2 * 1024 * 1024, total: 8 * 1024 * 1024 };
    render(Updates, { props: { schema, value: value() } });
    expect(await screen.findByText('Lade herunter … 2,0 von 8,0 MiB')).toBeTruthy();
    expect(screen.getByRole('progressbar')).toHaveAttribute('aria-valuenow', '25');
    expect(screen.getByRole('button', { name: /Jetzt prüfen/ })).toBeDisabled();
  });

  it('installs only after the confirmation, which shows both versions and the notes', async () => {
    status = { ...base(), available: release() };
    render(Updates, { props: { schema, settingsDirty: true, value: value() } });
    expect(await screen.findByText('Scry 0.2.0 ist verfügbar.')).toBeTruthy();
    await fireEvent.click(screen.getByRole('button', { name: /0\.2\.0 installieren/ }));
    const dialog = screen.getByRole('dialog', { name: 'Scry 0.2.0 installieren?' });
    expect(within(dialog).getByText('Installiert ist Scry 0.1.0.')).toBeTruthy();
    expect(within(dialog).getByText(/Updates aus der App/)).toBeTruthy();
    expect(within(dialog).getByText(/ungespeicherte Änderungen/)).toBeTruthy();
    expect(cmds('update_install')).toHaveLength(0);
    await fireEvent.click(within(dialog).getByRole('button', { name: 'Jetzt installieren' }));
    await waitFor(() => expect(cmds('update_install')[0]?.args).toEqual({ version: '0.2.0' }));
    expect(screen.queryByRole('dialog')).toBeNull();
  });

  it('closes the confirmation with Later and installs nothing', async () => {
    status = { ...base(), available: release() };
    render(Updates, { props: { schema, value: value() } });
    await fireEvent.click(await screen.findByRole('button', { name: /0\.2\.0 installieren/ }));
    await fireEvent.click(screen.getByRole('button', { name: 'Später' }));
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(cmds('update_install')).toHaveLength(0);
  });

  it('opens the confirmation when asked for (tray, notification)', async () => {
    status = { ...base(), available: release() };
    render(Updates, { props: { schema, confirm: true, value: value() } });
    expect(await screen.findByRole('dialog', { name: 'Scry 0.2.0 installieren?' })).toBeTruthy();
  });

  it('offers the release page to a copy that was not installed with the installer', async () => {
    status = { ...base(), available: release(), installable: false };
    render(Updates, { props: { schema, confirm: true, value: value() } });
    const dialog = await screen.findByRole('dialog', { name: 'Scry 0.2.0 ist verfügbar' });
    expect(within(dialog).queryByRole('button', { name: 'Jetzt installieren' })).toBeNull();
    await fireEvent.click(within(dialog).getByRole('button', { name: 'Release-Seite öffnen' }));
    await waitFor(() => expect(cmds('update_open_page')[0]?.args).toEqual({ url: release().page }));
  });

  it('names the release page instead of installing for a copy that cannot install', async () => {
    for (const s of [{ installable: false }, { elevated: true }]) {
      status = { ...base(), available: release(), ...s };
      const r = render(Updates, { props: { schema, value: value() } });
      expect(await screen.findByRole('button', { name: '0.2.0 auf der Release-Seite …' })).toBeTruthy();
      expect(screen.queryByRole('button', { name: /installieren/ })).toBeNull();
      expect(screen.getByRole('note').textContent).toMatch(s.elevated ? /Administratorrechten/ : /nicht mit dem Installationsprogramm/);
      r.unmount();
    }
  });

  it('says that Windows must be restarted after exit code 3010', async () => {
    status = { ...base(), available: release(), restart_required: '0.2.0' };
    render(Updates, { props: { schema, value: value() } });
    expect(await screen.findByText(/^Scry 0\.2\.0 ist installiert\. Windows neu starten/)).toBeTruthy();
  });

  it('keeps the focus in the confirmation and gives it back', async () => {
    status = { ...base(), available: release() };
    render(Updates, { props: { schema, value: value() } });
    const opener = await screen.findByRole('button', { name: /0\.2\.0 installieren/ });
    opener.focus();
    await fireEvent.click(opener);
    const dialog = screen.getByRole('dialog');
    const later = within(dialog).getByRole('button', { name: 'Später' });
    const install = within(dialog).getByRole('button', { name: 'Jetzt installieren' });
    // The least risky answer has the focus.
    expect(document.activeElement).toBe(later);
    // Tab and Shift+Tab stay in the dialog.
    install.focus();
    await fireEvent.keyDown(install, { key: 'Tab' });
    expect(document.activeElement).toBe(later);
    await fireEvent.keyDown(later, { key: 'Tab', shiftKey: true });
    expect(document.activeElement).toBe(install);
    // Focus outside (a click on the page behind) is brought back by the next Tab.
    opener.focus();
    await fireEvent.keyDown(opener, { key: 'Tab' });
    expect(dialog.contains(document.activeElement)).toBe(true);
    // Closed: the focus is back on the button that opened it.
    await fireEvent.keyDown(window, { key: 'Escape' });
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(document.activeElement).toBe(opener);
    expect(cmds('update_install')).toHaveLength(0);
  });

  it('shows why an installation was refused', async () => {
    status = { ...base(), available: release() };
    failInstall = { code: 'busy', message: 'an update is being installed' };
    render(Updates, { props: { schema, confirm: true, value: value() } });
    await fireEvent.click(await screen.findByRole('button', { name: 'Jetzt installieren' }));
    expect(await screen.findByText('Gerade wird ein Update installiert.')).toBeTruthy();
  });
});

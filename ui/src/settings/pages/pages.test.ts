import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { mockIPC } from '@tauri-apps/api/mocks';
import { beforeEach, describe, expect, it } from 'vitest';
import { setLanguage } from '../../lib/i18n';
import type { SettingsSnapshot } from '../../lib/ipc';
import About from './About.svelte';
import Integrations from './Integrations.svelte';
import Providers from './Providers.svelte';
import Secrets from './Secrets.svelte';
import Vault from './Vault.svelte';

const schema = JSON.parse(readFileSync(resolve(import.meta.dirname, '../../../../schema/scry.schema.json'), 'utf8'));

type Call = { cmd: string; args: Record<string, unknown> };
let calls: Call[];
let handlers: Record<string, (args: Record<string, unknown>) => unknown>;

beforeEach(() => {
  setLanguage('en');
  calls = [];
  handlers = {};
  mockIPC(
    (cmd, args) => {
      const a = (args ?? {}) as Record<string, unknown>;
      calls.push({ cmd, args: a });
      const h = handlers[cmd];
      return h ? h(a) : null;
    },
    { shouldMockEvents: true },
  );
});

const cmds = (name: string) => calls.filter((c) => c.cmd === name);

describe('Credentials page', () => {
  it('lists Scry entries, replaces and deletes with confirmation', async () => {
    let list = [
      { target: 'scry/px', user_name: null, comment: 'Scry' },
      { target: 'scry/ha', user_name: null, comment: 'Scry' },
    ];
    handlers.secrets_list = () => list;
    handlers.secrets_delete = (a) => {
      list = list.filter((c) => c.target !== a.target);
      return true;
    };
    render(Secrets);
    expect(await screen.findByText('scry/px')).toBeTruthy();
    // No prefix is sent: the backend decides which entries are Scry's.
    expect(cmds('secrets_list')[0]!.args).toEqual({});

    await fireEvent.click(screen.getAllByRole('button', { name: 'Delete' })[0]!);
    expect(screen.getByText('Really delete "scry/px"?')).toBeTruthy();
    // The confirming button (with text), not the trash icon of the other entry.
    await fireEvent.click(screen.getByText('Delete', { selector: 'button' }));
    await waitFor(() => expect(screen.queryByText('scry/px')).toBeNull());
    expect(cmds('secrets_delete')[0]!.args).toEqual({ target: 'scry/px' });

    await fireEvent.click(screen.getByRole('button', { name: /New entry/ }));
    await fireEvent.input(screen.getByLabelText('Name'), { target: { value: 'scry/new' } });
    await fireEvent.input(screen.getByLabelText('Secret value'), { target: { value: 's3cret' } });
    await fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(cmds('secrets_set').length).toBe(1));
    expect(cmds('secrets_set')[0]!.args).toEqual({ target: 'scry/new', value: 's3cret' });
  });

  it('shows the entries Scry needs with their state and stores a value by hand', async () => {
    let present = false;
    handlers.secrets_list = () => [];
    handlers.credentials_list = () => [
      {
        target: 'apps/server/proxmox/api-scry/TOKEN_SECRET',
        source: 'apps/server/proxmox/api-scry#TOKEN_SECRET',
        purpose: 'Proxmox VE "cluster": token secret',
        present,
      },
      {
        target: 'latinum/github/releases',
        source: 'apps/extern/github/latinum-releases-read#TOKEN',
        purpose: 'Update token (GitHub releases)',
        present: true,
      },
    ];
    handlers.credentials_set = () => {
      present = true;
      return null;
    };
    render(Secrets);
    expect(await screen.findByText('apps/server/proxmox/api-scry/TOKEN_SECRET')).toBeTruthy();
    expect(screen.getByRole('heading', { name: 'Credentials' })).toBeTruthy();
    expect(
      screen.getByText(
        'Scry needs these entries in the Windows Credential Manager. Castellan creates them from Vault when its automatic sync is on. Without Castellan you can store a value here by hand.',
      ),
    ).toBeTruthy();
    expect(screen.getByText('apps/server/proxmox/api-scry#TOKEN_SECRET')).toBeTruthy();
    expect(screen.getByText('Proxmox VE "cluster": token secret')).toBeTruthy();
    expect(screen.getByText('Missing').classList.contains('missing')).toBe(true);
    expect(screen.getByText('Present').classList.contains('present')).toBe(true);
    expect(cmds('credentials_list').length).toBe(1);

    await fireEvent.click(screen.getAllByRole('button', { name: 'Store value…' })[0]!);
    const input = screen.getByLabelText('Secret value: apps/server/proxmox/api-scry/TOKEN_SECRET') as HTMLInputElement;
    expect(input.type).toBe('password');
    await fireEvent.input(input, { target: { value: 'v4lue' } });
    await fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(cmds('credentials_set').length).toBe(1));
    expect(cmds('credentials_set')[0]!.args).toEqual({ target: 'apps/server/proxmox/api-scry/TOKEN_SECRET', value: 'v4lue' });
    // Read again after storing: both present now, and the value is shown nowhere.
    await waitFor(() => expect(screen.getAllByText('Present').length).toBe(2));
    expect(document.body.textContent).not.toContain('v4lue');
    await fireEvent.click(screen.getByRole('button', { name: /Check again/ }));
    await waitFor(() => expect(cmds('credentials_list').length).toBe(3));
  });

  it('words the area in German', async () => {
    setLanguage('de');
    handlers.secrets_list = () => [];
    handlers.credentials_list = () => [
      { target: 'latinum/github/releases', source: 'apps/extern/github/latinum-releases-read#TOKEN', purpose: 'Update-Token', present: false },
    ];
    render(Secrets);
    expect(await screen.findByText('Fehlt')).toBeTruthy();
    expect(screen.getByRole('heading', { name: 'Zugangsdaten' })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Wert speichern…' })).toBeTruthy();
    expect(screen.getByRole('button', { name: /Neu prüfen/ })).toBeTruthy();
    expect(screen.getByText(/^Diese Einträge im Windows-Tresor braucht Scry\./)).toBeTruthy();
  });

  it('shows errors', async () => {
    handlers.secrets_list = () => {
      throw 'Credential Manager unavailable';
    };
    render(Secrets);
    expect(await screen.findByText('Credential Manager unavailable')).toBeTruthy();
  });
});

// Angepasst nach der UI-Politur (Zweig ui-polish): Systeme werden über das Auswahlfeld
// „Integration hinzufügen“ angelegt; nur Typen mit Einträgen bekommen einen Abschnitt.
async function addSystem(name: string): Promise<void> {
  const list = screen.getByRole('combobox', { name: /Add an integration|Integration hinzufügen/ }) as HTMLSelectElement;
  const option = [...list.options].find((o) => o.textContent?.trim() === name);
  if (!option) throw new Error(`no option ${name}`);
  await fireEvent.change(list, { target: { value: option.value } });
}

function offered(): string[] {
  const list = screen.getByRole('combobox', { name: /Add an integration|Integration hinzufügen/ }) as HTMLSelectElement;
  return [...list.options].map((o) => o.textContent?.trim() ?? '');
}

describe('Integrations page', () => {
  const services = () => ({
    services: [
      { name: 'photos', url: 'https://photos.example.internal' },
      { name: 'git', url: 'https://git.example.internal' },
    ],
  });

  it('binds a fetched certificate to its address', async () => {
    handlers.certificate_inspect = (a) => ({
      fingerprint_sha256: a.url === 'https://photos.example.internal' ? 'AA:BB' : 'CC:DD',
      chain_length: 1,
      untrusted_reason: 'self-signed',
    });
    const { rerender } = render(Integrations, { props: { schema, value: services() } });
    await fireEvent.click(screen.getByRole('button', { name: /photos/ }));
    await fireEvent.click(screen.getByRole('button', { name: /Fetch certificate/ }));
    expect(await screen.findByText('AA:BB')).toBeTruthy();
    expect(cmds('certificate_inspect')[0]!.args).toEqual({ url: 'https://photos.example.internal' });
    // The first entry is removed elsewhere: the second one takes index 0 but shows no result of
    // the other host.
    await rerender({ schema, value: { services: [services().services[1]!] } });
    await fireEvent.click(screen.getByRole('button', { name: /git/ }));
    expect(screen.queryByText('AA:BB')).toBeNull();
  });

  it('offers every system type', () => {
    render(Integrations, { props: { schema, value: {} } });
    for (const system of [
      'Proxmox VE',
      'Proxmox Backup Server',
      'Komodo',
      'Docker',
      'Glances',
      'Kubernetes',
      'Argo CD',
      'Home Assistant',
      'OPNsense',
      'UniFi Network',
      'Synology DSM',
      'HashiCorp Vault',
      'authentik',
      'Uptime Kuma',
      'Traefik',
      'Gitea / Forgejo',
      'GitHub',
      'Twitch',
    ]) {
      expect(offered(), system).toContain(system);
    }
  });

  it('Twitch: signs in with a code confirmed on Twitch, shows the account and the found Streamlink', async () => {
    let login: string | null = null;
    let confirm: () => void = () => {};
    handlers.twitch_state = () => ({ login, streamlink: String.raw`C:\Streamlink\bin\streamlink.exe`, cavea: null, chatterino: null });
    handlers.twitch_sign_in = () => ({ user_code: 'ABCD-EFGH', verification_uri: 'https://www.twitch.tv/activate', expires_in: 1800 });
    handlers.twitch_sign_in_wait = () =>
      new Promise((done) => {
        confirm = () => {
          login = 'viewer';
          done('viewer');
        };
      });
    handlers.twitch_sign_out = () => {
      login = null;
      return true;
    };
    const saved = { twitch: [{ name: 'me', client_id: 'abc123' }] };
    render(Integrations, { props: { schema, value: structuredClone(saved), saved } });
    await fireEvent.click(screen.getByRole('button', { name: /^\s*me/ }));
    // Only what applies: no address, access mode, check interval or TLS.
    expect(screen.getByLabelText(/^Client ID/)).toBeTruthy();
    for (const key of ['url', 'mode', 'poll_interval', 'tls']) {
      expect(document.querySelector(`[id="f-TwitchConfig-${key}"]`), key).toBeNull();
    }
    expect(screen.queryByText('TLS')).toBeNull();
    // Streamlink is found, not asked for.
    expect((await screen.findAllByText(/Streamlink.bin.streamlink\.exe/)).length).toBeGreaterThan(0);

    await fireEvent.click(await screen.findByRole('button', { name: 'Sign in to Twitch' }));
    expect(await screen.findByText(/Confirm the code ABCD-EFGH on Twitch/)).toBeTruthy();
    expect(cmds('twitch_sign_in')[0]!.args).toEqual({ name: 'me' });
    confirm();
    expect(await screen.findByText('Signed in as viewer')).toBeTruthy();
    await fireEvent.click(screen.getByRole('button', { name: 'Sign out' }));
    expect(await screen.findByText('Not signed in to Twitch.')).toBeTruthy();
  });

  it('Twitch: cancelling a sign-in is no error; a Streamlink given but missing is named', async () => {
    let finish: (e: unknown) => void = () => {};
    handlers.twitch_state = () => ({ login: null, streamlink: String.raw`C:\Streamlink\bin\streamlink.exe`, cavea: null, chatterino: null });
    handlers.twitch_sign_in = () => ({ user_code: 'WXYZ', verification_uri: 'https://www.twitch.tv/activate', expires_in: 1800 });
    handlers.twitch_sign_in_wait = () =>
      new Promise((_, fail) => {
        finish = fail;
      });
    handlers.twitch_sign_in_cancel = () => {
      finish({ code: 'integration.failed', message: 'Sign-in cancelled' });
      return null;
    };
    const saved = { twitch: [{ name: 'me', client_id: 'abc123', streamlink: String.raw`D:\gone\streamlink.exe` }] };
    render(Integrations, { props: { schema, value: structuredClone(saved), saved } });
    await fireEvent.click(screen.getByRole('button', { name: /^\s*me/ }));
    expect(await screen.findByText(/Streamlink: The path given does not exist; C:.Streamlink.bin.streamlink\.exe is used/)).toBeTruthy();
    await fireEvent.click(await screen.findByRole('button', { name: 'Sign in to Twitch' }));
    await fireEvent.click(await screen.findByRole('button', { name: 'Cancel' }));
    expect(await screen.findByRole('button', { name: 'Sign in to Twitch' })).toBeTruthy();
    expect(screen.queryByText('Sign-in cancelled')).toBeNull();
  });

  it('Twitch: Enter and the chat are chosen; Chatterino is found and asked for only when chosen', async () => {
    handlers.twitch_state = () => ({
      login: 'viewer',
      streamlink: null,
      cavea: String.raw`C:\Program Files\Cavea\Cavea.exe`,
      chatterino: String.raw`C:\Users\me\AppData\Local\Programs\Chatterino\chatterino.exe`,
    });
    const saved = { twitch: [{ name: 'me', client_id: 'abc123' }] };
    render(Integrations, { props: { schema, value: structuredClone(saved), saved } });
    await fireEvent.click(screen.getByRole('button', { name: /^\s*me/ }));
    const enter = screen.getByLabelText('Enter opens') as HTMLSelectElement;
    expect([...enter.options].map((o) => o.textContent?.trim())).toEqual(['Browser', 'Streamlink', 'Cavea']);
    // Every other way to open has its own choice; unset says what applies.
    const ways: [string, string][] = [
      ['Ctrl+Enter opens', 'Second action of the list'],
      ['Shift+Enter opens', 'Third action of the list'],
      ['A click opens', 'Same as Enter'],
      ['A middle click opens', 'Nothing'],
    ];
    for (const [label, unset] of ways) {
      const way = screen.getByLabelText(label) as HTMLSelectElement;
      expect([...way.options].map((o) => o.textContent?.trim()), label).toEqual([unset, 'Browser', 'Streamlink', 'Cavea']);
    }
    // Cavea is found by itself.
    expect((await screen.findAllByText(/Cavea.Cavea\.exe/)).length).toBeGreaterThan(0);
    const chat = screen.getByLabelText('Open the chat too') as HTMLSelectElement;
    expect([...chat.options].map((o) => o.textContent?.trim())).toEqual(['None', "Twitch's chat in the browser", 'Chatterino']);
    // No chat in Chatterino: no field for its program.
    expect(document.querySelector('[id="f-TwitchConfig-chatterino"]')).toBeNull();
    await fireEvent.change(chat, { target: { value: 'chatterino' } });
    expect(document.querySelector('[id="f-TwitchConfig-chatterino"]')).toBeTruthy();
    // Found by itself, shown rather than asked for.
    expect((await screen.findAllByText(/Programs.Chatterino.chatterino\.exe/)).length).toBeGreaterThan(0);
  });

  it('Twitch: an unsaved entry asks to save before signing in', async () => {
    handlers.twitch_state = () => ({ login: null, streamlink: null, cavea: null, chatterino: null });
    render(Integrations, { props: { schema, value: {}, saved: {} } });
    await addSystem('Twitch');
    expect(screen.queryByLabelText('Address')).toBeNull();
    expect(screen.queryByRole('button', { name: 'Sign in to Twitch' })).toBeNull();
    expect(screen.getAllByText(/Save first/).length).toBeGreaterThan(0);
  });

  it('shows the fields of a new Home Assistant entry with their labels', async () => {
    setLanguage('de');
    render(Integrations, { props: { schema, value: {} } });
    await addSystem('Home Assistant');
    expect(screen.getByText('new-1')).toBeTruthy();
    for (const label of ['Adresse', 'Token', 'Domänen', 'Status-Entitäten']) {
      expect(screen.getAllByText(label).length, label).toBeGreaterThan(0);
    }
  });

  it('adds the network and services systems with their fields', async () => {
    setLanguage('de');
    let value: Record<string, unknown[]> = {};
    const { rerender } = render(Integrations, { props: { schema, value } });
    const fields: [string, string, string[]][] = [
      ['authentik', 'authentik', ['Adresse', 'Token']],
      ['Uptime Kuma', 'uptime_kuma', ['Adresse', 'Statusseiten']],
      ['Traefik', 'traefik', ['Adresse', 'Benutzer', 'Passwort', 'Entrypoints']],
      ['Gitea / Forgejo', 'gitea', ['Adresse', 'Token', 'Besitzer']],
      ['GitHub', 'github', ['API-Adresse', 'Token', 'Besitzer']],
    ];
    for (const [system, key, labels] of fields) {
      await addSystem(system);
      for (const label of labels) {
        expect(screen.getAllByText(label).length, `${system}: ${label}`).toBeGreaterThan(0);
      }
      expect(screen.getAllByText('new-1').length, key).toBeGreaterThan(0);
      value = {};
      await rerender({ schema, value });
    }
  });

  it('starts a GitHub entry without an address (github.com)', async () => {
    let changed: Record<string, unknown[]> = {};
    render(Integrations, {
      props: {
        schema,
        get value() {
          return changed;
        },
        set value(v) {
          changed = v;
        },
      },
    });
    await addSystem('GitHub');
    const entry = changed.github?.[0] as Record<string, unknown>;
    expect(entry.name).toBe('new-1');
    expect('url' in entry).toBe(false);
    await addSystem('Gitea / Forgejo');
    expect((changed.gitea?.[0] as Record<string, unknown>).url).toBe('https://');
  });

  it('removes only the list item that was clicked', async () => {
    render(Integrations, {
      props: { schema, value: { services: [{ name: 'photos', url: 'https://photos.example.internal', aliases: ['a', 'a', 'b'] }] } },
    });
    await fireEvent.click(screen.getByRole('button', { name: /photos/ }));
    expect(screen.getAllByRole('button', { name: 'Remove a' }).length).toBe(2);
    await fireEvent.click(screen.getAllByRole('button', { name: 'Remove a' })[1]!);
    expect(screen.getAllByRole('button', { name: 'Remove a' }).length).toBe(1);
    expect(screen.getByRole('button', { name: 'Remove b' })).toBeTruthy();
  });

  it('words a failed certificate check by its code', async () => {
    handlers.certificate_inspect = () => {
      throw { code: 'net.unreachable', message: 'certificate: cannot reach photos.example.internal: refused' };
    };
    setLanguage('de');
    render(Integrations, { props: { schema, value: services() } });
    await fireEvent.click(screen.getByRole('button', { name: /photos/ }));
    await fireEvent.click(screen.getByRole('button', { name: /Zertifikat abrufen/ }));
    expect(
      await screen.findByText(
        'Fehlgeschlagen: Der Server ist nicht erreichbar (certificate: cannot reach photos.example.internal: refused).',
      ),
    ).toBeTruthy();
  });

  const lab = { name: 'lab', url: 'https://pve.example.internal:8006', token_id: 'scry@pve!launcher', token_secret: 'credman:scry/px' };

  it('checks the connection of a saved entry and names its problems', async () => {
    let report: unknown = { checks: 3, worst: 'ok', problems: [] };
    handlers.integration_check = () => report;
    const { rerender } = render(Integrations, { props: { schema, value: { proxmox: [{ ...lab }] }, saved: { proxmox: [lab] } } });
    await fireEvent.click(screen.getByRole('button', { name: /lab/ }));
    await fireEvent.click(screen.getByRole('button', { name: /Check connection/ }));
    expect(await screen.findByText('Connection works · 3 checks')).toBeTruthy();
    expect(cmds('integration_check')[0]!.args).toEqual({ kind: 'proxmox', name: 'lab' });
    report = {
      checks: 4,
      worst: 'down',
      problems: [
        { title: 'pve2', health: 'down', detail: 'node offline' },
        { title: 'local-zfs (pve1)', health: 'degraded' },
      ],
    };
    await fireEvent.click(screen.getByRole('button', { name: /Check connection/ }));
    expect(await screen.findByText('Connected, 2 with problems: pve2 – node offline; local-zfs (pve1)')).toBeTruthy();
    // Edited, not saved yet: the check would ask the old configuration.
    await rerender({ schema, value: { proxmox: [{ ...lab, url: 'https://pve2.example.internal:8006' }] }, saved: { proxmox: [lab] } });
    expect(screen.getByRole('button', { name: /Check connection/ })).toBeDisabled();
    expect(screen.getByText(/Save first/)).toBeTruthy();
  });

  it('drops the result of a check that finishes after a save', async () => {
    let finish: (report: unknown) => void = () => {};
    handlers.integration_check = () => new Promise((resolve) => (finish = resolve));
    const { rerender } = render(Integrations, { props: { schema, value: { proxmox: [{ ...lab }] }, saved: { proxmox: [lab] } } });
    await fireEvent.click(screen.getByRole('button', { name: /lab/ }));
    await fireEvent.click(screen.getByRole('button', { name: /Check connection/ }));
    await waitFor(() => expect(cmds('integration_check').length).toBe(1));
    // Saved while the check runs: it asked the old configuration.
    const moved = { ...lab, url: 'https://pve2.example.internal:8006' };
    await rerender({ schema, value: { proxmox: [{ ...moved }] }, saved: { proxmox: [moved] } });
    finish({ checks: 3, worst: 'ok', problems: [] });
    await new Promise((r) => setTimeout(r, 20));
    expect(screen.queryByText('Connection works · 3 checks')).toBeNull();
    // A check of the new configuration shows its own result.
    handlers.integration_check = () => ({ checks: 5, worst: 'ok', problems: [] });
    await fireEvent.click(screen.getByRole('button', { name: /Check connection/ }));
    expect(await screen.findByText('Connection works · 5 checks')).toBeTruthy();
  });

  it('words a failed connection check by its code', async () => {
    handlers.integration_check = () => {
      throw { code: 'net.unauthorized', message: 'Proxmox lab: HTTP 401: invalid token' };
    };
    setLanguage('de');
    render(Integrations, { props: { schema, value: { proxmox: [{ ...lab }] }, saved: { proxmox: [lab] } } });
    await fireEvent.click(screen.getByRole('button', { name: /lab/ }));
    await fireEvent.click(screen.getByRole('button', { name: /Verbindung prüfen/ }));
    expect(
      await screen.findByText('Fehlgeschlagen: Die Zugangsdaten wurden abgelehnt (Proxmox lab: HTTP 401: invalid token).'),
    ).toBeTruthy();
  });

  it('shows on its card why an entry could not be set up', () => {
    setLanguage('de');
    const failure = {
      severity: 'error' as const,
      path: 'integrations.proxmox',
      line: null,
      message: 'Proxmox VE "lab" cannot be set up: invalid PEM in C:/ca.pem; the entry "lab" is skipped',
      code: 'integration-setup',
      effects: ['entry-skipped'],
      args: { kind: 'proxmox', system: 'Proxmox VE', name: 'lab', entry: 'lab', detail: 'invalid PEM in C:/ca.pem' },
    };
    render(Integrations, {
      props: {
        schema,
        value: { proxmox: [{ ...lab }, { ...lab, name: 'other' }], pbs: [{ ...lab }] },
        saved: { proxmox: [lab] },
        diagnostics: [failure],
      },
    });
    const alerts = screen.getAllByRole('alert');
    expect(alerts.length).toBe(1);
    expect(alerts[0]).toHaveTextContent(
      'Proxmox VE „lab“ lässt sich nicht einrichten: invalid PEM in C:/ca.pem; der Eintrag „lab“ wird übersprungen',
    );
  });

  it('adds and removes entries', async () => {
    render(Integrations, { props: { schema, value: { services: [] } } });
    expect(screen.getByText(/No integration set up yet/)).toBeTruthy();
    await addSystem('Web applications');
    expect(screen.getByText('new-1')).toBeTruthy();
    await fireEvent.click(screen.getByRole('button', { name: 'Remove' }));
    expect(screen.queryByText('new-1')).toBeNull();
    // Without entries the section is gone again; the list offers the type.
    expect(offered()).toContain('Web applications');
  });
});

describe('Vault page', () => {
  const saved = { url: 'https://vault.example.internal', auth: 'token', token: 'credman:scry/vault' };

  it('checks the saved configuration only', async () => {
    handlers.vault_health = () => ({ initialized: true, sealed: false, standby: false, version: '1.18.0' });
    const { rerender } = render(Vault, { props: { schema, value: { ...saved }, saved } });
    await fireEvent.click(screen.getByRole('button', { name: 'Check connection' }));
    expect(await screen.findByText('Reachable, unsealed (version 1.18.0)')).toBeTruthy();
    await rerender({ schema, value: { ...saved, url: 'https://other.example.internal' }, saved });
    expect(screen.getByRole('button', { name: 'Check connection' })).toBeDisabled();
    expect(screen.getByText(/Save first/)).toBeTruthy();
  });

  it('says which credential names Scry can store values under', async () => {
    render(Vault, { props: { schema, value: { ...saved, token: 'credman:other/vault' }, saved } });
    expect(screen.getByText('Scry can store a value only under a name that starts with "scry/".')).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Store value…' })).toBeNull();
  });

  it('takes its own token only from the Credential Manager or a variable', () => {
    render(Vault, { props: { schema, value: { ...saved }, saved } });
    const source = screen.getByRole('combobox', { name: 'Token: source' });
    const options = [...source.querySelectorAll('option')].map((o) => o.textContent);
    expect(options).toEqual(['Windows Credential Manager', 'Environment variable']);
  });

  it('keeps a new source, drops a name that does not fit it and says what is wrong', async () => {
    render(Vault, { props: { schema, value: { ...saved }, saved } });
    const source = screen.getByRole('combobox', { name: 'Token: source' }) as HTMLSelectElement;
    await fireEvent.change(source, { target: { value: 'env' } });
    expect(source.value).toBe('env');
    const name = screen.getByPlaceholderText('SCRY_NAME_TOKEN') as HTMLInputElement;
    // "scry/vault" is no variable name: it is not carried over.
    expect(name.value).toBe('');
    expect(screen.getByText(/reads the value from this Windows environment variable/)).toBeTruthy();
    await fireEvent.change(name, { target: { value: 'scry/vault' } });
    expect(await screen.findByRole('alert')).toHaveTextContent('A variable name has only letters, digits and "_"');
    await fireEvent.change(name, { target: { value: 'SCRY_VAULT_TOKEN' } });
    await waitFor(() => expect(screen.queryByRole('alert')).toBeNull());
  });

  it('reports a sealed or unreachable Vault', async () => {
    handlers.vault_health = () => ({ initialized: true, sealed: true, standby: false, version: null });
    render(Vault, { props: { schema, value: { ...saved }, saved } });
    await fireEvent.click(screen.getByRole('button', { name: 'Check connection' }));
    expect(await screen.findByText('Reachable but sealed')).toBeTruthy();
    handlers.vault_health = () => {
      throw { code: 'secret.vault-unreachable', message: 'Vault: cannot reach vault.example.internal' };
    };
    setLanguage('de');
    await fireEvent.click(await screen.findByRole('button', { name: 'Verbindung prüfen' }));
    expect(await screen.findByText('Vault ist nicht erreichbar (Vault: cannot reach vault.example.internal).')).toBeTruthy();
  });
});

describe('About page', () => {
  const snapshot = (state: 'on' | 'off' | 'disabled-by-user'): SettingsSnapshot => ({
    config: {},
    schema,
    diagnostics: [],
    revision: 'r',
    config_file: 'C:/cfg/scry.toml',
    data_dir: 'C:/data',
    log_dir: 'C:/logs',
    autostart: { state, error: null },
  });

  it('shows autostart without a second switch', async () => {
    handlers.ui_state_get = () => ({ version: '0.1.0' });
    render(About, { props: { snapshot: snapshot('on') } });
    expect(screen.getByText('On')).toBeTruthy();
    expect(screen.getByText(/Change under "General"/)).toBeTruthy();
    expect(screen.queryByRole('checkbox')).toBeNull();
    expect(await screen.findByText('0.1.0')).toBeTruthy();
  });

  it('shows the version with the build number of a test build', async () => {
    handlers.ui_state_get = () => ({ version: '0.1.0', version_label: '0.1.0 (build 27)' });
    render(About, { props: { snapshot: snapshot('on') } });
    expect(await screen.findByText('0.1.0 (build 27)')).toBeTruthy();
  });

  it('reports the result of clearing the history', async () => {
    handlers.history_clear = () => ({ close: false, refresh: false, message: 'History cleared' });
    render(About, { props: { snapshot: snapshot('disabled-by-user') } });
    expect(screen.getByText(/Disabled in Windows/)).toBeTruthy();
    await fireEvent.click(screen.getByRole('button', { name: 'Clear history' }));
    expect(await screen.findByRole('status')).toHaveTextContent('History cleared');
    handlers.history_clear = () => {
      throw 'database locked';
    };
    await fireEvent.click(screen.getByRole('button', { name: 'Clear history' }));
    await waitFor(() => expect(screen.getByRole('status')).toHaveTextContent('Failed: database locked'));
  });
});

describe('Sources page', () => {
  it('translates states and keeps overrides per provider', async () => {
    handlers.providers = () => [
      {
        info: { id: 'px', name: 'Proxmox', keyword: 'px', global: true, remote: true, mode: 'read-only', weight: 1, icon: null, audit: true },
        enabled: false,
        global: true,
        keyword: 'px',
        weight: 1,
        max_results: 50,
      },
    ];
    setLanguage('de');
    render(Providers, { props: { schema, value: {} } });
    expect(await screen.findByText('aus')).toBeTruthy();
    expect(screen.getByText('nur lesen')).toBeTruthy();
  });
});

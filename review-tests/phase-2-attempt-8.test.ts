// Reviewer-Tests Phase 2, Nachtrag (Versuch 8), Oberfläche.
//
// Gehört nach `ui/src/review/phase-2-attempt-8.test.ts` (Bericht: docs/reviews/phase-2-attempt-8.md).
// Geprüfter Stand: `c17f14d` (Quellen der Zugangsdaten, Prüfung der Namen, Grund beim
// abgelehnten Speichern, Pfade in Worten).
//
// Tests mit dem Präfix `befund_` beschreiben das erwartete Verhalten und schlagen am geprüften
// Stand fehl; sie belegen die Befunde des Berichts. Die übrigen bestehen und sichern ab.

import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { mockIPC } from '@tauri-apps/api/mocks';
import { beforeEach, describe, expect, it } from 'vitest';
import { setLanguage } from '../lib/i18n';
import SchemaForm from '../settings/SchemaForm.svelte';
import Settings from '../settings/Settings.svelte';
import Vault from '../settings/pages/Vault.svelte';
import { secretRefProblem } from '../settings/secretRef';
import { describePath } from '../settings/where';

const schema = JSON.parse(readFileSync(resolve(import.meta.dirname, '../../../schema/scry.schema.json'), 'utf8'));

beforeEach(() => {
  setLanguage('en');
  mockIPC(() => null, { shouldMockEvents: true });
});

describe('Quellen der Zugangsdaten', () => {
  it('der Vault-Zugang nimmt auch die Secret-ID von AppRole nicht aus Vault', () => {
    const value = { url: 'https://vault.example.internal', auth: 'approle', role_id: 'r', secret_id: 'credman:scry/vault-secret' };
    render(Vault, { props: { schema, value: { ...value }, saved: value } });
    const source = screen.getByRole('combobox', { name: 'Secret ID: source' });
    const options = [...source.querySelectorAll('option')].map((o) => o.getAttribute('value'));
    expect(options).toEqual(['credman', 'env']);
  });

  it('ein Integrationseintrag bietet alle drei Quellen; ein Wechsel behält nur einen passenden Namen', async () => {
    const value = { name: 'ha', url: 'https://ha.example.internal', token: 'credman:scry/ha' };
    render(SchemaForm, { props: { schema: schema.$defs.HomeAssistantConfig, type: 'HomeAssistantConfig', root: schema, value } });
    const source = screen.getByRole('combobox', { name: 'Token: source' }) as HTMLSelectElement;
    expect([...source.querySelectorAll('option')].map((o) => o.getAttribute('value'))).toEqual(['credman', 'env', 'vault']);
    // Vorher entstand hier `env:scry/ha`, das das Backend ablehnt.
    await fireEvent.change(source, { target: { value: 'env' } });
    expect(source.value).toBe('env');
    const name = screen.getByPlaceholderText('SCRY_NAME_TOKEN') as HTMLInputElement;
    expect(name.value).toBe('');
    await fireEvent.change(name, { target: { value: ' SCRY_HA_TOKEN ' } });
    expect(name.value).toBe('SCRY_HA_TOKEN');
    expect(screen.queryByRole('alert')).toBeNull();
    // Ein Variablenname passt auch als Name in der Anmeldeinformationsverwaltung.
    await fireEvent.change(source, { target: { value: 'credman' } });
    expect((screen.getByPlaceholderText('scry/name') as HTMLInputElement).value).toBe('SCRY_HA_TOKEN');
    // Ein Name ohne „#“ passt nicht zu Vault und wird nicht übernommen.
    await fireEvent.change(source, { target: { value: 'vault' } });
    expect(source.value).toBe('vault');
    expect((screen.getByPlaceholderText('kv/scry/name#token') as HTMLInputElement).value).toBe('');
  });

  it('der gemeldete Fall Ende zu Ende: Quelle „Umgebungsvariable“, Name eintragen, speichern', async () => {
    const calls: { cmd: string; args: Record<string, unknown> }[] = [];
    const snapshot = {
      config: {
        version: 1,
        general: { language: 'en', hotkey: 'Alt+Space', autostart: true, hide_on_blur: true, position: 'cursor-monitor', fullscreen: 'ignore', log_level: 'info' },
        appearance: { theme: 'system', backdrop: 'mica', width: 760, visible_results: 8, font_scale: 1, animations: true, status_line: true, preview: true },
        search: { timeout: '1500ms', remote_debounce: '120ms', max_results: 100, frecency: true, frecency_half_life: '14d', fallback: 'g' },
        actions: { confirm: 'dangerous', audit_log: true, audit_retention: '90d' },
        integrations: {},
        vault: { url: 'https://vault.example.internal', auth: 'token', token: 'credman:scry/vault' },
      },
      schema,
      diagnostics: [],
      revision: 'r1',
      config_file: 'C:/x/scry.toml',
      data_dir: 'C:/x',
      log_dir: 'C:/x/logs',
      autostart: { state: 'off', error: null },
    };
    mockIPC(
      (cmd, args) => {
        calls.push({ cmd, args: (args ?? {}) as Record<string, unknown> });
        switch (cmd) {
          case 'settings_load':
            return snapshot;
          case 'settings_save':
            return { result: 'saved', diagnostics: [] };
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
    render(Settings);
    await fireEvent.click(await screen.findByRole('button', { name: /^Vault/ }));
    const source = (await screen.findByRole('combobox', { name: 'Token: source' })) as HTMLSelectElement;
    await fireEvent.change(source, { target: { value: 'env' } });
    await fireEvent.change(screen.getByPlaceholderText('SCRY_NAME_TOKEN'), { target: { value: 'SCRY_VAULT_TOKEN' } });
    await fireEvent.click(await screen.findByRole('button', { name: 'Save' }));
    await waitFor(() => expect(calls.some((c) => c.cmd === 'settings_save')).toBe(true));
    expect(calls.find((c) => c.cmd === 'settings_save')!.args.ops).toEqual([{ path: ['vault', 'token'], value: 'env:SCRY_VAULT_TOKEN' }]);
  });

  it('die Quelle heißt „Windows Credential Manager“ und erklärt, was im Feld steht', () => {
    const value = { name: 'ha', url: 'https://ha.example.internal', token: 'credman:scry/ha' };
    render(SchemaForm, { props: { schema: schema.$defs.HomeAssistantConfig, type: 'HomeAssistantConfig', root: schema, value } });
    expect(screen.getByRole('option', { name: 'Windows Credential Manager' })).toBeTruthy();
    expect(screen.getByText(/only the name is stored here/)).toBeTruthy();
  });

  it('die Regeln stimmen mit `SecretRef::from_str` überein (gemeinsame Fälle)', () => {
    // Erwartungen aus crates/config/src/secret_ref.rs (siehe auch phase-2-attempt-8.rs).
    const cases: [Parameters<typeof secretRefProblem>[0], string, boolean][] = [
      ['credman', 'scry/a:b', true],
      ['credman', 'x'.repeat(256), true],
      ['credman', 'x'.repeat(257), false],
      ['credman', 'scry/a\tb', false],
      ['env', '_X1', true],
      ['env', 'X', true],
      ['env', '1X', false],
      ['env', 'A-B', false],
      ['env', 'ÄB', false],
      ['vault', 'kv/scry/x#token', true],
      ['vault', '/kv/scry/x/#token', true],
      ['vault', 'kv/data/scry/x#token', true],
      ['vault', 'kv/data#token', true],
      ['vault', 'kv/x#a#b', true],
      ['vault', 'kv/x#', false],
      ['vault', 'kv#token', false],
      ['vault', 'kv/./x#t', false],
    ];
    for (const [scheme, rest, ok] of cases) expect(secretRefProblem(scheme, rest) === null, `${scheme}:${rest}`).toBe(ok);
  });

  it('befund_ die Länge zählt wie im Backend in Bytes, Steuerzeichen U+0080–U+009F gelten auch', () => {
    // Das Backend lehnt beide ab (`rest.len() > 256` zählt UTF-8-Bytes, `char::is_control`).
    expect(secretRefProblem('credman', `scry/${'ä'.repeat(200)}`)).toBe('secret.problem.credman-long');
    expect(secretRefProblem('credman', 'scry/a\u0085b')).toBe('secret.problem.credman-long');
  });
});

describe('Pfade in Worten', () => {
  const config = {
    integrations: { homeassistant: [{ name: 'ha' }] },
    web: { engines: [{ name: 'Google', keyword: 'g' }] },
  };

  it('benennt die Bereiche mit eigener Seite und die Einträge', () => {
    setLanguage('de');
    expect(describePath('general.hotkey', schema, config, 'de')).toBe('Allgemein › Tastenkürzel');
    expect(describePath('appearance.width', schema, config, 'de')).toBe('Darstellung › Breite');
    expect(describePath('search.fallback', schema, config, 'de')).toBe('Suche › Ersatzsuche');
    expect(describePath('actions.audit_retention', schema, config, 'de')).toBe('Aktionen › Aufbewahrung');
    expect(describePath('ai.claude.path', schema, config, 'de')).toBe('KI › Claude Code › Programm');
    expect(describePath('vault.tls.ca_file', schema, config, 'de')).toBe('Vault › TLS › CA-Datei');
    expect(describePath('integrations.homeassistant[0].tls.ca_file', schema, config, 'de')).toBe(
      'Integrationen › Home Assistant › „ha“ › TLS › CA-Datei',
    );
  });

  it('befund_ die lokalen Quellen heißen wie auf ihrer Seite, nicht wie in der Datei', () => {
    setLanguage('de');
    for (const [path, start] of [
      ['web.engines[0].url', 'Websuche'],
      ['files.everything', 'Dateien (Everything)'],
      ['apps.extra_folders[0]', 'Anwendungen'],
      ['obsidian.vaults[0].path', 'Obsidian'],
    ] as const) {
      expect(describePath(path, schema, config, 'de'), path).toContain(start);
    }
  });

  it('befund_ englische Pfade setzen den Namen eines Eintrags in englische Anführungszeichen', () => {
    setLanguage('en');
    expect(describePath('integrations.homeassistant[0].token', schema, config, 'en')).toBe(
      'Integrations › Home Assistant › "ha" › Token',
    );
  });
});

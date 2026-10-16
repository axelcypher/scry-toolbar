import { readdirSync, readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';
import type { ProviderSummary } from '../lib/types';
import type { FormContext } from './context';
import { splitDuration, joinDuration } from './duration';
import { arrange, choicesOf, detectedOf, isIntegration, sourceChangesSystems } from './rules';
import { fieldsOf } from './schema';

const repo = resolve(import.meta.dirname, '../../..');
const schema = JSON.parse(readFileSync(resolve(repo, 'schema/scry.schema.json'), 'utf8'));
const def = (name: string) => schema.$defs[name];
const keys = (list: { key: string }[]) => list.map((f) => f.key);

function ctx(over: Partial<FormContext> = {}): FormContext {
  return {
    config: () => ({}),
    providers: () => [],
    localStatus: () => null,
    systemAccent: () => null,
    ...over,
  };
}

describe('which fields a form shows', () => {
  it('Vault: the token with token sign-in, the AppRole fields with AppRole', () => {
    const fields = fieldsOf(def('Vault'), schema);
    const token = arrange('Vault', fields, { url: 'https://vault.example.internal', auth: 'token' });
    expect(keys(token.main)).toEqual(['url', 'auth', 'token']);
    expect(keys(token.advanced)).toEqual(['namespace', 'cache_ttl', 'timeout', 'tls']);
    const approle = arrange('Vault', fields, { url: 'https://vault.example.internal', auth: 'approle', token: 'credman:scry/old' });
    expect(keys(approle.main)).toEqual(['url', 'auth', 'role_id', 'secret_id', 'approle_mount']);
    // A token left in the file has no effect with AppRole: listed so it can be removed.
    expect(keys(approle.unused)).toEqual(['token']);
  });

  it('TLS settings only for https:// addresses', () => {
    const fields = fieldsOf(def('ProxmoxConfig'), schema);
    expect(keys(arrange('ProxmoxConfig', fields, { url: 'https://pve.example.internal:8006' }).advanced)).toContain('tls');
    const plain = arrange('ProxmoxConfig', fields, { url: 'http://pve.example.internal:8006', tls: { insecure_skip_verify: true } });
    expect(keys(plain.advanced)).not.toContain('tls');
    expect(keys(plain.unused)).toEqual(['tls']);
    // GitHub without an address is github.com (https).
    expect(keys(arrange('GithubConfig', fieldsOf(def('GithubConfig'), schema), {}).advanced)).toContain('tls');
  });

  it('the access mode only where the system has actions that change something', () => {
    for (const type of ['ProxmoxConfig', 'KubernetesConfig', 'HomeAssistantConfig']) {
      expect(keys(arrange(type, fieldsOf(def(type), schema), {}).advanced), type).toContain('mode');
    }
    for (const type of ['UptimeKumaConfig', 'GlancesConfig', 'VaultServerConfig', 'ServiceConfig', 'PbsConfig']) {
      const a = arrange(type, fieldsOf(def(type), schema), { mode: 'read-only' });
      expect([...keys(a.main), ...keys(a.advanced)], type).not.toContain('mode');
      expect(keys(a.unused), type).toEqual(['mode']);
    }
  });

  it('a value equal to its default is not listed as set without effect', () => {
    const fields = fieldsOf(def('UptimeKumaConfig'), schema);
    const mode = fields.find((f) => f.key === 'mode')!;
    expect(arrange('UptimeKumaConfig', fields, { mode: mode.default }).unused).toEqual([]);
  });

  it('settings that depend on another one', () => {
    const search = fieldsOf(def('Search'), schema);
    expect(keys(arrange('Search', search, { frecency: false }).main)).not.toContain('frecency_half_life');
    expect(keys(arrange('Search', search, {}).main)).toContain('frecency_half_life');
    const actions = fieldsOf(def('Actions'), schema);
    expect(keys(arrange('Actions', actions, { audit_log: false }).main)).not.toContain('audit_retention');
    const ai = fieldsOf(def('Ai'), schema);
    expect(keys(arrange('Ai', ai, { codex: { enabled: false } }).main)).not.toContain('codex_read_files');
    const service = fieldsOf(def('ServiceConfig'), schema);
    const noHealth = arrange('ServiceConfig', service, { url: 'https://photos.example.internal', health: { enabled: false } });
    expect([...keys(noHealth.main), ...keys(noHealth.advanced)]).not.toContain('poll_interval');
  });

  it('the read-only mode of a search source only where it changes something', () => {
    expect(sourceChangesSystems('system')).toBe(true);
    expect(sourceChangesSystems('proxmox.lab')).toBe(true);
    expect(sourceChangesSystems('uptime_kuma.status')).toBe(false);
    for (const id of ['apps', 'files', 'obsidian', 'calc', 'web.g']) expect(sourceChangesSystems(id), id).toBe(false);
    const fields = fieldsOf(def('ProviderSettings'), schema);
    expect(keys(arrange('ProviderSettings', fields, {}, 'files').main)).not.toContain('mode');
    expect(keys(arrange('ProviderSettings', fields, {}, 'proxmox.lab').main)).toContain('mode');
  });

  it('the lists of integrations with actions match the modules that have actions', () => {
    // An integration has actions when its module implements `execute`; the rules must follow.
    const dir = resolve(repo, 'crates/integrations/src');
    const withActions = readdirSync(dir)
      .filter((f) => f.endsWith('.rs') && /async fn execute\(/.test(readFileSync(resolve(dir, f), 'utf8')))
      .map((f) => f.replace(/\.rs$/, ''))
      .sort();
    expect(withActions.filter((k) => !['common', 'lib'].includes(k))).toEqual(
      ['argocd', 'homeassistant', 'komodo', 'kubernetes', 'opnsense', 'proxmox', 'unifi'],
    );
    for (const k of withActions) expect(sourceChangesSystems(`${k}.x`), k).toBe(true);
    expect(isIntegration('ProxmoxConfig')).toBe(true);
    expect(isIntegration('AiTool')).toBe(false);
  });
});

describe('choices and found values', () => {
  it('the log level and Home Assistant domains come from a list; another value may be typed', () => {
    const levels = choicesOf('General', 'log_level', ctx())!;
    expect(levels.options.map((o) => o.value)).toEqual(['error', 'warn', 'info', 'debug', 'trace']);
    expect(levels.custom).toBe(true);
    expect(choicesOf('HomeAssistantConfig', 'domains', ctx())!.options.map((o) => o.value)).toContain('climate');
    expect(choicesOf('General', 'hotkey', ctx())).toBeNull();
  });

  it('the fallback offers the keywords Scry knows, from its sources and the web engines', () => {
    const c = ctx({
      providers: () => [
        {
          info: { id: 'proxmox.lab', name: 'Proxmox lab', keyword: 'px', global: false, remote: true, mode: 'full', weight: 1, icon: null },
          enabled: true,
          global: false,
          keyword: 'px',
          weight: 1,
          max_results: 20,
        } as unknown as ProviderSummary,
      ],
      config: () => ({ web: { engines: [{ name: 'DuckDuckGo', keyword: 'ddg', url: 'https://duckduckgo.com/?q={query}' }] } }),
    });
    const f = choicesOf('Search', 'fallback', c)!;
    expect(f.options).toEqual([
      { value: 'ddg', label: 'ddg – DuckDuckGo' },
      { value: 'px', label: 'px – Proxmox lab' },
    ]);
  });

  it('Everything is found by itself', () => {
    const c = ctx({
      localStatus: () => ({ everything: { running: true, program: 'C:/Everything/Everything.exe' }, obsidian: { indexing: false, vaults: [], unreachable: [] }, apps: { reading: false, count: 0 } }),
    });
    expect(detectedOf('Files', 'everything', c)).toBe('C:/Everything/Everything.exe');
    expect(detectedOf('Files', 'everything', ctx())).toBeNull();
  });
});

describe('durations', () => {
  it('split into a number and a unit, and joined again', () => {
    expect(splitDuration('1500ms')).toEqual({ n: 1500, unit: 'ms' });
    expect(splitDuration('10m')).toEqual({ n: 10, unit: 'min' });
    expect(splitDuration(' 14d ')).toEqual({ n: 14, unit: 'd' });
    expect(splitDuration('')).toBeNull();
    expect(splitDuration('soon')).toBeNull();
    expect(joinDuration(2.4, 's')).toBe('2s');
    expect(joinDuration(-3, 'min')).toBe('0min');
  });
});

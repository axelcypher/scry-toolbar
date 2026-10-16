import { readdirSync, readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';
import type { ProviderSummary } from '../lib/types';
import type { FormContext } from './context';
import { splitDuration, joinDuration } from './duration';
import { arrange, choicesOf, detectedOf, HA_DEFAULT_DOMAINS, isIntegration } from './rules';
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
    // The retention also applies with the log switched off: old entries are still removed.
    const actions = fieldsOf(def('Actions'), schema);
    expect(keys(arrange('Actions', actions, { audit_log: false }).main)).toContain('audit_retention');
    const service = fieldsOf(def('ServiceConfig'), schema);
    const noHealth = arrange('ServiceConfig', service, { url: 'https://photos.example.internal', health: { enabled: false } });
    expect([...keys(noHealth.main), ...keys(noHealth.advanced)]).not.toContain('poll_interval');
    expect([...keys(noHealth.main), ...keys(noHealth.advanced)]).not.toContain('tls');
    const health = fieldsOf(def('HealthCheck'), schema);
    expect(keys(arrange('HealthCheck', health, { enabled: false, path: '/alive' }).unused)).toEqual(['path']);
    expect(keys(arrange('HealthCheck', health, {}).main)).toEqual(['enabled', 'path', 'expect_status']);
  });

  it('the AI settings only while they can do something', () => {
    const ai = fieldsOf(def('Ai'), schema).filter((f) => !['claude', 'codex'].includes(f.key));
    expect(keys(arrange('Ai', ai, {}).main)).toEqual(['enabled', 'default_tool', 'timeout', 'working_dir', 'keep_sessions', 'codex_read_files']);
    // Off: nothing else does anything.
    expect(keys(arrange('Ai', ai, { enabled: false }).main)).toEqual(['enabled']);
    // One program off: no default to choose; Codex off: no file access to allow.
    const noCodex = arrange('Ai', ai, { codex: { enabled: false }, codex_read_files: true });
    expect(keys(noCodex.main)).not.toContain('default_tool');
    expect(keys(noCodex.unused)).toEqual(['codex_read_files']);
    expect(keys(arrange('Ai', ai, { claude: { enabled: false } }).main)).not.toContain('default_tool');
    const tool = fieldsOf(def('AiTool'), schema);
    expect(keys(arrange('AiTool', tool, { enabled: false }).main)).toEqual(['enabled']);
  });

  it('a web application has no keyword of its own', () => {
    const service = fieldsOf(def('ServiceConfig'), schema);
    const a = arrange('ServiceConfig', service, { name: 'photos', url: 'https://photos.example.internal', keyword: 'foto' });
    expect([...keys(a.main), ...keys(a.advanced)]).not.toContain('keyword');
    expect(keys(a.unused)).toEqual(['keyword']);
  });

  it('the read-only mode of a search source where the backend says it changes something', () => {
    const fields = fieldsOf(def('ProviderSettings'), schema);
    expect(keys(arrange('ProviderSettings', fields, {}, { changes: false }).main)).not.toContain('mode');
    expect(keys(arrange('ProviderSettings', fields, {}).main)).not.toContain('mode');
    expect(keys(arrange('ProviderSettings', fields, {}, { changes: true }).main)).toContain('mode');
    // Left over in the file for a source without such actions: listed so it can be removed.
    expect(keys(arrange('ProviderSettings', fields, { mode: 'read-only' }, { changes: false }).unused)).toEqual(['mode']);
  });

  it('the backend marks every source whose actions change something', () => {
    // A source with an action above "safe" must say so (`.changes(true)`), and only such a one:
    // the read-only mode hides exactly those actions (engine.rs).
    const sources = ['crates/local/src', 'crates/ai/src', 'crates/status/src', 'app/src'].flatMap((d) =>
      readdirSync(resolve(repo, d), { recursive: true, encoding: 'utf8' })
        .filter((f) => f.endsWith('.rs'))
        .map((f) => resolve(repo, d, f)),
    );
    const providers = sources.map((f) => [f, readFileSync(f, 'utf8')] as const).filter(([, t]) => t.includes('ProviderInfo::local('));
    expect(providers.length).toBeGreaterThanOrEqual(9);
    const changing = providers.filter(([, t]) => /Risk::(Change|Dangerous)/.test(t)).map(([f]) => f);
    const marked = providers.filter(([, t]) => /\.changes\(true\)/.test(t)).map(([f]) => f);
    expect(marked).toEqual(changing);
    const short = (f: string) => f.replace(/\\/g, '/').replace(/^.*\/(crates|app)\//, '$1/');
    expect(changing.map(short).sort()).toEqual(['app/src/builtin.rs', 'crates/local/src/shell.rs', 'crates/local/src/switcher.rs', 'crates/local/src/system.rs']);
  });

  it('the integrations with actions: the module, its Kind and the rules agree', () => {
    // An integration has actions that change something when its module (outside its tests)
    // offers one above "safe"; its `Kind` must then say `actions: true` (the backend flag), and
    // the rules must offer the access mode. An `execute` alone is not enough: Twitch runs
    // Streamlink through it, which changes nothing.
    const dir = resolve(repo, 'crates/integrations/src');
    const modules = readdirSync(dir).filter((f) => f.endsWith('.rs') && !['common.rs', 'lib.rs'].includes(f));
    const integrations = def('Integrations').properties as Record<string, { items: { $ref: string } }>;
    let kinds = 0;
    for (const f of modules) {
      const t = readFileSync(resolve(dir, f), 'utf8');
      const kind = /const KIND: Kind = Kind \{[\s\S]*?key: "([a-z_]+)"[\s\S]*?actions: (true|false),/.exec(t);
      if (!kind) continue;
      kinds++;
      const code = t.split('#[cfg(test)]')[0]!;
      const executes = /Risk::(Change|Dangerous)/.test(code);
      expect(kind[2] === 'true', f).toBe(executes);
      const type = integrations[kind[1]!]!.items.$ref.replace('#/$defs/', '');
      const fields = fieldsOf(def(type), schema);
      expect(keys(arrange(type, fields, {}).advanced).includes('mode'), type).toBe(executes);
    }
    expect(kinds).toBe(Object.keys(integrations).length);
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
    // A source that is switched off answers nothing: its keyword is no fallback.
    const off = ctx({ config: c.config, providers: () => c.providers().map((p) => ({ ...p, enabled: false })) });
    expect(choicesOf('Search', 'fallback', off)!.options).toEqual([{ value: 'ddg', label: 'ddg – DuckDuckGo' }]);
  });

  it("the Home Assistant domains searched while the list is empty are the backend's", () => {
    const rs = readFileSync(resolve(repo, 'crates/integrations/src/homeassistant.rs'), 'utf8');
    const list = /pub const DEFAULT_DOMAINS: &\[&str\] = &\[([\s\S]*?)\];/.exec(rs)![1]!;
    expect([...list.matchAll(/"([a-z_]+)"/g)].map((m) => m[1])).toEqual(HA_DEFAULT_DOMAINS);
    expect(choicesOf('HomeAssistantConfig', 'domains', ctx())!.defaults).toEqual(HA_DEFAULT_DOMAINS);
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

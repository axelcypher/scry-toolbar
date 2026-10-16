// Reviewer-Tests Phase 2, Nachtrag (Versuch 11), Oberfläche: Behebung der Befunde aus Versuch 10.
//
// Geprüfter Stand: a4c98f7 (Zweig ui-polish). Gehört nach ui/src/review/phase-2-attempt-11.test.ts.
// Tests mit dem Präfix `befund_` beschreiben das ERWARTETE Verhalten und schlagen mit diesem
// Stand fehl; sie belegen Befunde in docs/reviews/phase-2-attempt-11.md.

import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { fireEvent, render, screen } from '@testing-library/svelte';
import { mockIPC } from '@tauri-apps/api/mocks';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { setLanguage } from '../lib/i18n';
import type { ProviderSummary } from '../lib/types';
import type { FormContext } from '../settings/context';
import { arrange, choicesOf } from '../settings/rules';
import { fieldsOf } from '../settings/schema';
import FormHarness from '../settings/testing/FormHarness.svelte';
import Vault from '../settings/pages/Vault.svelte';

const repo = resolve(import.meta.dirname, '../../..');
const schema = JSON.parse(readFileSync(resolve(repo, 'schema/scry.schema.json'), 'utf8'));
const read = (p: string) => readFileSync(resolve(repo, p), 'utf8');
const def = (t: string) => schema.$defs[t];
const keys = (l: { key: string }[]) => l.map((f) => f.key);

function form(type: string, initial: Record<string, unknown>) {
  let value = initial;
  const r = render(FormHarness, {
    props: { schema: def(type), type, root: schema, initial, onchange: (v: Record<string, unknown>) => (value = v) },
  });
  return { value: () => value, container: r.container };
}

function ctx(over: Partial<FormContext> = {}): FormContext {
  return { config: () => ({}), providers: () => [], localStatus: () => null, systemAccent: () => null, ...over };
}

let handlers: Record<string, (args: Record<string, unknown>) => unknown>;

beforeEach(() => {
  setLanguage('en');
  handlers = {};
  mockIPC((cmd, args) => {
    const h = handlers[cmd];
    return h ? h((args ?? {}) as Record<string, unknown>) : null;
  });
});

afterEach(() => setLanguage('en'));

describe('was hält (Gegenproben)', () => {
  it('jede Quelle mit einer Aktion über „safe“ setzt das Kennzeichen (auch die Integrationen über Kind)', () => {
    // Die Integrationen geben `kind.actions` an `ProviderInfo.changes` weiter.
    expect(read('crates/integrations/src/common.rs')).toMatch(/\.changes\(kind\.actions\)/);
    // Module mit Risk::Change/Dangerous haben `actions: true`, alle anderen `false`.
    const dir = 'crates/integrations/src';
    for (const m of ['argocd', 'homeassistant', 'komodo', 'kubernetes', 'opnsense', 'proxmox', 'unifi']) {
      const t = read(`${dir}/${m}.rs`);
      expect(t, m).toMatch(/Risk::(Change|Dangerous)/);
      expect(t, m).toMatch(/actions: true,/);
    }
    for (const m of ['authentik', 'docker', 'gitea', 'github', 'glances', 'pbs', 'services', 'synology', 'traefik', 'uptime_kuma', 'vault']) {
      const t = read(`${dir}/${m}.rs`);
      expect(t, m).not.toMatch(/Risk::(Change|Dangerous)/);
      expect(t, m).toMatch(/actions: false,/);
    }
  });

  it('eine Auswahl nennt die Voreinstellung nur einmal', () => {
    form('General', {});
    const level = screen.getByLabelText('Log level') as HTMLSelectElement;
    const values = [...level.options].map((o) => o.value);
    expect(values.filter((v) => v === 'info')).toEqual([]);
    expect(level.options[0]!.textContent).toContain('info');
  });

  it('ein Wechsel der Einheit bei eigenem Wert behält die Zahl und markiert den Bereich', async () => {
    const { value } = form('Search', { timeout: '1500ms' });
    const unit = screen.getByRole('combobox', { name: 'Timeout per source: unit' }) as HTMLSelectElement;
    await fireEvent.change(unit, { target: { value: 's' } });
    expect(value().timeout).toBe('1500s');
    expect(screen.getByRole('alert').textContent).toContain('100 ms to 30 s');
  });

  it('Vault: ein abgerufenes Zertifikat lässt sich anheften', async () => {
    handlers.certificate_inspect = (a) => ({
      fingerprint_sha256: a.url === 'https://vault.example.internal' ? 'AA:BB' : 'CC:DD',
      chain_length: 1,
      untrusted_reason: 'self-signed',
    });
    const saved = { url: 'https://vault.example.internal', auth: 'token', token: 'credman:scry/vault' };
    const { container } = render(Vault, { props: { schema, value: { ...saved }, saved } });
    await fireEvent.click(screen.getByRole('button', { name: /Fetch certificate/ }));
    expect(await screen.findByText('AA:BB')).toBeTruthy();
    await fireEvent.click(screen.getByRole('button', { name: /Trust|Pin/ }));
    // Der Fingerabdruck steht im Feld der TLS-Einstellungen (unter „Erweitert“).
    const inputs = [...container.querySelectorAll('input')].map((i) => (i as HTMLInputElement).value);
    expect(inputs).toContain('AA:BB');
    // Die Prüfung der Verbindung gilt dem gespeicherten Stand: nach dem Anheften erst speichern.
    expect(screen.getByRole('button', { name: 'Check connection' })).toBeDisabled();
  });
});

describe('Befunde', () => {
  it('befund_ eine ungültige Zahl vor einer gültigen geht nicht still verloren', async () => {
    form('HealthCheck', { enabled: true });
    const input = screen.getByLabelText('Expected status codes') as HTMLInputElement;
    await fireEvent.input(input, { target: { value: 'abc 200' } });
    await fireEvent.keyDown(input, { key: 'Enter' });
    // Heute: „abc“ setzt die Meldung, „200“ löscht sie wieder; „abc“ verschwindet ohne Hinweis.
    expect(screen.queryByRole('alert')).not.toBeNull();
  });

  it('befund_ das Höchstalter der PBS-Sicherungen nennt seinen Bereich im Schema (x-range)', () => {
    // Das Backend prüft 1h–30d (crates/config/src/integrations/infra.rs), das Schema sagt es nur in
    // der Beschreibung; die Oberfläche zeigt den Bereich daher nicht und markiert nichts.
    expect(def('PbsConfig').properties.max_backup_age['x-range']).toEqual(['1h', '30d']);
  });

  it('befund_ eine ausgeschaltete Websuche wird nicht als Ersatzsuche angeboten', () => {
    const c = ctx({
      providers: () => [
        {
          info: { id: 'web.ddg', name: 'DuckDuckGo', keyword: 'ddg', global: false, remote: false, mode: 'full', weight: 1, icon: null, audit: true, changes: false },
          enabled: false,
          global: false,
          keyword: 'ddg',
          weight: 1,
          max_results: 20,
        } as unknown as ProviderSummary,
      ],
      config: () => ({ web: { engines: [{ name: 'DuckDuckGo', keyword: 'ddg', url: 'https://duckduckgo.com/?q={query}' }] } }),
    });
    // Die Engine nimmt nur eingeschaltete Quellen als Ersatz (engine.rs:848); die Liste fügt die
    // Websuchen aus der Datei aber ohne Blick auf `enabled` hinzu.
    expect(choicesOf('Search', 'fallback', c)!.options.map((o) => o.value)).not.toContain('ddg');
  });

  it('befund_ die Voreinstellung eines Typs (Prüfintervall) ist zu sehen, nicht nur „Voreinstellung des Systems“', () => {
    form('UptimeKumaConfig', { name: 'status', url: 'https://status.example.internal', status_pages: ['homelab'] });
    const interval = screen.getByLabelText('Check interval') as HTMLInputElement;
    // Das Backend kennt sie (Kind.poll, Kind.timeout in crates/integrations/src/*.rs).
    expect(interval.placeholder).not.toBe('');
  });
});

describe('Regeln (Gegenproben)', () => {
  it('der Zugriffsmodus einer Quelle folgt nur dem Kennzeichen des Backends', () => {
    const f = fieldsOf(def('ProviderSettings'), schema);
    expect(keys(arrange('ProviderSettings', f, { mode: 'read-only' }, { changes: true }).main)).toContain('mode');
    expect(keys(arrange('ProviderSettings', f, { mode: 'read-only' }, { changes: false }).unused)).toEqual(['mode']);
  });
});

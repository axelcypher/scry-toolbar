// Reviewer-Tests Phase 2, Nachtrag (Versuch 10), Oberfläche: Politur des Einstellungsfensters.
//
// Übernommen aus review-tests/phase-2-attempt-10.test.ts (Bericht: docs/reviews/phase-2-attempt-10.md).
// Geprüfter Stand: 36714ea (Zweig ui-polish). Die Tests zu den Befunden (vorher mit dem Präfix
// `befund_`) bestehen nach der Behebung.
//
// Angepasst nach der Behebung von P2v10-M1: `sourceChangesSystems` gibt es nicht mehr. Ob eine
// Quelle ändernde Aktionen hat, sagt das Backend (`ProviderInfo.changes`); der Test prüft, dass
// Fensterwechsler und Scry-Befehle das Kennzeichen setzen und die Regel ihm folgt.

import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { fireEvent, render, screen } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import { setLanguage } from '../lib/i18n';
import { joinDuration, UNITS } from '../settings/duration';
import { arrange } from '../settings/rules';
import { fieldsOf } from '../settings/schema';
import { secretSchemes } from '../settings/secretRef';
import FormHarness from '../settings/testing/FormHarness.svelte';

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

afterEach(() => setLanguage('en'));

describe('was hält (Gegenproben)', () => {
  it('Vault nennt sich nicht als Quelle des eigenen Zugangs', () => {
    expect(secretSchemes('Vault')).not.toContain('vault');
    expect(secretSchemes('ProxmoxConfig')).toContain('vault');
  });

  it('Schalter und Auswahlfelder werden nicht als ungültig markiert', () => {
    for (const type of ['General', 'Search', 'Actions', 'Appearance']) {
      const { container } = form(type, {});
      expect(container.querySelectorAll('.field-invalid').length, type).toBe(0);
    }
  });

  it('jede Einheit der Oberfläche versteht das Backend', () => {
    const rs = read('crates/config/src/duration.rs');
    const arms = [...rs.matchAll(/"([a-z]+)"(?:\s*\|\s*"([a-z]+)")?\s*=>/g)].flatMap((m) => [m[1], m[2]]).filter(Boolean);
    for (const u of UNITS) expect(arms, u).toContain(joinDuration(5, u).replace(/^\d+/, ''));
  });

  it('Auswahllisten sind in beiden Schemata deckend (Felder seit Latinum Glas durchscheinend)', () => {
    const css = read('ui/src/styles/base.css');
    // Latinum Glas: fields are a translucent white step; the dropdown list stays opaque.
    const fields = [...css.matchAll(/--field-solid:\s*([^;]+);/g)].map((m) => m[1]!.trim());
    expect(fields.length).toBeGreaterThanOrEqual(2);
    for (const v of fields) expect(v, v).toMatch(/^#[0-9a-f]{6}$/i);
    const settings = read('ui/src/settings/settings.css');
    expect(settings).toMatch(/select option\s*\{[^}]*background-color:\s*var\(--field-solid\)/);
  });

  it('Integrationen ohne Aktionen zeigen keinen Zugriffsmodus', () => {
    const f = fieldsOf(def('UptimeKumaConfig'), schema);
    const a = arrange('UptimeKumaConfig', f, { name: 'x', url: 'https://a' });
    expect([...keys(a.main), ...keys(a.advanced)]).not.toContain('mode');
  });
});

describe('Befunde', () => {
  it('Fensterwechsler und Scry-Befehle haben ändernde Aktionen: ihr Nur-Lesen-Modus wirkt', () => {
    // crates/local/src/switcher.rs: "window.close" mit Risk::Change; app/src/builtin.rs: "clear-history",
    // "quit" mit Risk::Change. engine.rs blendet im Nur-Lesen-Modus jede Aktion außer Risk::Safe aus.
    expect(read('crates/local/src/switcher.rs')).toMatch(/Risk::Change/);
    expect(read('app/src/builtin.rs')).toMatch(/Risk::Change/);
    expect(read('crates/local/src/switcher.rs')).toMatch(/\.changes\(true\)/);
    expect(read('app/src/builtin.rs')).toMatch(/\.changes\(true\)/);
    const f = fieldsOf(def('ProviderSettings'), schema);
    const a = arrange('ProviderSettings', f, { mode: 'read-only' }, { changes: true });
    expect(keys(a.unused)).not.toContain('mode');
  });

  it('die Aufbewahrung des Audit-Logs wirkt auch bei ausgeschaltetem Log', () => {
    // Engine::maintain kürzt die Tabelle audit nach audit_retention, ohne auf audit_log zu sehen.
    expect(read('crates/core/src/engine.rs')).toMatch(/pub fn maintain\(&self\) \{\s*let retention = self\.inner\.config\.read\(\)\.audit_retention;/);
    const f = fieldsOf(def('Actions'), schema);
    const a = arrange('Actions', f, { audit_log: false, audit_retention: '3650d' });
    expect(keys(a.unused)).not.toContain('audit_retention');
  });

  it('das Keyword eines Eintrags der Webanwendungen wird nicht angeboten (es wirkt nicht)', () => {
    // crates/integrations/src/services.rs: alle Einträge bilden eine Quelle mit KIND.keyword "web".
    expect(read('crates/integrations/src/services.rs')).not.toMatch(/\.keyword\.as_deref\(\)|common\(\)\.keyword/);
    const f = fieldsOf(def('ServiceConfig'), schema);
    const a = arrange('ServiceConfig', f, { name: 'x', url: 'https://a' });
    expect([...keys(a.main), ...keys(a.advanced)]).not.toContain('keyword');
  });

  it('erwartete Statuscodes werden als Zahlen gespeichert', async () => {
    const { value } = form('HealthCheck', { enabled: true });
    const input = screen.getByLabelText('Expected status codes') as HTMLInputElement;
    await fireEvent.input(input, { target: { value: '200' } });
    await fireEvent.keyDown(input, { key: 'Enter' });
    // Das Backend erwartet Vec<u16>; ["200"] lehnt es ab (Rust-Gegenprobe im .rs).
    expect(value().expect_status).toEqual([200]);
  });

  it('eine andere Einheit bei leerem Feld erfindet keinen Wert', async () => {
    const { value } = form('Search', {});
    const unit = screen.getByRole('combobox', { name: 'Timeout per source: unit' }) as HTMLSelectElement;
    await fireEvent.change(unit, { target: { value: 's' } });
    // Heute: "1500s" (25 min, außerhalb von 100ms–30s) – die Zahl der Voreinstellung mit der neuen Einheit.
    expect(value().timeout ?? null).not.toBe('1500s');
  });

  it('Pfad und Statuscodes der Prüfung erscheinen nur, solange die Prüfung läuft', () => {
    const f = fieldsOf(def('HealthCheck'), schema);
    const a = arrange('HealthCheck', f, { enabled: false, path: '/alive' });
    expect(keys(a.main)).not.toContain('path');
    expect(keys(a.unused)).toContain('path');
  });

  it('TLS einer Webanwendung erscheint nur, solange ihre Prüfung läuft', () => {
    // rules.ts:74 antwortet für alle Integrationen vor der Regel für ServiceConfig (rules.ts:81-83).
    const f = fieldsOf(def('ServiceConfig'), schema);
    const a = arrange('ServiceConfig', f, { name: 'x', url: 'https://a', health: { enabled: false } });
    expect(keys(a.advanced)).not.toContain('poll_interval');
    expect(keys(a.advanced)).not.toContain('tls');
  });
});

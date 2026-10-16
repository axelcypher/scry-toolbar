import { readdirSync, readFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { afterEach, describe, expect, it } from 'vitest';
import { setLanguage } from '../lib/i18n';
import type { Diagnostic } from '../lib/types';
import { commandErrorText, commandErrorTexts, diagnosticText, diagnosticTexts, effectTexts } from './messages';

const repo = resolve(import.meta.dirname, '../../..');

function rustFiles(dir: string): string[] {
  return readdirSync(dir, { withFileTypes: true }).flatMap((e) =>
    e.isDirectory() ? rustFiles(join(dir, e.name)) : e.name.endsWith('.rs') ? [join(dir, e.name)] : [],
  );
}

const read = (path: string) => readFileSync(resolve(repo, path), 'utf8');
const all = (text: string, re: RegExp) => [...text.matchAll(re)].map((m) => m[1]!);
const kebab = (name: string) => name.replace(/([a-z])([A-Z])/g, '$1-$2').toLowerCase();
/** Variant names of `pub enum <name> { … }` in `text`. */
const variants = (text: string, name: string) => {
  const body = text.slice(text.indexOf(`pub enum ${name} {`)).split('\n}')[0]!;
  return all(body, /^\s{4}([A-Z]\w*),$/gm);
};

const diagnostic = (d: Partial<Diagnostic>): Diagnostic => ({
  severity: 'error',
  path: 'general.hotkey',
  line: 1,
  message: 'english text',
  ...d,
});

afterEach(() => setLanguage('en'));

describe('diagnostics', () => {
  it('are worded in German from their code, values and effects', () => {
    setLanguage('de');
    const d = diagnostic({
      message: 'unknown value `purple`, expected one of `system`, `dark`; the whole section uses its defaults',
      code: 'unknown-value',
      effects: ['section-defaults'],
      args: { value: 'purple', expected: '`system`, `dark`' },
    });
    expect(diagnosticText(d)).toBe(
      'Unbekannter Wert `purple`, erwartet: `system`, `dark`; der ganze Abschnitt verwendet seine Voreinstellungen',
    );
    const entry = diagnostic({ code: 'missing-key', effects: ['entry-skipped'], args: { key: 'name', entry: '?' } });
    expect(diagnosticText(entry)).toBe('Der Pflichtschlüssel `name` fehlt; der Eintrag „?“ wird übersprungen');
    expect(diagnosticText(diagnostic({ code: 'out-of-range', args: { value: '100', min: '480', max: '1600', used: '480' } }))).toBe(
      '100 liegt außerhalb von 480–1600; verwendet wird 480',
    );
    expect(diagnosticText(diagnostic({ code: 'plaintext-secret' }))).toContain('Windows-Anmeldeinformationsverwaltung');
  });

  it('keep the English text when a translation is missing', () => {
    setLanguage('de');
    // No code, an unknown code, a missing value or an unknown effect.
    expect(diagnosticText(diagnostic({}))).toBe('english text');
    expect(diagnosticText(diagnostic({ code: 'brand-new' }))).toBe('english text');
    expect(diagnosticText(diagnostic({ code: 'missing-key', args: {} }))).toBe('english text');
    expect(diagnosticText(diagnostic({ code: 'confirm-never', effects: ['brand-new'] }))).toBe('english text');
  });

  it('are the backend text in English', () => {
    setLanguage('en');
    expect(diagnosticText(diagnostic({ code: 'confirm-never' }))).toBe('english text');
  });

  it('have a German text for every code of scry-config and the integrations', () => {
    const sources = ['crates/config/src', 'crates/integrations/src'].flatMap((dir) =>
      rustFiles(resolve(repo, dir)).map((f) => readFileSync(f, 'utf8')),
    );
    const codes = new Set(sources.flatMap((s) => all(s, /(?:coded\(\s*|code: Some\()"([a-z-]+)"/g)));
    expect(codes.size).toBeGreaterThan(30);
    expect(codes).toContain('integration-setup');
    expect([...codes].filter((c) => !(c in diagnosticTexts))).toEqual([]);
    const load = read('crates/config/src/load.rs');
    const effectImpl = load.slice(load.indexOf("impl Effect<'_> {"), load.indexOf('fn text(self)'));
    const effects = all(effectImpl, /=> "([a-z-]+)"/g);
    expect(effects.length).toBe(6);
    expect(effects.filter((e) => !(e in effectTexts))).toEqual([]);
  });
});

describe('errors of the settings commands', () => {
  it('are worded by code with the English text as detail', () => {
    setLanguage('de');
    expect(commandErrorText({ code: 'foreign-credential', message: 'only entries starting with scry/ …' })).toBe(
      'Hier lassen sich nur Einträge ändern, deren Name mit „scry/“ beginnt.',
    );
    expect(commandErrorText({ code: 'net.timeout', message: 'certificate: no answer from h within the time limit' })).toBe(
      'Der Server hat nicht rechtzeitig geantwortet (certificate: no answer from h within the time limit).',
    );
    expect(commandErrorText({ code: 'read', message: 'cannot read C:/x: denied' })).toBe(
      'Die Konfigurationsdatei kann nicht gelesen werden (cannot read C:/x: denied).',
    );
    expect(commandErrorText({ code: 'brand-new', message: 'english' })).toBe('english');
    setLanguage('en');
    expect(commandErrorText({ code: 'https-only', message: 'only https:// addresses have a certificate' })).toBe(
      'only https:// addresses have a certificate',
    );
  });

  it('show anything else as text', () => {
    setLanguage('de');
    expect(commandErrorText('database locked')).toBe('database locked');
    expect(commandErrorText({ error: 'x' })).toBe('[object Object]');
  });

  it('have a German text for every code the backend sends', () => {
    const app = ['app/src/commands.rs', 'app/src/errors.rs'].map(read).join('\n');
    const own = all(app, /CommandError::new\(\s*"([a-z-]+)"/g);
    expect(own.length).toBeGreaterThan(4);
    const secret = all(read('crates/secrets/src/error.rs'), /=> "([a-z-]+)",/g).map((c) => `secret.${c}`);
    const net = variants(read('crates/net/src/error.rs'), 'ErrorKind').map((v) => `net.${kebab(v)}`);
    const platform = variants(read('crates/core/src/platform.rs'), 'PlatformErrorKind').map((v) => `platform.${kebab(v)}`);
    const integration = variants(read('crates/core/src/provider.rs'), 'ProviderErrorKind').map((v) => `integration.${kebab(v)}`);
    expect(secret.length).toBe(12);
    expect(net.length).toBe(11);
    expect(platform.length).toBe(5);
    expect(integration.length).toBe(6);
    expect(own).toContain('integration-unknown');
    const codes = [...own, 'read', 'failed', ...secret, ...net, ...platform, ...integration];
    expect(codes.filter((c) => !(c in commandErrorTexts))).toEqual([]);
  });
});

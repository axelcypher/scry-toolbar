import { beforeEach, describe, expect, it } from 'vitest';
import { setLanguage } from '../lib/i18n';
import { backendCodes } from './testing/backendCodes';
import { installedVersion, offerOf, problemText, problemTexts, withOffer } from './updates';

beforeEach(() => setLanguage('de'));

describe('updates', () => {
  it('shows the build number of the running Scry next to its version', () => {
    expect(installedVersion('0.2.0', { version: '0.2.0', version_label: '0.2.0 (build 27)' })).toBe('0.2.0 (build 27)');
    // A local build has no number; without the state the updater's version stands alone.
    expect(installedVersion('0.2.0', { version: '0.2.0', version_label: '0.2.0' })).toBe('0.2.0');
    expect(installedVersion('0.2.0', null)).toBe('0.2.0');
    // The label belongs to the running version only.
    expect(installedVersion('0.3.0', { version: '0.2.0', version_label: '0.2.0 (build 27)' })).toBe('0.3.0');
  });


  it('words the token problems as agreed', () => {
    expect(problemText({ code: 'repo-private', message: 'x', args: { target: 'latinum/github/releases' } })).toBe(
      'Das Repository ist privat: Token in der Anmeldeinformationsverwaltung unter latinum/github/releases hinterlegen.',
    );
    expect(problemText({ code: 'token-no-access', message: 'x', args: { repository: 'axelcypher/scry-toolbar' } })).toBe(
      'Token hat keinen Zugriff auf axelcypher/scry-toolbar.',
    );
    expect(problemText({ code: 'token-invalid', message: 'x', args: { target: 't' } })).toMatch(/^Token ungültig oder abgelaufen/);
    expect(problemText({ code: 'rate-limited', message: 'x', args: { status: '429' } })).toMatch(/Limit/);
  });

  it('falls back to the English text without a translation or a value', () => {
    expect(problemText({ code: 'something-new', message: 'new problem' })).toBe('new problem');
    expect(problemText({ code: 'download-failed', message: 'English', args: { file: 'f' } })).toBe('English');
    setLanguage('en');
    expect(problemText({ code: 'repo-private', message: 'English', args: { target: 't' } })).toBe('English');
  });

  it('knows every code of the updater', () => {
    const codes = backendCodes();
    // The search finds the codes (a sample of each source file).
    for (const code of ['network', 'too-large', 'token-unreadable', 'installer-failed', 'unsupported', 'not-running']) {
      expect(codes, code).toContain(code);
    }
    for (const code of codes) expect(problemTexts[code], code).toBeTruthy();
  });

  it('maps the quick choice to the section and back', () => {
    const update = { enabled: true, channel: 'stable', interval_hours: 12 };
    expect(offerOf(update)).toBe('releases');
    expect(withOffer(update, 'off')).toEqual({ enabled: false, channel: 'stable', interval_hours: 12 });
    expect(offerOf(withOffer(update, 'off'))).toBe('off');
    expect(withOffer(update, 'prereleases')).toEqual({ enabled: true, channel: 'prerelease', interval_hours: 12 });
    expect(offerOf({})).toBe('releases');
  });
});

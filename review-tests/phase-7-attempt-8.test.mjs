// Reviewer-Tests, Phase 7, Versuch 8 (Nachtrag PR #24: Signieren mit dem Latinum-Zertifikat).
// Lauf: node --test review-tests/phase-7-attempt-8.test.mjs
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { X509Certificate, createHash } from 'node:crypto';
import { fileURLToPath } from 'node:url';
import { join } from 'node:path';

const root = fileURLToPath(new URL('..', import.meta.url));
const read = (p) => readFileSync(join(root, p), 'utf8');
const der = readFileSync(join(root, 'packaging/latinum-codesign.cer'));
const thumbprint = createHash('sha1').update(der).digest('hex').toUpperCase();

test('Fingerabdruck der .cer steht in installation.md (beide Stellen) und releasing.md', () => {
  assert.equal(thumbprint, 'ACBC5CA496DA5A78048D7257EFC973874D5233E3');
  const installation = read('docs/installation.md');
  assert.equal(installation.split(thumbprint).length - 1, 2);
  assert.ok(read('docs/releasing.md').includes(thumbprint));
});

test('Zertifikat: CN=Latinum, selbst ausgestellt, RSA 3072, Code Signing, gültig bis 2036-11-29', () => {
  const cert = new X509Certificate(der);
  assert.equal(cert.subject, 'CN=Latinum');
  assert.equal(cert.issuer, 'CN=Latinum');
  assert.equal(cert.publicKey.asymmetricKeyDetails.modulusLength, 3072);
  assert.deepEqual(cert.keyUsage, ['1.3.6.1.5.5.7.3.3']);
  assert.equal(cert.ca, false);
  assert.equal(new Date(cert.validTo).toISOString().slice(0, 10), '2036-11-29');
  assert.equal(new Date(cert.validFrom).toISOString().slice(0, 10), '2026-12-02');
  assert.ok(read('docs/releasing.md').includes('valid until 2036-11-29'));
});

test('sign.ps1 ist reines ASCII (Windows PowerShell 5.1 liest Dateien ohne BOM als ANSI)', () => {
  const bytes = readFileSync(join(root, 'packaging/sign.ps1'));
  assert.ok(bytes.every((b) => b < 0x80));
});

test('Workflows lesen nur noch die LATINUM-Secrets; Release verlangt sie beim Veröffentlichen', () => {
  for (const wf of ['release.yml', 'testbuild.yml']) {
    const text = read(`.github/workflows/${wf}`);
    assert.ok(text.includes('secrets.LATINUM_SIGN_PFX_BASE64'), wf);
    assert.ok(text.includes('secrets.LATINUM_SIGN_PASSWORD'), wf);
    assert.ok(!/secrets\.SCRY_SIGN/.test(text), wf);
  }
  const release = read('.github/workflows/release.yml');
  assert.match(release, /PUBLISH: \$\{\{ needs\.plan\.outputs\.publish \}\}/);
  assert.match(release, /-and \$env:PUBLISH -eq 'true'\) \{\s*throw/);
});

test('sign.ps1 prüft die Doku vor dem Ausstieg ohne Zertifikat und nimmt nur den Fingerabdruck der .cer an', () => {
  const sign = read('packaging/sign.ps1');
  assert.ok(sign.indexOf("'latinum-codesign.cer'") < sign.indexOf('if (-not $env:SCRY_SIGN_PFX)'));
  assert.ok(sign.indexOf('Select-String') < sign.indexOf('if (-not $env:SCRY_SIGN_PFX)'));
  assert.match(sign, /SignerCertificate\.Thumbprint -ne \$expectedThumbprint/);
  assert.ok(!sign.includes('& $signtool verify'));
  assert.ok(sign.includes('& $signtool @arguments'));
});

// Beleg für P7v8-N1: Eine Doku-Datei sagt noch, Releases seien nicht signiert.
test('befund_P7v8_N1: keine Doku sagt mehr „Releases are not signed yet“', () => {
  const stale = readdirSync(join(root, 'docs'))
    .filter((f) => f.endsWith('.md'))
    .filter((f) => /not signed yet/i.test(read(`docs/${f}`)));
  assert.deepEqual(stale, []);
});

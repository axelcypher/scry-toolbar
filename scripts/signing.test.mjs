// The public part of the Latinum code signing certificate, the documentation and the workflows
// agree (adopted from review-tests/phase-7-attempt-8.test.mjs, finding P7v8-N4), so a mismatch
// fails the pull request instead of the first signed build after the merge. Nothing here names
// the thumbprint or the dates: a renewed certificate only needs the new .cer and the docs.
// Run: node --test scripts/signing.test.mjs
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { X509Certificate, createHash } from 'node:crypto';
import { fileURLToPath } from 'node:url';
import { join } from 'node:path';

const root = fileURLToPath(new URL('..', import.meta.url));
const read = (path) => readFileSync(join(root, path), 'utf8');
const der = readFileSync(join(root, 'packaging/latinum-codesign.cer'));
// Windows shows the SHA-1 of the DER encoding as the thumbprint.
const thumbprint = createHash('sha1').update(der).digest('hex').toUpperCase();

test('the .cer is the Latinum code signing certificate, without CA rights', () => {
  const cert = new X509Certificate(der);
  assert.equal(cert.subject, 'CN=Latinum');
  assert.deepEqual(cert.keyUsage, ['1.3.6.1.5.5.7.3.3']);
  assert.equal(cert.ca, false);
});

test('installation.md and releasing.md name its thumbprint and no other one', () => {
  for (const doc of ['docs/installation.md', 'docs/releasing.md']) {
    const text = read(doc);
    assert.ok(text.includes(thumbprint), `${doc} does not name ${thumbprint}`);
    const others = (text.match(/\b[0-9A-F]{40}\b/g) ?? []).filter((t) => t !== thumbprint);
    assert.deepEqual(others, [], `${doc} names another thumbprint`);
  }
});

test('sign.ps1 is plain ASCII (Windows PowerShell 5.1 reads a file without BOM as ANSI)', () => {
  const bytes = readFileSync(join(root, 'packaging/sign.ps1'));
  assert.ok(bytes.every((b) => b < 0x80));
});

test('sign.ps1 accepts only the thumbprint of the .cer and only an intact signature', () => {
  const sign = read('packaging/sign.ps1');
  assert.match(sign, /Join-Path \$PSScriptRoot 'latinum-codesign\.cer'/);
  assert.match(sign, /SignerCertificate\.Thumbprint -ne \$expectedThumbprint/);
  assert.match(sign, /@\('Valid', 'UnknownError'\) -notcontains/);
});

test('the workflows read the Latinum secrets, and a published release requires them', () => {
  for (const wf of ['release.yml', 'testbuild.yml']) {
    const text = read(`.github/workflows/${wf}`);
    assert.ok(text.includes('secrets.LATINUM_SIGN_PFX_BASE64'), wf);
    assert.ok(text.includes('secrets.LATINUM_SIGN_PASSWORD'), wf);
    assert.ok(!/secrets\.SCRY_SIGN/.test(text), wf);
  }
  assert.match(read('.github/workflows/release.yml'), /-and \$env:PUBLISH -eq 'true'\) \{\s*throw/);
});

test('only dev (test builds) and main or a published release get the signing secrets', () => {
  const guards = {
    'testbuild.yml': "github.ref == 'refs/heads/dev'",
    'release.yml': "(github.ref == 'refs/heads/main' || needs.plan.outputs.publish == 'true')",
  };
  for (const [wf, guard] of Object.entries(guards)) {
    const lines = read(`.github/workflows/${wf}`)
      .split(/\r?\n/)
      .filter((line) => line.includes('secrets.LATINUM_SIGN_'));
    assert.equal(lines.length, 2, wf);
    for (const line of lines) {
      assert.match(line, /^ +[A-Z0-9_]+: \$\{\{ .* && secrets\.LATINUM_SIGN_(PFX_BASE64|PASSWORD) \|\| '' \}\}$/, wf);
      assert.ok(line.includes(`\${{ ${guard} && secrets.`), `${wf}: ${line.trim()}`);
    }
  }
  // No other workflow reads them; GitHub reads secret names without regard to case, and
  // secrets['…'] and toJSON(secrets) read them too.
  const readers = readdirSync(join(root, '.github/workflows'))
    .filter((f) => /\.ya?ml$/.test(f) && !(f in guards))
    .filter((f) => /secrets(\.|\[['"])LATINUM_SIGN_|toJSON\(secrets\)/i.test(read(`.github/workflows/${f}`)));
  assert.deepEqual(readers, []);
});

test('no document still says that releases are not signed', () => {
  const stale = readdirSync(join(root, 'docs'))
    .filter((f) => f.endsWith('.md'))
    .filter((f) => /not signed yet/i.test(read(`docs/${f}`)));
  assert.deepEqual(stale, []);
});

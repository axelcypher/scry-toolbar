// Tests of scripts/release-check.mjs: node --test scripts/release-check.test.mjs

import assert from 'node:assert/strict';
import { test } from 'node:test';
import {
  buildCommit,
  cargoVersion,
  checkBuildNumber,
  commonVersion,
  compareVersions,
  greatestTag,
  hasChangelogSection,
  parseVersion,
  planRelease,
  readVersions,
  releaseProblems,
} from './release-check.mjs';

const same = (v) => ({ 'Cargo.toml': v, 'app/tauri.conf.json': v, 'ui/package.json': v });

test('SemVer versions without build metadata', () => {
  assert.deepEqual(parseVersion('0.2.0'), { core: [0, 2, 0], pre: [] });
  assert.deepEqual(parseVersion('0.2.0-rc.1'), { core: [0, 2, 0], pre: ['rc', '1'] });
  for (const bad of ['', '0.2', '0.2.0.1', 'v0.2.0', '01.2.0', '0.2.0-', '0.2.0+build.5', '0.2.0-rc.01']) {
    assert.equal(parseVersion(bad), null, bad);
  }
});

test('SemVer precedence, prereleases included', () => {
  const ordered = ['0.1.0', '0.2.0-alpha', '0.2.0-alpha.1', '0.2.0-beta', '0.2.0-rc.1', '0.2.0-rc.2', '0.2.0-rc.10', '0.2.0', '0.2.1', '0.10.0', '1.0.0'];
  for (let i = 0; i + 1 < ordered.length; i++) {
    assert.ok(compareVersions(ordered[i], ordered[i + 1]) < 0, `${ordered[i]} < ${ordered[i + 1]}`);
    assert.ok(compareVersions(ordered[i + 1], ordered[i]) > 0, `${ordered[i + 1]} > ${ordered[i]}`);
  }
  assert.equal(compareVersions('0.2.0-rc.1', '0.2.0-rc.1'), 0);
  assert.equal(greatestTag(['v0.2.0-rc.1', 'v0.10.0', 'v0.9.0', 'nightly', 'v1.0']), 'v0.10.0');
  assert.equal(greatestTag(['nightly']), null);
});

test('the three version places', () => {
  assert.equal(cargoVersion('[package]\nversion = "9.9.9"\n[workspace.package]\nversion = "0.2.0"\nedition = "2024"\n'), '0.2.0');
  assert.equal(cargoVersion('[workspace]\nmembers = []\n'), null);
  const versions = readVersions(new URL('..', import.meta.url).pathname);
  assert.equal(commonVersion(versions), versions['Cargo.toml'], 'the repository keeps the three versions equal');
  assert.throws(() => commonVersion({ ...same('0.2.0'), 'ui/package.json': '0.1.0' }), /differ/);
  assert.throws(() => commonVersion(same('0.2')), /SemVer/);
});

test('a changelog section for the version', () => {
  const log = '# Changelog\n\n## Unreleased\n\n## [0.2.0] - 2026-12-01\n\n## [0.1.0]\n';
  assert.ok(hasChangelogSection(log, '0.2.0'));
  assert.ok(hasChangelogSection(log, '0.1.0'));
  assert.ok(!hasChangelogSection(log, '0.2.1'));
  assert.ok(!hasChangelogSection('## [0.2.0-rc.1]\n', '0.2.0'));
});

test('the release check of a pull request into main', () => {
  const ok = { head: 'dev', versions: same('0.2.0'), tags: ['v0.1.0'], changelog: '## [0.2.0]\n' };
  assert.deepEqual(releaseProblems(ok), []);
  assert.deepEqual(releaseProblems({ ...ok, tags: [] }), [], 'the first release');
  assert.match(releaseProblems({ ...ok, head: 'feature/x' }).join('\n'), /from dev/);
  assert.match(releaseProblems({ ...ok, tags: ['v0.1.0', 'v0.2.0'] }).join('\n'), /exists already/);
  assert.match(releaseProblems({ ...ok, tags: ['v0.3.0'] }).join('\n'), /not greater/);
  assert.match(releaseProblems({ ...ok, versions: same('0.2.0-rc.1'), tags: ['v0.2.0'], changelog: '## [0.2.0-rc.1]\n' }).join('\n'), /not greater/);
  assert.match(releaseProblems({ ...ok, changelog: '## Unreleased\n' }).join('\n'), /no section/);
  assert.match(releaseProblems({ ...ok, versions: { ...same('0.2.0'), 'app/tauri.conf.json': '0.1.0' } }).join('\n'), /differ/);
});

test('the build number: HEAD^2 for the merge commit of a release, else HEAD', () => {
  assert.equal(buildCommit(2, true), 'HEAD^2');
  assert.equal(buildCommit(1, true), 'HEAD');
  assert.equal(buildCommit(2, false), 'HEAD', 'a test build counts its own commit');
  assert.equal(checkBuildNumber(65535), 65535);
  assert.throws(() => checkBuildNumber(65536), /1-65535/);
  assert.throws(() => checkBuildNumber(0), /1-65535/);
});

test('what the release workflow does', () => {
  const main = { event: 'push', ref: 'refs/heads/main', version: '0.2.0', tags: ['v0.1.0'], onMain: true };
  assert.deepEqual(
    { ...planRelease(main), note: undefined },
    { build: true, publish: true, release: true, note: undefined },
  );
  const done = planRelease({ ...main, tags: ['v0.1.0', 'v0.2.0'] });
  assert.equal(done.build, false);
  assert.equal(done.publish, false);
  assert.throws(() => planRelease({ ...main, tags: ['v0.3.0'] }), /not greater/);
  const tag = planRelease({ ...main, ref: 'refs/tags/v0.2.0', tags: ['v0.1.0', 'v0.2.0'] });
  assert.equal(tag.publish, true);
  assert.throws(() => planRelease({ ...main, ref: 'refs/tags/v0.2.1' }), /does not match/);
  assert.throws(() => planRelease({ ...main, ref: 'refs/tags/v0.2.0', onMain: false }), /not on main/);
  const byHand = planRelease({ ...main, event: 'workflow_dispatch', ref: 'refs/heads/dev' });
  assert.equal(byHand.build, true);
  assert.equal(byHand.publish, false);
  assert.equal(byHand.release, false);
  assert.throws(() => planRelease({ ...main, ref: 'refs/heads/dev' }), /does not run/);
});

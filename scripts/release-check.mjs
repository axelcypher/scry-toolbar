// Version and release checks for the workflows (docs/releasing.md), with Node only:
//
//   node scripts/release-check.mjs pr      the release check of a pull request into main
//                                          (HEAD_REF: its source branch)
//   node scripts/release-check.mjs plan    what the release workflow does (EVENT, REF): writes
//                                          version, tag, build_number, build and publish to
//                                          GITHUB_OUTPUT
//   node scripts/release-check.mjs build-number [release]
//                                          prints the build number of HEAD (with `release`: of
//                                          HEAD^2 when HEAD is a merge commit)
//
// Run it from the repository root, in a checkout with the whole history and the tags
// (actions/checkout with fetch-depth: 0).

import { execFileSync } from 'node:child_process';
import { appendFileSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';

// SemVer 2.0.0 without build metadata (`+…`): Scry's versions and tags never carry it.
const IDENT = '(?:0|[1-9]\\d*|\\d*[a-zA-Z-][0-9a-zA-Z-]*)';
const SEMVER = new RegExp(`^(0|[1-9]\\d*)\\.(0|[1-9]\\d*)\\.(0|[1-9]\\d*)(?:-(${IDENT}(?:\\.${IDENT})*))?$`);

/** The fourth field of a Windows file or MSI version is at most 65535. */
export const MAX_BUILD = 65535;

/** `{ core: [major, minor, patch], pre: [identifiers] }`, or null for anything else. */
export function parseVersion(text) {
  const m = SEMVER.exec(text);
  if (!m) return null;
  return { core: [Number(m[1]), Number(m[2]), Number(m[3])], pre: m[4] ? m[4].split('.') : [] };
}

/** SemVer precedence: negative when a < b, 0 when equal, positive when a > b. */
export function compareVersions(a, b) {
  const x = typeof a === 'string' ? parseVersion(a) : a;
  const y = typeof b === 'string' ? parseVersion(b) : b;
  if (!x || !y) throw new Error(`not a version: ${!x ? a : b}`);
  for (let i = 0; i < 3; i++) if (x.core[i] !== y.core[i]) return x.core[i] - y.core[i];
  // A prerelease comes before the release of the same core.
  if (x.pre.length === 0 || y.pre.length === 0) return y.pre.length - x.pre.length;
  for (let i = 0; i < Math.min(x.pre.length, y.pre.length); i++) {
    const p = x.pre[i];
    const q = y.pre[i];
    if (p === q) continue;
    const pn = /^\d+$/.test(p);
    const qn = /^\d+$/.test(q);
    if (pn && qn) return Number(p) - Number(q);
    if (pn !== qn) return pn ? -1 : 1;
    return p < q ? -1 : 1;
  }
  return x.pre.length - y.pre.length;
}

/** The greatest SemVer tag `v<version>` of the list, or null. */
export function greatestTag(tags) {
  let best = null;
  for (const tag of tags) {
    const v = tag.startsWith('v') ? parseVersion(tag.slice(1)) : null;
    if (v && (best === null || compareVersions(v, best.version) > 0)) best = { tag, version: v };
  }
  return best ? best.tag : null;
}

/** The version of `[workspace.package]` in Cargo.toml. */
export function cargoVersion(toml) {
  let inSection = false;
  for (const line of toml.split(/\r?\n/)) {
    const header = /^\s*\[([^\]]+)\]\s*$/.exec(line);
    if (header) {
      inSection = header[1].trim() === 'workspace.package';
      continue;
    }
    const m = inSection && /^\s*version\s*=\s*"([^"]*)"/.exec(line);
    if (m) return m[1];
  }
  return null;
}

/** The three places that hold Scry's version. */
export function readVersions(root = '.') {
  const json = (file) => JSON.parse(readFileSync(join(root, file), 'utf8')).version ?? null;
  return {
    'Cargo.toml': cargoVersion(readFileSync(join(root, 'Cargo.toml'), 'utf8')),
    'app/tauri.conf.json': json('app/tauri.conf.json'),
    'ui/package.json': json('ui/package.json'),
  };
}

/** The common version of the three places; throws when one is invalid or they differ. */
export function commonVersion(versions) {
  const values = Object.values(versions);
  const shown = Object.entries(versions)
    .map(([file, v]) => `${file} ${v ?? '(none)'}`)
    .join(', ');
  if (new Set(values).size !== 1) throw new Error(`the versions differ: ${shown}`);
  const [version] = values;
  if (!version || !parseVersion(version)) throw new Error(`not a SemVer version: ${shown}`);
  return version;
}

/** Whether CHANGELOG.md has the section `## [X.Y.Z]` (a date or a link may follow). */
export function hasChangelogSection(changelog, version) {
  const escaped = version.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  return new RegExp(`^## \\[${escaped}\\](?:\\s|$)`, 'm').test(changelog);
}

/**
 * The problems of a release pull request into main; empty when it may be merged.
 * `tags` are the existing tags, `head` the source branch.
 */
export function releaseProblems({ head, versions, tags, changelog }) {
  const problems = [];
  if (head !== 'dev') problems.push(`a release pull request comes from dev, not from ${head || '(unknown)'}`);
  let version;
  try {
    version = commonVersion(versions);
  } catch (e) {
    problems.push(e.message);
    return problems;
  }
  const tag = `v${version}`;
  if (tags.includes(tag)) problems.push(`the tag ${tag} exists already: raise the version (pull request release/vX.Y.Z into dev)`);
  const greatest = greatestTag(tags);
  if (greatest && compareVersions(version, greatest.slice(1)) <= 0) {
    problems.push(`the version ${version} is not greater than the greatest tag ${greatest}`);
  }
  if (!hasChangelogSection(changelog, version)) problems.push(`CHANGELOG.md has no section "## [${version}]"`);
  return problems;
}

/** The commit whose count is the build number: HEAD^2 for a merge commit in a release, else HEAD. */
export function buildCommit(parents, release) {
  return release && parents >= 2 ? 'HEAD^2' : 'HEAD';
}

/** Checks a build number for the fourth field of a Windows version. */
export function checkBuildNumber(n) {
  if (!Number.isInteger(n) || n < 1 || n > MAX_BUILD) throw new Error(`the build number must be 1-${MAX_BUILD}, not ${n}`);
  return n;
}

/**
 * What the release workflow does for an event: `build` (build the installer) and `publish` (tag
 * and release). `tags` lists the existing tags, `onMain` says whether a pushed tag's commit is on
 * main.
 */
export function planRelease({ event, ref, version, tags, onMain }) {
  const tag = `v${version}`;
  if (event === 'workflow_dispatch') return { build: true, publish: false, release: ref === 'refs/heads/main', note: 'started by hand: built, not published' };
  if (ref.startsWith('refs/tags/')) {
    const pushed = ref.slice('refs/tags/'.length);
    if (pushed !== tag) throw new Error(`the tag ${pushed} does not match the version ${version}`);
    if (!onMain) throw new Error(`the tag ${pushed} is not on main`);
    return { build: true, publish: true, release: true, note: `tag ${tag} pushed by hand` };
  }
  if (ref === 'refs/heads/main') {
    if (tags.includes(tag)) return { build: false, publish: false, release: true, note: `${tag} is released already; nothing to do` };
    const greatest = greatestTag(tags);
    if (greatest && compareVersions(version, greatest.slice(1)) <= 0) {
      throw new Error(`the version ${version} on main is not greater than the greatest tag ${greatest}`);
    }
    return { build: true, publish: true, release: true, note: `releasing ${tag}` };
  }
  throw new Error(`the release workflow does not run for ${event} ${ref}`);
}

function git(...args) {
  return execFileSync('git', args, { encoding: 'utf8' }).trim();
}

function tagList() {
  return git('tag', '--list', 'v*').split('\n').filter(Boolean);
}

function buildNumber(release) {
  const parents = git('rev-list', '--parents', '-n', '1', 'HEAD').split(/\s+/).length - 1;
  return checkBuildNumber(Number(git('rev-list', '--count', buildCommit(parents, release))));
}

function output(values) {
  const lines = Object.entries(values).map(([k, v]) => `${k}=${v}`);
  for (const line of lines) console.log(line);
  if (process.env.GITHUB_OUTPUT) appendFileSync(process.env.GITHUB_OUTPUT, `${lines.join('\n')}\n`);
}

function main(command, args) {
  switch (command) {
    case 'pr': {
      const problems = releaseProblems({
        head: process.env.HEAD_REF ?? '',
        versions: readVersions(),
        tags: tagList(),
        changelog: readFileSync('CHANGELOG.md', 'utf8'),
      });
      for (const p of problems) console.log(`::error::${p}`);
      if (problems.length > 0) return 1;
      console.log(`release ${commonVersion(readVersions())}: the checks passed`);
      return 0;
    }
    case 'plan': {
      const version = commonVersion(readVersions());
      const ref = process.env.REF ?? '';
      let onMain = false;
      if (ref.startsWith('refs/tags/')) {
        try {
          git('merge-base', '--is-ancestor', 'HEAD', 'origin/main');
          onMain = true;
        } catch {
          onMain = false;
        }
      }
      const plan = planRelease({ event: process.env.EVENT ?? '', ref, version, tags: tagList(), onMain });
      console.log(`::notice::${plan.note}`);
      output({
        version,
        tag: `v${version}`,
        build_number: plan.build ? buildNumber(plan.release) : 0,
        build: plan.build,
        publish: plan.publish,
      });
      return 0;
    }
    case 'build-number':
      console.log(buildNumber(args[0] === 'release'));
      return 0;
    default:
      console.error('usage: node scripts/release-check.mjs pr | plan | build-number [release]');
      return 2;
  }
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? '').href) {
  try {
    process.exitCode = main(process.argv[2], process.argv.slice(3));
  } catch (e) {
    console.log(`::error::${e instanceof Error ? e.message : e}`);
    process.exitCode = 1;
  }
}

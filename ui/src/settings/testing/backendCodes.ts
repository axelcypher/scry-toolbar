// Test only: the updater's problem codes, read from the Rust sources.

import { readdirSync, readFileSync } from 'node:fs';
import { resolve } from 'node:path';

/** Every problem code the backend can send: each `Problem::new("<code>", …)` in `scry-update`
 * (without its tests) and in the app's update commands. A new code there needs a German text in
 * `updates.ts`. */
export function backendCodes(): string[] {
  const root = resolve(import.meta.dirname, '../../../..');
  const dir = resolve(root, 'crates/update/src');
  const files = [
    ...readdirSync(dir, { recursive: true, encoding: 'utf8' })
      .filter((f) => f.endsWith('.rs') && !f.includes('tests'))
      .map((f) => resolve(dir, f)),
    resolve(root, 'app/src/updates.rs'),
  ];
  const codes = new Set<string>();
  for (const file of files) {
    for (const m of readFileSync(file, 'utf8').matchAll(/Problem::new\(\s*"([a-z0-9-]+)"/g)) codes.add(m[1]!);
  }
  return [...codes].sort();
}

// Durations of scry.toml ("1500ms", "30s", "10m", "14d") as a number and a unit chosen from a
// list, instead of a text in a format to remember.

import type { TextKey } from './texts';

export const UNITS = ['ms', 's', 'min', 'h', 'd'] as const;
export type Unit = (typeof UNITS)[number];

export const UNIT_LABEL: Record<Unit, TextKey> = {
  ms: 'unit.ms',
  s: 'unit.s',
  min: 'unit.min',
  h: 'unit.h',
  d: 'unit.d',
};

/** "1500ms" → 1500 ms; "10m" → 10 min; anything else (also "") → null. */
export function splitDuration(text: string): { n: number; unit: Unit } | null {
  const m = /^\s*(\d+)\s*(ms|s|m|min|h|d)\s*$/.exec(text);
  if (!m) return null;
  const unit = m[2] === 'm' ? 'min' : (m[2] as Unit);
  return { n: Number(m[1]), unit };
}

export function joinDuration(n: number, unit: Unit): string {
  return `${Math.max(0, Math.round(n))}${unit}`;
}

const MS: Record<Unit, number> = { ms: 1, s: 1_000, min: 60_000, h: 3_600_000, d: 86_400_000 };

/** The length of a duration in milliseconds, or `null` for anything else. */
export function durationMs(text: string): number | null {
  const d = splitDuration(text);
  return d ? d.n * MS[d.unit] : null;
}

/** "100ms" → "100 ms", for showing a range. */
export function durationText(text: string): string {
  const d = splitDuration(text);
  return d ? `${d.n} ${d.unit}` : text;
}

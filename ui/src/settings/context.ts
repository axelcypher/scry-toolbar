// What the forms know besides the field's own value: the whole configuration being edited and
// what Scry found by itself (sources and their keywords, Everything, the Windows accent colour).
// Set once by the settings window; fields read it to offer choices and show detected values.

import { getContext, setContext } from 'svelte';
import type { LocalStatus } from '../lib/ipc';
import type { ProviderSummary } from '../lib/types';

export interface FormContext {
  /** The configuration as edited (not yet saved). */
  config(): Record<string, unknown>;
  /** The search sources Scry runs, with their keywords. */
  providers(): ProviderSummary[];
  /** What the local sources found (Everything's program, Obsidian's vaults). */
  localStatus(): LocalStatus | null;
  /** The Windows accent colour (what `appearance.accent` falls back to). */
  systemAccent(): string | null;
}

const KEY = Symbol('scry-settings-form');

const EMPTY: FormContext = {
  config: () => ({}),
  providers: () => [],
  localStatus: () => null,
  systemAccent: () => null,
};

export function setFormContext(ctx: FormContext): void {
  setContext(KEY, ctx);
}

/** The context of the settings window; outside it (a page tested alone) an empty one. */
export function formContext(): FormContext {
  return getContext<FormContext | undefined>(KEY) ?? EMPTY;
}

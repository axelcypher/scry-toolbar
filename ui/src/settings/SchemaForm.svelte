<script lang="ts">
  import { ChevronRight, Trash2 } from '@lucide/svelte';
  import { language } from '../lib/i18n';
  import type { JsonSchema } from '../lib/ipc';
  import Field from './Field.svelte';
  import { fieldLabel } from './labels';
  import { arrange, type Facts } from './rules';
  import { fieldsOf } from './schema';
  import { tx } from './texts';

  let {
    schema,
    type,
    root,
    value = $bindable(),
    exclude = [],
    only,
    detected = {},
    facts = {},
  }: {
    schema: JsonSchema;
    /** Type name for labels ("General", "ServiceConfig"). */
    type: string;
    root: JsonSchema;
    value: Record<string, unknown>;
    exclude?: string[];
    /** Only these fields (a field shown apart from the others of its type). */
    only?: string[];
    /** Values the page found for empty fields (e.g. the program found on PATH), by key. */
    detected?: Record<string, string | null | undefined>;
    /** What the type does not say about the entry (whether a search source changes things). */
    facts?: Facts;
  } = $props();

  const fields = $derived(
    fieldsOf(schema, root).filter((f) => !exclude.includes(f.key) && (!only || only.includes(f.key))),
  );
  // Only the fields that have an effect for this entry; "Advanced" folded; values without effect
  // listed apart, so a leftover in scry.toml can be removed (see rules.ts).
  const groups = $derived(arrange(type, fields, value ?? {}, facts));
  const lang = $derived(language());
  // Credential fields name their standard entry after the instance (`{name}`).
  const entryName = $derived(typeof value?.name === 'string' ? value.name : '');

  function remove(key: string): void {
    const next = { ...value };
    delete next[key];
    value = next;
  }
</script>

<div class="form">
  {#each groups.main as info (info.key)}
    <Field {info} {type} {root} {entryName} found={detected[info.key]} bind:value={() => value[info.key], (v) => (value = { ...value, [info.key]: v })} />
  {/each}
  {#if groups.advanced.length > 0}
    <details class="advanced">
      <summary><ChevronRight size={14} class="chevron" /> {tx('form.advanced')}</summary>
      <div class="form">
        {#each groups.advanced as info (info.key)}
          <Field {info} {type} {root} {entryName} found={detected[info.key]} bind:value={() => value[info.key], (v) => (value = { ...value, [info.key]: v })} />
        {/each}
      </div>
    </details>
  {/if}
  {#if groups.unused.length > 0}
    <div class="unused" role="group" aria-label={tx('form.unused')}>
      <p class="unused-title">{tx('form.unused')}</p>
      <p class="help">{tx('form.unused.help')}</p>
      <ul>
        {#each groups.unused as info (info.key)}
          <li>
            <span>{fieldLabel(type, info.key, lang)}</span>
            <button type="button" class="ghost danger" onclick={() => remove(info.key)}>
              <Trash2 size={13} /> {tx('remove')}
            </button>
          </li>
        {/each}
      </ul>
    </div>
  {/if}
</div>

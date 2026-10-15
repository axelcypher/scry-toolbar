<script lang="ts">
  // A list of objects (web search engines, Obsidian vaults): one card per entry, expanded to a
  // form of its fields.
  import { ChevronDown, ChevronRight, Plus, Trash2 } from '@lucide/svelte';
  import type { JsonSchema } from '../lib/ipc';
  import SchemaForm from './SchemaForm.svelte';
  import { defaultsOf } from './schema';
  import { tx } from './texts';

  let {
    schema,
    type,
    root,
    value = $bindable(),
    label,
  }: { schema: JsonSchema; type: string; root: JsonSchema; value: unknown; label: string } = $props();

  const entries = $derived(Array.isArray(value) ? (value as Record<string, unknown>[]) : []);
  let open = $state<number | null>(null);

  /** A short title of an entry: its name, keyword or path. */
  function titleOf(e: Record<string, unknown>, i: number): string {
    for (const k of ['name', 'keyword', 'path', 'url']) {
      const v = e[k];
      if (typeof v === 'string' && v.trim()) return v;
    }
    return `#${i + 1}`;
  }

  function add(): void {
    const index = entries.length;
    value = [...entries, defaultsOf(schema, root)];
    open = index;
  }

  function remove(i: number): void {
    value = entries.filter((_, j) => j !== i);
    open = null;
  }

  function set(i: number, v: Record<string, unknown>): void {
    const next = [...entries];
    next[i] = v;
    value = next;
  }
</script>

<ul class="cards">
  {#each entries as entry, i (i)}
    <li class="card">
      <div class="card-head">
        <button class="expander" onclick={() => (open = open === i ? null : i)} aria-expanded={open === i}>
          {#if open === i}<ChevronDown size={16} />{:else}<ChevronRight size={16} />{/if}
          <span class="title">{titleOf(entry, i)}</span>
        </button>
        <button class="ghost danger" aria-label="{tx('remove')}: {titleOf(entry, i)}" onclick={() => remove(i)}><Trash2 size={14} /></button>
      </div>
      {#if open === i}
        <div class="card-body">
          <SchemaForm {schema} {type} {root} bind:value={() => entry, (v) => set(i, v)} />
        </div>
      {/if}
    </li>
  {/each}
</ul>
<button class="ghost" onclick={add}><Plus size={14} /> {tx('list.add.entry', { what: label })}</button>

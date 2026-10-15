<script lang="ts">
  import type { JsonSchema } from '../lib/ipc';
  import Field from './Field.svelte';
  import { fieldsOf } from './schema';

  let {
    schema,
    type,
    root,
    value = $bindable(),
    exclude = [],
    only,
  }: {
    schema: JsonSchema;
    /** Type name for labels ("General", "ServiceConfig"). */
    type: string;
    root: JsonSchema;
    value: Record<string, unknown>;
    exclude?: string[];
    /** Only these fields (a field shown apart from the others of its type). */
    only?: string[];
  } = $props();

  const fields = $derived(
    fieldsOf(schema, root).filter((f) => !exclude.includes(f.key) && (!only || only.includes(f.key))),
  );
</script>

<div class="form">
  {#each fields as info (info.key)}
    <Field {info} {type} {root} bind:value={() => value[info.key], (v) => (value = { ...value, [info.key]: v })} />
  {/each}
</div>

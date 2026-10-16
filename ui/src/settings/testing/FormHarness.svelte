<script lang="ts">
  // Test only: a form bound to reactive state, as the settings window binds its forms.
  import type { JsonSchema } from '../../lib/ipc';
  import SchemaForm from '../SchemaForm.svelte';

  let {
    schema,
    type,
    root,
    initial,
    onchange,
  }: {
    schema: JsonSchema;
    type: string;
    root: JsonSchema;
    initial: Record<string, unknown>;
    onchange: (v: Record<string, unknown>) => void;
  } = $props();

  // svelte-ignore state_referenced_locally
  let value = $state<Record<string, unknown>>(initial);
  $effect(() => onchange($state.snapshot(value) as Record<string, unknown>));
</script>

<SchemaForm {schema} {type} {root} bind:value />

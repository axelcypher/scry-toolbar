<script lang="ts">
  import { onMount } from 'svelte';
  import { ChevronDown, ChevronRight } from '@lucide/svelte';
  import Icon from '../../lib/Icon.svelte';
  import { settingsApi, type JsonSchema } from '../../lib/ipc';
  import type { ProviderSummary } from '../../lib/types';
  import SchemaForm from '../SchemaForm.svelte';
  import { tx } from '../texts';

  let {
    schema,
    value = $bindable(),
  }: { schema: JsonSchema; value: Record<string, Record<string, unknown>> } = $props();

  let providers = $state<ProviderSummary[]>([]);
  let open = $state<string | null>(null);

  onMount(() => {
    void settingsApi.providers().then((p) => (providers = p));
  });

  function setOverrides(id: string, v: Record<string, unknown>): void {
    const next = { ...value };
    const cleaned = Object.fromEntries(Object.entries(v).filter(([, x]) => x !== null && x !== undefined && x !== ''));
    if (Object.keys(cleaned).length === 0) delete next[id];
    else next[id] = cleaned;
    value = next;
  }
</script>

<p class="muted">{tx('providers.hint')}</p>
<ul class="cards">
  {#each providers as p (p.info.id)}
    <li class="card">
      <button class="card-head" onclick={() => (open = open === p.info.id ? null : p.info.id)} aria-expanded={open === p.info.id}>
        {#if open === p.info.id}<ChevronDown size={16} />{:else}<ChevronRight size={16} />{/if}
        <Icon icon={p.info.icon} size={18} />
        <span class="title">{p.info.name}</span>
        <code class="muted">{p.info.id}</code>
        <span class="spacer"></span>
        {#if p.keyword}<kbd>{p.keyword}</kbd>{/if}
        {#if !p.enabled}<span class="badge">{tx('provider.off')}</span>{/if}
        {#if p.info.mode === 'read-only'}<span class="badge">{tx('provider.read-only')}</span>{/if}
      </button>
      {#if open === p.info.id}
        <div class="card-body">
          <SchemaForm
            schema={schema.$defs!.ProviderSettings!}
            type="ProviderSettings"
            root={schema}
            facts={{ changes: p.info.changes }}
            bind:value={() => value[p.info.id] ?? {}, (v) => setOverrides(p.info.id, v)}
          />
        </div>
      {/if}
    </li>
  {/each}
</ul>

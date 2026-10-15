<script lang="ts">
  import { CircleCheck, TriangleAlert, CircleX } from '@lucide/svelte';
  import { settingsApi } from '../../lib/ipc';
  import type { Diagnostic } from '../../lib/types';
  import { tx } from '../texts';

  let { diagnostics }: { diagnostics: Diagnostic[] } = $props();
</script>

<div class="row">
  <button class="ghost" onclick={() => settingsApi.open('config')}>{tx('open.config')}</button>
  <button class="ghost" onclick={() => settingsApi.reload()}>{tx('reload')}</button>
</div>

{#if diagnostics.length === 0}
  <p class="ok"><CircleCheck size={14} /> {tx('diagnostics.none')}</p>
{:else}
  <ul class="diagnostics">
    {#each diagnostics as d, i (i)}
      <li class={d.severity}>
        {#if d.severity === 'error'}<CircleX size={14} />{:else}<TriangleAlert size={14} />{/if}
        <span class="where">
          {#if d.line !== null}{tx('diagnostics.line', { line: d.line })}{/if}
          {#if d.path}<code>{d.path}</code>{/if}
        </span>
        <span class="message">{d.message}</span>
      </li>
    {/each}
  </ul>
{/if}

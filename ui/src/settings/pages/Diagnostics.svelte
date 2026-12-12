<script lang="ts">
  import { CircleCheck, TriangleAlert, CircleX } from '@lucide/svelte';
  import { settingsApi } from '../../lib/ipc';
  import type { Diagnostic } from '../../lib/types';
  import { commandErrorText, diagnosticText } from '../messages';
  import { tx } from '../texts';

  let { diagnostics }: { diagnostics: Diagnostic[] } = $props();

  let message = $state<{ text: string; tone: 'ok' | 'error' } | null>(null);

  async function reload(): Promise<void> {
    try {
      const outcome = await settingsApi.reload();
      message = { text: outcome.message ?? tx('reload'), tone: 'ok' };
    } catch (e) {
      message = { text: tx('action.failed', { error: commandErrorText(e) }), tone: 'error' };
    }
  }

  async function openConfig(): Promise<void> {
    try {
      await settingsApi.open('config');
    } catch (e) {
      message = { text: tx('action.failed', { error: commandErrorText(e) }), tone: 'error' };
    }
  }
</script>

<div class="row">
  <button class="ghost" onclick={openConfig}>{tx('open.config')}</button>
  <button class="ghost" onclick={reload}>{tx('reload')}</button>
  {#if message}<span class={message.tone} role="status">{message.text}</span>{/if}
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
        <span class="message">{diagnosticText(d)}</span>
      </li>
    {/each}
  </ul>
{/if}

<style>
  /* No problems: a card with a green check. */
  p.ok {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 14px 16px;
    border: 1px solid var(--border-fine);
    border-radius: var(--radius);
    background: var(--surface);
    color: var(--text);
  }
  p.ok > :global(svg) {
    width: 16px;
    height: 16px;
    color: var(--ok);
  }
  .row > span {
    font-size: calc(12px * var(--font-scale));
  }
</style>

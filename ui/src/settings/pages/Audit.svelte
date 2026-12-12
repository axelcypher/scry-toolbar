<script lang="ts">
  import { onMount } from 'svelte';
  import { language, riskLabel } from '../../lib/i18n';
  import { settingsApi, type AuditEntry } from '../../lib/ipc';
  import { commandErrorText } from '../messages';
  import { tx, type TextKey } from '../texts';

  let entries = $state<AuditEntry[]>([]);
  let error = $state('');

  async function refresh(): Promise<void> {
    try {
      entries = await settingsApi.audit(500);
    } catch (e) {
      error = commandErrorText(e);
    }
  }

  function time(at: number): string {
    return new Date(at * 1000).toLocaleString(language() === 'de' ? 'de-DE' : 'en-GB');
  }

  onMount(() => void refresh());
</script>

<div class="row"><button class="ghost" onclick={refresh}>{tx('audit.refresh')}</button></div>
{#if error}<p class="error">{error}</p>{/if}
{#if entries.length === 0}
  <p class="muted">{tx('audit.empty')}</p>
{:else}
  <table class="audit">
    <thead>
      <tr><th>{tx('audit.time')}</th><th>{tx('audit.system')}</th><th>{tx('audit.result')}</th><th>{tx('audit.action')}</th><th></th></tr>
    </thead>
    <tbody>
      {#each entries as e, i (i)}
        <tr class={e.outcome}>
          <td>{time(e.at)}</td>
          <td><code>{e.provider}</code></td>
          <td>{e.item_title}</td>
          <td>{e.action_title} <span class="risk {e.risk}">{riskLabel(e.risk)}</span></td>
          <td title={e.message ?? ''}>{tx(`audit.outcome.${e.outcome}` as TextKey)}</td>
        </tr>
      {/each}
    </tbody>
  </table>
{/if}

<style>
  .row {
    justify-content: flex-end;
  }
</style>

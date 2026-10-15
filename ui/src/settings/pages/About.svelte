<script lang="ts">
  import { onMount } from 'svelte';
  import { settingsApi, type SettingsSnapshot } from '../../lib/ipc';
  import { tx } from '../texts';

  let { snapshot }: { snapshot: SettingsSnapshot } = $props();

  let version = $state('');
  let changed = $state<SettingsSnapshot['autostart'] | null>(null);
  const autostart = $derived(changed ?? snapshot.autostart);
  let message = $state('');

  onMount(() => {
    void settingsApi.uiState().then((u) => (version = u.version));
  });

  async function toggleAutostart(on: boolean): Promise<void> {
    try {
      changed = await settingsApi.setAutostart(on);
    } catch (e) {
      message = String(e);
    }
  }

  async function clearHistory(): Promise<void> {
    await settingsApi.clearHistory();
    message = '✓';
  }
</script>

<dl class="about">
  <dt>{tx('about.version')}</dt>
  <dd>{version}</dd>
  <dt>{tx('about.config')}</dt>
  <dd><code>{snapshot.config_file}</code> <button class="ghost" onclick={() => settingsApi.open('config')}>{tx('open.config')}</button></dd>
  <dt>{tx('about.data')}</dt>
  <dd><code>{snapshot.data_dir}</code> <button class="ghost" onclick={() => settingsApi.open('data')}>{tx('open.data')}</button></dd>
  <dt>{tx('about.logs')}</dt>
  <dd><code>{snapshot.log_dir}</code> <button class="ghost" onclick={() => settingsApi.open('logs')}>{tx('open.logs')}</button></dd>
  <dt>{tx('about.autostart')}</dt>
  <dd>
    {#if autostart.state === 'disabled-by-user'}
      <span class="warning">{tx('about.autostart.disabled')}</span>
    {:else}
      <input type="checkbox" class="toggle" checked={autostart.state === 'on'} onchange={(e) => toggleAutostart(e.currentTarget.checked)} aria-label={tx('about.autostart')} />
    {/if}
    {#if autostart.error}<span class="error">{autostart.error}</span>{/if}
  </dd>
</dl>
<div class="row">
  <button class="ghost" onclick={clearHistory}>{tx('about.history')}</button>
  {#if message}<span class="muted">{message}</span>{/if}
</div>

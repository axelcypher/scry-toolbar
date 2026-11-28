<script lang="ts">
  import { onMount } from 'svelte';
  import { settingsApi, type SettingsSnapshot } from '../../lib/ipc';
  import { commandErrorText } from '../messages';
  import { tx } from '../texts';

  let { snapshot }: { snapshot: SettingsSnapshot } = $props();

  let version = $state('');
  const autostart = $derived(snapshot.autostart);
  let message = $state<{ text: string; tone: 'ok' | 'error' } | null>(null);

  onMount(() => {
    void settingsApi
      .uiState()
      .then((u) => (version = u?.version_label || u?.version || ''))
      .catch(() => {});
  });

  async function run(action: () => Promise<unknown>, done?: string): Promise<void> {
    try {
      await action();
      message = done ? { text: done, tone: 'ok' } : null;
    } catch (e) {
      message = { text: tx('action.failed', { error: commandErrorText(e) }), tone: 'error' };
    }
  }
</script>

<dl class="about">
  <dt>{tx('about.version')}</dt>
  <dd>{version}</dd>
  <dt>{tx('about.config')}</dt>
  <dd><code>{snapshot.config_file}</code> <button class="ghost" onclick={() => run(() => settingsApi.open('config'))}>{tx('open.config')}</button></dd>
  <dt>{tx('about.data')}</dt>
  <dd><code>{snapshot.data_dir}</code> <button class="ghost" onclick={() => run(() => settingsApi.open('data'))}>{tx('open.data')}</button></dd>
  <dt>{tx('about.logs')}</dt>
  <dd><code>{snapshot.log_dir}</code> <button class="ghost" onclick={() => run(() => settingsApi.open('logs'))}>{tx('open.logs')}</button></dd>
  <dt>{tx('about.autostart')}</dt>
  <dd>
    <!-- The only switch is "Start with Windows" under General; this shows what Windows does. -->
    {#if autostart.state === 'disabled-by-user'}
      <span class="warning">{tx('about.autostart.disabled')}</span>
    {:else}
      <span>{autostart.state === 'on' ? tx('about.autostart.on') : tx('about.autostart.off')}</span>
      <span class="muted">· {tx('about.autostart.change')}</span>
    {/if}
    {#if autostart.error}<span class="error">{autostart.error}</span>{/if}
  </dd>
</dl>
<div class="row">
  <button class="ghost" onclick={() => run(() => settingsApi.clearHistory(), tx('history.cleared'))}>{tx('about.history')}</button>
  {#if message}<span class={message.tone} role="status">{message.text}</span>{/if}
</div>

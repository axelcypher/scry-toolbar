<script lang="ts">
  import { onMount } from 'svelte';
  import { KeyRound, Plus, Trash2 } from '@lucide/svelte';
  import { settingsApi, type CredentialInfo } from '../../lib/ipc';
  import { commandErrorText } from '../messages';
  import { tx } from '../texts';

  let list = $state<CredentialInfo[]>([]);
  let error = $state('');
  let editing = $state<{ target: string; isNew: boolean } | null>(null);
  let secretValue = $state('');
  let confirmDelete = $state<string | null>(null);

  async function refresh(): Promise<void> {
    try {
      list = await settingsApi.listSecrets();
      error = '';
    } catch (e) {
      error = commandErrorText(e);
    }
  }

  async function save(): Promise<void> {
    if (!editing || !editing.target.trim() || !secretValue) return;
    try {
      await settingsApi.setSecret(editing.target.trim(), secretValue);
      editing = null;
      await refresh();
    } catch (e) {
      error = commandErrorText(e);
    } finally {
      secretValue = '';
    }
  }

  async function remove(target: string): Promise<void> {
    try {
      await settingsApi.deleteSecret(target);
      confirmDelete = null;
      await refresh();
    } catch (e) {
      error = commandErrorText(e);
    }
  }

  onMount(() => void refresh());
</script>

<p class="muted">{tx('secret.hint')}</p>
{#if error}<p class="error">{error}</p>{/if}

<ul class="cards">
  {#each list as c (c.target)}
    <li class="card">
      <div class="card-head">
        <KeyRound size={16} />
        <code class="title">{c.target}</code>
        <span class="spacer"></span>
        {#if confirmDelete === c.target}
          <span class="warning">{tx('secret.delete.confirm', { name: c.target })}</span>
          <button class="danger" onclick={() => remove(c.target)}>{tx('secret.delete')}</button>
          <button class="ghost" onclick={() => (confirmDelete = null)}>{tx('cancel')}</button>
        {:else}
          <button class="ghost" onclick={() => (editing = { target: c.target, isNew: false })}>{tx('secret.replace')}</button>
          <button class="ghost danger" aria-label={tx('secret.delete')} onclick={() => (confirmDelete = c.target)}><Trash2 size={14} /></button>
        {/if}
      </div>
    </li>
  {/each}
</ul>

{#if editing}
  <div class="card editor">
    <label>
      {tx('secret.name')}
      <input value={editing.target} readonly={!editing.isNew} oninput={(e) => editing && (editing = { ...editing, target: e.currentTarget.value })} />
    </label>
    <label>
      {tx('secret.value')}
      <input type="password" autocomplete="off" bind:value={secretValue} />
    </label>
    <div class="row">
      <button class="primary" onclick={save} disabled={!secretValue || !editing.target.trim()}>{tx('save')}</button>
      <button class="ghost" onclick={() => ((editing = null), (secretValue = ''))}>{tx('cancel')}</button>
    </div>
  </div>
{:else}
  <button class="ghost" onclick={() => (editing = { target: 'scry/', isNew: true })}><Plus size={14} /> {tx('secret.new')}</button>
{/if}

<script lang="ts">
  import { onMount } from 'svelte';
  import { KeyRound, Plus, RefreshCw, Trash2 } from '@lucide/svelte';
  import { settingsApi, type CredentialInfo, type CredentialRow } from '../../lib/ipc';
  import { commandErrorText } from '../messages';
  import { tx } from '../texts';

  // The area "Credentials" (the same in every Latinum app): the entries of Scry's app list for
  // Castellan with their state. Values are never shown; one can be stored by hand.
  let rows = $state<CredentialRow[]>([]);
  let rowsError = $state('');
  let storingTarget = $state<string | null>(null);
  let rowValue = $state('');
  let rowMessage = $state<{ text: string; tone: 'ok' | 'error' } | null>(null);

  async function refreshRows(): Promise<void> {
    try {
      rows = (await settingsApi.listCredentials()) ?? [];
      rowsError = '';
    } catch (e) {
      rowsError = commandErrorText(e);
    }
  }

  function startStoring(target: string): void {
    storingTarget = storingTarget === target ? null : target;
    rowValue = '';
    rowMessage = null;
  }

  async function storeRow(): Promise<void> {
    if (!storingTarget || !rowValue) return;
    try {
      await settingsApi.setCredential(storingTarget, rowValue);
      rowMessage = { text: tx('secret.stored'), tone: 'ok' };
      storingTarget = null;
    } catch (e) {
      rowMessage = { text: tx('action.failed', { error: commandErrorText(e) }), tone: 'error' };
    } finally {
      rowValue = '';
      await refreshRows();
    }
  }

  // Scry's own entries (prefix "scry/"), referenced as "credman:scry/…".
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

  onMount(() => {
    void refreshRows();
    void refresh();
  });
</script>

<section class="group" aria-labelledby="credentials-title">
  <header class="group-head">
    <h2 id="credentials-title">{tx('credentials.title')}</h2>
    <button class="ghost" onclick={refreshRows}><RefreshCw size={14} /> {tx('credentials.recheck')}</button>
  </header>
  <p class="muted">{tx('credentials.intro', { app: 'Scry' })}</p>
  {#if rowsError}<p class="error">{rowsError}</p>{/if}
  <ul class="cards">
    {#each rows as r (r.target)}
      <li class="card">
        <div class="card-head">
          <KeyRound size={16} />
          <div class="credential">
            <span class="title">{r.purpose}</span>
            <code class="target">{r.target}</code>
            <span class="source">{r.source}</span>
          </div>
          <span class="spacer"></span>
          <span class="badge state" class:present={r.present} class:missing={!r.present}>
            {r.present ? tx('credentials.present') : tx('credentials.missing')}
          </span>
          <button class="ghost" aria-expanded={storingTarget === r.target} onclick={() => startStoring(r.target)}>
            {tx('credentials.store')}
          </button>
        </div>
        {#if storingTarget === r.target}
          <div class="card-body store-row">
            <input
              type="password"
              autocomplete="off"
              bind:value={rowValue}
              placeholder={tx('secret.value')}
              aria-label="{tx('secret.value')}: {r.target}"
            />
            <button class="primary" onclick={storeRow} disabled={!rowValue}>{tx('save')}</button>
            <button class="ghost" onclick={() => ((storingTarget = null), (rowValue = ''))}>{tx('cancel')}</button>
          </div>
        {/if}
      </li>
    {/each}
  </ul>
  {#if rowMessage}<p class={rowMessage.tone} role="status">{rowMessage.text}</p>{/if}
</section>

<section class="group" aria-labelledby="own-credentials-title">
  <header class="group-head">
    <h2 id="own-credentials-title">{tx('credentials.own')}</h2>
  </header>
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
</section>

<style>
  /* Each list is one card, one row per entry. */
  .cards {
    gap: 0;
    overflow: hidden;
    background: var(--surface);
    border: 1px solid var(--border-fine);
    border-radius: var(--radius);
  }
  .cards:empty {
    display: none;
  }
  .card {
    border: none;
    border-radius: 0;
    background: none;
  }
  .card + .card {
    border-top: 1px solid var(--border-fine);
  }
  .card-head {
    gap: 12px;
    padding: 8px 8px 8px 14px;
  }
  .card-head > :global(svg:first-child) {
    width: 16px;
    height: 16px;
  }
  /* The question before deleting tints its row. */
  .card:has(.danger:not(.ghost)) {
    background: var(--error-bg);
  }
  .card-head > .warning {
    font-size: calc(12px * var(--font-scale));
  }
  code.title {
    font-family: var(--font-mono);
    font-weight: 400;
  }

  .credential {
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
  }

  .credential .title {
    font-weight: 400;
  }

  .credential .target {
    font-family: var(--font-mono);
    font-size: calc(12px * var(--font-scale));
    color: var(--text);
    word-break: break-all;
  }

  .credential .source {
    font-family: var(--font-mono);
    font-size: calc(11px * var(--font-scale));
    color: var(--text-faint);
    word-break: break-all;
  }

  .state.present {
    color: var(--ok);
    background: var(--ok-bg);
    border-color: var(--ok-border);
  }

  .state.missing {
    color: var(--warning);
    background: var(--warning-bg);
    border-color: var(--warning-border);
  }

  .store-row {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 14px 12px 42px;
    border-top: none;
  }

  .store-row input {
    flex: 1;
  }

  .group > p.ok,
  .group > p.error {
    font-size: calc(12px * var(--font-scale));
  }
</style>

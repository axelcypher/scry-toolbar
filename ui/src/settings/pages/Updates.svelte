<script lang="ts">
  // The page "Updates": which versions are offered, what the updater found and is doing, and the
  // confirmation before an update is installed. The updater decides; this page shows and asks.
  import { onMount, untrack } from 'svelte';
  import { Download, ExternalLink, RefreshCw } from '@lucide/svelte';
  import { trapFocus } from '../../lib/focus';
  import { settingsApi, updateApi, type JsonSchema, type ReleaseInfo, type UpdateStatus } from '../../lib/ipc';
  import type { UiState } from '../../lib/types';
  import SchemaForm from '../SchemaForm.svelte';
  import { tx, type TextKey } from '../texts';
  import {
    activityLine,
    availableLine,
    cmdkeyCommand,
    installedVersion,
    offerOf,
    problemText,
    progress,
    thrownText,
    withOffer,
    type Offer,
  } from '../updates';

  let {
    schema,
    dirty = false,
    settingsDirty = false,
    confirm = $bindable(false),
    value = $bindable(),
  }: {
    schema: JsonSchema;
    /** `[update]` has unsaved changes (the updater runs with the saved settings). */
    dirty?: boolean;
    /** Anything in the settings has unsaved changes (an installation ends Scry). */
    settingsDirty?: boolean;
    /** The confirmation is asked for (tray entry, notification); reset once shown. */
    confirm?: boolean;
    value: Record<string, unknown>;
  } = $props();

  const offers: Offer[] = ['off', 'releases', 'prereleases'];
  /** How often the status is asked for: often while the updater works, rarely otherwise. */
  const BUSY_POLL_MS = 1000;
  const IDLE_POLL_MS = 5000;

  let status = $state<UpdateStatus | null>(null);
  /** For the build number of the running Scry, shown next to its version. */
  let ui = $state<UiState | null>(null);
  let unavailable = $state('');
  let failure = $state('');
  /** The release whose confirmation is shown. */
  let confirming = $state<ReleaseInfo | null>(null);
  /** The confirmation was asked for before the status was known. */
  let confirmPending = false;

  const offer = $derived(offerOf(value));
  const activity = $derived(status ? activityLine(status) : null);
  const share = $derived(status ? progress(status) : null);
  const busy = $derived(status !== null && status.activity !== 'idle');
  const canInstall = $derived(status !== null && status.installable && !status.elevated);

  async function refresh(): Promise<void> {
    try {
      status = await updateApi.status();
      unavailable = '';
    } catch (e) {
      status = null;
      unavailable = tx('updates.unavailable', { error: thrownText(e) });
    }
    if (confirmPending) {
      confirmPending = false;
      if (status?.available) confirming = status.available;
    }
  }

  // Asked for when the page opens, then again after each answer; calls never overlap.
  onMount(() => {
    let stopped = false;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const next = async (): Promise<void> => {
      await refresh();
      if (!stopped) timer = setTimeout(() => void next(), busy ? BUSY_POLL_MS : IDLE_POLL_MS);
    };
    void settingsApi
      .uiState()
      .then((u) => (ui = u ?? null))
      .catch(() => {});
    void next();
    return () => {
      stopped = true;
      clearTimeout(timer);
    };
  });

  $effect(() => {
    if (!confirm) return;
    confirm = false;
    const available = untrack(() => status?.available);
    if (available) confirming = available;
    else confirmPending = true;
  });

  async function check(): Promise<void> {
    failure = '';
    try {
      await updateApi.check();
    } catch (e) {
      failure = thrownText(e);
    }
    await refresh();
  }

  async function install(release: ReleaseInfo): Promise<void> {
    confirming = null;
    failure = '';
    try {
      await updateApi.install(release.version);
    } catch (e) {
      failure = thrownText(e);
    }
    await refresh();
  }

  async function openPage(url: string): Promise<void> {
    failure = '';
    try {
      await updateApi.openPage(url);
    } catch (e) {
      failure = thrownText(e);
    }
  }

  function pageOf(s: UpdateStatus): string {
    return s.available?.page ?? s.releases_page;
  }

  function onkeydown(e: KeyboardEvent): void {
    if (e.key === 'Escape' && confirming) confirming = null;
  }
</script>

<svelte:window {onkeydown} />

<p class="muted">{tx('updates.intro')}</p>

<section class="group">
  <h2 id="updates-offer">{tx('updates.offer.label')}</h2>
  <div class="offers" role="radiogroup" aria-labelledby="updates-offer">
    {#each offers as o (o)}
      <button
        class="offer"
        class:chosen={offer === o}
        role="radio"
        aria-checked={offer === o}
        onclick={() => (value = withOffer(value, o))}
      >
        <strong>{tx(`updates.offer.${o}` as TextKey)}</strong>
        <span>{tx(`updates.offer.${o}.text` as TextKey)}</span>
      </button>
    {/each}
  </div>
  {#if dirty}<p class="muted">{tx('updates.unsaved')}</p>{/if}
</section>

<section class="group">
  <h2>{tx('updates.status')}</h2>
  <div class="card status-card">
    {#if unavailable}
      <p class="warn" role="status">{unavailable}</p>
    {:else if !status}
      <p class="muted">{tx('updates.loading')}</p>
    {:else}
      <dl>
        <dt>{tx('updates.installed')}</dt>
        <dd>Scry {installedVersion(status.current, ui)}</dd>
        <dt>{tx('updates.found')}</dt>
        <dd class:found={status.available !== null}>{availableLine(status)}</dd>
        <dt>{tx('updates.access')}</dt>
        <dd>
          {#if status.token === true}
            {tx('updates.token.used', { target: status.token_target })}
          {:else if status.token === false}
            <span>{tx('updates.token.missing')}</span>
            <code class="command">{cmdkeyCommand(status.token_target)}</code>
          {:else}
            {tx('updates.token.unknown')}
          {/if}
        </dd>
      </dl>

      {#if activity}
        <p class="activity" role="status">{activity}</p>
        {#if status.activity === 'downloading'}
          <div
            class="bar"
            role="progressbar"
            aria-valuemin="0"
            aria-valuemax="100"
            aria-valuenow={share === null ? undefined : Math.round(share * 100)}
          >
            <div class="fill" class:unknown={share === null} style:width={share === null ? '30%' : `${share * 100}%`}></div>
          </div>
        {/if}
      {/if}

      {#if status.last_error}
        <p class="warn" role="alert">{tx('updates.check.failed', { error: problemText(status.last_error) })}</p>
      {/if}
      {#if status.install_error}
        <p class="warn" role="alert">{tx('updates.install.failed', { error: problemText(status.install_error) })}</p>
      {/if}
      {#if status.restart_required}
        <p class="warn" role="status">{tx('updates.restart', { version: status.restart_required })}</p>
      {/if}
      {#if status.last_error || status.install_error}
        <p class="muted">
          {tx('updates.page.hint')}
          <button class="link" onclick={() => openPage(pageOf(status!))}>{tx('updates.page')}</button>.
        </p>
      {/if}
      {#if status.available && !status.installable}
        <p class="muted" role="note">{tx('updates.portable')}</p>
      {:else if status.available && status.elevated}
        <p class="muted" role="note">{tx('updates.elevated')}</p>
      {/if}

      <p class="row">
        <button class="ghost" onclick={check} disabled={busy}>
          <RefreshCw size={14} />
          {tx('updates.check')}
        </button>
        {#if status.available}
          {@const release = status.available}
          <button class="primary" onclick={() => (confirming = release)} disabled={busy}>
            {#if canInstall}
              <Download size={14} />
              {tx('updates.install', { version: release.version })}
            {:else}
              <ExternalLink size={14} />
              {tx('updates.install.page', { version: release.version })}
            {/if}
          </button>
        {/if}
        <button class="link" onclick={() => openPage(pageOf(status!))}>
          <ExternalLink size={14} />
          {tx('updates.page')}
        </button>
      </p>
    {/if}
    {#if failure}<p class="warn" role="alert">{failure}</p>{/if}
  </div>
</section>

<section class="group">
  <h2>{tx('updates.settings')}</h2>
  <SchemaForm schema={schema.$defs!.Update!} type="Update" root={schema} only={['interval_hours']} bind:value />
</section>

{#if confirming && status}
  {@const release = confirming}
  <div class="backdrop">
    <div class="dialog" role="dialog" aria-modal="true" aria-labelledby="update-confirm-title" tabindex="-1" {@attach trapFocus}>
      <h2 id="update-confirm-title">
        {canInstall ? tx('updates.confirm.title', { name: release.name }) : tx('updates.confirm.open.title', { name: release.name })}
      </h2>
      <p>{tx('updates.confirm.installed', { version: installedVersion(status.current, ui) })}</p>
      {#if release.notes.trim()}
        <h3>{tx('updates.confirm.notes')}</h3>
        <pre class="notes">{release.notes}</pre>
      {/if}
      {#if canInstall}
        <p class="muted">{tx('updates.confirm.text')}</p>
        {#if settingsDirty}<p class="warn" role="alert">{tx('updates.confirm.dirty')}</p>{/if}
      {:else}
        <p class="muted">{status.elevated && status.installable ? tx('updates.elevated') : tx('updates.portable')}</p>
      {/if}
      <p class="row end">
        <button class="ghost" data-autofocus onclick={() => (confirming = null)}>{tx('updates.confirm.later')}</button>
        {#if canInstall}
          <button class="primary" onclick={() => install(release)}>{tx('updates.confirm.install')}</button>
        {:else}
          <button class="primary" onclick={() => openPage(release.page)}>{tx('updates.page.open')}</button>
        {/if}
      </p>
    </div>
  </div>
{/if}

<style>
  .muted {
    color: var(--text-dim);
  }
  .warn {
    color: var(--warning);
    overflow-wrap: anywhere;
  }
  .offers {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 8px;
  }
  .offer {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 4px;
    padding: 12px;
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    background: var(--surface);
    text-align: left;
    cursor: pointer;
    color: var(--text);
  }
  .offer span {
    color: var(--text-dim);
    font-size: 0.9em;
  }
  .offer.chosen {
    border-color: var(--accent);
    background: var(--selected);
  }
  .status-card {
    padding: 12px 16px;
  }
  dl {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: 6px 16px;
    margin: 0 0 8px;
  }
  dt {
    color: var(--text-dim);
  }
  dd {
    margin: 0;
    overflow-wrap: anywhere;
  }
  dd.found {
    color: var(--accent);
    font-weight: 600;
  }
  .command {
    display: block;
    margin-top: 4px;
    font-family: var(--font-mono);
    user-select: all;
  }
  .activity {
    margin: 8px 0 4px;
  }
  .bar {
    height: 6px;
    border-radius: 3px;
    background: var(--surface-hover);
    overflow: hidden;
  }
  .fill {
    height: 100%;
    background: var(--accent);
    transition: width 0.3s var(--ease);
  }
  .row {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 10px;
  }
  .row.end {
    justify-content: flex-end;
  }
  .link {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    border: none;
    background: none;
    padding: 0;
    color: var(--accent);
    cursor: pointer;
  }
  .backdrop {
    position: fixed;
    inset: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    background: rgba(0, 0, 0, 0.45);
    z-index: 10;
  }
  .dialog {
    width: min(560px, calc(100vw - 32px));
    max-height: calc(100vh - 64px);
    overflow: auto;
    padding: 16px 20px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg-solid);
    box-shadow: var(--shadow);
  }
  .dialog h2 {
    margin: 0 0 8px;
    font-size: 1.1em;
  }
  .dialog h3 {
    margin: 12px 0 4px;
    font-size: 0.95em;
  }
  .notes {
    max-height: 240px;
    overflow: auto;
    margin: 0;
    padding: 8px 10px;
    border-radius: var(--radius-sm);
    background: var(--surface);
    font-family: var(--font-mono);
    font-size: 0.85em;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
</style>

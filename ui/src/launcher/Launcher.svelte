<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { Search, LoaderCircle, TriangleAlert, Settings as SettingsIcon } from '@lucide/svelte';
  import { api, isExecError, onConfigChanged, onHidden, onSearchUpdate, onShown } from '../lib/ipc';
  import { actionLabel, setLanguage, t } from '../lib/i18n';
  import { applyTheme } from '../lib/theme';
  import type { Action, ExecError, Ranked, SearchUpdate, UiState } from '../lib/types';
  import ActionPanel from './ActionPanel.svelte';
  import Preview from './Preview.svelte';
  import ResultRow from './ResultRow.svelte';
  import { applyUpdate, keepSelection, keyToCommand } from './logic';

  let ui = $state<UiState | null>(null);
  let query = $state('');
  let update = $state<SearchUpdate | null>(null);
  let selected = $state(0);
  let panelOpen = $state(false);
  let altHeld = $state(false);
  let toast = $state<{ text: string; tone: 'info' | 'error' } | null>(null);
  let confirm = $state<{ itemId: string; actionId: string; token: string; prompt: string; dangerous: boolean } | null>(
    null,
  );
  let input = $state<HTMLInputElement>();
  let root = $state<HTMLElement>();
  let list = $state<HTMLElement>();
  let windowWidth = $state(760);
  let toastTimer: ReturnType<typeof setTimeout> | undefined;

  const items: Ranked[] = $derived(update?.items ?? []);
  const current: Ranked | undefined = $derived(items[selected]);
  const pending = $derived(update ? update.providers.some((p) => p.state === 'pending') : false);
  const problems = $derived(
    (update?.providers ?? []).filter((p) => p.state === 'failed' || p.state === 'timed-out'),
  );
  const scope = $derived(update?.scope ?? []);
  const showPreview = $derived(Boolean(ui?.preview && windowWidth >= 900 && current?.item.preview));
  const configErrors = $derived(ui?.diagnostics.filter((d) => d.severity === 'error').length ?? 0);
  const isRecent = $derived(query.trim() === '' && items.length > 0);

  function showToast(text: string, tone: 'info' | 'error' = 'info'): void {
    toast = { text, tone };
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => (toast = null), tone === 'error' ? 6000 : 2500);
  }

  function search(text: string): void {
    confirm = null;
    panelOpen = false;
    void api.search(text);
  }

  function oninput(): void {
    search(query);
  }

  function errorText(e: ExecError): string {
    switch (e.error) {
      case 'unknown-item':
        return t('error.unknown-item');
      case 'read-only':
        return t('error.read-only', { provider: e.provider ?? '' });
      case 'not-allowed':
        return t('error.not-allowed');
      case 'audit-unavailable':
        return t('error.audit-unavailable');
      default:
        return e.message;
    }
  }

  async function runAction(ranked: Ranked | undefined, action: Action | undefined, token: string | null = null) {
    if (!ranked || !action) return;
    panelOpen = false;
    try {
      const outcome = await api.execute(ranked.item.id, action.id, token, query);
      confirm = null;
      if (outcome.set_query !== undefined && outcome.set_query !== null) {
        query = outcome.set_query;
        search(query);
        await tick();
        input?.focus();
        input?.setSelectionRange(query.length, query.length);
      } else if (outcome.refresh) {
        search(query);
      }
      if (outcome.message) showToast(outcome.message);
    } catch (e) {
      if (isExecError(e) && e.error === 'confirmation-required' && e.token) {
        confirm = {
          itemId: ranked.item.id,
          actionId: action.id,
          token: e.token,
          prompt: e.prompt ?? actionLabel(action),
          dangerous: e.risk === 'dangerous',
        };
      } else if (isExecError(e)) {
        confirm = null;
        showToast(errorText(e), 'error');
      } else {
        showToast(String(e), 'error');
      }
    }
  }

  function confirmNow(): void {
    if (!confirm) return;
    const c = confirm;
    const ranked = items.find((r) => r.item.id === c.itemId);
    const action = ranked?.item.actions.find((a) => a.id === c.actionId);
    void runAction(ranked, action, c.token);
  }

  function move(by: number): void {
    if (items.length === 0) return;
    selected = (selected + by + items.length) % items.length;
    confirm = null;
  }

  function page(by: number): void {
    const step = Math.max(1, (ui?.visible_results ?? 8) - 1);
    selected = Math.min(Math.max(selected + by * step, 0), Math.max(items.length - 1, 0));
  }

  function onkeydown(e: KeyboardEvent): void {
    altHeld = e.altKey;
    if (panelOpen) return; // the panel handles its own keys
    if (confirm) {
      if (e.key === 'Enter') {
        e.preventDefault();
        confirmNow();
        return;
      }
      if (e.key === 'Escape') {
        e.preventDefault();
        confirm = null;
        return;
      }
    }
    const hasTextSelection = input ? input.selectionStart !== input.selectionEnd : false;
    const cmd = keyToCommand(e, { actions: current?.item.actions ?? [], hasTextSelection });
    switch (cmd.type) {
      case 'none':
        return;
      case 'move':
        move(cmd.by);
        break;
      case 'page':
        page(cmd.by);
        break;
      case 'run':
        void runAction(current, current?.item.actions[cmd.action] ?? current?.item.actions[0]);
        break;
      case 'run-nth': {
        const r = items[cmd.index];
        if (r) {
          selected = cmd.index;
          void runAction(r, r.item.actions[0]);
        }
        break;
      }
      case 'toggle-actions':
        if (current && current.item.actions.length > 0) panelOpen = !panelOpen;
        break;
      case 'escape':
        if (query !== '') {
          query = '';
          search('');
        } else {
          void api.hide();
        }
        break;
      case 'settings':
        void api.openSettings();
        break;
      case 'refresh':
        search(query);
        break;
      case 'forget':
        if (current && isRecent) {
          void api.forget(current.item.id).then(() => search(''));
        }
        break;
      case 'shortcut':
        void runAction(current, current?.item.actions.find((a) => a.id === cmd.actionId));
        break;
    }
    e.preventDefault();
  }

  function onkeyup(e: KeyboardEvent): void {
    altHeld = e.altKey;
  }

  $effect(() => {
    // Keep the selected row visible.
    const el = list?.querySelector(`#result-${selected}`);
    el?.scrollIntoView({ block: 'nearest' });
  });

  onMount(() => {
    const unlisten: Array<Promise<() => void>> = [];
    void api.uiState().then((s) => {
      ui = s;
      setLanguage(s.language);
      applyTheme(s);
    });
    unlisten.push(
      onSearchUpdate((u) => {
        const next = applyUpdate(update, u);
        if (next !== update && next) {
          selected = keepSelection(update?.items ?? [], selected, next.items);
          update = next;
        }
      }),
      onShown((s) => {
        if (s.reset) {
          query = s.query ?? '';
          selected = 0;
          search(query);
        }
        void tick().then(() => {
          input?.focus();
          input?.select();
        });
      }),
      onHidden(() => {
        panelOpen = false;
        confirm = null;
        altHeld = false;
      }),
      onConfigChanged((s) => {
        ui = s;
        setLanguage(s.language);
        applyTheme(s);
      }),
    );
    search('');
    input?.focus();

    // The window is exactly as tall as its content.
    const observer = new ResizeObserver(() => {
      if (root) void api.resize(Math.ceil(root.getBoundingClientRect().height));
      windowWidth = window.innerWidth;
    });
    if (root) observer.observe(root);
    return () => {
      observer.disconnect();
      for (const u of unlisten) void u.then((f) => f());
    };
  });
</script>

<svelte:window {onkeydown} {onkeyup} onblur={() => (altHeld = false)} />

<main class="launcher" class:alt-held={altHeld} bind:this={root}>
  <header class="bar">
    <span class="search-icon" aria-hidden="true">
      {#if pending}<LoaderCircle size={20} class="spin" />{:else}<Search size={20} />{/if}
    </span>
    {#each scope as s (s)}<span class="scope">{s}</span>{/each}
    <input
      bind:this={input}
      bind:value={query}
      {oninput}
      class="query"
      type="text"
      spellcheck="false"
      autocomplete="off"
      placeholder={scope.length ? t('search.placeholder.scoped', { scope: scope.join(', ') }) : t('search.placeholder')}
      aria-label={t('search.placeholder')}
      role="combobox"
      aria-expanded={items.length > 0}
      aria-controls="results"
      aria-activedescendant={items.length ? `result-${selected}` : undefined}
    />
    <button class="icon-button" title="Ctrl+," aria-label="Settings" onclick={() => api.openSettings()}>
      <SettingsIcon size={16} />
    </button>
  </header>

  {#if ui?.hotkey_error || configErrors > 0}
    <div class="notice" role="status">
      <TriangleAlert size={14} />
      {#if ui?.hotkey_error}<span>{t('hotkey.error', { error: ui.hotkey_error })}</span>{/if}
      {#if configErrors > 0}
        <button class="link" onclick={() => api.openSettings('diagnostics')}>{t('config.errors', { count: configErrors })}</button>
      {/if}
    </div>
  {/if}

  {#if items.length > 0}
    <div class="body" class:with-preview={showPreview}>
      <div class="results" style:max-height="calc(var(--row-height) * {ui?.visible_results ?? 8} + 12px)">
        {#if isRecent}<div class="section">{t('search.recent')}</div>{/if}
        {#if update?.fallback}<div class="section">{t('search.fallback')}</div>{/if}
        <ul id="results" role="listbox" bind:this={list}>
          {#each items as ranked, i (ranked.item.id)}
            <ResultRow
              {ranked}
              query={update?.query.text ?? ''}
              selected={i === selected}
              index={i}
              onselect={() => (selected = i)}
              onrun={() => runAction(ranked, ranked.item.actions[0])}
            />
          {/each}
        </ul>
      </div>
      {#if showPreview && current?.item.preview}<Preview preview={current.item.preview} />{/if}
    </div>
  {:else if update?.done && query.trim() !== ''}
    <div class="empty">
      <div>{t('search.empty')}</div>
      <div class="hint">{t('search.empty.hint')}</div>
    </div>
  {/if}

  {#if confirm}
    <div class="confirm" class:dangerous={confirm.dangerous} role="alertdialog">
      <strong>{confirm.dangerous ? t('confirm.dangerous') : t('confirm.change')}:</strong>
      <span class="prompt">{confirm.prompt}</span>
      <span class="keys">{t('confirm.keys')}</span>
    </div>
  {/if}

  {#if items.length > 0 || problems.length > 0 || toast}
    <footer class="footer">
      {#if toast}
        <span class="toast {toast.tone}" role="status">{toast.text}</span>
      {:else}
        {#each problems as p (p.id)}
          <span class="problem" title={p.state === 'failed' ? p.error.message : t('provider.timeout')}>
            <TriangleAlert size={12} />{p.name}: {p.state === 'failed' ? t('provider.failed') : t('provider.timeout')}
          </span>
        {/each}
      {/if}
      <span class="spacer"></span>
      <span class="hints">
        <kbd>↑↓</kbd> {t('hint.navigate')} <kbd>↵</kbd> {t('hint.run')} <kbd>Tab</kbd> {t('hint.actions')}
        <kbd>?</kbd> {t('hint.help')}
      </span>
    </footer>
  {/if}

  {#if panelOpen && current}
    <ActionPanel
      actions={current.item.actions}
      onrun={(a) => runAction(current, a)}
      onclose={() => {
        panelOpen = false;
        input?.focus();
      }}
    />
  {/if}
</main>

<style>
  .launcher {
    position: relative;
    display: flex;
    flex-direction: column;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    overflow: hidden;
  }

  .bar {
    display: flex;
    align-items: center;
    gap: 10px;
    height: 56px;
    padding: 0 14px;
  }

  .search-icon {
    display: inline-flex;
    color: var(--text-dim);
  }

  :global(.spin) {
    animation: spin 0.9s linear infinite;
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }

  .scope {
    flex: none;
    font-size: 0.8em;
    padding: 3px 9px;
    border-radius: 999px;
    background: var(--accent);
    color: var(--accent-text);
  }

  .query {
    flex: 1;
    min-width: 0;
    border: none;
    outline: none;
    background: transparent;
    font-size: 1.25em;
  }

  .query::placeholder {
    color: var(--text-faint);
  }

  .icon-button {
    display: inline-flex;
    padding: 6px;
    border: none;
    border-radius: var(--radius-sm);
    background: none;
    color: var(--text-faint);
    cursor: pointer;
  }

  .icon-button:hover {
    background: var(--surface-hover);
    color: var(--text);
  }

  .notice {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 16px;
    font-size: 0.82em;
    color: var(--warning);
    border-top: 1px solid var(--border);
  }

  .link {
    border: none;
    background: none;
    padding: 0;
    color: inherit;
    text-decoration: underline;
    cursor: pointer;
  }

  .body {
    display: grid;
    grid-template-columns: 1fr;
    border-top: 1px solid var(--border);
  }

  .body.with-preview {
    grid-template-columns: 3fr 2fr;
  }

  .results {
    overflow-y: auto;
    padding: 6px 0;
  }

  ul {
    margin: 0;
    padding: 0;
  }

  .section {
    padding: 4px 20px 2px;
    font-size: 0.75em;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--text-faint);
  }

  .empty {
    padding: 18px 20px;
    border-top: 1px solid var(--border);
    color: var(--text-dim);
  }

  .empty .hint {
    font-size: 0.85em;
    color: var(--text-faint);
    margin-top: 4px;
  }

  .confirm {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 10px 16px;
    border-top: 1px solid var(--border);
    background: rgba(var(--accent-rgb), 0.12);
  }

  .confirm.dangerous {
    background: color-mix(in srgb, var(--error) 18%, transparent);
  }

  .confirm.dangerous strong {
    color: var(--error);
  }

  .confirm .prompt {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .confirm .keys {
    font-size: 0.8em;
    color: var(--text-dim);
  }

  .footer {
    display: flex;
    align-items: center;
    gap: 10px;
    height: 34px;
    padding: 0 14px;
    border-top: 1px solid var(--border);
    font-size: 0.78em;
    color: var(--text-faint);
  }

  .problem {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    color: var(--warning);
  }

  .toast.info {
    color: var(--ok);
  }

  .toast.error {
    color: var(--error);
  }

  .spacer {
    flex: 1;
  }

  .hints kbd {
    margin-left: 6px;
  }
</style>

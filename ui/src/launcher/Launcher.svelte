<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { Search, LoaderCircle, TriangleAlert, Settings as SettingsIcon } from '@lucide/svelte';
  import { api, isExecError, onAiEvent, onConfigChanged, onHidden, onSearchUpdate, onShown, onStatusChanged } from '../lib/ipc';
  import { actionLabel, aiErrorText, hotkeyErrorText, providerErrorText, setLanguage, t } from '../lib/i18n';
  import { applyTheme } from '../lib/theme';
  import type { Action, AiFailure, AiTool, ExecError, Ranked, SearchUpdate, StatusLine, UiState } from '../lib/types';
  import ActionPanel from './ActionPanel.svelte';
  import AnswerView from './AnswerView.svelte';
  import {
    addFollowUp,
    applyAiEvent,
    askOf,
    assignConversation,
    confirmFollowUp,
    failLast,
    fromConversation,
    isRunning,
    startAnswer,
    type Answer,
  } from './answer';
  import Preview from './Preview.svelte';
  import ResultRow from './ResultRow.svelte';
  import { applyUpdate, canConfirm, gestureAction, keyToCommand, nextSelection, repeatsWhileHeld, runTarget } from './logic';

  /** Width from which the preview is shown next to the results without asking. */
  const WIDE = 900;

  let ui = $state<UiState | null>(null);
  let status = $state<StatusLine | null>(null);
  let query = $state('');
  let update = $state<SearchUpdate | null>(null);
  let selected = $state(0);
  /** The user moved the selection for the current input (keys or mouse): updates follow the
   *  chosen result; otherwise the top stays selected (see `nextSelection`). */
  let moved = false;
  /** The input of the last search: another one starts at the top again. */
  let searched = '';
  /** Where the pointer was last seen in the window; `null` until it moved in it after entering
   *  the window or the launcher was shown. A row that comes under a pointer that did not move
   *  (results arrive, the window grows under it) is not chosen. */
  let pointer: { x: number; y: number } | null = null;
  let panelOpen = $state(false);
  /** The result whose actions the open panel shows. */
  let panelFor: string | null = null;
  let detailsOpen = $state(false);
  let altHeld = $state(false);
  let toast = $state<{ text: string; tone: 'info' | 'error' } | null>(null);
  let confirm = $state<{
    itemId: string;
    actionId: string;
    token: string;
    prompt: string;
    dangerous: boolean;
    /** When the question appeared or, if Enter was still down then, when Enter was released. */
    armedAt: number;
    /** Enter was down when the question appeared; it must be released before it confirms. */
    needsRelease: boolean;
  } | null>(null);
  /** An action is running; further Enter presses wait for it. */
  let executing = $state(false);
  /** The answer view (a conversation with Claude Code or Codex) replaces the results. */
  let answer = $state<Answer | null>(null);
  /** The conversation can be continued in a terminal. */
  let answerTerminal = $state(false);
  let enterDown = false;
  let input = $state<HTMLInputElement>();
  let root = $state<HTMLElement>();
  /** The height the window can have on its monitor (logical pixels; 0 until the backend says). */
  let available = $state(0);
  /** Everything but the part that fills (`data-fill`: the list with the preview, or the answer
   *  of an AI tool): search box, notices, details, footer, borders. */
  let chrome = $state(0);
  /** `base` (the height in result rows), and no more than leaves room for the rest on the
   *  monitor. */
  function fillMax(base: string): string {
    return available > 0 ? `min(${base}, ${Math.max(available - chrome, 60)}px)` : base;
  }
  const listMax = $derived(fillMax(`calc(var(--row-height) * ${ui?.visible_results ?? 8} + 12px)`));
  const answerMax = $derived(fillMax(`calc(var(--row-height) * ${ui?.visible_results ?? 8} + 40px)`));

  /** Measures what does not fill and asks for the window height; the backend answers with the
   *  height the monitor allows. */
  function measure(): void {
    if (!root) return;
    const height = root.getBoundingClientRect().height;
    // The filling part without its borders: they count to the rest.
    const fill = root.querySelector<HTMLElement>('[data-fill]');
    let filled = 0;
    if (fill) {
      const style = getComputedStyle(fill);
      const borders = (parseFloat(style.borderTopWidth) || 0) + (parseFloat(style.borderBottomWidth) || 0);
      filled = fill.getBoundingClientRect().height - borders;
    }
    chrome = Math.ceil(height - filled);
    void api
      .resize(Math.ceil(height))
      .then((a) => {
        if (typeof a === 'number' && a > 0) available = a;
      })
      .catch(() => {});
  }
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
  const wide = $derived(windowWidth >= WIDE);
  const showPreview = $derived(
    Boolean(current?.item.preview) && ((Boolean(ui?.preview) && wide) || detailsOpen),
  );
  const configErrors = $derived(ui?.diagnostics.filter((d) => d.severity === 'error').length ?? 0);
  const isRecent = $derived(query.trim() === '' && items.length > 0);
  const announcement = $derived(
    update?.done ? (items.length ? t('results.count', { count: items.length }) : t('results.none')) : '',
  );

  function showToast(text: string, tone: 'info' | 'error' = 'info'): void {
    toast = { text, tone };
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => (toast = null), tone === 'error' ? 6000 : 2500);
  }

  function search(text: string): void {
    if (text !== searched) {
      moved = false;
      searched = text;
    }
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
      case 'unknown-action':
        return t('error.unknown-action');
      case 'read-only':
        return t('error.read-only', { provider: e.provider ?? '' });
      case 'not-allowed':
        return t('error.not-allowed');
      case 'audit-unavailable':
        return t('error.audit-unavailable');
      case 'platform': {
        const known = ['not-found', 'clipboard-busy', 'timeout', 'unavailable', 'failed'];
        const code = known.includes(e.code ?? '') ? e.code! : 'failed';
        const text = t(`error.platform.${code}` as Parameters<typeof t>[0], {
          target: e.target ?? '',
          detail: e.detail ?? e.message,
        });
        return code === 'failed' && e.target ? `${text} (${e.target})` : text;
      }
      case 'provider':
        return t('error.provider', { detail: e.message });
      default:
        return e.message;
    }
  }

  /** The failure of an AI command, as the backend sends it (or as text). */
  function aiFailure(e: unknown): AiFailure {
    if (typeof e === 'object' && e !== null && 'code' in e && 'message' in e) return e as AiFailure;
    return { code: 'failed', message: String(e) };
  }

  /** Enter on an "ask" result: the question goes to the program now, the answer view opens. */
  async function startAi(tool: AiTool, question: string): Promise<void> {
    panelOpen = false;
    confirm = null;
    toast = null;
    answerTerminal = false;
    answer = startAnswer(tool, question, update?.query.keyword ?? null);
    try {
      const conversation = await api.aiAsk(tool, question);
      if (answer) answer = assignConversation(answer, conversation);
    } catch (e) {
      if (answer) answer = failLast(answer, aiFailure(e));
    }
  }

  /** A follow-up is shown at once; refused by the backend, it is taken back (with its error at the
   *  follow-up box), so the next one attaches to its own question. */
  async function followUpAi(question: string): Promise<void> {
    if (!answer || answer.conversation === null) return;
    const conversation = answer.conversation;
    answer = addFollowUp(answer, question);
    let turn: number;
    try {
      turn = await api.aiFollowUp(conversation, question);
    } catch (e) {
      if (answer?.conversation === conversation) answer = failLast(answer, aiFailure(e));
      return;
    }
    if (answer?.conversation !== conversation) return;
    const confirmed = confirmFollowUp(answer, turn);
    if (confirmed) {
      answer = confirmed;
      return;
    }
    // The view does not match the backend's turns: take the backend's.
    try {
      const view = await api.aiConversation(conversation);
      if (view && answer?.conversation === conversation) answer = fromConversation(answer, view);
    } catch {
      // Without the backend's view the events still arrive; nothing better to do.
    }
  }

  function cancelAi(): void {
    if (answer?.conversation != null) void api.aiCancel(answer.conversation);
  }

  async function copyAi(what: 'answer' | 'exchange'): Promise<void> {
    if (answer?.conversation == null) return;
    try {
      await api.aiCopy(answer.conversation, what);
      showToast(t('toast.copied'));
    } catch (e) {
      showToast(aiErrorText(aiFailure(e), answer.tool), 'error');
    }
  }

  async function terminalAi(): Promise<void> {
    if (answer?.conversation == null) return;
    try {
      await api.aiOpenTerminal(answer.conversation);
    } catch (e) {
      if (answer) showToast(aiErrorText(aiFailure(e), answer.tool), 'error');
    }
  }

  /** Back to the search, with the question still in the box. */
  async function closeAnswer(): Promise<void> {
    answer = null;
    toast = null;
    search(query);
    await tick();
    input?.focus();
    input?.select();
  }

  /** A new question to the same program. */
  async function newQuestion(): Promise<void> {
    const current = answer;
    if (!current) return;
    if (isRunning(current)) cancelAi();
    answer = null;
    toast = null;
    query = `${current.keyword ?? (current.tool === 'codex' ? 'cx' : 'cc')} `;
    search(query);
    await tick();
    input?.focus();
    input?.setSelectionRange(query.length, query.length);
  }

  async function runAction(ranked: Ranked | undefined, action: Action | undefined, token: string | null = null) {
    if (!ranked || !action || executing) return;
    const ask = askOf(action);
    if (ask) {
      void startAi(ask.tool, ask.question);
      return;
    }
    panelOpen = false;
    executing = true;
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
      if (outcome.code === 'copied') showToast(t('toast.copied'));
      else if (outcome.message) showToast(outcome.message);
    } catch (e) {
      if (isExecError(e) && e.error === 'confirmation-required' && e.token) {
        confirm = {
          itemId: ranked.item.id,
          actionId: action.id,
          token: e.token,
          // "Restart: Restart?" says nothing twice: when the action is the item, ask about the item.
          prompt:
            actionLabel(action) === ranked.item.title
              ? t('confirm.prompt.self', { item: ranked.item.title })
              : t('confirm.prompt', { action: actionLabel(action), item: ranked.item.title }),
          dangerous: e.risk === 'dangerous',
          armedAt: Date.now(),
          needsRelease: enterDown,
        };
      } else if (isExecError(e)) {
        confirm = null;
        showToast(errorText(e), 'error');
      } else {
        showToast(String(e), 'error');
      }
    } finally {
      executing = false;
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
    moved = true;
    confirm = null;
  }

  function page(by: number): void {
    const step = Math.max(1, (ui?.visible_results ?? 8) - 1);
    selected = Math.min(Math.max(selected + by * step, 0), Math.max(items.length - 1, 0));
    moved = true;
    confirm = null;
  }

  /** The mouse chose row `i`, if it really moved: a move at the place where the window saw it
   *  last, or the first one after it entered the window, chooses nothing. The window records
   *  the position after the row saw the event (`trackPointer`). */
  function pointerSelect(i: number, e: MouseEvent): void {
    const last = pointer;
    if (!last || (e.clientX === last.x && e.clientY === last.y)) return;
    // The open action panel and a confirmation belong to their result: crossing other rows on
    // the way to the panel changes nothing.
    if (panelOpen || confirm !== null) return;
    if (selected !== i) {
      selected = i;
      moved = true;
    }
  }

  function trackPointer(e: MouseEvent): void {
    pointer = { x: e.clientX, y: e.clientY };
  }

  /** The pointer left the window: where it comes back in is not known yet. */
  function leavePointer(e: MouseEvent): void {
    if (e.relatedTarget === null) pointer = null;
  }

  /** Whether Enter was already down before this key event (seen in the capture phase). */
  let enterWasDown = false;

  function trackKeys(e: KeyboardEvent): void {
    enterWasDown = enterDown;
    if (e.key === 'Enter') enterDown = true;
  }

  function onkeydown(e: KeyboardEvent): void {
    altHeld = e.altKey;
    const wasDown = enterWasDown;
    if (answer) return; // the answer view handles its own keys
    if (panelOpen) return; // the panel handles its own keys
    if (confirm) {
      if (e.key === 'Enter') {
        e.preventDefault();
        // A held or bouncing Enter must not answer the question it just raised.
        if (!e.repeat && !wasDown && canConfirm(confirm, Date.now(), executing)) confirmNow();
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
    if (cmd.type === 'none') return;
    if (e.repeat && !repeatsWhileHeld(cmd)) {
      // A held key runs, toggles or forgets once; only moving the selection repeats.
      e.preventDefault();
      return;
    }
    switch (cmd.type) {
      case 'move':
        move(cmd.by);
        break;
      case 'page':
        page(cmd.by);
        break;
      case 'run':
        // Ctrl/Shift+Enter run the action the result names for them, else the second/third; there
        // is no fallback to the first.
        void runAction(current, current && runTarget(current.item, cmd.action));
        break;
      case 'details':
        detailsOpen = !detailsOpen;
        break;
      case 'run-nth': {
        const r = items[cmd.index];
        if (r) {
          selected = cmd.index;
          moved = true;
          void runAction(r, r.item.actions[0]);
        }
        break;
      }
      case 'toggle-actions':
        if (current && current.item.actions.length > 0) panelOpen = !panelOpen;
        panelFor = panelOpen ? (current?.item.id ?? null) : null;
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
    if (e.key === 'Enter') {
      enterDown = false;
      if (confirm?.needsRelease) confirm = { ...confirm, needsRelease: false, armedAt: Date.now() };
    }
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
    void api
      .status()
      .then((s) => (status = s))
      .catch(() => {});
    unlisten.push(
      onSearchUpdate((u) => {
        const next = applyUpdate(update, u);
        if (next !== update && next) {
          // A move made before the results of this input arrived was one on the old list.
          if (update?.query.raw !== next.query.raw) moved = false;
          // The panel's result is gone: its actions would apply to another one.
          if (panelOpen && !next.items.some((r) => r.item.id === panelFor)) {
            panelOpen = false;
            // The panel had the keyboard: typing goes to the search box again.
            void tick().then(() => input?.focus());
          }
          // Rows move: a pointer that rests where one comes now does not choose it.
          pointer = null;
          // The open action panel and a pending confirmation belong to their result: it stays
          // selected wherever it moves.
          selected = nextSelection(update, selected, next, moved || panelOpen || confirm !== null);
          update = next;
        }
      }),
      onAiEvent((e) => {
        if (!answer) return;
        answer = applyAiEvent(answer, e);
        // The backend says whether the terminal is possible: after an answer, and again after a
        // failure (a forbidden tool drops the session).
        if ((e.type === 'done' || e.type === 'failed') && e.conversation === answer.conversation) {
          void api
            .aiConversation(e.conversation)
            .then((v) => (answerTerminal = v?.terminal ?? false))
            .catch(() => (answerTerminal = false));
        }
      }),
      onShown((s) => {
        // Shown again, perhaps on another monitor: how much room there is is asked anew.
        measure();
        // A running answer is shown again; a finished one stays until the launcher resets.
        if (answer && (s.reset || s.query) && !isRunning(answer)) answer = null;
        if (answer) {
          // Back to the conversation: the follow-up box takes the keyboard again.
          void tick().then(() => root?.querySelector<HTMLInputElement>('.followup input:not(:disabled)')?.focus());
          return;
        }
        if (s.reset) {
          query = s.query ?? '';
          selected = 0;
          moved = false;
        }
        pointer = null;
        // Hiding cancelled the last search; results and states may be outdated. The selection is
        // kept when the same results come back.
        search(query);
        void tick().then(() => {
          input?.focus();
          input?.select();
        });
      }),
      onHidden(() => {
        panelOpen = false;
        pointer = null;
        confirm = null;
        altHeld = false;
        enterDown = false;
      }),
      onStatusChanged((s) => {
        status = s;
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
      measure();
      windowWidth = window.innerWidth;
    });
    if (root) observer.observe(root);
    return () => {
      observer.disconnect();
      for (const u of unlisten) void u.then((f) => f());
    };
  });
</script>

<svelte:window
  onkeydowncapture={trackKeys}
  {onkeydown}
  {onkeyup}
  onmousemove={trackPointer}
  onmouseout={leavePointer}
  onblur={() => {
    altHeld = false;
    enterDown = false;
  }}
/>

<main class="launcher" class:alt-held={altHeld} bind:this={root}>
  {#if answer}
    <AnswerView
      {answer}
      terminal={answerTerminal}
      rows={ui?.visible_results ?? 8}
      maxHeight={available > 0 ? answerMax : null}
      {toast}
      onback={() => void closeAnswer()}
      oncancel={cancelAi}
      onfollowup={(q) => void followUpAi(q)}
      oncopy={(what) => void copyAi(what)}
      onterminal={() => void terminalAi()}
      onnew={() => void newQuestion()}
    />
  {:else}
  <header class="bar">
    <span class="search-icon" aria-hidden="true">
      {#if pending}<LoaderCircle size={20} class="spin" />{:else}<Search size={20} />{/if}
    </span>
    {#each scope as s, i (i)}<span class="scope">{s}</span>{/each}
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
    <button class="icon-button" title="{t('settings.open')} (Ctrl+,)" aria-label={t('settings.open')} onclick={() => api.openSettings()}>
      <SettingsIcon size={16} />
    </button>
  </header>

  {#if ui?.status_line && status && !status.empty}
    {@const problems = status.degraded + status.down}
    <button
      class="status-line {status.worst ?? 'unknown'}"
      title={status.problems.map((p) => `${p.source}: ${p.title}${p.detail ? ` – ${p.detail}` : ''}`).join('\n')}
      onclick={() => {
        query = '!';
        search(query);
        input?.focus();
      }}
      aria-label={t('status.show')}
    >
      <span class="dot" aria-hidden="true"></span>
      <span>
        {problems > 0
          ? t('status.problems', { count: problems })
          : status.unknown > 0
            ? t('status.unknown', { count: status.unknown })
            : t('status.fine')}
      </span>
      {#if problems > 0 && status.problems[0]}
        <span class="first">{status.problems[0].title}{status.problems[0].detail ? ` – ${status.problems[0].detail}` : ''}</span>
      {/if}
      <span class="spacer"></span>
      <span class="counts">{t('status.counts', { ok: status.ok, degraded: status.degraded, down: status.down })}</span>
    </button>
  {/if}

  {#if ui?.hotkey_error || configErrors > 0}
    <div class="notice" role="status">
      <TriangleAlert size={14} />
      {#if ui?.hotkey_error}<span>{hotkeyErrorText(ui.hotkey_error)}</span>{/if}
      {#if configErrors > 0}
        <button class="link" onclick={() => api.openSettings('diagnostics')}>{t('config.errors', { count: configErrors })}</button>
      {/if}
    </div>
  {/if}

  <!-- Always present, so screen readers announce the changing count. -->
  <div class="sr-only" aria-live="polite">{announcement}</div>

  {#if items.length > 0}
    <!-- The list and the preview are at most `visible_results` rows tall; a longer preview
         (a long note) scrolls inside, so the window never grows past it. -->
    <div class="body" data-fill class:with-preview={showPreview} style:--list-max={listMax}>
      <div class="results">
        {#if isRecent}<div class="section">{t('search.recent')}</div>{/if}
        {#if update?.fallback}<div class="section">{t('search.fallback')}</div>{/if}
        <ul id="results" role="listbox" bind:this={list}>
          {#each items as ranked, i (ranked.item.id)}
            <ResultRow
              {ranked}
              query={update?.query.text ?? ''}
              selected={i === selected}
              index={i}
              onselect={(e) => pointerSelect(i, e)}
              onrun={() => runAction(ranked, gestureAction(ranked.item, 'click'))}
              onmiddle={() => runAction(ranked, gestureAction(ranked.item, 'middle_click'))}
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

  {#if detailsOpen && problems.length > 0}
    <section class="problems" aria-label={t('problems.title')}>
      <h2>{t('problems.title')}</h2>
      <ul>
        {#each problems as p (p.id)}
          <li><strong>{p.name}</strong>: {p.state === 'failed' ? providerErrorText(p.error) : t('provider.timeout')}</li>
        {/each}
      </ul>
    </section>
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
          <button class="problem" title={p.state === 'failed' ? providerErrorText(p.error) : t('provider.timeout')} onclick={() => (detailsOpen = !detailsOpen)} aria-expanded={detailsOpen}>
            <TriangleAlert size={12} />{p.name}: {p.state === 'failed' ? t('provider.failed') : t('provider.timeout')}
          </button>
        {/each}
      {/if}
      <span class="spacer"></span>
      <span class="hints">
        <kbd>↑↓</kbd> {t('hint.navigate')} <kbd>↵</kbd> {t('hint.run')} <kbd>Tab</kbd> {t('hint.actions')}
        <kbd>Ctrl+I</kbd> {t('hint.details')} <kbd>?</kbd> {t('hint.help')}
      </span>
    </footer>
  {/if}

  {#if panelOpen && current}
    <ActionPanel
      actions={current.item.actions}
      gestures={current.item.gestures}
      onrun={(a) => runAction(current, a)}
      onclose={() => {
        panelOpen = false;
        input?.focus();
      }}
    />
  {/if}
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
    flex: none;
    display: flex;
    align-items: center;
    gap: 10px;
    height: 48px;
    padding: 0 16px;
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
    font-size: calc(12px * var(--font-scale));
    font-weight: 600;
    padding: 3px 10px;
    border-radius: 999px;
    background: var(--accent);
    color: var(--accent-text);
  }

  .query {
    flex: 1;
    min-width: 0;
    height: 100%;
    padding: 0;
    border: none;
    outline: none;
    background: transparent;
    font-size: calc(16px * var(--font-scale));
  }

  .query::placeholder {
    color: var(--text-faint);
  }

  .icon-button {
    flex: none;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: var(--control-height);
    height: var(--control-height);
    padding: 0;
    border: none;
    border-radius: var(--radius-sm);
    background: none;
    color: var(--text-dim);
    cursor: pointer;
  }

  .icon-button:hover {
    background: var(--surface-hover);
    color: var(--text);
  }

  .icon-button:active {
    background: var(--pressed);
  }

  .icon-button:focus-visible,
  .problem:focus-visible,
  .link:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }

  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }

  .problems {
    /* Many failing sources scroll here instead of growing the window. */
    flex: none;
    max-height: calc(var(--row-height) * 3);
    overflow-y: auto;
    padding: 8px 16px;
    border-top: 1px solid var(--border-fine);
    font-size: calc(12px * var(--font-scale));
  }

  .problems h2 {
    margin: 0 0 4px;
    font-size: 1em;
    font-weight: 600;
    color: var(--warning);
  }

  .problems ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .problems li {
    overflow-wrap: anywhere;
    color: var(--text-dim);
  }

  .problems strong {
    font-weight: 600;
    color: var(--text);
  }

  .status-line {
    flex: none;
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    height: 30px;
    padding: 0 16px;
    border: none;
    border-top: 1px solid var(--border-fine);
    background: none;
    font: inherit;
    font-size: calc(12px * var(--font-scale));
    color: var(--text-dim);
    text-align: left;
    white-space: nowrap;
    cursor: pointer;
  }

  .status-line:hover,
  .status-line:focus-visible {
    background: var(--surface-hover);
    outline: none;
  }

  .status-line .dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--text-faint);
    flex: none;
  }

  .status-line.ok .dot {
    background: var(--ok);
  }

  .status-line.degraded .dot {
    background: var(--warning);
  }

  .status-line.down .dot {
    background: var(--error);
  }

  .status-line .first {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--text);
  }

  .status-line .counts {
    flex: none;
    color: var(--text-faint);
  }

  .notice {
    flex: none;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 8px;
    min-height: 30px;
    padding: 4px 16px;
    font-size: calc(12px * var(--font-scale));
    color: var(--warning);
    border-top: 1px solid var(--border-fine);
  }

  .link {
    border: none;
    background: none;
    padding: 0;
    font: inherit;
    color: inherit;
    text-decoration: underline;
    text-underline-offset: 2px;
    cursor: pointer;
  }

  .body {
    display: grid;
    grid-template-columns: 1fr;
    border-top: 1px solid var(--border-fine);
  }

  .body.with-preview {
    grid-template-columns: 3fr 2fr;
  }

  .results {
    min-width: 0;
    max-height: var(--list-max);
    overflow-y: auto;
    padding: 6px 0;
  }

  ul {
    margin: 0;
    padding: 0;
  }

  .section {
    padding: 8px 20px 4px;
    font-size: calc(11px * var(--font-scale));
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--text-dim);
  }

  .empty {
    flex: none;
    padding: 16px 20px;
    border-top: 1px solid var(--border-fine);
    color: var(--text-dim);
  }

  .empty .hint {
    margin-top: 4px;
    font-size: calc(12px * var(--font-scale));
    color: var(--text-faint);
  }

  .confirm {
    flex: none;
    display: flex;
    align-items: center;
    gap: 10px;
    height: 40px;
    padding: 0 16px;
    border-top: 1px solid var(--border-fine);
    background: var(--raised);
  }

  .confirm.dangerous {
    background: var(--error-bg);
  }

  .confirm strong {
    flex: none;
    font-weight: 600;
    white-space: nowrap;
  }

  .confirm.dangerous strong {
    color: var(--error);
  }

  .confirm .prompt {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .confirm .keys {
    flex: none;
    font-size: calc(12px * var(--font-scale));
    color: var(--text-dim);
    white-space: nowrap;
  }

  .footer {
    flex: none;
    display: flex;
    align-items: center;
    gap: 8px;
    height: 30px;
    padding: 0 16px;
    border-top: 1px solid var(--border-fine);
    font-size: calc(12px * var(--font-scale));
    color: var(--text-dim);
    white-space: nowrap;
  }

  .problem {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 0;
    border: none;
    background: none;
    font: inherit;
    color: var(--warning);
    cursor: pointer;
  }

  .toast {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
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

  .hints {
    display: flex;
    align-items: center;
    gap: 5px;
  }
</style>

<script lang="ts">
  // The answer of Claude Code or Codex: the conversation so far, streamed, as sanitised Markdown;
  // a follow-up box; copy, terminal and new question. Esc cancels a running answer, then goes back.
  import { onDestroy, tick, untrack } from 'svelte';
  import { ArrowLeft, Copy, LoaderCircle, MessageSquarePlus, Sparkles, SquareTerminal, TriangleAlert } from '@lucide/svelte';
  import { aiErrorText, aiToolName, aiWarningText, t } from '../lib/i18n';
  import { renderMarkdown } from '../lib/markdown';
  import { hasAnswer, isRunning, type Answer } from './answer';

  let {
    answer,
    terminal = false,
    rows = 8,
    maxHeight = null,
    toast = null,
    onback,
    oncancel,
    onfollowup,
    oncopy,
    onterminal,
    onnew,
  }: {
    answer: Answer;
    /** "Open in terminal" is possible (the program kept a session). */
    terminal?: boolean;
    /** Height of the answer area in result rows. */
    rows?: number;
    /** A tighter limit of the answer area (CSS length) when the monitor has less room. */
    maxHeight?: string | null;
    toast?: { text: string; tone: 'info' | 'error' } | null;
    onback: () => void;
    oncancel: () => void;
    onfollowup: (question: string) => void;
    oncopy: (what: 'answer' | 'exchange') => void;
    onterminal: () => void;
    onnew: () => void;
  } = $props();

  /** Pause between two renderings of a streaming answer (Markdown is parsed again each time). */
  const RENDER_EVERY_MS = 80;

  let followUp = $state('');
  let input = $state<HTMLInputElement>();
  let log = $state<HTMLElement>();
  /** The rendered text of the running answer: of exchange `index`, at most RENDER_EVERY_MS old. */
  let streamed = $state<{ index: number; text: string }>({ index: -1, text: '' });
  let timer: ReturnType<typeof setTimeout> | undefined;

  const running = $derived(isRunning(answer));
  const name = $derived(aiToolName(answer.tool));
  const last = $derived(answer.exchanges.length - 1);
  const copyable = $derived(hasAnswer(answer));

  // The running answer is rendered at most every RENDER_EVERY_MS; finished ones at once. A new
  // exchange starts from its own text at once, never from the one before it.
  $effect(() => {
    const index = last;
    const text = answer.exchanges[index]?.answer ?? '';
    const current = untrack(() => streamed.index);
    if (!running || current !== index) {
      clearTimeout(timer);
      timer = undefined;
      streamed = { index, text };
      return;
    }
    if (timer === undefined) {
      timer = setTimeout(() => {
        timer = undefined;
        const i = answer.exchanges.length - 1;
        streamed = { index: i, text: answer.exchanges[i]?.answer ?? '' };
      }, RENDER_EVERY_MS);
    }
  });

  onDestroy(() => clearTimeout(timer));

  /** The text shown for exchange `index`: the throttled copy for the running one. */
  function shown(index: number, text: string): string {
    return index === last && streamed.index === last ? streamed.text : text;
  }

  // A refused follow-up comes back into the box (unless something new was typed meanwhile).
  let restored: Answer['refused'] = null;
  $effect(() => {
    const refused = answer.refused;
    if (refused && refused !== restored) {
      restored = refused;
      if (untrack(() => followUp) === '') followUp = refused.question;
    }
  });

  // Follow the answer while it grows, unless the user scrolled up to read.
  let pinned = true;
  function onscroll(): void {
    if (!log) return;
    pinned = log.scrollHeight - log.scrollTop - log.clientHeight < 40;
  }
  $effect(() => {
    void streamed.text;
    void answer.exchanges.length;
    if (pinned)
      void tick().then(() => {
        if (log) log.scrollTop = log.scrollHeight;
      });
  });

  // When an answer is complete, the follow-up box takes the keyboard.
  $effect(() => {
    if (!running) void tick().then(() => input?.focus());
  });

  function hasSelection(): boolean {
    const page = window.getSelection()?.toString() ?? '';
    const box = input ? input.selectionStart !== input.selectionEnd : false;
    return page !== '' || box;
  }

  function send(): void {
    const q = followUp.trim();
    if (!q || running) return;
    followUp = '';
    pinned = true;
    onfollowup(q);
  }

  function onkeydown(e: KeyboardEvent): void {
    const key = e.key.toLowerCase();
    if (e.key === 'Escape') {
      e.preventDefault();
      if (e.repeat) return;
      if (running) oncancel();
      else onback();
      return;
    }
    if (e.key === 'Enter' && !e.ctrlKey && !e.altKey && document.activeElement === input) {
      e.preventDefault();
      if (!e.repeat) send();
      return;
    }
    if (!e.ctrlKey || e.altKey || e.repeat) return;
    if (key === 'c' && e.shiftKey) {
      e.preventDefault();
      if (copyable) oncopy('exchange');
    } else if (key === 'c' && !hasSelection()) {
      e.preventDefault();
      if (copyable) oncopy('answer');
    } else if (key === 't' && !e.shiftKey) {
      e.preventDefault();
      if (terminal && !running) onterminal();
    } else if (key === 'n' && !e.shiftKey) {
      e.preventDefault();
      onnew();
    }
  }
</script>

<svelte:window {onkeydown} />

<section class="answer" aria-label={t('ai.answer', { tool: name })} aria-busy={running}>
  <header class="head">
    <button class="icon-button" onclick={() => (running ? oncancel() : onback())} title={running ? `${t('ai.cancel')} (Esc)` : `${t('ai.back')} (Esc)`} aria-label={running ? t('ai.cancel') : t('ai.back')}>
      <ArrowLeft size={16} />
    </button>
    <Sparkles size={18} />
    <span class="tool">{name}</span>
    <span class="account">{t('ai.account', { tool: name })}</span>
    <span class="spacer"></span>
    {#if running}
      <span class="busy" role="status"><LoaderCircle size={14} class="spin" /> {t('ai.busy', { tool: name })} · {t('ai.busy.hint')}</span>
    {/if}
  </header>

  <div class="log" data-fill bind:this={log} {onscroll} style:max-height={maxHeight ?? `calc(var(--row-height) * ${rows} + 40px)`}>
    {#each answer.exchanges as e, i (i)}
      <div class="question">{e.question}</div>
      {#if e.answer || shown(i, e.answer)}
        <!-- Sanitised by renderMarkdown: text elements only, nothing that loads, links as text. -->
        <div class="md">{@html renderMarkdown(shown(i, e.answer))}</div>
      {:else if e.status === 'running'}
        <p class="muted">{t('ai.waiting')}</p>
      {/if}
      {#if e.status === 'failed' && e.error}
        <p class="error" role="alert"><TriangleAlert size={14} /> {aiErrorText(e.error, answer.tool)}</p>
      {/if}
    {/each}
    {#each answer.warnings as w, i (i)}
      <p class="warning"><TriangleAlert size={12} /> {aiWarningText(w.code, w.text)}</p>
    {/each}
  </div>

  <div class="followup">
    {#if answer.refused}
      <p class="error refused" role="alert"><TriangleAlert size={14} /> {aiErrorText(answer.refused.error, answer.tool)}</p>
    {/if}
    <input
      bind:this={input}
      bind:value={followUp}
      type="text"
      spellcheck="false"
      autocomplete="off"
      placeholder={t('ai.followup', { tool: name })}
      aria-label={t('ai.followup.label')}
      disabled={running}
    />
  </div>

  <footer class="footer">
    {#if toast}
      <span class="toast {toast.tone}" role="status">{toast.text}</span>
    {/if}
    <span class="spacer"></span>
    <button class="action" onclick={() => oncopy('answer')} disabled={!copyable}><Copy size={12} /> {t('ai.copy')} <kbd>Ctrl+C</kbd></button>
    <button class="action" onclick={() => oncopy('exchange')} disabled={!copyable}>{t('ai.copy-all')} <kbd>Ctrl+Shift+C</kbd></button>
    {#if terminal}
      <button class="action" onclick={onterminal} disabled={running}><SquareTerminal size={12} /> {t('ai.terminal')} <kbd>Ctrl+T</kbd></button>
    {/if}
    <button class="action" onclick={onnew}><MessageSquarePlus size={12} /> {t('ai.new')} <kbd>Ctrl+N</kbd></button>
  </footer>
</section>

<style>
  .answer {
    display: flex;
    flex-direction: column;
  }

  .head {
    flex: none;
    display: flex;
    align-items: center;
    gap: 10px;
    height: 44px;
    padding: 0 12px;
    color: var(--text);
    white-space: nowrap;
  }

  .head .tool {
    font-weight: 600;
  }

  .head .account {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    font-size: calc(12px * var(--font-scale));
    color: var(--text-dim);
  }

  .busy {
    flex: none;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: calc(12px * var(--font-scale));
    color: var(--text-dim);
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
    color: var(--text);
    cursor: pointer;
  }

  .icon-button:hover,
  .icon-button:focus-visible {
    background: var(--surface-hover);
    outline: none;
  }

  .icon-button:active {
    background: var(--pressed);
  }

  .log {
    display: flex;
    flex-direction: column;
    gap: 12px;
    overflow-y: auto;
    padding: 14px 18px;
    border-top: 1px solid var(--border-fine);
    user-select: text;
    /* Code blocks sit a step darker than the veil (lighter in the light theme). */
    --code-block: rgba(0, 0, 0, 0.28);
  }

  :global(:root[data-theme='light']) .log {
    --code-block: var(--raised);
  }

  .question {
    flex: none;
    align-self: flex-end;
    max-width: 80%;
    padding: 8px 12px;
    border-radius: 12px 12px var(--radius-xs) 12px;
    background: var(--surface-hover);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .md {
    flex: none;
    line-height: 1.5;
    overflow-wrap: anywhere;
  }

  .md :global(p),
  .md :global(ul),
  .md :global(ol) {
    margin: 0 0 8px;
  }

  .md :global(ul),
  .md :global(ol) {
    padding-left: 18px;
  }

  .md :global(li) {
    margin: 2px 0;
  }

  .md > :global(:last-child) {
    margin-bottom: 0;
  }

  .md :global(pre) {
    margin: 0 0 8px;
    padding: 10px 12px;
    border: 1px solid var(--border-fine);
    border-radius: var(--radius);
    background: var(--code-block);
    overflow-x: auto;
    font-family: var(--font-mono);
    font-size: calc(12px * var(--font-scale));
    line-height: 1.55;
  }

  .md :global(code) {
    font-family: var(--font-mono);
    font-size: calc(12px * var(--font-scale));
    background: var(--raised);
    padding: 0 4px;
    border-radius: var(--radius-xs);
  }

  .md :global(pre code) {
    padding: 0;
    background: none;
  }

  .md :global(h1),
  .md :global(h2),
  .md :global(h3) {
    font-size: calc(15px * var(--font-scale));
    font-weight: 600;
    margin: 0 0 8px;
  }

  .md :global(h4),
  .md :global(h5),
  .md :global(h6) {
    font-size: calc(13px * var(--font-scale));
    font-weight: 600;
    margin: 12px 0 4px;
  }

  .md :global(.link) {
    color: var(--text);
    text-decoration: underline dotted;
  }

  .muted {
    margin: 0;
    color: var(--text-faint);
  }

  .error,
  .warning {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0;
    font-size: calc(12px * var(--font-scale));
  }

  .error {
    color: var(--error);
  }

  .warning {
    color: var(--warning);
  }

  .followup {
    flex: none;
    padding: 10px 14px;
    border-top: 1px solid var(--border-fine);
  }

  .refused {
    margin: 0 0 6px;
  }

  .followup input {
    display: block;
    width: 100%;
    height: var(--control-height);
    padding: 0 8px;
    border: 1px solid var(--field-border);
    border-radius: var(--radius-sm);
    outline: none;
    background: var(--field);
  }

  .followup input:hover:not(:disabled) {
    border-color: var(--field-border-hover);
  }

  .followup input:focus-visible {
    border-color: var(--border-strong);
  }

  .followup input:disabled {
    opacity: 0.55;
  }

  .followup input::placeholder {
    color: var(--text-faint);
  }

  .footer {
    flex: none;
    display: flex;
    align-items: center;
    gap: 2px;
    min-height: 34px;
    padding: 0 6px 0 14px;
    border-top: 1px solid var(--border-fine);
    font-size: calc(12px * var(--font-scale));
    color: var(--text-dim);
    white-space: nowrap;
  }

  .action {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: var(--control-height);
    padding: 0 5px;
    border: none;
    border-radius: var(--radius-sm);
    background: none;
    font: inherit;
    font-size: calc(11.5px * var(--font-scale));
    color: var(--text-dim);
    cursor: pointer;
  }

  .action:hover:not(:disabled),
  .action:focus-visible {
    background: var(--surface-hover);
    color: var(--text);
    outline: none;
  }

  .action:active:not(:disabled) {
    background: var(--pressed);
  }

  .action:disabled {
    opacity: 0.45;
    cursor: default;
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
</style>

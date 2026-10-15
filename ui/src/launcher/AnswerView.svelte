<script lang="ts">
  // The answer of Claude Code or Codex: the conversation so far, streamed, as sanitised Markdown;
  // a follow-up box; copy, terminal and new question. Esc cancels a running answer, then goes back.
  import { onDestroy, tick } from 'svelte';
  import { ArrowLeft, Copy, LoaderCircle, MessageSquarePlus, Sparkles, SquareTerminal, TriangleAlert } from '@lucide/svelte';
  import { aiErrorText, aiToolName, aiWarningText, t } from '../lib/i18n';
  import { renderMarkdown } from '../lib/markdown';
  import { hasAnswer, isRunning, type Answer } from './answer';

  let {
    answer,
    terminal = false,
    rows = 8,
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
  let streamed = $state('');
  let timer: ReturnType<typeof setTimeout> | undefined;

  const running = $derived(isRunning(answer));
  const name = $derived(aiToolName(answer.tool));
  const last = $derived(answer.exchanges.length - 1);
  const copyable = $derived(hasAnswer(answer));

  // The running answer is rendered at most every RENDER_EVERY_MS; finished ones at once.
  $effect(() => {
    const text = answer.exchanges[last]?.answer ?? '';
    if (!running) {
      clearTimeout(timer);
      timer = undefined;
      streamed = text;
      return;
    }
    if (timer === undefined) {
      timer = setTimeout(() => {
        timer = undefined;
        streamed = answer.exchanges[answer.exchanges.length - 1]?.answer ?? '';
      }, RENDER_EVERY_MS);
    }
  });

  onDestroy(() => clearTimeout(timer));

  function html(index: number, text: string): string {
    return renderMarkdown(index === last ? streamed : text);
  }

  // Follow the answer while it grows, unless the user scrolled up to read.
  let pinned = true;
  function onscroll(): void {
    if (!log) return;
    pinned = log.scrollHeight - log.scrollTop - log.clientHeight < 40;
  }
  $effect(() => {
    void streamed;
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

  <div class="log" bind:this={log} {onscroll} style:max-height="calc(var(--row-height) * {rows} + 40px)">
    {#each answer.exchanges as e, i (i)}
      <div class="question">{e.question}</div>
      {#if e.answer || (i === last && streamed)}
        <!-- Sanitised by renderMarkdown: no raw HTML, no scripts, links reduced to text. -->
        <div class="md">{@html html(i, e.answer)}</div>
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
    display: flex;
    align-items: center;
    gap: 8px;
    height: 48px;
    padding: 0 14px;
    color: var(--text-dim);
  }

  .head .tool {
    color: var(--text);
    font-weight: 600;
  }

  .head .account {
    font-size: 0.78em;
    color: var(--text-faint);
  }

  .busy {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 0.8em;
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

  .icon-button:hover,
  .icon-button:focus-visible {
    background: var(--surface-hover);
    color: var(--text);
    outline: none;
  }

  .log {
    overflow-y: auto;
    padding: 4px 18px 10px;
    border-top: 1px solid var(--border);
    user-select: text;
  }

  .question {
    margin: 12px 0 6px;
    padding: 6px 10px;
    border-radius: var(--radius-sm);
    background: var(--surface);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .md {
    line-height: 1.5;
    overflow-wrap: anywhere;
  }

  .md :global(pre) {
    padding: 8px 10px;
    border-radius: var(--radius-sm);
    background: var(--surface);
    overflow-x: auto;
    font-family: var(--font-mono);
  }

  .md :global(code) {
    font-family: var(--font-mono);
    background: var(--surface);
    padding: 1px 4px;
    border-radius: 4px;
  }

  .md :global(pre code) {
    padding: 0;
    background: none;
  }

  .md :global(h1),
  .md :global(h2),
  .md :global(h3) {
    font-size: 1em;
    margin: 0.8em 0 0.3em;
  }

  .md :global(.link) {
    color: var(--accent);
    text-decoration: underline dotted;
  }

  .muted {
    color: var(--text-faint);
  }

  .error,
  .warning {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 8px 0 0;
    font-size: 0.9em;
  }

  .error {
    color: var(--error);
  }

  .warning {
    font-size: 0.8em;
    color: var(--warning);
  }

  .followup {
    padding: 8px 14px;
    border-top: 1px solid var(--border);
  }

  .followup input {
    width: 100%;
    border: none;
    outline: none;
    background: transparent;
    font-size: 1em;
  }

  .followup input::placeholder {
    color: var(--text-faint);
  }

  .footer {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 34px;
    padding: 0 14px;
    border-top: 1px solid var(--border);
    font-size: 0.78em;
    color: var(--text-faint);
  }

  .action {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 3px 6px;
    border: none;
    border-radius: var(--radius-sm);
    background: none;
    font: inherit;
    color: inherit;
    cursor: pointer;
  }

  .action:hover:not(:disabled),
  .action:focus-visible {
    background: var(--surface-hover);
    color: var(--text);
    outline: none;
  }

  .action:disabled {
    opacity: 0.5;
    cursor: default;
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

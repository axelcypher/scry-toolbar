<script lang="ts">
  import Icon from '../lib/Icon.svelte';
  import { actionLabel } from '../lib/i18n';
  import type { Ranked } from '../lib/types';
  import { highlight } from './logic';

  let {
    ranked,
    query,
    selected,
    index,
    onselect,
    onrun,
    onmiddle,
  }: {
    ranked: Ranked;
    query: string;
    selected: boolean;
    index: number;
    /** The pointer moved over the row. */
    onselect: (e: MouseEvent) => void;
    /** A click on the row. */
    onrun: () => void;
    /** A click with the middle button (the mouse wheel). */
    onmiddle: () => void;
  } = $props();

  const item = $derived(ranked.item);
  const primary = $derived(item.actions[0]);
  const segments = $derived(highlight(item.title, query));
</script>

<li
  class="row"
  class:selected
  role="option"
  aria-selected={selected}
  id="result-{index}"
  data-id={item.id}
  onmousemove={onselect}
  onclick={onrun}
  onmousedown={(e) => {
    // The middle button would start the browser's scrolling mode.
    if (e.button === 1) e.preventDefault();
  }}
  onauxclick={(e) => {
    if (e.button !== 1) return;
    e.preventDefault();
    onmiddle();
  }}
  onkeydown={() => {}}
>
  <span class="icon"><Icon icon={item.icon} size={22} /></span>
  <span class="text">
    <span class="title">
      {#each segments as s, i (i)}{#if s.hit}<mark>{s.text}</mark>{:else}{s.text}{/if}{/each}
    </span>
    {#if item.subtitle}<span class="subtitle">{item.subtitle}</span>{/if}
  </span>
  <!-- Keyed by position: systems may send the same badge text twice. -->
  {#each item.badges ?? [] as badge, i (i)}
    <span class="badge {badge.tone}">{badge.text}</span>
  {/each}
  <span class="meta">
    {#if selected && primary}
      <span class="primary" class:danger={primary.risk === 'dangerous'}>{actionLabel(primary)} <kbd>↵</kbd></span>
    {:else if index < 9}
      <kbd class="nth">Alt+{index + 1}</kbd>
    {/if}
    <span class="provider">{ranked.provider_name}</span>
  </span>
</li>

<style>
  .row {
    display: flex;
    align-items: center;
    gap: 12px;
    height: var(--row-height);
    padding: 0 12px;
    margin: 0 6px;
    border-radius: var(--radius-sm);
    cursor: default;
    list-style: none;
    transition: background 90ms var(--ease);
  }

  .row.selected {
    background: var(--selected);
  }

  .icon {
    flex: none;
    display: inline-flex;
    width: 28px;
    justify-content: center;
    color: var(--text-dim);
  }

  .selected .icon {
    color: var(--accent);
  }

  .text {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }

  .title,
  .subtitle {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .title {
    font-weight: 500;
  }

  mark {
    background: none;
    color: var(--accent);
    font-weight: 650;
  }

  .subtitle {
    font-size: 0.86em;
    color: var(--text-dim);
  }

  .badge {
    flex: none;
    font-size: 0.75em;
    padding: 2px 8px;
    border-radius: 999px;
    background: var(--surface);
    color: var(--text-dim);
    border: 1px solid var(--border);
  }

  .badge.ok {
    color: var(--ok);
  }

  .badge.info {
    color: var(--info);
  }

  .badge.warning {
    color: var(--warning);
  }

  .badge.error {
    color: var(--error);
  }

  .meta {
    flex: none;
    display: flex;
    align-items: center;
    gap: 10px;
    font-size: 0.8em;
    color: var(--text-faint);
  }

  .primary {
    color: var(--text-dim);
  }

  .primary.danger {
    color: var(--error);
  }

  .nth {
    opacity: 0;
    transition: opacity 120ms;
  }

  :global(.alt-held) .nth {
    opacity: 1;
  }

  .provider {
    max-width: 140px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>

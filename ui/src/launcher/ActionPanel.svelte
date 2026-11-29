<script lang="ts">
  import Icon from '../lib/Icon.svelte';
  import { actionLabel, riskLabel, t } from '../lib/i18n';
  import type { Action, Gestures } from '../lib/types';
  import { actionKeys } from './logic';

  let {
    actions,
    gestures,
    onrun,
    onclose,
  }: {
    actions: Action[];
    /** The actions Ctrl/Shift+Enter run, when the result names them. */
    gestures?: Gestures;
    onrun: (action: Action) => void;
    onclose: () => void;
  } = $props();

  let filter = $state('');
  let selected = $state(0);
  let input: HTMLInputElement | undefined = $state();

  // Positions in the full list decide the default keys; ids may repeat in hand-made data.
  const visible = $derived(
    actions
      .map((action, index) => ({ action, index }))
      .filter(({ action }) => actionLabel(action).toLowerCase().includes(filter.trim().toLowerCase())),
  );

  $effect(() => {
    input?.focus();
  });

  $effect(() => {
    if (selected >= visible.length) selected = Math.max(0, visible.length - 1);
  });

  const keys = $derived(actionKeys(actions, gestures));

  function onkeydown(e: KeyboardEvent): void {
    if (e.key === 'ArrowDown') {
      selected = Math.min(selected + 1, visible.length - 1);
    } else if (e.key === 'ArrowUp') {
      selected = Math.max(selected - 1, 0);
    } else if (e.key === 'Enter') {
      const v = visible[selected];
      if (v && !e.repeat) onrun(v.action);
    } else if (e.key === 'Escape' || e.key === 'Tab') {
      // The key that opened the panel may still be held; only a new press closes it.
      if (!e.repeat) onclose();
    } else {
      return;
    }
    e.preventDefault();
    e.stopPropagation();
  }
</script>

<div class="panel" role="dialog" aria-label={t('actions.title')}>
  <input
    bind:this={input}
    bind:value={filter}
    class="filter"
    placeholder={t('actions.filter')}
    aria-label={t('actions.filter')}
    {onkeydown}
  />
  <ul role="listbox">
    {#each visible as { action, index }, i (index)}
      <li
        role="option"
        aria-selected={i === selected}
        class:selected={i === selected}
        class:danger={action.risk === 'dangerous'}
        onmousemove={() => (selected = i)}
        onclick={() => onrun(action)}
        onkeydown={() => {}}
      >
        <span class="icon"><Icon icon={action.icon ?? { type: 'builtin', value: 'play' }} size={16} /></span>
        <span class="label">{actionLabel(action)}</span>
        {#if action.risk !== 'safe'}<span class="risk">{riskLabel(action.risk)}</span>{/if}
        <kbd>{keys[index] ?? ''}</kbd>
      </li>
    {/each}
  </ul>
</div>

<style>
  .panel {
    position: absolute;
    right: 10px;
    bottom: 44px;
    width: 320px;
    max-height: 70%;
    display: flex;
    flex-direction: column;
    background: var(--bg-solid);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    box-shadow: var(--shadow);
    padding: 6px;
    z-index: 10;
    animation: pop 120ms var(--ease);
  }

  @keyframes pop {
    from {
      opacity: 0;
      transform: translateY(6px);
    }
  }

  .filter {
    border: none;
    outline: none;
    background: var(--surface);
    border-radius: var(--radius-sm);
    padding: 8px 10px;
    margin-bottom: 4px;
  }

  ul {
    margin: 0;
    padding: 0;
    overflow-y: auto;
  }

  li {
    display: flex;
    align-items: center;
    gap: 10px;
    list-style: none;
    padding: 8px 10px;
    border-radius: var(--radius-sm);
  }

  li.selected {
    background: var(--selected);
  }

  .danger .label,
  .danger .risk {
    color: var(--error);
  }

  .icon {
    display: inline-flex;
    color: var(--text-dim);
  }

  .label {
    flex: 1;
  }

  .risk {
    font-size: 0.75em;
    color: var(--warning);
  }
</style>

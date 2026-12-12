<script lang="ts">
  // The strip at the top of the page column: its free part moves the window (Tauri drag region,
  // double-click maximizes), the window buttons sit at the right as in Castellan (44 × 36,
  // close red under the pointer). The window has no Windows caption (decorations off).
  import { onMount } from 'svelte';
  import { getCurrentWindow, type Window } from '@tauri-apps/api/window';
  import { tx } from './texts';

  /** The settings window; `null` outside Tauri (tests, a page opened alone). */
  function current(): Window | null {
    try {
      return getCurrentWindow();
    } catch {
      return null;
    }
  }

  let maximized = $state(false);

  onMount(() => {
    const w = current();
    if (!w) return;
    const update = (): void => {
      w.isMaximized()
        .then((m) => (maximized = m))
        .catch(() => {});
    };
    update();
    const unlisten = w.onResized(update).catch(() => null);
    return () => void unlisten.then((f) => f?.());
  });

  // Closing goes through the backend's close request, which asks first with unsaved changes.
  const minimize = (): void => void current()?.minimize().catch(() => {});
  const toggle = (): void => void current()?.toggleMaximize().catch(() => {});
  const close = (): void => void current()?.close().catch(() => {});
</script>

<div class="window-bar">
  <div class="drag" data-tauri-drag-region></div>
  <button class="window-button" aria-label={tx('window.minimize')} title={tx('window.minimize')} onclick={minimize}>
    <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6,12 L18,12" /></svg>
  </button>
  <button
    class="window-button"
    aria-label={maximized ? tx('window.restore') : tx('window.maximize')}
    title={maximized ? tx('window.restore') : tx('window.maximize')}
    onclick={toggle}
  >
    {#if maximized}
      <svg viewBox="0 0 24 24" aria-hidden="true">
        <path
          d="M6.5,8 L14.5,8 A1.5,1.5 0 0 1 16,9.5 L16,17.5 A1.5,1.5 0 0 1 14.5,19 L6.5,19 A1.5,1.5 0 0 1 5,17.5 L5,9.5 A1.5,1.5 0 0 1 6.5,8 Z M8,8 L8,6.5 A1.5,1.5 0 0 1 9.5,5 L17.5,5 A1.5,1.5 0 0 1 19,6.5 L19,14.5 A1.5,1.5 0 0 1 17.5,16 L16,16"
        />
      </svg>
    {:else}
      <svg viewBox="0 0 24 24" aria-hidden="true">
        <path d="M7.5,6 L16.5,6 A1.5,1.5 0 0 1 18,7.5 L18,16.5 A1.5,1.5 0 0 1 16.5,18 L7.5,18 A1.5,1.5 0 0 1 6,16.5 L6,7.5 A1.5,1.5 0 0 1 7.5,6 Z" />
      </svg>
    {/if}
  </button>
  <button class="window-button close" aria-label={tx('window.close')} title={tx('window.close')} onclick={close}>
    <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M7,7 L17,17 M17,7 L7,17" /></svg>
  </button>
</div>

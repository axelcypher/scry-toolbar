<script lang="ts">
  import { t } from '../lib/i18n';
  import { renderMarkdown } from '../lib/markdown';
  import type { Preview } from '../lib/types';

  let { preview }: { preview: Preview } = $props();
</script>

<aside class="preview" aria-label={t('preview.title')}>
  {#if preview.type === 'table'}
    <dl>
      {#each preview.value as [k, v], i (i)}
        <dt>{k}</dt>
        <dd>{v}</dd>
      {/each}
    </dl>
  {:else if preview.type === 'markdown'}
    <!-- Sanitised by renderMarkdown: no raw HTML, no scripts, links reduced to text. -->
    <div class="md">{@html renderMarkdown(preview.value)}</div>
  {:else if preview.type === 'text'}
    <pre>{preview.value}</pre>
  {/if}
</aside>

<style>
  .preview {
    /* No taller than the result list next to it (set by the launcher); the rest scrolls. */
    max-height: var(--list-max, 60vh);
    box-sizing: border-box;
    padding: 12px 16px;
    overflow-y: auto;
    border-left: 1px solid var(--border);
    font-size: 0.9em;
    user-select: text;
  }

  dl {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: 6px 12px;
    margin: 0;
  }

  dt {
    color: var(--text-dim);
  }

  dd {
    margin: 0;
    word-break: break-word;
  }

  pre {
    margin: 0;
    font-family: var(--font-mono);
    white-space: pre-wrap;
    word-break: break-word;
  }

  .md :global(h1),
  .md :global(h2),
  .md :global(h3) {
    font-size: 1em;
    margin: 0.8em 0 0.3em;
  }

  .md :global(code) {
    font-family: var(--font-mono);
    background: var(--surface);
    padding: 1px 4px;
    border-radius: 4px;
  }

  .md :global(a) {
    color: var(--accent);
  }
</style>

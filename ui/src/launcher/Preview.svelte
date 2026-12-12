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
    padding: 14px 18px;
    overflow-y: auto;
    border-left: 1px solid var(--border-fine);
    font-size: calc(13px * var(--font-scale));
    user-select: text;
    /* Code blocks sit a step darker than the veil (lighter in the light theme). */
    --code-block: rgba(0, 0, 0, 0.28);
  }

  :global(:root[data-theme='light']) .preview {
    --code-block: var(--raised);
  }

  dl {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: 6px 14px;
    margin: 0;
  }

  dt {
    color: var(--text-dim);
  }

  dd {
    margin: 0;
    overflow-wrap: anywhere;
  }

  pre {
    margin: 0;
    font-family: var(--font-mono);
    font-size: calc(12px * var(--font-scale));
    white-space: pre-wrap;
    overflow-wrap: anywhere;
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

  .md :global(p) {
    margin: 0 0 8px;
  }

  .md :global(ul),
  .md :global(ol) {
    margin: 0 0 8px;
    padding-left: 18px;
  }

  .md :global(li) {
    margin: 2px 0;
  }

  .md :global(code) {
    font-family: var(--font-mono);
    font-size: calc(12px * var(--font-scale));
    background: var(--raised);
    padding: 0 4px;
    border-radius: var(--radius-xs);
  }

  .md :global(pre) {
    margin: 0 0 8px;
    padding: 10px 12px;
    font-family: var(--font-mono);
    font-size: calc(12px * var(--font-scale));
    line-height: 1.55;
    white-space: pre;
    overflow-x: auto;
    background: var(--code-block);
    border: 1px solid var(--border-fine);
    border-radius: var(--radius);
  }

  .md :global(pre code) {
    padding: 0;
    background: none;
  }

  .md :global(a) {
    color: var(--text);
    text-decoration: underline dotted;
  }
</style>

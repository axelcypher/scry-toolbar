<script lang="ts">
  // The page "AI": whether Claude Code and Codex are found (path, version), their settings, and
  // what Scry does and does not do with them.
  import { untrack } from 'svelte';
  import { RefreshCw } from '@lucide/svelte';
  import { settingsApi, type JsonSchema } from '../../lib/ipc';
  import { aiErrorText, aiToolName } from '../../lib/i18n';
  import type { AiTool, AiToolStatus } from '../../lib/types';
  import { commandErrorText } from '../messages';
  import SchemaForm from '../SchemaForm.svelte';
  import { tx } from '../texts';

  let {
    schema,
    revision,
    dirty = false,
    value = $bindable(),
  }: {
    schema: JsonSchema;
    /** Revision of the saved file: the programs are looked for again after every save. */
    revision: string | null;
    /** There are unsaved changes (the check sees the saved settings only). */
    dirty?: boolean;
    value: Record<string, unknown>;
  } = $props();

  const tools: AiTool[] = ['claude', 'codex'];
  let status = $state<AiToolStatus[] | null>(null);
  let checking = $state(false);
  let failure = $state('');

  async function check(): Promise<void> {
    if (checking) return;
    checking = true;
    failure = '';
    try {
      status = await settingsApi.aiCheck();
    } catch (e) {
      failure = tx('ai.check.failed', { error: commandErrorText(e) });
    } finally {
      checking = false;
    }
  }

  // Looked for when the page opens and after every save; nothing else re-runs the check.
  $effect(() => {
    void revision;
    untrack(() => void check());
  });

  function line(tool: AiTool): { text: string; tone: 'ok' | 'warn' | 'muted' } | null {
    const s = status?.find((x) => x.tool === tool);
    if (!s) return null;
    if (!s.enabled) return { text: tx('ai.off'), tone: 'muted' };
    if (s.program && s.version) {
      const key = s.source === 'npm-package' ? 'ai.found.npm' : 'ai.found';
      return { text: tx(key, { program: s.program, version: s.version }), tone: 'ok' };
    }
    if (s.program && s.error) {
      return { text: tx('ai.found.noversion', { program: s.program, error: aiErrorText(s.error, tool) }), tone: 'warn' };
    }
    return s.error ? { text: aiErrorText(s.error, tool), tone: 'warn' } : null;
  }
</script>

<p class="muted">{tx('ai.note.login')}</p>
<p class="muted">{tx('ai.note.subscription')}</p>

<SchemaForm schema={schema.$defs!.Ai!} type="Ai" root={schema} exclude={['claude', 'codex', 'codex_read_files']} bind:value />

<!-- Without the AI tools, the programs' settings do nothing: they are not shown. -->
{#each value.enabled === false ? [] : tools as tool (tool)}
  {@const l = line(tool)}
  {@const offered = (value[tool] as Record<string, unknown> | undefined)?.enabled !== false}
  <section class="group">
    <h2>{aiToolName(tool)}</h2>
    {#if l}<p class="status {l.tone}" role="status">{l.text}</p>{/if}
    <SchemaForm
      schema={schema.$defs!.AiTool!}
      type="AiTool"
      root={schema}
      detected={{ path: status?.find((s) => s.tool === tool)?.program ?? null }}
      bind:value={() => (value[tool] ?? {}) as Record<string, unknown>, (v) => (value = { ...value, [tool]: v })}
    />
    {#if tool === 'codex'}
      <!-- Off by default: Codex has no shell and no file access, like Claude Code. -->
      <SchemaForm schema={schema.$defs!.Ai!} type="Ai" root={schema} only={['codex_read_files']} bind:value />
      {#if offered}<p class="files {value.codex_read_files === true ? 'warn' : 'muted'}" role="note">{tx('ai.codex.files')}</p>{/if}
    {/if}
  </section>
{/each}

<p class="row">
  <button class="ghost" onclick={check} disabled={checking}>
    <RefreshCw size={14} />
    {checking ? tx('ai.checking') : tx('ai.check')}
  </button>
  {#if dirty}<span class="muted">{tx('ai.saved.only')}</span>{/if}
</p>
{#if failure}<p class="help error" role="status">{failure}</p>{/if}

<style>
  .status {
    margin: 0;
    font-size: calc(12px * var(--font-scale));
    overflow-wrap: anywhere;
  }
  .ok {
    color: var(--ok);
  }
  .warn {
    color: var(--warning);
  }
  .muted {
    color: var(--text-dim);
  }
  /* What allowing Codex to read files means: a hint, a warning once allowed. */
  .files {
    margin: 0;
    font-size: calc(12px * var(--font-scale));
  }
  .files.warn {
    padding: 10px 12px;
    border-radius: var(--radius);
    border: 1px solid var(--warning-border);
    background: var(--warning-bg);
    font-size: calc(13px * var(--font-scale));
    color: var(--text);
  }
  .row {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .row .muted {
    font-size: calc(12px * var(--font-scale));
  }
</style>

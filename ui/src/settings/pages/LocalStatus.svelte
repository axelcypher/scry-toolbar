<script lang="ts">
  // What a local source found right now (Everything, vaults, applications), above its settings.
  import type { LocalStatus } from '../../lib/ipc';
  import { tx } from '../texts';

  let { status, source }: { status: LocalStatus | null; source: string } = $props();

  type Line = { text: string; tone: 'ok' | 'warn' | 'muted' };

  const lines = $derived.by((): Line[] => {
    if (!status) return [];
    switch (source) {
      case 'files': {
        const e = status.everything;
        if (e.running) return [{ text: tx('local.everything.running'), tone: 'ok' }];
        if (e.program) return [{ text: tx('local.everything.stopped', { program: e.program }), tone: 'muted' }];
        return [{ text: tx('local.everything.missing'), tone: 'warn' }];
      }
      case 'obsidian': {
        const o = status.obsidian;
        const out: Line[] = [];
        if (o.indexing) out.push({ text: tx('local.obsidian.indexing'), tone: 'muted' });
        if (o.vaults.length) {
          const notes = o.vaults.reduce((n, v) => n + v.notes, 0);
          const names = o.vaults.map((v) => v.name).join(', ');
          out.push({ text: tx('local.obsidian.vaults', { count: o.vaults.length, notes, names }), tone: 'ok' });
        } else if (!o.indexing && !o.unreachable.length) {
          out.push({ text: tx('local.obsidian.none'), tone: 'warn' });
        }
        if (o.unreachable.length) {
          out.push({ text: tx('local.obsidian.unreachable', { paths: o.unreachable.join(', ') }), tone: 'warn' });
        }
        return out;
      }
      case 'apps':
        return [
          status.apps.reading
            ? { text: tx('local.apps.reading'), tone: 'muted' }
            : { text: tx('local.apps.count', { count: status.apps.count }), tone: 'ok' },
        ];
      default:
        return [];
    }
  });
</script>

{#each lines as line, i (i)}
  <p class="status {line.tone}" role="status">{line.text}</p>
{/each}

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
</style>

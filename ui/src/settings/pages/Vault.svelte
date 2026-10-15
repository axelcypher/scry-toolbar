<script lang="ts">
  import { settingsApi, type JsonSchema, type VaultHealth } from '../../lib/ipc';
  import SchemaForm from '../SchemaForm.svelte';
  import { defaultsOf } from '../schema';
  import { equal } from '../diff';
  import { commandErrorText } from '../messages';
  import { tx } from '../texts';

  let {
    schema,
    value = $bindable(),
    saved,
  }: { schema: JsonSchema; value: Record<string, unknown> | null; saved: Record<string, unknown> | null } = $props();

  let health = $state<VaultHealth | string | null>(null);
  // The check talks to the saved Vault; with unsaved edits it would test something else.
  const edited = $derived(!equal(value ?? null, saved ?? null));

  function enable(on: boolean): void {
    value = on ? { ...defaultsOf(schema.$defs!.Vault!, schema), url: 'https://' } : null;
  }

  async function check(): Promise<void> {
    try {
      health = await settingsApi.vaultHealth();
    } catch (e) {
      health = commandErrorText(e);
    }
  }
</script>

<label class="inline">
  <input type="checkbox" class="toggle" checked={value !== null} onchange={(e) => enable(e.currentTarget.checked)} />
  {tx('vault.enable')}
</label>

{#if value}
  <SchemaForm schema={schema.$defs!.Vault!} type="Vault" root={schema} bind:value={() => value ?? {}, (v) => (value = v)} />
  <div class="row">
    <button class="ghost" onclick={check} disabled={edited}>{tx('vault.check')}</button>
    {#if edited}
      <span class="muted">{tx('vault.save-first')}</span>
    {:else if typeof health === 'string'}
      <span class="error">{health}</span>
    {:else if health}
      {#if health.sealed}<span class="warning">{tx('vault.sealed')}</span>{:else}<span class="ok">{tx('vault.ok', { version: health.version ?? '?' })}</span>{/if}
    {/if}
  </div>
{/if}

<script lang="ts">
  import { ShieldCheck } from '@lucide/svelte';
  import { settingsApi, type CertificateInfo, type JsonSchema, type VaultHealth } from '../../lib/ipc';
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

  // The certificate belongs to the address it was fetched from: a changed address shows none.
  let cert = $state<{ url: string; info: CertificateInfo | string } | null>(null);
  const url = $derived(String(value?.url ?? ''));

  async function fetchCert(): Promise<void> {
    const from = url;
    try {
      cert = { url: from, info: await settingsApi.inspectCertificate(from) };
    } catch (e) {
      cert = { url: from, info: tx('action.failed', { error: commandErrorText(e) }) };
    }
  }

  /** Pins the fingerprint fetched for the address Vault still has. */
  function pin(fingerprint: string): void {
    if (!value || cert?.url !== url) return;
    value = { ...value, tls: { ...((value.tls as Record<string, unknown>) ?? {}), fingerprint_sha256: fingerprint } };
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
  {#if url.toLowerCase().startsWith('https://')}
    {@const shown = cert?.url === url ? cert.info : null}
    <div class="row cert">
      <button class="ghost" onclick={fetchCert}><ShieldCheck size={14} /> {tx('cert.fetch')}</button>
      {#if typeof shown === 'string'}
        <span class="error">{shown}</span>
      {:else if shown}
        <code>{shown.fingerprint_sha256}</code>
        {#if shown.untrusted_reason}
          <span class="warning">{tx('cert.untrusted', { reason: shown.untrusted_reason })}</span>
          <button onclick={() => pin(shown.fingerprint_sha256)}>{tx('cert.pin')}</button>
        {:else}
          <span class="ok">{tx('cert.trusted')}</span>
        {/if}
      {/if}
    </div>
  {/if}
{/if}

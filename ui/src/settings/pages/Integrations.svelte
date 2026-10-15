<script lang="ts">
  import { Plus, Trash2, ChevronDown, ChevronRight, ShieldCheck } from '@lucide/svelte';
  import { settingsApi, type CertificateInfo, type JsonSchema } from '../../lib/ipc';
  import SchemaForm from '../SchemaForm.svelte';
  import { defaultsOf } from '../schema';
  import { commandErrorText } from '../messages';
  import { tx } from '../texts';

  let {
    schema,
    value = $bindable(),
  }: { schema: JsonSchema; value: Record<string, unknown[]> } = $props();

  // One section per integration type, the service catalogue first.
  const types: { key: string; def: string; title: () => string; empty: () => string; add: () => string }[] = [
    { key: 'services', def: 'ServiceConfig', title: () => tx('services.title'), empty: () => tx('services.empty'), add: () => tx('add.service') },
    ...(
      [
        ['proxmox', 'ProxmoxConfig', 'Proxmox VE'],
        ['pbs', 'PbsConfig', 'Proxmox Backup Server'],
        ['komodo', 'KomodoConfig', 'Komodo'],
        ['docker', 'DockerConfig', 'Docker'],
        ['glances', 'GlancesConfig', 'Glances'],
        ['kubernetes', 'KubernetesConfig', 'Kubernetes'],
        ['argocd', 'ArgoCdConfig', 'Argo CD'],
        ['homeassistant', 'HomeAssistantConfig', 'Home Assistant'],
        ['opnsense', 'OpnsenseConfig', 'OPNsense'],
        ['unifi', 'UnifiConfig', 'UniFi Network'],
        ['synology', 'SynologyConfig', 'Synology DSM'],
        ['vault', 'VaultServerConfig', 'HashiCorp Vault'],
      ] as const
    ).map(([key, def, label]) => ({
      key,
      def,
      title: () => label,
      empty: () => tx('integration.empty', { system: label }),
      add: () => tx('integration.add', { system: label }),
    })),
  ];

  let open = $state<string | null>(null);
  // Results belong to an address: a changed or removed entry never shows another host's certificate.
  let certs = $state<Record<string, CertificateInfo | string>>({});

  function entries(type: string): Record<string, unknown>[] {
    return (value[type] ?? []) as Record<string, unknown>[];
  }

  function setEntries(type: string, list: Record<string, unknown>[]): void {
    value = { ...value, [type]: list };
  }

  function add(type: string, def: string): void {
    const list = entries(type);
    const entry = { ...defaultsOf(schema.$defs![def]!, schema), name: `new-${list.length + 1}`, url: 'https://' };
    setEntries(type, [...list, entry]);
    open = `${type}:${list.length}`;
  }

  function remove(type: string, i: number): void {
    setEntries(type, entries(type).filter((_, j) => j !== i));
    open = null;
  }

  async function fetchCert(url: string): Promise<void> {
    try {
      certs = { ...certs, [url]: await settingsApi.inspectCertificate(url) };
    } catch (e) {
      certs = { ...certs, [url]: tx('action.failed', { error: commandErrorText(e) }) };
    }
  }

  /** Pins the fingerprint fetched for `url` on the entry that still has that address. */
  function pin(type: string, i: number, url: string, fingerprint: string): void {
    const list = [...entries(type)];
    if (String(list[i]?.url ?? '') !== url) return;
    const entry = { ...list[i] };
    entry.tls = { ...((entry.tls as Record<string, unknown>) ?? {}), fingerprint_sha256: fingerprint };
    list[i] = entry;
    setEntries(type, list);
  }
</script>

{#each types as t (t.key)}
  <section class="group">
    <header class="group-head">
      <h2>{t.title()}</h2>
      <button class="ghost" onclick={() => add(t.key, t.def)}><Plus size={14} /> {t.add()}</button>
    </header>
    {#if entries(t.key).length === 0}
      <p class="muted">{t.empty()}</p>
    {/if}
    <ul class="cards">
      {#each entries(t.key) as entry, i (i)}
        {@const key = `${t.key}:${i}`}
        {@const url = String(entry.url ?? '')}
        {@const cert = certs[url]}
        <li class="card">
          <div class="card-head">
            <button class="expander" onclick={() => (open = open === key ? null : key)} aria-expanded={open === key}>
              {#if open === key}<ChevronDown size={16} />{:else}<ChevronRight size={16} />{/if}
              <span class="title">{String(entry.name ?? '')}</span>
              <span class="muted">{String(entry.url ?? '')}</span>
            </button>
            <button class="ghost danger" aria-label={tx('remove')} onclick={() => remove(t.key, i)}><Trash2 size={14} /></button>
          </div>
          {#if open === key}
            <div class="card-body">
              <SchemaForm
                schema={schema.$defs![t.def]!}
                type={t.def}
                root={schema}
                bind:value={() => entry, (v) => {
                  const list = [...entries(t.key)];
                  list[i] = v;
                  setEntries(t.key, list);
                }}
              />
              {#if url.startsWith('https://')}
                <div class="cert">
                  <button class="ghost" onclick={() => fetchCert(url)}><ShieldCheck size={14} /> {tx('cert.fetch')}</button>
                  {#if typeof cert === 'string'}
                    <span class="error">{cert}</span>
                  {:else if cert}
                    <code>{cert.fingerprint_sha256}</code>
                    {#if cert.untrusted_reason}
                      <span class="warning">{tx('cert.untrusted', { reason: cert.untrusted_reason })}</span>
                      <button onclick={() => pin(t.key, i, url, cert.fingerprint_sha256)}>{tx('cert.pin')}</button>
                    {:else}
                      <span class="ok">{tx('cert.trusted')}</span>
                    {/if}
                  {/if}
                </div>
              {/if}
            </div>
          {/if}
        </li>
      {/each}
    </ul>
  </section>
{/each}

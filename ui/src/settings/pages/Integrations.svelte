<script lang="ts">
  import { Plus, Trash2, ChevronDown, ChevronRight, ShieldCheck, PlugZap, CircleX } from '@lucide/svelte';
  import { settingsApi, type CertificateInfo, type ConnectionReport, type JsonSchema } from '../../lib/ipc';
  import type { Diagnostic } from '../../lib/types';
  import SchemaForm from '../SchemaForm.svelte';
  import TwitchAccount from './TwitchAccount.svelte';
  import { defaultsOf } from '../schema';
  import { equal } from '../diff';
  import { commandErrorText, diagnosticText } from '../messages';
  import { tx } from '../texts';

  let {
    schema,
    value = $bindable(),
    saved = {},
    diagnostics = [],
  }: {
    schema: JsonSchema;
    value: Record<string, unknown[]>;
    /** The integrations as saved: the connection check asks those. */
    saved?: Record<string, unknown[]>;
    /** Diagnostics of the active configuration; those of an entry show on its card. */
    diagnostics?: Diagnostic[];
  } = $props();

  // One section per integration type: the service catalogue, then the systems.
  const types: { key: string; def: string; title: () => string; add: () => string }[] = [
    { key: 'services', def: 'ServiceConfig', title: () => tx('services.title'), add: () => tx('add.service') },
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
        ['authentik', 'AuthentikConfig', 'authentik'],
        ['uptime_kuma', 'UptimeKumaConfig', 'Uptime Kuma'],
        ['traefik', 'TraefikConfig', 'Traefik'],
        ['gitea', 'GiteaConfig', 'Gitea / Forgejo'],
        ['github', 'GithubConfig', 'GitHub'],
        ['twitch', 'TwitchConfig', 'Twitch'],
      ] as const
    ).map(([key, def, label]) => ({
      key,
      def,
      title: () => label,
      add: () => tx('integration.add', { system: label }),
    })),
  ];

  let open = $state<string | null>(null);
  /** Only the types with entries get a section; any other is added from one list. */
  const used = $derived(types.filter((t) => entries(t.key).length > 0));

  function addFromList(key: string): void {
    const t = types.find((x) => x.key === key);
    if (t) add(t.key, t.def);
  }
  // Results belong to an address: a changed or removed entry never shows another host's certificate.
  let certs = $state<Record<string, CertificateInfo | string>>({});
  // Connection checks by type and name; a renamed entry shows no result of another one.
  let checks = $state<Record<string, ConnectionReport | string | 'checking'>>({});
  /** Streamlink, Cavea and Chatterino as found, by Twitch entry name (shown under the empty fields). */
  let programs = $state<Record<string, { streamlink: string | null; cavea: string | null; chatterino: string | null }>>({});
  // A save changes what a check asks: results from before it no longer apply, also those of a
  // check that is still running (it asked the old configuration).
  let generation = 0;
  $effect(() => {
    void saved;
    generation += 1;
    checks = {};
  });

  function entries(type: string): Record<string, unknown>[] {
    return (value[type] ?? []) as Record<string, unknown>[];
  }

  function setEntries(type: string, list: Record<string, unknown>[]): void {
    value = { ...value, [type]: list };
  }

  function add(type: string, def: string): void {
    const list = entries(type);
    const entry: Record<string, unknown> = { ...defaultsOf(schema.$defs![def]!, schema), name: `new-${list.length + 1}`, url: 'https://' };
    // GitHub needs no address (github.com); one is only for GitHub Enterprise Server. A type
    // without an address (Twitch) gets none.
    if (type === 'github' || !('url' in (schema.$defs![def]!.properties ?? {}))) delete entry.url;
    setEntries(type, [...list, entry]);
    open = `${type}:${list.length}`;
  }

  function remove(type: string, i: number): void {
    setEntries(type, entries(type).filter((_, j) => j !== i));
    open = null;
  }

  /** Whether the entry differs from the saved one of its name (or is not saved at all). */
  function unsaved(type: string, entry: Record<string, unknown>): boolean {
    const before = ((saved[type] ?? []) as Record<string, unknown>[]).find((e) => e.name === entry.name);
    return before === undefined || !equal(entry, before);
  }

  /** The setup failures of an entry (an invalid CA file, …), from the active configuration. */
  function failures(type: string, name: string): Diagnostic[] {
    return diagnostics.filter((d) => d.code === 'integration-setup' && d.args?.kind === type && d.args?.name === name);
  }

  async function check(type: string, name: string): Promise<void> {
    const key = `${type}:${name}`;
    const started = generation;
    checks = { ...checks, [key]: 'checking' };
    let result: ConnectionReport | string;
    try {
      result = await settingsApi.checkIntegration(type, name);
    } catch (e) {
      result = tx('action.failed', { error: commandErrorText(e) });
    }
    // Saved in the meantime: the result is about the configuration from before.
    if (started !== generation) return;
    checks = { ...checks, [key]: result };
  }

  function reportText(r: ConnectionReport): string {
    if (r.problems.length === 0) return tx('integration.ok', { count: r.checks });
    const list = r.problems.map((p) => (p.detail ? `${p.title} – ${p.detail}` : p.title)).join('; ');
    return tx('integration.problems', { count: r.problems.length, list });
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

<div class="add-bar">
  <select
    class="add-select"
    value=""
    aria-label={tx('integration.add.any')}
    onchange={(e) => {
      const key = e.currentTarget.value;
      e.currentTarget.value = '';
      if (key) addFromList(key);
    }}
  >
    <option value="">{tx('integration.add.any')} …</option>
    {#each types as t (t.key)}<option value={t.key}>{t.title()}</option>{/each}
  </select>
</div>
{#if used.length === 0}
  <p class="muted">{tx('integration.none')}</p>
{/if}
{#each used as t (t.key)}
  <section class="group">
    <header class="group-head">
      <h2>{t.title()}</h2>
      <button class="ghost" onclick={() => add(t.key, t.def)}><Plus size={14} /> {t.add()}</button>
    </header>
    <ul class="cards">
      {#each entries(t.key) as entry, i (i)}
        {@const key = `${t.key}:${i}`}
        {@const name = String(entry.name ?? '')}
        {@const url = String(entry.url ?? '')}
        {@const cert = certs[url]}
        {@const problems = failures(t.key, name)}
        {@const result = checks[`${t.key}:${name}`]}
        {@const edited = unsaved(t.key, entry)}
        <li class="card">
          <div class="card-head">
            <button class="expander" onclick={() => (open = open === key ? null : key)} aria-expanded={open === key}>
              {#if open === key}<ChevronDown size={16} />{:else}<ChevronRight size={16} />{/if}
              <span class="title">{name}</span>
              <span class="muted">{url}</span>
              {#if problems.length > 0}<span class="error"><CircleX size={14} /></span>{/if}
            </button>
            <button class="ghost danger" aria-label={tx('remove')} onclick={() => remove(t.key, i)}><Trash2 size={14} /></button>
          </div>
          {#each problems as d, j (j)}
            <p class="help error" role="alert">{diagnosticText(d)}</p>
          {/each}
          {#if open === key}
            <div class="card-body">
              <SchemaForm
                schema={schema.$defs![t.def]!}
                type={t.def}
                root={schema}
                detected={t.key === 'twitch' ? { ...programs[name] } : {}}
                bind:value={() => entry, (v) => {
                  const list = [...entries(t.key)];
                  list[i] = v;
                  setEntries(t.key, list);
                }}
              />
              {#if t.key === 'twitch'}
                <TwitchAccount
                  {name}
                  {edited}
                  revision={saved}
                  saved={((saved.twitch ?? []) as Record<string, unknown>[]).find((e) => e.name === name) ?? null}
                  bind:found={programs[name]}
                />
              {/if}
              <div class="row">
                <button class="ghost" onclick={() => check(t.key, name)} disabled={edited || result === 'checking'}>
                  <PlugZap size={14} /> {tx('integration.check')}
                </button>
                {#if edited}
                  <span class="muted">{tx('vault.save-first')}</span>
                {:else if result === 'checking'}
                  <span class="muted" role="status">{tx('integration.checking')}</span>
                {:else if typeof result === 'string'}
                  <span class="error" role="status">{result}</span>
                {:else if result}
                  <span class={result.problems.length === 0 ? 'ok' : 'warning'} role="status">{reportText(result)}</span>
                {/if}
              </div>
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

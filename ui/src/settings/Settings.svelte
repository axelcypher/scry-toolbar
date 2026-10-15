<script lang="ts">
  import { onMount } from 'svelte';
  import {
    Activity,
    CircleCheck,
    Info,
    KeyRound,
    LayoutGrid,
    ListChecks,
    Palette,
    Plug,
    Search,
    Settings2,
    ShieldCheck,
    TriangleAlert,
    Vault as VaultIcon,
  } from '@lucide/svelte';
  import { onConfigChanged, onSection, settingsApi, type SettingsSnapshot } from '../lib/ipc';
  import { setLanguage } from '../lib/i18n';
  import { applyTheme } from '../lib/theme';
  import type { Diagnostic } from '../lib/types';
  import { diffOps, equal } from './diff';
  import SchemaForm from './SchemaForm.svelte';
  import About from './pages/About.svelte';
  import Audit from './pages/Audit.svelte';
  import Diagnostics from './pages/Diagnostics.svelte';
  import Integrations from './pages/Integrations.svelte';
  import Providers from './pages/Providers.svelte';
  import Secrets from './pages/Secrets.svelte';
  import VaultPage from './pages/Vault.svelte';
  import { tx, type TextKey } from './texts';
  import './settings.css';

  type Section =
    | 'general'
    | 'appearance'
    | 'search'
    | 'actions'
    | 'providers'
    | 'integrations'
    | 'secrets'
    | 'vault'
    | 'diagnostics'
    | 'audit'
    | 'about';

  const nav: { id: Section; icon: typeof Settings2 }[] = [
    { id: 'general', icon: Settings2 },
    { id: 'appearance', icon: Palette },
    { id: 'search', icon: Search },
    { id: 'actions', icon: ShieldCheck },
    { id: 'providers', icon: LayoutGrid },
    { id: 'integrations', icon: Plug },
    { id: 'secrets', icon: KeyRound },
    { id: 'vault', icon: VaultIcon },
    { id: 'diagnostics', icon: Activity },
    { id: 'audit', icon: ListChecks },
    { id: 'about', icon: Info },
  ];

  const schemaSections: Partial<Record<Section, string>> = {
    general: 'General',
    appearance: 'Appearance',
    search: 'Search',
    actions: 'Actions',
  };

  let snapshot = $state<SettingsSnapshot | null>(null);
  let original = $state<Record<string, unknown>>({});
  let draft = $state<Record<string, unknown>>({});
  let section = $state<Section>('general');
  let status = $state<{ text: string; tone: 'ok' | 'error' } | null>(null);
  let invalid = $state<Diagnostic[]>([]);
  let saving = $state(false);

  const dirty = $derived(!equal(original, draft));
  const errorCount = $derived(snapshot?.diagnostics.filter((d) => d.severity === 'error').length ?? 0);

  function sectionFromHash(): Section | null {
    const id = location.hash.replace('#', '');
    return nav.some((n) => n.id === id) ? (id as Section) : null;
  }

  async function load(): Promise<void> {
    const s = await settingsApi.load();
    snapshot = s;
    original = structuredClone(s.config);
    draft = structuredClone(s.config);
  }

  async function save(): Promise<void> {
    const ops = diffOps(original, draft);
    if (ops.length === 0 || saving) return;
    saving = true;
    invalid = [];
    try {
      const result = await settingsApi.save(ops);
      if (result.result === 'saved') {
        await load();
        const warnings = result.diagnostics.length;
        status = { text: warnings ? `${tx('saved')} (${warnings})` : tx('saved'), tone: 'ok' };
      } else if (result.result === 'invalid') {
        invalid = result.diagnostics.filter((d) => d.severity === 'error');
        status = { text: tx('invalid'), tone: 'error' };
      } else {
        status = { text: result.message, tone: 'error' };
      }
    } catch (e) {
      status = { text: String(e), tone: 'error' };
    } finally {
      saving = false;
    }
  }

  function discard(): void {
    draft = structuredClone($state.snapshot(original));
    invalid = [];
    status = null;
  }

  function onkeydown(e: KeyboardEvent): void {
    if (e.ctrlKey && e.key.toLowerCase() === 's') {
      e.preventDefault();
      void save();
    }
  }

  onMount(() => {
    section = sectionFromHash() ?? 'general';
    void settingsApi.uiState().then((ui) => {
      setLanguage(ui.language);
      applyTheme(ui);
    });
    void load();
    const unlisten = [
      onSection((s) => {
        if (nav.some((n) => n.id === s)) section = s as Section;
      }),
      onConfigChanged((ui) => {
        setLanguage(ui.language);
        applyTheme(ui);
        // Changes made elsewhere (file edited by hand) show up unless there are unsaved edits.
        if (!dirty) void load();
      }),
    ];
    return () => unlisten.forEach((u) => void u.then((f) => f()));
  });
</script>

<svelte:window {onkeydown} />

<div class="settings-root">
  <nav class="sidebar" aria-label="Sections">
    <div class="brand">Scry</div>
    {#each nav as n (n.id)}
      <button class="nav-item" class:active={section === n.id} onclick={() => (section = n.id)} aria-current={section === n.id ? 'page' : undefined}>
        <n.icon size={16} />
        <span>{tx(`nav.${n.id}` as TextKey)}</span>
        {#if n.id === 'diagnostics' && errorCount > 0}<span class="count">{errorCount}</span>{/if}
      </button>
    {/each}
  </nav>

  <main class="content">
    <header class="page-header">
      <h1>{tx(`nav.${section}` as TextKey)}</h1>
      <div class="actions">
        {#if status}
          <span class="status {status.tone}" role="status">
            {#if status.tone === 'ok'}<CircleCheck size={14} />{:else}<TriangleAlert size={14} />{/if}
            {status.text}
          </span>
        {/if}
        {#if dirty}
          <span class="dirty">{tx('unsaved')}</span>
          <button class="ghost" onclick={discard}>{tx('discard')}</button>
          <button class="primary" onclick={save} disabled={saving}>{tx('save')}</button>
        {/if}
      </div>
    </header>

    {#if invalid.length > 0}
      <ul class="invalid">
        {#each invalid as d, i (i)}<li><code>{d.path}</code> {d.message}</li>{/each}
      </ul>
    {/if}

    {#if !snapshot}
      <p class="muted">{tx('loading')}</p>
    {:else if schemaSections[section]}
      {@const type = schemaSections[section]!}
      <SchemaForm
        schema={snapshot.schema.$defs![type]!}
        {type}
        root={snapshot.schema}
        bind:value={() => (draft[section] ?? {}) as Record<string, unknown>, (v) => (draft = { ...draft, [section]: v })}
      />
    {:else if section === 'providers'}
      <Providers
        schema={snapshot.schema}
        bind:value={() => (draft.providers ?? {}) as Record<string, Record<string, unknown>>, (v) => (draft = { ...draft, providers: v })}
      />
    {:else if section === 'integrations'}
      <Integrations
        schema={snapshot.schema}
        bind:value={() => (draft.integrations ?? {}) as Record<string, unknown[]>, (v) => (draft = { ...draft, integrations: v })}
      />
    {:else if section === 'secrets'}
      <Secrets />
    {:else if section === 'vault'}
      <VaultPage
        schema={snapshot.schema}
        bind:value={() => (draft.vault ?? null) as Record<string, unknown> | null, (v) => (draft = { ...draft, vault: v })}
      />
    {:else if section === 'diagnostics'}
      <Diagnostics diagnostics={snapshot.diagnostics} />
    {:else if section === 'audit'}
      <Audit />
    {:else if section === 'about'}
      <About {snapshot} />
    {/if}
  </main>
</div>

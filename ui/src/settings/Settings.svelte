<script lang="ts">
  import { onMount } from 'svelte';
  import {
    Activity,
    CircleCheck,
    Download,
    HardDrive,
    Info,
    KeyRound,
    LayoutGrid,
    ListChecks,
    Palette,
    Plug,
    Search,
    Settings2,
    ShieldCheck,
    Sparkles,
    TriangleAlert,
    Vault as VaultIcon,
  } from '@lucide/svelte';
  import {
    onCloseRequested,
    onConfigChanged,
    onSection,
    settingsApi,
    type LocalStatus,
    type SaveResult,
    type SettingsSnapshot,
  } from '../lib/ipc';
  import { language, setLanguage } from '../lib/i18n';
  import { applyTheme } from '../lib/theme';
  import type { Diagnostic, ProviderSummary } from '../lib/types';
  import { diffOps, equal } from './diff';
  import { commandErrorText, diagnosticText } from './messages';
  import SchemaForm from './SchemaForm.svelte';
  import About from './pages/About.svelte';
  import AiPage from './pages/Ai.svelte';
  import Audit from './pages/Audit.svelte';
  import Diagnostics from './pages/Diagnostics.svelte';
  import Integrations from './pages/Integrations.svelte';
  import LocalStatusLine from './pages/LocalStatus.svelte';
  import Providers from './pages/Providers.svelte';
  import Secrets from './pages/Secrets.svelte';
  import UpdatesPage from './pages/Updates.svelte';
  import VaultPage from './pages/Vault.svelte';
  import { tx, type TextKey } from './texts';
  import { setFormContext } from './context';
  import { describePath } from './where';
  import WindowButtons from './WindowButtons.svelte';
  import ScryMark from '../lib/ScryMark.svelte';
  import './settings.css';

  type Section =
    | 'general'
    | 'appearance'
    | 'search'
    | 'actions'
    | 'providers'
    | 'local'
    | 'integrations'
    | 'ai'
    | 'secrets'
    | 'vault'
    | 'updates'
    | 'diagnostics'
    | 'audit'
    | 'about';

  const nav: { id: Section; icon: typeof Settings2 }[] = [
    { id: 'general', icon: Settings2 },
    { id: 'appearance', icon: Palette },
    { id: 'search', icon: Search },
    { id: 'actions', icon: ShieldCheck },
    { id: 'providers', icon: LayoutGrid },
    { id: 'local', icon: HardDrive },
    { id: 'integrations', icon: Plug },
    { id: 'ai', icon: Sparkles },
    { id: 'secrets', icon: KeyRound },
    { id: 'vault', icon: VaultIcon },
    { id: 'updates', icon: Download },
    { id: 'diagnostics', icon: Activity },
    { id: 'audit', icon: ListChecks },
    { id: 'about', icon: Info },
  ];

  /** The parts of the "local sources" page: config key, schema type, heading. */
  const localSections: { key: string; type: string; title: TextKey }[] = [
    { key: 'web', type: 'Web', title: 'local.web' },
    { key: 'files', type: 'Files', title: 'local.files' },
    { key: 'apps', type: 'Apps', title: 'local.apps' },
    { key: 'obsidian', type: 'Obsidian', title: 'local.obsidian' },
  ];

  const schemaSections: Partial<Record<Section, string>> = {
    general: 'General',
    appearance: 'Appearance',
    search: 'Search',
    actions: 'Actions',
  };

  let snapshot = $state<SettingsSnapshot | null>(null);
  /** What the local sources found; asked for while their page is shown. */
  let localStatus = $state<LocalStatus | null>(null);
  /** The search sources Scry runs (for choices of keywords). */
  let providerList = $state<ProviderSummary[]>([]);
  /** The accent colour of Windows (what an unset `appearance.accent` falls back to). */
  let systemAccent = $state<string | null>(null);
  setFormContext({
    config: () => draft,
    providers: () => providerList,
    localStatus: () => localStatus,
    systemAccent: () => systemAccent,
  });
  let localError = $state('');
  let original = $state<Record<string, unknown>>({});
  let draft = $state<Record<string, unknown>>({});
  let section = $state<Section>('general');
  let status = $state<{ text: string; tone: 'ok' | 'error' } | null>(null);
  let invalid = $state<Diagnostic[]>([]);
  /** Warnings of the configuration just saved. */
  let warnings = $state<Diagnostic[]>([]);
  let saving = $state(false);
  /** The file changed on disk while there were unsaved edits here. */
  let externalChange = $state(false);
  let closeAsked = $state(false);
  /** The question is about quitting Scry ("Quit" in the tray or `>quit`), not only the window. */
  let quitAsked = $state(false);
  /** The confirmation of the update offered was asked for (tray entry, notification). */
  let updateConfirm = $state(false);

  const dirty = $derived(!equal(original, draft));
  const errorCount = $derived(snapshot?.diagnostics.filter((d) => d.severity === 'error').length ?? 0);
  /** "Start with Windows" as the form shows it. */
  const autostartWanted = $derived((draft.general as { autostart?: unknown } | undefined)?.autostart === true);

  // The backend asks before closing the window only while there is something to lose.
  $effect(() => {
    void settingsApi.setDirty(dirty).catch(() => {});
  });

  async function refreshLocalStatus(): Promise<void> {
    try {
      localStatus = await settingsApi.localStatus();
      localError = '';
    } catch (e) {
      localError = tx('local.status.failed', { error: commandErrorText(e) });
    }
  }

  // The page shows the state of the moment: asked when it opens, then a few seconds after each
  // answer (vaults and applications are read in the background); calls never overlap.
  $effect(() => {
    if (section !== 'local') return;
    let stopped = false;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const next = async (): Promise<void> => {
      await refreshLocalStatus();
      if (!stopped) timer = setTimeout(() => void next(), 3000);
    };
    void next();
    return () => {
      stopped = true;
      clearTimeout(timer);
    };
  });

  /** The page asked to show to confirm the update offered. */
  const UPDATE_CONFIRM = 'updates:confirm';

  /** Shows the page `id` names; returns whether it is one. */
  function showSection(id: string): boolean {
    if (id === UPDATE_CONFIRM) {
      section = 'updates';
      updateConfirm = true;
      return true;
    }
    if (!nav.some((n) => n.id === id)) return false;
    section = id as Section;
    return true;
  }

  /** Shows the file as it is now; returns whether it could be read. */
  async function load(): Promise<boolean> {
    try {
      const s = await settingsApi.load();
      snapshot = s;
      original = structuredClone(s.config);
      draft = structuredClone(s.config);
      externalChange = false;
      return true;
    } catch (e) {
      status = { text: commandErrorText(e), tone: 'error' };
      return false;
    }
  }

  function failureText(result: Extract<SaveResult, { result: 'failed' }>): string {
    switch (result.code) {
      case 'io':
        return tx('save.failed.io', { message: result.message });
      case 'skipped-entries':
        return tx('save.failed.skipped');
      case 'parse':
        return tx('save.failed.parse');
      default:
        return tx('save.failed.path', { message: result.message });
    }
  }

  /** Where a diagnostic points, with the labels of this window. */
  function where(d: Diagnostic): string {
    return describePath(d.path, snapshot?.schema ?? null, draft, language());
  }

  /** The status after a refused save: with one problem, which field and why. */
  function invalidText(problems: Diagnostic[]): string {
    const [first] = problems;
    if (problems.length === 1 && first) return tx('invalid.one', { field: where(first), reason: diagnosticText(first) });
    return problems.length > 1 ? tx('invalid.many', { count: problems.length }) : tx('invalid');
  }

  /** Saves; returns whether the changes are on disk now. */
  async function save(): Promise<boolean> {
    const ops = diffOps(original, draft);
    if (ops.length === 0) return true;
    if (saving) return false;
    saving = true;
    invalid = [];
    warnings = [];
    try {
      const result = await settingsApi.save(ops, snapshot?.revision ?? null);
      switch (result.result) {
        case 'saved':
          if (!(await load())) return true;
          warnings = result.diagnostics.filter((d) => d.severity === 'warning');
          status = { text: warnings.length ? tx('saved.warnings', { count: warnings.length }) : tx('saved'), tone: 'ok' };
          return true;
        case 'invalid':
          invalid = result.diagnostics.filter((d) => d.severity === 'error');
          status = { text: invalidText(invalid), tone: 'error' };
          return false;
        case 'conflict':
          externalChange = true;
          status = { text: tx('save.conflict'), tone: 'error' };
          return false;
        case 'unchanged':
          // The file already says what the form shows (typically a cleared field that keeps its
          // default). Say so instead of "Saved" and show the file again, so the field has its
          // effective value and closing or quitting needs no further answer.
          if (!(await load())) return false;
          status = { text: tx('save.unchanged'), tone: 'ok' };
          return true;
        case 'failed':
          status = { text: failureText(result), tone: 'error' };
          return false;
      }
    } catch (e) {
      status = { text: tx('action.failed', { error: commandErrorText(e) }), tone: 'error' };
      return false;
    } finally {
      saving = false;
    }
  }

  function discard(): void {
    draft = structuredClone($state.snapshot(original));
    invalid = [];
    warnings = [];
    status = null;
  }

  async function reloadFromDisk(): Promise<void> {
    invalid = [];
    warnings = [];
    status = null;
    await load();
  }

  async function saveAndClose(): Promise<void> {
    const quit = quitAsked;
    const saved = await save();
    cancelClose();
    if (saved) await settingsApi.close(quit);
  }

  async function discardAndClose(): Promise<void> {
    const quit = quitAsked;
    cancelClose();
    await settingsApi.close(quit);
  }

  function cancelClose(): void {
    closeAsked = false;
    quitAsked = false;
  }

  function onkeydown(e: KeyboardEvent): void {
    if (e.ctrlKey && e.key.toLowerCase() === 's') {
      e.preventDefault();
      void save();
    } else if (e.key === 'Escape' && closeAsked) {
      cancelClose();
    }
  }

  onMount(() => {
    if (!showSection(location.hash.replace('#', ''))) section = 'general';
    void settingsApi.uiState().then((ui) => {
      setLanguage(ui.language);
      applyTheme(ui);
      systemAccent = ui.system_accent;
    });
    void load();
    // What fields offer to choose from and show as found: asked once.
    void settingsApi
      .providers()
      .then((p) => (providerList = p))
      .catch(() => {});
    const unlisten = [
      onSection((s) => void showSection(s)),
      onConfigChanged((ui) => {
        setLanguage(ui.language);
        applyTheme(ui);
        systemAccent = ui.system_accent;
        // Changes made elsewhere show up at once; with unsaved edits here, the user decides.
        settingsApi
          .load()
          .then((s) => {
            if (snapshot && s.revision === snapshot.revision) {
              snapshot = { ...snapshot, diagnostics: s.diagnostics, autostart: s.autostart };
            } else if (!dirty) {
              void load();
            } else {
              externalChange = true;
            }
          })
          .catch((e: unknown) => {
            status = { text: commandErrorText(e), tone: 'error' };
          });
      }),
      onCloseRequested((request) => {
        closeAsked = true;
        quitAsked = request.quit;
      }),
    ];
    return () => unlisten.forEach((u) => void u.then((f) => f()));
  });
</script>

<svelte:window {onkeydown} />

<div class="settings-root">
  <nav class="sidebar" aria-label={tx('nav.label')}>
    <!-- Mark and name as in Castellan; the strip moves the window. -->
    <div class="brand" data-tauri-drag-region><ScryMark size={18} /><span>Scry</span></div>
    {#each nav as n (n.id)}
      <button class="nav-item" class:active={section === n.id} onclick={() => (section = n.id)} aria-current={section === n.id ? 'page' : undefined}>
        <n.icon size={16} />
        <span>{tx(`nav.${n.id}` as TextKey)}</span>
        {#if n.id === 'diagnostics' && errorCount > 0}<span class="count">{errorCount}</span>{/if}
      </button>
    {/each}
  </nav>

  <main class="content">
    <WindowButtons />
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

    <div class="page">
      {#if externalChange}
        <div class="banner warning" role="alert">
          <TriangleAlert size={14} />
          <span>{tx('external.changed')}</span>
          <button class="ghost" onclick={reloadFromDisk}>{tx('external.reload')}</button>
        </div>
      {/if}

      {#if closeAsked}
        <div class="banner dialog" role="alertdialog" aria-labelledby="close-title" aria-describedby="close-text">
          <strong id="close-title">{tx('close.title')}</strong>
          <span id="close-text">{quitAsked ? tx('quit.text') : tx('close.text')}</span>
          <button class="primary" onclick={saveAndClose} disabled={saving}>{quitAsked ? tx('quit.save') : tx('close.save')}</button>
          <button class="danger" onclick={discardAndClose}>{quitAsked ? tx('quit.discard') : tx('close.discard')}</button>
          <button class="ghost" onclick={cancelClose}>{tx('cancel')}</button>
        </div>
      {/if}

      {#if invalid.length > 0}
        <ul class="invalid">
          {#each invalid as d, i (i)}<li><strong>{where(d)}</strong>: <span>{diagnosticText(d)}</span></li>{/each}
        </ul>
      {/if}
      {#if warnings.length > 0}
        <ul class="warnings">
          {#each warnings as d, i (i)}<li><strong>{where(d)}</strong>: <span>{diagnosticText(d)}</span></li>{/each}
        </ul>
      {/if}
      {#if section === 'general' && snapshot?.autostart.error}
        <p class="banner warning"><TriangleAlert size={14} /> {tx('autostart.error', { error: snapshot.autostart.error })}</p>
      {/if}
      {#if section === 'general' && snapshot?.autostart.state === 'disabled-by-user' && autostartWanted}
        <p class="banner warning"><TriangleAlert size={14} /> {tx('autostart.disabled.notice')}</p>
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
      {:else if section === 'local'}
        <p class="muted">{tx('local.hint')}</p>
        {#if localError}<p class="help error" role="status">{localError}</p>{/if}
        {#each localSections as l (l.key)}
          <section class="group">
            <h2>{tx(l.title)}</h2>
            <LocalStatusLine status={localStatus} source={l.key} />
            <SchemaForm
              schema={snapshot.schema.$defs![l.type]!}
              type={l.type}
              root={snapshot.schema}
              bind:value={() => (draft[l.key] ?? {}) as Record<string, unknown>, (v) => (draft = { ...draft, [l.key]: v })}
            />
          </section>
        {/each}
      {:else if section === 'integrations'}
        <Integrations
          schema={snapshot.schema}
          saved={(original.integrations ?? {}) as Record<string, unknown[]>}
          diagnostics={snapshot.diagnostics}
          bind:value={() => (draft.integrations ?? {}) as Record<string, unknown[]>, (v) => (draft = { ...draft, integrations: v })}
        />
      {:else if section === 'ai'}
        <AiPage
          schema={snapshot.schema}
          revision={snapshot.revision}
          dirty={!equal(original.ai, draft.ai)}
          bind:value={() => (draft.ai ?? {}) as Record<string, unknown>, (v) => (draft = { ...draft, ai: v })}
        />
      {:else if section === 'secrets'}
        <Secrets />
      {:else if section === 'vault'}
        <VaultPage
          schema={snapshot.schema}
          saved={(original.vault ?? null) as Record<string, unknown> | null}
          bind:value={() => (draft.vault ?? null) as Record<string, unknown> | null, (v) => (draft = { ...draft, vault: v })}
        />
      {:else if section === 'updates'}
        <UpdatesPage
          schema={snapshot.schema}
          dirty={!equal(original.update, draft.update)}
          settingsDirty={dirty}
          bind:confirm={updateConfirm}
          bind:value={() => (draft.update ?? {}) as Record<string, unknown>, (v) => (draft = { ...draft, update: v })}
        />
      {:else if section === 'diagnostics'}
        <Diagnostics diagnostics={snapshot.diagnostics} />
      {:else if section === 'audit'}
        <Audit />
      {:else if section === 'about'}
        <About {snapshot} />
      {/if}
    </div>
  </main>
</div>

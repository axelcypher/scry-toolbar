<script lang="ts">
  import { language } from '../lib/i18n';
  import { settingsApi, type JsonSchema } from '../lib/ipc';
  import { recordHotkey } from './hotkey';
  import { commandErrorText } from './messages';
  import { fieldHelp, fieldLabel, optionLabel } from './labels';
  import ObjectList from './ObjectList.svelte';
  import SchemaForm from './SchemaForm.svelte';
  import type { FieldInfo } from './schema';
  import { secretRefProblem, secretSchemes, splitSecretRef, type SecretScheme } from './secretRef';
  import { tx } from './texts';

  let {
    info,
    type,
    value = $bindable(),
    root,
  }: { info: FieldInfo; type: string; value: unknown; root: JsonSchema } = $props();

  const lang = $derived(language());
  const label = $derived(fieldLabel(type, info.key, lang));
  const help = $derived(fieldHelp(type, info.key, lang, info.description));
  const id = $derived(`f-${type}-${info.key}`);
  // An empty field shows what applies: the default, or "off" where an empty text switches the
  // feature off and the field holds that empty text.
  const placeholder = $derived(
    info.emptyDisables && value === ''
      ? tx('empty.off')
      : info.default !== undefined && typeof info.default !== 'object'
        ? String(info.default)
        : tx('optional.unset'),
  );

  // Text-like fields edit a string; empty means "not set" (the file keeps the default), except
  // where an empty text switches something off.
  function text(v: unknown): string {
    return v === undefined || v === null ? '' : String(v);
  }

  function setText(s: string): void {
    const v = s.trim();
    value = v === '' ? (info.emptyDisables ? '' : null) : v;
  }

  // Hotkey recording.
  let recording = $state(false);
  let hotkeyError = $state('');

  function onHotkeyKey(e: KeyboardEvent): void {
    if (!recording) return;
    e.preventDefault();
    e.stopPropagation();
    if (e.key === 'Escape') {
      recording = false;
      return;
    }
    const r = recordHotkey(e);
    if ('hotkey' in r) {
      value = r.hotkey;
      recording = false;
      hotkeyError = '';
    } else if ('invalid' in r) {
      hotkeyError = tx('hotkey.invalid', { key: r.invalid });
    }
  }

  // Secret references: source + name, and storing a value in the Credential Manager. The chosen
  // source is kept while the name is still empty (the field then holds no reference).
  const schemes = $derived(secretSchemes(type));
  let chosenScheme = $state<SecretScheme | null>(null);
  const scheme = $derived(splitSecretRef(text(value)).scheme ?? chosenScheme ?? 'credman');
  const rest = $derived(splitSecretRef(text(value)).rest);
  const secretProblem = $derived(info.field.kind === 'secret' && rest !== '' ? secretRefProblem(scheme, rest) : null);
  let storing = $state(false);
  let secretValue = $state('');
  let secretMessage = $state<{ text: string; tone: 'ok' | 'error' } | null>(null);
  // Scry stores values only under its own prefix (the backend refuses anything else).
  const storable = $derived(scheme === 'credman' && rest.startsWith('scry/') && rest.length > 'scry/'.length);

  function setSecretRef(s: SecretScheme, r: string): void {
    value = r.trim() === '' ? null : `${s}:${r.trim()}`;
    secretMessage = null;
  }

  /** A new source keeps the name only if it fits there (`scry/proxmox` is no variable name). */
  function setSecretScheme(s: SecretScheme): void {
    chosenScheme = s;
    storing = false;
    setSecretRef(s, rest !== '' && secretRefProblem(s, rest) === null ? rest : '');
  }

  async function storeSecret(): Promise<void> {
    try {
      await settingsApi.setSecret(rest, secretValue);
      secretMessage = { text: tx('secret.stored'), tone: 'ok' };
    } catch (e) {
      secretMessage = { text: tx('action.failed', { error: commandErrorText(e) }), tone: 'error' };
    } finally {
      secretValue = '';
      storing = false;
    }
  }

  // Lists of strings.
  let listInput = $state('');
  const list = $derived(Array.isArray(value) ? (value as unknown[]).map(String) : []);

  function addToList(): void {
    const v = listInput.trim();
    if (v && !list.includes(v)) value = [...list, v];
    listInput = '';
  }

  // Paths: a comma can be part of a name, so only Enter ends an entry; folders and programs can
  // be chosen in Windows' own dialog.
  const browsable = $derived(info.path === 'folder' || info.path === 'program');
  let pickError = $state('');

  async function browse(): Promise<void> {
    if (info.path !== 'folder' && info.path !== 'program') return;
    pickError = '';
    try {
      const chosen = await settingsApi.pickPath(info.path, label);
      if (!chosen) return;
      if (info.field.kind === 'list') {
        if (!list.includes(chosen)) value = [...list, chosen];
      } else {
        setText(chosen);
      }
    } catch (e) {
      pickError = tx('action.failed', { error: commandErrorText(e) });
    }
  }

  const durationOk = $derived(text(value) === '' || /^\s*\d+\s*(ms|s|m|min|h|d)\s*$/.test(text(value)));
  const urlOk = $derived(text(value) === '' || /^https?:\/\/[^\s/]+/.test(text(value)));
</script>

{#if info.field.kind === 'objects'}
  <fieldset class="nested">
    <legend>{label}</legend>
    {#if help}<p class="help">{help}</p>{/if}
    <ObjectList schema={info.field.schema} type={info.field.type} {root} {label} bind:value />
  </fieldset>
{:else if info.field.kind === 'object'}
  <fieldset class="nested">
    <legend>{label}</legend>
    {#if help}<p class="help">{help}</p>{/if}
    <SchemaForm
      schema={info.field.schema}
      type={info.field.type ?? info.key}
      {root}
      bind:value={() => (value ?? {}) as Record<string, unknown>, (v) => (value = v)}
    />
  </fieldset>
{:else}
  <div class="field" class:invalid={!durationOk || !urlOk}>
    <label for={id}>
      {label}{#if info.required}<span class="req" aria-hidden="true">*</span><span class="sr-only">({tx('required')})</span>{/if}
    </label>
    <div class="control">
      {#if info.field.kind === 'bool'}
        <input
          {id}
          type="checkbox"
          class="toggle"
          checked={value === undefined || value === null ? info.default === true : Boolean(value)}
          onchange={(e) => (value = e.currentTarget.checked)}
        />
      {:else if info.field.kind === 'enum'}
        {@const enumType = info.field.type ?? type}
        <select {id} value={text(value ?? info.default)} onchange={(e) => (value = e.currentTarget.value || null)}>
          {#if info.optional && info.default === undefined}<option value="">{tx('optional.unset')}</option>{/if}
          {#each info.field.options as o (o.value)}
            <option value={o.value} title={o.description}>{optionLabel(enumType, o.value, lang)}</option>
          {/each}
        </select>
      {:else if info.field.kind === 'integer' || info.field.kind === 'number'}
        {@const f = info.field}
        <input
          {id}
          type="number"
          min={f.min}
          max={f.max}
          step={f.kind === 'integer' ? 1 : 0.05}
          {placeholder}
          value={text(value)}
          oninput={(e) => {
            const s = e.currentTarget.value;
            value = s === '' ? null : Number(s);
          }}
        />
        {#if f.min !== undefined && f.max !== undefined}<span class="range">{f.min}–{f.max}</span>{/if}
      {:else if info.field.kind === 'hotkey'}
        <button
          {id}
          type="button"
          class="hotkey"
          class:recording
          onclick={() => {
            recording = true;
            hotkeyError = '';
          }}
          onkeydown={onHotkeyKey}
          onblur={() => (recording = false)}
        >
          {recording ? tx('hotkey.record') : text(value ?? info.default)}
        </button>
        {#if hotkeyError}<span class="error">{hotkeyError}</span>{/if}
      {:else if info.field.kind === 'color'}
        <input type="color" value={text(value) || '#7c5cff'} oninput={(e) => (value = e.currentTarget.value)} aria-label={label} />
        <input {id} class="short" value={text(value)} placeholder={tx('optional.unset')} onchange={(e) => setText(e.currentTarget.value)} />
        {#if value}<button type="button" class="ghost" onclick={() => (value = null)}>✕</button>{/if}
      {:else if info.field.kind === 'secret'}
        <select value={scheme} onchange={(e) => setSecretScheme(e.currentTarget.value as SecretScheme)} aria-label="{label}: {tx('secret.source')}">
          {#each schemes as s (s)}<option value={s}>{tx(`secret.${s}`)}</option>{/each}
        </select>
        <input
          {id}
          aria-required={info.required}
          aria-invalid={secretProblem !== null}
          value={rest}
          placeholder={scheme === 'vault' ? 'kv/scry/name#token' : scheme === 'env' ? 'SCRY_NAME_TOKEN' : 'scry/name'}
          onchange={(e) => setSecretRef(scheme, e.currentTarget.value)}
        />
        {#if storable}
          <button type="button" class="ghost" onclick={() => (storing = !storing)}>{tx('secret.store')}</button>
        {:else if scheme === 'credman' && rest}
          <span class="muted">{tx('secret.prefix')}</span>
        {/if}
      {:else if info.field.kind === 'list'}
        <div class="chips">
          {#each list as item, i (i)}
            <span class="chip">{item}<button type="button" aria-label="{tx('remove')} {item}" onclick={() => (value = list.filter((_, j) => j !== i))}>✕</button></span>
          {/each}
          <input
            {id}
            class="chip-input"
            bind:value={listInput}
            onkeydown={(e) => {
              if (e.key === 'Enter' || (e.key === ',' && !info.path)) {
                e.preventDefault();
                addToList();
              }
            }}
            onblur={addToList}
            placeholder={tx(info.path ? 'list.add.path' : 'list.add')}
          />
        </div>
        {#if browsable}<button type="button" class="ghost" onclick={browse}>{tx('browse')}</button>{/if}
      {:else}
        <input
          {id}
          type="text"
          spellcheck="false"
          {placeholder}
          aria-required={info.required}
          value={text(value)}
          onchange={(e) => setText(e.currentTarget.value)}
        />
        {#if browsable}<button type="button" class="ghost" onclick={browse}>{tx('browse')}</button>{/if}
        {#if info.emptyDisables && typeof info.default === 'string' && typeof value === 'string' && value !== info.default}
          <!-- Empty switches it off, so the default needs its own way back. -->
          <button type="button" class="ghost" onclick={() => (value = null)}>{tx('field.default', { value: info.default })}</button>
        {/if}
        {#if info.emptyDisables && value !== ''}
          <!-- After "Default" the field is empty already: clearing it would not count. -->
          <button type="button" class="ghost" onclick={() => (value = '')}>{tx('field.off')}</button>
        {/if}
      {/if}
    </div>
    {#if pickError}<p class="help error" role="status">{pickError}</p>{/if}
    {#if secretProblem}<p class="help error" role="alert">{tx(secretProblem)}</p>{/if}
    {#if help}<p class="help">{help}</p>{/if}
    {#if info.field.kind === 'secret'}<p class="help">{tx(`secret.about.${scheme}`)}</p>{/if}
    {#if storing}
      <div class="store">
        <input type="password" autocomplete="off" bind:value={secretValue} placeholder={tx('secret.value')} aria-label={tx('secret.value')} />
        <button type="button" onclick={storeSecret} disabled={!secretValue}>{tx('save')}</button>
        <button type="button" class="ghost" onclick={() => (storing = false)}>{tx('cancel')}</button>
      </div>
    {/if}
    {#if secretMessage}<p class="help {secretMessage.tone}" role="status">{secretMessage.text}</p>{/if}
  </div>
{/if}

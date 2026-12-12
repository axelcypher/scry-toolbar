<script lang="ts">
  import { language } from '../lib/i18n';
  import { settingsApi, type JsonSchema } from '../lib/ipc';
  import { recordHotkey } from './hotkey';
  import { commandErrorText } from './messages';
  import { fieldHelp, fieldLabel, fieldUnset, optionLabel } from './labels';
  import ObjectList from './ObjectList.svelte';
  import SchemaForm from './SchemaForm.svelte';
  import type { FieldInfo } from './schema';
  import { formContext } from './context';
  import { durationMs, durationText, joinDuration, splitDuration, UNIT_LABEL, UNITS, type Unit } from './duration';
  import { choicesOf, detectedOf } from './rules';
  import { credmanRuleSource, secretRefProblem, secretSchemes, splitSecretRef, standardSource, type SecretScheme } from './secretRef';
  import { tx } from './texts';

  let {
    info,
    type,
    value = $bindable(),
    root,
    found,
    entryName = '',
  }: {
    info: FieldInfo;
    type: string;
    value: unknown;
    root: JsonSchema;
    /** A value the page found for this field (overrides what rules.ts knows). */
    found?: string | null | undefined;
    /** Name of the entry the field belongs to (for the standard entry of a credential field). */
    entryName?: string;
  } = $props();

  const lang = $derived(language());
  const ctx = formContext();
  // Values the field takes from a known set, and a value Scry found by itself (rules.ts).
  const choices = $derived(choicesOf(type, info.key, ctx));
  const detected = $derived(found ?? detectedOf(type, info.key, ctx));
  /** "Other value…" was chosen: a text field for a value outside the set. */
  let typingOther = $state(false);
  /** Option values of a choice field that stand for something other than a value. */
  const OTHER = '(other)';
  const DEFAULT = '(default)';
  const OFF = '(off)';
  const label = $derived(fieldLabel(type, info.key, lang));
  const help = $derived(fieldHelp(type, info.key, lang, info.description));
  const id = $derived(`f-${type}-${info.key}`);
  // A credential field left empty reads the standard entry of the Credential Manager; the field
  // shows its Vault source (`apps/<path>#<FIELD>`).
  const standard = $derived(info.standard === undefined ? undefined : standardSource(info.standard, entryName));
  const standardText = $derived(
    standard === undefined ? null : standard === null ? tx('credential.no-default') : tx('credential.default', { name: standard }),
  );
  // An empty field shows what applies: the default, or "off" where an empty text switches the
  // feature off and the field holds that empty text.
  const placeholder = $derived(
    standardText !== null
      ? standardText
      : info.emptyDisables && value === ''
        ? tx('empty.off')
        : info.default !== undefined && typeof info.default !== 'object'
          ? String(info.default)
          : detected
            ? tx('detected.short')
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
  // source is kept while the name is still empty (the field then holds no reference). An empty
  // field with a standard shows its Vault source, so its source is "Vault": the shown default
  // typed in is that default (`vault:apps/<path>#<FIELD>`), not a name nobody fills.
  const schemes = $derived(secretSchemes(type));
  let chosenScheme = $state<SecretScheme | null>(null);
  const scheme = $derived(
    splitSecretRef(text(value)).scheme ?? chosenScheme ?? (standardText !== null && schemes.includes('vault') ? 'vault' : 'credman'),
  );
  const rest = $derived(splitSecretRef(text(value)).rest);
  const secretProblem = $derived(info.field.kind === 'secret' && rest !== '' ? secretRefProblem(scheme, rest) : null);
  let storing = $state(false);
  let secretValue = $state('');
  let secretMessage = $state<{ text: string; tone: 'ok' | 'error' } | null>(null);
  // Scry stores values only under its own prefix (the backend refuses anything else).
  const storable = $derived(scheme === 'credman' && rest.startsWith('scry/') && rest.length > 'scry/'.length);
  // A name under the rule (`apps/<path>/<FIELD>`) is an entry Castellan fills from Vault.
  const ruleSource = $derived(scheme === 'credman' ? credmanRuleSource(rest) : null);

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

  // Lists of texts or of whole numbers (status codes); a list with defaults shows them while it
  // is empty, and the first change starts from them.
  let listInput = $state('');
  let listError = $state('');
  const items = $derived(Array.isArray(value) ? (value as unknown[]) : []);
  const listDefaults = $derived(items.length === 0 ? (choices?.defaults ?? []) : []);
  const list = $derived(items.length > 0 ? items.map(String) : listDefaults);
  const numbers = $derived(info.field.kind === 'list' ? info.field.item : undefined);

  function addItem(v: string): void {
    const base: unknown[] = items.length > 0 ? items : listDefaults;
    if (numbers) {
      const n = Number(v);
      const min = numbers.min ?? 0;
      const max = numbers.max ?? Number.MAX_SAFE_INTEGER;
      if (!/^\d+$/.test(v) || n < min || n > max) {
        listError = tx('list.number', { min, max });
        return;
      }
      if (!base.includes(n)) value = [...base, n];
    } else if (!base.map(String).includes(v)) {
      value = [...base, v];
    }
    listError = '';
    listInput = '';
  }

  function addToList(): void {
    const parts = listInput.split(numbers ? /[\s,]+/ : /\n/).map((s) => s.trim()).filter(Boolean);
    if (parts.length === 0) {
      listInput = '';
      listError = '';
    }
    for (const p of parts) addItem(p);
  }

  function removeItem(i: number): void {
    const base: unknown[] = items.length > 0 ? items : listDefaults;
    const next = base.filter((_, j) => j !== i);
    // An empty list means the defaults again: the file then keeps no list at all.
    value = next.length === 0 && choices?.defaults ? null : next;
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

  // Durations: a number and a unit. A unit chosen while the field has no value of its own is
  // kept here until a number is typed; it never writes a value by itself.
  const ownDuration = $derived(info.field.kind === 'duration' ? splitDuration(text(value)) : null);
  const defaultDuration = $derived(splitDuration(typeof info.default === 'string' ? info.default : ''));
  let pickedUnit = $state<Unit | null>(null);
  const unit = $derived<Unit>(ownDuration?.unit ?? pickedUnit ?? defaultDuration?.unit ?? 's');
  const inRange = $derived.by(() => {
    const ms = durationMs(text(value));
    if (!info.range || ms === null) return true;
    const [lo, hi] = info.range.map(durationMs);
    return (lo === null || lo === undefined || ms >= lo) && (hi === null || hi === undefined || ms <= hi);
  });

  // Each check only for its kind of field (a switch's `true` is no duration).
  const durationOk = $derived(
    info.field.kind !== 'duration' || text(value) === '' || (/^\s*\d+\s*(ms|s|m|min|h|d)\s*$/.test(text(value)) && inRange),
  );
  const urlOk = $derived(info.field.kind !== 'url' || text(value) === '' || /^https?:\/\/[^\s/]+/.test(text(value)));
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
  <div class="field" class:field-invalid={!durationOk || !urlOk}>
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
          {#if info.optional && info.default === undefined}<option value="">{fieldUnset(type, info.key, lang) ?? tx('optional.unset')}</option>{/if}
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
        {@const system = ctx.systemAccent()}
        {#if value}
          <input type="color" value={text(value)} oninput={(e) => (value = e.currentTarget.value)} aria-label={label} />
          <input {id} class="short" value={text(value)} onchange={(e) => setText(e.currentTarget.value)} />
          <button type="button" class="ghost" onclick={() => (value = null)}>{tx('accent.system')}</button>
        {:else}
          <!-- Unset: the default colour (white, black in the light theme) applies; it is shown, not typed. -->
          <span class="swatch" style:background={system ?? 'transparent'} aria-hidden="true"></span>
          <span {id} class="detected">{tx('accent.system')}{#if system}&nbsp;<code>{system}</code>{/if}</span>
          <button type="button" class="ghost" onclick={() => (value = system ?? '#f2f2f2')}>{tx('accent.own')}</button>
        {/if}
      {:else if info.field.kind === 'secret'}
        <select class="secret-source" value={scheme} onchange={(e) => setSecretScheme(e.currentTarget.value as SecretScheme)} aria-label="{label}: {tx('secret.source')}">
          {#each schemes as s (s)}<option value={s}>{tx(`secret.${s}`)}</option>{/each}
        </select>
        <input
          {id}
          aria-required={info.required}
          aria-invalid={secretProblem !== null}
          value={rest}
          placeholder={standardText !== null && chosenScheme === null
            ? standardText
            : scheme === 'vault'
              ? 'apps/server/name/api-scry#TOKEN'
              : scheme === 'env'
                ? 'SCRY_NAME_TOKEN'
                : 'scry/name'}
          onchange={(e) => setSecretRef(scheme, e.currentTarget.value)}
        />
        {#if storable}
          <button type="button" class="ghost" onclick={() => (storing = !storing)}>{tx('secret.store')}</button>
        {:else if scheme === 'credman' && rest && ruleSource !== null}
          <span class="muted">{tx('secret.rule', { source: ruleSource })}</span>
        {:else if scheme === 'credman' && rest && secretProblem === null}
          <span class="muted">{tx('secret.prefix')}</span>
        {/if}
      {:else if info.field.kind === 'list' && choices}
        <!-- Known values are chosen from a list; another one only through "Other value…". -->
        <div class="chips">
          {#each list as item, i (i)}
            <span class="chip" class:chip-default={listDefaults.length > 0}>{item}<button type="button" aria-label="{tx('remove')} {item}" onclick={() => removeItem(i)}>✕</button></span>
          {/each}
          {#if typingOther}
            <input
              {id}
              class="chip-input"
              bind:value={listInput}
              onkeydown={(e) => {
                if (e.key === 'Enter' || e.key === ',') {
                  e.preventDefault();
                  addToList();
                } else if (e.key === 'Escape') {
                  typingOther = false;
                }
              }}
              onblur={() => {
                addToList();
                typingOther = false;
              }}
              placeholder={tx('list.add')}
            />
          {:else}
            <select
              {id}
              class="chip-select"
              value=""
              aria-label="{label}: {tx('list.add')}"
              onchange={(e) => {
                const v = e.currentTarget.value;
                e.currentTarget.value = '';
                if (v === OTHER) typingOther = true;
                else if (v) addItem(v);
              }}
            >
              <option value="">{tx('list.add')} …</option>
              {#each choices.options.filter((o) => !list.includes(o.value)) as o (o.value)}<option value={o.value}>{o.label}</option>{/each}
              {#if choices.custom}<option value={OTHER}>{tx('choice.other')}</option>{/if}
            </select>
          {/if}
        </div>
        {#if choices.defaults && items.length > 0}
          <button type="button" class="ghost" onclick={() => (value = null)}>{tx('field.reset')}</button>
        {/if}
      {:else if info.field.kind === 'list'}
        <div class="chips">
          {#each list as item, i (i)}
            <span class="chip">{item}<button type="button" aria-label="{tx('remove')} {item}" onclick={() => removeItem(i)}>✕</button></span>
          {/each}
          <input
            {id}
            class="chip-input"
            inputmode={numbers ? 'numeric' : undefined}
            aria-invalid={listError !== ''}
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
      {:else if info.field.kind === 'duration'}
        <!-- A number and a unit from a list; unset shows the default. -->
        <input
          {id}
          type="number"
          min="0"
          step="1"
          class="short"
          aria-invalid={!durationOk}
          placeholder={defaultDuration ? String(defaultDuration.n) : ''}
          value={ownDuration ? ownDuration.n : ''}
          oninput={(e) => {
            const s = e.currentTarget.value;
            value = s === '' ? null : joinDuration(Number(s), unit);
          }}
        />
        <select
          class="unit"
          value={unit}
          aria-label="{label}: {tx('unit')}"
          onchange={(e) => {
            const u = e.currentTarget.value as Unit;
            pickedUnit = u;
            // The number typed stays and gets the new unit; without one nothing is written.
            if (ownDuration) value = joinDuration(ownDuration.n, u);
          }}
        >
          {#each UNITS as u (u)}<option value={u}>{tx(UNIT_LABEL[u])}</option>{/each}
        </select>
        {#if info.range}<span class="range">{durationText(info.range[0])}–{durationText(info.range[1])}</span>{/if}
        {#if ownDuration}
          <button type="button" class="ghost" onclick={() => (value = null)}>{tx('field.reset')}</button>
        {:else if !defaultDuration}
          <!-- No default in the file format: the system (integration type) brings its own. -->
          <span class="muted">{tx('duration.kind-default')}</span>
        {/if}
      {:else if info.field.kind === 'string' && choices && !typingOther}
        <!-- A known set: chosen, not typed. Unset keeps the default; "Off" where empty switches
             the feature off; anything else through "Other value…". -->
        <select
          {id}
          value={value === undefined || value === null || value === info.default ? DEFAULT : value === '' ? OFF : text(value)}
          onchange={(e) => {
            const v = e.currentTarget.value;
            if (v === OTHER) typingOther = true;
            else if (v === DEFAULT) value = null;
            else if (v === OFF) value = '';
            else value = v;
          }}
        >
          <option value={DEFAULT}>
            {info.default !== undefined && info.default !== '' ? tx('choice.default', { value: String(info.default) }) : tx('optional.unset')}
          </option>
          {#if info.emptyDisables}<option value={OFF}>{tx('choice.off')}</option>{/if}
          <!-- The default is the first entry already: not offered a second time. -->
          {#each choices.options.filter((o) => o.value !== info.default) as o (o.value)}<option value={o.value}>{o.label}</option>{/each}
          {#if typeof value === 'string' && value !== '' && value !== info.default && !choices.options.some((o) => o.value === value)}
            <!-- A value outside the set (from the file, or typed): kept and shown as such. -->
            <option value={value}>{value} ({tx('choice.custom')})</option>
          {/if}
          {#if choices.custom}<option value={OTHER}>{tx('choice.other')}</option>{/if}
        </select>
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
        {#if choices}
          <button
            type="button"
            class="ghost"
            onclick={() => (typingOther = false)}>{tx('choice.back')}</button
          >
        {:else if info.emptyDisables && typeof info.default === 'string' && typeof value === 'string' && value !== info.default}
          <!-- Empty switches it off, so the default needs its own way back. -->
          <button type="button" class="ghost" onclick={() => (value = null)}>{tx('field.default', { value: info.default })}</button>
        {/if}
        {#if info.emptyDisables && value !== '' && !choices}
          <!-- After "Default" the field is empty already: clearing it would not count. -->
          <button type="button" class="ghost" onclick={() => (value = '')}>{tx('field.off')}</button>
        {/if}
      {/if}
    </div>
    {#if pickError}<p class="help error" role="status">{pickError}</p>{/if}
    {#if listError}<p class="help error" role="alert">{listError}</p>{/if}
    {#if listDefaults.length > 0}<p class="help">{tx('list.defaults')}</p>{/if}
    {#if info.field.kind === 'duration' && info.range && !inRange}
      <p class="help error" role="alert">{tx('duration.range', { min: durationText(info.range[0]), max: durationText(info.range[1]) })}</p>
    {/if}
    {#if secretProblem}<p class="help error" role="alert">{tx(secretProblem)}</p>{/if}
    {#if detected && (value === undefined || value === null || value === '')}
      <p class="help">{tx('detected')}&nbsp;<code class="found">{detected}</code></p>
    {/if}
    {#if help}<p class="help">{help}</p>{/if}
    {#if info.field.kind === 'secret'}
      <p class="help">{tx(standardText !== null && rest === '' ? 'secret.about.standard' : `secret.about.${scheme}`)}</p>
    {/if}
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

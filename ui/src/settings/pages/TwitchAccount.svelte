<script lang="ts">
  // The Twitch account of an entry: who is signed in, signing in with a code confirmed on
  // twitch.tv (the backend opens the page and keeps the token in the Credential Manager), and
  // signing out. Works on the saved entry, like the connection check; so does what it says
  // about the programs (Streamlink, Cavea, Chatterino) the backend found.
  import { untrack } from 'svelte';
  import { LogIn, LogOut } from '@lucide/svelte';
  import { settingsApi } from '../../lib/ipc';
  import { commandErrorText } from '../messages';
  import { tx } from '../texts';

  let {
    name,
    edited,
    revision,
    saved = null,
    found = $bindable(),
  }: {
    name: string;
    /** The entry has unsaved changes (sign-in uses the saved Client ID). */
    edited: boolean;
    /** Changes with every save: the state is read again. */
    revision: unknown;
    /** The entry as saved (the backend found its programs from these paths). */
    saved?: Record<string, unknown> | null;
    /** The programs the backend found, by field of the entry. */
    found?: { streamlink: string | null; cavea: string | null; chatterino: string | null } | undefined;
  } = $props();

  let login = $state<string | null>(null);
  let known = $state(false);
  let code = $state<string | null>(null);
  let busy = $state(false);
  /** The user cancelled the waiting sign-in: its end is no error. */
  let cancelling = $state(false);
  let message = $state<{ text: string; tone: 'ok' | 'error' } | null>(null);

  const PROGRAMS = [
    ['streamlink', 'Streamlink'],
    ['cavea', 'Cavea'],
    ['chatterino', 'Chatterino'],
  ] as const;
  // A saved path that does not exist: Scry looks on PATH instead, and says so.
  const missing = $derived(
    known && !edited
      ? PROGRAMS.flatMap(([key, program]) => {
          const given = typeof saved?.[key] === 'string' ? (saved[key] as string).trim() : '';
          const used = found?.[key] ?? null;
          return given !== '' && used !== given ? [{ program, used }] : [];
        })
      : [],
  );

  async function refresh(): Promise<void> {
    try {
      const s = await settingsApi.twitchState(name);
      login = s.login;
      found = { streamlink: s.streamlink, cavea: s.cavea, chatterino: s.chatterino };
      known = true;
    } catch {
      // Not saved yet: nothing to show until it is.
      login = null;
      found = { streamlink: null, cavea: null, chatterino: null };
      known = false;
    }
  }

  $effect(() => {
    void name;
    void revision;
    untrack(() => void refresh());
  });

  async function signIn(): Promise<void> {
    busy = true;
    cancelling = false;
    message = null;
    try {
      const c = await settingsApi.twitchSignIn(name);
      code = c.user_code;
      await settingsApi.twitchSignInWait(name);
    } catch (e) {
      if (!cancelling) message = { text: commandErrorText(e), tone: 'error' };
    } finally {
      code = null;
      cancelling = false;
      busy = false;
      await refresh();
    }
  }

  async function signOut(): Promise<void> {
    busy = true;
    message = null;
    try {
      await settingsApi.twitchSignOut(name);
    } catch (e) {
      message = { text: commandErrorText(e), tone: 'error' };
    } finally {
      busy = false;
      await refresh();
    }
  }
</script>

<div class="row twitch" role="group" aria-label={tx('twitch.account')}>
  {#if edited || !known}
    <span class="muted">{tx('vault.save-first')}</span>
  {:else if code}
    <span role="status">{tx('twitch.code', { code })}</span>
    <button
      class="ghost"
      onclick={() => {
        cancelling = true;
        void settingsApi.twitchSignInCancel(name);
      }}>{tx('cancel')}</button
    >
  {:else if login}
    <span class="ok">{tx('twitch.signed-in', { login })}</span>
    <button class="ghost" onclick={signOut} disabled={busy}><LogOut size={14} /> {tx('twitch.sign-out')}</button>
  {:else}
    <span class="muted">{tx('twitch.signed-out')}</span>
    <button onclick={signIn} disabled={busy}><LogIn size={14} /> {tx('twitch.sign-in')}</button>
  {/if}
</div>
{#if message && !code}<p class="help {message.tone}" role="status">{message.text}</p>{/if}
{#each missing as m (m.program)}
  <p class="help warning" role="status">
    {m.used ? tx('twitch.program.missing', { program: m.program, found: m.used }) : tx('twitch.program.none', { program: m.program })}
  </p>
{/each}

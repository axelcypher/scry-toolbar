// Reviewer-Tests Phase 5 (Network, home and services), Versuch 7 (Nachtrag, Twitch-Chat).
//
// Ziel: ui/src/review/phase-5-attempt-7.test.ts (Bericht: docs/reviews/phase-5-attempt-7.md).
// Geprüfter Stand: `4371b32` auf Branch `twitch-chat`.
//
// Die Gegenproben sichern die Behebung von P5v6-N2 (der Hinweis vergleicht mit dem
// gespeicherten Eintrag und schweigt bei ungespeicherten Änderungen), jetzt auch für
// Chatterino. Der `befund_`-Test belegt P5v7-N2: Ist Chatterino als Chat gewählt, aber weder
// angegeben noch gefunden, sagt die Karte nichts davon.

import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { fireEvent, render, screen } from '@testing-library/svelte';
import { mockIPC } from '@tauri-apps/api/mocks';
import { beforeEach, describe, expect, it } from 'vitest';
import { setLanguage } from '../lib/i18n';
import Integrations from '../settings/pages/Integrations.svelte';

const schema = JSON.parse(readFileSync(resolve(import.meta.dirname, '../../../schema/scry.schema.json'), 'utf8'));

let handlers: Record<string, (args: Record<string, unknown>) => unknown>;

beforeEach(() => {
  setLanguage('en');
  handlers = {};
  mockIPC(
    (cmd, args) => {
      const h = handlers[cmd];
      return h ? h((args ?? {}) as Record<string, unknown>) : null;
    },
    { shouldMockEvents: true },
  );
});

const FOUND = String.raw`C:\Users\me\AppData\Local\Programs\Chatterino\chatterino.exe`;

describe('Twitch-Karte: Chatterino', () => {
  it('ein gespeicherter, fehlender Chatterino-Pfad wird mit dem Fund genannt', async () => {
    handlers.twitch_state = () => ({ login: 'viewer', streamlink: null, chatterino: FOUND });
    const saved = { twitch: [{ name: 'me', client_id: 'abc123', chat: 'chatterino', chatterino: String.raw`D:\gone\chatterino.exe` }] };
    render(Integrations, { props: { schema, value: structuredClone(saved), saved } });
    await fireEvent.click(screen.getByRole('button', { name: /^\s*me/ }));
    expect(await screen.findByText(/Chatterino: The path given does not exist; C:.Users.me.AppData.Local.Programs.Chatterino.chatterino\.exe is used/)).toBeTruthy();
  });

  it('ein ungespeicherter Pfad ergibt keinen Hinweis', async () => {
    handlers.twitch_state = () => ({ login: 'viewer', streamlink: null, chatterino: FOUND });
    const saved = { twitch: [{ name: 'me', client_id: 'abc123', chat: 'chatterino' }] };
    render(Integrations, { props: { schema, value: structuredClone(saved), saved } });
    await fireEvent.click(screen.getByRole('button', { name: /^\s*me/ }));
    await screen.findAllByText(/Programs.Chatterino.chatterino\.exe/);
    const field = document.querySelector('[id="f-TwitchConfig-chatterino"]') as HTMLInputElement;
    expect(field).toBeTruthy();
    await fireEvent.input(field, { target: { value: String.raw`E:\tools\chatterino.exe` } });
    expect(screen.queryByText(/The path given does not exist/)).toBeNull();
  });

  it('befund_gewaehltes_aber_nicht_gefundenes_chatterino_bleibt_unerwaehnt', async () => {
    handlers.twitch_state = () => ({ login: 'viewer', streamlink: null, chatterino: null });
    const saved = { twitch: [{ name: 'me', client_id: 'abc123', chat: 'chatterino' }] };
    render(Integrations, { props: { schema, value: structuredClone(saved), saved } });
    await fireEvent.click(screen.getByRole('button', { name: /^\s*me/ }));
    await screen.findByText(/Signed in as|viewer/);
    // Enter öffnet so den Kanal und meldet danach „Chatterino was not found“; die Karte sollte
    // das vorher sagen.
    expect(screen.queryByText(/Chatterino.*(not found|was not found|no .*found)/i)).toBeTruthy();
  });
});

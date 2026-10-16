// Reviewer-Tests Phase 5 (Network, home and services), Versuch 6 (Nachtrag, Twitch, Oberfläche).
//
// Gehört nach `ui/src/review/phase-5-attempt-6.test.ts`. Bericht: docs/reviews/phase-5-attempt-6.md.
//
// Geprüfter Stand: `ac60070` auf Zweig `twitch`. Der Test mit dem Präfix `befund_` schlägt dort
// erwartungsgemäß fehl (P5v6-N2); die übrigen bestehen.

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

const found = String.raw`C:\Streamlink\bin\streamlink.exe`;

describe('Twitch-Karte: Hinweis auf einen fehlenden Streamlink', () => {
  it('ein gespeicherter, vorhandener Pfad ergibt keinen Hinweis', async () => {
    handlers.twitch_state = () => ({ login: 'viewer', streamlink: found });
    const saved = { twitch: [{ name: 'me', client_id: 'abc123', streamlink: found }] };
    render(Integrations, { props: { schema, value: structuredClone(saved), saved } });
    await fireEvent.click(screen.getByRole('button', { name: /^\s*me/ }));
    expect(await screen.findByText('Signed in as viewer')).toBeTruthy();
    expect(screen.queryByText(/The Streamlink given does not exist/)).toBeNull();
  });

  // P5v6-N2: `configured` ist der ungespeicherte Entwurf, `streamlink` der Fund zum gespeicherten
  // Eintrag. Wer einen anderen (vorhandenen) Pfad eintippt, liest bis zum Speichern „Den
  // angegebenen Streamlink gibt es nicht“, ohne dass das Backend den neuen Pfad je gesehen hat.
  it('befund_ein_ungespeicherter_pfad_heisst_nicht_vorhanden', async () => {
    handlers.twitch_state = () => ({ login: 'viewer', streamlink: found });
    const saved = { twitch: [{ name: 'me', client_id: 'abc123', streamlink: found }] };
    const value = { twitch: [{ name: 'me', client_id: 'abc123', streamlink: String.raw`D:\Tools\streamlink.exe` }] };
    render(Integrations, { props: { schema, value, saved } });
    await fireEvent.click(screen.getByRole('button', { name: /^\s*me/ }));
    expect((await screen.findAllByText(/^Save first/)).length).toBeGreaterThan(0);
    expect(
      screen.queryByText(/The Streamlink given does not exist/),
      'Hinweis zu einem Pfad, den noch niemand geprüft hat',
    ).toBeNull();
  });
});

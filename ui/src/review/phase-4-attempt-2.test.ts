// Reviewer-Tests Phase 4 (Infrastructure), Versuch 2 (Oberfläche).
//
// Übernommen aus review-tests/phase-4-attempt-2.test.ts (Bericht: docs/reviews/phase-4-attempt-2.md).
//
// Geprüfter Stand: `601bb35`. Der Test zu P4v2-N2 (vorher mit dem Präfix `befund_`) besteht nach
// der Behebung; die übrigen bestanden schon und sichern die Verbindungsprüfung und die Fehler beim
// Einrichten auf der Seite „Integrationen“ sowie die Statuszeile mit unbekannten Quellen ab.

import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { fireEvent, render, screen } from '@testing-library/svelte';
import { mockIPC } from '@tauri-apps/api/mocks';
import { beforeEach, describe, expect, it } from 'vitest';
import { setLanguage } from '../lib/i18n';
import type { StatusLine, UiState } from '../lib/types';
import Launcher from '../launcher/Launcher.svelte';
import Integrations from '../settings/pages/Integrations.svelte';

const schema = JSON.parse(readFileSync(resolve(import.meta.dirname, '../../../schema/scry.schema.json'), 'utf8'));

type Call = { cmd: string; args: Record<string, unknown> };
let calls: Call[];
let handlers: Record<string, (args: Record<string, unknown>) => unknown>;
let statusLine: StatusLine;

const ui: UiState = {
  version: '0.1.0',
  version_label: '0.1.0',
  language: 'de',
  theme: 'dark',
  accent: '#7c5cff',
  system_accent: '#7c5cff',
  backdrop: 'mica',
  width: 760,
  visible_results: 8,
  font_scale: 1,
  animations: false,
  status_line: true,
  preview: true,
  hotkey: 'Alt+Space',
  hotkey_error: null,
  diagnostics: [],
};

beforeEach(() => {
  setLanguage('de');
  calls = [];
  handlers = {};
  statusLine = { empty: true, worst: null, ok: 0, degraded: 0, down: 0, unknown: 0, problems: [], text: 'Scry' };
  mockIPC(
    (cmd, args) => {
      const a = (args ?? {}) as Record<string, unknown>;
      calls.push({ cmd, args: a });
      if (cmd === 'ui_state_get') return ui;
      if (cmd === 'status_get') return statusLine;
      const h = handlers[cmd];
      return h ? h(a) : null;
    },
    { shouldMockEvents: true },
  );
});

const docker = { name: 'd1', url: 'http://docker.example.internal:2375', enabled: false };

describe('Verbindungsprüfung', () => {
  it('prüft auch einen gespeicherten, abgeschalteten Eintrag und nennt die Probleme auf Deutsch', async () => {
    handlers.integration_check = () => ({
      checks: 3,
      worst: 'down',
      problems: [{ title: 'web', health: 'down', detail: 'Restarting (1)' }],
    });
    render(Integrations, { props: { schema, value: { docker: [{ ...docker }] }, saved: { docker: [{ ...docker }] } } });
    await fireEvent.click(screen.getByRole('button', { name: /d1/ }));
    const button = screen.getByRole('button', { name: /Verbindung prüfen/ });
    expect(button).not.toBeDisabled();
    await fireEvent.click(button);
    expect(await screen.findByText('Verbunden, 1 mit Problemen: web – Restarting (1)')).toBeTruthy();
    expect(calls.filter((c) => c.cmd === 'integration_check')[0]!.args).toEqual({ kind: 'docker', name: 'd1' });
  });

  it('meldet einen noch nicht gespeicherten Eintrag als solchen', async () => {
    handlers.integration_check = () => {
      throw { code: 'integration-unknown', message: 'the saved configuration has no docker entry named "d1"' };
    };
    render(Integrations, { props: { schema, value: { docker: [{ ...docker }] }, saved: { docker: [{ ...docker }] } } });
    await fireEvent.click(screen.getByRole('button', { name: /d1/ }));
    await fireEvent.click(screen.getByRole('button', { name: /Verbindung prüfen/ }));
    expect(await screen.findByText(/Dieser Eintrag ist noch nicht gespeichert/)).toBeTruthy();
  });

  // P4v2-N2: Das Ergebnis hängt an Typ und Name. Wird der Eintrag geändert und gespeichert,
  // erscheint wieder das Ergebnis der alten Adresse („Verbindung in Ordnung“), obwohl die neue nie
  // geprüft wurde.
  it('ein Ergebnis gilt nicht mehr, wenn der Eintrag geändert und gespeichert wurde', async () => {
    handlers.integration_check = () => ({ checks: 2, worst: 'ok', problems: [] });
    const before = { ...docker, enabled: true };
    const { rerender } = render(Integrations, {
      props: { schema, value: { docker: [{ ...before }] }, saved: { docker: [{ ...before }] } },
    });
    await fireEvent.click(screen.getByRole('button', { name: /d1/ }));
    await fireEvent.click(screen.getByRole('button', { name: /Verbindung prüfen/ }));
    expect(await screen.findByText('Verbindung in Ordnung · 2 Prüfungen')).toBeTruthy();
    // Andere Adresse, dann gespeichert: Entwurf und gespeicherter Stand sind wieder gleich.
    const after = { ...before, url: 'http://docker2.example.internal:2375' };
    await rerender({ schema, value: { docker: [{ ...after }] }, saved: { docker: [{ ...after }] } });
    expect(screen.queryByText('Verbindung in Ordnung · 2 Prüfungen')).toBeNull();
  });

  it('zeigt den Grund eines nicht einrichtbaren Eintrags nur auf seiner Karte', () => {
    const failure = {
      severity: 'error' as const,
      path: 'integrations.docker',
      line: null,
      message: 'Docker "d1" cannot be set up: invalid PEM; the entry "d1" is skipped',
      code: 'integration-setup',
      effects: ['entry-skipped'],
      args: { kind: 'docker', system: 'Docker', name: 'd1', entry: 'd1', detail: 'invalid PEM' },
    };
    render(Integrations, {
      props: {
        schema,
        value: { docker: [{ ...docker }, { ...docker, name: 'd2' }], glances: [{ name: 'd1', url: 'http://gl.example.internal:61208' }] },
        saved: { docker: [{ ...docker }] },
        diagnostics: [failure],
      },
    });
    const alerts = screen.getAllByRole('alert');
    expect(alerts).toHaveLength(1);
    expect(alerts[0]).toHaveTextContent('Docker „d1“ lässt sich nicht einrichten: invalid PEM');
  });
});

describe('Statuszeile mit Quellen ohne Antwort', () => {
  // Angepasst nach P4v2-N1: „unbekannt“ gilt für Quellen ohne Antwort und unbekannte Prüfungen.
  it('meldet „unbekannt“ statt „alles in Ordnung“, solange eine Quelle schweigt', async () => {
    statusLine = { empty: false, worst: 'unknown', ok: 4, degraded: 0, down: 0, unknown: 1, problems: [], text: 'Scry – 1 unbekannt' };
    render(Launcher);
    const line = await screen.findByRole('button', { name: 'Probleme anzeigen (!)' });
    expect(line).toHaveTextContent('Homelab: 1 unbekannt');
    expect(line).not.toHaveTextContent('alles in Ordnung');
  });
});

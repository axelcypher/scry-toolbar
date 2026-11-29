// Reviewer-Tests Phase 4 (Infrastructure), Versuch 1 (Oberfläche).
//
// Gehört nach `ui/src/review/phase-4-attempt-1.test.ts`. Bericht: docs/reviews/phase-4-attempt-1.md.
//
// Alle Tests bestehen mit dem Stand 9e27d16. Sie sichern ab: deutsche Beschriftungen und
// Hilfetexte für jedes Feld jedes Integrationstyps (aus dem Schema abgeleitet, damit ein neues
// Feld ohne Text auffällt), die Seite „Integrationen“ mit allen Typen auf Deutsch und die
// Statuszeile des Launchers auf Deutsch (Texte, Tooltip, Klick auf „!“). Die Befunde dieser
// Runde liegen im Backend (phase-4-attempt-1.rs).

import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { emit } from '@tauri-apps/api/event';
import { mockIPC } from '@tauri-apps/api/mocks';
import { beforeEach, describe, expect, it } from 'vitest';
import { setLanguage } from '../lib/i18n';
import type { StatusLine, UiState } from '../lib/types';
import Launcher from '../launcher/Launcher.svelte';
import Integrations from '../settings/pages/Integrations.svelte';
import { fieldHelp, fieldLabel } from '../settings/labels';

const schema = JSON.parse(readFileSync(resolve(import.meta.dirname, '../../../schema/scry.schema.json'), 'utf8'));

const TYPES = [
  'ServiceConfig',
  'ProxmoxConfig',
  'PbsConfig',
  'KomodoConfig',
  'DockerConfig',
  'GlancesConfig',
  'KubernetesConfig',
  'ArgoCdConfig',
  'HealthCheck',
  'Tls',
];

type Call = { cmd: string; args: Record<string, unknown> };
let calls: Call[];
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
  statusLine = { empty: true, worst: null, ok: 0, degraded: 0, down: 0, unknown: 0, problems: [], text: 'Scry' };
  mockIPC(
    (cmd, args) => {
      calls.push({ cmd, args: (args ?? {}) as Record<string, unknown> });
      if (cmd === 'ui_state_get') return ui;
      if (cmd === 'status_get') return statusLine;
      return null;
    },
    { shouldMockEvents: true },
  );
});

describe('Beschriftungen der Integrationen', () => {
  it('jedes Feld jedes Typs hat eine deutsche Beschriftung und einen Hilfetext', () => {
    const missing: string[] = [];
    for (const type of TYPES) {
      const def = schema.$defs[type];
      expect(def, type).toBeTruthy();
      for (const key of Object.keys(def.properties ?? {})) {
        const label = fieldLabel(type, key, 'de');
        const help = fieldHelp(type, key, 'de');
        if (label === key.replaceAll('_', ' ') && !['url', 'tls'].includes(key)) missing.push(`${type}.${key} (Beschriftung)`);
        if (!help) missing.push(`${type}.${key} (Hilfe)`);
      }
    }
    expect(missing).toEqual([]);
  });
});

describe('Seite „Integrationen“', () => {
  it('bietet alle Typen auf Deutsch an und legt einen Eintrag mit deutschen Feldern an', async () => {
    // Angepasst nach der UI-Politur (Zweig ui-polish): ein Auswahlfeld „Integration hinzufügen“
    // statt eines Knopfs und eines Leer-Textes je Typ.
    render(Integrations, { props: { schema, value: {} } });
    const list = screen.getByRole('combobox', { name: 'Integration hinzufügen' }) as HTMLSelectElement;
    const offered = [...list.options].map((o) => o.textContent?.trim());
    for (const system of ['Proxmox VE', 'Proxmox Backup Server', 'Komodo', 'Docker', 'Glances', 'Kubernetes', 'Argo CD']) {
      expect(offered, system).toContain(system);
    }
    expect(screen.getByText(/Noch keine Integration eingerichtet/)).toBeTruthy();
    const kubernetes = [...list.options].find((o) => o.textContent?.trim() === 'Kubernetes')!;
    await fireEvent.change(list, { target: { value: kubernetes.value } });
    expect(screen.getByText('new-1')).toBeTruthy();
    expect(screen.getByText('API-Server')).toBeTruthy();
    expect(screen.getByText('Namespaces')).toBeTruthy();
  });
});

describe('Statuszeile des Launchers', () => {
  it('nennt Störungen auf Deutsch, listet sie im Tooltip und führt zu „!“', async () => {
    statusLine = {
      empty: false,
      worst: 'down',
      ok: 7,
      degraded: 1,
      down: 1,
      unknown: 0,
      problems: [
        { source: 'Proxmox lab', title: 'pve2', health: 'down', detail: 'Knoten offline' },
        { source: 'Proxmox Backup backup', title: 'main', health: 'degraded', detail: '93 % belegt' },
      ],
      text: 'Scry – 2 Störungen',
    };
    render(Launcher);
    const line = await screen.findByRole('button', { name: 'Probleme anzeigen (!)' });
    expect(line).toHaveTextContent('Homelab: 2 Störung(en)');
    expect(line).toHaveTextContent('pve2 – Knoten offline');
    expect(line).toHaveTextContent('7 ok · 1 beeinträchtigt · 1 gestört');
    expect(line.getAttribute('title')).toBe('Proxmox lab: pve2 – Knoten offline\nProxmox Backup backup: main – 93 % belegt');
    await fireEvent.click(line);
    await waitFor(() => expect(calls.filter((c) => c.cmd === 'search').at(-1)?.args.query).toBe('!'));
    await emit('status-changed', { ...statusLine, worst: 'ok', degraded: 0, down: 0, problems: [] });
    expect(await screen.findByText('Homelab: alles in Ordnung')).toBeTruthy();
  });

  it('bleibt ohne Systeme mit Status verborgen', async () => {
    render(Launcher);
    await screen.findByRole('combobox');
    await new Promise((r) => setTimeout(r, 20));
    expect(screen.queryByRole('button', { name: 'Probleme anzeigen (!)' })).toBeNull();
  });
});

import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { mockIPC } from '@tauri-apps/api/mocks';
import { beforeEach, describe, expect, it } from 'vitest';
import { setLanguage } from '../../lib/i18n';
import type { AiToolStatus } from '../../lib/types';
import Ai from './Ai.svelte';

const schema = JSON.parse(readFileSync(resolve(import.meta.dirname, '../../../../schema/scry.schema.json'), 'utf8'));

type Call = { cmd: string; args: Record<string, unknown> };
let calls: Call[];
let status: AiToolStatus[];

beforeEach(() => {
  setLanguage('de');
  calls = [];
  status = [
    { tool: 'claude', enabled: true, program: 'C:\\Tools\\claude.exe', source: 'path', version: '2.1.0 (Claude Code)' },
    {
      tool: 'codex',
      enabled: true,
      error: { code: 'script-only', message: 'found only the script', detail: 'C:\\Users\\me\\AppData\\Roaming\\npm\\codex.cmd' },
    },
  ];
  mockIPC(
    (cmd, args) => {
      calls.push({ cmd, args: (args ?? {}) as Record<string, unknown> });
      if (cmd === 'ai_check') return status;
      return null;
    },
    { shouldMockEvents: true },
  );
});

const cmds = (name: string) => calls.filter((c) => c.cmd === name);

describe('AI page', () => {
  it('shows what was found, in German, and checks again on request', async () => {
    render(Ai, { props: { schema, revision: 'r1', value: { enabled: true, claude: {}, codex: {} } } });
    expect(await screen.findByText('Gefunden: C:\\Tools\\claude.exe · Version 2.1.0 (Claude Code)')).toBeTruthy();
    expect(
      screen.getByText(/Gefunden wurde nur ein Skript \(C:\\Users\\me\\AppData\\Roaming\\npm\\codex\.cmd\)\. Scry startet keine Skripte/),
    ).toBeTruthy();
    // What Scry does with the programs, and what not.
    expect(screen.getByText(/liest, kopiert oder speichert deren Zugangsdaten nie/)).toBeTruthy();
    expect(screen.getByText(/ob dessen Bedingungen diese Nutzung erlauben, prüfst du selbst/)).toBeTruthy();
    // The fields of both programs, with labels; the path can be chosen in a dialog.
    expect(screen.getByRole('heading', { name: 'Claude Code' })).toBeTruthy();
    expect(screen.getByRole('heading', { name: 'Codex' })).toBeTruthy();
    expect(screen.getAllByText('Programm').length).toBe(2);
    expect(screen.getAllByRole('button', { name: /Durchsuchen/ }).length).toBeGreaterThanOrEqual(2);
    expect(screen.getByText('Sitzungen behalten')).toBeTruthy();
    expect(screen.getByText('Standardprogramm')).toBeTruthy();

    status = [{ tool: 'claude', enabled: false }, { tool: 'codex', enabled: true, program: 'C:\\x\\codex.exe', source: 'npm-package', version: 'codex-cli 1.0' }];
    await fireEvent.click(screen.getByRole('button', { name: /Erneut prüfen/ }));
    await waitFor(() => expect(cmds('ai_check').length).toBe(2));
    expect(await screen.findByText('Ausgeschaltet.')).toBeTruthy();
    expect(screen.getByText('Gefunden (aus dem npm-Paket): C:\\x\\codex.exe · Version codex-cli 1.0')).toBeTruthy();
  });

  it('Codex reads no files unless allowed, with a warning what that means', async () => {
    render(Ai, { props: { schema, revision: 'r1', value: { enabled: true, claude: {}, codex: {} } } });
    const codex = screen.getByRole('heading', { name: 'Codex' }).closest('section')!;
    // Once, in the Codex section, off by default.
    expect(screen.getAllByText('Codex darf Dateien lesen')).toHaveLength(1);
    const box = within(codex).getByRole('checkbox', { name: /Codex darf Dateien lesen/ }) as HTMLInputElement;
    expect(box.checked).toBe(false);
    const note = within(codex).getByRole('note');
    expect(note).toHaveTextContent(
      'kann Codex jede Datei lesen, die dein Konto lesen kann, auch Schlüssel und die Anmeldedateien anderer Programme, und schickt, was es liest, an den Anbieter',
    );
    expect(note).toHaveClass('muted');
    await fireEvent.click(box);
    expect(box.checked).toBe(true);
    expect(note).toHaveClass('warn');
  });

  it('says that unsaved changes are not checked yet', async () => {
    setLanguage('en');
    render(Ai, { props: { schema, revision: 'r1', dirty: true, value: {} } });
    expect(await screen.findByText('The saved settings are checked; save changes first.')).toBeTruthy();
    expect(await screen.findByText(/Found: C:\\Tools\\claude\.exe/)).toBeTruthy();
  });
});

// Reviewer-Tests Phase 1 (Nachtrag „Zugangsdaten aus Standardpfaden“), Versuch 5. Geprüfter
// Stand: c038503. Zum Ausführen nach ui/src/review/ kopieren.
//
// Hält P1v5-N1 fest: Das leere Feld zeigt die Vault-Quelle mit `#` als Platzhalter, die Quelle
// steht aber auf „Windows-Tresor“ (credman). Wer den gezeigten Standard abtippt, erhält
// `credman:apps/…#TOKEN`: keine Warnung, nicht nach der Regel, nicht in der App-Liste.
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';
import { fireEvent, render, screen } from '@testing-library/svelte';
import { setLanguage } from '../lib/i18n';
import SchemaForm from '../settings/SchemaForm.svelte';

const schema = JSON.parse(readFileSync(resolve(import.meta.dirname, '../../../schema/scry.schema.json'), 'utf8'));

describe('P1v5-N1: gezeigter Standard als credman:-Name', () => {
  it('wird ohne Hinweis als Tresor-Name übernommen', async () => {
    setLanguage('en');
    render(SchemaForm, {
      props: { schema: schema.$defs.GiteaConfig, type: 'GiteaConfig', root: schema, value: { name: 'git', url: 'https://git.example.internal' } },
    });
    const input = screen.getByPlaceholderText('Default: apps/server/gitea/api-scry#TOKEN') as HTMLInputElement;
    const source = screen.getByRole('combobox', { name: 'Token: source' }) as HTMLSelectElement;
    // Die Quelle steht beim leeren Feld auf dem Windows-Tresor.
    expect(source.value).toBe('credman');
    await fireEvent.change(input, { target: { value: 'apps/server/gitea/api-scry#TOKEN' } });
    expect(source.value).toBe('credman');
    // Kein Problem gemeldet, obwohl der Name nicht der Regel folgt.
    expect(input.getAttribute('aria-invalid')).toBe('false');
    // Der einzige Hinweis spricht vom Präfix scry/.
    expect(screen.getByText(/only under a name that starts with "scry\/"/)).toBeTruthy();
  });

  it('auch ein Name nach der Regel bekommt den Hinweis „nur unter scry/“', async () => {
    setLanguage('en');
    render(SchemaForm, {
      props: {
        schema: schema.$defs.GiteaConfig,
        type: 'GiteaConfig',
        root: schema,
        value: { name: 'git', url: 'https://git.example.internal', token: 'credman:apps/server/gitea/api-scry/TOKEN' },
      },
    });
    // Der Eintrag steht in der App-Liste und lässt sich auf der Seite „Credentials“ speichern.
    expect(screen.getByText(/only under a name that starts with "scry\/"/)).toBeTruthy();
  });
});

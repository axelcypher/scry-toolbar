// Reviewer-Tests Phase 1 (Nachtrag „Zugangsdaten“), Versuch 6. Geprüfter Stand: eb19028.
// Vorübergehend als ui/src/review/zz-review-p1v6.test.ts ausgeführt.
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';
import { fireEvent, render, screen } from '@testing-library/svelte';
import { setLanguage } from '../lib/i18n';
import SchemaForm from '../settings/SchemaForm.svelte';
import { secretRefProblem } from '../settings/secretRef';

const schema = JSON.parse(readFileSync(resolve(import.meta.dirname, '../../../schema/scry.schema.json'), 'utf8'));

describe('review p1v6', () => {
  it('Quelle „Windows-Tresor“ bewusst gewählt: der abgetippte Standard wird abgelehnt', async () => {
    setLanguage('en');
    let value: Record<string, unknown> = { name: 'git', url: 'https://git.example.internal' };
    render(SchemaForm, {
      props: {
        schema: schema.$defs.GiteaConfig,
        type: 'GiteaConfig',
        root: schema,
        get value() {
          return value;
        },
        set value(v) {
          value = v;
        },
      },
    });
    const source = screen.getByRole('combobox', { name: 'Token: source' }) as HTMLSelectElement;
    await fireEvent.change(source, { target: { value: 'credman' } });
    const input = screen.getByRole('textbox', { name: /Token/ }) as HTMLInputElement;
    await fireEvent.change(input, { target: { value: 'apps/server/gitea/api-scry#TOKEN' } });
    expect(value.token).toBe('credman:apps/server/gitea/api-scry#TOKEN');
    // Die Form gibt den Wert nach außen; neu gezeichnet mit diesem Wert zeigt das Feld den Fehler.
    document.body.innerHTML = '';
    render(SchemaForm, { props: { schema: schema.$defs.GiteaConfig, type: 'GiteaConfig', root: schema, value } });
    expect(screen.getByRole('alert')).toHaveTextContent('A name under "apps/" is an entry Castellan creates from Vault');
  });

  it('Hinweis: aria-invalid folgt in diesem Testaufbau der Eingabe nicht (die Prüfung im Test von eb19028 kann nicht fehlschlagen)', async () => {
    setLanguage('en');
    let value: Record<string, unknown> = { name: 'git', url: 'https://git.example.internal' };
    render(SchemaForm, {
      props: {
        schema: schema.$defs.GiteaConfig,
        type: 'GiteaConfig',
        root: schema,
        get value() {
          return value;
        },
        set value(v) {
          value = v;
        },
      },
    });
    const input = screen.getByPlaceholderText('Default: apps/server/gitea/api-scry#TOKEN') as HTMLInputElement;
    await fireEvent.change(input, { target: { value: 'apps/server/gitea/api-scry' } });
    expect(value.token).toBe('vault:apps/server/gitea/api-scry');
    expect(input.getAttribute('aria-invalid')).toBe('false');
  });

  it('„apps“ allein und Namen, die nur so beginnen, bleiben Namen von Hand', () => {
    expect(secretRefProblem('credman', 'apps')).toBeNull();
    expect(secretRefProblem('credman', 'apps-old/x#y')).toBeNull();
    expect(secretRefProblem('credman', ' apps/x#y')).not.toBeNull();
  });
});

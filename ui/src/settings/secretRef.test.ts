import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';
import { setLanguage } from '../lib/i18n';
import { fireEvent, render, screen } from '@testing-library/svelte';
import SchemaForm from './SchemaForm.svelte';
import { fieldsOf } from './schema';
import { credmanRuleSource, secretRefProblem, secretSchemes, splitSecretRef, standardSource } from './secretRef';
import { describePath } from './where';

const schema = JSON.parse(readFileSync(resolve(import.meta.dirname, '../../../schema/scry.schema.json'), 'utf8'));

describe('secret references', () => {
  it('follow the rules of the backend', () => {
    expect(secretRefProblem('credman', 'scry/proxmox')).toBeNull();
    expect(secretRefProblem('credman', '')).toBe('secret.problem.credman-empty');
    expect(secretRefProblem('credman', 'x'.repeat(257))).toBe('secret.problem.credman-long');
    // Bytes count, as in the backend: 128 umlauts are 256 bytes, 129 are too many.
    expect(secretRefProblem('credman', 'ä'.repeat(128))).toBeNull();
    expect(secretRefProblem('credman', 'ä'.repeat(129))).toBe('secret.problem.credman-long');
    expect(secretRefProblem('credman', 'scry/a\u0085b')).toBe('secret.problem.credman-long');
    expect(secretRefProblem('env', 'SCRY_PROXMOX_TOKEN')).toBeNull();
    expect(secretRefProblem('env', '_X1')).toBeNull();
    for (const bad of ['scry/proxmox', '1ABC', 'MY-TOKEN', '']) expect(secretRefProblem('env', bad), bad).toBe('secret.problem.env-name');
    expect(secretRefProblem('vault', 'kv/scry/proxmox#token')).toBeNull();
    expect(secretRefProblem('vault', 'kv/data/scry/proxmox#token')).toBeNull();
    expect(secretRefProblem('vault', 'kv/scry/proxmox')).toBe('secret.problem.vault-field');
    expect(secretRefProblem('vault', 'kv/scry#')).toBe('secret.problem.vault-field');
    expect(secretRefProblem('vault', 'kv#token')).toBe('secret.problem.vault-path');
    expect(secretRefProblem('vault', 'kv/../x#token')).toBe('secret.problem.vault-dots');
  });

  it('split into source and name', () => {
    expect(splitSecretRef('env:SCRY_TOKEN')).toEqual({ scheme: 'env', rest: 'SCRY_TOKEN' });
    expect(splitSecretRef('credman:scry/a:b')).toEqual({ scheme: 'credman', rest: 'scry/a:b' });
    expect(splitSecretRef('')).toEqual({ scheme: null, rest: '' });
    expect(splitSecretRef('keyring:x').scheme).toBeNull();
  });

  it('name the standard source of an empty credential field', () => {
    expect(standardSource('apps/server/proxmox/api-scry#TOKEN_SECRET', 'cluster')).toBe('apps/server/proxmox/api-scry#TOKEN_SECRET');
    expect(standardSource('apps/server/{name}/api-scry#TOKEN', 'k3s')).toBe('apps/server/k3s/api-scry#TOKEN');
    // Without a name yet the placeholder stays; a name that is no path segment gives no standard.
    expect(standardSource('apps/server/{name}/api-scry#TOKEN', '')).toBe('apps/server/{name}/api-scry#TOKEN');
    for (const bad of ['.', '..', 'my nas', 'a/b']) expect(standardSource('apps/server/{name}/api-scry#TOKEN', bad), bad).toBeNull();
    // A fixed path does not depend on the name.
    expect(standardSource('apps/server/argocd/api-scry#TOKEN', 'my argo')).toBe('apps/server/argocd/api-scry#TOKEN');
  });

  it('know the credential names under the rule, as scry_config::standard::credman_source', () => {
    expect(credmanRuleSource('apps/server/gitea/api-scry/TOKEN')).toBe('apps/server/gitea/api-scry#TOKEN');
    expect(credmanRuleSource('apps/x/TOKEN')).toBe('apps/x#TOKEN');
    expect(credmanRuleSource('apps/data/TOKEN')).toBe('apps/data#TOKEN');
    expect(credmanRuleSource('apps/1/2/3/4/5/6/7/8/T')).toBe('apps/1/2/3/4/5/6/7/8#T');
    for (const other of [
      'apps/server/gitea/api-scry#TOKEN',
      'Apps/server/gitea/api-scry/TOKEN',
      'apps/TOKEN',
      'apps//x/TOKEN',
      'apps/data/x/TOKEN',
      'apps/1/2/3/4/5/6/7/8/9/T',
      'apps/x/../TOKEN',
      `apps/x/${'F'.repeat(65)}`,
      'scry/proxmox',
      'latinum/github/releases',
    ]) {
      expect(credmanRuleSource(other), other).toBeNull();
    }
  });

  it('refuse a name under apps/ that does not follow the rule (the shown default typed as a name)', () => {
    expect(secretRefProblem('credman', 'apps/server/gitea/api-scry#TOKEN')).toBe('secret.problem.credman-apps');
    expect(secretRefProblem('credman', 'APPS/server/gitea/api-scry/TOKEN')).toBe('secret.problem.credman-apps');
    expect(secretRefProblem('credman', 'apps#TOKEN')).toBe('secret.problem.credman-apps');
    expect(secretRefProblem('credman', 'apps/server/gitea/api-scry/TOKEN')).toBeNull();
    expect(secretRefProblem('credman', 'applications/x')).toBeNull();
    expect(secretRefProblem('credman', 'scry/apps/x#y')).toBeNull();
  });

  it('come with their standard from the schema; the fields are no longer required', () => {
    const fields = fieldsOf(schema.$defs.ProxmoxConfig, schema);
    const secret = fields.find((f) => f.key === 'token_secret')!;
    const id = fields.find((f) => f.key === 'token_id')!;
    expect(secret.standard).toBe('apps/server/proxmox/api-scry#TOKEN_SECRET');
    expect(id.standard).toBe('apps/server/proxmox/api-scry#TOKEN_ID');
    expect(secret.required || id.required).toBe(false);
    expect(fields.find((f) => f.key === 'url')!.standard).toBeUndefined();
  });

  it('show the standard entry as placeholder while empty', async () => {
    setLanguage('de');
    render(SchemaForm, {
      props: { schema: schema.$defs.SynologyConfig, type: 'SynologyConfig', root: schema, value: { name: 'nas', url: 'https://nas.example.internal:5001' } },
    });
    expect(screen.getByPlaceholderText('Standard: apps/server/nas/api-scry#PASSWORD')).toBeTruthy();
    // The text field of the user name too.
    expect(screen.getByPlaceholderText('Standard: apps/server/nas/api-scry#USERNAME')).toBeTruthy();
    expect(screen.getByText(/^Leer liest Scry den Standard-Eintrag im Windows-Tresor/)).toBeTruthy();
    setLanguage('en');
  });

  it('show the default in English and keep the examples once a source is chosen', async () => {
    setLanguage('en');
    render(SchemaForm, {
      props: { schema: schema.$defs.ArgoCdConfig, type: 'ArgoCdConfig', root: schema, value: { name: 'argo', url: 'https://argocd.example.internal' } },
    });
    expect(screen.getByPlaceholderText('Default: apps/server/argocd/api-scry#TOKEN')).toBeTruthy();
    const source = screen.getByRole('combobox', { name: 'Token: source' }) as HTMLSelectElement;
    await fireEvent.change(source, { target: { value: 'env' } });
    expect(screen.getByPlaceholderText('SCRY_NAME_TOKEN')).toBeTruthy();
  });

  it('never offer Vault for the sign-in to Vault itself', () => {
    expect(secretSchemes('Vault')).toEqual(['credman', 'env']);
    expect(secretSchemes('ProxmoxConfig')).toContain('vault');
  });
});

describe('the shown default and names under the rule (review phase 1, attempt 5)', () => {
  const gitea = (token?: string) => ({ name: 'git', url: 'https://git.example.internal', ...(token ? { token } : {}) });

  it('an empty field with a standard has the source "Vault": the shown default typed in is that default', async () => {
    setLanguage('en');
    let value: Record<string, unknown> = gitea();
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
    const source = screen.getByRole('combobox', { name: 'Token: source' }) as HTMLSelectElement;
    expect(source.value).toBe('vault');
    await fireEvent.change(input, { target: { value: 'apps/server/gitea/api-scry#TOKEN' } });
    expect(value.token).toBe('vault:apps/server/gitea/api-scry#TOKEN');
    // The form hands the value out without redrawing here: draw it again with that value (P1v6-N1).
    document.body.innerHTML = '';
    render(SchemaForm, { props: { schema: schema.$defs.GiteaConfig, type: 'GiteaConfig', root: schema, value } });
    expect(screen.queryByRole('alert')).toBeNull();
    expect((screen.getByRole('textbox', { name: /Token/ }) as HTMLInputElement).getAttribute('aria-invalid')).toBe('false');
  });

  it('the source "Credential Manager" chosen on purpose: the shown default typed in is refused (review phase 1, attempt 6)', async () => {
    setLanguage('en');
    let value: Record<string, unknown> = gitea();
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
    document.body.innerHTML = '';
    render(SchemaForm, { props: { schema: schema.$defs.GiteaConfig, type: 'GiteaConfig', root: schema, value } });
    expect(screen.getByRole('alert')).toHaveTextContent('A name under "apps/" is an entry Castellan creates from Vault');
  });

  it('"apps" alone and names that only start like it stay names kept by hand (review phase 1, attempt 6)', () => {
    expect(secretRefProblem('credman', 'apps')).toBeNull();
    expect(secretRefProblem('credman', 'apps-old/x#y')).toBeNull();
    expect(secretRefProblem('credman', ' apps/x#y')).not.toBeNull();
  });

  it('the shown default as a Credential Manager name is refused with both forms that work', async () => {
    setLanguage('en');
    render(SchemaForm, {
      props: { schema: schema.$defs.GiteaConfig, type: 'GiteaConfig', root: schema, value: gitea('credman:apps/server/gitea/api-scry#TOKEN') },
    });
    expect(screen.getByRole('alert')).toHaveTextContent('A name under "apps/" is an entry Castellan creates from Vault');
    expect(screen.queryByText(/only under a name that starts with "scry\/"/)).toBeNull();
  });

  it('a name under the rule says that Castellan fills it, not "only under scry/"', () => {
    setLanguage('en');
    render(SchemaForm, {
      props: { schema: schema.$defs.GiteaConfig, type: 'GiteaConfig', root: schema, value: gitea('credman:apps/server/gitea/api-scry/TOKEN') },
    });
    expect(screen.getByText('Castellan creates this entry from Vault (apps/server/gitea/api-scry#TOKEN); store a value by hand in the area "Credentials".')).toBeTruthy();
    expect(screen.queryByText(/only under a name that starts with "scry\/"/)).toBeNull();
    expect(screen.queryByRole('alert')).toBeNull();
  });
});

describe('describePath', () => {
  const config = { integrations: { homeassistant: [{ name: 'ha', url: 'https://ha.example.internal' }, { url: 'x' }] } };

  it('names a field with the labels of the settings window', () => {
    setLanguage('de');
    expect(describePath('integrations.homeassistant[0].token', schema, config, 'de')).toBe(
      'Integrationen › Home Assistant › „ha“ › Token',
    );
    expect(describePath('integrations.homeassistant[1].token', schema, config, 'de')).toBe(
      'Integrationen › Home Assistant › Eintrag 2 › Token',
    );
    expect(describePath('vault.token', schema, {}, 'de')).toBe('Vault › Token');
    expect(describePath('files.exclude', schema, {}, 'de')).toMatch(/^Lokale Quellen › Dateien \(Everything\) › /);
    expect(describePath('providers.files.weight', schema, {}, 'de')).toMatch(/^Quellen › Dateien \(Everything\) › /);
    setLanguage('en');
    expect(describePath('integrations.homeassistant[0].token', schema, config, 'en')).toBe(
      'Integrations › Home Assistant › "ha" › Token',
    );
  });

  it('keeps what it does not know', () => {
    expect(describePath('nope.deeper', schema, {}, 'en')).toBe('nope › deeper');
    expect(describePath('', schema, {}, 'en')).toBe('');
    expect(describePath('general.hotkey', null, {}, 'en')).toBe('general.hotkey');
  });
});

import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';
import { setLanguage } from '../lib/i18n';
import { secretRefProblem, secretSchemes, splitSecretRef } from './secretRef';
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

  it('never offer Vault for the sign-in to Vault itself', () => {
    expect(secretSchemes('Vault')).toEqual(['credman', 'env']);
    expect(secretSchemes('ProxmoxConfig')).toContain('vault');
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

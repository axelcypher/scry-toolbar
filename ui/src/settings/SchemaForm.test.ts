import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { fireEvent, render, screen } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import { setLanguage } from '../lib/i18n';
import FormHarness from './testing/FormHarness.svelte';

const schema = JSON.parse(readFileSync(resolve(import.meta.dirname, '../../../schema/scry.schema.json'), 'utf8'));

/** Renders the form of `type` and returns the value it edits, as it is after each change. */
function form(type: string, initial: Record<string, unknown>) {
  let value = initial;
  render(FormHarness, {
    props: { schema: schema.$defs[type], type, root: schema, initial, onchange: (v: Record<string, unknown>) => (value = v) },
  });
  return () => value;
}

afterEach(() => setLanguage('en'));

describe('choice fields', () => {
  it('a known set is chosen, not typed; another value goes through "Other value…"', async () => {
    const value = form('General', {});
    const level = screen.getByLabelText('Log level') as HTMLSelectElement;
    expect(level.tagName).toBe('SELECT');
    expect(level.value).toBe('(default)');
    await fireEvent.change(level, { target: { value: 'debug' } });
    expect(value().log_level).toBe('debug');
    await fireEvent.change(level, { target: { value: '(other)' } });
    const typed = screen.getByLabelText('Log level') as HTMLInputElement;
    expect(typed.tagName).toBe('INPUT');
    await fireEvent.change(typed, { target: { value: 'scry_core=debug,info' } });
    expect(value().log_level).toBe('scry_core=debug,info');
    // Back to the list: the own value stays and is shown as such.
    await fireEvent.click(screen.getByRole('button', { name: 'Back to the list' }));
    const again = screen.getByLabelText('Log level') as HTMLSelectElement;
    expect(again.value).toBe('scry_core=debug,info');
    expect(again.selectedOptions[0]?.textContent).toContain('Own value');
    await fireEvent.change(again, { target: { value: '(default)' } });
    expect(value().log_level).toBeNull();
  });

  it('a list with known values adds them from a list', async () => {
    const value = form('HomeAssistantConfig', { name: 'home', url: 'https://ha.example.internal' });
    const add = screen.getByRole('combobox', { name: /Domains: Add/ }) as HTMLSelectElement;
    await fireEvent.change(add, { target: { value: 'climate' } });
    await fireEvent.change(add, { target: { value: 'light' } });
    expect(value().domains).toEqual(['climate', 'light']);
    // Chosen values are not offered again.
    const offered = [...(screen.getByRole('combobox', { name: /Domains: Add/ }) as HTMLSelectElement).options].map((o) => o.value);
    expect(offered).not.toContain('climate');
    await fireEvent.click(screen.getByRole('button', { name: 'Remove climate' }));
    expect(value().domains).toEqual(['light']);
  });
});

describe('durations', () => {
  it('a number and a unit from a list', async () => {
    const value = form('Search', { timeout: '3s' });
    const n = screen.getByLabelText('Timeout per source') as HTMLInputElement;
    expect(n.value).toBe('3');
    const unit = screen.getByRole('combobox', { name: 'Timeout per source: unit' }) as HTMLSelectElement;
    expect(unit.value).toBe('s');
    await fireEvent.change(unit, { target: { value: 'ms' } });
    expect(value().timeout).toBe('3ms');
    await fireEvent.input(n, { target: { value: '2500' } });
    expect(value().timeout).toBe('2500ms');
    await fireEvent.click(screen.getByRole('button', { name: 'Default' }));
    expect(value().timeout).toBeNull();
  });
});

describe('groups', () => {
  it('the Vault form shows the sign-in it uses; a leftover can be removed', async () => {
    const value = form('Vault', { url: 'https://vault.example.internal', auth: 'approle', token: 'credman:scry/old' });
    expect(screen.getByLabelText('Role ID')).toBeTruthy();
    expect(screen.queryByLabelText('Token: source')).toBeNull();
    expect(screen.getByRole('group', { name: 'Set, but without effect' })).toBeTruthy();
    await fireEvent.click(screen.getByRole('button', { name: /Remove/ }));
    expect('token' in value()).toBe(false);
    expect(screen.queryByRole('group', { name: 'Set, but without effect' })).toBeNull();
  });

  it('rarely needed fields are folded under "Advanced"', () => {
    form('ProxmoxConfig', { name: 'lab', url: 'https://pve.example.internal:8006' });
    const advanced = screen.getByText('Advanced').closest('details')!;
    expect(advanced.open).toBe(false);
    expect(advanced.querySelector('[id="f-ProxmoxConfig-keyword"]')).toBeTruthy();
    expect(advanced.querySelector('[id="f-ProxmoxConfig-url"]')).toBeNull();
  });
});

describe('the accent colour', () => {
  it('unset shows the Windows colour; an own colour can be chosen and dropped again', async () => {
    const value = form('Appearance', {});
    expect(screen.getAllByText(/Windows accent colour/).length).toBeGreaterThan(0);
    await fireEvent.click(screen.getByRole('button', { name: 'Own colour' }));
    expect(typeof value().accent).toBe('string');
    await fireEvent.click(screen.getByRole('button', { name: 'Windows accent colour' }));
    expect(value().accent).toBeNull();
  });
});

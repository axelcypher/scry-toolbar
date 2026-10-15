import { describe, expect, it } from 'vitest';
import { recordHotkey, type CodeInput } from './hotkey';

const e = (code: string, mods: Partial<CodeInput> = {}): CodeInput => ({
  code,
  ctrlKey: false,
  altKey: false,
  shiftKey: false,
  metaKey: false,
  ...mods,
});

describe('recordHotkey', () => {
  it('records combinations in config notation', () => {
    expect(recordHotkey(e('Space', { altKey: true }))).toEqual({ hotkey: 'Alt+Space' });
    expect(recordHotkey(e('KeyK', { ctrlKey: true, shiftKey: true }))).toEqual({ hotkey: 'Ctrl+Shift+K' });
    expect(recordHotkey(e('Digit7', { metaKey: true }))).toEqual({ hotkey: 'Win+7' });
    expect(recordHotkey(e('Backquote', { ctrlKey: true }))).toEqual({ hotkey: 'Ctrl+Backquote' });
  });

  it('allows function keys alone, nothing else', () => {
    expect(recordHotkey(e('F13'))).toEqual({ hotkey: 'F13' });
    expect(recordHotkey(e('KeyA'))).toEqual({ invalid: 'A' });
  });

  it('waits while only modifiers are held and rejects unknown keys', () => {
    expect(recordHotkey(e('ControlLeft', { ctrlKey: true }))).toEqual({ incomplete: true });
    expect(recordHotkey(e('NumpadAdd', { ctrlKey: true }))).toEqual({ invalid: 'NumpadAdd' });
  });
});

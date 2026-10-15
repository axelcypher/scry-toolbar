// Recording a hotkey from a key event, in the notation of scry.toml ("Ctrl+Shift+K").

const NAMED: Record<string, string> = {
  Space: 'Space',
  Enter: 'Enter',
  Tab: 'Tab',
  Backquote: 'Backquote',
  Minus: 'Minus',
  Equal: 'Equal',
  Comma: 'Comma',
  Period: 'Period',
  Slash: 'Slash',
  Backslash: 'Backslash',
  IntlBackslash: 'Backslash',
  Semicolon: 'Semicolon',
  Quote: 'Quote',
  BracketLeft: 'BracketLeft',
  BracketRight: 'BracketRight',
  Insert: 'Insert',
  Delete: 'Delete',
  Home: 'Home',
  End: 'End',
  PageUp: 'PageUp',
  PageDown: 'PageDown',
  Pause: 'Pause',
  ScrollLock: 'ScrollLock',
};

export interface CodeInput {
  code: string;
  ctrlKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
  metaKey: boolean;
}

export type Recorded = { hotkey: string } | { incomplete: true } | { invalid: string };

/**
 * The hotkey for a key press, by physical key (`code`), so it does not depend on the layout.
 * Modifiers alone are incomplete; a key without modifier is only valid for F1–F24.
 */
export function recordHotkey(e: CodeInput): Recorded {
  let key: string | undefined;
  const letter = /^Key([A-Z])$/.exec(e.code);
  const digit = /^Digit([0-9])$/.exec(e.code);
  const fn = /^F([1-9]|1[0-9]|2[0-4])$/.exec(e.code);
  if (letter) key = letter[1];
  else if (digit) key = digit[1];
  else if (fn) key = e.code;
  else key = NAMED[e.code];
  if (!key) {
    if (/^(Control|Alt|Shift|Meta|OS)(Left|Right)?$/.test(e.code)) return { incomplete: true };
    return { invalid: e.code };
  }
  const mods: string[] = [];
  if (e.ctrlKey) mods.push('Ctrl');
  if (e.altKey) mods.push('Alt');
  if (e.shiftKey) mods.push('Shift');
  if (e.metaKey) mods.push('Win');
  if (mods.length === 0 && !fn) return { invalid: key };
  return { hotkey: [...mods, key].join('+') };
}

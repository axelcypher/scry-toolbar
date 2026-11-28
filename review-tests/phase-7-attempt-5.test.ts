// Reviewer-Tests Phase 7, Versuch 5 (Nachtrag: Auto-Update, Behebung P7v4), Oberfläche.
//
// Gehört nach ui/src/review/phase-7-attempt-5.test.ts. Geprüfter Stand: `13c9c14` (`9fabb79`).
// Alle Tests sind Gegenproben und bestehen:
// - `trapFocus` (ui/src/lib/focus.ts) in Randfällen: ohne erreichbares Element, gesperrte
//   Knöpfe, `data-autofocus`, Shift+Tab vom Dialog selbst, ein beim Schließen entferntes Element.
// - Die Liste der Fehlercodes aus dem Rust-Quelltext findet auch mehrzeilige Aufrufe und jeder
//   Code hat einen englischen Text.

import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { setLanguage } from '../lib/i18n';
import { trapFocus } from '../lib/focus';
import { backendCodes } from '../settings/testing/backendCodes';
import { problemTexts } from '../settings/updates';

function dialog(html: string): HTMLElement {
  const node = document.createElement('div');
  node.tabIndex = -1;
  node.innerHTML = html;
  document.body.append(node);
  return node;
}

function tab(shiftKey = false): KeyboardEvent {
  const e = new KeyboardEvent('keydown', { key: 'Tab', shiftKey, bubbles: true, cancelable: true });
  (document.activeElement ?? document.body).dispatchEvent(e);
  return e;
}

afterEach(() => {
  document.body.innerHTML = '';
});

describe('trapFocus', () => {
  it('keeps the focus on a dialog without anything to reach', () => {
    const node = dialog('<p>Nur Text</p><button disabled>Gesperrt</button>');
    const stop = trapFocus(node);
    expect(document.activeElement).toBe(node);
    const e = tab();
    expect(e.defaultPrevented).toBe(true);
    expect(document.activeElement).toBe(node);
    stop();
  });

  it('skips disabled buttons and prefers data-autofocus', () => {
    const plain = dialog('<button disabled>a</button><button id="b">b</button><button id="c">c</button>');
    const stopPlain = trapFocus(plain);
    expect(document.activeElement?.id).toBe('b');
    stopPlain();
    plain.remove();

    const marked = dialog('<button id="x">x</button><button id="y" data-autofocus>y</button>');
    const stopMarked = trapFocus(marked);
    expect(document.activeElement?.id).toBe('y');
    stopMarked();
  });

  it('goes to the last element on Shift+Tab from the dialog itself', () => {
    const node = dialog('<button id="first">1</button><button id="last">2</button>');
    const stop = trapFocus(node);
    node.focus();
    const e = tab(true);
    expect(e.defaultPrevented).toBe(true);
    expect(document.activeElement?.id).toBe('last');
    stop();
  });

  it('does not touch the focus when the opener is gone, and stops listening', () => {
    const opener = document.createElement('button');
    document.body.append(opener);
    opener.focus();
    const node = dialog('<button id="only">ok</button>');
    const stop = trapFocus(node);
    opener.remove();
    expect(() => stop()).not.toThrow();
    // Nach dem Schließen hält niemand Tab mehr fest.
    const other = document.createElement('button');
    document.body.append(other);
    other.focus();
    expect(tab().defaultPrevented).toBe(false);
  });
});

describe('codes of the updater', () => {
  beforeEach(() => setLanguage('en'));

  it('finds codes written over several lines and has English texts for all of them', () => {
    const codes = backendCodes();
    // `api_problem` in updater.rs and `verified_open` in win.rs write the code on its own line.
    for (const code of ['token-invalid', 'rate-limited', 'repo-private', 'changed']) expect(codes).toContain(code);
    for (const code of codes) expect(problemTexts[code], code).toBeTruthy();
    // No code from the tests sneaks in.
    expect(codes.every((c) => /^[a-z0-9-]+$/.test(c))).toBe(true);
  });
});

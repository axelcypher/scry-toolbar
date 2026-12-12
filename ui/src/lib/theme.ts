// Applies the appearance from the backend to the document.

import type { UiState } from './types';

/** Parses `#rrggbb` into its components; `null` for anything else. */
export function parseHex(color: string): [number, number, number] | null {
  const m = /^#([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i.exec(color.trim());
  if (!m) return null;
  return [parseInt(m[1]!, 16), parseInt(m[2]!, 16), parseInt(m[3]!, 16)];
}

/** Relative luminance (WCAG) of an sRGB colour. */
export function luminance([r, g, b]: [number, number, number]): number {
  const lin = (c: number): number => {
    const s = c / 255;
    return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  };
  return 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b);
}

/** Text colour (black or white) with the better contrast on `color`. */
export function contrastText(color: string): string {
  const rgb = parseHex(color);
  if (!rgb) return '#ffffff';
  return luminance(rgb) > 0.4 ? '#161616' : '#ffffff';
}

export function applyTheme(ui: UiState, root: HTMLElement = document.documentElement): void {
  root.dataset.theme = ui.theme;
  root.dataset.backdrop = ui.backdrop;
  root.dataset.animations = ui.animations ? 'on' : 'off';
  root.lang = ui.language;
  // Monochrome default: white on dark, near-black on light (Latinum Glas).
  const fallback = ui.theme === 'light' ? '#1f1f1f' : '#f2f2f2';
  const accent = parseHex(ui.accent) ? ui.accent : fallback;
  root.style.setProperty('--accent', accent);
  root.style.setProperty('--accent-text', contrastText(accent));
  const rgb = parseHex(accent) ?? (parseHex(fallback) as [number, number, number]);
  root.style.setProperty('--accent-rgb', rgb.join(', '));
  root.style.setProperty('--font-scale', String(ui.font_scale));
}

// Addresses of shell icons served by the backend's `scry-icon` protocol.

/** Base of the protocol: Tauri serves custom protocols on Windows as `http://<scheme>.localhost`. */
const BASE = 'http://scry-icon.localhost/';

/** The icon of a local file, program or Apps folder entry at `size` CSS pixels. */
export function fileIconUrl(target: string, size: number, ratio = globalThis.devicePixelRatio || 1): string {
  const px = Math.min(256, Math.max(16, Math.round(size * ratio)));
  return `${BASE}?s=${px}&t=${encodeURIComponent(target)}`;
}

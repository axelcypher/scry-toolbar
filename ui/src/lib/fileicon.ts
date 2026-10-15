// Addresses of icons served by the backend's `scry-icon` protocol: shell icons of local files and
// the web icons of services (the web view itself loads no image from the network).

/** Base of the protocol: Tauri serves custom protocols on Windows as `http://<scheme>.localhost`. */
const BASE = 'http://scry-icon.localhost/';

/** The icon of a local file, program or Apps folder entry at `size` CSS pixels. */
export function fileIconUrl(target: string, size: number, ratio = globalThis.devicePixelRatio || 1): string {
  const px = Math.min(256, Math.max(16, Math.round(size * ratio)));
  return `${BASE}?s=${px}&t=${encodeURIComponent(target)}`;
}

/** The web icon of a service (`https://…`), fetched by the backend; it serves only addresses
 *  that are the icon of a configured service. */
export function remoteIconUrl(address: string): string {
  return `${BASE}remote?u=${encodeURIComponent(address)}`;
}

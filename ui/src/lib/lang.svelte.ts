// The active language as reactive state: everything that reads it through `language()`, `t()`
// or `tx()` updates when it changes.

export type Lang = 'de' | 'en';

/** Until the backend answers: the browser's language (the WebView follows Windows). */
function initial(): Lang {
  const nav = typeof navigator !== 'undefined' ? navigator.language : '';
  return nav.toLowerCase().startsWith('de') ? 'de' : 'en';
}

export const lang = $state<{ current: Lang }>({ current: initial() });

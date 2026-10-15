// German and English texts of the user interface.

import type { Action, ProviderState, Risk } from './types';

export type Lang = 'de' | 'en';

const de = {
  'search.placeholder': 'Suchen …',
  'search.placeholder.scoped': 'In {scope} suchen …',
  'search.empty': 'Keine Treffer',
  'search.empty.hint': 'Mit ? die Keywords anzeigen, mit > Scry-Befehle',
  'search.recent': 'Zuletzt verwendet',
  'search.fallback': 'Nichts gefunden – Websuche',
  'hint.navigate': 'auswählen',
  'hint.run': 'ausführen',
  'hint.actions': 'Aktionen',
  'hint.help': 'Hilfe',
  'hint.close': 'schließen',
  'actions.title': 'Aktionen',
  'actions.filter': 'Aktion suchen …',
  'confirm.dangerous': 'Gefährliche Aktion',
  'confirm.change': 'Aktion bestätigen',
  'confirm.keys': '↵ bestätigen · Esc abbrechen',
  'provider.pending': 'lädt',
  'provider.timeout': 'Zeitüberschreitung',
  'provider.failed': 'Fehler',
  'error.unknown-item': 'Das Ergebnis ist nicht mehr verfügbar. Bitte erneut suchen.',
  'error.read-only': '{provider} ist schreibgeschützt.',
  'error.not-allowed': 'Diese Aktion ist für dieses System nicht erlaubt.',
  'error.audit-unavailable': 'Das Audit-Log kann nicht geschrieben werden; die Aktion wurde nicht ausgeführt.',
  'hotkey.error': 'Tastenkürzel nicht verfügbar: {error}',
  'config.errors': '{count} Problem(e) in der Konfiguration',
  'toast.copied': 'Kopiert',
  'risk.safe': 'sicher',
  'risk.change': 'ändert',
  'risk.dangerous': 'gefährlich',
} as const;

type Key = keyof typeof de;

const en: Record<Key, string> = {
  'search.placeholder': 'Search…',
  'search.placeholder.scoped': 'Search {scope}…',
  'search.empty': 'No results',
  'search.empty.hint': 'Type ? for keywords, > for Scry commands',
  'search.recent': 'Recently used',
  'search.fallback': 'Nothing found – web search',
  'hint.navigate': 'select',
  'hint.run': 'run',
  'hint.actions': 'actions',
  'hint.help': 'help',
  'hint.close': 'close',
  'actions.title': 'Actions',
  'actions.filter': 'Find action…',
  'confirm.dangerous': 'Dangerous action',
  'confirm.change': 'Confirm action',
  'confirm.keys': '↵ confirm · Esc cancel',
  'provider.pending': 'loading',
  'provider.timeout': 'timed out',
  'provider.failed': 'error',
  'error.unknown-item': 'The result is no longer available. Please search again.',
  'error.read-only': '{provider} is read-only.',
  'error.not-allowed': 'This action is not allowed for this system.',
  'error.audit-unavailable': 'The audit log cannot be written; the action did not run.',
  'hotkey.error': 'Hotkey unavailable: {error}',
  'config.errors': '{count} problem(s) in the configuration',
  'toast.copied': 'Copied',
  'risk.safe': 'safe',
  'risk.change': 'changes',
  'risk.dangerous': 'dangerous',
};

const dictionaries: Record<Lang, Record<Key, string>> = { de, en };

let current: Lang = 'de';

export function setLanguage(lang: Lang): void {
  current = lang;
}

export function language(): Lang {
  return current;
}

/** Translates `key`, replacing `{name}` placeholders. */
export function t(key: Key, params: Record<string, string | number> = {}): string {
  const text = dictionaries[current][key] ?? key;
  return text.replace(/\{(\w+)\}/g, (_, name: string) => String(params[name] ?? `{${name}}`));
}

/** Labels of well-known action ids; providers' English titles are the fallback. */
const actionLabels: Record<string, Record<Lang, string>> = {
  open: { de: 'Öffnen', en: 'Open' },
  copy: { de: 'Kopieren', en: 'Copy' },
  'copy-url': { de: 'URL kopieren', en: 'Copy URL' },
  'copy-path': { de: 'Pfad kopieren', en: 'Copy path' },
  reveal: { de: 'Im Explorer zeigen', en: 'Show in Explorer' },
  'run-as-admin': { de: 'Als Administrator ausführen', en: 'Run as administrator' },
  'vm.start': { de: 'Starten', en: 'Start' },
  'vm.shutdown': { de: 'Herunterfahren', en: 'Shut down' },
  'vm.stop': { de: 'Stoppen', en: 'Stop' },
  'vm.reboot': { de: 'Neu starten', en: 'Reboot' },
};

export function actionLabel(action: Action): string {
  return actionLabels[action.id]?.[current] ?? action.title;
}

export function riskLabel(risk: Risk): string {
  return t(`risk.${risk}` as Key);
}

export function providerStateLabel(state: ProviderState): string {
  switch (state.state) {
    case 'pending':
      return t('provider.pending');
    case 'timed-out':
      return t('provider.timeout');
    case 'failed':
      return state.error.message;
    case 'done':
      return '';
  }
}

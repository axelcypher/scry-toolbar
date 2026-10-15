// German and English texts of the user interface.

import { lang, type Lang } from './lang.svelte';
import type { Action, AiFailure, AiTool, HotkeyProblem, ProviderError, ProviderState, Risk } from './types';

export type { Lang };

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
  'confirm.prompt': '{action} „{item}“?',
  'confirm.prompt.self': '{item}?',
  'provider.pending': 'lädt',
  'provider.timeout': 'Zeitüberschreitung',
  'provider.failed': 'Fehler',
  'problems.title': 'Quellen mit Problemen',
  'error.unknown-item': 'Das Ergebnis ist nicht mehr verfügbar. Bitte erneut suchen.',
  'error.unknown-action': 'Diese Aktion gibt es für das Ergebnis nicht mehr. Bitte erneut suchen.',
  'error.read-only': '{provider} ist schreibgeschützt.',
  'error.not-allowed': 'Diese Aktion ist für dieses System nicht erlaubt.',
  'error.audit-unavailable': 'Das Audit-Log kann nicht geschrieben werden; die Aktion wurde nicht ausgeführt.',
  'error.platform.not-found': 'Nicht gefunden: {target}',
  'error.platform.clipboard-busy': 'Die Zwischenablage wird gerade von einem anderen Programm verwendet.',
  'error.platform.timeout': 'Windows hat nicht rechtzeitig reagiert.',
  'error.platform.unavailable': 'Die Verbindung von Scry zu Windows läuft nicht; bitte Scry neu starten.',
  'error.platform.failed': 'Windows konnte die Aktion nicht ausführen: {detail}',
  'error.provider': 'Fehlgeschlagen: {detail}',
  'hotkey.error.in-use': 'Tastenkürzel {hotkey} ist von einem anderen Programm belegt',
  'hotkey.error.invalid': 'Tastenkürzel {hotkey} wird von Windows nicht unterstützt',
  'hotkey.error.unavailable': 'Der Dienst für Tastenkürzel läuft nicht',
  'hotkey.error.failed': 'Tastenkürzel {hotkey} nicht verfügbar: {detail}',
  'config.errors': '{count} Problem(e) in der Konfiguration',
  'toast.copied': 'Kopiert',
  'settings.open': 'Einstellungen',
  'results.count': '{count} Ergebnisse',
  'results.none': 'Keine Ergebnisse',
  'hint.details': 'Details',
  'preview.title': 'Vorschau',
  'status.fine': 'Homelab: alles in Ordnung',
  'status.unknown': 'Homelab: {count} unbekannt',
  'status.problems': 'Homelab: {count} Störung(en)',
  'status.counts': '{ok} ok · {degraded} beeinträchtigt · {down} gestört',
  'status.show': 'Probleme anzeigen (!)',
  'risk.safe': 'sicher',
  'risk.change': 'ändert',
  'risk.dangerous': 'gefährlich',
  'provider.error.config': 'Falsch eingerichtet: {detail}',
  'provider.error.unavailable': 'Nicht erreichbar: {detail}',
  'provider.error.unauthorized': 'Zugangsdaten abgelehnt: {detail}',
  'provider.error.unsupported': 'Nicht unterstützt: {detail}',
  'provider.error.invalid-request': 'Ungültige Anfrage: {detail}',
  'provider.error.failed': 'Fehler: {detail}',
  'ai.busy': '{tool} antwortet …',
  'ai.busy.hint': 'Esc bricht ab',
  'ai.waiting': 'Wird gestartet …',
  'ai.followup': 'Rückfrage an {tool} …',
  'ai.followup.label': 'Rückfrage',
  'ai.copy': 'Antwort kopieren',
  'ai.copy-all': 'Verlauf kopieren',
  'ai.terminal': 'Im Terminal öffnen',
  'ai.new': 'Neue Frage',
  'ai.back': 'Zurück',
  'ai.cancel': 'Abbrechen',
  'ai.answer': 'Antwort von {tool}',
  'ai.account': 'Über dein eigenes Konto bei {tool}',
  'ai.warning.truncated': 'Die Antwort ist sehr lang; der Rest wurde weggelassen.',
  'ai.warning.overlong-line': 'Eine Zeile der Ausgabe war zu lang und wurde übersprungen.',
  'ai.warning.rate-limit-near': 'Das Nutzungslimit ist fast erreicht.',
  'ai.error.disabled': 'Die KI-Werkzeuge oder {tool} sind in den Einstellungen ausgeschaltet.',
  'ai.error.not-found': '{tool} wurde nicht gefunden. Installieren oder den Pfad in den Einstellungen (KI) eintragen.',
  'ai.error.script-only':
    'Gefunden wurde nur ein Skript ({detail}). Scry startet keine Skripte; bitte das Programm (.exe) installieren oder seinen Pfad eintragen.',
  'ai.error.spawn': '{tool} konnte nicht gestartet werden: {detail}',
  'ai.error.working-dir': 'Der Arbeitsordner ist nicht verfügbar: {detail}',
  'ai.error.not-logged-in': '{tool} ist nicht angemeldet. Einmal in einem Terminal „{login}“ ausführen und anmelden.',
  'ai.error.rate-limited': 'Das Nutzungslimit von {tool} ist erreicht. {detail}',
  'ai.error.tool-used':
    '{tool} wollte ohne Dateizugriff einen Befehl ausführen oder eine Datei ändern; Scry hat es sofort beendet.',
  'ai.error.timeout': 'Keine Antwort innerhalb des Zeitlimits; {tool} wurde beendet.',
  'ai.error.cancelled': 'Abgebrochen.',
  'ai.error.exit-code': '{tool} wurde mit einem Fehler beendet. {detail}',
  'ai.error.failed': '{tool} meldet einen Fehler: {detail}',
  'ai.error.bad-output': '{tool} hat keine verständliche Antwort geliefert. {detail}',
  'ai.error.empty-question': 'Die Frage ist leer.',
  'ai.error.too-long': 'Die Frage ist zu lang für eine Befehlszeile (höchstens 24 000 Zeichen, mit Verlauf).',
  'ai.error.unknown-conversation': 'Das Gespräch ist nicht mehr vorhanden; bitte neu fragen.',
  'ai.error.no-session': '{tool} hat für dieses Gespräch keine Sitzung behalten.',
  'ai.error.platform.not-found': 'Das Programm wurde nicht gefunden: {detail}',
  'ai.error.platform.clipboard-busy': 'Die Zwischenablage wird gerade von einem anderen Programm verwendet.',
  'ai.error.platform.timeout': 'Windows hat nicht rechtzeitig reagiert.',
  'ai.error.platform.unavailable': 'Die Verbindung von Scry zu Windows läuft nicht; bitte Scry neu starten.',
  'ai.error.platform.failed': 'Windows konnte das nicht ausführen: {detail}',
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
  'confirm.prompt': '{action} "{item}"?',
  'confirm.prompt.self': '{item}?',
  'provider.pending': 'loading',
  'provider.timeout': 'timed out',
  'provider.failed': 'error',
  'problems.title': 'Sources with problems',
  'error.unknown-item': 'The result is no longer available. Please search again.',
  'error.unknown-action': 'The result no longer has this action. Please search again.',
  'error.read-only': '{provider} is read-only.',
  'error.not-allowed': 'This action is not allowed for this system.',
  'error.audit-unavailable': 'The audit log cannot be written; the action did not run.',
  'error.platform.not-found': 'Not found: {target}',
  'error.platform.clipboard-busy': 'The clipboard is in use by another program.',
  'error.platform.timeout': 'Windows did not respond in time.',
  'error.platform.unavailable': "Scry's connection to Windows is not running; please restart Scry.",
  'error.platform.failed': 'Windows could not run the action: {detail}',
  'error.provider': 'Failed: {detail}',
  'hotkey.error.in-use': 'Hotkey {hotkey} is used by another program',
  'hotkey.error.invalid': 'Hotkey {hotkey} is not supported by Windows',
  'hotkey.error.unavailable': 'The hotkey service is not running',
  'hotkey.error.failed': 'Hotkey {hotkey} unavailable: {detail}',
  'config.errors': '{count} problem(s) in the configuration',
  'toast.copied': 'Copied',
  'settings.open': 'Settings',
  'results.count': '{count} results',
  'results.none': 'No results',
  'hint.details': 'details',
  'preview.title': 'Preview',
  'status.fine': 'Homelab: everything is fine',
  'status.unknown': 'Homelab: {count} unknown',
  'status.problems': 'Homelab: {count} problem(s)',
  'status.counts': '{ok} ok · {degraded} degraded · {down} down',
  'status.show': 'Show problems (!)',
  'risk.safe': 'safe',
  'risk.change': 'changes',
  'risk.dangerous': 'dangerous',
  // The provider's own English text says it all.
  'provider.error.config': '{detail}',
  'provider.error.unavailable': '{detail}',
  'provider.error.unauthorized': '{detail}',
  'provider.error.unsupported': '{detail}',
  'provider.error.invalid-request': '{detail}',
  'provider.error.failed': '{detail}',
  'ai.busy': '{tool} is answering…',
  'ai.busy.hint': 'Esc cancels',
  'ai.waiting': 'Starting…',
  'ai.followup': 'Follow-up question to {tool}…',
  'ai.followup.label': 'Follow-up question',
  'ai.copy': 'Copy answer',
  'ai.copy-all': 'Copy conversation',
  'ai.terminal': 'Open in terminal',
  'ai.new': 'New question',
  'ai.back': 'Back',
  'ai.cancel': 'Cancel',
  'ai.answer': 'Answer of {tool}',
  'ai.account': 'With your own {tool} account',
  'ai.warning.truncated': 'The answer is very long; the rest was left out.',
  'ai.warning.overlong-line': 'A line of output was too long and was skipped.',
  'ai.warning.rate-limit-near': 'The usage limit is nearly reached.',
  'ai.error.disabled': 'The AI tools or {tool} are switched off in the settings.',
  'ai.error.not-found': '{tool} was not found. Install it or set its path in the settings (AI).',
  'ai.error.script-only':
    'Only a script was found ({detail}). Scry does not start scripts; please install the program (.exe) or set its path.',
  'ai.error.spawn': '{tool} could not be started: {detail}',
  'ai.error.working-dir': 'The working folder is not available: {detail}',
  'ai.error.not-logged-in': '{tool} is not signed in. Run "{login}" once in a terminal and sign in.',
  'ai.error.rate-limited': 'The usage limit of {tool} is reached. {detail}',
  'ai.error.tool-used':
    '{tool} tried to run a command or change a file without file access; Scry ended it at once.',
  'ai.error.timeout': 'No answer within the time limit; {tool} was ended.',
  'ai.error.cancelled': 'Cancelled.',
  'ai.error.exit-code': '{tool} ended with an error. {detail}',
  'ai.error.failed': '{tool} reports an error: {detail}',
  'ai.error.bad-output': '{tool} gave no answer Scry understands. {detail}',
  'ai.error.empty-question': 'The question is empty.',
  'ai.error.too-long': 'The question is too long for a command line (at most 24,000 characters, with the earlier exchange).',
  'ai.error.unknown-conversation': 'The conversation is gone; please ask again.',
  'ai.error.no-session': '{tool} kept no session of this conversation.',
  'ai.error.platform.not-found': 'The program was not found: {detail}',
  'ai.error.platform.clipboard-busy': 'The clipboard is in use by another program.',
  'ai.error.platform.timeout': 'Windows did not respond in time.',
  'ai.error.platform.unavailable': "Scry's connection to Windows is not running; please restart Scry.",
  'ai.error.platform.failed': 'Windows could not do it: {detail}',
};

const dictionaries: Record<Lang, Record<Key, string>> = { de, en };

export function setLanguage(next: Lang): void {
  if (lang.current !== next) lang.current = next;
}

/** The active language; reading it inside a component makes the component follow changes. */
export function language(): Lang {
  return lang.current;
}

/** Translates `key`, replacing `{name}` placeholders. */
export function t(key: Key, params: Record<string, string | number> = {}): string {
  const text = dictionaries[lang.current][key] ?? key;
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
  return actionLabels[action.id]?.[lang.current] ?? action.title;
}

/** The launcher's message for a hotkey that could not be registered. */
export function hotkeyErrorText(e: HotkeyProblem): string {
  return t(`hotkey.error.${e.code}` as Key, { hotkey: e.hotkey, detail: e.detail ?? '' });
}

export function riskLabel(risk: Risk): string {
  return t(`risk.${risk}` as Key);
}

/** Why a source failed, by its category; the provider's text is the detail. */
export function providerErrorText(e: ProviderError): string {
  const key = `provider.error.${e.kind}` as Key;
  return key in de ? t(key, { detail: e.message }) : e.message;
}

/** Display name of an AI program. */
export function aiToolName(tool: AiTool): string {
  return tool === 'codex' ? 'Codex' : 'Claude Code';
}

/** Why a question or an AI command failed, by its code; the program's words are the detail. */
export function aiErrorText(e: AiFailure, tool: AiTool): string {
  const key = `ai.error.${e.code}` as Key;
  if (!(key in de)) return e.detail ? `${e.message}: ${e.detail}` : e.message;
  const text = t(key, {
    tool: aiToolName(tool),
    login: tool === 'codex' ? 'codex login' : 'claude',
    detail: e.detail ?? (e.code === 'failed' || e.code === 'spawn' ? e.message : ''),
  }).trim();
  // Without a detail, "…: " has nothing to introduce.
  return text.endsWith(':') ? `${text.slice(0, -1)}.` : text;
}

/** A warning during an answer: known codes in the interface's language, else the program's text. */
export function aiWarningText(code: string | undefined, text: string): string {
  const key = `ai.warning.${code ?? ''}` as Key;
  return code && key in de ? t(key) : text;
}

export function providerStateLabel(state: ProviderState): string {
  switch (state.state) {
    case 'pending':
      return t('provider.pending');
    case 'timed-out':
      return t('provider.timeout');
    case 'failed':
      return providerErrorText(state.error);
    case 'done':
      return '';
  }
}

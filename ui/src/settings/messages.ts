// Messages of the backend in the settings window: diagnostics of scry.toml and errors of the
// settings commands. Both arrive with an English text and a stable code; German is worded here
// from the code, and a code without a translation falls back to the English text.

import { language } from '../lib/i18n';
import type { Diagnostic } from '../lib/types';

/** Diagnostics by code (`scry_config::load`), with the placeholders the backend fills in. */
export const diagnosticTexts: Record<string, string> = {
  'not-toml': 'Die Datei ist kein gültiges TOML: {detail}',
  'newer-version':
    'Die Datei stammt von einem neueren Scry (Format {found}, diese Version liest {supported}); unbekannte Einstellungen werden ignoriert',
  'bad-version': 'Erwartet wird {supported}; der Wert wird ignoriert',
  'integrations-not-table': 'Muss eine Tabelle sein, z. B. [[integrations.proxmox]]',
  'providers-not-table': 'Muss eine Tabelle sein, z. B. [providers.files]',
  'not-a-list-of-tables': 'Muss eine Liste von Tabellen sein: jeden Eintrag als [[integrations.{key}]] schreiben',
  'unknown-key': 'Unbekannter Schlüssel `{key}`',
  'unknown-key-did-you-mean': 'Unbekannter Schlüssel `{key}` (gemeint ist wohl `{suggestion}`)',
  'unknown-key-known': 'Unbekannter Schlüssel `{key}` (bekannte Schlüssel: {known})',
  'missing-key': 'Der Pflichtschlüssel `{key}` fehlt',
  'unknown-value': 'Unbekannter Wert `{value}`, erwartet: {expected}',
  'wrong-type': 'Falscher Typ: {found}, erwartet: {expected}',
  'invalid-value': 'Ungültiger Wert: {detail}',
  'plaintext-secret':
    'Das sieht nach einem Geheimnis aus, das direkt in der Konfiguration steht: bitte in der Windows-Anmeldeinformationsverwaltung speichern (Seite „Zugangsdaten“) und hier nur den Namen eintragen',
  'secret-credman-empty': 'Der Name des Eintrags in der Windows-Anmeldeinformationsverwaltung fehlt',
  'secret-credman-long': 'Der Name darf höchstens 256 druckbare Zeichen haben',
  'secret-credman-apps':
    'Ein Name unter „apps/“ ist ein Eintrag, den Castellan aus Vault anlegt, und lautet „apps/<Pfad>/<FELD>“; für das Feld in Vault „vault:apps/<Pfad>#<FELD>“ schreiben oder das Feld leer lassen (Standard)',
  'secret-env-name':
    'Kein gültiger Name einer Umgebungsvariable: nur Buchstaben, Ziffern und „_“, nicht mit einer Ziffer am Anfang (z. B. „SCRY_PROXMOX_TOKEN“)',
  'secret-vault-field': 'Beim Vault-Verweis fehlt nach „#“ das Feld, z. B. „apps/server/proxmox/api-scry#TOKEN_SECRET“',
  'secret-vault-path': 'Beim Vault-Verweis fehlt „<Mount>/<Pfad>“, z. B. „apps/server/proxmox/api-scry#TOKEN_SECRET“',
  'secret-vault-dots': '„.“ und „..“ sind im Vault-Pfad nicht erlaubt',
  'not-a-reference': 'Erwartet wird ein Verweis auf ein Geheimnis wie „credman:<Name>“; der Wert wird hier nicht wiederholt',
  'out-of-range': '{value} liegt außerhalb von {min}–{max}; verwendet wird {used}',
  'not-a-number': 'Keine Zahl; verwendet wird {used}',
  'invalid-log-level':
    '„{value}“ ist keine gültige Protokollstufe (Beispiele: „info“, „scry_core=debug,info“); verwendet wird „info“',
  'invalid-fallback':
    'Ungültiges Keyword „{keyword}“ (1–16 Zeichen ohne Leerzeichen und Anführungszeichen); die Websuche als Rückfall ist abgeschaltet',
  'confirm-never': '„never“ führt Stoppen, Neustarten und Löschen ohne Rückfrage aus',
  'vault-plain-http': 'http:// überträgt das Vault-Token unverschlüsselt durchs Netz; bitte https:// verwenden',
  'vault-token-missing': 'auth = "token" braucht `token`, z. B. "credman:scry/vault"',
  'vault-token-from-vault': 'Das Vault-Token kann nicht selbst aus Vault kommen',
  'approle-role-id-missing': 'auth = "approle" braucht `role_id`',
  'approle-secret-id-missing': 'auth = "approle" braucht `secret_id`',
  'approle-secret-id-from-vault': 'Die Secret-ID der AppRole kann nicht selbst aus Vault kommen',
  'invalid-provider-keyword':
    'Ungültiges Keyword „{keyword}“ (1–16 Zeichen ohne Leerzeichen und Anführungszeichen); die Quelle behält ihr Standard-Keyword',
  'keyword-shared-provider': 'Das Keyword „{keyword}“ verwendet auch die Quelle `{id}`; beide nehmen an seinen Suchen teil',
  'keyword-shared-entry': 'Das Keyword „{keyword}“ verwendet auch {kind} „{name}“; beide nehmen an seinen Suchen teil',
  'invalid-name':
    'Ungültiger Name „{name}“ (1–64 Zeichen: Buchstaben, Ziffern, Leerzeichen, „-“, „_“ und „.“); der Eintrag wird übersprungen',
  'duplicate-name': 'Ein anderer Eintrag vom Typ {kind} heißt bereits „{name}“; dieser wird übersprungen',
  'invalid-entry-keyword':
    'Ungültiges Keyword „{keyword}“ (1–16 Zeichen ohne Leerzeichen und Anführungszeichen); es gilt das Keyword des Typs',
  'poll-interval-range': 'Muss zwischen 10 s und 1 d liegen; es gilt die Voreinstellung des Typs',
  'entry-timeout-range': 'Muss zwischen 1 s und 120 s liegen; es gilt die Voreinstellung des Typs',
  'invalid-fingerprint': 'Kein gültiger SHA-256-Fingerabdruck (64 Hexadezimalziffern, Doppelpunkte erlaubt)',
  'ca-file-missing': '{file} existiert nicht; vertraut wird nur dem Zertifikatspeicher von Windows',
  'section-too-broken': 'Zu viele Fehler; der Abschnitt verwendet seine Voreinstellungen',
  'vault-duplicate': '{path} steht zweimal da; der Vault wird einmal gelesen',
  'ai-working-dir-relative': '{path} ist kein vollständiger Pfad; verwendet wird der leere Ordner in Scrys Datenordner',
  'ai-path-relative': '{path} ist kein vollständiger Pfad; das Programm wird im PATH gesucht',
  'ai-path-not-exe': '{path} ist kein Programm (.exe); Skripte wie .cmd- oder .ps1-Dateien startet Scry nie',
  'ai-invalid-model': 'Ungültiger Modellname „{model}“ (Buchstaben, Ziffern und - _ . : / [ ], nicht mit - beginnend); es gilt die Wahl des Programms',
  'ai-default-disabled': 'Das Standardprogramm ist ausgeschaltet; „ai“ fragt {tool}',
  'vault-path-relative': '{path} ist kein vollständiger Pfad (wie C:\\Notizen oder \\\\server\\freigabe\\Notizen); der Vault wird nicht gefunden',
  'tls-insecure':
    'Die Zertifikatsprüfung ist aus: Jeder auf dem Netzweg kann die Zugangsdaten mitlesen; besser fingerprint_sha256 verwenden',
  'health-path-slash': 'health.path „{path}“ sollte mit „/“ beginnen',
  'health-status-range': 'health.expect_status enthält einen Wert außerhalb von 100–599',
  'empty-aliases': 'Leere Aliase oder Tags werden ignoriert',
  'service-keyword': 'Eine Webanwendung hat kein eigenes Keyword (das der Quelle steht unter [providers.services]); es wird ignoriert',
  'twitch-no-effect': '{key} wirkt bei Twitch nicht und wird ignoriert',
  'twitch-client-id': 'client_id muss die Client-ID einer Twitch-Anwendung sein (Buchstaben und Ziffern, von dev.twitch.tv)',
  'streamlink-path-relative': '{path} ist kein vollständiger Pfad; Streamlink wird im PATH gesucht',
  'streamlink-path-not-exe': '{path} ist kein Programm (.exe); Streamlink wird im PATH gesucht',
  'cavea-path-relative': '{path} ist kein vollständiger Pfad; Cavea wird im PATH gesucht',
  'cavea-path-not-exe': '{path} ist kein Programm (.exe); Cavea wird im PATH gesucht',
  'chatterino-path-relative': '{path} ist kein vollständiger Pfad; Chatterino wird im PATH gesucht',
  'chatterino-path-not-exe': '{path} ist kein Programm (.exe); Chatterino wird im PATH gesucht',
  'service-icon-url': 'Das Symbol „{icon}“ ist keine https://-Bildadresse; angezeigt wird die Weltkugel',
  'integration-setup': '{system} „{name}“ lässt sich nicht einrichten: {detail}',
  'vault-legacy-read':
    '{reference} wird direkt aus Vault gelesen, weil der Eintrag „{target}“ im Windows-Tresor fehlt; das ist veraltet: Castellan den Eintrag anlegen lassen oder unter Einstellungen › Zugangsdaten speichern',
  'vault-legacy-read-unnamed':
    '{reference} wird direkt aus Vault gelesen (veraltet): Der Verweis lässt sich im Windows-Tresor nicht benennen; einen Pfad aus Buchstaben, Ziffern, „_“, „.“ und „-“ verwenden',
  'credential-entry-conflict':
    'Der Eintrag „{target}“ im Windows-Tresor wird mit verschiedenen Vault-Quellen benannt ({sources}); Namen im Tresor unterscheiden nicht zwischen Groß- und Kleinschreibung, deshalb wird keines dieser Felder gelesen: dasselbe Vault-Feld gleich schreiben',
  'credential-entry-reserved':
    'Der Eintrag „{target}“ im Windows-Tresor gehört dem Update-Token; dieses Feld ({source}) wird nicht gelesen: einen anderen Vault-Pfad verwenden',
  'app-list-truncated':
    'Die App-Liste für Castellan fasst höchstens 128 Einträge und 64 KB; {count} Einträge fehlen darin (die letzten in ordinaler Reihenfolge, das Update-Token bleibt immer), Castellan legt sie nicht an: {entries}',
};

/** What Scry does about a problem, appended to the diagnostic. */
export const effectTexts: Record<string, string> = {
  ignored: 'wird ignoriert',
  'section-defaults': 'der ganze Abschnitt verwendet seine Voreinstellungen',
  'section-disabled': 'der Abschnitt ist abgeschaltet',
  'provider-ignored': 'die Einstellungen dieser Quelle werden ignoriert',
  'entry-skipped': 'der Eintrag „{entry}“ wird übersprungen',
  'vault-disabled': 'Vault ist abgeschaltet',
};

/** Errors of the settings commands by code; `{detail}` is the backend's English text. */
export const commandErrorTexts: Record<string, string> = {
  'foreign-credential': 'Hier lassen sich nur Einträge ändern, deren Name mit „scry/“ beginnt.',
  'unlisted-credential': 'Speichern lässt sich hier nur ein Eintrag aus der Liste dieser Seite.',
  'https-only': 'Nur https://-Adressen haben ein Zertifikat.',
  'invalid-url': 'Keine gültige Adresse ({detail}).',
  'vault-not-configured': 'Vault ist nicht eingerichtet; geprüft wird die gespeicherte Konfiguration.',
  read: 'Die Konfigurationsdatei kann nicht gelesen werden ({detail}).',
  'unknown-location': 'Unbekannter Ort.',
  'unknown-kind': 'Unbekannte Art der Auswahl.',
  'integration-unknown': 'Dieser Eintrag ist noch nicht gespeichert; geprüft wird die gespeicherte Konfiguration.',
  failed: '{detail}',
  'secret.not-found': 'Dieses Geheimnis gibt es nicht ({detail}).',
  'secret.vault-not-configured': 'Dafür braucht es Vault, aber es ist kein Abschnitt [vault] eingerichtet.',
  'secret.vault-sealed': 'Vault ist versiegelt; nach dem Entsperren versucht Scry es von selbst erneut.',
  'secret.vault-forbidden': 'Vault verweigert den Zugriff: Der Richtlinie des Tokens fehlt das Leserecht ({detail}).',
  'secret.vault-login': 'Die Anmeldung bei Vault ist fehlgeschlagen ({detail}).',
  'secret.vault-unreachable': 'Vault ist nicht erreichbar ({detail}).',
  'secret.missing-field': 'Das Feld fehlt im Geheimnis ({detail}).',
  'secret.missing': 'Ein Eintrag fehlt im Windows-Tresor ({detail}).',
  'secret.no-default': 'Das Feld ist leer und hat hier keinen Standard ({detail}).',
  'secret.no-target': 'Der Vault-Verweis lässt sich im Windows-Tresor nicht benennen ({detail}).',
  'secret.conflict':
    'Der Eintrag wird mit verschiedenen Vault-Quellen benannt oder ist der des Update-Tokens und wird nicht gelesen ({detail}).',
  'secret.empty': 'Der Wert ist leer ({detail}).',
  'secret.encoding': 'Der gespeicherte Wert ist weder UTF-8- noch UTF-16-Text.',
  'secret.too-large': 'Das Geheimnis ist zu lang ({detail}).',
  'secret.invalid-target': 'Kein gültiger Name für die Windows-Anmeldeinformationsverwaltung ({detail}).',
  'secret.platform': 'Die Windows-Anmeldeinformationsverwaltung meldet einen Fehler ({detail}).',
  'net.config': 'Die Verbindung ist falsch eingerichtet ({detail}).',
  'net.unreachable': 'Der Server ist nicht erreichbar ({detail}).',
  'net.timeout': 'Der Server hat nicht rechtzeitig geantwortet ({detail}).',
  'net.tls': 'Problem mit TLS ({detail}).',
  'net.unauthorized': 'Die Zugangsdaten wurden abgelehnt ({detail}).',
  'net.forbidden': 'Den Zugangsdaten fehlt die Berechtigung ({detail}).',
  'net.not-found': 'Nicht gefunden ({detail}).',
  'net.rate-limited': 'Zu viele Anfragen; bitte später erneut versuchen.',
  'net.server': 'Der Server meldet einen Fehler ({detail}).',
  'net.client': 'Der Server hat die Anfrage abgelehnt ({detail}).',
  'net.decode': 'Unerwartete Antwort des Servers ({detail}).',
  'platform.not-found': 'Nicht gefunden ({detail}).',
  'platform.clipboard-busy': 'Die Zwischenablage wird gerade von einem anderen Programm verwendet.',
  'platform.timeout': 'Windows hat nicht rechtzeitig reagiert.',
  'platform.unavailable': 'Die Verbindung von Scry zu Windows läuft nicht; bitte Scry neu starten.',
  'platform.failed': 'Windows konnte die Aktion nicht ausführen ({detail}).',
  'integration.config': 'Die Verbindung ist falsch eingerichtet ({detail}).',
  'integration.unavailable': 'Das System ist nicht erreichbar ({detail}).',
  'integration.unauthorized': 'Die Zugangsdaten fehlen, wurden abgelehnt oder haben zu wenig Rechte ({detail}).',
  'integration.unsupported': 'Das kann diese Integration nicht ({detail}).',
  'integration.invalid-request': 'Ungültige Anfrage ({detail}).',
  'integration.failed': '{detail}',
};

function fill(template: string, args: Record<string, string>): string | null {
  let missing = false;
  const text = template.replace(/\{(\w+)\}/g, (_, name: string) => {
    const v = args[name];
    if (v === undefined) missing = true;
    return v ?? '';
  });
  return missing ? null : text;
}

/** The diagnostic in the active language (English: the backend's own text). */
export function diagnosticText(d: Diagnostic): string {
  if (language() !== 'de' || !d.code) return d.message;
  const args = d.args ?? {};
  const template = diagnosticTexts[d.code];
  const main = template === undefined ? null : fill(template, args);
  if (main === null) return d.message;
  const effects: string[] = [];
  for (const e of d.effects ?? []) {
    const t = effectTexts[e];
    const text = t === undefined ? null : fill(t, args);
    // An effect without translation: the English text says everything, the German would not.
    if (text === null) return d.message;
    effects.push(text);
  }
  return [main, ...effects].join('; ');
}

/** An error of a settings command as the backend sends it. */
export interface CommandError {
  code: string;
  message: string;
}

export function isCommandError(e: unknown): e is CommandError {
  return (
    typeof e === 'object' &&
    e !== null &&
    typeof (e as CommandError).code === 'string' &&
    typeof (e as CommandError).message === 'string'
  );
}

/** The error of a settings command in the active language; anything else as text. */
export function commandErrorText(e: unknown): string {
  if (!isCommandError(e)) return String(e);
  if (language() !== 'de') return e.message;
  const template = commandErrorTexts[e.code];
  return (template === undefined ? null : fill(template, { detail: e.message })) ?? e.message;
}

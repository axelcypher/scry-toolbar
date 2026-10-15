// Labels and help texts of the settings, by type name and key ("General.hotkey").
// Keys without an entry fall back to the key and the schema description (English).

import type { Lang } from '../lib/i18n';

type Text = { de: string; en: string };
type Entry = { label: Text; help?: Text };

const L = (de: string, en: string): Text => ({ de, en });

const fields: Record<string, Entry> = {
  'General.language': { label: L('Sprache', 'Language'), help: L('„system“ folgt der Windows-Anzeigesprache.', '"system" follows the Windows display language.') },
  'General.hotkey': { label: L('Tastenkürzel', 'Hotkey'), help: L('Öffnet und schließt den Launcher.', 'Opens and closes the launcher.') },
  'General.autostart': { label: L('Mit Windows starten', 'Start with Windows') },
  'General.hide_on_blur': { label: L('Bei Fokusverlust ausblenden', 'Hide when focus is lost') },
  'General.position': { label: L('Monitor', 'Monitor'), help: L('Auf welchem Monitor der Launcher erscheint.', 'Which monitor the launcher opens on.') },
  'General.fullscreen': { label: L('Bei Vollbild-Anwendungen', 'With fullscreen applications'), help: L('Spiele und Videos werden standardmäßig nicht unterbrochen.', 'Games and videos are not interrupted by default.') },
  'General.log_level': { label: L('Protokollstufe', 'Log level'), help: L('z. B. „info“ oder „scry_core=debug,info“', 'e.g. "info" or "scry_core=debug,info"') },

  'Appearance.theme': { label: L('Farbschema', 'Theme') },
  'Appearance.accent': { label: L('Akzentfarbe', 'Accent colour'), help: L('Leer: Windows-Akzentfarbe.', 'Empty: the Windows accent colour.') },
  'Appearance.backdrop': { label: L('Hintergrund', 'Backdrop'), help: L('Mica und Acryl lassen den Desktop durchscheinen.', 'Mica and acrylic let the desktop shine through.') },
  'Appearance.width': { label: L('Breite', 'Width') },
  'Appearance.visible_results': { label: L('Sichtbare Ergebnisse', 'Visible results') },
  'Appearance.font_scale': { label: L('Schriftgröße', 'Font scale') },
  'Appearance.animations': { label: L('Animationen', 'Animations') },
  'Appearance.status_line': { label: L('Statuszeile', 'Status line'), help: L('Zustand des Homelabs unter dem Suchfeld.', 'Homelab health under the search box.') },
  'Appearance.preview': { label: L('Vorschau', 'Preview'), help: L('Details zum ausgewählten Ergebnis bei breitem Fenster.', 'Details of the selected result in a wide window.') },

  'Search.timeout': { label: L('Zeitlimit pro Quelle', 'Timeout per source') },
  'Search.remote_debounce': { label: L('Verzögerung für entfernte Systeme', 'Delay for remote systems'), help: L('Pause nach dem letzten Tastendruck.', 'Pause after the last keystroke.') },
  'Search.max_results': { label: L('Maximale Ergebnisse', 'Maximum results') },
  'Search.frecency': { label: L('Häufig Genutztes bevorzugen', 'Prefer frequently used') },
  'Search.frecency_half_life': { label: L('Halbwertszeit', 'Half-life'), help: L('Nach dieser Zeit zählt eine Auswahl nur noch halb.', 'A past choice counts half after this time.') },
  'Search.fallback': { label: L('Ersatzsuche', 'Fallback'), help: L('Keyword der Websuche, wenn nichts gefunden wird; leer schaltet sie ab.', 'Keyword of the web search when nothing matches; empty disables it.') },

  'Actions.confirm': { label: L('Nachfragen bei', 'Ask before'), help: L('Gefährliche Aktionen (Stoppen, Neustarten) fragen immer nach.', 'Dangerous actions (stop, reboot) always ask.') },
  'Actions.audit_log': { label: L('Audit-Log', 'Audit log'), help: L('Jede Aktion, die ein System ändert, wird protokolliert.', 'Every action that changes a system is recorded.') },
  'Actions.audit_retention': { label: L('Aufbewahrung', 'Retention') },

  'Vault.url': { label: L('Adresse', 'Address') },
  'Vault.auth': { label: L('Anmeldung', 'Sign-in') },
  'Vault.token': { label: L('Token', 'Token') },
  'Vault.role_id': { label: L('Role-ID', 'Role ID') },
  'Vault.secret_id': { label: L('Secret-ID', 'Secret ID') },
  'Vault.approle_mount': { label: L('AppRole-Mount', 'AppRole mount') },
  'Vault.namespace': { label: L('Namespace', 'Namespace') },
  'Vault.cache_ttl': { label: L('Zwischenspeicher', 'Cache time') },
  'Vault.timeout': { label: L('Zeitlimit', 'Timeout') },
  'Vault.tls': { label: L('TLS', 'TLS') },

  'ProviderSettings.enabled': { label: L('Aktiv', 'Enabled') },
  'ProviderSettings.keyword': { label: L('Keyword', 'Keyword') },
  'ProviderSettings.global': { label: L('Ohne Keyword', 'Without keyword') },
  'ProviderSettings.weight': { label: L('Gewicht', 'Weight') },
  'ProviderSettings.max_results': { label: L('Max. Ergebnisse', 'Max. results') },
  'ProviderSettings.mode': { label: L('Modus', 'Mode') },

  'ServiceConfig.name': { label: L('Name', 'Name') },
  'ServiceConfig.enabled': { label: L('Aktiv', 'Enabled') },
  'ServiceConfig.url': { label: L('Adresse', 'Address') },
  'ServiceConfig.description': { label: L('Beschreibung', 'Description') },
  'ServiceConfig.aliases': { label: L('Suchbegriffe', 'Search terms') },
  'ServiceConfig.tags': { label: L('Tags', 'Tags') },
  'ServiceConfig.icon': { label: L('Symbol', 'Icon') },
  'ServiceConfig.keyword': { label: L('Keyword', 'Keyword') },
  'ServiceConfig.mode': { label: L('Modus', 'Mode') },
  'ServiceConfig.poll_interval': { label: L('Prüfintervall', 'Check interval') },
  'ServiceConfig.timeout': { label: L('Zeitlimit', 'Timeout') },
  'ServiceConfig.tls': { label: L('TLS', 'TLS') },
  'ServiceConfig.health': { label: L('Erreichbarkeitsprüfung', 'Health check') },

  'Tls.ca_file': { label: L('CA-Datei', 'CA file'), help: L('PEM-Datei mit zusätzlicher Zertifizierungsstelle.', 'PEM file with an additional CA.') },
  'Tls.fingerprint_sha256': { label: L('Zertifikat-Fingerabdruck', 'Certificate fingerprint'), help: L('Genau dieses Zertifikat vertrauen (auch selbstsigniert).', 'Trust exactly this certificate (also self-signed).') },
  'Tls.insecure_skip_verify': { label: L('Zertifikat nicht prüfen (unsicher)', 'Skip certificate check (insecure)') },

  'HealthCheck.enabled': { label: L('Prüfen', 'Check') },
  'HealthCheck.path': { label: L('Pfad', 'Path') },
  'HealthCheck.expect_status': { label: L('Erwartete Statuscodes', 'Expected status codes') },
};

/** Option labels for enum values, by type name and value. */
const options: Record<string, Text> = {
  'Language.system': L('System', 'System'),
  'Language.de': L('Deutsch', 'German'),
  'Language.en': L('Englisch', 'English'),
  'WindowPosition.cursor-monitor': L('Monitor mit Mauszeiger', 'Monitor with the mouse cursor'),
  'WindowPosition.focused-monitor': L('Monitor des aktiven Fensters', 'Monitor of the focused window'),
  'WindowPosition.primary': L('Hauptmonitor', 'Primary monitor'),
  'FullscreenPolicy.ignore': L('Tastenkürzel ignorieren', 'Ignore the hotkey'),
  'FullscreenPolicy.other-monitor': L('Auf anderem Monitor öffnen', 'Open on another monitor'),
  'FullscreenPolicy.show': L('Trotzdem öffnen', 'Open anyway'),
  'Theme.system': L('System', 'System'),
  'Theme.dark': L('Dunkel', 'Dark'),
  'Theme.light': L('Hell', 'Light'),
  'Backdrop.none': L('Undurchsichtig', 'Opaque'),
  'Backdrop.mica': L('Mica', 'Mica'),
  'Backdrop.acrylic': L('Acryl', 'Acrylic'),
  'Backdrop.blur': L('Weichzeichner', 'Blur'),
  'ConfirmPolicy.dangerous': L('nur gefährlichen Aktionen', 'dangerous actions only'),
  'ConfirmPolicy.changes': L('allen Änderungen', 'every change'),
  'ConfirmPolicy.never': L('nie (nicht empfohlen)', 'never (not recommended)'),
  'VaultAuthMethod.token': L('Token', 'Token'),
  'VaultAuthMethod.approle': L('AppRole', 'AppRole'),
  'AccessMode.full': L('Vollzugriff', 'Full access'),
  'AccessMode.read-only': L('Nur lesen', 'Read-only'),
};

export function fieldLabel(type: string, key: string, lang: Lang): string {
  return fields[`${type}.${key}`]?.label[lang] ?? key.replaceAll('_', ' ');
}

export function fieldHelp(type: string, key: string, lang: Lang, fallback?: string): string | undefined {
  const own = fields[`${type}.${key}`]?.help?.[lang];
  if (own) return own;
  // Schema descriptions are English; show them in German only when nothing else exists.
  return fallback;
}

export function optionLabel(type: string, value: string, lang: Lang): string {
  return options[`${type}.${value}`]?.[lang] ?? value;
}

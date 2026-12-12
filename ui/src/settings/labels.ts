// Labels and help texts of the settings, by type name and key ("General.hotkey").
// Every field of the schema has an entry (see labels.test.ts); a key without one falls back to
// the key itself and, in English only, to the schema description.

import type { Lang } from '../lib/i18n';

type Text = { de: string; en: string };
/** `unset`: what an optional choice left empty does, instead of "not set". */
type Entry = { label: Text; help?: Text; unset?: Text };

const L = (de: string, en: string): Text => ({ de, en });

export const fields: Record<string, Entry> = {
  'General.language': { label: L('Sprache', 'Language'), help: L('„System“ folgt der Windows-Anzeigesprache.', '"System" follows the Windows display language.') },
  'General.hotkey': { label: L('Tastenkürzel', 'Hotkey'), help: L('Öffnet und schließt den Launcher von überall.', 'Opens and closes the launcher from anywhere.') },
  'General.autostart': { label: L('Mit Windows starten', 'Start with Windows'), help: L('Scry startet bei der Anmeldung im Hintergrund.', 'Scry starts in the background when you sign in.') },
  'General.hide_on_blur': { label: L('Bei Fokusverlust ausblenden', 'Hide when focus is lost'), help: L('Der Launcher verschwindet, sobald ein anderes Fenster aktiv wird.', 'The launcher disappears as soon as another window becomes active.') },
  'General.position': { label: L('Monitor', 'Monitor'), help: L('Auf welchem Monitor der Launcher erscheint.', 'Which monitor the launcher opens on.') },
  'General.fullscreen': { label: L('Bei Vollbild-Anwendungen', 'With fullscreen applications'), help: L('Spiele und Videos werden standardmäßig nicht unterbrochen.', 'Games and videos are not interrupted by default.') },
  'General.log_level': { label: L('Protokollstufe', 'Log level'), help: L('z. B. „info“ oder „scry_core=debug,info“; die Umgebungsvariable SCRY_LOG hat Vorrang.', 'e.g. "info" or "scry_core=debug,info"; the SCRY_LOG environment variable takes precedence.') },

  'Appearance.theme': { label: L('Farbschema', 'Theme'), help: L('„System“ folgt der Einstellung von Windows, auch wenn sie sich ändert.', '"System" follows the Windows setting, also when it changes.') },
  'Appearance.accent': { label: L('Akzentfarbe', 'Accent colour'), help: L('Ohne eigene Farbe gilt Weiß (im hellen Design Schwarz).', 'Without a colour of its own, white applies (black in the light theme).') },
  'Appearance.backdrop': { label: L('Hintergrund', 'Backdrop'), help: L('Mica (Windows 11) und Acryl lassen den Desktop durchscheinen; ohne Unterstützung ist der Hintergrund deckend.', 'Mica (Windows 11) and acrylic let the desktop shine through; without support the background is opaque.') },
  'Appearance.width': { label: L('Breite', 'Width'), help: L('Breite des Launchers; ab 900 erscheint die Vorschau neben den Ergebnissen.', 'Width of the launcher; from 900 the preview appears next to the results.') },
  'Appearance.visible_results': { label: L('Sichtbare Ergebnisse', 'Visible results'), help: L('Zeilen ohne Scrollen; so hoch wird auch die Vorschau daneben. Reicht der Bildschirm nicht, werden es weniger.', 'Rows without scrolling; the preview next to the list is as tall. Fewer when the screen is too small.') },
  'Appearance.font_scale': { label: L('Schriftgröße', 'Font scale'), help: L('Vergrößert oder verkleinert alle Texte.', 'Makes all text larger or smaller.') },
  'Appearance.animations': { label: L('Animationen', 'Animations'), help: L('Kurze Übergänge in den Fenstern; die Windows-Einstellung „Animationseffekte“ gilt zusätzlich.', 'Short transitions in the windows; the Windows "animation effects" setting applies as well.') },
  'Appearance.status_line': { label: L('Statuszeile', 'Status line'), help: L('Zustand des Homelabs unter dem Suchfeld.', 'Homelab health under the search box.') },
  'Appearance.preview': { label: L('Vorschau', 'Preview'), help: L('Details zum ausgewählten Ergebnis neben der Liste bei breitem Fenster; sonst mit Strg+I.', 'Details of the selected result next to the list in a wide window; otherwise with Ctrl+I.') },

  'Search.timeout': { label: L('Zeitlimit pro Quelle', 'Timeout per source'), help: L('So lange darf eine Quelle antworten, danach wird sie übersprungen.', 'How long a source may take to answer before it is skipped.') },
  'Search.remote_debounce': { label: L('Verzögerung für entfernte Systeme', 'Delay for remote systems'), help: L('Pause nach dem letzten Tastendruck, bevor Server gefragt werden; lokale Quellen antworten sofort.', 'Pause after the last keystroke before servers are asked; local sources answer at once.') },
  'Search.max_results': { label: L('Maximale Ergebnisse', 'Maximum results') , help: L('Ergebnisse, die eine Suche insgesamt behält.', 'Results one search keeps in total.') },
  'Search.frecency': { label: L('Häufig Genutztes bevorzugen', 'Prefer frequently used'), help: L('Oft und kürzlich gewählte Ergebnisse stehen weiter oben.', 'Results chosen often and recently rank higher.') },
  'Search.frecency_half_life': { label: L('Halbwertszeit', 'Half-life'), help: L('Nach dieser Zeit zählt eine Auswahl nur noch halb.', 'A past choice counts half after this time.') },
  'Search.recent': { label: L('Zuletzt verwendet anzeigen', 'Show recently used'), help: L('Der leere Launcher zeigt zuletzt gewählte Ergebnisse. Aus: er bleibt leer (der Verlauf für die Reihenfolge bleibt; „> Verlauf löschen“ löscht ihn).', 'The empty launcher shows results chosen recently. Off: it stays empty (the history for the ranking stays; "> Clear history" deletes it).') },
  'Search.fallback': { label: L('Ersatzsuche', 'Fallback'), help: L('Diese Quelle bekommt die ganze Eingabe, wenn nichts gefunden wird; „Aus“ schaltet das ab.', 'This source gets the whole input when nothing matches; "Off" switches that off.') },

  'Actions.confirm': { label: L('Nachfragen bei', 'Ask before'), help: L('Gefährliche Aktionen (Stoppen, Neustarten) fragen immer nach.', 'Dangerous actions (stop, reboot) always ask.') },
  'Actions.audit_log': { label: L('Audit-Log', 'Audit log'), help: L('Jede Aktion, die ein System ändert, wird vor der Ausführung protokolliert.', 'Every action that changes a system is recorded before it runs.') },
  'Actions.audit_retention': { label: L('Aufbewahrung', 'Retention'), help: L('So lange bleiben Einträge im Audit-Log.', 'How long entries stay in the audit log.') },

  'Vault.url': { label: L('Adresse', 'Address'), help: L('z. B. https://vault.example.internal', 'e.g. https://vault.example.internal') },
  'Vault.auth': { label: L('Anmeldung', 'Sign-in'), help: L('Token oder AppRole.', 'Token or AppRole.') },
  'Vault.token': { label: L('Token', 'Token'), help: L('Für die Anmeldung mit Token; nicht aus Vault selbst.', 'For token sign-in; not from Vault itself.') },
  'Vault.role_id': { label: L('Role-ID', 'Role ID'), help: L('Für die Anmeldung mit AppRole.', 'For AppRole sign-in.') },
  'Vault.secret_id': { label: L('Secret-ID', 'Secret ID'), help: L('Für die Anmeldung mit AppRole; nicht aus Vault selbst.', 'For AppRole sign-in; not from Vault itself.') },
  'Vault.approle_mount': { label: L('AppRole-Mount', 'AppRole mount'), help: L('Pfad der AppRole-Anmeldemethode, meist „approle“.', 'Path of the AppRole auth method, usually "approle".') },
  'Vault.namespace': { label: L('Namespace', 'Namespace'), help: L('Nur für Vault Enterprise.', 'Vault Enterprise only.') },
  'Vault.cache_ttl': { label: L('Zwischenspeicher', 'Cache time'), help: L('So lange bleiben gelesene Werte im Speicher.', 'How long values read are kept in memory.') },
  'Vault.timeout': { label: L('Zeitlimit', 'Timeout'), help: L('Für jede Anfrage an Vault.', 'For every request to Vault.') },
  'Vault.tls': { label: L('TLS', 'TLS'), help: L('Zertifikatsprüfung der Verbindung.', 'Certificate check of the connection.') },

  'ProviderSettings.enabled': { label: L('Aktiv', 'Enabled'), help: L('Ausgeschaltete Quellen liefern keine Ergebnisse.', 'Switched-off sources deliver no results.') },
  'ProviderSettings.keyword': { label: L('Keyword', 'Keyword'), help: L('Begrenzt eine Suche auf diese Quelle, z. B. „f bericht“.', 'Limits a search to this source, e.g. "f report".') },
  'ProviderSettings.global': { label: L('Ohne Keyword', 'Without keyword'), help: L('Auch in Suchen ohne Keyword mitsuchen.', 'Also take part in searches without a keyword.') },
  'ProviderSettings.weight': { label: L('Gewicht', 'Weight'), help: L('Rangfolge gegenüber anderen Quellen; 1,0 ist neutral.', 'Ranking against other sources; 1.0 is neutral.') },
  'ProviderSettings.max_results': { label: L('Max. Ergebnisse', 'Max. results'), help: L('Ergebnisse dieser Quelle pro Suche.', 'Results of this source per search.') },
  'ProviderSettings.mode': { label: L('Modus', 'Mode'), help: L('„Nur lesen“ blendet alle ändernden Aktionen aus und verweigert sie.', '"Read-only" hides and refuses every action that changes something.') },

  'Web.engines': { label: L('Suchmaschinen', 'Search engines'), help: L('Jede bekommt ein Keyword („g wetter“); diese Liste ersetzt die eingebaute (Google, DuckDuckGo, GitHub, YouTube, Wikipedia, Google Maps).', 'Each gets a keyword ("g weather"); this list replaces the built-in one (Google, DuckDuckGo, GitHub, YouTube, Wikipedia, Google Maps).') },
  'WebEngine.keyword': { label: L('Keyword', 'Keyword'), help: L('Kürzel vor dem Suchtext, z. B. „g“.', 'Shortcut before the search text, e.g. "g".') },
  'WebEngine.name': { label: L('Name', 'Name'), help: L('Anzeigename, z. B. „Google“.', 'Display name, e.g. "Google".') },
  'WebEngine.url': { label: L('Adresse', 'Address'), help: L('Mit {query} an der Stelle des Suchtexts, z. B. https://duckduckgo.com/?q={query}', 'With {query} where the search text goes, e.g. https://duckduckgo.com/?q={query}') },
  'WebEngine.global': { label: L('Auch ohne Keyword', 'Also without keyword'), help: L('Als letztes Ergebnis jeder Suche anbieten.', 'Offer it as the last result of every search.') },

  'Files.everything': { label: L('Everything.exe', 'Everything.exe'), help: L('Pfad zum Programm, um es zu starten, wenn es nicht läuft; leer: automatisch suchen.', 'Path of the program, to start it when it is not running; empty: found automatically.') },
  'Files.instance': { label: L('Everything-Instanz', 'Everything instance'), help: L('Name der Instanz (Option -instance); leer: die Standardinstanz und die von Everything 1.5 („1.5a“).', 'Name of the instance (option -instance); empty: the default instance and the one of Everything 1.5 ("1.5a").') },
  'Files.exclude': { label: L('Ausgeschlossene Ordner', 'Excluded folders'), help: L('Dateien unter diesen Ordnern erscheinen nicht, z. B. „C:\\Windows“.', 'Files below these folders do not appear, e.g. "C:\\Windows".') },
  'Files.preview_text': { label: L('Textvorschau', 'Text preview'), help: L('Den Anfang kleiner Textdateien in der Vorschau zeigen.', 'Show the beginning of small text files in the preview.') },

  'Apps.extra_folders': { label: L('Weitere Ordner', 'Additional folders'), help: L('Ordner mit Verknüpfungen oder Programmen, die als Anwendungen erscheinen sollen.', 'Folders with shortcuts or programs to offer as applications.') },
  'Apps.exclude': { label: L('Ausblenden', 'Hide'), help: L('Anwendungen, deren Name einen dieser Texte enthält, erscheinen nicht; Deinstallationsprogramme sind immer ausgeblendet.', 'Applications whose name contains one of these texts do not appear; uninstallers are always hidden.') },

  'Obsidian.auto_detect': { label: L('Vaults automatisch finden', 'Find vaults automatically'), help: L('Die Vaults, die Obsidian kennt (aus den Obsidian-Einstellungen).', 'The vaults Obsidian knows (from Obsidian\'s settings).') },
  'Obsidian.vaults': { label: L('Weitere Vaults', 'Additional vaults'), help: L('Vaults, die Obsidian nicht kennt oder die anders heißen sollen.', 'Vaults Obsidian does not know or that should have another name.') },
  'Obsidian.full_text': { label: L('Volltextsuche', 'Full-text search'), help: L('Auch im Text der Notizen suchen, nicht nur in Titeln, Aliassen und Tags.', 'Also search the text of notes, not only titles, aliases and tags.') },
  'Obsidian.exclude_folders': { label: L('Ausgeschlossene Ordner', 'Excluded folders'), help: L('Ordner im Vault, die nicht durchsucht werden („.trash“ und „.obsidian“ nie).', 'Folders in the vault that are not searched (".trash" and ".obsidian" never are).') },
  'ObsidianVault.path': { label: L('Ordner', 'Folder'), help: L('Ordner des Vaults.', 'Folder of the vault.') },
  'ObsidianVault.name': { label: L('Name', 'Name'), help: L('Name des Vaults in Obsidian; leer: der Ordnername.', 'Name of the vault in Obsidian; empty: the folder name.') },

  'Integrations.proxmox': { label: L('Proxmox VE', 'Proxmox VE'), help: L('Cluster und Knoten: VMs, Container, Speicher.', 'Clusters and nodes: VMs, containers, storage.') },
  'Integrations.pbs': { label: L('Proxmox Backup Server', 'Proxmox Backup Server'), help: L('Datastores und Backup-Gruppen.', 'Datastores and backup groups.') },
  'Integrations.komodo': { label: L('Komodo', 'Komodo'), help: L('Server, Stacks, Deployments und Prozeduren.', 'Servers, stacks, deployments and procedures.') },
  'Integrations.docker': { label: L('Docker', 'Docker'), help: L('Container über einen nur lesenden Socket-Proxy.', 'Containers through a read-only socket proxy.') },
  'Integrations.glances': { label: L('Glances', 'Glances'), help: L('Auslastung von Hosts.', 'Load of hosts.') },
  'Integrations.kubernetes': { label: L('Kubernetes', 'Kubernetes'), help: L('Knoten, Workloads, Pods und Ingresses.', 'Nodes, workloads, pods and ingresses.') },
  'Integrations.argocd': { label: L('Argo CD', 'Argo CD'), help: L('Applications mit Sync- und Health-Status.', 'Applications with sync and health state.') },
  'Integrations.homeassistant': { label: L('Home Assistant', 'Home Assistant'), help: L('Entitäten, Skripte, Szenen und Automatisierungen.', 'Entities, scripts, scenes and automations.') },
  'Integrations.opnsense': { label: L('OPNsense', 'OPNsense'), help: L('Schnittstellen, Gateways und Dienste der Firewall.', 'Interfaces, gateways and services of the firewall.') },
  'Integrations.unifi': { label: L('UniFi Network', 'UniFi Network'), help: L('Geräte und Clients eines Standorts.', 'Devices and clients of a site.') },
  'Integrations.synology': { label: L('Synology DSM', 'Synology DSM'), help: L('Freigaben, Volumes und Laufwerke eines NAS.', 'Shares, volumes and drives of a NAS.') },
  'Integrations.vault': { label: L('HashiCorp Vault', 'HashiCorp Vault'), help: L('Versiegelungszustand von Vault-Servern.', 'Seal state of Vault servers.') },
  'Integrations.authentik': { label: L('authentik (SSO)', 'authentik (SSO)'), help: L('Anwendungen und Outposts mit ihrem Zustand.', 'Applications and outposts with their health.') },
  'Integrations.uptime_kuma': { label: L('Uptime Kuma', 'Uptime Kuma'), help: L('Monitore öffentlicher Statusseiten.', 'Monitors of public status pages.') },
  'Integrations.traefik': { label: L('Traefik', 'Traefik'), help: L('Router als Dienstkatalog, mit Fehlern von Routern und Diensten.', 'Routers as a catalogue of services, with router and service errors.') },
  'Integrations.gitea': { label: L('Gitea / Forgejo', 'Gitea / Forgejo'), help: L('Repositories und fehlgeschlagene Workflow-Läufe.', 'Repositories and failed workflow runs.') },
  'Integrations.twitch': { label: L('Twitch', 'Twitch'), help: L('Gefolgte Kanäle, die gerade live sind (Schlüsselwort „tw“).', 'Followed channels that are live (keyword "tw").') },
  'Integrations.github': { label: L('GitHub', 'GitHub'), help: L('Repositories und fehlgeschlagene Workflow-Läufe (Schlüsselwort „ghub“; „gh“ ist die GitHub-Websuche).', 'Repositories and failed workflow runs (keyword "ghub"; "gh" is the GitHub web search).') },
  'Integrations.services': { label: L('Webanwendungen', 'Web applications'), help: L('Lesezeichen mit Erreichbarkeitsprüfung.', 'Bookmarks with a health check.') },

  'ServiceConfig.name': { label: L('Name', 'Name'), help: L('Eindeutig innerhalb der Liste (Buchstaben, Ziffern, - _ .).', 'Unique within the list (letters, digits, - _ .).') },
  'ServiceConfig.enabled': { label: L('Aktiv', 'Enabled'), help: L('Ausgeschaltet bleibt der Eintrag erhalten, erscheint aber nicht.', 'Switched off, the entry is kept but not shown.') },
  'ServiceConfig.url': { label: L('Adresse', 'Address'), help: L('Die Seite, die der Launcher öffnet.', 'The page the launcher opens.') },
  'ServiceConfig.description': { label: L('Beschreibung', 'Description'), help: L('Kurzer Text unter dem Titel.', 'Short text under the title.') },
  'ServiceConfig.aliases': { label: L('Suchbegriffe', 'Search terms'), help: L('Weitere Begriffe, unter denen der Eintrag gefunden wird („fotos“ für Immich).', 'More terms the entry is found by ("photos" for Immich).') },
  'ServiceConfig.tags': { label: L('Tags', 'Tags'), help: L('Freie Schlagwörter zum Gruppieren („media“, „k3s“).', 'Free tags for grouping ("media", "k3s").') },
  'ServiceConfig.icon': { label: L('Symbol', 'Icon'), help: L('Adresse eines Bildes (https://…); ohne sie eine Weltkugel.', 'Address of an image (https://…); without one, a globe.') },
  'ServiceConfig.keyword': { label: L('Keyword', 'Keyword'), help: L('Wirkt nicht: Alle Webanwendungen teilen das Keyword der Quelle (unter „Quellen“).', 'Has no effect: all web applications share the keyword of their source (under "Sources").') },
  'ServiceConfig.mode': { label: L('Modus', 'Mode'), help: L('„Nur lesen“ verweigert ändernde Aktionen.', '"Read-only" refuses actions that change something.') },
  'ServiceConfig.poll_interval': { label: L('Prüfintervall', 'Check interval'), help: L('Wie oft der Zustand abgefragt wird; leer: Voreinstellung.', 'How often the state is checked; empty: default.') },
  'ServiceConfig.timeout': { label: L('Zeitlimit', 'Timeout'), help: L('Für jede Anfrage; leer: Voreinstellung.', 'For every request; empty: default.') },
  'ServiceConfig.tls': { label: L('TLS', 'TLS'), help: L('Zertifikatsprüfung der Verbindung.', 'Certificate check of the connection.') },
  'ServiceConfig.health': { label: L('Erreichbarkeitsprüfung', 'Health check'), help: L('Welche Adresse und welche Antworten als „erreichbar“ gelten.', 'Which address and which answers count as "healthy".') },

  // Fields every integration entry has (see `integration!` in scry-config); a type's own entry
  // wins over these.
  'Integration.name': { label: L('Name', 'Name'), help: L('Eindeutig innerhalb des Typs (Buchstaben, Ziffern, - _ .); erscheint in den Ergebnissen.', 'Unique within the type (letters, digits, - _ .); shown in results.') },
  'Integration.enabled': { label: L('Aktiv', 'Enabled'), help: L('Ausgeschaltet bleibt der Eintrag erhalten, wird aber nicht verwendet.', 'Switched off, the entry is kept but not used.') },
  'Integration.url': { label: L('Adresse', 'Address'), help: L('Adresse des Systems, z. B. https://pve.example.internal:8006.', 'Address of the system, e.g. https://pve.example.internal:8006.') },
  'Integration.keyword': { label: L('Keyword', 'Keyword'), help: L('Ersetzt das Keyword des Typs für diese Instanz.', 'Replaces the type\'s keyword for this instance.') },
  'Integration.mode': { label: L('Modus', 'Mode'), help: L('„Nur lesen“ blendet alle ändernden Aktionen aus und verweigert sie.', '"Read-only" hides and refuses every action that changes something.') },
  'Integration.poll_interval': { label: L('Prüfintervall', 'Check interval'), help: L('Wie oft der Status abgefragt wird; leer: Voreinstellung des Typs.', 'How often the status is checked; empty: the type\'s default.') },
  'Integration.timeout': { label: L('Zeitlimit', 'Timeout'), help: L('Für jede Anfrage; leer: Voreinstellung des Typs.', 'For every request; empty: the type\'s default.') },
  'Integration.tls': { label: L('TLS', 'TLS'), help: L('Zertifikatsprüfung: eigene Zertifizierungsstelle oder Fingerabdruck für selbstsignierte Zertifikate.', 'Certificate check: an own CA or a fingerprint for self-signed certificates.') },

  'ProxmoxConfig.url': { label: L('Adresse', 'Address'), help: L('Weboberfläche, z. B. https://pve.example.internal:8006.', 'Web interface, e.g. https://pve.example.internal:8006.') },
  'ProxmoxConfig.token_id': { label: L('Token-ID', 'Token ID'), help: L('„benutzer@realm!token“, angelegt unter Rechenzentrum → Berechtigungen → API-Token.', '"user@realm!token", created under Datacenter → Permissions → API Tokens.') },
  'ProxmoxConfig.token_secret': { label: L('Token-Secret', 'Token secret'), help: L('Das Secret des Tokens. Leer liest Scry den Standard-Eintrag der Windows-Anmeldeinformationsverwaltung, den Castellan aus Vault anlegt.', 'The token\'s secret. Left empty, Scry reads the standard entry of the Credential Manager, which Castellan creates from Vault.') },
  'ProxmoxConfig.include_templates': { label: L('Vorlagen zeigen', 'Show templates'), help: L('Auch VM- und Container-Vorlagen auflisten.', 'Also list VM and container templates.') },

  'PbsConfig.url': { label: L('Adresse', 'Address'), help: L('z. B. https://pbs.example.internal:8007.', 'e.g. https://pbs.example.internal:8007.') },
  'PbsConfig.token_id': { label: L('Token-ID', 'Token ID'), help: L('„benutzer@realm!token“ (Konfiguration → Zugriffskontrolle → API-Token).', '"user@realm!token" (Configuration → Access Control → API Token).') },
  'PbsConfig.token_secret': { label: L('Token-Secret', 'Token secret'), help: L('Das Secret des Tokens.', 'The token\'s secret.') },
  'PbsConfig.datastores': { label: L('Datastores', 'Datastores'), help: L('Nur diese zeigen; leer: alle.', 'Show only these; empty: all.') },
  'PbsConfig.max_backup_age': { label: L('Backup überfällig nach', 'Backup overdue after'), help: L('Ist das letzte Backup einer Gruppe älter, meldet der Status es.', 'If the newest backup of a group is older, the status reports it.') },

  'KomodoConfig.url': { label: L('Adresse', 'Address'), help: L('z. B. https://komodo.example.internal.', 'e.g. https://komodo.example.internal.') },
  'KomodoConfig.api_key': { label: L('API-Schlüssel', 'API key'), help: L('Unter Einstellungen → API-Schlüssel in Komodo anlegen.', 'Create it under Settings → API keys in Komodo.') },
  'KomodoConfig.api_secret': { label: L('API-Secret', 'API secret'), help: L('Das Secret zum Schlüssel.', 'The secret belonging to the key.') },

  'DockerConfig.url': { label: L('Adresse', 'Address'), help: L('Der nur lesende Socket-Proxy, z. B. http://docker-01.example.internal:2375.', 'The read-only socket proxy, e.g. http://docker-01.example.internal:2375.') },
  'DockerConfig.logs_url': { label: L('Log-Adresse', 'Logs address'), help: L('Seite mit den Logs eines Containers, mit {name}, {id} oder {short_id} (die ersten 12 Zeichen der ID), z. B. eine Dozzle-Adresse.', 'Page with a container\'s logs, with {name}, {id} or {short_id} (the first 12 characters of the id), e.g. a Dozzle address.') },

  'GlancesConfig.url': { label: L('Adresse', 'Address'), help: L('z. B. http://nas.example.internal:61208.', 'e.g. http://nas.example.internal:61208.') },
  'GlancesConfig.username': { label: L('Benutzer', 'User name'), help: L('Nur wenn Glances mit Passwort läuft.', 'Only if Glances runs with a password.') },
  'GlancesConfig.password': { label: L('Passwort', 'Password'), help: L('Nur wenn Glances mit Passwort läuft.', 'Only if Glances runs with a password.') },
  'GlancesConfig.cpu_warn': { label: L('CPU-Schwelle (%)', 'CPU threshold (%)'), help: L('Ab dieser Last meldet der Status „beeinträchtigt“.', 'From this load the status reports "degraded".') },
  'GlancesConfig.memory_warn': { label: L('Speicher-Schwelle (%)', 'Memory threshold (%)'), help: L('Ab dieser Belegung des Arbeitsspeichers.', 'From this use of memory.') },
  'GlancesConfig.disk_warn': { label: L('Platten-Schwelle (%)', 'Disk threshold (%)'), help: L('Ab dieser Belegung eines Dateisystems.', 'From this use of a file system.') },

  'KubernetesConfig.url': { label: L('API-Server', 'API server'), help: L('z. B. https://k3s.example.internal:6443.', 'e.g. https://k3s.example.internal:6443.') },
  'KubernetesConfig.token': { label: L('Token', 'Token'), help: L('Bearer-Token eines Service-Accounts (Rechte siehe Doku).', 'Bearer token of a service account (permissions: see the docs).') },
  'KubernetesConfig.namespaces': { label: L('Namespaces', 'Namespaces'), help: L('Nur diese zeigen; leer: alle.', 'Show only these; empty: all.') },

  'ArgoCdConfig.url': { label: L('Adresse', 'Address'), help: L('z. B. https://argocd.example.internal.', 'e.g. https://argocd.example.internal.') },
  'ArgoCdConfig.token': { label: L('Token', 'Token'), help: L('API-Token eines Accounts mit apiKey-Berechtigung.', 'API token of an account with the apiKey capability.') },

  'HomeAssistantConfig.url': { label: L('Adresse', 'Address'), help: L('z. B. https://ha.example.internal:8123.', 'e.g. https://ha.example.internal:8123.') },
  'HomeAssistantConfig.token': { label: L('Token', 'Token'), help: L('Langlebiges Zugriffstoken (Profil → Sicherheit); Bereiche gibt es nur mit dem Token eines Administrators.', 'Long-lived access token (profile → Security); areas need an administrator\'s token.') },
  'HomeAssistantConfig.domains': { label: L('Domänen', 'Domains'), help: L('Gesuchte Entitätstypen wie „light“ oder „climate“; leer: die üblichen (Licht, Schalter, Abdeckungen, Thermostate, Szenen, Skripte, …).', 'Entity types to search, like "light" or "climate"; empty: the common ones (lights, switches, covers, thermostats, scenes, scripts, …).') },
  'HomeAssistantConfig.status_entities': { label: L('Status-Entitäten', 'Status entities'), help: L('Entitäten, deren Zustand in die Statusübersicht kommt, z. B. „binary_sensor.nas_online“.', 'Entities whose state is part of the status, e.g. "binary_sensor.nas_online".') },

  'OpnsenseConfig.url': { label: L('Adresse', 'Address'), help: L('Weboberfläche, z. B. https://fw.example.internal.', 'Web interface, e.g. https://fw.example.internal.') },
  'OpnsenseConfig.api_key': { label: L('API-Schlüssel', 'API key'), help: L('Unter System → Zugang → Benutzer → API-Schlüssel anlegen (Rechte siehe Doku).', 'Create it under System → Access → Users → API keys (privileges: see the docs).') },
  'OpnsenseConfig.api_secret': { label: L('API-Secret', 'API secret'), help: L('Das Secret zum Schlüssel aus der heruntergeladenen Datei.', 'The secret belonging to the key, from the downloaded file.') },

  'UnifiConfig.url': { label: L('Adresse', 'Address'), help: L('Die UniFi-OS-Konsole, z. B. https://unifi.example.internal.', 'The UniFi OS console, e.g. https://unifi.example.internal.') },
  'UnifiConfig.api_key': { label: L('API-Schlüssel', 'API key'), help: L('Network → Einstellungen → Control Plane → Integrationen.', 'Network → Settings → Control Plane → Integrations.') },
  'UnifiConfig.site': { label: L('Standort', 'Site'), help: L('Name oder Kurzname des Standorts; der erste heißt „default“.', 'Name or short name of the site; the first one is "default".') },

  'SynologyConfig.url': { label: L('Adresse', 'Address'), help: L('DSM, z. B. https://nas.example.internal:5001.', 'DSM, e.g. https://nas.example.internal:5001.') },
  'SynologyConfig.username': { label: L('Benutzer', 'User name'), help: L('Ein DSM-Konto ohne Zwei-Faktor-Anmeldung; Volumes und Laufwerke sieht nur ein Administrator.', 'A DSM account without two-factor sign-in; only an administrator sees volumes and drives.') },
  'SynologyConfig.password': { label: L('Passwort', 'Password'), help: L('Das Passwort des Kontos, z. B. in der Windows-Anmeldeinformationsverwaltung unter scry/nas.', 'The account\'s password, e.g. in the Credential Manager as scry/nas.') },

  'VaultServerConfig.url': { label: L('Adresse', 'Address'), help: L('z. B. https://vault.example.internal:8200; der Zustand braucht kein Token.', 'e.g. https://vault.example.internal:8200; the state needs no token.') },

  'AuthentikConfig.url': { label: L('Adresse', 'Address'), help: L('z. B. https://auth.example.internal.', 'e.g. https://auth.example.internal.') },
  'AuthentikConfig.token': { label: L('Token', 'Token'), help: L('API-Token (Verzeichnis → Tokens und App-Passwörter, Zweck „API“) eines Benutzers, der Anwendungen und Outposts sehen darf.', 'API token (Directory → Tokens and App passwords, intent "API") of a user who may view applications and outposts.') },

  'UptimeKumaConfig.url': { label: L('Adresse', 'Address'), help: L('z. B. https://status.example.internal; gelesen werden nur öffentliche Statusseiten, ohne Anmeldung.', 'e.g. https://status.example.internal; only public status pages are read, without signing in.') },
  'UptimeKumaConfig.status_pages': { label: L('Statusseiten', 'Status pages'), help: L('Kurznamen der Statusseiten (der letzte Teil ihrer Adresse), z. B. „homelab“.', 'Slugs of the status pages (the last part of their address), e.g. "homelab".') },

  'TraefikConfig.url': { label: L('Adresse', 'Address'), help: L('Dashboard und API, z. B. https://traefik.example.internal.', 'Dashboard and API, e.g. https://traefik.example.internal.') },
  'TraefikConfig.username': { label: L('Benutzer', 'User name'), help: L('Nur wenn die API hinter Basic-Authentifizierung liegt.', 'Only if the API is behind basic authentication.') },
  'TraefikConfig.password': { label: L('Passwort', 'Password'), help: L('Nur zusammen mit dem Benutzer.', 'Only together with the user name.') },
  'TraefikConfig.entry_points': { label: L('Entrypoints', 'Entry points'), help: L('Nur Router dieser Entrypoints, z. B. „websecure“; leer: alle.', 'Only routers of these entry points, e.g. "websecure"; empty: all.') },

  'GiteaConfig.url': { label: L('Adresse', 'Address'), help: L('z. B. https://git.example.internal.', 'e.g. https://git.example.internal.') },
  'GiteaConfig.token': { label: L('Token', 'Token'), help: L('Zugriffstoken mit Leserecht „repository“ (Einstellungen → Anwendungen).', 'Access token with the "repository" read scope (Settings → Applications).') },
  'GiteaConfig.owners': { label: L('Besitzer', 'Owners'), help: L('Benutzer oder Organisationen; leer: alles, was das Token sieht.', 'Users or organisations; empty: everything the token sees.') },

  'GithubConfig.url': { label: L('API-Adresse', 'API address'), help: L('Nur für GitHub Enterprise Server, z. B. https://ghe.example.internal/api/v3; leer: github.com.', 'GitHub Enterprise Server only, e.g. https://ghe.example.internal/api/v3; empty: github.com.') },
  'GithubConfig.token': { label: L('Token', 'Token'), help: L('Fine-grained-Token mit Leserecht auf Metadaten und Actions (oder ein klassisches mit „repo“).', 'Fine-grained token with read access to metadata and Actions (or a classic one with "repo").') },
  'GithubConfig.owners': { label: L('Besitzer', 'Owners'), help: L('Benutzer oder Organisationen; leer: alle, auf die das Token zugreifen darf.', 'Users or organisations; empty: all the token may access.') },
  'TwitchConfig.client_id': { label: L('Client-ID', 'Client ID'), help: L('Von einer eigenen Anwendung auf dev.twitch.tv (Client-Typ „Öffentlich“), kein Geheimnis. Leer: aus dem Standardeintrag, den Castellan aus Vault anlegt. Die Anmeldung folgt unten.', 'From an application of your own on dev.twitch.tv (client type "Public"), not a secret. Empty: from the standard entry Castellan fills from Vault. Signing in follows below.') },
  'TwitchConfig.open_with': { label: L('Enter öffnet', 'Enter opens'), help: L('Womit Enter (und Alt+1–9) einen Kanal öffnet. Fehlt das Programm, öffnet sich die Seite im Browser. Alle Wege stehen auch im Aktionsmenü (Tab).', 'What Enter (and Alt+1–9) opens a channel with. When the program is missing, the page opens in the browser. Every way is also in the action menu (Tab).') },
  'TwitchConfig.ctrl_enter': { label: L('Strg+Enter öffnet', 'Ctrl+Enter opens'), help: L('Dasselbe Programm wie bei Enter öffnet wie Enter, also samt Chat; ein anderes öffnet nur den Kanal.', 'The same program as Enter opens like Enter, chat included; another one opens only the channel.'), unset: L('Zweite Aktion der Liste', 'Second action of the list') },
  'TwitchConfig.shift_enter': { label: L('Umschalt+Enter öffnet', 'Shift+Enter opens'), help: L('Wie bei Strg+Enter.', 'As with Ctrl+Enter.'), unset: L('Dritte Aktion der Liste', 'Third action of the list') },
  'TwitchConfig.click': { label: L('Klick öffnet', 'A click opens'), help: L('Der Klick auf einen Kanal in der Ergebnisliste; wie bei Strg+Enter.', 'A click on a channel in the result list; as with Ctrl+Enter.'), unset: L('Wie Enter', 'Same as Enter') },
  'TwitchConfig.middle_click': { label: L('Mittelklick öffnet', 'A middle click opens'), help: L('Der Klick mit dem Mausrad; wie bei Strg+Enter.', 'A click with the mouse wheel; as with Ctrl+Enter.'), unset: L('Nichts', 'Nothing') },
  'TwitchConfig.chat': { label: L('Chat mitöffnen', 'Open the chat too'), help: L('Der Chat, der mit dem Kanal aufgeht; nicht bei Cavea, das ihn selbst zeigt. Läuft Chatterino schon, holt Scry es nach vorn und legt den Kanalnamen in die Zwischenablage (Chatterino nimmt von außen keinen Kanal an).', 'The chat opened with the channel; not with Cavea, which shows it itself. When Chatterino runs already, Scry brings it to the front and puts the channel name on the clipboard (Chatterino takes no channel from outside).') },
  'TwitchConfig.cavea': { label: L('Cavea', 'Cavea'), help: L('Cavea.exe für „In Cavea öffnen“; leer: im PATH oder im Installationsordner gesucht. Scry übergibt den Kanal, ein laufendes Cavea übernimmt ihn.', 'Cavea.exe for "Open in Cavea"; empty: looked for on PATH or in its install folder. Scry hands over the channel; a running Cavea takes it over.') },
  'TwitchConfig.chatterino': { label: L('Chatterino', 'Chatterino'), help: L('chatterino.exe; leer: im PATH oder im Installationsordner gesucht.', 'chatterino.exe; empty: looked for on PATH or in its install folder.') },
  'TwitchConfig.streamlink': { label: L('Streamlink', 'Streamlink'), help: L('streamlink.exe für „In Streamlink öffnen“; leer: im PATH oder im Installationsordner gesucht.', 'streamlink.exe for "Open in Streamlink"; empty: looked for on PATH or in its install folder.') },

  'Tls.ca_file': { label: L('CA-Datei', 'CA file'), help: L('PEM-Datei mit einer zusätzlichen Zertifizierungsstelle (z. B. der eigenen); der Windows-Zertifikatsspeicher gilt immer.', 'PEM file with an additional CA (e.g. your own); the Windows certificate store always applies.') },
  'Tls.fingerprint_sha256': { label: L('Zertifikat-Fingerabdruck', 'Certificate fingerprint'), help: L('Genau diesem Zertifikat vertrauen (auch selbstsigniert).', 'Trust exactly this certificate (also self-signed).') },
  'Tls.insecure_skip_verify': { label: L('Zertifikat nicht prüfen (unsicher)', 'Skip certificate check (insecure)'), help: L('Jeder im Netzwerk kann dann Zugangsdaten mitlesen; besser den Fingerabdruck verwenden.', 'Anyone in the network can then read credentials; prefer the fingerprint.') },

  'HealthCheck.enabled': { label: L('Prüfen', 'Check'), help: L('Den Dienst in der Statusübersicht prüfen.', 'Check the service in the status hub.') },
  'HealthCheck.path': { label: L('Pfad', 'Path'), help: L('Relativ zur Adresse, z. B. „/api/health“; leer: „/“.', 'Relative to the address, e.g. "/api/health"; empty: "/".') },
  'HealthCheck.expect_status': { label: L('Erwartete Statuscodes', 'Expected status codes'), help: L('Leer: jeder Code 2xx oder 3xx.', 'Empty: any 2xx or 3xx code.') },

  'Update.enabled': { label: L('Automatisch nach Updates suchen', 'Look for updates automatically'), help: L('Ein Prüfintervall nach der letzten Prüfung, auch über Neustarts hinweg, frühestens eine Minute nach dem Start; „Jetzt prüfen“ geht immer.', 'One check interval after the last check, also across restarts, and not before a minute after the start; "Check now" always works.') },
  'Update.channel': { label: L('Kanal', 'Channel'), help: L('Nur Releases oder auch Vorabversionen (Release-Kandidaten); Testbuilds werden nie angeboten.', 'Releases only, or also prereleases (release candidates); test builds are never offered.') },
  'Update.interval_hours': { label: L('Prüfintervall (Stunden)', 'Check interval (hours)'), help: L('Stunden zwischen zwei Prüfungen (1 bis 720).', 'Hours between two checks (1 to 720).') },
  'Ai.enabled': { label: L('KI-Werkzeuge anbieten', 'Offer the AI tools'), help: L('Fragen an Claude Code und Codex im Launcher (Keywords ai, cc, cx).', 'Questions to Claude Code and Codex in the launcher (keywords ai, cc, cx).') },
  'Ai.default_tool': { label: L('Standardprogramm', 'Default program'), help: L('Wen das Keyword „ai“ fragt.', 'Who the keyword "ai" asks.') },
  'Ai.timeout': { label: L('Zeitlimit pro Antwort', 'Time limit per answer'), help: L('Danach wird das Programm beendet (10 s bis 60 min).', 'After this the program is ended (10s to 60m).') },
  'Ai.working_dir': { label: L('Arbeitsordner', 'Working folder'), help: L('Ordner, in dem die Programme laufen; leer: ein leerer Ordner in Scrys Datenordner. Ein eigener Ordner ist nicht leer: Projektdateien der Programme darin (etwa AGENTS.md oder .codex) gelten mit.', 'Folder the programs run in; empty: an empty folder in Scry\'s data folder. A folder of your own is not empty: project files of the programs in it (such as AGENTS.md or .codex) apply as well.') },
  'Ai.keep_sessions': { label: L('Sitzungen behalten', 'Keep sessions'), help: L('Die Programme speichern ihre Sitzung: Rückfragen setzen sie fort, „Im Terminal öffnen“ nimmt sie wieder auf. Aus: Rückfragen schicken den bisherigen Verlauf mit.', 'The programs keep their session: follow-ups continue it, "Open in terminal" resumes it. Off: follow-ups send the earlier exchange along.') },
  'Ai.codex_read_files': { label: L('Codex darf Dateien lesen', 'Codex may read files'), help: L('Codex bekommt seine Shell in der schreibgeschützten Sandbox und kann damit lesen, was dein Konto lesen kann.', 'Codex gets its shell in the read-only sandbox and can read with it what your account can read.') },
  'Ai.claude': { label: L('Claude Code', 'Claude Code'), help: L('Das Programm claude.exe.', 'The program claude.exe.') },
  'Ai.codex': { label: L('Codex', 'Codex'), help: L('Das Programm codex.exe.', 'The program codex.exe.') },
  'AiTool.enabled': { label: L('Anbieten', 'Offer'), help: L('Im Launcher anbieten (Keyword cc bzw. cx).', 'Offer it in the launcher (keyword cc or cx).') },
  'AiTool.path': { label: L('Programm', 'Program'), help: L('Pfad der .exe; leer: im PATH suchen. Skripte (.cmd, .ps1) startet Scry nie.', 'Path of the .exe; empty: looked for on PATH. Scry never starts scripts (.cmd, .ps1).') },
  'AiTool.model': { label: L('Modell', 'Model'), help: L('Wird an das Programm weitergegeben; leer: dessen eigene Wahl.', 'Passed to the program; empty: its own choice.') },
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
  'Backdrop.none': L('Deckend', 'Opaque'),
  'Backdrop.mica': L('Mica', 'Mica'),
  'Backdrop.acrylic': L('Acryl', 'Acrylic'),
  'Backdrop.blur': L('Weichzeichner', 'Blur'),
  'ConfirmPolicy.dangerous': L('nur gefährlichen Aktionen', 'dangerous actions only'),
  'ConfirmPolicy.changes': L('allen Änderungen', 'every change'),
  'ConfirmPolicy.never': L('nie (nicht empfohlen)', 'never (not recommended)'),
  'VaultAuthMethod.token': L('Token', 'Token'),
  'VaultAuthMethod.approle': L('AppRole', 'AppRole'),
  'TwitchPlayer.browser': L('Browser', 'Browser'),
  'TwitchPlayer.streamlink': L('Streamlink', 'Streamlink'),
  'TwitchPlayer.cavea': L('Cavea', 'Cavea'),
  'TwitchChat.none': L('Keinen', 'None'),
  'TwitchChat.browser': L('Twitch-Chat im Browser', "Twitch's chat in the browser"),
  'TwitchChat.chatterino': L('Chatterino', 'Chatterino'),
  'AccessMode.full': L('Vollzugriff', 'Full access'),
  'AccessMode.read-only': L('Nur lesen', 'Read-only'),
  'UpdateChannel.stable': L('Releases', 'Releases'),
  'UpdateChannel.prerelease': L('Vorabversionen', 'Prereleases'),
  'AiToolKind.claude': L('Claude Code', 'Claude Code'),
  'AiToolKind.codex': L('Codex', 'Codex'),
};

/** The entry of a field: its type's own, else the common one of integration entries. */
function entry(type: string, key: string): Entry | undefined {
  return fields[`${type}.${key}`] ?? (type.endsWith('Config') ? fields[`Integration.${key}`] : undefined);
}

export function fieldLabel(type: string, key: string, lang: Lang): string {
  return entry(type, key)?.label[lang] ?? key.replaceAll('_', ' ');
}

export function fieldHelp(type: string, key: string, lang: Lang, fallback?: string): string | undefined {
  const own = entry(type, key)?.help?.[lang];
  if (own) return own;
  // Schema descriptions are English: never mixed into the German interface.
  return lang === 'en' ? fallback : undefined;
}

/** What an optional choice left empty does, where the field says so; else `undefined`. */
export function fieldUnset(type: string, key: string, lang: Lang): string | undefined {
  return entry(type, key)?.unset?.[lang];
}

export function optionLabel(type: string, value: string, lang: Lang): string {
  return options[`${type}.${value}`]?.[lang] ?? value;
}

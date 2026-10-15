# Review Phase 2 – Launcher shell (Versuch 1)

**Note: 7.6 / 10** — NICHT BESTANDEN (Schwelle 8.5)

Geprüfter Stand: `main`, Commit `8a14a19` (Phase 2 aus `0e5d9bb`, `afd0210`, `8a14a19`), dazu die
Nachbesserungen von Phase 1 (`64e90b4..4e984b9`).

## Zusammenfassung

Die Launcher-Schale steht auf einem soliden Fundament. Die Windows-Schicht `crates/win` ist
sorgfältig gebaut: Ein eigener Hotkey-Thread mit synchroner Rückmeldung bei Konflikten, Shell-Aufrufe
auf einem STA-Thread mit Zeitlimit, ein Zwischenablage-Schutz für den Verlauf, Autostart über
`Run` unter Beachtung von `StartupApproved`, Vollbild-Erkennung, Platzierung pro Monitor/DPI. Jeder
`unsafe`-Block hat einen SAFETY-Kommentar. Die Tauri-App ist wirklich nur Klebstoff, Aktionen laufen
weiter ausschließlich über die Engine. CSP, `freezePrototype` und `withGlobalTauri: false` sind
streng gesetzt, und die Markdown-Vorschau wird mit DOMPurify bereinigt (Links werden zu Text,
Bilder fallen weg). Das kommentarerhaltende Editieren mit atomarem Schreiben, `.bak` und Prüfung
vor dem Schreiben ist eine gute Lösung. Alle Prüfläufe sind grün: `npm run check`, 34 Vitest-Tests,
Build, `cargo fmt`, `clippy -D warnings`, alle Rust-Tests und `cargo deny`. Ein Start der App mit
isolierter Konfiguration hat funktioniert: Fenster, Tray, Single Instance mit `--settings`,
Live-Reload und das Abweisen von ungültigem TOML.

Für „Enterprise-Qualität mit allen Komfortfunktionen“ reicht der Stand noch nicht:

- **Autostart funktioniert nicht wie eingestellt** (P2-H1). `general.autostart` wird nur beim
  Programmstart abgeglichen. Der Schalter unter „Über“ schreibt an der Konfiguration vorbei, der
  nächste Start dreht ihn wieder zurück.
- **Die Sprache wird nicht reaktiv übernommen** (P2-M1). Englische Nutzer sehen Navigation und
  Seitentitel der Einstellungen auf Deutsch.
- **Die Befehle der Web-View sind nicht eingegrenzt** (P2-M2). Jedes Fenster kann alle
  Credential-Manager-Einträge des Nutzers auflisten, überschreiben und löschen.
- **Ein gehaltenes Enter bestätigt gefährliche Aktionen** (P2-M3).
- Dazu kommen: eine abgebrochene Suche bleibt nach dem Wiederöffnen „ladend“ (P2-M4), „System“-Theme
  und Akzent folgen Windows nicht live (P2-M5), Backend-Meldungen gibt es nur auf Englisch (P2-M6),
  die App-Schicht hat kaum Tests (P2-M7), und ungespeicherte Einstellungen gehen beim Schließen
  ohne Warnung verloren (P2-M8).

Die Nachbesserungen aus Phase 1 (P1v2-*) sind alle wirksam (siehe Tabelle).

## Nachprüfung Phase 1 (P1v2-*, Diff `64e90b4..4e984b9`)

| Befund | Status | Nachweis |
|---|---|---|
| P1v2-M1 Debug-Log vor Redaktion | behoben | `crates/net/src/client.rs:314-320`: `scrub` vor `tracing::debug!`; Test `crates/core/tests/review_phase1_v2.rs::net_debug_log_does_not_contain_echoed_secret` (Tracing-Capture) besteht. Restpfad `client.rs:266` (Builder-Fehler ohne `scrub`) geprüft: reqwest 0.13 nimmt die URL nicht auf, eigener Test `net_builder_error_does_not_contain_the_query_secret` besteht. |
| P1v2-N1 Kürzen vor Redigieren | behoben | `error.rs:94-95`: `redact::truncate(redact::text(…))`; die Kürzungen in `body_message`/`connect_detail`/`chain_text` sind entfernt; Tests `redaction_happens_before_shortening` und der übernommene Reviewer-Test bestehen. `inspect` kürzt über `redact(&[])` (`tls.rs:320`). |
| P1v2-N2 Credential-Header bei Redirects | behoben | `client.rs:131-147`: Eigene Redirect-Policy, folgt nur demselben Ursprung (Schema, Host, Port), sonst wird die 3xx-Antwort zurückgegeben. Test `redirects_follow_only_the_same_origin` prüft, dass das fremde Ziel nie aufgerufen wird (`expect(0)`). |
| P1v2-N3 Abgeschaltete Provider führen aus | behoben | `crates/core/src/engine.rs:407` (`&& r.enabled`), Test `engine_disabled_provider_results_do_not_run`. |
| P1v2-N4 Rohtext an die Shell | behoben | `engine.rs` `open_target`: Entfernte Provider öffnen `Url::parse(target).into()`; Test `engine_remote_open_runs_the_validated_address`. |
| P1v2-N5 Audit ohne History | behoben | `audit_start` gibt `Err` zurück (→ `AuditUnavailable`); Test `engine_audit_without_history_does_not_run`. In der App fällt `History::open` auf eine In-Memory-Datenbank zurück (`app/src/lib.rs:99-110`); erst wenn auch die fehlt, laufen ändernde Aktionen (auch `>`-Befehle, siehe P2-N12) nicht. |
| P1v2-N6 Zitate in Diagnosen | behoben | `load.rs` `strip_quoted` für Parser-Meldungen, `secret_ref.rs` `SCHEME_TYPOS`-Liste statt „≤ 12 Buchstaben“; `Sommer:2024` → `Plaintext`. Test `config_large_numeric_secret_is_not_echoed` besteht. |
| P1v2-N7 AppRole-Body | behoben (Doku angepasst) | `vault.rs:298-311` serialisiert direkt aus geliehenen Strings; SECURITY.md und architecture.md nennen die Grenze (Puffer im HTTP-Stack). |
| P1v2-N8 Unbegrenzte Secret-Liste | behoben | Benannte Slots (`set_secret`, je Header ein Slot), `MAX_SECRETS = 64` mit Verdrängung unbenannter Einträge (`client.rs:89-198`). |
| P1v2-N9 Testlücken | behoben | Reviewer-Tests inhaltlich unverändert als `crates/core/tests/review_phase1_v2.rs` übernommen (nur Umbenennung `befund_` → normal und ein angepasster Kommentar beim Redirect-Test), neue Tests zu Halbwertszeit, Token-Ablauf und `maintain`. Alle 11 bestehen. |

Kleinigkeit: In `docs/reviews/README.md` stand ein PowerShell-Rest (`` `n ``) in der Zeile zu
P1v2-N9; mit diesem Review korrigiert.

## Bewertung nach Kriterien

| Kriterium | Gewicht | Teilnote | Begründung |
|---|---|---|---|
| Korrektheit & Robustheit | 30 % | 7.4 | Fenster-/Fokus-Logik, Hotkey-Thread → Main-Thread, Generationen gegen veraltete Updates und atomares Speichern sind korrekt. Abzüge: Autostart-Abgleich (H1), nicht reaktive Sprache (M1), Bestätigung per Tastenwiederholung (M3), hängender „pending“-Zustand (M4), verlorener Hotkey nach fehlgeschlagener Neuregistrierung (N1), doppelte Schlüssel (N3), Randfälle in `edit.rs` (N4). |
| Feature-Vollständigkeit | 20 % | 7.8 | Alle Bausteine des Phasenumfangs sind vorhanden und weitgehend bedienbar. Es fehlen: Live-Theme „System“ (M5), vollständige Übersetzung (M6), Schutz ungespeicherter Änderungen (M8). Die Vorschau ist mit der Standardbreite nie sichtbar (N10). |
| Sicherheit | 15 % | 7.6 | CSP, Sanitisierung, Engine-Policy und Secrets-Behandlung sind gut. Abzüge: keine Fensterbindung und keine Präfixprüfung der Credential-Befehle, beliebige TLS-Ziele aus der Web-View (M2); gehaltenes Enter bestätigt gefährliche Aktionen (M3). |
| Testqualität & Abdeckung | 15 % | 7.2 | Gute Vitest-Tests für Logik, Diff, Schema, Hotkey-Aufnahme, Launcher und Settings, Win32-Tests mit echter API. Die App-Schicht hat nur 3 Tests (M7); Seiten wie Integrationen, Credentials, Vault und About, das Aktionspanel und der Sprachwechsel sind ungetestet; ein Settings-Test besteht nur dank Modulzustand aus dem vorherigen Test. |
| Codequalität & Architektur | 10 % | 8.2 | Klare Schichten, gut kommentiert, kleine Module. Abzüge: zwei Quellen der Wahrheit für Autostart, nicht reaktiver i18n-Zustand, indexbasierter UI-Zustand (N5), synchrone Befehle mit Blockiergefahr auf dem Hauptthread (N13). |
| Dokumentation | 10 % | 8.0 | `launcher.md` und `settings.md` stimmen weitgehend mit dem Code überein (Tasten, Befehle, Bestätigung, Tray, Speichern). Abweichungen: Prüfung vor dem Speichern (N4), Vault-Check (N5), veraltete „*(phase 2)*“-Marker und Animationsversprechen, `fatal`-Kommentar (N6, N11). |

**Rechnung:** 0.30 · 7.4 + 0.20 · 7.8 + 0.15 · 7.6 + 0.15 · 7.2 + 0.10 · 8.2 + 0.10 · 8.0
= 2.22 + 1.56 + 1.14 + 1.08 + 0.82 + 0.80 = **7.62 → 7.6**

## Befunde

### Hoch

#### P2-H1 – Autostart folgt der Einstellung nicht; zwei widersprüchliche Schalter

- Datei:Zeile: `app/src/lib.rs:200` und `:271-290` (`sync_autostart` nur in `setup`),
  `app/src/reload.rs:15-37` (`apply` ohne Abgleich), `app/src/commands.rs:181-186`
  (`autostart_set` schreibt nur die Registry), `ui/src/settings/pages/About.svelte:40-47`.
- Beschreibung: `general.autostart` („Mit Windows starten“ unter Allgemein) wird nur beim
  Programmstart mit `HKCU\…\Run` abgeglichen. Speichern im Einstellungsfenster oder Live-Reload
  ändern die Registry nicht. Unter „Über“ gibt es einen zweiten Schalter, der direkt die Registry
  setzt, die Konfiguration aber nicht ändert. Beim nächsten Start überschreibt `sync_autostart`
  diese Wahl wieder.
- Auswirkung: Wer Autostart einschaltet und speichert, bekommt keinen Eintrag; Scry startet bei der
  nächsten Anmeldung nicht und kann den Eintrag deshalb auch nicht nachholen. Wer ihn unter „Über“
  ausschaltet, während `general.autostart = true` gilt, bekommt ihn beim nächsten manuellen Start
  stillschweigend zurück; umgekehrt löscht der Start nach einer Anmeldung einen per „Über“ gesetzten
  Eintrag. Die zugesagte Funktion „Autostart“ verhält sich damit falsch, und die Wahl des Nutzers
  wird nicht respektiert.
- Vorschlag: Eine Quelle der Wahrheit: `reload::apply` ruft `sync_autostart` auf, wenn sich
  `general.autostart` geändert hat. Der „Über“-Schalter entfällt oder schreibt über `settings_save`
  in die Konfiguration. Den Zustand `disabled-by-user` auch unter Allgemein anzeigen. Test mit einer
  injizierbaren Autostart-Schnittstelle.

### Mittel

#### P2-M1 – Sprache wird nicht reaktiv übernommen (Einstellungen zeigen Englischnutzern Deutsch)

- Datei:Zeile: `ui/src/lib/i18n.ts:75-83` (`let current` ist kein `$state`),
  `ui/src/settings/texts.ts` (`tx`), `ui/src/settings/Settings.svelte:153-166` (Navigation, `<h1>`),
  `ui/src/settings/Field.svelte:17` (`$derived(language())` ohne reaktive Quelle),
  `ui/src/launcher/Launcher.svelte:270` (`aria-label`).
- Beschreibung: `t`/`tx` lesen eine einfache Modulvariable. Svelte rechnet Ausdrücke, die nur
  davon abhängen, nie neu. Beim Start rendern beide Fenster synchron mit dem Startwert `'de'`;
  `setLanguage(ui.language)` kommt erst mit der IPC-Antwort. Was schon gerendert ist, bleibt
  deutsch: die Navigation, der Seitentitel und das `aria-label` des Suchfelds. Ein Sprachwechsel zur
  Laufzeit erreicht auch bereits gerenderte Feldbeschriftungen und Fußzeilen nicht. Dass der
  bestehende Settings-Test „Appearance“ findet, liegt nur am Modulzustand, den der vorige Test
  hinterlassen hat.
- Auswirkung: Bei `language = "system"` auf englischem Windows erscheint das Einstellungsfenster
  gemischt deutsch/englisch; Sprachwechsel greifen nur teilweise. Belegt durch
  `befund_settings_navigation_follows_the_language_of_the_backend` und
  `befund_launcher_search_box_label_follows_the_language`.
- Vorschlag: Die Sprache als `$state` in einem `.svelte.ts`-Modul halten (oder Store/Context) und
  `t`/`tx` davon abhängig machen; alternativ erst nach `uiState()` mounten. Test: Komponenten in
  frischem Modulzustand mit `en` rendern und die Sprache zur Laufzeit wechseln.

#### P2-M2 – Befehle der Web-View ohne Fensterbindung; Credential-Befehle ohne Präfixbindung

- Datei:Zeile: `app/capabilities/default.json:5-6`, `app/build.rs:1-3` (kein `AppManifest`),
  `app/src/lib.rs:156-178`, `app/src/commands.rs:188-211` (`secrets_list/set/delete`), `:224-230`
  (`certificate_inspect`), `:165-179` (`settings_save`); `crates/secrets/src/credman.rs:290`
  (leerer Präfix = alle Einträge).
- Beschreibung: Alle 21 Befehle stehen beiden Fenstern offen, also auch dem Launcher, der Daten
  fremder Systeme anzeigt. `secrets_list(prefix)` liefert bei `""` Ziel, Benutzername und Kommentar
  **aller** generischen Credentials des Nutzers. `secrets_set` und `secrets_delete` akzeptieren
  beliebige Ziele (z. B. `git:https://github.com`). `certificate_inspect` baut TLS-Verbindungen zu
  beliebigen Hosts und Ports auf, `settings_save` schreibt beliebige Konfiguration. Auch das
  Einstellungsfenster selbst legt über „Wert speichern …“ Einträge ohne `scry/`-Präfix an
  (`Field.svelte:66-77`), die die Credentials-Seite danach nicht mehr anzeigt.
- Auswirkung: SECURITY.md begründet die Sicherheit damit, dass eine kompromittierte Web-View
  nichts Beliebiges auslösen kann. Für Programme stimmt das, für Zugangsdaten nicht: Auflisten,
  Ersetzen oder Löschen fremder Anmeldedaten, Port-Scan im LAN. Eine konkrete XSS-Lücke wurde nicht
  gefunden (Svelte maskiert, DOMPurify, CSP `script-src 'self'`); es geht um Verteidigung in der
  Tiefe.
- Vorschlag: Ein `AppManifest` mit Befehls-Permissions; Launcher-Capability nur mit Such-,
  Ausführungs- und Fensterbefehlen, Settings-Capability mit dem Rest. Credential-Befehle auf
  `scry/` (oder auf in der Konfiguration referenzierte Ziele) beschränken und im Backend prüfen;
  `certificate_inspect` nur für `https`-URLs bekannter Einträge.

#### P2-M3 – Gehaltenes Enter bestätigt eine gefährliche Aktion

- Datei:Zeile: `ui/src/launcher/Launcher.svelte:127-132` (kein `e.repeat`, keine Mindestzeit).
- Beschreibung: Das erste Enter löst `ConfirmationRequired` aus. Jedes weitere `keydown`,
  auch die automatische Tastenwiederholung, bestätigt sofort mit dem Token. Während die Antwort
  aussteht, starten Wiederholungen weitere Ausführungsversuche.
- Auswirkung: Wer Enter etwas zu lange hält oder doppelt drückt, stoppt bzw. startet ein System
  neu, ohne den Hinweis gelesen zu haben; die Zweistufigkeit wird ausgehebelt. Belegt durch
  `befund_holding_enter_does_not_confirm_a_dangerous_action`.
- Vorschlag: `e.repeat` ignorieren, die Bestätigung erst nach einem `keyup` von Enter plus ~300 ms
  scharf schalten, solange eine Ausführung läuft nichts Neues starten; für `dangerous` ggf. eine
  eigene Taste (z. B. `Ctrl+Enter`) oder das Tippen des Namens.

#### P2-M4 – Nach Ausblenden abgebrochene Suche bleibt „ladend“; kein Neuladen beim Wiederöffnen

- Datei:Zeile: `app/src/launcher.rs:131-142` (`engine.cancel()`), `crates/core/src/engine.rs:353-357`
  und `:808-810` (kein abschließendes Update nach Abbruch), `ui/src/launcher/Launcher.svelte:215-225`.
- Beschreibung: Beim Ausblenden wird die laufende Suche abgebrochen, ein `done`-Update kommt nicht
  mehr. Wird der Launcher innerhalb von 60 s wieder geöffnet (`reset = false`), behält die
  Oberfläche das alte Update: Provider stehen auf `pending`, der Spinner dreht weiter, und es wird
  nicht neu gesucht. Entfernte Ergebnisse kommen nie an, angezeigte Zustände (z. B. VM-Status) sind
  veraltet.
- Auswirkung: Gering, solange es nur lokale Provider gibt (Phase 2). Ab Phase 4 (entfernte Systeme
  mit Debounce) ist es ein sichtbarer Fehler im Kernablauf. Belegt durch
  `befund_reopening_after_a_cancelled_search_does_not_spin_forever`.
- Vorschlag: Beim Wiederöffnen ohne Reset die aktuelle Anfrage erneut suchen (Auswahl über
  `keepSelection` halten), oder `cancel` schickt ein abschließendes Update mit Status `cancelled`.

#### P2-M5 – Theme „System“ und Akzentfarbe folgen Windows nicht live

- Datei:Zeile: `app/src/appearance.rs:34-43` (Systemwerte nur bei `ui_state`), `app/src/lib.rs:221-249`
  (kein `WindowEvent::ThemeChanged`, kein `WM_SETTINGCHANGE`), `crates/win/src/theme.rs`.
- Beschreibung: Hell/Dunkel, Akzent, Animationseinstellung und Anzeigesprache werden nur beim Start
  und beim Neuladen der Konfiguration gelesen. Schaltet der Nutzer Windows auf Hell oder ändert den
  Akzent, bleibt Scry bis zum nächsten Reload im alten Zustand; die Mica-Fenster mischen dann
  Systemhintergrund und App-Theme.
- Auswirkung: Die Phasenzusage „Themes (hell/dunkel/System)“ ist nur halb erfüllt; gerade
  zeitgesteuertes Umschalten (Auto Dark Mode) fällt auf.
- Vorschlag: `ThemeChanged` bzw. `WM_SETTINGCHANGE` („ImmersiveColorSet“) auswerten und
  `config-changed` mit neu aufgelöstem `UiState` senden.

#### P2-M6 – Übersetzung unvollständig: Backend-Meldungen und Teile der Oberfläche nur englisch

- Datei:Zeile: `app/src/commands_app.rs:41`, `:44`, `:57` („Configuration reloaded“, „History
  cleared“ …), `crates/win/src/hotkey.rs:26-33` (in den deutschen Satz „Tastenkürzel nicht
  verfügbar: … is already used by another program“ eingesetzt), `crates/config/src/edit.rs:58-71`
  (Speicherfehler), `crates/win/src/shell.rs` (Plattformfehler), `ui/src/settings/labels.ts:116-117`
  (englische Schema-Beschreibungen als Hilfetext), `ui/src/settings/pages/Providers.svelte:42-43`
  („off“, „read-only“), `ui/src/launcher/Launcher.svelte:276` und `Preview.svelte:8`,
  `Settings.svelte:153`, `Field.svelte:163` (`aria-label`s), `app/src/tray.rs:15` (Tray-Sprache nur
  beim Start).
- Beschreibung: Toasts nach `>reload`/`>clear-history`, Hotkey-Konflikte, Speicher- und
  Plattformfehler sowie viele Hilfetexte erscheinen in der deutschen Oberfläche englisch oder
  gemischt; das Tray-Menü wechselt die Sprache nicht.
- Auswirkung: „Deutsch/Englisch“ ist Teil des Phasenumfangs; die Oberfläche wirkt unfertig.
- Vorschlag: Meldungen als Codes mit Parametern liefern (wie `ExecError`) und im UI übersetzen;
  für alle Felder deutsche Hilfetexte; Tray bei `config-changed` neu beschriften.

#### P2-M7 – App-Schicht und mehrere UI-Seiten ohne Tests

- Datei:Zeile: `app/src/*.rs` (3 Tests: Argumente und Appearance), `ui/src/settings/pages/*.svelte`,
  `ui/src/launcher/ActionPanel.svelte`, `ui/src/settings/Field.svelte`; `ui/src/settings/Settings.test.ts:72`.
- Beschreibung: Nicht getestet sind `reload::apply` (Engine, Secrets, Provider, Hotkey,
  Ereignis), der Autostart-Abgleich, `settings_save` → Reload, die Built-in-Provider (`>`, `?`) und
  der Ablauf von `launcher::show`/`hide` (reset nach 60 s, Fokus-Settle). Auf der UI-Seite fehlen
  Tests für das Aktionspanel (Filtern, Enter, Tab/Esc), die Hotkey-Aufnahme im Feld, die
  Credentials-, Integrations-, Vault- und Über-Seite sowie den Sprachwechsel. Der Test „shows why a
  change was refused“ findet den Navigationspunkt „Appearance“ nur, weil der vorige Test die Sprache
  gesetzt hat.
- Auswirkung: H1, M1, M3 und M4 wären mit naheliegenden Tests aufgefallen.
- Vorschlag: Die Fensterlogik hinter kleine Traits legen (wie `Platform`) und `reload`, `builtin`
  und den Autostart-Abgleich ohne Fenster testen; Komponententests je Settings-Seite; Reviewer-Tests
  übernehmen.

#### P2-M8 – Einstellungen: ungespeicherte Änderungen gehen still verloren, Konflikte mit Handänderungen

- Datei:Zeile: `ui/src/settings/Settings.svelte:139-143`, `app/src/commands_app.rs:70-106` (kein
  Schließschutz), `ui/src/settings/diff.ts:68-76` (indexbasierte Operationen),
  `crates/config/src/edit.rs:118-143` (keine Versionsprüfung).
- Beschreibung: Das Schließen des Fensters mit ungespeicherten Änderungen verwirft diese ohne
  Rückfrage. Wird `scry.toml` von Hand geändert, während Änderungen offen sind, lädt das Fenster
  nicht neu (richtig), zeigt aber keinen Hinweis. Ein späteres Speichern wendet indexbasierte
  Operationen auf eine inzwischen andere Datei an (z. B. „Eintrag 2 entfernen“ trifft dann einen
  anderen Dienst).
- Auswirkung: Datenverlust bei Eingaben; im Konfliktfall falsche Änderungen an der Konfiguration.
- Vorschlag: Bei `CloseRequested` mit offenen Änderungen fragen (`Speichern/Verwerfen/Abbrechen`);
  `settings_load` liefert einen Hash der Datei, `settings_save` lehnt bei Abweichung ab und das UI
  bietet „Neu laden“ an.

### Niedrig

#### P2-N1 – Fehlgeschlagene Neuregistrierung gibt den bisherigen Hotkey frei

- Datei:Zeile: `crates/win/src/hotkey.rs:135-144`, `app/src/reload.rs:26`.
- Beschreibung/Auswirkung: Vor der neuen Registrierung wird die alte abgemeldet. Ist die neue
  Kombination belegt, hat Scry gar keinen Hotkey mehr (nur noch Tray). Außerdem meldet jede
  Konfigurationsänderung, auch ein Theme-Wechsel, den Hotkey ab und wieder an. Belegt durch
  `befund_failed_reregistration_keeps_the_previous_hotkey`.
- Vorschlag: Neu unter einer Hilfs-ID registrieren und erst bei Erfolg tauschen; nur bei
  geändertem Hotkey neu registrieren.

#### P2-N2 – `Ctrl+Enter`/`Shift+Enter` führt ohne zweite/dritte Aktion die Standardaktion aus

- Datei:Zeile: `ui/src/launcher/Launcher.svelte:151`.
- Beschreibung/Auswirkung: Der Rückfall `?? actions[0]` widerspricht `launcher.md:18` und kann eine
  nicht gewollte (ggf. ändernde) Standardaktion auslösen. Belegt durch
  `befund_ctrl_enter_without_second_action_does_not_run_the_default`.
- Vorschlag: Ohne passende Aktion nichts tun (ggf. kurzer Hinweis).

#### P2-N3 – Doppelte Schlüssel in `#each`-Blöcken werfen Ausnahmen

- Datei:Zeile: `ui/src/launcher/ResultRow.svelte:46` (`badge.text`),
  `ui/src/launcher/ActionPanel.svelte:58` (`action.id`), `ui/src/settings/Field.svelte:179` (Listenwert).
- Beschreibung/Auswirkung: Svelte 5 wirft auch im Release-Build `each_key_duplicate`. Zwei
  gleichlautende Badges eines Systems lassen die Zeile ohne Badges zurück und erzeugen eine
  ungefangene Ausnahme; doppelte Aktions-IDs oder `aliases = ["a", "a"]` aus der Hand-Konfiguration
  wirken genauso. Daten fremder Systeme dürfen die Oberfläche nicht stören. Belegt durch
  `befund_duplicate_badges_do_not_break_the_result_list`.
- Vorschlag: Nach Index schlüsseln oder in der Engine deduplizieren (Aktions-IDs, Badges).

#### P2-N4 – Randfälle beim Editieren von `scry.toml`

- Datei:Zeile: `crates/config/src/edit.rs:240` (Inline-Arrays), `:90-111` (Zeilenenden), `:138`
  (Fehlerzählung); `docs/settings.md:11`.
- Beschreibung/Auswirkung: (a) Einträge in gültiger Inline-Schreibweise
  (`services = [{ … }]`) lassen sich nicht bearbeiten, jede Feldänderung scheitert mit „cannot set
  a key inside an inline array element“. (b) Eine CRLF-Datei (Notepad) wird beim Speichern komplett
  auf LF umgestellt. (c) Es wird nur die Zahl der Fehler verglichen: Wer einen Fehler behebt und
  zugleich einen neuen einführt, speichert eine ungültige Einstellung, entgegen `settings.md`.
  Belegt durch `befund_edit_field_of_inline_array_entry`, `befund_edit_keeps_crlf_line_endings`,
  `befund_save_refuses_a_new_error_even_if_another_is_fixed`.
- Vorschlag: Inline-Tabellen in Arrays wie Tabellen behandeln; Zeilenende der Datei erkennen und
  beibehalten; neue Fehler über (Pfad, Meldung) bestimmen statt über die Anzahl.

#### P2-N5 – Indexbasierter Zustand und Prüfungen gegen den gespeicherten Stand

- Datei:Zeile: `ui/src/settings/pages/Integrations.svelte:19`, `:43-47`, `:71`;
  `ui/src/settings/pages/Vault.svelte:17-23`; `docs/settings.md:26`.
- Beschreibung/Auswirkung: Zertifikatsergebnisse hängen am Index. Nach dem Entfernen eines
  Eintrags oder einer URL-Änderung zeigt eine Karte das Zertifikat eines anderen Hosts, und „Diesem
  Zertifikat vertrauen“ pinnt den falschen Fingerabdruck (die Verbindung schlägt dann fehl). „Verbindung
  prüfen“ für Vault prüft die gespeicherte, nicht die gerade bearbeitete Konfiguration, ohne
  Hinweis darauf.
- Vorschlag: Ergebnisse an die URL binden und bei Änderung verwerfen; `vault_health` mit den
  Entwurfswerten aufrufen oder den Knopf bis zum Speichern deaktivieren.

#### P2-N6 – Startfehler im Release-Build unsichtbar

- Datei:Zeile: `app/src/lib.rs:42-46`, `app/src/main.rs:2`.
- Beschreibung/Auswirkung: Der Kommentar verspricht eine Messagebox, `fatal` schreibt aber nur nach
  `stderr`, und das gibt es im Release (`windows_subsystem = "windows"`) nicht. Fehlt etwa die
  WebView2-Runtime, sieht der Nutzer nichts.
- Vorschlag: `MessageBoxW` (in `scry-win`) im Release-Build.

#### P2-N7 – Fehlende Rückmeldungen in den Einstellungen

- Datei:Zeile: `ui/src/settings/pages/About.svelte:25-28` (keine Fehlerbehandlung, „✓“),
  `ui/src/settings/pages/Diagnostics.svelte:12` (Neu laden ohne Ergebnis),
  `ui/src/settings/Field.svelte:66-77` (Meldung bleibt stehen), `Settings.svelte:100` (Warnungen nur
  als Zahl).
- Vorschlag: Ergebnis und Fehler jeder Aktion übersetzt anzeigen; Warnungen nach dem Speichern
  auflisten.

#### P2-N8 – Barrierefreiheit: Lücken jenseits der Grundstruktur

- Datei:Zeile: `ui/src/launcher/Launcher.svelte:332` (Grund eines Quellenfehlers nur per `title`),
  `:281-289` / `:326-343` (keine `aria-live`-Ansage der Trefferzahl), `:413-426` (kein
  `:focus-visible` am Einstellungsknopf), `ui/src/settings/Field.svelte:107` (Pflichtfeld nur
  optisch, kein `aria-required`).
- Beschreibung: Combobox/Listbox/`aria-activedescendant` und `alertdialog` sind gut umgesetzt. Die
  genannten Stellen sind mit Tastatur oder Screenreader aber nicht erreichbar bzw. werden nicht
  angesagt.
- Vorschlag: Fehlerursache als Text (z. B. im Aktionspanel oder per `Ctrl+I`), `aria-live="polite"`
  für die Trefferzahl, Fokusrahmen, `aria-required`.

#### P2-N9 – Fokus- und Vollbild-Heuristik

- Datei:Zeile: `crates/win/src/focus.rs:78-82` (Alt-Tastendruck), `:139-149`.
- Beschreibung/Auswirkung: Das eingeschleuste Alt kann in der vorherigen Anwendung die Menüleiste
  aktivieren (klassische Win32-Apps, Explorer). Ein maximiertes Fenster ohne `WS_CAPTION`
  (eigene Titelleisten) bei automatisch ausgeblendeter Taskleiste gilt als Vollbild, dann wird der
  Hotkey ignoriert.
- Vorschlag: Statt Alt eine nicht belegte virtuelle Taste senden (oder Alt nur dann, wenn
  `GetAsyncKeyState` zeigt, dass Alt ohnehin gedrückt ist); für die Erkennung
  zusätzlich `WS_EX_TOOLWINDOW`/DWM-Cloaking und den Zustand `IsZoomed` berücksichtigen.

#### P2-N10 – Vorschau mit Standardbreite nie sichtbar; Fensterverhalten

- Datei:Zeile: `ui/src/launcher/Launcher.svelte:36` (`windowWidth >= 900`, Standard `width = 760`),
  `app/src/commands_app.rs:92-99` (Einstellungsfenster ohne `center()`/Monitorwahl),
  `app/src/launcher.rs:158-182` (kein deckender Rückfall, wenn `set_effects` scheitert, z. B. Windows 10).
- Beschreibung: Die zugesagte Vorschau erscheint nur, wenn der Nutzer die Breite auf mindestens 900
  erhöht. Das Einstellungsfenster öffnet an der Standardposition. Im Testlauf ohne Desktop hatte
  es nur 470 × 170 Pixel Client-Fläche, trotz `min_inner_size(760, 520)`; mit echtem Desktop nicht
  verifiziert.
- Vorschlag: Vorschau unterhalb der Liste oder umschaltbar (`Ctrl+P`/`Space`); Fenster zentriert
  auf dem Monitor des Launchers öffnen; bei fehlendem Effekt `data-backdrop="none"` setzen.

#### P2-N11 – Doku-Abweichungen

- Datei:Zeile: `docs/architecture.md:15`, `:22`, `:43`, `:47`, `:141` (Marker „*(phase 2)*“ für
  Umgesetztes, laut `:9` nur für Künftiges gedacht), `crates/config/src/model.rs:176` /
  `docs/configuration.md:80` (Animationen beim Ein-/Ausblenden gibt es nicht), `docs/launcher.md`
  (`hide_on_blur` und der Rückfall der Vorschau unerwähnt), `docs/settings.md:11` (siehe N4c),
  `docs/settings.md:26` (siehe N5).
- Vorschlag: Marker entfernen, Versprechen an den Code anpassen.

#### P2-N12 – `>`-Befehle füllen das Audit-Log; „Beenden“ bleibt „begonnen“

- Datei:Zeile: `app/src/builtin.rs:46`, `:134`, `:147`; `crates/core/src/engine.rs:447`.
- Beschreibung/Auswirkung: Jedes `invoke` wird protokolliert. Auch „Einstellungen öffnen“ oder
  „Neu laden“ erzeugen Audit-Einträge, und „Beenden“ beendet den Prozess vor `audit_finish`
  (Eintrag bleibt `started`). Ohne History-Datenbank sind diese Befehle sogar gesperrt. Das
  Audit-Log soll Änderungen an Systemen zeigen.
- Vorschlag: App-Befehle nicht als Provider-`invoke`, sondern als eigene, nicht protokollierte
  Aktionsart behandeln, oder `ProviderInfo` als „lokal/auditfrei“ kennzeichnen.

#### P2-N13 – Synchrone Befehle auf dem Hauptthread

- Datei:Zeile: `app/src/commands.rs:252-271` (`open_location` wartet bis zu 15 s auf den
  Shell-Thread), `:232-239` (`audit_entries` bis 5000 Zeilen), `:165-179`, `:241-249`.
- Beschreibung/Auswirkung: Tauri führt Befehle ohne `async` auf dem Hauptthread aus. Eine hängende
  Shell-Erweiterung friert dann beide Fenster und den Tray bis zu 15 s ein.
- Vorschlag: `#[tauri::command(async)]` bzw. `spawn_blocking` für I/O-Befehle.

#### P2-N14 – Reload-Pfade uneinheitlich

- Datei:Zeile: `app/src/commands_app.rs:37-50`, `app/src/reload.rs:82-86`, `app/src/commands.rs:166-172`.
- Beschreibung/Auswirkung: `>reload` mit ungültiger Datei aktualisiert die Diagnosen nicht, der
  Watcher schon. `settings_save` und der Watcher wenden dieselbe Änderung zweimal und ohne
  Reihenfolgegarantie an (selten: ein älterer Stand gewinnt).
- Vorschlag: Ein Reload-Pfad mit Sequenznummer bzw. Inhalts-Hash.

## Was für 8.5 nötig ist

1. **P2-H1** beheben: eine Quelle der Wahrheit für Autostart, Abgleich bei jedem `apply`, mit Test.
2. **P2-M1** (reaktive Sprache) und **P2-M6** (übersetzte Backend-Meldungen, Hilfetexte, Tray)
   beheben; Test mit frischem Modulzustand und Sprachwechsel.
3. **P2-M2**: Befehle per `AppManifest`/Capabilities je Fenster freigeben; Credential-Befehle auf
   `scry/` beschränken; `certificate_inspect` eingrenzen.
4. **P2-M3**: Bestätigung gegen Tastenwiederholung und Doppeldruck absichern.
5. **P2-M4** und **P2-M5**: Neusuche beim Wiederöffnen; Theme/Akzent live folgen.
6. **P2-M8**: Schließschutz und Konflikterkennung im Einstellungsfenster.
7. **P2-M7**: Tests für die App-Schicht (Reload, Autostart, Built-ins, Show/Hide) und die
   Settings-Seiten; Reviewer-Tests übernehmen.

Die niedrigen Befunde sind keine Voraussetzung, N1–N4 sind aber klein und sollten mit erledigt
werden.

## Reviewer-Tests

- `review-tests/phase-2-attempt-1.test.ts` (gehört nach `ui/src/review/phase-2-attempt-1.test.ts`):
  9 Tests, 6 `befund_`-Tests schlagen erwartungsgemäß fehl (P2-M1 ×2, P2-M3, P2-M4, P2-N3, P2-N2).
  Es bestehen: Altersfilter der Updates mit `Alt+2`, Markdown-Sanitisierung (`javascript:`-Link,
  Bild, `onerror`, `<script>`, `file:`-Link) und das Diff-Verhalten beim Entfernen eines mittleren
  Eintrags.
- `review-tests/phase-2-attempt-1.rs` (gehört nach `app/tests/review_phase2_v1.rs`): 7 Tests, 4
  `befund_`-Tests schlagen fehl (P2-N4 a–c, P2-N1). Es bestehen: Layout/Kommentare und
  Punkt-Schreibweise beim Editieren, `.bak`/`.tmp`/kaputtes TOML beim Speichern sowie die
  Nachprüfung von P1v2-M1 am Builder-Fehlerpfad.
- Ausgeführt: Prüfläufe laut Auftrag (alle grün), dazu ein Start von `scry.exe` mit isolierter
  Konfiguration (`SCRY_CONFIG_DIR`, `SCRY_DATA_DIR`, `WEBVIEW2_USER_DATA_FOLDER` unter `%TEMP%`,
  `autostart = false`, Hotkey `Ctrl+Alt+Shift+F11`). Per EnumWindows geprüft: Launcher sichtbar
  (760 × 72 Client), Tray-Fenster und Single-Instance-Fenster vorhanden. Ein zweiter Start mit
  `--settings` beendet sich und öffnet „Scry – Einstellungen“ in der laufenden Instanz. Live-Reload
  („configuration reloaded“) und das Abweisen von ungültigem TOML wurden im Log beobachtet. Der
  Prozess ist beendet, die Registry (`Run\Scry`) unverändert, der temporäre Ordner entfernt.

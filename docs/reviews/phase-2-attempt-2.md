# Review Phase 2 – Launcher shell (Versuch 2)

**Note: 8.6 / 10** — BESTANDEN (Schwelle 8.5)

Geprüfter Stand: `main`, Commit `0282eeb`. Grundlage sind die Behebungen `2a0d413..0282eeb` gegenüber
Versuch 1 (Commit `8a14a19`, Note 7.6, Bericht [phase-2-attempt-1.md](phase-2-attempt-1.md)).

## Zusammenfassung

Die Nachbesserung ist gründlich. Alle Befunde aus Versuch 1 sind angegangen, fast alle vollständig
behoben:

- **Autostart** hat jetzt eine einzige Quelle der Wahrheit: `general.autostart`. Jede angewandte
  Konfiguration gleicht den `Run`-Eintrag über eine austauschbare Schnittstelle ab (mit Tests).
  „Über“ zeigt nur noch den Zustand.
- **Sprache** ist reaktiver Zustand (`lang.svelte.ts`). Beide Fenster folgen dem Backend und
  Sprachwechseln. Backend-Meldungen kommen als Codes (Hotkey, Plattformfehler, Speichern, Kopieren),
  jede Einstellung hat einen deutschen Hilfetext, das Tray-Menü wird neu beschriftet.
- **Fensterrechte:** Jeder Befehl hat eine eigene Permission (`AppManifest`). Der Launcher bekommt
  nur Suche, Ausführen und Fensterbefehle. Credential-Befehle prüfen das Präfix `scry/` im Backend,
  Zertifikate gibt es nur für `https://`.
- **Bestätigung:** Gehaltenes oder prellendes Enter bestätigt nicht mehr (Loslassen, 300 ms, keine
  laufende Aktion).
- Dazu: Neusuche beim Wiederöffnen; Theme, Akzent und Sprache folgen Windows live
  (Appearance-Watcher); Schließschutz und Konflikterkennung per Revision; **ein** Reload-Pfad mit
  Revision und Sperre; ein belegter Hotkey lässt den bisherigen bestehen; Scrys eigene Befehle
  stehen nicht mehr im Audit-Log; deckender Hintergrund ohne Mica; Fehlermeldung beim Start per
  Messagebox; I/O-Befehle laufen nicht mehr auf dem Hauptthread.

Die Testbasis ist deutlich gewachsen: Oberfläche von 34 auf 73 Vitest-Tests (jede
Einstellungsseite, Aktionspanel, Schließschutz, Konflikt, Sprachwechsel), App-Schicht von 3 auf 17
Unit-Tests. Dazu kommen die übernommenen Reviewer-Tests (7 Rust, 9 Vitest). Alle Prüfläufe sind
grün. Beim Probestart mit isolierter Konfiguration ließ sich live nachprüfen: Jede Änderung wird
genau einmal angewandt, ungültiges TOML wird abgewiesen, `--settings` landet in der laufenden
Instanz, und ein belegter Hotkey lässt den alten registriert.

Neu gefunden wurde ein Fehler mittlerer Schwere in der Behebung von P2-N4a (P2v2-M1). Leert man
in einem Inline-Eintrag (`services = [{ … }]`) ein Feld, wird die Änderung still verworfen, und die
Oberfläche meldet trotzdem „Gespeichert“. Dazu kommen neun niedrige Befunde: gehaltenes
`Alt+Zahl` bzw. Aktionskürzel wiederholt die Aktion (N1), `settings_load` mischt aktive
Konfiguration und Datei-Revision (N2), Grenzfälle beim Autostart (N3), „Beenden“ verwirft
ungespeicherte Einstellungen (N4), Reste englischer Texte (N5) und Kleinigkeiten (N6–N9). Keiner
davon verhindert die Abnahme. P2v2-M1 sollte aber zeitnah behoben werden; dafür ist ein
Nachtrags-Review fällig.

## Prüfläufe

| Lauf | Ergebnis |
|---|---|
| `cd ui; npm ci` | ok (nur `EBADENGINE`-Warnungen: lokales Node 22.15, `jsdom` 30 verlangt ≥ 22.22; Umgebung, kein Befund) |
| `npm run check` | 0 Fehler, 0 Warnungen (4474 Dateien) |
| `npm test` | 11 Dateien, 73 Tests, alle grün |
| `npm run build` | ok |
| `cargo fmt --all -- --check` | ok |
| `cargo clippy --workspace --all-targets -- -D warnings` | ok |
| `cargo test --workspace` | 229 bestanden, 1 ignoriert, 0 fehlgeschlagen (App: 17 Unit- und 7 übernommene Reviewer-Tests) |
| `cargo deny check` | advisories, bans, licenses, sources ok |

GitHub Actions laufen derzeit nicht (Abrechnung des Kontos); das wird nicht gewertet.

**Probestart** (`target\debug\scry.exe`, frisch gebaut). Umgebung: `SCRY_CONFIG_DIR`, `SCRY_DATA_DIR`,
`SCRY_CACHE_DIR`, `SCRY_LOG_DIR` und `WEBVIEW2_USER_DATA_FOLDER` unter `%TEMP%\scry-review-p2v2`,
`autostart = false`, Hotkey `Ctrl+Alt+Shift+F11`, `log_level = "debug"`, `language = "en"`. Vorher
geprüft: Unter `HKCU\…\Run` und `StartupApproved\Run` gibt es keinen Wert `Scry`. Per EnumWindows
gefunden: Launcher sichtbar (760 × 72 Client), unsichtbares Watcher-Fenster „Scry appearance“
(`ScryAppearanceWatcher`), Tray- und Single-Instance-Fenster.

- Live-Reload: Breite geändert, Hotkey auf `F10` geändert, ungültiges TOML gespeichert, wieder
  korrigiert. Im Log steht je Änderung genau ein „configuration applied source=Watcher“, beim
  ungültigen TOML „not applied“.
- Hotkey-Konflikt: Ein zweiter Prozess hielt `Ctrl+Alt+Shift+F9`, dann wurde die Konfiguration auf
  `F9` gestellt. Scry protokolliert „cannot register the hotkey … code="in-use"“. Ein dritter
  Prozess bekommt `F10` nicht (`ERROR_HOTKEY_ALREADY_REGISTERED`, 1409), Scry hält also den alten
  Hotkey (P2-N1 behoben).
- `scry.exe --settings`: Die zweite Instanz endet mit Code 0. In der laufenden Instanz öffnet „Scry –
  Settings“ (englisch, wie konfiguriert); das Log zeigt die zentrierte Platzierung (`x=460 y=196`,
  1016 × 759). Tessera kachelt das Fenster danach auf 486 × 209; das liegt an der Umgebung.
- Ein `WM_SETTINGCHANGE("ImmersiveColorSet")` nur an das Watcher-Fenster wird verarbeitet. Weil sich
  das Erscheinungsbild nicht ändert, folgt erwartungsgemäß kein Ereignis.
- `WM_CLOSE` an das saubere Einstellungsfenster schließt es, der Prozess läuft weiter.
- Danach: Prozess beendet, Ordner entfernt, kein `Run\Scry`-Wert angelegt. Den Autostart-Schalter
  habe ich bewusst nicht live umgelegt (Registry des Nutzers); geprüft ist er über den Code und die
  Tests mit der Fake-Schnittstelle.

## Nachprüfung der Befunde aus Versuch 1

| Befund | Status | Nachweis |
|---|---|---|
| P2-H1 Autostart folgt der Einstellung nicht | behoben | `app/src/autostart.rs:84-113` (`reconcile`: aktualisiert auch einen verschobenen Pfad, respektiert `disabled-by-user`), aufgerufen in `reload::apply` (`reload.rs:94`, `:100-103`) und beim Start (`lib.rs:222`). Der zweite Schalter unter „Über“ ist entfernt (`About.svelte`, nur Zustand plus „Ändern unter Allgemein“). Tests `autostart.rs:168-203` mit Fake-Backend; `pages.test.ts` „shows autostart without a second switch“. Grenzfälle siehe P2v2-N3. |
| P2-M1 Sprache nicht reaktiv | behoben | `ui/src/lib/lang.svelte.ts` (`$state`, Startwert aus `navigator.language`), `i18n.ts:110-123`, `texts.ts:106-110`. Tests: `Settings.test.ts` „follows the language of the backend, also when it changes“ sowie die übernommenen `settings_navigation_follows_the_language_of_the_backend` und `launcher_search_box_label_follows_the_language`. |
| P2-M2 Befehle ohne Fensterbindung | behoben | `app/build.rs` (`AppManifest` mit 21 Befehlen), `capabilities/launcher.json` (8 Rechte), `capabilities/settings.json`; das erzeugte `gen/schemas/acl-manifests.json` enthält `__app-acl__`. `check_target` in `commands.rs:31-39` (für `secrets_set`/`secrets_delete`), `secrets_list` mit festem Präfix (`:211-217`), `check_inspect_url` (`:42-48`). `Field.svelte` bietet „Wert speichern“ nur für `scry/…` an. Tests: `commands.rs:305-333` und Reviewer-Test `every_command_is_granted_only_where_it_is_needed` (build.rs = `generate_handler!` = Vereinigung der Capabilities, der Launcher erreicht keine sensiblen Befehle). Rest: P2v2-N7. |
| P2-M3 Gehaltenes Enter bestätigt | behoben | `Launcher.svelte:164-181`, `:245-251`, `logic.ts:25-34` (`canConfirm`: losgelassen, 300 ms, keine laufende Ausführung), `:200-201` (`e.repeat`), `ActionPanel.svelte:40`. Tests `Launcher.test.ts:109-134`, übernommenes `holding_enter_does_not_confirm_a_dangerous_action`, Reviewer-Test „a press right after a quick release does not confirm, a later one does“. Gilt nur für Enter, siehe P2v2-N1. |
| P2-M4 Abgebrochene Suche bleibt „ladend“ | behoben | `Launcher.svelte:274-286`: Jedes Einblenden sucht neu, die Auswahl bleibt über `keepSelection`. Übernommener Test `reopening_after_a_cancelled_search_does_not_spin_forever`. |
| P2-M5 Theme/Akzent nicht live | behoben | `crates/win/src/theme.rs:84-230`: unsichtbares Top-Level-Fenster für `WM_SETTINGCHANGE`, `WM_DWMCOLORIZATIONCOLORCHANGED`, `WM_THEMECHANGED` und `WM_SYSCOLORCHANGE`, 300 ms Beruhigungszeit, meldet nur echte Änderungen. Angeschlossen in `lib.rs:232-241`. `reload::refresh_appearance` (`reload.rs:107-124`) gestaltet die Fenster neu, beschriftet das Tray neu und sendet `config-changed`. Im Probestart vorhanden. Der Änderungspfad selbst ist ungetestet (nur Start/Stop, `theme.rs:236-242`). |
| P2-M6 Übersetzung unvollständig | weitgehend behoben | Reload- und Verlaufsmeldungen übersetzt (`commands_app.rs:31-58`, mit Test), Hotkey-Probleme als Code (`appearance.rs:31-39`, `i18n.ts:41-44`), Plattformfehler als Code (`crates/core/src/platform.rs:13-87`, `Launcher.svelte:89-97`), Speicherfehler als Code (`SaveResult::Failed`, `Settings.svelte:102-111`), „Kopiert“ als Code, alle Hilfetexte deutsch (`labels.test.ts`), Quellenzustände, `aria-label`s, Tray (`tray.rs:94-112`). Rest: Diagnosen, Fehler der Settings-Befehle und der Fenstertitel, siehe P2v2-N5. |
| P2-M7 App-Schicht und Seiten ohne Tests | weitgehend behoben | App 3 → 17 Unit-Tests (Autostart mit Fake, Built-ins, Show/Blur-Regeln, Tray, Präfix- und URL-Prüfung, Reload-Entscheidung, Meldungen) und 7 übernommene Integrationstests; Oberfläche 34 → 73 Tests, darunter jede Seite, Aktionspanel, Hotkey-Aufnahme, Schließschutz und Konflikt. Rest: `reload_from_disk`/`apply`, `settings_save` → Reload und der `CloseRequested`-Schutz sind ohne Test (sie brauchen ein `AppHandle`, die Funktionen sind nicht generisch über die Runtime). Dass P2v2-M1 durchrutschte, zeigt eine Lücke bei den `edit.rs`-Tests für das Entfernen. |
| P2-M8 Kein Schließschutz, keine Konflikterkennung | behoben | Schließschutz: `lib.rs:281-292` mit `settings_dirty`/`settings_close` und `Settings.svelte:163-175`, `:259-267`. Konflikt: `edit::revision`/`save_if_unchanged` (`edit.rs`), `commands.rs:165-191`, `Settings.svelte:133-136`, `:197-209`, `:251-257`. Tests: `Settings.test.ts` („saving“, „closing“), `edit.rs:745` `changes_made_in_between_are_not_overwritten`, Reviewer-Tests `revisions_detect_every_change_including_the_own_save` und „the event the own save causes does not report a change made elsewhere“. Reste: P2v2-N2, P2v2-N4. |
| P2-N1 Hotkey geht bei Neuregistrierung verloren | behoben | `crates/win/src/hotkey.rs:111-125`, `:171-194`: Die neue Kombination wird unter einer frischen nativen ID registriert, erst danach wird die alte freigegeben; die gleiche Kombination ist ein No-op. Test `hotkey.rs:312-335` und übernommener Test. Im Probestart live bestätigt (siehe oben). |
| P2-N2 `Ctrl+Enter` fällt auf die Standardaktion zurück | behoben | `Launcher.svelte:200-204`; übernommener Test `ctrl_enter_without_second_action_does_not_run_the_default`. |
| P2-N3 Doppelte `#each`-Schlüssel | behoben | Badges, Aktionspanel und Listen-Chips nach Index geschlüsselt; Ergebnis-IDs dedupliziert die Engine (`engine.rs:1074-1076`). Übernommener Test und `ActionPanel.test.ts` „survives repeated ids“. Kleinigkeit beim Entfernen gleicher Chips: P2v2-N9. |
| P2-N4 Randfälle in `edit.rs` | teilweise behoben | (a) `set`/`merge` in Inline-Arrays (`edit.rs:291-319`, `:376-397`), aber nicht `remove`, siehe P2v2-M1. (b) CRLF bleibt erhalten (`:136`, `:153-159`). (c) Neue Fehler werden über (Pfad, Meldung) bestimmt (`:185-205`). Tests `edit.rs:667`, `:700`, `:717` und die übernommenen Reviewer-Tests. |
| P2-N5 Indexbasierter Zustand, Vault-Check | behoben | `Integrations.svelte:20` (Ergebnisse je URL), `:53` (Pinnen nur bei gleicher URL); `Vault.svelte:39` (Knopf bei ungespeicherten Änderungen gesperrt, Hinweis). Tests in `pages.test.ts`. |
| P2-N6 Startfehler unsichtbar | behoben | `app/src/lib.rs:43-55` mit `scry_win::window::error_box` (`window.rs:29`) im Release-Build. |
| P2-N7 Fehlende Rückmeldungen | behoben | Meldungen mit Ton und `role="status"` in Über, Diagnose und Feld; Warnungen nach dem Speichern als Liste (`Settings.svelte:274-278`). Tests `pages.test.ts` (Über), `Settings.test.ts` (Warnungen). |
| P2-N8 Barrierefreiheit | behoben | Gründe per `Ctrl+I`/Klick als Text (`Launcher.svelte:391-400`), `aria-live` (`:362`), `:focus-visible` (`:512-517`), `aria-required` und unsichtbarer Pflichtfeld-Text (`Field.svelte`). Tests in `Launcher.test.ts` („Ctrl+I“, „announces“). |
| P2-N9 Fokus-/Vollbild-Heuristik | behoben | `focus.rs:33`, `:85-86` (Maskentaste `0xE8` zwischen Alt-Down/-Up), `:134` (Tool-Fenster und maximierte Fenster ohne `QUNS_BUSY` gelten nicht als Vollbild). |
| P2-N10 Vorschau, Fensterverhalten | behoben | `Ctrl+I` zeigt die Vorschau auch im schmalen Fenster (`Launcher.svelte:52-54`), Einstellungen zentriert auf dem Monitor des Launchers (`commands_app.rs:132-152`, im Probestart geloggt), deckender Rückfall (`appearance.rs:41-72`, `launcher.rs:180-187`). |
| P2-N11 Doku-Abweichungen | behoben | Marker in `architecture.md` entfernt, Animationen in `model.rs`/`configuration.md` korrigiert, `launcher.md` (hide_on_blur, Vorschau, `Ctrl+I`, Enter-Verhalten), `settings.md` (Prüfung, Konflikt, Schließen, Vault). |
| P2-N12 `>`-Befehle im Audit-Log | behoben | `ProviderInfo::audit`/`unaudited()` (`provider.rs`), `engine.rs:456`, `builtin.rs:162`; Test `unaudited_providers_leave_no_audit_entries` (auch ohne History). |
| P2-N13 Synchrone Befehle auf dem Hauptthread | weitgehend behoben | Alle I/O-Befehle sind `async` (`commands.rs`). Rest: „Konfiguration neu laden“ im Tray-Menü läuft weiter auf dem Hauptthread (P2v2-N9). |
| P2-N14 Uneinheitliche Reload-Pfade | behoben | `reload.rs:43-78`: ein Pfad mit Revision und `reload_lock`; `>reload` mit ungültiger Datei aktualisiert die Diagnosen (`:65-73`). Im Probestart: jede Änderung genau einmal. |

## Bewertung nach Kriterien

| Kriterium | Gewicht | Teilnote | Begründung |
|---|---|---|---|
| Korrektheit & Robustheit | 30 % | 8.6 | H1, M1, M3, M4, M8, N1, N2, N3 und N14 sind sauber behoben; Revision und Sperre machen den Reload-Pfad deterministisch, live bestätigt. Abzüge: stilles Verwerfen beim Leeren von Feldern in Inline-Einträgen mit Erfolgsmeldung (M1), Wiederholung bei gehaltenem `Alt+Zahl`/Kürzel (N1), Snapshot aus zwei Quellen (N2), Autostart-Grenzfälle (N3), „Beenden“ ohne Schließschutz (N4), falscher Text bei Lesefehlern (N6). |
| Feature-Vollständigkeit | 20 % | 8.8 | Der Phasenumfang ist vollständig: Launcher, Aktionspanel, Vorschau (breit oder `Ctrl+I`), Einstellungen, Hotkey, Fokus, Vollbild, Tray, Autostart, Single Instance, Themes live mit Akzent und Mica samt Rückfall, Deutsch/Englisch. Dazu Komfort wie Schließschutz, Konflikthinweis, Warnliste und Ansage der Trefferzahl. Abzug: Diagnosen und einige Backend-Fehler bleiben englisch, der Fenstertitel folgt der Sprache nicht (N5). |
| Sicherheit | 15 % | 8.8 | Per-Befehl-Permissions je Fenster (ACL erzeugt und geprüft), Präfixprüfung im Backend, Zertifikate nur für `https`, Bestätigung robust gegen Tastenwiederholung, Audit nur für Systemänderungen. Abzüge: Gehaltene Kürzel wiederholen ändernde Aktionen ohne Rückfrage (N1); `certificate_inspect` erreicht aus dem Einstellungsfenster weiterhin beliebige `https`-Hosts und -Ports (für den Zweck vertretbar). |
| Testqualität & Abdeckung | 15 % | 8.3 | Große Steigerung: jede Einstellungsseite, Schließschutz, Konflikt, Sprache, Aktionspanel, Plattformcodes, Autostart mit Fake, Hotkey-Erhalt mit echter Win32-API; Reviewer-Tests übernommen. Abzüge: Die App-Verdrahtung (`reload_from_disk`/`apply`, Save → Reload, Schließ-Ereignis) und der Änderungspfad des Theme-Watchers sind ungetestet; `remove` in Inline-Einträgen fehlt (M1); der CHANGELOG nennt „reload“-Tests, getestet ist nur `should_apply`. |
| Codequalität & Architektur | 10 % | 8.6 | Saubere Bausteine: `AutostartBackend`, `PlatformError` mit Codes, ein Reload-Pfad, generierte Permissions, reaktive Sprache in einem eigenen Modul. Abzüge: toter Zustand `autostart_status` (N3), totes `api.providers` (N7), doppelt kodierte Zeichen in `edit.rs` (N8), Tray-Reload auf dem Hauptthread (N9). |
| Dokumentation | 10 % | 8.8 | `launcher.md`, `settings.md`, `SECURITY.md` und CHANGELOG beschreiben das neue Verhalten genau und stimmen mit dem Code überein. Kleine Abweichungen: `settings.md:13` verspricht bearbeitbare Inline-Einträge (Entfernen geht nicht, M1), der Hinweistext zum Präfix ist missverständlich, die Testaussage im CHANGELOG ist zu weit (N9). |

**Rechnung:** 0.30 · 8.6 + 0.20 · 8.8 + 0.15 · 8.8 + 0.15 · 8.3 + 0.10 · 8.6 + 0.10 · 8.8
= 2.580 + 1.760 + 1.320 + 1.245 + 0.860 + 0.880 = **8.645 → 8.6**

## Neue Befunde

### Mittel

#### P2v2-M1 – Leeren eines Felds in einem Inline-Eintrag wird still verworfen, „Gespeichert“ erscheint trotzdem

- Datei:Zeile: `crates/config/src/edit.rs:507-520` (`remove`: der Index-Zweig kennt nur
  `ArrayOfTables`, für ein Inline-Array greift `_ => Ok(())` in `:519`), `ui/src/settings/diff.ts:56`
  (ein geleertes Feld wird zur Entfernen-Operation), `app/src/commands.rs:177-183` (`Saved`),
  `docs/settings.md:13`.
- Beschreibung: Seit der Behebung von P2-N4a lassen sich Inline-Einträge (`services = [{ … }]`)
  bearbeiten, denn `set` und `merge` kennen jetzt Inline-Arrays. `remove` kennt sie nicht. Eine
  Operation, die einen Schlüssel **innerhalb** eines Inline-Elements entfernt
  (`["integrations", "services", 0, "description"]` ohne Wert), läuft in den Rückfall und bewirkt
  nichts. Genau diese Operation schickt `diff.ts`, sobald man ein optionales Feld leert:
  Beschreibung, Icon, Health-Pfad, `tls.fingerprint_sha256` … `save` schreibt die unveränderte
  Datei, `settings_save` antwortet `Saved`, die Oberfläche zeigt „Gespeichert“. Nach dem Neuladen
  steht der alte Wert wieder im Feld.
- Auswirkung: Falsches Verhalten mit falscher Erfolgsmeldung. Ein gepinnter Fingerabdruck oder ein
  Health-Pfad eines Inline-Eintrags lässt sich über die Oberfläche nicht entfernen. Belegt durch
  `befund_clearing_a_field_of_an_inline_entry_is_saved`. Die Gegenprobe in der Schreibweise
  `[[integrations.services]]` besteht (`clearing_a_field_of_a_table_entry_works`).
- Vorschlag: In `remove` den Fall `Item::Value(Value::Array)` mit weiterem Pfad wie in `set`
  behandeln: Element als `Item::Value` einwickeln, rekursiv entfernen, zurückschreiben. Zusätzlich
  eine Operation, deren Ziel nicht erreichbar ist, als `EditError::Path` melden statt sie still zu
  übergehen. Den Reviewer-Test übernehmen.

### Niedrig

#### P2v2-N1 – Gehaltenes `Alt+Zahl` oder Aktionskürzel führt die Aktion mehrfach aus

- Datei:Zeile: `ui/src/launcher/Launcher.svelte:208-215` (`run-nth`), `:238-239` (`shortcut`);
  zum Vergleich `:200-201`.
- Beschreibung: Die Behebung von P2-M3 prüft `e.repeat` nur für Enter. Bei `Alt+1…9` und bei
  eigenen Aktionskürzeln startet jede automatische Tastenwiederholung die Aktion erneut. `executing`
  verhindert nur überlappende Läufe, nicht die Wiederholung nach dem Ende des ersten Laufs.
- Auswirkung: In Phase 2 harmlos (nur Scrys eigene Befehle und Öffnen). Ab Phase 4/5 laufen ändernde
  Aktionen ohne Rückfrage (Standard `actions.confirm = "dangerous"`), etwa „Licht umschalten“ oder
  „Stack neu starten“; ein etwas zu lang gehaltenes `Alt+1` führt sie mehrfach aus und schaltet
  z. B. hin und her. Belegt durch `befund_held_alt_number_runs_the_action_once` (3 statt 1
  Ausführungen) und `befund_held_action_shortcut_runs_once`.
- Vorschlag: `e.repeat` für alle ausführenden Befehle ignorieren (zentral vor dem `switch`).

#### P2v2-N2 – `settings_load` mischt aktive Konfiguration und Datei-Revision

- Datei:Zeile: `app/src/commands.rs:134-146`, `ui/src/settings/Settings.svelte:201-209`,
  `app/src/reload.rs:52-57`.
- Beschreibung: Der Snapshot nimmt `config` aus der aktiven Konfiguration (`state.config()`), die
  `revision` aber aus der neu gelesenen Datei. Weichen beide ab, zeigt das Fenster die alte
  Konfiguration mit der neuen Revision. Das passiert während der 300 ms Beruhigungszeit des
  Watchers, nach einem `ReadFailed` des Watchers (ohne erneuten Versuch) oder ohne laufenden
  Watcher. Die Revisionsprüfung beim Speichern greift dann nicht, und der gegen den alten Stand
  berechnete Diff landet auf dem neuen Text. Genau das sollte P2-M8 verhindern. Das Fenster fängt
  sich auch nicht: Das folgende `config-changed` hat dieselbe Revision und aktualisiert nur die
  Diagnosen (`Settings.svelte:202-203`).
- Auswirkung: Ein enges Zeitfenster. Tritt der Fall ein, kann eine Handänderung überschrieben werden,
  oder eine Index-Operation trifft einen anderen Eintrag.
- Vorschlag: `settings_load` liefert die Revision des aktiven Texts (`state.revision`, gelesen unter
  `reload_lock`). Ohne offene Änderungen lädt das Fenster bei `config-changed` immer neu.

#### P2v2-N3 – Autostart: Schreibfehler unsichtbar, Grenzfall „in Windows deaktiviert“

- Datei:Zeile: `app/src/reload.rs:98-103` und `app/src/state.rs:39` (`autostart_status` wird
  geschrieben, aber nie gelesen), `app/src/commands.rs:145`, `app/src/autostart.rs:84-99`,
  `ui/src/settings/Settings.svelte:279-281`.
- Beschreibung: (a) Scheitert das Schreiben des `Run`-Eintrags (Richtlinie, Rechte), steht der
  Fehler in `autostart_status`. Den liest niemand: `settings_load` ruft `status()` neu auf, ohne den
  Fehler. Die Einstellungen zeigen nur „Ausgeschaltet“ ohne Grund; der Fehler steht allein im Log.
  (b) Bei `disabled-by-user` und `general.autostart = false` bleibt der `Run`-Eintrag stehen.
  Schaltet der Nutzer Scry später im Task-Manager wieder ein, startet es gegen die Konfiguration
  einmal mit. (c) Der Hinweis „Dort wieder einschalten, damit ‚Mit Windows starten‘ wirkt“ erscheint
  auch dann, wenn der Autostart in der Konfiguration aus ist.
- Vorschlag: `settings_load` gibt das Ergebnis des letzten Abgleichs zurück (samt Fehler). Bei
  `!wanted` den Eintrag auch im Zustand `disabled-by-user` entfernen. Den Hinweis nur bei
  eingeschaltetem `general.autostart` zeigen.

#### P2v2-N4 – „Beenden“ verwirft ungespeicherte Einstellungen ohne Rückfrage

- Datei:Zeile: `app/src/commands_app.rs:91-97` (`app.exit(0)`), `app/src/lib.rs:281-292` (der Schutz
  hängt nur an `CloseRequested`).
- Beschreibung: Beenden im Tray-Menü oder per `>quit` beendet den Prozess, auch wenn das
  Einstellungsfenster ungespeicherte Änderungen hat. Der neue Schließschutz greift nur beim
  Schließen des Fensters selbst.
- Vorschlag: Ist `settings_dirty` gesetzt, das Einstellungsfenster zeigen und dieselbe Frage stellen
  (Speichern / Verwerfen / Abbrechen); erst danach beenden.

#### P2v2-N5 – Reste englischer Texte in der deutschen Oberfläche

- Datei:Zeile: Diagnosen aus `crates/config/src/validate.rs`/`load.rs` (nur Text, kein Code), gezeigt
  in `ui/src/settings/pages/Diagnostics.svelte:46` und nach abgelehntem Speichern in
  `Settings.svelte:271`, `:276`. Fehler der Settings-Befehle: `app/src/commands.rs:35-37`
  (Präfixregel), `:45` (nur `https`), `:246` („Vault is not configured“) sowie Fehler aus
  `scry-net`/`scry-secrets`, die `Secrets.svelte`, `Integrations.svelte` und `Vault.svelte` per
  `String(e)` anzeigen. Gründe ausgefallener Quellen in `Launcher.svelte:396`, `:416` (ab Phase 4
  relevant). Der Fenstertitel wird nur beim Anlegen gesetzt (`commands_app.rs:120`).
- Vorschlag: Diagnosen und Fehler der Settings-Befehle als Code mit Parametern liefern (wie
  `ExecError` und `PlatformError`); den Titel in `refresh_appearance` neu setzen.

#### P2v2-N6 – Lesefehler heißen „cannot write …“

- Datei:Zeile: `crates/config/src/edit.rs:71` (Text von `EditError::Io`), `:103-112` (`read`),
  weitergereicht in `app/src/reload.rs:52-57`, `app/src/commands_app.rs:50-56` und
  `app/src/commands.rs:136`.
- Beschreibung: `read` meldet einen Lesefehler als `EditError::Io`, dessen Text „cannot write {path}“
  lautet. Der Toast nach `>reload` lautet dann „Die Konfigurationsdatei kann nicht gelesen werden:
  cannot write C:\…\scry.toml: Zugriff verweigert (os error 5)“. Belegt durch
  `befund_a_read_failure_is_not_called_a_write_failure`.
- Vorschlag: Eigene Variante `Read` oder ein neutraler Text („cannot access …“).

#### P2v2-N7 – Launcher-API enthält einen nicht freigegebenen Befehl

- Datei:Zeile: `ui/src/lib/ipc.ts:24` (`api.providers`) gegenüber `app/capabilities/launcher.json`.
- Beschreibung: Heute ungenutzt. Würde der Launcher den Befehl aufrufen, lehnte Tauri ihn zur
  Laufzeit ab. Belegt durch `befund_every_launcher_command_is_granted_to_the_launcher`; das Gegenstück
  für das Einstellungsfenster besteht.
- Vorschlag: Aus `api` entfernen; den Reviewer-Test als Wächter behalten.

#### P2v2-N8 – Doppelt kodierte Zeichen in `edit.rs`

- Datei:Zeile: `crates/config/src/edit.rs:304`, `:421`.
- Beschreibung: „â€¦“ statt „…“. Den Fehler hat dieser Commit eingeführt (die ersetzte Zeile hatte
  noch „…“). Betroffen sind nur Kommentare. Es zeigt aber, dass ein Bearbeitungsschritt UTF-8 als
  cp1252 neu kodiert hat; Texte für den Nutzer träfe das genauso.
- Vorschlag: Korrigieren; optional eine Prüfung auf `â€`/`Ã` in den Quelltexten.

#### P2v2-N9 – Kleinigkeiten

- `app/src/tray.rs:62-76` → `commands_app.rs:75-80`: „Konfiguration neu laden“ aus dem Tray-Menü
  läuft komplett auf dem Hauptthread: Datei, Registry und Hotkey-Registrierung mit bis zu 5 s
  Wartezeit (Rest von P2-N13).
- `app/src/launcher.rs:180-187`, `appearance.rs:64-70`: `effects_failed` wird nie zurückgesetzt.
  Nach einem einzigen Fehlschlag gibt es bis zum Neustart keinen Hintergrundeffekt mehr, auch nicht
  nach der Wahl eines anderen.
- `ui/src/settings/Field.svelte:186`: Das Entfernen eines Listeneintrags entfernt alle gleichen
  Einträge (`aliases = ["a", "a"]`).
- `ui/src/settings/texts.ts:97` / `Field.svelte:181`: Der Hinweis „Wird unter ‚scry/…‘ im Credential
  Manager gespeichert“ klingt, als würde das Präfix automatisch ergänzt. Tatsächlich fehlt nur der
  Knopf, bis der Name mit `scry/` beginnt.
- `CHANGELOG.md:48`: „Tests: app layer (… reload …)“; getestet ist nur die Entscheidung
  `should_apply`, nicht der Reload-Pfad.

## Was für 8.5 nötig ist

Erfüllt. Empfohlen wird, **P2v2-M1** zeitnah mit Test zu beheben. N1, N2, N6 und N7 sind klein und
sollten mitgehen. Nach `CLAUDE.md` bekommt Code, der nach einer bestandenen Phase hinzukommt, einen
Nachtrags-Review derselben Phase.

## Reviewer-Tests

- `review-tests/phase-2-attempt-2.rs` (gehört nach `app/tests/review_phase2_v2.rs`): 7 Tests, davon
  schlagen 2 `befund_`-Tests erwartungsgemäß fehl (P2v2-M1, P2v2-N6). Es bestehen: die Gegenprobe mit
  Tabellen-Einträgen; verschachtelte Werte und Element-Entfernung in Inline-Einträgen;
  Revisionen samt Ablehnung der eigenen, veralteten Revision; die Übereinstimmung von `build.rs`,
  `generate_handler!` und Capabilities ohne sensible Befehle im Launcher; Plattformfehler als Codes.
  Am Zielort sind `cargo clippy -D warnings` und `cargo fmt --check` sauber.
- `review-tests/phase-2-attempt-2.test.ts` (gehört nach `ui/src/review/phase-2-attempt-2.test.ts`):
  7 Tests, davon schlagen 3 `befund_`-Tests erwartungsgemäß fehl (P2v2-N1 ×2, P2v2-N7). Es bestehen:
  gehaltenes Enter führt einmal aus; Bestätigung nach schnellem Loslassen und Prellen; alle
  Settings-Befehle sind freigegeben; das `config-changed` des eigenen Speicherns meldet keine fremde
  Änderung. `npm run check` ist am Zielort sauber.
- Beide Dateien wurden nur zum Ausführen an den Zielort kopiert und danach wieder entfernt.
- Ausgeführt: alle Prüfläufe laut Auftrag (grün) und der oben beschriebene Probestart mit
  isolierter Umgebung.

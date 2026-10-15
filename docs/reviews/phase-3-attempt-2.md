# Review Phase 3 – Local sources (Versuch 2)

**Note: 8.7 / 10** — BESTANDEN (Schwelle 8.5)

Geprüfter Stand: Branch `phase-3`, Commit `ebd9475`. Umfang: die Behebungen
`681d32f..ebd9475` (`71fea0c`, `13ec355`, `b791db2`, `ebd9475`) und erneut der gesamte Umfang von
Phase 3. Die eingemergten Commits aus `main` und `a8fa257` (Nachtrag zu Phase 2, P2v3) prüft ein
eigener Review; hier wurden sie nur dort betrachtet, wo sie Code von Phase 3 berühren (`diff.ts`
und `edit.rs` beim Bearbeiten der Suchmaschinen-Liste).

## Zusammenfassung

Alle Befunde aus Versuch 1 sind behoben, und zwar meist gründlich:

- **Icon-Protokoll:** Es prüft das Präfix auf Bytes, fängt Paniken im WebView2-Callback ab und
  lehnt verbundene Netzlaufwerke ab (H1). 20 000 zufällige Ziele mit Mehrbyte-Zeichen laufen ohne
  Panik.
- **Suchmaschinen:** Die eingebauten lassen sich gegen eine Datei ohne `[web]` hinzufügen, ändern,
  verschieben und entfernen (H2).
- **Everything:** Jede Anfrage trägt eine eigene Kennung, verspätete Antworten werden verworfen (M1).
- **Obsidian:** Vaults werden im Hintergrund gesucht, geprüft und beobachtet. Start und Laden der
  Konfiguration warten nicht mehr auf eine Freigabe, die offline ist (M2). Die Volltextsuche
  kostet bei 64 MB Notiztext 6,2 ms statt 177 ms (Release) und läuft abseits der Laufzeit-Worker
  (M3).
- **Laden:** Ein Fehler in `[web]`, `[files]`, `[apps]` oder `[obsidian]` kostet nur den
  betroffenen Schlüssel oder Eintrag (M4).
- **Niedrige Befunde:** N1–N9 sind behoben, darunter der Start-Menü-Watcher, ein robuster
  Icon-Dienst, Status und „Durchsuchen …“ auf der Seite „Lokale Quellen“ sowie ein Abschnitt zu
  lokalen Quellen in `SECURITY.md`.
- **Tests:** Die Reviewer-Tests aus Versuch 1 laufen unverändert in den regulären Suites. Alle
  Prüfläufe sind grün.

Neu gefunden wurden ein mittlerer und sechs niedrige Befunde. Der mittlere ist eine Folge der
toleranten Abschnitte aus M4:

- **Falsche Einträge beim Speichern (P3v2-M1):** Überspringt das Laden eine fehlerhafte
  Suchmaschine oder einen Vault ohne Pfad, verschieben sich die Indizes. Die Einstellungsseite
  bearbeitet oder entfernt dann einen anderen Eintrag als den gezeigten und meldet „Gespeichert“.
  Für Integrationen ist genau das seit Phase 2 gelöst (`file_positions`), für die neuen Listen
  nicht.
- **Obsidian (N1):** Ein erreichbarer Vault wartet beim Start und nach `>reload` ~21 s auf die
  Prüfung eines nicht erreichbaren.
- **Kleinigkeiten:** Rechner (N2), Aufgeben nach 64 Reparaturen (N3), Watcher auf weitere Ordner
  (N4), Everything-IPC (N5) und Kleinkram (N6).

## Status früherer Befunde

| Befund | Status | Nachweis |
|---|---|---|
| P3-H1 Panik im Icon-Handler bei Mehrbyte-Zeichen | behoben | `app/src/icons.rs:26-39` (Präfix auf Bytes, `get` statt Slicing), `:75-83` (`catch_unwind` um `parse`, Netzlaufwerke über `GetDriveTypeW`), `:86-89` (`catch_unwind` um das Rendern). Tests: `icons.rs` (Umlaute, Japanisch, Look-alike-Präfix), übernommener `icon_target_with_umlaut_near_byte_17_does_not_panic`, neu `icon_targets_with_any_characters_never_panic` (20 000 Zufallsziele, besteht). |
| P3-H2 Eingebaute Suchmaschinen nicht bearbeitbar | behoben | `crates/config/src/edit.rs:204-232` (`materialize_default_list` schreibt die Standardliste vor der ersten Index-Operation), `:593-629` (neue Listen bleiben `[[…]]`-Tabellen). Tests: `built_in_lists_can_be_edited_by_index`, drei übernommene Reviewer-Tests, `LocalSources.test.ts`. Neu `moving_and_removing_built_in_engines_in_one_save` gegen eine echte Datei: besteht, Kommentar bleibt erhalten. Folgeproblem bei übersprungenen Einträgen: P3v2-M1. |
| P3-M1 Verspätete Everything-Antwort | behoben | `crates/win/src/everything.rs:27-31` (Tag + Kennung je Anfrage), `:196-210` (nur die erwartete Kennung, Absender `wParam`), `:242-243`. Übernommener Ersatzfenster-Test besteht (Everything ist auf diesem Rechner nicht installiert, die Ersatzfenster-Tests liefen also). Rest zur Absenderprüfung: P3v2-N5. |
| P3-M2 Netzwerk-Vaults blockieren Start und Neuladen | behoben | `crates/config/src/validate.rs:313-336` (nur die Form des Pfads), `crates/local/src/obsidian/provider.rs:67-101` (alle Dateisystem-Zugriffe auf dem Indexer-Thread), `index.rs:95-115` (Erkennung ohne `is_dir`), Tray-Neuladen im Hintergrund (`tray.rs:93`). Die beiden `#[ignore]`-Tests aus Versuch 1 bestehen einzeln ausgeführt. Rest: Der erste Lauf wartet auf die langsamste Prüfung (P3v2-N1). |
| P3-M3 Volltext schreibt bei jedem Tastendruck klein | behoben | `crates/local/src/obsidian/index.rs:33-76` (`Note::new` bereitet `Lower` vor), `provider.rs:523-534` (`spawn_blocking`), `:488-491` (Abbruch bei neuerer Anfrage). Messung (Release): 500×4000 Zeichen 0,19 ms, 2000×8000 1,6 ms, 2000×32 000 6,2 ms je Suche (vorher 6/46/177 ms). Test `a_newer_query_stops_an_older_search`. |
| P3-M4 Ein Fehler setzt den ganzen Abschnitt zurück | behoben | `crates/config/src/load.rs:533-588` (`load_tolerant`: Schlüssel oder Listeneintrag entfernen, erneut versuchen), `:332-336`; `docs/configuration.md:32`, `:168-169`. Tests: `a_mistake_costs_only_its_key_or_entry`, die übernommenen Reviewer-Tests und neu `a_wrong_entry_in_an_exclusion_list_keeps_the_others` (besteht). Folgeprobleme: P3v2-M1, P3v2-N3. |
| P3-N1 Panik im Obsidian-Ausschnitt („İ“) | behoben | `provider.rs:386-415` (Position über die Originalzeichen, `end.max(start)`); übernommener Test besteht. |
| P3-N2 `cb` filtert nicht | behoben | `crates/local/src/clipboard.rs:156-184` (mit Text keine feste Relevanz); übernommener Test besteht. |
| P3-N3 Rechner (Kopiertext, `=sqrt 2`, deutsche Eingaben, Nachkommastellen) | behoben | `calc_provider.rs:25-54`, `calc/eval.rs:45-49`, `:92-125`, `:363-373`, `calc/mod.rs:124-134`; Tests `decimal_marks_and_thousands`, `functions_without_parentheses`, Provider-Test. Neue Kante: `0.125` (P3v2-N2). |
| P3-N4 Anwendungen (Grenze, Uninstaller-Tools, Aktualisieren, `>reload`) | behoben | `crates/win/src/apps.rs:96`, `:121-125` (`continue 'folders`), `crates/local/src/apps.rs:89-117` (nur Uninstaller anderer Programme), `:210-245` (Watcher), `app/src/reload.rs:76-79` mit `sources.rs:70-84` (`forget`). Tests: übernommene Reviewer-Tests, `a_change_in_the_start_menu_reads_the_list_again`, `cached_values_survive_unrelated_changes`. Den Reload-Pfad selbst prüft kein Test. |
| P3-N5 Obsidian (Aliasse, Neuindexierung, Hinweise, fehlende Vaults) | behoben | `frontmatter.rs:55-72`, `index.rs:212-253` (gelöschte Anhänge und Ordner einzeln), `provider.rs:444-456` (Hinweis beim Indexieren, nicht erreichbare Vaults), `:187-190` (erneuter Versuch jede Minute). Tests vorhanden. |
| P3-N6 Icon-Dienst und Netzlaufwerke | behoben | `crates/win/src/icons.rs:43-53` (Warteschlange 64, Fehler 60 s gemerkt, Neustart nach 10 s), `:118-130` (Nachrichtenschleife), `:87-103` (Cache-Schlüssel ohne Plattenzugriff), `:245-259` (`DRIVE_REMOTE`), `files.rs:208-224` (keine Vorschau von Netzlaufwerken). Zusätzlich gemessen: Eine lokale `.lnk` mit Symbol auf einer TEST-NET-Freigabe liefert nach 247 ms das Standardsymbol, ohne Wartezeit (`messung_lnk_with_icon_on_a_share`). |
| P3-N7 Everything-Syntax umgeht das globale Ranking | behoben | `files.rs:513-517`, `:561-571` (global nur mit Suchfunktion); Test `syntax_detection`. |
| P3-N8 Doku und `SECURITY.md` | behoben | `docs/launcher.md:70-126`, `docs/configuration.md`, `docs/architecture.md:31-33`, `SECURITY.md:36-57`. Eine kleine Ungenauigkeit ist neu: P3v2-N5. |
| P3-N9 Komfort der Seite „Lokale Quellen“ | behoben | `ui/src/settings/pages/LocalStatus.svelte`, `Settings.svelte:117-133` (Status alle 3 s, nur auf der Seite), `Field.svelte:100-119` und `:221-237` (Dialog, Komma in Pfadlisten), `ObjectList.svelte:41-50` (Verschieben), `crates/win/src/dialog.rs`. Tests: `LocalSources.test.ts` und `phase-3-attempt-2.test.ts`, alle bestehen. |

## Bewertung nach Kriterien

| Kriterium | Gewicht | Teilnote | Begründung |
|---|---|---|---|
| Korrektheit & Robustheit | 30 % | 8.4 | Alle Abstürze und Blockaden aus Versuch 1 sind beseitigt. Icon-Handler und Everything-Parser halten Zufallseingaben stand, Obsidian und Anwendungen indexieren im Hintergrund, die Volltextsuche ist um das ~30-Fache schneller. Abzüge: Speichern trifft nach übersprungenen Einträgen den falschen Eintrag (M1); erreichbare Vaults warten ~21 s auf nicht erreichbare (N1); `0.125` wird 125 (N2); nach 64 Reparaturen stumm Standardwerte (N3); Watcher auf weiteren Ordnern liest die Liste bei jeder Dateiänderung neu (N4). |
| Feature-Vollständigkeit | 20 % | 9.0 | Alle Quellen der Roadmap. Dazu Status je Quelle, Ordner- und Programmauswahl im Windows-Dialog, Verschieben von Suchmaschinen, Watcher auf das Startmenü und ein Hinweis während des Indexierens. Kleiner Abzug: Eine Everything-Instanz unter eigenem Namen (z. B. Everything 1.5) wird nicht gefunden (N5). |
| Sicherheit | 15 % | 8.8 | Das Protokoll ist panikfest und lehnt UNC-Pfade und Netzlaufwerke ab. Eine `.lnk` mit Symbol auf einer Freigabe führte zu keiner Wartezeit. Antworten von Everything werden nach Kennung und Absender gefiltert, entfernte Ergebnisse verlieren lokale Verweise, und `SECURITY.md` beschreibt die Angriffsfläche. Abzüge: Antworten mit `wParam = 0` gelten als „von Everything“, und die Kennungen sind fortlaufend, was `SECURITY.md` strenger beschreibt (N5); der Datenverlust in M1 betrifft auch Vault-Einträge. |
| Testqualität & Abdeckung | 15 % | 8.5 | Zu jeder Behebung gibt es Unit-Tests, die Reviewer-Tests sind übernommen, dazu UI-Tests der neuen Seite und ein echter Watcher-Test. 418 Rust- und 126 UI-Tests sind grün. Lücken: kein Test für das Bearbeiten nach übersprungenen Einträgen in `web`/`obsidian` (für Integrationen gibt es ihn), keiner für den Reload-Pfad mit `forget`, keiner für den gemischten Fall „lokaler und nicht erreichbarer Vault“; die Absenderprüfung ist nur gegen das eigene Ersatzfenster getestet. |
| Codequalität & Architektur | 10 % | 8.6 | Sauber geschnitten: `Shared` mit `Weak` für Hintergrund-Threads, Indexer-Thread mit Rückkehr bei fallengelassenem Provider, `Lower` als vorbereiteter Suchtext, Dialog als eigenes STA-Modul mit SAFETY-Kommentaren, `load_tolerant` als ein Mechanismus für vier Abschnitte. Abzüge: Indizes werden nur für Integrationen übersetzt (M1); synchrone `async`-Befehle blockieren einen Laufzeit-Worker, solange der Dialog offen ist; der Zähler für Neustarts des Icon-Threads gilt für die ganze Sitzung; ein irreführender Kommentar (N6). |
| Dokumentation | 10 % | 8.9 | `launcher.md`, `configuration.md`, `settings.md`, `architecture.md`, `SECURITY.md` und CHANGELOG stimmen mit dem Verhalten überein, auch bei den Grenzfällen (Bestätigung, Dezimalzeichen, Watcher). Kleine Abweichungen: `SECURITY.md:53` („only from Everything's window“) und der Kommentar `provider.rs:202-203` (N5, N6). |

**Rechnung:** 0.30 · 8.4 + 0.20 · 9.0 + 0.15 · 8.8 + 0.15 · 8.5 + 0.10 · 8.6 + 0.10 · 8.9
= 2.520 + 1.800 + 1.320 + 1.275 + 0.860 + 0.890 = **8.665 → 8.7**

## Neue Befunde

### Mittel

#### P3v2-M1 – Nach einem übersprungenen Listeneintrag bearbeitet das Speichern den falschen Eintrag

- Datei:Zeile:
  - `crates/config/src/edit.rs:291-323`: `file_positions` übersetzt Indizes nur für
    `integrations`.
  - `crates/config/src/load.rs:533-588`: `load_tolerant` entfernt fehlerhafte Einträge aus
    `web.engines` und `obsidian.vaults`.
  - `crates/config/src/validate.rs:271-312`: Suchmaschinen mit ungültigem Keyword, doppeltem
    Keyword oder falscher URL werden übersprungen.
  - Aufrufer: `ui/src/settings/diff.ts:80-85` (indexbasierte Operationen) und
    `app/src/commands.rs:166-178` (`settings_load` liefert die geladene Liste).
- Beschreibung: Das Einstellungsfenster zeigt die geladene Liste, also ohne übersprungene
  Einträge, und adressiert ihre Einträge über den Index. In der Datei stehen die übersprungenen
  Einträge aber weiter, die Indizes zeigen dort auf andere Einträge. Beispiel mit
  `[[web.engines]]` = [x ohne `name`, ddg, sp]; das Fenster zeigt [ddg, sp]:
  - **sp entfernen** schickt `web.engines[1]` und entfernt ddg. Ergebnis: [sp].
  - **URL von sp ändern** schreibt die neue URL in ddg: `ddg …` sucht danach bei Startpage.
  - **Eine Maschine hinzufügen** (nach einem doppelten Keyword) überschreibt eine vorhandene
    Maschine. Aus [g, g (doppelt), sp] und „ddg hinzufügen“ wird [g, ddg], sp ist weg.
  - **Vaults:** Nach einem `[[obsidian.vaults]]` ohne `path` benennt das Umbenennen des gezeigten
    Vaults den kaputten Eintrag um.

  Jedes Mal antwortet das Backend `Saved`, denn die Fehler der Datei sind dieselben wie vorher
  (`added_errors` vergleicht ohne Index).
- Auswirkung: Ein Tippfehler bei der Handbearbeitung ist nach M4 ausdrücklich ein unterstützter
  Zustand („the others work“). Wer dann im Fenster arbeitet, verliert ohne Warnung eine andere
  Suchmaschine oder ändert sie, bei falscher Erfolgsmeldung. Abgemildert wird das durch
  `scry.toml.bak` und dadurch, dass die Liste nach dem Speichern neu geladen wird. Belegt durch
  `befund_removing_an_engine_after_a_skipped_one_removes_the_shown_engine`,
  `befund_editing_an_engine_after_a_skipped_one_edits_the_shown_engine`,
  `befund_adding_an_engine_after_a_skipped_duplicate_keeps_the_others` und
  `befund_renaming_a_vault_after_a_skipped_one_renames_the_shown_vault` (alle schlagen fehl).
- Vorschlag: Den Mechanismus von `EntryPositions` auf `web.engines` und `obsidian.vaults`
  ausweiten. Beim toleranten Laden und in `validate::local` die Dateipositionen der behaltenen
  Einträge merken und in `file_positions` übersetzen. Das Ersetzen oder Leeren der ganzen Liste
  ablehnen, solange es übersprungene Einträge gibt, wie bei Integrationen. Die Reviewer-Tests
  übernehmen.

### Niedrig

#### P3v2-N1 – Ein erreichbarer Vault wartet auf die Prüfung eines nicht erreichbaren

- Datei:Zeile: `crates/local/src/obsidian/provider.rs:202-213` (`thread::scope` wartet auf alle
  Prüfungen, bevor ein Vault gelesen wird; der Kommentar verspricht das Gegenteil), `:187-190`
  (jeder erneute Versuch hält den Indexer-Thread ~21 s auf), `app/src/reload.rs:76-79` (`>reload`
  baut den Provider neu).
- Beschreibung/Auswirkung: Ist einer von mehreren Vaults auf einer Freigabe offline, bleibt auch
  der lokale Vault ~21 s leer: nach dem Start und nach jedem `>reload` oder Tray-„Neu laden“.
  `o …` meldet so lange „werden noch indexiert“. Danach blockiert jeder Versuch im Minutentakt
  den Indexer ~21 s, und Änderungen in den aktiven Vaults erscheinen so lange verspätet. Gemessen:
  21,0 s bis der lokale Vault durchsuchbar ist
  (`befund_reachable_vault_is_not_held_up_by_an_unreachable_one`, `#[ignore]`, Netzwerk).
- Vorschlag: Ergebnisse der Prüf-Threads einzeln abholen (Kanal statt `join` aller) und jeden
  erreichbaren Vault sofort indexieren. Die Wiederholungen auf einen eigenen Thread legen, damit
  `follow` weiterläuft.

#### P3v2-N2 – Rechner: deutscher Punkt nach führender Null wird zum Tausenderpunkt

- Datei:Zeile: `crates/local/src/calc/eval.rs:45-49` (`groups_thousands`), `:112-118`.
- Beschreibung/Auswirkung: In der deutschen Oberfläche wird `0.125 * 8` zu 1000, weil der Punkt
  vor genau drei Ziffern als Tausendertrennung gilt, auch nach einer einzelnen `0`. In Englisch
  gilt dasselbe für `0,125`. Eine Tausendertrennung nach einer führenden Null gibt es nicht. Die
  übrigen Regeln (`1.000`, `1.5`) sind dokumentiert und plausibel. Belegt durch
  `befund_german_dot_after_a_leading_zero_is_a_decimal_point`.
- Vorschlag: Tausendertrennung nur, wenn die Ziffern davor nicht mit `0` beginnen (und höchstens
  drei sind); sonst Dezimalzeichen.

#### P3v2-N3 – Nach 64 Reparaturen fällt ein Abschnitt stumm auf Standardwerte zurück

- Datei:Zeile: `crates/config/src/load.rs:539-587` (nach der Schleife `T::default()` ohne
  Meldung).
- Beschreibung/Auswirkung: Hat `[web]` mehr als 64 fehlerhafte Einträge, gibt `load_tolerant` auf.
  Die eigenen Maschinen verschwinden, die sechs eingebauten kommen zurück, und keine Diagnose sagt
  das. Für `[files]` würden die Ausschlüsse wegfallen. Das ist ein seltener Fall (eine generierte
  oder zusammenkopierte Datei), aber genau der, den M4 verhindern sollte. Belegt durch
  `befund_many_mistakes_do_not_bring_back_the_built_in_engines_silently`.
- Vorschlag: Mit einer Meldung samt `Effect::SectionDefaults` enden. Besser: Listen einmal
  elementweise laden (jeden Eintrag für sich deserialisieren), dann ist die Zahl der Fehler
  unerheblich.

#### P3v2-N4 – Watcher auf weiteren Anwendungsordnern liest bei jeder Dateiänderung neu ein

- Datei:Zeile: `crates/local/src/apps.rs:210-245`, `crates/local/src/apps_win.rs:14-18`.
- Beschreibung/Auswirkung: Jede Änderung unter `apps.extra_folders` außer reinen Zugriffen löst
  nach 2 s ein vollständiges Einlesen aus, also Startmenü plus aller Ordner mit
  COM-Auflösung jeder Verknüpfung. Das gilt auch für Log- und Einstellungsdateien portabler
  Programme in einem Ordner wie `D:\Tools`. Bei dauernder Aktivität (ein versehentlich
  eingetragener Datenträger) endet die Beruhigungsschleife `:237` nicht, und der Thread verarbeitet
  nur Ereignisse. Im Startmenü selbst ist das unkritisch.
- Vorschlag: Nur Ereignisse für `.lnk`, `.url`, `.exe`, `.appref-ms` und Ordner berücksichtigen
  und `Modify(Data)` anderer Dateien ignorieren. Die Beruhigungszeit nach oben begrenzen.

#### P3v2-N5 – Everything-IPC: Absenderprüfung, Doku, Instanzen

- Datei:Zeile: `crates/win/src/everything.rs:199` (`wParam == 0` gilt als zulässig), `:242`
  (fortlaufende Kennung 1, 2, 3 …), `:25` (feste Fensterklasse), `:463-473` (Live-Test),
  `SECURITY.md:51-56`.
- Beschreibung/Auswirkung:
  - `SECURITY.md` sagt „only with the id of the current query and only from Everything's
    window“. Eine Antwort mit `wParam = 0` wird aber ebenfalls angenommen, und die Kennung ist
    leicht zu erraten. Ein fremder Prozess desselben Benutzers kann also weiterhin Treffer
    unterschieben. Das bleibt ohne große Folgen (er kann ohnehin Fenster steuern), die Doku sollte
    es aber so sagen.
  - Dass Everything als `wParam` genau das Fenster `EVERYTHING_TASKBAR_NOTIFICATION` angibt, ist
    nur gegen das eigene Ersatzfenster geprüft. Everything ist hier nicht installiert, und
    `live_query_when_available` hat sich übersprungen. Weicht Everything davon ab, liefen alle
    Anfragen in die Zeitüberschreitung.
  - Eine Everything-Instanz unter eigenem Namen hat eine abgeleitete Fensterklasse und wird nicht
    gefunden. Nach Angaben von voidtools startet Everything 1.5 standardmäßig so.
- Vorschlag: Doku angleichen oder `wParam = 0` ablehnen. Den Live-Test einmal mit installiertem
  Everything ausführen. Verworfene Antworten im Debug-Log zählen. Optional `files.instance`
  unterstützen.

#### P3v2-N6 – Kleinigkeiten

- Datei:Zeile: `app/src/commands.rs:361-385` und `:346-357`, `ui/src/settings/Settings.svelte:126-133`,
  `crates/win/src/icons.rs:229-237`, `crates/local/src/obsidian/provider.rs:202-203`,
  `crates/local/src/obsidian/index.rs:15-29`.
- Beschreibung/Auswirkung:
  - **Befehle auf Laufzeit-Workern:** `settings_pick_path` und `local_status` sind synchrone
    Funktionen mit `#[tauri::command(async)]`. Sie laufen damit auf einem Worker der
    async-Laufzeit; der modale Dialog belegt ihn, solange er offen ist. Die Statusabfrage alle 3 s
    hat keinen Schutz gegen überlappende Aufrufe. Liegt `files.everything` auf einer Freigabe, die
    offline ist, stauen sich dort `is_file`-Aufrufe.
  - **Icon-Thread:** Der Zähler `restarts` gilt für die ganze Sitzung. Nach vier hängenden Aufrufen
    wird kein Thread mehr ersetzt, bis der fünfte zurückkehrt.
  - **Kommentar:** `provider.rs:202-203` beschreibt das Gegenteil des Verhaltens (siehe N1).
  - **`Note`:** Die öffentlichen Felder lassen sich nach `Note::new` ändern, ohne dass der
    vorbereitete Suchtext folgt.
- Vorschlag: Die beiden Befehle mit `spawn_blocking` ausführen; die Statusabfrage erst nach der
  Antwort neu planen. Den Zähler `restarts` zeitlich verfallen lassen. Kommentar korrigieren.
  `Note` mit privaten Feldern und Gettern versehen, oder die Felder dokumentiert als
  „nur über `new`“ führen.

## Was für 8.5 fehlt

Nichts: Die Phase ist mit 8.7 bestanden. Vor dem Abschluss sollte noch erledigt werden:

1. **P3v2-M1:** Indexübersetzung für `web.engines` und `obsidian.vaults` wie bei Integrationen,
   mit den vier `befund_`-Tests als Regressionstests. Dieser Befund kann eine fremde Suchmaschine
   oder einen Vault-Eintrag überschreiben.
2. N1–N6 sind klein. N1 und N2 betreffen den Alltag (Vault auf dem NAS, Dezimalzahlen) und lohnen
   sich zuerst.
3. Die Reviewer-Tests dieser Runde in die regulären Suites übernehmen.

## Reviewer-Tests

- `review-tests/phase-3-attempt-2.rs` (gehört nach `app/tests/review_phase3_v2.rs`; bindet
  `app/src/icons.rs` per `#[path]` ein, ohne die Datei zu ändern): 11 Tests plus zwei Unit-Tests
  aus `icons.rs`.
  - 6 `befund_`-Tests schlagen erwartungsgemäß fehl: M1 ×4, N2, N3.
  - `befund_reachable_vault_is_not_held_up_by_an_unreachable_one` (N1) ist `#[ignore]`
    (Netzwerk, TEST-NET-1-Adresse) und schlägt einzeln ausgeführt nach 21,0 s fehl.
  - `messung_lnk_with_icon_on_a_share` (`#[ignore]`) gibt nur Zeit und Ergebnis aus: 247 ms,
    Standardsymbol, keine Wartezeit. Die `.lnk` legt PowerShell im Temp-Ordner an und löscht sie
    danach.
  - Es bestehen:
    - `icon_targets_with_any_characters_never_panic` (20 000 Zufallsziele für `allowed_target`
      und `parse`, angenommen werden nur Laufwerkspfade und Apps-Ordner-Einträge)
    - `moving_and_removing_built_in_engines_in_one_save` (H2 gegen eine echte Datei)
    - `a_wrong_entry_in_an_exclusion_list_keeps_the_others` (M4)
  - Formatiert mit `rustfmt` und geprüft mit `cargo clippy -p scry-app --tests -- -D warnings`
    (sauber), während die Datei vorübergehend am Zielort lag.
- `review-tests/phase-3-attempt-2.test.ts` (gehört nach `ui/src/review/phase-3-attempt-2.test.ts`):
  8 Tests, alle bestehen.
  - Der Status wird nur abgefragt, solange die Seite offen ist (Fake-Timer).
  - Deutsche Statuszeilen für alle Zustände; „wird indexiert“ statt „kein Vault“ beim ersten Lauf.
  - Ein fehlgeschlagener Status wird angezeigt.
  - „Durchsuchen …“ trägt einen vorhandenen Ordner nicht doppelt ein, ein Fehler des Dialogs
    erscheint am Feld.
  - Pfadfelder haben den deutschen Platzhalter, und ein Komma bleibt Teil des Pfads.
  - `npm run check` mit der Datei am Zielort: 0 Fehler, 0 Warnungen.
- Beide Dateien lagen nur zum Ausführen am Zielort und sind wieder entfernt.
- Ausgeführt (Stand `ebd9475`):
  - `cargo fmt --all -- --check`: sauber.
  - `cargo clippy --workspace --all-targets -- -D warnings`: sauber.
  - `cargo test --workspace`: grün, 418 Tests (davon ein Doc-Test, 103 in `scry-local`,
    23 in `review_phase3_v1`), 4 ignoriert. Die Ersatzfenster-Tests für Everything liefen, weil
    kein echtes Everything läuft; `live_query_when_available` hat sich übersprungen.
  - `cargo test -p scry-app --test review_phase3_v1 -- --ignored`: beide `unreachable_vault_*`
    bestehen. Die Messung `messung_obsidian_full_text_per_keystroke` (Release) ergab die Zeiten
    unter P3-M3.
  - `cd ui; npm ci; npm run check; npm test`: grün (0 Fehler/Warnungen; 17 Dateien, 126 Tests).
    `npm ci` war nötig, weil der Worktree kein `node_modules` hatte. Es meldet EBADENGINE, weil
    auf diesem Rechner Node 22.15 läuft; das betrifft die Umgebung.
- Kein Probestart der App in dieser Runde: Die Änderungen sind durch Unit-, Komponenten- und
  Win32-Tests abgedeckt. Registry und Konfiguration des Nutzers wurden nicht berührt, ein Browser
  wurde nicht gesteuert.

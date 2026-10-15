# Review Phase 2 – Nachtrag (Versuch 3)

**Note: 8.8 / 10** — BESTANDEN (Schwelle 8.5)

Geprüfter Stand: `main`, Commit `b7503d6`. Gegenstand sind die Nacharbeiten `84cae14..b7503d6`
(7 Commits) zu den offenen Befunden aus Versuch 2 (Commit `0282eeb`, Note 8.6, Bericht
[phase-2-attempt-2.md](phase-2-attempt-2.md)). Bewertet wird der Stand von Phase 2 nach diesen
Nacharbeiten.

## Zusammenfassung

Alle zehn offenen Befunde aus Versuch 2 sind angegangen. Neun sind vollständig behoben, einer
weitgehend (P2v2-N1, Rest siehe P2v3-N1). Die Nacharbeit geht an mehreren Stellen über die
Vorschläge hinaus:

- **`edit.rs`** entfernt jetzt Schlüssel in Inline-Einträgen und schweigt nicht mehr. Ein Pfad,
  der nicht zur Datei passt, ist ein `EditError::Path`. Eine Speicherung ohne Wirkung ist
  `EditError::Unchanged`; die Oberfläche zeigt dann „Nicht gespeichert“ statt „Gespeichert“.
- **Positionsübersetzung:** Indizes von Integrationseinträgen gelten jetzt für die geladene
  Konfiguration und werden über `Loaded::positions` auf Positionen in der Datei übersetzt. Ein
  kaputter, vom Loader übersprungener Eintrag verschiebt die Bearbeitung also nicht mehr auf den
  falschen Eintrag. Eine Operation, die die ganze Liste ersetzt und damit den unsichtbaren Eintrag
  verlöre, wird als `SkippedEntries` abgelehnt. Fehler, die durch das Entfernen eines Eintrags nur
  den Index wechseln, gelten nicht als neu.
- **Diagnosen** tragen einen stabilen Code, Platzhalterwerte und Effekte (`Text`, `Effect`). Die
  Oberfläche formuliert sie auf Deutsch (`messages.ts`) und fällt ohne Übersetzung auf den
  englischen Text zurück. Die Settings-Befehle melden Fehler als `CommandError` mit Code. Zwei
  Tests stellen sicher, dass jeder Code des Backends eine deutsche Übersetzung hat.
- **Weitere Behebungen:** Das Einstellungsfenster zeigt Konfiguration, Diagnosen und Revision aus
  derselben Dateiversion (`file_view`). Fehler beim Schreiben des Autostart-Eintrags erscheinen in
  den Einstellungen, ebenso die Grenzfälle mit dem Task-Manager. „Beenden“ fragt bei
  ungespeicherten Einstellungen nach. Der Fenstertitel folgt der Sprache, live geprüft. Tray-Reload
  läuft im Hintergrund. `refused_backdrop` ersetzt das dauerhafte `effects_failed`. Ein
  Quelltextwächter prüft auf doppelt kodierte Zeichen.

Alle Prüfläufe sind grün. Rust hat jetzt 259 Tests (vorher 229), die Oberfläche 102 Vitest-Tests
(vorher 73). Darin enthalten sind die beiden übernommenen Reviewer-Testdateien aus Versuch 2; sie
bestehen.

Neu gefunden habe ich einen Befund mittlerer Schwere: Die **Ersatzsuche lässt sich im
Einstellungsfenster nicht abschalten**, obwohl der Hilfetext „leer schaltet sie ab“ verspricht
(P2v3-M1). Der Fehler ist älter als die Nacharbeit, war aber bisher unentdeckt. Dazu kommen drei
niedrige Befunde: Gehaltenes `Tab` schließt das Aktionspanel wieder (N1). Nach „Nicht
gespeichert: keine Änderung“ bleibt das Formular ungespeichert, und auch „Speichern und
beenden“ scheitert dann jedes Mal (N2). Dazu Kleinigkeiten (N3). Keiner davon verhindert die
Abnahme.

## Prüfläufe

| Lauf | Ergebnis |
|---|---|
| `cd ui; npm ci` | ok (nur `EBADENGINE`-Warnungen: lokales Node älter als von `jsdom` verlangt; Umgebung, kein Befund), 0 Schwachstellen |
| `npm run check` | 0 Fehler, 0 Warnungen (4477 Dateien) |
| `npm test` | 13 Dateien, 102 Tests, alle grün |
| `npm run build` | ok |
| `cargo fmt --all -- --check` | ok |
| `cargo clippy --workspace --all-targets -- -D warnings` | ok |
| `cargo test --workspace` | 259 bestanden, 1 ignoriert, 0 fehlgeschlagen (App: 27 Unit-Tests, 7 + 7 übernommene Reviewer-Tests, 2 Quelltextprüfungen) |
| `cargo deny check` | advisories, bans, licenses, sources ok (nur Hinweise auf doppelte Versionen) |

GitHub Actions laufen derzeit nicht (Abrechnung des Kontos); das wird nicht gewertet.

**Reviewer-Tests am Zielort:** `review-tests/phase-2-attempt-3.rs` als
`app/tests/review_phase2_v3.rs`: 7 von 7 bestanden; `cargo clippy -p scry-app --tests -D warnings`
und `cargo fmt --check` sauber. `review-tests/phase-2-attempt-3.test.ts` als
`ui/src/review/phase-2-attempt-3.test.ts`: 6 bestanden, 3 `befund_`-Tests schlagen erwartungsgemäß
fehl; `npm run check` sauber. Beide Kopien sind wieder entfernt.

**Probestart** mit `scry.exe` aus dem Target-Verzeichnis, frisch gebaut nach `npm run build`.
Umgebung: `SCRY_CONFIG_DIR`, `SCRY_DATA_DIR`, `SCRY_CACHE_DIR`, `SCRY_LOG_DIR` und
`WEBVIEW2_USER_DATA_FOLDER` unter `%TEMP%\scry-review-p2v3`; `autostart = false`, Hotkey
`Ctrl+Alt+Shift+F11`, `log_level = "debug"`, `language = "de"`. Vorher geprüft: Unter
`HKCU\…\Run` und `StartupApproved\Run` gibt es keinen Wert `Scry`.

- Per EnumWindows gefunden: Launcherfenster, Watcher-Fenster „Scry appearance“, Tray- und
  Single-Instance-Fenster.
- `scry.exe --settings`: Die zweite Instanz endet mit Code 0. In der laufenden Instanz erscheint
  „Scry – Einstellungen“ (zentriert, `x=460 y=196`, 1016 × 759 laut Log).
- **P2v2-N5, Fenstertitel:** `language = "en"` in die Datei geschrieben. Das Log zeigt genau ein
  „configuration applied source=Watcher“, danach heißt dasselbe Fenster „Scry – Settings“.
- Ungültiges TOML gespeichert: „configuration not applied: the file is not valid TOML“. Nach der
  Korrektur wird die Datei wieder angewandt.
- `WM_CLOSE` an das saubere Einstellungsfenster schließt es, der Prozess läuft weiter.
- Danach habe ich den Prozess beendet und die Ordner entfernt. Es wurde kein `Run`- oder
  `StartupApproved`-Wert angelegt.
- Nicht live geprüft: Tray-Menü, Beenden mit ungespeicherten Änderungen und der Autostart-Schalter
  (die Registry des Nutzers bleibt unberührt). Diese drei habe ich über Code und Tests geprüft.

## Nachprüfung der Befunde aus Versuch 2

| Befund | Status | Nachweis |
|---|---|---|
| P2v2-M1 Leeren eines Felds in Inline-Einträgen still verworfen | behoben | `crates/config/src/edit.rs:585-643`: `remove` behandelt `Item::Value(Value::Array)` mit weiterem Pfad (Element einwickeln, rekursiv entfernen, zurückschreiben). Unpassende Pfade sind Fehler statt `Ok(())` (`:596`, `:612`, `:625`, `:640`). Speicherungen ohne Wirkung meldet `:225-228` als `EditError::Unchanged`; daraus wird `SaveResult::Unchanged` (`app/src/commands.rs:191-213`) und „Nicht gespeichert“ (`Settings.svelte:153-156`). Tests: `edit.rs:891` `keys_inside_inline_entries_are_removed`, `:915`, `:965`; übernommener Reviewer-Test `clearing_a_field_of_an_inline_entry_is_saved`; `Settings.test.ts` „does not report a save that changed nothing as saved“; Reviewer-Tests v3 `inline_entries_after_a_skipped_one_are_edited_in_place`, `a_save_without_effect_writes_nothing`. `docs/settings.md:17-21` beschreibt das. |
| P2v2-N1 Gehaltenes `Alt+Zahl`/Kürzel wiederholt die Aktion | weitgehend behoben | `ui/src/launcher/Launcher.svelte:191-196` prüft `e.repeat` zentral vor dem `switch`; `logic.ts:88-95` (`repeatsWhileHeld`: nur `move`/`page`). Tests: `logic.test.ts:87`, `Launcher.test.ts:252-277`, übernommene `held_alt_number_runs_the_action_once` und `held_action_shortcut_runs_once`; v3: Pfeile wiederholen, `Ctrl+,` einmal. Rest: Das Aktionspanel prüft `e.repeat` für `Tab`/`Escape` nicht, siehe P2v3-N1. |
| P2v2-N2 `settings_load` mischt aktive Konfiguration und Datei-Revision | behoben | `app/src/commands.rs:147-178`: `file_view` liefert Konfiguration, Diagnosen und Revision aus demselben Text. Bei ungültigem TOML kommt die aktive Konfiguration mit dem Parse-Fehler; Speichern lehnt das ab. Weil Speichern dieselbe Version parst, passt auch die Positionsübersetzung zur Anzeige. Test `commands.rs:349` `the_window_sees_one_version_of_the_file`. |
| P2v2-N3 Autostart: Schreibfehler unsichtbar, Grenzfälle | behoben | (a) `autostart.rs:85-94` `current` behält den Fehler des letzten Abgleichs, solange sich der Zustand nicht geändert hat; angezeigt in `Settings.svelte:309-311`. (b) `:102` entfernt den Eintrag bei `disabled-by-user`, wenn `general.autostart = false`. (c) Hinweis nur bei eingeschaltetem Formularwert (`Settings.svelte:87`, `:312`). Tests `autostart.rs:211`, `:228`; v3 „shows a failed autostart write, and the Task Manager note only while autostart is on“. |
| P2v2-N4 „Beenden“ verwirft ungespeicherte Einstellungen | behoben | `app/src/commands_app.rs:56-89` (`quit_step`, `quit_or_ask`: Fenster zeigen, `settings-close-requested` mit `quit: true`), `commands.rs:239-254` (`settings_close(quit)`), `Settings.svelte:183-199`, `:289-296` („Speichern und beenden“ / „Verwerfen und beenden“ / „Abbrechen“). Tests `commands_app.rs:246`, `Settings.test.ts:211-249` (auch: kein Beenden, wenn Speichern scheitert); v3 „discarding before quitting quits“. Die Verdrahtung auf dem Hauptthread selbst ist ungetestet (braucht ein `AppHandle`). |
| P2v2-N5 Englische Reste | behoben (Kleinigkeiten offen) | Diagnosen mit Code, Werten und Effekten (`load.rs:45-262`, `validate.rs`, `integrations*.rs`), deutsch in `ui/src/settings/messages.ts`, angezeigt in `Diagnostics.svelte:47` und `Settings.svelte:301`, `:306`. `CommandError` mit Codes (`app/src/errors.rs`), angezeigt per `commandErrorText` auf allen Seiten. Gründe ausgefallener Quellen über `providerErrorText` (`i18n.ts:165-169`). Titel in `reload.rs:117-119`, live bestätigt. Wächtertests `messages.test.ts` („every code of scry-config“, „every code the backend sends“); v3 `every_diagnostic_of_a_broken_file_has_a_code` (eine Beispieldatei mit Problemen aus allen Abschnitten, alle mit Code). Rest: englische Details, siehe P2v3-N3. |
| P2v2-N6 Lesefehler heißen „cannot write“ | behoben | `edit.rs:91-99`, `:135` (`EditError::Read`), `errors.rs:76-84` (Code `read`), `texts.ts` „Auf die Datei kann nicht zugegriffen werden“. Tests `edit.rs:1098`, `errors.rs`, übernommener Reviewer-Test, v3 `reading_and_writing_failures_have_their_own_words`. |
| P2v2-N7 `api.providers` im Launcher ohne Freigabe | behoben | Aus `ui/src/lib/ipc.ts` entfernt; übernommener Wächtertest `every_launcher_command_is_granted_to_the_launcher` besteht. |
| P2v2-N8 Doppelt kodierte Zeichen | behoben | `edit.rs:408`, `:525` korrigiert; `app/tests/source_text.rs` prüft alle Textdateien außer `docs/reviews/` auf cp1252-Doppelkodierung, BOM und Ersatzzeichen (mit Selbsttest des Detektors). |
| P2v2-N9 Kleinigkeiten | behoben | Tray-Reload über `spawn_blocking` (`tray.rs:23-41`, `:89-98`, Test `:158`). `refused_backdrop` mit `effective_backdrop`/`after_styling` (`appearance.rs:51-74`, Test `:197`; Restpunkt siehe P2v3-N3). Chip-Entfernen nach Index (`Field.svelte:187`, Test `pages.test.ts`). Präfix-Hinweis umformuliert (`texts.ts`, `settings.md:53-55`, Test `pages.test.ts`). CHANGELOG-Testaussage präzisiert. |

## Bewertung nach Kriterien

| Kriterium | Gewicht | Teilnote | Begründung |
|---|---|---|---|
| Korrektheit & Robustheit | 30 % | 8.7 | M1 und N1–N4, N6 sind sauber behoben. Die Positionsübersetzung schließt eine Fehlerklasse, die bisher niemand gemeldet hatte (Bearbeitung eines falschen Eintrags hinter einem kaputten). Kein Speichern meldet mehr fälschlich Erfolg für eine wirkungslose Änderung. Abzüge: Die Ersatzsuche lässt sich über das Fenster nicht abschalten, mit „Gespeichert“, wenn die Datei ein eigenes Keyword hat (P2v3-M1). Gehaltenes `Tab` lässt das Panel aufblitzen (N1). Nach „unverändert“ bleibt das Formular in einem Zustand, den nur „Verwerfen“ auflöst (N2). |
| Feature-Vollständigkeit | 20 % | 8.8 | Der Phasenumfang ist vollständig. Neu sind deutsche Diagnosen und Befehlsfehler, ein Fenstertitel, der der Sprache folgt, Nachfrage beim Beenden, sichtbare Autostart-Fehler und eine erklärte Ablehnung bei unsichtbaren Einträgen. Abzug: Eine laut Hilfetext vorhandene Einstellung (Ersatzsuche aus) ist im Fenster nicht erreichbar (M1). |
| Sicherheit | 15 % | 8.9 | Gehaltene Tasten führen keine Aktionen mehr mehrfach aus. Unsichtbare Einträge gehen beim Speichern nicht verloren. Diagnosen geben keine Klartext-Secrets weiter (Code `plaintext-secret` ohne Wert, geprüft in `load.rs:954`). Rechte je Fenster unverändert streng. Offen wie zuvor: `certificate_inspect` erreicht aus dem Einstellungsfenster beliebige `https`-Hosts (für den Zweck vertretbar). |
| Testqualität & Abdeckung | 15 % | 8.7 | +30 Rust- und +29 Vitest-Tests. Wächter für Übersetzungscodes und Doppelkodierung. Reine Funktionen für Beenden, Tray-Aktion und Hintergrundeffekt machen die App-Logik testbar; die Reviewer-Tests sind übernommen. Abzüge: Die Verdrahtung über `AppHandle` (`quit_or_ask`, `refresh_appearance`, `reload_from_disk`) bleibt ungetestet. Der Test `Launcher.test.ts:266` behauptet im Kommentar „Tab held: the panel opens once“, schickt aber keine Wiederholung an das Panel (deshalb blieb N1 unentdeckt). |
| Codequalität & Architektur | 10 % | 8.8 | `Text`/`Effect` statt angehängter Zeichenketten, ein `CommandError` für alle Settings-Befehle, `file_view` und `file_positions` als testbare reine Funktionen, `MenuAction` statt Logik im Event-Handler. Abzüge: `refused_backdrop` wird pro Fenster überschrieben und hängt von der Reihenfolge ab; `set` erlaubt in Inline-Listen anders als in Tabellenlisten das Ersetzen eines Eintrags durch einen einfachen Wert (beides N3). |
| Dokumentation | 10 % | 8.7 | CHANGELOG, `settings.md` und `launcher.md` beschreiben die Nacharbeit genau (Unchanged, unsichtbare Einträge, Beenden, Tastenwiederholung). Abweichungen: `launcher.md:33` verspricht, ein gehaltenes `Tab` öffne das Panel einmal (N1); der Hilfetext der Ersatzsuche verspricht „leer schaltet sie ab“ (M1). |

**Rechnung:** 0.30 · 8.7 + 0.20 · 8.8 + 0.15 · 8.9 + 0.15 · 8.7 + 0.10 · 8.8 + 0.10 · 8.7
= 2.610 + 1.760 + 1.335 + 1.305 + 0.880 + 0.870 = **8.760 → 8.8**

## Neue Befunde

### Mittel

#### P2v3-M1 – Ersatzsuche lässt sich im Einstellungsfenster nicht abschalten

- Datei:Zeile: `ui/src/settings/Field.svelte:32` (`setText`: leerer Text wird `null`),
  `ui/src/settings/diff.ts:56` (ein leerer Wert wird zur Entfernen-Operation),
  `ui/src/settings/labels.ts:36` (Hilfetext „leer schaltet sie ab“), dazu
  `crates/config/src/model.rs:217-230` (Voreinstellung `"g"`, „empty disables the fallback“) und
  `docs/configuration.md:93` (`""` disables it).
- Beschreibung: `search.fallback` ist die einzige Einstellung, bei der „leer“ etwas anderes
  bedeutet als „Voreinstellung“. Das Fenster kennt diesen Unterschied nicht. Ein geleertes Feld
  wird zu `{ path: ["search", "fallback"] }` ohne Wert, also zum Entfernen des Schlüssels, und
  damit gilt wieder `"g"`.
  - Steht in der Datei ein eigenes Keyword (z. B. `"ddg"`), meldet das Fenster „Gespeichert“.
    Danach steht im Feld `g`, und die Websuche als Rückfall bleibt aktiv.
  - Setzt die Datei kein Keyword, meldet das Fenster seit dieser Nacharbeit „Nicht gespeichert …
    Ein geleertes Feld, das in der Datei nicht gesetzt ist, behält seine Voreinstellung“. Das
    widerspricht dem Hilfetext darüber.
- Auswirkung: Die Funktion „Ersatzsuche abschalten“, die Hilfetext und Doku zusagen, ist über die
  Oberfläche nicht erreichbar. Im ersten Fall gibt es zudem eine Erfolgsmeldung für ein anderes
  Ergebnis als das gewünschte. Belegt durch `befund_clearing_the_fallback_disables_it` und
  `befund_clearing_the_fallback_in_the_window_writes_an_empty_keyword`. Das Backend selbst ist
  korrekt: Die Gegenprobe `an_empty_fallback_is_stored_but_a_removal_restores_the_default` zeigt,
  dass ein gesendetes `""` die Ersatzsuche abschaltet.
- Vorschlag: Für Felder, deren Schema ein leeres Zeichenkettenfeld erlaubt und deren Voreinstellung
  nicht leer ist, `""` als Wert senden statt zu entfernen. Das lässt sich am Schema erkennen oder
  als Liste wie `labels.ts` pflegen. Einfacher wäre ein eigener Schalter „Ersatzsuche“ neben dem
  Keyword. In beiden Fällen den Reviewer-Test übernehmen.

### Niedrig

#### P2v3-N1 – Gehaltenes `Tab` öffnet das Aktionspanel und schließt es gleich wieder

- Datei:Zeile: `ui/src/launcher/ActionPanel.svelte:41-42` (`Escape`/`Tab` → `onclose()` ohne
  Blick auf `e.repeat`), `docs/launcher.md:32-34`, `ui/src/launcher/Launcher.test.ts:266-270`.
- Beschreibung: Der Launcher ignoriert jetzt Wiederholungen von `Tab`. Das Panel fokussiert aber
  beim Öffnen sein Filterfeld, sodass die erste automatische Wiederholung (nach etwa 0,5 s) dort
  ankommt. `Tab` schließt das Panel, und die weiteren Wiederholungen ignoriert wieder der Launcher.
  Ein etwas zu lang gehaltenes `Tab` lässt das Panel also kurz aufblitzen; die Doku sagt das
  Gegenteil. Der Launcher-Test öffnet das Panel mit einem einzelnen `Tab` und schließt es mit
  `Escape`; die Wiederholung im Panel prüft er nicht.
- Auswirkung: Bedienfehler ohne Folgen für Daten. Belegt durch
  `befund_held_tab_opens_the_action_panel_once`.
- Vorschlag: Im Panel `e.repeat` für `Tab` und `Escape` ignorieren (wie für `Enter`).

#### P2v3-N2 – Nach „Nicht gespeichert: keine Änderung“ bleibt das Formular ungespeichert

- Datei:Zeile: `ui/src/settings/Settings.svelte:153-156`, `:183-188` (`saveAndClose`).
- Beschreibung: `Unchanged` heißt: Die Datei sagt schon, was das Formular zeigt. Typisch ist ein
  geleertes Feld, für das ohnehin die Voreinstellung gilt. Die Bearbeitung bleibt aber offen
  („the edits stay“), das Fenster gilt weiter als ungespeichert, und jeder weitere Speicherversuch
  liefert dieselbe Meldung. Schließen und Beenden fragen deshalb immer wieder nach, und
  „Speichern und schließen/beenden“ scheitert jedes Mal. Der einzige Ausweg ist „Verwerfen“, obwohl
  nichts verloren ginge.
- Auswirkung: Verwirrende Schleife, kein Datenverlust (getestet in v3: „a save without effect is not
  reported as saved and does not quit“).
- Vorschlag: Bei `unchanged` neu laden (`load()`), damit das Feld den wirksamen Wert zeigt, und
  einen neutralen Hinweis geben („Keine Änderung: Es gilt die Voreinstellung …“). Beim Schließen
  oder Beenden gilt die Frage dann als beantwortet.

#### P2v3-N3 – Kleinigkeiten

- `app/src/reload.rs:113-116` mit `app/src/launcher.rs:185-186`: Der wirksame Hintergrundeffekt
  wird einmal vor der Schleife über alle Fenster bestimmt, und jedes `style` überschreibt
  `refused_backdrop`. Lehnt Windows den Effekt beim ersten Fenster ab und nimmt ihn beim zweiten
  an, ist die Ablehnung wieder vergessen. Das erste Fenster bleibt dann ohne Effekt und
  durchsichtig. Ob Windows je Fenster unterschiedlich antwortet, ist offen; die Reihenfolge der
  Fenster ist zufällig (`webview_windows()` ist eine Map). Vorschlag: Ergebnis aller Fenster
  zusammenfassen (eine Ablehnung genügt).
- Englische Details in der deutschen Oberfläche: `save.failed.path` zeigt die englische
  `EditError::Path`-Meldung (`Settings.svelte:125`). `wrong-type`, `unknown-value` und
  `invalid-value` setzen serde-Texte als Werte ein („Falscher Typ: string "wide", erwartet: u32“).
  `history_clear` und `config_reload` liefern nur `failed` mit englischem Text. Befehlsfehler
  zeigen den englischen Text in Klammern. Das ist bewusst so (Rückfall) und in `settings.md:31-32`
  erwähnt; für eine vollständige Übersetzung fehlen Codes für Pfadfehler und für die Typnamen.
- `crates/config/src/edit.rs:399-405`: `set` mit leerem Restpfad ersetzt in einer Inline-Liste ein
  Element durch jeden Wert, auch einen einfachen. In Tabellenlisten lehnt `:380-383` das ab
  („must be a table“). Die Oberfläche schickt so etwas nicht; die Prüfung sollte aber für beide
  Schreibweisen gleich sein.

## Was für 8.5 nötig ist

Erfüllt. Empfohlen wird, **P2v3-M1** zeitnah zu beheben: Die Oberfläche verspricht eine
Einstellung, die sie nicht setzen kann, und meldet im häufigeren Fall „Gespeichert“. N1 und N2 sind
klein und sollten mitgehen. Nach `CLAUDE.md` bekommt die Behebung einen weiteren Nachtrags-Review
von Phase 2.

## Reviewer-Tests

- `review-tests/phase-2-attempt-3.rs` (gehört nach `app/tests/review_phase2_v3.rs`): 7 Tests, alle
  bestehen. Sie sichern die Behebungen an Stellen ab, die die Paket-Tests nicht abdecken:
  - Inline-Liste mit übersprungenem Element: Feld leeren, Eintrag entfernen, anhängen.
  - Ein Duplikat zählt als übersprungen; die ganze Liste zu entfernen wird abgelehnt.
  - Die häufige Schreibweise `[integrations.services]` ohne doppelte Klammern wird beim Anhängen
    nicht überschrieben (`path`-Fehler, Datei unverändert).
  - Eine wirkungslose Speicherung schreibt nichts, auch keine `.bak`.
  - Gegenprobe zu M1: `""` schaltet die Ersatzsuche ab, Entfernen bringt `"g"` zurück.
  - Alle Diagnosen einer Beispieldatei mit Problemen aus allen Abschnitten haben einen Code,
    Effekte stehen am auslösenden Fehler.
  - Lese- und Schreibfehler sind unterschieden.
- `review-tests/phase-2-attempt-3.test.ts` (gehört nach `ui/src/review/phase-2-attempt-3.test.ts`):
  9 Tests. Davon schlagen 3 `befund_`-Tests erwartungsgemäß fehl: P2v3-M1 ×2 (`diffOps` und
  Settings-Fenster) und P2v3-N1. Es bestehen:
  - Gehaltene Pfeile bewegen weiter, gehaltenes `Ctrl+,` öffnet die Einstellungen einmal.
  - „Unverändert“ meldet nicht „Gespeichert“ und beendet nicht.
  - „Verwerfen und beenden“ ruft `settings_close` mit `quit: true`.
  - Autostart: Schreibfehler werden angezeigt, der Task-Manager-Hinweis nur bei eingeschaltetem
    Autostart.
  - Diagnosen erscheinen deutsch samt Effekt, mit englischem Rückfall bei unbekanntem Effekt.
- Beide Dateien wurden nur zum Ausführen an den Zielort kopiert und danach wieder entfernt.
- Ausgeführt: alle Prüfläufe laut Auftrag (grün) und der oben beschriebene Probestart mit
  isolierter Umgebung.

# Review Phase 3 – Local sources (Versuch 1)

**Note: 7.5 / 10** — NICHT BESTANDEN (Schwelle 8.5)

Geprüfter Stand: Branch `phase-3`, Commit `31c4a55`; Umfang `git diff 0282eeb..31c4a55` (71 Dateien,
+9910/−23). `0282eeb` ist der eingemergte Stand von Phase 2; dessen Befunde (P2-*) werden getrennt
nachgearbeitet und sind nicht Gegenstand dieses Reviews.

## Zusammenfassung

Phase 3 liefert alle Quellen der Roadmap: Anwendungen aus dem Startmenü und dem Apps-Ordner
(Store-Apps, Explorer, Systemsteuerung) mit Shell-Icons und „Als Administrator ausführen“, Dateien
über die IPC von Everything (global ab drei Zeichen, `f` mit Everything-Syntax, Text-Vorschau,
Ausschlüsse, Start von Everything), Obsidian (Vault-Erkennung, Frontmatter, Tags, Überschriften,
Volltext mit Ausschnitt, Live-Index über einen Watcher), Rechner mit Funktionen, Prozenten,
Zahlensystemen und Einheiten, Websuche mit Fallback, Systembefehle mit Bestätigung plus 35
Einstellungsseiten und Werkzeuge, Fensterwechsel und „zuletzt kopiert“ (nur im Speicher). Die
Fachlogik liegt sauber hinter kleinen Traits (`AppCatalog`, `FileIndex`, `SystemControl`,
`WindowSource`) und ist mit 96 Unit-Tests ohne Fenster geprüft; die Windows-Teile sind schmal, jeder
`unsafe`-Block hat einen SAFETY-Kommentar. Gut gelöst sind außerdem: die Engine entfernt Datei-Icons
und Bild-Vorschauen aus Ergebnissen entfernter Provider, auch für „zuletzt benutzt“; Fensteraktionen
prüfen Handle und Prozess-ID; der Verlauf speichert keine Vorschauen; momentane Ergebnisse werden
nicht gelernt. Alle Prüfläufe sind grün, der Probestart zeigt geringe Last (426 Notizen in 1,25 s,
386 Anwendungen in 1,36 s, im Leerlauf ~0,05 s CPU in fünf Minuten, 61 MB Arbeitsspeicher).

Für die Abnahme reicht es noch nicht:

- **Ein Dateipfad mit Umlaut kann Scry beenden** (P3-H1). Der Handler des `scry-icon`-Protokolls
  schneidet den Pfad bei Byte 17 und panikt, wenn dort ein Mehrbyte-Zeichen liegt
  (`C:\Users\Jörg\Bücher\…`). Er läuft im COM-Callback von WebView2; die Panik bricht den Prozess ab.
- **Die Suchmaschinen lassen sich in den Einstellungen im Normalfall nicht bearbeiten** (P3-H2).
  Ohne `[web]` in `scry.toml` zeigt das Fenster die sechs eingebauten Maschinen. Hinzufügen
  scheitert („index 6 is beyond the 0 entries“), Ändern wird abgelehnt, Entfernen meldet
  „Gespeichert“ und bewirkt nichts.
- Dazu kommen: eine verspätete Antwort von Everything gilt als Ergebnis der nächsten Anfrage
  (P3-M1); ein Vault auf einer nicht erreichbaren Freigabe hält Start und Tray-„Neu laden“ je ~21 s
  auf (P3-M2); die Obsidian-Suche schreibt bei jedem Tastendruck den ganzen Volltext klein (P3-M3);
  ein einziger Fehler in `[web]`, `[files]`, `[apps]` oder `[obsidian]` setzt den ganzen Abschnitt
  zurück, eigene Suchmaschinen und Ausschlüsse fallen weg (P3-M4).

## Status früherer Befunde

Für Phase 3 ist dies der erste Bericht; frühere Befunde gibt es nicht. Die offenen Punkte von
Phase 2 (P2-H1 bis P2-N14) werden in einem eigenen Strang bearbeitet und hier nicht bewertet.

## Bewertung nach Kriterien

| Kriterium | Gewicht | Teilnote | Begründung |
|---|---|---|---|
| Korrektheit & Robustheit | 30 % | 6.9 | Provider, Rechner, Frontmatter, Everything-Parser (Grenzen geprüft, 20 000 verfälschte Antworten ohne Panik), Fensteraktionen und Systembefehle arbeiten korrekt. Abzüge: Absturz durch Pfade mit Umlaut (H1), Suchmaschinen-Editor im Normalfall kaputt (H2), verschobene Everything-Antworten (M1), 21-s-Blockaden bei Netzwerk-Vaults (M2), Abschnitt fällt bei einem Fehler komplett auf Standardwerte (M4), Panik im Obsidian-Ausschnitt (N1), Grenze der Anwendungssuche wirkungslos (N4). |
| Feature-Vollständigkeit | 20 % | 7.8 | Alle Quellen der Roadmap sind vorhanden und bedienbar, inklusive Store-Apps, Bestätigung, Fallback-Websuche und Einstellungsseite. Es fehlen bzw. funktionieren nicht: Bearbeiten der eingebauten Suchmaschinen (H2), Filtern in `cb` (N2), dokumentiertes `=sqrt 2` (N3), Komfort der Einstellungsseite (Status der Quellen, Dateiauswahl, N9), neue Programme erscheinen erst nach bis zu zehn Minuten (N4). |
| Sicherheit | 15 % | 7.8 | Das Icon-Protokoll lehnt UNC- und Gerätepfade in allen geprüften Schreibweisen ab; ein Test mit einer `.url`-Datei, deren Symbol auf einer Freigabe liegt, und mit `shell:AppsFolder\{Netzwerk-GUID}\…` führte zu keinem Netzwerkzugriff. Entfernte Ergebnisse verlieren lokale Verweise, gefährliche Systembefehle fragen nach, Fenster-Handles werden gegen die PID geprüft. Abzüge: jede Web-View-Anfrage mit passendem Pfad beendet den Prozess (H1); Antworten auf das Everything-Fenster werden weder dem Absender noch der Anfrage zugeordnet (M1); ein Tippfehler in `[files]`/`[obsidian]` hebt die Ausschlüsse auf (M4); `SECURITY.md` beschreibt die neue Angriffsfläche nicht (N8). |
| Testqualität & Abdeckung | 15 % | 7.4 | 96 Unit-Tests in `scry-local` mit Fakes für Index, Fenster und Systembefehle, echte Win32-Tests (Startmenü, Apps-Ordner, Icons, Fensterliste), UI-Tests für die neue Seite und Icon-URLs. Es fehlen Tests, die H1 (Nicht-ASCII-Pfade im Protokoll), H2 (Speichern gegen eine Datei ohne `[web]`; der UI-Test prüft nur gegen einen Mock mit Liste in der Datei) und M1 (Everything-Ersatzfenster) aufgedeckt hätten, außerdem Last- und Zeitverhalten (M2, M3). |
| Codequalität & Architektur | 10 % | 8.2 | Klare Schichten, kleine Traits, gut kommentiert, Hintergrund-Threads und `spawn_blocking` an den richtigen Stellen. Abzüge: Byte-Slicing auf `&str` im Protokoll, ein einziger Icon-Thread ohne Nachrichtenschleife und Neustart (N6), CPU-Arbeit im `async fn search` (M3), Cache-Schlüssel verhindern das Neuladen, das `reload.rs` verspricht (N4), Dateisystem-Prüfungen in der Validierung (M2). |
| Dokumentation | 10 % | 7.8 | `launcher.md`, `configuration.md`, `settings.md`, Beispielkonfiguration, CHANGELOG und README beschreiben die Quellen weitgehend zutreffend. Abweichungen: `=sqrt 2`, „always ask for confirmation“, „refreshed every ten minutes“, das Überspringen fehlerhafter Suchmaschinen, „Child processes … Everything IPC“; `SECURITY.md` ohne Icon-Protokoll und fremde IPC-Antworten (N8). |

**Rechnung:** 0.30 · 6.9 + 0.20 · 7.8 + 0.15 · 7.8 + 0.15 · 7.4 + 0.10 · 8.2 + 0.10 · 7.8
= 2.07 + 1.56 + 1.17 + 1.11 + 0.82 + 0.78 = **7.51 → 7.5**

## Befunde

### Hoch

#### P3-H1 – Pfade mit Mehrbyte-Zeichen an Byte 17 lassen den Icon-Handler panisch abbrechen

- Datei:Zeile: `app/src/icons.rs:25` (`target[..17].eq_ignore_ascii_case(…)`), `:61` (Aufruf in
  `handle`, vor `spawn_blocking`); aufgerufen aus dem `WebResourceRequested`-Callback von WebView2
  (wry 0.57, `src/webview2/mod.rs:1029`), ohne `catch_unwind` in Tauri.
- Beschreibung: `allowed_target` prüft auf `shell:AppsFolder\`, indem es die ersten 17 **Bytes**
  als `&str` herausschneidet. Liegt Byte 17 mitten in einem Zeichen, panikt Rust („end byte index
  17 is not a char boundary; it is inside 'ü'“). Beispiele: `C:\Users\Jörg\Bücher\Liste.pdf`,
  `C:\Daten\Äpfel_Öl.txt`. Die Panik passiert auf dem Hauptthread innerhalb eines
  `extern "system"`-COM-Callbacks; sie kann dort nicht abgewickelt werden, der Prozess endet.
- Auswirkung: Erscheint ein solcher Pfad als Ergebnis (Everything-Datei oder -Ordner, Programm
  eines Fensters, Startmenü-Eintrag), fordert die Oberfläche sein Icon an und Scry stürzt ab. Bei
  deutschen Ordner- und Dateinamen ist das ein alltäglicher Fall. Belegt durch
  `befund_icon_target_with_umlaut_near_byte_17_does_not_panic`.
- Vorschlag: `target.get(..17)` bzw. `target.as_bytes()[..17].eq_ignore_ascii_case(…)` verwenden;
  den Handler zusätzlich mit `catch_unwind` umgeben und mit 500 antworten. Test mit Nicht-ASCII-
  Pfaden für `allowed_target` und `parse`.

#### P3-H2 – Eingebaute Suchmaschinen lassen sich in den Einstellungen nicht hinzufügen, ändern oder entfernen

- Datei:Zeile: `app/src/commands.rs:138` (`settings_load` liefert die wirksame Konfiguration mit
  den sechs Standard-Suchmaschinen), `ui/src/settings/diff.ts:65-77` (indexbasierte Operationen),
  `crates/config/src/edit.rs:286-292` (Index hinter dem Ende) und `:498-520` (Entfernen eines
  fehlenden Pfads ist ein stilles No-op), `ui/src/settings/Settings.svelte:309-321`.
- Beschreibung: Ohne `[web]` in `scry.toml` (der Normalfall) zeigt die Seite „Lokale Quellen“ die
  sechs eingebauten Maschinen. Änderungen werden als Operationen auf `web.engines[i]` geschickt, die
  Datei enthält aber keine Liste:
  - **Hinzufügen** → `web.engines[6]` → „index 6 is beyond the 0 entries“, Speichern scheitert.
  - **Ändern** einer Maschine ab Index 1 scheitert ebenso. Bei Index 0 entsteht ein
    `[[web.engines]]` nur mit dem geänderten Feld. Damit ist die Konfiguration ungültig, und das
    Speichern wird abgelehnt.
  - **Entfernen** → No-op, die Oberfläche meldet „Gespeichert“, die Maschine bleibt.
- Auswirkung: Die zugesagte Funktion „Web search engines (a list: add, edit, remove)“
  (`docs/settings.md:35`) funktioniert erst, wenn der Nutzer die Liste von Hand in die Datei
  schreibt. Der UI-Test in `Settings.test.ts` übersieht das, weil sein Mock die Liste schon „in der
  Datei“ hat. Belegt durch `befund_adding_a_web_engine_to_the_built_in_list_can_be_saved`,
  `befund_editing_a_built_in_web_engine_can_be_saved` und
  `befund_removing_a_built_in_web_engine_takes_effect`. Der UI-Test „sends index-based operations
  for the built-in engines“ zeigt die Operationen, die die Oberfläche dabei schickt.
- Vorschlag: Bei jeder Änderung einer Liste, deren Wert in der Datei fehlt (Standardwert), die
  ganze Liste schreiben (`diffOps` kennt die Datei nicht, also im Backend: `edit::apply` füllt fehlende
  Arrays vor indexbasierten Operationen mit dem wirksamen Wert). Alternativ liefert
  `settings_load` zusätzlich, welche Pfade aus der Datei stammen. Test gegen eine echte leere Datei.

### Mittel

#### P3-M1 – Eine verspätete Everything-Antwort wird der nächsten Anfrage zugeordnet

- Datei:Zeile: `crates/win/src/everything.rs:27-28` (feste `REPLY_ID`), `:182` (einzige Prüfung:
  `dwData == REPLY_ID`), `:299` (`REPLY` wird vor dem Senden geleert), `:303-323`.
- Beschreibung: Alle Anfragen nutzen dasselbe Antwortfenster und dieselbe Kennung. Läuft eine
  Anfrage in die Zeitüberschreitung (2 s, z. B. bei `content:`-Suchen oder während Everything seine
  Datenbank aufbaut), wartet Everythings Antwort, bis der Thread wieder Nachrichten verarbeitet. Das
  geschieht während der nächsten Anfrage: Die alte Antwort landet in `REPLY` und wird als Ergebnis
  der neuen zurückgegeben. Antwortet Everything wie im SDK vorgesehen asynchron, bleibt die
  Verschiebung um eine Anfrage bestehen. Absender (`wParam`) und Zusammenhang werden nicht geprüft,
  jedes Fenster des Nutzers kann Ergebnisse einspeisen.
- Auswirkung: Nach einem langsamen Moment zeigt `f …` die Treffer der vorherigen Eingabe. Bei
  Everything-Syntax gilt deren Reihenfolge ohne Abgleich mit dem Suchtext (`files.rs:505-511`). Belegt
  mit einem Ersatzfenster für Everything in
  `befund_everything_late_answer_is_not_taken_for_the_next_query` (Ergebnis `C:\fake\slow.txt` statt
  `C:\fake\second.txt`).
- Vorschlag: Pro Anfrage eine fortlaufende Kennung als `reply_copydata_message` senden und nur
  Antworten mit dieser Kennung annehmen (spätere verwerfen); optional `wParam` gegen das
  Everything-Fenster prüfen.

#### P3-M2 – Vault-Pfade auf nicht erreichbaren Freigaben blockieren Start und Neuladen je ~21 s

- Datei:Zeile:
  - Prüfung beim Laden: `crates/config/src/validate.rs:277` (`vault.path.is_dir()` beim Laden,
    beim Start auf dem Hauptthread in `app/src/lib.rs:92`)
  - Start des Providers: `crates/local/src/obsidian/provider.rs:58` (`is_dir()`), `:104` (Watcher
    auf dem Pfad), `crates/local/src/obsidian/index.rs:65` (erkannte Vaults); aufgerufen aus
    `setup` (`app/src/lib.rs:235`)
  - Neuladen über das Tray-Menü auf dem Hauptthread: `app/src/tray.rs:69-73`
- Beschreibung: Gemessen: Ein `is_dir()` auf eine Freigabe eines nicht erreichbaren Servers dauert
  21 s. Liegt ein konfigurierter oder erkannter Vault auf einem NAS, das gerade aus ist (Laptop
  unterwegs, NAS im Standby), verzögern Validierung und Provider-Start den Programmstart um je
  diese Zeit. Jedes „Konfiguration neu laden“ aus dem Tray friert die Oberfläche ebenso lange ein.
- Auswirkung: Gerade im Homelab-Szenario des Auftraggebers (Notizen auf einer Freigabe) startet
  Scry minutenlang scheinbar nicht oder hängt. Belegt durch
  `befund_unreachable_vault_does_not_block_start` und
  `befund_unreachable_vault_does_not_block_loading_the_configuration` (beide `#[ignore]`, Netzwerk;
  21,0 s gemessen).
- Vorschlag: Keine Dateisystem-Zugriffe in `validate` (die Warnung kann der Indexer liefern); den
  Provider-Start (Prüfen, Erkennen, Watcher) vollständig in den Hintergrund-Thread verlegen und
  Vaults später erneut versuchen; Tray-Befehle nicht auf dem Hauptthread ausführen.

#### P3-M3 – Obsidian-Volltext: jeder Tastendruck schreibt alle Notizen klein

- Datei:Zeile: `crates/local/src/obsidian/provider.rs:338-364` (je Notiz `format!` mit vier
  `to_lowercase`, bei Volltext zusätzlich `note.body.to_lowercase()` mit bis zu 32 000 Zeichen),
  `:309` (`async fn` ohne `spawn_blocking`); der Provider nimmt an jeder globalen Suche teil
  (`ProviderInfo::local` → `global: true`).
- Beschreibung: Gemessen (Release, globale Suche ohne Treffer): 2 MB Notiztext 6 ms, 16 MB 46 ms,
  64 MB 177 ms pro Tastendruck; im Debug-Build 14/110/397 ms. Die Arbeit läuft synchron auf einem
  Worker der Laufzeit und lässt sich nicht abbrechen, wenn der Nutzer weitertippt.
- Auswirkung: Mittelgroße bis große Vaults machen jede Eingabe spürbar teurer, entgegen „geringe
  Last“ und „bei jedem Tastendruck nichts Teures“. Der Vault des Nutzers (426 Notizen) liegt noch im
  unkritischen Bereich. Messung: `messung_obsidian_full_text_per_keystroke`.
- Vorschlag: Klein geschriebenen Suchtext (Titel, Aliasse, Tags, Pfad, Text) einmal beim Indexieren
  ablegen, optional ein einfacher invertierter Index; die Suche mit `spawn_blocking` und
  Abbruchprüfung ausführen.

#### P3-M4 – Ein Fehler in einem Eintrag setzt den ganzen Abschnitt auf Standardwerte zurück

- Datei:Zeile: `crates/config/src/load.rs:161-164` mit `:301-317` (`load_section`: „the whole
  section uses its defaults“), `crates/config/src/local.rs` (`deny_unknown_fields` für alle neuen
  Abschnitte); `docs/configuration.md:167`.
- Beschreibung: Eine Suchmaschine ohne `name`, ein falsch geschriebener Schlüssel (`preview = false`
  statt `preview_text`) oder ein falscher Typ machen den ganzen Abschnitt ungültig:
  - Eigene Suchmaschinen werden durch die sechs eingebauten ersetzt, entgegen „An engine with a
    mistake … is skipped with an error; the others work“.
  - `files.exclude` und `obsidian.exclude_folders` fallen weg, so dass bewusst verborgene Ordner in
    Suche und Vorschau erscheinen.
- Auswirkung: Ein Tippfehler bei der Handbearbeitung hebt Ausschlüsse auf (Datenschutz) und
  tauscht die Suchmaschinen aus; eine Meldung gibt es nur in den Diagnosen. Belegt durch
  `befund_one_broken_web_engine_keeps_the_others` und `befund_a_typo_in_files_keeps_the_exclusions`.
- Vorschlag: Listen wie `integrations` elementweise laden (`load_array`), unbekannte Schlüssel als
  Warnung melden und die übrigen Felder übernehmen; mindestens Ausschlusslisten nie auf den
  Standardwert zurückfallen lassen.

### Niedrig

#### P3-N1 – Obsidian-Ausschnitt panikt bei Zeichen, die beim Kleinschreiben länger werden

- Datei:Zeile: `crates/local/src/obsidian/provider.rs:280-299` (Panik in `:288`).
- Beschreibung/Auswirkung: Die Byte-Position im klein geschriebenen Text wird über
  `lower[..at].chars().count()` in Zeichen des Originals umgerechnet; „İ“ wird zu zwei Zeichen, der
  Anfang liegt hinter dem Ende („range start index 161 out of range for slice of length 105“). Die
  Engine fängt die Panik ab, Obsidian meldet dann für diese Suche nur „Fehler“. Belegt durch
  `befund_obsidian_excerpt_with_expanding_lower_case_does_not_panic`.
- Vorschlag: Im Original suchen (zeichenweise, mit `char::to_lowercase`-Vergleich) oder `start`
  auf `end` begrenzen.

#### P3-N2 – „Zuletzt kopiert“ filtert nicht nach dem eingegebenen Text

- Datei:Zeile: `crates/local/src/clipboard.rs:156-180`.
- Beschreibung/Auswirkung: Der Provider setzt für alle Einträge `relevance`, damit übergeht die
  Engine den Abgleich: `cb alp` zeigt alle 20 Einträge. Belegt durch
  `befund_recently_copied_filters_by_the_typed_text`.
- Vorschlag: Mit Text ohne `relevance` liefern (die Engine rankt) oder selbst filtern.

#### P3-N3 – Rechner: Text von „Rechnung kopieren“, dokumentiertes `=sqrt 2`, deutsche Eingaben

- Datei:Zeile: `crates/local/src/calc_provider.rs:54-58`, `crates/local/src/calc/eval.rs:333-335`,
  `:79-99`, `crates/local/src/calc/mod.rs:8` und `:35-38`, `docs/launcher.md:88`.
- Beschreibung/Auswirkung:
  - „Rechnung kopieren“ liefert `2*(3+4) 14` ohne Gleichheitszeichen; bei Umrechnungen
    `10 km → mi 6,21… mi`.
  - Das Beispiel `=sqrt 2` aus `launcher.md` ergibt kein Ergebnis (Funktionen brauchen Klammern);
    die Eingabe fällt auf die Websuche zurück.
  - In der deutschen Oberfläche wird `1.5 * 2` vollständig abgelehnt, und `1.000` als
    Tausendertrennung (laut Kommentar zu `Locale::De`) wird nicht verstanden.
  - Der Modulkommentar zeigt `6.2137 mi`, angezeigt werden zehn Nachkommastellen.

  Belegt durch `befund_copy_calculation_contains_the_equals_sign` und
  `befund_documented_sqrt_without_parentheses_works`.
- Vorschlag: `"{expression} = {title}"`; Funktionen mit einem Argument auch ohne Klammern oder das
  Beispiel ändern; Punkt als Dezimalzeichen akzeptieren, wenn nicht genau drei Ziffern folgen.

#### P3-N4 – Anwendungen: wirkungslose Ordnergrenze, versteckte Uninstaller-Tools, spätes Aktualisieren

- Datei:Zeile: `crates/win/src/apps.rs:121-125`, `crates/local/src/apps.rs:22` und `:71-77`,
  `:307-317`, `app/src/sources.rs:80-91` gegen `app/src/reload.rs:204-205`.
- Beschreibung/Auswirkung:
  - `MAX_ENTRIES` beendet nur die Schleife über einen Ordner. Die Suche liest alle weiteren Ordner
    bis Tiefe 6 und warnt in jedem erneut (31 Warnungen im Test statt einer). Gegen einen versehentlich
    eingetragenen Datenträger schützt das nicht.
  - Die eingebaute Ausblendung „uninst“ versteckt Programme wie „Revo Uninstaller“.
  - Es gibt keinen Watcher: Neu installierte Programme erscheinen erst bei der ersten Suche nach
    zehn Minuten, und nach dem Einlesen.
  - `>reload` liest weder die Anwendungen neu noch erkennt es neue Vaults, obwohl `reload.rs:204`
    das für das ausdrückliche Neuladen verspricht: Die Cache-Schlüssel in `sources.rs` ändern sich
    nicht.

  Belegt durch `befund_program_limit_ends_the_folder_walk` und
  `befund_uninstaller_tools_are_not_hidden`.
- Vorschlag: Bei Erreichen der Grenze die ganze Suche beenden; Ausblendung auf Namen mit „Uninstall
  <App>“/Dateinamen wie `unins000.exe` beschränken; Watcher auf die Startmenü-Ordner; bei
  `Source::Command` die Caches verwerfen.

#### P3-N5 – Obsidian: Aliasse, Neuindexierung, Hinweise

- Datei:Zeile: `crates/local/src/obsidian/frontmatter.rs:63-67`, `crates/local/src/obsidian/index.rs:181-184`,
  `crates/local/src/obsidian/provider.rs:311-321` und `:58`.
- Beschreibung/Auswirkung:
  - `aliases: Mein Projekt` wird zu zwei Aliassen („Mein“, „Projekt“); nur Tags trennt man an
    Leerzeichen.
  - Das Löschen einer beliebigen Nicht-Notiz (Bild, PDF im Anhang-Ordner) löst eine vollständige
    Neuindexierung des Vaults aus.
  - Während des ersten Indexierens liefert `o …` stumm nichts.
  - Ein Vault, dessen Ordner beim Start fehlt, wird bis zum nächsten Ändern der Einstellungen nicht
    mehr versucht.

  Belegt durch `befund_obsidian_alias_with_spaces_stays_one_alias`.
- Vorschlag: Skalare Aliasse als einen Eintrag lesen; gelöschte Nicht-Notizen ignorieren, wenn kein
  Ordner betroffen ist; Hinweis „Vault wird indexiert …“; fehlende Vaults später erneut prüfen.

#### P3-N6 – Icon-Dienst: ein hängender Aufruf legt alle Icons lahm; Netzlaufwerke

- Datei:Zeile: `crates/win/src/icons.rs:61` (`path.is_dir()` im Cache-Schlüssel auf dem
  anfragenden Thread), `:73-84` (ein STA-Thread ohne Nachrichtenschleife und ohne Neustart),
  `:99-111` (unbegrenzte Warteschlange, Fehler werden nicht gemerkt), `app/src/icons.rs:30`
  (Laufwerksbuchstaben verbundener Netzlaufwerke sind erlaubt), `crates/local/src/files.rs:206`
  (Text-Vorschau erkennt nur `\\`).
- Beschreibung/Auswirkung: Hängt eine Shell-Erweiterung oder ein getrenntes Netzlaufwerk (`Z:\`,
  das Everything über „Ordner“ indexiert), bleibt der einzige Icon-Thread stehen. Alle weiteren
  Icons laufen nach 5 s in „no icon in time“, die Anfragen stauen sich, und der Thread erholt sich
  erst, wenn der Aufruf zurückkehrt. Dieselben Pfade blockieren die Text-Vorschau. Die
  Dateisuche liefert dann nichts, bis `search.timeout` abläuft. Das NTLM-Risiko bleibt dabei klein,
  denn verbundene Laufwerke zeigen auf Server, die der Nutzer selbst gewählt hat.
- Vorschlag: `GetDriveTypeW` (`DRIVE_REMOTE`) wie UNC behandeln; `is_dir` aus dem
  Cache-Schlüssel nehmen (Ordner-Flag aus dem Ergebnis); Thread mit Nachrichtenschleife,
  Watchdog/Neustart und begrenzter Warteschlange; Fehler kurz zwischenspeichern.

#### P3-N7 – Globale Suche: Everything-Syntax umgeht das Ranking

- Datei:Zeile: `crates/local/src/files.rs:496-512`, `:537-540`.
- Beschreibung/Auswirkung: Enthält eine Eingabe `*`, `?`, `:`, `"`, `|`, `<` oder `>` (etwa `2*3`
  oder `10:30`), bekommen bis zu acht Dateitreffer eine feste Relevanz von 0,9, ohne Abgleich mit
  dem Text. Rechnungen und Uhrzeiten füllen die Liste dann mit Dateien.
- Vorschlag: Die Syntax nur mit dem Keyword `f` auswerten, global nur ab einer Funktion
  (`ext:`, `path:` …).

#### P3-N8 – Doku-Abweichungen und fehlende Sicherheitsbeschreibung

- Datei:Zeile: `docs/launcher.md:88` (`=sqrt 2`), `:101` („always ask for confirmation“, gilt nicht
  bei `actions.confirm = "never"`), `:70` („refreshed every ten minutes“, nur bei der nächsten Suche
  danach), `docs/configuration.md:167` (siehe M4), `docs/architecture.md:31` (Everything ist kein
  Kindprozess), `SECURITY.md` (kein Wort zum `scry-icon`-Protokoll, zu Antworten fremder Prozesse
  über Everythings IPC und zum Lesen lokaler Dateien für Vorschauen).
- Vorschlag: Texte an das Verhalten anpassen; in `SECURITY.md` einen Abschnitt zu lokalen Quellen
  (welche Pfade das Protokoll annimmt, warum UNC abgelehnt wird, Entfernen lokaler Verweise aus
  entfernten Ergebnissen, Vertrauensgrenze der Everything-IPC).

#### P3-N9 – Komfort der Seite „Lokale Quellen“

- Datei:Zeile: `ui/src/settings/Settings.svelte:309-321`, `ui/src/settings/ObjectList.svelte`,
  `ui/src/settings/Field.svelte:200`.
- Beschreibung/Auswirkung:
  - Es gibt keinen Status (läuft Everything, welche Vaults wurden gefunden, wie viele Notizen und
    Anwendungen) und keine Ordner- oder Dateiauswahl für `Everything.exe`, weitere Ordner und Vault-Pfade.
  - Die Reihenfolge der Suchmaschinen lässt sich nicht ändern.
  - In Listenfeldern fügt `,` einen Eintrag hinzu, Pfade mit Komma lassen sich nicht eingeben.

  Die deutschen Beschriftungen und Hilfetexte sind vollständig (siehe Reviewer-Test).
- Vorschlag: Statuszeile je Quelle, Auswahldialog über ein Tauri-Plugin, Verschieben in
  `ObjectList`, Komma nur außerhalb von Pfadfeldern als Trenner.

## Was für 8.5 nötig ist

1. **P3-H1**: Byte-sicheres Prüfen im Icon-Protokoll, `catch_unwind` im Handler, Tests mit
   Nicht-ASCII-Pfaden.
2. **P3-H2**: Bearbeiten der eingebauten Suchmaschinen (hinzufügen, ändern, entfernen) gegen eine
   Datei ohne `[web]`, mit Test gegen eine echte Datei statt eines Mocks.
3. **P3-M1**: Eindeutige Kennung pro Everything-Anfrage; Ersatzfenster-Test übernehmen.
4. **P3-M2**: Keine blockierenden Pfadprüfungen auf dem Start- und Hauptthread-Pfad.
5. **P3-M3**: Vorbereiteter Suchtext im Obsidian-Index, Suche abseits der Laufzeit-Worker.
6. **P3-M4**: Fehler in Listen- und Ausschlusseinträgen elementweise behandeln, Doku angleichen.
7. Reviewer-Tests in die regulären Suites übernehmen; N1–N3 und N8 sind klein und sollten mit
   erledigt werden.

## Reviewer-Tests

- `review-tests/phase-3-attempt-1.rs` (gehört nach `app/tests/review_phase3_v1.rs`; bindet
  `app/src/icons.rs` per `#[path]` ein, ohne die Datei zu ändern): 23 Tests.
  - 14 `befund_`-Tests schlagen erwartungsgemäß fehl: H1, H2 ×3, M1, M4 ×2, N1, N2, N3 ×2, N4 ×2,
    N5.
  - Zwei weitere `befund_`-Tests zu M2 sind `#[ignore]` (Netzwerk, TEST-NET-1-Adresse) und schlagen
    einzeln ausgeführt mit 21,0 s fehl.
  - Die Messung zu M3 (`messung_…`, `#[ignore]`) gibt nur Zeiten aus.
  - Es bestehen: Ablehnung von Netzwerk- und Gerätepfaden im Protokoll (auch URL-kodiert), die
    beiden Unit-Tests aus `icons.rs`, 20 000 zufällige oder verfälschte Everything-Antworten ohne
    Panik, Fensteraktionen mit fremder PID oder zerstörtem Handle werden abgelehnt (eigenes
    Testfenster), eigene Fenster erscheinen nicht in der Liste, entfernte Ergebnisse bleiben auch
    unter „zuletzt benutzt“ ohne Datei-Icon.
- `review-tests/phase-3-attempt-1.test.ts` (gehört nach `ui/src/review/phase-3-attempt-1.test.ts`):
  5 Tests, alle bestehen. Geprüft werden:
  - Icons über `scry-icon` mit Rückfall auf das allgemeine Icon; `file:`, `http:` und
    Freigabe-Adressen werden nie geladen.
  - Die Seite „Lokale Quellen“ auf Deutsch: Überschriften, Beschriftungen, Hilfetexte, wirksame
    Liste der Suchmaschinen.
  - Im Listen-Editor ist immer nur ein Eintrag geöffnet.
  - Die indexbasierten Operationen beim Hinzufügen zur eingebauten Liste, die Eingabe von P3-H2.
- Ausgeführt (Stand `31c4a55`):
  - `cd ui; npm ci; npm run check; npm test; npm run build`: grün (0 Fehler/Warnungen, 12 Dateien
    mit 77 Tests). `npm ci` meldet EBADENGINE, weil auf diesem Rechner Node 22.15 läuft; das
    betrifft die Umgebung.
  - `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`,
    `cargo test --workspace` (347 Tests und ein Doc-Test, davon 96 in `scry-local`): grün. Die
    Live-Tests gegen Everything haben sich übersprungen, Everything ist nicht installiert.
  - `cargo deny check`: advisories, bans, licenses und sources ok.
- Zusätzliche Prüfungen:
  - Ein vorübergehender Test des Icon-Dienstes mit einer `.url`-Datei, deren Symbol auf einer
    Freigabe einer TEST-NET-1-Adresse liegt, kehrte nach 10 ms mit dem Standardsymbol zurück, ohne
    Netzwerkzugriff.
  - `shell:AppsFolder\{Netzwerk-Known-Folder}\…` wird von der Shell abgelehnt.
  - Beide Prüfungen und die Messung zu M3 liefen als vorübergehende Dateien, die wieder
    entfernt sind.
- Probestart von `target\debug\scry.exe` mit isolierter Umgebung:
  - `SCRY_CONFIG_DIR`, `SCRY_DATA_DIR`, `SCRY_CACHE_DIR`, `SCRY_LOG_DIR` und
    `WEBVIEW2_USER_DATA_FOLDER` lagen unter `%TEMP%`.
  - Konfiguration: `autostart = false`, Hotkey `Ctrl+Alt+Shift+F11`, `log_level = "debug"`.
  - Log: „Obsidian indexed vaults=1 notes=426 ms=1249“ und „applications read apps=386 ms=1358“.
    Der Vault des Nutzers wurde nur gelesen.
  - Fenster (EnumWindows): Launcher sichtbar, Tray, Single-Instance- und Appearance-Fenster
    vorhanden.
  - Im Leerlauf 0,05 s CPU in fünf Minuten, 61 MB Arbeitsspeicher.
  - Danach: Prozess beendet, Ordner entfernt, `HKCU\…\Run` ohne Eintrag `Scry` (vorher und
    nachher geprüft).
  - Systembefehle, Fensteraktionen auf fremde Fenster und der Browser wurden nicht benutzt.

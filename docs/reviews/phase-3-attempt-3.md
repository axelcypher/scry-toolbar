# Review Phase 3 – Local sources (Versuch 3, Nachtrag)

**Note: 8.9 / 10** — BESTANDEN (Schwelle 8.5)

Geprüfter Stand: Branch `phase-3`, Commit `a5ffbe6`. Gegenstand ist die Nacharbeit
`b4a0ef3..a5ffbe6` („Follow-up fixes of phase 3 (round 2) and phase 2 (attempt 4)“) zu den
offenen Befunden aus Versuch 2 (Commit `ebd9475`, Note 8.7, Bericht
[phase-3-attempt-2.md](phase-3-attempt-2.md)). Die Teile des Commits, die Phase 2 betreffen
(Ersatzsuche, `failureText`, Inline-Listen), prüft der Nachtrag
[phase-2-attempt-5.md](phase-2-attempt-5.md). Hier habe ich sie nur dort betrachtet, wo sie
Code von Phase 3 berühren (`edit.rs`).

## Zusammenfassung

Alle Befunde aus Versuch 2 sind behoben, der mittlere gründlich:

- **Positionen der Einträge (P3v2-M1):** `EntryPositions` gilt jetzt für jede Liste von Tabellen.
  Die Listen heißen nach ihrem Pfad (`web.engines`, `obsidian.vaults`, `integrations.services`).
  Positionen merken sich:
  - `load_tolerant` für weggelassene Einträge,
  - `validate::local` für Maschinen mit falschem oder doppeltem Keyword oder falscher URL,
  - `load_array` für Integrationen.

  `file_positions` übersetzt den ersten Index jedes Pfads. Wer eine ganze Liste, ihren Abschnitt
  oder die ganze Datei ersetzt, wird abgelehnt, solange darunter ein Eintrag verborgen ist. Die
  Meldungen nennen jetzt den Platz in der Datei, auch die Zeile stimmt. Die vier `befund_`-Tests
  bestehen. Meine Gegenproben bestehen ebenfalls: beide Arten übersprungener Maschinen zugleich,
  Verschieben, Ablehnung von Liste, Abschnitt und Datei, eine kaputte Integration, die nur ihre
  eigene Liste sperrt, und 300 kaputte Einträge vor einer guten Maschine.
- **Obsidian (N1):** Jede Prüfung meldet sich über den Kanal des Indexers. Ein lokaler Vault ist
  nach **50 ms** durchsuchbar statt nach 21 s, obwohl ein Vault auf einer TEST-NET-Freigabe noch
  geprüft wird. Eine neue Notiz im lokalen Vault erscheint nach 2,1 s, während diese Prüfung
  weiterläuft.
- **Kleinere Befunde:**
  - Rechner (N2): Nach einer führenden Null gilt der Punkt nicht mehr als Tausendertrennung.
  - Reparaturen (N3): Ihre Zahl richtet sich nach der Größe des Abschnitts, mit Meldung, falls sie
    je ausgehen.
  - Anwendungen (N4): Der Watcher filtert Ereignisse und wartet höchstens 10 s.
  - Everything (N5): Die Kennungen sind gehasht, `files.instance` und die Instanz von Everything
    1.5 werden unterstützt, verworfene Antworten erscheinen im Debug-Log, und `SECURITY.md`
    beschreibt die Prüfung jetzt richtig.
  - Kleinigkeiten (N6): Status und Dialog laufen auf Blocking-Threads, Statusabfragen überlappen
    nicht, das Budget für Neustarts des Icon-Threads verfällt, und `Note` hat Getter.

Neu gefunden habe ich nur niedrige Befunde, meist Randfälle der neuen Positionslogik:

- Ein Eintrag, der keine Tabelle ist, verschiebt die Positionen weiter (N1).
- Die Warnung zu einem relativen Vault-Pfad nennt den Index im Fenster (N2).
- Derselbe Vault-Ordner wird doppelt indexiert (N3, schon vorher so).
- Die Reparaturschleife wächst quadratisch mit der Zahl der Fehler (N4).
- Kleinigkeiten (N5).

## Prüfläufe

| Lauf | Ergebnis |
|---|---|
| `cargo fmt --all -- --check` | ok |
| `cargo clippy --workspace --all-targets -- -D warnings` | ok |
| `cargo test --workspace` | 436 bestanden, 6 ignoriert, 0 fehlgeschlagen (u. a. `scry-config` 76, `scry-local` 104, `scry-win` 32, App 31 Unit-Tests; `review_phase3_v2` 11 + 2 ignoriert, `review_phase2_v4` 6) |
| `cd ui; npm run check` | 0 Fehler, 0 Warnungen (4486 Dateien) |
| `cd ui; npm test` | 19 Dateien, 147 Tests, alle grün |
| `cargo test -p scry-app --test review_phase3_v2 reachable_vault_is_not_held_up -- --ignored` | besteht: lokaler Vault nach 50,6 ms indexiert (vorher 21,0 s) |

Die Läufe fanden im Worktree `scry-toolbar-p2` mit dessen eigenem `target` statt. GitHub Actions
werden wie bisher nicht gewertet. Everything ist auf diesem Rechner inzwischen installiert. Es
läuft aber nur der Dienst, kein Client mit IPC-Fenster, deshalb hat sich
`live_query_when_available` wieder übersprungen. Den Client habe ich nicht gestartet, um die
Umgebung des Nutzers nicht zu verändern.

**Reviewer-Tests am Zielort:**

- `review-tests/phase-3-attempt-3.rs` als `app/tests/review_phase3_v3.rs`: 7 bestanden, 3
  `befund_`-Tests schlagen erwartungsgemäß fehl, 2 ignoriert. `cargo clippy -p scry-app --tests
  -- -D warnings` und `rustfmt` sind sauber.
- `review-tests/phase-3-attempt-3.test.ts` als `ui/src/review/phase-3-attempt-3.test.ts`: 4 von 4
  bestanden; `npm run check` mit der Datei sauber.

Beide Kopien sind wieder entfernt.

**Kein Probestart.** Die Änderungen sind durch Unit-, Komponenten- und Integrationstests gegen
echte Dateien und Ordner abgedeckt, der Indexer zusätzlich durch den Netzwerktest. Registry und
Konfiguration des Nutzers wurden nicht berührt, ein Browser wurde nicht gesteuert.

## Status früherer Befunde

| Befund | Status | Nachweis |
|---|---|---|
| P3v2-M1 Speichern trifft nach übersprungenen Einträgen den falschen Eintrag | behoben | `crates/config/src/load.rs:186-249` (`EntryPositions` je Liste, `skipped_below`, `skip`), `:586-661` (`load_tolerant` merkt Positionen und meldet den Platz in der Datei), `:732-738` (`load_array` unter dem Pfad), `crates/config/src/validate.rs:269-305` (Keyword- und URL-Fehler über `ctx.positions`), `crates/config/src/edit.rs:291-325` (`file_positions` für alle Listen; ganze Liste, Abschnitt oder Datei abgelehnt), `docs/settings.md:22-25`. Tests: die vier übernommenen `befund_`-Tests ohne Präfix, `edit.rs` (`entries_are_edited_where_they_are_in_the_file`, `hidden_entries_are_never_dropped_with_their_list`). Neu (v3): beide Arten zugleich mit richtigen Meldungspfaden und Zeilen; Ablehnung von `web.engines`, `web`, Datei; eine kaputte Integration sperrt nicht `web.engines` und umgekehrt; Verschieben nach einem kaputten Eintrag; 300 kaputte Einträge. Reste: P3v3-N1, N2. |
| P3v2-N1 Erreichbarer Vault wartet auf einen nicht erreichbaren | behoben | `crates/local/src/obsidian/provider.rs:151-185` (`Event::Checked`, `Run`), `:207-247` (jeder Vault wird indexiert, sobald seine Prüfung antwortet), `:248-257` (Änderungen sammeln, `MAX_SETTLE` 10 s), `:261-270` (Wiederholung ohne Blockade), `:317-338` (`check` auf eigenem Thread). Der irreführende Kommentar ist ersetzt (`:139-142`). Gemessen: lokaler Vault nach 50 ms (übernommener Test), neue Notiz nach 2,06 s, während die Freigabe noch geprüft wird (v3, `#[ignore]`). Neu: P3v3-N3 (doppelter Ordner, war vorher genauso). |
| P3v2-N2 Rechner: `0.125` wird 125 | behoben | `crates/local/src/calc/eval.rs:16-19` (Regel), `:115-122` (Tausender nur nach 1–3 Ziffern ohne führende Null oder nach einer Gruppe). Tests `decimal_marks_and_thousands`, übernommener Test; v3: `-0.125`, `0,125`, `100.000`, `1.234.567`, `12.345,5`, `1234.5`, englische Gruppen. Rest: `docs/launcher.md:103-104` nennt die neue Regel nicht (P3v3-N5). |
| P3v2-N3 Nach 64 Reparaturen stumm Standardwerte | behoben | `crates/config/src/load.rs:252-260` (`nodes`), `:584` (Budget = Zahl der Schlüssel und Einträge + 1), `:664-673` (Meldung `section-too-broken` mit `SectionDefaults`, deutsch in `messages.ts:53`). Übernommener Test besteht; v3: 300 kaputte Einträge, die gute Maschine bleibt und wird richtig bearbeitet. Neue Kehrseite: P3v3-N4 (Laufzeit). |
| P3v2-N4 Watcher liest bei jeder Dateiänderung neu ein | behoben | `crates/local/src/apps.rs:29-50` (`relevant`: nur `.lnk`, `.url`, `.exe`, `.appref-ms` und Ordner), `:240`, `:259-261` (höchstens 10 s beruhigen). Test `only_shortcuts_programs_and_folders_count`. Rest: Ordner mit Punkt im Namen (P3v3-N5). |
| P3v2-N5 Everything-IPC | weitgehend behoben | `crates/win/src/everything.rs:25-62` (`files.instance`, Klassen der Standardinstanz und von 1.5a), `:234-251` (`wParam = 0` bewusst zugelassen, Debug-Log für verworfene Antworten), `:278-297` (Kennung als Hash eines Zählers mit zufälligem Schlüssel, nie zweimal dieselbe hintereinander); `crates/local/src/files.rs:348-353`, `:467-474` (Start als Instanz); `app/src/sources.rs:197`; `SECURITY.md:51-59`; `docs/configuration.md:178`; Schema und Beschriftung. Test zum Start als Instanz in `files.rs`. Reste: Der Live-Test gegen ein echtes Everything lief wieder nicht (nur der Dienst läuft); die Kennung hat 16 Bit, „not guessable“ ist etwas stark (P3v3-N5). |
| P3v2-N6 Kleinigkeiten | behoben | `app/src/commands.rs:344-363` und `:365-396` (`spawn_blocking`), `ui/src/settings/Settings.svelte:126-141` (nächste Abfrage erst nach der Antwort), `crates/win/src/icons.rs:47-50`, `:231-239` (Budget von 4 Neustarts je 10 min), `provider.rs:139-142` (Kommentar), `crates/local/src/obsidian/index.rs:15-31`, `:75-101` (Felder `pub(crate)`, Getter). Übernommener UI-Test angepasst (`setTimeout`); v3: eine hängende Abfrage wird 20 s lang nicht überholt, nach dem Verlassen der Seite folgt keine weitere, nach einem Fehler wird weiter gefragt. |

## Bewertung nach Kriterien

| Kriterium | Gewicht | Teilnote | Begründung |
|---|---|---|---|
| Korrektheit & Robustheit | 30 % | 8.9 | Der Datenverlust aus M1 ist für alle Listen von Tabellen beseitigt. Der Mechanismus ist einer für Laden, Prüfung und Integrationen und hält Gegenproben stand: beide Arten zugleich, Verschieben, Ablehnung auf jeder Ebene, Zusammenspiel mit Integrationen. Der Indexer blockiert weder an einer Freigabe noch an Wiederholungen. Abzüge: Ein Nicht-Tabellen-Eintrag in einer Inline-Liste verschiebt die Positionen weiter (N1). Ein doppelt eingetragener Vault-Ordner erscheint doppelt (N3). Die Reparaturschleife ist quadratisch (N4). |
| Feature-Vollständigkeit | 20 % | 9.1 | Alle Quellen der Roadmap. Neu sind eine Everything-Instanz unter eigenem Namen (`files.instance`, Everything 1.5), die sofortige Indexierung erreichbarer Vaults und eine Meldung, wenn ein Abschnitt wirklich zu kaputt ist. Kleiner Abzug: Ein Watcher-Ereignis für einen Ordner mit Punkt im Namen zählt nicht (N5). |
| Sicherheit | 15 % | 8.9 | Verborgene Einträge gehen nicht mehr verloren und können nicht überschrieben werden. Die Antwortkennung von Everything ist nicht mehr vorhersagbar, und `SECURITY.md` nennt die zugelassene Antwort ohne Absender. Abzüge: Die Kennung hat nur 16 Bit; ein Prozess desselben Benutzers kann sie in Sekundenbruchteilen durchprobieren (nach `SECURITY.md` ohnehin im Vertrauensbereich). Die Absenderprüfung ist weiter nur gegen das eigene Ersatzfenster getestet (N5). |
| Testqualität & Abdeckung | 15 % | 8.8 | Die Reviewer-Tests aus Versuch 2 sind unverändert übernommen, die `befund_`-Präfixe entfernt, der UI-Test zur Abfrage passend umgeschrieben. Dazu kommen Unit-Tests für `relevant`, die Zahlenregel, die Instanz und die umbenannten Positionen. Lücken: Kein eigener Test prüft `validate::local` zusammen mit `load_tolerant`, das deckt erst v3 ab. Der neue Indexer-Ablauf ist nur über Netzwerk- und Reviewer-Tests geprüft, Wiederholung und Neuindexierung eines spät erreichbaren Vaults gar nicht. |
| Codequalität & Architektur | 10 % | 8.8 | `Run` und `Event` machen den Indexer zu einer übersichtlichen Ereignisschleife. Die Listen über ihren Pfad zu benennen, verallgemeinert die Positionen ohne Sonderfälle, und `skipped_below` deckt Liste, Abschnitt und Datei mit einer Regel ab. Abzüge: Die Positionen hängen am Typ des einzelnen Eintrags statt an der Liste (N1). `validate.rs` übersetzt Indizes für Maschinen, für Vaults und Keyword-Kollisionen von Integrationen aber nicht (N2). |
| Dokumentation | 10 % | 8.7 | `settings.md`, `configuration.md`, `SECURITY.md`, CHANGELOG und die Modul-Doku des Rechners stimmen mit dem Verhalten überein. Abzüge: `docs/launcher.md:103-104` beschreibt die Tausenderregel noch in der alten Form. „not guessable“ in `SECURITY.md:53` ist für 16 Bit zu stark (N5). |

**Rechnung:** 0.30 · 8.9 + 0.20 · 9.1 + 0.15 · 8.9 + 0.15 · 8.8 + 0.10 · 8.8 + 0.10 · 8.7
= 2.670 + 1.820 + 1.335 + 1.320 + 0.880 + 0.870 = **8.895 → 8.9**

## Neue Befunde

### Hoch

Keine.

### Mittel

Keine.

### Niedrig

#### P3v3-N1 – Ein Eintrag, der keine Tabelle ist, verschiebt die Positionen weiter

- Datei:Zeile: `crates/config/src/load.rs:633-638` (`entries.get(*j)?.is_table().then(…)`: nur ein
  weggelassener Eintrag, der selbst eine Tabelle ist, wird als übersprungen gemerkt).
- Beschreibung: Eine Inline-Liste darf Werte verschiedener Typen haben. Steht in
  `engines = [{ddg}, "oops", {sp}]` ein Text zwischen zwei Maschinen, lässt das tolerante Laden
  ihn weg. Gezeigt werden [ddg, sp], die Position des Texts wird aber nicht gemerkt. „sp
  entfernen“ (Index 1) entfernt deshalb den Text, das Fenster meldet „Gespeichert“, und sp
  bleibt. Mit „URL von sp ändern“ scheitert das Speichern mit einem Pfadfehler.
- Auswirkung: Gering. Die Form entsteht nur durch Handarbeit, und es geht nichts verloren: Der
  falsche Eintrag ist ohnehin kaputt. Es ist aber der Rest von M1: eine Erfolgsmeldung für eine
  Änderung, die nicht stattfand. Belegt durch
  `befund_a_non_table_entry_among_engines_keeps_the_positions`.
- Vorschlag: Positionen für eine Liste merken, sobald sie irgendeine Tabelle enthält, oder für
  jede Liste, deren Element-Typ eine Struktur ist. Die Prüfung, ob der einzelne Eintrag eine
  Tabelle ist, entfällt dann. Listen von Texten (`files.exclude`) bleiben außen vor.

#### P3v3-N2 – Meldungen zu Vaults und Keyword-Kollisionen nennen den Index im Fenster

- Datei:Zeile: `crates/config/src/validate.rs:308-329` (Warnung `vault-path-relative` mit
  `Seg::Index(i)` aus der geladenen Liste), `:380-392` (Keyword-Kollision von Integrationen,
  ebenso).
- Beschreibung: Nach einem übersprungenen Vault (z. B. ohne `path`) nennt die Warnung zu einem
  relativen Pfad `obsidian.vaults[0].path` und die Zeile 1, also den kaputten Eintrag. Richtig
  wären `[1]` und die Zeile des Pfads. Für Suchmaschinen hat `a5ffbe6` genau das behoben
  (`validate.rs:278`). Bei Keyword-Kollisionen von Integrationen nach einer übersprungenen
  Integration ist es dasselbe; das stammt aus Phase 2.
- Auswirkung: Die Diagnose zeigt auf den falschen Eintrag und die falsche Zeile. Das Speichern
  ist nicht betroffen: `added_errors` vergleicht ohne Index. Belegt durch
  `befund_vault_warning_names_the_vault_in_the_file`.
- Vorschlag: Wie bei den Maschinen `ctx.positions.file_index("obsidian.vaults", i)` bzw.
  `file_index(&format!("integrations.{kind}"), i)` verwenden.

#### P3v3-N3 – Derselbe Vault-Ordner wird doppelt indexiert

- Datei:Zeile: `crates/local/src/obsidian/provider.rs:192-200` (doppelte Pfade werden nur
  zwischen konfigurierten und erkannten Vaults entfernt), `:220-232` (jede Antwort indexiert,
  auch für einen Pfad, der schon aktiv ist).
- Beschreibung: Steht derselbe Ordner zweimal in `obsidian.vaults` (z. B. einmal mit und einmal
  ohne Namen), wird er zweimal indexiert und beobachtet. Jede Notiz erscheint dann doppelt. Vor
  `a5ffbe6` war es genauso; das Laden der Konfiguration warnt auch nicht. Belegt durch
  `befund_the_same_vault_folder_twice_is_indexed_once`.
- Auswirkung: Doppelte Treffer und doppelter Speicher bei einer Fehlkonfiguration.
- Vorschlag: `wanted` nach Pfad entdoppeln, bei einem schon aktiven Pfad nicht erneut
  indexieren, und beim Laden warnen.

#### P3v3-N4 – Die Reparaturschleife wächst quadratisch mit der Zahl der Fehler

- Datei:Zeile: `crates/config/src/load.rs:584-590` (jede Runde klont und deserialisiert den
  ganzen Abschnitt neu, bis zu `nodes(value) + 1` Runden).
- Beschreibung/Auswirkung: Gemessen mit `load_str`, für 500, 1000 und 2000 kaputte Maschinen:
  - Release: 53 ms, 237 ms und 983 ms.
  - Debug: 0,5 s, 2,3 s und 8,0 s.

  Geladen wird beim Start, bei `>reload` und beim Speichern zweimal (vorher und nachher). Eine
  generierte Datei mit Tausenden falscher Einträge verzögert das spürbar. Das ist selten, aber
  genau der Fall, den N3 ansprach. Vorher begrenzte die Obergrenze von 64 die Laufzeit.
  Gemessen mit `messung_loading_many_broken_engines` (`#[ignore]`).
- Vorschlag: Listen elementweise deserialisieren (jeden Eintrag für sich, wie `load_array`) und
  die Schleife nur noch für Schlüssel außerhalb von Listen verwenden. Das ist linear, und die
  Positionen ergeben sich nebenbei.

#### P3v3-N5 – Kleinigkeiten

- `crates/local/src/apps.rs:49`: Als Ordner gilt nur ein Pfad ohne Erweiterung. Ein Ordner wie
  „Python 3.12“ hat die Erweiterung „12“. Wird er im Startmenü nur umbenannt oder verschoben,
  liest der Watcher die Liste nicht neu, bis zur regelmäßigen Aktualisierung nach 10 min.
  Vorschlag: bei Ereignissen der Art `Create`, `Remove` und `Name` jede Erweiterung außer
  bekannten Dateitypen als möglichen Ordner zählen, oder `is_dir` auf dem Watcher-Thread prüfen.
- `docs/launcher.md:103-104`: Dort steht noch „a dot followed by exactly three digits groups
  thousands“. Seit `a5ffbe6` sind `0.125` und `1234.567` Dezimalzahlen; die Modul-Doku in
  `eval.rs:16-19` beschreibt die Regel richtig.
- `SECURITY.md:53`, `crates/win/src/everything.rs:292`: Die Kennung ist nicht mehr vorhersagbar,
  hat aber nur 16 Bit (die obere Hälfte ist das Tag). Ein Prozess desselben Benutzers kann alle
  65 535 Werte in Sekundenbruchteilen schicken. Die Doku sollte „not predictable“ sagen, oder das
  Tag wird kürzer und die Kennung länger. Der Live-Test gegen ein echtes Everything steht weiter
  aus.
- `crates/local/src/obsidian/provider.rs:577-579`: Solange eine Freigabe im ersten Lauf noch
  geprüft wird und der lokale Vault nichts findet, bleibt die Ergebnisliste leer. Ein Hinweis
  „werden noch indexiert“ wie bei ganz leerem Index wäre hilfreich.

## Was für 8.5 fehlt

Nichts: Die Phase ist mit 8.9 bestanden. Die Befunde P3v3-N1 bis N5 sind niedrig und können mit
der nächsten Arbeit an Konfiguration und lokalen Quellen erledigt werden. Für sie allein ist kein
weiterer Nachtrags-Review nötig. Lohnend zuerst:

1. N2: eine Zeile je Stelle, gleiche Lösung wie bei den Maschinen.
2. N1 und N4 gemeinsam: Listen elementweise laden.
3. Die Reviewer-Tests dieser Runde in die regulären Suites übernehmen.

## Reviewer-Tests

- `review-tests/phase-3-attempt-3.rs` (gehört nach `app/tests/review_phase3_v3.rs`): 12 Tests.
  - Es bestehen:
    - `both_kinds_of_skipped_engines_at_once`: Ein Eintrag wird beim Laden übersprungen, einer bei
      der Prüfung; das Bearbeiten trifft den gezeigten, Meldungspfade und Zeile stimmen.
    - `whole_list_section_or_file_is_refused_while_an_engine_is_hidden`
    - `a_hidden_entry_blocks_only_its_own_list`
    - `moving_engines_after_a_skipped_one`
    - `many_broken_engines_keep_the_good_one_and_its_position` (300 kaputte Einträge)
    - `number_forms_around_the_thousands_rule`
    - `local_and_missing_vault_end_the_first_round`
  - 3 `befund_`-Tests schlagen erwartungsgemäß fehl:
    - `befund_a_non_table_entry_among_engines_keeps_the_positions` (N1)
    - `befund_vault_warning_names_the_vault_in_the_file` (N2)
    - `befund_the_same_vault_folder_twice_is_indexed_once` (N3)
  - `#[ignore]`:
    - `changes_are_followed_while_a_share_is_still_checked` (Netzwerk, TEST-NET-1-Adresse) besteht
      einzeln ausgeführt: indexiert nach 50 ms, Änderung nach 2,06 s, die Freigabe ist dann noch
      in Prüfung.
    - `messung_loading_many_broken_engines` gibt die Zeiten unter N4 aus.
  - Formatiert mit `rustfmt`, geprüft mit `cargo clippy -p scry-app --tests -- -D warnings`
    (sauber), während die Datei am Zielort lag.
- `review-tests/phase-3-attempt-3.test.ts` (gehört nach `ui/src/review/phase-3-attempt-3.test.ts`):
  4 Tests, alle bestehen.
  - Eine hängende Statusabfrage wird 20 s lang nicht überholt, die nächste folgt 3 s nach der
    Antwort.
  - Wer die Seite während einer Abfrage verlässt, löst keine weitere aus.
  - Nach einem Fehler wird weiter gefragt, und der Fehler verschwindet mit der nächsten Antwort.
  - Das Feld „Everything-Instanz“ hat deutsche Beschriftung und Hilfe und speichert
    `files.instance`.
  - `npm run check` mit der Datei am Zielort: 0 Fehler, 0 Warnungen.
- Beide Dateien lagen nur zum Ausführen am Zielort und sind wieder entfernt. Die Temp-Ordner der
  Tests (`scry-review-p3v3-*` unter `%TEMP%`) räumen die Tests selbst weg.

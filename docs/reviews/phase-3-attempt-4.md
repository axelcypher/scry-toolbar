# Review Phase 3 – Local sources (Versuch 4, Nachtrag)

**Note: 8.9 / 10** — BESTANDEN (Schwelle 8.5)

Geprüfter Stand: Branch `phase-3`, Commit `6bf841b`. Gegenstand ist die Nacharbeit
`bffc466..6bf841b` („Follow-up fixes of phase 3 (attempt 3) and phase 2 (attempt 5)“) zu den
offenen Befunden aus Versuch 3 (Commit `a5ffbe6`, Note 8.9, Bericht
[phase-3-attempt-3.md](phase-3-attempt-3.md)). Die Teile des Commits, die Phase 2 betreffen
(`diff.ts`, `Field.svelte`), prüft der Nachtrag [phase-2-attempt-6.md](phase-2-attempt-6.md).

## Zusammenfassung

Die Befunde N1, N2 und N3 aus Versuch 3 sind behoben. N5 ist weitgehend behoben, N4 bleibt
bewusst offen.

- **Einträge, die keine Tabellen sind (N1):** `load_tolerant` merkt sich die Positionen einer
  Liste jetzt schon dann, wenn sie irgendeine Tabelle enthält. Der übernommene Test besteht. Meine
  Gegenproben bestehen ebenfalls:
  - eine Zahl statt eines Texts,
  - Text und kaputte Tabelle vor der ersten Maschine.

  Bei einer Liste nur aus Texten lehnt das Speichern eine neue Maschine ab, statt den Text zu
  überschreiben.
- **Plätze in der Datei (N2):** Die Warnung zum relativen Vault-Pfad und die Keyword-Kollision von
  Integrationen nennen den Platz in der Datei. Meine Gegenprobe prüft eine Kollision nach einer
  übersprungenen Integration: Pfad `[2]`, Zeile 13.
- **Derselbe Vault (N3):** `same_folder` vergleicht ohne Groß-/Kleinschreibung, mit `/` wie `\`
  und ohne Trenner am Ende. Derselbe Ordner wird einmal indexiert, auch wenn Obsidian ihn kennt
  und er eingetragen ist. Der eingetragene Pfad gewinnt.
- **Kleinigkeiten (N5):**
  - `launcher.md` beschreibt die Tausenderregel richtig, `SECURITY.md` sagt „hard to guess:
    16-bit“.
  - `o` meldet „werden noch indexiert“, solange eine Freigabe im ersten Lauf geprüft wird.
  - Ordner mit Punkt im Namen zählen für den Watcher.
- **Everything live:** Auf diesem Rechner läuft jetzt ein Everything mit IPC-Fenster. Die
  Live-Tests laufen und bestehen. Mein strengerer Live-Test prüft echte Treffer, Größe, Datum,
  Höchstzahl, leere Antworten und 30 abwechselnde Abfragen; er besteht. Damit ist der letzte Rest
  von P3v2-N5 erledigt.
- **N4 (quadratische Reparaturschleife):** bewusst unverändert. Das ist vertretbar (siehe unten).

Neu ist ein niedriger Befund. Die Ordnerregel für den Watcher zählt jetzt jede gelöschte oder
umbenannte Datei, deren Endung nicht auf der kleinen Liste `noise` steht. Eine gelöschte DLL oder
das sichere Speichern einer Einstellungsdatei (schreiben, dann umbenennen) in einem zusätzlichen
Ordner lässt die Liste wieder neu lesen. Das nimmt einen Teil von P3v2-N4 zurück (P3v4-N1).
Dazu kommen Kleinigkeiten (P3v4-N2).

## Prüfläufe

| Lauf | Ergebnis |
|---|---|
| `cargo fmt --all -- --check` | ok |
| `cargo clippy --workspace --all-targets -- -D warnings` | ok |
| `cargo test --workspace` | 446 bestanden, 8 ignoriert, 0 fehlgeschlagen (u. a. `scry-config` 76, `scry-local` 104, `scry-win` 32, App 31 Unit-Tests; `review_phase3_v3` 10 + 2 ignoriert) |
| `cd ui; npm run check` | 0 Fehler, 0 Warnungen (4488 Dateien) |
| `cd ui; npm test` | 21 Dateien, 156 Tests, alle grün |
| `cargo test -p scry-win live_query` | 1 bestanden (Everything läuft, der Test wird nicht mehr übersprungen) |
| `cargo test -p scry-local live_search` | 1 bestanden |
| `cargo test -p scry-app --test review_phase3_v4 live_everything_answers -- --ignored` | besteht: 20 Treffer für `explorer.exe` in 27 ms, `explorer.exe` mit Größe und Datum, `ext:dll` hält die Höchstzahl 5, eine Suche ohne Treffer ist leer, 30 abwechselnde Abfragen bekommen je ihre eigene Antwort, auch über `EverythingIndex` |

Die Läufe fanden im Worktree `scry-toolbar-p2` mit dessen eigenem `target` statt. GitHub Actions
werden wie bisher nicht gewertet. Die beiden eingebauten Live-Tests prüfen nur `all(...)` über die
Treffer. Sie bestünden deshalb auch mit einer leeren Antwort, und ich habe den strengeren Test
ergänzt.

**Reviewer-Tests am Zielort:** `review-tests/phase-3-attempt-4.rs` als
`app/tests/review_phase3_v4.rs`: 8 bestanden, 2 `befund_`-Tests schlagen erwartungsgemäß fehl
(einzeln wiederholt: gleiches Ergebnis), 1 ignoriert (live, einzeln bestanden). `rustfmt` und
`cargo clippy -p scry-app --tests -- -D warnings` sind sauber. Die Kopie ist wieder entfernt, die
Temp-Ordner (`scry-review-p3v4-*`) räumen die Tests selbst weg.

**Kein Probestart.** Die Änderungen sind durch Unit- und Integrationstests gegen echte Dateien,
Ordner, den Watcher und das laufende Everything abgedeckt. Registry und Konfiguration des Nutzers
wurden nicht berührt, ein Browser wurde nicht gesteuert. Everything habe ich nicht gestartet oder
umkonfiguriert, nur abgefragt.

## Status früherer Befunde

| Befund | Status | Nachweis |
|---|---|---|
| P3v3-N1 Ein Eintrag, der keine Tabelle ist, verschiebt die Positionen | behoben | `crates/config/src/load.rs:635` (`entries.iter().any(toml::Value::is_table)`). Übernommener Test ohne Präfix besteht. v4: eine Zahl zwischen zwei Maschinen (sp wird entfernt, die Zahl bleibt); Text und kaputte Tabelle vor der ersten Maschine (Meldungen `[0]` und `[1]`, Bearbeiten trifft `[2]`); eine Liste nur aus Texten lehnt die neue Maschine ab, ohne die Datei zu ändern (Meldung englisch: „entry 0 must be a plain value, not a table“, siehe P3v4-N2). |
| P3v3-N2 Vault- und Keyword-Meldungen nennen den Index im Fenster | behoben | `crates/config/src/validate.rs:313` (`file_index("obsidian.vaults", i)`), `:386` (`file_index("integrations.<art>", i)`). Übernommener Test besteht. v4: Kollision nach einer übersprungenen Integration nennt `integrations.services[2].keyword`, Zeile 13. |
| P3v3-N3 Derselbe Vault-Ordner wird doppelt indexiert | behoben | `crates/local/src/obsidian/provider.rs:188-201` (eingetragene und erkannte Vaults einmal je Ordner), `:322-330` (`same_folder`). Übernommener Test besteht. v4: drei Schreibweisen (Original, groß, mit `/` und Trenner am Ende) ergeben einen Vault; ein eingetragener Vault, den `obsidian.json` in Großbuchstaben kennt, erscheint einmal unter dem eingetragenen Pfad. Rest: keine Warnung beim Laden, kein Unit-Test für `same_folder` (P3v4-N2). |
| P3v3-N4 Reparaturschleife quadratisch | offen, vertretbar | Unverändert (`load.rs:584-591`). Messung aus Versuch 3: 2000 kaputte Einträge kosten ~1 s im Release. So viele Fehler entstehen praktisch nur in einer generierten Datei, und das Laden bleibt korrekt. Die lineare Lösung (Listen elementweise laden) wäre ein Umbau des toleranten Ladens. Für einen Randfall lohnt der Umbau jetzt nicht. Er sollte erfolgen, wenn `load_tolerant` ohnehin angefasst wird. Ein Kommentar an der Schleife wäre hilfreich. |
| P3v3-N5 Kleinigkeiten | weitgehend behoben | (a) Ordner mit Punkt: `crates/local/src/apps.rs:55` zählt jetzt Ordner, auch nicht mehr vorhandene Pfade (v4: Umbenennen von „App 2.1“ liest neu, eine Protokolldatei nicht). Neue Kehrseite: P3v4-N1. (b) `docs/launcher.md:103-106`: neue Regel mit Beispielen. (c) `SECURITY.md:53`: „hard to guess: a 16-bit hash“. Rest: Der Kommentar `crates/win/src/everything.rs:278` sagt weiter „not guessable“ (P3v4-N2). (d) Live-Test: läuft jetzt und besteht, auch mein strengerer. (e) Hinweis „wird indexiert“: `provider.rs:599-602`, `:516-523`. Rest: ohne Test (P3v4-N2). |
| P3v2-N5 (Rest) Live-Test gegen ein echtes Everything | erledigt | siehe Prüfläufe. Die Antworten des echten Everything werden angenommen, die Absenderprüfung (`everything.rs:234-237`) lässt sie also durch. |

## Bewertung nach Kriterien

| Kriterium | Gewicht | Teilnote | Begründung |
|---|---|---|---|
| Korrektheit & Robustheit | 30 % | 8.9 | Die Positionen stimmen jetzt für jede Form gemischter Inline-Listen; Plätze in der Datei für alle Meldungen zu Listen; derselbe Vault einmal; Everything antwortet live richtig, auch bei schnell abwechselnden Abfragen. Abzüge: Der Watcher liest bei gelöschten oder umbenannten Nicht-Anwendungsdateien wieder neu ein (P3v4-N1); die quadratische Schleife bleibt (N4, vertretbar). |
| Feature-Vollständigkeit | 20 % | 9.2 | Alle Quellen der Roadmap. Neu: Hinweis „werden noch indexiert“ bei einer langsamen Freigabe, Ordner mit Punkt im Startmenü, Everything live bestätigt. |
| Sicherheit | 15 % | 9.0 | `SECURITY.md` beschreibt die Kennung jetzt zutreffend. Die Absenderprüfung lässt das echte Everything durch. Verborgene Einträge gehen auch in gemischten Listen nicht verloren, und die Liste nur aus Texten wird nicht überschrieben. Kleiner Abzug: Der Kommentar im Code sagt noch „not guessable“. |
| Testqualität & Abdeckung | 15 % | 8.7 | Die Reviewer-Tests aus Versuch 3 sind übernommen, die Präfixe entfernt, `relevant` hat zwei neue Fälle. Lücken: Für `same_folder`, den neuen Indexierungshinweis und die Keyword-Kollision nach einer übersprungenen Integration gibt es keinen eigenen Test. Der Unit-Test des Watchers prüft gelöschte Ordner, aber keine gelöschte Datei mit fremder Endung. Deshalb blieb N1 unbemerkt. Die eingebauten Live-Tests bestünden auch mit einer leeren Antwort. |
| Codequalität & Architektur | 10 % | 8.8 | Kleine, gezielte Änderungen; `same_folder` und `indexing` sind sauber herausgezogen. Abzug: Die Ordnerregel arbeitet mit einer Ausschlussliste (`noise`). Die Frage „war das ein Ordner?“ lässt sich für gelöschte Pfade nicht beantworten. Eine Ausschlussliste ist dafür die schwächere Wahl, siehe N1. |
| Dokumentation | 10 % | 8.9 | `launcher.md`, `SECURITY.md` und CHANGELOG stimmen mit dem Verhalten überein. Abzug: der veraltete Code-Kommentar in `everything.rs:278`. |

**Rechnung:** 0.30 · 8.9 + 0.20 · 9.2 + 0.15 · 9.0 + 0.15 · 8.7 + 0.10 · 8.8 + 0.10 · 8.9
= 2.670 + 1.840 + 1.350 + 1.305 + 0.880 + 0.890 = **8.935 → 8.9**

## Neue Befunde

### Hoch

Keine.

### Mittel

Keine.

### Niedrig

#### P3v4-N1 – Gelöschte oder umbenannte Dateien lassen die Anwendungsliste wieder neu lesen

- Datei:Zeile: `crates/local/src/apps.rs:55` (`folder`: `… || !p.exists()`), `:35-40`
  (`noise`: nur zehn Endungen), `:59`.
- Beschreibung: Für ein Ereignis der Art `Remove` oder `Modify(Name)` gibt es den Pfad nicht
  mehr. `!p.exists()` ist dann immer wahr, und jede Datei zählt als möglicher Ordner, außer
  ihre Endung steht in `noise`. Belegt sind zwei Fälle in einem zusätzlichen Ordner (rekursiv
  beobachtet):
  - Eine gelöschte `old.dll` lässt die Liste neu lesen.
  - Sicheres Speichern lässt die Liste ebenfalls neu lesen: `settings.json.new` wird geschrieben
    und in `settings.json` umbenannt, der alte Name hat die Endung „new“.

  Vor `6bf841b` zählten beide nicht. Dasselbe gilt für `.pak`, `.cache`, `.bak`, `.part`,
  `.crdownload` und andere Endungen, die beim Aktualisieren oder Herunterladen anfallen.
- Auswirkung: Gering. Neu gelesen wird höchstens alle 2–10 s, nicht bei jedem Ereignis. Ein
  Programm, das in einem zusätzlichen Ordner regelmäßig seine Einstellungen sicher speichert,
  bringt den Fall aus P3v2-N4 aber teilweise zurück: Es lässt die Liste immer wieder neu lesen,
  obwohl sich nichts geändert hat. Das widerspricht „geringe Last“. Belegt durch
  `befund_a_removed_dll_does_not_read_the_list_again` und
  `befund_saving_settings_by_renaming_does_not_read_the_list_again`.
- Vorschlag: Statt einer Ausschlussliste eine Zulassungsliste verwenden. Eine Endung, die nur
  aus Ziffern und Punkten besteht oder Leerzeichen enthält („App 2.1“, „Python 3.12“), zählt als
  möglicher Ordner, ebenso ein Pfad, den der Watcher als Ordner meldet (`is_dir` beim Anlegen
  und beim neuen Namen). Gelöschte Pfade mit einer gewöhnlichen Dateiendung zählen nicht.
  Alternativ die bekannten Ordnernamen der letzten Lesung merken und nur diese bei `Remove`
  gelten lassen.

#### P3v4-N2 – Kleinigkeiten

- `crates/win/src/everything.rs:278`: Der Kommentar sagt weiter „Reply ids are not guessable from
  the outside“. `SECURITY.md:53` wurde auf „hard to guess: a 16-bit hash“ korrigiert, der
  Kommentar sollte dasselbe sagen.
- `crates/local/src/obsidian/provider.rs:322-330`, `:599-602`: `same_folder` und der neue Hinweis
  „werden noch indexiert“ haben keinen eigenen Test. `same_folder` decken nur die Reviewer-Tests
  ab, den Hinweis gar keiner. Ein Unit-Test für `search_notes` mit `loading = true` und einem
  leeren Ergebnis wäre einfach.
- `crates/config/src/validate.rs:308-330`: Ein doppelt eingetragener Vault-Ordner wird jetzt still
  zusammengelegt. Eine Warnung beim Laden (Vorschlag aus Versuch 3) fehlt. Das ist nicht falsch,
  aber der Nutzer erfährt nicht, dass ein Eintrag wirkungslos ist.
- `crates/config/src/edit.rs` (Formprüfung in `set`): Bei `engines = ["oops"]` scheitert das
  Hinzufügen einer Maschine mit der englischen Meldung „entry 0 must be a plain value, not a
  table“. Das ist sicher (nichts geht verloren) und betrifft nur Handarbeit. Hilfreicher wäre
  eine Meldung, die auf den kaputten Eintrag in der Datei verweist.
- `crates/win/src/everything.rs:513-522`, `crates/local/src/files_win.rs:116-138`: Die
  eingebauten Live-Tests bestünden auch, wenn Everything leer antwortet. Ein Treffer für
  `explorer.exe` lässt sich auf jedem Windows erwarten. Mein Test `live_everything_answers` zeigt
  eine strengere Form.

## Was für 8.5 fehlt

Nichts: Die Phase ist mit 8.9 bestanden. P3v4-N1 und N2 sind niedrig. Für sie allein ist kein
weiterer Nachtrags-Review nötig. Lohnend zuerst:

1. N1: die Ordnerregel des Watchers als Zulassungsliste, mit den zwei `befund_`-Tests als
   Regressionstests.
2. Die Reviewer-Tests dieser Runde in die regulären Suites übernehmen, dazu einen Unit-Test für
   den Indexierungshinweis.
3. N4 beim nächsten Umbau von `load_tolerant` (Listen elementweise laden).

## Reviewer-Tests

- `review-tests/phase-3-attempt-4.rs` (gehört nach `app/tests/review_phase3_v4.rs`): 11 Tests.
  - Es bestehen:
    - `a_number_among_engines_keeps_the_positions`: Eine Zahl zwischen zwei Maschinen; sp
      entfernen trifft sp, die Meldung nennt `web.engines[1]`.
    - `a_text_and_a_broken_table_before_the_first_engine`: Meldungen `[0]` und `[1]`,
      `file_index` 2, das Bearbeiten trifft ddg, beide kaputten Einträge bleiben.
    - `adding_an_engine_to_a_list_of_texts_only`: abgelehnt, Datei unverändert.
    - `keyword_collision_after_a_skipped_integration`: `integrations.services[2].keyword`,
      Zeile 13.
    - `spellings_of_the_same_vault_folder`: drei Schreibweisen, ein Vault.
    - `a_configured_vault_that_is_also_detected`: einmal, unter dem eingetragenen Pfad.
    - `renaming_a_folder_with_a_dot_reads_the_list_again`
    - `a_log_file_coming_and_going_changes_nothing`
  - 2 `befund_`-Tests schlagen erwartungsgemäß fehl (P3v4-N1):
    - `befund_a_removed_dll_does_not_read_the_list_again`
    - `befund_saving_settings_by_renaming_does_not_read_the_list_again`
  - `#[ignore]`: `live_everything_answers` (braucht ein laufendes Everything) besteht einzeln
    ausgeführt.
  - Die Watcher-Tests warten je etwa 5 s (Beruhigungszeit des Watchers).
  - Formatiert mit `rustfmt`, geprüft mit `cargo clippy -p scry-app --tests -- -D warnings`
    (sauber), während die Datei am Zielort lag.
- Eine UI-Testdatei für diesen Nachtrag gibt es nicht. Die UI-Teile des Commits prüft
  `review-tests/phase-2-attempt-6.test.ts`.
- Die Datei lag nur zum Ausführen am Zielort und ist wieder entfernt.

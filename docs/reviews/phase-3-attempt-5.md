# Review Phase 3 – Local sources (Versuch 5, Nachtrag)

**Note: 9.0 / 10** — BESTANDEN (Schwelle 8.5)

Geprüfter Stand: Branch `phase-4`, Commit `7711a03`. Gegenstand ist der Teil von `7711a03`
(„Polish after the phase 2/3 follow-up reviews; their reviewer tests adopted“), der die offenen
Befunde aus Versuch 4 betrifft (Commit `6bf841b`, Note 8.9, Bericht
[phase-3-attempt-4.md](phase-3-attempt-4.md)):

- `crates/local/src/apps.rs`,
- `crates/win/src/everything.rs`, `crates/local/src/files_win.rs`,
- `crates/local/src/obsidian/provider.rs`,
- `crates/config/src/validate.rs`, `ui/src/settings/messages.ts`,
- der übernommene Reviewer-Test `app/tests/review_phase3_v4.rs`.

Die Teile, die Phase 2 betreffen (`diff.ts`, `Field.svelte`), prüft
[phase-2-attempt-7.md](phase-2-attempt-7.md), die Nacharbeit zu Phase 4
[phase-4-attempt-3.md](phase-4-attempt-3.md).

## Zusammenfassung

- **P3v4-N1:** weitgehend behoben. Eine gelöschte oder umbenannte Datei zählt für den Watcher
  nur noch als möglicher Ordner, wenn ihre Endung keine Dateiart sein kann: keine Endung, mehr
  als fünf Zeichen oder eine Ziffer („App 2.1“). Eine gelöschte DLL und sicheres Speichern über
  `*.new` lösen kein Neulesen mehr aus. Die beiden früheren `befund_`-Tests bestehen ohne
  Präfix. Meine Gegenproben bestehen ebenfalls: Ein gelöschter Ordner „Python 3.12“ liest neu,
  ein gelöschtes `setup.msi` nicht. Die Regel bleibt aber eine Vermutung über Endungen. Zwei
  häufige Muster lassen die Liste weiter neu lesen (P3v5-N1):
  - SQLite-Journale (`*.db-journal`, `*.sqlite-wal`),
  - rotierte Protokolle (`app.log.5`).
- **P3v4-N2:** bis auf einen Punkt behoben:
  - Der Kommentar in `everything.rs` sagt jetzt „hard to guess: a 16-bit hash“.
  - `same_folder` und der Hinweis „werden noch indexiert“ haben eigene Unit-Tests.
  - Ein doppelt eingetragener Vault erzeugt die Warnung `vault-duplicate`, mit deutschem Text,
    Platz in der Datei und Zeile. Meine Gegenproben bestehen, auch nach einem übersprungenen
    Eintrag.
  - Die eingebauten Live-Tests verlangen jetzt mindestens einen Treffer.
  - Offen bleibt die englische Formmeldung bei einer Liste nur aus Texten.
- **P3v3-N4** (quadratische Reparaturschleife) bleibt bewusst offen, wie in Versuch 4
  begründet.

Neu sind nur Kleinigkeiten.

## Prüfläufe

Gemeinsame Läufe mit den Nachträgen zu Phase 2 und 4, Worktree `scry-p4` mit eigenem `target`.

| Lauf | Ergebnis |
|---|---|
| `cargo fmt --all -- --check` | ok |
| `cargo clippy --workspace --all-targets -- -D warnings` | ok |
| `cargo test --workspace` | 1. Lauf: 1 Fehlschlag außerhalb dieser Phase (`review_phase1.rs:190`, Zeitüberschreitung gegen 127.0.0.1 nach dem Neubau; einzeln 3 × grün). 2. Lauf: 584 bestanden, 9 ignoriert, 0 fehlgeschlagen. Darunter `scry-local` 106 (mit `the_same_folder_in_other_spellings` und `the_search_says_when_vaults_are_still_being_read`), `scry-config` 82, `review_phase3_v4` 10 + 1 ignoriert. |
| `cd ui; npm run check` | 0 Fehler, 0 Warnungen (4491 Dateien) |
| `cd ui; npm test` | 24 Dateien, 179 Tests, alle grün (darunter `messages.test.ts`: deutscher Text für jeden Code, auch `vault-duplicate`) |
| `cargo test -p scry-win live_query` | 1 bestanden; Everything läuft und liefert Treffer (`!found.is_empty()` greift) |
| `cargo test -p scry-local live_search` | 1 bestanden, ebenso mit Treffern |
| `cargo test -p scry-app --test review_phase3_v4 live_everything_answers -- --ignored` | 1 bestanden |

**Reviewer-Tests am Zielort:** `review-tests/phase-3-attempt-5.rs` als
`app/tests/review_phase3_v5.rs`: 4 bestanden, 2 `befund_`-Tests schlagen erwartungsgemäß fehl
(auch mit `--test-threads=1`). `cargo clippy -p scry-app --tests -- -D warnings` ist mit der
Datei sauber, sie ist mit `rustfmt` formatiert. Die Kopie ist wieder entfernt, die Temp-Ordner
(`scry-review-p3v5-*`) räumen die Tests selbst weg.

**Kein Probestart.** Watcher, Konfiguration und Everything sind durch Unit- und
Integrationstests gegen echte Ordner und das laufende Everything abgedeckt. Everything wurde nur
abgefragt, nicht gestartet oder umkonfiguriert. Registry und Konfiguration des Nutzers wurden
nicht berührt.

## Status früherer Befunde

| Befund | Status | Nachweis |
|---|---|---|
| P3v4-N1 Gelöschte Dateien lassen die Anwendungsliste neu lesen | weitgehend behoben | `crates/local/src/apps.rs:54-63`: Ordner ist, was ein Ordner ist, oder, wenn es fehlt, keine Endung hat oder eine mit mehr als fünf Zeichen oder einer Ziffer. Unit-Test `apps.rs:676-679` (DLL, `settings.json.new`). Übernommene Tests `a_removed_dll_does_not_read_the_list_again` und `saving_settings_by_renaming_does_not_read_the_list_again` bestehen ohne Präfix. Rest: P3v5-N1. |
| P3v4-N2 Kommentar `everything.rs` | behoben | `crates/win/src/everything.rs:278` („hard to guess … a 16-bit hash“), stimmt mit `SECURITY.md:53`. |
| P3v4-N2 Tests für `same_folder` und den Indexierungshinweis | behoben | `crates/local/src/obsidian/provider.rs:741-750` (Schreibweisen, „Vault 2“ ist ein anderer Ordner), `:753-764` (leerer Index beim Laden: `indexing`; mit Treffern keine Meldung, ohne Treffer `indexing`). |
| P3v4-N2 Doppelter Vault ohne Warnung | behoben | `crates/config/src/validate.rs:311-339` (Warnung `vault-duplicate` am späteren Eintrag, `file_index`), `ui/src/settings/messages.ts:54`. v5: Warnung am zweiten Eintrag, Zeile 5, Argument `path`; „Vault 2“ ohne Warnung; nach einem übersprungenen Eintrag `obsidian.vaults[2].path`, Zeile 8. Ohne eigenen Test im Produktcode (P3v5-N2). |
| P3v4-N2 Englische Formmeldung bei einer Liste nur aus Texten | offen | `crates/config/src/edit.rs:470` unverändert. Sicher, betrifft nur Handarbeit. |
| P3v4-N2 Live-Tests bestehen auch mit leerer Antwort | behoben | `crates/win/src/everything.rs:521-522`, `crates/local/src/files_win.rs:122`; beide laufen hier gegen Everything und bestehen. |
| P3v3-N4 Reparaturschleife quadratisch | offen, vertretbar | unverändert (Begründung in Versuch 4). |

## Bewertung nach Kriterien

| Kriterium | Gewicht | Teilnote | Begründung |
|---|---|---|---|
| Korrektheit & Robustheit | 30 % | 8.9 | Die belegten Fälle aus N1 sind behoben, Ordner mit Versionsnummer zählen weiter. Ein doppelter Vault wird gemeldet. Abzug: SQLite-Journale und rotierte Protokolle in einem zusätzlichen Ordner lassen die Liste weiter neu lesen (P3v5-N1); die quadratische Schleife bleibt (vertretbar). |
| Feature-Vollständigkeit | 20 % | 9.2 | Alle Quellen der Roadmap; neu ist die Warnung für einen doppelt eingetragenen Vault. |
| Sicherheit | 15 % | 9.1 | Kommentar und `SECURITY.md` sagen jetzt dasselbe über die Antwortkennung. Sonst unverändert gut. |
| Testqualität & Abdeckung | 15 % | 8.8 | Die Reviewer-Tests aus Versuch 4 sind übernommen. `same_folder` und der Indexierungshinweis haben Unit-Tests, die Live-Tests verlangen Treffer, `relevant` hat zwei neue Fälle. Lücken: Für `vault-duplicate` gibt es keinen Test im Produktcode (nur die Textprüfung in `messages.test.ts`). `relevant` prüft keine Endungen, die an der neuen Grenze liegen (lange Endungen, Ziffern). |
| Codequalität & Architektur | 10 % | 8.8 | Kleine, gezielte Änderungen. Abzüge: Die Normalisierung von Pfaden steht zweimal, als `same` in `validate.rs:311-319` und als `same_folder` in `provider.rs:322-330`. Die Ordnerregel bleibt eine Vermutung über Endungen statt eines Wissens, welche Ordner es gab. |
| Dokumentation | 10 % | 8.8 | Die Texte stimmen. Abzug: Die Nacharbeit fehlt im `CHANGELOG.md`: Warnung `vault-duplicate`, Ordnerregel des Watchers. |

**Rechnung:** 0.30 · 8.9 + 0.20 · 9.2 + 0.15 · 9.1 + 0.15 · 8.8 + 0.10 · 8.8 + 0.10 · 8.8
= 2.670 + 1.840 + 1.365 + 1.320 + 0.880 + 0.880 = **8.955 → 9.0**

## Neue Befunde

### Hoch

Keine.

### Mittel

Keine.

### Niedrig

#### P3v5-N1 – SQLite-Journale und rotierte Protokolle lassen die Anwendungsliste neu lesen

- Datei:Zeile: `crates/local/src/apps.rs:57-63` (`e.len() > 5 || e.chars().any(|c|
  c.is_ascii_digit())`), `:35-40` (`noise`).
- Beschreibung: Für einen fehlenden Pfad entscheidet die Endung. Als „keine Dateiart“ gelten
  Endungen mit mehr als fünf Zeichen oder mit einer Ziffer. Darunter fallen häufige
  Begleitdateien:
  - SQLite im Rollback-Modus legt bei jedem Schreiben `<db>-journal` an und löscht es wieder
    (Endung „db-journal“). Im WAL-Modus entstehen „sqlite-wal“ und „sqlite-shm“.
  - Rotierte Protokolle `app.log.1` … `app.log.5`: Das älteste wird gelöscht, Endung „5“.
  - Downloads im Browser: `.crdownload`.
- Auswirkung: Gering. Neu gelesen wird höchstens alle 2–10 s. Ein portables Programm mit
  SQLite in einem zusätzlichen Ordner lässt die Liste aber bei jedem Schreiben neu lesen. Das
  ist der Rest von P3v2-N4 bzw. P3v4-N1. Belegt durch
  `befund_a_sqlite_journal_coming_and_going_does_not_read_the_list_again` und
  `befund_removing_a_rotated_log_does_not_read_the_list_again`.
- Vorschlag: Die Ordnernamen der letzten Lesung merken und bei `Remove`/`Modify(Name)` nur sie
  gelten lassen. `notify` meldet beim Anlegen und beim neuen Namen, ob es ein Ordner ist. Das
  ersetzt die Vermutung durch Wissen. Ersatzweise `-journal`, `-wal`, `-shm`, `crdownload` und
  reine Ziffernendungen hinter einer bekannten Endung (`log.5`) in `noise` aufnehmen.

#### P3v5-N2 – Kleinigkeiten

- `crates/config/src/validate.rs:311-339`: Die Warnung `vault-duplicate` hat keinen Test in
  `scry-config`. Meine zwei Tests (Platz, Zeile, Argument, nach übersprungenem Eintrag) können
  übernommen werden.
- `validate.rs:311-319` wiederholt die Normalisierung aus `same_folder`
  (`crates/local/src/obsidian/provider.rs:322-330`). Beide sollten eine gemeinsame Funktion
  nutzen, etwa in `scry-config`, damit Warnung und Indexer nicht auseinanderlaufen.
- `ui/src/settings/messages.ts:54`: „{path} steht zweimal da“ klingt holprig, besser „ist
  zweimal eingetragen“.
- `CHANGELOG.md`: Die Nacharbeit aus `7711a03` fehlt.

## Was für 8.5 fehlt

Nichts: Die Phase ist mit 9.0 bestanden. Für einen eigenen Nachtrags-Review lohnt kein Befund.
Mit der nächsten Arbeit am Watcher:

1. N1: Die Ordnerregel auf bekannte Ordnernamen umstellen; die zwei `befund_`-Tests als
   Regressionstests übernehmen.
2. Die Tests für `vault-duplicate` in `scry-config` übernehmen und die Normalisierung
   zusammenlegen.
3. P3v3-N4 beim nächsten Umbau von `load_tolerant`.

## Reviewer-Tests

- `review-tests/phase-3-attempt-5.rs` (gehört nach `app/tests/review_phase3_v5.rs`): 6 Tests.
  - Es bestehen:
    - `removing_a_folder_with_a_version_reads_the_list_again`
    - `a_removed_installer_package_changes_nothing`
    - `a_vault_folder_listed_twice_is_reported_at_the_second_entry`
    - `a_duplicate_after_a_skipped_vault_names_its_place_in_the_file`
  - 2 `befund_`-Tests schlagen erwartungsgemäß fehl (P3v5-N1):
    - `befund_a_sqlite_journal_coming_and_going_does_not_read_the_list_again`
    - `befund_removing_a_rotated_log_does_not_read_the_list_again`
  - Die Watcher-Tests warten je etwa 5 s.
- Die Datei lag nur zum Ausführen am Zielort und ist wieder entfernt.

# Review Phase 3 – Local sources (Versuch 6, Nachtrag)

**Note: 8.9 / 10** — BESTANDEN (Schwelle 8.5)

Geprüfter Stand: Branch `phase-5`, Commit `898d2d6` (Worktree `scry-p5`). Gegenstand ist der
letzte Commit vor dem Merge, `fd6d123` („Everything: no abort-if-hung, a busy Everything gets its
time limit; live tests run on request“):

- `crates/win/src/everything.rs`: `SendMessageTimeoutW` ohne `SMTO_ABORTIFHUNG`;
- `crates/win/src/everything.rs` und `crates/local/src/files_win.rs`: die beiden Live-Tests
  gegen das echte Everything laufen nur noch mit `--ignored`.

Vorheriger Bericht: [phase-3-attempt-5.md](phase-3-attempt-5.md) (Commit `7711a03`, Note 9.0).

## Zusammenfassung

**Ohne `SMTO_ABORTIFHUNG`** kostet eine Abfrage an ein hängendes Everything jetzt ihr Zeitlimit.
Vorher scheiterte sie sofort, sobald Windows das Fenster für hängend hielt, also nach mehr als
5 s ohne Bearbeitung von Nachrichten. Die Kosten habe ich mit einem eigenen, absichtlich
hängenden IPC-Fenster unter einer eigenen Instanz gemessen. Das echte Everything blieb dabei
unberührt.

- Eine Abfrage mit 1 s Limit kommt nach etwa 1 s mit `Timeout` zurück, höchstens nach Limit
  plus 1 s.
- Zehn Abfragen im Abstand von 150 ms, wie beim Tippen, kommen jede innerhalb dieser Grenze
  zurück. Alle zehn zusammen brauchen unter 6 s, und die Abfrage danach kostet wieder nur ihr
  eigenes Limit.
- Die Warteschlange wächst nicht: Eine Abfrage, deren Aufrufer schon aufgegeben hat, wird nicht
  mehr gesendet (`everything.rs:282-287`).

Im Launcher heißt das:

- Die Dateisuche bricht nach dem Suchlimit der Engine ab (`search.timeout`, Standard 1,5 s)
  und meldet „Everything did not answer in time“.
- Alle anderen Quellen erscheinen vorher, die Engine liefert sie einzeln aus.
- Der Everything-Thread bleibt pro Abfrage bis zu 2 s belegt (`files_win.rs:12`), höchstens
  das Doppelte (siehe N1).

Das ist vertretbar. Ein beschäftigtes Everything, das innerhalb des Limits antwortet, ist der
häufigere Fall, und die Begründung im Commit ist plausibel. Den Vorteil konnte ich hier aber
nicht nachstellen. Beim ersten Live-Lauf arbeitete Everything mit einem vollen Kern die Dateien
des Build-Ordners ein und beantwortete keine Abfrage innerhalb von 3 s. Ein paar Minuten
später antwortete es in 37 ms.

**Die beiden Live-Tests nur auf Anforderung** laufen zu lassen, ist richtig: Ihr Ergebnis hängt
vom Zustand eines fremden Programms ab, und gerade der eigene Build beschäftigt Everything. Die
Kehrseite: Läuft Everything, überspringt sich der Fake-Test für späte Antworten in
`app/tests/review_phase3_v1.rs` selbst. Auf einem Entwicklungsrechner mit Everything läuft
dann kein Ende-zu-Ende-Test der IPC mehr. Mein Test zeigt, dass eine eigene Instanz über
`set_instance` das Problem löst (N1).

Die offenen Punkte aus Versuch 5 (P3v5-N1, N2, der Rest von P3v4-N2, P3v3-N4) berührt die
Änderung nicht; sie bleiben, wie sie waren.

## Prüfläufe

Gemeinsame Läufe mit den Reviews zu Phase 4 und 5 auf dem Stand `898d2d6`, `CARGO_TARGET_DIR`
unter `%TEMP%\scry-target-p5`; ein zweiter Reviewer baute gleichzeitig in `scry-p6`.

| Prüfung | Ergebnis |
|---|---|
| `cargo fmt --all -- --check` | grün |
| `cargo clippy --workspace --all-targets -- -D warnings` | grün |
| `cargo test --workspace` | grün im ersten Lauf: 726 bestanden, 11 ignoriert, 0 fehlgeschlagen. Darunter `scry-win` 31 + 1 ignoriert, `scry-local` 105 + 1 ignoriert, `review_phase3_v1` 20 + 3 ignoriert, `_v4` 10 + 1 ignoriert. `starts_the_reply_thread_on_the_first_query` fragt das echte Everything weiterhin und duldet `Timeout`. |
| `ui/`: `npm run check`, `npm test` | grün (0 Fehler; 24 Dateien, 182 Tests) |
| `cargo test -p scry-win live_query -- --ignored`, 1. Lauf | **rot**: `Timeout` nach 3 s (`everything.rs:523`). Everything lief dabei mit 5 CPU-Sekunden in 5 s; es arbeitete den gerade gebauten `target`-Ordner unter `%TEMP%` ein. |
| `cargo test -p scry-local live_search -- --ignored`, 1. Lauf | **rot**: `Timeout` auch beim zweiten Versuch im Test (`files_win.rs:136`) |
| beide, 2. Lauf einige Minuten später | grün (0,05 s und 0,08 s; Everything bei 0,1 CPU-Sekunden in 3 s) |
| eigener Live-Test mit wachsendem Limit (2 s, 10 s, 30 s) | grün: Antwort nach 37 ms beim ersten Limit |

**Reviewer-Tests am Zielort:** `review-tests/phase-3-attempt-6.rs` als
`crates/win/tests/review_phase3_v6.rs`: 2 bestanden, dazu 1 ignorierter Live-Test, der mit
`--include-ignored` ebenfalls bestand. `rustfmt --check` und `cargo clippy -p scry-win --test
review_phase3_v6 -- -D warnings` sind sauber. Die Kopie und der dafür angelegte Ordner
`crates/win/tests` sind wieder entfernt. Das hängende Testfenster ist unsichtbar und wird vom
Test selbst zerstört. Die Instanz wird zurückgesetzt. Everything wurde nur abgefragt, nicht
gestartet, beendet oder umkonfiguriert.

## Status früherer Befunde

| Befund | Status | Nachweis |
|---|---|---|
| P3v5-N1 SQLite-Journale und rotierte Protokolle lesen die Anwendungsliste neu | offen, unberührt | `crates/local/src/apps.rs` unverändert. |
| P3v5-N2 Kleinigkeiten (`vault-duplicate` ohne Test in `scry-config`, doppelte Normalisierung, holpriger Text, `CHANGELOG.md`) | offen, unberührt | `validate.rs`, `provider.rs`, `messages.ts` unverändert. |
| P3v4-N2 Rest: englische Formmeldung bei einer Liste nur aus Texten | offen, unberührt | `crates/config/src/edit.rs` unverändert. |
| P3v3-N4 quadratische Reparaturschleife | offen, vertretbar | unverändert. |
| P3v4-N2 Live-Tests verlangen Treffer | weiter erfüllt, jetzt auf Anforderung | `everything.rs:513-528`, `files_win.rs:122-140`: `#[ignore]` mit Begründung; die Prüfung auf Treffer bleibt. |

## Bewertung nach Kriterien

| Kriterium | Gewicht | Teilnote | Begründung |
|---|---|---|---|
| Korrektheit & Robustheit | 30 % | 8.9 | Ein beschäftigtes Everything, das Windows für hängend hält, scheitert nicht mehr sofort. Ein wirklich hängendes kostet das Limit der Abfrage, aber ohne Stau (gemessen). Der Rest von P3v5-N1 und P3v3-N4 bleibt. Klein: Der Thread wartet bis zum doppelten Limit, und das Limit liegt über dem Suchlimit der Engine (N1). |
| Feature-Vollständigkeit | 20 % | 9.2 | Unverändert. |
| Sicherheit | 15 % | 9.1 | Unverändert. Ein fremdes Fenster mit Everythings Klassennamen konnte schon vorher Abfragen annehmen; jetzt kann es den Everything-Thread pro Abfrage höchstens das doppelte Limit aufhalten. Das ist kein neuer Angriffsweg. |
| Testqualität & Abdeckung | 15 % | 8.6 | Die Entscheidung für `#[ignore]` ist richtig. Läuft Everything, prüft der normale Lauf die IPC aber nicht mehr Ende zu Ende: Der Fake-Test überspringt sich, die Live-Tests sind ignoriert. Für das neue Verhalten bei einem hängenden Everything gibt es keinen Test im Produktcode (N1). |
| Codequalität & Architektur | 10 % | 8.8 | Kleine, gut kommentierte Änderung. Die Begründung steht am Aufruf. |
| Dokumentation | 10 % | 8.6 | `CHANGELOG.md` erwähnt die Änderung nicht. Dass die Live-Tests nur mit `--ignored` laufen, steht nur im Attribut (N1). |

**Rechnung:** 0.30 · 8.9 + 0.20 · 9.2 + 0.15 · 9.1 + 0.15 · 8.6 + 0.10 · 8.8 + 0.10 · 8.6
= 2.670 + 1.840 + 1.365 + 1.290 + 0.880 + 0.860 = **8.905 → 8.9**

## Neue Befunde

### Hoch

Keine.

### Mittel

Keine.

### Niedrig

#### P3v6-N1 – Grenzen der Wartezeit, Testlücke, Changelog

- **Doppeltes Limit:** `crates/win/src/everything.rs:380-395` wartet in `SendMessageTimeoutW`
  bis zum Limit. Danach beginnt `:400` (`deadline = now + timeout`) eine zweite volle Wartezeit
  auf die Antwort. Der Thread kann so bis zu 2 × 2 s an einer Abfrage hängen, deren Aufrufer
  nach 3 s aufgibt. Das war schon vorher so, fällt aber erst jetzt ins Gewicht, weil ein
  hängendes Everything nicht mehr sofort scheitert. Vorschlag: die Frist einmal vor dem Senden
  festlegen.
- **Limit über dem Suchlimit:** `crates/local/src/files_win.rs:12` (2 s) liegt über dem
  Standard von `search.timeout` (1,5 s, `crates/config/src/model.rs:243`). Antworten zwischen
  1,5 s und 2 s rechnet Everything aus, die Engine zeigt sie aber nie. Der Thread ist in der
  Zeit belegt. Vorschlag: das Limit aus der verbleibenden Suchzeit ableiten oder auf 1,5 s
  setzen.
- **Testlücke:**
  - `app/tests/review_phase3_v1.rs:494-497` überspringt den Test für späte Antworten, sobald
    Everything läuft. Mit den jetzt ignorierten Live-Tests prüft ein normaler Lauf auf einem
    Rechner mit Everything die IPC nicht mehr Ende zu Ende.
  - Mit `scry_win::everything::set_instance` und einer eigenen Instanz lässt sich der Fake
    immer starten, wie `review-tests/phase-3-attempt-6.rs` zeigt.
  - Meine zwei Tests zum hängenden Everything können als Regressionstests übernommen werden.
- **Doku:** `CHANGELOG.md` nennt weder den Wegfall von `SMTO_ABORTIFHUNG` noch die Live-Tests
  auf Anforderung. Ein Hinweis, wie man sie startet (`cargo test -p scry-win live_query --
  --ignored`), fehlt in der Entwicklerdoku.

## Was für 8.5 fehlt

Nichts: Die Phase bleibt mit 8.9 bestanden. Die Note sinkt gegenüber Versuch 5 leicht. Das
liegt nicht an der Änderung selbst, sondern an der Testlücke und dem fehlenden Changelog-Eintrag.
Mit der nächsten Arbeit an Everything:

1. N1: die Frist einmal festlegen, das Limit an das Suchlimit binden, den Fake-Test über eine
   eigene Instanz immer laufen lassen; die Reviewer-Tests übernehmen.
2. Die offenen Punkte aus Versuch 5 wie dort beschrieben.

## Reviewer-Tests

- `review-tests/phase-3-attempt-6.rs`, gehört nach `crates/win/tests/review_phase3_v6.rs` (nur
  Abhängigkeiten von `scry-win`): 3 Tests, alle bestehen.
  - `a_hung_everything_costs_one_time_limit_per_query`: Das Fenster hängt seit über 5 s, also
    hält Windows es für hängend. Zwei Abfragen mit 1 s Limit dauern jeweils mindestens 0,9 s
    und höchstens 2,5 s. Mit dem früheren Flag wären sie sofort gescheitert.
  - `queries_behind_a_hung_everything_do_not_pile_up`: zehn Abfragen im Abstand von 150 ms,
    jede innerhalb von Limit + 1,5 s, zusammen unter 6 s, die nächste wieder innerhalb ihres
    Limits.
  - `live_everything_answers_with_a_generous_limit` (ignoriert, braucht Everything): fragt mit
    2 s, 10 s und 30 s und gibt die Antwortzeit aus.
- Das hängende Fenster ist ein unsichtbares Fenster der Klasse
  `EVERYTHING_TASKBAR_NOTIFICATION_(scry-review-p3v6)`. Die Instanz wird nach jedem Test
  zurückgesetzt, und die Tests laufen nacheinander. Zusammen dauern sie etwa 24 s.

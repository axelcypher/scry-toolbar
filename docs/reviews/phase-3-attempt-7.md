# Review Phase 3 – Local sources (Versuch 7, Nachtrag)

**Note: 9.0 / 10** — BESTANDEN (Schwelle 8.5)

Geprüfter Stand: Branch `main`, Commit `21186dd`. Gegenstand ist der Teil von `d068804`, der
Phase 3 betrifft: Die Frist einer Everything-Abfrage ist auf 60 s gekappt
(`crates/win/src/everything.rs:320-321`). Das war die dritte Kleinigkeit aus P5v3-N4.

Vorheriger Bericht zu Phase 3: [phase-3-attempt-6.md](phase-3-attempt-6.md) (Note 8.9). Die
Behebungen von P3v6-N1 (`20d2223`) hat der Nachtrag zu Phase 5, Versuch 3
([phase-5-attempt-3.md](phase-5-attempt-3.md#phase-3-und-4-in-diesem-nachtrag)) schon
geprüft; hier steht nur ihr Status.

## Zusammenfassung

Die Änderung ist eine Zeile und richtig:

- `timeout.min(Duration::from_secs(60))` steht vor beiden Rechnungen, `Instant::now() +
  timeout` und `timeout + HANDOVER`. Keine von beiden kann mehr überlaufen.
- Gemessen mit einem eigenen Stand-in, das jede Abfrage annimmt und nie antwortet: Eine
  Abfrage mit `Duration::MAX` endet nach 60.00 s mit `Timeout`, ohne Panik.
- Die App übergibt weiter höchstens das Suchlimit (`search.timeout`). Die Kappung ist also nur
  eine Absicherung der öffentlichen Schnittstelle.
- Der Everything-Thread bleibt bei einer gekappten Abfrage höchstens 60 s belegt. Abgelaufene
  Abfragen dahinter sendet er nicht mehr.

Die offenen Punkte aus Versuch 5 berührt `d068804` nicht.

Beim Schreiben des Tests fiel ein älteres Verhalten auf: Eine gesetzte Instanz ohne Fenster
fällt still auf die Standardinstanz zurück (N1). Dabei hat mein erster Testentwurf einmal das
echte Everything gefragt, nur lesend: Suche „review“, 5 Treffer. Der Test ist entfernt.

## Prüfläufe

Gemeinsame Läufe mit den Nachtrags-Reviews zu Phase 5 und 7 auf dem Stand `21186dd`. Werkzeuge
aus `%USERPROFILE%\.cargo\bin`, `CARGO_TARGET_DIR=%TEMP%\scry-target-reviewA`.

| Prüfung | Ergebnis |
|---|---|
| `cargo fmt --all -- --check` | grün |
| `cargo clippy --workspace --all-targets -- -D warnings` | grün |
| `cargo test --workspace --no-fail-fast` | grün im ersten Lauf: 901 bestanden, 0 fehlgeschlagen, 12 ignoriert (63 Testprogramme). Darunter `scry-win` 36 + 1 ignoriert, `everything_deadline` 1, `review_phase3_v6` 2 + 1 ignoriert, `review_phase3_v1` 20 + 3 ignoriert, `_v2` 11 + 2, `_v3` 10 + 2, `_v4` 10 + 1. |
| `ui/`: `npm run check` | grün (4504 Dateien, 0 Fehler, 0 Warnungen) |
| `ui/`: `npm test` | grün: 32 Dateien, 244 Tests |

**Reviewer-Test am Zielort:** `review-tests/phase-3-attempt-7.rs` lief als vorübergehende Kopie
`crates/win/tests/review_phase3_v7.rs` mit `--include-ignored`: 1 Test, bestanden (`Timeout`
nach 60.0000712 s). `rustfmt` und `cargo clippy -p scry-win --test review_phase3_v7 -- -D
warnings` sind sauber. Die Kopie ist wieder entfernt. Das Stand-in ist ein unsichtbares Fenster
der Klasse `EVERYTHING_TASKBAR_NOTIFICATION_(scry-review-p3v7)`. Der Test zerstört es selbst
und setzt die Instanz zurück.

Die Live-Tests gegen das echte Everything (`--ignored` in `scry-win` und `scry-local`) liefen in
dieser Runde nicht.

## Status früherer Befunde

| Befund | Status | Nachweis |
|---|---|---|
| P5v3-N4 (Teil) Everything-Frist ohne Kappung | **behoben** | `everything.rs:320-321`; `CHANGELOG.md` („An Everything query waits at most a minute“). Gemessen 60.00 s mit `Duration::MAX`. Kein Test im Produktcode (N1). |
| P3v6-N1 Doppeltes Limit, Limit über dem Suchlimit, Testlücke, Doku | behoben (geprüft in Phase 5, Versuch 3) | `everything.rs` mit einer Frist je Abfrage, `files_win.rs` mit `set_timeout`, `everything_deadline.rs`, `review_phase3_v6.rs` übernommen. In diesem Lauf grün. |
| P3v5-N1 SQLite-Journale und rotierte Protokolle lesen die Anwendungsliste neu | offen, unberührt | `crates/local/src/apps.rs` seit `898d2d6` unverändert. |
| P3v5-N2 Kleinigkeiten (`vault-duplicate` ohne Test in `scry-config`, doppelte Normalisierung, holpriger Text, `CHANGELOG.md`) | offen, unberührt | `validate.rs` und `provider.rs` unverändert. |
| P3v4-N2 Rest: englische Formmeldung bei einer Liste nur aus Texten | offen, unberührt | `crates/config/src/edit.rs` unverändert. |
| P3v3-N4 quadratische Reparaturschleife | offen, vertretbar | unverändert. |

## Bewertung nach Kriterien

| Kriterium | Gewicht | Teilnote | Begründung |
|---|---|---|---|
| Korrektheit & Robustheit | 30 % | 9.0 | Mit P3v6-N1 und der Kappung ist die Fristrechnung von Everything jetzt vollständig: eine Frist je Abfrage, höchstens das Suchlimit, kein Überlauf (gemessen). Abzüge: P3v5-N1 und P3v3-N4 bleiben. Eine gesetzte, aber nicht laufende Instanz fragt still die Standardinstanz (N1). |
| Feature-Vollständigkeit | 20 % | 9.2 | Unverändert. |
| Sicherheit | 15 % | 9.1 | Unverändert. Ein fremder Aufrufer der öffentlichen Schnittstelle kann den Thread nicht mehr mit `Duration::MAX` zum Absturz bringen. |
| Testqualität & Abdeckung | 15 % | 8.6 | Der Fristtest unter eigener Instanz und die übernommenen Reviewer-Tests laufen jetzt immer. Für die Kappung gibt es keinen Test. Ein schneller Test ist nicht möglich, ohne ein Stand-in, das antwortet (N1); meiner braucht 60 s und ist deshalb ignoriert. |
| Codequalität & Architektur | 10 % | 8.9 | Kleine Änderung mit Kommentar an der richtigen Stelle. Die 60 s stehen als Zahl im Code statt als Konstante neben `HANDOVER`. |
| Dokumentation | 10 % | 8.8 | `CHANGELOG.md` nennt die Kappung. Dass `files.instance` auf die Standardinstanz zurückfällt, steht nicht in `configuration.md:178` (N1). |

**Rechnung:** 0.30 · 9.0 + 0.20 · 9.2 + 0.15 · 9.1 + 0.15 · 8.6 + 0.10 · 8.9 + 0.10 · 8.8
= 2.700 + 1.840 + 1.365 + 1.290 + 0.890 + 0.880 = **8.965 → 9.0**

## Neue Befunde

### Hoch

Keine.

### Mittel

Keine.

### Niedrig

#### P3v7-N1 – Eine gesetzte Instanz fällt still auf die Standardinstanz zurück; Kappung ohne Test

- Datei:Zeile:
  - `crates/win/src/everything.rs:40-50` (`window_classes`): erst die gesetzte Instanz, dann
    die Standardinstanz, dann „1.5a“.
  - `docs/configuration.md:178`: „Unset: the default instance, and Everything 1.5's "1.5a"“.
  - `crates/win/src/everything.rs:320-321`: die Kappung.
- Beschreibung:
  - **Rückfall:** Läuft die mit `files.instance` gewählte Instanz nicht, nimmt Scry ohne
    Hinweis die Standardinstanz oder die von 1.5. Wer zwei Instanzen betreibt, etwa eine nur
    für ein Archivlaufwerk, bekommt dann Treffer aus dem falschen Index. Die Doku beschreibt
    den Rückfall nur für den Fall „nicht gesetzt“.
  - **Tests:** Derselbe Rückfall trifft Tests. Ein Test mit `set_instance` und ohne
    Stand-in-Fenster fragt das echte Everything, so ging es meinem ersten Entwurf. Die
    vorhandenen Tests legen ihr Fenster immer vorher an, sind also nicht betroffen.
  - **Kappung:** Für die Kappung gibt es keinen Test im Produktcode.
- Vorschlag:
  - Ist eine Instanz gesetzt, nur diese fragen. Sonst den Rückfall in `configuration.md`
    nennen und im Log vermerken.
  - Die 60 s als Konstante (`QUERY_MAX`) neben `HANDOVER` führen.
  - Den Reviewer-Test als ignorierten Langläufer übernehmen. Oder die Rechnung in eine kleine
    Funktion ziehen (`fn limits(timeout) -> (Duration, Duration)`) und sie mit `Duration::MAX`
    als Unit-Test prüfen.

## Was für 8.5 fehlt

Nichts: Die Phase bleibt mit 9.0 bestanden. Bei Gelegenheit:

1. P3v7-N1: Rückfall der Instanz klären oder dokumentieren; Konstante und Unit-Test für die
   Kappung.
2. Die offenen Punkte aus Versuch 5 (P3v5-N1, P3v5-N2, Rest von P3v4-N2, P3v3-N4) wie dort
   beschrieben.

## Reviewer-Tests

- `review-tests/phase-3-attempt-7.rs`, gehört nach `crates/win/tests/review_phase3_v7.rs` (nur
  Abhängigkeiten von `scry-win`): 1 Test, ignoriert, weil er 60 s dauert.
  - `an_unbounded_query_ends_after_a_minute`: Das Stand-in nimmt jede Abfrage an und
    antwortet nie. Eine Abfrage mit `Duration::MAX` endet ohne Panik nach 59–62 s mit
    `Timeout`; gemessen 60.00 s.
- Ausgeführt als vorübergehende Kopie am Zielort mit `--include-ignored --test-threads=1`,
  danach entfernt.
- Kein echtes System wurde angesprochen. Das echte Everything wurde einmal lesend gefragt
  (siehe Zusammenfassung), nicht gestartet, beendet oder umkonfiguriert.

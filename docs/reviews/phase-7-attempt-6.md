# Review Phase 7 – Auto-Update (Nachtrag: Befunde des Code-Reviews), Versuch 6

**Reviewer:** Claude (Review-Agent), Reasoning high
**Commit:** `ebd0a59` („Updater: code review findings“), Branch `claude/project-thread-94kg71`
**Datum:** 2026-11-28

**Note: 8.8 / 10**: BESTANDEN (Schwelle 8.5)

## Zusammenfassung

Alle sieben Punkte des Code-Reviews sind umgesetzt, und zu jedem gibt es einen Test. Einen Rückschritt habe ich nicht gefunden.

Eine Lücke bleibt bei Punkt 3. Nach einem Neustart von Windows, bei dem die alte Version weiterläuft, soll die Version wieder angeboten werden. Antwortet GitHub dabei mit 304, wird sie trotzdem nicht angeboten (P7v6-N1, durch Gegenprobe belegt). Der neue Test zeigt das nicht, weil der Fake-Server das ETag nicht beachtet.

- **1 ETag:** Das ETag gilt nur für den Kanal und die laufende Version, für die es geholt wurde (`etag_version`, `updater.rs:681-686`). Ein Kanalwechsel löscht `etag_version` (`:626`). Wird ein gespeichertes Release beim Start verworfen, wird auch das ETag gelöscht (`:493`).
- **2 Download:**
  - Die erste Anfrage geht mit Fortschritt über `download` (`:792-801`).
  - Beide Anfragen teilen sich eine gemeinsame Frist (`:834-838`). Ist die Frist erschöpft, kommt sofort `download_timeout()`.
  - Eine Weiterleitung wird weiterhin nicht gelesen und nicht verfolgt (`http.rs:136-143`).
  - Das Token geht weiterhin nur an den API-Host.
- **3 Exit-Code 3010:**
  - Die Version wird in `update.json` gemerkt, zusammen mit `restart_boot` (`:756-762`).
  - Beim Start wird die Sperre aufgehoben, wenn die Version läuft oder die Startzeit von Windows um mehr als 120 s abweicht (`:495-509`).
  - `fetch` filtert die gesperrte Version, sowohl bei 200 als auch bei 304.
  - `booted_at` ist `unix_now - GetTickCount64/1000` (`win.rs:164-168`), mit zutreffendem `SAFETY`-Kommentar.
  - Der Knopf „installieren“ neben dem Hinweis auf 3010 entfällt jetzt, weil `available` auf `None` gesetzt wird.
- **4 Erster Status:** `Updater::new` läuft in `spawn_blocking`. Bis dahin steht im Status nur die laufende Version. Scheitert der Thread, wird ein Fehler geloggt.
- **5 Vorzeitige Prüfung:** `due` wird vor `fetch` berechnet. Nur eine fällige Prüfung zählt als Fehlschlag. Meine Gegenprobe bestätigt: Eine vorzeitige Prüfung während der Wartezeit nach einem Fehlschlag lässt den nächsten Versuch unverändert.
- **6 Redirect ohne Location:** wird zu `download-failed` mit dem Status.
- **7 Neue Fehlercodes:** `installer-not-run` (`detail`) und `bad-file-name` (`name`) haben deutsche Texte in `updates.ts`. Der Oberflächentest prüft sie gegen den Rust-Quelltext.

## Bewertung nach Kriterien

| Kriterium | Gewicht | Teilnote | Begründung |
|---|---|---|---|
| Korrektheit & Robustheit | 30 % | 8.6 | Alle Punkte sind richtig umgesetzt. Die gemeinsame Frist und der Fortschritt beim direkten Download stimmen, ebenso der Fehlerzähler. Abzug: Die Freigabe nach dem Neustart von Windows scheitert an einem 304 (N1). Das ist selten, weil der Fall „Neustart, aber alte Version“ selbst selten ist. Kleinigkeiten in N2. |
| Feature-Vollständigkeit | 20 % | 9.0 | Alle sieben Punkte sind erledigt. 3010 ist jetzt dauerhaft gemerkt und auf der Seite folgerichtig. Die Grenze `per_page=30` ist begründet und bewusst gelassen. |
| Sicherheit | 15 % | 9.0 | Nichts verschlechtert. Das Token geht nur an den API-Host, die Weiterleitung wird weiter geprüft, und `bad-file-name` lehnt Pfade weiter ab. `unsafe` ist minimal und hat einen Kommentar. |
| Testqualität & Abdeckung | 15 % | 8.6 | Fünf neue, gezielte Tests, dazu der angepasste Test zu 3010 und die Fehlercodes im UI-Test. Lücke: Der Fake-Server antwortet immer 200 und beachtet `If-None-Match` nicht. Der Test „neu gestartet, alte Version ⇒ wieder angeboten“ besteht deshalb, obwohl es mit einem echten Server nicht klappt (N1). `spawn` selbst ist ungetestet. |
| Codequalität & Architektur | 10 % | 9.0 | Kleine, gut kommentierte Änderungen. `restart_pending` ist eine eigene Hilfsfunktion, die Startzeit steckt hinter dem Trait `System`, die neue Windows-Funktion ist minimal. |
| Dokumentation | 10 % | 8.9 | `installation.md` und `CHANGELOG.md` stimmen mit dem Code überein, die Doc-Kommentare auch. Die Zusage „offered again after a restart of Windows“ gilt praktisch nur bei einer 200-Antwort (N1). |

**Rechnung:** 0.30 · 8.6 + 0.20 · 9.0 + 0.15 · 9.0 + 0.15 · 8.6 + 0.10 · 9.0 + 0.10 · 8.9
= 2.580 + 1.800 + 1.350 + 1.290 + 0.900 + 0.890 = **8.810 → 8.8**

## Status früherer Befunde

| Befund | Status | Nachweis |
|---|---|---|
| P7v5-N1 – später Neustart nach Zeitüberschreitung | offen, unberührt | Der Commit ändert `unelevated.rs` und `app/src/updates.rs:39-46` nicht. |
| P7v5-N2 – Zweitstart mit `--autostart` öffnet den Launcher | offen, unberührt | `app/src/lib.rs` ist nicht geändert. |
| P7v5-N3 – Kleinigkeiten | **teilweise behoben** | **3010:** Nach 3010 ist `available` jetzt `None`, der Knopf „installieren“ entfällt also (`updater.rs:761`). Unverändert offen: die Meldung „no desktop window“ und der dauerhafte Hinweis bei `elevated`. |

## Befunde

### Hoch

Keine.

### Mittel

Keine.

### Niedrig

#### P7v6-N1 – Nach Neustart von Windows mit alter Version verhindert ein 304 das erneute Angebot

- Datei:Zeile:
  - `crates/update/src/updater.rs:495-509`: Die Sperre wird aufgehoben, das ETag bleibt.
  - `updater.rs:761`: `set_release(None)` bei 3010 behält das ETag.
  - `updater.rs:701`: Das Release wird gefiltert und zusammen mit dem ETag gespeichert.
  - `updater.rs:704-707`: Bei 304 wird das gespeicherte `None` geliefert.
  - Test `tests.rs` `after_exit_code_3010_the_version_waits_for_the_restart_of_windows`.
- Beschreibung:
  - **Ablauf:** Nach 3010 wird das angebotene Release auf `None` gesetzt (oder eine 200-Antwort gefiltert gespeichert). Das ETag für Kanal und laufende Version bleibt gültig. Hebt der nächste Start die Sperre wegen eines Neustarts von Windows auf und läuft die alte Version weiter, schickt die nächste Prüfung das alte ETag. GitHub antwortet mit 304, und `fetch` liefert das gespeicherte `None`. Die Version wird also erst wieder angeboten, wenn sich die Liste bei GitHub ändert.
  - **Beleg:** Meine Gegenprobe `review_v6_reboot_with_old_version_and_304_offers_again` scheitert mit `left: (Some("\"etag-1\""), None)`.
  - **Warum der Test es nicht zeigt:** Der Fake-Server beachtet `If-None-Match` nicht.
  - **Folgen:** Selten, weil der Fall selbst selten ist. Außerdem ändert sich das ETag der Liste oft schon durch `download_count`.
- Vorschlag:
  - Wird die Sperre aufgehoben, ohne dass die Version läuft, auch `saved.etag` löschen.
  - Oder: das ungefilterte Release speichern und `restart_pending` erst bei Angebot und Status anwenden.
  - In beiden Fällen den Test mit einer 304-Antwort ergänzen.

#### P7v6-N2 – Kleinigkeiten

- **Tray beim Start:** `Updater::new` meldet ein gespeichertes Release über `notify`, bevor `publish()` den Status schreibt (`updater.rs:537-543`). Bisher war `state.updater` in diesem Moment noch leer, und `tray::installable` hat `is_none_or` geliefert, also `true`. Mit `spawn_blocking` ist der Handle jetzt meist schon gesetzt, der gemeinsame Status aber noch der Platzhalter (`installable: false`). Läuft `tray::refresh` (`app/src/tray.rs:68-75`) in diesem kurzen Fenster, heißt der Eintrag bis zur nächsten Meldung „auf der Release-Seite“. Abhilfe: `publish()` vor `notify` aufrufen.
- **Meldung bei Zeitüberschreitung:** Bei der zweiten Anfrage nennt die Meldung die restliche Frist, nicht die ganze („took longer than 893 s“, `http.rs:220` mit `left` aus `updater.rs:834`). Der Text auf der Seite (`network: … ({message})`) zeigt diese Zahl.
- **Startzeit:** `booted_at` hängt an der Systemuhr. Eine Korrektur der Uhr um mehr als 120 s zwischen der Installation und dem nächsten Start von Scry, ohne Neustart von Windows, hebt die Sperre zu früh auf. Folge: Die Version wird vor dem Neustart noch einmal angeboten. Harmlos, aber auf Windows mit Schnellstart und Ruhezustand mitzumessen (bekannt ist: `GetTickCount64` zählt die Zeit im Ruhezustand mit).

## Was für 8.5 fehlt

Nichts; der Nachtrag ist mit 8.8 bestanden. Empfohlen:

1. P7v6-N1 beheben und den Test mit einer 304-Antwort ergänzen. Dafür lernt der Fake-Server, das ETag zu beachten, oder der Test setzt 304 explizit.
2. `publish()` vor `notify` in `Updater::new`.
3. Die Reviewer-Tests übernehmen.

## Prüfläufe

Linux-Container, kein Windows, kein Zugang zu GitHub.

| Prüfung | Ergebnis |
|---|---|
| `cargo fmt --all -- --check` | grün |
| `cargo clippy -p scry-update --all-targets -- -D warnings` | grün |
| `cargo clippy -p scry-update --all-targets --target x86_64-pc-windows-gnu -- -D warnings` | grün (übersetzt `win.rs` mit `GetTickCount64`) |
| `cargo test -p scry-update` | grün: 50 Unit-Tests und 7 übernommene Reviewer-Tests |
| `ui/`: `npx vitest run src/settings src/review` | grün: 35 Dateien, 287 Tests |
| `ui/`: `npm run check` | grün: 4527 Dateien, 0 Fehler, 0 Warnungen |
| Reviewer-Tests `review-tests/phase-7-attempt-6.rs` (vorübergehend an `crates/update/src/updater/tests.rs` angehängt, danach zurückgesetzt) | 4 Tests: 3 grün (3010 mit 60 s Abweichung der Startzeit und 304; unbekannte Startzeit; vorzeitige Prüfung während der Wartezeit nach einem Fehlschlag), 1 rot als Beleg für P7v6-N1 |

Die App-Crate habe ich nicht gebaut; der Commit ändert sie nicht.

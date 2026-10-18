# Review Phase 2 – Nachtrag (Versuch 17): Fenster auf dem Bildschirm

**Note: 8.5 / 10** — BESTANDEN (Schwelle 8.5, knapp)

Geprüfter Stand: Branch `launcher-fit`, Commit `3a2c367`, ein Commit auf `main` (`5719511`).
Gegenstand ist `git diff main...launcher-fit`:

- `crates/win/src/monitor.rs`: `of_window` (`MonitorFromWindow`) und die reine Funktion `fit`
  mit Test;
- `app/src/launcher.rs`, `app/src/state.rs`, `app/src/lib.rs`: `show` merkt sich die Oberkante
  (`AppState::launcher_top`), `resize` begrenzt auf den Arbeitsbereich und verschiebt das Fenster,
  `available_height`; `app/src/commands.rs`: `launcher_resize` gibt die verfügbare Höhe zurück;
- `ui/src/launcher/Launcher.svelte`: `listMax`, `chrome`, `.problems` mit Grenze; Test in
  `ui/src/launcher/Launcher.test.ts`; `ui/src/lib/ipc.ts`;
- `ui/src/settings/labels.ts`, `crates/core/src/engine.rs` (Doc-Kommentar);
- übernommene Reviewer-Tests `ui/src/review/phase-2-attempt-16.test.ts` (M1-Test angepasst),
  `crates/core/tests/review_phase2_v15.rs`, `crates/integrations/tests/review_phase5_v9.rs`;
- `docs/launcher.md`, `CHANGELOG.md`.

Vorheriger Bericht: [phase-2-attempt-16.md](phase-2-attempt-16.md) (Note 8.7, bestanden,
geprüft `a557f2a`).

Anlass: P2v16-M1 (das Fenster ist nicht gegen den Bildschirm begrenzt), P2v16-N1 bis N3 und
P2v15-N1. Ursprüngliche Beschwerde: Die Vorschau einer Obsidian-Notiz ließ das aufgeklappte
Fenster aus dem Bildschirm ragen.

## Zusammenfassung

**Die Beschwerde ist für die Suchansicht behoben, auch bei wenig Platz.** In headless Edge
gemessen (Tabelle unten): Meldet das Backend 693 px (Full HD bei 150 %), wird die Liste mit
Vorschau bei 12 Zeilen auf 575 px gekürzt, bei 20 Zeilen ebenso; das Fenster ist dann 694 px
hoch. Bei 1 040 px (Full HD, 100 %) und 20 Zeilen sind es 922 px Liste und 1 041 px Fenster.
Mit dem Standard (8 Zeilen) ändert sich nichts (547 px). Der Fehlerbereich ist 156 px hoch und
scrollt (Inhalt 215). Das Backend begrenzt das Fenster auf den Arbeitsbereich und schiebt es nach
oben (`fit`, mit Tests des Autors und drei Gegenproben dieses Reviews).

**Die Rückkopplung schwingt nicht.** `available` ist je Monitor fest. `chrome` (alles außer
`.body`) hängt nicht von `--list-max` ab. Nach einer Runde ist der Zustand stabil; der
Reviewer-Test belegt das mit einer zweiten Messung ohne Änderung.

Offen:

- **Mittel:** Die Antwortansicht der KI kennt die verfügbare Höhe nicht (M1). Gemessen: Bei
  12 Zeilen und 693 px ist sie 786 px hoch, bei 20 Zeilen und 1 040 px 1 202 px. Das Backend
  kappt das Fenster; Rückfragefeld und Fußzeile liegen unter der Fensterkante.
- **Niedrig:**
  - Ein Wechsel des Monitors beim Anzeigen begrenzt das Fenster nicht, und die Oberfläche behält
    die Höhe des alten Monitors, solange der Inhalt gleich hoch bleibt (N1, abgeleitet).
  - Kleinigkeiten (N2): 1 px zu hoch, Reihenfolge von Position und Größe, die Oberkante nach
    erneutem Anzeigen, Doku- und Testlücken.

## Prüfungen

| Prüfung | Ergebnis |
|---|---|
| `cargo fmt --all -- --check` | sauber |
| `cargo clippy --workspace --all-targets -- -D warnings` | sauber, 0 Warnungen |
| `cargo test --workspace` | 983 bestanden, 0 fehlgeschlagen, 12 ignoriert (70 Suiten). Kein wiremock-Ausfall in diesem Lauf. |
| `npm run check` (in `ui/`) | 0 Fehler, 0 Warnungen (4519 Dateien) |
| `npm test` (in `ui/`) | 39 Dateien, 322 Tests bestanden |
| `review-tests/phase-2-attempt-17.test.ts` (vorübergehend als `ui/src/review/phase-2-attempt-17.test.ts`) | 3 Gegenproben bestanden, 2 `befund_`-Tests schlagen wie erwartet fehl (M1, N1); `svelte-check` mit der Kopie 0 Fehler; danach entfernt |
| `review-tests/phase-2-attempt-17.rs` (vorübergehend als `crates/win/tests/review_phase2_v17.rs`) | 3 Gegenproben zu `fit` bestanden, `rustfmt --check` sauber; danach entfernt |
| `review-tests/phase-2-attempt-17-layout.sh` (kopiert `-17-layout.ts` und `-16-layout.html` vorübergehend nach `ui/preview/`) | 12 Szenarien in headless Edge gemessen (Tabelle unten); Kopien entfernt, Vite-Server beendet (Port 5174 danach frei, geprüft) |

Die echte App wurde nicht gestartet. Die Layout-Messung lief in headless Edge mit frischem
Temp-Profil, nur gegen `127.0.0.1:5174`. Der Chrome-Browser des Nutzers wurde nicht benutzt.

Beim ersten Lauf blieb der Vite-Server liegen: Die Aufräumfunktion suchte in `netstat` nach
„LISTENING“, das deutsche Windows schreibt „ABHÖREN“. Der Server wurde von Hand beendet, das
Skript sucht jetzt sprachunabhängig.

## Kriterien

| Kriterium | Gewicht | Note | Begründung |
|---|---|---|---|
| Korrektheit & Robustheit | 30 % | 8.5 | `fit` ist richtig, auch bei Taskleiste oben, negativen Koordinaten und unsinnigen Höhen (Gegenproben). Die Umrechnung ist schlüssig: `available` und `resize` nutzen dieselbe Skalierung des Monitors des Fensters. Monitor unbekannt: Kappung auf 900, `available` 0, die Liste bleibt bei `visible_results`. Die Rückkopplung schwingt nicht. Gekürzt wird nur die Suchansicht; die Antwortansicht der KI ragt bei hohem `visible_results` über die Fensterkante (M1). Ein Monitorwechsel mit gleich hohem Inhalt bleibt unbegrenzt (N1). |
| Feature-Vollständigkeit | 20 % | 8.5 | Fenster begrenzt, Verschieben nach oben und zurück, kürzere Liste und Vorschau, Fehlerbereich mit Grenze, Hilfetexte. Die KI-Ansicht fehlt (M1). |
| Sicherheit | 15 % | 9.5 | Ein neuer `unsafe`-Block mit `SAFETY`-Kommentar; `MonitorFromWindow` verträgt einen veralteten Handle. Keine neuen Rechte, Eingaben oder Netzwerkwege. |
| Testqualität & Abdeckung | 15 % | 8.0 | `fit` hat einen guten Unit-Test. Der Oberflächentest prüft die Verdrahtung, aber mit `chrome = 0`. Ohne Test sind der Abzug von `chrome`, die Untergrenze von 60 px, die KI-Ansicht und das Anzeigen; die Gegenproben dieses Reviews decken die ersten beiden. Der angepasste M1-Test aus Versuch 16 prüft den Quelltext auf `available - chrome`. Das ist zulässig (die ursprüngliche Fassung erlaubte diesen Weg), aber an Variablennamen gebunden. Die Reviewer-Tests aus Versuch 15, 16 und P5v9 sind übernommen und grün. |
| Codequalität & Architektur | 10 % | 8.5 | Klein und klar. Die Rechnung liegt als reine Funktion in `scry-win`, die App ist Klebstoff. `chrome` wird aus dem DOM gemessen statt nachgerechnet. Schwächen: Position und Größe werden getrennt gesetzt (N2), und `launcher_top` hängt von der Höhe beim Anzeigen ab (N2). |
| Dokumentation | 10 % | 8.0 | `docs/launcher.md`, `CHANGELOG.md` und die Hilfe beschreiben das Verhalten. Es fehlen: die KI-Ansicht, `docs/configuration.md:79` (weiter „Rows without scrolling.“) und der Umbruch in `docs/launcher.md:233` (125 Zeichen). „back when it shrinks“ gilt nur bis zum nächsten Anzeigen (N2). |

**Gewichtete Rechnung:** 0.30 × 8.5 + 0.20 × 8.5 + 0.15 × 9.5 + 0.15 × 8.0 + 0.10 × 8.5 +
0.10 × 8.0 = 2.55 + 1.70 + 1.425 + 1.20 + 0.85 + 0.80 = **8.525**, gerundet **8.5**.

## Layout-Messung (headless Edge)

Gemessen wird `main.launcher`. Die Seite stellt `launcher_resize` nach und antwortet mit `avail`,
der Höhe, die das Backend meldet. Viewport 2400 px, Statuszeile an, Vorschau eine Notiz mit
200 Abschnitten (11 872 px Inhalt), wo nicht anders angegeben. „Liste“ ist die Höhe von
`.results`, also der Wert von `--list-max`.

| Szenario | avail | Fenster (Inhalt) | Liste | Sonst |
|---|---|---|---|---|
| 8 Zeilen, 1 Ergebnis | 0 (unbekannt) | 547 | 428 | wie Versuch 16 |
| 8 Zeilen, 1 Ergebnis | 693 | 547 | 428 | Standard passt, nichts gekürzt |
| 12 Zeilen, 1 Ergebnis | 693 | **694** | 575 | gekürzt (statt 636) |
| 20 Zeilen, 20 Ergebnisse, ohne Vorschau | 693 | **694** | 575 | gekürzt (statt 1 052) |
| 20 Zeilen, 20 Ergebnisse | 1 040 | **1 041** | 922 | gekürzt |
| schmal, 12 Zeilen, `Ctrl+I`, 12 gescheiterte Quellen, Hinweis | 693 | **694** | 391 | Fehlerbereich 156 (Inhalt 215, scrollt); Fußzeile Inhalt 85 bei 33 sichtbar (schon vorher) |
| 12 Zeilen, Rückfrage offen | 693 | 734 * | 575 * | Rückfrage 40 |
| 12 Zeilen, Aktionspanel offen | 693 | 694 | 575 | Panel 123, absolut |
| 8 Zeilen, alles an (Fehler, Hinweis, Rückfrage) | 400 | 597 * | 254 * | Rest 342; die Untergrenze 60 greift erst danach |
| KI-Antwort, 8 Zeilen | 693 | 578 | – | `.log` 456; passt |
| KI-Antwort, 12 Zeilen | 693 | **786** | – | `.log` 664, Rückfrage ab 713, Fußzeile ab 751: **über der Kante** |
| KI-Antwort, 20 Zeilen | 1 040 | **1 202** | – | `.log` 1 080, Rückfrage ab 1 129: **über der Kante** |

\* Zwischenstand. Headless Edge rendert nach einigen Änderungen keine Frames mehr, also melden
weder der `ResizeObserver` des Launchers noch ein zweiter, unabhängiger Beobachter die letzte
Änderung. Beide Beobachter zeigen dieselbe Folge, es ist also eine Grenze der Messung, nicht des
Codes. Ausgerechnet aus `chrome` = 158 (Rückfrage) und 342 (alles an) kommt das Fenster auf
694 und 403 px. Das bestätigt der Reviewer-Test „die Liste bekommt den Platz ohne den Rest“ mit
festen Höhen.

Bewertung:

- **Suchansicht:** Mit bekannter Höhe ist das Fenster in jedem Szenario `avail + 1` hoch, das
  ist der Rand von `.body` (N2). Die Folge der Größen (zum Beispiel 84 → 728 → 694) läuft in einem
  Schritt aus: Die erste Runde rechnet mit dem `chrome` ohne Liste, die zweite stimmt.
- **Antwortansicht der KI:** begrenzt nur über `visible_results` (M1).
- **Aktionspanel:** absolut positioniert und höchstens 70 % des Launchers. Auf einer gekürzten
  Liste bleibt es im Fenster.
- **Rückfrage bei wenig Platz:** Sie zählt zu `chrome`, die Liste wird um 40 px kürzer.

## Status der offenen Punkte von Phase 2

| Befund | Status |
|---|---|
| P2v16-M1 (Fenster nicht gegen den Bildschirm begrenzt) | **weitgehend behoben.** `resize` begrenzt auf den Arbeitsbereich und schiebt nach oben (`app/src/launcher.rs:168-194`, `crates/win/src/monitor.rs:157-162`). Die Suchansicht kürzt Liste und Vorschau (gemessen). `MAX_HEIGHT` gilt nur noch ohne bekannten Monitor. Offen: KI-Ansicht (P2v17-M1), Monitorwechsel beim Anzeigen (P2v17-N1). |
| P2v16-N1 („> Verlauf leeren“) | **behoben**, `ui/src/settings/labels.ts:36` |
| P2v16-N2 (Fehlerbereich ohne Grenze) | **behoben**, `Launcher.svelte:807-810`, gemessen 156 px, scrollt. Die umbrechende Fußzeile mit vielen Fehlerknöpfen bleibt (schon vorher so). |
| P2v16-N3 (Kleinigkeiten) | **teilweise.** Die Hilfe zu *Sichtbare Ergebnisse* ist ergänzt. Unverändert sind `docs/configuration.md:79` und der nicht umbrochene Absatz in `docs/launcher.md:233`. Die Reviewer-Tests aus Versuch 16 sind übernommen; eigene Tests des Autors zum leeren Launcher fehlen weiter. |
| P2v15-N1 (Doc-Kommentar von `rank_batch`) | **behoben**, `crates/core/src/engine.rs:1130` |
| P2v15-N2 (eigene Tests zu Nur-Lesen, Enter, Panik) | **weitgehend behoben.** Die Reviewer-Tests laufen als `crates/core/tests/review_phase2_v15.rs` (5 Gegenproben, grün). Eigene Tests des Autors gibt es nicht. |
| P2v14-N3, P2v13-N4 (Rückfrage folgt `selected`), P2v12-N2 | **offen**, unverändert |
| aus Versuch 11, 9 und 7 | **offen**, unverändert (nicht Gegenstand) |

Nebenbei: Die Reviewer-Tests aus P5v9 laufen jetzt als
`crates/integrations/tests/review_phase5_v9.rs` (4 Gegenproben, grün).

## Geprüfte Fragen ohne Befund

- **Wettlauf `available_height` und `resize`:** Es gibt keinen. `launcher_resize` ist ein
  synchrones Kommando und läuft im Hauptfaden. `run_on_main_thread` führt dort sofort aus
  (`tauri-runtime-wry` 2.11.4, `send_user_message`). Beide Werte gelten demselben Monitor. Bleibt
  der veraltete Wert nach einem Monitorwechsel, siehe N1.
- **DPI:** `available_height` teilt den Arbeitsbereich durch die Skalierung des Monitors, auf dem
  das Fenster liegt. `resize` rechnet mit derselben Skalierung hin und zurück, Tauri setzt
  `LogicalSize` mit der Skalierung des Fensters. Für einen Prozess mit Per-Monitor-v2 sind beide
  gleich. Die Rundung (zum Beispiel 694 × 1.5 = 1 041) wird von `fit` auf 1 040 gekappt.
- **`outer_position` und platzierte Oberkante:** Die Oberkante aus `show` hat Vorrang. Die
  aktuelle Position dient nur als Ersatz und für `x`. Das Fenster ist ohne Rahmen
  (`decorations: false`), äußere und innere Position sind gleich. Im echten Fenster nicht
  gemessen.
- **Monitor unbekannt:** `MonitorFromWindow` mit `MONITOR_DEFAULTTONEAREST` gibt immer einen
  Monitor; scheitert `GetMonitorInfoW`, kappt `resize` auf 900. Die Oberfläche bekommt 0 und
  behält den letzten bekannten Wert oder `visible_results`.
- **`fit` an den Rändern:** Taskleiste oben, Monitor über dem Hauptmonitor, genau volle Höhe,
  `i32::MAX`, negative Höhe, Arbeitsbereich ohne Höhe: kein Überlauf, keine Panik
  (Gegenproben).

## Neue Befunde

### P2v17-M1 (Mittel): Die Antwortansicht der KI richtet sich nicht nach der verfügbaren Höhe

`ui/src/launcher/Launcher.svelte:561-564` gibt `AnswerView` nur `rows={ui?.visible_results}`.
`ui/src/launcher/AnswerView.svelte:170` begrenzt `.log` auf `rows × 52 + 40`. In der
Antwortansicht gibt es kein `.body`; `listMax` wirkt dort nicht, `available` wird nicht genutzt.

Gemessen (headless Edge):

- 12 Zeilen, 693 px verfügbar (Full HD, 150 %): Die Ansicht ist 786 px hoch. Rückfragefeld (ab
  713) und Fußzeile (ab 751) liegen unter der Kante.
- 20 Zeilen, 1 040 px (Full HD, 100 %): 1 202 px, das Rückfragefeld liegt ab 1 129.

Das Backend kappt das Fenster auf den Arbeitsbereich. Das Fenster bleibt also auf dem
Bildschirm, aber das Feld für die Rückfrage, das den Fokus hat, und die Knöpfe der Fußzeile sind
abgeschnitten (`overflow: hidden` an `.launcher` und `body`). Vor der Änderung ragte die Ansicht
aus dem Bildschirm; die Wirkung ist dieselbe. Mit dem Standard (8 Zeilen) passt sie auf den
üblichen Bildschirmen (578 px).

Vorschlag: Die Grenze des Logs wie `listMax` bilden, `min(rows × 52 + 40, available − Rest der
Ansicht)`. Dazu `available` an `AnswerView` geben und den Rest dort messen. Beleg: `befund_M1`
in `review-tests/phase-2-attempt-17.test.ts` und die Messung.

### P2v17-N1 (Niedrig): Ein Monitorwechsel beim Anzeigen bleibt unbegrenzt

Abgeleitet, nicht im echten Fenster gemessen.

`app/src/launcher.rs:86-101`: `show` setzt die bisherige Höhe und platziert mit `place`. `fit`
ruft es nicht auf. War das Fenster auf einem Monitor mit großem Arbeitsbereich höher als der
ganze Arbeitsbereich des neuen Monitors, reicht es dort über die Unterkante.

Beispiel: externer Monitor 1440p bei 100 % (1 400 px), Laptop Full HD bei 150 % (693 px),
`visible_results` 12, Fenster etwa 754 px. `place` setzt es an den oberen Rand, unten ragen etwa
60 px heraus.

Die Oberfläche fragt beim Anzeigen nicht neu (`Launcher.svelte:484-506`). `available` ändert
sich nur, wenn der `ResizeObserver` meldet (`:533`). Bleibt der Inhalt gleich hoch (dieselben
Ergebnisse, die Liste schon auf `visible_results` gekappt), bleiben beide Werte die des alten
Monitors. Das endet erst, wenn sich die Höhe ändert. Ein Wechsel von Auflösung, Skalierung oder
Taskleiste bei offenem Launcher wirkt genauso.

Vorschlag: In `show` die Höhe mit `fit` gegen den neuen Monitor begrenzen und die Oberfläche bei
`launcher-shown` die verfügbare Höhe neu holen lassen (`api.resize` mit der aktuellen Höhe). Beleg
für den Teil in der Oberfläche: `befund_N1`.

### P2v17-N2 (Niedrig): Kleinigkeiten

- **1 px zu hoch:** `chrome` ist `root − .body` (`Launcher.svelte:529`). `.body` hat aber
  `border-top: 1px` (`:904-907`), der zu `--list-max` dazukommt. Mit bekannter Höhe ist das
  Fenster deshalb `available + 1` (gemessen 694/693, 1 041/1 040). `fit` kappt, der untere Rand
  des Launchers fehlt (etwa 1 physisches Pixel).
- **Position vor Größe** (`app/src/launcher.rs:188-193`): Beim Schrumpfen rückt das Fenster
  zuerst nach unten und hat noch die alte Höhe. Für einen Schritt reicht es über den
  Arbeitsbereich; beim Wachsen ist die Reihenfolge richtig. Ein `SetWindowPos` mit beidem oder
  „schrumpfen, dann verschieben“ vermeidet das.
- **Oberkante nach erneutem Anzeigen** (`app/src/launcher.rs:97-101`): `launcher_top` ist das
  Ergebnis von `place` mit der Höhe beim Anzeigen. War das Fenster hoch, liegt es danach weiter
  oben (zum Beispiel 140 statt 208) und kehrt beim Schrumpfen nicht auf die Fünftel-Linie
  zurück. `docs/launcher.md:231` („back when it shrinks“) gilt nur bis zum nächsten Anzeigen.
  Vorschlag: `launcher_top` als die Fünftel-Linie merken (`place` mit Höhe 0); `fit` erledigt
  den Rest.
- **Doku:** Die KI-Ansicht fehlt in `docs/launcher.md:230-233`. Aus P2v16-N3 offen:
  `docs/configuration.md:79`, der Umbruch in `docs/launcher.md:233`.
- **Tests:** Der Test des Autors (`Launcher.test.ts:150-184`) misst mit `chrome = 0`. Abzug und
  Untergrenze haben keinen Test des Autors; die Gegenproben dieses Reviews decken sie. Der
  angepasste M1-Test (`ui/src/review/phase-2-attempt-16.test.ts:139-153`) ist eine Prüfung des
  Quelltexts auf `available - chrome`, gebunden an Variablennamen.

## Was gut ist

- Die Rechnung steht als reine, getestete Funktion in `scry-win`. Die App liest nur Monitor und
  Position und setzt das Ergebnis.
- `chrome` wird gemessen statt nachgerechnet. Statuszeile, Hinweis, Fehlerbereich und Rückfrage
  zählen von selbst mit, auch künftige Leisten.
- Das Fenster wandert nur so weit nach oben wie nötig und mit dem Inhalt zurück. Mit dem Standard
  bleibt alles wie bisher (gemessen).
- Die offenen Reviewer-Tests aus Versuch 15, 16 und P5v9 sind übernommen. Die Anpassung des
  M1-Tests ist offen kommentiert.

## Was für 8.5 fehlt

Nichts; bestanden, knapp. Vor dem Merge empfohlen: M1, also die Grenze der Antwortansicht aus
der verfügbaren Höhe bilden, wie bei der Liste. Danach N1 (`fit` in `show`, neue Frage bei
`launcher-shown`) und aus N2 den Rand von `.body` sowie die Doku.

## Reviewer-Tests

- `review-tests/phase-2-attempt-17.test.ts` (nach `ui/src/review/phase-2-attempt-17.test.ts`):
  3 Gegenproben (ohne bekannte Höhe nur `visible_results`, Abzug des Rests ohne Schwingen,
  Untergrenze 60 px) und 2 `befund_`-Tests (M1, N1).
- `review-tests/phase-2-attempt-17.rs` (nach `crates/win/tests/review_phase2_v17.rs`):
  3 Gegenproben zu `fit`.
- `review-tests/phase-2-attempt-17-layout.sh` mit `-17-layout.ts` (nach
  `ui/preview/launcher-layout.ts`, dazu `-16-layout.html`): Layout-Messung in headless Edge mit
  begrenzter Höhe, Antwortansicht und Rückfrage. Aufruf aus dem Repository:
  `bash review-tests/phase-2-attempt-17-layout.sh`.

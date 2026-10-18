# Review Phase 2 – Nachtrag (Versuch 16): Zuletzt verwendet aus, Vorschauhöhe

**Note: 8.7 / 10** — BESTANDEN (Schwelle 8.5)

Geprüfter Stand: Branch `recent-toggle-preview`, Commit `a557f2a`, ein Commit auf `main`
(`dede743`). Gegenstand ist `git diff main...recent-toggle-preview`:

- `Search.recent` in `crates/config/src/model.rs` und `schema/scry.schema.json`;
- `EngineConfig.recent` und der Zweig der leeren Eingabe in `crates/core/src/engine.rs`, Test
  `recent_results_can_be_switched_off` in `crates/core/tests/engine.rs`;
- die gemeinsame Höhengrenze `--list-max` in `ui/src/launcher/Launcher.svelte` und
  `ui/src/launcher/Preview.svelte`, Test in `ui/src/launcher/Launcher.test.ts`;
- Beschriftung und Hilfe in `ui/src/settings/labels.ts`;
- `docs/configuration.md`, `docs/launcher.md`, `CHANGELOG.md`.

Vorheriger Bericht: [phase-2-attempt-15.md](phase-2-attempt-15.md) (Note 8.8, bestanden,
geprüft `c7d3332`).

Anlass (Auftraggeber, wörtlich): „es gibt keine option um zuletzt wervendet zu deaktivieren.
Ebenso wird der info teil, der rechts bei manchen einträgen angezeigt wird, nicht gecapped wenn
der content die maximale brahöhe üverschreitet. Obsidian notes sind dadurch beispielsweise immer
so lang, das das nach unten geklappte feld aus dem bildschirm heraus ragt.“

## Zusammenfassung

**Beide Wünsche sind erfüllt.**

- *Zuletzt verwendet anzeigen* steht im Einstellungsfenster, Abschnitt *Suche*, als Schalter
  (Standard an). Das Feld wirkt: Bei leerer Eingabe und `recent = false` schickt die Engine ein
  leeres, fertiges Update, ohne Provider zu fragen (`engine.rs:823-840`). Der Launcher zeigt dann
  nur das Suchfeld, ohne Liste, ohne „Keine Treffer“ und ohne Fußzeile (Gegenprobe). Die
  Launcher-Zeilen sind unverändert.
- Die Vorschau ist nicht mehr höher als die Liste. In headless Edge gemessen (siehe unten): Eine
  Obsidian-Notiz mit 200 Abschnitten (Inhalt 11 872 px hoch) macht die Vorschau genau 428 px hoch
  (`8 × 52 + 12`), sie scrollt innen. Das Fenster bleibt bei 547 px, so hoch wie mit
  20 Ergebnissen ohne Vorschau. Das gilt breit (976 px), schmal mit `Ctrl+I` (736 px, die
  Vorschau steht auch dort neben der Liste) und bei offenem Aktionspanel.

**Die Einstellung wirkt sofort.** `reload::apply` ruft `engine.set_config(EngineConfig::from(…))`
(`app/src/reload.rs:95`), und jedes Anzeigen des Launchers sucht neu (`Launcher.svelte:489`).
Der Test des Autors schaltet über `set_config` aus und wieder an. Der Verlauf für die Rangfolge
bleibt, wie Hilfe und Doku sagen.

Offen:

- **Mittel:** Das Fenster ist nur über `visible_results` begrenzt, nicht gegen den Bildschirm
  (M1). `MAX_HEIGHT` (900) ist kleiner als die größte erlaubte Liste, und `resize` kennt den
  Arbeitsbereich des Monitors nicht. Mit dem Standard passt es auf üblichen Bildschirmen; mit
  hohem `visible_results`, bei 150 % Skalierung auf Full HD oder mit zusätzlichen Leisten ragt
  das Fenster weiter aus dem Bildschirm.
- **Niedrig:** Die deutsche Hilfe nennt „> Verlauf leeren“, der Befehl heißt „Verlauf löschen“
  (N1). Der Fehlerbereich (`Ctrl+I` bei gescheiterten Quellen) hat keine Grenze (N2).
  Kleinigkeiten (N3).

## Prüfungen

| Prüfung | Ergebnis |
|---|---|
| `cargo fmt --all -- --check` | sauber |
| `cargo clippy --workspace --all-targets -- -D warnings` | sauber, 0 Warnungen |
| `cargo test --workspace` | 972 bestanden, 0 fehlgeschlagen, 12 ignoriert (68 Suiten). Kein wiremock-Ausfall in diesem Lauf. |
| `npm run check` (in `ui/`) | 0 Fehler, 0 Warnungen (4518 Dateien) |
| `npm test` (in `ui/`) | 38 Dateien, 314 Tests bestanden |
| `review-tests/phase-2-attempt-16.test.ts` (vorübergehend als `ui/src/review/phase-2-attempt-16.test.ts`) | 4 Gegenproben bestanden, 3 `befund_`-Tests schlagen wie erwartet fehl (M1, N1, N2); danach entfernt |
| `review-tests/phase-2-attempt-16-layout.sh` (kopiert `-layout.ts`/`.html` vorübergehend nach `ui/preview/`) | 10 Szenarien in headless Edge gemessen (Tabelle unten); Kopien danach entfernt |
| `review-tests/phase-2-attempt-15.rs` (vorübergehend als `crates/core/tests/review_phase2_v15.rs`) | 5 Gegenproben weiter grün; danach entfernt |

Die echte App wurde nicht gestartet. Die Layout-Messung lief in headless Edge mit frischem
Temp-Profil, nur gegen `127.0.0.1:5174` (Vite mit `preview/vite.preview.config.ts`, IPC über
`@tauri-apps/api/mocks`). Der Chrome-Browser des Nutzers wurde nicht benutzt.

## Kriterien

| Kriterium | Gewicht | Note | Begründung |
|---|---|---|---|
| Korrektheit & Robustheit | 30 % | 8.5 | Beide Änderungen wirken, gemessen und getestet. Die Vorschau sprengt die Höhe in keinem gemessenen Szenario. Das Fenster selbst ist aber nicht gegen den Bildschirm begrenzt, und `MAX_HEIGHT` passt nicht zur größten Liste (M1). Der Fehlerbereich wächst ohne Grenze (N2). |
| Feature-Vollständigkeit | 20 % | 9.0 | Schalter im Einstellungsfenster, wirksam, sofort; Launcher-Zeilen schlank. Die Vorschau ist auf die Listenhöhe begrenzt und scrollt. |
| Sicherheit | 15 % | 9.5 | Nichts Neues an Rechten, Eingaben oder Netzwerk. Die Vorschau bleibt über `renderMarkdown` bereinigt. Ausgeschaltet fragt die leere Eingabe keinen Provider. |
| Testqualität & Abdeckung | 15 % | 8.0 | Der Engine-Test prüft aus, Verlauf bleibt, wieder an. Der Oberflächentest prüft nur Stil und CSS-Text; das ist bei jsdom vertretbar, belegt aber die Höhe nicht. Für den leeren Launcher bei ausgeschaltetem Verlauf und für eine Änderung von `visible_results` gibt es keinen Test des Autors. |
| Codequalität & Architektur | 10 % | 9.0 | Klein und klar. Eine Variable `--list-max` für Liste und Vorschau statt zweier Rechnungen; die Fachlogik liegt in der Engine. |
| Dokumentation | 10 % | 8.5 | `configuration.md`, `launcher.md`, `CHANGELOG.md` und Hilfe sind ergänzt. Die deutsche Hilfe nennt einen Befehl, den es so nicht gibt (N1). Die Hilfe zu *Sichtbare Ergebnisse* sagt nicht, dass die Zahl jetzt auch die Vorschau begrenzt (N3). |

**Gewichtete Rechnung:** 0.30 × 8.5 + 0.20 × 9.0 + 0.15 × 9.5 + 0.15 × 8.0 + 0.10 × 9.0 +
0.10 × 8.5 = 2.55 + 1.80 + 1.425 + 1.20 + 0.90 + 0.85 = **8.725**, gerundet **8.7**.

## Layout-Messung (headless Edge)

Gemessen wird `main.launcher` (das, was der `ResizeObserver` an `api.resize` schickt; „Fenster“
ist der letzte Wert von `launcher_resize`). Viewport 2400 px hoch, damit nichts von außen
begrenzt. Vorschau: Markdown mit `lines` Abschnitten; Statuszeile an.

| Szenario | Fenster | Liste | Vorschau (sichtbar / Inhalt) | Sonst |
|---|---|---|---|---|
| breit, 8 Zeilen, 1 Ergebnis, 200 Abschnitte | 547 | 428 | 428 / 11 872 | – |
| breit, 8 Zeilen, 20 Ergebnisse, 200 Abschnitte | 547 | 428 (Inhalt 1 072) | 428 / 11 872 | – |
| breit, 8 Zeilen, 1 Ergebnis, 2 Abschnitte | 272 | 152 | 152 / 152 | kurze Vorschau, nicht gestreckt |
| schmal, `Ctrl+I`, 1 Ergebnis, 200 Abschnitte | 547 | 428 | 428 / 15 272 | Vorschau neben der Liste |
| schmal, `Ctrl+I`, 12 gescheiterte Quellen | **763** | 428 | 428 / 15 272 | Fehlerbereich **216**, Fußzeile Inhalt 85 bei 33 sichtbar |
| wie vorher, mit Hinweis zum Tastenkürzel | **791** | 428 | 428 | Hinweis 28 |
| breit, Aktionspanel offen (Tab) | 547 | 428 | 428 | Panel 123, absolut, ändert die Höhe nicht |
| breit, **20 Zeilen**, 1 Ergebnis, 200 Abschnitte | **1 171** | 1 052 | 1 052 | über `MAX_HEIGHT` 900 |
| breit, 20 Zeilen, 20 Ergebnisse, ohne Vorschau | **1 171** | 1 052 | – | dasselbe ohne Vorschau |
| breit, 3 Zeilen, 1 Ergebnis, 200 Abschnitte | 287 | 168 | 168 / 11 872 | – |

Bewertung:

- **Die Vorschau ist begrenzt.** Sie ist in jedem Szenario genau so hoch wie die Grenze der
  Liste und scrollt innen. Das Grid hält die Zeile auf `max-height` beider Zellen.
- **Aktionspanel:** absolut positioniert (`ActionPanel.svelte:83-87`), keine Wirkung auf die
  Höhe.
- **Antwortansicht der KI:** `.log` hat eine eigene Grenze (`rows × 52 + 40`,
  `AnswerView.svelte:170`); Kopf, Rückfrage und Fußzeile sind fest. Nicht gemessen, aus dem Code.
- **Statuszeile, Hinweis, Rückfrage:** feste Höhen (26, 28, ~40 px), sie kommen zur Liste dazu.
- **Fehlerbereich mit `Ctrl+I`:** ohne Grenze (N2).
- **Gesamthöhe:** siehe M1.

## Status der offenen Punkte von Phase 2

| Befund | Status |
|---|---|
| P2v15-N1 (Doc-Kommentar von `rank_batch` über `sanitize`) | **offen**: unverändert, `engine.rs:1108` |
| P2v15-N2 (eigene Tests zu Nur-Lesen, Nachrücken von Enter, Panik) | **offen**. Die Reviewer-Tests aus Versuch 15 sind nicht nach `crates/core/tests/review_phase2_v15.rs` übernommen; sie laufen gegen `a557f2a` weiter grün (vorübergehend kopiert). |
| P2v14-N3 (Klick bei offenem Panel, Testname `P2v13_N2`, eigene Oberflächentests) | **offen**, unverändert |
| P2v13-N4 (Rückfrage folgt `selected` statt `itemId`), P2v12-N2 | **offen**, unverändert |
| aus Versuch 11, 9 und 7 | **offen**, unverändert (nicht Gegenstand dieser Änderung) |

## Neue Befunde

### P2v16-M1 (Mittel): Das Fenster ist nicht gegen den Bildschirm begrenzt

Die neue Grenze ist `visible_results` Zeilen. Die Gesamthöhe ist Suchfeld + Statuszeile +
Hinweis + Liste + Rückfrage/Fehlerbereich + Fußzeile. Nichts begrenzt sie auf den Platz unter
der oberen Kante des Fensters:

- `app/src/launcher.rs:20`: `MAX_HEIGHT = 900`. `visible_results` erlaubt 20 Zeilen
  (`crates/config/src/model.rs:192-194`); dann braucht der Inhalt 1 171 px (gemessen). Ab
  15 Zeilen (911 px) kappt `resize` das Fenster, die Fußzeile wird abgeschnitten
  (`overflow: hidden` an `.launcher`).
- `app/src/launcher.rs:155-165`: `resize` behält die obere Kante und kennt den Monitor nicht.
  `scry_win::monitor::place` (`crates/win/src/monitor.rs:147-152`) setzt die obere Kante beim
  Anzeigen auf ein Fünftel des Arbeitsbereichs, gerechnet mit der Höhe *vor* dem Wachsen.
  Abgeleitet, nicht im echten Fenster gemessen:
  - Full HD, 100 %, Arbeitsbereich 1 040: oben 208, Platz 832. Ab 14 Zeilen (859 px) ragt das
    Fenster heraus.
  - Full HD, 150 % (logisch etwa 688 hoch): oben etwa 138, Platz etwa 550. Der Standard
    (8 Zeilen, 547 px) passt knapp. Der Hinweis zum Tastenkürzel (+28), eine Rückfrage (+40)
    oder der Fehlerbereich (+216 bei 12 Quellen) schieben die Fußzeile aus dem Bildschirm.

Damit ist die Beschwerde („ragt aus dem Bildschirm heraus“) mit dem Standard behoben, aber nicht
grundsätzlich. Vorschlag: `resize` kappt auf den Arbeitsbereich unter der oberen Kante (oder
verschiebt das Fenster nach oben), und die Oberfläche bekommt die verfügbare Höhe, damit
`--list-max` zu `min(rows × 52 + 12, verfügbar − Rest)` wird; `MAX_HEIGHT` passend zur größten
Liste. Beleg: `befund_M1` in `review-tests/phase-2-attempt-16.test.ts` und die Messung.

### P2v16-N1 (Niedrig): Die deutsche Hilfe nennt einen Befehl, den es nicht gibt

`ui/src/settings/labels.ts:36`: „„> Verlauf leeren“ löscht ihn“. Der Befehl heißt „Verlauf
löschen“ (`app/src/builtin.rs:125`). Wer `> Verlauf leeren` tippt, findet ihn über „leeren“
nicht. Die englische Hilfe („> Clear history“) und `docs/configuration.md:94` stimmen. Beleg:
`befund_N1`.

### P2v16-N2 (Niedrig): Der Fehlerbereich hat keine Grenze

`ui/src/launcher/Launcher.svelte:649-658` und `:787-806`: `.problems` hat weder `max-height`
noch `overflow`. Gemessen: 12 gescheiterte Quellen machen ihn 216 px hoch, das Fenster mit
Vorschau 763 px statt 547. Ein Homelab außer Reichweite (unterwegs) erzeugt genau das. In
derselben Messung bricht die Fußzeile mit 12 Fehlerknöpfen um (Inhalt 85 px bei 33 sichtbar),
die Knöpfe werden abgeschnitten; das war schon vorher so. Beleg: `befund_N2`.

### P2v16-N3 (Niedrig): Kleinigkeiten

- Die Hilfe zu *Sichtbare Ergebnisse* („Zeilen ohne Scrollen.“, `labels.ts:25`;
  `docs/configuration.md:79`) sagt nicht, dass die Zahl jetzt auch die Vorschau begrenzt; das
  steht nur in `docs/launcher.md:227`.
- `docs/launcher.md:228` ist 112 Zeichen lang; der Absatz wurde nicht neu umbrochen.
- Tests des Autors fehlen für den leeren Launcher bei ausgeschaltetem Verlauf und für eine
  Änderung von `visible_results` (die Gegenproben im Reviewer-Test decken beides).
- Der Oberflächentest liest `Preview.svelte` als Text. Das ist bei jsdom vertretbar und
  kommentiert; eine echte Höhenmessung gibt es im Projekt nicht (die Layout-Seite dieses Reviews
  könnte sie werden).

## Was gut ist

- Die leere Eingabe fragt bei ausgeschaltetem Verlauf keinen Provider und schickt ein fertiges
  Update; die Oberfläche zeigt weder „Keine Treffer“ noch eine Fußzeile.
- Eine gemeinsame Grenze für Liste und Vorschau; eine kurze Vorschau wird nicht gestreckt
  (152 px bei kurzer Notiz).
- Das Feld ist ein Schalter im richtigen Abschnitt, mit Standard im Schema, ohne Spuren in den
  Launcher-Zeilen.
- `#[serde(deny_unknown_fields, default)]` an `Search`: Alte Dateien ohne `recent` laden.

## Was für 8.5 fehlt

Nichts; bestanden. Vor dem Merge empfohlen: N1 (ein Wort), N2 (`max-height` und `overflow-y`
für `.problems`). M1 bei der nächsten Arbeit am Fenster.

## Reviewer-Tests

- `review-tests/phase-2-attempt-16.test.ts` (nach `ui/src/review/phase-2-attempt-16.test.ts`):
  4 Gegenproben (Schema und Beschriftung, leerer Launcher, `--list-max` folgt `visible_results`
  und `config-changed`, Liste nutzt dieselbe Grenze), 3 `befund_`-Tests (M1, N1, N2).
- `review-tests/phase-2-attempt-16-layout.sh` mit `-layout.ts` und `-layout.html` (nach
  `ui/preview/launcher-layout.*`): Layout-Messung in headless Edge. Aufruf aus dem
  Repository: `bash review-tests/phase-2-attempt-16-layout.sh`.

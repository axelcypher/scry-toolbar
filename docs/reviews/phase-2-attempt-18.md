# Review Phase 2 – Nachtrag (Versuch 18): Fenster auf dem Bildschirm, KI-Antwort

**Note: 8.9 / 10** — BESTANDEN (Schwelle 8.5)

Geprüfter Stand: Branch `launcher-fit-2`, Commit `5692437`, ein Commit auf `main` (`3dbd53e`).
Gegenstand ist `git diff main...launcher-fit-2`:

- `ui/src/launcher/Launcher.svelte`: `measure()` misst den füllenden Teil (`[data-fill]`) ohne
  seine Ränder, `fillMax(base)`, `listMax` und `answerMax`; `onShown` ruft `measure()`;
- `ui/src/launcher/AnswerView.svelte`: Prop `maxHeight`, `data-fill` am `.log`;
- `app/src/launcher.rs`: `show` platziert auf der Fünftel-Linie und begrenzt mit `fit`;
  `launcher_top` ist diese Linie; `resize` setzt Position und Größe je nach Richtung;
- übernommene Reviewer-Tests `ui/src/review/phase-2-attempt-17.test.ts`,
  `crates/win/tests/review_phase2_v17.rs`; angepasstes Muster in
  `ui/src/review/phase-2-attempt-16.test.ts`;
- `docs/configuration.md`, `docs/launcher.md`, `CHANGELOG.md`.

Vorheriger Bericht: [phase-2-attempt-17.md](phase-2-attempt-17.md) (Note 8.5, bestanden,
geprüft `3a2c367`).

## Zusammenfassung

**Die Antwortansicht der KI bleibt jetzt im Fenster.** Gemessen in headless Edge (Tabelle
unten): Bei 12 Zeilen und 693 px verfügbar ist sie 692 px hoch (vorher 786). Das Rückfragefeld
endet bei 657, die Fußzeile bei 691. Bei 20 Zeilen und 1 040 px sind es 1 039 px (vorher 1 202).
Auch bei 400 und 300 px bleiben Rückfragefeld und Fußzeile sichtbar, das Log scrollt. Eine kurze
Antwort bleibt kurz (229 px). Ohne bekannte Höhe bleibt alles wie bisher (786 px).

**Ein Monitorwechsel beim Anzeigen ist abgedeckt.** `show` begrenzt die Höhe mit `fit` auf den
Arbeitsbereich des neuen Monitors, und die Oberfläche fragt beim Anzeigen neu. Gemessen: Von
1 400 auf 693 px wird die Liste auf 574 px gekürzt, das Fenster ist 693 px hoch. Von 693 auf
1 400 px wächst sie zurück auf `visible_results` (636 px, Fenster 755). Eine offene Antwort von
1 040 auf 693 px wird 692 px hoch.

**Die Kleinigkeiten aus N2 sind behoben.** Die Suchansicht ist mit bekannter Höhe genau
`available` hoch (693/693, 1 040/1 040). `resize` wächst erst nach oben und dann in der Höhe;
beim Schrumpfen ist es umgekehrt. `launcher_top` ist die Fünftel-Linie. Die Doku ist ergänzt.

Neu und klein:

- In der Antwortansicht wird der Rand von `.log` doppelt abgezogen. Sie ist deshalb 1 px
  kürzer als möglich (N1). Abgeschnitten wird nichts.
- Der Autor hat keine eigenen Tests geschrieben. Der übernommene M1-Test prüft nur, dass die
  alte Grenze nicht mehr gilt. Die Hilfe zu *Sichtbare Ergebnisse* nennt die KI-Antwort nicht.
  Eine Formel steht doppelt im Code (N2).

## Prüfungen

| Prüfung | Ergebnis |
|---|---|
| `cargo fmt --all -- --check` | sauber |
| `cargo clippy --workspace --all-targets -- -D warnings` | sauber, 0 Warnungen |
| `cargo test --workspace` | 986 bestanden, 0 fehlgeschlagen, 12 ignoriert (71 Suiten). Kein wiremock-Ausfall in diesem Lauf. |
| `npm run check` (in `ui/`) | 0 Fehler, 0 Warnungen (4520 Dateien) |
| `npm test` (in `ui/`) | 40 Dateien, 327 Tests bestanden |
| `review-tests/phase-2-attempt-18.test.ts` (vorübergehend als `ui/src/review/phase-2-attempt-18.test.ts`) | 8 Gegenproben bestanden; `svelte-check` mit der Kopie 0 Fehler (4521 Dateien); danach entfernt |
| `review-tests/phase-2-attempt-18.rs` (vorübergehend als `crates/win/tests/review_phase2_v18.rs`) | 4 Gegenproben zur Rechnung in `show` bestanden, `rustfmt --check` und `clippy -p scry-win` sauber; danach entfernt |
| `review-tests/phase-2-attempt-18-layout.sh` (kopiert `-18-layout.ts` und `-16-layout.html` vorübergehend nach `ui/preview/`) | 14 Szenarien in headless Edge gemessen (Tabelle unten); Kopien entfernt, Vite-Server beendet (Port 5174 danach ohne lauschenden Prozess, nur `WARTEND`-Verbindungen; geprüft) |

Die echte App wurde nicht gestartet. Die Layout-Messung lief in headless Edge mit frischem
Temp-Profil, nur gegen `127.0.0.1:5174`. Der Chrome-Browser des Nutzers wurde nicht benutzt.

## Kriterien

| Kriterium | Gewicht | Note | Begründung |
|---|---|---|---|
| Korrektheit & Robustheit | 30 % | 9.0 | M1 ist behoben, gemessen bei 693, 1 040, 400 und 300 px. N1 ist behoben: `show` begrenzt (Gegenproben), die Oberfläche fragt beim Anzeigen (gemessen, kleiner und größer). Die Suchansicht ist auf den Pixel genau, `resize` reicht in keiner Reihenfolge über die Unterkante. Der Wechsel zwischen Suche und Antwort misst den Rest neu; nach einem Bild stimmt er, ohne Schwingen. Fehlt `[data-fill]` (leerer Launcher), ist der Rest die ganze Höhe, ohne Fehler. Abzüge: Die Antwortansicht ist 1 px zu kurz (N1). Gemischte Skalierung beim Anzeigen ist nur abgeleitet (siehe unten). |
| Feature-Vollständigkeit | 20 % | 9.0 | Alles, was Versuch 17 offen ließ, ist umgesetzt: KI-Antwort, Anzeigen auf einem anderen Monitor, Rand, Reihenfolge, Oberkante, Doku. |
| Sicherheit | 15 % | 9.5 | Keine neuen Rechte, Eingaben, Netzwerkwege oder `unsafe`-Blöcke. |
| Testqualität & Abdeckung | 15 % | 8.0 | Die Reviewer-Tests aus Versuch 17 sind unverändert übernommen (nur Kopf und Präfix) und grün. Die Anpassung des Musters im M1-Test aus Versuch 16 ist vertretbar: Sie folgt der Umbenennung (`rows` → `base`), der Test erkennt weiter die Grenze aus `available - chrome`. Er bleibt aber an Variablennamen gebunden. Eigene Tests des Autors gibt es nicht. Der übernommene M1-Test prüft nur „nicht mehr die alte Grenze“. Ohne Test bleiben der Wert der Antwortgrenze, der Rand des füllenden Teils, der Wechsel der Ansicht, der leere Launcher und die Rechnung in `show`. Die Gegenproben dieses Reviews decken das (N2). |
| Codequalität & Architektur | 10 % | 9.0 | `measure()` fasst die Messung an einer Stelle zusammen. `data-fill` ist eine einfache, allgemeine Markierung; künftige Ansichten brauchen nur das Attribut. `fillMax` deckt beide Grenzen ab. Die Reihenfolge in `resize` ist kommentiert und richtig. Kleinigkeiten: Die Formel `rows × Zeilenhöhe + 40px` steht in `Launcher.svelte:80` und `AnswerView.svelte:173`. `available > 0 ? answerMax : null` (`Launcher.svelte:581`) ist doppelt, weil `fillMax` das schon prüft. Der Kommentar zu den Rändern (`:87`) stimmt nur für `.body` (N1, N2). |
| Dokumentation | 10 % | 8.5 | `docs/configuration.md:79` nennt jetzt Vorschau, KI-Antwort und die Kürzung. `docs/launcher.md:230-235` nennt den Monitorwechsel und die KI-Antwort und ist umbrochen. Der `CHANGELOG` ist ergänzt. Die Hilfe im Einstellungsfenster (`ui/src/settings/labels.ts:25`) nennt nur die Vorschau (N2). |

**Gewichtete Rechnung:** 0.30 × 9.0 + 0.20 × 9.0 + 0.15 × 9.5 + 0.15 × 8.0 + 0.10 × 9.0 +
0.10 × 8.5 = 2.70 + 1.80 + 1.425 + 1.20 + 0.90 + 0.85 = **8.875**, gerundet **8.9**.

## Layout-Messung (headless Edge)

Gemessen wird `main.launcher`. Die Seite stellt `launcher_resize` nach und antwortet mit `avail`,
der Höhe, die das Backend meldet. `avail2` heißt: danach antwortet sie mit diesem Wert und
sendet `launcher-shown` mit gleichem Inhalt (Anzeigen auf einem anderen Monitor). Viewport
2 400 px, Statuszeile an, KI-Antwort mit 200 Absätzen (7 071 px Inhalt), wo nicht anders
angegeben. Rückfrage und Fußzeile: Unterkante relativ zur Oberkante des Launchers.

| Szenario | avail | Fenster (Inhalt) | Liste / Log | Rückfrage bis | Fußzeile bis |
|---|---|---|---|---|---|
| Suche, 12 Zeilen, Vorschau | 693 | **693** | 574 | – | 692 |
| Suche, 20 Zeilen, 20 Ergebnisse | 1 040 | **1 040** | 921 | – | 1 039 |
| KI, 8 Zeilen | 693 | 578 | 456 | 543 | 577 |
| KI, 12 Zeilen | 693 | **692** | 570 | 657 | 691 |
| KI, 20 Zeilen | 1 040 | **1 039** | 917 | 1 004 | 1 038 |
| KI, 12 Zeilen | 400 | 399 | 277 | 364 | 398 |
| KI, 12 Zeilen | 300 | 299 | 177 | 264 | 298 |
| KI, 12 Zeilen, kurze Antwort (1 Absatz) | 693 | 229 | 107 | 194 | 228 |
| KI, 12 Zeilen, zurück zur Suche (Esc) | 693 | 693 | 574 | – | 692 |
| Suche, 12 Zeilen, Anzeigen 1 400 → 693 | 693 | **693** | 574 | – | 692 |
| Suche, 12 Zeilen, Anzeigen 693 → 1 400 | 1 400 | 755 | 636 | – | 754 |
| KI, 20 Zeilen, Anzeigen 1 040 → 693 | 693 | **692** | 570 | 657 | 691 |
| leerer Launcher (keine Ergebnisse) | 693 | 84 | – | – | – |
| KI, 12 Zeilen, Höhe unbekannt | 0 | 786 | 664 | 751 | 785 |

Bewertung:

- **Suchansicht:** genau `available`, der Rand von `.body` zählt jetzt zum Rest (P2v17-N2).
- **Antwortansicht:** in jedem Szenario mit bekannter Höhe `available − 1`; Rückfragefeld und
  Fußzeile liegen im Fenster. Der fehlende Pixel ist N1.
- **Wechsel der Ansicht:** Die Folge der gesendeten Höhen beim Zurückgehen (227 → 692 → 689 →
  693) zeigt, dass ein Bild lang der Rest der vorigen Ansicht gilt. Die Antwortansicht hat
  einen Rest von 123 px, die Suche 119 px. Beim Weg Suche → Antwort mit schon langem Log ist
  das Log ein Bild lang bis zu 4 px zu hoch; `fit` kappt das Fenster, das nächste Bild stimmt.
  Das ist vertretbar und ohne Befund.
- **Messgrenze wie in Versuch 17:** Headless Edge rendert nach einigen Änderungen keine Frames
  mehr. Die letzte Meldung des `ResizeObserver` fehlt deshalb in einigen Folgen (zurück zur
  Suche: zuletzt 689 gesendet bei 693 Inhalt; Anzeigen 1 040 → 693: zuletzt 1 039 gesendet bei
  692 Inhalt). Die gemessene Endhöhe des Inhalts stimmt in allen Fällen mit `avail`. Den Weg
  dorthin belegen die Gegenproben mit festen Höhen.

## Status der offenen Punkte von Phase 2

| Befund | Status |
|---|---|
| P2v17-M1 (KI-Antwort kennt die verfügbare Höhe nicht) | **behoben.** `answerMax` (`Launcher.svelte:80`), `maxHeight` am `.log` (`AnswerView.svelte:173`), `data-fill` und Messung (`Launcher.svelte:84-102`). Gemessen: 692/693, 1 039/1 040, 399/400, 299/300; Rückfrage und Fußzeile im Fenster. |
| P2v17-N1 (Anzeigen auf anderem Monitor) | **behoben.** `show` begrenzt mit `fit` (`app/src/launcher.rs:99-101`, Gegenproben), `onShown` ruft `measure()` (`Launcher.svelte:507-509`, übernommener Test N1, gemessen kleiner und größer). |
| P2v17-N2 (Kleinigkeiten) | **weitgehend behoben.** 1 px: in der Suchansicht behoben (gemessen). In der Antwortansicht ist es jetzt 1 px zu wenig (P2v18-N1). Reihenfolge: behoben (`app/src/launcher.rs:191-207`). `launcher_top` ist die Fünftel-Linie (`:104`). Doku: behoben (`docs/configuration.md:79`, `docs/launcher.md:230-235`). Offen: der Test des Autors mit `chrome = 0` (`Launcher.test.ts:150-184`); eigene Tests fehlen weiter (P2v18-N2). |
| P2v16-N3 (Tests des Autors zum leeren Launcher) | **offen.** Gegenprobe dieses Reviews vorhanden; kein eigener Test des Autors. |
| P2v15-N2 (eigene Tests zu Nur-Lesen, Enter, Panik) | **weitgehend behoben**, unverändert (Reviewer-Tests übernommen). |
| P2v14-N3, P2v13-N4 (Rückfrage folgt `selected`), P2v12-N2 | **offen**, unverändert |
| aus Versuch 11, 9 und 7 | **offen**, unverändert (nicht Gegenstand) |

## Geprüfte Fragen ohne Befund

- **Rückkopplung beim Wechsel Suche ↔ Antwort:** `chrome` ist bei jeder Messung `root −
  (füllender Teil ohne Ränder)`. Er hängt nicht von der Größe des füllenden Teils ab, nur von
  der Ansicht. Nach dem Wechsel stimmt er nach einer Messung. Die zweite Messung ändert nichts
  (Gegenproben „Wechsel aus der Antwortansicht“, „zurück zur Suche“, „kein Schwingen“).
  Bleibt die Höhe beim Wechsel zufällig gleich, meldet der Beobachter nichts. Dann ist aber
  auch nichts zu korrigieren, weil der Inhalt passt.
- **Fälle ohne `[data-fill]`:** Leerer Launcher, „keine Ergebnisse“: `filled = 0`, der Rest ist
  die ganze Höhe, und es gibt keine Grenze, die er beeinflusst. Kommen danach Ergebnisse, wird
  neu gemessen (Gegenprobe). Die Antwortansicht hat das `.log` immer, auch ohne Verlauf (kurze
  Antwort gemessen: 229 px). Ein unlesbarer Rand (`''`, `medium`) zählt als 0, nicht als `NaN`
  (Gegenprobe).
- **Reihenfolge in `resize`:** Alle vier Fälle sind geprüft: wachsen oder schrumpfen, nach oben
  oder nach unten verschieben. Wo das Fenster nach oben rückt (`top < p.y`), wird erst
  verschoben, dann vergrößert. Sonst wird erst die Größe gesetzt, dann verschoben. Dazwischen
  liegt die Unterkante nie unter dem Arbeitsbereich: Beim Schrumpfen mit Verschieben nach unten
  ist das klar. Beim Wachsen mit Verschieben nach unten (`p.y` über der Linie) gilt
  `p.y + neu < top + neu ≤ bottom`.
- **`show` und Skalierung:** `pw`/`ph` sind physische Pixel des Zielmonitors. `fit` rechnet in
  denselben Einheiten. `set_size` bekommt `ph / monitor.scale` logisch, das rechnet Tauri mit
  der Skalierung des Fensters um. Solange das Fenster noch auf dem alten Monitor liegt, ist das
  die alte. Bei gleicher Skalierung ist das egal. Bei verschiedener stellt `WM_DPICHANGED`
  nach `set_position` die logische Größe auf der neuen Skalierung wieder her (tao behält die
  logische Größe). Kommt diese Nachricht für das noch verborgene Fenster nicht, korrigiert die
  neue Messung bei `launcher-shown` die Größe. `resize` rechnet dann mit dem Monitor, auf dem
  das Fenster jetzt liegt. Dieser Weg ist derselbe wie vor der Änderung. Im echten Fenster ist
  er nicht gemessen; die Reihenfolge `set_size` vor `set_position` ist hier unschädlich, weil
  das Fenster erst danach sichtbar wird (`w.show()`).
- **`measure()` beim Anzeigen vor dem Zurücksetzen:** `onShown` misst den alten Inhalt, bevor
  `answer` oder `query` zurückgesetzt werden. Das ergibt einen zusätzlichen `resize`-Aufruf mit
  der Höhe, die `show` schon gesetzt hat. Der neue Inhalt meldet sich danach über den
  Beobachter. `available` und `chrome` stammen aus derselben Messung.
- **Anpassung des M1-Tests aus Versuch 16:** vertretbar. Der Test erlaubte schon in der
  ursprünglichen Fassung den Weg über eine Grenze aus der verfügbaren Höhe. Das neue Muster
  (`min(${base}, ${Math.max(available - chrome`) entspricht der Umbenennung. Der Kommentar im
  Kopf nennt die Anpassung. Das Verhalten belegen die Gegenproben aus Versuch 17 und 18.

## Neue Befunde

### P2v18-N1 (Niedrig): Die Antwortansicht ist 1 px kürzer als möglich

`ui/src/launcher/Launcher.svelte:87-91` zieht vom füllenden Teil seine Ränder ab, damit sie zum
Rest zählen. Für `.body` stimmt das: Die Grenze sitzt an `.results` innen (`:931-935`), der
Rand von `.body` kommt dazu. Für `.log` sitzt die Grenze am Element selbst
(`AnswerView.svelte:173`). Unter `* { box-sizing: border-box }` (`ui/src/styles/base.css:79-81`)
schließt `max-height` dort den Rand (`:273`) schon ein. Der Rand wird also doppelt gezählt, die
Ansicht ist `available − 1` hoch (gemessen 692/693, 1 039/1 040, 399/400, 299/300).

Abgeschnitten wird nichts; es bleibt ein ungenutzter Pixel. Der Kommentar „they count to the
rest“ beschreibt nur den Fall `.body`.

Vorschlag: den Rand nur abziehen, wenn die Grenze innen sitzt. Oder die Grenze der Antwort
ebenfalls an ein inneres Element legen. Oder `answerMax` um den Rand erhöhen. Alternativ den
Kommentar ehrlich machen. Kein Befund-Test: Welche Lösung richtig ist, hängt vom Weg ab.

### P2v18-N2 (Niedrig): Tests, Hilfe und doppelte Formel

- **Tests:** Der Autor hat keine eigenen Tests geschrieben. Der übernommene M1-Test
  (`ui/src/review/phase-2-attempt-17.test.ts:159-173`) prüft nur, dass die alte Grenze nicht
  mehr gilt; der Wert `min(…, available − Rest)` ist nicht festgelegt. Ohne Test des Autors sind
  der Rand des füllenden Teils, der Wechsel der Ansicht, der leere Launcher und die Rechnung in
  `show`. Weiter offen: Der Test in `Launcher.test.ts:150-184` misst mit `chrome = 0`. Die
  Gegenproben dieses Reviews decken alles ab und können übernommen werden.
- **Hilfe:** `ui/src/settings/labels.ts:25` erklärt *Sichtbare Ergebnisse* mit Liste und
  Vorschau, nicht mit der KI-Antwort. `docs/configuration.md:79` nennt sie.
- **Doppelte Formel:** Die Höhe der Antwort (`Zeilenhöhe × visible_results + 40px`) steht in
  `Launcher.svelte:80` und als Ersatz in `AnswerView.svelte:173`. `maxHeight={available > 0 ?
  answerMax : null}` (`Launcher.svelte:581`) prüft, was `fillMax` schon prüft. `answerMax`
  immer zu übergeben, würde beides auflösen.

## Was gut ist

- Die KI-Antwort und die Suche teilen sich eine Messung und eine Grenze. Die Markierung
  `data-fill` macht die Regel allgemein: Was füllt, wird gekürzt; alles andere zählt zum Rest.
- `show` und `resize` rechnen mit derselben reinen Funktion `fit` und derselben Linie. Das
  Fenster kehrt nach einem hohen Inhalt auf die Fünftel-Linie zurück.
- Die Reihenfolge von Position und Größe ist für beide Richtungen bedacht und kommentiert.
- Die Reviewer-Tests aus Versuch 17 sind unverändert übernommen; die Anpassung im Test aus
  Versuch 16 ist im Kopf offen beschrieben.

## Was für 8.5 fehlt

Nichts; bestanden. Empfohlen: die Gegenproben dieses Reviews übernehmen (sie decken die
fehlenden eigenen Tests, N2) und die Hilfe zu *Sichtbare Ergebnisse* ergänzen. N1 ist Politur.

## Reviewer-Tests

- `review-tests/phase-2-attempt-18.test.ts` (nach `ui/src/review/phase-2-attempt-18.test.ts`):
  8 Gegenproben (Antwortgrenze aus `available − Rest` ohne Schwingen, Rest nach dem Wechsel
  Suche → Antwort und zurück, Antwort ohne bekannte Höhe, Rand des füllenden Teils, unlesbarer
  Rand, leerer Launcher ohne `[data-fill]`, Anzeigen auf einem größeren Monitor).
- `review-tests/phase-2-attempt-18.rs` (nach `crates/win/tests/review_phase2_v18.rs`):
  4 Gegenproben zur Rechnung in `show` (`place(…, 0)` und `fit`: großer → kleiner Monitor,
  mittelhohes Fenster, Rückkehr auf die Linie, Monitor links oben mit negativen Koordinaten).
- `review-tests/phase-2-attempt-18-layout.sh` mit `-18-layout.ts` (nach
  `ui/preview/launcher-layout.ts`, dazu `-16-layout.html`): Layout-Messung in headless Edge mit
  begrenzter Höhe, Antwortansicht, Rückweg zur Suche und erneutem Anzeigen (`avail2`). Aufruf
  aus dem Repository: `bash review-tests/phase-2-attempt-18-layout.sh`.

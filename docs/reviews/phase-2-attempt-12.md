# Review Phase 2 – Nachtrag (Versuch 12): Auswahl beim Suchen

**Note: 7.9 / 10** — NICHT BESTANDEN (Schwelle 8.5)

Geprüfter Stand: Branch `launcher-selection`, Commit `51ff6e9`, ein Commit auf `main`
(`7caea4c`). Gegenstand ist `git diff main...launcher-selection`: `nextSelection` in
`ui/src/launcher/logic.ts`, der Zustand `moved`/`searched`/`pointer` in
`ui/src/launcher/Launcher.svelte`, das durchgereichte Mausereignis in `ResultRow.svelte` und die
Tests in `logic.test.ts` und `Launcher.test.ts`.

Anlass ist die Beschwerde des Auftraggebers: „bei suchen springt der immer zum ende der liste.
Das nervt extrem“.

## Zusammenfassung

**Der Hauptweg ist behoben.** Ein Such-Update zieht die Auswahl nicht mehr mit einem nach unten
geschobenen Ergebnis mit:

- Eine neue Eingabe beginnt oben.
- Bei gleicher Eingabe bleibt oben gewählt, solange der Nutzer nichts bewegt hat.
- Eine Mausbewegung an derselben Stelle wählt nichts. Das deckt Zeilen ab, die unter einen
  ruhenden Zeiger rutschen, auch nach `scrollIntoView` und nach dem Scrollen mit dem Rad.
- `scrollIntoView` folgt nur noch der Auswahl. Die bleibt ohne Bewegung auf Index 0, also wird
  nicht mehr nach unten gescrollt.

Der Vergleich über `query.raw` passt zum Backend. `Engine::search` reicht den Text unverändert
durch (`app/src/commands.rs:67`, `crates/core/src/engine.rs:381`). `route` übernimmt ihn mit und
ohne Keyword als `raw` (`engine.rs:782`, `Query::new`), ebenso die Ersatzsuche (`engine.rs:860`).
`raw` ist also genau der Text, den die Oberfläche geschickt hat. Ein Leerzeichen mehr ist eine
andere Eingabe. Das ist richtig, denn `search()` setzt `moved` dann ebenfalls zurück.

**Zwei Lücken halten die Note unter 8.5:**

- **M1:** Aktionspanel, `Alt+Zahl` und die Rückfrage setzen `moved` nicht. Bei offenem Panel
  liefert eine langsamere Quelle ein besseres Ergebnis nach. Dann zeigt das Panel still dessen
  Aktionen, und `Enter` führt sie auf dem **anderen** Ergebnis aus. Das ist gemessen und eine
  Regression gegenüber `main`.
- **M2:** Die Mausprüfung kennt nur die letzte Position **über einer Zeile**. Das Fenster wächst
  nach unten und hält die Oberkante (`app/src/launcher.rs:154`). Eine neue letzte Zeile, die
  unter einen Zeiger wächst, der unterhalb der Liste oder außerhalb des Fensters ruhte, gilt als
  echte Bewegung. Sie wird gewählt und danach verfolgt. Gerade dieser Weg passt zum Wortlaut der
  Beschwerde („zum Ende der Liste“). Abgeleitet aus dem Code, im echten WebView nicht gemessen.

## Prüfungen

| Prüfung | Ergebnis |
|---|---|
| `cargo fmt --all -- --check` | sauber |
| `cargo clippy --workspace --all-targets -- -D warnings` | sauber |
| `cargo test --workspace` | 956 bestanden, 0 fehlgeschlagen, 12 ignoriert; kein Ausfall in `scry-integrations` |
| `npm run check` (in `ui/`) | 0 Fehler, 0 Warnungen (4515 Dateien; mit Reviewer-Test 4516, ebenfalls sauber) |
| `npm test` (in `ui/`) | 35 Dateien, 288 Tests bestanden |
| `review-tests/phase-2-attempt-12.test.ts` (vorübergehend unter `ui/src/review/`) | 6 Gegenproben bestanden, 4 `befund_`-Tests schlagen wie erwartet fehl |

Die echte App wurde nicht gestartet, wie vorgegeben. Die Oberfläche ist nur mit Vitest geprüft,
ohne Browser-Fernsteuerung.

## Kriterien

| Kriterium | Gewicht | Note | Begründung |
|---|---|---|---|
| Korrektheit & Robustheit | 30 % | 7.5 | Hauptweg behoben. Panel und `Alt+Zahl` laufen von ihrer Zeile weg (M1, Regression). Eine Zeile, die unter den Zeiger wächst, wählt sich weiter selbst (M2). `moved` gilt über die Eingabe hinaus (N1). |
| Feature-Vollständigkeit | 20 % | 8.5 | Das zugesagte Verhalten ist da: oben bleibt oben, eine bewegte Auswahl wird verfolgt. Es fehlen die Wege über Panel, Rückfrage und `Alt+Zahl`. |
| Sicherheit | 15 % | 8.0 | Die Rückfrage bleibt an Kennung und Token gebunden (Gegenprobe). Das Panel kann aber eine Aktion auf ein anderes Ergebnis anwenden. Unter der Voreinstellung `confirm = "dangerous"` laufen `change`-Aktionen ohne Rückfrage (`crates/config/src/model.rs:264`). |
| Testqualität & Abdeckung | 15 % | 8.0 | Gute reine Tests für `nextSelection` und ein Komponententest mit Mausbewegung an derselben Stelle. Ohne Test: Panel, `Alt+Zahl`, Wiederanzeigen, `Esc`, `Ctrl+R`, Ersatzsuche, ein Zeiger, der nie auf einer Zeile war. |
| Codequalität & Architektur | 10 % | 8.5 | Klein und lesbar, die Regel steht als reine Funktion. Das Zurücksetzen von `moved` liegt aber nur in `search()` und nicht beim Wechsel der Eingabe im Update (N1). |
| Dokumentation | 10 % | 7.0 | `docs/launcher.md:36` sagt weiter nur „hovering selects“. Das neue Verhalten fehlt in Doku und `CHANGELOG.md` (N3). |

**Gewichtete Rechnung:** 0.30 × 7.5 + 0.20 × 8.5 + 0.15 × 8.0 + 0.15 × 8.0 + 0.10 × 8.5 +
0.10 × 7.0 = 2.25 + 1.70 + 1.20 + 1.20 + 0.85 + 0.70 = **7.90**

## Prüfung der Wege, auf denen die Auswahl nach unten wandern kann

| Weg | Stand `51ff6e9` |
|---|---|
| Nachlieferung langsamer Quellen, gleiche Eingabe | behoben: oben bleibt oben (Test des Autors, Gegenprobe) |
| Weitertippen | behoben: `search()` setzt `moved` zurück, `raw` ist anders, also Index 0 |
| Zeile rutscht unter einen ruhenden Zeiger, der schon auf einer Zeile war | behoben: gleiche `clientX`/`clientY` werden ignoriert (Gegenprobe, auch nach Scrollen) |
| Zeile wächst unter einen Zeiger, der nie auf einer Zeile war (unter der Liste, außerhalb des Fensters) | **offen (M2)** |
| `scrollIntoView` | folgt nur der Auswahl. Ohne Bewegung kein Scrollen nach unten |
| `onShown` mit `reset` | Index 0, `moved = false` (Gegenprobe) |
| `onShown` ohne `reset`, gleiche Ergebnisse | eine bewegte Auswahl bleibt (Gegenprobe), eine unbewegte steht oben |
| leere Eingabe / „Zuletzt verwendet“, `Esc` | Index 0. Nach `Shift+Entf` mit gleicher Eingabe bleibt die Stelle wie bisher |
| Keyword-Chip | `raw` enthält das Keyword. Vergleich und Verhalten wie ohne Keyword (Gegenprobe) |
| Ersatzsuche | gleiches `raw`, unbewegt Index 0 (Gegenprobe) |
| `Ctrl+R`, Aktion mit `refresh` | gleiche Eingabe, eine bewegte Auswahl wird verfolgt (Gegenprobe) |
| Aktionspanel offen | **Regression (M1)**: das Panel springt zum neuen obersten Ergebnis |
| `Alt+Zahl` | **Regression (M1)**: `selected = cmd.index` ohne `moved`, beim nächsten Update Index 0 |
| Rückfrage | an Kennung und Token gebunden, führt das richtige Ergebnis aus (Gegenprobe). Die Markierung springt aber nach oben, wenn die Zeile nicht über Pfeile gewählt war (M1) |
| Pfeiltaste zwischen Tippen und erstem Ergebnis | **offen (N1)**: `moved` bleibt für die neue Eingabe gesetzt |

## Status der offenen Punkte aus Phase 2

Dieser Nachtrag berührt nur `ui/src/launcher/`. Unverändert und nicht Gegenstand dieser Runde:

- P2v11-N1 bis N6, aus Versuch 11;
- P2v9-N1 bis N3;
- P2v7-N1.

Keiner davon wird durch diesen Commit berührt oder verschlechtert.

## Neue Befunde

### P2v12-M1 (Mittel): Panel, `Alt+Zahl` und Rückfrage halten ihre Zeile nicht

`ui/src/launcher/Launcher.svelte:358-367`, `:648-651`, `:421-424`

`moved` setzen nur Pfeile, Bild auf/ab und die Maus. Drei Bedienwege binden sich aber an eine
Zeile, ohne `moved` zu setzen.

**Tab (Aktionspanel).** Das Panel öffnet sich für `current` (`:648`) und führt aus mit
`runAction(current, a)` (`:651`). Eine Nachlieferung mit besserem Rang macht ein anderes Ergebnis
zu `current`, denn ohne `moved` bleibt Index 0 gewählt. Das offene Panel zeigt dann still dessen
Aktionen, und `Enter` führt sie dort aus.

- Gemessen: Das Panel wurde für `a` geöffnet, ausgeführt wurde `itemId: 'z'`
  (`befund_P2v12_M1`, erster Test).
- Auf `main` folgte `keepSelection` dem Ergebnis `a`. Das ist also eine Regression.
- Unter der Voreinstellung `confirm = "dangerous"` laufen Aktionen der Stufe `change` ohne
  Rückfrage, etwa Start, Deploy oder Umschalten.
- Das Panel nennt den Titel des Ergebnisses nicht. Der Wechsel fällt deshalb kaum auf.

**`Alt+Zahl`.** Der Befehl setzt `selected = cmd.index` (`:361`). Löst die Aktion eine Rückfrage
aus, springt die Markierung beim nächsten Update auf Index 0, während die Frage weiter der Zeile
2 gilt (`befund_P2v12_M1`, zweiter Test).

- Die Bestätigung führt richtig das gefragte Ergebnis aus, sie ist an `itemId` gebunden
  (Gegenprobe).
- Die markierte Zeile zeigt dann aber `Stop ↵` für ein anderes Ergebnis.
- Dasselbe gilt für `Ctrl+Enter` auf der unbewegten obersten Zeile.

**Behebung:** Beim Öffnen des Panels, bei `run-nth` und solange eine Rückfrage offen ist,
`moved = true` setzen. Alternativ die Auswahl dann einfrieren. Dazu je ein Komponententest.

### P2v12-M2 (Mittel, abgeleitet): Eine Zeile, die unter den Zeiger wächst, wählt sich selbst

`ui/src/launcher/Launcher.svelte:39`, `:301-308`, `ResultRow.svelte:36`, `app/src/launcher.rs:154`

`pointer` wird nur in `pointerSelect` gesetzt, also nur bei einer Mausbewegung über einer Zeile.
Der Startwert ist `{ x: -1, y: -1 }`, und die Position bleibt über Verbergen und Anzeigen hinweg
gespeichert.

Das Fenster ist so hoch wie sein Inhalt und wächst nach unten. `launcher::resize` hält die
Oberkante. Kommen Ergebnisse nach, legt sich die neue **letzte** Zeile unter einen Zeiger, der
unterhalb der Liste oder außerhalb des Fensters ruhte. Windows erzeugt beim Zeigen, Verschieben
oder Vergrößern eines Fensters unter dem Zeiger eine `WM_MOUSEMOVE`-Meldung, ohne dass sich die
Maus bewegt.

Kommt diese Meldung im WebView als `mousemove` an, liegt sie an einer Stelle, die nie gespeichert
wurde. Dann gilt:

- `pointerSelect` wählt die letzte Zeile und setzt `moved = true`;
- jedes weitere Update verfolgt diese Zeile.

Das ist genau „springt zum Ende der Liste“. Der Test des Autors deckt nur einen Zeiger ab, der
vorher schon auf Zeile 0 lag. `befund_P2v12_M2` zeigt den Ablauf in jsdom: Die Auswahl steht
danach am Ende, nicht oben.

Ob WebView2 diese Meldung weiterreicht, ist nicht gemessen. Die echte App durfte nicht starten,
und Browser-Fernsteuerung war nicht freigegeben. Deshalb ist der Befund Mittel und nicht Hoch.
Er betrifft aber den Kern der Beschwerde und gehört vor dem Abschluss behoben oder im echten
Fenster widerlegt.

**Behebung (Vorschlag):**

- Die Position auf Fensterebene mitführen, etwa über `<svelte:window onmousemove>` oder
  `pointermove`, nicht nur über Zeilen.
- Nach `mouseleave` des Dokuments, nach `onShown` und nach `onHidden` die Maus erst
  „scharf“ machen: Die erste Bewegung merkt sich nur die Stelle, erst eine zweite an einer
  anderen Stelle wählt.
- Alternativ Ereignisse mit `movementX === 0 && movementY === 0` ignorieren. Das ist im echten
  WebView zu prüfen.

### P2v12-N1 (Niedrig): `moved` gilt über die Eingabe hinaus

`ui/src/launcher/Launcher.svelte:92-96`, `:421-424`, `ui/src/launcher/logic.ts:31-34`

`moved` wird nur in `search()` zurückgesetzt. Ein Beispiel:

1. Der Nutzer tippt `x`, die Liste zeigt noch `web`.
2. Er drückt `↓`, oder die Maus bewegt sich über eine Zeile. Damit ist `moved` für die **neue**
   Eingabe gesetzt.
3. Das erste Update für `webx` landet richtig auf Index 0, denn `raw` ist anders.
4. Jedes weitere Update von `webx` verfolgt aber dieses oberste Ergebnis nach unten.

`befund_P2v12_N1` zeigt das: Gewählt ist `p` statt `n`. Das Fenster ist kurz (bis zum ersten
Update), bei schnellem Tippen mit der Hand an der Maus aber realistisch.

**Behebung:** Im Handler von `onSearchUpdate` `moved = false` setzen, wenn sich `query.raw`
gegenüber dem angezeigten Update ändert. Oder `nextSelection` gibt das neue `moved` mit zurück.

### P2v12-N2 (Niedrig, schon vorher so): Verfolgt wird über die Stelle, wenn das Ergebnis fehlt

`ui/src/launcher/logic.ts:15-23`

Fehlt das gewählte Ergebnis in einem Zwischenstand, setzt `keepSelection` auf dieselbe Stelle.
Bei `moved = true` wird danach dieses **andere** Ergebnis verfolgt. Das passiert in zwei Fällen:

- Beim Wiederanzeigen oder bei `Ctrl+R` liefert eine entfernte Quelle später als die lokalen,
  und das erste Update der neuen Generation enthält nur die lokalen Ergebnisse.
- Bessere Ergebnisse verdrängen das gewählte über `max_results`.

Die Zusage „Auswahl bleibt beim Wiederanzeigen“ gilt also nur, wenn das Ergebnis schon im ersten
Update steht.

**Vorschlag:** Die Kennung des gewählten Ergebnisses je Eingabe merken. Sie wählen, sobald sie
erscheint, sonst oben bleiben.

### P2v12-N3 (Niedrig): Doku und Changelog

`docs/launcher.md:36`, `CHANGELOG.md`

Die Doku sagt nur „hovering selects“. Nicht beschrieben ist:

- dass oben gewählt bleibt, während Ergebnisse nachkommen;
- dass nur eine bewegte Auswahl verfolgt wird;
- dass eine ruhende Maus nichts wählt.

Unter „Unreleased“ in `CHANGELOG.md` fehlt der Eintrag. Für ein geändertes Verhalten, das der
Nutzer ausdrücklich bemängelt hat, gehören beide Stellen dazu.

### P2v12-N4 (Niedrig): Kleinigkeiten

- Der JSDoc von `nextSelection` verweist mit Rust-Syntax (``[`keepSelection`]``,
  `logic.ts:29`). TypeScript kennt dafür `{@link keepSelection}`.
- `pointerSelect` und `page()` heben eine offene Rückfrage nicht auf, `move()` schon. Das war
  schon vorher so. Es fällt jetzt mehr auf, weil die Maus nicht mehr bei jedem Update wählt.

## Was für 8.5 fehlt

1. **M1 beheben:** Panel, `Alt+Zahl` und Rückfrage halten ihre Zeile. Dazu Komponententests.
   Den ersten `befund_P2v12_M1`-Test kann man übernehmen.
2. **M2 beheben:** Zeigerposition auf Fensterebene und „Scharfmachen“ nach Eintritt oder
   Anzeigen, mit Test für einen Zeiger, der nie auf einer Zeile war. Wenn möglich einmal im
   echten Fenster bestätigen: Zeiger unter dem Fenster ruhen lassen, suchen, die Liste wächst
   darunter.
3. **N1:** `moved` beim Wechsel von `query.raw` im Update zurücksetzen.
4. **N3:** `docs/launcher.md` und `CHANGELOG.md` ergänzen.

## Reviewer-Tests

`review-tests/phase-2-attempt-12.test.ts`, Ziel `ui/src/review/phase-2-attempt-12.test.ts`.

Gegenproben, alle bestanden:

- `nextSelection` mit Keyword und mit Leerzeichen;
- Nachlieferung und Ersatzsuche ohne Bewegung;
- Wiederanzeigen ohne Zurücksetzen und `Ctrl+R` mit bewegter Auswahl;
- Wiederanzeigen mit Zurücksetzen, `Esc` und „Zuletzt verwendet“;
- Mausbewegung an derselben Stelle nach Scrollen gegen eine echte Bewegung um ein Pixel;
- Rückfrage bleibt an ihre Zeile gebunden.

`befund_`-Tests, alle schlagen mit `51ff6e9` fehl:

- `befund_P2v12_M1`, zweimal: Panel und `Alt+Zahl`;
- `befund_P2v12_M2`: eine Zeile wächst unter einen Zeiger;
- `befund_P2v12_N1`: Pfeiltaste vor dem ersten Ergebnis.

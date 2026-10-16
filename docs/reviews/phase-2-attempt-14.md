# Review Phase 2 – Nachtrag (Versuch 14): Zuletzt verwendet und Aktionspanel

**Note: 8.4 / 10** — NICHT BESTANDEN (Schwelle 8.5)

Geprüfter Stand: Branch `recent-and-panel`, Commit `8f9bb6e` (ein Commit auf `main` = `69904bb`).
Gegenstand ist `git diff main...recent-and-panel`, für Phase 2: `Provider::refresh`
(`crates/core/src/provider.rs`), sein Aufruf in `recent_items` (`crates/core/src/engine.rs`), der
Test des Autors in `crates/core/tests/engine.rs`, die Folgepunkte P2v13-M1 und N1 bis N3 in
`ui/src/launcher/Launcher.svelte`, die übernommenen Reviewer-Tests und die Doku. Den Twitch-Teil
bewertet [phase-5-attempt-8.md](phase-5-attempt-8.md).
Vorheriger Bericht: [phase-2-attempt-13.md](phase-2-attempt-13.md) (Note 8.6, geprüft `6c4f295`).

Anlass (Auftraggeber): „der launcher startet auf enter und klcik noch den browser anstatt
streamlink, wenn ich nicht direkt mit tw als prefix starte, sonder mit zuletzt verwendet“.

## Zusammenfassung

**Die Ursache im Launcher ist richtig erkannt und behoben.** Die Liste „Zuletzt verwendet“ zeigte
Kopien aus dem Verlauf mit den Aktionen vom Tag der Nutzung. Jetzt fragt die Engine den Provider
vorher (`refresh`), und Enter tut, was die Einstellung heute sagt. Ende zu Ende gemessen über
Engine, Verlauf und Twitch (Gegenproben in `review-tests/phase-5-attempt-8.rs`). Die gestartete
Kopie wird dabei frisch gespeichert, denn `execute` holt das Ergebnis aus dem Cache, und dort
liegt die aufgefrischte Fassung. Eine alte Kopie entsteht also nicht mehr. Sie würde auch nicht
mehr stören, weil jede Anzeige neu auffrischt.

Die Launcher-Folgepunkte aus Versuch 13 sind behoben: Bei offenem Panel oder offener Rückfrage
wählt die Maus keine Zeile (M1). Der Zeiger wird beim Verbergen und nach jedem Update vergessen
(N1, N2). Das Panel schließt sich, wenn sein Ergebnis aus der Liste fällt (N3).

**Woran es hängt:** Der neue Erweiterungspunkt `refresh` geht an der Normalisierung vorbei, die
die Suche jedem Ergebnis gibt (`rank_batch`). Gefährliche Aktionen fängt die Engine ab, gemessen.
Drei Dinge fängt sie nicht ab, ebenfalls gemessen:

- Die **Kennung** kann sich ändern, auch in den Namensraum eines anderen Providers.
- Bei entfernten Systemen bleiben **nicht erlaubte Aktionen** stehen (`action_allowed`).
- Ebenso bleiben **lokale Symbolpfade** stehen (`strip_local_references`, Schutz gegen
  `\\host\share`).

Heute nutzt das kein Provider aus: Nur Twitch setzt `refresh` um und ersetzt nur die Aktionen.
Es ist aber eine Lücke im Sicherheitsvertrag der Engine, die genau dieser Commit öffnet, und sie
ist mit wenigen Zeilen zu schließen (P2v14-M1). Dazu kommen drei Kleinigkeiten:

- Eine Panik in `refresh` lässt die ganze Liste ausfallen (N1).
- Schließt sich das Panel von selbst, verliert das Suchfeld den Fokus (N2).
- Kleinigkeiten (N3).

## Prüfungen

| Prüfung | Ergebnis |
|---|---|
| `cargo fmt --all -- --check` | sauber |
| `cargo clippy --workspace --all-targets -- -D warnings` | sauber, 0 Warnungen |
| `cargo test --workspace` | 958 bestanden, 0 fehlgeschlagen, 12 ignoriert (66 Suiten). Kein wiremock-Ausfall in diesem Lauf. |
| `npm run check` (in `ui/`) | 0 Fehler, 0 Warnungen (4517 Dateien; mit Reviewer-Test 4518, ebenfalls sauber) |
| `npm test` (in `ui/`) | 37 Dateien, 308 Tests bestanden |
| `review-tests/phase-2-attempt-14.rs` (vorübergehend als `crates/core/tests/review_phase2_v14.rs`) | 3 Gegenproben bestanden, 3 `befund_`-Tests schlagen wie erwartet fehl; danach entfernt |
| `review-tests/phase-2-attempt-14.test.ts` (vorübergehend unter `ui/src/review/`) | 4 Gegenproben bestanden, 1 `befund_`-Test schlägt wie erwartet fehl; danach entfernt |

Die echte App wurde nicht gestartet. Es lief kein Browser, kein Twitch-Zugriff (nur wiremock),
weder Chatterino noch Warp. Fenster des Nutzers wurden nicht berührt.

## Kriterien

| Kriterium | Gewicht | Note | Begründung |
|---|---|---|---|
| Korrektheit & Robustheit | 30 % | 8.5 | Ursache behoben, Ende zu Ende gemessen. P2v13-M1 und N1 bis N3 wirksam. Offen: Eine Panik in `refresh` beendet den Suchauftrag ohne Update (N1). Fokus nach dem Selbstschließen des Panels (N2). |
| Feature-Vollständigkeit | 20 % | 9.0 | Zuletzt verwendete Ergebnisse folgen den heutigen Einstellungen. Das Panel hält sein Ergebnis gegen Maus und Updates. Der Zeiger wählt nach dem Anzeigen und nach Updates nichts. |
| Sicherheit | 15 % | 7.5 | Gefährliche Aktionen aus `refresh` werden verworfen und sind nicht ausführbar, gemessen. Ist die erste Aktion nicht sicher, entfällt das Ergebnis. Aber `refresh` umgeht die Normalisierung der Suche: Kennung und Namensraum, `action_allowed` und `strip_local_references` bei entfernten Systemen (M1). Heute nicht ausgenutzt. |
| Testqualität & Abdeckung | 15 % | 8.5 | Der Engine-Test des Autors prüft Auffrischen, Ausführen und den Wegfall bei unsicherem Enter. Die Reviewer-Tests aus Versuch 13 sind unverändert übernommen. Die Anpassung im v12-Test ist vertretbar (siehe unten). Keine eigenen Oberflächentests des Autors. Keine Tests zu Kennung oder entfernten Systemen. |
| Codequalität & Architektur | 10 % | 8.0 | Klein und lesbar, der Standard ist neutral. Die Bereinigung der Suche steckt aber in `rank_batch`. Der neue Pfad hat keine gemeinsame Funktion dafür, das ist die Wurzel von M1. `panelFor` ist ein schlichtes, passendes Mittel. |
| Dokumentation | 10 % | 8.5 | `docs/launcher.md:38-50` und `CHANGELOG.md` beschreiben das Verhalten. Der Vertrag von `refresh` (`provider.rs:272-275`) sagt aber nicht, was gilt: dass es synchron im Suchpfad läuft (schnell, ohne E/A), dass Kennung und Namensraum bleiben müssen und dass nur sichere Aktionen bleiben. |

**Gewichtete Rechnung:** 0.30 × 8.5 + 0.20 × 9.0 + 0.15 × 7.5 + 0.15 × 8.5 + 0.10 × 8.0 +
0.10 × 8.5 = 2.55 + 1.80 + 1.125 + 1.275 + 0.80 + 0.85 = **8.40**, gerundet **8.4**.

## Prüfung von `refresh` (Sicherheit, Laufzeit, Nebenwirkungen)

| Frage | Ergebnis |
|---|---|
| Gefährliche Aktion in die Liste schmuggeln | **nein**: `retain(Safe)` (`engine.rs:1218`) entfernt sie. Ausführen ergibt `UnknownAction`, denn der Cache hält die bereinigte Fassung (Gegenprobe). |
| Unsichere Aktion als Enter | **nein**: Das Ergebnis entfällt (`engine.rs:1215`; Test des Autors). Ohne Aktionen entfällt es ebenfalls (Gegenprobe). |
| Kennung ändern | **ja (M1)**: `item.id = "b:victim"` landet so in Liste und Cache (Befund-Test). |
| Ergebnisse anderer Provider beeinflussen | **ja, über die Kennung (M1)**: Der Cache ordnet `b:victim` Provider `a` zu. Nach dem Ausführen speichert `History::record` den Eintrag unter `b:victim`. Bei der nächsten leeren Eingabe frischt ihn Provider `b` auf (`b.refresh("victim")`, gemessen) und würde ihn ausführen. Die Aktionen kämen dann aus `a`. |
| Titel ändern | ja, gewollt: Der Provider darf sein eigenes Ergebnis darstellen, wie in der Suche |
| Entfernte Systeme: `action_allowed`, lokale Symbole | **nicht angewandt (M1)**: Eine `Launch`-Aktion und ein `Icon::File("\\host…")` bleiben (Befund-Test). Beim Ausführen prüft `execute` `action_allowed` erneut (`engine.rs:451`), Programme starten also nicht. Das Symbol aber lädt die Oberfläche. |
| Bestätigungs-Token | unberührt: Die Liste enthält nur sichere Aktionen, ein Token entsteht dort nicht. Token sind an Kennung und Aktion gebunden (`take_confirmation`). Der Fall über eine fremde Kennung aus M1 ist konstruiert. |
| Engine-Cache | `cache_items` speichert die aufgefrischte Fassung (`engine.rs:1230`). `execute` und `record` nutzen sie. Deshalb wird die frische Kopie gespeichert. |
| Laufzeit | `refresh` läuft synchron im Suchauftrag, ohne Lock (die Provider-Liste ist geklont, der Verlauf schon gelesen). Twitch baut nur Aktionen, ohne E/A. Höchstens `RECENT_RESULTS * 2` Aufrufe. Unkritisch, solange Provider sich daran halten; der Vertrag sagt es nicht (N1). |
| Panik | nicht abgefangen (N1): Der Suchauftrag endet, der Launcher bekommt für die leere Eingabe kein Update (Befund-Test). |
| Andere Provider (Standard) | unverändert: Die Kopie bleibt gleich (Gegenprobe vergleicht mit `History::recent`). Ausgeschaltete Provider werden nicht gefragt (Gegenprobe). Kein anderer Provider überschreibt `refresh`, und es gibt keine Hüllen-Typen, die die Methode verschlucken würden (alle 32 `impl Provider` geprüft). |

## Launcher (Folgepunkte aus Versuch 13)

| Weg | Stand `8f9bb6e` |
|---|---|
| Panel offen, Maus streift andere Zeilen | behoben: `pointerSelect` kehrt bei `panelOpen` zurück (`Launcher.svelte:313`); übernommener Test grün |
| Rückfrage offen, Maus streift andere Zeilen | behoben: Auswahl bleibt, Enter bestätigt die eigene Zeile mit ihrem Token (Gegenprobe) |
| Panel geschlossen, danach Maus | wählt wieder (Gegenprobe) |
| Zeiger beim Verbergen | vergessen (`:493`); übernommener Test grün |
| Zeiger nach einem Update | vergessen (`:450`). Damit hängt P2v12-M2 nicht mehr an `mouseout`. Nach jedem Update zeichnet genau ein Ereignis nur auf. Bei einer echten Mausbewegung ist das nicht zu spüren. |
| Ergebnis des offenen Panels fällt heraus | Panel schließt (`:448`); übernommener Test grün. Der Fokus geht dabei verloren (N2). |
| Update behält das Ergebnis des Panels | Panel bleibt offen und folgt (Gegenprobe) |
| Panel zu, Pfeil, Panel auf, das alte Ergebnis fällt heraus | Panel gilt dem neuen Ergebnis und bleibt (Gegenprobe, `panelFor` wird beim Öffnen gesetzt) |
| Klick auf eine andere Zeile bei offenem Panel | führt diese Zeile aus (bewusste Handlung). Die Doku nennt das nicht (N3). |

## Zur Anpassung in `ui/src/review/phase-2-attempt-12.test.ts`

Der Autor setzt im Maus-Gegentest ein zusätzliches `mouseMove` (9, 200) vor das ursprüngliche
(10, 200) und vermerkt es im Kopf und am Test. Das ist **vertretbar**:

- Die Änderung folgt dem Vorschlag aus P2v13-N2, den Zeiger nach jedem Update neu „scharf“ zu
  machen. Damit zeichnet das erste Ereignis nach `typed()` nur auf.
- Die Aussage des Tests bleibt: Eine echte Bewegung wählt. Dieselbe Stelle nach dem Scrollen
  wählt nicht, ein Pixel weiter wählt wieder.
- Eine echte Mausbewegung besteht aus vielen Ereignissen.

Die übernommenen Tests aus Versuch 13 sind bis auf Kopf und Namen unverändert (Diff gegen
`review-tests/phase-2-attempt-13.test.ts` geprüft). Klein: Der Name des N2-Tests beschreibt noch
den Fehler („wählt … sich weiter selbst“) (N3).

## Status der Befunde aus Versuch 13

| Befund | Status |
|---|---|
| P2v13-M1 (Maus wechselt das Ergebnis des offenen Panels) | **behoben** (`:313`), auch für die Rückfrage; Test und Gegenprobe grün |
| P2v13-N1 (Zeiger beim Verbergen nicht vergessen) | **behoben** (`:493`) |
| P2v13-N2 (Abhängigkeit von `mouseout`) | **behoben**: `pointer = null` nach jedem Update (`:450`) |
| P2v13-N3 (Panel steht nach Wegfall auf einem anderen Ergebnis) | **behoben**: Panel schließt (`:448`); Nebenwirkung N2 |
| P2v13-N4 (Kleinigkeiten) | **teilweise**: Der Doku-Satz zum Anzeigen steht jetzt in `docs/launcher.md:43-44`. „Die Maus schließt eine Rückfrage nicht“ ist gegenstandslos, weil die Maus bei Rückfrage nichts wählt. Offen: Die Rückfrage folgt `selected` statt `itemId`. Fällt ihr Ergebnis heraus, bleibt sie stehen; Enter tut dann nichts. Eigene Oberflächentests des Autors fehlen weiter. |

## Status der offenen Punkte aus Phase 2

- P2v12-N2 (Verfolgung über die Stelle, wenn das gewählte Ergebnis fehlt): **offen** für die
  bewegte Auswahl. Für das Panel ist es durch das Schließen erledigt.
- Unverändert und nicht Gegenstand dieser Runde: P2v11-N1 bis N6, P2v9-N1 bis N3, P2v7-N1 und die
  Restpunkte aus Versuch 8. Keiner wird berührt oder verschlechtert.

## Neue Befunde

### P2v14-M1 (Mittel): `refresh` umgeht die Normalisierung der Suche

`crates/core/src/engine.rs:1211-1218`, `crates/core/src/provider.rs:272-279`; Vergleich
`engine.rs:1124-1138` (`rank_batch`) und `:1087-1099` (`strip_local_references`)

Die Suche gibt jedem Ergebnis eine feste Form, bevor es in Liste und Cache kommt:

- **Kennung:** Die Engine setzt sie selbst als `<provider>:<id>` (`:1138`). Ein Provider kann
  keine fremde vergeben.
- **Aktionen:** Was `action_allowed` verbietet, wird entfernt (`:1124-1133`). Ein entferntes
  System darf etwa keine Programme starten und keine lokalen Dateien zeigen.
- **Symbole:** Lokale Symbolpfade entfernter Systeme werden gelöscht (`strip_local_references`).
  Ein `\\host\share\x.exe` ließe Windows sich mit den Anmeldedaten des Nutzers verbinden.

`recent_items` übernimmt das Ergebnis von `refresh` dagegen fast ungeprüft. Es filtert nur das
Risiko. Gemessen (`befund_p2v14_m1_*`):

- `item.id = "b:victim"` steht so in Liste und Cache. Nach dem Ausführen speichert der Verlauf den
  Eintrag unter `b:victim`. Beim nächsten Mal frischt ihn Provider `b` auf und würde ihn
  ausführen. Ein Provider kann so Ergebnisse im Namensraum eines anderen anlegen, mit eigenen,
  als sicher markierten Aktionen.
- Ein entferntes System bekommt über `refresh` ein `Icon::File("\\\\host…")` und eine
  `Launch`-Aktion in die Liste. `execute` lehnt `Launch` noch ab (`:451`), das Symbol aber lädt
  die Oberfläche.

Heute nicht ausgenutzt: Nur Twitch setzt `refresh` um. Es lässt die Kennung und ersetzt nur
Aktionen ohne Symbole. Der Vertrag aber erlaubt alles, und er ist neu in diesem Commit.

Vorschlag:

- Die Kennung nach `refresh` auf die der Kopie zurücksetzen.
- Die Bereinigung aus `rank_batch` in eine gemeinsame Funktion ziehen und hier anwenden:
  `action_allowed`, den Nur-Lesen-Filter und bei `remote` `strip_local_references`.
- Ein Test je Punkt; die Befund-Tests lassen sich übernehmen.

### P2v14-N1 (Niedrig): Vertrag und Robustheit von `refresh`

`crates/core/src/engine.rs:1214`, `crates/core/src/provider.rs:272-275`

- Eine Panik in einer Suche fängt die Engine ab (`panicking_provider_is_reported_as_failed`).
  `refresh` läuft dagegen synchron im Suchauftrag. Panikt es, endet der Auftrag, und für die leere
  Eingabe kommt **kein** Update. Der Launcher zeigt dann weiter die vorige Liste, nach `Esc` etwa
  die alten Suchergebnisse unter „Zuletzt verwendet“. Gemessen
  (`befund_p2v14_n1_panik_in_refresh_laesst_die_liste_nicht_ausfallen`).
- Die Doku der Methode sagt nicht, was gilt:
  - Sie läuft im Suchpfad, also schnell und ohne E/A.
  - Kennung und Namensraum müssen bleiben.
  - Nur sichere Aktionen bleiben, und ohne sichere erste Aktion entfällt das Ergebnis.

Vorschlag: `std::panic::catch_unwind` um den Aufruf und im Fehlerfall die Kopie behalten; den
Vertrag in den Doc-Kommentar schreiben.

### P2v14-N2 (Niedrig): Schließt sich das Panel von selbst, hat nichts den Fokus

`ui/src/launcher/Launcher.svelte:448`

Schließt der Nutzer das Panel (`Esc`, `Tab`, Ausführen), setzt `onclose` den Fokus zurück ins
Suchfeld. Schließt es sich, weil sein Ergebnis aus der Liste fällt, wird nur
`panelOpen = false` gesetzt. Das Filterfeld des Panels verschwindet mit dem Fokus, danach hat
`document.body` den Fokus. Pfeiltasten wirken weiter (Fenster-Handler), getippter Text aber geht
ins Leere, bis der Nutzer ins Feld klickt. Gemessen (`befund_P2v14_N2`). Vorschlag: im Update
nach dem Schließen `tick().then(() => input?.focus())`.

### P2v14-N3 (Niedrig): Kleinigkeiten

- `docs/launcher.md:44-46` sagt, bei offenem Panel oder offener Rückfrage wähle die Maus keine
  andere Zeile. Dass ein **Klick** auf eine andere Zeile diese ausführt, steht dort nicht. Das
  Verhalten selbst ist vertretbar.
- Der Name des übernommenen Tests `P2v13_N2` beschreibt noch den Fehler.
- Für `panelFor` und die Maus bei offener Rückfrage gibt es nur die übernommenen Reviewer-Tests.
  Ein eigener Test des Autors fehlt, etwa einer über `logic.ts` oder die Komponente.

## Was für 8.5 fehlt

1. **P2v14-M1 beheben:**
   - Die Kennung nach `refresh` erzwingen.
   - Dieselbe Bereinigung wie in `rank_batch` anwenden (gemeinsame Funktion).
   - Die zwei Befund-Tests übernehmen.

   Das hebt Sicherheit und Codequalität auf etwa 8.5 und die Note über 8.5.
2. Empfohlen im selben Zug:
   - N1: `catch_unwind` und den Vertrag im Doc-Kommentar.
   - N2: den Fokus zurück ins Suchfeld.

## Reviewer-Tests

- `review-tests/phase-2-attempt-14.rs` (nach `crates/core/tests/review_phase2_v14.rs`):
  3 Gegenproben (eigene Kennung und Standard, keine gefährliche Aktion, ausgeschalteter Provider),
  3 `befund_`-Tests (M1 zweimal, N1).
- `review-tests/phase-2-attempt-14.test.ts` (nach `ui/src/review/phase-2-attempt-14.test.ts`):
  4 Gegenproben (Rückfrage gegen die Maus, Maus nach dem Schließen, Panel bleibt bei Update,
  Panel nach Wiederöffnen), 1 `befund_`-Test (N2).

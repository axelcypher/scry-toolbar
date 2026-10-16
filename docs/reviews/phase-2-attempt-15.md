# Review Phase 2 – Nachtrag (Versuch 15): Zuletzt verwendet und Aktionspanel

**Note: 8.8 / 10** — BESTANDEN (Schwelle 8.5)

Geprüfter Stand: Branch `recent-and-panel`, Commit `c7d3332`. Gegenstand ist die Behebung
`git diff 35d014d c7d3332` (35d014d = Commit der vorigen Berichte), im Zusammenhang mit
`git diff main...recent-and-panel`. Für Phase 2 sind das:

- `sanitize` und `recent_items` in `crates/core/src/engine.rs`;
- der Vertrag von `refresh` in `crates/core/src/provider.rs`;
- der Fokus nach dem Selbstschließen des Panels in `ui/src/launcher/Launcher.svelte`;
- die übernommenen Reviewer-Tests `crates/core/tests/review_phase2_v14.rs` und
  `ui/src/review/phase-2-attempt-14.test.ts`;
- `CHANGELOG.md`.

Den Twitch-Teil bewertet [phase-5-attempt-9.md](phase-5-attempt-9.md). Vorheriger Bericht:
[phase-2-attempt-14.md](phase-2-attempt-14.md) (Note 8.4, nicht bestanden, geprüft `8f9bb6e`).

Anlass (Auftraggeber): Aus „Zuletzt verwendet“ gestartet öffnete Enter bei Twitch den Browser
statt Streamlink.

## Zusammenfassung

**P2v14-M1 ist vollständig behoben.** Suche und Liste „Zuletzt verwendet“ gehen jetzt durch
dieselbe Funktion `sanitize` (`engine.rs:1106-1122`):

- `action_allowed` gilt;
- der Nur-Lesen-Filter gilt;
- bei entfernten Systemen gilt `strip_local_references`.

Die Kennung der Kopie wird nach `refresh` erzwungen (`engine.rs:1225`, `:1235`). Danach muss
Enter sicher sein, und nur sichere Aktionen bleiben. Geprüft über die übernommenen Befund-Tests
hinaus (`review-tests/phase-2-attempt-15.rs`):

- Bei einem entfernten System rückt nach dem Wegfall einer nicht erlaubten ersten Aktion die
  nächste als Enter nach, wie in der Suche.
- Lokale Symbole am Ergebnis und an den Aktionen verschwinden.
- Die entfernte Aktion lässt sich nicht ausführen (`UnknownAction`).
- Im Verlauf steht danach die bereinigte Kopie unter der alten Kennung.

Nur-Lesen, eine fremde Kennung im eigenen Namensraum und eine ändernde Enter-Aktion verhalten
sich ebenfalls wie erwartet.

**P2v14-N1 ist behoben.** Eine Panik in `refresh` fängt `catch_unwind`. Das Ergebnis entfällt,
die übrigen kommen an. Der Provider arbeitet danach weiter, in Suche und Auffrischen (gemessen).
Der Vertrag steht im Doc-Kommentar.

**P2v14-N2 ist behoben.** Schließt sich das Panel von selbst, hat das Suchfeld wieder den Fokus.
Der übernommene Test ist grün.

Offen sind Kleinigkeiten:

- Der Doc-Kommentar von `rank_batch` ist beim Herausziehen über `sanitize` gerutscht (N1).
- Eigene Tests des Autors fehlen. P2v14-N3 ist unverändert (N2).

## Prüfungen

| Prüfung | Ergebnis |
|---|---|
| `cargo fmt --all -- --check` | sauber |
| `cargo clippy --workspace --all-targets -- -D warnings` | sauber, 0 Warnungen |
| `cargo test --workspace` | 971 bestanden, 0 fehlgeschlagen, 12 ignoriert. Kein wiremock-Ausfall in diesem Lauf. |
| `npm run check` (in `ui/`) | 0 Fehler, 0 Warnungen (4518 Dateien) |
| `npm test` (in `ui/`) | 38 Dateien, 313 Tests bestanden |
| `review-tests/phase-2-attempt-15.rs` (vorübergehend als `crates/core/tests/review_phase2_v15.rs`) | 5 Gegenproben bestanden, `rustfmt --check` und clippy sauber; danach entfernt |

Die echte App wurde nicht gestartet. Es lief kein Browser, kein Twitch-Zugriff (nur wiremock),
weder Chatterino noch Streamlink noch Warp.

## Kriterien

| Kriterium | Gewicht | Note | Begründung |
|---|---|---|---|
| Korrektheit & Robustheit | 30 % | 9.0 | M1, N1 und N2 wirksam, gemessen. Nach einer Panik arbeiten Provider und Engine weiter. Jede leere Eingabe bekommt ihr Update. |
| Feature-Vollständigkeit | 20 % | 9.0 | Zuletzt verwendete Ergebnisse folgen den heutigen Einstellungen. Das Panel hält sein Ergebnis. Nach dem Selbstschließen geht Tippen wieder ins Suchfeld. |
| Sicherheit | 15 % | 9.0 | Kennung erzwungen. `action_allowed`, Nur-Lesen und `strip_local_references` gelten wie in der Suche. Cache, Ausführen und Verlauf sehen nur die bereinigte Fassung. Bestätigungs-Token entstehen in dieser Liste nicht. |
| Testqualität & Abdeckung | 15 % | 8.5 | Die Reviewer-Tests aus Versuch 14 sind unverändert übernommen, die Befund-Tests sind grün. Eigene Tests des Autors fehlen, etwa zu Nur-Lesen, zum Nachrücken von Enter und zum Provider nach einer Panik (N2). |
| Codequalität & Architektur | 10 % | 8.5 | Eine gemeinsame Funktion statt zweier Kopien, das ist die Wurzel von M1. `AssertUnwindSafe` ist vertretbar (siehe unten). Der Doc-Kommentar von `rank_batch` steht jetzt über `sanitize` (N1). |
| Dokumentation | 10 % | 8.5 | Der Vertrag von `refresh` steht im Doc-Kommentar (`provider.rs:277-279`): schnell, ohne E/A, Kennung bleibt, Prüfung wie in der Suche, nach einer Panik entfällt das Ergebnis. P2v14-N3 (Klick bei offenem Panel) ist offen. |

**Gewichtete Rechnung:** 0.30 × 9.0 + 0.20 × 9.0 + 0.15 × 9.0 + 0.15 × 8.5 + 0.10 × 8.5 +
0.10 × 8.5 = 2.70 + 1.80 + 1.35 + 1.275 + 0.85 + 0.85 = **8.825**, gerundet **8.8**.

## Prüfung von P2v14-M1 im Einzelnen

| Frage | Ergebnis |
|---|---|
| Kennung ändern (fremder Namensraum) | **nein**: `item.id = id` nach dem Aufruf (`engine.rs:1235`); übernommener Test grün |
| Kennung ändern (eigener Namensraum, `beta`) | **nein**: bleibt `a:alpha`; ausgeführt wird mit `alpha` (Gegenprobe) |
| `action_allowed` bei entfernten Systemen | **gilt**: `Launch` fällt weg, die folgende `Open` wird Enter, wie in `rank_batch` (Gegenprobe) |
| `strip_local_references` | **gilt**: Symbol am Ergebnis und an der Aktion entfernt (Gegenprobe) |
| Nur-Lesen | **gilt**: Eine ändernde Aktion vorn fällt weg, die nächste sichere wird Enter, wie in der Suche (Gegenprobe). Ohne Nur-Lesen entfällt das Ergebnis, weil die Liste auf Enter nur Sicheres ausführt (Gegenprobe). Beides ist folgerichtig. |
| Engine-Cache | `cache_items` speichert die bereinigte Fassung. `execute` findet entfernte Aktionen nicht (`UnknownAction`, Gegenprobe). Zusätzlich prüft `execute` weiter `action_allowed` und Nur-Lesen (`engine.rs:439-460`). |
| Bestätigungs-Token | unberührt: In der Liste stehen nur sichere Aktionen. `confirm_default` ist `false` (Gegenprobe). |
| Verlauf | Nach dem Ausführen steht die bereinigte Kopie unter der alten Kennung, ohne lokales Symbol (Gegenprobe) |
| Reihenfolge der Prüfungen | erst `sanitize`, dann „Enter sicher?“, dann nur sichere Aktionen. Damit entscheidet die Aktion über Enter, die nach der Bereinigung vorn steht, wie in der Suche. |

## Zu `catch_unwind`

- **Wirkt in der App:** `profile.release` setzt `panic = "unwind"` (`Cargo.toml:101`). Der Hook
  in `app/src/lib.rs:111-115` schreibt die Panik ins Log, dazu kommt die Warnung aus
  `recent_items`.
- **`AssertUnwindSafe` ist vertretbar.** Die Engine liest nach einer Panik nichts, was der
  Aufruf halb geändert haben könnte. Die Kopie `item` wurde verschoben und ist verloren, das
  Ergebnis entfällt. Der Zustand des Providers gehört dem Provider. Die Provider des Projekts
  nutzen `parking_lot`, das kennt keine Vergiftung, und Guards werden beim Abwickeln
  freigegeben. Gemessen: Nach drei Paniken liefert die Suche, und ein wieder funktionierendes
  `refresh` bringt das Ergebnis zurück.
- **Entfallen statt Kopie behalten:** Vorgeschlagen war, die Kopie zu behalten. Der Autor lässt
  das Ergebnis weg, weil die Kopie veraltet sein kann (das Ziel der ganzen Änderung). Das ist die
  vorsichtigere Wahl, und sie ist dokumentiert.

## Status der Befunde aus Versuch 14

| Befund | Status |
|---|---|
| P2v14-M1 (`refresh` umgeht die Normalisierung) | **behoben**: gemeinsame Funktion `sanitize`, Kennung erzwungen; übernommene Befund-Tests und 5 neue Gegenproben grün |
| P2v14-N1 (Panik, Vertrag) | **behoben**: `catch_unwind` (`engine.rs:1229`), Vertrag in `provider.rs:277-279` |
| P2v14-N2 (Fokus nach Selbstschließen) | **behoben**: `tick().then(() => input?.focus())` (`Launcher.svelte:451`); übernommener Test grün |
| P2v14-N3 (Kleinigkeiten) | **offen**: Der Klick auf eine andere Zeile bei offenem Panel steht nicht in `docs/launcher.md:44-46`. Der Testname `P2v13_N2` (`ui/src/review/phase-2-attempt-13.test.ts:196`) beschreibt weiter den Fehler. Eigene Oberflächentests fehlen. |

## Status der offenen Punkte aus Phase 2

- Aus P2v13-N4: Die Rückfrage folgt `selected` statt `itemId`. **Offen**, unverändert.
- P2v12-N2 (Verfolgung über die Stelle bei der bewegten Auswahl): **offen**, unverändert.
- P2v11-N1 bis N6, P2v9-N1 bis N3, P2v7-N1 und die Restpunkte aus Versuch 8: unverändert, nicht
  berührt.

## Neue Befunde

### P2v15-N1 (Niedrig): Der Doc-Kommentar von `rank_batch` steht über `sanitize`

`crates/core/src/engine.rs:1101-1106`, `:1124`

Beim Herausziehen von `sanitize` blieb die Zeile
`/// Ranks one provider's results: filter, score, apply the access mode, prefix ids.` stehen.
Sie ist jetzt die erste Zeile des Doc-Kommentars von `sanitize`, und `rank_batch` hat keinen
mehr. In der erzeugten Doku und beim Überfahren im Editor beginnt `sanitize` daher mit „Ranks one
provider's results“. Vorschlag: Die Zeile vor `fn rank_batch` setzen.

### P2v15-N2 (Niedrig): Eigene Tests fehlen, P2v14-N3 unverändert

- Die Behebung bringt keine eigenen Tests mit, nur die übernommenen Reviewer-Tests. Ungeprüft
  beim Autor bleiben:
  - der Nur-Lesen-Zweig von `sanitize` im Pfad der Liste;
  - das Nachrücken von Enter bei einem entfernten System;
  - der Provider nach einer Panik.

  Die Gegenproben in `review-tests/phase-2-attempt-15.rs` decken das ab und lassen sich
  übernehmen.
- Die Punkte aus P2v14-N3 sind offen (siehe oben).

## Reviewer-Tests

`review-tests/phase-2-attempt-15.rs` (nach `crates/core/tests/review_phase2_v15.rs`),
5 Gegenproben, kein `befund_`-Test:

- entferntes System: Enter rückt nach, Symbole weg, Kennung bleibt, Ausführen und Verlauf
  sauber;
- Nur-Lesen entfernt die ändernde Aktion wie die Suche;
- ohne Nur-Lesen nimmt eine ändernde Enter-Aktion das Ergebnis heraus;
- Kennung im eigenen Namensraum bleibt die alte;
- nach einer Panik arbeiten Provider und Engine weiter.

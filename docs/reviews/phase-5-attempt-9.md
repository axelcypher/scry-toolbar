# Review Phase 5 – Nachtrag (Versuch 9): Twitch aus „Zuletzt verwendet“

**Note: 8.9 / 10** — BESTANDEN (Schwelle 8.5)

Geprüfter Stand: Branch `recent-and-panel`, Commit `c7d3332`. Gegenstand ist der Twitch-Teil der
Behebung `git diff 35d014d c7d3332`, im Zusammenhang mit `git diff main...recent-and-panel`:

- `crates/integrations/src/twitch.rs`: `refresh` entfernt die Zuschauerzahl. In `listed` fragt
  ein fehlender Kanal Twitch neu (`get_fresh`), offline bestätigte Kanäle werden für die
  Cache-Zeit gemerkt (`offline`).
- übernommene Reviewer-Tests `crates/integrations/tests/review_phase5_v8.rs`;
- `docs/integrations.md`, `CHANGELOG.md`.

Den Engine- und Launcher-Teil bewertet [phase-2-attempt-15.md](phase-2-attempt-15.md).
Vorheriger Bericht: [phase-5-attempt-8.md](phase-5-attempt-8.md) (Note 8.9, geprüft `8f9bb6e`).

## Zusammenfassung

Die drei Befunde aus Versuch 8 sind behoben oder weitgehend behoben:

- **N1:** Ein Kanal aus „Zuletzt verwendet“ zeigt keine alte Zuschauerzahl mehr. Der Untertitel
  („Spiel · Titel“) bleibt vom Tag der Nutzung.
- **N2:** Ein Kanal, der in der geladenen Liste fehlt, fragt Twitch jetzt wirklich neu. Ein
  Kanal, der kurz nach einer Suche live geht, startet (übernommener Test).
- **N3:** Die Gegenproben über die Engine und mit Streamlink laufen jetzt in der regulären
  Suite. Nur die Profilbilder lädt `listed` weiter mit.

Die neue Merkliste für Offline-Kanäle ist richtig gebaut:

- **Wachstum:** begrenzt. Bei jedem Eintrag fallen Einträge heraus, die älter als 30 s sind.
- **Sperren:** Der `parking_lot`-Guard wird nie über ein `await` gehalten. Die Futures bleiben
  `Send`.
- **Reihenfolge:** Die geladene Liste geht vor. Ein gemerkter Kanal, der in einer späteren Liste
  live ist, startet sofort (gemessen).
- **Gilt je Kanal:** Ein anderer fehlender Kanal fragt neu (gemessen).
- **Ungültige Namen:** Sie fragen nie und kommen nicht in die Liste (gemessen).

Offen sind Kleinigkeiten:

- Gleichzeitige Starts bündeln den Abruf nicht. Die Merkliste übersteht eine Abmeldung (N1).
- Die Doku sagt „Twitch is asked“ ohne die Bedingung. Eigene Tests fehlen (N2).

## Prüfungen

| Prüfung | Ergebnis |
|---|---|
| `cargo fmt --all -- --check` | sauber |
| `cargo clippy --workspace --all-targets -- -D warnings` | sauber, 0 Warnungen |
| `cargo test --workspace` | 971 bestanden, 0 fehlgeschlagen, 12 ignoriert; kein wiremock-Ausfall in diesem Lauf |
| `npm run check` (in `ui/`) | 0 Fehler, 0 Warnungen (4518 Dateien) |
| `npm test` (in `ui/`) | 38 Dateien, 313 Tests bestanden |
| `review-tests/phase-5-attempt-9.rs` (vorübergehend als `crates/integrations/tests/review_phase5_v9.rs`) | 4 Gegenproben und 1 Messung bestanden, `rustfmt --check` und clippy sauber; danach entfernt |

Kein Zugriff auf Twitch, nur wiremock auf 127.0.0.1 mit Platzhalter-Zugangsdaten in einem
`MemoryStore`. Streamlink, Chatterino und Warp wurden nicht gestartet, der Browser ist ein
Stand-in. Die echte App wurde nicht gestartet.

## Kriterien

| Kriterium | Gewicht | Note | Begründung |
|---|---|---|---|
| Korrektheit & Robustheit | 30 % | 9.0 | Ein fehlender Kanal fragt frisch, ein spät live gegangener startet. Zweimal Enter nacheinander ergibt eine Anfrage. Die geladene Liste geht der Merkliste vor. Gleichzeitige Starts fragen doppelt; der Launcher ruft nicht gleichzeitig auf (N1). |
| Feature-Vollständigkeit | 20 % | 9.0 | Enter aus „Zuletzt verwendet“ tut, was *Enter opens* sagt. Ohne vorige Suche geht es. Keine alte Zuschauerzahl. Der alte Untertitel bleibt. |
| Sicherheit | 15 % | 9.0 | `listed` bleibt eng: gültiger Name, Live-Liste gefolgter Kanäle. Die Merkliste kann nur ablehnen, nie freigeben. Der Abruf läuft über den bestehenden Sitzungsweg. |
| Testqualität & Abdeckung | 15 % | 8.5 | Die Reviewer-Tests aus Versuch 8 sind unverändert übernommen, die Befund-Tests sind grün. Zur Merkliste hat der Autor keinen eigenen Test: kein Test für „je Kanal“, „geladene Liste geht vor“ oder das Ende nach 30 s (N2). |
| Codequalität & Architektur | 10 % | 9.0 | Klein und klar. Kein Guard über `await`. Das Aufräumen beim Einfügen hält die Karte klein. |
| Dokumentation | 10 % | 8.5 | `CHANGELOG.md` nennt die Bedingung („missing from the loaded list“). `docs/integrations.md:754-756` sagt ohne Bedingung, Twitch werde gefragt (N2). |

**Gewichtete Rechnung:** 0.30 × 9.0 + 0.20 × 9.0 + 0.15 × 9.0 + 0.15 × 8.5 + 0.10 × 9.0 +
0.10 × 8.5 = 2.70 + 1.80 + 1.35 + 1.275 + 0.90 + 0.85 = **8.875**, gerundet **8.9**.

## Prüfung der Offline-Merkliste

| Frage | Ergebnis |
|---|---|
| Wachstum | begrenzt: `retain` beim Einfügen (`twitch.rs:990`) entfernt Einträge älter als `inventory_ttl` (30 s). Es bleiben höchstens die Kanäle, die in den letzten 30 s offline bestätigt wurden, plus ein abgelaufener Rest bis zum nächsten Einfügen. |
| Sperren | Der Guard wird in `:976-980` sofort freigegeben. `:986` und `:989-991` laufen ohne `await`. Die Abrufe reihen sich hinter `fetching` auf (`common.rs:290-304`). |
| Zweimal Enter nacheinander | ein Abruf (übernommener Test `offline_kanal_sagt_es_und_fragt_nicht_bei_jedem_enter`; Gegenprobe) |
| Zweimal Enter gleichzeitig | zwei Abrufe, gemessen (N1). Der Launcher wartet mit dem nächsten Enter auf das vorige (`Launcher.svelte:60`). Wirkung nur bei Aufrufen von außen. |
| Kanal geht live | Steht er in der geladenen Liste (`cache.last()`, auch durch eine Suche oder den Abruf für einen anderen Kanal), startet er sofort, die Merkliste wird nicht gefragt (Gegenprobe). Sonst meldet er bis zu 30 s nach der Bestätigung „not live“, so dokumentiert. |
| Anderer fehlender Kanal | fragt neu, auch innerhalb von 30 s (Gegenprobe). Das ist eine Nutzerhandlung je Kanal und vertretbar. |
| Ungültiger Name | „is no Twitch channel“, kein Abruf, kein Eintrag (Gegenprobe) |
| Abruf schlägt fehl | Fehler, nichts öffnet, kein Eintrag (übernommener Test). `get_fresh` liefert anders als `get` keinen alten Stand; für eine Freigabe ist das richtig. |
| Abmelden, Anmelden | `cache.invalidate()` (`:630`, `:671`) leert die Merkliste nicht (N1) |

## Zu `refresh`

`item.badges.clear()` (`twitch.rs:1243`) entfernt nur die Zuschauerzahl. Die Suche setzt kein
anderes Abzeichen (`:859`). Kennung, Titel und Symbol bleiben. Der Untertitel „Spiel · Titel“
bleibt vom Tag der Nutzung, auch wenn die geladene Liste anderes zeigt (Gegenprobe
`refresh_laesst_den_alten_untertitel`). Die Doku nennt nur die Zuschauerzahl. Für eine Liste
zuletzt genutzter Dinge ist das vertretbar, deshalb ohne eigenen Befund.

## Status der Befunde aus Versuch 8

| Befund | Status |
|---|---|
| P5v8-N1 (alte Zuschauerzahl) | **weitgehend behoben**: Abzeichen entfernt, übernommener Test grün. Der Untertitel bleibt alt (siehe oben). |
| P5v8-N2 („frische“ Liste aus dem Cache) | **behoben**: `get_fresh` (`:985`), übernommener Test grün, CHANGELOG angepasst |
| P5v8-N3 (Tests, Profilbilder) | **teilweise**: Die Gegenproben über die Engine und mit Streamlink sind übernommen. `listed` lädt mit `fetch()` weiter die Profilbilder (`:815`). |

## Status der offenen Punkte aus Phase 5

| Befund | Status |
|---|---|
| P5v7-N1 bis N5 | offen, unverändert. `review_phase5_v6.rs` und `review_phase5_v7.rs` fehlen weiter. |
| P5v6-N1, N3, N4 | offen, unverändert |
| aus Versuch 4 und 3 | offen, unverändert, nicht berührt |

## Neue Befunde

### P5v9-N1 (Niedrig): Grenzen der Merkliste

`crates/integrations/src/twitch.rs:975-993`, `:630`, `:671`

- **Gleichzeitige Starts:** Zwei Starts desselben fehlenden Kanals zur selben Zeit fragen
  Twitch zweimal. Beide lesen die Merkliste, bevor einer eingetragen hat. `get_fresh` reiht die
  Abrufe auf, bündelt sie aber nicht (gemessen: 2 Abrufe, Messung
  `gleichzeitige_starts_fragen_zweimal`). Vorher bündelte `get` über die `fetching`-Sperre. Der
  Launcher selbst ruft nicht gleichzeitig auf. Treffen kann es Aufrufe von außen, etwa später
  über IPC.
- **Abmelden:** Die Merkliste übersteht Abmelden und Anmelden. Der Cache wird dort geleert, die
  Merkliste nicht. Ein Konto, das sich innerhalb von 30 s anmeldet, bekommt „not live“ für
  Kanäle, die ein anderes Konto nicht sah.

Vorschlag: Die Merkliste nach dem Erwerb der Abrufsperre noch einmal lesen, oder die Zeit des
letzten frischen Abrufs mit der Liste merken. Dazu `offline.lock().clear()` neben
`cache.invalidate()`.

### P5v9-N2 (Niedrig): Doku-Bedingung und eigene Tests

- `docs/integrations.md:754-756`: „started from there, Twitch is asked whether it is live now“.
  Gefragt wird nur, wenn der Kanal in der geladenen Liste fehlt. Steht er in einer bis zu 5 min
  alten Liste (`cache.last()`, `max_age` = 10 × 30 s), startet er ohne Frage. Dieses Verhalten
  bestand schon vorher, nur der neue Satz verschweigt es. `CHANGELOG.md` nennt die Bedingung
  richtig.
- Die Merkliste ist neu, ihr einziger Test ist der übernommene Reviewer-Test aus Versuch 8. Er
  wurde für das alte Verhalten geschrieben. Ein Test des Autors zu „je Kanal“, zu „geladene
  Liste geht vor“ und zum Ablauf nach 30 s fehlt. Die Gegenproben in
  `review-tests/phase-5-attempt-9.rs` lassen sich übernehmen; den Ablauf ließe eine einstellbare
  Zeit testen.

## Reviewer-Tests

`review-tests/phase-5-attempt-9.rs` (nach `crates/integrations/tests/review_phase5_v9.rs`):

- 4 Gegenproben:
  - die Merkliste gilt je Kanal, und die geladene Liste geht vor;
  - ein Kanal in der geladenen Liste fragt nicht;
  - ein ungültiger Name fragt nicht;
  - `refresh` lässt den alten Untertitel stehen.
- 1 Messung, die den heutigen Stand festhält: zwei gleichzeitige Starts ergeben zwei Abrufe
  (N1).

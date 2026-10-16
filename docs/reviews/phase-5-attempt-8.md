# Review Phase 5 – Nachtrag (Versuch 8): Twitch aus „Zuletzt verwendet“

**Note: 8.9 / 10** — BESTANDEN (Schwelle 8.5)

Geprüfter Stand: Branch `recent-and-panel`, Commit `8f9bb6e` (ein Commit auf `main` = `69904bb`).
Gegenstand ist der Twitch-Teil von `git diff main...recent-and-panel`:

- `crates/integrations/src/twitch.rs`: `actions(login)`, `listed` jetzt async,
  `TwitchProvider::refresh` und der neue Test;
- `docs/integrations.md` und `CHANGELOG.md`.

Den Engine- und Launcher-Teil (`Provider::refresh`, `recent_items`, `Launcher.svelte`) bewertet
[phase-2-attempt-14.md](phase-2-attempt-14.md). Vorheriger Bericht:
[phase-5-attempt-7.md](phase-5-attempt-7.md) (Note 8.7, geprüft `4371b32`).

Anlass (Auftraggeber): „der launcher startet auf enter und klcik noch den browser anstatt
streamlink, wenn ich nicht direkt mit tw als prefix starte, sonder mit zuletzt verwendet“.

## Zusammenfassung

**Beide Ursachen sind behoben, Ende zu Ende gemessen.** Die Gegenproben laufen über Engine,
Verlauf in SQLite (im Speicher) und `TwitchProvider` gegen wiremock:

1. **Alte Kopie.** Im Verlauf liegt eine Kopie mit „Seite öffnen“ als Enter, wie sie vor der
   Einstellung entstand. Die leere Eingabe zeigt den Kanal jetzt mit `watch` vorn. Mit
   `open_with = "streamlink"` startet Enter das Streamlink-Programm, der Browser bleibt zu.
   Gemessen mit `where.exe` als Stand-in, das sofort endet: Die Meldung „Streamlink ended (2)“
   kommt, der Browser-Stand-in hat keinen Aufruf.
2. **Leere Live-Liste.** Ohne eine Suche mit `tw` seit dem Start lädt Enter die Liste: genau ein
   Abruf von `streams/followed`, danach Kanal und Chat.

Nach dem Start steht die **frische** Kopie im Verlauf (`watch` vorn). Der Grund: `execute` nimmt
das Ergebnis aus dem Engine-Cache, und dort liegt die aufgefrischte Fassung. Eine alte Kopie würde
ohnehin nicht mehr stören, denn jede Anzeige frischt neu auf.

`actions(login)` fasst die Aktionen für Suche und `refresh` zusammen, ohne Verhaltensänderung in
der Suche (die bestehenden Tests sind grün). Die Ausnahme bleibt eng: Nur gefolgte Kanäle, die
live sind, mit einem gültigen Namen, gehen an Streamlink oder Chatterino. Der neue Netzabruf beim
Ausführen ändert daran nichts.

Offen sind Kleinigkeiten:

- Ein offline gegangener Kanal zeigt in der Liste weiter die alte Zuschauerzahl (N1).
- Die „frische Liste“ ist bis zu 30 s alt (N2).
- Testlücken und ein unnötiger Abruf (N3).

## Prüfungen

| Prüfung | Ergebnis |
|---|---|
| `cargo fmt --all -- --check` | sauber |
| `cargo clippy --workspace --all-targets -- -D warnings` | sauber, 0 Warnungen |
| `cargo test --workspace` | 958 bestanden, 0 fehlgeschlagen, 12 ignoriert (66 Suiten); kein wiremock-Ausfall in diesem Lauf |
| `npm run check` (in `ui/`) | 0 Fehler, 0 Warnungen (4517 Dateien) |
| `npm test` (in `ui/`) | 37 Dateien, 308 Tests bestanden |
| `review-tests/phase-5-attempt-8.rs` (vorübergehend als `crates/integrations/tests/review_phase5_v8.rs`) | 5 Gegenproben bestanden, 2 `befund_`-Tests schlagen wie erwartet fehl; danach entfernt |

Kein Zugriff auf Twitch, nur wiremock auf 127.0.0.1 mit Platzhalter-Zugangsdaten in einem
`MemoryStore`. Streamlink, Chatterino und Warp wurden nicht gestartet. Als „Streamlink“ lief
`where.exe` mit festen Argumenten. Die echte App wurde nicht gestartet.

## Kriterien

| Kriterium | Gewicht | Note | Begründung |
|---|---|---|---|
| Korrektheit & Robustheit | 30 % | 9.0 | Beide Ursachen behoben, Ende zu Ende gemessen, auch der Streamlink-Fall der Beschwerde. Offline: klare Meldung, kein Start. Liste nicht lesbar: nichts öffnet. Klein: Die „frische“ Liste kommt aus dem Cache (N2). |
| Feature-Vollständigkeit | 20 % | 9.0 | Enter aus „Zuletzt verwendet“ tut, was *Enter opens* sagt. Chat und Streamlink gehen ohne vorige Suche. Der Offline-Fall ist benannt. |
| Sicherheit | 15 % | 9.0 | `listed` prüft weiter Name und Mitgliedschaft in der Live-Liste gefolgter Kanäle, bevor ein Programm startet. Feste Argumente. Der Abruf läuft über den bestehenden Sitzungs- und Erneuerungsweg mit Sperre. `refresh` ändert nur die Aktionen und prüft den Namen (`valid_login`). |
| Testqualität & Abdeckung | 15 % | 8.5 | Der Test des Autors deckt `refresh`, Ausführen ohne Suche, Offline und einen ungültigen Namen ab. Er prüft aber nur `chat = "browser"`. Den Fall der Beschwerde (`open_with = "streamlink"`) und den Weg über die Engine prüft nur der Reviewer. |
| Codequalität & Architektur | 10 % | 9.0 | `actions()` beseitigt die Verdopplung zwischen Suche und `refresh`. `listed` ist kurz und klar, die Fehlermeldung ohne `{:?}` ist nach `valid_login` unbedenklich. |
| Dokumentation | 10 % | 8.5 | `docs/integrations.md:753-755` und `CHANGELOG.md` beschreiben das Verhalten. „looked up in a fresh one“ stimmt nur, wenn die Liste älter als 30 s ist (N2). |

**Gewichtete Rechnung:** 0.30 × 9.0 + 0.20 × 9.0 + 0.15 × 9.0 + 0.15 × 8.5 + 0.10 × 9.0 +
0.10 × 8.5 = 2.70 + 1.80 + 1.35 + 1.275 + 0.90 + 0.85 = **8.875**, gerundet **8.9**.

## Prüfung im Einzelnen

| Frage | Ergebnis |
|---|---|
| Wird beim Start aus „Zuletzt verwendet“ eine alte Kopie gespeichert? | nein: `History::recent(1)` hat nach dem Start `watch` vorn (Gegenprobe). Selbst eine alte Kopie würde die nächste Anzeige auffrischen. |
| `refresh` bei `open_with = "streamlink"` ohne gefundenes Streamlink | „Seite öffnen“ vorn, wie in der Suche (`combined()`); das ist richtig |
| `refresh` lässt Kennung, Titel, Untertitel, Symbol | ja (Gegenprobe) |
| Kanal nicht in `cache.last()` | `inventory()`: neuer Abruf, wenn die Liste älter als 30 s ist, sonst der Cache (N2) |
| Offline-Kanal | „<name> is not live right now“. Ein zweites Enter innerhalb von 30 s fragt Twitch nicht erneut (Gegenprobe: ein Abruf für zwei Versuche). |
| Liste nicht lesbar (503) | Fehler, nichts öffnet (Gegenprobe) |
| Laufzeit beim Ausführen | Ist die Liste nicht im Cache, wartet Enter auf den Abruf: höchstens einmal je Stunde `validate`, die Seiten von `streams/followed`, die Profilbilder (`users`); jede Anfrage mit 10 s Grenze. Danach kommt bei Streamlink die Wartezeit von 5 s. `ACTION_TIMEOUT` (60 s) reicht im Normalfall weit. Läuft sie ab, während `listed` noch wartet, ist nichts gestartet; der Abbruch ist sauber. |
| Gleichzeitige Suche und Enter | `Cache::get` bündelt die Abrufe (`fetching`-Sperre), kein doppelter Abruf |
| Angemeldet? Abgelehntes Token? | Derselbe `session`/`fetch`-Weg wie die Suche, mit Guard und Erneuerung; nichts Neues |

## Status der offenen Punkte aus Phase 5

| Befund | Status |
|---|---|
| P5v7-N1 (Pfad-Schreibweise bei laufendem Chatterino) | offen, unverändert |
| P5v7-N2 (Karte schweigt, wenn Gewähltes fehlt) | offen, unverändert |
| P5v7-N3 (Ablauf: Chat hinter Streamlink, Hinweis im Launcher, oberstes Fenster, Reihenfolge) | offen, unverändert |
| P5v7-N4 (Tests: Startargumente, Streamlink mit Chat; Reviewer-Tests aus Versuch 6 nicht übernommen) | offen: `review_phase5_v6.rs` und `review_phase5_v7.rs` fehlen weiter |
| P5v7-N5 (Doku: Roadmap-Inventar, Zweck von `streamlink`, Tab durch `--activate`) | offen, unverändert |
| P5v6-N1, N3, N4 | offen, unverändert |
| aus Versuch 4 und 3 (P5v4-N1 bis N3, P5v3-N2, gleichzeitige Gitea-Besitzer, Komodo gegen den Cache) | offen, unverändert, nicht berührt |

## Neue Befunde

### P5v8-N1 (Niedrig): Ein Kanal aus „Zuletzt verwendet“ sieht live aus, auch wenn er es nicht ist

`crates/integrations/src/twitch.rs:1218-1223`

Die Kopie im Verlauf trägt die Zuschauerzahl als Abzeichen und „Spiel · Titel“ als Untertitel,
beides vom Tag der Nutzung. `refresh` ersetzt nur die Aktionen. Ein Kanal, der seit Tagen offline
ist, zeigt also „1,234 viewers“. Erst Enter meldet „is not live right now“. Gemessen
(`befund_p5v8_n1_offline_kanal_zeigt_keine_alte_zuschauerzahl`). Die Liste ist dort schon
geladen, und der Kanal fehlt in ihr.

Vorschlag: `refresh` ist synchron, kann aber `cache.last()` lesen.

- Steht der Kanal darin: Zuschauerzahl und Untertitel aktualisieren.
- Fehlt er: das Abzeichen entfernen oder „offline“ zeigen.
- Ohne geladene Liste: das Abzeichen weglassen.

### P5v8-N2 (Niedrig): Die „frische“ Liste kommt aus dem Cache

`crates/integrations/src/twitch.rs:962-966`, `CHANGELOG.md:10`, `docs/integrations.md:753-755`

Fehlt der Kanal in `cache.last()`, ruft `listed` `inventory()` auf. Das liefert die Liste aus dem
Cache, solange sie jünger als `inventory_ttl` (30 s) ist. Ein Kanal, der kurz nach einer Suche
live geht, heißt in dieser Zeit „is not live right now“, obwohl Twitch ihn schon meldet. Doku und
CHANGELOG versprechen eine frische Liste. Gemessen
(`befund_p5v8_n2_fehlender_kanal_wird_in_einer_frischen_liste_gesucht`).

Die Wirkung ist gering, weil das Fenster nur 30 s lang ist. Abhilfe ist eins von beiden:

- `cache.get_fresh` nehmen, wenn der Kanal fehlt. Das kostet einen Abruf je Enter auf einen
  Offline-Kanal und ist nur eine Nutzerhandlung.
- Den Text anpassen.

### P5v8-N3 (Niedrig): Tests und ein unnötiger Abruf

- Der Test des Autors
  (`a_recent_channel_gets_todays_actions_and_works_without_a_search`, `twitch.rs:2024`) prüft nur
  `chat = "browser"`. Ungeprüft beim Autor bleiben:
  - der Fall der Beschwerde, `open_with = "streamlink"` mit gefundenem Streamlink;
  - der Weg über die Engine: Verlauf, `recent_items`, `refresh`, `execute`, `record`.

  Beides decken die Gegenproben in `review-tests/phase-5-attempt-8.rs` ab; sie lassen sich
  übernehmen.
- `listed` lädt mit der Liste auch die Profilbilder (`load_avatars`, ein Abruf von `users` je 100
  neue Kanäle). Für die Prüfung beim Ausführen braucht es sie nicht, sie verlängern nur das
  Warten auf Enter. Für die nächste Suche sind sie dann schon da, deshalb nur Politur.

## Reviewer-Tests

`review-tests/phase-5-attempt-8.rs` (nach `crates/integrations/tests/review_phase5_v8.rs`):

- 5 Gegenproben:
  - Ende zu Ende über die Engine, mit Chat im Browser;
  - Ende zu Ende mit Streamlink (`where.exe` als Stand-in, nur unter Windows);
  - Offline-Kanal mit einem Abruf für zwei Versuche;
  - Liste nicht lesbar;
  - `refresh` ersetzt nur die Aktionen.
- 2 `befund_`-Tests: N1, N2.

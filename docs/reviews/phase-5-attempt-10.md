# Review Phase 5 – Nachtrag (Versuch 10): Twitch mit Cavea, eine Einstellung je Öffnungsweg, Client-ID aus Vault

**Note: 8.6 / 10** — BESTANDEN (Schwelle 8.5)

Reviewer: unabhängiger Review-Agent (Reasoning *high*), eigener Git-Worktree.

Geprüfter Stand: Commit `571bee8` auf Branch `claude/project-thread-cvy8ts` (PR #21 nach `dev`).
Gegenstand ist genau `git diff origin/dev...571bee8` (31 Dateien, +1065/−122):

- `crates/core/src/model.rs`: neues Feld `Item.gestures` (`Gestures`), `Item::retain_actions`;
  `engine.rs` und `history.rs` verwerfen Aktionen nur noch darüber;
- `crates/integrations/src/twitch.rs`: Öffner Cavea (`find_cavea`, `run_cavea`, Aktion `cavea`),
  `action_for`/`gestures`, `resolve_client_id` für Liste, Erneuerung, Anmelden und Abmelden;
- `crates/config`: `TwitchPlayer::Cavea`, `client_id` optional, `ctrl_enter`, `shift_enter`,
  `click`, `middle_click`, `cavea`; Standardpfad `windows/scry/oauth` (`CLIENT_ID`);
  Schema neu erzeugt; angepasster übernommener Test `crates/secrets/tests/review_phase1_v3.rs`;
- `app/src/commands.rs`: `TwitchState.cavea` (nur aus dem Diff beurteilt);
- Oberfläche: `logic.ts` (`gestureAction`, `runTarget`, `actionKeys`), `Launcher.svelte`,
  `ResultRow.svelte` (Mittelklick), `ActionPanel.svelte`, Einstellungen (Labels mit
  `unset`-Text, Meldungen, Twitch-Karte);
- Doku: `docs/configuration.md`, `docs/integrations.md`, `docs/launcher.md`,
  `docs/architecture.md`, `CHANGELOG.md`.

Vorheriger Bericht: [phase-5-attempt-9.md](phase-5-attempt-9.md) (Note 8.9, geprüft `c7d3332`).

## Zusammenfassung

Der Auftrag ist vollständig umgesetzt, und die Umsetzung ist richtig:

- **Cavea:** *In Cavea öffnen* startet `Cavea.exe --kanal <login>`, Enter kann Cavea öffnen,
  dann ohne zweiten Chat. Die Argumente passen zu Cavea (`Startbefehl` liest `--kanal <login>`,
  ein laufendes Cavea übernimmt über seine Pipe). Die Ausnahme bleibt eng wie bei Streamlink.
- **Je Öffnungsweg eine Einstellung:** Enter (`open_with`), Strg+Enter, Umschalt+Enter, Klick
  und Mittelklick. Die Zuordnung Weg → Aktion ist in **allen 36 Kombinationen** aus Enter, Chat
  und gefundenen Programmen richtig: Jede Geste nennt eine vorhandene Aktion, und diese startet
  das versprochene Programm mit den versprochenen Argumenten (gemessen mit aufzeichnenden
  Stand-in-Programmen). Fehlt ein Programm, öffnet der Browser.
- **`Item.gestures`** ist sauber im Kern verankert: Wo Aktionen fallen (Prüfung der Engine,
  Nur-Lesen, „Zuletzt verwendet“, Verlauf), fallen die Gesten darauf mit (gemessen). Der
  Launcher fällt bei einer unbekannten ID auf die alte Vorgabe zurück. Die Rückfrage riskanter
  Aktionen erzwingt weiter die Engine, auch bei einem Klick auf eine Geste (gemessen).
- **Client-ID aus Vault:** leeres `client_id` liest `apps/windows/scry/oauth/CLIENT_ID`, steht
  in der App-Liste für Castellan und wird bei jeder Anfrage neu gelesen (gemessen). Ein
  ungültiger Wert geht nie hinaus, ein fehlender Eintrag meldet nicht ab (gemessen).

Ein spürbarer Mangel liegt in den Tests:

- **M1:** Die Test-Konstruktoren suchen Cavea auf dem Rechner. Auf einem Rechner mit
  installiertem Cavea – also gerade beim Auftraggeber – schlagen fünf reguläre Tests fehl
  (gemessen mit einem `Cavea.exe` im PATH).

Dazu kommen Kleinigkeiten:

- **N1:** `SECURITY.md` und das Roadmap-Inventar kennen Cavea nicht; die Suchreihenfolge ist
  falsch beschrieben.
- **N2:** Die Meldung zu einer ungültigen Client-ID nennt nicht ihre Herkunft; ein von Hand
  geschriebenes `client_id = ""` verwirft den Eintrag.
- **N3:** Lücken in den Tests des Autors.

## Prüfungen

| Prüfung | Ergebnis |
|---|---|
| `cargo fmt --all -- --check` | sauber |
| `cargo clippy --workspace --exclude scry-app --all-targets -- -D warnings` | sauber, 0 Warnungen |
| `cargo test --workspace --exclude scry-app` | 850 bestanden, 0 fehlgeschlagen, 1 ignoriert |
| dieselben Tests von `scry-integrations` mit einer leeren Datei `Cavea.exe` vorn im PATH | **5 fehlgeschlagen** (M1): `twitch::tests::lists_the_live_followed_channels`, `streamlink_plays_only_listed_channels`, `a_recent_channel_gets_todays_actions_and_works_without_a_search`, `review_phase5_v8::zuletzt_verwendet_ueber_die_engine_fuehrt_die_heutige_aktion_aus`, `refresh_ersetzt_nur_die_aktionen` |
| `npm ci`, `npm run check` (in `ui/`) | 0 Fehler, 0 Warnungen (4527 Dateien) |
| `npm test` (in `ui/`) | 43 Dateien, 365 Tests bestanden |
| `review-tests/phase-5-attempt-10.rs` (vorübergehend als `crates/integrations/tests/review_phase5_v10.rs`) | 9 bestanden (7 Gegenproben, davon 2 nur auf Unix, und 1 Messung), `rustfmt --check` und clippy sauber; danach entfernt |
| `review-tests/phase-5-attempt-10.test.ts` (vorübergehend als `ui/src/review/phase-5-attempt-10.test.ts`) | 4 Gegenproben bestanden, `npm run check` sauber; danach entfernt |
| `scry-app` (`app/src/commands.rs`) | nicht baubar auf Linux (GTK/MinGW), aus dem Diff beurteilt: zusätzliches Feld `cavea` aus `find_cavea`, passend zu `TwitchState` in `ipc.ts` |

Kein Zugriff auf Twitch oder Vault: Alle Server sind wiremock-Instanzen auf 127.0.0.1, alle
Zugangsdaten Platzhalter in einem `MemoryStore`. Cavea, Streamlink und Chatterino wurden nicht
gestartet; an ihrer Stelle liefen Shell-Skripte, die ihre Argumente aufschreiben. Die echte App
wurde nicht gestartet. Die Windows-Fassung der Reviewer-Tests ist nicht übersetzt (kein MinGW);
die Unix-Teile sind mit `#[cfg(unix)]` abgegrenzt.

## Kriterien

| Kriterium | Gewicht | Note | Begründung |
|---|---|---|---|
| Korrektheit & Robustheit | 30 % | 9.0 | Zuordnung in allen 36 Kombinationen richtig, keine doppelten Aktions-IDs, Rückfall auf den Browser. Gesten überleben Engine, Nur-Lesen, Verlauf und „Zuletzt verwendet“ richtig. Client-ID: nichts Ungültiges geht hinaus, kein Abmelden bei fehlendem Eintrag, neuer Wert gilt sofort. Abzug: Die Testsuite hängt vom Rechner ab (M1). Ein gültig aussehender, aber falscher Wert in Vault meldet weiter bei der Erneuerung ab (P5v6-N1, jetzt wahrscheinlicher). |
| Feature-Vollständigkeit | 20 % | 9.0 | Alle drei Punkte des Auftrags: Cavea als Öffner auch für Enter, fünf Wege mit je eigener Einstellung (Klick neu), Client-ID über die gemeinsame Regel samt App-Liste. Alt+1–9 folgt Enter und ist so dokumentiert. Grenze der Regel „gleiches Programm wie Enter → Enter samt Chat“: Mit Chat lässt sich kein Weg auf „nur die Seite“ legen, obwohl die Aktion existiert; dokumentiert, daher ohne Befund. |
| Sicherheit | 15 % | 9.0 | Cavea: nur konfigurierte `.exe` mit absolutem Pfad, PATH nur mit absoluten Einträgen, feste Argumente als getrennte argv, Login aus `a-z0-9_` (kein führendes `-`), nur Kanäle der aktuellen Liste (gemessen: ungültige und ungelistete Namen starten nichts, auch nicht über Enter). Client-ID vor jedem Senden geprüft (CRLF-Wert abgelehnt, nicht in der Meldung). Die Rückfrage riskanter Aktionen bleibt in der Engine. Die fehlende Nennung in `SECURITY.md` zählt unter Doku (N1). |
| Testqualität & Abdeckung | 15 % | 7.5 | Gute neue Tests: Modell, Provider (Zuordnung, Cavea, Rückfall, Client-ID), Konfiguration, Launcher-Logik, Klick/Mittelklick/Strg/Umschalt, Aktionsmenü, Einstellungsseite. Aber fünf reguläre Tests schlagen auf einem Rechner mit Cavea fehl (M1). Es fehlen Tests für die Verdrahtung von `retain_actions` in Engine und Verlauf, die Negativwege der Client-ID und den Mittelklick-`mousedown` (N3). |
| Codequalität & Architektur | 10 % | 8.5 | `Gestures` ist allgemein, klein und an einer Stelle (`retain_actions`) mit den Aktionen verbunden. Die Launcher-Logik besteht aus reinen Funktionen. `action_for` ist kurz und vollständig. Abzug: Ein als Test-Konstruktor dokumentiertes `with_programs` sucht Programme auf dem System (Ursache von M1). Die Namen `with_players`/`with_programs` sind leicht verwechselbar. |
| Dokumentation | 10 % | 8.0 | Diese Dateien sind sorgfältig nachgeführt: `configuration.md` (Tabelle, Regel), `integrations.md` (Gesten, Cavea, Standardpfad), `launcher.md`, `architecture.md`, `CHANGELOG.md`, Modul- und Feldkommentare, Schema. Abzug: Die Ausnahme in `SECURITY.md` und das Roadmap-Inventar fehlen; die Suchreihenfolge ist an drei Stellen umgekehrt beschrieben (N1). |

**Gewichtete Rechnung:** 0.30 × 9.0 + 0.20 × 9.0 + 0.15 × 9.0 + 0.15 × 7.5 + 0.10 × 8.5 +
0.10 × 8.0 = 2.70 + 1.80 + 1.35 + 1.125 + 0.85 + 0.80 = **8.625**, gerundet **8.6**.

## Prüfung der Zuordnung Öffnungsweg → Aktion

| Frage | Ergebnis |
|---|---|
| Gleiches Programm wie Enter | Enters Aktion: `watch` (mit Chat, außer bei Cavea) oder `open` (`twitch.rs:697-699`) |
| Anderes Programm | nur der Kanal dort: `browser`, `streamlink` oder `cavea` (`:700-704`) |
| Programm fehlt | der Browser: `player()` (`:674-680`); die gelieferte ID (`open` oder `browser`) existiert in jedem Fall |
| Enter auf Cavea | `watch` startet Cavea ohne Chat; keine zusätzliche Aktion `cavea`, da gleichbedeutend (`:1045-1054`, `:1164-1166`) |
| Jede gesetzte Geste nennt eine Aktion des Ergebnisses | ja, in allen 36 Kombinationen (Reviewer-Test `jede_geste_oeffnet_das_versprochene_programm_in_allen_kombinationen`), dazu die genaue Wirkung: Browser-Aufrufe, `streamlink <url> best`, `cavea --kanal somestreamer`, `chatterino --activate t:somestreamer` |
| Doppelte Aktions-IDs | keine (gemessen) |
| „Zuletzt verwendet“ | `refresh` setzt Aktionen **und** Gesten neu (`:1414-1415`). Eine alte Kopie ohne Gesten bekommt die heutigen. Nach dem Ausführen speichert der Verlauf die Kopie mit Gesten (gemessen über Engine und Verlauf). |
| Aktionen fallen in der Engine | `sanitize` (`engine.rs:1114`), Liste „Zuletzt verwendet“ (`:1246`) und `History::record` (`history.rs:179`) gehen über `retain_actions`. Gemessen mit einem entfernten Provider im Nur-Lesen-Modus: Gesten auf `launch`, `stop` (gefährlich) und `restart` (Änderung) fallen, die auf `copy-url` bleibt. Im Verlauf bleiben nur sichere Aktionen und ihre Gesten. |
| Launcher ohne Gesten | wie vorher: Klick = erste Aktion, Strg/Umschalt+Enter = zweite/dritte, Mittelklick nichts, Alt+1–9 = erste Aktion |
| Launcher mit unbekannter ID | Vorgabe des Wegs (`logic.ts:64-70`), wie die Engine |
| Rückfrage | Ein Klick auf eine Geste mit einer Änderungsaktion fragt nach. Das folgende Enter bestätigt **diese** Aktion mit Token, nicht die erste (gemessen). Die Pflicht zum Token liegt in der Engine (`engine.rs:464-468`). |
| Mittelklick | nur Taste 1 (`auxclick`). `mousedown` mit Taste 1 verhindert das Scrollen per Mausrad, Taste 0 nicht (gemessen). Rechte und Zurück-Taste lösen nichts aus. |
| Aktionsmenü | Strg+↵/Umschalt+↵ stehen an den Aktionen, die sie ausführen, auch nach dem Filtern (gemessen) |

## Prüfung der Client-ID

| Fall | Ergebnis |
|---|---|
| Eigener Wert | gewinnt, getrimmt (Test des Autors) |
| Feld leer | Standardeintrag `apps/windows/scry/oauth/CLIENT_ID`, bei jeder Abfrage gelesen: Ein neuer Wert steht bei der nächsten Abfrage im Header `Client-Id` (gemessen) |
| Ungültiger Wert im Tresor (`cid123\r\nX-Evil: 1`) | Konfigurationsfehler, **keine** Anfrage an Twitch, auch nicht bei fälliger Erneuerung; der Wert steht nicht in der Meldung; die Anmeldung bleibt (gemessen) |
| Eintrag fehlt | Code `missing`, Meldung nennt Eintrag und Vault-Quelle, keine Anfrage, die Anmeldung bleibt (gemessen) |
| Anmelden ohne Client-ID | `missing`, keine Anfrage (gemessen) |
| Abmelden ohne Client-ID | kein Widerruf, der Eintrag wird gelöscht (gemessen) |
| App-Liste | nennt den Eintrag nur bei leerem Feld und eingeschaltetem Eintrag (gemessen) |
| Oberfläche | Platzhalter „Standard“ mit dem Eintrag, Leeren schreibt `null` |
| `client_id = ""` von Hand | verwirft den ganzen Eintrag mit Fehler (N2, Messung) |

## Status früherer Befunde (soweit vom Diff berührt)

| Befund | Status |
|---|---|
| P5v5-N4 (`SECURITY.md` kannte die Programm-Ausnahme nicht) | für Streamlink und Chatterino behoben; für Cavea wieder offen (N1) |
| P5v6-N1 (eine falsche `client_id` löscht eine gültige Anmeldung) | **unverändert, jetzt wahrscheinlicher:** Die Client-ID kann sich nun außerhalb von Scry ändern (Vault → Castellan). Ein gültig aussehender, aber anderer Wert führt bei der nächsten Erneuerung zur 400 und löscht die Anmeldung. Ein fehlender oder ungültiger Eintrag löscht nichts (Gegenproben). |
| P5v6-N4 (Programme nur beim Aufbau gesucht) | gilt jetzt auch für Cavea: Nach einer Installation hilft erst ein Neuladen |
| P5v7-N2 (gewählt, aber nicht gefunden: die Karte schweigt) | gilt jetzt auch für Cavea. Steht Enter oder eine Geste auf Cavea und fehlt Cavea, öffnet still der Browser; das Feld zeigt nur „Wird automatisch gesucht“. |
| P5v7-N5 (Roadmap-Inventar) | erweitert: Cavea fehlt ebenfalls (N1) |
| P5v9-N1, P5v9-N2 | nicht berührt, offen |
| P5v7-N1, N3, N4, P5v6-N3, aus Versuch 3 bis 5 | nicht berührt, offen. Die Reviewer-Tests aus Versuch 6 und 7 sind weiter nicht übernommen. |

## Neue Befunde

### P5v10-M1 (Mittel): Die Tests hängen davon ab, ob Cavea installiert ist

`crates/integrations/src/twitch.rs:614` (`with_programs` ruft `find_cavea`), betroffen
`twitch.rs:1746`, `:2024`, `:2277`, `crates/integrations/tests/review_phase5_v8.rs:187`, `:284`

- **Ursache:** `Twitch::with_programs`, laut Kommentar ein Konstruktor für Tests („Cavea is
  looked for“), und damit auch `with_endpoints` suchen Cavea auf dem echten System: im PATH, in
  `%ProgramFiles%\Cavea` und in `%LOCALAPPDATA%\Programs\Cavea`. Wird Cavea gefunden, steht in
  jedem Ergebnis die Aktion `cavea`.
- **Wirkung:** Fünf reguläre Tests vergleichen die Aktionsliste genau
  (`["open", "chat", "copy-url"]`, `["watch", "browser", "chat", "copy-url"]` …). Sie schlagen
  auf jedem Rechner fehl, auf dem Cavea installiert ist. Das MSI legt Cavea rechnerweit nach
  `Program Files\Cavea`; sichtbar ist es also für jedes Konto.
- **Gemessen:** Mit einer leeren Datei `Cavea.exe` vorn im PATH scheitern genau diese fünf Tests.
- **Wen es trifft:**
  - den Rechner des Auftraggebers, auf dem Cavea läuft, bei den Prüfungen vor jedem Commit
    (`cargo test --workspace`);
  - den selbst gehosteten Windows-Runner der CI, falls dort Cavea installiert ist (nicht
    geprüft).
- **Vorher:** Für Chatterino gab es dieselbe Suche schon. Dessen Fund ändert die Aktionsliste
  aber nicht.

Vorschlag: Die Test-Konstruktoren suchen nichts. Nur `Twitch::new` ruft `find_cavea`, und
`with_programs` übergibt `cavea: None`. Oder die betroffenen Tests nutzen `with_players`. Ein
Test, der das festhält, ist mit einem eigenen PATH möglich: `find_program_in` nimmt den PATH als
Argument.

### P5v10-N1 (Niedrig): Doku zur Cavea-Ausnahme und zur Suchreihenfolge

- **`SECURITY.md:21-27`:** „One provider starts a program itself“ nennt Streamlink und
  Chatterino mit ihren festen Argumenten, nicht Cavea (`Cavea.exe --kanal <channel>`, nur Kanäle
  der aktuellen Liste). Genau diese Lücke war für Streamlink Befund P5v5-N4.
- **`docs/roadmap.md:47`:** Das Inventar nennt für Twitch „open in Streamlink“, nicht Cavea
  (vgl. P5v7-N5).
- **Suchreihenfolge:** Code und Feldkommentar sagen „konfiguriert, sonst PATH, sonst
  Installationsordner“ (`twitch.rs:470-489`, `:537-544`, Schema). Umgekehrt beschrieben ist sie
  an drei Stellen:
  - `docs/integrations.md:847-848`: zuerst `%ProgramFiles%\Cavea`, `%LOCALAPPDATA%\…`, dann
    PATH;
  - die Hilfe in `ui/src/settings/labels.ts:204`: „im Installationsordner oder im PATH“;
  - `CHANGELOG.md:10`.

  Bei zwei Fundstellen startet also ein anderes Cavea, als die Doku erwarten lässt.
  `%ProgramFiles(x86)%\Cavea` ist nirgends genannt.

### P5v10-N2 (Niedrig): Client-ID – Herkunft in der Meldung, leerer Text von Hand

- **Meldung ohne Herkunft:** Steht im Standardeintrag ein ungültiger Wert, sagt
  `twitch.rs:1620-1623` nur „The Client ID is no Twitch Client ID“. Wer in den Einstellungen
  nachsieht, findet ein leeres Feld. Die Meldung sollte den Eintrag
  `apps/windows/scry/oauth/CLIENT_ID` nennen, wenn der Wert von dort kommt (ohne den Wert).
- **`client_id = ""` von Hand:** `docs/configuration.md:493` sagt „Empty reads the standard
  entry“, und `resolve_client_id` (`twitch.rs:1610-1614`) liest bei leerem Text den Standard. Die
  Prüfung `media.rs:157-170` verwirft den ganzen Eintrag dagegen mit `twitch-client-id`
  (Messung `messung_ein_leerer_text_bei_client_id_verwirft_den_eintrag`). Die Oberfläche schreibt
  beim Leeren `null`; betroffen sind nur Hand-Änderungen. Bei `token_id` verhält es sich
  genauso. Vorschlag: Leere oder nur aus Leerzeichen bestehende Texte wie „nicht gesetzt“
  behandeln, oder in der Doku „weglassen“ statt „empty“ schreiben.

### P5v10-N3 (Niedrig): Lücken in den Tests des Autors

- **Engine und Verlauf:** Die Verdrahtung von `retain_actions` in `sanitize`, in der Liste
  „Zuletzt verwendet“ und in `History::record` prüft nur der Modelltest
  `dropping_an_action_resets_the_gestures_that_named_it`. Ein Rückbau auf `actions.retain`
  bliebe unbemerkt.
- **Client-ID:** Kein Test zeigt,
  - dass ein fehlender oder ungültiger Eintrag keine Anfrage auslöst und die Anmeldung
    behält,
  - wie sich Anmelden und Abmelden ohne Client-ID verhalten,
  - dass ein neuer Wert ohne Neustart gilt (so in der Modul-Doku zugesagt).
- **Mittelklick:** Das `preventDefault` bei `mousedown` mit Taste 1 ist ohne Test.
- **Stand-in für Cavea:** Das ist das Testprogramm selbst (`current_exe`, `twitch.rs:2324-2326`).
  Es beobachtet nichts vom Start; die Argumente prüft nur `cavea_command`. Zudem startet es die
  Testsuite mit fremden Argumenten, was nur dank der Ablehnung durch libtest folgenlos bleibt.

Die Reviewer-Tests in `review-tests/phase-5-attempt-10.rs` und `.test.ts` decken diese Punkte ab
und lassen sich übernehmen.

## Was für 8.5 fehlt

Bestanden, aber mit verbleibenden Punkten:

- **Vor dem Merge empfohlen:** M1 beheben. Sonst schlägt `cargo test --workspace` auf dem
  Rechner des Auftraggebers fehl und womöglich die Windows-CI.
- **Danach (Politur, kein weiterer Nachtrags-Review nötig):**
  - N1: `SECURITY.md`, Roadmap-Inventar, Suchreihenfolge;
  - N2: Herkunft in der Meldung, leerer Text;
  - N3: die Reviewer-Tests übernehmen.

## Reviewer-Tests

`review-tests/phase-5-attempt-10.rs` (nach `crates/integrations/tests/review_phase5_v10.rs`):

- Gegenproben:
  - alle 36 Kombinationen aus Enter, Chat und gefundenen Programmen: Jede Geste nennt eine
    vorhandene Aktion und startet das versprochene Programm (nur Unix);
  - Cavea startet nur für Kanäle der Liste und mit genau `--kanal <login>` (nur Unix);
  - „Zuletzt verwendet“ über Engine und Verlauf bekommt die heutigen Gesten;
  - die Engine nimmt Gesten verworfener Aktionen mit (entfernt, Nur-Lesen, Verlauf);
  - ein ungültiger Wert im Standardeintrag wird nicht gesendet;
  - ein fehlender Eintrag löscht keine Anmeldung (dazu Anmelden und Abmelden ohne Client-ID);
  - ein neuer Wert gilt sofort;
  - die App-Liste nennt den Eintrag.
- 1 Messung: `client_id = ""` verwirft den Eintrag (N2).

`review-tests/phase-5-attempt-10.test.ts` (nach `ui/src/review/phase-5-attempt-10.test.ts`),
4 Gegenproben:

- Mittelklick in der Ergebniszeile (`mousedown`, `auxclick`, andere Tasten);
- Rückfrage bei einem Klick auf eine Geste mit riskanter Aktion;
- Tasten im gefilterten Aktionsmenü;
- Auswahl je Öffnungsweg samt Platzhalter des Standardeintrags in der Twitch-Karte.

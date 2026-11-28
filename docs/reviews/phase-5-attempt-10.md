# Review Phase 5 – Nachtrag (Versuch 10): Twitch-Erneuerung übersteht das Ende der Suche

**Note: 8.8 / 10** — BESTANDEN (Schwelle 8.5)

Geprüfter Stand: Branch `fix/twitch-renewal`, Commit `fb237a4` („Twitch: a token renewal
survives the end of the search“). Gegenstand ist `git show fb237a4`:

- `crates/integrations/src/twitch.rs`: neuer `Renewer` (`:515-586`) mit Kontext, `id`-Client,
  Ziel, Client-ID und der Sperre je Anmeldung. `Twitch::session` (`:708-737`) startet ihn in
  einem eigenen tokio-Task und wartet auf ihn. Bei 400/401 auf die Erneuerung liest `renew` den
  Eintrag noch einmal, bevor er gelöscht wird (`:568-582`). Dazu zwei neue Unit-Tests
  (`:1689-1754`).
- `CHANGELOG.md:5-12`.

Vorheriger Bericht zu Phase 5: [phase-5-attempt-9.md](phase-5-attempt-9.md) (Note 8.9, geprüft
`c7d3332`).

## Zusammenfassung

Die Ursachenanalyse ist schlüssig und am Code belegt. Der Fix trifft sie richtig.

- **Abbruchstellen:** Die Suche startet jeden Anbieter in einem eigenen Task. Sie bricht ihn bei
  der nächsten Taste ab (`crates/core/src/engine.rs:913-916`) und ebenso nach dem Zeitlimit
  (`:918`, `:938-940`). Das Zeitlimit liegt standardmäßig bei 1.5 s
  (`crates/config/src/model.rs:253`), dazu kommen 120 ms Entprellung.
- **Wie es zur Abmeldung kam:** Der Access-Token lebt rund 4 h. Die erste Suche danach erneuert
  ihn, und beim Tippen kommt die nächste Taste oft, solange die Anfrage an `id.twitch.tv`
  unterwegs ist. Die alte `renew` wurde dann mitten im `await` fallen gelassen. Twitch hatte den
  Refresh-Token da schon verbraucht, das neue Paar war verloren. Die nächste Erneuerung bekam
  400 und löschte den Eintrag.
- **Andere Wege, die das neue Paar verlieren könnten, sind ausgeschlossen:** Es gibt keinen
  zweiten Schreibweg. Ein POST wird nie wiederholt (`crates/net/src/client.rs:271-285`), also
  verbraucht keine Wiederholung den Token.
- **Belegt:** Beide neuen Tests des Autors scheitern gegen den Stand vor dem Commit (`fb237a4~1`)
  und bestehen danach. Das wurde in einem getrennten Arbeitsbaum geprüft.

Der neue Task hält die Sperre selbst. Damit wartet jeder andere Nutzer der Sperre auf die
verwaiste Erneuerung:

- Abmelden (`sign_out`, `:1462-1490`): Es widerruft dann das *neue* Paar und löscht den Eintrag.
  Die Erneuerung schreibt nichts zurück (Gegenprobe).
- Anmelden (`finish_sign_in`, `:1424-1426`).
- Die Verbindungsprüfung (eigene Instanz).
- Eine nach dem Speichern der Einstellungen neu gebaute Instanz: Sie übernimmt das Paar der
  alten, ohne Twitch erneut zu fragen (Gegenprobe).
- Sechs abgebrochene Suchen hintereinander erneuern genau einmal (Gegenprobe).

Offen sind Kleinigkeiten:

- Endet die Suche *nach* der Erneuerung, aber bevor der Aufrufer weiterläuft, gehen zwei
  Nebenwirkungen verloren: das Zurücksetzen von `validated` und das Leeren des Caches (N1).
- Schlägt das Schreiben in den Credential Manager fehl, ist das Paar verloren. Ein Lesefehler
  nach einer 400 löscht den Eintrag. Ein Löschen protokolliert der Code nur auf `debug` (N2).
- `CHANGELOG.md` nennt die Kommandozeile als möglichen zweiten Erneuerer, `scryctl` kennt
  Twitch aber nicht. `docs/integrations.md` ist nicht angepasst (N3).
- Die Tests teilen sich über den Namen `me` die prozessweite Sperre und arbeiten mit festen
  Wartezeiten. Abmelden während einer verwaisten Erneuerung prüft kein Test des Autors (N4).

## Prüfungen

| Prüfung | Ergebnis |
|---|---|
| `cargo fmt --all -- --check` | sauber |
| `cargo clippy -p scry-integrations --all-targets -- -D warnings` | sauber, 0 Warnungen (auch mit den Reviewer-Tests) |
| `cargo test -p scry-integrations` | alle Suites grün, Unit-Tests 230 bestanden, 0 fehlgeschlagen |
| `cargo test -p scry-integrations --lib twitch::` zehnmal hintereinander | 10 × 19 bestanden |
| Die zwei neuen Tests gegen `fb237a4~1` (alte `twitch.rs` mit eingefügten Tests, getrennter Arbeitsbaum) | beide scheitern: `old-access` statt `new-access` und ein `unwrap` auf den Fehler „expired“. Gegen `fb237a4` bestehen beide. |
| `review-tests/phase-5-attempt-10.rs` (vorübergehend als `crates/integrations/tests/review_phase5_v10.rs`) | 3 Gegenproben und 1 Messung, achtmal hintereinander bestanden; `rustfmt --check` und clippy sauber; danach entfernt |

`scry-app` und die Windows-Tests in `crates/win` wurden nicht gebaut; unter Linux fehlt GTK,
das ist bekannt. Kein Zugriff auf Twitch. Alle Server sind wiremock-Instanzen auf 127.0.0.1, die
Zugangsdaten Platzhalter in einem `MemoryStore`. Die echte App wurde nicht gestartet.

## Kriterien

| Kriterium | Gewicht | Note | Begründung |
|---|---|---|---|
| Korrektheit & Robustheit | 30 % | 9.0 | Die Erneuerung läuft unter der Sperre zu Ende und schreibt das Paar, auch ohne Wartenden. Abmelden, Anmelden und neue Instanzen warten auf sie, mehrfach abgebrochene Suchen erneuern einmal (gemessen). Die Prüfung nach 400 ist im Prozess wirkungslos, aber harmlos. Es bleiben Randfälle: Nebenwirkungen beim Abbruch (N1), Schreib- und Lesefehler (N2), ein enges Fenster zwischen zwei Prozessen (N2). |
| Feature-Vollständigkeit | 20 % | 9.0 | Behebt die wahrscheinlichste und im Code einzige häufige Ursache der Abmeldungen. Gilt für alle Wege über `session`: Suche, Aktionen (`listed` → `get_fresh`, `ACTION_TIMEOUT`) und die Verbindungsprüfung. Was nicht behebbar ist, bleibt: eine verlorene Antwort von Twitch (gemessen). |
| Sicherheit | 15 % | 9.0 | Tokens bleiben `SecretString`, auch der geklonte `refused`. `Renewer` hat kein `Debug`. Der Refresh-Token wird vor der Anfrage im geteilten Client registriert (`Http`-Klone teilen die Secrets, `client.rs:105-113`). Keine Tokens in Meldungen; die `JoinError`-Meldung trägt nur eine Task-Nummer oder eine Panic-Nachricht ohne Secrets. |
| Testqualität & Abdeckung | 15 % | 8.5 | Zwei aussagekräftige Tests, die den alten Fehler nachweislich fangen. Abmelden während einer verwaisten Erneuerung, viele Abbrüche, Nebenwirkungen beim Abbruch: alles ungetestet. Feste Wartezeiten, und alle Twitch-Unit-Tests teilen über `me` die prozessweite Sperre (N4). |
| Codequalität & Architektur | 10 % | 9.0 | Saubere Trennung: Der `Renewer` hält nur, was der Task braucht, und gibt `renewed` zurück. Das Leeren des Caches und das Zurücksetzen von `validated` bleiben bei der Instanz. Doppelt sind `client_id` (`:521` und `Twitch::client_id`) und der `id`-Client. Die `JoinError`-Meldung ist englisch und sagt auch bei einer Panic „could not be read“. |
| Dokumentation | 10 % | 8.0 | Guter CHANGELOG-Eintrag mit Ursache. Er nennt aber die Kommandozeile als zweiten Erneuerer, die es nicht gibt. `docs/integrations.md:769-776` ist unverändert: „deleted at once“ ohne die neue Ausnahme, kein Hinweis auf die Erneuerung im eigenen Task. Dass schon abgemeldete Nutzer sich einmal neu anmelden müssen, steht nirgends (N3). |

**Gewichtete Rechnung:** 0.30 × 9.0 + 0.20 × 9.0 + 0.15 × 9.0 + 0.15 × 8.5 + 0.10 × 9.0 +
0.10 × 8.0 = 2.70 + 1.80 + 1.35 + 1.275 + 0.90 + 0.80 = **8.825**, gerundet **8.8**.

## Prüfung des Fixes

| Frage | Ergebnis |
|---|---|
| Ursache plausibel? | ja. Die Abbruchstellen sind `engine.rs:913-916` (nächste Taste) und `:918` mit `:938-940` (Zeitlimit). Die alte `renew` hatte zwischen `json(req).await` und `write` keinen Schutz. `docs/integrations.md:770-771` beschreibt schon, dass Twitch einen Refresh-Token nur einmal annimmt. Andere Löschwege gibt es nicht: gelöscht wird nur in `renew` (400/401) und in `sign_out`. |
| Läuft die Erneuerung zu Ende? | ja. Der `JoinHandle` wird beim Abbruch nur fallen gelassen, der Task läuft weiter (Test des Autors, Gegenproben). Das gilt auch, wenn die Instanz fallen gelassen wird, denn der Task hält einen eigenen `Arc<Renewer>` (Gegenprobe `neu_gebaute_instanz_nimmt_das_paar_der_alten`). |
| Sperre | Der Task nimmt `sign_in_lock` selbst (`:532`) und hält ihn über Lesen, Anfrage und Schreiben. Im Aufrufer gibt es keine Sperre mehr, also kann ein Abbruch sie nicht vorzeitig lösen. Die Sperre ist ein `tokio::sync::Mutex`, eine Panic im Task vergiftet sie nicht. |
| Wettläufe im Prozess | Eine Erneuerung je Eintrag zur Zeit. Wartende Tasks lesen den Eintrag neu und erneuern nicht doppelt: `refused` wird mit dem *gespeicherten* Access-Token verglichen (`:536`). Gemessen: sechs Abbrüche ergeben eine Anfrage. |
| Abmelden während der Erneuerung | `sign_out` wartet auf die Sperre, liest das neue Paar, widerruft es und löscht den Eintrag. Danach ist keine Anmeldung mehr da (Gegenprobe `abmelden_waehrend_einer_verwaisten_erneuerung`). Vorher widerrief es nach einem Abbruch das alte, schon verbrauchte Paar. |
| Anmelden während der Erneuerung | `finish_sign_in` schreibt unter derselben Sperre (`:1424-1426`), nach der Erneuerung, und überschreibt deren Paar. Richtig. |
| Prüfung nach 400/401 (`:570-577`) | Sie läuft unter der Sperre. Im selben Prozess kann also niemand dazwischen schreiben, sie wirkt nur zwischen Prozessen. Scry läuft als einzelne Instanz (`app/src/lib.rs:210`), `scryctl` hängt nicht an `scry-integrations`. Der Fall ist also selten, die Prüfung schadet aber nicht. Fenster: Der andere Prozess schreibt zwischen dem erneuten Lesen und dem Löschen, dann wird sein frisches Paar gelöscht (N2). `Ok(None)` gibt „nicht angemeldet“, nicht „abgelaufen“. Richtig, denn dann wurde woanders abgemeldet. |
| Cache | Bei `twitch-signed-out` leert der Aufrufer den Cache (`:731-733`). Neu gilt das auch für einen unlesbaren Eintrag (`Session::read` setzt denselben Code), vorher nicht. Das ist eine Verbesserung. Beim Abbruch nach dem Löschen bleibt der Cache gefüllt, bis die nächste Abfrage „nicht angemeldet“ liest (N1). |
| `validated` | wird nur zurückgesetzt, wenn der Aufrufer das Ergebnis noch abholt (`:723-725`). Nach einem Abbruch bestätigt Scry den neuen Token erst mit der nächsten fälligen Stundenprüfung (N1). Twitchs Vorgabe (beim Start und stündlich bestätigen) bleibt eingehalten. |
| Laufzeit | `tokio::spawn` braucht einen tokio-Kontext. Den haben die Suche, die Aktionen und die Tauri-Befehle. Pro `session`-Aufruf entsteht ein kurzer Task, vernachlässigbar. |

## Weitere Ursachen für wiederholte Abmeldungen

| Ursache | Stand |
|---|---|
| Abbruch durch die Suche (Taste, Zeitlimit) | **behoben** |
| Abbruch einer Aktion (`ACTION_TIMEOUT`, `engine.rs:597`) während `listed` → `get_fresh` → `session` | **behoben**, derselbe Weg |
| Abbruch der Verbindungsprüfung (Tauri-Befehl) | **behoben**, derselbe Weg |
| POST-Wiederholung verbraucht den Token | kein Problem: POST wird nie wiederholt (`client.rs:271-285`) |
| Antwort von Twitch geht verloren (Zeitlimit 10 s, Netzabbruch, nachdem Twitch erneuert hat) | **nicht behebbar**, gemessen (`messung_verlorene_antwort_meldet_beim_naechsten_mal_ab`): Die nächste Erneuerung löscht die Anmeldung. Selten, sollte aber in die Doku (N3). |
| Schreiben in den Credential Manager schlägt nach der Erneuerung fehl | Das Paar ist verloren (N2) |
| App wird während der Erneuerung beendet (die Laufzeit bricht offene Tasks ab) | nicht behebbar, sehr selten |
| 30 Tage nicht benutzt, Zugriff auf twitch.tv entzogen, Client-ID geändert | gewollt und dokumentiert (`docs/integrations.md:773-774`) |
| zweite Scry-Instanz, Kommandozeile | durch die Einzelinstanz praktisch ausgeschlossen; die Prüfung nach 400 deckt den Rest bis auf ein enges Fenster (N2) |

Nicht prüfen ließ sich, ob beim Auftraggeber wirklich der Abbruch die Ursache war; es gibt keine
Logs. Weil das Löschen nur auf `debug` protokolliert wird (N2), lässt sich das auch beim nächsten
Mal nicht feststellen.

## Status früherer Befunde (Phase 5)

| Befund | Status |
|---|---|
| P5v9-N1 (Merkliste: gleichzeitige Starts, übersteht Abmelden) | offen, unverändert. Der neue Weg leert bei `twitch-signed-out` den Cache, die Merkliste `offline` weiter nicht (`:731-733`). |
| P5v9-N2 (Doku-Bedingung, eigene Tests zur Merkliste) | offen, unverändert |
| P5v7-N1 bis N5, P5v6-N1, N3, N4, aus Versuch 4 und 3 | offen, unverändert, nicht berührt |

## Neue Befunde

### P5v10-N1 (Niedrig): Nebenwirkungen gehen beim Abbruch verloren

`crates/integrations/src/twitch.rs:715-735`

Die Erneuerung übersteht den Abbruch, die Nacharbeit in `Twitch::session` nicht. Wird die Suche
beendet, nachdem der Task fertig ist, aber bevor der Aufrufer weiterläuft (Fenster: von der
Antwort von Twitch bis zum nächsten Poll), dann:

- bleibt `validated` stehen. Der neue Token wird erst mit der nächsten fälligen Stundenprüfung
  bestätigt, nicht vor der ersten Liste.
- bleibt im Löschfall (400) der Cache gefüllt. `listed` nutzt `cache.last()` (`:1027`) bis zu
  5 min. Ein Kanal daraus startet ohne Anmeldung, bis die nächste Abfrage „nicht angemeldet“
  liest und den Cache leert. Streamlink braucht den Token nicht, die Wirkung ist gering.

Vorschlag: `validated` und das Leeren des Caches in den Task verlegen, etwa über ein
`Arc<Mutex<…>>`, das der `Renewer` mitbekommt, oder über ein Flag „renewed at“, das die Instanz
beim nächsten `fetch` liest.

### P5v10-N2 (Niedrig): Fehlerpfade beim Speichern und Löschen, Protokoll

`crates/integrations/src/twitch.rs:561`, `:569-581`

- **Schreibfehler:** `next.write(..)?` (`:561`). Schlägt das Schreiben fehl, nachdem Twitch das
  neue Paar ausgegeben hat, ist es verloren, und die nächste Erneuerung meldet ab. Der Commit
  sagt „always stores the pair“. Vorschlag: das neue Paar im `Renewer` im Speicher behalten,
  solange das Schreiben fehlschlägt, und es beim nächsten `session` erneut schreiben.
- **Lesefehler nach 400:** `_ => {}` (`:576`) fasst auch einen Lesefehler des Credential Managers
  unter „löschen“. Bei einem vorübergehenden Lesefehler wird eine womöglich frische Anmeldung
  gelöscht. Vorschlag: bei `Err` nicht löschen, sondern den Fehler melden.
- **Fenster zwischen zwei Prozessen:** Schreibt ein anderer Prozess zwischen dem erneuten Lesen
  (`:570`) und dem Löschen (`:578`), wird sein Paar gelöscht. Mit der Einzelinstanz nur
  theoretisch.
- **Protokoll:** Das Löschen der Anmeldung protokolliert der Code nur als `debug` „refused“
  (`:569`). Ein `warn` „Twitch sign-in removed: refresh token refused“ würde zeigen, ob die
  Abmeldungen nach dem Fix aufhören oder eine andere Ursache haben.

### P5v10-N3 (Niedrig): Doku

- `CHANGELOG.md:11-12` und der Kommentar `twitch.rs:566-567` nennen „the command line“ als
  Programm, das die Anmeldung erneuert haben könnte. `scryctl` hängt nicht an
  `scry-integrations` und kennt Twitch nicht. Eine zweite Scry-Instanz verhindert
  `tauri-plugin-single-instance` (`app/src/lib.rs:210`). Richtig wäre etwa: „another process
  that uses the same entry (rare: Scry runs once)“.
- `docs/integrations.md:769-776` ist unverändert:
  - „the entry is deleted at once“ nennt die neue Ausnahme nicht.
  - Dass eine begonnene Erneuerung zu Ende läuft, auch wenn die Suche endet, steht nicht da.
  - Der verbleibende, nicht behebbare Fall fehlt: Eine verlorene Antwort von Twitch kostet die
    Anmeldung.
- Wer schon abgemeldet ist, muss sich einmal neu anmelden. Das könnte der CHANGELOG sagen.

### P5v10-N4 (Niedrig): Tests

`crates/integrations/src/twitch.rs:1689-1754`, `:1535`

- **Ungetestet:**
  - Abmelden während einer verwaisten Erneuerung, der wichtigste Wettlauf des neuen Entwurfs;
  - mehrere abgebrochene Suchen hintereinander;
  - eine neu gebaute Instanz;
  - die Nebenwirkungen aus N1.

  Die ersten drei decken die Gegenproben in `review-tests/phase-5-attempt-10.rs` ab.
- **Geteilte Sperre:** Alle Twitch-Unit-Tests nutzen den Namen `me`, also dieselbe prozessweite
  Sperre `scry/twitch/me` (`sign_in_lock`, `:96-100`). Die neuen Tests warten mit festen Zeiten
  (800 ms, 300 ms). Hält ein parallel laufender Test die Sperre länger, etwa mit einem
  Zeitlimit, scheitern sie. Heute ist das nicht der Fall (zehn Läufe grün). In den
  Reviewer-Tests trat es aber genau so auf, solange sie alle `me` hießen: Die Messung mit 1 s
  Zeitlimit hielt die Sperre, und eine Gegenprobe scheiterte in vier von sechs Läufen. Seither
  hat jeder Test einen eigenen Namen. Vorschlag: eindeutige Namen je Test, Warten auf einen
  Zustand statt fester Schlafzeiten.

## Was für 8.5 fehlt

Nichts, die Note liegt darüber. Für eine höhere Note: N2 (Lesefehler nicht löschen, `warn` beim
Löschen), N3 (Doku) und die Gegenproben aus `review-tests/phase-5-attempt-10.rs` in die reguläre
Suite übernehmen.

## Reviewer-Tests

`review-tests/phase-5-attempt-10.rs` (nach `crates/integrations/tests/review_phase5_v10.rs`).
Jeder Test hat einen eigenen Anmeldenamen (siehe N4).

- 3 Gegenproben:
  - `abmelden_waehrend_einer_verwaisten_erneuerung`: Die Abmeldung wartet, widerruft das neue
    Paar und löscht den Eintrag.
  - `viele_abgebrochene_suchen_erneuern_einmal`: sechs Abbrüche, eine Anfrage an Twitch, das neue
    Paar ist gespeichert.
  - `neu_gebaute_instanz_nimmt_das_paar_der_alten`: Die alte Instanz wird mitten in der
    Erneuerung fallen gelassen, die neue nutzt das gespeicherte Paar ohne zweite Anfrage.
- 1 Messung, die den heutigen Stand festhält:
  - `messung_verlorene_antwort_meldet_beim_naechsten_mal_ab`: Eine Antwort nach dem Zeitlimit
    lässt das alte Paar stehen, die nächste Erneuerung löscht die Anmeldung. Das ist nicht
    behebbar und gehört in die Doku (N3).

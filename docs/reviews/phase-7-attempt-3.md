# Review Phase 7 – Status IPC, release (Versuch 3, Nachtrag)

**Note: 8.8 / 10** — BESTANDEN (Schwelle 8.5)

Geprüfter Stand: Branch `main`, Commit `21186dd`. Gegenstand ist `fbba107` („Phase 7 after
review round 2 …“, 11 Dateien), geschrieben nach
[phase-7-attempt-2.md](phase-7-attempt-2.md) (Note 8.6):

- `crates/ipc/src/pipe.rs`: Eine Frist je Verbindung ab dem Verbinden (`deadline`,
  `timeout_at` für den Platz und das Lesen). Ein abgewiesener Client bekommt
  `Response::error("refused", …)`.
- `crates/ipc/src/security.rs`: `verify_client` bedient einen Client, dessen Token Scry nicht
  lesen darf (erhöht oder `SYSTEM`).
- `crates/cli/src/main.rs`: Der Puffer für einen Wert aus stdin wächst nicht.
- `crates/ipc/tests/pipe.rs`: Der Flut-Test hat eine Frist von 8 s statt 15 s.
- `.github/workflows/release.yml`: kein `git fetch` mehr.
- Doku: `crates/ipc/src/lib.rs`, `docs/scryctl.md`, `docs/tessera.md`, `SECURITY.md`,
  `CHANGELOG.md`.
- Die Reviewer-Tests aus Versuch 2 sind als `crates/ipc/tests/review_phase7_v2.rs` übernommen.

## Zusammenfassung

Beide Hauptpunkte aus Versuch 2 sind behoben.

- **Eine Frist je Verbindung (P7v2-N1):** Die Arithmetik stimmt.
  - `deadline` wird gleich nach dem Annehmen gesetzt (`pipe.rs:113`). Warten auf den Platz
    (`:123`) und Lesen der Anfrage (`:157`) teilen sie.
  - Gemessen: Ein Client, der 4 s nach dem Verbinden sendet, bekommt seine Antwort. Einer, der
    nach 6 s sendet, findet die Pipe geschlossen.
  - 32 stumme Verbindungen halten einen Ping nur noch 4.91–4.94 s auf (vorher 9.69 s). Das
    liegt aber genau an der Frist von `scryctl` (5 s; N2).
  - Die Frist beginnt erst nach dem Anlegen der nächsten Instanz. Scheitert das Anlegen,
    wartet ein Client also etwas länger, bis seine Frist beginnt. Das geht zu seinen Gunsten
    und ist unbedenklich.
  - Aushungern ist weiter möglich: Ein Prozess desselben Nutzers, der laufend neu verbindet,
    kann `scryctl` dauerhaft verdrängen. Das ist bekannt und vertretbar, weil er Scry ohnehin
    beenden kann.
- **Ein erhöhtes `scryctl` wird bedient (P7v2-M1):** `verify_client` nimmt einen Client an,
  dessen Token Scry nicht öffnen darf (`security.rs:168-170`). Mangels erhöhter Sitzung habe
  ich das nicht gemessen; es folgt aber aus dem Code.

  **Schwächt das etwas?** Nein. Öffnen dürfen die Pipe nur der Nutzer und `SYSTEM` (DACL
  `D:P(A;;GA;;;<user>)(A;;GA;;;SY)`), und nur ab mittlerer Integrität (Label `NWNR`). Beides
  prüft Windows beim Öffnen, mit dem Token des öffnenden Threads. Ein unlesbares Prozesstoken
  haben danach nur noch:
  - ein erhöhter Prozess desselben Nutzers;
  - `SYSTEM`;
  - ein Client, der schon beendet ist (die PID gibt es nicht mehr);
  - ein Dienst, der das Token des Nutzers imitiert. Er hat dessen Rechte ohnehin.

  Jeder von ihnen kann alles, was `scryctl` kann. Die Prüfung bleibt eine zweite Linie für den
  Fall, dass DACL oder Label einmal falsch gesetzt wären. Ob die PID zum Client gehört, spielt
  damit keine Rolle mehr. Der Kommentar „has more rights than Scry“ stimmt nicht ganz (N3).
- **Abgewiesene Clients bekommen einen Fehler:** Der Weg ist eingebaut, aber er kommt oft nicht
  an (N1). Der Server schreibt die Abweisung und schließt sofort, ohne auf den Client zu warten.
  Schließt er, bevor der Client seine Anfrage geschrieben hat, scheitert dessen Schreiben mit
  `ERROR_NO_DATA`. Der Client hält das für „kein Platz“, versucht es wieder und meldet nach
  seiner Frist „did not answer in time“: genau der stumme Fall, den `fbba107` beheben wollte.
  Mit einer Nachbildung des Wegs (dieselben Aufrufe wie `verify_client`) sahen nur 6 von 20
  Aufrufen die Abweisung, 14 endeten mit `Timeout`. Weil nach der Änderung oben praktisch kein
  echter Client mehr abgewiesen wird, ist das nur „niedrig“.
- **Die übrigen Punkte:**
  - **`git fetch`:** Mit `fetch-depth: 0` holt `actions/checkout` alle Zweige nach
    `refs/remotes/origin/*`. `origin/main` liegt also vor, und `merge-base` arbeitet ohne
    Netz.
  - **Puffer für stdin:** `String::with_capacity(64 * 1024 + 4)` mit `take(64 * 1024)` wächst
    nicht.
  - **Texte:** `SYSTEM` und „conventions of `tessera-ipc`“ sind richtiggestellt.
  - **Flut-Test:** Die Frist von 8 s erkennt einen Server, der länger als die 5 s der stummen
    Verbindungen festhängt.

## Prüfläufe

Gemeinsame Läufe mit den Nachtrags-Reviews zu Phase 3 und 5 auf dem Stand `21186dd`. Werkzeuge
aus `%USERPROFILE%\.cargo\bin`, `CARGO_TARGET_DIR=%TEMP%\scry-target-reviewA`.

| Prüfung | Ergebnis |
|---|---|
| `cargo fmt --all -- --check` | grün |
| `cargo clippy --workspace --all-targets -- -D warnings` | grün |
| `cargo test --workspace --no-fail-fast` | grün im ersten Lauf: 901 bestanden, 0 fehlgeschlagen, 12 ignoriert (63 Testprogramme). Darunter `scry-ipc` 3 Unit-Tests, `pipe` 8 (mit `a_flood_of_silent_clients_does_not_end_the_server`), `review_phase7_v1` 8, `review_phase7_v2` 5 (der frühere `befund_`-Test ohne Präfix), `scryctl` aus `crates/cli`. Kein zeitkritischer Test ist ausgefallen. |
| `ui/`: `npm run check` | grün (4504 Dateien, 0 Fehler, 0 Warnungen) |
| `ui/`: `npm test` | grün: 32 Dateien, 244 Tests |
| Reviewer-Tests `review-tests/phase-7-attempt-3.rs` (als vorübergehende Kopie `crates/ipc/tests/review_phase7_v3.rs`, danach entfernt) | 5 Tests: 4 bestehen, 1 `befund_`-Test scheitert wie erwartet (6 von 20 Aufrufen sehen `refused`). Der Test zur Flut lief viermal, Antwort nach 4.91 s, 4.94 s, 4.93 s und 4.93 s. `rustfmt` und `cargo clippy -p scry-ipc --test review_phase7_v3 -- -D warnings` sind sauber. |

Nicht ausgeführt wurde auftragsgemäß die echte App (`scry.exe`). Nicht prüfbar waren:

- Ein erhöhtes `scryctl`: Diese Sitzung läuft mit mittlerer Integrität.
- Ein Lauf des Workflows auf GitHub.
- Der echte Abweisungsweg: Nur ein anderer Nutzer oder ein Prozess unter mittlerer Integrität
  wird abgewiesen, und beide kommen an DACL und Label nicht vorbei. Deshalb die Nachbildung.

## Status früherer Befunde

| Befund | Status | Nachweis |
|---|---|---|
| P7v2-M1 – Erhöhtes `scryctl` erreicht ein normales Scry nicht | **behoben**, mit Rest | `security.rs:159-178`: Ein unlesbares Token wird angenommen, der Weg ist aus dem Code klar, nicht gemessen. Die Doku nennt es: `docs/scryctl.md:40-42`, `CHANGELOG.md`. Die zugesagte Fehlermeldung für abgewiesene Clients (`pipe.rs:117-121`) kommt im Rennen oft nicht an: P7v3-N1. Gewählt wurde der zweite Vorschlag aus Versuch 2 (unlesbar = annehmen), nicht `ImpersonateNamedPipeClient`. Das ist vertretbar (siehe Zusammenfassung). |
| P7v2-N1 – Stumme Verbindung belegt bis zu 10 s | **behoben**, mit Rest | `pipe.rs:113` (Frist ab dem Annehmen), `:123` (Platz), `:157` (Lesen). Der übernommene Test besteht (< 6.5 s). Meine Messung: Anfrage nach 4 s beantwortet, nach 6 s nicht. 32 stumme Verbindungen: Antwort nach 4.91–4.94 s. Rest: Die Frist ist so lang wie die von `scryctl` (P7v3-N2). |
| P7v2-N2 – Signiergeheimnisse beim Bauen | offen | `release.yml:76-86`: Der Schritt „Installer“ baut mit `release.ps1` weiter neu, mit `SCRY_SIGN_PASSWORD` und `SCRY_SIGN_PFX` in der Umgebung. Vom Entwickler als offen geführt. |
| P7v2-N2 – `git fetch` ohne Anmeldedaten | **behoben** | `release.yml:50-53`: gestrichen, mit Begründung im Kommentar. `fetch-depth: 0` (`:32`) holt `origin/main`. |
| P7v2-N3 – `SYSTEM` in der Doku | **behoben** | `docs/scryctl.md:38-42`: „a client with more rights than Scry (an elevated `scryctl`, `SYSTEM`) is served“; das stimmt jetzt mit dem Code überein. `SECURITY.md:191-192` nennt nur die Abweisung, nicht das Bedienen unlesbarer Clients (N3). |
| P7v2-N3 – „same conventions as `tessera-ipc`“ | **behoben** | `lib.rs:15-17` nennt den Unterschied (kein Rückfall auf den Besitzer der Pipe), `docs/tessera.md:45` „built the same way“. |
| P7v2-N3 – `scryctl settings <unbekannt>` | offen | `main.rs` unverändert, vom Entwickler als offen geführt. |
| P7v2-N3 – Kopien beim Wachsen des stdin-Puffers | **behoben** | `main.rs:270-271`: `with_capacity(64 * 1024 + 4)`, gelesen werden höchstens 64 KiB. |
| P7v2-N3 – Frist im Flut-Test zu großzügig | **behoben** | `tests/pipe.rs:206`: 8 s statt 15 s. Ein Server, der bis nach dem Ablauf der stummen Verbindungen (5 s) festhängt und dann noch 3 s braucht, fiele auf. |
| P7-N1 Rest – Tests für die Ablehnungswege | offen | Weiter kein Test für `verify_client` oder `verify_server`. Der Abweisungsweg lässt sich nur nachbilden; das tut jetzt mein Test und findet N1. |

## Bewertung nach Kriterien

| Kriterium | Gewicht | Teilnote | Begründung |
|---|---|---|---|
| Korrektheit & Robustheit | 30 % | 8.8 | Die Frist je Verbindung ist richtig und gemessen. Eine stumme Verbindung belegt höchstens 5 s, eine späte Anfrage nach 4 s wird noch beantwortet. Ein erhöhtes `scryctl` wird wieder bedient. Abzüge: Die Abweisung kommt im Rennen meist nicht an, 14 von 20 Aufrufen endeten mit `Timeout` (N1). Nach einer stummen Flut bleibt `scryctl` nur etwa 70 ms Luft (N2). |
| Feature-Vollständigkeit | 20 % | 9.0 | Alles aus der Roadmap. `scryctl settings <unbekannt>` bleibt eine Politurfrage. |
| Sicherheit | 15 % | 8.9 | Das Bedienen unlesbarer Tokens schwächt nichts: DACL und Label lassen nur Nutzer und `SYSTEM` ab mittlerer Integrität öffnen. Unlesbar sind dann nur Prozesse mit mindestens den Rechten des Nutzers. `scryctl` prüft den Server weiter streng, ein erhöhtes Scry bleibt unerreichbar. Abzug: Die Signiergeheimnisse stehen weiter in der Umgebung des ganzen `release.ps1` (P7v2-N2). |
| Testqualität & Abdeckung | 15 % | 8.5 | Die Reviewer-Tests aus Versuch 2 sind übernommen und grün, der Flut-Test ist enger. Es fehlen weiter Tests für die Prüfung des Clients und des Servers, für den Abweisungsweg und für die Frist ab dem Verbinden; die Frist decken jetzt meine Tests. |
| Codequalität & Architektur | 10 % | 8.7 | Kleine, klare Änderung: eine `deadline`, zweimal `timeout_at`, der Grund steht im Kommentar. Abzug: Der Abweisungsweg schließt sofort nach dem Schreiben, `answer` wartet aus genau diesem Grund auf den Client (`pipe.rs:148`). Der Kommentar in `verify_client` begründet mehr, als stimmt (N3). |
| Dokumentation | 10 % | 8.8 | `scryctl.md`, `lib.rs`, `tessera.md` und `CHANGELOG.md` stimmen mit dem Verhalten überein. Klein: ein doppelter Satz zur Frist in `scryctl.md:51-52`. `SECURITY.md` nennt das Bedienen erhöhter Clients nicht. Das CHANGELOG verspricht die Fehlermeldung ohne Einschränkung (N1, N3). |

**Rechnung:** 0.30 · 8.8 + 0.20 · 9.0 + 0.15 · 8.9 + 0.15 · 8.5 + 0.10 · 8.7 + 0.10 · 8.8
= 2.640 + 1.800 + 1.335 + 1.275 + 0.870 + 0.880 = **8.800 → 8.8**

## Befunde

### Hoch

Keine.

### Mittel

Keine.

### Niedrig

#### P7v3-N1 – Die Abweisung kommt beim Client oft nicht an

- Datei:Zeile:
  - `crates/ipc/src/pipe.rs:117-121`: schreibt `refused` und kehrt sofort zurück; die Pipe wird
    geschlossen.
  - `crates/ipc/src/pipe.rs:148-149`: `answer` wartet nach der Antwort auf den Client, weil
    „closing first could drop the answer“.
  - `crates/ipc/src/pipe.rs:223-231`: Scheitert das Schreiben des Clients mit `BrokenPipe`,
    gilt das als `Attempt::Closed`. Der Client liest dann nicht mehr und versucht es wieder.
  - `CHANGELOG.md`: „a refused client gets an error instead of a silent close“.
- Beschreibung: Der Client öffnet, prüft den Server und schreibt dann seine Anfrage. Der Server
  prüft den Client, schreibt die Abweisung und schließt. Wer zuerst fertig ist, entscheidet:
  - **Server schließt nach dem Schreiben des Clients:** Der Client liest die Abweisung, sie
    bleibt nach dem Schließen lesbar (gemessen).
  - **Server schließt vorher:** Das Schreiben des Clients scheitert mit `ERROR_NO_DATA` (232,
    „Die Pipe wird gerade geschlossen“). Der Client versucht es bis zu seiner Frist erneut und
    meldet „Scry did not answer in time“.
  - In der Nachbildung mit denselben Aufrufen wie `verify_client` sahen 6 von 20 Aufrufen
    die Abweisung, 14 endeten mit `Timeout`.
- Auswirkung: Gering, weil seit `security.rs:168-170` praktisch kein echter Client mehr
  abgewiesen wird (siehe Zusammenfassung). Die Zusage im CHANGELOG stimmt so aber nicht. Kommt
  später ein Grund zur Abweisung dazu, ist der Fall wieder stumm.
- Vorschlag:
  - Nach dem Schreiben der Abweisung wie in `answer` kurz auf den Client warten: die Anfrage
    lesen und verwerfen, bis zu 2 s oder bis er schließt.
  - Zusätzlich im Client nach einem gescheiterten Schreiben noch einen Rahmen lesen. Ist
    einer da, ist das die Antwort.
  - Den `befund_`-Test übernehmen.

#### P7v3-N2 – Die Frist je Verbindung ist so lang wie die Frist von `scryctl`

- Datei:Zeile: `crates/ipc/src/pipe.rs:21` (`REQUEST_TIMEOUT` = 5 s),
  `crates/cli/src/main.rs:113` (`scryctl` wartet 5 s).
- Beschreibung: Ein gewöhnlicher Client schreibt seine Anfrage sofort nach dem Verbinden. Eine
  stumme Verbindung belegt ihren Platz jetzt höchstens 5 s, `scryctl` gibt aber ebenfalls nach
  5 s auf. Mein Test öffnet 32 stumme Verbindungen und ruft dann wie `scryctl` mit 5 s auf: Die
  Antwort kam nach 4.91–4.94 s. Die Luft von etwa 70 ms ist nur die Zeit, die das Öffnen der
  Flut brauchte. Beginnt die Flut im selben Moment wie der Aufruf, endet er mit `Timeout`. Das
  gilt auch für das Tessera-Widget, das `scryctl status --bar` aufruft.
- Auswirkung: klein. Nur ein Prozess desselben Nutzers kann so fluten, und er kann Scry ohnehin
  beenden.
- Vorschlag: `REQUEST_TIMEOUT` deutlich unter die Frist von `scryctl` legen, etwa 2 s. Eine
  Anfrage ist höchstens 64 KiB groß und liegt bei einem gewöhnlichen Client sofort im Puffer.

#### P7v3-N3 – Kleinigkeiten

- `crates/ipc/src/security.rs:156-158`, `:165-167`: „A client whose token Scry may not read has
  more rights than Scry“. Unlesbar sind auch ein schon beendeter Client (die PID gibt es nicht
  mehr) und ein Dienst, der das Token des Nutzers imitiert. Beide sind unbedenklich, weil DACL
  und Label beim Öffnen gegriffen haben. Genauer wäre: „DACL und Label haben den Client schon
  geprüft; was unlesbar ist, wird nicht weiter geprüft“.
- `SECURITY.md:191-192` nennt nur die Abweisung, nicht, dass ein Client mit unlesbarem Token
  bedient wird. `docs/scryctl.md:40-42` sagt es.
- `docs/scryctl.md:51-53`: „A connection has 5 s from connecting to get its turn and send its
  request. A client has 5 s to send its request“. Doppelt und mit einem Zeilenumbruch nach „A
  client“.
- Unverändert offen: `scryctl settings <unbekannt>` meldet Erfolg (P7v2-N3). Die
  Signiergeheimnisse liegen im ganzen `release.ps1` (P7v2-N2).

## Was für 8.5 fehlt

Nichts; die Phase ist mit 8.8 bestanden. Vor der Freigabe empfohlen:

1. P7v3-N1: Nach der Abweisung auf den Client warten; den `befund_`-Test übernehmen.
2. P7v3-N2: `REQUEST_TIMEOUT` unter die Frist von `scryctl` legen.
3. P7v2-N2: In einem Schritt ohne Geheimnisse vorbauen.
4. Die übrigen Reviewer-Tests nach `crates/ipc/tests/review_phase7_v3.rs` übernehmen.

## Reviewer-Tests

- `review-tests/phase-7-attempt-3.rs`, gehört nach `crates/ipc/tests/review_phase7_v3.rs`.
  Er braucht nur die Abhängigkeiten von `scry-ipc`, dazu `windows` aus dessen
  Zielabhängigkeiten. Die Pipe-Namen sind eigene (`scry-review7c-…`). 5 Tests.
  - Es bestehen:
    - `die_frist_gilt_ab_dem_verbinden`: Anfrage 4 s nach dem Verbinden beantwortet; nach 6 s
      scheitert das Schreiben, keine Antwort.
    - `scryctl_kommt_nach_einer_stummen_flut_knapp_innerhalb_seiner_frist_durch`: 32 stumme
      Verbindungen, dann ein Ping mit 5 s Frist; Antwort nach 4.91–4.94 s (belegt N2).
    - `nach_dem_schliessen_des_servers_scheitert_das_schreiben_des_clients`: Der Server
      schreibt die Abweisung und schließt. Das Schreiben des Clients scheitert danach mit
      Fehler 232, die Abweisung ist trotzdem noch lesbar. Das ist der Mechanismus hinter N1.
    - `ein_gewoehnlicher_client_wird_weiter_bedient`: Gegenprobe zum geänderten
      `verify_client`.
  - Scheitert erwartungsgemäß:
    `befund_ein_abgewiesener_client_bekommt_die_abweisung_zu_sehen` (N1). Ein nachgebildeter
    Abweisungsweg nach dem Muster von `serve_at`; 6 von 20 Aufrufen sahen `refused`, 14
    endeten mit `Timeout`.
- Ausgeführt als vorübergehende Kopie am Zielort, danach entfernt. Keine Pipe einer laufenden
  Scry-Instanz wurde benutzt.

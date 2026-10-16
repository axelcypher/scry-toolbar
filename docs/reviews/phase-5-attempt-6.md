# Review Phase 5 – Network, home and services (Versuch 6, Nachtrag, Twitch)

**Note: 8.8 / 10** — BESTANDEN (Schwelle 8.5)

Geprüfter Stand: Branch `twitch`, Commit `ac60070` („Twitch after review round 1: one lock per
sign-in, expired sign-in removed, TLS ignored“). Gegenstand ist die Behebung `git diff 1076925
ac60070` (14 Dateien, +694/−75). Der Gesamtumfang `git diff main...twitch` (30 Dateien,
+3539/−10) wurde an den Stellen nachgelesen, die die Behebung berührt.

Die Behebung umfasst:

- `crates/integrations/src/twitch.rs`:
  - `sign_in_lock`: eine prozessweite Sperre je Eintrag `scry/twitch/<name>`;
  - `client()` mit `Tls::default()`;
  - `session(refused)`, Löschen bei 400/401 in `renew`, `validate` stündlich in `fetch`;
  - `keep_tail` liest Bytes, Abbrechen in 250 ms, vorübergehende Fehler beim Abfragen;
  - beide Tokens werden widerrufen, `relevance` nach Twitchs Reihenfolge, Texte zweisprachig.
- `crates/config/src/integrations/media.rs`: Warnung `twitch-no-effect` für `poll_interval`,
  `mode` und `tls`.
- Oberfläche: `TwitchAccount.svelte` (Abbrechen ohne Fehler, fehlender Streamlink),
  `Integrations.svelte`, `texts.ts`, `messages.ts`, `ipc.ts`; ein neuer Test in
  `pages.test.ts`.
- Doku: `SECURITY.md`, `docs/integrations.md`, `docs/configuration.md`, `docs/roadmap.md`.
- Übernommene Reviewer-Tests: `crates/integrations/tests/review_phase5_v5.rs`.

## Zusammenfassung

Die drei mittleren Befunde aus Versuch 5 sind behoben. Von den Niedrig-Befunden sind N1 bis N5
behoben, N6 zum größten Teil.

- **M1:** Ein abgelehntes Refresh-Token löscht den Eintrag. Danach geht nichts mehr an Twitch.
  Gemessen: 6 Suchen, 1 Erneuerung.
- **M2:** Die Karte zeigt danach „Nicht angemeldet“ und „Bei Twitch anmelden“.
- **M3:** Beide Clients bauen mit `Tls::default()`, und ein gesetztes `tls` wird als
  „ignoriert“ gemeldet.
- **N2 und N3:** Die prozessweite Sperre trennt Suche, Verbindungsprüfung, Anmelden und
  Abmelden. Der Vergleich mit dem abgelehnten Token verhindert eine zweite Erneuerung, wenn eine
  andere Instanz schon erneuert hat.

Neue Fehler hat die Behebung kaum gebracht:

- Es gibt keine Verklemmung. Die Sperren werden immer in derselben Reihenfolge genommen: erst
  `Cache.fetching`, dann `sign_in_lock`. Umgekehrt kommt es nie vor.
- Der Gegentest mit Suche, Prüfung und Abmelden zugleich (Erneuerung 500 ms) endet sauber.
- Es kommen keine Geheimnisse in Fehler oder Logs.

Neu sind zwei kleine Befunde:

- **P5v6-N1:** Das Löschen bei 400/401 trifft auch eine gültige Anmeldung, wenn nur die
  gespeicherte `client_id` falsch ist (z. B. ein Tippfehler).
- **P5v6-N2:** Die Karte nennt einen ungespeicherten `streamlink`-Pfad „nicht vorhanden“.

Dazu Testlücken für das neue Verhalten (N3) und Kleinigkeiten in Doku und Ablauf (N4).

## Prüfläufe

Werkzeuge aus `%USERPROFILE%\.cargo\bin`, Git Bash, gemeinsamer Target-Ordner des Checkouts.
Keine echte Anfrage an Twitch; die echte App wurde nicht gestartet.

| Prüfung | Ergebnis |
|---|---|
| `cargo fmt --all -- --check` | grün |
| `cargo clippy --workspace --all-targets -- -D warnings` | grün |
| `cargo test --workspace` | grün im ersten Lauf: 929 bestanden, 0 fehlgeschlagen, 12 ignoriert (65 Ergebniszeilen inkl. Doc-Tests). `review_phase5_v5` 9/9 grün, auch der Streamlink-Test auf diesem deutschen Windows. `review_phase4_v2::a_connection_check_reports_problems_worst_first` ist nicht ausgefallen. |
| `ui/`: `npm run check` | grün (4515 Dateien, 0 Fehler, 0 Warnungen; mit dem Reviewer-Test 4516) |
| `ui/`: `npm test` | grün: 35 Dateien, 284 Tests |
| Reviewer-Tests `review-tests/phase-5-attempt-6.rs` (vorübergehend als `crates/integrations/tests/review_phase5_v6.rs`) | 7 Gegenproben grün, 1 `befund_`-Test rot wie erwartet; `clippy -D warnings` und `rustfmt` grün. Die Kopie ist wieder entfernt. |
| Reviewer-Test `review-tests/phase-5-attempt-6.test.ts` (vorübergehend als `ui/src/review/phase-5-attempt-6.test.ts`) | 1 Gegenprobe grün, 1 `befund_`-Test rot wie erwartet; `svelte-check` grün. Die Kopie ist wieder entfernt. |

## Prüfung der Behebung im Einzelnen

**Sperre je Anmeldung** (`twitch.rs:84-92, 520-537, 1090-1093, 1134-1137`).

- `sign_in_lock` legt in einer statischen Map je Ziel eine `tokio::sync::Mutex<()>` an. Jede
  Instanz holt sie beim Aufbau: Suche, Verbindungsprüfung und eine nach dem Neuladen.
  `finish_sign_in` und `sign_out` holen sie je Aufruf.
- `session` hält die Sperre über das Lesen des Eintrags und die ganze Erneuerung, mit
  Netzverkehr. Die Dauer begrenzt `timeout` des Eintrags (Standard 10 s). Es gibt weder ein
  Warten im Kreis noch eine zweite Sperre unter dieser.
- Reihenfolge der Sperren: `Cache::get`/`get_fresh` nehmen `fetching`, `fetch` darin dann
  `sign_in_lock`. `invalidate` in `session` und `renew` nimmt nur die kurze
  `parking_lot`-Sperre von `value`, nicht `fetching`. `sign_out` und `finish_sign_in` berühren
  keinen Cache. Damit gibt es keine umgekehrte Reihenfolge.
- `check()` gibt die Sperre nach `checked_session` frei, bevor `get_fresh` sie über `fetch`
  wieder nimmt.
- Die Sperre der `parking_lot`-Map wird nie über ein `await` gehalten.
- `sign_out` hält die Sperre über zwei Widerrufe, also bis zu 2 × `timeout`. Eine Suche wartet
  so lange. Das ist hinnehmbar: Abmelden ist selten, die Suche hat ihre eigene Frist.
- Gegenprobe `suche_pruefung_und_abmelden_zugleich_verklemmen_nicht`:
  - Ablauf: Suche, Prüfung aus einer zweiten Instanz und Abmelden nach 100 ms, Erneuerung
    500 ms.
  - Ergebnis: Alles endet, höchstens eine Erneuerung, danach abgemeldet.
- Übernommene Tests `abmelden_waehrend_der_erneuerung_meldet_wieder_an` (N2) und
  `zwei_instanzen_erneuern_mit_demselben_refresh_token` (N3): grün.
- Prozessgrenze: Nur `app/` nutzt `scry-integrations`, und die App ist eine Einzelinstanz
  (`tauri_plugin_single_instance`). Ein zweiter Prozess, der dieselbe Anmeldung erneuert, ist
  nicht vorgesehen.

**`session(refused)`** (`twitch.rs:530`). Erneuert wird nur, wenn das abgelehnte Token noch
gespeichert ist. Hat eine andere Instanz inzwischen erneuert oder hat sich jemand neu
angemeldet, wird das gespeicherte Paar genommen. Das beseitigt N3 auch für den Fall, dass die
Prüfung erst *nach* der Erneuerung durch die Suche anfragt.

**Löschen bei 400/401** (`twitch.rs:563-570`).

- Unter der Sperre wird der Eintrag gelöscht, der Cache geleert und „abgelaufen“ gemeldet.
- Ein Fehlschlag beim Löschen wird geloggt, ohne Geheimnis: Der Fehler des Credential Managers
  nennt nur das Ziel.
- Gegenprobe `erneuerung_mit_429_oder_500_loescht_nicht`: 429 und 500 lassen die Anmeldung
  liegen. Ebenso 503, im übernommenen Test `kein_geheimnis_in_fehlermeldungen`.
- Ob das Löschen zu leicht ausgelöst wird: siehe P5v6-N1. Es reicht ein falscher Wert in
  `client_id`.
- Ein Rennen gegen eine neue Anmeldung gibt es nicht. `finish_sign_in` schreibt unter
  derselben Sperre, und `renew` arbeitet nur mit dem Paar, das es unter der Sperre gelesen hat.

**`validate`** (`twitch.rs:686-703`).

- Das erste `fetch` einer Instanz fragt `validate`, danach stündlich.
- Eine 401 erneuert über `session(Some(&token))`. Gegenprobe `validate_401_erneuert_einmal`:
  genau eine Erneuerung, die Liste kommt mit dem neuen Token, das neue Paar wird gespeichert.
- Ein anderer Fehler bricht nichts ab, die Liste wird trotzdem gelesen. Gegenprobe
  `validate_ausfall_beendet_nichts`:
  - Bei 503 wiederholt `scry-net` das GET zweimal (idempotent).
  - Danach wird die Liste gelesen. Es gibt keine Erneuerung, und die Anmeldung bleibt.
- `renew` setzt `validated` zurück, die nächste Liste prüft das neue Token.
- `check()` fragt `validate` zweimal: einmal in `checked_session` und einmal im `fetch` der
  frischen Instanz. Das ist harmlos (N4).

**Cache bei Abmeldung.**

- Fehlt der Eintrag, leert `session` den Cache (`twitch.rs:525-529`). Ein Abruf nach dem
  Abmelden liefert also „Nicht angemeldet“ statt der alten Liste als „veraltet“.
- Innerhalb der Cache-Zeit (30 s) liefert `Cache::get` den frischen Stand ohne Abruf. So lange
  bleibt die Liste des abgemeldeten Kontos sichtbar. Das ist dokumentiert
  (`docs/integrations.md:758-759`) und vertretbar: `sign_out` ist eine freie Funktion ohne
  Zugriff auf die Instanz der Suche.
- Der übernommene Test prüft nach 31 s: grün.
- `streamlink()` prüft gegen `cache.last()`. Nach dem Leeren sind Kanäle des alten Kontos nicht
  mehr startbar.

**TLS** (`twitch.rs:97-104`, `media.rs:31-48`).

- `client()` ersetzt nur `tls` in den `CommonFields` und lässt `timeout` und den Rest stehen.
  Beide Clients, alle Wege (`with_endpoints`, `start_sign_in`, `finish_sign_in`, `sign_out`)
  gehen darüber.
- `twitch-no-effect` meldet `poll_interval`, `mode ≠ full` und `tls ≠ default`, mit deutschem
  Text in `messages.ts:74`. Warnungen erscheinen beim Speichern und auf der Seite „Diagnose“.
- Der übernommene Test `tls_wirkt_obwohl_als_wirkungslos_beschrieben` ist grün; `media.rs` hat
  einen eigenen Test.

**Abmelden** (`twitch.rs:1129-1157`).

- Beide Tokens werden widerrufen. Das Refresh-Token ist für die Schwärzung registriert
  (`register_secret`), das Access-Token über `set_secret("token")`.
- Gegenprobe `abmelden_widerruft_beide_tokens`: zwei POST an `revoke` mit `client_id`, erst
  `token=<access>`, dann `token=<refresh>`, danach ist der Eintrag weg.

**Anmeldung** (`twitch.rs:1052-1124`).

- Abbrechen wird alle 250 ms geprüft. Gegenprobe `abbrechen_wirkt_sofort`: Bei `interval = 30`
  endet sie nach etwa 300 ms mit `cancelled`, ohne Anfrage.
- Vorübergehende Fehler (`Unreachable`, `Timeout`, `RateLimited`, `Server`) fragen nach dem
  Intervall erneut. Die Frist des Codes begrenzt die Schleife. Gegenprobe
  `anmeldung_uebersteht_einen_ausfall_beim_abfragen`: erst 503, dann das Token.
- Die Oberfläche zeigt nach „Abbrechen“ keinen Fehler (`TwitchAccount.svelte:62-73`, Test in
  `pages.test.ts`).
- Offen bleibt aus v5-N6: Scheitert `validate` direkt nach der Freigabe (`:1080-1082`), ist das
  erteilte Token verloren (N4).

**Streamlink-Ausgabe** (`twitch.rs:906-922`).

- `read_until(b'\n')` mit `from_utf8_lossy` liest bis zum Ende.
- Der übernommene Test mit `findstr.exe` liefert auf diesem deutschen Windows die Meldung mit
  „best“.

**Reihenfolge** (`twitch.rs:941-955`).

- Nur mit dem Schlüsselwort und ohne Text setzt die Suche `relevance` von 1.0 abwärts bis über
  0.5. `rank.rs:78-80` übernimmt den Wert unverändert, `sort_ranked` ordnet nach Punkten.
- Twitch liefert `streams/followed` nach Zuschauern absteigend. Die Aussage „most viewers
  first“ (`docs/integrations.md:732`) stimmt jetzt.
- Mit Text greift das übliche Matching. Häufig Geöffnetes rückt über die Frecency weiter nach
  vorn, wie überall im Launcher.
- Ein Test fehlt (N3).

**Geheimnisse.**

- Neue Log-Zeilen:
  - `Twitch refresh token refused`: Fehler des `id`-Clients, das Refresh-Token ist registriert;
  - `expired Twitch sign-in not removed`: Credential Manager, ohne Wert;
  - `Twitch token not validated`: `secret_header`;
  - `Twitch sign-in: no answer`: Gerätecode registriert.
- `ask_validate` legt das Token nur über `secret_header` an.
- Keine Meldung trägt ein Token. Der übernommene Test `kein_geheimnis_in_fehlermeldungen` ist
  grün.

**Doku.**

- `SECURITY.md:21-24` beschreibt die Streamlink-Ausnahme genau: `.exe`, zwei Argumente,
  Zeichenmenge.
- Twitch steht im Roadmap-Inventar.
- `docs/configuration.md:462-464` beschreibt `tls`, `poll_interval` und `mode` richtig.
- `docs/integrations.md:753-768` erklärt Sperre, `validate`, Löschen, Abmelden und den fehlenden
  Streamlink. Kleine Ungenauigkeiten nennt N4.

## Kriterien

| Kriterium | Gewicht | Note | Begründung |
|---|---|---|---|
| Korrektheit & Robustheit | 30 % | 8.8 | M1, M2, N1–N3 und N5 sind behoben, ohne Verklemmung und ohne neues Rennen; vorübergehende Fehler beim Abfragen und bei `validate` beenden nichts. Abzug: Das Löschen bei 400/401 trifft auch eine gültige Anmeldung bei falscher `client_id` (P5v6-N1). Ein Fehler von `validate` nach der Freigabe verliert weiter das Token (N4). |
| Feature-Vollständigkeit | 20 % | 9.0 | Alles Verlangte ist da. Die Liste steht nun nach Zuschauern, ein fehlender Streamlink wird genannt, Abbrechen wirkt sofort. Streamlink wird weiter nur beim Aufbau gesucht. |
| Sicherheit | 15 % | 9.0 | Twitch-Verkehr nur mit Standard-TLS. Ein abgelehntes Token geht nicht wieder hinaus, beide Tokens werden widerrufen, die Ausnahme steht in `SECURITY.md`. Keine Geheimnisse in Fehlern oder Logs. Kein Kommentar an `action_allowed`. |
| Testqualität & Abdeckung | 15 % | 8.3 | Die 9 Reviewer-Tests aus Versuch 5 sind übernommen und grün, dazu ein UI-Test und ein Konfigurationstest. Ohne Test bleiben `validate` (stündlich, 401, Ausfall), das Abfragen nach einem Ausfall, das schnelle Abbrechen, beide Widerrufe und die Reihenfolge über `relevance`. Die Namen und Kommentare der übernommenen Tests beschreiben noch den Fehler (P5v6-N3). |
| Codequalität & Architektur | 10 % | 8.8 | Die prozessweite Sperre ist klein und klar begründet. `client()` bündelt die TLS-Regel, `session(refused)` ist eine gute Lösung für N3. `checked_session` und das `validate` in `fetch` doppeln sich ein wenig. |
| Dokumentation | 10 % | 8.7 | Alle Punkte aus v5-N4 sind erledigt, Ablauf und Grenzen sind gut beschrieben. Kleinigkeiten: Nur die *erste* Suche nach dem Löschen sagt „abgelaufen“, danach „Nicht angemeldet“. In `SECURITY.md` und `integrations.md` sind Zeilen nicht umbrochen (N4). |

**Gewichtete Rechnung:** 0.30·8.8 + 0.20·9.0 + 0.15·9.0 + 0.15·8.3 + 0.10·8.8 + 0.10·8.7
= 2.64 + 1.80 + 1.35 + 1.245 + 0.88 + 0.87 = **8.785 ≈ 8.8**

## Status der Befunde aus Versuch 5

| Befund | Status | Beleg |
|---|---|---|
| P5v5-M1 – abgelehntes Refresh-Token bei jeder Suche | **behoben** | `twitch.rs:563-570`; Test `abgelehntes_refresh_token_geht_bei_jeder_suche_hinaus` grün (1 von 6) |
| P5v5-M2 – abgelaufene Anmeldung gilt als angemeldet | **behoben** | Eintrag gelöscht → `signed_in_as` = `None`, Karte bietet „Bei Twitch anmelden“; Test grün. Eine offene Karte erfährt es erst beim nächsten Lesen (N4). |
| P5v5-M3 – `tls` wirkt verdeckt | **behoben** | `twitch.rs:97-104`, Warnung `twitch-no-effect`; Tests grün |
| P5v5-N1 – Liste nach dem Abmelden bis 5 min | **behoben** | `twitch.rs:525-529`; höchstens die Cache-Zeit von 30 s, dokumentiert |
| P5v5-N2 – Abmelden während der Erneuerung | **behoben** | `sign_out` nimmt `sign_in_lock`; Test grün |
| P5v5-N3 – zwei Instanzen, ein Refresh-Token | **behoben** | prozessweite Sperre + `session(refused)`; Test grün |
| P5v5-N4 – Doku | **behoben** | `SECURITY.md`, `relevance`, Roadmap, `configuration.md` |
| P5v5-N5 – Streamlink-Ausgabe außerhalb von UTF-8 | **behoben** | `keep_tail` mit Bytes; Test auf deutschem Windows grün |
| P5v5-N6 – Kleinigkeiten | **weitgehend behoben** | Siehe unten. |

Zu P5v5-N6 im Einzelnen:

- Behoben:
  - Abbrechen in 250 ms, ohne roten Fehler;
  - vorübergehende Fehler beim Abfragen;
  - `validate` stündlich;
  - fehlender konfigurierter Streamlink wird genannt (mit falschem Hinweis im Entwurf,
    P5v6-N2);
  - Kommentar in `ipc.ts`;
  - englische Texte in `twitch.rs`;
  - beide Tokens werden widerrufen.
- Hinweis statt Behebung: Der Rest eines umbenannten Eintrags ist dokumentiert und lässt sich
  auf der Seite „Zugangsdaten“ löschen.
- Offen:
  - `validate` nach der Freigabe;
  - Streamlink wird nur beim Aufbau gesucht;
  - `twitch.no-sign-in` nur englisch (intern, praktisch unerreichbar).

## Status der offenen Punkte von Phase 5

Der Commit berührt keine der früheren Stellen außerhalb von Twitch. Unverändert offen
(Niedrig):

- P5v4-N1: `SECURITY.md` nennt die fünf neu geschützten Systeme nicht.
- P5v4-N2: Tests für Aktionen und Abfragen in der Wartezeit, die Kubernetes-403, die Meldung
  ohne Secret und `CONNECT_MAX` fehlen.
- P5v4-N3: Kleinigkeiten.
- Aus Versuch 3:
  - P5v3-N2 (`stale_limit` und langes `poll_interval`);
  - die gleichzeitigen Gitea-Besitzer;
  - Komodo prüft gegen den Cache.

## Neue Befunde

### Niedrig

**P5v6-N1 – Eine falsche `client_id` löscht eine gültige Anmeldung.**
`crates/integrations/src/twitch.rs:563-570`, `:704-709`, `:259-263`.

- `renew` löscht bei *jeder* 400/401, gleich welcher Grund.
- Ablauf bei einem Tippfehler in der gespeicherten `client_id`:
  - `streams/followed` antwortet 401 („Client ID and OAuth token do not match“).
  - Die Erneuerung mit der falschen Client-ID antwortet 400 („Invalid client“).
  - Das Paar wird gelöscht.
- Nach dem Korrigieren ist niemand mehr angemeldet, obwohl das Refresh-Token zur richtigen
  Client-ID weiter gilt. Man muss sich neu anmelden; Daten gehen nicht verloren.
- Wechselt man die Client-ID absichtlich, ist das Löschen dagegen richtig.
- Belegt mit dem Reviewer-Test `befund_eine_falsche_client_id_loescht_die_anmeldung`.
- Vorschlag:
  - `validate` liefert die `client_id` des Tokens. Weicht sie von der konfigurierten ab,
    meldet die Suche „Anmeldung gehört zu einer anderen Client-ID“, ohne zu erneuern oder zu
    löschen.
  - Alternativ nur bei der Meldung „Invalid refresh token“ löschen.

**P5v6-N2 – Ein ungespeicherter `streamlink`-Pfad heißt „gibt es nicht“.**
`ui/src/settings/pages/TwitchAccount.svelte:35-37`, `ui/src/settings/pages/Integrations.svelte:219`.

- Die beiden Werte stammen aus verschiedenen Ständen:
  - `configured` ist der Entwurf (`entry.streamlink`);
  - `streamlink` ist der Fund des Backends zum *gespeicherten* Eintrag.
- Wer einen anderen, vorhandenen Pfad eintippt, liest bis zum Speichern „Den angegebenen
  Streamlink gibt es nicht; verwendet wird …“. Das widerspricht der Regel des Auftraggebers,
  nur Zutreffendes anzuzeigen.
- Belegt mit dem Reviewer-Test `befund_ein_ungespeicherter_pfad_heisst_nicht_vorhanden`.
- Vorschlag: Den Hinweis nur zeigen, wenn der Eintrag nicht `edited` ist, oder den
  gespeicherten Wert vergleichen.

**P5v6-N3 – Tests für das neue Verhalten fehlen; die übernommenen Tests heißen noch nach dem
Fehler.**

- Ohne Test in den regulären Suiten:
  - `validate`: beim ersten Abruf, 401 → Erneuerung, Ausfall → Liste trotzdem;
  - das erneute Abfragen nach einem Ausfall;
  - das schnelle Abbrechen;
  - der Widerruf beider Tokens;
  - das Nicht-Löschen bei 429/5xx;
  - die Reihenfolge über `relevance` (`twitch.rs:941-955`). Den Weg durch die Engine prüft
    kein Test.
- Die Reviewer-Gegenproben dieses Versuchs decken das meiste davon ab, nur die Reihenfolge
  nicht.
- In `crates/integrations/tests/review_phase5_v5.rs` beschreiben die Namen und Kommentare der
  früheren `befund_`-Tests noch den Fehler, nicht das jetzt geprüfte Verhalten. Beispiel:
  `abgelehntes_refresh_token_geht_bei_jeder_suche_hinaus` (`:195-196`) prüft das Gegenteil
  seines Namens.

**P5v6-N4 – Kleinigkeiten.**

- `docs/integrations.md:757`: „the search says the sign-in has expired“ gilt nur für die
  *erste* Suche. Nach dem Löschen sagen die folgenden „Nicht bei Twitch angemeldet“.
- Eine offene Karte zeigt nach dem Löschen durch die Suche weiter „Angemeldet als …“, bis zum
  nächsten Speichern oder Öffnen (`TwitchAccount.svelte:53-57`). „Abmelden“ hilft dann, ist aber
  ein Umweg.
- `check()` fragt `validate` zweimal (`twitch.rs:724-725`: `checked_session` und `fetch` der
  frischen Instanz).
- Aus v5-N6 offen:
  - `validate` direkt nach der Freigabe verliert bei einem Fehler das erteilte Token
    (`twitch.rs:1080-1082`).
  - Streamlink wird nur beim Aufbau gesucht.
  - `twitch.no-sign-in` und „cannot encode the Twitch sign-in“ sind nur englisch.
  - Kein Kommentar an `action_allowed` (`crates/core/src/engine.rs:734-737`), dass `Invoke`
    einem Provider das Starten eines Programms erlaubt.
- `SECURITY.md:24` (156 Zeichen) und `docs/integrations.md:759` sind nicht umbrochen.

## Reviewer-Tests

`review-tests/phase-5-attempt-6.rs`, Ziel `crates/integrations/tests/review_phase5_v6.rs`:

| Test | Ergebnis | Belegt |
|---|---|---|
| `suche_pruefung_und_abmelden_zugleich_verklemmen_nicht` | grün | keine Verklemmung, ≤ 1 Erneuerung, danach abgemeldet |
| `validate_401_erneuert_einmal` | grün | 401 von `validate` → eine Erneuerung, Liste mit neuem Token |
| `validate_ausfall_beendet_nichts` | grün | 503 von `validate`: Liste trotzdem, nichts erneuert oder gelöscht |
| `erneuerung_mit_429_oder_500_loescht_nicht` | grün | nur 400/401 löschen |
| `abmelden_widerruft_beide_tokens` | grün | zwei Widerrufe, Eintrag weg |
| `anmeldung_uebersteht_einen_ausfall_beim_abfragen` | grün | 503 beim Abfragen, dann Token |
| `abbrechen_wirkt_sofort` | grün | Abbruch nach ≈ 300 ms bei `interval = 30` |
| `befund_eine_falsche_client_id_loescht_die_anmeldung` | rot | P5v6-N1 |

`review-tests/phase-5-attempt-6.test.ts`, Ziel `ui/src/review/phase-5-attempt-6.test.ts`:

| Test | Ergebnis | Belegt |
|---|---|---|
| `ein gespeicherter, vorhandener Pfad ergibt keinen Hinweis` | grün | Gegenprobe |
| `befund_ein_ungespeicherter_pfad_heisst_nicht_vorhanden` | rot | P5v6-N2 |

Wer die Befunde behebt, übernimmt die Dateien an die genannten Orte und entfernt das Präfix
`befund_`, sobald ein Test besteht.

## Was für 8.5 fehlt

Nichts; die Schwelle ist erreicht. Wünschenswert sind P5v6-N1 bis N4. Am meisten bringt es, die
Gegenproben dieses Versuchs zu übernehmen und einen Test für die Reihenfolge zu ergänzen (N3).

# Review Phase 5 – Network, home and services (Versuch 5, Nachtrag, Twitch)

**Note: 8.2 / 10** — NICHT BESTANDEN (Schwelle 8.5)

Geprüfter Stand: Branch `twitch`, Commit `b28ec42` („Twitch integration: live followed channels,
device code sign-in, Streamlink“), ein Commit auf `main` = `62141b5`. Diff: `git diff
main...twitch` (24 Dateien, +2186/−9). Gegenstand:

- Konfiguration `crates/config/src/integrations/media.rs` (`TwitchConfig`: `client_id`,
  `streamlink`) und das neu erzeugte Schema.
- `crates/integrations/src/twitch.rs` (1507 Zeilen):
  - Gerätecode-Anmeldung (`start_sign_in`, `finish_sign_in`, `sign_out`);
  - Token und Refresh-Token als JSON unter `scry/twitch/<name>`;
  - Erneuerung unter einem Mutex;
  - `streams/followed` mit Seiten, Profilbilder über `users`;
  - Items und Aktionen, Streamlink über eine eigene `Invoke`-Aktion;
  - Verbindungsprüfung.
- `crates/integrations/src/lib.rs`: Aufbau ohne Statusquelle, `check_connection`.
- App: `app/src/commands.rs` (fünf `twitch_*`-Befehle), `state.rs`, `lib.rs`, `build.rs`,
  `capabilities/settings.json`.
- Oberfläche: `TwitchAccount.svelte`, `Integrations.svelte`, `rules.ts`, `labels.ts`,
  `texts.ts`, `messages.ts`, `ipc.ts`, `Icon.svelte`; Tests in `pages.test.ts`,
  `rules.test.ts`.
- Doku: `docs/integrations.md` (Twitch), `docs/configuration.md`, `CHANGELOG.md`, `README.md`.

Auftrag des Auftraggebers: schnell sehen, wer live ist und was gestreamt wird, dazu ein
Shortcut zum Öffnen. Entscheidungen: gefolgte Kanäle automatisch (Gerätecode), Enter öffnet im
Browser, Zusatzaktionen Streamlink, Chat und Adresse kopieren.

## Zusammenfassung

Die Integration ist sauber gebaut und erfüllt den Auftrag. Der Normalfall ist gut getestet:
Liste, Erneuerung, Anmeldung, Abmeldung, Streamlink-Grenzen.

- **Twitch-API: richtig.** Die Aufrufe stimmen mit der Doku von Twitch überein:
  - Gerätecode: `POST oauth2/device` mit `client_id` und `scopes`, danach `POST oauth2/token`
    mit `client_id`, `scopes`, `device_code` und dem URN-Grant.
  - Erneuerung als öffentlicher Client ohne Secret, das neue Paar wird jedes Mal gespeichert.
  - `validate` mit `Authorization: OAuth …`, `revoke` mit `client_id` und `token`.
  - `streams/followed` mit `user_id`, `first=100` und `after`; `users` mit bis zu 100 `id`.
  - `authorization_pending`, `slow_down` (+5 s) und `access_denied` werden am Feld `message`
    der 400 erkannt.
  - POST wird nicht wiederholt (`scry-net` wiederholt nur idempotente Methoden). Ein
    wiederholter Refresh würde sonst das einmal verwendbare Token verbrauchen.
- **Geheimnisse: richtig behandelt.**
  - Token, Refresh-Token und Gerätecode sind `SecretString` und für die Schwärzung
    registriert (`set_secret`, `secret_header`).
  - Ein Parserfehler des gespeicherten JSON wird nicht weitergegeben (`twitch.rs:183`).
  - `PendingSignIn` zeigt im `Debug` keinen Gerätecode. Der Gerätecode verlässt das Backend
    nie: `TwitchCode` enthält nur Benutzercode, Seite und Laufzeit.
  - Die Bestätigungsseite wird nur geöffnet, wenn sie https auf `twitch.tv` ist.
  - Gegenprobe (Reviewer-Test): Ein Fehlertext, der das Refresh-Token wiederholt, erscheint
    geschwärzt.
- **Die Streamlink-Ausnahme ist vertretbar**, siehe unten. Es fehlt nur der Eintrag in
  `SECURITY.md`.
- **Die gezeigten Felder wirken.** `client_id`, `streamlink`, `keyword`, `timeout` und
  `enabled` wirken. Ausgeblendet sind `mode`, `poll_interval` und `tls`. Ein leeres
  `streamlink` zeigt den gefundenen Pfad, statt ihn abzufragen.

Durchgefallen ist der Stand an den Rändern des Anmeldezustands:

- **M1:** Ein abgelehntes Refresh-Token geht bei jeder Suche wieder hinaus, auch bei globalen
  Suchen ohne Schlüsselwort. Es gibt keinen `SignInGuard`, die Anmeldung bleibt unverändert
  liegen. Gemessen: 6 Suchen, 6 Anfragen. Das ist genau das Muster, das P5v2-M2 und P5v3-M1 für
  alle übrigen Module beseitigt haben.
- **M2:** Eine abgelaufene Anmeldung zeigt widersprüchliche Texte.
  - Die Suche sagt: „in den Einstellungen neu anmelden“.
  - Die Einstellungen zeigen weiter „Angemeldet als …“ und bieten nur „Abmelden“ an.
- **M3:** `tls` gilt in Doku und Oberfläche als wirkungslos und ist ausgeblendet. Es wirkt aber
  auf beide Clients, auch `insecure_skip_verify` für den Verkehr mit den Tokens.
- Dazu Rennen bei Abmeldung und Erneuerung (N1–N3), eine Lücke beim Lesen der
  Streamlink-Ausgabe (N5) und Doku-Fehler (N4).

## Prüfläufe

Werkzeuge aus `%USERPROFILE%\.cargo\bin`, Git Bash, gemeinsamer Target-Ordner des Checkouts.
Keine echte Anfrage an Twitch; die echte App wurde nicht gestartet.

| Prüfung | Ergebnis |
|---|---|
| `cargo fmt --all -- --check` | grün |
| `cargo clippy --workspace --all-targets -- -D warnings` | grün |
| `cargo test --workspace` | grün im ersten Lauf: 919 bestanden, 0 fehlgeschlagen, 12 ignoriert (64 Ergebniszeilen inkl. Doc-Tests). Darunter 11 neue Tests in `twitch.rs` und 2 in `media.rs`. `review_phase4_v2::a_connection_check_reports_problems_worst_first` ist nicht ausgefallen. |
| `ui/`: `npm run check` | grün (4515 Dateien, 0 Fehler, 0 Warnungen) |
| `ui/`: `npm test` | grün: 35 Dateien, 283 Tests |
| Reviewer-Tests `review-tests/phase-5-attempt-5.rs` (vorübergehend als `crates/integrations/tests/review_phase5_v5.rs`) | 2 Gegenproben grün, 7 `befund_`-Tests rot wie erwartet; `clippy -D warnings` grün. Die Kopie ist wieder entfernt. |

## Bewertung der Streamlink-Ausnahme

`action_allowed` (`crates/core/src/engine.rs:737`) verbietet entfernten Providern `Launch` und
`Reveal`, lässt `Invoke` aber für alle durch. Die Ausnahme liegt deshalb im Provider, nicht in
der Engine. Geprüft:

- **Programmwahl** (`twitch.rs:378-418`):
  - Nur ein absoluter Pfad mit der Endung `.exe`, der eine Datei ist. `.cmd` und `.bat` sind
    ausgeschlossen. Damit gibt es keine Auswertung der Argumente durch `cmd.exe`, also keine
    Klasse „BatBadBut“.
  - Der Pfad kommt aus `scry.toml` (Nutzer), aus absoluten PATH-Einträgen oder aus den zwei
    Installationsordnern. Das Arbeitsverzeichnis wird nicht durchsucht.
  - Twitch kann den Pfad nie bestimmen.
- **Argumente** (`twitch.rs:743-761, 773-774`):
  - Genau `https://www.twitch.tv/<login>` und `best`.
  - `login` muss `[a-z0-9_]{1,25}` sein und in der letzten Liste stehen (`cache.last()`).
  - Die Oberfläche sendet nur Item- und Aktions-ID; die Engine löst sie gegen ihre eigene
    Ergebnisliste auf.
  - Reviewer-Gegenprobe: `x&calc`, `../x`, `bad login` und nicht gelistete Kanäle werden
    abgelehnt (Modultest). Mit `findstr.exe` als Stand-in kommen genau Adresse und `best` an.
- **Prozess:**
  - `CREATE_NO_WINDOW`, `stdin` null, `stdout`/`stderr` werden dauernd geleert.
  - `kill_on_drop(false)`: Der Player läuft nach der Frist von 5 s weiter.
  - Ein Ende in der Frist ist ein Fehler mit dem Ende der Ausgabe. Die Lücke beim Lesen nennt
    N5.
- **Risiko `Safe`:** passt. Die Aktion ändert nichts, das Programm ist ein lokales des Nutzers.
- **Restrisiko:** Die Ausnahme ist nur in `twitch.rs` und `docs/integrations.md` beschrieben.
  `SECURITY.md:20-21` sagt weiter „Results of remote systems may only open web addresses“
  (N4). Ein künftiges Modul könnte über `Invoke` dasselbe tun, ohne dass es auffällt. Ein Satz
  in `SECURITY.md` und ein Kommentar an `action_allowed` würden die Regel festhalten.

Urteil: Die Ausnahme ist eng, richtig begrenzt und vertretbar.

## Kriterien

| Kriterium | Gewicht | Note | Begründung |
|---|---|---|---|
| Korrektheit & Robustheit | 30 % | 7.8 | API-Aufrufe richtig, Normalfall robust. Ein abgelehntes Refresh-Token geht bei jeder Suche hinaus (M1). Der Anmeldezustand ist widersprüchlich (M2). Rennen bei Abmeldung und Erneuerung (N1–N3), Ausgabe von Streamlink geht verloren (N5). |
| Feature-Vollständigkeit | 20 % | 9.0 | Alles Verlangte ist da: Live-Liste mit Kategorie, Titel, Zuschauern und Bild, Enter öffnet, Chat, Kopieren, Streamlink, Gerätecode, Prüfung. Die Liste steht alphabetisch statt „most viewers first“ (N4). |
| Sicherheit | 15 % | 8.3 | Secrets vorbildlich, Scope minimal, Bestätigungsseite geprüft, Streamlink eng. Abzüge: `tls` wirkt verdeckt, auch `insecure_skip_verify` (M3). Abgelehnte Zugangsdaten gehen wiederholt hinaus (M1). `SECURITY.md` kennt die Ausnahme nicht (N4). |
| Testqualität & Abdeckung | 15 % | 8.0 | 11 gute Modultests (wiremock) und 2 UI-Tests. Es fehlen Tests für Nebenläufigkeit über Instanzen, Abmelden während der Erneuerung, `slow_down`, Ablauf des Codes, `check()` und Netzfehler beim Abfragen. |
| Codequalität & Architektur | 10 % | 8.7 | Klar gegliedert, gut kommentiert, Schichten eingehalten. Der Mutex gilt je Instanz statt je Eintrag im Credential Manager (N3). |
| Dokumentation | 10 % | 7.8 | Einrichtung und Ablauf gut erklärt. Falsch: `tls` „no effect“, „most viewers first“. `SECURITY.md` und das Inventar der Roadmap fehlen (N4). |

**Gewichtete Rechnung:** 0.30·7.8 + 0.20·9.0 + 0.15·8.3 + 0.15·8.0 + 0.10·8.7 + 0.10·7.8
= 2.34 + 1.80 + 1.245 + 1.20 + 0.87 + 0.78 = **8.235 ≈ 8.2**

## Status der offenen Punkte von Phase 5

Der Commit berührt keine der früheren Stellen. Alle Punkte aus Versuch 4 bleiben unverändert
offen (Niedrig):

- P5v4-N1: `SECURITY.md` nennt die fünf neu geschützten Systeme nicht.
- P5v4-N2: Tests für Aktionen und Abfragen in der Wartezeit, die Kubernetes-403, die Meldung
  ohne Secret und `CONNECT_MAX` fehlen.
- P5v4-N3: Kleinigkeiten.
- Aus Versuch 3:
  - P5v3-N2 (`stale_limit` und langes `poll_interval`);
  - die gleichzeitigen Gitea-Besitzer;
  - Komodo prüft gegen den Cache.

## Neue Befunde

### Mittel

**P5v5-M1 – Ein abgelehntes Refresh-Token geht bei jeder Suche erneut an Twitch.**
`crates/integrations/src/twitch.rs:483-522`, `:848-857`.

- Wo der Fehler entsteht:
  - Lehnt Twitch das Refresh-Token ab (400/401), gibt `renew` `twitch-signed-out` zurück.
  - Die Anmeldung bleibt aber unverändert im Credential Manager liegen.
  - Fehler hält der Cache nicht fest.
- Folge:
  - Jede weitere Suche liest denselben Eintrag und schickt dasselbe tote Token wieder an
    `oauth2/token`.
  - Das gilt auch für globale Suchen ohne Schlüsselwort: `search` fragt bei jedem nicht leeren
    Text.
  - Gemessen: 6 Suchen „f“ … „factor“ ergeben 6 Erneuerungen (Reviewer-Test
    `befund_abgelehntes_refresh_token_geht_bei_jeder_suche_hinaus`).
  - Dasselbe gilt für ein Token, das nach einem Wechsel der `client_id` nicht mehr passt.
- Die übrigen Module schützt dagegen der `SignInGuard` (P5v2-M2, P5v3-M1).
- Vorschlag: In `renew` die Ablehnung festhalten, z. B. einen `SignInGuard` auf das
  Refresh-Token, oder die Anmeldung als abgelaufen markieren. Bis zu einer neuen Anmeldung
  nicht mehr senden.

**P5v5-M2 – Eine abgelaufene Anmeldung gilt in den Einstellungen als angemeldet.**
`twitch.rs:1035-1040` (`signed_in_as`), `ui/src/settings/pages/TwitchAccount.svelte:88-90`.

- Nach einer abgelehnten Erneuerung sagt die Suche: „Die Twitch-Anmeldung ist abgelaufen; in
  den Einstellungen unter Integrationen neu anmelden“.
- Die Karte zeigt dagegen „Angemeldet als viewer“ und nur „Abmelden“. `signed_in_as` liest nur
  den Eintrag, nicht dessen Gültigkeit.
- Der Weg „Abmelden, dann Anmelden“ funktioniert, ist aber nicht zu erkennen. Dasselbe gilt nach
  einem Wechsel der `client_id`.
- Belegt mit dem Reviewer-Test
  `befund_abgelaufene_anmeldung_gilt_in_den_einstellungen_als_angemeldet`.
- Vorschlag: Die abgelehnte Anmeldung im Eintrag kennzeichnen (siehe M1) und in
  `TwitchState` melden. Die Karte zeigt dann „abgelaufen“ und „Neu anmelden“.

**P5v5-M3 – `tls` heißt „ohne Wirkung“ und ist ausgeblendet, wirkt aber.**
`ui/src/settings/rules.ts:59`, `docs/configuration.md:462`,
`crates/integrations/src/common.rs:139`, `twitch.rs:457-458`.

- `common::http` gibt die TLS-Optionen des Eintrags an beide Clients weiter (`api.twitch.tv`
  und `id.twitch.tv`):
  - Ein Fingerabdruck pinnt beide Clients auf ein Zertifikat.
  - `ca_file` erweitert das Vertrauen.
  - `insecure_skip_verify = true` schaltet die Prüfung der Zertifikate für den Verkehr ab,
    der Access-Token, Refresh-Token und Gerätecode trägt.
- Die Warnung `tls-insecure` erscheint zwar, aber auf einem Feld, das die Oberfläche nicht
  zeigt. Die Doku sagt dazu ausdrücklich „no effect“.
- Belegt mit dem Reviewer-Test `befund_tls_wirkt_obwohl_als_wirkungslos_beschrieben`: Ein
  ungültiger Fingerabdruck verhindert den Aufbau der Instanz.
- Vorschlag: Twitch baut seine Clients mit `Tls::default()` und meldet ein gesetztes `tls` als
  Warnung „wird ignoriert“. Oder Twitch zeigt das Feld und dokumentiert es richtig.

### Niedrig

**P5v5-N1 – Nach dem Abmelden bleibt die Liste bis zu 5 min.** `twitch.rs:610-627`,
`common.rs:252-285`.

- `Cache::get` liefert nach einem fehlgeschlagenen Abruf den alten Stand, bis
  `stale_limit(30 s)` = 300 s. Das gilt auch für `twitch-signed-out`.
- Nach „Abmelden“ zeigt die Suche die Kanäle des abgemeldeten Kontos also noch bis zu
  5 min, nur als „veraltet“ markiert. Der Hinweis „nicht angemeldet“ erscheint so lange nicht.
- Belegt mit dem Reviewer-Test `befund_nach_dem_abmelden_bleibt_die_liste`.
- Vorschlag: Bei `Unauthorized` den Cache leeren (`invalidate`), statt den alten Stand zu
  liefern.

**P5v5-N2 – Ein Abmelden während einer Erneuerung wird überschrieben.** `twitch.rs:483-512`,
`:1010-1032`.

- `sign_out` nimmt den Mutex der Erneuerung nicht.
- Läuft gerade eine Erneuerung, schreibt sie das neue Paar nach dem Löschen zurück. Scry ist
  danach wieder angemeldet, mit gültigem Token.
- Belegt mit dem Reviewer-Test `befund_abmelden_waehrend_der_erneuerung_meldet_wieder_an`
  (Antwort um 600 ms verzögert).
- Das Fenster ist eine Erneuerung lang, etwa alle vier Stunden.

**P5v5-N3 – Zwei Instanzen erneuern mit demselben Refresh-Token.**
`crates/integrations/src/lib.rs:407`, `twitch.rs:428`.

- `check_connection` baut eine eigene `Twitch`-Instanz mit eigenem Mutex.
- Fällt die Prüfung mit einer Suche in die Erneuerung, geht das einmal verwendbare Token
  zweimal hinaus. Eine Seite meldet dann „abgelaufen“, obwohl die gespeicherte Anmeldung gilt.
- Belegt mit dem Reviewer-Test `befund_zwei_instanzen_erneuern_mit_demselben_refresh_token`.
- Vorschlag:
  - ein Mutex je Ziel im Credential Manager, z. B. eine statische Map;
  - oder: nach einer 400 den Eintrag neu lesen und mit einem inzwischen gespeicherten neuen
    Paar weitermachen.

**P5v5-N4 – Doku.**

- `SECURITY.md:20-21` sagt „Results of remote systems may only open web addresses“; die
  Streamlink-Ausnahme fehlt.
- `docs/integrations.md:732` sagt „most viewers first“. Twitch setzt keine `relevance`. Mit
  leerem Text bewertet `rank.rs:82-83` alle gleich, `sort_ranked` (`engine.rs`) sortiert dann
  nach Titel, also alphabetisch. Entweder `relevance` nach Zuschauern setzen oder den Satz
  ändern.
- `docs/configuration.md:462`: `tls` „no effect“ ist falsch (M3).
- `docs/roadmap.md`, „Integration inventory“: Twitch fehlt. `README.md` verweist darauf.

**P5v5-N5 – Die Ausgabe von Streamlink geht verloren, sobald sie kein UTF-8 ist.**
`twitch.rs:828-836`.

- `keep_tail` liest mit `lines()`. Beim ersten ungültigen Byte endet die Schleife, der Leser
  wird fallen gelassen und die Pipe geschlossen.
- Streamlink (Python) schreibt in eine Pipe in der ANSI-Codepage. Ein Pfad mit Umlaut in einer
  Meldung (etwa der des Players) kann reichen.
- Folgen:
  - Ab dann fehlt die Meldung („Streamlink ended (1)“ ohne Grund).
  - Jeder weitere Schreibversuch von Streamlink geht in eine geschlossene Pipe.
- Belegt mit dem Reviewer-Test `befund_streamlink_ausgabe_ausserhalb_von_utf8_geht_verloren`.
  `findstr.exe` meldet auf diesem deutschen Windows „best kann nicht geöffnet werden.“ mit
  0xF6; auf einem englischen Windows besteht der Test.
- Vorschlag: Bytes lesen und mit `String::from_utf8_lossy` zerlegen; bis zum Ende lesen.

**P5v5-N6 – Kleinigkeiten.**

- „Abbrechen“ wirkt erst nach dem nächsten Schlaf von `interval` (≥ 5 s, nach `slow_down`
  mehr), `twitch.rs:944-951`. Danach erscheint „Anmeldung abgebrochen“ als Fehler (rot),
  `TwitchAccount.svelte:60`.
- Ein einzelner Netzfehler beim Abfragen beendet die Anmeldung (`twitch.rs:1003`). Scheitert
  `validate` nach der Freigabe, ist das erteilte Token verloren (`:968-970`).
- Twitch verlangt von Anwendungen mit OAuth-Sitzung ein `validate` beim Start und stündlich.
  Scry fragt `validate` nur in der Verbindungsprüfung.
- Ein umbenannter oder gelöschter Eintrag lässt `scry/twitch/<alter Name>` mit gültigem
  Refresh-Token im Credential Manager liegen, ohne Widerruf.
- Ein gesetzter, absoluter, aber fehlender `streamlink`-Pfad fällt still auf PATH zurück; die
  Konfiguration warnt nur bei relativ oder nicht `.exe` (`twitch.rs:404-409`, `media.rs`).
  Streamlink wird nur beim Aufbau gesucht (`twitch.rs:446`): Nach der Installation fehlt die
  Aktion bis zum Neuladen.
- `ui/src/lib/ipc.ts:128`: Der Kommentar von `ConnectionReport` steht jetzt über
  `TwitchState`.
- Nur englisch:
  - `twitch.rs:187` („… is not a Twitch sign-in of Scry“);
  - `:757` („is not a live channel of the list“);
  - `twitch.no-sign-in` in `commands.rs`.
- `sign_out` widerruft nur das Access-Token. Ob Twitch damit auch das Refresh-Token entwertet,
  ist nicht belegt; das Refresh-Token mitzuwiderrufen wäre sicherer.

## Reviewer-Tests

`review-tests/phase-5-attempt-5.rs`, Ziel `crates/integrations/tests/review_phase5_v5.rs`:

| Test | Ergebnis | Belegt |
|---|---|---|
| `gleichzeitige_suchen_erneuern_einmal` | grün | 8 gleichzeitige Suchen, 1 Erneuerung |
| `kein_geheimnis_in_fehlermeldungen` | grün | geschwärztes Refresh-Token, Anmeldung bleibt bei 503 |
| `befund_streamlink_ausgabe_ausserhalb_von_utf8_geht_verloren` | rot (deutsches Windows) | N5; zugleich Gegenprobe Argumente und Frist |
| `befund_abgelehntes_refresh_token_geht_bei_jeder_suche_hinaus` | rot (6 von 6) | M1 |
| `befund_abgelaufene_anmeldung_gilt_in_den_einstellungen_als_angemeldet` | rot | M2 |
| `befund_nach_dem_abmelden_bleibt_die_liste` | rot | N1 |
| `befund_abmelden_waehrend_der_erneuerung_meldet_wieder_an` | rot | N2 |
| `befund_zwei_instanzen_erneuern_mit_demselben_refresh_token` | rot | N3 |
| `befund_tls_wirkt_obwohl_als_wirkungslos_beschrieben` | rot | M3 |

Wer die Befunde behebt, übernimmt die Datei als `crates/integrations/tests/review_phase5_v5.rs`
und entfernt das Präfix `befund_`, sobald ein Test besteht.

## Was für 8.5 fehlt

1. **M1:** Ein abgelehntes Refresh-Token darf nicht bei jeder Suche wieder hinausgehen
   (Guard oder Kennzeichen im Eintrag).
2. **M2:** Die Einstellungen zeigen eine abgelaufene Anmeldung als solche und bieten „Neu
   anmelden“ an.
3. **M3:** Twitch ignoriert `tls` sichtbar (Warnung) oder zeigt und dokumentiert es richtig.
4. **N1:** Ein `Unauthorized` leert den Cache, damit nach dem Abmelden keine fremde Liste
   bleibt.
5. **N4:** `SECURITY.md` (Streamlink-Ausnahme), Sortierung oder Satz „most viewers first“,
   Roadmap-Inventar.

N2, N3, N5 und N6 sind wünschenswert; mit 1–5 und den übernommenen Reviewer-Tests reicht es für
die Schwelle.

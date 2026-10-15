# Review Phase 5 – Network, home and services (Versuch 2)

**Note: 8.6 / 10** — BESTANDEN (Schwelle 8.5)

Geprüfter Stand: Branch `phase-5`, Commit `898d2d6` (Worktree `scry-p5`). Gegenstand sind die
Nacharbeiten zu Versuch 1 (Commit `601bd89`, Note 8.2, Bericht
[phase-5-attempt-1.md](phase-5-attempt-1.md)):

- `75af24d`: Synology merkt sich eine abgelehnte Anmeldung, ebenso Home Assistant eine 401;
- `479bdd2`: Home Assistant, OPNsense, UniFi und Vault fragen im Status einmal (`get_fresh`), die
  Suche behält die letzte Antwort;
- `de35b27`: authentik, Uptime Kuma, Traefik, Gitea und GitHub übernehmen einen einmal
  ausgefallenen Teil;
- `ade9d9f`: Doku, übernommene Reviewer-Tests `crates/integrations/tests/review_phase5_v1.rs`,
  Hub-Tests `tests/partial_failures.rs`;
- neue Bausteine in `crates/integrations/src/common.rs`: `AnsweredParts`, `SignInGuard`,
  `Cache::max_age`, `mark_stale_one`.

Danach wurde der ganze Umfang der Phase (zehn Systeme aus Roadmap und Inventar) erneut auf neue
Probleme geprüft. Die Nacharbeit zu Phase 4 (`495c6b1`) prüft
[phase-4-attempt-4.md](phase-4-attempt-4.md), die Everything-Änderung (`fd6d123`)
[phase-3-attempt-6.md](phase-3-attempt-6.md).

## Zusammenfassung

Alle Befunde aus Versuch 1 sind behoben, und zwar gründlich:

- **P5-H1:** Ein abgelehntes DSM-Passwort geht nicht mehr bei jeder Suche hinaus.
  `SignInGuard` wartet nach einer Ablehnung 1 min, dann jeweils doppelt so lange bis 30 min.
  Ein neues Passwort im Credential Manager wird sofort versucht. Netzwerkfehler zählen nicht
  als Ablehnung. Meine Gegenprobe deckt den zweiten Weg ab: Die Sitzung endet (119), die neue
  Anmeldung wird abgelehnt, danach folgen gleichzeitige Suchen und Abfragen. Es gibt keine
  weitere Anmeldung, und die Suche zeigt die letzte Liste. Home Assistant merkt sich eine 401
  ebenso. DSM 6 meldet sich über `auth.cgi` an, ein riskanter Punkt aus Versuch 1.
- **P5-M1:** Alle zehn Module nutzen jetzt `common::clients`, `get_fresh` und die Markierung
  „stale“. Statusabfragen fragen einmal. OPNsense und UniFi holen im Status nur, was er
  braucht (N5).
- **P5-M2:** Teilausfälle behalten ihre letzte Antwort, mit zeitlicher Grenze über
  `AnsweredParts` und mit „stale“ in der Suche. Betroffen sind authentik, Uptime Kuma, Traefik,
  die Besitzer von Gitea und GitHub, die Listen von OPNsense und Synology sowie die
  Outpost-Zustände, Firmware-Prüfungen und Workflow-Urteile. Bei OPNsense, UniFi und Synology
  reißt ein Teil nicht mehr das Ganze mit. Meine Gegenprobe zeigt bei Traefik die Grenze: Die
  dauerhaft fehlende Router-Liste wird bei 100 s und 200 s übernommen, ab 300 s nicht mehr.
- **N1–N6** sind erledigt:
  - Klassen der Binärsensoren;
  - jede Verneinung in einer Traefik-Regel;
  - das sekundäre GitHub-Limit;
  - Doku und Commits ohne Modellnamen;
  - gezielte Statuslisten und begrenzte ETags;
  - Traefik-Router mit dem Host eines Lesezeichens werden ausgeblendet.

Neu sind zwei mittlere Befunde. Beide betreffen die Frage, ob eine Ablehnung weiter
gehämmert wird:

- **P5v2-M1, eine Kehrseite von H1:** Home Assistant wertet die 401 des Bereichs-Templates als
  abgelehntes Token. Diese 401 bekommt jeder Nicht-Administrator. Die Doku empfiehlt einen
  eigenen Benutzer und verspricht für Nicht-Administratoren nur fehlende Bereiche. Stattdessen
  scheitern nach jedem Neuladen der Bereiche (alle 5 min) Suche, Aktionen und Status eine
  Minute lang mit „credentials were rejected“. Der Hub bestätigt das nach zwei Abfragen als
  Störung.
- **P5v2-M2:** Bei den übrigen sechs Systemen mit Anmeldung geht ein abgelehnter Schlüssel
  weiter bei jeder Suche hinaus. `Cache::get` merkt sich keinen Fehlschlag. Belegt sind 6 Anfragen in 6 Suchen
  bei GitHub und 12 bei Traefik mit Basic-Auth. Ein abgelaufenes GitHub-Token löst so bei jeder
  Eingabe eine 401 aus; vor Traefik stehen oft CrowdSec oder fail2ban.

Die Phase ist bestanden. Die beiden Befunde sollten vor dem nächsten Release behoben werden.

## Prüfläufe

Alle Läufe auf dem Stand `898d2d6`, Werkzeuge aus `%USERPROFILE%\.cargo\bin`, `CARGO_TARGET_DIR`
unter `%TEMP%\scry-target-p5`. Ein zweiter Reviewer baute gleichzeitig in `scry-p6`.

| Prüfung | Ergebnis |
|---|---|
| `cargo fmt --all -- --check` | grün |
| `cargo clippy --workspace --all-targets -- -D warnings` | grün |
| `cargo test --workspace` | grün im ersten Lauf: 726 bestanden, 11 ignoriert, 0 fehlgeschlagen. Darunter `scry-integrations` 197 Unit-Tests, `partial_failures` 3, `read_only` 1, `review_phase4_v1` 13, `_v2` 7, `_v3` 8, `review_phase5_v1` 16, `scry-net` 29, `tls_e2e` 6, `scry-status` 12. Keine Zeitüberschreitung, kein Wiederholungslauf nötig. |
| `ui/`: `npm run check` | grün (4491 Dateien, 0 Fehler, 0 Warnungen) |
| `ui/`: `npm test` | grün: 24 Dateien, 182 Tests |
| `cargo test -p scry-win live_query -- --ignored` | 1. Lauf **rot** (`Timeout` nach 3 s), 2. Lauf grün (0,05 s), siehe unten |
| `cargo test -p scry-local live_search -- --ignored` | 1. Lauf **rot** (`Timeout`, auch beim zweiten Versuch im Test), 2. Lauf grün (0,08 s) |

Die Live-Tests gehören zu Phase 3. Beim ersten Lauf, direkt nach dem Bau, arbeitete Everything
die Änderungen im Build-Ordner unter `%TEMP%` ein. Es lief mit 5 CPU-Sekunden in 5 s und
beantwortete keine Abfrage innerhalb von 3 s. Einige Minuten später (0,1 CPU-Sekunden in 3 s)
waren beide grün. Einzelheiten stehen in [phase-3-attempt-6.md](phase-3-attempt-6.md).

**Reviewer-Tests am Zielort:** `review-tests/phase-5-attempt-2.rs` als
`crates/integrations/tests/review_phase5_v2.rs`: 3 bestanden, 3 `befund_`-Tests schlagen
erwartungsgemäß fehl. `rustfmt --check` und `cargo clippy -p scry-integrations --test
review_phase5_v2 -- -D warnings` sind sauber. Die Kopie ist wieder entfernt.

**Kein Probestart.** Kein echtes System wurde angesprochen; alle Server waren Wiremock-Instanzen
auf `127.0.0.1`, alle Namen nutzen `example.internal`. Die Oberfläche ist in dieser Runde
unverändert (nur Doku und Crates); `pages.test.ts` deckt die zehn Typen weiter ab.

## Status früherer Befunde

| Befund | Status | Nachweis |
|---|---|---|
| P5-H1 Abgelehntes DSM-Passwort bei jeder Suche | behoben | `common.rs:295-387` (`SignInGuard`: 60 s, verdoppelt bis 30 min, neues Passwort sofort, Zustimmung vergisst). `synology.rs:405` (Prüfung vor dem Senden), `:438` (nur DSM-Ablehnungen, nicht 102–104), `:643` (ohne Sitzung kein zweiter Teil, also kein zweites Senden). Unit-Tests `synology.rs:1285` (10 Suchen und 10 Abfragen, 1 Anmeldung), `:1343` (Netzfehler zählen nicht), `:1358` (DSM 6). Übernommener Test besteht ohne Präfix. v2: Ablehnung bei der Sitzungserneuerung, gleichzeitige Abfragen, 2 Anmeldungen insgesamt, Passwort und Sitzung nie in einer Adresse. Home Assistant: `homeassistant.rs:646-684`; Kehrseite P5v2-M1. |
| P5-M1 Statusvertrag in fünf Modulen | behoben | `get_fresh` mit dem Client ohne Wiederholung: `homeassistant.rs:1030`, `opnsense.rs:732`, `unifi.rs:560`, `synology.rs:922`, `vault.rs:304`. Markierung „stale“: `homeassistant.rs:942`, `opnsense.rs:651`, `unifi.rs:498`, `vault.rs:280`, `synology.rs:893-899`. Übernommene Tests (letzte Liste nach fehlgeschlagener Abfrage, 1 statt 3 Anfragen) bestehen ohne Präfix. Doku `integrations.md:40-64`. |
| P5-M2 Teilausfälle verlieren ihre Antwort | behoben | Übernahme mit Zeitgrenze über `AnsweredParts` (`common.rs:389-442`): `authentik.rs:251`, `uptime_kuma.rs:232`, `traefik.rs:320`, `forge.rs:279` (Gitea/GitHub je Besitzer), `opnsense.rs:214`, `synology.rs:259`. Zustände der Outposts, Firmware und Workflow-Urteile bleiben für zehn Abfrageintervalle (`authentik.rs:661`, `opnsense.rs:783`, `forge.rs:610`). UniFi trennt die Clients ab (`unifi.rs:319`). Hub-Tests `partial_failures.rs` (3) und übernommene Tests bestehen. v2: Traefik-Router enden nach 300 s. Rest: Überschießende „stale“-Markierung, siehe P5v2-N1. |
| P5-N1 Türen und Fenster als „down“ | behoben | `homeassistant.rs:440-458`: Öffnungen und `lock` sind bei `on` „degraded“; „aus heißt weg“ gilt nur für `connectivity`, `power`, `plug`, `running` und `presence`. Übernommener Test besteht. |
| P5-N2 Verneinte Klammer bei Traefik | behoben | `traefik.rs:235-246` (`negates`: jedes `!` außerhalb der Anführungszeichen). Unit-Tests für `!(…)`, `!(… \|\| …)` und `!` in einem Host. Übernommener Test besteht. Strenger als nötig: `Host(…) && !PathPrefix(…)` ergibt keine Adresse mehr (vertretbar, dokumentiert). |
| P5-N3 Sekundäres GitHub-Limit ohne Header | behoben | `github.rs:383-390` (403 mit „rate limit“ in der Meldung, Pause 60 s). Übernommener Test: 1 Anfrage. |
| P5-N4 Doku, Kommentare, Modellnamen | behoben | `home.rs:42-43` und das Schema ohne „repairs“; `home.rs:84` nur UniFi-OS-Konsole; `SECURITY.md:61` ein Abschnitt; Links der Forges aus der Antwort. Die Commits `495c6b1..fd6d123` tragen keinen Modellnamen mehr. Die älteren bleiben unverändert, wie vorgeschlagen. |
| P5-N5 Last der Statusabfragen | behoben | UniFi: Status nur Standort und Geräte (Unit-Test zählt 2 Anfragen). OPNsense: Status nur Gateways und Firmware (2 Anfragen), `rowCount=-1` für alle Dienste. GitHub: ETags höchstens 128 und 4 MiB (`github.rs:137-176`, Unit-Test). Home Assistant: fehlgeschlagene Bereiche ruhen 5 min (`AREA_RETRY`). |
| P5-N6 Traefik-Router neben dem Katalog | behoben (Kern) | `lib.rs:253-270` gibt die Adressen von `services` mit. `traefik.rs:647` blendet Router mit dem Host eines Lesezeichens aus (Unit-Test). Eine eigene HTTP/TLS-Prüfung gefundener Adressen gibt es bewusst nicht; die Doku verweist auf `services`. |

## Bewertung nach Kriterien

| Kriterium | Gewicht | Teilnote | Begründung |
|---|---|---|---|
| Korrektheit & Robustheit | 30 % | 8.3 | Statusvertrag, Teilausfälle und Anmeldeschutz sind jetzt einheitlich und zeitlich begrenzt. DSM-Sitzung, Seiten, ETag und Limits bleiben sorgfältig, die Binärsensoren stimmen. Abzüge: Ein Nicht-Administrator-Token bei Home Assistant gilt periodisch als abgelehnt, mit Ausfall von Suche, Aktionen und Status (M1). Sechs Systeme senden abgelehnte Schlüssel bei jeder Suche erneut (M2). Die Markierung „stale“ schießt bei OPNsense und UniFi über (N1). |
| Feature-Vollständigkeit | 20 % | 9.2 | Alles aus Roadmap und Inventar. Neu: Doppelte Treffer von Traefik und Lesezeichen sind beseitigt, DSM 6 meldet sich über `auth.cgi` an, OPNsense liest alle Dienste. Die Reparaturen von Home Assistant fehlen weiter bewusst (WebSocket). |
| Sicherheit | 15 % | 8.5 | DSM „Auto Block“ ist entschärft. `SignInGuard` hält den abgelehnten Wert nur als `SecretString` und zeigt ihn nie (`Debug` nur „rejected“). Die Fehler nennen Token und Passwort nicht, auch bei Echo durch den Server (v2-Test über beide Clients). Risiken der Aktionen sind unverändert richtig. Abzüge: Abgelehnte Schlüssel gehen bei GitHub, Traefik, authentik, Gitea, OPNsense und UniFi weiter in Serie hinaus. Sperren durch GitHub („failed login limit“) oder durch CrowdSec und fail2ban vor Traefik bleiben möglich (M2). |
| Testqualität & Abdeckung | 15 % | 8.6 | 18 neue Unit-Tests in den Modulen und in `common` (darunter `SignInGuard` mit angehaltener Uhr), 3 Hub-Tests über zwei Abfragen und 16 übernommene Reviewer-Tests. Der erste Lauf war ohne Ausreißer grün. Lücken: Der Test zum Template mit 401 (`homeassistant.rs:1327`) sucht zweimal und fragt nie den Status, deshalb übersieht er M1. Es gibt keinen Test für eine Ablehnung bei den übrigen Systemen (M2) und keinen Test für die Zeitgrenze übernommener Teile in den Modulen selbst (nur `forge.rs` und Reviewer-Tests). |
| Codequalität & Architektur | 10 % | 8.8 | Eine Generation von Modulen, gemeinsame Bausteine statt Kopien (`present`, `AnsweredParts`, `mark_stale_one`), klare Kommentare. Abzüge: `seen` unterscheidet nicht zwischen einer Ablehnung des Tokens und einer fehlenden Berechtigung für einen Endpunkt (M1). Der Schutz vor Ablehnungen sitzt in zwei Modulen statt im Cache (M2). Die Grenzen sind uneinheitlich: Listen 10 × Cache-Zeit, Urteile 10 × Abfrageintervall (bei GitHub 50 min). |
| Dokumentation | 10 % | 8.7 | Der Statusvertrag ist für jedes System beschrieben, ebenso Übernahme mit Grenze und Rückzug bei Ablehnung. `SECURITY.md` ist zusammengeführt, `CHANGELOG.md` vollständig. Abweichungen: `integrations.md:367-371` verspricht für Nicht-Administratoren nur fehlende Bereiche (M1). Die Meldung des Guards sagt auch bei einem Token „sobald sich das Passwort ändert“ (N1). |

**Rechnung:** 0.30 · 8.3 + 0.20 · 9.2 + 0.15 · 8.5 + 0.15 · 8.6 + 0.10 · 8.8 + 0.10 · 8.7
= 2.490 + 1.840 + 1.275 + 1.290 + 0.880 + 0.870 = **8.645 → 8.6**

## Neue Befunde

### Hoch

Keine.

### Mittel

#### P5v2-M1 – Home Assistant: Das Token eines Nicht-Administrators gilt periodisch als abgelehnt

- Datei:Zeile:
  - `crates/integrations/src/homeassistant.rs:671-684`: `seen` wertet jede 401 als abgelehntes
    Token.
  - `crates/integrations/src/homeassistant.rs:743-749`: Das Bereichs-Template läuft durch
    `seen`. Die anschließende Sonderbehandlung von 401/403 als „kein Administrator“ kommt zu
    spät, der Guard ist schon gesetzt.
  - `homeassistant.rs:68`: Die Bereiche werden alle 300 s neu gelesen, unabhängig vom Cache der
    Entitäten (10 s).
  - Doku: `docs/integrations.md:367-371` („best for a dedicated user … with a
    non-administrator's token the results have no area, everything else works“).
- Beschreibung: Home Assistant beantwortet `POST /api/template` für Nicht-Administratoren mit
  401 (`require_admin`). `seen` ruft dafür `guard.rejected` auf. Danach liefert `token()` eine
  Minute lang den gemerkten Fehler, ohne zu fragen. Das trifft jede Suche nach Ablauf des
  Entitäten-Caches, jede Aktion und jede Statusabfrage. `/api/states` hatte das Token gerade
  angenommen. Im Dauerbetrieb kommt die 401 des Templates allein: Die Bereiche laufen alle
  5 min ab, die Entitäten liegen im Cache. Der Fehler tritt also nach jedem Neuladen der Bereiche
  auf, nicht nur bei ungünstiger Reihenfolge.
- Auswirkung: Gerade die empfohlene Einrichtung mit eigenem Benutzer ohne Administratorrechte
  bricht regelmäßig:
  - Suche und Schalten scheitern eine Minute lang mit „the credentials were rejected (HTTP 401);
    Scry tries again in 1 min or as soon as the password changes“.
  - Bei einem Abfragetakt von 30 s fallen zwei Statusabfragen in diese Minute. Der Hub meldet
    Home Assistant dann als gestört, in Statuszeile und Tray. Das wiederholt sich nach jeder
    Suche, die die Bereiche neu lädt.
  - Ob Home Assistant die 401 des Templates zusätzlich als Fehlanmeldung für `ip_ban_enabled`
    zählt (`ban_middleware`), ist ohne echtes System nicht belegt. Falls ja, nähert sich Scry
    mit einer 401 alle 5 min der Sperre, gegen die H1 schützen sollte.
  - Beleg: `befund_home_assistant_a_token_without_admin_rights_is_not_taken_for_rejected`.
    Status nach einer Suche: „credentials were rejected … tries again in 1 min“; `/api/states`
    wurde nur einmal gefragt.
- Vorschlag:
  - Das Template nicht durch `seen` leiten. Eine 401/403 dort heißt „kein Administrator“ und
    wird bis zum Neuladen der Konfiguration gemerkt; das Template dann gar nicht mehr senden.
  - Den Guard nur mit `/api/states` und den Dienstaufrufen füttern.
  - Den `befund_`-Test übernehmen. Zusätzlich einen Unit-Test „Template 401, dann Status und
    Aktion“.

#### P5v2-M2 – Abgelehnte Schlüssel der übrigen Systeme gehen bei jeder Suche erneut hinaus

- Datei:Zeile:
  - `crates/integrations/src/common.rs:214-247`: `Cache::get` speichert nur Erfolge. Ohne letzte
    Antwort beginnt jede Suche mit einem neuen Abruf, auch nach einer 401.
  - Betroffen sind die sechs Systeme mit Anmeldung: OPNsense, UniFi, authentik, Traefik
    (Basic-Auth), Gitea und GitHub. Vault und Uptime Kuma fragen ohne Anmeldung. Den Schutz haben nur
    `synology.rs:405`/`:438` und `homeassistant.rs:650`/`:678`.
  - Doku: `docs/integrations.md:66-70` nennt ausdrücklich nur Synology und Home Assistant.
- Beschreibung: Remote-Quellen werden nach 120 ms Entprellung bei fast jeder Eingabe gefragt.
  Ein abgelaufenes oder widerrufenes Token sendet deshalb bei jeder Suche wieder eine Anfrage
  mit dem abgelehnten Wert. Bei Traefik sind es zwei (Router und Dienste gleichzeitig).
  Feingranulare GitHub-Tokens laufen nach 30–90 Tagen ab, das ist also ein Normalfall.
- Auswirkung:
  - GitHub dokumentiert ein „failed login limit“: Nach mehreren Anfragen mit ungültigen
    Anmeldedaten in kurzer Zeit weist die API eine Weile auch gültige Anmeldungen mit 403 ab.
  - Vor Traefik, authentik, Gitea oder der OPNsense-Oberfläche stehen im Homelab oft CrowdSec,
    fail2ban oder sshguard. Sie sperren eine Adresse nach einer Serie von 401. Die Sperre trifft
    dann wie in H1 auch Browser und andere Dienste des Rechners.
  - Mindestens füllen sich die Protokolle der Systeme mit Fehlanmeldungen.
  - Belege: `befund_github_a_rejected_token_is_not_sent_on_every_search` (6 Anfragen in 6
    Suchen) und `befund_traefik_a_rejected_password_is_not_sent_on_every_search` (12 Anfragen in
    6 Suchen).
- Vorschlag: Den Schutz allgemein machen statt je Modul:
  - Ein Fehlschlag der Art `Unauthorized` (401, abgelehnter Schlüssel) wird im `Cache` oder
    zentral in `common` gemerkt, mit demselben Rückzug wie `SignInGuard` und verglichen mit dem
    aktuellen Secret.
  - Bis zum Ende der Wartezeit liefert `get` den gemerkten Fehler.
  - Eine 403 auf einen einzelnen Teil bleibt davon unberührt, weil sie nur ein fehlendes Recht
    bedeutet.
  - Die zwei `befund_`-Tests übernehmen und die Doku auf alle Systeme erweitern.

### Niedrig

#### P5v2-N1 – Kleinigkeiten

- **Überschießende Markierung „stale“:**
  - `crates/integrations/src/unifi.rs:497`: Liefert nur die Client-Liste ihre letzte Antwort,
    werden auch die frisch gelesenen Geräte als „stale“ markiert.
  - `opnsense.rs:631`: ebenso, wenn nur die Gateways oder nur die Listen alt sind.
  - Richtig wäre die Markierung je Cache, wie es die übrigen Module mit `mark_stale_one` tun.
- **Text des Guards:** `common.rs:352` und `:357` sagen „sobald sich das Passwort ändert“, auch
  für das Token von Home Assistant.
- **Gleichzeitige Versuche nach der Wartezeit:** Nach Ablauf der Wartezeit können bei Home
  Assistant Suche, Bereiche und Status gleichzeitig senden: bis zu drei Anfragen mit dem alten
  Token. Jede Ablehnung verdoppelt dann die Wartezeit erneut (`common.rs:365-371`). Das ist
  harmlos, aber nicht wie dokumentiert („a minute, then twice as long“).
- **Uneinheitliche Grenzen:** Übernommene Listen gelten 10 × Cache-Zeit, Outpost-Zustände,
  Firmware und Workflow-Urteile 10 × Abfrageintervall (`authentik.rs:661`, `opnsense.rs:783`,
  `github.rs:709`). Bei GitHub (Intervall 300 s) bleibt ein altes „Workflow fehlgeschlagen“
  50 min stehen. Bei einem selbst gesetzten `poll_interval` von einer Stunde wären es zehn
  Stunden.

## Riskante API-Annahmen

Gegenüber Versuch 1 erledigt:

- DSM 6 meldet sich über `auth.cgi` an, mit Rückfall in beide Richtungen.
- OPNsense liest mit `rowCount=-1` alle Dienste.
- UniFi ist auf die OS-Konsole festgelegt.
- Das sekundäre GitHub-Limit wird erkannt.

Weiter offen und nur mit echtem Gerät oder Mitschnitt prüfbar:

- `SYNO.Storage.CGI.Storage` v1 (Fehler werden jetzt als Teil gemeldet),
- Uptime Kuma 2.x,
- die OPNsense-Seiten vor 24.1,
- die Frage aus M1, ob Home Assistant die 401 des Templates als Fehlanmeldung zählt.

## Was für 8.5 fehlt

Nichts: Die Phase ist mit 8.6 bestanden. Empfohlen, in dieser Reihenfolge:

1. **P5v2-M1:** Das Bereichs-Template von der Ablehnungslogik trennen; „kein Administrator“
   merken und das Template nicht mehr senden. `befund_`-Test übernehmen.
2. **P5v2-M2:** Abgelehnte Schlüssel zentral merken (Rückzug wie `SignInGuard`), für alle
   Systeme dokumentieren; die zwei `befund_`-Tests übernehmen.
3. N1 mit erledigen.
4. Die Reviewer-Tests dieser Runde übernehmen.

## Reviewer-Tests

- `review-tests/phase-5-attempt-2.rs`, gehört nach
  `crates/integrations/tests/review_phase5_v2.rs` (nur Abhängigkeiten von `scry-integrations`):
  6 Tests.
  - 3 `befund_`-Tests schlagen erwartungsgemäß fehl:
    - `befund_home_assistant_a_token_without_admin_rights_is_not_taken_for_rejected` (M1)
    - `befund_github_a_rejected_token_is_not_sent_on_every_search` (M2, 6 Anfragen)
    - `befund_traefik_a_rejected_password_is_not_sent_on_every_search` (M2, 12 Anfragen)
  - 3 bestehen:
    - `home_assistant_a_rejected_token_is_sent_once_for_searches_polls_and_actions`: höchstens
      2 Anfragen mit dem Token in 4 × Suche, Abfrage und Aktion; kein Token in den Fehlern,
      auch bei Echo durch den Server.
    - `synology_a_rejection_while_renewing_the_session_is_remembered`: Sitzung endet, neue
      Anmeldung abgelehnt, gleichzeitige Suchen und Abfragen; 2 Anmeldungen insgesamt.
    - `traefik_a_router_list_that_keeps_failing_is_carried_only_for_its_time_limit`:
      übernommen bei 100 s und 200 s, ab 300 s nur die Lücke.
- Ausgeführt als vorübergehende Kopie am Zielort, die wieder entfernt ist. Eine
  TypeScript-Datei gibt es nicht, weil die Oberfläche in dieser Runde unverändert ist.
- Kein echtes System wurde angesprochen, auch nicht github.com.

# Review Phase 5 – Network, home and services (Versuch 3, Nachtrag)

**Note: 8.9 / 10** — BESTANDEN (Schwelle 8.5)

Geprüfter Stand: Branch `main`, Commit `c17f14d`. Gegenstand sind die drei Nacharbeiten zu den
Reviews von Phase 5 (Versuch 2, Note 8.6, [phase-5-attempt-2.md](phase-5-attempt-2.md)), Phase 4
(Versuch 4, Note 8.9, [phase-4-attempt-4.md](phase-4-attempt-4.md)) und Phase 3 (Versuch 6, Note
8.9, [phase-3-attempt-6.md](phase-3-attempt-6.md)). Sie waren bisher ohne Review:

- `bb87c80`: Abgelehnte Schlüssel warten über `SignInGuard`, und zwar bei OPNsense, UniFi,
  authentik, Traefik, Gitea und GitHub. Die 401 des Bereichs-Templates von Home Assistant heißt
  „kein Administrator“. Eine Regel für das Altern lautet `common::stale_limit` mit `STALE_MAX`.
  Die Teile heißen jetzt nach Konstanten. Dazu kommen Unit-Tests für Kubernetes, Komodo und PBS
  und geduldige Verbindungen in Tests. Ein Eintrag mit eigenem `timeout` darf so lange
  verbinden.
- `e859e29`: Das Ergebnis einer Verbindungsprüfung, die über ein Speichern läuft, wird verworfen
  (`ui/src/settings/pages/Integrations.svelte`).
- `20d2223`: Everything hat eine Frist je Abfrage. Das Limit kommt aus `search.timeout`. Der
  Stand-in läuft unter einer eigenen Instanz. Dazu kommen README, `configuration.md` und
  `CHANGELOG.md`.

Dieser eine Nachtrags-Bericht bewertet Phase 5. Die Punkte aus Phase 3 und 4 sind
[unten](#phase-3-und-4-in-diesem-nachtrag) mit erfasst. `c0ac206` und `c17f14d` betreffen App
und Einstellungen und sind nicht Gegenstand dieses Reviews.

## Zusammenfassung

Beide mittleren Befunde aus Versuch 2 sind behoben, und zwar sauber:

- **P5v2-M2:** Alle sechs Module mit Anmeldung prüfen den Schlüssel vor dem Senden
  (`SignInGuard::check`). Jede Antwort läuft durch `SignInGuard::note`.
  - Eine 401 löst die Wartezeit aus, ebenso die beiden dokumentierten 403-Sonderfälle (authentik
    „Token invalid/expired“, GitHub „login attempts“). Die Wartezeit gilt für Suche, Aktionen
    und Status.
  - Eine Ablehnung ist keine Lücke einer Liste oder eines Besitzers. Sie bricht den Abruf ab,
    weitere Besitzer und Repositories werden nicht gefragt.
  - Ein geändertes Secret geht sofort hinaus.
  - Meine Gegenproben bestehen:
    - OPNsense und UniFi senden während der Wartezeit keinen Neustart und keine Abfrage. Ein
      neues Secret geht sofort hinaus.
    - Bei sechs gleichzeitigen Suchen und zwei Abfragen gegen Traefik sendet jeder Versuch genau
      die zwei Listen. Die Wartezeit verdoppelt sich je Versuch einmal: 2, 4, 4, 6 Anfragen
      nach 0 s, 61 s, 122 s und 183 s.
    - GitHubs 403 „Maximum number of login attempts exceeded“ führt in sechs Suchen und sechs
      Abfragen zu einer Anfrage.
- **P5v2-M1:** Das Bereichs-Template läuft nicht mehr durch den Guard (`fetch_areas`). Eine
  401/403 dort merkt sich das Token als „kein Administrator“ (`no_admin`). Das Template geht mit
  diesem Token nicht wieder hinaus. Status und Aktionen funktionieren direkt danach (Unit-Test
  `homeassistant.rs:1367`, übernommener Reviewer-Test ohne Präfix).
- **P5v2-N1:** vollständig erledigt.
  - Die Markierung „stale“ gilt je Liste.
  - Der Text nennt die Art des Secrets.
  - Gleichzeitige Ablehnungen zählen als ein Versuch.
  - Es gibt eine Regel für das Altern: zehnmal die Cache-Zeit, höchstens 15 min.

Die Nacharbeiten zu Phase 3 und 4 sind ebenfalls wirksam:

- Everything hat eine Frist je Abfrage, das Limit gleich dem Suchlimit, und der Fake-Test läuft
  jetzt immer.
- Die Verbindungsprüfung verwirft Ergebnisse von vor dem Speichern.
- Die Teile heißen nach Konstanten und haben Unit-Tests.
- Tests verbinden geduldig.

Neu sind ein mittlerer Befund, der die Module aus Phase 4 betrifft, und drei kleine:

- **P5v3-M1:** Der Schutz sitzt weiter je Modul (Vorschlag in Versuch 2: zentral). Proxmox VE,
  PBS, Komodo, Kubernetes und Argo CD senden deshalb ein abgelehntes Token weiter bei jeder
  Suche, belegt bei Proxmox mit 6 Anfragen in 6 Suchen. Der Entwickler führt das selbst als
  offen.
- **P5v3-N1:** Home Assistant zeigt nach einem neuen Token die Bereiche erst nach bis zu 5 min.
- **P5v3-N2:** Die feste Grenze von `stale_limit` wirkt unabhängig vom Abfragetakt. Bei einem
  eigenen `poll_interval` ab 10–15 min verliert schon eine einzige fehlgeschlagene Abfrage das
  Urteil „Workflow fehlgeschlagen“ oder den Firmware-Stand.
- **P5v3-N3:** `connect_timeout` folgt dem `timeout` eines Eintrags. Ein ausgeschalteter Host
  hält dann Status, Aktionen und die Verbindungsprüfung bis zu `timeout` je Versuch auf, statt
  4 s. Die Änderung kam als Testhilfe in den Produktcode.

## Prüfläufe

Alle Läufe auf dem Stand `c17f14d`, Werkzeuge aus `%USERPROFILE%\.cargo\bin`, `CARGO_TARGET_DIR`
unter `%TEMP%\scry-target-review5`. Ein zweiter Reviewer und ein weiterer Build liefen
gleichzeitig.

| Prüfung | Ergebnis |
|---|---|
| `cargo fmt --all -- --check` | grün |
| `cargo clippy --workspace --all-targets -- -D warnings` | grün |
| `cargo test --workspace` | grün im ersten Lauf: 843 bestanden, 12 ignoriert, 0 fehlgeschlagen. Darunter `scry-integrations` 211 Unit-Tests, `partial_failures` 3, `review_phase4_v1` bis `_v4` 13/7/8/4, `review_phase5_v1` 16, `review_phase5_v2` 6 (die drei früheren `befund_`-Tests ohne Präfix), `scry-win` 36 + 1 ignoriert, `everything_deadline` 1, `review_phase3_v6` 2 + 1 ignoriert, `review_phase3_v1` 20 + 3 ignoriert. Kein Wiederholungslauf nötig. |
| `ui/`: `npm run check` | grün (4503 Dateien, 0 Fehler, 0 Warnungen) |
| `ui/`: `npm test` | grün: 233 Tests. Darin enthalten ist eine temporäre Datei eines parallel arbeitenden Reviewers (`ui/src/review/tmp-explore.test.ts`); sie stammt nicht aus diesem Review. |

**Reviewer-Tests am Zielort:** `review-tests/phase-5-attempt-3.rs` lief als
`crates/integrations/tests/review_phase5_v3.rs`. 5 Tests bestehen, 2 `befund_`-Tests schlagen
erwartungsgemäß fehl. `rustfmt --check` und `cargo clippy -p scry-integrations --test
review_phase5_v3 -- -D warnings` sind sauber. Die Kopie ist wieder entfernt.

**Kein Probestart, keine Live-Tests.** Die Scry-App wurde nicht gestartet. Kein echtes System
wurde angesprochen, auch nicht github.com. Alle Server waren Wiremock-Instanzen auf `127.0.0.1`,
alle Namen nutzen `example.internal`. Die Live-Tests gegen das echte Everything (`--ignored`)
liefen in dieser Runde nicht.

## Status früherer Befunde

| Befund | Status | Nachweis |
|---|---|---|
| P5v2-M1 Template-401 von Home Assistant als abgelehntes Token | behoben | `homeassistant.rs:746-783` (`fetch_areas` sendet ohne `note`; 401/403 setzt `no_admin`), `:726` (Template mit diesem Token nicht mehr), `:677-687` (`send_json`: nur Zustände, Entitäten, Dienste füttern den Guard). Unit-Test `:1367` (Suche, Status, Aktion, nach `AREA_TTL + AREA_RETRY` weiter genau 1 Template). Der übernommene Test `review_phase5_v2.rs` besteht ohne Präfix. Doku `integrations.md` „A non-administrator's token loses the area names and nothing else“. Neue Kehrseite: P5v3-N1. |
| P5v2-M2 Abgelehnte Schlüssel bei jeder Suche | behoben (Phase 5) | `common.rs:390-523` (`SignInGuard` mit `Credential`, `rejecting`, `note`). Prüfung vor dem Senden: `opnsense.rs:317`, `unifi.rs:252`, `authentik.rs:340`, `traefik.rs:420`, `gitea.rs:158`, `github.rs:269`. Jede Anfrage läuft durch `note`: `opnsense.rs:341`/`:707`, `unifi.rs:292`/`:546`, `authentik.rs:398`/`:697`, `traefik.rs:453`, `gitea.rs:215`/`:340`, `github.rs:398`. Eine Ablehnung bricht den Abruf ab: `opnsense.rs:375`, `authentik.rs:438`, `traefik.rs:503`, `gitea.rs:278-286`/`:428-434`, `github.rs:555`/`:727`. Sonderfälle: `github.rs:205`, `authentik.rs:290`. Unit-Tests je Modul (`a_rejected_…_is_sent_once_until_the_wait_ends_or_it_changes`). Die übernommenen `befund_`-Tests bestehen. v3: Aktionen, neues Secret, gleichzeitige Versuche, GitHub-403. Kein Weg mit erneutem Senden gefunden; Rest für Phase 4: P5v3-M1. |
| P5v2-N1 „stale“ schießt über | behoben | `opnsense.rs:650` (`mark_stale_one` je Cache), `unifi.rs:500-506`; `review_phase5_v1.rs` angepasst und begründet. |
| P5v2-N1 Guard-Text „Passwort“ | behoben | `Credential::noun` („the token“, „der API-Schlüssel“); Unit-Test `common.rs:822`. Klein: Traefik ohne Passwort sagt „as soon as the password changes“ (P5v3-N4). |
| P5v2-N1 Gleichzeitige Versuche verdoppeln mehrfach | behoben | `common.rs:477-490`: Eine Ablehnung während einer laufenden Wartezeit ändert nichts. Unit-Test `:800`; v3 über Traefik: 2, 4, 4, 6 Anfragen. |
| P5v2-N1 Uneinheitliche Grenzen | behoben, mit Kehrseite | `common.rs:213` (`stale_limit` = min(10 × Cache-Zeit, 15 min)), angewandt in `Cache::get`/`last`/`max_age`, `AnsweredParts` und den Urteilen (`gitea.rs:436`, `github.rs:740`, `opnsense.rs:797`, `authentik.rs:702`). Unit-Test `:872`. Die Cache-Zeiten in `integrations.md` stimmen mit allen `KIND`s überein. Kehrseite: P5v3-N2. |
| P4v4-N1 Tests im Produktcode, Schlüssel als Texte | behoben | Konstanten: `komodo.rs:227-231`, Kubernetes, OPNsense, authentik, Traefik. Unit-Tests `komodo.rs` (`a_failing_list_is_carried_for_its_time_limit_and_marked_stale`), `pbs.rs` (`the_groups_of_a_failing_datastore_are_carried_for_their_time_limit`), `kubernetes.rs` (`a_failing_list_is_carried_for_its_time_limit_and_still_owns_new_pods`). `review_phase4_v4.rs` übernommen (4 bestanden). |
| P4v3-N2 Verbindungslimit 4 s in Tests | behoben, mit Kehrseite | `common.rs:163-174` (30 s in den Unit-Tests), `crates/net/src/client.rs` und `tls_e2e.rs` (30 s), `review_phase1_v2.rs`. Der vollständige Lauf war unter paralleler Last grün. Kehrseite im Produkt: P5v3-N3. |
| P4v3-N3 Rest: Prüfung über ein Speichern | behoben | `Integrations.svelte:64-68` (Generation je Speichern), `:106-117` (späte Ergebnisse verworfen). Komponententest `pages.test.ts:233` (Prüfung endet nach dem Speichern, danach neues Ergebnis). Gilt auch für Neuladen von außen, weil `saved` aus `original` kommt. |
| P4v3-N3 Rest: Komodo prüft gegen den Cache | offen, entschärft | `komodo.rs` unverändert; vom Entwickler als offen geführt. Der Vergleichsstand ist höchstens 150 s alt. |
| P3v6-N1 Doppeltes Limit | behoben | `everything.rs:321` (Frist beim Aufruf), `run_query` mit `deadline` für Senden und Warten, Rückgabe nach Frist + 500 ms (`HANDOVER`). Test `crates/win/tests/everything_deadline.rs` (Senden 0,9 s, Ende vor 1,5 s). Die Arithmetik geht auf: Eine Abfrage hinter einer hängenden endet mit ihrer eigenen Frist, abgelaufene werden übersprungen. |
| P3v6-N1 Limit über dem Suchlimit | behoben | `files_win.rs` (`set_timeout`, Standard aus `scry_config::Search`), `app/src/sources.rs:202` (bei jedem Laden der Konfiguration). Unit-Test `a_query_gets_the_search_time_limit`. |
| P3v6-N1 Testlücke bei laufendem Everything | behoben | `app/tests/review_phase3_v1.rs`: Stand-in unter eigener Instanz; `review_phase3_v6.rs` übernommen (2 + 1 ignoriert). |
| P3v6-N1 Doku | behoben | `CHANGELOG.md` (auch `fd6d123`), README (Live-Tests mit `--ignored`). |

## Bewertung nach Kriterien

| Kriterium | Gewicht | Teilnote | Begründung |
|---|---|---|---|
| Korrektheit & Robustheit | 30 % | 8.9 | Die Ablehnungslogik ist jetzt in allen zehn Systemen richtig getrennt: Die Ablehnung eines Secrets wartet, ein fehlendes Recht nicht. Gleichzeitige Anfragen bilden einen Versuch, ein neues Secret geht sofort. Home Assistant mit Nicht-Administrator-Token läuft stabil. Aktionen senden in der Wartezeit nichts. Abzüge: Bereiche fehlen nach neuem Token bis zu 5 min (N1). Ein einzelner Fehlschlag verliert bei langem Abfragetakt das letzte Urteil (N2). Ein ausgeschalteter Host mit eigenem `timeout` hält Status und Aktionen lange auf (N3). |
| Feature-Vollständigkeit | 20 % | 9.2 | Alles aus Roadmap und Inventar, unverändert vollständig. Neu: GitHubs Sperre nach Fehlanmeldungen und authentiks 403 werden erkannt. Die Reparaturen von Home Assistant fehlen weiter bewusst (WebSocket). |
| Sicherheit | 15 % | 8.9 | Die Systeme der Phase senden keine Serien abgelehnter Secrets mehr: kein Risiko mehr für DSM Auto Block, `ip_ban_enabled`, GitHubs Sperre oder fail2ban vor Traefik. Der abgelehnte Wert liegt nur als `SecretString` im Speicher; `Debug` zeigt nur „rejected“ (Unit-Test). Das Template von Home Assistant geht je Token höchstens einmal hinaus. Abzug: Dieselbe Lücke bleibt in fünf Modulen aus Phase 4 (M1). `SECURITY.md` nennt die geschützten Systeme ehrlich einzeln. |
| Testqualität & Abdeckung | 15 % | 8.8 | Jedes Modul hat einen Test „einmal senden, nach der Wartezeit erneut, neues Secret sofort“. `common` testet `note`, die Texte und einen Versuch mit angehaltener Uhr. Home Assistant prüft Template, Status und Aktion. Die Oberfläche hat einen Komponententest für späte Ergebnisse, Everything einen Fristtest unter eigener Instanz. Alle früheren Reviewer-Tests sind übernommen. Lücken, jetzt durch meine Tests gedeckt: Aktionen während der Wartezeit, GitHubs 403 „login attempts“, mehrere Versuche mit gleichzeitigen Anfragen. Kein Test prüft Home Assistant mit neuem Token (N1). |
| Codequalität & Architektur | 10 % | 8.8 | `SignInGuard` ist ein gut geschnittener Baustein: Art des Secrets, eigener Test je Modul, `note` an einer Stelle je Anfrageweg. `stale_limit` ersetzt drei Regeln, Konstanten ersetzen freie Texte. Abzüge: Der Schutz bleibt Pflicht jedes Moduls statt Teil von `common::clients`/`Http`, deshalb fehlt er in Phase 4 (M1). `connect_timeout = timeout` koppelt zwei Grenzen, um Tests geduldig zu machen (N3). |
| Dokumentation | 10 % | 9.0 | `integrations.md` erklärt Ablehnung, Sonderfälle, Versuche, Nicht-Administrator-Token und die Regel für das Altern mit allen Cache-Zeiten. `SECURITY.md` ist zusammengeführt, `CHANGELOG.md` vollständig mit Befund-IDs. README beschreibt die Live-Tests, `configuration.md` das Verbindungslimit. Klein: Dass nach einem neuen Token die Bereiche bis zu 5 min fehlen, steht nirgends (N1). Der Guard-Text bei Traefik ohne Passwort passt nicht (N4). |

**Rechnung:** 0.30 · 8.9 + 0.20 · 9.2 + 0.15 · 8.9 + 0.15 · 8.8 + 0.10 · 8.8 + 0.10 · 9.0
= 2.670 + 1.840 + 1.335 + 1.320 + 0.880 + 0.900 = **8.945 → 8.9**

## Neue Befunde

### Hoch

Keine.

### Mittel

#### P5v3-M1 – Die Module aus Phase 4 senden abgelehnte Tokens weiter bei jeder Suche

- Datei:Zeile:
  - `crates/integrations/src/proxmox.rs:200` (`auth`), `pbs.rs:257` (`token`), `komodo.rs:510`
    (`keys`), `kubernetes.rs:957` (`authorized`), `argocd.rs:301` (`auth`): kein `SignInGuard`,
    keine Prüfung vor dem Senden.
  - `crates/integrations/src/common.rs:240-270`: `Cache::get` merkt sich weiterhin keinen
    Fehlschlag; der Schutz hängt allein am Modul.
  - Doku: `SECURITY.md` und `docs/integrations.md` zählen die geschützten Systeme einzeln auf.
    Die Module aus Phase 4 fehlen dort, das ist ehrlich, aber es steht nirgends ausdrücklich,
    dass sie ungeschützt sind.
- Beschreibung: Mit P5v2-M2 wurde der Schutz in sechs weitere Module eingebaut, nicht zentral.
  Remote-Quellen werden nach 120 ms Entprellung bei fast jeder Eingabe gefragt. Ein widerrufenes
  oder abgelaufenes API-Token für Proxmox VE, PBS, Komodo, Kubernetes oder Argo CD geht deshalb
  weiter bei jeder Suche mit 401 hinaus. Beleg:
  `befund_proxmox_a_rejected_token_is_not_sent_on_every_search` mit 6 Anfragen in 6 Suchen.
- Auswirkung: Das ist dasselbe Risiko, das P5v2-M2 für die Systeme aus Phase 5 behoben hat.
  - Vor der Proxmox-Oberfläche (Port 8006) steht im Homelab oft fail2ban; das Proxmox-Wiki
    beschreibt die Einrichtung selbst.
  - Vor Argo CD und Komodo stehen oft Traefik mit CrowdSec oder ein Reverse Proxy mit
    Sperrlisten.
  - Ob Proxmox eine 401 für ein ungültiges API-Token als „authentication failure“ protokolliert
    und damit den fail2ban-Filter auslöst, ist ohne echtes System nicht belegt.
  - Der Entwickler führt den Punkt im README als offen. Er gehört zu Phase 4, wird aber hier
    erfasst, weil die Bauart der Behebung von P5v2-M2 ihn offen lässt.
- Vorschlag:
  - `SignInGuard` in die fünf Module einbauen (`Credential::Token`/`Key`). Die
    Prüfung vor dem Senden und `note` gehören auf jeden Anfrageweg, auch auf die Aktionen.
  - Besser: den Guard an `common::clients` hängen. Dann hätte jedes neue Modul ihn von selbst.
    `Http` kennt dafür den gesetzten Secret-Header schon.
  - Den `befund_`-Test übernehmen und für PBS oder Komodo einen zweiten nach Vorlage anlegen.

### Niedrig

#### P5v3-N1 – Home Assistant: Nach einem neuen Token fehlen die Bereiche bis zu 5 min

- Datei:Zeile: `crates/integrations/src/homeassistant.rs:725-741`.
- Beschreibung: Während der Wartezeit des Guards liefert `token()` in `areas()` den gemerkten
  Fehler. `areas()` nimmt das als Lesefehler und setzt `areas_failed`. Trägt der Nutzer danach
  ein neues Token ein, kommen die Entitäten sofort, wie dokumentiert. Das Template geht aber
  erst nach `AREA_RETRY` (5 min) wieder hinaus. Bis dahin gibt es keine Bereichszeile und keine
  Suche nach Bereichsnamen. Hatte das alte Token keine Bereiche, etwa weil es von Anfang an
  falsch war, ist die Liste so lange leer.
- Beleg: `befund_home_assistant_areas_come_back_at_once_with_a_new_token` (Untertitel
  „Light · off“ statt mit „Hallway“).
- Vorschlag: Einen gemerkten Fehler des Guards (`ProviderErrorKind::Unauthorized` aus
  `check`) nicht als Lesefehler der Bereiche werten. Oder `areas_failed` zusammen mit dem Token
  merken, wie `no_admin`.

#### P5v3-N2 – Die feste Grenze `stale_limit` passt nicht zu einem langen Abfragetakt

- Datei:Zeile:
  - `crates/integrations/src/forge.rs:610-626`: `unreadable` behält das Urteil nur, solange die
    letzte Antwort jünger als `keep` ist.
  - Aufrufe: `gitea.rs:436`, `github.rs:740`, `opnsense.rs:797` (Firmware), `authentik.rs:702`
    (Outposts).
- Beschreibung: Früher galt für diese Urteile zehnmal das Abfrageintervall. Jetzt gilt zehnmal
  die Cache-Zeit, höchstens 15 min. Das behebt die 50 min aus P5v2-N1 und ist für die
  Standardtakte richtig (GitHub 3, Gitea 5, OPNsense 5 Abfragen). `poll_interval` ist aber
  bis zu einem Tag einstellbar. Ab einem Takt von 15 min (GitHub), 10 min (Gitea, authentik)
  oder 5 min (OPNsense-Firmware) ist das letzte Urteil bei der nächsten Abfrage immer zu alt.
  Schon ein einziger Fehlschlag macht dann aus „Workflow fehlgeschlagen“ ein „unknown“ und
  löscht das gemerkte Urteil (`verdicts.remove`). Gerade bei GitHub ist ein längerer Takt wegen
  des Rate-Limits naheliegend.
- Vorschlag: Für Urteile, die nur die Abfrage liest, die Grenze mindestens auf zwei
  Abfrageintervalle setzen, also `stale_limit(ttl).max(2 × interval)`. Die Doku um den Satz
  ergänzen.

#### P5v3-N3 – `connect_timeout` folgt dem `timeout` eines Eintrags

- Datei:Zeile: `crates/integrations/src/common.rs:126-131`; Doku `docs/configuration.md`
  (Tabelle der gemeinsamen Schlüssel, „when set, also the time a connection may take“);
  Begründung im `CHANGELOG.md` als Teil von P4v3-N2 („so the reviewer tests with
  `timeout = "60s"` are patient as well“).
- Beschreibung: Ein eigenes `timeout` setzt man meist für langsame Antworten, etwa PBS-Listen
  oder den DSM-Speicher, nicht für langsame Verbindungen. Seit dieser Änderung verbindet ein
  solcher Eintrag aber auch so lange. Ein ausgeschalteter Host oder ein getrenntes VPN, bei dem
  das SYN unbeantwortet bleibt, kostet dann je Versuch bis zu `timeout` statt 4 s:
  - Abfragen ohne Wiederholung brauchen bis zu `timeout`. Die Statusanzeige meldet „down“
    entsprechend später.
  - Aktionen lesen zuerst den Cache, mit drei Versuchen für GET. Bei `timeout = "60s"` kann ein
    Knopfdruck bis etwa 3 min hängen.
  - „Verbindung prüfen“ in den Einstellungen hängt genauso lange.
  - Solange eine Abfrage den `fetching`-Lock hält, warten Suchen dahinter und enden mit
    „timed out“. Sonst würden sie die letzte Liste als „stale“ zeigen.

  Die Suche selbst bleibt geschützt, weil die Engine sie nach `search.timeout` abbricht. Der
  eigentliche Zweck, Tests geduldig zu machen, ist über `cfg(test)` und die Testkonfiguration
  schon erreicht.
- Vorschlag:
  - Das Verbindungslimit vom Antwortlimit trennen, etwa ein eigener Schlüssel
    `connect_timeout` oder ein festes Minimum wie `min(timeout, 10 s)`.
  - Die Reviewer-Tests auf einen eigenen Weg umstellen, zum Beispiel ein großzügigeres
    Standardlimit nur unter `cfg(test)` oder eine Umgebungsvariable der Tests.

#### P5v3-N4 – Kleinigkeiten

- **Ein Versuch mit vielen Anfragen:** Bei Gitea mit mehreren Besitzern sendet ein Versuch alle
  Besitzer gleichzeitig (`gitea.rs:278`), in meinem Test vier 401 auf einmal. Nach der Wartezeit
  wiederholt sich das. Für fail2ban mit `maxretry = 5` und fünf Besitzern reicht ein einziger
  Versuch. Vorschlag: zuerst einen Besitzer fragen, die übrigen erst nach dessen Antwort. GitHub
  fragt schon der Reihe nach.
- **Text bei Traefik ohne Passwort:** Ohne `username`/`password` merkt sich der Guard ein leeres
  Secret (`traefik.rs:344`). Die Meldung sagt „as soon as the password changes“, obwohl keines
  eingetragen ist. Besser wäre ein Hinweis, dass Traefik eine Anmeldung verlangt.
- **Unbegrenzte Frist bei Everything:** `Everything::query` ist öffentlich und rechnet
  `Instant::now() + timeout` und `timeout + HANDOVER` ungeprüft (`everything.rs:321`, `:325`).
  Mit `Duration::MAX` gäbe das eine Panik. Die App übergibt höchstens 30 s, das ist also heute
  nicht erreichbar. `checked_add` mit Kappung wäre robuster.

## Phase 3 und 4 in diesem Nachtrag

- **Phase 3:** P3v6-N1 ist vollständig behoben (siehe Tabelle). Die Fristrechnung stimmt:
  - Senden und Warten teilen sich eine Frist.
  - Eine Abfrage hinter einer hängenden endet mit ihrer eigenen Frist plus höchstens 500 ms.
  - Abgelaufene Abfragen werden nicht gesendet.
  - Das Limit folgt `search.timeout` und wird bei jedem Neuladen gesetzt.

  Offen bleiben die Punkte aus Versuch 5 (P3v5-N1, P3v5-N2, der Rest von P3v4-N2, P3v3-N4),
  unberührt. Klein und neu: P5v3-N4 (Frist ohne Kappung).
- **Phase 4:** behoben sind P4v4-N1 (Konstanten, Unit-Tests in Kubernetes, Komodo, PBS),
  P4v3-N2 (Tests verbinden geduldig) und der Rest von P4v3-N3 zur Verbindungsprüfung.
  - Offen bleibt Komodos Prüfung gegen den Cache.
  - Neu ist P5v3-M1: Die Module aus Phase 4 haben keinen `SignInGuard`.
  - Neu ist P5v3-N3: `connect_timeout` folgt dem `timeout` des Eintrags. Das betrifft alle
    Module.

## Was für 8.5 fehlt

Nichts: Die Phase ist mit 8.9 bestanden. Empfohlen, in dieser Reihenfolge:

1. **P5v3-M1:** `SignInGuard` in Proxmox VE, PBS, Komodo, Kubernetes und Argo CD, besser
   zentral über `common::clients`. Den `befund_`-Test übernehmen.
2. **P5v3-N3:** Verbindungslimit und Antwortlimit trennen.
3. N1 und N2 mit erledigen, N4 bei Gelegenheit.
4. Die Reviewer-Tests dieser Runde übernehmen.

## Reviewer-Tests

- `review-tests/phase-5-attempt-3.rs`, gehört nach
  `crates/integrations/tests/review_phase5_v3.rs` (nur Abhängigkeiten von `scry-integrations`):
  7 Tests.
  - 2 `befund_`-Tests schlagen erwartungsgemäß fehl:
    - `befund_proxmox_a_rejected_token_is_not_sent_on_every_search` (M1: 6 Anfragen in 6
      Suchen)
    - `befund_home_assistant_areas_come_back_at_once_with_a_new_token` (N1: kein Bereich mit dem
      neuen Token)
  - 5 bestehen:
    - `opnsense_a_rejected_key_sends_no_restart_and_a_new_secret_goes_out_at_once`: Suche,
      Abfrage und Neustart in der Wartezeit ohne Anfrage, kein POST; neues Secret sofort.
    - `unifi_a_rejected_key_sends_no_restart_and_a_new_key_goes_out_at_once`: dasselbe für
      UniFi.
    - `traefik_concurrent_searches_and_polls_double_the_wait_once_per_attempt`: sechs Suchen
      und zwei Abfragen gleichzeitig, 2, 4, 4, 6 Anfragen über vier Durchgänge.
    - `github_the_failed_login_limit_waits_like_a_rejected_token`: 403 „login attempts“, eine
      Anfrage in sechs Suchen und sechs Abfragen.
    - `gitea_one_attempt_asks_each_owner_once_then_nothing`: vier Besitzer, vier Anfragen in
      einem Versuch, danach keine (siehe N4).
- Ausgeführt als vorübergehende Kopie am Zielort, die wieder entfernt ist. Eine
  TypeScript-Datei gibt es nicht: Der Komponententest in `pages.test.ts:233` deckt die einzige
  Änderung der Oberfläche ab.
- Kein echtes System wurde angesprochen.

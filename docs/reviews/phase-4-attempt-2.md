# Review Phase 4 – Infrastructure (Versuch 2)

**Note: 8.6 / 10** — BESTANDEN (Schwelle 8.5)

Geprüfter Stand: Branch `phase-4`, Commit `601bb35`. Gegenstand sind die Nacharbeiten seit
Versuch 1, `git log --oneline 0efb457..601bb35`:

- `3ca8d9b`: Status-Hub.
- `4a9a6e0`, `63dd73e`, `bcdf967` über den Merge `p4-fix`: Module, Oberfläche, Doku.
- `165160c`: übernommene Reviewer-Tests.

Dazu kam eine erneute Durchsicht des ganzen Phase-4-Umfangs. Die mit `6bf841b`/`601bb35`
eingemergten Nacharbeiten zu Phase 2 und 3 prüft ein anderer Reviewer. Sie sind nicht Gegenstand
dieses Berichts.

## Zusammenfassung

Alle Befunde aus Versuch 1 sind behoben, die meisten vollständig und mit Tests:

- **H1:** Der Hub nimmt seine Sperren nie mehr gleichzeitig in umgekehrter Reihenfolge.
- **M1:** Neu erscheinende Störungen werden wie jede andere Verschlechterung über zwei
  Abfragen bestätigt; bis dahin sind sie verborgen.
- **M2:** PBS, Kubernetes und Komodo behalten bei einem Teilausfall die Listen, die geantwortet
  haben, und melden die Lücke als eigene Prüfung.
- **M3:** Instanzen, die sich nicht einrichten lassen, erscheinen als Diagnose auf ihrer Karte.
  Jede Karte hat „Verbindung prüfen“. Der neue Befehl `integration_check` steht nur dem
  Einstellungsfenster zu.
- **N1–N10:** Statusabfragen fragen einmal ohne Wiederholung und verwerfen den Rückfall der
  Suche nicht mehr. Solche Ergebnisse tragen „veraltet“. Außerdem:
  - Proxmox schwärzt das nackte Secret und meldet Last und HA-Gäste.
  - Komodo fragt vor „Deploy“ eines laufenden Stacks.
  - Argo CD fragt nur die gelesenen Felder ab.
  - Die Statuszeile geht nur bei einer Änderung an Launcher und Tray.
  - Die Doku ist nachgezogen.

Die übernommenen Reviewer-Tests aus Versuch 1 bestehen.

Neu fällt eine Wechselwirkung der beiden größten Nacharbeiten auf (P4v2-M1). Seit M2 meldet eine
Quelle bei einem Teilausfall die Prüfungen der fehlenden Liste nicht. Der Hub hält eine nicht
gemeldete Prüfung für erledigt. Ein einziger fehlgeschlagener Abruf, etwa der Pod-Liste, lässt
deshalb eine bestätigte Störung sofort aus Statuszeile, Tray und `!` verschwinden, samt Historie.
Danach braucht sie wieder zwei Abfragen. Vorher scheiterte in diesem Fall die ganze Abfrage
unbestätigt, und der Zustand blieb. Da die Statusabfragen jetzt nicht mehr wiederholen, wird
dieser Fall häufiger.

Dazu kommen Kleinigkeiten:

- Eine Prüfung „unbekannt“ zählt die Statuszeile als „noch ohne Antwort“, `!` meldet dabei
  „Alles in Ordnung“ (N1).
- Ein altes Ergebnis von „Verbindung prüfen“ bleibt nach Ändern und Speichern stehen (N2).
- Ein absichtlich ausgehängter PBS-Wechseldatenträger gilt dauerhaft als „gestört“ (N3).
- Unter paralleler Last scheitern mehrere Wiremock-Tests zuverlässig (N4).

Keiner dieser Befunde ist hoch; die Phase ist damit abgenommen.

## Status früherer Befunde

| Befund | Status | Nachweis |
|---|---|---|
| P4-H1 Verklemmung `refresh`/`set_sources` | behoben | `crates/status/src/hub.rs:319-339`: `refresh` kopiert die Ziele unter `running` und liest `states` erst danach. Tests: `hub.rs:666-705`, `review_phase4_v1.rs` (übernommen, besteht). |
| P4-M1 neue schlechte Prüfungen ohne Bestätigung | behoben | `hub.rs:71-110`: Nach der ersten Antwort beginnt eine neue schlechte Prüfung verborgen als `pending`. `hub.rs:163-189` lässt verborgene Prüfungen aus Zustand und Liste heraus. Tests: `hub.rs:589-630`, `review_phase4_v1.rs`, Reviewer-Test `a_hidden_new_problem_is_nowhere_until_confirmed` (Zusammenfassung, `!`, `! *`). Doku: `docs/integrations.md:31-36`. Neue Wechselwirkung mit M2 siehe P4v2-M1. |
| P4-M2 Teilausfälle (PBS, Kubernetes, Komodo) | behoben | `pbs.rs:294-310`: Gruppen je Datastore; ein Fehler setzt `Datastore::error`. `kubernetes.rs:782-800` (`Parts`), `:966-1030` und `:1035-1061` (Lücken als Prüfung „unbekannt“). `komodo.rs:516-545`, `:830-840`. Tests in allen drei Modulen. Zur Folge für bestätigte Prüfungen siehe P4v2-M1. |
| P4-M3 unsichtbare Instanzen, keine Verbindungsprüfung | behoben | `crates/integrations/src/lib.rs`: `SetupFailure::diagnostic` (Code `integration-setup`), `check_connection`. `app/src/commands.rs:172-195`: Diagnosen in `settings_load`, nur bei passender Revision. `app/src/state.rs:90-101` (`active_diagnostics`, Launcher). `commands.rs:306-321` (`integration_check`), nur in `app/capabilities/settings.json:18`. Fehlercodes in `app/src/errors.rs:68-113`. Oberfläche: `ui/src/settings/pages/Integrations.svelte:73-98`, `:131-175`. Tests: `lib.rs` (3), `errors.rs`, `pages.test.ts` (3), Rechte in `app/tests/review_phase2_v2.rs`. |
| P4-N1 wechselnd schlechte Zustände | behoben | `hub.rs:120-128`: Die Serie zählt über wechselnde schlechte Zustände; bestätigt wird der bessere. Tests in `hub.rs:632-664`, `review_phase4_v1.rs`. |
| P4-N2 Quelle ohne Antwort gilt als „ok“ | behoben | `hub.rs:163-169` (`Health::Unknown`), `model.rs:163-184` (Zähler `unknown`), `provider.rs:88-99` („Noch keine Antwort“). `app/src/status.rs:69-80` und `Launcher.svelte:379-385` sagen „unbekannt“ bzw. „noch ohne Antwort“. Für unbekannte *Prüfungen* passt der Text nicht, siehe P4v2-N1. |
| P4-N3 Status-Poll leert den Such-Cache | behoben | `common.rs` (`get_fresh`, `stale`, `mark_stale`), in allen sieben Modulen. Tests: `common.rs`, `review_phase4_v1.rs`, Reviewer-Test `stale_results_are_marked_until_the_system_answers_again`. |
| P4-N4 „Alle zeigen“ wirkungslos | behoben | `provider.rs:12-13`, `:132`, `:185-192` (`! *`). Test in `provider.rs:277-281`, `review_phase4_v1.rs`. In der Doku fehlt `! *`, siehe P4v2-N5. |
| P4-N5 nacktes Proxmox-Secret | behoben | `proxmox.rs:200-205`. Test in `review_phase4_v1.rs`, Reviewer-Test `a_connection_check_never_shows_the_secret`. |
| P4-N6 Last | behoben | `app/src/status.rs:93-115`: nur bei geänderter Statuszeile. `argocd.rs` (`LIST_FIELDS`). `kubernetes.rs:70-71` (`status.phase!=Succeeded`). Der Hub veröffentlicht intern weiter je Abfrage; das kostet nur einen Vergleich. |
| P4-N7 Risiko/Zustand uneinheitlich, Status-URLs | behoben | `komodo.rs:300-313`, `:333`, `:391` (`dangerous_in`). `docker.rs:137-145`: `unhealthy` = beeinträchtigt, wie bei Komodo. `provider.rs:44-48`, `:60`: Links nur http(s). |
| P4-N8 Proxmox ohne Last/Gast-Zustand | behoben | `proxmox.rs:418-449` (CPU/RAM ab 90 %), `:574-590` (HA `started`, aber nicht laufend). Doku nennt das nicht gelesene `onboot`. |
| P4-N9 Kleinigkeiten im Code | behoben | `writable` entfernt. `POLL_TIMEOUT` 6 min (`hub.rs:20-23`) plus `StatusSource::poll_timeout`. `common::clients` (Status ohne Wiederholung, gemeinsame Secrets: `crates/net/src/client.rs:169-177` mit Test). `nullable`/`present`/`Envelope` in `common.rs`. Kommentar korrigiert. Das Detail bleibt bis zur Bestätigung beim alten Zustand (`hub.rs:143-147`). |
| P4-N10 Doku-Abweichungen | weitgehend behoben | `integrations.md:31-52`, `:63-68`, `:142-146`. `configuration.md:230-246`. `launcher.md:69-71`, `:132-137`. `SECURITY.md:61-89`. `CHANGELOG.md:11-13`. Neu offen: `! *` ist nirgends in der Doku beschrieben (P4v2-N5). |

## Bewertung nach Kriterien

| Kriterium | Gewicht | Teilnote | Begründung |
|---|---|---|---|
| Korrektheit & Robustheit | 30 % | 8.4 | Die Verklemmung ist beseitigt. Bestätigung, Serien, unbekannte Quellen, Teilausfälle und der Rückfall der Suche arbeiten wie beschrieben (Tests in Hub, Modulen und Reviewer-Tests). Abzüge: Ein einzelner fehlgeschlagener Listenabruf wirkt wie eine Erholung und kostet die Historie (M1). Unbekannte Prüfungen erscheinen in Statuszeile und Tray als „noch ohne Antwort“, in `!` gar nicht (N1). Ein ausgehängter Wechseldatenträger ist dauerhaft „gestört“ (N3). Altes Prüfergebnis nach dem Speichern (N2). |
| Feature-Vollständigkeit | 20 % | 8.9 | Alles aus Versuch 1 ist nachgeliefert: fehlgeschlagene Instanzen auf ihrer Karte und im Launcher, „Verbindung prüfen“ für alle acht Typen (auch für abgeschaltete Einträge), `! *`, Proxmox-Last und HA-Gäste, „veraltet“-Markierung. Klein: `! *` ist in der Oberfläche nur über die Aktion „Alle zeigen“ auffindbar, die Doku nennt es nicht. |
| Sicherheit | 15 % | 9.0 | `integration_check` ist nur im Fenster „Einstellungen“ freigegeben und durch den Rechte-Test in `review_phase2_v2.rs` abgedeckt. Die Prüfung fragt nur gespeicherte Einträge. Fehler laufen über die Schwärzung des Clients; ein vom Server wiederholtes Secret erscheint weder im Text noch im `Debug` (Reviewer-Test). Status-Client und Such-Client teilen die angemeldeten Secrets. Links aus Prüfungen öffnen nur http(s). `SECURITY.md` hat jetzt einen Abschnitt zu Phase 4. Klein: Die Rückfrage vor „Deploy“ richtet sich nach dem angezeigten Zustand; `execute` prüft ihn nicht erneut (N5). |
| Testqualität & Abdeckung | 15 % | 8.1 | Neu sind 13 Tests in `scry-integrations`, 3 im Hub, 3 im Status-Provider bzw. Modell, 1 in `scry-net` und 3 für die Seite „Integrationen“; dazu die übernommenen Reviewer-Tests (13 Rust, 4 Oberfläche). Es fehlt ein Test, der einen Teilausfall durch den Hub führt (M1). Mehrere Wiremock-Tests scheitern unter paralleler Last reproduzierbar (N4). |
| Codequalität & Architektur | 10 % | 8.8 | Gemeinsame Bausteine statt Kopien: `clients`, `get_fresh`/`stale`/`mark_stale`, `Envelope`/`nullable`/`present`. `Parts`/`Gap` für Kubernetes, `part` für Komodo. `SetupFailure` als Diagnose, `ConnectionError` mit sauberer Abbildung auf Fehlercodes. Der Hub ist knapp und gut kommentiert. Die Fachlogik bleibt in den Crates, `app/` ist Klebstoff. Klein: Ein Neuladen per `refresh` während einer laufenden Abfrage hinterlässt eine Anforderung, die gleich danach eine weitere Abfrage auslöst (N5). |
| Dokumentation | 10 % | 8.7 | Bestätigung, Teilausfälle, „veraltet“, Verbindungsprüfung, `expect_status`, Voreinstellungen, Rechte für Komodo-Aktionen, Keywords im Launcher-Leitfaden und der Abschnitt in `SECURITY.md` sind beschrieben und stimmen. Lücken: `! *` fehlt; dass bei einem Teilausfall die Störungen der fehlenden Liste verschwinden (M1) und was „noch ohne Antwort“ zählt (N1), steht nirgends. |

**Rechnung:** 0.30 · 8.4 + 0.20 · 8.9 + 0.15 · 9.0 + 0.15 · 8.1 + 0.10 · 8.8 + 0.10 · 8.7
= 2.52 + 1.78 + 1.35 + 1.215 + 0.88 + 0.87 = **8.615 → 8.6**

## Prüfläufe

Alle Läufe auf dem Stand `601bb35`, Werkzeuge aus `%USERPROFILE%\.cargo\bin`. Ein zweiter
Reviewer baute gleichzeitig in einem anderen Arbeitsverzeichnis.

| Prüfung | Ergebnis |
|---|---|
| `cargo fmt --all -- --check` | grün |
| `cargo clippy --workspace --all-targets -- -D warnings` | grün |
| `cargo test --workspace`, 1. Lauf | **rot**: 1 Test fehlgeschlagen, `services::tests::health_checks_follow_the_expected_status` (`services.rs:289`: `Down` statt `Ok`, Zeitüberschreitung gegen 127.0.0.1 unter Last). Cargo bricht danach ab. |
| derselbe Test einzeln, 3 × | grün |
| `cargo test --workspace`, 2. Lauf | grün: 565 bestanden, 8 ignoriert, 0 fehlgeschlagen. Davon 88 + 13 in `scry-integrations`, 12 in `scry-status`. Der Everything-Live-Test (`everything::tests::live_query_when_available`) lief gegen das laufende Everything und bestand. |
| `cargo test -p scry-integrations`, 10 × hintereinander | 9 × grün; im 1. Durchgang 11 Fehlschläge (unter Last), siehe N4 |
| `scry-integrations`-Testprogramm 8 × gleichzeitig | 5 × grün, 3 × rot mit 5, 14 und 17 Fehlschlägen, siehe N4 |
| `ui/`: `npm run check` | grün (0 Fehler, 0 Warnungen) |
| `ui/`: `npm test` | grün: 22 Dateien, 166 Tests |

Mit den vorübergehenden Kopien der Reviewer-Tests waren `cargo clippy -p scry-integrations
--tests -- -D warnings` und `npm run check` grün. Die Kopien sind wieder entfernt.

## Befunde

### Mittel

#### P4v2-M1 – Ein einzelner fehlgeschlagener Listenabruf wirkt wie eine Erholung

- Datei:Zeile:
  - `crates/status/src/hub.rs:151-153`: Prüfungen, die die Quelle nicht mehr meldet, werden
    verworfen.
  - Die Quellen lassen bei einem Teilausfall die Prüfungen der fehlenden Liste weg:
    - Kubernetes: `crates/integrations/src/kubernetes.rs:782-800` und `:966-1030`.
    - Komodo: `crates/integrations/src/komodo.rs:516-545`.
    - PBS: `crates/integrations/src/pbs.rs:294-310`. Die überfälligen Gruppen eines
      Datastores fehlen in der Zählung von „backups“.
  - Die Statusabfragen fragen nur einmal: `common.rs` (`clients`), etwa
    `kubernetes.rs:1628`.
- Beschreibung: Die Quellen melden viele Prüfungen nur, solange etwas nicht stimmt: Pods mit
  Problem, Container, überfällige Gruppen, Stacks. Seit der Nacharbeit zu P4-M2 liefert eine
  Abfrage mit einer fehlgeschlagenen Liste trotzdem ein Ergebnis. Die Prüfungen aus dieser
  Liste fehlen darin, dazu kommt eine Lücke „unbekannt“. Der Hub kann „nicht gemeldet, weil gut“
  nicht von „nicht gemeldet, weil nicht lesbar“ unterscheiden. Er verwirft die Prüfung samt
  Historie. Bei der nächsten Abfrage ist sie „neu“ und nach P4-M1 zwei Abfragen lang verborgen.
- Auswirkung: Ein Pod in `CrashLoopBackOff`, bestätigt und in der Statuszeile, verschwindet nach
  einem einzigen HTTP-500 oder einer Zeitüberschreitung der Pod-Liste:
  - Statuszeile, Tray und `!` melden für etwa zwei Intervalle „alles in Ordnung“ bzw. nur
    „1 unbekannt“.
  - Die Historie beginnt neu.
  - Eine Deployment-Liste trifft alle Workload-Prüfungen; bei Komodo verschwinden mit
    `ListStacks` alle Stacks.

  Vor der Nacharbeit war das eine unbestätigte Störung der ganzen Quelle, und der Zustand
  blieb. Die Zusage „a single slow answer is no outage“ gilt so in der anderen Richtung nicht:
  Eine einzelne langsame Antwort ist eine Erholung. Belegt durch
  `befund_a_list_that_fails_once_keeps_its_confirmed_problems`: echte Kubernetes-Abfragen
  gegen Wiremock, danach dieselben Antworten im Hub.
- Vorschlag: Fehlt eine Liste, die Liste aus dem vorigen Inventar übernehmen. Der Cache hält
  sie (`Cache::get_fresh` sieht den alten Wert); die Lücke bleibt als Prüfung. Alternativ
  meldet die Quelle dem Hub die betroffenen Bereiche (`namespace/…`, `stacks`), und der Hub
  behält deren Prüfungen unverändert. Einen Test durch den Hub ergänzen und in
  `docs/integrations.md:40-43` beschreiben, was mit den Prüfungen der fehlenden Liste geschieht.

### Niedrig

#### P4v2-N1 – Unbekannte Prüfungen: Statuszeile „noch ohne Antwort“, `!` „Alles in Ordnung“

- Datei:Zeile:
  - `crates/status/src/model.rs:174-180`: Prüfungen „unbekannt“ zählen in `summary.unknown`,
    wie Quellen ohne Antwort.
  - `ui/src/launcher/Launcher.svelte:379-385` und `ui/src/lib/i18n.ts:54`, `:117`: „Homelab:
    {count} noch ohne Antwort“.
  - `app/src/status.rs:72-73`: „Scry – 1 unbekannt“.
  - `crates/status/src/provider.rs:145`: `!` zeigt nur beeinträchtigte und gestörte Prüfungen.
- Beschreibung/Auswirkung: Prüfungen „unbekannt“ sind Dauerzustände:
  - ein Kubernetes-Namespace ohne Rechte,
  - ein konfigurierter PBS-Datastore, den der Server nicht kennt,
  - eine nicht lesbare Komodo-Liste,
  - eine Argo-CD-Anwendung, die nicht „Synced · Healthy“ ist,
  - eine fehlgeschlagene PBS-Aufgabenliste.

  Bei einer solchen Prüfung sagt die Statuszeile auf Dauer „1 noch ohne Antwort“, obwohl alle
  Systeme antworten. Ein Klick führt zu `!`, und dort steht „Alles in Ordnung“. Belegt durch
  `befund_an_unknown_check_counted_by_the_status_line_is_listed_by_bang`.
- Vorschlag: In der Zusammenfassung Quellen ohne Antwort (`waiting`) von unbekannten Prüfungen
  trennen. Die Statuszeile sagt dann „1 unbekannt“ bzw. „1 noch ohne Antwort“, und `!` listet
  unbekannte Prüfungen nach den Problemen. Alternativ führt der Klick dann zu `! *`.

#### P4v2-N2 – „Verbindung prüfen“: altes Ergebnis nach Ändern und Speichern

- Datei:Zeile: `ui/src/settings/pages/Integrations.svelte:50-51`, `:85-91` und `:135`. Das
  Ergebnis hängt an `Typ:Name`, nicht am geprüften Stand des Eintrags.
- Beschreibung/Auswirkung: Erst „Verbindung in Ordnung“, dann eine andere Adresse oder ein
  anderes Token eintragen und speichern: Das alte Ergebnis erscheint wieder, obwohl der neue
  Stand nie geprüft wurde. Während der Bearbeitung ist es richtig ausgeblendet („Erst
  speichern“). Belegt durch den Oberflächentest `befund_ein Ergebnis gilt nicht mehr, wenn der
  Eintrag geändert und gespeichert wurde`.
- Vorschlag: Mit dem Ergebnis den geprüften Eintrag (oder die Revision) merken und es nur
  zeigen, solange der gespeicherte Eintrag gleich ist. Alternativ die Ergebnisse beim Speichern
  verwerfen.

#### P4v2-N3 – Ein ausgehängter PBS-Wechseldatenträger ist dauerhaft „gestört“

- Datei:Zeile: `crates/integrations/src/pbs.rs:532-534` (`error` → `Health::Down`),
  `:302-307`; Doku `docs/integrations.md:114-116`.
- Beschreibung/Auswirkung: Wechseldatenträger (PBS 3.3+) sind dafür gedacht, ausgehängt und
  getauscht zu werden. Ein solcher Datastore steht dann nach zwei Abfragen als Störung in
  Statuszeile und Tray, bis er wieder eingehängt ist. Dasselbe gilt für fehlende
  `Datastore.Audit`-Rechte auf einem Store (HTTP 403). Mit „gestört“ als Dauerzustand verliert
  die Statuszeile an Aussagekraft.
- Vorschlag: „not mounted“ bzw. den Wartungsmodus als „unbekannt“ oder „beeinträchtigt“
  melden. Alternativ eine Liste `ignore_unmounted`/die vorhandene `datastores`-Auswahl in der
  Doku als Weg nennen.

#### P4v2-N4 – Wiremock-Tests scheitern unter paralleler Last

- Datei:Zeile, Beispiele aus drei Läufen:
  - `crates/integrations/src/services.rs:289`.
  - `docker.rs:627`, `:647`.
  - `glances.rs:711`, `:777`, `:807`, `:828`, `:838`.
  - `kubernetes.rs:2065`, `:2228`, `:2419`, `:2452`, `:2641`.
  - `komodo.rs:1158`, `:1419`, `:1460`.
  - `argocd.rs:754`, `:927`.
  - `pbs.rs:1113-1116`.
- Beschreibung: Unter Last antworten die Wiremock-Server auf 127.0.0.1 teils nicht innerhalb der
  Zeitlimits der Module (8–10 s). Die Fehlermeldung lautet dann „no answer from 127.0.0.1:… within
  the time limit“. Die Statusabfragen fragen seit der Nacharbeit nur einmal, ein Aussetzer lässt
  den Test also sofort scheitern. Tests, die Anfragen genau zählen, sehen durch die Wiederholungen
  der Suche eine Anfrage mehr: `left: 7, right: 6`, zweimal `/api/v1/nodes`.
- Auswirkung: Reproduziert:
  - im ersten `cargo test --workspace` (1 Fehlschlag, während der zweite Reviewer baute),
  - im ersten von zehn Läufen von `scry-integrations` (11 Fehlschläge),
  - bei acht gleichzeitigen Läufen dreimal (5, 14 und 17 Fehlschläge).

  Einzeln und ohne Last ist alles grün. Die Prüfung vor jedem Commit wird damit auf einem
  ausgelasteten Rechner zum Glücksspiel. Am Produkt ändert das nichts.
- Vorschlag: In den Test-Instanzen ein großzügiges `timeout = "60s"` setzen. Wo es um
  Wiederholungen geht, nur die Anfragen des betrachteten Clients zählen (oder `expect` mit
  Bereich), statt alle Anfragen exakt.

#### P4v2-N5 – Kleinigkeiten

- `crates/status/src/provider.rs:136-143`: Mit Suchtext (`! pve`) erscheinen unerreichbare und
  noch stumme Quellen immer, mit fester Relevanz (1.0 bzw. 0.6) vor den Treffern, unabhängig vom
  Text.
- `crates/integrations/src/komodo.rs:899-916`: Ob „Deploy“ gefährlich ist, folgt aus dem
  angezeigten Zustand. `execute` prüft den Zustand nicht erneut. Ein Stack, der als
  „gestoppt“ angezeigt wurde und inzwischen läuft, wird ohne Rückfrage neu erstellt.
- `crates/status/src/hub.rs:330-337` mit `:371`: Ein `refresh` während einer laufenden Abfrage
  hinterlässt eine `Notify`-Anforderung. Die Quelle fragt direkt danach noch einmal (die
  5-s-Sperre greift nur nach `last_poll`).
- Doku: `! *` steht weder in `docs/integrations.md:37-38` noch in `docs/launcher.md:69`,
  `:132-133`, nur im `CHANGELOG.md:47`.

## Was für 8.5 fehlt

Nichts; die Phase ist mit 8.6 bestanden. Für einen Nachtrag empfohlen:

1. **P4v2-M1**: Die Prüfungen einer fehlenden Liste aus dem vorigen Inventar übernehmen (oder im
   Hub behalten), mit Test durch den Hub.
2. **P4v2-N1/N2**: Quellen ohne Antwort von unbekannten Prüfungen trennen. Prüfergebnisse an
   den geprüften Stand binden.
3. **P4v2-N4**: Die Zeitlimits der Wiremock-Instanzen großzügig setzen, damit die Suite unter
   Last stabil bleibt.
4. Die Reviewer-Tests dieser Runde übernehmen.

## Reviewer-Tests

- `review-tests/phase-4-attempt-2.rs`, gehört nach
  `crates/integrations/tests/review_phase4_v2.rs` (nur Abhängigkeiten von `scry-integrations`):
  7 Tests.
  - 2 `befund_`-Tests schlagen erwartungsgemäß fehl: M1 (Kubernetes mit einmal scheiternder
    Pod-Liste, durch den Hub) und N1 (unbekannte Prüfung in `!`).
  - Es bestehen:
    - Eine neue Störung ist bis zur Bestätigung weder in der Zusammenfassung noch in `!` oder
      `! *` zu sehen; eine gute neue Prüfung zählt sofort.
    - Statusabfragen fragen genau einmal, die Suche wiederholt.
    - Nach einer fehlgeschlagenen Abfrage liefert die Suche die letzte Liste mit „stale“; nach
      einer erfolgreichen ohne.
    - Die Verbindungsprüfung zeigt das Secret weder im Fehlertext noch im `Debug`, fragt einmal,
      prüft auch abgeschaltete Einträge; ein Name eines anderen Typs ist unbekannt.
    - Die Verbindungsprüfung zählt die Prüfungen und nennt die Probleme, das schlimmste zuerst.
- `review-tests/phase-4-attempt-2.test.ts`, gehört nach `ui/src/review/phase-4-attempt-2.test.ts`:
  5 Tests.
  - 1 `befund_`-Test schlägt erwartungsgemäß fehl (N2).
  - Es bestehen:
    - Ein gespeicherter, abgeschalteter Eintrag lässt sich prüfen; die Probleme erscheinen auf
      Deutsch, der Befehl bekommt Typ und Name.
    - `integration-unknown` wird als „noch nicht gespeichert“ erklärt.
    - Der Grund eines nicht einrichtbaren Eintrags steht nur auf seiner Karte, nicht auf
      gleichnamigen Einträgen anderer Typen.
    - Die Statuszeile meldet „noch ohne Antwort“ statt „alles in Ordnung“.
- Ausgeführt wurden beide Dateien als vorübergehende Kopien an den Zielorten, die wieder entfernt
  sind.
- Es wurde kein echtes System angesprochen; alle Server waren Wiremock-Instanzen auf
  `127.0.0.1`. Die App wurde nicht gestartet. Statuszeile, Tray-Text und Einstellungsseite sind
  über Unit- und Komponententests geprüft, und ein Probestart hätte ohne erreichbare Systeme nur
  Quellen ohne Antwort gezeigt.

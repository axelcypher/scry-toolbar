# Review Phase 4 – Infrastructure (Versuch 1)

**Note: 8.0 / 10** — NICHT BESTANDEN (Schwelle 8.5)

Geprüfter Stand: Branch `phase-4`, Commit `9e27d16`. Umfang sind die Phase-4-Commits
`git log --first-parent 31c4a55..9e27d16` mit den eingemergten Seitenzweigen. Der Kern sind 23
Dateien mit +11 493/−25 Zeilen: `crates/status`, `crates/integrations`,
`crates/config/src/integrations/`, `app/src/status.rs`, `app/src/reload.rs`, die Statuszeile im
Launcher, die Seite „Integrationen“ und die Doku. Die mit `9e27d16` eingemergten Nacharbeiten zu
Phase 3 prüft ein anderer Reviewer; sie sind nicht Gegenstand dieses Berichts.

## Zusammenfassung

Phase 4 liefert den Status-Hub und alle sieben Systeme der Roadmap: Proxmox VE, Proxmox Backup
Server, Komodo, Docker über einen nur lesenden Socket-Proxy, Glances, Kubernetes und Argo CD. Dazu
kommt der Dienstkatalog (`services`) mit HTTP-Prüfung. Jedes System ist ein Suchprovider mit
eigenem Keyword und eine Statusquelle. Der Hub fragt jede Quelle in ihrem eigenen Takt ab, mit
Streuung und beim Öffnen des Launchers. Er bestätigt Verschlechterungen über zwei Abfragen, meldet
Erholung sofort und führt eine kurze Historie. Im Launcher erscheint eine Statuszeile, der Tray
nennt die Zahl der Störungen, `!` macht die Prüfungen durchsuchbar.

Die Module sind gleichförmig und sorgfältig gebaut:

- Die API-Formen sind tolerant: `null` statt Liste, fehlende Felder und Objekte ohne Namen werden
  verkraftet.
- Inventuren werden kurz zwischengespeichert, und ein Abruf läuft nie doppelt. Nur idempotente
  Anfragen werden wiederholt.
- Aktionen prüfen Ziel und Argumente gegen die frische Inventur: Proxmox die VMID und den Typ,
  Kubernetes Namespace und Name, Skalieren nur um ±1 und nie unter 0, Löschen nur von Pods mit
  Controller.
- Die Risikostufen passen; gefährliche Aktionen fragen immer nach.
- Repository- und Ingress-Links müssen http(s) sein, ohne Benutzerdaten.
- Kubernetes liest nie eine kubeconfig.
- Jeder Client meldet seine Zugangsdaten zum Schwärzen an.

Die Doku nennt für jedes System die nötigen Rechte; für Kubernetes ist eine fertige ClusterRole
angegeben. Alle Prüfläufe sind grün. Die Reviewer-Tests bestätigen den Nur-lesen-Modus, die
Rückfrage vor gefährlichen Aktionen samt Audit-Eintrag, http(s)-only-Links und geschwärzte
Komodo-Fehler.

Für die Abnahme reicht es noch nicht:

- **Der Status-Hub kann sich verklemmen** (P4-H1). `Hub::refresh` (Launcher öffnet) und
  `Hub::set_sources` (Konfiguration neu laden) nehmen ihre beiden Sperren in umgekehrter
  Reihenfolge. Treffen sie zusammen, hängen der Hauptthread und alle Statusabfragen dauerhaft.
  Gemessen: einzeln 55 ms bzw. 146 ms, gleichzeitig nach 194 Aufrufen Stillstand.
- **Die Entprellung greift nicht für Prüfungen, die erst bei einem Problem erscheinen** (P4-M1):
  ein Container in „restarting“, ein Pod mit Problem, ein HA-Fehler, eine überfällige
  Backup-Gruppe. Ein einziger Neustart steht sofort als Störung in Statuszeile und Tray.
- **Ein nicht lesbarer PBS-Datastore legt den ganzen Server lahm** (P4-M2). Das betrifft einen
  ausgehängten Wechseldatenträger, den Wartungsmodus oder fehlende Rechte: keine Suche, und der
  Status meldet „nicht erreichbar“ statt des einen Datastores.
- **Instanzen, die sich nicht einrichten lassen, verschwinden stumm** (P4-M3), etwa bei einer
  ungültigen CA-Datei. Der Grund steht nur im Log; `integration_failures` wird nie gelesen. Die
  Seite „Integrationen“ hat keine Verbindungsprüfung.

## Status früherer Befunde

Für Phase 4 ist dies der erste Bericht; frühere Befunde gibt es nicht.

## Bewertung nach Kriterien

| Kriterium | Gewicht | Teilnote | Begründung |
|---|---|---|---|
| Korrektheit & Robustheit | 30 % | 7.4 | Parser, Zustandsabbildung, Aktionsprüfung, Cache mit einem Abruf zur Zeit und Wiederholung nur für GET arbeiten korrekt (Wiremock-Tests in allen Modulen). Teilausfälle sind teils bedacht: Aufgabenliste von PBS, Knoten in Kubernetes, 404-Endpunkte von Glances. Abzüge: Verklemmung des Hubs (H1), keine Entprellung für neu erscheinende Prüfungen (M1), ein Datastore reißt PBS mit (M2), wechselnd schlechte Zustände werden nie bestätigt (N1), eine Quelle ohne Antwort gilt als „ok“ (N2), der Status-Poll leert den Such-Cache (N3). |
| Feature-Vollständigkeit | 20 % | 8.3 | Alle sieben Systeme mit Suche, Aktionen und Status, dazu Dienstkatalog, Hub, Statuszeile, Tray-Tooltip, `!`-Suche und Einstellungsseite für alle Typen mit Zertifikatsabruf. Es fehlen: Sichtbarkeit fehlgeschlagener Instanzen und eine Verbindungsprüfung (M3), „Alle zeigen“ wirkungslos (N4), Last und Gast-Zustand im Proxmox-Status laut Inventar (N8). |
| Sicherheit | 15 % | 8.6 | Secrets nur als `SecretRef`/`SecretString`, Header als sensibel markiert, Fehlertexte geschwärzt (geprüft für Komodo, PBS, Kubernetes, Argo CD, Glances). TLS über `scry-net` mit Pinning. Nur-lesen wird in der Engine erzwungen (Reviewer-Test), gefährliche Aktionen nur mit Token, Links nur http(s), Docker ohne ändernde Aktionen, keine kubeconfig. Abzüge: Proxmox meldet das nackte Token-Secret nicht an (N5); Status-Ergebnisse laufen über einen lokalen Provider ohne die Prüfung entfernter Ziele, und „Deploy“ eines laufenden Komodo-Stacks gilt nur als „Änderung“ (N7). |
| Testqualität & Abdeckung | 15 % | 7.8 | 84 neue Tests (75 in `scry-integrations`, 9 in `scry-status`). Jedes Modul nutzt Wiremock mit realistischen Antworten, Fehlern, Schwärzung und Basis-Pfaden. Der Hub ist mit angehaltener Zeit getestet. Es fehlen Tests für Nebenläufigkeit (H1), neu erscheinende Prüfungen (M1), Teilausfälle (M2), den Cache nach einem Status-Poll (N3) und „Alle zeigen“ (N4). Proxmox hat nur fünf Tests, und kein Integrationstest geht durch die Engine (Nur-lesen, Rückfrage). |
| Codequalität & Architektur | 10 % | 8.3 | Fachlogik in UI-freien Crates, `app/` ist nur Klebstoff. Einheitliche `Kind`-Konstanten, gemeinsamer `Cache`, kleine Hilfen und klare Kommentare. Abzüge: Sperrreihenfolge (H1), toter Code (`common::writable`, ungenutztes `integration_failures`), doppelte Hilfen (`nullable`, `present`, `Envelope`), veralteter Kommentar, `POLL_TIMEOUT` unter dem möglichen Zeitlimit mal Wiederholungen (N9). |
| Dokumentation | 10 % | 8.2 | `integrations.md` beschreibt jedes System mit Beispiel, Ergebnissen, Aktionen, Status und den nötigen Rechten; `configuration.md` nennt alle Schlüssel. Abweichungen: die Entprellung (M1), das Behalten der letzten Liste (N3), Voreinstellungen von `services`, `expect_status`, Rechte für Komodo-Aktionen, `launcher.md` ohne `!` und die Keywords der Integrationen, `SECURITY.md` ohne Phase-4-Abschnitt (N10). |

**Rechnung:** 0.30 · 7.4 + 0.20 · 8.3 + 0.15 · 8.6 + 0.15 · 7.8 + 0.10 · 8.3 + 0.10 · 8.2
= 2.22 + 1.66 + 1.29 + 1.17 + 0.83 + 0.82 = **7.99 → 8.0**

## Prüfläufe

Alle Läufe auf dem Stand `9e27d16`, Werkzeuge aus `%USERPROFILE%\.cargo\bin`:

| Prüfung | Ergebnis |
|---|---|
| `cargo fmt --all -- --check` | grün |
| `cargo clippy --workspace --all-targets -- -D warnings` | grün |
| `cargo test --workspace` | grün: 524 Tests bestanden, 6 ignoriert (Netzwerk/Everything), 0 fehlgeschlagen; davon 75 in `scry-integrations`, 9 in `scry-status` |
| `ui/`: `npm run check` | grün (0 Fehler, 0 Warnungen) |
| `ui/`: `npm test` | grün: 19 Dateien, 150 Tests |

Zeitkritische Tests (`crates/net`, Rohsocket-Tests) liefen trotz paralleler Last eines zweiten
Reviewers ohne Ausfall.

## Befunde

### Hoch

#### P4-H1 – `Hub::refresh` und `Hub::set_sources` verklemmen sich gegenseitig

- Datei:Zeile:
  - `crates/status/src/hub.rs:282-293`: `refresh` hält `states.read()` (`:283`) und nimmt dann
    `running.lock()` (`:284`).
  - `crates/status/src/hub.rs:242-256`: `set_sources` hält `running.lock()` (`:243`) und nimmt
    dann `states.write()` (`:248`).
  - Aufrufer: `app/src/launcher.rs:115` (jedes Öffnen des Launchers, Hauptthread) und
    `app/src/reload.rs:161`. Dort landet jedes Neuladen: Dateiwächter, Speichern in den
    Einstellungen, `>reload`, Tray.
- Beschreibung: Klassische Verklemmung durch umgekehrte Sperrreihenfolge (ABBA). Nimmt `refresh`
  die Lesesperre, während `set_sources` schon `running` hält, wartet jeder auf den anderen. Auch
  die Abfrageschleifen hängen danach, sie brauchen `states.write()` (`:336`) und blockieren damit
  Worker der Tokio-Laufzeit.
- Auswirkung: Öffnet der Nutzer den Launcher in dem Moment, in dem die Konfiguration neu geladen
  wird, friert Scry ein: Hauptthread, Statuszeile und Suchen auf den blockierten Workern. Das
  bleibt so, bis der Prozess beendet wird. Das Zeitfenster ist klein, die Folge aber nicht
  behebbar. Gemessen: 200 000 × `refresh` allein 55 ms, 20 000 × `set_sources` allein 146 ms;
  gleichzeitig steht beides nach 194 `refresh`-Aufrufen dauerhaft. Belegt durch
  `befund_refresh_and_reload_at_the_same_time_do_not_deadlock`.
- Vorschlag: In `refresh` erst die Ids der laufenden Quellen unter `running` kopieren, die Sperre
  freigeben, dann `states` lesen. Alternativ überall dieselbe Reihenfolge (`running` vor
  `states`). Den Reviewer-Test als Regressionstest übernehmen.

### Mittel

#### P4-M1 – Prüfungen, die erst bei einem Problem erscheinen, werden ohne Bestätigung gemeldet

- Datei:Zeile:
  - Neue Prüfungen gelten sofort: `crates/status/src/hub.rs:72-86` („A new check counts as it
    is“).
  - Prüfungen, die es nur im Fehlerfall gibt:
    - Docker: `crates/integrations/src/docker.rs:388-401` (`container/<name>` nur bei
      `restarting`, `dead`, `unhealthy`).
    - Kubernetes: `crates/integrations/src/kubernetes.rs:1533-1544` (Pods mit Problem).
    - Proxmox: `crates/integrations/src/proxmox.rs:544` (HA `error`/`fence`).
    - PBS: `crates/integrations/src/pbs.rs:543-555` (überfällige Gruppen).
    - Komodo: `crates/integrations/src/komodo.rs:977-994` (fehlgeschlagene Prozeduren); dazu
      Stacks, die aus „gestoppt“ heraus in `restarting` gehen.
  - Zusage: `docs/integrations.md:31-32`.
- Beschreibung: Der Hub bestätigt nur Wechsel einer Prüfung, die er schon kennt. Viele Quellen
  melden eine Prüfung aber nur, solange etwas nicht stimmt. Eine solche Prüfung ist „neu“ und
  zählt bei der ersten Beobachtung.
- Auswirkung: Ein Container, der einmal neu startet (Restart-Policy, Update), erscheint für eine
  Abfrage als „gestört“ in Statuszeile, Tray und später im Tessera-Widget. Die Zusage „a single
  slow answer is no outage“ gilt dann nicht, und die Statuszeile flackert. Belegt durch
  `befund_a_check_that_appears_bad_is_confirmed_like_any_other`.
- Vorschlag: Hatte die Quelle schon eine erfolgreiche Abfrage, gilt eine fehlende Prüfung als
  „ok“: Neue schlechte Prüfungen beginnen dann als `pending` und werden nach der zweiten
  Beobachtung bestätigt. Beim ersten Erfolg einer Quelle gilt alles sofort.

#### P4-M2 – Ein nicht lesbarer PBS-Datastore lässt Suche und Status des ganzen Servers scheitern

- Datei:Zeile: `crates/integrations/src/pbs.rs:293-295` (`try_join_all` über die Gruppen aller
  Datastores); `:516-518` (der Fall „Datastore mit Fehler“ wird dadurch praktisch nie erreicht).
  Ähnlich: `crates/integrations/src/kubernetes.rs:883-889` (ein verbotener Namespace beendet alle
  Listen), `crates/integrations/src/komodo.rs:501-513` (eine der vier Listen beendet alle).
- Beschreibung: Liefert `GET /admin/datastore/<store>/groups` für einen Datastore einen Fehler,
  scheitert die ganze Inventur. Beispiele: ein ausgehängter Wechseldatenträger (PBS 3.3+), der
  Wartungsmodus `offline` oder fehlende `Datastore.Audit`-Rechte auf diesem einen Store.
- Auswirkung: `pbs …` liefert nichts mehr. Der Status meldet nach zwei Abfragen den Server als
  nicht erreichbar („HTTP 400: datastore 'usb' is not mounted“) statt „main ok, usb gestört“. Die
  überfälligen Backups der anderen Datastores sind nicht mehr zu sehen. Belegt durch
  `befund_pbs_one_unreadable_datastore_keeps_the_others`.
- Vorschlag: Gruppen je Datastore einzeln holen. Ein Fehler setzt `Datastore::error` und
  liefert keine Gruppen; der Rest läuft weiter. In Kubernetes und Komodo Teillisten ebenso
  behandeln und den Fehler als Prüfung „unbekannt“ melden.

#### P4-M3 – Instanzen, die sich nicht einrichten lassen, bleiben unsichtbar; keine Verbindungsprüfung

- Datei:Zeile: `crates/integrations/src/lib.rs:352` und `:392-394` (nur `tracing::warn`),
  `app/src/reload.rs:162` (`integration_failures` wird geschrieben), `app/src/state.rs:62` (nie
  gelesen), `crates/net/src/tls.rs:98-108` (ungültige PEM-Datei → Fehler beim Aufbau),
  `ui/src/settings/pages/Integrations.svelte` (nur „Zertifikat abrufen“).
- Beschreibung: Eine ungültige CA-Datei (`tls.ca_file` mit kaputtem PEM) oder ein anderer
  Aufbaufehler lässt die Instanz weg. Die Konfiguration meldet nichts, denn nur eine fehlende
  Datei ist eine Warnung. Weder Launcher noch Einstellungen zeigen den Grund. Die Seite
  „Vault“ hat „Verbindung prüfen“, die Integrationen haben nichts Vergleichbares. Ob Token und
  Rechte stimmen, sieht man erst im Launcher.
- Auswirkung: Der Nutzer sucht vergeblich nach `px …` und findet den Grund nur im Log. Das passt
  nicht zum Anspruch „alle Komfortfunktionen“ und zur Statusanzeige je System.
- Vorschlag: `integration_failures` als Diagnosen in `ui_state` und auf der Seite „Integrationen“
  zeigen, je Karte. Dazu eine Schaltfläche „Verbindung prüfen“: eine Abfrage der gespeicherten
  Instanz mit Ergebnis oder Fehlercode, wie bei Vault.

### Niedrig

#### P4-N1 – Wechselnd „beeinträchtigt“/„gestört“ wird nie bestätigt

- Datei:Zeile: `crates/status/src/hub.rs:95-101`.
- Beschreibung/Auswirkung: Der Zähler für eine Verschlechterung beginnt neu, sobald sich der
  schlechte Zustand ändert. Ein Workload, der zwischen „0/2 bereit“ (gestört) und „1/2 bereit“
  (beeinträchtigt) pendelt, bleibt dauerhaft „ok“. Belegt durch
  `befund_alternating_bad_states_are_reported`.
- Vorschlag: Zählen, wie oft die Prüfung in Folge schlechter als bestätigt war, und den
  besseren der beiden schlechten Zustände bestätigen.

#### P4-N2 – Eine Quelle ohne Antwort gilt als „ok“

- Datei:Zeile: `crates/status/src/hub.rs:132-139` (`fold(Health::Ok, …)` über null Prüfungen),
  `crates/status/src/provider.rs:136-147`, `app/src/status.rs:69-72`.
- Beschreibung/Auswirkung: Vor der ersten erfolgreichen Abfrage gilt eine Quelle als „ok“. Das
  betrifft auch die Zeit nach einer ersten, noch nicht bestätigten Zeitüberschreitung (bis zu
  zwei Intervalle plus Zeitlimit mal Wiederholungen). `!` meldet dann „Alles in Ordnung“ mit
  „0 Prüfungen“, der Tray „alles in Ordnung“. Belegt durch
  `befund_a_source_without_any_answer_is_not_ok`.
- Vorschlag: `Health::Unknown`, solange `last_success` fehlt, und im Text „noch keine Antwort“.

#### P4-N3 – Der Status-Poll leert den Such-Cache; „letzte Liste behalten“ hält höchstens ein Intervall

- Datei:Zeile: `crates/integrations/src/proxmox.rs:499`, gleich in `pbs.rs:708`,
  `komodo.rs:907`, `docker.rs:362`, `glances.rs:543`, `kubernetes.rs:1503` und `argocd.rs:561`;
  `crates/integrations/src/common.rs:183-197`; Zusage in `CHANGELOG.md:11`.
- Beschreibung/Auswirkung: `poll` ruft `cache.invalidate()` und verwirft damit auch den Wert,
  den `Cache::get` bei einem Fehler bis zum Zehnfachen der Lebensdauer liefern soll. Fällt das
  System aus, liefert die Suche nach dem nächsten Poll (≤ 30 s) nur noch einen Fehler. Der
  Kubernetes-Test prüft die Suche nur vor dem Poll. Belegt durch
  `befund_search_keeps_the_last_inventory_after_a_failed_status_poll`.
- Vorschlag: Für den Status nur „frisch abrufen“ erzwingen (`get_fresh`), den alten Wert aber
  als Rückfall behalten. Veraltete Ergebnisse mit einem Hinweis kennzeichnen.

#### P4-N4 – „Alle zeigen“ führt zurück zu „Alles in Ordnung“

- Datei:Zeile: `crates/status/src/provider.rs:158-165` (`SetQuery { text: "! " }`), `:111`
  (`query.is_empty()`); `crates/core/src/query.rs:57-90` (der Text wird getrimmt).
- Beschreibung/Auswirkung: Die Aktion setzt die Eingabe auf `! `. Daraus wird wieder eine
  leere Anfrage, und es erscheint dasselbe Ergebnis. Alle Prüfungen ohne Suchtext zu sehen, ist
  nicht möglich. Belegt durch `befund_show_all_lists_every_check`.
- Vorschlag: Ein eigenes Keyword oder Wort (`! *` / `! all`) für „alle“, oder `query.raw`
  auswerten. Der Kommentar in `:130` („problems still rank higher“) trifft ebenfalls nicht zu,
  denn mit Text entfällt die Relevanz.

#### P4-N5 – Proxmox meldet das nackte Token-Secret nicht zum Schwärzen an

- Datei:Zeile: `crates/integrations/src/proxmox.rs:199-203`; zum Vergleich `pbs.rs:232-233`,
  `kubernetes.rs:826-830`, `argocd.rs:292-293`, `glances.rs:247-248`.
- Beschreibung/Auswirkung: Nur der ganze Wert `PVEAPIToken=<id>=<secret>` ist angemeldet. Ein
  Fehlertext, der nur das Secret wiederholt (Proxmox tut das heute nicht, ein Proxy davor
  vielleicht), gelangt ungeschwärzt in Meldungen und Diagnosen. Belegt durch
  `befund_proxmox_removes_an_echoed_bare_token_secret`.
- Vorschlag: `self.http.set_secret("proxmox-token-secret", secret.expose())` wie bei PBS.

#### P4-N6 – Last: Veröffentlichung bei jeder Abfrage, volle Listen

- Datei:Zeile:
  - `crates/status/src/hub.rs:161` und `:184-191`: `last_success` ändert sich bei jedem Erfolg,
    der Vergleich schlägt also immer an.
  - `app/src/status.rs:95-104`: Ereignis und Tray-Tooltip bei jeder Abfrage jeder Quelle.
  - `crates/integrations/src/argocd.rs:315`: ganze Application-Objekte mit `status.resources`
    und `history`.
  - `crates/integrations/src/kubernetes.rs:892-904`: alle Pods aller Namespaces im
    30-s-Takt.
- Beschreibung/Auswirkung: Bei acht Quellen sind das rund 16 Ereignisse und Tooltip-Wechsel pro
  Minute, auch bei verborgenem Launcher und unverändertem Zustand. Größere Argo-CD-Instanzen
  liefern alle 30 s mehrere MB.
- Vorschlag: In `forward` nur bei geänderter `StatusLine` senden. Bei Argo CD
  `?fields=items.metadata,items.spec,items.status.sync,items.status.health,items.status.operationState`
  (bzw. `selector`). Bei Kubernetes ist `fieldSelector=status.phase!=Running` für die
  Problemsuche zu erwägen.

#### P4-N7 – Risiko- und Zustandsabbildung uneinheitlich; Status-Ergebnisse ohne Prüfung entfernter Ziele

- Datei:Zeile:
  - `crates/integrations/src/komodo.rs:314-330`: „Deploy“ eines laufenden Stacks ist
    `Risk::Change`, erstellt die Container aber neu (Unterbrechung wie „Neu starten“, das
    gefährlich ist).
  - `crates/integrations/src/docker.rs:137-145` gegen `komodo.rs:958`: `unhealthy` ist bei
    Docker „gestört“, bei Komodo „beeinträchtigt“.
  - `crates/status/src/provider.rs:97-104` und `:52-60`: `StatusProvider` ist ein lokaler
    Provider, `Check::url` und die Texte kommen aber von entfernten Systemen.
- Beschreibung/Auswirkung: `action_allowed` und `strip_local_references` greifen für `!` nicht.
  Heute bauen alle Integrationen die URLs aus der konfigurierten Adresse, die Lücke ist also nur
  theoretisch. Eine spätere Integration (Phase 5), die eine URL aus der Antwort übernimmt, öffnete
  sie ungeprüft.
- Vorschlag: „Deploy“ für laufende Stacks/Deployments als gefährlich einstufen. Die Abbildung
  von `unhealthy` vereinheitlichen. Den `StatusProvider` als entfernt markieren oder die URLs der
  Prüfungen im Hub auf http(s) prüfen.

#### P4-N8 – Proxmox-Status ohne Last und Gast-Zustand

- Datei:Zeile: `crates/integrations/src/proxmox.rs:497-555`; Roadmap-Inventar „node and guest
  state, load“.
- Beschreibung/Auswirkung: Gemeldet werden Knoten online/offline, Speicher ab 90 % und HA-Fehler.
  Hohe CPU- oder Speicherlast eines Knotens und unerwartet gestoppte Gäste fehlen; die Doku
  beschreibt den tatsächlichen Umfang.
- Vorschlag: Knoten-CPU/-RAM mit Schwellen wie bei Glances; optional Gäste mit `onboot`/HA, die
  nicht laufen.

#### P4-N9 – Kleinigkeiten im Code

- Datei:Zeile:
  - `crates/integrations/src/common.rs:86-89`: `writable` wird nirgends benutzt.
  - `crates/status/src/hub.rs:21`: `POLL_TIMEOUT` von 60 s liegt unter dem möglichen
    `timeout = "120s"` mal drei Versuche; ein langsames System meldet dann „no answer within 60s“
    statt des eigentlichen Fehlers. Die Statusabfragen nutzen außer bei `services` den
    wiederholenden Client, entgegen der Begründung in `common.rs:97-98`.
  - `ui/src/settings/pages/Integrations.svelte:14`: Kommentar „this phase knows the service
    catalogue“ ist veraltet.
  - `nullable`/`present` sind in `docker.rs` und `komodo.rs`, `Envelope` ist in `proxmox.rs`
    und `pbs.rs` doppelt.
  - Bei einer noch unbestätigten Verschlechterung zeigt eine Prüfung schon das neue Detail
    („0/3 bereit“) mit dem alten Zustand „ok“ (`hub.rs:113-117`).
- Vorschlag: Aufräumen; `POLL_TIMEOUT` aus Zeitlimit und Versuchen der Quelle ableiten; für den
  Status `check_http` überall.

#### P4-N10 – Doku-Abweichungen

- Datei:Zeile:
  - `docs/integrations.md:31-32`: die Entprellung, siehe M1.
  - `docs/integrations.md:50`: „200–399 (or one of `expect_status`)“; der Code ersetzt den
    Bereich durch `expect_status`. `configuration.md` sagt das richtig.
  - `docs/configuration.md:228-245`: die Voreinstellungen von `services` (60 s, 8 s) fehlen; der
    Satz „Unless noted … 30 s / 10 s“ steht erst danach.
  - `docs/integrations.md:117-118`: Komodo nennt nicht, welche Rechte die Aktionen brauchen
    („Execute“ auf den Ressourcen).
  - `docs/launcher.md:59-68`: Die Quellentabelle nennt weder `!` noch die Keywords der
    Integrationen (`web`, `px`, `pbs`, `ko`, `dk`, `gl`, `k8s`, `argo`).
  - `SECURITY.md`: kein Abschnitt zu Phase 4. Es fehlen der Socket-Proxy statt des Sockets,
    minimale Rechte je System, der Nur-lesen-Modus je Instanz und die Statusdaten als Text
    fremder Systeme.
  - `CHANGELOG.md:11`: „keep the last answer while a system is away“, siehe N3.
- Vorschlag: Texte an das Verhalten anpassen bzw. ergänzen.

## Was für 8.5 fehlt

1. **P4-H1**: Eine feste Sperrreihenfolge im Hub; den Verklemmungstest übernehmen.
2. **P4-M1**: Neu erscheinende schlechte Prüfungen wie alle anderen bestätigen, mit Test über
   den Hub und mindestens eine Integration (Docker oder Kubernetes).
3. **P4-M2**: Teilausfälle je Datastore (und bei Kubernetes-Namespaces und Komodo-Listen) als
   Prüfung melden statt die ganze Quelle scheitern zu lassen.
4. **P4-M3**: Fehlgeschlagene Instanzen in den Einstellungen und Diagnosen zeigen; eine
   Verbindungsprüfung je Integration.
5. Die Reviewer-Tests in die regulären Suites übernehmen. N2–N5 und N10 sind klein und sollten
   mit erledigt werden.

## Reviewer-Tests

- `review-tests/phase-4-attempt-1.rs`, gehört nach
  `crates/integrations/tests/review_phase4_v1.rs` (nur Abhängigkeiten von `scry-integrations`):
  13 Tests.
  - 8 `befund_`-Tests schlagen erwartungsgemäß fehl: H1 (Verklemmung, bricht nach 60 s ab), M1,
    M2, N1, N2, N3, N4, N5.
  - Es bestehen:
    - Bestätigung, Erholung, Historie und Behalten des Zustands beim Neuladen.
    - Proxmox mit `mode = "read-only"`: nur sichere Aktionen in der Engine, „Herunterfahren“
      wird verweigert, kein POST.
    - „Herunterfahren“ fragt nach; erst mit dem Token geht genau ein POST hinaus, mit
      Audit-Eintrag.
    - Repository-Links von Argo CD nur http(s) ohne Benutzerdaten; `file:`, Laufwerks- und
      UNC-Pfade werden verworfen.
    - Komodo-Fehlertexte enthalten weder API-Schlüssel noch Secret.
- `review-tests/phase-4-attempt-1.test.ts`, gehört nach `ui/src/review/phase-4-attempt-1.test.ts`:
  4 Tests, alle bestehen. Geprüft werden:
  - Jedes Feld aller acht Integrationstypen sowie von `HealthCheck` und `Tls` hat eine deutsche
    Beschriftung und einen Hilfetext; aus dem Schema abgeleitet.
  - Die Seite „Integrationen“ auf Deutsch: alle Typen, leere Hinweise, ein neuer
    Kubernetes-Eintrag mit deutschen Feldern.
  - Die Statuszeile auf Deutsch: Zahl, erste Störung, Zähler, Tooltip mit allen Problemen, Klick
    führt zu `!`, Wechsel per Ereignis.
  - Ohne Systeme bleibt die Statuszeile verborgen.
- Ausgeführt wurden beide Dateien als vorübergehende Kopien an den Zielorten, die wieder entfernt
  sind. `cargo clippy -p scry-integrations --tests -- -D warnings` und `npm run check` waren mit
  den Kopien grün.
- Zur Messung zu H1 lief ein vorübergehender Test (entfernt): beide Aufrufe einzeln in Schleife,
  dann gleichzeitig mit Zählern im 500-ms-Takt.
- Es wurde kein echtes System angesprochen, alle Server waren Wiremock-Instanzen auf
  `127.0.0.1`. Die App wurde nicht gestartet: Die Phase-4-Teile der App (Statuszeile, Tray-Text,
  Einstellungsseite) sind über Unit- und Komponententests geprüft, und ein Probestart hätte ohne
  erreichbare Systeme nur leere Quellen gezeigt.

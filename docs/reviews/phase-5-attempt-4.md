# Review Phase 5 – Network, home and services (Versuch 4, Nachtrag)

**Note: 9.0 / 10** — BESTANDEN (Schwelle 8.5)

Geprüfter Stand: Branch `main`, Commit `21186dd`. Gegenstand sind die Integrationsteile von
`d068804` („Follow-up fixes: phase 4 modules wait after a rejected token …“), die nach dem
Review von Phase 5, Versuch 3 ([phase-5-attempt-3.md](phase-5-attempt-3.md), Note 8.9) ohne
Review hinzukamen:

- `SignInGuard` in Proxmox VE, PBS, Komodo, Kubernetes und Argo CD
  (`crates/integrations/src/{proxmox,pbs,komodo,kubernetes,argocd}.rs`):
  - PBS vergleicht den ganzen Header `PBSAPIToken=<id>:<secret>`.
  - Komodo vergleicht Schlüssel und Secret zusammen.
  - Kubernetes zählt nur die 401, die 403 ist RBAC.
- Home Assistant: Die Bereiche gehören zu dem Token, mit dem sie gelesen wurden (`areas_token`,
  `areas()`).
- `CONNECT_MAX` = 10 s in `common::client`.
- Die Meldung des Guards bei einem fehlenden Secret (`SignInGuard::check`).
- Der neue Test `crates/integrations/tests/sign_in_guard.rs`.
- Die übernommenen Reviewer-Tests `crates/integrations/tests/review_phase5_v3.rs`.
- Doku: `docs/integrations.md`, `docs/configuration.md`, `CHANGELOG.md`.

Die übrigen Teile von `d068804` (Codex, Engine, Oberfläche) gehören zu Phase 2 und 6. Die
Obergrenze der Everything-Frist bewertet [phase-3-attempt-7.md](phase-3-attempt-7.md).

## Zusammenfassung

Der mittlere Befund aus Versuch 3 ist behoben. Der Schutz sitzt weiter je Modul, nicht zentral
in `common::clients`, ist aber in allen fünf Modulen vollständig verdrahtet:

- **Jeder Sendeweg geht durch `check` und `note`.** Ich habe alle Aufrufe von `json`/`send`
  in den fünf Modulen durchgesehen.
  - Prüfung vor dem Senden: `proxmox.rs:214`, `pbs.rs:270`, `komodo.rs:528`,
    `kubernetes.rs:959`, `argocd.rs:313`.
  - Jede Antwort läuft durch `note`: Suche, Abfrage, Aufgaben (PBS) und alle Aktionen (Proxmox
    Start/Stopp, Komodo `execute`, Kubernetes PATCH/DELETE, Argo CD Sync/Refresh).
  - Einen Weg, der am Guard vorbei sendet, gibt es nicht.
- **Gleichzeitige Anfragen bilden einen Versuch.** Kubernetes mit drei Namespaces schickt je
  Versuch 16 Listen gleichzeitig. Vier Suchen und zwei Abfragen zugleich ergeben 16, 32, 32
  und 48 Anfragen nach 0 s, 61 s, 122 s und 183 s. Die Wartezeit verdoppelt sich also je
  Versuch genau einmal (Reviewer-Test).
- **Ein neues Secret geht sofort hinaus**, auch mit einer Aktion (Proxmox). Bei Komodo genügt
  auch ein neues API-Secret allein (Reviewer-Tests).
- **Kubernetes:** Eine 403 löst keine Wartezeit aus; jede Suche fragt wieder (Reviewer-Test).
  `note` wertet sie als „angenommen“, das ist richtig.
- **Fehlerzuordnung:**
  - Proxmox, PBS und Argo CD antworten auf ein ungültiges Token mit 401, Komodo auf ungültige
    Schlüssel ebenso.
  - Die 403 fehlender Rechte (PBS-Datastore in gewähltem Zustand, Argo CD RBAC, Proxmox
    `Permission check failed`) zählt nicht.
  - Komodo und Kubernetes melden eine Ablehnung erst, wenn keine Liste antwortet. Das ist bei
    einem abgelehnten Secret immer der Fall.
- **Home Assistant (P5v3-N1):** Ein neues Token leert Bereichs-Cache und Fehlerzeit.
  - Der übernommene `befund_`-Test besteht jetzt.
  - Mein Gegenstück besteht ebenfalls: Erst ein Token ohne Administratorrechte, dann eines
    mit. Die Bereiche kommen mit der nächsten Suche.
- **`CONNECT_MAX` (P5v3-N3):** Ein eigenes `timeout` verlängert den Verbindungsaufbau auf
  höchstens 10 s. `configuration.md` und `CHANGELOG.md` sagen das.

Neu sind nur drei kleine Befunde:

- `SECURITY.md` nennt die fünf Module nicht (N1).
- Den neuen Pfaden fehlen eigene Tests (N2).
- Kleinigkeiten (N3).

## Prüfläufe

Gemeinsame Läufe mit den Nachtrags-Reviews zu Phase 3 und 7 auf dem Stand `21186dd`. Werkzeuge
aus `%USERPROFILE%\.cargo\bin`, `CARGO_TARGET_DIR=%TEMP%\scry-target-reviewA`. Ein zweiter
Reviewer arbeitete gleichzeitig im selben Checkout (Phase 2 und 6). Seine Dateien waren beim
Lauf noch nicht angelegt.

| Prüfung | Ergebnis |
|---|---|
| `cargo fmt --all -- --check` | grün |
| `cargo clippy --workspace --all-targets -- -D warnings` | grün |
| `cargo test --workspace --no-fail-fast` | grün im ersten Lauf: 901 bestanden, 0 fehlgeschlagen, 12 ignoriert (63 Testprogramme). Darunter `scry-integrations` 211 Unit-Tests, `sign_in_guard` 4, `review_phase5_v1` 16, `_v2` 6, `_v3` 7 (die zwei früheren `befund_`-Tests ohne Präfix), `review_phase4_v1` bis `_v4`, `partial_failures`. Kein zeitkritischer Test ist ausgefallen, auch `review_phase4_v3::a_real_failure_of_one_datastore_is_down` nicht. |
| `ui/`: `npm run check` | grün (4504 Dateien, 0 Fehler, 0 Warnungen) |
| `ui/`: `npm test` | grün: 32 Dateien, 244 Tests |

**Reviewer-Tests am Zielort:** `review-tests/phase-5-attempt-4.rs` lief als vorübergehende
Kopie `crates/integrations/tests/review_phase5_v4.rs`: 5 Tests, alle bestanden. `rustfmt` und
`cargo clippy -p scry-integrations --test review_phase5_v4 -- -D warnings` sind sauber. Die
Kopie ist wieder entfernt.

**Kein Probestart, keine echten Systeme.** Die Scry-App wurde nicht gestartet. Alle Server waren
Wiremock-Instanzen auf `127.0.0.1`.

## Status früherer Befunde

| Befund | Status | Nachweis |
|---|---|---|
| P5v3-M1 Module aus Phase 4 ohne `SignInGuard` | **behoben** | Guard in allen fünf Modulen, siehe Zusammenfassung. Die Doku nennt die Module in `integrations.md:78-90`. Tests: `sign_in_guard.rs` (PBS, Komodo, Kubernetes, Argo CD: eine Suche fragt, fünf weitere nicht, ein neuer Wert sofort). Der übernommene Test `review_phase5_v3::proxmox_a_rejected_token_is_not_sent_on_every_search` besteht. Dazu meine Tests für Aktionen, Abfragen, gleichzeitige Versuche und die 403. Der Schutz bleibt Pflicht jedes Moduls; der Vorschlag „zentral über `common::clients`“ ist nicht umgesetzt (siehe Codequalität). |
| P5v3-N1 Home Assistant: Bereiche nach neuem Token erst nach 5 min | **behoben** | `homeassistant.rs:720-733`: Ohne Token kommen die letzten Bereiche ohne eigene Wartezeit. Ein anderes Token leert Cache und `areas_failed`. `no_admin` gilt weiter je Token (`:741`). Der übernommene Test besteht, ebenso mein Gegenstück „ohne Administrator, dann Administrator“. `CHANGELOG.md` nennt die Änderung. |
| P5v3-N2 `stale_limit` und langer Abfragetakt | offen, unberührt | `forge.rs`, `gitea.rs`, `github.rs`, `opnsense.rs`, `authentik.rs` sind in `d068804` nicht geändert. Vom Entwickler als offen geführt. |
| P5v3-N3 `connect_timeout` folgt `timeout` | **behoben** | `common.rs:120-121` (`CONNECT_MAX`), `:135` (`timeout.min(CONNECT_MAX)`, ohne eigenes Limit 4 s), `configuration.md:257`, `CHANGELOG.md`. Ein ausgeschalteter Host kostet je Versuch höchstens 10 s. Kein eigener Test (N2). |
| P5v3-N4 Gitea fragt alle Besitzer gleichzeitig | offen, unberührt | `gitea.rs` nicht geändert. |
| P5v3-N4 Guard-Text bei Traefik ohne Passwort | **behoben** | `common.rs:464-482`: Ist das gemerkte Secret leer, heißt es „as soon as the password is configured“ bzw. „sobald das Passwort eingetragen ist“. Kein Test (N2). |
| P5v3-N4 Everything-Frist ohne Kappung | **behoben** | Siehe [phase-3-attempt-7.md](phase-3-attempt-7.md). |
| P4v3-N3 Rest: Komodo prüft gegen den Cache | offen, entschärft | Unverändert, vom Entwickler als offen geführt. |

## Bewertung nach Kriterien

| Kriterium | Gewicht | Teilnote | Begründung |
|---|---|---|---|
| Korrektheit & Robustheit | 30 % | 9.0 | Alle 13 Systeme mit Anmeldung warten nach einer Ablehnung. Jeder Sendeweg der fünf Module ist geprüft, auch die Aktionen. Gleichzeitige Listen und Aufrufer bilden einen Versuch (gemessen 16/32/32/48). Ein neues Secret geht sofort, die 403 von Kubernetes zählt nicht. Die Bereiche von Home Assistant hängen am Token. Der Verbindungsaufbau ist begrenzt. Abzüge: P5v3-N2 bleibt. Ein Versuch bei Kubernetes mit Namespaces besteht aus 1 + 5·n Anfragen (N3). |
| Feature-Vollständigkeit | 20 % | 9.2 | Unverändert vollständig; der Schutz deckt jetzt alle Systeme mit Secret ab. |
| Sicherheit | 15 % | 9.1 | Die Lücke aus M1 ist geschlossen: Kein Modul sendet ein abgelehntes Secret mehr bei jeder Suche. Proxmox mit fail2ban und Argo CD oder Komodo hinter CrowdSec sind damit geschützt. Komodos Vergleichswert `both` ist ein `SecretString`, `Keys` hat kein `Debug`. Abzug: `SECURITY.md` zählt die geschützten Systeme einzeln auf und lässt die fünf neuen weg (N1). |
| Testqualität & Abdeckung | 15 % | 8.7 | `sign_in_guard.rs` ist knapp und prüft das Wichtigste für vier Module, Proxmox deckt der übernommene Test. Die früheren `befund_`-Tests bestehen ohne Präfix. Es fehlen Tests für Aktionen und Abfragen in der Wartezeit, die 403 bei Kubernetes, die neue Meldung ohne Secret und `CONNECT_MAX` (N2). Meine Tests decken die ersten beiden jetzt ab. Die Zahl der Unit-Tests in `scry-integrations` blieb bei 211. |
| Codequalität & Architektur | 10 % | 8.9 | Ein einheitliches Muster: `auth`/`token`/`bearer`/`keys` prüfen und geben den Vergleichswert zurück, jede Antwort läuft durch `note`. Die Kommentare nennen die Sonderfälle (Kubernetes-403). Abzüge: Der Schutz bleibt Pflicht jedes Moduls statt Teil von `Http`. Ein neues Modul muss ihn wieder selbst einbauen. Klein: Proxmox vergleicht nur das Secret, PBS den ganzen Header; Komodos Trennzeichen ist ein Zeilenumbruch mitten im Format-Text (N3). |
| Dokumentation | 10 % | 8.8 | `integrations.md` nennt alle 13 Systeme und die Ausnahme der Kubernetes-403. `configuration.md` nennt die 10 s, `CHANGELOG.md` ist vollständig. Abzug: `SECURITY.md` ist nicht nachgezogen (N1). |

**Rechnung:** 0.30 · 9.0 + 0.20 · 9.2 + 0.15 · 9.1 + 0.15 · 8.7 + 0.10 · 8.9 + 0.10 · 8.8
= 2.700 + 1.840 + 1.365 + 1.305 + 0.890 + 0.880 = **8.980 → 9.0**

## Neue Befunde

### Hoch

Keine.

### Mittel

Keine.

### Niedrig

#### P5v4-N1 – `SECURITY.md` nennt die fünf neu geschützten Systeme nicht

- Datei:Zeile: `SECURITY.md:131-132`: „(Synology DSM, Home Assistant, OPNsense, UniFi,
  authentik, Traefik, Gitea, GitHub)“.
- Beschreibung: `docs/integrations.md:78-80` zählt seit `d068804` alle 13 Systeme auf.
  `SECURITY.md` nennt weiter nur acht. Wer dort nachliest, hält Proxmox VE, PBS, Komodo,
  Kubernetes und Argo CD für ungeschützt. Die Ausnahme der Kubernetes-403 fehlt dort ebenfalls.
- Vorschlag: Die Aufzählung wie in `integrations.md` ergänzen, oder auf „jedes System mit
  Secret“ umstellen und auf `integrations.md` verweisen.

#### P5v4-N2 – Die neuen Wege haben keine eigenen Tests

- Datei:Zeile:
  - `crates/integrations/tests/sign_in_guard.rs:50-72`: prüft je Modul nur die Suche.
  - `crates/integrations/src/kubernetes.rs:957-959`: die Ausnahme der 403.
  - `crates/integrations/src/common.rs:464-482`: die Meldung ohne Secret.
  - `crates/integrations/src/common.rs:135`: `CONNECT_MAX`.
- Beschreibung: Ohne Test sind:
  - Aktionen und Abfragen während der Wartezeit in den fünf Modulen.
  - Die Kubernetes-403, die keine Wartezeit auslösen darf. Eine spätere Umstellung auf
    `rejecting` mit 403 fiele nicht auf.
  - Die zwei neuen Texte für ein fehlendes Secret (Deutsch und Englisch).
  - Die Kappung des Verbindungsaufbaus: `timeout = "60s"` ergibt 10 s, ohne eigenes Limit
    bleiben es 4 s.

  Die ersten beiden decken meine Tests jetzt ab (siehe unten).
- Vorschlag:
  - `review-tests/phase-5-attempt-4.rs` übernehmen.
  - In `common.rs` je einen Unit-Test für die Meldung mit leerem Secret und für die
    `HttpOptions` aus `client` ergänzen. Dafür die Berechnung des `connect_timeout` in eine
    kleine Funktion ziehen.

#### P5v4-N3 – Kleinigkeiten

- **Viele Anfragen in einem Versuch bei Kubernetes:** `kubernetes.rs:1024` (`namespaced`) und
  `:1040-1049` (`fetch`) schicken je Versuch die Knotenliste und fünf Listen je Namespace
  gleichzeitig ab, bei drei Namespaces also 16 Anfragen mit dem abgelehnten Token. Das ist
  derselbe Fall wie bei Gitea (P5v3-N4). Beim API-Server ist das unkritisch, weil er nach
  Fehlanmeldungen nicht sperrt. Steht ein Proxy mit Sperrliste davor, reicht ein Versuch.
  Vorschlag: zuerst eine Liste fragen (Knoten oder der erste Namespace), die übrigen erst nach
  deren Antwort.
- **Uneinheitlicher Vergleichswert:**
  - Proxmox merkt sich nur das Secret (`proxmox.rs:214`), PBS den ganzen Header mit der
    Token-ID (`pbs.rs:265-270`).
  - Das ist heute folgenlos: Eine geänderte `token_id` steht in der Konfiguration, und das
    Neuladen baut eine neue Instanz mit frischem Guard.
  - Gleich gebaut wäre es klarer.
- **Komodo:** Das Trennzeichen in `both` ist ein echter Zeilenumbruch im Format-Text
  (`komodo.rs:522-527`). `"{}\n{}"` liest sich besser.
- **Home Assistant:** `areas()` leert den Cache bei einem neuen Token
  (`homeassistant.rs:726-733`). Eine Abfrage, die mit dem alten Token schon läuft, legt ihr
  Ergebnis danach noch ab. Das ist nur beim Wechsel zwischen zwei gültigen Tokens möglich, und
  die Bereiche sind dann dieselben. Ohne Folgen, nur der Vollständigkeit halber genannt.

## Was für 8.5 fehlt

Nichts: Die Phase ist mit 9.0 bestanden. Empfohlen:

1. P5v4-N1: `SECURITY.md` nachziehen (eine Zeile).
2. P5v4-N2: Die Reviewer-Tests übernehmen; Unit-Tests für die Meldung ohne Secret und
   `CONNECT_MAX`.
3. Die offenen Punkte P5v3-N2 (Altersgrenze und Abfragetakt), die gleichzeitigen Anfragen eines
   Versuchs bei Gitea und Kubernetes (P5v3-N4, P5v4-N3) und Komodos Prüfung gegen den Cache bei
   Gelegenheit.

## Reviewer-Tests

- `review-tests/phase-5-attempt-4.rs`, gehört nach
  `crates/integrations/tests/review_phase5_v4.rs` (nur Abhängigkeiten von `scry-integrations`):
  5 Tests, alle bestehen.
  - `kubernetes_a_403_is_no_rejection_and_is_asked_again`: 403 überall. Jede von drei Suchen
    fragt wieder, die Meldung nennt keine Wartezeit.
  - `kubernetes_parallel_lists_and_callers_are_one_attempt`: drei Namespaces, vier Suchen und
    zwei Abfragen je Durchgang, Uhr von Tokio um je 61 s vorgestellt. 16, 32, 32, 48 Anfragen.
  - `proxmox_a_rejected_token_sends_no_action_and_a_new_secret_goes_out_at_once`: Die Suche
    nimmt das Token an, dann wird es widerrufen.
    - Die Abfrage bekommt die 401.
    - Drei weitere Abfragen und drei `vm.start` senden nichts, auch kein POST.
    - Mit einem neuen Secret geht der POST sofort.
  - `komodo_a_new_api_secret_alone_goes_out_at_once`: In der Wartezeit fragen Suche und
    Abfrage nicht. Ein neues API-Secret bei gleichem Schlüssel geht sofort.
  - `home_assistant_an_admin_token_after_a_plain_one_brings_the_areas_at_once`: Das Template
    antwortet dem ersten Token 403, dem zweiten mit dem Bereich. Der Bereich erscheint mit der
    nächsten Suche.
- Ausgeführt als vorübergehende Kopie am Zielort, danach entfernt. Kein echtes System wurde
  angesprochen.

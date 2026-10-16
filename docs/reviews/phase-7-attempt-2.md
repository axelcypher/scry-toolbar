# Review Phase 7 – Status IPC, release (Versuch 2)

**Note: 8.6 / 10** — BESTANDEN (Schwelle 8.5)

Geprüfter Stand: Branch `phase-7`, Commit `0a15ab5`. Gegenstand sind der Phase-7-Commit
`0dbcf61` und die Behebungen aus `0a15ab5` (20 Dateien, +761/−133). Die Zusammenführung `46031f9`
brachte Nacharbeiten anderer Phasen und gehört nicht dazu.

- `crates/ipc`: Server und Client der Pipe (`pipe.rs`), Label und Prüfung des Clients
  (`security.rs`), `Request::SecretsChanged` und `Request::kind` (`lib.rs`), neuer Test
  `a_flood_of_silent_clients_does_not_end_the_server`, übernommene Reviewer-Tests
  `tests/review_phase7_v1.rs`.
- `crates/cli`: `printable`, das Lesen des Werts aus stdin, `SecretsChanged` nach `secrets set`,
  `prompt.rs` mit Ctrl-Handler und `Zeroizing`.
- `app/src/ipc.rs`: Log nur mit `kind`, Handler für `SecretsChanged`.
- `.github/workflows/release.yml`, `packaging/sign.ps1`.
- Doku: `docs/scryctl.md`, `docs/tessera.md`, `docs/installation.md`, `docs/releasing.md`,
  `docs/architecture.md`, `docs/configuration.md`, `SECURITY.md`, `CHANGELOG.md`.

## Zusammenfassung

Die drei schweren Befunde aus Versuch 1 sind behoben und gemessen:

- **Kein Client beendet den Server mehr** (P7-H1):
  - Nach einem Fehler beim Anlegen versucht der Server es alle 200 ms erneut.
  - Nach einem Fehler von `connect` legt er die nächste Instanz trotzdem an.
  - `max_instances` ist 40. 8 Anfragen laufen gleichzeitig, bis zu 32 Verbindungen sind offen,
    weitere schließt der Server sofort.
  - Die beiden früheren `befund_`-Tests bestehen.
  - Ein neuer Reviewer-Test hält 200 Verbindungen offen, auch die, die der Server schon
    geschlossen hat. Der Server läuft weiter und antwortet nach 7.9 s wieder. Geschlossene, aber
    vom Client gehaltene Instanzen zählen also nicht gegen die Grenze.
- **Sandbox-Prozesse kommen nicht mehr an die Pipe** (P7-M1): Das Label `NWNR` sperrt auch das
  Lesen (übernommener Test). Zusätzlich prüft `verify_client` jeden Client.
- **Die Tessera-Klicks öffnen kein Konsolenfenster mehr** (P7-M2): Das Beispiel nutzt `exec scry`
  und `exec scry --settings`. Im Code von Tessera nachgelesen: `exec` läuft über
  `std::process::Command` mit Suche auf `PATH`. `scry.exe` ist ein Fensterprogramm, die
  Einzelinstanz reicht `--settings` weiter (`app/src/lib.rs:207-219`).

Auch die Wiederholung im Client ist sauber:

- Sie hält die Frist ein: Gegen einen Server, der jede Verbindung sofort schließt, gibt es
  20 Versuche in 1 s, danach `Timeout`.
- Sie führt nichts doppelt aus: 30 gleichzeitige `show` an einen Handler mit 1 s werden alle
  beantwortet, jede genau einmal bearbeitet.
- Eine zu große Anfrage ergibt weiter `too-large` und nicht `Timeout`.

Neu und noch offen:

- **Ein erhöhtes `scryctl` erreicht ein normales Scry nicht mehr** (P7v2-M1). `verify_client`
  liest das Token des Clientprozesses. Ein Prozess mit mittlerer Integrität darf das Token eines
  erhöhten Prozesses in der Regel nicht öffnen; Tessera nennt genau das in seinem Code. Der
  Server schließt dann still, `scryctl` wiederholt bis zur Frist und meldet nach 5 s „Scry did
  not answer in time“. Vor Versuch 2 ging das. Die Doku nennt nur den umgekehrten Fall.
- Eine stumme Verbindung belegt bis zu 10 s (5 s Warten auf den Platz, dann 5 s für die Anfrage).
  32 stumme Verbindungen halten einen gewöhnlichen Client 9.7 s auf, länger als die 5 s von
  `scryctl` (P7v2-N1, gemessen).

## Status früherer Befunde

| Befund | Status | Nachweis |
|---|---|---|
| P7-H1 – Neun Verbindungen beenden den Server | **behoben** | `crates/ipc/src/pipe.rs:83-107`: Wiederholung mit `RETRY`, Ersatz nach einem Fehler von `connect`, `MAX_OPEN`-Grenze. `:134`: `max_instances(MAX_OPEN + 8)`. `:116`: Frist für den Platz. Die früheren `befund_`-Tests `neun_stumme_verbindungen_beenden_den_server` und `zwoelf_langsame_anfragen_werden_alle_beantwortet` bestehen (`crates/ipc/tests/review_phase7_v1.rs`). Reviewer-Test mit 200 gehaltenen Verbindungen: Der Server läuft weiter. Rest: siehe P7v2-N1. |
| P7-M1 – Niedrige Integrität öffnet die Pipe lesend | **behoben** | `security.rs:200` `S:(ML;;NWNR;;;ME)`; `niedrige_integritaet_oeffnet_die_pipe_nicht_lesend` und `…_kann_den_server_nicht_beenden` bestehen. `verify_client` (`security.rs:156-176`) für jede Verbindung, `pipe.rs:112`. Die Doku ist richtiggestellt (`SECURITY.md:188-191`, `docs/scryctl.md:38-41`). Folge: P7v2-M1. |
| P7-M2 – Konsolenfenster bei jedem Klick | **behoben** | `docs/tessera.md:16-17` `exec scry`, `exec scry --settings`; `:30-33` erklären den Unterschied zwischen `command` und `exec`. Gegen den Code von Tessera geprüft (`crates/common/src/process.rs`, `exec`). |
| P7-N1 – Keine Rückfälle wie in Tessera | **teilweise** | Das erhöhte Scry ist als Grenze dokumentiert (`docs/scryctl.md:52-54`). Der fremde Name war schon dokumentiert. „The same conventions as `tessera-ipc`“ steht weiter in `crates/ipc/src/lib.rs:15` und `docs/tessera.md:45`. Tests für die Ablehnungswege fehlen weiter. |
| P7-N2 – Verdeckte Eingabe | **behoben** | `prompt.rs`: Hinweis ohne Konsole, Ctrl-Handler stellt den Modus wieder her (statischer `Mutex`, `take()`, also genau einmal), `Zeroizing`. `main.rs:264-276`: nur die erste Zeile. Hinweis auf PowerShell 5.1 in `docs/scryctl.md:17`. Rest: `read_to_string` kann beim Wachsen ungenullte Kopien hinterlassen (P7v2-N3). |
| P7-N3 – Secret wirkt erst nach `cache_ttl` | **behoben** | `main.rs:238` schickt `SecretsChanged`, `app/src/ipc.rs` leert den Vault-Cache wie das Einstellungsfenster. `delete` schickt nichts; das Einstellungsfenster macht es genauso (`app/src/commands.rs:291`). |
| P7-N4 – Abfrage im Debug-Log | **behoben** | `app/src/ipc.rs`: `request = request.kind()`; `Request::kind` in `lib.rs`. |
| P7-N5 – Steuerzeichen im Terminal | **behoben** | `main.rs` `printable` für `short`, `text`, `source`, `title`, `detail`; Test `text_from_the_homelab_reaches_the_terminal_without_control_characters`. |
| P7-N6 – Release-Workflow | **größtenteils behoben** | Build-Job ohne Schreibrecht (oben im Workflow `contents: read`), `persist-credentials: false`. Prüfung, dass der Tag auf `main` liegt. `ref_name` über `env`. Veröffentlichen in einem eigenen Job mit `contents: write`, der nur das Artefakt lädt. Alle vier SHAs per GitHub-API bestätigt (siehe Prüfläufe). Rest: P7v2-N2. |
| P7-N7 – Kleinigkeiten | **größtenteils behoben** | `architecture.md:134-135`, Desktopverknüpfung und `PATH` nach der Installation (`installation.md:9-13`), „or with“ (`configuration.md:461`), WiX-DLLs in `releasing.md` genannt (statt sie zu überspringen; das ist vertretbar), `sign.ps1` lässt ein leeres Passwort weg. Offen: `scryctl settings <unbekannt>` meldet weiter Erfolg (P7v2-N3). |

## Bewertung nach Kriterien

| Kriterium | Gewicht | Teilnote | Begründung |
|---|---|---|---|
| Korrektheit & Robustheit | 30 % | 8.4 | H1 ist gründlich behoben: Schleife, Ersatzinstanz, Grenzen. Gemessen: 200 gehaltene Verbindungen und zwölf langsame Anfragen halten den Server nicht auf. Die Wiederholung im Client hält die Frist (20 Versuche/s), führt nichts doppelt aus, und `too-large` kommt weiter an. Abzüge: Ein erhöhtes `scryctl` bekommt nach 5 s einen irreführenden Timeout statt einer Antwort (P7v2-M1). Ein abgelehnter Client erfährt nie, warum. Stumme Verbindungen belegen bis zu 10 s und halten `scryctl` länger auf als seine Frist (P7v2-N1). |
| Feature-Vollständigkeit | 20 % | 9.0 | Alles aus der Roadmap. Die Tessera-Klicks gehen jetzt ohne Konsole, dazu `secrets-changed`. Nur `scryctl settings <unbekannt>` ist noch eine Politurfrage. |
| Sicherheit | 15 % | 8.8 | `NWNR` und die Prüfung des Clients schließen Sandboxes ganz aus. `SYSTEM` wird jetzt abgewiesen. Das Log nennt nur die Art der Anfrage, Steuerzeichen werden gefiltert. Der Workflow trennt Lesen und Schreiben, der Checkout behält kein Token. `SecretsChanged` leert nur einen Cache und gibt nichts heraus; jeder Prozess desselben Nutzers darf es senden, mehr als zusätzliche Abrufe bei Vault kann er damit nicht auslösen. Abzüge: Die Signiergeheimnisse stehen weiter in der Umgebung von `cargo build --release` und des Bundlers (P7v2-N2). Die Doku nennt `SYSTEM` noch als zugelassen. |
| Testqualität & Abdeckung | 15 % | 8.3 | Die acht Reviewer-Tests aus Versuch 1 sind übernommen und grün, dazu ein Test für eine Flut stummer Clients. Der neue Test erkennt einen festhängenden Server aber kaum: Mit 15 s Frist bestünde er auch dann, wenn der Server erst nach dem Ablauf der stummen Verbindungen wieder anlegt. Es fehlen Tests für `verify_client` (fremder oder erhöhter Client, `SYSTEM`), für den Handler von `SecretsChanged` und für die Ablehnungswege von `verify_server`. |
| Codequalität & Architektur | 10 % | 8.7 | Die Schleife des Servers ist klar und gut kommentiert. `Open` als Drop-Zähler, `Attempt` trennt sauber zwischen „geschlossen“ und Fehler. Das `unsafe` im Ctrl-Handler hat `SAFETY:`-Kommentare, die Handles liegen als Zahl in einem `Mutex`. Kleinigkeiten: `verify_client` liest bei jeder Verbindung die eigene SID neu, die Prüfung läuft synchron im async-Task (billig). Die Frist für die Anfrage beginnt erst mit dem Platz (N1). |
| Dokumentation | 10 % | 8.6 | Die Zusagen stimmen jetzt mit dem Verhalten überein (Grenzen, Label, Klicks, `PATH`, Signierreihenfolge, Workflow). Abzüge: Das erhöhte `scryctl` fehlt (M1). `docs/scryctl.md:38` und `SECURITY.md:188` lassen `SYSTEM` zu, das der Server abweist. „same conventions as `tessera-ipc`“ steht noch da. |

**Rechnung:** 0.30 · 8.4 + 0.20 · 9.0 + 0.15 · 8.8 + 0.15 · 8.3 + 0.10 · 8.7 + 0.10 · 8.6
= 2.52 + 1.80 + 1.32 + 1.245 + 0.87 + 0.86 = **8.615 → 8.6**

## Prüfläufe

Alle Läufe auf dem Stand `0a15ab5`, Werkzeuge aus `%USERPROFILE%\.cargo\bin`,
`CARGO_TARGET_DIR=%TEMP%\scry-target-review7`:

| Prüfung | Ergebnis |
|---|---|
| `cargo fmt --all -- --check` | grün |
| `cargo clippy --workspace --all-targets -- -D warnings` | grün |
| `cargo test --workspace --no-fail-fast` | grün: 896 bestanden, 0 fehlgeschlagen, 12 ignoriert (62 Testprogramme), darunter die acht Tests aus `review_phase7_v1.rs` und `a_flood_of_silent_clients_does_not_end_the_server`. Kein zeitkritischer Test ist ausgefallen, auch `review_phase4_v3::a_real_failure_of_one_datastore_is_down` nicht. |
| `ui/`: `npm run check` | grün (0 Fehler, 0 Warnungen) |
| `ui/`: `npm test` | grün: 32 Dateien, 244 Tests |
| Reviewer-Tests `review-tests/phase-7-attempt-2.rs` (als vorübergehende Kopie `crates/ipc/tests/review_phase7_v2.rs`, danach entfernt) | 5 Tests, zweimal hintereinander mit gleichem Ergebnis: 4 bestehen, 1 `befund_`-Test scheitert wie erwartet (P7v2-N1, Antwort nach 9.69 s). |
| GitHub-API (nur lesend, `gh api repos/<owner>/<repo>/git/ref/tags/<tag>`) | `actions/checkout` `v7.0.1` → `3d3c42e…`, `actions/upload-artifact` `v7.0.2` → `cf430e0…`, `actions/download-artifact` `v8.0.2` → `9000827…`, `actions/setup-node` `v7.1.0` → `949feb2…`: Alle Tags zeigen auf genau diese Commits (Typ `commit`), und alle sind die neuesten Releases. `download-artifact` v8 prüft Hashes jetzt streng und passt zu `upload-artifact` v7. |

Nicht ausgeführt wurde auftragsgemäß die echte App (`scry.exe`); den Probestart macht der
Auftraggeber parallel. Das MSI wurde nicht gebaut und nicht installiert.

Nicht prüfbar waren:

- **Erhöhtes `scryctl`** (P7v2-M1): Diese Sitzung läuft mit mittlerer Integrität, ein erhöhter
  Prozess ließ sich nicht starten. Abgeleitet aus dem Code und gestützt durch
  `tessera-wm/crates/ipc/src/security.rs:242-244` („An elevated server may deny a non-elevated
  client access to its token“; dort für die Gegenrichtung). In dieser Sitzung verweigerten neun
  Prozesse schon `OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION)`; `tasklist` nennt für sie
  keinen Nutzer.
- Ein Lauf des Workflows auf GitHub, darunter `git fetch` ohne Anmeldedaten im privaten
  Repository (P7v2-N2).
- Das Echo in mintty und der Ctrl-Handler in einer echten Konsole, nur aus dem Code abgeleitet.
- Klicks in einer laufenden Tessera-Leiste, nur aus dem Code von Tessera abgeleitet.

## Befunde

### Mittel

#### P7v2-M1 – Ein erhöhtes `scryctl` erreicht ein normales Scry nicht mehr und meldet nach 5 s einen Timeout

- Datei:Zeile:
  - `crates/ipc/src/security.rs:159-176`: `verify_client` öffnet das Prozesstoken des Clients
    (`process_token`, `:165`).
  - `crates/ipc/src/pipe.rs:112-115`: Bei einem Fehler wird die Verbindung still geschlossen.
  - `crates/ipc/src/pipe.rs:178-184`: Der Client wertet das als `Attempt::Closed` und versucht es
    bis zur Frist erneut.
  - `crates/cli/src/main.rs:238`: `secrets set` wartet danach auf `SecretsChanged`.
  - Doku: `docs/scryctl.md:52-54` nennt nur den umgekehrten Fall.
- Beschreibung:
  - Scry läuft normal mit mittlerer Integrität. Ein Prozess dieser Stufe darf das Token eines
    erhöhten Prozesses desselben Nutzers in der Regel nicht öffnen: Die Standard-DACL eines
    erhöhten Tokens lässt nur `Administrators` und `SYSTEM` zu, und im gefilterten Token ist
    `Administrators` nur „deny only“.
  - `verify_client` scheitert daher an jedem `scryctl` aus einer Konsole „als Administrator“.
  - Der Server schließt ohne Antwort. Der Client hält das für „kein Platz“ und versucht es
    5 s lang etwa 100-mal, dann meldet er „Scry did not answer in time“ (Exit 1).
  - In Versuch 1 ging das: Der erhöhte Client darf das Token des Servers lesen.
  - Die Tessera-Leiste ist nicht betroffen, sie läuft auch bei einem erhöhten Tessera
    unerhöht (`tessera-wm/crates/daemon/src/win/platform.rs:741-750`, `spawn_companion`).
- Auswirkung: Für Admins im Homelab ist eine erhöhte Konsole üblich. Dort scheitern `scryctl
  status`, `ping`, `reload`, `show` und `settings` mit einer irreführenden Meldung. `secrets
  set` speichert, braucht aber 5 s länger. Die Ursache steht nur mit `log_level = "debug"` im
  Log.
- Vorschlag:
  - Den Client über die Pipe selbst prüfen: `ImpersonateNamedPipeClient` und dann
    `OpenThreadToken(…, TOKEN_QUERY, OpenAsSelf = true)` und `RevertToSelf`. Die
    Identifikationsebene erlaubt genau das Abfragen. Das gilt dann auch für erhöhte Clients und
    hängt nicht an der PID.
  - Oder: Ist das Token nicht lesbar, annehmen. DACL und Label stellen Nutzer und Integrität ab
    „medium“ schon sicher; `verify_client` schließt darüber hinaus nur `SYSTEM` aus.
  - Abgelehnte Clients mit `Response::error("refused", …)` beantworten statt still zu schließen.
    Der Client bricht dann sofort mit einer klaren Meldung ab.
  - Einen Test für die Ablehnung ergänzen; ein fremder Client lässt sich mit einem Kindprozess
    oder einem duplizierten Token nachstellen.

### Niedrig

#### P7v2-N1 – Eine stumme Verbindung belegt den Server bis zu 10 s; 32 davon halten `scryctl` länger auf als seine Frist

- Datei:Zeile: `crates/ipc/src/pipe.rs:116` (5 s für den Platz), `:146` (weitere 5 s für die
  Anfrage, ab dem Platz gezählt); `crates/cli/src/main.rs:113` (`scryctl` wartet 5 s).
- Beschreibung: Wer den Platz kurz vor Ablauf seiner Wartezeit bekommt, hat danach noch einmal
  5 s für die Anfrage. Ein gewöhnlicher Client hat seine Anfrage längst im Puffer der Pipe, ihn
  träfe eine Frist ab dem Verbinden nicht.
  - Gemessen: `befund_eine_stumme_verbindung_belegt_den_server_hoechstens_fuenf_sekunden` öffnet
    32 stumme Verbindungen. Ein Ping bekommt erst nach 9.69 s eine Antwort (zweimal gleich).
  - Mit 200 gehaltenen Verbindungen sind es 7.95 s.
- Auswirkung: Ein Prozess desselben Nutzers kann `scryctl` und das Tessera-Widget länger als
  dessen Frist aufhalten. Verbindet er laufend neu, gilt das für unbestimmte Zeit. Er kann Scry
  aber ohnehin beenden, deshalb nur „niedrig“. Ein Ende des Servers ist es nicht mehr.
- Vorschlag: Eine Frist je Verbindung ab `connect` (z. B. `Instant` beim Annehmen, Lesen mit
  `timeout_at`). Dann belegt eine stumme Verbindung höchstens 5 s. Den `befund_`-Test
  übernehmen.

#### P7v2-N2 – Workflow: Signiergeheimnisse beim Bauen, `git fetch` ohne Anmeldedaten

- Datei:Zeile: `.github/workflows/release.yml:76-86`, `:50`.
- Beschreibung:
  - **Geheimnisse:** Nur der Schritt „Installer“ bekommt PFX und Passwort. In ihm baut
    `release.ps1` aber `scryctl` und `scry.exe` im Release-Profil neu (`cargo build --release`,
    `tauri build`). Die Build-Skripte aller Abhängigkeiten und der Bundler laufen also mit
    `SCRY_SIGN_PASSWORD` und `SCRY_SIGN_PFX` in der Umgebung. Der Teil von P7-N6 bleibt.
    `/p` steht weiter auf der Befehlszeile von `signtool`.
  - **`git fetch`:** Das Repository ist privat, `persist-credentials: false` lässt kein Token
    zurück. `git fetch --no-tags origin main` scheitert damit, im ungünstigen Fall wartet ein
    Credential-Helfer. Wegen `fetch-depth: 0` liegt `origin/main` schon vor, die Prüfung mit
    `merge-base` stimmt trotzdem. Der Abruf ist überflüssig.
- Vorschlag: In einem Schritt ohne Geheimnisse vorbauen (`cargo build --release --locked -p
  scry-cli -p scry-app` mit denselben Features, die der Bundler nutzt). Dann führt der Bundler
  im Installer-Schritt keine Build-Skripte mehr aus. `git fetch` streichen.

#### P7v2-N3 – Kleinigkeiten

- `docs/scryctl.md:38` und `SECURITY.md:188`: „Only the user and `SYSTEM` may open it“. Seit
  `verify_client` weist der Server `SYSTEM` ab (`security.rs:156-158` sagt das auch). Entweder
  `SY` aus der DACL nehmen oder den Satz anpassen.
- `crates/ipc/src/lib.rs:15`, `docs/tessera.md:45`: „the same conventions as `tessera-ipc`“.
  Tessera weicht bei einem fremden Namen aus und hat Rückfälle für erhöhte Server (Rest von
  P7-N1).
- `scryctl settings <unbekannt>` meldet weiter Erfolg und öffnet die erste Seite (Rest von P7-N7).
- `crates/cli/src/main.rs:270-273`: `read_to_string` in einen `Zeroizing<String>` kann beim Wachsen
  des Puffers ungenullte Kopien freigeben. `String::with_capacity(64 * 1024)` vorab vermeidet
  das.
- `crates/ipc/tests/pipe.rs:186-215` (`a_flood_of_silent_clients_does_not_end_the_server`): Mit 15 s Frist besteht der neue Test auch, wenn der
  Server bis zum Ablauf der stummen Verbindungen festhängt. Eine Frist unter 5 s nach dem
  Schließen der stummen Clients wäre aussagekräftiger.

## Was für 8.5 fehlt

Nichts; die Phase ist bestanden. Vor der Freigabe sollten erledigt werden:

1. **P7v2-M1:** den Client über `ImpersonateNamedPipeClient` prüfen oder ein unlesbares Token
   annehmen; abgelehnte Clients mit einer Fehlermeldung beantworten. Sonst den Fall in
   `docs/scryctl.md` nennen.
2. **P7v2-N1:** eine Frist je Verbindung; den `befund_`-Test übernehmen.
3. Die übrigen Reviewer-Tests nach `crates/ipc/tests/review_phase7_v2.rs` übernehmen.

## Reviewer-Tests

- `review-tests/phase-7-attempt-2.rs`, gehört nach `crates/ipc/tests/review_phase7_v2.rs` (nur
  die Abhängigkeiten von `scry-ipc`, eigene Pipe-Namen `scry-review7b-…`): 5 Tests.
  - Es bestehen:
    - `gehaltene_verbindungen_ueber_der_grenze_legen_den_server_nicht_still`: 200 Verbindungen,
      die nie geschlossen werden; der Server läuft weiter und antwortet (7.95 s).
    - `wiederholungen_fuehren_keine_anfrage_doppelt_aus`: 30 `show`, jede genau einmal bearbeitet.
    - `die_wiederholung_haelt_die_frist_und_dreht_nicht_durch`: Ein Server, der sofort
      schließt; `Timeout` nach 1 s bei 20 Versuchen.
    - `eine_zu_grosse_anfrage_ergibt_too_large`: 200 KiB über `request_at`; `too-large` nach
      8 ms, der Handler läuft nicht.
  - Scheitert erwartungsgemäß:
    `befund_eine_stumme_verbindung_belegt_den_server_hoechstens_fuenf_sekunden` (P7v2-N1).
- Ausgeführt als vorübergehende Kopie unter `crates/ipc/tests/review_phase7_v2.rs`, danach
  entfernt. `git status` zeigt danach nur `review-tests/phase-7-attempt-2.rs`, diesen Bericht und
  `docs/reviews/README.md`.

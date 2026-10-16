# Review Phase 7 – Status IPC, release (Versuch 1)

**Note: 7.9 / 10** — NICHT BESTANDEN (Schwelle 8.5)

Geprüfter Stand: Branch `phase-7`, Commit `cc65b9f`. Gegenstand ist der Phase-7-Commit `0dbcf61`
(34 Dateien, +2 256/−26); `46031f9` führt `main` mit Nacharbeiten zusammen, die eigens geprüft
wurden, und gehört nicht dazu:

- `crates/ipc` (`scry-ipc`): Protokoll, Framing, Server und Client der Named Pipe (`pipe.rs`),
  DACL, Integritätslabel und Prüfung des Servers (`security.rs`), Tests `tests/pipe.rs`.
- `crates/cli` (`scryctl`): Befehle, verdeckte Eingabe (`prompt.rs`), Tests `tests/scryctl.rs`.
- Der Klebstoff `app/src/ipc.rs` und sein Start in `app/src/lib.rs`; `scry_target` und
  `SCRY_PREFIX` in `crates/secrets`.
- Auslieferung: `scripts/release.ps1`, `packaging/sign.ps1`, `packaging/wix/path.wxs`,
  `.github/workflows/release.yml`.
- Doku: `docs/scryctl.md`, `docs/tessera.md`, `docs/installation.md`, `docs/releasing.md`,
  `SECURITY.md` („IPC and scryctl“, „Installer and signing“), `docs/architecture.md`,
  `README.md`, `CHANGELOG.md`.

## Zusammenfassung

Phase 7 liefert alles, was die Roadmap nennt: eine Pipe je Nutzer und Sitzung, `scryctl` mit
Status für Statusleisten, das Tessera-Widget, ein MSI mit `scryctl` auf `PATH`, einen
Signier-Haken und einen Release-Workflow. Der Entwurf ist sicherheitsbewusst und hält sich eng an
`tessera-ipc`:

- **Pipe:** DACL nur für Nutzer und `SYSTEM`, Label „medium“, keine Clients von anderen
  Rechnern, nur die erste Instanz (`first_pipe_instance`). Ein zweiter Server unter demselben
  Namen scheitert (Test).
- **Client:** verbindet mit `SECURITY_IDENTIFICATION`. Vor dem ersten Byte prüft er, dass der
  Serverprozess demselben Nutzer gehört und mindestens „medium“ hat. Ist das Token nicht lesbar,
  lehnt er ab (fail closed).
- **Wenig Angriffsfläche:** fünf Anfragen, nichts davon führt eine Aktion aus, ändert ein
  System oder gibt ein Secret heraus. Unbekannte Typen sind `bad-request` (Test). Grenzen:
  64 KiB je Anfrage, 1 MiB je Antwort, 5 s bis zur Anfrage.
- **`scryctl secrets`:** nur Namen mit `scry/`, gemeinsam mit dem Einstellungsfenster über
  `scry_target`. Der Wert wird nie ausgegeben, `list` nennt nur Namen.
- **MSI:** im Installer geprüft:
  - per Maschine (`ALLUSERS=1`) nach `ProgramFiles64Folder\Scry`, mit `scry.exe` und
    `scryctl.exe`;
  - `Environment` mit `=-*PATH` und `[~];[INSTALLDIR]`: System-`PATH`, angehängt, beim
    Entfernen wieder weg; `RemoveExistingProducts` direkt nach `InstallInitialize`.
- **Workflow:** Alle drei Tag-SHAs stimmen mit den genannten Releases überein. Die Version wird
  an drei Stellen gegen den Tag geprüft; die PFX wird immer entfernt.

Für die Abnahme reicht es noch nicht:

- **Neun gleichzeitige Verbindungen beenden den IPC-Server für immer** (P7-H1). Der Server legt
  die nächste Instanz an, bevor er auf einen freien Platz wartet. Bei `max_instances = 9`
  scheitert so die zehnte mit `ERROR_PIPE_BUSY`, und `?` beendet `serve_at`. Die App
  protokolliert das nur, ein Neustart des Servers fehlt. Danach meldet `scryctl` „Scry is not
  running“ (Exit 3), das Tessera-Widget verschwindet, bis Scry neu startet. Auslöser sind neun
  stumme Clients (je 5 s) oder neun langsame Anfragen. Die Doku verspricht das Gegenteil („more
  wait for a free slot“). Gemessen mit drei Reviewer-Tests.
- **Prozesse niedriger Integrität öffnen die Pipe lesend** (P7-M1). Das Label `NW` sperrt nur
  das Schreiben. Ein Sandbox-Prozess desselben Nutzers kann keine Anfrage senden, aber Instanzen
  belegen. Zusammen mit H1 legt er Scrys IPC still (gemessen). `SECURITY.md` sagt „keeps
  sandboxed processes out“.
- **Das Tessera-Beispiel öffnet bei jedem Klick ein Konsolenfenster** (P7-M2). `on_click =
  "exec scryctl show"` startet in Tessera ein Konsolenprogramm mit `CREATE_NEW_CONSOLE`; nur
  `cmd /c` und `powershell -Command` laufen verdeckt. Das ist im Code von Tessera nachgelesen.

## Status früherer Befunde

Für Phase 7 ist dies der erste Bericht; frühere Befunde gibt es nicht.

## Bewertung nach Kriterien

| Kriterium | Gewicht | Teilnote | Begründung |
|---|---|---|---|
| Korrektheit & Robustheit | 30 % | 7.5 | Gut gelöst: Framing mit Grenze und `\r\n` (Unit-Tests), Teil-Lesungen über `fill_buf`, je Verbindung eine Anfrage, Warten auf das Schließen des Clients (keine verlorene Antwort), Frist des Clients auch in der `ERROR_PIPE_BUSY`-Schleife (Reviewer-Test). Ein halber Request blockiert andere nicht, ein sofort getrennter Client stört nicht (Reviewer-Tests). Abzug vor allem für H1: Der Server endet bei Last für immer, ohne Neustart, und `scryctl` meldet dann fälschlich „not running“. Dazu kommt, dass ein von `scryctl` geschriebenes Vault-Token im laufenden Scry erst nach `cache_ttl` wirkt (N3). |
| Feature-Vollständigkeit | 20 % | 8.8 | Alles aus der Roadmap ist da: Protokoll und `scryctl` (`show`, `settings`, `reload`, `status` in drei Formen, `ping`, `secrets list/set/delete`, `config check`, Exit-Codes), Widget-Vertrag mit Tessera, MSI mit `PATH`, Signier-Haken, Release-Workflow, Doku. Abzüge: Die dokumentierten Klickaktionen öffnen Konsolenfenster (M2). Statt Ereignissen fragt die Leiste alle 30 s ab; das ist für den Zweck vertretbar. |
| Sicherheit | 15 % | 7.5 | Stark: DACL, keine Remote-Clients, nur die erste Instanz, Identifikationsebene, Prüfung des Servers vor dem Senden mit Ablehnung bei unlesbarem Token, harmlose Anfragen, Präfixprüfung an einer Stelle, kein Wert in Ausgabe oder Log. Abzüge: Sandbox-Prozesse lesen und belegen Instanzen (M1) und legen mit H1 die IPC still. Die Abfrage aus `show` steht im Debug-Log, `SECURITY.md` verspricht für Fragen das Gegenteil (N4). Steuerzeichen aus Homelab-Daten gehen ungefiltert ins Terminal (N5). Bei `secrets set` bleibt das Echo in mintty an (N2). Der Workflow lässt Schreib-Token und Signiergeheimnisse in alle Build-Schritte (N6). |
| Testqualität & Abdeckung | 15 % | 7.5 | 8 Pipe-Tests (Antwort, viele Clients, nicht laufend, belegter Name, Zeitlimit, kaputte und zu große Anfragen, Name), 3 Unit-Tests zum Framing, 4 in `scryctl` (Parser, Ausgabeformate, Präfix, `config check`), 3 über die echte `scryctl.exe` gegen einen Ersatzserver, 1 in `app/` (Kurzform). Es fehlen Tests für die Grenzen des Servers (H1; `many_clients_at_once` besteht nur, weil der Client 50 ms wartet), für niedrige Integrität (M1), für die Ablehnungswege von `verify_server`, die DACL der erzeugten Pipe, den Handler in `app/` (`show`, `settings`, `reload`) und das Lesen des Werts (`read_value`, `prompt`). |
| Codequalität & Architektur | 10 % | 8.5 | Klein, gut lesbar und begründet kommentiert. Die Schichten stimmen: Protokoll und Transport in `scry-ipc` ohne Fenster, `scryctl` ohne App, die App nur Klebstoff mit den Wegen von Tray und Launcher. `unsafe` mit `SAFETY:`, Handles in `OwnedHandle`. Die Präfixprüfung liegt jetzt an einer Stelle. Abzüge: „same conventions as `tessera-ipc`“ stimmt in den robusten Teilen nicht. Tessera wiederholt das Anlegen mit Backoff, erlaubt 254 Instanzen, prüft den Client und hat Rückfälle für einen erhöhten Server und einen fremden Namen (H1, N1). |
| Dokumentation | 10 % | 8.0 | `scryctl.md`, `tessera.md`, `installation.md` und `releasing.md` sind knapp und praktisch, mit Exit-Codes, Widget-Tabelle, Deinstallation und Signierpfad. Abweichungen: „keeps sandboxed processes out“ (M1), „more wait for a free slot“ (H1), die Klickaktionen (M2). Dazu: „emits change events to … the IPC channel“ in `architecture.md`, die Desktopverknüpfung fehlt, ein vor der Installation gestartetes Tessera findet `scryctl` erst nach einem Neustart (N7). |

**Rechnung:** 0.30 · 7.5 + 0.20 · 8.8 + 0.15 · 7.5 + 0.15 · 7.5 + 0.10 · 8.5 + 0.10 · 8.0
= 2.25 + 1.76 + 1.125 + 1.125 + 0.85 + 0.80 = **7.91 → 7.9**

## Prüfläufe

Alle Läufe auf dem Stand `cc65b9f`, Werkzeuge aus `%USERPROFILE%\.cargo\bin` (rustc 1.98.1),
`CARGO_TARGET_DIR=%TEMP%\scry-target-review7`:

| Prüfung | Ergebnis |
|---|---|
| `cargo fmt --all -- --check` | grün |
| `cargo clippy --workspace --all-targets -- -D warnings` | grün |
| `cargo test --workspace --no-fail-fast` | grün: 886 bestanden, 0 fehlgeschlagen, 12 ignoriert (61 Testprogramme). Kein zeitkritischer Test ist ausgefallen, auch `review_phase4_v3` nicht. |
| `ui/`: `npm run check` | grün (0 Fehler, 0 Warnungen) |
| `ui/`: `npm test` | grün: 32 Dateien, 244 Tests |
| Reviewer-Tests `review-tests/phase-7-attempt-1.rs` (als vorübergehende Kopie unter `crates/ipc/tests/`, danach entfernt) | 8 Tests: 4 `befund_`-Tests scheitern wie erwartet (H1 zweimal, M1 zweimal), 4 bestehen. Zweimal hintereinander, gleiches Ergebnis. |
| GitHub-API (nur lesend) | `actions/checkout` `v4.4.0` → `11d5960…`, `actions/setup-node` `v7.1.0` → `949feb2…`, `actions/upload-artifact` `v4.6.2` → `ea165f8…`: alle drei Tags zeigen auf genau diese Commits. `dtolnay/rust-toolchain@e2a55d2` ist ein Commit auf `master` vom 2026-10-09 („Safely handle action inputs“); `master` ist ihm einen Commit voraus. |
| MSI mit `scripts/release.ps1 -SkipUi` (eigenes `CARGO_TARGET_DIR`, ohne Zertifikat; `dist\` und `app\binaries\` des Auftraggebers vorher gesichert und danach wiederhergestellt) | Lauf grün. `sign.ps1` wurde in dieser Reihenfolge aufgerufen: `binaries\scryctl-…exe`, `scry.exe`, `WixUtilExtension.dll`, `WixUIExtension.dll`, das MSI. Jedes Mal meldete es „no certificate … not signed“, der Bau lief weiter. Laut Installer-Datenbank (COM-API): `ALLUSERS=1`, `INSTALLDIR` = `ProgramFiles64Folder\Scry`, Dateien `scry.exe` und `scryctl.exe`, `Environment` `=-*PATH` = `[~];[INSTALLDIR]` in der Komponente `ScryOnPath`, `RemoveEnvironmentStrings`/`WriteEnvironmentStrings` im Ablauf, `RemoveExistingProducts` nach `InstallInitialize`, Verknüpfungen in Startmenü und Desktop. `msiexec /a` in einen Ordner unter `%TEMP%`: `scryctl.exe --version` → `scryctl 0.1.0`; `status --bar` gegen eine leere Pipe → Exit 3. Signatur: `NotSigned`, wie dokumentiert. |

Nicht wiederholt wurde der Probestart der echten App: Der Auftraggeber hat `scryctl` gegen eine
frische `scry.exe` in einer eigenen Umgebung schon geprüft. Ein eigener Lauf hätte den
Autostart-Wert des Nutzers berührt und für die Befunde nichts Neues gezeigt; sie sind mit
eigenen Pipe-Namen gemessen. Das MSI wurde nicht installiert.

Nicht prüfbar waren:

- ein Lauf des Workflows auf GitHub, darunter die Bedingung `if: env.PFX != ''` mit dem `env`
  desselben Schritts;
- das Signieren mit einem echten Zertifikat;
- das Echo in mintty (N2), nur aus dem Code abgeleitet;
- das Verhalten der Klickaktionen in einer laufenden Tessera-Leiste (M2), nur aus dem Code von
  Tessera abgeleitet.

## Befunde

### Hoch

#### P7-H1 – Neun gleichzeitige Verbindungen beenden den IPC-Server bis zum Neustart von Scry

- Datei:Zeile:
  - `crates/ipc/src/pipe.rs:72-75`: erst `create` der nächsten Instanz, dann `acquire_owned`.
  - `crates/ipc/src/pipe.rs:92`: `max_instances(MAX_CONNECTIONS + 1)` = 9.
  - `crates/ipc/src/pipe.rs:67` und `:72`: `create(...)?` beendet `serve_at` bei jedem Fehler.
  - `app/src/ipc.rs:18-25`: der Fehler wird protokolliert, kein Neustart.
  - Zusagen: `crates/ipc/src/pipe.rs:21` („more wait for a free slot“), `SECURITY.md:198-199`,
    `CHANGELOG.md`.
- Beschreibung: Für jede angenommene Verbindung legt die Schleife sofort die nächste Instanz an.
  Mit acht laufenden Verbindungen und der neunten auf der wartenden Instanz soll eine zehnte
  entstehen. Windows lehnt das mit `ERROR_PIPE_BUSY` (231) ab, weil höchstens neun erlaubt sind.
  Das `?` beendet dann den Server, die wartende Verbindung wird ohne Antwort geschlossen. Eine
  Verbindung belegt ihre Instanz bis zu 5 s ohne Anfrage, dazu die Laufzeit des Handlers und bis
  zu 2 s Warten auf das Schließen.
  - Gemessen: `befund_neun_stumme_verbindungen_beenden_den_server` mit neun Clients, die nichts
    senden: `serve_at` endet mit `Os { code: 231, "Alle Pipeinstanzen sind ausgelastet." }`.
  - `befund_zwoelf_langsame_anfragen_werden_alle_beantwortet` mit zwölf gewöhnlichen Anfragen an
    einen Handler mit 2 s: eine endet mit „the connection closed without an answer“, drei mit
    `NotRunning`, danach ist der Server beendet.
  - Der bestehende Test `many_clients_at_once` (20 Clients, 30 ms) besteht nur, weil die Clients
    bei `ERROR_PIPE_BUSY` 50 ms warten. Dadurch kommen selten mehr als acht gleichzeitig an.
- Auswirkung: Nach dem Ende gibt es keine Pipe mehr, bis Scry neu startet:
  - `scryctl` meldet „Scry is not running“ (Exit 3), obwohl Scry läuft.
  - Das Tessera-Widget verschwindet und kommt nicht wieder; die Ursache steht nur im Log.
  - Auslöser sind ein Skript mit parallelen `scryctl`-Aufrufen, langsame `reload`s, hängende
    Clients oder mit Absicht ein Prozess desselben Nutzers. Mit M1 reicht dafür ein
    Sandbox-Prozess.
- Vorschlag:
  - Den Platz vor `server.connect()` holen, so bleibt es bei acht Verbindungen und einer
    wartenden Instanz.
  - `max_instances` großzügig setzen (Tessera: 254) und die Parallelität nur über den Semaphor
    begrenzen.
  - Fehler beim Anlegen einer Instanz mit Backoff wiederholen statt `?`, wie `retry` in
    `tessera-ipc/src/server.rs`; die Instanz nach einem Fehler von `connect` ebenso ersetzen.
  - Optional in `app/src/ipc.rs` den Server nach einem Ende neu starten.
  - Die zwei `befund_`-Tests übernehmen.

### Mittel

#### P7-M1 – Prozesse niedriger Integrität öffnen die Pipe lesend und belegen Instanzen

- Datei:Zeile: `crates/ipc/src/security.rs:177` (`S:(ML;;NW;;;ME)`); `crates/ipc/src/pipe.rs:56-80`
  ohne Prüfung des Clients. Zusagen: `SECURITY.md:188-190`, `docs/scryctl.md:38-39` („processes below
  medium integrity (sandboxes) cannot (mandatory label)“), Modulkommentar
  `crates/ipc/src/lib.rs:7-9`.
- Beschreibung: Das Label `NW` (no-write-up) sperrt für Prozesse unter „medium“ nur
  Schreibrechte. Die DACL gibt dem Nutzer `GA`, also öffnet ein Prozess desselben Nutzers mit
  niedriger Integrität die Pipe mit `GENERIC_READ`. Senden kann er nicht, aber er belegt eine
  Instanz, und der Server wartet 5 s auf eine Anfrage. AppContainer-Prozesse sperrt die DACL
  (keine ACE für `ALL APPLICATION PACKAGES`). Offen bleiben klassische Low-IL-Prozesse, etwa mit
  `icacls /setintegritylevel low` oder `psexec -l` gestartete und ältere Sandboxes mit Low-Token.
  - Gemessen mit einem Faden, der ein Low-Token (S-1-16-4096) imitiert:
    `befund_niedrige_integritaet_oeffnet_die_pipe_nicht_lesend` öffnet lesend.
  - `befund_niedrige_integritaet_kann_den_server_nicht_beenden`: neun lesende Handles beenden
    `serve_at` (über H1), danach ein Ping-Timeout.
  - Die Gegenprobe `niedrige_integritaet_kann_nicht_schreiben` besteht: Schreibend kommt der
    Prozess nicht hinein.
- Auswirkung: Ein Sandbox-Prozess kann Scrys IPC stilllegen. Ist H1 behoben, kann er die acht
  Plätze dauerhaft belegen, indem er alle 5 s neu verbindet. Daten erfährt er nicht. Die Zusage
  „keeps sandboxed processes out“ stimmt so nicht.
- Vorschlag:
  - Label `S:(ML;;NWNR;;;ME)`, damit auch Lesen von unten gesperrt ist.
  - Zusätzlich im Server den Client prüfen (`GetNamedPipeClientProcessId`, Integrität und
    Nutzer, wie `client_peer` in Tessera) und Verbindungen unter „medium“ sofort schließen.
  - Den `befund_`-Test übernehmen, dazu die Gegenprobe.

#### P7-M2 – Die Klickaktionen des dokumentierten Tessera-Widgets öffnen jedes Mal ein Konsolenfenster

- Datei:Zeile: `docs/tessera.md:16-17` (`on_click = "exec scryctl show"`, `on_right_click =
  "exec scryctl settings"`), `:32` („runs without a console window“). Zum Vergleich in Tessera
  (nur gelesen):
  - `crates/common/src/process.rs:1-13`, `:43-55`, `:89-100`: `exec` startet ein
    Konsolenprogramm mit `CREATE_NEW_CONSOLE`, verdeckt nur `cmd /c` und `powershell -Command`.
  - `crates/bar/src/platform/ipc.rs:188-197`: Die Leiste führt `exec` selbst über
    `tessera_common::process::exec` aus.
- Beschreibung: Der Widget-Befehl (`command`) läuft in Tessera mit `CREATE_NO_WINDOW`; das
  stimmt. Die Klickaktionen laufen aber über `exec`, und `scryctl.exe` ist ein
  Konsolenprogramm. Bei jedem Klick erscheint kurz ein neues Konsolenfenster und nimmt kurz den
  Fokus. Mit `hide_on_blur` kann das je nach Reihenfolge auch den eben gezeigten Launcher
  wieder verbergen; das ist nicht gemessen.
- Auswirkung: Der Vertrag mit der Tessera-Leiste ist der sichtbare Teil der Phase, und das
  Beispiel zeigt bei jedem Klick ein Flackern. Wer die Doku befolgt, sieht es sofort.
- Vorschlag:
  - `on_click = "exec scry"` und `on_right_click = "exec scry --settings"`. `scry.exe` ist eine
    GUI-Anwendung; die Einzelinstanz reicht die Argumente weiter (`app/src/lib.rs:207-219`), und
    ihr Ordner liegt nach der Installation auf `PATH`.
  - Alternativ `exec cmd /c scryctl show`.
  - Die Doku sollte den Unterschied zwischen `command` und `exec` nennen.

### Niedrig

#### P7-N1 – Die Prüfung des Servers hat keine Rückfälle wie Tessera; ein fremder Name legt die IPC still

- Datei:Zeile: `crates/ipc/src/security.rs:131-157`, `crates/ipc/src/pipe.rs:59`; zum Vergleich
  `tessera-wm/crates/ipc/src/security.rs` (`verify_server`, `owner_fallback_accepts`) und
  `crates/ipc/src/server.rs` (`first_instance`, private Namen).
- Beschreibung:
  - Ist das Token des Servers nicht lesbar, lehnt `scryctl` ab. Das ist sicher, trifft aber auch
    ein erhöht gestartetes Scry: Ein nicht erhöhter Client darf dessen Token oft nicht lesen.
    Tessera prüft dafür Besitzer und Label des Pipe-Objekts.
  - Hat ein anderer Nutzer den Namen vorher angelegt, hat Scry keine IPC. Das ist dokumentiert;
    Tessera weicht dafür auf einen privaten Namen aus.
  - Die Doku verspricht „the same conventions as `tessera-ipc`“.
- Vorschlag: Die beiden Fälle in `docs/scryctl.md` nennen (erhöhtes Scry wird nicht erreicht),
  oder die Rückfälle aus Tessera übernehmen. Die Ablehnungswege brauchen Tests: ein fremder
  Server mit niedriger Integrität lässt sich über einen Kindprozess mit Low-Token nachstellen.

#### P7-N2 – Verdeckte Eingabe bei `scryctl secrets set`: Echo in mintty, Ctrl+C, Puffer

- Datei:Zeile: `crates/cli/src/prompt.rs:8-21`, `:31-53`; `crates/cli/src/main.rs:249-262`.
- Beschreibung:
  - **mintty:** `is_terminal()` meldet in Git Bash ohne winpty `true`; die Standardbibliothek
    erkennt die msys-Pipe als Terminal. `GetConsoleMode` scheitert dort aber. `EchoOff` gibt
    still auf, und der Wert erscheint beim Tippen auf dem Bildschirm. Aus dem Code abgeleitet,
    nicht gemessen.
  - **Ctrl+C:** Ctrl+C während der Abfrage beendet den Prozess, ohne den Konsolenmodus
    zurückzusetzen. In `cmd.exe` bleibt das Echo danach aus.
  - **Puffer:** `line` und `text` werden nicht genullt (`text.clear()` gibt nur frei), nur die
    Kopie in `SecretString`.
  - **Mehrzeilig:** Über stdin wird alles bis 64 KiB gelesen, entfernt werden nur die Zeilenenden
    am Schluss. Eine mehrzeilige Datei wird so ganz gespeichert, der Kommentar sagt „one line“.
  - **Kodierung:** Windows PowerShell 5.1 schickt über die Pipe ASCII (`$OutputEncoding`).
    Nicht-ASCII-Zeichen werden zu `?`; die Doku zeigt genau dieses Beispiel.
- Vorschlag:
  - Ohne Konsolenmodus abbrechen, mit dem Hinweis, den Wert über stdin zu geben, oder
    `CONIN$` öffnen.
  - Einen Ctrl+C-Handler setzen, der den Modus zurücksetzt.
  - Puffer mit `zeroize` leeren; nur die erste Zeile nehmen oder die Doku anpassen.
  - Den Hinweis auf PowerShell 7 oder `-Encoding` in `docs/scryctl.md` aufnehmen.

#### P7-N3 – Ein mit `scryctl` geschriebenes Secret erreicht das laufende Scry nicht sofort

- Datei:Zeile: `crates/cli/src/main.rs:214-229` gegenüber `app/src/commands.rs:280-288`.
- Beschreibung: Das Einstellungsfenster leert nach dem Schreiben den Vault-Cache
  (`v.clear()`). `scryctl secrets set` schreibt direkt in die Anmeldeinformationsverwaltung,
  ohne dem laufenden Scry Bescheid zu geben. Ein neues Vault-Token unter `scry/…` und die damit
  gelesenen Secrets wirken erst nach `cache_ttl`.
- Vorschlag: Nach `set`/`delete` eine Anfrage `secrets-changed` an Scry schicken, wenn es läuft
  (Fehler ignorieren), oder die Wirkung in `docs/scryctl.md` nennen.

#### P7-N4 – Die Abfrage aus `show` steht im Debug-Log

- Datei:Zeile: `app/src/ipc.rs:36` (`tracing::debug!(?request, "IPC request")`); Zusage
  `SECURITY.md:91-92` („never questions or answers“).
- Beschreibung: `scryctl show cc <Frage>` schreibt die Frage samt Abfrage mit `log_level =
  "debug"` ins Protokoll. Der Rest von Scry protokolliert bei Abfragen nur Längen.
- Vorschlag: Nur den Typ und die Länge der Abfrage protokollieren.

#### P7-N5 – `scryctl status` gibt Texte aus dem Homelab ungefiltert ins Terminal

- Datei:Zeile: `crates/cli/src/main.rs:150-174`.
- Beschreibung: `source`, `title` und `detail` kommen aus den angebundenen Systemen und aus
  deren Fehlermeldungen, etwa Namen in Home Assistant oder Antworttexte. Sie gehen ohne Filter
  in die Textausgabe. Escape-Sequenzen können das Terminal steuern; Windows Terminal kennt zum
  Beispiel OSC 52 (Zwischenablage setzen) und OSC 8 (Links). JSON maskiert sie, die Kurzform ist
  lokal erzeugt, und Tessera filtert ohnehin.
- Vorschlag: In der Textausgabe Steuerzeichen (C0, C1, ESC) entfernen oder als `\u{…}` zeigen,
  mit Test.

#### P7-N6 – Release-Workflow: Rechte und Geheimnisse für alle Build-Schritte, veraltete Aktionen

- Datei:Zeile: `.github/workflows/release.yml:28-29` (`contents: write` für den ganzen Job),
  `:31` (`actions/checkout` ohne `persist-credentials: false`), `:67-81` (Zertifikat und Passwort für `release.ps1`), `:88`.
- Beschreibung:
  - **Token:** Das Schreib-Token liegt durch `checkout` in `.git/config`. Jeder
    Build-Schritt kann es lesen: `npm ci` mit Install-Skripten, die `build.rs` aller Crates,
    der Bundler.
  - **Signiergeheimnisse:** `SCRY_SIGN_PASSWORD` und der Pfad der PFX stehen in der Umgebung von
    `release.ps1`, also auch von `cargo build` und dessen Build-Skripten. `/p` steht zudem auf
    der Befehlszeile von `signtool`.
  - **Einschleusung:** `${{ github.ref_name }}` wird direkt in Skripte eingesetzt (`:48`,
    `:100`). Tag-Namen dürfen `'`, `;` und `$` enthalten. Tags pushen kann nur, wer ohnehin
    schreiben darf.
  - **Tag:** Der Workflow prüft nicht, dass der Commit auf `main` liegt, wie
    `docs/releasing.md` es verlangt.
  - **Aktionen:** `actions/checkout` v4.4.0 und `actions/upload-artifact` v4.6.2 laufen auf
    `node20` (aktuell: v7.0.1 und v7.0.2).
- Vorschlag:
  - Bauen und Testen in einem Job mit `contents: read` und `persist-credentials: false`.
  - Signieren in einem eigenen Schritt, der die Geheimnisse allein bekommt; Veröffentlichen
    in einem eigenen Job mit `contents: write`, der nur das Artefakt lädt.
  - `github.ref_name` über `env:` übergeben.
  - Die Aktionen auf aktuelle Majors mit SHA heben.

#### P7-N7 – Kleinigkeiten in der Doku und der Bedienung

- `docs/architecture.md:134`: „emits change events to the launcher, the tray and the IPC
  channel“. Über die IPC gehen keine Ereignisse; die Leiste fragt ab.
- `docs/installation.md:9-11`: Das MSI legt auch eine Desktopverknüpfung an
  (`ApplicationDesktopShortcut` im Installer); die Doku nennt nur das Startmenü.
- `docs/tessera.md:36`: Ein Tessera, das vor der Installation lief, behält seinen alten `PATH`
  und findet `scryctl` erst nach einem Neustart von Tessera oder einer Neuanmeldung.
- `scryctl settings <unbekannt>` meldet Erfolg und öffnet die erste Seite. Die Oberfläche
  verwirft unbekannte Abschnitte still (`ui/src/settings/Settings.svelte:148-151`, `:285-287`).
  Eine Liste der gültigen Namen in `scryctl` oder eine Fehlermeldung wäre hilfreicher.
- `docs/configuration.md:461`: „Store it in the settings window (page "Credentials") with
  `scryctl secrets set <name>`“. Gemeint ist „or with“.
- `docs/releasing.md` („once per file … `scry.exe` and `scryctl.exe` …, the MSI last“): Der
  Bundler ruft `sign.ps1` auch für `WixUtilExtension.dll` und `WixUIExtension.dll` im
  Build-Ordner auf (gemessen). Mit Zertifikat bekämen diese Werkzeug-DLLs, die nicht ausgeliefert
  werden, Scrys Signatur, und jede Datei kostet einen Zeitstempel-Abruf. `sign.ps1` sollte nur
  `scry.exe`, `scryctl*.exe` und `*.msi` signieren und den Rest überspringen; die Doku sollte das
  nennen.
- `sign.ps1`: Ein leeres `SCRY_SIGN_PASSWORD` fällt in Windows PowerShell 5.1 als Argument weg,
  dann liest `signtool` `/tr` als Passwort. Besser früh mit einer klaren Meldung abbrechen.

## Was für 8.5 fehlt

1. **P7-H1:** Platz vor `connect` holen, großzügiges `max_instances`, Anlegen mit Backoff
   wiederholen statt `?`. Die zwei `befund_`-Tests müssen bestehen.
2. **P7-M1:** Label `NWNR` und Prüfung der Integrität des Clients im Server, mit dem
   übernommenen Test; `SECURITY.md` und `docs/scryctl.md` danach richtigstellen.
3. **P7-M2:** Klickaktionen im Tessera-Beispiel ohne Konsolenfenster (`exec scry`,
   `exec scry --settings`), mit einem Satz zum Unterschied zwischen `command` und `exec`.
4. Die Reviewer-Tests in `crates/ipc/tests/` übernehmen. N4 (Log) und N5 (Steuerzeichen) sind
   klein und sollten mit erledigt werden.

## Reviewer-Tests

- `review-tests/phase-7-attempt-1.rs`, gehört nach `crates/ipc/tests/review_phase7_v1.rs` (nutzt
  nur die Abhängigkeiten von `scry-ipc`, eigene Pipe-Namen `scry-review7-…`): 8 Tests.
  - 4 `befund_`-Tests schlagen erwartungsgemäß fehl:
    - H1: `befund_neun_stumme_verbindungen_beenden_den_server`,
      `befund_zwoelf_langsame_anfragen_werden_alle_beantwortet`.
    - M1: `befund_niedrige_integritaet_oeffnet_die_pipe_nicht_lesend`,
      `befund_niedrige_integritaet_kann_den_server_nicht_beenden`. Ein Faden imitiert dafür ein
      Token mit niedriger Integrität; `RevertToSelf` beendet das danach.
  - Es bestehen:
    - Ein sofort getrennter Client stört nicht.
    - Eine halbe Anfrage ohne Zeilenende blockiert andere nicht.
    - Die Frist des Clients gilt auch, wenn alle Instanzen belegt sind.
    - Schreibend kommt ein Prozess niedriger Integrität nicht an die Pipe (Gegenprobe zu M1).
- Ausgeführt als vorübergehende Kopie unter `crates/ipc/tests/review_phase7_v1.rs`, danach
  entfernt. `git status` zeigt danach nur `review-tests/phase-7-attempt-1.rs`, diesen Bericht
  und `docs/reviews/README.md`.

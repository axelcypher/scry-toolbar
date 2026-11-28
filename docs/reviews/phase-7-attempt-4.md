# Review Phase 7 – Status IPC, release (Nachtrag: Auto-Update), Versuch 4

**Note: 8.8 / 10** — BESTANDEN (Schwelle 8.5)

Geprüfter Stand: Commit `6201399` (detached Worktree), Diff `18f6fcc..6201399`, sechs Commits:

- `c73f7dd`: Abschnitt `[update]` in `scry-config` (`enabled`, `channel`, `interval_hours`),
  Prüfung, Schema.
- `60010f2`: neues Crate `crates/update`:
  - `release.rs`: Versionen, Auswahl, Prüfsummen, Speicher-Hosts;
  - `schedule.rs`: wann die nächste Prüfung fällig ist;
  - `updater.rs`: Zustandsmaschine, `update.json`, Download, Installation;
  - `http.rs`: Client über `scry-net`;
  - `token.rs`: Token aus der Anmeldeinformationsverwaltung;
  - `win.rs`: MSI-Erkennung, erhöhter Prozess, `msiexec`.
- `3feea16`: Toasts in `scry-win`.
- `0a4dacb`: Anbindung in `app/` (Start, Tray-Eintrag, Tooltip, Toast, vier Tauri-Befehle,
  Capability, Upgrade-Code in `tauri.conf.json`).
- `feddea8`: Einstellungsseite *Updates* mit Bestätigung.
- `6201399`: fester Installer-Name in `release.ps1` und Workflow, Doku.

Maßstab ist das gemeinsame Konzept `auto-update/konzept.md` (Stand 28.11.2026); zum Vergleich
habe ich Tesseras Updater gezielt gelesen.

## Zusammenfassung

Der Updater setzt das Konzept vollständig und sorgfältig um. Die Fachlogik liegt ohne Fenster
testbar in `scry-update`, die App ist nur Klebstoff. Gefunden habe ich nur Kleinigkeiten und
einen ungeprüften Punkt des Neustarts.

- **Weg des Tokens:** Er ist sauber.
  - `CredentialToken` liest `latinum/github/releases` bei jeder Prüfung und jedem Download neu
    (`token.rs:89-102`, `updater.rs:645`, `:788`). UTF-16LE und UTF-8 erkennt
    `scry_secrets::credman::decode_blob`.
  - Das Token steckt nur in den Anfragen an die Release-Liste und an die Asset-Adresse.
    `GithubHttp` setzt `Authorization` zusätzlich nur, wenn der Host `api.github.com` ist
    (`http.rs:92-113`). Es geht über `secret_header` hinaus: als sensibel markiert und für die
    Schwärzung von Fehlern registriert.
  - Die Anfrage an den Speicher hat `token: None` (`updater.rs:752-758`). Der Client folgt
    keiner Weiterleitung (`follow_redirects: false`) und wiederholt nichts
    (`RetryPolicy::NONE`).
  - Im Status steht nur `token: Option<bool>`. `SecretString` schwärzt `Debug`.
  - Fehler von reqwest enthalten keine Adresse: `classify` nutzt `without_url`, und Fehler beim
    Lesen des Bodys tragen in reqwest 0.13.5 keine URL (im Quelltext nachgesehen). Damit landet
    auch die signierte Speicher-Adresse nicht in Log oder Oberfläche.
  - Mein Test prüft Status, Fehler und `update.json` auch nach einem Download mit Token.
- **Weiterleitungen:** Der Updater folgt genau einer Weiterleitung selbst (`updater.rs:734-768`).
  `storage_url` lässt nur `https` auf den drei Speicher-Hosts zu, ohne Benutzer, Passwort und
  Port (`release.rs:176-186`). Gemessen mit Attrappen:
  - Eine Weiterleitung zurück auf `api.github.com` (wohin das Token ginge) wird abgelehnt.
  - Eine zweite Weiterleitung vom Speicher wird nicht verfolgt und endet mit „download-failed“.
  - Das Token ging nur an Adressen von `api.github.com`.
- **Bindung der Assets an das Release:** `select_release` nimmt ein Asset nur unter diesen
  Bedingungen (`release.rs:314-322`):
  - genau mit dem erwarteten Namen;
  - mit der Browser-Adresse `…/releases/download/<tag>/<datei>`;
  - mit einer Asset-Adresse der API dieses Repositorys und numerischer Kennung;
  - mit dem Zustand `uploaded`.

  Was aus `update.json` kommt, prüft `is_genuine` beim Start und vor jeder Installation erneut
  (`updater.rs:474-481`, `:684`). Das Restrisiko steht in `SECURITY.md`: Die Kennung eines
  Assets lässt sich lokal nicht an das Tag binden. Mein Test zeigt, dass die namensgebundene Zeile
  der Prüfsummen das auffängt. Zeigt `update.json` auf Installer und Prüfsummen eines älteren
  Releases, endet das mit „checksum-missing“. Echte Prüfsummen mit fremdem Installer enden mit
  „checksum-mismatch“ oder „size-mismatch“. Installiert wird in keinem Fall. Zwei Lücken zwischen
  `select_release`, `is_genuine` und `offered` sind klein (N1).
- **Tauri-Befehle:** Die vier Befehle stehen nur in der Capability des Einstellungsfensters. Ein
  Test hält den Launcher davon fern (`app/tests/update_capabilities.rs`).
  - `update_install` nimmt nur die angebotene Version an, geprüft in `Handle` und im Task.
  - `update_open_page` öffnet nur Seiten unter `…/scry-toolbar/releases`, ohne Leerraum und
    Anführungszeichen (`updates.rs:112-115`).
- **MSI-Erkennung und Upgrade-Code:**
  - `installable` fragt Windows Installer mit `MsiEnumRelatedProductsW` nach Produkten mit dem
    Upgrade-Code. Deren `InstallLocation` vergleicht es mit dem Ordner der laufenden `scry.exe`
    (`win.rs:23-67`).
  - Tauris Vorlage setzt `ARPINSTALLLOCATION` (an einer lokalen Kopie der Vorlage geprüft), also
    ist `InstallLocation` gefüllt.
  - Der festgeschriebene Code `163883bd-13d3-50ac-8f41-0e76e7cb6c9c` ist genau die UUID v5 (DNS)
    von `Scry.exe.app.x64`, berechnet. So leitet Tauri ihn laut Doc-Kommentar in
    `tauri-utils` 2.10.2 aus `productName` ab. Bestehende Installationen werden also ersetzt, und
    ein Test hält `tauri.conf.json` und `win.rs` gleich.
- **Fehler und Wartezeiten:** Gemessen an der echten Schleife (`spawn` mit angehaltener
  Tokio-Zeit):
  - Die erste Prüfung kommt nach 60 s, die nächsten nach 6 h und 12 h, jede mit dem ETag der
    vorigen.
  - Bei Fehlern kommen die Anfragen nach 60, 180, 420 und 900 s (2 min, dann verdoppelt).
  - „Jetzt prüfen“ geht auch bei ausgeschalteter Prüfung. Während eines Downloads oder einer
    Installation lehnt `Handle` neue Aufträge mit „busy“ ab, ein Doppelklick installiert einmal.
- **Installation:** Vor `msiexec` wird der Installer erneut gehasht und ohne Schreib- und
  Löschfreigabe offen gehalten (`win.rs:96-136`, `:166-187`).
  - Aufruf: `%SystemRoot%\System32\msiexec.exe /i … /passive /norestart /l*v …`.
  - Exit-Codes: 0 und 3010 gelten als Erfolg, 1602 als Abbruch (das Update bleibt angeboten),
    sonst ein Fehler mit Verweis auf das Protokoll.
  - Ein erhöhtes Scry installiert nicht selbst.
  - Den Satz der Doku „it ends on `WM_ENDSESSION`“ bestätigt tao 0.37.1: Es ruft bei
    `WM_ENDSESSION` `exit(0)` auf (`event_loop.rs:2332-2343`).
  - Offen und nicht in der Liste der ungeprüften Punkte: ob das Scry, das `AUTOLAUNCHAPP` neu
    startet, mit normalen Rechten läuft (N2).
- **Release-Workflow:** `release.ps1` schreibt `dist\Scry-<app-version>-windows-x64.msi` und
  `SHA256SUMS.txt` (UTF-8 ohne BOM, genau dieser Name).
  - Der Veröffentlichungs-Job prüft beide und lädt nur diese hoch.
  - Weil der bestehende Schritt Tag und Versionen gleichsetzt, passt der Name zu
    `installer_name`.
  - `--prerelease` für Tags mit `-` stimmt mit der Kanal-Logik überein.
- **Oberfläche:** Die Seite *Updates* entspricht dem Konzept:
  - drei Karten Aus / Releases / Vorabversionen;
  - die Statuskarte mit installierter und gefundener Version (hervorgehoben) oder „Aktuell
    (geprüft …)“, der Tätigkeit mit Fortschrittsbalken, dem letzten Fehler in Warnfarbe mit Link
    zur Release-Seite und der Zeile zum Zugang mit dem `cmdkey`-Befehl ohne Wert;
  - die Knöpfe „Jetzt prüfen“, „x.y.z installieren …“ und „Release-Seite“;
  - das Intervall;
  - die Bestätigung mit beiden Versionen und den Notizen.

  Die Fehlertexte für 404 mit und ohne Token, 401 und 403/429 haben den Wortlaut des Konzepts.

Nicht verfügbar waren echtes Windows und echtes GitHub. Die Windows-Teile (`win.rs`, Toast,
Tray, App) habe ich nur mit `cargo clippy --target x86_64-pc-windows-gnu` übersetzt und gelesen,
nicht ausgeführt. Ungeprüft sind deshalb:

- die MSI-Erkennung;
- Restart Manager und `AUTOLAUNCHAPP`;
- der Toast und sein Klick;
- ein echter Download über GitHubs Speicher.

## Prüfläufe

Linux-Container, `cargo 1.97.0`, Node 22. Kein Windows, kein Zugang zu GitHub.

| Prüfung | Ergebnis |
|---|---|
| `cargo fmt --all -- --check` | grün |
| `cargo clippy --workspace --exclude scry-app --exclude scry-win --all-targets -- -D warnings` | grün |
| `cargo clippy --target x86_64-pc-windows-gnu -p scry-app -p scry-update -p scry-win --all-targets -- -D warnings` | grün (übersetzt auch `win.rs`, `toast.rs`, `app/src/updates.rs` und `app/tests/update_capabilities.rs`) |
| `cargo test -p scry-update` | grün: 39 Tests (Auswahl, Prüfsummen, Speicher-Hosts, Zeitplan, Token, HTTP gegen wiremock, Zustandsmaschine) |
| `cargo test -p scry-config --no-fail-fast` | 92 bestanden, 4 fehlgeschlagen. Die vier scheitern auf `18f6fcc` genauso (`media::…` zweimal, `ai_defaults_and_repairs`, `vault_paths_…`; Windows-Pfade). Die neuen Tests `update_defaults_and_repairs`, `the_interval_is_clamped` und `schema_is_up_to_date` sind grün; dazu ein Integrationstest mit 3 bestandenen Tests und die Doc-Tests. |
| `ui/`: `npm ci`, `npm run check` | grün (4524 Dateien, 0 Fehler, 0 Warnungen) |
| `ui/`: `npm test` | grün: 42 Dateien, 343 Tests |
| Reviewer-Tests `review-tests/phase-7-attempt-4.rs` (als vorübergehende Kopie `crates/update/tests/review_phase7_v4.rs`, danach entfernt) | 7 Tests: 5 Gegenproben bestehen, 2 `befund_`-Tests scheitern wie erwartet (N1). `rustfmt` und `cargo clippy -p scry-update --test review_phase7_v4 -- -D warnings` sauber. |
| Reviewer-Tests `review-tests/phase-7-attempt-4.test.ts` (als vorübergehende Kopie `ui/src/review/phase-7-attempt-4.test.ts`, danach entfernt) | 5 Gegenproben, alle grün; `svelte-check` mit der Datei sauber. |

## Status früherer Befunde

Diese Änderung berührt von den offenen Punkten der Phase 7 nur den Release-Workflow.

| Befund | Status | Nachweis |
|---|---|---|
| P7v2-N2 – Signiergeheimnisse während des ganzen `release.ps1` | offen, unberührt | `release.yml:76-90`: Der Schritt „Installer“ setzt `SCRY_SIGN_PASSWORD` und `SCRY_SIGN_PFX` weiter für das ganze Skript. Geändert wurde nur der Veröffentlichungs-Job (`:111-124`) und in `release.ps1` der Dateiname. |
| P7v3-N1 bis N3, `scryctl settings <unbekannt>`, Tests für `verify_client`/`verify_server` | offen, unberührt | IPC und `scryctl` sind nicht Gegenstand dieser Änderung. N2 unten hängt aber mit `docs/scryctl.md:54-56` zusammen: Ein erhöhtes Scry ist für `scryctl` nicht erreichbar. |

## Bewertung nach Kriterien

| Kriterium | Gewicht | Teilnote | Begründung |
|---|---|---|---|
| Korrektheit & Robustheit | 30 % | 8.8 | Zeitplan, Wartezeiten, ETag, Kanalwechsel, einmalige Meldung, Prüfung von Größe und Prüfsumme, Sperre der Datei, Exit-Codes und Aufträge nacheinander stimmen; gemessen auch an der echten Schleife. Abzüge: `select_release` und `is_genuine` sind nicht deckungsgleich (N1). 3010 meldet der Seite nichts (N3). Die Windows-Wege (MSI-Erkennung, Restart Manager, Neustart) sind ungeprüft (N2). |
| Feature-Vollständigkeit | 20 % | 9.1 | Jeder Punkt des Konzepts ist umgesetzt: Prüfen, Auswahl, Hinweis, Bestätigen, Laden und Prüfen über die Asset-API, Installieren, Kopien ohne Installer, Zugang mit Token und Fehlertexten, Seite *Updates* und Release-Assets. Klein: Eine Kopie ohne Installer bekommt keinen Toast, nur Tray-Eintrag und Tooltip; das ist dokumentiert. |
| Sicherheit | 15 % | 8.8 | Das Token geht doppelt abgesichert nur an `api.github.com`, nie nach einer Weiterleitung, nie in Log, Status oder Datei. Weiterleitungen gehen nur über https auf drei Hosts, ohne Benutzer und Port. `msiexec` läuft über den vollen Pfad, der Installer wird erneut gehasht und gesperrt. Ein erhöhtes Scry installiert nicht. Die Tauri-Befehle gelten nur im Einstellungsfenster, mit URL-Prüfung. Die bekannte Grenze ist dokumentiert und durch die Bindung der Prüfsumme an den Namen aufgefangen (gemessen). Abzüge: eine Vorabversion aus `update.json` im Kanal `stable` (N1); die Rechte des neu gestarteten Scry sind ungeklärt (N2); P7v2-N2 unverändert. |
| Testqualität & Abdeckung | 15 % | 8.6 | 39 Tests in `scry-update` mit Attrappen und wiremock decken die Zustandsmaschine breit ab, darunter Token, Weiterleitungen, eine manipulierte `update.json`, Exit-Codes und Doppelklick. Dazu App-Tests (Capability, Upgrade-Code, Tray, Texte) und 16 Oberflächentests. Es fehlen: die echte Schleife (Startverzögerung, Intervall, Wartezeiten in `run`; jetzt durch meine Tests abgedeckt), die Deckung von `select_release` und `is_genuine`, und die Windows-Tests laufen nur unter Windows. |
| Codequalität & Architektur | 10 % | 8.9 | Klare Schichten: reine Funktionen (`release`, `schedule`), eine Zustandsmaschine über kleine Traits, Windows in `win.rs`, die App nur als Klebstoff. Stabile Fehlercodes mit Werten für die Übersetzung. Gute Doc-Kommentare. Klein: `hex` und die Prüfung der Release-Seite stehen doppelt (N3). |
| Dokumentation | 10 % | 8.8 | `installation.md`, `configuration.md`, `settings.md`, `releasing.md`, `SECURITY.md`, `architecture.md` und `CHANGELOG.md` sind vollständig und stimmen mit dem Code überein. Die ungeprüften Punkte auf Windows sind genannt. Abzüge: „about a minute after the start“ stimmt nur ohne jüngere Prüfung (N3). Die Liste der ungeprüften Punkte nennt nicht die Rechte nach dem Neustart (N2). |

**Rechnung:** 0.30 · 8.8 + 0.20 · 9.1 + 0.15 · 8.8 + 0.15 · 8.6 + 0.10 · 8.9 + 0.10 · 8.8
= 2.640 + 1.820 + 1.320 + 1.290 + 0.890 + 0.880 = **8.840 → 8.8**

## Befunde

### Hoch

Keine.

### Mittel

Keine.

### Niedrig

#### P7v4-N1 – `select_release`, `is_genuine` und `offered` prüfen nicht dasselbe

- Datei:Zeile:
  - `crates/update/src/release.rs:300-305`: `select_release` entfernt das `v` und ruft dann
    `Version::parse` auf. Das entfernt noch ein `v` und alles ab `+`.
  - `crates/update/src/release.rs:221-230`: `is_genuine` verlangt genau `tag == v<version>`,
    prüft `prerelease` aber nicht.
  - `crates/update/src/updater.rs:366-369`: `offered` verlässt sich auf das gespeicherte
    `prerelease`.
  - `crates/update/src/updater.rs:684`: `try_install` filtert mit `is_genuine`.
- Beschreibung:
  - **Tag mit Build-Metadaten oder doppeltem `v`** (`v0.2.1+build.7`, `vv0.2.1`): Die Prüfung
    meldet 0.2.1 mit Toast und Tray-Eintrag. „Installieren“ endet mit „Es gibt kein Update“.
    Nach einem Neustart verschwindet das Angebot still, mit einer Warnung im Log (gemessen).
    Mit dem Workflow ist das nicht erreichbar: Er setzt Tag und Versionen gleich, und die Datei
    hieße dann anders. Es träfe nur ein von Hand angelegtes Release.
  - **Vorabversion aus `update.json`:** `select_release` setzt
    `prerelease = Flag || Versionszusatz`. Ein Eintrag `0.3.0-rc.1` mit `prerelease: false` gilt
    aber als echt und wird im Kanal `stable` angeboten (gemessen). Schreiben kann die Datei nur
    ein Prozess des Nutzers. Installieren ließe sich damit nur ein echtes Release des Repositorys.
    Tessera hat dieselbe Lücke.
- Vorschlag:
  - In `select_release` `r.tag_name == format!("v{version}")` verlangen.
  - In `offered` (oder `is_genuine`) `release.prerelease || Version::is_prerelease()`
    verwenden.
  - Die zwei `befund_`-Tests übernehmen.

#### P7v4-N2 – Ungeprüft: Läuft das neu gestartete Scry mit normalen Rechten?

- Datei:Zeile:
  - `crates/update/src/win.rs:140-151`: `AUTOLAUNCHAPP=1`, `LAUNCHAPPARGS=--autostart`.
  - `docs/installation.md:73-75`: die Liste der ungeprüften Punkte.
  - `docs/scryctl.md:54-56`: Ein erhöhtes Scry ist für `scryctl` nicht erreichbar.
- Beschreibung: Den Neustart übernimmt Tauris Custom Action `LaunchApplication`. Sie steht in der
  `InstallExecuteSequence` nach `InstallFinalize` (`Impersonate="yes"`, Bedingung
  `AUTOLAUNCHAPP AND NOT Installed`) und läuft in einer erhöhten Installation pro Rechner.
  Programme, die aus der Ausführungssequenz einer erhöhten Installation starten, laufen nach
  verbreiteter Erfahrung mit WiX erhöht. Deshalb startet WiX Anwendungen sonst aus dem
  `ExitDialog`. Ich konnte das ohne Windows nicht messen.

  Träfe es zu, liefe Scry nach jedem Update bis zur nächsten Anmeldung mit Administratorrechten:
  - `scryctl` und das Tessera-Widget erreichen es nicht.
  - Das nächste Update lehnt Scry mit „elevated“ ab.
  - Programme aus dem Launcher starten ohne Rückfrage erhöht.

  Die Doku nennt nur, *dass* `AUTOLAUNCHAPP` startet, nicht, *wie*.
- Auswirkung: Ungewiss. Bestätigt wäre es ein hoher Befund (stille Erhöhung), widerlegt entfällt
  er.
- Vorschlag:
  - Vor der ersten Freigabe auf Windows messen (Integritätsstufe des neu gestarteten
    `scry.exe`, z. B. mit dem Task-Manager, Spalte „Erhöht“) und das Ergebnis in die Liste der
    ungeprüften Punkte aufnehmen.
  - Falls erhöht, auf einem dieser Wege beheben:
    - über `RegisterApplicationRestart` neu starten lassen, wie Tessera;
    - Scry, wenn es mit `--autostart` und erhöhtem Token startet, sich über die Shell des
      Nutzers nicht erhöht neu starten lassen (wie Tesseras `spawn_companion`).

#### P7v4-N3 – Kleinigkeiten

- **Erste Prüfung:** Diese Stellen sagen „etwa eine Minute nach dem Start“:
  `docs/installation.md:35`, `docs/configuration.md:236`, `ui/src/settings/labels.ts:210`
  (Hilfe zu `Update.enabled`) und `crates/update/src/updater.rs:4-6`. Tatsächlich ist die erste
  Prüfung nach dem Start `max(Start + 60 s, letzte Prüfung + Intervall)`: Nach einem Neustart
  eine Stunde nach der letzten Prüfung kommt sie erst nach fünf Stunden. Das Verhalten ist
  sinnvoll und gleicht Tessera; nur der Wortlaut stimmt nicht.
- **3010:** Ein Neustart von Windows ist nötig. Das steht nur im Log
  (`crates/update/src/updater.rs:875-878`). Die Seite zeigt nichts, das Update bleibt angeboten
  wie vorher und lädt zu einer zweiten Installation ein. Ein Hinweis „Windows neu starten“ würde
  helfen.
- **Beschriftung:** Eine Kopie, die nicht installieren kann (ohne Installer oder erhöht), sieht
  trotzdem „x.y.z installieren …“ auf der Seite
  (`ui/src/settings/pages/Updates.svelte:220-226`) und „Update x.y.z installieren …“ im Tray
  (`app/src/tray.rs:95-104`). Beides öffnet nur die Release-Seite; der Dialog erklärt es.
- **Dialog:** Die Bestätigung setzt den Fokus nicht in sich, Tab erreicht die Seite dahinter
  (`ui/src/settings/pages/Updates.svelte:242-270`).
- **Doppelter Code:** `hex` steht in `crates/update/src/updater.rs:361` und in
  `crates/update/src/win.rs:120-124`. Die Prüfung der Release-Seite steht in
  `app/src/updates.rs:112-115` und `crates/update/src/release.rs:228-229` sowie `:326-327`.
- **Liste der Codes:** Der Oberflächentest „knows every code“ führt seine eigene Liste
  (`ui/src/settings/updates.test.ts:26-33`). Ein neuer Code im Backend fiele nicht auf.

## Was für 8.5 fehlt

Nichts; der Nachtrag ist mit 8.8 bestanden. Vor der Freigabe empfohlen:

1. P7v4-N2: auf Windows messen, mit welchen Rechten Scry nach dem Update zurückkommt; die
   übrigen Punkte der Liste in `docs/installation.md:73-75` dabei mit prüfen.
2. P7v4-N1: Tag genau `v<version>` verlangen, Vorabversion am Versionszusatz erkennen;
   `befund_`-Tests übernehmen.
3. Die übrigen Reviewer-Tests übernehmen: Die echte Schleife hat sonst keinen Test.
4. Unverändert: P7v2-N2.

## Reviewer-Tests

- `review-tests/phase-7-attempt-4.rs`, gehört nach `crates/update/tests/review_phase7_v4.rs`.
  Nur die Abhängigkeiten von `scry-update`, kein Netz, kein Windows. 7 Tests.
  - Es bestehen:
    - `erste_pruefung_nach_60_s_dann_im_intervall`: `spawn` mit angehaltener Tokio-Zeit;
      Anfragen nach 60 s, 6 h 1 min und 12 h 1 min, die späteren mit ETag.
    - `fehler_werden_mit_wachsender_wartezeit_wiederholt`: Anfragen nach 60, 180, 420 und 900 s.
    - `getauschte_asset_adressen_in_update_json_scheitern_an_der_pruefsumme`: Die bekannte
      Grenze endet mit „checksum-missing“, „checksum-mismatch“ oder „size-mismatch“; nichts
      installiert.
    - `keine_weiterleitung_zurueck_zur_api_und_kein_token_in_status_oder_datei`: Eine
      Weiterleitung auf `api.github.com` und eine zweite Weiterleitung werden nicht verfolgt.
      Das Token geht nur an die API und steht weder im Status noch in `update.json`.
    - `pruefsummen_nur_fuer_genau_den_dateinamen`: `.sig`, `./`, `dist/`, Groß- und
      Kleinschreibung und ein zu kurzer Hash passen nicht; `*` und Tab mit CRLF passen.
  - Scheitern erwartungsgemäß (N1):
    - `befund_ein_gemeldetes_release_ist_nicht_installierbar`: `v0.2.1+build.7` wird
      angeboten, `is_genuine` ist `false`, die Installation endet mit „no-update“.
    - `befund_eine_vorabversion_aus_update_json_im_kanal_stable`: `0.3.0-rc.1` mit
      `prerelease: false` wird im Kanal `stable` angeboten.
- `review-tests/phase-7-attempt-4.test.ts`, gehört nach `ui/src/review/phase-7-attempt-4.test.ts`.
  5 Gegenproben, alle grün:
  - Ohne bekannten Zugang steht kein `cmdkey`-Befehl da.
  - Ein Download ohne Größe zeigt einen offenen Balken (ohne `aria-valuenow`), die Knöpfe sind
    gesperrt.
  - Escape schließt die Bestätigung ohne Installation.
  - Eine erhöhte, installierte Kopie bekommt nur die Release-Seite.
  - Jeder Fehlercode wird mit den Werten, die das Backend mitschickt, vollständig übersetzt.
- Beide liefen als vorübergehende Kopie am Zielort und wurden danach entfernt. Produktcode wurde
  nicht geändert.

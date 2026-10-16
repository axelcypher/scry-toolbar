# Review Phase 2 – Nachtrag (Versuch 8)

**Note: 8.8 / 10** — BESTANDEN (Schwelle 8.5)

Geprüfter Stand: Branch `main`, Commit `c17f14d`. Gegenstand sind die Änderungen nach Versuch 7,
die die App-Hülle und das Einstellungsfenster betreffen:

- `c0ac206` („no panic at the first search, the settings window no longer deadlocks the main
  thread“): `app/src/commands.rs`, `app/src/commands_app.rs`, `CHANGELOG.md`.
- `c17f14d` („credential fields explain their source and check the name, refused saves say
  which field and why“):
  - Oberfläche: `ui/src/settings/Field.svelte`, `secretRef.ts` (neu), `where.ts` (neu),
    `Settings.svelte`, `texts.ts`, `messages.ts` mit ihren Tests;
  - Backend: `crates/config/src/secret_ref.rs`, `load.rs`, die Hinweise in
    `crates/secrets`;
  - Doku: `docs/settings.md`, `CHANGELOG.md`.

Dazu habe ich die ganze App-Hülle nach denselben zwei Fehlern abgesucht:

- synchrone Befehle und Handler des Hauptfadens, die Code mit Tokio-Kontext aufrufen;
- synchrone Befehle und Handler des Hauptfadens, die Fenster bauen oder auf den Hauptfaden
  warten.

## Zusammenfassung

**Beide Fehler aus `c0ac206` sind richtig behoben:**

- **Erste Suche:** Ein synchroner Tauri-Befehl läuft auf dem Hauptfaden, außerhalb der Laufzeit.
  `Engine::search` startet seine Aufgabe mit `tokio::spawn` und braucht dafür den Kontext
  (`crates/core/src/engine.rs:369,385`). `search` betritt ihn jetzt für genau diesen Aufruf
  (`commands.rs:70-75`). Das reicht: Die übrigen Aufgaben starten über
  `tauri::async_runtime::spawn` oder über ein gespeichertes `Handle` (`AiHub`, Status-Hub).
  - Gesucht habe ich in allen Crates nach `tokio::spawn`, `spawn_blocking`, `Handle::current`
    und `block_on` außerhalb von Tests.
  - `Engine::search` ist die einzige synchrone Funktion darunter. Alle anderen Stellen liegen
    in `async fn` (`files.rs:511`, `obsidian/provider.rs:614`, `switcher.rs:144`,
    `system.rs:928`, `engine.rs:875,886`).
  - Weitere Aufrufer ohne Laufzeit hat `Engine::search` nicht.
- **Einstellungsfenster:** `open_settings` läuft jetzt in `spawn_blocking`
  (`commands_app.rs:126-135`). Tauri reicht den Bau des Fensters an den Hauptfaden und wartet
  auf ihn. Wartet dabei der Hauptfaden selbst, aus einem eigenen Handler, ist das die
  Verklemmung. Alle Wege zum Fenster laufen jetzt über `run_app_command`:
  - der Befehl `settings_open`,
  - das Tray-Menü (`tray.rs:83-87`),
  - der zweite Start (`lib.rs:205-209`),
  - `--settings` in `setup` (`lib.rs:304-308`),
  - der Launcher-Befehl über `CommandsProvider`.

  Die Sperre `OPENING` (`commands_app.rs:173-174`) lässt zwei schnelle Aufrufe ein Fenster
  öffnen. Sie wird nur außerhalb des Hauptfadens genommen, kann also nicht gegen ihn
  verklemmen.
- **Keine weitere Stelle mit denselben Fehlern:**
  - Die übrigen synchronen Befehle (`launcher_hide`, `launcher_resize`, `settings_close`,
    `ai_*`) reichen Fensterarbeit mit `run_on_main_thread` weiter und warten nicht darauf. Die
    KI-Befehle starten über das `Handle` des Hubs.
  - Der Hotkey-Faden, der Dateiwächter (`reload.rs:209-216`) und der Theme-Wächter rufen
    nichts, das einen Tokio-Kontext braucht. Sie reichen Fensterarbeit an den Hauptfaden
    weiter.
  - `refresh_appearance` und `tray::relabel` laufen auf dem Hauptfaden und bauen kein
    Fenster.

**Die vier Meldungen aus `c17f14d` sind wirklich gelöst:**

1. **Vault als Quelle seines eigenen Tokens:** `secretSchemes('Vault')` bietet nur die
   Anmeldeinformationsverwaltung und die Umgebungsvariable an, für `token` und `secret_id`
   (beide vom Typ `Vault`). Das Backend lehnt `vault:` weiter ab (`vault-token-from-vault`,
   Reviewer-Test).
2. **„Umgebungsvariable“ machte das Speichern unmöglich:** Früher blieb beim Wechsel der Name
   stehen (`env:scry/proxmox`), den das Backend ablehnt. Jetzt fällt ein Name weg, der nicht
   passt, die gewählte Quelle bleibt. Ein falscher Name wird am Feld erklärt. Belegt Ende zu Ende
   im Fenster: Quelle wechseln, Namen eintragen, speichern → `env:SCRY_VAULT_TOKEN`.
   Über `save` gilt im Backend: `env:scry/ha` wird mit `secret-env-name` am Pfad
   `integrations.homeassistant[0].token` abgelehnt, `env:SCRY_HA_TOKEN` gespeichert.
3. **Der Fehler beim Speichern sagte nicht, warum:** Bei einem Problem nennt die Statuszeile
   Feld und Grund. Die Liste darunter nennt die Felder mit den Namen des Fensters. Alle
   Meldungen von `SecretRefError::Invalid` haben einen Code und deutschen Text, ein Test sichert
   die Vollständigkeit.
4. **„Credential Manager“ war unklar:** Die Quelle heißt jetzt
   „Windows-Anmeldeinformationsverwaltung“ bzw. „Windows Credential Manager“. Unter jedem Feld
   steht ein Satz dazu, woher der Wert kommt. `docs/settings.md` erklärt alle drei Quellen in
   einer Tabelle.

Reste:

- Die Regeln der Oberfläche weichen an zwei Rändern vom Backend ab (N3).
- `describePath` kennt vier Bereiche nicht (N4).
- Der Hinweis zu einem fehlenden Eintrag hat eine Lücke aus 26 Leerzeichen (N2).
- Für die Behebungen aus `c0ac206` gibt es keinen Test (N1).

**Probestart nicht möglich.** Beim Review lief `scry.exe` des Nutzers (PID 20160,
`%TEMP%\scry-target-release\release\scry.exe --autostart`, gestartet 08:02:21). Die App ist
eine Einzelinstanz: Ein zweiter Start mit `--settings`, auch mit eigenem `APPDATA`,
`LOCALAPPDATA` und `SCRY_CONFIG_DIR`, hätte das Fenster in der Instanz des Nutzers geöffnet.
Deshalb habe ich weder gebaut noch gestartet und keinen Prozess beendet. Die Prüfung mit
EnumWindows, IsWindowVisible und IsHungAppWindow steht damit noch aus. Ihr Fehlen wiegt hier
schwer, weil beide Fehler aus `c0ac206` nur im echten Fenster sichtbar waren.

Der Wert `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\Scry` besteht:
`"C:\Users\tobia\AppData\Local\Temp\scry-target-release\release\scry.exe" --autostart`. Er zeigt
in einen Build-Ordner unter `%TEMP%`. Wird der geleert, startet Scry nicht mehr mit Windows.
Ich habe die Registry nicht verändert.

## Prüfläufe

Gemeinsam mit dem Nachtrag zu Phase 6 ([phase-6-attempt-3.md](phase-6-attempt-3.md)), Stand
`c17f14d`, `CARGO_TARGET_DIR=%TEMP%\scry-target-review2`:

| Prüfung | Ergebnis |
|---|---|
| `cargo fmt --all -- --check` | grün |
| `cargo clippy --workspace --all-targets -- -D warnings` | grün |
| `cargo test --workspace --no-fail-fast` | grün: 843 bestanden, 12 ignoriert, 0 fehlgeschlagen |
| `ui/`: `npm run check` | grün (4503 Dateien, 0 Fehler, 0 Warnungen) |
| `ui/`: `npm test` | grün: 31 Dateien, 233 Tests |
| Reviewer-Tests Rust (Kopie `app/tests/review_phase2_v8.rs`) | 6 Tests: 4 grün, 2 `befund_` schlagen erwartungsgemäß fehl. `cargo clippy -p scry-app --tests -- -D warnings` und `rustfmt --check` grün. |
| Reviewer-Tests Oberfläche (Kopie `ui/src/review/phase-2-attempt-8.test.ts`) | 9 Tests: 6 grün, 3 `befund_` schlagen erwartungsgemäß fehl. `npm run check` mit der Kopie: 4504 Dateien, 0 Fehler. |
| Probestart der Release-Fassung | nicht möglich, siehe oben |

Die Kopien sind wieder entfernt.

## Nachprüfung früherer Befunde

| Befund | Status | Nachweis |
|---|---|---|
| P2v7-N1 leerer Text in einem neuen Abschnitt | offen (unverändert, weiter nicht erreichbar) | `ui/src/settings/diff.ts` nicht geändert. |
| P2v7-N2 Knopf „Ausschalten“ ohne Test, Doku | offen | Nicht Gegenstand von `c0ac206`/`c17f14d`. |

## Bewertung nach Kriterien

| Kriterium | Gewicht | Teilnote | Begründung |
|---|---|---|---|
| Korrektheit & Robustheit | 30 % | 8.9 | Beide Abstürze sind an der Ursache behoben, und es gibt keine weitere Stelle derselben Art (siehe oben). Die vier Meldungen sind gelöst, Ende zu Ende geprüft bis zu den Operationen beim Speichern. Kleine Abzüge: zwei Randregeln weichen vom Backend ab (N3). Der Vertrag „Must be called within a Tokio runtime“ von `Engine::search` bleibt eine Falle (N1). |
| Feature-Vollständigkeit | 20 % | 9.0 | Die Quelle wird zu jedem Feld erklärt. Falsche Namen zeigt das Feld sofort, ein abgelehntes Speichern nennt Feld und Grund, und Pfade erscheinen in den Worten des Fensters. Abzug: Websuche, Dateien, Anwendungen und Obsidian erscheinen als `web`, `files`, `apps`, `obsidian`. Quellen erscheinen mit ihrer Kennung (`Quellen › files`; N4). |
| Sicherheit | 15 % | 8.9 | Unverändert gut. Die Oberfläche bietet Vault nicht mehr für den eigenen Zugang an, das Backend lehnt es weiter ab. Gespeichert werden nur Verweise. |
| Testqualität & Abdeckung | 15 % | 8.2 | `c17f14d` ist gut getestet: <ul><li>Regeln und Zerlegung (`secretRef.test.ts`)</li><li>Pfade</li><li>die Vault-Seite mit Wechsel und Meldung</li><li>die Statuszeile</li><li>Codes im Backend für alle `Invalid`-Meldungen</li></ul> Abzüge: Für `c0ac206` gibt es keinen Test. Beide Fehler fielen nur im echten Fenster auf, und dieser Nachtrag konnte die App nicht starten (N1). Die Gleichheit der Regeln prüfen die Tests nur an ausgewählten Fällen (N3). |
| Codequalität & Architektur | 10 % | 8.8 | `secretRef.ts` und `where.ts` sind rein und klein. Die Codes stehen in einer Tabelle neben den Meldungen, und Kommentare erklären, warum das Fenster außerhalb des Hauptfadens gebaut wird. Abzüge: Die Codes werden über den Text der Meldung gefunden (`invalid_code`); eine Variante je Fall wäre fester. `Engine::search` hängt am Kontext des Aufrufers statt an einem eigenen `Handle` wie `AiHub` (N1). |
| Dokumentation | 10 % | 8.8 | `docs/settings.md` mit Tabelle der Quellen, beide Änderungen im `CHANGELOG.md`, keine Verweise mehr auf das fehlende `scryctl`. Abzüge: Der Hinweis im Backend hat eine Lücke aus 26 Leerzeichen. Einige deutsche Texte sagen weiter „Credential Manager“, und der Satz unter dem Feld spricht auch bei Tokens vom „Passwort“ (N2). |

**Rechnung:** 0.30 · 8.9 + 0.20 · 9.0 + 0.15 · 8.9 + 0.15 · 8.2 + 0.10 · 8.8 + 0.10 · 8.8
= 2.670 + 1.800 + 1.335 + 1.230 + 0.880 + 0.880 = **8.795 → 8.8**

## Neue Befunde

### Hoch

Keine.

### Mittel

Keine.

### Niedrig

#### P2v8-N1 – Die Behebungen aus `c0ac206` haben keinen Test; `Engine::search` braucht den Kontext des Aufrufers

- Datei:Zeile: `crates/core/src/engine.rs:368-387` („Must be called within a Tokio runtime“),
  `app/src/commands.rs:70-75`, `app/src/commands_app.rs:126-135,172-174`.
- Beschreibung:
  - Der Absturz bei der ersten Suche kam aus einem Vertrag, den nur ein Kommentar nennt.
    `AiHub` und der Status-Hub halten dafür ein `Handle`, die Engine nicht. Ein neuer
    synchroner Aufrufer wiederholt den Fehler, und kein Test bemerkt es.
  - Für den Bau des Fensters außerhalb des Hauptfadens und die Sperre gibt es ebenfalls keinen
    Test. Er wäre auch schwer zu schreiben; umso wichtiger ist ein Probestart vor jeder
    Abnahme.
  - Belegt durch `befund_die_suche_braucht_keinen_kontext_vom_aufrufer`: Panik „there is no
    reactor running“ auf einem Faden ohne Kontext.
  - Die Gegenprobe `mit_betretener_laufzeit_startet_die_suche_auf_einem_fremden_faden`
    besteht.
- Vorschlag:
  - `Engine::new` ein `tokio::runtime::Handle` mitgeben und in `search` `handle.spawn`
    nutzen. Dann ist `enter()` in `commands.rs` überflüssig.
  - Den Probestart als Skript festhalten (`scripts/`):
    - isolierte Ordner, `autostart = false`, eigener Hotkey;
    - ein zweiter Start mit `--settings`;
    - EnumWindows/IsHungAppWindow.

    Er gehört mit Hinweis in `docs/testing.md`.

#### P2v8-N2 – Texte: Lücke im Hinweis, „Credential Manager“ an alten Stellen, „Passwort“ bei Tokens

- Datei:Zeile:
  - `crates/secrets/src/lib.rs:82`: Im Text-Literal steht ein Zeilenumbruch ohne `\`. Die
    Meldung lautet „… store it as scry/missing on the                          settings page
    Credentials)“. `vault.rs:347` ist richtig.
  - `ui/src/settings/labels.ts:127,172` (Feldhilfe Proxmox, Synology) und
    `ui/src/settings/messages.ts:107-108` sagen weiter „Credential Manager“.
  - `ui/src/settings/texts.ts:124-125`: „Das Passwort steht …“ steht auch unter Token- und
    API-Schlüssel-Feldern.
  - `ui/src/settings/where.ts:51`: Auch im englischen Fenster stehen Namen in deutschen
    Anführungszeichen („„ha““).
- Belegt durch:
  - `befund_der_hinweis_zum_fehlenden_eintrag_hat_keine_luecke` (Rust),
  - `befund_ englische Pfade setzen den Namen eines Eintrags in englische Anführungszeichen`
    (Oberfläche).
- Vorschlag:
  - Das Literal mit `\` umbrechen.
  - Die übrigen Texte angleichen, „Passwort“ durch „Wert“ oder „Geheimnis“ ersetzen.
  - Die Anführungszeichen nach Sprache wählen.

#### P2v8-N3 – Zwei Randregeln der Oberfläche weichen von `SecretRef::from_str` ab

- Datei:Zeile: `ui/src/settings/secretRef.ts:34` gegen `crates/config/src/secret_ref.rs:129`.
- Beschreibung:
  - Das Backend zählt die Länge eines Namens in UTF-8-Bytes (`rest.len() > 256`). Es lehnt
    jedes `char::is_control` ab, auch U+0080–U+009F.
  - Die Oberfläche zählt UTF-16-Einheiten und kennt nur U+0000–U+001F und U+007F.
  - Ein Name aus 200 Umlauten (400 Bytes) oder mit U+0085 gilt am Feld als gültig. Erst das
    Speichern scheitert, dann mit „höchstens 256 druckbare Zeichen“, was bei 205 Zeichen
    verwirrt.
  - Alle übrigen Regeln stimmen überein. Geprüft habe ich Variablennamen, Vault-Pfade mit
    `/` am Rand, `data/`, `#` im Pfad, `.`/`..`, Groß- und Kleinschreibung und Leerzeichen um
    die Quelle.
  - Belegt durch `befund_ die Länge zählt wie im Backend in Bytes, …` (Oberfläche). Die
    Rust-Seite sichert `backend_grenzen_der_verweise`.
- Vorschlag:
  - In der Oberfläche `new TextEncoder().encode(r).length` zählen und
    `/[\u0000-\u001f\u007f-\u009f]/` prüfen.
  - Der Text sagt „höchstens 256 Bytes (Umlaute zählen doppelt)“, oder das Backend zählt
    `chars()`. Was die Windows-Anmeldeinformationsverwaltung erlaubt, entscheidet die Wahl.

#### P2v8-N4 – `describePath` kennt Websuche, Dateien, Anwendungen und Obsidian nicht

- Datei:Zeile: `ui/src/settings/where.ts:27-36` (`SECTIONS` ohne `web`, `files`, `apps`,
  `obsidian`); die Kennungen der Quellen unter `providers`.
- Beschreibung:
  - `files.everything` wird „files › Everything.exe“, `web.engines[0].url` wird
    „web › Suchmaschinen › „Google“ › Adresse“. Die Seite „Lokale Quellen“ nennt dieselben
    Bereiche „Dateien (Everything)“ und „Websuche“ (`texts.ts:32-35`, `local.*`).
  - `providers.files.enabled` wird „Quellen › files › Aktiv“; das Fenster zeigt dort den Namen
    der Quelle.
  - Geprüft habe ich alle 13 Bereiche in beiden Sprachen. Richtig sind:
    - Allgemein, Darstellung, Suche, Aktionen und KI (mit Claude Code/Codex);
    - Vault (mit TLS);
    - Integrationen mit Namen oder „Eintrag n“ und TLS, auch Webanwendungen.

    `version` bleibt roh, das ist vertretbar.
  - Belegt durch `befund_ die lokalen Quellen heißen wie auf ihrer Seite, nicht wie in der
    Datei`.
- Vorschlag:
  - `web`, `files`, `apps` und `obsidian` auf „Lokale Quellen › Websuche“ usw. abbilden.
  - Für `providers.<id>` die Namen aus `providers()` mitgeben, die das Fenster ohnehin lädt.

## Was für 8.5 fehlt

Nichts; der Nachtrag ist mit 8.8 bestanden. Empfohlen:

1. **Den Probestart nachholen**, sobald keine Instanz des Nutzers läuft: Start, zweiter Start
   mit `--settings`, ein antwortendes Fenster, erste Suche. Er gehört als Skript ins Repository
   (N1).
2. N1 bis N4 beim nächsten Umbau des Einstellungsfensters; die `befund_`-Tests übernehmen.
3. Den Autostart-Eintrag des Nutzers auf eine feste Installation richten; heute zeigt er in einen
   Build-Ordner unter `%TEMP%`.

## Reviewer-Tests

- `review-tests/phase-2-attempt-8.rs`, gehört nach `app/tests/review_phase2_v8.rs`: 6 Tests.
  - Es bestehen:
    - `mit_betretener_laufzeit_startet_die_suche_auf_einem_fremden_faden` (wie `search` nach
      `c0ac206`).
    - `ein_ungueltiger_variablenname_wird_mit_pfad_und_code_abgelehnt`: über `save` mit Pfad
      und `secret-env-name`; ein gültiger Name wird gespeichert.
    - `der_vault_token_kann_nicht_aus_vault_kommen`.
    - `backend_grenzen_der_verweise`: Bytes, Steuerzeichen, gemeinsame Fälle.
  - 2 `befund_`-Tests schlagen erwartungsgemäß fehl: N1 (Suche ohne Kontext) und N2 (Lücke im
    Hinweis).
- `review-tests/phase-2-attempt-8.test.ts`, gehört nach `ui/src/review/phase-2-attempt-8.test.ts`:
  9 Tests.
  - Es bestehen:
    - Die Vault-Seite bietet auch für die Secret-ID von AppRole kein Vault an.
    - Ein Integrationseintrag bietet drei Quellen. Ein Wechsel behält nur einen passenden
      Namen (`credman` → `env` leert, `env` → `credman` behält, → `vault` leert).
    - Ende zu Ende im Fenster: Vault-Seite, „Umgebungsvariable“, Name, Speichern → Operation
      `env:SCRY_VAULT_TOKEN`.
    - Name der Quelle und erklärender Satz.
    - 17 gemeinsame Fälle der Regeln.
    - Pfade der Bereiche mit eigener Seite.
  - 3 `befund_`-Tests schlagen erwartungsgemäß fehl: N3 (Bytes, U+0085), N4 (lokale Quellen),
    N2 (Anführungszeichen).
- Beide Dateien lagen nur zum Ausführen am Zielort und sind wieder entfernt.

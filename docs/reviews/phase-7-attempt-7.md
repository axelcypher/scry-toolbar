# Review Phase 7 – Release-Ablauf dev → main (Nachtrag: Testbuilds, Releases auf `main`, Buildnummer), Versuch 7

**Reviewer:** Claude (Review-Agent), Reasoning high
**Commit:** `fd7e36a` („Release flow dev -> main: test builds, automatic releases, build number“), Branch `claude/project-thread-oweh9q`, PR #19 gegen `dev`
**Maßstab:** die verbindliche Vorgabe „Einheitlicher Ablauf dev → main“ vom 28.11.2026 (Abschnitte 2–5)
**Datum:** 2026-11-28

**Note: 8.9 / 10**: BESTANDEN (Schwelle 8.5)

## Zusammenfassung

Der PR setzt die Vorgabe für Scry vollständig um. Einen Befund der Stufe Hoch oder Mittel habe ich nicht gefunden.

Das Skript `scripts/release-check.mjs` habe ich in einem Wegwerf-Repository mit künstlichen Commits, Merge-Commits und Tags durchgespielt. Alle Fälle verhalten sich wie in der Vorgabe:

- Testbuild auf `dev`: N = `rev-list --count HEAD`.
- Release-Merge auf `main`: N = Zählung von `HEAD^2`, also genau die Nummer des letzten Testbuilds. Spätere Testbuilds haben größere Nummern.
- Tag vorhanden: `build=false`, `publish=false`, mit Hinweis.
- Tag von Hand: gleiche Nummer. Liegt das Tag nicht auf `main`, wird es abgelehnt.
- Release-Prüfung: abgelehnt bei falschem Quell-Branch, bei vorhandenem Tag, bei nicht größerer Version, bei ungleichen Versionen und bei fehlendem Changelog-Abschnitt.

`scryctl --version` zeigt ohne `SCRY_BUILD_NUMBER` `scryctl 0.1.0`, mit `177` `scryctl 0.1.0 (build 177)` und mit `0` wieder `scryctl 0.1.0`. Cargo baut beim Wechsel der Variable neu, weil `option_env!` verfolgt wird.

Abzüge gibt es für Kleinigkeiten in der Robustheit:

- Das Skript endet still mit 0, wenn es über einen Pfad mit symbolischer Verknüpfung gestartet wird (N1). Die Workflows trifft das kaum.
- Ein Test scheitert, wenn der Checkout-Pfad ein Leerzeichen enthält, und unter Windows (N2).
- Dazu ein paar Punkte zu Workflows und Tests (N3).

### Abgleich mit der Vorgabe

| Vorgabe | Umsetzung | Ergebnis |
|---|---|---|
| 2 Versionsstellen | `Cargo.toml` (`[workspace.package]`), `app/tauri.conf.json`, `ui/package.json`. Das Skript liest alle drei (`release-check.mjs:81-88`) und verlangt sie gleich und als SemVer (`:91-100`). | erfüllt |
| 2 Buildnummer, `HEAD^2`, ≤ 65535 | `buildCommit` und `buildNumber` (`:133-135`, `:176-179`), `checkBuildNumber` (`:138-141`). `release.ps1:59-69` nimmt `SCRY_BUILD_NUMBER` oder `git rev-list --count HEAD` und prüft 1–65535. Der alte Zähler `dist\build-number.txt` ist entfernt. | erfüllt, im Wegwerf-Repo geprüft |
| 2 Anzeige `X.Y.Z (build N)` | `scry_common::version` (`label`, `version_label`). Angezeigt auf der Seite *Über* (`About.svelte:16`), auf der Seite *Updates* in Status und Bestätigung (`Updates.svelte:175`, `:266`), bei `scryctl --version` und `scryctl ping` (`cli/src/main.rs:151-160`) und in der Logzeile beim Start (`app/src/lib.rs:120`). Der Tray zeigt keine Version und braucht deshalb keine Änderung. | erfüllt |
| 2 Updater ohne Buildnummer | `app/src/updates.rs:56` übergibt weiter `CARGO_PKG_VERSION`. `UiState.version` und `Pong.version` bleiben SemVer, die Nummer steht in eigenen Feldern (`version_label`, `build`). | erfüllt (Test nur indirekt, N3) |
| 2 Dateinamen | Testbuild: `Scry-X.Y.Z.N-windows-x64.msi` und `Scry-X.Y.Z.N-SHA256SUMS.txt` (`release.ps1:130-137`). Die Release-Assets behalten ihre Namen. MSI-Version `X.Y.Z.N`. | erfüllt |
| 3 CI-Auslöser | `push: [main, dev]`, `pull_request` (jede Basis), `workflow_dispatch` (`ci.yml:7-11`) | erfüllt |
| 3 Release-Prüfung | Job `release-check`. Er testet das Skript in jedem Lauf und prüft nur bei `pull_request` mit Basis `main` (`ci.yml:152-173`). Checkout mit `fetch-depth: 0`, also mit Tags. | erfüllt |
| 3 Testbuild | `testbuild.yml`: Push auf `dev` und von Hand. Runner über `vars.CI_RUNNER`, `fetch-depth: 0`. Artefakt 14 Tage. Auf helen flache Kopie nach `vars.TESTBUILD_DIR` (Standard `F:\Repositories\Builds`). Fehlt der Ordner, gibt es nur `::notice::`. Kein Programmstart. | erfüllt |
| 3 Release | `release.yml`: Push auf `main` oder Tag `v*`. Der Job `plan` entscheidet, `build` prüft und baut, `publish` setzt das Tag mit `--target $GITHUB_SHA`, Vorabversion bei Suffix. Ist das Tag schon da, endet der Lauf grün mit Hinweis. Tag von Hand und Probelauf von Hand bleiben. Nur `publish` hat `contents: write`. | erfüllt |
| 3 Dependabot | `target-branch: dev` für `github-actions`, `cargo` und `npm` | erfüllt |
| 4 Release-Regel | `docs/releasing.md:45-89`: übersetzt, vollständig, mit dem Hinweis zum ersten Release (> 0.1.0, wenn Testbuilds von 0.1.0 ausgegeben wurden) | erfüllt |
| 5.3 Texte zum Kanal | Einstellungen (`labels.ts:211`, `texts.ts:248`), Doc-Kommentare und Schema: „Testbuilds werden nie angeboten“. Ein weiteres Versprechen von Testbuilds gibt es nicht mehr (per `grep` geprüft). | erfüllt |
| 5.4 Doku | `docs/releasing.md` (Branches, Workflows, Testbuilds, Regel, Versionstabelle), `CLAUDE.md` „Branches und Releases“, `CHANGELOG.md` unter *Unreleased*, `architecture.md`, `scryctl.md` | erfüllt |
| 5.5 Keine Versionsänderung | Version bleibt `0.1.0` an allen drei Stellen | erfüllt |

## Bewertung nach Kriterien

| Kriterium | Gewicht | Teilnote | Begründung |
|---|---|---|---|
| Korrektheit & Robustheit | 30 % | 8.8 | Logik von `plan`, `pr` und `build-number` stimmt, im Wegwerf-Repo nachgespielt. `needs`, `if`, Rechte und Runner-Auswahl sind schlüssig. Das Einbetten der Buildnummer wird von Cargo verfolgt. Der IPC-Pong ist in beide Richtungen kompatibel (Gegenprobe). Abzug: Das Skript endet bei einem verknüpften Pfad still mit 0, und in `plan` würde das einen grünen Lauf ohne Release ergeben (N1, unter Linux mit relativem Pfad nicht ausgelöst). Gemeinsame Concurrency-Gruppe, Überschreiben im flachen Buildordner (N3). |
| Feature-Vollständigkeit | 20 % | 9.2 | Alle Punkte aus Abschnitt 5 sind erledigt, die Anzeige an allen Stellen, die eine Version zeigen. Die Release-Prüfung deckt alle vier Bedingungen ab, dazu die Prüfung „Tag liegt auf `main`“ für den Weg von Hand. |
| Sicherheit | 15 % | 9.0 | `permissions: contents: read`, nur `publish` schreibt, `persist-credentials: false` überall. Die Signiergeheimnisse sieht nur der Schritt „Installer“, die Datei wird danach gelöscht. `HEAD_REF` geht über `env` an das Skript, nicht in die Shell. Neu: Jeder Push auf `dev` signiert einen Testbuild mit dem Zertifikat. Das ist dokumentiert, hingenommen, und `dev` bekommt nur reviewte PRs. Der Start von Hand auf beliebigen Branches signiert ebenfalls. Das war schon beim Release-Probelauf so. |
| Testqualität & Abdeckung | 15 % | 8.5 | Gute Unit-Tests für das Skript (SemVer inklusive Vorabversionen, Changelog, Prüfung, `plan`, Grenze 65535) und für das Format der Anzeige (mit Nummer, lokal, ungültige Werte). Dazu UI-Tests für *Über* und *Updates* und ein CLI-Test für `ping`. Lücken: Das Wire-Format von `Pong.build` ist ungetestet (Gegenprobe von mir grün). „Updater vergleicht ohne Buildnummer“ ist nur über einen gemockten Status in der Oberfläche getestet. Der Test der Versionsstellen scheitert bei einem Leerzeichen im Pfad und unter Windows (N2). Der Test in `scry-app` ist unter Linux nicht übersetzbar. |
| Codequalität & Architektur | 10 % | 9.0 | Die Logik liegt als reine, exportierte Funktionen im Skript, die Workflows rufen sie nur auf. Die Version für Menschen ist zentral in `scry-common`. SemVer und Anzeige sind sauber getrennt (`version` und `version_label`, `version` und `build`). Kleine Unstimmigkeit: `updates.rs:56` nutzt weiter `env!` statt `scry_common::version::VERSION`. |
| Dokumentation | 10 % | 9.0 | `releasing.md` stimmt mit den Workflows und dem Skript überein: Tabelle der Workflows, Versionstabelle, Buildnummer, Ablauf mit `plan`, `build` und `publish`, alter Weg über ein Tag. `CLAUDE.md` und `CHANGELOG.md` passen. Kleinigkeit: Die Liste „Prüfungen vor jedem Commit“ in `CLAUDE.md` nennt den neuen Skripttest nicht (nur die CI führt ihn aus). |

**Rechnung:** 0.30 · 8.8 + 0.20 · 9.2 + 0.15 · 9.0 + 0.15 · 8.5 + 0.10 · 9.0 + 0.10 · 9.0
= 2.640 + 1.840 + 1.350 + 1.275 + 0.900 + 0.900 = **8.905 → 8.9**

## Status früherer Befunde

| Befund | Status | Nachweis |
|---|---|---|
| P7v2-N2 – Signiergeheimnisse während `release.ps1` und im Bundler sichtbar | offen, unverändert | Muster unverändert. Es gilt jetzt auch für `testbuild.yml:63-77`. Der Schritt ist weiterhin der einzige mit den Geheimnissen. |
| P7v5-N1, P7v5-N2, P7v5-N3 (Rest) | offen, unberührt | `unelevated.rs`, `app/src/updates.rs:39-46` und der Start in `app/src/lib.rs` sind fachlich nicht geändert. In `lib.rs` ändert sich nur die Logzeile. |
| P7v6-N1, P7v6-N2 | offen, unberührt | `crates/update` ist nicht geändert. |

## Befunde

### Hoch

Keine.

### Mittel

Keine.

### Niedrig

#### P7v7-N1 – Über einen verknüpften Pfad gestartet, endet `release-check.mjs` still mit Exit-Code 0

- Datei:Zeile:
  - `scripts/release-check.mjs:233`: Der Einstiegspunkt wird über `import.meta.url === pathToFileURL(process.argv[1]).href` erkannt.
  - `.github/workflows/release.yml:52-56` und `testbuild.yml:51-53`: Die Ausgaben werden nicht auf Vollständigkeit geprüft.
- Beschreibung:
  - **Ursache:** Node löst den Pfad des Hauptmoduls mit `realpath` auf, `process.argv[1]` dagegen nur mit `path.resolve`. Enthält der Aufrufpfad eine symbolische Verknüpfung (unter Windows auch eine Junction oder eine abweichende Schreibweise des Pfads), sind die beiden verschieden. `main` läuft dann nicht, es gibt keine Ausgabe, und der Exit-Code ist 0.
  - **Beleg:** `node <link>/scripts/release-check.mjs bogus` endet mit 0 und ohne Ausgabe. Mit `--preserve-symlinks-main` kommt die Nutzungszeile mit Exit-Code 2. Mein Reviewer-Test `P7v7-N1` scheitert deshalb.
  - **Folgen bei `plan`:** keine Ausgaben, also `build` leer. `build` und `publish` werden übersprungen, und der Release-Lauf ist grün, obwohl nichts veröffentlicht wurde.
  - **Folgen bei `pr`:** Die Release-Prüfung wäre grün, ohne zu prüfen.
  - **Folgen bei `build-number` unter Windows:** leere Nummer. `release.ps1` fällt dann auf `git rev-list --count HEAD` zurück, was dank `fetch-depth: 0` sogar richtig ist. Das Artefakt hieße aber `scry-testbuild-`.
  - **Warum es kaum eintritt:** `pr` und `plan` laufen unter Linux mit relativem Pfad. `getcwd` liefert dort den physischen Pfad, deshalb tritt es dort nicht auf. Unter Windows bleibt es ungeprüft (der Umsetzer nennt das). Ein Teil davon ist durch den Rückfall abgefedert.
- Vorschlag:
  - Den Vergleich robust machen: `realpathSync(fileURLToPath(import.meta.url)) === realpathSync(process.argv[1])`. Oder den CLI-Teil in eine eigene Datei legen, die die Funktionen importiert.
  - Zusätzlich in `plan` beziehungsweise im Workflow ein leeres `build` als Fehler behandeln.

#### P7v7-N2 – Der Test der Versionsstellen scheitert bei einem Leerzeichen im Pfad und unter Windows

- Datei:Zeile: `scripts/release-check.test.mjs:43` (`readVersions(new URL('..', import.meta.url).pathname)`).
- Beschreibung:
  - `URL.pathname` ist prozentkodiert und unter Windows `/D:/…`.
  - In einem Checkout unter `…/with space/` scheitert der Test mit `ENOENT … with%20space/Cargo.toml` (nachgestellt, Reviewer-Test `P7v7-N2`).
  - Unter Windows wird daraus `\D:\…\Cargo.toml`.
  - Die CI trifft das nicht: Linux, ohne Leerzeichen. Der Test ist aber nicht portabel, und der Nutzer arbeitet unter Windows.
- Vorschlag: `fileURLToPath(new URL('..', import.meta.url))`.

#### P7v7-N3 – Kleinigkeiten

- **Concurrency des Releases:**
  - Fundstelle: `release.yml:19-22`, `group: release`.
  - Die Gruppe gilt auch für Probeläufe von Hand. GitHub hält je Gruppe nur einen wartenden Lauf; ein neuer wartender bricht den älteren ab.
  - Folge: Läuft ein Probelauf und werden danach ein Release-Push und ein weiterer Probelauf eingereiht, wird der Release-Lauf abgebrochen, ohne Fehler.
  - Abhilfe: für `workflow_dispatch` eine eigene Gruppe, etwa `release-${{ github.event_name == 'workflow_dispatch' && github.run_id || 'publish' }}`.
- **Flacher Buildordner:**
  - Fundstelle: `testbuild.yml:12`, `:99-101`.
  - Ein Start von Hand auf einem anderen Branch kann dieselbe Zählung wie ein Testbuild von `dev` haben. `Copy-Item -Force` überschreibt diesen dann mit anderem Code unter gleichem Namen.
  - Abhilfe: nur `dev` in den Buildordner kopieren, oder bei anderen Branches den Branch in den Dateinamen aufnehmen.
  - Dazu: `cancel-in-progress: true` (`:20`) lässt Zwischenstände von `dev` ohne Testbuild. Das ist für die Release-Regel unschädlich, weil nur der aktuelle Stand zählt. Ein Abbruch während des Kopierens kann aber eine halbe Datei hinterlassen.
- **Tests:**
  - Das Wire-Format von `Pong.build` ist ungetestet: fehlt bei `None`, alte Antwort ohne `build` lesbar. Meine Gegenprobe ist grün und kann übernommen werden.
  - „Updater vergleicht ohne Buildnummer“ ist nur im UI-Test mit gemocktem Status belegt (`Updates.test.ts:132-142`).
  - `app/src/updates.rs:56` nutzt weiter `env!("CARGO_PKG_VERSION")` statt `scry_common::version::VERSION`. Das ist gleichwertig, aber nicht durch einen Test gebunden.
- **Politur:**
  - Doppelte Leerzeile in `ui/src/settings/updates.test.ts:17-18`.
  - `CLAUDE.md:59-63` nennt `node --test scripts/release-check.test.mjs` nicht unter den Prüfungen.

## Zu den ungeprüften Teilen

- **`scry-app`:** Unter Linux nicht übersetzbar, weil WebKitGTK fehlt. Die Änderungen sind klein:
  - neues Feld in `UiState`,
  - `build` im Pong-Literal (jedes andere Literal von `Response::Pong` im Workspace ist angepasst, per `grep` geprüft),
  - die Logzeile,
  - ein Test mit `serde_json`, das eine Abhängigkeit der App ist.

  Ein Übersetzungsfehler würde in der CI (Job `windows`) auffallen.
- **`release.ps1`:** Gelesen, nicht ausgeführt. Die Zählung, die Grenze 1–65535, das Weiterreichen und Zurücksetzen von `SCRY_BUILD_NUMBER` und die Namen in `-Out` stimmen mit Doku und Workflows überein.
- **Workflows:** Statisch mit actionlint 1.7.7 (mit shellcheck) geprüft, ohne Befund. Ausgeführt ist nichts. Logik und Ausgaben des Jobs `plan` habe ich im Wegwerf-Repo nachgespielt.
- **Einstieg unter Windows:** siehe N1. Folgenreich wäre er nur für `build-number`, und dort fängt der Rückfall in `release.ps1` ihn ab.

## Was für 8.5 fehlt

Nichts; der Nachtrag ist mit 8.9 bestanden. Empfohlen:

1. N1: den Einstiegspunkt robust machen und leere Ausgaben von `plan` als Fehler behandeln.
2. N2: `fileURLToPath` im Test.
3. Aus N3 die eigene Concurrency-Gruppe für Probeläufe und den Umgang mit Starts von Hand im flachen Buildordner.
4. Die Reviewer-Tests übernehmen.

## Prüfläufe

Linux-Container, kein Windows, kein Zugang zu GitHub-Läufen.

| Prüfung | Ergebnis |
|---|---|
| `cargo fmt --all -- --check` | grün |
| `cargo clippy --workspace --exclude scry-app --all-targets --locked -- -D warnings` | grün |
| `cargo test --workspace --exclude scry-app --locked --no-fail-fast` | grün: 803 Tests in 59 Testbinärdateien, 0 Fehler |
| `SCRY_BUILD_NUMBER=27 cargo test -p scry-common -p scry-cli` | grün (Beschriftung mit Nummer) |
| `scryctl --version` ohne, mit `177` und mit `0` gebaut | `scryctl 0.1.0`, `scryctl 0.1.0 (build 177)`, `scryctl 0.1.0` |
| `clippy --target x86_64-pc-windows-gnu` | nicht möglich: Für `ring` fehlt ein MinGW-Compiler im Container |
| `ui/`: `npm run check` | grün: 4527 Dateien, 0 Fehler, 0 Warnungen |
| `ui/`: `npx vitest run` | grün: 43 Dateien, 354 Tests |
| `node --test scripts/release-check.test.mjs` | grün: 7 Tests |
| actionlint 1.7.7 mit shellcheck auf `.github/workflows/*.yml` | keine Meldung |
| Wegwerf-Repository (bare `origin`, `dev` mit Commits, Versions-Commit, `merge --no-ff` nach `main`, Tags) | alle Fälle wie in der Vorgabe, siehe Zusammenfassung |
| Reviewer-Tests `review-tests/phase-7-attempt-7.test.mjs` | 4 Tests: 2 grün (Ablauf `dev` → `main` mit `HEAD^2`, Tag vorhanden, Tag von Hand, spätere Testbuilds; Tag nicht auf `main`), 2 rot als Beleg für P7v7-N1 und P7v7-N2 |
| Reviewer-Tests `review-tests/phase-7-attempt-7.rs` (vorübergehend nach `crates/ipc/tests/` kopiert, danach entfernt) | 2 Tests grün: `build` fehlt bei `None`; alte und neue Pong-Antwort werden in beide Richtungen verstanden |

## Note für den PR-Kommentar

**Schulnote 2 (gut):** Der PR setzt die Vorgabe für Scry vollständig und nachvollziehbar um, durchgespielt ohne Fehler im Ablauf; es bleiben nur Kleinigkeiten (stiller Exit bei verknüpftem Pfad, ein nicht portabler Test, Concurrency und flacher Buildordner).

# Review Phase 6 – AI (Versuch 2)

**Note: 8.6 / 10** — BESTANDEN (Schwelle 8.5)

Geprüfter Stand: Branch `phase-6`, Commit `4448dc4`. Geprüft wurden die Behebungen
`git log --oneline b5cfd84..4448dc4` (`7188215`, `4448dc4`; 43 Dateien, +2 562/−276 Zeilen) und
noch einmal der ganze Umfang der Phase (`git log --oneline 9afead2..4448dc4`). Neu dazugekommen
sind:

- der Markdown-Filter mit Positivliste (`ui/src/lib/markdown.ts`);
- die CSP ohne `https:` für Bilder (`app/tauri.conf.json`);
- die Web-Icons der Dienste über das Backend (`app/src/remote_icons.rs`);
- die Navigationssperre (`app/src/navigation.rs`);
- `[ai] codex_read_files` mit Warnung auf der Einstellungsseite;
- der Start im angehaltenen Zustand mit Job-Zuordnung (`crates/win/src/job.rs`, `run.rs`);
- der abbruchsichere `LineReader`, das Ende mit dem letzten Ereignis;
- die Zugnummer aus `ai_follow_up`, die Rücknahme abgelehnter Rückfragen;
- der Ordner im Gespräch, die strukturierte Fehlererkennung;
- `--safe-mode`, `--no-chrome`, `--ignore-rules`.

## Zusammenfassung

Die Nacharbeit ist gründlich und an mehreren Stellen besser als vorgeschlagen:

- **P6-H1 ist mit drei Schichten geschlossen:**
  - Der Filter erlaubt nur HTML-Textelemente und sieben harmlose Attribute im
    HTML-Namensraum. Links werden Text, Bilder ihr Alt-Text.
  - Die CSP lädt keine Bilder aus dem Netz.
  - Eine Navigationssperre hält jedes Fenster auf den eigenen Seiten. Neue Fenster
    (`window.open`, `target=_blank`) lehnt wry ohne eigenen Handler ohnehin ab: geprüft in
    `wry-0.57.0/src/webview2/mod.rs`, `NewWindowRequested` → `SetHandled(true)`.
  - Die Web-Icons der Dienste holt jetzt das Backend. Abgerufen wird nur eine Adresse, die das
    Icon eines aktiven, konfigurierten Dienstes ist. Eine Antwort kann das Backend also keine
    beliebige Adresse abrufen lassen.
  - Weitere 15 Vektoren (Mutations-XSS, `<noscript>`/`<template>`, Entitäten, DOM-Clobbering,
    Groß-/Kleinschreibung) ergeben nur erlaubtes HTML (Reviewer-Test).
- **M2, M3 und N1 bis N6 sind behoben**, mit Tests. Die Reviewer-Tests aus Versuch 1 laufen
  unverändert, nur ohne `befund_`.
- **Der angehaltene Start ist sauber:**
  - Ein angehaltener Prozess hat genau einen Faden und kann vor dem Fortsetzen nichts
    starten.
  - Das Handle des Kindes bleibt offen, eine Wiederverwendung der Prozess-ID ist damit
    ausgeschlossen.
  - Jeder Fehlerweg endet mit „kill on close“ oder `start_kill` vor der ersten Anweisung
    (Test).

Offen bleibt ein Punkt, und zwar die Kernzusage von M1. **„Codex liest ab Werk keine Dateien“
lässt sich mit lokalen Mitteln nicht belegen:**

- `unified_exec` bleibt in codex-cli 0.160.1 trotz Abschaltung an.
- Alle elf mitgelieferten Modelle nennen `shell_type = "unified_exec"`.
- Scry übersieht `command_execution`-Ereignisse vollständig.

Ob `shell_tool=false` das Befehlswerkzeug trotzdem entfernt, zeigt nur ein echter Lauf. Tut es
das nicht, läuft ein Befehl ohne jede Reaktion von Scry, und die Antwort erscheint wie normal
(Reviewer-Test `befund_codex_ohne_freigabe_ein_befehl_beendet_den_lauf`). `docs/ai.md` sagt das
ehrlich unter „What only a real run shows“. `SECURITY.md`, `configuration.md`, die Warnung der
Einstellungsseite und `CHANGELOG.md` sagen dagegen ohne Einschränkung, `unified_exec` sei aus
und Codex habe keinen Dateizugriff (P6v2-M1).

Das Restrisiko ist nicht größer als in Versuch 1: Die Sandbox bleibt `read-only`. Die Zusage
geht aber über das Belegte hinaus, und es fehlt eine Sicherung, die bei einem Fehlschlag
greift. Die Note reicht knapp für die Abnahme.

## Status früherer Befunde

| Befund | Status | Beleg |
|---|---|---|
| P6-H1 Bilder/Navigation aus Antworten | **behoben** | `markdown.ts:18-110`: Positivliste, `ALLOWED_NAMESPACES` nur HTML, Haken für jedes `a` unabhängig von der Schreibweise. `tauri.conf.json:37`: `img-src 'self' data: http://scry-icon.localhost`. `navigation.rs:19-27` mit Tests für `about:blank`, `data:`, `javascript:`, `file:`, Ports und Unterdomänen. Neue Fenster sperrt wry ohne Handler; die App setzt keinen (`on_new_window` fehlt, gewollt). Der erste Seitenaufruf ist erlaubt: Die Prüfung der Plugins greift erst, wenn die Webview registriert ist (`tauri-2.12.4/src/manager/webview.rs:619-628`); `http://tauri.localhost/` ist ohnehin erlaubt. Tests in `markdown.test.ts`, `Icon.test.ts`, `navigation.rs`, `remote_icons.rs` und Reviewer-Test v2. |
| P6-M1 Codex liest alle Dateien | **teilweise** | `args.rs:77,153-160`: Ab Werk sind `shell_tool`, `unified_exec` und `view_image` aus, `ai.codex_read_files` (Standard `false`) schaltet sie frei, mit Warnung auf der Einstellungsseite (`Ai.svelte:82-86`, Test). Die Folgen stehen in Doku, `SECURITY.md` und `configuration.md`. Offen: Die Wirkung ist nicht belegt, und es gibt keine Sicherung bei einem Fehlschlag (P6v2-M1). |
| P6-M2 abgelehnte Rückfrage verschiebt Züge | **behoben** | `answer.ts:73-121` (`unconfirmed`, `failLast` nimmt zurück, `confirmFollowUp`, `fromConversation`), `Launcher.svelte:144-170`, `hub.rs:350-374` gibt den Zug zurück. Komponententests und Reviewer-Tests v1/v2. |
| P6-M3 `--ignore-rules` fehlt | **behoben** | `args.rs:140-143` für `exec` und `exec resume`, Test. |
| P6-N1 Härtung Claude Code | **behoben** | `args.rs:106-120`: `--no-chrome`, `--safe-mode`; `CLAUDE_DENIED` mit `Read`, `Glob`, `Grep`, `WebFetch`, `REPL`, `Agent`. Die Begründung gegen `--setting-sources`, `--restricted` und `--bare` (`docs/ai.md:97-104`) stimmt mit `claude --help` von 2.1.268 überein. Zu `--safe-mode` sagt die Hilfe wörtlich: „Auth, model selection, built-in tools, and permissions work normally“. Ob eine Anmeldung, die an Einstellungen hängt (`apiKeyHelper`, Umgebung), im Safe-Mode bleibt, zeigt nur ein echter Lauf; die Doku sagt das. |
| P6-N2 Ordner der Sitzung | **behoben** | `hub.rs:192-204,320-326,476,595-609`, Reviewer-Test v1. |
| P6-N3 Fehler nach Teilwörtern | **behoben** | `parse.rs:50-140`: zuerst `api_error_status`, Fehlertyp und Rate-Limit-Ereignis, dann ganze Zahlen neben „status/http/code“ und feste Wendungen. Tests. |
| P6-N4 Aufblitzen der vorigen Antwort | **behoben** | `AnswerView.svelte:51-78`, Reviewer-Test v1. |
| P6-N5 Wettlauf Start/Job | **behoben** | `run.rs:88-99,299-318`, `job.rs:76-80,128-166`: `CREATE_SUSPENDED`, Zuordnung, Toolhelp32-`ResumeThread`, sonst Ende vor dem Lauf. Tests mit sofortigem Enkel und mit verweigerter Zuordnung; Reviewer-Test v2 mit Abbruch. |
| P6-N6 Kleinigkeiten | **behoben** | Kommentar `commands.rs:480-481` korrigiert. `done` kommt mit dem letzten Ereignis, die Gnadenfrist läuft im Hintergrund (`run.rs:181-193`, Reviewer-Test v2). Nach dem Ende wird die Ausgabe noch 1 s gelesen (`run.rs:132-137`). `memories`, `hooks`, `shell_snapshot` sind aus. Die Hinweise zum eigenen Arbeitsordner stehen in Doku und Feldhilfe. Den Mitschnitt mit der `config.toml`-Warnung erklärt die Doku (`docs/ai.md:226`), statt ihn neu aufzunehmen; das genügt. |

## Bewertung nach Kriterien

| Kriterium | Gewicht | Teilnote | Begründung |
|---|---|---|---|
| Korrektheit & Robustheit | 30 % | 8.8 | Was wurde gut gelöst: Die Züge stimmen auch nach mehreren abgelehnten Rückfragen (Reviewer-Test). Bei Abweichung wird die Ansicht aus dem Backend neu gebaut. Die Antwort steht mit dem letzten Ereignis fest, auch wenn das Programm hängt: Gemessen kam sie in unter 4 s, der Kindprozess endet danach (Reviewer-Test). Der `LineReader` ist abbruchsicher: Zwischen `fill_buf` und `consume` gibt es kein `await`, der Zustand liegt in `self` (Test). Das Gespräch behält seinen Ordner. Abzüge: Ein `command_execution` ohne Freigabe bleibt unbemerkt (M1). Bei einem Icon wird bis zu 16 MiB gelesen, bevor die Grenze von 1 MiB greift; gleichzeitige Abrufe desselben Icons laufen doppelt (N1). |
| Feature-Vollständigkeit | 20 % | 9.0 | Der Umfang der Roadmap ist vollständig. Dazu kommen die Einstellung „Codex darf Dateien lesen“ mit Warnung und eine abgelehnte Rückfrage, die ihren Text und Grund zurückgibt. Die Web-Icons der Dienste bleiben trotz strenger CSP erhalten. Abzug: Ein Icon, das auf einen anderen Host umleitet (häufig bei CDNs und Favicons), wird nicht mehr angezeigt (N1). |
| Sicherheit | 15 % | 8.0 | Stark: H1 mit drei Schichten. Der Abruf der Web-Icons ist eng begrenzt: Er gilt nur für konfigurierte Adressen, nur über https ohne Zugangsdaten in der Adresse und ohne Cookies. Er hat 8 s Zeitlimit und folgt Umleitungen nur auf derselben Herkunft (`scry_net`). Gegen Inhalte schützen die Prüfung der ersten Bytes, `nosniff` und `sandbox`-CSP. Die 403-Antwort verrät nichts außer „nicht erlaubt“. Hinzu kommen `--ignore-rules`, `--safe-mode`, `--no-chrome` und der Start im angehaltenen Zustand mit Ende vor dem Lauf. Abzug: Die Zusage „Codex liest keine Dateien“ ist unbelegt, eine Sicherung fehlt (M1). |
| Testqualität & Abdeckung | 15 % | 8.6 | Viele neue Tests: <ul><li>Markdown mit SVG/MathML, ladenden Attributen und Links</li><li>Navigation, Web-Icons (Adresse, Freigabe, Bildtyp)</li><li>Prozess im angehaltenen Zustand und Enkelprozess</li><li>verweigerte Job-Zuordnung, abgebrochener Zeilenleser</li><li>Fehlerklassen, abgelehnte Rückfragen, Ansicht aus dem Backend</li><li>Einstellungsseite mit Warnung</li></ul> Die Reviewer-Tests v1 sind übernommen. Lücken: Der Abrufweg der Web-Icons (`RemoteIcons::get`, `fetch`, `handle`: Größe, Nicht-Bild, Umleitung, Wiederholsperre) hat keinen Test (N1). Ein Codex-Lauf mit `command_execution` ohne Freigabe hat ebenfalls keinen (M1). |
| Codequalität & Architektur | 10 % | 9.0 | Die Navigationsregel ist rein und getestet, die Tauri-Anbindung dünn. Der Abruf der Web-Icons ist sauber vom Datei-Icon-Weg getrennt. `confine` ist mit einer injizierbaren Zuordnung testbar. `unsafe` steht nur in `job.rs`, jeweils mit `SAFETY:`, Handles mit RAII (`Owned`). Gute Begründungen in den Kommentaren. Kleinigkeit: Der Kommentar in `args.rs:74-77` behauptet die Wirkung von `shell_tool=false` als Tatsache (M1). |
| Dokumentation | 10 % | 8.0 | `docs/ai.md` ist vorbildlich: Kommandozeilen, Begründung für `--safe-mode`, Folgen von `codex_read_files`, Filterregeln, Fehlerklassen und eine ehrliche Liste „What only a real run shows“. Abzug: `SECURITY.md:66-67`, `configuration.md:213`, die Warnung der Einstellungsseite (`texts.ts:148-149`), `CHANGELOG.md:30-31` und `crates/config/src/ai.rs:65-68` versprechen ohne Einschränkung „`unified_exec` … off“ bzw. „no shell and no file access“. Nach `codex features list` ist `unified_exec` an (M1). Dass der Abruf der Icons Umleitungen nur auf derselben Herkunft folgt, steht nirgends (N1). |

**Rechnung:** 0.30 · 8.8 + 0.20 · 9.0 + 0.15 · 8.0 + 0.15 · 8.6 + 0.10 · 9.0 + 0.10 · 8.0
= 2.64 + 1.80 + 1.20 + 1.29 + 0.90 + 0.80 = **8.63 → 8.6**

## Prüfläufe

Alle Läufe auf dem Stand `4448dc4`, Werkzeuge aus `%USERPROFILE%\.cargo\bin`,
`CARGO_TARGET_DIR=%TEMP%\scry-target-p6`, Protokolle unter `%TEMP%\scry-review-p6v2\`:

| Prüfung | Ergebnis |
|---|---|
| `cargo fmt --all -- --check` | grün |
| `cargo clippy --workspace --all-targets -- -D warnings` | grün |
| `cargo test --workspace --no-fail-fast` | 662 bestanden, 9 ignoriert, 2 fehlgeschlagen: `scry-local` `files_win::tests::live_search_when_available` und `scry-win` `everything::tests::live_query_when_available`. Das sind die bekannten Live-Tests mit Everything (auf `main` `#[ignore]`), kein Phase-6-Befund. Alle Tests von `scry-ai` (mit `review_phase6_v1`), `scry-config`, `scry-win::job` und `app/` sind grün; Wiederholungen waren nicht nötig. |
| `ui/`: `npm run check` | grün (0 Fehler, 0 Warnungen) |
| `ui/`: `npm test` | grün: 29 Dateien, 217 Tests |
| Reviewer-Tests v2 (vorübergehende Kopien) | Rust: 7 Tests, 6 grün, 1 `befund_` schlägt erwartungsgemäß fehl (M1). Oberfläche: 5 Tests, alle grün. `cargo clippy -p scry-ai --tests -- -D warnings`, `rustfmt --check` und `npm run check` waren mit den Kopien grün. Die Kopien sind wieder entfernt. |

Aufgerufen wurden nur rein lokale Befehle, keine Frage ging an einen Dienst, und die App wurde
nicht gestartet:

- `claude --version`, `claude --help`;
- `codex --version`, `codex --help`, `codex debug --help`, `codex debug prompt-input --help`,
  `codex debug models --help`;
- `codex features list`, einmal ohne und einmal mit den 12 Abschaltungen von Scry;
- `codex debug models --bundled`: laut Hilfe „Skip refresh and dump only the bundled catalog“,
  ohne Netz; ausgewertet wurde nur `shell_type`;
- eine Textsuche im Programm `codex.exe` 0.160.1 nach `unified_exec`, `shell_tool` und
  `exec_command`.

## Zur Frage `unified_exec`

Lokal belegt ist:

1. `codex features list` mit `-c features.unified_exec=false`, `-c features.shell_tool=false`
   und den übrigen Abschaltungen zeigt alle Abschaltungen als `false`. Nur `unified_exec`
   bleibt `true`, ebenso `unified_exec_tty`. Die Abschaltung von `unified_exec` wirkt also nicht.
2. Der mitgelieferte Modellkatalog (`codex debug models --bundled`) nennt für alle elf Modelle
   `"shell_type": "unified_exec"`. Das Befehlswerkzeug dieser Version ist damit
   `exec_command`/`write_stdin` aus `core\src\tools\handlers\unified_exec\`.
3. Das Programm kennt einen Typ `ConfigShellToolType` mit den Varianten `unified_exec`,
   `disabled`, `default`, `local` und `shell_command`. Ein Zustand „keine Shell“ existiert also.
   Welche Regel den Vorrang hat (`shell_tool=false` → `disabled`, oder der `shell_type` des
   Modells bzw. das erzwungene `unified_exec`), steht weder in der Hilfe noch in einer
   mitgelieferten Doku. Das npm-Paket enthält nur `README.md` ohne Angaben dazu.
4. Ältere, öffentlich bekannte Fassungen von Codex werteten `shell_tool` zuerst aus („aus →
   keine Shell“). Ob das in 0.160.1 noch gilt, kann man aus dem Gesagten nicht ablesen. Dass
   `unified_exec` jetzt erzwungen ist, spricht eher dafür, dass sich die Logik verändert hat.

**Urteil:** Die Zusage „ab Werk liest Codex keine Dateien“ ist **plausibel, aber nicht belegt**.
Ist `exec_command` trotz `shell_tool=false` verfügbar, gilt wieder der Stand von Versuch 1: Codex
liest in der Sandbox `read-only` alles, was der Nutzer lesen kann. Scry merkt davon nichts.
`CodexParser` wertet nur `agent_message` und `error` aus (`parse.rs:348-373`), `item.started`
gar nicht (`parse.rs:392`).

Was Scry tun sollte (siehe P6v2-M1):

- **Sicherung bei einem Fehlschlag:** Ohne `codex_read_files` beendet ein Ereignis
  `item.started`/`item.completed` vom Typ `command_execution` den Lauf sofort. Dasselbe gilt
  sinngemäß für `file_change` und `mcp_tool_call`. Der Job wird beendet, der Zug scheitert mit
  einem eigenen Code (etwa „Codex wollte einen Befehl ausführen, obwohl Dateizugriff aus ist“).
  Die Ausgabe des Befehls geht erst mit der nächsten Anfrage an den Anbieter. Wer beim Start
  des Befehls beendet, verhindert die Übertragung damit sehr wahrscheinlich, unabhängig davon,
  was Codex anbietet.
- **Einmal mit einem echten Lauf prüfen**, mit der Frage, ein harmloses `echo` auszuführen.
  Ergebnis und geprüfte Version in `docs/ai.md` festhalten. Bis dahin die Zusagen
  einschränken.
- Eine Ablehnung von Codex ab Werk oder eine Pflicht zur Freigabe ist **nicht nötig**, wenn die
  Sicherung kommt. Ein anderer Sandbox-Modus hilft nicht: Eingeschränktes Lesen („Restricted
  read-only access“, „deny-read overrides“) verlangt nach dem Programmtext das
  „elevated Windows sandbox backend“ mit einmaliger Einrichtung.
- Die Doku übertreibt an den in P6v2-M1 genannten Stellen.

## Neue Befunde

### Hoch

Keine.

### Mittel

#### P6v2-M1 – „Codex liest ab Werk keine Dateien“ ist unbelegt; Scry übersieht ausgeführte Befehle, und die Doku sagt, `unified_exec` sei aus

- Datei:Zeile:
  - `crates/ai/src/parse.rs:348-373` und `:392`: `command_execution` (und `item.started`)
    werden verworfen.
  - `crates/ai/src/args.rs:74-77` (Kommentar „with it off, Codex has no command tool“),
    `:153-160`.
  - Zusagen: `SECURITY.md:66-67` („`shell_tool`, `unified_exec`, `view_image` off“),
    `docs/configuration.md:213`, `ui/src/settings/texts.ts:148-149`, `CHANGELOG.md:30-31`,
    `crates/config/src/ai.rs:65-68` (damit auch das Schema), `docs/ai.md:133-136`
    („are switched off as well, so Codex has no command to run“).
- Beschreibung:
  - `unified_exec` lässt sich in codex-cli 0.160.1 nicht abschalten. Alle mitgelieferten
    Modelle nutzen es als Shell-Typ (siehe oben).
  - Ob `shell_tool=false` das Werkzeug trotzdem entfernt, ist lokal nicht zu zeigen.
    `docs/ai.md:236-237` nennt das richtig als offen.
  - Die übrigen Stellen versprechen es ohne Einschränkung, die Warnung der Einstellungsseite
    sogar als Gegensatz („Off (the default), Codex has no shell and no file access, like Claude
    Code“).
  - Scry selbst prüft nichts. Meldet Codex einen ausgeführten Befehl, läuft der Zug normal zu
    Ende, und die Antwort erscheint.
- Auswirkung:
  - Funktioniert die Abschaltung in dieser oder einer späteren Version nicht, kann Codex ohne
    Freigabe `~/.ssh`, Browserprofile und Anmeldedateien lesen und an den Anbieter schicken.
    Auslöser kann eine präparierte Webseite aus der Websuche sein.
  - Der Nutzer verlässt sich dabei auf eine Zusage der Einstellungsseite.
  - Belegt durch `befund_codex_ohne_freigabe_ein_befehl_beendet_den_lauf`. Die Gegenprobe
    `codex_mit_freigabe_darf_befehle_ausfuehren` besteht.
- Vorschlag:
  - In `CodexParser` (oder `run`) ohne `read_files` bei `item.started`/`item.completed` mit
    `command_execution` sofort einen Fehler melden und den Job beenden. Für `file_change` und
    `mcp_tool_call` sinngemäß. Ein Fehlercode mit deutschem Text dazu, der Reviewer-Test als
    Absicherung.
  - Einen echten Lauf durchführen und mit Version in `docs/ai.md` festhalten.
  - Bis dahin in `SECURITY.md`, `configuration.md`, Feldhilfe und Warnung etwa so formulieren:
    „Off, Scry switches Codex's shell off (`shell_tool`; `unified_exec` cannot be switched off in
    0.160.1) and ends a question as soon as Codex runs a command“. `unified_exec` nicht mehr als
    „off“ bezeichnen.
  - Weitere ab Werk aktive Features mit Werkzeugbezug bewerten, etwa `multi_agent` (Unteragenten
    mit eigener Werkzeugliste?), `plugins`/`remote_plugin`, `skill_mcp_dependency_install` und
    `code_mode_host`. Was nicht gebraucht wird, abschalten.

### Niedrig

#### P6v2-N1 – Web-Icons: Größe erst nach 16 MiB, doppelte Abrufe, Umleitungen, keine Tests des Abrufwegs

- Datei:Zeile: `app/src/remote_icons.rs:206-224` (`fetch` über `Http::body`, das bis
  `scry_net::MAX_BODY_BYTES` = 16 MiB liest; erst danach `MAX_BYTES` = 1 MiB),
  `:117-143` (`get` ohne Sperre für laufende Abrufe), `:212` (`follow_redirects: true` folgt in
  `scry_net` nur auf derselben Herkunft, `crates/net/src/client.rs:132-150`).
- Beschreibung/Auswirkung:
  - Ein konfiguriertes Icon mit 15 MiB wird vollständig geladen und dann verworfen. Das ist
    gering, weil die Adresse vom Nutzer stammt, widerspricht aber dem Kommentar „a size limit“.
  - Öffnen mehrere Fenster oder Zeilen dasselbe Icon gleichzeitig, wird es mehrfach geladen.
  - Leitet ein Favicon auf einen anderen Host um (CDN), kommt die 3xx-Antwort als Inhalt
    zurück, gilt als „kein Bild“ und bleibt 10 Minuten gesperrt. Vorher zeigte die Webview
    solche Icons; die Doku nennt die Einschränkung nicht.
  - Für `RemoteIcons::get`, `fetch` und `handle` gibt es keinen Test, nur für die reinen
    Funktionen `parse`, `allowed` und `image_type`.
- Vorschlag:
  - Den Körper mit eigener Grenze lesen (eine Variante von `body` mit `limit`).
  - Laufende Abrufe je Adresse zusammenfassen.
  - Die Umleitungsregel dokumentieren, oder bei Icons ohne Dienst-TLS Umleitungen zu https auf
    andere Hosts erlauben; dort werden keine Zugangsdaten gesendet.
  - Tests mit `wiremock` für Größe, Nicht-Bild, Umleitung und Wiederholsperre.

## Was nur mit einem echten Lauf zu prüfen ist

- Ob Codex 0.160.1 mit `shell_tool=false` (bei erzwungenem `unified_exec`) wirklich kein
  Befehls- oder Dateiwerkzeug anbietet. Ein lokaler Ansatz wäre `codex debug prompt-input` mit
  denselben Optionen. Er wurde nicht ausgeführt, weil der Befehl den Modellkatalog über das Netz
  auffrischen kann, und es ist nicht sicher, dass er die Werkzeugliste zeigt.
- Ob `--safe-mode` mit `--tools WebSearch` und `--no-chrome` die Anmeldung unberührt lässt,
  auch wenn sie an Einstellungen hängt (`apiKeyHelper`, Umgebung für ein Gateway).
- Ob `memories=false` und `hooks=false` in `exec` wirken. Ob `daemon_auto_start` einen
  laufenden App-Server außerhalb des Jobs benutzt. Ob Codex nach `turn.completed` seine Sitzung
  innerhalb der Gnadenfrist von 5 s schreibt (der Programmtext nennt ein „flush rollout after
  emitting terminal turn event“).
- Ob WebView2 die Navigationssperre auch für Navigationen aus `<a>`-Resten in Vorschauen
  anwendet. Nach `wry` (`NavigationStarting`) und Tauri (`on_navigation` der Plugins) ist das zu
  erwarten. Die App wurde nicht gestartet.
- Ob die Web-Icons der Dienste im Launcher erscheinen (Abruf, Antwort und CSP zusammen).

## Was für 8.5 fehlt

Nichts; die Phase ist bestanden. Für einen Nachtrag empfohlen:

1. **P6v2-M1:** eine Sicherung gegen `command_execution` ohne Freigabe, mit Reviewer-Test;
   ein echter Lauf mit festgehaltenem Ergebnis; Zusagen in `SECURITY.md`, `configuration.md`,
   Schema, Feldhilfe, Warnung und `CHANGELOG.md` anpassen.
2. **P6v2-N1:** eigene Größengrenze beim Abruf, Tests des Abrufwegs, Umleitungsregel
   dokumentieren.
3. Die Reviewer-Tests v2 übernehmen.

## Reviewer-Tests

- `review-tests/phase-6-attempt-2.rs`, gehört nach `crates/ai/tests/review_phase6_v2.rs` (nutzt
  `CARGO_BIN_EXE_scry-ai-test-cli`): 7 Tests.
  - 1 `befund_`-Test schlägt erwartungsgemäß fehl (M1):
    `befund_codex_ohne_freigabe_ein_befehl_beendet_den_lauf`.
  - Es bestehen:
    - Mit Freigabe darf Codex Befehle ausführen, die Antwort erscheint (Gegenprobe).
    - Die Dateiwerkzeuge sind in `exec` und `exec resume` nur ohne Freigabe aus. Die übrigen
      Regeln bleiben gleich (`--ignore-rules`, `read-only`, `memories`, `hooks`,
      `shell_snapshot`).
    - Claude Code läuft mit `--safe-mode`, `--no-chrome` und `--strict-mcp-config`, ohne
      `--bare`, `--setting-sources`, `--restricted` und `--settings`. Die Lese- und
      Shell-Werkzeuge sind verboten.
    - Die Antwort kommt mit dem letzten Ereignis (< 4 s), obwohl das Programm hängt. Der sofort
      gestartete Kindprozess endet danach.
    - Ein Abbruch beendet Programm und Kindprozess.
    - `follow_up` gibt die Zugnummer zurück; eine abgelehnte Rückfrage zählt nicht.
- `review-tests/phase-6-attempt-2.test.ts`, gehört nach `ui/src/review/phase-6-attempt-2.test.ts`:
  5 Tests, alle grün.
  - 15 weitere Vektoren gegen den Filter: Mutations-XSS, `noscript`, `template`, `ontoggle`,
    Entitäten in `href`, DOM-Clobbering, eigene Elemente, `frameset`.
  - Markdown-Links jeder Form (Referenz, Autolink, Bild im Link) werden Text.
  - Die Adresse eines Web-Icons kommt mit `&`, `#`, `+` und Leerzeichen unverändert an.
  - Zwei abgelehnte Rückfragen hintereinander verschieben nichts.
  - Fremde Ereignisse ändern nichts.
- Beide Dateien liefen als vorübergehende Kopien an den Zielorten, die wieder entfernt sind.

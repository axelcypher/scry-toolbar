# Review Phase 6 – AI (Versuch 1)

**Note: 8.1 / 10** — NICHT BESTANDEN (Schwelle 8.5)

Geprüfter Stand: Branch `phase-6`, Commit `7f46027` auf `main` (`9afead2`). Umfang sind die fünf
Phase-6-Commits `git log --oneline 9afead2..7f46027` mit 65 Dateien und +6 475/−18 Zeilen:

- `crates/ai`: `locate`, `args`, `parse`, `run`, `hub`, `provider`, die Ersatz-CLI
  `scry-ai-test-cli` und die bereinigten Mitschnitte in `tests/fixtures/`.
- `crates/win/src/job.rs` und `[ai]` in `crates/config`.
- Der Klebstoff in `app/`: sieben Befehle, das Ereignis `ai-event` und die Capabilities.
- Die Antwortansicht im Launcher (`answer.ts`, `AnswerView.svelte`, `Launcher.svelte`) und die
  Einstellungsseite „KI“.
- Die Doku: `docs/ai.md`, `SECURITY.md`, `configuration.md`, `launcher.md`, `settings.md`,
  `CHANGELOG.md`.

## Zusammenfassung

Phase 6 bindet Claude Code und Codex über ihre offiziellen Programme an, mit der Anmeldung des
Nutzers. Fragen lassen sich stellen, streamen, fortsetzen, kopieren und im Terminal öffnen;
dazu kommt eine Prüfseite in den Einstellungen. Der Umfang der Roadmap ist vollständig erreicht,
die Umsetzung ist in den Kernpunkten sorgfältig:

- **Kein Shell-Weg:** Das Programm startet direkt mit einem Argumentvektor. Die Frage steht
  hinter `--`, stdin ist geschlossen. `.cmd`, `.bat` und `.ps1` werden nie gestartet; für Codex
  wird das native `codex.exe` hinter dem npm-Shim gefunden (auf diesem Rechner bestätigt). Ein
  Reviewer-Test schickt `--resume x "…"\n… & | %PATH% ^ \` wortgetreu durch, auch als Rückfrage.
- **Sitzungs-IDs** aus der Ausgabe gelten nur als `[A-Za-z0-9_-]`, beginnend mit Buchstabe oder
  Ziffer. Eine ID wie `--dangerously-skip-permissions` wird verworfen (Reviewer-Test).
  Terminalbefehl und Kopiertext baut das Backend; die Oberfläche nennt nur die Gesprächsnummer.
- **Werkzeugregeln:**
  - Claude Code bekommt nur die Websuche (`--tools WebSearch`), schreibende und ausführende
    Werkzeuge sind zusätzlich verboten, MCP-Server werden nicht geladen.
  - Codex läuft im Sandbox-Modus `read-only` mit `approval_policy="never"`, ohne
    `config.toml` des Nutzers und mit abgeschalteten Features für Apps, Browser,
    Computersteuerung und lokale Automation.
  - Alle verwendeten Optionen gibt es in `claude` 2.1.268 und `codex-cli` 0.160.1 (Hilfe
    geprüft). Die sechs Feature-Namen kennt `codex features list`; alle sind ab Werk an.
- **Prozessbaum:** Ein Job-Objekt mit „kill on close“ beendet bei Abbruch, Zeitlimit, Ende und
  Programmende alles, was das Programm gestartet hat (Test mit Enkelprozess).
- **Grenzen:** Zeile 4 MB, gesamt 64 MB, Antwort 1 Mio. Zeichen, Zeitlimit; eine Frage je
  Programm.
- **Datenschutz:** Gespräche liegen nur im Speicher, das Log enthält nur Längen und Codes. Die
  Ergebnisse sind flüchtig und ohne Audit-Eintrag.
- **Parser:** tolerant und gegen Mitschnitte echter Läufe getestet (Antwort, Werkzeuge, nicht
  angemeldet, Limit, Müll, Codex mit zwei Nachrichten).
- **Tests:** Die Ersatz-CLI ist ein gelungenes Werkzeug. Sie protokolliert Argumente,
  Arbeitsordner und stdin und spielt Abläufe nach: hängen, fluten, Kindprozess, Exit-Codes.

Für die Abnahme reicht es noch nicht:

- **Antworten können Bilder nachladen und das Launcher-Fenster wegnavigieren** (P6-H1). Doku
  und `SECURITY.md` versprechen „no images; links … open nothing“. Der Markdown-Filter lässt
  aber SVG durch: `<image href>` und `<feImage>` laden ein Bild, die CSP erlaubt
  `img-src https:`. Ein SVG-`<a href>` behält sein Ziel, weil der Haken nur `tagName === 'A'`
  prüft; ein Klick lädt eine fremde Seite in das Launcher-Fenster, eine Navigationssperre gibt es
  nicht. Dazu kommen `background`-Attribute. Die Antworten sind der unsicherste Text in Scry:
  Sie stammen aus Websuchen, und Codex kann lokale Dateien lesen (M1). Ein Zählpixel mit Daten in
  der Adresse ist damit ein Abflussweg ohne Klick.
- **Codex kann alles lesen, was der Nutzer lesen kann** (P6-M1), auch `~/.ssh`, Browserprofile
  oder die Anmeldedateien anderer Programme. Das Gelesene geht an den Anbieter. Claude Code
  bekommt dagegen gar keinen Dateizugriff. Die Doku nennt das Lesen, aber nicht die Folge.
- **Eine abgelehnte Rückfrage verschiebt die Zählung der Züge** (P6-M2). Ist eine Rückfrage zu
  lang oder die KI inzwischen aus, erscheint die nächste Antwort unter der abgelehnten Frage. Der
  neue Zug zeigt den Spinner dann ohne Ende.
- **Codex lädt die Ausführungsregeln des Nutzers** (P6-M3); `--ignore-rules` fehlt.

## Status früherer Befunde

Für Phase 6 ist dies der erste Bericht; frühere Befunde gibt es nicht.

## Bewertung nach Kriterien

| Kriterium | Gewicht | Teilnote | Begründung |
|---|---|---|---|
| Korrektheit & Robustheit | 30 % | 8.0 | Was wurde gut gelöst: Start, Lesen, Grenzen, Zeitlimit, Abbruch und Prozessbaum arbeiten korrekt; alles ist mit der Ersatz-CLI geprüft. Eine vollständige Antwort übersteht ein spätes Esc. Bei einer neuen Frage an dasselbe Programm wird die alte abgebrochen, auch innerhalb eines Gesprächs (Reviewer-Test). Ereignisse vor der Gesprächsnummer werden gepuffert. Neuladen und Verbergen lassen eine laufende Antwort weiterlaufen (Reviewer-Test). Abzüge: verschobene Züge nach einer abgelehnten Rückfrage (M2); der Arbeitsordner der Sitzung wird nicht festgehalten (N2); die Fehlererkennung arbeitet mit Teilwörtern (N3); die vorige Antwort blitzt kurz auf (N4); der Spinner bleibt bis zu 5 s nach dem Ende stehen (N6). |
| Feature-Vollständigkeit | 20 % | 9.0 | Alles aus der Roadmap ist da: `cc`/`cx`/`ai`, Streaming, Rückfragen über `--resume` bzw. `exec resume`, Kopieren (Antwort/Gespräch), Terminal über Windows Terminal oder ein eigenes Konsolenfenster, neue Frage. Dazu die Einstellungsseite mit Fundort und Version, `keep_sessions = false` mit mitgeschicktem Verlauf und Hinweise auf Anmeldung und Abo. Abzüge: Nach einem Neuladen der Launcher-Seite ist die Antwort weg, obwohl `ai_conversation` dafür gedacht ist (N6); kein Hinweis auf eine laufende Antwort, wenn die Ansicht geschlossen ist. |
| Sicherheit | 15 % | 6.8 | Stark: kein Shell-Weg, `--` vor der Frage, keine Skripte, geprüfte Sitzungs-IDs und Modellnamen, Befehle im Backend gebaut, Capabilities getrennt (Launcher fragt, nur das Einstellungsfenster prüft), Job-Objekt, kein Zugriff auf Anmeldedaten, keine Klartexte im Log. Abzüge: Bilder und Navigation aus Antworten (H1); Codex liest alle Dateien des Nutzers (M1); Nutzerregeln von Codex (M3); weitere mögliche Härtungen bei Claude Code (N1); Wettlauf zwischen Start und Job (N5). |
| Testqualität & Abdeckung | 15 % | 8.0 | 45 Tests in `scry-ai` (24 Unit, 7 Mitschnitt, 14 über die Ersatz-CLI), 4 neue in `scry-config`, 2 für die Jobs, 4 in `app/` (Capabilities, Fehlercodes), 16 in der Oberfläche (Antwortansicht, Zustand, Seite „KI“). Die Fehlertexte werden gegen `error.rs` geprüft. Es fehlen Tests für gefährliches HTML außer `script`/`img`/Link (H1), abgelehnte Rückfragen (M2), geänderte Einstellungen mitten im Gespräch (N2) und einen Kindprozess aus der Zeit vor der Job-Zuordnung (N5). |
| Codequalität & Architektur | 10 % | 9.0 | Saubere Schichten: Fachlogik in `scry-ai` ohne Fenster, die App ist Klebstoff, die Oberfläche hat einen reinen Zustandsautomaten (`answer.ts`). Gute Kommentare mit Begründungen. Keine Sperre wird beim Senden gehalten. `unsafe` nur in `job.rs`, mit `SAFETY:`. Abzüge: Der Arbeitsordner gehört in das Gespräch, nicht in die aktuellen Einstellungen (N2). Der Markdown-Filter ist eine gemeinsame Stelle ohne eigene Tests für SVG und Attribute (H1). |
| Dokumentation | 10 % | 7.5 | `docs/ai.md` ist gründlich: Kommandozeilen, Werkzeugregeln, Sitzungen, Grenzen, Fundorte, Fehlerbehebung. Der Abo-Hinweis steht in Doku, `SECURITY.md` und der Einstellungsseite. Abweichungen: „no images; links … open nothing“ stimmt nicht (H1). Die Folge des Lesens bei Codex fehlt (M1). Der Mitschnitt zeigt eine Warnung aus der `config.toml` des Nutzers, obwohl die Doku sagt, sie werde ausgelassen. „Leerer Ordner“ gilt nicht für ein eigenes `working_dir`. Hooks und Plugins von Claude Code sind nicht erwähnt (N1, N6). |

**Rechnung:** 0.30 · 8.0 + 0.20 · 9.0 + 0.15 · 6.8 + 0.15 · 8.0 + 0.10 · 9.0 + 0.10 · 7.5
= 2.40 + 1.80 + 1.02 + 1.20 + 0.90 + 0.75 = **8.07 → 8.1**

## Prüfläufe

Alle Läufe auf dem Stand `7f46027`, Werkzeuge aus `%USERPROFILE%\.cargo\bin`,
`CARGO_TARGET_DIR=%TEMP%\scry-target-p6`:

| Prüfung | Ergebnis |
|---|---|
| `cargo fmt --all -- --check` | grün |
| `cargo clippy --workspace --all-targets -- -D warnings` | grün |
| `cargo test --workspace` (mit `--no-fail-fast`) | 637 bestanden, 9 ignoriert, 2 fehlgeschlagen: `scry-local` `files_win::tests::live_search_when_available` und `scry-win` `everything::tests::live_query_when_available`. Das sind die bekannten Live-Tests mit Everything (es indiziert Build-Ordner); auf einem anderen Zweig sind sie `#[ignore]`. Kein Phase-6-Befund. Alle Tests von `scry-ai`, `scry-config`, `scry-win::job` und `app/` sind grün. |
| `ui/`: `npm run check` | grün (0 Fehler, 0 Warnungen) |
| `ui/`: `npm test` | grün: 27 Dateien, 195 Tests |

Die zeitkritischen Tests liefen trotz paralleler Last eines zweiten Reviewers ohne Ausfall.

Geprüft wurde nur mit Hilfe- und Versionsaufrufen: `claude --version`, `claude --help`,
`codex --version`, `codex --help`, `codex exec --help`, `codex exec resume --help`,
`codex resume --help`, `codex sandbox --help`, `codex features --help` und
`codex features list` (rein lokal). An die Dienste ging keine Frage, die App wurde nicht
gestartet.

## Befunde

### Hoch

#### P6-H1 – Antworten können Bilder nachladen und das Launcher-Fenster auf fremde Seiten navigieren

- Datei:Zeile:
  - `ui/src/lib/markdown.ts:13-21`: Der Haken entschärft nur Elemente mit `tagName === 'A'`. Ein
    SVG-`<a>` heißt `a` und behält sein `href`.
  - `ui/src/lib/markdown.ts:24-30`: `marked` lässt rohes HTML durch. DOMPurify läuft mit dem
    Standardprofil und erlaubt damit SVG samt `<image href>`, `<image xlink:href>`,
    `<feImage href>` und HTML-Attribute wie `background`.
  - `app/tauri.conf.json:37`: `img-src 'self' data: https: …` lässt jedes Bild über https zu.
  - `app/src/lib.rs`: kein `on_navigation`, das Launcher-Fenster darf auf fremde Adressen
    wechseln.
  - Zusagen: `docs/ai.md:24-25`, `SECURITY.md:65` und der Kommentar in
    `ui/src/launcher/AnswerView.svelte:158`.
- Beschreibung: Die Antworten sind fremder Text. Claude Code und Codex lesen Webseiten
  (Websuche), Codex dazu lokale Dateien (M1). Steht in einer Antwort
  `<svg><image href="https://…/?q=…"/></svg>`, lädt die Ansicht das Bild beim Anzeigen, ohne
  Klick. Ein `<svg><a href="https://…"><text>Weiter</text></a></svg>` ist ein klickbarer Link,
  der die Launcher-Seite durch eine fremde Seite ersetzt. Gemessen mit DOMPurify 3.4.17 / marked
  18.1.1: Ausgabe und Attribute bleiben erhalten. Gesperrt sind `img`, Markdown-Bilder, `video`,
  `link`, `meta`, `iframe`, `form`/`formaction`, `style` und HTML-`<a>` (Reviewer-Test).
- Auswirkung:
  - **Abfluss:** Eine präparierte Webseite kann das Modell dazu bringen, Inhalte des Gesprächs
    oder bei Codex gelesene Dateien in eine Bildadresse zu schreiben. Der Abruf passiert beim
    Rendern.
  - **Täuschung:** Nach einem Klick zeigt das immer obenliegende Launcher-Fenster eine fremde
    Seite. Sie hat zwar keine IPC-Rechte, kann aber Scry nachahmen, etwa mit einem Feld für ein
    Passwort.
  - Dieselbe Funktion rendert die Vorschau (Phase 3, Obsidian/Textdateien); die Lücke betrifft
    auch dort fremde Inhalte.
  - Belegt durch `befund_svg_bilder_werden_nicht_geladen`, `befund_svg_links_navigieren_nicht`
    und `befund_keine_background_attribute`.
- Vorschlag:
  - In `renderMarkdown` `USE_PROFILES: { html: true }` setzen (ohne SVG/MathML) oder `svg`,
    `math`, `picture`, `source`, `area` und `map` verbieten.
  - `FORBID_ATTR` um `background`, `srcset`, `poster`, `xlink:href`, `ping` und `formaction`
    erweitern.
  - Den Haken auf jedes Element mit `href` anwenden, unabhängig von der Groß-/Kleinschreibung.
  - Für das Launcher-Fenster `img-src` auf `'self' data: http://scry-icon.localhost` begrenzen;
    entfernte Bilder braucht der Launcher nicht.
  - Ein `on_navigation`, das nur die eigene Herkunft erlaubt.
  - Die Reviewer-Tests übernehmen.

### Mittel

#### P6-M1 – Codex darf alles lesen, was der Nutzer lesen kann; die Doku nennt die Folge nicht

- Datei:Zeile: `crates/ai/src/args.rs:107-135` (Codex mit Sandbox `read-only`, Shell-Werkzeug
  an); zum Vergleich `:79-96` (Claude Code ohne Dateizugriff). Doku: `docs/ai.md:88-89`,
  `SECURITY.md:56-60`.
- Beschreibung: Die Sandbox `read-only` verbietet Schreiben und Netz für Befehle, nicht das Lesen.
  Codex kann also `type`, `rg` oder `Get-Content` auf jeden Pfad des Nutzers ausführen:
  `~/.ssh`, Browserprofile, `%APPDATA%`, auch die Anmeldedateien anderer Programme wie
  `~/.claude/.credentials.json`. Das Gelesene geht als Kontext an den Anbieter und kann in
  Websuchen oder (mit H1) in Bildadressen landen. Auslöser kann eine präparierte Webseite sein.
  `SECURITY.md` nennt nur „its answers are shown in the launcher“. Claude Code bekommt dagegen
  mit Absicht gar keinen Dateizugriff. Die Regel „Antworten, nicht handeln“ gilt so für die beiden
  Programme verschieden.
- Bewertung: Für einen Launcher, der allgemeine Fragen stellt, ist das zu viel. Es steht auch im
  Widerspruch zum Geist der Vorgabe, dass Scry Anmeldedaten nicht berührt. Mit der heutigen Doku
  ist es nur dem aufmerksamen Leser klar.
- Auswirkung: Ein Datenabfluss über das Werkzeug, das Scry mit „schreibgeschützt“ beschreibt.
- Vorschlag:
  - Codex wie Claude Code ohne Shell betreiben: `-c features.shell_tool=false` (nach
    `codex features list` vorhanden), gegebenenfalls auch `unified_exec`. Ob Codex danach noch
    zuverlässig antwortet, ist mit einem echten Lauf zu prüfen.
  - Alternativ eine Einstellung `ai.codex.read_files` (Standard aus).
  - In jedem Fall in `docs/ai.md` und `SECURITY.md` klar sagen: Gelesene Dateien gehen an den
    Anbieter, auch Schlüssel und Anmeldedateien.

#### P6-M2 – Eine abgelehnte Rückfrage verschiebt die Züge: Antwort unter falscher Frage, Spinner ohne Ende

- Datei:Zeile: `ui/src/launcher/Launcher.svelte:142-151` (`followUpAi`: erst `addFollowUp`, bei
  Ablehnung `failLast`), `ui/src/launcher/answer.ts:84-90` (Ereignisse werden über `e.turn` dem
  Index zugeordnet), `crates/ai/src/hub.rs:332-353` (eine abgelehnte Rückfrage legt keinen Zug
  an).
- Beschreibung: Das Backend lehnt eine Rückfrage vor dem Anlegen ab, wenn sie länger als 24 000
  Zeichen ist (eingefügter Text), die KI oder das Programm inzwischen ausgeschaltet ist
  (Neuladen) oder 50 Züge erreicht sind. Die Oberfläche hat den Zug aber schon angelegt. Die
  nächste Rückfrage ist im Backend Zug *n*, in der Oberfläche Zug *n+1*. Ihre Ereignisse treffen
  den abgelehnten Eintrag: Er bekommt die Antwort und den Zustand „fertig“. Der neue Eintrag
  bleibt „läuft“. Die Folgen: Eingabefeld gesperrt, Spinner, Esc sendet nur noch
  `ai_cancel`, und Strg+T ist gesperrt.
- Auswirkung: Falsche Zuordnung von Frage und Antwort. Die Ansicht hängt, bis der Nutzer sie mit
  Strg+N verlässt. Belegt durch `befund_eine_abgelehnte_rueckfrage_verschiebt_die_zuege_nicht`
  und `befund_dasselbe_im_launcher_kein_ewiger_spinner_nach_abgelehnter_rueckfrage`.
- Vorschlag:
  - Variante 1: `ai_follow_up` gibt die Zugnummer zurück, und die Oberfläche ordnet Ereignisse
    über diese Nummer zu.
  - Variante 2: Eine abgelehnte Rückfrage wird wieder entfernt; ihr Fehler erscheint als Hinweis
    oder Toast, das Feld behält den Text.
  - Alternativ nach jedem Fehler mit `ai_conversation` abgleichen.

#### P6-M3 – Codex lädt die Ausführungsregeln des Nutzers

- Datei:Zeile: `crates/ai/src/args.rs:112-115` (Grundoptionen ohne `--ignore-rules`).
  Doku: `docs/ai.md:81-95`.
- Beschreibung: `codex exec` und `codex exec resume` haben `--ignore-rules` („Do not load user or
  project execpolicy `.rules` files“, Hilfe von 0.160.1). `--ignore-user-config` betrifft nur die
  `config.toml`. Ausführungsregeln des Nutzers (`prefix_rule(..., decision="allow")`) geben
  Befehle ohne Rückfrage frei. Ob solche Befehle je nach Version auch außerhalb der Sandbox
  laufen, ist nicht verifiziert. Sicher ist: Sie gehören zum normalen, interaktiven Gebrauch des
  Nutzers und nicht in die Fragen aus dem Launcher.
- Auswirkung: Die Zusage „Commands the agent runs stay in the read-only sandbox“ hängt von
  Dateien ab, die Scry nicht kennt. Belegt durch
  `befund_codex_laedt_keine_eigenen_ausfuehrungsregeln`.
- Vorschlag: `--ignore-rules` in beide Formen aufnehmen und dokumentieren.

### Niedrig

#### P6-N1 – Claude Code: weitere Härtung möglich, Hooks und Plugins des Nutzers laufen mit

- Datei:Zeile: `crates/ai/src/args.rs:48` und `:80-96`.
- Beschreibung:
  - `--no-chrome` fehlt. Ob die Browser-Anbindung im Druckmodus trotz `--strict-mcp-config`
    bereitsteht, hängt von den Einstellungen des Nutzers ab.
  - Die Hooks des Nutzers laufen mit (`~/.claude/settings.json`; Shell-Befehle, `UserPromptSubmit`
    sieht die Frage), ebenso Plugins, Skills und `CLAUDE.md`. Claude Code bietet dafür
    `--safe-mode` bzw. `--setting-sources`.
  - `CLAUDE_DENIED` nennt `Read`, `Glob`, `Grep` und `WebFetch` nicht. Würde `--tools` je
    ignoriert, bliebe Lesen möglich.
  - Die Doku sagt „no shell“ nur für Scrys eigenen Start; Hooks erwähnt sie nicht.
- Auswirkung: Gering, es ist die Konfiguration des Nutzers. Die Werkzeugregel ist aber weniger
  geschlossen, als die Doku nahelegt. Belegt (nur `--no-chrome`) durch
  `befund_claude_ohne_browser_anbindung`.
- Vorschlag: `--no-chrome` setzen. `--safe-mode` (Login, Modell und Werkzeuge bleiben laut Hilfe
  unberührt) mit einem echten Lauf prüfen und, wenn es passt, verwenden, sonst `--setting-sources`
  begrenzen. Die Lesewerkzeuge und `WebFetch` in `CLAUDE_DENIED` aufnehmen. Die Doku ergänzen.

#### P6-N2 – Der Arbeitsordner der Sitzung wird nicht festgehalten

- Datei:Zeile: `crates/ai/src/hub.rs:579-590` (Rückfrage mit `settings.working_dir`),
  `:451-457` (Terminal ebenso); `crates/ai/src/hub.rs:183-189` (`Conversation` hat kein Feld für
  den Ordner).
- Beschreibung/Auswirkung: Claude Code findet Sitzungen über den Ordner. Bei `codex exec resume`
  filtert `--all` ausdrücklich nach Ordner. Wird `ai.working_dir` zwischen Frage und Rückfrage
  geändert, laufen Rückfrage und „Im Terminal öffnen“ im neuen Ordner. Die Sitzung wird dann
  nicht gefunden, und das Gespräch scheitert bei jeder weiteren Rückfrage. Selten, aber die
  Fehlermeldung erklärt den Grund nicht. Belegt durch
  `befund_rueckfrage_und_terminal_bleiben_im_ordner_der_sitzung`.
- Vorschlag: Den Ordner beim ersten Zug im Gespräch speichern und für Rückfragen und Terminal
  verwenden.

#### P6-N3 – Fehlerklassifizierung nach Teilwörtern

- Datei:Zeile: `crates/ai/src/parse.rs:50-85`.
- Beschreibung/Auswirkung: `"429"`, `"/login"`, `"unauthorized"`, `"refresh token"` und `"quota"`
  werden irgendwo im Text gesucht. „failed to parse the response at byte 14290“ gilt als
  Nutzungslimit, ein Fehler mit „/login“ in einer URL als „nicht angemeldet“. Der Nutzer bekommt
  dann den falschen Rat. Der ähnliche Phase-4-Befund (P4v3-N1) betraf `403`. Belegt durch
  `befund_zahlen_mit_429_sind_kein_nutzungslimit`.
- Vorschlag: Zahlen nur als ganzes Wort (`\b429\b`) bzw. mit `status`; `"/login"` nur in
  „run /login“; Statuscodes aus strukturierten Feldern vorziehen (wie `api_error_status`).

#### P6-N4 – Die vorige Antwort blitzt unter einer neuen Rückfrage auf

- Datei:Zeile: `ui/src/launcher/AnswerView.svelte:51-65` (`streamed` wird beim neuen Zug nicht
  geleert) und `:157` (`i === last && streamed`).
- Beschreibung/Auswirkung: Bis zum ersten Takt (80 ms) steht die vorige Antwort ein zweites Mal
  unter der neuen Frage. Das ist ein sichtbares Flackern bei jeder Rückfrage. Belegt durch
  `befund_eine_neue_rueckfrage_zeigt_nicht_kurz_die_vorige_antwort`.
- Vorschlag: `streamed` beim Wechsel von `last` sofort auf den Text des neuen Zugs setzen.

#### P6-N5 – Wettlauf zwischen Start und Job-Zuordnung; ohne Job nur eine Warnung

- Datei:Zeile: `crates/ai/src/run.rs:82-91` (Start, danach `Tree::adopt`) und `:419-435`
  (scheitert die Zuordnung, läuft das Programm ohne Job weiter);
  `crates/win/src/job.rs:89-126` (Tests nur mit einem Prozess).
- Beschreibung/Auswirkung: Zwischen `spawn` und `AssignProcessToJobObject` läuft das Programm
  schon. Was es in dieser Zeit startet, gehört nicht zum Job und überlebt einen Abbruch. Praktisch
  ist das Fenster klein, weil beide Programme erst ihre Laufzeit laden. Scheitert die Zuordnung,
  steht das nur im Log; die Zusage „ends it and everything it started“ gilt dann nicht.
- Vorschlag: Prozess mit `CREATE_SUSPENDED` starten und nach der Zuordnung fortsetzen, oder
  `PROC_THREAD_ATTRIBUTE_JOB_LIST`. Ohne Job die Frage ablehnen oder sichtbar warnen. Ein Test mit
  einem Enkel, der sofort startet.

#### P6-N6 – Kleinigkeiten in Ablauf und Doku

- Datei:Zeile:
  - `app/src/commands.rs:479`: „the launcher shows it again after a reload of its page“. Der
    Launcher merkt sich die Gesprächsnummer nicht. Nach einem Neuladen der Seite ist die Ansicht
    weg, eine laufende Antwort läuft unsichtbar weiter.
  - `crates/ai/src/run.rs:30` und `:163-167`: Nach dem letzten Ereignis wartet `run` bis zu 5 s
    auf das Ende des Programms. Erst dann kommt `done`, so lange zeigt die Ansicht den Spinner.
  - `crates/ai/tests/fixtures/codex-answer.jsonl:2-3`: Der Mitschnitt enthält eine Warnung aus
    `C:\Users\me\.codex\config.toml`. Nach `docs/ai.md:91` und `SECURITY.md:57` wird diese Datei
    ausgelassen. Entweder stammt der Mitschnitt aus einem Lauf ohne `--ignore-user-config`, oder
    Codex liest die Datei trotzdem. `docs/ai.md:159` erklärt die Warnung, ohne den Widerspruch
    aufzulösen.
  - `docs/ai.md:47` und `SECURITY.md:52`: „empty working folder“ gilt nur ohne `ai.working_dir`.
    Ein eigener Ordner kann Projektdateien der Programme enthalten (`.claude/settings.json` mit
    Hooks, `.codex/`); `configuration.md` warnt nicht.
  - Mit `keep_sessions = false` verspricht die Doku, dass nichts geschrieben wird. Ob das Feature
    `memories` von Codex (ab Werk an) trotz `--ephemeral` Erinnerungen schreibt, ist nicht
    geprüft. Mit `-c features.memories=false` wäre es sicher.
- Vorschlag: Kommentar korrigieren oder die Gesprächsnummer in `sessionStorage` halten und nach
  dem Laden mit `ai_conversation` wiederherstellen. `done` senden, sobald das letzte Ereignis da
  ist, und das Programm danach im Hintergrund beenden. Den Mitschnitt mit dem aktuellen
  Befehl neu aufnehmen oder die Doku anpassen. Den Hinweis zum eigenen Arbeitsordner und zu
  `memories` ergänzen.

## Was nur mit einem echten Lauf zu prüfen ist

- Ob `--tools WebSearch` mit `--strict-mcp-config` in Claude Code 2.1.268 wirklich nur die
  Websuche lässt: Browser-Anbindung, Werkzeuge aus Plugins, Skills. Ob Hooks im Druckmodus
  laufen.
- Ob die Sandbox `read-only` von Codex 0.160.1 unter Windows ohne einmalige Einrichtung
  wirklich greift. Vorhanden sind `codex-command-runner.exe` und
  `codex-windows-sandbox-setup.exe` (eingeschränktes Token).
- Ob `features.<name>=false` die sechs Features wirksam abschaltet. Ob `--ignore-user-config` die
  Warnung zur `config.toml` unterdrückt (N6). Ob `memories` trotz `--ephemeral` schreibt. Ob
  `daemon_auto_start` einen schon laufenden App-Server des Nutzers benutzt, der dann außerhalb
  des Jobs und mit der Konfiguration des Nutzers arbeitet.
- Ob freigebende Ausführungsregeln die Sandbox umgehen (M3).
- Ob `wt.exe -d <ordner> <programm> --resume <id>` die Optionen hinter dem Programm an dieses
  weitergibt und nicht selbst auswertet.
- Ob die Formate der Mitschnitte noch denen der aktuellen Versionen entsprechen; die Parser
  sind nur gegen die Mitschnitte geprüft.
- Ob Chromium im WebView2 das SVG-Bild aus H1 tatsächlich lädt. jsdom belegt nur die Ausgabe des
  Filters; nach CSP (`img-src https:`) und Spezifikation ist das Laden zu erwarten.

## Was für 8.5 fehlt

1. **P6-H1:** Markdown-Filter ohne SVG/MathML und ohne Attribute, die laden oder navigieren.
   `img-src` des Launchers ohne `https:`, dazu eine Navigationssperre. Die drei `befund_`-Tests
   übernehmen.
2. **P6-M1:** Codex ohne Dateizugriff (Shell-Werkzeug aus) oder als ausdrückliche Einstellung,
   Standard aus. Die Doku nennt die Folge.
3. **P6-M2:** Züge über die Nummer des Backends zuordnen oder abgelehnte Rückfragen entfernen,
   mit Test.
4. **P6-M3:** `--ignore-rules` für beide Codex-Formen.
5. Die Reviewer-Tests in die regulären Suites übernehmen. N1 (`--no-chrome`), N2 und N4 sind
   klein und sollten mit erledigt werden.

## Reviewer-Tests

- `review-tests/phase-6-attempt-1.rs`, gehört nach `crates/ai/tests/review_phase6_v1.rs` (nutzt
  `CARGO_BIN_EXE_scry-ai-test-cli`): 9 Tests.
  - 4 `befund_`-Tests schlagen erwartungsgemäß fehl: M3, N1, N2, N3.
  - Es bestehen:
    - Fragen mit `--resume`, Anführungszeichen, Zeilenumbruch, `& | %PATH% ^ \` kommen
      wortgetreu hinter `--` an, auch als Rückfrage mit `--resume` davor.
    - Codex in `exec` und `exec resume`: schreibgeschützt, `approval_policy="never"`, ohne
      `config.toml`, nichts mit „danger“.
    - Sitzungs-IDs, die wie Optionen oder Shell-Text aussehen, werden nie weitergegeben (kein
      `--resume`, kein Terminal).
    - Eine Rückfrage während der Antwort bricht die alte ab; beide Züge haben den richtigen
      Zustand.
    - Ausschalten beim Neuladen lässt die laufende Antwort enden; danach wird die Rückfrage
      abgelehnt, ohne Zug im Backend (Ursache von M2).
- `review-tests/phase-6-attempt-1.test.ts`, gehört nach `ui/src/review/phase-6-attempt-1.test.ts`:
  9 Tests.
  - 6 `befund_`-Tests schlagen erwartungsgemäß fehl: H1 (drei), M2 (zwei), N4.
  - Es bestehen:
    - Strg+T öffnet während einer Antwort kein Terminal; Strg+C mit Auswahl im Feld kopiert
      nicht.
    - Esc bei laufender Antwort bricht ab (auch mit Tastenwiederholung nur einmal) und verlässt
      die Ansicht nicht.
    - `img`, Markdown-Bilder, `video`, `link`, `meta`, `iframe`, Formulare, `style` und
      HTML-Links mit `ping` sind gesperrt.
- Ausgeführt wurden beide Dateien als vorübergehende Kopien an den Zielorten, die wieder entfernt
  sind. Mit den Kopien waren `cargo clippy -p scry-ai --tests -- -D warnings`,
  `cargo fmt --all -- --check` und `npm run check` grün. Für H1 lief vorher eine vorübergehende
  Probe mit weiteren Vektoren, die ebenfalls entfernt ist.
- Die echten Programme wurden nur mit `--help`, `--version` und `codex features list`
  aufgerufen. Die App wurde nicht gestartet: Antwortansicht und Einstellungsseite sind mit
  Komponententests geprüft. Ein Probestart hätte ohne echte Fragen nichts Zusätzliches gezeigt.

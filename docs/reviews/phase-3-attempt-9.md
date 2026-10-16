# Review Phase 3 – Local sources (Versuch 9, Nachtrag, PowerShell/cmd in Warp)

**Note: 8.8 / 10** — BESTANDEN (Schwelle 8.5)

Geprüfter Stand: Branch `warp`, Commit `c5a80a4` („Warp after review round 1: one result per
command, cmd passed as typed, tab configs removed“). Behebung: `git diff d7c18d1 c5a80a4`
(5 Dateien, +641/−77). Gesamter Umfang des Nachtrags: `git diff main...warp`. Gegenstand:

- `crates/local/src/shell.rs`: Item-ID aus dem Befehl (`item_id`), Prüfung der ID in
  `execute`, neue cmd-Weitergabe `cmd.exe /d /s /c '<befehl>'`, Ablehnung von Steuerzeichen,
  abgelehnte Befehle mit Grund und Kopier-Aktion, neutraler Untertitel, Löschen der
  Tab-Konfiguration nach 30 s (Thread) und beim nächsten Lauf, Warp Preview.
- Doku: `docs/launcher.md`, `SECURITY.md`, `CHANGELOG.md`.
- Übernommene Reviewer-Tests: `app/tests/review_phase3_v8.rs`.

Auftrag des Auftraggebers: „ich will auch PS und cmd commands direkt aus der bar heraus starten
können. Das soll dann an warp weitergereicht werden“.

Geprüft ohne Warp zu starten, ohne `warp://`- oder `warppreview://`-Link und ohne Schreibzugriff
auf Warps echten Ordner (dort nur gelesen: Dateinamen und die Schlüssel einer von Warp selbst
geschriebenen Tab-Konfiguration, zum Abgleich des Formats). Die erzeugten cmd-Zeilen liefen in
`powershell.exe -NoProfile` (Windows PowerShell 5.1.26100) mit `echo`, `where.exe` und einer
Batch-Datei mit `echo` im Temp-Ordner, zum Vergleich dieselben Befehle direkt in cmd (als
Batch-Datei). PowerShell 7 ist auf dem Prüfrechner nicht installiert.

## Zusammenfassung

Beide Mittel-Befunde sind behoben, die Niedrig-Befunde bis auf Reste auch.

- **M1 behoben.** Die ID eines Ergebnisses ist `run/<hash>` aus Shell und Befehl
  (`shell.rs:176-181`). `execute` prüft, dass die ID zum Befehl in `args` passt
  (`shell.rs:437-441`). Damit binden Cache, Ausführung und Bestätigungs-Token an den
  angezeigten Befehl. Die übernommenen Engine-Tests (`m1_…`) sind grün. Der Reviewer-Test
  `ein_token_gilt_nur_fuer_seinen_befehl` zeigt zusätzlich: Ein Token für „Get-Process“ führt
  „Stop-Computer“ nicht aus und ist danach verbraucht. Seiteneffekte gibt es keine: Die Quelle
  ist `transient`, es entsteht weder Verlauf noch Frecency. `DefaultHasher` ist nur innerhalb
  eines Prozesses stabil, mehr wird nicht gebraucht. 64 Bit reichen gegen zufällige
  Kollisionen.
- **M2 weitgehend behoben.** In der Zeichenkette in einfachen Anführungszeichen ist für
  PowerShell nur das Anführungszeichen besonders, und `'`, `‘`, `’`, `‚`, `‛` werden alle
  verdoppelt. Gemessen ohne Ausbruch: `’; Write-Error …; ’` kommt als Text bei cmd an, ohne
  Fehlerausgabe. Treu gemessen sind:
  - `^|`, `|`, `&`, `^& ^< ^> ^^`, `%VAR%` (undefinierte bleiben stehen), `$`, Backtick,
    `$( )`, `@`, `--%`;
  - ein abschließender `\`, auch in Anführungszeichen;
  - `\"`, ein offenes `"`, `"a b"x`;
  - ein Programm ganz in Anführungszeichen, auch mit Argument in Anführungszeichen;
  - typografische Zeichen (`‘ ’ ‚ ‛ “ ” –`).

  Es bleibt eine seltene Form, die cmd falsch bekommt: Der Befehl beginnt mit `"`, und außerhalb
  von Anführungszeichen steht kein Leerzeichen (P3v9-N1).
- **N1, N2, N4, N5, N6 behoben.** Ein abgelehnter Befehl erscheint mit Grund und „Text
  kopieren“. Der Untertitel lautet „PowerShell · Warp“. Die Doku zu Keywords, Audit-Log und
  Rückfrage ist richtig. Steuerzeichen werden abgelehnt, einschließlich C1 (U+0085, U+009B).
  U+2028 bleibt erlaubt, PowerShell liest es als Leerraum, nicht als Zeilenende (gemessen).
- **N3 weitgehend, N7 weitgehend.** Die Datei geht nach 30 s; scheitert der Aufruf, sofort
  (Reviewer-Test). Endet Scry vorher, bleibt sie bis zum nächsten Lauf. Ein Aufräumen beim
  Start gibt es nicht (Rest, siehe unten). Warp Preview wird erkannt, hat aber keinen Test.

## Prüfläufe

| Prüfung | Ergebnis |
|---|---|
| `cargo fmt --all -- --check` | grün |
| `cargo clippy --workspace --all-targets -- -D warnings` | grün |
| `cargo test --workspace` | grün im ersten Lauf: 947 bestanden, 0 fehlgeschlagen, 12 ignoriert (66 Ergebniszeilen inkl. Doc-Tests), darunter `app/tests/review_phase3_v8.rs` (12 Tests). Kein Zeitausfall in `scry-integrations`. |
| `ui/`: `npm run check` | grün (4515 Dateien, 0 Fehler, 0 Warnungen) |
| `ui/`: `npm test` | grün: 35 Dateien, 284 Tests |
| Reviewer-Tests `review-tests/phase-3-attempt-9.rs` (vorübergehend als `app/tests/review_phase3_v9.rs`) | 8 Gegenproben grün, 2 `befund_`-Tests rot wie erwartet; `clippy -D warnings` und `rustfmt` grün. Die Kopie ist wieder entfernt. |
| Handmessung in `powershell.exe` 5.1 | 30 Befehle, Ergebnis wie oben; der vorgeschlagene Fix für N1 (Leerzeichen anhängen, sobald der Befehl mit `"` beginnt) macht beide `befund_`-Fälle grün |

## Kriterien

| Kriterium | Gewicht | Note | Begründung |
|---|---|---|---|
| Korrektheit & Robustheit | 30 % | 8.8 | „angezeigt = ausgeführt“ gilt, auch für die Bestätigung. Die cmd-Weitergabe ist für alle üblichen Formen treu, breit gemessen. Abzug: Befehle, die mit `"` beginnen und außerhalb der Anführungszeichen kein Leerzeichen haben, verlieren ihre äußeren Anführungszeichen (N1). Eine Datei bleibt liegen, wenn Scry innerhalb von 30 s endet und danach nichts mehr läuft. |
| Feature-Vollständigkeit | 20 % | 9.0 | PowerShell und cmd aus der Leiste, an Warp oder Warp Preview, abgelehnte Befehle mit Grund und Kopieren, Keyword änderbar, Rückfrage über `confirm = "changes"`. |
| Sicherheit | 15 % | 8.8 | Ergebnis, Ausführung und Token sind an den Befehl gebunden. Kein Ausbruch aus der Zeichenkette, auch nicht mit typografischen Anführungszeichen, gemessen. Steuerzeichen sind abgelehnt, das Audit-Log ist dokumentiert. Kleine Reste: eine liegengebliebene Tab-Konfiguration (Rest N3); bidirektionale Steuerzeichen (U+202E) werden nicht abgelehnt (N3). In der Form aus N1 kann cmd einen Pfad mit Leerzeichen am ersten Leerzeichen trennen (`C:\Program` …). |
| Testqualität & Abdeckung | 15 % | 8.5 | Engine-Tests übernommen, die cmd-Weitergabe echt ausgeführt, der Provider prüft die ID. Es fehlen Tests für die Erkennung von Warp Preview, für das Löschen nach der Frist (keine Naht für die Verzögerung), für die Verdopplung der typografischen Anführungszeichen in den regulären Suiten und für das angehängte Leerzeichen an sich (nur über den übernommenen v8-Test) (N2). |
| Codequalität & Architektur | 10 % | 9.0 | Klein, klar, die Kommentare erklären das Warum (Quoting von PowerShell, `/s`, `/d`). `Terminal` bleibt die Naht, die Fachlogik ist ohne Fenster testbar. |
| Dokumentation | 10 % | 8.5 | Richtig zu Keywords, Audit-Log, Rückfrage, Startordner, Warp Preview und `$PSNativeCommandArgumentPassing`. Abzüge: „cmd gets the line as typed“ gilt nicht für die Form aus N1. Der Ordner von Warp Preview fehlt. Das Fehlerbild bei Git Bash oder WSL als Shell in Warp ist nicht beschrieben (N3). |

Gewichtete Rechnung: 0.30 × 8.8 + 0.20 × 9.0 + 0.15 × 8.8 + 0.15 × 8.5 + 0.10 × 9.0 + 0.10 × 8.5
= 2.64 + 1.80 + 1.32 + 1.275 + 0.90 + 0.85 = **8.785 ≈ 8.8**.

## Status der Befunde aus Versuch 8

| Befund | Status | Beleg |
|---|---|---|
| P3v8-M1 (Ausführung nicht an den angezeigten Befehl gebunden) | behoben | `shell.rs:176-181`, `:393`, `:437-441`; übernommene `m1_…`-Tests grün; Reviewer-Tests `ein_token_gilt_nur_fuer_seinen_befehl`, `die_id_bindet_shell_und_befehl` |
| P3v8-M2 (`--%` nicht treu) | weitgehend behoben | `shell.rs:86-103`; übernommene `m2_…`-Tests grün; Reviewer-Tests `cmd_weitergabe_ist_treu`, `cmd_programm_ganz_in_anfuehrungszeichen`, `typografische_anfuehrungszeichen_brechen_nicht_aus`. Rest: P3v9-N1 |
| P3v8-N1 (abgelehnte Befehle unsichtbar) | behoben | `shell.rs:407-416`; übernommener `n1_…`-Test, Reviewer-Test `abgelehnter_befehl_nur_kopierbar` |
| P3v8-N2 (Untertitel im Nur-Lesen-Modus) | behoben | `shell.rs:391-395`; übernommener `n2_…`-Test |
| P3v8-N3 (Tab-Konfigurationen bleiben liegen) | weitgehend behoben | `shell.rs:326-343`: 30 s, sofort bei gescheitertem Aufruf (Reviewer-Test `warp_entfernt_die_datei_wenn_der_aufruf_scheitert`); Doku richtig. Rest: kein Aufräumen beim Start, siehe P3v9-N3 |
| P3v8-N4 (Keywords) | behoben | `docs/launcher.md:162-165` |
| P3v8-N5 (Steuerzeichen) | behoben | `shell.rs:148`; Reviewer-Test `steuerzeichen_werden_abgelehnt` (C0, DEL, C1) |
| P3v8-N6 (Datenschutz Audit-Log) | behoben | `SECURITY.md:29-30`, `docs/launcher.md:183-185` (90 Tage stimmt mit `crates/config/src/model.rs:291`) |
| P3v8-N7 (Kleinigkeiten) | weitgehend behoben | Warp Preview `shell.rs:246-267`, Startordner und Rückfrage in der Doku; Shell-Voraussetzung als Satz, Fehlerbild fehlt (P3v9-N3) |

## Status der offenen Punkte von Phase 3

Der Commit berührt keinen der älteren offenen Punkte. Unverändert offen (alle Niedrig): P3v7-N1,
P3v5-N1, P3v5-N2, Rest von P3v4-N2, P3v3-N4 (Wortlaut siehe Versuch 8).

## Neue Befunde

### Niedrig

**P3v9-N1 – Ein cmd-Befehl, der mit `"` beginnt und außerhalb der Anführungszeichen kein
Leerzeichen hat, verliert sein erstes und letztes Anführungszeichen.** `shell.rs:97`: Das
Leerzeichen wird nur angehängt, wenn der Befehl mit `"` beginnt **und** endet. Windows
PowerShell setzt ein Argument nur in Anführungszeichen, wenn außerhalb von Anführungszeichen
Leerraum steht. Fehlt der, kommt `"…"/?` oder `"…"&ver` ungeschützt bei `cmd /s` an. cmd nimmt
dann das erste und das letzte `"` weg. Gemessen:

- `"C:\Windows\System32\where.exe"/?`: cmd meldet „Der Befehl
  "C:\Windows\System32\where.exe/?" ist entweder falsch geschrieben …“. Direkt in cmd zeigt
  derselbe Befehl die Hilfe.
- `"…\a b\t.bat"&echo.danach`: cmd sucht das Programm `…\a`, nur „danach“ erscheint. Direkt
  in cmd laufen beide Teile.

Die Form ist selten, meist folgt ein Argument mit Leerzeichen. Für einen Pfad mit Leerzeichen
heißt sie aber, dass cmd am ersten Leerzeichen trennt. Bei `"C:\Program Files\…"…` würde so
`C:\Program` gesucht, das klassische Muster ungequoteter Pfade. Die Doku sagt „cmd gets the line
as typed“ (`shell.rs:11-12`, `docs/launcher.md:173`, `CHANGELOG.md:10`).

Reviewer-Tests: `befund_n1_programm_in_anfuehrungszeichen_ohne_leerzeichen_danach`,
`befund_n1_pfad_mit_leerzeichen_und_und_zeichen`. Vorschlag, gemessen: das Leerzeichen
anhängen, sobald der Befehl mit `"` beginnt. Dann macht PowerShell aus jeder solchen Zeile ein
Argument in Anführungszeichen, und beide Tests werden grün. Übrig bleibt ein Befehl mit `"` am
Anfang und einer ungeraden Zahl von `"`; den kann man ablehnen oder dokumentieren.

**P3v9-N2 – Testlücken der Behebung.**

- `Warp::new` (`shell.rs:246-267`) hat keinen Test: Wahl von Warp Preview und Schema
  `warppreview`. Der Ordner kommt fest aus `APPDATA`, eine Naht für Tests fehlt.
- Das Löschen nach `REMOVE_AFTER` (`shell.rs:328-343`) ist nicht getestet; die Verzögerung
  lässt sich nicht einstellen. Den Sofortfall deckt jetzt nur der Reviewer-Test
  `warp_entfernt_die_datei_wenn_der_aufruf_scheitert` ab.
- Die Verdopplung von `‘ ’ ‚ ‛` und das angehängte Leerzeichen haben keinen eigenen Modultest;
  geprüft sind sie nur über die Reviewer-Tests.

**P3v9-N3 – Kleinigkeiten.**

- Rest von P3v8-N3: Endet Scry innerhalb von 30 s nach einem Lauf (Beenden, Neustart,
  Absturz) und läuft danach kein Befehl mehr, bleibt die Datei in Warps „+“-Menü. Ein Aufruf
  von `clean` beim Start der Quelle wäre billig. Ungeprüft bleibt, ob 30 s reichen, wenn Warp
  kalt startet und vor dem Link einen Dialog zeigt (Update, Anmeldung). Danach fände Warp die
  Datei nicht mehr.
- Tab bleibt erlaubt (`shell.rs:148`). Die eigene Begründung für die Ablehnung („would reach
  the terminal as a key“, `shell.rs:116`) gilt für Tab genauso, falls Warp den Befehl als
  Eingabe an die Shell gibt (dort wäre es eine Vervollständigung). Nicht messbar ohne Warp. Tab
  durch ein Leerzeichen ersetzen oder ablehnen.
- Bidirektionale Steuerzeichen (U+202A–U+202E, U+2066–U+2069, Kategorie Cf) werden nicht
  abgelehnt. Ein eingefügter Befehl kann im Launcher anders aussehen, als er läuft.
- Doku: Der Ordner von Warp Preview (`%APPDATA%\warp\WarpPreview\data\tab_configs`) fehlt in
  `docs/launcher.md:167`. Was passiert, wenn in Warp Git Bash oder WSL als Shell eingestellt
  ist, steht nicht da (aus P3v8-N7).
- Nicht gemessen, da PowerShell 7 fehlt: Ob `pwsh` im Legacy-Modus (für `cmd.exe` auch unter
  `Windows`) abschließende `\` vor dem schließenden Anführungszeichen verdoppelt. Dann käme
  `cmd echo a b\` als `a b\\` an. Ein Test, der sich ohne `pwsh` überspringt, würde das klären.

## Reviewer-Tests

`review-tests/phase-3-attempt-9.rs`, Ziel `app/tests/review_phase3_v9.rs`. Die Tests zur
Weitergabe an cmd laufen nur unter Windows und rufen `powershell.exe -NoProfile` bzw. `cmd.exe`
mit `echo`, `where.exe` und einer Batch-Datei mit `echo` im Temp-Ordner auf.

| Test | Ergebnis | Belegt |
|---|---|---|
| `befund_n1_programm_in_anfuehrungszeichen_ohne_leerzeichen_danach` | rot | N1 (`"…where.exe"/?`) |
| `befund_n1_pfad_mit_leerzeichen_und_und_zeichen` | rot | N1 (`"…\a b\t.bat"&echo.danach`) |
| `cmd_weitergabe_ist_treu` | grün | `\` am Ende, `\"`, `^\|`, `^& ^< ^> ^^`, `$`, Backtick, `--%`, `''`, offenes `"` |
| `cmd_programm_ganz_in_anfuehrungszeichen` | grün | angehängtes Leerzeichen, Programm und Argument in Anführungszeichen |
| `typografische_anfuehrungszeichen_brechen_nicht_aus` | grün | kein Ausbruch mit `’`, Zeichen kommen unverändert an |
| `steuerzeichen_werden_abgelehnt` | grün | C0, DEL, C1; Tab und U+2028 erlaubt |
| `die_id_bindet_shell_und_befehl` | grün | ID gleich über Instanzen, verschieden je Shell und Befehl |
| `ein_token_gilt_nur_fuer_seinen_befehl` | grün | Token bindet den Befehl, einmalig |
| `abgelehnter_befehl_nur_kopierbar` | grün | sichtbar mit Grund, nur Kopieren, `run` unbekannt |
| `warp_entfernt_die_datei_wenn_der_aufruf_scheitert` | grün | Sofortlöschung bei gescheitertem Aufruf |

## Offene Punkte

Bestanden; kein weiterer Nachtrags-Review nötig. Offen (Politur): P3v9-N1 bis N3, dazu die
älteren Punkte von Phase 3 (siehe oben). Die Reviewer-Tests sind in die regulären Suiten zu
übernehmen.

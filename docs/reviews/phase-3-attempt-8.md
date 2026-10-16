# Review Phase 3 – Local sources (Versuch 8, Nachtrag, PowerShell/cmd in Warp)

**Note: 7.9 / 10** — NICHT BESTANDEN (Schwelle 8.5)

Geprüfter Stand: Branch `warp`, Commit `39c784a` („PowerShell and cmd commands from the
launcher, run in a new tab of Warp“), ein Commit auf `main` = `392cf1f`. Diff: `git diff
main...warp` (8 Dateien, +631/−2). Gegenstand:

- `crates/local/src/shell.rs` (586 Zeilen, neu): Quellen `powershell` (Keyword `ps`) und `cmd`
  (Keyword `cmd`), Prüfung des Befehls, TOML der Tab-Konfiguration, `Warp` als `Terminal`
  (Datei nach `tab_configs`, `warp://tab_config/<name>` über die Plattform, Aufräumen),
  `ShellProvider`.
- Verdrahtung: `crates/local/src/lib.rs`, `app/src/sources.rs`, `app/src/reload.rs`.
- Doku: `docs/launcher.md`, `CHANGELOG.md`, `SECURITY.md`. Test: `ui/src/settings/rules.test.ts`.

Auftrag des Auftraggebers: „ich will auch PS und cmd commands direkt aus der bar heraus starten
können. Das soll dann an warp weitergereicht werden“.

Geprüft ohne Warp zu starten und ohne `warp://`-Link: Engine-Tests mit aufzeichnendem
`Terminal`, der Warp-Weg mit Temp-Ordner und `RecordingPlatform`. Die erzeugte cmd-Zeile wurde
in `powershell.exe -NoProfile` ausgeführt (nur `echo` und `where.exe`). Grundlage für Warp: die
offizielle Doku zu Tab-Konfigurationen und zum URI-Schema.

## Zusammenfassung

Der Auftrag ist im Kern erfüllt und sauber gebaut. `ps <befehl>` zeigt ein Ergebnis, Enter
schreibt eine Tab-Konfiguration und öffnet sie in Warp. In Ordnung:

- **Nur mit Keyword.** Ohne Keyword liefert der Provider nichts, auch mit `global = true` und
  als Ersatzsuche (`search.fallback = "ps"`); `cmd` allein startet weiter die App, `psX` ist
  kein Keyword (Reviewer-Test `ohne_keyword_nie_ein_befehl`).
- **TOML.** `toml_string` maskiert `"`, `\`, Tab und alle Steuerzeichen (`\uXXXX`). Gegenprobe
  mit einem echten Parser (Python `tomllib`) und einem Decoder nach TOML 1.0 im Reviewer-Test:
  Anführungszeichen, Backslashes, `'''`/`"""`, `#`, `[ ]`, NUL, BEL, ESC, DEL, U+0085,
  U+2028, Emoji und Umlaute kommen unverändert an, in `name`, `title` und `commands`.
- **Prüfung und Warp-Parameter.** Einzeilig, ≤ 4000 Zeichen, kein `{{`; die Ausführung prüft
  `args` noch einmal. Der Dateiname ist nur Zeit und Zähler, keine Eingabe gelangt in den
  `warp://`-Link.
- **Nur-Lesen, Audit, „zuletzt“.** Im Nur-Lesen-Modus fehlt „In Warp ausführen“ und die
  Ausführung wird abgelehnt. Der Lauf steht vor dem Start im Audit-Log (Titel = Befehl); ohne
  schreibbares Audit-Log läuft nichts. `transient` wirkt, nichts erscheint unter „zuletzt“.
- **Aufräumen.** Nur `scry-run-*.toml`, nur älter als 60 s. Eine frische Datei, die Warp
  vielleicht noch nicht gelesen hat, bleibt auch beim nächsten Lauf; fremde Dateien bleiben.
- **Ohne Warp.** Fehlt der Ordner, sagt der Launcher „Warp wurde nicht gefunden“.
- **Projektregeln.** Kein `unwrap`/`expect` außerhalb der Tests, keine Modellnamen, keine
  internen Hostnamen.

Durchgefallen ist der Stand an zwei Stellen:

- **M1:** Ausgeführt wird nicht sicher der angezeigte Befehl. Jedes Ergebnis heißt `run`, die
  Engine nimmt, was zuletzt unter `powershell:run` im Cache liegt. Das gilt auch für eine
  Bestätigung.
- **M2:** `cmd.exe --% /c` reicht cmd-Befehle nicht „unverändert“ weiter. `^|` lässt den Rest
  in PowerShell laufen. Ein Programm und ein Argument, beide in Anführungszeichen, findet cmd
  nicht. Gemessen.

## Prüfläufe

| Prüfung | Ergebnis |
|---|---|
| `cargo fmt --all -- --check` | grün |
| `cargo clippy --workspace --all-targets -- -D warnings` | grün |
| `cargo test --workspace` | grün im ersten Lauf: 935 bestanden, 0 fehlgeschlagen, 12 ignoriert (65 Ergebniszeilen inkl. Doc-Tests), darunter 6 neue Tests in `shell.rs`. Kein Zeitausfall in `scry-integrations`. |
| `ui/`: `npm run check` | grün (4515 Dateien, 0 Fehler, 0 Warnungen) |
| `ui/`: `npm test` | grün: 35 Dateien, 284 Tests |
| Reviewer-Tests `review-tests/phase-3-attempt-8.rs` (vorübergehend als `app/tests/review_phase3_v8.rs`) | 6 Gegenproben grün, 6 `befund_`-Tests rot wie erwartet; `clippy -D warnings` und `rustfmt` grün. Die Kopie ist wieder entfernt. |

## Kriterien

| Kriterium | Gewicht | Note | Begründung |
|---|---|---|---|
| Korrektheit & Robustheit | 30 % | 7.5 | Normalfall richtig, TOML einwandfrei, Aufräumen ohne Rennen. Die Ausführung hängt am Cache-Stand statt am angezeigten Ergebnis (M1). cmd-Befehle mit maskiertem Pipe-Zeichen oder mit Programm und Argument in Anführungszeichen laufen falsch (M2). Abgelehnte Befehle verschwinden ohne Grund (N1). |
| Feature-Vollständigkeit | 20 % | 8.5 | PowerShell und cmd aus der Leiste, weitergereicht an Warp, Kopieren als zweite Aktion, Keyword änderbar. cmd nur eingeschränkt (M2), die Meldungen zu abgelehnten Befehlen erreichen den Nutzer nicht (N1). |
| Sicherheit | 15 % | 8.0 | Nur mit Keyword, kein Weg über die Ersatzsuche, Nur-Lesen und Audit wirken, keine Eingabe im Link. Abzüge: Bestätigung und Ausführung sind nicht an den Befehl gebunden (M1); Teile eines cmd-Befehls laufen in PowerShell (M2); liegengebliebene Tab-Konfigurationen sind ein Klick zum erneuten Ausführen (N3); Steuerzeichen gehen an das Terminal (N5); Befehle mit Geheimnissen liegen 90 Tage im Klartext im Audit-Log, ohne Hinweis (N6). |
| Testqualität & Abdeckung | 15 % | 7.5 | Gute Modultests für Prüfung, TOML, Datei und Link, Provider. Es fehlt jeder Test über die Engine (der hätte N1 und M1 gezeigt) und jeder Test der Weitergabe an cmd. |
| Codequalität & Architektur | 10 % | 8.5 | Klein, klar, gut kommentiert; `Terminal` als Naht ist richtig, Fachlogik ohne Fenster testbar. Die konstante Item-ID ist der Entwurfsfehler hinter M1. |
| Dokumentation | 10 % | 7.5 | Ausführlich, aber an vier Stellen falsch oder lückenhaft: „quotes, & and the pipe reach cmd unchanged“ (M2), „removes … a minute later“ (N3), Keyword „`>` for example“ (N4), Datenschutz des Audit-Logs (N6). |

Gewichtete Rechnung: 0.30 × 7.5 + 0.20 × 8.5 + 0.15 × 8.0 + 0.15 × 7.5 + 0.10 × 8.5 + 0.10 × 7.5
= 2.25 + 1.70 + 1.20 + 1.125 + 0.85 + 0.75 = **7.875 ≈ 7.9**.

## Status der offenen Punkte von Phase 3

Der Commit berührt keinen der offenen Punkte. Unverändert offen (alle Niedrig):

- P3v7-N1: eine gesetzte `files.instance`, die nicht läuft, fällt still auf die Standardinstanz
  zurück; Tests mit `set_instance` ohne Stand-in fragen das echte Everything; die Kappung hat
  keinen Test.
- P3v5-N1: SQLite-Journale und rotierte Protokolle in einem zusätzlichen Ordner lassen die
  Anwendungsliste weiter neu lesen.
- P3v5-N2: Kleinigkeiten (`vault-duplicate` ohne Test in `scry-config`, doppelte
  Normalisierung, Text der Warnung, `CHANGELOG.md`).
- Rest von P3v4-N2 (englische Formmeldung) und P3v3-N4 (quadratische Reparaturschleife).

P3v6-N1 ist laut Nachtrag Phase 5, Versuch 3 behoben.

## Neue Befunde

### Mittel

**P3v8-M1 – Ausgeführt wird der zuletzt zwischengespeicherte Befehl, nicht der angezeigte.**
`crates/local/src/shell.rs:316` gibt jedem Ergebnis die ID `run`, aus der die Engine
`powershell:run` bzw. `cmd:run` macht. `cache_items` (`crates/core/src/engine.rs:1173`)
überschreibt den Eintrag mit jeder neuen Suche. `execute` sucht nur nach der ID
(`engine.rs:542`) und nimmt `args` aus dem Cache-Eintrag (`engine.rs:588`). Die Oberfläche
schickt bei Enter die ID des Ergebnisses, das sie gerade zeigt (`Launcher.svelte:229`).

- Liegt im Cache schon eine neuere Suche, die die Liste noch nicht zeigt, läuft deren Befehl.
  Das passiert beim Weitertippen und Enter in dem Moment, in dem das Update unterwegs ist.
  Reviewer-Test `befund_m1_ausgefuehrt_wird_der_angezeigte_befehl`: angezeigt „Get-Process“,
  ausgeführt „Stop-Computer“.
- Mit `confirm = "changes"` gilt das Token für `powershell:run` + `run`, nicht für den Befehl
  im Text der Rückfrage (`engine.rs:521` bindet an Item und Aktion). Reviewer-Test
  `befund_m1_die_bestaetigung_gilt_dem_erfragten_befehl`: gefragt nach „Get-Process“,
  ausgeführt „Stop-Computer“. In der Oberfläche setzt Tippen die Rückfrage zurück, das enge
  Fenster bleibt.
- Bei anderen Quellen bezeichnet eine ID immer dasselbe Ziel, ein veraltetes Ergebnis führt
  nur das angezeigte aus. Für eine Quelle, die beliebige Befehle ohne Rückfrage startet
  (`Risk::Change`, Standard `confirm = "dangerous"`), muss „angezeigt = ausgeführt“ sicher
  gelten.

Vorschlag: die ID aus dem Befehl ableiten (z. B. `run/<hash>`), dann bindet der Cache, der drei
Generationen hält, ID, Befehl und Bestätigung aneinander. Dazu ein Test über die Engine.

**P3v8-M2 – `cmd.exe --% /c <befehl>` reicht cmd-Befehle nicht unverändert weiter.**
`shell.rs:74`. Doku: `shell.rs:10-11` („quotes, `&` and `|` mean what they mean in cmd“),
`docs/launcher.md:165-166` („so that quotes, `&` and `|` reach cmd unchanged“), `CHANGELOG.md`.
In `powershell.exe` 5.1 gemessen:

- **`|` beendet `--%`.** Das gilt für jedes `|` außerhalb von Anführungszeichen. Der Teil
  danach läuft als PowerShell. `cmd echo a^|b` (in cmd ein wörtliches `|`) führt `b` als
  PowerShell-Befehl aus. Reviewer-Test `befund_m2_ein_maskiertes_pipe_zeichen_bleibt_bei_cmd`:
  „Die Benennung "b" wurde nicht … erkannt“. Auch `cmd dir | sort` sortiert mit PowerShells
  `Sort-Object` (Alias `sort`) statt mit `sort.exe`. Nach dem `|` gelten PowerShells `&`,
  `||` und `>`. Damit läuft ein Teil eines cmd-Befehls in einer anderen Shell.
- **Anführungszeichen um Programm und Argument.** `cmd "C:\…\where.exe" "cmd.exe"` scheitert.
  `cmd /c` ohne `/s` entfernt das erste und das letzte Anführungszeichen, sobald mehr als zwei
  vorkommen. cmd meldet „Der Befehl ""C:\Windows\System32\where.exe" "cmd.exe"" ist entweder
  falsch geschrieben …“. Reviewer-Test
  `befund_m2_programm_und_argument_in_anfuehrungszeichen`. Das ist der übliche Fall
  `"C:\Program Files\…\x.exe" "arg"`.
- **Gegenprobe, besteht.** `&`, `|` in Anführungszeichen und `%VAR%` verhalten sich wie in
  cmd. PowerShell setzt `%VAR%` in `--%` selbst ein, undefinierte bleiben stehen, wie in cmd.
  Test: `cmd_und_zeichen_in_anfuehrungszeichen_und_variablen_wie_in_cmd`.

Hinweise zur Behebung, gemessen:

- `cmd.exe --% /d /s /c ""<befehl>""` löst den Fall mit den Anführungszeichen. Die äußeren
  Anführungszeichen kehren aber PowerShells Zählung um: Ein `|` in Anführungszeichen beendet
  `--%` dann.
- Den Befehl in einer Umgebungsvariablen zu übergeben, mit `$env:SCRY_CMD = '<…>'` und
  `cmd.exe /d /s /c '%SCRY_CMD%'`, reicht `^|`, `&`, `|` und die Anführungszeichen richtig
  weiter. Dann setzt cmd aber `%VAR%` im Befehl nicht mehr ein, weil cmd nur einmal ersetzt.
  Für PowerShells Zeichenkette in einfachen Anführungszeichen sind `'` und auch `‘ ’ ‚ ‛` zu
  verdoppeln.
- Ist keine Weitergabe ganz treu, ist ehrlich auch gut: die nicht unterstützten Formen
  ablehnen und mit Grund zeigen, und die Doku richtigstellen.

### Niedrig

**P3v8-N1 – Abgelehnte Befehle verschwinden ohne Grund.** `shell.rs:336` liefert für `{{`,
mehrere Zeilen oder mehr als 4000 Zeichen ein Ergebnis ohne Aktion, mit dem Grund als
Untertitel. `rank_batch` verwirft Ergebnisse ohne Aktion (`engine.rs:1118`). Der Nutzer sieht
nichts, die Texte von `Refusal::text` erreichen ihn nie. Der Modultest
`refused_commands_offer_no_run_and_are_refused_when_run` prüft nur den Provider. Reviewer-Test
`befund_n1_ein_abgelehnter_befehl_nennt_den_grund`. Vorschlag: „Befehl kopieren“ als Aktion
behalten oder eine harmlose `SetQuery`-Aktion; dazu ein Engine-Test.

**P3v8-N2 – Im Nur-Lesen-Modus verspricht der Untertitel „ausführen“, Enter kopiert.** Der
Untertitel bleibt „In Warp mit PowerShell ausführen“ (`shell.rs:317-324`), die erste Aktion
ist dann „Befehl kopieren“. Doku: „it is hidden in read-only mode“ trifft nur die Aktion.
Reviewer-Test `befund_n2_nur_lesen_verspricht_kein_ausfuehren`. Der Provider kennt den Modus
nicht; der Untertitel sollte neutral sein, oder die Engine den Hinweis setzen.

**P3v8-N3 – Tab-Konfigurationen bleiben bis zum nächsten Lauf liegen, auch für immer.**
`clean` läuft nur in `Warp::run` (`shell.rs:254`). Nach dem letzten Befehl bleibt dessen
Datei in Warps Ordner liegen. Sie steht als „Scry: <befehl>“ in Warps „+“-Menü, laut Doku von
Warp mit „Make default“. Ein Klick führt den Befehl erneut aus, ohne Scry, Audit und
Nur-Lesen. Der Befehlstext liegt dort im Klartext. `docs/launcher.md:163` sagt „it removes its
own tab configs a minute later“, das stimmt nicht; der Modulkommentar (`shell.rs:13-14`) ist
richtig. Vorschlag: zusätzlich beim Start und beim Beenden von Scry aufräumen, oder nach einer
Frist einmal nachfassen; die Doku angleichen.

**P3v8-N4 – Keywords.**

- `docs/launcher.md:172` schlägt `>` als Keyword vor. `>` gehört Scrys eigenen Befehlen
  (`app/src/builtin.rs:160`). Beide Quellen würden gefragt, `> settings` böte dann auch
  „settings“ als PowerShell-Befehl an.
- `ps` und `cmd` schlucken jetzt Suchen wie „ps remote play“ (App „PS Remote Play“) oder „cmd
  prompt“. Daraus wird ein Befehl, die App erscheint nicht mehr. Das gehört in die Doku oder
  in das CHANGELOG.

**P3v8-N5 – Steuerzeichen werden nicht abgelehnt.** `check_command` (`shell.rs:107`) lehnt
nur `\r` und `\n` ab. Andere Steuerzeichen gehen über die TOML-Maskierung an Warp und das
Terminal und stehen im Namen im „+“-Menü: ESC, NUL, BEL, Ctrl-C (U+0003), U+0085 aus einer
Einfügung. Vorschlag: alle Steuerzeichen außer Tab ablehnen, U+2028/U+2029 auch.

**P3v8-N6 – Datenschutz des Befehlstexts nicht beschrieben.** Der Befehl landet als
`item_title` im Audit-Log (Reviewer-Test `audit_log_mit_befehl_und_nicht_zuletzt`, Beispiel
`net use … /user:me geheim`). Er bleibt dort 90 Tage im Klartext (`audit_retention`) und ist
in den Einstellungen zu sehen. Dazu kommt die Datei in Warps Ordner (N3) und Warps eigener
Verlauf. `docs/launcher.md` sagt „recorded in the audit log (with the command)“. `SECURITY.md`
sagt nicht, dass Geheimnisse in einem Befehl dort im Klartext bleiben. Das Verhalten ist
vertretbar, wie bei PSReadLine; es fehlt der Hinweis.

**P3v8-N7 – Kleinigkeiten.**

- Warps Shell wird als PowerShell vorausgesetzt (`docs/launcher.md:166`). Stellt der Nutzer in
  Warp Git Bash oder WSL ein, laufen beide Quellen falsch. Tab-Konfigurationen kennen `shell`
  je Pane; die Doku von Warp nennt `pwsh`, `powershell` ist nicht belegt. Mindestens eine
  Prüfung oder ein Satz zum Fehlerbild fehlt.
- Warp Preview (`%APPDATA%\warp\WarpPreview\…`) wird nicht gefunden. Das steht nur im Code
  (`shell.rs:201`), nicht in der Doku.
- Ohne `directory` startet die Pane in Warps Standardordner. Das ist nicht beschrieben.
- `Risk::Change` für beliebige Befehle heißt beim Standard `confirm = "dangerous"`: keine
  Rückfrage, auch für `Remove-Item -Recurse`. Das passt zum Auftrag („direkt starten“), sollte
  aber in der Doku stehen, mit dem Hinweis auf `confirm = "changes"`.

## Reviewer-Tests

`review-tests/phase-3-attempt-8.rs`, Ziel `app/tests/review_phase3_v8.rs`. Die Tests zur
Weitergabe an cmd laufen nur unter Windows und rufen `powershell.exe -NoProfile` mit `echo` und
`where.exe` auf.

| Test | Ergebnis | Belegt |
|---|---|---|
| `befund_m1_ausgefuehrt_wird_der_angezeigte_befehl` | rot | M1 |
| `befund_m1_die_bestaetigung_gilt_dem_erfragten_befehl` | rot | M1 (Bestätigung) |
| `befund_m2_ein_maskiertes_pipe_zeichen_bleibt_bei_cmd` | rot | M2 (maskiertes Pipe-Zeichen) |
| `befund_m2_programm_und_argument_in_anfuehrungszeichen` | rot | M2 (Anführungszeichen) |
| `befund_n1_ein_abgelehnter_befehl_nennt_den_grund` | rot | N1 |
| `befund_n2_nur_lesen_verspricht_kein_ausfuehren` | rot | N2 (Gegenprobe Nur-Lesen darin grün) |
| `cmd_und_zeichen_in_anfuehrungszeichen_und_variablen_wie_in_cmd` | grün | `&`, Pipe-Zeichen in Anführungszeichen, `%VAR%` |
| `ohne_keyword_nie_ein_befehl` | grün | Keyword-Pflicht, `global = true`, Ersatzsuche |
| `audit_log_mit_befehl_und_nicht_zuletzt` | grün | Audit vor dem Lauf, `transient` |
| `ohne_audit_datenbank_kein_lauf` | grün | kein Lauf ohne Audit-Log |
| `warp_raeumt_nur_alte_eigene_dateien` | grün | frische bleiben, alte gehen, fremde bleiben, Link |
| `toml_strings_sind_gueltig_und_umkehrbar` | grün | TOML-Maskierung (zusätzlich mit `tomllib` geprüft) |

## Was für 8.5 fehlt

1. **M1 beheben:** Die ID eines Ergebnisses bindet den Befehl, z. B. `run/<hash>`.
   Ausführung und Bestätigung treffen so genau den angezeigten Befehl. Dazu ein Test über die
   Engine (die `befund_m1_`-Tests übernehmen).
2. **M2 beheben oder ehrlich machen:** Die Weitergabe an cmd ist treu für `^|`, für `|` und
   für Programm und Argument in Anführungszeichen; die `befund_m2_`-Tests werden grün. Oder die
   nicht unterstützten Formen werden mit Grund abgelehnt und Code-Kommentar, `launcher.md` und
   `CHANGELOG.md` richtiggestellt.
3. **N1** (abgelehnte Befehle sichtbar) und **N3** (Aufräumen und Doku) beheben.
4. Doku nachziehen: N4 (`>`), N6 (`SECURITY.md`), N7 (keine Rückfrage, Warps Shell).

N2 und N5 sind Politur.

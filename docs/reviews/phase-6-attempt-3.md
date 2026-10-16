# Review Phase 6 – AI (Versuch 3, Nachtrag)

**Note: 8.7 / 10** — BESTANDEN (Schwelle 8.5)

Geprüfter Stand: Branch `main`, Commit `c17f14d`. Gegenstand ist der Teil von `d3ad31e`
(„Merge main into phase-6; Codex without file access ends a run that starts a command“), der
nicht aus `main` stammt (`git diff d3ad31e^1 d3ad31e`):

- `crates/ai/src/parse.rs`, `run.rs`, `error.rs`, `hub.rs`, `args.rs` (Kommentar);
- `crates/config/src/ai.rs` (Feldhilfe, Schema);
- `ui/src/lib/i18n.ts`, `ui/src/settings/texts.ts`;
- `SECURITY.md`, `docs/ai.md`, `docs/configuration.md`, `CHANGELOG.md`;
- die angepassten Tests (`crates/ai/tests/fixtures.rs`, `hub.rs`) und der übernommene
  Reviewer-Test `crates/ai/tests/review_phase6_v2.rs`.

Dazu `docs/testing.md` aus `8bd641b` und noch einmal der Stand der Web-Icons (P6v2-N1).

## Zusammenfassung

**Die Sicherung ist im Kern richtig gebaut:**

- Ohne `ai.codex_read_files` meldet der Parser schon bei `item.started` (und bei
  `item.completed`) eines `command_execution`, `file_change` oder `mcp_tool_call` den Fehler
  `tool-used` (`parse.rs:332-379`).
- `run` bricht die Leseschleife mit diesem Ereignis ab. Dann beendet es den Job sofort mit
  `tree.kill()` und `start_kill()`, nicht erst nach der Gnadenfrist von 5 s (`run.rs:184-189`).
  Gemessen mit einem hängenden Ersatzprogramm samt Kindprozess: Der Fehler kommt sofort, der
  Kindprozess steht innerhalb von 0,3 s still (Reviewer-Test).
- Parser und Kommandozeile lesen dieselbe Momentaufnahme der Einstellungen (`hub.rs:604-619`).
  Das gilt für `exec` und `exec resume` gleich. Mit Freigabe laufen Befehle auch in der
  Rückfrage durch (Reviewer-Tests).
- Die Doku verspricht nichts mehr, was nicht belegt ist. `SECURITY.md`, `configuration.md`,
  Feldhilfe, Warnung der Einstellungsseite und `CHANGELOG.md` nennen die Abschaltung, die
  Sicherung und den offenen Wettlauf. Der Kommentar in `args.rs` stimmt jetzt.

**Zur Reihenfolge:** Codex schreibt `item.started` zu Beginn eines Befehls. Die Ausgabe eines
Befehls geht erst mit der nächsten Anfrage an den Anbieter. Scry liest die Zeile, prüft sie und
beendet den Job in Millisekunden. Ein Befehl, die Übergabe seiner Ausgabe und eine neue Anfrage
dauern fast immer länger. Ausgeschlossen ist der Wettlauf damit nicht, wohl aber sehr
unwahrscheinlich. Die Doku sagt das so (`docs/ai.md:139-145`).

**Offen ist eine Lücke, die die Sicherung umgeht** (P6v3-M1). `codex exec --json` kennt in
0.160.1 eine weitere Werkzeugart, `collab_tool_call`. Das zeigt die Variantenliste im Programm
neben `exec\src\lib.rs`:

> `agent_message reasoning command_execution file_change mcp_tool_call collab_tool_call web_search todo_list`

Dahinter stehen Unteragenten. `codex features list` zeigt `multi_agent` (stable) ab Werk an.
Scry schaltet es nicht ab. Ein Unteragent hat einen eigenen Faden; was er ausführt, erscheint
nicht als `command_execution` im Strom des Hauptfadens.

Der Parser arbeitet mit einer Sperrliste. Er lässt `collab_tool_call` und jede künftige
Werkzeugart durch. Wirkt `shell_tool=false` in einem Unteragenten nicht, bemerkt Scry den Befehl
also nicht. `-c features.multi_agent=false` schaltet die Unteragenten laut `codex features list`
ab.

Weitere Punkte:

- Nach `tool-used` setzt eine Rückfrage die Sitzung fort (N1).
- Die Web-Icons (P6v2-N1) sind unverändert.

Die Note steigt leicht, weil der Kernbefund aus Versuch 2 wirksam behoben ist.

## Status früherer Befunde

| Befund | Status | Beleg |
|---|---|---|
| P6v2-M1 Zusage unbelegt, keine Sicherung, Doku übertreibt | **weitgehend behoben** | Sicherung `parse.rs:332-379`, sofortiges Ende `run.rs:184-189`, Fehlercode `error.rs:24,55`, Texte `i18n.ts:91-92,195-196`. Doku: `SECURITY.md:66-71`, `docs/ai.md:133-145`, `configuration.md:213`, `ai.rs:65-68`, `texts.ts:148-149`, `CHANGELOG.md:46-49`. Tests: `parse.rs` (`codex_without_file_access_fails_at_a_command_or_file_change`), `fixtures.rs:118-133`, Reviewer-Test v2 ohne `befund_`. Offen: der echte Lauf (`docs/testing.md:48-51` nennt ihn als Prüfpunkt); Unteragenten und unbekannte Werkzeugarten (P6v3-M1). |
| P6v2-N1 Web-Icons (16 MiB, doppelte Abrufe, Umleitungen, keine Tests) | **offen** | `app/src/remote_icons.rs:117-143,206-224` unverändert. |

## Bewertung nach Kriterien

| Kriterium | Gewicht | Teilnote | Begründung |
|---|---|---|---|
| Korrektheit & Robustheit | 30 % | 8.6 | Gut: Die Sicherung greift beim ersten Ereignis, für beide Kommandozeilen, und beendet den Job sofort samt Kindprozessen (gemessen). Mit Freigabe bleibt alles wie vorher. Abzüge: Unteragenten (`collab_tool_call`) und unbekannte Werkzeugarten laufen durch (M1). Nach `tool-used` geht die Rückfrage in dieselbe Sitzung (N1). |
| Feature-Vollständigkeit | 20 % | 9.0 | Umfang der Roadmap vollständig. Dazu kommen ein eigener Fehlercode mit Text in beiden Sprachen und der Prüfpunkt in `docs/testing.md`. Der Rest wie in Versuch 2 (Umleitungen der Icons, N1 alt). |
| Sicherheit | 15 % | 8.2 | Besser als in Versuch 2: Eine Sicherung greift jetzt auch bei einem Fehlschlag der Abschaltung, die Zusagen sind ehrlich. Abzug: Unteragenten bleiben an und unbeobachtet (M1). Mit `daemon_auto_start` (an) liefe ein Zug in einem App-Server außerhalb des Jobs weiter, wenn Scry nur `codex exec` beendet; ungeprüft, die Doku nennt es. |
| Testqualität & Abdeckung | 15 % | 8.7 | Unit-Test für alle drei Arten mit und ohne Freigabe. Die Aufnahme mit Befehlen ist in beide Richtungen geprüft, der Hub-Test bewusst bereinigt, der Reviewer-Test v2 übernommen. Lücken: Das sofortige Ende (statt der Gnadenfrist) und `exec resume` hatten keinen Test, beides liefert jetzt v3. Der Abrufweg der Web-Icons hat weiter keinen (N1 alt). |
| Codequalität & Architektur | 10 % | 9.0 | Klein und richtig verortet: Der Parser erkennt, `run` beendet, der Hub reicht die Einstellung durch. `with_file_access` macht die Absicht sichtbar. Die Sperrliste ist die schwächere Wahl gegenüber einer Positivliste (M1). |
| Dokumentation | 10 % | 8.7 | Die Zusagen sind ehrlich und an allen Stellen gleich. Kleinigkeiten: „The answer is not shown“ (`docs/ai.md:143`) stimmt nicht ganz, eine Nachricht vor dem Befehl bleibt sichtbar. Die Fehlertabelle hat keine Zeile für `tool-used`, Unteragenten nennt die Doku nicht (N1). Die Umleitungsregel der Icons fehlt weiter (N1 alt). |

**Rechnung:** 0.30 · 8.6 + 0.20 · 9.0 + 0.15 · 8.2 + 0.15 · 8.7 + 0.10 · 9.0 + 0.10 · 8.7
= 2.580 + 1.800 + 1.230 + 1.305 + 0.900 + 0.870 = **8.685 → 8.7**

## Prüfläufe

Stand `c17f14d`, Werkzeuge aus `%USERPROFILE%\.cargo\bin`,
`CARGO_TARGET_DIR=%TEMP%\scry-target-review2`, gemeinsam mit dem Nachtrag zu Phase 2
([phase-2-attempt-8.md](phase-2-attempt-8.md)):

| Prüfung | Ergebnis |
|---|---|
| `cargo fmt --all -- --check` | grün |
| `cargo clippy --workspace --all-targets -- -D warnings` | grün |
| `cargo test --workspace --no-fail-fast` | grün: 843 bestanden, 12 ignoriert, 0 fehlgeschlagen; keine Wiederholung nötig |
| `ui/`: `npm run check` | grün (4503 Dateien, 0 Fehler, 0 Warnungen) |
| `ui/`: `npm test` | grün: 31 Dateien, 233 Tests |
| Reviewer-Tests v3 (vorübergehende Kopie `crates/ai/tests/review_phase6_v3.rs`) | 7 Tests: 3 grün, 4 `befund_` schlagen erwartungsgemäß fehl. `cargo clippy -p scry-ai --tests -- -D warnings` und `rustfmt --check` mit der Kopie grün. Die Kopie ist entfernt. |

Aufgerufen wurden nur lokale Befehle; keine Frage ging an einen Dienst:

- `codex --version` (0.160.1);
- `codex features list` mit den 12 Abschaltungen von Scry, dann mit `features.multi_agent=false`;
- eine Textsuche in `codex.exe` nach den Namen der Ereignisarten.

## Neue Befunde

### Hoch

Keine.

### Mittel

#### P6v3-M1 – Unteragenten und unbekannte Werkzeugarten umgehen die Sicherung

- Datei:Zeile:
  - `crates/ai/src/parse.rs:332`: `CODEX_TOOL_ITEMS` ist eine Sperrliste mit drei Arten.
  - `crates/ai/src/parse.rs:356-362`: `forbidden` lässt alles andere durch.
  - `crates/ai/src/args.rs:63-73,79`: `multi_agent` steht in keiner der beiden Listen.
- Beschreibung:
  - `codex exec --json` meldet in 0.160.1 auch `collab_tool_call`, also das Starten von und
    Sprechen mit Unteragenten. `multi_agent` ist ab Werk an (`codex features list`: `stable
    true`), Scry schaltet es nicht ab.
  - Ein Unteragent arbeitet in einem eigenen Faden. Seine Befehle erscheinen nicht als
    `command_execution` im Strom, den Scry liest.
  - Eine künftige Werkzeugart, etwa ein dynamisches Werkzeug, liefe ebenso unbemerkt durch.
- Auswirkung:
  - Gilt die Abschaltung von `shell_tool` in einem Unteragenten nicht, läuft ein Befehl ohne
    Freigabe, und Scry zeigt die Antwort normal. Das ist derselbe Fall, den die Sicherung
    abfangen soll.
  - Belegt durch:
    - `befund_codex_ohne_freigabe_ein_unteragent_beendet_den_lauf`,
    - `befund_eine_unbekannte_werkzeugart_ohne_freigabe_beendet_den_lauf`,
    - `befund_ohne_freigabe_sind_die_unteragenten_aus`.
- Vorschlag:
  - Ohne Freigabe `-c features.multi_agent=false` setzen. `codex features list` zeigt es dann
    als aus, `multi_agent_v2` ist ohnehin aus.
  - Die Sicherung als Positivliste bauen: Ohne Freigabe beendet jede Art außer
    `agent_message`, `reasoning`, `web_search`, `todo_list` und `error` den Lauf.
    Fehlt das `type`-Feld eines Eintrags, gilt dasselbe.
  - `daemon_auto_start` prüfen: Startet oder nutzt `codex exec` einen App-Server, läuft ein Zug
    dort außerhalb des Jobs weiter, wenn Scry `codex exec` beendet. Wird der Daemon für `exec`
    nicht gebraucht, sollte er ebenfalls aus.
  - Weitere Features, die ab Werk an sind, bewerten: `code_mode_host`, `plugins`,
    `remote_plugin`, `skill_mcp_dependency_install`, `image_generation`, `tool_suggest`. Was
    eine Frage im Launcher nicht braucht, abschalten.

### Niedrig

#### P6v3-N1 – Nach `tool-used` geht die Rückfrage in dieselbe Sitzung; Kleinigkeiten in der Doku

- Datei:Zeile: `crates/ai/src/hub.rs:527-531` (`resume` aus `c.session`, auch nach einem
  gescheiterten Zug); `docs/ai.md:143`; die Fehlertabelle in `docs/ai.md`.
- Beschreibung:
  - Mit `keep_sessions = true` setzt die nächste Rückfrage nach `tool-used` die Sitzung mit
    `exec resume` fort. Gewinnt ein Befehl doch einmal den Wettlauf und landet seine Ausgabe in
    der Sitzung, geht sie mit dieser Rückfrage an den Anbieter. Sicherer wäre:
    - die Sitzung nach `tool-used` verwerfen und die Rückfrage mit dem Gespräch als Text neu
      beginnen (`with_history`),
    - „Im Terminal öffnen“ für diesen Zug nicht anbieten.

    Belegt durch `befund_nach_tool_used_setzt_die_rueckfrage_die_sitzung_nicht_fort`.
  - „The answer is not shown“ stimmt nicht ganz. Eine Nachricht, die Codex vor dem Befehl
    schreibt, bleibt sichtbar, wie bei jedem Fehler (`AnswerView.svelte:172-180`). Die
    Nachricht enthält nichts Gelesenes.
  - Die Fehlertabelle hat keine Zeile für `tool-used`. Sie sollte sagen, was zu tun ist:
    `ai.codex_read_files` erlauben oder Claude Code fragen.

## Was nur ein echter Lauf zeigt

Unverändert aus Versuch 2, ergänzt um:

- ob Codex 0.160.1 ohne Freigabe Unteragenten startet und welche Werkzeuge diese haben;
- ob ein Befehl, den Scry bei `item.started` beendet, schon etwas an den Anbieter gegeben hat;
- ob `codex exec` mit `daemon_auto_start` einen Prozess außerhalb des Jobs nutzt.

## Was für 8.5 fehlt

Nichts; der Nachtrag ist bestanden. Empfohlen vor dem nächsten Release:

1. **P6v3-M1:** `multi_agent` ohne Freigabe abschalten, die Sicherung als Positivliste,
   `daemon_auto_start` klären; die `befund_`-Tests übernehmen.
2. **P6v3-N1:** die Sitzung nach `tool-used` verwerfen, die Doku-Kleinigkeiten.
3. **P6v2-N1** (Web-Icons) und der echte Lauf aus `docs/testing.md`.

## Reviewer-Tests

- `review-tests/phase-6-attempt-3.rs`, gehört nach `crates/ai/tests/review_phase6_v3.rs`
  (nutzt `CARGO_BIN_EXE_scry-ai-test-cli`): 7 Tests.
  - Es bestehen:
    - `ein_befehl_beendet_codex_sofort_nicht_erst_nach_der_gnadenfrist`: Der Fehler kommt nach
      `item.started`, der Kindprozess des hängenden Programms steht innerhalb von 2,5 s still,
      nicht erst nach 5 s.
    - `auch_die_rueckfrage_mit_exec_resume_endet_beim_befehl`: Der zweite Start ist
      `exec resume <thread>` und scheitert mit `tool-used`.
    - `mit_freigabe_laeuft_auch_die_rueckfrage_mit_befehl_durch` (Gegenprobe).
  - 4 `befund_`-Tests schlagen erwartungsgemäß fehl: drei für M1, einer für N1 (Rückfrage
    nach `tool-used`).
- Die Kopie lag nur zum Ausführen am Zielort und ist wieder entfernt.

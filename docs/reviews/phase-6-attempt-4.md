# Review Phase 6 – AI (Versuch 4, Nachtrag)

**Note: 8.9 / 10** — BESTANDEN (Schwelle 8.5)

Geprüfter Stand: Branch `main`, Commit `21186dd`. Gegenstand sind die KI-Teile von `d068804`
(„Follow-up fixes: … Codex allow list …“), die Behebungen zu
[phase-6-attempt-3.md](phase-6-attempt-3.md):

- `crates/ai/src/parse.rs`: die Sicherung als Positivliste (`CODEX_ANSWER_ITEMS`,
  `CODEX_FILE_ITEMS`, `forbidden`) mit neuem Unit-Test;
- `crates/ai/src/args.rs`: weitere Abschaltungen in `CODEX_DISABLED_FEATURES`;
- `crates/ai/src/hub.rs` (`finish`): Nach `tool-used` vergisst das Gespräch die Sitzung;
- `ui/src/launcher/answer.ts`, `Launcher.svelte` mit ihren Tests: kein Terminal mehr nach
  `tool-used`;
- `docs/ai.md` (Positivliste, Fehlertabelle), `CHANGELOG.md`;
- der übernommene Reviewer-Test `crates/ai/tests/review_phase6_v3.rs`.

## Zusammenfassung

**P6v3-M1 ist behoben, und zwar auf beiden Wegen, die Versuch 3 vorgeschlagen hat:**

- **Positivliste:** Ohne Freigabe besteht eine Antwort nur aus `agent_message`, `reasoning`,
  `web_search`, `todo_list` und `error` (`parse.rs:333-339`). Jede andere Art beendet den Lauf mit
  `tool-used`, auch eine ohne `type`-Feld (`"(none)"`, `parse.rs:366`). Mit
  `ai.codex_read_files` kommt nur `command_execution` dazu (`parse.rs:341`).
  - Gegen die Variantenliste von codex-cli 0.160.1 geprüft (Textsuche in `codex.exe` neben
    `exec\src\lib.rs`: `agent_message reasoning command_execution file_change mcp_tool_call
    collab_tool_call web_search todo_list`): Ohne Freigabe enden genau Befehl, Dateiänderung,
    MCP-Werkzeug und Unteragent, mit Freigabe alles außer dem Befehl. Das gilt für
    `item.started` und `item.completed` gleich (Reviewer-Test).
- **Abschaltungen:** Die sieben neuen Namen (`multi_agent`, `daemon_auto_start`, `plugins`,
  `remote_plugin`, `plugin_sharing`, `code_mode_host`, `skill_mcp_dependency_install`) gelten in
  beiden Kommandozeilen, mit und ohne Freigabe (`args.rs:65-82`, Reviewer-Test).
  - Lokal mit `codex features list` und denselben 19 Schaltern geprüft (16 immer, 3 ohne
    Freigabe): Alle Namen gibt es in 0.160.1, und alle stehen auf `false`.
  - Ausnahme ist wie bekannt `unified_exec`, das `true` bleibt; die Doku sagt das.
  - Ohne die Schalter stehen `multi_agent`, `daemon_auto_start`, `plugins`, `remote_plugin`,
    `plugin_sharing`, `code_mode_host` und `skill_mcp_dependency_install` auf `true`. Die
    Abschaltung wirkt also wirklich.

**Keine erlaubte Art trägt ein lokales Werkzeug:**

- `web_search` ist die Websuche des Anbieters, auch mit `action` (`open_page`); sie läuft
  nicht auf dem Rechner.
- `todo_list` ist der Plan, `reasoning` das Denken, `error` eine Warnung mit `message`. Der
  Parser macht daraus höchstens einen Warnhinweis (`parse.rs:416-421`).

**Die echten Aufnahmen bleiben Antworten.** `codex-answer.jsonl` (zwei `error`-Warnungen, eine
Nachricht) und `codex-failed.jsonl` laufen ohne Freigabe durch. `codex-two-messages.jsonl` enthält
`command_execution` und läuft wie vorher nur mit Freigabe durch (`fixtures.rs:118-133`). Eine
andere Art kommt in den Aufnahmen nicht vor; normale Antworten bricht die Positivliste also
nicht ab.

**P6v3-N1 ist behoben:**

- Nach `tool-used` setzt `finish` die Sitzung auf `None` (`hub.rs:685-692`). Ansicht und
  Befehl sagen dann dasselbe: `conversation().terminal` und `resumable` sind `false`,
  `terminal()` antwortet mit `no-session`.
- Die nächste Rückfrage beginnt ohne `resume`. Sie trägt nur den fertigen Austausch als Text,
  den gescheiterten Zug nicht. Ihre neue Sitzung gilt danach wieder (Reviewer-Test, Ende zu
  Ende mit dem Ersatzprogramm).
- Die Oberfläche fragt nach `failed` erneut nach `terminal` (`Launcher.svelte:408-415`) und
  blendet den Knopf aus (`AnswerView.test.ts`).
- `docs/ai.md` hat die Zeile `tool-used` in der Fehlertabelle (`docs/ai.md:234`) und sagt jetzt
  richtig, dass eine Nachricht vor dem Befehl sichtbar bleibt.

**Reste, alle niedrig:**

- `item.updated` prüft der Parser nicht (N1).
- Werkzeuge, für die `codex exec` gar keine Art meldet, sieht die Positivliste nicht; einige
  davon sind noch an (N2).
- Drei Texte sind veraltet (N3):
  - `docs/ai.md:263` nennt `daemon_auto_start` „left on“;
  - `SECURITY.md` beschreibt noch die alte Sperrliste;
  - der Fehlertext der Oberfläche sagt auch mit Freigabe „ohne Dateizugriff“.
- Die Web-Icons (P6v2-N1) sind unverändert.

Die Note steigt, weil der einzige mittlere Befund wirksam und vollständig getestet behoben ist.

## Status früherer Befunde

| Befund | Status | Beleg |
|---|---|---|
| P6v3-M1 Unteragenten und unbekannte Werkzeugarten umgehen die Sicherung | **behoben** | Positivliste `parse.rs:329-378`, Unit-Test `codex_items_other_than_an_answer_fail_the_question` (`parse.rs:699-748`). Abschaltungen `args.rs:65-82`, Test `args.rs:386-398`. Lokal `codex features list` mit allen Schaltern: alle 16 vorhanden und `false` (s. o.). Die drei `befund_`-Tests aus v3 bestehen ohne Präfix (`review_phase6_v3.rs:226,245,259`). Die Arten von 0.160.1 und die Aufnahmen prüft der Reviewer-Test v4. `daemon_auto_start` ist aus, statt nur geklärt zu sein. Offen bleiben nur Werkzeuge ohne eigene Art (N2). |
| P6v3-N1 Rückfrage nach `tool-used` in derselben Sitzung; Doku | **behoben** | `hub.rs:685-692`, `answer.ts:158-165`, `Launcher.svelte:408-415`. Tests: `answer.test.ts` („forgets the session after a forbidden tool …“), `AnswerView.test.ts` („after a forbidden tool the terminal is no longer offered“), `review_phase6_v3.rs:274` ohne Präfix. Doku: `docs/ai.md:144-153` (sichtbare Nachricht, Sitzung, Terminal), Fehlertabelle `docs/ai.md:229-236`. Was zu tun ist, sagt die Zeile nur über den Verweis auf die Tool-Policy; das reicht. |
| P6v2-N1 Web-Icons (Umleitungen, doppelte Abrufe, keine Tests) | **offen** | `app/src/remote_icons.rs` seit `c17f14d` unverändert (`git log c17f14d..21186dd`); nicht Gegenstand von `d068804`. |

## Bewertung nach Kriterien

| Kriterium | Gewicht | Teilnote | Begründung |
|---|---|---|---|
| Korrektheit & Robustheit | 30 % | 9.0 | Die Positivliste ordnet alle Arten von 0.160.1 richtig ein und lässt alle aufgenommenen Antworten durch. Ein Eintrag ohne Typ beendet den Lauf. Die Sitzung wird nach `tool-used` in Backend und Oberfläche gleich vergessen, eine neue Sitzung gilt danach wieder. Kleiner Abzug: `item.updated` bleibt ungeprüft (N1). |
| Feature-Vollständigkeit | 20 % | 9.0 | Alles aus der Roadmap. Dazu Fehlercode und Fehlertabelle, die Rückfrage mit dem Gespräch als Text nach `tool-used` und das Ende des Terminals für diesen Zug. Der Rest der Icons wie in Versuch 3. |
| Sicherheit | 15 % | 8.8 | Deutlich besser: eine Positivliste statt einer Sperrliste. Unteragenten, Plugins, Code-Mode-Host und Hintergrund-Daemon sind aus, lokal nachgeprüft. Keine Sitzung, die vielleicht Gelesenes enthält, geht noch einmal an den Anbieter. Abzüge: `unified_exec` bleibt an (bekannt). Werkzeuge ohne eigene Art sieht die Sicherung nicht, und einige stehen noch auf an, ohne Begründung (N2). Der echte Lauf steht aus. |
| Testqualität & Abdeckung | 15 % | 9.0 | Unit-Test für Erlaubtes und Verbotenes mit und ohne Freigabe. Ein Eintrag ohne Typ und eine unbekannte Art sind dabei. Kommandozeilen-Test mit allen Schaltern. Tests für Oberflächenzustand und Knopf. Die v3-Tests sind unverändert übernommen. Lücken: `item.updated`, der Text der Oberfläche mit Freigabe (beide jetzt als `befund_` im Reviewer-Test v4). Die Web-Icons haben weiter keinen Test. |
| Codequalität & Architektur | 10 % | 9.0 | Klein und klar: zwei Konstanten, eine Prüfung, eine Zeile im Hub. Die Meldung unterscheidet die Fälle mit und ohne Freigabe. Kleinigkeit: Ein Kommentar im Parser-Test nennt noch den alten Testnamen (`parse.rs:670`). |
| Dokumentation | 10 % | 8.5 | `docs/ai.md` beschreibt Positivliste, Abschaltungen und Sitzung richtig, `CHANGELOG.md` ebenso. Abzüge (N3): <ul><li>`docs/ai.md:263` widerspricht `docs/ai.md:133-134` (`daemon_auto_start` „left on“).</li><li>`SECURITY.md:64-69` nennt weder Positivliste noch die neuen Abschaltungen.</li><li>Der Fehlertext `ai.error.tool-used` stimmt mit Freigabe nicht.</li><li>Die Doku sagt nicht, dass Werkzeuge ohne eigene Art unsichtbar bleiben (N2).</li></ul> |

**Rechnung:** 0.30 · 9.0 + 0.20 · 9.0 + 0.15 · 8.8 + 0.15 · 9.0 + 0.10 · 9.0 + 0.10 · 8.5
= 2.700 + 1.800 + 1.320 + 1.350 + 0.900 + 0.850 = **8.920 → 8.9**

## Prüfläufe

Stand `21186dd`, Werkzeuge aus `%USERPROFILE%\.cargo\bin`,
`CARGO_TARGET_DIR=%TEMP%\scry-target-reviewB`, gemeinsam mit dem Nachtrag zu Phase 2
([phase-2-attempt-9.md](phase-2-attempt-9.md)):

| Prüfung | Ergebnis |
|---|---|
| `cargo fmt --all -- --check` | grün |
| `cargo clippy --workspace --all-targets -- -D warnings` | grün |
| `cargo test --workspace --no-fail-fast` | grün: 901 bestanden, 12 ignoriert, 0 fehlgeschlagen; keine Wiederholung nötig |
| `ui/`: `npm run check` | grün (4504 Dateien, 0 Fehler, 0 Warnungen) |
| `ui/`: `npm test` | grün: 244 Tests |
| Reviewer-Tests Rust (vorübergehende Kopie `crates/ai/tests/review_phase6_v4.rs`) | 6 Tests: 5 grün, 1 `befund_` schlägt erwartungsgemäß fehl. `cargo clippy -p scry-ai --tests -- -D warnings` und `rustfmt --check` mit der Kopie grün. |
| Reviewer-Tests Oberfläche (Kopie `ui/src/review/phase-6-attempt-4.test.ts`) | 3 Tests: 2 grün, 1 `befund_` schlägt erwartungsgemäß fehl. `npm run check` mit der Kopie: 0 Fehler. |

Die Kopien sind wieder entfernt.

Aufgerufen wurden nur lokale Befehle; keine Frage ging an einen Dienst:

- `codex --version` (codex-cli 0.160.1);
- `codex features list` ohne Schalter und mit den 19 `-c features.<x>=false` von Scry;
- eine Textsuche in `codex.exe` nach den Ereignis- und Eintragsarten (`item.started`,
  `item.updated`, `item.completed`, die acht Varianten).

## Neue Befunde

### Hoch

Keine.

### Mittel

Keine.

### Niedrig

#### P6v4-N1 – `item.updated` wird nicht geprüft

- Datei:Zeile: `crates/ai/src/parse.rs:390-399`; nur `item.started` und `item.completed` gehen
  durch `forbidden`.
- Beschreibung:
  - `codex exec --json` kennt in 0.160.1 auch `item.updated` (Textsuche: `ItemUpdated` /
    `item.updated`), etwa für die Aufgabenliste.
  - Heute geht jedem Werkzeug ein `item.started` voraus, das den Lauf beendet. Eine Lücke ist
    das nur, wenn eine spätere Fassung ein Werkzeug zuerst als Aktualisierung meldet.
  - Die Positivliste sollte aber genau gegen solche Änderungen schützen, und die Prüfung
    kostet eine Zeile.
- Belegt durch `befund_ein_verbotenes_item_in_item_updated_beendet_den_lauf`.
- Vorschlag: `item.updated` wie `item.started` durch `forbidden` schicken.

#### P6v4-N2 – Werkzeuge ohne eigene Art sieht die Sicherung nicht; einige sind noch an

- Datei:Zeile: `crates/ai/src/args.rs:65-82`; `docs/ai.md:144-153`.
- Beschreibung:
  - Die Positivliste sieht nur, was `codex exec` als Eintrag meldet: die acht Varianten.
    Werkzeuge, die keine eigene Art haben, erscheinen gar nicht. Ein Beispiel ist
    `view_image`; es ist ohne Freigabe aus und mit Freigabe gewollt.
  - Nach den Schaltern von Scry stehen in 0.160.1 unter anderem noch auf `true`:
    `image_generation`, `tool_suggest`, `skill_search`, `goals`, `sleep_tool`,
    `workspace_dependencies`, `worktrees`.
  - Versuch 3 hatte `image_generation` und `tool_suggest` zur Bewertung genannt; die Doku
    begründet nicht, warum sie an bleiben.
  - Was davon lokal liest, zeigt nur ein echter Lauf. Die Sandbox ist schreibgeschützt und ohne
    Netz, darum geht es höchstens um Lesen.
  - Die Doku sagt „Any other item … fails the question“. Das stimmt, sagt aber nicht, dass
    Werkzeuge ohne Eintrag nicht gesehen werden.
- Vorschlag:
  - Abschalten, was eine Frage im Launcher nicht braucht: mindestens `image_generation`,
    `tool_suggest`, `skill_search`, `worktrees`, `workspace_dependencies`.
  - Den Rest in `docs/ai.md` begründen.
  - Einen Satz ergänzen: „Tools that `codex exec` reports without an item are not seen by the
    safety net.“

#### P6v4-N3 – Drei Texte sind veraltet

- Datei:Zeile:
  - `docs/ai.md:263-264`: „whether `daemon_auto_start` (left on) makes `codex exec` use an app
    server …“. Der Schalter ist jetzt aus (`docs/ai.md:133-134`, `args.rs:76`); der Punkt
    gehört aus „What only a real run shows“ heraus oder umformuliert.
  - `SECURITY.md:64-69`: Die Liste der Abschaltungen endet bei „shell snapshots“. Unteragenten,
    Plugins, Code-Mode-Host und Daemon fehlen. Die Sicherung heißt dort weiter „a command, a
    file change or an MCP tool“, keine Positivliste.
  - `ui/src/lib/i18n.ts:91-92,195-196`: „{tool} wollte ohne Dateizugriff einen Befehl ausführen
    oder eine Datei ändern“. Seit der Positivliste kommt `tool-used` auch mit
    `ai.codex_read_files = true`, etwa für einen Unteragenten oder ein MCP-Werkzeug. Der Text
    sagt dann „ohne Dateizugriff“ und „Befehl“, beides falsch. Die genaue Meldung des Parsers
    (`parse.rs:371-375`) erreicht die Oberfläche nicht, weil `aiErrorText` bei `tool-used` kein
    Detail zeigt.
  - Kleinigkeiten:
    - `configuration.md:213` und `crates/config/src/ai.rs:66-68` sagen „a command or a file
      change“; das ist unvollständig, aber nicht falsch.
    - `parse.rs:670` nennt den alten Testnamen
      `codex_without_file_access_fails_at_a_command_or_file_change`.
- Belegt durch `befund_ der Text passt auch mit Freigabe und für andere Werkzeuge als Befehle`
  (Oberfläche).
- Vorschlag:
  - Die Doku-Stellen angleichen.
  - Den Text allgemein fassen: „{tool} wollte ein Werkzeug nutzen, das Scry nicht erlaubt
    (Befehl, Datei, Unteragent …); Scry hat es sofort beendet.“

## Was nur ein echter Lauf zeigt

Unverändert aus Versuch 3, ohne die Frage nach `daemon_auto_start` (jetzt aus). Dazu kommt:

- ob eines der noch eingeschalteten Features (N2) lokale Dateien liest, ohne als Eintrag zu
  erscheinen.

## Was für 8.5 fehlt

Nichts; der Nachtrag ist mit 8.9 bestanden. Empfohlen vor dem nächsten Release:

1. **P6v4-N3:** `docs/ai.md:263`, `SECURITY.md` und den Fehlertext angleichen; das ist der
   größte Abzug in der Dokumentation.
2. **P6v4-N1, N2:** `item.updated` prüfen. Die übrigen Features bewerten und abschalten, was
   nicht gebraucht wird. Die `befund_`-Tests übernehmen.
3. **P6v2-N1** (Web-Icons) und der echte Lauf aus `docs/testing.md`.

## Reviewer-Tests

- `review-tests/phase-6-attempt-4.rs`, gehört nach `crates/ai/tests/review_phase6_v4.rs` (nutzt
  `CARGO_BIN_EXE_scry-ai-test-cli`): 6 Tests.
  - Es bestehen:
    - `alle_abschaltungen_stehen_in_beiden_kommandozeilen`: Die Liste im Code ist genau die
      lokal geprüfte. Alle 16 Schalter stehen in `exec` und `exec resume`, mit und ohne
      Freigabe; die drei Datei-Schalter fehlen nur mit Freigabe.
    - `die_varianten_von_codex_0_160_1_werden_richtig_eingeordnet`: die acht Varianten und
      `error`, für `item.started` und `item.completed`, mit und ohne Freigabe.
    - `die_aufnahmen_echter_ausgaben_bleiben_antworten`: alle drei Codex-Aufnahmen.
    - `websuche_und_aufgabenliste_mit_allen_feldern_bleiben_erlaubt`: `web_search` mit
      `open_page`, `todo_list`.
    - `nach_tool_used_kein_terminal_die_rueckfrage_traegt_nur_das_fertige_gespraech`:
      Antwort, `tool-used` in der Rückfrage, dann kein Terminal (`no-session`). Die nächste
      Rückfrage hat kein `resume` und trägt den fertigen Austausch, nicht den gescheiterten;
      die neue Sitzung gilt.
  - 1 `befund_`-Test schlägt erwartungsgemäß fehl:
    `befund_ein_verbotenes_item_in_item_updated_beendet_den_lauf` (N1).
- `review-tests/phase-6-attempt-4.test.ts`, gehört nach
  `ui/src/review/phase-6-attempt-4.test.ts`: 3 Tests.
  - Es bestehen:
    - der Zustand der Oberfläche über vier Züge: `tool-used` löscht die Sitzung, eine neue
      Antwort setzt sie, ein anderer Fehler lässt sie stehen;
    - der Text nennt Programm und sofortiges Ende in beiden Sprachen.
  - 1 `befund_`-Test schlägt erwartungsgemäß fehl: Der Text sagt auch mit Freigabe „ohne
    Dateizugriff“ (N3).
- Beide Dateien lagen nur zum Ausführen am Zielort und sind wieder entfernt.

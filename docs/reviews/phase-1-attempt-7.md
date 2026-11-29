# Review Phase 1 – Foundation, Nachtrag „GitHub-Standard ist das vorhandene Latinum-Token in Vault“ (Versuch 7)

- **Phase:** 1 (Foundation: Konfiguration, Secrets), Nachtrag
- **Versuch:** 7
- **Commit:** `8908e2e` („fix(zugangsdaten): GitHub-Standard ist das vorhandene Latinum-Token in Vault“), Basis `035a546`
- **Reviewer:** unabhängiger Review-Agent, Reasoning-Stufe *high*
- **Maßstab:**
  - die gemeinsame Spezifikation `zugangsdaten/spezifikation.md`, Abschnitte „Namensregel im Tresor“, „App-Liste“, „Standardpfade › Scry“, „Alle Apps“ und „Abgleichstest“
  - `docs/reviews/README.md`
  - `docs/reviews/phase-1-attempt-6.md` als Formatvorlage

**Note: 9.1 / 10**: BESTANDEN (Schwelle 8.5)

**Schulnote: 1,7.** Der Standard von GitHub ist jetzt `apps/extern/github/latinum-releases-read#TOKEN`, wie es die Spezifikation verlangt. Code, Schema, Tests, CHANGELOG und `docs/integrations.md` sind stimmig. Aus dem Vault-Feld werden zwei Tresor-Einträge, und das ist nach Scrys Regeln und nach Castellans Regeln zulässig. Es gibt keinen Konflikt, und das Update-Token bleibt erhalten. Abzug gibt es für zwei Stellen der Sicherheits- und Konfigurationsdoku, die noch ein eigenes, minimales GitHub-Token beschreiben. Dazu fehlt ein regulärer Test für die Liste mit den zwei Einträgen.

## Zusammenfassung

Geprüft wurde `git diff 035a546..8908e2e`: 7 Dateien, +31/−21.

- **Standardtabelle:** In `crates/config/src/standard.rs:148` ist der Pfad jetzt `extern/github/latinum-releases-read`, das Feld bleibt `TOKEN`. Die Spiegel sind nachgezogen:
  - Schema `x-standard` (`schema/scry.schema.json:2774`)
  - `docs/integrations.md:62`
  - Unit-Tests in `standard.rs` und `secrets/src/lib.rs`
  - übernommene Reviewer-Tests v3 und v5
- **Frage 1, zwei Einträge mit gleicher Quelle:** Ja, es entstehen zwei Einträge, und das ist zulässig.
  - `uses_by_target` (`standard.rs:520-549`) gruppiert nach Tresor-Name. `is_conflict` (`:552-557`) meldet nur verschiedene Quellen unter *einem* Namen oder den Sondernamen `latinum/github/releases`.
  - `needed` (`:601-640`) setzt das Update-Token immer an und listet daneben den Eintrag nach der Regel. Die Liste ist ordinal sortiert: `apps/…` vor `latinum/…`.
  - Castellan prüft in `AppCredentialManifests.cs:294` nur, dass jedes `target` eindeutig ist. `AppCredentialCatalog.cs:101-103` meldet einen Konflikt nur bei verschiedenen Quellen unter *einem* `target`. Dieselbe Quelle unter zwei Namen ist damit gültig.
  - Mein Test bestätigt beides: zwei Einträge, beide mit Quelle `apps/extern/github/latinum-releases-read#TOKEN`, `conflicts()` leer, nichts ausgelassen, beide in `to_bytes()`.
- **Frage 2, was der Leser liest:**
  - `token = "credman:latinum/github/releases"`, die heutige Konfiguration des Nutzers: Das ist ein Name von Hand, denn `credman_source` ist für Namen außerhalb von `apps/` `None`. Er wird genau so gelesen. Es gibt keinen Konflikt, und die Liste enthält ihn nur einmal, als Update-Token. Der Eintrag nach der Regel steht dann nicht in der Liste, und das ist richtig, weil er nicht gelesen wird.
  - `vault:apps/extern/github/latinum-releases-read#TOKEN`: Das ist der Standard-Eintrag. Mit einer leeren zweiten Instanz ergibt das einen Eintrag mit beiden Zwecken. Gelesen wird `apps/extern/github/latinum-releases-read/TOKEN`.
  - Leeres Feld: Gelesen wird genau der gelistete Eintrag, nicht das Update-Token. Fehlt er, nennt die Meldung die Quelle der Liste.
  - `vault:latinum/github#releases` bleibt reserviert (`credential-entry-reserved`).
  - Der Abgleichstest (`credential_consistency.rs:194ff.`) läuft über `DEFAULTS` und deckt den neuen Pfad damit ohne Änderung ab.
- **Frage 3, Reste von `scry-repos-read`:** Außerhalb von `docs/reviews/` und `review-tests/` gibt es keinen Treffer mehr.
- **Frage 4, Hinweis zu Actions: Read:** Der Hinweis stimmt mit dem Code überein.
  - Ein 403 auf `/actions/runs` zählt als `denied`, wenn es kein Ratenlimit ist und nicht die Sperre nach Anmeldeversuchen (`rejects_token`, `github.rs:206-214`).
  - Dann erscheint *eine* Prüfung „Actions“ mit `Health::Unknown` und dem Text „das Token darf die Workflow-Läufe nicht lesen (Actions: read)“ (`github.rs:749-758`). Der Test `github.rs:1245-1278` deckt das ab.
  - Ein 404 bedeutet „keine Actions“.
  - Das Token wird über `ctx.credential(&self.cfg, "token", …)` gelesen (`github.rs:267-270`), also über denselben Leser wie im Abgleichstest.
  - `docs/integrations.md:765` beschreibt genau dieses Verhalten.

**Prüfläufe (Linux, Worktree auf `8908e2e`):**

| Befehl | Ergebnis |
|---|---|
| `cargo fmt --all -- --check` | sauber |
| `cargo clippy --workspace --exclude scry-app --all-targets -- -D warnings` | sauber |
| `cargo test -p scry-config -p scry-secrets -p scry-integrations` | 497 bestanden, 0 fehlgeschlagen, 1 ignoriert |
| Reviewer-Tests (vorübergehend `crates/secrets/tests/zz_review_p1v7.rs`) | 6 bestanden; clippy `-p scry-secrets --tests` sauber |

## Status der früheren Befunde

| ID | Status | Nachweis |
|---|---|---|
| P1v6-N1 (niedrig, UI-Prüfung `aria-invalid` konnte nicht fehlschlagen) | **behoben** (in `8433c0b`, vor diesem Commit) | `ui/src/settings/secretRef.test.ts:143-147`: Das Formular wird mit dem ausgegebenen Wert neu gezeichnet und auf fehlende `alert` geprüft. Eingetragen in `docs/reviews/README.md:141` |

## Bewertung nach Kriterien

| Kriterium | Gewicht | Teilnote | Begründung |
|---|---|---|---|
| Korrektheit & Robustheit | 30 % | 9.3 | Lesen und App-Liste stimmen für alle vier Schreibweisen überein: leer, `vault:` auf die Quelle, `credman:` nach der Regel, `credman:latinum/github/releases`. Zwei Namen mit derselben Quelle erzeugen keinen Konflikt, und das Update-Token bleibt immer erhalten. Die heutige Konfiguration des Nutzers läuft unverändert weiter. |
| Feature-Vollständigkeit | 20 % | 9.2 | Die Spezifikation („Standardpfade › Scry“, Zeile `github`) ist vollständig umgesetzt: einzige Stelle im Code, Schema, Doku-Tabelle, CHANGELOG. |
| Sicherheit | 15 % | 8.9 | Keine neuen Werte in Meldungen oder Logs. Die Menge der schreibbaren Namen ändert sich nur um den neuen Standard. Abzug N1: SECURITY.md verspricht weiter ein eigenes GitHub-Token mit minimalen Rechten. Dass das gemeinsame Update-Token aller Latinum-Apps für den Status zusätzlich Actions: Read bekommt, ist nicht begründet. |
| Testqualität & Abdeckung | 15 % | 8.9 | Alle Tests sind nachgezogen, und der Abgleichstest deckt den neuen Pfad automatisch ab. Abzug N2: Kein regulärer Test zeigt die Liste mit beiden Einträgen derselben Quelle. Auch der Fall `credman:latinum/github/releases` im GitHub-Feld fehlt. Meine Tests decken beides ab. |
| Codequalität & Architektur | 10 % | 9.2 | Eine Zeile Datenänderung an der einzigen Stelle mit verständlichem Kommentar. Keine Sonderlogik nötig, weil die Konfliktregel schon nach Namen gruppiert. |
| Dokumentation | 10 % | 8.7 | CHANGELOG und `docs/integrations.md:62-68` sind korrekt. Abzug N1: `docs/configuration.md:479`, der Abschnitt „Token“ in `docs/integrations.md:761-765` und SECURITY.md beschreiben weiter ein eigens anzulegendes Token mit Metadata und Actions: Read. Ohne `owners` listet der Standard außerdem nur die Repositories, die das Latinum-Token erreicht. Das steht nur knapp in Zeile 67. |

**Rechnung:**
0.30 × 9.3 + 0.20 × 9.2 + 0.15 × 8.9 + 0.15 × 8.9 + 0.10 × 9.2 + 0.10 × 8.7
= 2.790 + 1.840 + 1.335 + 1.335 + 0.920 + 0.870 = **9.090 → 9.1**

## Neue Befunde

### Hoch
Keine.

### Mittel
Keine.

### Niedrig

**P1v7-N1: Sicherheits- und Konfigurationsdoku beschreiben noch ein eigenes, minimales GitHub-Token**
- Datei:Zeile: `SECURITY.md:177-181`, `docs/configuration.md:479`, `docs/integrations.md:761-765`
- Beschreibung: SECURITY.md sagt „Every system gets its own account or token with the least rights … a fine-grained GitHub token with Metadata and Actions: Read“. Der Standard ist jetzt aber das gemeinsame Update-Token aller Latinum-Apps. Es hat Contents: read, und für den Status muss Actions: Read dazukommen. Damit bekommen Tessera, Cavea und Castellan dieses Recht ebenfalls, weil sie dasselbe Token halten. `configuration.md:479` und der Abschnitt „Token“ in `integrations.md` erklären nur, wie man ein eigenes Token anlegt. Dass das leere Feld das Latinum-Token liest und ohne `owners` nur dessen Repositories listet, steht dort nicht.
- Auswirkung: Die Doku widerspricht der bewussten Entscheidung des Auftraggebers. Ein Leser von SECURITY.md erfährt nicht, dass das Update-Token für den Status erweitert werden muss.
- Vorschlag: In SECURITY.md eine Ausnahme mit Begründung ergänzen: Entscheidung vom 29.11., nur Leserechte, gemeinsames Token. In `configuration.md:479` und im Abschnitt „Token“ einen Satz zum Standard (Latinum-Token, Actions: Read ergänzen) und zur Reichweite ohne `owners` ergänzen.

**P1v7-N2: Kein regulärer Test für zwei Einträge derselben Quelle**
- Datei:Zeile: `crates/config/src/standard.rs:860-895` (Listentest nur mit `env:` für GitHub), `crates/secrets/tests/review_phase1_v5.rs:151-170` (Update-Token-Name nur in authentik)
- Beschreibung: Kein Test prüft, dass ein leeres GitHub-Feld neben dem Update-Token zwei Einträge mit derselben Vault-Quelle ergibt, ohne Konflikt und in ordinaler Reihenfolge. Auch `credman:latinum/github/releases` im GitHub-Feld ist nicht getestet: liest genau diesen Eintrag, steht nur einmal in der Liste. Genau das ist der neue Normalfall dieser Änderung.
- Vorschlag: Die Reviewer-Tests dieses Versuchs übernehmen, z. B. als `crates/secrets/tests/review_phase1_v7.rs`.

## Hinweise (ohne Abzug)

- Der CHANGELOG könnte erwähnen, dass `token = "credman:latinum/github/releases"` weiter funktioniert und dann nur das Update-Token in der Liste steht. Das Verhalten stimmt, mein Test prüft es.
- Integration und Updater senden jetzt dasselbe Token und teilen sich damit dessen Ratenlimit. Wegen der bedingten Anfragen und des Intervalls von 5 Minuten ist das unkritisch.

## Was für 8.5 fehlt

Keine Punkte offen. P1v7-N1 und P1v7-N2 sind Politur.

## Nicht ausgeführt

- Windows-Prüfung (`--target x86_64-pc-windows-gnu`) und die Crate `scry-app`: Sie bauen nur unter Windows, und der Speicherplatz ist knapp. Die geänderten Teile sind plattformunabhängig.
- `ui/`: `npm run check` und `npm test` liefen nicht, weil der Diff die Oberfläche nicht berührt.
- Kein Probestart der App, kein echter Tresor, kein Vault, kein Aufruf von GitHub. Verwendet wurden nur `MemoryStore`.
- Castellan wurde nur gelesen (`AppCredentialManifests.cs`, `AppCredentialCatalog.cs`, `AppCredentialRules.cs`), nicht ausgeführt.

## Tests des Reviewers

`review-tests/phase-1-attempt-7.rs`, ausgeführt als `crates/secrets/tests/zz_review_p1v7.rs`.

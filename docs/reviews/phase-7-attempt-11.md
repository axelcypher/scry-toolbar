# Review Phase 7 – Signier-Secrets (Nachprüfung P7v10-M1, -N1, -N2, PR #25), Versuch 11

**Reviewer:** unabhängiger Review-Agent, Reasoning high
**Commit:** `4db0dc1` („fix(packaging): Befunde aus Phase 7 Versuch 10 (8.8) behoben“), Branch
`claude/project-thread-qeksid`, PR #25 gegen `dev`.
**Geprüft:** der Diff des Commits (`.github/workflows/release.yml`, `scripts/signing.test.mjs`, `docs/releasing.md`)
und der Gesamtdiff `git diff origin/dev...HEAD`. Ganz gelesen habe ich die Jobs `plan` und `build` in `release.yml`
und `planRelease` samt `main('plan')` in `scripts/release-check.mjs`.
**Maßstab:** Befunde aus `docs/reviews/phase-7-attempt-10.md`; Kriterien und Gewichte aus `docs/reviews/README.md`.
**Datum:** 2026-12-02

**Note: 9.2 / 10**: BESTANDEN (Schwelle 8.5)

## Zusammenfassung

Alle drei Befunde aus Versuch 10 sind behoben, und dabei ist nichts kaputtgegangen.

- **P7v10-N1, die Tag-Lücke, ist zu.** Der Schritt „Installer“ bekommt die Secrets nur noch bei
  `(github.ref == 'refs/heads/main' || needs.plan.outputs.publish == 'true')` (`release.yml:99-100`).
  - `planRelease` gibt `publish: true` nur in zwei Fällen aus (`release-check.mjs:148-166`): für einen Push auf
    `main` mit neuer Version, und für ein gepushtes Tag, das zur Version passt und auf `main` liegt. Liegt es nicht
    auf `main`, wirft `planRelease`, und `build` läuft nicht.
  - Ein Lauf von Hand ergibt immer `publish: false` (`:150`). Auf einem Tag baut er deshalb unsigniert und legt nur
    ein Artefakt ab.
  - Statt der vorgeschlagenen Prüfung von `onMain` beim Lauf von Hand ist das die strengere Lösung: Von Hand wird nur
    auf `main` signiert. Sie ist dieselbe wie in Tessera.
- **Wege:**

  | Lauf | `github.ref` | `publish` | Secrets | Ergebnis |
  |---|---|---|---|---|
  | Push auf `main`, neue Version | `refs/heads/main` | `true` | ja | signiert, veröffentlicht |
  | Push auf `main`, Tag vorhanden | `refs/heads/main` | `false` | – | `build` übersprungen (`build: false`) |
  | Tag gepusht, auf `main` | `refs/tags/v…` | `true` | ja | signiert, veröffentlicht |
  | Tag gepusht, nicht auf `main` | `refs/tags/v…` | – | – | `plan` wirft, `build` läuft nicht |
  | Von Hand auf `main` | `refs/heads/main` | `false` | ja | signiert, Artefakt |
  | Von Hand auf Tag oder anderem Branch | sonst | `false` | `''` | unsigniert, Artefakt, Warnung |
  | Push auf `dev` (`testbuild.yml`, unverändert) | `refs/heads/dev` | – | ja | Testbuild signiert |

- **Ausdruck gültig:** Im `env` eines Schritts ist `needs` erlaubt, und `build` hat `needs: plan` (`:61`). Klammer
  und Vorrang stimmen. Weil `publish == 'true'` immer die Secrets bringt, kann der Abbruch für ein veröffentlichtes
  Release ohne Secrets (`:106`) nur bei wirklich fehlenden Secrets greifen.
- **P7v10-M1 ist behoben.** `signing.test.mjs:72-77` geht alle Dateien in `.github/workflows` mit `.yml` und
  `.yaml` durch. Außer den beiden Aufrufern darf keine `secrets.LATINUM_SIGN_`, `secrets['LATINUM_SIGN_…']` oder
  `toJSON(secrets)` enthalten, ohne Groß-/Kleinschreibung. Die Gegenproben aus Versuch 10, die durchgingen, werden
  jetzt alle gefangen.
- **P7v10-N2 ist behoben.** Die Warnung nennt beide Ursachen: Secrets fehlen, oder der Lauf von Hand ist nicht auf
  `main` (`release.yml:113`).
- **Doku:** Kopfkommentar (`release.yml:6`), Kommentar am Schritt (`:92-95`) und `releasing.md:176-178`, `:222`
  beschreiben die neue Regel richtig. Keine Modellnamen, keine internen Adressen.

## Bewertung nach Kriterien

| Kriterium | Gewicht | Teilnote | Begründung |
|---|---|---|---|
| Korrektheit & Robustheit | 30 % | 9.4 | Sperre korrekt, Tag-Lücke geschlossen, kein legitimer Weg gebrochen (Tabelle oben). Die Logik von `planRelease` ist unverändert und durch `release-check.test.mjs` abgedeckt. |
| Feature-Vollständigkeit | 20 % | 9.3 | Der Auftrag ist jetzt vollständig umgesetzt: Sperre, Prüfung aller Workflows, Doku, Warnung. |
| Sicherheit | 15 % | 9.3 | Der gemeinsame Schlüssel geht von Hand nur noch an `main`, ein Tag nur nach der Prüfung der Lage. Fremde Workflows in anderer Schreibweise fallen auf. Die Grenze (versehentlich, nicht absichtlich) ist benannt. |
| Testqualität & Abdeckung | 15 % | 9.0 | Die Prüfung der Aufrufer ist streng (genauer Ausdruck, genau zwei Lesestellen), die Prüfung fremder Workflows jetzt breit. Alle 14 Gegenproben, die gefangen werden sollen, werden gefangen. Abzug: Eine weitere Lesestelle in `release.yml` oder `testbuild.yml` in Kleinschreibung oder als `toJSON(secrets)` bleibt grün (Hinweis). |
| Codequalität & Architektur | 10 % | 9.2 | Kleine, gut kommentierte Änderung, gleicher Ansatz wie in Tessera; der Test bleibt lesbar. |
| Dokumentation | 10 % | 9.0 | Inhaltlich richtig und vollständig. Abzug: Der geänderte Satz in `releasing.md:178` ist nicht neu umgebrochen (127 Zeichen, Hinweis). |

**Gewichtete Rechnung:** 0.30·9.4 + 0.20·9.3 + 0.15·9.3 + 0.15·9.0 + 0.10·9.2 + 0.10·9.0
= 2.820 + 1.860 + 1.395 + 1.350 + 0.920 + 0.900 = **9.245 ≈ 9.2**

## Status früherer Befunde

| Befund | Status | Nachweis |
|---|---|---|
| P7v10-M1 – Test prüft fremde Workflows nur für `ci.yml` | **behoben** | `signing.test.mjs:72-77`. Gegenproben `other.yml`, `other.yaml`, Index-Schreibweise, Kleinschreibung und `toJSON(secrets)` werden gefangen. |
| P7v10-N1 – Start von Hand auf einem Versions-Tag außerhalb von `main` signiert | **behoben** | `release.yml:99-100` mit `release-check.mjs:150-155`. Gegenprobe „Sperre zurück auf `startsWith(github.ref, 'refs/tags/v')`“ wird gefangen. |
| P7v10-N2 – irreführende Warnung auf einem fremden Branch | **behoben** | `release.yml:113`. |
| P7v9-N1 | behoben (Versuch 10, jetzt vollständig) | – |
| P7v2-N2, P7v5-N1 bis N3, P7v6-N1/N2, P7v7-N1 bis N3 | unverändert, nicht Gegenstand | – |

## Befunde

### Hoch

Keine.

### Mittel

Keine.

### Niedrig

Keine.

### Hinweise (kein Befund)

- **Zweite Lesestelle in einem erlaubten Aufrufer:** `signing.test.mjs:63-65` filtert in `release.yml` und
  `testbuild.yml` nur Zeilen mit `secrets.LATINUM_SIGN_` in genau dieser Schreibweise.
  - Eine weitere Zeile mit `secrets.latinum_sign_password` oder `${{ toJSON(secrets) }}` in `release.yml` bleibt
    grün (Gegenproben in `review-tests/phase-7-attempt-11.sh`).
  - Das liegt außerhalb des Bedrohungsmodells. Billig wäre, den Filter mit `/i` zu schreiben und `toJSON(secrets)`
    auch in den Aufrufern zu verbieten.
- `docs/releasing.md:178` ist nach der Änderung 127 Zeichen lang; der Absatz ist sonst auf etwa 100 umgebrochen.
- `review-tests/phase-7-attempt-10.sh` erwartet den alten Ausdruck; `review-tests/phase-7-attempt-11.sh` ersetzt es.

## Was für 8.5 fehlt

Nichts; mit 9.2 bestanden, keine Punkte offen für 8.5.

## Prüfläufe

Linux-Container, kein Windows, kein PowerShell.

| Prüfung | Ergebnis |
|---|---|
| `node --test scripts/signing.test.mjs` (Node 22) | grün: 7 Tests |
| `node --test scripts/release-check.test.mjs` | grün: 7 Tests |
| `bash review-tests/phase-7-attempt-11.sh` (neu; entpackt den Commit mit `git archive` in ein temporäres Verzeichnis, ändert dort je eine Datei) | Unveränderte Kopie grün. **Gefangen:** Sperre entfernt, `&&` zu `\|\|`, Sperre um `workflow_dispatch` erweitert, Sperre zurück auf die Tag-Regel, `publish != 'false'`, `build` statt `publish`, Testbuild-Sperre auf anderen Branch, `ci.yml` liest das Secret, neue Workflows `other.yml` und `other.yaml`, Index-Schreibweise, Kleinschreibung, `toJSON(secrets)`. **Nicht gefangen** (Hinweis): Kleinschreibung oder `toJSON(secrets)` als weitere Zeile in `release.yml`. |
| CI auf GitHub für `4db0dc1` | „Release check“ (enthält `signing.test.mjs`), „User interface“, „Format“ und „Dependencies“ grün; Windows, Linux und MSRV beim Schreiben noch in Arbeit oder in der Warteschlange |
| `cargo`, `npm` | nicht ausgeführt: kein Rust- oder UI-Code geändert |

## Note für den PR-Kommentar

Schulnote (1–6): 1 – Alle drei Befunde sind behoben: Die Secrets gehen nur noch an `main` und an ein Release, das
der Plan veröffentlicht, sodass auch ein Start von Hand auf einem Tag unsigniert bleibt. Der Test durchsucht jetzt
alle Workflows in jeder Schreibweise, und die Warnung nennt den Grund. Offen sind nur Hinweise außerhalb des
Bedrohungsmodells.

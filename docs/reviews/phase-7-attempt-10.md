# Review Phase 7 – Signier-Secrets nur auf `main` und Versions-Tags (Nachtrag, PR #25), Versuch 10

**Reviewer:** unabhängiger Review-Agent, Reasoning high
**Commit:** `e5a3ca1` („fix(packaging): Signier-Secrets im Release nur auf main und Versions-Tags“), Branch
`claude/project-thread-qeksid`, PR #25 gegen `dev`; geprüft wurde der Diff `git diff origin/dev...HEAD`
(`.github/workflows/release.yml`, `scripts/signing.test.mjs`, `docs/releasing.md`), dazu ganz gelesen
`release.yml`, `testbuild.yml` (Schritt „Installer“) und `planRelease` in `scripts/release-check.mjs`
**Maßstab:** Befund P7v9-N1 aus `docs/reviews/phase-7-attempt-9.md`; Kriterien und Gewichte aus
`docs/reviews/README.md`
**Datum:** 2026-12-02

**Note: 8.8 / 10**: BESTANDEN (Schwelle 8.5)

## Zusammenfassung

P7v9-N1 ist im Kern behoben: Der Schritt „Installer“ in `release.yml:98-99` bekommt die Secrets nur noch bei
`(github.ref == 'refs/heads/main' || startsWith(github.ref, 'refs/tags/v'))`. Ein Start von Hand auf einem anderen
Branch baut unsigniert und legt nur ein Artefakt ab (kein Abbruch, weil `publish` dort nie `true` ist).

- **Legitime Wege:**
  - Push auf `dev`: `testbuild.yml:68-69` (unverändert, Sperre auf `refs/heads/dev`) signiert.
  - Push auf `main`: signiert und veröffentlicht.
  - Gepushtes Tag `v*`: `planRelease` wirft, wenn das Tag nicht auf `main` liegt (`release-check.mjs:151-155`); dann
    läuft `build` nicht und sieht die Secrets nie.
  - Start von Hand auf `main`: signiert, Artefakt.
- **Ausdrücke:** gültig. Im `env` eines Schritts sind `github` und `secrets` erlaubt, `&&` bindet stärker als `||`,
  die Klammer um die Ref-Bedingungen ist gesetzt, Ergebnis ohne Treffer ist `''`.
- **Neuer Test** `only dev (test builds) and main or version tags (releases) get the signing secrets`
  (`signing.test.mjs:57-73`): grün, läuft im Job „Release check“ jedes PRs (`ci.yml:170`, auf GitHub für `e5a3ca1`
  grün). Er fängt das Entfernen oder Aufweichen der Sperre in `release.yml` und `testbuild.yml` zuverlässig.
- **Lücke im Test:** „kein anderer Workflow liest die Secrets“ prüft er nur für `ci.yml` mit festem Namen. Ein neu
  angelegter Workflow, der `secrets.LATINUM_SIGN_*` liest, bleibt grün (P7v10-M1). Tessera, Castellan und Cavea
  durchsuchen dafür alle Workflows.
- **Doku** (`releasing.md:176-182`, `:222`): stimmt mit dem Verhalten überein, nennt die fehlende Umgebung im
  kostenlosen Tarif und die bewusste Grenze. Keine Modellnamen, keine internen Adressen.

## Bewertung nach Kriterien

| Kriterium | Gewicht | Teilnote | Begründung |
|---|---|---|---|
| Korrektheit & Robustheit | 30 % | 9.2 | Die Sperre ist korrekt, kein legitimer Weg ist gebrochen. Abzug: Ein Start von Hand auf einem Versions-Tag, das nicht auf `main` liegt, bekommt die Secrets, weil `planRelease` bei `workflow_dispatch` die Lage nicht prüft (P7v10-N1). |
| Feature-Vollständigkeit | 20 % | 8.6 | Sperre und Doku vollständig. Vom Auftrag „Test, dass kein anderer Workflow die Secrets liest“ ist nur der Fall `ci.yml` umgesetzt (P7v10-M1). |
| Sicherheit | 15 % | 8.9 | Der gemeinsame Schlüssel ist für Läufe von Hand an `main` und Tags gebunden; die Grenze ist benannt. Abzüge: P7v10-N1; ein neuer Workflow mit den Secrets fiele keinem Test auf (P7v10-M1). |
| Testqualität & Abdeckung | 15 % | 8.0 | Die Prüfung der beiden Aufrufer ist streng (genauer Ausdruck, genau zwei Lesestellen je Datei, `includes` mit der Sperre). Die Prüfung fremder Workflows deckt nur eine namentlich bekannte Datei ab; Gegenprobe mit `other.yml` und `other.yaml` grün statt rot. |
| Codequalität & Architektur | 10 % | 9.0 | Kleine, gut kommentierte Änderung, gleicher Ausdruck wie in den anderen Latinum-Apps. Kleinigkeit: Die Warnung im Schritt „Installer“ sagt auf einem fremden Branch „No signing certificate configured“, obwohl die Secrets gesetzt sind (P7v10-N2). |
| Dokumentation | 10 % | 9.0 | `releasing.md` und der Kopfkommentar von `release.yml` beschreiben Bindung, Verhalten auf anderen Branches, Kosten und Grenze richtig. Abzug: „a pushed tag must be on `main`“ deckt den Start von Hand auf einem Tag nicht ab (P7v10-N1). |

**Gewichtete Rechnung:** 0.30·9.2 + 0.20·8.6 + 0.15·8.9 + 0.15·8.0 + 0.10·9.0 + 0.10·9.0
= 2.760 + 1.720 + 1.335 + 1.200 + 0.900 + 0.900 = **8.815 ≈ 8.8**

## Status früherer Befunde

| Befund | Status | Nachweis |
|---|---|---|
| P7v9-N1 – Start von Hand von *Release* signiert jeden Branch | **behoben, Rest siehe P7v10-N1** | `release.yml:98-99`; `releasing.md:176-178`, `:222`. Offen nur der Start von Hand auf einem Tag außerhalb von `main`. Die Umgebung mit Branch-Regel ist durch die kostenlose Sperre ersetzt (Entscheidung des Auftraggebers). |
| P7v2-N2, P7v5-N1 bis N3, P7v6-N1/N2, P7v7-N1 bis N3 | unverändert, nicht Gegenstand | – |

## Befunde

### Hoch

Keine.

### Mittel

#### P7v10-M1 – Der Test prüft fremde Workflows nur für `ci.yml`

- **Fundstelle:** `scripts/signing.test.mjs:72`.
- **Problem:** Zugesagt war ein Test, dass kein anderer Workflow die Signier-Secrets liest. Der Test liest aber nur
  `ci.yml`. Der wahrscheinlichste Fall eines Fehlers, ein neu angelegter Workflow (z. B. ein Nightly oder ein
  Debug-Lauf, aus `release.yml` kopiert), bleibt grün. Gegenprobe in `review-tests/phase-7-attempt-10.sh`: ein neues
  `other.yml` bzw. `other.yaml` mit `${{ secrets.LATINUM_SIGN_PASSWORD }}` wird **nicht** gefangen; `ci.yml` mit
  derselben Zeile wird gefangen.
- **Vorschlag:** Alle Dateien in `.github/workflows` durchgehen (`readdirSync`, Endungen `.yml` und `.yaml`) und
  außer `release.yml` und `testbuild.yml` keine Fundstelle von `secrets.LATINUM_SIGN_` zulassen; gern
  ohne Groß-/Kleinschreibung (`/secrets\.latinum_sign_/i`), weil GitHub Secret-Namen so behandelt.

### Niedrig

#### P7v10-N1 – Start von Hand auf einem Versions-Tag außerhalb von `main` signiert

- **Fundstellen:** `scripts/release-check.mjs:150`, `.github/workflows/release.yml:93-99`,
  `docs/releasing.md:177`.
- **Problem:** `planRelease` gibt bei `workflow_dispatch` sofort `build: true` zurück, ohne `onMain` zu prüfen. Wird
  *Release* von Hand auf einem Tag `v…` gestartet, das versehentlich auf einem Feature-Commit liegt (der Push des
  Tags war rot, das Tag bleibt), ist `startsWith(github.ref, 'refs/tags/v')` wahr: Der Lauf signiert diesen Stand
  als Artefakt. „a pushed tag must be on `main`“ stimmt nur für den Push.
- **Vorschlag:** In `planRelease` bei `workflow_dispatch` auf einem Tag ebenfalls `onMain` verlangen (sonst werfen),
  mit einem Fall in `release-check.test.mjs`.

#### P7v10-N2 – Irreführende Warnung auf einem fremden Branch

- **Fundstelle:** `.github/workflows/release.yml:112`.
- **Problem:** Auf einem anderen Branch sind die Secrets gesetzt, die Sperre gibt nur `''` weiter. Die Warnung sagt
  trotzdem „No signing certificate configured“. `testbuild.yml:75-76` unterscheidet diesen Fall bereits mit einem
  `::notice::`.
- **Vorschlag:** Wie im Testbuild: außerhalb von `main` und `refs/tags/v*` ein Hinweis „only runs on main or a
  version tag are signed“.

### Hinweise (kein Befund)

- Auch mit vollständiger Workflow-Suche blieben `${{ toJSON(secrets) }}` oder `secrets['…']` unerkannt. Das liegt
  außerhalb des erklärten Bedrohungsmodells (versehentlicher Lauf, nicht absichtlich geänderter Workflow).

## Was für 8.5 fehlt

Nichts; mit 8.8 bestanden, keine Punkte offen für 8.5. Empfohlen:

1. P7v10-M1: alle Workflows durchsuchen statt nur `ci.yml`.
2. P7v10-N1: Lage des Tags auch beim Start von Hand prüfen.
3. P7v10-N2: Warnung auf fremden Branches wie im Testbuild.

## Prüfläufe

Linux-Container, kein Windows, kein PowerShell.

| Prüfung | Ergebnis |
|---|---|
| `node --test scripts/signing.test.mjs` (Node 22) | grün: 7 Tests |
| `bash review-tests/phase-7-attempt-10.sh` (neu; entpackt den Commit mit `git archive` in ein temporäres Verzeichnis, ändert dort je eine Datei) | unveränderte Kopie grün; gefangen: Sperre entfernt, `&&` nach der Sperre zu `\|\|`, Sperre um `workflow_dispatch` erweitert, Testbuild-Sperre auf anderen Branch, `ci.yml` liest das Secret; **nicht gefangen:** neuer Workflow `other.yml`/`other.yaml` (P7v10-M1), Kleinschreibung, `toJSON(secrets)` |
| YAML-Parse `release.yml` | gültig |
| CI auf GitHub für `e5a3ca1` | Job „Release check“ (enthält `signing.test.mjs`) grün; übrige Jobs beim Schreiben noch in der Warteschlange |
| `cargo`, `npm` | nicht ausgeführt: kein Rust- oder UI-Code geändert |

## Note für den PR-Kommentar

**Schulnote 2 (gut):** Die Sperre in `release.yml` ist korrekt, alle legitimen Wege bleiben intakt und die Doku
benennt Grenze und Kosten. Der neue Test sichert die Sperre gut, prüft fremde Workflows aber nur für `ci.yml`, und der
Start von Hand auf einem Tag außerhalb von `main` signiert noch.

Schulnote (1–6): 2 – Sperre und Doku sauber; der Test übersieht neu angelegte Workflows mit den Secrets, und ein
Start von Hand auf einem Tag außerhalb von `main` bekommt sie noch.

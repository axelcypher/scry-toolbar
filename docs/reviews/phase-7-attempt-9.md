# Review Phase 7 – Signieren mit dem Latinum-Zertifikat (Nachprüfung P7v8-N1 bis N5), Versuch 9

**Reviewer:** Claude (Review-Agent), Reasoning high
**Commit:** `83bcbea` („fix(packaging): Befunde aus Phase 7 Versuch 8 (8.7) behoben“) auf `caa16c0`, Branch
`claude/project-thread-qeksid`, PR #24 gegen `dev`; geprüft wurde nur der Diff `git diff caa16c0 83bcbea`
**Maßstab:** Befunde P7v8-N1 bis N5 aus `docs/reviews/phase-7-attempt-8.md`; Kriterien und Gewichte aus
`docs/reviews/README.md`
**Datum:** 2026-12-02

**Note: 9.0 / 10**: BESTANDEN (Schwelle 8.5)

## Zusammenfassung

Alle fünf Befunde aus Versuch 8 sind behoben. Wo ein Teil bewusst weggelassen wurde (zweite Prüfung des MSI aus
N5), ist das tragfähig begründet. Kaputtgegangen ist nichts.

Geprüft habe ich in einem eigenen Worktree auf `83bcbea`, statisch und mit Node (kein Windows, kein PowerShell):

- **`node --test scripts/signing.test.mjs`:** 6 von 6 grün.
  - Die Tests prüfen ohne festen Fingerabdruck: SHA-1 der `.cer` gleich dem Wert in `installation.md` und
    `releasing.md`, keine fremde 40-stellige Kennung, `CN=Latinum`, EKU nur Code Signing, `ca == false`.
  - Dazu: `sign.ps1` reines ASCII, Liste `@('Valid', 'UnknownError')`, Secrets der Workflows, Pflicht zur
    Signatur bei `publish`, kein „not signed yet“ in `docs/`.
  - Der Schritt läuft im Job *Release check* der CI (`ci.yml:169-170`).
- **Reviewer-Test `review-tests/phase-7-attempt-8.test.mjs`:** jetzt 6 von 6 grün (vorher rot: `befund_P7v8_N1`).
- **YAML** von `ci.yml`, `release.yml` und `testbuild.yml` geparst: gültig.
- **`NotTrusted`** ist überall gleich behandelt:
  - `sign.ps1:71-79` nimmt nur `Valid` und `UnknownError` an.
  - `installation.md:36-40` erklärt `NotTrusted` als „blocked on this PC“.
  - `releasing.md:169-171` nennt `UnknownError` „for an untrusted root“.
  - Das deckt sich mit Tessera, Castellan und Cavea.
- **N3:**
  - Unter `Continue` macht Windows PowerShell 5.1 eine Fehlerzeile von `signtool` höchstens zu einem nicht
    abbrechenden Fehler. `$LASTEXITCODE` wird gelesen, bevor `Stop` zurückkommt (`sign.ps1:60-66`). Die
    Wiederholung greift damit in beiden Fällen, mit und ohne Konsole.
  - Ein abbrechender Fehler im Aufruf beendet das Skript ohnehin.
  - Die Datei bleibt ASCII mit CRLF.
- **Workflow-Ausdrücke:**
  - `${{ github.ref == 'refs/heads/dev' && secrets.X || '' }}` im `env` eines Schritts ist gültig (`secrets` und
    `github` sind dort erlaubt).
  - Ohne Secret oder auf einem anderen Branch ergibt er `''`. Der Schritt meldet dann einen `::notice::` (anderer
    Branch) oder eine `::warning::` (Secret fehlt) (`testbuild.yml:72-79`).

Neu gefunden habe ich eine Lücke in der Branch-Bindung: Der Start von Hand von *Release* signiert weiter jeden
Branch (P7v9-N1).

## Bewertung nach Kriterien

| Kriterium | Gewicht | Teilnote | Begründung |
|---|---|---|---|
| Korrektheit & Robustheit | 30 % | 9.1 | N2 und N3 sind wirksam behoben. Beide Workflows schreiben das PFX nur noch, wenn beide Secrets da sind. Ein PFX ohne Passwort endet damit nicht mehr in drei sinnlosen `signtool`-Versuchen. Kleiner Rest: Fehlt nur das Passwort, sagt die Warnung „No signing certificate configured“. |
| Feature-Vollständigkeit | 20 % | 9.2 | Unverändert vollständig. Neu sind die Warnung beim Start von Hand ohne Secrets und der Hinweis im Testbuild außerhalb von `dev`. |
| Sicherheit | 15 % | 8.8 | Testbuilds anderer Branches bleiben unsigniert. Abzug: Über *Release → Run workflow* lässt sich jeder Branch weiter mit dem gemeinsamen Schlüssel signieren (P7v9-N1). Eine Environment mit Branch-Regel fehlt weiter. |
| Testqualität & Abdeckung | 15 % | 9.0 | Die Reviewer-Tests sind in eine reguläre Suite übernommen, ohne festen Fingerabdruck (eine Erneuerung braucht nur `.cer` und Doku) und in der PR-CI. Die Bindung an `dev` prüft kein Test. `sign.ps1` selbst läuft weiter nur auf dem Windows-Runner. Das sagt `testing.md:59-61` jetzt offen. |
| Codequalität & Architektur | 10 % | 9.0 | Die Änderung ist klein und kommentiert, mit Begründung für `Continue`. Die Tests sind lesbar benannt. Die überlange Zeile `sign.ps1:17` aus N5 ist geblieben. |
| Dokumentation | 10 % | 9.0 | N1 ist behoben. `NotTrusted` ist richtig erklärt, der verwaiste Umbruch ist weg. `releasing.md:175-176` nennt die Bindung der Testbuilds an `dev`. Abzug: `releasing.md:216-218` sagt nicht, dass der Start von Hand von *Release* signiert (P7v9-N1). |

**Gewichtete Rechnung:** 0.30·9.1 + 0.20·9.2 + 0.15·8.8 + 0.15·9.0 + 0.10·9.0 + 0.10·9.0
= 2.730 + 1.840 + 1.320 + 1.350 + 0.900 + 0.900 = **9.04 ≈ 9.0**

## Status früherer Befunde

| Befund | Status | Nachweis |
|---|---|---|
| P7v8-N1 – `testing.md` „Releases are not signed yet“ | **behoben** | `docs/testing.md:59-61`. Test `no document still says that releases are not signed` grün. |
| P7v8-N2 – `NotTrusted` als Normalfall | **behoben** | `sign.ps1:71-79`, `installation.md:36-40`, `releasing.md:169-171`. Test `sign.ps1 accepts only … an intact signature` sichert die Liste. |
| P7v8-N3 – Wiederholung unter `Stop` | **behoben** | `sign.ps1:58-66`: `Continue` nur um den Aufruf, Exit-Code zuerst gesichert. Das ist gleichwertig zum Vorschlag. Die Ausgabe von `signtool` geht weiter an den Bundler, statt über `Write-Host` umgeleitet zu werden. |
| P7v8-N4 – keine automatischen Tests | **behoben** | `scripts/signing.test.mjs`, `ci.yml:169-170`. 6 Tests grün. |
| P7v8-N5 – Kleinigkeiten | **behoben bzw. vertretbar begründet** | Start von Hand ohne Secrets warnt (`release.yml:106-111`). Der Testbuild schreibt das PFX nur mit beiden Secrets (`testbuild.yml:72-79`). Der Umbruch in `installation.md` ist weg. Die zweite MSI-Prüfung entfällt mit Begründung (`sign.ps1` prüft jede Datei direkt nach dem Signieren, der Bundler fasst das MSI danach nicht mehr an); das ist schlüssig. Offen bleibt nur die überlange Zeile `sign.ps1:17` (Politur). |
| P7v2-N2, P7v7-N1 bis N3, P7v5-N1 bis N3, P7v6-N1/N2 | unverändert, nicht Gegenstand | – |

## Befunde

### Hoch

Keine.

### Mittel

Keine.

### Niedrig

#### P7v9-N1 – Der Start von Hand von *Release* signiert jeden Branch

- **Fundstellen:** `.github/workflows/release.yml:14` (`workflow_dispatch`), `:96-97` (Secrets ohne Bedingung),
  `:106-108`; `docs/releasing.md:175-176` und `:216-218`.
- **Problem:**
  - *Release* lässt sich auf jedem Branch von Hand starten. Dann ist `publish` nicht `true`, das Ergebnis wird nur
    als Artefakt abgelegt.
  - Der Schritt „Installer“ bekommt beide Secrets aber unabhängig vom Branch, schreibt das PFX und signiert.
  - Die neue Sperre im Testbuild („Only test builds of `dev` get the certificate“) lässt sich damit ohne Änderung
    einer Datei umgehen.
  - Versuch 8 hatte angenommen, ein Start von Hand baue unsigniert. Das stimmt nur ohne gesetzte Secrets, und die
    sind seit dem 2026-12-02 gesetzt.
- **Vorschlag:**
  - In `release.yml` die Secrets nur bei `needs.plan.outputs.publish == 'true'` oder für `refs/heads/main` bzw.
    Tags weiterreichen, etwa
    `${{ needs.plan.outputs.publish == 'true' && secrets.LATINUM_SIGN_PFX_BASE64 || '' }}`. Der Start von Hand
    bleibt dann unsigniert, und die Warnung aus N5 greift.
  - `releasing.md:216-218` entsprechend ergänzen.

### Hinweise (kein Befund)

- Fehlt im Testbuild auf `dev` nur `LATINUM_SIGN_PASSWORD`, meldet `testbuild.yml:78` „No signing certificate
  configured“. Richtig wäre „incomplete“. Das ist harmlos.
- Die Bindung an `dev` steht nur als Ausdruck im Workflow. Die eigentliche Grenze wäre eine Environment mit
  Branch-Regel (Einstellung des Repositorys).

## Was für 8.5 fehlt

Nichts; mit 9.0 bestanden. Empfohlen:

1. P7v9-N1: die Secrets in `release.yml` nur für veröffentlichende Läufe weiterreichen und `releasing.md` anpassen.
2. Politur: `sign.ps1:17` umbrechen.

## Prüfläufe

Linux-Container, kein Windows, kein Zugang zu GitHub-Läufen (für `83bcbea` waren über die REST-API keine
Check-Runs sichtbar).

| Prüfung | Ergebnis |
|---|---|
| `node --test scripts/signing.test.mjs` (Node 22.23) | grün: 6 Tests |
| `node --test review-tests/phase-7-attempt-8.test.mjs` | grün: 6 Tests (vorher 5 grün, 1 rot) |
| YAML-Parse `ci.yml`, `release.yml`, `testbuild.yml` | gültig |
| `file packaging/sign.ps1`, `git check-attr` | ASCII, CRLF, `eol=crlf` |
| `git grep NotTrusted` (ohne Berichte) | nur die Erklärung „explicitly distrusted/blocked“ in `sign.ps1:72` und `installation.md:38` |
| `cargo`, `npm` | nicht ausgeführt: kein Rust- oder UI-Code geändert |

## Note für den PR-Kommentar

**Schulnote 2 (gut):** Alle Befunde aus Versuch 8 sind wirksam behoben, mit regulären Tests in der PR-CI und
richtig gedeutetem `NotTrusted`. Offen ist nur, dass der Start von Hand von Release weiter jeden Branch signiert.

Schulnote (1–6): 2 – Nachbesserung vollständig und sauber, Tests in der CI; nur die Branch-Bindung des Schlüssels
hat über den Start von Hand von Release noch eine Lücke.

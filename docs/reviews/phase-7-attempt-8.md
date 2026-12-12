# Review Phase 7 – Signieren mit dem Latinum-Zertifikat (Nachtrag, PR #24), Versuch 8

**Reviewer:** Claude (Review-Agent), Reasoning high
**Commit:** `caa16c0` („feat(packaging): mit dem Latinum-Zertifikat signieren“), Branch `claude/project-thread-qeksid`, PR #24 gegen `dev` (ein Commit auf `origin/dev`)
**Maßstab:** Auftrag „Testbuilds und Releases mit dem gemeinsamen, selbst ausgestellten Code-Signing-Zertifikat Latinum signieren“ (CN=Latinum, Fingerabdruck `ACBC5CA496DA5A78048D7257EFC973874D5233E3`, RSA 3072, gültig 2026-12-02 bis 2036-11-29, Secrets `LATINUM_SIGN_PFX_BASE64` und `LATINUM_SIGN_PASSWORD`); Kriterien und Gewichte aus `docs/reviews/README.md`
**Datum:** 2026-12-02

**Note: 8.7 / 10**: BESTANDEN (Schwelle 8.5)

## Zusammenfassung

Der PR stellt das Signieren auf das gemeinsame Latinum-Zertifikat um und macht es für veröffentlichte Releases verpflichtend. Einen Befund der Stufe Hoch oder Mittel habe ich nicht gefunden.

Geprüft habe ich statisch (kein Windows, kein PowerShell, kein Zugang zu GitHub-Läufen):

- **Zertifikat:** `openssl x509 -inform DER -in packaging/latinum-codesign.cer -noout -fingerprint -sha1` ergibt `AC:BC:5C:A4:96:DA:5A:78:04:8D:72:57:EF:C9:73:87:4D:52:33:E3`. Subjekt und Aussteller `CN=Latinum`, RSA 3072, gültig von 2026-12-02 bis 2036-11-29, `CA:FALSE` (kritisch), Key Usage nur *Digital Signature* (kritisch), EKU nur *Code Signing*. Das passt zu Auftrag, `docs/installation.md` (beide Stellen) und `docs/releasing.md`. Als Wurzel importiert, kann es also keine weiteren Zertifikate ausstellen und gilt nur für Code.
- **`sign.ps1` unter Windows PowerShell 5.1:** Der Bundler ruft `powershell -NoProfile -ExecutionPolicy Bypass -File …\sign.ps1 %1` auf (`scripts/release.ps1:94-97`). Die Datei ist reines ASCII mit CRLF, also ohne BOM-Problem. Alle Sprachmittel und Cmdlets gibt es in 5.1:
  - `New-Object X509Certificate2 (Pfad)` und `Reset()`,
  - `Select-String -LiteralPath -SimpleMatch -Quiet` (in 5.1 liefert ein Fehlschlag `$null`, `-not` greift trotzdem),
  - `Get-AuthenticodeSignature -LiteralPath`, auch für MSI,
  - die Zuweisung `$problem = if … elseif …` über mehrere Zeilen in einer Skriptdatei.
- **Annahme nur des Latinum-Zertifikats:** Der erwartete Fingerabdruck kommt aus der eingecheckten `.cer`. Der Vergleich mit `SignerCertificate.Thumbprint` geschieht nach dem Signieren. Ein anderes PFX bricht den Build also ab, bevor etwas veröffentlicht wird.
- **Status bei selbst ausgestelltem Zertifikat:** Bei unbekannter Wurzel (`CERT_E_UNTRUSTEDROOT`) meldet `Get-AuthenticodeSignature` den Status `UnknownError` und füllt `SignerCertificate` trotzdem. `HashMismatch` und `NotSigned` scheitern weiter. Das ist richtig gewählt.
- **Reihenfolge:** Der Bundler signiert die Programme vor dem Einpacken und das MSI zuletzt. Erst danach schreibt `release.ps1` die Prüfsumme (`scripts/release.ps1:118-128`). Eine Updater-Signatur des Bundlers gibt es nicht: Scrys Updater prüft nur `SHA256SUMS.txt` (`crates/update/src/release.rs:40`, `:393`). Die Aussage in `installation.md` stimmt.
- **Workflows:**
  - Beide lesen nur noch die `LATINUM_*`-Secrets, und nur der Schritt „Installer“ sieht sie.
  - Das PFX wird in `RUNNER_TEMP` geschrieben und im `finally` gelöscht.
  - `release.yml` bricht ab, wenn `publish == 'true'` ist und eines der beiden Secrets fehlt. Die Job-Ausgabe ist der String `'true'`, wie `release-check.mjs:220` sie schreibt.
  - Ein Start von Hand (`publish: false`) baut weiter unsigniert. Der Testbuild warnt ohne PFX.
  - YAML ist gültig. Der Ausdruck `${{ needs.plan.outputs.publish }}` stimmt.
- **Keine Secrets im Log:** Weder `sign.ps1` noch die Workflows geben das Passwort oder den Inhalt des PFX aus. Die Meldungen nennen nur Pfade und Fingerabdrücke. Die Befehlszeile des Bundlers enthält kein Secret, weil das Passwort über die Umgebung kommt. Dass das Passwort auf der Befehlszeile von `signtool` steht, ist jetzt offen dokumentiert (`docs/releasing.md:169-170`).

Abzüge gibt es für:

- eine veraltete Aussage in `docs/testing.md` (N1),
- die falsche Deutung des Status `NotTrusted` (N2),
- eine Wiederholungsschleife, deren Wirkung unter 5.1 von der Umleitung der Fehlerausgabe abhängt (N3),
- fehlende automatische Tests (N4),
- ein paar Kleinigkeiten (N5).

### Abgleich mit dem Auftrag

| Vorgabe | Umsetzung | Ergebnis |
|---|---|---|
| Signieren mit Latinum, öffentlicher Teil als `packaging/latinum-codesign.cer` | `.cer` eingecheckt, `.gitattributes` `*.cer binary`. `sign.ps1:26-27` liest den Fingerabdruck daraus, `:70` lehnt jeden anderen Unterzeichner ab. | erfüllt, Fingerabdruck per openssl bestätigt |
| Secrets `LATINUM_SIGN_PFX_BASE64`, `LATINUM_SIGN_PASSWORD` | `release.yml:96-97`, `testbuild.yml:67-68`. Die alten `SCRY_SIGN_*`-Secrets liest nichts mehr (per `grep` geprüft). | erfüllt |
| Testbuilds signiert | `testbuild.yml:71-81`; ohne PFX eine `::warning::` (`:75`) | erfüllt |
| Releases signiert | `release.yml:102-105`: Wird veröffentlicht und fehlt ein Secret, scheitert der Lauf. | erfüllt |
| Prüfung ohne `signtool verify /pa` | `sign.ps1:66-75` prüft mit `Get-AuthenticodeSignature`: Unterzeichner, Status, Zeitstempel | erfüllt (zu `NotTrusted` siehe N2) |
| Zeitstempel | `/tr … /td SHA256`. Ohne Zeitstempel scheitert der Build (`:74`). | erfüllt |
| Doku | `installation.md` (neuer Abschnitt *Signature*), `releasing.md` (*Code signing*, Ablauf), `SECURITY.md`, `CHANGELOG.md` | erfüllt bis auf N1 und N2 |

## Bewertung nach Kriterien

| Kriterium | Gewicht | Teilnote | Begründung |
|---|---|---|---|
| Korrektheit & Robustheit | 30 % | 8.7 | Ablauf, Reihenfolge und Workflow-Ausdrücke stimmen. Die Prüfung des Unterzeichners ist für ein selbst ausgestelltes Zertifikat richtig gewählt (`UnknownError` bei unbekannter Wurzel, Hash-Fehler scheitern), und ohne Secrets wird nichts veröffentlicht. Abzüge: Die Wiederholung bei einem nicht antwortenden Zeitstempelserver greift unter 5.1 mit `Stop` möglicherweise nie (N3). Akzeptiert wird auch `NotTrusted` (ausdrücklich misstraut, N2). Nach dem Build prüft keine eigene Stelle, dass das MSI in `dist\` signiert ist (N5). |
| Feature-Vollständigkeit | 20 % | 9.2 | Alles aus dem Auftrag ist umgesetzt. Dazu kommen die Bindung an die eingecheckte `.cer`, die Pflicht zur Signatur beim Veröffentlichen, die Warnung im Testbuild und die Anleitung zum Prüfen und Vertrauen für Nutzer. |
| Sicherheit | 15 % | 8.8 | Das Zertifikat ist auf die `.cer` festgelegt, das PFX wird gelöscht, nichts landet im Log, die Secrets sieht nur ein Schritt. Die Zertifikatserweiterungen (`CA:FALSE`, nur Code Signing) begrenzen den Schaden eines Imports als Wurzel. Hingenommen und dokumentiert: das Passwort auf der Befehlszeile von `signtool` (P7v2-N2). Neu, aber nicht im PR zu lösen: Das Zertifikat liegt in den Secrets von fünf Repositories, und ein Start von Hand auf einem beliebigen Branch signiert. Wer Schreibrechte in einem der fünf Repositories hat, kann also Code erzeugen, dem Nutzer mit importiertem Zertifikat vertrauen. `installation.md` nennt das Vertrauen in alle Latinum-Apps, `SECURITY.md` nennt diese Reichweite nicht. |
| Testqualität & Abdeckung | 15 % | 7.8 | Es gibt keinen automatischen Test. `sign.ps1` läuft erst im Testbuild nach dem Merge auf `dev` und im Release, nicht in der PR-CI. Die eingebaute Prüfung „installation.md nennt den Fingerabdruck“ deckt `releasing.md` nicht ab. Meine Reviewer-Tests zeigen, dass sich das mit Node ohne Windows prüfen lässt (N4). |
| Codequalität & Architektur | 10 % | 8.8 | Das Skript ist kurz und klar kommentiert, mit Begründung für jede Entscheidung (kein `verify /pa`, Wiederholung, Statuswerte). Die Fehlermeldungen sagen, was zu tun ist. Ungewöhnlich ist, dass eine Doku-Datei Eingabe des Signierskripts ist: Jeder lokale Build scheitert, wenn `installation.md` fehlt oder den Fingerabdruck nicht nennt. Das ist bewusst so gewählt und dokumentiert, die bessere Stelle für diese Prüfung wäre aber ein Test (N4). |
| Dokumentation | 10 % | 8.4 | Fingerabdruck, Gültigkeit, Secrets, Ablauf, Erneuerung und das Verhalten ohne Secrets stimmen mit Code und `.cer` überein. Die PowerShell-Befehle in `installation.md` sind richtig: Vergleich ohne Groß-/Kleinschreibung, `Export-Certificate` schreibt DER, `Import-Certificate` in `LocalMachine\Root` und `TrustedPublisher`. Abzüge: `docs/testing.md:59-60` sagt noch „Releases are not signed yet“ (N1). `NotTrusted` ist als Normalfall beschrieben (N2). Dazu ein verwaister Zeilenumbruch (N5). |

**Rechnung:** 0.30 · 8.7 + 0.20 · 9.2 + 0.15 · 8.8 + 0.15 · 7.8 + 0.10 · 8.8 + 0.10 · 8.4
= 2.610 + 1.840 + 1.320 + 1.170 + 0.880 + 0.840 = **8.660 → 8.7**

## Status früherer Befunde

| Befund | Status | Nachweis |
|---|---|---|
| P7v2-N2 – Signiergeheimnisse während `release.ps1` und im Bundler sichtbar | offen, jetzt dokumentiert | Das Muster ist unverändert (`release.yml:93-112`, `testbuild.yml:64-81`). `docs/releasing.md:169-170` nennt jetzt ausdrücklich das Passwort auf der Befehlszeile von `signtool`. |
| P7v7-N1, P7v7-N2 | offen, unberührt | `scripts/release-check.mjs` und `release-check.test.mjs` sind nicht geändert. |
| P7v7-N3 (Concurrency, flacher Buildordner, Tests) | offen, unberührt | `release.yml:19-22` und `testbuild.yml` außerhalb des Schritts „Installer“ sind unverändert. Der Hinweis zu Starts von Hand auf beliebigen Branches gilt jetzt für das gemeinsame Zertifikat (siehe Sicherheit). |
| P7v5-N1 bis N3, P7v6-N1, P7v6-N2 | offen, unberührt | Updater und App-Start sind nicht geändert. |

## Befunde

### Hoch

Keine.

### Mittel

Keine.

### Niedrig

#### P7v8-N1 – `docs/testing.md` sagt noch, Releases seien nicht signiert

- **Fundstelle:** `docs/testing.md:59-60` („Releases are not signed yet (see [releasing](releasing.md#code-signing))“).
- **Problem:** Das widerspricht jetzt `releasing.md`, `installation.md`, `SECURITY.md` und dem Changelog.
- **Beleg:** Reviewer-Test `befund_P7v8_N1` scheitert.
- **Vorschlag:** Den Satz streichen oder durch einen Verweis auf [installation](installation.md#signature) ersetzen. `testing.md:23` („It is unsigned“) meint den lokalen `cargo build` und stimmt.

#### P7v8-N2 – `NotTrusted` heißt „ausdrücklich misstraut“, nicht „noch nicht vertraut“

- **Fundstellen:**
  - `docs/installation.md:36-38`: „The status is `UnknownError` or `NotTrusted` as long as Windows does not trust the certificate“.
  - `packaging/sign.ps1:66-67` und `:73`.
  - `docs/releasing.md:168-169`.
- **Problem:** PowerShell bildet nur `TRUST_E_EXPLICIT_DISTRUST` auf `NotTrusted` ab. Das tritt ein, wenn das Zertifikat unter *Nicht vertrauenswürdige Zertifikate* (`Disallowed`) liegt, also vom Nutzer oder Administrator gesperrt wurde. Ein bloß unbekanntes, selbst ausgestelltes Zertifikat (`CERT_E_UNTRUSTEDROOT`) ergibt `UnknownError`.
- **Folgen:**
  - Für Nutzer ist die Doku irreführend. `NotTrusted` ist ein Warnsignal, kein Normalfall.
  - Im Skript ist die Annahme auf dem Runner harmlos, weil dort niemand Latinum sperrt. Sie ist aber unnötig breit.
- **Vorschlag:**
  - In `installation.md` nur `UnknownError` (unbekannte Wurzel) und `Valid` als erwartet nennen und `NotTrusted` als „gesperrt“ erklären.
  - In `sign.ps1` `NotTrusted` aus der Liste nehmen, oder bei `UnknownError` zusätzlich prüfen, dass `StatusMessage` die nicht vertrauenswürdige Wurzel meint.

#### P7v8-N3 – Die Wiederholung beim Signieren hängt davon ab, dass PowerShell die Fehlerausgabe von `signtool` nicht umleitet

- **Fundstellen:**
  - `packaging/sign.ps1:22` (`$ErrorActionPreference = 'Stop'`).
  - `packaging/sign.ps1:58-64` (Schleife mit drei Versuchen).
  - dagegen `scripts/release.ps1:34-36`: „in Windows PowerShell 5.1 'Stop' would turn them into errors“.
- **Problem:**
  - Das Repository nimmt selbst an, dass Windows PowerShell 5.1 mit `Stop` die Fehlerausgabe nativer Programme zu Fehlern macht. In 5.1 geschieht das, wenn PowerShell die Ein- und Ausgabe des Kindprozesses abfängt, etwa ohne Konsolenfenster.
  - Trifft das unter dem Bundler zu, beendet schon die erste Fehlerzeile von `signtool` (etwa „SignTool Error: The specified timestamp server either could not be reached …“) das Skript mit einem Ausnahmefehler. Die Schleife käme nie zum zweiten Versuch.
  - Das Ergebnis wäre dasselbe wie vor dem PR (Abbruch beim ersten Fehler). `releasing.md:155-156` sagt aber zwei weitere Versuche zu.
  - Mit Konsole (der wahrscheinliche Fall auf dem Runner) greift die Wiederholung. Prüfen konnte ich es nicht.
- **Vorschlag:** Den Aufruf ausdrücklich von `Stop` lösen, etwa so:

  ```powershell
  $previous = $ErrorActionPreference
  $ErrorActionPreference = 'Continue'
  try { & $signtool @arguments 2>&1 | ForEach-Object { Write-Host $_ } }
  finally { $ErrorActionPreference = $previous }
  ```

  Danach wie bisher `$LASTEXITCODE` auswerten. Das deckt beide Fälle ab.

#### P7v8-N4 – Keine automatischen Tests; die Prüfung von Doku und `.cer` läuft erst nach dem Merge

- **Fundstellen:** `packaging/sign.ps1:28-31`. `.github/workflows/ci.yml` ruft weder `release.ps1` noch `sign.ps1` auf.
- **Problem:**
  - Die Bindung „`installation.md` nennt den Fingerabdruck der `.cer`“ wird nur im Testbuild nach dem Merge auf `dev` und im Release geprüft. Ein PR, der `.cer` oder Doku falsch ändert, ist in der CI grün und bricht erst den nächsten Testbuild.
  - `releasing.md` (Fingerabdruck und Ablaufdatum) prüft niemand.
  - Für die Workflows (Secrets-Namen, Pflicht zur Signatur bei `publish`) gibt es keinen Test.
- **Beleg:** Meine Reviewer-Tests `review-tests/phase-7-attempt-8.test.mjs` (Node, ohne Windows) prüfen genau das. Fünf von ihnen sind grün:
  - SHA-1 der `.cer` gleich dem Fingerabdruck in beiden Doku-Dateien,
  - die Zertifikatsfelder,
  - ASCII in `sign.ps1`,
  - Secrets und `publish`-Pflicht in den Workflows,
  - die Reihenfolge der Prüfungen in `sign.ps1`.
- **Vorschlag:** Die Tests (ohne `befund_`) in eine reguläre Suite übernehmen, etwa neben `scripts/release-check.test.mjs`, und im Job `release-check` der CI mit ausführen.

#### P7v8-N5 – Kleinigkeiten

- **Signatur im Ergebnis ungeprüft:** `release.yml:111-118` und `:140-148`.
  - Dass das veröffentlichte MSI signiert ist, folgt allein daraus, dass der Bundler `signCommand` für das MSI aufruft. Das tut er heute.
  - Ein abschließendes `Get-AuthenticodeSignature` auf `dist\Scry-*.msi` im Schritt „Installer“ wäre eine billige zweite Sicherung, wenn `publish == 'true'` ist (Unterzeichner gleich Fingerabdruck der `.cer`).
- **Start von Hand ohne Secrets:** `release.yml:106-110` baut unsigniert ohne Warnung. `testbuild.yml:75` warnt in diesem Fall.
- **PFX ohne Passwort:** Fehlt im Testbuild nur `LATINUM_SIGN_PASSWORD`, lässt `sign.ps1:54` `/p` weg. `signtool` scheitert dann dreimal, mit 15 s Wartezeit, und die Meldung nennt das fehlende Secret nicht. Eine Prüfung wie in `release.yml:103` auch im Testbuild wäre klarer.
- **Politur:** `docs/installation.md:36-38`, verwaister Zeilenumbruch („The status / is / `UnknownError` …“). Ähnlich lange Zeilen in `sign.ps1:17` und `releasing.md:166`.

## Zu den ungeprüften Teilen

- **Kein Lauf unter Windows:** Kein PowerShell, kein `signtool`, kein Bundler. Alles ist gelesen und gegen das bekannte Verhalten von Windows PowerShell 5.1 und `Get-AuthenticodeSignature` geprüft.
- **Restrisiko Zeitstempel:** Unter 5.1 muss `TimeStamperCertificate` bei einem RFC-3161-Zeitstempel (`/tr`) auch dann gefüllt sein, wenn die Kette an der unbekannten Wurzel scheitert. Nach meinem Kenntnisstand ist das auf Windows 10/11 so. Andernfalls scheitert jeder signierte Build laut (`sign.ps1:74`), nicht still. Der erste Testbuild nach dem Merge zeigt es. Bitte prüfen, dass er die Zeile `sign.ps1: signed … (Latinum …, timestamped, status UnknownError)` für `scryctl.exe`, `scry.exe`, die beiden WiX-DLLs und das MSI ausgibt.
- **Secrets im Repository:** Dass `LATINUM_SIGN_PFX_BASE64` und `LATINUM_SIGN_PASSWORD` gesetzt sind, konnte ich ohne GitHub-Zugang nicht prüfen.

## Was für 8.5 fehlt

Nichts; der Nachtrag ist mit 8.7 bestanden. Empfohlen:

1. N1: den veralteten Satz in `docs/testing.md` korrigieren.
2. N2: `NotTrusted` richtig erklären und im Skript nicht mehr annehmen.
3. N3: den Aufruf von `signtool` von `$ErrorActionPreference = 'Stop'` lösen, damit die zugesagte Wiederholung sicher greift.
4. N4: die Reviewer-Tests in die CI übernehmen.

## Prüfläufe

Linux-Container, kein Windows, kein Zugang zu GitHub-Läufen.

| Prüfung | Ergebnis |
|---|---|
| `openssl x509 -inform DER -in packaging/latinum-codesign.cer -noout -fingerprint -sha1 -text` | `ACBC5CA4…5233E3`, CN=Latinum (selbst ausgestellt), RSA 3072, 2026-12-02 17:37:17 bis 2036-11-29 17:37:17 UTC, `CA:FALSE`, nur Code Signing |
| Kodierung `packaging/sign.ps1` | ASCII, CRLF im Arbeitsbaum (`eol=crlf`) |
| YAML-Parse `release.yml`, `testbuild.yml` | gültig |
| `node --test scripts/release-check.test.mjs` | grün: 7 Tests |
| `grep` nach `SCRY_SIGN_PFX_BASE64`, „not signed yet“ und unsigniert in Doku und Workflows | nur `docs/testing.md:59` veraltet (N1) |
| Reviewer-Tests `review-tests/phase-7-attempt-8.test.mjs` | 6 Tests: 5 grün, 1 rot als Beleg für P7v8-N1 |
| `cargo`, `npm` | nicht ausgeführt: Der PR ändert keinen Rust- oder UI-Code |

## Note für den PR-Kommentar

**Schulnote 2 (gut):** Das Signieren mit dem Latinum-Zertifikat ist sauber, sicher und richtig dokumentiert umgesetzt; es bleiben nur Kleinigkeiten (ein veralteter Doku-Satz, die Deutung von `NotTrusted`, die Wiederholung unter `Stop`, fehlende CI-Tests).

Schulnote (1–6): 2 – Vollständig und sicher umgesetzt, Fingerabdruck und Ablauf stimmen; Abzüge nur für niedrige Befunde in Doku, Robustheit der Wiederholung und Tests.

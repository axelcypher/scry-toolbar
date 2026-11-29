# Review Phase 1 – Foundation, Nachtrag „Zugangsdaten: abgetippter Platzhalter, credman:-Namen unter apps/“ (Versuch 6)

- **Phase:** 1 (Foundation: Konfiguration, Secrets), Nachtrag
- **Versuch:** 6
- **Commit:** `eb19028` („fix(zugangsdaten): abgetippter Platzhalter wird kein Name außerhalb der App-Liste, Befunde aus Versuch 5“), Basis `c038503`
- **Reviewer:** unabhängiger Review-Agent, Reasoning-Stufe *high*
- **Maßstab:** `docs/reviews/phase-1-attempt-5.md`, die gemeinsame Spezifikation `zugangsdaten/spezifikation.md` (Abschnitte „Verweise in den Apps“ mit der Ergänzung vom 29.11. abends, „Abgleichstest“) und `docs/reviews/README.md`

**Note: 9.1 / 10**: BESTANDEN (Schwelle 8.5)

**Schulnote: 1,7.** Der mittlere Befund aus Versuch 5 ist an beiden Enden behoben:
- Im Backend ist ein `credman:`-Name unter `apps/` außerhalb der Regel ein Fehler mit Code. Der Eintrag wird übersprungen.
- In der Oberfläche steht ein leeres Feld mit Standard jetzt auf der Quelle „Vault“. Der abgetippte Platzhalter wird damit genau der Standard.

Die drei niedrigen Befunde sind ebenfalls erledigt. Abzug gibt es nur für eine UI-Prüfung, die nicht fehlschlagen kann, und für kleine Ungenauigkeiten im Wortlaut.

## Zusammenfassung

Geprüft wurde `git diff c038503..eb19028` (16 Dateien, +1087/−15).

- **Backend:**
  - `SecretRef::from_str` (`crates/config/src/secret_ref.rs:138-144`) lehnt einen Namen ab, wenn beides gilt: Er beginnt mit `apps/` oder `apps#` (ohne Groß/Klein, nach dem Trimmen; `under_rule_mount`, `:176-183`), und `credman_source` liefert nichts. Die Meldung ist `CREDMAN_APPS`, der Code `secret-credman-apps`.
  - `humanize` (`load.rs:947`) bildet den Code ab. Der Lader überspringt den Eintrag dann mit der Wirkung `entry-skipped`, wie bei jedem ungültigen Verweis.
  - In der App-Liste steht weder der Name noch der Standard dieser Integration (mein Test).
- **Oberfläche:**
  - `secretRefProblem` prüft dieselbe Regel (`ui/src/settings/secretRef.ts:77-79`). `credmanRuleSource` (`:44-52`) spiegelt `credman_source`: erstes Segment genau `apps`, Pfad 1–8 Segmente, kein `data/` am Anfang bei mehr als einem Segment, Feld höchstens 64 Zeichen, höchstens 256 Zeichen.
  - `Field.svelte:107-109` wählt für ein leeres Feld mit Standard die Quelle `vault`, sofern das Feld sie anbietet. Das Vault-Zugangsfeld selbst hat keinen Standard und bleibt deshalb bei `credman`.
  - Ein Name nach der Regel zeigt „Castellan legt diesen Eintrag aus Vault an (…#FELD)“ statt „nur unter scry/“.
- **Abgrenzung:** `apps` allein, `apps-old/…`, `appsx#y` und `scry/apps#x` bleiben von Hand gepflegte Namen (mein Test). Das entspricht dem Wortlaut der Spezifikation („beginnt mit `apps/` oder `apps#`“).
- **Übernommene Tests:** Die Reviewer-Tests aus Versuch 5 sind als `crates/secrets/tests/review_phase1_v5.rs` übernommen, mit umgedrehter Erwartung bei P1v5-N1. Dazu kommen drei UI-Tests in `secretRef.test.ts`.

**Prüfläufe (Linux):**

| Befehl | Ergebnis |
|---|---|
| `cargo fmt --all -- --check` | sauber |
| `cargo clippy --workspace --exclude scry-app --all-targets -- -D warnings` | sauber |
| `cargo test --workspace --exclude scry-app` | 855 bestanden, 0 fehlgeschlagen, 1 ignoriert |
| `ui/`: `npm run check` | 0 Fehler, 0 Warnungen (4527 Dateien) |
| `ui/`: `npm test` | 365 bestanden |
| Reviewer-Tests Rust (vorübergehend `crates/secrets/tests/zz_review_p1v6.rs`) | 2 bestanden |
| Reviewer-Tests UI (vorübergehend `ui/src/review/zz-review-p1v6.test.ts`) | 3 bestanden |

## Status der früheren Befunde

| ID | Status | Nachweis |
|---|---|---|
| P1v5-N1 (mittel, abgetippter Platzhalter wird Name außerhalb der Liste) | **behoben** | `secret_ref.rs:138-144` und `:176-183`, `secretRef.ts:77-79`, `Field.svelte:107-109`. Tests: `review_phase1_v5.rs::gezeigter_standard_als_credman_name_ist_ein_fehler`, die UI-Tests „an empty field with a standard has the source "Vault"“ und „the shown default as a Credential Manager name is refused“, dazu meine Tests (Quelle bewusst auf „Windows-Tresor“ gestellt und dann abgetippt: abgelehnt; ungültiger Name überspringt den Eintrag). |
| P1v5-N2 (niedrig, „nur unter scry/“ bei Namen nach der Regel) | **behoben** | `Field.svelte:117-118`, `:331-334`; `texts.ts` `secret.rule`; UI-Test „a name under the rule says that Castellan fills it“ |
| P1v5-N3 (niedrig, Doku zu Formular und Sicherheit) | **behoben** | `docs/settings.md:105-110` (Platzhalter mit `#`, Quelle „HashiCorp Vault“) und `:115` (Tabellenzeile); `SECURITY.md:48-51`; `docs/configuration.md:508` |
| P1v4-N2 (niedrig, Reihenfolge der Konfliktfelder) | **behoben** | `crates/config/src/standard.rs:512-513` und `:538` nennen jetzt „by type in the order of the types, within a type in configuration order“ |

## Bewertung nach Kriterien

| Kriterium | Gewicht | Teilnote | Begründung |
|---|---|---|---|
| Korrektheit & Robustheit | 30 % | 9.2 | Die Regel ist in Rust und TS gleich, die Grenzfälle stimmen (`apps/`, `apps#`, Groß/Klein, Leerraum vor dem Namen, `apps/data/x/…`, abschließender `/`). Der Standard als Quelle „Vault“ beseitigt die Ursache, statt sie nur zu melden. Wie bei jedem ungültigen Verweis wird der Eintrag übersprungen und klar gemeldet. Kein Rückgriff auf Vault, keine Werte in Fehlern. Kleiner Abzug: Ein bisher funktionierender Name `credman:Apps/…` (Windows vergleicht Namen ohne Groß/Klein) schaltet die Integration jetzt ab. Die Spezifikation will das so, CHANGELOG nennt die Ablehnung. |
| Feature-Vollständigkeit | 20 % | 9.2 | Alles aus der Ergänzung vom 29.11. abends ist umgesetzt: Ablehnung in Backend und Oberfläche, die Meldung nennt beide Schreibweisen, das leere Feld steht auf „Vault“. Dazu alle offenen Punkte aus Versuch 5. |
| Sicherheit | 15 % | 9.2 | Die Menge der von Hand schreibbaren Namen wird kleiner, nicht größer. SECURITY.md ist nachgezogen. Werte erscheinen nirgends. |
| Testqualität & Abdeckung | 15 % | 9.0 | Rust: Parser-Test mit Positiv- und Negativliste, Lade-Test mit Code, übernommene Reviewer-Tests. UI: Tests für Regelquelle, Problem und Formular. Abzug P1v6-N1: Eine neue UI-Prüfung kann in diesem Testaufbau nicht fehlschlagen. Der Weg „Quelle bewusst ‚Windows-Tresor‘ und dann abgetippt“ ist nicht getestet; mein Test deckt ihn ab. |
| Codequalität & Architektur | 10 % | 9.1 | Die Regel steht an einer Stelle je Sprache. Die TS-Fassung ist als Spiegel von `credman_source` dokumentiert und mit denselben Grenzfällen getestet. `under_rule_mount` ist knapp und sicher (`get(..len)`, nur ASCII). |
| Dokumentation | 10 % | 9.0 | CHANGELOG, configuration.md, settings.md, SECURITY.md und README der Reviews stimmen mit dem Verhalten überein. Kleinigkeiten unter Hinweise. |

**Rechnung:**
0.30 × 9.2 + 0.20 × 9.2 + 0.15 × 9.2 + 0.15 × 9.0 + 0.10 × 9.1 + 0.10 × 9.0
= 2.760 + 1.840 + 1.380 + 1.350 + 0.910 + 0.900 = **9.140 → 9.1**

## Neue Befunde

### Hoch
Keine.

### Mittel
Keine.

### Niedrig

**P1v6-N1: Die UI-Prüfung `aria-invalid` nach der Eingabe kann nicht fehlschlagen**
- Datei:Zeile: `ui/src/settings/secretRef.test.ts:143`
- Beschreibung: Der Test rendert `SchemaForm` mit einem `value` über Getter und Setter (keine reaktive Quelle). Nach `fireEvent.change` wird der Wert zwar nach außen gegeben, das Feld zeichnet sich aber nicht neu. `aria-invalid` bleibt deshalb immer `'false'`. Mein Test zeigt das: Nach der Eingabe des ungültigen `vault:apps/server/gitea/api-scry` (ohne `#`) bleibt `aria-invalid` ebenfalls `'false'`. Die Prüfung auf `value.token` in derselben Zeile davor ist dagegen aussagekräftig.
- Auswirkung: Die Prüfung gibt Scheinsicherheit. Ein Fehler, bei dem der abgetippte Standard in der Quelle „Vault“ als ungültig gilt, fiele hier nicht auf.
- Vorschlag: Den Wert als `$state` in einer Testhülle halten oder nach der Eingabe mit dem neuen Wert neu rendern und dann prüfen, dass kein `alert` erscheint, wie in meinem ersten UI-Test.

## Hinweise (ohne Abzug)

- **Wortlaut der Meldung:** Die Meldungen (`secret_ref.rs:73-75`, `messages.ts:28`, `texts.ts` `secret.problem.credman-apps`) nennen die richtige `credman:`-Form als „apps/<path>/<FIELD>“ ohne das Präfix `credman:`. Die Spezifikation schreibt `credman:apps/<pfad>/<FELD>`. Aus dem Zusammenhang ist es verständlich. Tessera und Cavea formulieren es genauso.
- **Modul-Doku des Abgleichstests:** `crates/integrations/tests/credential_consistency.rs:15-16` spricht von „von Hand gepflegte `credman:`-Namen außerhalb der Regel“. Seit dieser Änderung heißt das genau „außerhalb von `apps/`“, denn andere Namen unter `apps/` sind ungültig. Inhaltlich stimmt der Satz trotzdem.

## Was für 8.5 fehlt

Keine Punkte offen. P1v6-N1 ist Politur.

## Nicht ausgeführt

- Windows-Prüfung (`--target x86_64-pc-windows-gnu`) und die Crate `scry-app`: Sie bauen nur unter Windows, und der Speicherplatz war knapp. Die geänderten Teile (`scry-config`, Tests in `scry-secrets`, UI) sind plattformunabhängig.
- Kein Probestart der App, kein echter Tresor, kein Vault. Verwendet wurden nur `MemoryStore` und Attrappen.

## Tests des Reviewers

`review-tests/phase-1-attempt-6.rs` (ausgeführt als `crates/secrets/tests/zz_review_p1v6.rs`) und
`review-tests/phase-1-attempt-6.test.ts` (ausgeführt als `ui/src/review/zz-review-p1v6.test.ts`).

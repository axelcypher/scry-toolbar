# Review Phase 1 – Foundation, Nachtrag „Zugangsdaten aus Standardpfaden, Behebung“ (Versuch 4)

- **Phase:** 1 (Foundation: Konfiguration, Secrets), Nachtrag „Zugangsdaten aus Standardpfaden,
  Behebung“
- **Versuch:** 4
- **Commit:** `f41a295` („Beispiele für Vault-Verweise nach der neuen Struktur“), Basis `aff3366`;
  Gegenstand `c7fa86e` (Behebung P1v3-N1 bis N6) und `f41a295`
- **Reviewer:** unabhängiger Review-Agent
- **Maßstab:** Bericht `docs/reviews/phase-1-attempt-3.md`, gemeinsame Spezifikation
  `zugangsdaten/spezifikation.md` (Abschnitte „App-Liste (Manifest)“ und „Castellan“) und
  `docs/reviews/README.md`

**Note: 9.0 / 10** — BESTANDEN (Schwelle 8.5)

**Schulnote: 2+** — Alle sechs Befunde aus Versuch 3 sind wirksam und getestet behoben, ohne dass
bisher gültige Konfigurationen neu als Fehler gelten. Abzug nur für zwei kleine Politurpunkte (ein
übersehenes Beispiel in der Oberfläche, eine ungenaue Aussage zur Reihenfolge).

## Zusammenfassung

Geprüft wurde `git diff aff3366 f41a295` (29 Dateien, +2230/−235) in einem eigenen Worktree, dazu
die geänderten Dokus (CHANGELOG.md, SECURITY.md, docs/architecture.md, docs/configuration.md,
docs/integrations.md, docs/settings.md, docs/reviews/README.md) und eigene Tests.

Prüfläufe (Linux, cargo 1.97.0):

| Befehl | Ergebnis |
|---|---|
| `cargo fmt --all -- --check` | sauber |
| `cargo clippy --workspace --all-targets --exclude scry-app -- -D warnings` | sauber |
| `cargo clippy --workspace --all-targets --target x86_64-pc-windows-gnu -- -D warnings` | sauber (inkl. `scry-app`, eigens mit `-p scry-app -v` nachgeprüft) |
| `cargo test --workspace --exclude scry-app` | 837 bestanden, 0 fehlgeschlagen, 1 ignoriert (darunter die übernommenen Reviewer-Tests `review_phase1_v3`: 10 bestanden) |
| `ui/`: `npm run check` | 0 Fehler, 0 Warnungen |
| `ui/`: `npm test` | 43 Dateien, 357 Tests bestanden |
| Reviewer-Tests (`review-tests/phase-1-attempt-4.rs`, vorübergehend als `crates/secrets/tests/review_phase1_v4.rs`) | 8 bestanden; `rustfmt`- und `clippy -D warnings`-sauber |

**Gesamteindruck.** Die Behebung ist gründlich und folgt den Vorschlägen aus Versuch 3 oder
begründet die Abweichung (N6). Hervorzuheben:

- Die Konfliktregel (N3) steht an einer Stelle (`standard::conflicts`) und wird an den drei
  nötigen Orten angewandt: als Fehler an jedem Feld bei der Prüfung der Konfiguration, beim Lesen
  (`Secrets::for_config` → `SecretError::Conflict`, auch bei eingerichtetem `[vault]`) und in der
  App-Liste (Eintrag fehlt, also auch kein Speichern von Hand).
- Die Kürzungsregel (N2) ist eine einzige Funktion (`fit`) für beide Sprachen; die Seite
  „Zugangsdaten“, „Wert speichern“, das Schreiben und die Diagnose nutzen dieselbe Liste.
- Die Standardpfade stehen nur noch in `DEFAULTS` (N5); das erzeugte Schema ist unverändert (17
  `x-standard`-Werte, der Bless-Test bestätigt die Datei).

## Status der Befunde aus Versuch 3

| ID | Status | Nachweis |
|---|---|---|
| P1v3-N1 (Vault-Fehler verdeckt fehlenden Eintrag) | **behoben** | `SecretError::VaultFallback` (`crates/secrets/src/error.rs:45-49`), Text beginnt mit dem Eintrag und Castellan, dahinter der Vault-Grund; Code = Code des Eintrags (`missing`/`no-target`, `:83`), wiederholbar wie der Vault-Fehler (`:98`). `resolve_field` vermerkt den veralteten Lesevorgang erst nach Erfolg (`crates/secrets/src/lib.rs:178-196`). Deutscher Text in `crates/integrations/src/common.rs:101-105`. Auch ein unbrauchbares `[vault]` (CA-Datei ohne Zertifikat) führt zur richtigen Meldung (Reviewer-Test `unbrauchbares_vault_im_uebergang_nennt_den_eintrag`). |
| P1v3-N2 (Schreiben/Kürzen der App-Liste) | **behoben** | Eindeutiger temporärer Name aus Prozess-ID und Zähler (`crates/secrets/src/app_list.rs:218-222`), ein weiterer Versuch nach 100 ms (`:186-215`, durch eingeschleuste Umbenennung getestet), Start unter `reload_lock` (`app/src/lib.rs:312-316`; alle anderen Aufrufer laufen schon darunter). Kürzung behält das Update-Token und streicht die letzten anderen Einträge, gleich in beiden Sprachen (`:154-175`); auch wenn das Update-Token ordinal in der Mitte steht (Reviewer-Test `kuerzen_mit_update_token_in_der_mitte`). Diagnose `app-list-truncated` (`crates/integrations/src/lib.rs:159-183`, de in `ui/src/settings/messages.ts`). `rows` und `store_listed` folgen `AppList::from_config` (`app_list.rs:238-285`). |
| P1v3-N3 (Groß-/Kleinschreibung teilt still einen Wert) | **behoben** | `standard::conflicts` (`crates/config/src/standard.rs:508-559`): verschiedene Quellen für einen Namen ohne Groß/Klein oder der Name des Update-Tokens. Fehler `credential-entry-conflict`/`credential-entry-reserved` an jedem Feld mit Dateiposition (`crates/config/src/validate.rs:568-607`), nicht in `needed` (`standard.rs:577-618`), Ablehnung in `resolve_field` vor jedem Lesen (`lib.rs:156`, `:164`, `:200-206`). Bewertung der Entscheidung siehe unten. |
| P1v3-N4 (Glances/Traefik ohne Benutzer gelistet) | **behoben** | `basic_password` (`standard.rs:332-340`) meldet das Passwort nur mit `username`, deckungsgleich mit dem Lesen in `glances.rs:245` und `traefik.rs:412`. |
| P1v3-N5 (Standardpfade an zwei Stellen) | **behoben** | Alle 17 `#[schemars(extend("x-standard" …))]` entfernt; `standard::extend_schema` (`standard.rs:170-207`) wird in `json_schema` eingesetzt (`crates/config/src/lib.rs:44`). Test hält fest, dass das Modell selbst keine Pfade mehr trägt und alle Zeilen der Tabelle im Schema erscheinen. `is_needed` und `Ctx::secret` sind entfernt. |
| P1v3-N6 (SECURITY.md) | **behoben** | `SECURITY.md:48-56` sagt, dass die Liste der Konfiguration folgt, und begründet die Hinnahme (gleicher Windows-Benutzer, `cmdkey` kann dasselbe; das Startfenster kann weder speichern noch einen Wert schreiben, geprüft in `app/capabilities/settings.json`; nur generische Einträge mit Benutzer `latinum`, Wert nie zurückgegeben). Die vorgeschlagene Härtung (nur Mount `apps`) wurde nicht umgesetzt; die Begründung ist schlüssig, kein offener Punkt. |

## Bewertung der Entscheidung „alle Felder eines Konflikts ablehnen“ (N3)

Richtig und die einzige sichere Wahl:

- Der Windows-Tresor speichert zu einem Eintrag keine Quelle. Welche der beiden Vault-Quellen den
  vorhandenen Wert geliefert hat, lässt sich nicht feststellen; jede Regel „eins gewinnt“ kann den
  Wert von System A an System B geben.
- Die Spezifikation verlangt von Castellan für denselben Fall: „Konflikt, wird nicht geschrieben,
  angezeigt“. Scry listet den Eintrag nicht, liest ihn nicht und zeigt den Konflikt an jedem Feld:
  beide Seiten verhalten sich gleich.
- Bestehende gültige Konfigurationen bleiben gültig. Geprüft mit eigenen Tests:
  - dieselbe Quelle in mehreren Feldern, auch über Typen hinweg und in API-Schreibweise
    (`apps/data/…`), auch Standard und gleichlautender `vault:`-Verweis, auch Kubernetes-Instanz
    `argocd` neben dem Argo-CD-Standard: keine Diagnose, ein Eintrag mit allen Zwecken, jedes Feld
    liest (`gleiche_quelle_in_mehreren_feldern_ist_kein_konflikt`);
  - abgeschaltete Integrationen zählen nicht (`abgeschaltete_integration_erzeugt_keinen_konflikt`);
  - ein Feld mit genau der Vault-Quelle des Update-Tokens ergibt nach der Regel einen eigenen
    Eintrag und ist kein Konflikt (`name_des_update_tokens_ist_reserviert`).
- Neu als Fehler gelten nur Konfigurationen, die bisher still einen fremden Wert lasen (z. B.
  Kubernetes „ArgoCD“ neben dem Argo-CD-Standard). Ein solcher Fehler blockiert das Laden nicht
  (nur `fatal` tut das) und hindert das Einstellungsfenster nicht daran, anderes zu speichern; nur
  ein weiteres Feld im Konflikt wird abgelehnt, die Behebung gespeichert
  (`bestehender_konflikt_blockiert_anderes_speichern_nicht`).

## Prüfung von `f41a295`

Fehlertexte (de/en), Hilfetext zum Proxmox-Token-Secret, Schema-Beispiel und
`docs/configuration.md` nennen jetzt `apps/server/proxmox/api-scry#TOKEN_SECRET`; das Schema ist
neu erzeugt und gleich `json_schema()` (Bless-Test besteht). Übersehen wurde ein Platzhalter in der
Oberfläche (P1v4-N1).

## Bewertung nach Kriterien

| Kriterium | Gewicht | Teilnote | Begründung |
|---|---|---|---|
| Korrektheit & Robustheit | 30 % | 9.1 | N1 bis N4 wirksam behoben, auch in Randfällen (unbrauchbares Vault, Update-Token ordinal in der Mitte, übersprungener Eintrag vor dem Konflikt, API-Schreibweise). Keine falschen Konflikte bei gleicher Quelle. Kleinigkeit: Reihenfolge der Konfliktfelder (N2). |
| Feature-Vollständigkeit | 20 % | 8.9 | Alle zugesagten Punkte umgesetzt: neue Fehlerart, Wiederholversuch, Lock, feste Kürzungsregel, Diagnose, Konflikterkennung mit Fehlern de/en, Schema aus der Tabelle. Offen bleibt wie bisher die angekündigte Anpassung des Bereichs „Zugangsdaten“ an das Design von Tessera (separat). |
| Sicherheit | 15 % | 9.0 | Kein Wert geht mehr an eine fremde Instanz, auch nicht im Übergang über Vault; Fehler und Debug-Ausgaben enthalten nie Werte (in eigenen Tests geprüft). N6 ist schlüssig begründet. |
| Testqualität & Abdeckung | 15 % | 8.9 | Je Befund gezielte Tests (Fehlertext de/en, eingeschleuste Umbenennung, nebenläufige Schreiber, Kürzung in beiden Sprachen, Konflikt an jedem Feld, Schema ohne Pfade im Modell); Reviewer-Tests aus Versuch 3 übernommen und auf das neue Verhalten umgestellt. Lücke wie bisher: Verdrahtung in `scry-app` (Start unter Lock, `for_config`) auf Linux nicht testbar. |
| Codequalität & Architektur | 10 % | 8.9 | Klare Typen (`FieldUse`, `Conflict`), eine Regel je Thema (`conflicts`, `fit`), toter Code entfernt, Schichten unverändert sauber. Kleinigkeit: ungenaue Doku zur Reihenfolge (N2). |
| Dokumentation | 10 % | 8.7 | Architektur, Konfiguration, Integrationen, Einstellungen, SECURITY.md, CHANGELOG und Review-README vollständig und korrekt nachgezogen. Abzug: übersehener Platzhalter und zwei interne Doc-Kommentare mit alter Struktur (N1). |

**Rechnung:**
0.30 × 9.1 + 0.20 × 8.9 + 0.15 × 9.0 + 0.15 × 8.9 + 0.10 × 8.9 + 0.10 × 8.7
= 2.730 + 1.780 + 1.350 + 1.335 + 0.890 + 0.870 = **8.955 → 9.0**

## Neue Befunde

### Hoch

Keine.

### Mittel

Keine.

### Niedrig

**P1v4-N1 – Platzhalter nach Wahl der Quelle „Vault“ zeigt noch die alte Struktur**
- Datei:Zeile: `ui/src/settings/Field.svelte:316`; festgeschrieben in
  `ui/src/review/phase-2-attempt-8.test.ts:55`; intern auch `crates/config/src/secret_ref.rs:12`
  und `crates/secrets/src/lib.rs:51`
- Beschreibung: `f41a295` stellt die Beispiele auf `apps/server/proxmox/api-scry#TOKEN_SECRET` um.
  Wählt man im Feld die Quelle „Vault“, zeigt die Eingabe aber weiter `kv/scry/name#token`, also
  Mount `kv` und kleingeschriebenes Feld, gegen die neue Struktur und gegen die Fehlertexte darunter.
- Auswirkung: kosmetisch; wer dem Beispiel folgt, legt einen Verweis außerhalb von `apps` an.
- Vorschlag: z. B. `apps/server/name/api-scry#TOKEN`; den Review-Test aus Phase 2 und die zwei
  Doc-Kommentare mitziehen.

**P1v4-N2 – Konfliktfelder stehen in Typ-, nicht in Dateireihenfolge**
- Datei:Zeile: `crates/config/src/standard.rs:481`, `:483`, `:507`;
  `crates/config/src/integrations.rs:370-372`
- Beschreibung: Die Doku sagt „in the order of the configuration“. `all_credential_fields` geht aber
  die Typen in der Reihenfolge des Makros durch (Kubernetes vor Argo CD). Steht Argo CD in der Datei
  vorn, kommt die Diagnose für Kubernetes zuerst, und `Conflict.target` („as the first field names
  it“) hat die Schreibweise der Kubernetes-Instanz. Beobachtet in
  `standard_und_instanzname_in_anderer_schreibweise_sind_ein_konflikt`.
- Auswirkung: nur Anzeige; jede Meldung steht am richtigen Feld.
- Vorschlag: Doku auf „in type order, then by position“ ändern oder nach Dateiposition sortieren.

## Was für 8.5 fehlt

Nichts, die Schwelle ist erreicht. Keine Punkte offen, die eine weitere Runde verlangen. N1 und N2
sind Politur. Offen bleibt außerhalb dieses Reviews die angekündigte Anpassung des Bereichs
„Zugangsdaten“ an das Design von Tessera.

## Nicht ausgeführt

- **Windows-Laufzeit:** Ersetzen der App-Liste mit `MoveFileEx` bei einer von Castellan geöffneten
  Datei, Wiederholversuch unter echter Freigabesperre, `%LOCALAPPDATA%` und der echte Tresor sind
  nur für `x86_64-pc-windows-gnu` übersetzt und mit clippy geprüft, nicht ausgeführt. Der
  Wiederholversuch ist über eine eingeschleuste Umbenennung getestet.
- **Tests der Crate `scry-app`** (Tauri) laufen auf Linux nicht (Systembibliotheken fehlen). Die
  Verdrahtung (`Secrets::for_config` beim Start und Reload, `publish_app_list` unter `reload_lock`,
  `app_list_diagnostics` in `active_diagnostics`) ist nach Durchsicht korrekt; keiner der Aufrufer nimmt
  `reload_lock` verschachtelt, und Dateibeobachtung und IPC starten erst nach dem Schreiben beim
  Start.
- **Kein Probestart** der App, kein Zusammenspiel mit Castellan, kein echtes Vault (nur
  Attrappen und `MemoryStore`).

## Tests des Reviewers

`review-tests/phase-1-attempt-4.rs` gehört als Integrationstest in die Crate `scry-secrets`
(z. B. `crates/secrets/tests/review_phase1_v4.rs`; nutzt nur vorhandene Abhängigkeiten:
`scry-config`, `serde_json`, `tokio`, `tempfile`). Zum Ausführen wurde die Datei vorübergehend
dorthin kopiert und danach wieder entfernt; sie ist `rustfmt`- und `clippy -D warnings`-sauber.
Kopie: `zugangsdaten/reviews/review-tests/scry-phase-1-attempt-4/phase-1-attempt-4.rs`.

Alle 8 bestehen:

- `gleiche_quelle_in_mehreren_feldern_ist_kein_konflikt`: gleiche Quelle, API-Schreibweise,
  Standard und Verweis, Instanzname gleich dem Standardpfad: keine Diagnose, ein Eintrag, alle
  Felder lesen, Speichern von Hand möglich.
- `standard_und_instanzname_in_anderer_schreibweise_sind_ein_konflikt`: Fehler an beiden Feldern,
  nicht gelistet, nicht gelesen, kein Speichern von Hand, kein Wert in Fehlern; andere Felder lesen.
- `abgeschaltete_integration_erzeugt_keinen_konflikt`.
- `konflikt_nach_uebersprungenem_eintrag_nennt_die_dateiposition`.
- `bestehender_konflikt_blockiert_anderes_speichern_nicht`: andere Änderung gespeichert, weiteres
  Konfliktfeld abgelehnt, Behebung gespeichert.
- `name_des_update_tokens_ist_reserviert`: auch in anderer Schreibweise; die Quelle des
  Update-Tokens in einem Feld ist kein Konflikt.
- `kuerzen_mit_update_token_in_der_mitte`: Einträge `zz/…` hinter `latinum/…`, gekürzt werden die
  letzten anderen, in beiden Sprachen dieselben.
- `unbrauchbares_vault_im_uebergang_nennt_den_eintrag`: Code `missing`, Eintrag zuerst, kein
  veralteter Lesevorgang vermerkt.

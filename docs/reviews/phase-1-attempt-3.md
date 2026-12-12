# Review Phase 1 – Foundation, Nachtrag „Zugangsdaten aus Standardpfaden“ (Versuch 3)

- **Phase:** 1 (Foundation: Konfiguration, Secrets), Nachtrag „Zugangsdaten aus Standardpfaden“
- **Versuch:** 3
- **Commit:** `6af93f1` („Zugangsdaten aus Standardpfaden über den Windows-Tresor“), Basis `070fa9c`
- **Reviewer:** unabhängiger Review-Agent
- **Maßstab:** gemeinsame Spezifikation `zugangsdaten/spezifikation.md` (Stand 29.11.2026,
  Abschnitte „Namensregel im Tresor“, „Verweise in den Apps“, „App-Liste (Manifest)“,
  „Einstellungsbereich ‚Zugangsdaten‘“, „Standardpfade › Scry“, „Alle Apps“) und
  `docs/reviews/README.md`

**Note: 8.8 / 10** — BESTANDEN (Schwelle 8.5)

## Zusammenfassung

Geprüft wurde `git diff 070fa9c 6af93f1` (56 Dateien, +2620/−233) in einem eigenen Worktree,
dazu die geänderten Dokus (CHANGELOG.md, SECURITY.md, docs/architecture.md,
docs/configuration.md, docs/integrations.md, docs/settings.md) und eigene Tests.

Prüfläufe (Linux, cargo 1.97.0):

| Befehl | Ergebnis |
|---|---|
| `cargo fmt --all -- --check` | sauber |
| `cargo clippy --workspace --all-targets --exclude scry-app -- -D warnings` | sauber |
| `cargo clippy --workspace --all-targets --target x86_64-pc-windows-gnu -- -D warnings` | sauber (inkl. `scry-app` und Windows-Zweig von `credman.rs`) |
| `cargo test --workspace --exclude scry-app` | 816 bestanden, 0 fehlgeschlagen, 1 ignoriert |
| `ui/`: `npm run check` | 0 Fehler, 0 Warnungen |
| `ui/`: `npm test` | 43 Dateien, 357 Tests bestanden |
| Reviewer-Tests (`review-tests/phase-1-attempt-3.rs`, vorübergehend als `crates/secrets/tests/review_phase1_v3.rs`) | 5 bestanden, 3 `befund_`-Tests schlagen erwartungsgemäß fehl; `rustfmt`- und `clippy -D warnings`-sauber |

**Gesamteindruck.** Die Umsetzung ist vollständig, sauber geschichtet und eng an der
Spezifikation. Die Standardtabelle steht an einer Stelle (`crates/config/src/standard.rs`) und
stimmt Zeile für Zeile mit der Spezifikation überein, einschließlich `{name}` bei Kubernetes
und Synology und des Update-Tokens als einziger Ausnahme. `Secrets::resolve_field` setzt die
Reihenfolge „leer → Standard-Eintrag, `vault:` → gespiegelter Eintrag, nur bei Fehlen und
eingerichtetem `[vault]` Vault selbst (veraltet, Diagnose)“ korrekt um; Standards gehen nie
direkt nach Vault (durch eine Attrappe mit `expect(1)` belegt). Die App-Liste entspricht dem
Format 1 (eigener Regelprüfer im Reviewer-Test: Größe, BOM, Muster für `app`, `mount`, `path`,
`field`, `target`, Längen, ordinale Sortierung, Eindeutigkeit ohne Groß/Klein), wird beim Start
und nach jedem angewandten Reload nur bei geändertem Inhalt atomar geschrieben, Fehler werden nur
protokolliert. Das Backend erlaubt „Wert speichern“ nur für Namen der aktuellen App-Liste, mit
Benutzer `latinum` und UTF-16LE, und zeigt nie Werte. Der Bereich „Zugangsdaten“ und die
Platzhalter „Standard: …“ entsprechen den Texten der Spezifikation wörtlich (de/en). Bestehende
Konfigurationen bleiben gültig (Felder wurden `Option`, Prüfungen gelten nur für gesetzte Werte).

**Was neu gefunden wurde.** Kein Befund mit Schweregrad Hoch oder Mittel, sechs kleinere: Bei
eingerichtetem `[vault]` verdeckt ein Vault-Fehler den fehlenden Tresor-Eintrag (N1), das
Schreiben der App-Liste hat Randfälle ohne erneuten Versuch und kürzt zuerst das Update-Token
(N2), Ziele, die sich nur in Groß-/Kleinschreibung unterscheiden, teilen still einen Wert (N3),
Glances/Traefik melden einen Eintrag, der ohne Benutzernamen nie gelesen wird (N4), die
Standardpfade stehen zusätzlich in den Schema-Attributen (N5), und SECURITY.md sagt nicht, dass
die schreibbaren Namen der Konfiguration folgen (N6).

## Status der früheren Befunde

Phase 1 hatte nach Versuch 2 keine offenen Punkte. Betroffen sind nur die Zusagen zum Umgang mit
Secrets; sie gelten auch für die neuen Pfade.

| ID | Status | Nachweis |
|---|---|---|
| P1v2-M1 (Secrets im Debug-Log) | weiter behoben | Neue Log-Zeilen enthalten nur Namen und Verweise: `crates/secrets/src/lib.rs:153-157`, `crates/config/src/standard.rs:431-436`, `crates/secrets/src/app_list.rs:197-205`, `app/src/commands.rs:324`. |
| P1-N8 / P1v2-N7 (Nullen von Puffern) | keine Regression | Werte bleiben `SecretString` (`Zeroizing`); `read_entry` kürzt in einen neuen `SecretString` (`crates/secrets/src/lib.rs:164-178`). Nur `token_id` und `username` werden als `String` weitergegeben (`crates/integrations/src/common.rs:67-81`); beides sind laut Spezifikation keine Secrets. |
| P2v8-N2 (Texte) | nicht Gegenstand | Die neuen deutschen Texte sagen durchgehend „Windows-Tresor“; die alten Stellen sind unverändert und gehören zu Phase 2. |

## Prüfung der Schwerpunkte

| Punkt | Ergebnis | Nachweis |
|---|---|---|
| Standardtabelle gegen Spezifikation | erfüllt, alle 12 Zeilen, Mount `apps`, `{name}` bei Kubernetes/Synology, kein Standard für Glances, Traefik, Docker, Vault-Server, Uptime Kuma, Web-Apps, Twitch | `crates/config/src/standard.rs:68-141`; Reviewer-Test `standard_table_matches_the_specification` |
| Namensregel | erfüllt: `<mount>/<path>/<FIELD>`, Segmentregeln, `data/` verboten, `field` ≤ 64, `target` ≤ 256; ungeeignete Instanznamen ergeben keinen Standard | `standard.rs:171-227` |
| `vault:`-Verweise | erfüllt: Eintrag nach der Regel, Übergang über `[vault]` nur bei fehlendem Eintrag, `LegacyRead` als Warnung unter „Diagnose“ (de/en) | `crates/secrets/src/lib.rs:117-160`, `crates/integrations/src/lib.rs:111-154`, `app/src/state.rs:118`, `ui/src/settings/messages.ts:80-83` |
| Lesen | erfüllt: UTF-16LE oder UTF-8, Zeilenende am Schluss entfernt, leerer Wert ist Fehler | `credman.rs:75-99`, `lib.rs:164-178` |
| Fehlermeldungen | erfüllt, wörtlich wie Spezifikation (de über `Ctx::secret_error`, en über `SecretError`) | `crates/secrets/src/error.rs:26-40`, `crates/integrations/src/common.rs:84-106`; Test `empty_credentials_come_from_the_standard_entries` |
| App-Liste: Ort, Format, Inhalt | erfüllt: `%LOCALAPPDATA%\Latinum\credentials\scry.json` (auch bei gesetztem `SCRY_DATA_DIR`), `format`/`app`/`displayName`/`credentials`, nur eingeschaltete Integrationen, Standard- und `vault:`-Felder, Update-Token immer, Datei bleibt bei leerer Menge | `crates/common/src/paths.rs:71-75`, `standard.rs:409-490`, `app_list.rs:74-86` |
| App-Liste: Sortierung, Eindeutigkeit, Grenzen | erfüllt: ordinal nach Bytes, eindeutig ohne Groß/Klein, ≤ 128 Einträge, ≤ 64 KB, Zweck ≤ 200 Zeichen; Randfälle siehe N2, N3 | `standard.rs:412`, `:480-488`, `app_list.rs:90-104`; Reviewer-Tests `app_list_follows_every_rule_of_the_specification`, `large_configurations_stay_within_the_limits` |
| App-Liste: Schreiben | erfüllt: beim Start (`app/src/lib.rs:312`) und in `reload::apply` (`app/src/reload.rs:101`), nur bei geändertem Inhalt, temporäre Datei im selben Ordner und Umbenennen, Fehler nur im Log; Randfälle siehe N2 | `app_list.rs:111-130`, `:195-206` |
| „Wert speichern“ nur für Namen der Liste | erfüllt: Backend leitet die Liste selbst aus der aktiven Konfiguration ab, schreibt unter dem gelisteten Namen, Benutzer `latinum`, UTF-16LE; sonst `unlisted-credential`. Abgeschaltete Integrationen, `credman:`-Felder, Präfixe, Verlängerungen und NUL werden abgelehnt | `app_list.rs:172-192`, `app/src/commands.rs:313-333`; Reviewer-Test `manual_store_is_limited_to_the_current_list` |
| Secrets nie in Logs, Fehlern, UI | erfüllt: Zeilen enthalten nur Namen und Zustand (per `list`, ohne Lesen), Eingabe maskiert und geleert, Fehler nennen nur Namen und Quelle | `app_list.rs:147-167`, `ui/src/settings/pages/Secrets.svelte:31-44`; Reviewer-Test `error_cases_name_the_entry_but_never_a_value` |
| Fehlerfälle | erfüllt: Eintrag fehlt (`missing`), kein Standard (`no-default`), nicht benennbarer Verweis (`no-target`), leerer Wert (`empty`), Übergang über Vault; Rest siehe N1 | `lib.rs:117-160` und Tests dort |
| Bestehende Konfigurationen | gültig: Felder `Option`, `check_token_id` und die Synology-Prüfung nur für gesetzte Werte; alte `vault:`-Verweise funktionieren über den Übergang weiter | `crates/config/src/integrations/infra.rs:48-53`, `home.rs:134-143` |
| Schema `x-standard` | erfüllt, alle 18 Felder, `required` nur noch `url`; Test hält Tabelle und Schema gleich (siehe N5) | `schema/scry.schema.json`, `standard.rs:699-725` |
| UI | erfüllt: Bereich „Zugangsdaten“ oben auf der gleichnamigen Seite, Einleitung wörtlich, Zeile mit Zweck, Name (Monospace), Quelle (gedämpft), „Vorhanden“ (Akzent) / „Fehlt“ (Warnfarbe), „Wert speichern…“, „Neu prüfen“, Neulesen beim Öffnen und nach dem Speichern; Platzhalter „Standard: …“ / „Default: …“ auch für `token_id` und `username` | `Secrets.svelte:90-132`, `Field.svelte:48-65`, `secretRef.ts:16-32`, `texts.ts:104-115` |
| Tests | gut: Tabelle/Schema, `needed`, Format, Schreiben nur bei Änderung, fehlgeschlagenes Schreiben, Zeilen/Speichern, 64-KB-Grenze, `resolve_field` mit und ohne Vault, Diagnose, Proxmox Ende-zu-Ende, UI de/en | siehe Bewertung |

## Bewertung der vom Umsetzer genannten Abweichungen

| Abweichung | Bewertung |
|---|---|
| Nach Wahl einer Quelle zeigt der Platzhalter einen Beispielnamen statt des Standards | vertretbar. Wer eine Quelle wählt, will einen eigenen Verweis; der Hilfetext sagt weiter, dass leer der Standard gilt (`Field.svelte:496-498`). Kein Befund. |
| `{name}` bleibt wörtlich stehen, solange die Instanz keinen Namen hat | sinnvoll, zeigt die Regel. Kein Befund. |
| Zwecke in der UI-Sprache | vertretbar; das Beispiel der Spezifikation ist deutsch, die Liste wird bei einem Sprachwechsel (Konfiguration) neu geschrieben. Kein Befund. |
| Kein Löschen von Einträgen anderer Namen | entspricht der Spezifikation (sie verlangt kein Löschen) und ist in SECURITY.md festgehalten. Kein Befund. |
| `scryctl` bleibt bei `scry/…` | vertretbar, die Spezifikation regelt nur den Einstellungsbereich. Kein Befund. |
| Anpassung an das Design von Tessera folgt separat | offen gegenüber „Design maßgeblich: Tessera“. Funktion und Texte sind vollständig; als Niedrig offen, bis der separate Auftrag erledigt ist. Kein eigener Befund. |

## Bewertung nach Kriterien

| Kriterium | Gewicht | Teilnote | Begründung |
|---|---|---|---|
| Korrektheit & Robustheit | 30 % | 8.8 | Auflösungsreihenfolge, Übergang, Namensregel, Listeninhalt, Schreiben nur bei Änderung und atomar korrekt und getestet. Abzüge: Vault-Fehler verdeckt den fehlenden Eintrag (N1), kein erneuter Versuch und Kürzung trifft zuerst das Update-Token (N2), Groß-/Kleinschreibungs-Kollision (N3), Liste nennt nie gelesene Glances/Traefik-Einträge (N4). |
| Feature-Vollständigkeit | 20 % | 8.8 | Alle Punkte der Spezifikation für Scry umgesetzt: Standards, `vault:`-Spiegelung, App-Liste, Bereich „Zugangsdaten“, Platzhalter, Diagnose, Doku. Offen: Design nach Tessera (separat), Platzhalter nach Quellenwahl (vertretbar). |
| Sicherheit | 15 % | 8.8 | `SecretString` durchgehend, nie Werte in Zeilen, Logs oder Fehlern, Speichern nur für gelistete Namen und vom Backend selbst geprüft, kein Löschen. Abzüge: Kollision gibt einen Wert an eine andere Instanz (N3), die schreibbaren Namen folgen der vom selben Fenster änderbaren Konfiguration (N6). |
| Testqualität & Abdeckung | 15 % | 8.7 | Breite Tests in Config, Secrets, Integrationen und UI. Lücken: kein Test der Verdrahtung beim Start und Reload und der Ablehnung auf Befehlsebene (App auf Linux nicht testbar), kein Abgleich der Tabelle mit der Spezifikation (liefert der Reviewer-Test), Vault-Fehlerfall im Übergang ungetestet. |
| Codequalität & Architektur | 10 % | 8.8 | Klare Schichten (Tabelle in `scry-config`, Auflösung und Liste in `scry-secrets`, App nur Klebstoff), Merkmal `CredentialFields` im Makro, saubere Fehlercodes. Abzüge: Pfade doppelt in Tabelle und Attributen (N5), ungenutztes `is_needed` und `Ctx::secret`. |
| Dokumentation | 10 % | 8.9 | Konfiguration, Integrationen, Einstellungen, Architektur, SECURITY.md und CHANGELOG vollständig und korrekt. Kleinigkeiten: N6; die Feldhilfe zu Proxmox nennt noch `scry/proxmox` (`ui/src/settings/labels.ts:129`). |

**Rechnung:**
0.30 × 8.8 + 0.20 × 8.8 + 0.15 × 8.8 + 0.15 × 8.7 + 0.10 × 8.8 + 0.10 × 8.9
= 2.640 + 1.760 + 1.320 + 1.305 + 0.880 + 0.890 = **8.795 → 8.8**

## Neue Befunde

### Hoch

Keine.

### Mittel

Keine.

### Niedrig

**P1v3-N1 – Im Übergang verdeckt ein Vault-Fehler den fehlenden Tresor-Eintrag**
- Datei:Zeile: `crates/secrets/src/lib.rs:141-159`
- Beschreibung: Fehlt der Eintrag zu einem `vault:`-Verweis und ist `[vault]` eingerichtet, gibt
  `resolve_field` das Ergebnis von `resolve` unverändert zurück. Lehnt Vault ab, etwa weil Scrys
  eigene AppRole für `apps/…` keine Policy hat, lautet die Meldung nur „Vault denied access to
  apps/data/server/argocd/api-scry: the token's policy lacks read permission“
  (`vault-forbidden`). Dass der Eintrag `apps/server/argocd/api-scry/TOKEN` im Windows-Tresor
  fehlt und Castellan ihn anlegt, steht nur in der Diagnose. Ist `[vault]` fehlerhaft eingerichtet
  (`self.vault` ist `Err`), gilt dasselbe für den Konfigurationsfehler, und die Diagnose meldet
  einen Lesevorgang, der nie stattfand.
- Auswirkung: Genau in der Übergangszeit, für die der Pfad gedacht ist, zeigt die Integration
  den falschen Weg zur Behebung (Vault-Policy statt Castellan). Belegt durch
  `befund_vault_error_still_names_the_missing_entry`.
- Vorschlag: Scheitert der Vault-Lesevorgang, `SecretError::Missing` zurückgeben und den
  Vault-Grund anhängen (oder umgekehrt); den `LegacyRead` erst nach einem erfolgreichen Lesen
  vermerken.

**P1v3-N2 – Schreiben der App-Liste: kein erneuter Versuch, Kürzung trifft zuerst das Update-Token**
- Datei:Zeile: `crates/secrets/src/app_list.rs:118-129`, `:195-206`, `:99-102`;
  `crates/config/src/standard.rs:480-488`; `app/src/lib.rs:312`
- Beschreibung:
  - Scheitert das Umbenennen, wird nur gewarnt. Unter Windows kann das Ersetzen fehlschlagen,
    solange Castellan die Datei ohne `FILE_SHARE_DELETE` liest; Castellan liest sie laut
    Spezifikation kurz nach jeder Änderung. Bis zur nächsten Konfigurationsänderung oder zum
    nächsten Start bleibt die Liste dann veraltet.
  - Der temporäre Name hängt nur an der Prozess-ID; der Aufruf beim Start läuft außerhalb von
    `reload_lock`, ein gleichzeitiger Reload benutzt dieselbe Datei.
  - `needed` und `to_bytes` kürzen am Ende der ordinalen Reihenfolge. Weil `latinum/…` hinter
    `apps/…` steht, fällt bei mehr als 127 anderen Einträgen zuerst das Update-Token weg.
- Auswirkung: selten, aber dann bekommt Castellan eine veraltete oder unvollständige Liste. Belegt
  (Kürzung) durch `befund_truncation_keeps_the_update_token`.
- Vorschlag: einen kurzen erneuten Versuch beim Umbenennen (oder Schreiben beim nächsten Reload
  erzwingen, wenn der letzte Versuch scheiterte), den temporären Namen je Aufruf eindeutig machen
  oder den Startaufruf unter `reload_lock` legen und das Update-Token beim Kürzen behalten.

**P1v3-N3 – Ziele, die sich nur in Groß-/Kleinschreibung unterscheiden, teilen still einen Wert**
- Datei:Zeile: `crates/config/src/standard.rs:412`, `:430-437`; `crates/secrets/src/lib.rs:137-140`
- Beschreibung: `vault:apps/server/team/api-scry#TOKEN` und `vault:apps/server/Team/api-scry#TOKEN`
  sind in Vault verschiedene Quellen, ergeben aber denselben Tresor-Eintrag (Windows
  unterscheidet Groß und Klein nicht). `needed` behält die erste Quelle und schreibt für die
  zweite nur eine Warnung ins Log. `resolve_field` liest für die zweite Instanz trotzdem den
  Eintrag und reicht den Wert der ersten Quelle an ihren Server weiter.
- Auswirkung: Ein Token für System A geht an System B. Das setzt eine ungewöhnliche Konfiguration
  voraus. Castellan behandelt denselben Fall als Konflikt und schreibt nicht. Belegt durch
  `befund_case_collision_does_not_hand_out_the_other_secret`.
- Vorschlag: Die verdrängte Quelle in `resolve_field` erkennen (z. B. die Kollisionen aus
  `needed` in `Secrets` hinterlegen) und mit einem Konfliktfehler ablehnen; zusätzlich als
  Diagnose melden.

**P1v3-N4 – Die Liste nennt Einträge, die Scry nie liest (Glances, Traefik ohne Benutzer)**
- Datei:Zeile: `crates/config/src/standard.rs:284-289`, `:339-344`;
  `crates/integrations/src/glances.rs:245`
- Beschreibung: Glances und Traefik lesen das Passwort nur, wenn auch `username` gesetzt ist.
  `credential_fields` meldet einen `vault:`-Verweis im Passwort aber immer.
- Auswirkung: Gegen die Regel „genau die Einträge, die die App gerade liest“: Castellan füllt einen
  unnötigen Eintrag, und die Seite meldet ihn als „Fehlt“.
- Vorschlag: Das Passwort nur melden, wenn `username` gesetzt ist.

**P1v3-N5 – Standardpfade stehen an zwei Stellen**
- Datei:Zeile: `crates/config/src/standard.rs:68-141` und die `#[schemars(extend("x-standard" = …))]`-Attribute,
  z. B. `crates/config/src/integrations/infra.rs:36`, `:40`; ungenutzt: `standard.rs:493`
  (`is_needed`), `crates/integrations/src/common.rs:43` (`Ctx::secret`)
- Beschreibung: Die Spezifikation verlangt die Pfade „an einer Stelle im Code, damit Korrekturen
  einfach sind“. Hier stehen sie in der Tabelle und in 18 Attributen. Ein Test hält beides gleich,
  eine Korrektur braucht aber zwei Änderungen. `is_needed` verdoppelt die Prüfung von
  `store_listed` und wird nur im Test benutzt, `Ctx::secret` gar nicht mehr.
- Auswirkung: Mehraufwand und eine Fehlerquelle bei Pfadänderungen, toter Code.
- Vorschlag: `x-standard` beim Erzeugen des Schemas aus `DEFAULTS` einsetzen (Nachbearbeitung in
  `json_schema()`); `is_needed` und `Ctx::secret` entfernen oder `store_listed` auf `is_needed`
  aufbauen.

**P1v3-N6 – SECURITY.md: Die schreibbaren Namen folgen der Konfiguration**
- Datei:Zeile: `SECURITY.md:42-48`; `crates/secrets/src/app_list.rs:172-192`
- Beschreibung: SECURITY.md sagt weiter „other programs' entries stay out of reach“ und nennt den
  Bereich „Zugangsdaten“ als einzige Ausnahme für „a name of that current list“. Diese Liste
  folgt aber der Konfiguration, die dasselbe Einstellungsfenster speichern darf. Mit einem
  `vault:`-Verweis wird jeder Name der Form `<mount>/<pfad>/<feld>` aus `[A-Za-z0-9_.-]`
  schreibbar, auch Einträge anderer Programme dieser Form (gemeinsame `apps/…`-Einträge von
  Tessera und Cavea sind gewollt, fremde nicht).
- Auswirkung: Die Zusage ist genauer, als der Code hält. Praktisch klein, weil der Namensraum
  durch das Zeichenmuster und mindestens drei Segmente eng ist.
- Vorschlag: In SECURITY.md festhalten, dass die Liste der Konfiguration folgt, und als Härtung
  das Speichern von Hand auf den Mount `apps` und das Update-Token beschränken. Eigene Pfade
  außerhalb von `apps` füllt dann nur Castellan.

## Was für 8.5 fehlt

Nichts, die Schwelle ist erreicht. Keine Punkte offen, die eine weitere Runde verlangen. Die
Befunde N1 bis N6 sind Politur. Am meisten bringen N1 (richtige Meldung im Übergang) und N3
(kein Wert an eine fremde Instanz). Offen bleibt außerdem die angekündigte Anpassung des
Bereichs „Zugangsdaten“ an das Design von Tessera.

## Nicht ausgeführt

- **Windows-Laufzeit:** Die Windows-Pfade (`WindowsStore::write_as` mit Benutzer `latinum`,
  `CredEnumerateW` für den Zustand, `MoveFileEx` beim Ersetzen der App-Liste,
  `%LOCALAPPDATA%`) sind nur für `x86_64-pc-windows-gnu` übersetzt und mit clippy geprüft, aber
  nicht ausgeführt. Verhalten des echten Tresors und Freigabekonflikte beim Umbenennen (N2) sind
  deshalb aus dem Code abgeleitet.
- **Tests der Crate `scry-app`** (Tauri) laufen auf Linux nicht (Systembibliotheken fehlen),
  darunter `app/tests/review_phase2_v2.rs::every_command_is_granted_only_where_it_is_needed`. Nach
  Durchsicht von `build.rs`, `generate_handler!` und `capabilities/settings.json` sollte er mit
  den zwei neuen Befehlen bestehen.
- **Kein Probestart** der App, keine Prüfung mit echter Anmeldeinformationsverwaltung, kein
  Zusammenspiel mit Castellan. Kein echtes Vault: Vault nur als lokale Attrappe (wiremock).

## Tests des Reviewers

`review-tests/phase-1-attempt-3.rs` gehört als Integrationstest in die Crate `scry-secrets`
(z. B. `crates/secrets/tests/review_phase1_v3.rs`; nutzt nur vorhandene Abhängigkeiten:
`scry-config`, `serde_json`, `tokio`, `tempfile`, `wiremock`; Netzwerk nur gegen 127.0.0.1).
Zum Ausführen wurde die Datei vorübergehend dorthin kopiert und danach wieder entfernt; sie ist
`rustfmt`- und `clippy -D warnings`-sauber.

- **Bestehen (5):**
  - Standardtabelle Zeile für Zeile gegen die Spezifikation, dazu die Typen ohne Standard.
  - App-Liste einer gemischten Konfiguration nach allen Regeln des Abschnitts „App-Liste“
    (eigener Prüfer, de und en).
  - Große Konfigurationen bleiben in den Grenzen (≤ 128, ≤ 64 KB, Zweck ≤ 200 Zeichen).
  - Speichern nur für gelistete Namen (abgeschaltet, `credman:`, Präfix, Verlängerung, NUL
    abgelehnt; Benutzer `latinum`; kein Wert in den Zeilen).
  - Fehlerfälle `missing`, `no-default`, `no-target` ohne Wert in Text oder Debug-Ausgabe.
- **Schlagen fehl und belegen Befunde (3, Präfix `befund_`):**
  - P1v3-N1: Vault-Fehler im Übergang
  - P1v3-N3: Groß-/Kleinschreibungs-Kollision
  - P1v3-N2: Kürzung ohne Update-Token

# Review Phase 1 – Foundation (Versuch 2)

**Note: 8.7 / 10** — BESTANDEN (Schwelle 8.5)

## Zusammenfassung

Geprüft wurde Commit `cdc0878` („Phase 1: fix review findings of attempt 1“) auf `main`, gemessen
am Umfang von Phase 1 laut `docs/roadmap.md` (Workspace, Lints, CI, `scry-common`, `scry-config`,
`scry-secrets`, `scry-net`, `scry-core`). Oberfläche, Hotkey und konkrete Integrationen sind
Phase 2+ und flossen nicht in die Note ein. Dass `Engine::maintain` erst von der App aufgerufen
wird, ist im Doc-Kommentar festgehalten („Call at start-up and daily“) und für Phase 1 akzeptiert.
Grundlage: `git diff c6ca9a3..cdc0878`, der Bericht von Versuch 1 und eigene Tests.

Prüfläufe (Windows, Rust 1.98.1):

| Befehl | Ergebnis |
|---|---|
| `cargo fmt --all -- --check` | sauber |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | sauber |
| `cargo test --workspace --locked` | 159 Tests bestanden, 1 Doctest absichtlich `ignore` (Makro-Beispiel), 0 Fehler; inkl. echtem Credential-Manager-Eintrag `scry-test/...` |

**Gesamteindruck.** Die Korrekturrunde ist gründlich und überwiegend sauber umgesetzt. Alle sechs
mittleren Befunde von Versuch 1 sind behoben und mit Tests abgesichert: Generation und Token werden
unter einem Lock vergeben (Stresstest mit 200 Runden in der regulären Suite), Provider laufen in
eigenen Tasks und melden Panics als `failed`/`crashed`, das Abschluss-Update enthält nie `pending`,
Netzfehler entstehen per `without_url()` ohne URL und werden gegen die registrierten Secrets der
Verbindung redigiert, entfernte Provider dürfen nur `http(s)` öffnen (Launch/Reveal werden aus
ihren Ergebnissen entfernt und abgelehnt), Integrationswerte werden über `common_mut` wirklich
zurückgesetzt, und `architecture.md` stimmt in allen beanstandeten Punkten mit dem Code überein.
Von den zwölf kleineren Punkten sind zehn behoben, zwei teilweise. Die Reviewer-Tests wurden
inhaltlich unverändert übernommen (nur `befund_`-Präfix entfernt und an die neue
`execute`-Signatur angepasst; per Diff geprüft). Positiv hervorzuheben: Audit „fail closed“
funktioniert tatsächlich (eigener Test mit gelöschter Audit-Tabelle), das Bestätigungstoken ist an
Item und Aktion gebunden und einmalig, veraltete Ergebnisse werden gegen die neue
Provider-Konfiguration (Modus, Remote-Richtlinie) geprüft, `deserialize_any` für `SecretRef`
zitiert keine Nicht-String-Werte mehr.

**Was neu gefunden wurde.** Kein Befund mit Schweregrad Hoch, ein mittlerer: `Http::send`
schreibt den Fehler ins Debug-Log, *bevor* die Secrets entfernt werden – ein vom Server
zurückgegebenes Token steht bei `log_level = "debug"` im Klartext in der Logdatei (P1v2-M1,
reproduziert). Dazu neun kleinere Punkte, überwiegend Ränder der Korrekturen: Kürzung vor der
Redaktion lässt Secret-Präfixe stehen, eigene Credential-Header gehen bei aktivierten Redirects an
fremde Ursprünge, abgeschaltete Provider führen angezeigte Ergebnisse weiter aus, `Open` prüft den
normalisierten URL, übergibt aber den Rohtext, SECURITY.md verspricht beim Audit und beim Nullen
des AppRole-Bodys mehr, als der Code hält, und einige der neuen Garantien sind nicht getestet.
Alle Punkte sind klein und lokal behebbar; die Phase ist Enterprise-tauglich mit kleinen Mängeln.

## Status der früheren Befunde

| ID | Status | Nachweis |
|---|---|---|
| P1-M1 | behoben | `CommonFieldsMut`/`common_mut` (`crates/config/src/integrations.rs:53-69`, `:211-219`), Rücksetzen in `validate.rs:337-367`, `retain_mut` für code-gebaute Listen (`integrations.rs:274`); Wertprüfung im Test `services.rs:129` und `review_phase1.rs::config_out_of_range_integration_values_are_reset`. |
| P1-M2 | behoben (Fehlerobjekte); Lücke im Log → P1v2-M1 | `classify` arbeitet mit `err.without_url()` (`crates/net/src/error.rs:162`), `NetError::redact` + `Http::scrub` (`error.rs:89-136`, `client.rs:179-186`), Fehlerkörper werden mitredigiert, `_sid`/`session` sensibel (`redact.rs:50-51`). Tests `client.rs::errors_never_contain_secrets`, `review_phase1.rs::net_body_error_does_not_leak_query_secrets`. Das Debug-Log vor `scrub` ist nicht abgedeckt (P1v2-M1), Kürzung vor Redaktion (P1v2-N1). |
| P1-M3 | behoben | Generation und Token unter `current.lock()` (`crates/core/src/engine.rs:314-321`); `tests/engine.rs::the_newest_of_concurrent_searches_always_completes` (200 Runden, 4 Worker) und der übernommene Reviewer-Test bestehen. |
| P1-M4 | behoben | Provider-Aufruf in eigenem Task, `JoinError` → `failed`/`crashed` (`engine.rs:808-836`); `finish` setzt übrige `Pending` auf `failed`/`no-result` (`:970-982`). Tests in `engine.rs` und `review_phase1.rs`. |
| P1-M5 | behoben (Rest → P1v2-N4) | `action_allowed` (`engine.rs:643-662`) beim Ranking (`:1009-1015`) und bei der Ausführung (`:372-381`), auch für veraltete Ergebnisse (eigener Test `engine_stale_launch_obeys_new_remote_policy`). Rest: geprüft wird der normalisierte URL, ausgeführt der Rohtext. |
| P1-M6 | behoben | `architecture.md` geprüft: Risiko `change` + `actions.confirm` (`:94-98`), `search.timeout` (`:59`), Item-ID (`:84-86`), Tie-Break (`:73`), Zustände (`:75-77`), Abhängigkeiten (`:36-42`), `m` 0–1.25 (`:63`, `rank.rs:5`); „did you mean“ jetzt auch in Abschnitten (`load.rs:506-533`, `configuration.md:38-40`). Neue Abweichungen siehe P1v2-N3/N5/N7. |
| P1-N1 | weitgehend behoben (Rest → P1v2-N6) | `UnknownScheme` nur für ≤ 12 Buchstaben (`secret_ref.rs:105-108`), `RefVisitor` mit neutraler Meldung (`:169-216`). Eigener Test: unquotiertes Token, Datum, Array, Tabelle, Float, unterminierter String werden nicht zitiert. Rest: Zahlen außerhalb i64 (Parser-Meldung) und rein alphabetische Präfixe wie `Sommer:2024` → `"sommer"`. |
| P1-N2 | behoben | `match_quality` klammert und verwirft NaN (`rank.rs:78-81`); Test übernommen. |
| P1-N3 | behoben | `CaseMatching::Ignore` (`rank.rs:46`), dokumentiert; Test übernommen. |
| P1-N4 | behoben | `[providers.<id>] mode` erzwingt Read-only (`engine.rs:252-256`, Test `configuration_forces_read_only`); fehlender Provider → `UnknownItem` statt Fail-open (`:351-358`). Hinweis für Phase 4: `integrations.<type>[i].mode` muss in `ProviderInfo::mode` landen (Vertragstest je Integration). |
| P1-N5 | behoben (Phase-1-Anteil) | Einmal-Token, an Item und Aktion gebunden, TTL 120 s (`engine.rs:383-392`, `:423-450`); Tests `confirmation_tokens_are_bound_and_single_use` und eigener Test. Einordnung: Das Token geht an denselben Aufrufer zurück und schützt daher vor fehlerhaften/doppelten Aufrufen, nicht vor einer kompromittierten Web-View; die im Vorschlag genannte native Bestätigung für `dangerous` ist Phase 2. |
| P1-N6 | behoben (Rest → P1v2-N5) | `started` vor der Aktion, `audit_finish` danach, `AuditUnavailable` bei Schreibfehler (`engine.rs:394-413`, `:555-578`); eigener Test `engine_audit_write_failure_blocks_changes` besteht. Rest: ohne History-Datenbank läuft die Aktion trotzdem. |
| P1-N7 | behoben | `audit_retention`/`frecency_half_life` in `EngineConfig` (`engine.rs:41-42`), `set_config` → `History::set_half_life` (`:222-227`), `Engine::maintain` → `prune` (`:599-606`); Aufruf durch die App (Phase 2) im Doc-Kommentar festgehalten. Nicht getestet (P1v2-N9). |
| P1-N8 | teilweise (→ P1v2-N7) | Credential Manager: `Zeroizing` für UTF-16-Puffer und Blob, Systempuffer vor `CredFree` genullt (`credman.rs:55-60`, `:75-77`, `:233-235`). Vault-Login: der genullte Puffer wird sofort per `to_vec()` kopiert, das `json!`-Value mit der Secret-ID wird nicht genullt. |
| P1-N9 | behoben | Verschachtelte AppRole-Mounts segmentweise (`vault.rs:283-291`, Test `nested_approle_mount_and_sensitive_token`), Warnung bei `http://`-Vault (`validate.rs:153-161`), mehrteilige KV-Mounts als nicht unterstützt dokumentiert (`configuration.md:199`). |
| P1-N10 | behoben | Jitter aus Systemzeit-Nanos (`client.rs:52-58`), Größenlimits 16 MiB / 64 KiB (`:87-90`, `:329-341`), `Http::secret_header` mit `set_sensitive` (`:162-176`); Tests vorhanden. |
| P1-N11 | behoben | Name getrimmt (`validate.rs:313-318`), `check_log_filter` mit Rückfall auf `"info"` (`:37-71`); Tests vorhanden. |
| P1-N12 | behoben | Reviewer-Tests als `crates/core/tests/review_phase1.rs` (inhaltlich unverändert), `ReadOnly`-Zweig inkl. Audit `refused` in `tests/engine.rs::results_on_screen_obey_a_new_read_only_mode`, Panic- und Nebenläufigkeitstests, Secret-Freiheit der Fehler. Neue Lücken siehe P1v2-N9. |

## Bewertung nach Kriterien

| Kriterium | Gewicht | Teilnote | Begründung |
|---|---|---|---|
| Korrektheit & Robustheit | 30 % | 8.8 | Race, Panic-Behandlung, Korrekturvertrag der Validierung, NaN-Relevanz, Fail-closed bei fehlendem Provider und Audit-Schreibfehler korrekt und getestet. Abzüge: abgeschaltete Provider führen angezeigte Ergebnisse weiter aus (N3), Audit-Pflicht ohne History-Datenbank nicht durchgesetzt (N5). |
| Feature-Vollständigkeit | 20 % | 9.0 | Alle Bausteine von Phase 1 vorhanden; Redaktion bekannter Secrets, Aufbewahrung, Halbwertszeit-Reload, Bestätigungstoken, Remote-Richtlinie und `[providers] mode` sind jetzt verdrahtet. `maintain` wird erst von der App aufgerufen (akzeptiert). |
| Sicherheit | 15 % | 8.2 | Deutlich gestärkt (URL-freie Fehler, registrierte Secrets, sensible Header, Remote-Open-Richtlinie, Fail-closed-Audit, keine Echo-Diagnosen). Abzüge: Secrets im Debug-Log (M1), Secret-Präfixe durch Kürzung vor Redaktion (N1), Credential-Header bei Redirects (N2), Rohtext statt geprüfter URL an die Shell (N4), Nullen des AppRole-Bodys wirkungslos (N7), große Zahlen in Diagnosen (N6). |
| Testqualität & Abdeckung | 15 % | 8.6 | 159 Tests, Review-Tests übernommen, Stresstest für Generationen, Panic, ReadOnly-Zweig, Secret-Freiheit der Fehler, verschachtelte AppRole. Lücken: Fail-closed-Audit, Token-Ablauf (nicht testbar, da `std::time::Instant`), `set_config`/`maintain`-Verdrahtung und secret-freie Logs ungetestet (N9). |
| Codequalität & Architektur | 10 % | 8.8 | Klare, kleine Korrekturen an den richtigen Stellen (`common_mut` im Makro, `action_allowed` als zentrale Richtlinie, `scrub` im Client). Schwächen: Logging vor Redaktion, Prüfung und Ausführung auf verschiedenen Darstellungen (N4), unbegrenzt wachsende Secret-Liste (N8), Zeitquelle für TTL nicht injizierbar. |
| Dokumentation | 10 % | 8.4 | `architecture.md`, `configuration.md`, CHANGELOG und SECURITY.md sind aktualisiert und weitgehend korrekt. Einzelne Zusagen gehen über den Code hinaus: „without a writable audit log it does not run“ (N5), „the Vault sign-in body [is] wiped“ (N7), „Secrets never touch … logs“ (M1), „checked against the new provider settings“ (N3). |

**Rechnung:**
0.30 × 8.8 + 0.20 × 9.0 + 0.15 × 8.2 + 0.15 × 8.6 + 0.10 × 8.8 + 0.10 × 8.4
= 2.64 + 1.80 + 1.23 + 1.29 + 0.88 + 0.84 = **8.68 → 8.7**

## Neue Befunde

### Hoch

Keine.

### Mittel

**P1v2-M1 – Debug-Log enthält unredigierte Netzfehler (Secrets, die der Server zurückgibt)**
- Datei:Zeile: `crates/net/src/client.rs:277-283` (Redaktion erst in `:282`); Zusagen in `SECURITY.md:10-14`, `docs/architecture.md:18`
- Beschreibung: Nach jedem fehlgeschlagenen Versuch schreibt `send` `tracing::debug!(…, error = %error, …)`
  mit dem noch nicht durch `scrub` gelaufenen `NetError`. Der Fehler enthält zwar keinen URL mehr,
  aber den Fehlertext des Servers (`body_message`) und TLS-/Transportdetails. Gibt der Server ein
  Token zurück („token hvs.… is invalid“), steht es im Klartext im Log; der zurückgegebene Fehler
  ist dagegen korrekt redigiert. Genau dieses Szenario testet `errors_never_contain_secrets` – nur
  nicht für das Log.
- Auswirkung: Mit `log_level = "debug"` bzw. `SCRY_LOG=debug` (typisch bei Fehlersuche, Logdateien
  werden oft weitergegeben) landen Vault-Tokens oder API-Schlüssel in den rotierenden Logdateien.
  Belegt durch `befund_net_debug_log_does_not_contain_echoed_secret` (Log-Zeile
  `error=Review: HTTP 400: token hvs.EchoedReviewToken42 is invalid`).
- Vorschlag: `let error = self.scrub(error);` vor dem Logging, danach nur noch den redigierten
  Fehler loggen und zurückgeben; Test mit einem erfassenden `tracing`-Subscriber ergänzen
  (Muster im Reviewer-Test).

### Niedrig

**P1v2-N1 – Kürzung vor der Redaktion lässt Secret-Präfixe stehen**
- Datei:Zeile: `crates/net/src/error.rs:308-338` (`truncate(…, 200)`), `:264`, `:277`; Redaktion danach in `crates/net/src/client.rs:179-186`
- Beschreibung: `body_message`, `connect_detail` und `chain_text` kürzen auf 200/300 Zeichen,
  `redact::text` ersetzt anschließend nur vollständige Vorkommen. Reicht ein Secret über die
  Grenze, bleibt sein Anfang im Fehler stehen.
- Auswirkung: Teilweise Offenlegung (bis zu 199 Zeichen eines langen Tokens, z. B. Kopf und Teil
  der Nutzlast eines JWT). Belegt durch `befund_net_truncated_error_does_not_leak_secret_prefix`
  (Meldung endet auf `…Sup3rS3cre…`).
- Vorschlag: Erst redigieren, dann kürzen (den Redaktor in `status_error`/`classify` hineingeben
  oder die Kürzung in `scrub` verlegen).

**P1v2-N2 – Credential-Header gehen bei aktivierten Redirects an fremde Ursprünge**
- Datei:Zeile: `crates/net/src/client.rs:125-127`, `:162-176`
- Beschreibung: reqwest entfernt bei einem Redirect auf einen anderen Ursprung nur
  `Authorization`, `Cookie` u. ä. Header, die mit `Http::secret_header` gesetzt werden
  (`X-Vault-Token`, `X-API-Key`, …), werden an das Ziel weitergereicht; `set_sensitive` ändert
  daran nichts.
- Auswirkung: Derzeit gering, da `follow_redirects` standardmäßig aus ist und in Phase 1 nicht
  genutzt wird; für Integrationen (Phase 4), die Redirects folgen, ein Leck an beliebige Hosts.
  Belegt durch `befund_net_redirect_does_not_forward_secret_headers`.
- Vorschlag: Eigene `redirect::Policy::custom`, die bei Ursprungswechsel abbricht (oder nur
  gleiche Ursprünge zulässt), sobald Secret-Header gesetzt wurden; zumindest im Doc-Kommentar von
  `follow_redirects` festhalten.

**P1v2-N3 – Abgeschaltete Provider führen angezeigte Ergebnisse weiter aus**
- Datei:Zeile: `crates/core/src/engine.rs:349-358` (Kommentar `:279-280`); `docs/architecture.md:109-110`
- Beschreibung: Seit Runde 2 wird der Cache bei `set_providers` nicht mehr geleert; `execute` sucht
  den Provider, prüft aber `enabled` nicht. Ein per `[providers.<id>] enabled = false`
  abgeschalteter Provider führt noch angezeigte (und gecachte „recent“) Ergebnisse aus.
- Auswirkung: Widerspricht „checked against the new provider settings“; wer einen Provider wegen
  Fehlverhaltens abschaltet, erwartet, dass er nichts mehr tut. Belegt durch
  `befund_engine_disabled_provider_results_do_not_run`.
- Vorschlag: In `execute` `registered.enabled` prüfen und sonst `UnknownItem` liefern; Test.

**P1v2-N4 – `Open` prüft den normalisierten URL, übergibt aber den Rohtext**
- Datei:Zeile: `crates/core/src/engine.rs:648-649` (Prüfung), `:476-479` (Ausführung)
- Beschreibung: `Url::parse` entfernt Leerraum/Steuerzeichen am Rand sowie Tab/Zeilenumbruch und
  kodiert Leerzeichen und Anführungszeichen. `Platform::open` erhält aber den unveränderten String
  eines entfernten Providers, z. B. `"\thttps://ok.example/\" --remote-debugging-port=9222 \"\n"`.
- Auswirkung: Gering bei modernen Browsern (`--single-argument %1`), aber ein klassischer
  Ansatz für Argument-Injection in URL-Handler, die `%1` nicht sicher zitieren; Prüfung und
  Ausführung arbeiten auf verschiedenen Werten. Belegt durch
  `befund_engine_remote_open_runs_the_validated_address`.
- Vorschlag: Für entfernte Provider `u.as_str()` (normalisiert, prozentkodiert) an die Plattform
  übergeben, oder Ziele mit Leer-/Steuerzeichen bzw. `"` ablehnen.

**P1v2-N5 – Audit-Pflicht ohne History-Datenbank nicht durchgesetzt**
- Datei:Zeile: `crates/core/src/engine.rs:564-567`; `SECURITY.md:22-23`, `docs/architecture.md:111-113`, `docs/configuration.md:115`
- Beschreibung: Ist `audit_log = true`, aber keine `History` vorhanden, gibt `audit_start` `Ok(None)`
  zurück; ändernde Aktionen laufen ohne Eintrag mit nur einer Log-Warnung. SECURITY.md sagt
  „without a writable audit log it does not run“.
- Auswirkung: Widerspruch zwischen Zusage und Verhalten; in Phase 2 hängt es von der App ab, ob
  `None` je vorkommt. Belegt durch `befund_engine_audit_without_history_does_not_run`.
- Vorschlag: `AuditUnavailable` liefern, wenn `audit` an ist und keine History existiert (die App
  kann auf `History::in_memory` ausweichen), oder die Dokumentation präzisieren.

**P1v2-N6 – Diagnosen zitieren weiterhin große Zahlen und alphabetische Präfixe**
- Datei:Zeile: `crates/config/src/load.rs:113-127`; `crates/config/src/secret_ref.rs:105-108`
- Beschreibung: `token = 99999999999999999999` (außerhalb i64) scheitert schon im TOML-Parser,
  dessen Meldung die Zahl zitiert („invalid type: integer `99999999999999999999` as i128“).
  Außerdem wird bei `Sommer:2024` als Passwort der Präfix `"sommer"` als „unknown secret source“
  zitiert.
- Auswirkung: Rest von P1-N1; selten, aber im Widerspruch zu „Messages never repeat a secret
  value“. Belegt durch `befund_config_large_numeric_secret_is_not_echoed`.
- Vorschlag: In der Syntaxfehler-Meldung Backtick-Literale ausblenden (wie bei den
  Secret-Feldern); `UnknownScheme` nur für Präfixe nennen, die in einer kleinen Liste bekannter
  Schemata-Tippfehler liegen, sonst „unknown secret source“ ohne Wert.

**P1v2-N7 – Nullen des AppRole-Login-Bodys ist wirkungslos**
- Datei:Zeile: `crates/secrets/src/vault.rs:294-305`; `SECURITY.md:8-9`, `docs/architecture.md:120-121`
- Beschreibung: Die Secret-ID liegt zuerst ungenullt im `serde_json::json!`-Wert; der
  `Zeroizing`-Puffer wird mit `body.to_vec()` kopiert, und die Kopie (an reqwest übergeben) wird nie
  genullt. Ebenso bleiben Antwortpuffer (`Http::json`, `bytes.0`) mit Token bzw. KV-Werten ungenullt.
- Auswirkung: Gering (Speicherabbild), aber SECURITY.md sagt ausdrücklich, der Vault-Sign-in-Body
  werde genullt.
- Vorschlag: Body direkt aus einem selbst geschriebenen Puffer bauen und ohne Kopie übergeben, oder
  die Zusage in SECURITY.md/architecture.md auf den Credential Manager beschränken und die Grenze
  (Puffer von reqwest/hyper) benennen.

**P1v2-N8 – Registrierte Secrets wachsen unbegrenzt**
- Datei:Zeile: `crates/net/src/client.rs:150-158`; Aufrufer `crates/secrets/src/vault.rs:228-230`, `:293`
- Beschreibung: Jeder neue Vault-Token (AppRole-Erneuerung bei 80 % der Lease, erneuter Login nach
  403) wird registriert, nie entfernt. Es gibt kein `unregister`/Ersetzen; `scrub` läuft linear über
  die ganze Liste.
- Auswirkung: Im residenten Prozess wächst die Liste über Wochen auf Tausende Einträge (bei 1-h-Lease
  24 pro Tag), alte, widerrufene Tokens bleiben im Speicher.
- Vorschlag: Benannte Slots (`set_secret("vault-token", value)` ersetzt den alten Wert) oder eine
  Obergrenze mit Verdrängung.

**P1v2-N9 – Neue Garantien sind teilweise ungetestet**
- Datei:Zeile: `crates/core/src/engine.rs:397-401` (`AuditUnavailable`), `:425`, `:446` (TTL), `:222-227`, `:599-606`; `crates/net/src/client.rs:277-280`
- Beschreibung: Kein Test der Produktsuite deckt „fail closed“ beim Audit, den Ablauf des
  Bestätigungstokens (mit `std::time::Instant` nicht steuerbar), die Weitergabe der Halbwertszeit
  über `set_config` oder `maintain` ab; Secret-Freiheit wird nur für Fehlerobjekte, nicht für Logs
  geprüft (dadurch blieb M1 unentdeckt).
- Auswirkung: Regressionen in genau den sicherheitsrelevanten Pfaden dieser Runde bleiben
  unbemerkt.
- Vorschlag: Reviewer-Tests übernehmen (`engine_audit_write_failure_blocks_changes` u. a.), Zeitquelle
  für Tokens injizierbar machen (oder `tokio::time::Instant` mit `pause()`), Test für `set_config` →
  Frecency und `maintain` → `audit_entries`.

## Tests des Reviewers

`review-tests/phase-1-attempt-2.rs` gehört als Integrationstest in die Crate `scry-core`
(z. B. `crates/core/tests/review_phase1_v2.rs`; nutzt nur vorhandene Abhängigkeiten:
`scry-config`, `scry-net`, `rusqlite`, `tracing`, `url`, `tokio`, `tempfile`; Netzwerk nur gegen
127.0.0.1). Zum Ausführen wurde die Datei vorübergehend dorthin kopiert und danach wieder entfernt;
sie ist `rustfmt`- und `clippy -D warnings`-sauber.

- **Bestehen (4):** Audit „fail closed“ bei nicht schreibbarer Audit-Tabelle (sichere Aktionen
  laufen weiter); veraltete `Launch`-Ergebnisse gehorchen der neuen Remote-Richtlinie; ein
  Bestätigungstoken eines Items bestätigt kein anderes; Secret-Felder werden in Diagnosen nicht
  zitiert (unquotiertes Token, Datum, Array, Tabelle, Float, unterminierter String, Passwort mit
  Doppelpunkt).
- **Schlagen fehl und belegen Befunde (7, Präfix `befund_`):** P1v2-M1 (Debug-Log), P1v2-N1
  (Kürzung), P1v2-N2 (Redirect), P1v2-N3 (abgeschalteter Provider), P1v2-N4 (Rohtext an die Shell),
  P1v2-N5 (Audit ohne History), P1v2-N6 (große Zahl).

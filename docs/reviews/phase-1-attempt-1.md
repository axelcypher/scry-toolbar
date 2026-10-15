# Review Phase 1 – Foundation (Versuch 1)

**Note: 8.2 / 10** — NICHT BESTANDEN (Schwelle 8.5)

## Zusammenfassung

Geprüft wurde Commit `be3a69d` („Phase 1: foundation (config, secrets, net, core)“) auf `main`,
gemessen am Umfang von Phase 1 laut `docs/roadmap.md`. Die Oberfläche, der Hotkey, der Status-Hub
und die konkreten Integrationen sind Phase 2+ und flossen nicht in die Note ein; geprüft wurde
aber, ob die Schnittstellen von Phase 1 dafür taugen.

Prüfläufe (Windows, Rust 1.98.1):

| Befehl | Ergebnis |
|---|---|
| `cargo fmt --all -- --check` | sauber |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | sauber |
| `cargo test --workspace --locked` | 126 Tests bestanden, 1 Doctest absichtlich `ignore` (Makro-Beispiel), 0 Fehler; inkl. echtem Credential-Manager-Eintrag `scry-test/...` |

**Was gut ist.** Der Stand ist insgesamt sorgfältig und durchdacht: saubere Schichtung
(`common` → `config` → `net` → `secrets` → `core`), strikte Lints ohne `unwrap`/`expect`,
CI mit Windows, Linux, MSRV-Build und `cargo deny` (Actions per SHA gepinnt, cargo-deny per
SHA-256 geprüft). Das tolerante Laden der Konfiguration (pro Abschnitt und pro Eintrag, mit
Zeilennummern und „did you mean“) ist gut gelöst, das JSON-Schema wird gegen das Modell
getestet. `SecretString` (zeroize, kein `Display`/`Serialize`, redigiertes `Debug`) wird
konsequent genutzt. Das TLS-Pinning prüft neben dem Fingerabdruck auch die
Handshake-Signatur mit dem öffentlichen Schlüssel des Zertifikats (`verify_tls12/13_signature`),
die End-to-End-Tests mit selbst erzeugter PKI decken Pin, falschen Pin, CA-Datei, Default und
Inspektion ab. POST/PUT/PATCH/DELETE werden nie wiederholt (eigene Tests bestätigen das auch
bei Verbindungsabbruch). Die Engine löst Item und Aktion selbst aus ihrem Cache auf, statt der
Oberfläche zu vertrauen; Argumente von `Invoke` stammen aus dem gecachten Item. Read-only wird
beim Ranking und bei der Ausführung durchgesetzt, eine Neukonfiguration leert den Cache. Der
`unsafe`-Code im Credential Manager ist korrekt (Freigabe mit `CredFree`, Zeiger leben lang genug,
jede Stelle mit `// SAFETY:`). Das Integrations-Gerüst per Makro (`integration!`,
`define_integrations!`) skaliert gut auf ~20 Typen.

**Was gefunden wurde.** Kein Befund mit Schweregrad Hoch, aber sechs mittlere:
Diagnosen versprechen bei Integrations-Einträgen eine Korrektur, die nicht stattfindet (P1-M1);
Fehlermeldungen von `scry-net` können URLs samt Query-Secrets enthalten (P1-M2); gleichzeitig
gestartete Suchen können die jüngste Generation abbrechen (P1-M3, reproduziert); ein panischer
Provider bleibt dauerhaft `pending` (P1-M4); `Open`-Ziele entfernter Provider werden nicht
eingeschränkt, auch nicht im Read-only-Modus (P1-M5); `docs/architecture.md` widerspricht dem
Code an mehreren schnittstellenrelevanten Stellen (P1-M6). Dazu kommen zwölf kleinere Punkte.
Die Befunde sind gut behebbar; für Enterprise-Qualität fehlen vor allem die Robustheits- und
Sicherheitskorrekturen M1–M5.

## Bewertung nach Kriterien

| Kriterium | Gewicht | Teilnote | Begründung |
|---|---|---|---|
| Korrektheit & Robustheit | 30 % | 8.0 | Kernabläufe (Routing, Ranking, Fan-out, Timeouts, Abbruch, Retry-Semantik, Vault-Fehlerabbildung, History-Recovery) korrekt. Abzüge für den nicht eingehaltenen Korrekturvertrag der Validierung (M1), die Race in `Engine::search` (M3), den Umgang mit Provider-Panics (M4) und NaN-Relevanz (N2). |
| Feature-Vollständigkeit | 20 % | 8.8 | Alle zugesagten Bausteine von Phase 1 sind vorhanden, einschließlich Zertifikatsinspektion, Fallback-Suche, Recent-Liste und Seal-Erkennung. Lücken: Audit-Aufbewahrung und Halbwertszeit sind nicht in die Engine verdrahtet (N7), die in SECURITY.md genannte Redaktion bekannter Secrets ist nur als ungenutzte Hilfsfunktion da (M2). |
| Sicherheit | 15 % | 8.0 | Sehr solide Grundlage (SecretString, Pinning mit Signaturprüfung, kein Retry nicht idempotenter Requests, Item-Auflösung in der Engine, Klartext-Erkennung). Abzüge für Secrets in `NetError` (M2), fehlende Open-Ziel-Politik (M5), Echo von Secret-Teilen in Konfigurationsdiagnosen (N1), Read-only-Modus aus Provider-Selbstauskunft (N4), unvollständiges Nullen (N8). |
| Testqualität & Abdeckung | 15 % | 8.0 | 126 aussagekräftige Tests, echte TLS-E2E-Tests, wiremock für Vault, realer Credential-Manager-Test, Proptest für Dauern. Aber: der `ReadOnly`-Zweig von `execute` wird nie erreicht, der Services-Test prüft bei der Timeout-Warnung nicht den Wert (dadurch blieb M1 unentdeckt), keine Tests für Panics, Nebenläufigkeit, Secret-Freiheit von Netzfehlern oder Fuzzing des Loaders (N12). |
| Codequalität & Architektur | 10 % | 8.8 | Klare Module, gute Fehlertypen mit stabilen Codes, durchgängig dokumentiert, Makro-Gerüst für Integrationen, `Platform`-Abstraktion für Phase 2 tauglich. Kleinere Schwächen: Read-only-Quelle (N4), Audit-Log hängt an der History-Datenbank, Verdrahtung über `EngineConfig` unvollständig (N7). |
| Dokumentation | 10 % | 7.8 | Ausführliche Konfigurationsreferenz, gute Modul-Doku, README/CHANGELOG/SECURITY vorhanden. `architecture.md` widerspricht dem Code bei Risikostufen, Item-ID-Format, Konfigurationsschlüsseln, Tie-Break und Provider-Zuständen; Wertebereich der Ranking-Formel falsch; SECURITY.md verspricht Redaktion, die nicht verdrahtet ist (M6, M2). |

**Rechnung:**
0.30 × 8.0 + 0.20 × 8.8 + 0.15 × 8.0 + 0.15 × 8.0 + 0.10 × 8.8 + 0.10 × 7.8
= 2.40 + 1.76 + 1.20 + 1.20 + 0.88 + 0.78 = **8.22 → 8.2**

## Befunde

### Hoch

Keine.

### Mittel

**P1-M1 – Validierung meldet bei Integrations-Einträgen eine Korrektur, die nicht stattfindet**
- Datei:Zeile: `crates/config/src/validate.rs:297-323` (mit `crates/config/src/integrations.rs:37-51`)
- Beschreibung: Für `keyword`, `poll_interval` und `timeout` eines Integrations-Eintrags gibt
  `integration_common` Warnungen aus („the type's keyword is used“, „the type's default is used“),
  arbeitet aber nur auf der geborgten Sicht `CommonFields<'_>` und kann nichts ändern. Der
  ungültige Wert (z. B. `timeout = "500ms"`, `poll_interval = "1s"`, `keyword = "a b"`) bleibt im
  geladenen `Config`. Das widerspricht `docs/configuration.md` („A value is out of range — It is
  clamped“) und dem Modulvertrag („The configuration that comes out is always usable“).
- Auswirkung: Jede der ~20 künftigen Integrationen müsste die Bereiche selbst erneut prüfen;
  wer es vergisst, pollt z. B. jede Sekunde oder verwendet ein Keyword mit Leerzeichen, das nie
  matchen kann. Die Diagnose sagt dem Nutzer etwas Falsches. Belegt durch
  `befund_config_out_of_range_integration_values_are_reset`.
- Vorschlag: Validierung auf `&mut` umstellen (z. B. `fn common_mut(&mut self) -> CommonFieldsMut`
  im Makro) und die Werte auf `None` setzen; im bestehenden Services-Test zusätzlich den Wert
  prüfen.

**P1-M2 – `NetError` kann URLs mit Query-Secrets enthalten; Redaktion bekannter Secrets ist nicht verdrahtet**
- Datei:Zeile: `crates/net/src/error.rs:121`, `:134`, `:214-224`; `crates/common/src/redact.rs:322-337`, `:396-404`; `SECURITY.md:9-10`
- Beschreibung: `classify` nutzt für Decode-, Body- und sonstige Fehler `chain_text(&err)`, also
  `reqwest::Error::to_string()`, das den vollständigen URL enthält („… for url
  (http://…/status?api_key=SuperSecret123)“). `redact::url` wird hier nicht angewendet. Außerdem
  sind `redact::text` (bekannte Secret-Werte) und `is_sensitive_header` im Produktcode ungenutzt,
  Fehlerkörper entfernter Systeme (`body_message`) werden ungefiltert übernommen, und `_sid`
  (Synology) wird von `is_sensitive_param` nicht erkannt.
- Auswirkung: API-Schlüssel oder Session-IDs in Query-Parametern gelangen in
  `ProviderError.message`, damit in die Oberfläche, Logdateien und das Audit-Log. SECURITY.md
  verspricht Redaktion von „headers, known secret values“, die so nicht existiert. Belegt durch
  `befund_net_body_error_does_not_leak_query_secrets`.
- Vorschlag: In `classify` mit `err.without_url()` arbeiten und den URL nur über `redact::url`
  ausgeben; `Http` die Secrets der Verbindung kennen lassen (oder einen Redaktor übergeben) und
  alle Fehlertexte durch `redact::text` schicken; `_sid`/`sid`-Varianten aufnehmen; Test, dass
  kein Fehlertyp einen Query-Secret enthält.

**P1-M3 – Gleichzeitige Suchen können die jüngste Generation abbrechen**
- Datei:Zeile: `crates/core/src/engine.rs:283-288`
- Beschreibung: `search` vergibt die Generation mit `fetch_add` und tauscht danach getrennt das
  Abbruch-Token unter dem Mutex. Starten zwei Suchen gleichzeitig, kann die ältere (Generation n)
  ihr Token nach der jüngeren (n+1) eintragen und diese abbrechen; die ältere läuft dann zu
  Ende und liefert `done`.
- Auswirkung: Die Oberfläche zeigt als Endergebnis die Treffer einer veralteten Eingabe. In
  Tauri laufen Kommandos nebenläufig, das Szenario ist bei schnellem Tippen realistisch. Im
  Review in 10 von 25 Läufen reproduziert (je 1–2 von 400 Runden) mit
  `befund_engine_newest_generation_survives_concurrent_searches`.
- Vorschlag: Generation unter demselben Lock vergeben und Token tauschen (oder nur abbrechen,
  wenn die eigene Generation größer ist als die gespeicherte); dasselbe für `cancel()` prüfen.

**P1-M4 – Ein panischer Provider bleibt im Abschluss-Update `pending`**
- Datei:Zeile: `crates/core/src/engine.rs:618-645`, `:706-711`
- Beschreibung: Panikt `Provider::search`, endet der Task ohne Nachricht; `consume` wartet, bis
  alle Sender weg sind, und kehrt dann still zurück. Der Provider steht im finalen Update
  (`done: true`) weiter auf `Pending`.
- Auswirkung: Die Oberfläche zeigt dauerhaft einen Spinner; der Fehler wird nirgends gemeldet
  (bei 20 Integrationen aus Fremdcode/-daten nicht unwahrscheinlich). Belegt durch
  `befund_engine_panicking_provider_is_reported_failed`.
- Vorschlag: Den Provider-Aufruf mit `FutureExt::catch_unwind` (über `AssertUnwindSafe`) kapseln
  oder die `JoinHandle`s auswerten und `Failed { kind: Failed, "provider crashed" }` melden;
  übrige Pending-Einträge beim Abschluss explizit auf einen Endzustand setzen.

**P1-M5 – `Open`-Ziele entfernter Provider sind unbeschränkt, auch im Read-only-Modus**
- Datei:Zeile: `crates/core/src/engine.rs:395-398`, `crates/core/src/model.rs:141-150`, `crates/core/src/engine.rs:796-801`
- Beschreibung: `Action::open` ist immer `Risk::Safe`; die Engine reicht das Ziel unverändert an
  `Platform::open` (später `ShellExecute`) weiter. Ein entfernter Provider, dessen Ziele aus
  Fremddaten stammen (Traefik-Router, Home-Assistant-Attribute, Gitea-Links), kann damit
  `C:\Windows\System32\cmd.exe`, `file:`-URLs oder UNC-Pfade öffnen lassen – im Read-only-Modus
  bleibt die Aktion sichtbar und ausführbar.
- Auswirkung: Ein kompromittiertes oder manipuliertes Homelab-System kann lokale Programme
  starten, obwohl SECURITY.md die Engine als Durchsetzungspunkt beschreibt. Belegt durch
  `befund_engine_restricts_open_targets_of_remote_providers`.
- Vorschlag: Zentrale Richtlinie in der Engine: für `remote`-Provider nur `http`/`https`
  (optional konfigurierbare Schemata), `Launch`/`Reveal` für entfernte Provider gar nicht oder
  nur mit Risiko ≥ `Change`; Test dafür.

**P1-M6 – `docs/architecture.md` widerspricht dem Code an schnittstellenrelevanten Stellen**
- Datei:Zeile: `docs/architecture.md:52`, `:60`, `:64-65`, `:67`, `:71`, `:83`, `:105`; `crates/core/src/rank.rs:5`; `docs/configuration.md:38`
- Beschreibung: (a) Risikostufe heißt im Code `change`, in der Architektur `confirm`, und der
  Schlüssel `confirm_level` existiert nicht (`actions.confirm`); (b) `search_timeout_ms` heißt
  `search.timeout`; (c) Item-ID ist `<provider id>:<native id>` mit Provider-ID
  `<type>.<instance>`, nicht `<provider>:<instance>:<kind>:<native id>`; (d) Gleichstand wird nach
  Provider-ID alphabetisch, nicht nach Provider-Reihenfolge aufgelöst; (e) Provider-Zustände sind
  `pending/done/failed/timed-out`, nicht `loading/error/unauthorised`; (f) Abhängigkeiten: `net`
  hängt von `config` ab, `secrets` von `net` – nicht „auf einer Ebene“; (g) `rank.rs` dokumentiert
  `m` als 0–1.35, erreichbar sind 1.25; (h) „Unknown keys get a did you mean suggestion“ gilt nur
  für Top-Level-Schlüssel und Integrationstypen, innerhalb von Abschnitten kommt die
  serde-Liste aller Schlüssel.
- Auswirkung: Phase 2 (UI, Tauri-Kommandos) baut auf genau diesen Begriffen auf; falsche Doku
  führt zu falschen Schnittstellen.
- Vorschlag: Architektur auf den Code abgleichen, Wertebereich korrigieren, „did you mean“ auch
  in Abschnitten anbieten oder die Doku einschränken.

### Niedrig

**P1-N1 – Konfigurationsdiagnosen wiederholen Teile eines Secrets**
- Datei:Zeile: `crates/config/src/secret_ref.rs:103`, `crates/config/src/load.rs:422`
- Beschreibung: Ein eingefügtes Token mit Doppelpunkt (`ghp_…:x`) ergibt „unknown secret source
  "ghp_…"“ (klein geschrieben); ein numerisch eingetragenes Secret (`token = 98765432`) wird von
  serde im Typfehler zitiert („integer `98765432`“).
- Auswirkung: Verstößt gegen „Messages never repeat a secret value“ (configuration.md:38);
  Diagnosen landen im Log und im Einstellungsfenster. Belegt durch
  `befund_config_secret_ref_error_does_not_echo_token_prefix` und
  `befund_config_numeric_secret_is_not_echoed`.
- Vorschlag: `UnknownScheme` nur für kurze, rein alphabetische Präfixe zitieren, sonst
  `Plaintext`; für `SecretRef` eine eigene `deserialize_any`-Variante mit neutraler Meldung bei
  Nicht-Strings.

**P1-N2 – Provider-Relevanz wird nicht bereinigt**
- Datei:Zeile: `crates/core/src/rank.rs:78`, `crates/core/src/model.rs:211`
- Beschreibung: `Item::relevance` ist öffentlich; ein direkt gesetzter Wert (NaN, 7.0) umgeht die
  Klammerung des Builders. NaN wird per `total_cmp` an die Spitze sortiert.
- Auswirkung: Ein fehlerhafter Provider verdrängt alle anderen Treffer. Belegt durch
  `befund_engine_sanitises_provider_relevance`.
- Vorschlag: In `match_quality` bzw. `rank_batch` klammern und NaN verwerfen.

**P1-N3 – Smart Case macht Suchen mit Großbuchstaben case-sensitiv**
- Datei:Zeile: `crates/core/src/rank.rs:46`
- Beschreibung: `CaseMatching::Smart`: „Proxmox“ findet „proxmox-backup“ nicht. Nicht
  dokumentiert; Keywords sind dagegen case-insensitiv.
- Auswirkung: Überraschendes Verhalten bei einem Launcher (Großschreibung am Wortanfang ist
  üblich). Belegt durch `befund_rank_upper_case_query_matches_lower_case_title`.
- Vorschlag: `CaseMatching::Ignore` (Groß-/Kleinschreibung nur als Bonus) oder dokumentieren.

**P1-N4 – Read-only beruht auf der Selbstauskunft des Providers und ist im Grenzfall „fail-open“**
- Datei:Zeile: `crates/core/src/provider.rs:24`, `crates/core/src/engine.rs:326-330`
- Beschreibung: Der Modus kommt aus `ProviderInfo::mode`, nicht aus `integrations.<type>[i].mode`;
  `[providers.<id>]` kann ihn nicht überschreiben. Ist der Provider zwischen `lookup` und dem
  Lesen der Providerliste verschwunden (`registered == None`), wird die Read-only-Prüfung
  übersprungen und `Open`/`Launch`/`Copy` laufen.
- Auswirkung: Vergisst eine künftige Integration, den Modus durchzureichen, ist Read-only still
  wirkungslos; das Zeitfenster der Race ist klein.
- Vorschlag: Modus beim Registrieren aus der Konfiguration erzwingen (oder per Vertragstest für
  jede Integration prüfen); bei `registered == None` nicht-`Safe` und `Launch` ablehnen.

**P1-N5 – Bestätigung ist ein boolescher Parameter der Oberfläche**
- Datei:Zeile: `crates/core/src/engine.rs:303-348`
- Beschreibung: `execute(…, confirmed: true, …)` genügt; eine kompromittierte Web-View kann
  gefährliche Aktionen der angezeigten Items ohne Rückfrage auslösen.
- Auswirkung: Gering, solange die Web-View vertrauenswürdig ist; SECURITY.md verspricht aber
  „dangerous actions need explicit confirmation“.
- Vorschlag: Zweistufig mit kurzlebigem, an Item und Aktion gebundenem Bestätigungstoken; für
  `dangerous` optional native Bestätigung (Phase 2).

**P1-N6 – Audit-Eintrag erst nach der Aktion, Schreibfehler nur geloggt**
- Datei:Zeile: `crates/core/src/engine.rs:350-360`, `:475-477`
- Beschreibung: Es gibt keinen Eintrag „gestartet“; stürzt der Prozess während einer Aktion ab
  oder scheitert das Schreiben, fehlt jede Spur.
- Auswirkung: Audit-Log ist bei Fehlern unvollständig.
- Vorschlag: Absicht vor der Ausführung protokollieren und Ergebnis nachtragen; ohne `History`
  bzw. bei Schreibfehlern deutlich warnen.

**P1-N7 – Verdrahtung von Aufbewahrung und Halbwertszeit fehlt**
- Datei:Zeile: `crates/core/src/history.rs:91`, `:143`, `:269`; `crates/core/src/engine.rs:34-43`
- Beschreibung: `History::prune` wird nirgends aufgerufen, `EngineConfig` trägt weder
  `audit_retention` noch `frecency_half_life`; die Halbwertszeit wird nur beim Öffnen gesetzt,
  Live-Reload wirkt darauf nicht.
- Auswirkung: `actions.audit_retention` und Änderungen an `search.frecency_half_life` haben ohne
  zusätzliche Verdrahtung in Phase 2 keine Wirkung.
- Vorschlag: `Engine::set_config` bzw. `History::set_half_life` anbieten und `prune` periodisch
  (z. B. beim Start und täglich) aus der Engine auslösen.

**P1-N8 – Klartextkopien von Secrets werden nicht genullt**
- Datei:Zeile: `crates/secrets/src/credman.rs:46-67`, `:218-229`; `crates/secrets/src/vault.rs:280`
- Beschreibung: Der Puffer von `CredReadW` wird ohne `SecureZeroMemory` freigegeben; die
  UTF-16-Zwischenwerte und die `trim_end_matches`-Kopie sind normale `Vec`/`String`; der
  AppRole-Body enthält die Secret-ID in einem `serde_json::Value`.
- Auswirkung: Gering (Speicherabbild); widerspricht aber dem Anspruch „wiped when dropped“.
- Vorschlag: `Zeroizing` für Zwischenpuffer, Blob vor `CredFree` nullen, Login-Body als
  `Zeroizing<Vec<u8>>` bauen.

**P1-N9 – Vault-Details: verschachtelte Mounts, AppRole-Mount mit `/`, `http://` ohne Warnung**
- Datei:Zeile: `crates/secrets/src/vault.rs:278`, `crates/config/src/secret_ref.rs:118-130`, `crates/config/src/validate.rs:122`
- Beschreibung: `push(&approle_mount)` kodiert `/` als `%2F`, verschachtelte AppRole-Mounts gehen
  daher nicht; KV-Mounts mit mehreren Segmenten (`team/kv`) sind nicht adressierbar; eine
  Vault-Adresse mit `http://` (Token im Klartext) wird ohne Warnung akzeptiert.
- Auswirkung: Einschränkungen bei verbreiteten Vault-Layouts; unsichere Konfiguration bleibt
  unbemerkt.
- Vorschlag: Mount segmentweise pushen, Syntax für mehrteilige Mounts dokumentieren (z. B.
  `vault:team/kv//pfad#feld` oder eigenes `mount`-Feld), Warnung bei `http://` für Vault und
  Integrationen mit Zugangsdaten.

**P1-N10 – `scry-net`: wirkungsloser Jitter, unbegrenzte Antwortgrößen, Secret-Header nicht als sensibel markiert**
- Datei:Zeile: `crates/net/src/client.rs:50`, `:199`, `:224`; `crates/secrets/src/vault.rs:226`
- Beschreibung: `Instant::now().elapsed()` ist praktisch 0, der Jitter hängt damit nur von PID
  und Versuch ab; Fehler- und JSON-Körper werden ohne Obergrenze gelesen; `X-Vault-Token` und
  andere eigene Header werden nicht mit `set_sensitive(true)` gesetzt.
- Auswirkung: Gering (Einzelnutzer); Speicher-DoS durch ein fehlerhaftes System möglich;
  Header erscheinen in `Debug`-Ausgaben von Requests.
- Vorschlag: Jitter aus `SystemTime`-Nanos oder einem kleinen PRNG, Größenlimit (z. B. 8 MiB,
  Fehlerkörper 64 KiB), Hilfsfunktion `Http::secret_header`.

**P1-N11 – Konfiguration: Name ungetrimmt gespeichert, `log_level` ungeprüft**
- Datei:Zeile: `crates/config/src/validate.rs:278`, `:37-45`
- Beschreibung: `name` wird getrimmt geprüft, aber ungetrimmt übernommen (Leerzeichen landen in
  Provider-IDs); ein ungültiger Filter wie `log_level = "verbose"` lässt erst
  `logging::init` scheitern.
- Auswirkung: Uneinheitliche IDs; Logging kann beim Start ausfallen.
- Vorschlag: Name trimmen; `log_level` gegen die Filtersyntax prüfen und auf `"info"`
  zurückfallen (Diagnose).

**P1-N12 – Testlücken**
- Datei:Zeile: `crates/core/tests/engine.rs:263-285`, `crates/config/src/integrations/services.rs:118-149`
- Beschreibung: Der Read-only-Test endet mit `UnknownAction`, der `ReadOnly`-Zweig von `execute`
  (inkl. Audit `refused`) wird nie ausgeführt; der Services-Test prüft bei der Timeout-Warnung
  nicht den Wert (M1 blieb so unentdeckt). Es fehlen Tests für Provider-Panics, nebenläufige
  Suchen, Secret-Freiheit aller Fehlertypen und ein Fuzz-/Proptest des Loaders.
- Auswirkung: Regressionen in sicherheitsrelevanten Pfaden werden nicht erkannt.
- Vorschlag: Die Tests aus `review-tests/phase-1-attempt-1.rs` übernehmen und um einen
  direkten Test des `ReadOnly`-Zweigs ergänzen.

## Was für 8.5 nötig ist

In dieser Reihenfolge:

1. **P1-M3** – Generationsvergabe und Token-Tausch atomar machen; Stresstest übernehmen.
2. **P1-M2** – `NetError` ohne URL-Query/Secrets (`without_url`, `redact::url`), Redaktion
   bekannter Secrets tatsächlich verdrahten oder SECURITY.md anpassen; Test übernehmen.
3. **P1-M5** – Open-/Launch-/Reveal-Richtlinie für entfernte Provider in der Engine; Test.
4. **P1-M1** – Integrationswerte bei Warnungen wirklich zurücksetzen; Wert im Test prüfen.
5. **P1-M4** – Provider-Panics abfangen und als `failed` melden; kein `pending` im
   Abschluss-Update.
6. **P1-M6** – `architecture.md`, `rank.rs`-Doku und „did you mean“-Aussage mit dem Code
   abgleichen.
7. **P1-N12** – fehlende Tests (inkl. `ReadOnly`-Zweig) und die Review-Tests in die regulären
   Suites übernehmen.
8. Empfohlen, aber für 8.5 nicht zwingend: P1-N1, P1-N2, P1-N4 und P1-N7.

## Tests des Reviewers

`review-tests/phase-1-attempt-1.rs` gehört als Integrationstest in die Crate `scry-core`
(z. B. `crates/core/tests/review_phase1.rs`; nutzt `scry-config`, `scry-net`, `proptest`,
`tokio`, nur Netzwerk gegen 127.0.0.1). Zum Ausführen wurde die Datei vorübergehend dorthin
kopiert und danach wieder entfernt.

- **Bestehen (10):** Retry nur für GET (3 Versuche), POST/PUT/PATCH/DELETE genau einmal, POST
  auch bei Verbindungsabbruch nicht wiederholt; Tippfehler in `[actions]` bzw. im `mode` führen
  zu sicheren Defaults bzw. zum Überspringen; Proptests: Loader panikt bei beliebigem und
  TOML-artigem Text nicht und liefert stets eine Konfiguration, die `validate_config` nicht
  mehr ändert; `split_keyword`/`QueryMatcher` paniken bei beliebigem Unicode nicht; veraltete
  Items umgehen Read-only nach einer Neukonfiguration nicht; die Oberfläche kann keine
  erfundenen Items oder Aktionen ausführen; Wertebereich von `m`.
- **Schlagen fehl und belegen Befunde (9, Präfix `befund_`):** P1-M1, P1-M2, P1-M3
  (probabilistisch, in 10 von 25 Läufen), P1-M4, P1-M5, P1-N1 (zwei Tests), P1-N2, P1-N3.

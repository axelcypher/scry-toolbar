# Review Phase 2 – Nachtrag (Versuch 9)

**Note: 8.9 / 10** — BESTANDEN (Schwelle 8.5)

Geprüfter Stand: Branch `main`, Commit `21186dd`. Gegenstand sind die Teile von `d068804`, die
App-Hülle und Einstellungsfenster betreffen. Es sind die Behebungen zu
[phase-2-attempt-8.md](phase-2-attempt-8.md):

- **Suche:**
  - `Engine::set_runtime` und der Rückfall in `Engine::search` (`crates/core/src/engine.rs`);
  - gesetzt in `app/src/lib.rs`;
  - der Befehl `search` in `app/src/commands.rs` betritt die Laufzeit nicht mehr selbst;
  - Test `a_search_outside_the_runtime_runs_on_the_engines_own` (`crates/core/tests/engine.rs`).
- **Texte:**
  - der Hinweis in `crates/secrets/src/lib.rs`;
  - `ui/src/settings/labels.ts`, `messages.ts`, `texts.ts`.
- **Pfade in Worten:** Anführungszeichen nach Sprache, Namen der lokalen Bereiche und Quellen
  (`ui/src/settings/where.ts`).
- **Regeln der Verweise:** Länge in Bytes und C1-Steuerzeichen (`ui/src/settings/secretRef.ts`)
  mit `secretRef.test.ts`.
- **Übernommene Reviewer-Tests:** `app/tests/review_phase2_v8.rs`,
  `ui/src/review/phase-2-attempt-8.test.ts`.

## Zusammenfassung

**Die Suche vom Hauptfaden ist richtig gebaut.**

- `run()` läuft auf dem Hauptfaden ohne Laufzeit (`main.rs` ohne `#[tokio::main]`). Dort
  entsteht die Engine. `tauri::async_runtime::handle()` legt die globale Laufzeit von Tauri an,
  oder gibt sie zurück; deren `Handle` bekommt die Engine (`lib.rs:140-141`).
- Tauri benutzt dieselbe globale Laufzeit später für Befehle und `async_runtime::spawn`.
- Der synchrone Befehl `search` (`commands.rs:67-79`) läuft auf dem Hauptfaden. Dort findet
  `Handle::try_current()` nichts, also nimmt `search` das gespeicherte `Handle`
  (`engine.rs:396-406`).
- Nachgestellt im Reviewer-Test: eine Laufzeit wie die von Tauri (mehrere Fäden, `enable_all`),
  `set_runtime`, ein Aufruf von einem Faden ohne Kontext.
  - Die Ergebnisse kommen, und die Quelle läuft auf einem Faden der Laufzeit, nicht auf dem
    aufrufenden.
  - Eine neue Suche bricht die alte ab wie vorher.
  - Wer selbst in einer Laufzeit ist, sucht in dieser (`try_current` zuerst). So bleiben alle
    `#[tokio::test]` gültig.
- `Engine::new` gibt es in der App nur einmal (`lib.rs:135`). Die beiden anderen Aufrufe liegen
  in Tests (`switcher.rs`, `system.rs`). Einen weiteren Aufrufer von `search` ohne Laufzeit
  gibt es nicht.

**Ohne jede Laufzeit** gibt es keine Panik mehr. Der Empfänger endet sofort, ohne Update; ein
Eintrag im Log sagt warum. Die Quelle wird nicht gefragt (Reviewer-Test). Das ist der
dokumentierte Rückfall. In der App ist er nicht erreichbar, solange `set_runtime` in `run()`
steht.

Fehlt die Zeile einmal, zeigt der Launcher keine Ergebnisse und keine Meldung. Kein Test merkt
es. Der übernommene Test `die_suche_braucht_keinen_kontext_vom_aufrufer` besteht auch dann,
denn er gibt der Engine keine Laufzeit und prüft nur „keine Panik“ (N1).

**Die Texte (P2v8-N2) sind behoben:**

- Der Hinweis hat keine Lücke mehr (`crates/secrets/src/lib.rs:84`).
- Kein deutscher Text sagt mehr „Credential Manager“ (`labels.ts`, `messages.ts`; Reviewer-Test
  über alle Feldhilfen und Fehlertexte).
- Der Satz unter dem Feld spricht vom „Wert (Passwort, Token oder Schlüssel)“
  (`texts.ts:123-126`).
- Englische Pfade setzen Namen in englische Anführungszeichen (`where.ts:65`).

**Die Regeln (P2v8-N3) stimmen jetzt mit dem Backend überein**, in Bytes und Steuerzeichen:

- Geprüft habe ich die Grenzen mit Umlauten (2 Bytes), dem Euro-Zeichen (3) und Emoji (4 Bytes,
  2 UTF-16-Einheiten).
- U+0000, U+007F, U+0080, U+0085 und U+009F gelten als Steuerzeichen, U+00A0 und U+00AD nicht.
  Das entspricht `char::is_control`.
- Zwei Reste:
  - Der Text sagt weiter „256 druckbare Zeichen“.
  - U+0085 am Rand schneidet das Backend ab, die Oberfläche nicht (N2).

**Die Namen der Bereiche (P2v8-N4) sind weitgehend behoben:**

- `files.everything` heißt jetzt „Lokale Quellen › Dateien (Everything) › Everything.exe“.
  `web.engines[0].url` wird „Lokale Quellen › Websuche › Suchmaschinen › „Google“ › Adresse“,
  Anwendungen und Obsidian ebenso. `providers.files` wird „Quellen › Dateien (Everything)“.
- `previous === 'providers'` greift nur direkt nach der obersten Ebene. Ein tieferes Feld
  `providers` gibt es im Schema nicht.
- Offen bleiben zwei Dinge (N3):
  - die Quellen der Integrationen (`providers.proxmox.cluster` bleibt „proxmox › cluster“);
  - die Felder unter einer Quelle (`weight` statt „Gewicht“). Das war schon vor `d068804` so.

**Probestart nicht durchgeführt.** Der Auftrag schließt den Start von `scry.exe` aus. Das
Skript für den Probestart, das Versuch 8 empfohlen hat, gibt es nicht (`scripts/` enthält nur
`release.ps1`). Der Weg der App ist deshalb nur durch den nachgestellten Test belegt, nicht im
echten Fenster.

## Prüfläufe

Gemeinsam mit dem Nachtrag zu Phase 6 ([phase-6-attempt-4.md](phase-6-attempt-4.md)), Stand
`21186dd`, Werkzeuge aus `%USERPROFILE%\.cargo\bin`, `CARGO_TARGET_DIR=%TEMP%\scry-target-reviewB`:

| Prüfung | Ergebnis |
|---|---|
| `cargo fmt --all -- --check` | grün |
| `cargo clippy --workspace --all-targets -- -D warnings` | grün |
| `cargo test --workspace --no-fail-fast` | grün: 901 bestanden, 12 ignoriert, 0 fehlgeschlagen; keine Wiederholung nötig |
| `ui/`: `npm run check` | grün (4504 Dateien, 0 Fehler, 0 Warnungen) |
| `ui/`: `npm test` | grün: 244 Tests |
| Reviewer-Tests Rust (Kopie `app/tests/review_phase2_v9.rs`) | 6 Tests, alle grün. `cargo clippy -p scry-app --tests -- -D warnings` und `rustfmt --check` grün. |
| Reviewer-Tests Oberfläche (Kopie `ui/src/review/phase-2-attempt-9.test.ts`) | 10 Tests: 6 grün, 4 `befund_` schlagen erwartungsgemäß fehl. `npm run check` mit der Kopie: 0 Fehler. |
| Probestart der Release-Fassung | nicht durchgeführt (Vorgabe des Auftrags) |

Die Kopien sind wieder entfernt.

## Nachprüfung früherer Befunde

| Befund | Status | Nachweis |
|---|---|---|
| P2v8-N1 `Engine::search` braucht den Kontext des Aufrufers; kein Test für `c0ac206` | **weitgehend behoben** | Die Engine hält ein `Handle` (`engine.rs:249-251,273,286-290`). `search` nimmt den Kontext des Aufrufers oder den eigenen (`engine.rs:396-406`). `lib.rs:140-141` setzt ihn, `commands.rs:67-70` betritt nichts mehr. Test mit Ergebnissen: `crates/core/tests/engine.rs:947`. Offen: <ul><li>Das `Handle` ist optional statt Teil von `Engine::new`; ohne es endet die Suche still.</li><li>Der übernommene v8-Test prüft nur „keine Panik“ (N1).</li><li>Für den Bau des Einstellungsfensters außerhalb des Hauptfadens gibt es weiter keinen Test.</li><li>Das Skript für den Probestart fehlt.</li></ul> |
| P2v8-N2 Texte: Lücke, „Credential Manager“, „Passwort“, Anführungszeichen | **behoben** | `crates/secrets/src/lib.rs:84`, `labels.ts:127,172`, `messages.ts:107-108`, `texts.ts:123-126`, `where.ts:65`. Der v8-Test `der_hinweis_zum_fehlenden_eintrag_hat_keine_luecke` und der Oberflächentest zu den Anführungszeichen bestehen ohne Präfix. |
| P2v8-N3 Randregeln der Oberfläche weichen vom Backend ab | **weitgehend behoben** | `secretRef.ts:33-38` zählt Bytes und prüft U+007F–U+009F. Tests: `secretRef.test.ts:15-18` und der Reviewer-Test v9 (Grenzen für 2, 3 und 4 Bytes, Cc gegen Cf). Offen: Der Text sagt „Zeichen“ (`texts.ts:136`, `messages.ts:27`, `secret_ref.rs:71`). U+0085 am Rand wird verschieden behandelt (N2). |
| P2v8-N4 `describePath` kennt die lokalen Bereiche nicht | **weitgehend behoben** | `where.ts:26-49,72-76`. Tests: `secretRef.test.ts:55-56`, v8-Test ohne Präfix, Reviewer-Test v9 in beiden Sprachen. Offen: Quellen der Integrationen und Felder unter einer Quelle (N3). |
| P2v7-N1 leerer Text in einem neuen Abschnitt | offen (unverändert, weiter nicht erreichbar) | `ui/src/settings/diff.ts` seit `c17f14d` nicht geändert. |
| P2v7-N2 Knopf „Ausschalten“ ohne Test, Doku | offen | Nicht Gegenstand von `d068804`. |

## Bewertung nach Kriterien

| Kriterium | Gewicht | Teilnote | Begründung |
|---|---|---|---|
| Korrektheit & Robustheit | 30 % | 9.0 | Die Suche vom Hauptfaden läuft auf der Laufzeit von Tauri. Abbruch und `#[tokio::test]` bleiben richtig, nachgestellt im Test. Ohne Laufzeit gibt es keine Panik mehr. Die Regeln der Verweise stimmen in Bytes und Steuerzeichen mit dem Backend überein. Abzüge: Der Rückfall ohne Laufzeit ist still (N1). U+0085 am Rand wird in Oberfläche und Backend verschieden behandelt (N2, sehr selten). |
| Feature-Vollständigkeit | 20 % | 9.0 | Die Pfade nennen jetzt alle Bereiche mit den Namen des Fensters, auch die lokalen Quellen. Die Texte nennen die Windows-Bezeichnung. Abzug: Quellen der Integrationen und ihre Felder erscheinen roh (N3). |
| Sicherheit | 15 % | 8.9 | Unverändert gut; die Änderungen berühren keine Rechte und keine Geheimnisse. |
| Testqualität & Abdeckung | 15 % | 8.6 | Besser als in Versuch 8. Der Weg ohne Kontext hat einen Test mit Ergebnissen. Die Bytes sind an den Grenzen geprüft, die neuen Pfade in beiden Sprachen; die v8-Tests sind unverändert übernommen. Abzüge (N1): <ul><li>Der übernommene Test `die_suche_braucht_keinen_kontext_vom_aufrufer` besteht auch dann, wenn die Suche nichts tut.</li><li>Die Verdrahtung in `run()` sichert kein Test.</li><li>Der Bau des Fensters außerhalb des Hauptfadens hat keinen Test.</li><li>Einen Probestart gibt es weiter nicht.</li></ul> |
| Codequalität & Architektur | 10 % | 9.0 | Die Engine hält ihre Laufzeit wie `AiHub`, `commands.rs` ist einfacher geworden. `where.ts` bleibt rein und klein. Abzug: `Option` plus Setter lässt das Vergessen weiter zu; ein Parameter von `Engine::new` würde es ausschließen. |
| Dokumentation | 10 % | 8.9 | Der Vertrag steht richtig am Code (`engine.rs:378-380`), die Kommentare in `lib.rs` und `commands.rs` stimmen. Alle Behebungen stehen im `CHANGELOG.md`. Abzug: Die Meldung zu einem zu langen Namen spricht von Zeichen, gezählt werden Bytes (N2). |

**Rechnung:** 0.30 · 9.0 + 0.20 · 9.0 + 0.15 · 8.9 + 0.15 · 8.6 + 0.10 · 9.0 + 0.10 · 8.9
= 2.700 + 1.800 + 1.335 + 1.290 + 0.900 + 0.890 = **8.915 → 8.9**

## Neue Befunde

### Hoch

Keine.

### Mittel

Keine.

### Niedrig

#### P2v9-N1 – Ohne Laufzeit endet die Suche still; der übernommene Test prüft das nicht

- Datei:Zeile:
  - `crates/core/src/engine.rs:273,286-290` (optionales `Handle`);
  - `crates/core/src/engine.rs:405` (nur ein Eintrag im Log);
  - `app/tests/review_phase2_v8.rs:71-89`.
- Beschreibung:
  - Ohne Kontext und ohne `set_runtime` liefert `search` einen Empfänger, der sofort endet.
    Der Launcher zeigt dann keine Ergebnisse und keine Meldung. Heute ist das nicht erreichbar.
    Ein neuer Aufrufer, etwa eine zweite Engine, wiederholt aber denselben Fehler wie
    `c0ac206`, nur leiser.
  - Der übernommene Test `die_suche_braucht_keinen_kontext_vom_aufrufer` baut eine Laufzeit,
    gibt sie der Engine aber nicht, und prüft nur, dass nichts in Panik gerät. Er besteht also
    gerade im stillen Rückfall. Belegt durch `der_test_aus_versuch_8_besteht_auch_ohne_ergebnis`
    (bestanden, zeigt die Schwäche).
  - Den Weg der App sichern erst `a_search_outside_the_runtime_runs_on_the_engines_own` und
    `die_suche_vom_hauptfaden_laeuft_auf_der_laufzeit_der_app` (v9), weil sie Ergebnisse
    verlangen. Dass `run()` `set_runtime` aufruft, sichert kein Test.
- Vorschlag:
  - `Engine::new` das `Handle` als Parameter geben, oder `search` ohne Laufzeit ein letztes
    Update mit `done` und einem Fehler der Quelle schicken, damit der Launcher etwas zeigt.
  - Den v8-Test so ändern, dass er Ergebnisse verlangt.
  - Das Skript für den Probestart aus Versuch 8 bleibt empfohlen.

#### P2v9-N2 – Die Meldung zählt Zeichen, die Prüfung Bytes; U+0085 am Rand

- Datei:Zeile:
  - `ui/src/settings/texts.ts:136`, `ui/src/settings/messages.ts:27` und
    `crates/config/src/secret_ref.rs:71`: alle sagen „256 druckbare Zeichen“;
  - `ui/src/settings/secretRef.ts:29` gegen `crates/config/src/secret_ref.rs:118`.
- Beschreibung:
  - Ein Name aus 129 Umlauten (129 Zeichen, 258 Bytes) wird jetzt richtig abgelehnt. Die
    Meldung sagt aber „höchstens 256 druckbare Zeichen“, und das verwirrt. Versuch 8 hatte
    dafür „256 Bytes (Umlaute zählen doppelt)“ vorgeschlagen. Belegt durch
    `befund_ die Meldung zu einem zu langen Namen spricht von Bytes`.
  - Das Backend schneidet mit `str::trim` ab (Unicode White_Space, mit U+0085). Die Oberfläche
    nimmt `String.prototype.trim`, das U+0085 nicht kennt. `credman:scry/a` mit U+0085 am Ende
    gilt im Backend als `scry/a` (Rust-Test `backend_schneidet_u0085_am_rand_ab`), am Feld als
    Fehler. Das ist sehr selten und harmlos, weil die Oberfläche strenger ist. Belegt durch
    `befund_ U+0085 am Rand wird wie im Backend abgeschnitten`.
- Vorschlag:
  - Den Text auf Bytes umstellen, in Oberfläche und Backend.
  - In `secretRefProblem` zusätzlich `\u0085` am Rand abschneiden. Sonst den Fall als bewusst
    strenger dokumentieren.

#### P2v9-N3 – Quellen der Integrationen und Felder unter einer Quelle erscheinen roh

- Datei:Zeile: `ui/src/settings/where.ts:43-49` (`PROVIDERS` nur mit den vier lokalen),
  `where.ts:79-82` (Abstieg nur über `properties`).
- Beschreibung:
  - Die Kennung einer Integration ist `<typ>.<name>` (`common::provider_id`). Der Pfad
    `providers.proxmox.cluster.weight` wird deshalb „Quellen › proxmox › cluster › weight“. Die
    Seite „Quellen“ zeigt dieselbe Quelle als „Proxmox VE cluster“ (`p.info.name`).
  - `[providers]` ist im Schema eine Tabelle mit `additionalProperties: ProviderSettings`.
    `describePath` steigt dort nicht ab, und die Beschriftungen `ProviderSettings.*`
    (`labels.ts:53-58`) greifen nicht:
    - `providers.files.weight` wird „Quellen › Dateien (Everything) › weight“;
    - `enabled` heißt nur zufällig richtig („Aktiv“).

    Das war schon vor `d068804` so.
  - Belegt durch:
    - `befund_ eine Quelle einer Integration heißt im Pfad wie auf der Seite Quellen`,
    - `befund_ unter einer Quelle tragen die Felder ihre Beschriftung`.
- Vorschlag:
  - In `describePath` bei `additionalProperties` absteigen: einen Schlüssel überspringen, dann
    den Typ übernehmen.
  - Die Namen der Quellen aus `providers()` mitgeben, die das Fenster ohnehin lädt. Dabei
    `providers.<typ>.<name>` als eine Kennung lesen.

## Was für 8.5 fehlt

Nichts; der Nachtrag ist mit 8.9 bestanden. Empfohlen:

1. **P2v9-N1:** das `Handle` in `Engine::new`, oder ein sichtbarer Fehler ohne Laufzeit; den
   v8-Test auf Ergebnisse umstellen. Den Probestart als Skript nachholen, sobald es gestattet
   ist: Start, zweiter Start mit `--settings`, erste Suche.
2. **P2v9-N2, N3** beim nächsten Umbau des Einstellungsfensters; die `befund_`-Tests übernehmen.
3. P2v7-N1/N2 wie gehabt.

## Reviewer-Tests

- `review-tests/phase-2-attempt-9.rs`, gehört nach `app/tests/review_phase2_v9.rs`: 6 Tests,
  alle bestehen.
  - `die_suche_vom_hauptfaden_laeuft_auf_der_laufzeit_der_app`: Engine ohne Laufzeit gebaut,
    `set_runtime` mit einer Laufzeit wie der von Tauri, Aufruf ohne Kontext. Ergebnisse kommen,
    die Quelle läuft nicht auf dem aufrufenden Faden.
  - `eine_neue_suche_vom_hauptfaden_bricht_die_alte_ab`.
  - `in_einer_laufzeit_sucht_die_engine_in_dieser` (`try_current` zuerst).
  - `ohne_laufzeit_endet_der_empfaenger_sofort_ohne_update`: keine Panik, kein Update, keine
    Anfrage an die Quelle.
  - `der_test_aus_versuch_8_besteht_auch_ohne_ergebnis`: zeigt die Schwäche aus N1.
  - `backend_schneidet_u0085_am_rand_ab`: die Gegenseite zu N2, dazu die Grenze von 256 Bytes
    und der Text „printable characters“ im Backend.
- `review-tests/phase-2-attempt-9.test.ts`, gehört nach `ui/src/review/phase-2-attempt-9.test.ts`:
  10 Tests.
  - Es bestehen:
    - lokale Bereiche in beiden Sprachen mit Feld und Anführungszeichen;
    - „Eintrag n“ in beiden Sprachen;
    - ein tieferes `providers` ist kein Bereich;
    - Bytes und C1-Steuerzeichen an den Grenzen (2, 3 und 4 Bytes, Cc gegen Cf);
    - keine deutschen Texte mit „Credential Manager“ (alle Fehlertexte und Feldhilfen);
    - der Satz vom „Wert“.
  - 4 `befund_`-Tests schlagen erwartungsgemäß fehl: zwei für N3 (Quellen der Integrationen,
    Felder unter einer Quelle), zwei für N2 (Text in Bytes, U+0085 am Rand).
- Beide Dateien lagen nur zum Ausführen am Zielort und sind wieder entfernt.

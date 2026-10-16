# Review Phase 2 – Nachtrag (Versuch 11)

**Note: 8.8 / 10** — BESTANDEN (Schwelle 8.5)

Geprüfter Stand: Worktree `scry-ui`, Branch `ui-polish`, Commit `a4c98f7`. Der Commit sitzt auf
`ff808d6`, dem Merge von `main` (`0bcb426`) in `ui-polish`. Damit sind Versuch 9 und seine Zeile
in `docs/reviews/README.md` jetzt auch auf diesem Branch.

Gegenstand ist die Behebung der Befunde aus Versuch 10 (`git diff ff808d6 a4c98f7`). Dazu kommt
ein zweiter Blick auf die ganze UI-Politur (`git diff main...ui-polish`), gemessen an den
Vorgaben des Nutzers:

1. Ein Formular zeigt nur Felder, die zum Eintrag gehören und wirken.
2. Eine bekannte Menge ist eine Auswahl, kein Textfeld.
3. Was Scry selbst erfasst, wird nicht abgefragt.
4. Die Bedienelemente sehen einheitlich aus, ohne weiße Listen mit hellgrauem Text.
5. Die Darstellung ist dichter: Felder 28 px, Zeilen etwa 4 px, Gruppen 12 px, Beschriftung 200 px.

## Zusammenfassung

**Alle vier mittleren Befunde aus Versuch 10 sind behoben, und zwar am Backend, nicht nur in
der Oberfläche.**

- **M1 (Nur-Lesen-Modus):** Das Backend liefert jetzt je Quelle das Kennzeichen
  `ProviderInfo.changes`.
  - Bei den Integrationen kommt es aus `Kind.actions`.
  - Bei `system`, `windows` und `scry` steht `.changes(true)`.
  - Die Seite „Quellen“ zeigt den Modus genau dann, wenn das Kennzeichen gesetzt ist.
  - Ich habe alle 30 Dateien mit `Risk::` gegengelesen. Genau die zehn Quellen mit
    `Risk::Change` oder `Risk::Dangerous` tragen das Kennzeichen:
    - sieben Integrationen;
    - `switcher.rs`, `system.rs`, `builtin.rs`.
  - KI, Status, Dateien, Anwendungen, Obsidian, Vault und Forge haben nur `Risk::Safe`.
- **M2 (Audit-Aufbewahrung):** Die Regel ist gestrichen. `docs/settings.md` sagt jetzt, dass die
  Aufbewahrung immer gilt.
- **M3 (Statuscodes):**
  - Der Schema-Leser erkennt Listen ganzer Zahlen mit `minimum`/`maximum`.
  - `Field.svelte` speichert Zahlen und lehnt Werte außerhalb von 100–599 ab.
  - Die Grenzen sind dieselben, die das Backend prüft (Rust-Gegenprobe:
    - 99 und 600 lehnt das Backend mit Fehler ab, der Eintrag fehlt;
    - 100 und 599 lädt es).
- **M4 (Webanwendungen):**
  - Das Keyword eines Eintrags wird nie angeboten. Ist es gesetzt, steht es unter „ohne Wirkung“.
  - Hilfe, Schema und `docs/configuration.md` versprechen beim Symbol nur noch eine
    `https://`-Adresse.
  - Das Backend warnt jetzt in beiden Fällen (`service-keyword`, `service-icon-url`), auch bei
    `http://`.

**Die niedrigen Befunde sind fast alle erledigt:**

- Eine gewählte Einheit schreibt nichts, solange keine Zahl dasteht.
- Die Bereiche der Dauern stehen im Schema (`x-range`). Ein Rust-Test gleicht sie mit den
  Prüfungen des Ladens ab.
- Die Akzentfarbe von Windows kommt getrennt (`system_accent`).
- Die Prüfung einer Webanwendung und die Seite KI blenden aus, was nicht wirkt.
- Die Home-Assistant-Domänen zeigen ihre Voreinstellung.
- Vault kann sein Zertifikat abrufen und anheften.
- In Auswahlen steht die Voreinstellung nur einmal.

**Was bleibt, ist niedrig.**

- Eine ungültige Zahl vor einer gültigen geht still verloren (N1).
- Das Höchstalter der PBS-Sicherungen hat keinen Bereich im Schema (N2).
- Eine englische Warnung hat eine Lücke aus 22 Leerzeichen (N3).
- Ausgeschaltete Websuchen werden als Ersatzsuche angeboten (N4).
- Die Voreinstellungen eines Integrationstyps (Prüfintervall, Zeitlimit, Keyword) sind nicht zu
  sehen, obwohl das Backend sie kennt (N5).
- Kleinigkeiten (N6).

**Die Dichte und das Aussehen stimmen.** Felder und Auswahlen sind 28 px hoch, eine Feldzeile
hat 4 px Abstand, Gruppen 12 px, die Beschriftungsspalte 200 px (verschachtelt 176 px). Ich habe
die Seiten in Headless-Edge in Dunkel und Hell aufgenommen. Alle Listen sind deckend und gleich
gestaltet.

## Prüfläufe

Stand `a4c98f7`, Werkzeuge aus `%USERPROFILE%\.cargo\bin`,
`CARGO_TARGET_DIR=%TEMP%\scry-target-review-ui`:

| Prüfung | Ergebnis |
|---|---|
| `cargo fmt --all -- --check` | grün |
| `cargo clippy --workspace --all-targets -- -D warnings` | grün |
| `cargo test --workspace --no-fail-fast` | grün: 906 bestanden, 0 fehlgeschlagen, 12 ignoriert. Der bekannt wackelige `review_phase4_v2::a_connection_check_reports_problems_worst_first` (P4v3-N2) war diesmal grün. |
| `ui/`: `npm run check` | grün (4514 Dateien, 0 Fehler, 0 Warnungen) |
| `ui/`: `npm test` | grün: 35 Dateien, 281 Tests |
| Reviewer-Tests Oberfläche (Kopie `ui/src/review/phase-2-attempt-11.test.ts`) | 9 Tests. 5 Gegenproben bestehen, 4 `befund_` schlagen erwartungsgemäß fehl. `npm run check` mit der Kopie: 0 Fehler. |
| Reviewer-Tests Rust (Kopie `crates/core/tests/review_phase2_v11.rs`) | 4 Tests. 3 Gegenproben bestehen, 1 `befund_` schlägt erwartungsgemäß fehl. `rustfmt --check` und `clippy -p scry-core --tests -D warnings` grün. |
| Sichtprüfung | Headless-Edge mit eigenem temporärem Profil, nur `127.0.0.1:5174` (der laufende Vite-Server der Vorschau). Aufgenommen: Allgemein, Suche, Aktionen, Quellen, Lokale Quellen, Integrationen (aufgeklappt), KI und Vault in Dunkel; Integrationen und Darstellung in Hell. |

Die Kopien und das temporäre Edge-Profil (`%TEMP%\rv11-edge-profile`) sind wieder entfernt.
Die Aufnahmen liegen nur lokal in `%TEMP%\rv11-shots`, nicht im Repository.

## Nachprüfung früherer Befunde

| Befund | Status | Beleg |
|---|---|---|
| P2v10-M1 Nur-Lesen-Modus von `windows`/`scry` | **behoben** | `crates/core/src/provider.rs:34-36,94-99`, `crates/integrations/src/common.rs:68-69,90`, `switcher.rs:172`, `system.rs:891`, `builtin.rs:159`. Regel: `rules.ts:64`, `Providers.svelte:51`. Tests: Abgleich `Risk::Change/Dangerous` ↔ `.changes(true)` über `crates/local`, `ai`, `status`, `app` und `Kind.actions` ↔ `execute` über alle Integrationen (`rules.test.ts`). Meine Gegenproben: Serialisierung von `changes` (Rust), die Kennzeichen aller 18 Integrationsmodule gegen `Risk::` (TS). |
| P2v10-M2 Audit-Aufbewahrung | **behoben** | Regel gestrichen. Test in `rules.test.ts`. Die Doku nennt die Wirkung. |
| P2v10-M3 Statuscodes als Texte | **behoben** | `schema.ts:128-131`, `Field.svelte:136-161`. Tests: `SchemaForm.test.ts` „a list of whole numbers …“, übernommene Reviewer-Tests. Grenzen gegen das Backend geprüft (Rust-Gegenprobe). Rest: N1. |
| P2v10-M4 Keyword/Symbol der Webanwendungen | **behoben** | `rules.ts:57` (nie), `services.rs` (Konfig) mit zwei Warnungen samt Übersetzung (`messages.ts:73-74`). Hilfe, Schema, `configuration.md` und Beispiel angepasst. Rest: N3 (Text). |
| P2v10-N1 Einheit einer leeren Dauer | **weitgehend behoben** | Die Einheit ist Zustand (`Field.svelte:193-196`) und schreibt ohne Zahl nichts (Test). Der Bereich wird gezeigt und geprüft. Offen: Die Voreinstellung des Typs fehlt; das Feld sagt nur „Voreinstellung des Systems“ (→ N5). |
| P2v10-N2 Akzentfarbe | **behoben** | `appearance.rs:116-129` mit Test, `Settings.svelte:101,293,308`. |
| P2v10-N3 Prüfung einer Webanwendung | **behoben** | `rules.ts:73-77`. Die Regel für `ServiceConfig` antwortet vor der allgemeinen TLS-Regel. Tests übernommen. |
| P2v10-N4 bekannte Werte eingetippt | **teilweise** | Die HA-Domänen zeigen ihre Voreinstellung als gestrichelte Chips. Die erste Änderung geht von ihnen aus, „Standard“ stellt sie zurück. Vault hat „Zertifikat abrufen“ und „Diesem Zertifikat vertrauen“. Offen (Ausbau, wie in Versuch 10 bewertet): Mengen, die nur der Server kennt (Status-Entitäten, Datastores, Namespaces, Site, Entry Points, Besitzer, Statusseiten), und die Ordner eines Vaults. |
| P2v10-N5 KI-Abhängigkeiten | **behoben** | `rules.ts:81-92`, `Ai.svelte:72-88`. Test in `rules.test.ts`. In der Aufnahme geprüft. |
| P2v10-N6 Kleinigkeiten | **weitgehend behoben** | Behoben: die Hilfe zur Akzentfarbe, der Bereich der Dauern, „info“ nur einmal, `String.raw` und `web.g` in der Vorschau. Für Quellen wird `enabled` geprüft. Offen: Websuchen aus der Datei werden ohne Blick auf `enabled` angeboten (→ N4). |
| P2v9-N1 bis N3 | offen, nicht berührt | `engine.rs`, `where.ts` und `texts.ts:164` sind unverändert. `messages.ts:27` ist nicht berührt (`messages.ts` hat nur zwei neue Zeilen). |
| P2v7-N1 | offen, nicht berührt | – |

## Eigene Prüfung: Felder ohne Wirkung, feste Mengen, erkannte Werte

Ich habe für jede Definition im Schema gelesen, wie das Backend die Felder verwendet.

- **Zugriffsmodus:** stimmt jetzt für alle Quellen und Integrationen (siehe M1).
- **Prüfintervall und Zeitlimit:** Alle 18 Integrationsmodule rufen `poll_interval()` und den
  HTTP-Client mit dem Zeitlimit des Eintrags auf. Beide wirken also überall. Bei
  Webanwendungen wirken sie nur mit Prüfung; so zeigt es die Oberfläche auch.
- **Symbol einer Webanwendung:** Es wird nur als `https://` benutzt (`services.rs:78-81`). Das
  steht jetzt so in der Oberfläche und wird gewarnt.
- **Dauern:** Alle Dauern mit Bereichsprüfung tragen `x-range`, außer
  `PbsConfig.max_backup_age` (1h–30d, `infra.rs:74-78`; → N2).
- **Feste Mengen:** Sie sind alle Auswahlen:
  - Enums: Sprache, Farbschema, Hintergrund, Position, Vollbild, Nachfragen, Anmeldung, Modus,
    Standardprogramm;
  - Protokollstufe, Ersatzsuche, HA-Domänen.
  - Das Modell der KI-Programme bleibt zu Recht Freitext, denn Modellnamen gehören nicht in den
    Code.
- **Automatisch erkannte Werte:**
  - Erkannt und angezeigt werden Everything, die Programme von Claude Code und Codex sowie die
    Windows-Akzentfarbe.
  - Nicht angezeigt werden die Voreinstellungen eines Integrationstyps (`Kind.keyword`,
    `Kind.poll`, `Kind.timeout`). Das Backend kennt sie, das Feld zeigt aber nur „nicht gesetzt“
    bzw. „Voreinstellung des Systems“ (→ N5).

## Bewertung nach Kriterien

| Kriterium | Gewicht | Teilnote | Begründung |
|---|---|---|---|
| Korrektheit & Robustheit | 30 % | 8.8 | Alle Fälle aus Versuch 10, in denen die Regeln dem Backend widersprachen, sind behoben, und zwar mit einer Angabe des Backends statt einer Handliste. Die Zahlenliste speichert Zahlen in den Grenzen des Backends. Die Einheit erfindet nichts. Abzüge: Eine ungültige Eingabe vor einer gültigen geht ohne Hinweis verloren (N1). Ausgeschaltete Websuchen stehen als Ersatz zur Wahl (N4). Bei `max_backup_age` wird ein Wert außerhalb des Bereichs nicht markiert (N2). |
| Feature-Vollständigkeit | 20 % | 8.6 | Alle Wünsche des Nutzers sind umgesetzt: Felder nur mit Wirkung, Auswahlen, erkannte Werte, einheitliche deckende Optik, dichte Maße. Dazu kommen die Voreinstellung der Domänen und das Zertifikat bei Vault. Abzüge: Die Voreinstellungen der Typen fehlen in den Feldern (N5). Mengen, die nur der Server kennt, bleiben Freitext (Ausbau). |
| Sicherheit | 15 % | 8.9 | Ein wirksamer Nur-Lesen-Schutz erscheint nicht mehr als „ohne Wirkung“. Angeheftet wird nur ein Fingerabdruck, der für die aktuelle Adresse abgerufen wurde (`Vault.svelte:38-40`). Geheimnisse sind nicht berührt. |
| Testqualität & Abdeckung | 15 % | 8.8 | Gute Tests: Abgleich Backend ↔ Kennzeichen ↔ Regeln über alle Quellen, Rust-Test der Bereiche gegen die Prüfungen, Formular-Tests mit Bindung für Zahlenlisten, Einheiten, Bereiche und Domänen. Die Reviewer-Tests sind unverändert übernommen, nur die Namen und eine Stelle zur entfernten Funktion `sourceChangesSystems` sind angepasst. Abzüge: Der Bereichstest erfasst nur die Abschnitte oben und die gemeinsamen Felder, `max_backup_age` fällt durch (N2). Für Abrufen und Anheften auf der Vault-Seite gibt es keinen Komponententest (N6; meine Gegenprobe besteht). Der Abgleich der Quellen arbeitet mit regulären Ausdrücken über den Quelltext. |
| Codequalität & Architektur | 10 % | 8.6 | Das Kennzeichen gehört ins Backend und ist dort sauber eingeführt (`ProviderInfo::changes`, `Kind.actions`). `Facts` ersetzt `subject`. Die Regeln bleiben rein und testbar. Abzüge: Für Integrationsformulare bleibt `WITH_ACTIONS` in `rules.ts:17` eine zweite Liste neben `Kind.actions`, nur durch einen Test verbunden. Eine Lücke im englischen Text (N3). Ein toter Textschlüssel (N6). |
| Dokumentation | 10 % | 8.8 | Die Abschnitte „Fields“ in `docs/settings.md` und `services` in `docs/configuration.md` sowie der `CHANGELOG.md` sind vollständig und stimmen mit dem Code überein. Abzüge: Die Hilfe zum Zeitlimit der KI nennt den Bereich doppelt. Die deutsche Warnung verweist auf `[providers.services]` statt auf die Seite „Quellen“ (N6). |

**Rechnung:** 0.30 · 8.8 + 0.20 · 8.6 + 0.15 · 8.9 + 0.15 · 8.8 + 0.10 · 8.6 + 0.10 · 8.8
= 2.640 + 1.720 + 1.335 + 1.320 + 0.860 + 0.880 = **8.755 → 8.8**

## Neue Befunde

### Hoch

Keine.

### Mittel

Keine.

### Niedrig

#### P2v11-N1 – Eine ungültige Zahl vor einer gültigen geht still verloren

- Datei:Zeile: `ui/src/settings/Field.svelte:136-161` (`addItem` setzt `listError` bei jedem
  Erfolg auf `''`, `addToList` geht alle Teile durch).
- Beschreibung: Eingabe „abc 200“ und Enter. „abc“ setzt die Meldung, „200“ wird übernommen und
  löscht sie wieder, das Eingabefeld ist leer. „abc“ verschwindet ohne Hinweis. Bei „200 abc“
  bleibt die Meldung, aber die Eingabe „abc“ ist schon geleert.
- Beleg: `befund_ eine ungültige Zahl vor einer gültigen geht nicht still verloren`.
- Vorschlag: Fehler sammeln und erst am Ende setzen. Die abgelehnten Teile im Eingabefeld
  stehen lassen.

#### P2v11-N2 – `PbsConfig.max_backup_age` ohne `x-range`

- Datei:Zeile:
  - `crates/config/src/integrations/infra.rs:67` (kein `x-range`), Prüfung `infra.rs:74-78`;
  - `crates/config/src/lib.rs:149` (`assert_eq!(checked.len(), 9)` zählt nur Abschnitte oben
    und die gemeinsamen Felder).
- Beschreibung: Das Backend prüft 1h–30d. Das Schema nennt den Bereich nur in der
  Beschreibung. Die Oberfläche zeigt ihn deshalb nicht und markiert „10 min“ nicht. Der neue
  Rust-Test sieht das nicht, weil er die Felder der einzelnen Integrationstypen nicht durchläuft.
- Beleg: `befund_ das Höchstalter der PBS-Sicherungen nennt seinen Bereich im Schema (x-range)`.
- Vorschlag: `#[schemars(extend("x-range" = ["1h", "30d"]))]` setzen. Im Test alle Definitionen
  in `$defs` mit `x-range` durchlaufen, dann fällt ein künftiges Feld ohne Bereich auf.

#### P2v11-N3 – Lücke aus 22 Leerzeichen in der Warnung `service-keyword`

- Datei:Zeile: `crates/config/src/integrations/services.rs:66`.
- Beschreibung: Der Text lautet „…the source's keyword is set`␣×22`under [providers.services]…“.
  Das ist ein Zeilenumbruch, der ohne `\` in die Zeichenkette geraten ist. Die englische
  Oberfläche (`messages.ts:147`) und das Protokoll zeigen den Text unverändert. Derselbe
  Fehlertyp wurde schon in P2v8-N2 gemeldet.
- Beleg: `befund_die_warnung_zum_keyword_hat_keine_luecke` (Rust).

#### P2v11-N4 – Ausgeschaltete Websuchen werden als Ersatzsuche angeboten

- Datei:Zeile: `ui/src/settings/rules.ts:203-209`.
- Beschreibung:
  - Für Quellen prüft `keywords()` jetzt `p.enabled`. Danach fügt es aber die Websuchen aus
    `web.engines` der Datei hinzu, ohne auf ihren Zustand zu sehen.
  - Eine unter „Quellen“ ausgeschaltete Websuche (`web.ddg`) steht so wieder in der Liste. Als
    Ersatz tut sie nichts (`engine.rs:848` nimmt nur eingeschaltete Quellen).
  - Dasselbe gilt für eine Websuche, deren Keyword unter „Quellen“ überschrieben ist. Angeboten
    wird das Keyword aus der Datei, das keine Quelle mehr hat.
- Beleg: `befund_ eine ausgeschaltete Websuche wird nicht als Ersatzsuche angeboten`.
- Vorschlag: Aus `web.engines` nur Einträge nehmen, für die es noch keine Quelle gibt (neu und
  ungespeichert), z. B. über die Kennung `web.<keyword>`.

#### P2v11-N5 – Die Voreinstellungen eines Integrationstyps sind nicht zu sehen

- Datei:Zeile:
  - `ui/src/settings/Field.svelte:410-415` („Voreinstellung des Systems“);
  - `ui/src/settings/labels.ts:121-122` (die Hilfe sagt zusätzlich „leer: Voreinstellung des
    Typs“);
  - Keyword „nicht gesetzt“.
- Beschreibung:
  - `Kind.poll`, `Kind.timeout` und `Kind.keyword` sind im Backend feste, bekannte Werte, z. B.
    bei Uptime Kuma. Die Felder zeigen sie aber nicht.
  - Der Nutzer sieht nicht, was ohne Eingabe gilt. Das widerspricht Vorgabe 3 in milder Form:
    Der Wert ist bekannt, wird aber nicht angezeigt.
  - Das ist der Rest von P2v10-N1.
- Beleg: `befund_ die Voreinstellung eines Typs (Prüfintervall) ist zu sehen, nicht nur
  „Voreinstellung des Systems“`.
- Vorschlag: Die Werte der `Kind`s ins Schema schreiben (`x-kind-default` je Integrationstyp)
  oder über einen Befehl liefern und als Platzhalter zeigen. Die doppelte Hilfe kürzen.

#### P2v11-N6 – Kleinigkeiten

- `ui/src/settings/pages/Vault.svelte:24-40,69-85`:
  - Für Abrufen und Anheften gibt es keinen Test. Meine Gegenprobe zeigt, dass beides wirkt.
  - Bei der Startadresse `https://` (direkt nach „Vault verwenden“) steht der Knopf schon da
    und kann nur fehlschlagen.
- `ui/src/settings/texts.ts:57`: `list.default.mark` wird nirgends benutzt.
- `ui/src/settings/rules.ts:17-25`: `WITH_ACTIONS` ist neben `Kind.actions` eine zweite Liste.
  Ein Test hält beide gleich. Besser wäre eine Angabe im Schema (`x-actions`).
- `ui/src/settings/labels.ts:205`: Die Hilfe zum Zeitlimit der KI nennt „(10 s bis 60 min)“,
  daneben steht derselbe Bereich noch einmal.
- `ui/src/settings/messages.ts:73`: Die deutsche Warnung nennt `[providers.services]`. In der
  Oberfläche heißt die Stelle „Quellen“ → „Webanwendungen“.

## Was für 8.5 fehlt

Nichts, die Schwelle ist erreicht. Empfohlen vor dem Zusammenführen mit `main`:

1. N3 (Text) und N2 (`x-range`, Test auf alle Definitionen) sind kleine Änderungen.
2. Danach N1 und N4.
3. N5 als nächster Schritt zu „erkannte Werte werden angezeigt“.
4. Die `befund_`-Tests übernehmen.

## Reviewer-Tests

- `review-tests/phase-2-attempt-11.test.ts`, gehört nach
  `ui/src/review/phase-2-attempt-11.test.ts`. 9 Tests:
  - 5 Gegenproben bestehen:
    - die Kennzeichen aller Integrationsmodule gegen `Risk::`;
    - die Voreinstellung nur einmal in der Auswahl;
    - ein Wechsel der Einheit bei eigenem Wert markiert den Bereich;
    - Abrufen und Anheften auf der Vault-Seite;
    - die Regel des Modus folgt `Facts`.
  - 4 `befund_` schlagen erwartungsgemäß fehl: N1, N2, N4, N5.
- `review-tests/phase-2-attempt-11.rs`, gehört nach `crates/core/tests/review_phase2_v11.rs`.
  4 Tests:
  - 3 Gegenproben bestehen:
    - `changes` wird mitgeschickt;
    - Statuscodes am Rand des Bereichs;
    - ein `http://`-Symbol wird gemeldet.
  - 1 `befund_` schlägt erwartungsgemäß fehl: N3.
- Aufnahmen (nur lokal): `%TEMP%\rv11-shots\*.png`.
- Die Kopien lagen nur zum Ausführen am Zielort und sind wieder entfernt.

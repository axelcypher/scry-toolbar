# Review Phase 2 – Nachtrag (Versuch 10)

**Note: 8.3 / 10** — NICHT BESTANDEN (Schwelle 8.5)

Geprüfter Stand: Worktree `scry-ui`, Branch `ui-polish`, Commit `36714ea`. Der Commit sitzt auf
`21186dd`, nicht auf `main` (`0bcb426`). Der Bericht zu Versuch 9 und seine Zeile in
`docs/reviews/README.md` fehlen deshalb in diesem Branch; beim Zusammenführen gibt es in der
README einen Konflikt.

Gegenstand ist die Politur des Einstellungsfensters:

- **Regeln:** `ui/src/settings/rules.ts` (welche Felder ein Formular zeigt, in welcher Gruppe,
  Auswahlen, gefundene Werte) und `context.ts`.
- **Felder:** `SchemaForm.svelte` (Gruppen „Erweitert“ und „Gesetzt, aber ohne Wirkung“),
  `Field.svelte` (Auswahl mit „Anderer Wert …“, Listen mit Auswahl, Dauer als Zahl und Einheit,
  Akzentfarbe, gefundene Werte), `duration.ts`.
- **Seiten:** Integrationen (eine Liste „Integration hinzufügen“), KI (gefundene Programme),
  Quellen (`subject`).
- **Aussehen:** deckende `--field*`-Tokens, Pfeil, eine Höhe (`styles/base.css`,
  `settings/settings.css`).
- **Schema:** `schemars` mit `preserve_order`, Schema neu erzeugt.
- **Tests:** `rules.test.ts`, `SchemaForm.test.ts`, `testing/FormHarness.svelte`, angepasste
  Reviewer-Tests. Dazu die Vorschau `ui/preview/`.

Maßstab sind die Vorgaben des Nutzers:

1. Ein Formular zeigt nur Felder, die zum Eintrag gehören und wirken.
2. Eine bekannte Menge ist eine Auswahl, kein Textfeld.
3. Was Scry selbst erfasst, wird nicht abgefragt.
4. Die Bedienelemente sehen einheitlich aus. Weiße Listen mit hellgrauem Text darf es nicht mehr
   geben.

## Zusammenfassung

**Das Aussehen ist gelöst.** Ich habe die Seiten in Headless-Edge aufgenommen, in Dunkel und Hell.

- Alle Auswahlfelder, Eingaben und Einheiten-Listen sind deckend und 32 px hoch. Sie haben einen
  Pfeil und denselben Rahmen.
- Gemessene Werte (`getComputedStyle`):
  - Dunkel: `select` und `option` haben `rgb(38, 38, 43)` auf `rgb(242, 242, 245)`,
    `color-scheme: dark`.
  - Hell: `rgb(255, 255, 255)` auf `rgb(24, 24, 27)`, `color-scheme: light`.
- Kein Feld trägt mehr `.field-invalid`. Der rote Hintergrund an Schaltern und Auswahlen ist
  weg.
- Die geöffnete Liste lässt sich headless nicht aufnehmen. Ich beurteile sie nach den berechneten
  Stilen der `option`-Elemente und nach `color-scheme`; beides passt.

**Die Fälle, die der Nutzer genannt hat, sind gelöst:**

- Vault bietet sich nicht als Quelle des eigenen Tokens an.
- Token und AppRole schließen sich aus. Ein übrig gebliebenes Token steht unter „Gesetzt, aber
  ohne Wirkung“ und lässt sich entfernen.
- TLS erscheint nur bei `https://`.
- Den Zugriffsmodus haben nur Integrationen mit Aktionen. Die Liste der sieben Integrationen
  stimmt: genau diese Module haben `execute`. Ein Test prüft das gegen den Quelltext.
- Protokollstufe, Ersatzsuche und Home-Assistant-Domänen sind Auswahlen.
- Dauern bestehen aus Zahl und Einheit. Das Backend versteht alle fünf Einheiten, auch `min`.
- Everything, Claude Code, Codex und die Windows-Akzentfarbe werden angezeigt, nicht abgefragt.
- Die Ersatzsuche bietet die Keywords aller laufenden Quellen an. Das ist richtig, denn
  `engine.rs:843-851` sucht die Quelle mit diesem Keyword, nicht nur Websuchen.

**Die Regeln stimmen aber an vier Stellen nicht mit dem Backend überein.** Das ist genau der Fehler,
den der Nutzer ausgeschlossen haben wollte.

- Zwei Felder **wirken**, die Oberfläche nennt sie aber „ohne Wirkung“ und bietet „Entfernen“ an:
  - der Nur-Lesen-Modus der Quellen `windows` und `scry` (M1);
  - die Aufbewahrung des Audit-Logs bei ausgeschaltetem Log (M2).
- Ein Feld lässt sich nicht benutzen: Die erwarteten Statuscodes landen als Texte in der Datei,
  das Backend lehnt den Eintrag ab (M3).
- Zwei Felder der Webanwendungen tun nicht, was ihre Hilfe sagt: das Keyword des Eintrags und der
  Symbolname (M4).

M3 und M4 waren schon vor `36714ea` da. Sie gehören aber zu der Prüfung „jedes Feld wirkt“, die
dieser Commit verspricht (`docs/settings.md`, „A form shows only the fields that have an effect“).

## Prüfläufe

Stand `36714ea`, Werkzeuge aus `%USERPROFILE%\.cargo\bin`,
`CARGO_TARGET_DIR=%TEMP%\scry-target-review-ui`:

| Prüfung | Ergebnis |
|---|---|
| `cargo fmt --all -- --check` | grün |
| `cargo clippy --workspace --all-targets -- -D warnings` | grün |
| `cargo test --workspace --no-fail-fast` | 900 bestanden, 1 fehlgeschlagen, 12 ignoriert. Fehlgeschlagen ist `review_phase4_v2::a_connection_check_reports_problems_worst_first`: Zeitlimit unter Last (bekannt, P4v3-N2). Allein wiederholt ist er grün. Damit 901 grün. |
| `ui/`: `npm run check` | grün (4513 Dateien, 0 Fehler, 0 Warnungen) |
| `ui/`: `npm test` | grün: 34 Dateien, 261 Tests |
| Reviewer-Tests Oberfläche (Kopie `ui/src/review/phase-2-attempt-10.test.ts`) | 12 Tests. 5 bestehen, 7 `befund_` schlagen erwartungsgemäß fehl. `npm run check` mit der Kopie: 0 Fehler. |
| Reviewer-Tests Rust (Kopie `crates/config/tests/review_phase2_v10.rs`) | 3 Tests, alle grün. `clippy -p scry-config --tests -D warnings` und `rustfmt --check` grün. |
| Sichtprüfung | Headless-Edge mit eigenem temporärem Profil, nur `127.0.0.1:5175` (eigener Vite-Server der Vorschau). Aufgenommen: alle 13 Seiten dunkel, dazu Allgemein, Suche, Vault und Integrationen (aufgeklappt) hell. Die berechneten Stile habe ich über eine temporäre Seite in `ui/preview/` gelesen (`--dump-dom`). |

Die Kopien, die temporäre Seite und die Profile sind wieder entfernt.

## Prüfung der Seiten

Legende:

- **wirkt:** Feld gehört zum Eintrag und hat eine Wirkung.
- **Auswahl/frei:** eine bekannte Menge ist eine Auswahl / das Feld ist Freitext.
- **erkannt:** ein Wert, den Scry selbst findet.
- **Optik:** Auffälligkeiten in den Aufnahmen.

| Seite | Felder (gezeigt) | Befund |
|---|---|---|
| Allgemein | Sprache, Tastenkürzel (Aufnahme), Mit Windows starten, Bei Fokusverlust ausblenden, Monitor, Bei Vollbild-Anwendungen, Protokollstufe | Alle wirken. Die Protokollstufe ist eine Auswahl, „Standard (info)“ und „info“ stehen beide in der Liste (Kleinigkeit). Optik einheitlich. |
| Darstellung | Farbschema, Akzentfarbe, Hintergrund, Breite, Sichtbare Ergebnisse, Schriftgröße, Animationen, Statuszeile, Vorschau | Alle wirken. Die Akzentfarbe wird gezeigt, nicht abgefragt. Ist aber eine eigene Farbe gespeichert und klickt man „Windows-Akzentfarbe“, zeigt das Feld die eigene Farbe als Windows-Farbe (N2). Die Hilfe sagt noch „Leer: …“, obwohl es kein Textfeld mehr gibt (N6). |
| Suche | Zeitlimit pro Quelle, Verzögerung für entfernte Systeme, Maximale Ergebnisse, Häufig Genutztes bevorzugen, Halbwertszeit (nur mit Bevorzugen), Ersatzsuche | Die Ersatzsuche ist eine Auswahl aus Keywords mit „Aus“, wie gefordert. Sie zeigt auch Keywords ausgeschalteter Quellen, die als Ersatz nichts tun (N6). Die Halbwertszeit bestimmt auch ohne Bevorzugen, wie lange Nutzungen gespeichert bleiben (`history.rs:279`). Das ist intern und vertretbar. Die Dauern zeigen den Bereich nicht (100 ms–30 s), die Zahlenfelder schon (N6). Zur Einheit siehe N1. |
| Aktionen | Nachfragen bei, Audit-Log, Aufbewahrung (nur mit Audit-Log) | Die Aufbewahrung wirkt auch bei ausgeschaltetem Log, siehe **M2**. |
| Quellen | je Quelle: Aktiv, Keyword, Ohne Keyword suchen, Gewicht, Max. Ergebnisse, Zugriffsmodus (nur bei `system` und Integrationen mit Aktionen) | Der Modus fehlt bei `windows` (Fenster schließen) und `scry` (Verlauf löschen, Beenden), obwohl er dort wirkt, siehe **M1**. Die übrigen Felder wirken. |
| Lokale Quellen | Websuche: Keyword, Name, Adresse, Auch ohne Keyword. Everything: Everything.exe (gefunden), Instanz, Ausgeschlossene Ordner, Textvorschau. Anwendungen: Weitere Ordner, Ausblenden. Obsidian: Vaults automatisch finden, Weitere Vaults (Pfad, Name), Volltextsuche, Ausgeschlossene Ordner | Alle wirken. Everything wird als „Automatisch erkannt“ gezeigt. Die Ordner innerhalb eines Vaults sind Freitext, wären aber aus dem Vault bekannt (N4, Ausbau). |
| Integrationen (alle Typen) | Name, Aktiv, Adresse, eigene Felder. Unter „Erweitert“: Keyword, Modus (nur mit Aktionen), Prüfintervall, Zeitlimit, TLS (nur bei `https://`). Dazu Verbindung prüfen und Zertifikat abrufen. | Eine Liste zum Hinzufügen, Abschnitte nur für benutzte Typen: gut. Prüfintervall und Zeitlimit ohne Wert zeigen „nicht gesetzt“ statt der Voreinstellung des Typs. Die Einheit lässt sich dort nicht vorwählen (N1). |
| – Webanwendungen | Beschreibung, Suchbegriffe, Tags, Symbol, Prüfung (Aktiv, Pfad, Erwartete Statuscodes); Erweitert: Keyword, TLS | Das **Keyword** wirkt nicht, und der **Symbolname** wird ignoriert (**M4**). Die **Statuscodes** gehen als Texte in die Datei und werden abgelehnt (**M3**). Pfad, Statuscodes und TLS bleiben sichtbar, wenn die Prüfung aus ist (N3). |
| – Home Assistant | Token, Domänen (Auswahl), Status-Entitäten | Die Domänen sind eine Auswahl. Leer gelten zwölf Standarddomänen; das Feld zeigt sie nicht, und die erste gewählte Domäne ersetzt alle (N4). Die Status-Entitäten sind Freitext, obwohl Scry die Entitäten kennt (N4). |
| – PBS, Kubernetes, UniFi, Traefik, Gitea/GitHub, Uptime Kuma | Datastores, Namespaces, Site, Entry Points, Besitzer, Statusseiten | Alle Freitext. Die Mengen kennt der Server, nicht Scry ab Werk. Nach einer Verbindungsprüfung wären sie abfragbar (N4, Ausbau, kein Muss). |
| KI | KI-Werkzeuge anbieten, Standardprogramm, Zeitlimit pro Antwort, Arbeitsordner, Sitzungen behalten. Je Programm: Anbieten, Programm (gefunden), Modell. Codex darf Dateien lesen (nur mit Codex an) | Die Programme werden gefunden und angezeigt. Das Modell bleibt Freitext; das ist richtig, denn eine Liste von Modellnamen gehört nach den Regeln nicht in den Code. Bei „KI-Werkzeuge anbieten“ aus bleiben alle übrigen Felder sichtbar, ebenso der Warnsatz zu Codex bei Codex aus (N5). |
| Zugangsdaten | Liste, Ersetzen, Löschen, Neuer Eintrag | Unverändert, wirkt. |
| Vault | Vault verwenden, Adresse, Anmeldung, Token oder Role ID/Secret ID/AppRole-Mount. Erweitert: Namespace, Zwischenspeicher, Zeitlimit, TLS (nur `https://`). Verbindung prüfen | Der Zugang über Vault selbst ist ausgeschlossen. Den Fingerabdruck muss man hier eintippen, während die Integrationen „Zertifikat abrufen“ und „Anheften“ haben (N4). |
| Diagnose, Audit-Log, Über Scry | nur Anzeigen und Knöpfe | Unverändert, Optik einheitlich. |

## Nachprüfung früherer Befunde

Versuch 9 liegt nur auf `main`. `36714ea` ändert keine der betroffenen Stellen
(`engine.rs`, `where.ts`, `secretRef.ts`, `diff.ts`).

| Befund | Status |
|---|---|
| P2v9-N1 Suche ohne Laufzeit still | offen, nicht berührt |
| P2v9-N2 Meldung „Zeichen“ statt Bytes, U+0085 | offen (`texts.ts:164`, `messages.ts:27` unverändert) |
| P2v9-N3 Quellen der Integrationen im Pfad roh | offen, nicht berührt |
| P2v7-N1 leerer Text in neuem Abschnitt | offen, nicht berührt |
| P2v7-N2 Knopf „Ausschalten“ ohne Test, Doku | **erledigt durch Wegfall.** Die Ersatzsuche ist jetzt eine Auswahl mit „Aus“, der Knopf erscheint dort nicht mehr (`Field.svelte:405` schließt Felder mit Auswahl aus). Ein anderes Feld mit `x-empty-disables` gibt es im Schema nicht. |

## Bewertung nach Kriterien

| Kriterium | Gewicht | Teilnote | Begründung |
|---|---|---|---|
| Korrektheit & Robustheit | 30 % | 7.8 | Vault, TLS, Auswahlen, gefundene Werte und das Aussehen sind richtig, der rote Hintergrund ist weg. Abzüge: Zwei wirksame Felder heißen „ohne Wirkung“ und lassen sich entfernen (M1, M2). Ein Feld führt zu einem abgelehnten Eintrag (M3). Ein Wechsel der Einheit bei leerem Feld erfindet einen Wert außerhalb des Bereichs (N1). Die Akzentfarbe ist falsch benannt (N2). |
| Feature-Vollständigkeit | 20 % | 8.3 | Was der Nutzer aufgezählt hat, ist da. Abzüge: Zwei Felder der Webanwendungen haben die beschriebene Wirkung nicht (M4). Die Voreinstellungen der Domänen und Typen sind nicht sichtbar. Für Vault gibt es kein Abrufen des Zertifikats. Vom Server bekannte Mengen sind Freitext (N4). |
| Sicherheit | 15 % | 8.6 | Der Zugang zu Vault über Vault ist ausgeschlossen, Geheimnisse sind nicht berührt. Abzug: Bei `windows` und `scry` erscheint ein gesetzter Nur-Lesen-Schutz als wirkungslos und lässt sich mit einem Klick entfernen (M1). |
| Testqualität & Abdeckung | 15 % | 8.4 | Gute neue Tests: Regeln, Formular mit echter Bindung, Abgleich der Integrationen mit `execute` im Quelltext, angepasste alte Tests mit Vermerk. Abzüge: Der Abgleich durchsucht nur `crates/integrations` und übersieht `switcher.rs` und `builtin.rs` (M1). Kein Test für Listen aus Zahlen (M3) und keiner für die Einheit bei leerem Feld (N1). |
| Codequalität & Architektur | 10 % | 8.6 | Die Regeln liegen an einer Stelle, rein und testbar. Abzüge: Das Wissen über Aktionen steht als zwei Handlisten in der Oberfläche (`WITH_ACTIONS`, `KEYS_WITH_ACTIONS`); das Backend weiß es aus `Risk`. Bei TLS antwortet die allgemeine Regel vor der für Webanwendungen (`rules.ts:74` vor `81-83`). |
| Dokumentation | 10 % | 8.6 | Der neue Abschnitt „Fields“ in `docs/settings.md` ist klar, der `CHANGELOG.md` vollständig, die Vorschau steht im README. Abzüge: Die Liste der Systeme mit Zugriffsmodus ist unvollständig (M1). Die Hilfe zur Akzentfarbe sagt „Leer“ (N6). |

**Rechnung:** 0.30 · 7.8 + 0.20 · 8.3 + 0.15 · 8.6 + 0.15 · 8.4 + 0.10 · 8.6 + 0.10 · 8.6
= 2.340 + 1.660 + 1.290 + 1.260 + 0.860 + 0.860 = **8.270 → 8.3**

## Neue Befunde

### Hoch

Keine.

### Mittel

#### P2v10-M1 – Der Nur-Lesen-Modus von `windows` und `scry` heißt „ohne Wirkung“

- Datei:Zeile:
  - `ui/src/settings/rules.ts:26-35` (`sourceChangesSystems` kennt nur `system` und die
    Integrationen);
  - `ui/src/settings/rules.test.ts:87-101` (Abgleich nur mit `crates/integrations/src`);
  - `docs/settings.md` (Abschnitt „Fields“, Liste der Systeme).
- Beschreibung:
  - Die Quelle `windows` hat `window.close` mit `Risk::Change` (`crates/local/src/switcher.rs:131`).
  - `scry` hat „Verlauf löschen“ und „Beenden“ mit `Risk::Change` (`app/src/builtin.rs:137,150`).
  - Im Nur-Lesen-Modus blendet die Engine jede Aktion außer `Risk::Safe` aus und lehnt sie ab
    (`crates/core/src/engine.rs:439-447,1124-1130`). Der Modus wirkt also.
  - Die Seite „Quellen“ zeigt ihn dort nicht. Ein gesetztes `mode = "read-only"` steht unter
    „Gesetzt, aber ohne Wirkung“ mit „Entfernen“. Ein Klick hebt den Schutz auf.
- Beleg: `befund_ Fensterwechsler und Scry-Befehle haben ändernde Aktionen: ihr Nur-Lesen-Modus wirkt`.
- Vorschlag:
  - Die Handliste ersetzen: Das Backend liefert je Quelle in `ProviderSummary`, ob sie Aktionen
    mit `Risk` ungleich `Safe` hat. Dann kennt die Oberfläche auch künftige Quellen.
  - Bis dahin `windows` und `scry` aufnehmen und den Abgleich im Test auf `crates/local/src` und
    `app/src` ausdehnen.

#### P2v10-M2 – Die Aufbewahrung des Audit-Logs wirkt auch bei ausgeschaltetem Log

- Datei:Zeile: `ui/src/settings/rules.ts:75-76`; dagegen `crates/core/src/engine.rs:680-688`
  und `crates/core/src/history.rs:276-291`.
- Beschreibung:
  - `Engine::maintain` kürzt die Tabelle `audit` nach `audit_retention`, ohne auf `audit_log` zu
    sehen. Ausgeschaltet entstehen keine neuen Einträge. Die alten bleiben aber so lange, wie die
    Aufbewahrung sagt, und die Seite „Audit-Log“ zeigt sie weiter.
  - Die Oberfläche blendet das Feld aus und bietet „Entfernen“ an. Wer 3650 d eingestellt hat,
    das Log ausschaltet und entfernt, verliert beim nächsten Lauf alle Einträge, die älter als
    90 d sind.
- Beleg: `befund_ die Aufbewahrung des Audit-Logs wirkt auch bei ausgeschaltetem Log`.
- Vorschlag: Die Regel streichen, denn das Feld wirkt immer. Oder das Backend so ändern, wie die
  Regel annimmt, und das dokumentieren.

#### P2v10-M3 – Erwartete Statuscodes gehen als Texte in die Datei

- Datei:Zeile:
  - `ui/src/settings/schema.ts:117-124` (eine Liste kennt den Typ ihrer Einträge nicht);
  - `ui/src/settings/Field.svelte:127-135` (`addToList` legt Texte ab).
- Beschreibung:
  - `HealthCheck.expect_status` ist `Vec<u16>`. Eingabe „200“ und Enter ergibt
    `expect_status = ["200"]`.
  - Das Backend lehnt den ganzen Eintrag ab. Die Webanwendung fehlt dann, mit einem Fehler
    (Rust-Gegenprobe). Das Feld lässt sich so nicht benutzen.
  - Das war schon vor `36714ea` so. Es fällt aber unter die Zusage „jedes gezeigte Feld wirkt“.
- Beleg:
  - `befund_ erwartete Statuscodes werden als Zahlen gespeichert` (Oberfläche);
  - `statuscodes_als_texte_lehnt_das_backend_ab` (Rust, besteht).
- Vorschlag:
  - In `kindOf` den Typ der Einträge mitgeben (`items.type`).
  - In `addToList` Zahlen umwandeln und Unzulässiges ablehnen (100–599), oder hier eine Auswahl
    der üblichen Codes anbieten.

#### P2v10-M4 – Webanwendungen: Keyword und Symbolname wirken nicht

- Datei:Zeile:
  - `ui/src/settings/rules.ts:88-91` (Keyword unter „Erweitert“);
  - `ui/src/settings/labels.ts:106-107`;
  - `crates/integrations/src/services.rs:76-79,115-121`.
- Beschreibung:
  - Alle Webanwendungen bilden eine einzige Quelle `services` mit dem festen Keyword `web`. Das
    Keyword eines Eintrags („Begrenzt eine Suche auf diesen Eintrag“) liest niemand. Das Keyword
    der Quelle setzt man unter „Quellen“.
  - Das Symbol wird nur als `https://`-Adresse benutzt. Ein Name aus Simple Icons oder Dashboard
    Icons („immich“), wie Hilfe und Schema versprechen, ergibt das Standardsymbol.
  - Beides lädt das Backend ohne Warnung (Rust-Gegenproben).
- Beleg:
  - `befund_ das Keyword eines Eintrags der Webanwendungen wird nicht angeboten (es wirkt nicht)`;
  - `das_keyword_einer_webanwendung_wird_still_angenommen`, `ein_symbolname_wird_still_angenommen`.
- Vorschlag:
  - `keyword` für `ServiceConfig` nie zeigen und ein gesetztes unter „ohne Wirkung“ führen. Oder
    es wirken lassen.
  - Für das Symbol entweder Namen auflösen oder Hilfe und Schema auf „Bild-Adresse (https)“
    kürzen.

### Niedrig

#### P2v10-N1 – Die Einheit einer leeren Dauer

- Datei:Zeile: `ui/src/settings/Field.svelte:331-357`.
- Beschreibung:
  - Ein Feld mit Voreinstellung, ohne eigenen Wert: Wählt man eine andere Einheit, schreibt das
    Feld die Zahl der Voreinstellung mit der neuen Einheit. Aus „1500 ms“ und „Sekunden“ wird
    `timeout = "1500s"`, also 25 min, weit außerhalb von 100 ms–30 s. Der Nutzer hat keine Zahl
    eingegeben.
  - Ein Feld ohne Voreinstellung (Prüfintervall, Zeitlimit der Integrationen): Die Wahl einer
    Einheit tut nichts, die Liste springt nach der ersten Eingabe auf „Sekunden“ zurück. Die
    Voreinstellung des Typs ist nicht zu sehen, nur „nicht gesetzt“.
- Beleg: `befund_ eine andere Einheit bei leerem Feld erfindet keinen Wert`.
- Vorschlag: Die gewählte Einheit als Zustand halten und erst mit einer Zahl schreiben. Beim
  Wechsel umrechnen, wenn die Zahl ganz bleibt. Die Voreinstellungen der Typen als Platzhalter
  mitliefern.

#### P2v10-N2 – „Windows-Akzentfarbe“ zeigt eine eigene Farbe

- Datei:Zeile: `ui/src/settings/Settings.svelte:101,106,293,308`;
  `ui/src/settings/Field.svelte:237-246`.
- Beschreibung: `systemAccent` ist `ui.accent`, die *angewandte* Farbe. Ist in der Datei eine
  eigene Farbe gespeichert, ist das diese, nicht die von Windows (`app/src/appearance.rs:114-117`).
  Klickt man dann „Windows-Akzentfarbe“, zeigt das Feld bis zum Speichern die eigene Farbe als
  Windows-Farbe.
- Vorschlag: Die Windows-Farbe getrennt liefern, etwa als `system_accent` in `UiState`.

#### P2v10-N3 – Regeln der Prüfung einer Webanwendung

- Datei:Zeile: `ui/src/settings/rules.ts:74` (antwortet vor `81-83`); keine Regel für
  `HealthCheck`.
- Beschreibung: Ist die Prüfung aus, bleiben TLS (bei `https://`), Pfad und erwartete
  Statuscodes sichtbar. Ohne Prüfung stellt Scry an die Webanwendung keine Anfrage, die Felder
  wirken also nicht. `docs/settings.md` verspricht das Gegenteil.
- Beleg: `befund_ Pfad und Statuscodes der Prüfung erscheinen nur, solange die Prüfung läuft`,
  `befund_ TLS einer Webanwendung erscheint nur, solange ihre Prüfung läuft`.

#### P2v10-N4 – Bekannte Werte, die noch eingetippt werden

- Datei:Zeile: `ui/src/settings/rules.ts:191-209`; `ui/src/settings/pages/Vault.svelte`.
- Beschreibung:
  - Home-Assistant-Domänen: Leer gelten zwölf Standarddomänen (`homeassistant.rs:55-68`). Das
    Feld zeigt sie nicht. Die erste gewählte Domäne ersetzt alle, ohne Hinweis.
  - Status-Entitäten (Home Assistant), Datastores (PBS), Namespaces (Kubernetes), Site (UniFi),
    Entry Points (Traefik), Besitzer (Gitea, GitHub), Statusseiten (Uptime Kuma) und Ordner in
    einem Vault: Die Mengen kennt der Server oder der Vault. Nach einer Verbindungsprüfung wären
    sie als Auswahl möglich.
  - Vault: Den Fingerabdruck tippt man ein, die Integrationen haben „Zertifikat abrufen“ und
    „Anheften“.
- Vorschlag: Die Domänen leer als „Standard (light, switch, …)“ zeigen und die erste Wahl die
  Standardliste übernehmen lassen. Den Zertifikatsabruf auch für Vault anbieten. Den Rest als
  Ausbau.

#### P2v10-N5 – Abhängigkeiten auf der Seite KI

- Datei:Zeile: `ui/src/settings/rules.ts:80`; `ui/src/settings/pages/Ai.svelte:69-87`.
- Beschreibung:
  - Mit „KI-Werkzeuge anbieten“ aus wirken Standardprogramm, Zeitlimit, Arbeitsordner, Sitzungen
    und beide Programmteile nicht, sie bleiben aber sichtbar.
  - Der Warnsatz zu Codex (`ai.codex.files`) steht auch bei Codex aus, obwohl das Feld dann
    verborgen ist.
  - Das Standardprogramm wirkt nur, wenn beide Programme an sind.

#### P2v10-N6 – Kleinigkeiten

- `ui/src/settings/labels.ts:22`: Die Hilfe zur Akzentfarbe sagt „Leer: die Akzentfarbe von
  Windows.“, es gibt aber kein Textfeld mehr.
- `ui/src/settings/rules.ts:176-189`: Die Ersatzsuche bietet auch Keywords ausgeschalteter
  Quellen an (`p.enabled` wird nicht geprüft). Als Ersatz tun sie nichts (`engine.rs:848`).
- Dauern zeigen ihren Bereich nicht, Zahlenfelder schon („10–500“).
- Die Protokollstufe nennt „info“ zweimal: „Standard (info)“ und „info“.
- `ui/preview/settings-preview.ts`:
  - `config_file` und die anderen Pfade sind keine `String.raw`, die Vorschau zeigt
    `C:UsersmeAppData…`;
  - die Websuche heißt dort `web:g` statt `web.g` wie im Backend.

## Was für 8.5 fehlt

1. **M1:** den Zugriffsmodus an die tatsächlichen Aktionen binden, am besten über eine Angabe
   des Backends je Quelle. Mindestens `windows` und `scry` aufnehmen, den Abgleichtest auf alle
   Quellen ausdehnen, `docs/settings.md` anpassen.
2. **M2:** die Regel zur Aufbewahrung streichen, oder Backend und Regel angleichen.
3. **M3:** Listen aus Zahlen als Zahlen speichern, mit Test.
4. **M4:** das Keyword der Webanwendungen nicht anbieten, den Symbolnamen auflösen oder nicht
   versprechen.
5. N1 (Einheit bei leerem Feld) gehört dazu, weil es Werte erfindet. N2 bis N6 können folgen.
6. Die `befund_`-Tests übernehmen. Danach einen neuen Nachtrags-Review.

## Reviewer-Tests

- `review-tests/phase-2-attempt-10.test.ts`, gehört nach
  `ui/src/review/phase-2-attempt-10.test.ts`. 12 Tests:
  - Es bestehen 5 Gegenproben:
    - Vault ohne Quelle `vault`;
    - kein `.field-invalid` auf Allgemein, Suche, Aktionen, Darstellung;
    - alle Einheiten gegen `duration.rs`;
    - deckende `--field`-Tokens in beiden Schemata, `select option` mit `--field-solid`;
    - kein Modus bei Uptime Kuma.
  - 7 `befund_`-Tests schlagen erwartungsgemäß fehl: M1, M2, M4, M3, N1 und zwei für N3.
- `review-tests/phase-2-attempt-10.rs`, gehört nach `crates/config/tests/review_phase2_v10.rs`.
  3 Tests, alle bestehen:
  - Statuscodes als Texte abgelehnt, als Zahlen geladen (M3);
  - Keyword einer Webanwendung und Symbolname still angenommen (M4).
- Aufnahmen (nur lokal, nicht im Repository): `rv10\*.png` im Scratchpad der Sitzung.
- Die Kopien lagen nur zum Ausführen am Zielort und sind wieder entfernt.

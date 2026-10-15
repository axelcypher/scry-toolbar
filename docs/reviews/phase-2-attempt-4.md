# Review Phase 2 – Nachtrag (Versuch 4)

**Note: 8.9 / 10** — BESTANDEN (Schwelle 8.5)

Geprüfter Stand: Branch `phase-3`, Commit `ebd9475`. Gegenstand ist die Nacharbeit `a8fa257`
(„Phase 2 follow-up: empty fallback switches it off, held Tab, saves without effect“) zu den
offenen Befunden aus Versuch 3 (Commit `b7503d6`, Note 8.8, Bericht
[phase-2-attempt-3.md](phase-2-attempt-3.md)). Dazu habe ich geprüft, ob die späteren
Phase-3-Commits `b791db2` und `ebd9475` Verhalten von Phase 2 im Einstellungsfenster
beschädigen (`Field.svelte`, `ObjectList.svelte`, `Settings.svelte`, `schema.ts`, `diff.ts`).
Phase-3-Funktionen selbst bewertet dieser Bericht nicht.

## Zusammenfassung

Die drei Befunde mit Handlungsbedarf sind behoben. P2v3-N3 ist so weit erledigt, wie es zugesagt
war:

- **P2v3-M1 (Ersatzsuche):** Das Schema markiert `search.fallback` mit `x-empty-disables`
  (`model.rs:236`, `scry.schema.json:465`). `schema.ts:148` liest die Marke, `Field.svelte:37-40`
  macht aus einem geleerten Feld dann `''` statt `null`, und `diff.ts:62-64` schickt `''` als
  Wert. Nur `null`/`undefined` entfernt einen Schlüssel. Ein leerer Text, wo vorher nichts stand,
  ist keine Änderung. Der Platzhalter sagt „leer: aus“. Die Lösung ist allgemein und liegt am
  Schema, nicht an einer Namensliste.
- **P2v3-N1 (gehaltenes `Tab`):** `ActionPanel.svelte:41-43` schließt nur bei einem neuen Druck.
  Die Wiederholung wird trotzdem abgefangen (`preventDefault`), der Fokus bleibt also im Panel.
- **P2v3-N2 (Speichern ohne Wirkung):** `Settings.svelte:194-200` liest die Datei neu, meldet
  „Nichts zu speichern“ neutral und gibt `true` zurück. Damit gelten Schließen und Beenden als
  beantwortet. Schlägt das Neulesen fehl, bleibt das Fenster offen, und die Bearbeitung bleibt
  erhalten.
- **P2v3-N3 (Kleinigkeiten):**
  - Hintergrundeffekt: `reload.rs:117-123` fasst das Ergebnis aller Fenster zusammen; eine
    Ablehnung genügt (`launcher.rs:168-178`).
  - Inline-Listen: `edit.rs:459-463` lässt Einträge von Listen aus Tabellen auch in der
    Inline-Schreibweise Tabellen bleiben.
  - Englische Details: wie angekündigt nicht übersetzt; sie bleiben als dokumentierter
    englischer Rückfall (`settings.md:31-32`). Das halte ich für vertretbar (Begründung unten).

Die Reviewer-Tests aus Versuch 3 sind übernommen (`app/tests/review_phase2_v3.rs`,
`ui/src/review/phase-2-attempt-3.test.ts`). Die früheren `befund_`-Tests bestehen jetzt und
tragen das Präfix nicht mehr. Der Test zu „Speichern ohne Wirkung“ ist passend zur Behebung
umgeschrieben. Er prüft jetzt das Gegenteil: Beenden gelingt.

Die Phase-3-Änderungen beschädigen kein Verhalten von Phase 2:

- `Field.svelte` beendet einen Listeneintrag nur in Pfadlisten nicht mehr per Komma; in Aliassen
  und Tags weiterhin (Reviewer-Test).
- `ObjectList.svelte` kann Einträge verschieben. Es wird nur für Objektlisten im Schema genutzt
  (Websuchmaschinen, Vaults), nicht für die Integrationen.
- `Settings.svelte` fragt den Status lokaler Quellen nur auf deren Seite ab.
- `schema.ts` hat die Marke `x-path` dazubekommen.
- `diff.ts` ist seit `a8fa257` unverändert.

Formulare aus dem Schema, kommentarerhaltendes Speichern, Ablauf bei ungespeicherten Änderungen
(Schließen/Beenden), Diagnosen und Sprache: Alle Tests dazu bestehen.

Neu gefunden habe ich nur zwei niedrige Befunde: Die Ersatzsuche hat keinen Weg zurück zur
Voreinstellung (P2v4-N1). Dazu kommen Kleinigkeiten (P2v4-N2).

## Prüfläufe

| Lauf | Ergebnis |
|---|---|
| `cd ui; npm ci` | ok, 0 Schwachstellen |
| `npm run check` | 0 Fehler, 0 Warnungen (4484 Dateien) |
| `npm test` | 17 Dateien, 126 Tests, alle grün |
| `npm run build` | ok |
| `cargo fmt --all -- --check` | ok |
| `cargo clippy --workspace --all-targets -- -D warnings` | ok |
| `cargo test --workspace` | 418 bestanden, 4 ignoriert, 0 fehlgeschlagen (App: 31 Unit-Tests, Reviewer-Tests Phase 2 v1/v2/v3 je 7, Phase 3 v1 20 + 3 ignoriert, 2 Quelltextprüfungen; `scry-config` 76) |

Alle Läufe fanden mit `CARGO_TARGET_DIR` unter `%TEMP%` statt. GitHub Actions werden wie bisher
nicht gewertet.

**Reviewer-Tests am Zielort:**

- `review-tests/phase-2-attempt-4.rs` als `app/tests/review_phase2_v4.rs`: 6 von 6 bestanden.
  `cargo clippy -p scry-app --tests -- -D warnings` und `rustfmt --check` sind sauber.
- `review-tests/phase-2-attempt-4.test.ts` als `ui/src/review/phase-2-attempt-4.test.ts`: 13 von
  13 bestanden; `npm run check` mit der Datei sauber.

Beide Kopien sind wieder entfernt.

**Kein Probestart.** Die Änderungen sind Oberflächenlogik (durch Komponententests abgedeckt) und
eine Zusammenfassung über Fenster, die Windows' Antwort auf den Hintergrundeffekt braucht. Ein
Probestart beweist Letzteres nicht: Auf diesem Rechner nimmt Windows Mica an. Zudem kann
gleichzeitig ein anderer Reviewer Scry starten, und Scry läuft nur einmal. Die Zusammenfassung habe
ich deshalb im Code geprüft.

## Nachprüfung der Befunde aus Versuch 3

| Befund | Status | Nachweis |
|---|---|---|
| P2v3-M1 Ersatzsuche lässt sich nicht abschalten | behoben | Schema-Marke `x-empty-disables` (`crates/config/src/model.rs:236`, `schema/scry.schema.json:465`), gelesen in `ui/src/settings/schema.ts:148`. `Field.svelte:23-29` (Platzhalter „leer: aus“/„empty: off“, `texts.ts:24`), `:37-40` (leer → `''` nur bei der Marke), `diff.ts:17-19`, `:62-64` (nur `null`/`undefined` entfernen; `''` ohne Vorwert ist keine Änderung). Das Backend schaltet bei `""` ab (`crates/core/src/engine.rs:826`). Tests: `diff.test.ts:50`, `Settings.test.ts:164`, übernommene Tests `clearing_the_fallback_disables_it` und `clearing_the_fallback_in_the_window_writes_an_empty_keyword`. v4: In der Datei abgeschaltet → bleibt aus, wenn anderes gespeichert wird; ein und wieder aus ohne Speichern → nichts ungespeichert; gewöhnliche Textfelder entfernen ihren Schlüssel weiterhin; nur `Search.fallback` trägt die Marke; Kommentare bleiben beim Schreiben von `fallback = ""` erhalten; erneut `""` → `Unchanged`. Rest: siehe P2v4-N1 (kein Weg zurück zur Voreinstellung). |
| P2v3-N1 Gehaltenes `Tab` schließt das Panel | behoben | `ui/src/launcher/ActionPanel.svelte:41-43` (`if (!e.repeat) onclose()`; `preventDefault` auch bei Wiederholung). `docs/launcher.md:32-34` stimmt jetzt. Übernommener Test `held_tab_opens_the_action_panel_once`. v4: gehaltenes `Escape` schließt nicht, ein neuer Druck schon; wiederholtes `Tab` wird abgefangen (kein Fokuswechsel); gehaltenes `Enter` im Panel führt einmal aus. |
| P2v3-N2 Nach „keine Änderung“ bleibt das Formular ungespeichert | behoben | `ui/src/settings/Settings.svelte:194-200`: `load()`, neutraler Ton, `return true`. Text `texts.ts:93` („Nichts zu speichern: Die Datei enthält das bereits …“). Tests: `Settings.test.ts:152`, angepasster übernommener Test „…shows the file again and quits“. v4: danach `settings_dirty(false)`, das Feld zeigt den Dateiwert; „Speichern und schließen“ schließt (`quit: false`); scheitert das Neulesen, bleibt das Fenster offen, mit Fehlermeldung und erhaltener Bearbeitung. |
| P2v3-N3 Kleinigkeiten | weitgehend behoben | (a) Hintergrundeffekt: `app/src/launcher.rs:168-178` (`apply_style`/`remember_backdrop`), `app/src/reload.rs:117-123` (Ergebnis über alle Fenster, eine Ablehnung genügt). Das Öffnen des Einstellungsfensters (`commands_app.rs:216`) stylt weiter einzeln. Das ist unschädlich: Ist der Effekt abgelehnt, ist `ui.backdrop` dort schon `None`, und `after_styling` behält die Ablehnung. Die Verdrahtung ist ungetestet (braucht ein `AppHandle`). (b) `crates/config/src/edit.rs:459-463`: Einträge von Inline-Listen aus Tabellen bleiben Tabellen; Test `edit.rs:1100-1117`; v4 auch über `save` (Datei unverändert, keine `.bak`). Gegenrichtung und leere Listen siehe P2v4-N2; die Prüfung beim Speichern fängt beides ab (v4). (c) Englische Details: bewusst nicht geändert, siehe unten. |

**Zu den englischen Details (P2v3-N3c):** Betroffen sind:

- `EditError::Path`-Texte: Sie entstehen nur, wenn die Datei anders aussieht, als die Oberfläche
  annimmt (z. B. `[integrations.services]` mit einfachen Klammern).
- serde-Typnamen in `wrong-type`/`invalid-value`: Sie entstehen nur bei Handarbeit in der Datei.
- `failed`-Texte von `history_clear` und `config_reload`.

Der deutsche Satz drumherum steht jeweils, nur das Detail bleibt englisch. `docs/settings.md:31-32`
sagt das. Für eine Oberfläche, die sich an Homelab-Betreiber richtet, halte ich das für
vertretbar. Es bleibt eine niedrige Politur und kein Hindernis für die Abnahme.

## Bewertung nach Kriterien

| Kriterium | Gewicht | Teilnote | Begründung |
|---|---|---|---|
| Korrektheit & Robustheit | 30 % | 9.0 | M1, N1 und N2 sind sauber und ohne Nebenwirkungen behoben. Die Änderung in `diff.ts` ist eng gefasst: `''` wird nur dort zum Wert, wo die Oberfläche es erzeugt. Das sind Felder mit der Marke, und Auswahllisten liefern jetzt `null` (`Field.svelte:158`). `equal` und `diffOps` bleiben in sich stimmig: kein „ungespeichert“ ohne Operation und umgekehrt. Das Neulesen nach „unverändert“ verliert nichts, weil `Unchanged` nur bei textgleichem Ergebnis kommt (`edit.rs:275-277`). Abzug: Kleinigkeiten (P2v4-N1, N2). |
| Feature-Vollständigkeit | 20 % | 9.0 | Die zugesagte Einstellung „Ersatzsuche aus“ ist jetzt im Fenster erreichbar. Gehaltene Tasten verhalten sich überall wie dokumentiert. Phase 3 nimmt nichts weg. Abzug: Zurück zur Voreinstellung geht nur durch Eintippen von `g` (N1). |
| Sicherheit | 15 % | 8.9 | Unverändert gut: Rechte je Fenster, keine Klartext-Secrets in Diagnosen, unsichtbare Einträge gehen nicht verloren. Die Prüfung beim Speichern fängt auch Formen ab, die `set` selbst nicht ablehnt (v4). Offen wie zuvor: `certificate_inspect` erreicht beliebige `https`-Hosts (für den Zweck vertretbar). |
| Testqualität & Abdeckung | 15 % | 8.9 | Die Reviewer-Tests sind korrekt übernommen und die `befund_`-Präfixe entfernt. Jede Behebung hat eigene Tests in `diff.test.ts`, `Settings.test.ts` und `edit.rs`. Abzüge: Die Zusammenfassung über Fenster in `refresh_appearance` ist ungetestet (`AppHandle`). Der Kommentar `Launcher.test.ts:266` („Tab held: the panel opens once“) behauptet weiter mehr, als der Test prüft; das deckt jetzt der übernommene Reviewer-Test ab. |
| Codequalität & Architektur | 10 % | 8.9 | Die Bedeutung von „leer“ steht als Schema-Marke im Modell und nicht als Sonderfall in der Oberfläche. `apply_style` und `remember_backdrop` trennen Wirkung und Gedächtnis sauber. Abzüge: In `failureText` (`Settings.svelte:159-160`) steht noch ein toter Zweig für `code: 'unchanged'`, der als Fehler formuliert ist. `set` prüft die Form von Listeneinträgen nur in eine Richtung (N2). |
| Dokumentation | 10 % | 8.8 | Der CHANGELOG (`CHANGELOG.md:51-55`) beschreibt die Nacharbeit; Hilfetext, `configuration.md:94` und `launcher.md:32-34` stimmen jetzt mit dem Verhalten überein. Abzug: `docs/settings.md:17-19` beschreibt „unverändert“ noch ohne das Neulesen und ohne dass Schließen/Beenden dann als beantwortet gilt (N2). |

**Rechnung:** 0.30 · 9.0 + 0.20 · 9.0 + 0.15 · 8.9 + 0.15 · 8.9 + 0.10 · 8.9 + 0.10 · 8.8
= 2.700 + 1.800 + 1.335 + 1.335 + 0.890 + 0.880 = **8.940 → 8.9**

## Neue Befunde

### Hoch

Keine.

### Mittel

Keine.

### Niedrig

#### P2v4-N1 – Ersatzsuche: kein Weg zurück zur Voreinstellung

- Datei:Zeile: `ui/src/settings/Field.svelte:23-29` (Platzhalter „leer: aus“ statt der
  Voreinstellung), `:37-40`, `ui/src/settings/labels.ts:36` (Hilfetext ohne Voreinstellung).
- Beschreibung: Seit der Behebung bedeutet ein leeres Feld „aus“. Den Schlüssel zu entfernen und
  damit zur Voreinstellung zurückzukehren, geht im Fenster nicht mehr. Wer die Ersatzsuche wieder
  einschalten will, muss `g` kennen und eintippen. Platzhalter und Hilfetext nennen die
  Voreinstellung nicht. Danach steht `fallback = "g"` fest in der Datei und folgt keiner späteren
  Änderung der Voreinstellung.
- Auswirkung: Komfort, keine Fehlfunktion.
- Vorschlag: Im Hilfetext die Voreinstellung nennen („Voreinstellung: g“). Oder bei Feldern mit
  der Marke einen kleinen „Voreinstellung“-Knopf zeigen, der `null` setzt.

#### P2v4-N2 – Kleinigkeiten

- `ui/src/settings/Settings.svelte:159-160`: `failureText` behandelt noch `code: 'unchanged'` und
  zeigt dann `save.unchanged` als Fehler. Das Backend schickt `unchanged` nur als eigenes Ergebnis
  (`app/src/commands.rs:206`). Der Zweig ist tot und widerspricht im Ton der Behebung von N2;
  entfernen oder an den neutralen Fall angleichen.
- `docs/settings.md:17-19` sagt nur, eine Speicherung ohne Wirkung melde das statt „Saved“. Es
  fehlt, dass das Fenster die Datei dann neu zeigt und Schließen/Beenden als beantwortet gilt.
  Ebenso fehlt, dass ein geleertes Feld „Fallback“ die Ersatzsuche abschaltet.
- `crates/config/src/edit.rs:459-463`: Die neue Prüfung greift nur, wenn die Liste schon eine
  Inline-Tabelle enthält. Eine leere Inline-Liste (`services = []`) nimmt einen Text als Eintrag
  an. In der Gegenrichtung nimmt eine Liste von Texten (`tags = ["media"]`) eine Tabelle an. Beides
  lehnt erst die Prüfung beim Speichern ab (`Invalid` bzw. Fehler, Datei unverändert, belegt in
  v4). Die Oberfläche schickt so etwas nicht, der Befund ist also rein formal.
- `ui/src/launcher/Launcher.test.ts:266`: Der Kommentar „Tab held: the panel opens once“ passt
  nicht zum Test (keine Wiederholung im Panel); den Kommentar anpassen oder auf den übernommenen
  Reviewer-Test verweisen.

## Was für 8.5 nötig ist

Erfüllt. Die Befunde P2v4-N1 und N2 sind Politur und können mit der nächsten Arbeit am
Einstellungsfenster erledigt werden. Für sie allein ist kein weiterer Nachtrags-Review nötig. Die
englischen Details (Rest von P2v3-N3) bleiben ein dokumentierter Rückfall.

## Reviewer-Tests

- `review-tests/phase-2-attempt-4.rs` (gehört nach `app/tests/review_phase2_v4.rs`): 6 Tests,
  alle bestehen.
  - Nur `Search.fallback` trägt `x-empty-disables`, im erzeugten und im eingecheckten Schema.
  - `fallback = ""` wird mit erhaltenen Kommentaren geschrieben und ohne Diagnose geladen; ein
    zweites `""` ist `Unchanged` ohne `.bak`.
  - Ein Inline-Eintrag wird über `save` nicht durch Text ersetzt (`Path`, Datei unverändert),
    durch eine Tabelle schon.
  - Leere Inline-Liste mit Text und Liste von Texten mit Tabelle: `save` lehnt beides ab (Belege
    zu P2v4-N2).
- `review-tests/phase-2-attempt-4.test.ts` (gehört nach `ui/src/review/phase-2-attempt-4.test.ts`):
  13 Tests, alle bestehen.
  - Ersatzsuche: in der Datei aus → bleibt aus, wenn anderes gespeichert wird; ein und wieder aus
    → nichts ungespeichert; Einschalten schreibt das Keyword; gewöhnliches Textfeld leeren →
    Schlüssel entfernt; `diffOps`-Grenzfälle; nur `Search.fallback` hat die Marke; deutscher
    Platzhalter und Hilfetext.
  - Aktionspanel: gehaltenes `Escape` und `Tab` schließen nicht, ein neuer Druck schon,
    Wiederholungen bleiben im Panel; gehaltenes `Enter` führt einmal aus.
  - Speichern ohne Wirkung: Fenster sauber (`settings_dirty(false)`, Dateiwert sichtbar);
    „Speichern und schließen“ schließt; Neulesen scheitert → Fenster bleibt offen, Bearbeitung
    erhalten.
  - Phase-3-Änderung: In Tags beendet ein Komma weiterhin den Eintrag, ohne „Durchsuchen“.
- Beide Dateien wurden nur zum Ausführen an den Zielort kopiert und danach wieder entfernt. Es gibt
  keine `befund_`-Tests, weil keiner der neuen Befunde eine Fehlfunktion ist.

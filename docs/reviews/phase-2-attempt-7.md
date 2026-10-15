# Review Phase 2 – Nachtrag (Versuch 7)

**Note: 8.9 / 10** — BESTANDEN (Schwelle 8.5)

Geprüfter Stand: Branch `phase-4`, Commit `7711a03`. Gegenstand ist der Teil von `7711a03`
(„Polish after the phase 2/3 follow-up reviews; their reviewer tests adopted“), der die offenen
Befunde aus Versuch 6 betrifft (Commit `6bf841b`, Note 8.9, Bericht
[phase-2-attempt-6.md](phase-2-attempt-6.md)):

- `ui/src/settings/diff.ts`, `diff.test.ts`,
- `ui/src/settings/Field.svelte`, `texts.ts`,
- der angepasste Test `ui/src/review/phase-2-attempt-4.test.ts`,
- der übernommene Reviewer-Test `ui/src/review/phase-2-attempt-6.test.ts`.

Dazu habe ich geprüft, ob die geänderte Regel in `diffOps` anderes Verhalten von Phase 2
beschädigt:

- ungespeicherter Zustand, Verwerfen, Speichern,
- neue Integrationseinträge,
- die übrigen Feldarten, die nie einen leeren Text schreiben.

Die Phase-3-Teile bewertet [phase-3-attempt-5.md](phase-3-attempt-5.md).

## Zusammenfassung

- **P2v6-N1:** behoben. `diffOps` schreibt einen leeren Text jetzt auch dort, wo nichts gesetzt
  war. Damit gilt dieselbe Regel wie in `equal`, und der Doku-Kommentar „as `diffOps` sees
  them“ stimmt. Der frühere `befund_`-Test besteht ohne Präfix. Die Erwartung in
  `phase-2-attempt-4.test.ts` ist angepasst und kommentiert. Kein Feld außer `x-empty-disables`
  schreibt einen leeren Text:
  - Text-, Zahl-, Auswahl-, Farb- und Secret-Felder setzen `null`,
  - neue Einträge laufen durch `prune`.

  Das übrige Verhalten des Fensters bleibt deshalb unverändert. Ein Rest: In einem *neuen*
  Abschnitt entfernt `prune` den leeren Text weiterhin. Heute ist das nicht erreichbar
  (P2v7-N1).
- **P2v6-N2:** behoben. Neben der Ersatzsuche steht „Ausschalten“, solange sie nicht aus ist.
  Meine Gegenproben bestehen:
  - Bei der Voreinstellung erscheint nur „Ausschalten“; gespeichert wird `""`.
  - Bei `fallback = ""` führen „Voreinstellung“ und danach „Ausschalten“ ohne zweite Eingabe
    zurück, und das Fenster ist danach nicht mehr ungespeichert.
  - Bei einem eigenen Keyword erscheinen beide Knöpfe.
  - Andere Textfelder haben keinen solchen Knopf.

Alle Oberflächentests aus Versuch 1 bis 6 bestehen.

## Prüfläufe

Gemeinsame Läufe mit den Nachträgen zu Phase 3 und 4, Worktree `scry-p4` mit eigenem `target`.

| Lauf | Ergebnis |
|---|---|
| `cargo fmt --all -- --check` | ok |
| `cargo clippy --workspace --all-targets -- -D warnings` | ok |
| `cargo test --workspace` | 1. Lauf: 1 Fehlschlag außerhalb dieser Phase (`review_phase1.rs:190`, Zeitüberschreitung gegen 127.0.0.1 nach dem Neubau; einzeln 3 × grün). 2. Lauf: 584 bestanden, 9 ignoriert, 0 fehlgeschlagen. Reviewer-Tests Phase 2 v1–v3 je 7, v4 6. |
| `cd ui; npm run check` | 0 Fehler, 0 Warnungen (4491 Dateien) |
| `cd ui; npm test` | 24 Dateien, 179 Tests, alle grün (darunter `phase-2-attempt-1` bis `-6.test.ts` und `diff.test.ts`) |

**Reviewer-Tests am Zielort:** `review-tests/phase-2-attempt-7.test.ts` als
`ui/src/review/phase-2-attempt-7.test.ts`: 5 bestanden, 1 `befund_`-Test schlägt
erwartungsgemäß fehl. `npm run check` mit der Datei ist sauber (4492 Dateien, 0 Fehler, 0
Warnungen). Die Kopie ist wieder entfernt.

**Kein Probestart.** Die Änderungen sind Oberflächenlogik und durch Komponententests abgedeckt.
Registry und Konfiguration des Nutzers wurden nicht berührt, ein Browser wurde nicht gesteuert.

## Nachprüfung der Befunde aus Versuch 6

| Befund | Status | Nachweis |
|---|---|---|
| P2v6-N1 `equal` und `diffOps` uneinig bei einem leeren Text, wo nichts gesetzt war | behoben | `ui/src/settings/diff.ts:64-66` (die Sonderregel ist entfernt), Kommentar `:57-61`. `diff.test.ts:57-58`, `phase-2-attempt-4.test.ts:194-202` (angepasst, kommentiert). Übernommener Test `ein leerer Text, wo nichts gesetzt war` besteht. v7: Ein Rundlauf (Operationen auf den alten Stand anwenden, dann mit dem Entwurf vergleichen) stimmt für bestehende Abschnitte, `null`, Listen und Integrationseinträge. Rest: neue Abschnitte, P2v7-N1. |
| P2v6-N2 Weg zurück zu „aus“ nur über eine zweite Eingabe | behoben | `ui/src/settings/Field.svelte:255-258` (Knopf bei `emptyDisables && value !== ''`), `ui/src/settings/texts.ts:26`. v7: vier Komponententests, siehe oben. Kein eigener Test im Produktcode (P2v7-N2). |

## Bewertung nach Kriterien

| Kriterium | Gewicht | Teilnote | Begründung |
|---|---|---|---|
| Korrektheit & Robustheit | 30 % | 9.0 | `equal` und `diffOps` folgen einer Regel. Ungespeicherter Zustand, Verwerfen und Speichern stimmen in allen Gegenproben, und die übrigen Feldarten sind unberührt. Kleiner Abzug: In neuen Abschnitten oder Einträgen geht ein leerer Text durch `prune` verloren (N1, heute nicht erreichbar). |
| Feature-Vollständigkeit | 20 % | 9.1 | Die Ersatzsuche lässt sich jetzt aus jedem Zustand mit einem Klick abschalten und zurück zur Voreinstellung stellen. |
| Sicherheit | 15 % | 8.9 | Unverändert. Die Änderung betrifft nur Vergleiche in der Oberfläche; die Prüfung beim Speichern im Backend bleibt maßgeblich. |
| Testqualität & Abdeckung | 15 % | 8.7 | Die Reviewer-Tests aus Versuch 6 sind übernommen, `diff.test.ts` und der Test aus Versuch 4 sind angepasst und kommentiert. Lücke: Der neue Knopf „Ausschalten“ hat keinen Test (N2). Die Prüfung `same` in `phase-2-attempt-6.test.ts` vergleicht nur, *ob* geändert wird, nicht *was* geschrieben wird. |
| Codequalität & Architektur | 10 % | 8.9 | Eine Zeile weniger, eine Regel weniger; die Kommentare stimmen jetzt. Der Knopf ist knapp und kommentiert. Kleiner Abzug: `prune` und „ein leerer Text ist ein Wert“ widersprechen sich weiter für neue Teile (N1). |
| Dokumentation | 10 % | 8.7 | `settings.md:20-22` beschreibt „Default "g"“, aber nicht den neuen Knopf „Switch off“. Die Nacharbeit fehlt im `CHANGELOG.md`. |

**Rechnung:** 0.30 · 9.0 + 0.20 · 9.1 + 0.15 · 8.9 + 0.15 · 8.7 + 0.10 · 8.9 + 0.10 · 8.7
= 2.700 + 1.820 + 1.335 + 1.305 + 0.890 + 0.870 = **8.920 → 8.9**

## Neue Befunde

### Hoch

Keine.

### Mittel

Keine.

### Niedrig

#### P2v7-N1 – In einem neuen Abschnitt geht ein leerer Text verloren

- Datei:Zeile: `ui/src/settings/diff.ts:42-51` (`prune` entfernt `''`), `:85` (neue
  Listeneinträge), `:91` (neuer Abschnitt oder Wert).
- Beschreibung: `equal({}, {s: {fallback: ''}})` meldet eine Änderung. `diffOps` schreibt dafür
  `{path: ['s'], value: {}}`, ohne den leeren Text. Das Fenster speichert dann etwas anderes als
  den Entwurf: Nach dem Neuladen gilt die Voreinstellung, nicht „aus“. Dasselbe gilt für ein
  Feld mit `x-empty-disables` in einem neuen Listeneintrag.
- Auswirkung: Heute nicht erreichbar. Das einzige solche Feld ist `search.fallback`, und
  `search` ist in der geladenen Konfiguration immer da. Ein zweites solches Feld in einem
  optionalen Abschnitt oder in Integrationseinträgen würde den Fall auslösen. Belegt durch
  `befund_ ein leerer Text in einem neuen Abschnitt bleibt erhalten` (Rundlauf über `apply`).
- Vorschlag: `prune` nur `null`/`undefined` entfernen lassen und `''` nur dort, wo das Schema
  kein `x-empty-disables` setzt. Oder die Formularvorgaben (`defaultsOf`) so bauen, dass sie
  keine leeren Texte liefern; dann kann `prune` `''` ganz behalten. Den Rundlauf-Test als
  Eigenschaftstest in `diff.test.ts` übernehmen.

#### P2v7-N2 – Kleinigkeiten

- `ui/src/settings/Field.svelte:255-258`: Der Knopf „Ausschalten“ hat keinen Test. Meine vier
  Komponententests können übernommen werden.
- `docs/settings.md:20-22`: Der Knopf „Switch off“ fehlt. `CHANGELOG.md`: Die Nacharbeit aus
  `7711a03` fehlt.

## Was für 8.5 fehlt

Nichts: Die Phase ist mit 8.9 bestanden. N1 und N2 sind niedrig und brauchen keinen weiteren
Nachtrags-Review. N1 erledigt sich am besten, bevor ein zweites Feld mit `x-empty-disables`
hinzukommt. Die englischen Details (Rest von P2v3-N3) bleiben ein dokumentierter Rückfall.

## Reviewer-Tests

- `review-tests/phase-2-attempt-7.test.ts` (gehört nach `ui/src/review/phase-2-attempt-7.test.ts`):
  6 Tests.
  - Es bestehen:
    - Bei der Voreinstellung nur „Ausschalten“; der Klick schaltet ab, macht ungespeichert und
      speichert `""`.
    - Aus in der Datei: „Voreinstellung“, dann „Ausschalten“ führt zurück, nichts ungespeichert.
    - Ein eigenes Keyword: beide Knöpfe; „Ausschalten“ speichert `""`.
    - Nur die Ersatzsuche hat „Ausschalten“.
    - Rundlauf `apply(before, diffOps(before, after))` gleich `after` für bestehende
      Abschnitte, leere Texte, `null`, Listen und Integrationseinträge.
  - 1 `befund_`-Test schlägt erwartungsgemäß fehl:
    - `befund_ ein leerer Text in einem neuen Abschnitt bleibt erhalten` (N1)
- Die Datei lag nur zum Ausführen am Zielort und ist wieder entfernt.

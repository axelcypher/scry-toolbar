# Review Phase 2 – Nachtrag (Versuch 6)

**Note: 8.9 / 10** — BESTANDEN (Schwelle 8.5)

Geprüfter Stand: Branch `phase-3`, Commit `6bf841b`. Gegenstand ist der Teil der Nacharbeit
`bffc466..6bf841b` („Follow-up fixes of phase 3 (attempt 3) and phase 2 (attempt 5)“), der die
offenen Befunde aus Versuch 5 betrifft (Commit `a5ffbe6`, Note 8.7, Bericht
[phase-2-attempt-5.md](phase-2-attempt-5.md)):

- `ui/src/settings/diff.ts`, `diff.test.ts`,
- `ui/src/settings/Field.svelte`,
- die übernommenen Reviewer-Tests `ui/src/review/phase-2-attempt-5.test.ts`.

Dazu habe ich geprüft, ob das geänderte `equal` anderes Verhalten von Phase 2 beschädigt:

- ungespeicherter Zustand, Verwerfen und die Fragen beim Schließen und Beenden,
- das Speichern anderer Felder, Integrationseinträge und Listen,
- die Prüfung „bearbeitet“ auf der Vault-Seite.

Die Phase-3-Teile bewertet [phase-3-attempt-4.md](phase-3-attempt-4.md).

## Zusammenfassung

- **P2v5-M1:** behoben. `equal` hält nur noch `null` und einen fehlenden Schlüssel für gleich, ein
  leerer Text ist ein eigener Wert. Steht `fallback = ""` in der Datei, macht der Knopf
  „Voreinstellung „g““ das Fenster ungespeichert. „Speichern“ schickt das Entfernen des
  Schlüssels, auch über „Speichern und schließen“. „Verwerfen“ führt zurück zu „aus“.
- **P2v5-N1:** behoben. „leer: aus“ erscheint nur noch, wenn das Feld wirklich den leeren Text
  hält. Nach dem Klick zeigt der Platzhalter „g“, und der Knopf verschwindet. Nach dem Verwerfen
  ist er wieder da.
- **Keine Nebenwirkungen im Fenster:** In allen Gegenproben verhält sich das Fenster richtig:
  - Eine abgeschaltete Ersatzsuche bleibt beim Speichern anderer Felder unberührt.
  - Klick und eine zweite Änderung ergeben genau zwei Operationen.
  - Leeren der Voreinstellung speichert `""`.
  - Leeren und dann der Knopf speichert keinen leeren Text.

  Integrationseinträge mit `null` gegen einen fehlenden Schlüssel gelten als gleich, die Vault-Seite
  ebenso. Alle Tests aus Versuch 1 bis 5 bestehen.

Neu gefunden habe ich nur Niedriges:

- `equal` und `diffOps` sind sich in einem Fall weiter uneinig: ein leerer Text, wo nichts
  gesetzt war. `equal` meldet eine Änderung, `diffOps` keine Operation. Über die Oberfläche ist
  das heute nicht erreichbar (P2v6-N1).
- Nach dem Klick auf „Voreinstellung“ führt der Weg zurück zu „aus“ nur über eine zweite Eingabe
  (P2v6-N2).

## Prüfläufe

| Lauf | Ergebnis |
|---|---|
| `cargo fmt --all -- --check` | ok |
| `cargo clippy --workspace --all-targets -- -D warnings` | ok |
| `cargo test --workspace` | 446 bestanden, 8 ignoriert, 0 fehlgeschlagen (Reviewer-Tests Phase 2 v1/v2/v3 je 7, v4 6; `scry-config` 76) |
| `cd ui; npm run check` | 0 Fehler, 0 Warnungen (4488 Dateien) |
| `cd ui; npm test` | 21 Dateien, 156 Tests, alle grün (darunter `phase-2-attempt-1` bis `-5.test.ts` und `diff.test.ts`) |

Die Läufe decken beide Nachträge ab und fanden im Worktree `scry-toolbar-p2` statt. GitHub
Actions werden wie bisher nicht gewertet.

**Reviewer-Tests am Zielort:** `review-tests/phase-2-attempt-6.test.ts` als
`ui/src/review/phase-2-attempt-6.test.ts`: 7 bestanden, 1 `befund_`-Test schlägt erwartungsgemäß
fehl. `npm run check` mit der Datei ist sauber (4489 Dateien, 0 Fehler, 0 Warnungen). Die Kopie
ist wieder entfernt.

**Kein Probestart.** Die Änderungen sind Oberflächenlogik und durch Komponententests abgedeckt.
Registry und Konfiguration des Nutzers wurden nicht berührt, ein Browser wurde nicht gesteuert.

## Nachprüfung der Befunde aus Versuch 5

| Befund | Status | Nachweis |
|---|---|---|
| P2v5-M1 „Voreinstellung „g““ wirkt nicht bei `fallback = ""` | behoben | `ui/src/settings/diff.ts:21-37` (`equal` mit `isUnset` statt `isEmpty`, Doku-Kommentar), `diff.test.ts:68-73` (`null` gegen fehlend gleich, `''` gegen fehlend verschieden), `CHANGELOG.md:26-27`. Übernommener Test ohne Präfix besteht. v6: Klick macht ungespeichert (`settings_dirty` true); Verwerfen führt zu „aus“ mit Knopf und `settings_dirty` false; „Speichern und schließen“ schickt `[{path: [search, fallback]}]` und schließt; mit einer zweiten Änderung genau zwei Operationen; eine andere Änderung allein lässt `fallback` unberührt. Rest: P2v6-N1. |
| P2v5-N1 Nach dem Klick zeigt das Feld „aus“ | behoben | `ui/src/settings/Field.svelte:23-31` („leer: aus“ nur bei `value === ''`, sonst die Voreinstellung), `:251` (Knopf nur bei einem Text, der nicht die Voreinstellung ist). Übernommener Test ohne Präfix besteht. v6: Platzhalter „g“ und kein Knopf nach dem Klick, nach dem Verwerfen wieder „empty: off“ mit Knopf; die geleerte Voreinstellung zeigt „empty: off“ mit Knopf und speichert `""`. Rest: P2v6-N2. |

## Bewertung nach Kriterien

| Kriterium | Gewicht | Teilnote | Begründung |
|---|---|---|---|
| Korrektheit & Robustheit | 30 % | 8.9 | Der Knopf wirkt in jedem erreichbaren Fall. Ungespeicherter Zustand, Verwerfen, Schließen und das Speichern anderer Felder bleiben stimmig, auch mit der abgeschalteten Ersatzsuche in der Datei. Abzug: `equal` und `diffOps` sind sich bei einem leeren Text, wo nichts gesetzt war, weiter uneinig (N1). Über die Oberfläche ist der Fall heute nicht erreichbar, ein zweites Feld mit `x-empty-disables` in einem optionalen Abschnitt würde ihn aber auslösen. |
| Feature-Vollständigkeit | 20 % | 9.0 | Der versprochene Weg zurück zur Voreinstellung funktioniert jetzt aus „aus“ und aus einem anderen Keyword. Kleiner Abzug: Nach dem Klick führt der Weg zurück zu „aus“ nur über eine zweite Eingabe (N2). |
| Sicherheit | 15 % | 8.9 | Unverändert gut. Die Änderung betrifft nur Vergleiche in der Oberfläche; die Prüfung beim Speichern im Backend bleibt maßgeblich. |
| Testqualität & Abdeckung | 15 % | 8.7 | Die Reviewer-Tests aus Versuch 5 sind unverändert übernommen, `diff.test.ts` ist angepasst. Abzug: Kein Test prüft, dass `equal` und `diffOps` dasselbe für „geändert“ halten. Die neue Erwartung `equal({b: ''}, {}) === false` (`diff.test.ts:71`) schreibt gerade den Fall fest, in dem `diffOps` keine Operation liefert. |
| Codequalität & Architektur | 10 % | 8.7 | Kleine, gezielte Änderung, die Ursache von M1 ist beseitigt. Abzug: Der neue Doku-Kommentar sagt, `equal` vergleiche „as `diffOps` sees them“. Für `''` gegen „nicht gesetzt“ stimmt das nicht (`diff.ts:67-68`). |
| Dokumentation | 10 % | 8.9 | `settings.md:20-22` stimmt jetzt mit dem Verhalten überein, CHANGELOG beschreibt die Behebung. |

**Rechnung:** 0.30 · 8.9 + 0.20 · 9.0 + 0.15 · 8.9 + 0.15 · 8.7 + 0.10 · 8.7 + 0.10 · 8.9
= 2.670 + 1.800 + 1.335 + 1.305 + 0.870 + 0.890 = **8.870 → 8.9**

## Neue Befunde

### Hoch

Keine.

### Mittel

Keine.

### Niedrig

#### P2v6-N1 – `equal` und `diffOps` uneinig bei einem leeren Text, wo nichts gesetzt war

- Datei:Zeile: `ui/src/settings/diff.ts:34` (`equal` bildet nur `null`/fehlend auf `undefined` ab,
  `''` gegen fehlend ist eine Änderung), `:67-68` (`diffOps`: „An empty text where nothing was set
  changes nothing“, keine Operation), `ui/src/settings/diff.test.ts:71` (schreibt das Verhalten
  von `equal` fest), `ui/src/settings/Settings.svelte` (`save()`: bei `ops.length === 0` kehrt es
  ohne Neuladen zurück).
- Beschreibung: `equal({s: {}}, {s: {fallback: ''}})` ist `false`, `diffOps` liefert dafür
  keine Operation. Ebenso bei `{fallback: null}` gegen `{fallback: ''}`. Das Fenster gälte dann
  als ungespeichert, „Speichern“ täte nichts, und die Frage beim Schließen bliebe. Versuch 5
  hatte vorgeschlagen, `''` gegen `undefined` gleich zu lassen. Umgesetzt ist das nur in
  `diffOps`, nicht in `equal`.
- Auswirkung: Heute nicht erreichbar. Einen leeren Text setzt nur ein Feld mit
  `x-empty-disables`, und das einzige solche Feld (`search.fallback`) ist in der geladenen
  Konfiguration immer ein Text. Ein zweites solches Feld in einem optionalen Abschnitt oder
  einem neuen Eintrag würde den Fall auslösen. Belegt durch
  `befund_ ein leerer Text, wo nichts gesetzt war`.
- Vorschlag: In `equal` auf Ebene der Schlüssel `''` gegen `undefined`/`null` für gleich halten,
  wenn die linke Seite (vorher) nicht gesetzt ist, also genau die Regel von `diffOps:68`. Noch
  einfacher: `dirty` als `diffOps(original, draft).length > 0` bestimmen, dann gibt es nur eine
  Regel. Dazu ein Test, der für eine Reihe von Paaren `equal` gegen `diffOps` prüft (Vorlage im
  Reviewer-Test).

#### P2v6-N2 – Nach „Voreinstellung“ führt der Weg zurück zu „aus“ nur über eine zweite Eingabe

- Datei:Zeile: `ui/src/settings/Field.svelte:39-42` (`setText` nur bei `change`), `:241-249`
  (Textfeld mit `onchange`).
- Beschreibung: Nach dem Klick ist der Wert `null`, das Feld ist leer und zeigt „g“. Wer die
  Ersatzsuche jetzt doch abschalten will, findet das Feld schon leer vor. Tippen und wieder
  Löschen vor dem Verlassen löst kein `change` aus, weil der Inhalt gleich bleibt. Erst ein
  Zeichen eingeben, das Feld verlassen, dann leeren und wieder verlassen setzt `''`. „Verwerfen“
  hilft nur, solange es keine weiteren Änderungen gibt.
- Auswirkung: Gering, ein seltener Umweg. Nichts geht verloren.
- Vorschlag: Bei Feldern mit `x-empty-disables` neben dem Knopf „Voreinstellung“ einen Knopf
  „Aus“ zeigen, solange der Wert nicht `''` ist. Oder `setText` auch bei `input` aufrufen, wenn
  das Feld geleert wird.

## Was für 8.5 fehlt

Nichts: Die Phase ist mit 8.9 bestanden. P2v6-N1 und N2 sind niedrig und können mit der nächsten
Arbeit am Einstellungsfenster erledigt werden. Für sie allein ist kein weiterer Nachtrags-Review
nötig. N1 zuerst: Es ist eine Zeile in `diff.ts` oder `Settings.svelte`, und es verhindert, dass
der Fehler mit dem nächsten Feld dieser Art zurückkommt. Die englischen Details (Rest von
P2v3-N3) bleiben ein dokumentierter Rückfall.

## Reviewer-Tests

- `review-tests/phase-2-attempt-6.test.ts` (gehört nach `ui/src/review/phase-2-attempt-6.test.ts`):
  8 Tests.
  - Es bestehen:
    - Klick, dann Verwerfen: wieder „aus“, mit Knopf, nichts ungespeichert (`settings_dirty`).
    - Klick, dann Schließen: Die Frage kommt, „Speichern und schließen“ schickt das Entfernen und
      schließt.
    - Klick und eine zweite Änderung: genau zwei Operationen.
    - Eine andere Änderung allein: Die abgeschaltete Ersatzsuche bleibt unberührt.
    - Voreinstellung geleert: „aus“, mit Knopf, gespeichert wird `""`.
    - Voreinstellung geleert, dann der Knopf: Es wird kein leerer Text gespeichert.
    - `equal` und `diffOps` stimmen überein: Werte, `null`, Listen, Integrationseinträge.
  - 1 `befund_`-Test schlägt erwartungsgemäß fehl:
    - `befund_ ein leerer Text, wo nichts gesetzt war` (N1)
- Die Datei lag nur zum Ausführen am Zielort und ist wieder entfernt.

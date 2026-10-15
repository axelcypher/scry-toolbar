# Review Phase 2 – Nachtrag (Versuch 5)

**Note: 8.7 / 10** — BESTANDEN (Schwelle 8.5)

Geprüfter Stand: Branch `phase-3`, Commit `a5ffbe6`. Gegenstand ist der Teil der Nacharbeit
`b4a0ef3..a5ffbe6` („Follow-up fixes of phase 3 (round 2) and phase 2 (attempt 4)“), der die
offenen Befunde aus Versuch 4 betrifft (Commit `ebd9475`, Note 8.9, Bericht
[phase-2-attempt-4.md](phase-2-attempt-4.md)). Dazu habe ich geprüft, ob die übrigen Änderungen
des Commits Verhalten von Phase 2 beschädigen. Das betrifft vor allem die verallgemeinerte
Positionsübersetzung in `edit.rs`/`load.rs`, die auch für Integrationen gilt, sowie
`Settings.svelte`, `Field.svelte`, `labels.ts`, `texts.ts` und `messages.ts`. Die
Phase-3-Funktionen selbst bewertet [phase-3-attempt-3.md](phase-3-attempt-3.md).

## Zusammenfassung

- **P2v4-N2 (Kleinigkeiten):** vollständig erledigt.
  - Der tote Zweig in `failureText` ist entfernt.
  - `settings.md` beschreibt das Neulesen nach „unverändert“ und das Abschalten der Ersatzsuche.
  - `set` prüft die Form von Einträgen in Inline-Listen in beiden Richtungen.
  - Der Kommentar in `Launcher.test.ts` ist korrigiert und durch eine Prüfung ergänzt.
- **P2v4-N1 (Weg zurück zur Voreinstellung):** nur teilweise erledigt.
  - Der Hilfetext nennt jetzt die Voreinstellung „g“.
  - Neben dem Feld steht ein Knopf „Voreinstellung „g““. Bei einem anderen Keyword (z. B.
    `ddg`) setzt er die Voreinstellung wie gewünscht zurück: Gespeichert wird das Entfernen des
    Schlüssels.
  - Im Hauptfall, für den der Knopf gedacht ist, wirkt er aber nicht. Ist die Ersatzsuche in
    der Datei abgeschaltet (`fallback = ""`), bleibt der Klick ohne Wirkung: Das Fenster sieht
    keine Änderung und bietet kein Speichern an. Der Grund: `equal` in `diff.ts` behandelt `''`
    und `null` gleich (P2v5-M1).
  - Nach dem Klick zeigt das Feld außerdem „leer: aus“, obwohl die Voreinstellung gemeint ist
    (P2v5-N1).

Die Verallgemeinerung der Positionen ändert für Integrationen nichts am Verhalten. Die
Positionen heißen jetzt `integrations.<art>`, und die Ablehnung beim Ersetzen ganzer Listen gilt
weiter für Liste, `integrations` und die ganze Datei. Eine kaputte Suchmaschine sperrt die
Integrationen nicht und umgekehrt (Gegenprobe in `phase-3-attempt-3.rs`). Formulare aus dem
Schema, kommentarerhaltendes Speichern, Ablauf bei ungespeicherten Änderungen
(Schließen/Beenden), Diagnosen und Sprache: Alle Tests dazu bestehen, auch die übernommenen
Reviewer-Tests aus Versuch 1 bis 4.

## Prüfläufe

| Lauf | Ergebnis |
|---|---|
| `cargo fmt --all -- --check` | ok |
| `cargo clippy --workspace --all-targets -- -D warnings` | ok |
| `cargo test --workspace` | 436 bestanden, 6 ignoriert, 0 fehlgeschlagen (Reviewer-Tests Phase 2 v1/v2/v3 je 7, v4 6; `scry-config` 76) |
| `cd ui; npm run check` | 0 Fehler, 0 Warnungen (4486 Dateien) |
| `cd ui; npm test` | 19 Dateien, 147 Tests, alle grün (darunter `phase-2-attempt-1` bis `-4.test.ts`) |

Die Läufe decken beide Nachträge ab und fanden im Worktree `scry-toolbar-p2` statt. GitHub
Actions werden wie bisher nicht gewertet.

**Reviewer-Tests am Zielort:** `review-tests/phase-2-attempt-5.test.ts` als
`ui/src/review/phase-2-attempt-5.test.ts`: 3 bestanden, 2 `befund_`-Tests schlagen erwartungsgemäß
fehl; `npm run check` mit der Datei sauber. Die Kopie ist wieder entfernt. Eine Rust-Datei für
diesen Nachtrag gibt es nicht. Die Prüfung der Inline-Listen decken der Unit-Test in `edit.rs` und
der angepasste übernommene Test `a_table_put_into_a_list_of_texts_is_not_saved` ab, die
Integrationen die Gegenproben in `phase-3-attempt-3.rs`.

**Kein Probestart.** Die Änderungen sind Oberflächenlogik und durch Komponententests abgedeckt.
Registry und Konfiguration des Nutzers wurden nicht berührt, ein Browser wurde nicht gesteuert.

## Nachprüfung der Befunde aus Versuch 4

| Befund | Status | Nachweis |
|---|---|---|
| P2v4-N1 Ersatzsuche: kein Weg zurück zur Voreinstellung | teilweise behoben | `ui/src/settings/labels.ts:36` (Hilfetext „Voreinstellung „g““), `ui/src/settings/texts.ts:25`, `ui/src/settings/Field.svelte:249-252` (Knopf bei Feldern mit `x-empty-disables`, solange der Wert nicht die Voreinstellung ist; setzt `null`), `docs/settings.md:19-22`, `CHANGELOG.md:41-42`. Übernommener Test prüft Hilfetext und Knopf. v5: Bei der Voreinstellung gibt es keinen Knopf; bei `ddg` speichert er das Entfernen des Schlüssels; Knopf und danach wieder `ddg` lässt nichts zu speichern. Offen: Bei abgeschalteter Ersatzsuche wirkt der Knopf nicht (P2v5-M1), und das Feld zeigt danach „aus“ (P2v5-N1). |
| P2v4-N2 Kleinigkeiten | behoben | (a) `ui/src/settings/Settings.svelte:163-174`: `failureText` ohne `unchanged`; der neutrale Fall steht nur in `save()` (`:200-206`). (b) `docs/settings.md:17-22`: Neulesen, Schließen/Beenden gelten als beantwortet, Abschalten der Ersatzsuche. (c) `crates/config/src/edit.rs:461-473`: Eine Liste von Tabellen nimmt keinen Text, eine Liste von Werten keine Tabelle; nur eine leere Liste nimmt beides, das fängt weiter die Prüfung beim Speichern ab. Unit-Test in `edit.rs:1127-1135`, übernommener Test angepasst (`apply` lehnt jetzt selbst ab). (d) `ui/src/launcher/Launcher.test.ts:266-271`: Kommentar korrigiert, eine wiederholte Tab-Taste im Panel wird jetzt auch geprüft. |

## Bewertung nach Kriterien

| Kriterium | Gewicht | Teilnote | Begründung |
|---|---|---|---|
| Korrektheit & Robustheit | 30 % | 8.6 | Die Kleinigkeiten aus N2 sind ohne Nebenwirkungen erledigt, und die verallgemeinerte Positionsübersetzung lässt das Verhalten bei Integrationen unverändert. Abzug: Der neue Knopf wirkt im Fall „abgeschaltet“ nicht (M1). Dazu sind „ungespeichert“ (`equal`) und die Operationen (`diffOps`) nicht mehr stimmig: Ändert man nach dem Klick ein anderes Feld, wird das Entfernen von `fallback` doch mitgeschickt. Nach dem Klick zeigt das Feld „aus“ (N1). |
| Feature-Vollständigkeit | 20 % | 8.8 | Hilfetext und Knopf sind da, und der Weg zurück funktioniert von einem anderen Keyword aus. Abzug: Aus „aus“ zurück zur Voreinstellung geht weiter nur durch Eintippen von `g`. Das ist genau der Fall, den `settings.md` mit dem Knopf verspricht. |
| Sicherheit | 15 % | 8.9 | Unverändert gut: Rechte je Fenster, keine Klartext-Secrets in Diagnosen, unsichtbare Einträge gehen nicht verloren, jetzt auch bei Suchmaschinen und Vaults. `set` lehnt falsche Formen früher ab. |
| Testqualität & Abdeckung | 15 % | 8.5 | Die Reviewer-Tests aus Versuch 4 sind übernommen und passend angepasst, und es gibt einen Unit-Test für die Gegenrichtung in `edit.rs`. Abzug: Kein Test klickt den neuen Knopf. Nur deshalb blieb unbemerkt, dass er im Hauptfall nichts tut. |
| Codequalität & Architektur | 10 % | 8.8 | Der Knopf hängt an der Schema-Marke und an `default` aus dem Schema, nicht an einem Feldnamen. Die Formprüfung in `set` ist klar formuliert. Abzug: Die Gleichsetzung von `''` und „nicht gesetzt“ in `equal` widerspricht seit `x-empty-disables` der Bedeutung von `''`; das ist die Ursache von M1. |
| Dokumentation | 10 % | 8.7 | `settings.md` und CHANGELOG beschreiben die Nacharbeit vollständig, der Hilfetext nennt die Voreinstellung. Abzug: `settings.md:20-22` verspricht für den abgeschalteten Fall eine Wirkung des Knopfes, die er nicht hat. |

**Rechnung:** 0.30 · 8.6 + 0.20 · 8.8 + 0.15 · 8.9 + 0.15 · 8.5 + 0.10 · 8.8 + 0.10 · 8.7
= 2.580 + 1.760 + 1.335 + 1.275 + 0.880 + 0.870 = **8.700 → 8.7**

## Neue Befunde

### Hoch

Keine.

### Mittel

#### P2v5-M1 – „Voreinstellung „g““ wirkt nicht, wenn die Ersatzsuche abgeschaltet ist

- Datei:Zeile:
  - `ui/src/settings/Field.svelte:249-252`: Der Knopf setzt den Wert auf `null`.
  - `ui/src/settings/diff.ts:30`: `equal` bildet bei Objekten leere Werte (`''`, `null`) beide
    auf `undefined` ab.
  - `ui/src/settings/diff.ts:61`: `diffOps` vergleicht zuerst mit `equal`.
- Beschreibung: Steht `fallback = ""` in der Datei, zeigt das Feld „leer: aus“ und daneben den
  Knopf. Ein Klick setzt den Wert von `''` auf `null`. Für `equal` ist das keine Änderung: Der
  Knopf „Speichern“ erscheint nicht, das Fenster gilt als unverändert, und der Knopf bleibt
  stehen. Ändert man zusätzlich ein anderes Feld, schickt `diffOps` das Entfernen von `fallback`
  doch mit, weil es auf Ebene des Schlüssels `''` und `null` unterscheidet. „Ungespeichert“ und
  die gesendeten Operationen passen dann nicht mehr zusammen. Das hatte Versuch 4 noch als
  stimmig festgestellt.
- Auswirkung: Gerade aus „aus“ soll der Knopf zurückführen, so sagen es `settings.md:20-22` und
  `CHANGELOG.md:41`. In diesem Fall tut er sichtbar nichts. Es geht nichts verloren, und wer `g`
  eintippt, kommt weiter zum Ziel. Belegt durch
  `befund_ abgeschaltet in der Datei: der Knopf schaltet die Ersatzsuche wieder ein`.
- Vorschlag: `equal` an die Regeln von `diffOps` angleichen: `''` gegen `null` ist eine Änderung,
  denn „aus“ ist nicht „Voreinstellung“. `''` gegen `undefined` bleibt gleich, denn „ein leerer
  Text, wo nichts gesetzt war, ändert nichts“. Danach gibt es wieder kein „ungespeichert“ ohne
  Operation und keine Operation ohne „ungespeichert“. Dazu einen Test, der den Knopf klickt und
  das Speichern prüft.

### Niedrig

#### P2v5-N1 – Nach dem Klick zeigt das Feld „aus“ statt der Voreinstellung

- Datei:Zeile: `ui/src/settings/Field.svelte:23-25` (Platzhalter „leer: aus“ bei jedem Feld mit
  der Marke), `:249` (der Knopf bleibt, solange der Wert nicht „g“ ist, also auch bei `null`).
- Beschreibung: Bei `fallback = "ddg"` ist das Feld nach dem Klick leer, sein Platzhalter sagt
  „leer: aus“, und der Knopf steht weiter da. Gespeichert wird richtig das Entfernen des
  Schlüssels, also „g“. Erst nach dem Speichern zeigt das Feld „g“. Das Fenster zeigt also das
  Gegenteil dessen, was der Klick bewirkt. Belegt durch
  `befund_ nach dem Klick zeigt das Feld die Voreinstellung, nicht „aus“`.
- Vorschlag: Ist der Wert `null`, als Platzhalter die Voreinstellung zeigen (`g`) und den Knopf
  ausblenden. „leer: aus“ gilt nur für `''`.

## Was für 8.5 nötig ist

Erfüllt, die Phase ist mit 8.7 bestanden. P2v5-M1 sollte trotzdem bald behoben werden. Der Knopf
ist neu und dokumentiert, wirkt aber gerade in dem Fall nicht, für den er gebaut wurde. Die
Behebung ist klein (`equal` in `diff.ts`) und zusammen mit N1 in einer Sitzung erledigt. Dafür
genügt ein kurzer Nachtrags-Review. Die englischen Details (Rest von P2v3-N3) bleiben ein
dokumentierter Rückfall.

## Reviewer-Tests

- `review-tests/phase-2-attempt-5.test.ts` (gehört nach `ui/src/review/phase-2-attempt-5.test.ts`):
  5 Tests.
  - Es bestehen:
    - Bei der Voreinstellung gibt es keinen Knopf.
    - Bei einem anderen Keyword (`ddg`) speichert der Knopf das Entfernen des Schlüssels.
    - Knopf und danach wieder `ddg`: nichts zu speichern.
  - 2 `befund_`-Tests schlagen erwartungsgemäß fehl:
    - `befund_ abgeschaltet in der Datei: der Knopf schaltet die Ersatzsuche wieder ein` (M1)
    - `befund_ nach dem Klick zeigt das Feld die Voreinstellung, nicht „aus“` (N1)
- Die Datei lag nur zum Ausführen am Zielort und ist wieder entfernt.

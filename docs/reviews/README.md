# Review-Protokoll

Jede Phase der [Roadmap](../roadmap.md) wird von einem unabhängigen Review-Agenten auf einer Skala
von 1–10 bewertet. Bestanden ist eine Phase ab **8.5**. Liegt die Note darunter, werden die
Befunde behoben und die Phase erneut geprüft, höchstens vier Runden pro Phase. Jeder Bericht wird
hier unverändert abgelegt und begründet die vergebene Note.

## Kriterien

| Kriterium | Gewicht |
|---|---|
| Korrektheit & Robustheit | 30 % |
| Feature-Vollständigkeit (gemessen am Umfang der Phase) | 20 % |
| Sicherheit (Secrets, Rechte, Eingaben, Netzwerk) | 15 % |
| Testqualität & Abdeckung | 15 % |
| Codequalität & Architektur | 10 % |
| Dokumentation | 10 % |

Schweregrade der Befunde: **Hoch** (falsches Verhalten, Datenverlust, Sicherheitslücke),
**Mittel** (spürbare Mängel, fehlende zugesagte Funktion), **Niedrig** (Kleinigkeiten, Politur).

## Berichte

| Phase | Versuch | Note | Ergebnis | Bericht |
|-------|---------|------|----------|---------|
| 1 – Foundation | 1 | 8.2 | nicht bestanden | [phase-1-attempt-1.md](phase-1-attempt-1.md) |
| 1 – Foundation | 2 | 8.7 | bestanden | [phase-1-attempt-2.md](phase-1-attempt-2.md) |
| 2 – Launcher shell | 1 | 7.6 | nicht bestanden | [phase-2-attempt-1.md](phase-2-attempt-1.md) |
| 2 – Launcher shell | 2 | 8.6 | bestanden | [phase-2-attempt-2.md](phase-2-attempt-2.md) |
| 2 – Launcher shell (Nachtrag) | 3 | 8.8 | bestanden | [phase-2-attempt-3.md](phase-2-attempt-3.md) |
| 2 – Launcher shell (Nachtrag) | 4 | 8.9 | bestanden | [phase-2-attempt-4.md](phase-2-attempt-4.md) |
| 3 – Local sources | 1 | 7.5 | nicht bestanden | [phase-3-attempt-1.md](phase-3-attempt-1.md) |
| 3 – Local sources | 2 | 8.7 | bestanden | [phase-3-attempt-2.md](phase-3-attempt-2.md) |
| 4 – Infrastructure | 1 | 8.0 | nicht bestanden | [phase-4-attempt-1.md](phase-4-attempt-1.md) |

## Offene Punkte

**Phase 1 (Stand nach Versuch 2, Note 8.7):** bestanden. Die Befunde P1v2-M1 und P1v2-N1 bis N9
wurden nach dem Review behoben (`64e90b4..4e984b9`) und im Review von Phase 2 (Versuch 1)
nachgeprüft: alle wirksam, die Reviewer-Tests laufen als `crates/core/tests/review_phase1_v2.rs`.
Damit sind auch die Reste von P1-N1 und P1-N8 erledigt (über P1v2-N6 und P1v2-N7). Offen bleibt
nichts.

**Phase 2 (Stand nach Versuch 4, Nachtrag, Note 8.9):** bestanden. Die Befunde aus Versuch 1 sind
behoben (`2a0d413..0282eeb`), die aus Versuch 2 (`84cae14..b7503d6`) und die aus Versuch 3
(`a8fa257`) ebenfalls: P2v3-M1 (Ersatzsuche abschalten, Schema-Marke `x-empty-disables`), N1
(gehaltenes `Tab` im Aktionspanel) und N2 (Speichern ohne Wirkung lädt neu und gilt als Antwort)
vollständig, N3 weitgehend. Die englischen Details (Pfadfehler, serde-Typnamen) bleiben als
dokumentierter Rückfall. Die Reviewer-Tests aus Versuch 1 bis 3 laufen als
`app/tests/review_phase2_v1.rs` bis `_v3.rs` und `ui/src/review/phase-2-attempt-1.test.ts` bis
`-3.test.ts`. Offen (Politur, kein weiterer Nachtrags-Review nötig):

- Niedrig: Die Ersatzsuche hat im Fenster keinen Weg zurück zur Voreinstellung `g`; Platzhalter
  und Hilfetext nennen sie nicht (P2v4-N1). Kleinigkeiten (N2): toter Zweig `code: 'unchanged'` in
  `failureText`; `settings.md` beschreibt das Neulesen nach „unverändert“ und das Abschalten der
  Ersatzsuche nicht; `set` prüft die Form von Listeneinträgen nur in eine Richtung (die Prüfung
  beim Speichern fängt den Rest ab); irreführender Kommentar in `Launcher.test.ts:266`.
- Reviewer-Tests: `review-tests/phase-2-attempt-4.rs` (nach `app/tests/review_phase2_v4.rs`) und
  `review-tests/phase-2-attempt-4.test.ts` (nach `ui/src/review/`); alle bestehen.

**Phase 3 (Stand nach Versuch 2, Note 8.7):** bestanden. Alle Befunde aus Versuch 1 (P3-H1,
H2, M1–M4, N1–N9) sind behoben (`681d32f..ebd9475`). Die Reviewer-Tests aus Versuch 1 laufen als
`app/tests/review_phase3_v1.rs` und `ui/src/review/phase-3-attempt-1.test.ts`. Offen (für einen
Nachtrags-Review):

- Mittel: Überspringt das Laden eine fehlerhafte Suchmaschine oder einen Vault ohne Pfad,
  bearbeitet, ersetzt oder entfernt das Einstellungsfenster beim Speichern einen anderen Eintrag
  als den gezeigten und meldet „Gespeichert“ (P3v2-M1). Die Indizes werden nur für Integrationen
  übersetzt.
- Niedrig:
  - Ein erreichbarer Vault wartet ~21 s auf die Prüfung eines nicht erreichbaren (Start,
    `>reload`); die Wiederholung im Minutentakt hält den Indexer auf (N1).
  - Rechner: `0.125` wird in Deutsch zu 125 (N2).
  - Nach 64 Reparaturen fällt ein Abschnitt stumm auf Standardwerte zurück (N3).
  - Der Watcher auf `apps.extra_folders` liest bei jeder Dateiänderung neu ein (N4).
  - Everything-IPC: `wParam = 0` wird angenommen, die Kennungen sind fortlaufend, die
    Absenderprüfung ist nicht gegen ein echtes Everything getestet, Instanzen mit eigenem Namen
    werden nicht gefunden (N5).
  - Kleinigkeiten (N6): Dialog und Status auf Laufzeit-Workern, Neustart-Zähler des Icon-Threads,
    ein falscher Kommentar, `Note`-Felder.
- Reviewer-Tests: `review-tests/phase-3-attempt-2.rs` (nach `app/tests/review_phase3_v2.rs`) und
  `review-tests/phase-3-attempt-2.test.ts` (nach `ui/src/review/`). Die `befund_`-Tests belegen
  M1 (×4), N1 (`#[ignore]`, Netzwerk), N2 und N3.

**Phase 4 (Stand nach Versuch 1, Note 8.0):** nicht bestanden. Geprüft wurde `9e27d16`. Hub,
alle sieben Systeme, Statuszeile, Tray und Einstellungsseite sind vorhanden. Nur-lesen-Modus,
Rückfragen, http(s)-only-Links und das Schwärzen von Secrets halten. Offen:

- Hoch: `Hub::refresh` und `Hub::set_sources` nehmen ihre Sperren in umgekehrter Reihenfolge;
  Öffnen des Launchers während eines Neuladens friert Scry dauerhaft ein (P4-H1).
- Mittel:
  - Prüfungen, die erst bei einem Problem erscheinen (Container „restarting“, Pods,
    HA-Fehler, überfällige Backups), werden ohne Bestätigung gemeldet (P4-M1).
  - Ein nicht lesbarer PBS-Datastore lässt Suche und Status des ganzen Servers scheitern;
    ähnlich bei Kubernetes-Namespaces und Komodo-Listen (P4-M2).
  - Instanzen, die sich nicht einrichten lassen, bleiben unsichtbar (`integration_failures`
    ungenutzt); es gibt keine Verbindungsprüfung je Integration (P4-M3).
- Niedrig:
  - Wechselnd schlechte Zustände werden nie bestätigt (N1).
  - Eine Quelle ohne Antwort gilt als „ok“ (N2).
  - Der Status-Poll leert den Such-Cache (N3).
  - „Alle zeigen“ ist wirkungslos (N4).
  - Proxmox schwärzt das nackte Token-Secret nicht (N5).
  - Last: Ereignis bei jeder Abfrage, volle Listen (N6).
  - Risiko „Deploy“ und `unhealthy` uneinheitlich, Status-URLs ungeprüft (N7).
  - Proxmox-Status ohne Last (N8).
  - Kleinigkeiten im Code (N9) und Doku-Abweichungen (N10).
- Reviewer-Tests: `review-tests/phase-4-attempt-1.rs` (nach
  `crates/integrations/tests/review_phase4_v1.rs`) und `review-tests/phase-4-attempt-1.test.ts`
  (nach `ui/src/review/`). Die `befund_`-Tests belegen H1, M1, M2 und N1–N5.

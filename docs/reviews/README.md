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
| 2 – Launcher shell (Nachtrag) | 5 | 8.7 | bestanden | [phase-2-attempt-5.md](phase-2-attempt-5.md) |
| 3 – Local sources | 1 | 7.5 | nicht bestanden | [phase-3-attempt-1.md](phase-3-attempt-1.md) |
| 3 – Local sources | 2 | 8.7 | bestanden | [phase-3-attempt-2.md](phase-3-attempt-2.md) |
| 3 – Local sources (Nachtrag) | 3 | 8.9 | bestanden | [phase-3-attempt-3.md](phase-3-attempt-3.md) |
| 4 – Infrastructure | 1 | 8.0 | nicht bestanden | [phase-4-attempt-1.md](phase-4-attempt-1.md) |

## Offene Punkte

**Phase 1 (Stand nach Versuch 2, Note 8.7):** bestanden. Die Befunde P1v2-M1 und P1v2-N1 bis N9
wurden nach dem Review behoben (`64e90b4..4e984b9`) und im Review von Phase 2 (Versuch 1)
nachgeprüft: alle wirksam, die Reviewer-Tests laufen als `crates/core/tests/review_phase1_v2.rs`.
Damit sind auch die Reste von P1-N1 und P1-N8 erledigt (über P1v2-N6 und P1v2-N7). Offen bleibt
nichts.

**Phase 2 (Stand nach Versuch 5, Nachtrag, Note 8.7):** bestanden. Die Befunde aus Versuch 1 bis
3 sind behoben (`2a0d413..0282eeb`, `84cae14..b7503d6`, `a8fa257`), die aus Versuch 4 mit
`a5ffbe6`: P2v4-N2 vollständig, P2v4-N1 teilweise (Hilfetext nennt die Voreinstellung, Knopf
„Voreinstellung „g““). Die englischen Details (Pfadfehler, serde-Typnamen) bleiben als
dokumentierter Rückfall. Die Reviewer-Tests aus Versuch 1 bis 4 laufen als
`app/tests/review_phase2_v1.rs` bis `_v4.rs` und `ui/src/review/phase-2-attempt-1.test.ts` bis
`-4.test.ts`. Offen (für einen kurzen Nachtrags-Review):

- Mittel: Ist die Ersatzsuche in der Datei abgeschaltet (`fallback = ""`), wirkt der Knopf
  „Voreinstellung „g““ nicht. `equal` in `diff.ts` hält `''` und `null` für gleich, das Fenster
  sieht keine Änderung; mit einer weiteren Änderung wird das Entfernen doch geschickt (P2v5-M1).
- Niedrig: Nach dem Klick zeigt das Feld „leer: aus“, und der Knopf bleibt stehen (P2v5-N1).
- Reviewer-Tests: `review-tests/phase-2-attempt-5.test.ts` (nach `ui/src/review/`); die zwei
  `befund_`-Tests belegen M1 und N1.

**Phase 3 (Stand nach Versuch 3, Nachtrag, Note 8.9):** bestanden. Alle Befunde aus Versuch 1
(`681d32f..ebd9475`) und Versuch 2 (`a5ffbe6`: P3v2-M1, N1–N4, N6 vollständig, N5 weitgehend) sind
behoben. Die Reviewer-Tests aus Versuch 1 und 2 laufen als `app/tests/review_phase3_v1.rs`,
`_v2.rs` und `ui/src/review/phase-3-attempt-1.test.ts`, `-2.test.ts`. Offen (Politur, kein
weiterer Nachtrags-Review nötig):

- Niedrig:
  - Ein Eintrag, der keine Tabelle ist (Text in einer Inline-Liste von Suchmaschinen), verschiebt
    die Positionen weiter (P3v3-N1).
  - Die Warnung zu einem relativen Vault-Pfad und Keyword-Kollisionen von Integrationen nennen
    nach einem übersprungenen Eintrag den Index im Fenster statt in der Datei (N2).
  - Derselbe Vault-Ordner zweimal eingetragen wird doppelt indexiert (N3).
  - Die Reparaturschleife des toleranten Ladens ist quadratisch: 2000 kaputte Einträge kosten
    ~1 s (Release) je Laden (N4).
  - Kleinigkeiten (N5): Ordner mit Punkt im Namen zählen für den Watcher nicht; `launcher.md`
    nennt die alte Tausenderregel; die Everything-Kennung hat 16 Bit („not guessable“ zu stark),
    der Live-Test gegen ein echtes Everything steht aus; kein Hinweis „wird indexiert“, solange
    eine Freigabe im ersten Lauf noch geprüft wird.
- Reviewer-Tests: `review-tests/phase-3-attempt-3.rs` (nach `app/tests/review_phase3_v3.rs`) und
  `review-tests/phase-3-attempt-3.test.ts` (nach `ui/src/review/`). Die `befund_`-Tests belegen
  N1, N2 und N3.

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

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

## Offene Punkte

**Phase 1 (Stand nach Versuch 1, Note 8.2):** nicht bestanden. Keine hohen, sechs mittlere
Befunde: Integrationswerte werden trotz Warnung nicht zurückgesetzt (P1-M1), Netzfehler können
Query-Secrets enthalten (P1-M2), gleichzeitige Suchen können die jüngste Generation abbrechen
(P1-M3), panische Provider bleiben `pending` (P1-M4), `Open`-Ziele entfernter Provider sind
unbeschränkt (P1-M5), `architecture.md` weicht vom Code ab (P1-M6). Dazu zwölf niedrige Befunde
(P1-N1 bis P1-N12). Reviewer-Tests: `review-tests/phase-1-attempt-1.rs`.

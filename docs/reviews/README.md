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

## Offene Punkte

**Phase 1 (Stand nach Versuch 2, Note 8.7):** bestanden. Alle Befunde von Versuch 1 sind behoben
bis auf zwei teilweise behobene (P1-N1 Rest, P1-N8 Vault-Body). Neu und vor Phase 4
(Integrationen) zu beheben: ein mittlerer Befund – `Http::send` loggt Fehler vor der Redaktion,
vom Server zurückgegebene Secrets stehen im Debug-Log (P1v2-M1). Dazu neun niedrige: Kürzung vor
Redaktion (N1), Credential-Header bei Redirects (N2), abgeschaltete Provider führen aus (N3),
`Open` übergibt Rohtext statt geprüfter URL (N4), Audit ohne History-Datenbank (N5), große Zahlen
in Diagnosen (N6), Nullen des AppRole-Bodys wirkungslos (N7), unbegrenzte Secret-Liste (N8),
Testlücken (N9). Reviewer-Tests: `review-tests/phase-1-attempt-2.rs`.

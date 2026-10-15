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
| 3 – Local sources | 1 | 7.5 | nicht bestanden | [phase-3-attempt-1.md](phase-3-attempt-1.md) |

## Offene Punkte

**Phase 1 (Stand nach Versuch 2, Note 8.7):** bestanden. Die Befunde P1v2-M1 und P1v2-N1 bis N9
wurden nach dem Review behoben (`64e90b4..4e984b9`) und im Review von Phase 2 (Versuch 1)
nachgeprüft: alle wirksam, die Reviewer-Tests laufen als `crates/core/tests/review_phase1_v2.rs`.
Damit sind auch die Reste von P1-N1 und P1-N8 erledigt (über P1v2-N6 und P1v2-N7). Offen bleibt
nichts.

**Phase 2 (Stand nach Versuch 2, Note 8.6):** bestanden. Die Befunde aus Versuch 1 sind behoben
(`2a0d413..0282eeb`); teilweise bzw. weitgehend behoben sind nur P2-N4 (Entfernen in
Inline-Einträgen, jetzt P2v2-M1), P2-M6 (Reste in P2v2-N5), P2-M7 (App-Verdrahtung ohne Tests) und
P2-N13 (Tray-Reload auf dem Hauptthread, P2v2-N9). Die Reviewer-Tests aus Versuch 1 laufen als
`app/tests/review_phase2_v1.rs` und `ui/src/review/phase-2-attempt-1.test.ts`. Offen (für einen
Nachtrags-Review):

- Mittel: Leeren eines Felds in einem Inline-Eintrag (`services = [{ … }]`) wird still verworfen,
  die Oberfläche meldet trotzdem „Gespeichert“ (P2v2-M1).
- Niedrig: gehaltenes `Alt+Zahl`/Aktionskürzel führt die Aktion mehrfach aus (N1);
  `settings_load` mischt aktive Konfiguration und Datei-Revision (N2); Autostart: Schreibfehler
  unsichtbar, Grenzfall „in Windows deaktiviert“ (N3); „Beenden“ verwirft ungespeicherte
  Einstellungen (N4); Diagnosen, Fehler der Settings-Befehle und Fenstertitel nur englisch (N5);
  Lesefehler heißen „cannot write“ (N6); `api.providers` im Launcher ohne Freigabe (N7); doppelt
  kodierte Zeichen in `edit.rs` (N8); Kleinigkeiten: Tray-Reload auf dem Hauptthread, dauerhaftes
  `effects_failed`, Chip-Entfernen nach Wert, Präfix-Hinweis, CHANGELOG-Testaussage (N9).
- Reviewer-Tests: `review-tests/phase-2-attempt-2.rs` (nach `app/tests/review_phase2_v2.rs`) und
  `review-tests/phase-2-attempt-2.test.ts` (nach `ui/src/review/`); die `befund_`-Tests belegen M1,
  N1, N6 und N7.

**Phase 3 (Stand nach Versuch 1, Note 7.5):** nicht bestanden. Zu beheben:

- Hoch: Pfade mit Mehrbyte-Zeichen an Byte 17 lassen den `scry-icon`-Handler panisch abbrechen und
  beenden den Prozess (P3-H1); eingebaute Suchmaschinen lassen sich in den Einstellungen nicht
  hinzufügen, ändern oder entfernen, solange `scry.toml` kein `[web]` hat (P3-H2).
- Mittel: verspätete Everything-Antwort gilt für die nächste Anfrage (M1); Vaults auf nicht
  erreichbaren Freigaben blockieren Start und Tray-Neuladen je ~21 s (M2); Obsidian-Volltext
  schreibt bei jedem Tastendruck alle Notizen klein (M3); ein Fehler in `[web]`, `[files]`, `[apps]`
  oder `[obsidian]` setzt den ganzen Abschnitt zurück, Ausschlüsse fallen weg (M4).
- Niedrig: Panik im Obsidian-Ausschnitt bei „İ“ (N1); `cb` filtert nicht (N2); Rechner:
  „Rechnung kopieren“, `=sqrt 2`, deutsche Eingaben (N3); Anwendungen: wirkungslose Ordnergrenze,
  versteckte Uninstaller-Tools, spätes Aktualisieren, `>reload` ohne Wirkung auf Caches (N4);
  Obsidian-Aliasse und Neuindexierung (N5); Icon-Dienst und Netzlaufwerke (N6); Everything-Syntax
  umgeht das globale Ranking (N7); Doku und `SECURITY.md` (N8); Komfort der Seite „Lokale Quellen“
  (N9).
- Reviewer-Tests: `review-tests/phase-3-attempt-1.rs` (nach `app/tests/review_phase3_v1.rs`) und
  `review-tests/phase-3-attempt-1.test.ts` (nach `ui/src/review/`).

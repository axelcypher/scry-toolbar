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
| 3 – Local sources | 1 | 7.5 | nicht bestanden | [phase-3-attempt-1.md](phase-3-attempt-1.md) |

## Offene Punkte

**Phase 1 (Stand nach Versuch 2, Note 8.7):** bestanden. Die Befunde P1v2-M1 und P1v2-N1 bis N9
wurden nach dem Review behoben (`64e90b4..4e984b9`) und im Review von Phase 2 (Versuch 1)
nachgeprüft: alle wirksam, die Reviewer-Tests laufen als `crates/core/tests/review_phase1_v2.rs`.
Damit sind auch die Reste von P1-N1 und P1-N8 erledigt (über P1v2-N6 und P1v2-N7). Offen bleibt
nichts.

**Phase 2 (Stand nach Versuch 1, Note 7.6):** nicht bestanden. Zu beheben:

- Hoch: Autostart folgt `general.autostart` nur beim Start; der zweite Schalter unter „Über“
  widerspricht der Konfiguration (P2-H1).
- Mittel: Sprache nicht reaktiv, Einstellungen erscheinen Englischnutzern deutsch (M1); Befehle
  ohne Fensterbindung, Credential-Befehle ohne Präfixbindung (M2); gehaltenes Enter bestätigt
  gefährliche Aktionen (M3); abgebrochene Suche bleibt nach dem Wiederöffnen „ladend“ (M4);
  Theme „System“ und Akzent folgen Windows nicht live (M5); Backend-Meldungen und Hilfetexte nur
  englisch (M6); App-Schicht und Settings-Seiten ohne Tests (M7); ungespeicherte Einstellungen ohne
  Schließschutz und Konflikterkennung (M8).
- Niedrig: Hotkey geht bei fehlgeschlagener Neuregistrierung verloren (N1); `Ctrl+Enter` fällt auf
  die Standardaktion zurück (N2); doppelte `#each`-Schlüssel (N3); `edit.rs`: Inline-Arrays,
  CRLF, Fehlerzählung (N4); indexbasierte Zertifikatsergebnisse, Vault-Check gegen den gespeicherten
  Stand (N5); Startfehler im Release unsichtbar (N6); fehlende Rückmeldungen (N7);
  Barrierefreiheit (N8); Fokus-/Vollbild-Heuristik (N9); Vorschau bei Standardbreite nie sichtbar,
  Fensterplatzierung (N10); Doku-Abweichungen (N11); `>`-Befehle im Audit-Log (N12); synchrone
  Befehle auf dem Hauptthread (N13); uneinheitliche Reload-Pfade (N14).
- Reviewer-Tests: `review-tests/phase-2-attempt-1.test.ts` (nach `ui/src/review/`) und
  `review-tests/phase-2-attempt-1.rs` (nach `app/tests/`).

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
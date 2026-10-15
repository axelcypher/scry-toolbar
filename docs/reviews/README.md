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
| 2 – Launcher shell (Nachtrag) | 6 | 8.9 | bestanden | [phase-2-attempt-6.md](phase-2-attempt-6.md) |
| 2 – Launcher shell (Nachtrag) | 7 | 8.9 | bestanden | [phase-2-attempt-7.md](phase-2-attempt-7.md) |
| 3 – Local sources | 1 | 7.5 | nicht bestanden | [phase-3-attempt-1.md](phase-3-attempt-1.md) |
| 3 – Local sources | 2 | 8.7 | bestanden | [phase-3-attempt-2.md](phase-3-attempt-2.md) |
| 3 – Local sources (Nachtrag) | 3 | 8.9 | bestanden | [phase-3-attempt-3.md](phase-3-attempt-3.md) |
| 3 – Local sources (Nachtrag) | 4 | 8.9 | bestanden | [phase-3-attempt-4.md](phase-3-attempt-4.md) |
| 3 – Local sources (Nachtrag) | 5 | 9.0 | bestanden | [phase-3-attempt-5.md](phase-3-attempt-5.md) |
| 4 – Infrastructure | 1 | 8.0 | nicht bestanden | [phase-4-attempt-1.md](phase-4-attempt-1.md) |
| 4 – Infrastructure | 2 | 8.6 | bestanden | [phase-4-attempt-2.md](phase-4-attempt-2.md) |
| 4 – Infrastructure (Nachtrag) | 3 | 8.7 | bestanden | [phase-4-attempt-3.md](phase-4-attempt-3.md) |
| 6 – AI | 1 | 8.1 | nicht bestanden | [phase-6-attempt-1.md](phase-6-attempt-1.md) |

## Offene Punkte

**Phase 1 (Stand nach Versuch 2, Note 8.7):** bestanden. Die Befunde P1v2-M1 und P1v2-N1 bis N9
wurden nach dem Review behoben (`64e90b4..4e984b9`) und im Review von Phase 2 (Versuch 1)
nachgeprüft: alle wirksam, die Reviewer-Tests laufen als `crates/core/tests/review_phase1_v2.rs`.
Damit sind auch die Reste von P1-N1 und P1-N8 erledigt (über P1v2-N6 und P1v2-N7). Offen bleibt
nichts.

**Phase 2 (Stand nach Versuch 7, Nachtrag, Note 8.9):** bestanden. Die Befunde aus Versuch 1 bis
5 sind behoben (`2a0d413..0282eeb`, `84cae14..b7503d6`, `a8fa257`, `a5ffbe6`, `6bf841b`), die aus
Versuch 6 mit `7711a03`:

- P2v6-N1: `diffOps` schreibt einen leeren Text auch dort, wo nichts gesetzt war, wie `equal`.
- P2v6-N2: Neben der Ersatzsuche steht der Knopf „Ausschalten“.

Die englischen Details (Pfadfehler, serde-Typnamen) bleiben als dokumentierter Rückfall. Die
Reviewer-Tests aus Versuch 1 bis 6 laufen als `app/tests/review_phase2_v1.rs` bis `_v4.rs` und
`ui/src/review/phase-2-attempt-1.test.ts` bis `-6.test.ts`. Offen (Politur, kein weiterer
Nachtrags-Review nötig):

- Niedrig:
  - In einem neuen Abschnitt oder Eintrag entfernt `prune` einen leeren Text. Das Fenster
    speichert dann nicht den Entwurf. Heute nicht erreichbar (P2v7-N1).
  - Der Knopf „Ausschalten“ hat keinen Test. `settings.md` und `CHANGELOG.md` nennen die
    Nacharbeit nicht (P2v7-N2).
- Reviewer-Tests: `review-tests/phase-2-attempt-7.test.ts` (nach `ui/src/review/`). Der
  `befund_`-Test belegt N1.

**Phase 3 (Stand nach Versuch 5, Nachtrag, Note 9.0):** bestanden. Alle Befunde aus Versuch 1 bis
3 sind behoben, bis auf P3v3-N4 (`681d32f..ebd9475`, `a5ffbe6`, `6bf841b`). Aus Versuch 4 sind
mit `7711a03` behoben:

- P3v4-N1 weitgehend: Eine gelöschte DLL und sicheres Speichern über `*.new` lesen nicht mehr
  neu.
- P3v4-N2 bis auf die englische Formmeldung bei einer Liste nur aus Texten:
  - Kommentar in `everything.rs`,
  - Tests für `same_folder` und den Indexierungshinweis,
  - Warnung `vault-duplicate`,
  - Live-Tests verlangen Treffer.

P3v3-N4 (quadratische Reparaturschleife, ~1 s für 2000 kaputte Einträge) bleibt bewusst offen.
Sie sollte beim nächsten Umbau von `load_tolerant` erledigt werden. Die Reviewer-Tests aus
Versuch 1 bis 4 laufen als `app/tests/review_phase3_v1.rs` bis `_v4.rs` und
`ui/src/review/phase-3-attempt-1.test.ts` bis `-3.test.ts`. Offen (Politur, kein weiterer
Nachtrags-Review nötig):

- Niedrig:
  - SQLite-Journale (`*.db-journal`, `*.sqlite-wal`) und rotierte Protokolle (`app.log.5`) in
    einem zusätzlichen Ordner lassen die Anwendungsliste weiter neu lesen. Die Ordnerregel rät
    an der Endung (P3v5-N1).
  - Kleinigkeiten (N2):
    - `vault-duplicate` hat keinen Test in `scry-config`.
    - Die Normalisierung der Pfade steht doppelt (`validate.rs`, `same_folder`).
    - Der deutsche Text der Warnung ist holprig.
    - `CHANGELOG.md` fehlt die Nacharbeit.
  - Die englische Formmeldung bei einer Liste nur aus Texten (Rest von P3v4-N2) und P3v3-N4
    (siehe oben).
- Reviewer-Tests: `review-tests/phase-3-attempt-5.rs` (nach `app/tests/review_phase3_v5.rs`). Die
  zwei `befund_`-Tests belegen N1.

**Phase 4 (Stand nach Versuch 3, Nachtrag, Note 8.7):** bestanden. Geprüft wurde `7711a03`. Alle
Befunde aus Versuch 1 sind behoben. Aus Versuch 2 sind mit `809bd10` behoben:

- M1 im Kern: Ein einmal fehlgeschlagener Teil wird aus der letzten Inventur übernommen.
- N1, N2, N3 und N5 vollständig.
- N4 teilweise.

Die Reviewer-Tests aus Versuch 1 und 2 laufen als `crates/integrations/tests/review_phase4_v1.rs`,
`_v2.rs` und `ui/src/review/phase-4-attempt-1.test.ts`, `-2.test.ts`. Offen (für einen
Nachtrags-Review):

- Mittel: Übernommene Teile altern nicht (P4v3-M1).
  - Sie werden mit neuem Zeitstempel gespeichert und so ohne Ende weitergereicht.
  - In der Suche erscheinen sie ohne „veraltet“.
  - Bei PBS werden die Gruppen eines ausgehängten Datastores nach `max_backup_age` als
    überfällig gemeldet.
- Niedrig:
  - Der „gewählte Zustand“ eines Datastores wird an Wörtern im ganzen Fehlertext erkannt
    („403“ im Port, „Permission denied“ des Betriebssystems). Echte Störungen gelten so als
    „unbekannt“ (N1).
  - Unter paralleler Last scheitern weiter einzelne Tests; das Verbindungslimit bleibt 4 s
    (N2).
  - Kleinigkeiten (N3):
    - Komodo, PBS und das Auslassen von `refresh` im Hub haben keine eigenen Tests.
    - Bei Kubernetes werden die Eigentümer der Pods vor der Übernahme aufgelöst.
    - Eine Verbindungsprüfung, die über ein Speichern läuft, kann ein altes Ergebnis zeigen.
    - Komodo prüft den Zustand gegen den Cache.
- Reviewer-Tests: `review-tests/phase-4-attempt-3.rs` (nach
  `crates/integrations/tests/review_phase4_v3.rs`). Die vier `befund_`-Tests belegen M1 (drei)
  und N1.

**Phase 6 (Stand nach Versuch 1, Note 8.1):** nicht bestanden. Geprüft wurde `7f46027`. Offen:

- Hoch: Antworten können Bilder nachladen und das Launcher-Fenster navigieren (P6-H1).
  `renderMarkdown` lässt SVG durch (`<image>`, `<feImage>`, SVG-`<a href>`) und dazu
  `background`-Attribute. Die CSP erlaubt `img-src https:`, eine Navigationssperre gibt es
  nicht. Die Doku verspricht „no images; links … open nothing“.
- Mittel:
  - Codex kann im Sandbox-Modus `read-only` alle Dateien des Nutzers lesen, auch Schlüssel und
    Anmeldedateien anderer Programme. Das Gelesene geht an den Anbieter; die Doku nennt die
    Folge nicht (M1).
  - Eine abgelehnte Rückfrage verschiebt die Zuordnung der Züge in der Oberfläche: Die Antwort
    erscheint unter der falschen Frage, der Spinner läuft ohne Ende (M2).
  - Codex lädt die Ausführungsregeln des Nutzers, `--ignore-rules` fehlt (M3).
- Niedrig:
  - Claude Code ohne `--no-chrome`; Hooks und Plugins des Nutzers laufen mit (N1).
  - Der Arbeitsordner der Sitzung wird nicht festgehalten (N2).
  - Fehler werden an Teilwörtern erkannt (N3).
  - Die vorige Antwort blitzt unter einer neuen Rückfrage auf (N4).
  - Wettlauf zwischen Start und Job-Zuordnung (N5).
  - Kleinigkeiten in Ablauf und Doku (N6).
- Reviewer-Tests: `review-tests/phase-6-attempt-1.rs` (nach `crates/ai/tests/review_phase6_v1.rs`)
  und `review-tests/phase-6-attempt-1.test.ts` (nach `ui/src/review/phase-6-attempt-1.test.ts`).
  Die zehn `befund_`-Tests belegen H1 (drei), M2 (zwei), M3, N1, N2, N3 und N4.

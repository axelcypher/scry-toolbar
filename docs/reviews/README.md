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
| 3 – Local sources | 1 | 7.5 | nicht bestanden | [phase-3-attempt-1.md](phase-3-attempt-1.md) |
| 3 – Local sources | 2 | 8.7 | bestanden | [phase-3-attempt-2.md](phase-3-attempt-2.md) |
| 3 – Local sources (Nachtrag) | 3 | 8.9 | bestanden | [phase-3-attempt-3.md](phase-3-attempt-3.md) |
| 3 – Local sources (Nachtrag) | 4 | 8.9 | bestanden | [phase-3-attempt-4.md](phase-3-attempt-4.md) |
| 4 – Infrastructure | 1 | 8.0 | nicht bestanden | [phase-4-attempt-1.md](phase-4-attempt-1.md) |
| 4 – Infrastructure | 2 | 8.6 | bestanden | [phase-4-attempt-2.md](phase-4-attempt-2.md) |
| 5 – Network, home and services | 1 | 8.2 | nicht bestanden | [phase-5-attempt-1.md](phase-5-attempt-1.md) |

## Offene Punkte

**Phase 1 (Stand nach Versuch 2, Note 8.7):** bestanden. Die Befunde P1v2-M1 und P1v2-N1 bis N9
wurden nach dem Review behoben (`64e90b4..4e984b9`) und im Review von Phase 2 (Versuch 1)
nachgeprüft: alle wirksam, die Reviewer-Tests laufen als `crates/core/tests/review_phase1_v2.rs`.
Damit sind auch die Reste von P1-N1 und P1-N8 erledigt (über P1v2-N6 und P1v2-N7). Offen bleibt
nichts.

**Phase 2 (Stand nach Versuch 6, Nachtrag, Note 8.9):** bestanden. Die Befunde aus Versuch 1 bis
4 sind behoben (`2a0d413..0282eeb`, `84cae14..b7503d6`, `a8fa257`, `a5ffbe6`), die aus Versuch 5
mit `6bf841b`: P2v5-M1 und N1 vollständig (der Knopf „Voreinstellung „g““ wirkt auch bei
`fallback = ""`, das Feld zeigt danach die Voreinstellung). Die englischen Details (Pfadfehler,
serde-Typnamen) bleiben als dokumentierter Rückfall. Die Reviewer-Tests aus Versuch 1 bis 5 laufen
als `app/tests/review_phase2_v1.rs` bis `_v4.rs` und `ui/src/review/phase-2-attempt-1.test.ts` bis
`-5.test.ts`. Offen (Politur, kein weiterer Nachtrags-Review nötig):

- Niedrig:
  - `equal` und `diffOps` sind sich bei einem leeren Text, wo nichts gesetzt war, uneinig
    (ungespeichert ohne Operation). Über die Oberfläche ist das heute nicht erreichbar (P2v6-N1).
  - Nach dem Klick auf „Voreinstellung“ führt der Weg zurück zu „aus“ nur über eine zweite
    Eingabe (P2v6-N2).
- Reviewer-Tests: `review-tests/phase-2-attempt-6.test.ts` (nach `ui/src/review/`). Der
  `befund_`-Test belegt N1.

**Phase 3 (Stand nach Versuch 4, Nachtrag, Note 8.9):** bestanden. Alle Befunde aus Versuch 1
(`681d32f..ebd9475`) und Versuch 2 (`a5ffbe6`) sind behoben. Aus Versuch 3 sind P3v3-N1 bis N3
vollständig und N5 weitgehend behoben (`6bf841b`). Der Live-Test gegen ein echtes Everything läuft
jetzt und besteht, damit ist auch der Rest von P3v2-N5 erledigt. P3v3-N4 (quadratische
Reparaturschleife, ~1 s für 2000 kaputte Einträge) bleibt bewusst offen; das ist vertretbar und
sollte beim nächsten Umbau von `load_tolerant` erledigt werden. Die Reviewer-Tests aus Versuch 1
bis 3 laufen als `app/tests/review_phase3_v1.rs` bis `_v3.rs` und
`ui/src/review/phase-3-attempt-1.test.ts` bis `-3.test.ts`. Offen (Politur, kein weiterer
Nachtrags-Review nötig):

- Niedrig:
  - Gelöschte oder umbenannte Dateien mit einer Endung außerhalb von `noise` (eine DLL, sicheres
    Speichern über `*.new`) lassen die Anwendungsliste wieder neu lesen. Das nimmt einen Teil
    von P3v2-N4 zurück (P3v4-N1).
  - Kleinigkeiten (N2):
    - Der Kommentar in `everything.rs:278` sagt noch „not guessable“.
    - `same_folder` und der Hinweis „werden noch indexiert“ haben keinen eigenen Test.
    - Ein doppelter Vault wird ohne Warnung zusammengelegt.
    - Bei einer Liste nur aus Texten kommt eine englische Formmeldung.
    - Die eingebauten Live-Tests bestünden auch mit einer leeren Antwort.
  - P3v3-N4 (siehe oben).
- Reviewer-Tests: `review-tests/phase-3-attempt-4.rs` (nach `app/tests/review_phase3_v4.rs`). Die
  zwei `befund_`-Tests belegen N1.

**Phase 4 (Stand nach Versuch 2, Note 8.6):** bestanden. Geprüft wurde `601bb35`. Alle Befunde
aus Versuch 1 sind behoben (`3ca8d9b`, `4a9a6e0`, `63dd73e`, `bcdf967`): H1, M1–M3 und N1–N9
vollständig, N10 weitgehend. Die Reviewer-Tests aus Versuch 1 laufen als
`crates/integrations/tests/review_phase4_v1.rs` und `ui/src/review/phase-4-attempt-1.test.ts`.
Offen (für einen Nachtrags-Review):

- Mittel: Ein einzelner fehlgeschlagener Listenabruf (Kubernetes-Pods, Komodo-Stacks,
  PBS-Gruppen eines Datastores) lässt bestätigte Störungen dieser Liste sofort verschwinden,
  samt Historie; danach brauchen sie wieder zwei Abfragen (P4v2-M1).
- Niedrig:
  - Prüfungen „unbekannt“ zählen in Statuszeile und Tray als „noch ohne Antwort“; `!` meldet
    dabei „Alles in Ordnung“ (N1).
  - „Verbindung prüfen“ zeigt nach Ändern und Speichern wieder das alte Ergebnis (N2).
  - Ein ausgehängter PBS-Wechseldatenträger ist dauerhaft „gestört“ (N3).
  - Wiremock-Tests scheitern unter paralleler Last (Zeitlimits gegen 127.0.0.1, genaue
    Anfragezählung) (N4).
  - Kleinigkeiten (N5): Fehler- und Warteeinträge erscheinen bei jedem `! text`; die Rückfrage
    vor „Deploy“ folgt dem angezeigten Zustand; `refresh` während einer Abfrage löst eine
    zweite aus; `! *` fehlt in der Doku.
- Reviewer-Tests: `review-tests/phase-4-attempt-2.rs` (nach
  `crates/integrations/tests/review_phase4_v2.rs`) und `review-tests/phase-4-attempt-2.test.ts`
  (nach `ui/src/review/`). Die `befund_`-Tests belegen M1, N1 und N2.

**Phase 5 (Stand nach Versuch 1, Note 8.2):** nicht bestanden. Geprüft wurde `601bd89`. Alle
zehn Systeme sind mit Suche, Aktionen und Status da; die Prüfläufe sind grün. Offen:

- Hoch: Ein abgelehntes DSM-Passwort wird bei jeder Suche und Abfrage erneut gesendet. DSMs
  „Auto Block“ kann damit die Adresse des Rechners sperren (P5-H1).
- Mittel:
  - Home Assistant, OPNsense, UniFi, Synology und Vault leeren in `poll` den Such-Cache (keine
    letzte Liste, kein „stale“). Home Assistant, OPNsense und UniFi fragen im Status dreimal;
    die Doku sagt das Gegenteil (P5-M1).
  - Teilausfälle verlieren ihre letzte Antwort (authentik, Uptime Kuma, Traefik, Gitea/GitHub)
    oder lassen die ganze Abfrage scheitern (OPNsense, UniFi, Synology) (P5-M2).
- Niedrig:
  - Türen und Fenster in Home Assistant gelten bei „aus“ als ausgefallen (N1).
  - Eine verneinte Klammer in einer Traefik-Regel ergibt trotzdem eine Adresse (N2).
  - Das sekundäre GitHub-Limit ohne Header gilt als fehlendes Recht (N3).
  - Doku: „repairs“, UniFi selbst gehostet, doppelter Abschnitt in `SECURITY.md`, Modellname in
    den Commit-Zeilen (N4).
  - Last der Statusabfragen (N5).
  - Traefik-Router neben dem Dienstkatalog statt darin (N6).
- Reviewer-Tests: `review-tests/phase-5-attempt-1.rs` (nach
  `crates/integrations/tests/review_phase5_v1.rs`). Die 12 `befund_`-Tests belegen H1, M1, M2
  und N1–N3.

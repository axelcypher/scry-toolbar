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
| 3 – Local sources (Nachtrag) | 6 | 8.9 | bestanden | [phase-3-attempt-6.md](phase-3-attempt-6.md) |
| 4 – Infrastructure | 1 | 8.0 | nicht bestanden | [phase-4-attempt-1.md](phase-4-attempt-1.md) |
| 4 – Infrastructure | 2 | 8.6 | bestanden | [phase-4-attempt-2.md](phase-4-attempt-2.md) |
| 4 – Infrastructure (Nachtrag) | 3 | 8.7 | bestanden | [phase-4-attempt-3.md](phase-4-attempt-3.md) |
| 4 – Infrastructure (Nachtrag) | 4 | 8.9 | bestanden | [phase-4-attempt-4.md](phase-4-attempt-4.md) |
| 5 – Network, home and services | 1 | 8.2 | nicht bestanden | [phase-5-attempt-1.md](phase-5-attempt-1.md) |
| 5 – Network, home and services | 2 | 8.6 | bestanden | [phase-5-attempt-2.md](phase-5-attempt-2.md) |
| 6 – AI | 1 | 8.1 | nicht bestanden | [phase-6-attempt-1.md](phase-6-attempt-1.md) |
| 6 – AI | 2 | 8.6 | bestanden | [phase-6-attempt-2.md](phase-6-attempt-2.md) |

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

**Phase 3 (Stand nach Versuch 6, Nachtrag, Note 8.9):** bestanden. Geprüft wurde `fd6d123` auf
`898d2d6`:

- Everything fragt ohne `SMTO_ABORTIFHUNG`. Ein hängendes Everything kostet jetzt das Limit
  der Abfrage (2 s), ohne Stau; das ist gemessen und vertretbar.
- Die zwei Live-Tests laufen nur mit `--ignored`. Im ersten Lauf waren sie rot, weil Everything
  den Build-Ordner einarbeitete; im zweiten waren sie grün.

Die Befunde aus Versuch 1 bis 3 sind behoben, bis auf P3v3-N4 (`681d32f..ebd9475`, `a5ffbe6`,
`6bf841b`), die aus Versuch 4 weitgehend mit `7711a03`. Die Reviewer-Tests aus Versuch 1 bis 4
laufen als `app/tests/review_phase3_v1.rs` bis `_v4.rs` und
`ui/src/review/phase-3-attempt-1.test.ts` bis `-3.test.ts`. Offen (Politur, kein weiterer Nachtrags-Review nötig):

- Niedrig:
  - Everything (P3v6-N1):
    - Der Thread wartet bis zum doppelten Limit (Senden, dann Antwort).
    - Das Limit von 2 s liegt über dem Suchlimit der Engine (1,5 s).
    - Läuft Everything, prüft kein normaler Lauf die IPC Ende zu Ende: Der Fake-Test
      überspringt sich, die Live-Tests sind ignoriert. Eine eigene Instanz über
      `set_instance` löst das.
    - `CHANGELOG.md` fehlt die Änderung.
  - SQLite-Journale (`*.db-journal`, `*.sqlite-wal`) und rotierte Protokolle (`app.log.5`) in
    einem zusätzlichen Ordner lassen die Anwendungsliste weiter neu lesen (P3v5-N1).
  - Kleinigkeiten aus Versuch 5 (P3v5-N2):
    - `vault-duplicate` hat keinen Test in `scry-config`.
    - Die Normalisierung der Pfade steht doppelt.
    - Der Text der Warnung ist holprig.
    - `CHANGELOG.md` fehlt die Nacharbeit.
  - Die englische Formmeldung bei einer Liste nur aus Texten (Rest von P3v4-N2) und P3v3-N4
    (quadratische Reparaturschleife, beim nächsten Umbau von `load_tolerant`).
- Reviewer-Tests:
  - `review-tests/phase-3-attempt-5.rs` (nach `app/tests/review_phase3_v5.rs`); die zwei
    `befund_`-Tests belegen P3v5-N1.
  - `review-tests/phase-3-attempt-6.rs` (nach `crates/win/tests/review_phase3_v6.rs`): drei
    bestehende Tests zum hängenden Everything, einer davon live und ignoriert.

**Phase 4 (Stand nach Versuch 4, Nachtrag, Note 8.9):** bestanden. Geprüft wurde `495c6b1` auf
`898d2d6`. Alle Befunde aus Versuch 1 und 2 sind behoben. Aus Versuch 3 sind behoben:

- P4v3-M1: Übernommene Teile behalten die Zeit ihrer letzten Antwort (`AnsweredParts`), enden
  nach zehnmal der Cache-Zeit und tragen in der Suche „stale“. PBS beurteilt Gruppen gewählter
  Datastores nicht.
- P4v3-N1: Gewählte Zustände erkennt PBS nur an HTTP 403 oder an der eigenen Meldung.
- P4v3-N3 teilweise: Die Pod-Eigentümer werden nach der Übernahme aufgelöst, die fehlenden
  Tests decken die übernommenen Reviewer-Tests ab.

Die Reviewer-Tests aus Versuch 1 bis 3 laufen als `crates/integrations/tests/review_phase4_v1.rs`
bis `_v3.rs` und `ui/src/review/phase-4-attempt-1.test.ts`, `-2.test.ts`. Offen (Politur, kein
weiterer Nachtrags-Review nötig):

- Niedrig:
  - Unter paralleler Last können einzelne Tests scheitern; das Verbindungslimit bleibt 4 s
    (P4v3-N2). Im Lauf dieser Runde gab es keinen Ausfall.
  - Eine Verbindungsprüfung, die über ein Speichern läuft, kann ein altes Ergebnis zeigen.
    Komodo prüft den Zustand vor einer Aktion gegen den Cache, der jetzt höchstens 150 s alt
    ist (Rest von P4v3-N3).
  - Die späte Auflösung der Eigentümer und die Zeitgrenze in Kubernetes, Komodo und PBS haben
    keine eigenen Unit-Tests. Die Teile heißen in `AnsweredParts` freie Texte (P4v4-N1).
- Reviewer-Tests: `review-tests/phase-4-attempt-4.rs` (nach
  `crates/integrations/tests/review_phase4_v4.rs`): vier bestehende Tests (PBS: Grenze, „stale“,
  403, andere Fehler; Kubernetes: Eigentümer nach der Übernahme).

**Phase 5 (Stand nach Versuch 2, Note 8.6):** bestanden. Geprüft wurde `898d2d6`. Alle Befunde
aus Versuch 1 sind behoben (`75af24d`, `479bdd2`, `de35b27`, `ade9d9f`):

- H1: `SignInGuard` für DSM und Home Assistant, 1 min bis 30 min, neues Secret sofort.
- M1: alle zehn Module mit `clients`, `get_fresh` und „stale“.
- M2: Teilausfälle mit `AnsweredParts` und Zeitgrenze.
- N1–N6.

Die Reviewer-Tests aus Versuch 1 laufen als `crates/integrations/tests/review_phase5_v1.rs`, dazu
die Hub-Tests `tests/partial_failures.rs`. Offen (vor dem nächsten Release):

- Mittel:
  - Home Assistant wertet die 401 des Bereichs-Templates, die jeder Nicht-Administrator
    bekommt, als abgelehntes Token (P5v2-M1). Nach jedem Neuladen der Bereiche (alle 5 min)
    scheitern Suche, Aktionen und Status eine Minute lang. Der Hub meldet dann eine Störung,
    und das bei genau der Einrichtung, die die Doku empfiehlt.
  - OPNsense, UniFi, authentik, Traefik, Gitea und GitHub senden einen abgelehnten Schlüssel
    bei jeder Suche erneut, weil `Cache::get` sich keinen Fehlschlag merkt (P5v2-M2). Belegt
    sind 6 Anfragen in 6 Suchen bei GitHub und 12 bei Traefik. Das riskiert GitHubs „failed
    login limit“ und Sperren durch CrowdSec oder fail2ban.
- Niedrig (P5v2-N1):
  - Die Markierung „stale“ schießt bei OPNsense und UniFi über.
  - Der Guard-Text sagt auch bei einem Token „Passwort“.
  - Gleichzeitige Versuche nach der Wartezeit verdoppeln den Rückzug mehrfach.
  - Die Grenzen für Listen und Urteile sind uneinheitlich (GitHub-Urteile bis 50 min).
- Reviewer-Tests: `review-tests/phase-5-attempt-2.rs` (nach
  `crates/integrations/tests/review_phase5_v2.rs`). Die drei `befund_`-Tests belegen M1 und M2.

Nachtrag ohne Review (2026-10-16): P5v2-M1, M2 und N1 sowie P4v4-N1, P4v3-N2, der Rest von
P4v3-N3 (Verbindungsprüfung nach dem Speichern) und P3v6-N1 sind in `bb87c80`, `e859e29` und
`20d2223` behoben, die Reviewer-Tests übernommen. Der Nachtrags-Review dazu ist auf Wunsch des
Auftraggebers zurückgestellt. Offen bleibt: Komodo prüft Aktionen gegen den Cache; die Module
aus Phase 4 mit Zugangsdaten nutzen `SignInGuard` noch nicht.

**Phase 6 (Stand nach Versuch 2, Note 8.6):** bestanden. Geprüft wurde `4448dc4`. Die Befunde aus
Versuch 1 sind mit `7188215` und `4448dc4` behoben: H1, M2, M3 und N1 bis N6 vollständig, M1
teilweise. Die Reviewer-Tests aus Versuch 1 laufen als `crates/ai/tests/review_phase6_v1.rs` und
`ui/src/review/phase-6-attempt-1.test.ts`. Offen (für einen Nachtrags-Review):

- Mittel: „Codex liest ab Werk keine Dateien“ ist nicht belegt (P6v2-M1).
  - `unified_exec` bleibt in codex-cli 0.160.1 trotz Abschaltung an, alle mitgelieferten
    Modelle nutzen es als Shell-Typ. Ob `shell_tool=false` das Befehlswerkzeug entfernt, zeigt
    nur ein echter Lauf.
  - Scry übersieht `command_execution`-Ereignisse; eine Sicherung, die den Lauf beendet, fehlt.
  - `SECURITY.md`, `configuration.md`, Schema, Feldhilfe, Warnung der Einstellungsseite und
    `CHANGELOG.md` nennen `unified_exec` „off“ bzw. versprechen „no shell and no file access“.
- Niedrig: Web-Icons (P6v2-N1).
  - Der Abruf liest bis 16 MiB, bevor die Grenze von 1 MiB greift.
  - Gleichzeitige Abrufe desselben Icons laufen doppelt.
  - Umleitungen auf andere Hosts folgt der Abruf nicht; das ist nicht dokumentiert.
  - Der Abrufweg hat keine Tests.
- Reviewer-Tests: `review-tests/phase-6-attempt-2.rs` (nach `crates/ai/tests/review_phase6_v2.rs`)
  und `review-tests/phase-6-attempt-2.test.ts` (nach `ui/src/review/phase-6-attempt-2.test.ts`).
  Der `befund_`-Test belegt M1.

Nachtrag ohne Review (2026-10-16): Zu P6v2-M1 beendet Scry einen Codex-Lauf ohne
`ai.codex_read_files` sofort, wenn ein `command_execution`, `file_change` oder `mcp_tool_call`
beginnt (Fehlercode `tool-used`); die Doku verspricht keinen sicheren Ausschluss mehr. Die
Reviewer-Tests aus Versuch 2 sind übernommen. Offen: ein echter Lauf (wirkt `shell_tool=false`,
bleibt die Anmeldung im `--safe-mode`), P6v2-N1 (Web-Icons), der Nachtrags-Review.

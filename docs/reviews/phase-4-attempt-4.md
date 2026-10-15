# Review Phase 4 – Infrastructure (Versuch 4, Nachtrag)

**Note: 8.9 / 10** — BESTANDEN (Schwelle 8.5)

Geprüfter Stand: Branch `phase-5`, Commit `898d2d6` (Worktree `scry-p5`). Gegenstand ist die
Nacharbeit `495c6b1` („Phase 4 follow-up: carried-over parts age, PBS chosen states strict“) zu
den offenen Befunden aus Versuch 3 (Commit `7711a03`, Note 8.7, Bericht
[phase-4-attempt-3.md](phase-4-attempt-3.md)):

- `crates/integrations/src/common.rs`: `AnsweredParts`, `Cache::max_age`, `mark_stale_one`;
- `kubernetes.rs`, `komodo.rs`, `pbs.rs`;
- der übernommene Reviewer-Test `crates/integrations/tests/review_phase4_v3.rs`;
- `docs/integrations.md`, `CHANGELOG.md`.

Die Phase-5-Teile desselben Stands prüft [phase-5-attempt-2.md](phase-5-attempt-2.md).

## Zusammenfassung

- **P4v3-M1:** behoben. Jedes Inventar führt in `AnsweredParts` mit, wann der Server für jeden
  Teil zuletzt wirklich geantwortet hat:
  - bei Kubernetes je Liste und Namespace (`pods@apps`),
  - bei Komodo je Liste,
  - bei PBS je Datastore.

  Ein übernommener Teil behält diesen Zeitpunkt. Erneutes Übernehmen macht ihn also nicht
  jünger, und nach zehnmal der Cache-Zeit bleibt nur die Lücke. Ergebnisse übernommener Teile
  tragen in der Suche „stale“. PBS beurteilt die Gruppen eines Datastores in einem gewählten
  Zustand nicht mehr, also werden alte Gruppen eines ausgehängten Wechseldatenträgers nicht
  „überfällig“. Die drei früheren `befund_`-Tests bestehen ohne Präfix. Meine Gegenproben
  bestehen auch:
  - Die Gruppen eines dauerhaft gestörten Datastores bleiben bis 200 s stehen, „stale“ in der
    Suche, und sind ab 300 s weg.
  - Der Datastore selbst bleibt dabei „down“.
- **P4v3-N1:** behoben. Ein gewählter Zustand wird nur noch an der Fehlerart (HTTP 403) oder an
  der Meldung des Servers erkannt („is not mounted“, „maintenance“), nicht mehr am ganzen
  Fehlertext. Gegenproben bestehen: Ein Port mit „403“ und ein Chunk-Store mit „Permission
  denied“ sind „down“, ebenso eine 400 „parameter verification failed“. Eine 403 auf einen
  Datastore ist „unknown“, und seine alten Gruppen zählen nicht.
- **P4v3-N3:** teilweise behoben.
  - Die Eigentümer der Pods werden nach der Übernahme aufgelöst. Meine Gegenprobe: Ein neuer Pod
    zeigt „Deployment web“ aus der übernommenen Liste. Das Deployment ist „stale“, der Pod
    nicht.
  - Die fehlenden Tests für Komodo, PBS und das Auslassen von `refresh` decken jetzt die
    übernommenen Reviewer-Tests ab.
  - Offen bleiben die Verbindungsprüfung, die über ein Speichern läuft, und Komodos Prüfung des
    Zustands gegen den Cache.
- **P4v3-N2:** unverändert (`connect_timeout` 4 s). Der vollständige Lauf war diesmal ohne
  Ausreißer grün; ein Lasttest wurde nicht wiederholt.

Neue Befunde gibt es nur als Kleinigkeiten.

## Prüfläufe

Gemeinsame Läufe mit den Reviews zu Phase 3 und 5 auf dem Stand `898d2d6`, Werkzeuge aus
`%USERPROFILE%\.cargo\bin`, `CARGO_TARGET_DIR` unter `%TEMP%\scry-target-p5`; ein zweiter
Reviewer baute gleichzeitig in `scry-p6`.

| Prüfung | Ergebnis |
|---|---|
| `cargo fmt --all -- --check` | grün |
| `cargo clippy --workspace --all-targets -- -D warnings` | grün |
| `cargo test --workspace` | grün im ersten Lauf: 726 bestanden, 11 ignoriert, 0 fehlgeschlagen. Darunter `scry-integrations` 197 Unit-Tests (mit `carried_parts_keep_the_time_of_their_last_answer`), `review_phase4_v1` 13, `_v2` 7, `_v3` 8, `scry-status` 12. |
| `ui/`: `npm run check` | grün (0 Fehler, 0 Warnungen) |
| `ui/`: `npm test` | grün: 24 Dateien, 182 Tests |

**Reviewer-Tests am Zielort:** `review-tests/phase-4-attempt-4.rs` als
`crates/integrations/tests/review_phase4_v4.rs`: 4 bestanden, kein `befund_`-Test. `rustfmt`
und `cargo clippy -p scry-integrations --test review_phase4_v4 -- -D warnings` sind sauber. Die
Kopie ist wieder entfernt.

**Kein Probestart.** Kein echtes System wurde angesprochen; alle Server waren Wiremock-Instanzen
auf `127.0.0.1`.

## Status früherer Befunde

| Befund | Status | Nachweis |
|---|---|---|
| P4v3-M1 Übernommene Teile altern nicht | behoben | `common.rs:389-442` (`AnsweredParts::carry` übernimmt den alten Zeitpunkt, Grenze `Cache::max_age`). Kubernetes: `kubernetes.rs:782-813` (`carry_over` mit `part_key`), `:815-820` (`carried`); Komodo: `carry_over` mit Grenze, `mark` je Liste in der Suche; PBS: `pbs.rs:329-358` (Übernahme nur innerhalb der Grenze), `:811-823` (Gruppen gewählter Datastores nicht beurteilt), „stale“ in der Suche. Unit-Test `carried_parts_keep_the_time_of_their_last_answer` (angehaltene Uhr). Übernommene Tests: Pod nach 400 s weg, Stacks „stale“, keine Überfälligkeit aus der alten Liste. v4: PBS-Gruppen enden nach 300 s und sind bis dahin „stale“. |
| P4v3-N1 Gewählter Zustand an Wörtern im Text | behoben | `pbs.rs:95-115` (`chosen_message` nur auf der Meldung des Servers, `chosen_state` nur bei 403 oder 4xx mit PBS-Meldung); `:317` (Fehler der Nutzungsabfrage), `:342` (Fehler der Gruppen). Unit-Tests `pbs.rs:1229`, `:1279`. Übernommener Test (Port mit „403“, Chunk-Store) besteht ohne Präfix. v4: 403 „unknown“ und nicht beurteilt, 400 ohne PBS-Meldung und 500 „Permission denied“ „down“. |
| P4v3-N2 Verbindungslimit 4 s in Tests | offen | `crates/net/src/client.rs:80` unverändert; nur Rohsocket-Tests setzen 30 s (`client.rs:760`). Kein Ausfall im vollständigen Lauf; nicht unter künstlicher Last wiederholt. |
| P4v3-N3 Tests für Komodo, PBS, Hub | behoben (über Reviewer-Tests) | `review_phase4_v3.rs`: `komodo_keeps_the_stacks_of_a_list_that_failed_once`, `pbs_a_datastore_that_fails_once_keeps_its_overdue_group`, `refresh_during_a_poll_does_not_start_another_one`. Eigene Unit-Tests in `komodo.rs`/`pbs.rs` zur Übernahme gibt es weiter nicht. |
| P4v3-N3 Eigentümer vor der Übernahme | behoben | `kubernetes.rs:1084-1088` (`resolve_owners` nach `carry_over`). Ohne eigenen Test; v4-Gegenprobe besteht. |
| P4v3-N3 Prüfung über ein Speichern | offen | `ui/src/settings/pages/Integrations.svelte:101-109` unverändert: Ein Ergebnis, das nach dem Speichern eintrifft, wird wieder eingetragen. |
| P4v3-N3 Komodo prüft gegen den Cache | offen, entschärft | `komodo.rs:970-989` vergleicht weiter mit `inventory()`. Weil übernommene Listen jetzt nach 150 s enden, ist der Vergleichsstand höchstens so alt. |
| P4v3-N4 (Versuch 2) Tests unter Last | siehe N2 | – |

## Bewertung nach Kriterien

| Kriterium | Gewicht | Teilnote | Begründung |
|---|---|---|---|
| Korrektheit & Robustheit | 30 % | 8.9 | Übernommene Teile sind zeitlich begrenzt, als „stale“ erkennbar und erzeugen keine falschen Überfälligkeiten mehr. Gewählte Zustände werden streng erkannt, echte Störungen eines Datastores sind wieder „down“. Neue Pods zeigen ihr Deployment. Rest: Komodo prüft den Zustand gegen den Cache (bis 150 s alt). |
| Feature-Vollständigkeit | 20 % | 9.0 | Alle zugesagten Nacharbeiten sind da. |
| Sicherheit | 15 % | 9.1 | Unverändert gut. Die Absicherung der Komodo-Aktionen gilt jetzt gegen einen begrenzt alten Stand. |
| Testqualität & Abdeckung | 15 % | 8.6 | `AnsweredParts` hat einen sauberen Unit-Test mit angehaltener Uhr, die Reviewer-Tests aus Versuch 3 sind übernommen, PBS hat Unit-Tests für 403. Lücken: Die Zeitgrenze und die Markierung „stale“ in Kubernetes, Komodo und PBS sind nur über Reviewer-Tests belegt. Für die späte Auflösung der Eigentümer gibt es keinen Test. N2 bleibt. |
| Codequalität & Architektur | 10 % | 8.9 | Ein Baustein für alle Module statt Zeitstempel je Modul. `chosen_state` entscheidet über `NetError` statt über Text. Die Kommentare stimmen jetzt mit dem Verhalten überein. Klein: Die Schlüssel der Teile sind Texte (`"ListStacks"`, `"pods@apps"`); ein Tippfehler fiele nicht auf. |
| Dokumentation | 10 % | 8.9 | `integrations.md` nennt Grenze und „stale“ sowie die strenge Erkennung gewählter Zustände bei PBS. `CHANGELOG.md` ist nachgezogen. |

**Rechnung:** 0.30 · 8.9 + 0.20 · 9.0 + 0.15 · 9.1 + 0.15 · 8.6 + 0.10 · 8.9 + 0.10 · 8.9
= 2.670 + 1.800 + 1.365 + 1.290 + 0.890 + 0.890 = **8.905 → 8.9**

## Neue Befunde

### Hoch

Keine.

### Mittel

Keine.

### Niedrig

#### P4v4-N1 – Kleinigkeiten

- **Tests im Produktcode:**
  - Die späte Auflösung der Eigentümer (`kubernetes.rs:1084-1088`) hat keinen Test.
  - Die Zeitgrenze übernommener Teile ist nur über `common.rs` (Unit-Test) und die
    Reviewer-Tests belegt, nicht in `kubernetes.rs`, `komodo.rs` und `pbs.rs` selbst.
  - Meine vier Tests decken PBS (Grenze, „stale“, 403, andere Fehler) und Kubernetes
    (Eigentümer nach der Übernahme) ab und können übernommen werden.
- **Schlüssel als Texte:** Die Teile heißen in `AnsweredParts` frei gewählte Texte
  (`komodo.rs` `"ListServers"` usw., `kubernetes.rs` `part_key`). Ein abweichender Text bei
  `answered` und `is_carried` würde die Markierung „stale“ stumm verlieren. Eine kleine
  Aufzählung je Modul wäre robuster.
- **Reste aus Versuch 3:** P4v3-N2 und die zwei offenen Punkte aus N3 (Prüfung über ein
  Speichern, Komodo gegen den Cache), siehe oben.

## Was für 8.5 fehlt

Nichts: Die Phase ist mit 8.9 bestanden. Für einen weiteren Nachtrags-Review lohnt kein Befund.
Mit der nächsten Arbeit an den Modulen:

1. Die Reviewer-Tests dieser Runde übernehmen (Eigentümer nach der Übernahme, PBS-Grenzen).
2. P4v3-N2: das Verbindungslimit in den Tests anheben.
3. Die Reste aus N3 erledigen.

## Reviewer-Tests

- `review-tests/phase-4-attempt-4.rs`, gehört nach
  `crates/integrations/tests/review_phase4_v4.rs` (nur Abhängigkeiten von `scry-integrations`):
  4 Tests, alle bestehen.
  - `pbs_carried_groups_end_after_their_time_limit_and_are_stale_until_then`
  - `pbs_a_datastore_without_rights_is_unknown_and_its_old_groups_are_not_judged`
  - `pbs_other_errors_of_a_datastore_are_down` (400 ohne PBS-Meldung, 500 „Permission denied“)
  - `kubernetes_a_new_pod_shows_the_deployment_of_a_carried_list`
- Ausgeführt als vorübergehende Kopie am Zielort, die wieder entfernt ist. Eine
  Oberflächen-Testdatei gibt es nicht; die Oberfläche ist in dieser Nacharbeit unverändert.

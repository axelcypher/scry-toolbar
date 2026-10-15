# Review Phase 4 – Infrastructure (Versuch 3, Nachtrag)

**Note: 8.7 / 10** — BESTANDEN (Schwelle 8.5)

Geprüfter Stand: Branch `phase-4`, Commit `7711a03`. Gegenstand ist die Nacharbeit `809bd10`
(„Phase 4 follow-up: failed parts keep their last answer, unknown states, re-checked deploys“) zu
den offenen Befunden aus Versuch 2 (Commit `601bb35`, Note 8.6, Bericht
[phase-4-attempt-2.md](phase-4-attempt-2.md)), dazu die übernommenen Reviewer-Tests
`crates/integrations/tests/review_phase4_v2.rs` und `ui/src/review/phase-4-attempt-2.test.ts`.
Die Teile von `7711a03`, die Phase 2 und 3 betreffen, prüfen
[phase-2-attempt-7.md](phase-2-attempt-7.md) und [phase-3-attempt-5.md](phase-3-attempt-5.md).

## Zusammenfassung

Alle Befunde aus Versuch 2 sind bearbeitet:

- **P4v2-M1:** im Kern behoben. Fällt ein Teil einmal aus, übernehmen Kubernetes, Komodo und PBS
  ihn aus der letzten Inventur:
  - bei Kubernetes die Pods, Workloads oder Ingresses eines Namespaces,
  - bei Komodo eine der vier Listen,
  - bei PBS die Gruppen eines Datastores.

  Die Lücke wird weiter als Prüfung „unbekannt“ gemeldet. Eine bestätigte Störung verschwindet
  nicht mehr, auch nicht im Hub; der übernommene Test besteht ohne Präfix. Meine Gegenproben für
  Komodo und PBS, die keinen eigenen Unit-Test haben, bestehen ebenfalls.
- **N1:** behoben. `!` listet unbekannte Prüfungen nach den Problemen. Fehler- und Warteeinträge
  folgen dem Suchtext. Die Statuszeile sagt „Homelab: 1 unbekannt“.
- **N2:** behoben. Nach einem Speichern sind die Ergebnisse von „Verbindung prüfen“ weg.
- **N3:** behoben. Ein ausgehängter, gewarteter oder nicht freigegebener Datastore ist
  „unbekannt“. Die Erkennung über Wörter im Fehlertext greift aber zu weit (P4v3-N1).
- **N4:** teilweise behoben. Die Zeitlimits gegen Wiremock sind großzügig. Das Verbindungslimit
  von 4 s bleibt, und unter paralleler Last scheitern weiter einzelne Tests (P4v3-N2).
- **N5:** behoben:
  - Komodo lehnt eine Aktion ab, wenn sie für einen inzwischen gefährlicheren Zustand angeboten
    wurde.
  - Der Hub lässt „jetzt abfragen“ während einer laufenden Abfrage aus; meine Gegenprobe
    besteht.
  - `! *` steht in `integrations.md` und `launcher.md`.

Neu ist ein mittlerer Befund, und zwar in der Behebung von M1 selbst (P4v3-M1). `Cache::last`
verspricht, höchstens zehnmal die Lebensdauer alt zu sein. Der übernommene Teil wird aber mit dem
neuen Inventar gespeichert und bekommt dabei einen frischen Zeitstempel. Solange die übrigen
Listen antworten, wird eine nie wieder gelesene Liste deshalb ohne Ende weitergereicht. Belegt
sind drei Folgen:

- Kubernetes: Ein Pod steht 400 s nach der letzten Antwort seiner Liste noch da (Grenze 150 s).
- Die Suche zeigt übernommene Stacks ohne „veraltet“, mit ihren Aktionen.
- PBS: Die alten Gruppen eines ausgehängten Wechseldatenträgers altern weiter. Nach
  `max_backup_age` meldet „backups“ sie als überfällig. Das widerspricht der Absicht von N3.

Die Phase bleibt abgenommen. M1 sollte aber vor dem nächsten Release begrenzt werden.

## Prüfläufe

Alle Läufe auf dem Stand `7711a03` im Worktree `scry-p4` mit eigenem `target`, Werkzeuge aus
`%USERPROFILE%\.cargo\bin`. Ein zweiter Reviewer baute gleichzeitig in `scry-p5`.

| Prüfung | Ergebnis |
|---|---|
| `cargo fmt --all -- --check` | grün |
| `cargo clippy --workspace --all-targets -- -D warnings` | grün |
| `cargo test --workspace`, 1. Lauf | **rot**: 1 Fehlschlag, `net_non_idempotent_methods_are_sent_exactly_once` (`crates/core/tests/review_phase1.rs:190`, Phase 1). Ursache: „no answer from 127.0.0.1:… within the time limit“, der Server sah keine Verbindung. Das ist der bekannte Aussetzer nach einem Neubau. |
| derselbe Test einzeln, 3 × | grün |
| `cargo test --workspace --no-fail-fast`, 2. Lauf | grün: 584 bestanden, 9 ignoriert, 0 fehlgeschlagen. Darunter `scry-integrations` 88 Unit-Tests, `review_phase4_v1` 13, `review_phase4_v2` 7, `scry-status` 12. Die Everything-Live-Tests liefen gegen das laufende Everything und bestanden. |
| `scry-integrations`-Unit-Tests 6 × gleichzeitig | 3 × grün, 3 × rot mit 4, 2 und 2 Fehlschlägen, siehe P4v3-N2 |
| `ui/`: `npm run check` | grün (4491 Dateien, 0 Fehler, 0 Warnungen) |
| `ui/`: `npm test` | grün: 24 Dateien, 179 Tests (darunter `phase-4-attempt-2.test.ts`) |

**Reviewer-Tests am Zielort:** `review-tests/phase-4-attempt-3.rs` als
`crates/integrations/tests/review_phase4_v3.rs`: 4 bestanden, 4 `befund_`-Tests schlagen
erwartungsgemäß fehl. `rustfmt` und `cargo clippy -p scry-integrations --tests -- -D warnings`
sind mit der Datei sauber. Die Kopie ist wieder entfernt.

**Kein Probestart.** Kein echtes System wurde angesprochen; alle Server waren Wiremock-Instanzen
auf `127.0.0.1`. Statuszeile, `!` und die Einstellungsseite sind über Unit- und
Komponententests geprüft. Ohne erreichbare Systeme hätte ein Start nur Quellen ohne Antwort
gezeigt.

## Status früherer Befunde

| Befund | Status | Nachweis |
|---|---|---|
| P4v2-M1 Ein fehlgeschlagener Listenabruf wirkt wie eine Erholung | im Kern behoben, neue Kehrseite | `crates/integrations/src/common.rs:253-261` (`Cache::last`). Übernahme: `kubernetes.rs:773-797` (`carry_over`) mit dem Aufruf in `:1057-1059`, `komodo.rs:241-251` mit `:561-563`, `pbs.rs:302-315`. Die Lücken bleiben als „unbekannt“. Übernommener Test `a_list_that_fails_once_keeps_its_confirmed_problems` besteht (durch den Hub). v3: Kubernetes, Komodo (`ListStacks` einmal 500, gestörter Stack bleibt `Down`) und PBS (überfällige Gruppe bleibt) bestehen. Doku: `docs/integrations.md:40-41`. Kehrseite: P4v3-M1. |
| P4v2-N1 Unbekannte Prüfungen: Statuszeile und `!` uneinig | behoben | `crates/status/src/provider.rs:152-155` (`!` zeigt alles außer `Ok`), `:136-150` (Fehler- und Warteeinträge ohne feste Relevanz bei Suchtext). `ui/src/lib/i18n.ts:54`, `:117` („{count} unbekannt“). Übernommene Tests (Rust und Oberfläche) bestehen. Für die Relevanz der Fehler- und Warteeinträge gibt es keinen eigenen Test (P4v3-N3). |
| P4v2-N2 Altes Prüfergebnis nach dem Speichern | behoben | `ui/src/settings/pages/Integrations.svelte:52-56` (`$effect` auf `saved` leert `checks`). Übernommener Test besteht ohne Präfix. Rest: Eine Prüfung, die vor dem Speichern beginnt und danach endet, schreibt ihr Ergebnis wieder hinein (`:89-96`, P4v3-N3). |
| P4v2-N3 Ausgehängter Wechseldatenträger dauerhaft „gestört“ | behoben, Erkennung zu weit | `crates/integrations/src/pbs.rs:537-556`. Tests angepasst (`pbs.rs:1047`, `:1186-1196`, `review_phase4_v1.rs:390-396`). Die Erkennung über Wörter im ganzen Fehlertext siehe P4v3-N1. Die Gruppen eines ausgehängten Datastores siehe P4v3-M1. |
| P4v2-N4 Wiremock-Tests unter Last | teilweise behoben | `common.rs:134-146` (`default_timeout` unter `cfg(test)` 60 s), `timeout = "60s"` in den Konfigurationen von `review_phase4_v1.rs` und `_v2.rs`. Die genaue Anfragezählung fällt ohne Wiederholungen nicht mehr aus. Rest: `connect_timeout` 4 s (`crates/net/src/client.rs:80`), siehe P4v3-N2. |
| P4v2-N5 Kleinigkeiten | behoben | Fehler/Warten folgen dem Text (`provider.rs:136-150`). Komodo: der angebotene Zustand geht mit (`komodo.rs:628-634`), `execute` prüft ihn (`:938-948`, Code `state-changed`, Test `komodo.rs:1457-1472`). Hub: `polling` (`hub.rs:57`, `:333-337`, `:376-378`, `:393`), v3-Gegenprobe besteht. Doku: `integrations.md:37-39`, `launcher.md:69`, `:133`. Rest: `execute` vergleicht mit dem Cache (bis 15 s alt) oder einem übernommenen Teil, nicht mit einer frischen Antwort (P4v3-N3). |

## Bewertung nach Kriterien

| Kriterium | Gewicht | Teilnote | Begründung |
|---|---|---|---|
| Korrektheit & Robustheit | 30 % | 8.5 | Bestätigte Störungen überstehen einen einzelnen Fehlschlag in allen drei Modulen, auch durch den Hub. `!`, Statuszeile und Tray sind sich über „unbekannt“ einig. Prüfergebnisse überleben kein Speichern. Ein ausgehängter Datastore ist keine Störung mehr. Komodo fragt bei geändertem Zustand neu. Abzüge: Übernommene Teile altern nicht und erzeugen bei PBS falsche „überfällig“-Meldungen (M1). Echte Störungen eines Datastores können als „unbekannt“ gelten (N1). |
| Feature-Vollständigkeit | 20 % | 9.0 | Alles aus Versuch 2 ist nachgeliefert: Übernahme fehlender Teile, unbekannte Prüfungen in `!`, Neuprüfung vor Komodo-Aktionen, `! *` in der Doku, „jetzt abfragen“ ohne Doppelabfrage. |
| Sicherheit | 15 % | 9.0 | Unverändert gut. Neu ist die Neuprüfung des Zustands vor Komodo-Aktionen, die eine nicht gestellte Rückfrage abfängt. Kleiner Abzug: Bei übernommenen Listen prüft sie gegen einen beliebig alten Zustand (M1, N3). |
| Testqualität & Abdeckung | 15 % | 8.2 | Die Reviewer-Tests aus Versuch 2 sind übernommen und angepasst. Neu sind ein Unit-Test für `state-changed` und die angepassten PBS-Tests. Es fehlen eigene Tests für die Übernahme bei Komodo und PBS, für ihre zeitliche Grenze, für das Auslassen von „jetzt abfragen“ im Hub und für die Relevanz der Fehlereinträge (N3). Unter Last scheitern weiter einzelne Tests (N2). |
| Codequalität & Architektur | 10 % | 8.6 | `carry_over` ist je Modul knapp und lesbar. `Cache::last` passt zu den vorhandenen Bausteinen, und `polling` ist minimal. Abzüge: Der Kommentar an `last` verspricht eine Grenze, die durch `store` nicht gilt (M1). N3 entscheidet über Wörter im ganzen Fehlertext statt über Fehlerart und PBS-Meldung (N1). Das `cfg(test)`-Zeitlimit verbirgt die Voreinstellung der Typen in den Unit-Tests. |
| Dokumentation | 10 % | 8.7 | `! *`, unbekannte Prüfungen in `!` und die Übernahme fehlender Teile sind beschrieben, CHANGELOG ist nachgezogen. Lücke: `integrations.md:40-41` sagt „fails to answer once“, nennt aber keine Grenze, und die Suche markiert übernommene Ergebnisse nicht als „veraltet“, wie es `integrations.md` für alte Ergebnisse sonst beschreibt. |

**Rechnung:** 0.30 · 8.5 + 0.20 · 9.0 + 0.15 · 9.0 + 0.15 · 8.2 + 0.10 · 8.6 + 0.10 · 8.7
= 2.55 + 1.80 + 1.35 + 1.23 + 0.86 + 0.87 = **8.66 → 8.7**

## Neue Befunde

### Hoch

Keine.

### Mittel

#### P4v3-M1 – Übernommene Teile altern nicht

- Datei:Zeile:
  - `crates/integrations/src/common.rs:253-261`: `Cache::last` filtert auf
    „höchstens zehnmal die Lebensdauer alt“.
  - `common.rs:192-196`: `store` speichert das gemischte Inventar mit `Instant::now()`.
  - Übernahme in `kubernetes.rs:1057-1059`, `komodo.rs:561-563`, `pbs.rs:302-315`.
  - Suche: `komodo.rs:914` (`mark_stale` nur bei `Cache::stale`), ebenso in `kubernetes.rs`
    und `pbs.rs`.
- Beschreibung: Der übernommene Teil wird Bestandteil des neuen Inventars und bekommt beim
  Speichern einen neuen Zeitstempel. Bei der nächsten Abfrage liefert `last()` ihn wieder als
  jung. Die Statusabfragen laufen alle 30–60 s, die Grenze beträgt 150–300 s. Eine Liste, die
  dauerhaft scheitert, wird daher unbegrenzt weitergereicht, solange irgendeine andere Liste
  antwortet. Ursachen dafür sind etwa entzogene Rechte auf einen Namespace, eine dauerhaft
  kaputte Komodo-Liste oder ein ausgehängter Datastore. Erst ein Neustart oder ein Fehlschlag
  aller Listen beendet das.
- Auswirkung:
  - **Status:** Eine inzwischen behobene Störung bleibt in Statuszeile und Tray stehen. Daneben
    meldet die Lücke „unbekannt“.
  - **Suche:** Übernommene Objekte erscheinen ohne „veraltet“, als wären sie aktuell, mit ihren
    Aktionen. Komodo prüft den Zustand vor einer Aktion (N5) dann gegen einen beliebig alten
    Stand.
  - **PBS:** Wird ein Wechseldatenträger ausgehängt, während Scry läuft, altern seine Gruppen
    weiter. Nach `max_backup_age` meldet „backups“ sie als überfällig, aus einer Liste, die seit
    Tagen niemand gelesen hat: „1 of 2 groups overdue“, `group/usb/vm/200` mit „last backup
    3 d ago“. Das trifft genau den Fall, den N3 entschärfen sollte (rotierende Datenträger).
    Vor der Nacharbeit hatte ein nicht lesbarer Datastore keine Gruppen.
  - Belegt durch:
    - `befund_a_carried_over_list_does_not_outlive_its_time_limit` (Pod 400 s nach der
      letzten Antwort noch da),
    - `befund_carried_over_stacks_are_marked_stale_in_the_search`,
    - `befund_an_unmounted_datastore_reports_no_overdue_backups_from_its_old_list`.
- Vorschlag: Je übernommenem Teil den Zeitpunkt seiner letzten echten Antwort mitführen, etwa
  als `since` an der `Gap` bzw. am Eintrag in `failed` und am Datastore. Nach zehnmal der
  Lebensdauer wird nicht mehr übernommen. Übernommene Ergebnisse in der Suche mit „veraltet“
  markieren. Für PBS die übernommenen Gruppen eines Datastores mit Fehler nicht als überfällig
  zählen. Die drei `befund_`-Tests als Regressionstests übernehmen.

### Niedrig

#### P4v3-N1 – „Gewählter Zustand“ eines Datastores wird an Wörtern im ganzen Fehlertext erkannt

- Datei:Zeile: `crates/integrations/src/pbs.rs:537-556`, die Wörter in `:541-547`; die
  Fehlertexte stammen aus `crates/net/src/error.rs:40-64`.
- Beschreibung: Gesucht wird „not mounted“, „maintenance“, „permission“, „forbidden“ und „403“.
  Der Text enthält aber auch Dienstname, Rechner und Port („{service}: no answer from {host}
  within the time limit“) und die Meldung des Servers.
- Auswirkung: Echte Störungen gelten als „unbekannt“ und erscheinen nie als Störung:
  - Eine Zeitüberschreitung gegen einen Server, dessen Port oder Name „403“ enthält (etwa 8403
    hinter einem Proxy).
  - Ein Chunk-Store, den das Betriebssystem nicht öffnen lässt („Permission denied (os error
    13)“). Sicherungen auf diesen Datastore scheitern.
  - Belegt durch `befund_a_real_failure_of_one_datastore_is_down`.
- Vorschlag: Die Art des Fehlers verwenden (`ProviderErrorKind`/HTTP 403 aus dem Abruf der
  Gruppen) und nur die Meldung des Servers prüfen, nicht den ganzen Text. „not mounted“ und
  „maintenance“ als feste PBS-Formulierungen behalten.

#### P4v3-N2 – Tests unter paralleler Last: das Verbindungslimit bleibt bei 4 s

- Datei:Zeile: `crates/net/src/client.rs:80` (`connect_timeout` 4 s), `common.rs:134-146` (nur
  das Gesamtlimit wird in Tests angehoben). Fehlschläge in `proxmox.rs:783`, `:804`,
  `services.rs:289`, `lib.rs:476`.
- Beschreibung: Sechs gleichzeitige Läufe der Unit-Tests von `scry-integrations`: drei grün,
  drei rot mit 4, 2 und 2 Fehlschlägen. Die Meldungen lauten „no answer from 127.0.0.1:… within
  the time limit“ und „os error 10054“. Das ist deutlich besser als in Versuch 2 (5, 14, 17
  Fehlschläge bei acht Läufen), aber nicht stabil.
- Auswirkung: Auf einem ausgelasteten Rechner bleibt die Prüfung vor dem Commit gelegentlich rot.
  Am Produkt ändert das nichts.
- Vorschlag: In den Tests auch `connect_timeout` großzügig setzen, über dieselbe
  `cfg(test)`-Stelle oder eine Option in `HttpOptions`.

#### P4v3-N3 – Kleinigkeiten

- **Fehlende Tests:**
  - Die Übernahme bei Komodo und PBS hat keinen eigenen Unit-Test; nur Kubernetes ist über den
    übernommenen Reviewer-Test abgedeckt.
  - Das Auslassen von „jetzt abfragen“ während einer Abfrage (`hub.rs:333-337`) hat keinen
    Test im Hub.
  - Die fehlende Relevanz der Fehler- und Warteeinträge bei Suchtext (`provider.rs:136-150`)
    hat keinen Test.
  - Meine Tests decken Komodo, PBS und den Hub ab und bestehen.
- `crates/integrations/src/kubernetes.rs:1036` mit `:1057-1059`: Die Eigentümer der Pods
  werden vor der Übernahme aufgelöst. Scheitert nur die Deployment-Liste eines Namespaces,
  zeigen dessen neue Pods ihren ReplicaSet statt des übernommenen Deployments.
- `ui/src/settings/pages/Integrations.svelte:89-96`: Eine Prüfung, die vor dem Speichern
  beginnt und danach endet, schreibt das Ergebnis des alten Stands wieder in `checks`.
- `crates/integrations/src/komodo.rs:928-948`: `execute` vergleicht mit `inventory()`, also
  mit dem Cache, der bis zu 15 s alt ist, nicht mit einer frischen Antwort. Die Absicherung
  greift deshalb nur, wenn sich der Cache seit der Suche erneuert hat.

## Was für 8.5 fehlt

Nichts: Die Phase ist mit 8.7 bestanden. Empfohlen, in dieser Reihenfolge:

1. **P4v3-M1:** Übernommene Teile zeitlich begrenzen und in der Suche als „veraltet“
   markieren. Bei PBS übernommene Gruppen eines Datastores mit Fehler nicht als überfällig
   zählen. Die drei `befund_`-Tests übernehmen.
2. **P4v3-N1:** Den gewählten Zustand an Fehlerart und PBS-Meldung erkennen, nicht an Wörtern im
   ganzen Text.
3. **P4v3-N2:** Das Verbindungslimit in den Tests anheben.
4. Die Reviewer-Tests dieser Runde übernehmen.

## Reviewer-Tests

- `review-tests/phase-4-attempt-3.rs`, gehört nach
  `crates/integrations/tests/review_phase4_v3.rs` (nur Abhängigkeiten von `scry-integrations`):
  8 Tests.
  - 4 `befund_`-Tests schlagen erwartungsgemäß fehl:
    - `befund_a_carried_over_list_does_not_outlive_its_time_limit` (M1)
    - `befund_carried_over_stacks_are_marked_stale_in_the_search` (M1)
    - `befund_an_unmounted_datastore_reports_no_overdue_backups_from_its_old_list` (M1)
    - `befund_a_real_failure_of_one_datastore_is_down` (N1, mit einem Port, der „403“
      enthält)
  - Es bestehen:
    - `kubernetes_keeps_the_pods_of_a_list_that_failed_once`
    - `komodo_keeps_the_stacks_of_a_list_that_failed_once`
    - `pbs_a_datastore_that_fails_once_keeps_its_overdue_group`
    - `refresh_during_a_poll_does_not_start_another_one`
- Ausgeführt als vorübergehende Kopie am Zielort, die wieder entfernt ist. Eine
  Oberflächen-Testdatei gibt es für diesen Nachtrag nicht. N1 und N2 decken die übernommenen
  Oberflächentests ab.

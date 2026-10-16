# Review Phase 5 – Network, home and services (Versuch 7, Nachtrag, Twitch-Chat)

**Note: 8.7 / 10** — BESTANDEN (Schwelle 8.5)

Geprüfter Stand: Branch `twitch-chat`, Commit `4371b32` („Twitch: choose what Enter does and a
chat opened with it (Chatterino)“), ein Commit auf `main` (`8f6525d`). Gegenstand ist
`git diff main...twitch-chat` (21 Dateien, +920/−88).

Auftrag des Auftraggebers: den Standard für Enter festlegen können und ein Chat-Programm
(Chatterino) mitöffnen. Läuft Chatterino schon, wird es nach vorn geholt und der Kanalname in
die Zwischenablage gelegt; kein zweites Chatterino. Die Einstellungen gehören in die
Twitch-Karte, die Launcher-Zeilen bleiben schlank.

Die Umsetzung umfasst:

- `crates/config/src/integrations/media.rs`: `open_with` (`browser` | `streamlink`), `chat`
  (`none` | `browser` | `chatterino`), `chatterino` (Pfad); Standardwerte per `extend` im
  Schema, gemeinsame Pfadprüfung `check_program`.
- `crates/integrations/src/twitch.rs`:
  - Trait `Desktop` (`open`, `copy`, `bring_to_front` → `Running`), `set_desktop`;
  - `find_chatterino`, `find_program_in`;
  - die kombinierte Enter-Aktion `watch` (`Invoke`), die Aktion `chat` für Chatterino;
  - `open_chatterino`: läuft nicht → `chatterino.exe --activate t:<kanal>`, läuft → nach vorn
    holen und den Namen kopieren.
- `crates/integrations/src/lib.rs`: `build_with(…, desktop)`.
- `crates/win/src/toplevel.rs`: `is_running` (Toolhelp-Snapshot, Pfadvergleich),
  `bring_to_front`.
- App: `app/src/desktop.rs` (`AppDesktop`), `reload.rs`, `commands.rs` (`twitch_state` mit
  `chatterino`).
- Oberfläche: `TwitchAccount.svelte`, `Integrations.svelte`, `rules.ts`, `labels.ts`,
  `texts.ts`, `ipc.ts`; ein neuer Test in `pages.test.ts`.
- Doku: `docs/integrations.md`, `docs/configuration.md`, `CHANGELOG.md`, `SECURITY.md`.

## Zusammenfassung

Der Auftrag ist erfüllt und sauber eingeordnet:

- Beide Einstellungen sind Auswahlfelder in der Twitch-Karte. Das Pfadfeld `chatterino` erscheint
  nur bei `chat = "chatterino"`; der gefundene Pfad wird angezeigt statt abgefragt.
- Die Launcher-Zeilen sind unverändert schlank: gleiche Zeile, gleiche Plakette. Neu ist nur das
  Aktionsmenü: `watch` (Enter), *Im Browser öffnen*, *In Streamlink öffnen*, *Chat …*,
  *Adresse kopieren*.
- Ohne kombinierte Wahl bleibt Enter die gewohnte `Open`-Aktion der Engine. Ist Streamlink
  gewählt, aber nicht gefunden, öffnet Enter die Seite im Browser (belegt).
- Chatterino:
  - Läuft es nicht, startet es mit `--activate t:<kanal>`. Laut Quelltext von chatterino2
    (`Args.cpp`) aktiviert oder ergänzt diese Option den Tab im Hauptfenster.
  - Läuft es, kommt sein Fenster nach vorn, und der Kanalname geht in die Zwischenablage.
  - Ohne Fenster (Infobereich) oder bei verweigertem Vordergrund heißt es `Hidden`. Dann wird
    nur kopiert, und kein zweites Chatterino startet.

Die erneute Ausnahme für einen entfernten Provider bleibt eng:

- nur gelistete Kanäle mit gültigem Namen (`listed` → `valid_login`: `a-z0-9_`, höchstens
  25 Zeichen);
- feste Argumente, kein Shell-Aufruf;
- `AppDesktop::open` lässt nur `https` durch, und der Provider übergibt nur feste Adressen von
  `www.twitch.tv`;
- `Invoke`-Aktionen werden im Audit-Log erfasst (`engine.rs:475-476`).

Der `unsafe`-Code in `toplevel.rs` ist in Ordnung:

- Jeder Block hat einen `SAFETY:`-Kommentar.
- Der Snapshot-Handle gehört einem `Drop`-Typ und wird genau einmal geschlossen.
- `dwSize` ist gesetzt, und `szExeFile` wird bis zum ersten NUL oder höchstens bis zur
  Puffergröße gelesen.

Neue Befunde, alle Niedrig:

- **P5v7-N1:** Der Pfadvergleich ist ein reiner Textvergleich. Nennt ein konfigurierter oder im
  PATH gefundener Pfad dieselbe Datei in anderer Schreibweise (`/`, `.\`), gilt ein laufendes
  Chatterino als „läuft nicht“, und Scry startet ein zweites.
- **P5v7-N2:** Ist Chatterino als Chat (oder Streamlink für Enter) gewählt, aber nichts gefunden
  und kein Pfad angegeben, sagt die Karte nichts davon.
- **P5v7-N3:** Kleinigkeiten im Ablauf:
  - Der Chat wartet hinter Streamlink 5 s.
  - Die Meldung „Kanalname liegt in der Zwischenablage“ erscheint in einem Launcher, der sich
    gerade versteckt.
  - Es kommt das oberste Chatterino-Fenster nach vorn, nicht unbedingt das Hauptfenster.
- **P5v7-N4:** Testlücken. Unter anderem prüft kein Test die Startargumente. Die
  Reviewer-Tests aus Versuch 6 sind nicht übernommen.
- **P5v7-N5:** Doku-Kleinigkeiten.

## Prüfläufe

Git Bash, Werkzeuge aus `%USERPROFILE%\.cargo\bin`. Chatterino wurde nicht gestartet, kein
Fenster des Nutzers nach vorn geholt, kein Twitch- oder Warp-Link geöffnet, die echte App nicht
gestartet. `is_running` lief nur mit dem eigenen Testprogramm.

| Prüfung | Ergebnis |
|---|---|
| `cargo fmt --all -- --check` | sauber |
| `cargo clippy --workspace --all-targets -- -D warnings` | sauber |
| `cargo test --workspace` | 65 Testläufe, 956 bestanden, 0 fehlgeschlagen, 12 ignoriert (keine wiremock-Ausfälle) |
| `npm run check` (`ui/`) | 0 Fehler, 0 Warnungen |
| `npm test` (`ui/`) | 35 Dateien, 285 Tests, alle grün |
| Reviewer-Tests Rust (`crates/win/tests/review_phase5_v7.rs`, vorübergehend) | 3 grün, 2 rot (`befund_`, N1); clippy sauber |
| Reviewer-Tests UI (`ui/src/review/phase-5-attempt-7.test.ts`, vorübergehend) | 2 grün, 1 rot (`befund_`, N2) |
| `unwrap`/`expect` außerhalb von Tests im Diff | keine |
| Modellnamen, interne Hostnamen im Diff und in der Commit-Nachricht | keine |

## Bewertung

| Kriterium | Gewicht | Note | Beitrag |
|---|---|---|---|
| Korrektheit & Robustheit | 30 % | 8.6 | 2.58 |
| Feature-Vollständigkeit | 20 % | 9.0 | 1.80 |
| Sicherheit | 15 % | 9.0 | 1.35 |
| Testqualität & Abdeckung | 15 % | 8.0 | 1.20 |
| Codequalität & Architektur | 10 % | 8.8 | 0.88 |
| Dokumentation | 10 % | 8.5 | 0.85 |
| **Summe** | 100 % | | **8.66 → 8.7** |

Begründungen:

- **Korrektheit (8.6):**
  - Die Fälle sind richtig behandelt: läuft / läuft ohne Fenster / läuft nicht / nicht gefunden,
    Streamlink gewählt aber nicht gefunden, kein Desktop gesetzt (`Unsupported`, belegt).
  - Ein minimiertes Fenster stellt `focus::activate` wieder her (`SW_RESTORE`). Verweigert
    Windows den Vordergrund, landet das über `Err` → `is_running` sauber bei `Hidden`.
  - Abzug für N1 (ein zweites Chatterino bei abweichender Schreibweise) und den Ablauf in N3.
- **Feature-Vollständigkeit (9.0):**
  - Alles Gewünschte ist da, am gewünschten Ort, als Auswahl. Jede Einstellung wirkt.
  - Abzug für N2: Erkanntes wird angezeigt, Nicht-Gefundenes nicht.
- **Sicherheit (9.0):**
  - Die Ausnahme ist eng begrenzt (siehe Zusammenfassung), und `SECURITY.md` nennt sie.
  - Wie bei Streamlink gilt jede vom Nutzer konfigurierte `.exe` als Chatterino. Das ist
    vertretbar, denn die Datei schreibt nur der Nutzer selbst.
- **Tests (8.0):**
  - Gute Tests mit einem Fake-Desktop für Reihenfolge, Liste, Front/Hidden und fehlenden Desktop.
  - Lücken siehe N4. Die Reviewer-Tests aus Versuch 6 liegen weiter nur unter `review-tests/`.
- **Code (8.8):**
  - Klare Trennung: Fachlogik im Crate, `AppDesktop` als Klebstoff, Windows-Teil in `scry-win`.
  - `check_program` wählt seine Texte über einen `match` auf den Schlüssel-String; zwei
    Parameter wären klarer.
- **Doku (8.5):**
  - Vollständig und treu.
  - Ausnahmen siehe N3 („the launcher says so“) und N5.

## Status früherer Befunde (Phase 5)

| Befund | Status |
|---|---|
| P5v6-N1 – falsche `client_id` löscht eine gültige Anmeldung | offen (nicht Gegenstand dieses Commits) |
| P5v6-N2 – ungespeicherter `streamlink`-Pfad heißt „gibt es nicht“ | **behoben**: `TwitchAccount.svelte:43-51` vergleicht mit dem gespeicherten Eintrag und schweigt bei `edited`; gilt jetzt für Streamlink und Chatterino (Gegenproben grün) |
| P5v6-N3 – Tests für `validate`, Ausfall, Abbrechen, Widerruf, Reihenfolge; Namen der übernommenen Tests | offen; `review-tests/phase-5-attempt-6.rs` und `.test.ts` sind nicht übernommen |
| P5v6-N4 – Kleinigkeiten | offen. Neu dazu: Chatterino wird wie Streamlink nur beim Aufbau gesucht. Die neuen Doku-Zeilen sind umbrochen |
| P5v5-N6-Reste, P5v4-N1..N3, P5v3-N2, Gitea-Besitzer, Komodo-Cache | unverändert offen |

## Befunde

### P5v7-N1 – Ein laufendes Chatterino unter anderer Schreibweise gilt als „läuft nicht“ (Niedrig)

`crates/win/src/toplevel.rs:230-234` (`same_program`), `:239-276`, `:280-288`;
`crates/integrations/src/twitch.rs:497-501`.

- `same_program` vergleicht die Pfade als Text, ohne Rücksicht auf ASCII-Groß-/Kleinschreibung.
  Windows liefert für den laufenden Prozess die kanonische Form
  (`QueryFullProcessImageNameW`).
- `find_program_in` gibt einen konfigurierten Pfad unverändert zurück, ebenso einen aus einem
  PATH-Eintrag zusammengesetzten.
- `chatterino = 'C:/Users/…/chatterino.exe'` (gültig, `is_absolute`, `is_file`) oder ein
  PATH-Eintrag mit `.\` oder `..` ergibt deshalb `Running::No`. Scry startet dann ein **zweites
  Chatterino**, genau das, was der Auftraggeber ausgeschlossen hat.
- Belegt mit `befund_schraegstriche_gelten_als_nicht_laufend` und
  `befund_ein_punkt_im_pfad_gilt_als_nicht_laufend` (beide rot). Die Gegenproben bestehen:
  dieselbe Datei in anderer Groß-/Kleinschreibung zählt, derselbe Dateiname in einem anderen
  Ordner zählt nicht.
- Die Installation des Auftraggebers (automatisch gefunden unter `%LOCALAPPDATA%`) ist nicht
  betroffen. Der Programmwähler liefert ebenfalls die kanonische Form. Daher Niedrig.
- Vorschlag: Beide Seiten vergleichbar machen. Den gefundenen Pfad einmal mit
  `std::fs::canonicalize` auflösen (Präfix `\\?\` entfernen), oder `GetFinalPathNameByHandleW`
  bzw. die Datei-ID vergleichen.

### P5v7-N2 – Gewählt, aber nicht gefunden: die Karte schweigt (Niedrig)

`ui/src/settings/pages/TwitchAccount.svelte:43-51`, `ui/src/settings/Field.svelte:476-478`.

- Der Hinweis erscheint nur für einen *angegebenen* Pfad, den es nicht gibt.
- Steht `chat = "chatterino"` und ist kein Chatterino installiert (kein Pfad, nichts gefunden),
  zeigt das Feld nur den Platzhalter.
- Enter öffnet dann den Kanal und meldet erst danach „Chatterino was not found“
  (`twitch.rs:1012-1017`).
- Dasselbe gilt für `open_with = "streamlink"` ohne Streamlink: Enter nimmt stillschweigend
  den Browser. Das ist dokumentiert, aber in der Karte nicht sichtbar.
- Die Regel des Auftraggebers „Erkanntes anzeigen“ schließt das Nicht-Gefundene ein.
- Belegt mit `befund_gewaehltes_aber_nicht_gefundenes_chatterino_bleibt_unerwaehnt` (rot).
- Vorschlag: Ist das Programm gewählt und `found.<key>` leer, einen Hinweis „Chatterino wurde
  nicht gefunden; Enter …“ zeigen (für Streamlink: „Enter öffnet den Browser“).

### P5v7-N3 – Kleinigkeiten im Ablauf (Niedrig)

- **Chat erst nach 5 s:** Bei `open_with = "streamlink"` wartet `watch` auf `run_streamlink`
  (`twitch.rs:979`, `STREAMLINK_GRACE` = 5 s), bevor der Chat aufgeht oder Chatterino startet.
  Erst dann holt der Provider Chatterino nach vorn, also über den inzwischen offenen Player.
  Vorschlag: den Chat starten, sobald Streamlink läuft, und nur dessen Fehler abwarten.
- **Meldung ungesehen:** `open_chatterino` liefert ein `closed()`-Ergebnis mit Meldung
  (`twitch.rs:1043-1059`).
  - `commands.rs:96-100` versteckt den Launcher, bevor die Oberfläche den Toast zeigt
    (`Launcher.svelte:229-241`). Meist versteckt er sich schon vorher durch den Fokuswechsel.
  - Der Hinweis „Kanalname liegt in der Zwischenablage“ ist so praktisch nie zu sehen.
  - `docs/integrations.md:748` sagt dagegen „and the launcher says so“.
  - Vorschlag: den Text ehrlich machen oder eine Windows-Benachrichtigung verwenden.
- **Welches Fenster:** `bring_to_front` nimmt das oberste umschaltbare Fenster des Programms
  (`toplevel.rs:280-288`). Bei Chatterino kann das ein ausgelagertes Split-Fenster eines
  anderen Kanals sein statt des Hauptfensters.
- **Reihenfolge Browser/Chatterino:** Bei `chat = "chatterino"` öffnet `watch` erst die Seite
  (`ShellExecute` kehrt sofort zurück), dann kommt Chatterino nach vorn. Ob der Browser danach
  über Chatterino aufgeht, ist nicht geprüft; ein Test dazu war ohne Öffnen echter Links nicht
  möglich.

### P5v7-N4 – Testlücken (Niedrig)

- `chatterino_that_does_not_run_is_started_with_the_channel` startet ein nicht vorhandenes
  Programm (`twitch.rs:1970-1983`). Die Argumente `--activate t:<kanal>` prüft damit kein Test.
  Vorschlag: eine aufzeichnende Startfunktion im Trait `Desktop` oder ein kleines Testprogramm.
- Ohne Test sind außerdem:
  - Enter mit Streamlink (gefunden) und Chat;
  - der Fehlerweg „Chat im Browser schlägt fehl“;
  - ein Fehler von `Desktop::open` bzw. `copy`;
  - `AppDesktop::bring_to_front` mit `Front` und `Hidden`;
  - ein UI-Test für den Chatterino-Hinweis; die Gegenproben dieses Versuchs decken ihn ab.
- Die Reviewer-Tests aus Versuch 6 (`review-tests/phase-5-attempt-6.rs`, `.test.ts`) sind noch
  nicht an ihren Zielorten (aus P5v6-N3).

### P5v7-N5 – Doku-Kleinigkeiten (Niedrig)

- `docs/roadmap.md:47`: In der Twitch-Zeile des Inventars fehlen Chatterino und das wählbare
  Enter.
- Der Zweck von `streamlink` nennt nur „Open in Streamlink“, obwohl der Pfad jetzt auch für
  Enter gilt. Betroffen sind `ui/src/settings/labels.ts:199`, `docs/configuration.md:469` und
  die Schemabeschreibung.
- `docs/integrations.md` sagt nicht:
  - dass `--activate` den Tab dauerhaft in Chatterinos Fensteranordnung ergänzt (laut
    chatterino2 „or add one in the main window“);
  - dass der Chat bei Streamlink erst nach dessen Anlaufzeit aufgeht.

## Reviewer-Tests

`review-tests/phase-5-attempt-7.rs`, Ziel `crates/win/tests/review_phase5_v7.rs`:

| Test | Ergebnis | Belegt |
|---|---|---|
| `gegenprobe_das_eigene_programm_laeuft` | grün | `is_running` findet den eigenen Prozess |
| `gegenprobe_andere_gross_kleinschreibung_zaehlt_als_dieselbe_datei` | grün | ASCII-Schreibweise egal |
| `gegenprobe_gleicher_dateiname_anderswo_laeuft_nicht` | grün | gleicher Name in anderem Ordner, bloßer Name, Ordner: nein |
| `befund_schraegstriche_gelten_als_nicht_laufend` | rot | P5v7-N1 |
| `befund_ein_punkt_im_pfad_gilt_als_nicht_laufend` | rot | P5v7-N1 |

`review-tests/phase-5-attempt-7.test.ts`, Ziel `ui/src/review/phase-5-attempt-7.test.ts`:

| Test | Ergebnis | Belegt |
|---|---|---|
| `ein gespeicherter, fehlender Chatterino-Pfad wird mit dem Fund genannt` | grün | P5v6-N2-Behebung für Chatterino |
| `ein ungespeicherter Pfad ergibt keinen Hinweis` | grün | P5v6-N2 behoben |
| `befund_gewaehltes_aber_nicht_gefundenes_chatterino_bleibt_unerwaehnt` | rot | P5v7-N2 |

Wer die Befunde behebt, übernimmt die Dateien an die genannten Orte und entfernt das Präfix
`befund_`, sobald ein Test besteht.

## Was für 8.5 fehlt

Nichts; die Schwelle ist erreicht. Wünschenswert sind P5v7-N1 bis N5. Die größte Wirkung haben:

- N1, denn es verhindert sicher ein zweites Chatterino;
- N2, ein Hinweis in der Karte;
- die Übernahme der Reviewer-Tests aus Versuch 6 und 7.

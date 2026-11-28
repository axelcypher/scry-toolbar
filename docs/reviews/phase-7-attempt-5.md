# Review Phase 7 – Status IPC, release (Nachtrag: Auto-Update, Behebung P7v4), Versuch 5

**Note: 9.0 / 10** — BESTANDEN (Schwelle 8.5)

Geprüfter Stand: Commit `9fabb79` (detached Worktree), Gegenstand `13c9c14` („Updates: review
findings of phase 7, attempt 4“), Diff `7a11087..13c9c14`; `9fabb79` ergänzt nur einen Eintrag in
`docs/reviews/README.md`. Maßstab sind die Befunde P7v4-N1 bis N3 aus
[phase-7-attempt-4.md](phase-7-attempt-4.md).

## Zusammenfassung

Alle drei Befunde sind behoben. N2 ist im Code abgesichert, die Messung auf Windows steht aus.

- **P7v4-N1:** Es gibt jetzt eine Prüfung, `ReleaseInfo::offered`, für die Auswahl, für
  `update.json` beim Start und nach einer Prüfung (auch nach 304) und für die Installation.
  - `select_release` verlangt ein Tag genau `v<version>`.
  - `is_genuine` verlangt `prerelease` bei einer Version mit Zusatz.
  - Mein Rastertest prüft 6 Tags × 2 Kennzeichen × 2 Kanäle × 5 laufende Versionen. Jedes gültige
    Release wird weiter angeboten, und alles, was die Auswahl liefert, besteht `offered`, auch
    nach dem Weg über JSON. Ein neueres Release mit falschem Tag verdrängt kein älteres gültiges.
    Einträge in `update.json` aus dem vorigen Stand bleiben gültig. Einen Rückschritt habe ich
    nicht gefunden.
- **P7v4-N2:** Scry verlässt sich nicht mehr darauf, wie der Installer es startet.
  - **Aufruf:** `msiexec` bekommt `LAUNCHAPPARGS=--after-update` (`crates/update/src/win.rs:137-148`).
    Tauris Vorlage reicht das unverändert als `ExeCommand="[LAUNCHAPPARGS]"` an die Custom Action
    `LaunchApplication` weiter. Die Action hat `Impersonate="yes"`, `Return="asyncNoWait"` und
    die Bedingung `AUTOLAUNCHAPP AND NOT Installed`, nach `InstallFinalize` (lokale Kopie der
    Vorlage).
  - **Entscheidung:** `restart_unelevated` ist eine reine Funktion: erhöht **und** Marke
    (`crates/update/src/restart.rs:28-34`). Der neue Start bekommt nur `--autostart`. Eine
    Schleife ist damit ausgeschlossen, auch wenn der neue Start wieder erhöht liefe (gemessen
    mit meinem Test über alle Kombinationen). Ein absichtlich erhöht gestartetes Scry hat keine
    Marke und bleibt unberührt.
  - **Zeitpunkt:** Der Aufruf steht in `run()` nach Konfiguration und Log, vor `History`,
    `WinPlatform`, Icons, Autostart und `tauri::Builder`, also vor Single-Instance, Tray, Hotkey
    und IPC (`app/src/lib.rs:122-127`). Der Log-Guard wird vor dem Ende geleert.
  - **COM-Teil:** `crates/win/src/unelevated.rs:43-77` folgt Raymond Chens Weg über die
    Ordneransicht des Desktops:
    - Er nutzt dieselben Werte: `CSIDL_DESKTOP` als `VT_I4`, `SWC_DESKTOP`, `SWFO_NEEDDISPATCH`,
      `SID_STopLevelBrowser`, `SVGIO_BACKGROUND` und eine leere Operation.
    - **Apartment:** Die Aufrufe laufen in einem eigenen STA-Thread. `CoInitializeEx` und
      `CoUninitialize` sind ausgeglichen, und der Thread des Aufrufers bleibt unberührt.
    - **Freigabe:** Alle Schnittstellen und `VARIANT`s sind Lokale oder Temporäre in
      `shell_execute`. Sie werden freigegeben, bevor die Funktion zurückkehrt, also vor
      `CoUninitialize`.
    - **Ohne Desktop:** Findet `FindWindowSW` keinen Desktop, liefert es `S_FALSE` mit
      Null-Zeiger. In windows 0.62 wird daraus ein Fehler (`Type::from_abi`), nicht ein
      Null-Objekt.
    - **`SAFETY`:** Jeder `unsafe`-Block hat einen zutreffenden Kommentar.
    - **Übersetzung:** Clippy für `x86_64-pc-windows-gnu` übersetzt das sauber.
  - **Offen:** Bei einer Zeitüberschreitung läuft der COM-Thread weiter. Antwortet Explorer
    später doch, laufen zwei Scry (P7v5-N1).
- **P7v4-N3:** Alle sechs Kleinigkeiten sind erledigt:
  - **Doku:** Doku, Hilfe und Modul-Kommentar zur ersten Prüfung entsprechen `next_check`.
  - **3010:** Ein Hinweis auf der Seite (`restart_required`).
  - **Kopien ohne Installation:** Seite, Tray und Benachrichtigung nennen die Release-Seite
    statt „installieren“. Dafür gibt es eine gemeinsame Prüfung `can_install`.
  - **Dialog:** Er hält den Fokus (`trapFocus`), setzt ihn auf „Später“ und gibt ihn zurück.
  - **Doppelter Code:** `hex` und `is_release_page` gibt es nur noch einmal.
  - **Fehlercodes:** Der Oberflächentest liest sie aus dem Rust-Quelltext, auch mehrzeilige
    Aufrufe.

Nicht verfügbar waren echtes Windows und GitHub. Den Neustart über Explorer habe ich nur gelesen
und übersetzt, nicht ausgeführt.

## Prüfläufe

Linux-Container, `cargo 1.97.0`, Node 22. Kein Windows, kein Zugang zu GitHub.

| Prüfung | Ergebnis |
|---|---|
| `cargo fmt --all -- --check` | grün |
| `cargo clippy --workspace --exclude scry-app --exclude scry-win --all-targets -- -D warnings` | grün |
| `cargo clippy --target x86_64-pc-windows-gnu -p scry-app -p scry-update -p scry-win --all-targets -- -D warnings` | grün (übersetzt `unelevated.rs`, `restart.rs`, `win.rs`, `app/src/updates.rs`, `tray.rs` und die App-Tests) |
| `cargo test -p scry-update` | grün: 45 Unit-Tests (darunter `restart::tests`, `tags_must_be_v_and_the_version`, `selection_and_offer_agree`, `only_release_pages_are_shown`, 3010 in `installer_exit_codes_are_reported`), dazu 7 übernommene Reviewer-Tests `review_phase7_v4` (die früheren `befund_`-Tests prüfen jetzt das behobene Verhalten) |
| `ui/`: `npm ci`, `npm run check` | grün (4527 Dateien, 0 Fehler, 0 Warnungen; mit meiner Testdatei 4528, sauber) |
| `ui/`: `npm test` | grün: 43 Dateien, 351 Tests |
| Reviewer-Tests `review-tests/phase-7-attempt-5.rs` (als vorübergehende Kopie `crates/update/tests/review_phase7_v5.rs`, danach entfernt) | 6 Gegenproben, alle grün; `rustfmt` und `cargo clippy -p scry-update --test review_phase7_v5 -- -D warnings` sauber |
| Reviewer-Tests `review-tests/phase-7-attempt-5.test.ts` (als vorübergehende Kopie `ui/src/review/phase-7-attempt-5.test.ts`, danach entfernt) | 5 Gegenproben, alle grün |

Die Tests von `scry-app` und `scry-win` laufen unter Linux nicht. Die neuen App-Tests (Argumente,
`can_install`, Beschriftung im Tray, `RESTARTED_ARGS`) habe ich nur gelesen und übersetzt.

## Status früherer Befunde

| Befund | Status | Nachweis |
|---|---|---|
| P7v4-N1 – Auswahl, `is_genuine` und `offered` prüfen nicht dasselbe | **behoben** | `release.rs:242-262`: `is_genuine` mit Zusatz ⇒ `prerelease`, `offered` = echt, neuer und vom Kanal angeboten. `release.rs:339-341` und `:381-383`: Die Auswahl verlangt das Tag `v<version>` und prüft selbst mit `offered`. `updater.rs:473`, `:599`, `:669` und `:682-692` nutzen dieselbe Prüfung. Die zwei früheren `befund_`-Tests bestehen jetzt als Gegenproben. Mein Rastertest zeigt: kein gültiges Release fällt heraus. |
| P7v4-N2 – Rechte des neu gestarteten Scry | **behoben im Code, auf Windows zu messen** | Siehe Zusammenfassung. Die Liste der ungeprüften Punkte nennt jetzt Rechte und „genau ein Scry“ (`docs/installation.md:90-94`). Neu: Zeitüberschreitung mit spätem Start (P7v5-N1). |
| P7v4-N3 – Kleinigkeiten | **behoben** | **Erste Prüfung:** `installation.md:35-41`, `configuration.md:236-238`, `labels.ts:210`, `updater.rs:4-9`. **3010:** `updater.rs:711-716`, `Updates.svelte:204-206`; der Knopf „installieren“ bleibt daneben (P7v5-N3). **Beschriftung:** `Updates.svelte:227-233`, `tray.rs:59-75`, `updates.rs:50-52` und `:123-126`. **Fokus:** `ui/src/lib/focus.ts`, `Updates.svelte:254`, `:270`. **Doppelter Code:** `release.rs:157-174`. **Fehlercodes:** `ui/src/settings/testing/backendCodes.ts`. |
| P7v2-N2 – Signiergeheimnisse während des ganzen `release.ps1` | offen, unberührt | nicht Gegenstand |
| P7v3-N1 bis N3, `scryctl settings <unbekannt>`, Tests für `verify_client`/`verify_server` | offen, unberührt | nicht Gegenstand |

## Bewertung nach Kriterien

| Kriterium | Gewicht | Teilnote | Begründung |
|---|---|---|---|
| Korrektheit & Robustheit | 30 % | 8.9 | Eine Prüfung für Auswahl, Datei und Installation; kein Rückschritt (Raster gemessen). Der Neustart kann keine Schleife bilden, liegt vor Single-Instance, Tray und IPC, und die COM-Aufrufe sind richtig verwendet. 3010 erreicht die Seite. Abzüge: Nach einer Zeitüberschreitung kann ein später Start ein zweites Scry neben dem erhöhten erzeugen (N1). Ein Zweitstart mit `--autostart` öffnet den Launcher (N2). Der ganze Windows-Weg ist ungemessen. |
| Feature-Vollständigkeit | 20 % | 9.2 | Alles aus P7v4 ist umgesetzt: Hinweis bei 3010, Release-Seite statt „installieren“ auf Seite, im Tray und in der Benachrichtigung, Fokus im Dialog, Doku. |
| Sicherheit | 15 % | 9.0 | Ein nach dem Update erhöht gestartetes Scry startet sich mit normalen Rechten neu. Es öffnet vorher weder Pipe noch Hotkey und startet keine Programme. Das Programm ist die eigene `scry.exe` mit festen Argumenten. Eine Vorabversion aus `update.json` gilt nicht mehr als echt. Abzüge: Scheitert der Neustart, läuft Scry weiter erhöht (bewusst, protokolliert, dokumentiert). Ungemessen. P7v2-N2 unverändert. |
| Testqualität & Abdeckung | 15 % | 8.8 | Gute Tests für die Entscheidung (`restart.rs`), für `offered` und die Auswahl, für 3010, die Fehlercodes aus dem Quelltext und den Fokus. Die Reviewer-Tests aus Versuch 4 sind übernommen und angepasst. Der COM-Weg und `restarted_as_user` sind ohne Windows nicht testbar; das ist dokumentiert. |
| Codequalität & Architektur | 10 % | 9.0 | Saubere Trennung: die Entscheidung rein in `scry-update`, COM in `scry-win` auf eigenem Thread, die App nur als Klebstoff. Doppelter Code ist zusammengeführt, `can_install` gilt für Seite, Tray und Benachrichtigung gemeinsam. Gute Doc-Kommentare. |
| Dokumentation | 10 % | 9.0 | `installation.md`, `architecture.md`, `SECURITY.md`, `CHANGELOG.md` und die Modul-Doku sind vollständig und stimmen mit dem Code überein. Die Liste der Messpunkte ist ergänzt. Klein: „keine Antwort in 10 s ⇒ läuft erhöht weiter“ verschweigt den möglichen späten Start (N1). „Bis es normal gestartet wird“ führt zu einem zweiten Scry, solange das erhöhte läuft (N1). |

**Rechnung:** 0.30 · 8.9 + 0.20 · 9.2 + 0.15 · 9.0 + 0.15 · 8.8 + 0.10 · 9.0 + 0.10 · 9.0
= 2.670 + 1.840 + 1.350 + 1.320 + 0.900 + 0.900 = **8.980 → 9.0**

## Befunde

### Hoch

Keine.

### Mittel

Keine.

### Niedrig

#### P7v5-N1 – Nach einer Zeitüberschreitung kann ein später Neustart ein zweites Scry erzeugen

- Datei:Zeile:
  - `crates/win/src/unelevated.rs:88-112`: Der COM-Thread wird nach `TIMEOUT` nicht abgebrochen.
  - `app/src/updates.rs:39-46`: Bei einem Fehler läuft Scry erhöht weiter.
  - `docs/installation.md:59-61`: die Beschreibung dieses Falls.
- Beschreibung: `start_as_user` wartet höchstens 10 s auf das Ergebnis. Danach meldet es einen
  Fehler, und Scry startet erhöht weiter (Single-Instance, Tray, IPC). Der Thread hängt aber
  weiter in den COM-Aufrufen. Kommt Explorer später doch zu `ShellExecute`, startet ein zweites,
  normales Scry mit `--autostart`. Das erkennt den laufenden erhöhten Scry nicht:
  - `tauri-plugin-single-instance` 2.5.4 sieht nur bei `ERROR_ALREADY_EXISTS` einen Zweitstart
    (`src/platform_impl/windows.rs`).
  - Der Mutex des erhöhten Prozesses hat dessen Standard-DACL (Administratoren, SYSTEM). Ein
    normaler Prozess bekommt deshalb `ERROR_ACCESS_DENIED` und hält sich für die erste Instanz.

  Ergebnis: zwei Scry, eines davon erhöht. Es gibt zwei Tray-Symbole, der Hotkey ist schon
  belegt, und die Pipe hat schon ein anderer. Dasselbe passiert, wenn der Nutzer nach einem
  gescheiterten Neustart der Doku folgt und Scry „normal startet“, während das erhöhte noch
  läuft.

  Selten: Explorer muss länger als 10 s brauchen und dann doch starten. Abgeleitet aus dem Code,
  nicht gemessen.
- Vorschlag:
  - Nach der Zeitüberschreitung trotzdem enden. Der Start ist dann wahrscheinlich unterwegs, und
    im schlimmsten Fall läuft bis zur nächsten Anmeldung kein Scry, statt eines erhöhten.
  - Oder dem Thread ein Abbruch-Flag geben, das er unmittelbar vor `ShellExecute` prüft.
  - In der Doku sagen, dass ein erhöhtes Scry erst beendet werden muss, bevor man es normal
    startet.

#### P7v5-N2 – Ein Zweitstart mit `--autostart` öffnet den Launcher

- Datei:Zeile: `app/src/lib.rs:224-235` (Callback von Single-Instance); dazu
  `app/src/lib.rs:81-82` (`--after-update` gilt als Autostart).
- Beschreibung: Der Callback unterscheidet nur `--settings` und sonst. Ein Zweitstart mit
  `--autostart` zeigt deshalb den Launcher (`ShowReason::Explicit`). Nach dem Update kann das
  passieren, wenn das alte Scry noch läuft und `LaunchApplication` trotzdem startet, etwa bei
  3010 (der Restart Manager konnte Scry nicht schließen). Dann schickt der Neustart über
  Explorer oder der nicht erhöhte Start mit `--after-update` einen Zweitstart, und das laufende
  Scry öffnet ungefragt den Launcher. Für `--autostart` bei der Anmeldung bestand das schon
  vorher. Abgeleitet, nicht gemessen.
- Vorschlag: Im Callback `args.autostart` ohne Anfrage ignorieren (nur loggen).

#### P7v5-N3 – Kleinigkeiten

- **3010:** Neben dem Hinweis „Windows neu starten“ steht weiter „x.y.z installieren …“
  (`ui/src/settings/pages/Updates.svelte:204-206`, `:224-234`). Eine zweite Installation vor
  dem Neustart von Windows ist möglich, aber unnötig. Der Knopf könnte bei `restart_required`
  gleich der Version entfallen oder zurücktreten.
- **Kein Desktop:** Ohne Desktop liefert `FindWindowSW` `S_FALSE`. windows 0.62 macht daraus
  `Error::empty()`, und dessen `message()` lautet „The operation completed successfully.“. Die
  Warnung lautet dann „the desktop's Explorer did not start it: The operation completed
  successfully.“ (`crates/win/src/unelevated.rs:52-58`, `:96`). Besser: den Fall erkennen und
  „no desktop window“ melden.
- **Scheitern unsichtbar:** Ein gescheiterter Neustart zeigt sich nur im Log. Die Seite
  *Updates* nennt die Erhöhung nur, wenn ein Update angeboten wird
  (`Updates.svelte:213-217`). Ein dauerhafter Hinweis bei `elevated` wäre deutlicher.

## Auf Windows noch zu messen

Aus Code und Doku nicht entscheidbar; die ersten beiden stehen schon in
`docs/installation.md:90-94`.

1. Mit welchen Rechten `LaunchApplication` Scry startet (Task-Manager, Spalte *Erhöht*), und ob
   danach genau ein Scry mit normalen Rechten läuft (Log-Zeile „starting it again with the
   user's rights“).
2. Ob das von der Custom Action gestartete Scry in der Sitzung des Nutzers läuft. Nur dann
   erreicht es Explorer über `ShellWindows`.
3. Erhöhung über Anmeldedaten eines anderen Kontos (Standardnutzer): Scry liefe dann als dieses
   Konto. Zu prüfen ist, ob der Neustart über den Explorer des angemeldeten Nutzers gelingt oder
   sauber scheitert.
4. Verhalten ohne laufenden Explorer. Die Doku verspricht einen Fehler. Zu prüfen ist, ob COM
   stattdessen einen Explorer startet.

## Was für 8.5 fehlt

Nichts; der Nachtrag ist mit 9.0 bestanden. Empfohlen:

1. Die Messungen oben vor der ersten Freigabe.
2. P7v5-N1: nach einer Zeitüberschreitung enden oder den späten Start verhindern; Doku ergänzen.
3. P7v5-N2: Zweitstarts mit `--autostart` nicht als Aufruf des Launchers behandeln.
4. Die Reviewer-Tests übernehmen.
5. Unverändert: P7v2-N2.

## Reviewer-Tests

- `review-tests/phase-7-attempt-5.rs`, gehört nach `crates/update/tests/review_phase7_v5.rs`.
  Nur die Abhängigkeiten von `scry-update`, kein Netz, kein Windows. 6 Gegenproben, alle grün:
  - `hoechstens_ein_neustart_nach_dem_update`: Installer-Start → Neustart → …, über alle
    Kombinationen der Rechte; höchstens ein Neustart, ohne Erhöhung keiner.
  - `ein_absichtlich_erhoehtes_scry_bleibt`: ohne Marke (leer, `--settings`, `--autostart`,
    Anfrage, ähnliche Wörter) kein Neustart.
  - `auswahl_und_angebot_decken_sich_ohne_rueckschritt`: das Raster aus Tags, Kennzeichen,
    Kanälen und laufenden Versionen, mit dem Weg über JSON.
  - `ein_falsches_tag_verdraengt_kein_gueltiges_release`: `v0.4.0+build.1` oder `vv0.4.0` vor
    oder nach `v0.3.0`.
  - `bestehende_eintraege_in_update_json_bleiben_gueltig`: Ein Release und eine Vorabversion im
    bisherigen Format werden weiter angeboten.
  - `restart_required_kommt_als_null_oder_text_an`: Die Serialisierung passt zum Typ der
    Oberfläche.
- `review-tests/phase-7-attempt-5.test.ts`, gehört nach `ui/src/review/phase-7-attempt-5.test.ts`.
  5 Gegenproben, alle grün:
  - `trapFocus` ohne erreichbares Element (Fokus bleibt auf dem Dialog);
  - gesperrte Knöpfe werden übersprungen, `data-autofocus` hat Vorrang;
  - Shift+Tab vom Dialog selbst geht zum letzten Element;
  - ist der Auslöser beim Schließen entfernt, gibt es keinen Fehler, und danach hält niemand Tab
    fest;
  - `backendCodes` findet mehrzeilige Aufrufe, und jeder Code hat einen Text.
- Beide liefen als vorübergehende Kopie am Zielort und wurden danach entfernt. Produktcode wurde
  nicht geändert.

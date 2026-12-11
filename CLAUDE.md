# Arbeitsregeln für dieses Repository

## Abnahme durch Review-Agenten (verbindlich)

Jede Phase der [Roadmap](docs/roadmap.md) und jede wesentliche Änderung gilt erst als fertig, wenn
ein **unabhängiger Review-Agent** sie abgenommen hat. Wesentlich sind neue Crates, neue
Integrationen, Umbauten der Oberfläche und geändertes Verhalten. Kleine Doku- oder
Tippfehler-Korrekturen brauchen keine Abnahme.

- **Bewertung:** Der Reviewer vergibt eine Note von 1–10 nach den Kriterien und Gewichten in
  [docs/reviews/README.md](docs/reviews/README.md). **Bestanden ab 8.5.**
- **Durchgefallen:** Die Befunde werden behoben, dann prüft ein neuer Review-Agent erneut. Pro
  Phase sind **höchstens vier Runden** vorgesehen. Liegt die Note danach noch unter 8.5, geht die
  Arbeit weiter; die offenen Befunde stehen unter „Offene Punkte“ und werden dem Auftraggeber
  gemeldet.
- **Berichte:** Jeder Bericht wird unverändert als `docs/reviews/phase-<n>-attempt-<m>.md`
  abgelegt (auf Deutsch, mit Kriterientabelle, gewichteter Rechnung, Status der früheren Befunde
  und neuen Befunden mit Schweregrad und Datei:Zeile, dazu was für 8.5 fehlt). In
  `docs/reviews/README.md` kommen eine Zeile in der Tabelle und der Stand unter „Offene Punkte“.
- **Nachträge:** Code, der nach einer bestandenen Phase hinzukommt, bekommt einen
  Nachtrags-Review derselben Phase.
- **Unabhängigkeit:** Der Reviewer ändert keinen Produktcode. Seine Tests legt er unter
  `review-tests/` ab; wer die Befunde behebt, übernimmt sie in die regulären Test-Suites.

## Branches und Releases

- **`main`** ist Standard-Branch und Release-Kanal: Jeder Stand ist ein Release mit Tag `vX.Y.Z`.
  Änderungen kommen nur per PR von `dev` (Merge-Commit, nie Squash oder Rebase).
- **`dev`** ist der Entwicklungs-Branch: Feature-, Fix- und Dependabot-PRs gehen dorthin. Keine
  direkten Pushes auf `main` oder `dev`; gemergt wird nach Review mit Note und grüner CI.
- Jeder Push auf `dev` baut einen **Testbuild** (Version unverändert, sichtbar als
  `X.Y.Z (build N)`, N = `git rev-list --count HEAD`), jeder Push auf `main` veröffentlicht `vX.Y.Z`.
- **Wann ein Release fällig ist, welche Version es bekommt und der Ablauf** (Versions-PR nach
  `dev`, Release-PR `dev` → `main`) stehen in [docs/releasing.md](docs/releasing.md); Claude
  entscheidet nach dieser Regel.

## Vorgaben des Auftraggebers

- Anspruch: Enterprise-Qualität, alle Komfortfunktionen, durchdacht und strukturiert; modernes
  Aussehen und geringe Last.
- Anbindungen für alle Homelab-Systeme (Bestand: Obsidian `homelab-docs/`). Interne Adressen,
  Hostnamen und Zugangsdaten gehören **nicht** ins Repository; Beispiele nutzen
  `example.internal`, die echte Konfiguration liegt beim Nutzer.
- Secrets: Windows Credential Manager als Standard, HashiCorp Vault optional.
- KI-Werkzeuge (Claude Code, Codex) nur über die offiziellen CLIs mit der Anmeldung des Nutzers.
  Scry liest, kopiert oder speichert deren Anmeldedaten nie.
- Statusanzeige später in der Statusleiste von Tessera (`tessera-wm`) über IPC.
- Kein Zugriff auf den Chrome-Browser des Nutzers; Oberflächen werden mit Unit- und
  Komponententests geprüft.
- **Keine Modellnamen** in Code, Doku oder Commit-Nachrichten.

## Technische Regeln

- **Toolchain:** Rust 2024, MSRV 1.90 (Vorgabe von Tauri 2.12), `windows` 0.62; Oberfläche Svelte 5 + TypeScript (strict).
- **Lints:** `unwrap`/`expect` sind außerhalb von Tests verboten. Jeder `unsafe`-Block braucht einen
  `// SAFETY:`-Kommentar. Secrets nur als `SecretString` (kein `Debug`/`Display` im Klartext).
- **Schichten:** Fachlogik liegt in UI-unabhängigen Crates und ist ohne Fenster testbar. Die
  Tauri-App (`app/`) ist nur Klebstoff.
- **Prüfungen vor jedem Commit:**
  - `cargo fmt --all -- --check`
  - `cargo clippy --workspace --all-targets -- -D warnings`
  - `cargo test --workspace`
  - Oberfläche: `npm run check` und `npm test` in `ui/`
- **Generierte Dateien** erzeugt man mit `SCRY_BLESS=1` neu (Schema: `cargo test -p scry-config`).

## CI: lokal prüfen, einmal pushen, nur grün mergen (verbindlich seit 11.12.2026)

Agenten pushen mit dem Konto des Auftraggebers; jeder rote **oder abgebrochene** CI-Lauf geht
als Mail an ihn. Branch-Schutz mit Pflicht-Checks gibt es nicht, die Regel hängt an jedem
Agenten.

- **Vor jedem Push lokal prüfen**, mit den Prüfungen oben. Was im Container nicht läuft (etwa
  Windows-Teile), vor dem Push nennen und im CI-Lauf abwarten.
- **Commits sammeln und einmal pushen.** Ein weiterer Push kann den laufenden Lauf abbrechen
  (`cancel-in-progress`), auch das gibt eine Mail.
- **Nie Commit und Merge direkt nacheinander.** Gemergt wird erst, wenn alle Checks des letzten
  Commits grün sind.
- Werkzeugversionen in der CI pinnen (Actions, Toolchains, SDKs).

## helen (PC des Auftraggebers)

- Repositories liegen auf helen **nur unter `F:\Repositories\GitHub\<repo>`**. Direkt unter
  `F:\Repositories` sind Repositories verboten, auch temporäre Klone, Test-Klone und Worktrees.
  Vor jedem `git clone`, `gh repo clone` oder `git worktree add` den Zielpfad ausschreiben, auch
  in Anweisungen an andere Sitzungen; Pfade nie raten.
- helen hat kein Wake-on-LAN. Eingeschaltet wird sie über Home Assistant (Homelab-Doku im
  Obsidian-Vault), danach meldet sich der Auftraggeber selbst an.
- Bei Fragen zum Homelab zuerst die Doku im Vault (`homelab-docs/`) lesen, Logs zuerst über den
  zentralen Logserver, erst danach auf den Systemen selbst nachsehen.

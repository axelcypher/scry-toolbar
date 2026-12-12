# Review Phase 2 – Nachtrag (Versuch 20): Latinum Glas und neues App-Symbol

**Note: 8.9 / 10** – BESTANDEN (Schwelle 8.5)

Reviewer: unabhängiger Review-Agent, Reasoning high

**Geprüfter Stand:** Commit `ffdcc72` („fix(ui): Befunde aus Phase 2 Versuch 19 (8.4) behoben“) auf `9ffc7b0`.

- Gesamtgegenstand: `git diff origin/dev ffdcc72`.
- Behebung: `git diff 9ffc7b0 ffdcc72`, 20 Dateien, +316/−87:
  - 81 Schriftgrößen auf `calc(Npx * var(--font-scale))` umgestellt;
  - `MIN_HEIGHT` 56 → 50;
  - `--text-faint` hell `#767676` → `#6b6b6b`;
  - neue Reviewer-Tests `ui/src/review/phase-2-attempt-19.test.ts`;
  - Testtitel, Kommentar in `types.ts` und Vorschau-Mock angepasst;
  - Bericht 19 abgelegt.

Geprüft im eigenen Worktree, der danach entfernt wurde. Kein Produktcode geändert.

**Vorgaben:** `designsystem/groessen.md`, `designsystem/tokens-windows.md`.

Vorheriger Bericht: [phase-2-attempt-19.md](phase-2-attempt-19.md) (8.4, nicht bestanden).

## Zusammenfassung

**M1 ist wirksam behoben.** Alle 81 festen Pixel-Schriftgrößen aus Versuch 19 rechnen jetzt `--font-scale` ein. Jede Zeile der Behebung ist eine reine Ersetzung des Werts. Bei 1.0 bleiben alle Größen exakt wie in `groessen.md`, bei 1.5 wachsen sie alle mit:

| `font_scale` | Grundtext / Titel | Suchfeld | Untertitel | Badge | Abschnittskopf | `kbd` |
|---|---|---|---|---|---|---|
| 1.0 | 13 | 16 | 12 | 11 | 11 | 11 |
| 1.5 | 19.5 | 24 | 18 | 16.5 | 16.5 | 16.5 |

**Die festen Höhen bleiben fest.** Das ist vertretbar, denn bei 1.5 wird kein Text abgeschnitten:

- Ergebniszeile: 44 px; Titel und Untertitel brauchen zusammen 45 px und stehen je 0.5 px über. Die Zeile hat kein `overflow: hidden`, Unterlängen sind sichtbar.
- Suchleiste: 48 px mit 24-px-Schrift.
- Statuszeile, Fußzeile mit `kbd`, Aktionsmenü (28 px) und Filterfeld passen.
- Einstellungen: Knöpfe, Felder und Auswahllisten (26 px), Navigation (30 px) und Badges passen. Setting-Zeilen wachsen über `min-height` mit.

Gerendert in beiden Schemata. Bei 1.5 werden lange Optionen in Auswahllisten seitlich gekürzt. Das ist Folge der festen Feldbreite und gab es schon auf `origin/dev` (dort feste 28 px).

**N1 und N2 sind behoben.** N3 ist weitgehend behoben, N4 teilweise. Neu sind nur zwei niedrige Punkte. Alle Prüfungen sind grün.

## Prüfungen

| Prüfung | Ergebnis |
|---|---|
| `cargo fmt --all -- --check` | sauber |
| `cargo clippy --workspace --exclude scry-app --all-targets -- -D warnings` | sauber |
| `cargo test --workspace --exclude scry-app` | 881 bestanden, 0 fehlgeschlagen, 1 ignoriert (65 Suiten) |
| `cargo clippy -p scry-app --all-targets --target x86_64-pc-windows-gnu -- -D warnings` | sauber; die App-Tests laufen in der Windows-CI |
| `npm ci`, `npm run check` (in `ui/`) | 0 Fehler, 0 Warnungen (4530 Dateien) |
| `npm test` (in `ui/`) | 45 Dateien, 379 Tests bestanden (+3 neue) |
| Gegenprobe zum neuen Wächter-Test | eine Schriftgröße in `ResultRow.svelte` vorübergehend auf `12px` zurückgesetzt: Test schlägt korrekt fehl. Danach zurückgesetzt. |
| Rendering (headless Chromium, Playwright, Vite nur an `127.0.0.1:5174`) | Launcher mit eigenem Mock-Gerüst (5 Treffer, Badges aller Töne, Statuszeile, Aktionsmenü) bei 1.0 und 1.5. Einstellungen über `ui/preview` mit `font_scale` 1.0/1.5, hell und dunkel. Gesucht wurde nach Elementen mit `overflow: hidden`, deren Inhalt höher ist als die Box: keine außer `.sr-only`. Gerüst, Server und Bilder danach entfernt. Der Chrome-Browser des Nutzers wurde nicht benutzt. |

## Kriterien

| Kriterium | Gewicht | Note | Begründung |
|---|---|---|---|
| Korrektheit & Robustheit | 30 % | 9.0 | Die Schriftgröße wirkt wieder auf alle Texte (M1), gemessen in Launcher und Einstellungen. Bei 1.5 wird nichts abgeschnitten. `MIN_HEIGHT` entspricht der Leiste mit Rand. `--text-faint` hell hat ≈ 4.8:1 auf `#f3f3f3`. Rest: Ergebniszeilen sind bei 1.5 randlos eng, Auswahllisten kürzen seitlich (wie bisher). |
| Feature-Vollständigkeit | 20 % | 9.0 | Unverändert vollständig. Der Vorschau-Mock zeigt jetzt den neuen Standard-Akzent je Schema. Segmente statt Liste bzw. Knopf (Mockup 20) bleiben bewusst aus. |
| Sicherheit | 15 % | 9.5 | Keine neuen Rechte, Eingaben, Netzwege oder `unsafe`-Blöcke. |
| Testqualität & Abdeckung | 15 % | 8.5 | Neu getestet sind: Schriftgrößen-Wächter (wirksam, Gegenprobe), Ersatz-Akzent je Schema, `contrastText`, `scry` → `ScryMark`. Testtitel sind korrigiert. Abzug: Der Wächter erfasst die `font:`-Kurzform und `style:font-size` nicht (N2). Für Größen-Tokens und Mindesthöhe gibt es keinen Test. |
| Codequalität & Architektur | 10 % | 8.0 | Die Behebung ist konsequent, aber 81-mal derselbe `calc(...)` statt der vorgeschlagenen Größen-Tokens (N2). Weiter offen: doppelte Markdown-Stile und der tote Weg der Windows-Akzentfarbe (Rest von N4). |
| Dokumentation | 10 % | 8.5 | Der Kommentar in `types.ts` und der Rust-Kommentar zu `MIN_HEIGHT` sind korrekt. Abzug: Der Stand unter „Offene Punkte“ fehlt (N1). |

**Gewichtete Rechnung:** 0.30 × 9.0 + 0.20 × 9.0 + 0.15 × 9.5 + 0.15 × 8.5 + 0.10 × 8.0 + 0.10 × 8.5 = 2.70 + 1.80 + 1.425 + 1.275 + 0.80 + 0.85 = **8.85**, gerundet **8.9**.

## Status der Befunde aus Versuch 19

| Befund | Status |
|---|---|
| P2v19-M1 (Schriftgröße wirkt nur auf Grundtext) | **behoben.** 81 Stellen in 12 Dateien skalieren, gemessen bei 1.0 und 1.5. Wächter-Test in `phase-2-attempt-19.test.ts:26-36`. Feste Höhen bleiben; geprüft, dass bei 1.5 nichts abgeschnitten wird. |
| P2v19-N1 (`MIN_HEIGHT` 56) | **behoben.** `app/src/launcher.rs:21` setzt 50 (48 + 2 × 1 px Rand), mit Kommentar. |
| P2v19-N2 (`--text-faint` hell) | **behoben.** `ui/src/styles/base.css:82` setzt `#6b6b6b` (≈ 4.8:1). |
| P2v19-N3 (Tests) | **weitgehend behoben.** Ersatz-Akzent, `contrastText` und `ScryMark` sind getestet, die Titel in `phase-2-attempt-10.test.ts:57` und `SchemaForm.test.ts:139` korrigiert. Für die Größen-Tokens gibt es weiter keinen Test. |
| P2v19-N4 (Reste, Doppelungen) | **teilweise behoben.** `types.ts:155` und `ui/preview/settings-preview.ts:49` sind korrigiert. Offen: Die Windows-Akzentfarbe wird weiter gelesen und löst Neuladen aus (`crates/win/src/theme.rs:52`, `app/src/lib.rs:332`). Die Markdown-Stile stehen weiter doppelt (`Preview.svelte:35-125`, `AnswerView.svelte:288-380`); die Behebung hat beide Kopien gleich geändert. |
| P2v18-N1, P2v18-N2 und älter | unverändert (nicht Gegenstand) |

## Geprüfte Fragen ohne Befund

- **Verhalten bei 1.0:** Alle Werte entsprechen genau `groessen.md` (Grundtext 13, klein 12, Suchfeld 16, Seitentitel 18). Die Behebung ändert die Optik bei Standardgröße nicht.
- **Feste Zeilenhöhen bei 1.5:** Betroffen sind `kbd` (16 px), Badge und Settings-Badges (18 px). Die Glyphen ragen höchstens minimal über die Zeilenbox; die Eltern schneiden nicht, gerendert ohne Abschnitt.
- **Icon-Glyphen:** `Icon.svelte:156` (`style:font-size` = Symbolgröße × 0.9) skaliert richtigerweise nicht mit, denn das ist eine Symbol- und keine Textgröße.
- **`MIN_HEIGHT` bei 1.5:** Die Suchleiste bleibt 48 px hoch, das 24-px-Suchfeld passt. 50 ist auch dann die richtige Untergrenze.
- **Vorschau-Mock:** `accent` und `system_accent` folgen dem Schema (`#f2f2f2` / `#1f1f1f`), passend zu `appearance.rs` und `theme.ts`.

## Neue Befunde

### P2v20-N1 (Niedrig): Stand unter „Offene Punkte“ fehlt

`docs/reviews/README.md` hat die Tabellenzeile für Versuch 19 (Zeile 51). Unter „Offene Punkte“ endet Phase 2 aber mit dem Stand nach Versuch 18 (`README.md:485`). `CLAUDE.md` verlangt für jeden Bericht einen Stand dort. Vorschlag: einen Eintrag „Latinum Glas, App-Symbol (Stand nach Versuch 19/20)“ mit den noch offenen Resten von N4 und N2 unten.

### P2v20-N2 (Niedrig): Schriftgrößen ohne Tokens, Wächter mit Lücken

- Die Skalierung steht 81-mal als `calc(Npx * var(--font-scale))` im Code, verteilt auf 12 Dateien (z. B. `ui/src/launcher/ResultRow.svelte:133`, `ui/src/settings/settings.css`). Größen-Tokens in `base.css` (`--fs-xs/sm/title/page/query`) wären die eine Stelle, an der Skala und Stufen aus `groessen.md` zusammenkommen.
- Der Wächter (`ui/src/review/phase-2-attempt-19.test.ts:30`) prüft nur `font-size:`. Eine `font: 12px …`-Kurzform oder `style:font-size` würde unbemerkt durchrutschen. Heute gibt es keine solche Textstelle.

## Was gut ist

- M1 ist vollständig und mechanisch sauber behoben: jede der 81 Stellen, keine Nebenänderung. Der Wächter-Test verhindert Rückfälle wirksam.
- Die Abwägung „Schrift skaliert, Höhen fest“ ist sichtbar durchdacht: einzeilige Elemente mit `nowrap` und Ellipse, Setting-Zeilen mit `min-height`.
- Die Gegenproben aus Versuch 19 sind wie verlangt als reguläre Tests übernommen. Der Kommentar zu `MIN_HEIGHT` begründet den Wert.

## Was für 8.5 fehlt

Keine Punkte offen.

Empfohlen:

- „Offene Punkte“ nachtragen (N1).
- Größen-Tokens einführen und den Wächter um `font:` erweitern (N2).
- Die Reste von N4 beseitigen: toter Akzent-Weg, doppelte Markdown-Stile.

## Reviewer-Tests

Keine Datei unter `review-tests/` abgelegt. Die Gegenprobe zum Wächter (Schriftgröße vorübergehend zurückgesetzt, Test schlägt fehl) und das Render-Gerüst liefen nur vorübergehend im Worktree. Der Worktree ist entfernt.

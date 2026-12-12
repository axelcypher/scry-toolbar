# Review Phase 2 – Nachtrag (Versuch 19): Latinum Glas und neues App-Symbol

**Note: 8.4 / 10** — NICHT BESTANDEN (Schwelle 8.5)

Reviewer: unabhängiger Review-Agent, Reasoning high

Geprüfter Stand: Commit `9ffc7b0` („feat(ui): Latinum-Glas-Design und neues App-Symbol“), ein Commit auf `origin/dev` (`6ba5944`). Gegenstand ist `git diff origin/dev 9ffc7b0` (35 Dateien, +1616/−550):

- Tokens und Grundstile: `ui/src/styles/base.css` (Schleier `#161616`, Weiß-Stufen, gedämpfte Statusfarben mit Fläche und Rand, Größen 26/30/40/44/28, Ecken 4/6/8, globaler Fokusrahmen, Bildlaufleisten);
- Launcher: `Launcher.svelte`, `ResultRow.svelte`, `ActionPanel.svelte`, `Preview.svelte`, `AnswerView.svelte` (nur Stile);
- Einstellungen: `settings/settings.css` (neu geschrieben), `Settings.svelte` (Seiteninhalt in `<div class="page">`), Seiten `Ai`, `Audit`, `Diagnostics`, `LocalStatus`, `Providers`, `Secrets`, `Updates` (Stile; in `Updates` ein `aria-hidden`-Radiopunkt im Angebotsknopf);
- Standard-Akzent Weiß bzw. Fast-Schwarz im hellen Design: `app/src/appearance.rs`, `ui/src/lib/theme.ts`, `Field.svelte`, `texts.ts`, `labels.ts`, `types.ts`, `crates/config/src/model.rs`, Schema;
- App-Symbol: `app/icons/*`, `ui/src/lib/ScryMark.svelte`, `Icon.svelte` (`scry` → `ScryMark`);
- Tests: `SchemaForm.test.ts` (Texte), `ui/src/review/phase-2-attempt-10.test.ts` (Prüfung der Feld-Tokens angepasst), Rust-Tests in `appearance.rs`;
- Doku: `CHANGELOG.md`, `docs/configuration.md`, `docs/settings.md`.

Vorgaben: `designsystem/groessen.md` (Tabelle Windows), `designsystem/tokens-windows.md`, Mockups `designsystem/scry/preview/Scry-*.jpg` (Stichproben 02 und 20).

Vorheriger Bericht: [phase-2-attempt-18.md](phase-2-attempt-18.md) (Note 8.9, bestanden, geprüft `5692437`).

## Zusammenfassung

**Die Umstellung ist gründlich und folgt den Vorgaben.** Ich habe alle Seiten der Einstellungen in beiden Farbschemata gerendert, dazu Launcher, Aktionsmenü, Bestätigung und KI-Antwort. Die Tokens entsprechen `tokens-windows.md` Wert für Wert: Flächen 4/8/12/16 %, Rand 10/8/14/35 %, Text `#f2f2f2`/`#a6a6a6`/`#8b8b8b`/`#6f6f6f`, Statusfarben mit Fläche (12 %) und Rand (30 %), Menü `#0c0c0c` mit 95 %. Die Größen entsprechen `groessen.md`: Knöpfe und Felder 26, Symbolknöpfe 26 × 26, Navigationseinträge 30, Einstellungszeilen ab 40 mit Innenabstand 6/14, Ergebniszeilen 44, Suchfeld 48 mit Schrift 16, Menüeinträge 28, Schalter 32 × 18, Seitentitel 18/600, Ecken 4/6/8, Seitenrand 16 und 12 zwischen Blöcken.

Von Violett und `--accent-rgb`-Tönungen ist im Produktcode nichts übrig. `--accent-rgb` wird noch gesetzt, aber nirgends gelesen. Dropdown-Listen sind deckend: `select option` nutzt `--field-solid` (dunkel `#0c0c0c`, hell `#ffffff`), dazu kommt `color-scheme`. Fokus ist überall sichtbar: global `:focus-visible` mit 2 px Akzent, Felder mit `:focus`. Die Markup-Änderungen ändern kein Verhalten. Alle Prüfungen sind grün.

**Ein Befund verhindert das Bestehen (M1):** Die Einstellung *Schriftgröße* (`appearance.font_scale`, 0.8–1.5) wirkt fast nirgends mehr. Bisher waren alle Schriftgrößen relativ (`em`) und skalierten mit. Jetzt sind etwa 80 Größen feste Pixelwerte. Nur der Grundtext folgt noch der Einstellung. Gemessen bei 1.5: Titel 19.5 px, aber Suchfeld 16, Untertitel 12, Badges 11, Fußzeile 12 px. Die Hilfe verspricht „Vergrößert oder verkleinert alle Texte“. Laut Auftrag sollte sich am Verhalten nichts ändern.

Dazu kommen vier kleine Punkte:

- `MIN_HEIGHT` passt nicht mehr zur neuen Suchleiste (N1).
- Ein Text-Ton im hellen Design hat knappen Kontrast (N2).
- Tests fehlen oder tragen veraltete Titel (N3).
- Es gibt Reste und Doppelungen (N4).

## Prüfungen

| Prüfung | Ergebnis |
|---|---|
| `cargo fmt --all -- --check` | sauber |
| `cargo clippy --workspace --exclude scry-app --all-targets -- -D warnings` | sauber, 0 Warnungen |
| `cargo test --workspace --exclude scry-app` | 881 bestanden, 0 fehlgeschlagen, 1 ignoriert (65 Suiten) |
| `cargo clippy -p scry-app --all-targets --target x86_64-pc-windows-gnu -- -D warnings` | sauber; die Tests des App-Crates (`appearance.rs`) laufen nur in der Windows-CI und sind hier nicht ausgeführt |
| `npm ci`, `npm run check` (in `ui/`) | 0 Fehler, 0 Warnungen (4529 Dateien) |
| `npm test` (in `ui/`) | 44 Dateien, 376 Tests bestanden |
| Gegenprobe Schriftgröße (vorübergehend `ui/src/review/zz-review-19.test.ts`) | **schlägt fehl**: 81 feste `px`-Schriftgrößen ohne `--font-scale` in 12 Dateien (auf `origin/dev`: 0, außer `body`); danach entfernt |
| Gegenprobe Ersatz-Akzent (`applyTheme` mit ungültiger Farbe, hell/dunkel; `contrastText('#f2f2f2')`) | bestanden (`#1f1f1f`/`#ffffff`, `#f2f2f2`/`#161616`); danach entfernt |
| Rendering in headless Chromium (Playwright) | Einstellungen (`ui/preview/settings.html` mit Mock, Akzent auf den neuen Standard gesetzt) mit allen Seiten, hell und dunkel, mit Fokus per Tab und aufgeklappten Integrationen. Launcher mit Suche, Auswahl, Badges aller Töne, Vorschau, Aktionsmenü, Bestätigung und KI-Antwort; dazu Layout-Messung mit dem Reviewer-Gerüst aus Versuch 18. Vite nur an `127.0.0.1:5174`, danach beendet, alle temporären Dateien entfernt. Der Chrome-Browser des Nutzers wurde nicht benutzt. |

Layout nach der Umstellung, gemessen mit dem Gerüst aus Versuch 18:

- Suche mit 12 Zeilen bei `avail` 693: 651 px. Die Liste passt jetzt ganz (44 × 12 + 12 = 540 < 582).
- KI-Antwort bei 693 / 400: 692 / 399 px. Rückfragefeld und Fußzeile liegen im Fenster.
- Leerer Launcher ohne Statuszeile: 50 px (siehe N1).

Die Grenzen aus Versuch 18 gelten weiter.

## Kriterien

| Kriterium | Gewicht | Note | Begründung |
|---|---|---|---|
| Korrektheit & Robustheit | 30 % | 8.0 | Tokens, Größen, Fokus, Hover und Auswahl stimmen in beiden Schemata. Dropdowns sind deckend, Statusfarben gedämpft, keine Violett-Reste. Hauptknopf weiß mit dunkler Schrift, im hellen Design umgekehrt. Schalter: aus als Umriss, an gefüllt. Die neue Seitenstruktur (`.page` scrollt, Kopf bleibt) ändert kein Verhalten. Abzüge: Die Schriftgröße wirkt nur noch auf den Grundtext (M1). Der leere Launcher ist 6 px höher als sein Inhalt (N1). `--text-faint` hat im hellen Design knappen Kontrast (N2). |
| Feature-Vollständigkeit | 20 % | 9.0 | Alle Fenster, Seiten, Dialoge und Menüs sind umgestellt: Launcher, Vorschau, Aktionsmenü, Bestätigung, KI-Antwort; Einstellungen mit Navigation, Formularen, Karten, Hinweisen, Schließen-Rückfrage, Update-Dialog, Diagnose, Audit-Tabelle, Über. Standard-Akzent und App-Symbol (Installer, Infobereich, eingebautes `scry`) sind umgesetzt. Abzug: Die Entwickler-Vorschau zeigt noch Violett (N4). Akzentfarbe und Hintergrund sind wie bisher Liste bzw. Knopf statt Segmente wie im Mockup 20. Das ist vertretbar, weil sich das Verhalten nicht ändern sollte. |
| Sicherheit | 15 % | 9.5 | Keine neuen Rechte, Eingaben, Netzwerkwege oder `unsafe`-Blöcke. Das SVG von `ScryMark` ist statisch. |
| Testqualität & Abdeckung | 15 % | 7.5 | Die geänderten Tests betreffen nur Texte und Designwerte, Verhalten wird nicht verwässert. Der Rust-Test prüft jetzt auch den hellen Standard. Abzüge: kein Test für die Ersatzfarbe in `theme.ts`, für `contrastText`, für `ScryMark` als `scry`-Symbol, für die Größen-Tokens oder für `font_scale`. Der Reviewer-Test aus Versuch 10 ist begründet angepasst, trägt aber einen Titel, der nicht mehr stimmt. Gleiches gilt für einen Testtitel in `SchemaForm.test.ts` (N3). |
| Codequalität & Architektur | 10 % | 8.0 | Die Tokens sind sauber benannt und an einer Stelle. Statusfarben gibt es als Dreiergruppe, das helle Schema ist vollständig gespiegelt. `settings.css` ist gut gegliedert und kommentiert. Abzüge: etwa 80 feste Pixel-Schriftgrößen statt Größen-Tokens (Ursache von M1). Die Markdown-Stile (`--code-block`, `h1–h6`, `pre`, `code`) stehen doppelt in `Preview.svelte` und `AnswerView.svelte`. Die Windows-Akzentfarbe wird weiter gelesen und löst Neuladen aus, obwohl sie nicht mehr gilt (N4). |
| Dokumentation | 10 % | 8.5 | `CHANGELOG`, `docs/configuration.md:76`, `docs/settings.md:76-77,87`, Schema, Modell-Kommentar, Hilfe- und Feldtexte sind nachgezogen und konsistent. Abzug: Kommentar in `ui/src/lib/types.ts:155` („else the one of Windows“, N4). |

**Gewichtete Rechnung:** 0.30 × 8.0 + 0.20 × 9.0 + 0.15 × 9.5 + 0.15 × 7.5 + 0.10 × 8.0 + 0.10 × 8.5 = 2.40 + 1.80 + 1.425 + 1.125 + 0.80 + 0.85 = **8.40**, gerundet **8.4**.

## Status der offenen Punkte von Phase 2

| Befund | Status |
|---|---|
| P2v18-N1 (Antwortansicht 1 px kürzer als möglich) | **offen**, unverändert (gemessen 692/693, 399/400; nicht Gegenstand) |
| P2v18-N2 (eigene Tests, Hilfe zu *Sichtbare Ergebnisse*, doppelte Formel) | **offen**, unverändert: Reviewer-Tests aus Versuch 18 nicht übernommen, `labels.ts:28` nennt die KI-Antwort nicht, Formel weiter in `Launcher.svelte:79-80` und `AnswerView.svelte` (nicht Gegenstand) |
| P2v16-N3, P2v15-N2, P2v14-N3, P2v13-N4, P2v12-N2, aus Versuch 11, 9 und 7 | unverändert (nicht Gegenstand) |

## Geprüfte Fragen ohne Befund

- **Kontrast im hellen Design:** Text `#161616`, gedimmt `#5c5c5c` (≈ 6.1:1 auf `#f3f3f3`) und Warnung `#8a6510` (≈ 4.6:1) sind lesbar. Die Badges in Grün, Gelb, Rot und Blau sind auf ihrer getönten Fläche gut lesbar (gerendert). Der Akzent `#1f1f1f` hat weiße Schrift; Schalter und Hauptknopf sind dunkel mit hellem Knopf bzw. Text. Einzig `--text-faint` ist knapp (N2).
- **Fokusanzeige:** Global gilt `:focus-visible` mit 2 px Akzent (`base.css:163-166`). Felder und Listen haben `:focus` mit Rahmen, Schalter einen eigenen Rahmen. Navigation, Knöpfe und Kartenköpfe zeigen den Ring (gerendert per Tab, hell und dunkel). Suchfeld, Rückfragefeld und Aktionsfilter haben bewusst keinen Ring. Sie sind jeweils das einzige, automatisch fokussierte Eingabefeld; Rückfrage und Filter zeigen den Fokus über `--border-strong`.
- **Hover und Auswahl:** Navigation, Menüeinträge und Ergebniszeilen nutzen `--surface-hover` (12 %) bzw. `--selected` (16 %) wie die Tokens. Gedrückt ist `--pressed`. Der Hauptknopf unter der Maus nutzt `brightness(0.92)`, das ergibt etwa `#dedede` (Token `#d9d9d9`).
- **Dropdown-Listen:** `select option { background-color: var(--field-solid) }` in `settings.css` und `color-scheme` je Schema. Das Feld selbst ist durchscheinend (8 %), die Liste deckend. Die Anpassung des Reviewer-Tests aus Versuch 10 entspricht dem.
- **Svelte-Markup:** Der `.page`-Wrapper in `Settings.svelte` bindet nichts anders. Er ist immer vorhanden, deshalb bleibt der Scrollstand beim Seitenwechsel wie bisher erhalten. Es gibt keinen Code, der `.content` scrollt. Der Radiopunkt in `Updates.svelte` ist `aria-hidden` und ändert den zugänglichen Namen des Knopfs nicht. `Secrets` tönt die Zeile nur, solange der Lösch-Knopf ohne `.ghost` sichtbar ist (Rückfrage).
- **`appearance.rs`:** `theme` ist vor der Wahl des Standards schon aufgelöst (`System` → hell/dunkel). Eine eigene Farbe hat weiter Vorrang. `system_accent` behält den Namen und ist dokumentiert. Die Tests decken dunkel, hell und die eigene Farbe ab. Clippy für Windows ist sauber.
- **App-Symbol:** `icon.ico` enthält 16, 24, 32, 48, 64, 128 und 256 px; die PNGs sind RGBA. `tauri.conf.json` verweist unverändert auf diese Dateien, die Infobereich-Leiste nutzt das Fenstersymbol. `ScryMark` rechnet die Strichstärke korrekt auf das 56er-Raster um (1.75 px-äquivalent) und ist bei 16 und 96 px sauber zentriert (gerendert).
- **Layout-Logik:** `--row-height` ist jetzt 44. `listMax` und `answerMax` rechnen damit; die Messung aus Versuch 18 stimmt weiter.

## Neue Befunde

### P2v19-M1 (Mittel): *Schriftgröße* wirkt nur noch auf den Grundtext

Auf `origin/dev` waren alle Schriftgrößen außer `body` relativ (`0.78em`, `1.25em` …) und folgten `--font-scale`. Jetzt sind sie feste Pixelwerte, zum Beispiel:

- `ui/src/launcher/Launcher.svelte:793` (Suchfeld, 16px);
- `ui/src/launcher/ResultRow.svelte:133` (Untertitel, 12px);
- `ui/src/styles/base.css:149` (`kbd`, 11px);
- `ui/src/settings/settings.css:98` (Seitentitel, 18px);

insgesamt 81 Stellen in 12 Dateien. Nur `body` (`base.css:131`, `calc(13px * var(--font-scale))`) und alles, was davon erbt, skaliert noch.

Gemessen im Launcher (headless Chromium, `font_scale` über `ui_state_get`):

| `font_scale` | Grundtext / Titel | Suchfeld | Untertitel | Badge | Abschnittskopf | Fußzeile / Statuszeile |
|---|---|---|---|---|---|---|
| 1.0 | 13 | 16 | 12 | 11 | 11 | 12 |
| 1.5 | **19.5** | 16 | 12 | 11 | 11 | 12 |

Bei 1.5 ist das Suchfeld kleiner als die Ergebnistitel. In den Einstellungen bleiben Seitentitel, Hilfetexte, Bereiche und Badges gleich. Die Hilfe (`ui/src/settings/labels.ts:27`) sagt „Vergrößert oder verkleinert alle Texte“, die Doku nennt `font_scale` „Text scale“ (`docs/configuration.md:80`). Der Auftrag sagt, dass sich Verhalten sonst nicht ändern soll. Für Nutzer mit größerer Schrift ist das ein spürbarer Rückschritt.

Vorschlag: Größen-Tokens in `base.css`, die die Einstellung einrechnen, zum Beispiel:

```css
--fs-xs: calc(11px * var(--font-scale));
--fs-sm: calc(12px * var(--font-scale));
--fs-title: calc(14px * var(--font-scale));
--fs-page: calc(18px * var(--font-scale));
--fs-query: calc(16px * var(--font-scale));
```

Diese Tokens an allen Stellen verwenden. Alternativ relativ zum Grundtext (`12/13 ≈ 0.923em`). Dazu ein Test, der feste `px`-Schriftgrößen ohne `--font-scale` in `ui/src/**/*.{svelte,css}` verbietet. Die Gegenprobe dieses Reviews tut genau das und kann übernommen werden:

```ts
for (const m of css.matchAll(/font-size:\s*([^;]+);/g)) {
  const v = m[1]!.trim();
  if (/\dpx\b/.test(v) && !v.includes('--font-scale')) bad.push(`${file}: ${v}`);
}
expect(bad).toEqual([]);
```

Ob die festen Höhen (Zeilen 44/40/30, Knöpfe 26) bei 1.5 mitwachsen sollen, ist eine Abwägung. Mindestens sollte der Text in ihnen nicht abgeschnitten werden.

### P2v19-N1 (Niedrig): `MIN_HEIGHT` gehört noch zur alten Suchleiste

`app/src/launcher.rs:20` begrenzt die Fensterhöhe nach unten auf 56 px, die Höhe der alten Leiste. Die neue Leiste ist 48 px hoch (`Launcher.svelte:756`). Der leere Launcher ohne Statuszeile und ohne Einträge meldet deshalb 50 px (gemessen: `resized: [50]`). Das Fenster wird 56 px hoch, also 6 px höher als der Inhalt unter dem Rand. Mit Mica oder Acryl und dem Fensterschatten ist dieser Streifen voraussichtlich sichtbar. Das ist aus der Rechnung abgeleitet, im echten Fenster nicht gemessen. Vorschlag: `MIN_HEIGHT` auf 50 (Leiste plus Rand) setzen oder aus dem gemeldeten Wert ableiten.

### P2v19-N2 (Niedrig): `--text-faint` im hellen Design unter 4.5:1

`ui/src/styles/base.css:82` setzt `--text-faint: #767676`. Auf `#f3f3f3` (deckender Ersatz) sind das ≈ 4.1:1. Auf durchscheinendem Hintergrund über hellem Desktop ist es ähnlich. Benutzt wird der Ton für 12-px-Text: Platzhalter, Anbietername in Ergebniszeilen, Bereiche, Hinweis im leeren Launcher. Im dunklen Design hat `#8b8b8b` auf `#161616` ≈ 5.3:1. Vorschlag: etwa `#6b6b6b` (≈ 4.9:1). Das helle Design ist eine Erweiterung des Projekts, die Tokens geben nur dunkel vor; deshalb nur Niedrig.

### P2v19-N3 (Niedrig): Tests

- Ohne Test bleiben die Ersatzfarbe je Schema in `ui/src/lib/theme.ts:33-39`, die neue dunkle Schrift in `contrastText` (`:25`), die Zuordnung `scry → ScryMark` (`ui/src/lib/Icon.svelte:118`) und die Größen-Tokens. Für `theme.ts` gibt es gar keinen Test. Die Gegenprobe dieses Reviews (`applyTheme` mit ungültiger Farbe in hell und dunkel, `contrastText('#f2f2f2')`) ist grün und kann übernommen werden.
- `ui/src/review/phase-2-attempt-10.test.ts:57`: Die Anpassung ist begründet und kommentiert (Feld durchscheinend, Liste deckend). Der Titel „Eingabefelder und Auswahllisten sind in beiden Schemata deckend“ stimmt aber nicht mehr.
- `ui/src/settings/SchemaForm.test.ts:139`: Der Titel „unset shows the Windows colour“ passt nicht mehr zum Inhalt („Default colour“).

### P2v19-N4 (Niedrig): Reste und Doppelungen

- `ui/src/lib/types.ts:155`: „The colour in use: the configured one, else the one of Windows.“ Das ist nicht mehr richtig.
- `ui/preview/settings-preview.ts:49`: Die Entwickler-Vorschau liefert `accent: '#7c5cff'` und `system_accent: '#0078d4'`. Wer die Vorschau öffnet, sieht Violett statt des neuen Standards.
- Die Windows-Akzentfarbe wird weiter gelesen (`crates/win/src/theme.rs:52`), und ihre Änderung lädt die Oberfläche neu (`app/src/lib.rs:332`). Das ist unschädlich, aber toter Weg.
- Die Markdown-Stile (`--code-block`, `h1–h6`, `p`, Listen, `pre`, `code`) stehen fast gleich in `ui/src/launcher/Preview.svelte:35-125` und `ui/src/launcher/AnswerView.svelte:288-380`. Ein gemeinsamer Stil (z. B. in `base.css` unter `.md`) würde Abweichungen verhindern.

## Was gut ist

- Die Tokens bilden `tokens-windows.md` vollständig ab, mit sprechenden Namen (`--raised`, `--pressed`, `--menu`, `--border-fine`, `--*-bg`, `--*-border`). Das helle Schema ist ebenso vollständig gespiegelt.
- Die Größen kommen aus wenigen Variablen (`--control-height`, `--row-height`, `--setting-row-height`, `--menu-item-height`, `--radius*`). Die Ansichten folgen der Tabelle genau.
- Die Statusfarben sind überall gleich gedämpft, als Text, Badge mit Fläche und Rand und Hinweis-Kachel. Rot bleibt Gefahr und Fehler vorbehalten.
- Lange Texte in festen Höhen sind mit `min-width: 0`, `nowrap` und Ellipse abgesichert: Statuszeile, Bestätigung, Toast, Kontokennung.
- Die Rust-Änderung ist klein, kommentiert und getestet, die Doku an allen Stellen nachgezogen.

## Was für 8.5 fehlt

- **M1 beheben:** Alle Schriftgrößen folgen wieder `appearance.font_scale` (Größen-Tokens mit `--font-scale` oder relative Einheiten), dazu ein Test, der feste Pixel-Schriftgrößen verbietet (Gegenprobe oben). Damit steigt Korrektheit auf etwa 9.0 und die Gesamtnote auf etwa 8.7.

Empfohlen, für das Bestehen nicht nötig: N1 (`MIN_HEIGHT`), N2 (`--text-faint` hell), die Gegenprobe zu `theme.ts` übernehmen und die Testtitel korrigieren (N3), Kommentar und Vorschau-Mock anpassen (N4).

## Reviewer-Tests

Keine Datei unter `review-tests/` abgelegt; der Worktree wurde auftragsgemäß entfernt. Die beiden Gegenproben (Schriftgrößen folgen `--font-scale`; Ersatz-Akzent und Schrift auf Akzent je Schema) sind oben beschrieben. Sie liefen vorübergehend als `ui/src/review/zz-review-19.test.ts`: die erste schlägt mit 81 Stellen fehl, die zweite ist grün. Wer M1 behebt, übernimmt beide als `ui/src/review/phase-2-attempt-19.test.ts`.

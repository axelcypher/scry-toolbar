# Review Phase 2 – Launcher shell (Nachtrag, Einstellungsfenster wie Castellan), Versuch 21

**Note: 8.9 / 10** – BESTANDEN (Schwelle 8.5)

Reviewer: unabhängiger Review-Agent, Reasoning high

**Geprüfter Stand:** Commit `f954b66` („Einstellungsfenster wie Castellan: eigene Titelleiste, Kopf
der Seitenleiste“), 8 Dateien, +194/−8:

- `app/src/commands_app.rs`: Einstellungsfenster mit `decorations(false)` und `shadow(true)`;
- `app/capabilities/settings.json`: sechs Fensterrechte für das Fenster `settings`;
- `ui/src/settings/WindowButtons.svelte` (neu): Streifen 40 px mit Ziehbereich und den Knöpfen
  Minimieren, Maximieren/Wiederherstellen, Schließen (44 × 36, Schließen-Hover `#c42b1c`);
- `ui/src/settings/Settings.svelte`, `settings.css`: Kopf der Seitenleiste (Zeichen 18, Name
  14/600, Rand 6/10/14, Ziehbereich), Seitenleiste 220, Seitenkopf `0 16 10` mit Mindesthöhe 26;
- `ui/src/settings/texts.ts`: vier Knopfnamen (de/en);
- `ui/src/settings/WindowButtons.test.ts` (neu), `docs/settings.md`.

Nur der Diff und die direkt betroffenen Stellen wurden gelesen. Zum Abgleich: Castellans
`src/Castellan.Agent/Views/SettingsWindow.xaml` (Referenz) und die Quellen von Tauri 2.12.4 /
`tauri-runtime-wry` 2.12.2 aus dem Cargo-Cache (`drag.js`, `Window::close`, Rechte-Referenz,
`undecorated_resizing.rs`). Kein Produktcode geändert.

## Zusammenfassung

Die Änderung setzt die Vorgaben vollständig und schlank um. Maße und Aufbau stimmen mit
Castellans Fenster überein (Spalte 220, Kopf `Margin="10,6,10,14"`, Streifen 40 px, Knöpfe rechts,
`WindowCloseColor #C42B1C`). Der Schließen-Weg ist richtig: `window.close()` im Frontend ruft
`plugin:window|close`, und `Window::close()` löst in Tauri 2.12.4 zuerst
`WindowEvent::CloseRequested` aus („like a user-initiated close request“). Damit greift der
bestehende Zweig in `app/src/lib.rs:381-395` unverändert: bei ungespeicherten Änderungen
`prevent_close` und Ereignis `settings-close-requested`.

Die Rechte reichen und sind knapp: `start-dragging` und `internal-toggle-maximize` für den
Ziehbereich (Tauris `drag.js` ruft genau diese beiden), `minimize`, `toggle-maximize`, `close` für
die Knöpfe und `is-maximized` für das Symbol. `onResized` braucht kein Fensterrecht, nur
`core:event:allow-listen`/`allow-unlisten`, die in `core:event:default` enthalten sind. `destroy`,
`set-position`, `set-size` usw. sind bewusst nicht freigegeben.

Neu sind drei niedrige Befunde. Alle Prüfungen sind grün.

## Prüfungen

| Prüfung | Ergebnis |
|---|---|
| `npm run check` (in `ui/`) | 0 Fehler, 0 Warnungen (4545 Dateien) |
| `npx vitest run src/settings` | 15 Dateien, 151 Tests bestanden |
| Reviewer-Test `review-tests/phase-2-attempt-21.test.ts` (vorübergehend nach `ui/src/review/` kopiert, danach entfernt) | 3 bestanden: Wechsel „Maximieren“ → „Wiederherstellen“ über `tauri://resize`; ohne Tauri keine unbehandelten Fehler; Marke ist Ziehbereich mit `pointer-events: none` für die Kinder |
| `cargo clippy` für `scry-app` | läuft im Container nicht (GTK/mingw fehlen), bekannt, nicht bewertet |

## Kriterien

| Kriterium | Gewicht | Note | Begründung |
|---|---|---|---|
| Korrektheit & Robustheit | 30 % | 9.0 | Schließen fragt weiter (Tauri-Semantik geprüft). Ziehbereich der Marke funktioniert: `drag.js` lässt bei einem bloßen `data-tauri-drag-region` nur Klicks zu, deren Ziel das Element selbst ist; `pointer-events` vererbt sich, Zeichen und Name lassen den Klick also zum `div` durch. Doppelklick maximiert über `internal_toggle_maximize`. Größenänderung ohne Rahmen übernimmt `tauri-runtime-wry` (`undecorated_resizing.rs`, Windows-Hit-Test), Schatten über `shadow(true)`. Spezifität: `button.window-button` (0,1,1) steht vor `button` und `button:active` (gleiche Spezifität, später) – beim Drücken gilt aber `:hover` mit (0,2,1), Optik daher richtig. Abzug: Ziehfläche der Seitenleiste kleiner als bei Castellan (N1), Fokusrahmen oben/rechts abgeschnitten (N2). |
| Feature-Vollständigkeit | 20 % | 9.0 | Alle zugesagten Maße umgesetzt (220, 18, 14/600, 6/10/14, 40, 44 × 36, `#C42B1C`, Seitenkopf `0 16 10`/26), Symbolwechsel Maximieren/Wiederherstellen, beide Sprachen. Snap-Layouts fehlen bewusst (hingenommen und dokumentiert). |
| Sicherheit | 15 % | 9.5 | Sechs eng gefasste Fensterrechte, nur für das Fenster `settings`, Beschreibung der Capability ergänzt. Keine neuen Eingaben, Netzwege oder `unsafe`-Blöcke. |
| Testqualität & Abdeckung | 15 % | 8.0 | Der neue Test prüft die drei Befehle und den Ziehbereich. Abzug: Wechsel auf „Wiederherstellen“ und das Nachführen über `onResized` sind nicht getestet; der Test „ohne Tauri“ prüft nur, dass drei Knöpfe erscheinen, nicht dass die Knöpfe dann folgenlos bleiben; der Ziehbereich der Marke in `Settings.svelte` ist nicht abgesichert (N3). Die Reviewer-Tests decken das ab. |
| Codequalität & Architektur | 10 % | 9.0 | Kleine, eigenständige Komponente, saubere Fehlerbehandlung (`current()` liefert `null` außerhalb von Tauri, `.catch` an jedem Aufruf), Abmelden von `onResized` beim Entfernen. Hinweis: Tauri 2.12 kennt `data-tauri-drag-region="deep"`; das würde die CSS-Regel `.brand > *` ersetzen. |
| Dokumentation | 10 % | 8.5 | `docs/settings.md` beschreibt Aufbau, Schließen mit Nachfrage und die fehlenden Snap-Layouts. Abzug: Kommentar in `commands_app.rs` nennt den Kopf der Seitenleiste als Ziehbereich, die Doku nur den Streifen (N1). |

**Gewichtete Rechnung:** 0.30 × 9.0 + 0.20 × 9.0 + 0.15 × 9.5 + 0.15 × 8.0 + 0.10 × 9.0 + 0.10 × 8.5
= 2.70 + 1.80 + 1.425 + 1.20 + 0.90 + 0.85 = **8.875**, gerundet **8.9**.

## Status der früheren Befunde

| Befund | Status |
|---|---|
| P2v20-N1, P2v20-N2 und älter | unverändert (nicht Gegenstand dieses Nachtrags) |

## Geprüfte Fragen ohne Befund

- **Rechte für `onResized`:** `listen`/`unlisten` liegen in `core:event:default`; ein Fensterrecht
  ist nicht nötig. `getCurrentWindow()` liest nur Metadaten und braucht kein Recht.
- **Doppelklick auf den Streifen:** `drag.js` ruft bei `detail === 2` `internal_toggle_maximize`,
  freigegeben über `core:window:allow-internal-toggle-maximize`.
- **Knöpfe im Ziehbereich:** Die Knöpfe sind Geschwister des `.drag`-`div`, nicht Kinder; ein Klick
  auf einen Knopf startet kein Ziehen.
- **Schließen-Hover in beiden Schemata:** `#c42b1c` mit Weiß, wie Windows und Castellan;
  Minimieren/Maximieren nutzen `--surface-hover`, also beide Schemata.
- **Knopfnamen:** `aria-label` und `title` je Knopf, der Maximieren-Knopf wechselt den Namen mit dem
  Zustand; die SVGs sind `aria-hidden`. Die Marke ist `aria-hidden` (aus `ScryMark`).
- **Taskleiste:** Der Fenstertitel bleibt über `.title(...)` gesetzt.

## Neue Befunde

### P2v21-N1 (Niedrig): Ziehfläche der Seitenleiste kleiner als bei Castellan, Doku und Kommentar uneins

Castellan zieht über die oberen 36 px von Seitenleiste **und** Seitenspalte
(`SettingsWindow.xaml`, Kommentar „the top 36 px of sidebar and page column move the window“). In
Scry ist in der Seitenleiste nur die Box `.brand` Ziehbereich (`ui/src/settings/Settings.svelte:355`,
`ui/src/settings/settings.css:29-45`): Die obersten 14 px (Polster 8 + Rand 6) und die seitlichen
Ränder greifen nicht. Der Kommentar in `app/src/commands_app.rs:195-196` nennt den Kopf der
Seitenleiste als Ziehbereich, `docs/settings.md:10-12` nur den Streifen der Seitenspalte. Vorschlag:
Ziehbereich in der Seitenleiste auf die oberen 40 px ausdehnen (z. B. eigener Streifen oder Polster
in den Ziehbereich ziehen) und die Doku angleichen.

### P2v21-N2 (Niedrig): Fokusrahmen der Fensterknöpfe oben und rechts abgeschnitten

`button:focus-visible` setzt `outline: 2px` mit `outline-offset: 1px`
(`ui/src/settings/settings.css:347-350`). Die Fensterknöpfe sitzen bündig an der oberen und rechten
Kante von `.content`, das `overflow: hidden` hat (`settings.css:90-95`, `108-113`). Bei
Tastaturbedienung ist der Rahmen dort nur links und unten sichtbar. Vorschlag: für
`button.window-button:focus-visible` einen inneren Rahmen (`outline-offset: -2px`).

### P2v21-N3 (Niedrig): Tests decken Zustandswechsel und Weg ohne Tauri nicht ab

`ui/src/settings/WindowButtons.test.ts:20-32` prüft nur die drei Befehle im nicht maximierten
Zustand. Nicht getestet: der Wechsel auf „Wiederherstellen“ nach `isMaximized() === true` und über
`onResized`, dass die Knöpfe ohne Tauri folgenlos bleiben (`WindowButtons.test.ts:35-40` zählt nur
die Knöpfe) und dass die Marke in `Settings.svelte` Ziehbereich ist. Die Reviewer-Tests
`review-tests/phase-2-attempt-21.test.ts` belegen, dass das Verhalten stimmt; sie sollten in die
regulären Tests übernommen werden.

## Was gut ist

- Genaue Übernahme der Castellan-Maße; der Abgleich mit `SettingsWindow.xaml` zeigt keine
  Abweichung bei Spalte, Kopfrand, Streifenhöhe und Schließen-Farbe.
- Der heikle Punkt – Schließen über den eigenen Knopf mit ungespeicherten Änderungen – nutzt den
  bestehenden Backend-Weg statt eines zweiten Pfads im Frontend.
- Minimal gehaltene Rechte, Capability-Beschreibung nachgezogen, Doku mit der bewusst
  hingenommenen Lücke (Snap-Layouts).

## Was für 8.5 fehlt

Keine Punkte offen.

Empfohlen:

- Ziehfläche der Seitenleiste auf die volle Kopfhöhe bringen, Kommentar und Doku angleichen (N1).
- Inneren Fokusrahmen für die Fensterknöpfe (N2).
- Reviewer-Tests übernehmen (N3).
- Tabellenzeile und Stand unter „Offene Punkte“ in `docs/reviews/README.md` für Versuch 21 ergänzen.

## Reviewer-Tests

`review-tests/phase-2-attempt-21.test.ts` (gehört nach `ui/src/review/`). Ausgeführt durch
vorübergehendes Kopieren nach `ui/src/review/`, danach entfernt; 3 Tests bestanden.

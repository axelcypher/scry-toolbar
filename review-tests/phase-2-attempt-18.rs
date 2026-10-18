// Reviewer-Tests Phase 2 (Launcher shell), Versuch 18 (Nachtrag, Fenster auf dem Bildschirm,
// KI-Antwort). Geprüfter Stand: 5692437 (Zweig launcher-fit-2). Gehört nach
// crates/win/tests/review_phase2_v18.rs. Gegenproben zur Rechnung, die `show` in
// app/src/launcher.rs jetzt macht: `place(m, breite, 0)` gibt die Fünftel-Linie (das ist
// `launcher_top`), `fit(m, linie, höhe)` begrenzt die Höhe auf den Arbeitsbereich des neuen
// Monitors und schiebt nur so weit hoch wie nötig. Die App selbst ist Klebstoff und wird hier
// nachgebildet, nicht aufgerufen.

use scry_win::monitor::{Monitor, Rect, fit, place};

fn monitor(work: Rect, scale: f64) -> Monitor {
    Monitor {
        handle: 1,
        bounds: work,
        work,
        scale,
        primary: false,
    }
}

/// Was `show` mit einem Fenster von `logical` logischen Pixeln Höhe auf `m` macht: (x, y, Höhe
/// physisch, launcher_top).
fn show(m: &Monitor, width: f64, logical: f64) -> (i32, i32, i32, i32) {
    #[allow(clippy::cast_possible_truncation)]
    let (pw, ph) = (
        (width * m.scale).round() as i32,
        (logical * m.scale).round() as i32,
    );
    let (x, line) = place(m, pw, 0);
    let (y, ph) = fit(m, line, ph);
    (x, y, ph, line)
}

#[test]
fn vom_grossen_auf_den_kleinen_monitor_bleibt_das_fenster_im_arbeitsbereich() {
    // Laptop Full HD bei 150 %: Arbeitsbereich 1920 × 1040 physisch (693 logisch).
    let laptop = monitor(
        Rect {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1040,
        },
        1.5,
    );
    // Auf dem externen Monitor (1440p, 100 %) war das Fenster 754 logische Pixel hoch.
    let (x, y, ph, line) = show(&laptop, 760.0, 754.0);
    assert_eq!(line, 208, "die Fünftel-Linie hängt nicht von der Höhe ab");
    assert_eq!(
        (y, ph),
        (0, 1040),
        "höchstens der Arbeitsbereich, oben angelegt"
    );
    assert_eq!(x, (1920 - 1140) / 2);
    assert!(y + ph <= laptop.work.bottom);
}

#[test]
fn ein_mittelhohes_fenster_rueckt_nur_so_weit_hoch_wie_noetig() {
    let laptop = monitor(
        Rect {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1040,
        },
        1.5,
    );
    // 600 logisch = 900 physisch: 208 + 900 > 1040, also 140.
    let (_, y, ph, line) = show(&laptop, 760.0, 600.0);
    assert_eq!((y, ph, line), (140, 900, 208));
    // Ein kurzes Fenster bleibt auf der Linie.
    let (_, y, ph, line) = show(&laptop, 760.0, 84.0);
    assert_eq!((y, ph, line), (208, 126, 208));
}

#[test]
fn launcher_top_ist_nach_einem_hohen_fenster_wieder_die_linie() {
    // P2v17-N2: Früher merkte `show` die verschobene Oberkante; ein späteres Schrumpfen kehrte
    // nicht auf die Linie zurück. Jetzt: `resize` rechnet `fit(m, line, h)` mit der Linie.
    let m = monitor(
        Rect {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1040,
        },
        1.0,
    );
    let (_, y, _, line) = show(&m, 760.0, 1000.0);
    assert_eq!((y, line), (40, 208));
    assert_eq!(fit(&m, line, 300), (208, 300));
}

#[test]
fn monitor_links_ueber_dem_hauptmonitor_mit_taskleiste_oben() {
    let m = monitor(
        Rect {
            left: -2560,
            top: -1392,
            right: 0,
            bottom: 0,
        },
        1.0,
    );
    let (x, y, ph, line) = show(&m, 760.0, 1500.0);
    assert_eq!(line, -1392 + 1392 / 5);
    assert_eq!((y, ph), (-1392, 1392));
    assert_eq!(x, -2560 + (2560 - 760) / 2);
}

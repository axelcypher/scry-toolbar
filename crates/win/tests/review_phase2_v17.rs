// Reviewer-Tests (P2v17), übernommen aus review-tests/phase-2-attempt-17.rs (Bericht:
// docs/reviews/phase-2-attempt-17.md); Gegenproben zu `scry_win::monitor::fit`.
//
// Reviewer-Tests Phase 2 (Launcher shell), Versuch 17 (Nachtrag, Fenster auf dem Bildschirm).
// Geprüfter Stand: 3a2c367 (Zweig launcher-fit). Gehört nach
// crates/win/tests/review_phase2_v17.rs. Gegenproben zu `scry_win::monitor::fit` für Lagen, die
// der Test des Autors nicht abdeckt: Taskleiste oben, Monitor über dem Hauptmonitor (negative
// Koordinaten), Fenster genau so hoch wie der Arbeitsbereich, unsinnige Höhen.

#![cfg(windows)]

use scry_win::monitor::{Monitor, Rect, fit};

fn monitor(work: Rect) -> Monitor {
    Monitor {
        handle: 1,
        bounds: work,
        work,
        scale: 1.5,
        primary: false,
    }
}

#[test]
fn taskleiste_oben_das_fenster_bleibt_unter_ihr() {
    let m = monitor(Rect {
        left: 0,
        top: 48,
        right: 1920,
        bottom: 1080,
    });
    assert_eq!(fit(&m, 254, 400), (254, 400));
    assert_eq!(fit(&m, 254, 1000), (80, 1000));
    assert_eq!(fit(&m, 254, 2000), (48, 1032));
}

#[test]
fn monitor_ueber_dem_hauptmonitor_mit_negativen_koordinaten() {
    let m = monitor(Rect {
        left: 0,
        top: -1440,
        right: 2560,
        bottom: -40,
    });
    // Platziert bei einem Fünftel: -1440 + 280.
    assert_eq!(fit(&m, -1160, 600), (-1160, 600));
    assert_eq!(fit(&m, -1160, 1300), (-1340, 1300));
    assert_eq!(fit(&m, -1160, 1500), (-1440, 1400));
    // Eine Oberkante vom Monitor darunter wird hereingeholt.
    assert_eq!(fit(&m, 208, 500), (-540, 500));
}

#[test]
fn genau_so_hoch_wie_der_arbeitsbereich_und_unsinnige_hoehen() {
    let m = monitor(Rect {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1040,
    });
    assert_eq!(fit(&m, 208, 1040), (0, 1040));
    assert_eq!(fit(&m, 208, 0), (208, 0));
    assert_eq!(fit(&m, 208, -5), (208, 0));
    assert_eq!(fit(&m, 208, i32::MAX), (0, 1040));
    // Ein Arbeitsbereich ohne Höhe (Monitor im Umbau) gibt keine Panik.
    let empty = monitor(Rect {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 0,
    });
    assert_eq!(fit(&empty, 208, 500), (0, 0));
}

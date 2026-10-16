// Reviewer-Tests Phase 5 (Network, home and services), Versuch 7 (Nachtrag, Twitch-Chat).
//
// Ziel: crates/win/tests/review_phase5_v7.rs (Bericht: docs/reviews/phase-5-attempt-7.md).
// Geprüfter Stand: `4371b32` auf Branch `twitch-chat`.
//
// `scry_win::toplevel::is_running` entscheidet, ob Scry ein laufendes Chatterino nach vorn holt
// oder ein neues startet. Geprüft wird nur mit dem eigenen Testprogramm (`current_exe`); kein
// fremdes Programm wird gestartet, kein Fenster nach vorn geholt.
//
// Die `befund_`-Tests belegen P5v7-N1: Ein Pfad, der dieselbe Datei in anderer Schreibweise
// nennt (Schrägstriche, `.`-Bestandteil), gilt als „läuft nicht“. `find_program_in`
// (`crates/integrations/src/twitch.rs:497-501`) gibt einen konfigurierten Pfad unverändert
// zurück; mit `chatterino = 'C:/…/chatterino.exe'` startet Scry deshalb ein zweites Chatterino.

#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};

use scry_win::toplevel::is_running;

fn me() -> PathBuf {
    std::env::current_exe().unwrap()
}

#[test]
fn gegenprobe_das_eigene_programm_laeuft() {
    assert!(is_running(&me()));
}

#[test]
fn gegenprobe_andere_gross_kleinschreibung_zaehlt_als_dieselbe_datei() {
    let upper = PathBuf::from(me().to_string_lossy().to_ascii_uppercase());
    assert!(upper.is_file(), "NTFS ignoriert die Schreibweise");
    assert!(is_running(&upper));
}

#[test]
fn gegenprobe_gleicher_dateiname_anderswo_laeuft_nicht() {
    let elsewhere = std::env::temp_dir()
        .join("scry-review-p5v7")
        .join(me().file_name().unwrap());
    assert!(!is_running(&elsewhere));
    assert!(!is_running(Path::new("chatterino.exe")));
    assert!(!is_running(Path::new(r"C:\")));
}

#[test]
fn befund_schraegstriche_gelten_als_nicht_laufend() {
    let slashed = PathBuf::from(me().to_string_lossy().replace('\\', "/"));
    assert!(slashed.is_absolute() && slashed.is_file(), "derselbe Pfad, gültig");
    assert!(
        is_running(&slashed),
        "{} läuft, gilt aber als nicht laufend: Scry startet ein zweites Programm",
        slashed.display()
    );
}

#[test]
fn befund_ein_punkt_im_pfad_gilt_als_nicht_laufend() {
    let exe = me();
    let dotted = exe
        .parent()
        .unwrap()
        .join(".")
        .join(exe.file_name().unwrap());
    assert!(dotted.is_file(), "derselbe Pfad, gültig");
    assert!(
        is_running(&dotted),
        "{} läuft, gilt aber als nicht laufend",
        dotted.display()
    );
}

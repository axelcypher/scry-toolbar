// No console window in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    if let Err(e) = scry_app::run() {
        scry_app::fatal(&e);
        std::process::exit(1);
    }
}

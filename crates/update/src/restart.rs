//! Scry started again by the installer after an update.
//!
//! The updater asks Tauri's MSI to start Scry again once it is installed (`AUTOLAUNCHAPP`, with
//! [`AFTER_UPDATE_ARG`] in `LAUNCHAPPARGS`). The MSI does that from its execute sequence, after
//! `InstallFinalize`, inside the installation, which runs elevated after the administrator prompt;
//! the Scry it starts may therefore run with administrator rights. That Scry would not be
//! reachable for `scryctl` and the Tessera widget, would refuse the next update and would start
//! programs from the launcher elevated.
//!
//! Scry does not rely on how the installer starts it: at the start, before single instance, tray
//! and IPC, it asks [`restart_unelevated`]. When that says so, it starts itself again through the
//! desktop's Explorer, with the signed-in user's normal rights and [`RESTARTED_ARGS`]
//! (`scry_win::unelevated`), and ends. The new start carries no [`AFTER_UPDATE_ARG`], so this
//! happens at most once; if the restart fails, Scry keeps running (elevated) and logs a warning.

/// What the installer passes to the Scry it starts after an update: start quietly in the tray,
/// as at sign-in, and check the rights first ([`restart_unelevated`]).
pub const AFTER_UPDATE_ARG: &str = "--after-update";

/// What Scry passes to the copy it starts with the user's rights: quietly in the tray, as at
/// sign-in (`scry_win::autostart::AUTOSTART_ARG`), without [`AFTER_UPDATE_ARG`].
pub const RESTARTED_ARGS: &str = "--autostart";

/// Whether Scry, started with `args` (without the program name), must start itself again with
/// the user's normal rights: the installer started it after an update ([`AFTER_UPDATE_ARG`])
/// and it runs elevated. A Scry the user started elevated on purpose, and the copy started with
/// [`RESTARTED_ARGS`], keep running.
pub fn restart_unelevated<I, S>(args: I, elevated: bool) -> bool
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    elevated && args.into_iter().any(|a| a.as_ref() == AFTER_UPDATE_ARG)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_elevated_start_after_an_update_restarts() {
        assert!(restart_unelevated([AFTER_UPDATE_ARG], true));
        assert!(restart_unelevated(["--autostart", AFTER_UPDATE_ARG], true));
        assert!(
            !restart_unelevated([AFTER_UPDATE_ARG], false),
            "already normal rights"
        );
        assert!(
            !restart_unelevated(["--autostart"], true),
            "started elevated on purpose"
        );
        assert!(!restart_unelevated(Vec::<String>::new(), true));
        assert!(
            !restart_unelevated(["--after-update-x", "after-update"], true),
            "only the exact marker"
        );
    }

    #[test]
    fn the_restarted_copy_does_not_restart_again() {
        let args: Vec<&str> = RESTARTED_ARGS.split_whitespace().collect();
        assert!(!args.contains(&AFTER_UPDATE_ARG));
        assert!(
            !restart_unelevated(&args, true),
            "even if it is elevated again"
        );
    }

    #[test]
    fn the_marker_is_one_word() {
        // `LAUNCHAPPARGS=<value>` reaches msiexec unquoted only without spaces.
        assert!(!AFTER_UPDATE_ARG.contains(char::is_whitespace));
        assert!(AFTER_UPDATE_ARG.starts_with("--"));
    }
}

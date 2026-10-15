//! Status hub of Scry.
//!
//! Integrations that know the health of a system implement [`StatusSource`]. The [`Hub`] polls
//! every source on its own interval, confirms a change to worse before it reports it (one bad
//! poll of a flaky system is no outage), keeps a short history of transitions and publishes a
//! [`StatusSnapshot`] to subscribers: the launcher's status line, the tray and (phase 7) the IPC
//! channel. [`StatusProvider`] makes the checks searchable under the keyword `!`.

mod hub;
mod model;
mod provider;

pub use hub::{Hub, MIN_INTERVAL};
pub use model::{
    Check, CheckStatus, Health, SourceStatus, StatusSnapshot, StatusSource, Summary, Transition,
};
pub use provider::StatusProvider;

//! Local providers of Scry.
//!
//! | Provider | Id | Keyword |
//! |---|---|---|
//! | Calculator and unit conversion | `calc` | `=` |
//! | Web search shortcuts | `web.<keyword>` | the engine's keyword (`g`, `ddg`, …) |
//! | Applications (Start menu, Store apps) | `apps` | – |
//! | Files (Everything) | `files` | `f` |
//! | Obsidian notes | `obsidian` | `o` |
//! | System commands | `system` | `sys` |
//! | Open windows | `windows` | `w` |

pub mod apps;
#[cfg(windows)]
pub mod apps_win;
pub mod calc;
pub mod calc_provider;
pub mod files;
#[cfg(windows)]
pub mod files_win;
pub mod obsidian;
pub mod web;

pub use apps::{AppCatalog, AppsProvider};
#[cfg(windows)]
pub use apps_win::WinApps;
pub use calc_provider::CalcProvider;
pub use files::{FileHit, FileIndex, FileIndexError, FilesProvider};
#[cfg(windows)]
pub use files_win::EverythingIndex;
pub use obsidian::ObsidianProvider;
pub use web::{WebSearchProvider, web_providers};

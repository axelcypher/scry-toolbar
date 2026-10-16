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
//! | Recently copied results | `clipboard` | `cb` |

pub mod apps;
#[cfg(windows)]
pub mod apps_win;
pub mod calc;
pub mod calc_provider;
pub mod clipboard;
pub mod files;
#[cfg(windows)]
pub mod files_win;
pub mod obsidian;
pub mod shell;
pub mod switcher;
#[cfg(windows)]
pub mod switcher_win;
pub mod system;
#[cfg(windows)]
pub mod system_win;
pub mod web;

pub use apps::{AppCatalog, AppsProvider};
#[cfg(windows)]
pub use apps_win::WinApps;
pub use calc_provider::CalcProvider;
pub use clipboard::{ClipboardProvider, CopyLog, LoggingPlatform};
pub use files::{FileHit, FileIndex, FileIndexError, FilesProvider};
#[cfg(windows)]
pub use files_win::EverythingIndex;
pub use obsidian::ObsidianProvider;
pub use shell::{Shell, ShellProvider, Terminal, Warp};
pub use switcher::{SwitcherProvider, WindowEntry, WindowSource};
#[cfg(windows)]
pub use switcher_win::WinWindows;
pub use system::{Completion, SystemCommand, SystemControl, SystemProvider};
#[cfg(windows)]
pub use system_win::WinSystem;
pub use web::{WebSearchProvider, web_providers};

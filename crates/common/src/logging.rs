//! Logging set-up.
//!
//! Logs go to daily rotated files `scry.<date>.log` in the log directory (the newest
//! `max_files` are kept) and, for console programs, to standard error. The filter comes from
//! `SCRY_LOG` (same syntax as `RUST_LOG`), falling back to the configured level.

use std::path::Path;

pub use tracing_appender::non_blocking::WorkerGuard;
use tracing_appender::rolling::{Builder, Rotation};
use tracing_subscriber::EnvFilter;
use tracing_subscriber::fmt;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

/// Options for [`init`].
#[derive(Debug, Clone)]
pub struct LogOptions<'a> {
    /// Directory of the log files; `None` disables file logging.
    pub dir: Option<&'a Path>,
    /// Default filter when `SCRY_LOG` is not set, e.g. `"info"` or `"scry=debug,info"`.
    pub level: &'a str,
    /// Also write to standard error.
    pub stderr: bool,
    /// Number of daily files to keep.
    pub max_files: usize,
}

impl Default for LogOptions<'_> {
    fn default() -> Self {
        Self {
            dir: None,
            level: "info",
            stderr: true,
            max_files: 14,
        }
    }
}

/// Error while setting up logging.
#[derive(Debug, thiserror::Error)]
pub enum LogError {
    #[error("cannot create the log file appender in {dir}: {source}")]
    Appender {
        dir: String,
        source: tracing_appender::rolling::InitError,
    },
    #[error("invalid log filter {filter:?}: {source}")]
    Filter {
        filter: String,
        source: tracing_subscriber::filter::ParseError,
    },
    #[error("a global logger is already installed")]
    AlreadyInstalled,
}

/// Installs the global subscriber. Keep the returned guard alive for the life of the process;
/// dropping it flushes the file writer.
pub fn init(options: &LogOptions<'_>) -> Result<Option<WorkerGuard>, LogError> {
    let filter = match std::env::var("SCRY_LOG") {
        Ok(f) if !f.trim().is_empty() => f,
        _ => options.level.to_owned(),
    };
    let env_filter = EnvFilter::builder()
        .parse(&filter)
        .map_err(|source| LogError::Filter {
            filter: filter.clone(),
            source,
        })?;

    let (file_layer, guard) = match options.dir {
        Some(dir) => {
            let appender = Builder::new()
                .rotation(Rotation::DAILY)
                .filename_prefix("scry")
                .filename_suffix("log")
                .max_log_files(options.max_files.max(1))
                .build(dir)
                .map_err(|source| LogError::Appender {
                    dir: dir.display().to_string(),
                    source,
                })?;
            let (writer, guard) = tracing_appender::non_blocking(appender);
            let layer = fmt::layer()
                .with_writer(writer)
                .with_ansi(false)
                .with_target(true);
            (Some(layer), Some(guard))
        }
        None => (None, None),
    };
    let stderr_layer = options
        .stderr
        .then(|| fmt::layer().with_writer(std::io::stderr).with_target(false));

    tracing_subscriber::registry()
        .with(env_filter)
        .with(file_layer)
        .with(stderr_layer)
        .try_init()
        .map_err(|_| LogError::AlreadyInstalled)?;
    Ok(guard)
}

//! Write and remove the show value file of ADR 0052.

use std::fmt;
use std::path::{Path, PathBuf};

use now_playing_drop::show_value::{SHOW_VALUE_FILE_NAME, encode_show_value};
use now_playing_drop::sink::{remove_file_if_exists, write_atomic};
use serde::Serialize;

/// The input error exit code of ADR 0052.
pub const EXIT_SHOW_VALUE_INPUT: i32 = 11;
/// The missing configuration exit code of ADR 0052.
pub const EXIT_SHOW_VALUE_CONFIG_MISSING: i32 = 12;
/// The file operation error exit code of ADR 0052.
pub const EXIT_SHOW_VALUE_WRITE: i32 = 13;

/// A show value command error of ADR 0052.
#[derive(Debug)]
pub enum ShowValueError {
    /// The input does not agree with ADR 0052 R-SHOW-1.
    Input(String),
    /// The configuration path is not an existing file.
    ConfigMissing(PathBuf),
    /// A file operation did not complete.
    Write(String),
}

impl fmt::Display for ShowValueError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ADR 0052 R-SHOW-5: ")?;
        match self {
            Self::Input(error) | Self::Write(error) => f.write_str(error),
            Self::ConfigMissing(path) => {
                write!(f, "configuration file does not exist: {}", path.display())
            }
        }
    }
}

impl std::error::Error for ShowValueError {}

impl ShowValueError {
    /// Returns the command exit code of ADR 0052.
    #[must_use]
    pub fn exit_code(&self) -> i32 {
        match self {
            Self::Input(_) => EXIT_SHOW_VALUE_INPUT,
            Self::ConfigMissing(_) => EXIT_SHOW_VALUE_CONFIG_MISSING,
            Self::Write(_) => EXIT_SHOW_VALUE_WRITE,
        }
    }
}

/// The command result of ADR 0052.
#[derive(Debug, Serialize)]
pub struct ShowValueResult {
    /// The completed command: set or clear.
    pub action: &'static str,
    /// The show value file path.
    pub path: PathBuf,
}

fn output_path(config: &Path) -> Result<PathBuf, ShowValueError> {
    if !config.is_file() {
        return Err(ShowValueError::ConfigMissing(config.to_path_buf()));
    }
    // R-SHOW-5 item 2: the commands must not change CONFIG. A CONFIG with
    // the name of the show value file is thus not correct input.
    if config.file_name() == Some(std::ffi::OsStr::new(SHOW_VALUE_FILE_NAME)) {
        return Err(ShowValueError::Input(format!(
            "--config must not be the show value file: {}",
            config.display()
        )));
    }
    let parent = config
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    Ok(parent.join(SHOW_VALUE_FILE_NAME))
}

/// Sets the show value file of ADR 0052.
///
/// # Errors
///
/// Returns an error for a missing configuration file, incorrect input, or a write error.
pub fn set_show_value(
    config: &Path,
    remote_percentage: &str,
    routes_json: &str,
) -> Result<ShowValueResult, ShowValueError> {
    let path = output_path(config)?;
    let percentage = remote_percentage
        .parse::<f64>()
        .map_err(|error| ShowValueError::Input(error.to_string()))?;
    let bytes = encode_show_value(percentage, routes_json)
        .map_err(|error| ShowValueError::Input(error.to_string()))?;
    if !bounded_read::read_bounded(&path, now_playing_drop::show_value::MAX_SHOW_VALUE_BYTES)
        .is_ok_and(|existing| existing == bytes)
    {
        write_atomic(&path, &bytes).map_err(|error| ShowValueError::Write(format!("{error:#}")))?;
    }
    Ok(ShowValueResult {
        action: "set",
        path,
    })
}

/// Clears the show value file of ADR 0052.
///
/// # Errors
///
/// Returns an error for a missing configuration file or a removal error.
pub fn clear_show_value(config: &Path) -> Result<ShowValueResult, ShowValueError> {
    let path = output_path(config)?;
    remove_file_if_exists(&path).map_err(|error| ShowValueError::Write(format!("{error:#}")))?;
    Ok(ShowValueResult {
        action: "clear",
        path,
    })
}

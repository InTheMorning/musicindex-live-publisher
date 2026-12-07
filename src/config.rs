//! Service configuration and token loading.

use std::collections::HashSet;
use std::ffi::OsStr;
use std::fmt;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;
use std::{env, fs};

use anyhow::{Context, Result, anyhow};
use serde::{Deserialize, Serialize};

use crate::{DEFAULT_DEAD_BLOCK_TITLE, DeadBlockSettings, WatchTarget};

/// Maximum length of a configured dead block title.
pub const MAX_DEAD_BLOCK_TITLE_CHARS: usize = 256;

/// Maximum length of a configured dead block image URL (ADR 0029).
pub const MAX_DEAD_BLOCK_IMAGE_CHARS: usize = 2_048;

/// Default service configuration path.
pub const DEFAULT_CONFIG_PATH: &str = "/etc/musicindex-live-publisher/config.toml";

/// Default retention of the show log, in days (ADR 0017, show log task 003).
pub const DEFAULT_SHOW_LOG_RETENTION_DAYS: u32 = 365;

/// Default value of the `show_log` on/off switch (ADR 0017 amendment, show
/// log task 004). The log stays on unless an operator turns it off.
pub const DEFAULT_SHOW_LOG: bool = true;

/// Ceiling for a configured stream delay.
///
/// Chosen well above any real broadcast buffer. Its job is to catch a units
/// mistake — milliseconds typed into a seconds field — at startup rather than
/// on air, where it would park every payload past the end of the show.
const MAX_STREAM_DELAY_SECS: f64 = 300.0;
const ADR_0037: &str = "ADR 0037";

const EVENT_ID_PLACEHOLDERS: &[&str] = &[
    "replace-with-provisioned-event-guid",
    "the-provisioned-event-guid",
    "<event_id>",
];

/// Runtime service configuration.
#[derive(Debug, Clone, PartialEq)]
pub struct PublisherConfig {
    /// The Studio connection of this instance (ADR 0020).
    pub studio: Option<StudioConfig>,
    pub watch_dir: PathBuf,
    pub endpoint: String,
    pub targets: Vec<PublisherTarget>,
    /// The retention of the show log, in days (ADR 0017, show log task 003).
    /// `--state-dir` uses this value for [`crate::ShowLog::open`].
    pub show_log_retention_days: u32,
    /// Turns the show log on or off for this instance (ADR 0017 amendment,
    /// show log task 004). With `false`, the publisher writes no log, also
    /// with `--state-dir`.
    pub show_log: bool,
}

/// A configured publishing target with its loaded broadcaster token.
#[derive(Clone, PartialEq)]
pub struct PublisherTarget {
    /// The live item that this target can change in Studio.
    pub studio_live_item_guid: Option<String>,
    pub name: String,
    pub event_id: String,
    pub token_file: PathBuf,
    pub token: String,
    pub stream_delay: Duration,
    pub listener_delay_secs: u64,
    /// The dead block title and image of this target (ADR 0029).
    pub dead_block: DeadBlockSettings,
    /// The display directory of the producer of this target (ADR 0008).
    /// `None` turns the display path off for this target.
    pub display_dir: Option<PathBuf>,
}

impl fmt::Debug for PublisherTarget {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("PublisherTarget")
            .field("name", &self.name)
            .field("event_id", &self.event_id)
            .field("token_file", &self.token_file)
            .field("token", &"<redacted>")
            .field("stream_delay", &self.stream_delay)
            .field("listener_delay_secs", &self.listener_delay_secs)
            .field("dead_block", &self.dead_block)
            .field("display_dir", &self.display_dir)
            .field("studio_live_item_guid", &self.studio_live_item_guid)
            .finish()
    }
}

impl PublisherTarget {
    /// Returns the watcher-facing target data.
    pub fn watch_target(&self) -> WatchTarget {
        WatchTarget {
            name: self.name.clone(),
            event_guid: self.event_id.clone(),
            dead_block: self.dead_block.clone(),
        }
    }
}

/// CLI overrides that take precedence over config fields.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ConfigOverrides {
    pub watch_dir: Option<PathBuf>,
    pub endpoint: Option<String>,
}

/// A target stanza to add to the publisher configuration.
#[derive(Debug, Clone, PartialEq)]
pub struct TargetConfigEdit {
    pub name: String,
    pub event_id: String,
    pub token_file: PathBuf,
    pub stream_delay_secs: Option<f64>,
}

/// A redacted target summary read from the publisher configuration.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TargetConfigSummary {
    pub name: String,
    pub event_id: String,
    pub token_file: PathBuf,
    pub stream_delay_secs: f64,
    pub listener_delay_secs: u64,
    /// The display directory of the target (ADR 0008), or `None`.
    pub display_dir: Option<PathBuf>,
}

/// A redacted publisher config summary for control surfaces.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RedactedPublisherConfig {
    /// The saved Studio origin.
    pub studio: Option<StudioConfig>,
    /// The short public key, when the key file exists.
    pub short_key: Option<String>,
    pub watch_dir: PathBuf,
    pub endpoint: String,
    /// The retention of the show log, in days (ADR 0017, show log task 003).
    pub show_log_retention_days: u32,
    /// Turns the show log on or off for this instance (ADR 0017 amendment,
    /// show log task 004).
    pub show_log: bool,
    pub targets: Vec<RedactedPublisherTarget>,
}

/// A redacted target summary for control surfaces.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RedactedPublisherTarget {
    /// The live item that this target can change in Studio.
    pub studio_live_item_guid: Option<String>,
    pub name: String,
    pub event_id: String,
    pub token_file: PathBuf,
    pub stream_delay_secs: f64,
    /// The display directory of the target (ADR 0008), or `None`.
    pub display_dir: Option<PathBuf>,
}

/// A config edit failure with a stable command-line meaning.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigEditError {
    TargetExists(String),
    TargetNotFound(String),
}

impl fmt::Display for ConfigEditError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TargetExists(name) => write!(formatter, "target {name} already exists"),
            Self::TargetNotFound(name) => write!(formatter, "target {name} not found"),
        }
    }
}

impl std::error::Error for ConfigEditError {}

#[derive(Debug, Deserialize)]
struct RawConfig {
    studio: Option<StudioConfig>,
    watch_dir: PathBuf,
    endpoint: String,
    /// The show log retention, in days (ADR 0017, show log task 003). `None`
    /// takes the default of [`DEFAULT_SHOW_LOG_RETENTION_DAYS`].
    show_log_retention_days: Option<i64>,
    /// Turns the show log on or off for this instance (ADR 0017 amendment,
    /// show log task 004). `None` takes the default of [`DEFAULT_SHOW_LOG`].
    show_log: Option<bool>,
    #[serde(rename = "target")]
    targets: Vec<RawTarget>,
}

#[derive(Debug, Deserialize)]
struct RawTarget {
    studio_live_item_guid: Option<String>,
    name: String,
    event_id: String,
    token_file: PathBuf,
    stream_delay_secs: Option<f64>,
    icecast_burst_bytes: Option<i64>,
    stream_bitrate_kbps: Option<i64>,
    dead_block_title: Option<String>,
    dead_block_image: Option<String>,
    display_dir: Option<PathBuf>,
    /// Detects a removed `[target.fallback]` table (ADR 0029). The publisher
    /// never reads its content.
    fallback: Option<toml::Value>,
}

#[derive(Debug, Deserialize)]
struct RawTargetSummaryConfig {
    #[serde(default, rename = "target")]
    targets: Vec<RawTargetSummary>,
}

#[derive(Debug, Deserialize)]
struct RawPublisherConfigSummary {
    studio: Option<StudioConfig>,
    watch_dir: PathBuf,
    endpoint: String,
    show_log_retention_days: Option<i64>,
    show_log: Option<bool>,
    #[serde(rename = "target")]
    targets: Vec<RawTargetSummary>,
}

#[derive(Debug, Deserialize)]
struct RawTargetSummary {
    studio_live_item_guid: Option<String>,
    name: String,
    event_id: String,
    token_file: PathBuf,
    stream_delay_secs: Option<f64>,
    icecast_burst_bytes: Option<i64>,
    stream_bitrate_kbps: Option<i64>,
    dead_block_title: Option<String>,
    dead_block_image: Option<String>,
    display_dir: Option<PathBuf>,
    fallback: Option<toml::Value>,
}

/// Loads, validates, and resolves token files for a service config.
///
/// # Errors
///
/// Returns an error when the config file cannot be read, TOML is invalid, a
/// validation rule fails, or a token file is missing or empty.
pub fn load_config(path: &Path, overrides: ConfigOverrides) -> Result<PublisherConfig> {
    let bytes = fs::read(path).with_context(|| format!("read config file {}", path.display()))?;
    load_config_bytes(&bytes, Some(path), overrides)
}

/// Loads config from bytes, resolving token files from disk.
///
/// This helper is public for integration tests and small embedding tools.
///
/// # Errors
///
/// Returns an error when TOML parsing, validation, or token loading fails.
pub fn load_config_bytes(
    bytes: &[u8],
    source_path: Option<&Path>,
    overrides: ConfigOverrides,
) -> Result<PublisherConfig> {
    let text = std::str::from_utf8(bytes).with_context(|| {
        source_path
            .map(|path| format!("read config TOML as UTF-8 {}", path.display()))
            .unwrap_or_else(|| "read config TOML as UTF-8".to_owned())
    })?;
    let raw: RawConfig = toml::from_str(text).with_context(|| {
        source_path
            .map(|path| format!("parse config TOML {}", path.display()))
            .unwrap_or_else(|| "parse config TOML".to_owned())
    })?;
    resolve_config(raw, overrides)
}

/// Lists target stanzas without reading broadcaster tokens.
///
/// # Errors
///
/// Returns an error when the config file cannot be read, TOML is invalid, or a
/// target summary has an invalid stream delay.
pub fn list_config_targets(path: &Path) -> Result<Vec<TargetConfigSummary>> {
    let text =
        fs::read_to_string(path).with_context(|| format!("read config file {}", path.display()))?;
    list_config_targets_from_str(&text)
        .with_context(|| format!("parse config targets {}", path.display()))
}

/// Reads a redacted publisher config without loading token content.
///
/// # Errors
///
/// Returns an error when the config file cannot be read or TOML is invalid.
pub fn show_config(path: &Path) -> Result<RedactedPublisherConfig> {
    let text =
        fs::read_to_string(path).with_context(|| format!("read config file {}", path.display()))?;
    let mut summary =
        show_config_from_str(&text).with_context(|| format!("parse config {}", path.display()))?;
    summary.short_key = crate::studio::existing_short_key(path)?;
    Ok(summary)
}

/// Adds or replaces one target stanza in the config file.
///
/// # Errors
///
/// Returns an error when the existing config cannot be read or parsed, the
/// target is invalid, the token file cannot be read, a different instance
/// already holds the event (ADR 0016), or the write fails.
pub fn add_target_to_config(path: &Path, edit: &TargetConfigEdit, replace: bool) -> Result<()> {
    validate_target_config_edit(edit)?;
    check_event_ownership(path, std::slice::from_ref(&edit.event_id))?;
    let text =
        fs::read_to_string(path).with_context(|| format!("read config file {}", path.display()))?;
    let edited = add_target_to_config_text(&text, edit, replace)?;
    write_config_text_atomic(path, &edited)
}

/// Removes one target stanza from the config file.
///
/// # Errors
///
/// Returns an error when the existing config cannot be read or parsed, the
/// target is missing, or the write fails.
pub fn remove_target_from_config(path: &Path, name: &str) -> Result<()> {
    validate_target_name(name)?;
    let text =
        fs::read_to_string(path).with_context(|| format!("read config file {}", path.display()))?;
    let edited = remove_target_from_config_text(&text, name)?;
    write_config_text_atomic(path, &edited)
}

/// Checks that no other instance already holds one of `event_ids`
/// (ADR 0016 §One Instance For Each Event).
///
/// The check runs only when `config_path` has the instance layout
/// `<root>/<instance>/config.toml`, with `root` named
/// `musicindex-live-publisher`. At a different path, this function does
/// nothing: there is no instance name to find a second writer for.
///
/// With that layout, this function reads the `event_id` of each target in
/// every other instance directory under the same root. It does not run the
/// full validation of `load_config`, and it writes nothing.
///
/// # Errors
///
/// Returns an error that names ADR 0016, the event, the other instance, its
/// configuration path, and this instance, when a different instance holds
/// an event also in `event_ids`. Event identifiers compare with the spaces
/// at the two ends removed, with exact case.
pub fn check_event_ownership(config_path: &Path, event_ids: &[String]) -> Result<()> {
    let Some(layout) = instance_layout(config_path) else {
        return Ok(());
    };

    for other in other_instance_values(&layout, "event_id") {
        let held_by_this_instance = event_ids
            .iter()
            .any(|event_id| event_id.trim() == other.event_id);
        if held_by_this_instance {
            return Err(anyhow!(
                "ADR 0016: event {} belongs to instance {} ({}). Instance {} cannot use it. \
                 Remove the target from one instance.",
                other.event_id,
                other.instance,
                other.config_path.display(),
                layout.instance
            ));
        }
    }
    Ok(())
}

/// The instance name and root directory of a configuration path (ADR 0016).
struct InstanceLayout {
    root: PathBuf,
    instance: String,
}

/// Returns the instance layout of `config_path`.
///
/// A path has an instance only when its file name is `config.toml`, its
/// parent directory has a name (the instance), and the parent of that
/// directory (the root) has the name `musicindex-live-publisher`. A path of
/// another shape gives `None`.
fn instance_layout(config_path: &Path) -> Option<InstanceLayout> {
    if config_path.file_name()? != OsStr::new("config.toml") {
        return None;
    }
    let instance_dir = config_path.parent()?;
    let instance = instance_dir.file_name()?.to_str()?.to_owned();
    let root = instance_dir.parent()?;
    if root.file_name()? != OsStr::new("musicindex-live-publisher") {
        return None;
    }
    Some(InstanceLayout {
        root: root.to_path_buf(),
        instance,
    })
}

/// One `event_id` that another instance's configuration holds (ADR 0016).
struct OtherInstanceEvent {
    instance: String,
    config_path: PathBuf,
    event_id: String,
}

/// Reads the event identifiers of every other instance under `layout.root`.
///
/// An instance is a directory `<root>/<name>` with `name` different from
/// `layout.instance` and with a file `<root>/<name>/config.toml`. A
/// directory with no `config.toml` is not an instance and is ignored. The
/// instances are read in name order, so an error names the same instance on
/// each run.
///
/// A `config.toml` that cannot be read, or that does not parse as TOML,
/// gets a `tracing::warn!` with its path and is skipped. The error of a
/// different instance must not stop this instance. A directory entry that is
/// a symbolic link to a directory counts as an instance.
fn other_instance_values(layout: &InstanceLayout, key: &str) -> Vec<OtherInstanceEvent> {
    let mut names: Vec<String> = fs::read_dir(&layout.root)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter(|entry| entry.path().is_dir())
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| *name != layout.instance)
        .collect();
    names.sort();

    let mut events = Vec::new();
    for name in names {
        let config_path = layout.root.join(&name).join("config.toml");
        let text = match fs::read_to_string(&config_path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => {
                tracing::warn!(
                    path = %config_path.display(),
                    error = %error,
                    "ADR 0016: could not read the configuration of another instance. \
                     Its event check is skipped"
                );
                continue;
            }
        };
        let Ok(table) = toml::from_str::<toml::Table>(&text) else {
            tracing::warn!(
                path = %config_path.display(),
                "ADR 0016: could not parse the configuration of another instance. \
                 Its event check is skipped"
            );
            continue;
        };
        let targets = table
            .get("target")
            .and_then(toml::Value::as_array)
            .into_iter()
            .flatten();
        for target in targets {
            if let Some(event_id) = target.get(key).and_then(toml::Value::as_str) {
                events.push(OtherInstanceEvent {
                    instance: name.clone(),
                    config_path: config_path.clone(),
                    event_id: event_id.trim().to_owned(),
                });
            }
        }
    }
    events
}

/// Lists target stanzas from TOML text without reading broadcaster tokens.
///
/// # Errors
///
/// Returns an error when TOML is invalid or a target summary has an invalid
/// stream delay.
pub fn list_config_targets_from_str(text: &str) -> Result<Vec<TargetConfigSummary>> {
    let raw: RawTargetSummaryConfig =
        toml::from_str(text).context("parse config TOML for target list")?;
    let mut seen = HashSet::new();

    raw.targets
        .into_iter()
        .map(|target| {
            if !seen.insert(target.name.clone()) {
                return Err(anyhow!("duplicate target name {}", target.name));
            }
            let (_, listener_delay_secs) = resolve_target_delay(
                &target.name,
                target.stream_delay_secs,
                target.icecast_burst_bytes,
                target.stream_bitrate_kbps,
            )?;
            reject_removed_fallback_table(&target.name, target.fallback.as_ref())?;
            Ok(TargetConfigSummary {
                name: target.name,
                event_id: target.event_id,
                token_file: target.token_file,
                stream_delay_secs: target.stream_delay_secs.unwrap_or(0.0),
                listener_delay_secs,
                display_dir: target.display_dir,
            })
        })
        .collect()
}

/// Reads a redacted publisher config from TOML text.
///
/// # Errors
///
/// Returns an error when TOML is invalid or the config has invalid target
/// summary data.
pub fn show_config_from_str(text: &str) -> Result<RedactedPublisherConfig> {
    let raw: RawPublisherConfigSummary =
        toml::from_str(text).context("parse config TOML for config show")?;
    if raw.targets.is_empty() {
        return Err(anyhow!("config must define at least one target"));
    }
    let show_log_retention_days = resolve_show_log_retention_days(raw.show_log_retention_days)?;
    let show_log = raw.show_log.unwrap_or(DEFAULT_SHOW_LOG);

    let mut seen = HashSet::new();
    let targets = raw
        .targets
        .into_iter()
        .map(|target| redacted_target_from_raw(target, &mut seen))
        .collect::<Result<Vec<_>>>()?;

    validate_studio(raw.studio.as_ref())?;
    Ok(RedactedPublisherConfig {
        studio: raw.studio,
        short_key: None,
        watch_dir: raw.watch_dir,
        endpoint: raw.endpoint,
        show_log_retention_days,
        show_log,
        targets,
    })
}

/// Adds one target stanza to TOML text, or edits an existing one.
///
/// With `replace`, the edit keeps the existing stanza. It changes the values
/// of `event_id` and `token_file`. It changes `stream_delay_secs` only when
/// the edit gives a delay. Each other line of the stanza stays the same (ADR
/// 0004 §Invariants).
///
/// # Errors
///
/// Returns an error when the existing TOML is invalid, the target exists
/// without `replace`, or a key to change is not on one simple line.
pub fn add_target_to_config_text(
    text: &str,
    edit: &TargetConfigEdit,
    replace: bool,
) -> Result<String> {
    let existing = list_config_targets_from_str(text)?;
    let exists = existing.iter().any(|target| target.name == edit.name);
    if exists && !replace {
        return Err(ConfigEditError::TargetExists(edit.name.clone()).into());
    }

    if exists {
        let lines = split_preserving_newlines(text);
        let span = target_stanza_named(text, &lines, &edit.name)?
            .ok_or_else(|| ConfigEditError::TargetNotFound(edit.name.clone()))?;
        let stanza = edit_target_stanza(&lines[span.start..span.end], edit)?;
        let mut edited = lines[..span.start].concat();
        edited.push_str(&stanza);
        edited.push_str(&lines[span.end..].concat());
        verify_replaced_target(text, &edited, edit)?;
        return Ok(edited);
    }

    let stanza = render_target_config_stanza(edit);
    Ok(append_target_config_stanza(text, &stanza))
}

/// Removes one target stanza from TOML text.
///
/// # Errors
///
/// Returns an error when the existing TOML is invalid or the target is missing.
pub fn remove_target_from_config_text(text: &str, name: &str) -> Result<String> {
    list_config_targets_from_str(text)?;
    let lines = split_preserving_newlines(text);
    let span = target_stanza_named(text, &lines, name)?
        .ok_or_else(|| ConfigEditError::TargetNotFound(name.to_owned()))?;
    let mut edited = lines[..span.start].concat();
    edited.push_str(&lines[span.end..].concat());
    Ok(edited)
}

fn redacted_target_from_raw(
    target: RawTargetSummary,
    seen: &mut HashSet<String>,
) -> Result<RedactedPublisherTarget> {
    if !seen.insert(target.name.clone()) {
        return Err(anyhow!("duplicate target name {}", target.name));
    }
    validate_target_name(&target.name)?;
    validate_no_control_chars("target event_id", &target.event_id)?;
    validate_event_id(&target.name, &target.event_id)?;
    let _ = resolve_target_delay(
        &target.name,
        target.stream_delay_secs,
        target.icecast_burst_bytes,
        target.stream_bitrate_kbps,
    )?;
    resolve_dead_block_title(&target.name, target.dead_block_title.as_deref())?;
    resolve_dead_block_image(&target.name, target.dead_block_image.as_deref())?;
    reject_removed_fallback_table(&target.name, target.fallback.as_ref())?;
    validate_optional_text(
        "studio_live_item_guid",
        target.studio_live_item_guid.as_deref(),
    )?;
    Ok(RedactedPublisherTarget {
        studio_live_item_guid: target.studio_live_item_guid,
        name: target.name,
        event_id: target.event_id,
        token_file: target.token_file,
        stream_delay_secs: target.stream_delay_secs.unwrap_or(0.0),
        display_dir: target.display_dir,
    })
}

fn resolve_config(raw: RawConfig, overrides: ConfigOverrides) -> Result<PublisherConfig> {
    if raw.targets.is_empty() {
        return Err(anyhow!("config must define at least one target"));
    }
    let show_log_retention_days = resolve_show_log_retention_days(raw.show_log_retention_days)?;
    let show_log = raw.show_log.unwrap_or(DEFAULT_SHOW_LOG);

    let mut seen = HashSet::new();
    let targets = raw
        .targets
        .into_iter()
        .map(|target| resolve_target(target, &mut seen))
        .collect::<Result<Vec<_>>>()?;
    let watch_dir = overrides.watch_dir.unwrap_or(raw.watch_dir);
    for target in &targets {
        if let Some(display_dir) = &target.display_dir {
            validate_display_dir(&target.name, display_dir, &watch_dir)?;
        }
    }

    validate_studio(raw.studio.as_ref())?;
    Ok(PublisherConfig {
        studio: raw.studio,
        watch_dir,
        endpoint: overrides.endpoint.unwrap_or(raw.endpoint),
        targets,
        show_log_retention_days,
        show_log,
    })
}

/// Resolves the top-level `show_log_retention_days` key (ADR 0017, show log
/// task 003).
///
/// `None` gives [`DEFAULT_SHOW_LOG_RETENTION_DAYS`]. A value of `0` or less
/// is a configuration error that names the key: `--state-dir` must not open
/// a show log with a retention that deletes a file on the day it writes it.
fn resolve_show_log_retention_days(value: Option<i64>) -> Result<u32> {
    let Some(days) = value else {
        return Ok(DEFAULT_SHOW_LOG_RETENTION_DAYS);
    };
    u32::try_from(days)
        .ok()
        .filter(|&days| days >= 1)
        .ok_or_else(|| anyhow!("show_log_retention_days must be an integer of 1 or more"))
}

/// Refuses a display directory that is empty or that is the watch directory.
///
/// ADR 0008: the publisher reads each JSON file in the watch directory as a
/// drop file, so `display.json` must not be there. The check compares the
/// paths as written, and also after canonicalization when both exist.
fn validate_display_dir(target_name: &str, display_dir: &Path, watch_dir: &Path) -> Result<()> {
    if display_dir.as_os_str().is_empty() {
        return Err(anyhow!(
            "target {target_name} display_dir must not be empty"
        ));
    }
    let same = display_dir == watch_dir
        || matches!(
            (fs::canonicalize(display_dir), fs::canonicalize(watch_dir)),
            (Ok(display), Ok(watch)) if display == watch
        );
    if same {
        return Err(anyhow!(
            "ADR 0008: target {target_name} display_dir {} must not be the watch_dir",
            display_dir.display()
        ));
    }
    Ok(())
}

fn resolve_target(target: RawTarget, seen: &mut HashSet<String>) -> Result<PublisherTarget> {
    if target.name.trim().is_empty() {
        return Err(anyhow!("target name must not be empty"));
    }
    if !seen.insert(target.name.clone()) {
        return Err(anyhow!("duplicate target name {}", target.name));
    }
    validate_event_id(&target.name, &target.event_id)?;
    reject_removed_fallback_table(&target.name, target.fallback.as_ref())?;
    let (stream_delay, listener_delay_secs) = resolve_target_delay(
        &target.name,
        target.stream_delay_secs,
        target.icecast_burst_bytes,
        target.stream_bitrate_kbps,
    )?;
    let dead_block = DeadBlockSettings {
        title: resolve_dead_block_title(&target.name, target.dead_block_title.as_deref())?,
        image: resolve_dead_block_image(&target.name, target.dead_block_image.as_deref())?,
    };

    let token_file = resolve_token_file_path(
        &target.token_file,
        env::var_os("CREDENTIALS_DIRECTORY").as_ref().map(Path::new),
        env::var_os("HOME").as_ref().map(Path::new),
    )?;
    let token = load_token_file(&token_file)?;

    validate_optional_text(
        "studio_live_item_guid",
        target.studio_live_item_guid.as_deref(),
    )?;
    Ok(PublisherTarget {
        studio_live_item_guid: target.studio_live_item_guid,
        name: target.name,
        event_id: target.event_id,
        token_file,
        token,
        stream_delay,
        listener_delay_secs,
        dead_block,
        display_dir: target.display_dir,
    })
}

fn resolve_dead_block_title(target_name: &str, title: Option<&str>) -> Result<String> {
    let Some(title) = title else {
        return Ok(DEFAULT_DEAD_BLOCK_TITLE.to_owned());
    };
    let title = title.trim();
    if title.is_empty() {
        return Err(anyhow!(
            "target {target_name} dead_block_title must not be empty"
        ));
    }
    if title.chars().count() > MAX_DEAD_BLOCK_TITLE_CHARS {
        return Err(anyhow!(
            "target {target_name} dead_block_title must not exceed {MAX_DEAD_BLOCK_TITLE_CHARS} characters"
        ));
    }
    Ok(title.to_owned())
}

/// Gives the `image` of the dead block of a target (ADR 0029 §The Dead Block).
///
/// An absent setting gives `None`. The value is trimmed, and it must be an
/// `http` or `https` URL with a host, of at most
/// `MAX_DEAD_BLOCK_IMAGE_CHARS` characters.
fn resolve_dead_block_image(target_name: &str, image: Option<&str>) -> Result<Option<String>> {
    let Some(image) = image else {
        return Ok(None);
    };
    let image = image.trim();
    if image.chars().count() > MAX_DEAD_BLOCK_IMAGE_CHARS {
        return Err(anyhow!(
            "target {target_name} dead_block_image must not exceed {MAX_DEAD_BLOCK_IMAGE_CHARS} characters"
        ));
    }
    let url_ok = reqwest::Url::parse(image).is_ok_and(|url| {
        matches!(url.scheme(), "http" | "https")
            && url.host_str().is_some_and(|host| !host.is_empty())
    });
    if !url_ok {
        return Err(anyhow!(
            "target {target_name} dead_block_image must be an http or https URL"
        ));
    }
    Ok(Some(image.to_owned()))
}

fn validate_target_config_edit(edit: &TargetConfigEdit) -> Result<()> {
    validate_target_name(&edit.name)?;
    validate_no_control_chars("target event_id", &edit.event_id)?;
    validate_event_id(&edit.name, &edit.event_id)?;
    validate_stream_delay_secs(&edit.name, edit.stream_delay_secs)?;
    validate_token_file_readable(&edit.token_file)
}

fn validate_target_name(name: &str) -> Result<()> {
    if name.trim().is_empty() {
        return Err(anyhow!("target name must not be empty"));
    }
    validate_no_control_chars("target name", name)
}

fn validate_no_control_chars(label: &str, value: &str) -> Result<()> {
    if value.chars().any(char::is_control) {
        return Err(anyhow!("{label} must not contain control characters"));
    }
    Ok(())
}

fn validate_stream_delay_secs(target_name: &str, stream_delay_secs: Option<f64>) -> Result<()> {
    resolve_stream_delay(target_name, stream_delay_secs).map(|_| ())
}

fn resolve_target_delay(
    target_name: &str,
    stream_delay_secs: Option<f64>,
    icecast_burst_bytes: Option<i64>,
    stream_bitrate_kbps: Option<i64>,
) -> Result<(Duration, u64)> {
    let icecast_fields_present = icecast_burst_bytes.is_some() || stream_bitrate_kbps.is_some();
    if icecast_fields_present && stream_delay_secs.is_some() {
        return Err(anyhow!(
            "{ADR_0037}: target {target_name} must use only one delay form"
        ));
    }
    match (icecast_burst_bytes, stream_bitrate_kbps) {
        (None, None) => {
            let duration = resolve_stream_delay(target_name, stream_delay_secs)?;
            let listener_delay_secs = round_listener_delay_secs(duration);
            Ok((duration, listener_delay_secs))
        }
        (Some(burst), Some(bitrate)) => {
            if burst <= 0 || bitrate <= 0 {
                return Err(anyhow!(
                    "{ADR_0037}: target {target_name} icecast_burst_bytes and stream_bitrate_kbps must be positive integers"
                ));
            }
            let numerator = u128::try_from(burst).unwrap_or_default() * 8;
            let denominator = u128::try_from(bitrate).unwrap_or_default() * 1000;
            if numerator > denominator * MAX_STREAM_DELAY_SECS as u128 {
                return Err(anyhow!(
                    "{ADR_0037}: target {target_name} calculated delay exceeds the {MAX_STREAM_DELAY_SECS} second maximum"
                ));
            }
            let delay_nanos = numerator * 1_000_000_000 / denominator;
            let seconds = u64::try_from(delay_nanos / 1_000_000_000)
                .context("calculated stream delay seconds exceed u64")?;
            let nanos = u32::try_from(delay_nanos % 1_000_000_000)
                .context("calculated stream delay nanoseconds exceed u32")?;
            let duration = Duration::new(seconds, nanos);
            let listener_delay_secs = u64::try_from(numerator / denominator)
                .context("calculated listener delay seconds exceed u64")?;
            Ok((duration, listener_delay_secs))
        }
        _ => Err(anyhow!(
            "{ADR_0037}: target {target_name} must set both icecast_burst_bytes and stream_bitrate_kbps"
        )),
    }
}

fn round_listener_delay_secs(stream_delay: Duration) -> u64 {
    let half_up_millis = stream_delay.as_millis().saturating_add(500);
    u64::try_from(half_up_millis / 1000).unwrap_or(u64::MAX)
}

fn validate_token_file_readable(path: &Path) -> Result<()> {
    let metadata =
        fs::metadata(path).with_context(|| format!("inspect token file {}", path.display()))?;
    if !metadata.is_file() {
        return Err(anyhow!("token file {} is not a file", path.display()));
    }
    fs::File::open(path)
        .with_context(|| format!("read token file {}", path.display()))
        .map(|_| ())
}

/// Resolves a target's broadcast stream delay.
///
/// The delay compensates for the buffering between the publisher and a
/// listener's ears. Zero means publish on sight, which is the behavior every
/// config had before this field existed.
fn resolve_stream_delay(target_name: &str, stream_delay_secs: Option<f64>) -> Result<Duration> {
    let Some(seconds) = stream_delay_secs else {
        return Ok(Duration::ZERO);
    };
    if !seconds.is_finite() {
        return Err(anyhow!(
            "target {target_name} stream_delay_secs must be a finite number"
        ));
    }
    if seconds < 0.0 {
        return Err(anyhow!(
            "target {target_name} stream_delay_secs must not be negative"
        ));
    }
    if seconds > MAX_STREAM_DELAY_SECS {
        return Err(anyhow!(
            "target {target_name} stream_delay_secs {seconds} exceeds the {MAX_STREAM_DELAY_SECS} second maximum"
        ));
    }

    Duration::try_from_secs_f64(seconds).with_context(|| {
        format!("target {target_name} stream_delay_secs {seconds} is not a usable duration")
    })
}

fn validate_event_id(target_name: &str, event_id: &str) -> Result<()> {
    let event_id = event_id.trim();
    if event_id.is_empty() {
        return Err(anyhow!("target {target_name} event_id must not be empty"));
    }
    if EVENT_ID_PLACEHOLDERS.contains(&event_id)
        || event_id.contains("replace-with")
        || event_id.contains("provisioned")
    {
        return Err(anyhow!(
            "target {target_name} event_id is still an example placeholder; run provision and paste the returned event_id"
        ));
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct TargetStanzaSpan {
    start: usize,
    end: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TableHeaderKind {
    Target,
    TargetChild,
    Other,
}

fn target_stanza_named(text: &str, lines: &[&str], name: &str) -> Result<Option<TargetStanzaSpan>> {
    for span in target_stanza_spans(lines) {
        let stanza = lines[span.start..span.end].concat();
        if target_name_from_stanza(&stanza)?.as_deref() == Some(name) {
            return Ok(Some(span));
        }
    }

    let summaries = list_config_targets_from_str(text)?;
    if summaries.iter().any(|target| target.name == name) {
        return Err(anyhow!("could not locate target stanza {name}"));
    }
    Ok(None)
}

fn target_name_from_stanza(stanza: &str) -> Result<Option<String>> {
    let value: toml::Value = toml::from_str(stanza).context("parse target stanza")?;
    Ok(value
        .get("target")
        .and_then(toml::Value::as_array)
        .and_then(|targets| targets.first())
        .and_then(|target| target.get("name"))
        .and_then(toml::Value::as_str)
        .map(str::to_owned))
}

fn target_stanza_spans(lines: &[&str]) -> Vec<TargetStanzaSpan> {
    let mut spans = Vec::new();
    let mut current_start = None;

    for (index, line) in lines.iter().enumerate() {
        match table_header_kind(line) {
            Some(TableHeaderKind::Target) => {
                if let Some(start) = current_start {
                    spans.push(TargetStanzaSpan {
                        start,
                        end: trim_span_end(lines, start, index),
                    });
                }
                current_start = Some(index);
            }
            Some(TableHeaderKind::Other) => {
                if let Some(start) = current_start.take() {
                    spans.push(TargetStanzaSpan {
                        start,
                        end: trim_span_end(lines, start, index),
                    });
                }
            }
            Some(TableHeaderKind::TargetChild) | None => {}
        }
    }

    if let Some(start) = current_start {
        spans.push(TargetStanzaSpan {
            start,
            end: trim_span_end(lines, start, lines.len()),
        });
    }

    spans
}

fn trim_span_end(lines: &[&str], start: usize, mut end: usize) -> usize {
    while end > start && is_blank_or_comment(lines[end - 1]) {
        end -= 1;
    }
    end
}

fn is_blank_or_comment(line: &str) -> bool {
    let trimmed = line.trim();
    trimmed.is_empty() || trimmed.starts_with('#')
}

fn table_header_kind(line: &str) -> Option<TableHeaderKind> {
    let trimmed = line.trim_start();
    if !trimmed.starts_with('[') {
        return None;
    }

    let header = trimmed.split('#').next()?.trim();
    if header == "[[target]]" {
        return Some(TableHeaderKind::Target);
    }
    if (header.starts_with("[target.") && header.ends_with(']'))
        || (header.starts_with("[[target.") && header.ends_with("]]"))
    {
        return Some(TableHeaderKind::TargetChild);
    }
    Some(TableHeaderKind::Other)
}

fn split_preserving_newlines(text: &str) -> Vec<&str> {
    text.split_inclusive('\n').collect()
}

fn append_target_config_stanza(text: &str, stanza: &str) -> String {
    if text.is_empty() {
        return stanza.to_owned();
    }

    let mut edited = text.to_owned();
    if !edited.ends_with('\n') {
        edited.push('\n');
    }
    edited.push('\n');
    edited.push_str(stanza);
    edited
}

fn render_target_config_stanza(edit: &TargetConfigEdit) -> String {
    let mut stanza = String::new();
    stanza.push_str("[[target]]\n");
    stanza.push_str(&format!("name = {}\n", toml_string(&edit.name)));
    stanza.push_str(&format!("event_id = {}\n", toml_string(&edit.event_id)));
    stanza.push_str(&format!(
        "token_file = {}\n",
        toml_string(&edit.token_file.display().to_string())
    ));
    if let Some(stream_delay_secs) = edit.stream_delay_secs {
        stanza.push_str(&format!("stream_delay_secs = {stream_delay_secs}\n"));
    }
    stanza
}

/// Keys that `target add --replace` changes.
const REPLACED_TARGET_KEYS: [&str; 3] = ["event_id", "token_file", "stream_delay_secs"];

/// Changes the values of an existing target stanza in place.
///
/// The stanza lines go from the `[[target]]` header to the last key line. Only
/// the key lines before a child table header belong to the target table.
fn edit_target_stanza(lines: &[&str], edit: &TargetConfigEdit) -> Result<String> {
    let token_file = edit.token_file.display().to_string();
    let mut output: Vec<String> = Vec::with_capacity(lines.len() + 1);
    let mut event_id_done = false;
    let mut token_file_line = None;
    let mut stream_delay_done = false;
    let mut in_target_table = true;

    for (index, line) in lines.iter().enumerate() {
        if index > 0 && table_header_kind(line).is_some() {
            in_target_table = false;
        }
        if index == 0 || !in_target_table || is_blank_or_comment(line) {
            output.push((*line).to_owned());
            continue;
        }
        let new_value = match simple_line_key(line) {
            Some("event_id") => {
                event_id_done = true;
                Some(toml_string(&edit.event_id))
            }
            Some("token_file") => {
                token_file_line = Some(output.len());
                Some(toml_string(&token_file))
            }
            Some("stream_delay_secs") => {
                stream_delay_done = true;
                edit.stream_delay_secs.map(|secs| secs.to_string())
            }
            _ => None,
        };
        match new_value {
            Some(value) => output.push(replace_line_value(line, &value, &edit.name)?),
            None => output.push((*line).to_owned()),
        }
    }

    let Some(token_file_index) = token_file_line else {
        return Err(not_simple_key_error(&edit.name, "token_file"));
    };
    if !event_id_done {
        return Err(not_simple_key_error(&edit.name, "event_id"));
    }
    if let (Some(secs), false) = (edit.stream_delay_secs, stream_delay_done) {
        let ending = line_ending(&output[token_file_index]).to_owned();
        if ending.is_empty() {
            output[token_file_index].push('\n');
        }
        output.insert(
            token_file_index + 1,
            format!("stream_delay_secs = {secs}{ending}"),
        );
    }

    Ok(output.concat())
}

/// Returns the bare key of a `key = value` line, or `None` for another form.
fn simple_line_key(line: &str) -> Option<&str> {
    let (key, _value) = line.split_once('=')?;
    let key = key.trim();
    let bare = !key.is_empty()
        && key
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '_' | '-'));
    bare.then_some(key)
}

/// Writes a new value into one `key = value` line.
///
/// The indentation, the space around `=`, a trailing comment and the line
/// ending stay the same. The old value must be a complete TOML value on this
/// line.
fn replace_line_value(line: &str, new_value: &str, target_name: &str) -> Result<String> {
    let ending = line_ending(line);
    let body = &line[..line.len() - ending.len()];
    let Some((key_part, rest)) = body.split_once('=') else {
        return Err(not_simple_key_error(target_name, body.trim()));
    };
    let key = key_part.trim();
    let leading = &rest[..rest.len() - rest.trim_start().len()];
    let value_and_comment = rest.trim_start();

    let parses =
        |candidate: &str| toml::from_str::<toml::Table>(&format!("{key} = {candidate}")).is_ok();
    let value_end = value_and_comment
        .match_indices('#')
        .map(|(position, _)| position)
        .find(|position| parses(&value_and_comment[..*position]))
        .or_else(|| parses(value_and_comment).then_some(value_and_comment.len()));
    let Some(value_end) = value_end else {
        return Err(not_simple_key_error(target_name, key));
    };
    let old_value = value_and_comment[..value_end].trim_end();
    let tail = &value_and_comment[old_value.len()..];

    Ok(format!("{key_part}={leading}{new_value}{tail}{ending}"))
}

fn line_ending(line: &str) -> &str {
    if line.ends_with("\r\n") {
        "\r\n"
    } else if line.ends_with('\n') {
        "\n"
    } else {
        ""
    }
}

fn not_simple_key_error(target_name: &str, key: &str) -> anyhow::Error {
    anyhow!(
        "ADR 0004: target {target_name} key {key} is not a simple one-line `key = value` line. \
         target add --replace cannot edit it in place. Edit the config file by hand"
    )
}

/// Parses the edited text again before the write.
///
/// The edited target must hold the new values. Each other key of that target,
/// and each other part of the config, must hold its old value.
fn verify_replaced_target(old_text: &str, new_text: &str, edit: &TargetConfigEdit) -> Result<()> {
    let old_targets = list_config_targets_from_str(old_text)?;
    let new_targets = list_config_targets_from_str(new_text)
        .context("ADR 0004: target add --replace made a config that does not parse")?;
    let old_target = old_targets
        .iter()
        .find(|target| target.name == edit.name)
        .ok_or_else(|| ConfigEditError::TargetNotFound(edit.name.clone()))?;
    let new_target = new_targets
        .iter()
        .find(|target| target.name == edit.name)
        .ok_or_else(|| anyhow!("ADR 0004: target add --replace lost target {}", edit.name))?;
    let expected_delay = edit
        .stream_delay_secs
        .unwrap_or(old_target.stream_delay_secs);
    let values_match = new_target.event_id == edit.event_id
        && new_target.token_file == edit.token_file
        && new_target.stream_delay_secs == expected_delay
        && new_target.display_dir == old_target.display_dir;

    let mut old_value: toml::Table =
        toml::from_str(old_text).context("parse config TOML for target replace")?;
    let mut new_value: toml::Table =
        toml::from_str(new_text).context("parse edited config TOML for target replace")?;
    for value in [&mut old_value, &mut new_value] {
        remove_replaced_keys(value, &edit.name);
    }

    if !values_match || old_value != new_value {
        return Err(anyhow!(
            "ADR 0004: target add --replace could not edit target {} in place. Edit the config file by hand",
            edit.name
        ));
    }
    Ok(())
}

fn remove_replaced_keys(config: &mut toml::Table, name: &str) {
    let Some(targets) = config.get_mut("target").and_then(toml::Value::as_array_mut) else {
        return;
    };
    for target in targets.iter_mut().filter_map(toml::Value::as_table_mut) {
        if target.get("name").and_then(toml::Value::as_str) == Some(name) {
            for key in REPLACED_TARGET_KEYS {
                target.remove(key);
            }
        }
    }
}

/// Writes changed configuration text with a temporary file and a rename
///
/// # Errors
///
/// Returns an error when the temporary file cannot be created, written, or renamed.
pub(crate) fn write_config_text_atomic(path: &Path, text: &str) -> Result<()> {
    if fs::read_to_string(path).is_ok_and(|old| old == text) {
        return Ok(());
    }
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let file_name = path
        .file_name()
        .ok_or_else(|| anyhow!("config path {} has no file name", path.display()))?;
    // ADR 0021 §The Setup Helper: the config file has mode 0600. The rename
    // gives the config file the mode of the temporary file, and `tempfile`
    // makes it with mode 0600 on Unix.
    let mut temporary = tempfile::Builder::new()
        .prefix(&format!(".{}.", file_name.to_string_lossy()))
        .suffix(".tmp")
        .tempfile_in(parent)
        .with_context(|| format!("create temporary config file for {}", path.display()))?;
    let temp_path = temporary.path().to_path_buf();
    temporary
        .write_all(text.as_bytes())
        .with_context(|| format!("write temporary config file {}", temp_path.display()))?;
    temporary
        .persist(path)
        .map_err(|error| error.error)
        .with_context(|| {
            format!(
                "rename temporary config file {} to {}",
                temp_path.display(),
                path.display()
            )
        })?;
    Ok(())
}

fn toml_string(value: &str) -> String {
    toml::Value::String(value.to_owned()).to_string()
}

fn resolve_token_file_path(
    token_file: &Path,
    credentials_directory: Option<&Path>,
    home_directory: Option<&Path>,
) -> Result<PathBuf> {
    let Some(raw) = token_file.to_str() else {
        return Ok(token_file.to_path_buf());
    };

    if let Some(rest) = raw.strip_prefix("%d/") {
        let credentials_directory = credentials_directory
            .ok_or_else(|| anyhow!("token_file {raw:?} requires CREDENTIALS_DIRECTORY"))?;
        if rest.is_empty() {
            return Err(anyhow!("token_file {raw:?} must name a credential"));
        }
        return Ok(credentials_directory.join(rest));
    }

    if raw == "~" || raw.starts_with("~/") {
        let home_directory =
            home_directory.ok_or_else(|| anyhow!("token_file {raw:?} requires HOME"))?;
        let rest = raw.strip_prefix("~/").unwrap_or_default();
        return Ok(home_directory.join(rest));
    }

    Ok(token_file.to_path_buf())
}

/// Rejects a target stanza that still holds the removed `[target.fallback]`
/// table.
///
/// ADR 0029 replaces the configured fallback with the dead block in
/// `livevalue::dead_payload`. The publisher never reads a `fallback` table;
/// its mere presence is a load error that names the target so the operator
/// can find and delete it.
///
/// # Errors
///
/// Returns an error naming ADR 0029 and the target when `fallback` is
/// `Some`.
fn reject_removed_fallback_table(target_name: &str, fallback: Option<&toml::Value>) -> Result<()> {
    if fallback.is_some() {
        return Err(anyhow!(
            "ADR 0029: [target.fallback] is removed. The publisher uses the dead block. Delete this table from target {target_name}."
        ));
    }
    Ok(())
}

fn load_token_file(path: &Path) -> Result<String> {
    warn_if_token_file_permissive(path);
    let token = fs::read_to_string(path)
        .with_context(|| format!("read token file {}", path.display()))?
        .trim_end_matches(char::is_whitespace)
        .to_owned();

    if token.is_empty() {
        return Err(anyhow!("token file {} is empty", path.display()));
    }

    Ok(token)
}

#[cfg(unix)]
fn warn_if_token_file_permissive(path: &Path) {
    use std::os::unix::fs::PermissionsExt;

    match fs::metadata(path) {
        Ok(metadata) => {
            let mode = metadata.permissions().mode() & 0o777;
            if mode & 0o077 != 0 {
                tracing::warn!(
                    path = %path.display(),
                    mode = format_args!("{mode:03o}"),
                    "token file permissions are more permissive than 0600"
                );
            }
        }
        Err(error) => {
            tracing::warn!(
                path = %path.display(),
                %error,
                "could not inspect token file permissions"
            );
        }
    }
}

#[cfg(not(unix))]
fn warn_if_token_file_permissive(_path: &Path) {}

/// The Studio origin saved after pairing
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct StudioConfig {
    /// The scheme, host and port of Studio.
    pub origin: String,
}

fn validate_optional_text(key: &str, value: Option<&str>) -> Result<()> {
    if value.is_some_and(|value| value.trim().is_empty()) {
        return Err(anyhow!("{key} must not be blank"));
    }
    Ok(())
}

fn validate_studio(studio: Option<&StudioConfig>) -> Result<()> {
    validate_optional_text("studio.origin", studio.map(|studio| studio.origin.as_str()))
}

/// Checks that no sibling instance holds these Studio live items
///
/// # Errors
///
/// Returns an error that names each instance when a sibling holds a live item.
pub fn check_studio_ownership(config_path: &Path, guids: &[String]) -> Result<()> {
    let Some(layout) = instance_layout(config_path) else {
        return Ok(());
    };
    for other in other_instance_values(&layout, "studio_live_item_guid") {
        if guids.iter().any(|guid| guid.trim() == other.event_id) {
            return Err(anyhow!(
                "ADR 0020: Studio live item {} belongs to instance {} ({}). Instance {} cannot use it. Remove the target from one instance.",
                other.event_id,
                other.instance,
                other.config_path.display(),
                layout.instance
            ));
        }
    }
    Ok(())
}

/// Sets or removes the Studio live item of one target
///
/// # Errors
///
/// Returns an error for a blank GUID, an unknown target, or a GUID that a sibling holds.
/// Returns an error when the configuration cannot be read or written.
pub fn set_target_studio(path: &Path, name: &str, guid: Option<&str>) -> Result<()> {
    validate_target_name(name)?;
    validate_optional_text("studio_live_item_guid", guid)?;
    if let Some(guid) = guid {
        check_studio_ownership(path, &[guid.to_owned()])?;
    }
    let text = fs::read_to_string(path).context("read config file")?;
    let lines = split_preserving_newlines(&text);
    let span = target_stanza_named(&text, &lines, name)?
        .ok_or_else(|| ConfigEditError::TargetNotFound(name.to_owned()))?;
    let edited = edit_table_key(
        &lines[span.start..span.end].concat(),
        "studio_live_item_guid",
        guid,
    )?;
    let output = format!(
        "{}{}{}",
        lines[..span.start].concat(),
        edited,
        lines[span.end..].concat()
    );
    let mut expected: toml::Table = toml::from_str(&text).context("parse config file")?;
    let target = expected
        .get_mut("target")
        .and_then(toml::Value::as_array_mut)
        .and_then(|targets| {
            targets
                .iter_mut()
                .find(|target| target.get("name").and_then(toml::Value::as_str) == Some(name))
        })
        .and_then(toml::Value::as_table_mut)
        .ok_or_else(|| ConfigEditError::TargetNotFound(name.to_owned()))?;
    set_table_text_value(target, "studio_live_item_guid", guid);
    verify_config_edit(&expected, &output)?;
    write_config_text_atomic(path, &output)
}

/// Saves the Studio origin while keeping the other configuration lines
///
/// # Errors
///
/// Returns an error when the configuration cannot be read, edited, or written.
pub(crate) fn save_studio_origin(path: &Path, origin: &str) -> Result<()> {
    let text = fs::read_to_string(path).context("read config file")?;
    let table: toml::Table = toml::from_str(&text).context("parse config file")?;
    let lines = split_preserving_newlines(&text);
    let output = if let Some(start) = lines
        .iter()
        .position(|line| line.split('#').next().unwrap_or("").trim() == "[studio]")
    {
        let end = (start + 1..lines.len())
            .find(|&i| table_header_kind(lines[i]).is_some())
            .unwrap_or(lines.len());
        let edited = edit_table_key(&lines[start..end].concat(), "origin", Some(origin))?;
        format!(
            "{}{}{}",
            lines[..start].concat(),
            edited,
            lines[end..].concat()
        )
    } else {
        if table.contains_key("studio") {
            return Err(anyhow!(
                "Studio configuration needs a [studio] table. Edit the config file by hand"
            ));
        }
        append_target_config_stanza(
            &text,
            &format!("[studio]\norigin = {}\n", toml_string(origin)),
        )
    };
    let mut expected = table;
    let studio = expected
        .entry("studio")
        .or_insert_with(|| toml::Value::Table(toml::Table::new()))
        .as_table_mut()
        .ok_or_else(|| anyhow!("studio must be a table"))?;
    set_table_text_value(studio, "origin", Some(origin));
    verify_config_edit(&expected, &output)?;
    write_config_text_atomic(path, &output)
}

fn set_table_text_value(table: &mut toml::Table, key: &str, value: Option<&str>) {
    if let Some(value) = value {
        table.insert(key.to_owned(), toml::Value::String(value.to_owned()));
    } else {
        table.remove(key);
    }
}

fn verify_config_edit(expected: &toml::Table, text: &str) -> Result<()> {
    let actual: toml::Table = toml::from_str(text).context("parse edited config")?;
    if expected != &actual {
        return Err(anyhow!(
            "Cannot change this configuration in place. Edit the config file by hand"
        ));
    }
    Ok(())
}

fn edit_table_key(text: &str, key: &str, value: Option<&str>) -> Result<String> {
    let lines = split_preserving_newlines(text);
    let end = (1..lines.len())
        .find(|&i| table_header_kind(lines[i]).is_some())
        .unwrap_or(lines.len());
    let mut output = String::new();
    let mut found = false;
    for line in &lines[..end] {
        if line.split_once('=').is_some_and(|(name, _)| {
            let name = name.trim();
            name == key || name == format!("\"{key}\"") || name == format!("'{key}'")
        }) {
            found = true;
            if let Some(value) = value {
                output.push_str(&replace_line_value(line, &toml_string(value), "studio")?);
            }
        } else {
            output.push_str(line);
        }
    }
    if !found && let Some(value) = value {
        if !output.ends_with('\n') {
            output.push('\n');
        }
        output.push_str(&format!("{key} = {}\n", toml_string(value)));
    }
    output.push_str(&lines[end..].concat());
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn config_write_keeps_mode_0600_and_ignores_old_temporary_symlink() -> Result<()> {
        use std::os::unix::fs::PermissionsExt;

        let temp = tempfile::tempdir()?;
        let path = temp.path().join("config.toml");
        fs::write(&path, "old content")?;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644))?;
        let victim = temp.path().join("victim.txt");
        fs::write(&victim, "original")?;
        let old_temp = temp
            .path()
            .join(format!(".config.toml.tmp-{}", std::process::id()));
        std::os::unix::fs::symlink(&victim, &old_temp)?;

        write_config_text_atomic(&path, "new content")?;

        assert_eq!(fs::read(&victim)?, b"original");
        assert_eq!(fs::read(&path)?, b"new content");
        assert_eq!(fs::metadata(&path)?.permissions().mode() & 0o777, 0o600);
        assert!(old_temp.is_symlink());
        Ok(())
    }

    #[test]
    fn config_write_success_leaves_no_temporary_file() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let path = temp.path().join("config.toml");

        write_config_text_atomic(&path, "new content")?;

        assert_eq!(fs::read(&path)?, b"new content");
        let entries = fs::read_dir(temp.path())?.collect::<std::io::Result<Vec<_>>>()?;
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].path(), path);
        Ok(())
    }

    #[test]
    fn config_write_failed_persist_leaves_no_temporary_file() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let path = temp.path().join("config.toml");
        fs::create_dir(&path)?;
        fs::write(path.join("keep"), "original")?;

        let error = write_config_text_atomic(&path, "new content").unwrap_err();

        assert!(error.to_string().contains("rename temporary config file"));
        assert_eq!(fs::read(path.join("keep"))?, b"original");
        let entries = fs::read_dir(temp.path())?.collect::<std::io::Result<Vec<_>>>()?;
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].path(), path);
        Ok(())
    }

    #[test]
    fn credential_token_path_expands_from_credentials_directory() -> Result<()> {
        let path = resolve_token_file_path(
            Path::new("%d/default.token"),
            Some(Path::new(
                "/run/credentials/musicindex-live-publisher.service",
            )),
            None,
        )?;

        assert_eq!(
            path,
            Path::new("/run/credentials/musicindex-live-publisher.service/default.token")
        );
        Ok(())
    }

    #[test]
    fn credential_token_path_requires_credentials_directory() {
        let error = resolve_token_file_path(Path::new("%d/default.token"), None, None);

        assert!(
            error.is_err_and(|error| {
                error.to_string().contains("requires CREDENTIALS_DIRECTORY")
            })
        );
    }

    #[test]
    fn home_token_path_expands_from_home_directory() -> Result<()> {
        let path = resolve_token_file_path(
            Path::new("~/.config/musicindex-live-publisher/tokens/default.token"),
            None,
            Some(Path::new("/home/tester")),
        )?;

        assert_eq!(
            path,
            Path::new("/home/tester/.config/musicindex-live-publisher/tokens/default.token")
        );
        Ok(())
    }

    #[test]
    fn home_token_path_requires_home_directory() {
        let error = resolve_token_file_path(Path::new("~/default.token"), None, None);

        assert!(error.is_err_and(|error| error.to_string().contains("requires HOME")));
    }

    const VERIFY_OLD: &str = "watch_dir = \"/w\"\nendpoint = \"https://e\"\n\n\
[[target]]\nname = \"a\"\nevent_id = \"event-a\"\ntoken_file = \"/t/a\"\n\
display_dir = \"/d/a\"\n\n\
[[target]]\nname = \"b\"\nevent_id = \"event-b\"\ntoken_file = \"/t/b\"\n";

    fn verify_edit() -> TargetConfigEdit {
        TargetConfigEdit {
            name: "a".to_owned(),
            event_id: "event-new".to_owned(),
            token_file: PathBuf::from("/t/new"),
            stream_delay_secs: None,
        }
    }

    #[test]
    fn verify_replaced_target_accepts_a_correct_edit() -> Result<()> {
        let new = VERIFY_OLD
            .replacen("event-a", "event-new", 1)
            .replacen("/t/a", "/t/new", 1);

        verify_replaced_target(VERIFY_OLD, &new, &verify_edit())
    }

    #[test]
    fn verify_replaced_target_refuses_a_lost_display_dir() {
        let new = VERIFY_OLD
            .replacen("event-a", "event-new", 1)
            .replacen("/t/a", "/t/new", 1)
            .replacen("display_dir = \"/d/a\"\n", "", 1);

        let result = verify_replaced_target(VERIFY_OLD, &new, &verify_edit());

        assert!(result.is_err_and(|error| error.to_string().contains("ADR 0004")));
    }

    #[test]
    fn verify_replaced_target_refuses_a_change_to_another_target() {
        let new = VERIFY_OLD
            .replacen("event-a", "event-new", 1)
            .replacen("/t/a", "/t/new", 1)
            .replacen("event-b", "event-changed", 1);

        let result = verify_replaced_target(VERIFY_OLD, &new, &verify_edit());

        assert!(result.is_err_and(|error| error.to_string().contains("ADR 0004")));
    }

    #[test]
    fn verify_replaced_target_refuses_an_old_value() {
        let new = VERIFY_OLD.replacen("/t/a", "/t/new", 1);

        let result = verify_replaced_target(VERIFY_OLD, &new, &verify_edit());

        assert!(result.is_err_and(|error| error.to_string().contains("ADR 0004")));
    }
}

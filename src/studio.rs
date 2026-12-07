//! Studio pairing and the public key summary (ADR 0020).

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow};
use serde::Serialize;
use studio_app_client::nostr::nips::nip19::ToBech32;
use studio_app_client::{AppSigner, Client, Error, FileSigner, PairingText};

use crate::config::{save_studio_origin, show_config_from_str};

/// The public result of a Studio pairing
#[derive(Debug, Serialize)]
pub struct Connection {
    /// Indicates that the pairing succeeded.
    pub ok: bool,
    /// The saved origin of Studio.
    pub studio_origin: String,
    /// The short public key of this instance.
    pub short_key: String,
    /// The relay origin supplied to Studio.
    pub live_value_origin: String,
}

/// Returns the Studio key path in the configuration folder
pub fn key_path(config_path: &Path) -> PathBuf {
    config_path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("studio/studio.key")
}

fn short_key(signer: &FileSigner) -> Result<String> {
    let npub = signer
        .public_key()
        .to_bech32()
        .map_err(|_| anyhow!("cannot encode the Studio public key"))?;
    Ok(musicindex_value::short_address(&npub))
}

/// Reads the short public key only when the key file exists
///
/// # Errors
///
/// Returns an error when the key file cannot be inspected or the signer refuses it.
pub fn existing_short_key(config_path: &Path) -> Result<Option<String>> {
    let path = key_path(config_path);
    if !path.try_exists().context("inspect Studio key file")? {
        return Ok(None);
    }
    short_key(&FileSigner::load_or_create(path)?).map(Some)
}

/// Pairs this instance with Studio and saves its origin
///
/// The command supplies text from the clipboard or a prompt that hides the input.
///
/// # Errors
///
/// Returns an error when the configuration, pairing, signer, or configuration write fails.
pub fn pair(config_path: &Path, text: &str) -> Result<Connection> {
    let config_text = std::fs::read_to_string(config_path).context("read config file")?;
    let config = show_config_from_str(&config_text)?;
    let pairing = match config.studio {
        Some(studio) => PairingText::parse_with_origin(text, &studio.origin),
        None => PairingText::parse(text),
    }
    .map_err(safe_error)?;
    let endpoint = reqwest::Url::parse(&config.endpoint).context("parse relay endpoint")?;
    let live_value_origin = endpoint.origin().ascii_serialization();
    let signer = FileSigner::load_or_create(key_path(config_path)).map_err(safe_error)?;
    let short_key = short_key(&signer)?;
    // The pairing request uses the clock warning callback.
    let client = Client::pair_with(
        &pairing,
        signer,
        &live_value_origin,
        Some(Box::new(|seconds| {
            tracing::warn!(seconds, "Correct the computer clock to match Studio");
        })),
    )
    .map_err(safe_error)?;
    save_studio_origin(config_path, client.origin())?;
    Ok(Connection {
        ok: true,
        studio_origin: client.origin().to_owned(),
        short_key,
        live_value_origin,
    })
}

/// An error of a Studio command with a fixed code for the JSON output.
#[derive(Debug)]
pub struct CodedError {
    /// The fixed code, for example `not_paired`.
    pub code: &'static str,
    message: String,
}

impl CodedError {
    fn error(code: &'static str, message: &str) -> anyhow::Error {
        anyhow::Error::new(Self {
            code,
            message: message.to_owned(),
        })
    }
}

impl std::fmt::Display for CodedError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for CodedError {}

/// Returns a stable code for a Studio command error
pub fn error_code(error: &anyhow::Error) -> &'static str {
    if let Some(coded) = error.downcast_ref::<CodedError>() {
        return coded.code;
    }
    if let Some(input) = error.downcast_ref::<studio_app_client::input::InputError>() {
        return match input {
            studio_app_client::input::InputError::Clipboard => "clipboard_unavailable",
            studio_app_client::input::InputError::NoTerminal => "no_terminal",
            _ => "input_failed",
        };
    }
    match error.downcast_ref::<Error>() {
        Some(Error::CodeUsed) => "app_code_used",
        Some(Error::CodeInvalid) => "app_code_invalid",
        Some(Error::ClockWrong(_)) => "clock_wrong",
        Some(Error::SignatureInvalid) => "app_signature_invalid",
        Some(Error::KeyRequired) => "app_key_required",
        Some(Error::KeyInUse) => "app_key_in_use",
        Some(Error::TooManyAttempts) => "too_many_attempts",
        Some(Error::PairingTextInvalid(_)) => "pairing_text_invalid",
        Some(Error::OriginInvalid(_)) => "origin_invalid",
        Some(Error::Signer(_)) => "signer_failed",
        Some(Error::Network(_)) => "network",
        _ => "studio_connect_failed",
    }
}

fn safe_error(error: Error) -> anyhow::Error {
    match error {
        Error::CodeUsed => anyhow::Error::new(error).context(
            "A different app possibly used the pairing text. Remove that app in Studio and make a new pairing text."
        ),
        // A server error code can contain arbitrary text.
        Error::Other { .. } => anyhow!("Studio refused the pairing request"),
        _ => error.into(),
    }
}

/// The retry times for Studio requests (ADR 0020 item 7).
#[derive(Debug, Clone, Copy)]
pub struct RetryPolicy {
    /// The interval after the first network error.
    pub initial_backoff: std::time::Duration,
    /// The maximum network retry interval.
    pub max_backoff: std::time::Duration,
    /// The maximum time for a network error sequence.
    pub failure_limit: std::time::Duration,
    /// The interval after a draft refusal.
    pub draft_wait: std::time::Duration,
    /// The interval when Studio has no grant.
    pub grant_wait: std::time::Duration,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        use std::time::Duration;
        Self {
            initial_backoff: Duration::from_secs(1),
            max_backoff: Duration::from_secs(60),
            failure_limit: Duration::from_secs(600),
            draft_wait: Duration::from_secs(30),
            grant_wait: Duration::from_secs(60),
        }
    }
}

/// Makes the Socket.IO and MusicIndex addresses for one relay event.
///
/// # Errors
///
/// Returns an error when the endpoint has no HTTP origin.
pub fn live_value_uris(endpoint: &str, event_id: &str) -> Result<(String, String)> {
    let endpoint = reqwest::Url::parse(endpoint).context("parse relay endpoint")?;
    anyhow::ensure!(
        matches!(endpoint.scheme(), "http" | "https"),
        "relay endpoint has no HTTP origin"
    );
    let origin = endpoint.origin().ascii_serialization();
    let mut socket = reqwest::Url::parse(&format!("{origin}/event"))?;
    socket.query_pairs_mut().append_pair("event_id", event_id);
    let mut musicindex = reqwest::Url::parse(&format!("{origin}/v1/liveitems/"))?;
    musicindex
        .path_segments_mut()
        .map_err(|_| anyhow!("relay endpoint has no HTTP origin"))?
        .pop_if_empty()
        .push(event_id);
    Ok((socket.into(), musicindex.into()))
}

#[derive(serde::Deserialize, Serialize)]
struct StudioState {
    version: u32,
    clock_warning_secs: Option<i64>,
    targets: std::collections::BTreeMap<String, TargetState>,
}

impl Default for StudioState {
    fn default() -> Self {
        Self {
            version: 1,
            clock_warning_secs: None,
            targets: Default::default(),
        }
    }
}

#[derive(serde::Deserialize, Serialize)]
struct TargetState {
    item_guid: String,
    state: String,
    code: Option<String>,
    message: Option<String>,
    updated_at: String,
}

struct StatusFile<'a> {
    dir: &'a Path,
    name: &'a str,
    guid: &'a str,
    ending: bool,
}

impl StatusFile<'_> {
    fn locked<T>(&self, action: impl FnOnce(&mut StudioState) -> Result<T>) -> Result<T> {
        std::fs::create_dir_all(self.dir).context("create Studio state folder")?;
        let lock = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(self.dir.join("studio.json.lock"))
            .context("open Studio state lock")?;
        lock.lock().context("lock Studio state file")?;
        let path = self.dir.join("studio.json");
        let mut state = match std::fs::read(&path) {
            Ok(bytes) => {
                serde_json::from_slice::<StudioState>(&bytes).context("read Studio state")?
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => StudioState::default(),
            Err(error) => return Err(error).context("read Studio state"),
        };
        anyhow::ensure!(state.version == 1, "unknown Studio state version");
        let before = serde_json::to_string_pretty(&state)?;
        let result = action(&mut state)?;
        let after = serde_json::to_string_pretty(&state)?;
        if before != after {
            crate::config::write_config_text_atomic(&path, &after)?;
        }
        Ok(result)
    }

    fn cancelled_in(&self, state: &StudioState) -> bool {
        !self.ending
            && state.targets.get(self.name).is_some_and(|record| {
                record.item_guid == self.guid && matches!(record.state.as_str(), "ending" | "ended")
            })
    }

    fn ended(&self) -> Result<bool> {
        self.locked(|state| {
            Ok(state
                .targets
                .get(self.name)
                .is_some_and(|record| record.item_guid == self.guid && record.state == "ended"))
        })
    }

    fn cancelled(&self) -> Result<bool> {
        self.locked(|state| Ok(self.cancelled_in(state)))
    }

    fn set(&self, value: &str, code: Option<&str>, message: Option<&str>) -> Result<()> {
        self.locked(|state| {
            if self.cancelled_in(state) {
                return Ok(());
            }
            let changed = state.targets.get(self.name).is_none_or(|old| {
                old.item_guid != self.guid
                    || old.state != value
                    || old.code.as_deref() != code
                    || old.message.as_deref() != message
            });
            if changed {
                state.targets.insert(self.name.to_owned(), TargetState {
                    item_guid: self.guid.to_owned(), state: value.to_owned(),
                    code: code.map(str::to_owned), message: message.map(str::to_owned),
                    updated_at: crate::showlog::format_observed_at(std::time::SystemTime::now()),
                });
                tracing::info!(
                    target = self.name,
                    state = value,
                    code,
                    "Studio state changed"
                );
            }
            Ok(())
        })
    }

    fn wait(&self, duration: std::time::Duration) -> Result<bool> {
        let deadline = std::time::Instant::now() + duration;
        loop {
            if self.cancelled()? {
                return Ok(false);
            }
            let remaining = deadline.saturating_duration_since(std::time::Instant::now());
            if remaining.is_zero() {
                return Ok(true);
            }
            std::thread::sleep(remaining.min(std::time::Duration::from_secs(1)));
        }
    }
}

/// The text of the status file for the draft wait (ADR 0020 item 7).
pub const DRAFT_MESSAGE: &str = "Write or discard the draft of this feed in Studio";
/// The text of the status file for the stream wait (ADR 0020 Open Points).
pub const STREAM_MESSAGE: &str = "Start the stream of this show";

/// The code and the text of a refusal that is a wait with no time limit.
fn wait_refusal(error: &Error) -> Option<(&'static str, &'static str)> {
    match error {
        Error::DraftWithChanges => Some(("draft_open", DRAFT_MESSAGE)),
        Error::Other { status: 409, code } if code == "stream_not_live" => {
            Some(("stream_not_live", STREAM_MESSAGE))
        }
        _ => None,
    }
}

fn write_error_code(error: &Error) -> &str {
    match error {
        Error::NotGranted => "not_granted",
        Error::VaultLocked => "vault_locked",
        Error::LiveValueInvalid => "live_value_invalid",
        Error::Other { code, .. } => code,
        _ => error_code(&anyhow::Error::new(error.clone())),
    }
}

// The start and end operations use this retry loop. A retry repeats only the unsuccessful step.
fn request<T>(
    status: &StatusFile<'_>,
    policy: RetryPolicy,
    mut action: impl FnMut() -> std::result::Result<T, Error>,
) -> Result<Option<T>> {
    let mut first_failure = None;
    let mut delay = policy.initial_backoff;
    loop {
        if status.cancelled()? {
            return Ok(None);
        }
        match action() {
            Ok(value) => return Ok(Some(value)),
            Err(error) => {
                let code = write_error_code(&error);
                let wait = if let Some((wait_code, message)) = wait_refusal(&error) {
                    status.set("waiting", Some(wait_code), Some(message))?;
                    // A draft or stream wait has no network error time limit.
                    first_failure = None;
                    delay = policy.initial_backoff;
                    policy.draft_wait
                } else if matches!(error, Error::Network(_) | Error::TooManyAttempts) {
                    let first = first_failure.get_or_insert_with(std::time::Instant::now);
                    let remaining = policy.failure_limit.saturating_sub(first.elapsed());
                    if remaining.is_zero() {
                        status.set("failed", Some(code), Some(&error.to_string()))?;
                        return Err(error.into());
                    }
                    let wait = delay.min(remaining);
                    delay = delay.saturating_mul(2).min(policy.max_backoff);
                    wait
                } else {
                    status.set("stopped", Some(code), Some(&error.to_string()))?;
                    return Err(error.into());
                };
                if !status.wait(wait)? {
                    return Ok(None);
                }
                if first_failure.is_some_and(|first| first.elapsed() >= policy.failure_limit) {
                    status.set("failed", Some(code), Some(&error.to_string()))?;
                    return Err(error.into());
                }
            }
        }
    }
}

/// Runs the Studio writes for one target without relay work.
///
/// With `ending`, this function ends the show. With `ending` false, it starts the show.
///
/// # Errors
///
/// Returns an error when the configuration, state file, or Studio request cannot be used.
pub fn run_target(
    config_path: &Path,
    state_dir: &Path,
    name: &str,
    policy: RetryPolicy,
    ending: bool,
) -> Result<()> {
    run_target_with_endpoint(config_path, state_dir, name, policy, ending, None)
}

fn run_target_with_endpoint(
    config_path: &Path,
    state_dir: &Path,
    name: &str,
    policy: RetryPolicy,
    ending: bool,
    endpoint: Option<&str>,
) -> Result<()> {
    let config = show_config_from_str(
        &std::fs::read_to_string(config_path).context("read Studio configuration")?,
    )?;
    let target = config
        .targets
        .iter()
        .find(|target| target.name == name)
        .ok_or_else(|| CodedError::error("target_not_found", "Studio target does not exist"))?;
    let guid = target.studio_live_item_guid.as_deref().ok_or_else(|| {
        CodedError::error(
            "no_live_item_guid",
            "Studio target has no live item GUID. Run target studio first",
        )
    })?;
    let status = StatusFile {
        dir: state_dir,
        name,
        guid,
        ending,
    };
    if status.cancelled()? || (ending && status.ended()?) {
        // Studio ends the grant at `ended`, so a second end has nothing to
        // write (Studio core `write_granted` step 6).
        return Ok(());
    }
    status.set(if ending { "ending" } else { "starting" }, None, None)?;
    let Some(studio) = config.studio.filter(|_| key_path(config_path).is_file()) else {
        status.set("not_paired", None, None)?;
        if ending {
            return Err(CodedError::error(
                "not_paired",
                "Studio is not paired. Run studio connect first",
            ));
        }
        return Ok(());
    };
    let setup = || {
        Client::connect(
            &studio.origin,
            FileSigner::load_or_create(key_path(config_path))?,
        )
    };
    let Some(client) = request(&status, policy, setup)? else {
        return Ok(());
    };
    let warning_dir = state_dir.to_owned();
    let warning_name = name.to_owned();
    let warning_guid = guid.to_owned();
    let client = client.with_clock_warning(move |seconds| {
        let status = StatusFile {
            dir: &warning_dir,
            name: &warning_name,
            guid: &warning_guid,
            ending,
        };
        if let Err(error) = status.locked(|state| {
            state.clock_warning_secs = Some(seconds);
            Ok(())
        }) {
            tracing::warn!(%error, "Cannot save the Studio clock warning");
        }
        tracing::warn!(seconds, "Correct the computer clock to match Studio");
    });
    let grant = loop {
        let Some(shows) = request(&status, policy, || client.shows())? else {
            return Ok(());
        };
        if let Some(show) = shows.iter().find(|show| show.item_guid == guid) {
            break (show.grant_id, show.status.clone());
        }
        status.set("no_grant", ending.then_some("no_grant"), None)?;
        if ending {
            return Err(CodedError::error(
                "no_grant",
                "Studio has no open grant for this live item",
            ));
        }
        if !status.wait(policy.grant_wait)? {
            return Ok(());
        }
    };
    let (socket, musicindex) =
        live_value_uris(endpoint.unwrap_or(&config.endpoint), &target.event_id)?;
    let (grant, show_status) = grant;
    // Studio permits only `pending` to `live` and `live` to `ended`. After a
    // restart during a show, the show is live already (ADR 0020 item 10).
    let steps = if !ending && show_status.as_deref() == Some("live") {
        2
    } else {
        3
    };
    for step in 0..steps {
        let result = request(&status, policy, || {
            if ending {
                // Studio ends the grant at `ended`. The values go first, and
                // `ended` is the last write (ADR 0020 item 6).
                match step {
                    0 => client.remove_live_value_of(grant, "socket.io"),
                    1 => client.remove_live_value_of(grant, "musicindex"),
                    _ => client.set_status(grant, studio_app_client::ShowStatus::Ended),
                }
            } else {
                match step {
                    0 => client.set_live_value(grant, &socket, "socket.io"),
                    1 => client.set_live_value(grant, &musicindex, "musicindex"),
                    _ => client.set_status(grant, studio_app_client::ShowStatus::Live),
                }
            }
        })?;
        if result.is_none() {
            return Ok(());
        }
    }
    status.set(if ending { "ended" } else { "live" }, None, None)
}

/// Starts one Studio worker thread for each configured target.
///
/// The service does not join these threads during shutdown.
pub fn start(config_path: &Path, state_dir: &Path, config: &crate::config::PublisherConfig) {
    for target in &config.targets {
        if target.studio_live_item_guid.is_none() {
            continue;
        }
        let config_path = config_path.to_owned();
        let state_dir = state_dir.to_owned();
        let name = target.name.clone();
        let endpoint = config.endpoint.clone();
        let result = std::thread::Builder::new()
            .name("studio-writes".to_owned())
            .spawn(move || {
                if let Err(error) = run_target_with_endpoint(
                    &config_path,
                    &state_dir,
                    &name,
                    RetryPolicy::default(),
                    false,
                    Some(&endpoint),
                ) {
                    tracing::warn!(target = name, %error, "Studio writes stopped");
                }
            });
        if let Err(error) = result {
            tracing::warn!(%error, "Cannot start the Studio worker");
        }
    }
}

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

/// Returns a stable code for a Studio command error
pub fn error_code(error: &anyhow::Error) -> &'static str {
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

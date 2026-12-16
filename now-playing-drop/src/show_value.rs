//! Read and apply the show value file of ADR 0052.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use anyhow::{Result, anyhow};
use serde::Deserialize;

use crate::{PaymentRoute, merge};

/// The show value schema of ADR 0052.
pub const SHOW_VALUE_SCHEMA: &str = "musicindex.showvalue/1";

/// The show value file name of ADR 0052.
pub const SHOW_VALUE_FILE_NAME: &str = "show-value.json";

/// The show value byte limit of ADR 0052.
pub const MAX_SHOW_VALUE_BYTES: u64 = 64 * 1024;

/// The show recipients and song percentage of ADR 0052.
#[derive(Debug, Clone, PartialEq)]
pub struct ShowValue {
    /// The song percentage after show fees, as specified in ADR 0052.
    pub remote_percentage: f64,
    /// The show recipients and fees, as specified in ADR 0052.
    pub value_routes: Vec<PaymentRoute>,
}

/// Returns the show value path of ADR 0052.
#[must_use]
pub fn show_value_path(config_home: &Path, instance: &str) -> PathBuf {
    config_home
        .join("musicindex-live-publisher")
        .join(instance)
        .join(SHOW_VALUE_FILE_NAME)
}

/// Reads the optional show value file of ADR 0052.
///
/// # Errors
///
/// Returns an error if the read fails or the file violates ADR 0052 R-SHOW-1.
pub fn read_show_value(path: &Path) -> Result<Option<ShowValue>> {
    let error_at_path = |error: String| anyhow!("ADR 0052 R-SHOW-1: {}: {error}", path.display());
    let bytes = match bounded_read::read_bounded(path, MAX_SHOW_VALUE_BYTES) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error_at_path(error.to_string())),
    };
    parse_show_value(&bytes).map(Some).map_err(error_at_path)
}

fn parse_show_value(bytes: &[u8]) -> std::result::Result<ShowValue, String> {
    #[derive(Deserialize)]
    struct FileValue {
        schema: String,
        remote_percentage: f64,
        value_routes: Vec<PaymentRoute>,
    }
    let object: serde_json::Map<String, serde_json::Value> =
        serde_json::from_slice(bytes).map_err(|error| error.to_string())?;
    let value: FileValue = serde_json::from_value(serde_json::Value::Object(object))
        .map_err(|error| error.to_string())?;
    if value.schema != SHOW_VALUE_SCHEMA {
        return Err(format!("schema must be {SHOW_VALUE_SCHEMA}"));
    }
    if !value.remote_percentage.is_finite() || !(0.0..=100.0).contains(&value.remote_percentage) {
        return Err("remote_percentage must be a finite number from 0 to 100".to_owned());
    }
    Ok(ShowValue {
        remote_percentage: value.remote_percentage,
        value_routes: value.value_routes,
    })
}

/// Encodes the show value file of ADR 0052.
///
/// # Errors
///
/// Returns an error if the input or encoded file violates ADR 0052 R-SHOW-1.
pub fn encode_show_value(remote_percentage: f64, routes_json: &str) -> Result<Vec<u8>> {
    let input_error = |error| anyhow!("ADR 0052 R-SHOW-1: {error}");
    if routes_json.len() as u64 > MAX_SHOW_VALUE_BYTES {
        return Err(input_error(format!(
            "routes JSON exceeds {MAX_SHOW_VALUE_BYTES} bytes"
        )));
    }
    let routes: Vec<serde_json::Value> =
        serde_json::from_str(routes_json).map_err(|error| input_error(error.to_string()))?;
    let value = serde_json::json!({
        "schema": SHOW_VALUE_SCHEMA,
        "remote_percentage": remote_percentage,
        "value_routes": routes,
    });
    let bytes =
        serde_json::to_vec_pretty(&value).map_err(|error| input_error(error.to_string()))?;
    if bytes.len() as u64 > MAX_SHOW_VALUE_BYTES {
        return Err(input_error(format!(
            "show value exceeds {MAX_SHOW_VALUE_BYTES} bytes"
        )));
    }
    parse_show_value(&bytes).map_err(input_error)?;
    Ok(bytes)
}

/// Applies show recipients only to usable song routes, as specified in ADR 0052.
#[must_use]
pub fn apply_show_value(show: Option<&ShowValue>, song: Vec<PaymentRoute>) -> Vec<PaymentRoute> {
    match show {
        Some(show) if merge::has_percentage(&song) => {
            merge::merged_routes(&show.value_routes, &song, show.remote_percentage)
        }
        _ => song,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn reads_correct_value_and_missing_file() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let path = temp.path().join("show-value.json");
        assert_eq!(read_show_value(&path)?, None);
        fs::write(
            &path,
            r#"{"schema":"musicindex.showvalue/1","remote_percentage":90,"value_routes":[{"recipient_name":"Alice","split":95},{"split":5,"fee":true}]}"#,
        )?;
        let value = read_show_value(&path)?.unwrap();
        assert_eq!(value.remote_percentage, 90.0);
        assert_eq!(
            value.value_routes[0].recipient_name.as_deref(),
            Some("Alice")
        );
        assert_eq!(value.value_routes[1].fee, Some(true));
        for percentage in [0, 100] {
            fs::write(
                &path,
                format!(
                    r#"{{"schema":"musicindex.showvalue/1","remote_percentage":{percentage},"value_routes":[]}}"#
                ),
            )?;
            assert_eq!(
                read_show_value(&path)?.unwrap().remote_percentage,
                f64::from(percentage)
            );
        }
        Ok(())
    }

    #[test]
    fn refuses_invalid_files_with_adr_and_path() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let path = temp.path().join("show-value.json");
        let mut cases = vec![
            r#"{"schema":"other","remote_percentage":90,"value_routes":[]}"#.to_owned(),
            r#"{"schema":"musicindex.showvalue/1","value_routes":[]}"#.to_owned(),
            "{".to_owned(),
            r#"["musicindex.showvalue/1",90,[]]"#.to_owned(),
            " ".repeat(MAX_SHOW_VALUE_BYTES as usize + 1),
        ];
        for percentage in ["-1", "101", "null", r#""90""#, "1e400", "NaN"] {
            cases.push(format!(
                r#"{{"schema":"musicindex.showvalue/1","remote_percentage":{percentage},"value_routes":[]}}"#
            ));
        }
        for contents in cases {
            fs::write(&path, contents)?;
            let error = read_show_value(&path).unwrap_err().to_string();
            assert!(error.starts_with("ADR 0052 R-SHOW-1:"), "{error}");
            assert!(error.contains(&path.display().to_string()), "{error}");
        }
        Ok(())
    }

    #[test]
    fn encoded_value_passes_the_reader() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let path = temp.path().join(SHOW_VALUE_FILE_NAME);
        let routes = r#"[{"route_type":"lnaddress","address":"dj@example.com","split":95},{"route_type":"lnaddress","split":5,"fee":true}]"#;
        for percentage in [0.0, 90.0, 100.0] {
            fs::write(&path, encode_show_value(percentage, routes)?)?;
            let value = read_show_value(&path)?.unwrap();
            assert_eq!(value.remote_percentage, percentage);
            assert_eq!(value.value_routes.len(), 2);
            assert_eq!(value.value_routes[1].fee, Some(true));
        }
        Ok(())
    }

    #[test]
    fn encoder_refuses_invalid_input_and_output_sizes() {
        for percentage in [-1.0, 101.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let error = encode_show_value(percentage, "[]").unwrap_err();
            assert!(error.to_string().starts_with("ADR 0052 R-SHOW-1:"));
        }
        let oversized = " ".repeat(MAX_SHOW_VALUE_BYTES as usize + 1);
        let expanded = format!(
            r#"[{{"route_type":"{}"}}]"#,
            "x".repeat(MAX_SHOW_VALUE_BYTES as usize - 30)
        );
        assert!(expanded.len() as u64 <= MAX_SHOW_VALUE_BYTES);
        for routes in [
            "{",
            "{}",
            "null",
            "42",
            "[1]",
            r#"[{"split":"x"}]"#,
            oversized.as_str(),
            expanded.as_str(),
        ] {
            let error = encode_show_value(90.0, routes).unwrap_err();
            assert!(error.to_string().starts_with("ADR 0052 R-SHOW-1:"));
        }
    }

    #[test]
    fn path_uses_config_home_and_instance() {
        assert_eq!(
            show_value_path(Path::new("/config"), "show"),
            Path::new("/config/musicindex-live-publisher/show/show-value.json")
        );
    }

    #[test]
    fn no_show_or_no_usable_song_keeps_song_routes() {
        let song = vec![PaymentRoute {
            split: Some(50.0),
            ..Default::default()
        }];
        assert_eq!(apply_show_value(None, song.clone()), song);
        let unusable = vec![PaymentRoute::default(), PaymentRoute::default()];
        let show = ShowValue {
            remote_percentage: 90.0,
            value_routes: song,
        };
        assert_eq!(apply_show_value(Some(&show), unusable.clone()), unusable);
        assert!(apply_show_value(Some(&show), Vec::new()).is_empty());
    }
}

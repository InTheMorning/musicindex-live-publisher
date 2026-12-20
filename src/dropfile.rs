//! Now-playing drop-file parsing.

use anyhow::{Context, Result, anyhow};
use serde::{Deserialize, Serialize};

/// Supported now-playing drop-file schema version.
pub const SCHEMA_VERSION: &str = "musicindex.nowplaying/3";

/// A MusicIndex now-playing drop file.
///
/// Producers write this JSON shape into the watched drop directory. ADR 0014
/// of `musicindex-live-publisher` owns the meaning of presence, for version 3:
///
/// - Present, with routes in `value_routes`: a payable track plays.
/// - Present, with an empty `value_routes`: a track plays that is not
///   payable, for example a non-V4V track, or a V4V track with no readable
///   routes.
/// - Absent: no track plays.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DropFile {
    pub schema: String,
    pub target: String,
    pub artist: String,
    pub title: String,
    pub duration_secs: Option<f64>,
    pub image: Option<String>,
    pub feed_guid: Option<String>,
    pub track_guid: Option<String>,
    pub album: Option<String>,
    /// The index title of the feed of the track. An optional field of
    /// version 3: an older producer does not write it (ADR 0054).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feed_title: Option<String>,
    /// The medium group of the feed pair. An optional field of version 3:
    /// only `podcast` names a group, and no key is the group `music`
    /// (ADR 0055 R-DROP-5, musicindex ADR 0149 R-PODSEARCH-5 item 5).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    pub play_id: Option<String>,
    pub value_routes: Vec<PaymentRoute>,
    pub value_routes_source: Option<String>,
}

/// A payment route using the producer-facing MusicIndex field names.
///
/// The field names intentionally match `hitit::api::PaymentRoute` so producers
/// can serialize that type without a translation layer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PaymentRoute {
    pub recipient_name: Option<String>,
    pub route_type: Option<String>,
    pub split: Option<f64>,
    pub fee: Option<bool>,
    pub address: Option<String>,
    pub custom_key: Option<String>,
    pub custom_value: Option<String>,
}

/// Parses a now-playing drop file.
///
/// Unknown schema versions are ignored with `Ok(None)`, with a warning. This
/// covers version 2 (ADR 0014: no transition period is necessary). Valid
/// version 3 files are returned as `Ok(Some(_))`. Version 1 files are
/// ignored with `Ok(None)` and a warning too.
///
/// # Errors
///
/// Returns an error when the bytes are not valid JSON, the `schema` field is
/// missing or not a string, or a version 3 file does not match the contract.
pub fn parse(bytes: &[u8]) -> Result<Option<DropFile>> {
    let value: serde_json::Value =
        serde_json::from_slice(bytes).context("failed to parse drop file JSON")?;

    let schema = value
        .get("schema")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| anyhow!("drop file is missing a string schema field"))?;

    if schema == "musicindex.nowplaying/1" {
        tracing::warn!("ignoring now-playing drop-file schema version 1");
        return Ok(None);
    }

    if schema != SCHEMA_VERSION {
        // The watcher replaces the block of this path with the dead block
        // (ADR 0029 §Publisher Behavior), so the text does not say "ignoring".
        tracing::warn!(
            schema,
            "unknown now-playing drop-file schema; the publisher does not use this file"
        );
        return Ok(None);
    }

    serde_json::from_value(value)
        .map(Some)
        .context("drop file does not match musicindex.nowplaying/3")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid_dropfile_json() -> &'static str {
        r#"{
          "schema": "musicindex.nowplaying/3",
          "target": "default",
          "artist": "Alice",
          "title": "Some Track",
          "duration_secs": 187.326,
          "image": "https://example.com/art.png",
          "feed_guid": "1c7a-feed",
          "track_guid": "9f3e-track",
          "album": "Test Album",
          "play_id": "42",
          "value_routes": [
            {
              "recipient_name": "Alice",
              "route_type": "node",
              "address": "03ab",
              "split": 90.0,
              "fee": false,
              "custom_key": null,
              "custom_value": null
            }
          ],
          "value_routes_source": "musicindex-api"
        }"#
    }

    #[test]
    fn dropfile_well_formed_file_round_trips_unchanged() -> Result<()> {
        let original: serde_json::Value = serde_json::from_str(valid_dropfile_json())?;
        let parsed = parse(valid_dropfile_json().as_bytes())?
            .ok_or_else(|| anyhow!("expected known schema to parse"))?;
        let serialized = serde_json::to_value(parsed)?;

        assert_eq!(serialized, original);
        Ok(())
    }

    #[test]
    fn dropfile_version_3_reads_the_optional_group() -> Result<()> {
        // musicindex ADR 0149 R-PODSEARCH-5 item 5: an optional field of
        // version 3. The serialized file has the key only when the producer
        // wrote it.
        let input = valid_dropfile_json().replace(
            r#""album": "Test Album","#,
            r#""album": "Test Album", "group": "podcast","#,
        );
        let parsed =
            parse(input.as_bytes())?.ok_or_else(|| anyhow!("expected known schema to parse"))?;
        assert_eq!(parsed.group.as_deref(), Some("podcast"));
        assert_eq!(
            serde_json::to_value(parsed)?,
            serde_json::from_str::<serde_json::Value>(&input)?
        );
        Ok(())
    }

    #[test]
    fn dropfile_version_3_reads_the_optional_feed_title() -> Result<()> {
        // ADR 0054: an optional field of version 3. The serialized file has
        // the key only when the producer wrote it.
        let input = valid_dropfile_json().replace(
            r#""album": "Test Album","#,
            r#""album": "Test Album", "feed_title": "Cast a Shadow","#,
        );
        let parsed =
            parse(input.as_bytes())?.ok_or_else(|| anyhow!("expected known schema to parse"))?;
        assert_eq!(parsed.feed_title.as_deref(), Some("Cast a Shadow"));
        assert_eq!(parsed.album.as_deref(), Some("Test Album"));
        assert_eq!(
            serde_json::to_value(parsed)?,
            serde_json::from_str::<serde_json::Value>(&input)?
        );
        Ok(())
    }

    #[test]
    fn dropfile_unknown_schema_returns_none() -> Result<()> {
        let input =
            valid_dropfile_json().replace("musicindex.nowplaying/3", "musicindex.nowplaying/4");

        assert_eq!(parse(input.as_bytes())?, None);
        Ok(())
    }

    #[test]
    fn dropfile_version_1_returns_none() -> Result<()> {
        let input =
            valid_dropfile_json().replace("musicindex.nowplaying/3", "musicindex.nowplaying/1");

        assert_eq!(parse(input.as_bytes())?, None);
        Ok(())
    }

    #[test]
    fn dropfile_version_2_returns_none() -> Result<()> {
        // ADR 0014: version 3 replaces version 2 at once. No transition
        // period is necessary, because no one runs the chain in production.
        let input =
            valid_dropfile_json().replace("musicindex.nowplaying/3", "musicindex.nowplaying/2");

        assert_eq!(parse(input.as_bytes())?, None);
        Ok(())
    }

    #[test]
    fn dropfile_malformed_json_returns_error() {
        let err = parse(br#"{"schema": "musicindex.nowplaying/1", "target": "#);

        assert!(err.is_err());
    }

    #[test]
    fn dropfile_missing_optional_fields_parse() -> Result<()> {
        let input = r#"{
          "schema": "musicindex.nowplaying/3",
          "target": "default",
          "artist": "Alice",
          "title": "Some Track",
          "value_routes": [],
          "value_routes_source": null
        }"#;

        let parsed =
            parse(input.as_bytes())?.ok_or_else(|| anyhow!("expected known schema to parse"))?;

        assert_eq!(parsed.duration_secs, None);
        assert_eq!(parsed.image, None);
        assert_eq!(parsed.feed_guid, None);
        assert_eq!(parsed.track_guid, None);
        assert_eq!(parsed.album, None);
        // ADR 0054: a version 3 file of an older producer has no feed title.
        assert_eq!(parsed.feed_title, None);
        // musicindex ADR 0149 R-PODSEARCH-5 item 5: an older file has no
        // group, and it reads as the group `music`.
        assert_eq!(parsed.group, None);
        assert_eq!(parsed.play_id, None);
        assert!(parsed.value_routes.is_empty());
        Ok(())
    }

    #[test]
    fn dropfile_empty_value_routes_array_parse() -> Result<()> {
        let input = valid_dropfile_json().replace(
            r#"[
            {
              "recipient_name": "Alice",
              "route_type": "node",
              "address": "03ab",
              "split": 90.0,
              "fee": false,
              "custom_key": null,
              "custom_value": null
            }
          ]"#,
            "[]",
        );

        let parsed =
            parse(input.as_bytes())?.ok_or_else(|| anyhow!("expected known schema to parse"))?;

        assert!(parsed.value_routes.is_empty());
        assert_eq!(parsed.album, Some("Test Album".to_string()));
        assert_eq!(parsed.play_id, Some("42".to_string()));
        Ok(())
    }

    #[test]
    fn dropfile_non_payable_shape_parses_with_no_image_or_guid() -> Result<()> {
        // ADR 0014: a present file with an empty `value_routes` is a track
        // that plays and is not payable. It never has an image or a guid.
        let input = r#"{
          "schema": "musicindex.nowplaying/3",
          "target": "default",
          "artist": "Alice",
          "title": "Some Track",
          "duration_secs": 187.326,
          "image": null,
          "feed_guid": null,
          "track_guid": null,
          "album": "Test Album",
          "play_id": "42",
          "value_routes": [],
          "value_routes_source": null
        }"#;

        let parsed =
            parse(input.as_bytes())?.ok_or_else(|| anyhow!("expected known schema to parse"))?;

        assert_eq!(parsed.artist, "Alice");
        assert_eq!(parsed.title, "Some Track");
        assert_eq!(parsed.duration_secs, Some(187.326));
        assert_eq!(parsed.album, Some("Test Album".to_string()));
        assert_eq!(parsed.play_id, Some("42".to_string()));
        assert_eq!(parsed.image, None);
        assert_eq!(parsed.feed_guid, None);
        assert_eq!(parsed.track_guid, None);
        assert!(parsed.value_routes.is_empty());
        assert_eq!(parsed.value_routes_source, None);
        Ok(())
    }
}

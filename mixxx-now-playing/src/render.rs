use anyhow::Result;

use crate::musicindex::ValueRoutesSource;
use crate::tags::{TagText, TrackTags};
use now_playing_drop::show_value::{ShowValue, apply_show_value};
use now_playing_drop::{PaymentRoute, Version3DropFile};

#[derive(Debug, Clone, Copy)]
pub struct TrackDisplay<'a> {
    pub artist: &'a str,
    pub title: &'a str,
    pub album: Option<&'a str>,
    /// The index title of the feed of the track (ADR 0054).
    pub feed_title: Option<&'a str>,
    pub play_id: Option<i64>,
    pub tags: &'a TrackTags,
}

pub fn render_metadata_text(display: TrackDisplay<'_>) -> String {
    render_metadata_text_with_routes(display, ValueRoutesSource::EmbeddedId3)
}

pub fn render_metadata_text_with_routes(
    display: TrackDisplay<'_>,
    value_routes_source: ValueRoutesSource,
) -> String {
    let mut output = String::new();
    output.push_str(display.artist);
    output.push_str(" - ");
    output.push_str(display.title);
    output.push_str("\n\n");

    if !display.tags.musicindex.is_empty() {
        output.push_str("[MusicIndex]\n");
        render_items(
            &mut output,
            &display.tags.musicindex,
            Some(value_routes_source),
        );
        output.push('\n');
    }

    if !display.tags.tags.is_empty() {
        output.push_str("[Tags]\n");
        render_items(&mut output, &display.tags.tags, None);
    }

    output
}

pub fn render_metadata_json(display: TrackDisplay<'_>) -> Result<String> {
    render_metadata_json_with_routes(display, "default", ValueRoutesSource::EmbeddedId3, None)
}

pub fn render_metadata_json_with_routes(
    display: TrackDisplay<'_>,
    target: &str,
    value_routes_source: ValueRoutesSource,
    show_value: Option<&ShowValue>,
) -> Result<String> {
    // ADR 0024 §Each Producer Examines The Two GUIDs: the drop file holds
    // routes only when the track has a feed GUID and a track GUID.
    let has_guid = |key| {
        display
            .tags
            .musicindex_value(key)
            .is_some_and(|guid| !guid.trim().is_empty())
    };
    let value_routes_json = (has_guid("Feed Guid") && has_guid("Track Guid"))
        .then(|| display.tags.musicindex_value("Value Routes"))
        .flatten();
    let (value_routes, routes_source) = match value_routes_json {
        Some(json) => match serde_json::from_str::<Vec<PaymentRoute>>(json) {
            Ok(routes) => (routes, Some(value_routes_source.as_str())),
            Err(error) => {
                let artist = display.artist;
                let title = display.title;
                tracing::warn!(artist, title, error = ?error.classify(), line = error.line(), column = error.column(), "invalid value routes");
                (Vec::new(), None)
            }
        },
        None => (Vec::new(), None),
    };

    Ok(serde_json::to_string_pretty(&Version3DropFile {
        schema: "musicindex.nowplaying/3",
        target,
        artist: display.artist,
        title: display.title,
        duration_secs: display.tags.duration.map(|duration| duration.as_secs_f64()),
        // An empty tag is not an artwork URL. The drop file then holds `null`.
        image: display
            .tags
            .musicindex_value("Image")
            .filter(|image| !image.is_empty()),
        feed_guid: display.tags.musicindex_value("Feed Guid"),
        track_guid: display.tags.musicindex_value("Track Guid"),
        album: display.album,
        feed_title: display.feed_title,
        // musicindex ADR 0149 Open Point 5: no source of the group, so the
        // file has no key and the pair is in the group `music`.
        group: None,
        play_id: display.play_id.map(|id| id.to_string()),
        value_routes: apply_show_value(show_value, value_routes),
        value_routes_source: routes_source,
    })?)
}

pub fn render_now_playing_line(artist: &str, title: &str, strip_hyphens: bool) -> String {
    let mut line = format!("{artist}|{title}");
    if strip_hyphens {
        line = line.replace('-', "");
    }
    line.replace('|', " - ")
}

fn render_items(
    output: &mut String,
    items: &[TagText],
    value_routes_source: Option<ValueRoutesSource>,
) {
    let width = items.iter().map(|item| item.key.len()).max().unwrap_or(0);
    for item in items {
        if let (Some(source), "Value Routes") = (value_routes_source, item.key.as_str()) {
            output.push_str(&format!(
                "{:<width$} = {}\n{}\n",
                item.key,
                source.as_str(),
                item.value
            ));
        } else {
            output.push_str(&format!("{:<width$} = {}\n", item.key, item.value));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tags::{TagText, TrackTags};

    #[test]
    fn render_metadata_text_includes_musicindex_then_tags() {
        let tags = TrackTags {
            musicindex: vec![
                TagText::new("Feed Guid", "feed-guid"),
                TagText::new(
                    "Value Routes",
                    r#"[{"recipient_name":"Alice","route_type":"node","split":90}]"#,
                ),
            ],
            tags: vec![TagText::new("TIT2", "Test Title")],
            duration: None,
        };

        let rendered = render_metadata_text(TrackDisplay {
            artist: "Artist",
            title: "Title",
            album: None,
            feed_title: None,
            play_id: None,
            tags: &tags,
        });

        assert_eq!(
            rendered,
            concat!(
                "Artist - Title\n\n",
                "[MusicIndex]\n",
                "Feed Guid    = feed-guid\n",
                "Value Routes = embedded-id3\n",
                r#"[{"recipient_name":"Alice","route_type":"node","split":90}]"#,
                "\n\n",
                "[Tags]\n",
                "TIT2 = Test Title\n",
            )
        );
    }

    #[test]
    fn render_metadata_text_omits_empty_sections() {
        let tags = TrackTags::default();

        let rendered = render_metadata_text(TrackDisplay {
            artist: "Artist",
            title: "Title",
            album: None,
            feed_title: None,
            play_id: None,
            tags: &tags,
        });

        assert_eq!(rendered, "Artist - Title\n\n");
    }

    #[test]
    fn render_metadata_text_can_mark_api_value_routes() {
        let tags = TrackTags {
            musicindex: vec![TagText::new("Value Routes", "[]")],
            tags: Vec::new(),
            duration: None,
        };

        let rendered = render_metadata_text_with_routes(
            TrackDisplay {
                artist: "Artist",
                title: "Title",
                album: None,
                feed_title: None,
                play_id: None,
                tags: &tags,
            },
            ValueRoutesSource::MusicIndexApi,
        );

        assert!(rendered.contains("Value Routes = musicindex-api\n[]\n"));
    }

    #[test]
    fn render_metadata_json_emits_drop_file_schema() -> Result<()> {
        let tags = TrackTags {
            musicindex: vec![
                TagText::new("Feed Guid", "feed-guid"),
                TagText::new("Track Guid", "track-guid"),
                TagText::new(
                    "Value Routes",
                    r#"[{"recipient_name":"Alice","route_type":"node","address":"03ab","split":90.0,"fee":false,"custom_key":null,"custom_value":null}]"#,
                ),
            ],
            tags: vec![TagText::new("TIT2", "Test Title")],
            duration: Some(std::time::Duration::from_millis(187_326)),
        };

        let rendered = render_metadata_json_with_routes(
            TrackDisplay {
                artist: "Artist",
                title: "Title",
                album: Some("Test Album"),
                feed_title: None,
                play_id: Some(42),
                tags: &tags,
            },
            "stream-a",
            ValueRoutesSource::MusicIndexApi,
            None,
        )?;
        let value: serde_json::Value = serde_json::from_str(&rendered)?;
        let object = value
            .as_object()
            .ok_or_else(|| anyhow::anyhow!("rendered JSON must be an object"))?;

        let mut keys = object.keys().map(String::as_str).collect::<Vec<_>>();
        keys.sort_unstable();
        assert_eq!(
            keys,
            vec![
                "album",
                "artist",
                "duration_secs",
                "feed_guid",
                "image",
                "play_id",
                "schema",
                "target",
                "title",
                "track_guid",
                "value_routes",
                "value_routes_source",
            ]
        );
        assert_eq!(value["schema"], "musicindex.nowplaying/3");
        assert_eq!(value["target"], "stream-a");
        assert_eq!(value["duration_secs"], 187.326);
        assert_eq!(value["image"], serde_json::Value::Null);
        assert_eq!(value["feed_guid"], "feed-guid");
        assert_eq!(value["track_guid"], "track-guid");
        assert_eq!(value["album"], "Test Album");
        assert_eq!(value["play_id"], "42");
        assert_eq!(value["value_routes"][0]["recipient_name"], "Alice");
        assert_eq!(value["value_routes_source"], "musicindex-api");
        Ok(())
    }

    #[test]
    fn render_metadata_json_uses_empty_routes_without_source_when_absent() -> Result<()> {
        let tags = TrackTags::default();

        let rendered = render_metadata_json(TrackDisplay {
            artist: "Artist",
            title: "Title",
            album: None,
            feed_title: None,
            play_id: None,
            tags: &tags,
        })?;
        let value: serde_json::Value = serde_json::from_str(&rendered)?;

        assert_eq!(value["target"], "default");
        assert_eq!(value["value_routes"], serde_json::json!([]));
        assert_eq!(value["value_routes_source"], serde_json::Value::Null);
        assert_eq!(value["schema"], "musicindex.nowplaying/3");
        Ok(())
    }

    #[test]
    fn render_metadata_json_drops_embedded_routes_with_one_guid() -> Result<()> {
        // ADR 0024: a track GUID alone can find the routes of a different track.
        for guid_key in ["Feed Guid", "Track Guid"] {
            let tags = TrackTags {
                musicindex: vec![
                    TagText::new(guid_key, "one-guid"),
                    TagText::new(
                        "Value Routes",
                        r#"[{"recipient_name":"Alice","route_type":"node","split":90}]"#,
                    ),
                ],
                tags: Vec::new(),
                duration: None,
            };

            let rendered = render_metadata_json(TrackDisplay {
                artist: "Artist",
                title: "Title",
                album: None,
                feed_title: None,
                play_id: None,
                tags: &tags,
            })?;
            let value: serde_json::Value = serde_json::from_str(&rendered)?;

            assert_eq!(value["value_routes"], serde_json::json!([]), "{guid_key}");
            assert_eq!(value["value_routes_source"], serde_json::Value::Null);
        }
        Ok(())
    }

    #[test]
    fn show_value_merges_only_payable_song_routes() -> Result<()> {
        let show = ShowValue {
            remote_percentage: 90.0,
            value_routes: serde_json::from_str(
                r#"[{"recipient_name":"Alice","split":95},{"split":5,"fee":true}]"#,
            )?,
        };
        let mut tags = TrackTags {
            musicindex: vec![
                TagText::new("Feed Guid", "feed"),
                TagText::new("Track Guid", "track"),
                TagText::new("Value Routes", r#"[{"split":50},{"split":50}]"#),
            ],
            ..Default::default()
        };
        let render = |tags: &TrackTags, show| {
            render_metadata_json_with_routes(
                TrackDisplay {
                    artist: "Artist",
                    title: "Title",
                    album: None,
                    feed_title: None,
                    play_id: Some(42),
                    tags,
                },
                "default",
                ValueRoutesSource::EmbeddedId3,
                show,
            )
        };
        let value: serde_json::Value = serde_json::from_str(&render(&tags, Some(&show))?)?;
        assert_eq!(
            value["value_routes"]
                .as_array()
                .unwrap()
                .iter()
                .map(|route| route["split"].as_f64().unwrap())
                .collect::<Vec<_>>(),
            vec![42.75, 42.75, 9.5, 5.0],
        );
        assert_eq!(value["value_routes_source"], "embedded-id3");
        let plain: serde_json::Value = serde_json::from_str(&render(&tags, None)?)?;
        assert_eq!(plain["value_routes"][0]["split"], 50.0);
        assert_eq!(plain["value_routes"].as_array().unwrap().len(), 2);
        tags.musicindex.retain(|tag| tag.key != "Track Guid");
        let value: serde_json::Value = serde_json::from_str(&render(&tags, Some(&show))?)?;
        assert_eq!(value["value_routes"], serde_json::json!([]));
        assert!(value["value_routes_source"].is_null());
        Ok(())
    }

    #[test]
    fn render_now_playing_line_preserves_shell_quirk() {
        assert_eq!(
            render_now_playing_line("Test-Artist", "Test-Title", true),
            "TestArtist - TestTitle"
        );
        assert_eq!(
            render_now_playing_line("Test-Artist", "Test-Title", false),
            "Test-Artist - Test-Title"
        );
    }
}

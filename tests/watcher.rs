use std::fs;
use std::path::Path;
use std::time::Duration;

use anyhow::{Result, anyhow};
use musicindex_live_publisher::{
    DropEvent, DropEventKind, DropWatcher, ProducerState, WatchTarget, is_final_drop_file,
};
use serde_json::{Value, json};
use tempfile::TempDir;

fn target() -> WatchTarget {
    WatchTarget {
        name: "default".to_owned(),
        event_guid: "event-guid".to_owned(),
        dead_block: musicindex_live_publisher::DeadBlockSettings::default(),
    }
}

fn dropfile(title: &str) -> String {
    json!({
        "schema": "musicindex.nowplaying/3",
        "target": "default",
        "artist": "Alice",
        "title": title,
        "duration_secs": 187.326,
        "image": "https://example.com/art.png",
        "feed_guid": "feed-guid",
        "track_guid": "track-guid",
        "album": null,
        "play_id": null,
        "value_routes": [{
            "recipient_name": "Alice",
            "route_type": "node",
            "address": "03alice",
            "split": 90.0,
            "fee": false,
            "custom_key": null,
            "custom_value": null
        }],
        "value_routes_source": "musicindex-api"
    })
    .to_string()
}

fn dropfile_with_routes(title: &str, routes: Value) -> String {
    let mut value: Value = serde_json::from_str(&dropfile(title)).expect("valid dropfile json");
    value["value_routes"] = routes;
    value.to_string()
}

fn write(path: &Path, content: impl AsRef<[u8]>) -> Result<()> {
    fs::write(path, content).map_err(Into::into)
}

fn upsert(path: &Path) -> DropEvent {
    DropEvent {
        kind: DropEventKind::Upsert,
        path: path.to_path_buf(),
    }
}

fn remove(path: &Path) -> DropEvent {
    DropEvent {
        kind: DropEventKind::Remove,
        path: path.to_path_buf(),
    }
}

fn one_payload(payloads: Vec<musicindex_live_publisher::LiveValuePayload>) -> Result<Value> {
    let payload = payloads
        .into_iter()
        .next()
        .ok_or_else(|| anyhow!("expected one payload"))?;
    Ok(serde_json::to_value(payload)?)
}

#[test]
fn watcher_create_modify_remove_emits_track_then_dead_block() -> Result<()> {
    let temp = TempDir::new()?;
    let path = temp.path().join("nowplaying.json");
    let mut watcher = DropWatcher::new(target());
    write(&path, dropfile("First Track"))?;
    let first = one_payload(watcher.process_event(upsert(&path))?)?;
    let first_block = first["blockGuid"]
        .as_str()
        .ok_or_else(|| anyhow!("blockGuid should be string"))?
        .to_owned();
    assert_eq!(first["title"], "Alice - First Track");
    assert_eq!(first["value"]["destinations"][0]["split"], "90");

    write(&path, dropfile("Edited Track"))?;
    let second = one_payload(watcher.process_event(upsert(&path))?)?;
    assert_eq!(second["title"], "Alice - Edited Track");
    assert_eq!(second["blockGuid"], first_block);

    fs::remove_file(&path)?;
    let dead_block = one_payload(watcher.process_event(remove(&path))?)?;
    assert_eq!(dead_block["title"], "No V4V track playing");
    assert_eq!(dead_block["eventGuid"], "event-guid");
    assert_eq!(dead_block["value"]["destinations"][0]["split"], "100");
    assert!(dead_block.get("feedGuid").is_none());
    assert!(dead_block.get("itemGuid").is_none());
    assert_ne!(dead_block["blockGuid"], first_block);

    write(&path, dropfile("New Track"))?;
    let third = one_payload(watcher.process_event(upsert(&path))?)?;
    assert_eq!(third["title"], "Alice - New Track");
    assert_ne!(third["blockGuid"], first_block);
    Ok(())
}

#[test]
fn watcher_two_dead_blocks_have_different_block_guids() -> Result<()> {
    let temp = TempDir::new()?;
    let path_a = temp.path().join("a.json");
    let path_b = temp.path().join("b.json");
    let mut watcher = DropWatcher::new(target());

    write(&path_a, dropfile("Track A"))?;
    watcher.process_event(upsert(&path_a))?;
    write(&path_b, dropfile("Track B"))?;
    watcher.process_event(upsert(&path_b))?;

    let dead_a = one_payload(watcher.process_event(remove(&path_a))?)?;
    let dead_b = one_payload(watcher.process_event(remove(&path_b))?)?;

    assert_eq!(dead_a["title"], "No V4V track playing");
    assert_eq!(dead_b["title"], "No V4V track playing");
    assert_ne!(dead_a["blockGuid"], dead_b["blockGuid"]);
    Ok(())
}

#[cfg(unix)]
#[test]
fn watcher_wrong_owner_replacement_publishes_target_dead_block() -> Result<()> {
    use std::os::unix::fs::MetadataExt;

    let temp = TempDir::new()?;
    let path = temp.path().join("nowplaying.json");
    let mut watch_target = target();
    watch_target.dead_block.title = "Station break".to_owned();
    watch_target.dead_block.image = Some("https://example.com/station.png".to_owned());
    let mut watcher = DropWatcher::new(watch_target.clone());
    write(&path, dropfile("First Track"))?;
    let owner = fs::metadata(&path)?.uid();
    watcher.set_expected_owner(Some(owner));
    let track = one_payload(watcher.process_event(upsert(&path))?)?;
    assert_eq!(track["title"], "Alice - First Track");

    watcher.set_expected_owner(Some(owner + 1));
    write(&path, dropfile("Replacement Track"))?;
    let dead = one_payload(watcher.process_event(upsert(&path))?)?;

    assert_eq!(dead["eventGuid"], watch_target.event_guid);
    assert_eq!(dead["title"], watch_target.dead_block.title);
    assert_eq!(dead["image"], "https://example.com/station.png");
    assert_eq!(
        dead["value"]["destinations"][0]["address"],
        "no-v4v-track@example.invalid"
    );
    assert_eq!(dead["value"]["destinations"][0]["split"], "100");
    assert!(dead.get("feedGuid").is_none());
    assert!(dead.get("itemGuid").is_none());
    assert_ne!(dead["blockGuid"], track["blockGuid"]);

    watcher.set_expected_owner(Some(owner));
    let restored = one_payload(watcher.process_event(upsert(&path))?)?;
    assert_eq!(restored["title"], "Alice - Replacement Track");
    assert_ne!(restored["blockGuid"], track["blockGuid"]);
    Ok(())
}

#[cfg(unix)]
#[test]
fn watcher_expected_owner_publishes_track_at_startup_and_on_event() -> Result<()> {
    use std::os::unix::fs::MetadataExt;

    let temp = TempDir::new()?;
    let path = temp.path().join("nowplaying.json");
    write(&path, dropfile("First Track"))?;
    let mut watcher = DropWatcher::new(target());
    watcher.set_expected_owner(Some(fs::metadata(&path)?.uid()));

    let startup = one_payload(watcher.startup_payloads(temp.path(), ProducerState::Running)?)?;
    assert_eq!(startup["title"], "Alice - First Track");
    write(&path, dropfile("Edited Track"))?;
    let updated = one_payload(watcher.process_event(upsert(&path))?)?;
    assert_eq!(updated["title"], "Alice - Edited Track");
    assert_eq!(updated["value"]["destinations"][0]["address"], "03alice");
    Ok(())
}

#[cfg(unix)]
#[test]
fn watcher_wrong_owner_at_startup_publishes_dead_block() -> Result<()> {
    use std::os::unix::fs::MetadataExt;

    let temp = TempDir::new()?;
    let path = temp.path().join("nowplaying.json");
    write(&path, dropfile("Untrusted Track"))?;
    let mut watcher = DropWatcher::new(target());
    watcher.set_expected_owner(Some(fs::metadata(&path)?.uid() + 1));

    let startup = one_payload(watcher.startup_payloads(temp.path(), ProducerState::Running)?)?;
    assert_eq!(startup["title"], "No V4V track playing");
    assert_eq!(
        startup["value"]["destinations"][0]["address"],
        "no-v4v-track@example.invalid"
    );
    Ok(())
}

#[test]
fn watcher_empty_value_routes_publishes_dead_block() -> Result<()> {
    let temp = TempDir::new()?;
    let path = temp.path().join("nowplaying.json");
    let mut watcher = DropWatcher::new(target());

    write(&path, dropfile_with_routes("Silence", json!([])))?;
    let payload = one_payload(watcher.process_event(upsert(&path))?)?;

    assert_eq!(payload["title"], "No V4V track playing");
    assert_eq!(
        payload["value"]["destinations"].as_array().map(Vec::len),
        Some(1)
    );
    assert_eq!(
        payload["value"]["destinations"][0]["address"],
        "no-v4v-track@example.invalid"
    );
    assert!(payload.get("feedGuid").is_none());
    assert!(payload.get("itemGuid").is_none());
    Ok(())
}

#[test]
fn watcher_routes_without_both_nonempty_guids_publish_dead_block() -> Result<()> {
    for (field, value) in [
        ("feed_guid", Value::Null),
        ("track_guid", Value::Null),
        ("feed_guid", json!("")),
        ("track_guid", json!("")),
    ] {
        let temp = TempDir::new()?;
        let path = temp.path().join("default.json");
        let mut watcher = DropWatcher::new(target());
        let mut dropfile: Value = serde_json::from_str(&dropfile("Track with incomplete GUIDs"))?;
        dropfile[field] = value;

        write(&path, dropfile.to_string())?;
        let payload = one_payload(watcher.process_event(upsert(&path))?)?;

        assert_eq!(payload["title"], "No V4V track playing", "field: {field}");
        assert_eq!(
            payload["value"]["destinations"][0]["address"], "no-v4v-track@example.invalid",
            "field: {field}"
        );
    }
    Ok(())
}

#[test]
fn watcher_routes_with_both_guids_publish_routes() -> Result<()> {
    let temp = TempDir::new()?;
    let path = temp.path().join("default.json");
    let mut watcher = DropWatcher::new(target());

    write(&path, dropfile("Track with both GUIDs"))?;
    let payload = one_payload(watcher.process_event(upsert(&path))?)?;

    assert_eq!(payload["title"], "Alice - Track with both GUIDs");
    assert_eq!(payload["value"]["destinations"][0]["address"], "03alice");
    Ok(())
}

#[test]
fn watcher_malformed_file_is_skipped_without_dead_block() -> Result<()> {
    let temp = TempDir::new()?;
    let path = temp.path().join("nowplaying.json");
    let mut watcher = DropWatcher::new(target());

    write(&path, br#"{"schema":"musicindex.nowplaying/1","target":"#)?;
    let payloads = watcher.process_event(upsert(&path))?;

    assert!(payloads.is_empty());
    Ok(())
}

#[test]
fn watcher_an_unusable_replacement_file_publishes_the_dead_block() -> Result<()> {
    // ADR 0029 §Publisher Behavior, revision of 2026-11-29: the block of the
    // last file must not stay payable.
    let unusable = [
        br#"{"schema":"musicindex.nowplaying/3","target":"#.to_vec(),
        dropfile("Future Track")
            .replace("musicindex.nowplaying/3", "musicindex.nowplaying/4")
            .into_bytes(),
        dropfile("Other Target")
            .replace("\"target\":\"default\"", "\"target\":\"nobody\"")
            .into_bytes(),
    ];
    for bad in unusable {
        let temp = TempDir::new()?;
        let path = temp.path().join("nowplaying.json");
        let mut watcher = DropWatcher::new(target());

        write(&path, dropfile("Paid Track"))?;
        let track = one_payload(watcher.process_event(upsert(&path))?)?;
        assert_eq!(track["title"], "Alice - Paid Track");

        write(&path, &bad)?;
        let dead = one_payload(watcher.process_event(upsert(&path))?).map_err(|_| {
            anyhow!(
                "ADR 0029 §Publisher Behavior: a drop file that the publisher cannot use \
                         must publish the dead block, not keep the last track block. File: {}",
                String::from_utf8_lossy(&bad)
            )
        })?;
        assert_eq!(dead["title"], "No V4V track playing");
        assert_eq!(dead["value"]["destinations"][0]["split"], "100");
        assert_ne!(dead["blockGuid"], track["blockGuid"]);

        write(&path, dropfile("Paid Track"))?;
        let again = one_payload(watcher.process_event(upsert(&path))?)?;
        assert_eq!(again["title"], "Alice - Paid Track");
        assert_ne!(again["blockGuid"], track["blockGuid"]);
    }
    Ok(())
}

#[test]
fn watcher_unknown_schema_is_skipped_without_dead_block() -> Result<()> {
    let temp = TempDir::new()?;
    let path = temp.path().join("nowplaying.json");
    let mut watcher = DropWatcher::new(target());

    write(
        &path,
        dropfile("Future Track").replace("musicindex.nowplaying/3", "musicindex.nowplaying/4"),
    )?;
    let payloads = watcher.process_event(upsert(&path))?;

    assert!(payloads.is_empty());
    Ok(())
}

#[test]
fn watcher_ignores_temp_file_and_rename_to_final_is_one_payload() -> Result<()> {
    let temp = TempDir::new()?;
    let temp_path = temp.path().join(".nowplaying.json.123.tmp");
    let final_path = temp.path().join("nowplaying.json");
    let mut watcher = DropWatcher::new(target());

    write(&temp_path, dropfile("Renamed Track"))?;
    assert!(watcher.process_event(upsert(&temp_path))?.is_empty());

    fs::rename(&temp_path, &final_path)?;
    let payload = one_payload(watcher.process_event(upsert(&final_path))?)?;
    assert_eq!(payload["title"], "Alice - Renamed Track");
    Ok(())
}

#[test]
fn watcher_startup_running_with_existing_file_publishes_track() -> Result<()> {
    let temp = TempDir::new()?;
    let path = temp.path().join("nowplaying.json");
    let mut watcher = DropWatcher::new(target());

    write(&path, dropfile("Already Playing"))?;
    let payload = one_payload(watcher.startup_payloads(temp.path(), ProducerState::Running)?)?;

    assert_eq!(payload["title"], "Alice - Already Playing");
    Ok(())
}

#[test]
fn watcher_startup_running_with_empty_directory_publishes_dead_block() -> Result<()> {
    let temp = TempDir::new()?;
    let mut watcher = DropWatcher::new(target());

    let payload = one_payload(watcher.startup_payloads(temp.path(), ProducerState::Running)?)?;

    assert_eq!(payload["title"], "No V4V track playing");
    assert_eq!(
        payload["value"]["destinations"][0]["name"],
        "No V4V payment route"
    );
    Ok(())
}

#[test]
fn watcher_startup_missing_with_file_present_publishes_dead_block() -> Result<()> {
    let temp = TempDir::new()?;
    let path = temp.path().join("nowplaying.json");
    let mut watcher = DropWatcher::new(target());

    write(&path, dropfile("Left Behind"))?;
    let payload = one_payload(watcher.startup_payloads(temp.path(), ProducerState::Missing)?)?;

    assert_eq!(payload["title"], "No V4V track playing");
    Ok(())
}

#[test]
fn watcher_startup_fills_a_target_with_no_file_with_the_dead_block() -> Result<()> {
    let temp = TempDir::new()?;
    let present_path = temp.path().join("default.json");
    let other = WatchTarget {
        name: "other".to_owned(),
        event_guid: "event-guid-other".to_owned(),
        dead_block: musicindex_live_publisher::DeadBlockSettings {
            title: "HeyCitizen Test Stream".to_owned(),
            image: None,
        },
    };
    let mut watcher = DropWatcher::new_targets(vec![target(), other.clone()]);

    write(&present_path, dropfile("Only Default Plays"))?;
    let mut payloads = watcher.startup_payloads(temp.path(), ProducerState::Running)?;
    payloads.sort_by(|a, b| a.event_guid.cmp(&b.event_guid));

    assert_eq!(payloads.len(), 2);
    let default_payload = payloads
        .iter()
        .find(|payload| payload.event_guid == "event-guid")
        .ok_or_else(|| anyhow!("expected a payload for the default target"))?;
    let other_payload = payloads
        .iter()
        .find(|payload| payload.event_guid == other.event_guid)
        .ok_or_else(|| anyhow!("expected a payload for the other target"))?;
    assert_eq!(default_payload.title, "Alice - Only Default Plays");
    assert_eq!(other_payload.title, "HeyCitizen Test Stream");
    Ok(())
}

#[test]
fn watcher_scan_track_payloads_gives_no_dead_block_for_an_empty_directory() -> Result<()> {
    let temp = TempDir::new()?;
    let mut watcher = DropWatcher::new(target());

    let payloads = watcher.scan_track_payloads(temp.path())?;

    assert!(payloads.is_empty());
    Ok(())
}

#[test]
fn watcher_scan_track_payloads_gives_the_track_for_a_present_file() -> Result<()> {
    let temp = TempDir::new()?;
    let path = temp.path().join("nowplaying.json");
    let mut watcher = DropWatcher::new(target());

    write(&path, dropfile("Rescanned Track"))?;
    let payload = one_payload(watcher.scan_track_payloads(temp.path())?)?;

    assert_eq!(payload["title"], "Alice - Rescanned Track");
    Ok(())
}

#[test]
fn watcher_producer_missing_payloads_gives_one_dead_block_for_each_target() -> Result<()> {
    let other = WatchTarget {
        name: "other".to_owned(),
        event_guid: "event-guid-other".to_owned(),
        dead_block: musicindex_live_publisher::DeadBlockSettings {
            title: "HeyCitizen Test Stream".to_owned(),
            image: Some("https://example.com/station.png".to_owned()),
        },
    };
    let mut watcher = DropWatcher::new_targets(vec![target(), other.clone()]);

    let mut payloads = watcher.producer_missing_payloads();
    payloads.sort_by(|a, b| a.event_guid.cmp(&b.event_guid));

    // Each target has the dead block title and image of its own settings
    // (ADR 0029).
    assert_eq!(payloads.len(), 2);
    assert_eq!(payloads[0].title, "No V4V track playing");
    assert_eq!(payloads[0].image, None);
    assert_eq!(payloads[1].title, "HeyCitizen Test Stream");
    assert_eq!(
        payloads[1].image.as_deref(),
        Some("https://example.com/station.png")
    );
    assert_eq!(payloads[0].value, payloads[1].value);
    assert_eq!(payloads[0].event_guid, "event-guid");
    assert_eq!(payloads[1].event_guid, other.event_guid);
    Ok(())
}

#[test]
fn watcher_producer_missing_payloads_clears_block_state_for_a_reused_path() -> Result<()> {
    let temp = TempDir::new()?;
    let path = temp.path().join("nowplaying.json");
    let mut watcher = DropWatcher::new(target());

    write(&path, dropfile("Before Producer Left"))?;
    let before = one_payload(watcher.process_event(upsert(&path))?)?;
    let before_block = before["blockGuid"]
        .as_str()
        .ok_or_else(|| anyhow!("blockGuid should be a string"))?
        .to_owned();

    watcher.producer_missing_payloads();

    write(&path, dropfile("Before Producer Left"))?;
    let after = one_payload(watcher.process_event(upsert(&path))?)?;

    assert_ne!(after["blockGuid"], before_block);
    Ok(())
}

#[test]
fn watcher_reads_each_track_change_within_ten_milliseconds() -> Result<()> {
    let temp = TempDir::new()?;
    let path = temp.path().join("nowplaying.json");
    let mut watcher = DropWatcher::new(target());

    write(&path, dropfile_with_guid("Track A", "track-a"))?;
    let track_a = one_payload(watcher.process_event(upsert(&path))?)?;
    std::thread::sleep(Duration::from_millis(10));
    write(&path, dropfile_with_guid("Track B", "track-b"))?;
    let track_b = one_payload(watcher.process_event(upsert(&path))?)?;

    assert_eq!(
        track_b["title"], "Alice - Track B",
        "ADR 0029 §Publisher Behavior"
    );
    assert_ne!(
        track_b["blockGuid"], track_a["blockGuid"],
        "ADR 0029 §Publisher Behavior"
    );
    Ok(())
}

#[test]
fn watcher_reads_track_after_unusable_file_within_ten_milliseconds() -> Result<()> {
    let temp = TempDir::new()?;
    let path = temp.path().join("nowplaying.json");
    let mut watcher = DropWatcher::new(target());

    write(&path, dropfile("Track A"))?;
    let track_a = one_payload(watcher.process_event(upsert(&path))?)?;
    std::thread::sleep(Duration::from_millis(10));
    write(&path, br#"{"schema":"musicindex.nowplaying/99"}"#)?;
    let dead = one_payload(watcher.process_event(upsert(&path))?)?;
    std::thread::sleep(Duration::from_millis(10));
    write(&path, dropfile("Track A"))?;
    let track_again = one_payload(watcher.process_event(upsert(&path))?)?;

    assert_eq!(
        dead["title"], "No V4V track playing",
        "ADR 0029 §Publisher Behavior"
    );
    assert_eq!(
        track_again["title"], "Alice - Track A",
        "ADR 0029 §Publisher Behavior"
    );
    assert_ne!(
        track_again["blockGuid"], track_a["blockGuid"],
        "ADR 0029 §Publisher Behavior"
    );
    Ok(())
}

#[test]
fn watcher_ignores_duplicate_reads_of_unchanged_content() -> Result<()> {
    let temp = TempDir::new()?;
    let path = temp.path().join("nowplaying.json");
    let mut watcher = DropWatcher::new(target());

    write(&path, dropfile("Track A"))?;
    let first = watcher.process_event(upsert(&path))?;
    let duplicate_one = watcher.process_event(upsert(&path))?;
    let duplicate_two = watcher.process_event(upsert(&path))?;

    assert_eq!(first.len(), 1, "ADR 0029 §Publisher Behavior");
    assert!(duplicate_one.is_empty(), "ADR 0029 §Publisher Behavior");
    assert!(duplicate_two.is_empty(), "ADR 0029 §Publisher Behavior");
    Ok(())
}

#[test]
fn watcher_publishes_only_one_dead_block_for_repeated_remove() -> Result<()> {
    let temp = TempDir::new()?;
    let path = temp.path().join("nowplaying.json");
    let mut watcher = DropWatcher::new(target());

    write(&path, dropfile("Track A"))?;
    watcher.process_event(upsert(&path))?;
    fs::remove_file(&path)?;
    let dead = watcher.process_event(remove(&path))?;
    let duplicate_remove = watcher.process_event(remove(&path))?;

    assert_eq!(dead.len(), 1, "ADR 0029 §Publisher Behavior");
    assert_eq!(
        dead[0].title, "No V4V track playing",
        "ADR 0029 §Publisher Behavior"
    );
    assert!(duplicate_remove.is_empty(), "ADR 0029 §Publisher Behavior");
    Ok(())
}

#[test]
fn watcher_final_drop_file_rule_accepts_only_visible_json_files() {
    assert!(is_final_drop_file(Path::new("nowplaying.json")));
    assert!(!is_final_drop_file(Path::new(".nowplaying.json.123.tmp")));
    assert!(!is_final_drop_file(Path::new("nowplaying.tmp")));
}

fn dropfile_with_guid(title: &str, track_guid: &str) -> String {
    let mut value: Value = serde_json::from_str(&dropfile(title)).expect("valid dropfile json");
    value["track_guid"] = json!(track_guid);
    value.to_string()
}

fn dropfile_with_api_routes(title: &str, track_guid: &str) -> String {
    let mut value: Value =
        serde_json::from_str(&dropfile_with_guid(title, track_guid)).expect("valid dropfile json");
    value["value_routes"] = json!([{
        "recipient_name": "Alice",
        "route_type": "node",
        "address": "03alice-from-api",
        "split": 95.0,
        "fee": false,
        "custom_key": null,
        "custom_value": null
    }]);
    value["value_routes_source"] = json!("musicindex-api");
    value.to_string()
}

fn dropfile_with_routes_source(title: &str, track_guid: &str, source: &str) -> String {
    let mut value = serde_json::from_str::<Value>(&dropfile_with_guid(title, track_guid))
        .expect("valid dropfile json");
    value["value_routes_source"] = json!(source);
    value.to_string()
}

#[test]
fn watcher_next_track_at_same_path_gets_a_new_block_guid() -> Result<()> {
    let temp = TempDir::new()?;
    let path = temp.path().join("default.json");
    let mut watcher = DropWatcher::new(target());

    write(&path, dropfile_with_guid("Track One", "guid-one"))?;
    let first = watcher.process_event(upsert(&path))?;

    write(&path, dropfile_with_guid("Track Two", "guid-two"))?;
    let second = watcher.process_event(upsert(&path))?;

    assert_eq!(first[0].title, "Alice - Track One");
    assert_eq!(second[0].title, "Alice - Track Two");
    assert_ne!(first[0].block_guid, second[0].block_guid);
    assert_eq!(first[0].event_guid, second[0].event_guid);
    Ok(())
}

#[test]
fn watcher_same_track_rewritten_keeps_its_block_guid() -> Result<()> {
    let temp = TempDir::new()?;
    let path = temp.path().join("default.json");
    let mut watcher = DropWatcher::new(target());

    write(&path, dropfile_with_guid("Track One", "guid-one"))?;
    let first = watcher.process_event(upsert(&path))?;

    write(&path, dropfile_with_api_routes("Track One", "guid-one"))?;
    let second = watcher.process_event(upsert(&path))?;

    assert_eq!(first[0].block_guid, second[0].block_guid);
    Ok(())
}

fn dropfile_with_identity(title: &str, feed_guid: &str, play_id: &str, address: &str) -> String {
    let mut value: Value =
        serde_json::from_str(&dropfile_with_guid(title, "1")).expect("valid dropfile json");
    value["feed_guid"] = json!(feed_guid);
    value["play_id"] = json!(play_id);
    value["value_routes"][0]["address"] = json!(address);
    value.to_string()
}

/// A track GUID is unique only in its feed. Two tracks of two feeds with the
/// same track GUID are two blocks, so a client that skips a repeated block
/// GUID does not keep the routes of the first artist.
#[test]
fn watcher_same_track_guid_of_another_feed_gets_a_new_block_guid() -> Result<()> {
    let temp = TempDir::new()?;
    let path = temp.path().join("default.json");
    let mut watcher = DropWatcher::new(target());

    write(
        &path,
        dropfile_with_identity("Track", "feed-a", "10", "03alice"),
    )?;
    let first = one_payload(watcher.process_event(upsert(&path))?)?;

    write(
        &path,
        dropfile_with_identity("Track", "feed-b", "10", "03bob"),
    )?;
    let second = one_payload(watcher.process_event(upsert(&path))?)?;

    assert_ne!(first["blockGuid"], second["blockGuid"]);
    Ok(())
}

/// Each play of a track is a new block (ADR 0010 §The Drop File, Version 2).
#[test]
fn watcher_next_play_of_the_same_track_gets_a_new_block_guid() -> Result<()> {
    let temp = TempDir::new()?;
    let path = temp.path().join("default.json");
    let mut watcher = DropWatcher::new(target());

    write(
        &path,
        dropfile_with_identity("Track", "feed-a", "10", "03alice"),
    )?;
    let first = one_payload(watcher.process_event(upsert(&path))?)?;

    write(
        &path,
        dropfile_with_identity("Track", "feed-a", "11", "03alice"),
    )?;
    let second = one_payload(watcher.process_event(upsert(&path))?)?;

    assert_ne!(first["blockGuid"], second["blockGuid"]);
    Ok(())
}

/// The station producer can write the drop file of a new track before its
/// routes are ready. The dead block and the track block of that track must
/// have two block GUIDs, because a client skips a block with the GUID of the
/// last block (ADR 0029 §Publisher Behavior, test station 2026-11-24).
#[test]
fn watcher_same_track_from_dead_block_to_track_block_gets_a_new_block_guid() -> Result<()> {
    let temp = TempDir::new()?;
    let path = temp.path().join("default.json");
    let mut watcher = DropWatcher::new(target());

    write(&path, dropfile_with_routes("Track One", json!([])))?;
    let pending = watcher.process_event(upsert(&path))?;

    write(&path, dropfile("Track One"))?;
    let payable = watcher.process_event(upsert(&path))?;

    write(&path, dropfile_with_routes("Track One", json!([])))?;
    let dead_again = watcher.process_event(upsert(&path))?;

    assert_eq!(pending[0].title, "No V4V track playing");
    assert_eq!(payable[0].title, "Alice - Track One");
    assert_eq!(dead_again[0].title, "No V4V track playing");
    assert_ne!(pending[0].block_guid, payable[0].block_guid);
    assert_ne!(payable[0].block_guid, dead_again[0].block_guid);
    Ok(())
}

#[test]
fn watcher_same_track_identical_payload_rewrite_is_skipped() -> Result<()> {
    let temp = TempDir::new()?;
    let path = temp.path().join("default.json");
    let mut watcher = DropWatcher::new(target());

    write(
        &path,
        dropfile_with_routes_source("Track One", "guid-one", "embedded-id3"),
    )?;
    let first = watcher.process_event(upsert(&path))?;

    write(
        &path,
        dropfile_with_routes_source("Track One", "guid-one", "musicindex-api"),
    )?;
    let second = watcher.process_event(upsert(&path))?;

    assert_eq!(first.len(), 1);
    assert!(
        second.is_empty(),
        "a source-only rewrite transforms to the same relay payload"
    );
    Ok(())
}

#[test]
fn watcher_value_route_upgrade_for_one_track_stays_in_the_same_block() -> Result<()> {
    let temp = TempDir::new()?;
    let path = temp.path().join("default.json");
    let mut watcher = DropWatcher::new(target());

    // The producer's first write carries embedded ID3 routes.
    write(&path, dropfile_with_guid("Track One", "guid-one"))?;
    let embedded = watcher.process_event(upsert(&path))?;

    // Its second write replaces them with authoritative MusicIndex API routes.
    write(&path, dropfile_with_api_routes("Track One", "guid-one"))?;
    let upgraded = watcher.process_event(upsert(&path))?;

    assert_eq!(embedded[0].block_guid, upgraded[0].block_guid);
    assert_ne!(
        embedded[0].value.destinations[0].address,
        upgraded[0].value.destinations[0].address
    );
    Ok(())
}

#[test]
fn watcher_track_without_guid_uses_artist_and_title_for_block_identity() -> Result<()> {
    let temp = TempDir::new()?;
    let path = temp.path().join("default.json");
    let mut watcher = DropWatcher::new(target());

    let untagged = |title: &str| -> String {
        let mut value: Value = serde_json::from_str(&dropfile(title)).expect("valid dropfile json");
        value["track_guid"] = Value::Null;
        value.to_string()
    };

    write(&path, untagged("Track One"))?;
    let first = watcher.process_event(upsert(&path))?;
    write(&path, untagged("Track One"))?;
    let same = watcher.process_event(upsert(&path))?;
    write(&path, untagged("Track Two"))?;
    let next = watcher.process_event(upsert(&path))?;

    assert!(same.is_empty());
    assert_ne!(first[0].block_guid, next[0].block_guid);
    Ok(())
}

#[test]
fn watcher_track_returning_after_removal_gets_a_new_block_guid() -> Result<()> {
    let temp = TempDir::new()?;
    let path = temp.path().join("default.json");
    let mut watcher = DropWatcher::new(target());

    write(&path, dropfile_with_guid("Track One", "guid-one"))?;
    let first = watcher.process_event(upsert(&path))?;
    fs::remove_file(&path)?;
    watcher.process_event(remove(&path))?;

    write(&path, dropfile_with_guid("Track One", "guid-one"))?;
    let replayed = watcher.process_event(upsert(&path))?;

    assert_ne!(first[0].block_guid, replayed[0].block_guid);
    Ok(())
}

#[test]
fn watcher_a_remove_after_a_rewrite_gives_the_dead_block() -> Result<()> {
    // The second remove must give the dead block, or the old track stays live.
    let temp = TempDir::new()?;
    let path = temp.path().join("nowplaying.json");
    let mut watcher = DropWatcher::new(target());

    write(&path, dropfile("Old Track"))?;
    one_payload(watcher.process_event(upsert(&path))?)?;

    fs::remove_file(&path)?;
    let dead = one_payload(watcher.process_event(remove(&path))?)?;
    assert_eq!(dead["title"], "No V4V track playing");

    write(&path, dropfile("Old Track"))?;
    let again = one_payload(watcher.process_event(upsert(&path))?)?;
    assert_eq!(again["title"], "Alice - Old Track");

    fs::remove_file(&path)?;
    let last = one_payload(watcher.process_event(remove(&path))?)?;
    assert_eq!(last["title"], "No V4V track playing");
    Ok(())
}

#[cfg(unix)]
#[test]
fn watcher_writable_drop_file_publishes_dead_block_with_or_without_expected_owner() -> Result<()> {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};

    for check_owner in [true, false] {
        let temp = TempDir::new()?;
        let path = temp.path().join("nowplaying.json");
        write(&path, dropfile("First Track"))?;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600))?;
        let mut watcher = DropWatcher::new(target());
        if check_owner {
            watcher.set_expected_owner(Some(fs::metadata(&path)?.uid()));
        }
        let track = one_payload(watcher.process_event(upsert(&path))?)?;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o666))?;
        let dead = one_payload(watcher.process_event(upsert(&path))?)?;
        assert_eq!(dead["title"], "No V4V track playing");
        assert_eq!(
            dead["value"]["destinations"][0]["address"],
            "no-v4v-track@example.invalid"
        );
        assert_ne!(dead["blockGuid"], track["blockGuid"]);
    }
    Ok(())
}

#[cfg(unix)]
#[test]
fn watcher_fifo_replacement_publishes_the_dead_block_before_timeout() -> Result<()> {
    let temp = TempDir::new()?;
    let path = temp.path().join("nowplaying.json");
    write(&path, dropfile("First Track"))?;
    let mut watcher = DropWatcher::new(target());
    assert_eq!(watcher.process_event(upsert(&path))?.len(), 1);
    fs::remove_file(&path)?;
    assert!(
        std::process::Command::new("mkfifo")
            .arg(&path)
            .status()?
            .success()
    );
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || send.send(watcher.process_event(upsert(&path))).unwrap());
    let dead = one_payload(receive.recv_timeout(Duration::from_secs(2))??)?;
    assert_eq!(
        dead["value"]["destinations"][0]["address"],
        "no-v4v-track@example.invalid"
    );
    Ok(())
}

/// ADR 0029 §Publisher Behavior and ADR 0055 R-DROP-2: a replacement file
/// above the byte limit, or one that is not a regular file, is a file that
/// the publisher cannot use. The call returns the dead block and no error, so
/// the watch loop continues.
#[test]
fn watcher_a_file_that_it_cannot_read_publishes_the_dead_block() -> Result<()> {
    let temp = TempDir::new()?;
    let path = temp.path().join("default.json");
    let mut watcher = DropWatcher::new(target());

    write(&path, dropfile("First"))?;
    let first = one_payload(watcher.process_event(upsert(&path))?)?;
    write(&path, vec![b' '; 1024 * 1024 + 1])?;
    let too_large = one_payload(watcher.process_event(upsert(&path))?)?;
    assert_eq!(
        too_large["value"]["destinations"][0]["address"],
        "no-v4v-track@example.invalid"
    );
    assert_ne!(first["blockGuid"], too_large["blockGuid"]);

    write(&path, dropfile("Second"))?;
    let second = one_payload(watcher.process_event(upsert(&path))?)?;
    assert_eq!(second["title"], "Alice - Second");
    fs::remove_file(&path)?;
    fs::create_dir(&path)?;
    let not_a_file = one_payload(watcher.process_event(upsert(&path))?)?;
    assert_eq!(
        not_a_file["value"]["destinations"][0]["address"],
        "no-v4v-track@example.invalid"
    );
    Ok(())
}

/// ADR 0029 §Publisher Behavior: each track gets a new block. A track with
/// no track GUID has the same rule, so the next play of the same artist and
/// title is a new block.
#[test]
fn watcher_next_play_with_no_track_guid_gets_a_new_block_guid() -> Result<()> {
    let temp = TempDir::new()?;
    let path = temp.path().join("default.json");
    let mut watcher = DropWatcher::new(target());
    let play = |play_id: &str| {
        let mut value: Value = serde_json::from_str(&dropfile("Track")).expect("valid json");
        value["track_guid"] = Value::Null;
        value["play_id"] = json!(play_id);
        value.to_string()
    };

    write(&path, play("10"))?;
    let first = one_payload(watcher.process_event(upsert(&path))?)?;
    write(&path, play("11"))?;
    let second = one_payload(watcher.process_event(upsert(&path))?)?;

    assert_ne!(first["blockGuid"], second["blockGuid"]);
    Ok(())
}

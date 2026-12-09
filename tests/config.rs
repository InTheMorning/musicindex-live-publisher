use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::process::Command;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use anyhow::{Result, anyhow};
use musicindex_live_publisher::{
    ConfigEditError, ConfigOverrides, DropEvent, DropEventKind, DropWatcher, TargetConfigEdit,
    add_target_to_config, list_config_targets, load_config, remove_target_from_config,
};
use serde_json::{Value, json};
use tempfile::TempDir;

fn write_token(dir: &Path, name: &str, token: &str) -> Result<std::path::PathBuf> {
    let path = dir.join(name);
    fs::write(&path, token)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600))?;
    }
    Ok(path)
}

fn config_text(watch_dir: &Path, default_token: &Path, second_token: Option<&Path>) -> String {
    let second = second_token
        .map(|path| {
            format!(
                r#"
[[target]]
name = "aux"
event_id = "event-aux"
token_file = "{}"
"#,
                path.display()
            )
        })
        .unwrap_or_default();

    format!(
        r#"
watch_dir = "{}"
endpoint = "https://api.example.test"

[[target]]
name = "default"
event_id = "event-default"
token_file = "{}"
# default target comment
{second}
"#,
        watch_dir.display(),
        default_token.display()
    )
}

fn write_config(dir: &Path, text: &str) -> Result<std::path::PathBuf> {
    let path = dir.join("config.toml");
    fs::write(&path, text)?;
    Ok(path)
}

/// Writes a configuration at the instance layout `<root>/<instance>/config.toml`
/// (ADR 0016). `root` must be named `musicindex-live-publisher` for the
/// instance checks to see it.
fn write_instance_config(root: &Path, instance: &str, text: &str) -> Result<std::path::PathBuf> {
    let dir = root.join(instance);
    fs::create_dir_all(&dir)?;
    write_config(&dir, text)
}

/// The minimal configuration text of an instance that holds one target with
/// `event_id` (ADR 0016). The event ownership check reads only the `target`
/// array, so this text has no `watch_dir`, `endpoint`, or `token_file`.
fn other_instance_text(event_id: &str) -> String {
    format!(
        "[[target]]\nname = \"default\"\nevent_id = {}\n",
        toml_string(event_id)
    )
}

fn toml_string(value: &str) -> String {
    toml::Value::String(value.to_owned()).to_string()
}

fn publisher_command() -> Command {
    Command::new(env!("CARGO_BIN_EXE_musicindex-live-publisher"))
}

#[derive(Debug)]
struct ProvisionStubServer {
    endpoint: String,
    received: mpsc::Receiver<String>,
}

impl ProvisionStubServer {
    fn start(status: u16, body: Value) -> Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let endpoint = format!("http://{}", listener.local_addr()?);
        let (sender, received) = mpsc::channel();
        thread::spawn(move || {
            let Ok((stream, _peer)) = listener.accept() else {
                return;
            };
            let _ignored = handle_provision_connection(stream, status, &body.to_string())
                .and_then(|path| sender.send(path).map_err(Into::into));
        });

        Ok(Self { endpoint, received })
    }

    fn wait_for_request(&self) -> Result<String> {
        self.received
            .recv_timeout(Duration::from_secs(2))
            .map_err(Into::into)
    }
}

fn handle_provision_connection(stream: TcpStream, status: u16, body: &str) -> Result<String> {
    let mut reader = BufReader::new(stream);
    let mut first_line = String::new();
    reader.read_line(&mut first_line)?;
    let path = first_line
        .split_whitespace()
        .nth(1)
        .ok_or_else(|| anyhow!("request line missing path"))?
        .to_owned();

    loop {
        let mut line = String::new();
        reader.read_line(&mut line)?;
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            break;
        }
    }

    let reason = if status == 200 { "OK" } else { "Error" };
    let raw = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    reader.get_mut().write_all(raw.as_bytes())?;
    Ok(path)
}

fn config_text_without_targets(watch_dir: &Path) -> String {
    format!(
        r#"
# operator comment
watch_dir = "{}"
endpoint = "https://api.example.test"
"#,
        watch_dir.display()
    )
}

fn target_edit(name: &str, event_id: &str, token_file: &Path) -> TargetConfigEdit {
    TargetConfigEdit {
        name: name.to_owned(),
        event_id: event_id.to_owned(),
        token_file: token_file.to_path_buf(),
        stream_delay_secs: None,
    }
}

fn dropfile(target: &str, title: &str) -> String {
    json!({
        "schema": "musicindex.nowplaying/3",
        "target": target,
        "artist": "Alice",
        "title": title,
        "duration_secs": 187.326,
        "image": null,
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

fn one_payload(payloads: Vec<musicindex_live_publisher::LiveValuePayload>) -> Result<Value> {
    let payload = payloads
        .into_iter()
        .next()
        .ok_or_else(|| anyhow!("expected one payload"))?;
    Ok(serde_json::to_value(payload)?)
}

fn provision_response_body() -> Value {
    json!({
        "event_id": "created-event",
        "broadcaster_token": "created-secret",
        "metadata_url": "/v1/liveitems/created-event/metadata",
        "remote_value_url": "/v1/liveitems/created-event/remoteValue",
        "events_url": "/v1/liveitems/created-event/events",
        "socket_io_url": "/event?event_id=created-event"
    })
}

#[test]
fn provision_json_command_outputs_shape_without_token_content() -> Result<()> {
    let server = ProvisionStubServer::start(200, provision_response_body())?;
    let temp = TempDir::new()?;
    let token_file = temp.path().join("default.token");

    let output = publisher_command()
        .arg("provision")
        .arg("--endpoint")
        .arg(&server.endpoint)
        .arg("--target")
        .arg("default")
        .arg("--token-file")
        .arg(&token_file)
        .arg("--json")
        .output()?;

    assert!(
        output.status.success(),
        "provision --json should exit successfully"
    );
    assert_eq!(
        server.wait_for_request()?,
        "/v1/liveitems",
        "provision should call the live item create route"
    );
    let stdout = String::from_utf8(output.stdout)?;
    let value: Value = serde_json::from_str(&stdout)?;

    assert_eq!(value["event_id"], "created-event");
    assert_eq!(value["token_file"], token_file.display().to_string());
    assert_eq!(value["target"], "default");
    assert_eq!(
        value["metadata_url"],
        "/v1/liveitems/created-event/metadata"
    );
    assert_eq!(
        value["remote_value_url"],
        "/v1/liveitems/created-event/remoteValue"
    );
    assert_eq!(value["events_url"], "/v1/liveitems/created-event/events");
    assert_eq!(value["socket_io_url"], "/event?event_id=created-event");
    assert!(value.get("broadcaster_token").is_none());
    assert!(!stdout.contains("created-secret"));
    assert_eq!(fs::read_to_string(token_file)?, "created-secret\n");
    Ok(())
}

#[test]
fn provision_without_json_keeps_prose_output() -> Result<()> {
    let server = ProvisionStubServer::start(200, provision_response_body())?;
    let temp = TempDir::new()?;
    let token_file = temp.path().join("default.token");

    let output = publisher_command()
        .arg("provision")
        .arg("--endpoint")
        .arg(&server.endpoint)
        .arg("--target")
        .arg("default")
        .arg("--token-file")
        .arg(&token_file)
        .output()?;

    assert!(
        output.status.success(),
        "provision without --json should exit successfully"
    );
    let stdout = String::from_utf8(output.stdout)?;
    let expected = format!(
        "Live item provisioned.\n\
The broadcaster token was returned exactly once and cannot be recovered by the relay.\n\
Token written to {}\n\n\
[[target]]\n\
name = \"default\"\n\
event_id = \"created-event\"\n\
token_file = \"{}\"\n",
        token_file.display(),
        token_file.display()
    );

    assert_eq!(stdout, expected);
    assert!(!stdout.contains("created-secret"));
    Ok(())
}

#[test]
fn provision_json_failure_outputs_error_object() -> Result<()> {
    let server = ProvisionStubServer::start(500, json!({"error": "boom"}))?;
    let temp = TempDir::new()?;
    let token_file = temp.path().join("default.token");

    let output = publisher_command()
        .arg("provision")
        .arg("--endpoint")
        .arg(&server.endpoint)
        .arg("--token-file")
        .arg(&token_file)
        .arg("--json")
        .output()?;

    assert_eq!(
        output.status.code(),
        Some(1),
        "provision --json should keep the failure exit code"
    );
    let stdout = String::from_utf8(output.stdout)?;
    let value: Value = serde_json::from_str(&stdout)?;

    assert!(
        value["error"]
            .as_str()
            .is_some_and(|error| { error.contains("POST /v1/liveitems failed with HTTP 500") })
    );
    assert!(!stdout.contains("created-secret"));
    Ok(())
}

#[test]
fn config_show_json_outputs_redacted_shape() -> Result<()> {
    let temp = TempDir::new()?;
    let watch_dir = temp.path().join("watch");
    let token = write_token(temp.path(), "default.token", "secret-token")?;
    let config_path = write_config(temp.path(), &config_text(&watch_dir, &token, None))?;

    let output = publisher_command()
        .arg("config")
        .arg("show")
        .arg("--config")
        .arg(&config_path)
        .arg("--json")
        .output()?;

    assert!(
        output.status.success(),
        "config show --json should exit successfully"
    );
    let stdout = String::from_utf8(output.stdout)?;
    let value: Value = serde_json::from_str(&stdout)?;

    assert_eq!(value["watch_dir"], watch_dir.display().to_string());
    assert_eq!(value["endpoint"], "https://api.example.test");
    assert_eq!(value["show_log_retention_days"], 365);
    assert_eq!(value["show_log"], true);
    assert_eq!(value["targets"][0]["name"], "default");
    assert_eq!(value["targets"][0]["event_id"], "event-default");
    assert_eq!(
        value["targets"][0]["token_file"],
        token.display().to_string()
    );
    assert_eq!(value["targets"][0]["stream_delay_secs"], 0.0);
    let mut target_keys: Vec<&str> = value["targets"][0]
        .as_object()
        .ok_or_else(|| anyhow!("target should be an object"))?
        .keys()
        .map(String::as_str)
        .collect();
    target_keys.sort_unstable();
    assert_eq!(
        target_keys,
        vec![
            "display_dir",
            "event_id",
            "name",
            "stream_delay_secs",
            "token_file"
        ]
    );
    assert!(!stdout.contains("secret-token"));
    assert!(!stdout.contains("03station"));
    Ok(())
}

#[test]
fn config_show_json_failure_outputs_error_object() -> Result<()> {
    let temp = TempDir::new()?;
    let missing = temp.path().join("missing.toml");

    let output = publisher_command()
        .arg("config")
        .arg("show")
        .arg("--config")
        .arg(&missing)
        .arg("--json")
        .output()?;

    assert_eq!(
        output.status.code(),
        Some(1),
        "config show --json should keep the failure exit code"
    );
    let stdout = String::from_utf8(output.stdout)?;
    let value: Value = serde_json::from_str(&stdout)?;

    assert!(value["error"].as_str().is_some_and(|error| {
        error.contains("read config file") && error.contains("missing.toml")
    }));
    Ok(())
}

/// musicindex ADR 0083 R-VERSION-9 item 1: the `--version` line contains the
/// version, the git revision and the build date.
#[test]
fn version_command_prints_build_values() -> Result<()> {
    let info = musicindex_build_info::build_info!();
    let output = publisher_command().arg("--version").output()?;

    assert!(
        output.status.success(),
        "--version should exit successfully"
    );
    let line = String::from_utf8(output.stdout)?;
    let revision = info
        .git_revision
        .ok_or_else(|| anyhow!("build.rs gave no git revision"))?;
    let built_at = info
        .built_at
        .ok_or_else(|| anyhow!("build.rs gave no build time"))?;
    assert_eq!(
        line,
        format!(
            "musicindex-live-publisher {} ({revision}, {})\n",
            env!("CARGO_PKG_VERSION"),
            &built_at[..10]
        )
    );
    Ok(())
}

#[test]
fn target_add_appends_to_config_without_targets() -> Result<()> {
    let temp = TempDir::new()?;
    let watch_dir = temp.path().join("watch");
    let token = write_token(temp.path(), "default.token", "secret-token")?;
    let config_path = write_config(temp.path(), &config_text_without_targets(&watch_dir))?;

    add_target_to_config(
        &config_path,
        &target_edit("default", "event-default", &token),
        false,
    )?;

    let text = fs::read_to_string(&config_path)?;
    let config = load_config(&config_path, ConfigOverrides::default())?;

    assert!(text.contains("# operator comment"));
    assert_eq!(config.targets.len(), 1);
    assert_eq!(config.targets[0].name, "default");
    assert_eq!(config.targets[0].event_id, "event-default");
    Ok(())
}

#[test]
fn target_add_appends_second_target_without_rewriting_existing_config() -> Result<()> {
    let temp = TempDir::new()?;
    let watch_dir = temp.path().join("watch");
    let default_token = write_token(temp.path(), "default.token", "default-secret")?;
    let aux_token = write_token(temp.path(), "aux.token", "aux-secret")?;
    let config_path = write_config(temp.path(), &config_text(&watch_dir, &default_token, None))?;

    add_target_to_config(
        &config_path,
        &target_edit("aux", "event-aux", &aux_token),
        false,
    )?;

    let text = fs::read_to_string(&config_path)?;
    let config = load_config(&config_path, ConfigOverrides::default())?;

    assert_eq!(config.targets.len(), 2);
    assert!(text.contains("# default target comment"));
    assert!(text.contains("name = \"aux\""));
    Ok(())
}

#[test]
fn target_add_duplicate_without_replace_is_distinct_error() -> Result<()> {
    let temp = TempDir::new()?;
    let watch_dir = temp.path().join("watch");
    let token = write_token(temp.path(), "default.token", "secret-token")?;
    let config_path = write_config(temp.path(), &config_text(&watch_dir, &token, None))?;

    let error = add_target_to_config(
        &config_path,
        &target_edit("default", "event-new", &token),
        false,
    )
    .err()
    .ok_or_else(|| anyhow!("expected duplicate target error"))?;

    assert!(matches!(
        error.downcast_ref::<ConfigEditError>(),
        Some(ConfigEditError::TargetExists(name)) if name == "default"
    ));
    Ok(())
}

#[test]
fn target_add_duplicate_with_replace_replaces_stanza() -> Result<()> {
    let temp = TempDir::new()?;
    let watch_dir = temp.path().join("watch");
    let old_token = write_token(temp.path(), "default.token", "old-secret")?;
    let new_token = write_token(temp.path(), "new.token", "new-secret")?;
    let config_path = write_config(temp.path(), &config_text(&watch_dir, &old_token, None))?;
    let mut edit = target_edit("default", "event-new", &new_token);
    edit.stream_delay_secs = Some(12.5);

    add_target_to_config(&config_path, &edit, true)?;

    let config = load_config(&config_path, ConfigOverrides::default())?;

    assert_eq!(config.targets.len(), 1);
    assert_eq!(config.targets[0].event_id, "event-new");
    assert_eq!(config.targets[0].token_file, new_token);
    assert_eq!(
        config.targets[0].stream_delay,
        Duration::from_millis(12_500)
    );
    Ok(())
}

#[test]
fn target_remove_deletes_one_stanza() -> Result<()> {
    let temp = TempDir::new()?;
    let watch_dir = temp.path().join("watch");
    let default_token = write_token(temp.path(), "default.token", "default-secret")?;
    let aux_token = write_token(temp.path(), "aux.token", "aux-secret")?;
    let config_path = write_config(
        temp.path(),
        &config_text(&watch_dir, &default_token, Some(&aux_token)),
    )?;

    remove_target_from_config(&config_path, "aux")?;

    let config = load_config(&config_path, ConfigOverrides::default())?;

    assert_eq!(config.targets.len(), 1);
    assert_eq!(config.targets[0].name, "default");
    Ok(())
}

#[cfg(unix)]
#[test]
fn target_commands_write_config_with_mode_0600() -> Result<()> {
    // ADR 0021: config.toml has mode 0600. A test host had mode 0644 after
    // `target add`.
    use std::os::unix::fs::PermissionsExt;

    let temp = TempDir::new()?;
    let watch_dir = temp.path().join("watch");
    let token = write_token(temp.path(), "default.token", "secret-token")?;
    let config_path = write_config(temp.path(), &config_text_without_targets(&watch_dir))?;
    fs::set_permissions(&config_path, fs::Permissions::from_mode(0o644))?;
    let mode =
        |path: &Path| -> Result<u32> { Ok(fs::metadata(path)?.permissions().mode() & 0o777) };

    add_target_to_config(
        &config_path,
        &target_edit("default", "event-default", &token),
        false,
    )?;
    assert_eq!(mode(&config_path)?, 0o600, "target add");

    fs::set_permissions(&config_path, fs::Permissions::from_mode(0o644))?;
    remove_target_from_config(&config_path, "default")?;
    assert_eq!(mode(&config_path)?, 0o600, "target remove");
    Ok(())
}

#[test]
fn target_remove_missing_target_is_distinct_error() -> Result<()> {
    let temp = TempDir::new()?;
    let watch_dir = temp.path().join("watch");
    let token = write_token(temp.path(), "default.token", "secret-token")?;
    let config_path = write_config(temp.path(), &config_text(&watch_dir, &token, None))?;

    let error = remove_target_from_config(&config_path, "missing")
        .err()
        .ok_or_else(|| anyhow!("expected missing target error"))?;

    assert!(matches!(
        error.downcast_ref::<ConfigEditError>(),
        Some(ConfigEditError::TargetNotFound(name)) if name == "missing"
    ));
    Ok(())
}

#[test]
fn target_commands_preserve_comments() -> Result<()> {
    let temp = TempDir::new()?;
    let watch_dir = temp.path().join("watch");
    let default_token = write_token(temp.path(), "default.token", "default-secret")?;
    let aux_token = write_token(temp.path(), "aux.token", "aux-secret")?;
    let text = format!(
        r#"
# top-level comment
watch_dir = "{}"
endpoint = "https://api.example.test"

# default target comment
[[target]]
name = "default"
event_id = "event-default"
token_file = "{}"

# trailing comment
"#,
        watch_dir.display(),
        default_token.display()
    );
    let config_path = write_config(temp.path(), &text)?;

    add_target_to_config(
        &config_path,
        &target_edit("aux", "event-aux", &aux_token),
        false,
    )?;
    remove_target_from_config(&config_path, "aux")?;

    let edited = fs::read_to_string(&config_path)?;

    assert!(edited.contains("# top-level comment"));
    assert!(edited.contains("# default target comment"));
    assert!(edited.contains("# trailing comment"));
    Ok(())
}

#[test]
fn target_list_reads_redacted_summaries_without_token_content() -> Result<()> {
    let temp = TempDir::new()?;
    let watch_dir = temp.path().join("watch");
    let token = write_token(temp.path(), "default.token", "secret-token")?;
    let config_path = write_config(temp.path(), &config_text(&watch_dir, &token, None))?;

    let targets = list_config_targets(&config_path)?;

    assert_eq!(targets.len(), 1);
    assert_eq!(targets[0].name, "default");
    assert_eq!(targets[0].event_id, "event-default");
    assert_eq!(targets[0].token_file, token);
    assert_eq!(targets[0].stream_delay_secs, 0.0);
    assert!(!format!("{targets:?}").contains("secret-token"));
    Ok(())
}

#[test]
fn target_add_rejects_event_id_control_characters() -> Result<()> {
    let temp = TempDir::new()?;
    let token = write_token(temp.path(), "default.token", "secret-token")?;

    let error = add_target_to_config(
        &write_config(temp.path(), "")?,
        &target_edit("default", "event\nid", &token),
        false,
    )
    .err()
    .ok_or_else(|| anyhow!("expected control character error"))?;

    assert!(
        error
            .to_string()
            .contains("target event_id must not contain control characters")
    );
    Ok(())
}

#[test]
fn target_add_rejects_unreadable_token_file() -> Result<()> {
    let temp = TempDir::new()?;
    let missing = temp.path().join("missing.token");

    let error = add_target_to_config(
        &write_config(temp.path(), "")?,
        &target_edit("default", "event-default", &missing),
        false,
    )
    .err()
    .ok_or_else(|| anyhow!("expected missing token file error"))?;

    assert!(format!("{error:#}").contains("inspect token file"));
    Ok(())
}

#[test]
fn target_list_json_command_outputs_no_token_content() -> Result<()> {
    let temp = TempDir::new()?;
    let watch_dir = temp.path().join("watch");
    let token = write_token(temp.path(), "default.token", "secret-token")?;
    let config_path = write_config(temp.path(), &config_text(&watch_dir, &token, None))?;

    let output = publisher_command()
        .args([
            "target",
            "list",
            "--config",
            &config_path.display().to_string(),
            "--json",
        ])
        .output()?;

    assert!(
        output.status.success(),
        "target list --json should exit successfully"
    );
    let stdout = String::from_utf8(output.stdout)?;
    let value: Value = serde_json::from_str(&stdout)?;

    assert_eq!(value["targets"][0]["name"], "default");
    assert_eq!(value["targets"][0]["event_id"], "event-default");
    assert!(!stdout.contains("secret-token"));
    Ok(())
}

#[test]
fn target_add_duplicate_exits_with_distinct_code() -> Result<()> {
    let temp = TempDir::new()?;
    let watch_dir = temp.path().join("watch");
    let token = write_token(temp.path(), "default.token", "secret-token")?;
    let config_path = write_config(temp.path(), &config_text(&watch_dir, &token, None))?;

    let output = publisher_command()
        .args([
            "target",
            "add",
            "--config",
            &config_path.display().to_string(),
            "--name",
            "default",
            "--event-id",
            "event-new",
            "--token-file",
            &token.display().to_string(),
        ])
        .output()?;

    assert_eq!(
        output.status.code(),
        Some(2),
        "duplicate target should use the target-exists exit code"
    );
    Ok(())
}

#[test]
fn target_remove_missing_exits_with_distinct_code() -> Result<()> {
    let temp = TempDir::new()?;
    let watch_dir = temp.path().join("watch");
    let token = write_token(temp.path(), "default.token", "secret-token")?;
    let config_path = write_config(temp.path(), &config_text(&watch_dir, &token, None))?;

    let output = publisher_command()
        .args([
            "target",
            "remove",
            "--config",
            &config_path.display().to_string(),
            "--name",
            "missing",
        ])
        .output()?;

    assert_eq!(
        output.status.code(),
        Some(3),
        "missing target should use the target-not-found exit code"
    );
    Ok(())
}

/// A config with a top-level comment and three targets. The middle target
/// `mixxx` has a display directory, comments, a blank line and a trailing
/// comment on `event_id`. The text uses no `stream_delay_secs` on `mixxx`
/// when `delay` is `None`.
fn replace_fixture(
    watch_dir: &Path,
    old_token: &Path,
    display_dir: &Path,
    delay: Option<&str>,
) -> String {
    let delay_line = delay
        .map(|literal| format!("stream_delay_secs = {literal}\n"))
        .unwrap_or_default();
    format!(
        r#"# top-level comment
watch_dir = "{watch}"
endpoint = "https://api.example.test"

[[target]]
name = "first"
event_id = "event-first"
token_file = "{old}"

# mixxx target comment
[[target]]
name = "mixxx"
  event_id   =   "event-old"   # reserved event, keep this comment
# comment between keys

token_file = "{old}"
{delay_line}display_dir = "{display}"
# last stanza comment

[[target]]
name = "last"
event_id = "event-last"
token_file = "{old}"
stream_delay_secs = 4.5
# trailing comment
"#,
        watch = watch_dir.display(),
        old = old_token.display(),
        display = display_dir.display(),
    )
}

#[test]
fn target_add_replace_keeps_display_dir_and_comments() -> Result<()> {
    let temp = TempDir::new()?;
    let watch_dir = temp.path().join("watch");
    let display_dir = temp.path().join("display");
    let old_token = write_token(temp.path(), "old.token", "old-secret")?;
    let new_token = write_token(temp.path(), "new.token", "new-secret")?;
    let original = replace_fixture(&watch_dir, &old_token, &display_dir, None);
    let config_path = write_config(temp.path(), &original)?;

    add_target_to_config(
        &config_path,
        &target_edit("mixxx", "event-new", &new_token),
        true,
    )?;

    let edited = fs::read_to_string(&config_path)?;
    let expected = original
        .replace(
            "  event_id   =   \"event-old\"   # reserved event",
            "  event_id   =   \"event-new\"   # reserved event",
        )
        .replace(
            &format!(
                "# comment between keys\n\ntoken_file = \"{}\"",
                old_token.display()
            ),
            &format!(
                "# comment between keys\n\ntoken_file = \"{}\"",
                new_token.display()
            ),
        );
    assert_eq!(edited, expected);

    let config = load_config(&config_path, ConfigOverrides::default())?;
    let mixxx = &config.targets[1];
    assert_eq!(mixxx.event_id, "event-new");
    assert_eq!(mixxx.token_file, new_token);
    assert_eq!(mixxx.display_dir.as_deref(), Some(display_dir.as_path()));
    assert_eq!(mixxx.stream_delay, Duration::ZERO);
    Ok(())
}

#[test]
fn target_add_replace_without_delay_flag_keeps_the_present_delay() -> Result<()> {
    let temp = TempDir::new()?;
    let watch_dir = temp.path().join("watch");
    let display_dir = temp.path().join("display");
    let old_token = write_token(temp.path(), "old.token", "old-secret")?;
    let new_token = write_token(temp.path(), "new.token", "new-secret")?;
    let original = replace_fixture(&watch_dir, &old_token, &display_dir, Some("12.5"));
    let config_path = write_config(temp.path(), &original)?;

    add_target_to_config(
        &config_path,
        &target_edit("mixxx", "event-new", &new_token),
        true,
    )?;

    let edited = fs::read_to_string(&config_path)?;
    assert!(edited.contains(&format!(
        "token_file = \"{}\"\nstream_delay_secs = 12.5\ndisplay_dir",
        new_token.display()
    )));
    let config = load_config(&config_path, ConfigOverrides::default())?;
    assert_eq!(
        config.targets[1].stream_delay,
        Duration::from_millis(12_500)
    );
    Ok(())
}

#[test]
fn target_add_replace_with_delay_flag_changes_the_present_delay() -> Result<()> {
    let temp = TempDir::new()?;
    let watch_dir = temp.path().join("watch");
    let display_dir = temp.path().join("display");
    let old_token = write_token(temp.path(), "old.token", "old-secret")?;
    let original = replace_fixture(&watch_dir, &old_token, &display_dir, Some("12.5"));
    let config_path = write_config(temp.path(), &original)?;
    let mut edit = target_edit("mixxx", "event-old", &old_token);
    edit.stream_delay_secs = Some(30.0);

    add_target_to_config(&config_path, &edit, true)?;

    let edited = fs::read_to_string(&config_path)?;
    let expected = original.replace("stream_delay_secs = 12.5\n", "stream_delay_secs = 30\n");
    assert_eq!(edited, expected);
    let config = load_config(&config_path, ConfigOverrides::default())?;
    assert_eq!(config.targets[1].stream_delay, Duration::from_secs(30));
    assert_eq!(
        config.targets[1].display_dir.as_deref(),
        Some(display_dir.as_path())
    );
    Ok(())
}

#[test]
fn target_add_replace_with_delay_flag_adds_a_missing_delay_after_token_file() -> Result<()> {
    let temp = TempDir::new()?;
    let watch_dir = temp.path().join("watch");
    let display_dir = temp.path().join("display");
    let old_token = write_token(temp.path(), "old.token", "old-secret")?;
    let original = replace_fixture(&watch_dir, &old_token, &display_dir, None);
    let config_path = write_config(temp.path(), &original)?;
    let mut edit = target_edit("mixxx", "event-old", &old_token);
    edit.stream_delay_secs = Some(7.25);

    add_target_to_config(&config_path, &edit, true)?;

    let edited = fs::read_to_string(&config_path)?;
    let expected = replace_fixture(&watch_dir, &old_token, &display_dir, Some("7.25"));
    assert_eq!(edited, expected);
    Ok(())
}

#[test]
fn target_add_replace_keeps_other_targets_and_top_level_keys_byte_for_byte() -> Result<()> {
    let temp = TempDir::new()?;
    let watch_dir = temp.path().join("watch");
    let display_dir = temp.path().join("display");
    let old_token = write_token(temp.path(), "old.token", "old-secret")?;
    let new_token = write_token(temp.path(), "new.token", "new-secret")?;
    let original = replace_fixture(&watch_dir, &old_token, &display_dir, Some("12.5"));
    let config_path = write_config(temp.path(), &original)?;
    let mut edit = target_edit("mixxx", "event-new", &new_token);
    edit.stream_delay_secs = Some(1.5);

    add_target_to_config(&config_path, &edit, true)?;

    let edited = fs::read_to_string(&config_path)?;
    let head_end = original
        .find("  event_id   =")
        .ok_or_else(|| anyhow!("fixture should hold the mixxx event_id line"))?;
    let tail_start = original
        .find("display_dir = ")
        .ok_or_else(|| anyhow!("fixture should hold the display_dir line"))?;
    let tail = &original[tail_start..];
    assert!(edited.starts_with(&original[..head_end]));
    assert!(edited.ends_with(tail));
    assert!(tail.contains("name = \"last\""));
    assert!(original[..head_end].contains("name = \"first\""));
    Ok(())
}

#[test]
fn target_add_replace_refuses_a_multi_line_value_and_keeps_the_file() -> Result<()> {
    let temp = TempDir::new()?;
    let watch_dir = temp.path().join("watch");
    let old_token = write_token(temp.path(), "old.token", "old-secret")?;
    let new_token = write_token(temp.path(), "new.token", "new-secret")?;
    let original = format!(
        "watch_dir = \"{}\"\nendpoint = \"https://api.example.test\"\n\n[[target]]\nname = \"mixxx\"\nevent_id = \"\"\"\nevent-old\"\"\"\ntoken_file = \"{}\"\n",
        watch_dir.display(),
        old_token.display()
    );
    let config_path = write_config(temp.path(), &original)?;

    let error = add_target_to_config(
        &config_path,
        &target_edit("mixxx", "event-new", &new_token),
        true,
    )
    .err()
    .ok_or_else(|| anyhow!("expected a multi-line value error"))?;

    assert!(format!("{error:#}").contains("ADR 0004"));
    assert_eq!(fs::read_to_string(&config_path)?, original);
    Ok(())
}

#[test]
fn target_add_replace_command_keeps_display_dir() -> Result<()> {
    let temp = TempDir::new()?;
    let watch_dir = temp.path().join("watch");
    let display_dir = temp.path().join("display");
    let old_token = write_token(temp.path(), "old.token", "old-secret")?;
    let new_token = write_token(temp.path(), "new.token", "new-secret")?;
    let original = replace_fixture(&watch_dir, &old_token, &display_dir, None);
    let config_path = write_config(temp.path(), &original)?;

    let output = publisher_command()
        .args([
            "target",
            "add",
            "--config",
            &config_path.display().to_string(),
            "--name",
            "mixxx",
            "--event-id",
            "event-new",
            "--token-file",
            &new_token.display().to_string(),
            "--replace",
        ])
        .output()?;

    assert!(
        output.status.success(),
        "target add --replace should succeed"
    );
    let config = load_config(&config_path, ConfigOverrides::default())?;
    assert_eq!(config.targets[1].event_id, "event-new");
    assert_eq!(
        config.targets[1].display_dir.as_deref(),
        Some(display_dir.as_path())
    );
    Ok(())
}

#[test]
fn config_show_and_target_list_json_give_display_dir_or_null() -> Result<()> {
    let temp = TempDir::new()?;
    let watch_dir = temp.path().join("watch");
    let display_dir = temp.path().join("display");
    let token = write_token(temp.path(), "old.token", "secret-token")?;
    let config_path = write_config(
        temp.path(),
        &replace_fixture(&watch_dir, &token, &display_dir, None),
    )?;
    let config_arg = config_path.display().to_string();

    for args in [
        ["config", "show", "--config", config_arg.as_str(), "--json"],
        ["target", "list", "--config", config_arg.as_str(), "--json"],
    ] {
        let output = publisher_command().args(args).output()?;
        assert!(output.status.success(), "{args:?} should succeed");
        let stdout = String::from_utf8(output.stdout)?;
        let value: Value = serde_json::from_str(&stdout)?;

        assert_eq!(value["targets"][0]["name"], "first");
        assert_eq!(value["targets"][0].get("display_dir"), Some(&Value::Null));
        assert_eq!(value["targets"][1]["name"], "mixxx");
        assert_eq!(
            value["targets"][1]["display_dir"],
            display_dir.display().to_string()
        );
        assert!(!stdout.contains("secret-token"));
    }
    Ok(())
}

#[test]
fn config_loads_single_target_and_trims_token() -> Result<()> {
    let temp = TempDir::new()?;
    let watch_dir = temp.path().join("watch");
    let token = write_token(temp.path(), "default.token", "secret-token\n\t")?;
    let config_path = write_config(temp.path(), &config_text(&watch_dir, &token, None))?;

    let config = load_config(&config_path, ConfigOverrides::default())?;

    assert_eq!(config.watch_dir, watch_dir);
    assert_eq!(config.endpoint, "https://api.example.test");
    assert_eq!(config.targets.len(), 1);
    assert_eq!(config.targets[0].name, "default");
    assert_eq!(config.targets[0].token, "secret-token");
    assert_eq!(config.targets[0].dead_block.title, "No V4V track playing");
    assert_eq!(config.targets[0].dead_block.image, None);
    Ok(())
}

#[test]
fn dead_block_image_is_read_and_trimmed() -> Result<()> {
    let temp = TempDir::new()?;
    let watch_dir = temp.path().join("watch");
    let token = write_token(temp.path(), "default.token", "secret-token")?;
    let text = config_text(&watch_dir, &token, None).replace(
        "# default target comment",
        "dead_block_image = \" https://example.com/station.png \"",
    );
    let path = write_config(temp.path(), &text)?;
    let config = load_config(&path, ConfigOverrides::default())?;
    assert_eq!(
        config.targets[0].dead_block.image.as_deref(),
        Some("https://example.com/station.png")
    );
    Ok(())
}

// ADR 0033: the dead block has one destination that a payment cannot reach.
// The title and the image settings of a target cannot change it.
#[test]
fn dead_block_of_a_configured_target_has_the_unreachable_destination() -> Result<()> {
    let temp = TempDir::new()?;
    let watch_dir = temp.path().join("watch");
    let token = write_token(temp.path(), "default.token", "secret-token")?;
    let text = config_text(&watch_dir, &token, None).replace(
        "# default target comment",
        "dead_block_title = \"Station\"\ndead_block_image = \"https://example.com/station.png\"",
    );
    let path = write_config(temp.path(), &text)?;
    let config = load_config(&path, ConfigOverrides::default())?;
    let payload = musicindex_live_publisher::dead_payload("e", "b", &config.targets[0].dead_block);
    let value = serde_json::to_value(&payload)?;
    assert_eq!(value["title"], "Station");
    assert_eq!(
        value["value"]["destinations"],
        json!([{
            "type": "lnaddress",
            "name": "No V4V payment route",
            "address": "no-v4v-track@example.invalid",
            "split": "100"
        }])
    );
    assert_eq!(value["value"]["model"]["type"], "lightning");
    assert_eq!(value["value"]["model"]["method"], "lnaddress");
    Ok(())
}

#[test]
fn bad_dead_block_image_is_an_error() -> Result<()> {
    let temp = TempDir::new()?;
    let watch_dir = temp.path().join("watch");
    let token = write_token(temp.path(), "default.token", "secret-token")?;
    let long = format!("https://example.com/{}", "x".repeat(2_029));
    for image in [
        String::new(),
        "   ".to_owned(),
        "station.png".to_owned(),
        "ftp://example.com/station.png".to_owned(),
        "https://".to_owned(),
        long,
    ] {
        let text = config_text(&watch_dir, &token, None).replace(
            "# default target comment",
            &format!("dead_block_image = {image:?}"),
        );
        let path = write_config(temp.path(), &text)?;
        let error = load_config(&path, ConfigOverrides::default())
            .err()
            .ok_or_else(|| anyhow!("invalid dead_block_image {image:?} was accepted"))?;
        assert!(
            error
                .to_string()
                .contains("target default dead_block_image"),
            "{error}"
        );
    }
    let longest = format!("https://example.com/{}", "x".repeat(2_028));
    assert_eq!(longest.chars().count(), 2_048);
    let text = config_text(&watch_dir, &token, None).replace(
        "# default target comment",
        &format!("dead_block_image = {longest:?}"),
    );
    let path = write_config(temp.path(), &text)?;
    load_config(&path, ConfigOverrides::default())?;
    Ok(())
}

#[test]
fn dead_block_title_is_read_and_trimmed() -> Result<()> {
    let temp = TempDir::new()?;
    let watch_dir = temp.path().join("watch");
    let token = write_token(temp.path(), "default.token", "secret-token")?;
    let text = config_text(&watch_dir, &token, None).replace(
        "# default target comment",
        "dead_block_title = \"  HeyCitizen Test Stream \"",
    );
    let path = write_config(temp.path(), &text)?;
    let config = load_config(&path, ConfigOverrides::default())?;
    assert_eq!(config.targets[0].dead_block.title, "HeyCitizen Test Stream");
    Ok(())
}

#[test]
fn empty_or_long_dead_block_title_is_an_error() -> Result<()> {
    let temp = TempDir::new()?;
    let watch_dir = temp.path().join("watch");
    let token = write_token(temp.path(), "default.token", "secret-token")?;
    for title in [String::new(), "   ".to_owned(), "x".repeat(257)] {
        let text = config_text(&watch_dir, &token, None).replace(
            "# default target comment",
            &format!("dead_block_title = {title:?}"),
        );
        let path = write_config(temp.path(), &text)?;
        let error = load_config(&path, ConfigOverrides::default())
            .err()
            .ok_or_else(|| anyhow!("invalid dead_block_title was accepted"))?;
        assert!(
            error
                .to_string()
                .contains("target default dead_block_title")
        );
    }
    let text = config_text(&watch_dir, &token, None).replace(
        "# default target comment",
        &format!("dead_block_title = {:?}", "x".repeat(256)),
    );
    let path = write_config(temp.path(), &text)?;
    load_config(&path, ConfigOverrides::default())?;
    Ok(())
}

#[test]
fn config_validates_relay_endpoint() -> Result<()> {
    let temp = TempDir::new()?;
    let token = write_token(temp.path(), "default.token", "secret-token")?;
    let text = config_text(temp.path(), &token, None);
    for endpoint in [
        "https://relay.example",
        "http://127.0.0.1:8018",
        "http://127.42.0.1:8018",
        "http://localhost:8018",
        "http://LOCALHOST:8018",
        "http://[::1]:8018",
    ] {
        let config = text.replace("https://api.example.test", endpoint);
        let path = write_config(temp.path(), &config)?;
        load_config(&path, ConfigOverrides::default())?;
    }
    for endpoint in [
        "http://relay.example",
        "http://127.0.0.1.example",
        "ftp://localhost",
    ] {
        let config = text.replace("https://api.example.test", endpoint);
        let path = write_config(temp.path(), &config)?;
        let error = load_config(&path, ConfigOverrides::default())
            .err()
            .ok_or_else(|| anyhow!("accepted {endpoint}"))?;
        assert!(error.to_string().contains(endpoint));
        assert!(error.to_string().contains("https"));
    }
    Ok(())
}

#[test]
fn config_rejects_insecure_cli_endpoint_override() -> Result<()> {
    let temp = TempDir::new()?;
    let token = write_token(temp.path(), "default.token", "secret-token")?;
    let path = write_config(temp.path(), &config_text(temp.path(), &token, None))?;
    let error = load_config(
        &path,
        ConfigOverrides {
            endpoint: Some("http://relay.example".to_owned()),
            ..ConfigOverrides::default()
        },
    )
    .err()
    .ok_or_else(|| anyhow!("accepted insecure override"))?;
    assert!(error.to_string().contains("http://relay.example"));
    Ok(())
}

#[test]
fn config_rejects_duplicate_event_ids() -> Result<()> {
    let temp = TempDir::new()?;
    let token = write_token(temp.path(), "default.token", "secret-token")?;
    let text = config_text(temp.path(), &token, Some(&token)).replace("event-aux", "event-default");
    let path = write_config(temp.path(), &text)?;
    let error = load_config(&path, ConfigOverrides::default())
        .err()
        .ok_or_else(|| anyhow!("accepted duplicate event_id"))?
        .to_string();
    assert!(error.contains("default") && error.contains("aux") && error.contains("event-default"));
    Ok(())
}

#[test]
fn config_cli_overrides_watch_dir_and_endpoint() -> Result<()> {
    let temp = TempDir::new()?;
    let watch_dir = temp.path().join("watch");
    let override_watch_dir = temp.path().join("override");
    let token = write_token(temp.path(), "default.token", "secret-token")?;
    let config_path = write_config(temp.path(), &config_text(&watch_dir, &token, None))?;

    let config = load_config(
        &config_path,
        ConfigOverrides {
            watch_dir: Some(override_watch_dir.clone()),
            endpoint: Some("https://override.example.test".to_owned()),
        },
    )?;

    assert_eq!(config.watch_dir, override_watch_dir);
    assert_eq!(config.endpoint, "https://override.example.test");
    Ok(())
}

#[test]
fn config_loads_two_targets_and_routes_dropfile_to_matching_target() -> Result<()> {
    let temp = TempDir::new()?;
    let watch_dir = temp.path().join("watch");
    let default_token = write_token(temp.path(), "default.token", "default-secret")?;
    let aux_token = write_token(temp.path(), "aux.token", "aux-secret")?;
    let config_path = write_config(
        temp.path(),
        &config_text(&watch_dir, &default_token, Some(&aux_token)),
    )?;
    fs::create_dir(&watch_dir)?;
    let drop_path = watch_dir.join("aux.json");
    fs::write(&drop_path, dropfile("aux", "Aux Track"))?;

    let config = load_config(&config_path, ConfigOverrides::default())?;
    let targets = config
        .targets
        .iter()
        .map(|target| target.watch_target())
        .collect();
    let mut watcher = DropWatcher::new_targets(targets);

    let payload = one_payload(watcher.process_event(DropEvent {
        kind: DropEventKind::Upsert,
        path: drop_path.clone(),
    })?)?;

    assert_eq!(payload["title"], "Alice - Aux Track");
    assert_eq!(payload["eventGuid"], "event-aux");
    Ok(())
}

#[test]
fn config_target_fallback_table_is_load_error_naming_adr() -> Result<()> {
    let temp = TempDir::new()?;
    let watch_dir = temp.path().join("watch");
    let token = write_token(temp.path(), "default.token", "secret-token")?;
    let text = format!(
        r#"
watch_dir = "{}"
endpoint = "https://api.example.test"

[[target]]
name = "default"
event_id = "event-default"
token_file = "{}"

  [target.fallback]
  title = "Station"
"#,
        watch_dir.display(),
        token.display()
    );
    let config_path = write_config(temp.path(), &text)?;

    let error = load_config(&config_path, ConfigOverrides::default()).err();

    assert!(error.is_some_and(|error| {
        let message = error.to_string();
        message.contains("ADR 0029")
            && message.contains("[target.fallback]")
            && message.contains("target default")
    }));
    Ok(())
}

#[test]
fn config_missing_token_file_is_error_naming_path() -> Result<()> {
    let temp = TempDir::new()?;
    let watch_dir = temp.path().join("watch");
    let token = temp.path().join("missing.token");
    let config_path = write_config(temp.path(), &config_text(&watch_dir, &token, None))?;

    let error = load_config(&config_path, ConfigOverrides::default()).err();

    assert!(error.is_some_and(|error| error.to_string().contains(&token.display().to_string())));
    Ok(())
}

#[test]
fn config_empty_token_file_is_error() -> Result<()> {
    let temp = TempDir::new()?;
    let watch_dir = temp.path().join("watch");
    let token = write_token(temp.path(), "default.token", "\n\t")?;
    let config_path = write_config(temp.path(), &config_text(&watch_dir, &token, None))?;

    let error = load_config(&config_path, ConfigOverrides::default()).err();

    assert!(error.is_some_and(|error| {
        error
            .to_string()
            .contains(&format!("token file {} is empty", token.display()))
    }));
    Ok(())
}

#[test]
fn config_placeholder_event_id_is_error() -> Result<()> {
    let temp = TempDir::new()?;
    let watch_dir = temp.path().join("watch");
    let token = write_token(temp.path(), "default.token", "secret-token")?;
    let text = config_text(&watch_dir, &token, None).replace(
        "event_id = \"event-default\"",
        "event_id = \"replace-with-provisioned-event-guid\"",
    );
    let config_path = write_config(temp.path(), &text)?;

    let error = load_config(&config_path, ConfigOverrides::default()).err();

    assert!(error.is_some_and(|error| {
        error
            .to_string()
            .contains("target default event_id is still an example placeholder")
    }));
    Ok(())
}

#[cfg(unix)]
#[test]
fn config_permissive_token_file_is_rejected() -> Result<()> {
    use std::os::unix::fs::PermissionsExt;

    let temp = TempDir::new()?;
    let watch_dir = temp.path().join("watch");
    let token = write_token(temp.path(), "default.token", "secret-token")?;
    fs::set_permissions(&token, fs::Permissions::from_mode(0o644))?;
    let config_path = write_config(temp.path(), &config_text(&watch_dir, &token, None))?;

    let error = load_config(&config_path, ConfigOverrides::default()).unwrap_err();
    let message = format!("{error:#}");
    assert!(message.contains(&token.display().to_string()));
    assert!(message.contains("chmod 0600"));
    Ok(())
}

#[test]
fn config_duplicate_target_names_are_error() -> Result<()> {
    let temp = TempDir::new()?;
    let watch_dir = temp.path().join("watch");
    let default_token = write_token(temp.path(), "default.token", "default-secret")?;
    let aux_token = write_token(temp.path(), "aux.token", "aux-secret")?;
    let mut text = config_text(&watch_dir, &default_token, Some(&aux_token));
    text = text.replace("name = \"aux\"", "name = \"default\"");
    let config_path = write_config(temp.path(), &text)?;

    let error = load_config(&config_path, ConfigOverrides::default()).err();

    assert!(error.is_some_and(|error| error.to_string().contains("duplicate target name default")));
    Ok(())
}

#[test]
fn config_unknown_dropfile_target_is_skipped() -> Result<()> {
    let temp = TempDir::new()?;
    let watch_dir = temp.path().join("watch");
    let token = write_token(temp.path(), "default.token", "secret-token")?;
    let config_path = write_config(temp.path(), &config_text(&watch_dir, &token, None))?;
    fs::create_dir(&watch_dir)?;
    let drop_path = watch_dir.join("unknown.json");
    fs::write(&drop_path, dropfile("unknown", "Unknown Track"))?;

    let config = load_config(&config_path, ConfigOverrides::default())?;
    let targets = config
        .targets
        .iter()
        .map(|target| target.watch_target())
        .collect();
    let mut watcher = DropWatcher::new_targets(targets);

    let payloads = watcher.process_event(DropEvent {
        kind: DropEventKind::Upsert,
        path: drop_path.clone(),
    })?;

    assert!(payloads.is_empty());
    Ok(())
}

/// Inserts a `stream_delay_secs` line into the default target block.
fn config_text_with_delay(watch_dir: &Path, token: &Path, literal: &str) -> String {
    config_text(watch_dir, token, None).replace(
        "event_id = \"event-default\"",
        &format!("event_id = \"event-default\"\nstream_delay_secs = {literal}"),
    )
}

fn delay_error(literal: &str) -> Result<String> {
    let temp = TempDir::new()?;
    let watch_dir = temp.path().join("watch");
    let token = write_token(temp.path(), "default.token", "secret-token")?;
    let config_path = write_config(
        temp.path(),
        &config_text_with_delay(&watch_dir, &token, literal),
    )?;

    let error = load_config(&config_path, ConfigOverrides::default())
        .err()
        .ok_or_else(|| anyhow!("expected stream_delay_secs {literal} to be rejected"))?;
    Ok(format!("{error:#}"))
}

#[test]
fn config_stream_delay_defaults_to_zero() -> Result<()> {
    let temp = TempDir::new()?;
    let watch_dir = temp.path().join("watch");
    let token = write_token(temp.path(), "default.token", "secret-token")?;
    let config_path = write_config(temp.path(), &config_text(&watch_dir, &token, None))?;

    let config = load_config(&config_path, ConfigOverrides::default())?;

    assert_eq!(config.targets[0].stream_delay, Duration::ZERO);
    Ok(())
}

#[test]
fn config_stream_delay_resolves_fractional_seconds() -> Result<()> {
    let temp = TempDir::new()?;
    let watch_dir = temp.path().join("watch");
    let token = write_token(temp.path(), "default.token", "secret-token")?;
    let config_path = write_config(
        temp.path(),
        &config_text_with_delay(&watch_dir, &token, "12.5"),
    )?;

    let config = load_config(&config_path, ConfigOverrides::default())?;

    assert_eq!(
        config.targets[0].stream_delay,
        Duration::from_millis(12_500)
    );
    Ok(())
}

#[test]
fn config_negative_stream_delay_is_error_naming_target() -> Result<()> {
    assert!(
        delay_error("-1.0")?.contains("target default stream_delay_secs must not be negative"),
        "error should name the target and the field"
    );
    Ok(())
}

#[test]
fn config_non_finite_stream_delay_is_error() -> Result<()> {
    assert!(
        delay_error("nan")?.contains("target default stream_delay_secs must be a finite number")
    );
    assert!(
        delay_error("inf")?.contains("target default stream_delay_secs must be a finite number")
    );
    Ok(())
}

#[test]
fn config_stream_delay_above_the_ceiling_is_error() -> Result<()> {
    // A millisecond value typed into a seconds field is the mistake this
    // catches: it would park every payload well past the end of the show.
    assert!(delay_error("12000")?.contains("exceeds the 300 second maximum"));
    Ok(())
}

fn icecast_config_text(watch_dir: &Path, token: &Path, fields: &str) -> String {
    config_text(watch_dir, token, None).replace(
        "event_id = \"event-default\"",
        &format!("event_id = \"event-default\"\n{fields}"),
    )
}

#[test]
fn config_icecast_delay_calculates_exact_delay_and_listener_floor() -> Result<()> {
    let temp = TempDir::new()?;
    let watch_dir = temp.path().join("watch");
    let token = write_token(temp.path(), "default.token", "secret-token")?;
    let text = icecast_config_text(
        &watch_dir,
        &token,
        "icecast_burst_bytes = 65535\nstream_bitrate_kbps = 192",
    );
    let config_path = write_config(temp.path(), &text)?;

    let config = load_config(&config_path, ConfigOverrides::default())?;
    assert_eq!(config.targets[0].listener_delay_secs, 2);
    assert_eq!(
        config.targets[0].stream_delay,
        Duration::from_nanos(2_730_625_000)
    );
    let listed = list_config_targets(&config_path)?;
    assert_eq!(listed[0].listener_delay_secs, 2);

    let fractional = icecast_config_text(
        &watch_dir,
        &token,
        "icecast_burst_bytes = 71760\nstream_bitrate_kbps = 192",
    );
    let fractional_path = write_config(temp.path(), &fractional)?;
    let fractional_config = load_config(&fractional_path, ConfigOverrides::default())?;
    assert_eq!(fractional_config.targets[0].listener_delay_secs, 2);
    assert_eq!(
        fractional_config.targets[0].stream_delay,
        Duration::from_nanos(2_990_000_000)
    );
    Ok(())
}

#[test]
fn config_stream_delay_secs_keeps_the_half_up_rounding() -> Result<()> {
    let temp = TempDir::new()?;
    let watch_dir = temp.path().join("watch");
    let token = write_token(temp.path(), "default.token", "secret-token")?;
    let text = icecast_config_text(&watch_dir, &token, "stream_delay_secs = 2.5");
    let config_path = write_config(temp.path(), &text)?;

    let config = load_config(&config_path, ConfigOverrides::default())?;
    assert_eq!(config.targets[0].listener_delay_secs, 3);
    Ok(())
}

#[test]
fn config_icecast_delay_rejects_invalid_forms_and_values() -> Result<()> {
    let temp = TempDir::new()?;
    let watch_dir = temp.path().join("watch");
    let token = write_token(temp.path(), "default.token", "secret-token")?;
    for (fields, expected) in [
        ("icecast_burst_bytes = 65535", "ADR 0037"),
        (
            "icecast_burst_bytes = 65535\nstream_bitrate_kbps = 192\nstream_delay_secs = 1",
            "one delay form",
        ),
        (
            "icecast_burst_bytes = 0\nstream_bitrate_kbps = 192",
            "must be positive",
        ),
        (
            "icecast_burst_bytes = 7200001\nstream_bitrate_kbps = 192",
            "exceeds the 300 second maximum",
        ),
        (
            "icecast_burst_bytes = -1\nstream_bitrate_kbps = 192",
            "must be positive",
        ),
    ] {
        let path = write_config(
            temp.path(),
            &icecast_config_text(&watch_dir, &token, fields),
        )?;
        let error = load_config(&path, ConfigOverrides::default())
            .expect_err("invalid Icecast delay must fail");
        assert!(format!("{error:#}").contains(expected), "{error:#}");
    }
    Ok(())
}

#[test]
fn target_add_replace_rejects_two_delay_forms_without_writing() -> Result<()> {
    let temp = TempDir::new()?;
    let watch_dir = temp.path().join("watch");
    let old_token = write_token(temp.path(), "default.token", "old-secret")?;
    let new_token = write_token(temp.path(), "new.token", "new-secret")?;
    let original = icecast_config_text(
        &watch_dir,
        &old_token,
        "icecast_burst_bytes = 65535\nstream_bitrate_kbps = 192",
    );
    let config_path = write_config(temp.path(), &original)?;
    let mut edit = target_edit("default", "event-new", &new_token);
    edit.stream_delay_secs = Some(1.0);

    let error = add_target_to_config(&config_path, &edit, true)
        .expect_err("replace must reject both delay forms");

    assert!(format!("{error:#}").contains("ADR 0037"));
    assert_eq!(fs::read_to_string(config_path)?, original);
    Ok(())
}

/// Inserts a top-level `show_log_retention_days` line after `endpoint`.
fn config_text_with_show_log_retention_days(
    watch_dir: &Path,
    token: &Path,
    literal: &str,
) -> String {
    config_text(watch_dir, token, None).replace(
        "endpoint = \"https://api.example.test\"",
        &format!("endpoint = \"https://api.example.test\"\nshow_log_retention_days = {literal}"),
    )
}

fn show_log_retention_days_error(literal: &str) -> Result<String> {
    let temp = TempDir::new()?;
    let watch_dir = temp.path().join("watch");
    let token = write_token(temp.path(), "default.token", "secret-token")?;
    let config_path = write_config(
        temp.path(),
        &config_text_with_show_log_retention_days(&watch_dir, &token, literal),
    )?;

    let error = load_config(&config_path, ConfigOverrides::default())
        .err()
        .ok_or_else(|| anyhow!("expected show_log_retention_days {literal} to be rejected"))?;
    Ok(format!("{error:#}"))
}

#[test]
fn config_with_no_show_log_retention_days_gives_365() -> Result<()> {
    let temp = TempDir::new()?;
    let watch_dir = temp.path().join("watch");
    let token = write_token(temp.path(), "default.token", "secret-token")?;
    let config_path = write_config(temp.path(), &config_text(&watch_dir, &token, None))?;

    let config = load_config(&config_path, ConfigOverrides::default())?;

    assert_eq!(config.show_log_retention_days, 365);
    Ok(())
}

#[test]
fn config_show_log_retention_days_resolves_a_configured_value() -> Result<()> {
    let temp = TempDir::new()?;
    let watch_dir = temp.path().join("watch");
    let token = write_token(temp.path(), "default.token", "secret-token")?;
    let config_path = write_config(
        temp.path(),
        &config_text_with_show_log_retention_days(&watch_dir, &token, "30"),
    )?;

    let config = load_config(&config_path, ConfigOverrides::default())?;

    assert_eq!(config.show_log_retention_days, 30);
    Ok(())
}

#[test]
fn config_show_log_retention_days_zero_or_less_is_error_naming_the_key() -> Result<()> {
    assert!(show_log_retention_days_error("0")?.contains("show_log_retention_days"));
    assert!(show_log_retention_days_error("-1")?.contains("show_log_retention_days"));
    Ok(())
}

/// Inserts a top-level `show_log` line after `endpoint`.
fn config_text_with_show_log(watch_dir: &Path, token: &Path, literal: &str) -> String {
    config_text(watch_dir, token, None).replace(
        "endpoint = \"https://api.example.test\"",
        &format!("endpoint = \"https://api.example.test\"\nshow_log = {literal}"),
    )
}

#[test]
fn config_with_no_show_log_gives_true() -> Result<()> {
    let temp = TempDir::new()?;
    let watch_dir = temp.path().join("watch");
    let token = write_token(temp.path(), "default.token", "secret-token")?;
    let config_path = write_config(temp.path(), &config_text(&watch_dir, &token, None))?;

    let config = load_config(&config_path, ConfigOverrides::default())?;

    assert!(config.show_log);
    Ok(())
}

#[test]
fn config_show_log_false_gives_false() -> Result<()> {
    let temp = TempDir::new()?;
    let watch_dir = temp.path().join("watch");
    let token = write_token(temp.path(), "default.token", "secret-token")?;
    let config_path = write_config(
        temp.path(),
        &config_text_with_show_log(&watch_dir, &token, "false"),
    )?;

    let config = load_config(&config_path, ConfigOverrides::default())?;

    assert!(!config.show_log);
    Ok(())
}

#[test]
fn config_show_log_not_a_boolean_is_error_naming_the_key() -> Result<()> {
    let temp = TempDir::new()?;
    let watch_dir = temp.path().join("watch");
    let token = write_token(temp.path(), "default.token", "secret-token")?;
    let config_path = write_config(
        temp.path(),
        &config_text_with_show_log(&watch_dir, &token, "\"no\""),
    )?;

    let error = load_config(&config_path, ConfigOverrides::default())
        .err()
        .ok_or_else(|| anyhow!("expected show_log \"no\" to be rejected"))?;

    assert!(format!("{error:#}").contains("show_log"));
    Ok(())
}

#[test]
fn target_add_keeps_the_show_log_false_line() -> Result<()> {
    let temp = TempDir::new()?;
    let watch_dir = temp.path().join("watch");
    let default_token = write_token(temp.path(), "default.token", "default-secret")?;
    let aux_token = write_token(temp.path(), "aux.token", "aux-secret")?;
    let config_path = write_config(
        temp.path(),
        &config_text_with_show_log(&watch_dir, &default_token, "false"),
    )?;

    add_target_to_config(
        &config_path,
        &target_edit("aux", "event-aux", &aux_token),
        false,
    )?;

    let text = fs::read_to_string(&config_path)?;
    let config = load_config(&config_path, ConfigOverrides::default())?;

    assert!(text.contains("show_log = false"));
    assert!(!config.show_log);
    assert_eq!(config.targets.len(), 2);
    Ok(())
}

#[test]
fn template_unit_declares_state_directory_and_the_state_dir_flag() -> Result<()> {
    let unit_path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("systemd/musicindex-live-publisher@.service");
    let text = fs::read_to_string(unit_path)?;

    assert!(text.contains("StateDirectory=musicindex-live-publisher/%i"));
    assert!(text.contains("--state-dir %S/musicindex-live-publisher/%i"));
    Ok(())
}

fn config_text_with_display_dir(watch_dir: &Path, token: &Path, display_dir: &Path) -> String {
    format!(
        "{}display_dir = \"{}\"\n",
        config_text(watch_dir, token, None),
        display_dir.display()
    )
}

#[test]
fn config_loads_an_optional_display_dir() -> Result<()> {
    let temp = TempDir::new()?;
    let watch_dir = temp.path().join("watch");
    let display_dir = temp.path().join("display");
    let token = write_token(temp.path(), "default.token", "secret-token")?;
    let config_path = write_config(
        temp.path(),
        &config_text_with_display_dir(&watch_dir, &token, &display_dir),
    )?;

    let config = load_config(&config_path, ConfigOverrides::default())?;

    assert_eq!(
        config.targets[0].display_dir.as_deref(),
        Some(display_dir.as_path())
    );
    Ok(())
}

#[test]
fn config_without_display_dir_has_no_display_path() -> Result<()> {
    let temp = TempDir::new()?;
    let watch_dir = temp.path().join("watch");
    let token = write_token(temp.path(), "default.token", "secret-token")?;
    let config_path = write_config(temp.path(), &config_text(&watch_dir, &token, None))?;

    let config = load_config(&config_path, ConfigOverrides::default())?;

    assert_eq!(config.targets[0].display_dir, None);
    Ok(())
}

#[test]
fn config_display_dir_equal_to_watch_dir_is_error_naming_target() -> Result<()> {
    let temp = TempDir::new()?;
    let watch_dir = temp.path().join("watch");
    let token = write_token(temp.path(), "default.token", "secret-token")?;
    let config_path = write_config(
        temp.path(),
        &config_text_with_display_dir(&watch_dir, &token, &watch_dir),
    )?;

    let error = load_config(&config_path, ConfigOverrides::default())
        .expect_err("display_dir equal to watch_dir must be refused");

    let message = format!("{error:#}");
    assert!(message.contains("ADR 0008"), "{message}");
    assert!(message.contains("default"), "{message}");
    assert!(message.contains("display_dir"), "{message}");
    Ok(())
}

#[test]
fn config_display_dir_equal_to_the_watch_dir_override_is_error() -> Result<()> {
    let temp = TempDir::new()?;
    let watch_dir = temp.path().join("watch");
    let display_dir = temp.path().join("display");
    let token = write_token(temp.path(), "default.token", "secret-token")?;
    let config_path = write_config(
        temp.path(),
        &config_text_with_display_dir(&watch_dir, &token, &display_dir),
    )?;

    let result = load_config(
        &config_path,
        ConfigOverrides {
            watch_dir: Some(display_dir),
            endpoint: None,
        },
    );

    assert!(result.is_err_and(|error| format!("{error:#}").contains("ADR 0008")));
    Ok(())
}

#[cfg(unix)]
#[test]
fn config_display_dir_equal_to_watch_dir_after_canonicalization_is_error() -> Result<()> {
    let temp = TempDir::new()?;
    let watch_dir = temp.path().join("watch");
    fs::create_dir(&watch_dir)?;
    let link = temp.path().join("link-to-watch");
    std::os::unix::fs::symlink(&watch_dir, &link)?;
    let token = write_token(temp.path(), "default.token", "secret-token")?;
    let config_path = write_config(
        temp.path(),
        &config_text_with_display_dir(&watch_dir, &token, &link),
    )?;

    let result = load_config(&config_path, ConfigOverrides::default());

    assert!(result.is_err_and(|error| format!("{error:#}").contains("ADR 0008")));
    Ok(())
}

#[test]
fn config_target_debug_with_display_dir_redacts_the_token() -> Result<()> {
    let temp = TempDir::new()?;
    let watch_dir = temp.path().join("watch");
    let display_dir = temp.path().join("display");
    let token = write_token(temp.path(), "default.token", "secret-token")?;
    let config_path = write_config(
        temp.path(),
        &config_text_with_display_dir(&watch_dir, &token, &display_dir),
    )?;

    let config = load_config(&config_path, ConfigOverrides::default())?;
    let rendered = format!("{config:?}");

    assert!(rendered.contains("display_dir"));
    assert!(!rendered.contains("secret-token"));
    Ok(())
}

// ADR 0016 §One Instance For Each Event. Each test below makes the layout
// `<tmp>/musicindex-live-publisher/<instance>/config.toml`.

#[test]
fn target_add_is_refused_when_a_different_instance_holds_the_event() -> Result<()> {
    let temp = TempDir::new()?;
    let root = temp.path().join("musicindex-live-publisher");
    write_instance_config(&root, "b", &other_instance_text("event-x"))?;
    let watch_dir = temp.path().join("watch");
    let token = write_token(temp.path(), "default.token", "secret-token")?;
    let config_a = write_instance_config(&root, "a", &config_text(&watch_dir, &token, None))?;
    let original = fs::read_to_string(&config_a)?;

    let error = add_target_to_config(&config_a, &target_edit("aux", "event-x", &token), false)
        .err()
        .ok_or_else(|| anyhow!("expected an ADR 0016 event ownership error"))?;

    let message = error.to_string();
    assert!(message.contains("ADR 0016"), "{message}");
    assert!(message.contains("event-x"), "{message}");
    assert!(message.contains("belongs to instance b"), "{message}");
    assert!(message.contains("Instance a cannot use it"), "{message}");
    assert_eq!(fs::read_to_string(&config_a)?, original);
    Ok(())
}

#[test]
fn target_add_succeeds_when_a_different_instance_holds_a_different_event() -> Result<()> {
    let temp = TempDir::new()?;
    let root = temp.path().join("musicindex-live-publisher");
    write_instance_config(&root, "b", &other_instance_text("event-y"))?;
    let watch_dir = temp.path().join("watch");
    let token = write_token(temp.path(), "default.token", "secret-token")?;
    let config_a = write_instance_config(&root, "a", &config_text(&watch_dir, &token, None))?;

    add_target_to_config(&config_a, &target_edit("aux", "event-x", &token), false)?;

    let config = load_config(&config_a, ConfigOverrides::default())?;
    assert_eq!(config.targets.len(), 2);
    Ok(())
}

#[test]
fn target_add_replace_does_not_count_its_own_instance() -> Result<()> {
    let temp = TempDir::new()?;
    let root = temp.path().join("musicindex-live-publisher");
    let watch_dir = temp.path().join("watch");
    let token = write_token(temp.path(), "default.token", "secret-token")?;
    // `config_text`'s own "default" target already holds "event-default".
    let config_a = write_instance_config(&root, "a", &config_text(&watch_dir, &token, None))?;

    add_target_to_config(
        &config_a,
        &target_edit("default", "event-default", &token),
        true,
    )?;

    let config = load_config(&config_a, ConfigOverrides::default())?;
    assert_eq!(config.targets[0].event_id, "event-default");
    Ok(())
}

#[test]
fn target_add_is_refused_against_an_event_with_surrounding_spaces() -> Result<()> {
    let temp = TempDir::new()?;
    let root = temp.path().join("musicindex-live-publisher");
    write_instance_config(&root, "b", &other_instance_text(" X "))?;
    let watch_dir = temp.path().join("watch");
    let token = write_token(temp.path(), "default.token", "secret-token")?;
    let config_a = write_instance_config(&root, "a", &config_text(&watch_dir, &token, None))?;

    let error = add_target_to_config(&config_a, &target_edit("aux", "X", &token), false)
        .err()
        .ok_or_else(|| anyhow!("expected an ADR 0016 event ownership error"))?;

    assert!(error.to_string().contains("belongs to instance b"));
    Ok(())
}

#[test]
fn target_add_succeeds_against_an_event_that_differs_only_by_case() -> Result<()> {
    let temp = TempDir::new()?;
    let root = temp.path().join("musicindex-live-publisher");
    write_instance_config(&root, "b", &other_instance_text("x"))?;
    let watch_dir = temp.path().join("watch");
    let token = write_token(temp.path(), "default.token", "secret-token")?;
    let config_a = write_instance_config(&root, "a", &config_text(&watch_dir, &token, None))?;

    add_target_to_config(&config_a, &target_edit("aux", "X", &token), false)?;

    let config = load_config(&config_a, ConfigOverrides::default())?;
    assert_eq!(config.targets.len(), 2);
    Ok(())
}

#[test]
fn target_add_succeeds_when_another_instance_configuration_does_not_parse() -> Result<()> {
    let temp = TempDir::new()?;
    let root = temp.path().join("musicindex-live-publisher");
    write_instance_config(&root, "b", "event_id = \"unterminated")?;
    let watch_dir = temp.path().join("watch");
    let token = write_token(temp.path(), "default.token", "secret-token")?;
    let config_a = write_instance_config(&root, "a", &config_text(&watch_dir, &token, None))?;

    add_target_to_config(&config_a, &target_edit("aux", "event-x", &token), false)?;

    let config = load_config(&config_a, ConfigOverrides::default())?;
    assert_eq!(config.targets.len(), 2);
    Ok(())
}

#[test]
fn target_add_ignores_a_sibling_directory_with_no_config_toml() -> Result<()> {
    let temp = TempDir::new()?;
    let root = temp.path().join("musicindex-live-publisher");
    fs::create_dir_all(root.join("c"))?;
    let watch_dir = temp.path().join("watch");
    let token = write_token(temp.path(), "default.token", "secret-token")?;
    let config_a = write_instance_config(&root, "a", &config_text(&watch_dir, &token, None))?;

    add_target_to_config(&config_a, &target_edit("aux", "event-x", &token), false)?;

    let config = load_config(&config_a, ConfigOverrides::default())?;
    assert_eq!(config.targets.len(), 2);
    Ok(())
}

#[test]
fn target_add_at_a_path_with_no_instance_layout_skips_the_check() -> Result<()> {
    let temp = TempDir::new()?;
    // `temp.path()` is not named `musicindex-live-publisher`, so neither
    // `config_a` below nor this sibling has an instance layout.
    write_instance_config(temp.path(), "b", &other_instance_text("event-x"))?;
    let watch_dir = temp.path().join("watch");
    let token = write_token(temp.path(), "default.token", "secret-token")?;
    let config_a = write_config(temp.path(), &config_text(&watch_dir, &token, None))?;

    add_target_to_config(&config_a, &target_edit("aux", "event-x", &token), false)?;

    let config = load_config(&config_a, ConfigOverrides::default())?;
    assert_eq!(config.targets.len(), 2);
    Ok(())
}

#[test]
fn startup_exits_with_an_error_naming_both_instances_when_a_different_instance_holds_the_event()
-> Result<()> {
    let temp = TempDir::new()?;
    let root = temp.path().join("musicindex-live-publisher");
    write_instance_config(&root, "b", &other_instance_text("event-x"))?;
    let watch_dir = temp.path().join("watch");
    let token = write_token(temp.path(), "default.token", "secret-token")?;
    let text = config_text(&watch_dir, &token, None).replace("event-default", "event-x");
    let config_a = write_instance_config(&root, "a", &text)?;

    let output = publisher_command()
        .arg("--dry-run")
        .arg("--config")
        .arg(&config_a)
        .output()?;

    assert!(
        !output.status.success(),
        "startup must exit with an error when a different instance holds the event"
    );
    let stderr = String::from_utf8(output.stderr)?;
    assert!(stderr.contains("ADR 0016"), "{stderr}");
    assert!(stderr.contains("belongs to instance b"), "{stderr}");
    assert!(stderr.contains("Instance a cannot use it"), "{stderr}");
    Ok(())
}

#[test]
fn studio_leftovers_lists_items_in_order_without_changing_files() -> Result<()> {
    let temp = TempDir::new()?;
    let token = write_token(temp.path(), "default.token", "secret")?;
    let text = config_text(temp.path(), &token, Some(&token)).replace(
        "# default target comment",
        "studio_live_item_guid = 'live-a'",
    );
    let text = format!("{text}studio_live_item_guid = 'live-b'\n[studio]\norigin = ' '\n");
    let path = write_config(temp.path(), &text)?;
    let key = temp.path().join("studio/studio.key");
    fs::create_dir_all(key.parent().unwrap())?;
    fs::write(&key, "old secret")?;
    let state = temp.path().join("state");
    fs::create_dir(&state)?;
    let status = state.join("studio.json");
    fs::write(&status, "old status")?;

    assert_eq!(
        musicindex_live_publisher::config::studio_leftovers(&path, Some(&state))?,
        vec![
            "[studio]".to_owned(),
            "studio_live_item_guid (target default)".to_owned(),
            "studio_live_item_guid (target aux)".to_owned(),
            key.display().to_string(),
            status.display().to_string(),
        ]
    );
    assert_eq!(
        load_config(&path, ConfigOverrides::default())?
            .targets
            .len(),
        2
    );
    assert_eq!(fs::read_to_string(&path)?, text);
    assert_eq!(fs::read_to_string(&key)?, "old secret");
    assert_eq!(fs::read_to_string(&status)?, "old status");
    assert_eq!(
        musicindex_live_publisher::config::studio_leftovers(&path, None)?.len(),
        4
    );
    Ok(())
}

#[test]
fn studio_leftovers_clean_configuration_has_no_items() -> Result<()> {
    let temp = TempDir::new()?;
    let path = write_config(
        temp.path(),
        &config_text(temp.path(), Path::new("missing"), None),
    )?;
    assert!(musicindex_live_publisher::config::studio_leftovers(&path, None)?.is_empty());
    assert!(
        musicindex_live_publisher::config::studio_leftovers(&path, Some(temp.path()))?.is_empty()
    );
    Ok(())
}

#[test]
fn studio_leftovers_ignores_old_values_of_any_type() -> Result<()> {
    let temp = TempDir::new()?;
    let token = write_token(temp.path(), "default.token", "secret")?;
    for (studio, guid) in [("{ origin = ' ' }", "' '"), ("42", "false")] {
        let text = format!(
            "studio = {studio}\n{}studio_live_item_guid = {guid}\n",
            config_text(temp.path(), &token, None)
        );
        let path = write_config(temp.path(), &text)?;
        load_config(&path, ConfigOverrides::default())?;
        assert_eq!(
            musicindex_live_publisher::config::studio_leftovers(&path, None)?.len(),
            2
        );
    }
    Ok(())
}

#[test]
fn studio_leftovers_reports_read_and_parse_errors() -> Result<()> {
    let temp = TempDir::new()?;
    let path = temp.path().join("config.toml");
    assert!(musicindex_live_publisher::config::studio_leftovers(&path, None).is_err());
    fs::write(&path, "invalid = [")?;
    assert!(musicindex_live_publisher::config::studio_leftovers(&path, None).is_err());
    Ok(())
}

#[test]
fn studio_leftovers_config_show_omits_old_settings_and_does_not_read_key() -> Result<()> {
    let temp = TempDir::new()?;
    let text = format!(
        "{}studio_live_item_guid = 'live-a'\n[studio]\norigin = 'https://studio.example'\n",
        config_text(temp.path(), Path::new("missing.token"), None)
    );
    let path = write_config(temp.path(), &text)?;
    let key = temp.path().join("studio/studio.key");
    fs::create_dir_all(&key)?;
    for json in [false, true] {
        let mut command = publisher_command();
        command.args(["config", "show", "--config"]).arg(&path);
        if json {
            command.arg("--json");
        }
        let output = command.output()?;
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let text = String::from_utf8(output.stdout)?;
        assert!(!text.to_lowercase().contains("studio"), "{text}");
        if json {
            let value: Value = serde_json::from_str(&text)?;
            assert!(value.get("short_key").is_none());
        }
    }
    Ok(())
}

#[test]
fn studio_leftovers_removed_commands_use_normal_argument_errors() -> Result<()> {
    for json in [false, true] {
        let mut baseline = publisher_command();
        baseline.args(["target", "unknown"]);
        if json {
            baseline.arg("--json");
        }
        let expected = baseline.output()?;
        assert!(!expected.status.success());
        for args in [
            vec!["studio", "connect"],
            vec![
                "studio",
                "end",
                "--config",
                "X",
                "--state-dir",
                "Y",
                "--target",
                "Z",
            ],
            vec![
                "target", "studio", "--config", "X", "--target", "Z", "--clear",
            ],
        ] {
            let mut command = publisher_command();
            command.args(args);
            if json {
                command.arg("--json");
            }
            let output = command.output()?;
            assert_eq!(output.status.code(), expected.status.code());
            let output = format!(
                "{}{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
            assert!(!output.contains("\"code\""), "{output}");
        }
    }
    Ok(())
}

#[test]
fn studio_leftovers_target_replace_keeps_old_lines() -> Result<()> {
    let temp = TempDir::new()?;
    let token = write_token(temp.path(), "default.token", "secret")?;
    let old_line = "'studio_live_item_guid' = 'live-a' # keep this line\n";
    let text = format!(
        "{}{old_line}[studio]\norigin = 'https://studio.example'\n",
        config_text(temp.path(), &token, None)
    );
    let path = write_config(temp.path(), &text)?;
    let output = publisher_command()
        .args(["target", "add", "--config"])
        .arg(&path)
        .args([
            "--name",
            "default",
            "--event-id",
            "new-event",
            "--token-file",
        ])
        .arg(&token)
        .arg("--replace")
        .output()?;
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        fs::read_to_string(&path)?,
        text.replace("event-default", "new-event")
    );
    Ok(())
}

#[test]
fn studio_leftovers_dry_run_warns_once_and_clean_start_does_not_warn() -> Result<()> {
    use std::process::Stdio;
    use std::time::Instant;

    for old_settings in [false, true] {
        let temp = TempDir::new()?;
        let watch = temp.path().join("watch");
        fs::create_dir(&watch)?;
        let token = write_token(temp.path(), "default.token", "secret")?;
        let mut text = config_text(&watch, &token, None);
        let key = temp.path().join("studio/studio.key");
        let status = temp.path().join("studio.json");
        if old_settings {
            text.push_str("studio_live_item_guid = 'live-a'\n[studio]\norigin = 'old'\n");
            fs::create_dir(key.parent().unwrap())?;
            fs::write(&key, "old secret")?;
            fs::write(&status, "old status")?;
        }
        let path = write_config(temp.path(), &text)?;
        let log_path = temp.path().join("stderr.log");
        let log = fs::File::create(&log_path)?;
        let mut child = publisher_command()
            .arg("--config")
            .arg(&path)
            .arg("--state-dir")
            .arg(temp.path())
            .arg("--dry-run")
            .env("RUST_LOG", "info")
            .env("NO_COLOR", "1")
            .stdout(Stdio::null())
            .stderr(log)
            .spawn()?;
        let deadline = Instant::now() + Duration::from_secs(10);
        let log = loop {
            let log = fs::read_to_string(&log_path);
            if log
                .as_ref()
                .is_ok_and(|log| log.contains("probed producer lock at startup"))
                || Instant::now() >= deadline
            {
                break log;
            }
            thread::sleep(Duration::from_millis(20));
        };
        let _ = child.kill();
        child.wait()?;
        let log = log?;
        assert!(log.contains("probed producer lock at startup"), "{log}");
        let warnings: Vec<_> = log
            .lines()
            .filter(|line| line.contains("ADR 0049"))
            .collect();
        assert_eq!(warnings.len(), usize::from(old_settings), "{log}");
        if old_settings {
            for item in [
                "[studio]",
                "studio_live_item_guid (target default)",
                &key.display().to_string(),
                &status.display().to_string(),
            ] {
                assert!(warnings[0].contains(item), "{log}");
            }
            assert!(!log.contains("old secret"));
            assert_eq!(fs::read_to_string(&key)?, "old secret");
            assert_eq!(fs::read_to_string(&status)?, "old status");
        }
        assert_eq!(fs::read_to_string(&path)?, text);
    }
    Ok(())
}

#[cfg(unix)]
#[test]
fn config_symbolic_link_token_file_is_rejected() -> Result<()> {
    let temp = TempDir::new()?;
    let token = write_token(temp.path(), "default.token", "secret-token")?;
    let link = temp.path().join("link.token");
    std::os::unix::fs::symlink(&token, &link)?;
    let config_path = write_config(
        temp.path(),
        &config_text(&temp.path().join("watch"), &link, None),
    )?;
    let error = load_config(&config_path, ConfigOverrides::default()).unwrap_err();
    let message = format!("{error:#}");
    assert!(message.contains(&link.display().to_string()));
    assert!(message.contains("chmod 0600"));
    assert!(!message.contains("secret-token"));
    Ok(())
}

#[test]
fn config_oversized_token_file_is_rejected() -> Result<()> {
    let temp = TempDir::new()?;
    let token = write_token(temp.path(), "default.token", &"x".repeat(4097))?;
    let config_path = write_config(
        temp.path(),
        &config_text(&temp.path().join("watch"), &token, None),
    )?;
    let error = load_config(&config_path, ConfigOverrides::default()).unwrap_err();
    let message = format!("{error:#}");
    assert!(message.contains(&token.display().to_string()));
    assert!(message.contains("chmod 0600"));
    assert!(message.contains("4096"));
    Ok(())
}

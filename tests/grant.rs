// The grant command checks Unix modes and the cases use Unix symlinks.
// Portable grant cases need the Windows file permission rule first.
#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Output};

use anyhow::Result;
use serde_json::{Value, json};
use tempfile::TempDir;

#[expect(
    dead_code,
    reason = "The publish tests use the other stub fields and methods."
)]
#[path = "common/relay_stub.rs"]
mod relay_stub;
use relay_stub::{StubResponse, StubServer};

const SECRET: &str = "private-grant-token";
const PRIMARY: &str = "primary-event-token";

struct Fixture {
    temp: TempDir,
    relay: StubServer,
    config: PathBuf,
    out: PathBuf,
}

impl Fixture {
    fn new(status: u16, body: Value) -> Result<Self> {
        let relay = StubServer::start(vec![StubResponse {
            status,
            body: body.to_string(),
        }])?;
        let temp = TempDir::new()?;
        fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o700))?;
        let token = temp.path().join("primary.token");
        musicindex_live_publisher::write_token_file(&token, PRIMARY)?;
        let config = temp.path().join("config.toml");
        fs::write(
            &config,
            format!(
                "endpoint = {:?}\nwatch_dir = {:?}\n[[target]]\nname = \"default\"\nevent_id = \"event\"\ntoken_file = {:?}\ndead_block_title = \"Station end\"\ndead_block_image = \"https://example.org/end.png\"\n",
                relay.endpoint,
                temp.path().join("drop"),
                token
            ),
        )?;
        let out = temp.path().join("grant.token");
        Ok(Self {
            temp,
            relay,
            config,
            out,
        })
    }

    fn run(&self, action: &str, extra: &[&str], json: bool) -> Result<Output> {
        let mut command = Command::new(env!("CARGO_BIN_EXE_musicindex-live-publisher"));
        command
            .args(["grant", action, "--config"])
            .arg(&self.config)
            .args(["--target", "default"]);
        if action == "issue" {
            command
                .args(["--label", "DJ Sam, Friday", "--out"])
                .arg(&self.out);
        }
        if action == "revoke" {
            command.args(["--grant", "grant-id"]);
        }
        if json {
            command.arg("--json");
        }
        let output = command.args(extra).output()?;
        for bytes in [&output.stdout, &output.stderr] {
            let text = String::from_utf8_lossy(bytes);
            assert!(!text.contains(SECRET));
            assert!(!text.contains(PRIMARY));
        }
        Ok(output)
    }
}

fn info() -> Value {
    json!({"grant_id": "grant-id", "label": "DJ Sam, Friday",
        "issued_at": "2026-12-14T18:00:00Z", "expires_at": null})
}

fn issued() -> Value {
    let mut value = info();
    value["token"] = SECRET.into();
    value["event_id"] = "event".into();
    value
}

#[test]
fn issue_writes_private_token_and_sends_dead_block() -> Result<()> {
    for expires in [false, true] {
        let fixture = Fixture::new(201, issued())?;
        let output = fixture.run(
            "issue",
            if expires { &["--expires", "4h"] } else { &[] },
            true,
        )?;
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let value: Value = serde_json::from_slice(&output.stdout)?;
        assert_eq!(
            value,
            json!({"target":"default", "event_id":"event", "grant_id":"grant-id",
            "label":"DJ Sam, Friday", "issued_at":"2026-12-14T18:00:00Z", "expires_at":null,
            "token_file":fixture.out})
        );
        assert_eq!(fs::read_to_string(&fixture.out)?, format!("{SECRET}\n"));
        assert_eq!(
            fs::metadata(&fixture.out)?.permissions().mode() & 0o777,
            0o600
        );
        let requests = fixture.relay.requests()?;
        assert_eq!(requests.len(), 1);
        let request = &requests[0];
        assert_eq!(request.method, "POST");
        assert_eq!(request.path, "/v1/liveitems/event/grants");
        assert_eq!(
            request.authorization.as_deref(),
            Some("Bearer primary-event-token")
        );
        assert_eq!(request.listener_delay_secs, None);
        assert_eq!(
            request.body.as_object().unwrap().len(),
            if expires { 3 } else { 2 }
        );
        assert_eq!(request.body["label"], "DJ Sam, Friday");
        assert_eq!(
            request.body.get("expires_in_secs").and_then(Value::as_u64),
            if expires { Some(14400) } else { None }
        );
        let block = &request.body["end_block"];
        assert_eq!(block["eventGuid"], "event");
        assert_eq!(block["title"], "Station end");
        assert_eq!(block["image"], "https://example.org/end.png");
        assert_eq!(
            uuid::Uuid::parse_str(block["blockGuid"].as_str().unwrap())?.get_version_num(),
            4
        );
        let destinations = block["value"]["destinations"].as_array().unwrap();
        assert_eq!(destinations.len(), 1);
        assert_eq!(destinations[0]["address"], "no-v4v-track@example.invalid");
    }
    Ok(())
}

#[test]
fn invalid_duration_sends_no_request() -> Result<()> {
    for duration in [
        "59",
        "31622401",
        "",
        "-60",
        "+60",
        "1.5h",
        "18446744073709551615d",
    ] {
        let fixture = Fixture::new(201, issued())?;
        let output = fixture.run("issue", &["--expires", duration], true)?;
        assert_eq!(output.status.code(), Some(1));
        assert!(serde_json::from_slice::<Value>(&output.stdout)?["error"].is_string());
        assert!(fixture.relay.requests()?.is_empty());
    }
    Ok(())
}

#[test]
fn unsafe_output_paths_send_no_request() -> Result<()> {
    for case in ["existing", "public", "symlink"] {
        let fixture = Fixture::new(201, issued())?;
        match case {
            "existing" => fs::write(&fixture.out, "old")?,
            "public" => {
                fs::set_permissions(fixture.temp.path(), fs::Permissions::from_mode(0o755))?
            }
            _ => std::os::unix::fs::symlink("missing", &fixture.out)?,
        }
        assert_eq!(fixture.run("issue", &[], true)?.status.code(), Some(4));
        assert!(fixture.relay.requests()?.is_empty());
        if case == "existing" {
            assert_eq!(fs::read_to_string(&fixture.out)?, "old");
        }
    }
    Ok(())
}

#[test]
fn missing_parent_directories_are_made_private() -> Result<()> {
    let mut fixture = Fixture::new(201, issued())?;
    fixture.out = fixture.temp.path().join("new/deeper/grant.token");
    let output = fixture.run("issue", &[], true)?;
    assert_eq!(output.status.code(), Some(0));
    for directory in ["new", "new/deeper"] {
        let mode = fs::metadata(fixture.temp.path().join(directory))?
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o700, "{directory}");
    }
    assert_eq!(fs::read_to_string(&fixture.out)?.trim(), SECRET);
    assert_eq!(fixture.relay.requests()?.len(), 1);
    Ok(())
}

#[test]
fn out_expands_a_leading_home_prefix() -> Result<()> {
    let fixture = Fixture::new(201, issued())?;
    let home = fixture.temp.path().join("home");
    fs::create_dir(&home)?;
    fs::set_permissions(&home, fs::Permissions::from_mode(0o700))?;
    let output = Command::new(env!("CARGO_BIN_EXE_musicindex-live-publisher"))
        .env("HOME", &home)
        .args(["grant", "issue", "--config"])
        .arg(&fixture.config)
        .args([
            "--target",
            "default",
            "--label",
            "DJ Sam, Friday",
            "--out",
            "~/g/a.token",
            "--json",
        ])
        .output()?;
    assert_eq!(output.status.code(), Some(0));
    let token_file = home.join("g/a.token");
    assert_eq!(fs::read_to_string(&token_file)?.trim(), SECRET);
    let json: Value = serde_json::from_slice(&output.stdout)?;
    assert_eq!(json["token_file"], token_file.display().to_string());
    Ok(())
}

#[test]
fn relay_artwork_and_large_end_block_send_no_request() -> Result<()> {
    for image in ["relay", "large"] {
        let fixture = Fixture::new(201, issued())?;
        let url = if image == "relay" {
            format!("{}/v1/liveitems/event/artwork/hash", fixture.relay.endpoint)
        } else {
            format!("https://example.org/{}", "🎵".repeat(2000))
        };
        let config =
            fs::read_to_string(&fixture.config)?.replace("https://example.org/end.png", &url);
        fs::write(&fixture.config, config)?;
        let output = fixture.run("issue", &[], true)?;
        assert_eq!(output.status.code(), Some(1));
        let error: Value = serde_json::from_slice(&output.stdout)?;
        assert!(
            error["error"]
                .as_str()
                .unwrap()
                .contains(if image == "relay" {
                    "relay artwork"
                } else {
                    "8192 bytes"
                })
        );
        assert!(fixture.relay.requests()?.is_empty());
    }
    Ok(())
}

#[test]
fn list_ignores_unknown_fields_and_revoke_prints_result() -> Result<()> {
    for json_output in [false, true] {
        let mut grant = info();
        grant["unknown"] = "ignored".into();
        let fixture = Fixture::new(200, json!({"event_id":"event", "grants":[grant]}))?;
        let output = fixture.run("list", &[], json_output)?;
        assert!(output.status.success());
        let text = String::from_utf8(output.stdout)?;
        assert!(!text.contains("unknown"));
        if json_output {
            assert_eq!(
                serde_json::from_str::<Value>(&text)?,
                json!({"target":"default", "event_id":"event", "grants":[info()]})
            );
        } else {
            assert!(text.contains("grant_id=grant-id"));
        }
        let requests = fixture.relay.requests()?;
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].method, "GET");
        assert_eq!(requests[0].path, "/v1/liveitems/event/grants");
        let body = json!({"event_id":"event", "grant_id":"grant-id", "revoked":true, "end_block_served":true});
        let fixture = Fixture::new(200, body.clone())?;
        let output = fixture.run("revoke", &[], json_output)?;
        assert!(output.status.success());
        let text = String::from_utf8(output.stdout)?;
        if json_output {
            let mut expected = body;
            expected["target"] = "default".into();
            assert_eq!(serde_json::from_str::<Value>(&text)?, expected);
        } else {
            assert!(text.contains("revoked=true"));
            assert!(text.contains("end_block_served=true"));
        }
        let requests = fixture.relay.requests()?;
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].method, "DELETE");
        assert_eq!(requests[0].path, "/v1/liveitems/event/grants/grant-id");
        assert_eq!(
            requests[0].authorization.as_deref(),
            Some("Bearer primary-event-token")
        );
    }
    Ok(())
}

#[test]
fn relay_errors_have_stable_exit_codes() -> Result<()> {
    for action in ["issue", "list", "revoke"] {
        for (status, code, expected) in [
            (403, "grant_cannot_manage", 5),
            (
                404,
                "grant_not_found",
                if action == "revoke" { 6 } else { 1 },
            ),
            (409, "event_not_reserved", 7),
            (
                409,
                "grant_limit_reached",
                if action == "issue" { 8 } else { 1 },
            ),
            (429, "grant_rate_limited", 9),
            (500, "internal_error", 9),
            (503, "unavailable", 9),
            (401, "missing_bearer_token", 10),
            (401, "invalid_authorization_header", 10),
            (401, "invalid_bearer_token", 10),
            (403, "invalid_token", 10),
            (404, "event_not_found", 10),
            (400, "invalid_grant", 1),
            (429, "other", 1),
        ] {
            let fixture = Fixture::new(status, json!({"error":code, "token":SECRET}))?;
            let output = fixture.run(action, &[], true)?;
            assert_eq!(
                output.status.code(),
                Some(expected),
                "{action} {status} {code}"
            );
            let error: Value = serde_json::from_slice(&output.stdout)?;
            assert_eq!(error["relay_error"], code);
            if expected == 9 {
                let message = error["error"].as_str().unwrap();
                assert!(message.contains("not known"));
                assert!(message.contains("grant list"));
                if action == "revoke" {
                    assert!(message.contains("still be valid"));
                }
            }
            if expected == 5 {
                assert!(error["error"].as_str().unwrap().contains("primary token"));
            }
            assert_eq!(fixture.relay.requests()?.len(), 1);
            assert!(!fixture.out.exists());
        }
    }
    Ok(())
}

#[test]
fn missing_target_sends_no_request() -> Result<()> {
    let fixture = Fixture::new(200, json!({}))?;
    for action in ["issue", "list", "revoke"] {
        assert_eq!(
            fixture
                .run(action, &["--target", "missing"], true)?
                .status
                .code(),
            Some(3)
        );
    }
    assert!(fixture.relay.requests()?.is_empty());
    Ok(())
}

#[test]
fn network_and_invalid_success_response_report_unknown_result() -> Result<()> {
    for action in ["issue", "list", "revoke"] {
        let fixture = Fixture::new(200, json!({}))?;
        let listener = std::net::TcpListener::bind("127.0.0.1:0")?;
        let endpoint = format!("http://{}", listener.local_addr()?);
        drop(listener);
        fs::write(
            &fixture.config,
            fs::read_to_string(&fixture.config)?.replace(&fixture.relay.endpoint, &endpoint),
        )?;
        assert_eq!(fixture.run(action, &[], true)?.status.code(), Some(9));
    }
    let fixture = Fixture::new(201, json!({"token":SECRET, "grant_id": {"secret":SECRET}}))?;
    assert_eq!(fixture.run("issue", &[], true)?.status.code(), Some(1));
    Ok(())
}

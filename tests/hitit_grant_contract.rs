//! The grant contract that HitIt ADR 0127 task 001 reads (HitIt `a014833`,
//! `src/broadcast/publisher_grants.rs`). Each case runs this binary with the
//! arguments that HitIt sends on the local transport, and checks the output
//! fields and the exit code that HitIt parses.

// The cases set and check Unix modes of the grant folder.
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

const LABEL: &str = "DJ Sam's set";
const OUT: &str =
    "~/.config/musicindex-live-publisher/station/grants/dj-sam-s-set-20261214T180000Z.token";

struct Host {
    home: PathBuf,
    config: PathBuf,
    relay: StubServer,
    _temp: TempDir,
}

impl Host {
    fn new(responses: Vec<(u16, Value)>) -> Result<Self> {
        let relay = StubServer::start(
            responses
                .into_iter()
                .map(|(status, body)| StubResponse {
                    status,
                    body: body.to_string(),
                })
                .collect(),
        )?;
        let temp = TempDir::new()?;
        let home = temp.path().join("home");
        let instance = home.join(".config/musicindex-live-publisher/station");
        fs::create_dir_all(&instance)?;
        fs::set_permissions(&instance, fs::Permissions::from_mode(0o755))?;
        let token = instance.join("station.token");
        musicindex_live_publisher::write_token_file(&token, "primary-event-token")?;
        let config = instance.join("config.toml");
        fs::write(
            &config,
            format!(
                "endpoint = {:?}\nwatch_dir = {:?}\n[[target]]\nname = \"station\"\nevent_id = \"event-one\"\ntoken_file = {:?}\ndead_block_title = \"Station end\"\ndead_block_image = \"https://example.org/end.png\"\n",
                relay.endpoint,
                temp.path().join("drop"),
                token
            ),
        )?;
        Ok(Self {
            home,
            config,
            relay,
            _temp: temp,
        })
    }

    /// Runs the arguments of `grant_args` and the per-command arguments of
    /// HitIt `PublisherGrantControl`, in the same order.
    fn run(&self, command: &str, target: &str, extra: &[&str]) -> Result<Output> {
        Ok(
            Command::new(env!("CARGO_BIN_EXE_musicindex-live-publisher"))
                .env("HOME", &self.home)
                .args(["grant", command, "--config"])
                .arg(&self.config)
                .args(["--target", target, "--json"])
                .args(extra)
                .output()?,
        )
    }
}

fn issue_args(expires: bool) -> Vec<&'static str> {
    let mut args = vec!["--label", LABEL, "--out", OUT];
    if expires {
        args.extend(["--expires", "14400"]);
    }
    args
}

fn row(expires_at: Option<&str>) -> Value {
    json!({"grant_id": "grant-one", "label": LABEL,
        "issued_at": "2026-12-14T18:00:00Z", "expires_at": expires_at})
}

/// Checks that `value` has each field of a HitIt result type with the JSON
/// type that its serde field reads.
fn assert_fields(value: &Value, fields: &[(&str, &str)]) {
    for (name, kind) in fields {
        let field = &value[*name];
        let ok = match *kind {
            "string" => field.is_string(),
            "bool" => field.is_boolean(),
            "time" => field.as_str().is_some_and(|text| text.ends_with('Z')),
            "optional time" => field.is_null() || field.as_str().is_some_and(|t| t.ends_with('Z')),
            "array" => field.is_array(),
            _ => unreachable!(),
        };
        assert!(ok, "field {name} is not a {kind}: {value}");
    }
}

const ROW_FIELDS: [(&str, &str); 4] = [
    ("grant_id", "string"),
    ("label", "string"),
    ("issued_at", "time"),
    ("expires_at", "optional time"),
];

#[test]
fn success_output_has_each_field_that_hitit_reads() -> Result<()> {
    for expires in [false, true] {
        let expires_at = expires.then_some("2026-12-14T22:00:00Z");
        let mut issued = row(expires_at);
        issued["token"] = "private-grant-token".into();
        issued["event_id"] = "event-one".into();
        let host = Host::new(vec![(201, issued)])?;
        let output = host.run("issue", "station", &issue_args(expires))?;
        assert_eq!(output.status.code(), Some(0));
        let value: Value = serde_json::from_slice(&output.stdout)?;
        assert_fields(&value, &ROW_FIELDS);
        assert_fields(
            &value,
            &[
                ("target", "string"),
                ("event_id", "string"),
                ("token_file", "string"),
            ],
        );
        let token_file = host.home.join(&OUT[2..]);
        assert_eq!(value["token_file"], token_file.display().to_string());
        assert_eq!(value["label"], LABEL);
        assert_eq!(value["expires_at"], json!(expires_at));
        let body = &host.relay.requests()?[0].body;
        assert_eq!(
            body.get("expires_in_secs").and_then(Value::as_u64),
            expires.then_some(14_400)
        );
        let grants = token_file.parent().unwrap();
        assert_eq!(fs::metadata(grants)?.permissions().mode() & 0o777, 0o700);
    }

    let host = Host::new(vec![(
        200,
        json!({"event_id": "event-one", "grants": [row(None)]}),
    )])?;
    let output = host.run("list", "station", &[])?;
    assert_eq!(output.status.code(), Some(0));
    let value: Value = serde_json::from_slice(&output.stdout)?;
    assert_fields(
        &value,
        &[
            ("target", "string"),
            ("event_id", "string"),
            ("grants", "array"),
        ],
    );
    assert_fields(&value["grants"][0], &ROW_FIELDS);

    let revoked = json!({"event_id": "event-one", "grant_id": "grant-one",
        "revoked": true, "end_block_served": false});
    let host = Host::new(vec![(200, revoked)])?;
    let output = host.run("revoke", "station", &["--grant", "grant-one"])?;
    assert_eq!(output.status.code(), Some(0));
    let value: Value = serde_json::from_slice(&output.stdout)?;
    assert_fields(
        &value,
        &[
            ("target", "string"),
            ("event_id", "string"),
            ("grant_id", "string"),
            ("revoked", "bool"),
            ("end_block_served", "bool"),
        ],
    );
    Ok(())
}

/// Checks the failure output that HitIt `classify_failure` reads: the exit
/// code, and `{"error": string, "relay_error": string?}` on stdout.
fn assert_failure(output: &Output, code: i32, relay_error: Option<&str>) -> Result<()> {
    assert_eq!(output.status.code(), Some(code), "{output:?}");
    let value: Value = serde_json::from_slice(&output.stdout)?;
    assert!(value["error"].is_string(), "{value}");
    assert_eq!(
        value.get("relay_error").and_then(Value::as_str),
        relay_error
    );
    let text = String::from_utf8_lossy(&output.stdout).to_ascii_lowercase();
    assert!(!text.contains("unexpected argument grant"));
    Ok(())
}

#[test]
fn each_failure_exit_code_has_the_json_that_hitit_reads() -> Result<()> {
    let commands: [(&str, Vec<&str>); 3] = [
        ("issue", issue_args(false)),
        ("list", vec![]),
        ("revoke", vec!["--grant", "grant-one"]),
    ];
    for (command, extra) in &commands {
        let host = Host::new(vec![])?;
        assert_failure(&host.run(command, "missing", extra)?, 3, None)?;
        for (status, relay_error, code) in [
            (400, "invalid_grant", 1),
            (403, "grant_cannot_manage", 5),
            (
                404,
                "grant_not_found",
                if *command == "revoke" { 6 } else { 1 },
            ),
            (409, "event_not_reserved", 7),
            (
                409,
                "grant_limit_reached",
                if *command == "issue" { 8 } else { 1 },
            ),
            (429, "grant_rate_limited", 9),
            (503, "unavailable", 9),
            (401, "invalid_bearer_token", 10),
            (404, "event_not_found", 10),
        ] {
            let host = Host::new(vec![(status, json!({"error": relay_error}))])?;
            let output = host.run(command, "station", extra)?;
            assert_failure(&output, code, Some(relay_error))?;
        }
    }

    let mut issued = row(None);
    issued["token"] = "private-grant-token".into();
    issued["event_id"] = "event-one".into();
    let host = Host::new(vec![(201, issued.clone()), (201, issued)])?;
    assert_eq!(
        host.run("issue", "station", &issue_args(false))?
            .status
            .code(),
        Some(0)
    );
    assert_failure(&host.run("issue", "station", &issue_args(false))?, 4, None)?;
    assert_eq!(host.relay.requests()?.len(), 1);

    let host = Host::new(vec![])?;
    let grants = host
        .home
        .join(".config/musicindex-live-publisher/station/grants");
    fs::create_dir(&grants)?;
    fs::set_permissions(&grants, fs::Permissions::from_mode(0o755))?;
    assert_failure(&host.run("issue", "station", &issue_args(false))?, 4, None)?;
    assert!(host.relay.requests()?.is_empty());
    Ok(())
}

//! The show value command contract of ADR 0052 R-SHOW-5.

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use now_playing_drop::show_value::{MAX_SHOW_VALUE_BYTES, read_show_value};
use serde_json::Value;
use tempfile::TempDir;

const ROUTES: &str = r#"[{"recipient_name":"DJ","route_type":"lnaddress","address":"dj@example.com","split":95},{"recipient_name":"Show fee","route_type":"lnaddress","address":"fee@example.com","split":5,"fee":true}]"#;
const CONFIG: &[u8] = b"Configuration bytes that are not TOML.\n";

fn run(folder: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_musicindex-live-publisher"))
        .current_dir(folder)
        .args(args)
        .output()
        .unwrap()
}

fn setup() -> TempDir {
    let folder = tempfile::tempdir().unwrap();
    fs::write(folder.path().join("config.toml"), CONFIG).unwrap();
    folder
}

fn set(folder: &Path, percentage: &str, routes: &str, json: bool) -> Output {
    let mut args = vec![
        "show-value",
        "set",
        "--config",
        "config.toml",
        "--remote-percentage",
        percentage,
        "--routes-json",
        routes,
    ];
    if json {
        args.push("--json");
    }
    run(folder, &args)
}

fn json_output(output: &Output, code: i32) -> Value {
    assert_eq!(output.status.code(), Some(code), "{output:?}");
    assert!(output.stderr.is_empty(), "{output:?}");
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn set_outputs_the_contract_and_replaces_the_file() {
    let folder = setup();
    let path = folder.path().join("show-value.json");
    let result = json_output(&set(folder.path(), "90", ROUTES, true), 0);
    assert_eq!(
        result,
        serde_json::json!({"action":"set", "path":"./show-value.json"})
    );
    let value = read_show_value(&path).unwrap().unwrap();
    assert_eq!(value.remote_percentage, 90.0);
    assert_eq!(value.value_routes.len(), 2);
    assert_eq!(value.value_routes[0].recipient_name.as_deref(), Some("DJ"));
    assert_eq!(value.value_routes[1].fee, Some(true));
    let modified = fs::metadata(&path).unwrap().modified().unwrap();
    json_output(&set(folder.path(), "90", ROUTES, true), 0);
    assert_eq!(fs::metadata(&path).unwrap().modified().unwrap(), modified);

    let output = set(folder.path(), "50", "[]", false);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(output.stdout, b"action=set\npath=./show-value.json\n");
    let value = read_show_value(&path).unwrap().unwrap();
    assert_eq!(value.remote_percentage, 50.0);
    assert!(value.value_routes.is_empty());
    assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 2);
    assert_eq!(fs::read(folder.path().join("config.toml")).unwrap(), CONFIG);
}

#[test]
fn invalid_input_never_changes_the_output_file() {
    let folder = setup();
    let path = folder.path().join("show-value.json");
    let oversized = " ".repeat(MAX_SHOW_VALUE_BYTES as usize + 1);
    let expanded = format!(
        r#"[{{"route_type":"{}"}}]"#,
        "x".repeat(MAX_SHOW_VALUE_BYTES as usize - 30)
    );
    let cases = [
        ("abc", ROUTES),
        ("-1", ROUTES),
        ("101", ROUTES),
        ("NaN", ROUTES),
        ("90", "{"),
        ("90", "{}"),
        ("", ROUTES),
        ("90", ""),
        ("90", "[1]"),
        ("90", r#"[{"split":"x"}]"#),
        ("90", oversized.as_str()),
        ("90", expanded.as_str()),
    ];
    for previous in [None, Some(b"previous file".as_slice())] {
        if let Some(bytes) = previous {
            fs::write(&path, bytes).unwrap();
        }
        for (percentage, routes) in cases {
            let result = json_output(&set(folder.path(), percentage, routes, true), 11);
            assert!(result["error"].as_str().unwrap().starts_with("ADR 0052"));
            match previous {
                Some(bytes) => assert_eq!(fs::read(&path).unwrap(), bytes),
                None => assert!(!path.exists()),
            }
            assert_eq!(fs::read(folder.path().join("config.toml")).unwrap(), CONFIG);
        }
    }
}

#[test]
fn missing_configuration_makes_no_directory() {
    let folder = tempfile::tempdir().unwrap();
    for action in ["set", "clear"] {
        let mut args = vec![
            "show-value",
            action,
            "--config",
            "missing/config.toml",
            "--json",
        ];
        if action == "set" {
            args.extend(["--remote-percentage", "90", "--routes-json", ROUTES]);
        }
        let result = json_output(&run(folder.path(), &args), 12);
        assert!(
            result["error"]
                .as_str()
                .unwrap()
                .starts_with("ADR 0052 R-SHOW-5:")
        );
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 0);
    }
}

#[test]
fn clear_succeeds_twice_and_preserves_configuration() {
    let folder = setup();
    json_output(&set(folder.path(), "90", ROUTES, true), 0);
    for _ in 0..2 {
        let result = json_output(
            &run(
                folder.path(),
                &["show-value", "clear", "--config", "config.toml", "--json"],
            ),
            0,
        );
        assert_eq!(
            result,
            serde_json::json!({"action":"clear", "path":"./show-value.json"})
        );
        assert!(!folder.path().join("show-value.json").exists());
        assert_eq!(fs::read(folder.path().join("config.toml")).unwrap(), CONFIG);
    }
}

#[test]
fn syntax_errors_use_exit_one_and_json_errors() {
    let folder = setup();
    for args in [
        vec!["show-value", "clear", "--config", "--json"],
        vec![
            "show-value",
            "set",
            "--config",
            "config.toml",
            "--remote-percentage",
            "--routes-json",
            "[]",
            "--json",
        ],
        vec![
            "show-value",
            "set",
            "--config",
            "config.toml",
            "--remote-percentage",
            "90",
            "--routes-json",
            "--json",
        ],
        vec!["show-value", "other", "--json"],
        vec!["show-value", "--json"],
        vec!["show-value", "clear", "--json"],
        vec![
            "show-value",
            "clear",
            "--config",
            "config.toml",
            "--unknown",
            "--json",
        ],
        vec![
            "show-value",
            "set",
            "--config",
            "config.toml",
            "--remote-percentage",
            "90",
            "--json",
        ],
        vec![
            "show-value",
            "set",
            "--config",
            "config.toml",
            "--routes-json",
            "[]",
            "--json",
        ],
        vec!["show-value", "clear", "--json", "--config"],
        vec![
            "show-value",
            "set",
            "--config",
            "config.toml",
            "--remote-percentage",
            "90",
            "--json",
            "--routes-json",
        ],
    ] {
        assert!(json_output(&run(folder.path(), &args), 1)["error"].is_string());
    }
    assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 1);
}

#[cfg(unix)]
#[test]
fn file_operation_failures_use_exit_thirteen() {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};

    let folder = setup();
    // Skip the permission check when root owns the new file.
    if fs::metadata(folder.path().join("config.toml"))
        .unwrap()
        .uid()
        == 0
    {
        return;
    }
    fs::set_permissions(folder.path(), fs::Permissions::from_mode(0o500)).unwrap();
    let output = set(folder.path(), "90", ROUTES, true);
    fs::set_permissions(folder.path(), fs::Permissions::from_mode(0o700)).unwrap();
    assert!(
        json_output(&output, 13)["error"]
            .as_str()
            .unwrap()
            .starts_with("ADR 0052")
    );
    assert!(!folder.path().join("show-value.json").exists());
    assert_eq!(fs::read(folder.path().join("config.toml")).unwrap(), CONFIG);
}

#[test]
fn a_directory_at_the_output_path_cannot_be_written_or_removed() {
    let folder = setup();
    let path = folder.path().join("show-value.json");
    fs::create_dir(&path).unwrap();
    json_output(&set(folder.path(), "90", ROUTES, true), 13);
    json_output(
        &run(
            folder.path(),
            &["show-value", "clear", "--config", "config.toml", "--json"],
        ),
        13,
    );
    assert!(path.is_dir());
    assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 2);
}

#[test]
fn config_named_as_the_show_value_file_is_not_changed() {
    let folder = setup();
    let config = folder.path().join("show-value.json");
    fs::write(&config, CONFIG).unwrap();
    let config_arg = config.to_str().unwrap();
    for args in [
        vec![
            "show-value",
            "set",
            "--config",
            config_arg,
            "--remote-percentage",
            "90",
            "--routes-json",
            ROUTES,
            "--json",
        ],
        vec!["show-value", "clear", "--config", config_arg, "--json"],
    ] {
        let result = json_output(&run(folder.path(), &args), 11);
        assert!(result["error"].as_str().unwrap().starts_with("ADR 0052"));
        assert_eq!(fs::read(&config).unwrap(), CONFIG);
    }
}

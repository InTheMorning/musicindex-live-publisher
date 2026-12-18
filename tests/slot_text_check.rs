//! Tests of `scripts/check-slot-text.sh` (slot check task 001, ADR 0041
//! §The State File Contract). A stub `docker` on `PATH` records each call and
//! gives a set exit code for the folder test and for the write test.

// The checked script and the `docker` stub are POSIX shell scripts.
#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::process::{Command, Output};
use tempfile::TempDir;

struct CheckHelper {
    root: TempDir,
}

impl CheckHelper {
    fn new(directory_exit: i32, write_exit: i32) -> Self {
        let root = tempfile::tempdir().expect("create test directory");
        let bin = root.path().join("bin");
        fs::create_dir(&bin).expect("create bin directory");
        let log = root.path().join("docker.log");
        let stub = format!(
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >> '{}'\nif [ \"$4\" = -d ]; then exit {}; fi\nif [ \"$6\" = -w ]; then exit {}; fi\nexit 0\n",
            log.display(),
            directory_exit,
            write_exit
        );
        let docker = bin.join("docker");
        fs::write(&docker, stub).expect("write docker stub");
        fs::set_permissions(docker, fs::Permissions::from_mode(0o755))
            .expect("make docker stub executable");
        Self { root }
    }

    fn run(&self, slot: &str, container: Option<&str>) -> Output {
        let slot_path = self.root.path().join("slot.liq");
        fs::write(&slot_path, slot).expect("write slot text");
        let script =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/check-slot-text.sh");
        let mut command = Command::new(script);
        command.arg(&slot_path);
        if let Some(container) = container {
            command.arg(container);
        }
        command
            .env(
                "PATH",
                format!("{}:/usr/bin:/bin", self.root.path().join("bin").display()),
            )
            .output()
            .expect("run slot text check")
    }

    fn docker_calls(&self) -> String {
        fs::read_to_string(self.root.path().join("docker.log")).unwrap_or_default()
    }
}

const SLOT: &str = "musicindex_dir = \"/var/azuracast/musicindex/heycitizens-test-radio\"\n";

#[test]
fn rejects_reference_placeholder_without_running_docker() {
    let helper = CheckHelper::new(0, 0);
    let reference = fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("liquidsoap/musicindex-state.liq"),
    )
    .expect("read reference slot text");
    let output = helper.run(&reference, None);
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("INSTANCE"));
    assert!(stderr.contains("ADR 0041 §The State File Contract"));
    assert!(helper.docker_calls().is_empty());
}

#[test]
fn checks_directory_and_write_access() {
    let helper = CheckHelper::new(0, 0);
    let output = helper.run(SLOT, None);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        helper.docker_calls(),
        "exec azuracast test -d /var/azuracast/musicindex/heycitizens-test-radio\nexec -u azuracast azuracast test -w /var/azuracast/musicindex/heycitizens-test-radio\n"
    );
}

#[test]
fn reports_missing_directory() {
    let helper = CheckHelper::new(1, 1);
    let output = helper.run(SLOT, None);
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("folder"));
    assert!(helper.docker_calls().contains("test -d"));
    assert!(!helper.docker_calls().contains("test -w"));
}

#[test]
fn reports_unwritable_directory() {
    let helper = CheckHelper::new(0, 1);
    let output = helper.run(SLOT, None);
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("cannot write"));
}

#[test]
fn validates_arguments_and_missing_line() {
    let helper = CheckHelper::new(0, 0);
    let output = helper.run("# no state directory\n", None);
    assert_eq!(output.status.code(), Some(1));
    let script =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/check-slot-text.sh");
    let output = Command::new(script)
        .env(
            "PATH",
            format!("{}:/usr/bin:/bin", helper.root.path().join("bin").display()),
        )
        .output()
        .expect("run without arguments");
    assert_eq!(output.status.code(), Some(2));
}

#[test]
fn accepts_container_argument() {
    let helper = CheckHelper::new(0, 0);
    let output = helper.run(SLOT, Some("other"));
    assert_eq!(output.status.code(), Some(0));
    assert!(helper.docker_calls().starts_with("exec other test -d"));
}

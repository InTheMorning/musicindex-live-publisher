# Audit Fix 004 — Trust Checks For The Drop Folder

Status: Implemented - 2026-12-06. The main session read the diff and ran the gate.

This task corrects finding 4 of the
[audit review](../../reviews/nowplaying-publisher-audit-review.md). The packet was
written again on 2026-12-06 for the current code.

Main session choices, 2026-12-06. This is a defect correction, so it has no
ADR:

- A watch folder that the group or other users can write stops the start.
  No option turns this check off. Each unit makes the folder with
  `RuntimeDirectoryMode=0700`.
- A drop file that a different user owns gives the dead block, the same as a
  file that the publisher cannot use (ADR 0029 §Publisher Behavior).
- The expected owner is the owner of the watch folder at the start. This
  needs no `libc` dependency.

## Goal

The content of a drop file sets payment routes. Only the user of the service
can write a drop file that the publisher uses.

## Base components

| Component | Status | Location | Reason |
|---|---|---|---|
| Mode check of a file | reuse | `src/config.rs` | `warn_if_token_file_permissive` shows the `#[cfg(unix)]` form with a no-op on other platforms. Use the same form. |
| Start check of the watch folder | extend | `src/main.rs` | `wait_for_watch_dir` already stops the start when the path is not a folder. Add the mode check there. |
| Read of a drop file | extend | `src/watcher.rs` | `payload_for_upsert` is the one read of a drop file, for the start scan and for each event. Add the owner check there. |
| Dead block for a file that the publisher cannot use | reuse | `src/watcher.rs` | `dead_for_path` already gives the dead block of ADR 0029. |

## Files To Read

- `src/watcher.rs`: `DropWatcher`, `new_targets`, `scan_track_payloads`,
  `process_event`, `dead_for_path` and `payload_for_upsert`.
- `src/main.rs`: the start sequence near `DropWatcher::new_targets(targets)`
  and `wait_for_watch_dir`.
- `src/config.rs`: `warn_if_token_file_permissive`.
- `tests/watcher.rs`.
- ADR 0029 §Publisher Behavior in `docs/adr/`.

## Files To Change

- `src/main.rs`, `src/watcher.rs`, `tests/watcher.rs`
- `docs/runbooks/musicindex-live-publisher-deploy.md` §Failure Modes

Do not change other files.

## Rules

- **Folder check.** Make `wait_for_watch_dir` return the owner UID of the
  folder when the folder exists. On Unix, if `mode & 0o022` is not zero, return
  an error that gives the path and the mode in octal, for example
  `watch directory /run/user/1000/x is writable by group or other users (mode 775); set it to 0700`.
  On other platforms, do no mode check and return `None`.
- **Owner check.** Add an expected owner to `DropWatcher`, for example
  `expected_owner: Option<u32>`, with a public setter or a builder method.
  `None` means no check. `main.rs` sets it from the result of
  `wait_for_watch_dir` before the first scan.
- In `payload_for_upsert`, open the file with `File::open`, read the metadata
  from the handle, then read the bytes from the same handle. The check and the
  read must use the same inode. Do not read the path two times.
- If the owner is not the expected owner, write a warning with the path, the
  owner UID and the expected UID, and return `Ok(self.dead_for_path(..))`. Do
  not write the content of the file to the log.
- Keep `is_final_drop_file` and the other behavior of `payload_for_upsert`.
- Add no dependency. Use `std::os::unix::fs::MetadataExt`.
- Read `/home/citizen/.agents/skills/rust-dev/SKILL.md` before you write Rust.
  Read `/home/citizen/.agents/skills/asd-ste100/SKILL.md` before you write a
  comment or the runbook text.
- Do not commit. Do not run `git add`. The main session reviews the diff and
  commits.

## Acceptance Criteria

All criteria are mechanical.

1. A unit test calls `wait_for_watch_dir` on a folder with mode 0770 and on a
   folder with mode 0707. Each call returns an error that contains the mode in
   octal.
2. A unit test calls `wait_for_watch_dir` on a folder with mode 0700. The call
   returns the UID of the folder.
3. A test in `tests/watcher.rs` sets an expected owner that is the UID of the
   test process plus 1. A valid drop file at a path that had a valid file
   before gives the dead block of its target.
4. A test in `tests/watcher.rs` sets the expected owner to the UID of the
   test process. A valid drop file gives its track block.
5. With no expected owner, the existing tests pass with no change.
6. The tests do not need root.
7. The gate passes:

```bash
cargo build --workspace
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check
```

## Report

- Each changed function, by file.
- The full `test result:` lines.
- Each new test name.
- Stop and report if the change needs a different API for `DropWatcher` than
  this packet gives.

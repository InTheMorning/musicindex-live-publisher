# Audit Fix 001 — Safe Atomic Write In The Producer Sink

Status: Implemented - 2026-12-06. The main session read the diff and ran the gate.

This task corrects finding 1 of the
[audit review](../../reviews/nowplaying-publisher-audit-review.md). The packet was
written again on 2026-12-06 for the current code.

Main session choice, 2026-12-06: the fix uses the `tempfile` crate. It also
corrects the two other writers with the same defect. This is a defect
correction, so it has no ADR.

## Goal

An atomic write must not follow a symbolic link or open a file that exists.
Another user must not be able to guess the name of the temporary file.

The defect: `now-playing-drop/src/sink.rs` `write_atomic_inner` makes the
temporary path `.{name}.{pid}.tmp` and writes it with `fs::write`. `fs::write`
follows a symbolic link at that path, so a link can make the producer write
over a different file. A process ID is easy to read from `/proc`.

`src/config.rs` `write_config_text_atomic` and `write_private_file` have the
same defect (`create(true)` and `truncate(true)`, a name with the process ID).
`station-import/src/lib.rs` `write_manifest` writes `.manifest.json.tmp` with
`fs::write`.

## Base components

| Component | Status | Location | Reason |
|---|---|---|---|
| Temporary file with `O_EXCL`, a random name, mode 0600 and removal on drop | reuse | `/home/citizen/build/musicindex-lib/fetch/src/download.rs` | That file uses `tempfile::NamedTempFile` and `persist`. Use the same crate. `tempfile` is in `Cargo.lock`. |
| Atomic write of the producers | extend | `now-playing-drop/src/sink.rs` | `write_atomic` and `write_atomic_inner` stay the one writer of the producers. |
| Atomic write of the config file | extend | `src/config.rs` | `write_config_text_atomic` keeps its function and mode 0600. |
| Token file write | reuse | `src/relay.rs` | `write_token_file` already uses `create_new(true)`. Do not change it. |

## Files To Read

- `now-playing-drop/src/sink.rs` (all of it, with its tests).
- `now-playing-drop/src/display.rs` around the two calls of `write_atomic`.
- `src/config.rs` `write_config_text_atomic`, `write_private_file` and their tests.
- `station-import/src/lib.rs` `write_manifest`.
- `/home/citizen/build/musicindex-lib/fetch/src/download.rs` around `persist`.
- AGENTS.md §6 Output Safety.

## Files To Change

- `now-playing-drop/Cargo.toml`, `now-playing-drop/src/sink.rs`
- `Cargo.toml` (root), `src/config.rs`
- `station-import/Cargo.toml`, `station-import/src/lib.rs`
- `Cargo.lock` only if Cargo changes it. Add no crate that is not in `Cargo.lock` now.

Do not change other files. Do not change `src/relay.rs`.

## Rules

- Make `tempfile = "3"` a normal dependency in each crate that this task
  changes. Keep it in `[dev-dependencies]` also if a test needs it there.
- Make the temporary file with `tempfile::Builder` and `tempfile_in(parent)`,
  in the same folder as the target, so the rename stays atomic. Use the prefix
  `.{name}.` and the suffix `.tmp`, so the publisher watcher ignores it as a
  hidden file.
- On Unix, the temporary file has mode 0600. `tempfile` does this by default.
  For the config file, keep the mode 0600 of the result.
- Replace the target with `persist(path)`. On an error, the temporary file
  must not stay in the folder. `NamedTempFile` removes it on drop.
- Keep the behavior of the sink: no write when the content did not change, the
  whole-second rule of `write_atomic_inner` (ADR 0008 §The Song File For
  `butt`), and no trailing newline in the text file. Use `as_file()` for
  `set_modified`.
- Keep the error messages that name the path. Use `anyhow::Context`.
- Read `/home/citizen/.agents/skills/rust-dev/SKILL.md` before you write Rust.
  Read `/home/citizen/.agents/skills/asd-ste100/SKILL.md` before you write a
  comment.
- Do not commit. Do not run `git add`. The main session reviews the diff and
  commits.

## Acceptance Criteria

All criteria are mechanical.

1. A test in `now-playing-drop/src/sink.rs` puts a symbolic link at the old
   name `.{name}.{pid}.tmp` to a victim file. A test in
   `station-import/src/lib.rs` puts a symbolic link at `.manifest.json.tmp` to
   a victim file. After a write, each victim file has its original content.
   (A test can make the link only at a name that it can predict. The test
   proves that the old name is not used.)
2. A test proves that a successful write leaves no `.tmp` file in the folder.
3. A test proves that a failed `persist` leaves no `.tmp` file. Example: the
   target path is a folder that is not empty.
4. A test in `src/config.rs` proves that the config file has mode 0600 after a
   write, and that a symbolic link at the old temporary name is not followed.
5. The existing tests of the three crates pass.
6. The gate passes:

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
- Stop and report if a crate outside `Cargo.lock` is necessary.

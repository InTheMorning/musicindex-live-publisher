# Audit Fix 009 — Bounded Reads Of Local Files

Status: Done - 2026-12-09. The main session ran the gate and a mutation check of `O_NOFOLLOW`. Review correction: the display file limit is 1 MiB, not the relay body limit of 8 KiB, so a large valid state is still sent without funding.

This task does ADR 0050 R-READ-1 to R-READ-5 for local files
(`docs/adr/0050-each-outside-input-has-a-byte-limit.md`). Read the full ADR
first. It owns each rule below. If the code prevents a rule of the ADR, stop
and report. Do not select a different design.

Audit fix 010 does the HTTP part of R-READ-3 after this task. Do not change
an HTTP read in this task.

## Goal

A symbolic link, a FIFO, a device or a large file in a station directory
must not stop a producer or the publisher. A token file or a drop file that
other users can change must not reach the relay.

## Base components

| Component | Status | Location | Reason |
|---|---|---|---|
| Bounded file read | new | `bounded-read/src/lib.rs` | Searched `src/display.rs` (`read_bounded`, private, `File::open` and `take`), `now-playing-drop/src/`, `display-keys/src/` and `~/build/musicindex-lib`. No crate opens with `O_NOFOLLOW` or checks the type through the descriptor, and the root crate and `liquidsoap-now-playing` share no crate that fits (ADR 0050 R-READ-1). Move `read_bounded` into it. |
| Display state read | extend | `src/display.rs` | `read_bounded` moves to `bounded-read`. `read_display_state` calls the crate. |
| Drop file read | extend | `src/watcher.rs` | `payload_for_upsert` keeps its owner check and adds the mode check on the same descriptor. |
| Token load | extend | `src/config.rs` | `load_token_file` and `warn_if_token_file_permissive` become one checked read. |
| Show log open | extend | `src/showlog.rs` | `open_log_file` and `create_dir_if_absent`. |
| Producer state and picture read | extend | `liquidsoap-now-playing/src/lib.rs` | `Producer::poll` and `Producer::read_picture`. |

## Files To Read

- `docs/adr/0050-each-outside-input-has-a-byte-limit.md`, all of it.
- `Cargo.toml` of the root (the `[workspace]` table and the dependencies).
- `src/display.rs`: `read_display_state`, `read_bounded` and their tests.
- `src/watcher.rs`: `payload_for_upsert`, `dead_for_path`, and the tests of
  the owner check in `tests/watcher.rs`.
- `src/config.rs`: `load_token_file`, `warn_if_token_file_permissive`,
  `validate_token_file_readable`, and the token tests in `tests/config.rs`.
- `src/showlog.rs`: `open_log_file`, `create_dir_if_absent`, each caller,
  and how a caller handles an open error today.
- `liquidsoap-now-playing/src/lib.rs`: `Producer::poll`,
  `Producer::read_picture`, `MAX_PICTURE_BYTES`, and their tests.

## Files To Change

- New: `bounded-read/Cargo.toml`, `bounded-read/src/lib.rs`.
- Root `Cargo.toml`: add the member and the path dependency. Add `libc` to
  `bounded-read` only, with the version in `Cargo.lock` (`0.2`).
- `liquidsoap-now-playing/Cargo.toml`: the path dependency.
- `src/display.rs`, `src/watcher.rs`, `src/config.rs`, `src/showlog.rs`,
  `liquidsoap-now-playing/src/lib.rs`.
- Tests: `tests/watcher.rs`, `tests/config.rs`, the show log tests, and the
  tests of `liquidsoap-now-playing`.
- `Cargo.lock`, as cargo changes it.
- `docs/runbooks/musicindex-live-publisher-configuration.md`: one sentence
  near the token file text. The publisher refuses a token file that a group
  or other users can read or write, and a symbolic link (ADR 0050 R-READ-4).

## Rules

- `bounded-read` is a library crate. It gives typed errors, not `anyhow`.
  A caller can tell these cases apart: not a regular file, larger than the
  limit, and an I/O error. Each error names the path and, for a size error,
  the limit.
- Use `std::io::Error` with a clear `ErrorKind` and message, or a small
  error enum. Select one, and use it for each function.
- On Unix, open with `std::os::unix::fs::OpenOptionsExt::custom_flags` and
  `libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC`. Examine the type
  with `File::metadata`, which uses the open descriptor. Do not call
  `std::fs::metadata` or `Path::is_file` on the path.
- After a regular file opens, the read does not block. A FIFO opens at once
  with `O_NONBLOCK`, and then the type check refuses it.
- The function gives the metadata of the opened file to the caller. Then
  the caller can do an owner or mode check on the same descriptor. This
  design is sufficient: one function opens the file, checks the type, and
  returns the `File` and its `Metadata`. A second function reads that `File`
  with the limit.
- The limits are named constants at each caller (ADR 0050 R-READ-3). Keep
  `MAX_PICTURE_BYTES` and the present display limit. Add `MAX_DROP_FILE_BYTES`
  (1 MiB), `MAX_TOKEN_FILE_BYTES` (4 KiB) and the state file limit of
  `liquidsoap-now-playing` (1 MiB).
- Each caller keeps its present result for an open error or a read error.
  A new refusal gives the result of the nearest present case:
  - Drop file with a group or other write bit: the same as a wrong owner
    (a warning and the dead block). Do the mode check also when no expected
    owner is set.
  - Drop file that is a link, a FIFO or too large: the same as an open error
    today.
  - Token file with a bit in `0o077`, a link, or too large: the load of the
    configuration fails. The error names the path and says `chmod 0600`.
    Remove the warning function, because the refusal replaces it.
  - Liquidsoap state or picture that is a link, a FIFO or too large: the
    same as a missing or bad file today.
  - Show log: open the daily file with `O_NOFOLLOW` added to the present
    options, and refuse a file that is not regular. Refuse an existing
    directory with a group or other write bit. Each refusal gives the
    result of a show log open error today.
- `read_picture` opens one time. It checks the size from the descriptor
  metadata, then reads with the limit. It does not call `fs::metadata` on
  the path.
- On a platform that is not Unix, the crate compiles. It opens with the
  standard library, and keeps the type and size checks. Mode checks are Unix
  only, with `#[cfg(unix)]`, as the code does today.
- Read `/home/citizen/.agents/skills/rust-dev/SKILL.md` before you write
  Rust. Read `/home/citizen/.agents/skills/asd-ste100/SKILL.md` before you
  write a comment or the runbook sentence.
- Do not commit. Do not run `git add`. The main session reviews the diff and
  commits.

## Acceptance Criteria

All criteria are mechanical. Each test that makes a FIFO uses
`libc::mkfifo` or the `mkfifo` command. It has a timeout of 5 seconds or
less around the read. Then a block is a test failure, not a hang.

1. A `bounded-read` test reads a file of exactly the limit. It gets all the
   bytes.
2. A `bounded-read` test reads a file of the limit plus one byte. It gets
   the size error.
3. A `bounded-read` test opens a symbolic link to a regular file. It gets
   the error for a file that is not regular, or the link error. It does not
   get the bytes of the target.
4. A `bounded-read` test opens a FIFO with no writer. It gets the error for
   a file that is not regular, in less than 5 seconds.
5. A `bounded-read` test opens a directory. It gets an error.
6. A watcher test writes a drop file with the correct owner and mode
   `0666`. The watcher publishes the dead block, the same as the wrong owner
   test.
7. A watcher test replaces a drop file with a FIFO. The watcher returns in
   less than 5 seconds and does not publish the FIFO.
8. A config test loads a token file with mode `0644`. The load fails, and
   the error contains the path and `0600`. The existing test that expects a
   load with a permissive mode changes to expect this failure.
9. A config test loads a token file through a symbolic link. The load
   fails.
10. A show log test puts a symbolic link at the daily path that points to a
    second file. After a write, the second file has its original bytes and
    mode.
11. A `liquidsoap-now-playing` test sets the picture to a symbolic link to a
    large file. The producer does not read the target.
12. A `liquidsoap-now-playing` test replaces the state file with a FIFO. The
    poll returns in less than 5 seconds.
13. The existing tests pass.
14. The gate passes:

```bash
cargo build --workspace
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check
```

## Report

- The public API of `bounded-read`, with each signature.
- Each changed function, by file, and its result for each new refusal.
- Each place where a read of a local file from another process remains
  without the crate, with the reason. The list must be empty, or each entry
  must give a reason.
- The full `test result:` lines and each new test name.

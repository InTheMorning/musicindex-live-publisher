# Audit Fix 008 — A Malformed Route Tag And A Busy History Database

Status: Done - 2026-12-09. The main session ran the gate. No other crate parses `Value Routes`.

This task corrects two items of the
[audit review](../../reviews/nowplaying-publisher-audit-review.md)
§Status Of The Other Items: "One malformed route tag stops the producer" and
"`SQLITE_BUSY` retry with no limit".

Main session choices, 2026-12-06. These are defect corrections, so they have
no ADR:

- A `Value Routes` tag that is not valid JSON gives a warning and no routes.
  The drop file then has an empty `value_routes`, and the publisher publishes
  the dead block for it (ADR 0029 §Publisher Behavior). The producer
  continues.
- The history query tries again on `SQLITE_BUSY` or `SQLITE_LOCKED` for at
  most 1 second. Then `poll` gives a warning and `Ok(None)`, and the next poll
  runs the query again.

## Goal

A defect in one audio file or a long lock of the Mixxx database must not stop
the producer or stop its expiry of a track.

## Base components

| Component | Status | Location | Reason |
|---|---|---|---|
| Drop file render | extend | `mixxx-now-playing/src/render.rs` | `render_metadata_json_with_routes` is the one place that parses the embedded routes. |
| History poll | extend | `mixxx-now-playing/src/history.rs` | `HistoryWatcher::poll` owns the busy loop and `database_changed`. |
| Dead block for an empty route list | reuse | `src/watcher.rs` | The test `watcher_empty_value_routes_publishes_dead_block` in `tests/watcher.rs` already covers the publisher side. Do not change the publisher. |

## Files To Read

- `mixxx-now-playing/src/render.rs`, all of it, and
  `mixxx-now-playing/tests/render.rs`.
- `mixxx-now-playing/src/history.rs`, all of it, and
  `mixxx-now-playing/tests/history.rs`.
- `mixxx-now-playing/src/main.rs` around `self.watcher.poll()` and
  `render_metadata_content`.
- ADR 0024 §Each Producer Examines The Two GUIDs.

## Files To Change

- `mixxx-now-playing/src/render.rs`, `mixxx-now-playing/tests/render.rs`
- `mixxx-now-playing/src/history.rs`, `mixxx-now-playing/tests/history.rs`

Do not change other files. If `liquidsoap-now-playing/` or another crate
parses `Value Routes` with the same defect, do not change it. Name it in the
report.

## Rules

- **Route tag.** When `serde_json::from_str::<Vec<PaymentRoute>>` fails, write
  a `tracing::warn!` with the artist, the title and the parse error. Do not
  write the tag content to the log. Use an empty route list, and set
  `value_routes_source` to `None`, because the drop file has no routes from
  that source. The function keeps its `Result` return for the JSON output.
- **Busy limit.** Add a constant `BUSY_RETRY_LIMIT: Duration` of 1 second.
  Count the time from the first busy result in this call of `poll`. When the
  limit is reached, reset the statement, write a `tracing::warn!`, and return
  `Ok(None)`.
- After a busy stop, the next `poll` must run the query, also when
  `PRAGMA data_version` did not change. For example, set
  `last_data_version = None` before the return. Without this, the producer can
  miss a track change that it did not read.
- To test the limit without a 1-second wait, make the limit a field of
  `HistoryWatcher` with a test-only setter, or give the loop a clock that a
  test can set. Keep the public API for other callers.
- Read `/home/citizen/.agents/skills/rust-dev/SKILL.md` before you write Rust.
  Read `/home/citizen/.agents/skills/asd-ste100/SKILL.md` before you write a
  comment.
- Do not commit. Do not run `git add`. The main session reviews the diff and
  commits.

## Acceptance Criteria

All criteria are mechanical.

1. A test renders a track that has a feed GUID, a track GUID and
   `Value Routes = "{not json"`. The render succeeds. The JSON has an empty
   `value_routes` and no `value_routes_source`.
2. A test holds an exclusive lock on a test history database with a second
   SQLite connection (`BEGIN EXCLUSIVE`). `poll` returns `Ok(None)` within the
   test limit. This uses the test-only limit, not 1 second.
3. A test then releases the lock with no change to the database. The next
   `poll` runs the query and returns the current row.
4. The existing tests pass.
5. The gate passes:

```bash
cargo build --workspace
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check
```

## Report

- Each changed function, by file.
- The full `test result:` lines and each new test name.
- Each other place that parses `Value Routes`, with its file and line.

# Studio Client Task 003 — The Live Item Writes, `studio end` And The Status File

Status: Done - 2026-12-07. The gate passed with 851 tests.

Difference from criteria 2 and 3: `Client::set_status` sends `POST`, not
`PUT`, so the tests expect `POST status`. Main session choice: a wait reads
the status file each 1 s.

This task is packet c of
[Studio client task 001](studio-client-task-001-studio-client.md).
[ADR 0020](../adr/0020-the-publisher-writes-the-live-item-through-studio.md) items 6 to 10 own each rule.
HitIt task `adr-0059-task-020-studio-connection.md` waits for this packet.

Main session choices, 2026-12-07, in the limits of ADR 0020:

- `studio end` takes `--config PATH --state-dir PATH --target NAME [--json]`.
  The unit gives the service `--state-dir %S/musicindex-live-publisher/%i`,
  so HitIt gives the same folder to `studio end`.
- When `GET /app/v1/shows` has no grant with the `guid` of the target, the
  operator possibly did not give the approval of the show in Studio before the start. The service then
  reads the shows again each 60 s. The state is `no_grant`.
- When the status file holds `ending` or `ended` for the same target and the
  same `guid`, the service does no start write for that target. Thus a
  restart after `studio end` does not set the show live again. A new `guid`
  from `target studio` starts the writes again. Item 10 applies to a restart
  during a show.
- Two processes write the status file: the service and `studio end`. Each
  write reads the file, changes the record of one target, and writes the file
  with a temporary file and a rename. An exclusive `std::fs::File::lock` on
  `<state_dir>/studio.json.lock` holds during the read and the write.
- A target with a `guid` in a configuration with no `[studio]` table, or with
  no key file, gets the state `not_paired` and no write. The relay work
  continues. Only `[studio]` with no `--state-dir` stops the start (item 8).

## Goal

When the service starts, each target with a grant goes live in Studio with its
two live values. `studio end` ends the show. A Studio failure never delays the
relay. `<state_dir>/studio.json` tells HitIt the Studio state of each target.

## Base components

| Component | Status | Location | Reason |
|---|---|---|---|
| Studio client | reuse | `/home/citizen/build/musicindex-studio/crates/app-client` | `Client::connect`, `shows`, `set_live_value`, `set_status`, `remove_live_value_of` and `Error` at the pin of ADR 0020 item 1. |
| Studio module of the publisher | extend | `src/studio.rs` | Task 002 put the key path, the pairing and the live value origin here. The worker and `studio end` go in the same module. |
| CLI parser | extend | `src/main.rs` | `Cli::parse` and the `studio` command of task 002 own the command line. `run_cli` starts the relay publisher, and starts the Studio worker after it. |
| Configuration | reuse | `src/config.rs` | `PublisherConfig::studio`, `PublisherTarget::studio_live_item_guid` and `check_event_ownership` from task 002. |
| Atomic file write | reuse | `src/config.rs` | `write_config_text_atomic` writes a temporary file and renames it. Use it, or make it general for any path, for `studio.json`. Do not copy it. |
| Retry with backoff | extend | `src/relay.rs` | `DEFAULT_INITIAL_BACKOFF` and `DEFAULT_MAX_BACKOFF` give the relay backoff. The Studio retry policy is a struct with the same form, so a test gives short times. Do not change the relay behavior. |
| URL encoding | reuse | `src/relay.rs` | `build_url` uses `reqwest::Url`. Use `Url::path_segments_mut` and `Url::query_pairs_mut` for the two addresses. |
| Stub Studio in tests | new | `tests/studio.rs` | Searched `tests/relay.rs` (`StubServer`, relay JSON only) and `musicindex-studio/crates/app-client/tests/common/mod.rs` (a test helper of a different crate, not exported). Extend the stub of task 002 in `tests/studio.rs`. Copy the wrapper encryption of `encrypt_for` in `app-client/tests/protocol.rs`. |

## Files To Read

- ADR 0020, all of it.
- Task 002 and its diff: `git show HEAD -- src/studio.rs src/main.rs src/config.rs tests/studio.rs`.
- `/home/citizen/build/musicindex-studio/crates/app-client/src/client.rs`
  (`connect`, `shows`, `set_status`, `set_live_value`, `remove_live_value_of`,
  `grant_key`, `write`), `wire.rs` (the JSON of a show and of the wrapper),
  `error.rs`, and `tests/protocol.rs` (`encrypt_for`, `studio`).
- `src/main.rs`: `run_cli`, `run_watch_loop`, `emit_items`.
- `src/relay.rs`: `RelayPublisher::start_with_show_log`, the backoff constants
  and `build_url`.
- `tests/relay.rs`: `StubServer` and the tests that run the binary.
- AGENTS.md §5 Secret Handling and §6 Output Safety.

## Files To Change

- `src/studio.rs`, `src/main.rs`, and `src/config.rs` only if the atomic
  write must become general.
- `tests/studio.rs`.

Do not change `src/relay.rs`, `src/watcher.rs`, the producers, the units or
`Cargo.toml`. Do not change ADR 0020.

## Rules

1. **Addresses.** One public function gives the two `uri` values for a relay
   `endpoint` and an `event_id`:
   - `socket.io`: `{origin}/event?event_id={event_id}`
   - `musicindex`: `{origin}/v1/liveitems/{event_id}`

   `{origin}` is the live value origin of task 002. Encode the event ID in
   the path segment and in the query with `reqwest::Url`.
2. **The worker.** `run_cli` starts the Studio worker after the relay
   publisher, on its own `std::thread`, only when one or more targets have
   `studio_live_item_guid`. The worker never blocks the watch loop, the relay
   publisher or the shutdown. Do not join the worker thread at the exit of
   the service. With `--dry-run`, start no worker.
3. **Startup checks.** With a `[studio]` table and no `--state-dir`,
   `run_cli` stops with an error that names `--state-dir`, before the relay
   starts. With a target `guid` and no `[studio]` or no key file, the worker
   writes the state `not_paired` for that target and does nothing more for it.
4. **Start writes.** For each target with a `guid`, in this sequence:
   1. If the status file holds `ending` or `ended` with the same `guid`,
      stop for this target.
   2. `Client::shows`. Find the show with `item_guid` equal to the `guid`. If
      there is none, write `no_grant`, wait 60 s and read the shows again.
   3. `set_live_value(grant_id, socket.io uri, "socket.io")`.
   4. `set_live_value(grant_id, musicindex uri, "musicindex")`.
   5. `set_status(grant_id, ShowStatus::Live)`.
   6. Write the state `live`.

   Before each request, read the status file again and do step 1. A retry
   starts again at the step that failed.
5. **Errors (ADR 0020 item 7).** Put the error rules in one function that the
   worker and `studio end` use:
   - `Network` and `TooManyAttempts`: retry with backoff from 1 s, doubled to
     a maximum of 60 s. Stop after 10 minutes from the first failure of the
     sequence. Then write `failed` with the error code.
   - `NotGranted`, `VaultLocked`, `LiveValueInvalid`, `ClockWrong`,
     `KeyRequired`, `SignatureInvalid`: write `stopped` with the error code.
     Do not retry.
   - `Error::Other` with status 409 and code `draft_open`: write `waiting`
     with the code `draft_open`, and retry each 30 s with no time limit. Put
     the match in one function `is_draft_refusal`, because the pin moves to
     `Error::DraftWithChanges` later (ADR 0020 item 7).
   - Each other error: as `NotGranted`.

   Give the times through one policy struct. The service uses the times of
   this rule. A test gives short times.
6. **`studio end`.** Command:
   `musicindex-live-publisher studio end --config PATH --state-dir PATH --target NAME [--json]`.
   It writes `ending`, finds the grant as rule 4 step 2 (with no wait: no
   grant is an error with the code `no_grant`), and then does
   `set_status(Ended)`, `remove_live_value_of("socket.io")` and
   `remove_live_value_of("musicindex")`. It then writes `ended`. It uses the
   error rules of rule 5. During a `draft_open` wait it continues until the
   writes succeed or the process gets a signal. Do not add a signal handler:
   the default action of `SIGTERM` and `SIGINT` stops the process. The exit
   status is 0 only after `ended`. `--json` prints one object with `ok`,
   `state` and, on an error, `code` and `error`.
7. **Status file.** `<state_dir>/studio.json`:

   ```json
   {
     "version": 1,
     "clock_warning_secs": null,
     "targets": {
       "main": {
         "item_guid": "…",
         "state": "live",
         "code": null,
         "message": null,
         "updated_at": "2026-12-07T19:00:00Z"
       }
     }
   }
   ```

   - `state` is one of `not_paired`, `no_grant`, `starting`, `waiting`,
     `live`, `failed`, `stopped`, `ending`, `ended`.
   - `code` is the Studio error code or `draft_open`, else `null`.
   - For `draft_open`, `message` is
     "Write or discard the draft of this feed in Studio". Else it is `null`
     or the error text of the crate.
   - `clock_warning_secs` holds the seconds of the last clock warning of
     the crate, else `null`.
   - A write changes only the record of its own target and keeps each other
     record. It holds the lock of the main session choices.
   - The file holds no key, no pairing text, no signed event, no grant vault
     key and no request body.
8. **Logs.** One `tracing` line for each state change, with the target name,
   the state and the code. Never log a key, a header or a body.
9. Each new public item has a doc comment. Comments use Simplified Technical
   English (`/home/citizen/.agents/skills/asd-ste100/SKILL.md`). Read
   `/home/citizen/.agents/skills/rust-dev/SKILL.md` before you write Rust.
10. Do not commit. Do not run `git add`. The main session reviews the diff and
    commits.

## Acceptance Criteria

All criteria are mechanical. Each Studio test uses a stub Studio on
`http://127.0.0.1:PORT` that answers the wrapper with a grant key encrypted
for the public key of the test key file, as `encrypt_for` does.

1. A test: the addresses of rule 1 for `https://api.musicindex.org/x` and the
   event ID `a b/c` encode the event ID in the path and in the query.
2. A test: the start writes send `PUT live-value` with `socket.io`, then
   `PUT live-value` with `musicindex`, then `PUT status` with `live`, with the
   two addresses of rule 1. The status file then holds `live`.
3. A test: `studio end` sends `PUT status` with `ended`, then `DELETE
   live-value` with `socket.io`, then with `musicindex`. The status file then
   holds `ended`, and the exit status is 0.
4. A test: an answer 404 stops the writes after one request. The status
   file holds `stopped` and the code.
5. A test with short policy times: 503 answers retry with backoff, and stop
   with `failed` after the time limit.
6. A test with short policy times: two 409 `draft_open` answers and then 200
   give `waiting` with the code `draft_open` and the message of rule 7, and
   then `live`. The time limit of rule 5 does not stop the wait.
7. A test: an `ended` record with the same `guid` stops the start writes. A
   record with a different `guid` does not.
8. A test: no grant with the `guid` gives `no_grant`, and the worker reads the
   shows again.
9. A test: the status file of each test above holds no byte of the key file
   and no `Authorization` value.
10. A test that runs the binary with the relay stub of `tests/relay.rs` and a
    stub Studio that waits 10 s before each answer: the relay gets the first
    payload in less than 3 s.
11. A test: a `[studio]` table with no `--state-dir` stops the service with
    an error that names `--state-dir`.
12. The gate passes: `cargo fmt --all -- --check`,
    `cargo clippy --workspace --all-targets -- -D warnings`,
    `cargo test --workspace`.

Visual: none.

## Report

Give the changed files, the test names that you added, the gate output
summary, and each point where you did not follow a rule, with the reason.

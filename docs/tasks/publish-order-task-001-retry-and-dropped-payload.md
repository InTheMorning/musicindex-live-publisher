# Publish Order Task 001: The Retry Reads The Queue, And A Dropped Payload Stops The Second Send

Status: Implemented - 2026-11-27. ADR 0034 §The Second Send and ADR 0011 govern this task.

Each criterion is mechanical. No visual check applies to this task.

Operator choice, 2026-11-27: this task corrects two defects from the review of ADR 0034 of 2026-11-25. It is a defect
correction, so it has no new ADR.

Operator choice, 2026-11-27: two tests are regression tests, and they pass also before the change. An accepted dead
block already replaces `last_accepted`, so the dead block test cannot fail first. Queued payloads with no retry already
keep their sequence. The criterion "each test fails before the change" applies to the two defect tests only.

## Result

- During a retry, `run_publish` takes the first `Publish` from `waiting` before it reads the channel. The other queued
  commands stay in their sequence for the worker loop. An image of a different play from the channel also goes into
  `waiting`. Before the change, the retry discarded it.
- `run_publish` records the play of each send in `WorkerContext::newest_play`. Thus each path that sends a payload,
  also the keepalive path, updates it. The second send check compares the play with it.
- A `held` reply of the stub in `tests/display.rs` keeps a publish request open. With it, a test puts commands into
  the channel in a known sequence.
- `a_retry_takes_a_queued_payload_before_a_newer_payload_of_the_channel` and
  `a_dropped_payload_stops_the_second_send_of_an_older_play` fail before the change.
  `queued_payloads_keep_their_sequence` and `a_dead_block_stops_the_second_send_of_an_older_play` pass before and
  after the change.

## Goal

The payload worker of `src/relay.rs` does not send an older payload after a newer payload. A payload that the relay
refuses permanently stops the second send of the play before it.

## Context

- `publish_worker` keeps the queue `waiting`. The second send check (the arm `WorkerCommand::PayloadImage`) moves each
  command of the channel into `waiting`. When the queue has a `Publish`, the check stops, and the loop takes the
  commands from `waiting` in their order.
- `run_publish` retries a payload with backoff. During the backoff it reads only `ctx.receiver`. A `Publish` from the
  channel replaces the payload in the retry. It does not read `waiting`.
- `wait_for_image` reads `waiting` before the channel. Only a payload with no drop file image waits, so a payload with a
  drop file image goes to `run_publish` immediately.
- `run_keepalive` puts only `PayloadImage` commands into `waiting`.
- `run_publish` gives `PublishAttempt::Dropped` for `PublishOutcome::Dropped` (for example HTTP 413) and for an invalid
  request (`Err`). After `Dropped`, `last_accepted` keeps the payload of the play before it.

### Defect 1: An Older Payload Goes After A Newer Payload

1. Play A is accepted. Payloads B and C come on the channel. B has a drop file image.
2. The image of play A arrives. The second send check moves B and C into `waiting`, finds a newer `Publish`, and stops.
3. The loop takes B. B does not wait, so `run_publish(B)` starts. The relay gives a retryable error.
4. Payload D comes on the channel during the backoff. D replaces B. The relay accepts D.
5. The loop takes C from `waiting` and sends it. C replaces D on the relay, but D is the newest track.

### Defect 2: A Dropped Newer Payload Leaves The Older Play Open

1. Play 1 is accepted with no image. Payload 2 (play 2) comes, and the relay gives HTTP 413.
2. `last_accepted` is still the payload of play 1.
3. The image of play 1 arrives. `second_send_applies` gives true, and the worker sends payload 1 again.

ADR 0034 §The Second Send permits the second send "only while that play is the newest payload of the target". After
step 1, play 2 is the newest payload, accepted or not.

## The Rule

### The Retry

- During a retry, `run_publish` takes each command from `waiting` before it reads the channel. The commands keep their
  order.
- A `Publish` from `waiting` replaces the payload in the retry, the same as a `Publish` from the channel. The backoff
  starts again.
- A `Producer` command and a `PayloadImage` command from `waiting` have the same effect as from the channel at this time.
- When `waiting` is empty, the retry reads the channel as it does at this time.
- The same rule applies to each other function that sends a payload and reads the channel while `waiting` can hold a
  `Publish`. Report each function that you change.

### The Newest Play

- The worker keeps the play of the newest payload that it took, accepted, dropped or replaced.
- The second send occurs only when its play is that newest play. A dropped payload thus stops the second send of each
  older play.
- A payload with no `play_id` (for example the dead block) is also the newest payload. After it, no older play gets a
  second send.
- The keepalive republish of ADR 0029 does not change. It still sends `last_accepted`.

## Base components

| Component | Status | Location | Reason |
| --- | --- | --- | --- |
| Payload worker | extend | /home/citizen/build/musicindex-live-publisher/src/relay.rs | `publish_worker`, `run_publish` and `second_send_applies` get the two rules. |
| Relay stub of the display tests | reuse | /home/citizen/build/musicindex-live-publisher/tests/display.rs | `Stub`, `payable_payload`, `paired_track` and `error_reply` give the relay answers. |

## Files To Inspect

- `docs/adr/0034-the-payload-image-falls-back-to-the-relay-copy-of-the-picture.md` §The First Send Waits For The
  Picture and §The Second Send
- `src/relay.rs`: `publish_worker`, `run_publish`, `wait_for_image`, `run_keepalive`, `second_send_applies`
- `tests/display.rs`: the ADR 0034 tests at the end of the file, for example
  `a_newer_payload_stops_the_second_send`

## Files Likely To Change

- `src/relay.rs`
- `tests/display.rs`

## Do Not Touch

- The relay HTTP client (`RelayClient`) and the outcome of each HTTP status.
- The display worker and the pairing of ADR 0039.
- The show log rules of ADR 0017. The second send still adds no show log line.
- Each producer crate.
- `docs/adr/`, `AGENTS.md`, `docs/README.md`.

## Acceptance Criteria

Mechanical. Each item is a test:

- A test reproduces Defect 1: the relay gets D last, and C does not go to the relay after D. A unit test in
  `src/relay.rs` that fills `waiting` before the call is permitted, because the channel timing of an integration test
  is not stable.
- A test: with B and C in `waiting` and no retryable error, the relay gets B, then C. The order does not change.
- A test reproduces Defect 2: play 1 is accepted with no image, the relay gives HTTP 413 for play 2, then the display
  state of play 1 has an image URL. The relay gets no second send of play 1.
- A test: play 1 is accepted with no image, then the dead block is accepted, then the image of play 1 arrives. The
  relay gets no second send of play 1.
- Each test fails before the change. Report the failure output of each test before the change.
- The existing tests of `tests/display.rs` pass with no change of their assertions.
- The full gate passes.

## Test Commands

```bash
cargo fmt --all -- --check
cargo build --workspace
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

## Escalation Triggers

- The fix needs a change of the HTTP outcome of a relay status. Stop and report.
- The fix changes the keepalive republish of ADR 0029. Stop and report.
- An existing test needs a changed assertion. Stop and report the test and the cause.

A delegate does not commit. The publisher session reads the diff, runs the gate and makes the commit. Write prose and
code comments in Simplified Technical English (`/home/citizen/.agents/skills/asd-ste100/SKILL.md`).

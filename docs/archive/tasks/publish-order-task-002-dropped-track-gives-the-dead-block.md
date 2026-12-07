# Publish Order Task 002: A Dropped Track Payload Gives The Dead Block

Status: Implemented - 2026-11-28. ADR 0029 §Publisher Behavior and ADR 0033 govern this task.

Each criterion is mechanical. No visual check applies to this task.

Operator choice, 2026-11-28: this task corrects a defect. ADR 0029 §Publisher Behavior states that the publisher
"does not keep the block of the last track, because that block pays the last artist". A dropped payload breaks that
rule, so the task has no new ADR.

## Result

- `publish_or_dead` in `src/relay.rs` sends a payload with `run_publish` and applies the rule of this task. Each path
  that sends a payload uses it: the worker loop, the second send, the `Publish` arm of `run_keepalive` and
  `republish_last_accepted`. Thus a newer payload that replaces a second send or a republish during a retry also gets
  the rule.
- The review of 2026-11-28 gave two changes of the rule. Each has a test that fails without it:
  - A dropped dead block of the watcher also stops the keepalive when `last_accepted` is not the dead block.
  - A newer payload that replaces the dead block of this rule in its retry gets the rule again.
- Open, from the same review:
  - A relay reply that the publisher cannot read gives `Dropped` and no show log entry. This occurred before this task.
    The rule then sends the dead block, which is safe.
  - Two tests can pass with no test of the rule if a thread stops for more than their quiet time:
    `relay_dropped_dead_block_stops_keepalive_until_a_publish_succeeds` and
    `a_dropped_second_send_of_the_same_value_does_not_publish_a_dead_block`. They cannot fail by error.
- `dead_payload_with_log` is in `src/livevalue.rs`. The watcher and the payload worker use it.
- `RelayTarget` has the field `dead_block`.
- Seven new tests in `tests/relay.rs` fail when `publish_or_dead` does not apply the rule. The new second send test in
  `tests/display.rs` passes in the two conditions.
- Operator choice, 2026-11-28: two existing tests got a changed setup and no changed assertion.
  `relay_worker_survives_a_dropped_payload` now drops a dead block, so no second dead block takes the next reply.
  `an_oversized_payload_gives_a_dropped_entry` first sends an accepted payload with the same value, so the drop gives
  no dead block and no `clear` entry.

## Goal

When the relay drops a payload with a new value, the relay must not keep the value of the last accepted payload. The
payload worker publishes the dead block in place of the dropped payload. When the relay also drops the dead block, the
worker stops the keepalive, so the relay ends the lease.

## Context

- `run_publish` in `src/relay.rs` gives `PublishAttempt::Dropped` for `PublishOutcome::Dropped` (HTTP 413) and for an
  invalid request (`Err`). Each other status is retryable or fatal.
- After `Dropped`, the worker keeps `last_accepted` and `keepalive_interval`. Thus:
  1. Payload A of play 1 is accepted. Payload B of play 2 gets HTTP 413.
  2. The keepalive renews the lease, and the relay keeps A. Listeners pay the routes of A while play 2 plays.
  3. When a keepalive gets 409, `republish_last_accepted` sends A again.
- The same occurs when `run_keepalive` takes a `Publish` during a keepalive retry and the relay drops it. That path
  gives `KeepaliveAttempt::Idle`.
- A second send (ADR 0034 §The Second Send) and a republish have the same `value` as `last_accepted`. If the relay drops
  one of them, the relay keeps a block with the correct value. These conditions need no dead block.
- `livevalue::dead_payload` builds the dead block from `DeadBlockSettings`. `src/watcher.rs` adds a new block GUID
  and the show log facts of a `clear` entry (`dead_payload_with_log`). `RelayTarget` has no `DeadBlockSettings` at this time.
  `PublisherTarget` has the field `dead_block`.

## The Rule

### The Dead Block In Place Of A Dropped Payload

- When the relay drops a payload, the worker compares its `value` with the `value` of `last_accepted`.
- If the two values are not the same, or the worker has no `last_accepted`, the worker publishes the dead block immediately.
  - The dead block has the `eventGuid` of the dropped payload and a new `blockGuid` (ADR 0029).
  - Its title and its image come from the dead block settings of the target.
  - It has the show log facts of a `clear` entry, the same as the dead block of the watcher.
  - It goes through `run_publish` with its retry rules.
- If the two values are the same, the worker does not publish the dead block. This is the condition of a dropped second send
  or a dropped republish.
- The rule applies to each path that can drop a payload: the worker loop and the `Publish` arm of `run_keepalive`.
- A dropped dead block gets no second dead block.

### The Keepalive After A Dropped Dead Block

- If the relay drops the dead block, the worker sets `last_accepted` to `None` and stops the keepalive. A keepalive
  starts again only after a subsequent publish is accepted.
- The worker writes one error log line that names the target.

### What Does Not Change

- The HTTP outcome of each relay status.
- The second send rules of ADR 0034 and publish order task 001.
- The watcher. A subsequent drop file of the producer publishes as it does at this time.

## Base components

| Component | Status | Location | Reason |
| --- | --- | --- | --- |
| Payload worker | extend | /home/citizen/build/musicindex-live-publisher/src/relay.rs | `publish_worker`, `run_publish` and `run_keepalive` get the rule. |
| Relay target | extend | /home/citizen/build/musicindex-live-publisher/src/relay.rs | `RelayTarget` gets the dead block settings from `PublisherTarget`. |
| Dead block builder | reuse | /home/citizen/build/musicindex-live-publisher/src/livevalue.rs | `dead_payload` and `DeadBlockSettings`. Do not make a second builder. |
| Dead block with show log facts | extend | /home/citizen/build/musicindex-live-publisher/src/watcher.rs | Move `dead_payload_with_log` to a place that the worker and the watcher both use, for example `src/livevalue.rs`. |
| Relay stub of the display tests | reuse | /home/citizen/build/musicindex-live-publisher/tests/display.rs | `Stub`, `held`, `error_reply`, `payable_payload` and `sent_block_guids`. |

## Files To Inspect

- `docs/adr/0029-producer-liveness-dead-block-and-remote-value-title.md` §The Dead Block and §Publisher Behavior
- `docs/adr/0033-the-dead-block-has-one-unreachable-destination.md`
- `docs/archive/tasks/publish-order-task-001-retry-and-dropped-payload.md`
- `src/relay.rs`: `RelayTarget`, `run_publish`, `run_keepalive`, `republish_last_accepted`, `publish_worker`
- `src/livevalue.rs`: `dead_payload`, `is_dead_block`
- `src/watcher.rs`: `dead_payload_with_log`, `fresh_guid`
- `tests/display.rs` and `tests/relay.rs`: each `RelayTarget` literal

## Files Likely To Change

- `src/relay.rs`
- `src/livevalue.rs`
- `src/watcher.rs`
- `tests/display.rs`
- `tests/relay.rs` (the `RelayTarget` literals only)

## Do Not Touch

- The relay HTTP client outcomes in `RelayClient::publish_value`.
- The dead block constants of ADR 0033.
- The display worker and each producer crate.
- `docs/adr/`, `AGENTS.md`, `docs/README.md`.

## Acceptance Criteria

Mechanical. Each item is a test in `tests/display.rs` or `tests/relay.rs`:

- A test: payload A is accepted, and payload B with different routes gets HTTP 413. The next metadata request is the
  dead block, with a `blockGuid` that is not the `blockGuid` of A or B. This test fails before the change.
- A test: after the steps of the first test, a keepalive gets 409. The republish is the dead block, not A. This test
  fails before the change.
- A test: payload A is accepted, B gets HTTP 413 and the dead block also gets HTTP 413. No keepalive goes out for at
  least two keepalive intervals. A subsequent accepted payload starts the keepalive again. This test fails before the
  change.
- A test: a dropped second send of A gives no dead block.
- A test: during a keepalive retry, a `Publish` of B gets HTTP 413. The next metadata request is the dead block.
- A test: the dead block of this rule writes one show log `clear` entry.
- Report the failure output of each test that must fail before the change.
- The existing tests pass with no change of their assertions. A `RelayTarget` literal can get the new field.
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
- The fix needs a change in the watcher other than the move of `dead_payload_with_log`. Stop and report.
- An existing test needs a changed assertion. Stop and report the test and the cause.

A delegate does not commit. The publisher session reads the diff, runs the gate and makes the commit. Write prose and
code comments in Simplified Technical English (`/home/citizen/.agents/skills/asd-ste100/SKILL.md`).

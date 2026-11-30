# Watch Events Task 001: The Watcher Reads Each Change Of A Drop File

Status: Implemented - 2026-11-29.

Operator choice, 2026-11-29: correct this defect. It is a defect correction, so it has no ADR. ADR 0029 §Publisher
Behavior governs the result: the last block must not stay payable after a change that the watcher did not read.

Each criterion is mechanical.

## Goal

The watcher reads each upsert and each remove of a drop file. It does not ignore an event because an earlier event of
the same kind on the same path came less than 75 ms before. The payload equality check ignores a duplicate read
of the same content.

## Context

- `Debouncer::is_duplicate` (`src/watcher.rs`) drops an event when the last event on the same path had the same kind
  and came less than `DEFAULT_DEBOUNCE_WINDOW` (75 ms) before. It drops the event before the watcher reads the file.
- Failure 1: a producer writes track A, then track B in less than 75 ms. The watcher drops the upsert of track B.
  The relay keeps the block of track A, which pays the artist of track A while track B plays. The keepalive continues.
- Failure 2 (since commit `27495c4`): a file that the publisher cannot use replaces track A, and the publisher sends
  the dead block. A valid file follows in less than 75 ms. The watcher drops it, and the dead block stays.
- The debouncer has no other function. One write gives more than one inotify event (create, modify, rename). Each
  of these events reads the same content. `payload_for_upsert` then finds `block.last_payload == payload` and returns
  no payload. `LiveValuePayload` equality ignores `log`, so a new `observed_at` does not make a new payload.
- A second remove finds no entry in `path_targets` and gives no payload. A second unusable file also gives no payload.
- The independent review of commit `27495c4` found this defect. It was present before that commit.

## The Rule

- Delete `Debouncer`, the field `debouncer`, `DEFAULT_DEBOUNCE_WINDOW` and its export in `src/lib.rs`.
- Delete the parameter `debounce_window` of `DropWatcher::new` and `DropWatcher::new_targets`. Change each caller in
  `src/` and in `tests/`. Do not keep a parameter that the code does not use.
- If `process_event` no longer uses its parameter `now`, delete that parameter too, and change each caller.
- Keep the check `is_final_drop_file`, the payload equality check and the block GUID rules with no change.
- A duplicate inotify event of one write must not publish a second payload, and must not change the `blockGuid`.
- Change `docs/architecture/internal-map.md` step 3, which says that `DropWatcher` ignores a second event in 75 ms.

## Base components

| Component | Status | Location | Reason |
| --- | --- | --- | --- |
| Drop file watcher | extend | /home/citizen/build/musicindex-live-publisher/src/watcher.rs | The watcher loses the debouncer. The payload equality check stays the only duplicate filter. |
| Payload equality | reuse | /home/citizen/build/musicindex-live-publisher/src/livevalue.rs | `LiveValuePayload` equality ignores `log`. |
| Watcher tests | extend | /home/citizen/build/musicindex-live-publisher/tests/watcher.rs | The debounce test changes to the new rule. |

## Files To Inspect

- `src/watcher.rs`
- `src/livevalue.rs`, `impl PartialEq for LiveValuePayload`
- `src/main.rs`, the calls of `DropWatcher::new_targets` and `process_event`
- `src/lib.rs`
- `tests/watcher.rs`, `tests/showlog.rs` and each other test that calls `DropWatcher::new`
- `docs/adr/0029-producer-liveness-dead-block-and-remote-value-title.md`, §Publisher Behavior

## Files Likely To Change

- `src/watcher.rs`
- `src/lib.rs`
- `src/main.rs`
- `tests/watcher.rs`, and each test file that calls `DropWatcher::new` or `DropWatcher::new_targets`
- `docs/architecture/internal-map.md`

## Do Not Touch

- The display path, the relay worker and the producers
- Each ADR, `AGENTS.md` and `docs/README.md`

## Acceptance Criteria

Each criterion is mechanical.

1. A test in `tests/watcher.rs`: track A, then track B 10 ms after it on the same path. The watcher gives two payloads.
   The second payload has the title of track B and a new `blockGuid`.
2. A test in `tests/watcher.rs`: track A, then a file that the publisher cannot use, then track A again, each 10 ms
   apart. The watcher gives the track block, the dead block, then the track block with a new `blockGuid`.
3. A test in `tests/watcher.rs`: one write of track A, then three upserts of the same path with no change of the file.
   The watcher gives one payload only.
4. A test in `tests/watcher.rs`: two removes of the same path give one dead block only.
5. The test `watcher_debounces_same_action_on_same_path` is deleted or changed to criterion 3. No test refers to a
   debounce window.
6. `grep -rn -i debounce src tests` gives no result.
7. A failure message of each new test cites ADR 0029 §Publisher Behavior.
8. Each other test that passed before passes.
9. `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace`
   pass.

## Rules For The Delegate

- Write each code comment and each document change in Simplified Technical English. Read
  `/home/citizen/.agents/skills/asd-ste100/SKILL.md`.
- Do not commit. Leave the change in the working tree, and report the files that you changed and the check results.
- Do not make an architecture decision. If a rule of this task does not fit the code, stop and report.

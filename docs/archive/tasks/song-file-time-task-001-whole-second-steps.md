# Song File Time Task 001: Each Song File Write Gets A New Whole Second

Status: Implemented - 2026-11-29. ADR 0008 §The Song File For `butt` governs this task (revision of 2026-11-29).

Each criterion is mechanical. The stream check is in `docs/runbooks/mixxx-vps-log.md`, and this task does not own it.

## Goal

The Mixxx producer gives each write of the song file (`now-playing.txt`) a modification time in a new whole second.
Thus `butt` reads each write, also when the empty line of a stop and the line of the next play come in one second.

## Context

- `butt` 1.47.0 checks the song file one time each second. It skips the file when `st_mtime` (whole seconds) is equal
  to the value of its last read. On 2026-11-29 at 22:44 UTC, the producer wrote the empty line and the next play
  0.6 seconds apart. `butt` read the empty line, and the play did not get to the stream.
- `OutputFile` (`now-playing-drop/src/sink.rs`) writes through `write_atomic`: a temporary file, then a rename. The
  rename keeps the modification time of the temporary file. `OutputFile` skips a write when the content did not change.
- `mixxx-now-playing/src/main.rs` makes the song file with `OutputFile::new(&config.txt_file)`. The startup write and
  the exit write (`ShutdownCleanup`, and `ensure_empty_file` if it writes the song file) also write this file.
- The station producer and the other outputs do not need this rule. Do not change their behavior.

## The Rule

- Extend `OutputFile` with an option for whole-second steps. Select the name, for example
  `OutputFile::with_whole_second_steps(path)`. A sink with the option keeps the whole second of its last write.
- At each write with the option: write the temporary file, then read its modification time. If its whole second is
  equal to or less than the last whole second, set the modification time of the temporary file to the last whole
  second plus one (`std::fs::File::set_modified`). Then rename.
- The first write of a sink has no last second. It keeps the clock time.
- A skipped write (equal content) does not change the last second.
- Each write of the song file in `mixxx-now-playing` uses the option. That includes the startup write and the exit
  write if they go to the same file. If one of them cannot use the same sink, stop and report.
- Do not make a second copy of `write_atomic`. Extend it or add a parameter.
- A failure of `set_modified` is an error of the write, with `.context(...)`.

## Base components

| Component | Status | Location | Reason |
| --- | --- | --- | --- |
| Atomic output file | extend | /home/citizen/build/musicindex-live-publisher/now-playing-drop/src/sink.rs | `OutputFile` gets the whole-second option. |
| Mixxx song file writes | extend | /home/citizen/build/musicindex-live-publisher/mixxx-now-playing/src/main.rs | The song file sink uses the option. |

## Files To Inspect

- `docs/adr/0008-display-path.md`, §The Song File For `butt`
- `now-playing-drop/src/sink.rs`
- `mixxx-now-playing/src/main.rs`

## Files Likely To Change

- `now-playing-drop/src/sink.rs`
- `mixxx-now-playing/src/main.rs`

## Do Not Touch

- `liquidsoap-now-playing/` and the publisher in `src/`
- Each ADR, `AGENTS.md` and `docs/README.md`

## Acceptance Criteria

Each criterion is mechanical.

1. A test in `sink.rs`: a sink with the option writes three different contents with no pause. The whole seconds of the
   three modification times increase strictly.
2. A test in `sink.rs`: a sink with the option writes equal content two times. The second call does not change the
   modification time.
3. A test in `sink.rs`: a sink with no option keeps the clock time. Its behavior does not change.
4. A test in `mixxx-now-playing`: a `Null` state and the next play written with no pause give two song file writes with
   different whole seconds of the modification time.
5. A failure message of each new test cites ADR 0008 §The Song File For `butt`.
6. Each test that passed before passes.
7. `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace`
   pass.

## Rules For The Delegate

- Write each code comment in Simplified Technical English. Read `/home/citizen/.agents/skills/asd-ste100/SKILL.md`.
- Do not commit. Leave the change in the working tree, and report the files that you changed and the check results.
- Do not make an architecture decision. If a rule of this task does not fit the code, stop and report.

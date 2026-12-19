# Windows Preparation Task 001: Changes That Need No ADR

Status: Implemented - 2026-12-18. Open: no Windows host ran the tests.

The criteria are mechanical. This task has no visual criterion.

## Goal

The orchestrator sent the Windows research of musicindex-research commit `57dd629`
(`research_notes/windows/README.md` and `research_notes/windows/publisher-survey.md`). The operator has not decided
Windows support. This task does only the work that needs no ADR and does not change the Linux behavior.

This task does not choose the Windows service model, the Windows paths, the Windows stop path or the file permission
rule. Those need an ADR after the decision of the operator.

## Base components

| Component | Status | Location | Reason |
| --- | --- | --- | --- |
| Shutdown signal handler | extend | mixxx-now-playing/src/main.rs | `install_signal_flags` gets a Unix gate. Off Unix, the same function gives the flag and the wake channel with no handler. |
| Mixxx process check | extend | mixxx-now-playing/src/main.rs | `MixxxLiveness` and the `/proc` scan of the producer. The scan takes its root as an argument, so a test can give a fake `/proc`. |
| Manifest item path | extend | station-import/src/lib.rs | The four places that write `ManifestItem::path` use one function. |
| Test gates | extend | tests/grant.rs | The existing tests get `cfg(unix)`. The other test files in §Files To Change get the same gate. No test is copied. |

## Files To Change

- `.gitattributes` (new).
- `mixxx-now-playing/Cargo.toml`: `signal-hook` is a dependency only for `cfg(unix)`.
- `mixxx-now-playing/src/main.rs`, `mixxx-now-playing/src/lock.rs`, `mixxx-now-playing/tests/lifecycle.rs`.
- `station-import/src/lib.rs`, `station-import/tests/import.rs`.
- `tests/grant.rs`, `tests/hitit_grant_contract.rs`, `tests/setup_helper.rs`, `tests/slot_text_check.rs`.
- `docs/README.md`.

## Changes

1. The Mixxx producer imports `signal_hook` only on Unix. Off Unix, no signal sets the shutdown flag. A stop ends the
   process without cleanup until an ADR gives the Windows stop path.
2. The process check gives `Running`, `Absent` or `Unknown`. Only Linux reads `/proc`. A `/proc` that the producer
   cannot read gives `Unknown`. The producer stops only on `Absent`. On Linux, this is the same behavior as before,
   because a failed read of `/proc` gave "running" before.
3. `manifest.json` writes `/` between the parts of each item path on each platform.
4. `.gitattributes` gives LF line endings to each text file. The audio and image fixtures are binary.
5. Each test that needs a Unix mode, a Unix symbolic link, a shell script, `kill` or `/bin/sleep` has a `cfg(unix)`
   gate. The four root test files are Unix-only as one file. Portable grant cases need the Windows file permission
   rule first.

## Mechanical Criteria

1. `proc_scan_finds_mixxx_by_a_case_insensitive_name`, `proc_scan_without_mixxx_is_absent_and_skips_this_process`
   and `proc_scan_without_a_readable_root_is_unknown` (unit tests in `mixxx-now-playing/src/main.rs`) pass.
2. `an_unknown_process_state_keeps_the_producer_running` passes. Only `Absent` stops the producer.
3. `process_state_off_linux_is_unknown` compiles only off Linux. A Windows host must run it.
4. `manifest_path_uses_a_slash_on_each_platform` (unit test in `station-import/src/lib.rs`) passes.
5. `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings` and
   `cargo test --workspace` pass on Linux.
6. `cargo check --workspace --all-targets --target x86_64-pc-windows-gnu` passes with no error and no warning.

## Result Of The Windows Compile Check

The sandbox cannot write `~/.rustup`. The check used a second rustup home in `target/win-rustup`, with the
`x86_64-pc-windows-gnu` target and the `mingw-w64` compiler of the host. The session deleted that folder and
`target/win-check` after the check.

- All crates except `station-import` compile for Windows, with all targets. Bundled SQLite and `aws-lc-sys` build
  with `x86_64-w64-mingw32-gcc`.
- At musicindex-lib `cd21d45`, `station-import` stopped in `musicindex-convert`. Lib pin task 001 moved the pin to
  `ffd2899` on 2026-12-18. After that change, `cargo check --workspace --all-targets --target x86_64-pc-windows-gnu`
  passes with no error and no warning. Three test items in `station-import/tests/import.rs` got a `cfg(unix)` gate,
  because only Unix tests use them.
- The check did not run Clippy for Windows. The second rustup home has no Clippy.
- The check did not use the MSVC target. That target needs a Windows host or a Windows CI runner.

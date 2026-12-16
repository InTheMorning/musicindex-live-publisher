# Show Value Task 002: The Show Value Commands

Status: Complete - 2026-12-15. The main session reviewed the diff and ran the gate.

Operator choice, 2026-12-15 (main session): item 5 first named a route with
no `route_type`. `PaymentRoute` makes each field optional, and R-SHOW-1
states no field check. The case is now a route that the parser of R-SHOW-1
rejects.

All criteria are mechanical. This task changes only the files in §Files To
Change. The main session changes the other documents.

## Goal

The publisher gets the commands `show-value set` and `show-value clear` of
ADR 0052 R-SHOW-5. HitIt calls them to write and delete the show value file
that the Mixxx producer reads (task 001).

Read these sections first:

- `docs/adr/0052-the-mixxx-producer-pays-the-show-recipients.md`, R-SHOW-1
  and R-SHOW-5.
- `docs/adr/0050-each-outside-input-has-a-byte-limit.md` R-READ-1 to
  R-READ-3.
- `src/main.rs`: `main`, `Cli::parse`, `enum Command`, `wants_json_errors`,
  `parse_config_show`, `run_cli`, `handle_command_error` and
  `command_exit_code`.
- `tests/hitit_grant_contract.rs`, as the pattern for a contract test.

## Base components

| Component | Status | Location | Reason |
| --- | --- | --- | --- |
| Show value parser | extend | now-playing-drop/src/show_value.rs | The command must use the parser of the producer (R-SHOW-5 item 1). Move the checks of `read_show_value` into one parse function and add an encoder that uses it. |
| Atomic write | reuse | now-playing-drop/src/sink.rs | `write_atomic` writes a temporary file in the same folder and renames it (R-SHOW-1 item 2). |
| File delete | reuse | now-playing-drop/src/sink.rs | `remove_file_if_exists` makes a missing file a success (R-SHOW-5). |
| CLI parser | extend | src/main.rs | `Cli::parse` gets the `show-value` command, with the pattern of `parse_config_show`. |
| Command error and exit code | extend | src/main.rs | `command_exit_code` gets a branch for the new error type. `handle_command_error` already writes the `error` field. |
| Contract test | extend | tests/hitit_grant_contract.rs | Do not copy the file. Write `tests/hitit_show_value_contract.rs` with the same approach, without the relay stub, because the commands send no relay request. |

## Steps

1. In `now-playing-drop/src/show_value.rs`:
   - Add `pub const SHOW_VALUE_FILE_NAME: &str = "show-value.json";` and use
     it in `show_value_path`.
   - Move the parse and the checks of `read_show_value` into
     `fn parse_show_value(bytes: &[u8]) -> Result<ShowValue, String>`.
     `read_show_value` calls it and adds `ADR 0052 R-SHOW-1:` and the path
     to the error text, as now. The behavior of `read_show_value` does not
     change.
   - Add `pub fn encode_show_value(remote_percentage: f64, routes_json: &str)
     -> anyhow::Result<Vec<u8>>`. It makes these steps in this sequence:
     1. If `routes_json` is longer than `MAX_SHOW_VALUE_BYTES`, return an
        error. Do not parse it.
     2. Parse `routes_json` as a JSON array. Each other JSON value is an
        error.
     3. Make the object `{"schema": SHOW_VALUE_SCHEMA, "remote_percentage":
        N, "value_routes": ARRAY}` and serialize it with
        `serde_json::to_vec_pretty`.
     4. If the bytes are longer than `MAX_SHOW_VALUE_BYTES`, return an error.
     5. Give the bytes to `parse_show_value`. Return its error, if any.
     6. Return the bytes.
     Each error text starts with `ADR 0052 R-SHOW-1:`.
   - Give each new public item a doc comment that names ADR 0052.
2. Add the module `src/show_value.rs` to the publisher library and declare
   it in `src/lib.rs`. Add `now-playing-drop = { path = "now-playing-drop" }`
   to the root `Cargo.toml`. The module holds:
   - `pub enum ShowValueError { Input(String), ConfigMissing(PathBuf),
     Write(String) }` with `Display` and `std::error::Error`. Each `Display`
     text starts with `ADR 0052 R-SHOW-5:`.
   - `pub const EXIT_SHOW_VALUE_INPUT: i32 = 11;`,
     `pub const EXIT_SHOW_VALUE_CONFIG_MISSING: i32 = 12;` and
     `pub const EXIT_SHOW_VALUE_WRITE: i32 = 13;`, and
     `impl ShowValueError { pub fn exit_code(&self) -> i32 }`.
   - `pub struct ShowValueResult { pub action: &'static str, pub path:
     PathBuf }`, with `Serialize`. `action` is `"set"` or `"clear"`.
   - `pub fn set_show_value(config: &Path, remote_percentage: &str,
     routes_json: &str) -> Result<ShowValueResult, ShowValueError>`:
     1. If `config` is not an existing file, return `ConfigMissing`. Do not
        read the file.
     2. Parse `remote_percentage` as `f64`. A text that is not a number is
        `Input`.
     3. Call `encode_show_value`. An error is `Input`.
     4. Write the bytes with `now_playing_drop::sink::write_atomic` to
        `SHOW_VALUE_FILE_NAME` in the folder of `config`. An error is
        `Write`.
   - `pub fn clear_show_value(config: &Path) -> Result<ShowValueResult,
     ShowValueError>`: step 1 as above, then
     `now_playing_drop::sink::remove_file_if_exists`. An error is `Write`.
   - The folder of `config` is `config.parent()`. An empty parent is the
     current folder. Do not change the path in other ways.
3. In `src/main.rs`:
   - Add `Command::ShowValue(ShowValueCommand)` with the variants `Set
     { config, remote_percentage: String, routes_json: String, json }` and
     `Clear { config, json }`.
   - In `Cli::parse`, match `show-value` and call a new
     `parse_show_value(args)`. The subcommand is `set` or `clear`. `set`
     requires `--config`, `--remote-percentage` and `--routes-json`.
     `clear` requires `--config`. Each command accepts `--json`. Use
     `next_path` for `--config`. A missing flag, a missing value, an
     unknown flag or an unknown subcommand is a plain `anyhow` error,
     thus exit 1.
   - `--config` has no default value for these commands. R-SHOW-5 gives it
     as a required flag.
   - In `main`, extend `grant_json` so that it is also true when the first
     argument is `show-value` and an argument is `--json`. Rename the
     variable to `early_json`. Parse errors then give the `error` field.
   - In `wants_json_errors`, add the `json` field of the two commands.
   - In `run_cli`, call `set_show_value` or `clear_show_value`. On success,
     with `--json`, print the `ShowValueResult` as one JSON object. Without
     `--json`, print `action=VALUE` and `path=VALUE`, one line each.
   - In `command_exit_code`, add a branch that downcasts to
     `ShowValueError` and returns `exit_code()`.
4. Add `tests/hitit_show_value_contract.rs` with the tests of §Acceptance
   Criteria. Each test runs the built binary with
   `env!("CARGO_BIN_EXE_musicindex-live-publisher")` in a temporary folder.
5. Add the unit tests for `encode_show_value` to
   `now-playing-drop/src/show_value.rs`.
6. Set the status line of this file to
   `Implemented - DATE, pending review`.

## Files To Change

- `now-playing-drop/src/show_value.rs`, and `now-playing-drop/src/lib.rs` if
  an export needs it.
- `src/show_value.rs` (new), `src/lib.rs`, `src/main.rs`.
- `Cargo.toml` (root): the `now-playing-drop` path dependency only.
  `Cargo.lock` changes as Cargo makes it.
- `tests/hitit_show_value_contract.rs` (new).
- This task file, the status line only.

## Acceptance Criteria

All criteria are mechanical. A test proves each one.

1. `show-value set` with `--remote-percentage 90` and two correct routes
   gives exit 0. The file `show-value.json` in the folder of `CONFIG` exists.
   `now_playing_drop::read_show_value` returns `remote_percentage` 90 and the
   two routes (ADR 0052 Verification item 1, R-SHOW-5 item 1).
2. With `--json`, the output of item 1 is one JSON object with `"action":
   "set"` and the path of the file.
3. Without `--json`, the output of item 1 is the lines `action=set` and
   `path=PATH`.
4. A second `show-value set` with different routes replaces the file. No
   temporary file stays in the folder.
5. Each of these gives exit 11 and no file: `--remote-percentage abc`, `-1`,
   `101`, `NaN`; `--routes-json` that is not JSON; `--routes-json` that is a
   JSON object, not an array; a route that is not a JSON object (`[1]`); a
   route with a `split` that is not a number; a `--routes-json` longer than
   64 KiB. With `--json`, the output has an
   `error` field that starts with `ADR 0052`. An existing file stays as it
   was.
6. `show-value set` and `show-value clear` with a `CONFIG` that does not
   exist give exit 12 and make no file and no folder.
7. `show-value set` where the folder of `CONFIG` has no write permission
   gives exit 13. Skip this test when it runs as root.
8. `show-value clear` deletes the file and gives exit 0 with
   `"action": "clear"`. A second `show-value clear` also gives exit 0.
9. An unknown flag, a missing `--config`, a missing `--routes-json` and an
   unknown subcommand each give exit 1. With `--json`, the output has an
   `error` field.
10. The commands do not change `CONFIG`. The test compares its bytes before
    and after the command.
11. `encode_show_value` gives bytes that `read_show_value` accepts, and
    gives an error for each case of item 5 after the percentage parse.
12. The tests of task 001 for `read_show_value` pass without a change.

## Checks

Run each command from the repository root. Each one must pass:

```bash
cargo build --workspace
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check
```

## Rules For The Delegate

- Write each code comment in Simplified Technical English. The skill is
  `/home/citizen/.agents/skills/asd-ste100/SKILL.md`.
- Apply `/home/citizen/.agents/skills/rust-dev/SKILL.md` if it exists.
- Do not commit. Leave the change in the working tree. The main session
  reads the diff, runs the checks and commits.
- Do not change a file that is not in §Files To Change. If the task needs a
  different file or a design decision, stop and report.
- Put a temporary file in `target/`, not in `/tmp`. Delete it at the end.

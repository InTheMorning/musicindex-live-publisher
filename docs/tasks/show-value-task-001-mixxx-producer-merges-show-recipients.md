# Show Value Task 001: The Mixxx Producer Merges The Show Recipients

Status: Complete - 2026-12-15. The main session reviewed the diff and ran the gate. gpt-6-astra found no defect. ADR 0052 owns the rules.

All criteria are mechanical. This task changes only the files in §Files To
Change. The main session changes the documents.

## Goal

With `--instance NAME`, `mixxx-now-playing` reads the show value file of
ADR 0052 R-SHOW-1 each time that it renders a JSON drop file. For a payable
song, it writes the merged routes of ADR 0052 R-SHOW-3.

Read these sections first:

- `docs/adr/0052-the-mixxx-producer-pays-the-show-recipients.md`, all
  sections.
- `docs/adr/0041-the-station-producer.md` §The Merged Routes.
- `docs/adr/0050-each-outside-input-has-a-byte-limit.md` R-READ-1 to
  R-READ-3.

## Base components

| Component | Status | Location | Reason |
| --- | --- | --- | --- |
| Route merge | reuse | now-playing-drop/src/merge.rs | `merged_routes` and `has_percentage` give the calculation of ADR 0041 §The Merged Routes. Do not change them. |
| Payment route | reuse | now-playing-drop/src/payment_route.rs | `PaymentRoute` gives the fields of `value_routes` in the file. |
| Bounded file read | reuse | bounded-read/src/lib.rs | `read_bounded` reads the file with the byte limit of ADR 0050. |
| Show value reader | new | now-playing-drop/src/show_value.rs | Searched now-playing-drop/src, mixxx-now-playing/src, liquidsoap-now-playing/src, src/ and ~/build/musicindex-lib: no reader of a show value file exists. |
| Drop file renderer | extend | mixxx-now-playing/src/render.rs | `render_metadata_json_with_routes` gets the show value as one more parameter. |
| Producer configuration | extend | mixxx-now-playing/src/config.rs | `ResolvedConfig` gets the path of the show value file when `--instance` is given. |

## Steps

1. Add the module `now-playing-drop/src/show_value.rs` and declare it in
   `now-playing-drop/src/lib.rs`:
   - `pub const SHOW_VALUE_SCHEMA: &str = "musicindex.showvalue/1";`
   - `pub const MAX_SHOW_VALUE_BYTES: u64 = 64 * 1024;`
   - `pub struct ShowValue { pub remote_percentage: f64, pub value_routes: Vec<PaymentRoute> }`
     with `Debug`, `Clone` and `PartialEq`.
   - `pub fn show_value_path(config_home: &Path, instance: &str) -> PathBuf`
     gives `config_home/musicindex-live-publisher/INSTANCE/show-value.json`.
   - Add `pub fn read_show_value(path: &Path) -> anyhow::Result<Option<ShowValue>>`.
     A missing file gives `Ok(None)`. Read the file with
     `bounded_read::read_bounded` and `MAX_SHOW_VALUE_BYTES`. These are
     errors: a file larger than the limit, JSON that does not parse, a
     `schema` that is not `SHOW_VALUE_SCHEMA`, and a `remote_percentage` that
     is missing, not a finite number or not from 0 to 100. Each error text
     starts with `ADR 0052 R-SHOW-1:` and names the path.
   - `pub fn apply_show_value(show: Option<&ShowValue>, song: Vec<PaymentRoute>) -> Vec<PaymentRoute>`.
     When `show` is `Some` and `merge::has_percentage(&song)` is true, it
     returns `merge::merged_routes(&show.value_routes, &song, show.remote_percentage)`.
     In all other conditions, it returns `song` unchanged.
   - Give each public item a doc comment that names ADR 0052.
2. In `mixxx-now-playing/src/config.rs`, add
   `show_value_file: Option<PathBuf>` to `ResolvedConfig`. Set it with
   `show_value_path(&env.config_home, name)` when `--instance` is given, and
   `None` when it is not given. Change each `ResolvedConfig { ... }` literal
   in the tests.
3. In `mixxx-now-playing/src/render.rs`, add the parameter
   `show_value: Option<&ShowValue>` to `render_metadata_json_with_routes`.
   After the GUID check and the parse, pass the song routes through
   `apply_show_value`. Keep `value_routes_source` as it is. The text format
   does not change. `render_metadata_json` (line 49) passes `None`.
4. In `mixxx-now-playing`, read the file each time that the producer renders
   a JSON drop file. Keep the reader state in the producer runtime, not in a
   global:
   - A missing file or no `show_value_file` gives `None`.
   - An error gives `None` and one `tracing::warn!` with the error text. Do
     not log the same error text again until the error text changes or a
     read succeeds.
   - Do not monitor the file. Do not cache a read between two renders.
5. Change the two calls in `mixxx-now-playing/tests/live_publisher_dropfile.rs`
   and the test in `render.rs` to pass `None`.
6. Add the tests of §Acceptance Criteria.
7. Set the status line of this file to
   `Implemented - DATE, pending review`.

## Files To Change

- `now-playing-drop/src/show_value.rs` (new), `now-playing-drop/src/lib.rs`.
- `mixxx-now-playing/src/config.rs`, `mixxx-now-playing/src/render.rs`,
  `mixxx-now-playing/src/main.rs`, and `mixxx-now-playing/src/lib.rs` if an
  export needs it.
- `mixxx-now-playing/tests/live_publisher_dropfile.rs`.
- `mixxx-now-playing/Cargo.toml` and `now-playing-drop/Cargo.toml` only if a
  dependency is missing. Add only a crate of the workspace.
- This task file, the status line only.

## Acceptance Criteria

All criteria are mechanical. A test proves each one.

1. `read_show_value` returns the parsed value for a correct file
   (ADR 0052 Verification item 1).
2. `read_show_value` returns `Ok(None)` for a missing file.
3. `read_show_value` returns an error for each of these: an incorrect
   `schema`, `remote_percentage` -1, `remote_percentage` 101, a missing
   `remote_percentage`, JSON that does not parse, and a file of
   `MAX_SHOW_VALUE_BYTES + 1` bytes. Each error text starts with
   `ADR 0052 R-SHOW-1:`.
4. The test gives `render_metadata_json_with_routes` the show routes Alice 95
   and a fee of 5, with `remote_percentage` 90. The song is payable and has
   two routes of 50 each. The result has the splits 42.75, 42.75, 9.5 and 5 (ADR 0041 §The Merged Routes
   item 8, ADR 0052 Verification item 2).
5. The same show value with a song that has no track GUID writes an empty
   `value_routes` (ADR 0052 Verification item 3).
6. With `None`, the drop file is the same as before this task (ADR 0052
   Verification item 4).
7. In the producer, a file that changes between two renders gives the new
   routes in the second render. A file that is not correct gives the song
   routes and one warning for two renders with the same error
   (ADR 0052 Verification items 4 and 5).
8. `show_value_path` gives the path of ADR 0052 R-SHOW-1 item 1.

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

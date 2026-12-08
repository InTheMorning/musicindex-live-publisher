# Studio Client Task 002 — The Studio Dependency, The Configuration And The Pairing

Status: Done - 2026-12-07. The gate passed with 837 tests.

This task is packet b of
[Studio client task 001](studio-client-task-001-studio-client.md).
[ADR 0020](../adr/0020-the-publisher-writes-the-live-item-through-studio.md) items 1 to 5 own each rule.

Main session choices, 2026-12-07, in the limits of ADR 0020:

- The CLI has no `--instance` option. Each command takes `--config PATH`, as
  `target add` and `config show` do. The unit gives
  `--config %E/musicindex-live-publisher/%i/config.toml`. The key of ADR 0020
  item 2 is thus `<folder of the config file>/studio/studio.key`. This commit
  changes the text of ADR 0020 items 2 and 4.
- The configuration has one relay `endpoint` for each instance
  (`PublisherConfig::endpoint`). A target has no endpoint of its own, so the
  check "a target on a different relay origin" of ADR 0020 item 4 has nothing
  to examine. The command uses the origin of `endpoint`.
- The service unit has `ProtectHome=read-only`. Only the commands write the
  key file and the configuration. The service reads them.

## Goal

The operator can pair an instance with Studio and give a target the `guid` of
its live item. `config show` shows the Studio state with no secret. The service
does not write to Studio in this task. Packet c (task 003) adds the writes.

## Base components

| Component | Status | Location | Reason |
|---|---|---|---|
| Studio client | reuse | `/home/citizen/build/musicindex-studio/crates/app-client` | `studio-app-client` at `fb510eec96a41e48f0fb4388ef0f58d8ee0b298a`. It owns the pairing, the signer, the input rules and the errors (ADR 0020 item 1). |
| Instance configuration | extend | `src/config.rs` | `RawConfig`, `PublisherConfig`, `RawTarget`, `PublisherTarget`, `load_config_bytes`, `show_config` and `write_config_text_atomic` own the file and its redacted summary. |
| Target edit in the TOML file | extend | `src/config.rs` | `add_target_to_config` edits one target stanza in the file text. `target studio` uses the same path. |
| Event ownership check | extend | `src/config.rs` | `check_event_ownership` reads each sibling instance configuration. The `guid` check of ADR 0020 item 5 uses the same scan. |
| CLI parser | extend | `src/main.rs` | `Cli::parse`, `Command`, `TargetCommand`, `parse_target` and `wants_json_errors` own the command line. |
| Short key text | reuse | `/home/citizen/build/musicindex-lib/value/src/lib.rs` | `musicindex_value::short_address` of the `npub`. Studio makes its short key with the same function (`crates/core/src/apps.rs`, `short_key`), so the two texts are equal. Use `musicindex-value` at the `rev` that `now-playing-drop/Cargo.toml` pins. |
| Relay endpoint parse | reuse | `src/relay.rs` | `build_url` parses the endpoint with `reqwest::Url`. Use `reqwest::Url` for the origin also. |

## Files To Read

- ADR 0020, all of it. Studio ADR 0110 is in
  `/home/citizen/build/musicindex-studio/docs/adr/0110-a-connected-app-signs-each-request-with-its-own-key.md`.
  Read items 32 to 34 only.
- `/home/citizen/build/musicindex-studio/crates/app-client/src/lib.rs`,
  `client.rs` (`pair`, `pair_with`, `connect`, `whoami`), `pairing.rs`,
  `signer.rs` (`FileSigner`, `AppSigner::public_key`),
  `input.rs` and `error.rs`.
- `src/main.rs` from `struct Cli` to the end of the parse functions, and
  `run_target_command` and `run_config_command`.
- `src/config.rs`, all of it.
- `tests/config.rs`: the helpers at the top, `publisher_command`, and the tests
  of `target add` and `config show`.
- AGENTS.md §5 Secret Handling and §6 Output Safety.

## Files To Change

- `Cargo.toml`, `Cargo.lock`
- `src/main.rs`, `src/config.rs`, and one new module `src/studio.rs` with its
  line in `src/lib.rs`
- `tests/config.rs`, and one new test file `tests/studio.rs`
- `docs/adr/0020-the-publisher-writes-the-live-item-through-studio.md`: only
  the main session changes it. Do not change it.

Do not change `src/relay.rs`, `src/watcher.rs`, the producers or the units.

## Rules

1. **Dependency.** Add to `[dependencies]` of the root `Cargo.toml`:
   `studio-app-client = { git = "https://github.com/InTheMorning/musicindex-studio", rev = "fb510eec96a41e48f0fb4388ef0f58d8ee0b298a", features = ["clipboard"] }`.
   If the `clipboard` feature does not build on this host, stop and report.
   Do not remove the feature.
2. **Configuration.** Add an optional table `[studio]` with one key,
   `origin` (text). Add an optional key `studio_live_item_guid` (text) to a
   target. Keep the two in the loaded structs as
   `PublisherConfig::studio: Option<StudioConfig>` and
   `PublisherTarget::studio_live_item_guid: Option<String>`. A blank value
   is an error that names the key. The loader does not read the key file.
3. **Key path.** Add a public function in `src/studio.rs` that gives
   `<folder of the config file>/studio/studio.key` for a config path.
   `FileSigner::load_or_create` makes the folder with mode 0700 and the file
   with mode 0600. Do not write a second helper for the modes.
4. **`studio connect`.** Command:
   `musicindex-live-publisher studio connect --config PATH [--prompt] [--json]`.
   - Read the pairing text with `studio_app_client::input::from_clipboard`
     by default, and with `input::prompt` when `--prompt` is given. Any other
     argument after the flags is an error. No environment variable gives the
     text.
   - When the config has `[studio] origin`, parse the text with
     `PairingText::parse_with_origin`, so the code alone works. Else use
     `PairingText::parse`.
   - The live value origin is the scheme, the host and the port of the config
     `endpoint`, with no path. Example: `https://api.musicindex.org`.
   - Pair with `Client::pair`, with the signer of rule 3. Pass a clock
     warning function that writes a `tracing::warn!` with the seconds.
   - After a pair, write `[studio] origin` into the config file with
     `write_config_text_atomic`. Keep each other line of the file.
   - Text output: `Connected to <studio host>, key <short key>`. JSON output:
     one object with `ok`, `studio_origin`, `short_key` and
     `live_value_origin`. On an error the JSON object has `ok: false`,
     `error` and `code`.
   - On `Error::CodeUsed`, the message says that a different app possibly
     used the pairing text, and that the user must remove that app in Studio
     and make a new pairing text.
   - Never print, log or put in an error message the pairing text, the code,
     the key or a request body.
5. **`target studio`.** Command:
   `musicindex-live-publisher target studio --config PATH --target NAME --live-item-guid GUID`.
   It sets `studio_live_item_guid` of the target in the file.
   `--clear` in place of `--live-item-guid` removes the key. An unknown
   target is an error. Before the write, it refuses a `guid` that a sibling
   instance holds, with the error text form of `check_event_ownership`.
   At service startup, the same check runs for each target with a `guid`.
6. **Short key and `config show`.** The short key is
   `musicindex_value::short_address` of the `npub` of the public key
   (`studio_app_client::nostr` gives `ToBech32`). Text and JSON of
   `config show` give the Studio origin, the short key when the key file
   exists, and `studio_live_item_guid` of each target. Open the key with
   `FileSigner::load_or_create` only when the file exists. Never print the
   key file content.
7. Each new public item has a doc comment. Comments use Simplified Technical
   English (`/home/citizen/.agents/skills/asd-ste100/SKILL.md`). Read
   `/home/citizen/.agents/skills/rust-dev/SKILL.md` before you write Rust.
8. Do not commit. Do not run `git add`. The main session reviews the diff and
   commits.

## Acceptance Criteria

All criteria are mechanical.

1. A config test: a config with `[studio] origin` and a target with
   `studio_live_item_guid` loads. The two values are in the loaded structs.
   A blank value gives an error that names the key.
2. A config test: `config show --json` gives the Studio origin, the short
   key and the `guid`. The output has no byte of the key file.
3. A test: the key path of `/x/inst/config.toml` is `/x/inst/studio/studio.key`.
4. A test with a local stub Studio on `http://127.0.0.1:PORT` (the crate
   accepts http only on a loopback address): the pair function of
   `src/studio.rs`, given a pairing text, sends `POST /app/v1/pair` with
   `live_value_origin` equal to the origin of the config `endpoint`, writes
   `[studio] origin`, and gives the short key. Test the function with a text
   argument. The command reads the text only from the clipboard or the
   prompt.
5. A command test: `studio connect --config PATH K7M2-Q9XD` fails with an
   error that says that the command does not take the pairing text as an
   argument. The output does not hold `K7M2`.
6. A test: a stub answer 409 `app_code_used` gives the `CodeUsed` message of
   rule 4.
7. A config test: `target studio` sets and clears the key, refuses an unknown
   target, and refuses a `guid` of a sibling instance.
8. The gate passes: `cargo fmt --all -- --check`,
   `cargo clippy --workspace --all-targets -- -D warnings`,
   `cargo test --workspace`.

Visual: none.

## Report

Give the changed files, the test names that you added, the gate output
summary, and each point where you did not follow a rule, with the reason.

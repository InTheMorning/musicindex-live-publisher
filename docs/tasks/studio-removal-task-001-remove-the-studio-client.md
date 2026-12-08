# Studio Removal Task 001 — Remove The Studio Client

Status: Done - 2026-12-08. The gate passed with 832 tests (1 ignored). The delegate was gpt-6.1-sol at medium effort. `node` is not installed here, and the change has no JavaScript.

[ADR 0049](../adr/0049-the-publisher-does-no-studio-work.md) owns each rule
of this task. ADR 0020 is superseded. HitIt makes each Studio call.

## Goal

The publisher has no Studio code, no Studio command and no build dependency
on Studio. When an instance has Studio settings from before, the publisher
starts as usual, ignores them and writes one `warn` line (ADR 0049 item 3).

## Base components

| Component | Status | Location | Reason |
|---|---|---|---|
| Configuration loader | extend | `src/config.rs` | Remove the Studio fields, `StudioConfig`, `validate_studio`, `check_studio_ownership`, `set_target_studio` and `save_studio_origin`. Add the check of the old Studio items here. |
| Raw TOML table | reuse | `src/config.rs` | The module already parses the configuration text to a `toml::Table` for the edit commands. Use the same parse for the check. Do not copy it. |
| CLI parser and service start | extend | `src/main.rs` | `Cli::parse`, `run_cli` and `handle_command_error` own the commands and the start. Remove the Studio parts. Call the check one time at the start. |
| Studio module | reuse | `src/studio.rs` | Delete the file. `key_path` gives the key location `<folder of the config file>/studio/studio.key`. Put that path in the new check before you delete the module. |
| Test helpers | reuse | `tests/config.rs` | Use the helpers of this file for the configuration tests and for the CLI runs with `assert_cmd` or the present runner of the file. |

## Files To Read

- `docs/adr/0049-the-publisher-does-no-studio-work.md`, all of it.
- `src/studio.rs`, `src/main.rs`, `src/config.rs`, `src/lib.rs`, `Cargo.toml`.
- `tests/studio.rs`, `tests/config.rs`, and the Studio lines in
  `tests/display.rs`, `tests/relay.rs` and `tests/showlog.rs`.
- `README.md` section "Studio", and
  `docs/runbooks/musicindex-live-publisher-configuration.md` section "Studio".
- The STE skill: `/home/citizen/.agents/skills/asd-ste100/SKILL.md`. Write
  each new comment and each document change in STE.

## Files To Change

- Delete `src/studio.rs` and `tests/studio.rs`.
- `src/lib.rs`, `src/main.rs`, `src/config.rs`: remove each Studio part.
- `Cargo.toml` and `Cargo.lock`: remove `studio-app-client`. Remove each
  dependency that only the Studio code used. Keep each dependency that other
  code uses.
- `tests/config.rs`, `tests/display.rs`, `tests/relay.rs`, `tests/showlog.rs`:
  remove the Studio tests and the Studio fields. Add the new tests below.
- `README.md`: delete the section "Studio". Add no replacement section.
- `docs/runbooks/musicindex-live-publisher-configuration.md`: replace the
  section "Studio" with a short section "Studio settings from before". It
  names ADR 0049, gives the warning text, and tells the operator what to
  remove.

Do not change other files. Do not change `packaging/`, `AGENTS.md`,
`docs/README.md`, `docs/adr/` or `docs/archive/`. A different session has
changes in `packaging/arch/`. Do not touch them.

## The Check Of Old Studio Items

Add to `src/config.rs` one public function, for example
`fn studio_leftovers(config_path: &Path, state_dir: Option<&Path>) -> Result<Vec<String>>`.
It returns one text for each item that it finds, in this order:

1. `[studio]`: the configuration has a top-level key `studio`.
2. `studio_live_item_guid (target NAME)`: one text for each `[[target]]`
   with the key `studio_live_item_guid`. NAME is the `name` of the target.
3. The path of `<folder of the config file>/studio/studio.key`, if the file
   exists.
4. The path of `<state_dir>/studio.json`, if a state folder is given and the
   file exists.

The function reads the configuration file as a raw TOML table. It does not
change a file and does not delete a file.

`run_cli` calls it one time, after `load_config` and before the relay
publisher starts, also with `--dry-run`. When the list is not empty, it
writes one `tracing::warn!` line. The message is the text of ADR 0049 item 3.
Put the found items in one field `items`, joined with `, `. When the list is
empty, it writes nothing. A failure of the check is not a start failure: log
it at `warn` and continue.

The configuration loader continues to accept the old keys with no error.
`load_config` does not refuse an unknown key now. Do not add
`deny_unknown_fields`.

## Acceptance Criteria

Mechanical, each one proved by a test:

1. `studio_leftovers` returns the four items in the given order for a
   configuration with `[studio]`, two targets with `studio_live_item_guid`,
   a key file and a status file. Test in `tests/config.rs`.
2. `studio_leftovers` returns an empty list for a configuration with no
   Studio item.
3. A configuration with `[studio]` and `studio_live_item_guid` loads with
   `load_config` with no error.
4. The binary, started with such a configuration and `--dry-run`, writes the
   warning one time on its log output. The line contains `ADR 0049` and each
   found item. With a clean configuration, no line contains `ADR 0049`.
   Use the runner that the present CLI tests in `tests/config.rs` use. If the
   service has no start that ends by itself, test the warning text through a
   public function, and say so in the report.
5. `studio connect`, `studio end --config X --state-dir Y --target Z` and
   `target studio --config X --target Z --clear` each exit with the same
   status as an unknown argument of a different command. With `--json`, the
   output has no `code` field from the old Studio error table.
6. `config show` and `config show --json` print no Studio line and no
   `studio` key, also for a configuration with old Studio items.
7. `target add --replace` on a target with `studio_live_item_guid` keeps
   that line as it is (ADR 0049 item 3).
8. `cargo tree -i studio-app-client` fails because the crate is not in the
   tree.
9. `grep -rn -i studio src tests` finds only the new check, its tests and
   its comments.

## Checks

Run these and give the output of each in the report:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo tree -i studio-app-client
grep -rn -i studio src tests Cargo.toml
python3 /home/citizen/.agents/skills/asd-ste100/scripts/ste_lint.py --check --no-heuristics docs/runbooks/musicindex-live-publisher-configuration.md
```

## Rules For The Delegate

- Do not commit. Leave each change in the working tree. The main session
  reads the diff, runs the checks and commits.
- Do not make an architecture decision. If a rule of ADR 0049 does not fit
  the code, stop and report.
- Report the test count and each difference from these criteria.

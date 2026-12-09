# Audit Fix 007 — Two Config Checks Of The Publisher

Status: Implemented - 2026-12-09.

Operator choice, 2026-12-09: the `provision` command also uses the endpoint
check. The relay sends a new token in its response, so a plain `http`
response would show that token. This came from security audit finding 10.

This task corrects two items of the
[audit review](../../reviews/nowplaying-publisher-audit-review.md)
§Status Of The Other Items: "No scheme check on the publisher endpoint" and
"Duplicate `event_id` across targets".

Main session choices, 2026-12-06. These are defect corrections, so they have
no ADR:

- The relay endpoint must use `https`. `http` is permitted only when the host
  is a loopback host: `localhost`, an address in `127.0.0.0/8`, or `::1`. The
  runbooks use `http://127.0.0.1:8018` for a local relay, and the tests use a
  local server.
- Two targets with the same `event_id` in one config stop the load of the
  config. No option turns this check off.

## Goal

The publisher must not send a bearer token in clear text to a different
host. Two targets must not use one relay sender, because the second target
then publishes with the token of the first target.

## Base components

| Component | Status | Location | Reason |
|---|---|---|---|
| Config resolution and its checks | extend | `src/config.rs` | `resolve_config` already refuses a duplicate target name. Add the two checks there, so `run`, `config verify` and each other command that loads the config get them. |
| URL check of a config value | reuse | `src/config.rs` | The `dead_block_image` check near line 756 parses a URL and examines the scheme. Use the same form. |
| Relay URL build | reuse | `src/relay.rs` | `build_url` stays as it is. The check is at config load, not at each send. |

## Files To Read

- `src/config.rs`: `resolve_config`, each place that sets an `endpoint`
  (the config key, a target key if one exists, and the CLI override), the
  duplicate target name checks and the `dead_block_image` check.
- `src/relay.rs`: `build_url` and the place that keys `senders` by
  `event_id`.
- `tests/config.rs`, and each test in `tests/` that sets an endpoint.

## Files To Change

- `src/config.rs`, `tests/config.rs`
- Other test files only if a test uses an `http` endpoint that is not
  loopback. Change that endpoint to loopback or to `https`.
- `docs/runbooks/musicindex-live-publisher-configuration.md`: one sentence
  near the `endpoint` key that gives the scheme rule.

Do not change `src/relay.rs`.

## Rules

- Do the endpoint check after the CLI override is applied, on the endpoint
  that the publisher will use. If a target can have its own endpoint, check
  that endpoint also.
- The error gives the endpoint and the rule, for example
  `relay endpoint http://relay.example must use https; http is permitted only for a loopback host`.
  Do not put a token in an error.
- Parse with `reqwest::Url`. Use `Url::host()` and the `Host` enum, not a
  text compare on the URL. `localhost` compares without case.
- The duplicate check gives both target names and the `event_id`, for example
  `targets mixxx and backup use the same event_id 1234`.
- Read `/home/citizen/.agents/skills/rust-dev/SKILL.md` before you write Rust.
  Read `/home/citizen/.agents/skills/asd-ste100/SKILL.md` before you write a
  comment or the runbook sentence.
- Do not commit. Do not run `git add`. The main session reviews the diff and
  commits.

## Acceptance Criteria

All criteria are mechanical.

1. A test loads a config with `endpoint = "http://relay.example"`. The load
   fails, and the error contains the endpoint and `https`.
2. A test loads configs with `http://127.0.0.1:8018`, `http://localhost:8018`
   and `http://[::1]:8018`. Each load succeeds.
3. A test loads a config with `https://relay.example`. The load succeeds.
4. A test applies the CLI endpoint override `http://relay.example` to a config
   with an `https` endpoint. The load fails.
5. A test loads a config with two targets that have the same `event_id`. The
   load fails, and the error contains both target names and the `event_id`.
6. The existing tests pass.
7. The gate passes:

```bash
cargo build --workspace
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check
```

## Report

- Each changed function, by file.
- Each place that sets an endpoint, and where the check covers it.
- The full `test result:` lines and each new test name.

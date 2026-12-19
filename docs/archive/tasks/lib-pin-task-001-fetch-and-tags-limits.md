# Lib Pin Task 001 — Adopt The Fetch And Tag Limits Of musicindex-lib

Status: Implemented - 2026-12-18. Each musicindex-lib pin is `ffd2899`,
a subsequent pushed revision of `main` that contains `7834471`. The gate
passed on Linux. The Node tests did not run, because the sandbox has no
`node`. This task changes no JavaScript file.

musicindex-lib corrected findings 5, 6 and the fetch part of 7 of the
security audit of 2026-12-09
(`docs/reviews/security-audit-2026-12-09-musicindex-lib-handoff.md`).
musicindex ADR 0136 owns the new rules: R-PUBLIC-1, R-SIZE-1 and R-SIZE-2.
This task moves the pins of the publisher to that revision and adapts
`station-import`.

Operator choice, recorded by the main session on 2026-12-09:
`station-import` gets no command-line option for internal addresses. A
station imports from public feeds. Only the tests set
`internal_addresses: true`.

## Goal

Each musicindex-lib crate of the workspace uses revision `7834471` or a
subsequent pushed revision. `station-import` downloads each enclosure with
one `EnclosureClient`, and its tests pass with their local test server.

Operator choice, recorded by the main session on 2026-12-18: the
orchestrator asked for revision `ffd2899`. `import_episode` has
`#[expect(clippy::too_many_arguments)]`, because the client is its eighth
parameter.

## Base components

| Component | Status | Location | Reason |
|---|---|---|---|
| Feed reader configuration | reuse | `station-import/src/main.rs` | Add `..ReaderConfig::default()` to the struct literal. |
| Enclosure download | extend | `station-import/src/lib.rs` | `fetch_audio` gets an `&EnclosureClient` in place of a call to `download_enclosure` with a user agent. |
| Local test server | extend | `station-import/tests/import.rs` | `TestServer::config` sets `internal_addresses: true`. |

## Files To Read

- `station-import/src/lib.rs`: `run_with`, `fetch_audio`, the two callers
  of `fetch_audio` and `user_agent`.
- `station-import/src/main.rs` and `station-import/tests/import.rs`.
- In `~/build/musicindex-lib`: `fetch/src/download.rs` (`EnclosureConfig`,
  `enclosure_client_with`, `download_enclosure_with`) and
  `fetch/src/reader.rs` (`ReaderConfig`).

## Files To Change

- `Cargo.toml`, `now-playing-drop/Cargo.toml`, `mixxx-now-playing/Cargo.toml`,
  `station-import/Cargo.toml`: each `rev` of musicindex-lib.
- `Cargo.lock`, as cargo changes it.
- `station-import/src/lib.rs`, `station-import/src/main.rs`,
  `station-import/tests/import.rs`.

## Rules

- Set the same musicindex-lib revision on each dependency line. The
  revision is `7834471` or the pushed `master` of musicindex-lib, if the
  operator says so.
- In `run_with`, make one `EnclosureClient` with `enclosure_client_with`
  before the reader takes `config`. Use `user_agent()` and
  `config.internal_addresses`. Keep the default `max_bytes`.
- Give the client to `fetch_audio` as a parameter, through its callers.
  Replace each `download_enclosure` call with `download_enclosure_with`.
- In `main.rs`, add `..ReaderConfig::default()` to the `ReaderConfig`
  literal.
- In `TestServer::config` of the tests, set `internal_addresses: true`.
- A `match` on `FeedError` or `DownloadError` needs a `_` arm, because the
  two enums are `#[non_exhaustive]`.
- Change no other behavior.

## Acceptance Criteria

All criteria are mechanical.

1. `grep -rn 'musicindex-lib' Cargo.toml */Cargo.toml` shows one revision.
2. `cargo test -p station-import` passes with the local test server.
3. The gate of the workspace passes:
   `cargo build --workspace && cargo test --workspace`,
   `cargo clippy --workspace --all-targets -- -D warnings` and
   `cargo fmt --all -- --check`.

## Delegate Rules

- Do not commit. Leave the change in the working tree and report it. The
  main session reads the diff, runs the checks and makes the commit.
- Write each comment in Simplified Technical English. The skill is
  `/home/citizen/.agents/skills/asd-ste100/SKILL.md`.
- Change no file outside "Files To Change".

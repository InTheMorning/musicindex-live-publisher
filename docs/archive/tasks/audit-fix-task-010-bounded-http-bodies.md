# Audit Fix 010 — Bounded Reads Of HTTP Response Bodies

Status: Done - 2026-12-09. The main session ran the gate. Review correction: the relay response limit is 256 KiB, because a metadata snapshot wraps a stored text of up to 64 KiB.

This task does ADR 0050 R-READ-1 and R-READ-3 for HTTP response bodies
(`docs/adr/0050-each-outside-input-has-a-byte-limit.md`). Read the full ADR
first. It owns each rule below. If the code prevents a rule of the ADR, stop
and report. Do not select a different design.

## Goal

A relay or a route service that sends a very large body must not fill the
memory of the publisher or of a producer.

## Base components

| Component | Status | Location | Reason |
|---|---|---|---|
| Bounded read crate | extend | `bounded-read/src/lib.rs` | Audit fix 009 makes the crate. Add one function for a blocking `reqwest` response body. |
| Relay client | extend | `src/relay.rs` | Each `.json()` and `.text()` on a response. |
| Route service client | extend | `now-playing-drop/src/route_service.rs` | Each `.json()` on a response. |

## Files To Read

- `docs/adr/0050-each-outside-input-has-a-byte-limit.md`, all of it.
- `bounded-read/src/lib.rs` and its tests.
- `src/relay.rs`: each `.json()`, `.json::<T>()` and `.text()` call on a
  response. The search on 2026-12-09 found lines near 268, 327, 365, 446,
  453 and 672.
- `now-playing-drop/src/route_service.rs`: the `.json` calls near lines 109
  and 153.
- `now-playing-drop/src/test_server.rs`, and the tests of the relay client
  and the route service, to find the local test server.

## Files To Change

- `bounded-read/Cargo.toml`, `bounded-read/src/lib.rs`.
- `now-playing-drop/Cargo.toml`: the path dependency.
- `src/relay.rs`, `now-playing-drop/src/route_service.rs`.
- Tests of the two clients, and `Cargo.lock` as cargo changes it.

## Rules

- Add to `bounded-read` one function that reads the body of a
  `reqwest::blocking::Response` with a byte limit. Read the decoded body
  with `std::io::Read` and `take(limit + 1)`. A blocking `Response`
  implements `Read`. Do not trust `Content-Length`. A body above the limit
  gives the size error of the crate, with the URL and the limit.
- Add `reqwest` to `bounded-read` with the version and features of the
  root `Cargo.toml`. Then the lock file gets no second `reqwest`.
- Add a typed form that parses JSON from the bounded bytes with
  `serde_json::from_slice`, so each caller changes one call.
- The limits are named constants at each caller (ADR 0050 R-READ-3):
  `MAX_RELAY_RESPONSE_BYTES` (256 KiB) in `src/relay.rs`, and
  `MAX_ROUTE_SERVICE_RESPONSE_BYTES` (1 MiB) in
  `now-playing-drop/src/route_service.rs`.
- Each caller keeps its present result for a decode error. A body above the
  limit gives that same result. For example, the `409` path near line 672
  of `src/relay.rs` uses `.ok()` today, so a large body gives `None` there.
- Change no other behavior of the two clients.
- Read `/home/citizen/.agents/skills/rust-dev/SKILL.md` before you write
  Rust. Read `/home/citizen/.agents/skills/asd-ste100/SKILL.md` before you
  write a comment.
- Do not commit. Do not run `git add`. The main session reviews the diff and
  commits.

## Acceptance Criteria

All criteria are mechanical.

1. A `bounded-read` test gets a body of exactly the limit from a local test
   server. It gets all the bytes.
2. A `bounded-read` test gets a body of the limit plus one byte. It gets the
   size error.
3. A `bounded-read` test gets a chunked body with no `Content-Length` that
   is larger than the limit. It gets the size error.
4. A relay client test gets a publish response body larger than 64 KiB. The
   publish gives the result of a bad response body today.
5. A route service test gets a detail response body larger than 1 MiB. The
   lookup gives the result of a bad response body today.
6. After the change, `src/relay.rs` and `now-playing-drop/src/route_service.rs`
   have no `.json()`, `.json::<` or `.text()` call on a response. A search
   with `grep -n '\.json()\|\.json::<\|\.text()'` on the two files gives no
   line for a response.
7. The existing tests pass.
8. The gate passes:

```bash
cargo build --workspace
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check
```

## Report

- The signature of each new function of `bounded-read`.
- Each changed call, by file and function, and its result for a large body.
- The full `test result:` lines and each new test name.

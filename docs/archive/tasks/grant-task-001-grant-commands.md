# Grant Task 001 — The Commands `grant issue`, `grant list` And `grant revoke`

Status: Implemented - 2026-12-14.

ADR 0051 owns the rules: R-GRANT-3 (the end block) and R-GRANT-4 (the
commands). Relay ADR 0017 owns the wire form
(`~/build/musicindex-live-relay/docs/adr/0017-grants-for-each-event.md`,
relay commit `8ee469a`, Accepted on 2026-12-14). The findings are in
`docs/reviews/event-access-grants-findings.md` §Relay ADR 0017.

The relay does not have the grant routes yet. Each test of this task uses
a stubbed relay. The station check of ADR 0051 §Verification is not part
of this task.

Operator choices, recorded by the main session on 2026-12-14:

- `--expires` takes a whole number with an optional unit `s`, `m`, `h` or
  `d`. A number with no unit is seconds. The command sends the result in
  seconds as `expires_in_secs`.
- Changed on 2026-12-15 after a HitIt question: when the parent directory
  of `--out` is missing, `grant issue` makes it, and each directory that it
  makes has mode `0700`. An existing parent directory with group or other
  permission bits stops the command. HitIt does not change files on the
  publisher host (HitIt ADR 0113), so the publisher makes the directory.
- Changed on 2026-12-15: `--out` expands a leading `~/` from `HOME`, with
  the rule that the `token_file` key uses (`src/config.rs` near line 1357).

## Implementation

The commands, relay client methods and stubbed relay tests are implemented.
The configuration runbook describes the commands, output and exit codes.
The relay deployment and station check are not in this task.

## Goal

An operator, or HitIt, can issue, list and revoke the grants of the event
of a target. No command shows a token, and no command replaces a file.

## The Command Contract

HitIt calls these commands. Keep the flags, the JSON keys and the exit
codes exactly as written here.

```text
musicindex-live-publisher grant issue  --config PATH --target NAME --label TEXT --out PATH [--expires DURATION] [--json]
musicindex-live-publisher grant list   --config PATH --target NAME [--json]
musicindex-live-publisher grant revoke --config PATH --target NAME --grant GRANT_ID [--json]
```

Each command reads the target from the configuration file. It uses the
`endpoint` of the configuration, and the `event_id` and the token file of
the target. It does not change the configuration file.

### JSON Output

`grant issue --json`:

```json
{
  "target": "default",
  "event_id": "AbCdEfGhIjKlMnOpQrStUv",
  "grant_id": "WxYz0123456789AbCdEfGh",
  "label": "DJ Sam, Friday",
  "issued_at": "2026-12-14T18:00:00Z",
  "expires_at": "2026-12-14T22:00:00Z",
  "token_file": "/home/dj/grant.token"
}
```

`expires_at` is `null` when the grant has no end time.

`grant list --json`:

```json
{
  "target": "default",
  "event_id": "AbCdEfGhIjKlMnOpQrStUv",
  "grants": [
    {
      "grant_id": "WxYz0123456789AbCdEfGh",
      "label": "DJ Sam, Friday",
      "issued_at": "2026-12-14T18:00:00Z",
      "expires_at": "2026-12-14T22:00:00Z"
    }
  ]
}
```

`grant revoke --json`:

```json
{
  "target": "default",
  "event_id": "AbCdEfGhIjKlMnOpQrStUv",
  "grant_id": "WxYz0123456789AbCdEfGh",
  "revoked": true,
  "end_block_served": true
}
```

On an error with `--json`, the command prints the existing error form of
`handle_command_error` in `src/main.rs`: `{"error": "..."}`. Add the key
`"relay_error"` with the relay error code when the relay gave one, for
example `"grant_not_found"`.

The text output without `--json` gives the same facts on lines of the form
`key=value`, as `target list` does.

### Exit Codes

| Code | Cause | Relay request sent |
|---|---|---|
| 0 | Success. | Yes |
| 1 | Each other failure, for example a bad flag or a relay status that this table does not name. | Possibly |
| 3 | The target is not in the configuration (existing `EXIT_TARGET_NOT_FOUND`). | No |
| 4 | Issue only: the `--out` path exists, or its existing parent directory has group or other permission bits, or the command cannot make the parent directory. | No |
| 5 | `403 grant_cannot_manage`: the token of the target is a grant. The message says that only the primary token of the event can manage grants. | Yes |
| 6 | Revoke only: `404 grant_not_found`. The grant does not exist or ended. | Yes |
| 7 | `409 event_not_reserved`: only a reserved event has grants. | Yes |
| 8 | Issue only: `409 grant_limit_reached`. | Yes |
| 9 | `429 grant_rate_limited`, a `5xx` status or a network error. The message says that the result is not known and tells the operator to run `grant list`. For a revoke, the message says that the grant can still be valid. | Yes |
| 10 | `401` (each code), `403 invalid_token` or `404 event_not_found`: the token or the event is not correct. | Yes |

The command reads the relay error code from the key `error` of the
response body, with a byte limit, as `display_outcome` in `src/relay.rs`
does. `404 grant_not_found` and `404 event_not_found` differ only by that
code.

## Rules For The Implementation

1. **No token on screen.** No output, error message, log line or `Debug`
   output holds the grant token or the token of the target. Keep the grant
   token in a type with a manual `Debug` that redacts it, as
   `RelayTarget` does (AGENTS.md §5).
2. **The token file.** Before the relay request, `grant issue` calls
   `ensure_token_path_is_free` and examines the parent directory (exit
   code 4). It makes a missing parent directory with mode `0700` before
   the relay request. After the relay answers, it calls `write_token_file` of
   `src/relay.rs`. If that write fails, the error names the `grant_id`, so
   that the operator can revoke the grant.
3. **The end block (R-GRANT-3).** `grant issue` builds the end block with
   `dead_payload` of `src/livevalue.rs`: the `event_guid` of the target, a
   new UUID v4 as `blockGuid`, and the `DeadBlockSettings` of the target.
   Before the request, it makes these checks and stops with exit code 1
   when one fails:
   - `is_dead_block` is `true` for the value of the end block.
   - The compact JSON text of the end block has at most 8 KiB (8192
     bytes).
   - The `image` of the end block is not an image of the relay for the
     event. Refuse an image URL that has the origin of `endpoint` and a
     path that starts with `/v1/liveitems/{event_id}/artwork/` (relay
     ADR 0017 §R-GRANT-4).
4. **`--expires`.** Parse it before the request. The value must be from
   60 to 31,622,400 seconds. Else exit code 1 with no request.
5. **`--label`.** Send it as written. The relay checks it.
6. **The relay client.** Add `issue_grant`, `list_grants` and
   `revoke_grant` to `RelayClient` in `src/relay.rs`. Use the existing
   client with its timeout, bearer authentication and
   `bounded_read::response_json` with `MAX_RELAY_RESPONSE_BYTES`. Validate
   the endpoint with `validate_relay_endpoint`.
7. **No publish.** The commands send no block, no keepalive and no display
   state, and do not restart a service (ADR 0004 §Invariants).
8. **Parse.** Add `Command::Grant(GrantCommand)` to the parser in
   `src/main.rs`, after `Command::Target`. `wants_json_errors` returns the
   `--json` flag of each grant command.

## Base components

| Component | Status | Location | Reason |
|---|---|---|---|
| Command parser and dispatch | extend | `src/main.rs` | Add the `grant` command group after `target`. |
| Exit codes and JSON errors | extend | `src/main.rs` | Add exit codes 4 to 10 and the key `relay_error` to `handle_command_error`. |
| Token file check and write | reuse | `src/relay.rs` | `write_token_file` writes with mode `0600` and never replaces a file. `ensure_token_path_is_free` is in `src/main.rs`. |
| Relay HTTP client | extend | `src/relay.rs` | Add the three grant requests to `RelayClient`. |
| Relay error code read | extend | `src/relay.rs` | Move the read of the `error` key out of `display_outcome` into a function that both use. Do not copy it. |
| Bounded response read | reuse | `bounded-read/src/lib.rs` | `response_json` with `MAX_RELAY_RESPONSE_BYTES`. |
| Dead block builder | reuse | `src/livevalue.rs` | `dead_payload` and `is_dead_block`. |
| Configuration and token load | reuse | `src/config.rs` | `load_config` and the token loader of a target. |
| Stub relay for tests | reuse | `tests/relay.rs` | `StubServer`. `tests/provision.rs` shows a CLI test with a stub. |

## Files To Change

- `src/main.rs`
- `src/relay.rs`
- `src/livevalue.rs`, only if `is_dead_block` must become `pub` for the
  binary
- `src/lib.rs`, only for a new public export
- `tests/grant.rs` (new)
- `docs/runbooks/musicindex-live-publisher-configuration.md` §Publisher CLI:
  add the three commands, the JSON output and the exit codes

Do not change the producer crates, the unit files or the configuration
format.

## Acceptance Criteria

Mechanical. `tests/grant.rs` runs the binary against `StubServer` and
proves each item:

1. `grant issue` sends `POST /v1/liveitems/{event_id}/grants` with the
   bearer token of the target and a body with exactly the keys `label`,
   `end_block` and, with `--expires`, `expires_in_secs`.
2. The end block in that body has one destination with the address
   `no-v4v-track@example.invalid`. It has the `dead_block_title` and the
   `dead_block_image` of the target, and a `blockGuid` that is a UUID.
3. `--expires 4h` sends `14400`. `--expires 59` and `--expires 31622401`
   give exit code 1 and send no request.
4. After a `201`, the token file has the token, mode `0600`, and the JSON
   output has the keys of §JSON Output. The stdout and the stderr do not
   contain the token.
5. An existing `--out` path and a parent directory with mode `0755` each
   give exit code 4 and send no request. A missing parent directory is
   made with mode `0700`, and the issue continues. `--out ~/g/a.token`
   writes `$HOME/g/a.token`.
6. A `dead_block_image` under `{endpoint}/v1/liveitems/{event_id}/artwork/`
   gives exit code 1 and sends no request.
7. `grant list` sends `GET` and prints the grants. It ignores a key that it
   does not know in a grant.
8. `grant revoke` sends `DELETE /v1/liveitems/{event_id}/grants/{grant_id}`
   and prints `revoked` and `end_block_served`.
9. Each relay answer of §Exit Codes gives its exit code. With `--json`,
   the error output has `relay_error` with the relay code.
10. A target that is not in the configuration gives exit code 3 and sends
    no request.
11. A unit test proves that the `Debug` output of the grant token type and
    of the issue response does not contain the token.

Visual: none.

## Checks

```bash
cargo fmt --all -- --check
cargo clippy --workspace -- -D warnings
cargo test --workspace
```

## Rules For The Delegate

- Read `AGENTS.md`, ADR 0051 and this task before you start.
- Write each comment and each documentation change in Simplified Technical
  English. The skill is `/home/citizen/.agents/skills/asd-ste100/SKILL.md`.
- Do not commit. Leave the change in the working tree. The main session
  reads the diff, runs the checks and commits.
- Do not make an architecture decision. If the task and the code do not
  agree, stop and report.
- Put a temporary file of more than 100 MB in `target/`, not in `/tmp`.
  Delete your temporary files at the end.

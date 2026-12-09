# ADR 0050: Each Input From Outside The Process Has A Byte Limit

- Status: Accepted on 2026-12-09 by the operator.
- Date: 2026-12-09
- Bar: crosses modules (the publisher, `liquidsoap-now-playing` and
  `now-playing-drop`). Without this record, an agent can add a new read with
  `std::fs::read` or `Response::json`, and the process has no bound again.
- Changes: ADR 0045 §The Segment Rule (R-READ-6).
- Class: durable. It describes how the workspace reads input. It does not
  describe one design.
- Operator choice, 2026-12-09: the operator asked the main session to correct
  each finding of the security audit. The main session selected the rules
  and the limits below.

## Context

Security audit of 2026-12-09, publisher findings 3, 4, 7, 9, 11 and 12. The
notes are in `.idea/security-audit/`. That folder is not in version control.

- The drop file reader, the display state reader, the token loader and the
  state and picture readers of `liquidsoap-now-playing` follow a symbolic
  link. They do not check the file type. A FIFO with no writer stops the
  producer before its freshness check. A link to `/dev/zero` gives a read
  with no end. Most of these reads have no byte limit.
- The picture reader examines the size of the path, and then reads the path
  again. The second read can get a different file.
- The drop file reader examines the owner of the file. It accepts a file
  that other users can write.
- The token loader gives a warning for a token file that other users can
  read, and then uses the token. The runbooks already tell the operator to
  use mode `0600`.
- The show log opens its daily file through a symbolic link.
- The publisher and the route service client read HTTP response bodies with
  no byte limit.

Each precondition needs a local user with write access to a directory of
the station, an operator error in a mode, or a hostile server. The default
systemd directories have mode `0700`. These rules are defense in depth.

## Decision

### R-READ-1: One Crate Reads Each Input

The workspace member `bounded-read` holds each function of this record. A
read of a local file that a different process writes, and a read of an HTTP
response body, use that crate. Do not write a second copy of a function of
this crate in a different member.

### R-READ-2: A Local File Is A Regular File, Opened One Time

On Unix, the crate opens the path with `O_NOFOLLOW`, `O_NONBLOCK` and
`O_CLOEXEC`. It examines the file type through the opened descriptor. A
symbolic link, a FIFO, a socket, a device or a directory gives an error.
Each check of owner, mode and size uses the same descriptor. The crate does
not open the path a second time.

On a platform that is not Unix, the crate opens the path with the standard
library and keeps the type and size checks.

### R-READ-3: Each Read Has A Limit

The caller gives a byte limit. The crate reads at most the limit and one
byte more. A larger input gives an error that names the path or the URL and
the limit. It does not give a partial input.

The limit of each input is a named constant at the caller:

| Input | Limit |
|---|---|
| Drop file | 1 MiB |
| Display state file | 1 MiB. The relay body limit of 8 KiB does not apply to the file. |
| Token file | 4 KiB |
| `liquidsoap-now-playing` state file | 1 MiB |
| `liquidsoap-now-playing` picture | The present `MAX_PICTURE_BYTES` |
| Relay response body | 256 KiB. A metadata snapshot wraps a stored text of up to 64 KiB (relay ADR 0016 R-PAYLOAD-6). |
| Route service response body | 1 MiB |

An HTTP limit applies to the decoded body, while the crate reads it. It
does not use `Content-Length` only.

### R-READ-4: A File That Others Can Change Is Refused

- The publisher refuses a drop file with a group write bit or an other
  write bit, the same as a drop file with a wrong owner. The publisher publishes the dead
  block for that path (ADR 0029 §Publisher Behavior).
- The publisher refuses a token file with a bit in mode `0o077`. The load of the
  configuration stops with an error that names the path and mode `0600`.
  The publisher does not start with that token.

### R-READ-5: The Show Log Does Not Follow A Link

The show log opens its daily file with `O_NOFOLLOW` and examines the file
type through the descriptor. The publisher refuses an existing show log
directory that a group or other users can write. A refusal has the same result as an open
error of the show log today.

### R-READ-6: The Chapter List Has A Count Limit

A `podcast chapters` JSON array with more than 500 entries gives no chapter
segments. The slot text and the producer apply this limit before §The
Segment Rule of ADR 0045. They count each entry of the array, also an entry
that is not timed. The producer writes one error in the log for each `seq`,
as for a chapter list that is not an array.

The slot text function is quadratic in the number of entries. Without the
limit, one file with a large chapter tag can stop the Liquidsoap process of
the station. The two sides must apply the same limit, or the `playId` of
the frames and of the drop files becomes different (ADR 0045 §Invariants).

## Consequences

- An operator with a token file of mode `0640` or `0644` gets a stop at
  start. The error gives the fix: `chmod 0600` on the path. The token files
  that `provision` writes have mode `0600` already.
- An operator who uses a symbolic link for a token file or for a drop file
  gets an error. The runbooks do not use a link.
- A response or a file above its limit gives an error, not a slow failure.

## Guards

| Rule | Guard |
|---|---|
| R-READ-1 | Manual check: the last review of each diff that adds a read. A test cannot find a new read call with no false result. |
| R-READ-2 | Unit tests of `bounded-read` with a symbolic link, a FIFO with no writer and a directory. The FIFO test must end, not block. |
| R-READ-3 | Unit tests of `bounded-read` at the limit and one byte above it, for a file and for an HTTP body from a local test server. |
| R-READ-4 | A watcher test with a drop file of mode `0666`, and a config test with a token file of mode `0644`. |
| R-READ-5 | A show log test with a symbolic link at the daily path. The target file does not change. |
| R-READ-6 | The shared cases of `liquidsoap-now-playing/tests/segment-boundaries.json` at 500 and 501 entries. The slot text side needs `scripts/check-slot-boundaries.sh` on a host with Liquidsoap (ADR 0045 §Verification). |

## Alternatives Considered

### A Helper In Each Member

Each member gets its own small function. This needs no new crate. But the
copies can become different, and the global rule of the operator forbids a
changed copy of a base component. Not selected.

### The `rustix` Or `nix` Crate

These crates give typed `openat` and `fstat` calls. The standard library
gives `OpenOptionsExt::custom_flags` and `File::metadata`, and `libc` gives
the flag values. `libc` is already in `Cargo.lock`. Not selected.

## References

- ADR 0029 §Publisher Behavior.
- `docs/reviews/nowplaying-publisher-audit-review.md`.

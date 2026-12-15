# ADR 0051: The Token Of An Event Issues Grants

- Status: Accepted on 2026-12-14 by the operator.
- Date: 2026-12-14
- Bar: crosses repositories. The relay must add the grant routes, and HitIt
  calls the grant commands. The relay token model is difficult to change
  later. Without this record, an agent can give the primary token of an
  event to a DJ again, as ADR 0023 told the operator before this record.
- Changes: ADR 0023 §The DJ Side Stays Manual, second item.
  The DJ publisher gets a grant, not the primary token of the event.
- Class: situational. It describes the access model of one relay design.
- Operator choice, 2026-12-14: write the ADR for grants now. AzuraCast stays
  optional, because a station can operate with Liquidsoap only. The
  selection of a grant from a time slot waits for more information
  (§Not Decided).

## Context

`docs/reviews/event-access-grants-findings.md` gives the evidence.

- The relay keeps one token hash for each event (relay ADR 0001). It has no
  route to add, rotate or revoke a token.
- At a DJ handoff, the DJ publisher uses a copy of the primary token of the
  station event (ADR 0023 §The DJ Side Stays Manual).
- After the set, the DJ can continue to publish to the event. The station
  can remove that access only with a new event. A new event has a new
  `event_id`, so each feed that names the earlier event stops.
- Liquidsoap and AzuraCast control the audio of a DJ. They do not control
  the relay token of the DJ (findings §Research Result).

## Decision

A **grant** is a second relay token for one event. The primary token of the
event issues and revokes it. An **end block** is the dead block that the
relay serves when a grant ends. These are project terms.

### R-GRANT-1: The Relay Gives Grants

This rule is a request to the relay. A relay ADR owns the wire form. The
publisher needs these functions:

1. Issue: a request with the primary token of the event makes a grant. The
   request gives a label, an optional end time and the end block
   (R-GRANT-3). The relay returns the grant ID and the grant token. It
   returns the grant token one time and keeps only its hash.
2. List: a request with the primary token gives each grant of the event,
   with its ID, its label, its end time and its time of issue. The list
   gives no token and no token hash.
3. Revoke: a request with the primary token and a grant ID removes the
   grant. Each subsequent request with that grant token gets `403`.
4. A grant token can publish a block, publish a display state, send a
   keepalive and send a picture, as the primary token can.
5. A grant token cannot issue, list or revoke a grant. It cannot delete the
   event. The relay refuses each of these requests with `403`.
6. After its end time, the relay refuses a grant as it refuses a revoked
   grant.
7. The relay keeps a grant of a reserved event over a restart, as it keeps
   the primary token (relay ADR 0001).
8. The relay limits the number of grants of an event and the length of a
   label. The relay ADR sets the values.

### R-GRANT-2: A Grant Can Get More Conditions Later

The grant record of the relay must accept a new optional field with no
change to the existing fields. §Not Decided names two possible fields: a
switch that the primary token turns on and off, and a start time. This ADR
adds no field.

### R-GRANT-3: A Grant That Ends Leaves A Dead Block

Problem: when a grant ends during a DJ set, the last DJ block stays as the
snapshot. The DJ publisher then gets `403` and stops (mandate 7). The
listeners continue to pay the last DJ track while different audio plays.
That is a payment to a wrong artist.

Rule:

1. `grant issue` builds the end block. It is the dead block of the target
   (ADR 0033): one destination at `no-v4v-track@example.invalid`, the
   `dead_block_title` and the `dead_block_image` of the target, and a new
   `blockGuid`.
2. The issue request gives the end block to the relay.
3. A grant ends by a revoke or by its end time. If the current snapshot
   came from that grant, the relay then serves the end block as the
   snapshot.
4. The relay does only the checks of a publish on the end block. The
   publisher owns the dead block form.

If the station publisher holds its producer lock, it then restores its
block over the end block. ADR 0023 §The Publisher Restores Its Block gives
that rule. If it does not hold the lock, the listeners pay nobody until
the next block of the station. They never pay a wrong artist.

The relay ADR decides what occurs to the display state of the grant at its
end.

### R-GRANT-4: The Publisher Commands

The control surface of ADR 0004 gets three commands. HitIt calls them, as it
calls `target add`.

- `grant issue --target NAME --label TEXT --out PATH [--expires DURATION]
  [--json]` issues a grant with the token of the target. It writes the grant
  token to `PATH`.
- `grant list --target NAME [--json]` lists the grants of the event of the
  target.
- `grant revoke --target NAME --grant GRANT_ID [--json]` revokes one grant.

Each command follows ADR 0004 §Invariants and AGENTS.md §5:

1. No command accepts a token as an argument. No command prints a token.
2. `grant issue` refuses a `PATH` that exists. It never replaces a token
   file. This is the same rule as `provision`.
3. The grant token file has mode `0600`. Its parent directory has mode
   `0700`. The write goes to a temporary file in the same directory, then a
   rename (mandate 6).
4. The output gives the grant ID, the label, the end time and the path of
   the file.
5. When the token of the target is a grant, the relay refuses the request.
   The command then exits with a message that says that only the primary
   token of the event can manage grants.
6. The exit codes of a missing target, a refusal of the relay and a command
   failure are different and stable (ADR 0004 §Invariants).
7. The commands do not publish a block and do not restart a service.

### R-GRANT-5: The DJ Side Uses A Grant

- The station operator issues a grant for each DJ and sends the grant token
  file to the DJ through a private path. Copy it as a token file
  (AGENTS.md §5).
- The DJ adds the file with `target add`, as for any token file. The DJ
  publisher does not know that its token is a grant.
- At the end of the set, or when the station does not trust the DJ, the
  station operator revokes the grant.
- A revoked grant is a revoked token for the DJ publisher. It exits, and
  systemd marks the unit `failed` (mandate 7).

## Not Decided

- **The selection of a grant from a time slot.** AzuraCast holds a schedule
  for each DJ account and refuses a login out of the slot (findings
  §Research Result). AzuraCast is optional, so a rule cannot depend on it.
  The operator wants details of the time slot system of voidzero.stream,
  which uses Liquidsoap with `butt` clients, before a decision. A
  subsequent ADR selects the source of the slots, and it can use
  R-GRANT-2.
- **Rotation of the primary token.** ADR 0004 §Non-Goals stays. A grant is
  not a rotation.

## Before Implementation

1. The relay session reads R-GRANT-1 to R-GRANT-3 and writes a relay ADR,
   or tells which function it cannot give.
2. The operator reviews the relay ADR.
3. The orchestrator sends the HitIt request for the grant commands.

Each step is done. The operator accepted relay ADR 0017 on 2026-12-14. The
publisher implements R-GRANT-4 in commit `978ec5a`, and the relay of
`6e268c0` runs on api.musicindex.org since 2026-12-15.

## Verification

Mechanical, unit tests with a stubbed relay:

- Each command of R-GRANT-4 sends the correct request and reads each status
  of the relay ADR.
- No command output, error message or `Debug` output holds the grant token
  or the token of the target.
- `grant issue` refuses an existing `PATH`, and the new file has mode
  `0600`.
- The end block of `grant issue` has the dead block form of ADR 0033 and a
  `blockGuid` that is different from each block that the target sent.

Manual, on the test station with a DJ publisher:

1. Issue a grant. The DJ publisher publishes with it.
2. Revoke the grant during the set. The snapshot becomes the end block. The
   DJ unit becomes `failed`.
3. End the set. The station publisher restores its block in a maximum of
   one keepalive interval.
4. Issue a grant with an end time of a few minutes. After the end time, the
   result is the same as in step 2.

Result, 2026-12-15: the mechanical items pass (`tests/grant.rs`). Manual
steps 1 to 4 pass with a simulated DJ publisher on the test station (test
station log, steps 77 to 82). The relay steps of relay ADR 0017, with a
relay restart, also pass (steps 83 to 87). The check with a DJ who streams
audio to the station is open.

## Consequences

- The DJ never holds the primary token of the station event.
- The station can remove the access of a DJ with no new event.
- The relay keeps more token hashes and one end block for each grant.
- The research tutorial §DJ Takeover, the user journey of the live DJ and
  the HitIt broadcast screens change at the implementation.
- HitIt needs a request for the grant commands. The orchestrator sends it.

## Alternatives Considered

### Rotation Of The Primary Token

Rejected. A rotation removes the access of the DJ, but also stops the
station publisher until it gets the new token. It does not give two
senders their own access.

### The CLI Publishes A Dead Block After A Revoke

Rejected. It breaks ADR 0004 §Invariants, because a control command then
publishes. It also does not cover a grant that ends by its end time with
no command.

### The Relay Clears The Snapshot At The End Of A Grant

Rejected. A client such as the v4vmusic.com client keeps the last block
payable when a block has no destination (AGENTS.md §4). Only a dead block
stops the payment safely.

### A Grant That Follows The AzuraCast Schedule

Not selected now. AzuraCast is optional. §Not Decided keeps this choice
open.

## References

- `docs/reviews/event-access-grants-findings.md`
- ADR 0004, ADR 0023, ADR 0029 and ADR 0033 of this repository
- `musicindex-live-relay`: `docs/adr/0001-reserved-live-items.md`,
  `docs/adr/0002-live-lease.md`
- musicindex-research `c5271fa`:
  `research_notes/azuracast/dj-access-and-schedules.md`

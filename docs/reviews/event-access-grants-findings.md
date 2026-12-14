# Event Access For A Handoff: Findings

Status: Open. Review next, before other new work. The operator asked for
this review on 2026-12-13.

This document is advisory. It states no rule. It records a defect of the
token model at a DJ handoff and a proposal. A new ADR in this repository
and a relay ADR own each rule that comes from it.

## Summary

The publisher of a station gets one token for its event. It cannot give
access to a different producer, and it cannot remove that access. At a
handoff, the DJ gets a copy of the primary token of the event. After the set,
the DJ keeps that access for all time.

## Findings

### Finding 1: The Relay Has One Token For Each Event

- The relay keeps one `token_hash` for each reserved event (relay
  ADR 0001 §Reserved Items Are Durable).
- The relay gives the token one time. It has no route to rotate the token,
  to add a second token or to revoke a token.
- Relay ADR 0001 §Follow-Up Work: "Today a lost token still means a new
  item."

### Finding 2: The DJ Gets The Primary Token Of The Station Event

- ADR 0023 §The DJ Side Stays Manual: "The DJ publisher needs the token of
  the station event."
- `docs/runbooks/musicindex-producer-tutorial.md` line 269 tells the
  operator to copy the token file of the station event to the DJ computer.
- `docs/architecture/user-journeys.md` line 76, journey of the live DJ,
  step 1, uses the same token.

### Finding 3: The Station Cannot Remove The Access Of A DJ

- After a handoff, the DJ can publish to the station event at any time. The
  DJ can then send payable blocks for station audio.
- The only correction is a new event. A new event gets a new `event_id`,
  so each feed that names the earlier event stops.
- Inference: a lost DJ computer or a DJ who is no longer trusted is a risk
  to payments with no limit in time.

### Finding 4: This Repository Cannot Correct The Flaw Alone

- ADR 0004 §Non-Goals: "No token rotation."
- Each correction needs a relay change, because the relay checks each
  token.

## Proposal

### Relay: Grants For Each Event

A **grant** is a token that the token of an event issues. It gives access
to that event only. This is a project term.

- `POST /v1/liveitems/{event_id}/grants` needs the token of the event. The
  relay returns the grant token one time. It keeps the hash of the grant
  token, a label and an optional end time.
- `GET /v1/liveitems/{event_id}/grants` lists the grants with no token.
- `DELETE /v1/liveitems/{event_id}/grants/{grant_id}` revokes one grant.
- A grant token can publish and send a keepalive. It cannot issue, list or
  revoke a grant.

### Publisher: Grant Commands

- The control surface of ADR 0004 gets `grant issue`, `grant list` and
  `grant revoke`. HitIt calls these commands, as it calls `target add`.
- `grant issue` writes the grant token to a file with mode `0600`. It does
  not print the token (AGENTS.md §5).
- The operator sends that file to the DJ. The DJ adds it with `target add`.
- ADR 0023 changes: the DJ gets a grant, not the token of the event. The
  rules of the read-back stay the same.

## Points For The Review

1. **A revoke during a DJ set.** After a revoke, the last DJ block stays as
   the snapshot. ADR 0023 restores the station block only over a dead block.
   Thus the last DJ track stays payable after the revoke.

   Proposal: when the relay revokes the grant that sent the current
   snapshot, it puts the dead block in its place. The station publisher then
   restores its block in one keepalive interval with the rule of ADR 0023.
2. **An end time.** Proposal: an optional `--expires` value, for example
   `4h` for one set. After that time the relay refuses the grant, also if
   nobody revokes it.
3. **The supply of the grant to the DJ.** Proposal: a file that the
   operator copies. This agrees with ADR 0004. A claim code is easier for a
   DJ, but the relay then needs one more route.
4. **The owner of the issue.** The proposal puts the issue in the
   publisher, because the publisher holds the token of the event. HitIt has
   the admin credential of the relay. The review must make sure that HitIt
   does not issue grants with that credential.
5. **The bar for a decision record.** The change crosses the publisher,
   the relay and HitIt. It needs a new ADR in this repository and a relay
   ADR. Each relay change goes to the orchestrator as a handoff.

## Research Before The ADR

The proposal above can change after this research. Give the
evidence for each answer, and mark each inference as an inference.

1. Find out if Liquidsoap has a design for access to a live input
   that is equivalent to a grant. Examine its harbor input and its
   authentication function.
2. Find out if Liquidsoap, or a different part of the station, can select
   the applicable grant from a time slot. An example is a DJ who can publish
   only from 20:00 to 22:00 on Friday.
3. Examine AzuraCast. Find out if AzuraCast has DJ accounts with a
   schedule, and if it can refuse a DJ out of the scheduled time.
4. For each result, write which part holds the schedule, which part
   refuses access, and what the publisher and the relay must do.

## Research Result

The orchestrator session did the research on 2026-12-14. The note is
`research_notes/azuracast/dj-access-and-schedules.md` in musicindex-research,
commit `c5271fa`. It examined AzuraCast 0.24.1 at commit `2a52da3` and
Liquidsoap `main` at commit `c222ba2`. The note gives the evidence for each
answer.

1. Liquidsoap has no design that is equivalent to a grant. The harbor input
   has one fixed password or one `auth` function that it calls at each
   login. It has no token list, no revoke and no end time.
2. Yes, in two parts. Liquidsoap has time predicates, for example
   `{5w and 20h-22h}`. AzuraCast keeps a schedule for each DJ account in its
   database.
3. Correct. A DJ account ("streamer") has the flag `enforce_schedule`. With
   that flag, AzuraCast refuses the login out of the slot. A task that runs
   each minute disconnects a DJ after the end of the slot. The login of the
   user `source` with the station source password has no schedule check.
4. Each of these controls applies to the audio of the DJ only. AzuraCast
   does not know the relay token of the DJ. Thus the grants of §Proposal
   stay necessary.

The main session examined these claims in the AzuraCast source:
`DjAuthCommand.php` allows a login only with a correct password and
`canStreamerStreamNow`. `Scheduler.php` returns `true` for each time when
`enforce_schedule` is `false`.

### The Options Of The Note

| Option | Who holds the schedule | What the relay needs |
| --- | --- | --- |
| A. A grant with an end time (§Proposal) | The operator, in a second location | Grant routes and an end time |
| B. Grants that follow the AzuraCast schedule | AzuraCast. The station publisher reads it with an API key. | Grant routes, a start time, an end time and a route to change them |
| C. Grants that follow the live state of AzuraCast | AzuraCast, through its login check | Grant routes and an armed flag that only the event token can set |
| D. Liquidsoap time predicates | The Liquidsoap script | Nothing. This option controls audio only, so it does not correct the defect. |

Inference of the note, not tested:

- Options A, B and C all need the grant routes. The relay request for
  grants is thus the same first step for each option.
- In option C, the station publisher arms the grant of the DJ at
  `live_connect` and disarms it at `live_disconnect`. The station
  publisher needs no AzuraCast credential. The end of access can be late by a
  maximum of one minute after the slot end.
- Options B and C apply only to a DJ account with `enforce_schedule`. The
  station publisher cannot map a `source` login to a grant.

### Test Station Values

The publisher session read these values on 2026-12-14 at 17:56 UTC (station
log step 76). The read changed nothing on the server.

- AzuraCast is 0.24.1 at commit `2a52da3`. This agrees with the note.
- Liquidsoap is 2.4.6, not the `main` checkout of the note. The note says
  that `time.predicate` of 2.4.x reads only the first predicate of a string.
  This applies to option D only.
- Station 1 has `enable_streamers` = 1 and
  `disconnect_deactivate_streamer` = 0. Thus, after a disconnect at the
  slot end, AzuraCast does not set the DJ account to inactive. With
  `enforce_schedule`, the login check continues to refuse the DJ out of the slot.
- The station has one DJ account. It is active, it has
  `enforce_schedule` = 0, and it has no schedule items. Thus AzuraCast
  refuses this DJ at no time. Options B and C need the operator to set
  `enforce_schedule` and the slots first.

## Next Step

1. The operator reviews this document and selects option A, B or C.
2. The main session writes the ADR of this repository with the status
   `Proposed` and sends the relay request to the orchestrator.

# ADR 0020: The Publisher Writes The Live Item Through Studio

> Archived: superseded by [ADR 0049](../../adr/0049-the-publisher-does-no-studio-work.md) on 2026-12-08. HitIt makes each Studio call, and the publisher has no Studio client. ADR 0049 keeps no rule of this record.
> Read this record for research only.

- Status: Superseded by ADR 0049 on 2026-12-08. Accepted on 2026-12-07 by the operator.
- Date: 2026-12-07
- Owner: operator
- Accepted: 2026-12-07 by the operator. The operator accepted the recommendation of each item, and selected
  "HitIt runs studio end" for item 6.
- Operator choice, 2026-12-07, relayed by the orchestrator: item 1 pins the crate by the pushed commit `fb510ee`,
  not by a tag. The operator does each push and each tag.
- Operator choice, 2026-12-07, relayed by the orchestrator: item 1 moves the pin to `b3e0ab2`, which the operator
  pushed. Item 7 uses `Error::DraftWithChanges`.
- Operator choice, 2026-12-07, relayed by the orchestrator: item 7. A feed draft with changes is a wait, not a
  stop.
- Revised: 2026-12-07, packet b. The CLI has no `--instance` option, so each command takes `--config PATH`, and
  the key is in the folder of the config file (items 2, 4, 5 and 6). One `endpoint` for each configuration
  replaces the relay origin check of item 4.
- Revised: 2026-12-07, packet d, defect corrections from the Studio code at `b3e0ab2` (main session). Studio ends
  the grant at `ended` (`crates/core/src/pipeline.rs`, `write_granted` step 6), so item 6 removes the two values
  before `ended`. Studio permits only `pending` to `live` and `live` to `ended` (`crates/core/src/live.rs`,
  `set_status`), so item 10 sends no second `live`. The service reads the configuration only at its start, so
  item 10 names a restart after `target studio`.
- Source: packet a of `docs/tasks/studio-client-task-001-studio-client.md`. The operator told the orchestrator on
  2026-12-07 to start this record, with the two live values of Studio ADR 0323.
- Uses: Studio ADR 0110 (the interface between Studio and an app), Studio ADR 0323 (two live values), relay ADR 0015
  (the `musicindex` endpoint), publisher ADR 0016 (instances and events), publisher ADR 0017 (the state folder).
- Bar: crosses repositories (the publisher, Studio, HitIt and the relay). It adds a build dependency on Studio. Without
  this record, an agent can end the show of the feed at each restart of the service.

## Context

Facts on 2026-12-07:

- The publisher has no Studio client. It sends the payloads, the display states and the keepalive to the relay
  (`src/relay.rs`). Studio is the only writer of the feed. A granted write goes through the Studio API.
- musicindex-studio `fb510ee` has the crate `studio-app-client` (`crates/app-client`, license AGPL-3.0, the same as
  this repository). It does the pairing, the signed requests and the grant vault key. Its `Client` has `whoami`,
  `shows`, `set_status`, `set_live_value`, `remove_live_value` and `remove_live_value_of`. `Show` has `grant_id`,
  `item_guid`, `status` and `live_values`. The crate uses blocking `ureq`.
- The newest Studio tag, `v0.1.0-rc.37` (`eadd838`), does not hold Studio task 311 (`3e9f090`). Task 311 adds
  `remove_live_value_of` and `Show::live_values`. musicindex-studio `fb510ee` holds task 311 and the Bar line
  correction of Studio ADR 0323.
- Studio ADR 0323: a live item has a `socket.io` value and a `musicindex` value. Studio writes `socket.io` first in
  the feed, whatever the sequence of the requests. `PUT /app/v1/shows/{grant_id}/live-value` sets only the value of
  the protocol in its body. `DELETE` on the same route with a `protocol` removes only that value.
- Studio ADR 0110 item 26: the origin of each live value `uri` is the live value origin that the app gave at the
  pairing. Studio refuses a value on a different origin with `LiveValueInvalid`.
- Relay ADR 0015 (accepted in relay `2d7ba19`) R-MI-1: the `musicindex` address is
  `https://api.musicindex.org/v1/liveitems/{event_id}`, with no query and no trailing slash. The relay create and
  reserve responses give `live_item_url="/v1/liveitems/{event_id}"`.
- The Socket.IO address of the relay is `/event?event_id={event_id}` (`socket_io_url` in the relay response).
- Publisher ADR 0016: one instance for each show, and one instance for each event. HitIt starts and stops the
  services. The publisher keeps the token file of each target in `~/.config/musicindex-live-publisher/<instance>/`.
- AGENTS.md §Neighbors forbids a build dependency on HitIt and on the relay. It does not name Studio.
- HitIt task `adr-0059-task-020-studio-connection.md` waits for packets a to c of the Studio client task. HitIt ADR
  0096 renamed v4vmm to HitIt. The task packet uses the name v4vmm.

## Decision

Each item is the recommendation of the main session. The operator accepted each item on 2026-12-07.

### 1. The Dependency

The publisher depends on `studio-app-client` through a pushed commit of the Studio repository, `b3e0ab2`.
`b3e0ab2` holds `fb510ee` and adds `Error::DraftWithChanges` (item 7).
`Cargo.toml` pins that commit with `rev`. A change to a different commit is a change to this item. AGENTS.md
§Neighbors names this dependency.

### 2. The Key

The publisher uses `FileSigner` of the crate. Each instance has its own key in
`<folder of the config file>/studio/studio.key`, with mode 0600, in a folder with mode 0700. For the unit
`musicindex-live-publisher@.service` that is `~/.config/musicindex-live-publisher/<instance>/studio/studio.key`. This is
the same rule as the token files (AGENTS.md §5). Each instance pairs one time.

### 3. The Configuration

The configuration of the instance gets a table `[studio]` with the key `origin`, the Studio origin that the pairing
saves. Each target that writes a feed gets the key `studio_live_item_guid`. A target with no
`studio_live_item_guid` writes no feed. `config show` prints the Studio origin and the short key, never the content
of the key file.

### 4. The Pairing Command

`musicindex-live-publisher studio connect --config PATH` reads the pairing text from the clipboard by default.
With `--prompt` it reads a prompt with no echo. It refuses a pairing text in an argument or in an environment
variable. `--json` prints one result object for HitIt.

The live value origin is the origin of the relay `endpoint`
of the instance. A configuration has one `endpoint` for all its targets, so each target has the same relay origin.
Studio fixes one origin for each pairing. On `CodeUsed` the command tells the user that a different app possibly used the pairing
text. The user must then remove that app in Studio.

### 5. The Show Of A Grant

`musicindex-live-publisher target studio --config PATH --target NAME --live-item-guid GUID` sets `studio_live_item_guid` of a
target. HitIt runs it when it attaches an event. The publisher acts only on the grant with that value in `Show::item_guid`. At startup and at `target studio`, the publisher refuses a `studio_live_item_guid` of a different instance.
It uses the check of ADR 0016 §One Instance For Each Event.

### 6. The Time Of Each Write

When the service starts with a target that has a grant:

1. It sets the `socket.io` value with `uri = {relay origin}/event?event_id={event_id}`.
2. It sets the `musicindex` value with `uri = {relay origin}/v1/liveitems/{event_id}`.
3. It sets the status `live`.

The publisher makes the two addresses from the origin of the relay `endpoint` and the `event_id` of the target. The
event ID is percent-encoded in the path and in the query. The values come before the status, so an app never sees
a live item with no live value.

At the end of the event, HitIt runs
`musicindex-live-publisher studio end --config PATH --state-dir PATH --target NAME`. That command:

1. removes the `socket.io` value with `remove_live_value_of`.
2. removes the `musicindex` value with `remove_live_value_of`.
3. sets the status `ended`.

Studio ends the grant at `ended`, and then refuses each granted write with `grant_ended`. Thus `ended` is the last
write. When the status file holds `ended` for the target and its `guid`, `studio end` sends nothing and succeeds.
The command removes only the two values of the publisher. A value with a different protocol stays. A stop of the
service does not end the show, because systemd and the package update also stop the service during a show.

### 7. A Refused Write

The publisher sends a write again after `Network` and `TooManyAttempts`, with backoff, for a maximum of 10 minutes.
It stops the writes of that show immediately after `NotGranted`, `VaultLocked`, `LiveValueInvalid`, `ClockWrong`,
`KeyRequired` and `SignatureInvalid`. A Studio failure never stops, changes or delays a relay payload, a display
state or the dead block. The Studio work runs on its own thread, because the crate is blocking.

When the feed has a draft with changes, Studio refuses a write with HTTP 409 and the code `draft_open`. The publisher
then sends the write again every 30 s. The 10 minute limit does not apply. This rule applies to the writes at the
start and to the writes of `studio end`:

- The service sends the start writes again until they succeed, until `studio end` runs for the target, or until the
  service stops.
- `studio end` sends the end writes again until they succeed, or until the command gets a stop signal.
- During the wait, the status file holds the code `draft_open` for the target. HitIt then shows "Write or discard
  the draft of this feed in Studio". Studio saves each edit of a draft automatically, and a saved draft with
  changes also stops a granted write. Only a write or a discard of the draft ends the refusal.

When the stream of the show is not live, Studio refuses `live` with HTTP 409 and the code `stream_not_live`.
The publisher treats it as the draft wait: a write again every 30 s, with no time limit. The status file holds the
code `stream_not_live`, and HitIt shows "Start the stream of this show". Operator choice, 2026-12-07: keep this wait,
because HitIt can start the service before the stream.

`studio-app-client` at `b3e0ab2` gives this answer as `Error::DraftWithChanges` (Studio ADR 0110 item 28). The
publisher uses that error. The status file keeps the code `draft_open`.

### 8. The Status File

The publisher writes `<state_dir>/studio.json` at each change of the Studio state, with a temporary file and a rename
(AGENTS.md §6). It holds the state of each target, the last error code, the time and the clock warning. It holds no
key, no pairing text, no signed event and no grant vault key. A configuration with a `[studio]` table and no state
folder stops at startup with an error that names `--state-dir`.

### 9. Studio Does Not Answer

At the start or the end of a show, the relay payloads continue. The publisher sends the write again as item 7 gives.
The status file shows the failure, and HitIt shows it to the operator.

### 10. A Restart

At each start, the publisher reads `GET /app/v1/shows` again and finds the grant of item 5. It then does the
writes of item 6 again. Each value write sets a value, so a second write changes nothing in the feed. Studio
refuses `live` for a show that is live already, so the publisher sends `live` only when `Show::status` is not
`live`. The service reads the configuration only at its start, so HitIt restarts the service after
`target studio`.

After `studio end`, a start with the same `guid` sends no write. A new `guid` from `target studio` starts the
writes again.

## Consequences

- The publisher gets a build dependency on the Studio repository and on `ureq`.
- The operator pairs each instance one time. The operator approves each show in Studio for that instance.
- HitIt must run `studio end` at the end of an event. If HitIt does not run it, the feed stays live with its two
  values until the operator ends the show in Studio.
- A Podcasting 2.0 app reads the `socket.io` value, because Studio writes it first (Studio ADR 0323 item 2).

## Open Points

- The HitIt change of HitIt ADR 0059 (task 020) owns the controls for `studio connect`, `target studio` and
  `studio end`, and the display of the status file.

## Alternatives

- One key for each user account, shared by the instances. Not recommended: each instance can have a different relay
  origin, and Studio fixes one origin for each pairing. A shared key also lets a bad instance write the show of a
  different instance.
- End the show when the service stops. Not recommended: a restart or a package update during a show then ends the
  show in the feed.
- Read the `musicindex` address from `live_item_url` of the relay response. Not recommended: a target that exists
  before relay ADR 0015 has no saved response. The fixed address of relay ADR 0015 R-MI-1 is the same.
- Remove each value with one `DELETE` and no protocol. Not recommended: that also removes a value that the user
  added in Studio.
- The publisher writes the feed itself. Refused by Studio ADR 0110: Studio is the only writer of the feed.

## Verification

Mechanical, in packets b and c of the task:

- A config test: the `[studio]` table loads, and `config show` prints the short key and no key content.
- A test with a stub Studio: the start of a target with a grant sends the two values and then `live`, with the two
  address forms of item 6.
- A test with a stub Studio: `studio end` sends `ended`, then removes `socket.io` and `musicindex` by protocol.
- A test: `NotGranted` stops the Studio writes, and the relay payloads continue with no delay.
- A test: `Network` retries with backoff and stops after 10 minutes.
- A test: the status file holds the state and the last error code, and no secret.
- A test: a slow stub Studio does not delay a payload.

Human: the operator pairs an instance with a Studio in operation, approves a show and runs it. The feed must go live
with the two values, and then end.

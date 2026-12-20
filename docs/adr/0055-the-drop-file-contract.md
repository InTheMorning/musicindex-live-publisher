# ADR 0055: The Now-Playing Drop-File Contract

- Status: Accepted on 2026-12-17. The operator chose R-DROP-7 on 2026-12-17. Each other rule restates ADR 0002 and its
  changes.
- Date: 2026-12-17
- Supersedes: ADR 0002 (`docs/archive/adr/0002-nowplaying-drop-file-contract.md`) and the changes of ADR 0002 by
  ADR 0005, ADR 0010 and ADR 0014. This record restates each live rule of that chain. It adds R-DROP-7.
- Uses: ADR 0014 (the meaning of presence for version 3), ADR 0016 and ADR 0029 (the producer lock and the
  liveness), ADR 0024 (a payable block needs the two GUIDs), ADR 0010 (`album` and `play_id`), ADR 0054
  (`feed_title`).
- Bar: crosses modules. Each producer writes the file and the publisher reads it. A change of the file is also
  difficult to change later, because the packages update one at a time (ADR 0053).
- Class: situational. It describes the current input of the publisher.
- Operator choice, 2026-12-17: a new optional field does not start a new version (R-DROP-7).
- Revised: 2026-12-20. R-DROP-5 gets the optional field `group`. musicindex ADR 0149 R-PODSEARCH-5 item 5 owns
  its meaning. It is an optional field, so the version does not change (R-DROP-7).

## Context

ADR 0002 has three changes, by ADR 0005, ADR 0010 and ADR 0014. ADR 0054 needs a fourth change: an optional
field in version 3. Global `CLAUDE.md` §Consolidate A Changed Decision requires one current record before a fourth
change. This record is that record.

## Decision

### R-DROP-1: The Publisher Owns The File

- The input of the publisher is one JSON drop file. This repository owns its contract.
- A producer does not depend on a different producer, on HitIt or on the relay. It writes facts about the track
  that plays and its value routes.
- The publisher owns the transformation to the payload that the relay receives.

### R-DROP-2: The Version

- The current schema string is `musicindex.nowplaying/3`.
- The publisher ignores each other version, and it never guesses a version. Versions 1 and 2 are ignored.
  The publisher then publishes the dead block for that path (ADR 0029 §Publisher Behavior).
- Malformed JSON, a missing `schema` field or a version 3 file that does not match the fields below is an input
  error of the parser.

### R-DROP-3: Presence

ADR 0014 owns the meaning of presence for version 3:

- A present file with routes in `value_routes` means that a payable track plays.
- A present file with an empty `value_routes` means that a track plays that is not payable.
- An absent file means that no track plays.

A block pays its routes only when the file has a feed GUID and a track GUID (ADR 0024).

### R-DROP-4: The Write

- A producer writes the file to a temporary file in the same folder. Then it renames the temporary file into its
  position.
- The publisher reads only a renamed file.
- A producer holds an exclusive lock on `.producer.lock` in the same folder for the life of the process. ADR 0016
  and ADR 0029 own the lock and the liveness.

### R-DROP-5: The Fields Of Version 3

| Field | Type | Required | Meaning |
|---|---|---|---|
| `schema` | string | yes | `musicindex.nowplaying/3`. |
| `target` | string | yes | The publish target name. |
| `artist` | string | yes | The artist of the track that plays. |
| `title` | string | yes | The title of the track that plays. |
| `duration_secs` | number or null | no | The track duration in seconds, from the headers of the audio stream. No code examines it. |
| `image` | string or null | no | The artwork URL. |
| `feed_guid` | string or null | no | The MusicIndex feed GUID, when it is known. |
| `track_guid` | string or null | no | The MusicIndex track GUID, when it is known. |
| `album` | string or null | no | The album of the track (ADR 0010). |
| `feed_title` | string | no | The index title of the feed of the track (ADR 0054). |
| `group` | string | no | The medium group of the feed pair. A producer writes only `podcast`. No key, and each other value, is the group `music` (musicindex ADR 0149 R-PODSEARCH-5 item 5). |
| `play_id` | string or null | no | The identifier of one play (ADR 0010). |
| `value_routes` | array | yes | The payment routes. An empty array is valid. |
| `value_routes_source` | string or null | no | The source of the routes, for diagnostics. |

### R-DROP-6: The Route Fields

Each item of `value_routes` uses these exact field names. They are the names of `PaymentRoute` in HitIt.

| Field | Type | Meaning |
|---|---|---|
| `recipient_name` | string or null | The name of the destination. |
| `route_type` | string or null | The payment route type, usually `node`. |
| `address` | string or null | The destination address. |
| `split` | number or null | The split that the producer supplies. |
| `fee` | boolean or null | True when the route is a fee destination. |
| `custom_key` | string or null | The custom keysend record key. |
| `custom_value` | string or null | The custom keysend record value. |

### R-DROP-7: A Version Change

- A new required field, or a changed meaning of a field, needs a new version string and parser support.
- A new optional field does not need a new version string. A missing optional field has the same meaning as
  `null`.
- The publisher ignores a key that it does not know. Thus an earlier publisher can read the file of a later
  producer.

## Rejected Alternatives

### A Dependency On HitIt

Rejected in ADR 0002. The publisher must build alone. HitIt sends no payloads.

### Payloads From The Producers

Rejected in ADR 0002. The publisher owns the transformation and the meaning of an absent file.

### A Guess For An Unknown Version

Rejected in ADR 0002. A producer can then start a new version, and an earlier publisher never sends money to a
wrong destination.

### A New Version For Each Field

Rejected by the operator on 2026-12-17. A later producer with an earlier publisher then gives the dead block,
and the packages update one at a time (ADR 0053).

## Consequences

- ADR 0002 moves to `docs/archive/adr/`. ADR 0010 and ADR 0014 keep their links to it as history.
- `src/dropfile.rs` and `now-playing-drop/src/lib.rs` implement this record. The parser tests in
  `src/dropfile.rs` cover R-DROP-2 and R-DROP-7.

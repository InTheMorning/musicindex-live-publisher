# ADR 0052: The Mixxx Producer Pays The Show Recipients

- Status: Accepted on 2026-12-15 by the operator.
- Date: 2026-12-15
- Revised: 2026-12-15. HitIt writes no publisher file (HitIt ADR 0113 §The
  Publisher Owns Its Configuration), and its SSH transport sends no stdin.
  R-SHOW-2 and R-SHOW-5 give two publisher commands that write and
  delete the file. The file format does not change.
- Bar: crosses repositories. HitIt writes the show value file and the Mixxx
  producer reads it. Without this record, an agent can put the DJ share in
  the publisher, or pay the DJ for a song with no V4V payment.
- Class: situational. It describes one file contract between HitIt and the
  Mixxx producer.
- Operator choice, 2026-12-15: the DJ recipients are the recipients of
  **Payments for this show** in HitIt (HitIt ADR 0123 §10).
- Operator choice, 2026-12-15: HitIt stores and shows the percentage of the
  song, as `remotePercentage` of a value time split.
- Operator choice, 2026-12-15: a song with no V4V payment gives the dead
  block, also with a show value file. The DJ gets a share only of a payable
  song.

## Context

- A live value replaces the full channel block in Podcast Guru. Podcast Guru
  is the only examined app that reads `podcast:liveValue`
  (musicindex-research `research_notes/podcast-apps/live-value-app-tests.md`,
  §Summary). Thus the show recipients get nothing while the relay serves a
  live value.
- The Mixxx producer writes only the routes of the song
  (`mixxx-now-playing/src/render.rs`). A DJ who plays V4V songs gets no part
  of a boost.
- The station producer pays the episode recipients and the song with
  a `remote_percentage` (ADR 0041 §The Merged Routes). The function
  `merged_routes` of `now-playing-drop` calculates these splits. The Mixxx
  producer uses `now-playing-drop`.
- HitIt edits the recipients of a live item in **Payments for this show**
  (HitIt ADR 0123 §10). HitIt has no field for the part of the song.
- Each contract with a neighbor is a file format, an HTTP call or a command
  line (AGENTS.md "Neighbors"). The publisher makes no Studio call
  (ADR 0049).

## Decision

A **show value file** is a file that gives the show recipients and the song
percentage of one publisher instance. This is a project term.

### R-SHOW-1: The Show Value File

1. The path is
   `$XDG_CONFIG_HOME/musicindex-live-publisher/<instance>/show-value.json`.
   The default of `$XDG_CONFIG_HOME` is `~/.config`. The file is in the same
   folder as the instance configuration of ADR 0021.
2. Only the command `show-value set` of R-SHOW-5 writes the file. It writes
   a temporary file in the same folder and renames it, so that a reader
   always reads a full file.
3. The format is one JSON object:

   ```json
   {
     "schema": "musicindex.showvalue/1",
     "remote_percentage": 90,
     "value_routes": [
       {"recipient_name": "DJ", "route_type": "lnaddress",
        "address": "dj@example.com", "split": 95},
       {"recipient_name": "Show fee", "route_type": "lnaddress",
        "address": "fee@example.com", "split": 5, "fee": true}
     ]
   }
   ```

4. `schema` must be `musicindex.showvalue/1`.
5. `remote_percentage` is the part of the song, a number from 0 to 100.
6. `value_routes` uses the route fields of drop file version 3
   (`PaymentRoute` of `now-playing-drop`). The list holds the show
   recipients, fees included.
7. The file has a limit of 64 KiB. The producer reads it with
   `bounded-read` (ADR 0050 R-READ-1 to R-READ-3).

### R-SHOW-2: HitIt Writes The File From The Show Payments

This rule is a request to HitIt. A HitIt ADR owns the screen and the words.

1. When the operator saves **Payments for this show**, HitIt calls
   `show-value set` for each applicable instance. An applicable instance is
   a Mixxx show instance (HitIt ADR 0111) on the selected broadcast host. Its
   target has the event of the live item.
2. HitIt adds one field for the part of the song, with the recipients. The
   field stores `remote_percentage`.
3. When the operator selects **Feed payments**, HitIt calls `show-value
   clear` for each applicable instance.
4. HitIt does not call the commands for a station instance (R-SHOW-4).

### R-SHOW-3: The Producer Merges The Show Recipients

1. `mixxx-now-playing` reads the file each time that it writes a drop file.
   A change in the file thus applies at the next track or at the next route
   result. The producer does not monitor the file.
2. When the song routes have a usable percentage, the producer writes
   `merged_routes(show routes, song routes, remote_percentage)`. The show
   routes replace the episode group of ADR 0041 §The Merged
   Routes, and the same rule applies (musicindex ADR 0114 R-AMOUNT-3
   and R-AMOUNT-4).
3. When the song routes have no usable percentage, the producer does not
   merge. It writes the song routes as before. A song with no feed GUID or
   no track GUID thus keeps an empty `value_routes` (ADR 0024), and the
   publisher sends the dead block (ADR 0029).
4. When the file is missing, the producer writes the song routes as before.
5. When the file is not correct, the producer writes the song routes as
   before. It logs one warning that names this ADR and the path, at the
   first error and after each change of the error.
6. The publisher does not change. It copies the splits of the drop file
   (ADR 0014).

### R-SHOW-4: The Station Producer Does Not Read The File

`liquidsoap-now-playing` gets the show recipients from the episode file
(ADR 0041). It does not read a show value file.

### R-SHOW-5: The Publisher Commands

The control surface of ADR 0004 gets two commands. HitIt calls them, as it
calls the grant commands of ADR 0051 R-GRANT-4.

- `show-value set --config CONFIG --remote-percentage N --routes-json JSON
  [--json]` writes the show value file in the folder of `CONFIG`. `JSON` is
  one JSON array of routes with the fields of R-SHOW-1 item 6.
- `show-value clear --config CONFIG [--json]` deletes the show value file in
  the folder of `CONFIG`. A missing file is a success.

Each command follows these rules:

1. `show-value set` applies the checks of R-SHOW-1 before it writes. It uses
   the same parser as the producer, so that the producer accepts each file
   that the command writes.
2. The commands do not read or change `CONFIG`. They make sure that `CONFIG`
   exists.
3. The commands send no relay request and restart no service. The producer
   reads the file at the next drop file write (R-SHOW-3).
4. With `--json`, the output on success gives the path and the action. On an
   error, the output has an `error` field, as the other commands.
5. These are the exit codes:

   | Exit code | Cause |
   | --- | --- |
   | 0 | Success. |
   | 1 | Each other error, such as an unknown flag. |
   | 11 | The input is not correct: the percentage, the routes JSON or the size. |
   | 12 | `CONFIG` does not exist. |
   | 13 | The command cannot write, rename or delete the file. |

6. A publisher before this record has no `show-value` command. It exits with
   code 1 and writes `unexpected argument show-value` to stderr.

## Not Decided

- The segment of ADR 0015 can send the show split during a talk. The show
  value file can give those routes in a subsequent change. This record gives
  no decision on that point.
- A DJ takeover (ADR 0023) uses a DJ publisher on the computer of the DJ.
  The file of that instance gives the recipients of the DJ. This record gives
  no decision on a part for the station recipients.

## Verification

### Mechanical

Tests prove these items:

1. `now-playing-drop` parses a correct file. It refuses an incorrect
   `schema` and a `remote_percentage` that is not from 0 to 100. It also
   refuses JSON that it cannot parse and a file larger than 64 KiB.
2. `mixxx-now-playing` with a correct file and a payable song writes the merged
   splits. The example of ADR 0041 §The Merged Routes item 8 gives the
   expected values.
3. `mixxx-now-playing` with a correct file and a song with no GUID pair writes
   an empty `value_routes`.
4. `mixxx-now-playing` with no file, or with a file that is not correct, writes
   the song routes unchanged.
5. A change of the file between two tracks changes the routes of the second
   track.

### Visual

A person does these checks:

1. In HitIt, the operator sets **Payments for this show** and the song part.
   The operator plays a V4V song in Mixxx. A boost in Podcast Guru pays the
   song recipients and the show recipients in the expected parts.
2. The operator plays a song with no V4V payment. A boost pays nobody.

## Consequences

- A DJ gets a part of each boost for a payable song, with no change in the
  publisher or the relay.
- The display state carries the merged block (ADR 0039).
- HitIt needs a change before an operator can use this record. Until then,
  an operator can run `show-value set` by hand.
- The publisher crate uses `now-playing-drop` for the parser of the show
  value file (R-SHOW-5 item 1).

## Alternatives Considered

### The Publisher Adds The Show Recipients

The publisher would merge the routes at the time of the send. Rejected:
ADR 0014 makes each producer the owner of the routes, and the publisher only
copies them.

### The Producer Reads The Live Item From Studio

Rejected: the publisher repository makes no Studio call (ADR 0049).

### Keys In The HitIt Configuration File

The producer reads `~/.config/hitit/config.toml` (ADR 0018). The
show recipients would go in that file. Rejected: that file has no section for
each instance, and HitIt owns its format. A different file gives a contract
that this repository owns and tests.

## References

- ADR 0014, ADR 0021, ADR 0024, ADR 0029, ADR 0041, ADR 0049, ADR 0050
- HitIt ADR 0123 §10
- musicindex ADR 0075 R-VALUE-5, musicindex ADR 0114 R-AMOUNT-3 and
  R-AMOUNT-4
- musicindex-research `research_notes/podcast-apps/live-value-app-tests.md`

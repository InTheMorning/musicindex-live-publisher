# HLS Picture Task 001: The Station Slot Text Puts The Picture In The HLS Stream

Status: Superseded by ADR 0048 on 2026-12-02. Implemented on 2026-12-01 (station log step 72). The code is removed from
the slot text (station log step 74).

ADR 0047 (archived) governed this task (§The Picture Frame, §One Time For Each Song, §The Liquidsoap Settings and §The Station).
ADR 0038 and ADR 0045 govern the segment frame, and ADR 0041 governs the picture file and `state.json`.

## Goal

The reference slot text `liquidsoap/musicindex-state.liq` puts one `APIC` frame with the picture of the file into the
HLS stream of each song. A second metadata change, a minimum of 1 second of stream time after the first, removes it.

## Context

- The slot text reads the picture of each track in `musicindex_write_picture`, in the thread `musicindex_write`, which
  runs each second. That function selects the front cover, else the first picture, and gives the bytes.
- `musicindex_on_frame` runs in the streaming thread. It inserts the segment frame (`TXXX` `musicindex.hls/2`) with
  `radio.insert_metadata(new_track=false, ...)`. The list has `title`, `artist`, `album` and `song` when they are not
  empty, and the `TXXX` frame.
- The HLS output keeps only the latest metadata, and repeats it in each subsequent segment (ADR 0047 §Context).
- A jingle does not read a picture (`musicindex_update_picture` skips it).
- The build host has no Liquidsoap. The main agent runs `liquidsoap --check` and the station test in the AzuraCast
  container of the test station.

## The Rule

1. Settings, near the existing `settings.encoder.metadata.export` line:
   - Remove `apic` from `settings.encoder.metadata.cover`. Keep each other key.
   - Add `apic` to `settings.request.metadata_decoders.recode.exclude`, in the existing append line.
   - Add `apic` to the existing append of `settings.encoder.metadata.export`, with `txxx`.
2. The `APIC` value:
   - Add `musicindex_apic_max = 524288`.
   - In `musicindex_update_picture`, after the picture read of a track that is not a jingle, keep the value for that
     `seq` in a new reference. An example is `musicindex_apic = ref((-1, ""))`. Do not keep a value for a jingle.
   - Change `musicindex_write_picture` so that it also gives the bytes, or add one function that the two use. Do not
     read the media file two times. Do not copy the selection code.
   - The MIME type comes from the first bytes: `\xFF\xD8\xFF` is `image/jpeg`, and `\x89PNG\r\n\x1A\n` is `image/png`.
     A different type gives an empty value.
   - A picture of more than `musicindex_apic_max` bytes gives an empty value.
   - The value is `MIME` + `"\000"` + `"\003"` + `"\000"` + the bytes. The writer adds the encoding byte.
3. The two changes, in `musicindex_on_frame`:
   - Keep the list of the last segment frame insert in a reference.
   - When `musicindex_apic` has a non-empty value for the current `seq`, the segment frame of that `seq` is already
     inserted, and the picture of that `seq` is not sent: insert the last list with `("APIC", value)` added. Mark the
     picture of that `seq` as sent, and keep the stream position of that insert.
   - When the segment frame insert of the same call can carry the picture, add `("APIC", value)` to that insert. Do
     not insert two times in one call.
   - When a sent picture is pending removal, and the position of the inner source is a minimum of 1 second after the
     position of the `APIC` insert: insert the last list with no `APIC`. Then the removal is not pending.
   - Each new segment frame insert has no `APIC`, unless the rule above adds it. Such an insert ends a pending removal.
   - Use the same position as the segment frame: `source.methods(musicindex_inner).elapsed()`. A new `seq` ends each
     pending state of the last `seq`.
4. Comments: cite ADR 0047 at each new block. Change the header comment of the file to name ADR 0047.
5. Change nothing else in the file. Keep the markers `# BEGIN musicindex_boundaries` and `# END musicindex_boundaries`
   and the code between them with no change.

## Base components

| Component | Status | Location | Reason |
| --- | --- | --- | --- |
| Picture selection of the slot text | extend | /home/citizen/build/musicindex-live-publisher/liquidsoap/musicindex-state.liq | `musicindex_write_picture` already selects the front cover. It also gives the bytes for the `APIC` value. |
| Segment frame insert | extend | /home/citizen/build/musicindex-live-publisher/liquidsoap/musicindex-state.liq | `musicindex_on_frame` already inserts metadata at the segment starts. The picture uses the same insert. |
| HLS ID3 reader | reuse | /home/citizen/build/musicindex-live-publisher/scripts/hls_id3_dump.py | The station test reads the segment tags with it. |
| Slot text check | reuse | /home/citizen/build/musicindex-live-publisher/scripts/check-slot-text.sh | The main agent runs it before the station install. |

## Files To Inspect

- `liquidsoap/musicindex-state.liq`
- `docs/archive/adr/0047-the-hls-picture-comes-from-the-encoder-host.md`
- `docs/adr/0038-the-hls-stream-marks-each-segment.md` §The Segment Frame

## Files Likely To Change

- `liquidsoap/musicindex-state.liq`

## Do Not Touch

- Each other file. The main agent changes the ADRs, the runbooks, the station log, `AGENTS.md` and `docs/README.md`.

## Acceptance Criteria

Mechanical, by the delegate:

1. `grep -c '"apic"' liquidsoap/musicindex-state.liq` shows the three settings of §The Rule item 1.
2. `scripts/check-slot-boundaries.sh` would read the same function: `sed -n '/^# BEGIN musicindex_boundaries$/,/^# END
   musicindex_boundaries$/p'` gives the same text before and after the change.
3. `cargo test --workspace` passes. The slot text has no Rust test, but `tests/slot_text_check.rs` reads the reference
   file.

Mechanical, by the main agent on the test station (ADR 0047 §Before Acceptance):

4. `liquidsoap --check` with the station version passes for the full configuration with the new slot text.
5. `scripts/hls_id3_dump.py` on the station HLS playlist: after a song change, one segment has one `APIC` frame and
   the `TXXX` segment frame. The subsequent segments of the song have `TIT2` and no `APIC`.
6. `seq` in `state.json` changes one time for each song.

## Visual Criteria

These need a person. The delegate reports them as open.

1. AVPlayer or a podcast app shows the picture (ADR 0047 §Before Acceptance items 4 and 5).

## Rules For The Delegate

- Write each code comment in Simplified Technical English. Read `/home/citizen/.agents/skills/asd-ste100/SKILL.md`.
- Do not commit. Leave the change in the working tree, and report the changed lines and the check results.
- Do not make an architecture decision. If a rule of this task does not fit Liquidsoap 2.4.6, stop and report.
- Do not connect to the test station.

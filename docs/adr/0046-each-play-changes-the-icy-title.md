# ADR 0046: Each Play Changes The ICY Title

- Status: Implemented on 2026-11-29. Accepted on 2026-11-29 by the operator.
- Date: 2026-11-29
- Bar: crosses repositories, and an agent can make the opposite choice by mistake. Rainbrook joins the ICY title to the
  display state by equal text, and an agent can remove a character that it cannot see.
- Changes: ADR 0009 §The Song Line. The Mixxx producer adds a play marker (§The Play Marker).
- Changes: these parts of ADR 0009 stop. The Mixxx path has no tagger (§No Tagger On The Mixxx Path).
  - §The Join Point, §Where The Tagger Runs and §The Value Identity item 4.
  - The tagger items of §Invariants and §Before Acceptance item 3.
  - The tagger tests of §Verification After Implementation.
- Revised: 2026-11-29, after the first Rainbrook check. The previous line is the line of the previous play, not the
  last line written. In the connector mode, a stop writes the empty line of `null` between two plays. With the first
  text, each play after a stop got the marker, and two plays of one song had equal lines again (relay seq 1021 and
  1022 of the event `DFnUwDM1mzcljaF4pI9Q6w`). The decision and the invariants did not change.
- Implemented: 2026-11-29. The VPS agent check and the visual check passed (`docs/runbooks/mixxx-vps-log.md`,
  checks of 22:29 to 23:11 UTC). Rainbrook on HLS changed approximately 3 s after the audio at each play. The
  Rainbrook HLS player was approximately 34 s behind the relay. The case of §Consequences with two plays between one
  play occurred in the test with the same file, so the screen showed no difference.
- Operator choice, 2026-11-29: the operator selected "an invisible marker on each play" from three options. The other
  two options are in §Alternatives Considered.

## Context

Terms:

- A **play** is one Mixxx history row of the producer (`hist_id`). The producer gives it the `play_id` of ADR 0039.
- The **ICY title** is the `StreamTitle` that `butt` sends from the first line of the song file `now-playing.txt`.
- A **boundary** is a position in the audio where the ICY title changes. Liquidsoap starts a new HLS segment there.

The Mixxx path is `Mixxx ─▶ butt ─▶ Icecast ─▶ Liquidsoap ─▶ HLS` on the VPS `bastone.heycitizen.xyz` (ADR 0009
§Context). Only `butt` puts data into the audio, and only the ICY title gets a position in the audio. The display state
and the value block go to the relay apart from the audio.

Rainbrook selects the newest display state that has a `songLine` equal to the stream title (Rainbrook ADR 0011 and ADR
0025, as ADR 0038 §Context restates them). This gives the correct position when each play has a different title.

When two plays in sequence have the same title, the stream has no boundary between them. Examples are one song two
times, or two versions with the same artist and title from different feeds. The display state of the second play
matches the title that plays at that time. Rainbrook thus shows it when it arrives, one listener delay before the listener hears it. ADR 0038
found the same fault for chapters, which also give no title change. `play_id` names a play, but it does not give a
position in the audio.

ADR 0009 planned a tagger on the VPS. The tagger releases one display state at each ICY title change. It thus has the
same fault when the title does not change.

### Checks On The Mixxx Stream, 2026-11-29

The publisher session made these checks on the live stream of the event `DFnUwDM1mzcljaF4pI9Q6w`. The VPS did not
change.

1. **The ICY title is in each HLS segment.** At 02:51 UTC each segment of `https://bastone.heycitizen.xyz/hls/aac.m3u8`
   started with an ID3v2.4 tag. `TIT2` held the ICY title, and the Icecast title was the same.
2. **The sequence of the relay and the stream.** A probe read the relay `/display`, the Icecast title and the newest HLS
   `TIT2` each 1.6 seconds, from 02:54 to 03:06 UTC.
   - At three track changes, the relay had the new `songLine` first. Icecast had the new title 0.2 to 1.8 seconds
     after the relay.
   - The first HLS segment with the new title was in the playlist 3.6 to 5.2 seconds after the relay. Segments are
     4 seconds, so the title reached Liquidsoap 0 to 1.2 seconds after the relay.
   - The `songLine` and `TIT2` were equal byte for byte.
3. **The marker goes through the stream.** At 03:34 UTC the operator added U+2060 WORD JOINER (UTF-8 `e2 81 a0`) to
   the end of the song file line.
   - `butt` logged a second "Updated songname" with the same visible text.
   - The HLS `TIT2` of segment 184735 and later ended with `e2 81 a0`. Segment 184735 started at the change.
   - At 03:42:37 UTC the ICY data of `https://bastone.heycitizen.xyz/stream` held
     `StreamTitle='Robert Plant - Skip's Song\xe2\x81\xa0';`.
   - Clementine gave a title change notification, and the visible title did not change.
   - The Icecast status page showed `â` and two invisible characters, because it reads the title as Latin-1. The
     bytes in the stream did not change.
   - VLC 3 over HTTPS showed no ICY title at all, also with no marker. It gave no result for the marker.

The relay accepts each `songLine` of 1 to 1,024 characters (`musicindex-live-relay` `is_text_of_length`). The publisher
copies `song_line` without a change.

## Decision

### The Play Marker

The play marker is the character U+2060 WORD JOINER.

- The Mixxx producer makes the song line of a play with `render_now_playing_line`, as at this time. Then it adds the
  play marker to the end of the line, or it does not add it.
- At each new play, the producer changes the marker state. When the line of the previous play has the marker, the
  new line has no marker. When the line of the previous play has no marker, the new line has the marker.
- The previous line is the song line of the previous play. At startup, the producer reads the first line of the song
  file. A file that is missing or empty counts as a line with no marker.
- The `null` display state gives an empty line (ADR 0008 §The Song File For `butt`). It does not change the previous
  line. Thus a stop between two plays does not make their lines equal.
- The marker is the last character of the line. No other text comes after it.

Thus two plays in sequence never have the same ICY title. Each play gives a boundary in the ICY stream and in the HLS
stream.

### The Same Line In The Display State

- The producer writes the same line, with its marker state, as the first line of the song file and as `song_line` in
  `display.json`. The two are equal byte for byte (ADR 0039 §The Producer).
- The producer makes the line one time for each play, and both outputs use that value.
- No component removes, trims or normalizes the marker. The publisher, the relay and the show log keep `songLine`
  without a change.

### No Tagger On The Mixxx Path

- The Mixxx path has no tagger and no `musicindex.hls/1` frame. The ICY title in `TIT2`, the display state of the
  relay and the Rainbrook text rule give the position of each play.
- No new repository is made for a tagger.
- The picture of a Mixxx song in the HLS stream has no source (ADR 0036 §The VPS Stack). Rainbrook gets the picture
  from the display state of the relay.

### What Stays

- The visible text of the song line (ADR 0009 §The Song Line).
- The station producer and its frame `musicindex.hls/2` (ADR 0038, ADR 0041, ADR 0045). This record applies only to
  the Mixxx producer.
- The live value payload and its pairing with the display state (ADR 0010, ADR 0039).

## Invariants

These rules apply while this decision is current.

- Two plays in sequence of one Mixxx producer never write the same song line.
- The song file line and `display.json` `song_line` of a play are equal byte for byte.
- No component removes or normalizes U+2060 in the song line or in `songLine`.

## Alternatives Considered

### An Invisible Marker Only When The Text Repeats

Rejected. Normal titles would not change, but the producer would need a second rule to find a repeat. Each play
changes the state under the selected rule, so the producer needs no comparison.

### A Visible Marker Only When The Text Repeats

Rejected. A suffix such as `(2)` is plain ASCII and goes through each stage. But each listener sees it, and it is not
data of the track.

### Two Different Invisible Characters

Rejected. A second character, for example U+200B, would give a marker on each title. Only U+2060 went through the
check of §Context item 3. The Rainbrook trim also removes U+200B (§Before Acceptance item 1).

### The Tagger Of ADR 0009

Rejected for the Mixxx path. The tagger releases a state only at a title change, so it does not fix a repeated title.
It is a new process with a relay subscription and a new repository. Check 1 of §Context shows that the ICY title
already gives a position in each HLS segment.

### A Join In `radio.liq` With The Relay On The Same Host

Deferred. The relay runs on the VPS, so `radio.liq` can read the newest display state at each title change and write
a frame. Check 2 of §Context shows that the title can reach Liquidsoap less than 1.2 seconds after the relay. Thus the
join must wait for a state with an equal `songLine`. Use it when a player with no Rainbrook rule needs the play
identity in the audio.

### Liquidsoap In Place Of `butt`

Deferred, as in ADR 0009 §A Local Encoder With Rich Metadata. It can send `play_id` in the audio. It needs new software
on the broadcast computer.

## Consequences

Positive:

- Each play has a boundary in the audio, also when the visible text repeats.
- The Mixxx path needs no new process, no new repository and no change on the VPS.
- The change is in one function of the producer.

Negative and risks:

- A player that reads the ICY title as Latin-1 can show `â` at the end of half of the titles. Clementine did not.
- Two plays with one play between them can have the same title. When the middle play is shorter than the listener
  delay, the third state can show early. This needs the same visible text two plays apart and a very short track.
- A player with no Rainbrook rule gets only the text. No frame gives it the play identity.
- The prefix rule of Rainbrook ADR 0011 (`IcySync.swift:212-218`) can select the state of the play before when the
  title of the new play arrives before its display state. Rainbrook then shows the state that already shows, until the
  new state arrives. The Rainbrook boost trigger compares the full text, so it sees the title change
  (`BoostTrigger.swift:54`). This needs no change.
- On iOS, no code sets how AVFoundation decodes the ICY `StreamTitle` bytes. If it decodes them as Latin-1, the marker
  becomes `â`, U+0081 and U+00A0, and the match fails. Each title with a character that is not ASCII would then also
  fail, so that is a separate Rainbrook defect. This is an inference, and no device check has occurred. The HLS `TIT2`
  path uses the ID3 encoding byte, so this risk does not apply to it.
- An agent or a tool that trims text can remove the marker. §Invariants and the tests guard the producer. The other
  components have no test for it.

## Before Acceptance

1. **The Rainbrook match.** Done 2026-11-29. The Rainbrook session answered yes, with no Rainbrook change.
   - The comparison is `Rainbrook/Core/IcySync.swift:210` (Rainbrook HEAD `9b81c16`). Its `normalize`
     (`IcySync.swift:231-238`) trims `.whitespacesAndNewlines`, makes one space of each run of white space, applies NFC
     and lowercases. U+2060 has the general category Cf, and none of these steps removes or changes it.
   - The HLS input (`IcyTitle.swift:91-97`), the ICY input (`IcyMetadataReader.swift:61-65`) and the `songLine` input
     (`TrackDisplay.swift:246-247`) keep U+2060.
   - The Rainbrook session ran `normalize` on Linux. `"Artist - Song\u{2060}"` kept U+2060 and was not equal to
     `"Artist - Song"`.
   - In a Linux Foundation test of 2026-11-28, the trim removed U+00A0, U+200B and U+3000. It kept U+2060 and
     U+FEFF. No test on Apple Foundation or on a device has occurred.

## Verification After Implementation

Mechanical. Each item is a test in `mixxx-now-playing`:

- Two plays in sequence with the same artist and title give two different song lines. One line ends with U+2060.
- The song file line and `display.json` `song_line` of a play are equal byte for byte, with and without the marker.
- The producer reads the marker state of the song file at startup. The first play has the opposite state.
- The `null` state gives an empty line with no marker.
- A stop between two plays with the same text does not make their lines equal.

Agent check on the VPS, in `docs/runbooks/mixxx-vps-log.md`:

- During one play with the marker and the next play with no marker, a new HLS segment starts at each change, and
  `TIT2` agrees with the relay `songLine`.

Visual. A person must examine this item in Rainbrook on HLS. Report it as open until a person completes the check:

- The operator plays one song two times in sequence. Rainbrook changes to the second play when the listener hears it,
  not one listener delay earlier.

## What This Record Changes On Acceptance

These changes go in the commit that accepts this record:

- ADR 0009 gets a "Changed by" line for this record. This is its third line, so the next change of ADR 0009 writes
  one current decision for the area.
- `docs/plans/hls-track-metadata.md` moves to the archive. Its tagger packets have no current decision.
- `docs/runbooks/mixxx-vps-log.md` item V4 gets the status "Withdrawn".
- `docs/architecture/broadcast-chain-boundaries.md`, `docs/README.md` and `AGENTS.md` lose the tagger and the new
  repository.

## References

- `docs/adr/0009-hls-track-metadata.md`
- `docs/adr/0036-the-hls-stream-carries-the-picture-one-time-for-each-song.md`
- `docs/adr/0038-the-hls-stream-marks-each-segment.md`
- `docs/adr/0039-the-display-state-pairs-with-its-value-block.md`
- `mixxx-now-playing/src/render.rs` `render_now_playing_line`
- `mixxx-now-playing/src/main.rs` `apply_display_change` and `apply_display_output`
- `rainbrook`: `docs/adr/0011-icy-sync-of-the-relay-display.md`, `docs/adr/0025-the-icy-text-of-an-hls-stream.md`

# ADR 0048: The HLS Stream Carries No Picture

- Status: Accepted on 2026-12-02 by the operator.
- Date: 2026-12-02
- Bar: crosses repositories, and an agent can make the opposite choice by mistake. ADR 0036 and ADR 0047 put the
  picture into the HLS stream, and the operator asked for it as a fallback on 2026-11-25.
- Supersedes: ADR 0047 (`docs/archive/adr/0047-the-hls-picture-comes-from-the-encoder-host.md`). This record restates
  each live rule of ADR 0047. ADR 0047 superseded ADR 0036.
- Changes: ADR 0009 §Invariants. The item "No image data goes into an ID3 frame" applies again to each HLS frame.
- Uses: ADR 0034 for the picture of each track, which the apps get from the relay, without a change.
- Uses: ADR 0041 §The Slot Text Writes The Picture File, without a change. The producer continues to read that file.
- Operator choice, 2026-12-02: remove the picture frame from the station HLS stream (ADR 0047 §Before Acceptance
  item 5).

## Context

Terms:

- **HLS** is HTTP Live Streaming, an established Apple protocol. The audio comes in segments of approximately
  4 seconds.
- **`APIC`** is the established ID3v2 frame for an attached picture.

ADR 0047 put one `APIC` frame with the picture of the file into the first HLS segment of each song on the test
station. The station tests are in the test station log:

1. Step 72 and step 73: the frame is correct. One segment of each song has it, in ID3v2.3, with the bytes of the
   picture of the file. A picture of more than 512 KiB gets no frame. The MP3 mount gets no picture data.
2. Step 74: Podcast Guru plays the HLS stream from the live item of the test feed. It does not show the picture of the
   frame. With "Red" (a frame of 42 KB) the player continued, and the art did not change.
3. Step 74: with "Voluntary" (a frame of 413 KB) Podcast Guru stopped two times at the song change. After each stop
   the art came from the relay. The cause is an inference from two samples: the large segment stops the player.

No app that the operator tested shows the picture of the frame. Rainbrook reads the title, the artist and the
`playId` of the HLS frames, and not the picture (`IcyMetadataReader.swift`). The apps get the picture from the relay
(ADR 0034).

## Decision

### No Picture Frame

- No HLS stream of this chain carries image data in an ID3 frame. This includes `APIC`, and a picture in a `TXXX` or
  `PRIV` frame.
- The station slot text does not change the Liquidsoap settings for `apic`. `apic` stays in
  `settings.encoder.metadata.cover`. With the default settings, the HLS export removes each cover key.
- The station slot text continues to read the picture of each track and writes the picture file of ADR 0041. Only the HLS
  frame goes.
- The Mixxx path has no picture source on the encoder host (ADR 0046). It also writes no picture frame.

### The Picture Of A Track

- The apps and Rainbrook get the picture of each track from the relay: the payload `image` and the display state
  (ADR 0034 and ADR 0008).

### A New Picture Path

- A new decision record must supersede this record before a picture goes into an HLS stream again.
- That record names an app that shows the picture of the frame. It also gives the result of a test with Podcast Guru,
  so that the player does not stop.

## Invariants

These rules apply while this decision is current.

- No segment of an HLS stream of this chain has an `APIC` frame.
- The station slot text does not add `apic` to a Liquidsoap setting, and does not remove it.

## Verification After Implementation

Mechanical, by the main agent on the test station:

- `grep -c '^settings\..*apic' liquidsoap/musicindex-state.liq` gives 0. The picture read of ADR 0041 compares a
  metadata key with `"apic"`. That line stays.
- `scripts/hls_id3_dump.py` shows no `APIC` frame in the segments of a song with a picture. Station log step 74 has
  the result. No test runner in this repository reads the station segments, so this check stays manual.

Manual, with a person:

- Podcast Guru continues to play at the change to a song with a picture (station log step 74).

## Alternatives Considered

### A Lower Size Limit

Rejected by the operator on 2026-12-02. A limit of 64 KiB could prevent the stop, but no app uses the frame, and
most song pictures are larger than 64 KiB.

### Keep The Frame With The Limit Of 512 KiB

Rejected by the operator on 2026-12-02. The Podcast Guru player stops at each song with a large picture.

## Consequences

- No player stops because of a large segment at a song change.
- ADR 0047 §Before Acceptance item 4 (AVPlayer) does not run. ADR 0047 Open Question 1 (the size limit) has no
  subject.
- HLS picture task 001 is superseded. Its code is removed from the slot text.
- `scripts/hls_id3_dump.py` keeps its `APIC` branch. A check of this record uses it to find a frame.
- A player that only reads the HLS stream gets no picture.

## References

- `docs/adr/0009-hls-track-metadata.md`
- `docs/adr/0034-the-payload-image-falls-back-to-the-relay-copy-of-the-picture.md`
- `docs/adr/0041-the-station-producer.md`
- `docs/archive/adr/0047-the-hls-picture-comes-from-the-encoder-host.md`
- `docs/runbooks/test-station-log.md` steps 72 to 74
- `liquidsoap/musicindex-state.liq`

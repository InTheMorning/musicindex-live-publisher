# ADR 0047: The HLS Picture Comes From The Encoder Host

> Archived: superseded by [ADR 0048](../../adr/0048-the-hls-stream-carries-no-picture.md) on 2026-12-02. The HLS stream carries no picture. ADR 0048 restates each live rule of this record.
> Read this record for research only.

- Status: Superseded by ADR 0048 on 2026-12-02. Accepted on 2026-12-01 by the operator.
- Date: 2026-12-01
- Bar: crosses repositories, and an agent can make the opposite choice by mistake. ADR 0036 gave the picture to the
  Mixxx VPS stack of `musicindex-stream-test`, and ADR 0009 forbids image data in an ID3 frame.
- Supersedes: ADR 0036 (`docs/archive/adr/0036-the-hls-stream-carries-the-picture-one-time-for-each-song.md`). This
  record restates each live rule of ADR 0036. It removes ADR 0036 §The VPS Stack and Open Question 2. It moves the
  first test from the VPS stack to the test station.
- Changes: ADR 0009 §Invariants, the item "No image data goes into an ID3 frame", as ADR 0036 did. An
  `APIC` frame with the picture of the song can go into the first HLS segment of each song. §One Host limits this.
- Uses: ADR 0041 §The Slot Text Writes The Picture File for the picture that the slot text selects, without a change.
- Uses: ADR 0046 for the Mixxx path with no tagger, without a change.
- Operator choice, 2026-11-25 (ADR 0036): "If possible, embed the art into the HLS stream as a fallback."
- Operator choice, 2026-11-25 (ADR 0036): one `APIC` frame for each song, only in the first segment of the song.
- Operator choice, 2026-12-01: the HLS stream carries the picture only when the producer and the HLS encoder run on one
  host. The Mixxx VPS gets no `APIC` frame. This replaces the choice of 2026-11-25 that the VPS stack also carries the
  picture.
- Operator choice, 2026-12-01: the first test runs on the test station, not on the VPS stack. This replaces the choice
  of 2026-11-25 to test first on the VPS stack.

## Context

Terms:

- **HLS** is HTTP Live Streaming, an established Apple protocol. The audio comes in segments of 4 seconds on the two
  streams.
- **`APIC`** is the established ID3v2 frame for an attached picture. Its body is the text encoding byte, the MIME type
  and a NUL, the picture type, the description and a NUL, then the image bytes.
- A **cover key** is a metadata key in the Liquidsoap list `settings.encoder.metadata.cover`. This is a Liquidsoap
  term.
- The **encoder host** is the computer that runs the Liquidsoap instance that writes the HLS segments. This is a
  project term.

Podcast apps get the art of a live track from the payload `image` (ADR 0034). A player that reads the ID3 frames of the
HLS stream gets the art at the time that the listener hears the song. The operator asked for the picture in the
stream as a fallback.

The picture must be on the encoder host, because the Liquidsoap instance of that host writes the frame:

- On the AzuraCast station, the slot text runs in the Liquidsoap instance that writes the HLS output. It reads the
  picture of the media file on the same host (ADR 0041 §The Slot Text Writes The Picture File).
- On the Mixxx path, the producer runs on the computer of the DJ. The VPS stack reads only the Icecast audio of `butt`,
  with no picture. ADR 0036 planned a tagger that gets the picture from the relay display state. ADR 0046 removed that
  tagger, so the VPS stack has no source for the picture.

These facts come from the Liquidsoap source at tag `v2.4.6`, the version of the station, in `musicindex-research`
(`sources/broadcast-audio/streaming/liquidsoap`). The tag `v2.5.0` has the same code at different lines.

1. The HLS output writes one ID3 tag at the start of each segment. The tag holds only the latest metadata
   (`src/core/base/outputs/hls_output.ml`, lines 776-787).
2. With `replay_id3`, which is true by default, each subsequent segment repeats that metadata (line 782).
3. A new metadata ends the current segment at the next frame, so its tag starts a new segment (lines 1069-1074).
   A second metadata before that cut replaces the first one, and the first one is never written (lines 1142-1147).
4. `output.file.hls` exports metadata with `export_cover_metadata:false` (line 619). The export removes each key whose
   name in lower case is a cover key (`src/core/base/stream/metadata_base.ml`, lines 51-62). The default cover keys
   are `pic`, `apic`, `metadata_block_picture` and `cover` (`src/core/base/encoder/encoder_formats.ml`, line 33).
   With the default settings, a picture thus never gets to an HLS segment.
5. The export compares the key in lower case, but it keeps the key as it is. The ID3 writer makes a frame only for
   two types of key: a frame name in upper case, or a known lower-case name such as `title`. A key `APIC` gives an
   `APIC` frame. A key `apic` gives no frame (`Utils.id3v2_of_metadata`).
6. The writer writes `APIC` as a text frame: the encoding byte 3 (UTF-8), then the value without a change. The value
   must thus hold the remaining part of the `APIC` body.
7. AzuraCast writes the station HLS with `output.file.hls` and `%ffmpeg(format="mpegts")`, with no `id3_version`. The
   default is ID3v2.3, which does not give a meaning to the encoding byte 3.
8. The reference slot text already adds `txxx` to `settings.encoder.metadata.export` for the frame of ADR 0009.
9. At each save, AzuraCast runs `liquidsoap --check` on the full configuration, but it keeps a text that fails
   (test station log, step 67).

Inference, not tested: no source examined shows that AVPlayer, or a podcast app, shows an `APIC` picture of a live HLS
stream.

## Decision

### One Host

- The HLS stream carries the picture only when the source of the picture and the HLS encoder are on one host.
- Today only the AzuraCast station meets this rule. The slot text writes the frame.
- The Mixxx VPS stack writes no `APIC` frame. No component sends picture bytes to an encoder on a different host.
  Rainbrook and the podcast apps get the picture of a Mixxx song from the relay (ADR 0034 and ADR 0046).
- A future setup that runs Mixxx and its HLS encoder on one computer can use the rules of this record. A record for
  that setup names its picture source.

### The Picture Frame

- The frame is `APIC`, from the metadata key `APIC` in upper case.
- The value of the key starts with the MIME type (`image/jpeg` or `image/png`) and a NUL. Then it has the picture
  type 3 (front cover) as one byte, an empty description and a NUL. The image bytes follow without a change. The
  writer adds the encoding byte.
- The frame goes only into the first segment of the song. Each subsequent segment of the song has the text frames and no
  `APIC`.
- A picture of more than 512 KiB (524,288 bytes) gives no frame. The slot text cannot make an image smaller.

### One Time For Each Song

The writer of the picture sends two metadata changes for each song:

1. At the start of the song: the metadata of the song with the key `APIC`.
2. A minimum of 1 second after it: the same metadata with no `APIC`.

- With `replay_id3`, each subsequent segment then repeats the second metadata, with no picture.
- The interval of 1 second makes sure that the first metadata cut a segment before the second one comes (§Context
  fact 3). Each song thus has one short segment of approximately 1 second.
- The two changes have the same `title` and `artist`, so the ICY title does not change.

### The Liquidsoap Settings

The script that makes the HLS output sets these values before each output:

- `settings.encoder.metadata.cover` without `apic`. The other cover keys stay.
- `settings.request.metadata_decoders.recode.exclude` with `apic`, so the recode does not change a picture of a file.
- `settings.encoder.metadata.export` with `apic`. It is in the default list. A script that sets its own list must add
  it.

These settings apply to each output of the Liquidsoap instance.

### The Station

The slot text makes the two metadata changes of §One Time For Each Song from the picture that it already selects
(ADR 0041 §The Slot Text Writes The Picture File).

- It inserts the metadata after its own `on_track` and `on_metadata` handlers. The handlers thus do not see the two
  changes, and `seq` does not change.
- Revised: 2026-12-01. The slot text reads the picture in its writer thread, a maximum of approximately 1 second after
  the start of the song. The first change thus comes when the picture is available, not at the segment frame of the
  start. The frame goes into the first segment after that change. Each segment before it has no `APIC`.
- Each change also holds the current segment frame of ADR 0038. A new segment frame before the second change removes
  the picture, and the second change does not occur.
- The slot text adds `apic` to `settings.encoder.metadata.export`, so an old list of a different slot cannot remove it.
- The picture is the picture of the file. A chapter of an episode file does not get a new picture in the stream,
  because the chapter image is a URL (ADR 0041 §The Artwork Of A Segment).
- A jingle gets no frame, because it keeps the metadata of the last song.

## Invariants

These rules apply while this decision is current.

- An `APIC` frame is only in the first segment of a song.
- No segment has more than one `APIC` frame.
- The two metadata changes never change the ICY title or `seq`.
- An encoder writes an `APIC` frame only from a picture on its own host.

## Before Acceptance

Each item runs on the HeyCitizen test station. Before each change of the slot text, run `check-slot-text.sh`
(`docs/runbooks/liquidsoap-now-playing-azuracast.md` §Check A New Slot Text Before The Restart). Record each step in
the station log.

1. **The station test.** Install the slot text with the settings. Read the ID3 tag of the segments with
   `scripts/hls_id3_dump.py`. The first segment after a song change must have one `APIC` frame with the bytes of the
   picture of the file. The subsequent segments must have `TIT2` and no `APIC`.
2. **The station export list.** The Pre-Playlists slot of the test station sets `settings.encoder.metadata.export` to
   an old list (station log). Remove that setting, or add `apic` to it. Do this before item 1.
3. **The ID3v2.3 frame.** Read one `APIC` frame of the station HLS stream with ffprobe. It must give the picture, with
   the encoding byte 3 in ID3v2.3.
4. **AVPlayer.** On an iPhone, play the station HLS stream in an app that logs `AVPlayerItem` timed metadata. The log
   must show the picture data at the song change. A person does this check.
5. **A podcast app.** Play the station HLS stream in each app that the operator tests, and record which app shows the
   picture. If no app shows it, the operator decides if the frame stays.
6. **The other outputs.** With the station settings, the MP3 mount keeps the same ICY title, and its bitrate does not
   increase at a song change. The AzuraCast "now playing" data has no picture key.
7. **The station handlers.** Play two songs. `seq` in `state.json` changes one time for each song. It changes two
   times when the metadata comes after the track mark (ADR 0041 §The State File Contract). The two inserted changes
   do not change it.

## Verification After Implementation

Mechanical:

- The slot text has no test runner in this repository. The reference slot text passes `liquidsoap --check` with the
  station version, in the station log.

Manual, with a person:

- Items 1, 3, 4, 6 and 7 of §Before Acceptance, again after each change of the slot text.

## Open Questions

1. **The size limit.** 512 KiB is the proposed value. A segment of 4 seconds at 128 kbit/s is approximately 64 KiB, so
   the first segment of a song can be 9 times larger. A slow phone can stop to load it.

## Alternatives Considered

### The Picture On The Mixxx VPS From The Relay

Rejected by the operator on 2026-12-01. A component on the VPS must get the picture from the relay display state.
That is the part of the tagger that ADR 0046 removed. The apps already get the picture from the relay.

### The First Test On The VPS Stack With A Fixed Picture

Rejected by the operator on 2026-12-01. The VPS must move from Liquidsoap 2.4.1 to 2.4.6 only to test a path that
carries no picture. The station test also examines the station items: the ID3v2.3 frame and the export list.

### The Picture In Each Segment

Rejected by the operator on 2026-11-25 (ADR 0036). With `replay_id3`, a picture of 100 KiB adds 100 KiB to each
segment of 4 seconds.

### A URL In The Frame

Not selected (ADR 0036). An `APIC` frame with the MIME type `-->` holds a URL, but the same cover rule removes it. A
`WXXX` frame holds a URL, but no player shows it as art (inference).

### `replay_id3 = false`

Not possible on the station. AzuraCast writes the HLS output, and the slot text cannot change its parameters. A
listener that starts in the middle of a song would also get no title until the next song.

## Consequences

- A player that reads `APIC` can show the art of the song on the station stream at the time that the listener hears
  the song.
- The Mixxx HLS stream has no picture. Its listeners get the picture from the relay only.
- Each song on the station adds one short segment and one larger segment to the stream.
- The settings apply to each output of the station instance. §Before Acceptance item 6 examines the effect.
- The pending VPS changes V1 to V3 of `docs/runbooks/mixxx-vps-log.md` are withdrawn.

## References

- `docs/adr/0009-hls-track-metadata.md`
- `docs/adr/0041-the-station-producer.md`
- `docs/adr/0046-each-play-changes-the-icy-title.md`
- `docs/archive/adr/0036-the-hls-stream-carries-the-picture-one-time-for-each-song.md`
- `liquidsoap/musicindex-state.liq`
- `musicindex-research`: `sources/broadcast-audio/streaming/liquidsoap` (tag `v2.4.6`) and
  `sources/broadcast-audio/streaming/azuracast` (`backend/src/Radio/Backend/Liquidsoap/ConfigWriter.php`)

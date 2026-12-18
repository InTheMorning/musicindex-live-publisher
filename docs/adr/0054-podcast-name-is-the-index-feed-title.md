# ADR 0054: The `podcastName` Of A Track Is The Index Feed Title

- Status: Accepted on 2026-12-17 by the operator.
- Date: 2026-12-17
- Changes: ADR 0010 §The Payload For A V4V Track, the row `podcastName`.
- Uses: ADR 0055 R-DROP-7. `feed_title` is an optional field of version 3.
- Bar: crosses repositories. Rainbrook and the Android app keep
  `podcastName` in the boost record. An agent can also send the ID3 album
  again by mistake, because the drop file has both values.
- Class: situational. It describes one source of one payload field.
- Operator choice, 2026-12-17: `feed_title` is an optional field of drop
  file version 3. It does not start version 4.
- Source: the brief
  `~/build/musicindex-research/research_notes/podcast-apps/boost-record-song-and-show-brief.md`
  §Work For Each Session item 4, research commit `2191381`. The operator
  approved the brief on 2026-12-17.

## Context

ADR 0010 puts the album of the drop file into the payload as `line[0]` and as
`podcastName`. The producers read the album from the ID3 tag or from the
station state. This album is not always the album of the song.

On the test station, the drop file of the chapter song "Sentenced" had the
`album` "Homegrown Hits - Episode 158". ADR 0041 §The Album Of A Segment
gives the episode title to a chapter song. The index `feed_title` of the
song is "Cast a Shadow". A listener app keeps `podcastName` in the boost
record. Thus the boost record named the episode, not the album of the song.

Each producer asks the index for each track with a feed GUID and a
track GUID. The answer of `/v1/feeds/{guid}/tracks/{track_guid}` has
`feed_title`. The producers did not read it.

ADR 0002 required a new version string for each schema change. A version 4
producer with a version 3 publisher makes the publisher ignore the file and
send the dead block. The three packages can be updated one at a time
(ADR 0053). Thus an optional field in version 3 is safer than version 4.
ADR 0055 replaces ADR 0002 and permits an optional field (R-DROP-7).

## Decision

### R-FEED-TITLE-1: The Producers Write The Index Feed Title

- The shared track lookup reads `feed_title` from the index answer. It trims
  the text. An empty title, a missing title or a title that is not a string
  is no title. A bad title never changes the routes.
- The Mixxx producer writes the title of the lookup to the drop file of the
  same play. A new title writes the drop file again while the file is
  present.
- The station producer writes the title of the pair that the drop file names
  in `feed_guid` and `track_guid`. A segment with no lookup, for example an
  episode with no song pair, has no title.
- The drop file has no `feed_title` key when the producer has no title.

### R-FEED-TITLE-2: `podcastName` Is The Feed Title

- The publisher puts the trimmed `feed_title` of the drop file into the
  payload as `podcastName`.
- When the drop file has no `feed_title`, or an empty one, the payload has no
  `podcastName`. The publisher never uses the album in its place.
- `line` does not change. It stays `[album, artist]`, or `[title, artist]`
  with no album (ADR 0010).

## Rejected Alternatives

### Drop File Version 4

Rejected by the operator on 2026-12-17. The publisher must accept two
versions, and a new producer with an earlier publisher sends the dead block.

### The Publisher Asks The Index

Rejected. ADR 0014 makes the producers the only callers of the track lookup.
A second request for each play adds a second failure point.

### The Producers Write The Feed Title In `album`

Rejected. `line` and the display state show the album. A chapter song then
loses the episode title of ADR 0041 §The Album Of A Segment.

## Consequences

- A boost record of a song names the album of the song, not the episode.
- A track without a lookup answer has no `podcastName`. Before this
  decision it had the album.
- An older producer with a new publisher gives no `podcastName`. Each mix of
  versions stays payable.
- Tests: `route_service::tests::a_track_answer_gives_the_feed_title_and_a_bad_title_never_changes_the_routes`,
  `livevalue::tests::livevalue_podcast_name_is_the_feed_title_and_line_keeps_the_album`,
  `livevalue::tests::livevalue_without_feed_title_has_no_podcast_name_also_with_an_album`,
  `dropfile::tests::dropfile_version_3_reads_the_optional_feed_title`, the station test
  `a_chapter_song_writes_the_index_feed_title_and_keeps_the_album` and the
  Mixxx test `json_output_parses_as_live_publisher_dropfile_and_transforms`.

## Verification

Open. The operator deploys. After the deploy on the test station, a chapter
song must give a drop file with its index `feed_title`. The relay output
must have that title as `podcastName` and the episode title in `line[0]`.
Record the step in `docs/runbooks/test-station-log.md`.

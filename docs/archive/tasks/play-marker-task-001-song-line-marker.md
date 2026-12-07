# Play Marker Task 001: The Mixxx Producer Changes The Song Line At Each Play

Status: Implemented - 2026-11-29. ADR 0046 governs this task.

Correction, 2026-11-29: a `Null` state no longer changes the line that the next play compares with. The first
Rainbrook check showed that each play after a stop got the marker (ADR 0046 revision of 2026-11-29). The test
`a_stop_between_two_plays_keeps_their_lines_different_adr_0046` in `mixxx-now-playing/src/main.rs` covers it.

Each criterion is mechanical. ADR 0046 §Verification After Implementation has the VPS check and the visual check,
and this task does not own them.

## Goal

The Mixxx producer adds U+2060 WORD JOINER to the end of the song line of one play and not to the next. The song file
and `display.json` `song_line` of a play hold the same line. Two plays in sequence with the same artist and title thus
write two different song lines.

## Context

- A **play** is one history row that `Coordinator::history_row` receives
  (`mixxx-now-playing/src/connector/link.rs`).
- `render_now_playing_line` (`mixxx-now-playing/src/render.rs`) makes the visible text. Do not change it.
- `Runtime::apply_display_change` (`mixxx-now-playing/src/main.rs`) writes the song file through `OutputFile`. It writes
  only when `Coordinator::take_display_change` gives a change.
- `Runtime::apply_display_output` makes the line again from the display state and writes `display.json`. It also runs
  when only the artwork changed.
- **The defect that this task also corrects.** `take_display_change` compares two `DisplayState` values. A
  `DisplayState::Track` holds only the artist, the title, `v4v` and the album. When a new play has the same text, the
  function gives no change, and the song file does not change. The coordinator must report a new play.
- `Runtime::new` writes an empty song file at startup. `ShutdownCleanup` writes an empty song file at exit. Keep the two
  writes.

## The Rule

### A New Play Is A Display Change

- Give each play an identity in the coordinator. `history_row` makes a new identity at each call. For example, add a
  counter `play: u64` to `DisplayRow`, and the field `play` to `DisplayState::Track`.
- `take_display_change` then gives a change at each new play, also when the text is equal.
- A stop and a resume of the same play give the same identity. The existing tests of the display link keep their
  meaning. Change only their expected values for the new field.

### The Marker

- Put the marker in one named constant, `PLAY_MARKER: char = '\u{2060}'`, with a comment that cites ADR 0046 §The Play
  Marker.
- The runtime keeps the last line that it wrote to the song file, and the line of the current play with its play
  identity.
- At a new play identity, the runtime makes the line one time: the text of `render_now_playing_line`, then the marker
  only when the last written line does not end with the marker.
- When the play identity did not change, for example at a resume after a stop, the runtime uses the stored line again.
- `DisplayState::Null` writes an empty line. It does not change the line that the next play compares with.
- The marker is the last character. No text comes after it. `strip_hyphens` does not change it.

### The Startup State

- ADR 0046 asks the producer to read the first line of the song file at startup. Read it before the empty startup
  write of `Runtime::new`. A missing file, an empty file or a read error counts as a line with no marker.
- The value of that read is the last written line for the first play. The empty startup write does not change it.
  An empty line always comes between the two plays, so this selection does not change the ICY title sequence.

### One Value For Both Outputs

- `apply_display_output` uses the stored line of the current play as `song_line`. It does not call
  `render_now_playing_line` again.
- The song file line and `display.json` `song_line` are equal byte for byte.
- No code trims, normalizes or removes U+2060.

## Base components

| Component | Status | Location | Reason |
| --- | --- | --- | --- |
| Display state and change detection | extend | /home/citizen/build/musicindex-live-publisher/mixxx-now-playing/src/connector/link.rs | The display state gets a play identity. |
| Song line text | reuse | /home/citizen/build/musicindex-live-publisher/mixxx-now-playing/src/render.rs | `render_now_playing_line` gives the visible text with no change. |
| Song file and display writes | extend | /home/citizen/build/musicindex-live-publisher/mixxx-now-playing/src/main.rs | The runtime stores the line of each play and gives it to both outputs. |
| Atomic output file | reuse | /home/citizen/build/musicindex-live-publisher/now-playing-drop/src/sink.rs | `OutputFile` keeps the atomic write and the unchanged-content skip. |

## Files To Inspect

- `docs/adr/0046-each-play-changes-the-icy-title.md`
- `docs/adr/0008-display-path.md`, §The Song File For `butt` and §The Display State
- `mixxx-now-playing/src/connector/link.rs`
- `mixxx-now-playing/src/main.rs`
- `mixxx-now-playing/src/render.rs`
- `now-playing-drop/src/sink.rs`

## Files Likely To Change

- `mixxx-now-playing/src/connector/link.rs`
- `mixxx-now-playing/src/main.rs`

## Do Not Touch

- `render_now_playing_line` and its test
- `now-playing-drop/`, `liquidsoap-now-playing/` and the publisher in `src/`
- Each ADR, `AGENTS.md` and `docs/README.md`

## Acceptance Criteria

Each criterion is mechanical.

1. A test: two plays in sequence with the same artist and title give two different song file lines. Exactly one of
   the two lines ends with U+2060. The text before the marker is equal.
2. A test: for one play with the marker and one play with no marker, the song file line and `display.json`
   `song_line` are equal byte for byte.
3. A test: a song file that holds a line with the marker before startup gives a first play with no marker. A missing
   or empty song file gives a first play with the marker.
4. A test: `DisplayState::Null` writes an empty song file. The next play has the marker.
5. A test: a stop and a resume of one play keep its line. An artwork change of one play keeps its line in
   `display.json`.
6. A test in `link.rs`: `take_display_change` gives a change for a second history row with the same text.
7. A failure message of each test above cites ADR 0046.
8. Each test that passed before passes. Name each changed expected value in the report.
9. `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace`
   pass.

## Rules For The Delegate

- Write each code comment in Simplified Technical English. Read `/home/citizen/.agents/skills/asd-ste100/SKILL.md`.
- Do not commit. Leave the change in the working tree, and report the files that you changed and the check results.
- Do not make an architecture decision. If a rule of this task does not fit the code, stop and report.

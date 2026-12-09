# Audit Fix 011 — A Count Limit For The Chapter List

Status: Done - 2026-12-09. The main session ran the producer tests and read the two new cases. The Liquidsoap check of the slot text is open.

This task corrects finding 9 of the security audit of 2026-12-09. ADR 0050
R-READ-6 holds the rule below, with the line
`- Changes: ADR 0045 §The Segment Rule`. ADR 0045 has the line
`- Changed by: ADR 0050`. The delegate does not change an ADR.

## The Rule

ADR 0050 R-READ-6, text of the main session:

> A `podcast chapters` JSON array with more than 500 entries gives no
> chapter segments. The slot text and the producer apply this limit before
> §The Segment Rule of ADR 0045. They count each entry of the array, also an
> entry that is not timed. The producer writes one error in the log for each
> `seq`, as for a chapter list that is not an array.

The limit is 500 entries. Name it `MAX_CHAPTER_ENTRIES` in the producer.

## Goal

The function `musicindex_boundaries` of the slot text uses `list.exists` in
`keep` and `list.nth` in `gap`. Each is linear, so the function is quadratic
in the number of entries. A file with a chapter tag of many thousand entries
can stop the Liquidsoap process of the station. The producer must apply the
same limit, or the `playId` of the frames and of the drop files becomes
different (ADR 0045 §Invariants).

## Base components

| Component | Status | Location | Reason |
|---|---|---|---|
| Chapter parser of the producer | extend | `liquidsoap-now-playing/src/chapters.rs` | Add the count check to `parse_chapters`. |
| Segment function of the slot text | extend | `liquidsoap/musicindex-state.liq` | Add the count check to `musicindex_boundaries`, between the two marker lines. |
| Shared segment cases | extend | `liquidsoap-now-playing/tests/segment-boundaries.json` | Add the cases at the limit and above it. |

## Files To Read

- `docs/adr/0045-one-segment-rule-for-the-frames-and-the-drop-files.md`,
  §The Segment Rule, §Invariants and §Verification. Use `ls docs/adr/0045-*`
  if the file name is different.
- `liquidsoap-now-playing/src/chapters.rs`: `parse_chapters`,
  `log_bad_chapters` and the test that reads
  `tests/segment-boundaries.json`.
- `liquidsoap/musicindex-state.liq`: the block from
  `# BEGIN musicindex_boundaries` to `# END musicindex_boundaries`.
- `scripts/check-slot-boundaries.sh`, to see how the cases go to Liquidsoap.
- `tests/slot_text_check.rs` and `scripts/check-slot-text.sh`, if they
  examine the slot text.

## Files To Change

- `liquidsoap-now-playing/src/chapters.rs`.
- `liquidsoap/musicindex-state.liq`, only between the two marker lines.
- `liquidsoap-now-playing/tests/segment-boundaries.json`.

## Rules

- In `parse_chapters`, after the JSON array parse, compare the number of
  entries with `MAX_CHAPTER_ENTRIES`. When it is above the limit, call
  `log_bad_chapters` with the text "chapters has more than 500 entries".
  Then give an empty `ChapterList`, the same as for a value that is not an
  array.
- In `musicindex_boundaries`, when `list.length(entries)` is above 500, make
  `entries` the empty list. Then the function gives `(false, [])`, the same as
  for text that is not an array. Put the check before `span`, `keep` and
  `gap` run. Add one comment line that names ADR 0050 R-READ-6.
- Keep the rest of the function, and keep the two marker lines.
- Add two cases to `segment-boundaries.json`:
  - "500 entries: at the limit". 500 timed entries, for example entry `i` has
    `start_ms` `i * 1000` and `end_ms` `i * 1000 + 1000`. `suffix` is true.
    `boundaries` is the list that §The Segment Rule gives.
  - "501 entries: above the limit". The same with 501 entries. `suffix` is
    false and `boundaries` is `[0]`.
  Write the JSON with a script, not by hand. Keep the format of the file.
- Change no other behavior.

## Acceptance Criteria

Mechanical:

1. The producer test that reads `segment-boundaries.json` passes with the
   two new cases.
2. A unit test of `parse_chapters` proves that 501 entries give no spans and
   one log call for one `seq`.
3. The gate of the workspace passes:
   `cargo build --workspace && cargo test --workspace`,
   `cargo clippy --workspace --all-targets -- -D warnings` and
   `cargo fmt --all -- --check`.

Manual, not in this task: the build host has no Liquidsoap. Before a deploy
of this slot text, the operator or the main session runs
`scripts/check-slot-boundaries.sh` in the AzuraCast container of the test
station (ADR 0045 §Verification). Report this check as open.

## Delegate Rules

- Do not commit. Leave the change in the working tree and report it. The
  main session reads the diff, runs the checks and makes the commit.
- Write each comment in Simplified Technical English. The skill is
  `/home/citizen/.agents/skills/asd-ste100/SKILL.md`.
- Change no file outside "Files To Change". If a different file must
  change, stop and report.

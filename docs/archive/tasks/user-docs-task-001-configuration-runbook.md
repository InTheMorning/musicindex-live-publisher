# User Docs Task 001 — Correct The Configuration Runbook

Status: Implemented - 2026-12-11. The main session reviewed the diff and corrected the defects that it found.

The operator asked for a review and an update of the user documentation. An
audit compared `docs/runbooks/musicindex-live-publisher-configuration.md`
with the code. The main session examined the findings. This task corrects
the runbook. It makes no rule. The ADRs own each rule.

## Goal

Each statement of the configuration runbook agrees with the code and the
current ADRs. The runbook gives each configuration key and each command-line
option of the four binaries.

## Base components

| Component | Status | Location | Reason |
|---|---|---|---|
| Configuration runbook | extend | `docs/runbooks/musicindex-live-publisher-configuration.md` | Correct the statements and add the missing sections in place. |

## Files To Read

- `AGENTS.md`.
- `/home/citizen/.agents/skills/asd-ste100/SKILL.md`. Write each new or
  changed sentence directly in Simplified Technical English.
- `src/config.rs`, `src/dropfile.rs`, `src/livevalue.rs`, `src/watcher.rs`,
  `src/main.rs`.
- `mixxx-now-playing/src/cli.rs`, `mixxx-now-playing/src/main.rs`.
- `liquidsoap-now-playing/src/cli.rs`, `now-playing-drop/src/instance.rs`,
  `now-playing-drop/src/route_service.rs`.
- `station-import/src/main.rs`.
- ADR 0039, ADR 0042, ADR 0043, ADR 0050 in `docs/adr/`.

## Files To Change

- `docs/runbooks/musicindex-live-publisher-configuration.md` only.

## Corrections

Examine each item in the code before you change the text. If the code does
not agree with an item, do not change the text for that item. Report it.

1. Section "LNURL And Lightning Address Compatibility", near line 251: see
   `src/dropfile.rs`. A `value_routes` entry of a drop file uses
   `recipient_name`, `route_type`, `address`, `split`, `fee`, `custom_key`
   and `custom_value`. Its `split` is a JSON number. The publisher writes
   `split` as a decimal string in the payload. Correct the field names and
   the type.
2. Near line 170: a track that is not payable has the `play_id` of its drop
   file in `display.json` too (`mixxx-now-playing/src/main.rs`, comment
   "ADR 0039"). Its display state has no `value`, because the dead block has
   no `play_id`. Replace the sentence that says the display `play_id` stays
   `null`.
3. Near line 159: "at most three relay requests" is not correct. A late
   funding answer can change `display.json` for the same play. This causes
   one more display publish (ADR 0043). Say that the first send of a track uses
   a payload, an image upload and a display publish, and that a later change
   of `display.json` gives one more display publish.
4. Section "Drop File Contract", near line 959: the row "Present, with
   routes" means a payable track only when the drop file also has a feed GUID
   and a track GUID (ADR 0024, `src/livevalue.rs`). Correct the row.
5. Near line 993: the example of a track that is not payable is one example.
   A track that is not payable can also have an image, a GUID or routes.
   Say so.
6. Near line 651: the `config show --json` object also has
   `show_log_retention_days` and `show_log` (`src/config.rs`). Add them.
7. Near line 386, the token rule: the publisher refuses a symbolic link, a
   file that is not a regular file, and a token file with any permission bit
   for the group or for other users. The limit of a token file is 4 KiB
   (ADR 0050). Correct the rule.
8. Near lines 455 and 465: `liquidsoap-now-playing` is a current producer,
   not a future producer. Replace "a future non-Mixxx producer" with the
   current fact: each producer gets its own publisher instance, configuration
   and drop directory, for example `liquidsoap-now-playing`.
9. Section "Publisher TOML", the optional target fields near line 87: add
   `icecast_burst_bytes` and `stream_bitrate_kbps` with their validation from
   `src/config.rs`: both positive integers, both or neither, not with
   `stream_delay_secs`, and the maximum calculated delay. Link to section
   "Stream Delay" if it already gives these keys. Do not give the same text
   two times.
10. Section "Producer CLI", near line 684: add `--instance` and
    `--display-dir` of `mixxx-now-playing` with the conflicts that
    `mixxx-now-playing/src/cli.rs` gives.
11. Add a section "Station Producer CLI" after section "Producer CLI" for
    `liquidsoap-now-playing`: `--instance`, `--state-file`,
    `--route-service` and its default. Say that the producer reads
    `target.name` and `target.display_dir` from the publisher configuration
    of the instance (`now-playing-drop/src/instance.rs`). Add a section
    "Station Import CLI" for `station-import`: each option, the default
    format, the default MP3 bit rate and its range
    (`station-import/src/main.rs`). Link to
    `liquidsoap-now-playing-azuracast.md#import-songs-and-episodes` for the
    procedure. Update section "Purpose" so it names all four binaries.
12. Section "Validation rules", near line 374: add the limits of ADR 0050
    that apply to an operator: the drop file and `display.json` are each at
    most 1 MiB, a token file is at most 4 KiB, and the publisher refuses a
    drop file with write permission for the group or for other users
    (`src/watcher.rs`). Give the numbers from the code.
13. The `display.json` field list near line 164: version 3 can also have
    `pub_date` (ADR 0042) and `funding` (ADR 0043). Add the two fields with
    one line each.
14. The setting "Track duplicate distance" has a procedure in section "Mixxx
    History Setup" and again near line 930 in section "Known Limit: A Track
    That Plays Again". Keep the procedure in section "Mixxx History Setup".
    In the other section, keep the explanation and link to the procedure.

## Rules

- Change only the text of the items above. Do not rewrite other sections.
- Keep code, keys, paths, commands and quoted output unchanged.
- Keep each ADR reference that is correct. Do not add a rule that no ADR or
  code gives.
- Do not commit. The main session reads the diff and commits.

## Checks

- Mechanical: `python3 "$HOME/.agents/skills/asd-ste100/scripts/ste_lint.py" --check --no-heuristics docs/runbooks/musicindex-live-publisher-configuration.md`
  gives no finding of rule 6.3 or rule 4 in the changed text. Report the
  count before and after.
- Mechanical: each relative link in the runbook goes to a file that exists.
- Mechanical: `git diff --stat` shows only the runbook.

## Report

Give each item number with "changed" or "not changed, because ...".

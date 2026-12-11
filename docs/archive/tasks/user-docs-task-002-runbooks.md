# User Docs Task 002 — Correct The Deployment, Package And Station Runbooks

Status: Implemented - 2026-12-11. The main session reviewed the diff and corrected the defects that it found.

The operator asked for a review and an update of the user documentation. An
audit compared four runbooks with the code. The main session examined the
findings. This task corrects the runbooks. It makes no rule. The ADRs own
each rule.

## Goal

Each statement of the four runbooks agrees with the code and the current
ADRs.

## Base components

| Component | Status | Location | Reason |
|---|---|---|---|
| Deployment runbook | extend | `docs/runbooks/musicindex-live-publisher-deploy.md` | Correct the statements in place. |
| Arch package runbook | extend | `docs/runbooks/musicindex-live-publisher-arch-package.md` | Correct the removal steps in place. |
| Producer tutorial | extend | `docs/runbooks/musicindex-producer-tutorial.md` | Correct the statements in place. |
| AzuraCast host runbook | extend | `docs/runbooks/liquidsoap-now-playing-azuracast.md` | Correct the statements in place. |

## Files To Read

- `AGENTS.md`.
- `/home/citizen/.agents/skills/asd-ste100/SKILL.md`. Write each new or
  changed sentence directly in Simplified Technical English.
- `src/dropfile.rs`, `src/watcher.rs`, `mixxx-now-playing/src/musicindex.rs`,
  `scripts/setup-mixxx-musicindex.sh`, `packaging/arch/PKGBUILD`,
  `liquidsoap/musicindex-state.liq`, `scripts/check-slot-boundaries.sh`,
  `station-import/src/lib.rs`.
- ADR 0029, ADR 0041, ADR 0045, ADR 0050 in `docs/adr/`.
- `docs/runbooks/test-station-log.md`, steps 66, 71 and 72.

## Files To Change

The four runbooks in the table above. No other file.

## Corrections

Examine each item in the code before you change the text. If the code does
not agree with an item, do not change the text for that item. Report it.

### Deployment Runbook

1. Near lines 138 to 140: a drop file route uses `recipient_name`,
   `route_type`, `address` and `split`, and `split` is a JSON number
   (`src/dropfile.rs`). The publisher writes `split` as a decimal string in
   the payload. A drop file that the publisher cannot use and that replaces a
   valid file gives the dead block (ADR 0029). Correct the text.
2. Near lines 432 to 434: the log message of a target that does not agree is
   `drop file for unknown target; publishing the dead block`
   (`src/watcher.rs`). Correct the quoted message and the description.
3. Near lines 448 to 449: the Mixxx producer keeps the route results in its
   cache (`mixxx-now-playing/src/musicindex.rs`). To get changed splits,
   restart the Mixxx producer, not the publisher. Correct the text.
4. Near lines 40 to 49 and 70 to 79: the manual install of the binaries does
   not install the setup helper. Add a step that installs
   `scripts/setup-mixxx-musicindex.sh` as `setup-mixxx-musicindex`, as
   `packaging/arch/PKGBUILD` does. Say that the helper requires the V4V MIDI
   card, and link to section "MIDI Connector" of the configuration runbook.
5. Near lines 117 to 118: the comment says that `watch_dir` is not set, but
   the next line sets it. Write that the unit gives `--watch-dir` with the
   same path and that this value applies.
6. Near lines 166 and 176: `liquidsoap-now-playing` is a current producer,
   not a future producer. Replace "a future non-Mixxx producer" with the
   current fact, and link to
   `liquidsoap-now-playing-azuracast.md`.

### Arch Package Runbook

7. Section "Remove", near lines 279 to 282: stop the producer first. Then
   make sure that the relay shows the dead block. Then stop the publisher and
   remove the package. Use the relay check of section "Rollback" of the
   deployment runbook. Link to it. Do not copy it.

### Producer Tutorial

8. Line 12: ADR 0041 owns the formats 1 and 2 of `state.json`. The
   reference slot text writes format 2. Correct the sentence.
9. Line 52: the slot text reads the keys `podcast item guid`,
   `podcast feed guid`, `podcast value routes`, `podcast image`,
   `podcast description`, `podcast contributors` and `podcast chapters`
   (`liquidsoap/musicindex-state.liq`). Correct the list of keys.
10. Line 252: replace "publisher ADR 0005" with "publisher ADR 0029 and
    ADR 0033". ADR 0005 is archived.
11. Section "Status", first row: station log step 72 put the slot text with
    the frame `musicindex.hls/2` on the test station. Correct the row from
    the log. Do not change a row that the log does not change.
12. Section "Step 5", near lines 151 to 152: add one step before the save:
    run `scripts/check-slot-boundaries.sh` in the AzuraCast container
    (ADR 0045, ADR 0050 R-READ-6). Link to section "Check A New Slot Text
    Before The Restart" of the AzuraCast host runbook for the commands. Do
    not copy the commands.

### AzuraCast Host Runbook

13. Section "Check A New Slot Text Before The Restart", lines 27 to 50: add
    the run of `scripts/check-slot-boundaries.sh` in the AzuraCast container,
    with the command from the header of that script. Tell the operator to
    record the result in the station log.
14. Near lines 359 to 361: the first sentence says that each file gets the
    image URL of its feed. Correct it to agree with the exceptions of the
    same paragraph and with `station-import/src/lib.rs`: the import writes
    the URL only when an URL is available and the file has no `Podcast Image`
    frame with a value.

## Rules

- Change only the text of the items above. Do not rewrite other sections.
- Keep code, keys, paths, commands and quoted output unchanged.
- Keep each ADR reference that is correct. Do not add a rule that no ADR or
  code gives.
- Do not commit. The main session reads the diff and commits.

## Checks

- Mechanical: run
  `python3 "$HOME/.agents/skills/asd-ste100/scripts/ste_lint.py" --check --no-heuristics FILE`
  on each changed runbook. Report the count before and after.
- Mechanical: each relative link that you add goes to a file and a heading
  that exist.
- Mechanical: `git diff --stat` shows only the four runbooks.

## Report

Give each item number with "changed" or "not changed, because ...".

# Slot Check Task 001: A Script Checks `INSTANCE` And The State Folder Of The Slot Text

Status: Implemented - 2026-12-01.

Operator choice, 2026-12-01: make the check script of journey item 8 (`docs/architecture/user-journeys.md`). It is a
tool for the operator, and it changes no contract, so it has no ADR. ADR 0041 §The State File Contract owns the slot
text and the folder of `state.json`.

Open operator choice, 2026-12-01: the Debian package installs the script as
`/usr/bin/musicindex-check-slot-text`, and the station bundle holds `check-slot-text.sh`. The main agent selected
the name. It follows `setup-mixxx-musicindex`.

## Goal

The operator runs one script on the AzuraCast host before the save of a new slot text. The script finds the two faults
that the AzuraCast save does not find:

- The `musicindex_dir` line has the placeholder `INSTANCE`.
- The folder of `musicindex_dir` is not in the container, or the account `azuracast` cannot write in it.

With each of these faults, Liquidsoap starts, but each write of `state.json` fails, and the station sends no now-playing
data.

## Context

- Station log step 67: at each save, AzuraCast runs `liquidsoap --check` on the full configuration. A parse error or a
  type error gives an error message with the Liquidsoap output. But AzuraCast keeps the incorrect text, and the next
  restart uses it. `--check` gives exit 0 for `INSTANCE` and for a missing folder.
- The runbook `docs/runbooks/liquidsoap-now-playing-azuracast.md` §Check A New Slot Text Before The Restart has six
  manual steps. Step 2 is a `grep` for `INSTANCE`. Steps 3 to 6 parse a copy of the full configuration. The AzuraCast
  save now does the parse, so steps 3 to 6 are not necessary.
- `scripts/check-slot-boundaries.sh` is a POSIX `sh` script with exit codes 0, 1 and 2, and a failure message that
  names the owning ADR. Use the same form.
- `tests/setup_helper.rs` tests a shell script with stub programs on `PATH`. Use the same method with a stub `docker`.

## The Rule

- Add `scripts/check-slot-text.sh`. Usage: `check-slot-text.sh SLOT_TEXT [CONTAINER]`. `CONTAINER` is `azuracast` by
  default.
- The script reads the first line of `SLOT_TEXT` that starts with `musicindex_dir = "` and takes the quoted value.
- Exit 2 with a usage message: no argument, more than two arguments, or `SLOT_TEXT` is not a readable file.
- Exit 1, with a message for each fault that it finds:
  - The file has no `musicindex_dir = "..."` line.
  - The value contains `INSTANCE`.
  - `docker exec CONTAINER test -d DIR` fails.
  - `docker exec -u azuracast CONTAINER test -w DIR` fails.
- When the value contains `INSTANCE`, do not run `docker`.
- Exit 0 and print one line with the folder when each check passes.
- Each failure message names ADR 0041 §The State File Contract and the correction. Example:
  `ADR 0041 §The State File Contract: musicindex_dir has the placeholder INSTANCE. Replace INSTANCE with the instance
  name, for example heycitizens-test-radio.`
- The script does not read, print or copy the generated `liquidsoap.liq`. That file holds the station API key and the
  source passwords.
- Change the runbook §Check A New Slot Text Before The Restart:
  - Step 1: put the new slot text in `/root/slot-new.liq` and replace `INSTANCE`.
  - Step 2: run the script on the host, with its full command. Exit 0 is correct.
  - Step 3: paste the text in the box and click **Save Changes**. If AzuraCast shows an error, the text is saved
    all the same. Put the old slot text back, save again, and do not restart.
  - Step 4: remove `/root/slot-new.liq`.
  - Delete the old steps 3 to 6 and the paragraph about the orchestrator check of 2026-11-24. Keep the paragraph about
    `liquidsoap.liq` secrets only if a remaining step needs it.
  - Cite station log step 67 for the save behavior.
- In `docs/runbooks/musicindex-producer-tutorial.md` §Step 5, add one sentence that links to the runbook section.
- In `docs/architecture/user-journeys.md` item 8, add "Corrected on 2026-12-01:" with one sentence that names the script.

## Base components

| Component | Status | Location | Reason |
| --- | --- | --- | --- |
| Slot text check script | new | scripts/check-slot-text.sh | Searched scripts/check-slot-boundaries.sh (it checks only the boundary function, with Liquidsoap), scripts/setup-mixxx-musicindex.sh (Mixxx host only) and ~/build/musicindex-lib (no shell tools). No script reads `musicindex_dir`. |
| Script form and exit codes | reuse | /home/citizen/build/musicindex-live-publisher/scripts/check-slot-boundaries.sh | The same POSIX `sh` form, exit codes and ADR failure messages. |
| Stub programs on `PATH` in a test | reuse | /home/citizen/build/musicindex-live-publisher/tests/setup_helper.rs | The same method, with a stub `docker`. Copy no helper type. Write only the small helper that the new test needs. |
| Station runbook | extend | /home/citizen/build/musicindex-live-publisher/docs/runbooks/liquidsoap-now-playing-azuracast.md | The check section uses the script. |

## Files To Inspect

- `liquidsoap/musicindex-state.liq`, the `musicindex_dir` line
- `scripts/check-slot-boundaries.sh`
- `tests/setup_helper.rs`, the stub method
- `docs/runbooks/liquidsoap-now-playing-azuracast.md` §Check A New Slot Text Before The Restart
- `docs/runbooks/musicindex-producer-tutorial.md` §Step 5
- `docs/runbooks/test-station-log.md` step 67

## Files Likely To Change

- `scripts/check-slot-text.sh` (new, mode 0755)
- `tests/slot_text_check.rs` (new)
- `docs/runbooks/liquidsoap-now-playing-azuracast.md`
- `docs/runbooks/musicindex-producer-tutorial.md`
- `docs/architecture/user-journeys.md`

## Do Not Touch

- `liquidsoap/musicindex-state.liq` and each Rust source file in `src/` and in the member crates
- Each ADR, `AGENTS.md`, `docs/README.md` and `docs/runbooks/test-station-log.md`

## Acceptance Criteria

Each criterion is mechanical. The tests are in `tests/slot_text_check.rs` and run the script with a stub `docker` on
`PATH` that records each call and gives a set exit code.

1. The reference file `liquidsoap/musicindex-state.liq` gives exit 1, a message with `INSTANCE` and
   `ADR 0041 §The State File Contract`, and no call of `docker`.
2. A copy with `heycitizens-test-radio` in place of `INSTANCE` and a stub `docker` that gives exit 0 for each call gives
   exit 0. The stub log has the two calls `exec azuracast test -d /var/azuracast/musicindex/heycitizens-test-radio`
   and `exec -u azuracast azuracast test -w /var/azuracast/musicindex/heycitizens-test-radio`.
3. The same copy with a stub that fails `test -d` gives exit 1 and a message that the folder is missing.
4. The same copy with a stub that fails only `test -w` gives exit 1 and a message that `azuracast` cannot write in the
   folder.
5. A file with no `musicindex_dir` line gives exit 1. No argument gives exit 2.
6. A second argument `other` gives `exec other ...` in the stub log.
7. `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace`
   pass. `sh -n scripts/check-slot-text.sh` passes.

## Visual Criteria

These need a person or the main agent on the station. The delegate reports them as open.

1. On the test station host, the script gives exit 0 for the slot text that is in the box now.
2. The runbook section reads as four steps in the correct order.

## Rules For The Delegate

- Write each code comment and each document change in Simplified Technical English. Read
  `/home/citizen/.agents/skills/asd-ste100/SKILL.md`. Run
  `python3 ~/.agents/skills/asd-ste100/scripts/ste_lint.py --check --no-heuristics` on each changed document.
- Do not commit. Leave the change in the working tree, and report the files that you changed and the check results.
- Do not make an architecture decision. If a rule of this task does not fit, stop and report.
- Do not connect to the test station.

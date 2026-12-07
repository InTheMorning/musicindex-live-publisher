# Reserved Event Safety Plan

Status: Implemented. The HitIt request is open, so the interim rules for the operator apply. The status was added on 2026-12-06.

Date: 2026-10-04. This plan states no rule. It registers four packets and
names the owner of each rule.

## Goal

A reserved relay event (relay ADR 0001) has a broadcaster token that the relay
gives one time. The event lives for a long time. No command of this
repository, and no click in `v4vmm`, may destroy its token or change its
target in the publisher configuration by accident.

## Findings

A review on 2026-10-04 found these paths in this repository:

| # | Path | Effect | Owner of the rule |
|---|---|---|---|
| 1 | `provision --token-file PATH` | It truncates an existing token file and writes in place. | `AGENTS.md` §5 and §6 |
| 2 | `target add --replace` | It writes the stanza from its flags only. It removes `display_dir`. `config show` and `target list` do not show `display_dir`. | ADR 0004 §Invariants, ADR 0008 |
| 3 | `setup-mixxx-musicindex` | It replaces a config that has its marker, with no `--force`. If the token file is missing, it provisions a new ephemeral event and rewrites both units. | ADR 0004, `docs/plans/packaging-pass.md` item 5 |
| 4 | `setup-mixxx-musicindex` | It cannot write the display output. A unit that it rewrites loses `--display-dir`. | ADR 0008, `docs/plans/packaging-pass.md` item 9 |

The `v4vmm` paths are in the request
`docs/plans/reserved-event-safety-request.md` in the `v4vmm` repository.

## Packets

Tasks 001 to 004 are done on 2026-10-05. Each packet has its review result.
The `v4vmm` request stays open.

- [001 — `provision` never replaces a token](../archive/tasks/reserved-safety-task-001-provision-token.md)
- [002 — `target add --replace` keeps the fields it was not given](../archive/tasks/reserved-safety-task-002-target-replace.md)
- [003 — The setup helper keeps an existing event](../archive/tasks/reserved-safety-task-003-setup-keeps-event.md)
- [004 — The setup helper writes the display output](../archive/tasks/reserved-safety-task-004-setup-display.md)

Task 003 and task 004 change the setup helper. They close items 5 and 9 of
the packaging pass. They do not need the package build of that pass.

## Interim Rules For The Operator

These rules are advisory. They stay until the `v4vmm` request is done.

- Keep the reserved token in a file of this repository, not in a file of the
  `v4vmm` token directory.
- Keep a copy of the reserved token in a second private file.
- Before you change the content of a token file, run `target list --json`.
  Change the file only if no target names it. On 2026-10-05 the old
  ephemeral token went back into a file that the target still named. The
  next restart of the publisher got `403`, and systemd stopped the unit.
- On a computer with a reserved target, run `setup-mixxx-musicindex` only
  with `--units-only`, and only from a package that holds task 003.
- In `v4vmm`, do not use Attach, Retry, Replace or `broadcast events forget`
  for the Mixxx target.

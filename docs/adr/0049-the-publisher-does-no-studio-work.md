# ADR 0049: The Publisher Does No Studio Work

- Status: Accepted
- Date: 2026-12-08
- Accepted: 2026-12-08 by the operator, relayed by the orchestrator. The operator accepted the recommendation of
  each point in §Answered Points.
- Supersedes: ADR 0020 (`docs/archive/adr/0020-the-publisher-writes-the-live-item-through-studio.md`). Each rule of ADR 0020 is about the Studio client of the publisher. This record keeps no rule of
  ADR 0020.
- Uses: Studio ADR 0328 (a feed grant lets an app manage the live items of a feed, accepted in musicindex-studio
  `9ac56a9`). Relay ADR 0015 R-MI-1, without a change.
- Bar: crosses repositories (the publisher, HitIt and Studio). It removes a build dependency on Studio. Without this
  record, an agent can keep or repair the Studio code of ADR 0020.
- Operator choice, 2026-12-08, relayed by the orchestrator: HitIt holds the Studio key and makes each Studio call.
  The publisher does no Studio work. Source: the brief
  `musicindex-research/research_notes/Live RSS metadata delivery paths/hitit-feed-grant-brief.md` (research commit
  `a17927a`).

## Context

Facts on 2026-12-08:

- ADR 0020 gives the publisher a Studio client. These are its parts:
  - the crate `studio-app-client`, pinned at `b3e0ab2`.
  - a key in `<folder of the config file>/studio/studio.key`.
  - the table `[studio]` and the target key `studio_live_item_guid` in the configuration.
  - the commands `studio connect`, `studio end` and `target studio`.
  - a Studio thread in the service, and the status file `<state_dir>/studio.json`.

  The code is in `src/studio.rs`, `src/main.rs`, `src/config.rs` and
  `tests/studio.rs`.
- The operator stopped the check of HitIt task 020 at step 13. The operator said that the show grant needs more work
  than a start and a stop of the live item in Studio by hand.
- Studio ADR 0328 replaces the show grant with a feed grant. A connected app can make, change, start, end and delete
  the live items of a granted feed. Item 31 ends each active show grant at the Studio upgrade. The app then gets
  404 `no_grant`.
- On 2026-12-08 the publisher got 423 `vault_locked` on its first granted write. The publisher reported the code
  `vault_locked` (`src/studio.rs`, `error_code`). The hint "Unlock the vault in Studio" is HitIt text
  (`HitIt/src/view_models/show/studio.rs`). Studio ADR 0328 §Finding 1 says that the hint is incorrect for each
  possible cause. Its items 12 to 15 prevent the causes for the feed grant. Studio owns that fault.
- `load_config` in `src/config.rs` does not refuse an unknown key. When the Studio fields leave the configuration
  types, serde ignores an old `[studio]` table and an old `studio_live_item_guid` with no message.
- The Studio path of ADR 0020 had no operator check in operation (AGENTS.md §Open Checks). Each instance that paired
  did it on or after 2026-12-07.

## Decision

### 1. The Publisher Has No Studio Client

- The publisher makes no request to Studio.
- The publisher has no Studio thread, no `studio connect`, no `studio end` and no `target studio`.
- The publisher writes no `studio.json`, and reads no Studio key.
- `Cargo.toml` has no `studio-app-client`. The publisher then has no build dependency on a neighbor repository.
- `config show` prints no Studio line.
- The Studio ownership check of a `studio_live_item_guid` stops. The event ownership check of ADR 0016 does not
  change.

### 2. HitIt Owns Each Studio Call

HitIt makes each Studio call of a live item, with its own key and the feed grant of Studio ADR 0328. That includes
the two live values of Studio ADR 0323. The HitIt ADR that replaces HitIt ADR 0122 owns these rules. The relay
addresses of relay ADR 0015 R-MI-1 do not change. The publisher continues to send each payload, display state and
keepalive to the relay as before.

### 3. An Instance With Studio Settings From Before

An instance can have these items from ADR 0020:

- the table `[studio]` in its configuration.
- the key `studio_live_item_guid` in one or more targets.
- the key file `<folder of the config file>/studio/studio.key`.
- the status file `<state_dir>/studio.json`.

The publisher starts as usual and ignores each item. When one or more items are present, the publisher writes one
`warn` line at startup. The line names each item that it found and gives the fix:

```text
ADR 0049: this instance has Studio settings of ADR 0020, and the publisher ignores them. Remove [studio] and each studio_live_item_guid from the configuration. Remove this app from the connected apps in Studio, then delete the studio folder of the configuration and studio.json of the state folder. HitIt makes each Studio call now.
```

- The publisher does not change the configuration, and it does not delete a file. The key file is a secret of the
  operator. Only the operator can remove the app connection in Studio.
- A configuration edit by `target add`, `target replace` or a different `target` command keeps the old keys as they
  are.
- An old HitIt that runs `studio connect`, `studio end` or `target studio` gets the usage error of an unknown command.
  The exit status is the same as for each other argument error.
- This item is situational. Delete the check and the warning when the operator confirms that no instance has the
  items above. Record that confirmation as an operator choice in the task of the removal.

### 4. The Removal Comes After Acceptance

- The code of ADR 0020 stayed until the operator accepted this record.
- After acceptance, one change does these steps:
  - It removes the Studio code, its tests and the dependency.
  - It adds the check of item 3.
  - It moves ADR 0020 and the Studio client tasks 001 to 003 to the archive.
  - It changes `README.md`, AGENTS.md and the configuration runbook.

## Consequences

- The publisher has no build dependency on Studio and no Studio key. AGENTS.md §Neighbors again forbids a build
  dependency on each neighbor.
- A Studio fault cannot stop or delay a payload, because the publisher makes no Studio call.
- The operator pairs HitIt with Studio one time, not each publisher instance.
- HitIt must not call the three Studio commands after the removal. The release of the removal goes out with or after
  the HitIt release that stops those calls (answered point 3). The operator does the push and the release.
- The status codes `draft_open` and `stream_not_live` of ADR 0020 item 7 leave the publisher. HitIt gets them from
  Studio.

## Alternatives

- **Refuse to start with Studio settings.** Not recommended. HitIt starts the services, and a package update restarts
  them during a show. A refusal then stops each payload of the event for a setting that has no effect.
- **Ignore the settings with no message.** Not recommended. The operator then keeps a key that Studio accepts for its
  app connection, and does not know it.
- **Delete the settings and the key file.** Not recommended. The publisher must not delete a secret or change a
  configuration of the operator. It also cannot remove the app connection in Studio.
- **Keep the Studio client in the publisher as well as in HitIt.** Refused by the operator choice of 2026-12-08.

## Verification

Mechanical, in the task of the removal:

- A test: a configuration with `[studio]` and `studio_live_item_guid` loads, the service starts, and it writes the
  warning of item 3 one time.
- A test: a configuration with no Studio item writes no warning.
- A test: `studio connect`, `studio end` and `target studio` give the usage error.
- A test: `config show` prints no Studio line.
- A check: `cargo tree` has no `studio-app-client` and no `ureq` that only that crate needs.

Human: none. The publisher makes no Studio call, so no operator check of Studio remains.

## Answered Points

The operator selected the first option of each point on 2026-12-08.

1. **An instance with Studio settings.** Selected: start, ignore them, and write one warning (item 3). Other
   options: refuse to start, ignore with no message, or delete them. See §Alternatives.
2. **The status file `studio.json`.** Selected: the publisher leaves it, and the warning names it. Other option:
   the publisher deletes it at startup, because it is the file of the publisher and holds no secret. That is one
   more rule for a file that only the old HitIt reads.
3. **The release order.** Selected: the removal goes out with or after the HitIt release of the feed grant. Other
   option: the removal goes out first. Bad point: the old HitIt then gets usage errors from the three commands. Each
   old show grant ends at the Studio upgrade (Studio ADR 0328 item 31). After that upgrade, the Studio path of
   ADR 0020 does not operate in either order.
4. **The neighbor rule.** Selected: AGENTS.md §Neighbors forbids a build dependency on each neighbor, with Studio
   included. This record owns that rule. Other option: forbid it on HitIt and the relay only. Bad point: a later
   agent can add a Studio dependency again with no record.

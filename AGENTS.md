# musicindex-live-publisher Agent Guidelines

This repository holds four binaries. `musicindex-live-publisher` is a headless
service that reads now-playing drop files and sends live value payloads to a
MusicIndex relay. `mixxx-now-playing` is a producer that reports the track that
Mixxx plays. `liquidsoap-now-playing` is the producer of an AzuraCast station.
`station-import` makes the song and episode files of a station.
`docs/architecture/internal-map.md` shows the seven crates.

Read `docs/architecture/broadcast-chain-boundaries.md` before a change that
crosses a repository boundary.

## Current State

`docs/README.md` lists each current ADR with its status, each plan and each
task packet.

### What Operates

- The publisher assembles and publishes each block and each display state.
  HitIt and the producers do not make a block (ADR 0014). Each producer
  reports each track that plays, payable or not, through drop file version 3.
- The dead block, producer liveness and the relay keepalive operate
  (ADR 0029, ADR 0033).
- A block pays its routes only with a feed GUID and a track GUID (ADR 0024).
  A live DJ can take over the event of a station (ADR 0023).
- The publisher sends each block and each display state at once, with
  `Listener-Delay-Secs`. The relay applies the delay (ADR 0011). A target can
  give `icecast_burst_bytes` and `stream_bitrate_kbps` in place of
  `stream_delay_secs` (ADR 0037).
- The `podcastName` of a track payload is the index `feed_title` that the
  producer writes to the drop file. `line` keeps the album (ADR 0054).
- A station payload has the key `"group": "podcast"` when the drop file has
  `group` `podcast`. No key is the group `music`. The station producer reads
  the frame `TXXX:Podcast Group` through the state field `group`. A song
  state in the group `podcast` reads its routes from `/podcast/v1`
  (musicindex ADR 0149 R-PODSEARCH-5 item 5, ADR 0041, ADR 0055). The Mixxx
  producer has no source of the group. `station-import` writes the frame only
  for an item of a feed with a `podcast:medium` in the group `podcast`.
- A display state of the same play as the newest payload carries `value`
  with its `eventGuid` and `blockGuid` (ADR 0039). The display state carries
  `album` (ADR 0013), `pubDate` (ADR 0042) and `funding` (ADR 0043,
  ADR 0044).
- When the drop file has no image URL, the first send of a play waits at most
  2 seconds for the picture. If the picture arrives after that, the payload worker
  sends the payload one more time (ADR 0034).
- Instances, events and the producer lock operate (ADR 0016). The Mixxx
  producer is the template unit `mixxx-now-playing@<instance>.service`
  (ADR 0021).
- The Mixxx producer uses the MIDI connector when the V4V card and the
  mapping are present (ADR 0006). Without the connector, it uses the
  history-only mode of ADR 0029. `mixxx-now-playing command fade-now` starts
  an AutoDJ fade (ADR 0007).
- The Mixxx producer pays the show recipients of `show-value.json` with
  each payable song (ADR 0052). HitIt ADR 0128 calls `show-value set` and
  `show-value clear` after each save of the show payments (ADR 0052
  R-SHOW-2).
- `mixxx-now-playing` reads `~/.config/hitit/config.toml` first, then
  `~/.config/v4vmm/config.toml` (ADR 0018).
- The Mixxx producer sends the song line to `butt` (ADR 0008, ADR 0009). It
  marks every second play with U+2060, so two plays in sequence have
  different ICY titles (ADR 0046). Each write of the song file gets a new
  whole second of the modification time (ADR 0008 §The Song File For `butt`).
- The station producer `liquidsoap-now-playing` operates on the test station
  (ADR 0041). It pays each chapter song of an episode file and writes
  `display.json`. A chapter gets the episode title as its `album`.
- The station slot text writes a frame `musicindex.hls/2` with the `playId`
  of each segment (ADR 0038). The slot text and the producer find the segment
  starts with one rule (ADR 0045). No HLS segment carries a picture
  (ADR 0048).
- With `--state-dir`, the publisher writes the show log to
  `~/.local/state/musicindex-live-publisher/<instance>/showlog/` (ADR 0017).
  The key `show_log = false` turns it off for one instance.
- `station-import` makes the song and episode files of a station, with their
  GUID and chapter tags and `manifest.json`. musicindex ADR 0092, ADR 0094,
  ADR 0095, ADR 0096 and ADR 0099 own its rules. A file gets the first
  valid funding link of its item, else of its channel, in `WPAY` (musicindex
  ADR 0101 R-TAG-12 items 1 and 3). The chapter of a remote split gets the
  funding link of its song in a `WPAY` subframe (R-TAG-12 item 4). The feed
  value replaces each standard frame of the map of ADR 0030. It has no
  upload code. `AudioFormat` of `musicindex-tags` gives the media types and
  the file extensions.
  It tries each audio source of an item in the sequence that
  `musicindex-fetch` gives (musicindex ADR 0150 R-SOURCEORDER-3).
  `station-import/tests/source_order_guard.rs` finds a selection of an
  enclosure in the workspace.
- musicindex ADR 0083 owns the version form. `build.rs` calls
  `musicindex-build-info` with the prefix `MUSICINDEX_LIVE_PUBLISHER`. The
  publisher has no HTTP server and no screen, so R-VERSION-3 and R-VERSION-4
  do not apply.
- ADR 0019 applies musicindex ADR 0084. ADR 0053 gives three packages:
  `musicindex-live-publisher`, `musicindex-mixxx-now-playing` and
  `musicindex-liquidsoap-now-playing`. Each producer package recommends the
  publisher. cargo-deb makes each `.deb` from `[package.metadata.deb]` in
  the `Cargo.toml` of its crate. `scripts/check-package-split.sh` finds a
  file in two packages. `Dockerfile` makes an image with the publisher only.
  A tag `v*` starts `.github/workflows/release.yml`.
- `packaging/arch/PKGBUILD` is a split package. It builds the three packages
  with the suffix `-git` from the GitHub repository, not from the working
  tree.

The publisher has the commands `grant issue`, `grant list` and `grant revoke`
(ADR 0051). Relay ADR 0017 is implemented in musicindex-live-relay commits
`f63d2d9`, `83ca1bc`, `2d8dd84` and `6e268c0`, deployed on api.musicindex.org
on 2026-12-15. The station check of ADR 0051 §Verification and of relay
ADR 0017 §Verification After Implementation passed with a simulated DJ
publisher (test station log, steps 77 to 87). A check with a real DJ stream
is open.

The test station runs publisher `e6a5e90`. Commit `5cba62b` adds the relay
error code to the fatal log line of a publish or a keepalive. It is not on the
station. After the operator pushes it, install the bundle on the station
(record the step in the station log) and do this check: issue a grant, start a
DJ publisher with it, and revoke the grant. The DJ journal must show `relay
returned HTTP 403 Forbidden invalid_token`. Then remove the grant and the DJ
files as in step 87. `tests/hitit_grant_contract.rs` (`e1c5cbc`) checks the
grant output that HitIt ADR 0127 reads.

### Deploy Order

- Deploy the relay of `musicindex-live-relay` ADR 0004, ADR 0005 and
  ADR 0006 before this publisher. An older relay ignores the delay header and
  refuses a display state with `songLine` or `album`.
- The publisher sends `pubDate` and `funding` only after
  `https://api.musicindex.org/v1/liveitems/info` gives `git_revision`
  `1dec0b3` or a subsequent revision (relay ADR 0013).
- The deploy order of ADR 0042 and ADR 0043 is the relay, then the
  publisher, then Rainbrook.

### The Test Station And The Mixxx VPS

- This repository operates the HeyCitizen test station (ADR 0032). The
  station log is `docs/runbooks/test-station-log.md`.
- The Mixxx VPS `bastone.heycitizen.xyz` is a different host. It runs the
  stack of `musicindex-stream-test` with pure Liquidsoap. That folder has no
  Git repository, so `docs/runbooks/mixxx-vps-log.md` records each change on
  that VPS.
- The publisher session installs its bundles there and does the agent
  checks. A fault in another repository goes to the orchestrator as a handoff
  with the step number of the log.
- The SSH keys are in `.local-keys/`. Never commit them. Agents log in as
  `stationadmin` with `sudo`, stage files in
  `/var/tmp/musicindex-staging/REVISION` and do not write to a home folder.
  Root SSH is the fallback of the operator (ADR 0056). The agent login is
  `ssh -i .local-keys/station_admin -o UserKnownHostsFile=.local-keys/known_hosts -o BatchMode=yes -o ProxyCommand='socat - PROXY:localhost:%h:%p,proxyport=3128' stationadmin@radio.heycitizen.xyz`.

### Open Checks

Each check needs a person or a device.

- ADR 0006 and the packaging pass: the operator deferred the pass.
  `docs/plans/packaging-pass.md` lists the open gates. `namcap` did not run.
- ADR 0053: the install of the three Arch packages on the test station, and
  the removal of one producer package on a Mixxx computer.
- ADR 0054 §Verification: after the deploy, a chapter song on the test
  station gives its index feed title as `podcastName`.
- ADR 0008: the review of display task 004 and the visual check.
- ADR 0009: two device checks.
- ADR 0010 and ADR 0013: the app checks.
- ADR 0011: the two visual items of the review.
- ADR 0019: the image build and the library entries in `Depends`, at the
  first run of `release.yml`.
- ADR 0021: the operator runs `setup-mixxx-musicindex --migrate-units` on the
  computer of the private stream, then switches to a show instance and back.
- ADR 0023 and ADR 0024: the check with a DJ publisher and the last review.
- ADR 0052: the check with a Podcast Guru boost.
- ADR 0051: the check with a DJ who streams real audio to the station, where
  the station producer releases its lock.
- ADR 0029 §Verification: the Podcast Guru check.
- ADR 0034, relay ADR 0011 §Before Acceptance item 2: the check for no new
  track.
- ADR 0037: the boost check.
- ADR 0038: the boost at the start of a chapter song.
- ADR 0041: the station checks of the display state.
- ADR 0042, ADR 0043 and ADR 0044: the Rainbrook checks. The Mixxx host is
  not deployed.
- Rainbrook downloads each image when its state arrives (Rainbrook ADR 0033,
  commit `da54cb7`). The build is not on the phone. The check with a library
  song is open.
- `station-import --format mp3`: the station check.
- ADR 0050 R-READ-6: run `scripts/check-slot-boundaries.sh` in the AzuraCast
  container of the test station before a deploy of the slot text.

### Open Points

- The selection of a grant from a time slot waits for the answers of
  voidzero (`docs/reviews/event-access-grants-findings.md`). AzuraCast
  stays optional, so the source of the slots cannot depend on it.

- The HitIt request of the reserved event safety plan is open. Until HitIt
  does it, the interim rules for the operator in
  `docs/plans/reserved-event-safety.md` apply.

- At a jingle, Rainbrook does not show the station lines (station log
  step 36). The relay output is correct. The orchestrator has the handoff.
- A song that plays two times around a play of less than the listener delay
  can show its second play early in Rainbrook. The operator accepted this on
  2026-11-29 (ADR 0046 §Consequences).
- musicindex ADR 0096 Open Point 1 (keep the old `TXXX:Podcast Image` frame
  or use the feed value) has no operator answer. The code keeps the old
  frame.
- The producer tutorial and the AzuraCast runbook have some of the same
  steps. A merge of the two is not done (ADR 0032).
- The operator deferred an animated GIF that is embedded in an audio file.
  ADR 0008 refuses it, and the relay accepts only JPEG and PNG.
- The export of an episode from the show log is a HitIt decision. No HitIt
  ADR exists for it.

### Not Started

- ADR 0015, live segments from HitIt, has no implementation. It needs a
  HitIt ADR first.
- A track identity source that is earlier than the Mixxx history row needs a
  new ADR before work starts.

## Build / Lint / Test Commands

```bash
cargo build --release              # Production build
cargo build                        # Debug build
cargo test --workspace             # All tests in the seven crates
cargo test --test golden           # One integration test file
cargo fmt --all -- --check         # Check formatting
cargo fmt --all                    # Auto-format
cargo clippy --workspace -- -D warnings
node --test 'mixxx/tests/*.test.js' # Tests for the Mixxx mapping script
```

`.github/workflows/ci.yml` runs `cargo fmt`, `cargo clippy`,
`cargo test --workspace` and `node --test` on each push and each pull
request. Change a command here and in the workflow in the same commit.

`tests/adr_guard.rs` runs the ADR link guard of the project-baseline skill
(§A Binding Rule Lives In A Decision Record). The test gives
`--bar-from 0019` to the guard. The guard requires a `- Bar:` line in each
current ADR from number 0019. On CI the runner has no `~/.agents`, and the test passes without the guard.

The workspace holds the publisher at the root and six member crates. Always
pass `--workspace` so a change in one crate cannot break a different crate
without a failure.

## Conventions

- Rust edition 2024. `cargo fmt` defaults. No `rustfmt.toml`.
- Types and enums use PascalCase. Functions, variables, and modules use
  snake_case. Constants use SCREAMING_SNAKE_CASE.
- Group imports by std, external, then `crate::`.
- Return `anyhow::Result` with `.context(...)` for a failure that reaches an
  operator.
- Use `tracing` for logging, not `println!`. Include fields:
  `tracing::warn!(target = %name, "publish failed")`.
- Module-level doc comments with `//!`. Document every public type and every
  public function that can fail, with an `# Errors` section.

## Foundational Mandates

### 1. Contract Ownership

- **This repository owns the drop-file contract.** A new required field or a
  changed meaning needs a new schema version. A new optional field does not
  (ADR 0055). Unknown versions are ignored, never guessed.
- **This repository owns its configuration file and its systemd units.** No
  other program writes them. A control surface calls the commands here.
- The relay owns the wire format for a published payload. Match it. Do not
  invent a field.

### 2. ADR-First

- Do not implement an architectural change before an ADR in `docs/adr/`
  records it.
- A status is one of `Proposed`, `Accepted`, `Implemented`, or
  `Superseded by ADR NNNN`, each with a date.
- Amend an ADR in place only when the amendment does not reverse a decision,
  and add a dated sentence that says what changed.

### 3. Documentation Discipline

- Documentation lives under `docs/`, in `adr/`, `plans/`, `tasks/`, `reviews/`,
  `runbooks/`, and `architecture/`. Keep the repository root small.
- Write documentation prose in ASD-STE100 Simplified Technical English. Short
  sentences, active voice, no semicolons, and one instruction for each
  sentence.
- Update `docs/README.md` when a document is added.
- A finished task packet has the status `Implemented`. When a task, a plan
  or a review has no open item, move it to `docs/archive/` and its line in
  `docs/README.md` to §Archive (global `CLAUDE.md` §The Reading Path Does
  Not Grow With Age).

### 4. Payment Safety

This service routes money. These rules are not style preferences.

- **A stale destination sends a listener boost to the wrong artist.** When no
  payable block plays, publish the dead block (ADR 0029). Never leave the last
  track in place.
  When a drop file that the publisher cannot use replaces a valid file, the
  publisher publishes the dead block (ADR 0029, revision of 2026-11-29).
  When the relay drops a block with a new value, the payload worker publishes
  the dead block in its place. When the relay drops a dead block while it
  holds a track block, the keepalive stops (ADR 0029, publish order task 002).
- When the MIDI connector is available, a drop file exists only while its
  linked deck plays (ADR 0006).
- The dead block pays nobody. It has one destination at
  `no-v4v-track@example.invalid`, and a payment to it fails (ADR 0033). Never
  send it with no destination: the v4vmusic.com client rejects that block and
  keeps the last song payable. No setting changes its model or its destination.
  Only its title and its image are settings of each target,
  `dead_block_title` and `dead_block_image` (ADR 0029).
- The `title` of a payable track block is "artist - title" (ADR 0029). The
  display state keeps the song as its `title`.
- A `split` is a decimal string in the payload, never a number. `90.0` renders
  `"90"` and `0.49` renders `"0.49"`.
- Each track gets a fresh `blockGuid`. A change between the dead block and a
  track block also gets a fresh `blockGuid`, because a client skips a block
  with the GUID of the last block (ADR 0029).
- Never derive a split from a title, a file name, or a fuzzy match. Use the
  supplied metadata only.
- A block does not carry a route with no address, with no split, with a
  split of 0, with a negative split or with a split that is not finite. When
  no route stays, the block is the dead block (operator choice, 2026-12-22).
- A block pays its routes only when its drop file has a feed GUID and a
  track GUID (ADR 0024). A track GUID is unique only in its feed.
- The assembled payload must never hold exactly the keys `event_id` and
  `metadata`. That key set makes the relay read it as the wrapped form, and
  listener apps then receive no splits. A unit test asserts this.

### 5. Secret Handling

- A broadcaster token is returned by the relay one time and cannot be
  recovered. Treat a token file as irreplaceable.
- Token files use mode `0600`. The parent directory uses mode `0700`.
- Never place a token in a log line, in an error message, in a command
  argument, or in a `Debug` output. `PublisherTarget` and `RelayTarget` have
  manual `Debug` implementations for this reason. Keep them.
- No command prints a token (ADR 0004). `provision` writes the token to the token file
  and prints the path of the file.

### 6. Output Safety

- Write every output file to a temporary file in the same directory, then
  rename. A reader must never see a partial file.
- Do not rewrite a file when the content did not change.
- The drop directory is one instance for each producer. Two producers must not
  share one directory.

### 7. Failure Behavior

- A wrong or revoked token is fatal and repeats on every restart. Exit rather
  than fail in silence. The unit sets `StartLimitBurst=5`, so systemd stops the
  restart loop and marks the unit `failed`.
- A retryable relay failure uses backoff. A permanent failure does not retry.
- The Mixxx producer exits cleanly when Mixxx is not running. The unit
  restarts it.
- The Liquidsoap producer stays in operation when Liquidsoap stops. It
  removes the drop file and releases the lock (ADR 0041).

### 8. Test Strategy

- Golden-file tests compare an assembled payload against the real example
  payloads in `tests/fixtures/`.
- Watcher tests use `tempfile`. Do not depend on a real inotify race.
- Relay tests use a stubbed status code or a local relay built from
  `~/build/musicindex-live-relay`. Do not call a public relay in a test.
- Every payment rule in section 4 has a test.

## Neighbors

| Repository | Relation |
|---|---|
| HitIt | Writes the MusicIndex tags this chain reads. Registers events. Starts and stops these services. Sends no payloads. |
| `musicindex-live-relay` | The relay. Receives the payloads this service sends. |
| musicindex-research | The orchestrator session. It gets each handoff for Rainbrook, the relay and the other sessions (ADR 0032). |
| musicindex-studio | Studio, the only writer of a feed. HitIt makes each Studio call. The publisher makes no Studio call (ADR 0049). |
| HeyCitizen test station | `radio.heycitizen.xyz`, AzuraCast. This repository operates it (ADR 0032). A new station repository comes only with an alternative to AzuraCast. |

Do not add a build dependency on a neighbor, Studio included (ADR 0049).
Every contract is a file format,
an HTTP call, or a command-line interface.

HitIt ADR 0096 renamed the app v4vmm to HitIt. In archived records, finished
tasks, reviews, dated captures and accepted ADRs, the name v4vmm means HitIt.
The checkout is `~/build/HitIt/` and the repository is `InTheMorning/HitIt`.
In those records, the path `~/build/v4vmm/` means `~/build/HitIt/`.

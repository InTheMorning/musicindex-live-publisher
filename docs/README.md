# Documentation

## Order Of Work

The packets here belong to a system that spans three repositories. The
cross-repository order lives in the HitIt repository, `HitIt`:
`docs/plans/broadcast-chain-delivery-order.md`. Read it before you start.

Control-surface tasks 001 and 002 are complete. The HitIt attach-event packet is
also complete. Follow the current cross-repository order for new work.

The show log (ADR 0017) has the status `Implemented`. AGENTS.md §Current State
gives the state of each other area.

## Architecture

- [Broadcast chain boundaries](architecture/broadcast-chain-boundaries.md) —
  what this repository consumes and produces, which neighbor owns each
  contract, and the known limits of the chain
- [Internal map](architecture/internal-map.md) — advisory. The crates, the
  threads, the files and the flow of one publish, with the file of each part
- [User journeys](architecture/user-journeys.md) — advisory. The paths of the
  home DJ, the station operator and the live DJ, step by step, with the
  points where an operator can stop or make an error
- [Mixxx interfaces](architecture/mixxx-interfaces.md) — advisory. What Mixxx
  2.5.6 gives to an external program: controllers, deck controls, the history
  database and the track duration, with the evidence for each fact

## ADRs

- [ADR 0001: Rust now-playing lifecycle](adr/0001-rust-now-playing-lifecycle.md)
  — Implemented
- [ADR 0004: Publisher control CLI](adr/0004-publisher-control-cli.md) —
  Implemented. The target and JSON commands that let HitIt control this
  repository without writing its configuration file
- [ADR 0006: Mixxx MIDI connector](adr/0006-mixxx-midi-connector.md) —
  Accepted. A kernel virtual MIDI port gives the producer the deck play state,
  so a stop or a pause ends the payment at once
- [ADR 0007: Commands to Mixxx through the connector](adr/0007-mixxx-connector-commands.md)
  — Implemented. Protocol version 3 adds an AutoDJ fade-now command with an
  answer, and a `mixxx-now-playing command` subcommand
- [ADR 0008: An optional display path for artwork](adr/0008-display-path.md)
  — Accepted. Artwork and track text for every track, through the stream delay,
  to the display routes of the relay. A paused stream clears the `butt` title
- [ADR 0009: Track metadata in the HLS stream](adr/0009-hls-track-metadata.md)
  — Accepted. The song line and the MusicIndex ID3 frame. The Socket.IO live
  value and its `image` stay as the compatibility path. ADR 0046 removes the
  tagger. Two device checks remain
- [ADR 0010: The live value payload follows the model server](adr/0010-live-value-payload-reference-shape.md)
  — Accepted. Adds `line`, `author` and `podcastName` to the payload, as
  CurioHoster sends them, and a drop file version 2 with the album and
  `play_id`. No `link` until a source exists. The app check is open
- [ADR 0011: The relay applies the stream delay](adr/0011-relay-applies-stream-delay.md)
  — Accepted. The publisher sends each block and display state at once, with
  the delay in a header. Relay ADR 0004 delays Socket.IO only. Replaces the
  schedule rules of ADR 0005 and ADR 0008 at its implementation review
- [ADR 0013: The display state carries the album](adr/0013-display-album.md)
  — Accepted. `display.json` version 3 with the album of the history row.
  The publisher adds `album` to the display state (relay ADR 0013)
- [ADR 0014: One assembler, and each producer reports each track](adr/0014-one-assembler-and-track-reporting.md)
  — Implemented. Only this repository assembles and publishes
  blocks. Drop file version 3: each producer reports each track that plays, payable or not
- [ADR 0015: Live segments from HitIt](adr/0015-live-segments-from-v4vmm.md)
  — Accepted. HitIt starts a talk break or a live set through `segment`
  commands over `ssh`, with a split that it sets for each show
- [ADR 0016: Instances, events and the producer lock](adr/0016-instances-events-and-producer-lock.md)
  — Implemented. One instance for each show and for each event, and the rules
  of the producer lock. The binding of a drop file to the lock is deferred
- [ADR 0017: The show log](adr/0017-show-log.md)
  — Implemented. The log that HitIt reads to export an
  episode. The time is the read time of this service, and the art is a
  reference. It supersedes ADR 0003
- [ADR 0018: The HitIt configuration path](adr/0018-hitit-configuration-path.md)
  — Accepted. The producer reads the `hitit` configuration file first, then
  the `v4vmm` file. With no file, it writes a warning and uses the defaults
- [ADR 0019: The Debian package and the Docker image](adr/0019-debian-package-and-docker-image.md)
  — Accepted. cargo-deb makes the `.deb`. The Docker image holds the
  publisher only. A tag `v*` starts `.github/workflows/release.yml`
- [ADR 0021: A template unit for the Mixxx producer](adr/0021-mixxx-producer-template-unit.md)
  — Accepted. `mixxx-now-playing@<instance>.service` reads its instance
  configuration. A kernel lock lets one Mixxx producer run at a time. The
  setup helper gets `--instance`, `--target`, `--event-id`, `--json` and
  `--migrate-units`. It changes ADR 0016 §Producer Units
- [ADR 0023: A live DJ takes over the event of a station](adr/0023-dj-takeover.md)
  — Accepted. Each publisher sends its payable block again over a foreign dead
  block at each keepalive. No relay change
- [ADR 0024: A payable block needs the feed GUID and the track GUID](adr/0024-payable-block-needs-both-guids.md)
  — Accepted. The publisher publishes routes only with the two GUIDs. Each
  producer asks a route service with the two GUIDs. It changes ADR 0014
- [ADR 0029: Producer liveness, the dead block and the remoteValue title](adr/0029-producer-liveness-dead-block-and-remote-value-title.md)
  — Accepted. It replaces ADR 0005: the producer lock, the dead block, the
  relay keepalive and the expiry limit without the MIDI connector. The dead
  block title and image are settings of each target, and a track block has the title
  "artist - title". It changes ADR 0010
- [ADR 0030: station-import writes the feed value in each standard frame](adr/0030-station-import-writes-the-feed-value-in-each-standard-frame.md)
  — Accepted. The feed value replaces `TIT2`, `TPE1`, `TALB`, `TPE2`, `TRCK` and
  `TDRC` of a station file. A frame with no feed value keeps the file value
- [ADR 0032: The publisher repository owns the test station operation](adr/0032-the-publisher-repository-owns-the-test-station.md)
  — Accepted. The station steps, the station log and the station runbooks are
  in this repository. A fault in another repository goes to the orchestrator
- [ADR 0033: The dead block has one destination that a payment cannot reach](adr/0033-the-dead-block-has-one-unreachable-destination.md)
  — Accepted. The dead block has one destination at
  `no-v4v-track@example.invalid`. It supersedes ADR 0031
- [ADR 0034: The payload image falls back to the relay copy of the picture](adr/0034-the-payload-image-falls-back-to-the-relay-copy-of-the-picture.md)
  — Accepted. When the drop file has no image URL, the payload `image` is the
  display URL or the relay URL of the picture of the same play. Relay
  ADR 0011 keeps the image. It changes ADR 0010
- [ADR 0037: The listener delay comes from the Icecast burst](adr/0037-the-listener-delay-comes-from-the-icecast-burst.md)
  — Accepted. A target can give `icecast_burst_bytes` and
  `stream_bitrate_kbps`. The publisher sends that delay, rounded down, as
  `Listener-Delay-Secs`. It changes ADR 0011
- [ADR 0038: The HLS stream marks each segment](adr/0038-the-hls-stream-marks-each-segment.md)
  — Accepted. The station slot text writes a frame `musicindex.hls/2` with
  the `playId` of the segment at each chapter boundary. It changes ADR 0009
  and ADR 0035, and adds `playId` to the display state of ADR 0039. ADR 0041
  restates its change to ADR 0035
- [ADR 0039: The display state pairs with its value block](adr/0039-the-display-state-pairs-with-its-value-block.md)
  — Accepted. One record for the pairing rules of ADR 0012 and its three
  changes. It adds no rule. It supersedes ADR 0012
- [ADR 0041: The station producer](adr/0041-the-station-producer.md)
  — Accepted. One record for the station producer. It restates each live rule
  of ADR 0035 and its changes by ADR 0036, ADR 0038 and ADR 0040, and adds no
  rule. It supersedes ADR 0035 and ADR 0040
- [ADR 0042: An episode sends its publication date](adr/0042-an-episode-sends-its-publication-date.md)
  — Accepted. An episode state sends the `TDRC` day as `pub_date` in
  `display.json` and as `pubDate` on the wire. It changes ADR 0013 and
  ADR 0041. Relay ADR 0013 gives the wire rule, and Rainbrook ADR 0031
  shows the date
- [ADR 0043: The display state carries the funding links of the track](adr/0043-the-display-state-carries-the-funding-links.md)
  — Accepted. A display track gets `funding`, 1 to 3 links with `url` and
  `label`, from the route service. It changes ADR 0013 and ADR 0041.
  Rainbrook ADR 0031 shows the links
- [ADR 0044: The file WPAY is the funding fallback](adr/0044-the-file-wpay-is-the-funding-fallback.md)
  — Accepted. The funding of a segment uses the order of its routes: the
  route service first, then the file `WPAY`. The Mixxx producer also writes
  `funding`. It changes ADR 0043
- [ADR 0045: One segment rule for the frames and the drop files](adr/0045-one-segment-rule-for-the-frames-and-the-drop-files.md)
  — Accepted. The slot text and the producer make the segment starts from
  the time fields only, so that each HLS frame names a display state. It
  changes ADR 0038 and ADR 0041
- [ADR 0046: Each play changes the ICY title](adr/0046-each-play-changes-the-icy-title.md)
  — Implemented. The Mixxx producer adds U+2060 to the song line of one play
  and not to the next, so each play gives a boundary in the ICY and HLS streams.
  The Mixxx path gets no tagger. It changes ADR 0009
- [ADR 0048: The HLS stream carries no picture](adr/0048-the-hls-stream-carries-no-picture.md)
  — Accepted. No HLS segment has an `APIC` frame. The apps get the picture
  from the relay. It supersedes ADR 0047 and changes ADR 0009
- [ADR 0049: The publisher does no Studio work](adr/0049-the-publisher-does-no-studio-work.md)
  — Accepted. HitIt makes each Studio call. The publisher ignores old Studio
  settings and writes one warning. It supersedes ADR 0020
- [ADR 0050: Each input from outside the process has a byte limit](adr/0050-each-outside-input-has-a-byte-limit.md)
  — Accepted. The crate `bounded-read` reads each file that a different
  process writes. It refuses a link, a FIFO and a device, and each read has a
  byte limit. A token file must have mode `0600`
- [ADR 0051: The token of an event issues grants](adr/0051-the-event-token-issues-grants.md)
  — Accepted. A DJ gets a grant that the station can revoke, not the
  primary token of the station event. Implemented with relay ADR 0017. The
  check with a DJ who streams audio is open
- [ADR 0052: The Mixxx producer pays the show recipients](adr/0052-the-mixxx-producer-pays-the-show-recipients.md)
  — Accepted. HitIt writes the show recipients and the song percentage to
  `show-value.json`. The Mixxx producer merges them with the routes of each
  payable song, as the station producer does
- [ADR 0053: The publisher and the producers are separate packages](adr/0053-the-publisher-and-the-producers-are-separate-packages.md)
  — Accepted. The PKGBUILD and cargo-deb make three packages: the
  publisher, the Mixxx producer and the Liquidsoap producer
- [ADR 0054: The `podcastName` of a track is the index feed title](adr/0054-podcast-name-is-the-index-feed-title.md)
  — Accepted. The producers write the index `feed_title` to drop file
  version 3 as an optional field. The publisher sends it as `podcastName`.
  The station check is open
- [ADR 0055: The now-playing drop-file contract](adr/0055-the-drop-file-contract.md)
- [ADR 0056: Agents reach the test station as an admin account](adr/0056-agents-reach-the-test-station-as-an-admin-account.md)
  — Accepted. One current record for the drop file. It replaces ADR 0002
  and its three changes. A new optional field needs no new version

## Plans

- [Mixxx producer template unit](plans/mixxx-producer-template-unit.md) — the
  template producer unit, the Mixxx lock, and the setup helper of ADR 0021
  — Implemented. The manual checks are open
- [Liquidsoap producer plan](plans/liquidsoap-producer.md) — Implemented. The
  check with a DJ publisher is open
- [Display path phase plan](plans/display-path.md) — the song file, the
  display link, the producer display output and the publisher display path for
  ADR 0008. The review of task 004 and the visual check are open
- [Packaging pass plan](plans/packaging-pass.md) — deferred. The intended
  package behavior, the open packaging gates and the open decisions
- [Reserved event safety plan](plans/reserved-event-safety.md) — Implemented.
  The HitIt request is open, so the interim rules for the operator apply
- [Live value reference shape plan](plans/live-value-reference-shape.md) —
  Implemented. The app checks of ADR 0010 are open
- [Display album plan](plans/display-album.md) — Implemented. The app check
  of ADR 0013 is open
- [Relay applies the stream delay plan](plans/relay-applies-stream-delay.md)
  — Implemented. The two visual checks of ADR 0011 are open

## Tasks

Each packet below has an open item. Its status line gives the item.

- [Display path task 004 — The publisher display path](tasks/display-path-task-004-publisher.md)
- [Liquidsoap task 003 — The publisher restores its block over a foreign dead block](tasks/liquidsoap-task-003-takeover-read-back.md)
- [Producer template task 002 — The template unit and the packages](tasks/producer-template-task-002-template-unit-and-packaging.md)
- [Producer template task 003 — The setup helper and the migration](tasks/producer-template-task-003-setup-helper-and-migration.md)
- [Relay title task 001 — The dead block title setting and the "artist - title" track title](tasks/relay-title-task-001-dead-block-title-and-song-title.md)
- [Station import task 001 — The binary `station-import`](tasks/station-import-task-001-station-import-binary.md)
- [Station import task 002 — The output format `mp3`](tasks/station-import-task-002-mp3-output.md)
- [Show value task 001 — The Mixxx producer merges the show recipients](tasks/show-value-task-001-mixxx-producer-merges-show-recipients.md)
  — ADR 0052. Complete
- [Show value task 002 — The show value commands](tasks/show-value-task-002-show-value-commands.md)
  — ADR 0052 R-SHOW-5. Complete
- [Package split task 001 — Three packages](tasks/package-split-task-001-three-packages.md)
  — ADR 0053. Complete
- [Studio removal task 001 — Remove the Studio client](tasks/studio-removal-task-001-remove-the-studio-client.md)
  — ADR 0049
- [Windows preparation task 001 — Changes that need no ADR](tasks/windows-prep-task-001-portable-build.md)
  — no Windows host ran the tests

## Reviews

- [Event access for a handoff: findings](reviews/event-access-grants-findings.md)
  — open. ADR 0051 records the grants. The time slots wait for the answers
  of voidzero
- [Now-playing / live publisher audit review](reviews/nowplaying-publisher-audit-review.md)
  — the audit of 2026-09-04. The six findings are fixed. Some other items are open; §Status Of The Other Items gives each status
- [Security audit of 2026-12-09: findings for musicindex-lib](reviews/security-audit-2026-12-09-musicindex-lib-handoff.md)
  — findings 5, 6 and the fetch part of 7. The lib session owns the corrections
- [Display path review checklist](reviews/display-path-review-checklist.md)
- [Live value reference shape review checklist](reviews/live-value-reference-shape-review-checklist.md) — open
- [Relay applies the stream delay review checklist](reviews/relay-applies-stream-delay-review-checklist.md) — open
- [Display album review checklist](reviews/display-album-review-checklist.md) — open

## Runbooks

- [MusicIndex live publisher deployment](runbooks/musicindex-live-publisher-deploy.md)
- [MusicIndex live publisher Arch package](runbooks/musicindex-live-publisher-arch-package.md)
- [MusicIndex live publisher configuration](runbooks/musicindex-live-publisher-configuration.md)
- [MusicIndex producer tutorial](runbooks/musicindex-producer-tutorial.md) — the
  station side of the station producer, for an AzuraCast station
- [Test station log](runbooks/test-station-log.md) — each step on the
  HeyCitizen test station, with its result
- [Mixxx VPS log](runbooks/mixxx-vps-log.md) — each change on the Mixxx
  VPS `bastone.heycitizen.xyz`, which runs pure Liquidsoap
- [Liquidsoap now-playing on AzuraCast](runbooks/liquidsoap-now-playing-azuracast.md)
  — the setup of the station producer on an AzuraCast station

## Archive

Superseded decisions and their packets. Read them for research only.

- [Lib pin task 001 — Adopt the fetch and tag limits of musicindex-lib](archive/tasks/lib-pin-task-001-fetch-and-tags-limits.md)
- [Grant task 001 — The commands `grant issue`, `grant list` and `grant revoke`](archive/tasks/grant-task-001-grant-commands.md)
  — ADR 0051. Implemented on 2026-12-14
- [ADR 0002: Now-playing drop-file contract](archive/adr/0002-nowplaying-drop-file-contract.md)
  — Superseded by ADR 0055 on 2026-12-17
- [ADR 0003: Show log contract](archive/adr/0003-show-log-contract.md)
  — Superseded by ADR 0017 on 2026-10-19
- [ADR 0005: Producer liveness, the dead block and the relay lease](archive/adr/0005-producer-liveness-and-dead-block.md)
  — Replaced by ADR 0029 on 2026-11-24
- [ADR 0012: Pair the display state with its value block](archive/adr/0012-pair-display-state-with-value-block.md)
  — Superseded by ADR 0039 on 2026-11-26
- [ADR 0020: The publisher writes the live item through Studio](archive/adr/0020-the-publisher-writes-the-live-item-through-studio.md)
  — Superseded by ADR 0049 on 2026-12-08
- [ADR 0022: A producer for Liquidsoap and AzuraCast](archive/adr/0022-liquidsoap-producer.md)
  — Superseded by ADR 0035 on 2026-11-26
- [ADR 0025: The station producer pays each chapter song of an episode file](archive/adr/0025-the-station-producer-pays-each-chapter-song.md)
  — Superseded by ADR 0035 on 2026-11-26
- [ADR 0026: The station producer writes the display state with the ICY line of the file](archive/adr/0026-the-station-producer-writes-the-display-state.md)
  — Superseded by ADR 0035 on 2026-11-26
- [ADR 0027: The station producer asks the route service for a song file](archive/adr/0027-the-station-producer-asks-the-route-service-for-a-song.md)
  — Superseded by ADR 0035 on 2026-11-26
- [ADR 0028: The station producer uses the embedded picture of the file as the artwork fallback](archive/adr/0028-the-station-producer-uses-the-embedded-picture.md)
  — Superseded by ADR 0035 on 2026-11-26
- [ADR 0031: The dead block has no destination](archive/adr/0031-the-dead-block-has-no-destination.md)
  — Superseded by ADR 0033 on 2026-11-25
- [ADR 0035: The station producer](archive/adr/0035-the-station-producer.md)
  — Superseded by ADR 0041 on 2026-11-26
- [ADR 0036: The HLS stream carries the picture one time for each song](archive/adr/0036-the-hls-stream-carries-the-picture-one-time-for-each-song.md)
  — Superseded by ADR 0047 on 2026-12-01
- [ADR 0047: The HLS picture comes from the encoder host](archive/adr/0047-the-hls-picture-comes-from-the-encoder-host.md)
  — Superseded by ADR 0048 on 2026-12-02
- [ADR 0040: A chapter song has the episode title as its album](archive/adr/0040-a-chapter-song-has-the-episode-title-as-its-album.md)
  — Superseded by ADR 0041 on 2026-11-26
- [HLS track metadata plan](archive/plans/hls-track-metadata.md)
  — the tagger packets of ADR 0009. Withdrawn by ADR 0046 on 2026-11-29
- User documentation corrections of 2026-12-11: [task 001](archive/tasks/user-docs-task-001-configuration-runbook.md)
  and [task 002](archive/tasks/user-docs-task-002-runbooks.md)
- Security audit fixes of 2026-12-09: [task 008](archive/tasks/audit-fix-task-008-producer-tag-and-busy.md),
  [task 009](archive/tasks/audit-fix-task-009-bounded-file-reads.md),
  [task 010](archive/tasks/audit-fix-task-010-bounded-http-bodies.md),
  [task 011](archive/tasks/audit-fix-task-011-chapter-count-limit.md)
  and [task 012](archive/tasks/audit-fix-task-012-hls-dump-fetch-limits.md)
  — done
- [Studio client task 001 — Start and end a show through Studio](archive/tasks/studio-client-task-001-studio-client.md),
  [task 002](archive/tasks/studio-client-task-002-pairing-and-configuration.md)
  and [task 003](archive/tasks/studio-client-task-003-live-item-writes.md)
  — done, then removed by ADR 0049 on 2026-12-08
- [Show log task 001 — Show log writer](archive/tasks/show-log-task-001-log-writer.md)
  — never started
- [Show log task 002 — Read contract and documentation](archive/tasks/show-log-task-002-read-contract-and-docs.md)
  — never started

Finished plans, reviews and task packets. Read them for history only.

- [Publisher control CLI phase plan](archive/plans/publisher-control-cli-phase-plan.md)
  — command-line target management and machine-readable state for the control
  surface
- [Display pairing plan](archive/plans/display-pairing.md) — Implemented. Two packets
  for ADR 0039, in one release, after relay ADR 0005
- [Each producer reports each track plan](archive/plans/track-reporting.md)
  — Implemented. Two packets for ADR 0014, in one release
- [Instances, events and the producer lock plan](archive/plans/instances-and-producer-lock.md)
  — Implemented. Two packets for ADR 0016
- [Show log plan](archive/plans/show-log.md) — Implemented. Four packets for
  ADR 0017
- [Publisher control CLI review checklist](archive/reviews/publisher-control-cli-review-checklist.md)
- [Publisher control CLI implementation review](archive/reviews/publisher-control-cli-implementation-review.md)
- [Display pairing review checklist](archive/reviews/display-pairing-review-checklist.md)
- [Track reporting review checklist](archive/reviews/track-reporting-review-checklist.md)
  — the named artifact for the `Implemented` status of ADR 0014
- [Instances review checklist](archive/reviews/instances-review-checklist.md) — the
  named artifact for the `Implemented` status of ADR 0016
- [Show log review checklist](archive/reviews/show-log-review-checklist.md) — the
  named artifact for the `Implemented` status of ADR 0017
- [Control surface task 001 — Target management commands](archive/tasks/control-surface-task-001-target-management.md)
- [Control surface task 002 — Machine-readable CLI surface](archive/tasks/control-surface-task-002-machine-readable-cli.md)
- [Relay lease task 001 — Producer lock and expiry maximum](archive/tasks/relay-lease-task-001-producer-lock-and-expiry-max.md)
- [Relay lease task 002 — The dead block](archive/tasks/relay-lease-task-002-dead-block.md)
- [Relay lease task 003 — Producer liveness in the publisher](archive/tasks/relay-lease-task-003-producer-liveness.md)
- [Relay lease task 004 — The keepalive](archive/tasks/relay-lease-task-004-keepalive.md)
- [Mixxx connector task 001 — The mapping](archive/tasks/mixxx-connector-task-001-mapping.md)
- [Mixxx connector task 002 — The connector core](archive/tasks/mixxx-connector-task-002-connector-core.md)
- [Mixxx connector task 003 — The link rules and the poll loop](archive/tasks/mixxx-connector-task-003-link-and-poll-loop.md)
- [Mixxx connector task 004 — Packaging and setup](archive/tasks/mixxx-connector-task-004-packaging-and-setup.md)
- [Mixxx connector task 005 — Relink after an outage](archive/tasks/mixxx-connector-task-005-relink-after-outage.md)
- [Mixxx connector task 006 — Commands to Mixxx](archive/tasks/mixxx-connector-task-006-commands.md)
- [Tag read task 001 — The producer reads the image tag](archive/tasks/tag-read-task-001-image-tag.md)
- [Reserved safety task 001 — `provision` never replaces a token](archive/tasks/reserved-safety-task-001-provision-token.md)
- [Reserved safety task 002 — `target add --replace` keeps the fields it was not given](archive/tasks/reserved-safety-task-002-target-replace.md)
- [Reserved safety task 003 — The setup helper keeps an existing event](archive/tasks/reserved-safety-task-003-setup-keeps-event.md)
- [Reserved safety task 004 — The setup helper writes the display output](archive/tasks/reserved-safety-task-004-setup-display.md)
- [Reference shape task 001 — The drop file version 2](archive/tasks/reference-shape-task-001-dropfile-v2.md)
- [Reference shape task 002 — The payload fields](archive/tasks/reference-shape-task-002-payload-fields.md)
- [Relay delay task 001 — The delay header](archive/tasks/relay-delay-task-001-delay-header.md)
- [Relay delay task 002 — Send at once](archive/tasks/relay-delay-task-002-send-at-once.md)
- [Display pairing task 001 — The display file version 2](archive/tasks/display-pairing-task-001-display-json-v2.md)
- [Display pairing task 002 — The pairing](archive/tasks/display-pairing-task-002-pairing.md)
- [Display album task 001 — The display file version 3](archive/tasks/display-album-task-001-display-json-v3.md)
- [Track reporting task 001 — The drop file version 3, history-only mode](archive/tasks/track-reporting-task-001-dropfile-v3-history-only.md)
- [Track reporting task 002 — The non-payable file in the connector mode](archive/tasks/track-reporting-task-002-connector-mode.md)
- [Instances task 001 — The producer lock wait limit](archive/tasks/instances-task-001-producer-lock-wait.md)
- [Instances task 002 — One instance for each event](archive/tasks/instances-task-002-event-ownership-checks.md)
- [Producer template task 001 — `--instance` and the Mixxx lock](archive/tasks/producer-template-task-001-instance-and-mixxx-lock.md)
- [Show log task 001 — The writer module](archive/tasks/show-log-task-001-writer-module.md)
- [Show log task 002 — The track and clear entries](archive/tasks/show-log-task-002-track-and-clear-entries.md)
- [Show log task 003 — The display entries, the unit and the documents](archive/tasks/show-log-task-003-display-entries-and-unit.md)
- [Show log task 004 — The off switch](archive/tasks/show-log-task-004-off-switch.md)
- [ADR 0035 task 001 — Comments and runbooks cite the current record](archive/tasks/adr-0035-task-001-cite-the-current-record.md)
- [Listener delay task 001 — The delay from the Icecast burst](archive/tasks/listener-delay-task-001-icecast-burst.md)
- [Segment frame task 001 — The display state gets `playId`](archive/tasks/segment-frame-task-001-publisher-play-id.md)
- [Segment frame task 002 — The slot text writes the segment frame](archive/tasks/segment-frame-task-002-slot-text-frame.md)
- [Episode album task 001 — A chapter song has the episode title as its album](archive/tasks/episode-album-task-001-chapter-album-is-episode-title.md)
- [Display keys task 001 — The crate `display-keys` and the publisher keys](archive/tasks/display-keys-task-001-crate-and-publisher.md)
- [Display keys task 002 — The station producer writes the episode date](archive/tasks/display-keys-task-002-producer-pub-date.md)
- [Display keys task 003 — The station producer gets the funding links](archive/tasks/display-keys-task-003-producer-funding.md)
- [Display keys task 004 — The Mixxx producer gets the funding links](archive/tasks/display-keys-task-004-mixxx-funding.md)
- [Segment rule task 001 — The producer makes its segments from the time fields](archive/tasks/segment-rule-task-001-producer-segments.md)
- [Play marker task 001 — The Mixxx producer changes the song line at each play](archive/tasks/play-marker-task-001-song-line-marker.md)
- [Song file time task 001 — Each song file write gets a new whole second](archive/tasks/song-file-time-task-001-whole-second-steps.md)
- [Watch events task 001 — The watcher reads each change of a drop file](archive/tasks/watch-events-task-001-each-change-counts.md)
- [Slot check task 001 — A script checks `INSTANCE` and the state folder of the slot text](archive/tasks/slot-check-task-001-instance-and-state-folder.md)
- [Publish order task 001 — The retry reads the queue, and a dropped payload stops the second send](archive/tasks/publish-order-task-001-retry-and-dropped-payload.md)
- [Publish order task 002 — A dropped track payload gives the dead block](archive/tasks/publish-order-task-002-dropped-track-gives-the-dead-block.md)
- [HLS picture task 001 — The station slot text puts the picture in the HLS stream](archive/tasks/hls-picture-task-001-station-slot-text.md)
- [Liquidsoap task 011 — The station producer asks the route service for a song file](archive/tasks/liquidsoap-task-011-song-route-lookup.md)
- [Liquidsoap task 012 — The station producer uses the picture file as the artwork fallback](archive/tasks/liquidsoap-task-012-embedded-picture.md)
- [Rust now-playing utility plan](archive/plans/rust-now-playing-utility-plan.md) — replace
  `mixxx-now-playing.py` with a Rust binary that emits V4V track metadata only
  while a V4V track is playing
- [MusicIndex live publisher plan](archive/plans/musicindex-live-publisher-plan.md) —
  standalone systemd service that watches a drop directory for now-playing
  metadata and publishes live value splits to a MusicIndex relay
- [Relay lease keepalive phase plan](archive/plans/relay-lease-keepalive.md) — the
  producer lock, the dead block and the keepalive for ADR 0005, and the order
  of work with `musicindex-live-relay` ADR 0002
- [Mixxx MIDI connector phase plan](archive/plans/mixxx-midi-connector.md) — the
  mapping, the connector in the producer and the package setup for ADR 0006
- [Rust now-playing task 001 — Crate scaffold and configuration resolution](archive/tasks/rust-now-playing-task-001-scaffold-and-config.md)
- [Rust now-playing task 002 — Mixxx history source and test harness](archive/tasks/rust-now-playing-task-002-history-source.md)
- [Rust now-playing task 003 — Tag reading and metadata rendering](archive/tasks/rust-now-playing-task-003-tag-reading.md)
- [Rust now-playing task 004 — Output sink and file lifecycle](archive/tasks/rust-now-playing-task-004-sink-and-lifecycle.md)
- [Rust now-playing task 005 — Expiry timer](archive/tasks/rust-now-playing-task-005-expiry-timer.md)
- [Rust now-playing task 006 — MusicIndex value-route resolution](archive/tasks/rust-now-playing-task-006-musicindex-resolution.md)
- [Live publisher task 001 — Crate scaffold, drop-file contract, and ADR](archive/tasks/musicindex-live-publisher-task-001-scaffold-and-contract.md)
- [Live publisher task 002 — Live value transform and payload assembly](archive/tasks/musicindex-live-publisher-task-002-live-value-transform.md)
- [Live publisher task 003 — Drop directory watcher and clear semantics](archive/tasks/musicindex-live-publisher-task-003-watcher-and-clear.md)
- [Live publisher task 004 — Configuration, targets, and token loading](archive/tasks/musicindex-live-publisher-task-004-config-and-targets.md)
- [Live publisher task 005 — Relay client and publish loop](archive/tasks/musicindex-live-publisher-task-005-relay-client.md)
- [Live publisher task 006 — Systemd deployment and producer alignment](archive/tasks/musicindex-live-publisher-task-006-deploy-and-alignment.md)
- [Audit fix task 001 — Safe atomic write in the producer sink](archive/tasks/audit-fix-task-001-sink-atomic-write.md)
- [Audit fix task 002 — Fresh `blockGuid` per track](archive/tasks/audit-fix-task-002-block-guid-per-track.md)
- [Audit fix task 003 — History query must not skip tracks without locations](archive/tasks/audit-fix-task-003-history-left-join.md)
- [Audit fix task 004 — Trust checks for the drop folder](archive/tasks/audit-fix-task-004-drop-dir-trust.md)
- [Audit fix task 005 — A fatal publish failure must not fail silently](archive/tasks/audit-fix-task-005-fatal-publish-exit.md)
- [Audit fix task 006 — Compensate for stream latency before publishing](archive/tasks/audit-fix-task-006-stream-delay-compensation.md)
- [Audit fix task 007 — Two config checks of the publisher](archive/tasks/audit-fix-task-007-publisher-config-checks.md)
- [Display task 009 — One display writer in `now-playing-drop`](archive/tasks/display-task-009-shared-display-writer.md)
- [Liquidsoap task 001 — The crate `now-playing-drop`](archive/tasks/liquidsoap-task-001-now-playing-drop-crate.md)
- [Liquidsoap task 002 — The producer `liquidsoap-now-playing`](archive/tasks/liquidsoap-task-002-producer.md)
- [Liquidsoap task 005 — A payable block needs the two GUIDs](archive/tasks/liquidsoap-task-005-both-guids.md)
- [Liquidsoap task 006 — The station producer pays each chapter song](archive/tasks/liquidsoap-task-006-chapter-pay.md)
- [Liquidsoap task 007 — The chapter route lookup and one route client](archive/tasks/liquidsoap-task-007-chapter-route-lookup.md)
- [Liquidsoap task 010 — The station producer writes the display state](archive/tasks/liquidsoap-task-010-station-display-state.md)
- [Mixxx task 008 — The shared tag reader with the podcast frames](archive/tasks/mixxx-task-008-shared-tag-reader.md)
- [Rust now-playing review checklist](archive/reviews/rust-now-playing-review-checklist.md)
- [Relay lease review checklist](archive/reviews/relay-lease-review-checklist.md)
- [Mixxx connector review checklist](archive/reviews/mixxx-connector-review-checklist.md)
- [Display path task 001 — The song file is never deleted](archive/tasks/display-path-task-001-song-file.md)
- [Display path task 002 — The display link and the display state](archive/tasks/display-path-task-002-display-link.md)
- [Display path task 003 — The producer display output](archive/tasks/display-path-task-003-producer-output.md)

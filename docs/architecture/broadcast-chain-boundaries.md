# Broadcast Chain Boundaries

This document says what this repository consumes, what it produces, and which
neighbor owns each contract. It is the local half of a map that four
repositories share. It states no rule. Each rule here has an owner record,
and the text names it.

The full chain map is in HitIt: `docs/architecture/broadcast-chain.md`.
`internal-map.md` in this folder shows the parts in this repository.

## Neighbors

| Neighbor | Repository | Relation |
|---|---|---|
| HitIt | `HitIt` | Writes the MusicIndex tags that the Mixxx producer reads. Controls the services of this repository. Reads relay snapshots and the show log. |
| `musicindex-live-relay` | `musicindex-live-relay` | Receives the payloads, the display states and the images that this service sends. Runs the keepalive route that renews its live lease (relay ADR 0002). |
| MusicIndex API | `musicindex` | The route service. The producers ask it for the payment routes and the funding links of a track. |
| Mixxx | external | The DJ player that `mixxx-now-playing` observes. See `mixxx-interfaces.md`. |
| Liquidsoap on AzuraCast | external | The station player. A slot text in `liquidsoap/` writes `state.json`, and `liquidsoap-now-playing` reads it (ADR 0041). |

This repository has no build dependency on HitIt and no build dependency on
`musicindex-live-relay`. Each contract below is a file format, an HTTP call
or a command-line interface. The crates that read tags and feeds come from
`musicindex-lib`.

## What This Repository Consumes

### Tags in the audio file

`mixxx-now-playing` reads the tags of the audio file through the crate
`musicindex-tags` of `musicindex-lib`. musicindex ADR 0101 owns the frame
names. The producer uses these `TXXX` frames:

- `Podcast Feed Guid`
- `Podcast Item Guid`
- `Podcast Image`
- `Podcast Value Routes`

HitIt writes those frames at download time. `Podcast Value Routes` holds a
JSON array that uses the `PaymentRoute` field names.

The producer asks the route service with the two GUIDs. The producer uses the
routes of the service first, and the routes of the file as the fallback.
A block pays its routes only when the drop file has a feed GUID and a track GUID (ADR
0024). Without the two GUIDs, the publisher sends the dead block (ADR 0029).

### The station state file

The slot text `liquidsoap/musicindex-state.liq` writes `state.json` one time
each second, with the schema `musicindex-liquidsoap-state/2`. It reads the
`podcast` keys of the Liquidsoap metadata: the two GUIDs, the value routes,
the image and the chapters. `liquidsoap-now-playing` reads that file (ADR
0041). This repository owns the state file and the slot text.

### The route service

The two producers send these requests to `https://api.musicindex.org`:

- `GET /v1/feeds/{feed_guid}/tracks/{item_guid}?include=payment_routes,source_links`
  gives the routes and the funding links of the track.
- `GET /v1/feeds/{feed_guid}?include=source_links` gives the funding links of
  the feed when the track has none (ADR 0044).

The `musicindex` repository owns these routes.

### The HitIt configuration file

`mixxx-now-playing` reads `music_dir` and `musicindex_endpoint` from
`~/.config/hitit/config.toml`, then from `~/.config/v4vmm/config.toml` (ADR
0018). The read is optional and read-only. For the music folder, the producer
uses a flag first, then `V4V_MUSIC_DIR`, then `music_dir`, then `~/V4Vmusic`.

## What This Repository Produces

### The drop file

The schema is `musicindex.nowplaying/3`. ADR 0002 defines the contract, ADR
0010 adds the album and `play_id`, and ADR 0014 adds version 3. This
repository owns the contract.

- `mixxx-now-playing` and `liquidsoap-now-playing` write version 3.
- The publisher reads version 3 only. It ignores each other version.
- Each producer reports each track that plays, payable or not. A track with no
  routes has an empty `value_routes` (ADR 0014).
- A change to the fields needs a new schema version.

### The display file

The schema is `musicindex.display/3`. A producer writes `display.json` and the
image files in the display folder of its instance (ADR 0008, ADR 0013, ADR
0039). The publisher reads them and sends the display state to the relay.

### The show log

The schema is `musicindex.showlog/1`, in daily JSON Lines files (ADR 0017).
This repository owns the contract.

- With `--state-dir`, the publisher writes
  `<state-dir>/showlog/showlog-YYYY-MM-DD.jsonl`.
- The top-level key `show_log = false` turns the log off for one instance.
- `observed_at` is the time at which this service reads the drop file.
- Each entry holds the published `value`.
- The art is a reference: a URL, or the SHA-256 of the image, and `play_id`.
  This service stores no image.
- A subsequent accepted entry for the same block replaces an earlier one.

The export of an episode from the log is a HitIt decision. No HitIt ADR for
the export exists.

### The live value payload

This service sends the direct Podcasting 2.0 live value payload to the relay.
It is the only sender in the chain (ADR 0014). The relay owns the wire format.

The relay separates two body forms by exact key match. A body with exactly the
keys `event_id` and `metadata` is the wrapped form. Any other body is a direct
payload. Listener apps read the direct form. AGENTS.md §Payment Safety restates
the rule that this service never makes the wrapped form.

The payload of a V4V track has `line`, `author` and `podcastName` (ADR 0010).
When no payable track plays, the payload is the dead block. It has one
destination that a payment cannot reach (ADR 0033).

### The requests to the relay

| Request | Purpose |
|---|---|
| `POST /v1/liveitems` | `provision` makes an event. |
| `POST /v1/liveitems/{event_id}/metadata` | Sends a payload, with `Listener-Delay-Secs` (ADR 0011, ADR 0037). |
| `GET /v1/liveitems/{event_id}/metadata` | Reads the snapshot before a keepalive. A payable block replaces a foreign dead block (ADR 0023). |
| `POST /v1/liveitems/{event_id}/keepalive` | Renews the live lease (ADR 0029). |
| `POST /v1/liveitems/{event_id}/display` | Sends a display state (ADR 0008, ADR 0039). |
| `PUT /v1/liveitems/{event_id}/artwork/{sha256}` | Sends a JPEG or PNG image (ADR 0008). |

The publisher sends each payload and each display state at once. The relay
applies the delay of `Listener-Delay-Secs` (ADR 0011). `musicindex-live-relay`
owns each route, each header and each key on the wire: ADR 0004 the delay
header, ADR 0005 `songLine` and `value`, ADR 0006 `album`, ADR 0013 `pubDate`
and `funding`.

## What Other Components Control Here

### Service control from HitIt

HitIt starts and stops these template units (ADR 0021, HitIt ADR 0111 and
HitIt ADR 0113):

- `musicindex-live-publisher@<instance>.service`
- `mixxx-now-playing@<instance>.service`
- `liquidsoap-now-playing@<instance>.service` on a station host (HitIt ADR
  0112)

HitIt uses `systemctl --user` on the local host, and the same commands through
`ssh` on a remote host. The unit files in `systemd/` stay in this repository.
HitIt does not write them.

`StartLimitBurst=5` in the publisher unit means that a wrong token puts the
unit in the `failed` state. A control surface must show that state and offer a
reset. A start command does nothing while a unit is failed.

### Configuration

This repository owns each `config.toml` and the setup rules in
`scripts/setup-mixxx-musicindex.sh`. No other component writes those files.

HitIt reads the file to show its content. Each change from HitIt runs
`musicindex-live-publisher provision`, `musicindex-live-publisher target` or
`setup-mixxx-musicindex`. A control surface uses the exit codes and the output
of these commands, so keep the command-line interface stable.

## Known Limits

- An ordinary relay event is in memory only. A relay restart deletes it. The
  relay also deletes it after an idle time. The default is 24 hours. A
  configured `event_id` of this class can stop with no change on this side.
- A reserved relay event stays after a restart and after the idle time (relay
  ADR 0001). Only the relay operator makes one. After a relay restart, it has
  no snapshot until the next publish.
- The relay gives a broadcaster token one time only.
- The drop-file contract has no pause state. A producer reports play or stop.
- This service has no remote control API. Remote control uses `ssh`.

## Decisions Without An Implementation

- ADR 0009 (Accepted): this repository owns the song line that `butt` sends.
  A tagger writes track metadata into the HLS stream. No implementation
  exists.
- ADR 0046 (Proposed): the Mixxx producer changes the ICY title at each play.
  If the operator accepts it, the Mixxx path needs no tagger.
- ADR 0015 (Accepted): HitIt starts a talk break or a live set through
  `segment` commands. It needs a HitIt ADR first.
- ADR 0036 (Accepted): the HLS stream carries the picture one time for each
  song.

## References

- `docs/adr/0002-nowplaying-drop-file-contract.md`
- `docs/adr/0011-relay-applies-stream-delay.md`
- `docs/adr/0014-one-assembler-and-track-reporting.md`
- `docs/adr/0017-show-log.md`
- `docs/adr/0041-the-station-producer.md`
- `docs/runbooks/musicindex-live-publisher-configuration.md`
- HitIt: `docs/architecture/broadcast-chain.md`
- HitIt: `docs/adr/0113-broadcast-control-surface.md`
- `musicindex-live-relay`: `README.md` and `docs/interoperability.md`

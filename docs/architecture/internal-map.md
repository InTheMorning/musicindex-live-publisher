# Internal Map

This document is advisory. It states no rule. It shows the crates, the
processes, the files and the threads of this repository, and the file that
holds each part. `broadcast-chain-boundaries.md` gives the contracts with the
neighbors.

Use this map to find a file. The code is the authority. If the map and the
code are different, correct the map.

## The Chain In This Repository

```text
 Mixxx                      AzuraCast Liquidsoap
   | history DB, MIDI         | slot text liquidsoap/musicindex-state.liq
   v                          v
 mixxx-now-playing          state.json
   |                          |
   |                        liquidsoap-now-playing
   |                          |
   +------------+-------------+
                | route service lookup (api.musicindex.org)
                v
   <runtime>/musicindex-live-publisher/<instance>/
     nowplaying/<target>.json    drop file, musicindex.nowplaying/3
     nowplaying/.producer.lock   the producer holds it while it runs
     display/display.json        display file, musicindex.display/3
     display/<sha256>.jpg|png    image of the play
                |
                v
   musicindex-live-publisher@<instance>
     |-- payloads, keepalive ---------> relay  /metadata, /keepalive
     |-- display states, images ------> relay  /display, /artwork
     '-- show log --> <state>/musicindex-live-publisher/<instance>/showlog/
```

`<runtime>` is `$XDG_RUNTIME_DIR`. `<state>` is the systemd state folder of
the user, `~/.local/state`.

## Crates

The workspace has seven crates. `cargo test --workspace` tests all of them.

| Crate | Type | Function | Workspace dependencies |
|---|---|---|---|
| root (`src/`) | binary and library | `musicindex-live-publisher`. Reads the drop files and the display files, and sends to the relay. Writes the show value file (ADR 0052). | `display-keys`, `bounded-read`, `now-playing-drop` |
| `mixxx-now-playing` | binary and library | The Mixxx producer. | `now-playing-drop`, `display-keys` |
| `liquidsoap-now-playing` | binary and library | The station producer (ADR 0041). | `now-playing-drop`, `display-keys`, `bounded-read` |
| `now-playing-drop` | library | The parts that the two producers share. | `display-keys`, `bounded-read` |
| `display-keys` | library | Checks `pubDate` and the `funding` links (ADR 0042, ADR 0043). | none |
| `bounded-read` | library | Reads a regular file with no link, and an HTTP response body, with a byte limit (ADR 0050). | none |
| `station-import` | binary and library | Makes the song and episode files for the AzuraCast SFTP account (musicindex ADR 0092). | none. It uses `musicindex-lib`. |

## The Publisher

### Modules

| Module | Function |
|---|---|
| `src/main.rs` | The command line, the startup, the watch loop and the producer liveness. |
| `src/config.rs` | `config.toml`, the token files, `target add` and `target remove`, the event check between instances (ADR 0016), the listener delay (ADR 0037). |
| `src/dropfile.rs` | Reads `musicindex.nowplaying/3`. |
| `src/watcher.rs` | Filters and groups the drop events. Selects a track block or the dead block. Keeps or changes the `blockGuid`. |
| `src/livevalue.rs` | Makes the track payload and the dead block. Writes each split as a decimal string. |
| `src/display.rs` | Reads `display.json` and the images. Makes the display body. |
| `src/relay.rs` | The HTTP client, the payload worker, the keepalive, the display worker and the retries. |
| `src/liveness.rs` | Tests `.producer.lock` and does not make it. |
| `src/showlog.rs` | Adds lines to the show log and deletes the expired daily files. |

### Threads

| Thread | Work | Input |
|---|---|---|
| Main loop | Gets the file events from `notify`. Tests the producer lock at each drop event, and one time each second with no event. | A `notify` channel |
| Payload worker | One thread for each target, `relay-publisher-<name>`. Sends the payloads and does the keepalive when its channel has no command. | `Publish`, `Producer` and `PayloadImage` commands |
| Display worker | One thread for all display targets. Keeps the newest state of each target, sends the image, then sends the state. | Display commands |

The show log has no thread. A caller adds a line through a mutex.

### One Publish

1. A producer writes `<target>.json`. `notify` gives the event to the main
   loop.
2. If the producer lock is free, the main loop ignores the event.
3. The watcher reads the file. The `target` field selects the target.
4. A track with a feed GUID and a track GUID gets a track block. Each other
   track gets the dead block (ADR 0024, ADR 0029).
5. The same track keeps its `blockGuid`. A new track gets a new `blockGuid`.
6. The watcher ignores a payload that is the same as the last payload.
7. The payload goes to the payload worker of the target.
8. If the drop file has no image URL, the worker waits at most 2 seconds for
   the image of the display path (ADR 0034).
9. The worker sends `POST /metadata` with `Listener-Delay-Secs`.
10. The worker gives the accepted block to the display worker. The display
    state of the same play then gets `value` (ADR 0039).

A retry uses backoff from 250 ms to 30 s. A newer payload replaces a payload
that waits for a retry.

### Failures

| Condition | Result |
|---|---|
| The producer stops | The lock is free. The publisher sends the dead block and stops the keepalive (ADR 0029). |
| The relay drops a track block | The worker sends the dead block (publish order task 002). |
| The relay drops the dead block while it holds a track block | The keepalive stops. |
| A keepalive gets `409` | The worker sends the block again, and the display state again. |
| A foreign dead block replaces a payable block | The worker sends its block again before the keepalive (ADR 0023). |
| A wrong token | The worker records a fatal error. The service exits, and systemd stops it after 5 starts. |

## The Mixxx Producer

| Module | Function |
|---|---|
| `main.rs` | The producer loop, the signals, the file writes and the display writes. |
| `cli.rs` | The flags and `command fade-now` (ADR 0007). |
| `config.rs` | The paths, the instance and the HitIt configuration (ADR 0018). |
| `history.rs` | Reads the newest row of the Mixxx history, read-only. |
| `classify.rs` | Tells if a file is in the V4V music folder. |
| `musicindex.rs` | Gets the routes and the funding links from the route service, with the file tags as the fallback. |
| `render.rs` | Makes the song line and the drop file version 3. |
| `display.rs` | Gets the image of the file. |
| `expiry.rs` | The time limit of a play in the history-only mode. |
| `lock.rs` | One Mixxx producer on the host (ADR 0021). |
| `connector/` | The MIDI connector: the device, the MIDI messages, the deck state, the link between a history row and a deck, and the commands (ADR 0006). |

The history row gives the track. The connector gives the deck state only. The
link puts the row on the loudest deck that plays. A stop of the linked deck
removes the drop file. Without the connector, a play ends at its time limit:
the duration, at most 600 s, plus 5 s. With no duration, the limit is 600 s.

`mixxx/MusicIndex-V4V-Connector.js` and its XML file are the Mixxx mapping.
They use MIDI channel 16.

## The Station Producer

| Module | Function |
|---|---|
| `main.rs` | Reads `state.json` each 500 ms. |
| `state.rs` | The state formats 1 and 2. |
| `chapters.rs` | Selects the chapter or the gap that plays (ADR 0045). |
| `lookup.rs` | Asks the route service in sequence. Tries again after 30 s. |
| `lib.rs` | The freshness of the state, the lock, the drop file, the image and the display file. |

A state file is fresh for 5 s after a change of `written`. A missing, stale or
unknown state, or `live = true`, removes the drop file and releases the lock.
A live DJ then has the event (ADR 0023).

## Shared Producer Parts

`now-playing-drop` holds the parts that the two producers use:

| Module | Function |
|---|---|
| `lib.rs` | `Version3DropFile`. `MediumGroup`, `group_field` and `group_from_field` for the drop file field `group`. |
| `instance.rs` | Reads the target of one instance and makes its paths. |
| `lock.rs` | `.producer.lock`, with a wait of at most 2 s (ADR 0016). |
| `sink.rs` | Writes to a temporary file, then renames. Does not write the same content again. |
| `show_value.rs` | Reads, checks and encodes `show-value.json` (ADR 0052). The publisher and the Mixxx producer use the same parser. |
| `display.rs` | Writes `display.json` and keeps the current and the last image. |
| `picture.rs` | Selects and makes smaller the image of the file or of the URL. |
| `route_service.rs` | The requests to the route service. |
| `merge.rs` | Puts the episode routes and the chapter routes together. |

## Operator Entry Points

| Path | Function |
|---|---|
| `systemd/musicindex-live-publisher@.service` | The publisher of one instance, with `--state-dir`. |
| `systemd/mixxx-now-playing@.service` | The Mixxx producer of one instance (ADR 0021). |
| `systemd/liquidsoap-now-playing@.service` | The station producer of one instance. |
| `systemd/musicindex-live-publisher.service` | The unit with no instance. It has no `--state-dir`, so it writes no show log. |
| `scripts/setup-mixxx-musicindex.sh` | Makes an event or uses one, writes the configuration of an instance, and starts the units. |
| `scripts/make-station-bundle.sh` | Makes the station bundle: static binaries, units, the slot text and documents. |
| `scripts/check-slot-boundaries.sh` | Tests the segment rule of the slot text (ADR 0045). |
| `scripts/hls_id3_dump.py` | Shows the ID3 frames of an HLS stream. |
| `packaging/arch/PKGBUILD` | The Arch package: the publisher, the Mixxx producer and the setup script. |
| `Cargo.toml` `[package.metadata.deb]` | The `.deb`: the publisher, the two producers and the four units (ADR 0019). |
| `Dockerfile` | An image with the publisher only (ADR 0019). |

No package holds `station-import`. The station bundle holds it.

## Tests

| File | Area |
|---|---|
| `tests/golden.rs` | Payloads against `tests/fixtures/`. |
| `tests/watcher.rs` | Drop events and block selection. |
| `tests/relay.rs` | The payload worker and the keepalive with a stub relay. |
| `tests/display.rs` | The display path and the second send (ADR 0034). |
| `tests/liveness.rs` | The producer lock and the dead block. |
| `tests/showlog.rs` | The show log. |
| `tests/config.rs`, `tests/provision.rs` | The configuration and `provision`. |
| `tests/units.rs`, `tests/setup_helper.rs` | The units and the setup script. |
| `tests/adr_guard.rs` | The ADR link guard. |
| `mixxx/tests/` | The Mixxx mapping script, with `node --test`. |

Each producer crate also has tests in its own `tests/` folder.

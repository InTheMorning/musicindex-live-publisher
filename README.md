# MusicIndex Live Publisher

This repository contains four Rust binaries. They tell a MusicIndex live relay
which track plays now, so that a listener app can pay the artist of that track.

- `musicindex-live-publisher` is a headless service. It reads the
  `musicindex.nowplaying/3` drop files of a producer and sends Podcasting 2.0
  live value payloads to a MusicIndex live relay.
- `mixxx-now-playing` is the producer for Mixxx. It reads the Mixxx history
  database and writes the song line for `butt`. It also writes a drop file for
  each track that plays, V4V or not (ADR 0014).
- `liquidsoap-now-playing` is the producer for an AzuraCast or Liquidsoap
  station (ADR 0041). It reads the `state.json` file that the station slot
  text writes.
- `station-import` makes the song and episode files of a station, with their
  MusicIndex tags.

A **drop file** is the JSON file that a producer writes for the publisher.
This is a project term. ADR 0002 and ADR 0014 own its contract.

A producer writes each drop file to a temporary file, then renames it. A drop
file that exists means that a track plays. The producer removes the file when
no track plays. An empty `value_routes` means that the track is not payable,
for example a track that is not V4V. For a missing file and for a track that
is not payable, the publisher sends the dead block. Thus a boost does not go
to the artist of the last track.

The **dead block** is the payload that pays nobody. This is a project term.
A payment to its one destination fails (ADR 0029, ADR 0033).
Each target can set the title and the image of the dead block. No setting
changes its model or its destination.

## Which Document To Read

| You want to | Read |
|---|---|
| Publish the tracks of a Mixxx DJ set from an Arch computer | [Arch package runbook](docs/runbooks/musicindex-live-publisher-arch-package.md) |
| Install from source, rehearse against a local relay, or replace a revoked token | [Deployment runbook](docs/runbooks/musicindex-live-publisher-deploy.md) |
| Prepare an AzuraCast or Liquidsoap station | [Producer tutorial](docs/runbooks/musicindex-producer-tutorial.md), then the [AzuraCast host runbook](docs/runbooks/liquidsoap-now-playing-azuracast.md) |
| Make the song and episode files of a station | [AzuraCast host runbook, section "Import Songs And Episodes"](docs/runbooks/liquidsoap-now-playing-azuracast.md#import-songs-and-episodes) |
| Find a configuration key, a command or a flag | [Configuration runbook](docs/runbooks/musicindex-live-publisher-configuration.md) |
| Let a live DJ take over the event of a station | [Producer tutorial, section "DJ Takeover"](docs/runbooks/musicindex-producer-tutorial.md#dj-takeover) |
| Change the code | `AGENTS.md`, then [the documentation index](docs/README.md) |

The ADRs in `docs/adr/` own each rule. The runbooks and this README are
advisory. They give the rules again and name the ADR that owns each rule.

## How One Play Reaches A Listener

These diagrams show the present model. The ADRs named in each diagram own
the rules. The diagrams make no rule.

### The Components

For each play, a producer writes a drop file. When its target has
`display_dir`, it also writes `display.json`. The publisher sends the value
and the display state to the relay as separate requests. The relay keeps them in
two stores and gives them to listeners on separate routes.

```mermaid
flowchart LR
  subgraph Sources["Audio sources"]
    LS["Liquidsoap slot text<br/>(AzuraCast station)"]
    MX["Mixxx and butt"]
  end
  subgraph Producers
    LNP["liquidsoap-now-playing"]
    MNP["mixxx-now-playing"]
  end
  RS["Route service<br/>api.musicindex.org"]
  PUB["musicindex-live-publisher"]
  subgraph Relay["musicindex-live-relay"]
    VS["Value store"]
    DS["Display store"]
    IS["Image store"]
  end
  AUDIO["Audio stream<br/>MP3 with ICY title<br/>HLS with ID3 frames"]
  PA["Podcasting 2.0 apps<br/>such as v4vmusic.com"]
  RB["Rainbrook iOS<br/>relay source"]

  LS -- "state.json" --> LNP
  MX -- "history database" --> MNP
  LNP -- "routes lookup" --> RS
  MNP -- "routes lookup" --> RS
  LNP -- "drop file and display.json" --> PUB
  MNP -- "drop file and display.json" --> PUB
  PUB -- "PUT /artwork" --> IS
  PUB -- "POST /display" --> DS
  PUB -- "POST /metadata and /keepalive" --> VS
  LS --> AUDIO
  MX --> AUDIO
  VS -- "Socket.IO remoteValue<br/>listener timeline" --> PA
  VS -- "SSE /events and GET /metadata<br/>instant timeline" --> RB
  DS -- "SSE /display/events and GET /display<br/>instant timeline" --> RB
  IS -- "GET /artwork" --> RB
  AUDIO --> PA
  AUDIO --> RB
```

- The drop file is `musicindex.nowplaying/3` and gives the value (ADR 0010).
  `display.json` is `musicindex.display/3` and gives the display state
  (ADR 0013, ADR 0039).
- The listener timeline is late by the delay that the publisher sends in
  `Listener-Delay-Secs` (ADR 0011, relay ADR 0004). The display routes are
  always instant.
- The station slot text writes a `musicindex.hls/2` frame with the `playId` of
  each segment into the HLS stream (ADR 0038, ADR 0045). The `playId` of a
  jingle frame is `null`.
- The diagram shows the routes of the play path only. Other clients read other
  routes. Rainbrook iOS can also use Socket.IO as its only source, and then
  it gets the display and the value from one payload (Rainbrook ADR 0032).

### The Requests For One Play

This sequence is for the station producer, a target with `display_dir`, and
a drop file with no image URL. The station producer writes the drop file
first and `display.json` second, but the publisher does not depend on that
sequence (ADR 0039). A listener app can get the display state two times and
the payload two or more times for one play.

```mermaid
sequenceDiagram
  participant P as Producer
  participant W as Publisher
  participant R as Relay
  participant L as Listener app

  P->>W: drop file (play_id A, routes)
  P->>W: display.json (play_id A, picture)
  Note over W: The payload waits at most 2 s<br/>for the display state (ADR 0034)
  W->>R: PUT /artwork/{sha256}
  W->>R: POST /display (no value)
  R-->>L: display state, no value
  W->>R: POST /metadata (blockGuid B, image is the relay copy)
  R-->>L: payload (SSE at once, Socket.IO after the delay)
  W->>R: POST /display (value: eventGuid, blockGuid B)
  R-->>L: display state with value
  opt The picture came after the 2 s wait
    W->>R: POST /metadata again, same blockGuid, with image
    R-->>L: payload again
  end
  opt The routes lookup answers late (ADR 0041)
    P->>W: drop file again (play_id A, new routes)
    W->>R: POST /metadata (new routes)
    R-->>L: payload again
  end
  loop While the producer holds its lock
    W->>R: POST /keepalive (ADR 0029)
  end
```

- When the drop file has an image URL, the payload does not wait. The display
  state and the payload then go out in any sequence. The display state goes
  out a second time only when it went first.
- A change from the dead block to a track block gets a new `blockGuid`. A
  route change of the same track keeps the `blockGuid` (`src/watcher.rs`).
- After a lease end, a keepalive gets `409`. The publisher then sends the last
  payload again, and the display worker sends the last display state again
  (`src/relay.rs`).
- A target with no `display_dir` sends no display state and uploads no
  picture. Its payload does not wait. The payload can carry the image URL of
  the drop file (ADR 0034).

### The Value Block Of Each Producer State

The producer lock decides first, then the drop file (ADR 0029 §Publisher
Behavior). The publisher sends a track block only when the play is payable.
Each other state gives the dead block. The dead block has one destination that
a payment cannot reach (ADR 0033).

```mermaid
flowchart TD
  LOCK{"Producer lock"}
  LOCK -- "free or missing:<br/>producer stop, live state,<br/>stale state" --> ONCE["Dead block one time<br/>no keepalive"]
  LOCK -- "held" --> D{"Drop file of the target"}
  D -- "absent" --> DEAD["Dead block<br/>one unreachable destination"]
  D -- "replaced by an unusable file" --> DEAD
  D -- "empty value_routes:<br/>jingle, track that is not V4V" --> DEAD
  D -- "routes without a feed GUID<br/>and a track GUID" --> DEAD
  D -- "routes, feed GUID and track GUID" --> TRACK["Track block<br/>the routes of the song"]
  DEAD --> K["Keepalive"]
  TRACK --> K
```

- A first file that the publisher cannot use replaces no block, so it gives
  no payload (ADR 0029).
- At a jingle, the station producer keeps the previous song in `display.json`
  with `play_id` `null`. Thus the display state has no `value` during the
  jingle (ADR 0039, ADR 0041).
- A live DJ can take over the event of a station (ADR 0023). At a keepalive,
  a publisher sends its block again only over a dead block of a different
  sender. It never does this over a payable block of a different sender.

### How A Listener App Joins The Two Parts

The relay does not join the display state and the payload. Each app does it.
This diagram shows Rainbrook iOS on HLS. Rainbrook ADR 0030 and ADR 0036 own
these rules.

```mermaid
flowchart TD
  DE["Display state from<br/>SSE /display/events"] --> HOLD["Hold the state<br/>by playId"]
  FR["HLS frame musicindex.hls/2"] --> P{"playId of the frame"}
  P -- "null, or no frame<br/>in the stream" --> ICY["ICY title rule<br/>Rainbrook ADR 0011"]
  P -- "names a held state" --> SHOW["Show the track"]
  P -- "names no held state" --> NONE["No change. A state that<br/>arrives later is shown at once"]
  HOLD --> P
  ICY --> SHOW
  VE["Payloads from SSE /events"] --> BP["BoostPairing<br/>keeps 8 payloads"]
  SHOW --> M{"Track has value?"}
  BP --> M
  M -- "yes" --> G{"Payable payload with<br/>the same blockGuid?"}
  G -- "yes" --> BOOST["Boost pays that payload"]
  G -- "no" --> NOBOOST["No boost target"]
  M -- "no" --> TEXT{"Payable payload with the<br/>same song line or title?"}
  TEXT -- "yes" --> BOOST
  TEXT -- "no" --> NOBOOST
```

- A manual boost has no target while the listener hears the dead block, or
  after the value block of the track ends (Rainbrook ADR 0036).
- A Podcasting 2.0 app reads only Socket.IO `remoteValue`. It gets the value
  after the listener delay and joins nothing.

## Configuration

The publisher reads one TOML file for each instance. An **instance** is one
publisher and one producer that run together for one show or one station
(ADR 0016). The packaged Mixxx setup uses the instance `mixxx`. Its
configuration file is:

```text
~/.config/musicindex-live-publisher/mixxx/config.toml
```

Without `--config`, the publisher reads
`/etc/musicindex-live-publisher/config.toml`.

This is an example for `musicindex-live-publisher@mixxx.service`:

```toml
# The unit gives --watch-dir with the same path, and that value applies.
watch_dir = "/run/user/1000/musicindex-live-publisher/mixxx/nowplaying"
endpoint = "https://api.musicindex.org"

[[target]]
name = "default"
event_id = "replace-with-provisioned-event-guid"
token_file = "~/.config/musicindex-live-publisher/mixxx/tokens/default.token"
```

Top-level keys:

- `watch_dir`: the directory where the producer writes its drop files.
- `endpoint`: the base URL of the relay.
- `show_log`: turns the show log on or off for this instance (ADR 0017). The
  default is `true`.
- `show_log_retention_days`: the retention of the show log, in days
  (ADR 0017). The default is `365`. The value must be `1` or more.

Keys of each `[[target]]`:

- `name`: the target name that the producer writes in its drop file.
  `mixxx-now-playing` uses `default`.
- `event_id`: the GUID of the live item that the relay provisioned. Replace
  the example value before you start the service.
- `token_file`: the path of the broadcaster token. Keep one private token
  file for each target, usually in
  `~/.config/musicindex-live-publisher/<instance>/tokens/`.
- `stream_delay_secs`: the delay, in seconds, of the Socket.IO timeline of a
  podcast app (relay ADR 0004). The publisher sends the delay with each
  publish, and the relay applies it (ADR 0011). The default is `0`.
- `icecast_burst_bytes` and `stream_bitrate_kbps`: the publisher calculates
  the delay from these two values. Use them or `stream_delay_secs` (ADR 0037).
- `display_dir`: the directory of `display.json`. With this key, the
  publisher sends the display state and the picture of each track (ADR 0008).
- `dead_block_title` and `dead_block_image`: the title and the image of the
  dead block of this target (ADR 0029).

The [configuration runbook](docs/runbooks/musicindex-live-publisher-configuration.md)
gives each key with its validation, how to measure the stream delay, and
each producer setting.

## Show Log

ADR 0017 owns the show log contract. With `--state-dir`, the publisher writes
an append-only log of the show to
`<state_dir>/showlog/showlog-YYYY-MM-DD.jsonl`, one file for each UTC day.
The packaged unit sets `--state-dir` and a systemd `StateDirectory`.

The key `show_log = false` turns the log off for one instance, also with
`--state-dir`. The files that exist stay until the operator removes them.

The log holds the artist and the title of each track that the operator
played. A reader keeps the log for `show_log_retention_days` days. The log
has three kinds of entry:

- `track`: one entry each time the publisher tries to publish a track,
  payable or not.
- `clear`: one entry each time the publisher tries to publish with no track.
- `display`: one entry for each display state that the publisher sends.

ADR 0017 gives the schema of each entry. The configuration runbook gives the
location of the log for each instance.

## Provisioning

For Mixxx, use the setup helper. It provisions the live item at MusicIndex,
writes the configuration and starts the services:

```bash
setup-mixxx-musicindex
```

The helper requires the V4V MIDI card of ADR 0006. The card exists after the
package install and a reboot. Add `--display` to write `display_dir` into the
configuration. See the
[configuration runbook, section "MIDI Connector"](docs/runbooks/musicindex-live-publisher-configuration.md#midi-connector).

In Mixxx, open Preferences, then Library, and set "Track duplicate distance"
to 0. Without this setting, a track that plays again in the next six tracks pays
nobody. See
[Mixxx History Setup](docs/runbooks/musicindex-live-publisher-configuration.md#mixxx-history-setup).

The helper writes no unit file. The package installs the template units
`musicindex-live-publisher@.service` and `mixxx-now-playing@.service`. The
helper enables and starts them for the instance `mixxx` (ADR 0021). A
computer that has the units of an earlier helper needs one migration. See the
package runbook, section "Upgrade".

You can also provision manually. This command makes a live item and writes
the one-time broadcaster token to the token file:

```bash
musicindex-live-publisher provision \
  --endpoint https://api.musicindex.org \
  --target default \
  --token-file ~/.config/musicindex-live-publisher/mixxx/tokens/default.token
```

The command prints the `[[target]]` stanza for the configuration file. Use
`--json` when a different application calls this command. The JSON object
contains the path of the token file. It never contains the token (ADR 0004).

These commands change and show the target list. They keep the token as a file
path and never print the token:

```bash
musicindex-live-publisher target add \
  --config ~/.config/musicindex-live-publisher/mixxx/config.toml \
  --name late-night \
  --event-id "$EVENT_ID" \
  --token-file ~/.config/musicindex-live-publisher/mixxx/tokens/late-night.token

musicindex-live-publisher target list \
  --config ~/.config/musicindex-live-publisher/mixxx/config.toml \
  --json

musicindex-live-publisher target remove \
  --config ~/.config/musicindex-live-publisher/mixxx/config.toml \
  --name late-night

musicindex-live-publisher config show \
  --config ~/.config/musicindex-live-publisher/mixxx/config.toml \
  --json

musicindex-live-publisher --version
```

Use `--replace` with `target add` to replace a target stanza that exists.
`config show --json` gives the loaded configuration, the target names, the
event IDs, the paths of the token files and the stream delays. It never
prints a token.

For one more event, provision again with a different `--target` value and a
different token file. Then add one more `[[target]]` stanza. If you lose a
token, provision a new live item and replace the stanza of that target. Then
publish the new `event_id` where listeners find the live value block.

### Give A Guest DJ Access

Do not give a guest DJ the token of your event. Issue a grant (ADR 0051).
The relay must have relay ADR 0017. api.musicindex.org has it.

```bash
musicindex-live-publisher grant issue --config ~/.config/musicindex-live-publisher/mixxx/config.toml --target default --label "DJ Sam, Friday" --expires 4h --out ~/dj-grants/sam.token
```

Send the token file to the DJ through a private path. The DJ uses it as a
usual token file. At the end of the set, revoke the grant:

```bash
musicindex-live-publisher grant list --config ~/.config/musicindex-live-publisher/mixxx/config.toml --target default
musicindex-live-publisher grant revoke --config ~/.config/musicindex-live-publisher/mixxx/config.toml --target default --grant GRANT_ID
```

At a revoke or at the end time, the relay replaces a block of the DJ with
the dead block of your target. The publisher of the DJ then stops. Only a
reserved event has grants. The
[configuration runbook](docs/runbooks/musicindex-live-publisher-configuration.md)
gives each flag, the JSON output and the exit codes. The
[producer tutorial](docs/runbooks/musicindex-producer-tutorial.md) gives the
steps for a station with a live DJ.

## Arch Package

On Arch Linux, use the `PKGBUILD` of this repository. It builds the newest
commit of `master` from GitHub, not your working tree:

```bash
cd packaging/arch
makepkg -Csi
```

The package installs the publisher, the Mixxx producer, the setup helper,
the units and the MIDI card files. It does not install
`liquidsoap-now-playing` or `station-import`. A station gets these two
binaries from the bundle of `scripts/make-station-bundle.sh`.

The [Arch package runbook](docs/runbooks/musicindex-live-publisher-arch-package.md)
gives the build, install, upgrade and removal steps.

## Systemd

The package installs two template units. Each instance has the units
`musicindex-live-publisher@<instance>.service` and
`mixxx-now-playing@<instance>.service`. The instance reads its configuration
from `~/.config/musicindex-live-publisher/<instance>/config.toml`. The
publisher unit uses `PrivateTmp=true`. Thus a producer must write to
`$XDG_RUNTIME_DIR/musicindex-live-publisher/<instance>/nowplaying`, not to
`/tmp`.

A station uses the template unit `liquidsoap-now-playing@<instance>.service`.
It does not use the Mixxx producer (ADR 0041).

Only one Mixxx producer runs at a time. A second producer exits with status 3,
and systemd does not start it again (ADR 0021 §One Mixxx Producer At A Time).
To change the instance, stop the producer of the first instance. Then start
the producer of the second instance.

Do a dry run in the foreground before you enable the units:

```bash
musicindex-live-publisher \
  --config ~/.config/musicindex-live-publisher/mixxx/config.toml \
  --watch-dir "$XDG_RUNTIME_DIR/musicindex-live-publisher/mixxx/nowplaying" \
  --dry-run \
  --verbose
```

The [deployment runbook](docs/runbooks/musicindex-live-publisher-deploy.md)
gives the full install and verification steps.

## Payload Shape

The publisher sends a direct live value payload for each payable track. This
is an example:

```json
{
  "title": "Able and The Wolf - Makin' Beans",
  "image": "https://example.com/album-art.jpg",
  "description": "",
  "type": "music",
  "startTime": 0,
  "duration": 187.326,
  "eventGuid": "1873a383-d918-44e1-b6ff-c3598189dab6",
  "blockGuid": "477583d6-747d-40eb-a927-ee5d9622ebe8",
  "feedGuid": "acddbb03-064b-5098-87ca-9b146beb12e8",
  "itemGuid": "c7003607-233e-40e8-b2fa-6465127d0076",
  "line": ["Stay Awhile", "Able and The Wolf"],
  "author": "Able and The Wolf",
  "podcastName": "Stay Awhile",
  "value": {
    "model": { "type": "lightning", "method": "keysend" },
    "destinations": [
      {
        "type": "node",
        "name": "Artist Node",
        "address": "0368fed1c2fc35...",
        "split": "100"
      }
    ]
  }
}
```

- `title` is "artist - title" (ADR 0029). The display state keeps the song
  as its `title`.
- `split` is a decimal string, never a number.
- `line` is `[album, artist]`, the form that the model server sends. When the
  drop file has no album, `line` is `[title, artist]` (ADR 0010).
- `author` is the artist (ADR 0010).
- `podcastName` is the album. When the drop file has no album, the payload has
  no `podcastName` (ADR 0010).
- The payload has no `link` (ADR 0010).

The dead block has no `line`, `author` or `podcastName`. ADR 0029 and
ADR 0033 own its shape.

## Repository Layout

```text
.
|-- src/                     # the publisher crate
|-- mixxx-now-playing/       # the Mixxx producer crate
|-- liquidsoap-now-playing/  # the station producer crate
|-- station-import/          # the crate that makes the station files
|-- now-playing-drop/        # the drop file types that the producers share
|-- display-keys/            # the keys of display.json
|-- bounded-read/            # the byte limits of ADR 0050
|-- liquidsoap/              # the reference slot text of a station
|-- mixxx/                   # the Mixxx controller mapping
|-- scripts/                 # the setup helper and the check scripts
|-- systemd/                 # the user units
|-- packaging/               # the Arch package and the MIDI card files
`-- docs/                    # ADRs, plans, runbooks, tasks and reviews
```

`docs/architecture/internal-map.md` gives the threads, the files and the flow
of one publish.

## Related Projects

| Component | Repository | Role |
|---|---|---|
| HitIt | `HitIt` | Writes the MusicIndex tags that this chain reads. Registers live items. Starts and stops these services. Shows the status. Sends no payloads. |
| `musicindex-live-relay` | `musicindex-live-relay` | Receives the payloads of this service and gives them to listener apps. |
| Studio | `musicindex-studio` | The only writer of a feed. The publisher makes no Studio call (ADR 0049). |

This repository has no build dependency on these projects. The contracts are
the drop file, the relay HTTP API, the tags of the audio files and the systemd
units. This service is the only sender of payloads.

`docs/architecture/broadcast-chain-boundaries.md` gives each boundary.
`HitIt/docs/architecture/broadcast-chain.md` gives the full chain.

# MusicIndex Live Publisher Configuration

## Purpose

List the configuration files, service flags, producer flags, and TOML fields
used by the Mixxx now-playing to MusicIndex live value pipeline.

## Runtime Files

Publisher config:

```text
~/.config/musicindex-live-publisher/mixxx/config.toml
```

Publisher tokens:

```text
~/.config/musicindex-live-publisher/mixxx/tokens/<target>.token
```

Producer config:

```text
~/.config/hitit/config.toml
```

Drop directory under the packaged systemd user units:

```text
$XDG_RUNTIME_DIR/musicindex-live-publisher/mixxx/nowplaying
```

OBS text output:

```text
$XDG_RUNTIME_DIR/musicindex-live-publisher/mixxx/nowplaying/now-playing.txt
```

## Publisher TOML

Example:

```toml
watch_dir = "/run/user/1000/musicindex-live-publisher/mixxx/nowplaying"
endpoint = "https://api.musicindex.org"

[[target]]
name = "default"
event_id = "replace-with-provisioned-event-guid"
token_file = "~/.config/musicindex-live-publisher/mixxx/tokens/default.token"

# The publisher uses the dead block while idle or non-V4V (ADR 0029).
# Only its title and its image are settings: dead_block_title, dead_block_image.
```

Required top-level fields:

- `watch_dir`: directory watched for final `*.json` drop files. The packaged
  publisher unit overrides this with `--watch-dir %t/...`.
- `endpoint`: relay base URL, for example `https://api.musicindex.org`.
- `[[target]]`: one or more publish targets.

Optional top-level fields:

- `show_log_retention_days`: the retention of the show log, in days (ADR
  0017). Defaults to `365`. The value must be an integer of `1` or more. A
  value of `0` or less is a load error that names the key. See "Show Log"
  below.
- `show_log`: turns the show log on or off for this instance (ADR 0017).
  Defaults to `true`. A value that is not a boolean is a load error that
  names the key. See "Show Log" below.

Required target fields:

- `name`: target name matched against the producer JSON `target` field.
  `mixxx-now-playing` defaults to `default`.
- `event_id`: live item event GUID returned by provisioning. Replace the
  example placeholder before starting the service.
- `token_file`: broadcaster token path. Keep one private token file per target,
  usually under
  `~/.config/musicindex-live-publisher/<instance>/tokens/`. `~/` expands to the
  service user's home directory. `%d/<name>` is also supported for custom systemd
  units that provide `CREDENTIALS_DIRECTORY`.

Optional target fields:

- `stream_delay_secs`: the delay, in seconds, that a podcast app gets on
  Socket.IO (`musicindex-live-relay` ADR 0004). The publisher sends this
  value with each publish, in the `Listener-Delay-Secs` header, and does not
  wait (ADR 0011). Defaults to `0`. Accepts fractional seconds. Values that
  are negative, not finite, or above 300 are rejected at startup with the
  target name in the error.

- `dead_block_title`: the title of the dead block of this target, for example
  `"HeyCitizen Test Stream"` (ADR 0029). Defaults to `"No V4V track playing"`.
  The publisher trims the value. An empty value or a value of more than 256
  characters is rejected at startup with the target name in the error. See
  "Dead Block" below.

- `dead_block_image`: the `image` URL of the dead block of this target, for
  example `"https://example.com/station.png"` (ADR 0029). Without this field,
  the dead block has no `image`. The publisher trims the value. The value
  must be an `http` or `https` URL with a host, of at most 2,048 characters.
  The publisher stops at startup for each other value, with the target name
  in the error.

- `display_dir`: the display directory of the producer of this target. It is
  the `DIR` of `mixxx-now-playing --display-dir DIR`. Without this field, the
  target has no display path. See "The Display Path" below.

A `[target.fallback]` table is a load error. ADR 0029 removes the configured
fallback. The error names the ADR and the target, so an operator can remove
the table.

## The Display Path

ADR 0008 owns these rules. This section restates them.
`musicindex-live-relay` ADR 0003 owns the relay routes.

Example:

```toml
[[target]]
name = "default"
event_id = "replace-with-provisioned-event-guid"
token_file = "~/.config/musicindex-live-publisher/mixxx/tokens/default.token"
stream_delay_secs = 12
display_dir = "/run/user/1000/musicindex-live-publisher/mixxx/display"
```

- `display_dir` must not be `watch_dir`. The publisher reads each JSON file
  in `watch_dir` as a drop file. The publisher stops at startup with an error
  that names ADR 0008 and the target. It also compares the two paths after it
  resolves symbolic links.
- The event of the target must be a reserved event (relay ADR 0001). For an
  ephemeral event, the relay answers `409 event_not_reserved`. The publisher
  then turns off the display path of that target until the next start, with
  one warning.
- The publisher watches `display_dir`. If the directory is not there at
  startup, the publisher tries again each second. The payment path does not
  wait for it.
- When `display.json` changes, the publisher immediately reads it and the
  image that it names. A file with an unknown schema gets a warning, and the
  publisher ignores it. An image that is missing, larger than 524,288 bytes,
  or with a SHA-256 that is not its file name gives `artwork: null` and a
  warning.
- The display state publishes at once, the same as the payload (ADR 0011).
  It does not wait for `stream_delay_secs`.
- One display worker sends the display requests of all targets. A payload or a
  keepalive does not wait for it. It uploads each image one time, then it
  publishes the display state. It sends only the latest state of a target.
- When the producer stops, the publisher sends the display state `null`
  adjacent to the dead block.
- A display error gives a warning. It does not stop the publisher. It does
  not change a payload.

A track change costs at most three relay requests for the target: the
payload, the image upload and the display publish. A URL artwork or a `null`
state needs no upload. These requests share the per-event publish rate limit
of the relay.

The display file `display.json` uses the schema `musicindex.display/3`. ADR
0039 owns two fields of each track, added in version 2, and ADR 0013 added one
field in version 3:

- `song_line`: the first line of `now-playing.txt` for this track, with the same
  format rules.
- `play_id`: the ID of the Mixxx history row of this play. It is the same
  as `play_id` in the drop file `musicindex.nowplaying/3` of this play. A
  track that is not V4V is not payable (ADR 0014). Its display `play_id`
  stays `null`, also when its drop file has a `play_id`.
- `album`: the album of the Mixxx history row, for each track. It is `null`
  when Mixxx has no album or an empty album.

Earlier versions are not supported.

The publisher sends each display state to the relay in the body of
`POST /v1/liveitems/{event_id}/display`. ADR 0039 owns the two keys
`songLine` and `value`. ADR 0013 owns the key `album`. ADR 0042 owns
`pubDate`, and ADR 0043 owns `funding`. Relay ADR 0013 accepts each of these
keys. Deploy that relay before this publisher, because an older relay refuses
each such state.

This is the display state of a V4V track after its payload:

```json
{
  "track": {
    "artist": "Bach",
    "title": "Goldberg Variations",
    "artwork": {"sha256": "fc34a460...", "mime": "image/jpeg"},
    "songLine": "Bach - Goldberg Variations",
    "album": "Goldberg Variations, BWV 988",
    "value": {
      "eventGuid": "12345678-1234-1234-1234-123456789abc",
      "blockGuid": "87654321-4321-4321-4321-fedcba987654"
    }
  }
}
```

- Each track has `songLine`, the `song_line` of `display.json`.
- `value` names the payload of the same play. The publisher compares the
  `play_id` of the display state with the `play_id` of the newest payload. It
  never uses the artist or the title for this.
- `album` is present when the track has an album. A track with no album has
  no `album` key.
- A track with no drop file has no `value`. After a dead block, a track has
  no `value`.
- A display state can go out before its payload. It then has no `value`. When
  the payload goes out, the publisher sends the same state again, one time,
  with `value`. It does not upload the image again.

### Turn On The Display Path With The Setup Helper

Reserved safety task 004 adds `--display` to `setup-mixxx-musicindex`.
ADR 0008 owns the rules. ADR 0013 owns version 3 of `display.json`. The display
directory of the helper is `$XDG_RUNTIME_DIR/musicindex-live-publisher/mixxx/display`.
The display directory must not be the drop directory.

The display path needs a reserved event (relay ADR 0001). The helper
provisions an ephemeral event. For an ephemeral event, the relay answers
`409 event_not_reserved`. The publisher then turns off the display path of
that target until the next start. Thus the display output stays off by
default.

To turn on the display output for a target with a reserved event:

1. Add this line to the `[[target]]` stanza named `default`:
   `display_dir = "$XDG_RUNTIME_DIR/musicindex-live-publisher/mixxx/display"`.
   Write the path of `$XDG_RUNTIME_DIR` in full in the file.
2. Restart the publisher and the producer. The publisher reads
   `display_dir` only at startup.

   ```bash
   systemctl --user restart musicindex-live-publisher@mixxx.service mixxx-now-playing@mixxx.service
   ```

The packaged template unit has no `--display-dir` option. The producer reads
`display_dir` from the config (ADR 0021). The template `RuntimeDirectory=`
names the drop directory and the display directory. The unit sets
`ProtectSystem=strict`, so the producer can write only in these directories.

A first run of `setup-mixxx-musicindex --display` writes `display_dir` in the
new config. That run provisions an ephemeral event, so the relay refuses the
display requests. With `--event-id` and `--token-file`, the same option writes
`display_dir` for a reserved event.

Destination fields, for a `value_routes` entry in the drop file:

- `name`: recipient label.
- `type`: recipient route type. Use `node` for a Lightning node pubkey
  `valueRecipient`.
- `address`: protocol-specific payment destination. For `type = "node"`, use
  the Lightning node pubkey.
- `split`: decimal string, for example `"100"` or `"49.51"`.
- `customKey`: optional custom record key.
- `customValue`: optional custom record value.
- `fee`: optional boolean.

## LNURL And Lightning Address Compatibility

The publisher is metadata-only: it publishes the assembled value block to the
MusicIndex relay and does not resolve or pay Lightning routes. Recipient
compatibility therefore depends on the app or wallet that consumes the live
value payload.

A producer supplies a track's routes in the drop file's `value_routes` array
(ADR 0002). For maximum Podcasting 2.0 compatibility, a producer uses a
Lightning node recipient:

```json
{
  "recipient_name": "Artist",
  "route_type": "node",
  "address": "03...",
  "split": 100.0
}
```

Lightning Address is supported as pass-through metadata by using the
Podcasting `lnaddress` recipient type. The current Podcasting docs describe
Lightning Address recipients as email-like addresses that consuming apps
resolve through well-known LNURL/keysend endpoints before payment. The
publisher does not perform that resolution:

```json
{
  "recipient_name": "Artist",
  "route_type": "lnaddress",
  "address": "artist@example.com",
  "split": 100.0
}
```

The dead block (ADR 0029, ADR 0033) uses the same fixed `lnaddress` shape, at
the address `no-v4v-track@example.invalid`. No configuration changes the
address.

Direct LNURL-pay URLs or bech32 LNURL strings are not a documented Podcasting
`valueRecipient` type in the current namespace docs. This publisher will not
block an agreed custom `type`/`method`, but client support is not guaranteed.
Use `lnaddress` when you want standard Lightning Address behavior, or `node`
when you need the broadest V4V streaming support.

References:

- Podcasting 2.0
  [`valueRecipient`](https://podcasting2.org/docs/podcast-namespace/tags/value-recipient)
  docs.
- Podcasting 2.0
  [`lnaddress`](https://podcasting2.org/docs/podcast-namespace/examples/value/lnaddress)
  example.
- LNURL [LUD-06 payRequest](https://raw.githubusercontent.com/lnurl/luds/luds/06.md)
  and [LUD-16 Lightning Address](https://raw.githubusercontent.com/lnurl/luds/luds/16.md).

## Dead Block

Each target gets the dead block (ADR 0029) when no payable block plays. This
is a publisher safety measure, not a Podcasting namespace requirement.

The publisher posts the dead block at startup when the watched directory has
no current track. It posts the dead block again when a producer removes the
drop file, or reports an empty `value_routes` list. Without the dead block,
the relay keeps serving the last published track payload. The relay has no
clear command of its own, so only a new publish can replace that payload. A
stale track payload can then send a boost to the last song, after play moves
on, stops, or changes to non-V4V audio.

The dead block of a target with no `dead_block_title`:

```json
{
  "title": "No V4V track playing",
  "value": {
    "model": { "type": "lightning", "method": "lnaddress" },
    "destinations": [
      {
        "name": "No V4V payment route",
        "type": "lnaddress",
        "address": "no-v4v-track@example.invalid",
        "split": "100"
      }
    ]
  }
}
```

That block gives the stream no usable payment route when no V4V track plays.
The model and the destination are constants. No configuration changes them.
Do not remove the destination. The v4vmusic.com client rejects a block with no
destination and keeps the last song payable (ADR 0033).

The setting `dead_block_title` changes only the title. A podcast app that
shows only the `title` field then shows the station name during a jingle.
The setting `dead_block_image` changes only the `image`. Use it when an app
does not load a new picture after a block with no `image`:

```toml
[[target]]
name = "default"
event_id = "replace-with-provisioned-event-guid"
token_file = "~/.config/musicindex-live-publisher/mixxx/tokens/default.token"
dead_block_title = "HeyCitizen Test Stream"
dead_block_image = "https://example.com/station.png"
```

The track block of a payable song has the title "artist - title", for example
"Anni Powell - Beyond the Hills" (ADR 0029). When the artist is empty, the
title is the song title alone.

Validation rules:

- There must be at least one target.
- Target names must be unique and non-empty.
- `event_id` must be non-empty and must not be the example placeholder.
- A `[target.fallback]` table in a target stanza is a load error that names
  the ADR.
- `dead_block_title`, when present, must not be empty after the trim and must
  not exceed 256 characters.
- `dead_block_image`, when present, must be an `http` or `https` URL with a
  host, and must not exceed 2,048 characters.
- Empty token files are rejected.
- `stream_delay_secs` must be finite, must not be negative, and must not exceed
  300.

## Stream Delay

`stream_delay_secs` is the delay that a podcast app gets on Socket.IO
(`musicindex-live-relay` ADR 0004). The relay applies the delay. The
publisher sends `stream_delay_secs` with each publish, in the
`Listener-Delay-Secs` header, and does not wait (ADR 0011).

The encoder, the icecast queue, and a listener's own player buffer add a
delay before a listener hears a track change. The icecast title travels in
band with the audio, so it has the same delay. A relay payload does not
travel in band, so it has no delay. Without `stream_delay_secs`, a Socket.IO
client shows the next block before the listener hears the change. A boost
sent in that window then pays the incorrect artist. `stream_delay_secs`
closes this gap for a Socket.IO client.

`GET /remoteValue` also waits for `stream_delay_secs` (relay ADR 0004). SSE and
`GET /metadata` never wait. Use `GET /metadata` to see the newest block at once.

What goes out at once, with no wait:

- A track payload and the dead block that follows a removal.
- A display state, adjacent to the payload of its target.
- A producer rewrite of the same track — the MusicIndex value-route upgrade.
- The startup block and the startup display state. A drop file that exists
  at startup is recovered state, not a track change.
- `--dry-run` prints each payload at once, with no delay.

Measuring it:

1. Start playback of a track with an obvious opening.
2. Note the wall-clock time at which a Socket.IO client, on a normal
   network, shows the new block.
3. Note the wall-clock time at which that same client's audio reaches the
   same opening.
4. The difference is the delay. Re-measure from a cold client join, because
   icecast's burst buffer affects the first seconds of a connection.

butt's own song-update delay is a different term. It shifts the icecast title
only, and does not substitute for this setting. If you have one configured,
measure with it in place rather than adding the two together.

For the Mixxx stream, keep the delay at `0`. `setup-mixxx-musicindex`
writes no delay, so the delay is `0`. On 2026-11-29 the block came 2.4 s
after a stream client received a clean hard cut (`mixxx-vps-log.md`). A
podcast app adds its own buffer, so the block comes nearer to the audio
there.

A delay above `0` adds more time between the audio and the block. Do not
calculate the Mixxx delay with the formula of ADR 0037. With the measured
burst, that formula gives 8 s.

Verify the running value in the journal. The service logs one
`configured publish target` line per target at startup, carrying
`stream_delay_secs`.

## Publisher Instances

The Mixxx pipeline uses `musicindex-live-publisher@mixxx.service`. It reads
`~/.config/musicindex-live-publisher/mixxx/config.toml` and watches:

```text
$XDG_RUNTIME_DIR/musicindex-live-publisher/mixxx/nowplaying
```

Run only one Mixxx producer, `mixxx-now-playing@mixxx.service`. Mixxx has one
active desktop history source. If a future non-Mixxx producer needs its own pipeline, use a separate
publisher instance with its own config and drop directory:

```text
~/.config/musicindex-live-publisher/<instance>/config.toml
~/.config/musicindex-live-publisher/<instance>/tokens/default.token
$XDG_RUNTIME_DIR/musicindex-live-publisher/<instance>/nowplaying
```

The package installs `musicindex-live-publisher@.service` for this instance
layout. The future producer must write its drop file into that instance's watch
directory.

Each drop directory has one producer (ADR 0016). The producer waits at most
2 seconds for its lock, `.producer.lock`, in the drop directory. If a
different producer holds the lock after 2 seconds, the producer stops with an
error that names ADR 0016 and the drop directory. Stop the other producer,
or give the new producer its own instance and drop directory.

One instance owns each event (ADR 0016). `target add` refuses an `event_id`
that a different instance holds. The error names the other instance and
this instance.

At startup, the publisher reads the configuration files of the other
instances under the same root. If a different instance holds one of its
events, the publisher exits with an error. That error also names the two
instances.

The two checks read configuration files only. They keep no state, so a
restart gives the same answer. These checks cover one host only. On two
hosts, only the custody of the broadcaster token stops a second writer.

## Studio

[ADR 0020](../adr/0020-the-publisher-writes-the-live-item-through-studio.md) owns each rule in this
section. The section describes the interface at the commit that holds it. HitIt task 020 uses it.

### Paths Of An Instance

The package installs user units only (`/usr/lib/systemd/user`). The unit
`musicindex-live-publisher@<instance>.service` gives these paths:

| Item | Unit text | Path with the XDG defaults |
|---|---|---|
| Configuration | `--config %E/musicindex-live-publisher/%i/config.toml` | `~/.config/musicindex-live-publisher/<instance>/config.toml` |
| State folder | `--state-dir %S/musicindex-live-publisher/%i` | `~/.local/state/musicindex-live-publisher/<instance>` |
| Studio key | the folder of the configuration | `~/.config/musicindex-live-publisher/<instance>/studio/studio.key` |
| Status file | the state folder | `~/.local/state/musicindex-live-publisher/<instance>/studio.json` |

`%E` is `$XDG_CONFIG_HOME` and `%S` is `$XDG_STATE_HOME` of the user. The
state folder is a unit argument, not a configuration key. Give the same
folder to `studio end`. The package installs no system unit.

### Pair An Instance

```bash
musicindex-live-publisher studio connect \
  --config ~/.config/musicindex-live-publisher/mixxx/config.toml --json
```

- Each instance pairs one time. All targets of the instance use that pairing.
- The command reads the pairing text from the clipboard. With `--prompt`, it
  reads the text from a terminal with no echo. The command refuses the text
  as an argument. No environment variable gives the text.
- The clipboard reader uses X11 only. It needs `DISPLAY`. With Wayland, it
  can work through XWayland when `DISPLAY` is set. No test confirms Wayland.
  It needs no terminal. After
  the read, it clears the clipboard if the clipboard did not change.
- `--prompt` needs a terminal on standard input. Over SSH, use `ssh -t`. A
  pipe on standard input gives `no_terminal`.
- The command writes `[studio] origin` into the configuration and makes the
  key file with mode 0600 in a folder with mode 0700.
- The live value origin is the origin of `endpoint`, for example
  `https://api.musicindex.org`.

Output on success, exit status 0:

```json
{"ok":true,"studio_origin":"https://studio.example","short_key":"…","live_value_origin":"https://api.musicindex.org"}
```

Without `--json`, the output is `Connected to <studio host>, key <short key>`.

Output on a failure, exit status 1: `{"ok":false,"error":"…","code":"…"}`.

| `code` | Cause | Operator action |
|---|---|---|
| `usage` | An unknown argument, for example a pairing text | Give only `--config`, `--prompt` and `--json`. |
| `clipboard_unavailable` | No X11 display, or the clipboard holds no pairing text | Copy the pairing text again, or use `--prompt`. |
| `no_terminal` | `--prompt` with no terminal on standard input | Run it in a terminal, or use `ssh -t`. |
| `input_failed` | The text cannot be read | Try again. |
| `pairing_text_invalid` | The text is not a pairing text | Copy the full text from Studio. |
| `origin_invalid` | The Studio origin is not `https` and not a loopback address | Use the pairing text of a Studio with `https`. |
| `app_code_invalid` | Studio does not know the code, or the code expired | Make a new pairing text in Studio. |
| `app_code_used` | A different app possibly used the pairing text | Remove that app in Studio, and make a new pairing text. |
| `app_key_in_use` | Studio has this key for a different app | Remove the old app in Studio, and pair again. |
| `clock_wrong` | The computer clock differs from Studio by more than 5 minutes | Correct the clock, then pair again. |
| `app_signature_invalid` | Studio refused the signature | Correct the clock, then pair again. |
| `too_many_attempts` | Studio limits the requests | Wait, then pair again. |
| `network` | Studio did not answer, or answered with a 5xx status | Examine the network and Studio, then pair again. |
| `signer_failed` | The key file cannot be read or made | Examine the folder `studio/` of the instance. |
| `studio_connect_failed` | Each other failure, for example a configuration that does not load | Read `error`. |

The command never prints the pairing text, the code or the key. `config show`
gives the Studio origin, the short key and the `guid` of each target.

### Give A Target Its Live Item

```bash
musicindex-live-publisher target studio \
  --config ~/.config/musicindex-live-publisher/mixxx/config.toml \
  --target default --live-item-guid 'the guid of the live item in Studio'
musicindex-live-publisher target studio \
  --config ~/.config/musicindex-live-publisher/mixxx/config.toml \
  --target default --clear
```

- The command has no `--json`. It prints nothing on standard output. It writes
  one log line on standard error.
- Exit status 0: the file has the change. Exit status 3: the target does not
  exist. Exit status 1: each other error, for example a blank `guid`, a
  `guid` that a sibling instance holds, or a value on more than one line.
- The `guid` is any text that is not blank. It must be equal, byte for byte,
  to the `guid` of the live item in Studio. Copy it from Studio.
- The service reads the configuration only at its start. Restart the service
  after `target studio`.
- `target add --replace` keeps `studio_live_item_guid`.

### The Service

At the start of the service, each target with `studio_live_item_guid` gets
one Studio thread. The thread does not delay the relay. The thread:

1. stops if the status file holds `ending` or `ended` for the target and its
   `guid`.
2. reads `GET /app/v1/shows` and finds the grant with that `guid`. With no
   grant, it reads the shows again each 60 s.
3. sets the `socket.io` value, then the `musicindex` value.
4. sets the status `live`, if the show is not live already.

A configuration with `[studio]` and no `--state-dir` stops at the start.

### End A Show

```bash
musicindex-live-publisher studio end \
  --config ~/.config/musicindex-live-publisher/mixxx/config.toml \
  --state-dir ~/.local/state/musicindex-live-publisher/mixxx \
  --target default --json
```

The command removes the `socket.io` value, then the `musicindex` value, and
then sets `ended`. Studio ends the grant at `ended`, so `ended` is the last
write.

Output on success, exit status 0: `{"ok":true,"state":"ended"}`.

Output on a failure, exit status 1:
`{"ok":false,"state":<state or null>,"code":"…","error":"…"}`. `state` is
the record of the target in the status file, or `null` when the file has no
record.

| `code` | Cause |
|---|---|
| `usage` | A missing or unknown argument. `state` is `null`. |
| `target_not_found` | The configuration has no target with this name. |
| `no_live_item_guid` | The target has no `studio_live_item_guid`. Run `target studio`. |
| `not_paired` | The configuration has no `[studio]`, or the key file does not exist. Run `studio connect`. |
| `no_grant` | Studio has no open grant for the `guid`. The show ended in Studio, or the user did not approve it. |
| A code of the status file | Studio refused a write. See the next table. |
| `studio_end_failed` | Each other failure, for example a configuration that does not load. Read `error`. |

- When the status file holds `ended` for the target and the same `guid`, the
  command sends nothing and succeeds.
- The longest wait: 10 minutes of retries after `network` or
  `too_many_attempts`, plus at most 30 s for the last request. A
  `draft_open` wait has no limit. `SIGTERM` or `SIGINT` stops the command,
  and the status file then keeps `waiting` or `ending`.
- While the service runs, `studio end` stops the start writes. The service
  examines the status file before each request, and each 1 s during a wait.
  A start request that is in transit can still arrive after a removal. Stop
  the service before `studio end`, so that no request is in transit.

### The Status File

`<state folder>/studio.json`:

```json
{
  "version": 1,
  "clock_warning_secs": null,
  "targets": {
    "default": {
      "item_guid": "…",
      "state": "waiting",
      "code": "draft_open",
      "message": "Write or discard the draft of this feed in Studio",
      "updated_at": "2026-12-07T19:00:00.000Z"
    }
  }
}
```

- The file does not exist before the first Studio write of the instance. A
  target with no record had no Studio work.
- `version`, `targets` and each field of a record are always present.
  `clock_warning_secs`, `code` and `message` can be `null`.
- `updated_at` is UTC in RFC 3339 with milliseconds and `Z`.
- `clock_warning_secs` is a whole number of seconds: the Studio clock minus
  the local clock, from the last clock warning. The client gives a warning
  for a difference of more than 30 s, and `clock_wrong` for more than
  5 minutes.
- The publisher writes the file with a temporary file and a rename, under a
  lock on `studio.json.lock`. Read it at any time.

| `state` | Meaning |
|---|---|
| `starting` | The service started the writes. |
| `no_grant` | Studio has no open grant for the `guid`. The service reads the shows again each 60 s. Approve the show in Studio. |
| `waiting` | Studio refused a write that the publisher sends again. `code` and `message` tell why. |
| `live` | The two values and the status `live` are in the feed. |
| `failed` | Studio did not answer for 10 minutes. Restart the service to try again. |
| `stopped` | Studio refused a write. The publisher sends no more writes for the show. |
| `not_paired` | The instance has no pairing. Run `studio connect`, then restart the service. |
| `ending` | `studio end` runs, or it stopped before the end. |
| `ended` | `studio end` succeeded. |

| `code` | `state` | Meaning | Operator action |
|---|---|---|---|
| `draft_open` | `waiting` | The feed has a draft with changes. | Write or discard the draft of this feed in Studio. |
| `stream_not_live` | `waiting` | Studio refuses `live`, because the stream of the show is not live. | Start the stream of this show. |
| `network` | `failed` | Studio did not answer, or answered with a 5xx status. | Examine Studio and the network, then restart the service. |
| `too_many_attempts` | `failed` | Studio limited the requests. | Wait, then restart the service. |
| `not_granted` | `stopped` | The grant does not name this app, or the grant ended. | Approve the show for this app in Studio again. |
| `grant_ended` | `stopped` | The grant ended in Studio. | Approve the show in Studio again. |
| `vault_locked` | `stopped` | The grant vault key is not correct, or the host needs a secret. | Unlock the vault in Studio. |
| `live_value_invalid` | `stopped` | Studio refused a value: its origin is not the origin of the pairing. | Pair again with the correct `endpoint`. |
| `clock_wrong` | `stopped` | The computer clock differs from Studio by more than 5 minutes. | Correct the clock, then restart the service. |
| `app_signature_invalid` | `stopped` | Studio refused the signature. | Correct the clock, then restart the service. |
| `app_key_required` | `stopped` | Studio does not know the key of the instance. | Pair again. |
| `app_not_active` | `stopped` | The app is not active in Studio. | Turn the app on in Studio, or pair again. |
| `bad_status` | `stopped` | The show cannot change to that status. | Examine the show in Studio. |
| `no_grant` | `no_grant` | Only `studio end` writes this code. | Approve the show in Studio, or end it there. |
| A different text | `stopped` | A different refusal of Studio. | Read `message`. |

`stream_not_live` is an open point of ADR 0020. The operator did not decide it.

## Show Log

ADR 0017 owns the show log contract. This section restates it.

With `--state-dir DIR`, the publisher writes an append-only log to:

```text
DIR/showlog/showlog-YYYY-MM-DD.jsonl
```

The log starts one file for each UTC day. The log holds the artist and
title of each track that the operator played. Keep this in mind before you
share a log file.

The top-level configuration key `show_log_retention_days` sets the
retention, in days. The default is `365`. At startup, the publisher
removes each log file older than the retention.

The top-level configuration key `show_log` turns the log off for this
instance. The default is `true`. With `false`, the publisher writes no
log. It makes no `showlog` directory and removes no file, also with
`--state-dir`. The files that exist stay until the operator removes them.

A log line is one of three kinds:

- `track`: one entry each time the publisher tries to publish a track,
  payable or not.
- `clear`: one entry each time the publisher tries to publish with no
  track.
- `display`: one entry for each display update that the publisher sends
  to a target with a display path.

Without `--state-dir`, the publisher writes no show log. A log write error
does not stop a publish (ADR 0017 §The Log Never Stops A Publish).

The packaged template unit,
`musicindex-live-publisher@.service`, sets `StateDirectory` and passes
`--state-dir` to each instance:

```text
StateDirectory=musicindex-live-publisher/%i
--state-dir %S/musicindex-live-publisher/%i
```

With this unit, the Mixxx pipeline writes its show log to:

```text
~/.local/state/musicindex-live-publisher/mixxx/showlog/
```

## Publisher CLI

Run mode:

```bash
musicindex-live-publisher [OPTIONS]
```

Options:

- `--config <path>`: config file path. Default:
  `/etc/musicindex-live-publisher/config.toml`.
- `--watch-dir <path>`: override the config `watch_dir`.
- `--endpoint <url>`: override the config `endpoint`.
- `--state-dir <path>`: the state directory of this instance. The publisher
  writes the show log to `<path>/showlog/`. Without this flag, or with the
  config key `show_log` set to `false`, the publisher writes no show log.
  See "Show Log" above.
- `--dry-run`: print live value payloads to stdout instead of publishing.
- `--verbose`: enable debug logging.
- `--version`: print the name, the version, the git revision and the build
  date, then exit. Example: `musicindex-live-publisher 0.1.0 (809694f, 2026-11-18)`
  (musicindex ADR 0083 R-VERSION-2). A package built before commit `809694f`
  prints only the version.

Provision mode:

```bash
musicindex-live-publisher provision \
  --endpoint <url> \
  --target <name> \
  --token-file <path>
```

Provisioning writes the broadcaster token with mode `0600`, prints the
provisioned `event_id`, and does not print the token. `--target` defaults to
`default` when omitted.

`provision` does not replace a token file. If a file, a directory or a symbolic
link exists at the `--token-file` path, the command stops before it sends a
relay request. The command then exits with status 1, and the existing file does
not change. To provision a new live item, do these steps:

1. Move the existing token file to a different path.
2. Start `provision` again.

The command writes the token to a temporary file in the same directory. Then
it links the temporary file to the token path. If a file appears at that path
during the write, the link fails. The error then gives the `event_id` and the
path of the temporary file. That temporary file holds the only copy of the
token. Move it to a safe token path before you do other work.

Add `--json` when another program calls `provision`. The JSON object contains
`event_id`, `token_file`, `target`, `metadata_url`, `remote_value_url`,
`events_url`, and `socket_io_url`. It does not contain the token.

Target management:

```bash
musicindex-live-publisher target add \
  --config <path> \
  --name <name> \
  --event-id <event_id> \
  --token-file <path>

musicindex-live-publisher target list --config <path> --json

musicindex-live-publisher target remove --config <path> --name <name>

musicindex-live-publisher config show --config <path> --json
```

`target add` validates that the token file exists and can be read. It writes the
token file path to the config. It does not read or print token content.

Use `--stream-delay-secs <seconds>` to set a delay for the target. Use
`--replace` to change an existing target stanza.

`--replace` keeps the stanza in the file and does not write a new one. It
changes the values of `event_id` and `token_file`. It changes
`stream_delay_secs` only when you give `--stream-delay-secs`. If the stanza has
no `stream_delay_secs`, the command adds the line after `token_file`.

All other lines of the stanza stay the same, for example `display_dir` and the
comments. The other targets and the top-level keys stay the same. `target add`
has no `--display-dir` flag. Edit `display_dir` in the file.

If a key to change is not on one simple `key = value` line, `--replace` stops
with an error. It does not write the file. Edit that stanza by hand.

`target list --json` prints target names, event identifiers, token file paths,
stream delays and display directories. It does not print token content.

`target remove` removes the target stanza only. It does not remove the token
file and does not contact the relay.

`config show --json` prints `watch_dir`, `endpoint`, and the target array. Each
target contains `name`, `event_id`, `token_file`, `stream_delay_secs`, and
`display_dir`. The value of `display_dir` is `null` when the target has no
display directory. It does not print token content.

When a JSON command fails after parsing its flags, stdout contains one object
with an `error` field. The exit code stays the same as the non-JSON command.

## Producer TOML

`mixxx-now-playing` reads optional HitIt settings from:

```text
~/.config/hitit/config.toml
```

If there is no file at that path, the producer reads
`~/.config/v4vmm/config.toml`. If there is no file at the two paths, the
producer writes a warning and uses the defaults (ADR 0018).

Example:

```toml
music_dir = "~/V4Vmusic"
musicindex_endpoint = "https://api.musicindex.org"
```

Fields:

- `music_dir`: V4V music root. Overridden by `V4V_MUSIC_DIR` and
  `--v4v-root`.
- `musicindex_endpoint`: MusicIndex API base URL for resolving value routes.

## Producer CLI

```bash
mixxx-now-playing [OPTIONS]
```

Options:

- `--db-file <path>`: Mixxx SQLite history database. Default:
  `~/.mixxx/mixxxdb.sqlite`.
- `--txt-file <path>`: now-playing text output for OBS. Default:
  `$XDG_RUNTIME_DIR/musicindex-live-publisher/mixxx/nowplaying/now-playing.txt`,
  or `~/.cache/musicindex-live-publisher/mixxx/nowplaying/now-playing.txt` when
  `XDG_RUNTIME_DIR` is not set.
- `--id3-file <path>`: metadata output. In JSON mode this is the publisher drop
  file. Default:
  `$XDG_RUNTIME_DIR/musicindex-live-publisher/mixxx/nowplaying/metadata.txt`,
  or `~/.cache/musicindex-live-publisher/mixxx/nowplaying/metadata.txt` when
  `XDG_RUNTIME_DIR` is not set. The Mixxx user unit overrides this to
  `default.json`.
- `--v4v-root <path>`: V4V music root.
- `--poll-secs <seconds>`: Mixxx history poll interval. Default: `0.5`.
- `--once`: process the current latest track once and exit.
- `--format <text|json>`: metadata output format. Use `json` for the publisher.
  Default: `text`.
- `--target <name>`: JSON drop-file target. Default: `default`.
- `--expiry <duration|none>`: clear metadata after track duration or never.
  Default: `duration`.
- `--expiry-slack <seconds>`: extra seconds added to known track duration.
  Default: `5`.
- `--expiry-max <seconds>`: maximum expiry time for a track. A longer or
  unknown duration uses this value. Default: `600`.
- `--no-api`: use embedded tag value routes only; do not query MusicIndex.
- `--api-timeout <seconds>`: MusicIndex route lookup timeout. Default: `5`.
- `--strip-hyphens`: strip hyphens in the plain text now-playing line. Default.
- `--no-strip-hyphens`: preserve hyphens in the text output.
- `--verbose`: print resolved paths and API status.
- `--connector-card <id>`: card ID of the MIDI connector card. Default: `V4V`.
  See [MIDI Connector](#midi-connector).
- `--no-connector`: do not use the MIDI connector. The producer uses the
  history-only mode of ADR 0029 with `--expiry-max`.

## MIDI Connector

ADR 0006 owns the rules in this section. This section restates them. If this
section and ADR 0006 are different, ADR 0006 applies.

The MIDI connector gives the producer the deck state of Mixxx. When the linked
deck stops, the producer removes the drop file at once. Without the connector,
the producer uses the expiry of ADR 0029.

### Card Setup

The package installs two files. They make the V4V card at boot:

```text
# /usr/lib/modules-load.d/musicindex-v4v-midi.conf
snd-virmidi

# /usr/lib/modprobe.d/musicindex-v4v-midi.conf
options snd-virmidi enable=1 index=31 id=V4V midi_devs=1
```

The package install does not load the kernel module. The V4V card exists
after the next reboot. After the reboot, do this check:

```bash
cat /proc/asound/cards
```

The output shows card 31 with the ID `V4V`.

`setup-mixxx-musicindex` checks the card before it writes a file:

- If `/proc/asound/V4V` does not exist, the script stops. Reboot after the
  package install, and then run the script again.
- If the card is card 31, the script prints the port name `VirMIDI 31-0`.
- If the card has a different number N, the script prints a warning with the
  port name `VirMIDI N-0` and continues. Use that port name in Mixxx.

### Merge The Options

Do these steps only if the computer already uses `snd-virmidi` for other
cards. The module has one set of options for all its cards. Two
`options snd-virmidi` lines conflict.

1. Write `/etc/modprobe.d/musicindex-v4v-midi.conf`. A file in `/etc` with
   the same name replaces the package file.
2. Put one line with all cards in that file. For two other cards, the line
   is:

   ```text
   options snd-virmidi enable=1,1,1 index=-1,-1,31 id=Synth1,Synth2,V4V midi_devs=1,1,1
   ```

3. Remove the other `options snd-virmidi` line from the computer.
4. Reboot.

Only the V4V card gets a fixed number. The value `-1` gives a card the lowest
free number. Do not give another card a fixed low number. A USB card can take
that number first at boot, and then the kernel cannot make the virtual card.

An ID from the option keeps only letters and digits. So the IDs of the other
cards can change. Change each script that opens their raw devices by the old
ID. The port names in Mixxx do not change, because they use the card number.

### Mixxx Controller Setup

The package installs the mapping files in `/usr/share/mixxx/controllers/`.
Mixxx finds MIDI devices only at startup. So start Mixxx after the reboot.

1. In Mixxx, open Preferences, then Controllers.
2. Select the controller `VirMIDI 31-0`.
3. Select the mapping "MusicIndex V4V Connector".
4. Enable the controller.
5. Click OK.

If the setup script gave a different port name, use that port name in step 2.

### Mixxx History Setup

Set this Mixxx option one time. Without it, a track that plays again within
six tracks pays nobody.

1. In Mixxx, open Preferences, then Library.
2. Set "Track duplicate distance" to 0.
3. Click OK.

Each track that is on the recent list of Mixxx is then skipped one more
time. See
[Known Limit: A Track That Plays Again](#known-limit-a-track-that-plays-again).

### Operator Rules

- Disable a controller in Mixxx before you unplug it, if its mapping sends
  feedback such as LED output.
- If such a controller was unplugged, disable it in Preferences. The
  connector output then comes back with no restart.
- Do not leave a controller enabled whose device is not connected, if its
  mapping sends feedback.
- Enable only one Mixxx controller with the connector mapping.
- Do not connect a different source to the connector port, in ALSA or in JACK.

### Producer Options

- `--connector-card <id>`: the card ID of the connector card. Default: `V4V`.
  The producer finds the card number from `/proc/asound/<id>`.
- `--no-connector`: the producer does not open the MIDI device. It uses the
  history-only mode of ADR 0029.

### Producer Mode In The Log

Show the producer log:

```bash
journalctl --user -u mixxx-now-playing@mixxx.service
```

The producer writes these lines at the default log level `info`:

- `connector mode`, at level `INFO`: the producer receives heartbeats from
  the mapping.
- `history-only mode`, at level `WARN`: the producer uses the expiry of
  ADR 0029. The `reason` field gives the cause:
  - `NoDevice`: the producer cannot open the raw MIDI device.
  - `NoHeartbeat`: no heartbeat arrived in the last 3 seconds.
  - `UnknownVersion`: the heartbeat gives a protocol version that the
    producer does not know.

  The `result` field tells that a stopped deck stays payable until the
  expiry. By default, the expiry is the track duration, at most 600 s, plus
  5 s. The `next_step` field gives the step that gets the
  connector mode back.
- `cannot read the tags of the track file`, at level `WARN`: the producer
  cannot read the file of the history row. The `path` and `error` fields give
  the file and the cause. The track is not payable and has no picture. A
  file in `/tmp` is an example: `PrivateTmp=` hides it from the unit.
- `route lookup failed`, at level `WARN`: the route service gave no answer
  for the two GUIDs. The track pays the routes of its file.

Set `RUST_LOG` in the unit environment to change the log level.

### Commands To Mixxx

ADR 0007 owns the rules in this subsection. This subsection restates them. If
this subsection and ADR 0007 are different, ADR 0007 applies.

The producer binary sends a command to Mixxx through the connector card:

```bash
mixxx-now-playing command fade-now [--connector-card ID] [--timeout SECS]
```

- `fade-now` starts the AutoDJ transition to the next track immediately. It sets
  `[AutoDJ],fade_now`. It is not `skip_next`.
- `--connector-card <id>`: the card ID of the connector card. Default: `V4V`.
- `--timeout <secs>`: the time limit for the full command. Default: 2
  seconds.

The command waits for a heartbeat of protocol version 3. Then it sends the
command and waits for the answer of the mapping. The mapping does the command
only when AutoDJ is enabled. The command does not use the producer lock and
does not change a drop file. It can run while the producer runs.

Exit codes:

| Code | Meaning |
|---|---|
| 0 | The mapping did the command. It set the control. |
| 2 | The command line is not correct. |
| 3 | The mapping refused the command. For example, AutoDJ is disabled. |
| 4 | The command was not sent. The raw device is not available, or no heartbeat of version 3 arrived before the timeout. |
| 5 | The command was sent, but no answer arrived before the timeout. The result is not known. |

Exit code 0 does not mean that the transition started. Mixxx can ignore
`fade_now`, for example during a transition. The deck state shows the result.

The command writes one line to stderr for each exit code other than 0.

After exit code 5, do not send the command again before you examine the deck
state. Mixxx can have done the command, and the answer can be lost.

## Known Limit: A Track That Plays Again

This section is advisory. ADR 0029 and ADR 0006 own the rules that it
restates.

Mixxx writes a track to its history only when more than N other tracks
played after its last entry. N is the Mixxx setting "Track duplicate
distance", in Preferences, then Library. The default is 6
(`SetlogFeature::slotPlayingTrackChanged`, Mixxx 2.5.6). When Mixxx writes no
history row, the producer sees no new play.

Mixxx also tells about a play only when a track loads into the playing deck,
or when the playing deck changes. A restart in the same deck with no new load
gives no history row with each value of the setting.

| How the track plays again | History-only mode | Connector mode |
|---|---|---|
| Restart in the same deck, with no new load | The block of the first play stays. The expiry ends it after the duration of one play. Then the dead block goes out while the track plays. | The deck `play` gives the drop file again. The first play pays for the full time. |
| A new load, or the other deck, before N other tracks | As above. | The new load ends the link. The track pays nobody. |
| A new load, or the other deck, after N tracks | A new history row gives a new play and a new block. | As in history-only mode. |

This result is safe. No boost goes to an incorrect recipient. During the time that
the table names, a listener boost goes to the dead block.

To make each new play a new block:

1. Use the connector mode. See [MIDI Connector](#midi-connector).
2. In Mixxx, set "Track duplicate distance" to 0. Mixxx then writes a history
   row at each new load and at each change of the playing deck.

Mixxx examines its list of recent tracks before it applies a new value of
the setting. After the change to 0, each track that is on that list is
skipped one more time. Then the list is empty. This was seen on 2026-10-06.
The next new load of the track gave a new history row and a new block.

With the setting 0, a crossfader move back to a deck that holds the same
track also writes a history row. That row gives a new block with the same
recipients. The show log then has two rows for one track.

A replay in the same deck with no new load stays one play, with one
`play_id`. A new block for that replay needs a new ADR, because the play
identity of ADR 0010 and ADR 0039 is the Mixxx history row.

## Drop File Contract

The producer writes `*.json` files by temp-file-plus-rename. The publisher
ignores non-JSON files. It publishes the dead block when the file
disappears, or when `value_routes` is empty.

ADR 0014 owns version 3 of the drop file. It gives the meaning of each
row:

| Drop file | Meaning |
|---|---|
| Present, with routes | A payable track plays. |
| Present, with an empty `value_routes` | A track plays that is not payable, for example a non-V4V track, or a V4V track with no readable routes. |
| Absent | No track plays. |

Current schema (ADR 0014):

```json
{
  "schema": "musicindex.nowplaying/3",
  "target": "default",
  "artist": "Alice",
  "title": "Track Title",
  "duration_secs": 187.326,
  "image": null,
  "feed_guid": "feed-guid",
  "track_guid": "track-guid",
  "album": "Test Album",
  "play_id": "42",
  "value_routes": [
    {
      "recipient_name": "Alice",
      "route_type": "node",
      "address": "03nodepubkey",
      "split": 90.0,
      "fee": false,
      "custom_key": null,
      "custom_value": null
    }
  ],
  "value_routes_source": "musicindex-api"
}
```

A track that is not payable gets this shape. Its `image`, `feed_guid` and
`track_guid` are `null`:

```json
{
  "schema": "musicindex.nowplaying/3",
  "target": "default",
  "artist": "Alice",
  "title": "Track Title",
  "duration_secs": 187.326,
  "image": null,
  "feed_guid": null,
  "track_guid": null,
  "album": "Test Album",
  "play_id": "42",
  "value_routes": [],
  "value_routes_source": null
}
```

## Recommended Test Config

For foreground dry-run testing outside systemd, use absolute token paths:

```toml
watch_dir = "/tmp/musicindex-live-publisher-nowplaying"
endpoint = "http://127.0.0.1:8018"

[[target]]
name = "default"
event_id = "local-event-guid"
token_file = "/tmp/musicindex-live-publisher-default.token"
```

Create the directory, then run:

```bash
install -d -m 0700 /tmp/musicindex-live-publisher-nowplaying
musicindex-live-publisher --config /tmp/publisher.toml --dry-run --verbose
```

The token file must exist, or the dry run stops. The dry run does not send
the token.

The dry run sends the dead block when no producer holds the producer lock
(ADR 0029). It then ignores each drop file. To see the payload of a test drop
file, hold the lock with `flock` while the dry run runs:

```bash
touch /tmp/musicindex-live-publisher-nowplaying/.producer.lock
flock -x /tmp/musicindex-live-publisher-nowplaying/.producer.lock \
  musicindex-live-publisher --config /tmp/publisher.toml --dry-run --verbose
```

The dry run prints each display state without `value` (ADR 0039). The relay
worker adds `value`, and a dry run starts no relay worker. A dry run also
writes no show log.

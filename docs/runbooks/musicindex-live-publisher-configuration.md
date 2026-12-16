# MusicIndex Live Publisher Configuration

## Purpose

This runbook gives the configuration and options for four binaries:
`musicindex-live-publisher`, `mixxx-now-playing`, `liquidsoap-now-playing`
and `station-import`.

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
  Use HTTPS, or use HTTP only with `localhost`, `127.0.0.0/8`, or `::1`.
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

- `icecast_burst_bytes` and `stream_bitrate_kbps`: use these fields together
  to calculate the delay. See [Stream Delay](#stream-delay).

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

The first send of a track uses a payload, an image upload and a display
publish. A URL artwork or a `null` state needs no upload. A later change to
`display.json` causes one more display publish, for example a late funding
answer (ADR 0043). These requests share the per-event publish rate limit of
the relay.

The display file `display.json` uses the schema `musicindex.display/3`. ADR
0039 owns two fields of each track, added in version 2. ADR 0013, ADR 0042
and ADR 0043 added fields in version 3:

- `song_line`: the first line of `now-playing.txt` for this track, with the same
  format rules.
- `play_id`: the ID of the Mixxx history row of this play. It is the same
  as `play_id` in the drop file `musicindex.nowplaying/3` of this play. A
  track that is not V4V is not payable (ADR 0014). Its track in `display.json`
  has the `play_id` of its drop file. Its display state has no `value`, because the
  dead block has no `play_id`.
- `album`: the album of the Mixxx history row, for each track. It is `null`
  when Mixxx has no album or an empty album.
- `pub_date`: the publication day of an episode, or `null` (ADR 0042).
- `funding`: the funding links of the track, or `null` (ADR 0043).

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

- `recipient_name`: recipient label.
- `route_type`: recipient route type. Use `node` for a Lightning node pubkey
  `valueRecipient`.
- `address`: protocol-specific payment destination. For `route_type` `node`,
  use the Lightning node pubkey.
- `split`: JSON number, for example `100` or `49.51`. The publisher writes
  a decimal string in the payload.
- `custom_key`: optional custom record key.
- `custom_value`: optional custom record value.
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
- The publisher refuses a symbolic link or a token file that is not a regular
  file. It refuses a token file with any permission bit for group or other
  users (ADR 0050 R-READ-4).
- A token file must not exceed 4,096 bytes (4 KiB).
- A drop file and `display.json` must each not exceed 1,048,576 bytes (1 MiB).
- The publisher refuses a drop file with write permission for group or other
  users (ADR 0050).
- `stream_delay_secs` must be finite, must not be negative, and must not exceed
  300.

## Stream Delay

Set `icecast_burst_bytes` and `stream_bitrate_kbps` together as positive
integers (ADR 0037). Do not use them with `stream_delay_secs`. The calculated
delay must not exceed 300 seconds.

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
active desktop history source. Each producer gets its own publisher instance,
configuration and drop directory. For example, `liquidsoap-now-playing` uses
a separate instance:

```text
~/.config/musicindex-live-publisher/<instance>/config.toml
~/.config/musicindex-live-publisher/<instance>/tokens/default.token
$XDG_RUNTIME_DIR/musicindex-live-publisher/<instance>/nowplaying
```

The package installs `musicindex-live-publisher@.service` for this instance
layout. Each producer writes its drop file into its instance watch directory.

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

## Studio settings from before

[ADR 0049](../adr/0049-the-publisher-does-no-studio-work.md) removes the Studio client.
HitIt makes each Studio call.
The publisher ignores the remaining Studio settings and files.
When it finds them, it writes one warning at startup:

```text
ADR 0049: this instance has Studio settings of ADR 0020, and the publisher ignores them. Remove [studio] and each studio_live_item_guid from the configuration. Remove this app from the connected apps in Studio, then delete the studio folder of the configuration and studio.json of the state folder. HitIt makes each Studio call now.
```

The `items` field shows each configuration item and file that the publisher found.
Remove `[studio]` and each `studio_live_item_guid` from the configuration.
Remove this app from the connected apps in Studio.
Then remove the `studio` folder from the folder that contains the configuration file.
Remove `studio.json` from the state folder.
The publisher does not change or remove these items.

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

`config show --json` prints `watch_dir`, `endpoint`, `show_log_retention_days`,
`show_log`, and the target array. Each
target contains `name`, `event_id`, `token_file`, `stream_delay_secs`, and
`display_dir`. The value of `display_dir` is `null` when the target has no
display directory. It does not print token content.

When a JSON command fails after parsing its flags, stdout contains one object
with an `error` field. The exit code stays the same as the non-JSON command.

### Grant Commands

The primary token of a reserved event can issue, list and revoke grants (ADR 0051).
The relay needs the routes of relay ADR 0017. The relay on api.musicindex.org has them since 2026-12-15.
These commands read the target configuration and its token file.
They do not change the configuration or start a service.

```text
musicindex-live-publisher grant issue --config PATH --target NAME --label TEXT --out PATH [--expires DURATION] [--json]
musicindex-live-publisher grant list --config PATH --target NAME [--json]
musicindex-live-publisher grant revoke --config PATH --target NAME --grant GRANT_ID [--json]
```

A leading `~/` in `--out` starts at `HOME`.
When the parent directory of `--out` is missing, the command makes it with mode `0700`.
The command refuses an existing output path, and an existing parent directory with group or other permission bits.
The command writes the token file with mode `0600` and does not replace a file.
No command prints a token.
If the write fails after issue, the error gives the grant ID for a revoke.

`--expires` takes an integer and an optional unit `s`, `m`, `h` or `d`.
A number with no unit is seconds.
The range is 60 to 31,622,400 seconds.
For example, `--expires 4h` sends `expires_in_secs` as `14400`.
Without `--expires`, the grant has no end time.
The command sends the label as written.

The issue request carries the dead block of the target as its end block.
The end block has a new UUID v4 and at most 8192 bytes of compact JSON.
Its image cannot use the relay artwork path of this event.

With `--json`, issue prints this JSON:

```json
{
  "target": "default",
  "event_id": "AbCdEfGhIjKlMnOpQrStUv",
  "grant_id": "WxYz0123456789AbCdEfGh",
  "label": "DJ Sam, Friday",
  "issued_at": "2026-12-14T18:00:00Z",
  "expires_at": "2026-12-14T22:00:00Z",
  "token_file": "/home/dj/grant.token"
}
```

List prints this JSON:

```json
{
  "target": "default",
  "event_id": "AbCdEfGhIjKlMnOpQrStUv",
  "grants": [
    {
      "grant_id": "WxYz0123456789AbCdEfGh",
      "label": "DJ Sam, Friday",
      "issued_at": "2026-12-14T18:00:00Z",
      "expires_at": "2026-12-14T22:00:00Z"
    }
  ]
}
```

`expires_at` is `null` when the grant has no end time.
Revoke prints this JSON:

```json
{
  "target": "default",
  "event_id": "AbCdEfGhIjKlMnOpQrStUv",
  "grant_id": "WxYz0123456789AbCdEfGh",
  "revoked": true,
  "end_block_served": true
}
```

Without `--json`, each command prints the same facts as `key=value` lines.
List prints one set of grant fields for each grant.
On an error, JSON output has an `error` field.
It also has `relay_error` when the relay supplies an error code.

| Exit code | Cause | Relay request sent |
|---|---|---|
| 0 | Success. | Yes |
| 1 | Each other error, such as invalid flags or an invalid end block. | Possibly |
| 3 | The target is not in the configuration. | No |
| 4 | Issue only. The output path exists, the existing parent directory has group or other permission bits, or the command cannot make the parent directory. | No |
| 5 | `403 grant_cannot_manage`. Only the primary token of the event can manage grants. | Yes |
| 6 | Revoke only. `404 grant_not_found`. The grant is missing or ended. | Yes |
| 7 | `409 event_not_reserved`. Only a reserved event has grants. | Yes |
| 8 | Issue only. `409 grant_limit_reached`. | Yes |
| 9 | `429 grant_rate_limited`, a `5xx` status or a network error. | Yes |
| 10 | Each `401`, `403 invalid_token`, or `404 event_not_found`. The token or the event is not correct. | Yes |

For exit code 9, the result is not known.
Start `grant list` before the next change.
After an uncertain revoke, the grant can continue to give access.

### Show Value Commands

HitIt calls these commands to set the show recipients of a Mixxx show
instance (ADR 0052 R-SHOW-5). The Mixxx producer reads the file at the next
drop file write (R-SHOW-3).

```bash
musicindex-live-publisher show-value set --config ~/.config/musicindex-live-publisher/show/config.toml --remote-percentage 90 --routes-json '[{"recipient_name":"DJ","route_type":"lnaddress","address":"dj@example.com","split":95},{"recipient_name":"Show fee","route_type":"lnaddress","address":"fee@example.com","split":5,"fee":true}]' --json
musicindex-live-publisher show-value clear --config ~/.config/musicindex-live-publisher/show/config.toml --json
```

`set` writes `show-value.json` in the folder of `--config`. `clear` deletes
it. A missing file is a success for `clear`. The commands do not read or
change the configuration file, and they send no relay request.

With `--json`, the output is one object with `action` and `path`. Without
`--json`, the output is the lines `action=VALUE` and `path=VALUE`.

| Exit code | Cause |
|---|---|
| 0 | Success. |
| 1 | Each other error, such as an unknown flag or a missing flag. |
| 11 | The input is not correct: the percentage, the routes JSON or the size. |
| 12 | The `--config` file does not exist. |
| 13 | The command cannot write, rename or delete the file. |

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

- `--instance <name>`: read the paths and target from the instance configuration.
  Do not use it with `--txt-file`, `--id3-file`, `--target` or `--display-dir`.
- `--display-dir <path>`: turn on display output in this directory. Do not use
  it with `--instance`.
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

## Station Producer CLI

```bash
liquidsoap-now-playing --instance NAME --state-file PATH [--route-service URL]
```

- `--instance <name>`: required publisher instance name.
- `--state-file <path>`: required Liquidsoap state file path.
- `--route-service <url>`: route service URL. Default: `https://api.musicindex.org`.

The producer reads `target.name` and `target.display_dir` from the publisher
configuration of the instance. The configuration requires exactly one target.

## Station Import CLI

For the procedure, see [Import Songs And Episodes](liquidsoap-now-playing-azuracast.md#import-songs-and-episodes).

- `--out <dir>`: required output directory.
- `--songs <url-or-path>`: song feed URL or path.
- `--episode-feed <url>`: episode feed URL. Use it with `--episode`.
- `--episode <selector>`: select an episode. Give this option for each selection.
- `--format <keep|mp3>`: output format. Default: `keep`.
- `--mp3-bitrate <kbps>`: MP3 bit rate from 32 to 320 kbit/s. Default: 256.
  This option requires `--format mp3`.
- `--dry-run`: examine the inputs and write only the manifest.
- `--musicindex-url <url>`: MusicIndex API URL. Default: `https://api.musicindex.org`.
- `--help`, `-h`: show usage.

Give `--songs` or `--episode-feed`, or both.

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
2. Do the steps of [Mixxx History Setup](#mixxx-history-setup). Mixxx then
   writes a history row at each new load and at each change of the playing
   deck.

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
| Present, with routes and both feed GUID and track GUID | A payable track plays (ADR 0024). |
| Present, with routes but without a feed GUID or a track GUID | A track that is not payable plays (ADR 0024). |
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

This is one example of a track that is not payable. Its `image`, `feed_guid`
and `track_guid` are `null`. A track that is not payable can also have an
image, a GUID or routes:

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

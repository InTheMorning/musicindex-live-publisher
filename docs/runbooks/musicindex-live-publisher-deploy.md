# MusicIndex Live Publisher Deployment

## Purpose

Build, install, and run `musicindex-live-publisher` and `mixxx-now-playing` as
**systemd user services**, publishing live value payloads to a MusicIndex relay.

User scope, not system scope, because Mixxx runs as your desktop user. The
producer writes the drop file and the publisher reads it, so running both as the
same user removes the file-ownership problem entirely: the drop directory lives
at `$XDG_RUNTIME_DIR/musicindex-live-publisher/mixxx/nowplaying`, mode `0700`,
owned by you. No `sudo` is needed for anything except copying the two binaries
into `/usr/bin`.

## Prerequisites

- A Rust toolchain.
- Mixxx, with its library at `~/.mixxx/mixxxdb.sqlite`.
- A V4V music directory (default `~/V4Vmusic`).
- A relay endpoint. `https://api.musicindex.org` for production, or a locally
  built `musicindex-live-relay` for rehearsal.

The publisher uses a fixed dead block while idle or playing non-V4V audio
(ADR 0029). Only its title and its image are settings, `dead_block_title` and `dead_block_image`.

## Arch Package Install

On Arch Linux, use the three packages of ADR 0053:

- `musicindex-live-publisher-git`: the publisher.
- `musicindex-mixxx-now-playing-git`: the Mixxx producer.
- `musicindex-liquidsoap-now-playing-git`: the Liquidsoap producer.

The PKGBUILD builds the newest commit of `master` from GitHub:

```bash
cd path/to/musicindex-live-publisher/packaging/arch
makepkg -Csi
```

See the [Arch package runbook](musicindex-live-publisher-arch-package.md) for
package-specific build, install, upgrade, and removal steps. The manual build
path below is still useful on non-Arch hosts or while debugging.

The Debian packages have these names:

- `musicindex-live-publisher`
- `musicindex-mixxx-now-playing`
- `musicindex-liquidsoap-now-playing`

Each producer package recommends `musicindex-live-publisher`.
The Mixxx producer package also recommends `mixxx`.
The publisher can run on the host or in the Docker image (ADR 0053).

## Quick Mixxx Setup

After you install the binaries, run the setup helper. It provisions the
MusicIndex live item and writes the one-time broadcaster token and the config.
It then starts the packaged units `musicindex-live-publisher@mixxx.service` and
`mixxx-now-playing@mixxx.service`. The helper writes no unit file. The
publisher uses a fixed dead block for idle or non-V4V playback (ADR 0029). No setup flag changes it.

The helper requires the V4V MIDI card. See [MIDI Connector](musicindex-live-publisher-configuration.md#midi-connector).

```bash
setup-mixxx-musicindex
```

The helper writes the config and the tokens under
`~/.config/musicindex-live-publisher/mixxx/` and enables both user services.
To use an event that already exists, add `--event-id` and `--token-file`. To
move units of the earlier helper to the templates, run
`setup-mixxx-musicindex --migrate-units`.

After the start, the helper shows the producer mode, or it says that the
producer waits for Mixxx. The Arch runbook,
[`musicindex-live-publisher-arch-package.md`](musicindex-live-publisher-arch-package.md),
lists the lines.

## Build

```bash
cd ~/build/musicindex-live-publisher
cargo build --release --workspace
```

## Install The Binaries

The only step needing root:

```bash
sudo install -m 0755 target/release/mixxx-now-playing \
  /usr/bin/mixxx-now-playing
sudo install -m 0755 target/release/musicindex-live-publisher \
  /usr/bin/musicindex-live-publisher
sudo install -m 0755 scripts/setup-mixxx-musicindex.sh \
  /usr/bin/setup-mixxx-musicindex
```

## Provision A Live Item

The relay returns the broadcaster token **exactly once** and stores only a
hash. It cannot be recovered. `provision` writes it straight to a `0600` file
and never prints it.

```bash
install -d -m 0700 ~/.config/musicindex-live-publisher/mixxx/tokens
musicindex-live-publisher provision \
  --endpoint https://api.musicindex.org \
  --target default \
  --token-file ~/.config/musicindex-live-publisher/mixxx/tokens/default.token
```

The command prints a `[[target]]` stanza. Keep the `event_id` — listeners
subscribe by it, so changing it later means republishing your RSS live value
block.

Use JSON mode when a control surface provisions the item:

```bash
musicindex-live-publisher provision \
  --endpoint https://api.musicindex.org \
  --target default \
  --token-file ~/.config/musicindex-live-publisher/mixxx/tokens/default.token \
  --json
```

The JSON object contains the token file path. It never contains the token
content. A caller that needs the token reads the token file.

## Configuration

`~/.config/musicindex-live-publisher/mixxx/config.toml`:

```toml
# The unit gives --watch-dir with the same path, and that value applies.
watch_dir = "/run/user/1000/musicindex-live-publisher/mixxx/nowplaying"
endpoint = "https://api.musicindex.org"

[[target]]
name = "default"
event_id = "replace-with-provisioned-event-guid"
token_file = "~/.config/musicindex-live-publisher/mixxx/tokens/default.token"

# The publisher uses the dead block while idle or non-V4V (ADR 0029).
# Only its title and its image are settings: dead_block_title, dead_block_image.
```

Replace `event_id` with the value printed by `provision` before starting the
service. The placeholder will never exist on the relay.

Keep one token file per target under
`~/.config/musicindex-live-publisher/<instance>/tokens/`. The packaged unit
reads these files as the same desktop user and the provision command writes
them with mode `0600`.

A drop file `value_routes` entry uses `recipient_name`, `route_type`, `address`,
and `split`. The `split` is a JSON number. The publisher writes it as a
decimal string in the payload, for example `"100"` or `"49.51"`.
When an unusable drop file replaces a valid file, the publisher sends the dead block (ADR 0029).

See [configuration options](musicindex-live-publisher-configuration.md) for the
full publisher and producer option reference.

To verify that the binary is installed:

```bash
musicindex-live-publisher --version
```

To show the loaded config in a machine-readable form:

```bash
musicindex-live-publisher config show \
  --config ~/.config/musicindex-live-publisher/mixxx/config.toml \
  --json
```

The output shows target names, event IDs, token file paths, and stream
delays. It does not show token content.

## Other Producer Instances

Run only one Mixxx producer. Mixxx has one active desktop history
source. Mixxx uses the `musicindex-live-publisher@mixxx.service` publisher
instance. The `liquidsoap-now-playing` producer can use a separate publisher
instance. See the [AzuraCast host runbook](liquidsoap-now-playing-azuracast.md).
For another producer, start a separate publisher instance:

```bash
install -d -m 0700 ~/.config/musicindex-live-publisher/other-player/tokens
systemctl --user enable --now musicindex-live-publisher@other-player.service
```

That instance reads
`~/.config/musicindex-live-publisher/<instance>/config.toml` and watches
`$XDG_RUNTIME_DIR/musicindex-live-publisher/<instance>/nowplaying`. The
producer must write its drop file there.

## Install The Units

```bash
install -d -m 0755 ~/.config/systemd/user
install -m 0644 systemd/musicindex-live-publisher.service \
  ~/.config/systemd/user/
install -m 0644 systemd/musicindex-live-publisher@.service \
  ~/.config/systemd/user/
install -m 0644 systemd/mixxx-now-playing@.service \
  ~/.config/systemd/user/
systemctl --user daemon-reload
systemd-analyze --user verify ~/.config/systemd/user/musicindex-live-publisher@.service
```

Optional, so the services run without an active login session:

```bash
loginctl enable-linger "$USER"
```

## Rehearse Against A Local Relay First

Strongly recommended before pointing at production, because a payload mistake in
production routes real boosts to real destinations.

```bash
BIND=127.0.0.1:8018 ~/build/musicindex-live-relay/target/release/musicindex-live-relay &

musicindex-live-publisher provision \
  --endpoint http://127.0.0.1:8018 \
  --target default \
  --token-file /tmp/local.token
```

Point a copy of the config at `http://127.0.0.1:8018` with the local
`event_id`, run the publisher in the foreground, play a V4V track, and inspect
what the relay is serving:

```bash
curl -s http://127.0.0.1:8018/v1/liveitems/<event_id>/remoteValue | python3 -m json.tool
```

Check, in order:

1. With no drop file present, the relay serves the **dead block's**
   destination.
2. Playing a V4V track replaces it with the **track's** destinations, and
   `duration` is in seconds.
3. Every destination has a non-empty `address`. A destination without one cannot
   be paid.
4. Stopping the track restores the dead block.
5. Playing a second track changes `blockGuid` but not `eventGuid`.

## Make The State Directory

`setup-mixxx-musicindex` makes this directory. Without the script, make
the state directory of the publisher before the first start:

```bash
install -d -m 0700 ~/.local/state/musicindex-live-publisher/mixxx
```

If this directory is missing and `~/.config/musicindex-live-publisher/mixxx`
exists, systemd 254 or later makes the state directory a symbolic link to the
configuration directory. The show log then goes into the folder of the token
file. `docs/runbooks/liquidsoap-now-playing-azuracast.md` §Make The State
Directory gives the steps to correct an installed link.

## Start

```bash
systemctl --user enable --now musicindex-live-publisher@mixxx.service
systemctl --user enable --now mixxx-now-playing@mixxx.service
systemctl --user status musicindex-live-publisher@mixxx.service
journalctl --user -u musicindex-live-publisher@mixxx.service -f
```

## Observe

```bash
# What the relay is currently serving:
curl -s https://api.musicindex.org/v1/liveitems/<event_id>/remoteValue | python3 -m json.tool

# What the producer wrote:
cat "$XDG_RUNTIME_DIR/musicindex-live-publisher/mixxx/nowplaying/default.json"

# What OBS reads:
cat "$XDG_RUNTIME_DIR/musicindex-live-publisher/mixxx/nowplaying/now-playing.txt"

# Publishes, live:
journalctl --user -u musicindex-live-publisher@mixxx.service -f | grep published
```

A healthy track change logs `published live value payload` with a rising `seq`.

## Check In A Podcast App

This check needs a person. It proves the audio, the display, the destination and the payment. It applies to the
Mixxx stream and to a station. Use v4vmusic.com or Podcast Guru. Station log step 43 used this method.

1. Open the live item of the show in the app, and start the audio.

   The audio plays.

2. Play a V4V track. On a station, wait for a song with routes.

   In the time of the listener delay plus 2 seconds or less, the app shows "artist - title" of the track. The
   2 seconds are the wait for the picture (ADR 0034). With a display path, the app also shows the picture.

3. Read the relay value:

   ```bash
   curl -s https://api.musicindex.org/v1/liveitems/<event_id>/remoteValue | python3 -m json.tool
   ```

   This value changes after the listener delay. Write down the `address` of each destination, and its
   `customKey` and `customValue` when it has them.

4. Send a small boost from the app, for example 100 sats.

5. Open the receipt of the boost in the wallet of the app.

   The destination of the receipt is the `address` of step 3. If the destination has a `customKey`, the TLV
   record with that number has the `customValue`. The TLV record 7629169 has the `guid` of the live item.

6. Play a track that is not V4V. After the listener delay, read the relay value again.

   The only destination is `no-v4v-track@example.invalid` (ADR 0033). A boost then fails, and no artist
   gets it.

If a step shows a different result, record the step and the result. Do not send more boosts.

## Recover From A Revoked Token

The publisher log shows `fatal relay publish failure; stopping publisher` with HTTP `401` or `403`. After five
starts, the unit is `failed`. The reason in the log ends with the relay error code when the relay sends one, for
example `relay returned HTTP 403 Forbidden invalid_token`.

A DJ publisher that uses a grant (ADR 0051) gets HTTP `403` with `invalid_token` when the station operator revokes the grant, or when the grant gets to its end time. This is the usual end of a DJ set, not a fault. Do not use the sequence below. Stop the DJ units, and ask the station operator for a new grant for the next set.

This sequence applies to an event that `provision` made. For a reserved event, a new token needs the admin credential
of the relay (relay ADR 0001). Get the token from the relay operator.

A new token comes with a new event. The listeners of the revoked event get no value, so the RSS feed must change.
The commands use the instance `mixxx`. On a station, use the instance of the station. In steps 1 and 6, use
`liquidsoap-now-playing@INSTANCE.service` in place of the Mixxx producer.

1. Stop the producer:

   ```bash
   systemctl --user stop mixxx-now-playing@mixxx.service
   ```

2. Move the revoked token file. Do not remove it:

   ```bash
   mv ~/.config/musicindex-live-publisher/mixxx/tokens/default.token ~/.config/musicindex-live-publisher/mixxx/tokens/default.token.revoked
   ```

3. Provision a new event:

   ```bash
   musicindex-live-publisher provision --endpoint https://api.musicindex.org --target default --token-file ~/.config/musicindex-live-publisher/mixxx/tokens/default.token
   ```

   The output shows `event_id = "…"`. Write it down.

4. Write the new event into the target. Use the event ID of step 3:

   ```bash
   musicindex-live-publisher target add --config ~/.config/musicindex-live-publisher/mixxx/config.toml --name default --event-id NEW_EVENT_ID --token-file ~/.config/musicindex-live-publisher/mixxx/tokens/default.token --replace
   ```

5. Read the target:

   ```bash
   musicindex-live-publisher config show --config ~/.config/musicindex-live-publisher/mixxx/config.toml --json
   ```

   The target `default` has the new `event_id`. The output has no token.

6. Reset the `failed` state of the publisher unit, then start the two units:

   ```bash
   systemctl --user reset-failed musicindex-live-publisher@mixxx.service
   systemctl --user start musicindex-live-publisher@mixxx.service mixxx-now-playing@mixxx.service
   ```

7. Read the publisher log:

   ```bash
   journalctl --user -u musicindex-live-publisher@mixxx.service -n 20 --no-pager
   ```

   The log shows `configured publish target` with the new event, and no `fatal` line.

8. Read the newest block of the new event:

   ```bash
   curl -s https://api.musicindex.org/v1/liveitems/NEW_EVENT_ID/metadata | python3 -m json.tool
   ```

   With no V4V track, the only destination is `no-v4v-track@example.invalid`.

9. Change the event in the RSS feed of the show to the new event ID.

## Rollback

The relay keeps the last payload that it accepted. Stop the producer first,
so that the publisher sends the dead block (ADR 0029). Stop the publisher
only after the relay shows the dead block.

1. Stop the producer:

   ```bash
   systemctl --user disable --now mixxx-now-playing@mixxx.service
   ```

2. Read the newest block on the relay. Use the `event_id` of the configuration:

   ```bash
   curl -s https://api.musicindex.org/v1/liveitems/<event_id>/metadata | python3 -m json.tool
   ```

   The only destination must be `no-v4v-track@example.invalid` (ADR 0033).
   If the relay shows a track, do not stop the publisher. Read the publisher
   log, and do this step again.

3. Stop the publisher:

   ```bash
   systemctl --user disable --now musicindex-live-publisher@mixxx.service
   ```

## Failure Modes

- **Watch directory is writable by group or other users** — the publisher refuses to start on Unix.
  The error gives the path and the mode in octal. Set the directory mode to `0700`.
- **Drop file owner or mode is not safe** — the publisher checks each drop file against the directory owner recorded at startup.
  It also refuses a drop file that a group or other users can write (ADR 0050 R-READ-4).
  The warning gives the path, the owner UID, the expected UID and the mode. Operate the producer as the directory owner.
  A rejected replacement gives the dead block for the target of the last accepted file at that path.
- **Token file is refused** — the publisher refuses a token file that is a symbolic link, that a group or other users
  can read or write, or that is larger than 4 KiB (ADR 0050 R-READ-4). The error gives the path. Use `chmod 0600` on it.
- **`token_file "%d/<name>" requires CREDENTIALS_DIRECTORY`** — started outside
  a systemd unit that provides credentials. Use `~/.../tokens/<target>.token` or
  an absolute `token_file` for foreground runs.
- **Unit is `failed` with `start-limit-hit`** — five failures in five minutes.
  Almost always a fatal publish result. Check
  `journalctl --user -u musicindex-live-publisher@mixxx -n 50` for the HTTP
  status.
- **HTTP 401 or 403** — the token is wrong or revoked. The service now exits
  non-zero rather than idling silently, so the unit goes `failed`. Use
  §Recover From A Revoked Token.
- **HTTP 404** — the live item no longer exists. Provision a new one and update
  `event_id`, then republish your RSS live value block.
- **Drop files appear but nothing publishes** — confirm `target` in the drop file
  matches a `[[target]]` `name`. A mismatch is logged as
  `drop file for unknown target; publishing the dead block`. The publisher
  sends the dead block for the target of the last accepted file at that path.
- **Producer restarts every 10 seconds** — expected when Mixxx is not running.
  The producer exits cleanly and `Restart=always` retries until Mixxx appears.
- **`config must define at least one target`** — the config file has no
  `[[target]]` stanza. Add one.
- **`ADR 0029: [target.fallback] is removed...`** — the config holds a
  `[target.fallback]` table. Remove that table. The publisher uses the fixed
  dead block.

## Known Gaps

Tracked in the [audit review](../reviews/nowplaying-publisher-audit-review.md).
Fixes 001 to 005 are applied. Open at deployment time:

- The Mixxx producer keeps route results from the MusicIndex API in its cache.
  Restart the Mixxx producer to use changed splits.

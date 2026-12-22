# Liquidsoap Producer On An AzuraCast Host

## Purpose

This runbook installs `liquidsoap-now-playing` and the publisher on a radio host with AzuraCast. One user account
with lingering owns the two units (ADR 0041 §The Template Unit). Lingering is a systemd function: the user services of the account
operate with no login.

The station side comes first. The tutorial `docs/runbooks/musicindex-producer-tutorial.md`, Part 1 steps 1
to 7, gives it. The slot text of step 5 is
`liquidsoap/musicindex-state.liq` in this repository. The package installs it as
`/usr/share/doc/musicindex-live-publisher/liquidsoap/musicindex-state.liq`.

This slot text writes the format `musicindex-liquidsoap-state/2` (ADR 0041 §The State File Contract). It reads only the `Podcast` frames of
musicindex ADR 0086, for example `TXXX:Podcast Item Guid`. It does not read the old `MusicIndex` frames. A file with
only old frames pays nobody. Install this slot text only after HitIt wrote the new frames in all the files of the
station. The operator installs it in the same maintenance window as the Mixxx reader with the new frames.

The steps use two names:

- `INSTANCE` is the instance name of ADR 0041 §The Template Unit. It is the AzuraCast short name with each `_` changed
  to `-`, for example `heycitizens-test-radio`.
- `musicindex` is the user account. You can use a different name.

Replace the two names in each command.

## Check A New Slot Text Before The Restart

Check each new slot text before you save it. When you save, AzuraCast checks the full configuration with
`liquidsoap --check`. A parse error or a type error shows an error message, but AzuraCast keeps the incorrect text,
and the next restart uses it (test station log, step 67). That check does not find an `INSTANCE` that you did not
replace, or a state folder that `azuracast` cannot write. With each of these faults, Liquidsoap starts, but each write
of `state.json` fails. The script of step 2 finds these two faults.

1. As root on the host, put the new slot text in `/root/slot-new.liq`. Replace `INSTANCE` in the new text.
2. Run the check script. On a host with the Debian package:

   ```sh
   musicindex-check-slot-text /root/slot-new.liq
   ```

   On a host with the station bundle of commit `REVISION`:

   ```sh
   sh /root/station-bundle-REVISION/check-slot-text.sh /root/slot-new.liq
   ```

   The last line `Slot text state folder is ready` and exit 0 are correct. For each other result, correct the fault
   that the message gives, and do this step again.
3. Run the segment check of ADR 0045 in the AzuraCast container. First copy `scripts/check-slot-boundaries.sh` and
   `liquidsoap-now-playing/tests/segment-boundaries.json` from the repository to `/root` on the host. Then, as root on
   the host:

   ```sh
   docker cp /root/check-slot-boundaries.sh azuracast:/tmp/check-slot-boundaries.sh
   docker cp /root/segment-boundaries.json azuracast:/tmp/segment-boundaries.json
   docker cp /root/slot-new.liq azuracast:/tmp/slot-new.liq
   docker exec azuracast sh /tmp/check-slot-boundaries.sh /tmp/slot-new.liq /tmp/segment-boundaries.json
   ```

   The last line `RESULT N cases, 0 failed` and exit 0 are correct. For each other result, correct the slot text
   and do this step again. Record the result in the [station log](test-station-log.md) (ADR 0045, ADR 0050
   R-READ-6).
4. Paste the text in the box and click **Save Changes**. If AzuraCast shows an error, it kept the incorrect text. Put
   the old slot text back in the box, click **Save Changes** again, and do not restart.
5. Remove the copies:

   ```sh
   rm /root/slot-new.liq /root/check-slot-boundaries.sh /root/segment-boundaries.json
   docker exec azuracast rm /tmp/slot-new.liq /tmp/check-slot-boundaries.sh /tmp/segment-boundaries.json
   ```

## Prerequisites

- Steps 1 to 7 of the tutorial are complete. `/var/lib/musicindex/azuracast/INSTANCE/state.json` exists, and its
  `written` value increases each second.
- A `.deb` package of this repository. Make it on a different computer (ADR 0019). A small radio host does not have
  the CPU and the memory to make it.
- `liquidsoap-now-playing` operates on the radio host, as the user account, not in the AzuraCast containers. It sends
  HTTPS requests to the route service (ADR 0041 §The Route Lookup), and it uses the OpenSSL library of the
  host. On Debian and Ubuntu this is `libssl3`. The `.deb` package declares it, so `apt install` installs it. On a
  host without `apt`, install the OpenSSL library before the first start.
- The host can open `https://api.musicindex.org`, or the URL of `--route-service`.
- The `event_id` and the broadcaster token file of the station event. Each event has one owner instance (ADR 0016).
- Free memory for AzuraCast at its highest use, and approximately 20 MiB for the two units. On 2026-11-22, a test host
  used all its memory and swap. The kernel then stopped the user manager of the account.
  The cause was 300 `docker-proxy` processes with 960 MiB: AzuraCast publishes 150 ports, and the default Docker
  userland proxy starts two processes for each port. Count them as root:

  ```sh
  ps -C docker-proxy --no-headers | wc -l
  ```

  If the count is large, set `"userland-proxy": false` in `/etc/docker/daemon.json` and restart Docker. The tutorial
  gives this step. §Restart The User Manager gives the recovery after a stop.

## Make The Account

Do these steps as root:

```sh
useradd --create-home --shell /bin/bash musicindex
loginctl enable-linger musicindex
apt install ./musicindex-live-publisher_VERSION_amd64.deb
```

Replace `VERSION` with the version in the file name of the package.

On a host without `apt`, use the station bundle. Make it on a different computer with
`scripts/make-station-bundle.sh`. The script puts the bundle in `target/station-bundle-REVISION/`. Its binaries are
static, so the host needs no OpenSSL library. Copy the folder to the host, and examine it with `sha256sum -c SHA256SUMS`.
Then install the files as root in the bundle folder:

```sh
install -m 0755 musicindex-live-publisher liquidsoap-now-playing /usr/bin/
install -m 0644 musicindex-live-publisher@.service liquidsoap-now-playing@.service /usr/lib/systemd/user/
```

Do not make a folder in the home folder of the account as root. A folder that root owns, for example `~/.config`,
stops `systemctl --user enable`.

## Restart The User Manager

The user manager is the service `user@UID.service`, where `UID` is the user ID of the account. If the kernel stops it
because the host has no free memory, systemd also stops the two units. Lingering does not start the user manager again,
and the publisher stops its keepalive. The relay then removes the value at the end of the lease. This failure pays
nobody incorrectly, but MusicIndex stays off until a person starts the user manager.

Do these steps as root. Replace `UID` with the output of `id -u musicindex`.

```sh
install -d -m 0755 /etc/systemd/system/user@UID.service.d
printf '[Unit]\nStartLimitIntervalSec=0\n\n[Service]\nRestart=on-failure\nRestartSec=10s\n' \
  > /etc/systemd/system/user@UID.service.d/restart.conf
systemctl daemon-reload
systemctl show -p Restart -p StartLimitIntervalUSec user@UID.service
```

The last command must show `Restart=on-failure` and `StartLimitIntervalUSec=0`. After a restart, the user manager
starts the two enabled units. While the host has no free memory, the kernel can stop the user manager again during the
start. `StartLimitIntervalSec=0` removes the start limit, so systemd tries again each 10 seconds until the user
manager operates.

Do the test of this step on a test host only. The test stops MusicIndex for 10 seconds or more:

```sh
systemctl kill --kill-whom=main --signal=SIGKILL user@UID.service
systemctl is-active user@UID.service
```

Run the second command 60 seconds after the first. It must show `active`. On a host with almost no free memory, the start
can use more than one try. On 2026-11-22 the test host used two tries and 32 seconds. If the command shows
`activating`, run it again after 30 seconds. Then do the steps of §Examine The Result.

## Make Sure That The User Manager Operates

From a different computer, log in as the account with SSH:

```sh
ssh musicindex@HOST systemctl --user is-system-running
```

The result must be `running` or `degraded`. With lingering, systemd starts the user manager of the account at boot.
On an SSH login with `UsePAM yes`, `pam_systemd` sets `XDG_RUNTIME_DIR`. This is an inference from the systemd
documents. This step is the test.

If the command gives `Failed to connect to bus`, set the variable and do the step again:

```sh
export XDG_RUNTIME_DIR=/run/user/$(id -u)
systemctl --user is-system-running
```

Do not use `systemctl --user -M` from a different account. Do each step below as the account, in an SSH login.

## Put The Token File On The Host

The token file of the station stays on the radio host, with mode `0600`. Copy it with a method that does not show its
content, for example `scp`. Do not put the token in a command line or in a log.

```sh
install -d -m 0700 ~/.config/musicindex-live-publisher/INSTANCE/tokens
chmod 0600 ~/.config/musicindex-live-publisher/INSTANCE/tokens/default.token
```

Do not copy this token to a DJ computer. The DJ publisher uses a grant of the station event (ADR 0051). `musicindex-producer-tutorial.md` §Before The Set: Prepare The DJ Computer gives the steps.

## Write The Configuration

Write `~/.config/musicindex-live-publisher/INSTANCE/config.toml` (ADR 0016) with the endpoint and the drop
directory:

```toml
endpoint = "https://api.musicindex.org"
# The unit gives --watch-dir with the same path. The commands of
# musicindex-live-publisher read this value.
watch_dir = "/run/user/UID/musicindex-live-publisher/INSTANCE/nowplaying"
```

Replace `UID` with the output of `id -u`.

Then add the target. The producer writes the drop file for the target `default`.

```sh
musicindex-live-publisher target add \
  --config ~/.config/musicindex-live-publisher/INSTANCE/config.toml \
  --name default \
  --event-id EVENT_ID \
  --token-file ~/.config/musicindex-live-publisher/INSTANCE/tokens/default.token
```

Replace `EVENT_ID` with the `event_id` of the station event.

Open `~/.config/musicindex-live-publisher/INSTANCE/config.toml`. In the `[[target]]` table with the name `default`,
add this line:

```toml
display_dir = "/run/user/UID/musicindex-live-publisher/INSTANCE/display"
```

The producer writes `display.json` in this folder (ADR 0041 §What The Producer Writes In `display.json`). The unit makes the folder. Without this line, the relay
gets no display state. Replace `UID` as in the step before.

Examine the result:

```sh
musicindex-live-publisher config show \
  --config ~/.config/musicindex-live-publisher/INSTANCE/config.toml \
  --json
```

The output shows the target `default` and the token file path. It does not show the token.

## Make The State Directory

Make the state directory of the publisher before the first start:

```sh
install -d -m 0700 ~/.local/state/musicindex-live-publisher/INSTANCE
```

Why: the publisher unit sets `StateDirectory=musicindex-live-publisher/%i`. If that directory is missing and
`~/.config/musicindex-live-publisher/INSTANCE` exists, systemd 254 or later makes the state directory a symbolic link
to the configuration directory. The journal then shows "Unit state directory ... missing but matching configuration
directory ... exists". The show log then goes into the folder of the token file.

If the journal showed this message, stop the publisher, remove the link and make the directory:

```sh
systemctl --user stop musicindex-live-publisher@INSTANCE.service
ls -l ~/.local/state/musicindex-live-publisher/
rm ~/.local/state/musicindex-live-publisher/INSTANCE
install -d -m 0700 ~/.local/state/musicindex-live-publisher/INSTANCE
```

Use `rm` only when `ls -l` shows `INSTANCE ->`, which is a link. The show log files are
`showlog/showlog-YYYY-MM-DD.jsonl` in the state directory (ADR 0017). Through the link, they went into the folder
`~/.config/musicindex-live-publisher/INSTANCE/showlog`. Move that folder into the new state directory, if you want to
keep the show log:

```sh
mv ~/.config/musicindex-live-publisher/INSTANCE/showlog ~/.local/state/musicindex-live-publisher/INSTANCE/
systemctl --user start musicindex-live-publisher@INSTANCE.service
```

## Start The Units

The package installs `musicindex-live-publisher@.service` and `liquidsoap-now-playing@.service` in
`/usr/lib/systemd/user/`.

```sh
systemctl --user daemon-reload
systemctl --user enable --now musicindex-live-publisher@INSTANCE.service
systemctl --user enable --now liquidsoap-now-playing@INSTANCE.service
```

The producer unit reads `/var/lib/musicindex/azuracast/INSTANCE/state.json`. For a station without AzuraCast, change
the path with a drop-in file:

```sh
systemctl --user edit liquidsoap-now-playing@INSTANCE.service
```

## Examine The Result

The drop file of the producer:

```sh
cat "$XDG_RUNTIME_DIR/musicindex-live-publisher/INSTANCE/nowplaying/default.json"
```

At a track with the two GUIDs and value routes, the file has `feed_guid`, `track_guid` and `value_routes`. While a
live DJ is on air, the file is not there.

The value on the relay:

```sh
curl -s https://api.musicindex.org/v1/liveitems/EVENT_ID/metadata
```

The log of the two units:

```sh
journalctl --user -u liquidsoap-now-playing@INSTANCE.service -u musicindex-live-publisher@INSTANCE.service -n 50
```

The producer writes one line at each change of the station state. The `path` field gives the state file:

- `station state is fresh; writing the drop file`, at level `INFO`.
- `waiting for the first change of written in the station state; no drop file`, at level `INFO`. This line is
  usual at the start. It stays when Liquidsoap does not write the state.
- `cannot read the station state file; no drop file`, at level `WARN`. The `error` field gives the cause. Make sure
  that the slot text has the correct `INSTANCE`.
- `the station state file is not valid; the drop file stays until the freshness limit`, at level `WARN`.
- `the station state file is not valid; no drop file`, at level `WARN`. The state stayed bad after the freshness limit,
  or the producer had no drop file.
- `unknown Liquidsoap state format; no drop file`, at level `ERROR`. The `format` field gives the value.
- `written in the station state did not change in the freshness limit; no drop file`, at level `WARN`. Liquidsoap
  stopped, or it does not write the state.
- `a live DJ holds the station; no drop file`, at level `INFO`.

## Import Songs And Episodes

Run `station-import` on your computer, not on the station host. Do not install it on
the station host. The station needs only the files that you send with SFTP.

The station bundle has a `station-import` binary for x86-64 Linux. Run it from the
bundle folder, for example `./station-import`. On a different computer, build it from
this repository with `cargo build --release -p station-import`.

First, run a dry run. Replace the feed URLs and selectors with your values:

```sh
station-import --out station-import-output --songs https://example.org/music.xml --episode-feed https://example.org/podcast.xml --episode episode-guid-1 --episode 7 --dry-run
```

Read `manifest.json` first. Examine each item with an `error` value. Examine each entry in `unresolved_splits`.

`flac` is an optional but recommended dependency of `station-import` on your computer (musicindex ADR 0094 §The
Packages). `ffmpeg` is also optional. With `flac` or `ffmpeg` on `PATH`, `station-import` converts a WAV song to
FLAC and tags the FLAC file. The manifest gives the path and the SHA-256 hash of the FLAC file. The WAV file does not
stay in the output folder. Without the two programs, the manifest gives an `error` value for each WAV song that
starts with `cannot convert the WAV song to FLAC`, and the run continues with the other items. For example, on Arch
Linux install `flac` with this command:

```sh
sudo pacman -S flac
```

To write only MP3 files, add `--format mp3` (musicindex ADR 0095). The default is `--format keep`, which keeps the
audio of the feed. With `--format mp3`, `station-import` downloads the MP3 file of the feed when the feed gives one,
and does not encode it again. Else it downloads the audio file of the item and converts it to an MP3 file at
256 kbps with `ffmpeg`.

An item can give more than one audio file: the enclosure and each `podcast:alternateEnclosure`. musicindex-lib gives
the sequence of these files (musicindex ADR 0150 R-SOURCEORDER-1). When a download fails, `station-import` tries the
next source. The `source_url` of the item in `manifest.json` is the source that gave the file.

To change the bit rate, add `--mp3-bitrate KBPS` with a value from 32 to 320. `--mp3-bitrate` is not
valid without `--format mp3`. When you change the format, use a new `--out` folder. Else the file of the old format
stays in the folder, and the manifest does not give it. `--format mp3` does not need `flac`. Without `ffmpeg`, an item that needs a
conversion gets an `error` value that starts with `cannot convert the audio file to MP3`, and the run continues.
For example:

```sh
station-import --out station-import-output --songs https://example.org/music.xml --format mp3 --mp3-bitrate 192 --dry-run
```

An item GUID with characters that are not safe in a file name, for example a URL, gives the file name
`sha256-` and the SHA-256 hex of the GUID. The tags and the manifest keep the item GUID.

Then write the files:

```sh
station-import --out station-import-output --songs https://example.org/music.xml --episode-feed https://example.org/podcast.xml --episode episode-guid-1 --episode 7
```

When an image URL is available, the import writes it in `TXXX:Podcast Image` if the file has no frame with a value
(musicindex ADR 0096 R-IMAGE-3). The station
producer shows that image. A downloaded file that has this frame keeps its value. An item with no image URL gets no
frame. A file that you imported before this change has no frame. Import it again to get the frame.

The import writes `TXXX:Podcast Group` with the value `podcast` when the channel `podcast:medium` of the feed is in the
group `podcast` (musicindex ADR 0149 R-PODSEARCH-5 item 5). A song gets the group of its song feed. An episode gets
the group of its episode feed. A music feed, a video feed and a feed with no medium write no frame, and the station
producer reads that file as music. A downloaded file that has a group frame keeps its value.

A file that you imported before this change has no frame. The payload of that podcast item has no group, so the app
asks the music path. Import the episodes and the songs of podcast feeds again, and send the new files to the station.
The operator runs this import.

The command does not upload files (musicindex ADR 0092 R-STATION-5). Send the `songs/` and `episodes/` folders to the
station with its AzuraCast SFTP account:

1. In AzuraCast, open the station, then Media, then SFTP Users. Add a user if the station has none. The page shows
   the host and the port of the SFTP server. The AzuraCast default port is `2022`.
2. On the computer that ran `station-import`, open the output folder of the import, and connect. Use the user, the
   host and the port of step 1:

   ```sh
   sftp -P 2022 SFTP_USER@radio.heycitizen.xyz
   ```

3. In the `sftp` prompt, send the two folders:

   ```text
   put -r songs
   put -r episodes
   ls songs
   ls episodes
   ```

   The two `ls` commands show each file of the two folders.

4. In AzuraCast, open Media. After the next media scan, the two folders show each file, with the title of the feed.
   They are the files that `ls` showed in step 3.
5. Add the folders to a playlist of the station. Make sure that the station plays a file of each folder.

## Rollback

When the producer stops, the publisher sends the dead block one time (ADR 0029). Stop the publisher only after the
relay shows the dead block.

1. Stop the producer:

   ```sh
   systemctl --user disable --now liquidsoap-now-playing@INSTANCE.service
   ```

2. Read the newest block on the relay. Use the `event_id` of the configuration:

   ```sh
   curl -s https://api.musicindex.org/v1/liveitems/EVENT_ID/metadata | python3 -m json.tool
   ```

   The only destination must be `no-v4v-track@example.invalid` (ADR 0033). If the relay shows a track, do not stop
   the publisher. Read the publisher log, and do this step again.

3. Stop the publisher:

   ```sh
   systemctl --user disable --now musicindex-live-publisher@INSTANCE.service
   ```

To remove the station side, use the section "Remove The Changes" of the tutorial.

## Failure Modes

- **The producer writes no drop file.** Read the last state line of the producer log (§Examine The Result). It gives
  the cause. A value of `format` that is not `musicindex-liquidsoap-state/1` or `musicindex-liquidsoap-state/2`
  gives an `error` line in the log.
- **The producer stops with an ADR 0016 error.** A different producer holds `.producer.lock` in the drop directory.
  Stop the other producer, or give each producer its own instance.
- **A track with routes pays nobody.** The track has no feed GUID or no track GUID (ADR 0024). The publisher log has a
  warning that names the missing field. A file with only the old `MusicIndex` frames has no GUID for this slot text.
  Tag the file again with HitIt.
- **The two units stopped together, and the relay has no value.** The system journal shows `user@UID.service` with
  `Failed with result 'signal'`. Read `journalctl -u user@UID.service` as root. Without the step of §Restart The User
  Manager, start it as root with `systemctl start user@UID.service`. Then find what used the memory.
- **The publisher log names a second sender on the event.** A different publisher sends a payable block on the same
  event (ADR 0023). Stop one of the two.

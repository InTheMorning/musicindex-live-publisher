# Mixxx VPS Log: The Stream Test Stack

Started: 2026-11-25.

This log records the changes on the VPS `bastone.heycitizen.xyz` that serves the Mixxx stream. The host runs the stack
of `~/build/musicindex-stream-test`: Icecast and pure Liquidsoap in Docker, with no AzuraCast. It is a different host
from the AzuraCast test station `radio.heycitizen.xyz`, which has its own [log](test-station-log.md).

The same host also runs the stophammer Compose stack in `/home/citizen/build/stophammer`. That stack includes the
live relay `live-relay`, which the publishers send to. This log also records the changes to that stack that the
publisher work needs.

`musicindex-stream-test` has no Git repository, so this log is the record of its changes. Add a line to
[Pending Changes](#pending-changes) when a decision needs a change on the VPS. Move it to [Steps](#steps) when the
change is on the VPS. Make each change in the same commit as the record that needs it.

This log is advisory. The publisher ADRs own the rules. The stack README (`musicindex-stream-test/README.md`) gives the
signal path and the deploy procedure.

## Starting Point

These facts come from the files in `~/build/musicindex-stream-test` on 2026-11-25. No command ran on the VPS.

- `docker-compose.yml` uses the image `savonet/liquidsoap:v2.4.1`.
- `liquidsoap/radio.liq` reads the Icecast mount `/live` with `input.http` and serves HLS with
  `output.harbor.hls` on port 8080. It has three AAC variants in the `adts` format, with `id3 = true` and
  `id3_version = 4`. Segments are 4 seconds.
- `radio.liq` changes no `settings.encoder.metadata` value.

Observed on 2026-11-29 from the public `status-json.xsl` and the `butt` settings of the operator. No setting changed:

- The one source is `/stream`, MP3 at 128 kbit/s and 48000 Hz, with `listenurl` `http://bastone.heycitizen.xyz:8000/stream`.
  `deploy.sh` and `radio.liq` give the mount `/live`. Thus the VPS uses a value that is not in the stack files. The
  status page does not show the Icecast `burst-size`. The stack default is 65535 bytes, which is 4.1 s at 128 kbit/s.
- `butt` sends to port 8000 with TLS, from the PulseAudio device `pulse`.

Measured on 2026-11-29 from 15:20 to 15:40 EST with a stream client and a relay poller in `.idea/mixxx-measure/`. The
client read `https://bastone.heycitizen.xyz/stream` through nginx. Port 8000 was not available from the sandbox. No
setting changed:

- A new client gets 134,400 bytes in its first 0.25 s. That is 8.4 s of audio at 128 kbit/s, not the 4.1 s of the stack default.
  The measurement does not show if Icecast or nginx holds the bytes.
- The Mixxx event is `DFnUwDM1mzcljaF4pI9Q6w`. The Mixxx target sends no listener delay.
- One clean hard cut by the operator: "Can It Be Done", then "Birdland" at 15:36. The stream has 2.3 s of silence
  before "Birdland". The relay display state changed 2.2 s after this client received the start of "Birdland". The
  payload changed 2.4 s after it. The ICY title came 3.7 s after it in the stream.
- The cut before it is not correct for the measurement. AutoDJ was on, and the deck started late because Mixxx was slow after the
  track load (operator report). Its values were 1.5 s, 1.6 s and 2.7 s.
- Five AutoDJ crossfades: the relay changed 0.6 to 1.3 s before this client received the ICY title.

ADR 0046 check on 2026-11-29 from 21:55 to 22:05 UTC, producer `a3152f8`, Rainbrook on the Icecast stream:

- The operator played two files with the same artist and title, "Artist - TEST", with a stop between them. The relay
  states were seq 1029 with U+2060, seq 1030 `null`, and seq 1031 with no marker. Each play had its art.
- Rainbrook changed to the second play approximately 3 s after the operator heard it (operator report). The ICY title
  comes 3.7 s after the audio on this stream, so the change waits for the title as it must.
- An earlier try used the producer before the fix of `a3152f8`. Each play after a stop got the marker (seq 1021 and
  1022). An earlier try also used files in `/tmp`, which the producer cannot read because of `PrivateTmp=true`. Those
  plays had no art.
- Open: the HLS check of ADR 0046 §Verification After Implementation, in Rainbrook on HLS and with the agent check of
  `TIT2`.

ADR 0046 HLS check on 2026-11-29 from 22:15 to 22:46 UTC, producer `a3152f8`, `butt` 1.47.0. The agent probe
`.idea/sse_probe.py` recorded the time of each relay display event, each Icecast title and each HLS `TIT2`:

- The HLS `TIT2` holds U+2060 as UTF-8, and Rainbrook selects the state of each play with it (Rainbrook Playback
  log, 22:15 to 22:20 UTC).
- From 22:29 to 22:46 UTC, 17 of 18 changes passed: the relay state came first, the Icecast title 0.04 to 2.1 s
  later, and the HLS `TIT2` 3.7 to 6.7 s after the relay state.
- At 22:44:23 UTC, play 665491 ("Artist - TEST", seq 1087) did not go to Icecast or to HLS. The stop (seq 1086)
  came 0.58 s before it. `butt` 1.47.0 reads the song file only when the whole second of its modification time
  changes. Thus it read the empty line and not the play. ADR 0008 §The Song File For `butt` (revision of 2026-11-29)
  and song file time task 001 correct it.
- From 22:17 to 22:19 UTC, Rainbrook logged five relay states with no ICY change. The check of 23:01 UTC explains
  them. The Rainbrook HLS player is approximately 34 s behind the relay, so these states were the states of later
  plays. They arrived before their audio. They are not late. The marker has two values, so play N and play N+2 have
  the same song line. When play N+2 arrives while play N plays, Rainbrook selects play N+2 early, because the newest
  equal key wins. In this test, play N+2 was the same file as play N, so the screen showed no difference.
- Check of 23:01 to 23:11 UTC with producer `a115be0` (ADR 0008 revision of 2026-11-29): all 21 plays got to
  Icecast and HLS. Four plays came less than 1 s after their stop. Rainbrook changed approximately 3 s after the audio
  each time (operator report).
- Open: at 23:07:27 UTC, Rainbrook could not download the image of play 665513 (Michael Jackson, seq 1121) in three
  attempts. The relay accepted the display state at 23:06:53, so the relay held the image then. At 23:07:09 the
  publisher sent the next display state. Inference: relay ADR 0011 §The Retention Rule then removed the image, 18 s
  before the HLS listener needed it. The Rainbrook session has the question.
- The Icecast status page shows U+2060 as "â" plus two control characters. The Icecast stream to Rainbrook was
  correct in the check of 21:55 UTC.

## Pending Changes

| # | Change | Owner of the rule | Status |
| --- | --- | --- | --- |
| V1 | Change the Liquidsoap image to `savonet/liquidsoap:v2.4.6`, the version of the test station. The facts of ADR 0036 §Context come from the 2.4.6 source. The research repository has no 2.4.1 source, so the cover rule of 2.4.1 is not verified. | Publisher ADR 0036 | Withdrawn 2026-12-01. ADR 0047 puts no picture in the Mixxx HLS stream. |
| V2 | In `radio.liq`, before the output: remove `apic` from `settings.encoder.metadata.cover`, and add `apic` to `settings.request.metadata_decoders.recode.exclude`. | Publisher ADR 0036 §The Liquidsoap Settings | Withdrawn 2026-12-01. ADR 0047 puts no picture in the Mixxx HLS stream. |
| V3 | In `radio.liq`, a test only: at each ICY title change, put in the metadata with the key `APIC` and a fixed JPEG. The JPEG is less than 512 KiB. After 1 second, put in the same metadata with no `APIC`. | Publisher ADR 0036 §Before Acceptance item 1 | Withdrawn 2026-12-01. ADR 0047 moves the first test to the test station. |
| V4 | The tagger of ADR 0009 gives the picture of each Mixxx song from the relay display state. It replaces the fixed picture of V3. | Publisher ADR 0009, ADR 0036 §The VPS Stack | Withdrawn 2026-11-29. ADR 0046 removes the tagger from the Mixxx path. |

## Steps

| # | Date (UTC) | Step | Source | Result |
| --- | --- | --- | --- | --- |
| S1 | 2026-11-25 22:29 | Backed up the relay state file to `/home/citizen/live-relay-backup/reserved-items-20261125.sqlite3` (mode 0600). Added `docker-compose.override.yml` to the stophammer folder, with the named volume `live-relay-state` at `/var/lib/musicindex-live-relay`. Created the volume `stophammer_live-relay-state` with the Compose labels and filled it from the backup (owner 100:101, modes 0700 and 0600). | Relay ADR 0001; stophammer `docs/operations.md` §Ephemeral And Reserved Live Items. `deploy-live-relay.sh` refused the deploy of relay `e4ac9c7` with no volume. | `docker compose config` shows the mount. The reserved list before the change had 2 items: `DFnUwDM1mzcljaF4pI9Q6w` and `Nx7Pcae5FVqzwZtMDZiXFw`. |
| S2 | 2026-11-25 22:31 | Deployed relay `e4ac9c7` with `deploy-live-relay.sh`. | Relay ADR 0011, publisher ADR 0034 | `restored=2`, and the public health URL gave 200. At 22:33 the two items gave `200` for `/metadata`. |

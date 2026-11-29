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

## Pending Changes

| # | Change | Owner of the rule | Status |
| --- | --- | --- | --- |
| V1 | Change the Liquidsoap image to `savonet/liquidsoap:v2.4.6`, the version of the test station. The facts of ADR 0036 §Context come from the 2.4.6 source. The research repository has no 2.4.1 source, so the cover rule of 2.4.1 is not verified. | Publisher ADR 0036 | Open |
| V2 | In `radio.liq`, before the output: remove `apic` from `settings.encoder.metadata.cover`, and add `apic` to `settings.request.metadata_decoders.recode.exclude`. | Publisher ADR 0036 §The Liquidsoap Settings | Open |
| V3 | In `radio.liq`, a test only: at each ICY title change, put in the metadata with the key `APIC` and a fixed JPEG. The JPEG is less than 512 KiB. After 1 second, put in the same metadata with no `APIC`. | Publisher ADR 0036 §Before Acceptance item 1 | Open. Remove the fixed picture after the test. |
| V4 | The tagger of ADR 0009 gives the picture of each Mixxx song from the relay display state. It replaces the fixed picture of V3. | Publisher ADR 0009, ADR 0036 §The VPS Stack | Withdrawn 2026-11-29. ADR 0046 removes the tagger from the Mixxx path. |

## Steps

| # | Date (UTC) | Step | Source | Result |
| --- | --- | --- | --- | --- |
| S1 | 2026-11-25 22:29 | Backed up the relay state file to `/home/citizen/live-relay-backup/reserved-items-20261125.sqlite3` (mode 0600). Added `docker-compose.override.yml` to the stophammer folder, with the named volume `live-relay-state` at `/var/lib/musicindex-live-relay`. Created the volume `stophammer_live-relay-state` with the Compose labels and filled it from the backup (owner 100:101, modes 0700 and 0600). | Relay ADR 0001; stophammer `docs/operations.md` §Ephemeral And Reserved Live Items. `deploy-live-relay.sh` refused the deploy of relay `e4ac9c7` with no volume. | `docker compose config` shows the mount. The reserved list before the change had 2 items: `DFnUwDM1mzcljaF4pI9Q6w` and `Nx7Pcae5FVqzwZtMDZiXFw`. |
| S2 | 2026-11-25 22:31 | Deployed relay `e4ac9c7` with `deploy-live-relay.sh`. | Relay ADR 0011, publisher ADR 0034 | `restored=2`, and the public health URL gave 200. At 22:33 the two items gave `200` for `/metadata`. |

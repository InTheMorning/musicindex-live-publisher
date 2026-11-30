# User Journeys

This document is advisory. It states no rule. It walks the paths of the
persons who operate this repository, one step at a time. It records what each
step shows, how the operator knows that the step worked, and what occurs when
the step fails. The method is the `drunk-user-design` skill: the operator is
tired and busy, but competent.

The walk of 2026-11-29 used the runbooks and the code, not a live install. A
person must do the over-the-shoulder tasks at the end to make sure that it is correct.
`internal-map.md` shows the parts that each step uses.

## Who Uses This Repository

| Person | Goal | Main documents |
|---|---|---|
| Home DJ | Plays music in Mixxx, and each listener boost pays the artist of the track that plays. | `musicindex-live-publisher-arch-package.md`, `musicindex-live-publisher-configuration.md`, `musicindex-live-publisher-deploy.md` |
| Station operator | Runs an AzuraCast station that pays the song in each episode and each song file. | `musicindex-producer-tutorial.md`, `liquidsoap-now-playing-azuracast.md` |
| Live DJ | Takes the event of a station for a live set, then gives it back. | `musicindex-producer-tutorial.md`, ADR 0023 |
| Listener | Hears the stream and boosts in a podcast app. The listener does not touch this repository. Each journey ends at what the listener gets. | none |

All runbooks are in `docs/runbooks/`.

## J1. Home DJ: First Setup

| Step | The operator does | Sign that the step worked | If the step fails |
|---|---|---|---|
| 1 | Builds and installs the Arch package with `makepkg -Csi` in `packaging/arch`. | The terminal shows `MusicIndex live publisher was installed.` | The Arch runbook gives the recovery for each known build fault. |
| 2 | Reboots, then runs `cat /proc/asound/cards`. | Card 31 has the ID `V4V`. | `setup-mixxx-musicindex` stops and says that the card exists only after a reboot. |
| 3 | In Mixxx, selects the mapping MusicIndex V4V Connector on `VirMIDI 31-0`, and sets Track duplicate distance to `0`. | No sign at this step. The sign comes at step 5. | The producer uses the history-only mode. |
| 4 | Runs `setup-mixxx-musicindex`. | It shows `Live item provisioned.`, the event ID, two `Started:` lines and the producer mode. | When the configuration names an event that is not a placeholder, the script stops and changes nothing. It offers `--force`. |
| 5 | Reads the logs of the two units with `journalctl --user`. | The publisher shows `configured publish target`. The producer shows `connector mode`. | The producer shows `history-only mode` with the cause, the payment result and the next step. |
| 6 | Plays a V4V track, then reads the drop file and `/remoteValue` of the relay. | The drop file has the two GUIDs and routes. The publisher shows `published live value payload`. | Without the two GUIDs, the publisher sends the dead block. A tag read fault gives a warning with the path and the cause. |
| 7 | Opens a podcast app and boosts (deploy runbook §Check In A Podcast App). | The boost receipt has the destination of the relay value. | The runbook says to record the step and send no more boosts. |

Interruption: if the operator stops step 4 after `provision` and before the
configuration write, the token file exists but the configuration does not.
A second run then stops on the token file. Its message gives the command
that resumes with the event ID and the token file.

## J2. Home DJ: A Normal Show

| Step | The operator does | What the listener gets |
|---|---|---|
| 1 | Starts Mixxx. The producer unit starts in at most 10 s. | The dead block, `No V4V track playing`. A payment to it fails (ADR 0033). |
| 2 | Plays a V4V track with the two GUIDs. | A track block with the title "artist - title". A boost pays the routes of the track. |
| 3 | Plays a track that is not V4V. | The dead block. The producer reports the track with empty routes (ADR 0014). |
| 4 | Stops the deck that plays. | With the connector: the dead block. In the history-only mode: the last track stays payable until its time limit. |
| 5 | Closes Mixxx. | The dead block. The publisher shows `producer lock freed; publishing the dead block for each target`. |

The operator hears the track in steps 2 and 3. The operator cannot hear which
block the listener gets. A track with a tag fault sounds correct but gets the
dead block.

## J3. Station Operator: First Setup On AzuraCast

| Step | The operator does | Sign that the step worked | If the step fails |
|---|---|---|---|
| 1 | Runs `scripts/make-station-bundle.sh` on a different computer, copies the bundle, and runs `sha256sum -c SHA256SUMS`. | `The bundle is in …`, and each checksum is `OK`. | A changed working tree stops the script, and the message tells what to do. |
| 2 | Runs `station-import` with `--dry-run`, reads `manifest.json`, then runs it again with no `--dry-run`. | The line `songs: …, episodes: …, errors: …, unresolved splits: …`. | An item fault gives exit status 1. Unresolved splits do not change the exit status. |
| 3 | Uploads `songs/` and `episodes/` with `sftp`. | `ls` in `sftp` shows each file. AzuraCast Media shows the files after its scan. | The runbook gives no recovery. |
| 4 | Makes a backup, makes the state folder and adds the bind mount to `docker-compose.override.yml`. | `docker compose config` shows the two paths. | The tutorial gives no recovery. |
| 5 | Runs `docker compose up -d`, then makes `.test` in the container. | The file `.test` is in the host folder. | The tutorial gives no recovery. |
| 6 | Pastes the slot text, sets `INSTANCE`, saves, and restarts broadcasting. | `written` in `state.json` increases. `hls_id3_dump.py` shows `musicindex.hls/2` frames. The audio plays. | A parse fault can stop Liquidsoap and the station. An `INSTANCE` that is not changed stops each state write, with no message. |
| 7 | Makes the account `musicindex` with linger, and installs the binaries and the units. | `systemctl --user is-system-running` gives `running` or `degraded`. | The runbook gives the recovery for `Failed to connect to bus`. |
| 8 | Copies the token, then runs `target add` and adds `display_dir`. | `target default written`. `config show --json` shows the target and no token. | A missing token file stops the check of the target. |
| 9 | Makes the state folder, then starts the publisher unit and the producer unit. | The producer waits for a change of `written`. | A missing or stale state removes the drop file. The producer log gives the cause in one line. |
| 10 | Reads the drop file, the relay snapshot and the logs. | A song has the two GUIDs and routes. A jingle gets the dead block. | The app check and the boost check need a person. |

## J4. Live DJ Takeover

ADR 0023 owns this journey.

| Step | The operator does | Result |
|---|---|---|
| 1 | Sets up the DJ computer with the token of the station event: `setup-mixxx-musicindex --event-id … --token-file … --no-start`. | The script writes the configuration and starts no unit. |
| 2 | Connects the DJ audio to AzuraCast. | The state gets `live = true`. The station producer removes its drop file and releases its lock. The station publisher sends the dead block. |
| 3 | Starts the DJ units with `systemctl --user start`. | The DJ block replaces the dead block. A dead block of the station that arrives after it stays at most one keepalive interval. |
| 4 | Ends the set: stops the DJ producer, examines the relay, stops and disables the DJ publisher, and disconnects. | The station state gets `live = false`. The station producer takes the lock again and writes the track that plays. |

Risk: the DJ producer can run after the set. Its payable block can then
replace the dead block of a station track that is not V4V. The listener then pays the DJ
track during station audio. ADR 0023 records this risk.

The tutorial gives one procedure for the start and the end of the set. The
station side has no operator step (ADR 0041).

## J5. Recovery From A Failure

| Failure | What the operator sees | Next step that the operator must find |
|---|---|---|
| Incorrect or revoked token | `fatal relay publish failure; stopping publisher`. After 5 starts, the unit is `failed`. | Deploy runbook §Recover From A Revoked Token. A reserved event needs the relay operator. |
| The relay does not have the event | HTTP `404`, fatal. | Provision a new event, change `event_id`, and change the RSS feed. |
| The relay does not have the snapshot | `republishing the last accepted payload`. | None. The publisher recovers at the next keepalive. |
| Route service is down, Mixxx | `route lookup failed`, with the two GUIDs. | The producer uses the routes of the file. It does not try again for the current play. |
| Route service is down, station | `route lookup failed`, with the two GUIDs. | None. The producer tries again after 30 s. A chapter with no route pays nobody. |
| Mixxx stops | `producer lock freed; publishing the dead block for each target`. | Start Mixxx again. A crash and a usual close show the same lines. |
| A different instance holds the lock | The message names the holder and says to stop it first. The Mixxx producer exits with status 3, and systemd does not start it again. | Stop the other producer. Do not remove the lock file. |

## Friction Points

The list starts with the worst. The rank comes from payment harm first, then
loss of a token, then loss of air time, then operator work. Each item is an
observation from the walk, not a decision. A correction that changes behavior
needs a task or an ADR. A corrected item keeps its number and says where
the correction is.

1. **The DJ producer can run after the set (J4).** The listener can pay a DJ
   track during station audio. Proposal: one end-of-set procedure with the
   unit names and a relay check before the station gets the event back.
   Corrected on 2026-11-29: the tutorial §DJ Takeover has the procedure. The
   DJ units start with `start`, not `enable`. At the end of the set, the DJ
   disables them and makes sure that they are stopped.
2. **The Mixxx block comes about 2 s after the audio (J1 step 4).**
   `setup-mixxx-musicindex` writes no delay, so the delay is `0`. The
   measurement of 2026-11-29 (`mixxx-vps-log.md`) used one clean hard cut.
   The block came 2.4 s after a stream client received the cut. A
   podcast app adds its own buffer, so the block comes nearer to the audio
   there. A delay above `0` makes the block later. The ADR 0037 calculation
   with the measured burst gives 8 s, so it does not apply to the Mixxx path.
   Corrected on 2026-11-29: the configuration runbook, §Stream Delay, says
   to keep the delay at `0` for Mixxx.
3. **An invalid replacement drop file keeps the last block.** The watcher
   skips an invalid file or an unknown target with a warning
   (`src/watcher.rs`). The last block stays payable while the producer lock
   is held. Inference: the risk is small, because the producers write
   atomically. Proposal: decide the correct block for this condition.
   Corrected on 2026-11-29 (operator choice): when a file that the publisher
   cannot use replaces a valid file, the publisher publishes the dead block.
   ADR 0029 §Publisher Behavior has the rule. A test in `tests/watcher.rs`
   examines it.
4. **The history-only mode changes the stop behavior (J2 step 4).** The
   message gives the reason but not the result: a stopped deck stays payable
   until its time limit. Proposal: say the payment result and the recovery in
   the message. Corrected on 2026-11-29: the warning has the fields `result`
   and `next_step`. The configuration runbook, §Producer Mode In The Log,
   lists them.
5. **Mixxx payment faults are silent at the default settings (J1 step 6,
   J5).** The tag read fault and the route lookup fault show only with
   `--verbose`, and the unit does not give `--verbose`. Corrected on
   2026-11-29: each fault is a warning at the default log level. An
   unreadable file gives `cannot read the tags of the track file`, with the
   path and the cause. A route lookup fault gives `route lookup failed`. The
   configuration runbook, §Producer Mode In The Log, lists the two lines.
   On the Mixxx computer on 2026-11-29, two files in `/tmp` each gave the
   tag read warning with the path.
6. **An interruption during provision can leave a token with no
   configuration (J1 step 4).** Proposal: a resume path that uses the saved
   event and token. Corrected on 2026-11-29 (operator choice): the stop on
   the token file gives the full command with `--event-id` and
   `--token-file`. The event ID is in the output of the earlier run. A test
   in `tests/setup_helper.rs` examines it.
7. **The rollback steps stop the publisher with the producer.** The two
   runbooks stop the two units in one block. The publisher must send the dead
   block first. Corrected on 2026-11-29: the two rollback sections stop the
   producer, examine the relay, then stop the publisher.
8. **A fault in the slot text can stop the station (J3 step 6).** The box has
   no name, and an `INSTANCE` that is not changed fails with no message.
   Proposal: a check of the text before the restart.
   Open on 2026-11-29: the operator did not make a selection. The
   recommendation is a script, like `scripts/check-slot-boundaries.sh`, that
   runs in the station container. It refuses the placeholder `INSTANCE` and
   makes sure that the state folder is present.

   Result of 2026-11-29 (station log step 67): AzuraCast runs
   `liquidsoap --check` on the full configuration at each save. A parse
   error or a type error gives an error with the Liquidsoap output. But the
   incorrect text stays saved, and the next restart uses it. `--check` does
   not catch `INSTANCE` or a missing state folder. Thus the script does not
   parse the text.
9. **No runbook gives the app check and the boost check (J1 step 7, J3 step
   10).** Corrected on 2026-11-29: the deploy runbook §Check In A Podcast
   App compares the boost receipt with the relay value.
10. **The token recovery has no full sequence (J5).** Proposal: one sequence
    for the token, the target, `reset-failed`, the restart and the relay
    check. Corrected on 2026-11-29: the deploy runbook §Recover From A
    Revoked Token.
11. **"Started" does not prove that the producer runs (J1 step 4).** The
    script examines only the publisher. Proposal: examine the producer and
    its mode. Corrected on 2026-11-29: the script stops when the producer
    unit failed. It shows the producer mode, or it says that the producer
    waits for Mixxx. Tests in `tests/setup_helper.rs` examine it.
12. **The missing station output has many causes with no message (J3 step
    9).** Proposal: one log line for each change of the state, with its cause.
    Corrected on 2026-11-29: `liquidsoap-now-playing` writes one line at each
    change of the state condition. The station runbook, §Examine The Result,
    lists the lines.
13. **The configuration runbook names the old unit.** It gives
    `journalctl --user -u mixxx-now-playing`. The unit is
    `mixxx-now-playing@<instance>.service`. Corrected on 2026-11-29.
14. **The display procedure starts only the producer again.** The publisher
    reads `display_dir` at startup, so it must also start again. Corrected
    on 2026-11-29: the procedure restarts the two units.
15. **The install message gives the setup command before the reboot.**
    `setup-mixxx-musicindex` stops when the card is missing. Corrected on
    2026-11-29: the message gives the reboot as step 1.
16. **The upload step has no command and no sign (J3 step 3).** Corrected
    on 2026-11-29: the station runbook gives the `sftp` commands and the
    signs.
17. **`setup-mixxx-musicindex` does not make the state folder.** The deploy
    runbook makes it before the first start. Without the folder, systemd 254
    or a subsequent version makes it a link to the configuration folder.
    The show log then goes into the folder of the token file. Corrected on 2026-11-29: the
    script makes the folder before it writes the configuration. A test in
    `tests/setup_helper.rs` examines it.

## Over-The-Shoulder Tasks

Give the task to a person who does not know the system. Say nothing. Record
each stop and each wrong step as a fault.

J1:

1. "Install the package and get the producer into the connector mode."
2. "Play one payable track, and prove that your podcast app can pay its
   artist."
3. "Play a track that is not V4V, stop the deck and close Mixxx. Prove that
   the last artist is not payable now."

J3:

1. "Import one song and one episode. Put them in the playlist of the
   station, and prove that they play."
2. "Install the slot text. Prove that the station plays and writes a fresh
   state."
3. "Start the station units. Prove that a song is payable and that a jingle
   pays nobody."

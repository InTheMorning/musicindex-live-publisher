# ADR 0056: Agents Reach The Test Station As An Admin Account

- Status: Accepted on 2026-12-20 by the operator. The orchestrator session relayed the decision.
- Date: 2026-12-20
- Uses: ADR 0032. This repository operates the test station. This record adds the access rules of that work.
- Bar: opposite choice by mistake. On 2026-12-20 an agent sent files to `/root` as a tar stream of the folder `.`
  (test station log, step 88). The tar of root set `/root` to UID 1000 and mode 755, and sshd then refused the root
  key. Without a record, an agent can log in as root and write to a home folder again.
- Class: situational. It describes the access to one host, `radio.heycitizen.xyz`.

## Context

Before this record, each agent step on the test station used root SSH with the key `.local-keys/linode_test`. The
agents put the bundles, the imports and the backups in `/root`.

Root is the account of each repair. A fault in `/root` or in the root key stops each agent step and each repair
through SSH. The operator then needs the Linode console. On 2026-12-20 that occurred: the operator repaired `/root` in
the console.

The publisher and the producers run as the account `musicindex` (step 5). Liquidsoap runs in the AzuraCast container.
A fault in the account `musicindex` must not stop the access of the agents.

## Decision

### R-ACCESS-1: The Admin Account

- Agents log in as the account `stationadmin`, with the key `.local-keys/station_admin`. That folder is not in Git.
- `stationadmin` is not `musicindex` and not root. It has a shell, a home folder and the sudoers file
  `/etc/sudoers.d/stationadmin` with `stationadmin ALL=(ALL) NOPASSWD: ALL`, mode 0440.
- An agent uses `sudo` for each command that needs root. For a user unit of `musicindex`, the agent uses
  `sudo -u musicindex XDG_RUNTIME_DIR=/run/user/1000 systemctl --user ...`.

### R-ACCESS-2: No Write To A Home Folder

- An agent does not write to `/root` or to a home folder, and does not change the owner or the mode of a home folder.
- Only the setup of `stationadmin` in §Setup writes to a home folder. It writes `~stationadmin/.ssh/authorized_keys` one time.
- Staging goes to `/var/tmp/musicindex-staging/REVISION`, where `REVISION` is the short commit of the bundle. The
  agent makes the folder with `mkdir -p` as `stationadmin`, so `stationadmin` owns it.
- Backups of binaries, station settings and media also go to the staging folder of the step.

### R-ACCESS-3: Safe Copies

- An agent does not extract an archive that holds the entry `.` or `./` over a folder that exists.
- An agent copies files with `scp` or `rsync` to the staging folder. A tar stream holds named files only, for example
  `tar -C DIR -cf - FILE1 FILE2`.
- After each copy, the agent runs `stat -c '%U:%G %a %n'` on the target folder, on `/root` and on `/home/stationadmin`.
  `/root` must be `root:root 700`.

### R-ACCESS-4: A Second Session Before An Access Change

Before each change to the sshd configuration, a home folder or a sudoers file, the agent opens a second SSH session
and keeps it open. The agent closes it only after a new login and a `sudo -n true` pass.

### R-ACCESS-5: Root Stays The Fallback Of The Operator

- Root SSH with `.local-keys/linode_test` stays. It is the fallback of the operator.
- An agent uses it only to repair `stationadmin`, and records the repair in the station log.

### R-ACCESS-6: The Services Do Not Change

This record does not change the account of the publisher or of the producers, which is `musicindex`. It does not
change Liquidsoap in the AzuraCast container.

## Setup

Do these steps one time, as root, with the second session of R-ACCESS-4:

1. On the agent computer, make the key: `ssh-keygen -t ed25519 -N '' -C stationadmin -f .local-keys/station_admin`.
2. On the host: `useradd -m -s /bin/bash stationadmin`.
3. Put the public key in `/home/stationadmin/.ssh/authorized_keys` with `install`: folder mode 700, file mode 600,
   owner `stationadmin`.
4. Write `/etc/sudoers.d/stationadmin` with mode 0440, and check it with `visudo -cf`.
5. From the agent computer, log in as `stationadmin`, and run `sudo -n true`.
6. Run `stat` on `/root` and `/home/stationadmin`.

## Rejected Alternatives

- Root SSH for each step, with more precautions. The fault of step 88 came from one command. The same fault in a different
  home folder stops only that account, and root stays as the repair path.
- The account `musicindex` with sudo. A fault in that account then stops the services and the access together.
- Staging in `/tmp`. The host can delete the files in `/tmp` at a restart, and a step can use the files after a restart.

## Consequences

- The station log records each new step with `stationadmin`.
- The earlier files in `/root` stay. An agent does not move them (R-ACCESS-2).
- The orchestrator changes the SSH command in `research_notes/azuracast/station-operations-brief.md` of
  musicindex-research.

## Open Checks

- Operator choice, 2026-12-20: until the operator makes `stationadmin` with §Setup, agents continue the station
  work as root, with R-ACCESS-2 and R-ACCESS-3. R-ACCESS-5 does not change. The auto mode check of the agent refused
  the setup command, so the operator runs §Setup.

## Verification

- Manual check, because a test of this repository cannot connect to the host: the station log records the setup, a login
  as `stationadmin`, a `sudo -n true` and the `stat` results of R-ACCESS-3.

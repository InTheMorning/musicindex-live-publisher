# ADR 0053: The Publisher And The Producers Are Separate Packages

- Status: Accepted on 2026-12-15 by the operator.
- Date: 2026-12-15
- Changes: ADR 0019 items §1 items 2 to 5, §3 item 1 and §Checks.
- Bar: crosses repositories. HitIt names the packages in its PKGBUILD and in
  its `.deb`. A package name is also difficult to change after a release.
- Class: situational. It describes one package layout.
- Operator choice, 2026-12-15: a producer package recommends the publisher
  package. It does not require it.
- Operator choice, 2026-12-15: the producer packages have the names
  `musicindex-mixxx-now-playing` and `musicindex-liquidsoap-now-playing`.

## Context

The code of the publisher and the code of the two producers is separate. The
publisher does not start a producer. A producer writes files in a folder,
and the publisher reads them (ADR 0016). The crate `now-playing-drop` is
linked into each binary, so it is not a package dependency.

The packages do not show this separation:

- The PKGBUILD makes one package with the publisher and `mixxx-now-playing`.
  It does not have `liquidsoap-now-playing`.
- The `.deb` holds the three binaries and the files of the two producers.
- ADR 0019 §1 item 2 says that the two lists are the same. They are not.

Thus an AzuraCast station host gets the Mixxx files and the MIDI module
files. A Mixxx computer gets the Liquidsoap files from the `.deb`.

The repository has no release tag. No `.deb` was released. The Arch package
`musicindex-live-publisher-git` is installed on the test station and on the
computer of the operator.

Terms:

- A **split package** is an Arch PKGBUILD that makes more than one package
  from one source and one build. This is an established term of makepkg.
- `Recommends` is a Debian field. apt installs a recommended package by
  default. `optdepends` is the Arch field for an optional package. pacman
  does not install it. These are established terms.

## Decision

### R-SPLIT-1: Three Packages From One Source

The repository makes three packages from one workspace build:

| Package | Contents |
| --- | --- |
| `musicindex-live-publisher` | `musicindex-live-publisher`, `musicindex-live-publisher.service`, `musicindex-live-publisher@.service`, the example `config.toml`, `README.md`, the deploy runbook and the configuration runbook. The PKGBUILD also has the Arch runbook. |
| `musicindex-mixxx-now-playing` | `mixxx-now-playing`, `mixxx-now-playing@.service`, `setup-mixxx-musicindex`, the two MIDI module files of ADR 0006, the two Mixxx controller files and the example `hitit-config.toml`. |
| `musicindex-liquidsoap-now-playing` | `liquidsoap-now-playing`, `liquidsoap-now-playing@.service`, `musicindex-check-slot-text`, `musicindex-state.liq` and the AzuraCast runbook. |

1. Each file goes in one package only.
2. The documents keep their folder
   `/usr/share/doc/musicindex-live-publisher/`.
3. The binaries, the units and the installed paths do not change.
4. `station-import` is not in a package, as now.

### R-SPLIT-2: The Dependencies

1. Each producer package recommends `musicindex-live-publisher`. The `.deb`
   uses `Recommends`. The PKGBUILD uses `optdepends`. A producer can thus
   run on the host while the publisher runs in the Docker image of
   ADR 0019 §2.
2. `musicindex-mixxx-now-playing` recommends `mixxx`.
3. The publisher package recommends no producer.
4. The producer units keep `Wants=` for the publisher unit. A missing unit
   file does not stop a `Wants=` unit.
5. `setup-mixxx-musicindex` stops with the message "install
   musicindex-live-publisher first" when it cannot find the publisher. This
   is the current behavior.

### R-SPLIT-3: The PKGBUILD Is A Split Package

1. `packaging/arch/PKGBUILD` has `pkgbase=musicindex-live-publisher-git` and
   the three names of R-SPLIT-1 with the suffix `-git`.
2. Each package has one `package_NAME()` function with the files of
   R-SPLIT-1.
3. `musicindex-mixxx-now-playing-git` provides and conflicts with
   `mixxx-now-playing`. The publisher package no longer does.
4. `musicindex-live-publisher.install` goes with the package that installs
   the MIDI module files.
5. `makepkg -Csi` installs the three packages. A host that has the old
   package gets the new packages in one pacman step, so each file moves to
   its new package. An operator who does not want a producer removes its
   package after the install.

### R-SPLIT-4: cargo-deb Makes Three `.deb` Files

1. The root `Cargo.toml` gives the publisher `.deb`.
   `mixxx-now-playing/Cargo.toml` and `liquidsoap-now-playing/Cargo.toml`
   each have a `[package.metadata.deb]` section with the name of R-SPLIT-1.
2. The build command is `cargo build --release --locked --workspace`. Then
   `cargo deb --no-build --locked` runs once for each of the three crates.
3. The asset lists of the three `.deb` files and the three `package_NAME()`
   functions are the same, without the Arch runbook. A change to one list
   changes the other list in the same commit.
4. No `.deb` was released, so the `.deb` files need no `Replaces` and no
   `Breaks` field.

### R-SPLIT-5: The Release Workflow

1. The job `deb` of `.github/workflows/release.yml` builds the three `.deb`
   files and attaches each to the release.
2. The job examines each `.deb`. It fails when a binary or a unit of
   R-SPLIT-1 is missing. It fails when a producer `.deb` does not recommend
   `musicindex-live-publisher`, or when the Mixxx `.deb` does not recommend
   `mixxx`.
3. The Docker image does not change.

### R-SPLIT-6: HitIt Names The Mixxx Producer Package

This rule is a request to HitIt. A HitIt record owns its packages.

HitIt controls the `mixxx-now-playing@` units and calls the setup helper. Its
PKGBUILD and its `.deb` thus name `musicindex-mixxx-now-playing` next to
`musicindex-live-publisher`, with the same field that HitIt uses now.

## Verification

Mechanical:

1. The job `deb` of R-SPLIT-5 item 2 passes on the first tag.
2. A local `cargo deb` for each crate makes a `.deb` with the files of
   R-SPLIT-1. `dpkg-deb --contents` shows no file in two `.deb` files.
3. A local `makepkg` makes three packages. `pacman -Qlp` shows no file in
   two packages.

Manual, because the CI has no Arch host and no Mixxx computer:

1. On the test station, `makepkg -Csi` replaces the old package with the
   three packages. The units of the instances that exist start again.
2. On a Mixxx computer, `pacman -R musicindex-liquidsoap-now-playing-git`
   removes only the Liquidsoap files. A Mixxx show still publishes.

## Not Decided

- A package for `station-import`.

## Consequences

- An AzuraCast station host installs the publisher and the Liquidsoap
  producer, without the Mixxx and MIDI files.
- ADR 0019 gets a "Changed by" line for this record.
- `docs/runbooks/musicindex-live-publisher-arch-package.md` and the deploy
  runbook name the three packages.
- HitIt changes its package fields (R-SPLIT-6).

## References

- ADR 0006, ADR 0016, ADR 0019, ADR 0021, ADR 0041.
- musicindex ADR 0084 R-PACKAGE-2 and R-PACKAGE-3.

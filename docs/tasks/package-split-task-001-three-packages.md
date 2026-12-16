# Package Split Task 001: Three Packages

Status: Complete - 2026-12-15. The main session reviewed the diff, ran the
gate and ran criteria 1 to 5.

Operator choice, 2026-12-15 (main session): `tests/units.rs` read the Mixxx
unit in the root `Cargo.toml`. It now reads `mixxx-now-playing/Cargo.toml`.
The producer packages also depend on `ca-certificates`, and the Arch
Liquidsoap package on `openssl`, because each producer makes HTTPS requests.
The Arch Mixxx package also provides `musicindex-mixxx-now-playing` for
HitIt (R-SPLIT-6).

All criteria are mechanical. This task changes only the files in §Files To
Change. The main session changes the ADRs, the index and `AGENTS.md`.

## Goal

The PKGBUILD and cargo-deb make the three packages of ADR 0053 R-SPLIT-1:
`musicindex-live-publisher`, `musicindex-mixxx-now-playing` and
`musicindex-liquidsoap-now-playing`.

Read these documents first:

- `docs/adr/0053-the-publisher-and-the-producers-are-separate-packages.md`,
  all sections.
- `docs/adr/0019-debian-package-and-docker-image.md` §1 and §3.
- `packaging/arch/PKGBUILD`, `packaging/arch/musicindex-live-publisher.install`,
  `[package.metadata.deb]` in the root `Cargo.toml`, and the job `deb` of
  `.github/workflows/release.yml`.

## Base components

| Component | Status | Location | Reason |
| --- | --- | --- | --- |
| Arch package | extend | packaging/arch/PKGBUILD | Change the one `package()` into three `package_NAME()` functions. Keep `pkgver()`, `prepare()`, `build()`, `check()` and `options=(!lto)`. |
| Arch install message | extend | packaging/arch/musicindex-live-publisher.install | The Mixxx producer package uses it (R-SPLIT-3 item 4). Change only the first line of the message. |
| Publisher `.deb` | extend | Cargo.toml | Remove the producer files from the asset list. |
| Producer `.deb` sections | extend | mixxx-now-playing/Cargo.toml | Add `[package.metadata.deb]`, with the pattern of the root section. |
| Station `.deb` section | extend | liquidsoap-now-playing/Cargo.toml | Add `[package.metadata.deb]`, with the pattern of the root section. |
| Release job | extend | .github/workflows/release.yml | The job `deb` builds and examines three `.deb` files. |

## Steps

1. In `packaging/arch/PKGBUILD`:
   - Set `pkgbase=musicindex-live-publisher-git` and
     `pkgname=(musicindex-live-publisher-git musicindex-mixxx-now-playing-git musicindex-liquidsoap-now-playing-git)`.
     Keep `_pkgbase=musicindex-live-publisher` for the source folder.
   - Keep the common fields: `pkgver`, `pkgrel`, `arch`, `url`, `license`,
     `makedepends`, `source`, `sha256sums` and `options`.
   - Move `depends`, `optdepends`, `provides`, `conflicts`, `install` and
     `pkgdesc` into each `package_NAME()` function, with the values of
     R-SPLIT-2 and R-SPLIT-3:
     - Publisher: `provides=("musicindex-live-publisher=${pkgver}")`,
       `conflicts=('musicindex-live-publisher')`. No `optdepends`. No
       `install`.
     - Mixxx producer: `provides=("mixxx-now-playing=${pkgver}")`,
       `conflicts=('mixxx-now-playing')`, `optdepends` for
       `musicindex-live-publisher` and `mixxx`, and
       `install=musicindex-live-publisher.install`.
     - Liquidsoap producer: `optdepends` for `musicindex-live-publisher`.
   - Each `package_NAME()` installs the files of R-SPLIT-1 for its package,
     at the paths that the PKGBUILD uses now. Each package installs
     `LICENSE` to `/usr/share/licenses/$pkgname/LICENSE`.
   - The Liquidsoap package also installs
     `scripts/check-slot-text.sh` as `/usr/bin/musicindex-check-slot-text`,
     `liquidsoap/musicindex-state.liq` to
     `/usr/share/doc/musicindex-live-publisher/liquidsoap/`, and
     `docs/runbooks/liquidsoap-now-playing-azuracast.md` to
     `/usr/share/doc/musicindex-live-publisher/`. These are the paths of the
     current `.deb`.
2. In `packaging/arch/musicindex-live-publisher.install`, change the first
   line of the message to "The MusicIndex Mixxx producer was installed."
   Add one line after it: "It needs musicindex-live-publisher on this
   computer or in the Docker image (ADR 0053)."
3. In the root `Cargo.toml`, keep in `assets` only the publisher files of
   R-SPLIT-1. Remove `recommends`. Change `extended-description` to name
   only the publisher.
4. In `mixxx-now-playing/Cargo.toml`, add `license = "AGPL-3.0-only"` to
   `[package]`. Add `[package.metadata.deb]` with
   `name = "musicindex-mixxx-now-playing"`, the fields `maintainer`,
   `copyright`, `license-file`, `section` and `priority` of the root
   section, `depends = "$auto, bash, systemd"`,
   `recommends = "musicindex-live-publisher, mixxx"` and the Mixxx files of
   R-SPLIT-1. Asset source paths are relative to the crate folder, thus
   `../systemd/...`. The binary source is
   `target/release/mixxx-now-playing`. cargo-deb finds it in the workspace
   target folder.
5. In `liquidsoap-now-playing/Cargo.toml`, add `[package.metadata.deb]` with
   `name = "musicindex-liquidsoap-now-playing"`, the same common fields,
   `depends = "$auto, bash, systemd"`,
   `recommends = "musicindex-live-publisher"` and the Liquidsoap files of
   R-SPLIT-1.
6. In `.github/workflows/release.yml`, the job `deb`:
   - Runs `cargo build --release --locked --workspace` one time. Then it runs
     `cargo deb --no-build --locked`,
     `cargo deb --no-build --locked -p mixxx-now-playing` and
     `cargo deb --no-build --locked -p liquidsoap-now-playing`.
   - Examines each `.deb` by its package name. Each error message names
     ADR 0053 and the `Cargo.toml` to change. It checks the binary and the
     unit of each package, `musicindex-state.liq` in the Liquidsoap `.deb`,
     `Recommends` of R-SPLIT-2 items 1 and 2, and that no path is in two
     `.deb` files.
   - Attaches the three `.deb` files.
7. Add `scripts/check-package-split.sh`. It takes the folder of the built
   `.deb` files, or the folder of the built Arch packages with `--arch`. It
   lists the files of each package with `dpkg-deb --contents` or
   `bsdtar -tf`, and exits with code 1 when a file path that is not a
   folder is in two packages or when a file of the R-SPLIT-1 table is
   missing. The release job of step 6 calls it for the `.deb` files. Each
   error message names ADR 0053 R-SPLIT-1.
8. In `docs/runbooks/musicindex-live-publisher-arch-package.md`, name the
   three packages, their provides, and the remove command for each
   package. In `docs/runbooks/musicindex-live-publisher-deploy.md`, name the
   three packages where it names the package. Write in Simplified Technical
   English.
9. Set the status line of this file to
   `Implemented - DATE, pending review`.

## Files To Change

- `packaging/arch/PKGBUILD`, `packaging/arch/musicindex-live-publisher.install`.
- `Cargo.toml` (root), `mixxx-now-playing/Cargo.toml`,
  `liquidsoap-now-playing/Cargo.toml`. Only the sections of steps 3 to 5.
  `Cargo.lock` must not change.
- `.github/workflows/release.yml`.
- `scripts/check-package-split.sh` (new).
- `docs/runbooks/musicindex-live-publisher-arch-package.md`,
  `docs/runbooks/musicindex-live-publisher-deploy.md`.
- This task file, the status line only.

## Acceptance Criteria

All criteria are mechanical. The delegate runs items 1 to 4. The main
session runs item 5, because it needs a commit.

1. `cargo build --release --locked --workspace`, then the three
   `cargo deb --no-build --locked` commands of step 6 make three `.deb`
   files in `target/debian/`.
2. `scripts/check-package-split.sh target/debian` exits with code 0. Each
   `.deb` has the files of R-SPLIT-1 for its package.
3. `dpkg-deb --field` shows `Recommends` of R-SPLIT-2 for each `.deb`, and
   `Package` with the names of R-SPLIT-1.
4. `bash -n` passes for `PKGBUILD` and for `scripts/check-package-split.sh`.
   `makepkg --printsrcinfo` in `packaging/arch/` lists the three
   `pkgname` values.
5. The main session builds the PKGBUILD from a local commit and runs
   `scripts/check-package-split.sh --arch` on the three packages.
6. The gate passes:

```bash
cargo build --workspace
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check
```

## Rules For The Delegate

- Write each comment and each document line in Simplified Technical
  English. The skill is `/home/citizen/.agents/skills/asd-ste100/SKILL.md`.
- Do not commit. Leave the change in the working tree. The main session
  reads the diff, runs the checks and commits.
- Do not run `makepkg` with `-i`, `pacman` or `sudo`. Do not install a
  package.
- Do not change a file that is not in §Files To Change. If the task needs a
  different file or a design decision, stop and report.
- Put a temporary file in `target/`, not in `/tmp`. Delete it at the end.
  The `.deb` files in `target/debian/` can stay.

#!/usr/bin/env bash
# ADR 0053 R-SPLIT-1 owns the package file lists.
set -euo pipefail

arch=false
if [[ ${1:-} == --arch ]]; then
  arch=true
  shift
fi
fail() {
  echo "ADR 0053 R-SPLIT-1: $*" >&2
  exit 1
}
[[ $# == 1 && -d $1 ]] || fail "Use $0 [--arch] PACKAGE_FOLDER."
declare -A manifests=(
  [musicindex-live-publisher]=Cargo.toml
  [musicindex-mixxx-now-playing]=mixxx-now-playing/Cargo.toml
  [musicindex-liquidsoap-now-playing]=liquidsoap-now-playing/Cargo.toml
)
declare -A packages=() owners=() present=()
shopt -s nullglob
if $arch; then
  archives=("$1"/*.pkg.tar.*)
else
  archives=("$1"/*.deb)
fi
for archive in "${archives[@]}"; do
  [[ $archive != *.sig ]] || continue
  if $arch; then
    metadata=$(bsdtar -xOf "$archive" .PKGINFO) || fail "Cannot read $archive. Check packaging/arch/PKGBUILD."
    name=$(awk '$1 == "pkgname" {print $3}' <<< "$metadata")
    name=${name%-git}
  else
    name=$(dpkg-deb --field "$archive" Package) || fail "Cannot read $archive. Check Cargo.toml."
  fi
  [[ -n ${manifests[$name]:-} ]] || fail "Unknown package $name. Check Cargo.toml or packaging/arch/PKGBUILD."
  manifest=${manifests[$name]}
  [[ -z ${packages[$name]:-} ]] || fail "Two archives have package $name. Check $manifest."
  packages[$name]=$archive
  if $arch; then
    contents=$(bsdtar -tf "$archive") || fail "Cannot list $archive. Check packaging/arch/PKGBUILD."
    paths=$contents
  else
    contents=$(dpkg-deb --contents "$archive") || fail "Cannot list $archive. Check $manifest."
    paths=$(awk '$1 !~ /^d/ {print $6}' <<< "$contents")
  fi
  printf '%s\n' "$contents"
  while IFS= read -r path; do
    path=${path#./}
    [[ -n $path && $path != */ ]] || continue
    if $arch; then
      case $path in .PKGINFO|.BUILDINFO|.MTREE|.INSTALL) continue ;; esac
    fi
    [[ -z ${owners[$path]:-} ]] || fail "$path is in ${owners[$path]} and $name. Check $manifest."
    owners[$path]=$name
    present["$name:$path"]=1
  done <<< "$paths"
done
for name in "${!manifests[@]}"; do
  [[ -n ${packages[$name]:-} ]] || fail "Package $name is missing. Check ${manifests[$name]}."
done
while read -r name path; do
  if ! $arch && [[ $path == */musicindex-live-publisher-arch-package.md ]]; then
    continue
  fi
  [[ -n ${present[$name:$path]:-} ]] || fail "$name has no $path. Check ${manifests[$name]} or packaging/arch/PKGBUILD."
done <<'FILES'
musicindex-live-publisher usr/bin/musicindex-live-publisher
musicindex-live-publisher usr/lib/systemd/user/musicindex-live-publisher.service
musicindex-live-publisher usr/lib/systemd/user/musicindex-live-publisher@.service
musicindex-live-publisher usr/share/doc/musicindex-live-publisher/examples/config.toml
musicindex-live-publisher usr/share/doc/musicindex-live-publisher/README.md
musicindex-live-publisher usr/share/doc/musicindex-live-publisher/musicindex-live-publisher-deploy.md
musicindex-live-publisher usr/share/doc/musicindex-live-publisher/musicindex-live-publisher-configuration.md
musicindex-mixxx-now-playing usr/bin/mixxx-now-playing
musicindex-mixxx-now-playing usr/bin/setup-mixxx-musicindex
musicindex-mixxx-now-playing usr/lib/systemd/user/mixxx-now-playing@.service
musicindex-mixxx-now-playing usr/lib/modules-load.d/musicindex-v4v-midi.conf
musicindex-mixxx-now-playing usr/lib/modprobe.d/musicindex-v4v-midi.conf
musicindex-mixxx-now-playing usr/share/mixxx/controllers/MusicIndex-V4V-Connector.midi.xml
musicindex-mixxx-now-playing usr/share/mixxx/controllers/MusicIndex-V4V-Connector.js
musicindex-mixxx-now-playing usr/share/doc/musicindex-live-publisher/examples/hitit-config.toml
musicindex-liquidsoap-now-playing usr/bin/liquidsoap-now-playing
musicindex-liquidsoap-now-playing usr/bin/musicindex-check-slot-text
musicindex-liquidsoap-now-playing usr/lib/systemd/user/liquidsoap-now-playing@.service
musicindex-liquidsoap-now-playing usr/share/doc/musicindex-live-publisher/liquidsoap-now-playing-azuracast.md
musicindex-liquidsoap-now-playing usr/share/doc/musicindex-live-publisher/liquidsoap/musicindex-state.liq
musicindex-live-publisher usr/share/doc/musicindex-live-publisher/musicindex-live-publisher-arch-package.md
FILES

#!/bin/sh
# Check the musicindex_dir line of a new slot text before the operator saves it in AzuraCast
# (slot check task 001, ADR 0041 §The State File Contract). The AzuraCast save parses the slot text, but it
# does not find the placeholder INSTANCE or a state folder that the account azuracast cannot write
# (test station log, step 67). Run this script as root on the AzuraCast host.
#
# Usage: check-slot-text.sh SLOT_TEXT [CONTAINER]
#   SLOT_TEXT  the new slot text, with INSTANCE replaced
#   CONTAINER  the AzuraCast container, azuracast by default
# Exit 0 when the folder is ready, 1 for a fault in the slot text or the folder, 2 for a usage error.
# The script does not read the generated liquidsoap.liq, which holds the station API key and passwords.
set -u

usage() {
  printf 'Usage: %s SLOT_TEXT [CONTAINER]\n' "${0##*/}" >&2
  exit 2
}

[ "$#" -ge 1 ] && [ "$#" -le 2 ] || usage
slot_text=$1
container=${2:-azuracast}
[ -f "$slot_text" ] && [ -r "$slot_text" ] || usage

musicindex_dir=$(awk '
  /^musicindex_dir = "/ {
    value = substr($0, length("musicindex_dir = \"") + 1)
    sub(/".*/, "", value)
    print value
    exit
  }
' "$slot_text")

if [ -z "$musicindex_dir" ]; then
  printf 'ADR 0041 §The State File Contract: no musicindex_dir line was found. Add the musicindex_dir line from the reference slot text.\n' >&2
  exit 1
fi

case "$musicindex_dir" in
  *INSTANCE*)
    printf 'ADR 0041 §The State File Contract: musicindex_dir has the placeholder INSTANCE. Replace INSTANCE with the instance name, for example heycitizens-test-radio.\n' >&2
    exit 1
    ;;
esac

if ! docker exec "$container" test -d "$musicindex_dir"; then
  printf 'ADR 0041 §The State File Contract: folder %s is missing from container %s. Create the folder in the container mount.\n' "$musicindex_dir" "$container" >&2
  exit 1
fi
if ! docker exec -u azuracast "$container" test -w "$musicindex_dir"; then
  printf 'ADR 0041 §The State File Contract: azuracast cannot write in folder %s. Give azuracast write access to the folder.\n' "$musicindex_dir" >&2
  exit 1
fi
printf 'Slot text state folder is ready: %s\n' "$musicindex_dir"

#!/usr/bin/env bash
# Stage the BellCraft Nightly-only handoff for the Arch packager.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
source_tree="$1"
work="$2"
destination="$3"
basename="$4"
stage="$work/$basename"

mkdir -p "$work"
cp -R "$source_tree" "$stage"
# package.sh stages bin/bellcraft-nightly alongside bin/bellcraft for tar/AppImage; remove it from
# the Arch handoff so arch-package.sh can rename bin/bellcraft -> bin/bellcraft-nightly cleanly.
rm -f "$stage/bin/bellcraft-nightly"
mkdir "$stage/bin/.bellcraft-nightly"
mv "$stage/bin/bellcraft" "$stage/bin/.bellcraft-nightly/bellcraft"
awk -v real='"$(dirname "$0")/.bellcraft-nightly/bellcraft"' '{ gsub(/@REAL_BIN@/, real); print }' \
  "$here/nightly-package-launch.sh" >"$stage/bin/bellcraft"
chmod 755 "$stage/bin/bellcraft"
tar -C "$work" -czf "$destination/$basename.tar.gz" "$basename"
echo "wrote $destination/$basename.tar.gz"

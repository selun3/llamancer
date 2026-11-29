#!/usr/bin/env bash
# Run under Debian with dpkg tools and the matching target architecture.
set -euo pipefail
version=${1:?Supply the release version}
output=${2:?Supply an output directory}
root=$(mktemp -d)
trap 'rm -rf -- "$root"' EXIT
cp -a /package-root/usr "$root/"
arch=$(dpkg --print-architecture)
mkdir -p "$root/DEBIAN"
ln -s ../../licenses/llamancer/LICENSE "$root/usr/share/doc/llamancer/copyright"
gzip -n -9 -c "$root/usr/share/doc/llamancer/CHANGELOG.md" > "$root/usr/share/doc/llamancer/changelog.gz"
cat > "$root/DEBIAN/control" <<CONTROL
Package: llamancer
Version: $version-1
Section: utils
Priority: optional
Architecture: $arch
Maintainer: Llamancer contributors <35337584+selun3@users.noreply.github.com>
Depends: libc6 (>= 2.39), libgcc-s1
Homepage: https://github.com/selun3/llamancer
Description: Terminal control center for local llama.cpp inference
 Manage GGUF models, local inference, and coding agent sessions.
CONTROL
(cd "$root" && find usr -type f -print0 | sort -z | xargs -0 md5sum > DEBIAN/md5sums)
dpkg-deb --root-owner-group --build "$root" "$output/llamancer_${version}-1_${arch}.deb"

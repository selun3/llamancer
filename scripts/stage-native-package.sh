#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

root=${1:?Usage: stage-native-package.sh ABSOLUTE_ROOT ABSOLUTE_BINARY}
binary=${2:?Supply the Llamancer binary}
[[ "$root" = /* && "$binary" = /* ]]

install -Dm755 "$binary" "$root/usr/bin/llamancer"
install -Dm644 LICENSE "$root/usr/share/licenses/llamancer/LICENSE"
python3 scripts/stage-documentation.py "$root/usr/share/doc/llamancer"
python3 scripts/collect-notices.py "$root/usr/share/licenses/llamancer/third-party-notices"
install -Dm644 packaging/systemd/llamancer.service "$root/usr/lib/systemd/user/llamancer.service"
sed -i 's|%h/.cargo/bin/llamancer|/usr/bin/llamancer|' "$root/usr/lib/systemd/user/llamancer.service"
install -Dm644 assets/hex.svg "$root/usr/share/icons/hicolor/scalable/apps/llamancer.svg"
install -dm755 "$root/usr/share/man/man1"
gzip -n -9 -c packaging/man/llamancer.1 > "$root/usr/share/man/man1/llamancer.1.gz"

#!/usr/bin/env bash
set -euo pipefail
version=${1:?Supply the expected version}
binary=/usr/bin/llamancer
test "$("$binary" --version)" = "llamancer $version"
test -s /usr/share/licenses/llamancer/LICENSE
test -s /usr/share/licenses/llamancer/third-party-notices/inventory.json
gzip -t /usr/share/man/man1/llamancer.1.gz
test -s /usr/share/icons/hicolor/scalable/apps/llamancer.svg
grep -Fx 'ExecStart=/usr/bin/llamancer serve' /usr/lib/systemd/user/llamancer.service
python3 tests/package_documentation.py /usr/share/doc/llamancer
home=$(mktemp -d)
trap 'rm -rf -- "$home"' EXIT
env -i PATH=/usr/bin:/bin HOME="$home" XDG_CONFIG_HOME="$home/config" XDG_DATA_HOME="$home/data" \
    XDG_STATE_HOME="$home/state" XDG_CACHE_HOME="$home/cache" \
    python3 tests/terminal_smoke.py "$binary"
env -i PATH=/usr/bin:/bin HOME="$home" XDG_CONFIG_HOME="$home/config" XDG_DATA_HOME="$home/data" \
    XDG_STATE_HOME="$home/state" XDG_CACHE_HOME="$home/cache" \
    python3 tests/modal_navigation.py "$binary"

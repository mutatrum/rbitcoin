#!/usr/bin/env bash
# Print a ram-disk mount for TMPDIR, or nothing when this host is not
# Darwin. Store tests flush for real; on macOS that flush is F_FULLFSYNC
# and a ram disk returns without waiting on the machine's disk. Linux CI
# uses tmpfs for the same reason. The required `macos` smoke step stays
# on disk.
set -euo pipefail

if [[ "$(uname -s)" != "Darwin" ]]; then
  exit 0
fi

# 512-byte sectors. 3 GiB fits the standard macos-26 runner (7 GiB RAM).
# APFS keeps a set_len past 4 GiB sparse. HFS+ would allocate that hole
# and fill this disk.
sectors="${RBTC_TEST_RAMDISK_SECTORS:-6291456}"
dev="$(hdiutil attach -nomount "ram://${sectors}" | awk 'NF { print $1; exit }')"
test -n "$dev"
diskutil erasevolume APFS rbtc-test "$dev" >/dev/null
# APFS mounts the synthesized volume, not the ram device itself.
mount="$(diskutil info rbtc-test | awk -F': +' '/Mount Point/ { print $2; exit }')"
test -n "$mount"
printf '%s\n' "$mount"

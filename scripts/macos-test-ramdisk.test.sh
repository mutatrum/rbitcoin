#!/usr/bin/env bash
# Contract: the script prints a mount only on Darwin, and the macos job
# points TMPDIR at that mount for the workspace suite. Store flushes stay real.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
RUN="$ROOT/scripts/macos-test-ramdisk.sh"
PASS=0
FAIL=0
source "$ROOT/scripts/contract-assert.sh"

WORK="$(mktemp -d "${TMPDIR:-/tmp}/rbtc-ramdisk-test.XXXXXX")"
trap 'rm -rf -- "$WORK"' EXIT
mkdir -p "$WORK/bin"

cat >"$WORK/bin/uname" <<'EOF'
#!/bin/sh
echo Darwin
EOF
cat >"$WORK/bin/hdiutil" <<'EOF'
#!/bin/sh
echo "/dev/disk9"
EOF
cat >"$WORK/bin/diskutil" <<'EOF'
#!/bin/sh
if [ "$1" = "info" ]; then
  echo "Mount Point: /Volumes/rbtc-test"
fi
exit 0
EOF
mkdir -p "$WORK/bin-linux"
cat >"$WORK/bin-linux/uname" <<'EOF'
#!/bin/sh
echo Linux
EOF
chmod +x "$WORK/bin/uname" "$WORK/bin/hdiutil" "$WORK/bin/diskutil" "$WORK/bin-linux/uname"

# `bash` runs the script so a stripped PATH cannot hide the interpreter.
got="$(PATH="$WORK/bin:$PATH" bash "$RUN")"
assert_ok "darwin prints the ram disk mount" test "$got" = "/Volumes/rbtc-test"

# Linux uname takes the fallback and must not call hdiutil.
plain="$(PATH="$WORK/bin-linux:$PATH" bash "$RUN")"
assert_ok "a non-darwin host prints nothing" test -z "$plain"

assert_ok "ram disk is APFS so a sparse set_len stays a hole" \
  grep -q 'erasevolume APFS' "$RUN"

# Run the macos `ram disk` step. A grep for the script name stays
# green if that step stops writing TMPDIR.
ram_disk_step_body() {
  awk '
    /^  macos:/ { in_job = 1; next }
    in_job && /^  [a-z]/ { exit }
    in_job && /^      - name: ram disk$/ { in_step = 1; next }
    in_step && /^        run: \|$/ { in_body = 1; next }
    in_body && !/^          / { exit }
    in_body { sub(/^          /, ""); print }
  ' "$ROOT/.github/workflows/ci.yml"
}
# A comment that repeats the setting must not count. The line is the
# active key, with nothing after it.
macos_job() {
  awk '/^  macos:/{p=1;next} p&&/^  [a-z]/{exit} p' "$ROOT/.github/workflows/ci.yml"
}
assert_ok "macos job caches workspace crates under a new key" bash -c '
  set -euo pipefail
  job=$1
  printf "%s\n" "$job" | grep -Eq "^[[:space:]]+cache-workspace-crates: \"true\"$"
  printf "%s\n" "$job" | grep -Eq "^[[:space:]]+prefix-key: v2-ws$"
  # A stamp saved after a rebuild can describe sources the workspace cache
  # never stored. Rewinding checkout mtimes onto that cache runs stale tests.
  if printf "%s\n" "$job" | grep -Eq "macos-test-freshen|macos-src"; then
    exit 1
  fi
' _ "$(macos_job)"

assert_ok "macos job ram disk step writes TMPDIR" bash -c '
  body=$1; root=$2; envfile=$3; pathbin=$4
  test -n "$body"
  : >"$envfile"
  (cd "$root" && GITHUB_ENV="$envfile" PATH="$pathbin:$PATH" bash -c "$body")
  grep -qx "TMPDIR=/Volumes/rbtc-test" "$envfile"
' _ "$(ram_disk_step_body)" "$ROOT" "$WORK/github-env" "$WORK/bin"

echo "macos-test-ramdisk: $PASS passed, $FAIL failed"
((FAIL == 0))

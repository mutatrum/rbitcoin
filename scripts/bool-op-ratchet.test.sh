#!/usr/bin/env bash
# Contract: a new production boolean && or || fails. A drop passes.
# Closures, borrows, comments, strings, and cfg(test) items do not count.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
PY="$ROOT/scripts/bool-op-ratchet.py"
FIX="$ROOT/lint/bool-op-ratchet/fixtures"
PASS=0
FAIL=0
source "$ROOT/scripts/contract-assert.sh"

assert_fail "a new && above the baseline fails" \
  python3 "$PY" --root "$FIX/over" --baseline baseline.txt
assert_ok "a matching count passes" \
  python3 "$PY" --root "$FIX/match" --baseline baseline.txt
assert_ok "a lower count passes" \
  python3 "$PY" --root "$FIX/under" --baseline baseline.txt
assert_ok "a closure || is not a boolean or" \
  python3 "$PY" --root "$FIX/closure" --baseline baseline.txt
assert_ok "cfg(test) operators are not counted" \
  python3 "$PY" --root "$FIX/cfg-test" --baseline baseline.txt
assert_ok "operators in strings and comments are not counted" \
  python3 "$PY" --root "$FIX/text" --baseline baseline.txt
assert_ok "a leading && is a borrow, not a boolean and" \
  python3 "$PY" --root "$FIX/borrow" --baseline baseline.txt
assert_fail "raw as a variable name is a boolean operand" \
  python3 "$PY" --root "$FIX/keyword" --baseline baseline.txt
assert_fail "a raw identifier is one value" \
  python3 "$PY" --root "$FIX/raw-ident" --baseline baseline.txt
assert_fail "a string literal is a value on the left of &&" \
  python3 "$PY" --root "$FIX/literal-and" --baseline baseline.txt
assert_ok "a lifetime is not a value in front of &&" \
  python3 "$PY" --root "$FIX/lifetime" --baseline baseline.txt
assert_ok "|| after an if statement is a closure" \
  python3 "$PY" --root "$FIX/stmt-or" --baseline baseline.txt
assert_fail "&& after an else block is a boolean operator" \
  python3 "$PY" --root "$FIX/block-and" --baseline baseline.txt

# Git mode: the work tree against --base. A split passes. A new || fails.
d="$(mktemp -d)"
git -C "$d" init -q -b master
git -C "$d" config user.email "bool-op@example.com"
git -C "$d" config user.name "bool-op"
mkdir -p "$d/crates/demo/src"
printf 'fn f(a: bool, b: bool) -> bool { a && b }\n' >"$d/crates/demo/src/lib.rs"
git -C "$d" add crates
git -C "$d" commit -q -m base
printf 'fn f(a: bool, b: bool) -> bool { if a { if b { return true; } } false }\n' >"$d/crates/demo/src/lib.rs"
git -C "$d" add crates
git -C "$d" commit -q -m split
assert_ok "splitting && into ifs passes against the parent" \
  python3 "$PY" --root "$d" --base HEAD^1
printf 'fn f(a: bool, b: bool) -> bool { a || b || a }\n' >"$d/crates/demo/src/lib.rs"
assert_fail "adding || fails against the parent" \
  python3 "$PY" --root "$d" --base HEAD
rm -rf "$d"

if [[ "$FAIL" -ne 0 ]]; then
  echo "bool-op-ratchet.test.sh: $PASS passed, $FAIL failed" >&2
  exit 1
fi
echo "bool-op-ratchet.test.sh: $PASS passed"

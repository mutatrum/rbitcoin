#!/usr/bin/env python3
"""Per-file ceiling for production boolean && and ||.

cargo-mutants swaps those two operators. A new one in production source
fails. A file whose count drops passes without a baseline edit, so a
split into separate ifs lands on its own.

The count is tokens, not equivalence. Closures (`||` with no value on
the left), `#[cfg(test)]` items, tests/, benches/, comments, and strings
are skipped. `&&` with no value on the left is a borrow (`&&x`), not a
boolean and.

Default compares the work tree to the merge-base with origin/master.
`--base REV` compares to that commit. `--baseline FILE` compares to a
frozen file (fixtures).
"""

import argparse
import importlib.util
import io
import os
import shutil
import subprocess
import sys
import tarfile
import tempfile

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), ".."))

# Words that do not produce a value. A `||` after one of these is a closure.
NON_EXPR = {
    "if",
    "else",
    "while",
    "loop",
    "for",
    "in",
    "match",
    "return",
    "break",
    "continue",
    "move",
    "async",
    "let",
    "mut",
    "fn",
    "struct",
    "enum",
    "impl",
    "trait",
    "where",
    "pub",
    "crate",
    "mod",
    "use",
    "as",
    "ref",
    "type",
    "const",
    "static",
    "unsafe",
    "dyn",
    "extern",
    "box",
    "yield",
    "become",
    "super",
    "raw",
    "safe",
    "gen",
    "abstract",
}


def _load_unwrap():
    path = os.path.join(os.path.dirname(__file__), "unwrap-ratchet.py")
    spec = importlib.util.spec_from_file_location("unwrap_ratchet", path)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


UNWRAP = _load_unwrap()


def _scan(text: str, prev: str) -> tuple[int, str]:
    """Count boolean && / ||. `prev` is 'expr' when the left side is a value."""
    n = 0
    i = 0
    length = len(text)
    while i < length:
        c = text[i]
        if c.isspace():
            i += 1
            continue
        if text.startswith(("||", "&&"), i) and not text.startswith(("||=", "&&="), i):
            if prev == "expr":
                n += 1
            prev = "other"
            i += 2
            continue
        if c in ")]}?":
            prev = "expr"
            i += 1
            continue
        if c.isalpha() or c == "_":
            j = i + 1
            while j < length and (text[j].isalnum() or text[j] == "_"):
                j += 1
            word = text[i:j]
            prev = "other" if word in NON_EXPR else "expr"
            i = j
            continue
        if c.isdigit():
            j = i + 1
            while j < length and (text[j].isalnum() or text[j] in "._"):
                j += 1
            prev = "expr"
            i = j
            continue
        prev = "other"
        i += 1
    return n, prev


def bool_ops_on_line(code: str, prev: str) -> int:
    kind = "other"
    if prev.strip():
        _, kind = _scan(prev, "other")
    count, _ = _scan(code, kind)
    return count


def scan(root: str) -> dict[str, int]:
    return UNWRAP.scan(root, bool_ops_on_line)


def counts_at(root: str, rev: str) -> dict[str, int]:
    data = subprocess.check_output(["git", "-C", root, "archive", rev, "crates"])
    tmp = tempfile.mkdtemp(prefix="bool-op-")
    try:
        with tarfile.open(fileobj=io.BytesIO(data)) as archive:
            archive.extractall(tmp, filter="data")
        return scan(tmp)
    finally:
        shutil.rmtree(tmp)


def increases(head: dict[str, int], base: dict[str, int]) -> list[str]:
    errors = []
    for path in sorted(set(head) | set(base)):
        got = head.get(path, 0)
        want = base.get(path, 0)
        if got > want:
            errors.append(f"{path}: {got} boolean && or ||, base {want}")
    return errors


def merge_base(root: str) -> str:
    return subprocess.check_output(
        ["git", "-C", root, "merge-base", "HEAD", "origin/master"],
        text=True,
    ).strip()


def read_baseline(path: str) -> dict[str, int]:
    return UNWRAP.read_baseline(path)


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--root", default=None)
    parser.add_argument("--base", default=None, help="git rev to compare against")
    parser.add_argument("--baseline", default=None, help="frozen path<TAB>count file")
    args = parser.parse_args()
    root = os.path.abspath(args.root or ROOT)
    head = scan(root)
    if args.baseline:
        path = args.baseline if os.path.isabs(args.baseline) else os.path.join(root, args.baseline)
        base = read_baseline(path)
    else:
        rev = args.base or merge_base(root)
        base = counts_at(root, rev)
    errors = increases(head, base)
    if errors:
        print("\n".join(errors), file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())

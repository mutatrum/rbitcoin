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
    "gen",
    "abstract",
}

# The next `{` belongs to this keyword. `raw` and `safe` are not here:
# they are identifiers except in `raw const` / `safe` item position, and
# neither of those positions is the left side of `&&`.
STMT_BLOCK = {
    "fn",
    "struct",
    "enum",
    "impl",
    "trait",
    "mod",
    "union",
    "while",
    "loop",
    "for",
    "extern",
}
# Closing this `{` produces a value (`else` block, `match`, `unsafe { }`).
VALUE_BLOCK = {"else", "match", "unsafe", "async"}
OPEN_EXPR = {"return", "break", "yield", "become"}


def _load_unwrap():
    path = os.path.join(os.path.dirname(__file__), "unwrap-ratchet.py")
    spec = importlib.util.spec_from_file_location("unwrap_ratchet", path)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


UNWRAP = _load_unwrap()


class _State:
    def __init__(self) -> None:
        self.prev = "other"
        self.stack: list[str] = []
        self.pending: str | None = None
        self.open_expr = False


def _ident(text: str, i: int) -> int:
    j = i + 1
    while j < len(text) and (text[j].isalnum() or text[j] == "_"):
        j += 1
    return j


def _scan(text: str, state: _State) -> int:
    """Count boolean && / ||. `state` carries the value and the brace stack."""
    n = 0
    i = 0
    length = len(text)
    while i < length:
        c = text[i]
        if c.isspace():
            i += 1
            continue
        if text.startswith(("||", "&&"), i) and not text.startswith(("||=", "&&="), i):
            if state.prev == "expr":
                n += 1
            state.prev = "other"
            state.open_expr = True
            i += 2
            continue
        if c == "{":
            pending = state.pending
            state.pending = None
            if pending == "if" or pending in STMT_BLOCK:
                kind = "stmt"
            elif pending in VALUE_BLOCK or state.open_expr or state.prev == "expr":
                kind = "value"
            else:
                kind = "stmt"
            state.stack.append(kind)
            state.prev = "other"
            state.open_expr = False
            i += 1
            continue
        if c == "}":
            kind = state.stack.pop() if state.stack else "stmt"
            # An if body without else is a statement. `if true {} || x`
            # is a closure. An else or match block is a value.
            state.prev = "expr" if kind == "value" else "other"
            state.open_expr = False
            i += 1
            continue
        if c in ")]?]":
            state.prev = "expr"
            state.open_expr = False
            i += 1
            continue
        if c == "'":
            # Lifetime. Char literals are already a value mark.
            j = i + 1
            if text.startswith("r#", j):
                j += 2
            if j < length and (text[j].isalpha() or text[j] == "_"):
                j = _ident(text, j)
                state.prev = "other"
                state.open_expr = False
                i = j
                continue
        if text.startswith("r#", i):
            j = i + 2
            if j < length and (text[j].isalpha() or text[j] == "_"):
                j = _ident(text, j)
                state.prev = "expr"
                state.open_expr = False
                i = j
                continue
        if c.isalpha() or c == "_":
            j = _ident(text, i)
            word = text[i:j]
            if word in STMT_BLOCK or word in VALUE_BLOCK or word == "if":
                state.pending = word
                state.prev = "other"
                state.open_expr = False
            elif word in OPEN_EXPR:
                state.prev = "other"
                state.open_expr = True
            elif word in NON_EXPR:
                state.prev = "other"
                state.open_expr = False
            else:
                state.prev = "expr"
                state.open_expr = False
            i = j
            continue
        if c.isdigit():
            j = i + 1
            while j < length and (text[j].isalnum() or text[j] in "._"):
                j += 1
            state.prev = "expr"
            state.open_expr = False
            i = j
            continue
        if text.startswith("=>", i):
            state.prev = "other"
            state.open_expr = True
            i += 2
            continue
        if c == ";":
            state.pending = None
            state.prev = "other"
            state.open_expr = False
            i += 1
            continue
        if c in "=([,":
            state.prev = "other"
            state.open_expr = True
            i += 1
            continue
        state.prev = "other"
        state.open_expr = True
        i += 1
    return n


def _file_count(path: str) -> int:
    state = _State()

    def line_fn(code: str, _prev: str) -> int:
        return _scan(code, state)

    return UNWRAP.file_count(path, line_fn, literal_mark="0")


def scan(root: str) -> dict[str, int]:
    crates = os.path.join(root, "crates")
    counts: dict[str, int] = {}
    for dirpath, dirnames, filenames in os.walk(crates):
        dirnames[:] = [d for d in dirnames if d != "target"]
        rel_dir = os.path.relpath(dirpath, root).replace(os.sep, "/")
        parts = rel_dir.split("/")
        if "tests" in parts or "benches" in parts:
            continue
        if len(parts) > 1 and parts[1] in UNWRAP.SKIP_CRATES:
            continue
        for name in filenames:
            if not name.endswith(".rs") or name.endswith("tests.rs"):
                continue
            rel = f"{rel_dir}/{name}"
            got = _file_count(os.path.join(dirpath, name))
            if got:
                counts[rel] = got
    return counts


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

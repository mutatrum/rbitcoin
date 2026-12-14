#!/usr/bin/env python3
"""Per-file ceiling for bare production unwraps.

Counts each `.unwrap(` and `.unwrap_err(` under crates/, not each line.
Skips rbitcoin-test, rbitcoin-bench, tests/, benches/, `tests.rs`,
`*_tests.rs`, and items marked `#[cfg(test)]` (including `cfg(all(..))`
that names `test`, and `cfg(any(test))`). Does not count unwrap_or. A `.lock()` /
`.read()` / `.write()` / `try_into()` receiver is not counted, including
when that call sits on the previous line, including a turbofish.
A later method on that value still counts.

lint/unwrap-baseline.txt is sorted `path<TAB>count` lines for counts above zero.
A file above its line, a positive file with no line, or a line that is now
lower (or whose file is gone) fails. --write rewrites the file from the tree.
"""

import argparse
import os
import re
import sys

UNWRAP_RE = re.compile(r"\.unwrap(?:_err)?\s*\(")
# The excluded call is the tail of the receiver. The name is `try_into`,
# not a longer identifier. A turbofish may contain `;` (`[u8; 4]`).
# A later `.ok()` or `.as_ref()` is not that tail.
EXCLUDED_TAIL = re.compile(
    r"(?:(?<![A-Za-z0-9_])try_into(?:\s*::\s*<(?:[^<>\[\]]|\[[^\]]*\]|<[^<>]*>)*>)?\s*\(\s*\)"
    r"|\.(?:lock|read|write)\s*\(\s*\))\s*$"
)
# A cfg predicate is test-only when it cannot be true outside tests.
# `all` needs one test-only argument. `any` needs every argument
# test-only, so `any(test, other)` still counts. `not(test)` counts.
# `not(not(test))` does not.
CFG_OPEN = re.compile(r"#\s*\[\s*cfg\b")


def _split_cfg_args(inner: str) -> list[str]:
    args: list[str] = []
    buf: list[str] = []
    depth = 0
    for c in inner:
        if c == "(":
            depth += 1
            buf.append(c)
        elif c == ")":
            depth = max(0, depth - 1)
            buf.append(c)
        elif c == "," and depth == 0:
            args.append("".join(buf).strip())
            buf = []
        else:
            buf.append(c)
    tail = "".join(buf).strip()
    if tail:
        args.append(tail)
    return args


def _cfg_pred_test_only(pred: str) -> bool:
    pred = pred.strip()
    if pred == "test":
        return True
    for name in ("all", "any", "not"):
        prefix = name + "("
        if not (pred.startswith(prefix) and pred.endswith(")")):
            continue
        args = _split_cfg_args(pred[len(prefix) : -1])
        if name == "all":
            return any(_cfg_pred_test_only(arg) for arg in args)
        if name == "any":
            return bool(args) and all(_cfg_pred_test_only(arg) for arg in args)
        # `not(not(p))` is `p`. Any other `not` can be true outside tests.
        if len(args) == 1 and args[0].startswith("not(") and args[0].endswith(")"):
            return _cfg_pred_test_only(args[0][len("not(") : -1])
        return False
    return False


def cfg_attr_test_only(text: str) -> bool:
    """True when any `#[cfg(...)]` in `text` is true only in tests.

    Attributes on one item are combined with and, so `#[cfg(unix)]`
    `#[cfg(test)]` is test-only. `#[cfg(any(test, unix))]` is not.
    """
    i = 0
    while True:
        match = re.search(r"#\s*\[\s*cfg\s*\(", text[i:])
        if not match:
            return False
        j = i + match.end()
        depth = 1
        start = j
        while j < len(text) and depth:
            if text[j] == "(":
                depth += 1
            elif text[j] == ")":
                depth -= 1
            j += 1
        if depth != 0:
            return False
        if _cfg_pred_test_only(text[start : j - 1]):
            return True
        i = j
SKIP_CRATES = {"rbitcoin-test", "rbitcoin-bench"}
# `impl<T>` and `impl<'a>` have no space after the keyword. A trailing
# space would miss them and drop the cfg(test) skip.
ITEM_RE = re.compile(r"\b(?:mod|fn|impl|struct|enum|trait|const|static|type)\b")


def is_test_module_filename(name: str) -> bool:
    """`tests.rs` and `*_tests.rs` are test modules.

    The boundary is the stem, so `contests.rs` and `mytests.rs` stay
    production files.
    """
    if not name.endswith(".rs"):
        return False
    stem = name[: -len(".rs")]
    return stem == "tests" or stem.endswith("_tests")


def _blank(chars: list[str], start: int, end: int, mark: str | None = None) -> None:
    for j in range(start, end):
        if chars[j] != "\n":
            chars[j] = " "
    # A literal still produces a value. The mark keeps `== "x" &&` visible
    # after the quotes and the interior are gone. Comments pass no mark.
    if mark and start < end and chars[start] == " ":
        chars[start] = mark


def _string_end(src: str, i: int) -> int | None:
    """Index just past a string that starts at i, or None."""
    n = len(src)
    if i > 0 and (src[i - 1].isalnum() or src[i - 1] == "_"):
        return None
    k = i
    raw = False
    # `rb`/`rc` are raw, same as `br`/`cr`. Checked before the cooked `b"`/`c"` arm.
    if src.startswith(
        ("br", "bR", "Br", "BR", "rb", "rB", "Rb", "RB", "cr", "cR", "Cr", "CR", "rc", "rC", "Rc", "RC"),
        i,
    ):
        k = i + 2
        raw = True
    elif i + 1 < n and src[i] in "bBcC" and src[i + 1] == '"':
        k = i + 1
    elif src[i] in "rR":
        k = i + 1
        raw = True
    elif src[i] != '"':
        return None
    if raw:
        hashes = 0
        while k < n and src[k] == "#":
            hashes += 1
            k += 1
        if k >= n or src[k] != '"':
            return None
        k += 1
        closer = '"' + ("#" * hashes)
        while k < n:
            if src.startswith(closer, k):
                return k + len(closer)
            k += 1
        return n
    if k >= n or src[k] != '"':
        return None
    k += 1
    while k < n:
        if src[k] == "\\":
            k += 2
            continue
        # A cooked string may span lines. Its `/*` or `//` is text.
        if src[k] == '"':
            return k + 1
        k += 1
    return n


def _char_end(src: str, i: int) -> int | None:
    """Index just past a char literal at i, or None for a lifetime."""
    n = len(src)
    j = i + 1
    if j >= n:
        return None
    if src[j] == "\\":
        j += 1
        if j >= n:
            return None
        if src[j] == "x":
            j += 3
        elif src[j] == "u":
            j += 1
            if j >= n or src[j] != "{":
                return None
            while j < n and src[j] != "}":
                j += 1
            j += 1
        else:
            j += 1
    else:
        j += 1
    if j < n and src[j] == "'":
        return j + 1
    return None


def blank_non_code(src: str, literal_mark: str | None = None) -> str:
    """Spaces out comments, strings, and char literals. Newlines stay.

    `literal_mark` replaces the first character of each string or char
    literal so a caller can still see that a value was there.
    """
    chars = list(src)
    n = len(src)
    i = 0
    while i < n:
        if src.startswith("//", i):
            j = i
            while j < n and src[j] != "\n":
                j += 1
            _blank(chars, i, j)
            i = j
            continue
        if src.startswith("/*", i):
            # Rust nests block comments, including `/**` and `/*!`.
            depth_c = 1
            j = i + 2
            while j < n and depth_c:
                if src.startswith("/*", j):
                    depth_c += 1
                    j += 2
                elif src.startswith("*/", j):
                    depth_c -= 1
                    j += 2
                else:
                    j += 1
            _blank(chars, i, j)
            i = j
            continue
        if src[i] == "'":
            end = _char_end(src, i)
            if end is not None:
                _blank(chars, i, end, literal_mark)
                i = end
                continue
        end = _string_end(src, i)
        if end is not None:
            _blank(chars, i, end, literal_mark)
            i = end
            continue
        i += 1
    return "".join(chars)


def bare_on_line(code: str, prev: str) -> int:
    n = 0
    for match in UNWRAP_RE.finditer(code):
        before = code[: match.start()].rstrip()
        receiver = before if before else prev.rstrip()
        if EXCLUDED_TAIL.search(receiver):
            continue
        n += 1
    return n


def _attr_end(code: str, i: int) -> int | None:
    """Index just past `#[...]` or `#![...]` starting at `#`, or None."""
    k = i + 1
    n = len(code)
    while k < n and code[k].isspace():
        k += 1
    if k < n and code[k] == "!":
        k += 1
        while k < n and code[k].isspace():
            k += 1
    if k >= n or code[k] != "[":
        return None
    depth = 0
    while k < n:
        if code[k] == "[":
            depth += 1
        elif code[k] == "]":
            depth -= 1
            if depth == 0:
                return k + 1
        k += 1
    return n


def _at_item(code: str, i: int) -> bool:
    return ITEM_RE.match(code, i) is not None


def _is_semi_item(code: str, i: int) -> bool:
    """const, static, and type end at `;`. `const fn` is a function."""
    matched = re.match(r"(const|static|type)\b", code[i:])
    if not matched:
        return False
    j = i + matched.end()
    while j < len(code) and code[j].isspace():
        j += 1
    return re.match(r"fn\b", code[j:]) is None


def _item_end(
    code: str, i: int, paren: int, bracket: int, brace: int, semi: bool
) -> tuple[int, bool, int, int, int, bool, bool]:
    """End of the item whose header starts at `i`.

    Returns end, body_open, paren, bracket, brace, semi, closed.
    `paren` and `bracket` carry an unfinished signature, so `[u8;\\n 4]`
    does not end the item at the semicolon. A const, static, or type ends
    at `;`, so `{ true } && other` stays inside that item. A function-like
    item ends at its body `}` or at `;` before the body. body_open is true
    when a `{` that belongs to the item is still open.
    """
    body = False
    k = i
    n = len(code)
    while k < n:
        c = code[k]
        if c == "(":
            paren += 1
        elif c == ")":
            paren = max(0, paren - 1)
        elif c == "[":
            bracket += 1
        elif c == "]":
            bracket = max(0, bracket - 1)
        elif c == "{":
            if not semi and paren == 0 and bracket == 0 and brace == 0:
                body = True
            brace += 1
        elif c == "}":
            brace = max(0, brace - 1)
            if body and brace == 0 and paren == 0 and bracket == 0:
                return k + 1, False, 0, 0, 0, False, True
        elif c == ";" and paren == 0 and bracket == 0 and brace == 0 and (semi or not body):
            return k + 1, False, 0, 0, 0, False, True
        k += 1
    return n, brace > 0 and (semi or body), paren, bracket, brace, semi, False


def _mask_test_items(
    code: str,
    pending: bool,
    saw_item: bool,
    paren: int,
    bracket: int,
    brace: int,
    semi: bool,
) -> tuple[str, bool, bool, bool, int, int, int, bool]:
    """Blank test-only items. Each attribute binds to the next item only.

    A `#[cfg(test)]` later on the line does not hide an earlier production
    item, and a production item after the test item still counts.
    Returns visible text, pending, saw_item, body_open, paren, bracket,
    brace, semi.
    """
    out = list(code)
    n = len(code)
    i = 0
    group_test = pending
    group_start: int | None = 0 if (pending or saw_item) else None

    def blank(start: int, end: int) -> None:
        for k in range(start, end):
            out[k] = " "

    def finish_open(body_open: bool, closed: bool, end: int) -> tuple | None:
        if group_test:
            blank(0 if group_start is None else group_start, end)
        if body_open:
            # Only a test body suppresses the following lines.
            return "".join(out), False, False, group_test, 0, 0, 0, False
        if not closed:
            return "".join(out), group_test, True, False, paren, bracket, brace, semi
        return None

    while i < n:
        if saw_item:
            end, body_open, paren, bracket, brace, semi, closed = _item_end(
                code, i, paren, bracket, brace, semi
            )
            held = finish_open(body_open, closed, end)
            if held is not None:
                return held
            saw_item = False
            group_test = False
            group_start = None
            pending = False
            paren = 0
            bracket = 0
            brace = 0
            semi = False
            i = end
            continue
        c = code[i]
        if c.isspace():
            i += 1
            continue
        if c == "#":
            end = _attr_end(code, i)
            if end is None:
                i += 1
                continue
            if group_start is None:
                group_start = i
            if cfg_attr_test_only(code[i:end]):
                group_test = True
            i = end
            continue
        if _at_item(code, i):
            semi = _is_semi_item(code, i)
            end, body_open, paren, bracket, brace, semi, closed = _item_end(
                code, i, 0, 0, 0, semi
            )
            # Blank from this item's attributes, not from an earlier item.
            if group_test:
                blank(group_start if group_start is not None else i, end)
            if body_open:
                return "".join(out), False, False, group_test, 0, 0, 0, False
            if not closed:
                return "".join(out), group_test, True, False, paren, bracket, brace, semi
            group_test = False
            group_start = None
            pending = False
            paren = 0
            bracket = 0
            brace = 0
            semi = False
            i = end
            continue
        i += 1
    pending = group_test if group_start is not None or saw_item else False
    return "".join(out), pending, saw_item, False, paren, bracket, brace, semi


def file_count(path: str, line_fn=bare_on_line, literal_mark: str | None = None) -> int:
    text = open(path, encoding="utf-8", errors="replace").read()
    lines = blank_non_code(text, literal_mark).splitlines()
    depth = 0
    test_stack: list[int] = []
    pending = False
    saw_item = False
    sig_paren = 0
    sig_bracket = 0
    sig_brace = 0
    sig_semi = False
    prev = ""
    n = 0
    cfg_collect = False
    cfg_buf: list[str] = []
    for line in lines:
        code = line
        # A split `#[cfg( ... )]` is one attribute. Lines before its `]`
        # are not the item, and must not clear a skip the `]` just opened.
        held_attr = False
        item_code = code
        if cfg_collect:
            cfg_buf.append(code)
            held_attr = True
            if "]" in code:
                blob = " ".join(cfg_buf)
                cfg_collect = False
                cfg_buf = []
                item_code = code.split("]", 1)[1]
                if cfg_attr_test_only(blob):
                    pending = True
                    saw_item = False
                    sig_paren = 0
                    sig_bracket = 0
                    sig_brace = 0
                    sig_semi = False
            else:
                item_code = ""
        elif CFG_OPEN.search(code) and "]" not in code:
            # `#[cfg(` whose `]` is on a later line. The item after the
            # closing bracket is the one that may be test-only.
            cfg_collect = True
            cfg_buf = [code]
            held_attr = True
            item_code = ""
        look = item_code if held_attr else code
        stripped = code.strip()
        in_test = bool(test_stack)
        visible = look
        body_open = False
        if not in_test and not (held_attr and not look.strip() and not saw_item):
            visible, pending, saw_item, body_open, sig_paren, sig_bracket, sig_brace, sig_semi = (
                _mask_test_items(
                    look, pending, saw_item, sig_paren, sig_bracket, sig_brace, sig_semi
                )
            )
            if body_open:
                test_stack.append(depth)
                in_test = True
        if not in_test or body_open:
            # A split `#[cfg(` stays open until its `]`. Those lines are not
            # the item, and the boolean scanner has to see every bracket or
            # a later `||` looks like an operator. The `]` may share a line
            # with the item. Test-only items on that line are already blank.
            if held_attr and "]" not in code:
                scanned = code
            else:
                prefix = ""
                if held_attr and "]" in code:
                    prefix = code[: code.find("]") + 1]
                scanned = prefix + visible
            if scanned.strip():
                n += line_fn(scanned, prev)
        depth += code.count("{") - code.count("}")
        while test_stack and depth <= test_stack[-1]:
            test_stack.pop()
        if depth < 0:
            depth = 0
        # A blank or comment-only line keeps the last code line as `prev`,
        # so a call split across it still sees its name or receiver.
        if stripped:
            prev = code.rstrip()
    return n


def scan(root: str, line_fn=bare_on_line) -> dict[str, int]:
    crates = os.path.join(root, "crates")
    counts: dict[str, int] = {}
    for dirpath, dirnames, filenames in os.walk(crates):
        dirnames[:] = [d for d in dirnames if d not in ("target",)]
        rel_dir = os.path.relpath(dirpath, root).replace(os.sep, "/")
        parts = rel_dir.split("/")
        if "tests" in parts or "benches" in parts:
            continue
        if len(parts) > 1 and parts[1] in SKIP_CRATES:
            continue
        for name in filenames:
            if not name.endswith(".rs") or is_test_module_filename(name):
                continue
            rel = f"{rel_dir}/{name}"
            got = file_count(os.path.join(dirpath, name), line_fn)
            if got:
                counts[rel] = got
    return counts


def read_baseline(path: str) -> dict[str, int]:
    if not os.path.exists(path):
        sys.exit(f"missing baseline {path}")
    out: dict[str, int] = {}
    for raw in open(path, encoding="utf-8"):
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        path_s, count_s = line.split("\t")
        out[path_s] = int(count_s)
    return out


def write_baseline(path: str, counts: dict[str, int]) -> None:
    os.makedirs(os.path.dirname(path), exist_ok=True)
    lines = [f"{p}\t{counts[p]}\n" for p in sorted(counts)]
    with open(path, "w", encoding="utf-8") as handle:
        handle.writelines(lines)


def check(counts: dict[str, int], base: dict[str, int], noun: str = "unwraps") -> list[str]:
    errors = []
    for path in sorted(set(counts) | set(base)):
        got = counts.get(path, 0)
        if path not in base:
            errors.append(f"{path}: {got} {noun}, baseline has no line")
            continue
        want = base[path]
        if got > want:
            errors.append(f"{path}: {got} {noun}, baseline {want}")
        elif got < want:
            errors.append(f"{path}: {got} {noun}, baseline {want} (lower the line)")
    return errors


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--root", default=None)
    parser.add_argument("--write", action="store_true")
    args = parser.parse_args()
    root = os.path.abspath(args.root or os.path.join(os.path.dirname(__file__), ".."))
    baseline = os.path.join(root, "lint", "unwrap-baseline.txt")
    counts = scan(root)
    if args.write:
        write_baseline(baseline, counts)
        print(f"wrote {len(counts)} lines to {baseline}")
        return 0
    errors = check(counts, read_baseline(baseline))
    if errors:
        print("\n".join(errors), file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())

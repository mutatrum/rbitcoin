Changed

- **Pre-0.10 Class A page images are refused, not replayed.** No release
  wrote `tear_guard/` or `{stem}.kept`; only a pre-0.10 master build did.
  Open now stops with `Corrupt` and leaves the files on disk. Open the
  datadir once with 0.10 to replay and remove them. The 773-line legacy
  decoder, the two thread-local write hooks its tests alone armed, and
  their tests are gone.
- **A schema-29 `spend.pages` log is refused, not dropped.** No release
  wrote one, but a development build did, and its images may hold spends
  the dense `spent.body` does not. Open adopts the body and refuses a
  committed `spend.pages` log; open that datadir once with 0.10 to adopt
  it. Uncommitted images name no spends and are removed unread. The
  nightly-only reader and its tests are gone.
- **The test-only page-guard surface is gone.** The Class C pause module,
  the test mark trace, and the tests that only drove them are removed; the
  remaining Class C crash journeys still cover the mark and flush results.
  The optional bench client keeps its `--lib` unit tests:
  `docs/quality.md`, `TESTING.md`, and `scripts/src-test-modules.py` say
  why those units stay.

Net test code: 1006 lines removed.

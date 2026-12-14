Added

- **A release tag publishes only after bitcoin-consensus-spec's vectors,
  corpus and interop suites pass.** `release.yml` runs the tag against
  bitcoin-consensus-spec at `8f2a9cb` (`scripts/consensus-spec/pin.env`):
  script, transaction, sighash, taproot, BIP340, proof of work, difficulty
  adjustment, signet block solution, and network-parameter vectors; the
  Bitcoin Core block corpus, chain tie-break, and mined scenarios (most
  work against longest chain, signet blocks without a valid solution, and
  median time past near genesis); and an interop sync of each corpus chain
  from Bitcoin Core v32.1 over P2P. Each known difference is listed in
  `scripts/consensus-spec/known-failures.txt` with its reason (including
  compact targets, signet blocks with no parent, network-specific script
  exceptions, and a 1,088-block reorg that rbitcoin cannot complete). Any
  unlisted failure stops the GitHub Release. A ship PR runs the same three
  suites first, and `release-extra` fails the PR unless they pass. The
  weekly run on `master`, and label `consensus-spec` on any PR, add
  peer-sync, which serves rejected blocks and damaged copies over the
  node's own download and validation path. All suites share one cold build
  within each workflow run.

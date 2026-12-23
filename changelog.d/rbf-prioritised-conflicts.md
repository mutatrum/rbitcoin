Fixed

- **RBF conflict evaluation now uses `prioritisetransaction` modified fees.**
  `MempoolHub` snapshots `fee_deltas` (copy-on-write, so an admission snapshot
  is an `Arc` clone rather than a map copy) before taking the mempool lock.
  Prepare, dry-run evaluation, and commit each evaluate both the incoming
  transaction and conflict sums (`TxGraph::set_modified_fee_sat`, clamped to
  `0..=u64::MAX`) against one priority snapshot for BIP 125 RBF, Libre RBFR,
  and TRUC sibling eviction, while preserving caller-supplied fixed deltas
  such as `0` on reorg re-admission (#2496).

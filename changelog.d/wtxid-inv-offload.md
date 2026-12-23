Fixed

- **Contended `WTx` inv classification offloads off Tokio workers.**
  When `inner`, `parent_req`, `recent_rejects`, `recent_confirmed`,
  `local_origin`, or `mempool_sync.backlog` is contended during `inv`
  handling, classification resumes on the blocking pool instead of
  stalling the Tokio worker or failing open into `NeedFetch`.

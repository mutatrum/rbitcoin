Changed

- **Esplora `POST /txs/package` answers Core's `submitpackage` object.**
  mempool/electrs relays bitcoind `submitpackage` on this route, so the reply
  is `package_msg`, `tx-results` keyed by wtxid and `replaced-transactions`,
  with 200 once the package is evaluated, a failed member included. The route
  admits members as RPC `submitpackage` does, so a parent that passes stays in
  the pool when its child fails. What bitcoind refuses before evaluation is
  400 `submitpackage RPC error: {"code":…,"message":…}`; the route's own body
  and query checks follow electrs and answer plain-text 400, and a body over
  the limit is 413. `maxfeerate` (BTC/kvB) and `maxburnamount` (BTC) are read
  at satoshi precision as bitcoind reads them: `0.000015` is 1500 sat/kvB,
  and a fraction of a satoshi is refused.

Changed

- **Esplora errors on malformed and unknown path segments answer as
  mempool/electrs.** A malformed txid or block hash is 400 `Invalid hex
  hash`, a malformed scripthash 400 `Invalid hex string` or `Invalid
  scripthash`, a malformed address 400 `Invalid Bitcoin address`, an address
  of another network 400 `Address on invalid network`. An unknown block is
  404 `Block not found`, an unknown txid 404 `Transaction not found`
  (`Transaction not found or is unconfirmed` on the merkle proofs), a block
  tx index past the end 404 `tx index out of range`. A `0x` prefix on a path
  hash or path cursor is refused. The address or scripthash is read before a
  path cursor. The `/internal` block, address and scripthash routes, `?asof=`
  and a malformed `/txs/chain` or `/txs/summary` cursor keep 404 `Not Found`;
  a malformed cursor on `/mempool/txids/page/:last_txid` and
  `/internal/mempool/txs/:last_txid` keeps 400 `unparseable txid`.

Fixed

- **Orphanage promotes in place and evicts by DoS score.**
  Orphans remain in the orphanage with a claim token during promotion so
  disconnects, evictions, and concurrent parent arrivals operate on one
  table without losing or double-delivering entries. Global latency,
  count, and weight caps evict the oldest announcement from the highest
  DoS-score peer (Core `TxOrphanage` accounting), keeping honest peers'
  orphans across floods.

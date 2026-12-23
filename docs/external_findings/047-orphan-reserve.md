# 047 — Orphan reserve can fill the pool

**Severity:** medium
**Status:** fixed
**Found by:** @otaliptus (M-2)

Two peers can park orphans entirely inside the per-peer weight reserve.
Eviction then skips every entry, so a later orphan is refused and each
refusal rescans every announcer.

Per-peer reserve eviction runs first when a peer exceeds its weight reserve.
At the global latency, count, and weight caps, eviction drops the oldest
announcement from the highest DoS-score peer so honest peers' orphans survive
floods. Peer weight and latency score are counters, not scans. Orphans older
than 20 minutes are removed on insert. Weight, dust, scriptPubKey size, and
annex checks run before park.

**Regression:** `rbitcoin-mempool`
`orphanage::tests::mempool_under_pressure`,
`orphanage::tests::orphan_expires_after_the_bound`.

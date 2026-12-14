Changed

- **SHA-256 uses the CPU's SHA instructions on ARM.** `bitcoin_hashes` 0.14
  has that path for x86 only, so an Apple Silicon or ARM server node
  hashed every transaction in portable code. Transaction ids, merkle roots,
  the `tx.head` key, the Signet block-signature merkle root, and the v1
  message checksum now go through `rbitcoin_primitives::sha256`, which runs
  on the SHA2 extension when a little-endian AArch64 CPU has it and calls
  `bitcoin_hashes` otherwise. Digests are unchanged. x86 is unchanged.

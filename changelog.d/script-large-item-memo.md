Fixed

- **A large stack item is hashed once.** A leaf of version 0xc2
  (regtest only) may hold 6,000-byte items, and neither
  hashing nor `OP_VERIFY` and `OP_IFDUP` count against the validation weight,
  so a block could hash one item over and over for tens of seconds. An item
  over 520 bytes now keeps its truth value and its SHA-256, RIPEMD-160 and
  SHA-1 digests, and every copy of it shares them. `OP_HASH160` and
  `OP_HASH256` start from the kept SHA-256. `OP_EQUAL` and
  `OP_EQUALVERIFY` do not read copies of one item, and compare separate items
  many bytes at a time. Script results are unchanged.

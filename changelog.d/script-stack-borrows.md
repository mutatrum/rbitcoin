Changed

- **The script interpreter no longer copies stack items.** A witness item or
  a script push on the stack is now a reference into the transaction, so
  copying or moving a 6,000-byte item, as `OP_DUP`, `OP_PICK`, and `OP_2ROT`
  do, costs the same as a 1-byte one. Script results are unchanged.

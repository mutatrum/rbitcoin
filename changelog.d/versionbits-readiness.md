Changed

- **`--block-version` is regtest only.** Bitcoin Core reads
  `-blockversion` only on regtest. rbitcoin applied it on every network, so
  a miner who left it set stopped signalling deployments. Other networks
  now refuse to start with `block-version is regtest only`. Core ignores
  the option there without a message.
- **Regtest `generate*` signals deployments.** `generatetoaddress`,
  `generatetodescriptor`, `generateblock`, `generate`, and the `OP_TRUE`
  signet generate now stamp Core `BlockAssembler`'s version:
  `--block-version` when set on regtest, else `ComputeBlockVersion` at the
  parent.
  Before this they used a fixed version 4. Generated blocks now carry
  `0x20000000` plus the bit of every `STARTED` or `LOCKED_IN` deployment,
  and a chain built with `generate*` alone can lock a deployment in.
  Default regtest `testdummy` is now `LOCKED_IN` after 288 generated blocks
  and `ACTIVE` from height 432, as in Core.
- **Unknown-bit warnings skip the node's own deployments.** As in Core, a
  block no longer counts toward `Unknown new rules activated (versionbit
  N)` for a bit the node itself signals at that block's parent. Without
  this, a known deployment on bits 0–4 would have raised the warning, and
  fired `--alert-notify`, on every node signalling it.

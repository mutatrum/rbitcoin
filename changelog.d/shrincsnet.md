Changed

- **`--test-activation-height` works on every network but mainnet.** It was
  regtest only. As in Core, a custom signet can now set its own buried
  heights. Mainnet still refuses it.

Added

- **SHRINCSnet settings** in [`docs/operator/operations.md`](docs/operator/operations.md#shrincsnet):
  the challenge and 150-second blocks, so this node follows SHRINCSnet. It does
  not check SHRINCSnet's post-quantum rules, which differ from the `hashstone`
  drafts.

Changed

- **Test fixtures have one owner.** The script-vector tests share one flag
  set and one taproot script-path builder, the confirm-run crash tests share
  their coinbase and miner, the store table tests share one temp-dir helper,
  and the io_uring abort tests share the child-process harness. No production
  behavior changes.

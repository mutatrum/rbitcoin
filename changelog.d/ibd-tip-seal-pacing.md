Changed

- **IBD no longer runs a tip barrier for every write batch.** A write batch
  that commits less than 2 s after the last barrier finished leaves its
  Class C barrier owed, and the next barrier covers every batch since. The
  confirm writer runs an owed barrier when it idles or exits. A disconnect,
  a rewind, and shutdown seal first. A kill during IBD loses the blocks
  confirmed since the last barrier: 2 s of batches, plus the batch being
  written when the 2 s ran out. Restart downloads them again.
  `--prune-seqsigwit`, and a store with a barrier table over the RAM cap,
  keep one barrier per batch.

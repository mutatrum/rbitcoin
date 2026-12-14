Fixed

- **Tests kill surviving mutants in consensus, mempool, net and store.**
  Each new test fails when its mutant is applied. They cover PUSHDATA
  length bounds, three-member packages, the slot compaction trigger, a
  failed reorg re-accept, the v2 max-size packet, witness stripping,
  input.off recovery, tip revalidation and spend-delta directory reads.

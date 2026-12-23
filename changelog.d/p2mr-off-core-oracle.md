Fixed

- **Fuzz and consensus-spec run regtest with P2MR off where released Core is
  the oracle.** The fuzz crate builds again (`ScriptVerifyFlags` gained the
  P2MR and leaf version 0xc2 fields), and the regtest differential targets push
  `hashstone` out of reach, as does every consensus-spec launch of the node on
  regtest. A released bitcoind leaves a witness v2 program and a 0xc2 leaf
  unencumbered; `p2p_segwit` and `feature_taproot` spend both.

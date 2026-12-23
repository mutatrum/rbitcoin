Added

- **Hashstone drafts on regtest: P2MR and leaf version 0xc2.** One deployment,
  `hashstone`, turns on both. Confirm enforces it from regtest height 1, moved
  by `test_activation_height=hashstone@H`, which other networks but mainnet also
  take. `getdeploymentinfo` lists it as a buried deployment where it has a
  height. The mempool applies the rules on every network, which only tightens
  what it admits.
  - **P2MR (BIP 360).** A 32-byte witness v2 program is the Merkle root of a
    script tree, spent like a Taproot script path whose control block has no
    internal key.
  - **Leaf version 0xc2 (bip-tapscript-c2)**, in Taproot and P2MR. It is BIP342
    tapscript with witness items and pushes of up to 6,000 bytes, and with two
    more key types in `OP_CHECKSIG`, `OP_CHECKSIGVERIFY` and `OP_CHECKSIGADD`,
    chosen by the length of the key: 32 bytes for BIP340, 48 for SHRINCS
    (BIP 363) and 66 for P-521 Schnorr (bip-p521-schnorr). A non-empty
    signature costs 50, 160 (750 when stateless) and 201 of the validation
    weight. Other key lengths stay unknown types, as in BIP342.
  - Leaf version 0xc0 is unchanged.
- P-521 verification is the libsecp521r1 C library, vendored in the new
  `rbitcoin-p521` crate.
- `bcs-harness` takes the flag names `P2MR` and `TAPSCRIPT_C2`.

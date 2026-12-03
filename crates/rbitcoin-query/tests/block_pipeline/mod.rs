mod run_create_height_tests;

use rbitcoin_consensus::{ChainParams, Milestone, ValidationContext};
use rbitcoin_primitives::{Fk, Height};
use rbitcoin_query::block_pipeline::{bip34_ancestry_skips_bip30, contiguous_create_spans};

/// Overlapping create spans are not a run. `>` inverted would keep them.
#[test]
fn contiguous_create_spans_rejects_overlap() {
    let a = [Fk(1), Fk(2)];
    let b = [Fk(2), Fk(3)];
    assert!(contiguous_create_spans(&[(1u32, a.as_slice()), (2, b.as_slice())]).is_none());
    let c = [Fk(3), Fk(4)];
    assert!(contiguous_create_spans(&[(1u32, a.as_slice()), (2, c.as_slice())]).is_some());
}

/// BIP34 ancestry does not skip BIP30 at or below the BIP34 height, or when
/// the network has no BIP34 hash.
#[test]
fn bip34_ancestry_skips_only_above_bip34() {
    let bitcoin = ChainParams::mainnet();
    let ctx_at = ValidationContext::at(&bitcoin, Height(bitcoin.btc.bip34_height), Milestone::NONE);
    assert!(!bip34_ancestry_skips_bip30(&ctx_at, None));
    let ancestor = bitcoin.bip34_hash;
    let ctx_above = ValidationContext::at(
        &bitcoin,
        Height(bitcoin.btc.bip34_height.saturating_add(1)),
        Milestone::NONE,
    );
    assert!(bip34_ancestry_skips_bip30(&ctx_above, ancestor));
    let regtest = ChainParams::regtest();
    let ctx_none = ValidationContext::at(&regtest, Height(u32::MAX), Milestone::NONE);
    assert!(!bip34_ancestry_skips_bip30(&ctx_none, None));
}

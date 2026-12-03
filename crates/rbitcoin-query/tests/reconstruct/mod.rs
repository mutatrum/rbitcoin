mod encode_witness_tests;
mod witness_commitment_on_serve_tests;

use rbitcoin_primitives::Fk;
use rbitcoin_query::Query;

/// A contiguous fk run starts at the first id and ends at the last. A hole
/// or a zero first id is not a run.
#[test]
fn contiguous_fk_run_neighborhood() {
    assert_eq!(Query::contiguous_fk_run(&[]), None);
    assert_eq!(Query::contiguous_fk_run(&[Fk(0)]), None);
    assert_eq!(Query::contiguous_fk_run(&[Fk(1)]), Some((1, 1)));
    assert_eq!(
        Query::contiguous_fk_run(&[Fk(3), Fk(4), Fk(5)]),
        Some((3, 5))
    );
    assert_eq!(Query::contiguous_fk_run(&[Fk(3), Fk(5)]), None);
    assert_eq!(Query::contiguous_fk_run(&[Fk(3), Fk(4), Fk(4)]), None);
}

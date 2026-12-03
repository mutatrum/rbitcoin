use rbitcoin_store::io_session_pool::PoolEngine;

/// Neighborhood of `wait_one_cqe_timeout` with nothing in flight.
#[test]
fn wait_one_cqe_timeout_empty_inflight_is_false() {
    let eng = PoolEngine::open(1);
    assert_eq!(eng.inflight(), 0);
    assert!(!eng.wait_one_cqe_timeout(std::time::Duration::from_millis(1)));
}

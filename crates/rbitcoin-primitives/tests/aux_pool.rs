use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use rbitcoin_primitives::aux_pool;

#[test]
fn for_each_index_runs_every_index_once() {
    aux_pool::for_each_index(0, |_| panic!("zero tasks must not run"));

    let one = AtomicUsize::new(0);
    aux_pool::for_each_index(1, |i| {
        assert_eq!(i, 0);
        one.fetch_add(1, Ordering::Relaxed);
    });
    assert_eq!(one.load(Ordering::Relaxed), 1);

    let n = 64usize;
    let hits: Vec<AtomicUsize> = (0..n).map(|_| AtomicUsize::new(0)).collect();
    aux_pool::for_each_index(n, |i| {
        hits[i].fetch_add(1, Ordering::Relaxed);
    });
    for (i, h) in hits.iter().enumerate() {
        assert_eq!(h.load(Ordering::Relaxed), 1, "index {i} must run once");
    }
}

#[test]
fn nested_for_each_and_join_run_inline_without_deadlock() {
    let total = AtomicUsize::new(0);
    aux_pool::for_each_index(16, |outer| {
        aux_pool::for_each_index(8, |inner| {
            let (a, b) = aux_pool::join(|| outer + 1, || inner + 1);
            total.fetch_add(a + b, Ordering::Relaxed);
        });
    });
    let expected: usize = (0..16)
        .flat_map(|o| (0..8).map(move |i| (o + 1) + (i + 1)))
        .sum();
    assert_eq!(total.load(Ordering::Relaxed), expected);
}

#[test]
fn join_returns_both_values_and_propagates_panic() {
    let (a, b) = aux_pool::join(|| 40usize + 2, || "ok");
    assert_eq!((a, b), (42, "ok"));

    let panicked = std::panic::catch_unwind(|| {
        aux_pool::for_each_index(8, |i| {
            if i == 5 {
                panic!("aux worker boom");
            }
        });
    });
    assert!(panicked.is_err(), "worker panic must propagate to caller");

    // Pool stays healthy after a task panic.
    let ok = AtomicUsize::new(0);
    aux_pool::for_each_index(8, |_| {
        ok.fetch_add(1, Ordering::Relaxed);
    });
    assert_eq!(ok.load(Ordering::Relaxed), 8);
}

#[test]
fn concurrent_callers_complete_without_interference() {
    let results = Arc::new(Mutex::new(Vec::new()));
    std::thread::scope(|s| {
        for caller in 0..4usize {
            let results = Arc::clone(&results);
            s.spawn(move || {
                let sum = AtomicUsize::new(0);
                aux_pool::for_each_index(32, |i| {
                    sum.fetch_add(caller * 1000 + i, Ordering::Relaxed);
                });
                results
                    .lock()
                    .unwrap()
                    .push((caller, sum.load(Ordering::Relaxed)));
            });
        }
    });
    let mut got = results.lock().unwrap().clone();
    got.sort_unstable();
    let expected: Vec<(usize, usize)> = (0..4usize)
        .map(|c| (c, (0..32usize).map(|i| c * 1000 + i).sum()))
        .collect();
    assert_eq!(got, expected);
}

#[test]
fn effective_worker_count_scales_down_while_script_pool_is_busy() {
    aux_pool::set_script_pool_busy(false);
    let idle = aux_pool::effective_worker_count();
    assert_eq!(idle, aux_pool::worker_count());

    aux_pool::set_script_pool_busy(true);
    let busy = aux_pool::effective_worker_count();
    assert_eq!(
        busy,
        idle.min(2),
        "busy effective_worker_count ({busy}) must cap to at most 2 helpers (idle={idle})"
    );
    aux_pool::set_script_pool_busy(false);
    assert_eq!(aux_pool::effective_worker_count(), idle);
}

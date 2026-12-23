use rbitcoin_net::tip_accept::{
    run_on_tip_accept, Job, TipAcceptLane, QUEUE_CAP, TIP_ACCEPT_THREAD_NAME,
};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{mpsc, Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

pub(crate) fn wait_seen_from(
    rx: &mpsc::Receiver<thread::ThreadId>,
    want: thread::ThreadId,
    timeout: Duration,
) -> bool {
    let deadline = Instant::now() + timeout;
    loop {
        let rem = deadline.saturating_duration_since(Instant::now());
        if rem.is_zero() {
            return false;
        }
        match rx.recv_timeout(rem) {
            Ok(id) if id == want => return true,
            Ok(_) => continue,
            Err(_) => return false,
        }
    }
}

struct ReleaseOnDrop(Arc<(Mutex<bool>, Condvar)>);

impl Drop for ReleaseOnDrop {
    fn drop(&mut self) {
        let (lock, cv) = &*self.0;
        *lock.lock().unwrap() = true;
        cv.notify_all();
    }
}

struct ReleaseFillers(Vec<mpsc::SyncSender<()>>);

impl Drop for ReleaseFillers {
    fn drop(&mut self) {
        for tx in self.0.drain(..) {
            tx.send(()).ok();
        }
    }
}

fn enqueue_or_full(lane: &TipAcceptLane, job: Job) -> bool {
    lane.try_enqueue(job).is_ok()
}

fn wait_for_gate(gate: &(Mutex<bool>, Condvar)) {
    let (lock, cv) = gate;
    let mut g = lock.lock().unwrap();
    while !*g {
        g = cv.wait(g).unwrap();
    }
}

#[test]
fn lane_runs_on_named_thread() {
    let lane = TipAcceptLane::new(QUEUE_CAP);
    assert!(!lane.on_lane_thread());
    let (name, on_lane) = lane.run(|| (thread::current().name().map(str::to_string), true));
    assert_eq!(name.as_deref(), Some(TIP_ACCEPT_THREAD_NAME));
    assert!(on_lane);
    assert!(lane.run(|| lane.on_lane_thread()));
}

#[test]
fn wait_idle_blocks_until_job_finishes() {
    let lane = Arc::new(TipAcceptLane::new(QUEUE_CAP));
    let (started_tx, started_rx) = mpsc::sync_channel(1);
    let (release_tx, release_rx) = mpsc::sync_channel(1);
    let lane_job = Arc::clone(&lane);
    let worker = thread::spawn(move || {
        lane_job.run(move || {
            started_tx.send(()).unwrap();
            release_rx.recv().unwrap();
        });
    });
    started_rx.recv().unwrap();
    let seen = lane.subscribe_wait_seen();
    let (id_tx, id_rx) = mpsc::channel();
    let lane_wait = Arc::clone(&lane);
    let waiter = thread::spawn(move || {
        id_tx.send(thread::current().id()).unwrap();
        lane_wait.wait_idle();
    });
    let id = id_rx
        .recv_timeout(Duration::from_secs(2))
        .expect("waiter started");
    assert!(
        wait_seen_from(&seen, id, Duration::from_secs(2)),
        "wait_idle did not observe the running job"
    );
    assert!(
        !waiter.is_finished(),
        "wait_idle must not return while a tip-accept job is running"
    );
    release_tx.send(()).unwrap();
    waiter.join().expect("wait_idle");
    worker.join().expect("job");
    lane.wait_idle();
}

#[test]
fn wait_current_job_returns_while_second_job_queued() {
    let lane = Arc::new(TipAcceptLane::new(QUEUE_CAP));
    let (started1_tx, started1_rx) = mpsc::sync_channel(1);
    let (release1_tx, release1_rx) = mpsc::sync_channel(1);
    let (started2_tx, started2_rx) = mpsc::sync_channel(1);
    let (release2_tx, release2_rx) = mpsc::sync_channel(1);
    let lane1 = Arc::clone(&lane);
    let first = thread::spawn(move || {
        lane1.run(move || {
            started1_tx.send(()).unwrap();
            release1_rx.recv().unwrap();
        });
    });
    started1_rx.recv().unwrap();
    let lane2 = Arc::clone(&lane);
    let second = thread::spawn(move || {
        lane2.run(move || {
            started2_tx.send(()).unwrap();
            release2_rx.recv().unwrap();
        });
    });
    let seen = lane.subscribe_wait_seen();
    let (id_tx, id_rx) = mpsc::channel();
    let (done_tx, done_rx) = mpsc::sync_channel(1);
    let lane_w = Arc::clone(&lane);
    let waiter = thread::spawn(move || {
        id_tx.send(thread::current().id()).unwrap();
        lane_w.wait_current_job();
        done_tx.send(()).ok();
    });
    let id = id_rx
        .recv_timeout(Duration::from_secs(2))
        .expect("waiter started");
    assert!(
        wait_seen_from(&seen, id, Duration::from_secs(2)),
        "wait_current_job did not observe the running job"
    );
    assert_eq!(
        done_rx.try_recv(),
        Err(mpsc::TryRecvError::Empty),
        "wait_current_job must not return while the snapshotted job is running"
    );
    release1_tx.send(()).unwrap();
    done_rx
        .recv_timeout(Duration::from_secs(2))
        .expect("wait_current_job must return when job 1 ends");
    waiter.join().expect("wait_current_job thread");
    assert!(
        started2_rx.try_recv().is_err() || !second.is_finished(),
        "second job must still be queued or running after wait_current_job returns"
    );
    release2_tx.send(()).unwrap();
    first.join().expect("job1");
    second.join().expect("job2");
}

/// `ChainHub::set_rpc_wait_tip_idle` is off until the node turns it on. On an
/// idle lane the RPC tip wait returns in either mode.
#[test]
fn rpc_wait_tip_idle_is_off_until_set() {
    let (_dir, hub) = rbitcoin_net::chain::tiny_regtest_hub_labeled("wait-tip-idle");
    assert!(!hub.rpc_wait_tip_idle());
    hub.wait_tip_stable_for_rpc();
    hub.set_rpc_wait_tip_idle(true);
    assert!(hub.rpc_wait_tip_idle());
    hub.wait_tip_stable_for_rpc();
}

#[tokio::test]
async fn sample_idle_retries_when_a_whole_job_overlaps_the_sample() {
    let lane = TipAcceptLane::new(QUEUE_CAP);
    let mut calls = 0;
    let stable = lane
        .sample_idle(|| {
            calls += 1;
            if calls == 1 {
                drop(lane.enter_job());
            }
            calls
        })
        .await;
    assert_eq!(stable, 2);
}

/// A new request must not block on a queue scan or inherit its result.
#[tokio::test(flavor = "current_thread")]
async fn received_tip_wait_can_register_and_cancel_during_the_idle_scan() {
    use rbitcoin_net::NetError;

    let (_dir, hub) = rbitcoin_net::chain::tiny_regtest_hub_labeled("tip-read-scan");
    hub.enable_rpc_wait_received_blocks();
    let readers = hub.register_ibd_tip_readers().unwrap();
    let request = || hub.pending_ibd_tip_read().unwrap().unwrap();
    let first = request();
    let cancelled = request();
    let (entered, started) = tokio::sync::oneshot::channel();
    let (release, exit) = mpsc::channel();
    let scan = thread::spawn(move || {
        let mut resumed = false;
        readers.release_if_idle(|| {
            entered.send(()).unwrap();
            resumed = exit.recv_timeout(Duration::from_secs(3)).is_ok();
            true
        });
        (readers, resumed)
    });
    started.await.unwrap();
    drop(cancelled);
    let second = request();
    let timed_out = request().wait(Duration::ZERO).await;
    let _ = release.send(());
    let (readers, resumed) = scan.join().unwrap();
    assert!(resumed, "the scan blocked the request task");
    assert!(matches!(timed_out, Err(NetError::Timeout)));
    first.wait(Duration::ZERO).await.unwrap();
    assert!(matches!(
        second.wait(Duration::ZERO).await,
        Err(NetError::Timeout)
    ));
    readers.finish();
}

#[tokio::test]
async fn received_tip_wait_retires_only_its_own_generation() {
    use rbitcoin_net::NetError;

    let (_dir, hub) = rbitcoin_net::chain::tiny_regtest_hub_labeled("tip-wait-drop");
    hub.enable_rpc_wait_received_blocks();
    let readers = hub.register_ibd_tip_readers().unwrap();
    let request = || hub.pending_ibd_tip_read().unwrap().unwrap();
    let expired = request().wait(Duration::ZERO).await;
    assert!(matches!(expired, Err(NetError::Timeout)));
    readers.release_if_idle(|| panic!("expired read still triggers a queue scan"));

    let previous = request();
    readers.release_if_idle(|| true);
    let current = request();
    drop(request());
    previous.wait(Duration::ZERO).await.unwrap();
    readers.release_if_idle(|| true);
    current.wait(Duration::ZERO).await.unwrap();

    let abandoned = request();
    drop(readers);
    hub.resume_rpc_tip_reads_for_follow();
    hub.register_ibd_tip_readers().unwrap().finish();
    assert!(matches!(
        abandoned.wait(Duration::ZERO).await,
        Err(NetError::Cancelled)
    ));
}

#[tokio::test]
async fn aborted_tip_reader_cannot_borrow_the_next_coordinator_release() {
    use rbitcoin_net::NetError;

    let (_dir, hub) = rbitcoin_net::chain::tiny_regtest_hub_labeled("tip-reader-restart");
    let hub = Arc::new(hub);
    hub.enable_rpc_wait_received_blocks();
    let deadline = Duration::from_secs(5);
    for _ in 0..8 {
        let first = hub.register_ibd_tip_readers().unwrap();
        let old = Arc::clone(&hub);
        let pending = thread::spawn(move || old.wait_received_tip_for_rpc(deadline));
        tokio::time::timeout(deadline, first.requested())
            .await
            .unwrap();

        // Restart immediately. The first reader may still be waking up.
        drop(first);
        hub.resume_rpc_tip_reads_for_follow();
        let next = hub.register_ibd_tip_readers().unwrap();
        let fresh = Arc::clone(&hub);
        let current = thread::spawn(move || fresh.wait_received_tip_for_rpc(deadline));
        tokio::time::timeout(deadline, next.requested())
            .await
            .unwrap();
        next.release_if_idle(|| true);
        next.finish();

        assert!(matches!(pending.join().unwrap(), Err(NetError::Cancelled)));
        current
            .join()
            .unwrap()
            .expect("new session released its own reader");
    }
}

#[tokio::test]
async fn lane_sync_from_current_thread_runtime() {
    let lane = TipAcceptLane::new(QUEUE_CAP);
    assert_eq!(lane.run(|| 7), 7);
    assert_eq!(run_on_tip_accept(|| 7), 7);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn lane_async_is_not_tokio_worker() {
    let lane = Arc::new(TipAcceptLane::new(QUEUE_CAP));
    let lane_t = Arc::clone(&lane);
    let task = tokio::spawn(async move {
        let caller = thread::current().name().map(str::to_string);
        let name = lane_t
            .run_async(|| thread::current().name().map(str::to_string))
            .await;
        (caller, name)
    });
    let (caller, name) = task.await.expect("join worker task");
    assert!(
        caller
            .as_deref()
            .is_some_and(|n| n.starts_with("tokio-rt-worker")),
        "spawned task must run on a tokio worker, got {caller:?}"
    );
    assert_eq!(name.as_deref(), Some(TIP_ACCEPT_THREAD_NAME));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn drop_join_does_not_park_worker() {
    // Declare `lane` before `_wake` so `_wake` drops first on panic, freeing
    // the blocked worker before `TipAcceptLane::drop` joins it.
    let lane = Arc::new(TipAcceptLane::new(QUEUE_CAP));
    let started = Arc::new(AtomicBool::new(false));
    let release = Arc::new((Mutex::new(false), Condvar::new()));
    let _wake = ReleaseOnDrop(Arc::clone(&release));
    let s2 = Arc::clone(&started);
    let r2 = Arc::clone(&release);
    let lane_t = Arc::clone(&lane);
    let waiter = tokio::spawn(async move {
        lane_t
            .run_async(move || {
                s2.store(true, Ordering::Release);
                wait_for_gate(&r2);
                1u8
            })
            .await
    });
    let t0 = Instant::now();
    while !started.load(Ordering::Acquire) {
        assert!(t0.elapsed() < Duration::from_secs(5), "job never started");
        tokio::task::yield_now().await;
    }
    waiter.abort();
    let progressed = tokio::time::timeout(Duration::from_millis(200), async {
        tokio::task::yield_now().await;
        1u8
    })
    .await;
    assert_eq!(
        progressed,
        Ok(1),
        "dropping the async waiter must not park the tokio worker"
    );
    drop(_wake);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn full_lane_parks_instead_of_spinning() {
    let lane = Arc::new(TipAcceptLane::new(2));
    let (holder_tx, holder_rx) = mpsc::sync_channel(1);
    let release = Arc::new((Mutex::new(false), Condvar::new()));
    let _wake = ReleaseOnDrop(Arc::clone(&release));
    let rel = Arc::clone(&release);
    let lane_h = Arc::clone(&lane);
    let holder = thread::spawn(move || {
        lane_h.run(move || {
            holder_tx.send(()).ok();
            wait_for_gate(&rel);
        });
    });
    holder_rx.recv().expect("holder running");

    let mut release_txs = Vec::new();
    for _ in 0..2 {
        let (tx, rx) = mpsc::sync_channel::<()>(1);
        assert!(enqueue_or_full(
            &lane,
            Box::new(move || {
                let _ = rx.recv();
            })
        ));
        release_txs.push(tx);
    }
    let _fillers = ReleaseFillers(release_txs);

    let parked_note = lane.send_parked().notified();
    tokio::pin!(parked_note);
    parked_note.as_mut().enable();
    let lane_n = Arc::clone(&lane);
    let waiter = tokio::spawn(async move { lane_n.run_async(|| 9u8).await });
    tokio::time::timeout(Duration::from_secs(2), parked_note)
        .await
        .expect("sender did not park on a full queue");
    let parked = lane.full_queue_spins();
    assert_eq!(parked, 1, "sender must park after one failed try_enqueue");
    tokio::time::sleep(Duration::from_millis(20)).await;
    assert_eq!(
        lane.full_queue_spins(),
        parked,
        "a parked sender must not keep retrying"
    );
    assert!(
        !waiter.is_finished(),
        "waiter must remain parked while full"
    );

    drop(_fillers);
    drop(_wake);
    let got = tokio::time::timeout(Duration::from_secs(2), waiter)
        .await
        .expect("waiter parked forever")
        .expect("waiter");
    assert_eq!(got, 9);
    holder.join().expect("holder");
    lane.wait_idle();
}

/// Two senders that both saw a full queue must both enqueue once two slots
/// are free, even while the lane is still inside a job.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn two_full_senders_both_enqueue() {
    let lane = Arc::new(TipAcceptLane::new(QUEUE_CAP));
    let (holder_tx, holder_rx) = mpsc::sync_channel(1);
    let release = Arc::new((Mutex::new(false), Condvar::new()));
    let _wake = ReleaseOnDrop(Arc::clone(&release));
    let rel = Arc::clone(&release);
    let lane_h = Arc::clone(&lane);
    let holder = thread::spawn(move || {
        lane_h.run(move || {
            holder_tx.send(()).ok();
            wait_for_gate(&rel);
        });
    });
    holder_rx.recv().expect("holder running");

    let mut started = Vec::with_capacity(QUEUE_CAP);
    let mut release_txs = Vec::with_capacity(QUEUE_CAP);
    for _ in 0..QUEUE_CAP {
        let (go_tx, go_rx) = mpsc::sync_channel::<()>(1);
        let (ran_tx, ran_rx) = mpsc::sync_channel::<()>(1);
        assert!(enqueue_or_full(
            &lane,
            Box::new(move || {
                ran_tx.send(()).ok();
                let _ = go_rx.recv();
            }),
        ));
        started.push(ran_rx);
        release_txs.push(go_tx);
    }
    let releases = ReleaseFillers(release_txs);

    let lane1 = Arc::clone(&lane);
    let lane2 = Arc::clone(&lane);
    let first = tokio::spawn(async move { lane1.run_async(|| 1u8).await });
    let second = tokio::spawn(async move { lane2.run_async(|| 2u8).await });
    let t0 = Instant::now();
    while lane.full_queue_spins() < 2 {
        assert!(
            t0.elapsed() < Duration::from_secs(2),
            "both senders must see a full queue"
        );
        tokio::task::yield_now().await;
    }

    // Free two slots while filler[1] keeps the worker busy.
    drop(_wake);
    releases.0[0].send(()).ok();
    started[0].recv().expect("first queued job started");
    started[1].recv().expect("second queued job started");

    let t1 = Instant::now();
    while lane.queued_len() < QUEUE_CAP {
        assert!(
            t1.elapsed() < Duration::from_millis(500),
            "one coalesced wake left a free tip-accept slot with a sender still parked"
        );
        tokio::task::yield_now().await;
    }

    drop(releases);
    let (a, b) = tokio::time::timeout(Duration::from_secs(2), async {
        let a = first.await.expect("first");
        let b = second.await.expect("second");
        (a, b)
    })
    .await
    .expect("jobs finish");
    holder.join().expect("holder");
    lane.wait_idle();
    assert_eq!((a, b), (1, 2));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn owned_job_finishes_after_waiter_abort() {
    let lane = Arc::new(TipAcceptLane::new(QUEUE_CAP));
    let saw = Arc::new(AtomicU8::new(0));
    let saw_job = Arc::clone(&saw);
    let (started_tx, started_rx) = mpsc::sync_channel(1);
    let (release_tx, release_rx) = mpsc::sync_channel(1);
    let lane_t = Arc::clone(&lane);
    let waiter = tokio::spawn(async move {
        lane_t
            .run_async(move || {
                saw_job.fetch_add(1, Ordering::SeqCst);
                started_tx.send(()).unwrap();
                let _ = release_rx.recv();
                saw_job.fetch_add(1, Ordering::SeqCst);
            })
            .await;
    });
    started_rx.recv().expect("job started");
    waiter.abort();
    release_tx.send(()).unwrap();
    let t0 = Instant::now();
    while saw.load(Ordering::SeqCst) < 2 {
        assert!(
            t0.elapsed() < Duration::from_secs(2),
            "aborted waiter left the tip-accept job unfinished"
        );
        tokio::task::yield_now().await;
    }
    lane.wait_idle();
}

#[test]
fn sync_blocking_send_waits_when_queue_full() {
    let lane = Arc::new(TipAcceptLane::new(2));
    let (holder_tx, holder_rx) = mpsc::sync_channel(1);
    let release = Arc::new((Mutex::new(false), Condvar::new()));
    let _wake = ReleaseOnDrop(Arc::clone(&release));
    let rel = Arc::clone(&release);
    let lane_h = Arc::clone(&lane);
    let holder = thread::spawn(move || {
        lane_h.run(move || {
            holder_tx.send(()).ok();
            wait_for_gate(&rel);
        });
    });
    holder_rx.recv().expect("holder running");

    let mut release_txs = Vec::new();
    for _ in 0..2 {
        let (tx, rx) = mpsc::sync_channel::<()>(1);
        assert!(enqueue_or_full(
            &lane,
            Box::new(move || {
                let _ = rx.recv();
            })
        ));
        release_txs.push(tx);
    }
    let _fillers = ReleaseFillers(release_txs);

    let (done_tx, done_rx) = mpsc::sync_channel(1);
    let lane_s = Arc::clone(&lane);
    let sender = thread::spawn(move || {
        let v = lane_s.run(|| 42u32);
        done_tx.send(v).ok();
    });
    assert!(
        done_rx.recv_timeout(Duration::from_millis(100)).is_err(),
        "sync run must block while queue is full"
    );
    drop(_fillers);
    drop(_wake);
    assert_eq!(done_rx.recv_timeout(Duration::from_secs(2)), Ok(42));
    sender.join().expect("sender");
    holder.join().expect("holder");
}

#[tokio::test]
async fn lane_panic_propagates_and_keeps_worker_alive() {
    let lane = TipAcceptLane::new(QUEUE_CAP);
    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        lane.run(|| panic!("sync boom"));
    }));
    assert!(res.is_err());
    assert_eq!(lane.run(|| 11), 11);

    let lane = Arc::new(TipAcceptLane::new(QUEUE_CAP));
    let lane_p = Arc::clone(&lane);
    let err = tokio::spawn(async move { lane_p.run_async(|| panic!("async boom")).await })
        .await
        .expect_err("async panic must propagate");
    assert!(err.is_panic());
    assert_eq!(lane.run_async(|| 22).await, 22);
    lane.wait_idle();
}

#[test]
fn lane_nested_waits_are_noops_and_drop_drains_queued() {
    let lane = Arc::new(TipAcceptLane::new(QUEUE_CAP));
    let lane_in = Arc::clone(&lane);
    lane.run(move || {
        lane_in.wait_idle();
        lane_in.wait_current_job();
        lane_in.drain_queued();
    });
    drop(lane);

    let order = Arc::new(Mutex::new(Vec::new()));
    let lane = TipAcceptLane::new(QUEUE_CAP);
    for i in 0..3u8 {
        let o = Arc::clone(&order);
        assert!(enqueue_or_full(
            &lane,
            Box::new(move || o.lock().unwrap().push(i))
        ));
    }
    drop(lane);
    assert_eq!(*order.lock().unwrap(), vec![0, 1, 2]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn async_enqueue_cancel_while_full_does_not_lose_slot() {
    let lane = Arc::new(TipAcceptLane::new(1));
    let (holder_tx, holder_rx) = mpsc::sync_channel(1);
    let release = Arc::new((Mutex::new(false), Condvar::new()));
    let _wake = ReleaseOnDrop(Arc::clone(&release));
    let rel = Arc::clone(&release);
    let lane_h = Arc::clone(&lane);
    let holder = thread::spawn(move || {
        lane_h.run(move || {
            holder_tx.send(()).ok();
            wait_for_gate(&rel);
        });
    });
    holder_rx.recv().expect("holder running");

    let (filler_tx, filler_rx) = mpsc::sync_channel::<()>(1);
    assert!(enqueue_or_full(
        &lane,
        Box::new(move || {
            let _ = filler_rx.recv();
        }),
    ));
    let _fillers = ReleaseFillers(vec![filler_tx]);

    let parked_note = lane.send_parked().notified();
    tokio::pin!(parked_note);
    parked_note.as_mut().enable();
    let lane_c = Arc::clone(&lane);
    let cancelled = tokio::spawn(async move { lane_c.run_async(|| 1u8).await });
    tokio::time::timeout(Duration::from_secs(2), parked_note)
        .await
        .expect("cancelled sender parked");
    cancelled.abort();
    let err = cancelled
        .await
        .expect_err("cancelled sender must not complete");
    assert!(err.is_cancelled(), "expected cancellation, got {err:?}");

    drop(_fillers);
    drop(_wake);
    let got = tokio::time::timeout(Duration::from_secs(2), lane.run_async(|| 2u8))
        .await
        .expect("slot lost after cancelling parked sender");
    assert_eq!(got, 2);
    holder.join().expect("holder");
}

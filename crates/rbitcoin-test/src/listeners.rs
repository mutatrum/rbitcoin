//! Shared listener-wait helpers for `rbitcoin-test` journeys.

use std::net::SocketAddr;
use std::path::Path;
use std::time::Duration;
use tokio::net::TcpStream;
use tokio::task::JoinHandle;

/// Ephemeral IPv4 loopback bind target (`127.0.0.1:0`).
pub fn any_port() -> SocketAddr {
    "127.0.0.1:0".parse().unwrap()
}

/// The address `run_p2p` bound for `name`, from `{datadir}/run/{name}.addr`, waiting up to `wait`.
pub async fn published_listener_within(datadir: &Path, name: &str, wait: Duration) -> SocketAddr {
    rbitcoin_node::run::wait_published_listener(datadir, name, wait).await
}

/// The address `run_p2p` bound for `name`, from `{datadir}/run/{name}.addr`.
pub async fn published_listener(datadir: &Path, name: &str) -> SocketAddr {
    published_listener_within(datadir, name, Duration::from_secs(20)).await
}

/// Like [`published_listener_within`], failing promptly if `join` exits first.
pub async fn published_listener_or_exit<T: std::fmt::Debug>(
    datadir: &Path,
    name: &str,
    wait: Duration,
    join: &mut JoinHandle<T>,
) -> SocketAddr {
    tokio::select! {
        biased;
        outcome = &mut *join => {
            panic!("node exited before publishing {name}: {outcome:?}");
        }
        addr = published_listener_within(datadir, name, wait) => addr,
    }
}

/// Retry TCP connects until every listener in `addrs` accepts or 20s elapse.
pub async fn wait_listeners(addrs: &[SocketAddr]) {
    crate::poll_until(
        Duration::from_secs(20),
        Duration::from_millis(20),
        || async {
            for addr in addrs {
                if TcpStream::connect(*addr).await.is_err() {
                    return Err(format!("connect {addr} after publish"));
                }
            }
            Ok(())
        },
    )
    .await;
}

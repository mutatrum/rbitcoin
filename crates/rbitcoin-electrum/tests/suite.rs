rbitcoin_store::skip_flushes_before_main!();

mod electrum_sh_journey;
mod json_cpu;
mod server;
mod silent_scan;
mod source_cap;
mod tweaks;

/// Admit as an unattributed relay through
/// [`rbitcoin_net::MempoolHub::accept_tx_from_async`].
pub(crate) trait Admit {
    fn admit(
        &self,
        tx: &bitcoin::Transaction,
    ) -> Result<rbitcoin_net::AcceptResult, rbitcoin_net::AcceptError>;
}

impl Admit for std::sync::Arc<rbitcoin_net::MempoolHub> {
    fn admit(
        &self,
        tx: &bitcoin::Transaction,
    ) -> Result<rbitcoin_net::AcceptResult, rbitcoin_net::AcceptError> {
        let hub = std::sync::Arc::clone(self);
        let tx = tx.clone();
        let run = move || {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("admit runtime")
                .block_on(hub.accept_tx_from_async(tx, rbitcoin_net::TxOrigin::Relay(None)))
        };
        if tokio::runtime::Handle::try_current().is_ok() {
            std::thread::spawn(run).join().expect("admit thread")
        } else {
            run()
        }
    }
}

Fixed

- **The overlay test binary builds under `-D warnings`.** Drop the unused
  `tokio::net::TcpListener` import left in `uploaded_watch_returns_only_after_the_subscription_drops`
  after its listener moved to the shared `bind_loopback` helper.
- **Overlay cjdns readiness waits out a post-TCP core restart.** After the
  TCP probe succeeds, `cjdns-ready.sh` gives the runner's cjdns 22.3 core its
  post-TCP crash window, then waits for both TUN devices and bindable
  addresses instead of failing on a snapshot taken while `rbtc1` is being
  restarted.

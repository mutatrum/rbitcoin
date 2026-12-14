Fixed

- **A node whose peer has only the genesis block leaves IBD.** On a fresh
  regtest chain the header walk ended at genesis, but IBD never counted
  height 0 as caught up, so it re-asked for headers every stall interval and
  Esplora never opened until the peer mined a block. At genesis every live
  peer is now asked for headers, whatever height it advertised, and once
  each has answered empty, with the proven walk at genesis, IBD ends. IBD
  reports that it caught up, so the node enters tip mode whether the peer
  came from `--connect` or the address book. Peer death at height 0 is not a
  catch-up, and neither is genesis below the network's `--min-chain-work`
  floor (Testnet4). When catch-up returns incomplete at genesis, a
  `--connect` node still enters tip-follow and redials its pinned peers
  there. With tip indexes off and no run deadline, catch-up does not return
  when its peers die: IBD keeps redialing, as Bitcoin Core does.

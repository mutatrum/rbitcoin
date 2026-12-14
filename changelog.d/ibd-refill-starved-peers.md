Changed

- **IBD refills a drained peer within 5 ms.** The getdata assign ran every
  50 ms, and a peer serving small blocks finished its whole request well
  inside that and then sat idle. While a peer that takes block requests has
  nothing in flight and the body queue holds less than one window, the
  assign now runs every 5 ms.
- **An assign pass no longer sends one `getdata` per block.** The peer
  writer merges the getdata commands already queued behind the one it is
  sending. One message per block is what an rbitcoin peer's rate limit
  answered with a disconnect.

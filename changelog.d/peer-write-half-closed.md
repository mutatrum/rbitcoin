Fixed

- **Peer sessions exit cleanly when the write half closes mid-handler.**
  `peer_session_with` already treated `writer_done` and read-side socket IO
  errors as clean peer disconnects, but a session handler queueing a reply
  after the writer exited propagated `Protocol("peer write half closed")`.
  The session now treats its own closed writer channel as a clean exit.

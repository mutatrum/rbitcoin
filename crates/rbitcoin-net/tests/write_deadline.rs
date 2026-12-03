use rbitcoin_net::write_deadline::{ResponseBudget, WriteDeadline};
use std::future::Future;
use std::io::{self, IoSlice};
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::Duration;
use tokio::io::AsyncWrite;

struct FlagWrite {
    vectored: bool,
}

impl AsyncWrite for FlagWrite {
    fn poll_write(
        self: Pin<&mut Self>,
        _cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        Poll::Ready(Ok(buf.len()))
    }

    fn poll_flush(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }

    fn poll_shutdown(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }

    fn is_write_vectored(&self) -> bool {
        self.vectored
    }
}

#[derive(Default)]
struct PendingThenWrite {
    pending: bool,
}

impl AsyncWrite for PendingThenWrite {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        self.poll_write_vectored(cx, &[IoSlice::new(buf)])
    }

    fn poll_write_vectored(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bufs: &[IoSlice<'_>],
    ) -> Poll<io::Result<usize>> {
        if !self.pending {
            self.pending = true;
            cx.waker().wake_by_ref();
            return Poll::Pending;
        }
        self.pending = false;
        Poll::Ready(Ok(bufs.iter().map(|b| b.len()).sum()))
    }

    fn poll_flush(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }

    fn poll_shutdown(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }
}

fn poll_once<F: Future>(fut: Pin<&mut F>) -> Poll<F::Output> {
    let waker = std::task::Waker::noop();
    let mut cx = Context::from_waker(waker);
    fut.poll(&mut cx)
}

/// Neighborhood of the HTTP write wrapper: vectored-ness follows the inner
/// socket, and a stall equal to the allowance still writes.
#[tokio::test]
async fn write_deadline_follows_inner_and_allows_equal_stall() {
    let budget = Arc::new(ResponseBudget::default());
    let vectored = WriteDeadline::new(
        FlagWrite { vectored: true },
        Duration::from_secs(1),
        1,
        Arc::clone(&budget),
    );
    assert!(AsyncWrite::is_write_vectored(&vectored));
    let scalar = WriteDeadline::new(
        FlagWrite { vectored: false },
        Duration::from_secs(1),
        1,
        budget,
    );
    assert!(!AsyncWrite::is_write_vectored(&scalar));

    tokio::time::pause();
    let budget = Arc::new(ResponseBudget::default());
    let mut w = WriteDeadline::new(
        PendingThenWrite::default(),
        Duration::from_secs(1),
        1,
        budget,
    );
    let write = tokio::io::AsyncWriteExt::write(&mut w, &[1]);
    tokio::pin!(write);
    assert!(
        poll_once(write.as_mut()).is_pending(),
        "the first blocked write parks"
    );
    tokio::time::advance(Duration::from_secs(1)).await;
    assert_eq!(
        write.await.unwrap(),
        1,
        "a stall equal to the allowance still writes"
    );
}

//! Standard output, written on a thread of its own.
//!
//! The main loop must neither wait for an editor that is slow to read, or both could wait for
//! each other, nor leave a message half written when it stops.

use std::io::{ErrorKind, Write};
use std::pin::Pin;
use std::sync::mpsc::{Sender, channel};
use std::task::{Context, Poll};

use futures::AsyncWrite;
use tokio::task::JoinHandle;

/// Takes everything at once, for the writing thread.
pub struct Output(Sender<Vec<u8>>);

/// The standard output of the process, and the thread that writes it. The thread ends once
/// the [`Output`] is dropped and all it was given is written, or when nobody reads any more.
pub fn write() -> (Output, JoinHandle<()>) {
    let (sender, receiver) = channel::<Vec<u8>>();
    let writing = tokio::task::spawn_blocking(move || {
        let mut output = std::io::stdout().lock();
        for bytes in receiver {
            if output
                .write_all(&bytes)
                .and_then(|()| output.flush())
                .is_err()
            {
                return;
            }
        }
    });
    (Output(sender), writing)
}

impl AsyncWrite for Output {
    fn poll_write(
        self: Pin<&mut Self>,
        _: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        let sent = self.0.send(bytes.to_vec());
        Poll::Ready(sent.map_or_else(|_| Err(ErrorKind::BrokenPipe.into()), |()| Ok(bytes.len())))
    }

    fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Poll::Ready(Ok(()))
    }

    fn poll_close(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Poll::Ready(Ok(()))
    }
}

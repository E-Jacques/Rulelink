//! Standard input, read on a thread of its own.
//!
//! The reading thread of tokio's standard input holds the runtime until the read ends: after
//! `exit`, the process would stay for as long as the editor keeps the pipe open. A plain
//! thread ends with the process.

use std::io::{ErrorKind, Read};

use futures::channel::mpsc;
use futures::{AsyncBufRead, SinkExt, TryStreamExt};

/// Bytes asked for in one read.
const CHUNK: usize = 64 * 1024;

/// Chunks read ahead of the server. Beyond it, the editor waits.
const AHEAD: usize = 16;

/// The standard input of the process. Call once: two readers would share the messages.
///
/// # Errors
/// The operating system refuses to start a thread.
pub fn read() -> std::io::Result<impl AsyncBufRead> {
    let (mut sender, receiver) = mpsc::channel(AHEAD);
    std::thread::Builder::new()
        .name("stdin".to_owned())
        .spawn(move || {
            let mut input = std::io::stdin().lock();
            loop {
                let mut chunk = vec![0; CHUNK];
                let read = match input.read(&mut chunk) {
                    Ok(0) => return,
                    Ok(length) => {
                        chunk.truncate(length);
                        Ok(chunk)
                    }
                    Err(error) if error.kind() == ErrorKind::Interrupted => continue,
                    Err(error) => Err(error),
                };
                let last = read.is_err();
                // Refused once the server has stopped.
                if futures::executor::block_on(sender.send(read)).is_err() || last {
                    return;
                }
            }
        })?;
    Ok(receiver.into_async_read())
}

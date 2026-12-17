//! The background halves of a joined connection. The game supplies the
//! writer and producer: only it knows the messages and streaming policy.

use std::{future::Future, time::Duration};
use tokio::task::JoinHandle;

pub struct SessionTasks {
    writer: JoinHandle<()>,
    producer: JoinHandle<()>,
}

impl SessionTasks {
    pub fn start(
        writer: impl Future<Output = ()> + Send + 'static,
        producer: impl Future<Output = ()> + Send + 'static,
    ) -> Self {
        Self {
            writer: tokio::spawn(writer),
            producer: tokio::spawn(producer),
        }
    }

    /// Called after the game has saved and unregistered the peer. Stop
    /// producing before releasing the last sender so the writer can drain;
    /// never make a reconnect wait indefinitely on a peer that stopped reading.
    pub async fn finish(self, release: impl FnOnce(), grace: Duration) {
        self.producer.abort();
        release();
        let _ = tokio::time::timeout(grace, self.writer).await;
    }
}

//! The socket host. Each connection belongs to the game; waiting for
//! another peer and stopping an idle listener do not need its context.

use std::{future::Future, io, net::SocketAddr, time::Duration};
use tokio::net::{TcpListener, TcpStream};

pub async fn serve<F>(
    listener: TcpListener,
    stop: impl Future<Output = ()>,
    mut connection: impl FnMut(TcpStream, SocketAddr) -> F,
    mut accept_error: impl FnMut(io::Error),
) where
    F: Future + Send + 'static,
    F::Output: Send + 'static,
{
    tokio::pin!(stop);
    loop {
        tokio::select! {
            _ = &mut stop => return,
            result = listener.accept() => match result {
                Ok((socket, addr)) => {
                    // A slow handshake must never occupy the accept loop.
                    tokio::spawn(connection(socket, addr));
                }
                Err(error) => {
                    accept_error(error);
                    // A full descriptor table must neither kill the server
                    // nor busy-loop until a connection finally leaves.
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::{io::AsyncReadExt, sync::oneshot, time::timeout};

    #[tokio::test]
    async fn an_idle_peer_does_not_block_the_next_peer_or_listener_shutdown() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let (stop, stopped) = oneshot::channel::<()>();
        let (accepted, mut peers) = tokio::sync::mpsc::unbounded_channel();
        let task = tokio::spawn(serve(
            listener,
            async {
                let _ = stopped.await;
            },
            move |mut socket, peer| {
                let accepted = accepted.clone();
                async move {
                    accepted.send(peer).unwrap();
                    let _ = socket.read_u8().await;
                }
            },
            |err| panic!("{err}"),
        ));
        timeout(Duration::from_secs(5), async {
            let first = TcpStream::connect(addr).await.unwrap();
            assert_eq!(peers.recv().await, Some(first.local_addr().unwrap()));
            let second = TcpStream::connect(addr).await.unwrap();
            assert_eq!(peers.recv().await, Some(second.local_addr().unwrap()));
            stop.send(()).unwrap();
            task.await.unwrap();
        })
        .await
        .unwrap();
    }
}

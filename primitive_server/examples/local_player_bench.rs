//! Bounded loopback benchmark: admission, spawn-area chunk streaming and
//! snapshot fan-out. No rendering, terrain walking or public endpoint.
use anyhow::{ensure, Result};
use primitive_shared::{
    net::{read_message, write_message},
    protocol::{ClientMessage, ServerMessage, PROTOCOL_VERSION},
    secure,
    types::ChunkPos,
};
use std::time::Duration;
use tokio::time::{timeout, Instant};

async fn player(i: usize, n: usize, end: Instant) -> Result<(usize, usize)> {
    let name = format!("bench{n}p{i}");
    let (mut s, _) = secure::connect("127.0.0.1:17878", &secure::Login::named(&name))
        .await
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    let ServerMessage::Welcome {
        spawn: (x, y, z),
        protocol_version,
        ..
    } = read_message(&mut s).await?
    else {
        anyhow::bail!("no welcome")
    };
    ensure!(protocol_version == PROTOCOL_VERSION);
    println!("joined {name}");
    let (cx, cz) = (
        (x.floor() as i32).div_euclid(16),
        (z.floor() as i32).div_euclid(16),
    );
    let mut area: Vec<_> = (-4i32..=4)
        .flat_map(|a| (-4i32..=4).map(move |b| (a, b)))
        .collect();
    // Each client streams the same square in a different order: the first
    // client warms spawn, the others still cost encoding and delivery.
    area.sort_by_key(|&(a, b)| (a * a + b * b, (a * 7 + b * 11 + i as i32).rem_euclid(17)));
    let (mut next, mut tick) = (Instant::now(), Instant::now());
    let (mut sent, mut chunks, mut messages, mut seq) = (0, 0, 0, 0);
    loop {
        if Instant::now() >= end {
            break;
        }
        if sent < area.len() && Instant::now() >= next {
            let last = (sent + 4).min(area.len());
            let positions = area[sent..last]
                .iter()
                .map(|(a, b)| ChunkPos::new(cx + a, cz + b))
                .collect();
            write_message(&mut s, &ClientMessage::RequestChunks(positions)).await?;
            sent = last;
            next = Instant::now() + Duration::from_millis(500);
        }
        if Instant::now() >= tick {
            seq += 100;
            write_message(
                &mut s,
                &ClientMessage::UpdateTransform {
                    x,
                    y,
                    z,
                    yaw: seq as f32 * 0.02,
                    pitch: 0.0,
                    on_ground: true,
                    sequence: seq,
                },
            )
            .await?;
            tick = Instant::now() + Duration::from_millis(100);
        }
        // Only cancel the frame read at the end, when this socket is retired.
        match tokio::time::timeout_at(end, read_message::<_, ServerMessage>(&mut s)).await {
            Err(_) => break,
            Ok(msg) => {
                messages += 1;
                match msg? {
                    ServerMessage::Ping { nonce } => {
                        write_message(&mut s, &ClientMessage::Pong { nonce }).await?
                    }
                    ServerMessage::ChunkData(_) => chunks += 1,
                    ServerMessage::Kick(reason) => anyhow::bail!("{name}: kicked: {reason:?}"),
                    ServerMessage::Error(reason) => {
                        anyhow::bail!("{name}: {reason}")
                    }
                    _ => (),
                }
            }
        }
    }
    ensure!(chunks > 0 && messages > 0, "{name}: no chunk stream");
    Ok((chunks, messages))
}
#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    let n = std::env::args()
        .nth(1)
        .unwrap_or_default()
        .parse::<usize>()?;
    ensure!([1, 4, 8, 16].contains(&n));
    let seconds = std::env::args().nth(2).map(|s| s.parse::<u64>()).transpose()?.unwrap_or(45);
    ensure!((10..=14400).contains(&seconds));
    let end = Instant::now() + Duration::from_secs(seconds);
    let mut clients = Vec::new();
    for i in 0..n {
        clients.push(tokio::spawn(player(i, n, end)));
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
    let (mut ok, mut chunks, mut msgs) = (0, 0, 0);
    for c in clients {
        match timeout(end.saturating_duration_since(Instant::now()) + Duration::from_secs(10), c).await?? {
            Ok((a, b)) => {
                ok += 1;
                chunks += a;
                msgs += b
            }
            Err(e) => eprintln!("client failed: {e}"),
        }
    }
    println!("RESULT completed={ok}/{n} chunks={chunks} messages={msgs}");
    ensure!(ok == n);
    Ok(())
}

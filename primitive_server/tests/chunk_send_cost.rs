//! **What sending a chunk costs the server**, in bytes and in time.
//!
//! ```text
//! cargo test --profile quick -p primitive_server --no-default-features \
//!     --test chunk_send_cost -- --ignored --nocapture
//! ```
//!
//! The chunks are the benchmark world's (seed 4242) round its spawn, packed
//! as the server's cache keeps them; each is framed for the wire exactly as
//! `connection::send_chunks` frames it (`players::frame_chunk`), and timed
//! on one thread. A measurement, not an assertion.

use std::time::Instant;

use primitive_shared::packed::PackedChunk;
use primitive_shared::types::ChunkPos;
use primitive_shared::worldgen::WorldGen;

#[test]
#[ignore = "a measurement, not an assertion -- run it explicitly, in --profile quick or --release"]
fn what_framing_a_chunk_for_the_wire_costs() {
    let gen = WorldGen::new(4242);
    let (sx, sz) = gen.spawn_column();
    let centre = ChunkPos::from_global(sx, sz).0;
    let mut packed = Vec::new();
    for dz in -6..=6 {
        for dx in -6..=6 {
            packed.push(PackedChunk::pack(&gen.generate_chunk(ChunkPos::new(centre.x + dx, centre.z + dz))));
        }
    }
    let count = packed.len();
    // The way chunks are framed and the plain way (`frame_chunk_unpacked`),
    // in interleaved rounds so the machine's load falls on both alike.
    use primitive_server::net::players::{frame_chunk, frame_chunk_unpacked};
    type Framer = fn(&PackedChunk) -> Option<std::sync::Arc<[u8]>>;
    let ways: [(&str, Framer); 2] =
        [("from the sections", frame_chunk), ("unpacked", frame_chunk_unpacked)];
    let mut times: [Vec<f64>; 2] = [Vec::new(), Vec::new()];
    let mut bytes = 0usize;
    for _ in 0..7 {
        for (way, (_, frame)) in ways.iter().enumerate() {
            bytes = 0;
            let started = Instant::now();
            for chunk in &packed {
                bytes += frame(chunk).expect("framed").len();
            }
            times[way].push(started.elapsed().as_secs_f64() * 1000.0 / count as f64);
        }
    }
    println!("chunk send: {count} chunks, {:.0} B a chunk on the wire, one thread", bytes as f64 / count as f64);
    for (way, (name, _)) in ways.iter().enumerate() {
        let mut t = times[way].clone();
        t.sort_by(f64::total_cmp);
        println!(
            "chunk send {name}: median {:.4} ms a chunk, spread {:.4}-{:.4}",
            t[t.len() / 2],
            t[0],
            t[t.len() - 1]
        );
    }
}

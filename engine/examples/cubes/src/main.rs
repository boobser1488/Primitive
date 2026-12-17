//! A flat world with four materials, viewed as a floor plan. Move the
//! lamp with wasd; the light on the floor is the engine's voxel flood.
use bad_engine_core::{BlockFacts, BlockTable, Chunk, ChunkPos, CHUNK_SIZE_X, CHUNK_SIZE_Z};
use std::io::{self, BufRead};

const FLOOR: u16 = 1;
const WALL: u16 = 2;
const LAMP: u16 = 3;

fn main() -> io::Result<()> {
    let table = BlockTable::filled(|id| match id {
        FLOOR | WALL => BlockFacts::default().with_opaque(true).with_opacity(15),
        LAMP => BlockFacts::default().with_emission(15),
        _ => BlockFacts::default(),
    });
    let mut world = Chunk::flat(ChunkPos::new(0, 0), FLOOR);
    for z in 3..12 {
        world.set(8, 1, z, WALL);
    }
    let (mut x, mut z) = (4usize, 8usize);
    let mut lines = io::stdin().lock().lines();
    loop {
        world.set(x, 1, z, LAMP);
        let light = bad_engine_voxel::lighting::compute_isolated(&world.blocks, &table);
        for row in 0..CHUNK_SIZE_Z {
            let line: String = (0..CHUNK_SIZE_X)
                .map(|col| match world.get(col, 1, row) {
                    WALL => '#',
                    LAMP => '@',
                    _ => char::from_digit(u32::from(light[Chunk::index(col, 1, row)] >> 4), 16)
                        .unwrap(),
                })
                .collect();
            println!("{line}");
        }
        println!("wasd + Enter: move; q: quit");
        let Some(line) = lines.next().transpose()? else {
            break;
        };
        for c in line.chars() {
            let (nx, nz) = match c {
                'w' => (x, z.saturating_sub(1)),
                's' => (x, (z + 1).min(CHUNK_SIZE_Z - 1)),
                'a' => (x.saturating_sub(1), z),
                'd' => ((x + 1).min(CHUNK_SIZE_X - 1), z),
                'q' => return Ok(()),
                _ => continue,
            };
            if world.get(nx, 1, nz) != WALL {
                world.set(x, 1, z, bad_engine_core::AIR);
                (x, z) = (nx, nz);
            }
        }
    }
    Ok(())
}

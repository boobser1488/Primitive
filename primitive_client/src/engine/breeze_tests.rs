use super::*;
use primitive_shared::types::{Chunk, ChunkPos, BLOCK_AIR, BLOCK_GRASS, BLOCK_STONE, CHUNK_VOLUME};

/// Grass at y = 10 over stone, nine chunks, with some cells written over
/// it, and its light worked out.
fn world(cells: &[((i32, i32, i32), BlockId)]) -> (ChunkManager, LightMap) {
    let mut chunks = ChunkManager::new(4);
    for cx in -1..=1 {
        for cz in -1..=1 {
            let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
            for lz in 0..16usize {
                for lx in 0..16usize {
                    for y in 0..10 {
                        blocks[Chunk::index(lx, y, lz)] = BLOCK_STONE;
                    }
                    blocks[Chunk::index(lx, 10, lz)] = BLOCK_GRASS;
                }
            }
            chunks.insert(Chunk { pos: ChunkPos::new(cx, cz), blocks });
        }
    }
    for &((x, y, z), block) in cells {
        let pos = ChunkPos::new(x.div_euclid(16), z.div_euclid(16));
        let mut chunk = chunks.get(pos).unwrap().clone();
        chunk.set(x.rem_euclid(16) as usize, y as usize, z.rem_euclid(16) as usize, block);
        chunks.insert(chunk);
    }
    let mut light = LightMap::new();
    for cx in -1..=1 {
        for cz in -1..=1 {
            light.load_chunk(&chunks, ChunkPos::new(cx, cz));
        }
    }
    (chunks, light)
}

fn summer() -> f32 {
    primitive_shared::season::MIDSUMMER_WORLD_TIME + 0.5
}

fn autumn() -> f32 {
    summer() + primitive_shared::season::SEASON_DAYS
}

/// Runs the pool for some seconds and hands back the most of each kind
/// seen at once.
fn most(chunks: &ChunkManager, light: &LightMap, player: Vec3, strength: f32, time: f32, seconds: f32) -> [usize; 3] {
    let mut breeze = Breeze::new();
    let mut most = [0; 3];
    for _ in 0..(seconds * 30.0) as usize {
        let air = Air { chunks, light, player, wind: Wind { toward: 0.6, strength }, world_time: time, wet: false, layers: None, worldgen: None };
        breeze.update(&air, 1.0 / 30.0);
        for (slot, kind) in [Kind::Streak, Kind::Dust, Kind::Leaf].into_iter().enumerate() {
            most[slot] = most[slot].max(breeze.count(kind));
        }
        assert!(breeze.count(Kind::Streak) <= MAX_STREAKS);
        assert!(breeze.count(Kind::Dust) <= MAX_DUST);
        assert!(breeze.count(Kind::Leaf) <= MAX_LEAVES);
    }
    most
}

#[test]
fn the_air_is_drawn_only_in_a_strong_wind_and_only_under_open_sky() {
    let (open, light) = world(&[]);
    let field = Vec3::new(8.0, 11.0, 8.0);
    let [streaks, dust, _] = most(&open, &light, field, 0.3, summer(), 10.0);
    assert_eq!(streaks + dust, 0, "moving air drawn in a breeze");
    let [streaks, dust, _] = most(&open, &light, field, 0.95, summer(), 10.0);
    assert!(streaks > 0 && dust > 0, "a gale over an open field drew {streaks} streaks and {dust} specks");

    // A cave: a hollow in the stone under the meadow, sealed.
    let mut hollow = Vec::new();
    for x in 2..14 {
        for z in 2..14 {
            for y in 4..7 {
                hollow.push(((x, y, z), BLOCK_AIR));
            }
        }
    }
    let (cave, light) = world(&hollow);
    let [streaks, dust, _] = most(&cave, &light, Vec3::new(8.0, 4.0, 8.0), 0.95, summer(), 10.0);
    assert_eq!(streaks + dust, 0, "wind drawn in a sealed cave");

    // A hut: stone walls and a roof over the player, a doorway open.
    let mut hut = Vec::new();
    for x in 4..=12 {
        for z in 4..=12 {
            hut.push(((x, 15, z), BLOCK_STONE));
            let wall = x == 4 || x == 12 || z == 4 || z == 12;
            let door = z == 4 && x == 8;
            if wall && !door {
                for y in 11..15 {
                    hut.push(((x, y, z), BLOCK_STONE));
                }
            }
        }
    }
    let (indoors, light) = world(&hut);
    let [streaks, dust, _] = most(&indoors, &light, Vec3::new(8.5, 11.0, 9.5), 0.95, summer(), 10.0);
    assert_eq!(streaks + dust, 0, "wind drawn inside a hut");
}

/// A crown of `leaves` from y = 14 to 16 over a trunk, a few columns
/// round the player.
fn grove(leaves: BlockId) -> Vec<((i32, i32, i32), BlockId)> {
    let mut cells = Vec::new();
    for (tx, tz) in [(4, 4), (12, 5), (5, 13), (13, 12)] {
        for y in 11..14 {
            cells.push(((tx, y, tz), types::BLOCK_LOG));
        }
        for dx in -2..=2 {
            for dz in -2..=2 {
                for y in 14..17 {
                    cells.push(((tx + dx, y, tz + dz), leaves));
                }
            }
        }
    }
    cells
}

#[test]
fn leaves_fall_only_from_broadleaf_crowns_and_lie_where_they_land() {
    let player = Vec3::new(8.5, 11.0, 8.5);
    let (oaks, light) = world(&grove(types::BLOCK_LEAVES));
    let mut breeze = Breeze::new();
    let mut landed = 0;
    for _ in 0..(40.0 * 30.0) as usize {
        let air = Air { chunks: &oaks, light: &light, player, wind: Wind { toward: 0.6, strength: 0.7 }, world_time: autumn(), wet: false, layers: None, worldgen: None };
        breeze.update(&air, 1.0 / 30.0);
        for leaf in breeze.live.iter().filter(|m| m.kind == Kind::Leaf && m.landed) {
            landed += 1;
            let under = oaks.block_at(leaf.position.x.floor() as i32, (leaf.position.y - 0.5).floor() as i32, leaf.position.z.floor() as i32);
            assert!(under.is_some_and(|b| types::is_collidable(b) || types::is_liquid(b)), "a leaf lies on air at {:?}", leaf.position);
        }
    }
    assert!(landed > 0, "no leaf came down in an oak wood in an autumn wind");

    for conifer in [types::BLOCK_PINE_NEEDLES, types::BLOCK_FIR_NEEDLES, types::BLOCK_PALM_FRONDS] {
        let (wood, light) = world(&grove(conifer));
        let [_, _, leaves] = most(&wood, &light, player, 0.95, autumn(), 30.0);
        assert_eq!(leaves, 0, "leaves fell from a crown of block {conifer}");
    }
    let [_, _, leaves] = most(&oaks, &light, player, 0.2, summer(), 30.0);
    assert_eq!(leaves, 0, "green leaves torn off an oak by a summer breeze");
}

#[test]
fn the_air_and_the_leaves_never_outnumber_their_caps() {
    let (oaks, light) = world(&grove(types::BLOCK_MAPLE_LEAVES));
    // `most` asserts the caps every frame.
    let [streaks, dust, leaves] = most(&oaks, &light, Vec3::new(8.5, 11.0, 8.5), 1.0, autumn(), 60.0);
    assert!(streaks > 0 && dust > 0 && leaves > 0, "{streaks} {dust} {leaves}: the gale in a maple wood drew nothing to cap");
}

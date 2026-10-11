//! **Real trees felled, as a player sees them come down.**
//!
//! "анимация и падение акации и других деревьев сломаны". The slope's
//! felling scenario (`slope_tests`) fells a tree typed in by hand -- six
//! logs and a few leaves -- and every tree the generator grows now is more
//! than that: an acacia is a crooked stem of pieces under a plate, an oak
//! and a birch carry limbs of boughs. So these take the tree out of a
//! generated world, cell for cell, stand it in the test field and fell it.
//!
//! The pictures, through the real renderer, a player's fov and filtering:
//!
//! ```text
//! PRIMITIVE_SCENARIO_SHOTS=<absolute dir> PRIMITIVE_SCENARIO_FOV=95 PRIMITIVE_SCENARIO_ANISOTROPY=16 \
//!     cargo test -p primitive_client --lib scenario::felling_tests -- --ignored --nocapture
//! ```

use super::*;
use primitive_shared::types as t;
use primitive_shared::types::{BlockId, Chunk, ChunkPos, CHUNK_SIZE_X, CHUNK_SIZE_Y};
use primitive_shared::worldgen::{Biome, Preset, WorldGen, Zone};

/// A name, where its biome is, how far its crown reaches, and which wood
/// stands at its foot.
type Species = (&'static str, Zone, Biome, i32, fn(BlockId) -> bool);

/// A cell relative to the root of the tree, and what stands there.
type Tree = Vec<((i32, i32, i32), BlockId)>;

/// Is this part of a tree, for the copy: the wood, the pieces, the crown.
fn of_a_tree(block: BlockId) -> bool {
    primitive_shared::wood::is_log(block) || t::is_branch(block) || t::is_leafy(block)
}

/// **A lone tree of a biome, out of a generated world**: the first trunk
/// along the generator's own transect that stands on the ground with no
/// other tree's wood within `reach` of its column -- its wood, and the
/// leaves nearer it than any other tree -- relative to its foot.
pub(super) fn real_tree(zone: Zone, biome: Biome, reach: i32, wood: impl Fn(BlockId) -> bool) -> Tree {
    let gen = WorldGen::with_zone(12345, Preset::Normal, zone);
    let side = CHUNK_SIZE_X as i32;
    for cz in (-360..360).step_by(4) {
        for cx in (-160..160).step_by(5) {
            if gen.biome_at(cx * side + 8, cz * side + 8) != biome {
                continue;
            }
            let mut near: Vec<Chunk> = Vec::new();
            for dz in -1..=1 {
                for dx in -1..=1 {
                    near.push(gen.generate_chunk(ChunkPos::new(cx + dx, cz + dz)));
                }
            }
            let at = |x: i32, y: i32, z: i32| -> BlockId {
                if !(0..3 * side).contains(&x) || !(0..3 * side).contains(&z) || !(0..CHUNK_SIZE_Y as i32).contains(&y) {
                    return t::BLOCK_AIR;
                }
                near[((z / side) * 3 + x / side) as usize].get((x % side) as usize, y as usize, (z % side) as usize)
            };
            // Standing wood: a piece, or a log on end -- not a fallen trunk
            // lying in the grass, which the first version cut and called a
            // tree that would not fall.
            let is_wood_up = |b: BlockId| t::is_branch(b) || (primitive_shared::wood::is_log(b) && t::block_axis(b) == t::Axis::Y);
            let foot = |x: i32, y: i32, z: i32| {
                let b = at(x, y, z);
                let under = at(x, y - 1, z);
                (wood(b) || t::is_branch(b)) && !of_a_tree(under) && t::is_collidable(under)
            };
            let mut feet = Vec::new();
            for x in side..2 * side {
                for z in side..2 * side {
                    for y in 1..CHUNK_SIZE_Y as i32 - 1 {
                        if foot(x, y, z) && wood(at(x, y, z)) && is_wood_up(at(x, y, z)) && is_wood_up(at(x, y + 1, z)) {
                            feet.push((x, y, z));
                        }
                    }
                }
            }
            let is_wood = |b: BlockId| primitive_shared::wood::is_log(b) || t::is_branch(b);
            'feet: for &(rx, ry, rz) in &feet {
                // This tree's wood: every log and piece joined to the foot,
                // corner to corner, inside its reach.
                let inside = |x: i32, z: i32| (x - rx).abs() <= reach && (z - rz).abs() <= reach;
                let mut wood_of_it = std::collections::HashSet::new();
                let mut todo = vec![(rx, ry, rz)];
                while let Some((x, y, z)) = todo.pop() {
                    if !inside(x, z) || y < ry || !is_wood(at(x, y, z)) || !wood_of_it.insert((x, y, z)) {
                        continue;
                    }
                    for dx in -1..=1 {
                        for dy in -1..=1 {
                            for dz in -1..=1 {
                                todo.push((x + dx, y + dy, z + dz));
                            }
                        }
                    }
                }
                // One foot: two crowns whose pieces touch are one wood to
                // this flood, and a grove is not the tree being asked about.
                if wood_of_it.iter().filter(|&&(x, y, z)| foot(x, y, z)).count() != 1 {
                    continue 'feet;
                }
                // **Lone**: no other wood inside its reach, so nothing left
                // standing in the pictures is a neighbour cut off at the edge
                // of the copy -- the first version copied by a flood of every
                // tree cell, and a fir's neighbour's crown hung in the air
                // without its trunk in every frame.
                let high = ry + 24;
                let mut other_wood = Vec::new();
                for x in rx - reach - 4..=rx + reach + 4 {
                    for z in rz - reach - 4..=rz + reach + 4 {
                        for y in ry - 2..=high {
                            if is_wood(at(x, y, z)) && !wood_of_it.contains(&(x, y, z)) {
                                if inside(x, z) {
                                    continue 'feet;
                                }
                                other_wood.push((x, y, z));
                            }
                        }
                    }
                }
                // Its leaves: inside its reach and no nearer another tree's
                // wood than its own.
                let distance = |a: (i32, i32, i32), b: &(i32, i32, i32)| (a.0 - b.0).pow(2) + (a.1 - b.1).pow(2) + (a.2 - b.2).pow(2);
                let mut tree: Tree = wood_of_it.iter().map(|&c| ((c.0 - rx, c.1 - ry, c.2 - rz), at(c.0, c.1, c.2))).collect();
                for x in rx - reach..=rx + reach {
                    for z in rz - reach..=rz + reach {
                        for y in ry..=high {
                            let b = at(x, y, z);
                            if !t::is_leafy(b) {
                                continue;
                            }
                            let mine = wood_of_it.iter().map(|w| distance((x, y, z), w)).min().unwrap_or(i32::MAX);
                            let theirs = other_wood.iter().map(|w| distance((x, y, z), w)).min().unwrap_or(i32::MAX);
                            if mine <= theirs {
                                tree.push(((x - rx, y - ry, z - rz), b));
                            }
                        }
                    }
                }
                tree.sort_unstable();
                if wood_of_it.len() >= 5 && tree.len() >= 12 {
                    println!("[felling] a {biome:?} tree of {} cells, {} of wood, at chunk {cx},{cz}", tree.len(), wood_of_it.len());
                    print_tree(&tree, reach);
                    return tree;
                }
            }
        }
    }
    panic!("no lone {biome:?} tree along the transect");
}

/// The tree, a layer at a time from the top, x across and z down: `L` an
/// upright log, `H` a lying one, `B` a bough, `T` a twig, `*` a leaf.
fn print_tree(tree: &Tree, reach: i32) {
    let map: std::collections::HashMap<_, _> = tree.iter().copied().collect();
    let top = tree.iter().map(|((_, y, _), _)| *y).max().unwrap_or(0);
    for y in (0..=top).rev() {
        let rows: Vec<String> = (-reach..=reach)
            .map(|z| {
                (-reach..=reach)
                    .map(|x| match map.get(&(x, y, z)) {
                        Some(&b) if t::is_leafy(b) => '*',
                        Some(&b) if primitive_shared::wood::is_log(b) => {
                            if t::block_axis(b) == t::Axis::Y {
                                'L'
                            } else {
                                'H'
                            }
                        }
                        Some(&b) if t::is_branch(b) => {
                            if t::is_bough(b) {
                                'B'
                            } else {
                                'T'
                            }
                        }
                        Some(_) => '?',
                        None => '.',
                    })
                    .collect()
            })
            .collect();
        println!("y={y:2} {}", rows.join(" "));
    }
}

/// Stands `tree` in the field with its foot at `root`, the three sides but
/// east walled off at the foot so it goes east, fells it, and takes the
/// pictures of the fall named `<name>/...`. Returns the fall.
pub(super) fn fell_and_shoot(s: &mut Scenario, tree: &Tree, root: (i32, i32, i32), name: &str) -> Option<primitive_shared::fall::TreeFall> {
    let (x0, g1, z) = root;
    // From the south, square to the fall, far enough to see the whole of it
    // -- and there first, so the field it is built in is loaded.
    s.stand_at(feet_on(x0 + 5, z + 15));
    for (dx, dz) in [(-1, 0), (0, -1), (0, 1)] {
        s.server().place_block(x0 + dx, g1, z + dz, t::BLOCK_STONE);
    }
    let cells: Vec<_> = tree.iter().map(|&((dx, dy, dz), b)| ((x0 + dx, g1 + dy, z + dz), b)).collect();
    s.build(&cells);
    s.look_at(glam::DVec3::new(f64::from(x0) + 5.0, f64::from(g1) + 3.0, f64::from(z) + 0.5));
    s.frames(3);
    s.shot(&format!("{name}/0_standing"));
    s.server().place_block(x0, g1, z, t::BLOCK_AIR);
    s.server().fell(x0, g1, z);
    if !s.until(1.0, |s| !s.falls.is_empty()) {
        println!("[felling] {name}: no fall was heard");
        s.seconds(2.0);
        s.shot(&format!("{name}/9_not_felled"));
        return None;
    }
    let fall = s.falls.falls().next().expect("a fall").clone();
    println!("[felling] {name}: toward {:?}, {} laid, {} falling", fall.toward, fall.laid.len(), fall.falling.len());
    let mut at = 0.0;
    for (k, seconds) in [0.3f32, 0.6, 0.85, 1.05, 1.2, 1.4].into_iter().enumerate() {
        s.seconds(seconds - at);
        at = seconds;
        s.shot(&format!("{name}/{}_fall_{seconds:.2}s", k + 1));
    }
    s.until(5.0, |s| s.falls.is_empty());
    s.frames(3);
    s.shot(&format!("{name}/9_lying"));
    Some(fall)
}

#[test]
#[ignore = "pictures: PRIMITIVE_SCENARIO_SHOTS=<dir>"]
fn pictures_of_real_trees_felled() {
    let mut s = Scenario::new();
    s.server().console_command("/time noon");
    let (x0, z0) = FIELD;
    let species: [Species; 4] = [
        ("acacia", Zone::Tropics, Biome::Savanna, primitive_shared::worldgen::ACACIA_REACH, |b| {
            primitive_shared::wood::is_log(b) || t::is_branch(b)
        }),
        ("birch", Zone::Temperate, Biome::BirchForest, 4, |b| t::block_kind(b) == t::BLOCK_BIRCH_LOG),
        ("oak", Zone::Temperate, Biome::Forest, 4, |b| t::block_kind(b) == t::BLOCK_LOG),
        ("fir", Zone::Temperate, Biome::Taiga, 4, primitive_shared::wood::is_log),
    ];
    for (k, (name, zone, biome, reach, wood)) in species.into_iter().enumerate() {
        let tree = real_tree(zone, biome, reach, wood);
        let root = (x0 + 40 * k as i32, GROUND + 1, z0);
        fell_and_shoot(&mut s, &tree, root, name);
    }
}

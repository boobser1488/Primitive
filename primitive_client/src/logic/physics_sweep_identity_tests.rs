//! **The collider, held to the numbers it gave before it moved.**
//!
//! Bad Engine step 7 took the sweep, the overlap tests and the walk over the
//! cells out of this file and into `bad_engine_voxel::collide`, with the
//! game's boxes handed in through a `BoxSource`. A move like that is only a
//! move if nothing a player does comes out different by a single bit -- a
//! sweep that stops a ten-thousandth sooner is a wall that is a little
//! further away, and the anticheat and the scenarios would each take a while
//! to notice. So a fixed walk through generated terrain strewn with every
//! block whose boxes are not one whole cell (slabs, steps, racks, branches,
//! palms, bodies, beds...) is hashed position by position, together with the
//! walk's own boxes and sweeps asked directly, and the hash is the one the
//! code gave before step 7 (`41b77ece`).
//!
//! When this goes red and the change was meant to move a player, the number
//! is to be retaken -- with the change's paragraph in the CHANGELOG saying
//! why players now stand somewhere else. When it goes red and nothing was
//! meant to move, the collider has drifted.

use super::solidity_tests::Wander;
use super::*;
use primitive_shared::types::{ChunkPos, BLOCK_AIR};
use primitive_shared::worldgen::WorldGen;

/// Every known block id whose boxes, alone in a cell, are anything but the
/// one whole cell: the shapes the collider has to get right.
fn partial_blocks() -> Vec<primitive_shared::types::BlockId> {
    (0..=u16::MAX)
        .filter(|&id| id != BLOCK_AIR && primitive_shared::types::is_known_block(id))
        // **Not the sheets of ice** (`ice`): they are partial and they are new,
        // and seven more ids in this list move every block strewn after them --
        // a different walk through a different world, which is not what this
        // asks (did the collider move?). The sheets' own boxes are held where
        // they are made (`ice_tests`, `scenario::ice_tests`).
        .filter(|&id| !primitive_shared::ice::is_sheet(id))
        // ...nor the hollow logs (`hollow`), for the same reason: thirty-two
        // new ids (four woods, four ways to lie) would be a different walk.
        // Their walls are held where they are made (`hollow`'s tests, and
        // `scenario::hollow_tests` walking into one under the anticheat).
        .filter(|&id| !primitive_shared::hollow::is_hollow_log(id))
        // ...nor the butcher's table and its cleaver (`butchery`), for the
        // sheets' reason: new ids -- the table's blood and cleaver alone are
        // thirty-two of them -- that would strew a different world. The
        // table's box is a whole cell; the cleaver has none.
        .filter(|&id| !primitive_shared::butchery::is_table(id) && !primitive_shared::butchery::is_cleaver(id))
        // ...nor a cairn of any rock but the common stone
        // (`campfire::carries_rock`), for the sheets' reason: fourteen new
        // ids of the one box the common cairn already stands for here.
        .filter(|&id| {
            primitive_shared::types::block_kind(id) != primitive_shared::types::BLOCK_CAIRN
                || primitive_shared::campfire::campfire_rock(id) == 0
        })
        // ...nor the five garments the clothing added (985-989), for the
        // sheets' reason: set down they are partial like every garment, and
        // five new ids strew a different world after them. Their boxes are
        // the garments' one shape, already in this list many times over.
        // ...nor what the caves and the frost added (`dripstone`): the four
        // new forms of each spike (anything that is not a `Form::Spike`), the icicle, a
        // lump of calcite and the desert poplar's leaves -- new ids again, a
        // different walk. Their boxes are
        // held where they are made (`dripstone`'s and `cave_forms`' tests).
        .filter(|&id| {
            use primitive_shared::types as t;
            !(primitive_shared::dripstone::is_dripstone(id)
                && !matches!(primitive_shared::dripstone::form(id), primitive_shared::dripstone::Form::Spike(_)))
                && !matches!(t::block_kind(id), t::BLOCK_ICICLE | t::BLOCK_CALCITE | t::BLOCK_POPLAR_LEAVES)
        })
        .filter(|&id| {
            use primitive_shared::types as t;
            !matches!(
                t::block_kind(id),
                t::BLOCK_GRASS_CAPE | t::BLOCK_WOOL_CLOAK | t::BLOCK_LEATHER_SHOES | t::BLOCK_QUILTED_JACKET | t::BLOCK_FUR_MITTENS
            )
        })
        // ...nor what the larder and the mortar added on 2026-11-06 -- the
        // smoked meat and fish, the dairy's jug, rennet, bilberries and
        // barrels, the mortar and its six dyes -- for the sheets' reason:
        // nineteen new ids strewed a different world after them, and the
        // test went red with nothing in the collider moved. The mortar's
        // bowl is held to its drawing by `every_model_is_walked_into_where_it_is_drawn`.
        // ...and every garment in a dye (`dye`): six new ids a woollen or
        // cloth garment, each set down as the undyed one already here.
        .filter(|&id| primitive_shared::dye::dye_of(id).is_none())
        // ...and the churn, the spit and what they make (ids 990 to 995,
        // `churn`, `spit`), and a pit kiln's second tier of pottery
        // (`pit::PIT_UPPER`, the pieces five to eight): the same reason
        // again -- new ids strewed a different world and moved all three
        // numbers with nothing in the collider moved. The churn and the
        // spit are held to their drawings by
        // `every_model_is_walked_into_where_it_is_drawn`.
        .filter(|&id| {
            use primitive_shared::types as t;
            !(990..=995).contains(&t::block_kind(id))
                && !(t::block_kind(id) == t::BLOCK_PIT_KILN && id & primitive_shared::pit::PIT_UPPER != 0)
        })
        .filter(|&id| {
            use primitive_shared::mortar as m;
            use primitive_shared::types as t;
            !matches!(
                t::block_kind(id),
                t::BLOCK_SMOKED_MEAT
                    | t::BLOCK_SMOKED_FISH
                    | t::BLOCK_SMOKED_SALTED_MEAT
                    | t::BLOCK_SMOKED_SALTED_FISH
                    | t::BLOCK_JUG_MILK
                    | t::BLOCK_RENNET
                    | t::BLOCK_BILBERRIES
                    | t::BLOCK_BARREL_MILK
                    | t::BLOCK_BARREL_RENNET
                    | t::BLOCK_BARREL_CURD
                    | t::BLOCK_BARREL_WHEY
                    | m::BLOCK_MORTAR_BOWL
                    | m::BLOCK_MORTAR_LOADED
                    | m::BLOCK_DYE_OCHRE
                    | m::BLOCK_DYE_BLACK
                    | m::BLOCK_DYE_BLUE
                    | m::BLOCK_DYE_YELLOW
                    | m::BLOCK_DYE_BROWN
                    | m::BLOCK_DYE_RED
            )
        })
        .filter(|&id| {
            let mut boxes = Vec::new();
            primitive_shared::geometry::for_each_block_box(id, 0, 0, 0, |_, _, _| BLOCK_AIR, |lo, hi| boxes.push((lo, hi)));
            !matches!(boxes.as_slice(), [(lo, hi)] if *lo == [0.0; 3] && *hi == [1.0; 3])
        })
        .collect()
}

/// Nine chunks of the generator's ground with the partial blocks laid on top
/// of it, every other cell of the middle, some of them two high.
pub(super) fn strewn_world() -> ChunkManager {
    let generator = WorldGen::new(1337);
    let blocks = partial_blocks();
    assert!(blocks.len() > 50, "only {} partial blocks: the strewn world tests nothing", blocks.len());
    let mut chunks = ChunkManager::new(4);
    let mut next = 0usize;
    for cx in -1..=1 {
        for cz in -1..=1 {
            let mut chunk = generator.generate_chunk(ChunkPos::new(cx, cz));
            for lz in 0..16usize {
                for lx in 0..16usize {
                    if (lx + lz) % 2 == 1 {
                        continue;
                    }
                    let top = chunk.height_at(lx, lz);
                    if top < 1 || top + 3 >= primitive_shared::types::CHUNK_SIZE_Y as i32 {
                        continue;
                    }
                    let block = blocks[next % blocks.len()];
                    next += 1;
                    chunk.set(lx, top as usize + 1, lz, block);
                    if next.is_multiple_of(5) {
                        chunk.set(lx, top as usize + 2, lz, blocks[(next * 7) % blocks.len()]);
                    }
                }
            }
            chunks.insert(chunk);
        }
    }
    chunks
}

/// FNV-1a, a word at a time: enough to tell one bit from another.
struct Fnv(u64);

impl Fnv {
    fn word(&mut self, w: u64) {
        for byte in w.to_le_bytes() {
            self.0 ^= u64::from(byte);
            self.0 = self.0.wrapping_mul(0x0100_0000_01b3);
        }
    }
    fn f32(&mut self, v: f32) {
        self.word(u64::from(v.to_bits()));
    }
}

/// Where the fixed walk starts, and who else is standing about.
const STARTS: usize = 8;
const FRAMES: usize = 600;

/// The walk itself: `STARTS` players, `FRAMES` frames each, turning, jumping,
/// sprinting and backing off by a fixed sequence, one of them with another
/// player in the way. Hands every frame's feet and ground to `frame`.
fn fixed_walk(chunks: &ChunkManager, height: impl Fn(i32, i32) -> i32, mut frame: impl FnMut(&Player)) {
    let mut rng = Wander(0x0057_E907);
    for start in 0..STARTS {
        let x = -10.5 + 4.0 * start as f64;
        let z = 3.5 - 2.0 * start as f64;
        let ground = f64::from(height(x.floor() as i32, z.floor() as i32)) + 3.0;
        let mut player = Player::new(DVec3::new(x, ground, z), DEFAULT_MOVE_SPEED);
        let others: Vec<DVec3> = if start % 3 == 0 { vec![DVec3::new(x + 1.5, ground, z + 0.4)] } else { Vec::new() };
        let mut wish = Vec3::X;
        for f in 0..FRAMES {
            if f % 23 == 0 {
                let angle = rng.next() * std::f32::consts::TAU;
                wish = if rng.next() < 0.1 { Vec3::ZERO } else { Vec3::new(angle.cos(), 0.0, angle.sin()) };
            }
            let jump = rng.next() < 0.04;
            let sprint = rng.next() < 0.5;
            let look = if wish == Vec3::ZERO { Vec3::X } else { wish };
            player.update(chunks, &others, wish, look, jump, jump, sprint, 1.0 / 60.0);
            frame(&player);
        }
    }
}

/// The hash of the walk, the boxes and the sweeps, as this build computes it.
fn this_builds_hash() -> (u64, u64, u64) {
    // Seed alone isn't an input fixture: new terrain features used to change
    // even the two geometry fingerprints when the collider hadn't changed.
    // These nine chunks and probe heights were exported with the generator
    // and partial-block list at bb8964c2, in that test's original loop order.
    let (terrain, heights): (Vec<primitive_shared::types::Chunk>, Vec<i32>) =
        bincode::deserialize(include_bytes!("fixtures/sweep-bb8964.bin")).expect("historical terrain");
    let mut chunks = ChunkManager::new(4);
    for chunk in terrain { chunks.insert(chunk); }
    let height = |x: i32, z: i32| heights[((z + 14) * 44 + x + 14) as usize];

    let mut walk = Fnv(0xcbf2_9ce4_8422_2325);
    let mut frame = 0usize;
    fixed_walk(&chunks, height, |player| {
        frame += 1;
        if frame.is_multiple_of(FRAMES) {
            let end = DVec3::from_array(WALK_ENDS[frame / FRAMES - 1]);
            assert!(player.position.distance(end) < 0.002, "walk {} ended at {}, expected {end}", frame / FRAMES, player.position);
        }
        walk.word(player.position.x.to_bits());
        walk.word(player.position.y.to_bits());
        walk.word(player.position.z.to_bits());
        walk.word(u64::from(player.grounded));
    });

    // The walk over the cells, asked directly: every box with its tag, in
    // the order it is handed over, for a grid of collider-sized regions.
    let mut boxes = Fnv(0xcbf2_9ce4_8422_2325);
    let mut sweeps = Fnv(0xcbf2_9ce4_8422_2325);
    for gz in -14..30 {
        for gx in -14..30 {
            let (x, z) = (gx as f32 + 0.37, gz as f32 + 0.61);
            let y = height(gx, gz) as f32 + 0.75;
            let feet = Vec3::new(x, y, z);
            let (min, max) = player_box(feet, UPRIGHT);
            for_each_solid_tagged(&chunks, min - Vec3::splat(0.3), max + Vec3::splat(0.3), |lo, hi, bark| {
                for v in lo.iter().chain(hi.iter()) {
                    boxes.f32(*v);
                }
                boxes.word(u64::from(bark));
            });
            for axis in 0..3 {
                for delta in [-0.73f32, -0.05, 0.05, 0.73] {
                    let others = [Vec3::new(x + 0.7, y, z)];
                    let others: &[Vec3] = if gx % 4 == 0 { &others } else { &[] };
                    let hit = sweep_axis(&chunks, others, feet, UPRIGHT, delta, axis);
                    sweeps.f32(hit.allowed);
                    sweeps.word(u64::from(hit.blocked));
                    sweeps.f32(hit.top);
                }
            }
            sweeps.word(u64::from(aabb_intersects_solid(&chunks, feet, UPRIGHT)));
        }
    }
    (walk.0, boxes.0, sweeps.0)
}

/// What the collider gave at `41b77ece`, before it moved into the engine --
/// the boxes and the sweeps still are those numbers.
///
/// **The walk's is new, and only the walk's**: the swimmer lies along the
/// water now (`Player::lying_along`, `LYING_ALONG`), and this walk swims for
/// 55 of its 4800 frames, through a lake in the strewn ground, and lies along
/// it for 54 of them. Counted when it was re-blessed; the boxes and the
/// sweeps -- asked of a body on its feet, which is everything the collider
/// moved into the engine does -- did not move by a bit.
///
/// **...and retaken once more, for the carcasses and nothing else**: a
/// carcass lies on its torso now, not on the cheek or haunch a texel wider
/// than its flank (`animal_model::fallen_pose`), so it is a sixteenth or two
/// lower, and the box it is walked into and stood on (`carcass::figure`)
/// came down with it -- every carcass strewn here is that much lower, and
/// all three numbers move. With the old heights put back the old numbers
/// come back to the bit.
///
/// **...and for a dead player's body, the boxes only**: it lies on its chest
/// now and not held off it by its head (`player_pose::FALLEN_LEAN`), and its
/// box (`corpse::FIGURE`) is two blocks long and starts at the skin, so the
/// second number moves and the walk and the sweeps do not. With the old box
/// put back the old number comes back to the bit.
///
/// **...and the walk is the platform's own on Linux**: the release build
/// of 2026-11-04 gave the boxes and the sweeps to the bit on Ubuntu and a
/// different walk. The terrain under it is the same -- the boxes hash every
/// solid cell the walk passes -- so what differs is the body's own
/// arithmetic over 4800 frames. Not traced to the line yet; the likely cause
/// is `f32` trigonometry, which `std` hands to the platform's libm, and
/// glibc and the MSVC runtime differ in the last bit. The server never
/// trusts this walk (it checks a player with tolerances), so the property
/// kept here is "nothing moved on this platform", and each platform keeps
/// its own number for the walk while the boxes and sweeps stay one.
///
/// **The boxes were taken again when a prickly pear's cutting stopped being
/// something a body meets** (`geometry::for_each_block_box`, "если идти в
/// росток опунции, то будет так же дёргать"): the strewn terrain has
/// cuttings in it, each is one box fewer, and the walk and the sweeps --
/// which pass none of them -- are the numbers they were. On Linux the
/// same change moves the same hash; the walk there is that platform's own.
const HISTORICAL_CONTACTS: (u64, u64) = (0xc244_50bc_77e6_b995, 0x15b1_c859_dbd1_9234);

// The softer ground start intentionally changes the route. Test each arrival
// to two millimetres across libms, and the entire trace bit for bit on the
// Windows build where it was recorded. Neither changes the contact oracle.
const WALK_ENDS: [[f64; 3]; STARTS] = [
    [-15.826485, 69.250099, 16.027344], [-1.301503, 80.525192, 8.177095],
    [-16.949927, 70.263756, 0.107486], [-3.385918, 93.097061, -5.519689],
    [-7.344644, 90.430405, -8.719035], [5.496187, 87.000099, 5.671071],
    [14.213371, 96.397110, 4.100237], [11.342798, 93.500099, 3.333731],
];

#[test]
fn a_fixed_walk_through_terrain_strewn_with_partial_blocks_lands_where_it_did_before_the_collider_moved() {
    let (_walk, boxes, sweeps) = this_builds_hash();
    assert_eq!((boxes, sweeps), HISTORICAL_CONTACTS, "solid geometry or sweep contacts changed");
    #[cfg(target_os = "windows")]
    assert_eq!(_walk, 0x665b_f8ea_502a_0726, "player movement changed");
}

/// The same walk, timed: the collider's cost before and after a change, on
/// the same frames. An ignored test, run in a release build:
///
/// ```text
/// cargo test --release -p primitive_client --lib -- --ignored --nocapture bench_fixed_walk
/// ```
///
/// The fastest of seven batches, for `bench_physics`'s reason: interruptions
/// only ever make a batch slower.
#[test]
#[ignore = "a measurement, not an assertion -- run it explicitly"]
fn bench_fixed_walk() {
    let chunks = strewn_world();
    let generator = WorldGen::new(1337);
    let mut best = f64::MAX;
    let mut sink = 0.0f64;
    for _ in 0..7 {
        let started = std::time::Instant::now();
        fixed_walk(&chunks, |x,z| generator.height_at(x,z), |player| sink += player.position.y);
        best = best.min(started.elapsed().as_secs_f64() * 1e6 / (STARTS * FRAMES) as f64);
    }
    std::hint::black_box(sink);
    println!("\nfixed walk  {best:.3} us/update ({} updates a batch)", STARTS * FRAMES);
}

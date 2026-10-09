use super::*;
use std::collections::HashMap;

/// A floor at y = 10 (its top), and whatever else a test puts in.
struct Field {
    blocks: HashMap<(i32, i32, i32), BlockId>,
}

impl Field {
    fn floor() -> Self {
        let mut blocks = HashMap::new();
        for x in -40..80 {
            for z in -20..20 {
                blocks.insert((x, 9, z), types::BLOCK_DRY_TURF);
            }
        }
        Field { blocks }
    }
}

impl Ground for Field {
    fn top(&self, centre: (f64, f64, f64), half: f32) -> Option<f64> {
        let e = f64::from(half) - 1e-3;
        let mut best: Option<f64> = None;
        for x in (centre.0 - e).floor() as i32..=(centre.0 + e).floor() as i32 {
            for y in (centre.1 - e).floor() as i32..=(centre.1 + e).floor() as i32 {
                for z in (centre.2 - e).floor() as i32..=(centre.2 + e).floor() as i32 {
                    // The block's own boxes, exactly as `items::overlap_top_sized`
                    // asks them -- leaves skipped, every box the world-aware
                    // gatherer gives -- so a plant that has a box here has one
                    // in the game, and a lip is three quarters of a cell.
                    let block = self.block((x, y, z));
                    if types::is_leafy(block) {
                        continue;
                    }
                    let near = |dx: i32, dy: i32, dz: i32| self.block((x + dx, y + dy, z + dz));
                    primitive_shared::geometry::for_each_block_box_f64(block, x, y, z, near, |min, max| {
                        if centre.0 - e < max[0] && centre.0 + e > min[0] && centre.2 - e < max[2] && centre.2 + e > min[2] && centre.1 - e < max[1] {
                            best = Some(best.map_or(max[1], |b: f64| b.max(max[1])));
                        }
                    });
                }
            }
        }
        best
    }
    fn block(&self, cell: (i32, i32, i32)) -> BlockId {
        self.blocks.get(&cell).copied().unwrap_or(types::BLOCK_AIR)
    }
}

fn ball() -> Rolling {
    Rolling { position: (0.5, 10.0 + f64::from(RADIUS), 0.5), velocity: (0.0, 0.0, 0.0), on_ground: true, travelled: 0.0, snagged: false }
}

fn run(field: &Field, wind: (f32, f32), seconds: f32) -> Rolling {
    let mut b = ball();
    for _ in 0..(seconds * 20.0) as usize {
        roll(&mut b, wind, 0.05, field);
    }
    b
}

#[test]
fn a_tumbleweed_rolls_the_way_the_wind_blows() {
    let field = Field::floor();
    for wind in [(0.9, 0.0), (0.0, -0.7), (-0.6, 0.6)] {
        let b = run(&field, wind, 3.0);
        let (dx, dz) = (b.position.0 - 0.5, b.position.2 - 0.5);
        let along = dx * f64::from(wind.0) + dz * f64::from(wind.1);
        assert!(along > 3.0, "in a wind of {wind:?} it went {dx:.2}, {dz:.2}");
        assert!(b.position.1 >= 10.0 + f64::from(RADIUS) - 1e-6, "it sank into the ground: {:?}", b.position);
    }
}

#[test]
fn a_still_day_leaves_it_where_it_lies() {
    let b = run(&Field::floor(), (0.1, 0.0), 5.0);
    assert!((b.position.0 - 0.5).abs() < 0.01, "a breeze under the line rolled it to {:?}", b.position);
}

#[test]
fn a_tumbleweed_does_not_roll_through_a_wall() {
    let mut field = Field::floor();
    for y in 10..13 {
        for z in -20..20 {
            field.blocks.insert((8, y, z), types::BLOCK_COBBLESTONE);
        }
    }
    let b = run(&field, (1.0, 0.0), 10.0);
    assert!(b.position.0 + f64::from(RADIUS) <= 8.0 + 1e-6, "it went through the wall to {:?}", b.position);
    assert!(b.position.0 > 6.5, "it never reached the wall: {:?}", b.position);
}

#[test]
fn a_tumbleweed_hops_a_step_it_meets() {
    let mut field = Field::floor();
    for x in 8..80 {
        for z in -20..20 {
            field.blocks.insert((x, 10, z), types::BLOCK_DRY_TURF);
        }
    }
    let b = run(&field, (1.0, 0.0), 8.0);
    assert!(b.position.0 > 12.0, "it stopped at a step of one block: {:?}", b.position);
    assert!(b.position.1 > 11.0, "it went on at the lower level: {:?}", b.position);
}

/// **"Перекати-поле игнорирует плавные переходы: перелетает или
/// застревает."** A gentle slope as the generator lays it: a quarter, a
/// half and three quarters of turf (`dig::lowered`), then the next level,
/// and on along it. The ball rolls up the ramp the way a player walks it --
/// never more than a skip off the turf under it, and all the way to the top.
#[test]
fn a_tumbleweed_rolls_up_a_ramp_of_lips_and_neither_flies_nor_sticks() {
    let mut field = Field::floor();
    for z in -20..20 {
        for (i, quarters) in [1u8, 2, 3].into_iter().enumerate() {
            field.blocks.insert((6 + i as i32, 10, z), primitive_shared::dig::lowered(types::BLOCK_DRY_TURF, quarters));
        }
        for x in 9..80 {
            field.blocks.insert((x, 10, z), types::BLOCK_DRY_TURF);
        }
    }
    let mut b = ball();
    let mut highest_over = 0.0f64;
    for _ in 0..(8.0 * 20.0) as usize {
        roll(&mut b, (1.0, 0.0), 0.05, &field);
        // The ground under the ball's middle: the lip's top, or the floor.
        let x = b.position.0.floor() as i32;
        let under = match x {
            6 => 10.25,
            7 => 10.5,
            8 => 10.75,
            9.. => 11.0,
            _ => 10.0,
        };
        highest_over = highest_over.max(b.position.1 - f64::from(RADIUS) - under);
    }
    assert!(b.position.0 > 14.0, "it stuck on the ramp: {:?}", b.position);
    assert!(b.position.1 >= 11.0 + f64::from(RADIUS) - 1e-3, "it is not on the upper level: {:?}", b.position);
    // A skip is a fifth of a block (`SKIP`); the hop over a whole step
    // is more than a block, and that is what a lip must not be.
    assert!(highest_over < 0.45, "it flew {highest_over:.2} over a ramp of quarter steps");
}

/// A ball let go in a full gale at x 0.5 over a band of `plant` from x 6 to
/// 11: how high it rose over the turf, how many ticks its middle spent in
/// the band, where it ended and whether it was held.
fn through_a_band_of(plant: BlockId) -> (f64, usize, Rolling) {
    let mut field = Field::floor();
    if plant != types::BLOCK_AIR {
        for x in 6..11 {
            for z in -20..20 {
                field.blocks.insert((x, 10, z), plant);
            }
        }
    }
    let mut b = ball();
    let (mut highest, mut inside) = (0.0f64, 0usize);
    for _ in 0..200 {
        roll(&mut b, (1.0, 0.0), 0.05, &field);
        highest = highest.max(b.position.1 - f64::from(RADIUS) - 10.0);
        if (6.0..11.0).contains(&b.position.0) {
            inside += 1;
        }
    }
    (highest, inside, b)
}

/// **Through grass, slowed and bobbing; never over it, never stuck in it**
/// -- "перекати-поле игнорирует траву, перелетает через них или застревает".
/// Every plant there is that does not snag a ball: tall grass, ferns, crops,
/// flowers. Each band is crossed (not a wall), takes the ball longer than
/// the same five blocks of bare turf (not ignored), and is crossed no
/// higher than a skip (not hopped as a block).
#[test]
fn a_tumbleweed_rolls_through_grass_and_crops_slowed_and_never_over_them_or_stuck() {
    let (_, open, _) = through_a_band_of(types::BLOCK_AIR);
    let mut checked = 0;
    for id in 1..=types::KIND_MASK {
        if !primitive_shared::blocks::is_defined(id) || !brush(id) {
            continue;
        }
        checked += 1;
        let name = types::block_name(id);
        let (highest, inside, b) = through_a_band_of(id);
        assert!(!b.snagged && b.position.0 > 20.0, "it was stopped by {name}: {:?}", b.position);
        assert!(inside as f32 > open as f32 * 1.5, "{name} did not slow it: {inside} ticks in the band against {open} on bare turf");
        assert!(highest < 0.45, "it went {highest:.2} over {name}, which is a hop and not a skip");
    }
    assert!(checked > 30, "only {checked} plants were rolled through");
}

#[test]
fn a_wattle_fence_catches_a_tumbleweed_instead_of_being_hopped() {
    let mut field = Field::floor();
    for z in -20..20 {
        field.blocks.insert((8, 10, z), types::BLOCK_WATTLE);
    }
    let b = run(&field, (1.0, 0.0), 10.0);
    assert!(b.snagged, "it was not caught at the wattle: {:?}", b.position);
    assert!(b.position.0 < 8.0, "it went over the wattle to {:?}", b.position);
}

#[test]
fn a_thorn_bush_catches_a_tumbleweed_and_holds_it() {
    let mut field = Field::floor();
    field.blocks.insert((6, 10, 0), types::BLOCK_ROSEHIP_BUSH);
    let b = run(&field, (1.0, 0.0), 10.0);
    assert!(b.snagged, "it rolled past the dog rose: {:?}", b.position);
    assert!(b.position.0 < 7.0, "it went through the bush to {:?}", b.position);
}

#[test]
fn balls_break_loose_upwind_in_dry_country_and_nowhere_else() {
    use primitive_shared::worldgen::Biome;
    let mut rng = crate::logic::rng::Rng::seeded(7);
    let feet = (0.0, 20.0, 0.0);
    let dry = |_: i32, _: i32| Some((19, types::BLOCK_DRY_TURF));
    let mut found = 0;
    for _ in 0..2000 {
        if let Some(at) = loose_ball(feet, (0.9, 0.0), 0, 1.0, &mut rng, dry, |_, _| Biome::Steppe) {
            assert!(at.0 < -15.0, "a ball broke loose downwind of the player, at {at:?}");
            found += 1;
        }
        assert!(loose_ball(feet, (0.9, 0.0), 0, 1.0, &mut rng, dry, |_, _| Biome::Forest).is_none());
        assert!(loose_ball(feet, (0.9, 0.0), MOST_NEAR, 1.0, &mut rng, dry, |_, _| Biome::Steppe).is_none());
        assert!(loose_ball(feet, (0.1, 0.0), 0, 1.0, &mut rng, dry, |_, _| Biome::Steppe).is_none());
    }
    assert!(found > 20, "only {found} balls in two thousand seconds of a steppe gale");
}

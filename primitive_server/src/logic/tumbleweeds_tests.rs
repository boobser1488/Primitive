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
                    let block = self.block((x, y, z));
                    if types::is_collidable(block) {
                        best = Some(best.map_or(f64::from(y + 1), |b: f64| b.max(f64::from(y + 1))));
                    }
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

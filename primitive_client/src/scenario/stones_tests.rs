//! **The stones at the foot of an outcrop beside a meadow**, in the owner's
//! own world: "почему-то в камнях есть коллизия травы", said looking down at
//! his feet on the limestone scree under a limestone face.
//!
//! What a body meets there is asked of the real generated ground rather
//! than of a field laid by the script, because the question was whether the
//! generator put something that grows into or onto the rock -- a tuft rooted
//! in a stone's cell, a stone keeping a plant's box, a drag of the meadow on
//! the scree. It did not, and this holds it so: every stone is its whole
//! cell to the collider and to the stride, and what lies on one is a pebble
//! or a flint and nothing that grows. The pebbles are the one thing there a
//! foot goes through, as it goes through grass -- on purpose (`types::is_flat`),
//! and whether a stone a texel or two high should lift a foot is a question
//! of design put to the owner, not answered here (CHANGELOG, «Следующая
//! версия»).

use super::*;
use primitive_shared::types as t;

/// The owner's world, as its `world.toml` names it: the seed, the Earth and
/// the place he landed.
///
/// **In the edition it was made in.** A world with no folder is made now,
/// in the newest edition (`world::planet_gen`), and the newest moves the
/// coast and lays ice and fire on the country -- the outcrop was not where
/// the owner stood, and this found 0 stones. His world was laid before
/// there were editions, so its origin file says nothing of one and it is
/// drawn in the first: a folder is given here with exactly that file, laid
/// the way his was (`WorldGen::laid_new_in`).
fn owners_world() -> Scenario {
    use primitive_shared::worldgen::{Edition, PlanetSize, Preset, Scale, WorldGen, Zone};
    let (seed, landing) = (3_140_039_379, (45.53168487548828, 72.18487548828125));
    let origin = WorldGen::laid_new_in(Edition::Waves, seed, Preset::Normal, Zone::Temperate, Scale::Planet, PlanetSize::Earth, Some(landing))
        .origin();
    let dir = std::env::temp_dir().join(format!("primitive-owners-outcrop-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch world folder");
    let (x, z) = origin.planet_origin;
    let (latitude, longitude) = origin.landed.expect("a landed world");
    std::fs::write(
        dir.join("origin.txt"),
        format!("{x} {z} {}
{latitude:?} {longitude:?}
", origin.origin_degrees),
    )
    .expect("the origin written");
    let mut s = Scenario::with(primitive_server::settings::ServerSettings {
        world_seed: seed,
        world_preset: Preset::Normal,
        world_zone: Zone::Temperate,
        world_scale: Scale::Planet,
        world_planet: PlanetSize::Earth,
        world_landing: Some(landing),
        world_dir: dir.to_string_lossy().into_owned(),
        ..scenario_settings()
    });
    s.seconds(1.0);
    s
}

#[test]
fn every_stone_at_the_foot_of_the_owners_outcrop_is_a_whole_stone_with_nothing_growing_in_or_on_it() {
    let mut s = owners_world();
    // On the scree between the limestone face and the meadow, where the
    // owner stood.
    s.stand_at((-25.5, 125.0, -25.5));
    s.seconds(3.0);
    let (mut stones, mut pebbles) = (0usize, 0usize);
    for x in -40..-10 {
        for z in -40..-10 {
            for y in 90..118 {
                let (Some(b), Some(above)) = (s.block((x, y, z)), s.block((x, y + 1, z))) else { continue };
                if primitive_shared::ground::rock_of(b).is_none() || t::is_flat(b) || t::is_collidable(above) {
                    continue;
                }
                stones += 1;
                let mut boxes = Vec::new();
                let near = |dx: i32, dy: i32, dz: i32| s.block((x + dx, y + dy, z + dz)).unwrap_or(t::BLOCK_AIR);
                primitive_shared::geometry::for_each_block_box(b, x, y, z, near, |lo, hi| boxes.push((lo, hi)));
                let whole = ([x as f32, y as f32, z as f32], [x as f32 + 1.0, y as f32 + 1.0, z as f32 + 1.0]);
                assert_eq!(boxes, vec![whole], "the {} at {:?} is not its whole cell to a body", t::block_name(b), (x, y, z));
                assert!(s.physics_solid((x, y, z)), "the {} at {:?} is walked through", t::block_name(b), (x, y, z));
                assert_eq!(t::surface_drag(b), 1.0, "the {} at {:?} drags a stride", t::block_name(b), (x, y, z));
                let lying = above == t::BLOCK_AIR || t::is_flat(above);
                assert!(
                    lying && !t::is_cross(above),
                    "{} stands on the {} at {:?}",
                    t::block_name(above),
                    t::block_name(b),
                    (x, y, z)
                );
                pebbles += usize::from(t::is_flat(above));
            }
        }
    }
    println!("[stones] {stones} open stones at the outcrop's foot, {pebbles} with a pebble or a flint on them");
    assert!(stones > 20, "only {stones} open stones round the owner's outcrop: the world was not the one he played");
}

/// A strip of meadow in the test field, open sky over it, and `extra` laid
/// after it: turf at `GROUND`, air over it.
fn meadow(s: &mut Scenario, extra: &[((i32, i32, i32), t::BlockId)]) {
    let (x0, z) = FIELD;
    let mut cells = Vec::new();
    for dx in -1..=6 {
        for dz in -2..=3 {
            cells.push(((x0 + dx, GROUND, z + dz), t::BLOCK_GRASS));
            cells.push(((x0 + dx, GROUND + 1, z + dz), t::BLOCK_AIR));
            cells.push(((x0 + dx, GROUND + 2, z + dz), t::BLOCK_AIR));
        }
    }
    s.server().console_command("/time noon");
    s.stand_at(feet_on(x0, z));
    s.build(&cells);
    s.build(extra);
    s.frames(2);
}

/// Holds the button at what the crosshair is on for a few frames: long
/// enough for the outline, short of the swing landing.
fn swing_a_little(s: &mut Scenario) {
    s.input.breaking = true;
    s.frames(4);
}

/// «Под определённым углом нашёл в камне вторую коллизию, гораздо выше
/// камня» -- and, before it, «в камнях есть коллизия травы». A pebble lies on
/// the turf of a meadow, and the meadow draws no blades in a cell something
/// lies in (`engine::meadow`). A ray at the pebble that passes its few texels
/// lands on the turf beside it in its own column, and the swing at that turf
/// was a mow: outlined and cracked as the tuft it would cut, two thirds of a
/// block over the stone, and mowing grass that was not there. The turf under
/// a stone is the sod's to give (`dig::next_bite_under`).
///
/// Found in the owner's world under his own feet: his save stands him at
/// (-37.1, 98, -28.2), over a chalk pebble on unmown turf at (-37, 97, -28);
/// within twelve blocks of it lie four more chalk pebbles and a limestone
/// one on turf, and round his landing fifty-six pebbles and five flints.
#[test]
fn the_turf_under_a_pebble_is_outlined_as_the_turf_and_not_as_grass_standing_through_the_pebble() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    let turf = (x0 + 3, GROUND, z);
    let pebble = (x0 + 3, GROUND + 1, z);
    meadow(&mut s, &[(pebble, t::BLOCK_PEBBLE)]);
    // The turf's top in the pebble's column, outside the pebble: the near
    // edge, where a look past the stone lands.
    s.look_at(DVec3::new(f64::from(turf.0) + 0.06, f64::from(GROUND) + 1.0, f64::from(turf.2) + 0.5));
    assert_eq!(s.aimed(), Some((turf, t::BLOCK_GRASS)), "the look did not land on the turf beside the pebble");
    swing_a_little(&mut s);
    let (_, top) = s.mining.outline_box().expect("nothing was outlined under the crosshair");
    assert!(
        top[1] <= GROUND as f32 + 1.0 + 1e-3,
        "the turf under the pebble was outlined {:.2} over its top, round grass nobody can see",
        top[1] - (GROUND as f32 + 1.0)
    );
    // ...and the swing lifts the sod, not a mow of nothing.
    assert!(s.until(6.0, |s| s.block(turf) != Some(t::BLOCK_GRASS)), "the swing at the turf under the pebble did nothing");
    s.input.breaking = false;
    let after = s.block(turf).unwrap();
    assert!(!primitive_shared::garden::is_mown(after), "the turf under the pebble was mown of grass that was not drawn");
    assert!(s.corrections.is_empty(), "corrected: {:?}", s.corrections);
}

/// The other half of the same mistake: the swing at the *side* of a meadow's
/// edge digs the earth's face (`dig::next_bite`), and it was outlined and
/// cracked as the grass on the top, and the hold stopped after it as after a
/// mow, with the face it had started on a quarter in.
#[test]
fn a_swing_at_the_side_of_a_meadows_edge_is_outlined_on_the_face_it_digs_and_the_hold_goes_on_digging() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    // Near enough that the face is still in reach a quarter further in.
    let edge = (x0 + 2, GROUND + 1, z + 1);
    meadow(&mut s, &[(edge, t::BLOCK_GRASS)]);
    s.look_at_face(edge, (-1, 0, 0));
    assert_eq!(s.aimed(), Some((edge, t::BLOCK_GRASS)), "the look did not land on the meadow's edge");
    swing_a_little(&mut s);
    let (_, top) = s.mining.outline_box().expect("nothing was outlined under the crosshair");
    assert!(
        top[1] <= edge.1 as f32 + 1.0 + 1e-3,
        "the side of the turf was outlined {:.2} over its top, as the grass a swing there does not cut",
        top[1] - (edge.1 as f32 + 1.0)
    );
    let deep = s.until(10.0, |s| s.block(edge).and_then(primitive_shared::dig::bite).is_some_and(|(_, gone)| gone >= 2));
    s.input.breaking = false;
    assert!(deep, "one hold at the side of the turf stopped after its first quarter: {:?}", s.block(edge).map(t::block_name));
    assert!(s.corrections.is_empty(), "corrected: {:?}", s.corrections);
}

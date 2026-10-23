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
fn owners_world() -> Scenario {
    let mut s = Scenario::with(primitive_server::settings::ServerSettings {
        world_seed: 3_140_039_379,
        world_preset: primitive_shared::worldgen::Preset::Normal,
        world_zone: primitive_shared::worldgen::Zone::Temperate,
        world_scale: primitive_shared::worldgen::Scale::Planet,
        world_planet: primitive_shared::worldgen::PlanetSize::Earth,
        world_landing: Some((45.53168487548828, 72.18487548828125)),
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

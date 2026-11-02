//! **A kiln and a bloomery, played**: set down from the pack, loaded, struck
//! alight with flint, and looked at -- under the anticheat, through the
//! client's own chunk mesh.
//!
//! The pictures, through the real renderer:
//!
//! ```text
//! PRIMITIVE_SCENARIO_SHOTS=<absolute dir> cargo test -p primitive_client --lib scenario::furnace_tests -- --nocapture
//! ```

use super::tests::load_hearth;
use super::*;
use primitive_shared::hearth::FUEL_SLOT;
use primitive_shared::types as t;
use primitive_shared::types::{BlockId, ChunkPos};

fn no_corrections(s: &Scenario) {
    assert!(s.corrections.is_empty(), "the server corrected the player: {:?}", s.corrections);
}

/// What the client's mesh draws inside `cell`: every corner wholly within it,
/// in world blocks, with the fire it is lit by.
fn drawn_in(s: &Scenario, cell: (i32, i32, i32)) -> Vec<([f32; 3], u32)> {
    let pos = ChunkPos::from_world(cell.0, cell.2);
    let mesh = s.mesh(pos);
    let origin = [pos.x as f32 * 16.0, 0.0, pos.z as f32 * 16.0];
    let inside = |p: [f32; 3]| {
        let at = [cell.0 as f32, cell.1 as f32, cell.2 as f32];
        (0..3).all(|a| p[a] >= at[a] - 0.01 && p[a] <= at[a] + 1.01)
    };
    let mut corners: Vec<u32> = mesh.indices[..mesh.sprite_end as usize].to_vec();
    corners.sort_unstable();
    corners.dedup();
    corners
        .into_iter()
        .map(|i| mesh.vertices[i as usize])
        .map(|v| ([v.position[0] + origin[0], v.position[1], v.position[2] + origin[2]], (v.light() >> 4) & 0x0F))
        .filter(|(p, _)| inside(*p))
        .collect()
}

/// Sets `block` down on the turf at `cell` from where the player stands.
fn set_down(s: &mut Scenario, block: BlockId, cell: (i32, i32, i32)) {
    s.select(block);
    s.look_at_face((cell.0, cell.1 - 1, cell.2), (0, 1, 0));
    s.use_aimed();
    assert!(
        s.until(3.0, |s| s.block(cell).map(t::block_kind) == Some(t::block_kind(block))),
        "the {} was not set down: {:?}",
        t::block_name(block),
        s.heard.iter().rev().take(4).collect::<Vec<_>>()
    );
}

/// Opens the furnace at `cell`, puts coal on its fire, and strikes it alight.
fn light(s: &mut Scenario, cell: (i32, i32, i32), lit: BlockId) {
    // Coal and a flint for this fire alone: a drag puts the whole stack on a
    // fire, and a strike may spend the flint, so what the first furnace took
    // is not there for the second.
    s.give(t::BLOCK_COAL, 4);
    s.give(t::BLOCK_FLINT, 1);
    s.seconds(0.3);
    s.select(t::BLOCK_PEBBLE);
    s.look_at_face(cell, (-1, 0, 0));
    s.use_aimed();
    assert!(s.until(3.0, |s| s.chest_screen.is_open()), "the {} never opened", t::block_name(lit));
    load_hearth(s, t::BLOCK_COAL, FUEL_SLOT);
    s.close_screens();
    s.select(t::BLOCK_FLINT);
    s.look_at_face(cell, (-1, 0, 0));
    s.use_aimed();
    assert!(
        s.until(3.0, |s| s.block(cell).map(t::block_kind) == Some(lit)),
        "flint struck on a loaded {} did not light it: {:?}",
        t::block_name(lit),
        s.heard.iter().rev().take(4).collect::<Vec<_>>()
    );
}

/// **What the player sees of each, cold and alight.** A model and not the
/// cube the row describes: far more corners than a cube's, filling its cell
/// and no more, the stoke hole or the tap toward the player who set it down
/// , and once alight, fire in the openings lit by
/// itself and nothing of it while cold. The ray still stops at the cell, so
/// the player aims at, opens and lights each exactly where it is drawn.
#[test]
fn a_kiln_and_a_bloomery_set_down_and_struck_alight_are_drawn_as_furnaces() {
    let mut s = Scenario::new();
    let (x0, z) = FIELD;
    let g = GROUND;
    s.stand_at(feet_on(x0, z));
    s.give(t::BLOCK_KILN, 1);
    s.give(t::BLOCK_BLOOMERY, 1);
    s.give(t::BLOCK_PEBBLE, 1);
    s.seconds(0.3);

    let kiln = (x0 + 2, g + 1, z);
    let bloomery = (x0 + 2, g + 1, z + 2);
    for (block, lit, cell) in [(t::BLOCK_KILN, t::BLOCK_KILN_LIT, kiln), (t::BLOCK_BLOOMERY, t::BLOCK_BLOOMERY_LIT, bloomery)] {
        set_down(&mut s, block, cell);
        s.seconds(0.3);
        let name = t::block_name(block);
        let cold = drawn_in(&s, cell);
        assert!(cold.len() > 100, "the {name} is drawn with {} corners: a cube, not a furnace", cold.len());
        assert!(cold.iter().all(|&(_, fire)| fire < u32::from(t::MAX_LIGHT)), "a cold {name} glows");
        let (lo, hi) = cold.iter().fold(([f32::MAX; 3], [f32::MIN; 3]), |(lo, hi), (p, _)| {
            (std::array::from_fn(|a| lo[a].min(p[a])), std::array::from_fn(|a| hi[a].max(p[a])))
        });
        for axis in 0..3 {
            let at = [cell.0, cell.1, cell.2][axis] as f32;
            assert!(
                (lo[axis] - at).abs() < 0.01 && (hi[axis] - at - 1.0).abs() < 0.01,
                "the {name} is drawn {lo:?}..{hi:?}, not its cell {cell:?}"
            );
        }
        s.look_at_face(cell, (-1, 0, 0));
        assert!(s.until(1.0, |s| s.aimed().map(|(c, _)| c) == Some(cell)), "the {name} cannot be aimed at where it is drawn");

        light(&mut s, cell, lit);
        s.seconds(0.3);
        let alight = drawn_in(&s, cell);
        let fire: Vec<[f32; 3]> = alight.iter().filter(|&&(_, f)| f == u32::from(t::MAX_LIGHT)).map(|&(p, _)| p).collect();
        assert!(!fire.is_empty(), "the lit {name} shows no fire");
        assert!(fire.len() * 4 < alight.len(), "the lit {name} glows all over: {} of {}", fire.len(), alight.len());
        // The fire in the mouth is on the side the block faces, and that is
        // the side the player set it down from.
        let facing = t::block_facing(s.block(cell).expect("the furnace is there"));
        let front = match facing {
            t::Facing::North => [0.0, -1.0],
            t::Facing::South => [0.0, 1.0],
            t::Facing::East => [1.0, 0.0],
            t::Facing::West => [-1.0, 0.0],
        };
        let n = fire.len() as f32;
        let mean = [fire.iter().map(|p| p[0]).sum::<f32>() / n, fire.iter().map(|p| p[2]).sum::<f32>() / n];
        let from_middle = [mean[0] - cell.0 as f32 - 0.5, mean[1] - cell.2 as f32 - 0.5];
        assert!(
            from_middle[0] * front[0] + from_middle[1] * front[1] > 0.05,
            "the lit {name} faces {facing:?} and its fire is at {from_middle:?} from its middle"
        );
        let feet = s.feet();
        let toward_player = [feet.x as f32 - cell.0 as f32 - 0.5, feet.z as f32 - cell.2 as f32 - 0.5];
        assert!(
            toward_player[0] * front[0] + toward_player[1] * front[1] > 0.0,
            "the {name} faces {facing:?}, away from the player who set it down"
        );
        s.shot(&format!("furnace_{name}_lit"));
    }
    no_corrections(&s);
}

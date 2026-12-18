use super::*;
use primitive_shared::types::{BLOCK_LEAVES, BLOCK_STONE, BLOCK_WATER};

/// The first block with a light of its own, found rather than named, so a
/// renumbered hearth does not break a test about grids.
fn a_fire() -> BlockId {
    (0..=u16::MAX as u32)
        .map(|id| id as BlockId)
        .find(|&id| primitive_shared::blocks::is_defined(id) && light_emission(id) > 0 && !is_wildfire_flame(id))
        .expect("some block gives out light")
}

/// A volume at the world's corner made from `block_at`.
fn volume_of(block_at: impl Fn(i32, i32, i32) -> BlockId) -> Volume {
    crate::engine::lamp_shadow::gather([0, 0, 0], |x, z, y0, out| {
        for (dy, slot) in out.iter_mut().enumerate() {
            *slot = block_at(x, y0 + dy as i32, z);
        }
    })
}

/// A stone floor to y = 10, a fire standing on it at (20, 11, 20), and a
/// pillar three high two cells east of it.
fn camp() -> Volume {
    let fire = a_fire();
    volume_of(move |x, y, z| match (x, y, z) {
        _ if y <= 10 => BLOCK_STONE,
        (20, 11, 20) => fire,
        (22, 11..=13, 20) => BLOCK_STONE,
        _ => BLOCK_AIR,
    })
}

const FIRE: Vec3 = Vec3::new(20.5, 11.5, 20.5);

#[test]
fn a_pillar_between_a_fire_and_the_floor_shadows_the_floor_behind_it_and_not_in_front() {
    let camp = camp();
    // The floor's top faces, looked up from just above them, as
    // `vs_main_shadowed` lifts them.
    let floor = |x: f32, z: f32| Vec3::new(x, 11.05, z);
    assert!(!camp.ray_is_clear(floor(25.5, 20.5), FIRE), "the floor behind the pillar sees the fire");
    assert!(!camp.ray_is_clear(floor(23.5, 20.5), FIRE), "the foot of the pillar's far side sees the fire");
    assert!(camp.ray_is_clear(floor(18.5, 20.5), FIRE), "the floor on the open side is in shadow");
    assert!(camp.ray_is_clear(floor(21.5, 20.5), FIRE), "the floor between the fire and the pillar is in shadow");
    // Round the side of the pillar, the shadow is a spoke, not a disc.
    assert!(camp.ray_is_clear(floor(25.5, 23.5), FIRE), "the shadow of one pillar is wider than it should be");
    // The pillar's own faces: the one toward the fire is lit, the one away
    // from it is not.
    assert!(camp.ray_is_clear(Vec3::new(21.95, 12.5, 20.5), FIRE), "the pillar's lit face is shadowed");
    assert!(!camp.ray_is_clear(Vec3::new(23.05, 12.5, 20.5), FIRE), "the pillar's back face is lit");
}

/// **A face a fire is behind is not lit by it, whatever the walk says.**
///
/// The report: "на снимке ошибка падения света" -- the owner's snowfield,
/// a field of snow a block deep on the meadow, and ten blocks off a
/// glowstone standing on the meadow, its middle half a block under the
/// snow's top. The first row of snow came out lit in full and every row
/// behind it at the blocked share: a warm rectangle with hard sides on a
/// field flat to the eye (`light_rect_repro`). The walk starts a twentieth
/// in front of the face and goes straight for the fire's middle, so it
/// sinks back through the face's own plane -- and within a tenth of a block
/// of the edge for every block the fire is away, it has sunk past the edge
/// into open air and is clear. A step one high with a fire ten blocks off
/// its edge is that field.
#[test]
fn a_face_with_a_fire_behind_its_plane_is_not_lit_through_the_air_past_its_own_edge() {
    let fire = a_fire();
    let step = volume_of(move |x, y, z| match (x, y, z) {
        _ if y <= 10 => BLOCK_STONE,
        (10..=18, 11, 10..=19) => BLOCK_STONE,
        (14, 11, 30) => fire,
        _ => BLOCK_AIR,
    });
    let flame = Vec3::new(14.5, 11.5, 30.5);
    let up = Vec3::Y;
    let top = |z: f32| Vec3::new(14.5, 12.0 + LAMP_LIFT, z);
    // The mechanism, stated: the walk alone calls the strip by the edge
    // clear and the rest of the top blocked.
    assert!(step.ray_is_clear(top(19.6), flame), "the walk no longer slips past the step's edge; this test's scene no longer shows the fault");
    assert!(!step.ray_is_clear(top(17.5), flame), "the walk sees the fire from the middle of the step's top");
    // And the face's own side says no to both.
    assert!(!Volume::faces(top(19.6), up, flame, flame), "the step's top, half a block over the fire's middle, sees the fire");
    assert!(!Volume::faces(top(17.5), up, flame, flame), "the step's top sees a fire under its plane");
    // What does look at the fire still does: the step's face toward it, the
    // ground in front of it, and the fire's own block, whose faces all look
    // away from its middle.
    let front = Vec3::new(14.5, 11.5, 20.0 + LAMP_LIFT);
    assert!(Volume::faces(front, Vec3::Z, flame, flame) && step.ray_is_clear(front, flame), "the step's face toward the fire is dark");
    let ground = Vec3::new(14.5, 11.0 + LAMP_LIFT, 25.5);
    assert!(Volume::faces(ground, up, flame, flame) && step.ray_is_clear(ground, flame), "the ground in front of the fire is dark");
    for normal in [Vec3::X, -Vec3::X, Vec3::Y, Vec3::Z, -Vec3::Z] {
        let own = flame + normal * (0.5 + LAMP_LIFT);
        assert!(Volume::faces(own, normal, flame, flame), "the fire's own face looking along {normal} cannot see it");
    }
    // A plane through the aim is facing it: a drift four layers deep beside
    // a fire is level with its middle, and the flame is above that.
    assert!(Volume::faces(Vec3::new(12.5, 11.5 + LAMP_LIFT, 30.5), up, flame, flame), "a top level with the fire's middle is turned from it");
    // A face with no side -- the cut-out pass's -- sees every fire.
    assert!(Volume::faces(top(17.5), Vec3::ZERO, flame, flame), "a leaf is turned away from a fire");
}

#[test]
fn a_soft_ray_never_aims_at_a_fire_through_the_floor_it_stands_on() {
    // **The report**: "в пещерах проблемы с тенями" -- at the Soft step the
    // floor round a fire in a closed room and the room's walls came out
    // darker than with no shadows at all, in wedges. Two of the four
    // corners a Soft ray aims at lay in the ground under the fire, and
    // every ray to them crossed the ground. See `flame_aim`. A hearth, not
    // glowstone: a block of glowstone is rightly in the way of its own
    // far corners.
    let hearth = (0..=u16::MAX as u32)
        .map(|id| id as BlockId)
        .find(|&id| primitive_shared::blocks::is_defined(id) && light_emission(id) > 0 && !is_opaque(id))
        .expect("some fire is not a whole block");
    let camp = volume_of(move |x, y, z| match (x, y, z) {
        _ if y <= 10 => BLOCK_STONE,
        (20, 11, 20) => hearth,
        (22, 11..=13, 20) => BLOCK_STONE,
        _ => BLOCK_AIR,
    });
    let corners = [(1.0, 1.0, 1.0), (1.0, -1.0, -1.0), (-1.0, 1.0, -1.0), (-1.0, -1.0, 1.0)]
        .map(|(x, y, z)| Vec3::new(x, y, z) * 0.9);
    for off in corners {
        let aim = camp.flame_aim(FIRE, off);
        assert!(!camp.stops(aim.floor().as_ivec3().to_array()), "a soft ray aims into rock at {aim}");
    }
    // Open floor on the side away from the pillar, as `vs_main_shadowed`
    // lifts it: every ray reaches the fire.
    for (x, z) in [(17.5, 20.5), (20.5, 23.5), (18.5, 17.5), (23.5, 23.5)] {
        let floor = Vec3::new(x, 11.05, z);
        let seen = corners.iter().filter(|&&off| camp.ray_is_clear(floor, camp.flame_aim(FIRE, off))).count();
        assert_eq!(seen, 4, "the open floor at {floor} sees {seen} of the fire's four corners");
    }
    // The pillar still casts: behind it the fire's middle is hidden, and
    // at most the two corners on the far side of the pillar's edge show
    // round it -- the penumbra the Soft step is for.
    let behind = Vec3::new(25.5, 11.05, 20.5);
    let seen = corners.iter().filter(|&&off| camp.ray_is_clear(behind, camp.flame_aim(FIRE, off))).count();
    assert!(!camp.ray_is_clear(behind, FIRE) && seen <= 2, "the pillar stopped casting: {seen} of four seen behind it");
    let source = include_str!("shader.wgsl");
    assert!(source.contains("const LAMP_FLAME: f32 = 0.9;"), "shader.wgsl aims its soft rays somewhere else");
    assert_eq!(source.matches("lamp_seen(local, normal, flame, flame_aim(flame,").count(), 4, "a soft ray in shader.wgsl is not aimed through `flame_aim`");
}

#[test]
fn what_stands_in_the_fires_own_cell_sees_it_and_so_does_glowstone_around_it() {
    // The floor under a hearth lifts into the hearth's cell, and a fire
    // that is itself opaque must not shadow its own neighbours.
    let glow = volume_of(|x, y, z| match (x, y, z) {
        _ if y <= 10 => BLOCK_STONE,
        (20, 11, 20) => BLOCK_STONE,
        _ => BLOCK_AIR,
    });
    assert!(glow.ray_is_clear(Vec3::new(20.5, 11.05, 20.5), FIRE), "the start cell was tested");
    assert!(glow.ray_is_clear(Vec3::new(21.05, 11.5, 20.5), FIRE), "an opaque fire shadows its own face");
}

#[test]
fn the_volume_holds_only_whole_opaque_blocks_and_every_fire_in_it() {
    let fire = a_fire();
    let volume = volume_of(move |x, y, z| match (x, y, z) {
        (1, 2, 3) => BLOCK_STONE,
        (2, 2, 3) => BLOCK_LEAVES,
        (3, 2, 3) => BLOCK_WATER,
        (4, 2, 3) => fire,
        (63, 63, 63) => fire,
        _ => BLOCK_AIR,
    });
    let at = |x: usize, y: usize, z: usize| volume.cells[x + SIDE * (y + SIDE * z)];
    assert_eq!(at(1, 2, 3), STOPS_ALL, "stone does not stop the light");
    assert_eq!(at(2, 2, 3), STOPS_SUN, "a leaf stops a fire, or lets the sun through");
    assert_eq!(at(3, 2, 3), 0, "water casts a shadow");
    assert_eq!(volume.cells.iter().filter(|&&c| c != 0).count(), usize::from(is_opaque(fire)) * 2 + 2);
    assert_eq!(volume.top, 63, "the highest thing in the volume is not where it is");
    let height = |x: usize, z: usize| volume.heights[x + SIDE * z];
    assert_eq!((height(1, 3), height(2, 3), height(3, 3), height(0, 0)), (3, 3, 0, 0), "a column's height is not the row over what casts in it");
    assert_eq!(
        volume.lamps,
        vec![Lamp { cell: [4, 2, 3], level: light_emission(fire) }, Lamp { cell: [63, 63, 63], level: light_emission(fire) }]
    );
}

#[test]
fn the_shader_is_handed_the_nearest_fires_relative_to_the_render_origin() {
    let lamps = (0..40).map(|i| Lamp { cell: [1_000_000 + i * 3, 70, -2_000_000], level: 12 }).collect();
    let volume = Volume { min: [999_968, 38, -2_000_032], cells: Vec::new(), lamps, top: 40, heights: Vec::new(), lows: Vec::new() };
    let eye = Vec3::new(1_000_060.0, 71.0, -2_000_000.0);
    let origin = Vec3::new(1_000_048.0, 64.0, -2_000_016.0);
    let uniform = volume.uniform(eye, origin, FireShadows::All);
    assert_eq!(uniform.volume, [-80.0, -26.0, -16.0, MAX_LAMPS as f32]);
    assert_eq!(uniform.grid, [1.0, 41.0, 0.0, 0.0], "the shader is not told there is a volume, or how high it goes");
    let handed: Vec<f32> = uniform.lamps.iter().map(|lamp| lamp[0]).collect();
    // The fire the eye stands over is the one at 1_000_060, and the
    // sixteen nearest are the ones from 1_000_036 to 1_000_081.
    assert!(handed.iter().all(|&x| (36.5 - 48.0..=81.5 - 48.0).contains(&x)), "a far fire was handed over: {handed:?}");
    assert_eq!(uniform.lamps[0], [12.5, 6.5, 16.5, 12.0], "the nearest fire is not first, or not where it is");
}

/// **The row hands over fewer fires and nothing else.**
///
/// The ones it keeps are the nearest ones, in the same order, at the same
/// places -- so a player stepping the row down watches the furthest
/// hearth's shadow go out and the one they are sitting at stay exactly
/// as it was. And `grid` is untouched at every step, because the sun's
/// walk reads it (see `uniform`).
#[test]
fn a_cheaper_step_drops_the_furthest_fires_and_leaves_the_sun_its_volume() {
    let lamps = (0..40).map(|i| Lamp { cell: [1_000_000 + i * 3, 70, -2_000_000], level: 12 }).collect();
    let volume = Volume { min: [999_968, 38, -2_000_032], cells: Vec::new(), lamps, top: 40, heights: Vec::new(), lows: Vec::new() };
    let eye = Vec3::new(1_000_060.0, 71.0, -2_000_000.0);
    let origin = Vec3::new(1_000_048.0, 64.0, -2_000_016.0);
    let all = volume.uniform(eye, origin, FireShadows::All);
    for step in FireShadows::ALL {
        let uniform = volume.uniform(eye, origin, step);
        assert_eq!(uniform.volume[3] as usize, step.lamps(), "{step:?} handed the shader the wrong number of fires");
        assert_eq!(uniform.volume[..3], all.volume[..3], "{step:?} moved the volume");
        assert_eq!(uniform.grid, all.grid, "{step:?} took the sun's volume away with the fires'");
        for slot in 0..step.lamps() {
            assert_eq!(uniform.lamps[slot], all.lamps[slot], "{step:?}: fire {slot} is not the one ALL puts there");
        }
    }
    assert_eq!(volume.uniform(eye, origin, FireShadows::Off).lamps, [[0.0; 4]; MAX_LAMPS], "a fire was handed over with the row off");
}

#[test]
fn the_fire_row_walks_cheapest_to_dearest_and_stops_at_both_ends() {
    let counts: Vec<usize> = FireShadows::ALL.iter().map(|step| step.lamps()).collect();
    assert_eq!(counts, vec![0, 1, 4, MAX_LAMPS], "the steps are not cheapest first");
    assert!(counts.windows(2).all(|pair| pair[0] < pair[1]), "two steps hand over the same number of fires");
    assert_eq!(FireShadows::Off.step(-1), FireShadows::Off, "the row wrapped round off the bottom");
    assert_eq!(FireShadows::All.step(1), FireShadows::All, "the row wrapped round off the top");
    assert_eq!(FireShadows::default(), FireShadows::All, "a file from before the row opens with fewer shadows than it had");
}

#[test]
fn the_volume_is_taken_again_only_when_the_eye_leaves_its_middle_or_the_world_changes() {
    let eye = Vec3::new(100.2, 70.0, -40.7);
    let first = needs_new(None, false, eye.as_dvec3()).expect("no volume, and none was asked for");
    assert_eq!(first, [68, 38, -73]);
    assert_eq!(needs_new(Some(first), false, (eye + Vec3::new(12.0, -12.0, 11.9)).as_dvec3()), None, "taken again inside the margin");
    assert!(needs_new(Some(first), false, (eye + Vec3::new(13.0, 0.0, 0.0)).as_dvec3()).is_some(), "kept after the eye walked out");
    assert!(needs_new(Some(first), true, eye.as_dvec3()).is_some(), "kept after a block in it changed");
}

#[test]
fn a_sun_ray_grazing_a_block_corner_casts_no_shadow_until_it_enters_the_block() {
    let volume = volume_of(|x,y,z| if (x,y,z)==(20,11,21) { BLOCK_STONE } else { BLOCK_AIR });
    let dir = Vec3::new(1.0,0.5,1.0).normalize();
    let eye = Vec3::new(20.5,11.1,20.5);
    assert_eq!(volume.sun_ray(eye,dir), SunRay::OpenSky);
    assert_eq!(volume.sun_ray(eye + Vec3::Z * 0.01,dir), SunRay::Blocked);
    assert_eq!(volume.sun_ray(eye - Vec3::Z * 0.01,dir), SunRay::OpenSky);
}

#[test]
fn a_crown_shades_the_sand_under_it_and_open_sand_sees_the_sky() {
    // A tree the sun is nearly over: a trunk three pieces high and a crown
    // three across over it, on stone.
    use primitive_shared::types::branch;
    let tree = volume_of(|x, y, z| match (x, y, z) {
        _ if y <= 10 => BLOCK_STONE,
        (20, 11..=14, 20) => branch(12),
        (19..=21, 15..=16, 19..=21) => BLOCK_LEAVES,
        _ => BLOCK_AIR,
    });
    let noon = Vec3::new(0.1, 1.0, 0.05).normalize();
    assert_eq!(tree.sun_ray(Vec3::new(21.5, 11.05, 20.5), noon), SunRay::Blocked, "the crown lets the sun through");
    assert_eq!(tree.sun_ray(Vec3::new(40.5, 11.05, 40.5), noon), SunRay::OpenSky, "open ground is in shadow");
    // A twig casts no cell of shadow: only wood as thick as a bough is in
    // the way. It is handed to the map instead, which has the twig's own
    // two sixteenths (`ASKS_THE_MAP`) -- not open sky, and not blocked.
    let twig = volume_of(|x, y, z| match (x, y, z) {
        _ if y <= 10 => BLOCK_STONE,
        (20, 11..=14, 20) => branch(2),
        _ => BLOCK_AIR,
    });
    assert_eq!(twig.sun_ray(Vec3::new(20.5, 11.05, 21.5), Vec3::new(0.0, 1.0, -0.4).normalize()), SunRay::Unknown, "a twig casts a cell of shadow, or the map is not asked about it");
    // A bare trunk's bark sees the sun from inside its own cell: the pieces
    // over it are the same trunk, not a roof.
    let pole = volume_of(|x, y, z| match (x, y, z) {
        _ if y <= 10 => BLOCK_STONE,
        (20, 11..=14, 20) => branch(12),
        _ => BLOCK_AIR,
    });
    assert_eq!(pole.sun_ray(Vec3::new(20.9, 11.5, 20.5), noon), SunRay::OpenSky, "a trunk shades its own sunny side");
    // A low sun's ray runs along the ground and out of the side: the map's
    // question, not the volume's.
    let low = Vec3::new(1.0, 0.08, 0.0).normalize();
    assert_eq!(tree.sun_ray(Vec3::new(5.5, 11.05, 5.5), low), SunRay::Unknown, "a ray that left the volume was taken for an answer");
}

#[test]
fn a_ray_past_a_workbench_is_handed_to_the_map_and_one_past_nothing_is_not() {
    // **The report**: the workshops threw no shadow at the Hard step. A
    // ray from the grass beside a bench, straight up through the bench's
    // cell, was called open sky -- the bench's cell cast nothing -- and
    // the map, which has the bench, was never asked. See `ASKS_THE_MAP`.
    use primitive_shared::types::{faced, Facing, BLOCK_CHEST, BLOCK_DOOR, BLOCK_DRYING_RACK, BLOCK_STONE, BLOCK_TALL_GRASS, BLOCK_WORKBENCH};
    for model in [
        faced(BLOCK_WORKBENCH, Facing::South),
        faced(BLOCK_CHEST, Facing::North),
        faced(BLOCK_DRYING_RACK, Facing::East),
        faced(BLOCK_DOOR, Facing::West),
    ] {
        let volume = crate::engine::lamp_shadow::gather([0, 0, 0], |x, z, _, column| {
            for (y, slot) in column.iter_mut().enumerate() {
                *slot = match (x, y, z) {
                    (_, 0, _) => BLOCK_STONE,
                    (10, 1, 10) => model,
                    (20, 1, 20) => BLOCK_TALL_GRASS,
                    _ => BLOCK_AIR,
                };
            }
        });
        let up = Vec3::new(0.05, 1.0, 0.03).normalize();
        let name = primitive_shared::types::block_name(model);
        // Under it, beside it with the sun over it, and far from it.
        assert_eq!(volume.sun_ray(Vec3::new(10.5, 1.01, 10.5), up), SunRay::Unknown, "{name}: in its own cell");
        assert_eq!(volume.sun_ray(Vec3::new(10.5, 0.99, 10.5), up), SunRay::Unknown, "{name}: under it");
        assert_eq!(volume.sun_ray(Vec3::new(30.5, 1.01, 30.5), up), SunRay::OpenSky, "{name}: nowhere near it");
        // A tuft is still nothing to the walk: plants are the map's
        // business by the setting, not by the volume.
        assert_eq!(volume.sun_ray(Vec3::new(20.5, 0.99, 20.5), up), SunRay::OpenSky, "a tuft asked the map");
    }
}

#[test]
fn a_ray_past_a_slab_a_lip_or_a_bitten_block_is_handed_to_the_map() {
    // **The report**: at the Hard step a roof of slabs cast nothing inside
    // the volume, where the Soft step drew its shadow on the same ground.
    // Every block short of a whole one was air to the walk: the ray from
    // the ground under the roof went up through it and was called open
    // sky. See `is_part_of_a_block`.
    use primitive_shared::dig::{lowered, next_bite, Side};
    use primitive_shared::types::{BLOCK_DIRT, BLOCK_GRASS, BLOCK_TILE_SLAB};
    let bitten = next_bite(BLOCK_DIRT, Side::PosX).expect("dirt can be bitten from the side");
    for part in [BLOCK_TILE_SLAB, lowered(BLOCK_GRASS, 3), lowered(BLOCK_STONE, 2), bitten] {
        let volume = volume_of(|x, y, z| match (x, y, z) {
            _ if y <= 10 => BLOCK_STONE,
            (18..=22, 14, 18..=22) => part,
            _ => BLOCK_AIR,
        });
        let name = primitive_shared::types::block_name(part);
        let up = Vec3::new(0.05, 1.0, 0.03).normalize();
        assert_eq!(volume.sun_ray(Vec3::new(20.5, 11.05, 20.5), up), SunRay::Unknown, "{name}: the ground under it was called open sky");
        assert_eq!(volume.sun_ray(Vec3::new(40.5, 11.05, 40.5), up), SunRay::OpenSky, "{name}: open ground far from it was not open sky");
    }
    // Water is still nothing the sun stops.
    let pond = volume_of(|x, y, z| match (x, y, z) {
        _ if y <= 10 => BLOCK_STONE,
        (18..=22, 11, 18..=22) => BLOCK_WATER,
        _ => BLOCK_AIR,
    });
    assert_eq!(pond.cells.iter().filter(|&&c| c != 0 && c != STOPS_ALL).count(), 0, "a pond asks the map");
}

#[test]
fn the_walk_leaves_out_the_plants_the_map_leaves_out() {
    // `ClientSettings::plant_shadows` changes what the map draws; a walk
    // that disagreed would put a crown's shadow back inside the volume
    // with the crowns turned off, or call a tuft's shadow open sky with
    // the tufts turned on -- the workshops' bug again, for plants.
    use crate::engine::shadow::PlantShadows;
    use primitive_shared::types::BLOCK_TALL_GRASS;
    let world = |x: i32, z: i32, column: &mut [BlockId]| {
        for (y, slot) in column.iter_mut().enumerate() {
            *slot = match (x, y, z) {
                (_, 0, _) => BLOCK_STONE,
                (4, 3, 4) => BLOCK_LEAVES,
                (8, 1, 8) => BLOCK_TALL_GRASS,
                _ => BLOCK_AIR,
            };
        }
    };
    let up = Vec3::new(0.05, 1.0, 0.03).normalize();
    let under_crown = Vec3::new(4.5, 1.01, 4.5);
    let under_tuft = Vec3::new(8.5, 0.99, 8.5);
    for (plants, crown, tuft) in [
        (PlantShadows::Off, SunRay::OpenSky, SunRay::OpenSky),
        (PlantShadows::Trees, SunRay::Blocked, SunRay::OpenSky),
        (PlantShadows::All, SunRay::Blocked, SunRay::Unknown),
    ] {
        let volume = crate::engine::lamp_shadow::gather_for([0, 0, 0], plants, |x, z, _, column| world(x, z, column));
        assert_eq!(volume.sun_ray(under_crown, up), crown, "{plants:?}: under a crown");
        assert_eq!(volume.sun_ray(under_tuft, up), tuft, "{plants:?}: under a tuft");
    }
}

#[test]
fn the_shader_walks_the_grid_this_file_fills() {
    let source = include_str!("shader.wgsl");
    for line in [
        format!("const LAMP_SIDE: f32 = {}.0;", SIDE),
        format!("const LAMP_STEPS: i32 = {};", MAX_STEPS),
        format!("const SUN_COLUMNS: i32 = {};", MAX_SUN_COLUMNS),
        format!("lamps: array<vec4<f32>, {}>,", MAX_LAMPS),
    ] {
        assert!(source.contains(&line), "shader.wgsl no longer says `{line}`");
    }
    // The two cuts the shader reads a cell's byte through.
    assert!(f32::from(STOPS_SUN) / 255.0 > 0.25 && f32::from(STOPS_SUN) / 255.0 < 0.75);
    assert!(f32::from(ASKS_THE_MAP) / 255.0 > 0.1 && f32::from(ASKS_THE_MAP) / 255.0 < 0.25);
    assert!(source.contains("const MAP_STOPS: f32 = 0.1;"), "shader.wgsl no longer cuts at `MAP_STOPS`");
    // Which side of its face a fire is on (`Volume::faces`), and that the
    // solid pass asks it with the face's own direction and the walk is not
    // taken without it.
    for line in [
        format!("const LAMP_LIFT: f32 = {LAMP_LIFT};"),
        format!("const LAMP_FACE_SLACK: f32 = {LAMP_FACE_SLACK};"),
        "if (all(abs(face - (floor(flame) + 0.5)) <= vec3<f32>(0.5 + LAMP_FACE_SLACK))) {".to_string(),
        "return dot(normal, aim - face) > -LAMP_FACE_SLACK;".to_string(),
        "clear = lamp_seen(local, normal, flame, flame);".to_string(),
        "lamp_lit(in, lamp_point, face_normal(lamp_face))".to_string(),
        // A fire counts two cells past its flood fill's reach, the cells
        // smooth lighting carries its last level across (`LAMP_RIM`).
        "const LAMP_RIM: f32 = 2.0;".to_string(),
        "let reach = lamp.w + LAMP_RIM - (apart.x + apart.y + apart.z);".to_string(),
    ] {
        assert!(source.contains(&line), "shader.wgsl no longer says `{line}`");
    }
    assert!(!source.contains("lamp_ray_clear(local,"), "a fire is walked to without asking which side of the face it is on");
    assert_eq!(std::mem::size_of::<LampUniform>(), 4 * 4 * (MAX_LAMPS + 4));
    // The column's two bytes, read out of one `Rg8` texel: the roof in
    // red and the floor in green, and the walk starting at the floor.
    // See `Volume::lows`.
    for line in [
        "return vec2<i32>(round(textureLoad(lamp_heights, column, 0).rg * 255.0));",
        "for (var y = max(max(y_enter, 0), bounds.y - 1); y <= last; y = y + 1) {",
    ] {
        assert!(source.contains(line), "shader.wgsl no longer says `{line}`");
    }
}

/// **Nothing that casts stands outside its column's floor and roof.**
///
/// The walk starts at the floor rather than at the row the ray came in
/// on (`Volume::lows`), which is only safe while the floor is at or
/// below every casting cell in the column. Get it wrong by one and a
/// crown's lowest layer is stepped over: the ground under an oak would
/// be called open sky, and the shadow of a wood would come and go with
/// which layer of leaves happened to be lowest.
#[test]
fn every_cell_that_casts_stands_between_its_columns_floor_and_its_roof() {
    use primitive_shared::types::{BLOCK_LEAVES, BLOCK_STONE};
    // A meadow with a crown floating ten blocks over it and a pillar
    // beside it: a column with a gap in the middle, which is the shape
    // the floor and the roof have to bracket.
    let volume = crate::engine::lamp_shadow::gather([0, 0, 0], |gx, gz, y0, column| {
        for (dy, slot) in column.iter_mut().enumerate() {
            let y = y0 + dy as i32;
            let crown = (20..=24).contains(&gx) && (20..=24).contains(&gz) && (14..=16).contains(&y);
            let pillar = gx == 30 && gz == 22 && (1..=6).contains(&y);
            *slot = if y == 0 || crown {
                if crown {
                    BLOCK_LEAVES
                } else {
                    BLOCK_STONE
                }
            } else if pillar {
                BLOCK_STONE
            } else {
                BLOCK_AIR
            };
        }
    });
    let mut columns_with_a_gap = 0;
    for z in 0..SIDE {
        for x in 0..SIDE {
            let (roof, floor) = (volume.heights[x + SIDE * z], volume.lows[x + SIDE * z]);
            let casting: Vec<usize> = (0..SIDE).filter(|&y| volume.cells[x + SIDE * (y + SIDE * z)] != 0).collect();
            match casting.first() {
                None => assert_eq!((roof, floor), (0, 0), "an empty column claimed a floor or a roof"),
                Some(&lowest) => {
                    let highest = *casting.last().expect("a first means a last");
                    assert_eq!(usize::from(floor), lowest + 1, "the floor at ({x}, {z}) is not the lowest caster");
                    assert_eq!(usize::from(roof), highest + 1, "the roof at ({x}, {z}) is not the highest caster");
                    columns_with_a_gap += usize::from(highest > lowest + 1);
                }
            }
        }
    }
    assert!(columns_with_a_gap >= 25, "the scene was meant to have columns with a gap in them");
    // And the answer the walk gives is still the one it gave: the
    // ground under the crown is shaded, the ground beside it is not.
    let straight_up = Vec3::new(0.05, 1.0, 0.03).normalize();
    assert_eq!(volume.sun_ray(Vec3::new(22.5, 1.01, 22.5), straight_up), SunRay::Blocked, "the crown let the sun through");
    assert_eq!(volume.sun_ray(Vec3::new(40.5, 1.01, 40.5), straight_up), SunRay::OpenSky, "open meadow was called shaded");
}

/// How long a volume takes to fill from a real chunk manager, which is
/// the hitch a walking player feels once every dozen blocks.
#[test]
#[ignore = "a measurement, not an assertion -- run it with --release"]
fn what_a_volume_costs_to_fill() {
    use crate::logic::chunk_manager::ChunkManager;
    use primitive_shared::types::ChunkPos;
    use primitive_shared::worldgen::WorldGen;
    let generator = WorldGen::new(1337);
    let mut chunks = ChunkManager::new(4);
    for cz in -3..=3 {
        for cx in -3..=3 {
            chunks.insert(generator.generate_chunk(ChunkPos::new(cx, cz)));
        }
    }
    let min = corner_for((Vec3::new(8.0, 70.0, 8.0)).as_dvec3());
    let started = std::time::Instant::now();
    let rounds = 20;
    for _ in 0..rounds {
        let volume = crate::engine::lamp_shadow::gather(min, |gx, gz, y0, out| match chunks.column(gx, gz) {
            Some(column) => {
                for (dy, slot) in out.iter_mut().enumerate() {
                    *slot = column.block(y0 + dy as i32);
                }
            }
            None => out.fill(BLOCK_AIR),
        });
        std::hint::black_box(volume);
    }
    println!("one volume: {:.2} ms", started.elapsed().as_secs_f64() * 1000.0 / f64::from(rounds));
}

/// "fps 90 → 60 → 45 → 20 and back": a wood alight filled every one of the
/// shader's sixteen fire slots with burning leaves for as long as it burned,
/// and every lit fragment marched sixteen rays. The wildfire still lights
/// the floor through the flood fill; only a fire somebody keeps casts.
#[test]
fn a_burning_wood_lights_but_only_a_kept_fire_throws_a_shadow() {
    use primitive_shared::types::{BLOCK_BURNING_GRASS, BLOCK_BURNING_LEAVES, BLOCK_BURNING_LOG};
    let hearth = a_fire();
    for flame in [BLOCK_BURNING_LEAVES, BLOCK_BURNING_GRASS, BLOCK_BURNING_LOG] {
        assert!(light_emission(flame) > 0, "{} gives no light: the test is testing nothing", primitive_shared::types::block_name(flame));
        let volume = volume_of(move |x, y, z| match (x, y, z) {
            _ if y <= 10 => BLOCK_STONE,
            (20, 11, 20) => hearth,
            (30..=40, 11..=14, 30..=40) => flame,
            _ => BLOCK_AIR,
        });
        let cells: Vec<[i32; 3]> = volume.lamps.iter().map(|lamp| lamp.cell).collect();
        assert_eq!(cells, vec![[20, 11, 20]], "{} cast as a fire", primitive_shared::types::block_name(flame));
    }
}

use super::*;
use primitive_shared::weather::Precipitation;
use primitive_shared::lighting::LightMap;
use primitive_shared::types::{BLOCK_AIR, BLOCK_STONE};

fn world_with_floor() -> ChunkManager {
    crate::logic::physics::tests::floor_world()
}

fn drop_at(position: Vec3) -> Particle {
    Particle {
        position: position.as_dvec3(),
        velocity: Vec3::new(0.0, -20.0, 0.0),
        life: 2.0,
        total: 2.0,
        size: 0.04,
        look: Look::Rain,
        texel: (0, 0),
        gravity: 0.0,
        drag: 1.0,
        collides: true,
    }
}

#[test]
fn a_particle_falls_and_then_expires() {
    let chunks = ChunkManager::new(4);
    let mut particles = Particles::new();
    let mut drop = drop_at(Vec3::new(0.5, 40.0, 0.5));
    drop.collides = false;
    drop.life = 0.1;
    particles.emit(drop);

    particles.update(&chunks, 0.05);
    assert_eq!(particles.len(), 1, "it died halfway through its life");
    assert!(particles.live[0].position.y < 40.0, "it did not fall");

    particles.update(&chunks, 0.1);
    assert!(particles.is_empty(), "it outlived its lifetime");
}

#[test]
fn rain_bursts_on_what_it_lands_on() {
    // **The thing a sheet of rain could never do.** A drop stops at
    // the ground, and what is left is a splash rather than a drop
    // that carried on through the floor.
    let chunks = world_with_floor();
    let mut particles = Particles::new();
    // Just above the floor `floor_world` builds -- stone below ten
    // -- falling fast enough to cross it in one step.
    particles.emit(drop_at(Vec3::new(0.5, 10.4, 0.5)));
    particles.update(&chunks, 0.1);

    assert!(
        particles.live.iter().all(|p| p.look != Look::Rain),
        "the drop went through the floor"
    );
    assert!(
        particles.live.iter().any(|p| p.look == Look::Splash),
        "it landed and left nothing"
    );
}

/// **What is across a water surface from the eye is drawn before the
/// water.** The blended pass writes no depth, so a particle drawn after
/// it lands on top of it: a swimmer under a lake in the rain saw every
/// streak of the shower over their head drawn crisp across the underside
/// of the water -- "под водой полосы". Checked on what decides the order,
/// the front of the index list, from both sides of the surface, with a
/// splash the rain itself left on the lake among the particles.
#[test]
fn particles_across_a_water_surface_from_the_eye_come_before_the_rest() {
    let chunks = crate::logic::physics::tests::world_of(|y| match y {
        0..=9 => primitive_shared::types::BLOCK_STONE,
        10..=13 => primitive_shared::types::BLOCK_WATER,
        _ => primitive_shared::types::BLOCK_AIR,
    });
    let mut particles = Particles::new();
    // A shower falling on the lake: the drop bursts on the surface and
    // what it leaves is what a swimmer looks up at.
    particles.emit(drop_at(Vec3::new(0.5, 14.4, 0.5)));
    particles.update(&chunks, 0.1);
    let mut high = drop_at(Vec3::new(3.5, 17.0, 3.5));
    high.collides = false;
    particles.emit(high);
    let mut cloud = drop_at(Vec3::new(2.5, 12.0, 2.5));
    cloud.collides = false;
    cloud.look = Look::Cloud;
    particles.emit(cloud);
    let in_water: Vec<bool> = particles.live.iter().map(|p| under_water_at(&chunks, p.position.as_vec3())).collect();
    assert!(in_water.iter().any(|&w| w) && in_water.iter().any(|&w| !w), "the fixture needs both sides: {in_water:?}");

    let layers = FaceLayers::empty_for_test();
    for (eye, eye_in_water) in [(Vec3::new(1.5, 12.5, 1.5), true), (Vec3::new(1.5, 15.6, 1.5), false)] {
        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        particles.build_into(Vec3::ZERO, Vec3::X, Vec3::Y, &layers, &LightMap::new(), &mut vertices, &mut indices);
        let mut before = indices.clone();
        let split = particles.behind_water_first(&chunks, eye, &mut indices) as usize;
        let expected = in_water.iter().filter(|&&w| w != eye_in_water).count() * INDICES_PER_PARTICLE;
        assert_eq!(split, expected, "eye in water: {eye_in_water}");
        for (range, across) in [(0..split, true), (split..indices.len(), false)] {
            for quad in indices[range].chunks(INDICES_PER_PARTICLE) {
                let particle = quad[0] as usize / 4;
                assert!(quad.iter().all(|&i| i as usize / 4 == particle), "a quad was torn apart: {quad:?}");
                assert_eq!(
                    in_water[particle] != eye_in_water,
                    across,
                    "particle {particle} at {:?} is on the wrong side of the water pass (eye in water: {eye_in_water})",
                    particles.live[particle].position
                );
            }
        }
        before.sort_unstable();
        indices.sort_unstable();
        assert_eq!(before, indices, "reordering lost or invented indices");
    }
}

#[test]
fn rain_bursts_on_a_lake_rather_than_on_its_bed() {
    // **The one place a shower is most obviously a shower.** The
    // collision test asks `is_collidable`, which water is not, so
    // every drop fell through the lake and burst on the bottom of
    // it -- pale flecks two metres under the surface, and a flat
    // dead sheet of water in a downpour.
    let chunks = crate::logic::physics::tests::world_of(|y| match y {
        0..=9 => primitive_shared::types::BLOCK_STONE,
        10..=13 => primitive_shared::types::BLOCK_WATER,
        _ => primitive_shared::types::BLOCK_AIR,
    });
    let mut particles = Particles::new();
    particles.emit(drop_at(Vec3::new(0.5, 14.4, 0.5)));
    particles.update(&chunks, 0.1);
    assert!(
        particles.live.iter().all(|p| p.look != Look::Rain),
        "the drop went into the lake"
    );
    let splashes: Vec<&Particle> =
        particles.live.iter().filter(|p| p.look == Look::Splash).collect();
    assert!(!splashes.is_empty(), "it hit the water and left nothing");
    assert!(
        splashes.iter().all(|p| p.position.y > 13.0),
        "the splash is under the surface: {:?}",
        splashes.iter().map(|p| p.position.y).collect::<Vec<_>>()
    );
}

#[test]
fn a_roof_keeps_the_rain_off() {
    // The other half of the same rule, and the one a player notices:
    // rain that fell through a roof was what made the old version
    // read as a texture in front of the camera rather than as
    // weather in the world.
    let chunks = world_with_floor();
    let mut particles = Particles::new();
    particles.emit(drop_at(Vec3::new(0.5, 10.4, 0.5)));
    for _ in 0..20 {
        particles.update(&chunks, 0.05);
    }
    assert!(
        particles.live.iter().all(|p| p.position.y > 9.0),
        "something fell through the world"
    );
}

#[test]
fn the_pool_is_bounded_however_hard_it_is_pushed() {
    // The one failure mode a particle system has.
    let chunks = ChunkManager::new(4);
    let mut particles = Particles::new();
    for _ in 0..500 {
        particles.block_broken((0, 30, 0), BLOCK_STONE);
    }
    assert!(particles.len() <= MAX, "{} particles", particles.len());
    // ...and it still steps in a sensible time, which is what the
    // cap is protecting.
    particles.update(&chunks, 0.016);
}

#[test]
fn a_broken_block_throws_chips_of_itself() {
    let mut particles = Particles::new();
    particles.block_broken((3, 30, 4), BLOCK_STONE);
    assert_eq!(particles.len(), CHIPS);
    assert!(particles
        .live
        .iter()
        .all(|p| p.look == Look::Chip(BLOCK_STONE)));
    // Thrown outward and upward: a burst that fell straight down
    // reads as the block sinking rather than as it coming apart.
    assert!(particles.live.iter().any(|p| p.velocity.y > 1.0));
}

#[test]
fn a_blow_throws_a_short_burst_of_blood() {
    let mut particles = Particles::new();
    particles.blood(Vec3::new(4.0, 31.0, -2.0));
    assert_eq!(particles.len(), BLOOD_DROPS);
    assert!(particles.live.iter().all(|p| p.look == Look::Blood));
    // Short: a burst still on screen a second later is a burst that
    // is still there when the next one lands, and two of these on
    // top of each other is a puddle in mid-air.
    assert!(
        particles.live.iter().all(|p| p.total < 1.0),
        "a drop of blood outlives its own blow"
    );
    // Thrown outward and upward rather than dropped: a burst that
    // fell straight down reads as the animal leaking rather than as
    // it being struck.
    assert!(particles.live.iter().any(|p| p.velocity.y > 0.5));
}

/// A blow leaves marks **on the ground**, and the whole of that
/// mechanism is the drops it already threw.
///
/// The player asked for it in the plainest possible terms: "упал --
/// оставил следы крови на земле, которые потом пройдут". What was
/// there was a spray that arced through the air and evaporated a
/// foot above the floor, because a drop lived less than the fall
/// took -- so this measures the two halves together: the drops land
/// at all, and landing is what makes a mark.
#[test]
fn a_blow_leaves_marks_on_the_ground_that_fade_and_go() {
    let chunks = world_with_floor();
    let mut particles = Particles::new();
    // Chest height over the floor, which stands at y=10.
    particles.blood(Vec3::new(4.0, 11.3, 4.0));
    for _ in 0..120 {
        particles.update(&chunks, 1.0 / 60.0);
    }
    let marks: Vec<Particle> = particles
        .live
        .iter()
        .copied()
        .filter(|p| p.look == Look::Stain)
        .collect();
    assert!(
        !marks.is_empty(),
        "a burst of blood fell to the floor and left nothing on it"
    );
    assert!(
        particles.live.iter().all(|p| p.look != Look::Blood),
        "a drop of blood is still in the air two seconds after the blow"
    );
    for mark in &marks {
        // On the floor's own top face, lifted clear of it. Not
        // inside it, and not hanging where the drop happened to
        // stop.
        assert!(
            (mark.position.y - f64::from(10.0 + STAIN_LIFT)).abs() < 1e-4,
            "a mark landed at y={} where the floor is at 10",
            mark.position.y,
        );
        assert!(mark.velocity == Vec3::ZERO, "a mark on the ground is moving");
        assert!(mark.gravity == 0.0 && !mark.collides);
        assert!(
            mark.total >= STAIN_LIFE.0 && mark.total <= STAIN_LIFE.1,
            "a mark lives {} seconds",
            mark.total,
        );
    }
    // ...and it goes on its own. Half a minute is not "for ever",
    // which is the other half of what was asked for.
    for _ in 0..(STAIN_LIFE.1 as usize * 60 + 120) {
        particles.update(&chunks, 1.0 / 60.0);
    }
    assert!(
        particles.is_empty(),
        "{} particles outlived the longest stain",
        particles.len(),
    );
}

/// **Blood that falls on a body lies under it, not on it.** A body is a
/// half-height cube to the rules and a figure on its side to the eye; a
/// mark laid on the cube's roof was a red disc floating through the
/// figure's arm and leg, which is what the owner found after a fight.
#[test]
fn blood_that_falls_on_a_body_leaves_its_mark_on_the_ground_under_it_and_not_in_the_air() {
    use primitive_shared::types::{BLOCK_CARCASS_DEER, BLOCK_CORPSE};
    let mut chunks = world_with_floor();
    // A body over the whole of where a burst can reach, and a carcass
    // in the middle of it: both are drawn as figures.
    for x in 1..8 {
        for z in 1..8 {
            let body = if (x, z) == (4, 4) { BLOCK_CARCASS_DEER } else { BLOCK_CORPSE };
            chunks.apply_block_update(x, 10, z, body);
        }
    }
    let mut particles = Particles::new();
    for _ in 0..6 {
        particles.blood(Vec3::new(4.5, 10.8, 4.5));
        for _ in 0..30 {
            particles.update(&chunks, 1.0 / 60.0);
        }
    }
    for _ in 0..90 {
        particles.update(&chunks, 1.0 / 60.0);
    }
    let marks: Vec<f64> = particles.live.iter().filter(|p| p.look == Look::Stain).map(|p| p.position.y).collect();
    assert!(!marks.is_empty(), "blood that fell on a body left no mark anywhere");
    for y in &marks {
        assert!(
            (*y - f64::from(10.0 + STAIN_LIFT)).abs() < 1e-4,
            "a mark lies at y={y}, on the body's cube, where the ground is at 10"
        );
    }
    assert!(
        particles.live.iter().all(|p| p.look != Look::Blood),
        "a drop of blood hung in the air on a body"
    );
}

/// ...and **a mark goes with the floor it lies on**: the block under it
/// taken away leaves no red disc in the air where its top was.
#[test]
fn a_mark_whose_floor_is_taken_away_does_not_hang_in_the_air() {
    let mut chunks = world_with_floor();
    for x in 2..8 {
        for z in 2..8 {
            chunks.apply_block_update(x, 10, z, BLOCK_STONE);
        }
    }
    let mut particles = Particles::new();
    particles.blood(Vec3::new(4.5, 11.8, 4.5));
    for _ in 0..90 {
        particles.update(&chunks, 1.0 / 60.0);
    }
    let on_top = |p: &Particle| p.look == Look::Stain && p.position.y > 10.5;
    assert!(particles.live.iter().any(on_top), "no mark was laid on the raised floor");
    for x in 2..8 {
        for z in 2..8 {
            chunks.apply_block_update(x, 10, z, BLOCK_AIR);
        }
    }
    particles.update(&chunks, 1.0 / 60.0);
    assert!(
        !particles.live.iter().any(on_top),
        "a mark is still lying on a floor that was taken away"
    );
}

/// A mark **lies on the ground** rather than standing up out of it,
/// and it is the same mark whichever way the player is facing.
///
/// Every other particle in this pool is built in the camera's own
/// axes, because a speck seen edge-on is a speck that is not there.
/// A stain built that way is a red disc standing upright in the
/// grass that spins to follow the player round it -- which is the
/// one thing a mark on the floor must never do, and it is invisible
/// from the seat it was drawn at. So the quad is built in world
/// axes, and this checks it from two cameras a quarter turn apart.
#[test]
fn a_mark_on_the_ground_lies_flat_whichever_way_the_player_faces() {
    let chunks = world_with_floor();
    let layers = FaceLayers::empty_for_test();
    let mut particles = Particles::new();
    particles.blood(Vec3::new(4.0, 11.3, 4.0));
    for _ in 0..120 {
        particles.update(&chunks, 1.0 / 60.0);
    }
    assert!(particles.live.iter().any(|p| p.look == Look::Stain));

    let corners = |right: Vec3, up: Vec3| {
        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        particles.build_into(Vec3::ZERO, right, up, &layers, &LightMap::new(), &mut vertices, &mut indices);
        vertices
            .iter()
            .map(|v| Vec3::from_array(v.position))
            .collect::<Vec<_>>()
    };
    let facing_x = corners(Vec3::Z, Vec3::Y);
    let facing_z = corners(-Vec3::X, Vec3::Y);
    assert_eq!(facing_x.len(), facing_z.len());
    for (a, b) in facing_x.iter().zip(facing_z.iter()) {
        assert!(
            (*a - *b).length() < 1e-6,
            "a mark turned with the camera: {a} from one seat, {b} from the other",
        );
    }
    // Flat: every quad is level, and its normal is the vertical.
    for quad in facing_x.chunks_exact(4) {
        let normal = (quad[1] - quad[0]).cross(quad[2] - quad[1]).normalize();
        assert!(
            normal.y.abs() > 0.999,
            "a mark is standing up out of the floor: its normal is {normal}",
        );
        for corner in quad {
            assert!(
                (corner.y - quad[0].y).abs() < 1e-6,
                "a corner of a mark is off the floor's plane",
            );
            // Above the ground it is drawn on, and by less than a
            // texel: below it and the terrain hides it, further and
            // it is a sticker floating over the grass.
            assert!(
                corner.y > 10.0 && corner.y < 10.0 + 1.0 / 16.0,
                "a mark sits at y={}, and the floor is at 10",
                corner.y,
            );
        }
    }
}

/// A drop that hits a **wall** leaves nothing hanging over it.
///
/// `solid_at` -- what stops a drop -- answers "is this point inside
/// something", which is not enough to lay a decal: a drop that hit
/// the side of a boulder at knee height would put its mark on the
/// boulder's roof, a metre up in the air, and one that hit a ceiling
/// would put it there too. See `landing_face`, which is what asks
/// the other question.
#[test]
fn a_drop_that_hits_a_wall_leaves_no_mark_hanging_in_the_air() {
    let chunks = world_with_floor();
    // Down through the floor's top face: a landing.
    assert!(landing_face(&chunks, Vec3::new(4.0, 10.05, 4.0), Vec3::new(4.0, 9.95, 4.0))
        .is_some());
    // Sideways into the same block, well below its top: a wall.
    assert!(landing_face(&chunks, Vec3::new(4.0, 9.5, 4.0), Vec3::new(4.2, 9.49, 4.0))
        .is_none());
    // Upward into it: a ceiling.
    assert!(landing_face(&chunks, Vec3::new(4.0, 9.4, 4.0), Vec3::new(4.0, 9.6, 4.0))
        .is_none());
    // ...and terrain that has not arrived is not a floor. A mark on
    // an unloaded chunk is a mark in mid-air, the same fault the
    // rain's splashes were fixed for.
    assert!(landing_face(&chunks, Vec3::new(900.0, 10.05, 900.0), Vec3::new(900.0, 9.95, 900.0))
        .is_none());
}

/// A mark never hangs over the edge of what it landed on.
///
/// **Photographed on the plaza of the test world**: a drop that
/// landed a few centimetres from the edge of the block the player
/// stood on left a disc with a third of itself out past the edge,
/// floating over the grass a metre below. The pass cannot clip one
/// surface to another, so the mark is nudged in far enough to fit
/// -- see `Particles::stain`. Checked at the worst case, which is a
/// turned square: its corners reach half a width by root two.
#[test]
fn a_mark_never_hangs_over_the_edge_of_what_it_landed_on() {
    let chunks = world_with_floor();
    let layers = FaceLayers::empty_for_test();
    let mut particles = Particles::new();
    // Blows all over one block, so plenty of drops land near its
    // edges: it is the near-edge landing that used to overhang.
    for step in 0..40 {
        let along = step as f32 / 40.0;
        particles.blood(Vec3::new(4.0 + along, 11.3, 4.0 + along));
        for _ in 0..90 {
            particles.update(&chunks, 1.0 / 60.0);
        }
    }
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    particles.build_into(Vec3::ZERO, Vec3::X, Vec3::Y, &layers, &LightMap::new(), &mut vertices, &mut indices);
    let mut marks = 0;
    for (particle, quad) in particles
        .live
        .iter()
        .zip(vertices.chunks_exact(4))
        .filter(|(particle, _)| particle.look == Look::Stain)
    {
        marks += 1;
        let cell = (particle.position.x.floor(), particle.position.z.floor());
        for corner in quad {
            let [x, _, z] = corner.position;
            assert!(
                x >= (cell.0 - 1e-4) as f32 && x <= (cell.0 + 1.0 + 1e-4) as f32,
                "a mark on the block at {cell:?} reaches out to x={x}",
            );
            assert!(
                z >= (cell.1 - 1e-4) as f32 && z <= (cell.1 + 1.0 + 1e-4) as f32,
                "a mark on the block at {cell:?} reaches out to z={z}",
            );
        }
    }
    assert!(marks > 0, "forty blows left no mark to measure");
}

/// Nothing is marked that is not a floor.
///
/// **Photographed on the plaza**: a drying rack is a whole cell to
/// every question the particles ask -- a drop stops on it, a player
/// walks round it -- and what it actually is, is four poles with
/// daylight between them. A mark laid on the top of its cell was a
/// disc bridging the gap with grass a metre below it. See
/// `landing_face`.
#[test]
fn a_frame_of_poles_is_not_a_floor_to_be_marked() {
    use primitive_shared::types::BLOCK_DRYING_RACK;

    let racks = crate::logic::physics::tests::world_of(|y| {
        if y < 10 {
            BLOCK_DRYING_RACK
        } else {
            BLOCK_AIR
        }
    });
    assert!(
        landing_face(&racks, Vec3::new(4.0, 10.05, 4.0), Vec3::new(4.0, 9.95, 4.0)).is_none(),
        "a mark was laid across the top of a rack",
    );
    // ...and the ordinary floor beside it still takes one, so this
    // is a rule about frames rather than a rule that stopped
    // everything.
    let stone = world_with_floor();
    assert!(
        landing_face(&stone, Vec3::new(4.0, 10.05, 4.0), Vec3::new(4.0, 9.95, 4.0)).is_some(),
    );
}

/// The floor of a long fight cannot fill up with marks.
///
/// A stain outlives everything else here by a factor of fifty, so
/// it is the one look that accumulates: a pack of wolves on a
/// player is a blow a second for a minute, and without a ceiling of
/// its own the ground would hold the whole pool and the rain would
/// stop. At the ceiling the faintest mark is recycled rather than
/// the new one refused -- a blow that leaves no mark is the fault
/// this exists to fix.
#[test]
fn the_ground_holds_only_so_many_marks() {
    let chunks = world_with_floor();
    let mut particles = Particles::new();
    for _ in 0..80 {
        particles.blood(Vec3::new(4.0, 11.3, 4.0));
        for _ in 0..90 {
            particles.update(&chunks, 1.0 / 60.0);
        }
    }
    let marks = particles
        .live
        .iter()
        .filter(|p| p.look == Look::Stain)
        .count();
    assert!(marks > 0, "eighty blows left no mark at all");
    assert!(
        marks <= STAIN_MAX,
        "the ground is holding {marks} marks against a budget of {STAIN_MAX}",
    );
    assert!(particles.len() <= MAX);
}

/// A mark is dark red, holds its colour, and then dries out.
#[test]
fn a_mark_holds_its_colour_and_then_dries_out() {
    for shade in 0..=255u8 {
        let [r, g, b, a] = Look::Stain.tint(1.0, 1.0, shade);
        assert!(r > g * 3.0 && r > b * 3.0, "shade {shade} is {r},{g},{b}");
        // Darker than the spray that made it -- blood soaked into
        // the ground rather than lying on top of it -- and never
        // opaque, so the grain of the floor reads through it.
        let [drop, _, _, _] = Look::Blood.tint(1.0, 1.0, shade);
        assert!(r < drop, "a mark is no darker than the drop that made it");
        assert!(a < 1.0 && a > 0.5, "a mark is {a} opaque");
    }
    assert_eq!(Look::Stain.tint(0.0, 0.0, 0)[3], 0.0, "a mark never goes");
}

#[test]
fn a_long_fight_cannot_crowd_out_the_weather() {
    // The cap is shared, and blood is the one thing here that is
    // emitted in bursts on an event a player controls.
    let chunks = ChunkManager::new(4);
    let mut particles = Particles::new();
    for _ in 0..500 {
        particles.blood(Vec3::new(0.0, 30.0, 0.0));
    }
    assert!(particles.len() <= MAX, "{} particles", particles.len());
    particles.update(&chunks, 0.016);
}

#[test]
fn blood_is_red_whatever_shade_of_it_a_drop_drew() {
    // It is a *tint on a snowflake*: the picture is very nearly
    // white, so the whole of the colour is in these numbers, and a
    // palette that let the green or the blue through would be a
    // spray of pink or mauve rather than blood.
    for shade in 0..=255u8 {
        let [r, g, b, a] = Look::Blood.tint(1.0, 1.0, shade);
        assert!(r > 0.15, "shade {shade} came out at {r} red, which is black");
        assert!(r > g * 3.0 && r > b * 3.0, "shade {shade} is {r},{g},{b}");
        assert_eq!(a, 1.0, "shade {shade} is see-through before it fades");
    }
    // ...and it is gone at the end of a life rather than blinking
    // off at full strength.
    assert_eq!(Look::Blood.tint(0.0, 0.0, 0)[3], 0.0);
}

#[test]
fn weather_stops_when_the_sky_clears() {
    let mut particles = Particles::new();
    particles.weather(0.0, Precipitation::Rain, Vec3::ZERO, Vec3::ZERO, 0.1);
    assert!(particles.is_empty(), "it rained in clear weather");
    particles.weather(1.0, Precipitation::Rain, Vec3::ZERO, Vec3::ZERO, 0.1);
    assert!(!particles.is_empty(), "a storm produced nothing");
}

/// A stone floor with a lit campfire on it at (4, 10, 4), and the
/// player standing beside it.
fn world_with_a_fire() -> (ChunkManager, Vec3) {
    let chunks = crate::logic::physics::tests::floor_with(
        4,
        4,
        primitive_shared::types::BLOCK_CAMPFIRE_LIT,
    );
    (chunks, Vec3::new(4.5, 11.0, 6.5))
}

/// Runs `fires` for `seconds` at `fps` and hands back what is alive.
fn burn(particles: &mut Particles, chunks: &ChunkManager, at: Vec3, seconds: f32, fps: f32) {
    let dt = 1.0 / fps;
    for _ in 0..(seconds * fps) as usize {
        particles.fires(chunks, at, dt);
        particles.update(chunks, dt);
    }
}

fn count(particles: &Particles, look: Look) -> usize {
    particles.live.iter().filter(|p| p.look == look).count()
}

/// **A rapid is white and a lazy reach is not.** Water at the river's
/// level running faster than a swimmer throws foam within a second, and
/// the foam goes the way the water goes; the same water running at a
/// walking pace throws none, and neither does ground with no water on it.
#[test]
fn a_rapid_throws_foam_downstream_and_a_lazy_reach_throws_none() {
    use primitive_shared::worldgen::SEA_LEVEL;
    let river = crate::logic::physics::tests::world_of(|y| match y as i32 {
        y if y < SEA_LEVEL - 3 => BLOCK_STONE,
        y if y < SEA_LEVEL => primitive_shared::types::BLOCK_WATER,
        _ => BLOCK_AIR,
    });
    let at = Vec3::new(8.0, SEA_LEVEL as f32, 8.0);
    let run = |speed: f32, chunks: &ChunkManager| {
        let mut particles = Particles::new();
        for _ in 0..60 {
            particles.rapids(chunks, at, |_, _, _| (speed, 0.0), 1.0 / 60.0);
            particles.update(chunks, 1.0 / 60.0);
        }
        particles
    };
    let rapid = run(3.0, &river);
    assert!(count(&rapid, Look::Foam) > 10, "a second over a rapid threw {} flecks of foam", count(&rapid, Look::Foam));
    let downstream = rapid.live.iter().filter(|p| p.look == Look::Foam && p.velocity.x > 0.0).count();
    assert!(downstream * 10 >= count(&rapid, Look::Foam) * 9, "the foam is not going the way the river goes");
    assert_eq!(count(&run(0.8, &river), Look::Foam), 0, "a lazy reach threw foam");
    let dry = crate::logic::physics::tests::floor_world();
    assert_eq!(count(&run(3.0, &dry), Look::Foam), 0, "dry ground threw foam");
}

#[test]
fn a_lit_fire_is_remembered_rather_than_stumbled_upon_again() {
    // **The bug this system had for its whole life.** Emission used
    // to happen only on the frames whose random sample landed on
    // the fire's own cell -- one cell in thousands -- so
    // `EMBERS_PER_SECOND = 6.0` was about one spark every twenty
    // seconds and a campfire sat there inert. The cell is kept now,
    // and the constants mean what they say.
    let (chunks, at) = world_with_a_fire();
    let mut particles = Particles::new();
    burn(&mut particles, &chunks, at, 4.0, 60.0);
    assert_eq!(
        particles.hearths.iter().map(|h| h.cell).collect::<Vec<_>>(),
        vec![(4, 10, 4)],
        "four seconds beside a campfire and it was never found"
    );
    assert!(
        count(&particles, Look::Smoke) >= 4,
        "a lit fire produced almost no smoke: {}",
        count(&particles, Look::Smoke)
    );
    assert!(
        count(&particles, Look::Ember) >= 1,
        "a lit fire threw no sparks at all"
    );
}

#[test]
fn a_fire_sparks_at_the_rate_the_constant_says() {
    // **The bug a countdown replaced.** Emission used to be a coin
    // flipped once a frame against `rate * dt`, which asks a
    // three-shift generator for a rare event at a fixed stride --
    // and it obliged: four seconds beside a campfire produced *no*
    // sparks where twelve were due, and half the smoke that was
    // asked for. Nothing about the code said so; the constants read
    // correctly and the fire simply sat there.
    //
    // Counted as emissions rather than as survivors, because how
    // many are alive also depends on how long they live.
    let (chunks, at) = world_with_a_fire();
    let mut particles = Particles::new();
    let (mut sparks, mut puffs) = (0usize, 0usize);
    let seconds = 20.0;
    let dt = 1.0 / 60.0;
    for _ in 0..(seconds / dt) as usize {
        let before = (count(&particles, Look::Ember), count(&particles, Look::Smoke));
        particles.fires(&chunks, at, dt);
        sparks += count(&particles, Look::Ember).saturating_sub(before.0);
        puffs += count(&particles, Look::Smoke).saturating_sub(before.1);
        particles.update(&chunks, dt);
    }
    let expected_sparks = (EMBERS_PER_SECOND * seconds) as usize;
    // The fire is two blocks from the player, so the distance takes
    // nothing off the rate -- but it stands in the open, and an open
    // fire's plume is deliberately taller and thinner than a roofed
    // one's (`SMOKE_OPEN_SHARE`), which is where the rest of it goes.
    let expected_puffs = (SMOKE_PER_SECOND * SMOKE_OPEN_SHARE * seconds) as usize;
    assert!(
        sparks * 4 > expected_sparks * 3 && sparks < expected_sparks * 5 / 4,
        "{sparks} sparks in {seconds}s where {expected_sparks} were asked for"
    );
    assert!(
        puffs * 4 > expected_puffs * 3 && puffs < expected_puffs * 5 / 4,
        "{puffs} puffs in {seconds}s where {expected_puffs} were asked for"
    );
}

#[test]
fn a_fire_that_goes_out_stops_smoking() {
    // The other half of remembering: a cell held after the fire in
    // it is gone would be a plume rising out of a cold ring of
    // stones, which is worse than no plume at all.
    let (chunks, at) = world_with_a_fire();
    let mut particles = Particles::new();
    burn(&mut particles, &chunks, at, 2.0, 60.0);
    assert!(!particles.hearths.is_empty(), "the fire was never found");

    let cold = crate::logic::physics::tests::floor_with(
        4,
        4,
        primitive_shared::types::BLOCK_CAMPFIRE,
    );
    particles.fires(&cold, at, 1.0 / 60.0);
    assert!(
        particles.hearths.is_empty(),
        "a fire that went out is still smoking"
    );
}

#[test]
fn a_plume_is_the_same_thickness_at_twenty_frames_a_second_as_at_sixty() {
    // Emission is a rate scaled by the frame, and a phone is where
    // that matters: the same fire on a slow device must not smoke a
    // third as much. Compared as a count of what is alive after the
    // same *time*, which is the thing an eye judges.
    let (chunks, at) = world_with_a_fire();
    let mut fast = Particles::new();
    burn(&mut fast, &chunks, at, 6.0, 60.0);
    let mut slow = Particles::new();
    burn(&mut slow, &chunks, at, 6.0, 20.0);
    let (fast, slow) = (count(&fast, Look::Smoke), count(&slow, Look::Smoke));
    assert!(
        (fast as i32 - slow as i32).abs() <= 4,
        "{fast} puffs at 60 fps against {slow} at 20"
    );
}

#[test]
fn smoke_starts_above_the_flame_and_never_covers_the_fire() {
    // Two complaints in one: a puff born inside the cell is a grey
    // blob over the fire a player is stood at feeding -- and the
    // fire is a screen you open by looking at it -- and a puff that
    // was ever opaque would be a hole in the world rather than
    // smoke. `mesh::FLAME_TOP` is 0.98 of the cell.
    let (chunks, at) = world_with_a_fire();
    let mut particles = Particles::new();
    burn(&mut particles, &chunks, at, 4.0, 60.0);
    let born_low = particles
        .live
        .iter()
        .filter(|p| p.look == Look::Smoke)
        .any(|p| p.position.y < 11.0);
    assert!(!born_low, "a puff of smoke was born inside the fire");
    for left in 0..=10 {
        let alpha = Look::Smoke.tint(1.0, left as f32 / 10.0, 0)[3];
        assert!(alpha <= 0.35, "smoke at {alpha} opacity is a wall");
    }
    assert_eq!(Look::Smoke.tint(0.0, 0.0, 0)[3], 0.0, "smoke never clears");
}

#[test]
fn no_puff_of_smoke_is_ever_inside_the_block_over_a_fire() {
    // "If a block stands above a campfire it turns black": the puffs
    // rose through it, lit by the nought inside it. A block straight
    // over the fire refuses the smoke; a ceiling three up lets it
    // rise and die under it. Every frame, not only at the end.
    use primitive_shared::types::BLOCK_PLANKS;
    for gap in [1, 3] {
        let (mut chunks, at) = world_with_a_fire();
        let pos = primitive_shared::types::ChunkPos::new(0, 0);
        let mut chunk = chunks.get(pos).unwrap().clone();
        chunk.set(4, 10 + gap, 4, BLOCK_PLANKS);
        chunks.insert(chunk);
        let mut particles = Particles::new();
        let mut seen = 0;
        for _ in 0..(8.0 * 60.0) as usize {
            particles.fires(&chunks, at, 1.0 / 60.0);
            particles.update(&chunks, 1.0 / 60.0);
            for puff in particles.live.iter().filter(|p| p.look == Look::Smoke && p.life > 0.0) {
                seen += 1;
                let top = puff.position.y + f64::from(puff.size * (1.0 + SMOKE_GROWTH));
                assert!(
                    top < f64::from((10 + gap) as f32),
                    "a puff reached {top} under a block at {} over the fire",
                    10 + gap
                );
            }
        }
        if gap == 1 {
            assert_eq!(seen, 0, "a fire with a block on it still smoked into the block");
        } else {
            assert!(seen > 0, "a fire with a ceiling three blocks up gave no smoke at all");
        }
    }
}

/// **Smoke is how one player's camp reaches another player's eye**, and
/// for the whole life of this file it could not: the look was thirty
/// blocks across and five *down*, so a hearth in a valley was invisible
/// from the down above it -- which is the one place a player stands when
/// they are looking for somewhere to go. See `FIRE_BELOW`.
#[test]
fn a_fire_in_the_valley_is_found_and_smoking_when_it_is_looked_down_on_from_a_hill() {
    let (chunks, _) = world_with_a_fire();
    // On a crown twenty-six blocks over the fire and eight out from it:
    // the old band reached five down and would have swept this circle
    // for ever without ever looking at the right height.
    let hill = Vec3::new(4.5, 36.0, 12.5);
    let mut particles = Particles::new();
    burn(&mut particles, &chunks, hill, 20.0, 60.0);
    assert_eq!(
        particles.hearths.iter().map(|h| h.cell).collect::<Vec<_>>(),
        vec![(4, 10, 4)],
        "twenty seconds looking down at a lit fire and it was never found",
    );
    assert!(
        count(&particles, Look::Smoke) > 0,
        "the fire was found from the hill and drew no smoke for the hill to see",
    );
}

/// ...and what is seen from there has to be a *column*. A plume three
/// blocks high is a smudge at forty; the open-air numbers
/// (`SMOKE_LIFE_OPEN`) are what make it a line going up.
#[test]
fn a_fire_under_the_open_sky_sends_its_smoke_higher_than_one_under_a_roof() {
    use primitive_shared::types::{ChunkPos, BLOCK_PLANKS};
    let tallest = |roof: Option<usize>| {
        let (mut chunks, at) = world_with_a_fire();
        if let Some(gap) = roof {
            let mut chunk = chunks.get(ChunkPos::new(0, 0)).unwrap().clone();
            chunk.set(4, 10 + gap, 4, BLOCK_PLANKS);
            chunks.insert(chunk);
        }
        let mut particles = Particles::new();
        let mut top = 0.0f64;
        for _ in 0..(20.0 * 60.0) as usize {
            particles.fires(&chunks, at, 1.0 / 60.0);
            particles.update(&chunks, 1.0 / 60.0);
            for puff in particles.live.iter().filter(|p| p.look == Look::Smoke) {
                top = top.max(puff.position.y - 10.0);
            }
        }
        top
    };
    let open = tallest(None);
    let roofed = tallest(Some(4));
    assert!(open > 5.0, "an open fire's plume reached {open:.1} blocks: that is a smudge, not a column");
    assert!(
        open > roofed * 1.5,
        "open sky {open:.1} blocks against a roof's {roofed:.1}: the sky buys nothing",
    );
}

#[test]
fn a_camp_of_fires_cannot_fill_the_pool_with_smoke() {
    // Smoke is the one look here that lives for seconds, so it is
    // the one that can accumulate -- and the cap is what keeps a
    // phone out of trouble. Eight fires in a row, run long enough
    // that every puff of the first second has been replaced twice.
    let mut chunks = crate::logic::physics::tests::floor_world();
    for x in 0..8 {
        let mut chunk = chunks
            .get(primitive_shared::types::ChunkPos::new(0, 0))
            .unwrap()
            .clone();
        chunk.set(x * 2, 10, 8, primitive_shared::types::BLOCK_CAMPFIRE_LIT);
        chunks.insert(chunk);
    }
    let mut particles = Particles::new();
    burn(&mut particles, &chunks, Vec3::new(8.0, 11.0, 8.0), 20.0, 60.0);
    assert!(
        count(&particles, Look::Smoke) <= SMOKE_MAX,
        "{} puffs against a cap of {SMOKE_MAX}",
        count(&particles, Look::Smoke)
    );
    assert!(particles.len() <= MAX);
}

#[test]
fn every_look_draws_something() {
    // A particle that draws no geometry is a particle that is not
    // there, which is the one bug this system can have that nothing
    // else would notice.
    let layers = FaceLayers::empty_for_test();
    for look in [
        Look::Rain,
        Look::Snow,
        Look::Splash,
        Look::Chip(BLOCK_STONE),
        Look::Chip(BLOCK_AIR),
        Look::Ember,
        Look::Blood,
        Look::Smoke,
        Look::Stain,
        Look::Cloud,
    ] {
        let mut particles = Particles::new();
        particles.emit(Particle {
            position: (Vec3::new(1.0, 2.0, 3.0)).as_dvec3(),
            velocity: Vec3::new(0.0, -8.0, 0.0),
            life: 1.0,
            total: 1.0,
            size: 0.06,
            look,
            texel: (3, 5),
            gravity: 0.0,
            drag: 1.0,
            collides: false,
        });
        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        particles.build_into(Vec3::ZERO, Vec3::X, Vec3::Y, &layers, &LightMap::new(), &mut vertices, &mut indices);
        assert_eq!(vertices.len(), 4, "{look:?} drew no quad");
        assert_eq!(indices.len(), 12, "{look:?} is missing a winding");
    }
}

/// A drop of blood is drawn in front of the wolf it came off, not in
/// the sky above it.
///
/// **Reported by a player as blood and sparks high in the sky with
/// nothing there to bleed.** The particles were uploaded in world
/// coordinates while `view_proj` had been rebuilt around the frame's
/// render origin, which from the first frame of a world is the
/// player's own floored position -- so every particle was drawn that
/// position further on: the player's altitude straight up, and their
/// x and z across. Every check that looked at the particles
/// themselves passed, because their positions were right; only the
/// space they were handed to the card in was wrong.
///
/// So this goes through the matrix the renderer actually builds
/// (`Camera::view_proj_about(render_origin)`, with `camera_pos`
/// relative to the same origin) and compares where the drop lands on
/// the screen with where the blow was in the world. The player is put
/// well away from the middle of the map, where the old fault drew
/// the drop hundreds of blocks off, and the settings are the player's
/// own (fov 95).
#[test]
fn a_drop_of_blood_is_drawn_where_the_blow_landed_wherever_the_render_origin_stands() {
    use crate::engine::camera::Camera;

    let layers = FaceLayers::empty_for_test();
    let mut camera = Camera::new((Vec3::new(301.5, 72.6, -455.5)).as_dvec3(), 16.0 / 9.0);
    camera.fov_y_radians = 95f32.to_radians();
    camera.yaw = -std::f32::consts::FRAC_PI_2;
    camera.pitch = -0.2;
    // What `render_origin_for` makes of a player this far from zero:
    // their own position, floored.
    let origin = camera.position.floor();
    // A wolf's chest two blocks ahead and a little below the eye.
    let struck = camera.position.as_vec3() + Vec3::new(0.0, -0.6, -2.0);

    let mut particles = Particles::new();
    particles.blood(struck);
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    let (right, up) = billboard_axes(&camera);
    particles.build_into(
        origin.as_vec3(),
        right,
        up,
        &layers,
        &LightMap::new(),
        &mut vertices,
        &mut indices,
    );
    assert_eq!(vertices.len(), BLOOD_DROPS * 4);

    // The globals exactly as `Renderer::render` fills them.
    let view_proj = camera.view_proj_about(origin.as_vec3());
    let camera_pos = camera.position - origin;
    // ...and the world as a camera with no origin at all sees it,
    // which at a few hundred blocks out an `f32` still holds to well
    // under a pixel.
    let truth = camera.view_proj_about(Vec3::ZERO) * struck.extend(1.0);
    let truth = truth.truncate() / truth.w;

    for quad in vertices.chunks_exact(4) {
        // A drop just born is at full size and its quad is centred
        // on it, so the mean of the corners is the drop.
        let centre = quad
            .iter()
            .map(|v| Vec3::from_array(v.position))
            .sum::<Vec3>()
            / 4.0;
        // `particles.wgsl`, `vs_main`: one multiply.
        let clip = view_proj * centre.extend(1.0);
        assert!(clip.w > 0.0, "a drop of blood is behind the player");
        let ndc = clip.truncate() / clip.w;
        assert!(
            ndc.x.abs() < 1.0 && ndc.y.abs() < 1.0,
            "a drop of blood struck in front of the player is off the screen at {ndc}",
        );
        assert!(
            (ndc - truth).truncate().length() < 1e-3,
            "a drop of blood is drawn at {ndc} on the screen, and the blow landed at {truth}",
        );
        // The fog is measured in the same space, as `view_distance`.
        let seen_at = (centre - camera_pos.as_vec3()).length();
        let really = (struck - camera.position.as_vec3()).length();
        assert!(
            (seen_at - really).abs() < 1e-3,
            "the fog puts a drop {really} blocks away at {seen_at}",
        );
    }
}

/// Nothing outlives its own life, and nothing climbs further than it
/// was thrown -- through hitches as well as smooth frames.
///
/// Written while hunting the blood in the sky, to rule out the
/// integration as the cause: a long frame launching a drop, a
/// buoyant spark with no ceiling, a stain that forgot to die. None
/// of them was it (see the test above for what was), and this keeps
/// them from becoming it. Every emitter in the pool runs together
/// over a stone floor at y=10 with a fire on it, frames alternate
/// between a sixtieth of a second and stalls of half a second and
/// three seconds, and the ceilings are what each look's own launch
/// numbers allow -- with room to spare, and far below the seventy
/// blocks the reported fault drew blood at.
#[test]
fn no_particle_outlives_its_life_or_climbs_higher_than_it_was_thrown() {
    let (chunks, at) = world_with_a_fire();
    let mut particles = Particles::new();
    let frames = [1.0 / 60.0, 1.0 / 60.0, 0.5, 1.0 / 144.0, 3.0, 1.0 / 30.0];
    // The highest anything of each look can honestly be. Blood is
    // thrown from 11.3 at 2.6 up against 14 down; chips leave the
    // cell above the floor at 4.5 against 16; a spark starts at
    // 10.45 and rises for at most 1.4 s; smoke starts at 11.06 and
    // rises for at most 3.6 s; weather starts `CEILING` over the
    // player and only falls.
    let ceiling = |look: Look| match look {
        Look::Blood => 11.3 + 1.0,
        // A drop may come down on the fire's own cell rather than
        // on the floor, so the top of a whole block standing on it.
        Look::Stain => 11.0 + STAIN_LIFT + 0.5,
        Look::Chip(_) => 12.0 + 1.5,
        Look::Ember => 10.45 + 1.8 * 1.4 + 0.6 * 1.4 * 1.4 + 1.0,
        Look::Smoke => 11.06 + 0.16 + 1.2 * 3.6 + 0.225 * 3.6 * 3.6 + 1.0,
        // Grit starts where the rain does and is blown sideways
        // rather than upward, so it shares the ceiling.
        Look::Rain | Look::Snow | Look::Splash | Look::Dust => at.y + CEILING + 1.0,
        // There is no water in this world; a cloud would be where a drop
        // went in, which is no higher than the drop.
        Look::Cloud => 11.3 + 1.0,
        // There is no river in this world either.
        Look::Foam => at.y + 1.0,
    };
    for frame in 0..1_200 {
        let dt = frames[frame % frames.len()];
        if frame % 20 == 0 {
            particles.blood(Vec3::new(4.5, 11.3, 6.5));
            particles.block_broken((6, 10, 6), BLOCK_STONE);
        }
        particles.weather(
            0.3,
            if frame % 400 > 200 { Precipitation::Snow } else { Precipitation::Rain },
            at,
            Vec3::new(2.5, 0.0, 0.0),
            dt,
        );
        particles.fires(&chunks, at, dt);
        particles.update(&chunks, dt);
        for particle in &particles.live {
            assert!(
                particle.position.is_finite() && particle.velocity.is_finite(),
                "a {:?} has gone to {} after a {dt}s frame",
                particle.look,
                particle.position,
            );
            assert!(
                particle.position.y <= f64::from(ceiling(particle.look)),
                "a {:?} climbed to y={} after a {dt}s frame",
                particle.look,
                particle.position.y,
            );
            assert!(
                particle.life <= particle.total,
                "a {:?} has more life left than it started with",
                particle.look,
            );
        }
    }
    // ...and once nothing is emitting, everything goes -- stains
    // last, and they are the longest-lived thing in the pool.
    for _ in 0..((STAIN_LIFE.1 + 1.0) * 60.0) as usize {
        particles.update(&chunks, 1.0 / 60.0);
    }
    assert!(
        particles.is_empty(),
        "{} particles outlived the longest life anything is given",
        particles.len(),
    );
}

/// **Every kind of particle is drawn on the pixel of the point it is at,
/// and faces the camera it is drawn for** -- through the matrix the frame
/// builds, from render origins that are not the camera's block, with the
/// axes the frame passes (`billboard_axes`).
///
/// The truth each one is measured against is the terrain's: a block face at
/// that point, as `GraphicsState::set_chunk_mesh` hands one to the card --
/// the vertex measured from its chunk's corner, the instance offset from
/// that corner to the origin. That is the pixel the ground a drop lands on
/// is drawn at, so a particle that disagrees with it is a drop beside its
/// own stain. Every emitter the pool has, a drip as well as a burst, and
/// every look, from four cameras including one looking all but straight
/// down. Every quad but a mark on the floor and a streak of rain is checked
/// square to the view: with the world's up for an axis, a chip broken at the
/// player's feet was a hairline seen edge-on.
#[test]
fn every_particle_is_drawn_on_its_own_pixel_and_faces_the_camera_wherever_the_origin_stands() {
    use crate::engine::camera::Camera;
    use primitive_shared::types::CHUNK_SIZE_X;

    let layers = FaceLayers::empty_for_test();
    let light = LightMap::new();
    let eye = Vec3::new(301.5, 72.6, -455.5);
    let (width, height) = (1280.0f32, 720.0f32);
    let pixel = |clip: glam::Vec4| {
        glam::Vec2::new((clip.x / clip.w * 0.5 + 0.5) * width, (0.5 - clip.y / clip.w * 0.5) * height)
    };
    let origins = [
        eye.floor(),
        eye.floor() + Vec3::new(-63.0, 20.0, 41.0),
        Vec3::new(256.0, 64.0, -512.0),
        Vec3::ZERO,
    ];
    let cameras = [
        (-std::f32::consts::FRAC_PI_2, -0.2),
        (0.7, -1.3),
        (2.5, 0.9),
        (4.0, -1.55),
    ];
    let mut checked = 0;
    for origin in origins {
        for (yaw, pitch) in cameras {
            let mut camera = Camera::new(eye.as_dvec3(), width / height);
            camera.fov_y_radians = 95f32.to_radians();
            camera.yaw = yaw;
            camera.pitch = pitch;
            let ahead = eye + camera.forward() * 3.0;

            let mut particles = Particles::new();
            particles.spray(ahead, BLOOD_DROPS);
            particles.spray(ahead, 1);
            particles.block_broken(
                (ahead.x.floor() as i32, ahead.y.floor() as i32, ahead.z.floor() as i32),
                BLOCK_STONE,
            );
            particles.ember(ahead);
            particles.smoke_under(ahead - Vec3::Y * SMOKE_BIRTH_HEIGHT, f32::INFINITY, true);
            particles.weather(1.0, Precipitation::Rain, ahead - Vec3::Y * CEILING, Vec3::ZERO, 0.1);
            particles.weather(1.0, Precipitation::Snow, ahead - Vec3::Y * CEILING, Vec3::ZERO, 0.1);
            for look in [Look::Splash, Look::Stain, Look::Cloud] {
                particles.emit(Particle {
                    position: ahead.as_dvec3(),
                    velocity: Vec3::new(0.0, -3.0, 0.0),
                    life: 1.0,
                    total: 1.0,
                    size: 0.06,
                    look,
                    texel: (1, 40),
                    gravity: 0.0,
                    drag: 1.0,
                    collides: false,
                });
            }

            let (right, up) = billboard_axes(&camera);
            let (mut vertices, mut indices) = (Vec::new(), Vec::new());
            particles.build_into(origin, right, up, &layers, &light, &mut vertices, &mut indices);
            assert_eq!(vertices.len(), particles.len() * 4);
            let view_proj = camera.view_proj_about(origin);

            for (particle, quad) in particles.live.iter().zip(vertices.chunks_exact(4)) {
                let chunk = CHUNK_SIZE_X as f32;
                let corner = (particle.position.as_vec3() / chunk).floor() * chunk;
                let truth = view_proj * ((particle.position.as_vec3() - corner) + (corner - origin)).extend(1.0);
                if truth.w <= 0.05 {
                    continue;
                }
                let corners: Vec<Vec3> = quad.iter().map(|v| Vec3::from_array(v.position)).collect();
                let centre = corners.iter().copied().sum::<Vec3>() / 4.0;
                let off = (pixel(view_proj * centre.extend(1.0)) - pixel(truth)).length();
                assert!(
                    off < 0.5,
                    "a {:?} at {} is drawn {off} pixels from its place (origin {origin}, yaw {yaw}, pitch {pitch})",
                    particle.look,
                    particle.position,
                );
                if !matches!(particle.look, Look::Stain | Look::Rain) {
                    let normal = (corners[1] - corners[0]).cross(corners[2] - corners[1]).normalize_or_zero();
                    let facing = normal.dot(camera.forward()).abs();
                    assert!(
                        facing > 0.999,
                        "a {:?} is turned {:.0} degrees away from a camera at pitch {pitch}",
                        particle.look,
                        facing.clamp(-1.0, 1.0).acos().to_degrees(),
                    );
                }
                checked += 1;
            }
        }
    }
    assert!(checked > 100, "only {checked} particles were in front of a camera to check");
}

/// **Blood in water clouds and is gone; it does not fall like a drop in
/// air.**
///
/// "кровь должно растворятся под водой": a drop in a lake was the same
/// drop falling at the same speed as in the air, and it left its mark on
/// the bed. The same blow struck under the surface and in the air above it,
/// stepped the same way: the one in the air falls over a block in half a
/// second; the one in the water is a cloud from its first frame, barely
/// moves, leaves no mark and is gone inside `CLOUD_LIFE`.
#[test]
fn a_drop_of_blood_born_in_water_clouds_fades_quickly_and_never_falls_like_one_in_air() {
    use primitive_shared::types::BLOCK_WATER;
    let lake = crate::logic::physics::tests::world_of(|y| match y {
        0..=9 => BLOCK_STONE,
        10..=13 => BLOCK_WATER,
        _ => BLOCK_AIR,
    });
    let under = Vec3::new(4.5, 12.5, 4.5);
    let over = Vec3::new(4.5, 30.5, 4.5);
    let (mut in_water, mut in_air) = (Particles::new(), Particles::new());
    in_water.blood(under);
    in_air.blood(over);
    let dt = 1.0 / 60.0;
    in_water.update(&lake, dt);
    in_air.update(&lake, dt);
    assert!(
        in_water.live.iter().all(|p| p.look == Look::Cloud),
        "a drop born under water is still a drop: {:?}",
        in_water.live.iter().map(|p| p.look).collect::<Vec<_>>(),
    );
    for _ in 0..30 {
        in_water.update(&lake, dt);
        in_air.update(&lake, dt);
    }
    let (low, high) = in_water
        .live
        .iter()
        .fold((f32::MAX, f32::MIN), |(l, h), p| (l.min(p.position.y as f32), h.max(p.position.y as f32)));
    assert!(
        low > under.y - 0.2 && high < under.y + 0.2,
        "blood in water moved from {} to between {low} and {high} in half a second",
        under.y,
    );
    let fallen = in_air.live.iter().map(|p| p.position.y as f32).fold(f32::MAX, f32::min);
    assert!(fallen < over.y - 1.0, "blood in the air did not fall (lowest {fallen})");

    for _ in 0..((CLOUD_LIFE * 60.0) as usize) {
        in_water.update(&lake, dt);
        assert!(in_water.live.iter().all(|p| p.look != Look::Stain), "blood left a mark on a lake bed");
    }
    assert!(in_water.is_empty(), "{} clouds outlived their second", in_water.len());

    // ...and it is a thin red cloud, not a speck.
    for shade in 0..BLOOD.len() as u8 {
        let [r, g, b, a] = Look::Cloud.tint(1.0, 1.0, shade);
        assert!(r > g * 3.0 && r > b * 3.0, "a cloud of shade {shade} is {r},{g},{b}");
        assert!(a <= CLOUD_ALPHA && a > 0.0, "a cloud is {a} opaque");
    }
    assert_eq!(Look::Cloud.tint(0.0, 0.0, 0)[3], 0.0, "a cloud never clears");
}

/// A mark on the ground that water comes over goes the way a drop in water
/// does: a cloud, and then nothing -- not a stain lying on a flooded floor.
#[test]
fn a_mark_on_the_ground_that_water_covers_clouds_and_goes() {
    use primitive_shared::types::BLOCK_WATER;
    let dry = world_with_floor();
    let flooded = crate::logic::physics::tests::world_of(|y| match y {
        0..=9 => BLOCK_STONE,
        10..=12 => BLOCK_WATER,
        _ => BLOCK_AIR,
    });
    let mut particles = Particles::new();
    particles.blood(Vec3::new(4.0, 11.3, 4.0));
    for _ in 0..120 {
        particles.update(&dry, 1.0 / 60.0);
    }
    assert!(particles.live.iter().any(|p| p.look == Look::Stain), "the blow left no mark to flood");

    particles.update(&flooded, 1.0 / 60.0);
    assert!(
        particles.live.iter().all(|p| p.look == Look::Cloud),
        "a mark under water is still a mark: {:?}",
        particles.live.iter().map(|p| p.look).collect::<Vec<_>>(),
    );
    for _ in 0..((CLOUD_LIFE * 60.0) as usize + 2) {
        particles.update(&flooded, 1.0 / 60.0);
    }
    assert!(particles.is_empty(), "{} particles outlived the flood", particles.len());
}

/// **Blood lies on the ground that is drawn, whatever grows on it**: "кровь
/// летает в воздухе, если под ней трава или ещё что-то".
///
/// Every generated slope is lipped (`dig::lowered`, `worldgen::lips`): a
/// turf block with a quarter or more bitten off its top, the meadow drawn
/// on what is left and the grass, the flowers and the snow let down onto it
/// (`types::rest_drop`). A mark laid on the *cell's* roof hung a quarter of a
/// block over that grass. Here a burst falls on every kind of ground a
/// player bleeds on -- a lip with a tuft on it, a flower, a snow layer, a
/// slab -- and every mark must lie on the top a body would stand on, and no
/// drop may still be in the air when the burst is over.
#[test]
fn blood_lies_on_the_ground_under_grass_on_a_lip_a_layer_and_a_slab() {
    use primitive_shared::types::{with_layers, BlockId, BLOCK_GRASS, BLOCK_POPPY, BLOCK_SNOW, BLOCK_TALL_GRASS, BLOCK_TILE_SLAB};
    let lip = primitive_shared::dig::lowered(BLOCK_GRASS, 3);
    let cases: [(&str, BlockId, BlockId); 6] = [
        ("a turf lip", lip, BLOCK_AIR),
        ("tall grass on a turf lip", lip, BLOCK_TALL_GRASS),
        ("a poppy on a turf lip", lip, BLOCK_POPPY),
        ("tall grass on turf", BLOCK_GRASS, BLOCK_TALL_GRASS),
        ("two layers of snow", with_layers(BLOCK_SNOW, 2), BLOCK_AIR),
        ("a slab", BLOCK_TILE_SLAB, BLOCK_AIR),
    ];
    let mut wrong = Vec::new();
    for (what, ground, over) in cases {
        let chunks = crate::logic::physics::tests::world_of(|y| match y {
            0..=9 => BLOCK_STONE,
            10 => ground,
            11 => over,
            _ => BLOCK_AIR,
        });
        // The top a body stands on in the middle of the cell: the collider's.
        let top = crate::logic::physics::ground_under(&chunks, Vec3::new(4.4, 9.0, 4.4), Vec3::new(4.6, 12.0, 4.6)).unwrap_or(10.0);
        let mut particles = Particles::new();
        for _ in 0..4 {
            particles.spray(Vec3::new(4.5, 12.3, 4.5), BLOOD_DROPS);
            for _ in 0..90 {
                particles.update(&chunks, 1.0 / 60.0);
            }
        }
        let marks: Vec<f64> = particles.live.iter().filter(|p| p.look == Look::Stain).map(|p| p.position.y).collect();
        if marks.is_empty() {
            wrong.push(format!("{what}: no mark at all"));
        }
        for y in marks {
            if (y - f64::from(top + STAIN_LIFT)).abs() > 1e-3 {
                wrong.push(format!("{what}: a mark at {y:.3} over ground at {top:.3}"));
                break;
            }
        }
        if particles.live.iter().any(|p| p.look == Look::Blood) {
            wrong.push(format!("{what}: a drop still in the air"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// **"Частицы: меньше и мельче; от маленького пучка травы слишком много."**
/// A tuft throws a pinch, fewer than a block's handful and smaller, and a
/// block's handful is smaller than the twelve it was.
#[test]
fn a_tuft_throws_a_pinch_of_chips_and_a_block_a_small_handful() {
    let mut block = Particles::new();
    block.block_broken((3, 30, 4), BLOCK_STONE);
    let mut tuft = Particles::new();
    tuft.block_broken((3, 30, 4), primitive_shared::types::BLOCK_TALL_GRASS);
    assert!(block.len() < 12, "a block threw {} chips", block.len());
    assert!(tuft.len() * 2 < block.len(), "a tuft threw {} chips against a block's {}", tuft.len(), block.len());
    let biggest = |p: &Particles| p.live.iter().map(|c| c.size).fold(0.0f32, f32::max);
    assert!(biggest(&tuft) < biggest(&block) + 1e-6 && biggest(&block) <= CHIP_SIZE.1);
}

/// **"Некоторые частицы видны только тонкой полоской с краю."** A chip wore
/// its texel's whole square, and a pixel on the quad's rim read past the
/// square's edge into the next texel: a chip of an empty texel of a tuft
/// was a thin slice of its neighbour. Every corner of a chip now reads one
/// point, the middle of its texel.
#[test]
fn a_chip_reads_one_point_of_its_texel_and_never_its_neighbours() {
    let mut particles = Particles::new();
    particles.block_broken((3, 30, 4), primitive_shared::types::BLOCK_TALL_GRASS);
    let layers = FaceLayers::empty_for_test();
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    particles.build_into(Vec3::ZERO, Vec3::X, Vec3::Y, &layers, &LightMap::new(), &mut vertices, &mut indices);
    assert!(!vertices.is_empty());
    for (chip, quad) in particles.live.iter().zip(vertices.chunks(4)) {
        let middle = [(chip.texel.0 as f32 + 0.5) / 16.0, (chip.texel.1 as f32 + 0.5) / 16.0];
        for corner in quad {
            assert!(
                (corner.uv[0] - middle[0]).abs() < 1e-6 && (corner.uv[1] - middle[1]).abs() < 1e-6,
                "a chip of texel {:?} reads {:?}",
                chip.texel,
                corner.uv
            );
        }
    }
}

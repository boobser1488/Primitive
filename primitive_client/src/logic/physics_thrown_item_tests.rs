use super::*;
use primitive_server::logic::items::{Items, ITEM_SIZE};
use primitive_server::logic::world::World;
use primitive_shared::types::{
    Chunk, ChunkPos, BLOCK_AIR, BLOCK_STONE, CHUNK_SIZE_Y, CHUNK_VOLUME,
};

/// How much of the frame a player gives up to look at something
/// without taking their eyes off where they are going.
///
/// A quarter of the field of view, and a *fraction* rather than an
/// angle on purpose: what counts as a glance is decided by how much
/// the player can see, so the same test means the same thing at
/// every setting between the 30 and the 120 the slider allows. An
/// angle written here would silently become a different demand the
/// day the default changed.
const GLANCE: f32 = 0.25;

/// Stone to y = 9, so the floor a thrower stands on is y = 10, in
/// the nine chunks around the origin.
fn floor_world() -> World {
    let world = World::new(1, 256);
    let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
    for y in 0..CHUNK_SIZE_Y.min(10) {
        for z in 0..16 {
            for x in 0..16 {
                blocks[Chunk::index(x, y, z)] = BLOCK_STONE;
            }
        }
    }
    for cx in -1..=1 {
        for cz in -1..=1 {
            world.insert(Chunk {
                pos: ChunkPos::new(cx, cz),
                blocks: blocks.clone(),
            });
        }
    }
    world
}

/// Throws a stack the way the server does when a player flicks one
/// out of the bar, and runs it until it stops moving.
///
/// The spawn point and the direction are copied from `handle_drop`
/// rather than approximated: eye height, four tenths of a block
/// along the look, and the look itself as the throw direction.
fn throw_from(feet: Vec3, pitch: f32) -> Vec3 {
    let world = floor_world();
    // Yaw zero, which is +X in the basis both the server's throw and
    // the client's camera use.
    let look = (pitch.cos(), pitch.sin(), 0.0);
    let mut items = Items::new();
    assert!(
        items.spawn(
            BLOCK_STONE,
            1,
            (
                f64::from(feet.x + look.0 * 0.4),
                f64::from(feet.y + EYE_HEIGHT + look.1 * 0.4),
                f64::from(feet.z + look.2 * 0.4),
            ),
            look,
            None,
            std::time::Instant::now(),
        ),
        "the world refused the drop"
    );
    // Twenty ticks a second, which is what the server runs at, and
    // long enough for a lob to land and stop bouncing.
    for _ in 0..200 {
        items.step(&world, 1.0 / 20.0, std::time::Instant::now());
    }
    let item = items.iter().next().expect("the drop vanished");
    Vec3::new(item.position.0 as f32, item.position.1 as f32, item.position.2 as f32)
}

/// Whether a world-space point is inside the frame, using the same
/// matrix the renderer builds.
fn on_screen(eye: Vec3, pitch: f32, point: Vec3) -> bool {
    let settings = crate::settings::ClientSettings::default();
    let mut camera = crate::engine::camera::Camera::new(eye.as_dvec3(), 16.0 / 9.0);
    camera.fov_y_radians = settings.fov_degrees.to_radians();
    camera.yaw = 0.0;
    camera.pitch = pitch;
    let clip = camera.view_proj_about(Vec3::ZERO)
        * glam::Vec4::new(point.x, point.y, point.z, 1.0);
    clip.w > 0.0
        && (clip.y / clip.w).abs() <= 1.0
        && (clip.x / clip.w).abs() <= 1.0
}

#[test]
fn a_stack_thrown_at_the_horizon_lands_where_a_glance_finds_it() {
    // **"Выкидываю предметы -- их не видно."** A drop was losing its
    // horizontal speed to a friction that ran every tick, flight
    // included, so it arrived with eighteen per cent of the speed it
    // left with and came down at the thrower's feet -- 57 degrees
    // below the horizon, past the bottom edge of the frame, in the
    // strip of screen the hand is drawn over.
    //
    // Stated as what the player sees rather than as how far it
    // travelled: a distance would have to be re-derived every time
    // the throw, the tick rate or the field of view moved, and the
    // thing that was actually wrong is that the item was off screen.
    let feet = Vec3::new(8.5, 10.0, 8.5);
    let eye = feet + Vec3::new(0.0, EYE_HEIGHT, 0.0);
    let settings = crate::settings::ClientSettings::default();
    let glance = -settings.fov_degrees.to_radians() * GLANCE;

    let at = throw_from(feet, 0.0);
    assert!(
        at.x > feet.x,
        "the throw went nowhere: landed at {at:?} from {feet:?}"
    );

    // The whole cube, not a sliver of its top edge at the very
    // bottom of the screen. Half of it showing is what the old
    // behaviour already managed at the widest setting, and it is
    // not what anybody means by seeing where their things went.
    let half = ITEM_SIZE / 2.0;
    for (corner, side) in [
        (at + Vec3::new(0.0, half, 0.0), "top"),
        (at - Vec3::new(0.0, half, 0.0), "bottom"),
    ] {
        assert!(
            on_screen(eye, glance, corner),
            "the {side} of a thrown stack was off screen at a glance: \
             it landed at {at:?}, {:.2} blocks ahead and {:.1} degrees \
             below the horizon, with a {} degree field of view",
            at.x - feet.x,
            (eye.y - at.y).atan2(at.x - feet.x).to_degrees(),
            settings.fov_degrees,
        );
    }
}

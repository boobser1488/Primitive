use super::*;

// What a cell lets through, for three stand-ins. The numbers are the ones
// the game this was written for gives air, stone and a leaf; the walk
// does not care what they are called.
const AIR: f32 = 1.0;
const STONE: f32 = 0.0;
const LEAVES: f32 = 0.4;

/// A clear evening: the sun a little over the horizon to the east, nothing
/// in the air.
fn evening() -> Conditions {
    Conditions {
        sun_toward: Vec3::new(1.0, 0.2, 0.25).normalize(),
        sun_elevation: 0.2,
        moon_toward: Vec3::new(-1.0, -0.2, 0.25).normalize(),
        moonlight: 0.0,
        overcast: 0.0,
        rain: 0.0,
        air_clear: 1.0,
        underground: 0.0,
        underwater: false,
    }
}

const EYE: DVec3 = DVec3::new(0.5, 70.6, 0.5);

/// Open ground: air everywhere above the floor at 64.
fn open(_x: i32, y: i32, _z: i32) -> Option<f32> {
    Some(if y < 64 { STONE } else { AIR })
}

/// A camera at the origin looking along `forward`, as the renderer builds
/// one: a right-handed view and a perspective with the near plane at a
/// tenth of a block.
fn view_proj(forward: Vec3) -> Mat4 {
    Mat4::perspective_rh(70f32.to_radians(), 16.0 / 9.0, 0.1, 1000.0) * Mat4::look_to_rh(Vec3::ZERO, forward, Vec3::Y)
}

/// **A wall between the eye and the sun puts the flare and the glare out;
/// the same sun in the open draws both.** The bug this is written against is
/// the one that makes a lens flare read as a sticker: ghosts shining across
/// the frame from a sun that has gone behind a hill.
#[test]
fn a_sun_behind_a_wall_flares_nothing_and_one_in_the_open_flares() {
    let sky = evening();
    let clear = seen_through(EYE, sky.sun_toward, 192.0, 384, open);
    assert!(clear > 0.99, "an open sky hid {:.2} of the sun", 1.0 - clear);
    // A stone wall six blocks east, from the floor to well over the sun's line.
    let walled = |x: i32, y: i32, z: i32| if x == 6 && (-8..=8).contains(&z) && y < 90 { Some(STONE) } else { open(x, y, z) };
    let hidden = seen_through(EYE, sky.sun_toward, 192.0, 384, walled);
    assert_eq!(hidden, 0.0, "a wall let {hidden:.2} of the sun through");

    let shown = effects(SunEffects::Rays, &sky, clear, 0.0);
    let gone = effects(SunEffects::Rays, &sky, hidden, 0.0);
    assert!(shown.flare > 0.5 && shown.glare.max_element() > 0.1, "an open evening sun drew {shown:?}");
    assert_eq!(gone.flare, 0.0, "the ghosts shone through a wall");
    assert_eq!(gone.glare, Vec3::ZERO, "the glare shone through a wall");
    // ...and nothing of either reaches the frame.
    let looking = view_proj(sky.sun_toward);
    let frame = gone.frame(looking, 16.0 / 9.0, 720.0).expect("the shafts still come past the wall's edge");
    assert!(!frame.sprites && !frame.ghosts, "a covered sun still asked for the glare's draw: {frame:?}");
    let frame = shown.frame(looking, 16.0 / 9.0, 720.0).expect("an open sun in the middle of the frame");
    assert!(frame.sprites && frame.ghosts, "an open sun in view drew no flare: {frame:?}");
}

/// **A sun in a crown glints; it does not blink.** Leaves are a lattice
/// with sky in it, and a flare that went fully out behind one leaf and fully
/// on in the next gap would strobe as the crown sways.
#[test]
fn a_sun_behind_leaves_is_dimmed_rather_than_put_out() {
    let sky = evening();
    let one_leaf = |x: i32, y: i32, z: i32| if x == 4 && (-8..=8).contains(&z) && y < 90 { Some(LEAVES) } else { open(x, y, z) };
    let through = seen_through(EYE, sky.sun_toward, 192.0, 384, one_leaf);
    assert!((0.2..0.8).contains(&through), "one thickness of leaves left {through:.2} of the sun");
    let crown = |x: i32, y: i32, z: i32| if (4..9).contains(&x) && (-8..=8).contains(&z) && y < 90 { Some(LEAVES) } else { open(x, y, z) };
    let deep = seen_through(EYE, sky.sun_toward, 192.0, 384, crown);
    assert!(deep < through * 0.2, "five blocks of crown ({deep:.3}) hid little more than one ({through:.3})");
}

/// **Going behind a trunk dims over a few frames, and coming out does
/// too** -- quickly enough to be done within a fifth of a second.
#[test]
fn the_sight_of_the_sun_eases_rather_than_steps() {
    let mut sight = Sight::default();
    let first = sight.follow(1.0, 1.0 / 60.0);
    assert!(first > 0.0 && first < 0.5, "the first frame jumped to {first}");
    for _ in 0..12 {
        sight.follow(1.0, 1.0 / 60.0);
    }
    assert!(sight.follow(1.0, 1.0 / 60.0) > 0.9, "a fifth of a second was not enough to come out");
    let behind = sight.follow(0.0, 1.0 / 60.0);
    assert!(behind > 0.5, "one frame behind a trunk put it out at once: {behind}");
}

/// **Nothing under water, in rain, in a mist, or underground for the
/// shafts; and at night the moon gets a faint glare and never a ghost or a
/// shaft.**
#[test]
fn the_effects_go_out_where_the_sun_is_not_the_brightest_thing_in_view() {
    let clear = effects(SunEffects::Rays, &evening(), 1.0, 1.0);
    let under = Conditions { underwater: true, ..evening() };
    assert_eq!(effects(SunEffects::Rays, &under, 1.0, 1.0), SunFx::default(), "under water");
    let rain = Conditions { rain: 1.0, overcast: 1.0, ..evening() };
    assert_eq!(effects(SunEffects::Rays, &rain, 1.0, 1.0).glare, Vec3::ZERO, "in rain");
    let mist = Conditions { air_clear: 0.15, ..evening() };
    let misted = effects(SunEffects::Rays, &mist, 1.0, 1.0);
    assert!(misted.glare == Vec3::ZERO && misted.flare == 0.0 && misted.rays == 0.0, "in a thick mist: {misted:?}");
    let cave = Conditions { underground: 1.0, ..evening() };
    assert_eq!(effects(SunEffects::Rays, &cave, 1.0, 1.0).rays, 0.0, "shafts deep underground");
    assert!(clear.rays > 0.0, "no shafts on a clear evening");

    let night = Conditions { sun_elevation: -0.5, moonlight: 1.0, ..evening() };
    let moon = effects(SunEffects::Rays, &night, 0.0, 1.0);
    assert!(moon.glare.max_element() > 0.0, "a full moon in the open has no glare at all");
    assert!(moon.glare.max_element() < clear.glare.max_element() * 0.5, "the moon glares like the sun: {moon:?}");
    assert_eq!((moon.flare, moon.rays), (0.0, 0.0), "the moon threw ghosts or shafts");
    assert!(moon.glare.z > moon.glare.x, "the moon's glare is not cold: {:?}", moon.glare);
}

/// **A low sun glares warmer and wider than a high one** -- the owner's
/// "сильнее у горизонта на закате/рассвете, тёплого цвета".
#[test]
fn a_low_sun_glares_warmer_and_stronger_than_a_high_one() {
    let low = effects(SunEffects::Glare, &evening(), 1.0, 0.0);
    let noon = effects(SunEffects::Glare, &Conditions { sun_elevation: 0.95, ..evening() }, 1.0, 0.0);
    assert!(low.glare.length() > noon.glare.length() * 1.25, "low {:?} against noon {:?}", low.glare, noon.glare);
    assert!(low.glare.z / low.glare.x < noon.glare.z / noon.glare.x * 0.6, "the low sun's glare is not warmer");
    assert!(low.reach > noon.reach, "the low sun's glare does not reach further");
}

/// **Each step draws what the one below it drew and one thing more**, and
/// the Glare step draws neither ghosts nor shafts.
#[test]
fn each_step_adds_exactly_one_effect() {
    let sky = evening();
    let at = |level| effects(level, &sky, 1.0, 0.0);
    assert_eq!(at(SunEffects::Off), SunFx::default());
    let glare = at(SunEffects::Glare);
    assert!(glare.glare.max_element() > 0.0 && glare.flare == 0.0 && glare.rays == 0.0, "{glare:?}");
    let flare = at(SunEffects::Flare);
    assert!(flare.flare > 0.0 && flare.rays == 0.0, "{flare:?}");
    assert!(at(SunEffects::Rays).rays > 0.0);
}

/// **The ghosts only while the sun is in the frame; the glare and the
/// shafts a little past its edge; nothing at all behind the eye.**
#[test]
fn the_ghosts_need_the_sun_in_the_frame() {
    let sky = evening();
    let fx = effects(SunEffects::Rays, &sky, 1.0, 0.0);
    let aspect = 16.0 / 9.0;
    let in_view = fx.frame(view_proj(sky.sun_toward), aspect, 720.0).expect("sun ahead");
    assert!(in_view.ghosts && in_view.rays);
    // Turned seventy-five degrees away: the sun is past the frame's edge
    // (the frame is fifty-one degrees each side of the middle at 16:9).
    let away = Mat4::from_rotation_y(75f32.to_radians()).transform_vector3(sky.sun_toward);
    let beside = fx.frame(view_proj(away), aspect, 720.0);
    assert!(beside.is_none_or(|frame| !frame.ghosts), "ghosts from a sun outside the frame: {beside:?}");
    assert!(fx.frame(view_proj(-sky.sun_toward), aspect, 720.0).is_none(), "the sun behind the eye drew something");
}

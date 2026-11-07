use super::*;

const DAY_SECONDS: f32 = 900.0;

fn sun_at(time_of_day: f32) -> Vec3 {
    crate::engine::sky::Sky::new(time_of_day, DAY_SECONDS).sun_direction()
}

/// Where a frame-relative point lands on the map, in texels.
fn texel_of(view: &LightView, relative: Vec3) -> glam::Vec2 {
    (view.project(relative).truncate() * 0.5 + 0.5) * RESOLUTION as f32
}

/// How far apart two points sit *inside* their texels, measured round
/// the texel so 0.99 and 0.01 are close.
fn phase_apart(a: glam::Vec2, b: glam::Vec2) -> f32 {
    let d = (a.fract() - b.fract()).abs();
    d.min(glam::Vec2::ONE - d).max_element()
}

/// The sun a shadowed terrain fragment is lit by, as a share of the full
/// beam: `sun_sky * shadowed_lambert` in `shader.wgsl`, written out for a
/// fragment with `sky` of the flood fill's sky over it, a vertex
/// half-Lambert of `lambert`, `reach` of the shadows' strength, and
/// `share` of the beam let through by the map or the walk. The shader's
/// lines are asserted to be these by the test that reads it.
fn shadowed_sun(sky: f32, lambert: f32, reach: f32, share: f32) -> f32 {
    const LAMBERT_FLOOR: f32 = 0.35;
    const SHADOW_FLOOR: f32 = 0.15;
    const AWAY_FLOOR: f32 = 0.25;
    const AWAY_BLEND: f32 = 0.3;
    let beam = (lambert - LAMBERT_FLOOR) / (1.0 - LAMBERT_FLOOR);
    let least = if sky <= 0.0 || reach <= 0.0 {
        lambert
    } else {
        let kept = AWAY_FLOOR + (SHADOW_FLOOR - AWAY_FLOOR) * smoothstep(0.0, AWAY_BLEND, beam);
        (LAMBERT_FLOOR + (kept - LAMBERT_FLOOR) * reach).min(lambert)
    };
    let shaded = if least >= lambert || beam <= 1e-4 { least } else { least + (1.0 - least) * beam * share };
    let open = sky + (if sky > 1e-4 { 1.0 } else { 0.0 } - sky) * reach;
    let sun_sky = (sky * least + open * (shaded - least).max(0.0)) / shaded.max(1e-4);
    sun_sky * shaded
}

#[test]
fn the_shadow_floor_of_a_cave_follows_its_sky_and_not_the_open_sky() {
    // **The report**: "в пещерах проблемы с тенями". A room reached by a
    // tunnel has a few sixteenths of sky; the walk finds rock over every
    // fragment of it and lets none of the beam through, and the floor the
    // beam comes down to -- the light off the sky and the ground -- was
    // scaled by the *open* sky with the beam. Every wall of the room took
    // a sixth of the full sun and came out brighter than with no shadows
    // at all (`what_layers_plants_and_caves_cast`, `cave_dark`). A shadow
    // takes light away; it never gives it.
    let source = include_str!("shader.wgsl");
    for line in [
        "const LAMBERT_FLOOR: f32 = 0.35;",
        "const SHADOW_FLOOR: f32 = 0.15;",
        "const AWAY_FLOOR: f32 = 0.25;",
        "const AWAY_BLEND: f32 = 0.3;",
        "    let open = mix(sky, step(1e-4, sky), shadow_reach(in.view_distance));",
        "    let least = shadow_least(in.lambert, sky, in.view_distance);",
        "    return (sky * least + open * max(lambert - least, 0.0)) / max(lambert, 1e-4);",
        "    return min(mix(LAMBERT_FLOOR, kept, reach), lambert);",
    ] {
        assert!(source.contains(line), "shader.wgsl no longer says `{line}`, which this test is a copy of");
    }
    for sky in [1.0 / 15.0, 2.0 / 15.0, 0.3, 0.6, 1.0] {
        for lambert in [0.35, 0.4, 0.6, 0.8, 1.0] {
            for reach in [0.0, 0.25, 0.5, 1.0] {
                let without = sky * lambert;
                // In the dark, the sun gets no further than without shadows.
                let blocked = shadowed_sun(sky, lambert, reach, 0.0);
                assert!(
                    blocked <= without + 1e-6,
                    "sky {sky:.2}, lambert {lambert}, reach {reach}: a face the sun cannot reach took {blocked:.3} of it, {without:.3} without shadows"
                );
                // And a face the sun does reach has the whole beam over
                // the floor wherever there is any sky over it: the fix for
                // the roof that darkened sand twice is kept.
                let lit = shadowed_sun(sky, lambert, 1.0, 1.0);
                let floor = shadowed_sun(sky, lambert, 1.0, 0.0);
                let beam = (lambert - 0.35) / 0.65;
                assert!(
                    (lit - floor - (1.0 - floor / sky) * beam).abs() < 1e-4,
                    "sky {sky:.2}, lambert {lambert}: the sun's beam is scaled by the flood fill again"
                );
            }
        }
    }
    // Under an open sky nothing changed: the shade is the old shade.
    assert!((shadowed_sun(1.0, 0.9, 1.0, 0.0) - 0.15).abs() < 0.02, "shade on open ground moved");
}

/// `vs_shadow_plant`'s push, in blocks of height: the receivers' lift
/// times the tangent of the sun's elevation, no more than the leaves'.
fn plant_push_blocks(sun: Vec3, lift: f32) -> f32 {
    let rise = (-sun.y).max(1e-3);
    let run = glam::Vec2::new(sun.x, sun.z).length().max(1e-3);
    (lift * rise / run).min(LEAF_PUSH_BLOCKS as f32)
}

#[test]
fn a_plants_shadow_starts_at_its_foot_at_every_hour_the_sun_casts() {
    // **The report**: "у растений баги с тенями". A sprite was drawn into
    // the picture an eighth of a block lower than it stands, at every
    // hour, and the depth of this picture is height: a blade had to stand
    // that eighth, and the ground's own lift, above the ground to cast at
    // all. With the sun low that is a long way out -- half a block of
    // bare sand between a fireweed and its shadow at the golden hour, a
    // block at dusk. Measured through the picture's own matrix: a stem
    // standing at the origin, and the ground `d` blocks down-sun from it
    // looked up as `vs_main_shadowed` looks it up.
    let source = include_str!("shader.wgsl");
    assert!(
        source.contains(&format!("const LEAF_PUSH_BLOCKS: f32 = {LEAF_PUSH_BLOCKS:?};")),
        "shader.wgsl's leaf push is not this file's"
    );
    assert!(
        source.contains("let push = min(globals.shadow_bias.x * rise / run, LEAF_PUSH_BLOCKS);"),
        "shader.wgsl no longer pushes a plant the way this test measures"
    );
    let mut checked = 0;
    for step in 0..=40 {
        let t = 0.26 + step as f32 * 0.0118;
        let sun = sun_at(t);
        let elevation = -sun.y;
        let strength = strength(sun, 0.0);
        // Under about nine degrees the shadows are still fading in
        // (`strength`), and even the ground's own depth bias is a block
        // long there.
        if strength <= 0.0 || elevation < 0.15 {
            continue;
        }
        let view = LightView::new(sun, Vec3::new(0.5, 64.0, 0.5), Vec3::ZERO, RADIUS, RESOLUTION, strength);
        let (_, _, bias) = view.globals(RESOLUTION);
        let (lift, depth_bias) = (bias[0], bias[1]);
        let push = plant_push_blocks(sun, lift) * bias[2] / LEAF_PUSH_BLOCKS as f32;
        let away = glam::Vec2::new(sun.x, sun.z).normalize();
        let foot = Vec3::new(0.0, 64.0, 0.0);
        // Where the shadow of a stem a block tall begins on the ground.
        let starts = (1..400).map(|i| i as f32 * 0.005).find(|&d| {
            let ground = foot + Vec3::new(away.x, 0.0, away.y) * d;
            let looked = view.project(ground + Vec3::Y * lift);
            // The point of the stem on the same line of the beam.
            let height = lift + d * elevation / glam::Vec2::new(sun.x, sun.z).length();
            if height > 1.0 {
                return false;
            }
            let stem = view.project(foot + Vec3::Y * height);
            looked.z - depth_bias > stem.z + push
        });
        let starts = starts.expect("a stem a block tall casts no shadow at all");
        // Three texels: the lift itself, a texel and a half, which every
        // receiver's shadow is short by, and the depth bias's share.
        let allowed = 3.0 * view.texel;
        assert!(
            starts <= allowed,
            "at {t:.3} (sun {:.1} degrees up) a plant's shadow starts {starts:.2} blocks from its foot; {allowed:.2} is a texel's slack",
            elevation.asin().to_degrees()
        );
        checked += 1;
    }
    assert!(checked > 20, "the day had only {checked} hours of shadow in it");
}

#[test]
fn there_are_no_shadows_at_night_or_under_a_closed_sky() {
    assert_eq!(strength(sun_at(0.0), 0.0), 0.0, "midnight cast a shadow");
    assert_eq!(strength(sun_at(0.9), 0.0), 0.0, "the small hours cast a shadow");
    assert_eq!(strength(sun_at(0.5), 1.0), 0.0, "a storm at noon cast a shadow");
    assert!(strength(sun_at(0.5), 0.0) > 0.99, "noon in a clear sky is not full strength");
}

#[test]
fn shadows_come_in_with_the_morning_and_thin_with_the_cloud() {
    let mut previous = -1.0;
    for step in 0..=20 {
        let t = 0.24 + step as f32 * 0.005;
        let now = strength(sun_at(t), 0.0);
        assert!(now >= previous, "the shadow weakened as the sun rose at {t}");
        previous = now;
    }
    let clear = strength(sun_at(0.4), 0.0);
    let cloudy = strength(sun_at(0.4), 0.5);
    assert!(cloudy < clear && cloudy > 0.0, "half a sky of cloud: {clear} -> {cloudy}");
}

#[test]
fn a_still_block_stays_on_its_texel_while_the_camera_walks() {
    // The crawl the snapping exists to prevent: if the box followed
    // the camera smoothly, the point's position *within* its texel
    // would change every step and an edge through it would flicker.
    // Walked far enough here that the picture is retaken more than
    // once, because a new picture's centre has to land on the old grid.
    let sun = sun_at(0.35);
    let origin = Vec3::new(1_000_064.0, 0.0, -2_000_000.0);
    // Numbers an f32 holds exactly this far out: halves, not quarters.
    let block = Vec3::new(1_000_070.5, 71.0, -1_999_990.5);
    let mut cache = ShadowCache::default();
    let (mut first, mut pictures) = (None, 0);
    for step in 0..40 {
        // Steps of a fraction of a texel and of several, both.
        let eye = Vec3::new(1_000_060.0 + step as f32 * 0.037, 72.6, -1_999_995.0 + step as f32 * 0.61);
        let plan = cache.plan(sun, eye.as_dvec3(), origin, RADIUS, RESOLUTION, 1.0, false, f64::from(step) / 60.0);
        pictures += usize::from(plan.redraw);
        let at = texel_of(&plan.view, block - origin);
        let first = *first.get_or_insert(at);
        let drift = phase_apart(at, first);
        assert!(drift < 0.02, "step {step}: the block moved {drift} of a texel inside its texel");
    }
    assert!(pictures > 1, "the walk never left the margin, so it only tested one picture");
}

#[test]
fn moving_the_render_origin_does_not_move_the_grid() {
    // The origin jumps by sixty-four blocks as the player walks. The
    // picture is kept across the jump and read through a camera
    // rebuilt for the new origin, and a block must be where it was.
    let sun = sun_at(0.62);
    let eye = Vec3::new(130.2, 80.0, -47.9);
    let block = Vec3::new(140.0, 70.0, -40.0);
    let mut cache = ShadowCache::default();
    let (a_origin, b_origin) = (Vec3::new(64.0, 0.0, -64.0), Vec3::new(128.0, 0.0, 0.0));
    let a = cache.plan(sun, eye.as_dvec3(), a_origin, RADIUS, RESOLUTION, 1.0, false, 0.0);
    let b = cache.plan(sun, eye.as_dvec3(), b_origin, RADIUS, RESOLUTION, 1.0, false, 1.0 / 60.0);
    assert!(!b.redraw, "a jump of the render origin retook the picture");
    let (a, b) = (texel_of(&a.view, block - a_origin), texel_of(&b.view, block - b_origin));
    assert!((a - b).abs().max_element() < 0.02, "the grid moved: {a} vs {b}");
}

#[test]
fn under_a_moving_sun_the_grid_holds_still_between_steps_and_barely_moves_at_one() {
    // **The shimmer.** The picture turns with the sun, and the grid
    // used to be anchored at the world's zero: a million blocks out, a
    // sixtieth of a second of sun slid it a hundred texels under the
    // player, and every edge was rasterised at a new phase on every
    // frame. Now the sun moves in steps, nothing moves between them,
    // and a step turns the grid about the picture's centre -- so a
    // block a dozen blocks from the player moves a fraction of a texel.
    let origin = Vec3::new(1_000_000.0, 0.0, 1_000_000.0);
    let eye = Vec3::new(1_000_008.5, 72.0, 1_000_008.5);
    let near = Vec3::new(1_000_020.5, 70.0, 1_000_012.5);
    let mut cache = ShadowCache::default();
    let start = 0.4f32;
    let first = cache.plan(sun_at(start), eye.as_dvec3(), origin, RADIUS, RESOLUTION, 1.0, false, 0.0);
    let mut last = texel_of(&first.view, near - origin);
    let mut pictures = 0;
    // Three seconds at sixty frames: 1.2 degrees of sun.
    for frame in 1..180 {
        let t = start + frame as f32 / (DAY_SECONDS * 60.0);
        let plan = cache.plan(sun_at(t), eye.as_dvec3(), origin, RADIUS, RESOLUTION, 1.0, false, f64::from(frame) / 60.0);
        let at = texel_of(&plan.view, near - origin);
        let moved = (at - last).abs().max_element();
        if plan.redraw {
            pictures += 1;
            assert!(moved < 0.3, "frame {frame}: a step of the sun moved a block 12 blocks away by {moved} texels");
        } else {
            assert!(moved < 0.01, "frame {frame}: the grid moved under a sun that had not stepped: {moved}");
        }
        last = at;
    }
    assert!((10..=13).contains(&pictures), "1.2 degrees of sun took {pictures} pictures, not about twelve");
}

#[test]
fn the_sun_the_shadows_are_drawn_from_is_never_far_from_the_true_one() {
    // A tenth of a degree is invisible in a shadow's direction; a
    // stepping that drifted further -- a wrong axis, a wrong wrap at
    // midnight -- would put every shadow at an angle to its caster.
    let mut key = SunKey::of(sun_at(0.26));
    for i in 0..4000 {
        let t = 0.26 + 0.48 * i as f32 / 4000.0;
        let sun = sun_at(t);
        key = key.follow(sun);
        let apart = key.beam().angle_between(sun.as_dvec3().normalize()).to_degrees();
        assert!(apart <= 0.08, "at {t} the shadows' sun is {apart} degrees from the sun");
    }
}

#[test]
fn a_still_camera_under_a_still_sun_takes_the_picture_once() {
    let mut cache = ShadowCache::default();
    let origin = Vec3::new(64.0, 0.0, 64.0);
    let pictures = (0..600)
        .filter(|&frame| {
            let eye = Vec3::new(80.5, 70.0 + (frame % 7) as f32 * 0.01, 91.0);
            cache.plan(sun_at(0.45), eye.as_dvec3(), origin, RADIUS, RESOLUTION, 1.0, false, f64::from(frame) / 60.0).redraw
        })
        .count();
    assert_eq!(pictures, 1, "ten seconds of a player looking around took {pictures} pictures");
}

#[test]
fn walking_retakes_the_picture_only_when_the_camera_leaves_the_margin() {
    let mut cache = ShadowCache::default();
    let origin = Vec3::new(0.0, 0.0, 0.0);
    let sun = sun_at(0.45);
    let mut pictures = 0;
    // Ten seconds at walking pace, 4.3 blocks a second.
    for frame in 0..600 {
        let eye = Vec3::new(8.0 + frame as f32 * 4.3 / 60.0, 70.0, 8.0);
        let plan = cache.plan(sun, eye.as_dvec3(), origin, RADIUS, RESOLUTION, 1.0, false, f64::from(frame) / 60.0);
        pictures += usize::from(plan.redraw);
        // ...and every frame's receivers are still inside the picture.
        for side in [-1.0, 1.0] {
            let edge = eye + Vec3::new(side * RADIUS * 0.98, 0.0, 0.0) - origin;
            let at = plan.view.project(edge);
            assert!(at.x.abs() <= 1.0 && at.y.abs() <= 1.0, "frame {frame}: a receiver fell off the picture: {at}");
        }
    }
    assert!((5..=8).contains(&pictures), "43 blocks of walking took {pictures} pictures");
}

/// **The ground around the camera is in the picture, and so is what
/// shades it.** The turned camera kept a sphere; the oblique one keeps
/// the ground within the radius at the camera's height, and a receiver
/// above or below it slides across by `shear` times the height -- so
/// the heights asked of here are the ones that slide no further than
/// the margin's worth at each hour (see `LightView::around`).
#[test]
fn everything_around_the_camera_is_inside_the_map_with_its_casters() {
    let origin = Vec3::new(64.0, 0.0, 64.0);
    let drawn_at = Vec3::new(80.5, 70.0, 91.0);
    for t in [0.28, 0.35, 0.5, 0.65, 0.72] {
        let sun = sun_at(t);
        // The camera as far from the picture's centre as it can get
        // without the picture being retaken.
        let mut cache = ShadowCache::default();
        cache.plan(sun, drawn_at.as_dvec3(), origin, RADIUS, RESOLUTION, 1.0, false, 0.0);
        let eye = drawn_at + Vec3::new(1.0, 0.0, 1.0).normalize() * MARGIN * 0.99;
        let plan = cache.plan(sun, eye.as_dvec3(), origin, RADIUS, RESOLUTION, 1.0, false, 0.1);
        assert!(!plan.redraw, "the camera inside the margin retook the picture");
        let light = plan.view;
        let (sx, sz) = shear(SunKey::of(sun).beam());
        // The camera's walk takes all but a hundredth of the margin and
        // the radius's last fiftieth is the rest: the heights asked of
        // are the ones that slide a fifth of the margin.
        let height = (0.2 * f64::from(MARGIN) / sx.hypot(sz)).min(f64::from(RADIUS)) as f32;
        for i in 0..200 {
            // A scatter over the disc the receivers live in, at heights
            // across the band.
            let a = i as f32 * 2.399_963;
            let r = (i as f32 / 199.0).sqrt();
            let h = ((i * 7) % 200) as f32 / 199.0 * 2.0 - 1.0;
            let receiver = eye + Vec3::new(a.cos() * r * RADIUS * 0.98, h * height, a.sin() * r * RADIUS * 0.98);
            let at = light.project(receiver - origin);
            assert!(
                at.x.abs() <= 1.0 && at.y.abs() <= 1.0 && (0.0..=1.0).contains(&at.z),
                "at {t}, a receiver {} blocks away is off the map: {at}",
                (receiver - eye).length()
            );
            // ...and whatever stands above it toward the sun, as
            // high as the world goes, is in the picture in front of
            // it rather than clipped by the near plane.
            if receiver.y < 200.0 {
                let up_the_beam = (256.0 - receiver.y) / -sun.y;
                let caster = receiver - sun * up_the_beam.min(150.0);
                let seen = light.project(caster - origin);
                assert!(seen.z >= 0.0 && seen.z < at.z, "at {t}, a caster was clipped: {seen}");
            }
        }
    }
}

#[test]
fn a_mesh_change_in_the_shadows_retakes_the_picture_and_one_far_away_does_not() {
    let origin = Vec3::ZERO;
    let eye = Vec3::new(8.0, 70.0, 8.0);
    let sun = sun_at(0.3);
    let chunk = |x: f64, z: f64, top: f64| (DVec3::new(x, 0.0, z), DVec3::new(x + 16.0, top, z + 16.0));
    let mut cache = ShadowCache::default();
    cache.plan(sun, eye.as_dvec3(), origin, RADIUS, RESOLUTION, 1.0, false, 0.0);

    let (far_min, far_max) = chunk(4000.0, 4000.0, 90.0);
    cache.touch(far_min, far_max);
    assert!(!cache.plan(sun, eye.as_dvec3(), origin, RADIUS, RESOLUTION, 1.0, false, 0.1).draws(), "a chunk four kilometres off retook the picture");

    let (min, max) = chunk(0.0, 0.0, 90.0);
    cache.touch(min, max);
    assert!(cache.plan(sun, eye.as_dvec3(), origin, RADIUS, RESOLUTION, 1.0, false, 0.2).draws(), "a block broken under the player did not");

    // A hill 150 blocks toward a morning sun, out of the picture's
    // square but on the line its shadow comes down.
    let toward_sun = -Vec3::new(sun.x, 0.0, sun.z).normalize() * 150.0;
    let (hill_min, hill_max) = chunk(f64::from(toward_sun.x), f64::from(toward_sun.z), 250.0);
    cache.touch(hill_min, hill_max);
    assert!(cache.plan(sun, eye.as_dvec3(), origin, RADIUS, RESOLUTION, 1.0, false, 0.3).draws(), "a tall chunk toward a low sun did not");
}

/// The clip area of a plan's parts, as a share of the picture's.
fn patched_share(plan: &Plan) -> f32 {
    plan.patches.iter().map(|p| (p[2] - p[0]) * (p[3] - p[1])).sum::<f32>() / 4.0
}

#[test]
fn a_chunk_s_new_mesh_retakes_only_the_part_of_the_picture_it_casts_into() {
    // ULTRA's picture is 400 blocks across; a chunk at noon casts into a
    // sliver of it, and the whole picture was 23.6 ms on the owner's card.
    let origin = Vec3::ZERO;
    let eye = DVec3::new(8.0, 70.0, 8.0);
    let sun = sun_at(0.5);
    let mut cache = ShadowCache::default();
    assert!(cache.plan(sun, eye, origin, 192.0, 8192, 1.0, false, 0.0).redraw);
    cache.touch(DVec3::new(32.0, 0.0, 48.0), DVec3::new(48.0, 90.0, 64.0));
    let plan = cache.plan(sun, eye, origin, 192.0, 8192, 1.0, false, 0.1);
    assert!(!plan.redraw, "a chunk's new mesh retook the whole picture");
    assert_eq!(plan.patches.len(), 1);
    let share = patched_share(&plan);
    assert!(share > 0.0 && share < 0.01, "a chunk's part is {share} of the picture");
    // ...and once taken, the part is not taken again.
    assert!(!cache.plan(sun, eye, origin, 192.0, 8192, 1.0, false, 0.2).draws());
}

#[test]
fn an_animal_s_step_retakes_where_it_was_and_where_it_is_and_nothing_else() {
    let origin = Vec3::ZERO;
    let eye = DVec3::new(8.0, 70.0, 8.0);
    let sun = sun_at(0.5);
    let boar = |x: f64| [DVec3::new(x, 68.0, 20.0), DVec3::new(x + 1.2, 69.0, 20.8)];
    let mut cache = ShadowCache::default();
    cache.movers(&[boar(30.0)]);
    assert!(cache.plan(sun, eye, origin, 192.0, 8192, 1.0, true, 0.0).redraw, "the first picture is whole");
    // Ten blocks in a frame: the two places are two parts, far apart.
    cache.movers(&[boar(40.0)]);
    let plan = cache.plan(sun, eye, origin, 192.0, 8192, 1.0, true, 0.04);
    assert!(!plan.redraw, "a step retook the whole picture");
    assert_eq!(plan.patches.len(), 2, "{:?}", plan.patches);
    // Across the picture, near enough: the beam's slant over the boar's two
    // blocks below the centre moves it a few hundredths of a block.
    let across = |x: f64| (x - eye.x) / 200.0;
    for (patch, x) in plan.patches.iter().zip([30.0, 40.0]) {
        let (from, to) = (f64::from(patch[0]), f64::from(patch[2]));
        assert!((from - across(x)).abs() < 0.005 && (to - across(x + 1.2)).abs() < 0.005, "{patch:?} is not the boar at {x}");
    }
    assert!(patched_share(&plan) < 1e-3);
    // The step is in the picture now: standing still, nothing is retaken.
    assert!(!cache.plan(sun, eye, origin, 192.0, 8192, 1.0, false, 0.08).draws());
}

#[test]
fn a_cache_never_told_where_the_movers_are_retakes_the_whole_picture_for_them() {
    let (origin, eye, sun) = (Vec3::ZERO, DVec3::new(8.0, 70.0, 8.0), sun_at(0.5));
    let mut cache = ShadowCache::default();
    cache.plan(sun, eye, origin, 192.0, 8192, 1.0, true, 0.0);
    assert!(cache.plan(sun, eye, origin, 192.0, 8192, 1.0, true, 0.04).redraw);
}

#[test]
fn a_part_s_scissor_holds_the_texels_its_rectangle_covers() {
    assert_eq!(patch_scissor([-1.0, -1.0, 1.0, 1.0], 8192), Some([0, 0, 8192, 8192]));
    // Clip y is up, a target's rows go down: the top-left quarter.
    assert_eq!(patch_scissor([-1.0, 0.0, 0.0, 1.0], 1024), Some([0, 0, 512, 512]));
    assert_eq!(patch_scissor([2.0, 2.0, 3.0, 3.0], 1024), None);
}

#[test]
fn every_figure_gets_a_box_and_two_apart_get_two() {
    let mut boxes = Vec::new();
    let boar = [Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.2, 1.0, 0.8), Vec3::new(0.6, 0.5, 0.4)];
    let deer = [Vec3::new(20.0, 0.0, 0.0), Vec3::new(21.0, 1.8, 0.6)];
    caster_boxes(boar.into_iter().chain(deer), &mut boxes);
    assert_eq!(boxes, vec![[Vec3::ZERO, Vec3::new(1.2, 1.0, 0.8)], [Vec3::new(20.0, 0.0, 0.0), Vec3::new(21.0, 1.8, 0.6)]]);
}

#[test]
fn moving_casters_retake_the_picture_thirty_times_a_second_whatever_the_frame_rate() {
    // Something moving in the world moves its shadow on every frame, and
    // the picture is retaken for it thirty times a second -- not on every
    // frame, and not at twenty. The first rule compared the interval
    // since the last picture with a thirtieth, and at sixty frames a
    // second a frame a hair early waited for a third: 45 pictures in two
    // seconds. So the clock here jitters, the way a real one does.
    let origin = Vec3::ZERO;
    let eye = Vec3::new(8.0, 70.0, 8.0);
    let sun = sun_at(0.45);
    // -1..1, from a fixed generator so the test is the same every run.
    let mut noise = 0x2545_f491_u32;
    let mut jitter = move || {
        noise ^= noise << 13;
        noise ^= noise >> 17;
        noise ^= noise << 5;
        f64::from(noise % 2001) / 1000.0 - 1.0
    };
    for fps in [240.0, 144.0, 60.0, 24.0] {
        let mut cache = ShadowCache::default();
        let period = 1.0 / fps;
        let frames = (2.0 * fps) as u32;
        let (mut pictures, mut drew_last) = (0, false);
        for frame in 0..frames {
            // A fifth of a frame either way, from a start that is not on
            // a tick.
            let now = 5.01 + f64::from(frame) * period + jitter() * period * 0.2;
            let drew = cache.plan(sun, eye.as_dvec3(), origin, RADIUS, RESOLUTION, 1.0, true, now).redraw;
            if fps > 60.0 && frame > 0 {
                assert!(!(drew && drew_last), "{fps} fps: the picture was taken on two frames running at frame {frame}");
            }
            pictures += usize::from(drew);
            drew_last = drew;
        }
        if fps >= 30.0 {
            // Sixty ticks in two seconds, and the first picture.
            assert!((59..=62).contains(&pictures), "two seconds at {fps} fps with a herd took {pictures} pictures");
        } else {
            assert_eq!(pictures, frames as usize, "below thirty frames a second every frame is a new thirtieth");
        }
    }
}

/// **One crown, one shadow, at the step that promises a hard edge.**
///
/// At [`Mode::Hard`] the sun is walked through the voxel volume, and
/// there a leaf cell stops it *whole*: the volume holds a byte a cell
/// and not a picture. The map answers wherever the walk cannot reach --
/// past the volume's thirty-two cells, or past `SUN_COLUMNS` of run --
/// and drawn with its alpha holes it turned the same crown into a lace
/// that the comparison filter averaged into a smooth grey. One tree
/// then cast a cell-sharp shadow ten blocks from the player and a soft
/// blob forty blocks away, in one frame:
/// "тени от листвы мягкие... а должна быть такой же чёткой по клеткам,
/// как от блоков" (`what_a_canopy_casts` photographs both).
///
/// So this states the agreement rather than the picture: whatever the
/// volume does to a leaf, the picture the same step falls back on has
/// to do as well.
#[test]
fn a_crown_stops_the_sun_whole_in_the_picture_wherever_it_does_in_the_volume() {
    use crate::engine::lamp_shadow::{SunRay, Volume};
    use primitive_shared::types::{BLOCK_AIR, BLOCK_LEAVES};
    // One layer of leaves across the volume, and a ray from under it.
    let volume = Volume::gather([0, 0, 0], |_, _, y0, column| {
        for (dy, slot) in column.iter_mut().enumerate() {
            *slot = if y0 + dy as i32 == 20 { BLOCK_LEAVES } else { BLOCK_AIR };
        }
    });
    assert_eq!(
        volume.sun_ray(Vec3::new(32.5, 4.5, 32.5), Vec3::new(0.02, 1.0, 0.03).normalize()),
        SunRay::Blocked,
        "the volume let the sun through a leaf, and everything below is about matching what it does"
    );
    assert!(
        !leaf_caster_is_cut_out(Mode::Hard),
        "the picture cuts a crown's holes out where the volume stops the sun with the whole cell"
    );
    assert!(leaf_caster_is_cut_out(Mode::Soft), "the Soft step lost the dapple under a tree");
}

/// **The Hard step takes one lookup into the main picture and four into
/// the near one, and Soft takes twelve.**
///
/// That, and not the edge, is what the step is: Hard is what a weak
/// machine and a phone are given, and on a device the fragment stage
/// is the expensive half of the solid pass. If the two branches ever
/// took the same number of lookups the row would have one value too
/// many.
///
/// **It used to be one *unfiltered* read** -- `textureLoad` and a
/// `select`, in or out with nothing blended -- and that was chosen
/// against the filter on a canopy at 13:24, where the filtered read
/// crossed from lit to shaded over 18 screen pixels against the voxel
/// walk's 1 ("тени от листвы размытые"). What it cost is the report
/// "что с тенями": every shadow edge that does not run along x or z
/// -- which is every edge in a quarry -- came out as a razor with the
/// map's own staircase along it, crossing in 0.3 of a pixel. See
/// `renderer::shadow_tools::a_hard_shadow_has_an_edge_and_not_a_step`,
/// which measures both ends of that trade in pixels, and `HARD_EDGE`
/// in the shader for what keeps the filtered compare crisp.
///
/// **Four in the near picture**, because one bilinear compare there drew
/// every diagonal edge across a model as a row of teeth a near texel apart
/// ("ступенчатые тени на 3д моделях",
/// `model_shadow_steps::a_shadows_edge_across_a_model_is_a_line_and_not_the_maps_texels`).
/// Still a third of Soft's, and still squeezed (`NEAR_HARD_EDGE`).
#[test]
fn the_hard_step_takes_one_lookup_into_the_main_picture_four_into_the_near_one_and_the_soft_step_takes_twelve() {
    // **Counted in one picture.** `filtered_share` is the filter, asked of
    // the near picture or the main one (`sunlit_share` picks), and
    // `sample_compare` is one lookup in whichever it is -- so a fragment
    // inside the near picture pays these counts and not twice them; only the
    // band where the two are blended pays both.
    let source = include_str!("shader.wgsl");
    let function = |name: &str| {
        let start = source.find(&format!("fn {name}(")).unwrap_or_else(|| panic!("shader.wgsl has no `{name}`"));
        let end = source[start..].find("\n}").unwrap_or_else(|| panic!("`{name}` never ends")) + start;
        &source[start..end]
    };
    let compare = function("sample_compare");
    assert_eq!(
        compare.matches("textureSampleCompareLevel(").count(),
        2,
        "`sample_compare` is one lookup into one of the two pictures"
    );
    assert!(compare.contains("if (near) {"), "`sample_compare` no longer picks one picture or the other");
    let body = function("filtered_share");
    let hard = body.find("if (globals.shadow_bias.w > 0.5) {").expect("`filtered_share` no longer splits on the step");
    // Found by its first line: the Hard branch has an `else` of its own.
    let soft = body.find("var spread = o;").expect("`filtered_share` no longer has a soft branch");
    assert!(hard < soft, "the two branches swapped places");
    // **The code, not the prose.** Both branches carry a comment
    // naming what they used to do, and a test that reads those as
    // code says the shader still does it.
    let code = |text: &str| {
        text.lines()
            .map(|line| line.split("//").next().unwrap_or(""))
            .collect::<Vec<_>>()
            .join("
")
    };
    let (hard_branch, soft_branch) = (code(&body[hard..soft]), code(&body[soft..]));
    let (hard_branch, soft_branch) = (hard_branch.as_str(), soft_branch.as_str());
    let lookups = |text: &str| text.matches("sample_compare(").count();
    let near_from = hard_branch.find("if (near && NEAR_LEAST_SPREAD > 0.0) {").expect("the Hard step no longer reads the near picture its own way");
    let near_to = hard_branch[near_from..].find("} else {").expect("the Hard step's near branch has no other side") + near_from;
    let near_branch = &hard_branch[near_from..near_to];
    assert_eq!(
        lookups(near_branch),
        4,
        "the Hard step takes {} lookups into the near picture: one is the staircase on every model, \
         more is Soft's price for Hard's edge",
        lookups(near_branch)
    );
    assert!(near_branch.contains("NEAR_HARD_EDGE"), "the Hard step stopped squeezing the near picture's ramp");
    let hard_branch = format!("{}{}", &hard_branch[..near_from], &hard_branch[near_to..]);
    let hard_branch = hard_branch.as_str();
    assert_eq!(
        lookups(hard_branch),
        1,
        "the Hard step takes {} lookups into the map; one is the whole of why the row \
         has a step between Off and Soft",
        lookups(hard_branch)
    );
    assert!(
        !hard_branch.contains("textureLoad"),
        "the Hard step is reading a texel unfiltered again, which is the razor of \
         \"что с тенями\" -- see `a_hard_shadow_has_an_edge_and_not_a_step`"
    );
    assert!(
        hard_branch.contains("HARD_EDGE"),
        "the Hard step stopped squeezing the filter's ramp, and a shadow's edge there \
         is as wide as Soft's for a third of the lookups"
    );
    // Eight for the penumbra, and four more at the High step that find
    // how far up the caster is, so the edge widens with it
    // (`PENUMBRA_PROBE`, «сделай размытие»).
    assert_eq!(
        lookups(soft_branch),
        12,
        "the Soft step takes {} lookups; its penumbra is its point and it is the \
         expensive step by construction",
        lookups(soft_branch)
    );
}

#[test]
fn a_canopy_casts_every_layer_of_itself_and_not_only_its_underside() {
    // **The leak through the leaves.** The mesher draws the plane two
    // leaf cells share once, as the lower cell's top face, so under a
    // sun that is up every plane inside a crown looks at the sun. The
    // leaves were drawn into the depth picture back faces only, like
    // the solid blocks -- and so a crown five deep cast one layer of
    // lace, its underside, and the ground under a tree was nearly as
    // bright as open ground.
    use primitive_shared::types::{Chunk, ChunkPos, BLOCK_AIR, BLOCK_LEAVES, CHUNK_VOLUME};
    let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
    for y in 80..85 {
        for z in 5..10 {
            for x in 5..10 {
                blocks[Chunk::index(x, y, z)] = BLOCK_LEAVES;
            }
        }
    }
    let pos = ChunkPos::new(0, 0);
    let mut chunks = crate::logic::chunk_manager::ChunkManager::new(8);
    chunks.insert(Chunk { pos, blocks });
    let mut light = primitive_shared::lighting::LightMap::new();
    light.load_chunk(&chunks, pos);
    let mut cache = crate::engine::mesh::Neighbourhood::default();
    cache.fill(pos, &chunks, &light);
    let mut mesh = crate::engine::mesh::MeshBuffers::default();
    crate::engine::mesh::build_mesh(
        pos,
        &cache,
        &crate::engine::texture::FaceLayers::empty_for_test(),
        &primitive_shared::worldgen::WorldGen::new(1),
        &mut mesh,
    );
    let leaves = &mesh.indices[mesh.solid_index_count as usize..mesh.leaf_end as usize];
    assert!(!leaves.is_empty(), "the crown has no leaf faces");

    // What a pipeline with this cull mode keeps of a triangle wound
    // `facing` along the beam (positive: its front side looks away from
    // the sun). Counter-clockwise fronts, as every pipeline here.
    let keeps = |cull: Option<wgpu::Face>, facing: f32| match cull {
        None => true,
        Some(wgpu::Face::Front) => facing > 0.0,
        Some(wgpu::Face::Back) => facing < 0.0,
    };
    let beam = SunKey::of(sun_at(0.5)).beam().as_vec3();
    // A line down the noon sun through the middle of the crown, off
    // every diagonal, and the distinct planes it passes through.
    let through = Vec3::new(7.3, 82.5, 7.9);
    let mut kept_now = std::collections::HashSet::new();
    let mut kept_back_only = std::collections::HashSet::new();
    for triangle in leaves.chunks_exact(3) {
        let [a, b, c] = [0, 1, 2].map(|i| Vec3::from(mesh.vertices[triangle[i] as usize].position));
        let (e1, e2) = (b - a, c - a);
        let p = beam.cross(e2);
        let det = e1.dot(p);
        if det.abs() < 1e-6 {
            continue;
        }
        let s = through - a;
        let u = s.dot(p) / det;
        let v = beam.dot(s.cross(e1)) / det;
        if u < 0.0 || v < 0.0 || u + v > 1.0 {
            continue;
        }
        let normal = e1.cross(e2);
        let axis = if normal.x.abs() > normal.y.abs().max(normal.z.abs()) {
            0
        } else if normal.y.abs() > normal.z.abs() {
            1
        } else {
            2
        };
        let plane = (axis, (a[axis] * 16.0).round() as i32);
        let facing = normal.dot(beam);
        if keeps(LEAF_CASTER_CULL, facing) {
            kept_now.insert(plane);
        }
        if keeps(SOLID_CASTER_CULL, facing) {
            kept_back_only.insert(plane);
        }
    }
    assert!(
        kept_now.len() >= 6,
        "the noon sun crosses six planes of a five-deep crown and the leaf caster keeps {}",
        kept_now.len()
    );
    // Written down rather than left to the comment: this is what the
    // leaves were drawn with, and what it left of the crown.
    assert!(kept_back_only.len() <= 1, "back faces alone keep {} planes", kept_back_only.len());
}

#[test]
fn a_shadow_falls_on_the_side_away_from_the_sun() {
    let origin = Vec3::ZERO;
    let eye = Vec3::new(8.0, 66.0, 8.0);
    for t in [0.3, 0.45, 0.55, 0.7] {
        let light = LightView::new(sun_at(t), eye, origin, RADIUS, RESOLUTION, 1.0);
        // The direction the picture was taken along, which is the
        // stepped sun's and the one a shadow lands along.
        let sun = light.direction;
        // A block's corner five up from the ground at y = 64, and the
        // point on the ground that shares its place in the map: that
        // is where its shadow lands.
        let caster = Vec3::new(8.0, 69.0, 8.0);
        let on_ground = caster + sun * (5.0 / -sun.y);
        let (a, b) = (light.project(caster), light.project(on_ground));
        assert!((a.truncate() - b.truncate()).length() < 1e-4, "not the same texel");
        assert!(b.z > a.z, "at {t} the ground is nearer the sun than what shades it");
        let toward_sun = Vec3::new(-sun.x, 0.0, -sun.z);
        assert!(
            (on_ground - caster).dot(toward_sun) < 0.0,
            "at {t} the shadow fell toward the sun"
        );
    }
}

/// **The mechanism of the smeared step, held as a property.** Every
/// edge a block has along x or along z has to come out as a line of the
/// picture's own grid -- one texel row or column along its whole length
/// -- at any height and any hour. The turned camera laid those edges
/// across the grid at thirty-odd degrees, and a one-block step's shadow,
/// under four texels wide at 13:24, was voted over a staircase: a
/// blotchy smear that did not follow the step.
#[test]
fn every_edge_a_block_has_along_x_or_z_is_a_line_of_the_pictures_grid() {
    let origin = Vec3::new(64.0, 0.0, -32.0);
    let eye = Vec3::new(80.3, 71.6, -20.9);
    for t in [0.27, 0.33, 0.45, 13.4 / 24.0, 0.66, 0.73] {
        let light = LightView::new(sun_at(t), eye, origin, RADIUS, RESOLUTION, 1.0);
        for height in [60.0, 72.0, 73.0, 95.0] {
            let at = |p: Vec3| texel_of(&light, p - origin);
            // An edge along x, five blocks long: its texel row is fixed.
            let (a, b) = (at(Vec3::new(70.0, height, -18.0)), at(Vec3::new(75.0, height, -18.0)));
            assert!((a.y - b.y).abs() < 1e-3, "at {t}, an edge along x at {height} crosses {} texel rows", (a.y - b.y).abs());
            // ...and one along z, its column.
            let (c, d) = (at(Vec3::new(77.0, height, -25.0)), at(Vec3::new(77.0, height, -20.0)));
            assert!((c.x - d.x).abs() < 1e-3, "at {t}, an edge along z at {height} crosses {} texel columns", (c.x - d.x).abs());
        }
    }
}

/// **The solid casters keep the faces turned away from the sun only if
/// the picture winds a face turned to the sun counter-clockwise.**
/// `SOLID_CASTER_CULL` culls front faces, and the pipeline calls a
/// counter-clockwise triangle front. Laid out obliquely rather than
/// through a turned camera, a picture that winds the other way would
/// keep the lit faces instead -- every lit floor compared against itself.
#[test]
fn a_face_turned_to_the_sun_is_drawn_counter_clockwise_in_the_picture() {
    let origin = Vec3::ZERO;
    let eye = Vec3::new(8.0, 70.0, 8.0);
    for t in [0.28, 0.4, 0.5, 0.62, 0.72] {
        let light = LightView::new(sun_at(t), eye, origin, RADIUS, RESOLUTION, 1.0);
        let toward_sun = -light.direction;
        for face in crate::engine::mesh::faces() {
            let corners = face.corners.map(|c| Vec3::from(c) + Vec3::new(8.0, 70.0, 8.0));
            let normal = (corners[1] - corners[0]).cross(corners[2] - corners[1]).normalize();
            let facing = normal.dot(toward_sun);
            if facing.abs() < 0.05 {
                continue;
            }
            let p = corners.map(|c| light.project(c).truncate());
            let area: f32 = (0..4).map(|k| p[k].perp_dot(p[(k + 1) % 4])).sum();
            assert_eq!(
                area > 0.0,
                facing > 0.0,
                "at {t}, a face looking {normal:?} ({facing:+.2} toward the sun) is wound {area:+} in the picture"
            );
        }
    }
}

#[test]
fn a_chunk_behind_the_camera_can_still_cast_in_front_of_it() {
    // The camera frustum is no guide to casters: a tree behind the
    // player puts its shadow at their feet in the evening.
    let origin = Vec3::ZERO;
    let eye = Vec3::new(8.0, 70.0, 8.0);
    let light = LightView::new(sun_at(0.7), eye, origin, RADIUS, RESOLUTION, 1.0);
    let behind = (Vec3::new(-24.0, 60.0, 0.0), Vec3::new(-8.0, 90.0, 16.0));
    assert!(light.might_shade(behind.0, behind.1));
    // ...while a chunk half a kilometre off along the map's side is
    // not asked to draw at all.
    let far = (Vec3::new(8.0, 60.0, 600.0), Vec3::new(24.0, 90.0, 616.0));
    assert!(!light.might_shade(far.0, far.1));
}

/// **The receivers find their place in the near picture from the main
/// picture's coordinate** -- a multiply and an add in `near_place`, with the
/// numbers `NearPlan::uniform` hands over -- so the near camera the casters
/// are drawn through has to be exactly that: the main one scaled about a
/// point, with the same depth. If the two disagreed, every shadow inside the
/// near picture would be drawn somewhere other than where it is looked up,
/// by however far apart they were.
#[test]
fn the_near_picture_is_the_main_one_scaled_about_a_point() {
    let origin = Vec3::new(39_261_248.0, 0.0, -1_698_336.0);
    for (resolution, radius) in [(RESOLUTION, RADIUS), (8192, 192.0), (1024, 64.0)] {
        for hour in [0.3, 0.45, 0.62, 0.71] {
            let eye = Vec3::new(39_261_252.0, 71.5, -1_698_330.0);
            let main = LightView::new(sun_at(hour), eye, origin, radius, resolution, 1.0);
            let near = NearCache::default().plan(&main, true, eye - origin, resolution).expect("a near picture at this density");
            let [scale, ox, oy, on] = near.uniform[0];
            assert_eq!(on, 1.0);
            for point in [Vec3::new(3.0, 70.0, 9.0), Vec3::new(-11.5, 64.25, 2.0), Vec3::new(0.0, 90.0, -17.0)] {
                let (a, b) = (main.project(point), near.view.project(point));
                let scaled = a.truncate() * scale + glam::Vec2::new(ox, oy);
                assert!((scaled - b.truncate()).abs().max_element() < 1e-4, "{resolution} at {hour}: {scaled} against {b}");
                assert!((a.z - b.z).abs() < 1e-6, "the near picture's depth is not the main one's");
            }
            // ...and the eye well inside it, where the near picture is read
            // whole (`NEAR_BLEND` in the shader).
            let at = near.view.project(eye - origin).truncate();
            assert!(at.abs().max_element() < 0.3, "the eye sits at {at} of the near picture");
        }
    }
}

/// **The near picture is what takes the staircase off a shadow's edge**, and
/// it does so only by being denser: at the desktop's 2048 over 96 and at the
/// player's 8192 over 192, a near texel is a quarter of a main one or less,
/// and a whole fraction of it, so a still edge keeps its texel in both.
#[test]
fn a_near_texel_is_a_whole_quarter_of_a_main_one_or_finer() {
    for (resolution, radius) in [(2048, 96.0f32), (8192, 192.0), (4096, 128.0)] {
        let main = LightView::new(sun_at(0.62), Vec3::new(5.0, 70.0, 5.0), Vec3::ZERO, radius, resolution, 1.0);
        let near = NearCache::default().plan(&main, true, Vec3::new(5.0, 70.0, 5.0), resolution).expect("a near picture");
        let ratio = main.texel / near.view.texel;
        assert!(ratio >= 3.99, "{resolution} over {radius}: a near texel is only 1/{ratio:.2} of a main one");
        assert!((ratio - ratio.round()).abs() < 1e-3, "{resolution} over {radius}: 1/{ratio} is not a whole fraction");
    }
}

/// `near_half_blocks` is asked before there is a light to plan with, so it
/// has to be the plan's own arithmetic: there is a near picture exactly where
/// it says, and it is as wide as it says.
#[test]
fn the_near_picture_s_width_is_known_before_it_is_planned() {
    for (resolution, radius) in [(2048, 96.0f32), (8192, 192.0), (4096, 128.0), (1024, 64.0), (512, 400.0), (8192, 16.0)] {
        let eye = Vec3::new(5.0, 70.0, 5.0);
        let main = LightView::new(sun_at(0.62), eye, Vec3::ZERO, radius, resolution, 1.0);
        let near = NearCache::default().plan(&main, true, eye, resolution);
        let half = near_half_blocks(radius, resolution);
        assert_eq!(near.is_some(), half.is_some(), "{resolution} over {radius}");
        if let (Some(near), Some(half)) = (near, half) {
            assert!((f64::from(near.uniform[1][1]) - 2.0 * half).abs() < 1e-3, "{resolution} over {radius}: {} against {half}", near.uniform[1][1]);
        }
    }
}

/// `NEAR_FULL` decides when the main picture can keep a stale figure, and the
/// shader decides where the main picture is read: they have to be one number.
#[test]
fn the_near_picture_s_own_share_is_the_shader_s() {
    let shader = include_str!("shader.wgsl");
    let wanted = format!("const NEAR_BLEND: vec2<f32> = vec2<f32>({NEAR_FULL:.2},");
    assert!(shader.contains(&wanted), "shader.wgsl has no `{wanted}`");
}

/// **A player standing under a high sun retakes the near picture alone for
/// their own figure**; one who has walked off where the main picture was
/// taken, or stands under a low sun that shears the figure across the
/// picture, retakes the main one as before -- the two cases where the main
/// picture's copy of the figure could be read.
#[test]
fn only_the_near_picture_follows_a_still_player_s_own_figure() {
    let origin = Vec3::new(1_000_064.0, 0.0, -2_000_000.0);
    let eye = Vec3::new(1_000_060.0, 72.6, -1_999_995.0);
    for (hour, still_needs_main) in [(0.5, false), (0.62, false), (0.27, true)] {
        let mut cache = ShadowCache::default();
        assert!(cache.figure_needs_main(eye.as_dvec3(), 192.0, 8192), "with no picture yet the main one has to be taken");
        cache.plan(sun_at(hour), eye.as_dvec3(), origin, 192.0, 8192, 1.0, false, 0.0);
        assert_eq!(cache.figure_needs_main(eye.as_dvec3(), 192.0, 8192), still_needs_main, "standing at {hour}");
        let walked = eye + Vec3::new(10.0, 0.0, 10.0);
        assert!(cache.figure_needs_main(walked.as_dvec3(), 192.0, 8192), "walked off at {hour}");
    }
    // ...and with no near picture at all, the main one is the only one.
    let mut cache = ShadowCache::default();
    cache.plan(sun_at(0.5), eye.as_dvec3(), origin, 16.0, 8192, 1.0, false, 0.0);
    assert!(cache.figure_needs_main(eye.as_dvec3(), 16.0, 8192));
}

/// How fast a breath moves the figure's furthest corner, in blocks a second:
/// `player_pose::BREATH` radians at `BREATHS_PER_SECOND`, at its fastest,
/// on an arm and a tool a block long -- rounded up.
const BREATH_BLOCKS_A_SECOND: f32 = 0.05;

/// A breathing figure keeps the old saving: the near picture alone is
/// retaken for it no more often than the main one is for anything that
/// moves, once a thirtieth of the clock.
#[test]
fn a_breathing_figure_is_retaken_thirty_times_a_second_at_any_frame_rate() {
    let mut near = NearCache::default();
    let texel = near_texel(192.0, 8192);
    let taken = (0..240)
        .filter(|frame| near.figure_due(f64::from(*frame) / 240.0, false, BREATH_BLOCKS_A_SECOND / 240.0, texel))
        .count();
    assert!((30..=31).contains(&taken), "{taken} pictures in a second at 240 frames");
}

/// "тень игрока двигается будто в 40 фпс": a walking figure's shadow is
/// retaken on every frame it is drawn, at any frame rate, not on the clock's
/// thirtieths.
#[test]
fn a_walking_figure_s_shadow_follows_it_on_every_frame() {
    for (rate, resolution) in [(60u32, 8192u32), (144, 8192), (240, 8192), (144, 2048)] {
        let mut near = NearCache::default();
        let texel = near_texel(192.0, resolution);
        // A walk, 4.3 blocks a second -- the slowest thing a player does
        // that the eye follows across the ground.
        let shift = 4.3 / rate as f32;
        let taken = (0..rate)
            .filter(|frame| near.figure_due(f64::from(*frame) / f64::from(rate), false, shift, texel))
            .count();
        assert_eq!(taken, rate as usize, "{taken} pictures in a second at {rate} frames, a {resolution} map");
    }
}

/// The line between the two is where it says it is: a breath never moves
/// the figure half a near texel in a thirtieth, so it is never followed
/// frame by frame -- and a figure that has crept that far over several
/// frames is retaken on the frame it gets there, not a thirtieth later.
#[test]
fn a_breath_never_reaches_half_a_near_texel_in_a_thirtieth() {
    for resolution in [2048u32, 4096, 8192] {
        let texel = near_texel(192.0, resolution);
        assert!(BREATH_BLOCKS_A_SECOND / 30.0 < 0.5 * texel, "a breath crosses half a texel of {texel} blocks");
    }
    let mut near = NearCache::default();
    let texel = near_texel(192.0, 8192);
    assert!(near.figure_due(0.0, false, 0.0, texel), "the first frame has no picture of the figure");
    let creep = 0.2 * texel;
    let taken: Vec<bool> = (1..4).map(|frame| near.figure_due(f64::from(frame) * 0.001, false, creep, texel)).collect();
    assert_eq!(taken, [false, false, true], "retaken on the frame the drift passed half a texel");
}

/// With the main picture retaken thirty times a second for an animal, the
/// figure rides along with it rather than taking a second near picture of
/// its own a frame later.
#[test]
fn a_main_picture_taken_this_thirtieth_is_the_figure_s_picture_too() {
    let mut near = NearCache::default();
    let tick = |frame: u32| (f64::from(frame) / 240.0 / (1.0 / 30.0)).floor();
    let mut extra = 0;
    for frame in 0..240u32 {
        let main = frame == 0 || tick(frame) > tick(frame - 1);
        extra += usize::from(near.figure_due(f64::from(frame) / 240.0, main, BREATH_BLOCKS_A_SECOND / 240.0, near_texel(192.0, 8192)));
    }
    assert_eq!(extra, 0, "the figure took {extra} near pictures of its own beside the main one's");
}

/// The near picture moves in whole near texels in the main picture's axes,
/// so a still block keeps its place inside its near texel while the eye
/// walks and the near picture is retaken round it.
#[test]
fn a_still_block_stays_on_its_near_texel_while_the_camera_walks() {
    let sun = sun_at(0.58);
    let origin = Vec3::new(1_000_064.0, 0.0, -2_000_000.0);
    let block = Vec3::new(1_000_070.5, 71.0, -1_999_990.5);
    let (mut cache, mut near_cache) = (ShadowCache::default(), NearCache::default());
    let (mut first, mut pictures) = (None, 0);
    for step in 0..60 {
        let eye = Vec3::new(1_000_060.0 + step as f32 * 0.137, 72.6, -1_999_995.0 + step as f32 * 0.21);
        let plan = cache.plan(sun, eye.as_dvec3(), origin, RADIUS, RESOLUTION, 1.0, false, f64::from(step) / 60.0);
        let near = near_cache.plan(&plan.view, plan.redraw, eye - origin, RESOLUTION).expect("a near picture");
        pictures += usize::from(near.redraw);
        let at = (near.view.project(block - origin).truncate() * 0.5 + 0.5) * near_resolution(RESOLUTION) as f32;
        let first = *first.get_or_insert(at);
        let drift = phase_apart(at, first);
        assert!(drift < 0.03, "step {step}: the block moved {drift} of a near texel inside its texel");
    }
    assert!(pictures > 1, "the walk never retook the near picture, so it only tested one");
}

/// **A leaf's shadow is made of the leaf's own texels, as fine as the
/// picture it is drawn into allows and no finer.** "Тени от листвы как
/// векторные блики и пятна": the casters cut the holes out of level one
/// through the linear sampler, and the near picture -- eighty texels a block
/// -- drew the round contours of that filtered alpha under fronds drawn in
/// square texels (`leaf_shadow_level`). Asked of every picture the settings
/// can make, main and near: the level's texel is no smaller than the
/// picture's (or a hole would land on a different texel each step of the
/// sun), the level under it would be (so it is the finest that holds), and
/// the near picture on a desktop is the leaf's full sixteen a block.
#[test]
fn a_leaf_shadow_is_cut_from_the_finest_level_the_picture_can_hold() {
    let picture = 16u32;
    let leaf_texel = |level: f32| 2f32.powf(level) / picture as f32;
    let origin = Vec3::new(39_261_248.0, 0.0, -1_698_336.0);
    let eye = Vec3::new(39_261_252.0, 71.5, -1_698_330.0);
    for resolution in crate::settings::SHADOW_RESOLUTIONS {
        for radius in crate::settings::SHADOW_DISTANCES {
            let main = LightView::new(sun_at(0.35), eye, origin, radius, resolution, 1.0);
            let near = NearCache::default().plan(&main, true, eye - origin, resolution).map(|near| near.view);
            for (name, view) in [("main", Some(main)), ("near", near)] {
                let Some(view) = view else { continue };
                let level = leaf_shadow_level(view.texel, picture);
                assert_eq!(level, level.round(), "{name} {resolution}/{radius}: a level is a whole number");
                assert!(
                    leaf_texel(level) >= view.texel * 0.999 || level == 4.0,
                    "{name} {resolution}/{radius}: level {level} holes are {} of a block in a picture of {} -- \
                     finer than its texel, and a different half of them survives every step of the sun",
                    leaf_texel(level),
                    view.texel
                );
                if level > 0.0 {
                    assert!(
                        leaf_texel(level - 1.0) < view.texel,
                        "{name} {resolution}/{radius}: level {level} where {} would still hold -- a coarser shadow \
                         than the picture can draw",
                        level - 1.0
                    );
                }
            }
        }
    }
    // The near picture the desktop takes, at the default and at the owner's
    // settings: the leaf's own sixteen a block.
    for (resolution, radius) in [(RESOLUTION, RADIUS), (8192, 192.0)] {
        let main = LightView::new(sun_at(0.35), eye, origin, radius, resolution, 1.0);
        let near = NearCache::default().plan(&main, true, eye - origin, resolution).expect("a near picture");
        if cfg!(not(target_os = "android")) {
            assert_eq!(leaf_shadow_level(near.view.texel, picture), 0.0, "{resolution}/{radius}: the near picture's leaves");
        }
    }
    // ...and the main one at the default keeps the level it always had.
    let main = LightView::new(sun_at(0.35), eye, origin, RADIUS, RESOLUTION, 1.0);
    if cfg!(not(target_os = "android")) {
        assert_eq!(leaf_shadow_level(main.texel, picture), 1.0);
    }
}

/// **Both casters with holes fetch the texel whole.** A filtered fetch above
/// level nought is the linear sampler's minification, and its cut-off draws
/// the smooth contour this whole change is about; the one filtered fetch
/// left is the "before" behind `opt::smooth_leaf_shadow`.
#[test]
fn the_shadow_casters_cut_leaves_out_by_whole_texels() {
    let source = include_str!("shader.wgsl");
    for entry in ["fn fs_shadow_plant(", "fn fs_shadow_cutout("] {
        let at = source.find(entry).unwrap_or_else(|| panic!("{entry} is gone"));
        let body = &source[at..at + source[at..].find("\n}").expect("the entry point ends")];
        assert!(body.contains("caster_alpha("), "{entry} does not cut its holes through caster_alpha");
        assert!(!body.contains("textureSample"), "{entry} filters the alpha it cuts holes by");
    }
    let at = source.find("fn caster_alpha(").expect("caster_alpha is gone");
    let body = &source[at..at + source[at..].find("\n}").expect("caster_alpha ends")];
    assert!(body.contains("textureLoad("), "caster_alpha does not fetch a whole texel");
    assert_eq!(body.matches("textureSample").count(), 1, "the filtered fetch is the opt switch's before, and only that");
}

/// **A figure's shadow keeps its edge; a crown's is read in the ground's
/// texels.** The shader reads a shadow at the middle of the receiver's texel
/// only where the caster stands higher than `TEXEL_SHADOW_FROM`
/// (`texel_snapped`), and that height is the tallest a figure stands --
/// `FIGURE_HEIGHT`, a tool over the head. Lower, and a player's shadow at
/// their feet would be the staircase the near picture was made to take away
/// ("превращаются в лесенку, а не чёткие векторные линии"); much higher, and
/// a palm on a rising beach kept its ripple (`desert_palm_0819`). Held to the
/// one number here so neither can move without the other.
#[test]
fn a_shadow_is_read_in_texels_only_above_the_tallest_figure() {
    let source = include_str!("shader.wgsl");
    let line = source
        .lines()
        .find(|line| line.starts_with("const TEXEL_SHADOW_FROM: f32 = "))
        .expect("shader.wgsl names the height a shadow is read in texels from");
    let height: f64 = line.trim_start_matches("const TEXEL_SHADOW_FROM: f32 = ").trim_end_matches(';').parse().expect("a number");
    assert_eq!(height, FIGURE_HEIGHT, "TEXEL_SHADOW_FROM is not the figure's height");
    // ...and both terrain entry points ask for it before anything reads the sun.
    for entry in ["fn fs_solid_shadowed(", "fn fs_cutout_shadowed("] {
        let at = source.find(entry).unwrap_or_else(|| panic!("{entry} is gone"));
        let body = &source[at..at + source[at..].find("\n}").expect("the entry point ends")];
        let set = body.find("texel_lookup = ").unwrap_or_else(|| panic!("{entry} never sets texel_lookup"));
        let read = body.find("shadowed_lambert(").expect("the entry point reads the sun");
        assert!(set < read, "{entry} reads the sun before it says where");
    }
}

/// A cache as `render` keeps it on ULTRA: a spare texture to take the next
/// step into, and the moving casters told -- none.
fn spare_cache() -> ShadowCache {
    let mut cache = ShadowCache::default();
    cache.set_spare(true);
    cache.movers(&[]);
    cache
}

/// The sun at the default day, `frame` frames of `fps` after 0.4.
fn sun_after(frame: u32, fps: f32) -> Vec3 {
    sun_at(0.4 + frame as f32 / (DAY_SECONDS * fps))
}

#[test]
fn with_a_spare_the_sun_s_step_is_a_swap_and_never_a_whole_picture_after_the_first() {
    // **"4 кадра в секунду по 24 мс."** At ULTRA the whole picture was
    // retaken on the frame the sun stepped, four times a second; with the
    // spare it is assembled a strip at a time between the steps and only
    // swapped in on the step. The first picture and the first step -- which
    // is what says which way the sun goes -- are whole, and nothing after.
    let (origin, eye) = (Vec3::ZERO, DVec3::new(8.0, 70.0, 8.0));
    let mut cache = spare_cache();
    let (mut whole, mut swaps, mut most, mut strips) = (0, 0, 0, 0u32);
    for frame in 0..1200 {
        let plan = cache.plan(sun_after(frame, 60.0), eye, origin, 192.0, 8192, 1.0, false, f64::from(frame) / 60.0);
        whole += u32::from(plan.redraw);
        if plan.swapped {
            swaps += 1;
            assert_eq!(strips, SPARE_PIECES, "frame {frame}: a spare of {strips} strips was swapped in");
            assert!(plan.patches.is_empty(), "frame {frame}: nothing changed, and the swap patched {:?}", plan.patches);
            strips = 0;
        }
        if plan.redraw {
            strips = 0;
        }
        if let Some(spare) = &plan.spare {
            most = most.max(spare.pieces.len());
            strips += spare.pieces.len() as u32;
        }
    }
    assert!(whole <= 2, "twenty seconds of sun took {whole} whole pictures");
    assert!(swaps >= 75, "twenty seconds of sun -- eighty steps -- swapped in {swaps} spares");
    assert_eq!(most, 1, "at sixty frames a second a frame drew {most} strips");
}

#[test]
fn a_spare_swapped_in_is_the_picture_a_whole_retake_would_have_taken() {
    // **The picture must not change**: the same step, the same centre, the
    // same camera to the last bit, on every frame -- a cache with a spare
    // beside one without, the player standing.
    let (origin, eye) = (Vec3::new(1_000_000.0, 0.0, 1_000_000.0), DVec3::new(1_000_008.5, 72.0, 1_000_008.5));
    let (mut with, mut without) = (spare_cache(), ShadowCache::default());
    without.movers(&[]);
    for frame in 0..600 {
        let (sun, now) = (sun_after(frame, 60.0), f64::from(frame) / 60.0);
        let a = with.plan(sun, eye, origin, 192.0, 8192, 1.0, false, now);
        let b = without.plan(sun, eye, origin, 192.0, 8192, 1.0, false, now);
        assert_eq!(a.view.view_proj, b.view.view_proj, "frame {frame}: the spare's picture is not the whole retake's");
        assert_eq!(a.swapped || a.redraw, b.redraw, "frame {frame}: the step came on a different frame");
    }
}

#[test]
fn a_chunk_changed_in_a_strip_already_drawn_comes_in_again_with_the_swap_and_one_in_a_strip_to_come_does_not() {
    let (origin, eye) = (Vec3::ZERO, DVec3::new(8.0, 70.0, 8.0));
    let mut cache = spare_cache();
    let mut frame = 0;
    let plan_at = |cache: &mut ShadowCache, frame: u32| {
        cache.plan(sun_after(frame, 60.0), eye, origin, 192.0, 8192, 1.0, false, f64::from(frame) / 60.0)
    };
    // Until a spare is part drawn.
    while cache.spare.as_ref().is_none_or(|spare| spare.pieces < 3 || spare.pieces >= SPARE_PIECES) {
        plan_at(&mut cache, frame);
        frame += 1;
        assert!(frame < 600, "no spare was ever part drawn");
    }
    // Clip y is the picture's z negated, so the top strips -- drawn first --
    // are north of the eye, and the bottom ones south.
    let north = (DVec3::new(0.0, 0.0, -160.0), DVec3::new(16.0, 90.0, -144.0));
    let south = (DVec3::new(0.0, 0.0, 144.0), DVec3::new(16.0, 90.0, 160.0));
    cache.touch(north.0, north.1);
    cache.touch(south.0, south.1);
    let north_rect = cache.spare.as_ref().and_then(|spare| spare.drawn.rect(north.0, north.1)).expect("the north chunk casts into the spare");
    loop {
        let plan = plan_at(&mut cache, frame);
        frame += 1;
        assert!(!plan.redraw, "frame {frame}: two chunks retook the whole picture");
        if plan.swapped {
            assert_eq!(plan.patches.len(), 1, "the swap patched {:?}", plan.patches);
            let got = plan.patches[0];
            assert!(
                patches_meet(got, north_rect.map(|v| v as f32)) && (got[0] - north_rect[0] as f32).abs() < 1e-6,
                "the swap patched {got:?}, not the north chunk at {north_rect:?}"
            );
            break;
        }
        assert!(frame < 600, "the spare never came in");
    }
}

#[test]
fn walking_past_the_margin_starts_the_spare_again_and_the_picture_always_holds_the_eye() {
    // The spare is placed from the picture's centre; a walk that retakes
    // the picture whole moves that centre, and a spare placed from the old
    // one would be refused at the swap. Started again, and whatever the
    // frame, the eye is inside the picture it reads.
    let origin = Vec3::ZERO;
    let mut cache = spare_cache();
    let (mut whole, mut swaps) = (0, 0);
    for frame in 0..1200u32 {
        // 4.3 blocks a second, east.
        let eye = DVec3::new(8.0 + 4.3 * f64::from(frame) / 60.0, 70.0, 8.0);
        let plan = cache.plan(sun_after(frame, 60.0), eye, origin, 192.0, 8192, 1.0, false, f64::from(frame) / 60.0);
        whole += u32::from(plan.redraw);
        swaps += u32::from(plan.swapped);
        let drawn = cache.drawn.expect("a picture");
        assert!(drawn.slid(eye) <= f64::from(MARGIN), "frame {frame}: the eye is {} from the picture's centre", drawn.slid(eye));
    }
    // 86 blocks: about ten walks past the margin, and the other seventy-odd
    // steps swapped.
    assert!(whole <= 14, "twenty seconds of walking took {whole} whole pictures");
    assert!(swaps >= 55, "twenty seconds of walking swapped in only {swaps} spares");
}

#[test]
fn at_twelve_frames_a_second_the_step_waits_for_its_spare_rather_than_taking_the_whole_picture() {
    let (origin, eye) = (Vec3::ZERO, DVec3::new(8.0, 70.0, 8.0));
    let mut cache = spare_cache();
    let (mut whole, mut swaps) = (0, 0);
    for frame in 0..240 {
        let plan = cache.plan(sun_after(frame, 12.0), eye, origin, 192.0, 8192, 1.0, false, f64::from(frame) / 12.0);
        whole += u32::from(plan.redraw);
        swaps += u32::from(plan.swapped);
        // The shadows' sun is never more than a step and a half from the sun.
        let apart = cache.drawn.expect("a picture").sun.turned(sun_after(frame, 12.0)).abs();
        assert!(apart < 1.5, "frame {frame}: the shadows are {apart} steps behind the sun");
    }
    assert!(whole <= 2, "twenty seconds at twelve frames a second took {whole} whole pictures");
    assert!(swaps >= 75, "and swapped in {swaps} spares");
}

#[test]
fn a_cache_with_no_spare_texture_or_no_word_of_the_movers_plans_no_strips() {
    let (origin, eye) = (Vec3::ZERO, DVec3::new(8.0, 70.0, 8.0));
    let mut untold = ShadowCache::default();
    untold.set_spare(true);
    let mut plain = ShadowCache::default();
    plain.movers(&[]);
    for frame in 0..600 {
        let (sun, now) = (sun_after(frame, 60.0), f64::from(frame) / 60.0);
        for cache in [&mut untold, &mut plain] {
            let plan = cache.plan(sun, eye, origin, 192.0, 8192, 1.0, false, now);
            assert!(plan.spare.is_none() && !plan.swapped, "frame {frame}: a cache that cannot swap planned a spare");
        }
    }
}

/// A cache with a near spare beside the spare, as `render` keeps it on
/// ULTRA.
fn near_spare_cache() -> ShadowCache {
    let mut cache = spare_cache();
    cache.set_near_spare(true);
    cache
}

#[test]
fn with_a_near_spare_every_swap_brings_the_near_picture_and_it_is_the_one_a_whole_retake_would_place() {
    // **The near picture is no longer retaken whole on the swap frame**:
    // "остался скачок ближней картины на кадре подмены" -- 10-12 ms, the
    // worst frame left. Standing still, every swap brings its near picture,
    // drawn a strip a frame in step with the main strips, and the near
    // camera it gives is the one a whole retake would have laid out, to the
    // bit.
    let (origin, eye) = (Vec3::new(1_000_000.0, 0.0, 1_000_000.0), DVec3::new(1_000_008.5, 72.0, 1_000_008.5));
    let eye_relative = (eye - origin.as_dvec3()).as_vec3();
    let mut cache = near_spare_cache();
    let (mut kept, mut retaken) = (NearCache::default(), NearCache::default());
    let (mut swaps, mut brought, mut most) = (0, 0, 0);
    for frame in 0..1200 {
        let plan = cache.plan(sun_after(frame, 60.0), eye, origin, 192.0, 8192, 1.0, false, f64::from(frame) / 60.0);
        if let Some(near) = plan.spare.as_ref().and_then(|spare| spare.near.as_ref()) {
            most = most.max(near.pieces.len());
        }
        if let Some(swap) = &plan.near_swap {
            kept.adopt(swap);
            assert!(swap.patches.is_empty(), "frame {frame}: nothing changed, and the near swap patched {:?}", swap.patches);
        }
        let a = kept.plan(&plan.view, plan.redraw || (plan.swapped && plan.near_swap.is_none()), eye_relative, 8192).expect("a near picture");
        let b = retaken.plan(&plan.view, plan.redraw || plan.swapped, eye_relative, 8192).expect("a near picture");
        assert_eq!(a.view.view_proj, b.view.view_proj, "frame {frame}: the near spare's picture is not the whole retake's");
        assert_eq!(a.uniform, b.uniform, "frame {frame}: the receivers would read the near spare elsewhere");
        if plan.swapped {
            swaps += 1;
            brought += u32::from(plan.near_swap.is_some());
            assert!(!a.redraw, "frame {frame}: the near picture was retaken whole on a swap that brought it");
        }
    }
    assert!(swaps >= 75, "twenty seconds of sun swapped in {swaps} spares");
    assert_eq!(brought, swaps, "only {brought} of {swaps} swaps brought their near picture");
    assert_eq!(most, 1, "at sixty frames a second a frame drew {most} near strips");
}

#[test]
fn a_chunk_changed_under_a_near_strip_already_drawn_comes_in_with_the_near_swap() {
    // The main spare's list does not hold it: a near strip is not the main
    // strip of the same number, and a chunk twenty blocks north of the eye
    // is in the third near strip and the fourth main one.
    let (origin, eye) = (Vec3::ZERO, DVec3::new(8.0, 70.0, 8.0));
    let mut cache = near_spare_cache();
    let mut frame = 0;
    let plan_at = |cache: &mut ShadowCache, frame: u32| {
        cache.plan(sun_after(frame, 60.0), eye, origin, 192.0, 8192, 1.0, false, f64::from(frame) / 60.0)
    };
    let near_pieces = |cache: &ShadowCache| cache.spare.as_ref().and_then(|spare| spare.near.as_ref()).map_or(0, |near| near.pieces);
    while !(3..SPARE_PIECES).contains(&near_pieces(&cache)) {
        plan_at(&mut cache, frame);
        frame += 1;
        assert!(frame < 600, "no near spare was ever part drawn");
    }
    let north = (DVec3::new(4.0, 68.0, -12.0), DVec3::new(6.0, 72.0, -10.0));
    cache.touch(north.0, north.1);
    loop {
        let plan = plan_at(&mut cache, frame);
        frame += 1;
        assert!(!plan.redraw, "frame {frame}: one chunk retook the whole picture");
        if plan.swapped {
            assert!(plan.patches.is_empty(), "the main swap patched {:?}, from a chunk under none of its strips", plan.patches);
            let swap = plan.near_swap.expect("the near picture came in with the swap");
            assert_eq!(swap.patches.len(), 1, "the near swap patched {:?}", swap.patches);
            // North of the eye is up in the picture.
            assert!(swap.patches[0][1] > 0.25, "the near swap patched {:?}, south of the eye", swap.patches[0]);
            break;
        }
        assert!(frame < 600, "the spare never came in");
    }
}

#[test]
fn a_near_spare_left_by_the_eye_is_placed_again_and_one_not_finished_is_no_swap_of_it() {
    // Walking at a gallop -- fifteen blocks a second -- the eye leaves a
    // near spare's centre before its strips are done. It is placed again
    // round the eye, and a swap that finds it unfinished brings the main
    // picture alone, which retakes the near one whole as before: never a
    // near picture the eye is not inside.
    let origin = Vec3::ZERO;
    let mut cache = near_spare_cache();
    let mut near = NearCache::default();
    let (mut swaps, mut brought) = (0, 0);
    for frame in 0..1200u32 {
        let eye = DVec3::new(8.0 + 15.0 * f64::from(frame) / 60.0, 70.0, 8.0);
        let eye_relative = (eye - origin.as_dvec3()).as_vec3();
        let plan = cache.plan(sun_after(frame, 60.0), eye, origin, 192.0, 8192, 1.0, false, f64::from(frame) / 60.0);
        if let Some(swap) = &plan.near_swap {
            near.adopt(swap);
        }
        let main_redrawn = plan.redraw || (plan.swapped && plan.near_swap.is_none());
        near.plan(&plan.view, main_redrawn, eye_relative, 8192).expect("a near picture");
        let drawn = near.drawn.expect("a near picture");
        assert!(drawn.off(&plan.view, eye_relative) <= NEAR_RECENTRE, "frame {frame}: the eye is off its near picture");
        swaps += u32::from(plan.swapped);
        brought += u32::from(plan.near_swap.is_some());
    }
    assert!(swaps >= 40, "twenty seconds of galloping swapped in only {swaps} spares");
    assert!(brought * 2 >= swaps, "only {brought} of {swaps} swaps brought their near picture at a gallop");
}

#[test]
fn a_cache_with_no_near_spare_texture_plans_no_near_strips_and_brings_no_near_picture() {
    let (origin, eye) = (Vec3::ZERO, DVec3::new(8.0, 70.0, 8.0));
    let mut cache = spare_cache();
    for frame in 0..600 {
        let plan = cache.plan(sun_after(frame, 60.0), eye, origin, 192.0, 8192, 1.0, false, f64::from(frame) / 60.0);
        assert!(plan.near_swap.is_none(), "frame {frame}: a cache with no near spare brought one");
        assert!(plan.spare.as_ref().is_none_or(|spare| spare.near.is_none()), "frame {frame}: and planned its strips");
    }
}

#[test]
fn the_spare_s_strips_cover_the_picture_row_for_row_with_no_gap_and_no_overlap() {
    for resolution in [4096, 8192] {
        let mut next_row = 0;
        for k in 0..SPARE_PIECES {
            let [x, y, width, height] = patch_scissor(spare_strip(k), resolution).expect("a strip holds texels");
            assert_eq!((x, width), (0, resolution), "strip {k} at {resolution} is not the picture's width");
            assert_eq!(y, next_row, "strip {k} at {resolution} starts at row {y}, not {next_row}");
            next_row = y + height;
        }
        assert_eq!(next_row, resolution, "the strips at {resolution} stop at row {next_row}");
    }
}

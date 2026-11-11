//! The cache's spare -- the next step's picture taken ahead in strips, main
//! and near -- held to the picture a whole retake would have taken. Moved
//! from the game's `shadow_tests.rs` at step 8b-2c with the cache; the other
//! shadow tests stay there, beside the sun, the settings rows and the
//! meshes they read.

use super::*;

/// A day's length in seconds, for the sun to move at a game's pace.
const DAY_SECONDS: f32 = 900.0;

/// The sun at `time_of_day`: the circle the engine's sky rides
/// (`sky::sun_direction`), which is the one a game's `Sky` hands over.
fn sun_at(time_of_day: f32) -> Vec3 {
    crate::sky::sun_direction(time_of_day)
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

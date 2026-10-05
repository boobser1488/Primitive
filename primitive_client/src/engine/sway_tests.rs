use super::*;

fn gale() -> Breeze {
    Breeze::at(Wind { toward: 0.7, strength: 1.0 }, Sway::Full, [1_000_000.0, 0.0, -2_000_000.0], 12_345.6)
}

#[test]
fn the_root_of_a_stem_never_moves_in_any_wind() {
    for sway in [Sway::Off, Sway::Gentle, Sway::Full] {
        let breeze = Breeze::at(Wind { toward: 2.1, strength: 1.0 }, sway, [5.0, 0.0, 9.0], 77.0);
        for x in -20..20 {
            for z in -20..20 {
                let at = [x as f32 * 0.37, 64.0, z as f32 * 0.53];
                assert_eq!(breeze.offset(at, 0), [0.0; 3], "a root at {at:?} moved");
            }
        }
    }
}

#[test]
fn the_tip_of_a_tuft_leans_the_way_the_wind_blows() {
    let breeze = gale();
    let tip = breeze.offset([3.0, 60.0, 4.0], SWAY_STEPS);
    let along = tip[0] * breeze.toward[0] + tip[2] * breeze.toward[1];
    assert!(along > 0.05, "a tip in a gale leant {along} blocks down-wind");
    assert!(along < 0.4, "a tip in a gale leant {along} blocks -- flattened, not bent");
    assert!(tip[1] < 0.0, "a bent tip did not sink on its arc");
}

#[test]
fn a_calm_is_a_calm_and_off_is_off() {
    let still = Breeze::at(Wind { toward: 1.0, strength: 0.0 }, Sway::Full, [0.0; 3], 10.0);
    assert_eq!(still.offset([1.0, 1.0, 1.0], SWAY_STEPS), [0.0; 3]);
    let off = Breeze::at(Wind { toward: 1.0, strength: 1.0 }, Sway::Off, [0.0; 3], 10.0);
    assert_eq!(off.offset([1.0, 1.0, 1.0], SWAY_STEPS), [0.0; 3]);
    let gentle = Breeze::at(Wind { toward: 1.0, strength: 1.0 }, Sway::Gentle, [0.0; 3], 10.0);
    let full = Breeze::at(Wind { toward: 1.0, strength: 1.0 }, Sway::Full, [0.0; 3], 10.0);
    let size = |o: [f32; 3]| (o[0] * o[0] + o[2] * o[2]).sqrt();
    assert!(size(gentle.offset([1.0, 1.0, 1.0], SWAY_STEPS)) < size(full.offset([1.0, 1.0, 1.0], SWAY_STEPS)));
}

#[test]
fn neighbouring_tufts_do_not_swing_in_step() {
    // Sixteen tufts in a row, one a block, watched over a second: if
    // they moved as one sheet every pair would have the same offset at
    // every moment.
    let mut differs = 0;
    for frame in 0..30 {
        let breeze = Breeze::at(Wind { toward: 0.3, strength: 0.8 }, Sway::Full, [0.0; 3], frame as f64 / 30.0);
        let tips: Vec<[f32; 3]> = (0..16).map(|x| breeze.offset([x as f32 + 0.5, 70.0, 0.5], 8)).collect();
        differs += tips.windows(2).filter(|w| (w[0][0] - w[1][0]).abs() + (w[0][2] - w[1][2]).abs() > 0.004).count();
    }
    assert!(differs > 30 * 15 / 2, "only {differs} of {} neighbouring pairs differed", 30 * 15);
}

#[test]
fn a_gust_runs_down_wind() {
    // Where the gust is deepest along a line down-wind, a moment later
    // is further down-wind.
    let crest = |seconds: f64| {
        let breeze = Breeze::at(Wind { toward: 0.0, strength: 1.0 }, Sway::Full, [0.0; 3], seconds);
        (0..220).map(|i| i as f32 * 0.1).max_by(|a, b| breeze.gust([*a, 70.0, 0.0]).total_cmp(&breeze.gust([*b, 70.0, 0.0]))).unwrap()
    };
    let (now, later) = (crest(10.0), crest(10.5));
    let moved = (later - now).rem_euclid(GUST_LENGTH as f32);
    assert!((1.0..6.0).contains(&moved), "the gust's crest moved {moved} blocks in half a second");
}

#[test]
fn moving_the_render_origin_does_not_move_the_grass() {
    // The same world point, drawn round two origins sixteen blocks
    // apart: the bend must be the same, or every step the origin takes
    // would jerk the whole meadow.
    let wind = Wind { toward: 1.3, strength: 0.9 };
    let a = Breeze::at(wind, Sway::Full, [1_000_000.0, 0.0, 500_000.0], 99.0);
    let b = Breeze::at(wind, Sway::Full, [1_000_016.0, 0.0, 500_000.0], 99.0);
    let here = a.offset([20.5, 70.0, 3.25], SWAY_STEPS);
    let there = b.offset([4.5, 70.0, 3.25], SWAY_STEPS);
    for i in 0..3 {
        assert!((here[i] - there[i]).abs() < 1e-3, "{here:?} against {there:?}");
    }
}

#[test]
fn the_shader_bends_by_the_numbers_this_file_names() {
    let shader = include_str!("shader.wgsl");
    for (name, value) in Breeze::named_constants() {
        let line = shader
            .lines()
            .find(|l| l.trim_start().starts_with(&format!("const {name}:")))
            .unwrap_or_else(|| panic!("shader.wgsl has no `const {name}`"));
        let number: f64 = line
            .split('=')
            .nth(1)
            .and_then(|v| v.trim().trim_end_matches(';').trim_end_matches('u').parse().ok())
            .unwrap_or_else(|| panic!("could not read the number in `{line}`"));
        assert!((number - value).abs() < 1e-4, "{name} is {number} in the shader and {value} here");
    }
}

#[test]
fn a_reach_fits_its_bits_and_leaves_the_layer_alone() {
    assert_eq!(reach_bits(0.0), 0);
    assert_eq!(reach_bits(5.0), SWAY_STEPS << SWAY_SHIFT);
    let top = crate::engine::mesh::LAYER_TOP_SHIFT;
    assert!(SWAY_SHIFT + 4 <= 19 && 19 < top, "the reach and the cover bit must sit below the layer's top bits");
    assert_eq!(reach_bits(1.0) & COVER_BIT, 0);
}

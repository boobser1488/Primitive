use super::*;

#[test]
fn the_same_seed_is_the_same_sky_and_two_seeds_are_two_skies() {
    let (a, again, b) = (StarField::generate(1337), StarField::generate(1337), StarField::generate(1338));
    assert_eq!(a.stars, again.stars, "one seed made two different lists of stars");
    assert!(a.texels == again.texels, "one seed painted two different pictures");
    assert!(a.texels != b.texels, "seeds 1337 and 1338 share a sky");
    // Not merely different somewhere: the bright stars, the ones a
    // player would recognise, are not in the same places.
    let bright = |field: &StarField| -> Vec<(u32, u32, u32)> {
        field.stars.iter().filter(|s| s.light.iter().cloned().fold(0.0, f32::max) > 0.9).map(|s| cell_of(s.dir)).collect()
    };
    let (bright_a, bright_b) = (bright(&a), bright(&b));
    let shared = bright_a.iter().filter(|c| bright_b.contains(c)).count();
    assert!(shared * 4 < bright_a.len(), "{shared} of {} bright stars are where the other seed has one", bright_a.len());
    assert!((a.band_normal.dot(b.band_normal)).abs() < 0.999, "both seeds' bands run the same way");
}

#[test]
fn every_world_has_its_pole_star_on_the_pole_and_its_pointers_lined_up_on_it() {
    for seed in [0, 1, 1337, 99_999] {
        let field = StarField::generate(seed);
        assert_eq!(field.stars[0].dir, POLE, "seed {seed}: the first star is not the pole star");
        let (face, column, row) = cell_of(POLE);
        assert_eq!((column, row), (STAR_GRID, STAR_GRID), "the pole is not in the middle of its cell");
        let i = ((face * FACE_CELLS + row) * FACE_CELLS + column) as usize * 4;
        assert!(field.texels[i..i + 3].iter().any(|&b| b > 150), "seed {seed}: no star painted on the pole");
        // The bowl's far side, extended, runs to the pole.
        let pointer = &field.figures[0];
        let (near, far) = (field.stars[pointer[0]].dir, field.stars[pointer[1]].dir);
        let plane = near.cross(far).normalize();
        assert!(plane.dot(POLE).abs() < 0.01, "seed {seed}: the pointers do not point at the pole");
    }
}

#[test]
fn a_figure_s_stars_are_bright_and_each_has_a_cell_of_its_own() {
    let field = StarField::generate(7);
    assert_eq!(field.figures.len(), FIGURES + 1);
    for figure in &field.figures {
        let cells: Vec<_> = figure.iter().map(|&i| cell_of(field.stars[i].dir)).collect();
        for (i, a) in cells.iter().enumerate() {
            assert!(!cells[i + 1..].contains(a), "two stars of one figure share a cell");
        }
        for &i in figure {
            let lead = field.stars[i].light.iter().cloned().fold(0.0, f32::max);
            assert!(lead > LEVELS[3], "a figure has a star of {lead}, as faint as the field");
            assert!(field.stars[i].big, "a figure's star is drawn the size of a field star");
        }
    }
}

#[test]
fn the_band_is_a_band_and_not_a_veil() {
    // Bright along its own great circle, dark a quarter turn off it.
    let field = StarField::generate(42);
    let (face, column, row) = cell_of(field.band_normal);
    let i = ((face * FACE_CELLS + row) * FACE_CELLS + column) as usize * 4 + 3;
    assert_eq!(field.texels[i], 0, "the band's pole is inside the band");
    let lit = field.texels.chunks(4).filter(|t| t[3] > 0).count();
    let share = lit as f32 / (field.texels.len() / 4) as f32;
    assert!((0.08..0.45).contains(&share), "the band covers {share:.2} of the sky");
}

#[test]
fn a_cell_s_middle_falls_in_that_cell() {
    for face in 0..FACES {
        // Not the outermost row and column: those are half cells whose
        // middles lie on the face's edge, where the neighbouring face
        // wins the tie -- in the shader as here.
        for (column, row) in [(1, 1), (1, 299), (STAR_GRID, STAR_GRID), (17, 233), (299, 1)] {
            assert_eq!(cell_of(cell_centre(face, column, row)), (face, column, row));
        }
    }
}

#[test]
fn the_pole_star_stands_as_high_as_the_latitude_due_north_all_night() {
    for latitude in [-60.0f32, -20.0, 0.0, 15.0, 45.0, 72.0, 89.0] {
        for hour in [0.0f32, 0.13, 0.5, 0.77] {
            for day in [0.0f32, 9.5, 31.0] {
                let frame = sky_frame(hour, day + hour, latitude);
                let pole = to_world(frame, POLE);
                let elevation = pole.y.clamp(-1.0, 1.0).asin().to_degrees();
                assert!((elevation - latitude).abs() < 0.05, "at {latitude} the pole stands at {elevation}");
                if latitude.abs() < 89.0 {
                    assert!(pole.x.abs() < 1e-4 && pole.z < 0.0, "at {latitude} the pole is not due north: {pole}");
                }
            }
        }
    }
}

#[test]
fn the_stars_turn_the_way_the_sun_does() {
    // The axis a star on the sky's equator turns about between two
    // close hours, seen from the equator, against the sun's. The sun's
    // circle is tilted a quarter toward the south, so its axis is
    // fourteen degrees off the true one; the sense is what this holds,
    // and the old shader had it backwards.
    let star = Vec3::X;
    let at = |hour: f32| to_world(sky_frame(hour, 3.0 + hour, 0.0), star);
    let axis = at(0.25).cross(at(0.26)).normalize();
    let sun_axis = sun_dir(0.25).cross(sun_dir(0.26)).normalize();
    assert!(axis.dot(sun_axis) > 0.9, "the stars turn about {axis}, the sun about {sun_axis}");
}

fn sun_dir(hour: f32) -> Vec3 {
    -crate::engine::sky::Sky::new(hour, 1200.0).sun_direction()
}

/// **The sky has to compile for a phone, and only a phone would find
/// out that it does not.** The seeded sky brought the shader its first
/// `textureLoad` with no sampler beside it and its first private array
/// indexed by a run-time number (the moon's rows), and GLES is where
/// both of those are rewritten the most. So the sky's fragment stage is
/// written out as GLSL ES 3.0, as wgpu's GL backend hands it to an
/// Android driver, at every lighting step.
#[test]
fn the_sky_shader_compiles_for_a_phone() {
    use naga::back::glsl;
    use naga::valid::{Capabilities, ValidationFlags, Validator};
    let source = include_str!("sky.wgsl");
    for step in 0..3u32 {
        let text = source.replacen("const LIGHTING: u32 = 0u;", &format!("const LIGHTING: u32 = {step}u;"), 1);
        let module = naga::front::wgsl::parse_str(&text).unwrap_or_else(|e| panic!("sky.wgsl failed to parse:
{}", e.emit_to_string(&text)));
        let info = Validator::new(ValidationFlags::all(), Capabilities::empty())
            .validate(&module)
            .unwrap_or_else(|e| panic!("sky.wgsl at step {step} needs more than a phone offers: {e:?}"));
        let options = glsl::Options { version: glsl::Version::Embedded { version: 300, is_webgl: false }, ..Default::default() };
        for (stage, entry) in [(naga::ShaderStage::Vertex, "vs_sky"), (naga::ShaderStage::Fragment, "fs_sky")] {
            let pipeline = glsl::PipelineOptions { shader_stage: stage, entry_point: entry.to_string(), multiview: None };
            let mut out = String::new();
            glsl::Writer::new(&mut out, &module, &info, &options, &pipeline, naga::proc::BoundsCheckPolicies::default())
                .and_then(|mut writer| writer.write().map(|_| ()))
                .unwrap_or_else(|e| panic!("{entry} at step {step} cannot be written as GLSL ES: {e:?}"));
            assert!(out.contains("void main"), "{entry} wrote no entry point");
        }
    }
}

#[test]
fn the_star_grid_is_the_shader_s_grid() {
    let source = include_str!("sky.wgsl");
    let grid: f32 = source
        .split("const STAR_GRID: f32 = ")
        .nth(1)
        .and_then(|rest| rest.split(';').next())
        .and_then(|value| value.trim().parse().ok())
        .expect("sky.wgsl declares STAR_GRID");
    assert_eq!(grid, STAR_GRID as f32, "the picture is painted on another grid than the shader reads");
}

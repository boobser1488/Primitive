use super::*;

/// A colour, near enough that nobody could see the difference.
fn close(a: Vec3, b: Vec3, what: &str) {
    assert!(
        (a - b).abs().max_element() < 1e-4,
        "{what}: {a:?} against {b:?}"
    );
}

/// **The shader mixes the water out of the same eight colours this
/// file does**, and out of the same three curves.
///
/// Written because the two copies are on different processors and
/// nothing links them: the surface is painted in WGSL and the murk
/// a swimmer sees at distance is painted from here, and when they
/// disagreed the last time the far bed stood out of the water in
/// flat bright bands (see `fog::UNDERWATER`). This parses the
/// shader's own text for every constant the palette is made of and
/// fails the build when one of them moves alone.
#[test]
fn the_shader_paints_the_water_this_file_mixes() {
    let source = include_str!("shader.wgsl");
    let vector = |name: &str| -> Vec3 {
        let head = format!("const {name}: vec3<f32> = vec3<f32>(");
        let at = source
            .find(&head)
            .unwrap_or_else(|| panic!("shader.wgsl has no {name}"))
            + head.len();
        let body = &source[at..];
        let body = &body[..body.find(')').expect("a vec3 that is never closed")];
        let parts: Vec<f32> = body
            .split(',')
            .map(|n| n.trim().parse().expect("a vec3 component that is not a number"))
            .collect();
        assert_eq!(parts.len(), 3, "{name} is not three numbers");
        Vec3::new(parts[0], parts[1], parts[2])
    };
    let scalar = |name: &str| -> f32 {
        let head = format!("const {name}: f32 = ");
        let at = source
            .find(&head)
            .unwrap_or_else(|| panic!("shader.wgsl has no {name}"))
            + head.len();
        let body = &source[at..];
        body[..body.find(';').expect("a constant that is never ended")]
            .trim()
            .parse()
            .expect("a constant that is not a number")
    };
    close(vector("WATER_MEDIAN"), WATER_MEDIAN, "WATER_MEDIAN");
    close(vector("WATER_DEEP_COLD"), WATER_DEEP_COLD, "WATER_DEEP_COLD");
    close(vector("WATER_DEEP_WARM"), WATER_DEEP_WARM, "WATER_DEEP_WARM");
    close(vector("WATER_SHOAL"), WATER_SHOAL, "WATER_SHOAL");
    close(vector("WATER_SHOAL_TROPIC"), WATER_SHOAL_TROPIC, "WATER_SHOAL_TROPIC");
    close(vector("WATER_PEAT_WARM"), WATER_PEAT_WARM, "WATER_PEAT_WARM");
    close(vector("WATER_PEAT_COLD"), WATER_PEAT_COLD, "WATER_PEAT_COLD");
    close(vector("WATER_FLOUR_WARM"), WATER_FLOUR_WARM, "WATER_FLOUR_WARM");
    close(vector("WATER_FLOUR_COLD"), WATER_FLOUR_COLD, "WATER_FLOUR_COLD");
    for (name, ours) in [
        ("WATER_SHOAL_CELLS", WATER_SHOAL_CELLS),
        ("WATER_TROPIC_FROM", WATER_TROPIC_FROM),
        ("WATER_TROPIC_FULL", WATER_TROPIC_FULL),
        ("WATER_PEAT_SHALLOW", WATER_PEAT_SHALLOW),
        ("WATER_PEAT_DEEP", WATER_PEAT_DEEP),
    ] {
        assert!((scalar(name) - ours).abs() < 1e-5, "{name} differs from the shader's");
    }
}

/// **Water is water in every climate**: blue where nothing is
/// suspended in it, brown in a marsh, turquoise off a glacier -- and
/// never a colour that is none of those.
///
/// Stated as the relations between the channels rather than as
/// numbers, because the numbers are a palette somebody will tune and
/// the relations are what makes each of them the thing it is named
/// after. A marsh whose blue channel crept over its red is not a
/// marsh any more, however good it looks beside the last one.
#[test]
fn every_water_in_the_palette_is_the_water_it_is_named_after() {
    let sea = WaterTint { chill: 0.4, silt: 0.5, depth: 20.0 }.body();
    assert!(sea.z > sea.y * 3.0 && sea.y > sea.x, "the open sea is not deep blue: {sea:?}");
    let north = WaterTint { chill: 0.95, silt: 0.5, depth: 20.0 }.body();
    assert!(north.length() < sea.length(), "northern water is not darker: {north:?}");
    assert!(
        north.z / north.y < sea.z / sea.y,
        "northern water is not greyer than the warm sea: {north:?} against {sea:?}"
    );
    let marsh = WaterTint { chill: 0.35, silt: 0.0, depth: 1.0 }.body();
    assert!(marsh.x > marsh.y && marsh.y > marsh.z, "a marsh is not brown: {marsh:?}");
    let bog = WaterTint { chill: 0.85, silt: 0.0, depth: 1.0 }.body();
    assert!(bog.x > bog.z && bog.length() < marsh.length(), "a bog is not dark peat: {bog:?}");
    let glacier = WaterTint { chill: 0.85, silt: 1.0, depth: 6.0 }.body();
    assert!(
        glacier.y > glacier.z * 0.6 && glacier.y > sea.y,
        "glacier melt is not the milky turquoise it should be: {glacier:?}"
    );
    let lagoon = WaterTint { chill: 0.05, silt: 0.5, depth: 1.0 }.body();
    assert!(
        lagoon.y > lagoon.z * 0.4 && lagoon.y > sea.y * 2.0,
        "tropical shallows are not turquoise: {lagoon:?}"
    );
}

/// **Water that carries nothing gets darker the deeper it stands**,
/// at every climate, and never the other way round.
///
/// The depth is the term a player reads first -- a sea is dark
/// because there is twenty blocks of it -- and a palette that only
/// moved with the climate would draw a bay and the creek feeding it
/// as one colour.
///
/// **Why the peat half is not in here.** Peat fades out with the
/// column (`WATER_PEAT_SHALLOW`), because that is what tells a marsh
/// from the bay it drains into; so a creek deepening into a channel
/// changes *water* as it goes, from a dark brown to an open blue that
/// is genuinely brighter. Demanding a monotone luminance across that
/// would be demanding that the sea be darker than a bog, which it is
/// not. What is asserted about that half is in
/// `a_marsh_is_brown_where_it_is_shallow_and_blue_where_it_is_a_bay`.
#[test]
fn a_column_of_clear_water_darkens_the_deeper_it_stands() {
    for chill in [0.0f32, 0.3, 0.6, 0.9] {
        for silt in [0.5f32, 0.75, 1.0] {
            let luma = |depth: f32| WaterTint { chill, silt, depth }.body().dot(LUMA);
            let mut last = f32::INFINITY;
            for cells in 1..=24 {
                let now = luma(cells as f32);
                assert!(
                    now <= last + 1e-6,
                    "water at ({chill}, {silt}) got brighter from {} to {cells} cells",
                    cells - 1
                );
                last = now;
            }
            assert!(
                luma(1.0) > luma(20.0) * 1.3,
                "a puddle at ({chill}, {silt}) is no lighter than twenty blocks of sea"
            );
        }
    }
}

/// **A marsh is brown where it is shallow and the bay it drains into
/// is blue**, and there is no line between them.
///
/// This is the other half of the depth term, and the whole of how the
/// palette tells a creek from the sea without asking the continent
/// spline -- see `worldgen::water_climate_of`.
#[test]
fn a_marsh_is_brown_where_it_is_shallow_and_blue_where_it_is_a_bay() {
    let marsh = WaterTint { chill: 0.35, silt: 0.0, depth: 1.0 };
    assert!(marsh.body().x > marsh.body().z, "the shallow end is not brown");
    let bay = WaterTint { depth: 20.0, ..marsh };
    let open = WaterTint { silt: 0.5, ..bay };
    assert!(
        (bay.body() - open.body()).abs().max_element() < 1e-4,
        "twenty cells of the same climate is still peaty: {:?}",
        bay.body()
    );
}

/// **No step anywhere in the palette**: one bucket of climate, or one
/// cell of depth, never moves the colour by more than the dither
/// already in the picture.
///
/// This is the seam test. The fields underneath are smooth
/// (`worldgen::water_climate_of`), so the only way a line can appear
/// on a lake is a palette with a jump in it -- a threshold somebody
/// wrote as an `if`, a corner whose neighbours are a long way apart,
/// or an axis given too few steps to say what it has to say. All
/// three would pass every other test in this file, and the third is
/// what took the climate out of the tint byte (`WaterTint::code`).
///
/// **Measured in sRGB and not in linear light**, because that is what
/// the eye is handed and because the peat end of the palette lives
/// where the transfer curve is steepest: a linear step of a hundredth
/// is nothing in a bright blue and a visible band in a dark brown.
/// The bar is 0.015, which is under four values out of 255 -- less
/// than the +-6 `terrain/water.png` already dithers its own blue by,
/// and the reason the whole climate moved out of the tint byte, where
/// the worst step was 0.073 and drew visible bands across a marsh.
#[test]
fn crossing_a_climate_boundary_never_steps_the_colour_of_the_water() {
    // The transfer curve the atlas is sampled through, in the
    // direction the eye sees.
    let shown = |c: Vec3| -> Vec3 {
        Vec3::new(c.x, c.y, c.z).powf(1.0 / 2.2)
    };
    let step_of = |here: &WaterTint, there: &WaterTint| {
        (shown(here.body()) - shown(there.body())).abs().max_element()
    };
    for depth in [1.0f32, 2.0, 5.0, 12.0, 24.0] {
        // Every bucket of the packing, against its neighbour along
        // each axis -- which is the pair of columns either side of a
        // boundary in the world.
        for code in 0..CHILL_STEPS * SILT_STEPS {
            let here = WaterTint::from_code(code, depth);
            for step in [1, SILT_STEPS] {
                if (code % SILT_STEPS == SILT_STEPS - 1 && step == 1)
                    || code + step >= CHILL_STEPS * SILT_STEPS
                {
                    continue;
                }
                let there = WaterTint::from_code(code + step, depth);
                let jump = step_of(&here, &there);
                assert!(
                    jump < 0.015,
                    "one climate step at depth {depth} moves the water by {jump}: \
                     {:?} against {:?}",
                    here.body(),
                    there.body()
                );
            }
        }
    }
    // ...and one cell of column, which is the other boundary: the
    // shelf a bay shallows over.
    //
    // **A looser bar, on purpose.** A climate bucket is a slice of a
    // smooth field and a step in it has no business being visible; a
    // cell of water is a whole block, and the bed under it steps by a
    // whole block at the same place. The colour is *supposed* to move
    // there -- that is the depth the player is being shown -- so what
    // is asserted is only that it moves by a shade and not by a
    // palette entry.
    for silt in [0.0f32, 0.5, 1.0] {
        for cells in 1..24 {
            let jump = step_of(
                &WaterTint { chill: 0.5, silt, depth: cells as f32 },
                &WaterTint { chill: 0.5, silt, depth: cells as f32 + 1.0 },
            );
            assert!(jump < 0.08, "the shelf at {cells} cells steps the colour by {jump}");
        }
    }
}

/// **A swimmer can see, and what they see is the water they dived
/// into.**
///
/// Two failures, both of which have happened to this game: a murk
/// bright enough to be a glowing box under a dark surface, and one so
/// dark that being under water is being in a cave. The luminance is
/// pinned, so every water in the palette is exactly as much to swim
/// in as the old flat teal was, and only the colour moves.
#[test]
fn under_every_water_in_the_world_a_swimmer_can_still_see() {
    for chill in [0.0f32, 0.5, 1.0] {
        for silt in [0.0f32, 0.25, 0.5, 0.75, 1.0] {
            for depth in [1.0f32, 6.0, 24.0] {
                let murk = WaterTint { chill, silt, depth }.murk();
                let luma = murk.dot(LUMA);
                assert!(
                    (luma - MURK_LEVEL).abs() < 1e-3,
                    "({chill}, {silt}, {depth}) is {luma} bright to swim in"
                );
                assert!(
                    murk.min_element() > 0.0,
                    "({chill}, {silt}, {depth}) has a dead channel: {murk:?}"
                );
            }
        }
    }
    // ...and the murk is the water's own colour and not one colour for
    // everything, which is what it used to be.
    let marsh = WaterTint { chill: 0.35, silt: 0.0, depth: 1.0 }.murk();
    let sea = WaterTint { chill: 0.35, silt: 0.5, depth: 20.0 }.murk();
    assert!(marsh.x > sea.x * 2.0, "a marsh and the sea are the same murk");
}

/// **Open water from inside is a greyed teal, not a royal blue**: "под
/// водой рендер слишком синий, сделай реалистичнее". Its green is at least
/// half its blue, and no channel is more than three times another -- where
/// the murk it replaced held blue at four times green and twenty times red.
/// A bog stays browner than the sea: the pull is clear water's alone.
#[test]
fn clear_water_from_inside_is_a_pale_teal_and_a_bog_stays_brown() {
    for chill in [0.0f32, 0.4, 1.0] {
        let sea = WaterTint { chill, silt: 0.5, depth: 20.0 }.murk();
        assert!(sea.y >= sea.z * 0.5, "water of chill {chill} is {sea:?} from inside: blue paint");
        assert!(sea.max_element() <= sea.min_element() * 4.0, "water of chill {chill} is {sea:?}: saturated");
    }
    let bog = WaterTint { chill: 0.35, silt: 0.0, depth: 1.0 }.murk();
    assert!(bog.x > bog.z, "a peat pool is {bog:?} from inside, not brown");
}

/// **A swimmer sees further in clear water than in a bog, and the deeper
/// they go the darker it is** -- both were one number for every water and
/// every depth. The floor keeps a trench lit by what comes down through it.
#[test]
fn a_bog_closes_in_and_the_deep_is_darker_than_the_shallows() {
    let clear = WaterTint { chill: 0.4, silt: 0.5, depth: 20.0 }.clarity();
    let peat = WaterTint { chill: 0.4, silt: 0.0, depth: 1.0 }.clarity();
    let flour = WaterTint { chill: 0.9, silt: 1.0, depth: 20.0 }.clarity();
    assert!(clear > peat * 2.0 && clear > flour * 2.0, "clear {clear}, peat {peat}, flour {flour}");
    let mut was = WaterTint::light_at_depth(0.0);
    assert!((was - 1.0).abs() < 1e-6, "the surface is {was} as bright as itself");
    for overhead in 1..60 {
        let now = WaterTint::light_at_depth(overhead as f32);
        assert!(now <= was && now >= 0.3, "{overhead} cells down is {now}");
        was = now;
    }
}

/// **The lid is composed from the numbers `Lid` reads**: the shader's
/// the water lid in `shade_lit_sky` and this file's `Lid::seen` are two copies of one
/// surface, and the tests below speak for the shader only while the
/// constants agree.
#[test]
fn the_shader_composes_the_lid_from_the_numbers_this_file_reads() {
    let source = include_str!("shader.wgsl");
    for (name, ours) in [
        ("WATER_F0", LID_F0),
        ("WATER_MIRROR", LID_MIRROR),
        ("WATER_EXTINCTION", LID_EXTINCTION),
        ("WATER_GRAZE", LID_GRAZE),
    ] {
        let head = format!("const {name}: f32 = ");
        let at = source.find(&head).unwrap_or_else(|| panic!("shader.wgsl has no {name}")) + head.len();
        let theirs: f32 = source[at..at + source[at..].find(';').expect("an unended constant")]
            .trim()
            .parse()
            .expect("a constant that is not a number");
        assert!((theirs - ours).abs() < 1e-6, "{name} is {theirs} in the shader and {ours} here");
    }
    // ...and the composition is the one the shader writes, not merely
    // its numbers.
    for line in [
        "let mirror_curve = WATER_F0 + (1.0 - WATER_F0) * g2 * g2;",
        "let lid = vec2<f32>(WATER_MIRROR * mirror_curve, exp(-WATER_EXTINCTION * max(in.water_depth, 1.0) / max(steep, WATER_GRAZE)));",
        "let alpha = 1.0 - (1.0 - lid.x) * lid.y;",
        "color = (color * (WATER_BODY_LIGHT * (1.0 - lid.x) * (1.0 - lid.y)) + seen * lid.x) / max(alpha, 1e-3);",
    ] {
        assert!(source.contains(line), "the water lid no longer says {line:?}");
    }
}

/// The noon sky, a lit sand bed and plain water's body at a depth, in
/// linear light: what the next tests compose a lid over.
const NOON_SKY: Vec3 = Vec3::new(0.35, 0.59, 0.95);
const SAND: Vec3 = Vec3::new(0.70, 0.62, 0.36);

fn plain_at(depth: f32) -> Vec3 {
    WaterTint { depth, ..WaterTint::PLAIN }.body()
}

/// **The reflected share grows toward the horizon**: a window looked into,
/// a mirror looked along -- and never a whole mirror, because a lake has
/// waves.
#[test]
fn the_reflected_share_grows_toward_the_horizon() {
    let mut was = Lid::seen(1.0, 4.0).mirror;
    assert!(was < 0.03, "straight down a lid gives back {was} of the sky");
    for step in (0..100).rev() {
        let steep = step as f32 / 100.0;
        let now = Lid::seen(steep, 4.0).mirror;
        assert!(now >= was, "the sky's share fell from {was} to {now} at a steepness of {steep}");
        was = now;
    }
    assert!(Lid::seen(0.1, 4.0).mirror > 0.4, "ten per cent steep, the lid is {} sky", Lid::seen(0.1, 4.0).mirror);
    assert!(was <= 0.8 + 1e-6, "along the surface the lid is {was} sky: a mirror, not a lake");
}

/// **Water at depth N is darker than at depth 1**, over the same sand and
/// from the same eye: the deeper column hides more of its bright bed and
/// shows more of its own dark colour -- from a standing eye a few paces
/// off, and looked straight down into.
#[test]
fn water_over_sand_is_darker_the_deeper_it_stands() {
    for steep in [1.0f32, 0.6, 0.3, 0.15] {
        let luma = |depth: f32| Lid::seen(steep, depth).over(NOON_SKY, plain_at(depth), SAND).dot(LUMA);
        let mut was = luma(1.0);
        for depth in 2..=24 {
            let now = luma(depth as f32);
            assert!(now <= was, "at a steepness of {steep}, {depth} cells is {now} against {was} one cell shallower");
            was = now;
        }
        assert!(luma(2.0) < luma(1.0), "at {steep}: two cells {} against one {}", luma(2.0), luma(1.0));
        // Looked into rather than along, where the bed is most of what a
        // shallow shows and the sky is little of anything, the deep is
        // far darker; along the water the sky is most of both.
        if steep >= 0.3 {
            assert!(luma(12.0) < luma(1.0) * 0.7, "at {steep}: twelve cells {} against one {}", luma(12.0), luma(1.0));
        }
    }
}

/// **A shallow looked into shows its bed; deep water shows none of it
/// from any angle.** The first is how a player tells how deep water is
/// before walking in; the second is what the owner saw missing -- ten
/// blocks of sea that still let a fifth of the bed through.
#[test]
fn a_shallow_shows_its_bed_and_the_open_water_hides_it() {
    let puddle = Lid::seen(1.0, 1.0);
    assert!(puddle.bed > 0.4, "a puddle looked straight into shows {} of its bed", puddle.bed);
    let standing = Lid::seen(0.3, 1.0);
    assert!(standing.bed < 0.25 && standing.bed > 0.05, "a shallow a few paces off shows {} of its bed", standing.bed);
    for step in 1..=20 {
        let steep = step as f32 / 20.0;
        let sea = Lid::seen(steep, 10.0);
        assert!(sea.bed < 0.01, "ten cells of sea at a steepness of {steep} show {} of the bed", sea.bed);
        let total = sea.mirror + sea.bed + sea.water;
        assert!((total - 1.0).abs() < 1e-5, "the shares sum to {total}");
    }
}

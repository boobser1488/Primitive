//! The sea's currents in the climate, held to what the module note promises:
//! warm wet east coasts and cold dry west coasts in the dry belt, mild west
//! coasts in the westerlies, no gyre in a strait, and no other world touched.

use super::super::{Edition, PlanetSize, Preset, WorldGen, Zone};
use super::*;

/// A row of `COLUMNS` cells: one continent `wide` cells across in the middle
/// of an ocean, the rest sea.
fn one_continent(wide: usize) -> Vec<bool> {
    let n = COLUMNS as usize;
    (0..n).map(|i| (n / 2 - wide / 2..n / 2 + wide / 2).contains(&i)).collect()
}

/// The sea's effect on the land cell `inland` cells in from each coast of
/// `one_continent(40)`, at a latitude: (east coast, west coast), each as
/// (warmth, rain) with the drift whole.
fn coasts_at(degrees: f64, inland: usize) -> ((f64, f64), (f64, f64)) {
    let land = one_continent(40);
    let n = COLUMNS as usize;
    let (west_end, east_end) = (n / 2 - 20, n / 2 + 19);
    let read = |i: usize| {
        let [warmth, drift, wet, drift_wet] = sea_effect(land[i], degrees, shores(&land, i));
        (warmth + drift, wet + drift_wet)
    };
    (read(east_end - inland), read(west_end + inland))
}

#[test]
fn an_east_coast_at_thirty_degrees_is_warmer_and_wetter_than_the_west_coast_at_the_same_latitude() {
    for degrees in [22.0, 30.0, 35.0] {
        let ((east_warmth, east_wet), (west_warmth, west_wet)) = coasts_at(degrees, 0);
        assert!(east_warmth > west_warmth + 0.1, "{degrees}: east {east_warmth:.3} west {west_warmth:.3}");
        assert!(east_wet > west_wet + 0.15, "{degrees}: east {east_wet:.3} west {west_wet:.3}");
        // Each against the latitude alone: one warmer and wetter, the other
        // colder and drier, not two shades of one.
        assert!(east_warmth > 0.0 && east_wet > 0.0 && west_warmth < 0.0 && west_wet < 0.0, "{degrees}");
    }
}

#[test]
fn a_west_coast_at_fifty_five_degrees_is_milder_than_the_east_coast_as_norway_is_than_labrador() {
    let ((east_warmth, _), (west_warmth, west_wet)) = coasts_at(55.0, 0);
    assert!(west_warmth > 0.08 && east_warmth < -0.05, "west {west_warmth:.3} east {east_warmth:.3}");
    assert!(west_wet > 0.0, "the drift's coast is wet: {west_wet:.3}");
}

#[test]
fn a_cold_currents_fog_desert_holds_to_the_shore_and_the_drift_goes_far_inland() {
    // The fog desert is gone a few cells in; the drift is still most of
    // itself there.
    let (_, (_, shore_wet)) = coasts_at(22.0, 0);
    let (_, (_, inland_wet)) = coasts_at(22.0, 3);
    assert!(shore_wet < -0.15 && inland_wet > shore_wet * 0.2, "shore {shore_wet:.3} three cells in {inland_wet:.3}");
    let (_, (shore_mild, _)) = coasts_at(55.0, 0);
    let (_, (inland_mild, _)) = coasts_at(55.0, 4);
    assert!(inland_mild > 0.5 * shore_mild, "shore {shore_mild:.3} four cells in {inland_mild:.3}");
}

#[test]
fn a_strait_turns_no_gyre() {
    // Two continents with a sea of three cells between them -- a rift that
    // has only just opened -- and the open ocean on their far sides.
    let n = COLUMNS as usize;
    let land: Vec<bool> = (0..n).map(|i| (100..120).contains(&i) || (123..143).contains(&i)).collect();
    for i in [119, 123] {
        let effect = sea_effect(true, 25.0, shores(&land, i));
        // The strait's own coasts face each other across three cells: what
        // reaches them is the open ocean's, from the far side, and at
        // twenty cells inland that is nothing.
        assert!(effect.iter().all(|v| v.abs() < 1e-9), "{i}: {effect:?}");
    }
}

#[test]
fn a_row_of_land_or_of_sea_all_round_has_no_shore() {
    let n = COLUMNS as usize;
    assert_eq!(shores(&vec![true; n], 7), (None, None));
    assert_eq!(shores(&vec![false; n], 7), (None, None));
}

#[test]
fn the_currents_are_nought_on_a_first_edition_planet() {
    let old = WorldGen::planet_only(1337, Preset::Normal, Zone::Temperate, PlanetSize::Small).in_edition(Edition::Waves);
    let lap = old.circumference().unwrap();
    for i in 0..64 {
        let (px, pz) = (i * lap / 64, (i - 32) * lap / 256);
        assert_eq!(old.sea_climate(px, pz, 0.0), (0.0, 0.0));
        assert_eq!(old.slow_field(px, pz, super::super::scale::SLOW_SEA_WARMTH), 0.0);
    }
}

/// Every coast of a planet along the rows between two latitudes, as the
/// grid sees them: the land cell next to the sea on each side of each
/// continent, where the ocean beyond is wide. `(px, pz, east coast)`.
fn coast_cells(gen: &WorldGen, band: (f64, f64)) -> Vec<(i32, i32, bool)> {
    let mut out = Vec::new();
    for row in 0..COLUMNS / 2 {
        let (land, degrees, gz) = gen.sea_row_land(row);
        if !(band.0..band.1).contains(&degrees.abs()) {
            continue;
        }
        for i in 0..COLUMNS as usize {
            if !land[i] {
                continue;
            }
            let (east, west) = shores(&land, i);
            let wide = |s: Option<Shore>| s.is_some_and(|s| s.distance < CELL_DEGREES && s.width > OCEAN_WIDTH.1);
            let px = gen.sea_cell_x(i as i32);
            if wide(east) {
                out.push((px, gz, true));
            }
            if wide(west) {
                out.push((px, gz, false));
            }
        }
    }
    out
}

/// Means of the whole climate, temperature and humidity, over the coasts of
/// a few planets: (east coasts, west coasts), and how many of each.
fn coast_climate(band: (f64, f64)) -> ((f64, f64, usize), (f64, f64, usize)) {
    let mut sums = [[0.0f64; 2]; 2];
    let mut counts = [0usize; 2];
    for seed in [1337, 7, 4242, 99] {
        let gen = WorldGen::planet_only(seed, Preset::Normal, Zone::Temperate, PlanetSize::Medium).in_edition(Edition::Catchments);
        for (px, pz, east) in coast_cells(&gen, band) {
            let side = usize::from(!east);
            gen.with_exact_slow(px, pz, || {
                gen.province_only(|| {
                    sums[side][0] += gen.temperature(px, pz);
                    sums[side][1] += gen.humidity(px, pz);
                })
            });
            counts[side] += 1;
        }
    }
    let mean = |side: usize| (sums[side][0] / counts[side].max(1) as f64, sums[side][1] / counts[side].max(1) as f64, counts[side]);
    (mean(0), mean(1))
}

#[test]
fn on_real_planets_the_dry_belts_west_coasts_are_cooler_and_drier_than_its_east_coasts() {
    let ((east_t, east_h, east_n), (west_t, west_h, west_n)) = coast_climate((15.0, 32.0));
    println!("15-32 degrees: east coasts t {east_t:.3} h {east_h:.3} ({east_n}); west coasts t {west_t:.3} h {west_h:.3} ({west_n})");
    assert!(east_n >= 8 && west_n >= 8, "too few coasts to say: {east_n} east, {west_n} west");
    assert!(east_t > west_t + 0.08, "east {east_t:.3} west {west_t:.3}");
    assert!(east_h > west_h + 0.2, "east {east_h:.3} west {west_h:.3}");
}

#[test]
fn on_real_planets_the_westerlies_west_coasts_are_milder_than_their_east_coasts() {
    let ((east_t, _, east_n), (west_t, _, west_n)) = coast_climate((48.0, 62.0));
    println!("48-62 degrees: east coasts t {east_t:.3} ({east_n}); west coasts t {west_t:.3} ({west_n})");
    assert!(east_n >= 8 && west_n >= 8, "too few coasts to say: {east_n} east, {west_n} west");
    assert!(west_t > east_t + 0.1, "west {west_t:.3} east {east_t:.3}");
}

// ---- the maps ----

/// Where the pictures go: `PRIMITIVE_MAP_DIR`, or `target/worldgen_climate`.
pub(in super::super) fn map_dir() -> std::path::PathBuf {
    let dir = std::env::var_os("PRIMITIVE_MAP_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/worldgen_climate"));
    std::fs::create_dir_all(&dir).expect("a folder for the maps");
    dir
}

pub(in super::super) fn save_map(name: &str, width: u32, height: u32, pixels: Vec<u8>) {
    let path = map_dir().join(name);
    image::RgbImage::from_raw(width, height, pixels).expect("a map of pixels").save(&path).expect("the map written");
    println!("wrote {}", path.display());
}

/// A diverging ramp: blue under nought, red over, white at it, full at `span`.
fn diverging(value: f64, span: f64) -> [u8; 3] {
    let t = (value / span).clamp(-1.0, 1.0);
    if t >= 0.0 {
        [255, (255.0 * (1.0 - t)) as u8, (255.0 * (1.0 - t)) as u8]
    } else {
        [(255.0 * (1.0 + t)) as u8, (255.0 * (1.0 + t)) as u8, 255]
    }
}

/// A ramp for a whole field -1 .. 1: cold or dry dark, warm or wet light,
/// in the field's own colour.
fn ramp(value: f64, low: [f64; 3], high: [f64; 3]) -> [u8; 3] {
    let t = ((value + 1.0) * 0.5).clamp(0.0, 1.0);
    [0, 1, 2].map(|k| (low[k] + (high[k] - low[k]) * t) as u8)
}

/// **The whole planet's climate with and without the currents**: four
/// pictures of a medium planet of the `Catchments` edition, a pixel every
/// lap/1024 blocks -- the temperature and the humidity before and after --
/// and the currents' own two offsets, red warmer or wetter and blue colder
/// or drier, the coasts drawn in black. North is up.
#[test]
#[ignore = "a picture: writes PNGs to target/worldgen_climate"]
fn draw_the_planets_climate_with_and_without_the_currents() {
    let seed = std::env::var("PRIMITIVE_MAP_SEED").ok().and_then(|v| v.parse().ok()).unwrap_or(1337);
    let gen = WorldGen::planet_only(seed, Preset::Normal, Zone::Temperate, PlanetSize::Medium).in_edition(Edition::Catchments);
    let lap = gen.circumference().unwrap();
    let (w, h) = (1024u32, 512u32);
    let mut pictures: Vec<Vec<u8>> = (0..6).map(|_| Vec::with_capacity((w * h * 3) as usize)).collect();
    let mut previous_land = vec![false; w as usize];
    for j in 0..h as i32 {
        let mut row_land = vec![false; w as usize];
        for i in 0..w as i32 {
            let (px, pz) = (i * lap / w as i32, (h as i32 / 2 - 1 - j) * lap / w as i32);
            let (t, hu, land, sea_t, sea_h) = gen.with_exact_slow(px, pz, || {
                gen.province_only(|| {
                    let slow = |f| gen.slow_field(px, pz, f);
                    (
                        gen.temperature(px, pz),
                        gen.humidity(px, pz),
                        slow(super::super::scale::SLOW_BASIN) > 0.0,
                        slow(super::super::scale::SLOW_SEA_WARMTH),
                        slow(super::super::scale::SLOW_SEA_WET),
                    )
                })
            });
            row_land[i as usize] = land;
            let coast = land != previous_land[i as usize] || (i > 0 && land != row_land[i as usize - 1]);
            let shade = |c: [u8; 3]| if coast { [0, 0, 0] } else if land { c } else { c.map(|v| (u16::from(v) * 3 / 5) as u8) };
            let cold = [30.0, 40.0, 140.0];
            let warm = [250.0, 200.0, 60.0];
            let dry = [170.0, 120.0, 60.0];
            let wet = [30.0, 140.0, 60.0];
            pictures[0].extend(shade(ramp((t - sea_t).clamp(-1.0, 1.0), cold, warm)));
            pictures[1].extend(shade(ramp(t, cold, warm)));
            pictures[2].extend(shade(ramp((hu - sea_h).clamp(-1.0, 1.0), dry, wet)));
            pictures[3].extend(shade(ramp(hu, dry, wet)));
            pictures[4].extend(shade(diverging(sea_t, 0.12)));
            pictures[5].extend(shade(diverging(sea_h, 0.3)));
        }
        previous_land = row_land;
    }
    for (name, pixels) in ["temperature_before", "temperature_after", "humidity_before", "humidity_after", "currents_warmth", "currents_rain"]
        .iter()
        .zip(pictures)
    {
        save_map(&format!("planet_{name}.png"), w, h, pixels);
    }
}

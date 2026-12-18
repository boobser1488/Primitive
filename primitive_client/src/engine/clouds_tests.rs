use super::*;
use crate::engine::camera::Camera;
use crate::engine::lighting::Quality;
use crate::engine::renderer::offscreen_repro::{
    draw_scene, OFFSCREEN_CLOUDS, OFFSCREEN_CLOUD_GATHER, OFFSCREEN_CLOUD_KEEP, OFFSCREEN_CLOUD_KEPT, OFFSCREEN_CLOUD_SCALE,
    OFFSCREEN_LIT, OFFSCREEN_PASS_MS, OFFSCREEN_SKY_SOURCE, OFFSCREEN_TIME_PASSES,
};
use crate::engine::sky::Sky;
use crate::engine::texture::TextureManager;
use crate::settings::ClientSettings;
use glam::DVec3;

// The sky as the game draws it: the engine's `sky.wgsl` with this game's
// look written in (`engine::sky::wgsl`).
fn sky_text() -> &'static str {
    crate::engine::sky::wgsl()
}

fn body<'a>(source: &'a str, head: &str) -> &'a str {
    source.split(head).nth(1).unwrap_or_else(|| panic!("sky.wgsl has no `{head}`")).split("\n}\n").next().unwrap()
}

/// **The noise repeats without a seam**: the march tiles it across the
/// whole sky, and a seam would be a straight line through every cloud at
/// every tile, two hundred blocks apart. Across the wrap, neighbouring
/// texels differ no more than neighbours anywhere else do.
#[test]
fn the_cloud_noise_tiles_without_a_seam() {
    let side = NOISE_SIDE as usize;
    let texels = noise_texels(NOISE_SIDE);
    let at = |x: usize, y: usize, z: usize, c: usize| f32::from(texels[((z * side + y) * side + x) * 4 + c]);
    for c in 0..4 {
        let (mut inside, mut across) = (0.0f32, 0.0f32);
        for z in 0..side {
            for y in 0..side {
                across = across.max((at(side - 1, y, z, c) - at(0, y, z, c)).abs());
                for x in 0..side - 1 {
                    inside = inside.max((at(x + 1, y, z, c) - at(x, y, z, c)).abs());
                }
            }
        }
        assert!(across <= inside, "channel {c} jumps {across} across the wrap and at most {inside} inside the tile");
        let spread = texels.iter().skip(c).step_by(4).map(|&v| v as f32).fold((255.0f32, 0.0f32), |(lo, hi), v| (lo.min(v), hi.max(v)));
        assert!(spread.1 - spread.0 > 120.0, "channel {c} is nearly flat: {spread:?}");
    }
}

/// The volume is every desktop step's, Simple too -- the step a new
/// player starts at, who would otherwise never see it; a phone on GLES
/// keeps the deck at every step.
#[test]
fn a_phone_draws_the_deck_and_every_desktop_step_the_volume() {
    for quality in Quality::ALL {
        assert_eq!(default_path(quality, wgpu::Backend::Gl), CloudPath::Flat, "{quality:?} on GLES");
        for backend in [wgpu::Backend::Vulkan, wgpu::Backend::Dx12] {
            assert_eq!(default_path(quality, backend), CloudPath::Volume, "{quality:?} on {backend:?}");
        }
    }
}

/// **A phone on Vulkan draws the deck at the two lower steps**, and the
/// volume only where its player turned the lighting up for it. Measured on
/// the Adreno 710 the game is played on most: the march was half the GPU's
/// frame at Simple, 41 frames a second against 52 (`default_path_on`). A
/// desktop is not moved by it, and a GLES phone has the deck at every step.
#[test]
fn a_vulkan_phone_draws_the_deck_until_its_player_turns_the_lighting_up() {
    for (quality, on_a_phone) in
        [(Quality::Simple, CloudPath::Flat), (Quality::Balanced, CloudPath::Flat), (Quality::Vivid, CloudPath::Volume), (Quality::High, CloudPath::Volume)]
    {
        assert_eq!(default_path_on(quality, wgpu::Backend::Vulkan, true), on_a_phone, "{quality:?} on a Vulkan phone");
        assert_eq!(default_path_on(quality, wgpu::Backend::Vulkan, false), CloudPath::Volume, "{quality:?} on a desktop");
        assert_eq!(default_path_on(quality, wgpu::Backend::Gl, true), CloudPath::Flat, "{quality:?} on a GLES phone");
    }
    // ...and the switch still asks for either, on any of them.
    assert_eq!(path_for(Quality::Simple, wgpu::Backend::Vulkan), default_path_on(Quality::Simple, wgpu::Backend::Vulkan, cfg!(target_os = "android")));
}

/// **Высоко marches the clouds at a third, the two steps under it at a
/// quarter**: Simple and Medium promise the game's old cost, and the third
/// is what the owner's «размыты» at Высоко bought (`HIGH_MARCH_SCALE`).
#[test]
fn high_marches_the_clouds_at_a_third_and_the_steps_under_it_at_a_quarter() {
    assert_eq!(march_scale_for(Quality::High), 3);
    assert_eq!(march_scale_for(Quality::Balanced), MARCH_SCALE);
    assert_eq!(march_scale_for(Quality::Simple), MARCH_SCALE);
    assert_eq!(MARCH_SCALE, 4);
}

/// **The glare asks the cloud the sky draws.** The volume's switch is the
/// one line `specialise` rewrites, and `cloud_cover` marches the volume
/// through the same `cloud_density` the sky's march does -- so a tower the
/// deck does not have still hides the flare.
#[test]
fn the_sky_and_the_glare_march_the_same_cloud() {
    assert_eq!(specialise(sky_text(), CloudPath::Flat), sky_text());
    let volume = specialise(sky_text(), CloudPath::Volume);
    assert!(volume.contains("const CLOUD_VOLUME: u32 = 1u;"));
    let source = sky_text().replace("\r\n", "\n");
    assert!(body(&source, "fn cloud_cover(").contains("volume_cover(dir)"), "the glare no longer asks the volume");
    assert!(body(&source, "fn volume_cover(").contains("cloud_density("), "the glare's volume is not the sky's");
    assert!(body(&source, "fn cloud_march(").contains("cloud_density("), "the sky's march is not through cloud_density");
    // ...and the deck and the volume read one plan.
    assert!(body(&source, "fn deck_at(").contains("cloud_plan_at("), "the deck reads its own plan");
    assert!(body(&source, "fn cloud_density(").contains("cloud_plan_at("), "the volume reads its own plan");
}

/// **No grid, no rounded tones and no warp in the deck.** The grid made
/// every edge a staircase of slanted bands, the tones three contour lines
/// through every cloud, and the warp curled every outline into the same
/// swirl. Read as source, as the other deck tests are, so they cannot come
/// back without this going red.
#[test]
fn the_deck_is_drawn_from_a_smooth_field_and_not_a_grid() {
    let source = sky_text().replace("\r\n", "\n");
    assert!(!source.contains("CLOUD_PIXEL"), "the cloud grid is back");
    assert!(!source.contains("floor(shadow * 3.0"), "the deck's shade is rounded to tones again");
    assert!(!source.contains("cloud_field(at * 2.1"), "the deck is warped again");
    let deck = body(&source, "fn deck_at(");
    let cut = deck.lines().find(|l| l.contains("deck.amount = smoothstep(")).expect("the deck's cut");
    let numbers: Vec<f32> = cut
        .split(['(', ')', ','])
        .filter_map(|part| part.trim().rsplit(' ').next().and_then(|n| n.parse::<f32>().ok()))
        .collect();
    assert!(numbers.len() >= 2 && numbers[0] + numbers[1] >= 0.09, "the deck's cut is narrow enough to step again: {cut}");
}

// ---- the pictures ----

// A width of a whole number of 64 pixels: `draw_scene` reads the frame back
// in rows of 256 bytes.
const SIZE: (u32, u32) = (512, 288);

struct Rig {
    device: &'static wgpu::Device,
    queue: &'static wgpu::Queue,
    textures: TextureManager,
    settings: ClientSettings,
}

fn rig(lighting: Quality) -> Option<Rig> {
    let (device, queue) = crate::engine::test_gpu()?;
    let mut settings = ClientSettings { lighting, cloudiness: 0.6, ..ClientSettings::default() };
    settings.sanitize();
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, settings.anisotropy).expect("textures load");
    Some(Rig { device, queue, textures, settings })
}

impl Rig {
    /// The sky alone from `eye`, `(yaw, pitch)` in degrees, through the
    /// real sky pipelines at `path`. No terrain: every pixel is sky.
    fn shot(&self, sky: &Sky, eye: DVec3, (yaw, pitch): (f32, f32), size: (u32, u32), path: CloudPath) -> image::RgbaImage {
        let mut camera = Camera::new(eye, size.0 as f32 / size.1 as f32);
        camera.yaw = yaw.to_radians();
        camera.pitch = pitch.to_radians();
        camera.fov_y_radians = self.settings.fov_degrees.to_radians();
        OFFSCREEN_CLOUDS.with(|c| c.set(Some(path)));
        OFFSCREEN_LIT.with(|c| c.set(true));
        let picture = draw_scene(
            self.device,
            self.queue,
            &self.textures,
            &self.settings,
            &camera,
            sky,
            &[],
            size,
            include_str!("shader.wgsl"),
            None,
            None,
            false,
            1,
        );
        OFFSCREEN_CLOUDS.with(|c| c.set(None));
        OFFSCREEN_LIT.with(|c| c.set(false));
        picture
    }
}

fn luma(p: &image::Rgba<u8>) -> f32 {
    0.2126 * p[0] as f32 + 0.7152 * p[1] as f32 + 0.0722 * p[2] as f32
}

/// The mean brightness of the pixels where `cloudy` differs from `clear`
/// -- the cloud's own pixels -- and how many there were.
fn cloud_luma(cloudy: &image::RgbaImage, clear: &image::RgbaImage) -> (f32, usize) {
    let (mut sum, mut count) = (0.0, 0);
    for (a, b) in cloudy.pixels().zip(clear.pixels()) {
        if (luma(a) - luma(b)).abs() > 12.0 {
            sum += luma(a);
            count += 1;
        }
    }
    (sum / count.max(1) as f32, count)
}

/// **A cloud's belly is darker than its sunlit top.** The same clouds at
/// noon, looked up at from under the slab and down on from over it: the
/// sky lights the tops and the sun the upper faces, and the ground lights
/// nothing, so the base a player sees from the meadow is grey and the
/// field a player sees from a peak above it is white.
#[test]
fn a_cloud_s_belly_is_darker_than_its_sunlit_top() {
    let Some(mut rig) = rig(Quality::High) else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let sky = Sky::new(0.5, 900.0);
    let below = DVec3::new(0.5, 90.0, 0.5);
    let above = DVec3::new(0.5, 420.0, 0.5);
    let shoot = |rig: &Rig, eye, pitch| rig.shot(&sky, eye, (30.0, pitch), SIZE, CloudPath::Volume);
    let (up, down) = (shoot(&rig, below, 80.0), shoot(&rig, above, -80.0));
    rig.settings.cloudiness = 0.0;
    let (clear_up, clear_down) = (shoot(&rig, below, 80.0), shoot(&rig, above, -80.0));
    let (belly, belly_pixels) = cloud_luma(&up, &clear_up);
    let (top, top_pixels) = cloud_luma(&down, &clear_down);
    let enough = (SIZE.0 * SIZE.1 / 10) as usize;
    assert!(belly_pixels > enough && top_pixels > enough, "too little cloud to judge: {belly_pixels} and {top_pixels} pixels");
    assert!(belly < top * 0.92, "the belly ({belly:.0}) is not darker than the top ({top:.0})");
}

/// **The deck has no step along its edge.** The staircase was a jump of
/// tens of levels between one band and the next; a soft cut across a
/// smooth field changes by a few levels a pixel. Every pair of neighbours
/// in a frame of fair-weather deck, away from the sun's disc.
#[test]
fn the_flat_deck_has_no_step_along_its_edge() {
    let Some(rig) = rig(Quality::Simple) else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let sky = Sky::new(0.42, 900.0);
    let picture = rig.shot(&sky, DVec3::new(0.5, 90.0, 0.5), (90.0, 35.0), SIZE, CloudPath::Flat);
    let mut worst = 0.0f32;
    for y in 0..SIZE.1 {
        for x in 1..SIZE.0 {
            worst = worst.max((luma(picture.get_pixel(x, y)) - luma(picture.get_pixel(x - 1, y))).abs());
        }
    }
    for y in 1..SIZE.1 {
        for x in 0..SIZE.0 {
            worst = worst.max((luma(picture.get_pixel(x, y)) - luma(picture.get_pixel(x, y - 1))).abs());
        }
    }
    assert!(worst <= 14.0, "two neighbouring pixels of the deck differ by {worst:.0} levels of 255");
}

/// **A cloud at night is dim, drawn either way**: a little lighter than
/// the sky behind it, never the lamp-lit ceiling it once was (see
/// `cloud_in_air`). Midnight, the deck and the volume over the same field.
#[test]
fn a_night_cloud_is_dim_in_the_volume_as_in_the_deck() {
    let Some(mut rig) = rig(Quality::High) else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let sky = Sky::new(0.0, 900.0);
    let eye = DVec3::new(0.5, 90.0, 0.5);
    let look = (0.0, 60.0);
    let deck = rig.shot(&sky, eye, look, SIZE, CloudPath::Flat);
    let volume = rig.shot(&sky, eye, look, SIZE, CloudPath::Volume);
    rig.settings.cloudiness = 0.0;
    let clear = rig.shot(&sky, eye, look, SIZE, CloudPath::Flat);
    let sky_luma = clear.pixels().map(luma).sum::<f32>() / (SIZE.0 * SIZE.1) as f32;
    // The cloud's own pixels, not the brightest: the moon and the stars are
    // in this frame too, and the moon is meant to be the brightest thing in
    // a night sky.
    for (name, picture) in [("deck", &deck), ("volume", &volume)] {
        let (cloud, pixels) = cloud_luma(picture, &clear);
        assert!(pixels > (SIZE.0 * SIZE.1 / 20) as usize, "too little night {name} to judge: {pixels} pixels");
        assert!(
            cloud < sky_luma * 2.5 + 8.0,
            "the night {name} is {cloud:.0} over a sky of {sky_luma:.0}: a lamp-lit ceiling again"
        );
    }
}

/// How much a picture's rows zigzag against how much its columns do, over
/// `(x0, y0, x1, y1)`: the mean second difference along a row over the
/// mean second difference down a column. A fur of vertical streaks a few
/// pixels apart is a row that zigzags while the column under it does not.
fn column_fur(picture: &image::RgbaImage, (x0, y0, x1, y1): (u32, u32, u32, u32)) -> f32 {
    let l = |x: u32, y: u32| luma(picture.get_pixel(x, y));
    let (mut across, mut down) = (0.0, 0.0);
    for y in y0 + 1..y1 - 1 {
        for x in x0 + 1..x1 - 1 {
            across += (l(x + 1, y) - 2.0 * l(x, y) + l(x - 1, y)).abs();
            down += (l(x, y + 1) - 2.0 * l(x, y) + l(x, y - 1)).abs();
        }
    }
    across / down.max(1e-3)
}

/// **The top of a cloud has no fur of columns.** A sunset, looking east
/// thirty degrees up: the crown of the bank a few hundred blocks off is
/// thinner than a step of the march, and with the jitter that alternated
/// one column to the next it came out as vertical streaks a small texel
/// apart (`ray_jitter`). Measured over that crown at the size the streaks
/// were found at, the rows zigzagged as much as the columns (0.97); with
/// the four offsets of a tent a quarter step apart they do three quarters
/// as much, as a crown marched at three times the steps does.
///
/// **0.92, not 0.85, since Высоко marches finer** (`march_scale_for`):
/// a picture twice as sharp zigzags more along a row because it has more
/// in it -- the billows on the crown, an edge a few pixels wide -- and the
/// crown measures 0.86 with no streak in it to be seen. The fur itself
/// measured 1.16 at a half (the 4x4 jitter, `ray_jitter`) and 0.97 at a
/// quarter, both over the line.
#[test]
fn the_top_of_a_cloud_has_no_fur_of_columns() {
    let Some(rig) = rig(Quality::High) else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let sky = Sky::new(0.735, 900.0);
    let picture = rig.shot(&sky, DVec3::new(0.5, 90.0, 0.5), (0.0, 30.0), (1280, 720), CloudPath::Volume);
    let fur = column_fur(&picture, (640, 465, 760, 500));
    assert!(fur < 0.92, "the crown's rows zigzag {fur:.2} times as much as its columns: the fur is back");
}

// ---- the tools ----

/// The sky's source before the volume, for the "before" pictures: the file
/// `CLOUDS_BEFORE_SKY` names (`git show content-1.5:primitive_client/src/
/// engine/sky.wgsl > ...`), or none.
fn before_sky() -> Option<String> {
    std::env::var("CLOUDS_BEFORE_SKY").ok().map(|path| std::fs::read_to_string(path).expect("CLOUDS_BEFORE_SKY reads"))
}

/// **The clouds, photographed**: the sky alone from a meadow's height at
/// `look_repro`'s four hours and four bearings looking up (pitch 30), a
/// sunset toward the sun and away from it, rain and a night -- before (the
/// deck as it was, `CLOUDS_BEFORE_SKY`), the deck now, and the volume.
/// `CLOUDS_ONLY=<part of a name>` takes the seats that match.
///
/// ```text
/// CLOUDS_BEFORE_SKY=<old sky.wgsl> GPU_REPRO_DIR=<absolute dir> \
///     cargo test -p primitive_client --profile quick --lib \
///     what_the_clouds_look_like -- --ignored --nocapture
/// ```
///
/// `DRAW_SCENE_SKY_FROM=<sky.wgsl>` draws every seat through another sky,
/// the volume included -- how the before of a change to the march is
/// taken without building the old one.
/// A seat: its name, the hour, rain or not, `(yaw, pitch)` and the eye.
type Seat = (String, f32, bool, (f32, f32), DVec3);

#[test]
#[ignore = "a tool: needs a GPU; writes the clouds' before-and-after"]
fn what_the_clouds_look_like() {
    let Some(rig) = rig(Quality::High) else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let size = (1280, 720);
    let eye = DVec3::new(0.5, 90.0, 0.5);
    let before = before_sky();
    let make = |hour: f32, rain: bool| {
        let mut sky = Sky::new(hour, 900.0);
        if rain {
            sky.set_weather(primitive_shared::weather::Weather::Rain);
            for _ in 0..400 {
                sky.tick(0.5);
            }
        }
        sky
    };
    let mut seats: Vec<Seat> = Vec::new();
    for (hour_name, hour) in [("noon", 0.5f32), ("morning", 0.40), ("golden", 0.30), ("dusk", 0.24)] {
        for (bearing, yaw) in [("n", -90.0f32), ("e", 0.0), ("s", 90.0), ("w", 180.0)] {
            seats.push((format!("{hour_name}_{bearing}_up30"), hour, false, (yaw, 30.0), eye));
        }
    }
    // The evening sun stands in the west (yaw 180).
    seats.push(("sunset_w_up20".into(), 0.735, false, (180.0, 20.0), eye));
    seats.push(("sunset_e_up30".into(), 0.735, false, (0.0, 30.0), eye));
    // The horizon at sunset, where the rays through the slab are longest
    // and the step is coarsest: where the streaks were (`ray_jitter`).
    seats.push(("sunset_w_up6".into(), 0.735, false, (160.0, 6.0), eye));
    for (bearing, yaw) in [("n", -90.0f32), ("e", 0.0)] {
        seats.push((format!("rain_{bearing}_up25"), 0.45, true, (yaw, 25.0), eye));
    }
    seats.push(("night_e_up40".into(), 0.95, false, (0.0, 40.0), eye));
    // A high seat: a peak just under the base, looking out level, and a
    // seat over the slab looking down on the tops.
    seats.push(("peak_noon_s_up5".into(), 0.5, false, (90.0, 5.0), DVec3::new(0.5, 175.0, 0.5)));
    seats.push(("above_noon_s_down25".into(), 0.5, false, (90.0, -25.0), DVec3::new(0.5, 420.0, 0.5)));
    let only = std::env::var("CLOUDS_ONLY").unwrap_or_default();
    for (name, hour, rain, look, eye) in &seats {
        if !name.contains(only.as_str()) {
            continue;
        }
        let sky = make(*hour, *rain);
        let (look, eye) = (*look, *eye);
        let sky = &sky;
        if let Some(old) = &before {
            OFFSCREEN_SKY_SOURCE.with(|s| *s.borrow_mut() = Some(old.clone()));
            rig.shot(sky, eye, look, size, CloudPath::Flat).save(format!("{out}/{name}_before.png")).expect("png");
            OFFSCREEN_SKY_SOURCE.with(|s| *s.borrow_mut() = None);
        }
        rig.shot(sky, eye, look, size, CloudPath::Flat).save(format!("{out}/{name}_deck.png")).expect("png");
        rig.shot(sky, eye, look, size, CloudPath::Volume).save(format!("{out}/{name}_volume.png")).expect("png");
        println!("{name}");
    }
}

/// **What the clouds cost**, on the card's clock: the sky pass (the main
/// pass with nothing in it but the sky) and the volume's march, at
/// 1920x1080, from three seats -- the horizon, a little up and straight up
/// -- interleaved round by round and the median of each taken.
///
/// ```text
/// cargo test -p primitive_client --profile quick --lib \
///     what_the_clouds_cost -- --ignored --nocapture
/// ```
///
/// `CLOUDS_BEFORE_SKY` adds the deck as it was. See `MARCH_SCALE` for what
/// it said.
#[test]
#[ignore = "a tool: needs a GPU with timestamps; prices the clouds"]
fn what_the_clouds_cost() {
    let Some(rig) = rig(lighting_from_env()) else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    if !rig.device.features().contains(wgpu::Features::TIMESTAMP_QUERY) {
        println!("this card has no timestamps; skipping");
        return;
    }
    let size = (1920, 1080);
    let sky = Sky::new(0.42, 900.0);
    let eye = DVec3::new(0.5, 90.0, 0.5);
    let before = before_sky();
    let rounds: usize = std::env::var("CLOUDS_ROUNDS").ok().and_then(|v| v.parse().ok()).unwrap_or(20);
    // The volume twice: its small picture stretched as it was, and gathered
    // over frames (`History`), each kept from round to round as the game
    // keeps it -- a gathered draw with no last frame takes the stretch's
    // shortcut and would price nothing.
    // The march at the quarter Simple and Medium keep, at the third and the
    // half Высоко was weighed at, and gathered at the quarter.
    let mut kinds: Vec<(&str, CloudPath, bool, bool, u32)> = vec![
        ("deck", CloudPath::Flat, false, false, MARCH_SCALE),
        ("quarter", CloudPath::Volume, false, false, 4),
        ("third", CloudPath::Volume, false, false, 3),
        ("half", CloudPath::Volume, false, false, 2),
        ("full", CloudPath::Volume, false, false, 1),
        ("gather", CloudPath::Volume, false, true, 4),
    ];
    // The sky before, as a volume at the quarter and the third it was
    // marched at.
    if before.is_some() {
        kinds.insert(0, ("before3", CloudPath::Volume, true, false, HIGH_MARCH_SCALE));
        kinds.insert(0, ("before4", CloudPath::Volume, true, false, MARCH_SCALE));
    }
    let only = std::env::var("CLOUDS_KINDS").unwrap_or_default();
    kinds.retain(|kind| only.is_empty() || only.split(',').any(|k| k == kind.0));
    OFFSCREEN_CLOUD_KEEP.with(|k| k.set(true));
    for (seat, pitch) in [("horizon", 5.0f32), ("up 30", 30.0), ("overhead", 80.0)] {
        let mut times: Vec<(Vec<f64>, Vec<f64>)> = vec![(Vec::new(), Vec::new()); kinds.len()];
        for round in 0..rounds + 3 {
            for (i, (_, path, old, gather, scale)) in kinds.iter().enumerate() {
                OFFSCREEN_SKY_SOURCE.with(|s| *s.borrow_mut() = if *old { before.clone() } else { None });
                OFFSCREEN_CLOUD_GATHER.with(|g| g.set(Some(*gather)));
                OFFSCREEN_CLOUD_SCALE.with(|s| s.set(Some(*scale)));
                OFFSCREEN_TIME_PASSES.with(|t| t.set(true));
                OFFSCREEN_PASS_MS.with(|t| t.set((None, None)));
                rig.shot(&sky, eye, (20.0, pitch), size, *path);
                OFFSCREEN_TIME_PASSES.with(|t| t.set(false));
                OFFSCREEN_SKY_SOURCE.with(|s| *s.borrow_mut() = None);
                let (march, main) = OFFSCREEN_PASS_MS.with(std::cell::Cell::get);
                // The first rounds wake the card; they are not measured.
                if round >= 3 {
                    times[i].0.push(march.unwrap_or(0.0));
                    times[i].1.push(main.expect("the main pass was timed"));
                }
            }
        }
        let median = |v: &mut Vec<f64>| {
            v.sort_by(f64::total_cmp);
            v[v.len() / 2]
        };
        for ((name, ..), (march, main)) in kinds.iter().zip(times.iter_mut()) {
            let (m, s) = (median(march), median(main));
            println!("{seat:>8} {name:>7}: march {m:5.3} ms, sky pass {s:5.3} ms, together {:5.3} ms", m + s);
        }
    }
    OFFSCREEN_CLOUD_KEEP.with(|k| k.set(false));
    OFFSCREEN_CLOUD_GATHER.with(|g| g.set(None));
    OFFSCREEN_CLOUD_SCALE.with(|s| s.set(None));
    OFFSCREEN_CLOUD_KEPT.with(|k| k.borrow_mut().clear());
}

// ---- the gather ----

/// A run of frames through the real sky, one a look, the volume carried
/// from each to the next as the game carries it: gathered or stretched
/// (`gather`), marched at `scale`.
fn run(rig: &Rig, sky: &Sky, eye: DVec3, looks: &[(f32, f32)], size: (u32, u32), gather: bool, scale: u32) -> Vec<image::RgbaImage> {
    OFFSCREEN_CLOUD_KEEP.with(|k| k.set(true));
    OFFSCREEN_CLOUD_GATHER.with(|g| g.set(Some(gather)));
    OFFSCREEN_CLOUD_SCALE.with(|s| s.set(Some(scale)));
    let frames = looks.iter().map(|&look| rig.shot(sky, eye, look, size, CloudPath::Volume)).collect();
    OFFSCREEN_CLOUD_KEEP.with(|k| k.set(false));
    OFFSCREEN_CLOUD_GATHER.with(|g| g.set(None));
    OFFSCREEN_CLOUD_SCALE.with(|s| s.set(None));
    OFFSCREEN_CLOUD_KEPT.with(|k| k.borrow_mut().clear());
    frames
}

/// The mean and the largest difference in brightness between two
/// pictures, in levels of 255.
fn difference(a: &image::RgbaImage, b: &image::RgbaImage) -> (f32, f32) {
    let (mut sum, mut worst) = (0.0f32, 0.0f32);
    for (p, q) in a.pixels().zip(b.pixels()) {
        let d = (luma(p) - luma(q)).abs();
        sum += d;
        worst = worst.max(d);
    }
    (sum / (a.width() * a.height()) as f32, worst)
}

/// A frozen hour and wind isolate camera sampling from a moving cloud.
/// The second difference measures flashes rather than steady brightening
/// as a rim crosses the pixel. Keep the history warm for a whole cycle
/// before counting; the flat deck is a control, not the same geometry.
#[test]
#[ignore = "GPU measurement: matched cloud paths through a slow pan"]
fn measure_cloud_shimmer_during_a_slow_pan() {
    let rig = rig(Quality::High).expect("the cloud comparison needs a GPU");
    let sky = Sky::new(0.5, 900.0);
    let eye = DVec3::new(0.5, 90.0, 0.5);
    let size = (512, 288);
    let looks: Vec<_> = (0..36).map(|i| (30.0 + i as f32 * 0.04, 6.0)).collect();
    for (mode, scale, history) in [
        ("high", march_scale_for(Quality::High), false),
        ("full", 1, false),
        ("temporal", MARCH_SCALE, true),
        ("flat", 1, false),
    ] {
        let frames = if mode == "flat" {
            looks.iter().map(|look| rig.shot(&sky, eye, *look, size, CloudPath::Flat)).collect()
        } else {
            run(&rig, &sky, eye, &looks, size, history, scale)
        };
        let mut tail = Vec::new();
        for trio in frames[16..].windows(3) {
            for ((a,b),c) in trio[0].pixels().zip(trio[1].pixels()).zip(trio[2].pixels()) {
                tail.push((luma(a) - 2.0 * luma(b) + luma(c)).abs());
            }
        }
        let index = tail.len() * 999 / 1000;
        println!("{mode}: p99.9 inter-frame curvature {:.2}/255", tail.select_nth_unstable_by(index, f32::total_cmp).1);
    }
}

/// **Sixteen frames march every pixel of a small texel once**, and two
/// frames running never march neighbours: a camera that turns mid-cycle
/// leaves its stale pixels spread, not a half of every texel.
#[test]
fn sixteen_frames_march_every_pixel_of_a_small_texel_once() {
    let at = |n: u64| {
        let [x, y] = ray_offset(n);
        (((x + 0.5) * 4.0 - 0.5).round() as i32, ((y + 0.5) * 4.0 - 0.5).round() as i32)
    };
    let mut seen = std::collections::HashSet::new();
    for n in 0..16 {
        let (x, y) = at(n);
        assert!((0..4).contains(&x) && (0..4).contains(&y), "frame {n} marches outside its texel: {x},{y}");
        assert!(seen.insert((x, y)), "frame {n} marches {x},{y} a second time in one cycle");
        let (px, py) = at(n + 15);
        assert!((x - px).abs() + (y - py).abs() > 1, "frames {} and {n} march neighbouring pixels", n + 15);
    }
    assert_eq!(at(0), at(16), "the cycle is not sixteen frames long");
}

/// **A still camera gathers the full-size march.** Sixteen frames from one
/// seat, each marching one pixel in sixteen of every small texel, and the
/// picture is the one a march at the frame's own size draws -- where the
/// small picture stretched, as the sky was drawn before, is a blur of it.
#[test]
fn a_still_camera_gathers_the_full_size_march() {
    let Some(rig) = rig(Quality::High) else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let sky = Sky::new(0.5, 900.0);
    let eye = DVec3::new(0.5, 90.0, 0.5);
    let size = (320, 180);
    let look = (30.0, 30.0);
    let full = run(&rig, &sky, eye, &[look], size, false, 1).pop().unwrap();
    let stretched = run(&rig, &sky, eye, &[look], size, false, MARCH_SCALE).pop().unwrap();
    let gathered = run(&rig, &sky, eye, &[look; 17], size, true, MARCH_SCALE).pop().unwrap();
    let (blur, _) = difference(&stretched, &full);
    let (gather, gather_worst) = difference(&gathered, &full);
    println!("still: stretched {blur:.3} levels from the full march, gathered {gather:.3} (worst {gather_worst:.0})");
    assert!(blur > 0.3, "the stretched picture is already the full march ({blur:.2} levels): nothing to judge");
    assert!(
        // The worst pixel is where the slack lets the converged picture
        // poke out of the nine texels round it once a cycle (14 levels
        // measured): a flicker the gather still owes.
        gather < blur * 0.25 && gather_worst < 24.0,
        "gathered still, the picture is {gather:.2} levels (worst {gather_worst:.0}) from the full-size march; stretched {blur:.2}"
    );
}

/// **The gather lets go of a cloud the sky behind has come out from.** A
/// gathered sky of fair-weather cloud, and then, from one frame to the
/// next, none: every pixel of the old picture is history the small picture
/// now says is clear, and the frame has to be the clear sky, not a ghost of
/// the clouds fading out over sixteen frames.
#[test]
#[ignore = "known to fail: a frame after the sky clears, 3.1 levels of ghost (52 at worst) -- why the gather is off by default"]
fn the_history_is_let_go_where_the_sky_behind_a_cloud_is_uncovered() {
    let Some(mut rig) = rig(Quality::High) else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let sky = Sky::new(0.5, 900.0);
    let eye = DVec3::new(0.5, 90.0, 0.5);
    let size = (320, 180);
    let look = (30.0, 30.0);
    OFFSCREEN_CLOUD_KEEP.with(|k| k.set(true));
    OFFSCREEN_CLOUD_GATHER.with(|g| g.set(Some(true)));
    for _ in 0..16 {
        rig.shot(&sky, eye, look, size, CloudPath::Volume);
    }
    let cloudy = rig.shot(&sky, eye, look, size, CloudPath::Volume);
    rig.settings.cloudiness = 0.0;
    let cleared = rig.shot(&sky, eye, look, size, CloudPath::Volume);
    OFFSCREEN_CLOUD_KEEP.with(|k| k.set(false));
    OFFSCREEN_CLOUD_KEPT.with(|k| k.borrow_mut().clear());
    OFFSCREEN_CLOUD_GATHER.with(|g| g.set(None));
    // The clear sky gathered as long: a fair sky at no cloudiness still has
    // a wisp or two in it, and a fresh picture of them is the stretch.
    let clear = run(&rig, &sky, eye, &[look; 17], size, true, MARCH_SCALE).pop().unwrap();
    let (was, _) = difference(&cloudy, &clear);
    let (ghost, worst) = difference(&cleared, &clear);
    println!("cleared: the cloud was {was:.2} levels, a frame after {ghost:.3} (worst {worst:.0})");
    assert!(was > 4.0, "too little cloud to judge: {was:.1} levels");
    assert!(ghost < 0.5 && worst < 10.0, "a frame after the sky cleared, {ghost:.2} levels of ghost (worst {worst:.0})");
}

/// **A turning camera leaves no smear.** Ten frames turning a degree and a
/// half each, after the history has settled: the last is held to the
/// full-size march from the same seat, and it may be no further from it
/// than the stretched picture is -- a history dragged along behind the turn
/// would be.
#[test]
fn a_turning_camera_leaves_no_smear_behind_the_clouds() {
    let Some(rig) = rig(Quality::High) else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let sky = Sky::new(0.5, 900.0);
    let eye = DVec3::new(0.5, 90.0, 0.5);
    let size = (320, 180);
    let mut looks = vec![(20.0f32, 30.0f32); 16];
    looks.extend((1..=10).map(|i| (20.0 + 1.5 * i as f32, 30.0 + 0.5 * i as f32)));
    let last = *looks.last().unwrap();
    let full = run(&rig, &sky, eye, &[last], size, false, 1).pop().unwrap();
    let stretched = run(&rig, &sky, eye, &looks, size, false, MARCH_SCALE).pop().unwrap();
    let gathered = run(&rig, &sky, eye, &looks, size, true, MARCH_SCALE).pop().unwrap();
    let (blur, _) = difference(&stretched, &full);
    let (smear, _) = difference(&gathered, &full);
    println!("turning: stretched {blur:.3} levels from the full march, gathered {smear:.3}");
    assert!(smear < blur, "turning, the gathered picture is {smear:.2} levels from the full march; stretched {blur:.2}");
}

/// **The sharp clouds, photographed**: before (the small picture
/// stretched) and after (gathered) from the same seats -- noon thirty
/// degrees up and toward the horizon, a sunset -- with a crop of each at
/// three times, and ten frames of a turning camera, both ways.
///
/// ```text
/// GPU_REPRO_DIR=<absolute dir> cargo test -p primitive_client --lib \
///     what_the_sharp_clouds_look_like -- --ignored --nocapture
/// ```
#[test]
#[ignore = "a tool: needs a GPU; writes the gathered clouds' before-and-after"]
fn what_the_sharp_clouds_look_like() {
    let Some(rig) = rig(Quality::High) else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let size = (1280, 720);
    let eye = DVec3::new(0.5, 90.0, 0.5);
    let crop = |picture: &image::RgbaImage, name: &str| {
        let (w, h) = (picture.width() / 6, picture.height() / 6);
        let part = image::imageops::crop_imm(picture, picture.width() / 2 - w / 2, picture.height() / 3 - h / 2, w, h).to_image();
        image::imageops::resize(&part, w * 3, h * 3, image::imageops::FilterType::Nearest)
            .save(format!("{out}/{name}"))
            .expect("png");
    };
    for (name, hour, look) in [
        ("noon_up30", 0.5f32, (30.0f32, 30.0f32)),
        ("noon_horizon", 0.5, (30.0, 6.0)),
        ("sunset_w_up20", 0.735, (180.0, 20.0)),
    ] {
        let sky = Sky::new(hour, 900.0);
        let before = run(&rig, &sky, eye, &[look], size, false, MARCH_SCALE).pop().unwrap();
        let after = run(&rig, &sky, eye, &[look; 17], size, true, MARCH_SCALE).pop().unwrap();
        let full = run(&rig, &sky, eye, &[look], size, false, 1).pop().unwrap();
        for (kind, picture) in [("before", &before), ("after", &after), ("full", &full)] {
            picture.save(format!("{out}/{name}_{kind}.png")).expect("png");
            crop(picture, &format!("{name}_{kind}_crop3x.png"));
        }
        println!("{name}");
    }
    let sky = Sky::new(0.5, 900.0);
    let mut looks = vec![(20.0f32, 30.0f32); 16];
    looks.extend((1..=10).map(|i| (20.0 + 1.5 * i as f32, 30.0 + 0.5 * i as f32)));
    for (kind, gather) in [("before", false), ("after", true)] {
        let frames = run(&rig, &sky, eye, &looks, size, gather, MARCH_SCALE);
        for (i, picture) in frames.iter().skip(16).enumerate() {
            picture.save(format!("{out}/turn_{kind}_{i:02}.png")).expect("png");
            crop(picture, &format!("turn_{kind}_{i:02}_crop3x.png"));
        }
    }
}

/// A seat of the detail tool: its name, the hour, `(yaw, pitch)`, and the
/// corners of its crops -- two on a cloud's edge, two inside a body.
type DetailSeat = (&'static str, f32, (f32, f32), [(u32, u32); 2], [(u32, u32); 2]);

/// **The clouds with their billows, photographed**: noon thirty degrees up,
/// noon at the horizon and a sunset, from the meadow -- before (the sky
/// `CLOUDS_BEFORE_SKY` names, marched at the quarter it was) and after (this
/// sky, marched at what Высоко marches at, `march_scale_for`), each with
/// three-times crops laid on a cloud's edge and inside a cloud's body.
///
/// ```text
/// CLOUDS_BEFORE_SKY=<old sky.wgsl> GPU_REPRO_DIR=<absolute dir> \
///     cargo test -p primitive_client --lib \
///     what_the_detailed_clouds_look_like -- --ignored --nocapture
/// ```
#[test]
#[ignore = "a tool: needs a GPU; writes the detailed clouds' before-and-after"]
fn what_the_detailed_clouds_look_like() {
    let Some(rig) = rig(Quality::High) else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let size = (1280, 720);
    let eye = DVec3::new(0.5, 90.0, 0.5);
    let before = before_sky();
    // Where each seat's crops stand, (x, y) of a 160x90 window's corner: on
    // a cloud's edge against the sky, where softness shows first, and in
    // the middle of a body, where a smooth grey mass shows.
    let seats: [DetailSeat; 3] = [
        ("noon_up30", 0.5, (30.0, 30.0), [(280, 300), (620, 440)], [(760, 160), (60, 420)]),
        ("noon_horizon", 0.5, (30.0, 6.0), [(80, 130), (660, 230)], [(900, 60), (120, 200)]),
        ("sunset_w_up20", 0.735, (180.0, 20.0), [(300, 300), (760, 300)], [(150, 120), (950, 300)]),
    ];
    let scale = march_scale_for(Quality::High);
    for (name, hour, look, edges, bodies) in seats {
        let sky = Sky::new(hour, 900.0);
        let mut pictures = Vec::new();
        if let Some(old) = &before {
            OFFSCREEN_SKY_SOURCE.with(|s| *s.borrow_mut() = Some(old.clone()));
            pictures.push(("before", run(&rig, &sky, eye, &[look], size, false, MARCH_SCALE).pop().unwrap()));
            OFFSCREEN_SKY_SOURCE.with(|s| *s.borrow_mut() = None);
        }
        pictures.push(("after", run(&rig, &sky, eye, &[look], size, false, scale).pop().unwrap()));
        for (kind, picture) in &pictures {
            picture.save(format!("{out}/{name}_{kind}.png")).expect("png");
            let crops = edges.iter().map(|at| ("edge", at)).chain(bodies.iter().map(|at| ("body", at)));
            for (i, (part_name, &(x, y))) in crops.enumerate() {
                let part = image::imageops::crop_imm(picture, x, y, 160, 90).to_image();
                image::imageops::resize(&part, 480, 270, image::imageops::FilterType::Nearest)
                    .save(format!("{out}/{name}_{kind}_{part_name}{}_x3.png", i % 2))
                    .expect("png");
            }
        }
        println!("{name}");
    }
}

/// **At Высоко a cloud's rim is the march at the frame's size, not the
/// stretch of a third of it** (`CLOUD_RIM_STEP` in `sky.wgsl`). The owner
/// saw every edge as a soft ramp a dozen pixels wide, in the sky and in
/// every lake that mirrors it: the small picture read through the tent
/// that averages its jitter. Held to the march at the frame's full size
/// over the pixels where the stretch and that march part -- the rims --
/// against the same sky with the rim pass compiled out. Measured at 9.65
/// levels against 13.86 over 1522 rim pixels: not to nothing, because the
/// full-size march is its own 2x2 jitter through the tent and the rim's ray
/// stands at the middle of its step, and its colour is the small picture's.
/// The stretch is 1.0 of itself; four fifths is the line.
#[test]
fn at_high_light_a_cloud_s_rim_is_marched_at_the_frame_s_size_and_not_stretched() {
    let Some(rig) = rig(Quality::High) else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let line = "const CLOUD_RIM_STEP: u32 = 2u;";
    assert_eq!(sky_text().matches(line).count(), 1, "sky.wgsl no longer carries `{line}`");
    let size = (512, 288);
    let eye = DVec3::new(0.5, 90.0, 0.5);
    let sky = Sky::new(0.5, 900.0);
    let look = (30.0, 6.0);
    let scale = march_scale_for(Quality::High);
    let full = run(&rig, &sky, eye, &[look], size, false, 1).pop().unwrap();
    let rimmed = run(&rig, &sky, eye, &[look], size, false, scale).pop().unwrap();
    OFFSCREEN_SKY_SOURCE.with(|s| *s.borrow_mut() = Some(sky_text().replacen(line, "const CLOUD_RIM_STEP: u32 = 3u;", 1)));
    let stretched = run(&rig, &sky, eye, &[look], size, false, scale).pop().unwrap();
    OFFSCREEN_SKY_SOURCE.with(|s| *s.borrow_mut() = None);
    let (mut apart, mut left, mut rims) = (0.0f32, 0.0f32, 0usize);
    for ((f, r), s) in full.pixels().zip(rimmed.pixels()).zip(stretched.pixels()) {
        let soft = (luma(s) - luma(f)).abs();
        if soft > 8.0 {
            apart += soft;
            left += (luma(r) - luma(f)).abs();
            rims += 1;
        }
    }
    assert!(rims > 200, "the seat has no rims to look at ({rims} pixels)");
    let (apart, left) = (apart / rims as f32, left / rims as f32);
    println!("over {rims} rim pixels: stretched {apart:.2} levels from the full march, with the rim pass {left:.2}");
    assert!(left < apart * 0.8,"the rims are the stretch again: {left:.2} levels from the full-size march against {apart:.2} without the rim pass");
}

/// The lighting step a tool draws at: `CLOUDS_LIGHTING=balanced` (or
/// `simple`) for the steps under Высоко, which is the default.
fn lighting_from_env() -> Quality {
    match std::env::var("CLOUDS_LIGHTING").as_deref() {
        Ok("simple") => Quality::Simple,
        Ok("balanced") => Quality::Balanced,
        _ => Quality::High,
    }
}

/// The corner of the `w` x `h` window, on a grid of half windows, where two
/// pictures of one seat differ most: where a soft edge and a sharp one part.
fn where_they_differ(a: &image::RgbaImage, b: &image::RgbaImage, (w, h): (u32, u32)) -> (u32, u32) {
    let mut best = (0.0f32, (0, 0));
    for y in (0..=a.height() - h).step_by(h as usize / 2) {
        for x in (0..=a.width() - w).step_by(w as usize / 2) {
            let mut sum = 0.0;
            for j in y..y + h {
                for i in x..x + w {
                    sum += (luma(a.get_pixel(i, j)) - luma(b.get_pixel(i, j))).abs();
                }
            }
            if sum > best.0 {
                best = (sum, (x, y));
            }
        }
    }
    best.1
}

/// **The edges of the clouds, before and after, on one sheet**: noon thirty
/// degrees up, noon toward the horizon and a sunset, at Высоко and at
/// Средне, each a row of four-times crops -- before (the sky
/// `CLOUDS_BEFORE_SKY` names), after (this one) and the march at the
/// frame's full size, the reference neither can beat. The crop stands
/// where before and the reference part most, which is a cloud's edge.
/// Writes `edges_sheet.png` (rows in that order, Высоко's three first) and
/// every picture whole.
///
/// ```text
/// CLOUDS_BEFORE_SKY=<old sky.wgsl> GPU_REPRO_DIR=<absolute dir> \
///     cargo test -p primitive_client --profile quick --lib \
///     what_the_cloud_edges_look_like -- --ignored --nocapture
/// ```
#[test]
#[ignore = "a tool: needs a GPU; writes the cloud edges' before-and-after sheet"]
fn what_the_cloud_edges_look_like() {
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let before = before_sky();
    let size = (1280, 720);
    let eye = DVec3::new(0.5, 90.0, 0.5);
    let window = (128, 72);
    let zoom = 4;
    let mut rows: Vec<Vec<image::RgbaImage>> = Vec::new();
    for lighting in [Quality::High, Quality::Balanced] {
        let Some(rig) = rig(lighting) else {
            println!("no GPU adapter on this machine; skipping");
            return;
        };
        let scale = march_scale_for(lighting);
        for (name, hour, look) in [
            ("noon_up30", 0.5f32, (30.0f32, 30.0f32)),
            ("noon_horizon", 0.5, (30.0, 6.0)),
            ("sunset_w_up20", 0.735, (180.0, 20.0)),
        ] {
            let sky = Sky::new(hour, 900.0);
            let mut pictures = Vec::new();
            if let Some(old) = &before {
                OFFSCREEN_SKY_SOURCE.with(|s| *s.borrow_mut() = Some(old.clone()));
                pictures.push(("before", run(&rig, &sky, eye, &[look], size, false, scale).pop().unwrap()));
                OFFSCREEN_SKY_SOURCE.with(|s| *s.borrow_mut() = None);
            }
            pictures.push(("after", run(&rig, &sky, eye, &[look], size, false, scale).pop().unwrap()));
            pictures.push(("full", run(&rig, &sky, eye, &[look], size, false, 1).pop().unwrap()));
            let (soft, full) = (&pictures[0].1, &pictures[pictures.len() - 1].1);
            let (x, y) = where_they_differ(soft, full, window);
            let step = format!("{lighting:?}").to_lowercase();
            let mut row = Vec::new();
            for (kind, picture) in &pictures {
                picture.save(format!("{out}/{step}_{name}_{kind}.png")).expect("png");
                let part = image::imageops::crop_imm(picture, x, y, window.0, window.1).to_image();
                row.push(image::imageops::resize(&part, window.0 * zoom, window.1 * zoom, image::imageops::FilterType::Nearest));
            }
            let (first, now) = (difference(soft, full), difference(&pictures[pictures.len() - 2].1, full));
            println!("{step} {name}: crop at ({x}, {y}); from the full march, first {:.2} levels, after {:.2}", first.0, now.0);
            rows.push(row);
        }
    }
    let (cw, ch) = (window.0 * zoom, window.1 * zoom);
    let columns = rows.iter().map(Vec::len).max().unwrap_or(0) as u32;
    let mut sheet = image::RgbaImage::from_pixel(columns * (cw + 8), rows.len() as u32 * (ch + 8), image::Rgba([0, 0, 0, 255]));
    for (j, row) in rows.iter().enumerate() {
        for (i, crop) in row.iter().enumerate() {
            image::imageops::replace(&mut sheet, crop, i64::from(i as u32 * (cw + 8)), i64::from(j as u32 * (ch + 8)));
        }
    }
    sheet.save(format!("{out}/edges_sheet.png")).expect("png");
}

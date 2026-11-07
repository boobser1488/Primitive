//! What a scenario looked at, through the real renderer.
//!
//! The same offscreen path every `*_repro` uses (`draw_scene`: the game's
//! `shader.wgsl`, its texture array and its sampler) over the meshes the
//! real mesher builds from what *this client* has been told -- so a
//! picture of a scenario is a picture of the world the assertions were
//! made against, not a world rebuilt for the camera.
//!
//! Loaded once per process: the texture array is the slow part, and a run
//! of scenarios that each loaded it would spend its time there.

use std::path::Path;
use std::sync::OnceLock;

use primitive_shared::types::ChunkPos;

use super::Scenario;
use crate::engine::texture::TextureManager;

const SIZE: (u32, u32) = (960, 540);

/// **What a test that exists for its pictures asks of them**, beyond what
/// every scenario's picture is: the hour, how far round the player the
/// world is drawn, the season's turf and crowns, the sky's own colours,
/// and the size of the frame. Set for the pictures that follow on this
/// thread (`ask`), and nothing by default -- so every other scenario's
/// picture stays exactly what it was, five chunks across at noon in
/// summer's pictures under the Simple sky, and a test that measures pixels
/// in one keeps measuring the same picture.
///
/// It exists for `homestead_photos_tests`: the wiki's and the site's
/// pictures of the homestead were taken through a window
/// (`shoot_homestead.ps1`), and this takes the same seats with none. A
/// view from a hill needs more than two chunks either side of the player,
/// a winter yard under green crowns is not winter, and a golden-hour house
/// under a grey Simple sky is not golden. Rejected: environment variables
/// like `PRIMITIVE_SCENARIO_HOUR` -- one hour for a whole run, where a list
/// of seats wants one a seat, and setting the environment from inside a
/// test races the other tests reading it.
#[derive(Clone, Copy, Default)]
pub(super) struct Asked {
    /// The hour, as a fraction of the day; `PRIMITIVE_SCENARIO_HOUR` or noon
    /// otherwise.
    pub hour: Option<f32>,
    /// Chunks drawn either side of the player's; two otherwise. The fog is
    /// held to the edge of what is drawn, so the edge reads as distance.
    pub reach: Option<i32>,
    /// The turf, the crowns and the flowers on the server's day of the year
    /// (`engine::year`), as the frame meshes them; summer's otherwise.
    pub year: bool,
    /// The sky's colours, the sunset and the fires' halo at the default
    /// lighting step (`OFFSCREEN_LIT`); the Simple step otherwise.
    pub lit: bool,
    /// The frame's size; `SIZE` otherwise. Kept at sixteen by nine: the
    /// camera is built at `SIZE`'s shape.
    pub size: Option<(u32, u32)>,
    /// No prints in the ground. For a picture taken by a body nobody sees:
    /// the photographer is set down beside the subject and walks nowhere,
    /// but its landing leaves a print in the turf of a yard nobody crossed.
    pub no_prints: bool,
}

thread_local! {
    static ASKED: std::cell::Cell<Asked> = std::cell::Cell::new(Asked::default());
}

/// Sets what the next pictures on this thread are taken with. See [`Asked`].
pub(super) fn ask(asked: Asked) {
    ASKED.with(|cell| cell.set(asked));
}

pub(super) fn write(scenario: &Scenario, dir: &Path, name: &str, specks: &[(glam::DVec3, f32, primitive_shared::types::BlockId)]) {
    write_as(scenario, dir, name, specks, false);
}

/// `write`, the animals drawn either fresh from the last snapshot (`live`
/// false, see `render`) or as the client's own entity list has them this
/// frame -- mid-stride, mid-beat, eased.
pub(super) fn write_as(scenario: &Scenario, dir: &Path, name: &str, specks: &[(glam::DVec3, f32, primitive_shared::types::BlockId)], live: bool) {
    let Some(png) = render_as(scenario, specks, live) else {
        println!("[scenario] no GPU adapter; no picture of {name}");
        return;
    };
    let path = dir.join(format!("{name}.png"));
    // The *file's* folder, not the one that was asked for: a name may
    // carry a path of its own (`caves/wall-before`), and creating only
    // the top folder left those two scenarios panicking on a write to a
    // directory that was never made -- but only when shots were turned
    // on, which is why it went unnoticed.
    let _ = std::fs::create_dir_all(path.parent().unwrap_or(dir));
    png.save(&path).expect("write png");
    println!("[scenario] {}", path.display());
}

/// The camera a picture is taken with: the scenario's eye and look, at the
/// picture's shape and the settings' field of view -- for a scenario that
/// draws something of its own over the picture where the picture put it.
pub(super) fn camera(scenario: &Scenario) -> crate::engine::camera::Camera {
    let settings = settings();
    let mut camera = crate::engine::camera::Camera::new(scenario.camera.position, SIZE.0 as f32 / SIZE.1 as f32);
    camera.yaw = scenario.camera.yaw;
    camera.pitch = scenario.camera.pitch;
    camera.fov_y_radians = settings.fov_degrees.to_radians();
    camera
}

fn settings() -> crate::settings::ClientSettings {
    // **A reporting player's fov and filtering, when asked**:
    // `PRIMITIVE_SCENARIO_FOV=95 PRIMITIVE_SCENARIO_ANISOTROPY=16`. A
    // picture at the default seventy degrees is a picture from a place no
    // player who reported the fault was standing.
    let read = |name: &str| std::env::var(name).ok().and_then(|v| v.parse::<f32>().ok());
    let mut settings = crate::settings::ClientSettings::default();
    if let Some(fov) = read("PRIMITIVE_SCENARIO_FOV") {
        settings.fov_degrees = fov;
    }
    if let Some(anisotropy) = read("PRIMITIVE_SCENARIO_ANISOTROPY") {
        settings.anisotropy = anisotropy as _;
    }
    settings
}

/// The graphics card and the atlas every picture is drawn with, loaded once
/// per process: `None` without a card.
pub(super) fn gpu() -> Option<(&'static wgpu::Device, &'static wgpu::Queue, &'static TextureManager)> {
    let (device, queue) = crate::engine::test_gpu()?;
    static TEXTURES: OnceLock<TextureManager> = OnceLock::new();
    let textures = TEXTURES.get_or_init(|| {
        let assets = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
        TextureManager::load(device, queue, assets, settings().anisotropy).expect("textures load")
    });
    Some((device, queue, textures))
}

/// What `write` writes, without the file: `None` without a graphics card.
pub(super) fn render(scenario: &Scenario, specks: &[(glam::DVec3, f32, primitive_shared::types::BlockId)]) -> Option<image::RgbaImage> {
    render_as(scenario, specks, false)
}

/// `render`, with the animals drawn `live` or fresh: see `write_as`.
///
/// **Live for a thing in motion.** Fresh from a snapshot an animal has no
/// speed, no climb and no wingbeat -- the client measures those between
/// snapshots -- so a grouse photographed in the air that way hung there with
/// its legs down and its wings held flat, which is a picture of the shot and
/// not of the game.
pub(super) fn render_as(
    scenario: &Scenario,
    specks: &[(glam::DVec3, f32, primitive_shared::types::BlockId)],
    live: bool,
) -> Option<image::RgbaImage> {
    let (device, queue, textures) = gpu()?;
    let read = |name: &str| std::env::var(name).ok().and_then(|v| v.parse::<f32>().ok());
    let asked = ASKED.with(std::cell::Cell::get);
    let mut settings = settings();
    if asked.lit {
        settings.lighting = crate::engine::lighting::default_quality();
    }
    let reach = asked.reach.unwrap_or(2);
    // The meshes, with the real face layers this time: the ones the
    // assertions read use empty layers because they ask where, not what.
    let layers = textures.face_layers();
    let centre = ChunkPos::from_world(scenario.player.position.x.floor() as i32, scenario.player.position.z.floor() as i32);
    let mut light = primitive_shared::lighting::LightMap::new();
    let mut around = Vec::new();
    for dz in -reach..=reach {
        for dx in -reach..=reach {
            let pos = ChunkPos::new(centre.x + dx, centre.z + dz);
            if scenario.chunks.is_loaded(pos) {
                light.load_chunk(&scenario.chunks, pos);
                around.push(pos);
            }
        }
    }
    // The foliage's tint from the world's own generator when the picture is
    // of a world rather than of a scenario's plot (`Asked::year`): a world
    // made at another scale or zone than the seed's default is coloured by
    // its own climate, as the game colours it (`WorldGen::as_welcomed`).
    let welcome = &scenario.welcome;
    let generator = if asked.year {
        primitive_shared::worldgen::WorldGen::as_welcomed(
            welcome.world_seed,
            welcome.preset,
            welcome.zone,
            welcome.scale,
            welcome.planet.unwrap_or_default(),
            welcome.landing,
            welcome.origin,
        )
    } else {
        primitive_shared::worldgen::WorldGen::new(welcome.world_seed)
    };
    let days = if asked.year { scenario.server().world_days() } else { 0.0 };
    let mut cache = Box::<crate::engine::mesh::Neighbourhood>::default();
    // The item-format half of what the entity list draws -- drops, arrows,
    // a stone in the air -- about the frame's render origin, the block under
    // the eye (`OFFSCREEN_ITEMS`).
    let mut items: (Vec<crate::engine::item_model::ItemVertex>, Vec<u32>) = (Vec::new(), Vec::new());
    let eye_block = scenario.camera.position.floor();
    let meshes: Vec<_> = around
        .into_iter()
        .map(|pos| {
            cache.fill(pos, &scenario.chunks, &light);
            // **...and the water the chunk's holders hold**, which the blocks
            // do not say (`primitive_shared::held`), as the game's own meshing
            // sets it (`frame::meshing`). Left out, every photograph drew a
            // snapshot nobody told: hollow logs dry, and water a terrace of
            // lips held -- server and client agreeing on every eighth -- as
            // bare mown turf beside the stone strip whose water was plain.
            cache.set_held_around(pos, |p| scenario.chunks.held_in(p));
            // **The meadow as a desktop draws it**, blades and all: a
            // picture of a mow taken with the blades off was a picture of the
            // one thing the mow does not change (`Scenario::blades_over`).
            cache.grow_blades(crate::engine::meadow::Density::Thick);
            // The day of the year, as `frame::meshing` sets it, when asked.
            if asked.year {
                cache.in_season(primitive_shared::season::Season::at(days));
                cache.in_year(crate::engine::year::YearKey::at(days), &scenario.chunks.trunks_near(pos));
            }
            let mut buffers = crate::engine::mesh::MeshBuffers::default();
            crate::engine::mesh::build_mesh(pos, &cache, &layers, &generator, &mut buffers);
            // ...and whatever the scenario asked to be seen in this chunk.
            let (ox, oz) = (f64::from(pos.x) * 16.0, f64::from(pos.z) * 16.0);
            let mine: Vec<([f32; 3], f32, u32)> = specks
                .iter()
                .filter(|(at, _, _)| ChunkPos::from_world(at.x.floor() as i32, at.z.floor() as i32) == pos)
                .map(|&(at, half, block)| {
                    let local = [(at.x - ox) as f32, at.y as f32, (at.z - oz) as f32];
                    (local, half, layers.layer_for_face(block, crate::engine::texture::FACE_TOP))
                })
                .collect();
            crate::engine::mesh::add_specks(&mut buffers, &mine);
            // **...and the animals**, which the offscreen tool does not draw
            // either: every entity this client has been told about, built by
            // the game's own entity list around this chunk's corner and put in
            // the chunk the camera stands in. Built fresh from the last states
            // heard rather than from a list that has been easing them, so what
            // is drawn is the pose the snapshot says -- lying, head up, in the
            // water -- and not somewhere between two.
            if pos == centre {
                let states = scenario.in_view.clone();
                let mut fresh = crate::logic::entities::Entities::default();
                let drawn = if live {
                    &scenario.sim
                } else {
                    fresh.apply_snapshot(1, &states);
                    fresh.tick(0.0);
                    &fresh
                };
                let (mut vertices, mut indices) = (Vec::new(), Vec::new());
                drawn.build_meshes_into(
                    glam::Vec3::new(ox as f32, 0.0, oz as f32),
                    &layers,
                    &light,
                    Some(textures),
                    &mut vertices,
                    &mut indices,
                    &mut items.0,
                    &mut items.1,
                );
                crate::engine::mesh::add_geometry(&mut buffers, &vertices, &indices);
                // Built about this chunk's corner; drawn about the eye's block.
                let shift = glam::DVec3::new(ox, 0.0, oz) - eye_block;
                for vertex in &mut items.0 {
                    let p = glam::DVec3::from_array(vertex.position.map(f64::from)) + shift;
                    vertex.position = p.as_vec3().to_array();
                }
            }
            // **...and the player's own body under the eye**, when the
            // scenario asks for it (`Scenario::shoot_own_body`): the figure
            // `run` draws round the eye (`OwnBody::build_into`), with the
            // carried things about the eye's block. Asked for rather than
            // always, because the pictures other scenarios measure pixels in
            // were taken without it.
            // ...and everybody else, played back as this client plays them
            // (`Scenario::shoot_others`), for the same reason asked for.
            if pos == centre && (scenario.shoot_own_body || scenario.shoot_others) {
                let mut actors = (Vec::new(), Vec::new());
                if scenario.shoot_own_body {
                    scenario.own_body.build_into(eye_block.as_vec3(), &light, &mut actors.0, &mut actors.1);
                    // Its arms with it: the frame draws them over the world
                    // (`OwnBody::build_arms_into`), a picture of the body
                    // in the world's depth is near enough.
                    scenario.own_body.build_arms_into(eye_block.as_vec3(), &light, &mut actors.0, &mut actors.1);
                }
                if scenario.shoot_others {
                    crate::net::remote_players::build_actor_mesh_into(&scenario.remote, None, eye_block.as_vec3(), &light, &mut actors.0, &mut actors.1);
                }
                crate::engine::renderer::offscreen_repro::OFFSCREEN_ACTORS.with(|cell| *cell.borrow_mut() = actors);
            }
            // **...and the trees in the air** (`tree_fall`), at the scenario's
            // moment, into the chunk the camera stands in for the animals'
            // reason.
            if pos == centre && !scenario.falls.is_empty() {
                let (mut vertices, mut indices) = (Vec::new(), Vec::new());
                scenario.falls.build_into(
                    scenario.now(),
                    glam::Vec3::new(ox as f32, 0.0, oz as f32),
                    &layers,
                    &light,
                    &mut vertices,
                    &mut indices,
                );
                crate::engine::mesh::add_geometry(&mut buffers, &vertices, &indices);
            }
            // **...and what is in every mortar in this chunk, and its pestle**
            // (`logic::mortar`), at the scenario's moment: the frame draws
            // them over the bowl the chunk draws, and so does this.
            let (mut vertices, mut indices) = (Vec::new(), Vec::new());
            for (cell, ground, phase) in scenario.chunks.mortars.drawn() {
                if ChunkPos::from_world(cell.0, cell.2) != pos {
                    continue;
                }
                let Some(block) = scenario.chunks.block_at(cell.0, cell.1, cell.2) else { continue };
                let corner = glam::DVec3::new(f64::from(cell.0), f64::from(cell.1), f64::from(cell.2));
                let (sky, block_light) = crate::logic::entities::sampled_light(corner + glam::DVec3::splat(0.5), &light);
                let at = [(corner.x - ox) as f32, corner.y as f32, (corner.z - oz) as f32];
                let spin = scenario.chunks.mortars.spin_at(cell);
                crate::logic::mortar::draw_moving(at, block, (ground, phase, spin), &layers, sky | (block_light << 4), &mut vertices, &mut indices);
            }
            // ...and every spit's pole and roast (`logic::spit`).
            for (cell, sides, angle) in scenario.chunks.spits.drawn() {
                if ChunkPos::from_world(cell.0, cell.2) != pos {
                    continue;
                }
                let Some(block) = scenario.chunks.block_at(cell.0, cell.1, cell.2) else { continue };
                let corner = glam::DVec3::new(f64::from(cell.0), f64::from(cell.1), f64::from(cell.2));
                let (sky, block_light) = crate::logic::entities::sampled_light(corner + glam::DVec3::splat(0.5), &light);
                let at = [(corner.x - ox) as f32, corner.y as f32, (corner.z - oz) as f32];
                crate::engine::mesh::spit_moving(at, block, sides, angle, &layers, sky | (block_light << 4), &mut vertices, &mut indices);
            }
            if !vertices.is_empty() {
                crate::engine::mesh::add_geometry(&mut buffers, &vertices, &indices);
            }
            (pos, buffers)
        })
        .collect();
    // **The hour, when asked**: `PRIMITIVE_SCENARIO_HOUR=0` is midnight.
    // Noon otherwise, which is what every picture before this was taken at;
    // a scenario about lamps has nothing to show at noon.
    let hour = asked.hour.or_else(|| read("PRIMITIVE_SCENARIO_HOUR")).filter(|h| h.is_finite()).map_or(0.5, |h| h.rem_euclid(1.0));
    let sky = crate::engine::sky::Sky::new(hour, 900.0);
    let camera = camera(scenario);
    crate::engine::renderer::offscreen_repro::OFFSCREEN_ITEMS.with(|cell| *cell.borrow_mut() = items);
    // **...and the prints in the ground**, as this client holds them, through
    // the game's own builder and pipeline (`engine::tracks`), about the eye's
    // block as the items are.
    let mut tracks = (Vec::new(), Vec::new());
    if !asked.no_prints {
        crate::engine::tracks::build_into(
            &scenario.sim.tracks.drawn((scenario.camera.position.x, scenario.camera.position.z)),
            eye_block.as_vec3(),
            |x, y, z| scenario.chunks.block_at(x, y, z),
            &light,
            &layers,
            scenario.sim.tracks.wrap(),
            &mut tracks.0,
            &mut tracks.1,
        );
    }
    crate::engine::renderer::offscreen_repro::OFFSCREEN_TRACKS.with(|cell| *cell.borrow_mut() = tracks);
    // The lit sky wants the terrain shader compiled for the same step, as
    // the frame compiles it (`water_repro`'s dusk lake does the same).
    let lit_source = asked
        .lit
        .then(|| crate::engine::opt::specialise(settings.lighting.specialise(include_str!("../engine/shader.wgsl"))).into_owned());
    let source = lit_source.as_deref().unwrap_or(include_str!("../engine/shader.wgsl"));
    crate::engine::renderer::offscreen_repro::OFFSCREEN_LIT.with(|on| on.set(asked.lit));
    let mut png = crate::engine::renderer::offscreen_repro::draw_scene(
        device,
        queue,
        textures,
        &settings,
        &camera,
        &sky,
        &meshes,
        asked.size.unwrap_or(SIZE),
        source,
        asked.reach.map(|reach| (reach * 16) as f32),
        None,
        scenario.player.in_water,
        settings.msaa.max(1),
    );
    crate::engine::renderer::offscreen_repro::OFFSCREEN_LIT.with(|on| on.set(false));
    for pixel in png.pixels_mut() {
        pixel.0[3] = 255;
    }
    Some(png)
}

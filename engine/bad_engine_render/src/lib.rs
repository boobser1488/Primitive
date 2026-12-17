//! Bad Engine's rendering infrastructure: what a renderer stands on, short
//! of the renderer.
//!
//! | module       | what it owns                                            |
//! |--------------|---------------------------------------------------------|
//! | `camera`     | view and projection, about a render origin that moves in whole blocks |
//! | `frustum`    | which chunks the camera can actually see                |
//! | `sections`   | which sixteen-block sections of them sight can reach    |
//! | `arena`      | one vertex and one index buffer every chunk is drawn from, grown and quarantined |
//! | `gpu_timing` | what each pass cost the card, without stalling the frame |
//! | `capture`    | one frame written to a PNG, and the look and the eye a photograph is taken from |
//! | `atlas`      | a texture atlas laid across as many arrays as the device allows |
//! | `mod_pass`   | a full-screen pass in somebody else's WGSL over the finished frame |
//! | `haze`       | heat shimmer: the world read back bent, over hot ground and over a fire |
//! | `stars`      | a night sky made from a seed, and how it stands at an hour, a share of the year and a latitude |
//! | `sky`        | the hour a networked world is at and how a client keeps it, where the sun and the moon stand, how a cover of cloud eases toward its weather -- no colour in it |
//! | `sun_fx`     | the sun in the eye: glare, ghosts and shafts, the walk that says whether the sun is covered |
//! | `switch`     | switches in the environment, under the game's prefix and the engine's |
//! | `device`     | the instance's flags, the device's limits and optional features, and one test device a binary |
//! | `targets`    | the images a frame is drawn into: the swapchain's size, the share of it drawn, the sample count, the multisampled, scene and small-sky textures |
//! | `vertex`     | the vertex formats of a figure, the view model and the overlay, with the overlay's shader |
//! | `grade`      | the colour grade on the CPU, read off a shader's shared block |
//! | `sky_shader` | the sky's WGSL -- gradient, sun, moon, stars, deck and volume -- and the look a game writes into it |
//! | `lamp_shadow` | the blocks round the player as a small volume a fire's light and the sun walk through, and the fires a frame hands the shader |
//! | `lighting`   | the lighting step a frame's shaders are compiled at, and the rewrite of their switch lines |
//! | `clouds`     | the cloud layer marched as a volume, its noise, its pipelines and the picture laid over the sky |
//! | `skins`      | the pictures a figure can wear, as one mip-mapped texture array |
//! | `dynamic_mesh` | geometry rewritten every frame into buffers that persist |
//! | `outline`    | one thin line round the silhouette of what the crosshair is on, by the stencil |
//! | `shine`      | ice and worked metal mirroring the water's copy of the screen, by Fresnel |
//! | `map_paper`  | a map's paper, ink and tiles as one array with its two samplers |
//! | `reflection` | what water mirrors past one colour: the sky's picture, the screen's copy, the mirrored world, and the row of steps |
//! | `decal`      | a quad that multiplies the ground already drawn -- a print, lit as the ground is |
//! | `shadow`     | the sun's shadow picture as numbers: where it stands, how it steps with the sun, when and where it is retaken, the near picture |
//! | `globals`    | the frame's one uniform block, which every pass reads |
//! | `wgsl`       | a shader specialised by text: a block between markers swapped, a named value written over |
//!
//! ## What a game brings
//!
//! Its renderer, its shaders and its pictures (for now: plan step 8 is the
//! renderer), the prefix its switches are spelled with
//! ([`switch::Env::with_prefix`]), and the views of whatever atlas it
//! filled ([`atlas::AtlasBinding`]). Nothing here names a block, a season
//! or a rule; a chunk is a position and a height (`bad_engine_core`).
//! The passes ask for numbers: how hot the ground is and where each fire
//! stands (`haze`), the hour and how much of the year has gone (`stars`)
//! -- the calendar and the fire are the game's. The sky's clock takes the
//! server's sync period in seconds and the moon's phase as a share of a
//! turn; `sun_fx` takes the share of each cell's light a block lets
//! through, as a closure, and the sky's own WGSL as text (the glare is two
//! entry points in it). The grade takes the shader its numbers are read
//! from (`grade::Grade::read`); the frame's targets take the window's size
//! and the share of it the game's resolution setting settled on.
//!
//! Where a moved file's comments name something in backticks that is not
//! in this crate (`Renderer::render`, `campfire::Flame::heat`), it is the
//! game the code came out of, kept because it says *why* a number is what
//! it is and which failure a player saw.
//!
//! ## Two lines that are not to be crossed
//!
//! - **[`device::instance_flags`] never carries wgpu's `DEBUG`.** It puts
//!   a shader's whole text into one SPIR-V instruction with a sixteen-bit
//!   length, and a large shader wraps it -- see the function.
//! - **[`device::test_gpu`] is one device per test binary.** Concurrent
//!   devices are what drivers are worst at -- see the function.

pub mod arena;
pub mod atlas;
pub mod camera;
pub mod bbmodel;
pub mod capture;
pub mod clouds;
pub mod decal;
pub mod device;
pub mod dynamic_mesh;
pub mod frustum;
pub mod globals;
pub mod gpu_timing;
pub mod grade;
pub mod haze;
pub mod lamp_shadow;
pub mod lighting;
pub mod map_paper;
pub mod mod_pass;
pub mod outline;
pub mod reflection;
pub mod sections;
pub mod shadow;
pub mod shine;
pub mod sky;
pub mod sky_shader;
pub mod skins;
pub mod stars;
pub mod sun_fx;
pub mod switch;
pub mod targets;
pub mod vertex;
pub mod wgsl;

/// This crate's fingerprint, as compiled into whoever links it: a hash of
/// its own source, features, target and compiler, worked out by the build
/// script every Bad Engine crate shares (`bad_engine_build::stamp_abi`).
/// A game folds it into the number its native mods are checked against,
/// because a layout that moved in here moves under a mod too -- a mod's
/// pass is a [`mod_pass::ModPass`] now.
pub const FINGERPRINT: u64 = match u64::from_str_radix(env!("BAD_ENGINE_ABI_FINGERPRINT"), 16) {
    Ok(number) => number,
    Err(_) => panic!("the build script writes sixteen hex digits"),
};

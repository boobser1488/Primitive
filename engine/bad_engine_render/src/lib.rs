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
//! | `switch`     | switches in the environment, under the game's prefix and the engine's |
//! | `device`     | the instance's flags, the device's limits, and one test device a binary |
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
//! -- the calendar and the fire are the game's.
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
pub mod capture;
pub mod device;
pub mod frustum;
pub mod gpu_timing;
pub mod haze;
pub mod mod_pass;
pub mod sections;
pub mod stars;
pub mod switch;

/// This crate's fingerprint, as compiled into whoever links it: a hash of
/// its own source, features, target and compiler, worked out by the build
/// script every Bad Engine crate shares (`bad_engine_core/abi_stamp.rs`).
/// A game folds it into the number its native mods are checked against,
/// because a layout that moved in here moves under a mod too -- a mod's
/// pass is a [`mod_pass::ModPass`] now.
pub const FINGERPRINT: u64 = match u64::from_str_radix(env!("BAD_ENGINE_ABI_FINGERPRINT"), 16) {
    Ok(number) => number,
    Err(_) => panic!("the build script writes sixteen hex digits"),
};

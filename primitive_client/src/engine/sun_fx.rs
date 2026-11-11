//! The sun in the eye: Bad Engine's since step 8b-1
//! (`bad_engine_render::sun_fx` -- the row's steps, the glare's and the
//! shafts' arithmetic, the uniform block, the walk toward the sun, the
//! shafts' targets and pipelines, and `sun_rays.wgsl`), re-exported here
//! under the name it always had. Read the engine's module for what the
//! effects are and why each is drawn the way it is.
//!
//! What stayed is what knows this game's blocks and this game's sky:
//!
//! * **[`passes`]**, how much of a cell of each kind of block a ray toward
//!   the sun gets through -- a table of this game's block predicates -- and
//!   the [`seen_through`] that asks it. The engine's walk takes a closure
//!   that answers with the share; this one takes the closure the game has
//!   (`ChunkManager::block_at`, which answers with a block) and puts
//!   `passes` between, so the call in `lib.rs` is the call it was.
//! * **[`SunFxGpu`]**, because the glare and the ghosts are two entry
//!   points *in `sky.wgsl`* (`vs_sun_fx`, `fs_sun_fx`), which is the game's
//!   file until the renderer core moves (plan step 8b). The engine's
//!   constructor takes the sky's text; this wrapper is the constructor the
//!   renderer already calls, with that argument filled in, and everything
//!   else is the engine's type seen through `Deref`.
//!
//! **Rejected for the wrapper:** a free function `make_sun_fx(..)` beside
//! the engine's type. `renderer.rs` names the type (`Option<SunFxGpu>`,
//! `SunFxGpu::new(..)`), and its fields (`level`, `samples`, `group`) are
//! read through it in about ten places; a function would have meant touching
//! every one in the file that step 8b rewrites anyway.

pub use bad_engine_render::sun_fx::*;

use primitive_shared::types::BlockId;

/// How much of a leaf's cell a ray toward the sun gets through: see
/// [`passes`].
pub const LEAF_PASSES: f32 = 0.4;

/// How much of a cell of each kind of block a ray toward the sun gets
/// through.
///
/// **A leaf lets two fifths through**, because a crown drawn see-through is
/// a lattice with sky in it, and a sun behind one thickness of leaves is a
/// sun the player can see glinting through. Three thicknesses leave a
/// twentieth, which is a crown's middle. Plants and tufts are mostly air;
/// water is the lid of a pond the eye is above (under it, everything is off
/// anyway); a part block -- a fence, a slab, a door -- covers about half of
/// a cell seen from an arbitrary angle.
pub fn passes(id: BlockId) -> f32 {
    use primitive_shared::types::{is_air, is_cutout, is_leafy, is_liquid, is_opaque};
    if is_air(id) {
        1.0
    } else if is_opaque(id) {
        0.0
    } else if is_leafy(id) {
        LEAF_PASSES
    } else if is_liquid(id) {
        1.0
    } else if is_cutout(id) {
        0.8
    } else {
        0.5
    }
}

/// How much of the light from `toward` reaches `eye` through the loaded
/// blocks, 0..1: the engine's [`bad_engine_render::sun_fx::seen_through`]
/// with each block read as the share [`passes`] says it lets through.
///
/// `block` answers `None` for a column that is not loaded, which is open
/// sky.
pub fn seen_through(eye: glam::DVec3, toward: glam::Vec3, reach: f32, top: i32, block: impl Fn(i32, i32, i32) -> Option<BlockId>) -> f32 {
    bad_engine_render::sun_fx::seen_through(eye, toward, reach, top, |x, y, z| block(x, y, z).map(passes))
}

/// The engine's GPU half of the effects, made with this game's sky shader.
/// See the module's note on why a wrapper.
pub struct SunFxGpu(bad_engine_render::sun_fx::SunFxGpu);

impl SunFxGpu {
    /// Everything for `level` (which must not be `Off`): the engine's
    /// constructor, handed `sky.wgsl` as the module the glare and the
    /// ghosts are drawn from -- **as written**, not specialised for the
    /// lighting step and not graded, because those two entry points read
    /// neither and `deck_at` is the same at every step. The one rewrite is
    /// the cloud path (`clouds::specialise`): the glare asks the cloud the
    /// sky draws, deck or volume.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        samples: u32,
        depth_format: wgpu::TextureFormat,
        globals: &wgpu::BindGroupLayout,
        clouds: &wgpu::BindGroupLayout,
        level: SunEffects,
        // Which cloud the glare is to find in front of the sun: the one
        // the sky draws (`engine::clouds`, `cloud_cover`).
        cloud_path: crate::engine::clouds::CloudPath,
    ) -> Self {
        Self(bad_engine_render::sun_fx::SunFxGpu::new(
            device,
            format,
            samples,
            depth_format,
            globals,
            clouds,
            level,
            &crate::engine::clouds::specialise(crate::engine::sky::wgsl(), cloud_path),
        ))
    }
}

impl std::ops::Deref for SunFxGpu {
    type Target = bad_engine_render::sun_fx::SunFxGpu;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl std::ops::DerefMut for SunFxGpu {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

#[cfg(test)]
#[path = "sun_fx_tests.rs"]
mod tests;

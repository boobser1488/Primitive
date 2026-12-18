//! The cloud layer -- Bad Engine's since step 8b-2d-i
//! (`bad_engine_render::clouds`, re-exported here whole, the module note
//! with it). What is here is this game's three switches, read once and
//! handed to the engine as values, under the names its renderer and tools
//! always called, and the tests that draw this game's world through it.
//!
//! **Free functions, where two were associated ones.** `CloudVolume::new`,
//! `CloudVolume::gathers` and `CloudVolume::scale_for` read the switches; an
//! engine type cannot carry a game's functions, so [`volume`], [`gathers`]
//! and [`scale_for`] stand in for them and their four callers say so.

pub use bad_engine_render::clouds::*;

/// The path for a lighting step on a backend, unless
/// `PRIMITIVE_OPT_CLOUDS` says otherwise. An Android build is a phone's
/// GPU whatever it speaks (`default_path_on` has the measurement).
pub fn path_for(lighting: crate::engine::lighting::Quality, backend: wgpu::Backend) -> CloudPath {
    bad_engine_render::clouds::path_for(lighting, backend, cfg!(target_os = "android"), crate::engine::opt::clouds())
}

/// How much smaller than the frame the march is, at a lighting step, unless
/// `PRIMITIVE_OPT_CLOUD_SCALE` says otherwise.
pub fn scale_for(lighting: crate::engine::lighting::Quality) -> u32 {
    CloudVolume::scale_for(lighting, crate::engine::opt::cloud_scale())
}

/// Whether the volume is gathered over frames: only where
/// `PRIMITIVE_OPT_CLOUD_TEMPORAL=1` asks (see the engine's
/// `CloudVolume::gathers` for why it is off).
pub fn gathers() -> bool {
    CloudVolume::gathers(crate::engine::opt::cloud_temporal(), crate::engine::opt::cloud_scale())
}

/// A picture for a frame of `frame` pixels at a lighting step, at this
/// game's march scale.
pub fn volume(
    device: &wgpu::Device,
    layouts: &CloudLayouts,
    frame: (u32, u32),
    gather: bool,
    lighting: crate::engine::lighting::Quality,
) -> CloudVolume {
    CloudVolume::new(device, layouts, frame, gather, lighting, crate::engine::opt::cloud_scale())
}

#[cfg(test)]
#[path = "clouds_tests.rs"]
mod tests;

//! **The frame's one uniform block**: what every pass of a frame reads from
//! the same buffer -- the camera, the sun, the fog, the sky's clock, the
//! shadow's view, the moon and the stars -- written once a frame.
//!
//! One block shared by the terrain, the figures, the hand and the sky is
//! the point of it: when the sun and the fog live in one buffer updated once
//! a frame, the terrain and a figure cannot disagree about the hour, and the
//! class of bug where one thing is fogged and another is not cannot be
//! written down.
//!
//! **The block is an offset table**, so its order is the contract: a field
//! added in the middle moves every one after it in every shader that
//! declares the block -- a bug that compiles and draws nonsense. Fields are
//! appended at the end (see `anim`); this crate's test holds the block to
//! its WGSL twin in `sky.wgsl` by size, and a game's test holds its own
//! shaders' copies to that twin field by field.
//!
//! Moved out of a game's `renderer.rs` at Bad Engine step 8b-2b, with the
//! sky's shader that declares its twin. The fields are the ones that game's
//! renderer fills, and their notes still name its code.

use bytemuck::{Pod, Zeroable};

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub struct Globals {
    pub view_proj: [[f32; 4]; 4],
    pub camera_pos: [f32; 4],
    pub sun: [f32; 4],
    pub fog_color: [f32; 4],
    pub fog_params: [f32; 4],
    pub extra: [f32; 4],
    /// x: texture resolution in texels. The terrain shader needs it to
    /// snap UVs to texel centres -- see `crisp_uv` in shader.wgsl.
    pub texture_params: [f32; 4],
    /// Turns a clip-space point back into a world-space direction. The
    /// sky pass rests on it entirely: it draws one triangle over the
    /// screen and has to ask, per pixel, which way that pixel looks.
    pub inv_view_proj: [[f32; 4]; 4],
    /// x: time of day 0..1, y: how cloudy, z: seconds since start,
    /// w: how overcast the weather has made it.
    pub sky_params: [f32; 4],
    /// Where the frame's origin is in the world. See
    /// `FrameParams::render_origin`.
    ///
    /// Only the cloud layer reads it, and it has to: everything else is
    /// happier not knowing where it is, but a cloud has to stay over the
    /// same field as the origin moves under it, and that means adding
    /// the two back together.
    pub render_origin: [f32; 4],
    /// View space straight to clip space, for the first-person hand --
    /// which is the one thing in the frame that is not in the world and
    /// so has no business going through `view_proj`. See `vs_held` in
    /// shader.wgsl.
    pub hand_view_proj: [[f32; 4]; 4],
    /// The one animated run in the texture array: x = its first layer,
    /// y = frames per sheet, z = frames per second, w = how many layers
    /// the whole run is.
    ///
    /// **Appended at the end on purpose.** A uniform block is an offset
    /// table, so a field added in the middle moves everything after it
    /// in every shader that declares one -- which is a bug that compiles
    /// and draws nonsense. See the `every_shader_reads_the_same_globals`
    /// test, which exists because that happened.
    pub anim: [f32; 4],
    /// The colour of the direct light, and of the sky that fills its
    /// shadows. Appended at the end, for the reason `anim` above says.
    pub sun_color: [f32; 4],
    pub fill_color: [f32; 4],
    /// The sun's shadow map, as `engine::shadow::LightView::globals`
    /// hands it over, or zeroes on a frame that drew none -- which no
    /// shader reads, because the entry points that would are not bound
    /// on such a frame. Appended, for the reason `anim` gives.
    pub shadow_view_proj: [[f32; 4]; 4],
    pub shadow_params: [f32; 4],
    pub shadow_bias: [f32; 4],
    /// The sunset toward the sun and the halo round it, as
    /// `FrameParams::horizon_glow` and `sun_haze` carry them. Zero on a
    /// Simple frame, where no shader that reads them is compiled in.
    /// Appended, for the reason `anim` gives.
    pub horizon_glow: [f32; 4],
    pub sun_haze: [f32; 4],
    /// The sun's compass bearing, flat and unit length -- see `glow_dir`.
    ///
    /// **y and w carry the cloud deck's drift** (`FrameParams::cloud_drift`),
    /// because a bearing on the ground has no height and no fourth part, and
    /// the two slots were zeroes nothing read. Rejected: a new field at the
    /// end, which is a line in every shader that declares the block (see
    /// `anim`) for two numbers only the sky pass wants.
    pub glow_dir: [f32; 4],
    /// The moon, as `FrameParams::moon` carries it. Appended, for the reason
    /// `anim` gives.
    pub moon: [f32; 4],
    /// x: how much of the weather's rain has reached the ground, 0..1
    /// (`FrameParams::rain`); y: the curve of a planet's horizon
    /// (`FrameParams::curvature`); z..w spare. Appended, for the reason
    /// `anim` gives.
    pub weather: [f32; 4],
    /// The wind in the grass and the edge of the turf's blades, two rows:
    /// see `sway::Breeze::uniform`. Appended, for the reason `anim` gives.
    pub breeze: [[f32; 4]; 2],
    /// The night sky, as `FrameParams::stars` carries it: three rows that
    /// turn a direction into the sky's frame, and the moon's light. Only
    /// the sky pass reads it. Appended, for the reason `anim` gives.
    pub stars: [[f32; 4]; 4],
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **The block the CPU writes is the block the sky reads**, to the
    /// byte. A field added to one and not the other shifts everything after
    /// it on the card, and the sky would read the shadow's matrix as the
    /// moon.
    #[test]
    fn the_block_is_the_size_of_its_twin_in_the_sky_s_shader() {
        let module = naga::front::wgsl::parse_str(crate::sky_shader::SKY_WGSL).expect("sky.wgsl parses");
        let mut layouter = naga::proc::Layouter::default();
        layouter.update(module.to_ctx()).expect("sky.wgsl lays out");
        let (handle, _) = module
            .types
            .iter()
            .find(|(_, ty)| ty.name.as_deref() == Some("Globals"))
            .expect("sky.wgsl declares Globals");
        assert_eq!(layouter[handle].size as usize, std::mem::size_of::<Globals>());
    }
}

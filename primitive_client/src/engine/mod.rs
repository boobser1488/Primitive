//! The engine: everything that talks to the GPU, and everything that
//! exists only to feed it.
//!
//! This layer knows about wgpu, vertices, texture arrays, matrices and
//! shaders. It knows nothing about players, inventories, servers or
//! menus -- what it draws arrives as plain geometry and plain
//! parameters, and it hands back nothing but a rendered frame.
//!
//! That boundary is the point of the split. A renderer that reaches into
//! game state ends up with a copy of the rules inside it, and the two
//! drift; here the rules live in [`crate::logic`] and the drawing lives
//! here, with a vertex buffer between them.
//!
//! ## What is in it
//!
//! | module     | what it owns                                          |
//! |------------|-------------------------------------------------------|
//! | `renderer` | the device, the pipelines, one frame                   |
//! | `texture`  | the block/glyph texture array and the face lookup      |
//! | `mesh`     | the vertex format, and turning a chunk into triangles   |
//! | `lod`      | the same chunk out of bigger blocks, when it is far away |
//! | `meadow`   | the turf's own low blades, as thick as the step allows  |
//! | `year`     | which picture the turf and the crowns wear on a day of the year |
//! | `sway`     | the wind in the grass and the leaves, in the shader      |
//! | `mesher`   | doing that on worker threads                            |
//! | `camera`   | view and projection                                     |
//! | `frustum`  | which chunks the camera can actually see                |
//! | `sections` | which sixteen-block sections of them sight can reach     |
//! | `sky`      | the time of day, and the colours that follow from it    |
//! | `shadow`   | the sun's shadow map, when the player has asked for one |
//! | `tracks`   | the prints in the ground, multiplying the ground they lie on |
//! | `lighting` | how much colour the light carries, step by step          |
//! | `opt`      | the frame-cost experiments, one environment switch each  |
//! | `font`     | the bitmap glyphs the UI layer draws with               |
//! | `capture`  | one frame of it, written to a PNG                        |
//!
//! ## The three seams that go the other way
//!
//! `renderer` imports the vertex layouts of the hotbar, the remote
//! players and the first-person hand from [`crate::ui`], [`crate::net`]
//! and [`crate::logic`]. Those are GPU vertex formats living beside the
//! code that fills them, which is the useful place for them; the
//! alternative -- moving three `#[repr(C)]` structs in here and leaving
//! their builders outside -- would split each of them from its only
//! caller to satisfy the diagram. Noted rather than hidden: they are the
//! only upward references in this layer, and they carry no behaviour.

pub mod arena;
pub mod breeze;
pub mod capture;
pub mod camera;
pub mod critters;
pub mod curvature;
pub mod pebble_art;
pub mod font;
pub mod fog;
pub mod grade;
pub mod haze;
pub mod frustum;
pub mod sections;
pub mod gpu_timing;
pub mod item_model;
pub mod lamp_shadow;
/// The lean-to's model held to its colliders, its aim and its light.
#[cfg(test)]
mod lean_to_tests;
pub mod lighting;
pub mod lod;
pub mod map_paper;
pub mod meadow;
// A Rust mod's full-screen pass over the frame. See `rustmod`.
pub mod mod_pass;
pub mod mesh;
/// Every model held to the collider it is walked into as.
#[cfg(test)]
mod model_fit_tests;
pub mod mesher;
pub mod opt;
pub mod particles;
pub mod plant_model;
pub mod relief;
pub mod renderer;
pub mod shadow;
pub mod sway;
pub mod sky;
pub mod sun_fx;
// The moon's picture and the shader's arithmetic again, for the tests: the
// shader carries the picture packed (`MOON_ROWS` in sky.wgsl), so nothing
// outside a test has to read it. See the module.
#[cfg(test)]
pub mod moon_face;
pub mod stars;
pub mod texture;
pub mod tracks;
pub mod water;
pub mod year;

/// **wgpu's flags for a build, less `DEBUG`**: validation where the build
/// has it, and never the shader's source carried into the SPIR-V.
///
/// `InstanceFlags::DEBUG` -- on in every build with debug assertions, which
/// is every `cargo test` and every plain `cargo build` -- makes wgpu 0.19
/// hand naga the WGSL text to write into the module as debug information,
/// and naga 0.19 writes all of it into **one** `OpSource` instruction. An
/// instruction's length is sixteen bits of words, so a source past
/// 262,123 bytes wraps the count and the module is garbage. NVIDIA's
/// driver does not refuse it: on the GTX 1050 Ti it lost the device (or
/// took the process down outright) compiling *any* pipeline over the
/// terrain shader, the cracks' included.
///
/// `shader.wgsl` crossed that line on 2026-10-25 by a few kilobytes of
/// comment, adding the water lid -- and since the size was the whole of it,
/// it looked like a driver cliff in the arithmetic: twenty small unused
/// functions crashed it, a comment taken out cured it. A release build was
/// never affected (no `DEBUG`), so the game shipped fine and only the tools
/// and the tests fell over; this keeps the two the same.
///
/// Rejected: keeping the shader under 256 KiB. It is the one file this
/// project explains itself in most, and a ceiling on its comments would be
/// a ceiling on the explanations.
pub fn instance_flags() -> wgpu::InstanceFlags {
    wgpu::InstanceFlags::from_build_config().difference(wgpu::InstanceFlags::DEBUG)
}

/// One graphics device, shared by every test that needs one.
///
/// ## Why one, and why it is not a tidy-up
///
/// Because the suite was crashing. Each GPU test used to build its own
/// `Instance`, adapter and `Device` -- two copies of the same twenty
/// lines, in `arena` and in `renderer` -- and cargo runs tests on
/// several threads at once. Creating and dropping graphics devices
/// concurrently is the thing drivers are worst at: the run died with
/// `STATUS_ACCESS_VIOLATION` about one time in three, somewhere inside
/// the driver and never in the same test twice.
///
/// A suite that fails a third of the time is worse than a suite that
/// fails: "the tests are green" stops being a fact and becomes a thing
/// you re-run until it is true, and a real failure hides in the noise.
/// This project's standard is that the tests pass, so the flake had to
/// go.
///
/// One device, made once, handed out by reference. It is never dropped
/// -- the process ends holding it, which is the one time letting a
/// resource leak is right: there is no thread left to race with.
///
/// `None` on a machine with no GPU at all, which is a CI runner. The
/// tests that need one say so and pass, because a suite that cannot be
/// run where it is most wanted is a suite nobody runs.
///
/// Made with [`instance_flags`], as the game's is, for the reason given
/// there.
#[cfg(test)]
pub fn test_gpu() -> Option<&'static (wgpu::Device, wgpu::Queue)> {
    static DEVICE: std::sync::OnceLock<Option<(wgpu::Device, wgpu::Queue)>> =
        std::sync::OnceLock::new();
    DEVICE
        .get_or_init(|| {
            let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
                backends: wgpu::Backends::all(),
                flags: instance_flags(),
                ..Default::default()
            });
            let adapter =
                pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                    power_preference: wgpu::PowerPreference::HighPerformance,
                    compatible_surface: None,
                    force_fallback_adapter: false,
                }))?;
            // **A software rasteriser is not a GPU.** A Windows runner has
            // no graphics card but does have WARP, and wgpu hands it out as
            // an adapter like any other: every GPU test then ran on the
            // processor, and the client's test binary died on the runner
            // with a bare exit code and no test named -- while passing on
            // any machine with a real card. `None` is what this function
            // promises a machine without one.
            if adapter.get_info().device_type == wgpu::DeviceType::Cpu {
                return None;
            }
            // **The limits the game asks for, not wgpu's defaults.**
            // A test device made with the defaults is capped at 256
            // texture array layers while the real one is not (see
            // `renderer::terrain_limits`), and the difference is not
            // academic: the atlas is larger than that, so every GPU test
            // would fail to load the textures the game loads fine.
            pollster::block_on(adapter.request_device(
                &wgpu::DeviceDescriptor {
                    label: Some("the test device"),
                    // The one optional feature a tool asks for: counting
                    // fragments (`draw_scene`'s overdraw line). Taken only
                    // where offered, so nothing else can come to depend on it.
                    required_features: adapter.features() & wgpu::Features::PIPELINE_STATISTICS_QUERY,
                    required_limits: crate::engine::renderer::terrain_limits(&adapter),
                },
                None,
            ))
            .ok()
        })
        .as_ref()
}

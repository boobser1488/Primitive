//! **The device**: the flags an instance is made with, the limits and the
//! optional features a device is asked for (the indirect pair, and the
//! adapter's own sample counts -- both moved out of the game's
//! `renderer.rs` at step 8b-2a), and -- for tests -- the one device a whole
//! test binary shares.
//!
//! A game makes its own device for its window, and its tests make theirs
//! here; both have to ask for exactly the same, or a test passes on a
//! device the game never gets (or fails on one it never asks for). So the
//! asking is written once.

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
///
/// **One per test binary, still.** The static lives in this crate, and a
/// crate is linked into a binary once: a game's test binary and this
/// crate's own each make one device, and nothing in either can make a
/// second. A game reaches it through the `test-support` feature in its
/// `[dev-dependencies]`, so a game's shipped build has no code for it.
///
/// **Here, and not in a `bad_engine_test` crate** (plan, section 3) yet:
/// that crate is drawn over the renderer, the server and the network --
/// the frame-driven clock, the shot writer, a real server and client
/// played together -- and two of those three are not in the engine yet.
/// A crate for one function would be a crate somebody has to keep in
/// step for nothing; when the harness moves, this moves into it behind
/// a re-export, and the one-device rule moves with the static.
#[cfg(any(test, feature = "test-support"))]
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
            eprintln!("GPU test adapter: {:?}", adapter.get_info());
            if adapter.get_info().device_type == wgpu::DeviceType::Cpu {
                return None;
            }
            // **The limits the game asks for, not wgpu's defaults.**
            // A test device made with the defaults is capped at 256
            // texture array layers while the real one is not (see
            // `terrain_limits` below), and the difference is not
            // academic: the atlas is larger than that, so every GPU test
            // would fail to load the textures the game loads fine.
            pollster::block_on(adapter.request_device(
                &wgpu::DeviceDescriptor {
                    label: Some("the test device"),
                    // The optional features tools ask for: counting
                    // fragments (`draw_scene`'s overdraw line) and timing a
                    // pass on the card's own clock (`draw_scene`'s pass
                    // times, which price the sky's clouds). Taken only where
                    // offered, so nothing else can come to depend on them.
                    required_features: adapter.features()
                        & (wgpu::Features::PIPELINE_STATISTICS_QUERY | wgpu::Features::TIMESTAMP_QUERY),
                    required_limits: terrain_limits(&adapter),
                },
                None,
            ))
            .ok()
        })
        .as_ref()
}

/// The limits to make the device with: wgpu's defaults, except that the
/// terrain arena may be as large as the card actually allows.
///
/// **`Limits::default()` caps a buffer at 256 MB on every machine**, and
/// that is a portability floor rather than a property of the hardware --
/// the number is chosen so code written against it runs on a phone. The
/// terrain arena doubles as a world is walked through, and at render
/// distance 24 the doubling from 167 MB asked for 320 and the game died
/// on the spot with `Buffer size 335544320 is greater than the maximum
/// buffer size (268435456)`. The GTX 1050 Ti it died on offers
/// gigabytes.
///
/// Asked of the adapter and never written down, and `max`ed with the
/// default so this can only ever raise the ceiling: a device whose
/// adapter reports *less* than the default keeps the default, which is
/// what every other limit here does. `arena` reads the number
/// back off the finished device and stops one short of it, so the
/// ceiling that remains is a refused chunk rather than a panic.
pub fn terrain_limits(adapter: &wgpu::Adapter) -> wgpu::Limits {
    let default = wgpu::Limits::default();
    wgpu::Limits {
        max_buffer_size: buffer_ceiling(adapter.limits().max_buffer_size, default.max_buffer_size),
        // **The same mistake as the buffer, made twice.**
        //
        // `Limits::default()` caps a texture array at 256 layers, and
        // this repository recorded that number for two years as a card
        // refusing to make a larger one -- "a GTX 1050 Ti refuses more,
        // before the first frame". It does not. Asked directly, that
        // card reports 2048 (Vulkan, measured on the machine this was
        // written on); the 256 is the same portability floor as the
        // 256 MB above, chosen so code written against it runs on a
        // phone.
        //
        // Believing it cost the atlas dearly: 1.5 filled the array to
        // exactly 256 layers and the next picture could not be added at
        // all, which is a strange place for a game to stop. Raised here
        // and `max`ed the same way, so a device reporting less than the
        // default keeps the default and this can only ever lift.
        //
        // It is not a promise of room. Vulkan guarantees 2048 and every
        // Android device with a Vulkan driver has it, but GLES only
        // guarantees 256 -- so `TextureManager::load` asks the finished
        // *device* what it got rather than trusting this, and lays the
        // atlas across as many arrays of that depth as it takes
        // (`texture::AtlasSplit`).
        max_texture_array_layers: adapter
            .limits()
            .max_texture_array_layers
            .max(default.max_texture_array_layers),
        ..default
    }
}

/// The larger of what the card offers and what wgpu guarantees.
///
/// Its own function because the direction is the whole point and a
/// `min` here would be the same crash with more steps: asking for less
/// than the default would *lower* every other machine's ceiling, and
/// asking for more than the adapter has fails device creation outright.
pub fn buffer_ceiling(adapter_max: u64, default_max: u64) -> u64 {
    adapter_max.max(default_max)
}

/// **One call for a thousand chunks, if the machine allows it.**
///
/// The terrain is already in one arena with one bind, so the only thing
/// left costing per chunk is the call itself -- and at a render distance
/// of twenty-four that is thirteen hundred of them per frame. Handing
/// the driver a buffer of sub-draws instead is one call per pass and the
/// same triangles.
///
/// **On this desktop it bought nothing, and that is written down rather
/// than deleted.** Benchmarked on a GTX 1050 Ti at that distance, the
/// solid pass going from six hundred and twelve calls to one moved the
/// GPU from 1.97 ms to 1.98 and the pass itself from 1.33 ms to 1.32 --
/// noise. The call overhead a driver charges on a desktop is simply not
/// where this frame goes; the fragments are. It is kept because the
/// same six hundred calls on a phone are charged by a different driver
/// at a different price, and because it costs one upload of a list that
/// was already being walked.
///
/// Both features or neither. `MULTI_DRAW_INDIRECT` without
/// `INDIRECT_FIRST_INSTANCE` cannot set the instance a sub-draw starts
/// at, and this renderer needs exactly that; asking for the pair and
/// falling back to the loop when they are missing is simpler than a
/// half-way path nobody can test.
pub fn multi_draw_features(adapter: &wgpu::Adapter) -> wgpu::Features {
    let wanted = wgpu::Features::MULTI_DRAW_INDIRECT | wgpu::Features::INDIRECT_FIRST_INSTANCE;
    if adapter.features().contains(wanted) {
        wanted
    } else {
        wgpu::Features::empty()
    }
}

/// The feature that makes the adapter's *reported* sample counts the
/// ones a texture may actually be created at.
///
/// Without it wgpu holds the device to the WebGPU guarantee -- one and
/// four samples, nothing else -- whatever `get_texture_format_features`
/// says the card can do. `msaa = 2` on a GTX 1050 Ti was exactly that:
/// the flags promised 2 and 8, the sample count was chosen from the
/// flags, and the depth texture failed validation before the first
/// frame ("Sample count 2 is not supported by format Depth32Float on
/// this device"), taking the game down with the settings file already
/// saying 2. Asked for where it exists; where it does not,
/// `choose_sample_count` is told so and stays within the guarantee.
pub fn format_feature_features(adapter: &wgpu::Adapter) -> wgpu::Features {
    let wanted = wgpu::Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES;
    if adapter.features().contains(wanted) {
        wanted
    } else {
        wgpu::Features::empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **The buffer ceiling only ever goes up.** A card that offers
    /// gigabytes gets them, so the terrain arena can double past the
    /// 256 MB portability floor that killed a session at render
    /// distance 24; a card that offers less than the floor keeps the
    /// floor, because asking for less would make every other limit in
    /// the frame smaller than the code assumes.
    #[test]
    fn the_buffer_ceiling_is_raised_to_the_card_and_never_lowered() {
        const DEFAULT: u64 = 256 << 20;
        assert_eq!(buffer_ceiling(4 << 30, DEFAULT), 4 << 30);
        assert_eq!(buffer_ceiling(128 << 20, DEFAULT), DEFAULT);
        assert_eq!(buffer_ceiling(DEFAULT, DEFAULT), DEFAULT);
    }
}

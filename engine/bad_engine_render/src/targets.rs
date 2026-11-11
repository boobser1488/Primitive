//! **The images a frame is drawn into**, and the choices about them that
//! depend on nothing but the device and the window: the presentation mode,
//! the swapchain's configuration, the share of the window actually drawn,
//! the sample count and the multisampled target, the depth buffer's
//! readable view, and the two smaller textures -- the scene's, when the
//! frame is drawn below the window's size, and the sky's, when the sky is
//! drawn below the frame's.
//!
//! Cut out of the game's `renderer.rs` at plan step 8b-2a without a
//! character of the arithmetic changed. What a frame is drawn *with* --
//! the pipelines, the passes, the order -- is still there; what stayed
//! beside these functions in the game and why:
//!
//! * **The resolution a setting asks for** (`scale_for`): the automatic
//!   choice is a table of the game's settings (`auto_resolution_scale`).
//!   [`render_size`] takes the share the game settled on.
//! * **The depth buffer itself** (`create_depth_view`): its format is a
//!   frame-cost switch of the game's (16-bit or 32-bit float, with a
//!   stencil for the block outline) and its usage depends on the water's
//!   reflection step. [`DepthViews`] and [`depth_read_view`] are what any
//!   depth buffer with a stencil needs.
//! * **The sample count the menu shows** (`samples_in_force`): a row of
//!   the game's settings screen.
//!
//! Two decisions here are the kind a later hand "simplifies": the
//! swapchain is always the window's size ([`surface_config`] has the
//! measurement), and an image that took one sample count's resolves is
//! never handed to another's ([`ResolvedUnder`] has the phone it tore).

use bad_engine_platform::Size;

/// The upscale of the small sky ([`create_sky_target`]): each small pixel
/// a flat square with one screen pixel of blend at its edge. See the file.
pub const SKY_BLIT_WGSL: &str = include_str!("sky_blit.wgsl");

/// Which presentation mode to ask the surface for.
///
/// `AutoNoVsync` takes whatever the backend offers first, which need not
/// be the mode "vsync off" actually means: Mailbox still queues finished
/// frames and hands them on in order, where Immediate sends each one
/// straight out. Asking for Immediate by name says what is wanted rather
/// than hoping the automatic choice agrees.
///
/// **Measured neutral.** This was tried against the half of a frame that
/// goes into submit-and-present, on the theory that the queueing was
/// what cost it; present came out at 0.256-0.285 ms either way, against
/// 0.258-0.284 before. The fixed cost is the submission itself, not the
/// policy for handing frames to the compositor. Kept because it is the
/// more honest request, not because it made anything faster.
///
/// Falls back through Mailbox to whatever the surface will take.
pub fn choose_present_mode(vsync: bool, available: &[wgpu::PresentMode]) -> wgpu::PresentMode {
    let supports = |mode| available.contains(&mode);
    if vsync {
        return wgpu::PresentMode::AutoVsync;
    }
    for mode in [wgpu::PresentMode::Immediate, wgpu::PresentMode::Mailbox] {
        if supports(mode) {
            return mode;
        }
    }
    wgpu::PresentMode::AutoNoVsync
}

/// The small texture the sky is drawn into, and the bind group that
/// reads it back. `None` at full scale, where the sky goes straight
/// into the frame as it always did.
///
/// See `sky_blit.wgsl` for why this exists at all.
pub fn create_sky_target(
    device: &wgpu::Device,
    config: &wgpu::SurfaceConfiguration,
    layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
    scale: u32,
) -> Option<(wgpu::TextureView, wgpu::BindGroup)> {
    if scale <= 1 {
        return None;
    }
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("sky target"),
        size: wgpu::Extent3d {
            // At least one pixel each way: a window dragged to nothing
            // must not ask for a zero-sized texture.
            width: (config.width / scale).max(1),
            height: (config.height / scale).max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: config.format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("sky blit bind group"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    });
    Some((view, bind_group))
}

/// Whether a frame of `frame` pixels shown in a window of `window`
/// needs a texture of its own to be drawn into.
///
/// Only when it is actually smaller. **The equal case is the one that
/// matters**: it is every desktop, and answering it `true` would add a
/// full-screen read and write to a frame that had nothing to gain from
/// one, in the name of a setting the player left alone.
pub fn scene_target_needed(frame: Size, window: Size) -> bool {
    let window = window.non_zero();
    frame.width < window.width || frame.height < window.height
}

/// The texture the frame is drawn into when it is smaller than the
/// window, and the bind group the blit reads it through.
///
/// `None` when the frame is the window, which is every desktop at the
/// default: then the passes draw into the swapchain directly and there
/// is no copy at all.
///
/// `COPY_SRC` as well as the two it obviously needs, because
/// a game's screenshot switch reads the frame back -- and on a phone, where this
/// is the path that runs, a screenshot is the only way to see anything
/// at all.
pub fn create_scene_target(
    device: &wgpu::Device,
    config: &wgpu::SurfaceConfiguration,
    window: Size,
    layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
) -> Option<(wgpu::TextureView, wgpu::BindGroup)> {
    let frame = Size::new(config.width, config.height);
    if !scene_target_needed(frame, window) {
        return None;
    }
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("scene target"),
        size: wgpu::Extent3d {
            width: config.width.max(1),
            height: config.height.max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        // One. When the main pass multisamples it resolves *into* this
        // texture, exactly as it resolves into the swapchain at full
        // size -- see the `resolve_target` in `render`.
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: config.format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT
            | wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("scene blit bind group"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    });
    Some((view, bind_group))
}

/// What sample counts this machine will really render at.
///
/// **The adapter's answers, kept rather than the answer.** The sample
/// count used to be decided once, in `GraphicsState::new`, with the
/// adapter still in hand; now the settings row can ask for another one
/// at any point in the session and the adapter is long gone. Three
/// small copied values are what stands in for it -- see
/// `choose_sample_count`, which is still where the decision is made.
#[derive(Clone, Copy)]
pub struct SampleSupport {
    pub colour: wgpu::TextureFormatFeatureFlags,
    pub depth: wgpu::TextureFormatFeatureFlags,
    pub adapter_specific: bool,
}

impl SampleSupport {
    pub fn count_for(&self, requested: u32) -> u32 {
        choose_sample_count(requested, self.colour, self.depth, self.adapter_specific)
    }
}

/// The sample count the main pass will actually use.
///
/// `requested` is the setting; the two flag sets are what the adapter
/// reports for the swapchain format and for the depth format. The answer
/// is the largest power of two not above the request that *both*
/// formats can be rendered at and that the colour format can be
/// resolved from -- one attachment at a count the other lacks is a
/// pass that fails validation, and a colour target with no resolve is
/// a frame nobody can present.
///
/// Falls *down*, never up, and never below one: one sample is plain
/// rendering and needs no flag, so a machine with no multisampling at
/// all still gets a frame. A count above eight is treated as eight --
/// no desktop driver this has been tried on offers sixteen for a depth
/// format, and the setting's own clamp already stops there.
///
/// `adapter_specific` says whether the device was created with
/// `TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES` (see
/// `format_feature_features`). Without it the flags are a promise the
/// device will not keep: only one and four are creatable, and 2 or 8
/// chosen from the flags is a validation panic at the depth texture.
pub fn choose_sample_count(
    requested: u32,
    colour: wgpu::TextureFormatFeatureFlags,
    depth: wgpu::TextureFormatFeatureFlags,
    adapter_specific: bool,
) -> u32 {
    let resolvable = colour.contains(wgpu::TextureFormatFeatureFlags::MULTISAMPLE_RESOLVE);
    [8, 4, 2]
        .into_iter()
        .find(|&count| {
            count <= requested
                && resolvable
                && (adapter_specific || count == 4)
                && colour.sample_count_supported(count)
                && depth.sample_count_supported(count)
        })
        .unwrap_or(1)
}

/// The sample count each image the main pass *resolves into* was made
/// under: the scene target, and -- when there is no scene target and the
/// pass resolves straight into the window -- the swapchain's images.
///
/// **An image that has taken one multisampled count's resolves is not
/// handed to another's.** On an Adreno 710 (Vulkan, the owner's phone)
/// that is the whole of the anti-aliasing bug: stepping the row 2x to 4x,
/// or 4x to 2x, tore every frame after it into striped tiles -- the
/// interface with it, since it is drawn in the same pass -- and 4x to 2x
/// put the wrong colours in them as well. Starting at either count was
/// clean, 1x to either was clean, and so was everything the frame's own
/// state could be suspected of: waiting for the GPU to go idle before the
/// old targets were let go, never letting go of them at all (so no
/// memory could be reused), storing the sample buffer instead of
/// discarding it. Each of those was put on the device behind a switch and
/// each tore the same. Making the *resolve target* again was the one
/// thing that cleared it, at 70% (the scene target) and at 100% (the
/// swapchain), so the driver keeps something about an image from the
/// first count that resolved into it and the image cannot be trusted
/// with a second. Nothing in the API says that, which is why it is
/// written down here.
///
/// Rejected: always resolving into a texture of our own and blitting it
/// to the window, which would have made the scene target the only
/// resolve target there is and needed no second half -- but it is a
/// whole-screen copy on every frame of every machine at full size, to
/// spare a swapchain rebuild on the frame somebody presses a row.
/// Rejected too: refusing to step between two multisampled counts on
/// this GPU, which is the bug declared a setting.
///
/// The heat haze's texture is the third image the pass can resolve into
/// and needs no entry: it is already rebuilt whenever its count differs
/// (`HeatHaze::samples`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResolvedUnder {
    pub scene: u32,
    pub swapchain: u32,
}

impl ResolvedUnder {
    /// Whether the scene target has to be made again before the pass
    /// draws at `count`. Any change, 1x included: the scene target is
    /// the pass's colour attachment at one sample and its resolve target
    /// at more, and one fresh texture on a row press costs nothing worth
    /// telling the two apart for.
    pub fn scene_is_stale(self, count: u32) -> bool {
        self.scene != count
    }

    /// Whether the swapchain has to be configured again before the pass
    /// draws at `count`. Only where it is a resolve target at all --
    /// with a scene target the swapchain only ever takes the blit, and a
    /// reconfigure is a blink of the window for nothing.
    pub fn swapchain_is_stale(self, count: u32, has_scene_target: bool) -> bool {
        !has_scene_target && self.swapchain != count
    }
}

/// The multisampled colour target, or `None` at one sample, where the
/// pass draws straight into the swapchain and needs no second texture.
///
/// The swapchain's own format, so the resolve is a plain average and
/// not a conversion; sized off the config like the depth buffer, and
/// rebuilt wherever it is.
pub fn create_msaa_view(
    device: &wgpu::Device,
    config: &wgpu::SurfaceConfiguration,
    sample_count: u32,
) -> Option<wgpu::TextureView> {
    if sample_count <= 1 {
        return None;
    }
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("msaa colour target"),
        size: wgpu::Extent3d {
            width: config.width.max(1),
            height: config.height.max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count,
        dimension: wgpu::TextureDimension::D2,
        format: config.format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    Some(texture.create_view(&wgpu::TextureViewDescriptor::default()))
}

/// The frame's configuration as the *swapchain* wants it: everything
/// the frame is drawn with, at the size of the window.
///
/// **The swapchain is always the window, whatever the game draws at**,
/// and that was not the first attempt. Configuring the swapchain itself
/// smaller and letting the display stretch it is the trick that costs
/// nothing when it works -- no extra pass, no extra texture, the
/// compositor was going to scale something anyway. It was measured, in
/// a 1600x900 window on a GTX 1050 Ti, against the same scene drawn at
/// a real 1120x630 window:
///
/// ```text
///                              gpu     solid  cutout  sky     fps
/// 1120x630 window              0.407   0.159  0.169   0.037  1187
/// 1120x630 swapchain in a
///   1600x900 window            1.939   0.704  0.884   0.204   102
/// ```
///
/// Three times *worse* than drawing every pixel, and the giveaway is
/// that every pass inflated by the same factor, sky and interface
/// included: the mismatched swapchain takes a present path that stalls
/// about seven milliseconds a frame, the card idles, it clocks down,
/// and everything it does afterwards is slow. Whether a phone's
/// compositor would do better is exactly the kind of thing that cannot
/// be checked without a phone on the desk, so it is not what ships.
pub fn surface_config(
    config: &wgpu::SurfaceConfiguration,
    window: Size,
) -> wgpu::SurfaceConfiguration {
    let window = window.non_zero();
    wgpu::SurfaceConfiguration {
        width: window.width,
        height: window.height,
        ..config.clone()
    }
}

/// How big the frame is actually drawn, for a window of `window` and a
/// resolution scale of `scale`.
///
/// **Each axis rounded to the nearest whole pixel, and nothing else.**
/// The first version of this rounded both axes down to an even number,
/// on the theory that even extents divide nicely and scale cleanly; the
/// game's test over its own resolution rows
/// (`a_scaled_frame_keeps_the_shape_of_the_window_to_within_a_pixel_in_a_thousand`)
/// measured what that theory cost and it was the wrong
/// trade. 1220x2712 at 0.75 came out 914x2034 -- an aspect of 0.44936
/// against the window's 0.44985, out by more than a pixel in a thousand
/// -- and the divisibility it was buying was imaginary, because the sky
/// is drawn at a *third* of the frame (`sky_scale`) and an even number
/// is not divisible by three either.
///
/// Rounding to nearest leaves the aspect out by at most half a pixel
/// on one axis. The camera and the interface are laid out against the
/// *window's* aspect (`GraphicsState::aspect`), so what is left of that
/// shift stretches the finished frame by a fraction of a pixel on its
/// way to the glass, and what it does not do is move a button away from
/// the thumb aiming at where it is drawn.
pub fn render_size(window: Size, scale: f32) -> Size {
    let window = window.non_zero();
    // A scale that is not a number at all cannot reach here through the
    // settings (see `ClientSettings::clamp`), and this is the line that
    // would configure a swapchain with the result if one ever did.
    if !scale.is_finite() || scale >= 1.0 {
        return window;
    }
    let scale = scale.max(0.1);
    let side = |value: u32| ((value as f32 * scale).round() as u32).max(1);
    Size::new(side(window.width), side(window.height))
}

/// The main pass's depth buffer, as the pass and as the water's copy see it.
pub struct DepthViews {
    /// Depth and stencil, for the attachment.
    pub attachment: wgpu::TextureView,
    /// Depth alone, for a shader to read (`reflection::Targets`).
    pub read: wgpu::TextureView,
}

/// A view of a depth buffer a shader can read: its depth aspect alone. A
/// `texture_depth_2d` cannot be bound to a view of depth and stencil both,
/// and the frame's buffer has a stencil since the outline (`opt::depth_format`).
pub fn depth_read_view(texture: &wgpu::Texture) -> wgpu::TextureView {
    texture.create_view(&wgpu::TextureViewDescriptor { aspect: wgpu::TextureAspect::DepthOnly, ..Default::default() })
}

#[cfg(test)]
#[path = "targets_tests.rs"]
mod tests;

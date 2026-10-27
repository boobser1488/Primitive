//! **A Rust mod's pass over the frame**: a full-screen triangle in the
//! mod's own WGSL, reading the finished picture and writing it back.
//!
//! What a mod writes is one function,
//!
//! ```wgsl
//! fn mod_pass(colour: vec4<f32>, uv: vec2<f32>) -> vec4<f32>
//! ```
//!
//! and [`PRELUDE`] is wrapped round it: the vertex stage, the frame as a
//! texture, a small uniform (`mod_frame.size`, `mod_frame.time`), and **the
//! block atlas at group 1 under the names every other shader in the game
//! uses** (`block_textures`, `block_sampler`). The whole text then goes
//! through `AtlasSplit::specialise`, exactly as the terrain's does -- so a
//! mod that samples the atlas works on a phone whose GLES offers 256 layers
//! an array, where an unspecialised shader would draw the wrong picture for
//! every block past the first array (see `atlas::AtlasSplit`).
//!
//! ## Where it runs, and what was rejected
//!
//! **After everything, on the swapchain**: the frame is copied out, and the
//! pass draws it back through the mod's function. Interface and hand
//! included -- a sepia mod tints the hotbar too.
//!
//! Rejected for now: **inside the world, before the interface**, where the
//! haze and the sun's rays are. That is three different targets depending
//! on the frame (`world_view` in `GraphicsState::render`: the haze texture,
//! the rays texture, or the window, each with or without MSAA), and a pass
//! threaded through all of them is a change to the busiest function in the
//! renderer for a first version. Written down in `docs/modding/rust-mods.md` as the
//! next step; the copy here is two lines and touches nothing else.
//!
//! **A frame with no mod passes takes none of this**: `apply` is not called
//! (`GraphicsState::render` tests `is_empty` first), no texture is made and
//! nothing is copied.

use crate::atlas::AtlasBinding;

/// A full-screen pass a mod draws over the finished frame: who asked for
/// it, what it is called in a report, and the WGSL of its one function.
///
/// Three strings and nothing of the mod loader's, so that what a pass *is*
/// can be the engine's while how a mod hands one over -- its registrar,
/// its stamp, its ABI -- stays the game's.
#[derive(Clone, Debug)]
pub struct ModPass {
    pub owner: String,
    pub name: String,
    /// WGSL defining `fn mod_pass(colour: vec4<f32>, uv: vec2<f32>) -> vec4<f32>`.
    pub wgsl: String,
}

/// What every mod pass is wrapped in. `{atlas}` is where the atlas
/// declarations go; the mod's own text follows the prelude.
pub const PRELUDE: &str = r#"
struct ModFrame {
    size: vec2<f32>,
    time: f32,
    unused: f32,
};

@group(0) @binding(0) var mod_frame_texture: texture_2d<f32>;
@group(0) @binding(1) var mod_frame_sampler: sampler;
@group(0) @binding(2) var<uniform> mod_frame: ModFrame;

@group(1) @binding(0) var block_textures: texture_2d_array<f32>;
@group(1) @binding(1) var block_sampler: sampler;

struct ModOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn mod_vs(@builtin(vertex_index) index: u32) -> ModOut {
    let x = f32((index << 1u) & 2u);
    let y = f32(index & 2u);
    var out: ModOut;
    out.position = vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
    out.uv = vec2<f32>(x, y);
    return out;
}

@fragment
fn mod_fs(in: ModOut) -> @location(0) vec4<f32> {
    let colour = textureSampleLevel(mod_frame_texture, mod_frame_sampler, in.uv, 0.0);
    return mod_pass(colour, in.uv);
}

// ---- the mod's own ----
"#;

/// The whole WGSL of one pass, before `specialise`.
pub fn source(pass: &ModPass) -> String {
    format!("{PRELUDE}{}\n", pass.wgsl)
}

struct Built {
    name: String,
    pipeline: wgpu::RenderPipeline,
}

/// Every mod pass of one renderer, compiled.
pub struct ModPasses {
    built: Vec<Built>,
    frame_layout: wgpu::BindGroupLayout,
    atlas: wgpu::BindGroup,
    sampler: wgpu::Sampler,
    uniform: wgpu::Buffer,
    format: wgpu::TextureFormat,
    /// The frame copied out, at the size it was last; made on the first
    /// frame that needs it.
    copy: Option<(wgpu::Texture, wgpu::BindGroup, (u32, u32))>,
    began: std::time::Instant,
}

impl ModPasses {
    /// Compiles every pass for targets of `format`. A pass whose WGSL does
    /// not compile is left out and named in the report -- **a mod's typo is
    /// a line in the log, not a renderer that will not start**.
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat, binding: &AtlasBinding<'_>, passes: &[ModPass]) -> (Self, Vec<String>) {
        let mut report = Vec::new();
        let frame_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("mod pass frame layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        // The atlas the way every pipeline over it takes it: its layout from
        // the split, its bind group from the split (`atlas::AtlasSplit`).
        let atlas_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("mod pass atlas layout"),
            entries: &binding.split.layout_entries(),
        });
        let atlas = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("mod pass atlas"),
            layout: &atlas_layout,
            entries: &binding.bind_entries(),
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("mod pass layout"),
            bind_group_layouts: &[&frame_layout, &atlas_layout],
            push_constant_ranges: &[],
        });
        let mut built = Vec::new();
        for pass in passes {
            let text = binding.split.specialise(source(pass).into());
            device.push_error_scope(wgpu::ErrorFilter::Validation);
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(&pass.name),
                source: wgpu::ShaderSource::Wgsl(text),
            });
            let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(&pass.name),
                layout: Some(&layout),
                vertex: wgpu::VertexState { module: &module, entry_point: "mod_vs", buffers: &[] },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: "mod_fs",
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: Some(wgpu::BlendState::REPLACE),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview: None,
            });
            match pollster::block_on(device.pop_error_scope()) {
                None => {
                    report.push(format!("'{}' draws its pass '{}' over the frame", pass.owner, pass.name));
                    built.push(Built { name: pass.name.clone(), pipeline });
                }
                Some(error) => report.push(format!("'{}': the pass '{}' does not compile -- left out: {error}", pass.owner, pass.name)),
            }
        }
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("mod pass frame sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("mod pass uniform"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let passes =
            ModPasses { built, frame_layout, atlas, sampler, uniform, format, copy: None, began: std::time::Instant::now() };
        (passes, report)
    }

    pub fn is_empty(&self) -> bool {
        self.built.is_empty()
    }

    /// Draws every pass over `target`, in order: copy the picture out,
    /// draw it back through the mod's function. `target` must have been
    /// made with `COPY_SRC` and `RENDER_ATTACHMENT` in this renderer's
    /// format (the swapchain is). Returns the draw calls it made.
    pub fn apply(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::Texture,
        target_view: &wgpu::TextureView,
    ) -> u32 {
        if self.built.is_empty() {
            return 0;
        }
        let size = (target.width(), target.height());
        if self.copy.as_ref().map(|c| c.2) != Some(size) {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("mod pass frame copy"),
                size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: self.format,
                usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("mod pass frame"),
                layout: &self.frame_layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                    wgpu::BindGroupEntry { binding: 2, resource: self.uniform.as_entire_binding() },
                ],
            });
            self.copy = Some((texture, bind_group, size));
        }
        let time = self.began.elapsed().as_secs_f32();
        let words: [f32; 4] = [size.0 as f32, size.1 as f32, time, 0.0];
        queue.write_buffer(&self.uniform, 0, bytemuck::cast_slice(&words));
        let Some((copy, bind_group, _)) = &self.copy else { return 0 };
        let mut calls = 0;
        for built in &self.built {
            encoder.copy_texture_to_texture(
                target.as_image_copy(),
                copy.as_image_copy(),
                wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
            );
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some(&built.name),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target_view,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&built.pipeline);
            pass.set_bind_group(0, bind_group, &[]);
            pass.set_bind_group(1, &self.atlas, &[]);
            pass.draw(0..3, 0..1);
            calls += 1;
        }
        calls
    }
}

/// **The passes over a picture** rather than over the window: what a
/// scenario's offscreen frame looks like with the mods' passes drawn over
/// it, through [`ModPasses::apply`] itself -- the same copy, the same
/// pipelines, the same specialised WGSL -- into an `Rgba8UnormSrgb` target
/// and back. `Err` names a pass that did not compile.
#[cfg(any(test, feature = "test-support"))]
pub fn over_image(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    atlas: &AtlasBinding<'_>,
    passes: &[ModPass],
    image: &image::RgbaImage,
) -> Result<image::RgbaImage, String> {
    let format = wgpu::TextureFormat::Rgba8UnormSrgb;
    let (mut built, report) = ModPasses::new(device, format, atlas, passes);
    if built.built.len() != passes.len() {
        return Err(report.join("; "));
    }
    let (width, height) = image.dimensions();
    let size = wgpu::Extent3d { width, height, depth_or_array_layers: 1 };
    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("mod pass test target"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        target.as_image_copy(),
        image.as_raw(),
        wgpu::ImageDataLayout { offset: 0, bytes_per_row: Some(width * 4), rows_per_image: Some(height) },
        size,
    );
    let view = target.create_view(&wgpu::TextureViewDescriptor::default());
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("mod pass test") });
    built.apply(device, queue, &mut encoder, &target, &view);
    let padded = (width * 4).div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT) * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("mod pass test readback"),
        size: u64::from(padded) * u64::from(height),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    encoder.copy_texture_to_buffer(
        target.as_image_copy(),
        wgpu::ImageCopyBuffer {
            buffer: &buffer,
            layout: wgpu::ImageDataLayout { offset: 0, bytes_per_row: Some(padded), rows_per_image: Some(height) },
        },
        size,
    );
    queue.submit(std::iter::once(encoder.finish()));
    let slice = buffer.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |result| {
        let _ = tx.send(result);
    });
    device.poll(wgpu::Maintain::Wait);
    rx.recv().map_err(|e| e.to_string())?.map_err(|e| e.to_string())?;
    let mapped = slice.get_mapped_range();
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    for row in 0..height as usize {
        let start = row * padded as usize;
        pixels.extend_from_slice(&mapped[start..start + (width * 4) as usize]);
    }
    drop(mapped);
    buffer.unmap();
    image::RgbaImage::from_raw(width, height, pixels).ok_or_else(|| "the picture came back the wrong size".to_string())
}

/// **Whether `text` is a shader wgpu would take**, by the validator wgpu
/// runs: what a test holds a pass to without a device, and what it names
/// when a pass does not compile.
#[cfg(any(test, feature = "test-support"))]
pub fn validates(text: &str) -> Result<(), String> {
    use naga::valid::{Capabilities, ValidationFlags, Validator};
    let module = naga::front::wgsl::parse_str(text).map_err(|e| e.emit_to_string(text))?;
    Validator::new(ValidationFlags::all(), Capabilities::all())
        .validate(&module)
        .map(|_| ())
        .map_err(|e| format!("{e:?}"))
}

#[cfg(test)]
#[path = "mod_pass_tests.rs"]
mod tests;

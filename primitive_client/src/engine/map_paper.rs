//! The map's texture array on the card: the paper, the ink sheet, and the
//! tiles `ui::map_sketch` draws.
//!
//! **Its own array and its own bind group (group 2 of the interface
//! pipeline), not layers of the atlas.** The atlas is built once from the
//! block pictures and split across several arrays on a phone
//! (`texture::AtlasSplit`); a tile is drawn while the game runs and
//! replaced when the ground under it changes, and it is 256 texels where
//! an atlas layer is sixteen. Putting tiles in the atlas would make every
//! block layer 256 texels square. One more array costs one texture unit
//! of the sixteen a GLES fragment stage is promised -- the interface uses
//! the atlas's eight at most, so nine.
//!
//! **Two samplers, both filtering.** The tiles are sampled clamped, so a
//! tile's edge never blends with the opposite edge of itself; the paper
//! repeats, because it is laid under the whole page at whatever offset
//! the land is dragged to. Linear rather than nearest: a tile is drawn at
//! the level whose texels are nearest the screen's pixels, never exactly
//! at them, and a pen line sampled nearest at 1.3 texels a pixel is a
//! line whose width jumps as the map moves.

use crate::ui::map_sketch::{self, LAYERS, TILE};

pub struct MapPaper {
    texture: wgpu::Texture,
    pub layout: wgpu::BindGroupLayout,
    pub bind_group: wgpu::BindGroup,
}

impl MapPaper {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("map paper and tiles"),
            size: wgpu::Extent3d { width: TILE as u32, height: TILE as u32, depth_or_array_layers: LAYERS },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor {
            label: Some("map paper view"),
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        let sampler = |label, mode| {
            device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some(label),
                address_mode_u: mode,
                address_mode_v: mode,
                address_mode_w: wgpu::AddressMode::ClampToEdge,
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::FilterMode::Nearest,
                ..Default::default()
            })
        };
        let clamped = sampler("map tile sampler", wgpu::AddressMode::ClampToEdge);
        let repeated = sampler("map paper sampler", wgpu::AddressMode::Repeat);
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("map paper layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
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
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("map paper bind group"),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&clamped) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&repeated) },
            ],
        });
        let paper = Self { texture, layout, bind_group };
        paper.upload(queue, map_sketch::PAPER_LAYER, &map_sketch::paper().into_raw());
        paper.upload(queue, map_sketch::INK_LAYER, &map_sketch::ink().into_raw());
        paper
    }

    /// One layer's pixels: `TILE` square, RGBA, sRGB, straight alpha.
    pub fn upload(&self, queue: &wgpu::Queue, layer: u32, pixels: &[u8]) {
        if layer >= LAYERS || pixels.len() != TILE * TILE * 4 {
            return;
        }
        queue.write_texture(
            wgpu::ImageCopyTexture {
                texture: &self.texture,
                mip_level: 0,
                origin: wgpu::Origin3d { x: 0, y: 0, z: layer },
                aspect: wgpu::TextureAspect::All,
            },
            pixels,
            wgpu::ImageDataLayout { offset: 0, bytes_per_row: Some(TILE as u32 * 4), rows_per_image: Some(TILE as u32) },
            wgpu::Extent3d { width: TILE as u32, height: TILE as u32, depth_or_array_layers: 1 },
        );
    }
}

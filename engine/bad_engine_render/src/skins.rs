//! **The pictures a figure can wear, as one texture array**: every skin and
//! every garment's picture a layer, with its mip chain, bound beside the
//! atlas in the figures' pass.
//!
//! Moved out of a game's `renderer.rs` (`player_skin`) at Bad Engine step
//! 8b-2d-i -- the second half of plan coupling **i**: the renderer used to
//! read the game's list of skin files itself (`player_model::SKIN_FILES`),
//! and now the game reads its pictures (its files, its resource pack, its
//! built-in copies, its missing-skin magenta) and hands them here. Which
//! layer is which is the game's too: a figure says in its vertices which
//! layer it wears, so the order handed in is the order drawn.
//!
//! ## Why this is not in the block atlas
//!
//! A figure needs a *face*: eyes on the front of the head, hair on the sides
//! and the back, a tunic on the chest and bare skin on the forearms. On the
//! terrain path that is one whole atlas picture per face, and it still could
//! not put an eye anywhere but in the middle of a face, because a terrain
//! vertex carries its texture coordinate in cells. One array with real UVs
//! costs no atlas layers and one binding, and the figures' pass has a shader
//! of its own. What it costs is a second texture path, which is why it is
//! one small function and not a system: fit the pictures, make their mips,
//! hand them over.
//!
//! ## Mips are made here, on the processor
//!
//! A skin seen from thirty metres is a dozen pixels tall, and without a mip
//! chain that is a field of sparkling noise -- the same shimmer the terrain's
//! texel snapping and the anisotropic sampler exist to remove. Built with a
//! box filter on the CPU because there are a dozen of them at 64x32 and doing
//! it on the GPU would mean a blit pipeline and a pass, for pictures loaded
//! once.
//!
//! The cost is that a deep mip blends across the boundaries between the
//! rectangles of the net -- the arm's front bleeds into its side. That only
//! happens at the levels where the whole figure is a few pixels across,
//! where the alternative is the sparkle, and it is the same trade every
//! atlas makes.

use crate::atlas::AtlasSplit;

/// The pictures as one array texture and the bind group the figures' pass
/// reads them through, in the atlas's layout.
///
/// **One size for the array**: the first picture's, and any other drawn to
/// another size (a resource pack's) is fitted to it rather than refused.
/// Panics on an empty list: a pass with no picture to wear has no texture
/// to bind, and a caller with no skins has nothing to draw a figure in.
pub fn bind_group(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    pictures: Vec<image::RgbaImage>,
    sampler: &wgpu::Sampler,
    layout: &wgpu::BindGroupLayout,
    atlas: AtlasSplit,
) -> wgpu::BindGroup {
    assert!(!pictures.is_empty(), "no pictures for the figures to wear");
    let (width, height) = (pictures[0].width().max(1), pictures[0].height().max(1));
    let pictures: Vec<image::RgbaImage> = pictures
        .into_iter()
        .map(|picture| {
            if picture.dimensions() == (width, height) {
                picture
            } else {
                image::imageops::resize(&picture, width, height, image::imageops::FilterType::Nearest)
            }
        })
        .collect();
    let mip_level_count = 32 - width.max(height).leading_zeros();
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("player skins"),
        size: wgpu::Extent3d { width, height, depth_or_array_layers: pictures.len() as u32 },
        mip_level_count,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });

    for (layer, picture) in pictures.into_iter().enumerate() {
        let mut level = picture;
        for mip in 0..mip_level_count {
            queue.write_texture(
                wgpu::ImageCopyTexture {
                    texture: &texture,
                    mip_level: mip,
                    origin: wgpu::Origin3d { x: 0, y: 0, z: layer as u32 },
                    aspect: wgpu::TextureAspect::All,
                },
                &level,
                wgpu::ImageDataLayout {
                    offset: 0,
                    bytes_per_row: Some(level.width() * 4),
                    rows_per_image: Some(level.height()),
                },
                wgpu::Extent3d { width: level.width(), height: level.height(), depth_or_array_layers: 1 },
            );
            if mip + 1 < mip_level_count {
                level = image::imageops::resize(
                    &level,
                    (level.width() / 2).max(1),
                    (level.height() / 2).max(1),
                    image::imageops::FilterType::Triangle,
                );
            }
        }
    }

    let view = texture.create_view(&wgpu::TextureViewDescriptor {
        label: Some("player skin view"),
        // Arrayed, so this can share the terrain pass's bind group layout --
        // and so a second skin is a layer rather than a second binding.
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    });

    // The skins in every one of the atlas's slots when the atlas is split:
    // the layout is shared, so the group has to fill it, and a skin is read
    // at a layer under the first array's size, which is always the first.
    let views = vec![&view; atlas.arrays as usize];
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("player skin bind group"),
        layout,
        entries: &atlas.bind_entries(&views, sampler),
    })
}

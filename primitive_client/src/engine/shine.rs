//! **Блеск блоков** -- the row БЛЕСК БЛОКОВ: ice and worked metal catch the
//! world in them, a little, and more the flatter the eye looks along them.
//! The idea is the Miniature shader's per-block reflectivity (MIT, see
//! NOTICE); the technique was taken and nothing of its text.
//!
//! **The water's screen, read a second time.** At the Screen step and up the
//! main pass is already broken before the water, and the world drawn so far
//! is already copied with every pixel's distance from the eye
//! (`engine::reflection`, `reflection.wgsl`). A shiny face marches that same
//! picture with the water's own ray (`water_screen` in shader.wgsl) and falls
//! back to the sky the water falls back to (`water_sky`, `water_frame_sky`).
//! So the shine costs no picture and no pass of its own: one more draw in the
//! second half of the pass, before the water, over what the first half drew.
//!
//! **How a shiny face is found: drawn again, over its own depth.** After the
//! copy the solid and cut-out ranges of every chunk that holds a shiny
//! picture (`MeshBuffers::shines`; ice is drawn with the leaves, its opacity
//! of two) are drawn once more through `fs_shine`, with the
//! depth test `LessEqual` and nothing written -- the same vertices through
//! the same `vs_main`, whose position is `@invariant`, so it lands on its own
//! depth to the bit, as the cut-out's prepass does. A face whose picture is
//! not in [`PICTURES`] is thrown away in its first instructions; one that
//! is blends the world it mirrors over itself, by Fresnel.
//!
//! Rejected:
//!
//! * **The shine inside `fs_solid`.** The solid pass is drawn before the
//!   copy, so there is no picture to march yet -- the ray would need the
//!   frame it is part of. And every fragment of the world would carry the
//!   branch, which a player with the row off would pay for.
//! * **A deferred step over the whole frame** (one triangle after the copy,
//!   reading a normal and a material per pixel). The main pass writes one
//!   colour and no normal; a second target on it is a second target on
//!   every pipeline in the pass, and the frame with the row off is then not
//!   the frame it was. A normal from the depth's derivatives breaks along
//!   every block edge, which is most of what a voxel frame is.
//! * **The shiny faces meshed into a range of their own.** Cheapest to draw,
//!   but a range is a split of the solid pass's sections and direction
//!   groups (`solid_groups`, `engine::sections`), the densest bookkeeping
//!   the mesher has, for faces a world has a handful of. Drawing the solid
//!   and cut-out ranges of the few chunks that hold one is the same picture
//!   at the price of their vertices once more, and nothing else moves.
//!
//! **A frozen lake was missed at first**: the flag and the draw covered the
//! solid range, and ice is drawn with the leaves (`types::is_cutout`, its
//! opacity of two lets light through) -- the frozen pond of
//! `a_chunk_with_ice_in_it_is_marked_to_shine_and_one_of_stone_is_not` came
//! out unmarked. Both reach to `leaf_end` now.
//!
//! **Priced on the GTX 1050 Ti** (`frame_bench`, `FRAME_BENCH_PRESET=ultra`,
//! 1920x1080, interleaved pairs with `PRIMITIVE_OPT_BLOCK_SHINE=0` and `=1`,
//! 2026-11-07): with nothing shiny in view (the oak wood) the water stage,
//! where the shine is drawn, read 0.391 and 0.392 ms -- nothing. With every
//! terrain layer made to shine (`FRAME_BENCH_SHINY=all`, every face of every
//! chunk in `REACH` marched, which no world can reach) it read 2.77 ms
//! against 0.39, twice: **about 2.4 ms for a screen that is all mirror**,
//! and a frozen lake costs its share of the screen of that. The march is
//! the price, not the second draw of the chunks: the same chunks drawn with
//! only a few faces shining cost a tenth of a millisecond.
//!
//! **Off costs nothing**: the shader is the file's own text, byte for byte
//! (`specialise` hands it back borrowed), no pipeline is made and nothing is
//! drawn. A frozen lake does not even notice: the flag the mesher sets is
//! read only by the draw that is not made.

use std::borrow::Cow;

/// **How one picture shines.** All four go into the shader as numbers
/// (`shine_material` in the generated text).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Material {
    /// The share of the light it mirrors looked at straight on -- Schlick's
    /// F0. Two hundredths for ice, as for water (`WATER_F0`); about half for
    /// a metal, which is what makes metal read as metal from any side.
    pub f0: f32,
    /// 0 a mirror, 1 a matt face. Takes the grazing rise down
    /// (Schlick-roughness: the ceiling is `1 - roughness`, never under F0)
    /// and the whole of it by a half at 1: a rough face scatters what a
    /// smooth one mirrors.
    pub roughness: f32,
    /// How much of all that is drawn. The owner asked for a little: the
    /// pictures already paint their own highlights, and a face that is half
    /// a mirror is a face that stops being the block.
    pub strength: f32,
    /// Whether the mirrored light takes the picture's own colour -- copper
    /// mirrors copper-red, ice mirrors the sky as it is.
    pub metal: bool,
}

/// Ice: water's F0, nearly smooth, the strongest of them -- a frozen lake is
/// the one shiny surface the world makes on its own, and seen along it,
/// it is a mirror.
pub const ICE: Material = Material { f0: 0.02, roughness: 0.15, strength: 0.7, metal: false };
/// A plate of worked metal, hammered but not polished.
pub const WORKED_METAL: Material = Material { f0: 0.55, roughness: 0.45, strength: 0.35, metal: true };
/// Bronze as the cast things wear it (`furniture/bronze.png`).
pub const CAST_BRONZE: Material = Material { f0: 0.5, roughness: 0.55, strength: 0.3, metal: true };
/// The anvil: cast and weathered (its row in blocks.toml), the dullest of
/// the metals -- the face that was hammered on is the only bright part.
pub const WEATHERED_BRONZE: Material = Material { f0: 0.4, roughness: 0.7, strength: 0.2, metal: true };

/// **Which pictures shine, by file.** A picture rather than a block, as the
/// ground's variation is decided (`FaceLayers::is_ground`): the mesher and
/// the shader both know a face by its layer, a merged rectangle is one
/// layer, and the metal plates are worn by models that are no block at all.
///
/// **No polished stone, because the game has none**: dressed stone was
/// taken out (`crafting/hands.rs`, recipe 2), marble lies as it was quarried
/// and the mason's block is a stump with a slab on it. When a polished stone
/// is added its picture goes here with an F0 of four hundredths. Nor a metal
/// *block*: the five metals are plates the models are cut from
/// (`texture::EXTRA_TEXTURES`), which is where the metal in the world is.
pub const PICTURES: &[(&str, Material)] = &[
    ("terrain/ice.png", ICE),
    ("metal/copper_metal.png", WORKED_METAL),
    ("metal/tin_metal.png", WORKED_METAL),
    ("metal/bronze_metal.png", WORKED_METAL),
    ("metal/iron_metal.png", WORKED_METAL),
    ("metal/steel_metal.png", WORKED_METAL),
    ("furniture/bronze.png", CAST_BRONZE),
    ("furniture/anvil.png", WEATHERED_BRONZE),
];

/// The material a picture's file has, if it shines.
pub fn material_of(file: &str) -> Option<Material> {
    PICTURES.iter().find(|(name, _)| *name == file).map(|(_, material)| *material)
}

/// **The shiny layers of the atlas the game loaded**, published by
/// `TextureManager::load_split_at` -- the only place that knows which layer
/// a file landed on -- and read when the terrain shader is compiled, which
/// happens in a dozen places that hold an `AtlasSplit` and no texture
/// manager (`LookPipelines::new`, the shadow map's receivers, the tools).
/// The same table for every load of the same assets, so the order of two
/// loads in one process cannot change an answer. See
/// `widgets::publish_skin` for the same choice made for the interface.
static PUBLISHED: std::sync::RwLock<Vec<(u32, Material)>> = std::sync::RwLock::new(Vec::new());

/// Hands the atlas's shiny layers over. See [`PUBLISHED`].
pub fn publish(layers: Vec<(u32, Material)>) {
    if let Ok(mut table) = PUBLISHED.write() {
        *table = layers;
    }
}

/// The shiny layers as published, empty before any atlas is loaded.
pub fn published() -> Vec<(u32, Material)> {
    PUBLISHED.read().map(|table| table.clone()).unwrap_or_default()
}

/// **The terrain shader with `fs_shine` in it**, when `on`, for the shiny
/// layers in `layers`; the source handed straight back, borrowed, when not
/// -- so a frame with the row off is compiled from the very text it was.
///
/// **Appended, not switched by a constant.** Every other switch of the
/// terrain shader is a line rewritten (`opt::SWITCH_LINES`), so that a
/// stock build is the stock text; here the stock text has no shine in it at
/// all, which is the stronger statement, and the table of layers is text
/// that only exists once an atlas is loaded anyway. Appended *before*
/// `AtlasSplit::specialise`, which has to rewrite the shine's one fetch from
/// the atlas along with every other.
pub fn specialise<'a>(source: Cow<'a, str>, on: bool, layers: &[(u32, Material)]) -> Cow<'a, str> {
    if !on {
        return source;
    }
    let mut out = source.into_owned();
    out.push('\n');
    out.push_str(include_str!("shine.wgsl"));
    out.push_str(&material_function(layers));
    Cow::Owned(out)
}

/// `shine_material` in WGSL: a `switch` over the shiny layers, one case a
/// material, and nought -- no shine -- for every other layer.
///
/// Rejected: **a table in a uniform**, a bit or a material a layer. 2048
/// layers is half a kilobyte of bits before a material is said, bound to a
/// pipeline that would need a binding more on a phone's sixteen; and the
/// table changes only when the atlas does, which is when the shader is
/// compiled again anyway.
pub fn material_function(layers: &[(u32, Material)]) -> String {
    let mut groups: Vec<(Material, Vec<u32>)> = Vec::new();
    for &(layer, material) in layers {
        match groups.iter_mut().find(|(m, _)| *m == material) {
            Some((_, list)) => list.push(layer),
            None => groups.push((material, vec![layer])),
        }
    }
    let mut text = String::from(
        "\n// Generated by `engine::shine::material_function` from the atlas's\n\
         // shiny layers: x F0, y roughness, z strength, w one for a metal.\n\
         fn shine_material(layer: u32) -> vec4<f32> {\n    switch layer {\n",
    );
    for (material, list) in &groups {
        let cases: Vec<String> = list.iter().map(|layer| format!("{layer}u")).collect();
        text.push_str(&format!(
            "        case {}: {{ return vec4<f32>({:?}, {:?}, {:?}, {:?}); }}\n",
            cases.join(", "),
            material.f0,
            material.roughness,
            material.strength,
            if material.metal { 1.0f32 } else { 0.0 },
        ));
    }
    text.push_str("        default: { return vec4<f32>(0.0); }\n    }\n}\n");
    text
}

/// **How far from the eye a chunk's shine is drawn**, in blocks to the
/// chunk's middle. Past it the fog has the face and the ray's reach
/// (`SCREEN_STEPS` growing steps, about a hundred and sixty blocks) would
/// meet the frame's edge before anything to mirror: a frozen lake a long way
/// off is the colour of its ice, and the chunk is not drawn twice for it.
pub const REACH: f32 = 96.0;

/// **The shine's pipeline**: `vs_main` and `fs_shine` over the water's layout
/// -- the terrain's globals, the atlas as the split lays it out, and the
/// reflection's pictures -- blended over the face it shines on, testing
/// `LessEqual` against the depth the solid and cut-out passes laid and
/// writing none.
///
/// The water's layout and not one of its own: the shine reads the same
/// three pictures the water does, and on GLES that is eight arrays of the
/// atlas and three pictures, eleven of the sixteen texture units a fragment
/// stage is promised -- the water's own count, so nothing new to fit.
pub fn pipeline(
    device: &wgpu::Device,
    module: &wgpu::ShaderModule,
    water_layout: &wgpu::PipelineLayout,
    format: wgpu::TextureFormat,
    multisample: wgpu::MultisampleState,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("block shine pipeline"),
        layout: Some(water_layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: "vs_main",
            buffers: &[crate::engine::mesh::Vertex::layout(), crate::engine::mesh::Vertex::instance_layout()],
        },
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: "fs_shine",
            targets: &[Some(wgpu::ColorTargetState {
                format,
                // The colour mixed by the shine's own alpha, and the frame's
                // alpha left as the solid pass wrote it.
                blend: Some(wgpu::BlendState {
                    color: wgpu::BlendComponent {
                        src_factor: wgpu::BlendFactor::SrcAlpha,
                        dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                        operation: wgpu::BlendOperation::Add,
                    },
                    alpha: wgpu::BlendComponent {
                        src_factor: wgpu::BlendFactor::Zero,
                        dst_factor: wgpu::BlendFactor::One,
                        operation: wgpu::BlendOperation::Add,
                    },
                }),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            strip_index_format: None,
            front_face: wgpu::FrontFace::Ccw,
            // The back of a face is never what shines, and the cut-out pass,
            // which draws both sides, laid the front's depth too.
            cull_mode: Some(wgpu::Face::Back),
            polygon_mode: wgpu::PolygonMode::Fill,
            unclipped_depth: false,
            conservative: false,
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: crate::engine::opt::depth_format(),
            depth_write_enabled: false,
            // Equal would do, and `LessEqual` is what the cut-out's prepass
            // already trusts the invariant position with (`VertexOutput`).
            depth_compare: wgpu::CompareFunction::LessEqual,
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample,
        multiview: None,
    })
}

#[cfg(test)]
#[path = "shine_tests.rs"]
mod tests;

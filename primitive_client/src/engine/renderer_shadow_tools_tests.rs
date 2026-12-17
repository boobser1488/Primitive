use super::*;
use crate::engine::mesh::Vertex;
use crate::engine::shadow::{LightView, ShadowMap};
use primitive_shared::types::{CHUNK_SIZE_X, CHUNK_SIZE_Z};

/// A piece of world on the GPU, the way `GraphicsState` holds one.
struct World {
    textures: TextureManager,
    arena: crate::engine::arena::Arena,
    chunks: HashMap<ChunkPos, GpuMesh>,
    /// The world position of the scene's first corner, which is also
    /// the render origin every frame is drawn around.
    origin: Vec3,
    size: i32,
    heights: Vec<i32>,
    /// Tree bases, in scene coordinates.
    trunks: Vec<(i32, i32, i32)>,
}

impl World {
    fn ground(&self, x: i32, z: i32) -> i32 {
        let (x, z) = (x.clamp(0, self.size - 1), z.clamp(0, self.size - 1));
        self.heights[(z * self.size + x) as usize]
    }
}

fn build_world(device: &wgpu::Device, queue: &wgpu::Queue) -> World {
    build_scene(device, queue, None, 4)
}

/// **The scene the wedges were photographed in**: a levelled stone
/// plain with a stepped quarry cut into it. A working is where a
/// player meets wide stone faces with drops at their edges, which is
/// the one place in the game where a face is both big enough to hold a
/// wedge and surrounded by casters that can throw one across it.
fn build_quarry(device: &wgpu::Device, queue: &wgpu::Queue) -> World {
    use primitive_shared::types::{BLOCK_AIR, BLOCK_SAND, BLOCK_STONE};
    // **A bare stone plain with a quarry cut into it, and nothing
    // else in the frame.** The player's picture is exactly that: wide
    // top faces of stone looked down along, a bench or two of steps,
    // and sand at the bottom of the cut. Grass, flowers and trees are
    // what the savanna scene is for; here they would only stand
    // between the camera and the thing being photographed.
    //
    // Levelled by hand rather than found: the picture then does not
    // depend on the generator agreeing with the seed it had when this
    // was written.
    // **Sixteen, which is what the report's machine runs**, not the
    // game's default four: a filtered fetch and a point-sampled one
    // take different mip levels on a face seen along, and a picture
    // taken at the wrong setting cannot say whether a seam is the
    // light or the sampler.
    build_scene(
        device,
        queue,
        Some(&|sx, sz, size, _ground, set| {
            let middle = size / 2;
            for y in (QUARRY_TOP - 10)..=(QUARRY_TOP + 24) {
                set(y, if y < QUARRY_TOP { BLOCK_STONE } else { BLOCK_AIR });
            }
            // The workings: benches stepping down toward the middle,
            // three blocks of tread to a block of riser -- the shape
            // in the report's picture, where every bench is a wide
            // stone face with a drop at either edge and the next
            // bench's corner light is not its own.
            let (dx, dz) = ((sx - middle).abs(), (sz - middle).abs());
            let out = dx.max(dz);
            let cut = (8 - out / 3).clamp(0, 8);
            for y in (QUARRY_TOP - cut)..QUARRY_TOP {
                set(y, BLOCK_AIR);
            }
            // Sand on the deepest floor, because the report has sand
            // at the bottom of the cut and says the wedges are hardly
            // there on it.
            if cut == 8 {
                set(QUARRY_TOP - cut - 1, BLOCK_SAND);
            }
            // **One straight wall standing on the open plain**, so the
            // shadow it throws crosses a wide unbroken stone face at
            // whatever angle the hour gives -- the one thing in the
            // scene whose edge can be measured across, in pixels,
            // against what the setting promises.
            if (sx - middle - 24).abs() < 1 && (sz - middle).abs() < 16 {
                for y in QUARRY_TOP..(QUARRY_TOP + 5) {
                    set(y, BLOCK_STONE);
                }
            }
            // **And a lone pillar, because the wall is the easy
            // case.** The wall runs along z, so the far edge of its
            // shadow runs along z too -- and the map is laid out in
            // the world's own x and z (`LightView::around`), so that
            // edge is a straight line of whole texels and reads well
            // however it is sampled. A pillar's shadow is a band
            // pointing wherever the sun is, and its *sides* cross the
            // map's grid at whatever angle the hour gives. That is
            // the edge a quarry is full of and the one the report is
            // about.
            if (sx - middle - 36).abs() < 1 && (sz - middle - 10).abs() < 1 {
                for y in QUARRY_TOP..(QUARRY_TOP + 7) {
                    set(y, BLOCK_STONE);
                }
            }
        }),
        16,
    )
}

/// Where the quarry's unbroken plain stands: the first cell of air is
/// this one, and the stone under it goes down ten courses.
const QUARRY_TOP: i32 = 72;

/// A column of the scene and what to write into it, cell by cell, in
/// the order the carve wants them. See `build_quarry`.
type Carve<'a> =
    &'a dyn Fn(i32, i32, i32, i32, &mut dyn FnMut(i32, primitive_shared::types::BlockId));

/// `build_world`'s body, with a hook for digging. Sharing it is what
/// keeps the quarry's lighting, meshing and upload the same code the
/// savanna's went through -- a second copy would be a second thing to
/// doubt when the two pictures differ.
fn build_scene(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    carve: Option<Carve>,
    anisotropy: u16,
) -> World {
    use crate::logic::chunk_manager::ChunkManager;
    use primitive_shared::lighting::LightMap;
    use primitive_shared::types::{block_kind, BLOCK_LOG, CHUNK_SIZE_Y};
    use primitive_shared::worldgen::{Biome, WorldGen};

    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    // Four, the game's default anisotropy, so the terrain takes the
    // same sampling path the game's does -- and whatever the caller
    // asks for where a report came off a machine set otherwise.
    let textures =
        TextureManager::load(device, queue, assets, anisotropy).expect("textures load");
    let generator = WorldGen::new(1337);

    // Open, flat and dotted with lone trees: the place a shadow is
    // easiest to judge, and the savanna tool's own search. A carve
    // takes any dry land, because a pit's walls are its own subject
    // and there is no savanna on every seed the generator has had.
    let savanna = |x: i32, z: i32| {
        (carve.is_some() || generator.biome_at(x, z) == Biome::Savanna)
            && generator.height_at(x, z) > primitive_shared::worldgen::SEA_LEVEL + 3
    };
    let mut best: Option<((usize, i32), (i32, i32))> = None;
    for gz in (-3000..3000).step_by(64) {
        for gx in (-3000..3000).step_by(64) {
            if !savanna(gx, gz) {
                continue;
            }
            let (mut count, mut low, mut high) = (0usize, i32::MAX, i32::MIN);
            for dz in (-96..=96).step_by(24) {
                for dx in (-96..=96).step_by(24) {
                    count += usize::from(savanna(gx + dx, gz + dz));
                    let h = generator.height_at(gx + dx, gz + dz);
                    (low, high) = (low.min(h), high.max(h));
                }
            }
            let key = (count, -(high - low));
            if best.is_none_or(|(held, _)| key > held) {
                best = Some((key, (gx, gz)));
            }
        }
    }
    let (_, at) = best.expect("no open flat ground within three kilometres of spawn on seed 1337");

    let span = 15i32;
    let first = (
        at.0.div_euclid(CHUNK_SIZE_X as i32) - span / 2,
        at.1.div_euclid(CHUNK_SIZE_Z as i32) - span / 2,
    );
    let corner = (first.0 * CHUNK_SIZE_X as i32, first.1 * CHUNK_SIZE_Z as i32);
    let size = span * CHUNK_SIZE_X as i32;
    let mut chunks = ChunkManager::new(128);
    let mut heights = vec![0; (size * size) as usize];
    let mut trunks = Vec::new();
    for dz in 0..span {
        for dx in 0..span {
            let mut chunk = generator.generate_chunk(ChunkPos::new(first.0 + dx, first.1 + dz));
            if let Some(carve) = carve {
                let mut writes = Vec::new();
                for lz in 0..CHUNK_SIZE_Z as i32 {
                    for lx in 0..CHUNK_SIZE_X as i32 {
                        let (sx, sz) =
                            (dx * CHUNK_SIZE_X as i32 + lx, dz * CHUNK_SIZE_Z as i32 + lz);
                        let ground = generator.height_at(corner.0 + sx, corner.1 + sz);
                        writes.clear();
                        carve(sx, sz, size, ground, &mut |y, id| writes.push((y, id)));
                        for &(y, id) in &writes {
                            if y > 0 && (y as usize) < CHUNK_SIZE_Y {
                                chunk.set(lx as usize, y as usize, lz as usize, id);
                            }
                        }
                    }
                }
            }
            for lz in 0..CHUNK_SIZE_Z as i32 {
                for lx in 0..CHUNK_SIZE_X as i32 {
                    let (sx, sz) = (dx * CHUNK_SIZE_X as i32 + lx, dz * CHUNK_SIZE_Z as i32 + lz);
                    // The generator's height, and then the dug floor
                    // where a carve has taken the ground away: a seat
                    // put at `World::ground` has to stand on the pit's
                    // floor, not in the air where the field used to be.
                    let mut h = generator.height_at(corner.0 + sx, corner.1 + sz);
                    while h > 0
                        && chunk.get(lx as usize, h as usize, lz as usize)
                            == primitive_shared::types::BLOCK_AIR
                    {
                        h -= 1;
                    }
                    heights[(sz * size + sx) as usize] = h;
                    if h + 1 < CHUNK_SIZE_Y as i32
                        && block_kind(chunk.get(lx as usize, (h + 1) as usize, lz as usize)) == BLOCK_LOG
                    {
                        trunks.push((sx, h, sz));
                    }
                }
            }
            chunks.insert(chunk);
        }
    }
    let mut light = LightMap::new();
    for dz in 0..span {
        for dx in 0..span {
            light.load_chunk(&chunks, ChunkPos::new(first.0 + dx, first.1 + dz));
        }
    }
    let mut arena = crate::engine::arena::Arena::new(device, std::mem::size_of::<Vertex>() as u64);
    let mut meshes = HashMap::new();
    for dz in 0..span {
        for dx in 0..span {
            let pos = ChunkPos::new(first.0 + dx, first.1 + dz);
            let mut cache = crate::engine::mesh::Neighbourhood::default();
            cache.fill(pos, &chunks, &light);
            let mut buffers = crate::engine::mesh::MeshBuffers::default();
            crate::engine::mesh::build_mesh(pos, &cache, &textures.face_layers(), &generator, &mut buffers);
            if buffers.indices.is_empty() {
                continue;
            }
            // `GraphicsState::set_chunk_mesh`, field for field.
            let (vertex_block, index_block) = arena
                .upload_terrain(device, queue, &buffers.vertices, &buffers.indices)
                .expect("the scene fits the arena");
            let count = buffers.indices.len() as u32;
            meshes.insert(
                pos,
                GpuMesh {
                    vertex_block,
                    index_block,
                    num_indices: count,
                    solid_indices: buffers.solid_index_count.min(count),
                    leaf_end: buffers.leaf_end.min(count),
                    twig_from: buffers.twig_from.min(count),
                    sprite_end: buffers.sprite_end.min(count),
                    leaves_solid: buffers.leaves_solid,
                    shines: buffers.shines,
                    solid_groups: buffers.solid_groups.map(|end| end.min(count)),
                    up_faces_from: buffers.up_faces_from,
                    down_faces_to: buffers.down_faces_to,
                    top: buffers.top,
                },
            );
        }
    }
    println!("savanna at {at:?}: {} chunks, {} trees", meshes.len(), trunks.len());
    World {
        textures,
        arena,
        chunks: meshes,
        origin: Vec3::new(corner.0 as f32, 0.0, corner.1 as f32),
        size,
        heights,
        trunks,
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mode {
    /// The terrain shader as it was before shadows existed, read from
    /// `SHADOW_BEFORE_WGSL`.
    Before,
    /// This shader, the setting off: the ordinary pipelines.
    Off,
    /// The setting on: the shadow pass and the shadowed pipelines.
    On,
    /// The same, at the Hard step: one texel read and compared, with
    /// nothing blended (`shadow_bias.w`). See `sunlit_share`.
    Sharp,
}

/// What `Rig::shadow_reach` measured: the wall's own two ends in
/// blocks along the beam, how far each step put them from there, and
/// how many pixels each step's far edge takes to cross.
#[derive(Debug)]
struct ShadowReach {
    near: f32,
    far: f32,
    hard_near: f32,
    hard_far: f32,
    soft_near: f32,
    soft_far: f32,
    hard_px: f32,
    soft_px: f32,
    px_per_block: f32,
}

/// Everything one camera frame needs, built once and drawn many times.
struct Rig<'a> {
    device: &'a wgpu::Device,
    queue: &'a wgpu::Queue,
    world: &'a World,
    width: u32,
    height: u32,
    globals_buffer: wgpu::Buffer,
    globals_bind: wgpu::BindGroup,
    texture_bind: wgpu::BindGroup,
    zero_offset: wgpu::Buffer,
    chunk_offsets: wgpu::Buffer,
    plain: (wgpu::RenderPipeline, wgpu::RenderPipeline),
    before: Option<(wgpu::RenderPipeline, wgpu::RenderPipeline)>,
    map: ShadowMap,
    /// **How far the shadows reach, from the settings and not from the
    /// constant.** `ClientSettings::shadow_distance` goes to 192 and
    /// the default is 96: at 192 one texel of the map is 0.19 of a
    /// block instead of 0.09, which is the whole difference between a
    /// shadow that lands on its caster's own edge and one that does
    /// not. A tool pinned to the constant cannot photograph a report
    /// from a machine set otherwise.
    radius: f32,
    target: wgpu::Texture,
    target_view: wgpu::TextureView,
    sample_view: Option<wgpu::TextureView>,
    depth_view: wgpu::TextureView,
    /// Which plants the shadow pass draws: the game's default unless a tool
    /// asks for the row a report came from.
    plants: std::cell::Cell<crate::engine::shadow::PlantShadows>,
}

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

impl<'a> Rig<'a> {
    #[allow(clippy::too_many_arguments)] // a camera, a target and two settings
    fn new(
        device: &'a wgpu::Device,
        queue: &'a wgpu::Queue,
        world: &'a World,
        width: u32,
        height: u32,
        samples: u32,
        // How far the shadows reach, in blocks. See `Rig::radius`.
        radius: f32,
        // **Which lighting step to compile**, because it is a
        // different shader and not a different uniform: `LIGHTING`
        // decides whether the beam is split into a warm key and a cool
        // fill at all, and whether the shadow lookup takes a second
        // ring of taps. A tool pinned to Simple cannot photograph what
        // a player running High reports.
        quality: crate::engine::lighting::Quality,
    ) -> Self {
        Self::with_resolution(device, queue, world, width, height, samples, radius, quality, crate::engine::shadow::RESOLUTION)
    }

    /// [`Rig::new`] with a sun's picture of `resolution` texels a side:
    /// 4096 and up has a spare (`shadow::spare_wanted`).
    #[allow(clippy::too_many_arguments)]
    fn with_resolution(
        device: &'a wgpu::Device,
        queue: &'a wgpu::Queue,
        world: &'a World,
        width: u32,
        height: u32,
        samples: u32,
        radius: f32,
        quality: crate::engine::lighting::Quality,
        resolution: u32,
    ) -> Self {
        use wgpu::util::DeviceExt;
        let globals_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("shadow tool globals"),
            size: std::mem::size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let globals_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("shadow tool globals layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let globals_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("shadow tool globals bind"),
            layout: &globals_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: globals_buffer.as_entire_binding() }],
        });
        let texture_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("shadow tool texture layout"),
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
            ],
        });
        let texture_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("shadow tool texture bind"),
            layout: &texture_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&world.textures.texture_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&world.textures.sampler),
                },
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("shadow tool terrain layout"),
            bind_group_layouts: &[&globals_layout, &texture_layout],
            push_constant_ranges: &[],
        });
        // `chunk_pipeline` and `cutout_pipeline` from
        // `GraphicsState::new`, state for state.
        let pair = |source: &str| {
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("shadow tool terrain shader"),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            });
            let make = |entry: &str, cull_mode: Option<wgpu::Face>| {
                device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some(entry),
                    layout: Some(&layout),
                    vertex: wgpu::VertexState {
                        module: &module,
                        entry_point: "vs_main",
                        buffers: &[Vertex::layout(), Vertex::instance_layout()],
                    },
                    fragment: Some(wgpu::FragmentState {
                        module: &module,
                        entry_point: entry,
                        targets: &[Some(wgpu::ColorTargetState {
                            format: FORMAT,
                            blend: Some(wgpu::BlendState::REPLACE),
                            write_mask: wgpu::ColorWrites::ALL,
                        })],
                    }),
                    primitive: wgpu::PrimitiveState {
                        topology: wgpu::PrimitiveTopology::TriangleList,
                        strip_index_format: None,
                        front_face: wgpu::FrontFace::Ccw,
                        cull_mode,
                        polygon_mode: wgpu::PolygonMode::Fill,
                        unclipped_depth: false,
                        conservative: false,
                    },
                    depth_stencil: Some(wgpu::DepthStencilState {
                        format: depth_format(),
                        depth_write_enabled: true,
                        depth_compare: wgpu::CompareFunction::Less,
                        stencil: wgpu::StencilState::default(),
                        bias: wgpu::DepthBiasState::default(),
                    }),
                    multisample: wgpu::MultisampleState { count: samples, mask: !0, alpha_to_coverage_enabled: false },
                    multiview: None,
                })
            };
            (make("fs_solid", Some(wgpu::Face::Back)), make("fs_cutout", None))
        };
        let plain = pair(&quality.specialise(include_str!("shader.wgsl")));
        let before = std::env::var("SHADOW_BEFORE_WGSL")
            .ok()
            .map(|path| std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}")))
            .map(|source| pair(&source));
        let map = ShadowMap::new(
            device,
            &globals_layout,
            &texture_layout,
            FORMAT,
            depth_format(),
            samples,
            resolution,
            (MAX_CHUNK_DRAWS * std::mem::size_of::<[f32; 4]>()) as u64,
            (MAX_CHUNK_DRAWS * Ranges::MAX * std::mem::size_of::<IndirectDraw>()) as u64,
            quality,
            crate::engine::texture::AtlasSplit::ONE,
            false,
        );
        let zero_offset = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("shadow tool zero offset"),
            contents: bytemuck::cast_slice(&[[0.0f32; 4]]),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let chunk_offsets = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("shadow tool chunk offsets"),
            size: (MAX_CHUNK_DRAWS * std::mem::size_of::<[f32; 4]>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let extent = wgpu::Extent3d { width, height, depth_or_array_layers: 1 };
        let texture = |label: &str, count: u32, format: wgpu::TextureFormat, usage: wgpu::TextureUsages| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: extent,
                mip_level_count: 1,
                sample_count: count,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
            })
        };
        let target = texture(
            "shadow tool target",
            1,
            FORMAT,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        );
        let target_view = target.create_view(&Default::default());
        let sample_view = (samples > 1).then(|| {
            texture("shadow tool samples", samples, FORMAT, wgpu::TextureUsages::RENDER_ATTACHMENT)
                .create_view(&Default::default())
        });
        let depth_view = texture("shadow tool depth", samples, depth_format(), wgpu::TextureUsages::RENDER_ATTACHMENT)
            .create_view(&Default::default());
        Self {
            device,
            queue,
            world,
            width,
            height,
            globals_buffer,
            globals_bind,
            texture_bind,
            zero_offset,
            chunk_offsets,
            plain,
            before,
            map,
            radius,
            target,
            target_view,
            sample_view,
            depth_view,
            plants: Default::default(),
        }
    }

    /// The camera one frame is drawn through, in scene coordinates.
    ///
    /// Its own function because a tool that asks "where on the screen
    /// did this block land" has to ask the matrix the picture was
    /// taken with, not one written out a second time beside it.
    fn view_proj(&self, eye: Vec3, at: Vec3) -> glam::Mat4 {
        let aspect = self.width as f32 / self.height as f32;
        let view = glam::Mat4::look_at_rh(eye, at, Vec3::Y);
        let projection = glam::Mat4::perspective_rh(70f32.to_radians(), aspect, 0.1, 1000.0);
        projection * view
    }

    /// Where a scene point lands in the frame, in pixels, or `None`
    /// behind the camera or off the picture.
    fn pixel_of(&self, view_proj: glam::Mat4, point: Vec3) -> Option<(u32, u32)> {
        let clip = view_proj * point.extend(1.0);
        if clip.w <= 1e-4 {
            return None;
        }
        let ndc = clip.truncate() / clip.w;
        let x = (ndc.x * 0.5 + 0.5) * self.width as f32;
        let y = (0.5 - ndc.y * 0.5) * self.height as f32;
        (x >= 0.0 && y >= 0.0 && x < self.width as f32 && y < self.height as f32)
            .then_some((x as u32, y as u32))
    }

    /// Where the wall of `build_quarry` puts its shadow on the plain,
    /// against where its own geometry says it must.
    ///
    /// Both ends, because they answer different questions: the near
    /// one whether the shadow still touches its caster's foot
    /// ("peter-panning", which a depth bias buys), the far one whether
    /// it reaches as far as the caster is tall (which a normal offset
    /// spends). `None` when the sun is too low or too high to throw a
    /// shadow across open ground. See `where_a_walls_shadow_lands`.
    fn shadow_reach(&self, world: &World, t: f32) -> Option<ShadowReach> {
        let sun = crate::engine::sky::Sky::new(t, 900.0).sun_direction();
        // `sun` travels with the light, so a sun in the sky points
        // downward. Anything shallower than this throws a shadow
        // longer than the plain is wide; anything steeper hides it
        // under the wall.
        let flat = Vec3::new(sun.x, 0.0, sun.z);
        if sun.y > -0.2 || flat.length() < 0.25 {
            return None;
        }
        let middle = world.size as f32 / 2.0;
        let top = QUARRY_TOP as f32;
        // The wall: one column at scene x = middle + 24, five blocks
        // standing on the plain. See `build_quarry`.
        let west = (world.size / 2 + 24) as f32;
        let foot = Vec3::new(west + 0.5, top, middle + 0.5);
        let along = flat.normalize();
        // Each corner of the wall at height `lift`, slid down the beam
        // until it meets the plain, measured along the beam from the
        // middle of the wall's footprint. The furthest is an end of
        // the shadow: at `lift` nought the near end, at five the far.
        let reach = |lift: f32| {
            [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)]
                .iter()
                .map(|(dx, dz)| {
                    let corner = Vec3::new(west + dx, top + lift, middle + dz)
                        + sun * (lift / -sun.y);
                    (corner - foot).dot(along)
                })
                .fold(f32::MIN, f32::max)
        };
        let (near, far) = (reach(0.0), reach(5.0));
        // **Beside the shadow, not along it.** A seat up the beam has
        // the wall itself standing in front of the near half of what is
        // being measured; a seat across the beam sees both ends.
        let aside = Vec3::new(along.z, 0.0, -along.x);
        let mid = foot + along * ((near + far) * 0.5);
        let eye = mid + aside * 11.0 + Vec3::new(0.0, 13.0, 0.0);
        let view_proj = self.view_proj(eye, mid);
        self.frame(Mode::Off, eye, mid, t);
        let off = self.read();
        self.frame(Mode::Sharp, eye, mid, t);
        let hard = self.read();
        self.frame(Mode::On, eye, mid, t);
        let soft = self.read();
        // ...and the three frames themselves, for a person to look at:
        // this seat is a shadow's edge crossing a wide stone face at
        // an angle, which is the report's own picture.
        if let Ok(dir) = std::env::var("GPU_REPRO_DIR") {
            let _ = std::fs::create_dir_all(&dir);
            let stamp = (t * 100.0) as i32;
            let _ = off.save(format!("{dir}/wall_{stamp}_off.png"));
            let _ = hard.save(format!("{dir}/wall_{stamp}_hard.png"));
            let _ = soft.save(format!("{dir}/wall_{stamp}_soft.png"));
        }
        let luma = |p: &image::Rgba<u8>| {
            (f32::from(p[0]) * 0.3 + f32::from(p[1]) * 0.6 + f32::from(p[2]) * 0.1) / 255.0
        };
        // The light the shadow took, sampled every hundredth of a
        // block along the beam, from a block short of the wall's own
        // footprint to half again as far as the shadow should go. The
        // strip is taken a little to the side of the wall's middle so
        // that a sample is never on the wall itself.
        let profile = |lit: &image::RgbaImage| {
            let mut taken = Vec::new();
            let mut at = near - 1.5;
            while at < far + 1.5 {
                let point = foot + along * at;
                if let Some((x, y)) = self.pixel_of(view_proj, point) {
                    taken.push((at, luma(off.get_pixel(x, y)) - luma(lit.get_pixel(x, y))));
                }
                at += 0.01;
            }
            taken
        };
        // Where the shadow begins and ends, each as the middle of the
        // crossing from a tenth dark to nine tenths, and how much of
        // the march that crossing takes.
        let ends = |taken: &[(f32, f32)]| -> Option<(f32, f32, f32)> {
            let deepest = taken.iter().map(|(_, d)| *d).fold(0.0f32, f32::max);
            if deepest < 0.02 {
                return None;
            }
            let first = taken.iter().position(|(_, d)| *d > deepest * 0.9)?;
            let last = taken.iter().rposition(|(_, d)| *d > deepest * 0.9)?;
            let lit_before = taken[..first].iter().rposition(|(_, d)| *d < deepest * 0.1)?;
            let lit_after = taken[last..].iter().position(|(_, d)| *d < deepest * 0.1)? + last;
            Some((
                (taken[lit_before].0 + taken[first].0) * 0.5,
                (taken[last].0 + taken[lit_after].0) * 0.5,
                taken[lit_after].0 - taken[last].0,
            ))
        };
        let (hard_near, hard_far, hard_wide) = ends(&profile(&hard))?;
        let (soft_near, soft_far, soft_wide) = ends(&profile(&soft))?;
        // ...and the widths in pixels, which is what a player sees: the
        // march is in blocks, so a step of it is worth however many
        // pixels the camera makes of it here.
        let px_per_block = {
            let a = self.pixel_of(view_proj, foot + along * far)?;
            let b = self.pixel_of(view_proj, foot + along * (far + 1.0))?;
            (b.0 as f32 - a.0 as f32).hypot(b.1 as f32 - a.1 as f32).max(1e-3)
        };
        Some(ShadowReach {
            near,
            far,
            hard_near: hard_near - near,
            hard_far: hard_far - far,
            soft_near: soft_near - near,
            soft_far: soft_far - far,
            hard_px: hard_wide * px_per_block,
            soft_px: soft_wide * px_per_block,
            px_per_block,
        })
    }

    /// How wide the *sides* of the pillar's shadow are, in pixels, at
    /// the Hard step and at Soft: `(hard, soft, px a block)`.
    ///
    /// **Across the beam, not along it.** The far end of a shadow is
    /// cast by a caster's top edge, and in a world of blocks that edge
    /// lies along x or z -- which is exactly how the shadow map is
    /// laid out, so that end is a line of whole texels and comes out
    /// well however it is read. The *sides* of a shadow point wherever
    /// the sun does, cross the map's grid at an angle, and are where
    /// an unfiltered compare draws a staircase. The report's wedges
    /// are these.
    fn shadow_across(&self, world: &World, t: f32, out: Option<&str>) -> Option<(f32, f32, f32)> {
        let sun = crate::engine::sky::Sky::new(t, 900.0).sun_direction();
        let flat = Vec3::new(sun.x, 0.0, sun.z);
        if sun.y > -0.2 || flat.length() < 0.25 {
            return None;
        }
        let middle = world.size as f32 / 2.0;
        let top = QUARRY_TOP as f32;
        // The pillar of `build_quarry`: one cell, seven blocks tall.
        let base = Vec3::new((world.size / 2 + 36) as f32 + 0.5, top, middle + 10.5);
        let along = flat.normalize();
        let aside = Vec3::new(along.z, 0.0, -along.x);
        // Half way down the shadow, where its sides are parallel and
        // the pillar itself is not in the way.
        let mid = base + along * (3.5 / -sun.y * 0.55);
        let eye = mid - aside * 7.0 + Vec3::new(0.0, 7.0, 0.0);
        let view_proj = self.view_proj(eye, mid);
        self.frame(Mode::Off, eye, mid, t);
        let off = self.read();
        self.frame(Mode::Sharp, eye, mid, t);
        let hard = self.read();
        self.frame(Mode::On, eye, mid, t);
        let soft = self.read();
        if let Some(dir) = out {
            let _ = std::fs::create_dir_all(dir);
            let stamp = (t * 100.0) as i32;
            let _ = off.save(format!("{dir}/pillar_{stamp}_off.png"));
            let _ = hard.save(format!("{dir}/pillar_{stamp}_hard.png"));
            let _ = soft.save(format!("{dir}/pillar_{stamp}_soft.png"));
        }
        let luma = |p: &image::Rgba<u8>| {
            (f32::from(p[0]) * 0.3 + f32::from(p[1]) * 0.6 + f32::from(p[2]) * 0.1) / 255.0
        };
        // Across the band, a hundredth of a block at a time.
        let profile = |lit: &image::RgbaImage| {
            let mut taken = Vec::new();
            let mut at = -2.5f32;
            while at < 2.5 {
                if let Some((x, y)) = self.pixel_of(view_proj, mid + aside * at) {
                    taken.push((at, luma(off.get_pixel(x, y)) - luma(lit.get_pixel(x, y))));
                }
                at += 0.01;
            }
            taken
        };
        // The near side of the band: from its darkest run out to the
        // lit ground on the camera's side.
        let side = |taken: &[(f32, f32)]| -> Option<f32> {
            let deepest = taken.iter().map(|(_, d)| *d).fold(0.0f32, f32::max);
            if deepest < 0.02 {
                return None;
            }
            let dark = taken.iter().position(|(_, d)| *d > deepest * 0.9)?;
            let lit = taken[..dark].iter().rposition(|(_, d)| *d < deepest * 0.1)?;
            Some(taken[dark].0 - taken[lit].0)
        };
        let px_per_block = {
            let a = self.pixel_of(view_proj, mid)?;
            let b = self.pixel_of(view_proj, mid + aside)?;
            (b.0 as f32 - a.0 as f32).hypot(b.1 as f32 - a.1 as f32).max(1e-3)
        };
        Some((
            side(&profile(&hard))? * px_per_block,
            side(&profile(&soft))? * px_per_block,
            px_per_block,
        ))
    }

    /// Draws and submits one frame. `eye` and `at` are in scene
    /// coordinates. Returns the draw calls the shadow pass made, or
    /// `None` when it did not run.
    fn frame(&self, mode: Mode, eye: Vec3, at: Vec3, time_of_day: f32) -> Option<u32> {
        let world = self.world;
        let origin = world.origin;
        let settings = crate::settings::ClientSettings::default();
        let sky = crate::engine::sky::Sky::new(time_of_day, 900.0);
        let sun = sky.sun_direction();
        let aspect = self.width as f32 / self.height as f32;
        let view_proj = self.view_proj(eye, at);
        let sky_colour = sky.sky_color();

        let mut globals: Globals = bytemuck::Zeroable::zeroed();
        globals.view_proj = view_proj.to_cols_array_2d();
        globals.camera_pos = [eye.x, eye.y, eye.z, 0.0];
        globals.sun = [sun.x, sun.y, sun.z, sky.sun_intensity()];
        globals.fog_color = [sky_colour.x, sky_colour.y, sky_colour.z, 1.0];
        globals.fog_params = [1000.0, 2000.0, settings.ambient_light, aspect];
        // Fog off: the shadow's edge is the subject, and fog is the one
        // thing in the frame that would soften it for free.
        globals.extra = [settings.block_light_boost, settings.ambient_occlusion, 0.0, 0.0];
        globals.texture_params = [world.textures.resolution as f32, 1.0, 0.0, 0.0];
        globals.inv_view_proj = view_proj.inverse().to_cols_array_2d();
        globals.sky_params = [time_of_day, settings.cloudiness, 0.0, 0.0];
        globals.render_origin = [origin.x, origin.y, origin.z, 0.0];
        globals.anim = [
            world.textures.flame_layer() as f32,
            crate::engine::texture::FLAME_FRAMES as f32,
            crate::engine::texture::FLAME_FPS,
            crate::engine::texture::ANIMATED_LAYERS as f32,
        ];
        let (sun_colour, fill) = (sky.sun_color(), sky.fill_color());
        globals.sun_color = [sun_colour.x, sun_colour.y, sun_colour.z, 0.0];
        globals.fill_color = [fill.x, fill.y, fill.z, 0.0];

        // The frame's own decision, as `render` makes it.
        let light = matches!(mode, Mode::On | Mode::Sharp)
            .then(|| crate::engine::shadow::strength(sun, 0.0))
            .filter(|strength| *strength > 0.0)
            .map(|strength| {
                LightView::new(
                    sun,
                    eye + origin,
                    origin,
                    self.radius,
                    self.map.resolution,
                    strength,
                )
            });
        if let Some(light) = &light {
            (globals.shadow_view_proj, globals.shadow_params, globals.shadow_bias) =
                light.globals(self.map.resolution);
            globals.shadow_bias[3] = f32::from(mode == Mode::Sharp);
        }
        self.queue.write_buffer(&self.globals_buffer, 0, bytemuck::bytes_of(&globals));

        // Near to far, as the game draws them.
        let eye_world = eye + origin;
        let mut order: Vec<(f32, [f32; 3], &GpuMesh)> = world
            .chunks
            .iter()
            .map(|(pos, mesh)| {
                let min = [
                    (pos.x * CHUNK_SIZE_X as i32) as f32,
                    0.0,
                    (pos.z * CHUNK_SIZE_Z as i32) as f32,
                ];
                let dx = min[0] + 8.0 - eye_world.x;
                let dz = min[2] + 8.0 - eye_world.z;
                (dx * dx + dz * dz, min, mesh)
            })
            .collect();
        order.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        let offsets: Vec<[f32; 4]> = order
            .iter()
            .map(|(_, min, _)| [min[0] - origin.x, -origin.y, min[2] - origin.z, 0.0])
            .collect();
        self.queue.write_buffer(&self.chunk_offsets, 0, bytemuck::cast_slice(&offsets));

        let mut encoder = self.device.create_command_encoder(&Default::default());
        let shadow_draws = light.as_ref().map(|light| {
            ShadowPass {
                queue: self.queue,
                map: &self.map,
                globals: &self.globals_bind,
                textures: &self.texture_bind,
                arena: &world.arena,
                zero_offset: &self.zero_offset,
                multi_draw: self
                    .device
                    .features()
                    .contains(wgpu::Features::MULTI_DRAW_INDIRECT | wgpu::Features::INDIRECT_FIRST_INSTANCE),
                chunks: &world.chunks,
                mode: crate::engine::shadow::Mode::Soft,
                cast_leaves: true,
                plants: self.plants.get(),
            }
            .draw(&mut encoder, light, eye_world, origin, None, None, None)
        });
        {
            let clear = wgpu::LoadOp::Clear(wgpu::Color {
                r: sky_colour.x as f64,
                g: sky_colour.y as f64,
                b: sky_colour.z as f64,
                a: 1.0,
            });
            let colour = match &self.sample_view {
                Some(samples) => wgpu::RenderPassColorAttachment {
                    view: samples,
                    resolve_target: Some(&self.target_view),
                    ops: wgpu::Operations { load: clear, store: wgpu::StoreOp::Discard },
                },
                None => wgpu::RenderPassColorAttachment {
                    view: &self.target_view,
                    resolve_target: None,
                    ops: wgpu::Operations { load: clear, store: wgpu::StoreOp::Store },
                },
            };
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("shadow tool main pass"),
                color_attachments: &[Some(colour)],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            let (solid, cutout, group) = match (mode, &light) {
                (Mode::On | Mode::Sharp, Some(_)) => {
                    (&self.map.solid, &self.map.cutout, Some(&self.map.bind_group))
                }
                (Mode::Before, _) => {
                    let before = self.before.as_ref().expect("SHADOW_BEFORE_WGSL names the old shader");
                    (&before.0, &before.1, None)
                }
                _ => (&self.plain.0, &self.plain.1, None),
            };
            pass.set_vertex_buffer(0, world.arena.vertex_buffer.slice(..));
            pass.set_vertex_buffer(1, self.chunk_offsets.slice(..));
            pass.set_index_buffer(world.arena.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
            for (pipeline, cut) in [(solid, false), (cutout, true)] {
                pass.set_pipeline(pipeline);
                pass.set_bind_group(0, &self.globals_bind, &[]);
                pass.set_bind_group(1, &self.texture_bind, &[]);
                if let Some(group) = group {
                    pass.set_bind_group(2, group, &[]);
                }
                for (slot, (_, min, mesh)) in order.iter().enumerate() {
                    if cut {
                        if mesh.sprite_end > mesh.solid_indices {
                            pass.draw_indexed(
                                mesh.indices(mesh.solid_indices, mesh.sprite_end),
                                mesh.base_vertex(),
                                instance(slot),
                            );
                        }
                        continue;
                    }
                    let ranges = solid_ranges_facing(
                        eye_world.into(),
                        *min,
                        &mesh.solid_groups,
                        (mesh.up_faces_from, mesh.down_faces_to),
                        None,
                    );
                    for (from, to) in ranges.iter() {
                        pass.draw_indexed(mesh.indices(from, to), mesh.base_vertex(), instance(slot));
                    }
                }
            }
        }
        self.queue.submit(std::iter::once(encoder.finish()));
        shadow_draws
    }

    fn read(&self) -> image::RgbaImage {
        let (width, height) = (self.width, self.height);
        let bytes_per_row = (width * 4).div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
            * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let readback = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("shadow tool readback"),
            size: (bytes_per_row * height) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self.device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            self.target.as_image_copy(),
            wgpu::ImageCopyBuffer {
                buffer: &readback,
                layout: wgpu::ImageDataLayout {
                    offset: 0,
                    bytes_per_row: Some(bytes_per_row),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        );
        self.queue.submit(std::iter::once(encoder.finish()));
        let slice = readback.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = tx.send(result);
        });
        self.device.poll(wgpu::Maintain::Wait);
        rx.recv().expect("map never completed").expect("map failed");
        let data = slice.get_mapped_range();
        let mut image = image::RgbaImage::new(width, height);
        for y in 0..height {
            let row = (y * bytes_per_row) as usize;
            for x in 0..width {
                let at = row + (x * 4) as usize;
                image.put_pixel(x, y, image::Rgba([data[at], data[at + 1], data[at + 2], 255]));
            }
        }
        drop(data);
        readback.unmap();
        image
    }
}

/// Where to stand: a lone tree near the middle of the scene, and three
/// cameras on it -- from above, from beside it, and at its foot.
fn views(world: &World) -> Vec<(&'static str, Vec3, Vec3)> {
    let middle = world.size / 2;
    let lone: Vec<(i32, i32, i32)> = world
        .trunks
        .iter()
        .copied()
        .filter(|&(x, _, z)| {
            world.trunks.iter().all(|&(ox, _, oz)| (ox, oz) == (x, z) || (ox - x).abs().max((oz - z).abs()) > 14)
        })
        .collect();
    let pool = if lone.is_empty() { &world.trunks } else { &lone };
    let &(tx, th, tz) = pool
        .iter()
        .min_by_key(|(x, _, z)| (x - middle).pow(2) + (z - middle).pow(2))
        .expect("the scene has a tree");
    println!("photographing the tree at scene ({tx},{th},{tz})");
    let base = Vec3::new(tx as f32 + 0.5, th as f32 + 1.0, tz as f32 + 0.5);
    let eye_at = |x: i32, z: i32, up: f32| {
        Vec3::new(x as f32 + 0.5, world.ground(x, z).max(th) as f32 + up, z as f32 + 0.5)
    };
    vec![
        ("from_above", eye_at(tx - 22, tz - 26, 34.0), base),
        ("beside_the_tree", eye_at(tx + 2, tz - 19, 4.6), base + Vec3::new(0.0, 3.5, 0.0)),
        ("at_its_foot", eye_at(tx + 4, tz - 5, 2.62), base + Vec3::new(-1.0, -0.5, 1.0)),
        ("across_the_plain", eye_at(tx - 6, tz - 60, 6.0), base + Vec3::new(0.0, 0.0, 30.0)),
    ]
}

#[test]
#[ignore = "a tool: needs a GPU; writes pictures of the shadows to GPU_REPRO_DIR"]
fn what_the_shadows_look_like() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let world = build_world(device, queue);
    let rig = Rig::new(device, queue, &world, 1280, 720, 4, crate::engine::shadow::RADIUS, crate::engine::lighting::Quality::Simple);
    // Sunrise (the sun five degrees up, shadows fading in and very
    // long), morning, noon, evening -- each drawn twice, with the
    // setting off and on, and what the shadow took written beside
    // them.
    //
    // **The difference is the evidence, not the pictures.** A low
    // sun lights flat ground only a little more than the floor a
    // shadow takes it to, so a morning picture with shadows looks
    // merely a touch dimmer, and acne -- a speckle over lit ground
    // that no caster explains -- hides in that dimness. In the
    // difference it is a pattern on black. And nothing may come out
    // *lighter*: a shadow only ever takes light away.
    let times = [("1_sunrise", 0.265), ("2_morning", 0.31), ("3_noon", 0.5), ("4_evening", 0.69)];
    let mut brightened = Vec::new();
    for (view, eye, at) in views(&world) {
        for (when, t) in times {
            rig.frame(Mode::Off, eye, at, t);
            let off = rig.read();
            let draws = rig.frame(Mode::On, eye, at, t);
            let on = rig.read();
            let luma = |p: &image::Rgba<u8>| (u32::from(p[0]) * 3 + u32::from(p[1]) * 6 + u32::from(p[2])) / 10;
            let mut taken = image::GrayImage::new(on.width(), on.height());
            let (mut darker, mut lighter, mut deepest) = (0usize, 0usize, 0u32);
            for (x, y, lit) in on.enumerate_pixels() {
                let (plain, shaded) = (luma(off.get_pixel(x, y)), luma(lit));
                let drop = plain.saturating_sub(shaded);
                darker += usize::from(drop > 6);
                lighter += usize::from(shaded > plain + 1);
                deepest = deepest.max(drop);
                taken.put_pixel(x, y, image::Luma([(drop * 6).min(255) as u8]));
            }
            off.save(format!("{out}/shadows_{view}_{when}_off.png")).expect("write png");
            on.save(format!("{out}/shadows_{view}_{when}_on.png")).expect("write png");
            taken.save(format!("{out}/shadows_{view}_{when}_taken.png")).expect("write png");
            println!(
                "{view} {when}: shadow pass {draws:?} draws; {darker} pixels darker by more \
                 than 6 levels (deepest {deepest}), {lighter} lighter"
            );
            if lighter > 0 {
                brightened.push(format!("{view} {when}: {lighter}"));
            }
        }
    }
    assert!(brightened.is_empty(), "a shadow made pixels lighter: {brightened:?}");
}

/// **A quarry at the settings the report came from**, photographed
/// with the shadows off, at the Soft step and at the Hard one.
///
/// ```text
/// GPU_REPRO_DIR=C:/Users/Admin/Downloads/flatcraft/shots/quarry \
///     cargo test -p primitive_client --lib \
///     what_a_quarry_wall_looks_like -- --ignored --nocapture
/// ```
///
/// The report was "что с тенями": big stone faces cut corner to corner
/// by a hard line, one half of the face about a sixth brighter than
/// the other in the frame and a third brighter in light, and a saw of
/// little triangles down the column of faces beside it.
///
/// **Three seats and four hours at the reporter's own settings**, and
/// the settings are the point of this tool: High lighting, anisotropy
/// sixteen, and a shadow radius of 192 rather than the constant's 96.
/// The lighting step is a different *shader* (`LIGHTING`), and the
/// radius decides how big a texel of the shadow map is -- 0.19 of a
/// block at 192 against 0.09 at 96 -- which is the whole difference
/// between a shadow edge that reads as a line and one that reads as a
/// staircase. `what_the_shadows_look_like` stays at the defaults
/// because its measurements were taken there.
///
/// **Off, Soft and Hard, because the three tell each other apart.**
/// Anything the shadowless frame has is not the shadows. What Soft and
/// Hard disagree about is only the edge: Hard reads one texel and
/// compares it itself, so its edges are razor and stepped along the
/// map's grid, while Soft spreads them over a texel or two
/// (`sunlit_share`). A report whose edges cross in one pixel is a
/// report about Hard, whatever the settings file says today.
///
/// **What this ruled out.** The first three guesses about the wedges
/// were the merge, the triangulation and the blocks' own shade, and
/// none of them survives: see `mesh::one_face_one_word` for the two
/// that are now tests, and the block shade is present with the same
/// amplitude on both sides of the line (a few levels of 255 against a
/// step of eighteen), so `PRIMITIVE_OPT_BLOCK_SHADE=0` takes the
/// chequer away and leaves the wedge exactly where it was.
#[test]
#[ignore = "a tool: needs a GPU; photographs a quarry wall to GPU_REPRO_DIR"]
fn what_a_quarry_wall_looks_like() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let world = build_quarry(device, queue);
    // High, and sixteen samples of anisotropy above: the report's own
    // settings file. See `build_quarry`.
    let rig =
        Rig::new(device, queue, &world, 1280, 720, 4, 192.0, crate::engine::lighting::Quality::High);
    let middle = world.size / 2;
    let floor = world.ground(middle, middle);
    println!("quarry floor at y {floor}, plain at {}", world.ground(middle, 4));
    let at = |x: f32, y: f32, z: f32| Vec3::new(x, y, z);
    let m = middle as f32;
    let top = QUARRY_TOP as f32;
    // Standing on a bench looking along it into the cut, which is the
    // report's own seat: a wide stone face filling the lower half of
    // the frame, seen *along* rather than square on, with the benches
    // beyond it. Then the same working from above, and from the floor.
    let seats = [
        ("bench", at(m + 13.5, top - 4.0 + 1.62, m + 13.5), at(m - 2.0, top - 7.0, m - 2.0)),
        ("along", at(m + 19.5, top - 2.0 + 1.62, m + 1.5), at(m - 6.0, top - 6.0, m + 4.0)),
        ("floor", at(m + 2.5, top - 8.0 + 1.62, m + 2.5), at(m + 16.0, top - 2.0, m + 16.0)),
        // Standing on the plain a dozen blocks down-sun of the wall,
        // looking along its shadow. See the wall in `build_quarry`.
        ("wall", at(m + 24.5, top + 16.0, m + 34.5), at(m + 24.0, top + 1.0, m + 4.0)),
    ];
    for (name, eye, look) in seats {
        for (when, t) in
            [("2_morning", 0.36f32), ("3_midmorning", 0.41), ("4_noon", 0.5), ("5_afternoon", 0.60)]
        {
            rig.frame(Mode::Off, eye, look, t);
            let off = rig.read();
            rig.frame(Mode::On, eye, look, t);
            let on = rig.read();
            rig.frame(Mode::Sharp, eye, look, t);
            let sharp = rig.read();
            off.save(format!("{out}/quarry_{name}_{when}_off.png")).expect("write png");
            on.save(format!("{out}/quarry_{name}_{when}_soft.png")).expect("write png");
            sharp.save(format!("{out}/quarry_{name}_{when}_hard.png")).expect("write png");
            println!(
                "{name} {when}: hard steps off {} soft {} hard {}",
                hard_steps(&off),
                hard_steps(&on),
                hard_steps(&sharp)
            );
        }
    }
}

/// **What the three shadow steps cost**, in the quarry the report came
/// from, at the reporter's own settings.
///
/// ```text
/// cargo test -p primitive_client --release --lib \
///     what_the_shadow_steps_cost -- --ignored --nocapture
/// ```
///
/// Off, Soft and Hard, interleaved in rounds so that whatever the
/// card's temperature or the driver's mood does over the run, it does
/// to all three. Each frame is timed from the first command recorded
/// to the GPU reporting everything submitted done, which is CPU
/// recording plus GPU work plus the driver between them -- an upper
/// bound on the GPU's share and the same bound for all three.
///
/// **Offscreen and not through a window**, which is the whole reason
/// this exists beside `PRIMITIVE_BENCH`: on a machine with anything
/// else running, a windowed run of the same world came out at 4.6 ms
/// of solid pass one time and 26 ms the next, because the compositor
/// decides how often a window that is not in front gets to draw. Here
/// nothing is presented and nothing is composited.
///
/// The number this is for: **Hard is one lookup into the map and Soft
/// is eight** (`sunlit_share`), and Hard is the step a weak machine
/// and a phone are given. If the two ever measure the same, the row
/// has one value too many.
#[test]
#[ignore = "a tool: needs a GPU; times the quarry at the three shadow steps"]
fn what_the_shadow_steps_cost() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let world = build_quarry(device, queue);
    let rig =
        Rig::new(device, queue, &world, 1920, 1080, 4, 192.0, crate::engine::lighting::Quality::High);
    let middle = world.size / 2;
    let top = QUARRY_TOP as f32;
    let m = middle as f32;
    // A seat in the working, looking along a bench into the cut: wide
    // stone faces, drops at their edges and the pillar's shadow across
    // them -- as many shadowed fragments as the scene has.
    let eye = Vec3::new(m + 19.5, top - 2.0 + 1.62, m + 1.5);
    let look = Vec3::new(m - 6.0, top - 6.0, m + 4.0);
    let t = 0.64f32;
    let modes = [Mode::Off, Mode::On, Mode::Sharp];
    for mode in modes {
        for _ in 0..20 {
            rig.frame(mode, eye, look, t);
            device.poll(wgpu::Maintain::Wait);
        }
    }
    let (rounds, frames) = (8, 30);
    let mut samples: Vec<Vec<f64>> = vec![Vec::new(); modes.len()];
    for _ in 0..rounds {
        for (i, mode) in modes.iter().enumerate() {
            for _ in 0..frames {
                let started = std::time::Instant::now();
                rig.frame(*mode, eye, look, t);
                device.poll(wgpu::Maintain::Wait);
                samples[i].push(started.elapsed().as_secs_f64() * 1000.0);
            }
        }
    }
    let mut medians = Vec::new();
    for (mode, times) in modes.iter().zip(samples.iter_mut()) {
        times.sort_by(f64::total_cmp);
        let median = times[times.len() / 2];
        medians.push(median);
        println!(
            "{mode:?}: {median:.3} ms (p10 {:.3}, p90 {:.3})",
            times[times.len() / 10],
            times[times.len() * 9 / 10]
        );
    }
    println!(
        "the shadows cost {:.3} ms at Soft and {:.3} at Hard over no shadows at all",
        medians[1] - medians[0],
        medians[2] - medians[0]
    );
}

/// **A shadow has an edge; it does not have a step.**
///
/// The report was "что с тенями": a quarry's own benches throwing
/// shadows across wide stone faces, and at the Hard step those came
/// out as a razor with a staircase along it -- measured on the pillar
/// of `build_quarry`, the side of its shadow crossed from full light
/// to full shade in **0.3 of a pixel**, a third of the light gone with
/// no pixel in between. A face cut corner to corner by a line like
/// that does not read as a shadow. It reads as the face being broken,
/// which is what the player said.
///
/// **Across the beam, because along it is the easy case.** The far end
/// of a shadow is cast by a caster's top edge, which in a world of
/// blocks lies along x or z -- and the map is laid out in the world's
/// own x and z (`shadow::LightView::around`), so that end is a line of
/// whole texels and comes out well however it is read. The *sides* of
/// a shadow point wherever the sun does and cross the map's grid at an
/// angle. Measuring the wrong one of the two was what made this look
/// fine for a fortnight.
///
/// **And it may not become a second Soft.** Hard is the step a weak
/// machine and a phone are given; it is one lookup against Soft's
/// eight, and if its edge were as wide as Soft's there would be no
/// reason for the row to have three values instead of two. So both
/// ends are asserted: wider than a pixel, and a good deal narrower
/// than Soft over the same seat.
#[test]
fn a_hard_shadow_has_an_edge_and_not_a_step() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let world = build_quarry(device, queue);
    let rig =
        Rig::new(device, queue, &world, 1280, 720, 4, 192.0, crate::engine::lighting::Quality::High);
    // An hour where the sun is high enough to cast across open ground
    // and low enough that the shadow is not under its own caster.
    let (hard, soft, scale) =
        rig.shadow_across(&world, 0.64, std::env::var("GPU_REPRO_DIR").ok().as_deref()).expect("the pillar throws a shadow at this hour");
    println!("the pillar's shadow crosses in {hard:.1} px hard, {soft:.1} px soft ({scale:.0} px a block)");
    assert!(
        hard > 1.0,
        "the Hard step's shadow edge crosses in {hard:.2} pixels -- that is a step, \
         not an edge, and it is the wedge of \"что с тенями\""
    );
    assert!(
        hard < soft * 0.5,
        "the Hard step's edge ({hard:.1} px) is no longer sharper than Soft's \
         ({soft:.1} px); Hard is one lookup against eight and has to look like it"
    );
}

/// **Where the sun's shadow actually lands, in blocks**, against
/// where the geometry says it must.
///
/// ```text
/// GPU_REPRO_DIR=C:/Users/Admin/Downloads/flatcraft/shots/quarry \
///     cargo test -p primitive_client --lib \
///     where_a_walls_shadow_lands -- --ignored --nocapture
/// ```
///
/// **Smoothing an edge that is in the wrong place is decoration.** A
/// shadow map has two ways of putting one somewhere it does not
/// belong: a depth bias large enough to lift the shadow off its own
/// caster ("peter-panning"), and a normal offset that walks the lookup
/// point sideways. Both show as a shadow that is shorter or longer
/// than the caster's own reach, and neither is visible by eye on a
/// picture of a quarry -- it has to be measured against a number.
///
/// The number is easy here because `build_quarry` stands one straight
/// wall on an unbroken plain: five blocks tall, one thick. The far
/// edge of its shadow is the shadow of its top face, and that is a
/// line anyone can work out -- every corner of the top face slid along
/// the beam until it meets the plain.
///
/// Marched along the beam's own horizontal direction, sampling the
/// frame at the pixel each world point projects to, so what comes out
/// is in blocks and not in pixels and does not depend on where the
/// camera stood.
#[test]
#[ignore = "a tool: needs a GPU; says in blocks where a wall's shadow lands"]
fn where_a_walls_shadow_lands() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let shots = std::env::var("GPU_REPRO_DIR").ok();
    let world = build_quarry(device, queue);
    let rig =
        Rig::new(device, queue, &world, 1280, 720, 4, 192.0, crate::engine::lighting::Quality::High);
    for (when, t) in [
        ("morning", 0.36f32),
        ("midmorning", 0.41),
        ("late_morning", 0.45),
        ("early_afternoon", 0.56),
        ("afternoon", 0.60),
        ("evening", 0.64),
    ] {
        let Some(got) = rig.shadow_reach(&world, t) else {
            println!("{when}: the sun throws nothing measurable here");
            continue;
        };
        println!(
            "{when}: the wall's shadow runs {:.2}..{:.2} blocks ({:.0} px a block)",
            got.near, got.far, got.px_per_block
        );
        println!(
            "  hard: begins {:+.3}, ends {:+.3} blocks off, far edge crosses in {:.1} px",
            got.hard_near, got.hard_far, got.hard_px
        );
        println!(
            "  soft: begins {:+.3}, ends {:+.3} blocks off, far edge crosses in {:.1} px",
            got.soft_near, got.soft_far, got.soft_px
        );
        if let Some((hard, soft, scale)) = rig.shadow_across(&world, t, shots.as_deref()) {
            println!(
                "  the pillar's shadow, across the beam ({scale:.0} px a block): \
                 hard crosses in {hard:.1} px, soft in {soft:.1} px"
            );
        }
    }
}

/// How many pixels of a frame are the bright side of a hard step: a
/// jump of more than a tenth against the pixel to the left and the
/// same jump again against the one above. A block's own mottle is a
/// few per cent and a texture's own pixels step along one axis at a
/// time, so what this counts is a corner of something, or a line that
/// crosses the pixel grid at an angle -- which is what a wedge is.
fn hard_steps(picture: &image::RgbaImage) -> usize {
    let luma =
        |p: &image::Rgba<u8>| (u32::from(p[0]) * 3 + u32::from(p[1]) * 6 + u32::from(p[2])) / 10;
    let mut count = 0;
    for y in 1..picture.height() {
        for x in 1..picture.width() {
            let here = luma(picture.get_pixel(x, y)) as i32;
            let left = luma(picture.get_pixel(x - 1, y)) as i32;
            let up = luma(picture.get_pixel(x, y - 1)) as i32;
            let step = |other: i32| (here - other).abs() * 10 > here.max(other);
            count += usize::from(step(left) && step(up));
        }
    }
    count
}

/// **What the setting costs, measured rather than argued.**
///
/// The same scene and the same camera through three frames: the shader
/// from before shadows existed (when `SHADOW_BEFORE_WGSL` names a copy
/// of it), this shader with the setting off, and the setting on.
/// Interleaved in rounds so that whatever the card's temperature or
/// the driver's mood does over the run, it does to all three.
///
/// Each frame is timed from the first command recorded to the GPU
/// reporting everything submitted done (`Maintain::Wait`), at
/// 1920x1080 with four samples -- the desktop default. That is CPU
/// recording plus GPU work plus the driver between them, which is an
/// upper bound on the GPU's share and the same bound for all three.
#[test]
#[ignore = "a tool: needs a GPU; times the frame with shadows before, off and on"]
fn what_the_shadows_cost() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let world = build_world(device, queue);
    let rig = Rig::new(device, queue, &world, 1920, 1080, 4, crate::engine::shadow::RADIUS, crate::engine::lighting::Quality::Simple);
    let mut modes = vec![Mode::Off, Mode::On];
    if rig.before.is_some() {
        modes.insert(0, Mode::Before);
    } else {
        println!("SHADOW_BEFORE_WGSL not set: timing off and on only");
    }
    let (rounds, frames) = (8, 40);
    for (view, eye, at) in views(&world) {
        for (when, t) in [("morning", 0.31f32), ("noon", 0.5)] {
            // Warm every pipeline and every buffer before the clock runs.
            for mode in &modes {
                for _ in 0..10 {
                    rig.frame(*mode, eye, at, t);
                    device.poll(wgpu::Maintain::Wait);
                }
            }
            let mut samples: Vec<Vec<f64>> = vec![Vec::new(); modes.len()];
            let mut draws = None;
            for _ in 0..rounds {
                for (i, mode) in modes.iter().enumerate() {
                    for _ in 0..frames {
                        let started = std::time::Instant::now();
                        let made = rig.frame(*mode, eye, at, t);
                        device.poll(wgpu::Maintain::Wait);
                        samples[i].push(started.elapsed().as_secs_f64() * 1000.0);
                        draws = draws.or(made);
                    }
                }
            }
            let line: Vec<String> = modes
                .iter()
                .zip(samples.iter_mut())
                .map(|(mode, times)| {
                    times.sort_by(f64::total_cmp);
                    let median = times[times.len() / 2];
                    let p90 = times[times.len() * 9 / 10];
                    format!("{mode:?} {median:.3} ms (p90 {p90:.3})")
                })
                .collect();
            println!("{view} {when}: {} | shadow pass {draws:?} draws", line.join(" | "));
        }
    }
}

/// **Leaf litter in the sun, with every plant casting** -- the report's
/// `plant_shadows = "all"`.
///
/// ```text
/// GPU_REPRO_DIR=C:/absolute/dir cargo test -p primitive_client --lib \
///     what_litter_casts_in_the_sun -- --ignored --nocapture
/// ```
///
/// Written for "опавшая листва иногда мерцает", to test the suspicion that
/// litter -- flush on the turf and drawn by the sprites' range -- went into
/// the sun's picture at the very depth of the face it lies on with every
/// plant casting, a caster coplanar with its receiver. The frame is taken
/// twice a sun's step apart (the picture is retaken at each step in the
/// game, `shadow::SUN_STEP`), and the pixels that change between the two
/// are the flicker; the same pair with the default row (the crowns only)
/// is the floor, what a step moves anyway.
///
/// **What it answered: no.** A field carpeted in litter, 1280x720, from a
/// standing eye and from twenty-four blocks up: All and Trees change the
/// same number of pixels in a step at every hour (1388 and 1388 at noon),
/// and All differs from Trees by 0 pixels at noon and by a few hundred in
/// the morning -- every one of them beside a bush or a flower, the plants'
/// own shadows, and none on the open litter. The leaf push keeps the litter
/// off itself; the suspicion is written down so nobody spends the
/// afternoon on it again.
#[test]
#[ignore = "a tool: needs a GPU; counts what leaf litter does to the shadows it lies in"]
fn what_litter_casts_in_the_sun() {
    use crate::engine::shadow::PlantShadows;
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let litter = primitive_shared::types::in_wood(primitive_shared::types::BLOCK_LEAF_LITTER, 1);
    let world = build_scene(device, queue, Some(&|_, _, _, ground, set| set(ground + 1, litter)), 16);
    let rig = Rig::new(device, queue, &world, 1280, 720, 4, 192.0, crate::engine::lighting::Quality::High);
    let middle = world.size / 2;
    let foot = Vec3::new(middle as f32 + 0.5, world.ground(middle, middle) as f32 + 1.0, middle as f32 + 0.5);
    let views = [
        ("standing", foot + Vec3::new(0.0, 1.62, 0.0), foot + Vec3::new(6.0, 0.0, 9.0)),
        ("from_above", foot + Vec3::new(-10.0, 24.0, -10.0), foot + Vec3::new(4.0, 0.0, 4.0)),
    ];
    // One step of the shadows' sun, as a share of the day.
    let step = 0.1 / 360.0;
    let differs = |a: &image::RgbaImage, b: &image::RgbaImage| {
        a.pixels().zip(b.pixels()).filter(|(p, q)| (0..3).any(|c| (i32::from(p[c]) - i32::from(q[c])).abs() > 6)).count()
    };
    for (view, eye, at) in views {
        for (when, t) in [("morning", 0.30), ("noon", 0.5), ("evening", 0.69)] {
            let mut line = format!("{view:>10} {when:>8}:");
            for plants in [PlantShadows::Trees, PlantShadows::All] {
                rig.plants.set(plants);
                rig.frame(Mode::On, eye, at, t);
                let a = rig.read();
                rig.frame(Mode::On, eye, at, t + step);
                let b = rig.read();
                line += &format!(" {plants:?}: {:>6} pixels change in a step;", differs(&a, &b));
                a.save(format!("{out}/litter_{view}_{when}_{plants:?}.png")).expect("write png");
            }
            rig.plants.set(PlantShadows::Trees);
            rig.frame(Mode::On, eye, at, t);
            let trees = rig.read();
            rig.plants.set(PlantShadows::All);
            rig.frame(Mode::On, eye, at, t);
            let all = rig.read();
            line += &format!(" All against Trees: {:>6}", differs(&trees, &all));
            println!("{line}");
        }
    }
    println!("pictures in {out}");
}

/// A depth picture read back, a float a texel.
fn read_depth(device: &wgpu::Device, queue: &wgpu::Queue, texture: &wgpu::Texture, side: u32) -> Vec<f32> {
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("spare readback"),
        size: u64::from(side) * u64::from(side) * 4,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        wgpu::ImageCopyTexture {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::DepthOnly,
        },
        wgpu::ImageCopyBuffer {
            buffer: &readback,
            layout: wgpu::ImageDataLayout { offset: 0, bytes_per_row: Some(side * 4), rows_per_image: Some(side) },
        },
        wgpu::Extent3d { width: side, height: side, depth_or_array_layers: 1 },
    );
    queue.submit(std::iter::once(encoder.finish()));
    let slice = readback.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |result| {
        let _ = tx.send(result);
    });
    device.poll(wgpu::Maintain::Wait);
    rx.recv().expect("map never completed").expect("map failed");
    let depths = bytemuck::cast_slice::<u8, f32>(&slice.get_mapped_range()).to_vec();
    readback.unmap();
    depths
}

/// **The next step taken in strips is the picture taken whole**, texel for
/// texel (`shadow::ShadowCache`, "The next step, taken ahead").
///
/// The same sun, the same centre, the same world: once into the picture in
/// one pass, as a step used to be taken, and once into the spare in its
/// eight strips over four submits -- the first in the same encoder as the
/// whole picture, as a frame that patches the picture and draws strips
/// does, so that the two sets of caster offsets are seen not to overwrite
/// each other. A depth test does not care in what order, or in how many
/// scissored passes, the same triangles arrive: the two must be equal to
/// the bit, or a spare swapped in would be a different shadow from the one
/// a whole retake would have drawn.
#[test]
fn the_next_step_taken_in_strips_is_the_picture_taken_whole() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let resolution = crate::engine::shadow::SPARE_FROM_RESOLUTION;
    if !crate::engine::shadow::spare_wanted(resolution) {
        println!("no spare at {resolution} here (PRIMITIVE_OPT_SUN_SPARE=0); nothing to compare");
        return;
    }
    // The generator's own ground with nothing dug: a carve that writes
    // nothing takes any dry land, where `build_world` asks for a savanna
    // the seed may no longer have -- and whatever grows there casts,
    // crowns and all.
    let world = build_scene(device, queue, Some(&|_, _, _, _, _| {}), 4);
    let rig = Rig::with_resolution(device, queue, &world, 64, 64, 1, 192.0, crate::engine::lighting::Quality::High, resolution);
    let origin = world.origin;
    let middle = world.size / 2;
    let eye = Vec3::new(middle as f32 + 0.5, world.ground(middle, middle) as f32 + 1.62, middle as f32 + 0.5);
    let eye_world = eye + origin;
    for time_of_day in [0.5f32, 0.36] {
        let sun = crate::engine::sky::Sky::new(time_of_day, 900.0).sun_direction();
        let light = LightView::new(sun, eye_world, origin, rig.radius, resolution, 1.0);
        let mut globals: Globals = bytemuck::Zeroable::zeroed();
        (globals.shadow_view_proj, globals.shadow_params, globals.shadow_bias) = light.globals(resolution);
        globals.texture_params = [world.textures.resolution as f32, 1.0, 0.0, 0.0];
        globals.render_origin = [origin.x, origin.y, origin.z, 0.0];
        queue.write_buffer(&rig.globals_buffer, 0, bytemuck::bytes_of(&globals));
        let pass = ShadowPass {
            queue,
            map: &rig.map,
            globals: &rig.globals_bind,
            textures: &rig.texture_bind,
            arena: &world.arena,
            zero_offset: &rig.zero_offset,
            multi_draw: device.features().contains(wgpu::Features::MULTI_DRAW_INDIRECT | wgpu::Features::INDIRECT_FIRST_INSTANCE),
            chunks: &world.chunks,
            mode: crate::engine::shadow::Mode::Soft,
            cast_leaves: true,
            plants: crate::engine::shadow::PlantShadows::All,
        };
        for first in (0..crate::engine::shadow::SPARE_PIECES).step_by(2) {
            let mut encoder = device.create_command_encoder(&Default::default());
            if first == 0 {
                pass.draw(&mut encoder, &light, eye_world, origin, None, None, None);
            }
            let strips: Vec<[f32; 4]> = (first..first + 2).map(crate::engine::shadow::spare_strip).collect();
            // The same camera, so the frame's globals serve for the spare's.
            pass.draw_spare(&mut encoder, &light, &rig.globals_bind, &strips, eye_world, origin, None);
            queue.submit(std::iter::once(encoder.finish()));
        }
        let (picture, spare) = rig.map.pictures();
        let whole = read_depth(device, queue, picture, resolution);
        let strips = read_depth(device, queue, spare.expect("a spare at this size"), resolution);
        let cast = whole.iter().filter(|depth| **depth < 1.0).count();
        let apart = whole.iter().zip(&strips).filter(|(a, b)| a.to_bits() != b.to_bits()).count();
        println!("at {time_of_day}: {cast} texels of {} hold a caster, {apart} differ", whole.len());
        depth_diagnostics(&whole, &strips);
        assert!(cast > whole.len() / 20, "at {time_of_day} the picture holds almost nothing ({cast} texels): the test proves nothing");
        assert_eq!(apart, 0, "at {time_of_day} the spare taken in strips differs from the whole picture in {apart} texels");
    }
}

/// **The next step's near picture taken in strips is the near picture
/// taken whole**, texel for texel (`shadow::ShadowCache`, "The near
/// picture, taken ahead") -- the test above, for the near picture.
///
/// The same near camera, narrowed from the same sun about the same eye:
/// once into the near picture in one pass, as the swap frame used to take
/// it, and once into the near spare in its eight strips over four submits,
/// the first in the same encoder as the whole picture -- a frame patches
/// the near picture and draws near strips, and their caster offsets must
/// not overwrite each other. The near casters are not the main ones (every
/// solid face, the lit ones pushed behind themselves), so the main test
/// passing says nothing about these.
#[test]
fn the_next_step_s_near_picture_taken_in_strips_is_the_one_taken_whole() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let resolution = crate::engine::shadow::SPARE_FROM_RESOLUTION;
    if !crate::engine::shadow::near_spare_wanted(resolution) {
        println!("no near spare at {resolution} here (PRIMITIVE_OPT_SUN_SPARE=0 or NEAR_SPARE=0); nothing to compare");
        return;
    }
    let world = build_scene(device, queue, Some(&|_, _, _, _, _| {}), 4);
    let rig = Rig::with_resolution(device, queue, &world, 64, 64, 1, 192.0, crate::engine::lighting::Quality::High, resolution);
    let origin = world.origin;
    let middle = world.size / 2;
    let eye = Vec3::new(middle as f32 + 0.5, world.ground(middle, middle) as f32 + 1.62, middle as f32 + 0.5);
    let eye_world = eye + origin;
    let side = crate::engine::shadow::near_resolution(resolution);
    for time_of_day in [0.5f32, 0.36] {
        let sun = crate::engine::sky::Sky::new(time_of_day, 900.0).sun_direction();
        let light = LightView::new(sun, eye_world, origin, rig.radius, resolution, 1.0);
        let near = crate::engine::shadow::NearCache::default().plan(&light, true, eye, resolution).expect("a near picture at this size");
        let mut globals: Globals = bytemuck::Zeroable::zeroed();
        (globals.shadow_view_proj, globals.shadow_params, globals.shadow_bias) = light.globals(resolution);
        globals.shadow_view_proj = near.view.view_proj.to_cols_array_2d();
        globals.weather[2] = crate::engine::shadow::leaf_shadow_uniform(near.view.texel, world.textures.resolution);
        globals.texture_params = [world.textures.resolution as f32, 1.0, 0.0, 0.0];
        globals.render_origin = [origin.x, origin.y, origin.z, 0.0];
        queue.write_buffer(&rig.globals_buffer, 0, bytemuck::bytes_of(&globals));
        let pass = ShadowPass {
            queue,
            map: &rig.map,
            globals: &rig.globals_bind,
            textures: &rig.texture_bind,
            arena: &world.arena,
            zero_offset: &rig.zero_offset,
            multi_draw: device.features().contains(wgpu::Features::MULTI_DRAW_INDIRECT | wgpu::Features::INDIRECT_FIRST_INSTANCE),
            chunks: &world.chunks,
            mode: crate::engine::shadow::Mode::Soft,
            cast_leaves: true,
            plants: crate::engine::shadow::PlantShadows::All,
        };
        for first in (0..crate::engine::shadow::SPARE_PIECES).step_by(2) {
            let mut encoder = device.create_command_encoder(&Default::default());
            if first == 0 {
                pass.draw_near(&mut encoder, &near.view, &rig.globals_bind, eye_world, origin, None, None, None);
            }
            let strips: Vec<[f32; 4]> = (first..first + 2).map(crate::engine::shadow::spare_strip).collect();
            pass.draw_near_spare(&mut encoder, &near.view, &rig.globals_bind, &strips, eye_world, origin, None);
            queue.submit(std::iter::once(encoder.finish()));
        }
        let (picture, spare) = rig.map.near_pictures();
        let whole = read_depth(device, queue, picture, side);
        let strips = read_depth(device, queue, spare.expect("a near spare at this size"), side);
        let cast = whole.iter().filter(|depth| **depth < 1.0).count();
        let apart = whole.iter().zip(&strips).filter(|(a, b)| a.to_bits() != b.to_bits()).count();
        println!("at {time_of_day}: {cast} near texels of {} hold a caster, {apart} differ", whole.len());
        depth_diagnostics(&whole, &strips);
        assert!(cast > whole.len() / 20, "at {time_of_day} the near picture holds almost nothing ({cast} texels): the test proves nothing");
        assert_eq!(apart, 0, "at {time_of_day} the near spare taken in strips differs from the whole near picture in {apart} texels");
    }
}

fn depth_diagnostics(whole: &[f32], strips: &[f32]) {
    let mut max_error = 0.0f32;
    let mut coverage = 0;
    for (&a, &b) in whole.iter().zip(strips) {
        max_error = max_error.max((a - b).abs());
        coverage += usize::from((a < 1.0) != (b < 1.0));
    }
    println!("shadow depth: {coverage} coverage mismatches, max delta {max_error}");
}

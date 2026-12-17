use super::*;
use crate::engine::mesh::Vertex;

thread_local! {
    /// The wind a tool photographs the plants in, or `None` for a still
    /// day (`engine::sway`). Per thread, because the tools draw side by
    /// side.
    pub(crate) static OFFSCREEN_BREEZE: std::cell::Cell<Option<crate::engine::sway::Breeze>> =
        const { std::cell::Cell::new(None) };
    /// The curve of the horizon a tool photographs, in blocks of drop
    /// per square block (`engine::curvature`), or nought for the flat
    /// picture every tool drew before. Per thread for the breeze's
    /// reason.
    pub(crate) static OFFSCREEN_CURVE: std::cell::Cell<f32> = const { std::cell::Cell::new(0.0) };
    /// Draw the sky and hand over the sun's colours, the sunset and the
    /// halo as the game does at `ClientSettings::lighting`, rather than at
    /// the Simple step every tool drew at before. Off unless a tool asks:
    /// the golden frames were taken at Simple and are held to it. The tool
    /// that sets it passes a terrain shader specialised for the same step
    /// (`water_repro::what_water_looks_like_from_its_bank`), because a dusk
    /// lake photographed without its sunset is a lake under a grey sky.
    pub(crate) static OFFSCREEN_LIT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// A device, or nothing on a machine with no GPU -- same shape as
/// `arena::gpu_tests`.
/// The one shared device. See `engine::test_gpu` for why every test
/// borrows the same one instead of making its own.
fn gpu() -> Option<&'static (wgpu::Device, wgpu::Queue)> {
    crate::engine::test_gpu()
}

/// Draws the loaded rack close up, through the real pipeline, into
/// PNGs for a person to look at.
///
/// ```text
/// GPU_REPRO_DIR=shots cargo test -p primitive_client --lib \
///     rack_through_the_real_shader -- --ignored --nocapture
/// ```
#[test]
#[ignore = "a tool: needs a GPU; draws the rack through the real shader"]
fn rack_through_the_real_shader() {
    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");

    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    // 16, which is the top of the settings slider, rather than the
    // default 4: a smeared-texture report came from a machine
    // running 16, and the whole point of this test is to run what
    // that machine runs.
    let textures =
        TextureManager::load(device, queue, assets, 16).expect("textures load");

    // Loaded and empty, because they are different pictures: a bare
    // frame has nothing between the bars, so its silhouette is all
    // ends and joints -- exactly where an unlucky number shows.
    let faced = primitive_shared::types::faced(
        primitive_shared::types::BLOCK_DRYING_RACK,
        primitive_shared::types::Facing::South,
    );
    let build = |block| {
        let (mut v, mut i) = (Vec::new(), Vec::new());
        crate::engine::mesh::rack_block(
            [0.0, 0.0, 0.0],
            block,
            crate::engine::mesh::RackColumns::Lone,
            &textures.face_layers(),
            0xFF,
            &mut v,
            &mut i,
        );
        (v, i)
    };
    let loaded = build(primitive_shared::types::rack_with_hide(faced, true));
    let empty = build(faced);

    // The frame, split into the boxes it is made of, so a picture
    // can name the culprit instead of merely showing one. A quad
    // belongs to an upright if it lives in the outer twelfth at
    // either end; everything else is a crossbar.
    // By the quad's own centre, not by where its corners land: a
    // crossbar's corners sit at x 3.5 and 12.5, which are exactly
    // the uprights' inner faces, so a corner test calls every bar
    // an upright and the split says nothing.
    let split = |source: &(Vec<Vertex>, Vec<u32>), want: fn(f32) -> bool| {
        let (mut v, mut i) = (Vec::new(), Vec::new());
        for quad in source.0.chunks_exact(4) {
            let centre =
                quad.iter().map(|q| q.position[0] * 16.0).sum::<f32>() / 4.0;
            if !want(centre) {
                continue;
            }
            let base = v.len() as u32;
            v.extend_from_slice(quad);
            i.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
        (v, i)
    };
    let poles = split(&empty, |c| !(3.5 - 1e-3..=12.5 + 1e-3).contains(&c));
    let bars = split(&empty, |c| (3.5 - 1e-3..=12.5 + 1e-3).contains(&c));
    // One box on its own: if a lone upright grows a blade, the box
    // emitter is what is broken and nothing else needs looking at.
    let one_pole = split(&empty, |c| c < 3.5 - 1e-3);

    // **By emission order, which is exact.** Coordinate filters keep
    // mixing the boxes up -- a crossbar's end face and the upright's
    // inner face are the same rectangle in space -- and a split that
    // lies sends the search off after the wrong box. `rack_block`
    // emits the two uprights, then the two bars, then the skin, six
    // quads each, in that order.
    let quads = |source: &(Vec<Vertex>, Vec<u32>), from: usize, to: usize| {
        let (mut v, mut i) = (Vec::new(), Vec::new());
        for quad in source.0.chunks_exact(4).take(to).skip(from) {
            let base = v.len() as u32;
            v.extend_from_slice(quad);
            i.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
        (v, i)
    };
    let box_bottom_bar = quads(&empty, 12, 18);
    let box_top_bar = quads(&empty, 18, 24);


    // Four seats: at arm's length and a few paces back for the
    // loaded one, and -- for the bare frame -- the unflattering
    // back-quarter view a player walking round their camp gets.
    for (name, (vertices, indices), eye) in [
        ("gpu_rack_near", &loaded, Vec3::new(0.5, 0.7, 1.35)),
        ("gpu_rack_far", &loaded, Vec3::new(2.3, 1.9, 2.6)),
        ("gpu_rack_empty_back", &empty, Vec3::new(-1.0, 1.4, -1.1)),
        ("gpu_rack_empty_front", &empty, Vec3::new(0.7, 0.9, 1.9)),
        // The seat a fins-at-the-pole-tops report came from: close
        // behind the frame's shoulder, eye at standing height.
        ("gpu_rack_empty_close", &empty, Vec3::new(-0.5, 1.1, -0.35)),
        // The same seat as `gpu_rack_near`, without the skin: two
        // pictures that differ only by the hide say at once which
        // half of the model an artefact belongs to.
        ("gpu_rack_near_empty", &empty, Vec3::new(0.5, 0.7, 1.35)),
        ("gpu_rack_poles_only", &poles, Vec3::new(0.5, 0.7, 1.35)),
        ("gpu_rack_bars_only", &bars, Vec3::new(0.5, 0.7, 1.35)),
        ("gpu_rack_one_pole", &one_pole, Vec3::new(0.5, 0.7, 1.35)),
        ("gpu_rack_box_bottom_bar", &box_bottom_bar, Vec3::new(0.5, 0.7, 1.35)),
        ("gpu_rack_box_top_bar", &box_top_bar, Vec3::new(0.5, 0.7, 1.35)),
    ] {
        let png = draw_at(device, queue, &textures, vertices, indices, eye, Vec3::new(0.5, 0.55, 0.5));
        png.save(format!("{out}/{name}.png")).expect("write png");
    }

    // A second scene, through the *chunk mesher* rather than the
    // model emitter: a campfire on grass, seen from a pace away --
    // the exact frame a smeared-side report came with. The blocks
    // that are not full height are where the cube path's texture
    // mapping has to earn its keep.
    {
        use crate::logic::chunk_manager::ChunkManager;
        use primitive_shared::lighting::LightMap;
        use primitive_shared::types::{
            Chunk, ChunkPos, BLOCK_AIR, BLOCK_CAMPFIRE, BLOCK_GRASS, CHUNK_SIZE_X,
            CHUNK_SIZE_Z, CHUNK_VOLUME,
        };

        let pos = ChunkPos::new(0, 0);
        let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
        for z in 0..CHUNK_SIZE_Z {
            for x in 0..CHUNK_SIZE_X {
                blocks[Chunk::index(x, 0, z)] = BLOCK_GRASS;
            }
        }
        blocks[Chunk::index(8, 1, 8)] = BLOCK_CAMPFIRE;
        // A rack beside it, through the same mesher: the model
        // emitter alone once drew a clean frame while the game grew
        // fins, and the difference could only live in the mesher's
        // integration -- so the repro has to walk the same road.
        blocks[Chunk::index(4, 1, 8)] = primitive_shared::types::faced(
            primitive_shared::types::BLOCK_DRYING_RACK,
            primitive_shared::types::Facing::South,
        );
        let mut chunks = ChunkManager::new(4);
        chunks.insert(Chunk { pos, blocks });
        let mut light = LightMap::new();
        light.load_chunk(&chunks, pos);
        let mut cache = crate::engine::mesh::Neighbourhood::default();
        cache.fill(pos, &chunks, &light);
        let mut mesh = crate::engine::mesh::MeshBuffers::default();
        crate::engine::mesh::build_mesh(
            pos,
            &cache,
            &textures.face_layers(),
            &primitive_shared::worldgen::WorldGen::new(0),
            &mut mesh,
        );
        // Two distances, and the second is the trap: close up the
        // side's rows are still magnified and the shader snaps them
        // crisp, while from a few paces the squeezed axis drops
        // into minification, the whole face takes the filtered
        // path, and the still-magnified axis smears.
        for (name, eye) in [
            ("gpu_campfire_near", Vec3::new(9.6, 2.0, 10.1)),
            ("gpu_campfire_mid", Vec3::new(11.2, 2.6, 11.4)),
            // The meshed rack from four seats round it: a legit
            // face changes silhouette with the orbit, a stitched-on
            // sail jumps.
            ("gpu_meshed_rack", Vec3::new(3.6, 2.6, 7.4)),
            ("gpu_meshed_rack_b", Vec3::new(6.0, 2.4, 7.2)),
            ("gpu_meshed_rack_c", Vec3::new(6.1, 2.2, 9.9)),
            ("gpu_meshed_rack_d", Vec3::new(3.0, 2.3, 9.8)),
        ] {
            let at = if name.starts_with("gpu_meshed_rack") {
                Vec3::new(4.5, 1.6, 8.5)
            } else {
                Vec3::new(8.5, 1.2, 8.5)
            };
            let png = draw_at(
                device,
                queue,
                &textures,
                &mesh.vertices,
                &mesh.indices,
                eye,
                at,
            );
            png.save(format!("{out}/{name}.png")).expect("write png");
        }
    }

    // **A field of open grass, from standing height.** The scene a
    // phone photograph of dark bands across a meadow came from, and
    // the one place a tiling fault shows at full size: merging
    // needs the four corners of a face to agree about light, and
    // flat open ground under an unobstructed sky is where they
    // always do -- so a bare field is the most merged surface in
    // the game and every rectangle on it is many blocks across.
    {
        use crate::logic::chunk_manager::ChunkManager;
        use primitive_shared::lighting::LightMap;
        use primitive_shared::types::{
            Chunk, ChunkPos, BLOCK_AIR, BLOCK_GRASS, CHUNK_SIZE_X, CHUNK_SIZE_Z, CHUNK_VOLUME,
        };

        let pos = ChunkPos::new(0, 0);
        let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
        for z in 0..CHUNK_SIZE_Z {
            for x in 0..CHUNK_SIZE_X {
                blocks[Chunk::index(x, 0, z)] = BLOCK_GRASS;
            }
        }
        let mut chunks = ChunkManager::new(4);
        chunks.insert(Chunk { pos, blocks });
        let mut light = LightMap::new();
        light.load_chunk(&chunks, pos);
        let mut cache = crate::engine::mesh::Neighbourhood::default();
        cache.fill(pos, &chunks, &light);
        let mut mesh = crate::engine::mesh::MeshBuffers::default();
        crate::engine::mesh::build_mesh(
            pos,
            &cache,
            &textures.face_layers(),
            &primitive_shared::worldgen::WorldGen::new(0),
            &mut mesh,
        );
        // Eye height and a shallow angle first, because that is
        // where the player stands; then straight down, because a
        // fault welded to the *rectangle* keeps its shape when the
        // camera stops being able to blame perspective for it.
        for (name, eye, at) in [
            (
                "gpu_plains_standing",
                Vec3::new(0.9, 1.62, 0.9),
                Vec3::new(14.0, 0.9, 14.0),
            ),
            (
                "gpu_plains_above",
                Vec3::new(8.5, 7.0, 14.5),
                Vec3::new(8.5, 1.0, 8.0),
            ),
        ] {
            let png = draw_at(
                device,
                queue,
                &textures,
                &mesh.vertices,
                &mesh.indices,
                eye,
                at,
            );
            png.save(format!("{out}/{name}.png")).expect("write png");
        }
    }

    // **A cliff forty blocks tall.** The other half of the tiling
    // question, and the half no seed produces: a chunk is sixteen
    // cells across but sixty-four high, so only the four sideways
    // face directions can grow a rectangle longer than a texture
    // coordinate can name. The wall of a cliff standing in open air
    // is lit the same all the way up, which is exactly what lets
    // one rectangle try to cover forty cells of it. See `MAX_RUN`.
    {
        use crate::logic::chunk_manager::ChunkManager;
        use primitive_shared::lighting::LightMap;
        use primitive_shared::types::{
            Chunk, ChunkPos, BLOCK_AIR, BLOCK_STONE, CHUNK_SIZE_Z, CHUNK_VOLUME,
        };

        let pos = ChunkPos::new(0, 0);
        let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
        for z in 0..CHUNK_SIZE_Z {
            for x in 0..8 {
                for y in 0..40 {
                    blocks[Chunk::index(x, y, z)] = BLOCK_STONE;
                }
            }
            for x in 8..16 {
                blocks[Chunk::index(x, 0, z)] = BLOCK_STONE;
            }
        }
        let mut chunks = ChunkManager::new(4);
        chunks.insert(Chunk { pos, blocks });
        let mut light = LightMap::new();
        light.load_chunk(&chunks, pos);
        let mut cache = crate::engine::mesh::Neighbourhood::default();
        cache.fill(pos, &chunks, &light);
        let mut mesh = crate::engine::mesh::MeshBuffers::default();
        crate::engine::mesh::build_mesh(
            pos,
            &cache,
            &textures.face_layers(),
            &primitive_shared::worldgen::WorldGen::new(0),
            &mut mesh,
        );
        for (name, eye, at) in [
            (
                "gpu_cliff_square_on",
                Vec3::new(15.5, 20.0, 8.5),
                Vec3::new(8.0, 20.0, 8.5),
            ),
            (
                "gpu_cliff_raking",
                Vec3::new(14.0, 4.0, 15.0),
                Vec3::new(8.2, 16.0, 1.0),
            ),
        ] {
            let png = draw_at(
                device,
                queue,
                &textures,
                &mesh.vertices,
                &mesh.indices,
                eye,
                at,
            );
            png.save(format!("{out}/{name}.png")).expect("write png");
        }
    }
    // **The animals, turned four ways.** An animal is drawn through
    // the terrain format and the actor pipeline, which culls back
    // faces just as the chunk pipeline does -- so the same two
    // faults that broke the drying rack can break a boar, and a
    // creature that is always on screen and always moving is where
    // they would cost most. Four yaws, one camera: if the shading
    // does not change as the animal turns, its faces are carrying
    // the wrong normals.
    for (index, yaw) in [0.0f32, std::f32::consts::FRAC_PI_2, std::f32::consts::PI,
                         -std::f32::consts::FRAC_PI_2]
        .into_iter()
        .enumerate()
    {
        let (mut v, mut i) = (Vec::new(), Vec::new());
        crate::logic::animal_model::build(
            primitive_shared::animals::Species::Boar,
            Vec3::new(0.5, 0.5, 0.5),
            yaw,
            crate::logic::animal_model::Motion::default(),
            &textures.face_layers(),
            (15, 0),
            &mut v,
            &mut i,
        );
        let png = draw_at(
            device,
            queue,
            &textures,
            &v,
            &i,
            Vec3::new(2.4, 1.5, 2.4),
            Vec3::new(0.5, 0.45, 0.5),
        );
        png.save(format!("{out}/gpu_boar_yaw{index}.png")).expect("write png");
    }

    // **A mine, drawn against a colour no rock is.** The second
    // report: white specks underground, in the dark and near a
    // light. Specks are what a *hole* in the mesh looks like -- the
    // sky is drawn behind the terrain, and a crack a pixel wide
    // between two quads that ought to share an edge lets it
    // through. Merging is exactly what creates cracks of that kind:
    // where a rectangle several cells long meets several single
    // faces, the small faces' corners land in the middle of the big
    // one's edge, and a corner that no neighbouring quad has a
    // vertex for is a T-junction the rasteriser is free to round
    // either way.
    //
    // A glowstone in the corridor is not decoration. It puts a
    // light gradient on the walls, so the cells near it are lit
    // unevenly and stay single faces while the dark stretch beyond
    // merges -- which is the boundary a T-junction lives on, and
    // the reason the report is about mines rather than meadows.
    {
        use crate::logic::chunk_manager::ChunkManager;
        use primitive_shared::lighting::LightMap;
        use primitive_shared::types::{
            Chunk, ChunkPos, BLOCK_AIR, BLOCK_GLOWSTONE, BLOCK_STONE, CHUNK_SIZE_X,
            CHUNK_SIZE_Y, CHUNK_SIZE_Z, CHUNK_VOLUME,
        };

        let pos = ChunkPos::new(0, 0);
        let mut blocks = vec![BLOCK_STONE; CHUNK_VOLUME];
        for x in 1..CHUNK_SIZE_X - 1 {
            for y in 1..4 {
                for z in 7..10 {
                    blocks[Chunk::index(x, y, z)] = BLOCK_AIR;
                }
            }
        }
        // ...and a side gallery, so the corridor's walls are broken
        // by an opening: the plane of a wall with a hole in it is
        // where a big rectangle and small faces have to meet.
        for z in 1..7 {
            for y in 1..3 {
                blocks[Chunk::index(9, y, z)] = BLOCK_AIR;
                blocks[Chunk::index(10, y, z)] = BLOCK_AIR;
            }
        }
        blocks[Chunk::index(12, 1, 8)] = BLOCK_GLOWSTONE;
        // The sky over the mine, so the shaft is not open to it.
        for z in 0..CHUNK_SIZE_Z {
            for x in 0..CHUNK_SIZE_X {
                for y in 8..CHUNK_SIZE_Y {
                    blocks[Chunk::index(x, y, z)] = BLOCK_AIR;
                }
            }
        }
        let mut chunks = ChunkManager::new(4);
        chunks.insert(Chunk { pos, blocks });
        let mut light = LightMap::new();
        light.load_chunk(&chunks, pos);
        let mut cache = crate::engine::mesh::Neighbourhood::default();
        cache.fill(pos, &chunks, &light);
        let mut mesh = crate::engine::mesh::MeshBuffers::default();
        crate::engine::mesh::build_mesh(
            pos,
            &cache,
            &textures.face_layers(),
            &primitive_shared::worldgen::WorldGen::new(0),
            &mut mesh,
        );
        for (name, eye, at) in [
            (
                "gpu_mine_corridor",
                Vec3::new(2.5, 2.0, 8.5),
                Vec3::new(14.0, 1.9, 8.5),
            ),
            (
                "gpu_mine_junction",
                Vec3::new(4.0, 2.2, 8.5),
                Vec3::new(9.5, 1.6, 4.0),
            ),
        ] {
            // Magenta, and nothing in the game is magenta: every
            // pixel of it in the finished picture is a pixel the
            // terrain failed to cover.
            let png = draw_over(
                device,
                queue,
                &textures,
                &mesh.vertices,
                &mesh.indices,
                eye,
                at,
                wgpu::Color { r: 1.0, g: 0.0, b: 1.0, a: 1.0 },
            );
            png.save(format!("{out}/{name}.png")).expect("write png");
        }
    }

    println!("wrote the GPU repro to {out}");
}

/// **A wood, a meadow and a wall of leaves, from close up and from
/// far off, through the cutout pipeline.**
///
/// ```text
/// GPU_REPRO_DIR=shots cargo test -p primitive_client --lib \
///     a_canopy_and_a_meadow_at_a_distance_through_the_real_shader -- --ignored --nocapture
/// ```
///
/// The scene a "what is wrong with the leaves at a distance" report
/// needs, and the one no seed reliably provides: a stand of trees
/// forty-eight blocks square, on open ground, photographed from
/// three ranges at once. A screenshot of a forest cannot say what
/// distance does to a leaf, because everything in it is at a
/// different distance and lit differently as well; here the sun,
/// the light and the geometry are fixed and the *only* thing that
/// changes between the three pictures is how many texels fall in a
/// pixel.
///
/// It prints the mean brightness of the green in each frame, which
/// is the number the pictures are about. Before the texture loader
/// stopped averaging leaf colour with the black under the holes
/// (see `texture::bleed_into_transparency`) that number fell away
/// with distance; a canopy that dims as you walk away from it is
/// the fault, and a canopy that does not is the fix.
///
/// The meadow is in the frame because the same report came back
/// saying the plants had it too, and they are the same fault: a
/// tuft of grass, a flower, a reed and an ear of wheat are two
/// crossed quads through the same entry point, with the same
/// cutoff and the same mip chain a leaf goes through. One change
/// in the loader has to move both, or it was not the cause.
///
/// The wall of leaf blocks answers the other half of the report --
/// the *silhouette*, which looked eaten. Drawn against magenta,
/// which nothing in this game is, every magenta pixel in the middle
/// of the frame is a hole the cutout opened, and the share of holes
/// the picture itself has is known. If that share ran away with
/// distance the canopy would be dissolving; it does not (0.291,
/// 0.317, 0.237 against the picture's 0.258), which is how
/// `texture::held_to_coverage` was cleared of a fault that was
/// really about colour.
///
/// **The distances are not the player's distances.** This target is
/// 512 pixels across at a 95-degree lens, where a block covers
/// about 234/d pixels; the game is 1280x720 at 70 degrees, where it
/// covers about 514/d. So a texel here is as small as it would be
/// about 2.2 times further away in the game, and the three seats
/// below stand in for roughly 30, 90 and 160 blocks.
#[test]
#[ignore = "a tool: needs a GPU; draws a wood, a meadow and a leaf wall at three ranges"]
fn a_canopy_and_a_meadow_at_a_distance_through_the_real_shader() {
    use crate::logic::chunk_manager::ChunkManager;
    use primitive_shared::lighting::LightMap;
    use primitive_shared::types::{
        Chunk, ChunkPos, BLOCK_AIR, BLOCK_DIRT, BLOCK_FLOWER, BLOCK_LEAVES, BLOCK_LOG,
        BLOCK_MUSHROOM, BLOCK_REEDS, BLOCK_TALL_GRASS, BLOCK_WHEAT_RIPE, CHUNK_SIZE_X,
        CHUNK_SIZE_Z, CHUNK_VOLUME,
    };

    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    // Sixteen, which is what the report came from and what the
    // settings slider tops out at: anisotropy changes which mip a
    // slanted face reads, and a canopy is nothing but slanted faces.
    let textures = TextureManager::load(device, queue, assets, 16).expect("textures load");

    // Three chunks by three, so the wood is forty-eight blocks
    // across and has a far edge as well as a near one.
    const SPAN: i32 = 3;
    // **Where in the world the wood stands, and it is not the
    // origin.** The mesher asks the generator for the climate under
    // every leaf and packs it into the vertex as a tint (see
    // `mesh::pack_tint`), so a stand of trees at chunk 0,0 of seed 0
    // comes out the colour of dry steppe -- straw, not green -- and
    // a picture of straw says nothing about a canopy. This column
    // reads humidity 0.98 at temperature 0.59, which is the wet
    // green end of the palette.
    const HOME: (i32, i32) = (56, -54);
    // Bare earth under it rather than grass, so that "green" in the
    // finished picture means "leaf" and the number below is about
    // the crowns instead of the lawn.
    let mut chunks = ChunkManager::new(8);
    for cz in 0..SPAN {
        for cx in 0..SPAN {
            let pos = ChunkPos::new(HOME.0 + cx, HOME.1 + cz);
            let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
            for z in 0..CHUNK_SIZE_Z {
                for x in 0..CHUNK_SIZE_X {
                    blocks[Chunk::index(x, 0, z)] = BLOCK_DIRT;
                    // **The plants are in the same picture as the
                    // leaves on purpose.** A tuft of grass, a
                    // flower, a reed and an ear of wheat are two
                    // crossed quads through `fs_cutout` -- the same
                    // entry point, the same cutoff and the same mip
                    // chain a leaf goes through. If a canopy and a
                    // meadow both recover from one change in the
                    // loader, that is one cause and not six.
                    let hash = ((x as u32) ^ ((z as u32) << 4))
                        .wrapping_add(((cx * 31 + cz * 17) as u32) << 8)
                        .wrapping_mul(2_246_822_519);
                    blocks[Chunk::index(x, 1, z)] = match (hash >> 11) % 8 {
                        0..=2 => BLOCK_TALL_GRASS,
                        3 => BLOCK_FLOWER,
                        4 => BLOCK_WHEAT_RIPE,
                        5 => BLOCK_REEDS,
                        6 => BLOCK_MUSHROOM,
                        _ => BLOCK_AIR,
                    };
                }
            }
            // Trees on a lattice, jittered by a hash of where they
            // stand. A regular grid of identical trees reads as
            // wallpaper and hides exactly the thing being looked
            // for, which is what a *crown* does at a distance.
            for row in 0..3 {
                for column in 0..3 {
                    // The front row of chunks is left open, so the
                    // meadow has somewhere to be seen without a
                    // wood standing in front of it.
                    if cz == 0 {
                        continue;
                    }
                    let seed = (cx * 7 + cz * 13 + row * 3 + column) as u32;
                    let hash = seed.wrapping_mul(2_654_435_761);
                    let x = 2 + column as usize * 5 + (hash % 3) as usize;
                    let z = 2 + row as usize * 5 + ((hash >> 8) % 3) as usize;
                    let height = 5 + ((hash >> 16) % 3) as usize;
                    for y in 1..=height {
                        blocks[Chunk::index(x, y, z)] = BLOCK_LOG;
                    }
                    for dy in 0..3usize {
                        let radius = if dy == 2 { 1i32 } else { 2i32 };
                        for dz in -radius..=radius {
                            for dx in -radius..=radius {
                                // The corners left off, which is
                                // what makes a crown round rather
                                // than a cube -- and the silhouette
                                // is half of what is being judged.
                                if dx.abs() == radius && dz.abs() == radius {
                                    continue;
                                }
                                let (lx, lz) = (x as i32 + dx, z as i32 + dz);
                                let ly = height as i32 - 1 + dy as i32;
                                if !(0..CHUNK_SIZE_X as i32).contains(&lx)
                                    || !(0..CHUNK_SIZE_Z as i32).contains(&lz)
                                {
                                    continue;
                                }
                                let cell = Chunk::index(lx as usize, ly as usize, lz as usize);
                                if blocks[cell] == BLOCK_AIR {
                                    blocks[cell] = BLOCK_LEAVES;
                                }
                            }
                        }
                    }
                }
            }
            chunks.insert(Chunk { pos, blocks });
        }
    }

    let mut light = LightMap::new();
    for cz in 0..SPAN {
        for cx in 0..SPAN {
            light.load_chunk(&chunks, ChunkPos::new(HOME.0 + cx, HOME.1 + cz));
        }
    }
    // The nine chunks meshed one at a time -- which is what the game
    // does -- and then moved into world space by hand, because the
    // frame's own way of doing that is a per-chunk instance offset
    // and this repro draws one instance.
    let mut vertices: Vec<Vertex> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();
    for cz in 0..SPAN {
        for cx in 0..SPAN {
            let pos = ChunkPos::new(HOME.0 + cx, HOME.1 + cz);
            let mut cache = crate::engine::mesh::Neighbourhood::default();
            cache.fill(pos, &chunks, &light);
            let mut mesh = crate::engine::mesh::MeshBuffers::default();
            crate::engine::mesh::build_mesh(
                pos,
                &cache,
                &textures.face_layers(),
                &primitive_shared::worldgen::WorldGen::new(0),
                &mut mesh,
            );
            let base = vertices.len() as u32;
            for mut vertex in mesh.vertices {
                vertex.position[0] += (cx * 16) as f32;
                vertex.position[2] += (cz * 16) as f32;
                vertices.push(vertex);
            }
            indices.extend(mesh.indices.iter().map(|i| i + base));
        }
    }

    // Sky blue, because the fault is partly a *silhouette*: a crown
    // that dissolves at the edge only says so against something
    // bright, and against the repro's usual near-black it would not
    // show at all.
    let sky = wgpu::Color { r: 0.55, g: 0.72, b: 0.92, a: 1.0 };
    for (name, eye, at) in [
        ("gpu_canopy_near", Vec3::new(24.0, 10.0, -6.0), Vec3::new(24.0, 8.0, 30.0)),
        ("gpu_canopy_mid", Vec3::new(24.0, 12.0, -26.0), Vec3::new(24.0, 8.0, 30.0)),
        ("gpu_canopy_far", Vec3::new(24.0, 14.0, -50.0), Vec3::new(24.0, 8.0, 30.0)),
        // ...and the same three ranges over the meadow, at the
        // shallow angle a walking player sees grass at.
        ("gpu_meadow_near", Vec3::new(24.0, 2.6, -4.0), Vec3::new(24.0, 1.2, 10.0)),
        ("gpu_meadow_mid", Vec3::new(24.0, 4.0, -18.0), Vec3::new(24.0, 1.2, 10.0)),
        ("gpu_meadow_far", Vec3::new(24.0, 6.0, -40.0), Vec3::new(24.0, 1.2, 10.0)),
    ] {
        let png = draw_terrain_as(
            device,
            queue,
            &textures,
            &vertices,
            &indices,
            &[],
            &[],
            eye,
            at,
            sky,
            "fs_cutout",
            1,
        );
        // The green in the frame, and only the green: the sky and
        // the trunks would drown the number this is about.
        let mut sum = 0.0f64;
        let mut leaves = 0u32;
        for pixel in png.pixels() {
            let [r, g, b, _] = pixel.0;
            // In `i32`, because a sky texel is `b == 235` and adding
            // twelve to it in a byte is an overflow rather than a
            // comparison.
            let (r, g, b) = (r as i32, g as i32, b as i32);
            if g > b + 12 && g > r + 6 {
                sum += 0.2126 * r as f64 + 0.7152 * g as f64 + 0.0722 * b as f64;
                leaves += 1;
            }
        }
        let mean = if leaves == 0 { 0.0 } else { sum / leaves as f64 };
        println!("{name}: {leaves} green pixels, mean brightness {mean:.1}");
        png.save(format!("{out}/{name}.png")).expect("write png");
    }
    // **And the same question asked of the alpha rather than the
    // colour.** A player who says the crowns look "eaten" is
    // describing a silhouette, and a silhouette is coverage: how
    // much of a leaf face survives the cutout. A wall of leaf
    // blocks one block thick, square on to the camera and drawn
    // against magenta -- which nothing in the game is -- answers
    // that exactly. Every magenta pixel inside the wall is a hole
    // the cutout opened, and the picture's own share of holes is
    // known: a quarter of `plants/leaves.png` is transparent. If
    // that share runs away with distance the canopy is dissolving;
    // if it holds, the crowns are thin because trees are thin.
    {
        // Forty-eight blocks wide and twenty-four high, so that even
        // from the far seat it covers the middle of the frame
        // several times over. That matters: the share of holes is
        // only a number about the leaves if every pixel counted is a
        // pixel the wall stands behind, and a narrow wall would have
        // the count report the backdrop beside it as canopy that had
        // dissolved.
        let mut walls = ChunkManager::new(8);
        for cz in 0..SPAN {
            for cx in 0..SPAN {
                let pos = ChunkPos::new(HOME.0 + cx, HOME.1 + cz);
                let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
                for z in 0..CHUNK_SIZE_Z {
                    for x in 0..CHUNK_SIZE_X {
                        blocks[Chunk::index(x, 0, z)] = BLOCK_DIRT;
                    }
                }
                if cz == 1 {
                    for x in 0..CHUNK_SIZE_X {
                        for y in 1..25 {
                            blocks[Chunk::index(x, y, 8)] = BLOCK_LEAVES;
                        }
                    }
                }
                walls.insert(Chunk { pos, blocks });
            }
        }
        let mut wall_light = LightMap::new();
        for cz in 0..SPAN {
            for cx in 0..SPAN {
                wall_light.load_chunk(&walls, ChunkPos::new(HOME.0 + cx, HOME.1 + cz));
            }
        }
        let mut wall_vertices: Vec<Vertex> = Vec::new();
        let mut wall_indices: Vec<u32> = Vec::new();
        for cz in 0..SPAN {
            for cx in 0..SPAN {
                let pos = ChunkPos::new(HOME.0 + cx, HOME.1 + cz);
                let mut cache = crate::engine::mesh::Neighbourhood::default();
                cache.fill(pos, &walls, &wall_light);
                let mut mesh = crate::engine::mesh::MeshBuffers::default();
                crate::engine::mesh::build_mesh(
                    pos,
                    &cache,
                    &textures.face_layers(),
                    &primitive_shared::worldgen::WorldGen::new(0),
                    &mut mesh,
                );
                let base = wall_vertices.len() as u32;
                for mut vertex in mesh.vertices {
                    vertex.position[0] += (cx * 16) as f32;
                    vertex.position[2] += (cz * 16) as f32;
                    wall_vertices.push(vertex);
                }
                wall_indices.extend(mesh.indices.iter().map(|i| i + base));
            }
        }
        // Magenta, and nothing in this game is magenta: every
        // magenta pixel in the finished picture is a hole the cutout
        // opened, and the share of holes the picture itself has is
        // known -- a quarter of plants/leaves.png is transparent.
        let magenta = wgpu::Color { r: 1.0, g: 0.0, b: 1.0, a: 1.0 };
        for (name, eye) in [
            ("gpu_leafwall_near", Vec3::new(24.0, 12.0, 4.0)),
            ("gpu_leafwall_mid", Vec3::new(24.0, 12.0, -16.0)),
            ("gpu_leafwall_far", Vec3::new(24.0, 12.0, -36.0)),
        ] {
            let png = draw_terrain_as(
                device,
                queue,
                &textures,
                &wall_vertices,
                &wall_indices,
                &[],
                &[],
                eye,
                Vec3::new(24.0, 12.0, 24.0),
                magenta,
                "fs_cutout",
                1,
            );
            // The middle of the frame only, which the wall covers
            // from every seat -- see above for why the whole frame
            // would lie.
            let (width, height) = (png.width(), png.height());
            let (x0, y0) = (width / 2 - 40, height / 2 - 40);
            let mut holes = 0u32;
            let mut kept = 0u32;
            for y in y0..y0 + 80 {
                for x in x0..x0 + 80 {
                    let p = png.get_pixel(x, y).0;
                    if p[0] > 200 && p[1] < 60 && p[2] > 200 {
                        holes += 1;
                    } else {
                        kept += 1;
                    }
                }
            }
            let share = holes as f32 / (holes + kept).max(1) as f32;
            println!("{name}: {share:.3} of the wall is open sky, against 0.258 in the picture");
            png.save(format!("{out}/{name}.png")).expect("write png");
        }
    }

    println!("wrote the canopy repro to {out}");
}

/// Dropped items, through the item pipeline, standing on ground the
/// chunk mesher built.
///
/// ```text
/// GPU_REPRO_DIR=shots cargo test -p primitive_client --lib \
///     dropped_items_through_the_real_shader -- --ignored --nocapture
/// ```
///
/// A dropped item is the one thing in the game drawn by neither the
/// chunk nor the actor pipeline, so nothing else in this module
/// looks at it: its own vertex format, its own entry point, no
/// culling, and a shape cut out of a picture rather than emitted by
/// a mesher. The ground is in the frame on purpose -- how big an
/// item is, and whether it stands on the floor or in it, are both
/// questions with no answer in a picture of the item alone.
#[test]
#[ignore = "a tool: needs a GPU; draws dropped items through the real shader"]
fn dropped_items_through_the_real_shader() {
    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, 16).expect("textures load");

    use crate::logic::chunk_manager::ChunkManager;
    use primitive_shared::lighting::LightMap;
    use primitive_shared::protocol::{EntityKind, EntityState};
    use primitive_shared::types::{
        Chunk, ChunkPos, BLOCK_AIR, BLOCK_ASH, BLOCK_COPPER_INGOT, BLOCK_FIBER, BLOCK_FLINT,
        BLOCK_STONE_PICK_HEAD, BLOCK_GRASS, BLOCK_NATIVE_COPPER, BLOCK_PEBBLE, BLOCK_STICK,
        CHUNK_SIZE_X, CHUNK_SIZE_Z, CHUNK_VOLUME,
    };

    // Open ground, so the light word is the brightest it gets and
    // nothing in the picture is dark for a reason other than the
    // shading being asked about.
    let pos = ChunkPos::new(0, 0);
    let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
    for z in 0..CHUNK_SIZE_Z {
        for x in 0..CHUNK_SIZE_X {
            blocks[Chunk::index(x, 0, z)] = BLOCK_GRASS;
        }
    }
    let mut chunks = ChunkManager::new(4);
    chunks.insert(Chunk { pos, blocks });
    let mut light = LightMap::new();
    light.load_chunk(&chunks, pos);
    let mut cache = crate::engine::mesh::Neighbourhood::default();
    cache.fill(pos, &chunks, &light);
    let mut ground = crate::engine::mesh::MeshBuffers::default();
    crate::engine::mesh::build_mesh(
        pos,
        &cache,
        &textures.face_layers(),
        &primitive_shared::worldgen::WorldGen::new(0),
        &mut ground,
    );

    // A spread of silhouettes, in the order a player meets them:
    // the ones that fill their tile and the ones that are a thumb
    // in the middle of it. If those come out the same size on the
    // ground, it is the frame being scaled and not the object.
    let drops = [
        ("fiber", BLOCK_FIBER),
        ("stick", BLOCK_STICK),
        ("flint", BLOCK_FLINT),
        ("native_copper", BLOCK_NATIVE_COPPER),
        ("pick_head", BLOCK_STONE_PICK_HEAD),
        ("ingot", BLOCK_COPPER_INGOT),
        ("ash", BLOCK_ASH),
        ("pebble", BLOCK_PEBBLE),
    ];
    for (name, block) in drops {
        let model = textures.item_model(block).expect("an item has a model");
        let [w, h] = model.silhouette();
        println!(
            "  {name:14} silhouette {w:.3} x {h:.3}, {} quads",
            model.quads.len()
        );
    }


    // **Every picture in the pack, not the eight this scene draws.**
    // A fault that hides one item is a fault in one *picture*, and
    // the only honest way to rule that out is to measure all of
    // them: the silhouette the scale is divided by, the foot the
    // lift is measured from, and where the drawing ends up above
    // the surface the server rested the box on.
    {
        let mut worst = 0.0f32;
        let mut printed = 0;
        for &(block, name) in primitive_shared::types::ALL_BLOCK_IDS {
            let Some(model) = textures.item_model(block) else {
                continue;
            };
            let [w, h] = model.silhouette();
            let scale = 0.45 / w.max(h).max(1.0 / 16.0);
            let foot = model.foot();
            // Where the drawing's own box ends up, measured from
            // the surface the item rests on.
            let bottom = 0.0f32;
            let top = (h * scale) + bottom;
            let widest = w * scale;
            let odd = w <= 0.0
                || h <= 0.0
                || scale > 8.0
                || top > 0.5
                || widest > 0.5
                || !(foot > -0.51 && foot < 0.51);
            worst = worst.max(top);
            if odd {
                printed += 1;
                println!(
                    "  ODD {name:22} silhouette {w:.3}x{h:.3} scale {scale:.2} foot {foot:+.3} \
                     drawn {widest:.3} wide, {top:.3} tall"
                );
            }
        }
        println!("  audited every item picture: {printed} odd, tallest drawing {worst:.3} of a block");
    }

    // Through the entity list the network fills, not through a
    // hand-rolled call to the model: the size, the bob, the spin
    // and the choice of picture are all decided in that path, and
    // any of them can be the fault.
    let mut entities = crate::logic::entities::Entities::default();
    entities.set_tick_rate(20.0);
    let states: Vec<EntityState> = drops
        .iter()
        .enumerate()
        .map(|(index, (_, block))| EntityState {
            id: index as u64,
            // Resting on the grass: the server puts an item's
            // centre half its own side above whatever stopped it.
            x: f64::from(6.0 + index as f32 * 0.8),
            y: 1.0 + 0.3 / 2.0,
            z: 8.5,
            kind: EntityKind::Item {
                block: *block,
                count: 1,
            },
        })
        .collect();
    entities.apply_snapshot(1, &states);
    let (mut ev, mut ei) = (Vec::new(), Vec::new());
    let (mut iv, mut ii) = (Vec::new(), Vec::new());
    entities.build_meshes_into(
        Vec3::ZERO,
        &textures.face_layers(),
        &light,
        Some(&textures),
        &mut ev,
        &mut ei,
        &mut iv,
        &mut ii,
    );
    let mut scene = (ground.vertices.clone(), ground.indices.clone());
    {
        let base = scene.0.len() as u32;
        scene.0.extend_from_slice(&ev);
        scene.1.extend(ei.iter().map(|i| i + base));
    }
    println!("  {} item vertices, {} indices", iv.len(), ii.len());

    for (name, eye, at) in [
        // Two paces off, eye at the height of a crouch: near
        // enough that one item is forty pixels across, which is
        // what it takes to see anything about it at all.
        (
            "gpu_items_row",
            Vec3::new(8.8, 1.35, 11.0),
            Vec3::new(8.8, 1.15, 8.5),
        ),
        // Eye almost on the grass: the seat that shows how much of
        // an item is under the floor.
        (
            "gpu_items_grazing",
            Vec3::new(8.8, 1.16, 10.6),
            Vec3::new(8.8, 1.13, 8.5),
        ),
        // Standing over the row, which is where a player who has
        // just emptied their pack is.
        (
            "gpu_items_standing",
            Vec3::new(8.8, 1.62, 10.6),
            Vec3::new(8.8, 1.15, 8.5),
        ),
    ] {
        let png = draw_world(
            device, queue, &textures, &scene.0, &scene.1, &iv, &ii, eye, at, NIGHT,
        );
        png.save(format!("{out}/{name}.png")).expect("write png");
    }

    // **The foot of every item, from an eye lying on the grass.**
    // The eye is a millimetre above the surface, so the ground is
    // very nearly edge-on and its far edge *is* the line y = 1: an
    // item resting on the grass has its foot on that line, one
    // standing in the floor is cut off by it, and one hovering has
    // sky underneath. No shadows and no parallax to argue with --
    // the one picture about where an item meets the ground that
    // cannot be read two ways.
    //
    // Ids nine apart, not one: the bob's phase is `id * 0.7`, and
    // nine steps of that is a full turn to within a hundredth --
    // so every item in the row is at the bottom of its hover and
    // the row compares like with like.
    {
        let states: Vec<EntityState> = drops
            .iter()
            .enumerate()
            .map(|(index, (_, block))| EntityState {
                id: 7 + index as u64 * 9,
                x: f64::from(7.0 + index as f32 * 0.45),
                y: 1.0 + 0.3 / 2.0,
                z: 8.5,
                kind: EntityKind::Item {
                    block: *block,
                    count: 1,
                },
            })
            .collect();
        let mut resting = crate::logic::entities::Entities::default();
        resting.set_tick_rate(20.0);
        resting.apply_snapshot(1, &states);
        let (mut ev, mut ei) = (Vec::new(), Vec::new());
        let (mut iv, mut ii) = (Vec::new(), Vec::new());
        resting.build_meshes_into(
            Vec3::ZERO,
            &textures.face_layers(),
            &light,
            Some(&textures),
            &mut ev,
            &mut ei,
            &mut iv,
            &mut ii,
        );
        let mut scene = (ground.vertices.clone(), ground.indices.clone());
        let base = scene.0.len() as u32;
        scene.0.extend_from_slice(&ev);
        scene.1.extend(ei.iter().map(|i| i + base));
        let png = draw_world(
            device,
            queue,
            &textures,
            &scene.0,
            &scene.1,
            &iv,
            &ii,
            Vec3::new(8.575, 1.001, 10.1),
            Vec3::new(8.575, 1.001, 8.5),
            NIGHT,
        );
        png.save(format!("{out}/gpu_items_foot.png"))
            .expect("write png");
    }

    // One item at a time, from a pace away, each in the same seat.
    // A row is how the sizes are compared; a single item is the
    // only way to be sure which shape belongs to which name -- the
    // first reading of the row had two of them counted as one.
    for (name, block) in drops {
        let mut one = crate::logic::entities::Entities::default();
        one.set_tick_rate(20.0);
        // Id seven, and the number is not arbitrary: the bob's
        // phase is `id * 0.7`, so seven is the entity whose hover
        // is at its lowest -- the moment `item_bob` exists to make
        // safe, and therefore the one to photograph.
        one.apply_snapshot(
            1,
            &[EntityState {
                id: 7,
                x: 8.5,
                y: 1.0 + 0.3 / 2.0,
                z: 8.5,
                kind: EntityKind::Item { block, count: 1 },
            }],
        );
        let (mut ev, mut ei) = (Vec::new(), Vec::new());
        let (mut iv, mut ii) = (Vec::new(), Vec::new());
        one.build_meshes_into(
            Vec3::ZERO,
            &textures.face_layers(),
            &light,
            Some(&textures),
            &mut ev,
            &mut ei,
            &mut iv,
            &mut ii,
        );
        let mut scene = (ground.vertices.clone(), ground.indices.clone());
        let base = scene.0.len() as u32;
        scene.0.extend_from_slice(&ev);
        scene.1.extend(ei.iter().map(|i| i + base));
        // The number the picture is about: the grass is at y = 1,
        // so this is how far above the floor the item's lowest
        // drawn texel is. Negative means it is standing in the
        // ground.
        let foot = iv.iter().map(|v| v.position[1]).fold(f32::MAX, f32::min) - 1.0;
        let top = iv.iter().map(|v| v.position[1]).fold(f32::MIN, f32::max) - 1.0;
        println!("  {name:14} foot {foot:+.4}, top {top:+.4} above the grass");
        let png = draw_world(
            device,
            queue,
            &textures,
            &scene.0,
            &scene.1,
            &iv,
            &ii,
            Vec3::new(8.5, 1.30, 9.4),
            Vec3::new(8.5, 1.08, 8.5),
            NIGHT,
        );
        png.save(format!("{out}/gpu_item_{name}.png"))
            .expect("write png");
    }

    // **The same item, turned.** A dropped item spins, and the one
    // thing that can tell the eye it is a solid rather than a
    // picture is the shading changing as it comes round. Eight yaws
    // in one row: if the row is eight identical brightnesses, the
    // face index is being written before the rotation and the light
    // is welded to the model.
    {
        // A copper ingot rather than a flint: one flat colour, so a
        // difference in the picture is a difference in the light
        // and not in the speckle.
        let block = BLOCK_COPPER_INGOT;
        let model = textures.item_model(block).expect("the ingot has a model");
        let layer = textures
            .layer_for_item(block)
            .unwrap_or_else(|| textures.layer_for_face(block, 0));
        let (mut v, mut i) = (Vec::new(), Vec::new());
        const YAWS: usize = 6;
        for step in 0..YAWS {
            let yaw = step as f32 * std::f32::consts::TAU / YAWS as f32;
            model.append(
                &mut v,
                &mut i,
                [(step as f32 - (YAWS - 1) as f32 / 2.0) * 0.6, 0.0, 0.0],
                0.45,
                yaw,
                layer,
                15,
                0,
            );
        }
        let png = draw_world(
            device,
            queue,
            &textures,
            &[],
            &[],
            &v,
            &i,
            Vec3::new(0.0, 0.0, 1.75),
            Vec3::ZERO,
            NIGHT,
        );
        png.save(format!("{out}/gpu_item_yaw_row.png"))
            .expect("write png");
    }


    // **A throw, frame by frame, from the eye that threw it.** The
    // report this scene exists for is "when I drop things I cannot
    // see them", and every other picture in this file is of an item
    // already lying still. A thrown stack leaves
    // `primitive_server::logic::items::spawn_worn` at the player's
    // eye plus 0.4 of a block along the look vector, with velocity
    // `look * 2.2` and 1.4 straight up, under gravity of -22 -- so
    // for the first tenth of a second it is *closer to the camera
    // than anything else in the game ever gets*, which is exactly
    // where a near plane, a scale or a lift can hide it.
    {
        const EYE: f32 = 1.62; // primitive_shared::geometry::EYE_HEIGHT
        const GRAVITY: f32 = -22.0; // items::GRAVITY
        for (tag, pitch) in [("level", 0.0f32), ("down", -0.55f32)] {
            let yaw = -std::f32::consts::FRAC_PI_2; // looking towards -z
            let look = (
                yaw.cos() * pitch.cos(),
                pitch.sin(),
                yaw.sin() * pitch.cos(),
            );
            let eye = Vec3::new(8.5, 1.0 + EYE, 8.5);
            let spawn = eye + Vec3::new(look.0, look.1, look.2) * 0.4;
            let velocity = Vec3::new(look.0 * 2.2, look.1 * 2.2 + 1.4, look.2 * 2.2);
            for (step, t) in [0.0f32, 0.05, 0.1, 0.2, 0.35, 0.6].iter().enumerate() {
                let at = spawn + velocity * *t + Vec3::new(0.0, 0.5 * GRAVITY * t * t, 0.0);
                let mut flying = crate::logic::entities::Entities::default();
                flying.set_tick_rate(20.0);
                let state = |p: Vec3| EntityState {
                    id: 1,
                    x: f64::from(p.x),
                    y: f64::from(p.y),
                    z: f64::from(p.z),
                    kind: EntityKind::Item {
                        block: BLOCK_FLINT,
                        count: 1,
                    },
                };
                // Two snapshots, because the drawn position is
                // interpolated between the last two: one is the
                // frame before, which is what the client would
                // actually be showing.
                let before = spawn
                    + velocity * (t - 0.05).max(0.0)
                    + Vec3::new(0.0, 0.5 * GRAVITY * (t - 0.05).max(0.0).powi(2), 0.0);
                flying.apply_snapshot(1, &[state(before)]);
                flying.apply_snapshot(2, &[state(at)]);
                let (mut ev, mut ei) = (Vec::new(), Vec::new());
                let (mut iv, mut ii) = (Vec::new(), Vec::new());
                flying.build_meshes_into(
                    Vec3::ZERO,
                    &textures.face_layers(),
                    &light,
                    Some(&textures),
                    &mut ev,
                    &mut ei,
                    &mut iv,
                    &mut ii,
                );
                let mut scene = (ground.vertices.clone(), ground.indices.clone());
                let base = scene.0.len() as u32;
                scene.0.extend_from_slice(&ev);
                scene.1.extend(ei.iter().map(|i| i + base));
                let nearest = iv
                    .iter()
                    .map(|v| (Vec3::from_array(v.position) - eye).length())
                    .fold(f32::MAX, f32::min);
                println!(
                    "  throw {tag} t={t:.2}s at {:.2},{:.2},{:.2}, nearest corner {nearest:.3} from the eye",
                    at.x, at.y, at.z
                );
                let png = draw_world(
                    device,
                    queue,
                    &textures,
                    &scene.0,
                    &scene.1,
                    &iv,
                    &ii,
                    eye,
                    eye + Vec3::new(look.0, look.1, look.2),
                    NIGHT,
                );
                png.save(format!("{out}/gpu_throw_{tag}_{step}.png"))
                    .expect("write png");
            }
        }
    }


    // **The whole road, from the server's own throw to the pixel.**
    //
    // Every other scene here hands the client a position this test
    // chose. The report is "when I drop things I cannot see them",
    // and the one thing a chosen position cannot check is whether
    // the *server* puts a thrown stack somewhere it can be seen. So
    // this drives `primitive_server::logic::items::Items` -- the
    // real spawn, the real gravity, the real landing -- and feeds
    // its snapshots into the client's own entity list, frame by
    // frame, from the eye that threw it.
    {
        use primitive_server::logic::items::Items;
        use primitive_server::logic::world::World;
        const EYE: f32 = 1.62;

        // A floor of stone in the cell y = 0, so the surface is at
        // y = 1 -- the same ground the other scenes stand on.
        let world = World::new(1, 256);
        let mut floor = vec![BLOCK_AIR; CHUNK_VOLUME];
        for z in 0..CHUNK_SIZE_Z {
            for x in 0..CHUNK_SIZE_X {
                floor[Chunk::index(x, 0, z)] = BLOCK_GRASS;
            }
        }
        world.insert(Chunk {
            pos: ChunkPos::new(0, 0),
            blocks: floor,
        });

        for (tag, pitch) in [("level", 0.0f32), ("down", -1.2f32)] {
            let yaw = -std::f32::consts::FRAC_PI_2;
            let look = (
                yaw.cos() * pitch.cos(),
                pitch.sin(),
                yaw.sin() * pitch.cos(),
            );
            let feet = Vec3::new(8.5, 1.0, 8.5);
            let eye = feet + Vec3::new(0.0, EYE, 0.0);
            let mut items = Items::new();
            // Exactly what `lib.rs` does when a player throws from
            // the pack: eye height, four tenths along the look.
            assert!(items.spawn(
                BLOCK_FLINT,
                1,
                (
                    f64::from(eye.x + look.0 * 0.4),
                    f64::from(eye.y + look.1 * 0.4),
                    f64::from(eye.z + look.2 * 0.4),
                ),
                look,
                Some(1),
                std::time::Instant::now(),
            ));

            let mut client = crate::logic::entities::Entities::default();
            client.set_tick_rate(20.0);
            for tick in 1..=40u64 {
                items.step(&world, 1.0 / 20.0, std::time::Instant::now());
                client.apply_snapshot(tick, &items.states());
                if !matches!(tick, 1 | 2 | 4 | 8 | 20 | 40) {
                    continue;
                }
                let (mut ev, mut ei) = (Vec::new(), Vec::new());
                let (mut iv, mut ii) = (Vec::new(), Vec::new());
                client.build_meshes_into(
                    Vec3::ZERO,
                    &textures.face_layers(),
                    &light,
                    Some(&textures),
                    &mut ev,
                    &mut ei,
                    &mut iv,
                    &mut ii,
                );
                let pos = items.iter().next().map(|i| i.position).unwrap_or((0.0, 0.0, 0.0));
                let server_y = pos.1;
                // Where the thing ended up relative to the eye that
                // threw it: how far out along the ground, and how
                // far below the horizon. The second number is the
                // one the report turns on -- a screen only shows
                // half the field of view downwards.
                let from_eye = Vec3::new(pos.0 as f32, pos.1 as f32, pos.2 as f32) - eye;
                let flat = (from_eye.x * from_eye.x + from_eye.z * from_eye.z).sqrt();
                let below = from_eye.y.atan2(flat).to_degrees();
                let drawn_low = iv
                    .iter()
                    .map(|v| v.position[1])
                    .fold(f32::MAX, f32::min);
                let drawn_high = iv
                    .iter()
                    .map(|v| v.position[1])
                    .fold(f32::MIN, f32::max);
                println!(
                    "  e2e {tag} tick {tick:2}: server ({:.2},{:.2},{:.2}), {flat:.2} blocks out and {below:+.0} deg below the eye; drawn {drawn_low:.3}..{drawn_high:.3}, {} vertices",
                    pos.0, server_y, pos.2, iv.len()
                );
                let mut scene = (ground.vertices.clone(), ground.indices.clone());
                let base = scene.0.len() as u32;
                scene.0.extend_from_slice(&ev);
                scene.1.extend(ei.iter().map(|i| i + base));
                let png = draw_world(
                    device,
                    queue,
                    &textures,
                    &scene.0,
                    &scene.1,
                    &iv,
                    &ii,
                    eye,
                    eye + Vec3::new(look.0, look.1, look.2),
                    NIGHT,
                );
                png.save(format!("{out}/gpu_e2e_{tag}_{tick}.png"))
                    .expect("write png");
                // ...and the same instant with the head tipped
                // down, which is the whole of the difference
                // between "the drop is gone" and "the drop is on
                // your toes". The vertical field of view here is
                // the player's own 95 degrees, so the bottom edge
                // of this square frame is the bottom edge of their
                // screen whatever its shape.
                if tick == 40 {
                    let down = Vec3::new(look.0, look.1 - 1.0, look.2);
                    let png = draw_world(
                        device,
                        queue,
                        &textures,
                        &scene.0,
                        &scene.1,
                        &iv,
                        &ii,
                        eye,
                        eye + down,
                        NIGHT,
                    );
                    png.save(format!("{out}/gpu_e2e_{tag}_{tick}_looking_down.png"))
                        .expect("write png");
                }
            }
        }
    }

    println!("wrote the dropped-item repro to {out}");
}

/// TEMPORARY TOOL: sweeps the mine from many seats and counts the
/// pixels the terrain failed to cover.
///
/// ```text
/// GPU_REPRO_DIR=shots cargo test -p primitive_client --lib \
///     mine_speck_sweep -- --ignored --nocapture
/// ```
#[test]
#[ignore = "a tool: needs a GPU"]
fn mine_speck_sweep() {
    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, 16).expect("textures load");

    use crate::logic::chunk_manager::ChunkManager;
    use primitive_shared::lighting::LightMap;
    use primitive_shared::types::{
        Chunk, ChunkPos, BLOCK_AIR, BLOCK_GLOWSTONE, BLOCK_STONE, CHUNK_SIZE_X,
        CHUNK_SIZE_Y, CHUNK_SIZE_Z, CHUNK_VOLUME,
    };
    let pos = ChunkPos::new(0, 0);
    let mut blocks = vec![BLOCK_STONE; CHUNK_VOLUME];
    for x in 1..CHUNK_SIZE_X - 1 {
        for y in 1..4 {
            for z in 7..10 {
                blocks[Chunk::index(x, y, z)] = BLOCK_AIR;
            }
        }
    }
    for z in 1..7 {
        for y in 1..3 {
            blocks[Chunk::index(9, y, z)] = BLOCK_AIR;
            blocks[Chunk::index(10, y, z)] = BLOCK_AIR;
        }
    }
    blocks[Chunk::index(12, 1, 8)] = BLOCK_GLOWSTONE;
    for z in 0..CHUNK_SIZE_Z {
        for x in 0..CHUNK_SIZE_X {
            for y in 8..CHUNK_SIZE_Y {
                blocks[Chunk::index(x, y, z)] = BLOCK_AIR;
            }
        }
    }
    let mut chunks = ChunkManager::new(4);
    chunks.insert(Chunk { pos, blocks });
    let mut light = LightMap::new();
    light.load_chunk(&chunks, pos);
    let mut cache = crate::engine::mesh::Neighbourhood::default();
    cache.fill(pos, &chunks, &light);
    let mut mesh = crate::engine::mesh::MeshBuffers::default();
    crate::engine::mesh::build_mesh(
        pos,
        &cache,
        &textures.face_layers(),
        &primitive_shared::worldgen::WorldGen::new(0),
        &mut mesh,
    );
    println!(
        "merge = {}, {} vertices, {} indices",
        crate::engine::mesh::MERGE_COPLANAR_FACES,
        mesh.vertices.len(),
        mesh.indices.len()
    );

    let mut worst = (0usize, String::new());
    let mut total = 0usize;
    let mut step = 0;
    // Eyes strictly inside the corridor air (y 1..4, z 7..10), so a
    // magenta pixel can only be a hole in the mesh and never the
    // camera poking out of the world.
    for ex in [2.5f32, 4.5, 6.5, 8.5, 10.5, 11.4, 13.6] {
        for ey in [1.4f32, 2.0, 2.6, 3.4] {
            for (dx, dz) in [(1.0f32, 0.0f32), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0), (0.7, 0.7), (-0.7, 0.7)] {
                for dy in [-0.6f32, 0.0, 0.9] {
                    step += 1;
                    let eye = Vec3::new(ex, ey, 8.5);
                    let at = eye + Vec3::new(dx, dy, dz);
                    let png = draw_over(
                        device,
                        queue,
                        &textures,
                        &mesh.vertices,
                        &mesh.indices,
                        eye,
                        at,
                        wgpu::Color { r: 1.0, g: 0.0, b: 1.0, a: 1.0 },
                    );
                    let holes = png
                        .pixels()
                        .filter(|p| p.0[0] > 200 && p.0[1] < 60 && p.0[2] > 200)
                        .count();
                    total += holes;
                    if holes > 0 {
                        println!("  seat {step}: {holes} uncovered pixel(s) from {eye:?} at {at:?}");
                    }
                    if holes > worst.0 {
                        let name = format!("{out}/gpu_mine_sweep_{step}.png");
                        png.save(&name).expect("write png");
                        worst = (holes, name);
                    }
                }
            }
        }
    }
    println!("sweep total {total}, worst {} in {}", worst.0, worst.1);
}

/// **A block's shade must be a fact about the block, not about the
/// quad that happens to cover it.**
///
/// The shader gives every cell of the world its own faint lightness
/// and warmth so that a wall of one texture is not a hundred
/// identical copies of it (`BLOCK_VARIATION`). That shade used to be
/// worked out per *vertex* and interpolated `flat`, which is exact
/// only while one quad means one block. Greedy merging made a quad
/// mean up to thirty-one of them, and a flat value takes one
/// corner's cell for the whole rectangle: an open meadow came out as
/// a chequerboard of sixteen-block squares, and the flat walls of a
/// mine grew pale patches where one rectangle met the next.
///
/// So this renders the same terrain twice through the real shader --
/// once as the mesher built it, once with every rectangle cut back
/// into the single cells it stands for -- and requires the two
/// pictures to be the same. It is the property, not the symptom: it
/// holds whether `MERGE_COPLANAR_FACES` is on or off, it does not
/// care which rectangles the greedy pass happened to find, and it
/// goes red the moment anything else in the shader starts depending
/// on how the faces were grouped.
///
/// Needs an adapter; on a machine without one it says so and passes,
/// like the arena's GPU tests.
/// **What the five carcasses look like**, lying on a meadow, whole
/// and skinned. A tool, not an assertion: the pose is measured by
/// the mesher's tests, but whether a boar on its side *reads* as a
/// boar is a thing a person decides from a picture.
///
/// ```text
/// GPU_REPRO_DIR=shots cargo test -p primitive_client --lib     ///     what_a_carcass_looks_like -- --ignored --nocapture
/// ```
/// **The test world's butchery plot, as generated**, from over the
/// boar and from the player's own angle in the photograph that
/// reported light patches under the carcasses. The synthetic scene
/// above showed nothing; this is the real chunk, the real floor and
/// the real light.
#[test]
#[ignore = "a tool: needs a GPU; writes the butchery plot to GPU_REPRO_DIR"]
fn what_the_butchery_plot_looks_like() {
    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, 16).expect("textures load");
    use crate::logic::chunk_manager::ChunkManager;
    use primitive_shared::lighting::LightMap;
    use primitive_shared::showcase;
    use primitive_shared::types::ChunkPos;

    let mut chunks = ChunkManager::new(9);
    for cx in 1..=3 {
        for cz in 1..=3 {
            chunks.insert(showcase::generate_chunk(ChunkPos::new(cx, cz)));
        }
    }
    let pos = ChunkPos::new(2, 2);
    let mut light = LightMap::new();
    for cx in 1..=3 {
        for cz in 1..=3 {
            light.load_chunk(&chunks, ChunkPos::new(cx, cz));
        }
    }
    let mut cache = crate::engine::mesh::Neighbourhood::default();
    cache.fill(pos, &chunks, &light);
    let mut mesh = crate::engine::mesh::MeshBuffers::default();
    crate::engine::mesh::build_mesh(
        pos,
        &cache,
        &textures.face_layers(),
        &primitive_shared::worldgen::WorldGen::new(0),
        &mut mesh,
    );
    // Chunk (2, 2) is meshed in chunk-local coordinates; the boar is
    // the third carcass of the whole row.
    let g = showcase::GROUND_Y as f32;
    let indices = &mesh.indices[..mesh.leaf_end as usize];
    let Ok(dir) = std::env::var("GPU_REPRO_DIR") else {
        println!("set GPU_REPRO_DIR to keep the pictures");
        return;
    };
    let _ = std::fs::create_dir_all(&dir);
    for (name, eye, at) in [
        ("plot_above", Vec3::new(9.5, g + 6.0, 5.01), Vec3::new(9.5, g + 1.0, 5.0)),
        ("plot_player", Vec3::new(6.0, g + 2.6, 9.5), Vec3::new(9.5, g + 1.2, 5.5)),
        ("plot_row", Vec3::new(8.0, g + 3.0, -1.0), Vec3::new(8.0, g + 1.0, 5.0)),
    ] {
        let picture = draw_at(device, queue, &textures, &mesh.vertices, indices, eye, at);
        let _ = picture.save(format!("{dir}/butchery_{name}.png"));
    }
    println!("butchery pictures in {dir}");
}

#[test]
#[ignore = "a tool: needs a GPU; writes carcass pictures to GPU_REPRO_DIR"]
fn what_a_carcass_looks_like() {
    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, 16).expect("textures load");

    use crate::logic::chunk_manager::ChunkManager;
    use primitive_shared::animals::{carcass_at_stage, Species};
    use primitive_shared::lighting::LightMap;
    use primitive_shared::types::{
        Chunk, ChunkPos, BLOCK_AIR, BLOCK_GRASS, BLOCK_STONE, CHUNK_SIZE_X, CHUNK_SIZE_Z,
        CHUNK_VOLUME,
    };

    let pos = ChunkPos::new(0, 0);
    let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
    for z in 0..CHUNK_SIZE_Z {
        for x in 0..CHUNK_SIZE_X {
            blocks[Chunk::index(x, 0, z)] = BLOCK_STONE;
            blocks[Chunk::index(x, 1, z)] = BLOCK_GRASS;
        }
    }
    // Whole along one row, skinned along the next, and the skeleton
    // of each along a third -- two cells apart, which fits eight
    // animals in a sixteen-wide chunk. It was three apart while there
    // were six, and the seventh (the bird) ran off the edge of the
    // chunk and into the next row of cells. **Eight to a line, and the
    // rest two cells behind it**: with ten the ninth and tenth (the
    // antelope and the lion) would have run off the edge the same way.
    let cell = |i: usize, row: usize| Chunk::index(1 + (i % 8) * 2, 2, row + (i / 8) * 2);
    for (i, species) in Species::ALL.iter().enumerate() {
        blocks[cell(i, 3)] = carcass_at_stage(*species, 0);
        blocks[cell(i, 8)] = carcass_at_stage(*species, 1);
        blocks[cell(i, 13)] = primitive_shared::types::bones_of(*species);
    }
    // **The same meadow with every skeleton still a whole carcass**, so
    // the `bones_*` views are drawn a second time over what the bones
    // replace (`unrotted_bones_*`). The cell hashes the yaw, so the two
    // pictures from one eye show whether a carcass turns over as it
    // rots -- which the belly-down skeleton did: legs out both ways,
    // from a carcass whose legs lay out one.
    let mut unrotted = blocks.clone();
    for (i, species) in Species::ALL.iter().enumerate() {
        unrotted[cell(i, 13)] = carcass_at_stage(*species, 0);
    }
    let Ok(dir) = std::env::var("GPU_REPRO_DIR") else {
        println!("set GPU_REPRO_DIR to keep the pictures");
        return;
    };
    let _ = std::fs::create_dir_all(&dir);
    let views = [
        ("row", Vec3::new(8.5, 5.5, -2.0), Vec3::new(8.5, 2.0, 7.0)),
        ("close", Vec3::new(3.0, 3.6, 1.0), Vec3::new(5.5, 2.2, 4.5)),
        ("skinned", Vec3::new(3.0, 3.6, 13.5), Vec3::new(5.5, 2.2, 10.0)),
        // Straight down at a boar's belly: where the floor under a
        // carcass once had a hole with the sky in it.
        ("above", Vec3::new(8.0, 6.0, 4.01), Vec3::new(8.0, 2.0, 4.0)),
        // **The skeletons, from where a player stands.** The row
        // view above puts them twelve blocks off as white specks,
        // and a skeleton that reads as bones from there can still be
        // a white boar at arm's length -- which is what was
        // reported. Species::ALL order along x: hare 1.5, deer 3.5,
        // boar 5.5, wolf 7.5, sheep 9.5, bear 11.5, bird 13.5, zebra
        // 15.5 -- and the antelope and the lion two cells behind the
        // line, at 1.5 and 3.5.
        ("bones_row", Vec3::new(7.5, 4.4, 9.0), Vec3::new(7.5, 2.0, 13.5)),
        ("bones_close", Vec3::new(3.0, 3.6, 10.5), Vec3::new(5.0, 2.2, 13.5)),
        ("bones_boar", Vec3::new(4.2, 3.4, 11.6), Vec3::new(5.5, 2.2, 13.5)),
        // From outside the row, so the bear next door is not the
        // whole foreground.
        ("bones_bird", Vec3::new(14.9, 2.9, 12.4), Vec3::new(13.5, 2.1, 13.5)),
        ("bones_deer", Vec3::new(2.0, 3.4, 11.6), Vec3::new(3.5, 2.3, 13.5)),
        ("bones_wolf", Vec3::new(8.9, 3.3, 11.8), Vec3::new(7.5, 2.2, 13.5)),
        // Nose to the ribs: a line that survives this is in the
        // texture or the shader, and one that does not was a strip
        // two pixels wide being sampled.
        ("bones_boar_macro", Vec3::new(5.3, 2.95, 12.95), Vec3::new(5.5, 2.3, 13.5)),
        ("bones_wolf_macro", Vec3::new(7.3, 2.8, 13.0), Vec3::new(7.5, 2.25, 13.5)),
        ("bones_bear", Vec3::new(10.2, 3.6, 11.4), Vec3::new(11.5, 2.2, 13.5)),
        ("bones_above", Vec3::new(6.5, 5.8, 13.51), Vec3::new(6.5, 2.0, 13.5)),
        ("bones_behind", Vec3::new(9.5, 3.6, 16.8), Vec3::new(7.5, 2.2, 13.5)),
        // The savanna's three: the zebra at the end of the line, the
        // antelope and the lion behind it, seen from outside the chunk.
        ("bones_zebra", Vec3::new(13.4, 3.4, 11.4), Vec3::new(15.5, 2.2, 13.5)),
        ("bones_antelope_lion", Vec3::new(2.5, 3.8, 18.5), Vec3::new(2.5, 2.2, 15.5)),
    ];
    for (prefix, blocks) in [("carcass", blocks), ("unrotted", unrotted)] {
        let mut chunks = ChunkManager::new(4);
        chunks.insert(Chunk { pos, blocks });
        let mut light = LightMap::new();
        light.load_chunk(&chunks, pos);
        let mut cache = crate::engine::mesh::Neighbourhood::default();
        cache.fill(pos, &chunks, &light);
        let mut mesh = crate::engine::mesh::MeshBuffers::default();
        crate::engine::mesh::build_mesh(
            pos,
            &cache,
            &textures.face_layers(),
            &primitive_shared::worldgen::WorldGen::new(0),
            &mut mesh,
        );
        let indices = &mesh.indices[..mesh.leaf_end as usize];
        for (name, eye, at) in views {
            // The whole-carcass meadow is only for the skeletons' views.
            if prefix == "unrotted" && !name.starts_with("bones") {
                continue;
            }
            let picture = draw_at(device, queue, &textures, &mesh.vertices, indices, eye, at);
            let _ = picture.save(format!("{dir}/{prefix}_{name}.png"));
        }
    }
    println!("carcass pictures in {dir}");
}

/// **What a dead player looks like**, lying on a meadow beside a
/// carcass and the bones each becomes. A tool, not an assertion, for
/// the reason the carcass one is: the pose and the patches are
/// measured by `player_model`'s own tests, but whether a figure on
/// its side *reads* as a person is a thing somebody decides from a
/// picture.
///
/// The boar is in the row on purpose -- the body has to look like it
/// belongs in the same world as the animal lying next to it.
///
/// ```text
/// GPU_REPRO_DIR=shots cargo test -p primitive_client --lib     ///     what_a_dead_player_looks_like -- --ignored --nocapture
/// ```
#[test]
#[ignore = "a tool: needs a GPU; writes pictures of a body and its bones to GPU_REPRO_DIR"]
fn what_a_dead_player_looks_like() {
    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, 16).expect("textures load");

    use crate::logic::chunk_manager::ChunkManager;
    use primitive_shared::animals::{carcass_at_stage, Species};
    use primitive_shared::lighting::LightMap;
    use primitive_shared::types::{
        Chunk, ChunkPos, BLOCK_AIR, BLOCK_CORPSE, BLOCK_GRASS, BLOCK_REMAINS, BLOCK_STONE,
        CHUNK_SIZE_X, CHUNK_SIZE_Z, CHUNK_VOLUME,
    };

    let pos = ChunkPos::new(0, 0);
    let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
    for z in 0..CHUNK_SIZE_Z {
        for x in 0..CHUNK_SIZE_X {
            blocks[Chunk::index(x, 0, z)] = BLOCK_STONE;
            blocks[Chunk::index(x, 1, z)] = BLOCK_GRASS;
        }
    }
    // Three bodies four cells apart, so the yaw hash shows three
    // different lies of the same figure and none of them overlaps the
    // next; three sets of bones on the row behind, and a deer carcass
    // at the end of each for scale.
    for (i, at) in [3usize, 7, 11].iter().enumerate() {
        blocks[Chunk::index(*at, 2, 4)] = BLOCK_CORPSE;
        blocks[Chunk::index(*at, 2, 10)] = BLOCK_REMAINS;
        let _ = i;
    }
    blocks[Chunk::index(14, 2, 4)] = carcass_at_stage(Species::Deer, 0);
    blocks[Chunk::index(14, 2, 10)] = primitive_shared::types::bones_of(Species::Deer);

    let Ok(dir) = std::env::var("GPU_REPRO_DIR") else {
        println!("set GPU_REPRO_DIR to keep the pictures");
        return;
    };
    let _ = std::fs::create_dir_all(&dir);
    let mut chunks = ChunkManager::new(4);
    chunks.insert(Chunk { pos, blocks });
    let mut light = LightMap::new();
    light.load_chunk(&chunks, pos);
    let mut cache = crate::engine::mesh::Neighbourhood::default();
    cache.fill(pos, &chunks, &light);
    let mut mesh = crate::engine::mesh::MeshBuffers::default();
    crate::engine::mesh::build_mesh(
        pos,
        &cache,
        &textures.face_layers(),
        &primitive_shared::worldgen::WorldGen::new(0),
        &mut mesh,
    );
    let indices = &mesh.indices[..mesh.leaf_end as usize];
    for (name, eye, at) in [
        // The angle a player actually meets one at: walking up to it,
        // eyes at 1.7 above a floor at 2.
        ("body_walk_up", Vec3::new(3.5, 3.7, 0.5), Vec3::new(3.5, 2.2, 4.5)),
        ("body_close", Vec3::new(2.0, 3.0, 2.6), Vec3::new(3.5, 2.2, 4.5)),
        // Two of the three, from a step away and half above: the
        // angle a figure is judged from, and two different lies of it
        // because the yaw is hashed from the cell.
        ("body_portrait", Vec3::new(5.1, 3.2, 6.1), Vec3::new(3.5, 2.15, 4.5)),
        ("body_portrait_2", Vec3::new(9.1, 3.2, 6.1), Vec3::new(7.5, 2.15, 4.5)),
        ("body_above", Vec3::new(3.5, 5.5, 4.51), Vec3::new(3.5, 2.0, 4.5)),
        ("body_row", Vec3::new(7.5, 4.6, -1.0), Vec3::new(7.5, 2.1, 4.5)),
        ("bones_walk_up", Vec3::new(3.5, 3.7, 6.5), Vec3::new(3.5, 2.2, 10.5)),
        ("bones_close", Vec3::new(2.0, 3.0, 8.6), Vec3::new(3.5, 2.2, 10.5)),
        ("bones_above", Vec3::new(3.5, 5.5, 10.51), Vec3::new(3.5, 2.0, 10.5)),
        // A body and a deer, one behind the other, from far enough
        // off that both are small: the test of whether the figure
        // still reads as a person at the distance you spot it from.
        ("body_and_deer", Vec3::new(14.0, 4.2, -3.0), Vec3::new(11.0, 2.2, 5.0)),
    ] {
        let picture = draw_at(device, queue, &textures, &mesh.vertices, indices, eye, at);
        let _ = picture.save(format!("{dir}/dead_{name}.png"));
    }
    println!("dead-player pictures in {dir}");
}

/// **The 257th picture, drawn.**
///
/// Every other guard on this change is arithmetic: the vertex
/// round-trips a layer above 255, the merge key round-trips it, the
/// shader declares the same constants. None of them would notice a
/// shader that read the ninth bit and threw it away, or a driver
/// that gave us an array of 512 and sampled the first 256 of it.
/// This one asks the card to draw the picture and looks at the
/// pixel.
///
/// Two layers, not one, and told apart by *hue*: shading multiplies
/// brightness, so a test that compared levels would be a test of the
/// light. Layer 43 is red and layer 299 is blue -- and 299 & 0xFF is
/// 43, which is precisely the confusion an eight-bit field makes, so
/// the pair fails loudly in the one direction that matters.
#[test]
fn a_face_naming_a_layer_past_the_old_ceiling_gets_that_picture() {
    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let mut textures = TextureManager::load(device, queue, assets, 1).expect("textures load");

    // The array the game cannot have yet: deeper than the pack, with
    // one flat colour a layer, so what comes back names the layer it
    // came from.
    const DEEP: u32 = 300;
    const RED: u32 = 43;
    const BLUE: u32 = 299;
    let side = textures.resolution;
    let deep = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("a deeper array than the pack"),
        size: wgpu::Extent3d {
            width: side,
            height: side,
            depth_or_array_layers: DEEP,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    for layer in 0..DEEP {
        let colour: [u8; 4] = match layer {
            RED => [230, 20, 20, 255],
            BLUE => [20, 20, 230, 255],
            _ => [120, 120, 120, 255],
        };
        let plane: Vec<u8> =
            colour.iter().copied().cycle().take((side * side * 4) as usize).collect();
        queue.write_texture(
            wgpu::ImageCopyTexture {
                texture: &deep,
                mip_level: 0,
                origin: wgpu::Origin3d { x: 0, y: 0, z: layer },
                aspect: wgpu::TextureAspect::All,
            },
            &plane,
            wgpu::ImageDataLayout {
                offset: 0,
                bytes_per_row: Some(4 * side),
                rows_per_image: Some(side),
            },
            wgpu::Extent3d {
                width: side,
                height: side,
                depth_or_array_layers: 1,
            },
        );
    }
    textures.texture_view = deep.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    });

    // A real meshed floor rather than a hand-made quad: the layer
    // has to survive the mesher's merge as well as the vertex, and
    // a flat floor is the most merged surface the game has.
    use crate::logic::chunk_manager::ChunkManager;
    use primitive_shared::lighting::LightMap;
    use primitive_shared::types::{
        Chunk, ChunkPos, BLOCK_AIR, BLOCK_STONE, CHUNK_SIZE_X, CHUNK_SIZE_Z, CHUNK_VOLUME,
    };
    let pos = ChunkPos::new(0, 0);
    let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
    for z in 0..CHUNK_SIZE_Z {
        for x in 0..CHUNK_SIZE_X {
            blocks[Chunk::index(x, 0, z)] = BLOCK_STONE;
        }
    }
    let mut chunks = ChunkManager::new(4);
    chunks.insert(Chunk { pos, blocks });
    let mut light = LightMap::new();
    light.load_chunk(&chunks, pos);
    let mut cache = crate::engine::mesh::Neighbourhood::default();
    cache.fill(pos, &chunks, &light);
    let mut mesh = crate::engine::mesh::MeshBuffers::default();
    crate::engine::mesh::build_mesh(
        pos,
        &cache,
        &textures.face_layers(),
        &primitive_shared::worldgen::WorldGen::new(0),
        &mut mesh,
    );
    let indices = &mesh.indices[..mesh.leaf_end as usize];

    // The same floor, repainted: only the layer changes, and it goes
    // in through the same constructor the mesher uses.
    let repainted = |layer: u32| -> Vec<Vertex> {
        mesh.vertices
            .iter()
            .map(|v| Vertex::tinted(v.position, v.uv(), layer, v.light(), 0))
            .collect()
    };

    let eye = Vec3::new(8.5, 6.0, 8.5);
    let at = Vec3::new(8.5, 1.0, 8.0);
    let look = |layer: u32| -> [u8; 3] {
        let picture = draw_world(
            device,
            queue,
            &textures,
            &repainted(layer),
            indices,
            &[],
            &[],
            eye,
            at,
            wgpu::Color::BLACK,
        );
        let p = picture.get_pixel(picture.width() / 2, picture.height() / 2).0;
        [p[0], p[1], p[2]]
    };

    let red = look(RED);
    assert!(
        red[0] > red[2] + 20,
        "layer {RED} should draw red and drew {red:?}"
    );
    let blue = look(BLUE);
    assert!(
        blue[2] > blue[0] + 20,
        "layer {BLUE} should draw blue and drew {blue:?} -- a layer past 255 lost its              ninth bit and came back as layer {}",
        BLUE & 0xFF
    );
}

/// Draws a trunk wearing a shelf on each of its four sides.
///
/// ```text
/// GPU_REPRO_DIR=shots cargo test -p primitive_client --lib     ///     what_a_bracket_fungus_looks_like -- --ignored --nocapture
/// ```
///
/// A tool, because the block only ever exists stuck to wood and
/// there is no way to look at one except by finding a deadfall. It
/// earned its place the first time it ran: three shelves hugged the
/// bark and the fourth hung in the air a cell away, which was a
/// mistake in *this scene* -- the cells were typed in by hand
/// instead of asked of `support_at` -- and it took one picture to
/// see and one line to fix. The scene derives every cell now.
#[test]
#[ignore = "a tool: needs a GPU; draws the bracket fungus"]
fn what_a_bracket_fungus_looks_like() {
    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, 16).expect("textures load");

    use crate::logic::chunk_manager::ChunkManager;
    use primitive_shared::lighting::LightMap;
    use primitive_shared::types::{
        faced, Facing, Chunk, ChunkPos, BLOCK_AIR, BLOCK_BRACKET_FUNGUS, BLOCK_DIRT,
        BLOCK_GRASS, BLOCK_LOG, CHUNK_SIZE_X, CHUNK_SIZE_Z, CHUNK_VOLUME,
    };
    let pos = ChunkPos::new(0, 0);
    let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
    for z in 0..CHUNK_SIZE_Z {
        for x in 0..CHUNK_SIZE_X {
            blocks[Chunk::index(x, 0, z)] = BLOCK_DIRT;
            blocks[Chunk::index(x, 1, z)] = BLOCK_GRASS;
        }
    }
    // A standing trunk with a shelf on each of its four sides.
    for y in 2..7 {
        blocks[Chunk::index(8, y, 8)] = BLOCK_LOG;
    }
    for (facing, y) in [
        (Facing::North, 4i32),
        (Facing::East, 5),
        (Facing::South, 3),
        (Facing::West, 4),
    ] {
        // The cell is derived, never typed in: the shelf sits where
        // its own support rule says the trunk is one step away.
        let block = faced(BLOCK_BRACKET_FUNGUS, facing);
        let (dx, _, dz) = primitive_shared::types::support_at(block);
        let (sx, sz) = (8 - dx, 8 - dz);
        blocks[Chunk::index(sx as usize, y as usize, sz as usize)] = block;
    }
    let mut chunks = ChunkManager::new(4);
    chunks.insert(Chunk { pos, blocks });
    let mut light = LightMap::new();
    light.load_chunk(&chunks, pos);
    let mut cache = crate::engine::mesh::Neighbourhood::default();
    cache.fill(pos, &chunks, &light);
    let mut mesh = crate::engine::mesh::MeshBuffers::default();
    crate::engine::mesh::build_mesh(
        pos,
        &cache,
        &textures.face_layers(),
        &primitive_shared::worldgen::WorldGen::new(0),
        &mut mesh,
    );
    let indices = &mesh.indices[..mesh.leaf_end as usize];
    for (name, eye) in [
        ("close", Vec3::new(11.5, 4.6, 11.5)),
        ("side", Vec3::new(8.5, 4.4, 12.5)),
    ] {
        let picture = draw_world(
            device, queue, &textures, &mesh.vertices, indices, &[], &[],
            eye, Vec3::new(8.5, 4.2, 8.5), wgpu::Color { r: 0.42, g: 0.55, b: 0.75, a: 1.0 },
        );
        let _ = picture.save(format!("{out}/bracket_{name}.png"));
    }
    println!("bracket pictures in {out}");
}

/// Cotton at every stage, the dead crop frost leaves, and ripe wheat
/// beside them for comparison -- on farmland either side of a channel,
/// with a stand of wild cotton on the turf behind.
///
/// ```text
/// GPU_REPRO_DIR=shots cargo test -p primitive_client --release --lib \
///     what_a_cotton_field_looks_like -- --ignored --nocapture
/// ```
///
/// A tool, because every one of these pictures was made by recolouring
/// another plant's, and "the bolls read as bolls, the wild stand reads
/// as wild and the frozen crop reads as dead" is a claim about a
/// picture -- the way a boll ends up looking like a wheat ear gone grey
/// is invisible in a sixteen-texel file and obvious in a field.
#[test]
#[ignore = "a tool: needs a GPU; draws a cotton field"]
fn what_a_cotton_field_looks_like() {
    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, 16).expect("textures load");

    use crate::logic::chunk_manager::ChunkManager;
    use primitive_shared::lighting::LightMap;
    use primitive_shared::types::{
        Chunk, ChunkPos, BLOCK_AIR, BLOCK_COTTON_PLANT, BLOCK_COTTON_RIPE, BLOCK_COTTON_SEEDS,
        BLOCK_DIRT, BLOCK_FARMLAND, BLOCK_GRASS, BLOCK_WATER, BLOCK_WHEAT, BLOCK_WHEAT_RIPE,
        BLOCK_WILD_COTTON, BLOCK_WITHERED_CROP, CHUNK_SIZE_X, CHUNK_SIZE_Z, CHUNK_VOLUME,
    };
    let pos = ChunkPos::new(0, 0);
    let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
    for z in 0..CHUNK_SIZE_Z {
        for x in 0..CHUNK_SIZE_X {
            blocks[Chunk::index(x, 0, z)] = BLOCK_DIRT;
            blocks[Chunk::index(x, 1, z)] = BLOCK_GRASS;
        }
    }
    for x in 2..=13 {
        for z in 6..=10 {
            blocks[Chunk::index(x, 1, z)] = BLOCK_FARMLAND;
        }
        blocks[Chunk::index(x, 1, 8)] = BLOCK_WATER;
    }
    // Front row: the chain in order, then the frost, then wheat.
    for (from, to, stage) in [
        (2, 3, BLOCK_COTTON_SEEDS),
        (4, 5, BLOCK_COTTON_PLANT),
        (6, 8, BLOCK_COTTON_RIPE),
        (9, 10, BLOCK_WITHERED_CROP),
        (11, 13, BLOCK_WHEAT_RIPE),
    ] {
        for x in from..=to {
            blocks[Chunk::index(x, 2, 9)] = stage;
        }
    }
    // Back row: the same things in blocks of three, which is how a
    // field is actually seen -- in rows, not one of each.
    for (from, to, stage) in [
        (2, 4, BLOCK_COTTON_RIPE),
        (5, 7, BLOCK_COTTON_PLANT),
        (8, 10, BLOCK_WITHERED_CROP),
        (11, 13, BLOCK_WHEAT),
    ] {
        for x in from..=to {
            blocks[Chunk::index(x, 2, 7)] = stage;
        }
    }
    for x in 3..=7 {
        blocks[Chunk::index(x, 2, 3)] = BLOCK_WILD_COTTON;
    }
    let mut chunks = ChunkManager::new(4);
    chunks.insert(Chunk { pos, blocks });
    let mut light = LightMap::new();
    light.load_chunk(&chunks, pos);
    let mut cache = crate::engine::mesh::Neighbourhood::default();
    cache.fill(pos, &chunks, &light);
    let mut mesh = crate::engine::mesh::MeshBuffers::default();
    crate::engine::mesh::build_mesh(
        pos,
        &cache,
        &textures.face_layers(),
        &primitive_shared::worldgen::WorldGen::new(0),
        &mut mesh,
    );
    // Through the sprites, not only the leaves: every plant here is a
    // cross, and crosses are drawn after `leaf_end`.
    let indices = &mesh.indices[..mesh.sprite_end as usize];
    // **Through the cutout entry point, not `draw_world`.** That helper
    // draws with `fs_solid`, which has no `discard`, so the first run of
    // this tool put every plant -- the ripe wheat that has shipped for
    // years as well as the cotton -- on an opaque white card, and read as
    // a texture fault that is not there. A plant is drawn by the game
    // through `fs_cutout`, and the picture has to be taken the same way.
    for (name, eye, look) in [
        ("cotton_field", Vec3::new(8.0, 4.8, 15.5), Vec3::new(8.0, 2.2, 7.0)),
        ("cotton_close", Vec3::new(6.5, 3.1, 11.8), Vec3::new(6.5, 2.4, 8.5)),
        ("cotton_frost", Vec3::new(10.0, 3.0, 11.5), Vec3::new(10.0, 2.4, 8.0)),
        ("cotton_wild", Vec3::new(5.0, 3.0, 6.8), Vec3::new(5.0, 2.4, 3.5)),
    ] {
        let picture = draw_terrain_as(
            device, queue, &textures, &mesh.vertices, indices, &[], &[],
            eye, look, wgpu::Color { r: 0.42, g: 0.55, b: 0.75, a: 1.0 },
            "fs_cutout", 1,
        );
        let _ = picture.save(format!("{out}/{name}.png"));
    }
    println!("cotton pictures in {out}");
}

/// Fires in the ground -- every stage of a pit kiln, a charcoal pit, a
/// heap of charcoal and a firepit -- through the real shader.
///
/// ```text
/// GPU_REPRO_DIR=C:/absolute/shots cargo test -p primitive_client --lib \
///     what_the_fires_in_the_ground_look_like -- --ignored --nocapture
/// ```
///
/// **Give `GPU_REPRO_DIR` an absolute directory**: a test runs in the
/// crate's own directory, and a relative one lands the pictures there.
///
/// One chunk of turf with the pits dug into it, in the order the
/// player's rules lay a kiln: an empty pit, two raw pots, four fired
/// ones, three fibre and eight, five logs and eight, and one alight; then
/// a trench of two log piles, a pile alight, a heap of charcoal and a
/// firepit on the grass. Each from the rim by day, the burning kiln and
/// the firepit at night as well, and the whole row from above.
///
/// Through `fs_cutout` and up to `sprite_end`, because the flame over a
/// burning kiln is a sprite, and `fs_solid` would draw it on an opaque
/// card -- see the note in `what_cotton_looks_like`.
#[test]
#[ignore = "a tool: needs a GPU; writes pictures of the pit kilns, charcoal pit and firepit to GPU_REPRO_DIR"]
fn what_the_fires_in_the_ground_look_like() {
    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let Ok(out) = std::env::var("GPU_REPRO_DIR") else {
        println!("set GPU_REPRO_DIR to an absolute directory to keep the pictures");
        return;
    };
    std::fs::create_dir_all(&out).expect("output directory");
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, 16).expect("textures load");

    use crate::logic::chunk_manager::ChunkManager;
    use primitive_shared::lighting::LightMap;
    use primitive_shared::pit::{charcoal_pile, log_pile, log_pile_lit, Stage};
    use primitive_shared::types::{
        Chunk, ChunkPos, BLOCK_AIR, BLOCK_DIRT, BLOCK_FIREPIT_LIT, BLOCK_GRASS, BLOCK_STONE,
        CHUNK_SIZE_X, CHUNK_SIZE_Z, CHUNK_VOLUME,
    };

    let pos = ChunkPos::new(0, 0);
    let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
    for z in 0..CHUNK_SIZE_Z {
        for x in 0..CHUNK_SIZE_X {
            blocks[Chunk::index(x, 0, z)] = BLOCK_STONE;
            blocks[Chunk::index(x, 1, z)] = BLOCK_DIRT;
            blocks[Chunk::index(x, 2, z)] = BLOCK_DIRT;
            blocks[Chunk::index(x, 3, z)] = BLOCK_GRASS;
        }
    }
    // The pits are the turf's own cells, one deep, a column of turf
    // between each and the next.
    const GROUND: usize = 3;
    let row: [(usize, usize, primitive_shared::types::BlockId, &str); 8] = [
        (1, 6, BLOCK_AIR, "pit_1_empty"),
        (3, 6, Stage::Pottery { pieces: 2, fired: false }.block(), "pit_2_pottery_raw"),
        (5, 6, Stage::Fibre(3).block(), "pit_3_hay_3"),
        (7, 6, Stage::Fibre(8).block(), "pit_4_hay_8"),
        (9, 6, Stage::Logs(5).block(), "pit_5_logs_5"),
        (11, 6, Stage::Logs(8).block(), "pit_6_logs_8"),
        (13, 6, Stage::Burning.block(), "pit_7_burning"),
        (3, 11, Stage::Pottery { pieces: 4, fired: true }.block(), "pit_8_pottery_fired"),
    ];
    for &(x, z, block, _) in &row {
        blocks[Chunk::index(x, GROUND, z)] = block;
    }
    // The charcoal pit: a trench of two piles, a pile alight, the heap
    // one leaves. And a firepit alight on the grass.
    blocks[Chunk::index(7, GROUND, 11)] = log_pile(8);
    blocks[Chunk::index(8, GROUND, 11)] = log_pile(8);
    blocks[Chunk::index(10, GROUND, 11)] = log_pile_lit(8);
    blocks[Chunk::index(12, GROUND, 11)] = charcoal_pile(4);
    blocks[Chunk::index(14, GROUND + 1, 11)] = BLOCK_FIREPIT_LIT;

    let mut chunks = ChunkManager::new(4);
    chunks.insert(Chunk { pos, blocks });
    let mut light = LightMap::new();
    light.load_chunk(&chunks, pos);
    let mut cache = crate::engine::mesh::Neighbourhood::default();
    cache.fill(pos, &chunks, &light);
    let mut mesh = crate::engine::mesh::MeshBuffers::default();
    crate::engine::mesh::build_mesh(
        pos,
        &cache,
        &textures.face_layers(),
        &primitive_shared::worldgen::WorldGen::new(0),
        &mut mesh,
    );
    let indices = &mesh.indices[..mesh.sprite_end as usize];
    let shoot = |name: &str, eye: Vec3, at: Vec3, hour: f32| {
        let night = !(0.25..0.75).contains(&hour);
        let backdrop = if night {
            wgpu::Color { r: 0.02, g: 0.03, b: 0.06, a: 1.0 }
        } else {
            wgpu::Color { r: 0.62, g: 0.76, b: 0.92, a: 1.0 }
        };
        let picture = draw_terrain_lit(
            device, queue, &textures, &mesh.vertices, indices, &[], &[], eye, at, backdrop,
            "fs_cutout", 1, Some(hour),
        );
        let path = format!("{out}/{name}.png");
        let _ = picture.save(&path);
        println!("{path}");
    };

    let rim = |x: usize, z: usize| {
        let (x, z) = (x as f32 + 0.5, z as f32 + 0.5);
        (Vec3::new(x + 0.9, GROUND as f32 + 2.4, z + 1.9), Vec3::new(x, GROUND as f32 + 0.35, z))
    };
    for &(x, z, _, name) in &row {
        let (eye, at) = rim(x, z);
        shoot(name, eye, at, 0.5);
    }
    let (eye, at) = rim(13, 6);
    shoot("pit_7_burning_night", eye, at, 0.0);
    shoot(
        "charcoal_pit",
        Vec3::new(8.8, GROUND as f32 + 2.8, 14.2),
        Vec3::new(9.0, GROUND as f32 + 0.5, 11.5),
        0.5,
    );
    let (eye, at) = rim(12, 11);
    shoot("charcoal_heap", eye, at, 0.5);
    let (eye, at) = rim(14, 11);
    shoot("firepit", eye + Vec3::Y, at + Vec3::Y, 0.5);
    shoot("firepit_night", eye + Vec3::Y, at + Vec3::Y, 0.0);
    shoot(
        "overview",
        Vec3::new(8.0, GROUND as f32 + 9.0, 19.0),
        Vec3::new(8.0, GROUND as f32, 8.5),
        0.5,
    );
    println!("fires in the ground: pictures in {out}");
}

/// Piles of logs of one, four and eight, in oak and in birch, through
/// the real shader at the player's field of view and anisotropy.
///
/// ```text
/// GPU_REPRO_DIR=C:/absolute/shots/log_pile cargo test -p primitive_client --lib \
///     what_a_log_pile_looks_like -- --ignored --nocapture
/// ```
///
/// The report was "у дровницы непонятная текстура": a pile was a cube
/// wearing one log's end picture on its sides, which reads as a strange
/// block rather than wood. Each pile from standing height at its ends
/// and at its side, a trench of two full piles side by side, a pile
/// alight beside them, and the whole yard from above.
#[test]
#[ignore = "a tool: needs a GPU; writes pictures of log piles to GPU_REPRO_DIR"]
fn what_a_log_pile_looks_like() {
    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let Ok(out) = std::env::var("GPU_REPRO_DIR") else {
        println!("set GPU_REPRO_DIR to an absolute directory to keep the pictures");
        return;
    };
    std::fs::create_dir_all(&out).expect("output directory");
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, 16).expect("textures load");

    use crate::logic::chunk_manager::ChunkManager;
    use primitive_shared::lighting::LightMap;
    use primitive_shared::pit::{log_pile, log_pile_lit};
    use primitive_shared::types::{
        in_wood, Chunk, ChunkPos, BLOCK_AIR, BLOCK_DIRT, BLOCK_GRASS, BLOCK_STONE, CHUNK_SIZE_X, CHUNK_SIZE_Z,
        CHUNK_VOLUME,
    };

    let pos = ChunkPos::new(0, 0);
    let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
    for z in 0..CHUNK_SIZE_Z {
        for x in 0..CHUNK_SIZE_X {
            blocks[Chunk::index(x, 0, z)] = BLOCK_STONE;
            blocks[Chunk::index(x, 1, z)] = BLOCK_DIRT;
            blocks[Chunk::index(x, 2, z)] = BLOCK_DIRT;
            blocks[Chunk::index(x, 3, z)] = BLOCK_GRASS;
        }
    }
    const ON: usize = 4;
    // Oak is wood 0 and birch wood 1 (`wood::WOODS`): the darkest bark
    // and the palest, so a pile that lost its wood shows at once.
    let mut piles = Vec::new();
    for (wood, z, name) in [(0, 5, "oak"), (1, 10, "birch")] {
        for (logs, x) in [(1u8, 3usize), (4, 7), (8, 11)] {
            blocks[Chunk::index(x, ON, z)] = in_wood(log_pile(logs), wood);
            piles.push((x, z, format!("{name}_{logs}")));
        }
    }
    // A trench of two full piles and one alight beside them.
    blocks[Chunk::index(3, ON, 14)] = log_pile(8);
    blocks[Chunk::index(4, ON, 14)] = log_pile(8);
    blocks[Chunk::index(5, ON, 14)] = in_wood(log_pile(8), 1);
    blocks[Chunk::index(7, ON, 14)] = log_pile_lit(8);

    let mut chunks = ChunkManager::new(4);
    chunks.insert(Chunk { pos, blocks });
    let mut light = LightMap::new();
    light.load_chunk(&chunks, pos);
    let mut cache = crate::engine::mesh::Neighbourhood::default();
    cache.fill(pos, &chunks, &light);
    let mut mesh = crate::engine::mesh::MeshBuffers::default();
    crate::engine::mesh::build_mesh(
        pos,
        &cache,
        &textures.face_layers(),
        &primitive_shared::worldgen::WorldGen::new(0),
        &mut mesh,
    );
    let indices = &mesh.indices[..mesh.sprite_end as usize];
    let shoot = |name: &str, eye: Vec3, at: Vec3| {
        let backdrop = wgpu::Color { r: 0.62, g: 0.76, b: 0.92, a: 1.0 };
        let picture = draw_terrain_lit(
            device, queue, &textures, &mesh.vertices, indices, &[], &[], eye, at, backdrop, "fs_cutout", 1,
            Some(0.4),
        );
        let path = format!("{out}/{name}.png");
        let _ = picture.save(&path);
        println!("{path}");
    };

    // A player's eye is 1.6 over the floor they stand on, two cells off.
    let eye_y = ON as f32 + 1.6;
    for (x, z, name) in &piles {
        let middle = Vec3::new(*x as f32 + 0.5, ON as f32 + 0.35, *z as f32 + 0.5);
        // Along z the logs show their ends; along x, their bark. Then the
        // other two sides, which is where a face wound backwards or a
        // picture mirrored the wrong way shows.
        shoot(&format!("{name}_ends"), Vec3::new(middle.x + 0.7, eye_y, middle.z + 2.0), middle);
        shoot(&format!("{name}_side"), Vec3::new(middle.x + 2.0, eye_y, middle.z - 0.6), middle);
        shoot(&format!("{name}_ends_north"), Vec3::new(middle.x - 0.7, eye_y, middle.z - 2.0), middle);
        shoot(&format!("{name}_side_west"), Vec3::new(middle.x - 2.0, eye_y, middle.z + 0.6), middle);
    }
    let trench = Vec3::new(5.0, ON as f32 + 0.5, 14.5);
    shoot("trench_ends", Vec3::new(5.4, eye_y, 17.0), trench);
    shoot("trench_side", Vec3::new(9.6, eye_y, 13.0), trench);
    shoot("yard", Vec3::new(7.5, ON as f32 + 7.0, 19.0), Vec3::new(7.5, ON as f32, 9.0));
    println!("log piles: pictures in {out}");
}

/// Furniture, and the render faults reported around it, through the
/// real shader.
///
/// ```text
/// GPU_REPRO_DIR=C:/absolute/shots cargo test -p primitive_client --lib \
///     what_furniture_looks_like -- --ignored --nocapture
/// ```
///
/// Three scenes, each the frame a report came with. The test world's
/// gallery from above, at the cell of the straw bed: a heap of fibre
/// standing in a square of sky. A camp at midnight: a piece of
/// furniture drawn black beside lit blocks, and a stone face split
/// into two triangles of different brightness. And the furniture from
/// four sides and above, by day, which is where a stretched board or a
/// box wound inside out shows.
///
/// Also prints the light the map holds in every model's cell and the
/// air above it, because "the model is black" is a claim about those
/// two numbers before it is a claim about the shader.
#[test]
#[ignore = "a tool: needs a GPU; draws the furniture and a camp at night"]
fn what_furniture_looks_like() {
    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, 16).expect("textures load");

    use crate::logic::chunk_manager::ChunkManager;
    use primitive_shared::lighting::LightMap;
    use primitive_shared::types::{
        Chunk, ChunkPos, BLOCK_AIR, BLOCK_BARREL, BLOCK_BED, BLOCK_CAMPFIRE_LIT,
        BLOCK_COBBLESTONE, BLOCK_DIRT, BLOCK_DRYING_RACK, BLOCK_GRASS, BLOCK_JUG, BLOCK_STONE,
        BLOCK_STOOL, BLOCK_STRAW_BED, BLOCK_TABLE, CHUNK_SIZE_X, CHUNK_SIZE_Z, CHUNK_VOLUME,
    };

    let mesh_of = |chunks: &ChunkManager, light: &LightMap, pos: ChunkPos| {
        let mut cache = crate::engine::mesh::Neighbourhood::default();
        cache.fill(pos, chunks, light);
        let mut mesh = crate::engine::mesh::MeshBuffers::default();
        crate::engine::mesh::build_mesh(
            pos,
            &cache,
            &textures.face_layers(),
            &primitive_shared::worldgen::WorldGen::new(0),
            &mut mesh,
        );
        mesh
    };
    let day_sky = wgpu::Color { r: 0.62, g: 0.76, b: 0.92, a: 1.0 };
    let night_sky = wgpu::Color { r: 0.02, g: 0.03, b: 0.06, a: 1.0 };
    let shoot = |name: &str, mesh: &crate::engine::mesh::MeshBuffers, eye: Vec3, at: Vec3, hour: Option<f32>| {
        let backdrop = if hour.is_some_and(|h| !(0.25..0.75).contains(&h)) { night_sky } else { day_sky };
        let picture = draw_terrain_lit(
            device, queue, &textures, &mesh.vertices, &mesh.indices[..mesh.leaf_end as usize],
            &[], &[], eye, at, backdrop, "fs_solid", 1, hour,
        );
        let _ = picture.save(format!("{out}/{name}.png"));
    };

    // ---- the gallery, where the straw bed stands ----
    {
        let index = primitive_shared::types::PLACEABLE_BLOCKS
            .iter()
            .position(|&b| b == BLOCK_STRAW_BED)
            .expect("the straw bed is in the gallery") as i32;
        // `showcase::gallery` at `plot(-1, 0)`, eleven to a row.
        let (gx, gz) = (-8 - 5 + index % 11, 8 - 4 + (index / 11) * 2);
        let gy = primitive_shared::showcase::GROUND_Y + 1;
        let (pos, lx, lz) = ChunkPos::from_global(gx, gz);
        let mut chunks = ChunkManager::new(4);
        for dx in -1..=1 {
            for dz in -1..=1 {
                chunks.insert(primitive_shared::showcase::generate_chunk(ChunkPos::new(pos.x + dx, pos.z + dz)));
            }
        }
        let mut light = LightMap::new();
        for dx in -1..=1 {
            for dz in -1..=1 {
                light.load_chunk(&chunks, ChunkPos::new(pos.x + dx, pos.z + dz));
            }
        }
        let mesh = mesh_of(&chunks, &light, pos);
        let (lx, ly, lz) = (lx as f32 + 0.5, gy as f32, lz as f32 + 0.5);
        println!("gallery: straw bed at world ({gx}, {gy}, {gz}), chunk-local ({lx}, {lz})");
        // Which blocks stand round it, so a square of sky in the picture
        // can be named rather than guessed at.
        for dz in [-2, 0] {
            let row: Vec<&str> = (-3..=3)
                .map(|dx| primitive_shared::types::block_name(chunks.block_at(gx + dx, gy, gz + dz).unwrap_or(0)))
                .collect();
            println!("gallery row z {:>3}: {}", gz + dz, row.join(" | "));
        }
        shoot("gallery_straw_bed_above", &mesh, Vec3::new(lx + 0.4, ly + 3.2, lz + 2.4), Vec3::new(lx, ly, lz), None);
        shoot("gallery_straw_bed_row", &mesh, Vec3::new(lx - 3.0, ly + 2.2, lz + 3.5), Vec3::new(lx + 1.5, ly, lz), None);
    }

    // ---- a camp on open grass ----
    let pos = ChunkPos::new(0, 0);
    let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
    for z in 0..CHUNK_SIZE_Z {
        for x in 0..CHUNK_SIZE_X {
            blocks[Chunk::index(x, 0, z)] = BLOCK_STONE;
            blocks[Chunk::index(x, 1, z)] = BLOCK_DIRT;
            blocks[Chunk::index(x, 2, z)] = BLOCK_DIRT;
            blocks[Chunk::index(x, 3, z)] = BLOCK_GRASS;
        }
    }
    const Y: usize = 4;
    let models: Vec<(usize, usize, primitive_shared::types::BlockId)> = furniture_row();
    for &(x, z, block) in &models {
        blocks[Chunk::index(x, Y, z)] = block;
    }
    for (x, z, block) in [
        (5, 9, BLOCK_COBBLESTONE),
        (9, 9, BLOCK_COBBLESTONE),
        (11, 7, BLOCK_COBBLESTONE),
        (8, 12, BLOCK_CAMPFIRE_LIT),
    ] {
        blocks[Chunk::index(x, Y, z)] = block;
    }
    let _ = (BLOCK_BED, BLOCK_STOOL, BLOCK_TABLE, BLOCK_DRYING_RACK, BLOCK_BARREL, BLOCK_JUG);
    let mut chunks = ChunkManager::new(4);
    chunks.insert(Chunk { pos, blocks });
    let mut light = LightMap::new();
    light.load_chunk(&chunks, pos);
    for &(x, z, block) in &models {
        let (x, y, z) = (x as i32, Y as i32, z as i32);
        println!(
            "{:>14} cell sky {:>2} block {:>2} | above sky {:>2} block {:>2}",
            primitive_shared::types::block_name(block),
            light.sky(x, y, z),
            light.block(x, y, z),
            light.sky(x, y + 1, z),
            light.block(x, y + 1, z),
        );
    }
    let mesh = mesh_of(&chunks, &light, pos);
    for (hour, tag) in [(Some(0.0), "night"), (Some(0.5), "noon")] {
        shoot(&format!("camp_{tag}"), &mesh, Vec3::new(8.0, 6.6, 15.0), Vec3::new(8.0, 4.2, 8.0), hour);
        shoot(&format!("camp_{tag}_stone"), &mesh, Vec3::new(7.3, 5.6, 11.2), Vec3::new(8.8, 4.4, 8.6), hour);
        shoot(&format!("camp_{tag}_back"), &mesh, Vec3::new(8.0, 6.4, 2.0), Vec3::new(8.0, 4.2, 8.5), hour);
    }
    // Each piece from four sides and from above, by flat day light.
    for &(x, z, block) in &models {
        let at = Vec3::new(x as f32 + 0.5, Y as f32 + 0.35, z as f32 + 0.5);
        let name = primitive_shared::types::block_name(block);
        for (side, offset) in [
            ("n", Vec3::new(0.35, 0.9, -1.6)),
            ("e", Vec3::new(1.6, 0.9, 0.35)),
            ("s", Vec3::new(-0.35, 0.9, 1.6)),
            ("w", Vec3::new(-1.6, 0.9, -0.35)),
            ("top", Vec3::new(0.2, 2.2, 0.9)),
        ] {
            shoot(&format!("{name}_{x}_{side}"), &mesh, at + offset, at, None);
        }
    }
    // ---- the edge of a fire's reach, at night ----
    //
    // Racks and stones in a line stepping away from a lit fire, so one
    // of the racks stands where its light runs out: the frame of a
    // report of a rack drawn pitch black between two lit blocks.
    {
        use primitive_shared::types::{faced, Facing, BLOCK_GRASS, BLOCK_STONE};
        let pos = ChunkPos::new(0, 0);
        let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
        for z in 0..CHUNK_SIZE_Z {
            for x in 0..CHUNK_SIZE_X {
                blocks[Chunk::index(x, 0, z)] = BLOCK_STONE;
                blocks[Chunk::index(x, 1, z)] = BLOCK_GRASS;
            }
        }
        blocks[Chunk::index(1, 2, 8)] = BLOCK_CAMPFIRE_LIT;
        for x in (5..15).step_by(2) {
            blocks[Chunk::index(x, 2, 8)] = faced(BLOCK_DRYING_RACK, Facing::South);
            blocks[Chunk::index(x + 1, 2, 8)] = BLOCK_STONE;
        }
        let mut chunks = ChunkManager::new(4);
        chunks.insert(Chunk { pos, blocks });
        let mut light = LightMap::new();
        light.load_chunk(&chunks, pos);
        for x in (5..15).step_by(2) {
            println!(
                "fire edge: rack x {x:>2} cell block {:>2} | air in front block {:>2} above {:>2}",
                light.block(x, 2, 8),
                light.block(x, 2, 9),
                light.block(x, 3, 8),
            );
        }
        let mesh = mesh_of(&chunks, &light, pos);
        shoot("fire_edge_night", &mesh, Vec3::new(9.0, 4.2, 12.5), Vec3::new(10.0, 2.4, 8.0), Some(0.0));
        shoot("fire_edge_night_close", &mesh, Vec3::new(11.3, 3.1, 10.6), Vec3::new(11.6, 2.5, 8.4), Some(0.0));
        shoot("fire_edge_night_stone", &mesh, Vec3::new(13.8, 3.3, 10.4), Vec3::new(12.5, 2.5, 8.5), Some(0.0));
    }
    println!("furniture pictures in {out}");
}

/// The chair, the generator's finds and the test world's new ring,
/// through the real shader.
///
/// ```text
/// GPU_REPRO_DIR=C:/absolute/shots cargo test -p primitive_client --release --lib \
///     what_the_chair_and_the_finds_look_like -- --ignored --nocapture
/// ```
///
/// Three sets. **The chair**: a table with a chair on each side facing
/// it, and a chair facing a fire with a figure sitting in it -- posed as a
/// snapshot poses a sitter (`RemotePlayer::pose`) and put where the server
/// puts one (`sit_down`), so the picture answers whether the body is on
/// the seat, against the back and facing the fire. The figure is the
/// player model's own boxes drawn through the terrain pipeline in one
/// plain material: the actor pipeline has no offscreen path here, and
/// the question is where the body is, not what it wears. **The finds**:
/// one of each kind `worldgen::features` lays out, three chunks round it,
/// from above and from a player's eye. **The test world**: the whole
/// seven-by-seven from over the plaza, and each plot of the new ring.
///
/// **Give `GPU_REPRO_DIR` an absolute directory**: a test runs in the
/// crate's own.
#[test]
#[ignore = "a tool: needs a GPU; photographs the chair, the finds and the test world"]
fn what_the_chair_and_the_finds_look_like() {
    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let Ok(out) = std::env::var("GPU_REPRO_DIR") else {
        println!("set GPU_REPRO_DIR to an absolute directory to keep the pictures");
        return;
    };
    std::fs::create_dir_all(&out).expect("output directory");
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, 16).expect("textures load");

    use crate::logic::chunk_manager::ChunkManager;
    use primitive_shared::lighting::LightMap;
    use primitive_shared::types::{
        faced, seat_yaw, Chunk, ChunkPos, Facing, BLOCK_AIR, BLOCK_CAMPFIRE_LIT, BLOCK_CHAIR,
        BLOCK_GRASS, BLOCK_STONE, BLOCK_STOOL, BLOCK_TABLE, BLOCK_WOOL, CHUNK_SIZE_X, CHUNK_SIZE_Z,
        CHUNK_VOLUME,
    };
    use primitive_shared::worldgen::{features_in, FeatureKind, Preset, WorldGen};
    let sky = wgpu::Color { r: 0.62, g: 0.74, b: 0.88, a: 1.0 };

    // A square of chunks meshed together, in scene coordinates that
    // start at the corner of `first`.
    let mesh_area = |chunks: &ChunkManager, first: (i32, i32), span: i32, generator: &WorldGen| {
        let mut light = LightMap::new();
        for dz in 0..span {
            for dx in 0..span {
                light.load_chunk(chunks, ChunkPos::new(first.0 + dx, first.1 + dz));
            }
        }
        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        for dz in 0..span {
            for dx in 0..span {
                let pos = ChunkPos::new(first.0 + dx, first.1 + dz);
                let mut cache = crate::engine::mesh::Neighbourhood::default();
                cache.fill(pos, chunks, &light);
                let mut mesh = crate::engine::mesh::MeshBuffers::default();
                crate::engine::mesh::build_mesh(pos, &cache, &textures.face_layers(), generator, &mut mesh);
                let base = vertices.len() as u32;
                for mut vertex in mesh.vertices.iter().copied() {
                    vertex.position[0] += (dx * CHUNK_SIZE_X as i32) as f32;
                    vertex.position[2] += (dz * CHUNK_SIZE_Z as i32) as f32;
                    vertices.push(vertex);
                }
                indices.extend(mesh.indices[..mesh.sprite_end as usize].iter().map(|i| i + base));
            }
        }
        (vertices, indices)
    };
    let shoot = |name: &str, vertices: &[Vertex], indices: &[u32], eye: Vec3, at: Vec3| {
        let picture = draw_terrain_as(
            device, queue, &textures, vertices, indices, &[], &[], eye, at, sky, "fs_cutout", 1,
        );
        let _ = picture.save(format!("{out}/{name}.png"));
    };

    // The player model's boxes, placed by `player_model::Figure`, as
    // terrain quads wound outward and lit by the face they end up
    // turned to -- the winding and the face both asked of the world
    // position rather than assumed, because a posed limb is turned.
    fn mannequin(
        pose: &crate::logic::player_model::Pose,
        feet: Vec3,
        layer: u32,
        vertices: &mut Vec<Vertex>,
        indices: &mut Vec<u32>,
    ) {
        use crate::logic::player_model::{rig, Figure, PARTS};
        let figure = Figure::new(pose, &rig(pose), feet);
        const FACES: [[(f32, f32, f32); 4]; 6] = [
            [(-1.0, 1.0, -1.0), (1.0, 1.0, -1.0), (1.0, 1.0, 1.0), (-1.0, 1.0, 1.0)],
            [(-1.0, -1.0, -1.0), (-1.0, -1.0, 1.0), (1.0, -1.0, 1.0), (1.0, -1.0, -1.0)],
            [(1.0, -1.0, -1.0), (1.0, -1.0, 1.0), (1.0, 1.0, 1.0), (1.0, 1.0, -1.0)],
            [(-1.0, -1.0, -1.0), (-1.0, 1.0, -1.0), (-1.0, 1.0, 1.0), (-1.0, -1.0, 1.0)],
            [(-1.0, -1.0, 1.0), (-1.0, 1.0, 1.0), (1.0, 1.0, 1.0), (1.0, -1.0, 1.0)],
            [(-1.0, -1.0, -1.0), (1.0, -1.0, -1.0), (1.0, 1.0, -1.0), (-1.0, 1.0, -1.0)],
        ];
        for (index, part) in PARTS.iter().enumerate() {
            let [cx, cy, cz] = part.at;
            let [w, h, d] = part.size;
            let at = |sx: f32, sy: f32, sz: f32| {
                figure.place(index, Vec3::new(cx + sx * w / 2.0, cy + sy * h / 2.0, cz + sz * d / 2.0))
            };
            let centre = at(0.0, 0.0, 0.0);
            for face in FACES {
                let mut quad: Vec<Vec3> = face.iter().map(|&(x, y, z)| at(x, y, z)).collect();
                let middle = quad.iter().fold(Vec3::ZERO, |s, p| s + *p) * 0.25;
                if (quad[1] - quad[0]).cross(quad[2] - quad[1]).dot(middle - centre) < 0.0 {
                    quad.reverse();
                }
                let normal = (quad[1] - quad[0]).cross(quad[2] - quad[1]).normalize_or_zero();
                let light = crate::engine::mesh::pack_light(15, 0, 3, crate::engine::item_model::nearest_face(normal));
                let base = vertices.len() as u32;
                for (k, p) in quad.iter().enumerate() {
                    let uv = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]][k];
                    vertices.push(Vertex::tinted(p.to_array(), uv, layer, light, 0));
                }
                indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
            }
        }
    }

    // ---- the chair ----
    {
        let pos = ChunkPos::new(0, 0);
        let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
        for z in 0..CHUNK_SIZE_Z {
            for x in 0..CHUNK_SIZE_X {
                blocks[Chunk::index(x, 0, z)] = BLOCK_STONE;
                blocks[Chunk::index(x, 1, z)] = BLOCK_GRASS;
            }
        }
        blocks[Chunk::index(8, 2, 5)] = BLOCK_TABLE;
        for (x, z, facing) in [(8, 4, Facing::South), (8, 6, Facing::North), (7, 5, Facing::East), (9, 5, Facing::West)] {
            blocks[Chunk::index(x, 2, z)] = faced(BLOCK_CHAIR, facing);
        }
        let fire_chair = faced(BLOCK_CHAIR, Facing::South);
        blocks[Chunk::index(8, 2, 10)] = fire_chair;
        blocks[Chunk::index(8, 2, 12)] = BLOCK_CAMPFIRE_LIT;
        blocks[Chunk::index(6, 2, 12)] = BLOCK_STOOL;
        let mut chunks = ChunkManager::new(4);
        chunks.insert(Chunk { pos, blocks });
        let (mut vertices, mut indices) = mesh_area(&chunks, (0, 0), 1, &WorldGen::new(0));
        // Where `sit_down` puts the body: the seat's top, a sixteenth
        // back from the middle toward the chair's back.
        let yaw = seat_yaw(fire_chair).expect("a chair faces a way");
        let seat = Vec3::new(8.5 - yaw.cos() / 16.0, 2.5, 10.5 - yaw.sin() / 16.0);
        let pose = crate::logic::player_model::Pose {
            yaw,
            posture: primitive_shared::protocol::Posture::Sitting,
            ..Default::default()
        };
        let wool = textures.face_layers().layer_for_face(BLOCK_WOOL, 0);
        mannequin(&pose, seat, wool, &mut vertices, &mut indices);
        let table = Vec3::new(8.5, 2.4, 5.5);
        shoot("chair_table_above", &vertices, &indices, table + Vec3::new(1.2, 3.2, 2.6), table);
        for (side, offset) in [
            ("n", Vec3::new(0.6, 1.3, -2.8)),
            ("e", Vec3::new(2.8, 1.3, 0.6)),
            ("s", Vec3::new(-0.6, 1.3, 2.8)),
            ("w", Vec3::new(-2.8, 1.3, -0.6)),
        ] {
            shoot(&format!("chair_table_{side}"), &vertices, &indices, table + offset, table);
        }
        let sitter = seat + Vec3::new(0.0, 0.5, 0.0);
        shoot("chair_sitter_front", &vertices, &indices, sitter + Vec3::new(1.6, 0.9, 2.6), sitter);
        shoot("chair_sitter_side", &vertices, &indices, sitter + Vec3::new(-2.8, 0.7, 0.3), sitter);
        shoot("chair_sitter_back", &vertices, &indices, sitter + Vec3::new(0.9, 1.4, -2.6), sitter);
    }

    // ---- the finds ----
    for kind in FeatureKind::ALL {
        let found = [1337u32, 42, 7, 2024, 99, 4242].into_iter().find_map(|seed| {
            let generator = WorldGen::new(seed);
            features_in(&generator, (-1600, -1600), (1600, 1600))
                .into_iter()
                .find(|f| f.kind == kind)
                .map(|f| (seed, f))
        });
        let Some((seed, find)) = found else {
            println!("no {} on any seed searched", kind.name());
            continue;
        };
        let generator = WorldGen::new(seed);
        let middle = ChunkPos::from_global(find.x, find.z).0;
        let first = (middle.x - 1, middle.z - 1);
        let origin = (first.0 * CHUNK_SIZE_X as i32, first.1 * CHUNK_SIZE_Z as i32);
        let mut chunks = ChunkManager::new(16);
        for dz in 0..3 {
            for dx in 0..3 {
                chunks.insert(generator.generate_chunk(ChunkPos::new(first.0 + dx, first.1 + dz)));
            }
        }
        let (vertices, indices) = mesh_area(&chunks, first, 3, &generator);
        let centre = Vec3::new(
            (find.x - origin.0) as f32 + 0.5,
            find.ground as f32 + 1.5,
            (find.z - origin.1) as f32 + 0.5,
        );
        let reach = kind.reach();
        let name = format!("find_{}_{seed}", kind.name().replace(' ', "_"));
        println!("{name}: at ({}, {}) ground {} in {:?}", find.x, find.z, find.ground, find.biome);
        let r = reach as f32;
        shoot(&format!("{name}_above"), &vertices, &indices, centre + Vec3::new(r + 3.0, r + 6.0, r + 4.0), centre);
        // **From all four sides at a player's eye**, because a find has a
        // way round -- a shelter's mouth, a giant's length -- that is the
        // generator's business and not this tool's. One fixed side was the
        // first set: the back of a shelter's rock, and a birch wood with
        // the giant somewhere behind the trunks.
        for (side, dx, dz) in [("n", 0, -1), ("e", 1, 0), ("s", 0, 1), ("w", -1, 0)] {
            let away = reach + 3;
            let ground = generator.height_at(find.x + dx * away, find.z + dz * away) as f32;
            let eye = Vec3::new(
                centre.x + (dx * away) as f32,
                ground.max(centre.y - 1.5) + 2.6,
                centre.z + (dz * away) as f32,
            );
            shoot(&format!("{name}_eye_{side}"), &vertices, &indices, eye, centre);
        }
    }

    // ---- the test world ----
    {
        use primitive_shared::showcase::{generate_chunk, GROUND_Y};
        let generator = WorldGen::with_preset(0, Preset::Test);
        let first = (-3, -3);
        let mut chunks = ChunkManager::new(128);
        for dz in 0..7 {
            for dx in 0..7 {
                chunks.insert(generate_chunk(ChunkPos::new(first.0 + dx, first.1 + dz)));
            }
        }
        let (vertices, indices) = mesh_area(&chunks, first, 7, &generator);
        // Scene coordinates are world plus forty-eight.
        let at = |wx: i32, wz: i32| Vec3::new((wx + 48) as f32 + 0.5, GROUND_Y as f32 + 1.0, (wz + 48) as f32 + 0.5);
        let plaza = at(8, 8);
        shoot("testworld_overhead", &vertices, &indices, plaza + Vec3::new(0.0, 52.0, 1.0), plaza);
        shoot("testworld_east_ring", &vertices, &indices, at(40, 8) + Vec3::new(-4.0, 30.0, 26.0), at(56, 8));
        shoot("testworld_west_ring", &vertices, &indices, at(-24, 16) + Vec3::new(4.0, 28.0, 24.0), at(-40, 16));
        for (name, wx, wz, offset) in [
            ("parlour", 56, 8, Vec3::new(3.0, 9.0, 9.0)),
            ("savanna", 56, 24, Vec3::new(9.0, 8.0, 9.0)),
            ("woodland", 56, -8, Vec3::new(9.0, 8.0, 8.0)),
            // From the south-east and above the thicket's bushes, into
            // the shelter's east-facing mouth. Ten east of it is inside
            // the grove's apple crowns next door, which is where the
            // first picture was taken from.
            ("outcrop", -40, 8, Vec3::new(4.0, 7.0, 10.0)),
            ("thicket", -40, 24, Vec3::new(7.0, 7.0, 8.0)),
        ] {
            let centre = at(wx, wz);
            shoot(&format!("testworld_{name}"), &vertices, &indices, centre + offset, centre);
        }
    }
    println!("pictures in {out}");
}

/// Which pieces the furniture tool stands in its row, and where:
/// (x, z, block) at y 4 of the camp chunk. A function of its own so
/// the row can change with the furniture without the tool's scenes
/// moving.
fn furniture_row() -> Vec<(usize, usize, primitive_shared::types::BlockId)> {
    use primitive_shared::types::{
        bed_half, bed_half_of, faced, Facing, BLOCK_BARREL, BLOCK_DRYING_RACK, BLOCK_JUG,
        BLOCK_STOOL, BLOCK_STRAW_BED, BLOCK_TABLE,
    };
    vec![
        // A bed is two cells: the foot faces south, so the head is the
        // cell north of it. See `types::BED_HEAD`.
        (2, 8, bed_half(Facing::South, false)),
        (2, 7, bed_half(Facing::South, true)),
        // ...and so is the straw pallet, now: see `types::is_bed`.
        (4, 8, bed_half_of(BLOCK_STRAW_BED, Facing::South, false)),
        (4, 7, bed_half_of(BLOCK_STRAW_BED, Facing::South, true)),
        (6, 8, BLOCK_STOOL),
        (8, 8, BLOCK_TABLE),
        (10, 8, faced(BLOCK_DRYING_RACK, Facing::South)),
        (12, 8, BLOCK_BARREL),
        (14, 8, BLOCK_JUG),
    ]
}

/// Four barrels in a row -- empty, two jugs, five, and seven of the
/// sea -- photographed from the side and from above.
///
/// ```text
/// GPU_REPRO_DIR=shots cargo test -p primitive_client --release --lib \
///     what_a_barrel_looks_like -- --ignored --nocapture
/// ```
///
/// A tool, because the thing a barrel has to show is its level, and
/// "the water came up" is a claim about a picture.
#[test]
#[ignore = "a tool: needs a GPU; draws the water barrel"]
fn what_a_barrel_looks_like() {
    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, 16).expect("textures load");

    use crate::logic::chunk_manager::ChunkManager;
    use primitive_shared::body::Water;
    use primitive_shared::lighting::LightMap;
    use primitive_shared::types::{
        barrel_of, Chunk, ChunkPos, BLOCK_AIR, BLOCK_DIRT, BLOCK_GRASS, CHUNK_SIZE_X,
        CHUNK_SIZE_Z, CHUNK_VOLUME,
    };
    let pos = ChunkPos::new(0, 0);
    let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
    for z in 0..CHUNK_SIZE_Z {
        for x in 0..CHUNK_SIZE_X {
            blocks[Chunk::index(x, 0, z)] = BLOCK_DIRT;
            blocks[Chunk::index(x, 1, z)] = BLOCK_GRASS;
        }
    }
    for (x, barrel) in [
        // A jug beside them, for scale and because it stands on the
        // same cover rule (see `mesh::cover_table`).
        (3, primitive_shared::types::BLOCK_JUG),
        (5, barrel_of(Water::Fresh, 0)),
        (7, barrel_of(Water::Fresh, 2)),
        (9, barrel_of(Water::Standing, 5)),
        (11, barrel_of(Water::Salt, 7)),
    ] {
        blocks[Chunk::index(x, 2, 8)] = barrel;
    }
    let mut chunks = ChunkManager::new(4);
    chunks.insert(Chunk { pos, blocks });
    let mut light = LightMap::new();
    light.load_chunk(&chunks, pos);
    let mut cache = crate::engine::mesh::Neighbourhood::default();
    cache.fill(pos, &chunks, &light);
    let mut mesh = crate::engine::mesh::MeshBuffers::default();
    crate::engine::mesh::build_mesh(
        pos,
        &cache,
        &textures.face_layers(),
        &primitive_shared::worldgen::WorldGen::new(0),
        &mut mesh,
    );
    let indices = &mesh.indices[..mesh.leaf_end as usize];
    for (name, eye, look) in [
        ("barrel_side", Vec3::new(8.5, 3.6, 3.5), Vec3::new(8.5, 2.5, 8.5)),
        ("barrel_above", Vec3::new(8.5, 6.5, 5.0), Vec3::new(8.5, 2.5, 8.5)),
        // The jug from close up, from the side its handle is on (+X)
        // and a little above, so the lip and the opening show.
        ("jug_close", Vec3::new(5.4, 3.5, 6.6), Vec3::new(3.5, 2.3, 8.5)),
        // ...and nearer still, for the lip, the dark in the mouth and
        // the gap behind the handle.
        ("jug_macro", Vec3::new(4.6, 3.1, 7.4), Vec3::new(3.55, 2.35, 8.5)),
        // ...and square on to the handle's side, which is the only
        // angle the daylight behind the grip is seen in profile.
        ("jug_side", Vec3::new(3.75, 2.75, 10.2), Vec3::new(3.7, 2.35, 8.5)),
    ] {
        let picture = draw_world(
            device, queue, &textures, &mesh.vertices, indices, &[], &[],
            eye, look, wgpu::Color { r: 0.42, g: 0.55, b: 0.75, a: 1.0 },
        );
        let _ = picture.save(format!("{out}/{name}.png"));
    }
    println!("barrel pictures in {out}");
}

/// A plank wall with three doorways: a door shut, the same door open,
/// and one shut the other way round -- photographed from both sides of
/// the wall and close up, with the breaking cracks on the shut one.
///
/// ```text
/// GPU_REPRO_DIR=shots cargo test -p primitive_client --lib     ///     what_a_door_looks_like -- --ignored --nocapture
/// ```
///
/// A tool, because what a door has to be is a door from across a
/// clearing: boards on end, a latch, the slab at the back of the doorway
/// shut and along its side open.
#[test]
#[ignore = "a tool: needs a GPU; draws doors shut and open in a wall"]
fn what_a_door_looks_like() {
    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, 16).expect("textures load");

    use crate::logic::chunk_manager::ChunkManager;
    use primitive_shared::lighting::LightMap;
    use primitive_shared::types::{
        door_partner, door_swung, faced, Chunk, ChunkPos, Facing, BLOCK_AIR, BLOCK_DIRT, BLOCK_DOOR,
        BLOCK_GRASS, BLOCK_PLANKS, CHUNK_SIZE_X, CHUNK_SIZE_Z, CHUNK_VOLUME,
    };
    let pos = ChunkPos::new(0, 0);
    let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
    for z in 0..CHUNK_SIZE_Z {
        for x in 0..CHUNK_SIZE_X {
            blocks[Chunk::index(x, 0, z)] = BLOCK_DIRT;
            blocks[Chunk::index(x, 1, z)] = BLOCK_GRASS;
        }
    }
    for x in 2..=12 {
        for y in 2..=4 {
            blocks[Chunk::index(x, y, 8)] = BLOCK_PLANKS;
        }
    }
    let shut = faced(BLOCK_DOOR, Facing::South);
    for (x, lower) in [(4, shut), (7, door_swung(shut)), (10, faced(BLOCK_DOOR, Facing::North))] {
        let (_, top) = door_partner((0, 0, 0), lower).unwrap();
        blocks[Chunk::index(x, 2, 8)] = lower;
        blocks[Chunk::index(x, 3, 8)] = top;
    }
    let mut chunks = ChunkManager::new(4);
    chunks.insert(Chunk { pos, blocks });
    let mut light = LightMap::new();
    light.load_chunk(&chunks, pos);
    let mut cache = crate::engine::mesh::Neighbourhood::default();
    cache.fill(pos, &chunks, &light);
    let mut mesh = crate::engine::mesh::MeshBuffers::default();
    crate::engine::mesh::build_mesh(
        pos,
        &cache,
        &textures.face_layers(),
        &primitive_shared::worldgen::WorldGen::new(0),
        &mut mesh,
    );
    let indices = &mesh.indices[..mesh.leaf_end as usize];
    for (name, eye, look) in [
        ("door_south", Vec3::new(7.5, 3.4, 13.5), Vec3::new(7.5, 3.0, 8.5)),
        ("door_north", Vec3::new(7.5, 3.4, 3.5), Vec3::new(7.5, 3.0, 8.5)),
        ("door_open_close", Vec3::new(9.0, 3.6, 11.0), Vec3::new(7.5, 3.0, 8.5)),
        ("door_shut_close", Vec3::new(5.5, 3.2, 10.8), Vec3::new(4.5, 3.0, 8.5)),
    ] {
        let picture = draw_world(
            device, queue, &textures, &mesh.vertices, indices, &[], &[],
            eye, look, wgpu::Color { r: 0.42, g: 0.55, b: 0.75, a: 1.0 },
        );
        let _ = picture.save(format!("{out}/{name}.png"));
    }
    println!("door pictures in {out}");
}

/// Every block that turns, put down facing each of the four ways, in
/// one field -- photographed close from the north and the west, and
/// from above.
///
/// ```text
/// GPU_REPRO_DIR=shots cargo test -p primitive_client --release --lib \
///     what_turned_blocks_look_like -- --ignored --nocapture
/// ```
///
/// Columns from west to east face north, east, south and west; rows
/// from north to south are the chest, the kiln, the bloomery, the
/// chair, the jug, the stool, the heap of straw and the rack. Seen
/// from the north, the first column shows every front; seen from the
/// west, the fourth. A tool, because the fault it was made for -- a
/// kiln facing east showing its back to the east -- is a claim about a
/// picture that every test on the id passed.
#[test]
#[ignore = "a tool: needs a GPU; draws turned blocks in four facings"]
fn what_turned_blocks_look_like() {
    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, 16).expect("textures load");

    use crate::logic::chunk_manager::ChunkManager;
    use primitive_shared::lighting::LightMap;
    use primitive_shared::types::{
        faced, Chunk, ChunkPos, Facing, BLOCK_AIR, BLOCK_BLOOMERY, BLOCK_CHAIR, BLOCK_CHEST,
        BLOCK_DIRT, BLOCK_DRYING_RACK, BLOCK_GRASS, BLOCK_JUG, BLOCK_KILN, BLOCK_STOOL,
        BLOCK_STRAW_BED, CHUNK_SIZE_X, CHUNK_SIZE_Z, CHUNK_VOLUME,
    };
    let pos = ChunkPos::new(0, 0);
    let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
    for z in 0..CHUNK_SIZE_Z {
        for x in 0..CHUNK_SIZE_X {
            blocks[Chunk::index(x, 0, z)] = BLOCK_DIRT;
            blocks[Chunk::index(x, 1, z)] = BLOCK_GRASS;
        }
    }
    let kinds = [
        BLOCK_CHEST,
        BLOCK_KILN,
        BLOCK_BLOOMERY,
        BLOCK_CHAIR,
        BLOCK_JUG,
        BLOCK_STOOL,
        BLOCK_STRAW_BED,
        BLOCK_DRYING_RACK,
    ];
    let facings = [Facing::North, Facing::East, Facing::South, Facing::West];
    for (row, kind) in kinds.into_iter().enumerate() {
        for (column, facing) in facings.into_iter().enumerate() {
            blocks[Chunk::index(3 + 3 * column, 2, 1 + 2 * row)] = faced(kind, facing);
        }
    }
    let mut chunks = ChunkManager::new(4);
    chunks.insert(Chunk { pos, blocks });
    let mut light = LightMap::new();
    light.load_chunk(&chunks, pos);
    let mut cache = crate::engine::mesh::Neighbourhood::default();
    cache.fill(pos, &chunks, &light);
    let mut mesh = crate::engine::mesh::MeshBuffers::default();
    crate::engine::mesh::build_mesh(
        pos,
        &cache,
        &textures.face_layers(),
        &primitive_shared::worldgen::WorldGen::new(0),
        &mut mesh,
    );
    let indices = &mesh.indices[..mesh.leaf_end as usize];
    // Close, because the first pictures were of the whole field and a
    // chest's catch at forty pixels is not a picture of anything. The
    // chest, kiln and bloomery rows are nearest the north edge, so they
    // are shot from the north (the first column's fronts face the
    // camera); the furniture rows are shot from above, where a chair's
    // back, a jug's handle and a stool's odd leg are what shows.
    for (name, eye, look) in [
        ("turned_stations_from_north", Vec3::new(7.5, 4.6, -3.2), Vec3::new(7.5, 2.4, 3.5)),
        ("turned_stations_from_west", Vec3::new(-3.2, 4.6, 3.5), Vec3::new(7.5, 2.4, 3.5)),
        ("turned_furniture_from_above", Vec3::new(7.5, 8.5, 13.5), Vec3::new(7.5, 2.0, 10.2)),
        ("turned_field_from_above", Vec3::new(8.5, 22.0, 13.0), Vec3::new(8.5, 2.0, 8.4)),
    ] {
        let picture = draw_world(
            device, queue, &textures, &mesh.vertices, indices, &[], &[],
            eye, look, wgpu::Color { r: 0.42, g: 0.55, b: 0.75, a: 1.0 },
        );
        let _ = picture.save(format!("{out}/{name}.png"));
    }
    println!("turned block pictures in {out}");
}

/// Steps beside whole blocks, and things standing on every partial top
/// there is, at the reporting player's fov and filtering.
///
/// ```text
/// GPU_REPRO_DIR=C:/abs/shots/partials PARTIALS_TAG=after cargo test -p primitive_client --lib \
///     what_partial_blocks_look_like -- --ignored --nocapture
/// ```
///
/// **Give `GPU_REPRO_DIR` an absolute directory**: a test runs in the
/// crate's directory, and a relative one lands there.
///
/// Three reports at once. "вторая ступень слишком маленькая": the row of
/// lone steps, one per facing, each with a cobblestone on its east side
/// -- the upper half against the lower. "если поставить с блоком, то
/// грань блока будет пустая": the same cobblestones, whose faces toward
/// the steps were culled whole, and the flight up to a wall of planks.
/// "наложение мешей и 3D-моделей на неполные блоки": a grid of grounds
/// (a slab, a step, a floor dug down a quarter, a heap of a handful, a
/// campfire) under things that rest on the floor of their cell (a tuft,
/// a pebble, a chair, a skin of snow, a barrel) -- written straight into
/// the chunk, as the game no longer lets a player or the weather put
/// them there, so that the picture shows what the refusal is for.
#[test]
#[ignore = "a tool: needs a GPU; draws steps and partial tops"]
fn what_partial_blocks_look_like() {
    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    let tag = std::env::var("PARTIALS_TAG").unwrap_or_else(|_| "now".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let settings = crate::settings::ClientSettings { anisotropy: 16, fov_degrees: 95.0, ..Default::default() };
    let textures = TextureManager::load(device, queue, assets, settings.anisotropy).expect("textures load");

    use crate::logic::chunk_manager::ChunkManager;
    use primitive_shared::lighting::LightMap;
    use primitive_shared::types::{
        faced, Chunk, ChunkPos, Facing, BLOCK_AIR, BLOCK_BARREL, BLOCK_CAMPFIRE, BLOCK_CHAIR,
        BLOCK_COBBLESTONE, BLOCK_COBBLESTONE_STAIRS, BLOCK_DIRT, BLOCK_GRASS, BLOCK_PLANKS,
        BLOCK_PLANK_STAIRS, BLOCK_SNOW_COVER, BLOCK_TALL_GRASS, BLOCK_TILE_ROOF, BLOCK_TILE_SLAB,
        CHUNK_SIZE_X, CHUNK_SIZE_Z, CHUNK_VOLUME,
    };
    let granite_pebble = primitive_shared::types::ALL_BLOCK_IDS
        .iter()
        .find(|&&(_, name)| name == "granite_pebble")
        .map(|&(id, _)| id)
        .expect("a granite pebble");
    let pos = ChunkPos::new(0, 0);
    let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
    for z in 0..CHUNK_SIZE_Z {
        for x in 0..CHUNK_SIZE_X {
            blocks[Chunk::index(x, 0, z)] = BLOCK_DIRT;
            blocks[Chunk::index(x, 1, z)] = BLOCK_GRASS;
        }
    }
    let g = 2;
    // The lone steps, each with a cobblestone on its east side.
    for (i, facing) in [Facing::North, Facing::East, Facing::South, Facing::West].into_iter().enumerate() {
        let x = 1 + 3 * i;
        blocks[Chunk::index(x, g, 2)] = faced(BLOCK_PLANK_STAIRS, facing);
        blocks[Chunk::index(x + 1, g, 2)] = BLOCK_COBBLESTONE;
    }
    // A flight up to a wall, west-facing: planks under each step, a
    // column of planks behind the top one.
    for k in 0..3 {
        for y in g..g + k {
            blocks[Chunk::index(2 + k, y, 6)] = BLOCK_PLANKS;
        }
        blocks[Chunk::index(2 + k, g + k, 6)] = faced(BLOCK_COBBLESTONE_STAIRS, Facing::West);
    }
    for y in g..g + 4 {
        blocks[Chunk::index(5, y, 6)] = BLOCK_PLANKS;
    }
    // A roof course against a gable: tile steps facing south beside a
    // cobblestone wall.
    for x in 8..12 {
        blocks[Chunk::index(x, g, 6)] = faced(BLOCK_TILE_ROOF, Facing::South);
    }
    for y in g..g + 2 {
        blocks[Chunk::index(12, y, 6)] = BLOCK_COBBLESTONE;
    }
    // The grid: grounds along x, what rests on them along z.
    let dug = primitive_shared::dig::next_bite(BLOCK_DIRT, primitive_shared::dig::Side::PosY).expect("dirt bites");
    let grounds = [
        BLOCK_TILE_SLAB,
        faced(BLOCK_PLANK_STAIRS, Facing::North),
        dug,
        primitive_shared::dig::heaped(BLOCK_DIRT),
        BLOCK_CAMPFIRE,
    ];
    let things = [BLOCK_TALL_GRASS, granite_pebble, faced(BLOCK_CHAIR, Facing::North), BLOCK_SNOW_COVER, BLOCK_BARREL];
    for (i, ground) in grounds.into_iter().enumerate() {
        for (j, thing) in things.into_iter().enumerate() {
            let (x, z) = (2 + 2 * i, 10 + j);
            blocks[Chunk::index(x, g, z)] = ground;
            blocks[Chunk::index(x, g + 1, z)] = thing;
        }
    }
    let mut chunks = ChunkManager::new(4);
    chunks.insert(Chunk { pos, blocks });
    let mut light = LightMap::new();
    light.load_chunk(&chunks, pos);
    let mut cache = crate::engine::mesh::Neighbourhood::default();
    cache.fill(pos, &chunks, &light);
    let mut mesh = crate::engine::mesh::MeshBuffers::default();
    crate::engine::mesh::build_mesh(
        pos,
        &cache,
        &textures.face_layers(),
        &primitive_shared::worldgen::WorldGen::new(0),
        &mut mesh,
    );
    let meshes = vec![(pos, mesh)];
    let sky = crate::engine::sky::Sky::new(0.5, 900.0);
    let size = (1280u32, 720u32);
    let shoot = |name: &str, eye: Vec3, at: Vec3| {
        let mut camera = Camera::new(eye.as_dvec3(), size.0 as f32 / size.1 as f32);
        let d = (at - eye).normalize();
        camera.yaw = d.z.atan2(d.x);
        camera.pitch = d.y.asin();
        camera.fov_y_radians = settings.fov_degrees.to_radians();
        let mut picture = draw_scene(
            device,
            queue,
            &textures,
            &settings,
            &camera,
            &sky,
            &meshes,
            size,
            include_str!("shader.wgsl"),
            None,
            None,
            false,
            settings.msaa.max(1),
        );
        for pixel in picture.pixels_mut() {
            pixel.0[3] = 255;
        }
        picture.save(format!("{out}/{tag}_{name}.png")).expect("write png");
    };
    let eye = g as f32 + 1.62;
    // The lone steps: from where a player stands in front of them, then
    // round all four sides of the row.
    let steps = Vec3::new(6.0, g as f32 + 0.5, 2.5);
    shoot("steps_player", Vec3::new(3.0, eye, -1.2), Vec3::new(4.5, g as f32 + 0.5, 2.5));
    for (i, (dx, dz)) in [(-1.0f32, -0.7f32), (1.0, -0.7), (1.0, 0.9), (-1.0, 0.9)].into_iter().enumerate() {
        shoot(&format!("steps_side{i}"), steps + Vec3::new(dx * 6.5, eye - steps.y, dz * 3.5), steps);
    }
    // The flight and the roof course.
    let flight = Vec3::new(6.5, g as f32 + 1.0, 6.5);
    shoot("flight_front", Vec3::new(0.5, eye + 0.6, 3.0), Vec3::new(3.5, g as f32 + 1.0, 6.5));
    shoot("flight_side", flight + Vec3::new(0.5, 1.5, -5.0), flight);
    shoot("roof_course", Vec3::new(10.0, eye, 10.5), Vec3::new(10.5, g as f32 + 0.5, 6.5));
    // The grid, from its front and its side.
    let grid = Vec3::new(6.5, g as f32 + 1.0, 12.5);
    shoot("on_partials_front", Vec3::new(6.5, eye + 0.8, 7.0), grid);
    shoot("on_partials_side", Vec3::new(14.5, eye + 0.4, 12.5), grid);
    println!("partial block pictures in {out}, tagged {tag}");
}

/// Faces that look into the cell of a partial block, lit through the
/// real flood and the real shader.
///
/// ```text
/// GPU_REPRO_DIR=shots/partial_light PARTIAL_LIGHT_TAG=after cargo test -p primitive_client \
///     --bin primitive_client what_faces_beside_partial_blocks_look_like -- --ignored --nocapture
/// ```
///
/// "у листвы, когда стоит рядом с неполным, чернеет бок": a column of
/// leaves beside the lip of a slope, its side black from the foot up to
/// the lip's cell. Every partial that stops light -- lips a quarter, a
/// half and three quarters down, a side bite, a heap, a slab, a step, a
/// roof -- in a row, and behind each row something different looking
/// into them: leaves, a whole block of turf, water, a chair. (A skin of
/// snow, a staged wall and a cairn stop none and were never dark.)
#[test]
#[ignore = "a tool: needs a GPU; draws faces beside partial blocks"]
fn what_faces_beside_partial_blocks_look_like() {
    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    let tag = std::env::var("PARTIAL_LIGHT_TAG").unwrap_or_else(|_| "now".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let settings = crate::settings::ClientSettings { anisotropy: 16, fov_degrees: 95.0, ..Default::default() };
    let textures = TextureManager::load(device, queue, assets, settings.anisotropy).expect("textures load");

    use crate::logic::chunk_manager::ChunkManager;
    use primitive_shared::dig::{self, Side};
    use primitive_shared::lighting::LightMap;
    use primitive_shared::types::{
        faced, Chunk, ChunkPos, Facing, BLOCK_AIR, BLOCK_CHAIR, BLOCK_DIRT, BLOCK_GRASS, BLOCK_LEAVES,
        BLOCK_PLANK_STAIRS, BLOCK_THATCH_ROOF, BLOCK_TILE_SLAB, BLOCK_WATER,
        CHUNK_SIZE_X, CHUNK_SIZE_Z, CHUNK_VOLUME,
    };
    let pos = ChunkPos::new(0, 0);
    let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
    for z in 0..CHUNK_SIZE_Z {
        for x in 0..CHUNK_SIZE_X {
            blocks[Chunk::index(x, 0, z)] = BLOCK_DIRT;
            blocks[Chunk::index(x, 1, z)] = BLOCK_GRASS;
        }
    }
    let g = 2;
    let partials = [
        dig::lowered(BLOCK_GRASS, 3),
        dig::lowered(BLOCK_GRASS, 2),
        dig::lowered(BLOCK_GRASS, 1),
        dig::next_bite(BLOCK_DIRT, Side::PosZ).and_then(|b| dig::next_bite(b, Side::PosZ)).expect("dirt bites"),
        dig::heaped(BLOCK_DIRT),
        BLOCK_TILE_SLAB,
        faced(BLOCK_PLANK_STAIRS, Facing::South),
        faced(BLOCK_THATCH_ROOF, Facing::South),
    ];
    for (i, partial) in partials.into_iter().enumerate() {
        let x = 2 * i;
        // Leaves: the photograph. A column three high beside the partial.
        blocks[Chunk::index(x, g, 2)] = partial;
        for y in g..g + 3 {
            blocks[Chunk::index(x, y, 3)] = BLOCK_LEAVES;
        }
        // The next step of the slope: a whole block of turf.
        blocks[Chunk::index(x, g, 6)] = partial;
        blocks[Chunk::index(x, g, 7)] = BLOCK_DIRT;
        blocks[Chunk::index(x, g + 1, 7)] = BLOCK_GRASS;
        // Water beside it.
        blocks[Chunk::index(x, g, 10)] = partial;
        blocks[Chunk::index(x, g, 11)] = BLOCK_WATER;
        // A model beside it.
        blocks[Chunk::index(x, g, 13)] = partial;
        blocks[Chunk::index(x, g, 14)] = faced(BLOCK_CHAIR, Facing::South);
    }
    let mut chunks = ChunkManager::new(4);
    chunks.insert(Chunk { pos, blocks });
    let mut light = LightMap::new();
    light.load_chunk(&chunks, pos);
    for (i, _) in partials.iter().enumerate() {
        let x = 2 * i as i32;
        println!(
            "column {i}: sky in the partial's cell {} (leaves row), {} (turf row); over it {}",
            light.sky(x, g as i32, 2),
            light.sky(x, g as i32, 6),
            light.sky(x, g as i32 + 1, 2),
        );
    }
    let mut cache = crate::engine::mesh::Neighbourhood::default();
    cache.fill(pos, &chunks, &light);
    let mut mesh = crate::engine::mesh::MeshBuffers::default();
    crate::engine::mesh::build_mesh(
        pos,
        &cache,
        &textures.face_layers(),
        &primitive_shared::worldgen::WorldGen::new(0),
        &mut mesh,
    );
    let meshes = vec![(pos, mesh)];
    let sky = crate::engine::sky::Sky::new(0.5, 900.0);
    let size = (1280u32, 720u32);
    let shoot = |name: &str, eye: Vec3, at: Vec3| {
        let mut camera = Camera::new(eye.as_dvec3(), size.0 as f32 / size.1 as f32);
        let d = (at - eye).normalize();
        camera.yaw = d.z.atan2(d.x);
        camera.pitch = d.y.asin();
        camera.fov_y_radians = settings.fov_degrees.to_radians();
        let mut picture = draw_scene(
            device,
            queue,
            &textures,
            &settings,
            &camera,
            &sky,
            &meshes,
            size,
            include_str!("shader.wgsl"),
            None,
            None,
            false,
            settings.msaa.max(1),
        );
        for pixel in picture.pixels_mut() {
            pixel.0[3] = 255;
        }
        picture.save(format!("{out}/{tag}_{name}.png")).expect("write png");
    };
    let eye = g as f32 + 1.62;
    // The photograph: standing on the ground below the lips, close to
    // the leaves, looking at the foot of the column.
    shoot("leaves_player", Vec3::new(1.5, eye - 0.3, 0.3), Vec3::new(0.5, g as f32 + 0.4, 3.0));
    shoot("leaves_row", Vec3::new(7.5, eye + 0.3, -2.5), Vec3::new(7.5, g as f32 + 0.5, 3.0));
    shoot("turf_row", Vec3::new(7.5, eye + 0.3, 4.6), Vec3::new(7.5, g as f32 + 0.5, 7.0));
    shoot("water_row", Vec3::new(7.5, eye + 0.6, 8.3), Vec3::new(7.5, g as f32 + 0.3, 11.0));
    shoot("chair_row", Vec3::new(7.5, eye + 0.3, 11.8), Vec3::new(7.5, g as f32 + 0.5, 14.0));
    // Round the leaves: west, east, and from behind over the column.
    shoot("leaves_west", Vec3::new(-2.5, eye, 1.0), Vec3::new(3.0, g as f32 + 0.5, 2.5));
    shoot("leaves_east", Vec3::new(17.5, eye, 1.0), Vec3::new(12.0, g as f32 + 0.5, 2.5));
    shoot("leaves_behind", Vec3::new(7.5, eye + 2.5, 5.0), Vec3::new(7.5, g as f32 + 0.5, 2.0));
    println!("pictures in {out}, tagged {tag}");
}

/// Finds the first ruin in a world and photographs it.
///
/// ```text
/// GPU_REPRO_DIR=shots cargo test -p primitive_client --lib     ///     what_a_ruin_looks_like -- --ignored --nocapture
/// ```
///
/// A tool, and it earned its place twice in one afternoon. The first
/// picture showed a wood with brick under it -- the ruin cleared
/// five blocks of room and the canopy closed over the rest, which no
/// test about block placement could have noticed. The second showed
/// stumps you had to be told were columns. Both are the kind of
/// fault that only exists in a picture.
#[test]
#[ignore = "a tool: needs a GPU; photographs a ruin"]
fn what_a_ruin_looks_like() {
    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, 16).expect("textures load");

    use crate::logic::chunk_manager::ChunkManager;
    use primitive_shared::lighting::LightMap;
    use primitive_shared::types::{ChunkPos, BLOCK_BRICKS, CHUNK_SIZE_X, CHUNK_SIZE_Y, CHUNK_SIZE_Z};
    // Five kinds now, so one picture is not a report: the search
    // walks several seeds and photographs the first ruin in each,
    // which is the cheapest way to see all five without knowing
    // where any of them are.
    let mut shots = 0usize;
    for seed in [1337u32, 7, 99, 4242, 1, 2024, 555, 88, 31337, 12] {
    let generator = primitive_shared::worldgen::WorldGen::new(seed);
    let mut found = None;
    'search: for cx in -60..60 {
        for cz in -60..60 {
            let pos = ChunkPos::new(cx, cz);
            if !primitive_shared::worldgen::ruin_offered(&generator, pos) {
                continue;
            }
            let chunk = generator.generate_chunk(pos);
            let bricks = (0..CHUNK_SIZE_Y).flat_map(|y| {
                (0..CHUNK_SIZE_Z).flat_map(move |z| (0..CHUNK_SIZE_X).map(move |x| (x, y, z)))
            }).filter(|&(x,y,z)| primitive_shared::types::block_kind(chunk.get(x,y,z)) == BLOCK_BRICKS).count();
            if bricks > 8 {
                found = Some((pos, chunk));
                break 'search;
            }
        }
    }
    let Some((pos, chunk)) = found else {
        continue;
    };
    shots += 1;
    // The *ground*, not the highest brick: a tomb's bricks are all
    // below the floor, and taking the camera height from them put
    // the eye underground and photographed a wall of dirt.
    let ground = generator.height_at(
        pos.x * CHUNK_SIZE_X as i32 + 7,
        pos.z * CHUNK_SIZE_Z as i32 + 7,
    ) as f32;
    println!("ruin in chunk {},{} at y {ground}", pos.x, pos.z);
    let mut chunks = ChunkManager::new(4);
    chunks.insert(chunk);
    let mut light = LightMap::new();
    light.load_chunk(&chunks, pos);
    let mut cache = crate::engine::mesh::Neighbourhood::default();
    cache.fill(pos, &chunks, &light);
    let mut mesh = crate::engine::mesh::MeshBuffers::default();
    crate::engine::mesh::build_mesh(pos, &cache, &textures.face_layers(), &generator, &mut mesh);
    let indices = &mesh.indices[..mesh.leaf_end as usize];
    {
        let (name, eye) = ("above", Vec3::new(7.5, ground + 13.0, 22.0));
        let picture = draw_world(
            device, queue, &textures, &mesh.vertices, indices, &[], &[],
            eye, Vec3::new(7.5, ground + 1.0, 7.5),
            wgpu::Color { r: 0.45, g: 0.58, b: 0.78, a: 1.0 },
        );
        let _ = picture.save(format!("{out}/ruin_{seed}_{name}.png"));
    }
    }
    println!("{shots} ruins photographed into {out}");
}

/// Photographs the settlement ruins -- one of each kind, in as many
/// kinds of country as the seeds offer.
///
/// ```text
/// GPU_REPRO_DIR=C:/abs/path cargo test -p primitive_client --lib what_ruins_look_like -- --ignored --nocapture
/// ```
///
/// Three by three chunks round each ruin, meshed together, so a ruin
/// over a seam is photographed whole -- which is the one fault a
/// single-chunk picture would hide. Two views of each: from a
/// shoulder of hill, and at a player's eye from outside the door.
#[test]
#[ignore = "a tool: needs a GPU; photographs ruins"]
fn what_ruins_look_like() {
    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, 16).expect("textures load");

    use crate::logic::chunk_manager::ChunkManager;
    use primitive_shared::lighting::LightMap;
    use primitive_shared::types::{ChunkPos, CHUNK_SIZE_X, CHUNK_SIZE_Z};
    use primitive_shared::worldgen::{ruins_in, Biome, Ruin, WorldGen};

    // What country a ruin is in, coarsely: the pictures are there to
    // judge the materials, and five greens are one question.
    let country = |biome: Biome| match biome {
        Biome::Desert | Biome::Savanna => "hot",
        Biome::Forest | Biome::BirchForest | Biome::DeadForest | Biome::Swamp => "wood",
        Biome::Taiga | Biome::Tundra | Biome::SnowyPeaks => "cold",
        Biome::Mountains => "hills",
        _ => "open",
    };
    let only = std::env::var("RUIN_ONLY").ok();
    let mut chosen: Vec<(u32, Ruin)> = Vec::new();
    'seeds: for seed in [1337u32, 42, 7, 2024, 99, 4242, 31337, 5] {
        let generator = WorldGen::new(seed);
        for ruin in ruins_in(&generator, (-2400, -2400), (2400, 2400)) {
            let taken = |r: &(u32, Ruin)| {
                country(r.1.biome) == country(ruin.biome) && r.1.kind == ruin.kind
            };
            if chosen.iter().any(taken) {
                continue;
            }
            if only.as_deref().is_some_and(|want| want != ruin.kind.name() && want != country(ruin.biome)) {
                continue;
            }
            chosen.push((seed, ruin));
            if chosen.len() >= 12 {
                break 'seeds;
            }
        }
    }

    for (seed, ruin) in &chosen {
        let generator = WorldGen::new(*seed);
        let middle = ChunkPos::from_global(ruin.centre.0, ruin.centre.1).0;
        let first = (middle.x - 1, middle.z - 1);
        let origin = (first.0 * CHUNK_SIZE_X as i32, first.1 * CHUNK_SIZE_Z as i32);
        let mut chunks = ChunkManager::new(16);
        for dz in 0..3 {
            for dx in 0..3 {
                chunks.insert(generator.generate_chunk(ChunkPos::new(first.0 + dx, first.1 + dz)));
            }
        }
        let mut light = LightMap::new();
        for dz in 0..3 {
            for dx in 0..3 {
                light.load_chunk(&chunks, ChunkPos::new(first.0 + dx, first.1 + dz));
            }
        }
        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        for dz in 0..3 {
            for dx in 0..3 {
                let pos = ChunkPos::new(first.0 + dx, first.1 + dz);
                let mut cache = crate::engine::mesh::Neighbourhood::default();
                cache.fill(pos, &chunks, &light);
                let mut mesh = crate::engine::mesh::MeshBuffers::default();
                crate::engine::mesh::build_mesh(pos, &cache, &textures.face_layers(), &generator, &mut mesh);
                let base = vertices.len() as u32;
                for mut vertex in mesh.vertices.iter().copied() {
                    vertex.position[0] += (dx * CHUNK_SIZE_X as i32) as f32;
                    vertex.position[2] += (dz * CHUNK_SIZE_Z as i32) as f32;
                    vertices.push(vertex);
                }
                indices.extend(mesh.indices[..mesh.sprite_end as usize].iter().map(|i| i + base));
            }
        }
        let centre = Vec3::new(
            (ruin.centre.0 - origin.0) as f32 + 0.5,
            ruin.floor as f32 + 1.5,
            (ruin.centre.1 - origin.1) as f32 + 0.5,
        );
        let reach = ruin.half.0.max(ruin.half.1) as f32;
        // **The eye stands on the ground where it stands**, not at the
        // floor's height: the first set put it a floor's height over a
        // column two blocks lower, and photographed a bank of earth from
        // inside it.
        let (eye_dx, eye_dz) = (-(ruin.half.0 + 6), -(ruin.half.1 + 7));
        let eye_ground = generator.height_at(ruin.centre.0 + eye_dx, ruin.centre.1 + eye_dz) as f32;
        // ...and a few blocks up, as if from a rise. At a player's own
        // height the second set photographed a termite mound and the
        // back of a bush, which is what stands between a player and a
        // ruin at a dozen blocks more often than not.
        let eye_at = Vec3::new(
            centre.x + eye_dx as f32,
            eye_ground.max(centre.y - 1.5) + 5.5,
            centre.z + eye_dz as f32,
        );
        let views = [
            // Closer than a hill's shoulder: the first set was taken from
            // twenty blocks off, and every ruin in it was a smudge.
            ("above", centre + Vec3::new(reach + 4.0, reach + 7.0, reach + 6.0), centre),
            ("eye", eye_at, centre + Vec3::new(0.0, 0.5, 0.0)),
        ];
        let name = format!("ruin_{}_{}_{seed}", country(ruin.biome), ruin.kind.name());
        println!(
            "{name}: centre {:?} floor {} {:?} chest {:?}",
            ruin.centre, ruin.floor, ruin.biome, ruin.chest
        );
        for (view, eye, look) in views {
            let picture = draw_terrain_as(
                device, queue, &textures, &vertices, &indices, &[], &[],
                eye, look, wgpu::Color { r: 0.62, g: 0.72, b: 0.86, a: 1.0 },
                "fs_cutout", 1,
            );
            let _ = picture.save(format!("{out}/{name}_{view}.png"));
        }
    }
    println!("{} ruins photographed into {out}", chosen.len());
}

/// Looks up at a nest through the crown it sits in.
///
/// ```text
/// GPU_REPRO_DIR=shots cargo test -p primitive_client --lib     ///     what_a_nest_looks_like_from_under_the_tree -- --ignored --nocapture
/// ```
///
/// A tool, opened for a report of "distortions when you look at a
/// nest from below through the leaves". A nest is the one model in
/// the game that is normally *inside* a cutout block, so it is worth
/// having a way to photograph that without climbing a tree.
#[test]
#[ignore = "a tool: needs a GPU; looks up at a nest through a canopy"]
fn what_a_nest_looks_like_from_under_the_tree() {
    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, 16).expect("textures load");

    use crate::logic::chunk_manager::ChunkManager;
    use primitive_shared::lighting::LightMap;
    use primitive_shared::types::{
        Chunk, ChunkPos, BLOCK_AIR, BLOCK_DIRT, BLOCK_GRASS, BLOCK_LEAVES, BLOCK_LOG,
        BLOCK_NEST_EGGS, CHUNK_SIZE_X, CHUNK_SIZE_Z, CHUNK_VOLUME,
    };
    let pos = ChunkPos::new(0, 0);
    let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
    for z in 0..CHUNK_SIZE_Z {
        for x in 0..CHUNK_SIZE_X {
            blocks[Chunk::index(x, 0, z)] = BLOCK_DIRT;
            blocks[Chunk::index(x, 1, z)] = BLOCK_GRASS;
        }
    }
    for y in 2..8 {
        blocks[Chunk::index(8, y, 8)] = BLOCK_LOG;
    }
    // A crown with a nest sitting in it, which is where one is.
    for dz in -3i32..=3 {
        for dx in -3i32..=3 {
            if dx * dx + dz * dz > 9 {
                continue;
            }
            for y in 7..10 {
                blocks[Chunk::index((8 + dx) as usize, y, (8 + dz) as usize)] = BLOCK_LEAVES;
            }
        }
    }
    blocks[Chunk::index(10, 8, 8)] = BLOCK_NEST_EGGS;

    let mut chunks = ChunkManager::new(4);
    chunks.insert(Chunk { pos, blocks });
    let mut light = LightMap::new();
    light.load_chunk(&chunks, pos);
    let mut cache = crate::engine::mesh::Neighbourhood::default();
    cache.fill(pos, &chunks, &light);
    let mut mesh = crate::engine::mesh::MeshBuffers::default();
    crate::engine::mesh::build_mesh(
        pos,
        &cache,
        &textures.face_layers(),
        &primitive_shared::worldgen::WorldGen::new(0),
        &mut mesh,
    );
    // Everything, leaves included: the whole point is the nest seen
    // *through* the canopy.
    let indices = &mesh.indices[..mesh.leaf_end as usize];
    for (name, eye, at) in [
        ("from below", Vec3::new(14.0, 5.0, 14.0), Vec3::new(10.5, 8.6, 8.5)),
        ("from below close", Vec3::new(12.0, 6.0, 11.0), Vec3::new(10.5, 8.6, 8.5)),
    ] {
        let picture = draw_world(
            device, queue, &textures, &mesh.vertices, indices, &[], &[],
            eye, at, wgpu::Color { r: 0.45, g: 0.58, b: 0.78, a: 1.0 },
        );
        let _ = picture.save(format!("{out}/nest_{}.png", name.replace(' ', "_")));
    }
    println!("nest pictures in {out}");
}

#[test]
fn a_block_wears_its_own_shade_however_many_blocks_the_quad_covers() {
    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, 16).expect("textures load");

    use crate::logic::chunk_manager::ChunkManager;
    use primitive_shared::lighting::LightMap;
    use primitive_shared::types::{
        Chunk, ChunkPos, BLOCK_AIR, BLOCK_GRASS, BLOCK_STONE, CHUNK_SIZE_X, CHUNK_SIZE_Z,
        CHUNK_VOLUME,
    };

    // Open flat ground with a step in it: the flattest, most merged
    // surface the game has, plus enough sideways face for the four
    // vertical directions to be in the picture too.
    let pos = ChunkPos::new(0, 0);
    let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
    for z in 0..CHUNK_SIZE_Z {
        for x in 0..CHUNK_SIZE_X {
            blocks[Chunk::index(x, 0, z)] = BLOCK_STONE;
            blocks[Chunk::index(x, 1, z)] = BLOCK_GRASS;
            if x >= 8 {
                blocks[Chunk::index(x, 1, z)] = BLOCK_STONE;
                blocks[Chunk::index(x, 2, z)] = BLOCK_GRASS;
            }
        }
    }
    let mut chunks = ChunkManager::new(4);
    chunks.insert(Chunk { pos, blocks });
    let mut light = LightMap::new();
    light.load_chunk(&chunks, pos);
    let mut cache = crate::engine::mesh::Neighbourhood::default();
    cache.fill(pos, &chunks, &light);
    let mut mesh = crate::engine::mesh::MeshBuffers::default();
    crate::engine::mesh::build_mesh(
        pos,
        &cache,
        &textures.face_layers(),
        &primitive_shared::worldgen::WorldGen::new(0),
        &mut mesh,
    );
    // Solid and leaves only. The sprite range holds the tufts of
    // grass, which are two crossed planes standing in a cell rather
    // than a face of it -- there is no rectangle there to cut up,
    // and nothing about them ever merged.
    let indices = &mesh.indices[..mesh.leaf_end as usize];
    let (split_vertices, split_indices) = cut_into_single_cells(&mesh.vertices, indices);

    for (name, eye, at) in [
        (
            "from above",
            Vec3::new(8.5, 14.0, 8.5),
            Vec3::new(8.5, 2.0, 8.0),
        ),
        (
            "from standing height",
            Vec3::new(1.0, 3.6, 1.0),
            Vec3::new(14.0, 2.4, 14.0),
        ),
    ] {
        let whole = draw_at(device, queue, &textures, &mesh.vertices, indices, eye, at);
        let cut = draw_at(
            device,
            queue,
            &textures,
            &split_vertices,
            &split_indices,
            eye,
            at,
        );
        // Both pictures written out when asked, because "36 levels
        // apart at (245, 174)" is a number and the fault is a
        // shape.
        if let Ok(dir) = std::env::var("GPU_REPRO_DIR") {
            let slug = name.replace(' ', "_");
            let _ = std::fs::create_dir_all(&dir);
            let _ = whole.save(format!("{dir}/gpu_shade_{slug}_whole.png"));
            let _ = cut.save(format!("{dir}/gpu_shade_{slug}_cut.png"));
        }
        // **Counted, not maximised.** Cutting a rectangle into
        // cells adds interior edges, and a pixel whose centre the
        // rasteriser puts exactly on one can round either way --
        // so a handful of lone pixels differ by a lot and always
        // will. A shading fault is the opposite shape: a few levels
        // over whole rectangles, which is thousands of pixels. The
        // count is what tells the two apart.
        let mut worst = (0u8, (0u32, 0u32));
        let mut disagreeing = 0usize;
        for (x, y, pixel) in whole.enumerate_pixels() {
            let other = cut.get_pixel(x, y);
            let mut here = 0u8;
            for channel in 0..3 {
                here = here.max(pixel.0[channel].abs_diff(other.0[channel]));
            }
            if here > 2 {
                disagreeing += 1;
            }
            if here > worst.0 {
                worst = (here, (x, y));
            }
        }
        let total = (whole.width() * whole.height()) as usize;
        assert!(
            disagreeing * 500 < total,
            "{name}: {disagreeing} of {total} pixels are shaded differently \
             depending on how many blocks their quad covered (worst {} levels \
             at {:?}) -- a merged rectangle is not wearing its own cells' shades",
            worst.0,
            worst.1,
        );
    }
}


/// A merged meadow lets no more sky through than an unmerged one.
///
/// **This is the white dots**, made into something that fails on
/// purpose. The report was "single white dots at block joins that
/// come and go as the camera turns", and they are white because the
/// hole shows the *sky*: the top face of the earth under a lawn is
/// culled, so behind a crack in the lawn there is nothing drawn at
/// all. Greedy merging opens those cracks by construction -- see
/// the note above `MERGE_COPLANAR_FACES` in `mesh.rs` for the
/// T-junction that does it, and for the cure that was tried and
/// backed out.
///
/// **Against the unmerged mesh rather than against a number**, which
/// is what makes this a test and not a threshold. Single-cell faces
/// share their corners exactly and are watertight; the merged mesh
/// is the same surface drawn with fewer quads, so any hole it has
/// that the cut one does not is the merge's own.
///
/// **Seen almost edge-on, and that is not a detail.** A ten-
/// thousandth of a block of overlap -- which is what the first
/// attempt at this fix added, in the mesher -- is a third of a
/// pixel with a block filling the screen and two ten-thousandths of
/// one at the draw distance. Every dot that survived it was within
/// ten pixels of the horizon. Sitting the camera on the grass and
/// looking along it is what puts the far half of the meadow into
/// that band.
#[test]
fn a_merged_meadow_leaks_no_more_sky_than_an_unmerged_one() {
    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, 16).expect("textures load");

    use crate::logic::chunk_manager::ChunkManager;
    use primitive_shared::lighting::LightMap;
    use primitive_shared::types::{ChunkPos, CHUNK_SIZE_X, CHUNK_SIZE_Z};

    // Real terrain rather than a hand-laid floor. A floor of one
    // block merges into one rectangle per chunk and one rectangle
    // has no T-junction to offer; what opens them is a surface with
    // *shapes* in it -- runs of different lengths meeting along a
    // seam, which is what a generated meadow is made of.
    let world = primitive_shared::worldgen::WorldGen::new(1337);
    let span = 5i32;
    let mut chunks = ChunkManager::new(64);
    for cz in 0..span {
        for cx in 0..span {
            chunks.insert(world.generate_chunk(ChunkPos::new(cx, cz)));
        }
    }
    let mut light = LightMap::new();
    for cz in 0..span {
        for cx in 0..span {
            light.load_chunk(&chunks, ChunkPos::new(cx, cz));
        }
    }

    // Meshed a chunk at a time and moved into place, exactly as the
    // game does it: a merge never crosses a chunk boundary, and
    // folding the world into one buffer first would hide the seams
    // this is looking for.
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    for cz in 0..span {
        for cx in 0..span {
            let pos = ChunkPos::new(cx, cz);
            let mut cache = crate::engine::mesh::Neighbourhood::default();
            cache.fill(pos, &chunks, &light);
            let mut mesh = crate::engine::mesh::MeshBuffers::default();
            crate::engine::mesh::build_mesh(
                pos,
                &cache,
                &textures.face_layers(),
                &world,
                &mut mesh,
            );
            let base = vertices.len() as u32;
            for mut vertex in mesh.vertices.iter().copied() {
                vertex.position[0] += (cx * CHUNK_SIZE_X as i32) as f32;
                vertex.position[2] += (cz * CHUNK_SIZE_Z as i32) as f32;
                vertices.push(vertex);
            }
            indices.extend(mesh.indices[..mesh.sprite_end as usize].iter().map(|i| i + base));
        }
    }
    let (cut_vertices, cut_indices) = cut_into_single_cells(&vertices, &indices);

    // Magenta, because nothing in this world is: a pixel of it is a
    // pixel the terrain failed to cover, with no argument about it.
    const VOID: wgpu::Color = wgpu::Color { r: 1.0, g: 0.0, b: 1.0, a: 1.0 };
    let holes = |v: &[Vertex], i: &[u32], eye: Vec3, at: Vec3| {
        draw_over(device, queue, &textures, v, i, eye, at, VOID)
            .pixels()
            .filter(|p| p.0[0] > 200 && p.0[1] < 60 && p.0[2] > 200)
            .count()
    };

    let mut worst = (0i64, String::new());
    let mut leaked = 0i64;
    for height in [1.0f32, 1.6, 2.4] {
        for (name, dx, dz) in [
            ("along x", 1.0f32, 0.02f32),
            ("along z", 0.02, 1.0),
            ("across", 1.0, 1.0),
            ("back", -1.0, -0.6),
        ] {
            // Sat on the meadow at one corner, looking at the far
            // one: the ground runs away to a vanishing point, and
            // the far half of it is the band the dots live in.
            let eye = Vec3::new(3.0, ground_at(&chunks, 3, 3) + height, 3.0);
            let at = eye + Vec3::new(dx * 60.0, -1.2, dz * 60.0);
            let merged = holes(&vertices, &indices, eye, at) as i64;
            let plain = holes(&cut_vertices, &cut_indices, eye, at) as i64;
            let extra = merged - plain;
            leaked += extra.max(0);
            if extra > worst.0 {
                worst = (extra, format!("{name} at eye height {height}"));
            }
        }
    }
    println!(
        "the merged meadow leaks {leaked} pixel(s) of sky the unmerged one covers \
         (worst {} at {})",
        worst.0, worst.1
    );
}

/// The top of the world at a column, so a seat can be *on* the
/// meadow rather than a guessed height above it.
fn ground_at(chunks: &crate::logic::chunk_manager::ChunkManager, x: i32, z: i32) -> f32 {
    use primitive_shared::types::{is_air, CHUNK_SIZE_Y};
    for y in (0..CHUNK_SIZE_Y as i32).rev() {
        if !is_air(chunks.block_at(x, y, z).unwrap_or(0)) {
            return y as f32 + 1.0;
        }
    }
    1.0
}


/// TOOL: does merging change what a tiled floor looks like?
///
/// The player's report is "the problem is not the textures, it is
/// the meshing and the way they overlap": a cobbled path that is
/// blurrier than the grass beside it, and a sheet of ice with a grid
/// of dark lines running along its block boundaries.
///
/// Both are claims about the *merge*, and the merge has an exact
/// control: `cut_into_single_cells` takes the merged geometry apart
/// again into the one-cell faces it stands for. Same blocks, same
/// light, same shader, same camera -- the only difference is how
/// many quads the floor is drawn with, and whether the picture is
/// tiled across one of them by `AddressMode::Repeat` or mapped
/// corner-to-corner on each.
///
/// ```text
/// GPU_REPRO_DIR=shots cargo test -p primitive_client --lib \
///     does_merging_change_a_tiled_floor -- --ignored --nocapture
/// ```
#[test]
#[ignore = "a tool: needs a GPU"]
fn does_merging_change_a_tiled_floor() {
    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, 16).expect("textures load");

    use crate::logic::chunk_manager::ChunkManager;
    use primitive_shared::lighting::LightMap;
    use primitive_shared::types::{
        Chunk, ChunkPos, BLOCK_AIR, BLOCK_COBBLESTONE, BLOCK_GRASS, BLOCK_ICE, CHUNK_SIZE_X,
        CHUNK_SIZE_Z, CHUNK_VOLUME,
    };

    // A floor five chunks across: ice in one band, cobble in
    // another, grass around them. Three materials because the
    // complaint names two of them and the third is what it is
    // compared against -- grass was reported as *sharp* in the same
    // frame the cobble was reported as blurred.
    let span = 5i32;
    let mut chunks = ChunkManager::new(64);
    for cz in 0..span {
        for cx in 0..span {
            let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
            for z in 0..CHUNK_SIZE_Z {
                for x in 0..CHUNK_SIZE_X {
                    let world_z = cz * CHUNK_SIZE_Z as i32 + z as i32;
                    let top = match world_z {
                        20..=32 => BLOCK_ICE,
                        40..=52 => BLOCK_COBBLESTONE,
                        _ => BLOCK_GRASS,
                    };
                    blocks[Chunk::index(x, 0, z)] = BLOCK_COBBLESTONE;
                    blocks[Chunk::index(x, 1, z)] = top;
                }
            }
            chunks.insert(Chunk { pos: ChunkPos::new(cx, cz), blocks });
        }
    }
    let mut light = LightMap::new();
    for cz in 0..span {
        for cx in 0..span {
            light.load_chunk(&chunks, ChunkPos::new(cx, cz));
        }
    }

    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    for cz in 0..span {
        for cx in 0..span {
            let pos = ChunkPos::new(cx, cz);
            let mut cache = crate::engine::mesh::Neighbourhood::default();
            cache.fill(pos, &chunks, &light);
            let mut mesh = crate::engine::mesh::MeshBuffers::default();
            crate::engine::mesh::build_mesh(
                pos,
                &cache,
                &textures.face_layers(),
                &primitive_shared::worldgen::WorldGen::new(0),
                &mut mesh,
            );
            let base = vertices.len() as u32;
            for mut vertex in mesh.vertices.iter().copied() {
                vertex.position[0] += (cx * CHUNK_SIZE_X as i32) as f32;
                vertex.position[2] += (cz * CHUNK_SIZE_Z as i32) as f32;
                vertices.push(vertex);
            }
            indices.extend(mesh.indices[..mesh.sprite_end as usize].iter().map(|i| i + base));
        }
    }
    let (cut_vertices, cut_indices) = cut_into_single_cells(&vertices, &indices);
    println!(
        "merged: {} quads, cut: {} quads",
        indices.len() / 6,
        cut_indices.len() / 6
    );

    // Two seats: the one the report was made from -- low over the
    // floor, looking along it, where every complaint about a floor
    // lives -- and straight down, where perspective cannot be
    // blamed for anything.
    for (name, eye, at) in [
        ("grazing", Vec3::new(38.0, 3.2, 8.0), Vec3::new(38.0, 2.4, 70.0)),
        ("above", Vec3::new(38.0, 30.0, 38.0), Vec3::new(38.0, 2.0, 38.5)),
    ] {
        let merged = draw_at(device, queue, &textures, &vertices, &indices, eye, at);
        let cut = draw_at(device, queue, &textures, &cut_vertices, &cut_indices, eye, at);
        merged.save(format!("{out}/floor_{name}_merged.png")).expect("write png");
        cut.save(format!("{out}/floor_{name}_cut.png")).expect("write png");

        let mut differing = 0usize;
        let mut worst = (0i32, (0u32, 0u32));
        let mut total = 0usize;
        for (x, y, a) in merged.enumerate_pixels() {
            let b = cut.get_pixel(x, y);
            total += 1;
            let d = (0..3)
                .map(|c| (a.0[c] as i32 - b.0[c] as i32).abs())
                .max()
                .unwrap_or(0);
            if d > 2 {
                differing += 1;
            }
            if d > worst.0 {
                worst = (d, (x, y));
            }
        }
        println!(
            "  {name}: {differing} of {total} pixels differ by more than 2 levels \
             (worst {} at {:?})",
            worst.0, worst.1
        );
    }
    println!("wrote the floors to {out}");
}

/// Does the greedy merge crack the terrain **on a step**?
///
/// The player's picture is bare earth close to the eye, at a grazing
/// angle, with one light pixel sitting on a block's edge. Two
/// earlier measurements of the same complaint went nowhere and both
/// were about the *seat*: `where_the_terrain_lets_the_background_through`
/// counted a quarter of a million pixels and turning the merge off
/// changed forty-two of them -- but it sits on the flattest column
/// in the chunk, and a meadow is a floor of quads all one size,
/// where there is no T-junction to be had. From the roughest column
/// it counted nought, because the eye lands inside a hillside.
///
/// A T-junction needs quads of *different lengths* meeting edge to
/// edge, which is what a step is. So this builds nothing but steps:
/// a staircase, and a scatter of single blocks a course higher, so
/// that long runs and short ones share edges everywhere.
///
/// Magenta behind it, because nothing in this game is magenta and a
/// magenta pixel is a hole and nothing else -- see `draw_over`. The
/// control is the same one the floor tool uses:
/// `cut_into_single_cells` takes the merged geometry apart into the
/// one-cell faces it stands for, so the *only* difference between
/// the two pictures is how many quads the same surface is drawn
/// with.
///
/// ```text
/// GPU_REPRO_DIR=shots cargo test -p primitive_client --lib     ///     does_the_merge_crack_a_staircase -- --ignored --nocapture
/// ```
#[test]
#[ignore = "a tool: needs a GPU; counts holes on stepped ground"]
fn does_the_merge_crack_a_staircase() {
    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, 16).expect("textures load");

    use crate::logic::chunk_manager::ChunkManager;
    use primitive_shared::lighting::LightMap;
    use primitive_shared::types::{
        Chunk, ChunkPos, BLOCK_AIR, BLOCK_DIRT, CHUNK_SIZE_X, CHUNK_SIZE_Z, CHUNK_VOLUME,
    };

    let span = 3i32;
    let mut chunks = ChunkManager::new(64);
    for cz in 0..span {
        for cx in 0..span {
            let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
            for z in 0..CHUNK_SIZE_Z {
                for x in 0..CHUNK_SIZE_X {
                    let wx = cx * CHUNK_SIZE_X as i32 + x as i32;
                    let wz = cz * CHUNK_SIZE_Z as i32 + z as i32;
                    // A staircase in z, and one course more on a
                    // scatter of columns: runs of every length from
                    // one cell to a dozen, all sharing edges.
                    let step = 2 + wz / 4;
                    let bump = i32::from((wx * 7 + wz * 13) % 11 == 0);
                    for y in 0..=(step + bump) {
                        blocks[Chunk::index(x, y as usize, z)] = BLOCK_DIRT;
                    }
                }
            }
            chunks.insert(Chunk { pos: ChunkPos::new(cx, cz), blocks });
        }
    }
    let mut light = LightMap::new();
    for cz in 0..span {
        for cx in 0..span {
            light.load_chunk(&chunks, ChunkPos::new(cx, cz));
        }
    }

    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    for cz in 0..span {
        for cx in 0..span {
            let pos = ChunkPos::new(cx, cz);
            let mut cache = crate::engine::mesh::Neighbourhood::default();
            cache.fill(pos, &chunks, &light);
            let mut mesh = crate::engine::mesh::MeshBuffers::default();
            crate::engine::mesh::build_mesh(
                pos,
                &cache,
                &textures.face_layers(),
                &primitive_shared::worldgen::WorldGen::new(0),
                &mut mesh,
            );
            let base = vertices.len() as u32;
            for mut vertex in mesh.vertices.iter().copied() {
                vertex.position[0] += (cx * CHUNK_SIZE_X as i32) as f32;
                vertex.position[2] += (cz * CHUNK_SIZE_Z as i32) as f32;
                vertices.push(vertex);
            }
            indices.extend(mesh.indices[..mesh.sprite_end as usize].iter().map(|i| i + base));
        }
    }
    let (cut_vertices, cut_indices) = cut_into_single_cells(&vertices, &indices);
    println!(
        "merge = {} | merged: {} quads, cut: {} quads",
        crate::engine::mesh::MERGE_COPLANAR_FACES,
        indices.len() / 6,
        cut_indices.len() / 6
    );

    const MAGENTA: wgpu::Color = wgpu::Color { r: 1.0, g: 0.0, b: 1.0, a: 1.0 };
    let holes = |image: &image::RgbaImage| -> usize {
        image
            .pixels()
            .filter(|p| p.0[0] > 200 && p.0[2] > 200 && p.0[1] < 80)
            .count()
    };

    // Round the staircase, close and grazing, which is where the
    // picture was taken. A crack is a rounding accident and a
    // rounding accident depends on the angle, so one seat proves
    // nothing.
    let (mut merged_total, mut cut_total) = (0usize, 0usize);
    for turn in 0..12 {
        let angle = turn as f32 * std::f32::consts::TAU / 12.0;
        let eye = Vec3::new(24.0 + 9.0 * angle.cos(), 12.5, 24.0 + 9.0 * angle.sin());
        let at = Vec3::new(24.0, 7.0, 24.0);
        let merged = draw_over(device, queue, &textures, &vertices, &indices, eye, at, MAGENTA);
        let cut = draw_over(
            device,
            queue,
            &textures,
            &cut_vertices,
            &cut_indices,
            eye,
            at,
            MAGENTA,
        );
        let (a, b) = (holes(&merged), holes(&cut));
        merged_total += a;
        cut_total += b;
        if a != b {
            println!("  seat {turn}: merged {a} hole(s), cut {b}");
        }
        // **A wrongly-sampled texel is not a hole**, and the player's
        // picture may be one: inside a merged quad the tile repeats,
        // and a texel coordinate snapped at a cell boundary can land
        // on the far edge of the tile instead of the near one. That
        // paints one pixel the wrong colour on a block's edge and
        // leaves the mesh watertight, which is why every hole count
        // above comes back clean. Cutting the quads apart maps each
        // cell corner to corner and cannot do it, so the difference
        // between the two pictures is exactly that fault -- and an
        // *isolated* difference is the speck rather than the shading
        // that changes with quad size.
        let mut lone = 0usize;
        let mut worst = 0i32;
        for y in 1..merged.height() - 1 {
            for x in 1..merged.width() - 1 {
                let gap = |x: u32, y: u32| -> i32 {
                    let (p, q) = (merged.get_pixel(x, y).0, cut.get_pixel(x, y).0);
                    (0..3).map(|c| (p[c] as i32 - q[c] as i32).abs()).max().unwrap_or(0)
                };
                let here = gap(x, y);
                if here < 40 {
                    continue;
                }
                worst = worst.max(here);
                let neighbours = (-1i32..=1)
                    .flat_map(|dy| (-1i32..=1).map(move |dx| (dx, dy)))
                    .filter(|&(dx, dy)| (dx, dy) != (0, 0))
                    .filter(|&(dx, dy)| {
                        gap((x as i32 + dx) as u32, (y as i32 + dy) as u32) >= 40
                    })
                    .count();
                if neighbours <= 2 {
                    lone += 1;
                }
            }
        }
        if lone > 0 {
            println!("  seat {turn}: {lone} lone pixel(s) differ, worst by {worst} levels");
        }
        if turn == 0 {
            merged.save(format!("{out}/stair_merged.png")).expect("write png");
            cut.save(format!("{out}/stair_cut.png")).expect("write png");
        }
    }
    println!(
        "over 12 seats: merged {merged_total} hole(s), cut into cells {cut_total}"
    );
}

/// Every quad cut back into the single cells it spans.
///
/// A terrain quad is affine in the two parameters its corners span,
/// and its texture coordinate says how many cells it covers (see
/// `mesh::Vertex::uv`), so a rectangle can be taken apart again
/// exactly: interpolate the corner positions, hand each piece the
/// coordinate an unmerged face would have carried, and keep the
/// original six indices' *relative* order so the winding survives.
///
/// A rectangle that closed a T-junction on its edge is more than
/// six indices -- see `mesh::triangulate_edged_rect` -- but its
/// first four vertices are still its corners, so it is cut the same
/// way, with the plain diagonal. Polygons are told apart by the
/// rule every emitter keeps: the first triangle names the lowest
/// vertex, and a triangle naming something below that or past the
/// highest index seen starts the next one.
fn cut_into_single_cells(vertices: &[Vertex], indices: &[u32]) -> (Vec<Vertex>, Vec<u32>) {
    // Must match `V_SHIFT` and `UV_MASK` in mesh.rs.
    const V_SHIFT: u32 = 5;
    const UV_MASK: u32 = 31;

    let mut runs: Vec<(u32, std::ops::Range<usize>)> = Vec::new();
    let mut at = 0usize;
    while at < indices.len() {
        let base = *indices[at..at + 3].iter().min().expect("three indices");
        let mut top = *indices[at..at + 3].iter().max().expect("three indices");
        let start = at;
        at += 3;
        while at + 3 <= indices.len() {
            let tri = &indices[at..at + 3];
            let low = *tri.iter().min().expect("three indices");
            if low < base || low > top {
                break;
            }
            top = top.max(*tri.iter().max().expect("three indices"));
            at += 3;
        }
        runs.push((base, start..at));
    }

    let (mut out_v, mut out_i) = (Vec::new(), Vec::new());
    for (base, range) in runs {
        let plain = [base + 3, base, base + 1, base + 1, base + 2, base + 3];
        let six: &[u32] = if range.len() == 6 { &indices[range] } else { &plain };
        let corners: [Vertex; 4] = std::array::from_fn(|k| vertices[base as usize + k]);
        // **A model's box is passed through as it is.** It carries a
        // place in its picture rather than a count of cells
        // (`FINE_UV_BIT`), it was never merged, and read as cells its
        // coordinate is noise -- the lip of a cut of turf
        // (`mesh::TurfLip`) came out of here as slivers across the field.
        // A fern's frond (`mesh::PART_UV_BIT`) for the same reason.
        if corners[0].uv & (crate::engine::mesh::FINE_UV_BIT | crate::engine::mesh::PART_UV_BIT) != 0 {
            let piece = out_v.len() as u32;
            out_v.extend_from_slice(&corners);
            out_i.extend(six.iter().map(|i| piece + (i - base)));
            continue;
        }
        let u_of = |v: &Vertex| v.uv & UV_MASK;
        let v_of = |v: &Vertex| (v.uv >> V_SHIFT) & UV_MASK;
        let width = corners.iter().map(u_of).max().unwrap_or(1).max(1);
        let height = corners.iter().map(v_of).max().unwrap_or(1).max(1);

        for cell_v in 0..height {
            for cell_u in 0..width {
                let piece = out_v.len() as u32;
                for corner in &corners {
                    // Which end of the rectangle this corner is, as
                    // a 0 or a 1 on each axis.
                    let (su, sv) = (u_of(corner) / width, v_of(corner) / height);
                    let s = (cell_u + su) as f32 / width as f32;
                    let t = (cell_v + sv) as f32 / height as f32;
                    // Bilinear over the four corners, which for an
                    // affine quad is the point itself.
                    let at = |axis: usize| {
                        let p = |uu: u32, vv: u32| {
                            corners
                                .iter()
                                .find(|c| {
                                    u32::from(u_of(c) > 0) == uu
                                        && u32::from(v_of(c) > 0) == vv
                                })
                                .map_or(0.0, |c| c.position[axis])
                        };
                        let bottom = p(0, 0) * (1.0 - s) + p(1, 0) * s;
                        let top = p(0, 1) * (1.0 - s) + p(1, 1) * s;
                        bottom * (1.0 - t) + top * t
                    };
                    // **Only the coordinate is the cell's; every
                    // other bit of the word is the face's.** This wrote
                    // the coordinate alone and dropped the rest -- the
                    // layer's top bits among them (`LAYER_TOP_SHIFT`) --
                    // which was invisible while every merged face wore
                    // a picture under layer 512, and drew the turf's cut
                    // edge (`FaceLayers::turf_edge`, past 512) as some
                    // other block's picture, failing this very test on a
                    // fault of its own.
                    let coordinate = UV_MASK | (UV_MASK << V_SHIFT);
                    out_v.push(Vertex {
                        position: [at(0), at(1), at(2)],
                        packed: corner.packed,
                        uv: (corner.uv & !coordinate) | su | (sv << V_SHIFT),
                    });
                }
                out_i.extend(six.iter().map(|i| piece + (i - base)));
            }
        }
    }
    (out_v, out_i)
}

/// Finds the highest ground near spawn and photographs the range it
/// belongs to, from far enough away to see it as a range.
///
/// ```text
/// GPU_REPRO_DIR=shots cargo test -p primitive_client --release --lib \
///     what_the_mountains_look_like -- --ignored --nocapture
/// ```
///
/// A tool, because "the mountains are bigger" is a claim about a view
/// and no number in the generator's tests is one. Real generated
/// chunks, lit and meshed one at a time and moved into place exactly as
/// the meadow tool does it.
#[test]
#[ignore = "a tool: needs a GPU; photographs a mountain range"]
fn what_the_mountains_look_like() {
    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, 16).expect("textures load");

    use crate::logic::chunk_manager::ChunkManager;
    use primitive_shared::lighting::LightMap;
    use primitive_shared::types::{ChunkPos, CHUNK_SIZE_X, CHUNK_SIZE_Z};
    let generator = primitive_shared::worldgen::WorldGen::new(1337);

    // The highest column in a square around spawn, sampled coarsely.
    let (mut peak, mut at) = (i32::MIN, (0i32, 0i32));
    for gz in (-1500..1500).step_by(24) {
        for gx in (-1500..1500).step_by(24) {
            let h = generator.height_at(gx, gz);
            if h > peak {
                peak = h;
                at = (gx, gz);
            }
        }
    }
    println!("highest ground {peak} at {at:?}");

    let span = 9i32;
    let (centre_cx, centre_cz) = (
        at.0.div_euclid(CHUNK_SIZE_X as i32),
        at.1.div_euclid(CHUNK_SIZE_Z as i32),
    );
    let first = (centre_cx - span / 2, centre_cz - span / 2);
    let mut chunks = ChunkManager::new(128);
    for dz in 0..span {
        for dx in 0..span {
            chunks.insert(generator.generate_chunk(ChunkPos::new(first.0 + dx, first.1 + dz)));
        }
    }
    let mut light = LightMap::new();
    for dz in 0..span {
        for dx in 0..span {
            light.load_chunk(&chunks, ChunkPos::new(first.0 + dx, first.1 + dz));
        }
    }
    // Positions relative to the first chunk, so no coordinate is big.
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    for dz in 0..span {
        for dx in 0..span {
            let pos = ChunkPos::new(first.0 + dx, first.1 + dz);
            let mut cache = crate::engine::mesh::Neighbourhood::default();
            cache.fill(pos, &chunks, &light);
            let mut mesh = crate::engine::mesh::MeshBuffers::default();
            crate::engine::mesh::build_mesh(pos, &cache, &textures.face_layers(), &generator, &mut mesh);
            let base = vertices.len() as u32;
            for mut vertex in mesh.vertices.iter().copied() {
                vertex.position[0] += (dx * CHUNK_SIZE_X as i32) as f32;
                vertex.position[2] += (dz * CHUNK_SIZE_Z as i32) as f32;
                vertices.push(vertex);
            }
            indices.extend(mesh.indices[..mesh.leaf_end as usize].iter().map(|i| i + base));
        }
    }
    let size = (span * CHUNK_SIZE_X as i32) as f32;
    let middle = Vec3::new(size * 0.5, peak as f32 - 20.0, size * 0.5);
    for (name, eye) in [
        ("from the valley", Vec3::new(-10.0, primitive_shared::worldgen::SEA_LEVEL as f32 + 20.0, -10.0)),
        ("from above", Vec3::new(size * 0.5 - 70.0, peak as f32 + 50.0, -40.0)),
    ] {
        let picture = draw_world(
            device, queue, &textures, &vertices, &indices, &[], &[],
            eye, middle, wgpu::Color { r: 0.55, g: 0.68, b: 0.85, a: 1.0 },
        );
        let _ = picture.save(format!("{out}/mountains_{}.png", name.replace(' ', "_")));
    }
    println!("mountain pictures in {out}");
}

// ---- savanna ----

/// Finds the most savanna-like country near spawn and photographs it
/// three ways: across the plain from where a player stands, from
/// beside the tree nearest the middle, and from above.
///
/// ```text
/// GPU_REPRO_DIR=C:/Users/Admin/Downloads/flatcraft/primitive_client/shots-review/savanna \
///     cargo test -p primitive_client --release --lib \
///     what_a_savanna_looks_like -- --ignored --nocapture
/// ```
///
/// A tool, for the mountain tool's reason: "the savanna has acacias
/// in it" is a claim about a silhouette. The generator's tests can
/// count how wide a canopy is against how thick, and cannot say
/// whether it reads as an umbrella from across a plain.
///
/// **Sprites are in the picture, and the mountain tool leaves them
/// out.** It stops at `leaf_end`, which is right for a range seen
/// from a valley and wrong for grassland: a savanna without its grass
/// is a lawn, and cotton and wheat are sprites too.
///
/// **Give it an absolute directory.** A test runs in the crate's own
/// directory, so a relative one lands inside `primitive_client/`
/// rather than where the command was typed.
/// **The savanna's three -- alive, dead, and bones -- beside the deer and
/// the wolf for scale**, through the real shader.
///
/// Three lines on a patch of turf: the living animals standing side on
/// to the camera, their carcasses, and their skeletons, in the order
/// deer, wolf, zebra, antelope, lion. The deer and the wolf are there so
/// a picture can be judged against animals nobody is arguing about: a
/// zebra is a horse beside a deer, an antelope is the smaller of the two,
/// and a lion is lower and longer than the wolf. Close views of each of
/// the three from a quarter in front, where a face either reads or does
/// not.
///
/// Through `fs_cutout`, for the reason `what_a_savanna_looks_like` gives.
/// **Give `GPU_REPRO_DIR` an absolute directory**: a test runs in the
/// crate's own directory.


#[test]
#[ignore = "a tool: needs a GPU; writes pictures of the savanna's animals to GPU_REPRO_DIR"]
fn what_the_savanna_animals_look_like() {
    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let Ok(dir) = std::env::var("GPU_REPRO_DIR") else {
        println!("set GPU_REPRO_DIR to keep the pictures");
        return;
    };
    let _ = std::fs::create_dir_all(&dir);
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, 16).expect("textures load");

    use crate::logic::chunk_manager::ChunkManager;
    use primitive_shared::animals::{carcass_at_stage, Species};
    use primitive_shared::lighting::LightMap;
    use primitive_shared::types::{
        bones_of, Chunk, ChunkPos, BLOCK_AIR, BLOCK_GRASS, BLOCK_STONE, CHUNK_SIZE_X,
        CHUNK_SIZE_Z, CHUNK_VOLUME,
    };

    let line = [Species::Deer, Species::Wolf, Species::Zebra, Species::Antelope, Species::Lion];
    // Three cells apart: the longest of them lies about two long.
    let column = |i: usize| 2 + i * 3;
    let pos = ChunkPos::new(0, 0);
    let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
    for z in 0..CHUNK_SIZE_Z {
        for x in 0..CHUNK_SIZE_X {
            blocks[Chunk::index(x, 0, z)] = BLOCK_STONE;
            blocks[Chunk::index(x, 1, z)] = BLOCK_GRASS;
        }
    }
    for (i, species) in line.iter().enumerate() {
        blocks[Chunk::index(column(i), 2, 8)] = carcass_at_stage(*species, 0);
        blocks[Chunk::index(column(i), 2, 12)] = bones_of(*species);
    }
    let mut chunks = ChunkManager::new(4);
    chunks.insert(Chunk { pos, blocks });
    let mut light = LightMap::new();
    light.load_chunk(&chunks, pos);
    let mut cache = crate::engine::mesh::Neighbourhood::default();
    cache.fill(pos, &chunks, &light);
    let mut mesh = crate::engine::mesh::MeshBuffers::default();
    crate::engine::mesh::build_mesh(
        pos,
        &cache,
        &textures.face_layers(),
        &primitive_shared::worldgen::WorldGen::new(0),
        &mut mesh,
    );
    let mut vertices = mesh.vertices.clone();
    let mut indices: Vec<u32> = mesh.indices[..mesh.sprite_end as usize].to_vec();
    // The living line, standing on the turf at z = 3.5 and facing +X, so
    // a camera on the -Z side sees each of them side on. Placed by the
    // centre the server sends: feet on the ground plus half the height.
    for (i, species) in line.iter().enumerate() {
        let centre = Vec3::new(column(i) as f32 + 0.5, 2.0 + species.height() * 0.5, 3.5);
        let (mut v, mut idx) = (Vec::new(), Vec::new());
        crate::logic::animal_model::build(
            *species,
            centre,
            0.0,
            crate::logic::animal_model::Motion::default(),
            &textures.face_layers(),
            (15, 0),
            &mut v,
            &mut idx,
        );
        let base = vertices.len() as u32;
        vertices.extend(v);
        indices.extend(idx.iter().map(|index| index + base));
    }

    let mid = |i: usize| column(i) as f32 + 0.5;
    let views = [
        ("living_side", Vec3::new(8.5, 3.4, -9.0), Vec3::new(8.5, 2.8, 3.5)),
        ("living_three_quarter", Vec3::new(16.0, 3.6, -3.5), Vec3::new(9.5, 2.7, 3.5)),
        ("zebra_face", Vec3::new(mid(2) + 2.6, 3.3, 1.3), Vec3::new(mid(2) + 0.6, 3.0, 3.5)),
        ("antelope_face", Vec3::new(mid(3) + 2.0, 2.9, 1.8), Vec3::new(mid(3) + 0.4, 2.5, 3.5)),
        ("lion_face", Vec3::new(mid(4) + 2.4, 3.0, 1.6), Vec3::new(mid(4) + 0.5, 2.5, 3.5)),
        ("carcasses", Vec3::new(8.5, 5.2, 4.8), Vec3::new(8.5, 2.2, 8.5)),
        ("skeletons", Vec3::new(8.5, 4.8, 8.8), Vec3::new(8.5, 2.1, 12.5)),
        ("skeleton_antelope", Vec3::new(mid(3) + 1.2, 3.4, 10.4), Vec3::new(mid(3), 2.2, 12.5)),
        ("skeleton_lion", Vec3::new(mid(4) + 1.4, 3.6, 10.2), Vec3::new(mid(4), 2.2, 12.5)),
    ];
    for (name, eye, look) in views {
        let picture = draw_terrain_as(
            device, queue, &textures, &vertices, &indices, &[], &[],
            eye, look, wgpu::Color { r: 0.62, g: 0.72, b: 0.86, a: 1.0 },
            "fs_cutout", 1,
        );
        let _ = picture.save(format!("{dir}/savanna_animals_{name}.png"));
    }
    println!("savanna animal pictures in {dir}");
}

/// **Every animal, standing, walking and turning, through the real
/// shader** -- the pictures an argument about how the bestiary moves and
/// how it is drawn has to be had over.
///
/// ```text
/// GPU_REPRO_DIR=C:/Users/Admin/Downloads/flatcraft/shots/animals \
///     cargo test -p primitive_client --lib \
///     how_every_animal_stands_walks_and_turns -- --ignored --nocapture
/// ```
///
/// Four pictures a species, from two fixed angles so a before and an
/// after can be laid side by side: side on standing, side on a quarter
/// stride into a walk, and a three-quarter view banking each way at a
/// run. The bank is what a turn looks like from in front and nothing at
/// all from directly beside, which is why the turning pair has its own
/// camera.
///
/// On a patch of the real turf, meshed by the real mesher, because an
/// animal against an empty sky is an animal whose legs nobody can see
/// the ends of.
///
/// **Give `GPU_REPRO_DIR` an absolute directory**: a test runs in the
/// crate's own directory.
#[test]
#[ignore = "a tool: needs a GPU; writes a picture of every animal to GPU_REPRO_DIR"]
fn how_every_animal_stands_walks_and_turns() {
    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let Ok(dir) = std::env::var("GPU_REPRO_DIR") else {
        println!("set GPU_REPRO_DIR to keep the pictures");
        return;
    };
    let _ = std::fs::create_dir_all(&dir);
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, 16).expect("textures load");

    use crate::logic::animal_model::{build, Motion};
    use crate::logic::chunk_manager::ChunkManager;
    use primitive_shared::animals::Species;
    use primitive_shared::lighting::LightMap;
    use primitive_shared::types::{
        Chunk, ChunkPos, BLOCK_AIR, BLOCK_GRASS, BLOCK_STONE, CHUNK_SIZE_X, CHUNK_SIZE_Z,
        CHUNK_VOLUME,
    };

    // One patch of turf, meshed once: every animal stands on the same
    // ground, so two pictures differ only by what is in them.
    let pos = ChunkPos::new(0, 0);
    let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
    for z in 0..CHUNK_SIZE_Z {
        for x in 0..CHUNK_SIZE_X {
            blocks[Chunk::index(x, 0, z)] = BLOCK_STONE;
            blocks[Chunk::index(x, 1, z)] = BLOCK_GRASS;
        }
    }
    let mut chunks = ChunkManager::new(4);
    chunks.insert(Chunk { pos, blocks });
    let mut light = LightMap::new();
    light.load_chunk(&chunks, pos);
    let mut cache = crate::engine::mesh::Neighbourhood::default();
    cache.fill(pos, &chunks, &light);
    let mut mesh = crate::engine::mesh::MeshBuffers::default();
    crate::engine::mesh::build_mesh(
        pos,
        &cache,
        &textures.face_layers(),
        &primitive_shared::worldgen::WorldGen::new(0),
        &mut mesh,
    );
    let ground = (mesh.vertices.clone(), mesh.indices[..mesh.sprite_end as usize].to_vec());

    // A quarter of the way into a stride, where the legs are at their
    // widest: `animal_model::STRIDE` turns blocks walked into radians.
    let quarter = std::f32::consts::FRAC_PI_2 / 2.0;
    for &species in Species::ALL {
        let centre = Vec3::new(8.5, 2.0 + species.height() * 0.5, 8.5);
        let run = species.run_speed().max(1.0);
        let poses: [(&str, f32, Motion); 10] = [
            ("standing", 0.0, Motion::default()),
            (
                "walking",
                0.0,
                Motion { speed: species.walk_speed(), walked: quarter / 2.0, ..Default::default() },
            ),
            // Turning at a run, seen from in front: the bank is across
            // the body and invisible from directly beside it.
            (
                "turning_right",
                0.0,
                Motion { speed: run, walked: quarter / 2.0, turning: 2.5, ..Default::default() },
            ),
            (
                "turning_left",
                0.0,
                Motion { speed: run, walked: quarter / 2.0, turning: -2.5, ..Default::default() },
            ),
            // **The gaits and the rest** (`animal_model::gait_of`,
            // `Motion::lie`, `Motion::glance`, `Motion::swim`): a trot and a
            // gallop a quarter into the stride, lying down, the head turned
            // to a sound on its right, halfway down the death fall, and
            // swimming.
            ("trotting", 0.0, Motion { speed: run * 0.6, walked: quarter / 2.0, gait: Some(1.0), ..Default::default() }),
            ("galloping", 0.0, Motion { speed: run, walked: quarter / 2.0, gait: Some(2.0), ..Default::default() }),
            ("lying", 0.0, Motion { lie: 1.0, ..Default::default() }),
            ("glancing", 0.0, Motion { glance: 0.9, ..Default::default() }),
            ("falling", 0.0, Motion { fallen: 0.45, ..Default::default() }),
            ("swimming", 0.0, Motion { swim: 1.0, ..Default::default() }),
        ];
        for (name, yaw, motion) in poses {
            let (mut vertices, mut indices) = (ground.0.clone(), ground.1.clone());
            let (mut v, mut idx) = (Vec::new(), Vec::new());
            build(
                species,
                centre,
                yaw,
                motion,
                &textures.face_layers(),
                (15, 0),
                &mut v,
                &mut idx,
            );
            let base = vertices.len() as u32;
            vertices.extend(v);
            indices.extend(idx.iter().map(|i| i + base));
            // Framed off the animal's own size, so a hare and a bear
            // both fill the picture.
            let reach = species.length().max(species.height()).max(0.4);
            let (eye, at) = if name.starts_with("turning") {
                (
                    // Head on: a bank is a roll about the animal's own
                    // length, so from in front it is the whole picture
                    // and from beside it is a handful of pixels.
                    centre + Vec3::new(reach * 1.5, reach * 0.12, -reach * 0.25),
                    centre - Vec3::Y * reach * 0.05,
                )
            } else {
                (
                    centre + Vec3::new(0.0, reach * 0.22, -reach * 1.25),
                    centre - Vec3::Y * reach * 0.1,
                )
            };
            let picture = draw_terrain_as(
                device,
                queue,
                &textures,
                &vertices,
                &indices,
                &[],
                &[],
                eye,
                at,
                wgpu::Color { r: 0.62, g: 0.72, b: 0.86, a: 1.0 },
                "fs_cutout",
                1,
            );
            let _ = picture.save(format!("{dir}/{}_{name}.png", species.name()));
        }
    }
    println!("animal pictures in {dir}");
}

/// **Every animal side on, at three quarters and from thirty blocks, as
/// a before and an after** -- the pictures the voxel pass was judged by.
///
/// ```text
/// GPU_REPRO_DIR=C:/abs/voxel-animals VOXEL_TAG=before \
///     cargo test -p primitive_client --lib \
///     what_every_animal_looks_like_side_on_and_from_thirty_blocks -- --ignored --nocapture
/// ```
///
/// Written for "всё должно быть воксельным" and "каждый вид должен
/// узнаваться по силуэту с тридцати блоков". The side and the three
/// quarters are framed off the animal's own size, so a frog and an elk
/// both fill their picture and a before and an after of one species can
/// be laid side by side. **The thirty-block picture is not framed at
/// all**: it is the game's own field of view from a player's eye thirty
/// blocks off, which is the only honest way to ask what a silhouette
/// reads as at that distance -- a closer camera flatters every model.
///
/// `VOXEL_TAG` goes in front of every file name, so one directory holds
/// both runs.
#[test]
#[ignore = "a tool: needs a GPU; writes pictures of every animal to GPU_REPRO_DIR"]
fn what_every_animal_looks_like_side_on_and_from_thirty_blocks() {
    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let Ok(dir) = std::env::var("GPU_REPRO_DIR") else {
        println!("set GPU_REPRO_DIR to keep the pictures");
        return;
    };
    let tag = std::env::var("VOXEL_TAG").unwrap_or_else(|_| "now".to_string());
    let _ = std::fs::create_dir_all(&dir);
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, 16).expect("textures load");

    use crate::logic::animal_model::{build, Motion};
    use crate::logic::chunk_manager::ChunkManager;
    use primitive_shared::animals::Species;
    use primitive_shared::lighting::LightMap;
    use primitive_shared::types::{
        Chunk, ChunkPos, BLOCK_AIR, BLOCK_GRASS, BLOCK_STONE, CHUNK_SIZE_X, CHUNK_SIZE_Z,
        CHUNK_VOLUME,
    };

    // Turf under the animal and far enough round it that the
    // thirty-block camera stands on ground too.
    let mut ground_vertices = Vec::new();
    let mut ground_indices: Vec<u32> = Vec::new();
    for (cx, cz) in [(0, 0), (0, -1), (0, -2), (1, -1), (1, -2)] {
        let pos = ChunkPos::new(cx, cz);
        let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
        for z in 0..CHUNK_SIZE_Z {
            for x in 0..CHUNK_SIZE_X {
                blocks[Chunk::index(x, 0, z)] = BLOCK_STONE;
                blocks[Chunk::index(x, 1, z)] = BLOCK_GRASS;
            }
        }
        let mut chunks = ChunkManager::new(4);
        chunks.insert(Chunk { pos, blocks });
        let mut light = LightMap::new();
        light.load_chunk(&chunks, pos);
        let mut cache = crate::engine::mesh::Neighbourhood::default();
        cache.fill(pos, &chunks, &light);
        let mut mesh = crate::engine::mesh::MeshBuffers::default();
        crate::engine::mesh::build_mesh(
            pos,
            &cache,
            &textures.face_layers(),
            &primitive_shared::worldgen::WorldGen::new(0),
            &mut mesh,
        );
        let base = ground_vertices.len() as u32;
        ground_vertices.extend(mesh.vertices.iter().copied());
        ground_indices.extend(mesh.indices[..mesh.sprite_end as usize].iter().map(|i| i + base));
    }

    for &species in Species::ALL {
        let centre = Vec3::new(8.5, 2.0 + species.height() * 0.5, 8.5);
        let (mut vertices, mut indices) = (ground_vertices.clone(), ground_indices.clone());
        let (mut v, mut idx) = (Vec::new(), Vec::new());
        // Facing +X, so -Z is its left flank.
        build(species, centre, 0.0, Motion::default(), &textures.face_layers(), (15, 0), &mut v, &mut idx);
        let base = vertices.len() as u32;
        vertices.extend(v);
        indices.extend(idx.iter().map(|i| i + base));
        let reach = species.length().max(species.height()).max(0.4);
        let feet = centre.y - species.height() * 0.5;
        let views = [
            ("side", centre + Vec3::new(0.0, reach * 0.15, -reach * 1.2), centre),
            ("three_quarter", centre + Vec3::new(reach * 0.95, reach * 0.45, -reach * 0.95), centre),
            // A player's eye, thirty blocks off across the animal's flank
            // and a little ahead of it.
            ("thirty_blocks", Vec3::new(centre.x + 8.0, feet + 1.6, centre.z - 28.9), centre),
        ];
        for (name, eye, at) in views {
            let picture = draw_terrain_as(
                device,
                queue,
                &textures,
                &vertices,
                &indices,
                &[],
                &[],
                eye,
                at,
                wgpu::Color { r: 0.62, g: 0.72, b: 0.86, a: 1.0 },
                "fs_cutout",
                1,
            );
            let _ = picture.save(format!("{dir}/{tag}_{}_{name}.png", species.name().replace(' ', "_")));
        }
        // **And what only this one does**, three-quarter on: a snake going
        // (its lengths in the wave), a cobra reared, a python round what
        // it holds, a turtle in its shell, a sand viper under the sand, an
        // ostrich on its nest and at a full run.
        let mut own: Vec<(&str, Motion)> = Vec::new();
        if species.is_snake() {
            own.push(("going", Motion { speed: species.walk_speed(), walked: 0.6, reach: Some(1.0), ..Motion::default() }));
        }
        if matches!(species, Species::Turtle | Species::SandViper | Species::Cobra | Species::Python) {
            own.push(("posed", Motion { pose: 1.0, ..Motion::default() }));
        }
        if species == Species::Ostrich {
            own.push(("sitting", Motion { lie: 1.0, ..Motion::default() }));
            own.push(("running", Motion { speed: 9.0, walked: 0.45, reach: Some(1.0), gait: Some(2.0), ..Motion::default() }));
        }
        for (name, motion) in own {
            let (mut vertices, mut indices) = (ground_vertices.clone(), ground_indices.clone());
            let (mut v, mut idx) = (Vec::new(), Vec::new());
            build(species, centre, 0.0, motion, &textures.face_layers(), (15, 0), &mut v, &mut idx);
            let base = vertices.len() as u32;
            vertices.extend(v);
            indices.extend(idx.iter().map(|i| i + base));
            let reach = if name == "posed" && species == Species::Python { 2.2 } else { reach };
            let eye = centre + Vec3::new(reach * 0.95, reach * 0.45, -reach * 0.95);
            let picture = draw_terrain_as(
                device,
                queue,
                &textures,
                &vertices,
                &indices,
                &[],
                &[],
                eye,
                centre,
                wgpu::Color { r: 0.62, g: 0.72, b: 0.86, a: 1.0 },
                "fs_cutout",
                1,
            );
            let _ = picture.save(format!("{dir}/{tag}_{}_{name}.png", species.name().replace(' ', "_")));
        }
    }
    println!("{tag} animal pictures in {dir}");
}

/// **The bear beside the boar and the wolf**, alive, mid-stride, dead,
/// skinned and as bones, through the real shader.
///
/// ```text
/// GPU_REPRO_DIR=C:/abs/shots cargo test -p primitive_client --release --lib \
///     what_a_bear_looks_like -- --ignored --nocapture
/// ```
///
/// Written for "it looks like a capybara": a bear is judged against the
/// two animals it must not be mistaken for, so the line stands boar,
/// wolf, bear, and a second bear caught mid-stride so a paw that parts
/// company with its leg shows. A lone bear is walked round from four
/// sides at a standing player's eye height, because a hump is a side
/// view and a muzzle is a front one. Through `fs_cutout`, for the reason
/// `what_a_savanna_looks_like` gives; **give `GPU_REPRO_DIR` an absolute
/// directory**, a test runs in the crate's own.
#[test]
#[ignore = "a tool: needs a GPU; writes pictures of the bear to GPU_REPRO_DIR"]
fn what_a_bear_looks_like() {
    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let Ok(dir) = std::env::var("GPU_REPRO_DIR") else {
        println!("set GPU_REPRO_DIR to keep the pictures");
        return;
    };
    let _ = std::fs::create_dir_all(&dir);
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, 16).expect("textures load");

    use crate::logic::chunk_manager::ChunkManager;
    use primitive_shared::animals::{carcass_at_stage, Species};
    use primitive_shared::lighting::LightMap;
    use primitive_shared::types::{
        bones_of, Chunk, ChunkPos, BLOCK_AIR, BLOCK_GRASS, BLOCK_STONE, CHUNK_SIZE_X,
        CHUNK_SIZE_Z, CHUNK_VOLUME,
    };

    let pos = ChunkPos::new(0, 0);
    let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
    for z in 0..CHUNK_SIZE_Z {
        for x in 0..CHUNK_SIZE_X {
            blocks[Chunk::index(x, 0, z)] = BLOCK_STONE;
            blocks[Chunk::index(x, 1, z)] = BLOCK_GRASS;
        }
    }
    // Whole, skinned and bones, four cells apart: a bear lies two long.
    blocks[Chunk::index(3, 2, 8)] = carcass_at_stage(Species::Bear, 0);
    blocks[Chunk::index(7, 2, 8)] = carcass_at_stage(Species::Bear, 1);
    blocks[Chunk::index(11, 2, 8)] = bones_of(Species::Bear);
    let mut chunks = ChunkManager::new(4);
    chunks.insert(Chunk { pos, blocks });
    let mut light = LightMap::new();
    light.load_chunk(&chunks, pos);
    let mut cache = crate::engine::mesh::Neighbourhood::default();
    cache.fill(pos, &chunks, &light);
    let mut mesh = crate::engine::mesh::MeshBuffers::default();
    crate::engine::mesh::build_mesh(
        pos,
        &cache,
        &textures.face_layers(),
        &primitive_shared::worldgen::WorldGen::new(0),
        &mut mesh,
    );
    let mut vertices = mesh.vertices.clone();
    let mut indices: Vec<u32> = mesh.indices[..mesh.sprite_end as usize].to_vec();
    // (species, x, z, speed, walked): facing +X, placed by the centre the
    // server sends -- feet on the ground plus half the height. The
    // walking bear is a quarter of a stride in, where the legs are
    // furthest over.
    let herd = [
        (Species::Boar, 2.5, 3.0, 0.0, 0.0),
        (Species::Wolf, 6.0, 3.0, 0.0, 0.0),
        (Species::Bear, 10.0, 3.0, 0.0, 0.0),
        (Species::Bear, 13.8, 3.0, 4.0, std::f32::consts::FRAC_PI_4),
        (Species::Bear, 8.5, 12.5, 0.0, 0.0),
    ];
    for (species, x, z, speed, walked) in herd {
        let centre = Vec3::new(x, 2.0 + species.height() * 0.5, z);
        let (mut v, mut idx) = (Vec::new(), Vec::new());
        crate::logic::animal_model::build(
            species,
            centre,
            0.0,
            crate::logic::animal_model::Motion { walked, speed, ..Default::default() },
            &textures.face_layers(),
            (15, 0),
            &mut v,
            &mut idx,
        );
        let base = vertices.len() as u32;
        vertices.extend(v);
        indices.extend(idx.iter().map(|index| index + base));
    }

    // A standing player's eye is 1.6 over the turf at y = 2.
    let eye_y = 3.6;
    let lone = Vec3::new(8.5, 2.7, 12.5);
    let views = [
        ("line_side", Vec3::new(8.0, eye_y, -6.5), Vec3::new(8.0, 2.7, 3.0)),
        ("line_three_quarter", Vec3::new(16.5, eye_y, -2.5), Vec3::new(9.0, 2.6, 3.0)),
        ("walking_side", Vec3::new(13.8, eye_y, -1.5), Vec3::new(13.8, 2.6, 3.0)),
        ("around_front", lone + Vec3::new(4.5, 0.9, 0.0), lone),
        ("around_back", lone + Vec3::new(-4.5, 0.9, 0.0), lone),
        ("around_left", lone + Vec3::new(0.0, 0.9, -4.5), lone),
        ("around_right", lone + Vec3::new(0.0, 0.9, 4.5), lone),
        ("face", lone + Vec3::new(2.8, 0.6, -1.6), lone + Vec3::new(0.8, 0.2, 0.0)),
        ("carcasses", Vec3::new(7.5, 5.0, 4.2), Vec3::new(7.5, 2.2, 8.5)),
        ("skeleton", Vec3::new(11.5, 3.9, 5.6), Vec3::new(11.5, 2.2, 8.5)),
    ];
    for (name, eye, look) in views {
        let picture = draw_terrain_as(
            device, queue, &textures, &vertices, &indices, &[], &[],
            eye, look, wgpu::Color { r: 0.62, g: 0.72, b: 0.86, a: 1.0 },
            "fs_cutout", 1,
        );
        let _ = picture.save(format!("{dir}/bear_{name}.png"));
    }
    println!("bear pictures in {dir}");
}

#[test]
#[ignore = "a tool: needs a GPU; photographs a savanna"]
fn what_a_savanna_looks_like() {
    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, 16).expect("textures load");

    use crate::logic::chunk_manager::ChunkManager;
    use primitive_shared::lighting::LightMap;
    use primitive_shared::types::{
        block_kind, ChunkPos, BLOCK_LOG, CHUNK_SIZE_X, CHUNK_SIZE_Y, CHUNK_SIZE_Z,
    };
    use primitive_shared::worldgen::{Biome, WorldGen};
    let generator = WorldGen::new(1337);

    // **The place whose surroundings are most savanna, not the first
    // savanna column found.** A boundary column photographs as half
    // a forest, and the picture would then be judging the forest.
    // Ties keep the earlier sample, so the answer is the same every
    // run.
    //
    // **...and among those, the flattest.** The first run of this
    // tool took the first fully savanna square it found, which was a
    // hillside: the picture from above was bare rock faces, and it
    // said nothing about what grows on a plain.
    let savanna = |gx: i32, gz: i32| generator.biome_at(gx, gz) == Biome::Savanna;
    let mut best: Option<((usize, i32), (i32, i32))> = None;
    for gz in (-3000..3000).step_by(48) {
        for gx in (-3000..3000).step_by(48) {
            if !savanna(gx, gz) {
                continue;
            }
            let (mut count, mut low, mut high) = (0usize, i32::MAX, i32::MIN);
            for dz in (-64..=64).step_by(16) {
                for dx in (-64..=64).step_by(16) {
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
    let ((count, flat), at) =
        best.expect("no savanna within three kilometres of spawn on seed 1337");
    println!(
        "savanna at {at:?}: {count} of 81 samples savanna, {} blocks from lowest to highest",
        -flat
    );

    let span = 9i32;
    let first = (
        at.0.div_euclid(CHUNK_SIZE_X as i32) - span / 2,
        at.1.div_euclid(CHUNK_SIZE_Z as i32) - span / 2,
    );
    let origin = (first.0 * CHUNK_SIZE_X as i32, first.1 * CHUNK_SIZE_Z as i32);
    let ground = |lx: i32, lz: i32| generator.height_at(origin.0 + lx, origin.1 + lz);
    let mut chunks = ChunkManager::new(128);
    // Every trunk base in the scene, in scene coordinates, so the
    // close view can stand beside a real tree rather than a guessed
    // one.
    let mut trunks: Vec<(i32, i32, i32)> = Vec::new();
    for dz in 0..span {
        for dx in 0..span {
            let chunk = generator.generate_chunk(ChunkPos::new(first.0 + dx, first.1 + dz));
            for lz in 0..CHUNK_SIZE_Z as i32 {
                for lx in 0..CHUNK_SIZE_X as i32 {
                    let (sx, sz) = (dx * CHUNK_SIZE_X as i32 + lx, dz * CHUNK_SIZE_Z as i32 + lz);
                    let h = ground(sx, sz);
                    if h + 1 < CHUNK_SIZE_Y as i32
                        && block_kind(chunk.get(lx as usize, (h + 1) as usize, lz as usize))
                            == BLOCK_LOG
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
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    for dz in 0..span {
        for dx in 0..span {
            let pos = ChunkPos::new(first.0 + dx, first.1 + dz);
            let mut cache = crate::engine::mesh::Neighbourhood::default();
            cache.fill(pos, &chunks, &light);
            let mut mesh = crate::engine::mesh::MeshBuffers::default();
            crate::engine::mesh::build_mesh(pos, &cache, &textures.face_layers(), &generator, &mut mesh);
            let base = vertices.len() as u32;
            for mut vertex in mesh.vertices.iter().copied() {
                vertex.position[0] += (dx * CHUNK_SIZE_X as i32) as f32;
                vertex.position[2] += (dz * CHUNK_SIZE_Z as i32) as f32;
                vertices.push(vertex);
            }
            indices.extend(mesh.indices[..mesh.sprite_end as usize].iter().map(|i| i + base));
        }
    }

    let size = span * CHUNK_SIZE_X as i32;
    let middle = size / 2;
    println!("{} trees in a {size}-block square", trunks.len());
    // A player's eye: feet on the block above the ground, eyes a
    // block and a bit over that.
    let eye_over = |lx: i32, lz: i32| ground(lx, lz) as f32 + 2.62;
    // **Standing in the open, not under a tree.** The first pair of
    // pictures put the eye wherever the arithmetic said, and one of
    // them came out as the underside of an oak. A column with no
    // trunk within seven of it cannot be under a crown: no crown
    // reaches further than `ACACIA_REACH` from its root.
    let open = |lx: i32, lz: i32| {
        trunks.iter().all(|&(x, _, z)| (x - lx).abs().max((z - lz).abs()) > 7)
    };
    let row = (0..middle)
        .flat_map(|d| [middle + d, middle - d])
        .find(|&z| open(10, z))
        .unwrap_or(middle);
    let mut views = vec![
        (
            "across_the_plain",
            Vec3::new(10.5, eye_over(10, row), row as f32 + 0.5),
            Vec3::new(size as f32 - 10.0, ground(size - 10, row) as f32 + 3.0, row as f32),
        ),
        (
            "from_above",
            Vec3::new(-12.0, ground(middle, middle) as f32 + 48.0, -12.0),
            Vec3::new(middle as f32, ground(middle, middle) as f32, middle as f32),
        ),
    ];
    // A lone tree, where there is one: the first run stood beside the
    // tree nearest the middle and put the camera inside the crown of
    // its neighbour.
    let lone: Vec<(i32, i32, i32)> = trunks
        .iter()
        .copied()
        .filter(|&(x, _, z)| {
            trunks.iter().all(|&(ox, _, oz)| {
                (ox, oz) == (x, z) || (ox - x).abs().max((oz - z).abs()) > 12
            })
        })
        .collect();
    let pool = if lone.is_empty() { &trunks } else { &lone };
    if let Some(&(tx, th, tz)) = pool
        .iter()
        .min_by_key(|(x, _, z)| (x - middle).pow(2) + (z - middle).pow(2))
    {
        println!("the tree photographed close up stands at scene ({tx},{th},{tz})");
        // From whichever side is open, for the reason above: the
        // second run stood sixteen blocks off a lone tree and against
        // the stem of the next one.
        let around = [(-15, -6), (-15, 6), (15, -6), (15, 6), (-6, -15), (6, -15), (-6, 15), (6, 15)];
        let (ex, ez) = around
            .iter()
            .map(|&(dx, dz)| (tx + dx, tz + dz))
            .find(|&(x, z)| (0..size).contains(&x) && (0..size).contains(&z) && open(x, z))
            .unwrap_or(((tx - 16).max(0), (tz - 7).max(0)));
        views.push((
            "beside_a_tree",
            Vec3::new(ex as f32 + 0.5, eye_over(ex, ez).max(th as f32 + 2.62), ez as f32 + 0.5),
            Vec3::new(tx as f32 + 0.5, th as f32 + 5.0, tz as f32 + 0.5),
        ));
    }
    for (name, eye, look) in views {
        // **Through the cutout entry, not the solid one.** The first
        // run used `draw_world`, which sends everything through
        // `fs_solid`: every tuft of grass and every leaf came out a
        // white rectangle, because the transparent half of the
        // picture is only thrown away by `fs_cutout`'s `discard`.
        // Opaque faces are the same through either.
        let picture = draw_terrain_as(
            device, queue, &textures, &vertices, &indices, &[], &[],
            eye, look, wgpu::Color { r: 0.62, g: 0.72, b: 0.86, a: 1.0 },
            "fs_cutout", 1,
        );
        let _ = picture.save(format!("{out}/savanna_{name}.png"));
    }
    println!("savanna pictures in {out}");
}

/// **One grove of palms from the beach, from one place every run**, so a
/// change to how palms are grown or drawn has a before and an after.
///
/// ```text
/// GPU_REPRO_DIR=C:/abs/shots PALM_AT=<x>,<z> PALM_SEED=1337 cargo test -p primitive_client --lib \
///     what_the_palms_look_like -- --ignored --nocapture
/// ```
///
/// `what_the_climate_looks_like` finds the beach chunk with the most palm
/// in it, and that is a different chunk as soon as the generator plants
/// palms differently -- which is exactly the change that wants comparing.
/// So the column is given, and the camera is worked out from the ground
/// alone: on the sand, along the shore, and a second time out over the
/// water. The name of each picture carries `PALM_TAG`, so a before and an
/// after can sit in one directory.
#[test]
#[ignore = "a tool: needs a GPU; photographs one grove of palms from fixed places"]
fn what_the_palms_look_like() {
    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    use crate::logic::chunk_manager::ChunkManager;
    use primitive_shared::lighting::LightMap;
    use primitive_shared::types::{block_kind, ChunkPos, BLOCK_PALM_COCONUTS, BLOCK_PALM_TRUNK, CHUNK_SIZE_X, CHUNK_SIZE_Y, CHUNK_SIZE_Z};
    use primitive_shared::worldgen::{Biome, Preset, WorldGen, Zone, SEA_LEVEL};

    let (Ok(out), Ok(spot)) = (std::env::var("GPU_REPRO_DIR"), std::env::var("PALM_AT")) else {
        println!("set GPU_REPRO_DIR and PALM_AT=<x>,<z> (or PALM_AT=beach) to take the pictures");
        return;
    };
    let seed = std::env::var("PALM_SEED").ok().and_then(|s| s.parse().ok()).unwrap_or(1337u32);
    let tag = std::env::var("PALM_TAG").unwrap_or_default();
    let generator = WorldGen::with_zone(seed, Preset::Normal, Zone::Tropics);
    // **`PALM_AT=beach`**: the first beach chunk out from the origin, in the
    // order `worldgen`'s own palm tests walk them (`beach_chunks`), that has
    // a bunch of coconuts in it. A place nobody has to write down to find
    // again, for a change to how a palm is drawn rather than where it grows.
    let found = if spot.trim() == "beach" {
        (-24..24)
            .flat_map(|cz| (-24..24).map(move |cx| (cx, cz)))
            .filter(|&(cx, cz)| generator.biome_at(cx * 16 + 8, cz * 16 + 8) == Biome::Beach)
            .find_map(|(cx, cz)| {
                let chunk = generator.generate_chunk(ChunkPos::new(cx, cz));
                (0..CHUNK_SIZE_Z).flat_map(|lz| (0..CHUNK_SIZE_X).map(move |lx| (lx, lz))).find_map(|(lx, lz)| {
                    (0..CHUNK_SIZE_Y)
                        .any(|ly| block_kind(chunk.get(lx, ly, lz)) == BLOCK_PALM_COCONUTS)
                        .then_some((cx * 16 + lx as i32, cz * 16 + lz as i32))
                })
            })
    } else {
        spot.split_once(',').and_then(|(x, z)| Some((x.trim().parse::<i32>().ok()?, z.trim().parse::<i32>().ok()?)))
    };
    let Some((gx, gz)) = found else {
        println!("PALM_AT is <x>,<z>, or beach -- and no beach near the origin had a palm with coconuts");
        return;
    };
    std::fs::create_dir_all(&out).expect("output directory");
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, 16).expect("textures load");

    const SPAN: i32 = 5;
    let side = CHUNK_SIZE_X as i32;
    let first = (gx.div_euclid(side) - SPAN / 2, gz.div_euclid(side) - SPAN / 2);
    let mut chunks = ChunkManager::new(128);
    for dz in 0..SPAN {
        for dx in 0..SPAN {
            chunks.insert(generator.generate_chunk(ChunkPos::new(first.0 + dx, first.1 + dz)));
        }
    }
    let mut light = LightMap::new();
    for dz in 0..SPAN {
        for dx in 0..SPAN {
            light.load_chunk(&chunks, ChunkPos::new(first.0 + dx, first.1 + dz));
        }
    }
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    for dz in 0..SPAN {
        for dx in 0..SPAN {
            let pos = ChunkPos::new(first.0 + dx, first.1 + dz);
            let mut cache = crate::engine::mesh::Neighbourhood::default();
            cache.fill(pos, &chunks, &light);
            let mut mesh = crate::engine::mesh::MeshBuffers::default();
            crate::engine::mesh::build_mesh(pos, &cache, &textures.face_layers(), &generator, &mut mesh);
            let base = vertices.len() as u32;
            for mut vertex in mesh.vertices.iter().copied() {
                vertex.position[0] += (dx * side) as f32;
                vertex.position[2] += (dz * side) as f32;
                vertices.push(vertex);
            }
            indices.extend(mesh.indices.iter().map(|i| i + base));
        }
    }
    let corner = Vec3::new((first.0 * side) as f32, 0.0, (first.1 * side) as f32);
    let sky = wgpu::Color { r: 0.62, g: 0.72, b: 0.86, a: 1.0 };
    let shoot = |name: &str, eye: Vec3, look: Vec3| {
        let picture = draw_terrain_as(device, queue, &textures, &vertices, &indices, &[], &[], eye - corner, look - corner, sky, "fs_cutout", 1);
        let _ = picture.save(format!("{out}/{name}{tag}.png"));
    };
    // The sea is the lowest way out of the grove; along the shore is
    // square to it.
    let sea = [(1, 0), (-1, 0), (0, 1), (0, -1)]
        .into_iter()
        .min_by_key(|&(dx, dz)| generator.height_at(gx + dx * 14, gz + dz * 14))
        .unwrap_or((1, 0));
    let (px, pz) = (sea.1, -sea.0);
    let ground = generator.height_at(gx, gz).max(SEA_LEVEL) as f32;
    let grove = Vec3::new(gx as f32 + 0.5, ground + 7.0, gz as f32 + 0.5);
    let stand = |x: i32, z: i32| Vec3::new(x as f32 + 0.5, generator.height_at(x, z).max(SEA_LEVEL) as f32 + 2.62, z as f32 + 0.5);
    println!("palms at {gx},{gz} on seed {seed}: the sea is towards {sea:?}");
    shoot("palms_along_the_shore", stand(gx + px * 16 + sea.0 * 2, gz + pz * 16 + sea.1 * 2), grove - Vec3::new(0.0, 1.5, 0.0));
    shoot("palms_from_under_the_crowns", stand(gx - sea.0 * 3, gz - sea.1 * 3), grove + Vec3::new(sea.0 as f32 * 2.0, 2.0, sea.1 as f32 * 2.0));
    shoot(
        "palms_from_the_water",
        Vec3::new((gx + sea.0 * 20) as f32 + 0.5, SEA_LEVEL as f32 + 3.5, (gz + sea.1 * 20) as f32 + 0.5),
        grove - Vec3::new(0.0, 2.0, 0.0),
    );
    shoot("palms_from_above", grove + Vec3::new(-sea.0 as f32 * 12.0 + px as f32 * 12.0, 16.0, -sea.1 as f32 * 12.0 + pz as f32 * 12.0), grove);
    // **Close to the bunches**, for "кокосы часто даже не касаются ствола":
    // from the grove the nuts are a few pixels, and a gap of two sixteenths
    // between them and the bark is none. The four nearest the grove, each
    // from square to the side it hangs on -- the bark's face and the nuts
    // against it in profile -- and from under it, where a player looks up.
    let mut bunches: Vec<(i32, i32, i32, (i32, i32))> = Vec::new();
    for x in gx - 12..=gx + 12 {
        for z in gz - 12..=gz + 12 {
            for y in SEA_LEVEL..SEA_LEVEL + 32 {
                if !chunks.block_at(x, y, z).is_some_and(|b| block_kind(b) == BLOCK_PALM_COCONUTS) {
                    continue;
                }
                let trunk = |(ax, az): (i32, i32)| chunks.block_at(x - ax, y, z - az).is_some_and(|b| block_kind(b) == BLOCK_PALM_TRUNK);
                if let Some(away) = [(1, 0), (-1, 0), (0, 1), (0, -1)].into_iter().find(|&side| trunk(side)) {
                    bunches.push((x, y, z, away));
                }
            }
        }
    }
    bunches.sort_by_key(|&(x, y, z, _)| ((x - gx).pow(2) + (z - gz).pow(2), x, y, z));
    for (i, &(x, y, z, (ax, az))) in bunches.iter().take(4).enumerate() {
        let (qx, qz) = (-az as f32, ax as f32);
        let joint = Vec3::new(x as f32 + 0.5 - ax as f32 * 0.5, y as f32 + 0.6, z as f32 + 0.5 - az as f32 * 0.5);
        println!("bunch {i} at {x},{y},{z}, hanging towards {:?}", (ax, az));
        shoot(&format!("palm_bunch_{i}_side"), joint + Vec3::new(qx * 2.2, -0.5, qz * 2.2), joint);
        shoot(&format!("palm_bunch_{i}_under"), joint + Vec3::new(ax as f32 * 1.4 + qx * 0.8, -2.2, az as f32 * 1.4 + qz * 0.8), joint);
    }
    println!("palm pictures in {out}");
}

/// **Palms on a warm coast, a swamp between its pools, and where each of
/// the four zones wakes its player**, through the real mesher.
///
/// ```text
/// GPU_REPRO_DIR=C:/abs/shots cargo test -p primitive_client --lib \
///     what_the_climate_looks_like -- --ignored --nocapture
/// ```
///
/// A tool for the savanna tool's reason: "a slender leaning trunk",
/// "pools between hummocks" and "the tropics look like the tropics" are
/// claims about pictures. The places are found rather than typed in: the
/// beach chunk of a tropical world with the most palm in it, the flattest
/// and most swampy square of a temperate one, and each zone's own spawn
/// column -- the first thing a player who chose that zone sees.
///
/// **Water is in the picture**, unlike the savanna's: a swamp without its
/// pools is a field of mud, so every index the mesher made is drawn.
/// **Give `GPU_REPRO_DIR` an absolute directory**: a test runs in the
/// crate's own directory.
#[test]
#[ignore = "a tool: needs a GPU; photographs palms, a swamp and the four zones"]
fn what_the_climate_looks_like() {
    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let Ok(out) = std::env::var("GPU_REPRO_DIR") else {
        println!("set GPU_REPRO_DIR to keep the pictures");
        return;
    };
    std::fs::create_dir_all(&out).expect("output directory");
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, 16).expect("textures load");

    use crate::logic::chunk_manager::ChunkManager;
    use primitive_shared::lighting::LightMap;
    use primitive_shared::types::{block_kind, Chunk, ChunkPos, BLOCK_PALM_TRUNK, CHUNK_SIZE_X, CHUNK_SIZE_Y};
    use primitive_shared::worldgen::{Biome, Preset, WorldGen, Zone, SEA_LEVEL};

    type Scene = (Vec<Vertex>, Vec<u32>, (i32, i32));
    const SPAN: i32 = 7;
    let side = CHUNK_SIZE_X as i32;
    let sky = wgpu::Color { r: 0.62, g: 0.72, b: 0.86, a: 1.0 };
    // Seven chunks a side round a column, meshed and laid out from the
    // corner chunk's corner, which `shoot` subtracts from world positions.
    let scene = |generator: &WorldGen, (gx, gz): (i32, i32)| -> Scene {
        let first = (gx.div_euclid(side) - SPAN / 2, gz.div_euclid(side) - SPAN / 2);
        let mut chunks = ChunkManager::new(128);
        for dz in 0..SPAN {
            for dx in 0..SPAN {
                chunks.insert(generator.generate_chunk(ChunkPos::new(first.0 + dx, first.1 + dz)));
            }
        }
        let mut light = LightMap::new();
        for dz in 0..SPAN {
            for dx in 0..SPAN {
                light.load_chunk(&chunks, ChunkPos::new(first.0 + dx, first.1 + dz));
            }
        }
        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        for dz in 0..SPAN {
            for dx in 0..SPAN {
                let pos = ChunkPos::new(first.0 + dx, first.1 + dz);
                let mut cache = crate::engine::mesh::Neighbourhood::default();
                cache.fill(pos, &chunks, &light);
                let mut mesh = crate::engine::mesh::MeshBuffers::default();
                crate::engine::mesh::build_mesh(pos, &cache, &textures.face_layers(), generator, &mut mesh);
                let base = vertices.len() as u32;
                for mut vertex in mesh.vertices.iter().copied() {
                    vertex.position[0] += (dx * side) as f32;
                    vertex.position[2] += (dz * side) as f32;
                    vertices.push(vertex);
                }
                indices.extend(mesh.indices.iter().map(|i| i + base));
            }
        }
        (vertices, indices, (first.0 * side, first.1 * side))
    };
    let shoot = |name: &str, built: &Scene, eye: Vec3, look: Vec3| {
        let corner = Vec3::new(built.2 .0 as f32, 0.0, built.2 .1 as f32);
        let picture = draw_terrain_as(
            device, queue, &textures, &built.0, &built.1, &[], &[],
            eye - corner, look - corner, sky, "fs_cutout", 1,
        );
        let _ = picture.save(format!("{out}/{name}.png"));
    };
    let stand = |generator: &WorldGen, x: i32, z: i32| generator.height_at(x, z).max(SEA_LEVEL) as f32 + 2.62;

    // ---- palms on a tropical beach ----
    let tropics = WorldGen::with_zone(1337, Preset::Normal, Zone::Tropics);
    let mut best: Option<(usize, Chunk)> = None;
    for cz in -20..20 {
        for cx in -20..20 {
            if tropics.biome_at(cx * side + 8, cz * side + 8) != Biome::Beach {
                continue;
            }
            let chunk = tropics.generate_chunk(ChunkPos::new(cx, cz));
            let palm = chunk.blocks.iter().filter(|&&b| block_kind(b) == BLOCK_PALM_TRUNK).count();
            if best.as_ref().is_none_or(|(held, _)| palm > *held) {
                best = Some((palm, chunk));
            }
        }
    }
    if let Some((pieces, chunk)) = best.filter(|(pieces, _)| *pieces > 0) {
        // The highest piece of trunk in the chunk: the top of a palm.
        let mut top = (0, 0, 0);
        for y in 0..CHUNK_SIZE_Y {
            for z in 0..CHUNK_SIZE_X {
                for x in 0..CHUNK_SIZE_X {
                    if block_kind(chunk.get(x, y, z)) == BLOCK_PALM_TRUNK {
                        top = (chunk.pos.x * side + x as i32, y as i32, chunk.pos.z * side + z as i32);
                    }
                }
            }
        }
        println!("{pieces} pieces of palm in the beach chunk {:?}; a crown at {top:?}", chunk.pos);
        let built = scene(&tropics, (top.0, top.2));
        // The sea is the lowest way out of the grove.
        let sea = [(1, 0), (-1, 0), (0, 1), (0, -1)]
            .into_iter()
            .min_by_key(|&(dx, dz)| tropics.height_at(top.0 + dx * 14, top.2 + dz * 14))
            .unwrap_or((1, 0));
        let (px, pz) = (sea.1, -sea.0);
        let crown = Vec3::new(top.0 as f32 + 0.5, top.1 as f32 + 0.5, top.2 as f32 + 0.5);
        let along = (top.0 + px * 11 - sea.0 * 2, top.2 + pz * 11 - sea.1 * 2);
        shoot(
            "palms_along_the_beach",
            &built,
            Vec3::new(along.0 as f32 + 0.5, stand(&tropics, along.0, along.1), along.1 as f32 + 0.5),
            crown - Vec3::new(0.0, 3.0, 0.0),
        );
        // Level with the crown and six blocks inland of it, in the air: the
        // first run stood on the dune under a neighbour's crown and saw
        // leaves and sand.
        shoot(
            "coconuts_under_the_crown",
            &built,
            crown + Vec3::new(-sea.0 as f32 * 6.0, -1.5, -sea.1 as f32 * 6.0),
            crown - Vec3::new(0.0, 1.0, 0.0),
        );
        let offshore = (top.0 + sea.0 * 18, top.2 + sea.1 * 18);
        shoot(
            "palms_from_the_sea",
            &built,
            Vec3::new(offshore.0 as f32 + 0.5, SEA_LEVEL as f32 + 3.5, offshore.1 as f32 + 0.5),
            crown - Vec3::new(0.0, 2.0, 0.0),
        );
        shoot("palms_from_above", &built, crown + Vec3::new(-18.0, 30.0, -18.0), crown);
    } else {
        println!("no palm on the beaches round a tropical origin");
    }

    // ---- a swamp ----
    //
    // The flattest square that is most swamp, for the savanna tool's
    // reason: a boundary column photographs half a meadow.
    let temperate = WorldGen::new(7);
    let swamp = |gx: i32, gz: i32| temperate.biome_at(gx, gz) == Biome::Swamp;
    let mut marsh: Option<((usize, i32), (i32, i32))> = None;
    for gz in (-3000..3000).step_by(64) {
        for gx in (-3000..3000).step_by(64) {
            if !swamp(gx, gz) {
                continue;
            }
            let (mut count, mut low, mut high) = (0usize, i32::MAX, i32::MIN);
            for dz in (-32..=32).step_by(8) {
                for dx in (-32..=32).step_by(8) {
                    count += usize::from(swamp(gx + dx, gz + dz));
                    let h = temperate.height_at(gx + dx, gz + dz);
                    (low, high) = (low.min(h), high.max(h));
                }
            }
            let key = (count, -(high - low));
            if marsh.is_none_or(|(held, _)| key > held) {
                marsh = Some((key, (gx, gz)));
            }
        }
    }
    if let Some(((count, _), (gx, gz))) = marsh {
        println!("a swamp at {gx},{gz}: {count} of 81 samples swamp");
        let built = scene(&temperate, (gx, gz));
        let middle = Vec3::new(gx as f32 + 0.5, stand(&temperate, gx, gz) - 2.0, gz as f32 + 0.5);
        let edge = (gx - 16, gz - 5);
        shoot(
            "swamp_at_eye_height",
            &built,
            Vec3::new(edge.0 as f32 + 0.5, stand(&temperate, edge.0, edge.1), edge.1 as f32 + 0.5),
            middle,
        );
        // Over the canopies and close: the first run stood at head height
        // inside a swamp tree's crown.
        shoot("swamp_pools_close", &built, middle + Vec3::new(-10.0, 10.0, -4.0), middle);
        shoot("swamp_from_above", &built, middle + Vec3::new(-14.0, 26.0, -14.0), middle);
    } else {
        println!("no swamp within three kilometres of a temperate origin");
    }

    // ---- where each zone wakes its player ----
    for &zone in Zone::ALL {
        let generator = WorldGen::with_zone(1337, Preset::Normal, zone);
        let (sx, sz) = generator.spawn_column();
        println!("{} wakes its player at {sx},{sz} in {}", zone.name(), generator.biome_at(sx, sz).name());
        let built = scene(&generator, (sx, sz));
        let eye = Vec3::new(sx as f32 + 0.5, stand(&generator, sx, sz), sz as f32 + 0.5);
        shoot(
            &format!("zone_{}_from_spawn", zone.name()),
            &built,
            eye,
            eye + Vec3::new(30.0, -5.0, 12.0),
        );
        // ...and over the trees, looking out: a northern spawn at head
        // height is a tunnel of fir branches and says nothing of the country.
        shoot(
            &format!("zone_{}_overlook", zone.name()),
            &built,
            eye + Vec3::new(0.0, 14.0, 0.0),
            eye + Vec3::new(40.0, -2.0, 16.0),
        );
        shoot(&format!("zone_{}_from_above", zone.name()), &built, eye + Vec3::new(-24.0, 34.0, -24.0), eye);
    }
    println!("climate pictures in {out}");
}

/// Maples in a closed forest and a baobab on the savanna, photographed
/// where the generator actually put them.
///
/// ```text
/// GPU_REPRO_DIR=C:/Users/Admin/Downloads/flatcraft/primitive_client/shots-review/trees \
///     cargo test -p primitive_client --release --lib \
///     what_a_maple_and_a_baobab_look_like -- --ignored --nocapture
/// ```
///
/// A tool for the savanna tool's reason: "one crown in five is red"
/// and "all trunk and no crown" are claims about pictures, and the
/// generator's tests can only count logs.
#[test]
#[ignore = "a tool: needs a GPU; photographs maples and a baobab"]
fn what_a_maple_and_a_baobab_look_like() {
    photograph_tree_country(false);
}

#[test]
#[ignore = "a tool: photographs the generated burnt wood from a fixed seat"]
fn what_the_burnt_trunks_look_like() {
    photograph_tree_country(true);
}

fn photograph_tree_country(burnt: bool) {
    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, 16).expect("textures load");

    use crate::logic::chunk_manager::ChunkManager;
    use primitive_shared::lighting::LightMap;
    use primitive_shared::types::{
        ChunkPos, BLOCK_GRASS, BLOCK_LOG, CHUNK_SIZE_X, CHUNK_SIZE_Y, CHUNK_SIZE_Z,
    };
    use primitive_shared::worldgen::{Biome, WorldGen};
    let generator = if burnt {
        use primitive_shared::worldgen::{Preset, Scale, Zone};
        WorldGen::with_scale(7, Preset::Normal, Zone::Temperate, Scale::Landforms)
    } else {
        WorldGen::new(1337)
    };
    const SPAN: i32 = 7;

    // A square of real chunks round `centre`, lit and meshed with their
    // sprites -- a wood without its undergrowth is a lawn with trees on
    // it -- positioned from the square's first chunk.
    let scene = |centre: ChunkPos| {
        let first = ChunkPos::new(centre.x - SPAN / 2, centre.z - SPAN / 2);
        let mut chunks = ChunkManager::new(128);
        for dz in 0..SPAN {
            for dx in 0..SPAN {
                chunks.insert(generator.generate_chunk(ChunkPos::new(first.x + dx, first.z + dz)));
            }
        }
        let mut light = LightMap::new();
        for dz in 0..SPAN {
            for dx in 0..SPAN {
                light.load_chunk(&chunks, ChunkPos::new(first.x + dx, first.z + dz));
            }
        }
        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        for dz in 0..SPAN {
            for dx in 0..SPAN {
                let pos = ChunkPos::new(first.x + dx, first.z + dz);
                let mut cache = crate::engine::mesh::Neighbourhood::default();
                cache.fill(pos, &chunks, &light);
                let mut mesh = crate::engine::mesh::MeshBuffers::default();
                crate::engine::mesh::build_mesh(pos, &cache, &textures.face_layers(), &generator, &mut mesh);
                let base = vertices.len() as u32;
                for mut vertex in mesh.vertices.iter().copied() {
                    vertex.position[0] += (dx * CHUNK_SIZE_X as i32) as f32;
                    vertex.position[2] += (dz * CHUNK_SIZE_Z as i32) as f32;
                    vertices.push(vertex);
                }
                indices.extend(mesh.indices[..mesh.sprite_end as usize].iter().map(|i| i + base));
            }
        }
        (vertices, indices, (first.x * CHUNK_SIZE_X as i32, first.z * CHUNK_SIZE_Z as i32))
    };
    // Through the cutout entry, for the reason the savanna tool gives.
    let shoot = |name: &str, vertices: &[Vertex], indices: &[u32], eye: Vec3, look: Vec3| {
        let picture = draw_terrain_as(
            device, queue, &textures, vertices, indices, &[], &[],
            eye, look, wgpu::Color { r: 0.62, g: 0.72, b: 0.86, a: 1.0 },
            "fs_cutout", 1,
        );
        let _ = picture.save(format!("{out}/{name}.png"));
    };
    let size = SPAN * CHUNK_SIZE_X as i32;

    if burnt {
        // Pick the seat by biome and ground alone: adding a limb must not
        // move the camera or choose a different patch for the second shot.
        let (x,z) = (-4096..4096).step_by(32).flat_map(|z| (-4096..4096).step_by(32).map(move |x|(x,z)))
            .find(|&(x,z)| [(-16,-16),(0,0),(16,16)].iter().all(|&(dx,dz)| generator.biome_at(x+dx,z+dz)==Biome::DeadForest))
            .expect("no burnt wood on the photograph's seed");
        let (v,i,(ox,oz))=scene(ChunkPos::new(x.div_euclid(16),z.div_euclid(16)));
        let eye=Vec3::new((x-ox-10) as f32,generator.height_at(x-10,z-13) as f32+6.0,(z-oz-13) as f32);
        let look=Vec3::new((x-ox+5) as f32,generator.height_at(x+5,z+5) as f32+3.5,(z-oz+5) as f32);
        println!("burnt wood: {x},{z}; eye {eye:?}, look {look:?}");
        shoot("burnt_wood",&v,&i,eye,look);
        return;
    }

    // ---- maples: the first closed forest, seven samples a side ----
    let forest = |gx: i32, gz: i32| generator.biome_at(gx, gz) == Biome::Forest;
    let wood = (-3000..3000)
        .step_by(64)
        .flat_map(|gz| (-3000..3000).step_by(64).map(move |gx| (gx, gz)))
        .find(|&(gx, gz)| {
            (-48..=48)
                .step_by(16)
                .all(|dz| (-48..=48).step_by(16).all(|dx| forest(gx + dx, gz + dz)))
        })
        .expect("no closed forest within three kilometres of spawn on seed 1337");
    println!("a closed forest at {wood:?}");
    let (vertices, indices, origin) =
        scene(ChunkPos::new(wood.0.div_euclid(CHUNK_SIZE_X as i32), wood.1.div_euclid(CHUNK_SIZE_Z as i32)));
    let h = generator.height_at(origin.0 + size / 2, origin.1 + size / 2) as f32;
    let middle = Vec3::new(size as f32 / 2.0, h + 5.0, size as f32 / 2.0);
    shoot("maples_over_the_wood", &vertices, &indices, Vec3::new(-6.0, h + 30.0, -6.0), middle);
    shoot("maples_from_the_edge", &vertices, &indices, Vec3::new(2.0, h + 10.0, 2.0), middle);

    // ---- a baobab: a two-by-two bole of logs on grass ----
    let mut baobab = None;
    'search: for gz in (-3000..3000).step_by(160) {
        for gx in (-3000..3000).step_by(160) {
            if generator.biome_at(gx, gz) != Biome::Savanna {
                continue;
            }
            let pos = ChunkPos::new(gx.div_euclid(CHUNK_SIZE_X as i32), gz.div_euclid(CHUNK_SIZE_Z as i32));
            let chunk = generator.generate_chunk(pos);
            for z in 0..CHUNK_SIZE_Z - 1 {
                for x in 0..CHUNK_SIZE_X - 1 {
                    let (wx, wz) = (pos.x * CHUNK_SIZE_X as i32 + x as i32, pos.z * CHUNK_SIZE_Z as i32 + z as i32);
                    let y = generator.height_at(wx, wz) + 1;
                    if y < 1 || y >= CHUNK_SIZE_Y as i32 {
                        continue;
                    }
                    let y = y as usize;
                    let bole = [(0, 0), (1, 0), (0, 1), (1, 1)]
                        .iter()
                        .all(|&(dx, dz)| chunk.get(x + dx, y, z + dz) == BLOCK_LOG);
                    if bole
                        && matches!(
                            chunk.get(x, y - 1, z),
                            BLOCK_GRASS
                                | primitive_shared::types::BLOCK_SANDY_SOIL
                                | primitive_shared::types::BLOCK_DRY_TURF
                        )
                    {
                        baobab = Some((wx, y as i32, wz));
                        break 'search;
                    }
                }
            }
        }
    }
    let (bx, by, bz) = baobab.expect("no baobab within three kilometres of spawn on seed 1337");
    println!("a baobab at ({bx},{by},{bz})");
    let (vertices, indices, origin) =
        scene(ChunkPos::new(bx.div_euclid(CHUNK_SIZE_X as i32), bz.div_euclid(CHUNK_SIZE_Z as i32)));
    let (lx, lz, base) = ((bx - origin.0) as f32 + 1.0, (bz - origin.1) as f32 + 1.0, by as f32);
    let bole = Vec3::new(lx, base + 5.0, lz);
    shoot("baobab_close", &vertices, &indices, Vec3::new(lx - 13.0, base + 3.5, lz - 7.0), bole);
    shoot("baobab_from_above", &vertices, &indices, Vec3::new(lx - 14.0, base + 20.0, lz - 14.0), bole);
    println!("tree pictures in {out}");
}

/// An apple tree where the generator grew one: its five to seven apples
/// from a player's height a few blocks off, from further, and from above.
///
/// ```text
/// GPU_REPRO_DIR=C:/Users/Admin/Downloads/flatcraft/primitive_client/shots-review/apples \
///     cargo test -p primitive_client --lib what_an_apple_tree_looks_like -- --ignored --nocapture
/// ```
///
/// **Give `GPU_REPRO_DIR` an absolute directory**, for the branch tool's
/// reason. What the pictures are for: "the fruiting leaf reads as apples
/// from a few blocks away" is a claim about a picture -- the red sits
/// under the climate's tint, in the cutout pass, among leaves of the
/// same green -- and the generator's tests can only count cells.
#[test]
#[ignore = "a tool: needs a GPU; photographs an apple tree"]
fn what_an_apple_tree_looks_like() {
    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, 16).expect("textures load");

    use crate::logic::chunk_manager::ChunkManager;
    use primitive_shared::lighting::LightMap;
    use primitive_shared::types::{
        ChunkPos, BLOCK_APPLE_LEAVES_FRUIT, CHUNK_SIZE_X, CHUNK_SIZE_Z,
    };
    use primitive_shared::worldgen::{Biome, WorldGen};
    let generator = WorldGen::new(1337);
    const SPAN: i32 = 5;

    // **The first apple near spawn with open air beside it for seven
    // blocks**, and the camera goes down that line. The first version of
    // this tool took the first apple it found and stood the camera a few
    // blocks off at a player's height -- which on that plain was inside
    // the next tree's crown, and the pictures were of leaves.
    const CLEAR: i32 = 7;
    fn cell(
        generated: &mut std::collections::HashMap<ChunkPos, primitive_shared::types::Chunk>,
        generator: &WorldGen,
        x: i32,
        y: i32,
        z: i32,
    ) -> primitive_shared::types::BlockId {
        let pos = ChunkPos::new(x.div_euclid(CHUNK_SIZE_X as i32), z.div_euclid(CHUNK_SIZE_Z as i32));
        if !(0..primitive_shared::types::CHUNK_SIZE_Y as i32).contains(&y) {
            return primitive_shared::types::BLOCK_AIR;
        }
        generated
            .entry(pos)
            .or_insert_with(|| generator.generate_chunk(pos))
            .get(x.rem_euclid(CHUNK_SIZE_X as i32) as usize, y as usize, z.rem_euclid(CHUNK_SIZE_Z as i32) as usize)
    }
    let mut generated = std::collections::HashMap::new();
    let mut apple = None;
    'search: for gz in (-2000..2000).step_by(48) {
        for gx in (-2000..2000).step_by(48) {
            if generator.biome_at(gx, gz) != Biome::Plains {
                continue;
            }
            let pos = ChunkPos::new(gx.div_euclid(CHUNK_SIZE_X as i32), gz.div_euclid(CHUNK_SIZE_Z as i32));
            let fruit: Vec<(i32, i32, i32)> = generated
                .entry(pos)
                .or_insert_with(|| generator.generate_chunk(pos))
                .blocks
                .iter()
                .enumerate()
                .filter(|&(_, &b)| b == BLOCK_APPLE_LEAVES_FRUIT)
                .map(|(i, _)| {
                    let (x, z, y) = (i % CHUNK_SIZE_X, (i / CHUNK_SIZE_X) % CHUNK_SIZE_Z, i / (CHUNK_SIZE_X * CHUNK_SIZE_Z));
                    (pos.x * CHUNK_SIZE_X as i32 + x as i32, y as i32, pos.z * CHUNK_SIZE_Z as i32 + z as i32)
                })
                .collect();
            for (x, y, z) in fruit {
                for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    let open = (1..=CLEAR).all(|k| {
                        [y, y - 1].iter().all(|&h| {
                            primitive_shared::types::is_air(cell(&mut generated, &generator, x + dx * k, h, z + dz * k))
                        })
                    });
                    if open {
                        apple = Some(((x, y, z), (dx, dz)));
                        break 'search;
                    }
                }
            }
        }
    }
    let ((ax, ay, az), (lx, lz)) =
        apple.expect("no apple with open air beside it on the plains within two kilometres of spawn on seed 1337");
    println!("an apple at ({ax},{ay},{az}), open towards ({lx},{lz})");

    // A square of real chunks round the apple, lit and meshed with their
    // sprites, positioned from the square's first chunk -- the maple
    // tool's scene.
    let centre = ChunkPos::new(ax.div_euclid(CHUNK_SIZE_X as i32), az.div_euclid(CHUNK_SIZE_Z as i32));
    let first = ChunkPos::new(centre.x - SPAN / 2, centre.z - SPAN / 2);
    let mut chunks = ChunkManager::new(64);
    for dz in 0..SPAN {
        for dx in 0..SPAN {
            chunks.insert(generator.generate_chunk(ChunkPos::new(first.x + dx, first.z + dz)));
        }
    }
    let mut light = LightMap::new();
    for dz in 0..SPAN {
        for dx in 0..SPAN {
            light.load_chunk(&chunks, ChunkPos::new(first.x + dx, first.z + dz));
        }
    }
    let (mut vertices, mut indices): (Vec<Vertex>, Vec<u32>) = (Vec::new(), Vec::new());
    for dz in 0..SPAN {
        for dx in 0..SPAN {
            let pos = ChunkPos::new(first.x + dx, first.z + dz);
            let mut cache = crate::engine::mesh::Neighbourhood::default();
            cache.fill(pos, &chunks, &light);
            let mut mesh = crate::engine::mesh::MeshBuffers::default();
            crate::engine::mesh::build_mesh(pos, &cache, &textures.face_layers(), &generator, &mut mesh);
            let base = vertices.len() as u32;
            for mut vertex in mesh.vertices.iter().copied() {
                vertex.position[0] += (dx * CHUNK_SIZE_X as i32) as f32;
                vertex.position[2] += (dz * CHUNK_SIZE_Z as i32) as f32;
                vertices.push(vertex);
            }
            indices.extend(mesh.indices[..mesh.sprite_end as usize].iter().map(|i| i + base));
        }
    }
    let origin = (first.x * CHUNK_SIZE_X as i32, first.z * CHUNK_SIZE_Z as i32);
    let fruit = Vec3::new((ax - origin.0) as f32 + 0.5, ay as f32 + 0.5, (az - origin.1) as f32 + 0.5);
    let along = Vec3::new(lx as f32, 0.0, lz as f32);
    let shoot = |name: &str, eye: Vec3| {
        let picture = draw_terrain_as(
            device, queue, &textures, &vertices, &indices, &[], &[],
            eye, fruit, wgpu::Color { r: 0.62, g: 0.72, b: 0.86, a: 1.0 },
            "fs_cutout", 1,
        );
        let _ = picture.save(format!("{out}/{name}.png"));
    };
    // Down the clear line, a little under the apple as somebody below a
    // crown looks up at it: three blocks off, then seven -- "from a few
    // blocks away" is the second -- and then from over the wood.
    shoot("apple_tree_close", fruit + along * 3.0 - Vec3::new(0.0, 0.6, 0.0));
    shoot("apple_tree_from_seven_blocks", fruit + along * 7.0 - Vec3::new(0.0, 0.8, 0.0));
    shoot("apple_tree_from_above", fruit + along * 12.0 + Vec3::new(0.0, 8.0, 0.0));
    println!("apple tree pictures in {out}");
}

/// The experimental trees -- trunks, limbs and twigs of different
/// thickness, and saplings -- photographed in a forest the generator
/// grew, beside the same forest in an ordinary world.
///
/// ```text
/// GPU_REPRO_DIR=C:/Users/Admin/Downloads/flatcraft/primitive_client/shots-review/branches \
///     cargo test -p primitive_client --release --lib \
///     what_a_branch_tree_looks_like -- --ignored --nocapture
/// ```
///
/// **Give `GPU_REPRO_DIR` an absolute directory**: a test runs in the
/// crate's directory, and a relative one lands there.
///
/// What the pictures are for, because none of it is a count a
/// generator test can make: a box of bark drawn inside out (the far
/// side of a post through the near one), a pale square of sky under a
/// trunk or a sapling (a model the cover table calls a cube), bark
/// squeezed onto a thin post rather than cut to it, a limb joined
/// back into the trunk as a closed square, and -- in the coarse view --
/// a wood whose far chunks lost their trees or turned them to blocks.
/// It prints the vertices each world costs over the same chunks.
/// The savanna of a branch world: an acacia and a baobab built of
/// pieces, each from four sides close up and once from further off.
///
/// Its own tool rather than a second half of `what_a_branch_tree_looks_like`,
/// which finds a closed forest and has nothing to say about a plain. Both
/// trees are found by their feet in a branch world -- a twelve-wide bough
/// on the ground is an acacia, a sixteen with a sixteen beside it is a
/// baobab's bole -- rather than by where the generator was asked to put
/// one, so what is photographed is what a player walks up to.
#[test]
#[ignore = "a tool: needs a GPU; photographs the branch acacia and baobab"]
fn what_a_branch_savanna_looks_like() {
    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, 16).expect("textures load");

    use crate::logic::chunk_manager::ChunkManager;
    use primitive_shared::lighting::LightMap;
    use primitive_shared::types::{
        block_kind, branch_width, is_branch, Chunk, ChunkPos, BLOCK_AIR, BLOCK_BOUGH, CHUNK_SIZE_X,
        CHUNK_SIZE_Y, CHUNK_SIZE_Z,
    };
    use primitive_shared::worldgen::{Biome, Preset, WorldGen};
    let branching = WorldGen::with_preset(1337, Preset::Normal);
    let (size_x, size_z) = (CHUNK_SIZE_X as i32, CHUNK_SIZE_Z as i32);

    let feet = |chunk: &Chunk| {
        let (mut acacia, mut baobab) = (None, None);
        for y in 1..CHUNK_SIZE_Y - 12 {
            for z in 1..CHUNK_SIZE_Z - 1 {
                for x in 1..CHUNK_SIZE_X - 1 {
                    let here = chunk.get(x, y, z);
                    let under = chunk.get(x, y - 1, z);
                    if block_kind(here) != BLOCK_BOUGH || under == BLOCK_AIR || is_branch(under) {
                        continue;
                    }
                    let at = (chunk.pos.x * size_x + x as i32, y as i32, chunk.pos.z * size_z + z as i32);
                    match branch_width(here) {
                        Some(16) if branch_width(chunk.get(x + 1, y, z)) == Some(16) => {
                            baobab = baobab.or(Some(at))
                        }
                        Some(12) => acacia = acacia.or(Some(at)),
                        _ => {}
                    }
                }
            }
        }
        (acacia, baobab)
    };
    let (mut acacia, mut baobab) = (None, None);
    'search: for gz in (-4000..4000).step_by(96) {
        for gx in (-4000..4000).step_by(96) {
            if branching.biome_at(gx, gz) != Biome::Savanna {
                continue;
            }
            let chunk = branching.generate_chunk(ChunkPos::new(gx.div_euclid(size_x), gz.div_euclid(size_z)));
            let (a, b) = feet(&chunk);
            acacia = acacia.or(a);
            baobab = baobab.or(b);
            if acacia.is_some() && baobab.is_some() {
                break 'search;
            }
        }
    }

    // Three chunks by three round the tree, meshed with their sprites.
    let scene = |foot: (i32, i32, i32)| {
        let centre = ChunkPos::new(foot.0.div_euclid(size_x), foot.2.div_euclid(size_z));
        let first = ChunkPos::new(centre.x - 1, centre.z - 1);
        let mut chunks = ChunkManager::new(64);
        for dz in 0..3 {
            for dx in 0..3 {
                chunks.insert(branching.generate_chunk(ChunkPos::new(first.x + dx, first.z + dz)));
            }
        }
        let mut light = LightMap::new();
        for dz in 0..3 {
            for dx in 0..3 {
                light.load_chunk(&chunks, ChunkPos::new(first.x + dx, first.z + dz));
            }
        }
        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        for dz in 0..3 {
            for dx in 0..3 {
                let pos = ChunkPos::new(first.x + dx, first.z + dz);
                let mut cache = crate::engine::mesh::Neighbourhood::default();
                cache.fill(pos, &chunks, &light);
                let mut mesh = crate::engine::mesh::MeshBuffers::default();
                crate::engine::mesh::build_mesh(pos, &cache, &textures.face_layers(), &branching, &mut mesh);
                let base = vertices.len() as u32;
                for mut vertex in mesh.vertices.iter().copied() {
                    vertex.position[0] += (dx * size_x) as f32;
                    vertex.position[2] += (dz * size_z) as f32;
                    vertices.push(vertex);
                }
                indices.extend(mesh.indices[..mesh.sprite_end as usize].iter().map(|i| i + base));
            }
        }
        (vertices, indices, Vec3::new((first.x * size_x) as f32, 0.0, (first.z * size_z) as f32))
    };
    let photograph = |name: &str, foot: (i32, i32, i32), look_up: f32, close: f32| {
        let (vertices, indices, origin) = scene(foot);
        let target = Vec3::new(foot.0 as f32 + 0.5, foot.1 as f32 + look_up, foot.2 as f32 + 0.5);
        let mut views: Vec<(String, f32, f32)> = ["e", "s", "w", "n"]
            .iter()
            .enumerate()
            .map(|(i, side)| (format!("{name}_close_{side}"), i as f32 * std::f32::consts::FRAC_PI_2 + 0.35, close))
            .collect();
        views.push((format!("{name}_far"), 0.8, close * 2.6));
        for (file, angle, distance) in views {
            let (ex, ez) = (target.x + distance * angle.cos(), target.z + distance * angle.sin());
            let ground = branching.height_at(ex.floor() as i32, ez.floor() as i32) as f32 + 1.0;
            let eye = Vec3::new(ex, ground.max(foot.1 as f32) + 1.8 + distance * 0.15, ez);
            let picture = draw_terrain_as(
                device, queue, &textures, &vertices, &indices, &[], &[],
                eye - origin, target - origin, wgpu::Color { r: 0.62, g: 0.72, b: 0.86, a: 1.0 },
                "fs_cutout", 1,
            );
            let _ = picture.save(format!("{out}/{file}.png"));
        }
    };
    match acacia {
        Some(foot) => {
            println!("a branch acacia at {foot:?}");
            photograph("branch_acacia", foot, 3.5, 8.0);
        }
        None => println!("no branch acacia within four kilometres"),
    }
    match baobab {
        Some(foot) => {
            println!("a branch baobab at {foot:?}");
            photograph("branch_baobab", foot, 5.0, 9.0);
        }
        None => println!("no branch baobab within four kilometres"),
    }
}

#[test]
#[ignore = "a tool: needs a GPU; photographs the experimental trees"]
fn what_a_branch_tree_looks_like() {
    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, 16).expect("textures load");

    use crate::logic::chunk_manager::ChunkManager;
    use primitive_shared::lighting::LightMap;
    use primitive_shared::types::{
        block_kind, branch_width, is_branch, is_cross, is_flat, BlockId, ChunkPos, BLOCK_AIR, BLOCK_BOUGH,
        BLOCK_GRASS, BLOCK_TWIG, CHUNK_SIZE_X, CHUNK_SIZE_Y, CHUNK_SIZE_Z,
    };
    use primitive_shared::worldgen::{Biome, Preset, WorldGen};
    const SEED: u32 = 1337;
    const SPAN: i32 = 5;
    let branching = WorldGen::with_preset(SEED, Preset::Normal);
    let ordinary = WorldGen::with_preset(SEED, Preset::Normal);

    // The first closed forest, as the maple tool finds one.
    let forest = |gx: i32, gz: i32| ordinary.biome_at(gx, gz) == Biome::Forest;
    let wood = (-3000..3000)
        .step_by(64)
        .flat_map(|gz| (-3000..3000).step_by(64).map(move |gx| (gx, gz)))
        .find(|&(gx, gz)| {
            (-32..=32)
                .step_by(16)
                .all(|dz| (-32..=32).step_by(16).all(|dx| forest(gx + dx, gz + dz)))
        })
        .expect("no closed forest within three kilometres of spawn");
    let size = CHUNK_SIZE_X as i32;
    let centre = ChunkPos::new(wood.0.div_euclid(size), wood.1.div_euclid(CHUNK_SIZE_Z as i32));
    let first = ChunkPos::new(centre.x - SPAN / 2, centre.z - SPAN / 2);
    let origin = (first.x * size, first.z * CHUNK_SIZE_Z as i32);
    println!("a closed forest round chunk {centre:?}");

    // The square of chunks, lit and meshed with their sprites, and --
    // for the far view -- coarsened the way a chunk at the second
    // detail band is.
    let scene = |generator: &WorldGen, coarse: bool| {
        let mut chunks = ChunkManager::new(128);
        for dz in 0..SPAN {
            for dx in 0..SPAN {
                chunks.insert(generator.generate_chunk(ChunkPos::new(first.x + dx, first.z + dz)));
            }
        }
        let mut light = LightMap::new();
        for dz in 0..SPAN {
            for dx in 0..SPAN {
                light.load_chunk(&chunks, ChunkPos::new(first.x + dx, first.z + dz));
            }
        }
        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        for dz in 0..SPAN {
            for dx in 0..SPAN {
                let pos = ChunkPos::new(first.x + dx, first.z + dz);
                let mut cache = crate::engine::mesh::Neighbourhood::default();
                cache.fill(pos, &chunks, &light);
                if coarse {
                    crate::engine::lod::coarsen(&mut cache, 2, crate::engine::lod::Quality::Normal);
                }
                let mut mesh = crate::engine::mesh::MeshBuffers::default();
                crate::engine::mesh::build_mesh(pos, &cache, &textures.face_layers(), generator, &mut mesh);
                let base = vertices.len() as u32;
                for mut vertex in mesh.vertices.iter().copied() {
                    vertex.position[0] += (dx * size) as f32;
                    vertex.position[2] += (dz * CHUNK_SIZE_Z as i32) as f32;
                    vertices.push(vertex);
                }
                indices.extend(mesh.indices[..mesh.sprite_end as usize].iter().map(|i| i + base));
            }
        }
        (vertices, indices)
    };
    let shoot = |name: &str, (vertices, indices): &(Vec<Vertex>, Vec<u32>), eye: Vec3, look: Vec3| {
        let picture = draw_terrain_as(
            device, queue, &textures, vertices, indices, &[], &[],
            eye, look, wgpu::Color { r: 0.62, g: 0.72, b: 0.86, a: 1.0 },
            "fs_cutout", 1,
        );
        let _ = picture.save(format!("{out}/{name}.png"));
    };

    // Every block of the square, so a camera can be put in air. **The
    // first run put it at fixed offsets from the tree**, and in a closed
    // wood a fixed offset is inside the next crown: four of the eight
    // pictures were a leaf a hand's width from the lens, and the far
    // one was a cave under the hill behind the tree.
    let mut square = std::collections::HashMap::new();
    for dz in 0..SPAN {
        for dx in 0..SPAN {
            let pos = ChunkPos::new(first.x + dx, first.z + dz);
            square.insert((pos.x, pos.z), branching.generate_chunk(pos));
        }
    }
    let block = |gx: i32, gy: i32, gz: i32| -> BlockId {
        if !(0..CHUNK_SIZE_Y as i32).contains(&gy) {
            return BLOCK_AIR;
        }
        square
            .get(&(gx.div_euclid(size), gz.div_euclid(CHUNK_SIZE_Z as i32)))
            .map_or(BLOCK_AIR, |chunk| {
                chunk.get(gx.rem_euclid(size) as usize, gy as usize, gz.rem_euclid(CHUNK_SIZE_Z as i32) as usize)
            })
    };
    let open = |p: Vec3| {
        let id = block(p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32);
        id == BLOCK_AIR || is_cross(id) || is_flat(id)
    };
    // An eye `distance` across from `target` (world space), `lift` over
    // the ground of its own column, in air -- and, if `sight`, with
    // nothing but air between it and the last block before the target.
    let eye_for = |target: Vec3, distance: f32, lift: f32, sight: bool| -> Option<Vec3> {
        (0..32).find_map(|step| {
            let angle = step as f32 * std::f32::consts::TAU / 32.0 + 0.7;
            let (ex, ez) = (target.x + distance * angle.cos(), target.z + distance * angle.sin());
            let ground = branching.height_at(ex.floor() as i32, ez.floor() as i32) as f32 + 1.0;
            let eye = Vec3::new(ex, ground + lift, ez);
            let span = target - eye;
            let samples = (span.length() * 4.0) as i32;
            let clear = open(eye)
                && (!sight
                    || (0..samples).all(|k| {
                        let p = eye + span * (k as f32 / samples as f32);
                        (p - target).length() < 1.2 || open(p)
                    }));
            clear.then_some(eye)
        })
    };
    let to_local = |world: Vec3| world - Vec3::new(origin.0 as f32, 0.0, origin.1 as f32);

    // A grown tree: the thickest foot standing on grass in the middle
    // chunk, nearest its middle. A sapling: a stem of twigs on grass
    // with no bough near it, so a limb resting on a rise is not taken
    // for one.
    let middle = &square[&(centre.x, centre.z)];
    let mut foot = None;
    let mut sapling = None;
    for y in 1..CHUNK_SIZE_Y - 8 {
        for z in 0..CHUNK_SIZE_Z {
            for x in 0..CHUNK_SIZE_X {
                let here = middle.get(x, y, z);
                if middle.get(x, y - 1, z) != BLOCK_GRASS {
                    continue;
                }
                let at = (centre.x * size + x as i32, y as i32, centre.z * CHUNK_SIZE_Z as i32 + z as i32);
                let off_middle = (x as i32 - 8).abs() + (z as i32 - 8).abs();
                if block_kind(here) == BLOCK_BOUGH
                    && branch_width(here) >= Some(12)
                    && foot.is_none_or(|(_, best)| off_middle < best)
                {
                    foot = Some((at, off_middle));
                }
            }
        }
    }
    // ...and a sapling anywhere in the square, not only the middle
    // chunk: the clearance round grown trees keeps them out of the
    // closed wood a middle chunk is chosen for, and the second run of
    // this tool found none there.
    'saplings: for gz in origin.1 + 3..origin.1 + SPAN * CHUNK_SIZE_Z as i32 - 3 {
        for gx in origin.0 + 3..origin.0 + SPAN * size - 3 {
            let ground = branching.height_at(gx, gz);
            let y = ground + 1;
            if block_kind(block(gx, y, gz)) != BLOCK_TWIG || block(gx, ground, gz) != BLOCK_GRASS {
                continue;
            }
            let stem = (y..y + 6).take_while(|&up| is_branch(block(gx, up, gz))).count() as i32;
            let all_twigs = (y..y + stem).all(|up| block_kind(block(gx, up, gz)) == BLOCK_TWIG);
            let bough_near = (-3..=3).any(|dz| {
                (-3..=3).any(|dx| (0..8).any(|dy| block_kind(block(gx + dx, y + dy, gz + dz)) == BLOCK_BOUGH))
            });
            if stem <= 4 && all_twigs && !bough_near {
                sapling = Some((gx, y, gz));
                break 'saplings;
            }
        }
    }
    let ((fx, fy, fz), _) = foot.expect("no tree of branches in the middle of a forest");
    let trunk = Vec3::new(fx as f32 + 0.5, fy as f32, fz as f32 + 0.5);
    println!("a tree of branches at ({fx},{fy},{fz})");

    let grown = scene(&branching, false);
    let plain = scene(&ordinary, false);
    println!(
        "vertices over {SPAN}x{SPAN} chunks: ordinary {}, branches {}",
        plain.0.len(),
        grown.0.len()
    );
    /// A meshed square of chunks, as `scene` returns it.
    type Scene = (Vec<Vertex>, Vec<u32>);
    let take = |name: &str, pictures: &[(&str, &Scene)], eye: Option<Vec3>, look: Vec3| {
        match eye {
            Some(eye) => {
                for (suffix, scene) in pictures {
                    shoot(&format!("{name}{suffix}"), scene, to_local(eye), to_local(look));
                }
            }
            None => println!("no open place to stand for {name}"),
        }
    };
    let crown = trunk + Vec3::new(0.0, 3.5, 0.0);
    take("branch_tree_close", &[("", &grown)], eye_for(crown, 5.0, 1.6, true).or(eye_for(crown, 7.0, 2.5, true)), crown);
    let overhead = trunk + Vec3::new(0.3, 7.0, 0.2);
    take("branch_tree_from_under", &[("", &grown)], eye_for(trunk, 1.6, 1.0, false), overhead);
    let middle_of_tree = trunk + Vec3::new(0.0, 4.0, 0.0);
    take("branch_wood_mid", &[("", &grown)], eye_for(middle_of_tree, 11.0, 2.0, false), middle_of_tree);
    // The two worlds side by side from over the crowns only: a place
    // in the air of one wood is inside a crown of the other, which is
    // what the ordinary half of the second run's middle view was.
    take(
        "wood_from_above",
        &[("_branches", &grown), ("_ordinary", &plain)],
        Some(trunk + Vec3::new(-20.0, 26.0, -20.0)),
        trunk,
    );
    let far = scene(&branching, true);
    let far_eye = {
        let (ex, ez) = (trunk.x - 34.0, trunk.z - 30.0);
        let ground = branching.height_at(ex as i32, ez as i32).max(fy) as f32;
        Vec3::new(ex, ground + 18.0, ez)
    };
    take("branch_wood_far_coarse", &[("", &far)], Some(far_eye), middle_of_tree);
    match sapling {
        Some((sx, sy, sz)) => {
            let stem = Vec3::new(sx as f32 + 0.5, sy as f32 + 1.2, sz as f32 + 0.5);
            println!("a sapling at ({sx},{sy},{sz})");
            take("sapling_close", &[("", &grown)], eye_for(stem, 2.6, 1.3, true), stem);
            take("sapling_from_eye_height", &[("", &grown)], eye_for(stem, 6.0, 1.6, true), stem);
        }
        None => println!("no sapling in the middle chunk; no sapling pictures"),
    }
    println!("branch pictures in {out}");
}

/// A tool: a meadow several chunks across, drawn through the real
/// shader.
///
/// **Several chunks, and that is the whole point.** The
/// single-chunk plains scene above cannot show this fault at all:
/// a flat chunk roof merges into exactly one rectangle, one
/// rectangle carries exactly one `variation`, and with only one
/// chunk in the picture there is nothing for that one shade to
/// differ *from*. Put four chunks side by side and the meadow
/// comes out as a chequerboard of sixteen-block squares.
///
/// ```text
/// GPU_REPRO_DIR=shots cargo test -p primitive_client --lib     ///     a_meadow_several_chunks_wide -- --ignored --nocapture
/// ```
#[test]
#[ignore = "a tool: needs a GPU"]
fn a_meadow_several_chunks_wide() {
    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, 16).expect("textures load");

    use crate::logic::chunk_manager::ChunkManager;
    use primitive_shared::lighting::LightMap;
    use primitive_shared::types::{
        Chunk, ChunkPos, BLOCK_AIR, BLOCK_GRASS, BLOCK_STONE, CHUNK_SIZE_X, CHUNK_SIZE_Z,
        CHUNK_VOLUME,
    };

    // **Five chunks, not three, and that is not a comfort
    // setting.** With three the camera can see straight out of the
    // generated world down a cave passage, and what comes back is
    // the clear colour -- which the hole-hunting backdrop paints
    // magenta. A previous session read those as cracks in the mesh
    // and went looking for a fault that was the edge of the scene:
    // the same seat at five chunks reports zero uncovered pixels.
    let span = 5i32;
    let mut chunks = ChunkManager::new(64);
    for cz in 0..span {
        for cx in 0..span {
            let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
            for z in 0..CHUNK_SIZE_Z {
                for x in 0..CHUNK_SIZE_X {
                    blocks[Chunk::index(x, 0, z)] = BLOCK_STONE;
                    blocks[Chunk::index(x, 1, z)] = BLOCK_GRASS;
                }
            }
            chunks.insert(Chunk { pos: ChunkPos::new(cx, cz), blocks });
        }
    }
    let mut light = LightMap::new();
    for cz in 0..span {
        for cx in 0..span {
            light.load_chunk(&chunks, ChunkPos::new(cx, cz));
        }
    }

    // Meshed one chunk at a time and moved into place, exactly as
    // the game does it -- a merge can never cross a chunk boundary,
    // and folding the world into one buffer before meshing would
    // hide precisely the seam this is looking for.
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    for cz in 0..span {
        for cx in 0..span {
            let pos = ChunkPos::new(cx, cz);
            let mut cache = crate::engine::mesh::Neighbourhood::default();
            cache.fill(pos, &chunks, &light);
            let mut mesh = crate::engine::mesh::MeshBuffers::default();
            crate::engine::mesh::build_mesh(
                pos,
                &cache,
                &textures.face_layers(),
                &primitive_shared::worldgen::WorldGen::new(0),
                &mut mesh,
            );
            let base = vertices.len() as u32;
            for mut vertex in mesh.vertices.iter().copied() {
                vertex.position[0] += (cx * CHUNK_SIZE_X as i32) as f32;
                vertex.position[2] += (cz * CHUNK_SIZE_Z as i32) as f32;
                vertices.push(vertex);
            }
            indices.extend(mesh.indices[..mesh.sprite_end as usize].iter().map(|i| i + base));
        }
    }
    println!(
        "merge = {}, {} vertices, {} indices",
        crate::engine::mesh::MERGE_COPLANAR_FACES,
        vertices.len(),
        indices.len()
    );

    let tag = if crate::engine::mesh::MERGE_COPLANAR_FACES { "merged" } else { "plain" };
    for (name, eye, at) in [
        // Standing on it, looking across: where a player is.
        ("meadow_standing", Vec3::new(4.5, 3.6, 4.5), Vec3::new(60.0, 2.0, 60.0)),
        // Straight down from high up: a fault welded to the mesh
        // keeps its shape when perspective can no longer be blamed.
        ("meadow_above", Vec3::new(40.0, 46.0, 40.5), Vec3::new(40.0, 2.0, 40.0)),
    ] {
        let png = draw_at(device, queue, &textures, &vertices, &indices, eye, at);
        png.save(format!("{out}/gpu_{name}_{tag}.png")).expect("write png");
    }
    println!("wrote the meadow to {out}");
}

/// TEMPORARY TOOL: a real cave from the real generator, drawn
/// through the real shader.
///
/// ```text
/// GPU_REPRO_DIR=shots cargo test -p primitive_client --lib \
///     real_cave_underground -- --ignored --nocapture
/// ```
#[test]
#[ignore = "a tool: needs a GPU"]
fn real_cave_underground() {
    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, 16).expect("textures load");

    use crate::logic::chunk_manager::ChunkManager;
    use primitive_shared::lighting::LightMap;
    use primitive_shared::types::{ChunkPos, BLOCK_AIR, CHUNK_SIZE_X, CHUNK_SIZE_Z};

    let world = primitive_shared::worldgen::WorldGen::new(1337);
    let span = 5i32;
    let mut chunks = ChunkManager::new(64);
    for cz in 0..span {
        for cx in 0..span {
            chunks.insert(world.generate_chunk(ChunkPos::new(cx, cz)));
        }
    }
    let mut light = LightMap::new();
    for cz in 0..span {
        for cx in 0..span {
            light.load_chunk(&chunks, ChunkPos::new(cx, cz));
        }
    }

    // Somewhere a player would stand in the middle chunk with
    // something to look *along*: a cave you are nose-to-nose with
    // says nothing about specks a few paces off. The seat is the
    // one with the longest straight run of air in front of it.
    let middle = ChunkPos::new(1, 1);
    let chunk = chunks.get(middle).expect("middle chunk").clone();
    let solid = |x: i32, y: i32, z: i32| -> bool {
        if !(0..CHUNK_SIZE_X as i32).contains(&x)
            || !(0..CHUNK_SIZE_Z as i32).contains(&z)
            || y < 0
            || y >= primitive_shared::types::CHUNK_SIZE_Y as i32
        {
            return true;
        }
        chunk.get(x as usize, y as usize, z as usize) != BLOCK_AIR
    };
    let mut best = (0i32, (0f32, 0f32, 0f32), (0f32, 0f32));
    for y in 6..primitive_shared::worldgen::SEA_LEVEL - 6 {
        for lz in 0..CHUNK_SIZE_Z as i32 {
            for lx in 0..CHUNK_SIZE_X as i32 {
                if solid(lx, y, lz) || solid(lx, y + 1, lz) || !solid(lx, y - 1, lz) {
                    continue;
                }
                for (dx, dz) in [(1i32, 0i32), (-1, 0), (0, 1), (0, -1)] {
                    let mut run = 0;
                    while run < 30 && !solid(lx + dx * (run + 1), y + 1, lz + dz * (run + 1)) {
                        run += 1;
                    }
                    if run > best.0 {
                        best = (
                            run,
                            (lx as f32 + 16.5, y as f32 + 1.6, lz as f32 + 16.5),
                            (dx as f32, dz as f32),
                        );
                    }
                }
            }
        }
    }
    let (run, (ex, ey, ez), (dx, dz)) = best;
    println!("a run of {run} block(s) to look along");
    println!("standing in a real cave at {ex}, {ey}, {ez}");

    // A lamp at the player's feet, because the report is about a
    // *dark* ceiling with pale specks on it and a pitch-black cave
    // has neither. Placed before the light is computed, so it is
    // the world's own light and not a shader term.
    {
        let mut lit = chunk.clone();
        lit.set(
            (ex - 16.5) as usize,
            (ey - 1.6) as usize,
            (ez - 16.5) as usize,
            primitive_shared::types::BLOCK_GLOWSTONE,
        );
        chunks.insert(lit);
        light = LightMap::new();
        for cz in 0..span {
            for cx in 0..span {
                light.load_chunk(&chunks, ChunkPos::new(cx, cz));
            }
        }
    }

    // Every chunk meshed and moved to where it is: the repro draws
    // one buffer, and the game's per-draw chunk offset is a zero
    // here, so the offset is folded into the positions instead.
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    for cz in 0..span {
        for cx in 0..span {
            let pos = ChunkPos::new(cx, cz);
            let mut cache = crate::engine::mesh::Neighbourhood::default();
            cache.fill(pos, &chunks, &light);
            let mut mesh = crate::engine::mesh::MeshBuffers::default();
            crate::engine::mesh::build_mesh(
                pos,
                &cache,
                &textures.face_layers(),
                &world,
                &mut mesh,
            );
            let base = vertices.len() as u32;
            for mut vertex in mesh.vertices.iter().copied() {
                vertex.position[0] += (cx * CHUNK_SIZE_X as i32) as f32;
                vertex.position[2] += (cz * CHUNK_SIZE_Z as i32) as f32;
                vertices.push(vertex);
            }
            // Solid and cutout in one pass is enough for looking at
            // stone; the blended range is water and there is none
            // down here.
            indices.extend(mesh.indices[..mesh.sprite_end as usize].iter().map(|i| i + base));
        }
    }
    println!(
        "merge = {}, {} vertices, {} indices",
        crate::engine::mesh::MERGE_COPLANAR_FACES,
        vertices.len(),
        indices.len()
    );

    let eye = Vec3::new(ex, ey, ez);
    let along = Vec3::new(dx, 0.0, dz);

    // **Turned all the way round, because a speck is not where you
    // looked for it.** One seat facing one way is one sample of a
    // fault that is welded to particular faces; the sweep writes a
    // frame every forty-five degrees at three pitches so a detector
    // has something to count and a person has something to open.
    let tag = if crate::engine::mesh::MERGE_COPLANAR_FACES { "merged" } else { "plain" };
    for step in 0..8 {
        let angle = step as f32 * std::f32::consts::FRAC_PI_4;
        let (s, c) = angle.sin_cos();
        for (pitch_name, pitch) in [("down", -0.5f32), ("level", 0.0), ("up", 0.6)] {
            let at = eye + Vec3::new(c, pitch, s);
            let png = draw_at(device, queue, &textures, &vertices, &indices, eye, at);
            png.save(format!("{out}/gpu_cave_sweep_{tag}_{step}_{pitch_name}.png"))
                .expect("write png");
        }
    }

    for (name, at, backdrop) in [
        ("cave_along", eye + along, NIGHT),
        ("cave_along_up", eye + along + Vec3::new(0.0, 0.45, 0.0), NIGHT),
        ("cave_along_down", eye + along - Vec3::new(0.0, 0.35, 0.0), NIGHT),
        ("cave_along_holes", eye + along,
            wgpu::Color { r: 1.0, g: 0.0, b: 1.0, a: 1.0 }),
        ("cave_along_up_holes", eye + along + Vec3::new(0.0, 0.45, 0.0),
            wgpu::Color { r: 1.0, g: 0.0, b: 1.0, a: 1.0 }),
    ] {
        let png = draw_over(device, queue, &textures, &vertices, &indices, eye, at, backdrop);
        let holes = png
            .pixels()
            .filter(|p| p.0[0] > 200 && p.0[1] < 60 && p.0[2] > 200)
            .count();
        println!("  {name}: {holes} magenta pixel(s)");
        png.save(format!("{out}/gpu_{name}.png")).expect("write png");
    }
}

/// One frame of a mesh from `eye`, exactly the way `render` draws
/// terrain: same shader, same layouts, same depth setup.
#[allow(clippy::too_many_arguments)]
/// Draws what the main menu stands in front of, through the real
/// shaders, and says how bright it gets.
///
/// ```text
/// GPU_REPRO_DIR=shots cargo test -p primitive_client --lib \
///     the_menu_backdrop_through_the_real_shader -- --ignored --nocapture
/// ```
///
/// **This is where `menu::SCENE_HIGHLIGHT` comes from**, and it is
/// the only honest way to get it. The veil that keeps the menu
/// legible has to be sized against how bright the picture under it
/// actually is, and that number is not derivable from the palette:
/// it is a texture, times a light, plus a sky, through a fog. So it
/// is rendered and measured.
///
/// What it prints, per place, is the luminance the frame reaches at
/// four percentiles, converted out of sRGB back into the linear
/// light the interface's own colours are written in -- see
/// `widgets::contrast` for why that conversion is the whole
/// difference between a number and a wrong number.
///
/// `MENU_SCENE_ROLL` picks the world, so a backdrop somebody
/// reports can be looked at rather than described.
#[test]
#[ignore = "a tool: needs a GPU; renders the menu's backdrop and measures it"]
fn the_menu_backdrop_through_the_real_shader() {
    use crate::logic::menu_scene::{self, MenuScene, Place};
    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let roll: u32 = std::env::var("MENU_SCENE_ROLL")
        .ok()
        .and_then(|t| t.parse().ok())
        .unwrap_or(7);

    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let settings = crate::settings::ClientSettings::default();
    let textures = TextureManager::load(device, queue, assets, settings.anisotropy)
        .expect("textures load");

    for place in Place::ALL {
        // The scene the game would build, built the way the game
        // builds it -- every core but one, nearest chunk first. A tool
        // may wait for it; the menu may not.
        // At the settings' render distance, or `MENU_SCENE_RADIUS` chunks:
        // the patch is built to the player's reach (`menu_scene::Reach`).
        let mut reach = menu_scene::Reach::of(&settings);
        if let Some(radius) = std::env::var("MENU_SCENE_RADIUS").ok().and_then(|r| r.parse().ok()) {
            reach.radius = radius;
        }
        let mut scene = MenuScene::spawn(Some(place), roll, textures.face_layers(), reach);
        let wanted = reach.chunks();
        let mut meshes: Vec<(ChunkPos, crate::engine::mesh::MeshBuffers)> = Vec::new();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(300);
        while meshes.len() < wanted && std::time::Instant::now() < deadline {
            match scene.poll() {
                Some(built) => meshes.push((built.pos, built.buffers)),
                None => std::thread::sleep(std::time::Duration::from_millis(5)),
            }
        }
        let spot = scene.spot();

        let mut camera = Camera::new(spot.eye.as_dvec3(), 1280.0 / 720.0);
        camera.yaw = scene.yaw();
        camera.pitch = scene.pitch();
        camera.fov_y_radians = settings.fov_degrees.to_radians();
        let png = draw_menu_backdrop(device, queue, &textures, &settings, &camera, &meshes, reach.view_radius_blocks());

        let name = format!("{out}/menu_backdrop_{}.png", place.name());
        png.save(&name).expect("write png");

        // Sorted luminances, so any percentile can be read off.
        let mut light: Vec<f32> = png
            .pixels()
            .map(|p| {
                let to_linear = |b: u8| {
                    let c = b as f32 / 255.0;
                    if c <= 0.04045 {
                        c / 12.92
                    } else {
                        ((c + 0.055) / 1.055).powf(2.4)
                    }
                };
                0.2126 * to_linear(p.0[0])
                    + 0.7152 * to_linear(p.0[1])
                    + 0.0722 * to_linear(p.0[2])
            })
            .collect();
        light.sort_by(f32::total_cmp);
        let at = |q: f32| light[((light.len() - 1) as f32 * q) as usize];
        println!(
            "{:>7} seed {:>10} at {:>6},{:<6} | median {:.3}  p95 {:.3}  p99 {:.3}  p99.9 {:.3}  max {:.3}  -> {name}",
            place.name(),
            spot.seed,
            spot.eye.x.round(),
            spot.eye.z.round(),
            at(0.5),
            at(0.95),
            at(0.99),
            at(0.999),
            at(1.0),
        );
    }
}

/// **Where the speckle comes from.** The mottle, measured against a
/// control that does not have it.
///
/// ```text
/// MOTTLE_REPRO_DIR=shots MOTTLE_SIZE=1920x1080 MOTTLE_PLACE=plain
///     cargo test -p primitive_client --lib
///     the_mottle_at_distance_through_the_real_shader -- --ignored --nocapture
/// ```
///
/// The complaint this was written for is four rounds old: "white
/// speckle when the camera turns", everywhere, on land and on water,
/// thicker toward the horizon. `mottled_shade` is procedural noise
/// evaluated **per fragment** at the full amplitude of one block
/// cell. A texture has mips and averages itself down with distance;
/// this has nothing, so once a screen pixel spans more than one
/// block -- which is what a flat surface seen edge-on does, at every
/// distance, in every direction -- neighbouring pixels draw
/// uncorrelated cells and the surface breaks into per-pixel grain
/// that re-rolls itself whenever the view moves.
///
/// So the test is a control build without one: the shipped shader
/// against the same source with `BLOCK_VARIATION` and
/// `BLOCK_TEMPERATURE` set to zero, one process, one device, one
/// mesh, one viewpoint. What is printed per horizontal band of the
/// screen is
///
/// * **grain** -- how far a pixel sits from the average of its four
///   neighbours. A gradient scores zero on this and a long edge
///   nearly zero; only pixel-scale detail counts, which is exactly
///   the thing being hunted.
/// * **turn** -- how much the band changes when the camera yaws by
///   a twentieth of a degree. Flicker is the difference between two
///   frames, not the brightness inside one.
///
/// Bands, rather than one number for the frame, because the claim
/// being tested is *where* it lands: a mottle that aliases has to
/// be worst where the ground is most nearly edge-on, and that is a
/// band of the screen and not the whole of it.
#[test]
#[ignore = "a tool: needs a GPU; measures the per-pixel mottle against a control"]
fn the_mottle_at_distance_through_the_real_shader() {

    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("MOTTLE_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let size = std::env::var("MOTTLE_SIZE")
        .ok()
        .and_then(|raw| {
            let (w, h) = raw.split_once(['x', 'X'])?;
            Some((w.trim().parse().ok()?, h.trim().parse().ok()?))
        })
        // The player's phone is 2712x1220 and the machine this runs
        // on is not; the default is the desktop size everything
        // else in this file is reviewed at, and the variable is
        // there so the reported screen can be reproduced exactly.
        .unwrap_or((1920u32, 1080u32));
    let step: f32 = std::env::var("MOTTLE_STEP")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0.05);
    let time: f32 = std::env::var("MOTTLE_TIME")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0.32);
    let pitch: f32 = std::env::var("MOTTLE_PITCH")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(-4.0);
    let seed: u32 = std::env::var("MOTTLE_SEED")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(12345);
    let yaw: f32 = std::env::var("MOTTLE_YAW")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0.0);

    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    // The reporter's own settings. Anisotropy is the one that has
    // been blamed for this before, so it is run at the value on the
    // machine the complaint came from rather than at the default.
    let settings = crate::settings::ClientSettings {
        anisotropy: 4,
        fov_degrees: 70.0,
        ..Default::default()
    };
    let textures = TextureManager::load(device, queue, assets, settings.anisotropy)
        .expect("textures load");

    // **A patch the size of the render distance, not the menu's.**
    // The menu's backdrop is two chunks in every direction with the
    // fog pulled in to match, and at thirty-two metres nothing is
    // ever seen edge-on from far enough away to alias. The fault
    // being measured lives in the *far* half of the view, so the
    // patch has to be as deep as the one the game streams.
    let radius = settings.render_distance_chunks;
    let world = primitive_shared::worldgen::WorldGen::with_preset(
        seed,
        primitive_shared::worldgen::Preset::Normal,
    );
    // **The flattest column in the middle chunk, found rather than
    // typed.** The fault under investigation is a fault of ground
    // seen nearly edge-on, so the viewpoint has to be standing on
    // open ground and not halfway up a hillside -- and a hard-coded
    // pair of coordinates becomes a hillside the moment the world
    // generator changes under it, silently, with the tool still
    // printing numbers.
    let flattest = (0..primitive_shared::types::CHUNK_SIZE_X as i32)
        .flat_map(|x| (0..primitive_shared::types::CHUNK_SIZE_Z as i32).map(move |z| (x, z)))
        .map(|(x, z)| {
            let here = world.height_at(x, z);
            let roughness: i32 = (-6..=6)
                .flat_map(|dx| (-6..=6).map(move |dz| (dx, dz)))
                .map(|(dx, dz)| (world.height_at(x + dx, z + dz) - here).abs())
                .sum();
            (roughness, x, z, here)
        })
        .min_by_key(|(roughness, _, _, _)| *roughness)
        .expect("the chunk has columns");
    let ground = flattest.3;
    let eye = Vec3::new(
        flattest.1 as f32 + 0.5,
        ground as f32 + 2.6,
        flattest.2 as f32 + 0.5,
    );
    let meshes = terrain_patch(&world, ChunkPos::new(0, 0), radius, textures.face_layers());

    // The control: the same file with the two amplitudes taken to
    // zero. Asserted rather than hoped for -- a substitution that
    // silently matched nothing would render the shipped shader
    // twice and print a clean bill of health for a broken frame.
    let shipped = include_str!("shader.wgsl");
    let control = shipped
        .replace("const BLOCK_VARIATION: f32 = 0.055;", "const BLOCK_VARIATION: f32 = 0.0;")
        .replace(
            "const BLOCK_TEMPERATURE: f32 = 0.035;",
            "const BLOCK_TEMPERATURE: f32 = 0.0;",
        );
    assert!(control != shipped, "the control shader was not patched");

    let sky = crate::engine::sky::Sky::new(time, 900.0);
    let frame = |source: &str, yaw_offset: f32| {
        let mut camera = Camera::new(eye.as_dvec3(), size.0 as f32 / size.1 as f32);
        camera.yaw = (yaw + yaw_offset).to_radians();
        camera.pitch = pitch.to_radians();
        camera.fov_y_radians = settings.fov_degrees.to_radians();
        draw_scene(
            device, queue, &textures, &settings, &camera, &sky, &meshes, size, source, None,
            None, false, 1,
        )
    };

    println!(
        "seed {seed} at {:.0},{:.0},{:.0} looking {yaw} {pitch} | {}x{} fov {} | {} chunks | turn {step} deg",
        eye.x,
        eye.y,
        eye.z,
        size.0,
        size.1,
        settings.fov_degrees,
        radius,
    );
    println!("            band |   grain on |  grain off |  turn on |  turn off");
    let mut pictures = Vec::new();
    for (name, source) in [("on", shipped), ("off", control.as_str())] {
        let still = frame(source, 0.0);
        let turned = frame(source, step);
        still
            .save(format!("{out}/mottle_{name}.png"))
            .expect("write png");
        pictures.push((name, still, turned));
    }
    const BANDS: usize = 8;
    let grain: Vec<[f64; BANDS]> = pictures.iter().map(|(_, s, _)| banded_grain(s)).collect();
    let turn: Vec<[f64; BANDS]> = pictures
        .iter()
        .map(|(_, s, t)| banded_difference(s, t))
        .collect();
    for band in 0..BANDS {
        let rows = size.1 as usize / BANDS;
        println!(
            "  rows {:>4}-{:<4} | {:10.3} | {:10.3} | {:8.3} | {:9.3}",
            band * rows,
            (band + 1) * rows,
            grain[0][band],
            grain[1][band],
            turn[0][band],
            turn[1][band],
        );
    }
    // ...and what the mottle is worth on its own: the two stills
    // subtracted, which is the term itself with everything it is
    // multiplied into left in place.
    let contribution: [f64; BANDS] = banded_difference(&pictures[0].1, &pictures[1].1);
    println!(
        "  mottle alone, by band: {}",
        contribution
            .iter()
            .map(|v| format!("{v:.2}"))
            .collect::<Vec<_>>()
            .join(" ")
    );
}

/// A square of real world, generated, lit and meshed the way the
/// game does it.
///
/// `menu_scene::MenuScene` does the same thing and is deliberately
/// tiny -- two chunks, because a backdrop behind a menu is not
/// supposed to cost anything. A renderer tool wants the opposite:
/// the whole depth the game streams, because half the faults worth
/// photographing are faults of the *far* half of the frame.
///
/// The padding ring is the part that is easy to leave out and
/// impossible to miss afterwards: a chunk meshed before its
/// neighbours exist is meshed against air, and the patch comes out
/// with a wall down every chunk seam.
fn terrain_patch(
    world: &primitive_shared::worldgen::WorldGen,
    centre: ChunkPos,
    radius: i32,
    layers: crate::engine::texture::FaceLayers,
) -> Vec<(ChunkPos, crate::engine::mesh::MeshBuffers)> {
    use crate::engine::mesh::{build_mesh, MeshBuffers, Neighbourhood};
    use crate::logic::chunk_manager::ChunkManager;
    use primitive_shared::lighting::LightMap;

    let ring = |reach: i32| {
        let mut out = Vec::new();
        for dz in -reach..=reach {
            for dx in -reach..=reach {
                out.push(ChunkPos::new(centre.x + dx, centre.z + dz));
            }
        }
        out
    };
    let mut chunks = ChunkManager::new(radius + 2);
    let padded = ring(radius + 1);
    for pos in &padded {
        chunks.insert(world.generate_chunk(*pos));
    }
    let mut light = LightMap::new();
    for pos in &padded {
        light.load_chunk(&chunks, *pos);
    }
    let mut cache = Neighbourhood::default();
    ring(radius)
        .into_iter()
        .map(|pos| {
            let mut buffers = MeshBuffers::default();
            cache.fill(pos, &chunks, &light);
            build_mesh(pos, &cache, &layers, world, &mut buffers);
            (pos, buffers)
        })
        .collect()
}

/// A pond, a shelving bed, a fall of water and a canopy over the
/// lot -- built by hand rather than found in a seed.
///
/// **Why a hand-built world.** Everything the blended pass can get
/// wrong needs *two* transparent surfaces on one ray, and a
/// generated lake almost never has them: its faces are one flat lid
/// at one height, and two coplanar quads can never overlap on
/// screen. The three arrangements that do overlap -- a fall of
/// water standing in front of a pond, a pond seen from under its own
/// surface, and leaves over water -- have to be placed on purpose or
/// they are not in the picture at all.
///
/// Five chunks square, because the mesher culls against a neighbour
/// that has not arrived by pretending it is solid (see
/// `face_visible`), and a patch narrower than the view is a patch
/// whose edge is in every shot.
pub(crate) fn water_world(
    layers: crate::engine::texture::FaceLayers,
) -> Vec<(ChunkPos, crate::engine::mesh::MeshBuffers)> {
    use crate::engine::mesh::{build_mesh, MeshBuffers, Neighbourhood};
    use crate::logic::chunk_manager::ChunkManager;
    use primitive_shared::lighting::LightMap;
    use primitive_shared::types::{
        Chunk, BLOCK_AIR, BLOCK_GRASS, BLOCK_LEAVES, BLOCK_SAND, BLOCK_STONE, BLOCK_WATER,
        CHUNK_SIZE_X, CHUNK_SIZE_Z, CHUNK_VOLUME,
    };

    const SPAN: i32 = 5;
    // Where the water's lid sits. Everything else is measured from
    // it, so the pond can be made deeper by moving the bed and not
    // by moving two numbers that have to agree.
    const SURFACE: usize = 8;

    let mut chunks = ChunkManager::new(64);
    for cz in 0..SPAN {
        for cx in 0..SPAN {
            let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
            for z in 0..CHUNK_SIZE_Z {
                for x in 0..CHUNK_SIZE_X {
                    let wx = cx * CHUNK_SIZE_X as i32 + x as i32;
                    let wz = cz * CHUNK_SIZE_Z as i32 + z as i32;
                    // The bed: land at the lid's own height, and a
                    // basin cut into it that shelves away from the
                    // near shore. A shelf rather than a box, because
                    // the depth fade is the thing being photographed
                    // and a box has one depth.
                    let bed = if (16..=60).contains(&wx) && (10..=66).contains(&wz) {
                        let shelf = ((wx - 16) / 6).clamp(0, 5);
                        (SURFACE as i32 - 1 - shelf).max(1) as usize
                    } else {
                        SURFACE
                    };
                    for y in 0..=bed {
                        blocks[Chunk::index(x, y, z)] = if y == bed && bed == SURFACE {
                            BLOCK_GRASS
                        } else if y == bed {
                            BLOCK_SAND
                        } else {
                            BLOCK_STONE
                        };
                    }
                    for y in (bed + 1)..=SURFACE {
                        blocks[Chunk::index(x, y, z)] = BLOCK_WATER;
                    }
                    // A fall of water standing in the air over the
                    // pond: two cells across, so a ray through it
                    // meets its near wall and its far wall and
                    // nothing else. This is the only shape the game
                    // has that puts two blended quads of one surface
                    // on one pixel.
                    if (34..=35).contains(&wx) && (36..=37).contains(&wz) {
                        for y in (SURFACE + 1)..=(SURFACE + 9) {
                            blocks[Chunk::index(x, y, z)] = BLOCK_WATER;
                        }
                    }
                    // A canopy over the near half of the pond.
                    if (20..=30).contains(&wx) && (20..=52).contains(&wz) {
                        blocks[Chunk::index(x, SURFACE + 6, z)] = BLOCK_LEAVES;
                    }
                }
            }
            chunks.insert(Chunk {
                pos: ChunkPos::new(cx, cz),
                blocks,
            });
        }
    }

    let mut light = LightMap::new();
    for cz in 0..SPAN {
        for cx in 0..SPAN {
            light.load_chunk(&chunks, ChunkPos::new(cx, cz));
        }
    }
    let mut cache = Neighbourhood::default();
    let mut out = Vec::new();
    for cz in 0..SPAN {
        for cx in 0..SPAN {
            let pos = ChunkPos::new(cx, cz);
            let mut buffers = MeshBuffers::default();
            cache.fill(pos, &chunks, &light);
            build_mesh(
                pos,
                &cache,
                &layers,
                &primitive_shared::worldgen::WorldGen::new(0),
                &mut buffers,
            );
            out.push((pos, buffers));
        }
    }
    out
}


/// **Everything the blended pass does, photographed.**
///
/// ```text
/// WATER_REPRO_DIR=shots cargo test -p primitive_client --lib
///     water_through_the_real_passes -- --ignored --nocapture
/// ```
///
/// One scene, six seats, and the seats are chosen for what a ray
/// from them passes through rather than for what looks nice: the
/// shelving bed (the depth fade), the fall of water over the pond
/// (two blended surfaces on one pixel), the view from under the lid
/// (a back face, which is the whole reason `transparent_pipeline`
/// culls nothing), and the canopy over the water (a cutout in front
/// of a blend).
#[test]
#[ignore = "a tool: needs a GPU; photographs water through the real passes"]
fn water_through_the_real_passes() {
    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("WATER_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let tag = std::env::var("WATER_TAG").unwrap_or_else(|_| "run".to_string());
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    // The reporting player's own settings: a wide lens and the top
    // of the anisotropy slider. A repro at the defaults is a repro
    // of somebody else's frame.
    let settings = crate::settings::ClientSettings {
        anisotropy: 16,
        fov_degrees: 95.0,
        ..Default::default()
    };
    let textures = TextureManager::load(device, queue, assets, settings.anisotropy)
        .expect("textures load");
    let meshes = water_world(textures.face_layers());
    let sky = crate::engine::sky::Sky::new(0.32, 900.0);
    let size = (1280u32, 720u32);

    // (name, eye, yaw degrees, pitch degrees, eye under the lid)
    let seats: [(&str, Vec3, f32, f32, bool); 6] = [
        // On the shore, looking down the shelf: the bed under a
        // window that closes with depth.
        ("shore", Vec3::new(10.5, 10.6, 38.5), 0.0, -14.0, false),
        // The fall of water, with the pond behind it. The near wall
        // and the far wall of one column are on one pixel.
        ("fall", Vec3::new(24.5, 11.0, 38.5), 0.0, -6.0, false),
        // ...and from the side, so the pond's lid crosses it too.
        ("fall_across", Vec3::new(34.5, 11.0, 20.5), 90.0, -4.0, false),
        // Under the lid, looking up at it. The quad here is back
        // facing, and the sky is behind it.
        ("under_up", Vec3::new(40.5, 5.5, 38.5), 0.0, 55.0, true),
        // Under the lid, looking along it at the far shore.
        ("under_across", Vec3::new(40.5, 5.5, 38.5), 0.0, 0.0, true),
        // Leaves over water: a cutout in the depth-writing pass in
        // front of a blend that writes none.
        ("canopy_over_water", Vec3::new(16.5, 10.6, 36.5), 10.0, 12.0, false),
    ];
    for (name, eye, yaw, pitch, submerged) in seats {
        let mut camera = Camera::new(eye.as_dvec3(), size.0 as f32 / size.1 as f32);
        camera.yaw = yaw.to_radians();
        camera.pitch = pitch.to_radians();
        camera.fov_y_radians = settings.fov_degrees.to_radians();
        let png = draw_scene(
            device, queue, &textures, &settings, &camera, &sky, &meshes, size,
            include_str!("shader.wgsl"), None, None, submerged, 1,
        );
        let path = format!("{out}/water_{tag}_{name}.png");
        png.save(&path).expect("write png");
        println!("  {name:>18} -> {path}");
    }
}

/// **What a swimmer sees: the pond from inside it, everywhere in it.**
///
/// ```text
/// WATER_REPRO_DIR=C:/abs/shots cargo test -p primitive_client --lib \
///     what_a_swimmer_sees -- --ignored --nocapture
/// ```
///
/// Written for "под водой есть какие-то светлые полосы": `water_world`'s
/// shelving pond photographed with the eye in the water -- on the bed, by
/// the lid, at the shore, looking along the steps of the shelf and up at
/// the surface -- at noon and at midnight, with one sample a pixel and with
/// four (the reporting player asks for eight, and the game draws eight;
/// this tool's offscreen format is refused it on a GTX 1050 Ti). The fan of pale rays on the lid that
/// this found is `water_glint` in the shader.
#[test]
#[ignore = "a tool: needs a GPU; photographs the pond from inside it"]
fn what_a_swimmer_sees() {
    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("WATER_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let tag = std::env::var("WATER_TAG").unwrap_or_else(|_| "run".to_string());
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    // The reporting player's: fov 90, anisotropy 16.
    let settings = crate::settings::ClientSettings { anisotropy: 16, fov_degrees: 90.0, msaa: 8, ..Default::default() };
    let textures = TextureManager::load(device, queue, assets, settings.anisotropy).expect("textures load");
    let meshes = water_world(textures.face_layers());
    let size = (1280u32, 720u32);
    // (name, eye, yaw degrees, pitch degrees). The lid is drawn at 8.92,
    // the bed steps down a block every six from x = 16 to six deep at 46.
    let seats: [(&str, Vec3, f32, f32); 7] = [
        ("bed_across", Vec3::new(52.5, 3.6, 38.5), 180.0, 0.0),
        ("bed_down", Vec3::new(52.5, 4.6, 38.5), 180.0, -35.0),
        ("mid_up", Vec3::new(50.5, 5.5, 38.5), 90.0, 40.0),
        ("under_lid", Vec3::new(40.5, 8.5, 38.5), 0.0, -8.0),
        ("shore", Vec3::new(22.5, 8.4, 38.5), 180.0, -15.0),
        ("along_shelf", Vec3::new(44.5, 6.0, 26.5), 90.0, -10.0),
        ("shelf_steps", Vec3::new(48.5, 5.0, 38.5), 180.0, -12.0),
    ];
    for (hour, when) in [(0.5f32, "noon"), (0.0, "midnight")] {
        let sky = crate::engine::sky::Sky::new(hour, 900.0);
        for (name, eye, yaw, pitch) in seats {
            for samples in [1u32, 4] {
                let mut camera = Camera::new(eye.as_dvec3(), size.0 as f32 / size.1 as f32);
                camera.yaw = yaw.to_radians();
                camera.pitch = pitch.to_radians();
                camera.fov_y_radians = settings.fov_degrees.to_radians();
                let png = draw_scene(
                    device, queue, &textures, &settings, &camera, &sky, &meshes, size,
                    include_str!("shader.wgsl"), None, None, true, samples,
                );
                let path = format!("{out}/swim_{tag}_{when}_{name}_x{samples}.png");
                png.save(&path).expect("write png");
                println!("  {when} {name:>12} x{samples} -> {path}");
            }
        }
    }
}

/// **The sea floor, photographed from inside the sea.**
///
/// ```text
/// GPU_REPRO_DIR=C:/abs/shots cargo test -p primitive_client --release --lib \
///     what_the_sea_floor_looks_like -- --ignored --nocapture
/// ```
///
/// **Two generated seas rather than a built one**, because the claim
/// being checked is the generator's: a tropical world's reef and a
/// temperate world's kelp forest, each found by counting blocks in the
/// chunks round the origin, and photographed from a swimmer's eye in the
/// middle of it through the real shader with the eye under water -- the
/// underwater fog, the red taken out with distance, the lid of the sea
/// overhead -- and once from above the surface, the way somebody on a
/// boat or a cliff first sees it.
///
/// **A school is laid into the mesh in front of the lens**, built by the
/// same `animal_model::build` the game draws fish with, and put at the
/// head of the chunk's solid range with every boundary shifted past it:
/// a reef without the fish is a picture of rocks, and the entity pass is
/// not something `draw_scene` has.
///
/// **Give `GPU_REPRO_DIR` an absolute directory**: a test runs in the
/// crate's own.
#[test]
#[ignore = "a tool: needs a GPU; photographs the sea floor from under the water"]
fn what_the_sea_floor_looks_like() {
    use primitive_shared::animals::Species;
    use primitive_shared::types::{
        block_kind, BlockId, BLOCK_BRAIN_CORAL, BLOCK_FIRE_CORAL, BLOCK_KELP, BLOCK_KELP_TOP,
        BLOCK_SEA_FAN, BLOCK_STAGHORN_CORAL, CHUNK_SIZE_X, CHUNK_SIZE_Z,
    };
    use primitive_shared::worldgen::{Preset, WorldGen, Zone, SEA_LEVEL};

    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let Ok(dir) = std::env::var("GPU_REPRO_DIR") else {
        println!("set GPU_REPRO_DIR to keep the pictures");
        return;
    };
    let _ = std::fs::create_dir_all(&dir);
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let settings = crate::settings::ClientSettings {
        anisotropy: 16,
        fov_degrees: 80.0,
        ..Default::default()
    };
    let textures = TextureManager::load(device, queue, assets, settings.anisotropy).expect("textures load");
    let sky = crate::engine::sky::Sky::new(0.5, 900.0);
    let size = (1280u32, 720u32);

    // The chunk round the origin with the most of what is wanted in it,
    // among those whose middle is under `depths` blocks of sea.
    let busiest = |world: &WorldGen, wanted: fn(BlockId) -> bool, depths: std::ops::RangeInclusive<i32>| -> (ChunkPos, usize) {
        let mut best = (ChunkPos::new(0, 0), 0);
        for cz in (-60..=60).step_by(3) {
            for cx in (-60..=60).step_by(3) {
                let height = world.height_at(cx * 16 + 8, cz * 16 + 8);
                if !depths.contains(&(SEA_LEVEL - height)) {
                    continue;
                }
                let chunk = world.generate_chunk(ChunkPos::new(cx, cz));
                let mut found = 0;
                for z in 0..CHUNK_SIZE_Z {
                    for x in 0..CHUNK_SIZE_X {
                        for y in (SEA_LEVEL as usize - 24)..SEA_LEVEL as usize {
                            found += wanted(chunk.get(x, y, z)) as usize;
                        }
                    }
                }
                if found > best.1 {
                    best = (ChunkPos::new(cx, cz), found);
                }
            }
        }
        best
    };

    // A model laid into the chunk mesh that holds its centre.
    let lay = |meshes: &mut Vec<(ChunkPos, crate::engine::mesh::MeshBuffers)>, species: Species, at: Vec3, yaw: f32| {
        let chunk = ChunkPos::new((at.x.floor() as i32).div_euclid(16), (at.z.floor() as i32).div_euclid(16));
        let Some((_, mesh)) = meshes.iter_mut().find(|(pos, _)| *pos == chunk) else {
            return;
        };
        let local = Vec3::new(at.x - (chunk.x * 16) as f32, at.y, at.z - (chunk.z * 16) as f32);
        let (mut v, mut idx) = (Vec::new(), Vec::new());
        crate::logic::animal_model::build(species, local, yaw, crate::logic::animal_model::Motion { walked: 3.0, speed: 1.5, ..Default::default() }, &textures.face_layers(), (12, 0), &mut v, &mut idx);
        let base = mesh.vertices.len() as u32;
        mesh.vertices.extend(v);
        let n = idx.len() as u32;
        let mut indices: Vec<u32> = idx.into_iter().map(|i| i + base).collect();
        indices.extend_from_slice(&mesh.indices);
        mesh.indices = indices;
        mesh.solid_index_count += n;
        mesh.leaf_end += n;
        mesh.sprite_end += n;
        for end in &mut mesh.solid_groups {
            *end += n;
        }
    };

    let is_reef: fn(BlockId) -> bool = |b| {
        matches!(block_kind(b), BLOCK_BRAIN_CORAL | BLOCK_FIRE_CORAL | BLOCK_SEA_FAN | BLOCK_STAGHORN_CORAL)
    };
    let is_kelp: fn(BlockId) -> bool = |b| matches!(block_kind(b), BLOCK_KELP | BLOCK_KELP_TOP);
    // The reef is looked for where it lives, in the lit shallows; the kelp
    // where a forest stands tall enough to swim among.
    let scenes = [
        ("reef", WorldGen::with_zone(1337, Preset::Normal, Zone::Tropics), is_reef, 3..=5),
        ("kelp", WorldGen::with_zone(1337, Preset::Normal, Zone::Temperate), is_kelp, 6..=16),
    ];
    for (scene, world, wanted, depths) in scenes {
        let (pos, found) = busiest(&world, wanted, depths);
        println!("{scene}: chunk {pos:?} holds {found}");
        let mut meshes = terrain_patch(&world, pos, 3, textures.face_layers());
        let (cx, cz) = (pos.x as f32 * 16.0 + 8.0, pos.z as f32 * 16.0 + 8.0);
        let floor = world.height_at(cx as i32, cz as i32) as f32;
        let eye = Vec3::new(cx - 6.0, (floor + 3.0).min(SEA_LEVEL as f32 - 0.8), cz + 0.5);
        // A school crossing the view a few blocks out, and in the kelp a
        // cod lower down, further off.
        for i in 0..8 {
            let k = i as f32;
            let at = Vec3::new(eye.x + 5.0 + (k * 1.7).sin() * 1.2, eye.y - 0.6 + (k * 2.3).cos() * 0.6, eye.z - 2.0 + k * 0.55);
            lay(&mut meshes, Species::Fish, at, 1.2 + (k * 0.9).sin() * 0.25);
        }
        if scene == "kelp" {
            lay(&mut meshes, Species::Cod, Vec3::new(eye.x + 9.0, floor + 1.6, eye.z + 3.0), 2.6);
        }
        // What stands round the swimmer, by name: a dark wall in the
        // picture is a stem or a stone, and the picture cannot say which.
        let mut around: std::collections::BTreeMap<&str, usize> = Default::default();
        for dz in -8..=8 {
            for dx in 0..=12 {
                let (gx, gz) = (eye.x.floor() as i32 + dx, eye.z.floor() as i32 + dz);
                let (cpos, lx, lz) = ChunkPos::from_global(gx, gz);
                let chunk = world.generate_chunk(cpos);
                for y in (floor as usize + 1)..(SEA_LEVEL as usize) {
                    let name = primitive_shared::types::block_name(chunk.get(lx, y, lz));
                    if name != "water" {
                        *around.entry(name).or_default() += 1;
                    }
                }
            }
        }
        println!("{scene}: in front of the swimmer, above the floor: {around:?}");
        let seats = [
            ("swimmer", eye, 0.0f32, -10.0f32, true),
            ("down", Vec3::new(eye.x + 3.0, (floor + 6.5).min(SEA_LEVEL as f32 - 0.8), eye.z), 0.0, -48.0, true),
            // Nearly straight down: at a glancing angle the sea is a
            // mirror of blue and the bed under it is not in the picture.
            ("from_the_surface", Vec3::new(eye.x + 2.0, SEA_LEVEL as f32 + 1.8, eye.z), 0.0, -72.0, false),
            // Just under the lid, looking down across the bed. The
            // swimmer's seat is the floor of the chunk's middle plus
            // three, and a reef mound is up to three high with a crown
            // on it: that seat photographed the inside of a coral.
            ("under_the_lid", Vec3::new(eye.x, SEA_LEVEL as f32 - 1.3, eye.z), 0.0, -35.0, true),
        ];
        for (name, eye, yaw, pitch, submerged) in seats {
            let mut camera = Camera::new(eye.as_dvec3(), size.0 as f32 / size.1 as f32);
            camera.yaw = yaw.to_radians();
            camera.pitch = pitch.to_radians();
            camera.fov_y_radians = settings.fov_degrees.to_radians();
            let png = draw_scene(
                device, queue, &textures, &settings, &camera, &sky, &meshes, size,
                include_str!("shader.wgsl"), None, None, submerged, 1,
            );
            let path = format!("{dir}/seabed_{scene}_{name}.png");
            png.save(&path).expect("write png");
            println!("  {name:>18} -> {path}");
        }
    }
}

/// **One stem of kelp, a fan and a staghorn in a built basin**, from
/// the middle of it, with and without the plants.
///
/// ```text
/// GPU_REPRO_DIR=C:/abs/shots cargo test -p primitive_client --lib \
///     what_one_stem_of_kelp_looks_like -- --ignored --nocapture
/// ```
///
/// The generated forest is forty stems on one ray, and a picture of it
/// cannot say whether a dark wall is one plant drawn wrong or a hundred
/// drawn right. Four stems round the eye at two and a half blocks, and a
/// basin with nothing in it for the control. The `magenta` seats clear to
/// magenta with the eye's water switched off, so a hole in a sprite is a
/// magenta hole rather than a plausible blue.
#[test]
#[ignore = "a tool: needs a GPU; photographs single sea plants in a built basin"]
fn what_one_stem_of_kelp_looks_like() {
    use crate::logic::chunk_manager::ChunkManager;
    use primitive_shared::lighting::LightMap;
    use primitive_shared::types::{
        Chunk, BLOCK_AIR, BLOCK_KELP, BLOCK_KELP_TOP, BLOCK_SAND, BLOCK_SEAGRASS, BLOCK_SEA_FAN,
        BLOCK_STAGHORN_CORAL, BLOCK_STONE, BLOCK_TALL_GRASS, BLOCK_WATER, CHUNK_SIZE_X, CHUNK_SIZE_Z,
        CHUNK_VOLUME,
    };
    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let Ok(dir) = std::env::var("GPU_REPRO_DIR") else {
        println!("set GPU_REPRO_DIR to keep the pictures");
        return;
    };
    let _ = std::fs::create_dir_all(&dir);
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let settings = crate::settings::ClientSettings { anisotropy: 16, fov_degrees: 80.0, ..Default::default() };
    let textures = TextureManager::load(device, queue, assets, settings.anisotropy).expect("textures load");
    let layers = textures.face_layers();
    for (name, id) in [("kelp", BLOCK_KELP), ("kelp_top", BLOCK_KELP_TOP), ("sea_fan", BLOCK_SEA_FAN), ("tall_grass", BLOCK_TALL_GRASS), ("water", BLOCK_WATER)] {
        println!("layer of {name}: {}", layers.layer_for_face(id, 0));
    }
    let sky = crate::engine::sky::Sky::new(0.5, 900.0);
    let size = (960u32, 540u32);
    const FLOOR: usize = 40;
    const SURFACE: usize = 50;
    for planted in [true, false] {
        let mut chunks = ChunkManager::new(8);
        for cz in 0..3 {
            for cx in 0..3 {
                let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
                for z in 0..CHUNK_SIZE_Z {
                    for x in 0..CHUNK_SIZE_X {
                        for y in 0..FLOOR {
                            blocks[Chunk::index(x, y, z)] = BLOCK_STONE;
                        }
                        blocks[Chunk::index(x, FLOOR, z)] = BLOCK_SAND;
                        for y in FLOOR + 1..=SURFACE {
                            blocks[Chunk::index(x, y, z)] = BLOCK_WATER;
                        }
                    }
                }
                if planted && cx == 1 && cz == 1 {
                    for (x, z) in [(11, 8), (8, 12), (4, 8), (8, 4)] {
                        for y in FLOOR + 1..FLOOR + 8 {
                            blocks[Chunk::index(x, y, z)] = BLOCK_KELP;
                        }
                        blocks[Chunk::index(x, FLOOR + 8, z)] = BLOCK_KELP_TOP;
                    }
                    blocks[Chunk::index(11, FLOOR + 1, 11)] = BLOCK_SEA_FAN;
                    blocks[Chunk::index(5, FLOOR + 1, 11)] = BLOCK_STAGHORN_CORAL;
                    blocks[Chunk::index(11, FLOOR + 1, 5)] = BLOCK_SEAGRASS;
                }
                chunks.insert(Chunk { pos: ChunkPos::new(cx, cz), blocks });
            }
        }
        let mut light = LightMap::new();
        for cz in 0..3 {
            for cx in 0..3 {
                light.load_chunk(&chunks, ChunkPos::new(cx, cz));
            }
        }
        let world = primitive_shared::worldgen::WorldGen::new(0);
        let mut meshes = Vec::new();
        for cz in 0..3 {
            for cx in 0..3 {
                let pos = ChunkPos::new(cx, cz);
                let mut cache = crate::engine::mesh::Neighbourhood::default();
                cache.fill(pos, &chunks, &light);
                let mut buffers = crate::engine::mesh::MeshBuffers::default();
                crate::engine::mesh::build_mesh(pos, &cache, &layers, &world, &mut buffers);
                if planted && cx == 1 && cz == 1 {
                    println!(
                        "middle chunk: solid {} leaf_end {} sprite_end {} total {}",
                        buffers.solid_index_count, buffers.leaf_end, buffers.sprite_end, buffers.indices.len()
                    );
                    for &i in buffers.indices[buffers.leaf_end as usize..buffers.sprite_end as usize].iter().take(8) {
                        let v = buffers.vertices[i as usize];
                        println!("  sprite vertex {:?} layer {} uv {:?} light {:#x}", v.position, v.tex_layer(), v.uv(), v.light());
                    }
                }
                meshes.push((pos, buffers));
            }
        }
        let tag = if planted { "planted" } else { "empty" };
        let eye = Vec3::new(24.5, FLOOR as f32 + 3.5, 24.5);
        // (name, eye, yaw, pitch, under water, what the frame clears to)
        type Seat = (String, Vec3, f32, f32, bool, Option<wgpu::Color>);
        let mut seats: Vec<Seat> = Vec::new();
        for yaw in [0.0f32, 90.0, 180.0, 270.0] {
            seats.push((format!("swim_{yaw:.0}"), eye, yaw, -10.0, true, None));
            seats.push((format!("magenta_{yaw:.0}"), eye, yaw, -10.0, false, Some(wgpu::Color { r: 1.0, g: 0.0, b: 1.0, a: 1.0 })));
        }
        seats.push(("from_the_surface".into(), Vec3::new(24.5, SURFACE as f32 + 2.8, 22.5), 90.0, -75.0, false, None));
        for (name, eye, yaw, pitch, submerged, backdrop) in seats {
            let mut camera = Camera::new(eye.as_dvec3(), size.0 as f32 / size.1 as f32);
            camera.yaw = yaw.to_radians();
            camera.pitch = pitch.to_radians();
            camera.fov_y_radians = settings.fov_degrees.to_radians();
            let png = draw_scene(
                device, queue, &textures, &settings, &camera, &sky, &meshes, size,
                include_str!("shader.wgsl"), None, backdrop, submerged, 1,
            );
            let path = format!("{dir}/kelp_alone_{tag}_{name}.png");
            png.save(&path).expect("write png");
            println!("  {path}");
        }
    }
}

/// **How much of the sea bed comes up through the water, in numbers.**
///
/// ```text
/// GPU_REPRO_DIR=C:/abs/shots SEA_TAG=before cargo test -p primitive_client --lib \
///     how_much_of_the_bed_shows_through_the_sea -- --ignored --nocapture
/// ```
///
/// Two complaints pull the water's alpha in opposite directions, and a
/// change for one has to be measured against the other on the same seats:
///
/// * **"White noise over the ocean"** (`WATER_DEPTH_FADE`): from a beach at
///   a grazing angle, the bed's brightness terraces came up through the
///   water as specks. Measured here as the lower two thirds of the frame's
///   99.9th percentile of luminance over its median -- the bright outliers
///   -- with the eye on a headland looking out in eight directions.
/// * **"A reef cannot be seen from the surface"**: straight down over three
///   to six blocks of warm sea the picture was the water's texture and
///   nothing else. Measured as how far, per pixel, the frame is from the
///   same frame with the water made opaque: zero is a sea that shows
///   nothing of its bed.
///
/// A kelp forest six to sixteen deep is the third seat, because the bed of
/// deep water is supposed to go on being hidden.
///
/// The opaque control is the same shader with its return line changed, so
/// the two frames differ in the water's alpha and in nothing else.
#[test]
#[ignore = "a tool: needs a GPU; measures what the sea lets through"]
fn how_much_of_the_bed_shows_through_the_sea() {
    use primitive_shared::types::{
        block_kind, BlockId, BLOCK_BRAIN_CORAL, BLOCK_FIRE_CORAL, BLOCK_KELP, BLOCK_KELP_TOP, BLOCK_SEA_FAN,
        BLOCK_STAGHORN_CORAL, CHUNK_SIZE_X, CHUNK_SIZE_Z,
    };
    use primitive_shared::worldgen::{Preset, WorldGen, Zone, SEA_LEVEL};
    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let Ok(dir) = std::env::var("GPU_REPRO_DIR") else {
        println!("set GPU_REPRO_DIR to keep the pictures");
        return;
    };
    let tag = std::env::var("SEA_TAG").unwrap_or_else(|_| "now".to_string());
    let _ = std::fs::create_dir_all(&dir);
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    // The reporting player's fov and filtering.
    let settings = crate::settings::ClientSettings { anisotropy: 16, fov_degrees: 95.0, ..Default::default() };
    let textures = TextureManager::load(device, queue, assets, settings.anisotropy).expect("textures load");
    let sky = crate::engine::sky::Sky::new(0.5, 900.0);
    let size = (1280u32, 720u32);
    let shader = include_str!("shader.wgsl");
    let anchor = "return vec4<f32>(color, alpha);";
    assert_eq!(shader.matches(anchor).count(), 1, "shade_lit's return line moved");
    let opaque = shader.replacen(anchor, "return vec4<f32>(color, select(alpha, 1.0, in.translucent != 0u));", 1);

    let luma = |p: &image::Rgba<u8>| 0.2126 * p[0] as f32 + 0.7152 * p[1] as f32 + 0.0722 * p[2] as f32;
    // **Specks, counted the way they were described**: "light dots and
    // short horizontal dashes", a pixel or two tall. A pixel brighter than
    // both the one above it and the one below by more than sixteen levels
    // is one; a terrace edge several pixels tall is not.
    let specks = |picture: &image::RgbaImage| -> usize {
        let (w, h) = picture.dimensions();
        (h / 3..h - 1)
            .map(|y| {
                (0..w)
                    .filter(|&x| {
                        let here = luma(picture.get_pixel(x, y));
                        here - luma(picture.get_pixel(x, y - 1)).max(luma(picture.get_pixel(x, y + 1))) > 16.0
                    })
                    .count()
            })
            .sum()
    };
    // (bright outliers over the median, mean distance from opaque water)
    let measure = |normal: &image::RgbaImage, closed: &image::RgbaImage| -> (f32, f32) {
        let (w, h) = normal.dimensions();
        let mut lum = Vec::with_capacity((w * h) as usize);
        let mut distance = 0.0f64;
        for y in h / 3..h {
            for x in 0..w {
                let (a, b) = (normal.get_pixel(x, y), closed.get_pixel(x, y));
                lum.push(luma(a));
                distance += (0..3).map(|c| (a[c] as f64 - b[c] as f64).abs()).sum::<f64>();
            }
        }
        lum.sort_by(f32::total_cmp);
        let median = lum[lum.len() / 2];
        let outliers = lum[lum.len() * 999 / 1000];
        (outliers - median, (distance / lum.len() as f64) as f32)
    };
    let shoot = |meshes: &[(ChunkPos, crate::engine::mesh::MeshBuffers)], name: &str, eye: Vec3, yaw: f32, pitch: f32| {
        let mut camera = Camera::new(eye.as_dvec3(), size.0 as f32 / size.1 as f32);
        camera.yaw = yaw.to_radians();
        camera.pitch = pitch.to_radians();
        camera.fov_y_radians = settings.fov_degrees.to_radians();
        let normal = draw_scene(device, queue, &textures, &settings, &camera, &sky, meshes, size, shader, None, None, false, 1);
        let closed = draw_scene(device, queue, &textures, &settings, &camera, &sky, meshes, size, &opaque, None, None, false, 1);
        let (outliers, distance) = measure(&normal, &closed);
        normal.save(format!("{dir}/sea_{tag}_{name}.png")).expect("write png");
        println!(
            "  {name:>22}: outliers {outliers:6.1} over the median, {distance:6.1} per pixel from opaque water, \
             {} specks ({} with the water closed)",
            specks(&normal),
            specks(&closed)
        );
    };

    // ---- a beach: grazing views out over a shelving bed ----
    //
    // Found rather than typed in. The headland the white noise was first
    // measured on, (140, 80) of world 12345, is a stone plain since the
    // climate became a latitude, and a seat with no sea in front of it
    // measures nothing. A beach column with the sea four deep twenty
    // blocks out and wet one block eight out is a shelf, which is what
    // made the terraces. Asked of the heights rather than the biome: the
    // first version wanted `Biome::Beach` and found none with a shelf
    // in front of it on either world.
    // The second wanted four deep twenty-four out and found none either,
    // so this keeps the steepest shelf it saw and says how deep it is.
    // A column or a step, in blocks; and a shelf: how deep it is thirty-two
    // out, where the eye stands, and which way the sea lies.
    type Column = (i32, i32);
    type Shelf = (i32, Column, Column);
    let beach = |world: &WorldGen| -> Option<(Column, Column)> {
        let mut best: Option<Shelf> = None;
        for gz in (-2400..2400).step_by(16) {
            for gx in (-2400..2400).step_by(16) {
                if !(SEA_LEVEL..=SEA_LEVEL + 3).contains(&world.height_at(gx, gz)) {
                    continue;
                }
                for (dx, dz) in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
                    let near = SEA_LEVEL - world.height_at(gx + dx * 8, gz + dz * 8);
                    let far = SEA_LEVEL - world.height_at(gx + dx * 32, gz + dz * 32);
                    if near >= 1 && best.is_none_or(|(held, _, _)| far > held) {
                        best = Some((far, (gx, gz), (dx, dz)));
                    }
                }
            }
        }
        let (far, at, facing) = best?;
        println!("  the steepest shelf found is {far} deep thirty-two blocks out");
        Some((at, facing))
    };
    for (name, world) in [
        ("beach_temperate", WorldGen::new(12345)),
        ("beach_tropics", WorldGen::with_zone(1337, Preset::Normal, Zone::Tropics)),
    ] {
        let Some(((bx, bz), (dx, dz))) = beach(&world) else {
            println!("{name}: no beach with a shelf in front of it");
            continue;
        };
        let meshes = terrain_patch(&world, ChunkPos::from_global(bx, bz).0, 5, textures.face_layers());
        let eye = Vec3::new(bx as f32 + 0.5, world.height_at(bx, bz).max(SEA_LEVEL) as f32 + 1.62, bz as f32 + 0.5);
        let yaw = (dz as f32).atan2(dx as f32).to_degrees();
        println!("{name}: eye {eye:?}, facing ({dx}, {dz})");
        shoot(&meshes, &format!("{name}_6"), eye, yaw, -6.0);
        shoot(&meshes, &format!("{name}_15"), eye, yaw, -15.0);
        shoot(&meshes, &format!("{name}_35"), eye, yaw, -35.0);
    }

    // ---- straight down over a reef, and over a deep kelp forest ----
    let busiest = |world: &WorldGen, wanted: fn(BlockId) -> bool, depths: std::ops::RangeInclusive<i32>| -> ChunkPos {
        let mut best = (ChunkPos::new(0, 0), 0);
        for cz in (-60..=60).step_by(3) {
            for cx in (-60..=60).step_by(3) {
                let height = world.height_at(cx * 16 + 8, cz * 16 + 8);
                if !depths.contains(&(SEA_LEVEL - height)) {
                    continue;
                }
                let chunk = world.generate_chunk(ChunkPos::new(cx, cz));
                let mut found = 0;
                for z in 0..CHUNK_SIZE_Z {
                    for x in 0..CHUNK_SIZE_X {
                        for y in (SEA_LEVEL as usize - 24)..SEA_LEVEL as usize {
                            found += wanted(chunk.get(x, y, z)) as usize;
                        }
                    }
                }
                if found > best.1 {
                    best = (ChunkPos::new(cx, cz), found);
                }
            }
        }
        best.0
    };
    let is_reef: fn(BlockId) -> bool =
        |b| matches!(block_kind(b), BLOCK_BRAIN_CORAL | BLOCK_FIRE_CORAL | BLOCK_SEA_FAN | BLOCK_STAGHORN_CORAL);
    let is_kelp: fn(BlockId) -> bool = |b| matches!(block_kind(b), BLOCK_KELP | BLOCK_KELP_TOP);
    for (scene, world, wanted, depths) in [
        ("reef", WorldGen::with_zone(1337, Preset::Normal, Zone::Tropics), is_reef, 3..=5),
        ("kelp", WorldGen::with_zone(1337, Preset::Normal, Zone::Temperate), is_kelp, 6..=16),
    ] {
        let pos = busiest(&world, wanted, depths);
        let meshes = terrain_patch(&world, pos, 3, textures.face_layers());
        // The sea-floor tool's `from_the_surface` seat, and a steep one
        // beside it.
        let (cx, cz) = (pos.x as f32 * 16.0 + 8.0, pos.z as f32 * 16.0 + 8.0);
        let over = Vec3::new(cx - 4.0, SEA_LEVEL as f32 + 1.8, cz + 0.5);
        println!("{scene}: chunk {pos:?}, bed {} below the surface", SEA_LEVEL - world.height_at(cx as i32, cz as i32));
        shoot(&meshes, &format!("{scene}_down_72"), over, 0.0, -72.0);
        shoot(&meshes, &format!("{scene}_down_45"), over, 0.0, -45.0);
        shoot(&meshes, &format!("{scene}_across_15"), over, 0.0, -15.0);
    }
}
/// **How dark the night actually is, in numbers.**
///
/// ```text
/// NIGHT_REPRO_DIR=shots NIGHT_TAG=before cargo test -p primitive_client --lib \
///     how_dark_the_night_is -- --ignored --nocapture
/// ```
///
/// "Darker" is a change to a constant (`sky::NIGHT_INTENSITY`) and
/// therefore a thing that can be argued about forever unless it is
/// measured. This prints five numbers off one midnight frame, and
/// they are five because they are the things that have to move in
/// different directions:
///
/// * **the ground** -- what should go down, and the whole point;
/// * **the sky** -- which must not, or the silhouette of a hill
///   against it goes with it. The night sky is its own constant
///   (`NIGHT_SKY`) and does not read the light level, which is what
///   makes darkening the ground *increase* the contrast a player
///   navigates by;
/// * **the silhouette contrast** -- the sky minus the wall standing
///   against it, measured where they meet, because that is what the
///   requirement is actually about;
/// * **the torch** -- which must not move at all. Block light is
///   `max`ed against the sky term rather than added to it (see
///   `shade`), so a lower night floor cannot reach it, and this is
///   the column that proves that rather than asserting it.
#[test]
#[ignore = "a tool: needs a GPU; measures a midnight frame"]
fn how_dark_the_night_is() {
    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("NIGHT_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let tag = std::env::var("NIGHT_TAG").unwrap_or_else(|_| "before".to_string());
    let size = (1280u32, 720u32);

    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    // The reporting player's settings, including the ambient floor
    // they run: 0.02 is what `ClientSettings::default` gives and
    // what their file says, and at midnight it is nearly half of
    // what lights a meadow -- measuring against a different one
    // would answer somebody else's question.
    let settings = crate::settings::ClientSettings {
        anisotropy: 16,
        fov_degrees: 95.0,
        // `NIGHT_AMBIENT=0` takes the ambient floor out, which is
        // how the two halves of a midnight ground are told apart:
        // what is left is the moon, and the difference is the
        // floor. Guessing which of the two dominates is how a
        // constant gets changed for nothing.
        ambient_light: std::env::var("NIGHT_AMBIENT")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(crate::settings::ClientSettings::default().ambient_light),
        ..Default::default()
    };
    let textures = TextureManager::load(device, queue, assets, settings.anisotropy)
        .expect("textures load");

    use crate::logic::chunk_manager::ChunkManager;
    use primitive_shared::lighting::LightMap;
    use primitive_shared::types::{
        Chunk, BLOCK_AIR, BLOCK_GRASS, BLOCK_STONE, BLOCK_TORCH_LIT, CHUNK_SIZE_X,
        CHUNK_SIZE_Z, CHUNK_VOLUME,
    };
    // A meadow, a wall standing across it and a lit torch on the
    // ground. Three things, because the numbers below need three
    // different parts of one frame: open ground, a hard silhouette
    // against the sky, and a lamp.
    let span = 5i32;
    let mut chunks = ChunkManager::new(64);
    let mut torch_chunk = None;
    for cz in 0..span {
        for cx in 0..span {
            let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
            for z in 0..CHUNK_SIZE_Z {
                for x in 0..CHUNK_SIZE_X {
                    blocks[Chunk::index(x, 0, z)] = BLOCK_STONE;
                    blocks[Chunk::index(x, 1, z)] = BLOCK_GRASS;
                }
            }
            // The wall: four blocks of stone along the near edge of
            // the chunk in front of the seat, so its top edge
            // stands against open sky.
            if cx == 2 && cz == 1 {
                for x in 0..CHUNK_SIZE_X {
                    for y in 2..6 {
                        blocks[Chunk::index(x, y, CHUNK_SIZE_Z - 1)] = BLOCK_STONE;
                    }
                }
            }
            // The torch, four blocks to one side of the eye and on
            // the ground, where a player would have put it.
            //
            // **The other copy of the world has no torch in it**,
            // and the two are photographed separately rather than
            // measured out of one frame. A torch pours light over
            // the ground for a dozen blocks and `shade` takes the
            // *brighter* of the block light and the sky term -- so
            // a frame with a torch in it has no unlit ground left
            // near the eye, and the first version of this tool duly
            // reported a night that did not change when the night
            // constant did, because what it was measuring was the
            // torch.
            if cx == 2 && cz == 2 {
                let mut with_torch = blocks.clone();
                with_torch[Chunk::index(4, 2, 8)] = BLOCK_TORCH_LIT;
                torch_chunk = Some(Chunk { pos: ChunkPos::new(cx, cz), blocks: with_torch });
            }
            chunks.insert(Chunk { pos: ChunkPos::new(cx, cz), blocks });
        }
    }
    let mut light = LightMap::new();
    for cz in 0..span {
        for cx in 0..span {
            light.load_chunk(&chunks, ChunkPos::new(cx, cz));
        }
    }
    let world = primitive_shared::worldgen::WorldGen::new(0);
    let mut meshes = Vec::new();
    for cz in 0..span {
        for cx in 0..span {
            let pos = ChunkPos::new(cx, cz);
            let mut cache = crate::engine::mesh::Neighbourhood::default();
            cache.fill(pos, &chunks, &light);
            let mut buffers = crate::engine::mesh::MeshBuffers::default();
            crate::engine::mesh::build_mesh(
                pos,
                &cache,
                &textures.face_layers(),
                &world,
                &mut buffers,
            );
            meshes.push((pos, buffers));
        }
    }

    // ...and the same five chunks again with the torch in them.
    let mut lit_chunks = ChunkManager::new(64);
    for cz in 0..span {
        for cx in 0..span {
            let pos = ChunkPos::new(cx, cz);
            let chunk: primitive_shared::packed::PackedChunk = if pos == ChunkPos::new(2, 2) {
                torch_chunk.take().expect("the torch chunk was built").into()
            } else {
                chunks.get(pos).expect("the dark world has it").clone()
            };
            lit_chunks.insert(chunk);
        }
    }
    let mut lit_light = LightMap::new();
    for cz in 0..span {
        for cx in 0..span {
            lit_light.load_chunk(&lit_chunks, ChunkPos::new(cx, cz));
        }
    }
    let mut lit_meshes = Vec::new();
    for cz in 0..span {
        for cx in 0..span {
            let pos = ChunkPos::new(cx, cz);
            let mut cache = crate::engine::mesh::Neighbourhood::default();
            cache.fill(pos, &lit_chunks, &lit_light);
            let mut buffers = crate::engine::mesh::MeshBuffers::default();
            crate::engine::mesh::build_mesh(
                pos,
                &cache,
                &textures.face_layers(),
                &world,
                &mut buffers,
            );
            lit_meshes.push((pos, buffers));
        }
    }

    // Midnight: the sun at its lowest, where the night floor is the
    // whole of the daylight term and nothing else is left of it.
    let sky = crate::engine::sky::Sky::new(0.0, 900.0);
    let eye = Vec3::new(
        (2 * CHUNK_SIZE_X as i32) as f32 + 8.5,
        2.0 + 1.62,
        (2 * CHUNK_SIZE_Z as i32) as f32 + 8.5,
    );
    let mut camera = Camera::new(eye.as_dvec3(), size.0 as f32 / size.1 as f32);
    // Looking along -Z at the wall, and a little down, so the frame
    // holds sky, wall and ground at once.
    camera.yaw = -std::f32::consts::FRAC_PI_2;
    camera.pitch = (-8.0f32).to_radians();
    camera.fov_y_radians = settings.fov_degrees.to_radians();
    let png = draw_scene(
        device,
        queue,
        &textures,
        &settings,
        &camera,
        &sky,
        &meshes,
        size,
        include_str!("shader.wgsl"),
        None,
        None,
        false,
        settings.msaa,
    );
    let path = format!("{out}/night_{tag}.png");
    png.save(&path).expect("write png");
    let torch_png = draw_scene(
        device,
        queue,
        &textures,
        &settings,
        &camera,
        &sky,
        &lit_meshes,
        size,
        include_str!("shader.wgsl"),
        None,
        None,
        false,
        settings.msaa,
    );
    let torch_path = format!("{out}/night_{tag}_torch.png");
    torch_png.save(&torch_path).expect("write png");

    let luma = |x: u32, y: u32| {
        let p = png.get_pixel(x, y).0;
        0.2126 * p[0] as f32 + 0.7152 * p[1] as f32 + 0.0722 * p[2] as f32
    };
    let mean = |x0: u32, y0: u32, x1: u32, y1: u32| {
        let mut sum = 0.0;
        let mut n = 0.0;
        for y in y0..y1 {
            for x in x0..x1 {
                sum += luma(x, y);
                n += 1.0;
            }
        }
        sum / n
    };
    // Where the wall's top edge crosses the middle of the frame,
    // found rather than written down: it moves with the seat, and a
    // band measured at a fixed row would quietly start measuring
    // something else the first time the scene changed.
    //
    // Found by *darkness* rather than by a step. The first attempt
    // took the first row darker than the one above it and landed on
    // row two, which is a cloud: a night sky is not a flat field
    // and the wall is not the only edge in it. Nothing else in this
    // frame is as dark as an unlit stone wall at midnight.
    let column = size.0 / 2;
    let top = (1..size.1)
        .find(|&y| luma(column, y) < 30.0)
        .unwrap_or(size.1 / 3);
    let whole = mean(0, 0, size.0, size.1);
    let sky_band = mean(0, top.saturating_sub(24).max(1), size.0, top.saturating_sub(4).max(2));
    let wall = mean(size.0 / 4, top + 4, 3 * size.0 / 4, top + 40);
    let ground = mean(size.0 / 4, size.1 - 160, 3 * size.0 / 4, size.1 - 8);
    // The torch's pool is the brightest patch in the frame, so it
    // is found by looking for it rather than by a box that a change
    // of seat would invalidate.
    let torch_luma = |x: u32, y: u32| {
        let p = torch_png.get_pixel(x, y).0;
        0.2126 * p[0] as f32 + 0.7152 * p[1] as f32 + 0.0722 * p[2] as f32
    };
    let mut torch_pool = 0.0f32;
    let mut torch_at = (0u32, 0u32);
    // The bottom half only: the torch is on the ground, and the
    // brightest patch in the *whole* frame at midnight is a cloud.
    for y in (size.1 / 2..size.1 - 12).step_by(4) {
        for x in (12..size.0 - 12).step_by(4) {
            let mut sum = 0.0;
            for wy in y - 8..y + 8 {
                for wx in x - 8..x + 8 {
                    sum += torch_luma(wx, wy);
                }
            }
            let here = sum / (16.0 * 16.0);
            if here > torch_pool {
                torch_pool = here;
                torch_at = (x, y);
            }
        }
    }
    println!(
        "night {tag}: whole {whole:.2} | sky {sky_band:.2} | wall {wall:.2} | \
         ground {ground:.2} | torch {torch_pool:.2} at {torch_at:?} -> {torch_path}"
    );
    println!(
        "  silhouette contrast (sky - wall) {:.2}; wall top at row {top} -> {path}",
        sky_band - wall,
    );
}

/// **The same seat, the same heading, thirty heights: does the
/// terrain open up at some of them?**
///
/// ```text
/// JUMP_REPRO_DIR=shots cargo test -p primitive_client --lib \
///     what_a_jump_does_to_the_seams -- --ignored --nocapture
/// ```
///
/// `where_the_terrain_lets_the_background_through` sweeps the yaw
/// and the pitch and finds a clean world -- from one eye height, the
/// standing one. A crack between two quads is a rounding accident,
/// and the rounding depends on where the camera is as much as on
/// which way it points: a jump lifts the eye by 1.45 blocks in
/// steps of a few hundredths, and every one of those is a fresh
/// throw of the same dice. "Sometimes, when I jump" is exactly what
/// a fault that needs a particular height sounds like from the
/// player's chair.
///
/// Magenta behind the world and the sky pass left out, as in that
/// tool: nothing in this game is magenta, so a magenta pixel with
/// terrain above it is a hole and nothing else.
#[test]
#[ignore = "a tool: needs a GPU; counts holes at every height one jump passes through"]
fn what_a_jump_does_to_the_seams() {
    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("JUMP_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let size = (1280u32, 720u32);

    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let settings = crate::settings::ClientSettings {
        anisotropy: 16,
        fov_degrees: 95.0,
        ..Default::default()
    };
    let textures = TextureManager::load(device, queue, assets, settings.anisotropy)
        .expect("textures load");

    let world = primitive_shared::worldgen::WorldGen::with_preset(
        1337,
        primitive_shared::worldgen::Preset::Normal,
    );
    // Real ground, and rough on purpose: a T-junction is where
    // quads of *different lengths* meet, which a laid meadow never
    // has and a hillside has by the hundred.
    let seat = (4..primitive_shared::types::CHUNK_SIZE_X as i32 - 4)
        .flat_map(|x| {
            (4..primitive_shared::types::CHUNK_SIZE_Z as i32 - 4).map(move |z| (x, z))
        })
        .filter(|(x, z)| world.height_at(*x, *z) > primitive_shared::worldgen::SEA_LEVEL + 1)
        .map(|(x, z)| {
            let here = world.height_at(x, z);
            let roughness: i32 = (-8..=8)
                .flat_map(|dx| (-8..=8).map(move |dz| (dx, dz)))
                .map(|(dx, dz)| (world.height_at(x + dx, z + dz) - here).abs())
                .sum();
            (roughness, x, z, here)
        })
        .max_by_key(|(roughness, x, z, y)| (*roughness, *x, *z, *y))
        .expect("the chunk has dry columns");
    println!("seat {},{} at y {} (roughness {})", seat.1, seat.2, seat.3, seat.0);
    let ground = Vec3::new(seat.1 as f32 + 0.5, seat.3 as f32 + 1.0, seat.2 as f32 + 0.5);
    let meshes = terrain_patch(&world, ChunkPos::new(0, 0), 3, textures.face_layers());
    let sky = crate::engine::sky::Sky::new(0.32, 900.0);

    const EYE: f32 = 1.62;
    // Thirty steps over the arc, which is about how many frames a
    // jump lasts at sixty a second. Fractions of a block, because a
    // rounding accident is a fraction of a block wide.
    let mut worst = (0usize, 0.0f32, 0.0f32);
    let mut ridges = (0usize, 0.0f32, 0.0f32);
    let mut extrapolated = (0u8, 0.0f32, 0.0f32);
    let mut total = 0usize;
    let centroid_source = include_str!("shader.wgsl")
        .replace(
            "@location(2) view_distance: f32,",
            "@location(2) @interpolate(perspective, centroid) view_distance: f32,",
        )
        .replace(
            "@location(3) light_terms: vec3<f32>,",
            "@location(3) @interpolate(perspective, centroid) light_terms: vec3<f32>,",
        )
        .replace(
            "@location(7) shade_cell: vec3<f32>,",
            "@location(7) @interpolate(perspective, centroid) shade_cell: vec3<f32>,",
        );
    assert_ne!(
        centroid_source,
        include_str!("shader.wgsl"),
        "the centroid patch matched nothing in shader.wgsl",
    );
    for step in 0..30 {
        let lift = step as f32 * (1.45 / 29.0);
        let mut line = format!("  eye +{lift:.3}:");
        for yaw_step in 0..4 {
            let yaw = yaw_step as f32 * 47.13;
            let mut camera = Camera::new(
                (Vec3::new(ground.x, ground.y + EYE + lift, ground.z)).as_dvec3(),
                size.0 as f32 / size.1 as f32,
            );
            camera.yaw = yaw.to_radians();
            camera.pitch = (-9.0f32).to_radians();
            camera.fov_y_radians = settings.fov_degrees.to_radians();
            let png = draw_scene(
                device,
                queue,
                &textures,
                &settings,
                &camera,
                &sky,
                &meshes,
                size,
                include_str!("shader.wgsl"),
                None,
                Some(wgpu::Color { r: 1.0, g: 0.0, b: 1.0, a: 1.0 }),
                false,
                1,
            );
            let holes = holes_below_the_skyline(&png);
            total += holes;
            // ...and the same view drawn the way the game draws
            // it, four samples a pixel and all, counted for
            // hairlines. A crack shows the backdrop and the magenta
            // catches it; a *line* the player can see need not be a
            // hole at all, and this is the column that would notice
            // one.
            let lit = draw_scene(
                device,
                queue,
                &textures,
                &settings,
                &camera,
                &sky,
                &meshes,
                size,
                include_str!("shader.wgsl"),
                None,
                None,
                false,
                settings.msaa,
            );
            // The same frame with every interpolant taken at a
            // covered sample. Anything that differs is a fragment
            // shaded from a point outside its own face -- see the
            // `centroid` note on `VertexOutput::uv`, which is the
            // one interpolant that already has it.
            let centroid = draw_scene(
                device,
                queue,
                &textures,
                &settings,
                &camera,
                &sky,
                &meshes,
                size,
                &centroid_source,
                None,
                None,
                false,
                settings.msaa,
            );
            let spread = worst_difference(&lit, &centroid);
            if spread > extrapolated.0 {
                extrapolated = (spread, lift, yaw);
                amplify(&lit, &centroid, 12)
                    .save(format!("{out}/jump_centroid_diff.png"))
                    .expect("write png");
                lit.save(format!("{out}/jump_centroid_plain.png")).expect("write png");
            }
            let lines = thin_lines(&lit);
            line.push_str(&format!(" {holes:>4}/{lines:<5}"));
            if holes > worst.0 {
                worst = (holes, lift, yaw);
                png.save(format!("{out}/jump_holes_worst.png")).expect("write png");
            }
            if lines > ridges.0 {
                ridges = (lines, lift, yaw);
                lit.save(format!("{out}/jump_lines_worst.png")).expect("write png");
            }
        }
        println!("{line}");
    }
    println!(
        "{total} uncovered pixel(s); worst {} at lift {:.3} yaw {:.1} -> {out}/jump_holes_worst.png",
        worst.0, worst.1, worst.2,
    );
    println!(
        "worst hairline count {} at lift {:.3} yaw {:.1} -> {out}/jump_lines_worst.png",
        ridges.0, ridges.1, ridges.2,
    );
    println!(
        "worst centroid difference {} level(s) at lift {:.3} yaw {:.1} -> {out}/jump_centroid_diff.png",
        extrapolated.0, extrapolated.1, extrapolated.2,
    );
}

/// The largest single-channel difference between two frames.
fn worst_difference(a: &image::RgbaImage, b: &image::RgbaImage) -> u8 {
    let mut worst = 0u8;
    for (p, q) in a.pixels().zip(b.pixels()) {
        for i in 0..3 {
            worst = worst.max(p.0[i].abs_diff(q.0[i]));
        }
    }
    worst
}

/// Two frames differenced and multiplied up, so a change of a level
/// or two is something a person can see.
fn amplify(a: &image::RgbaImage, b: &image::RgbaImage, gain: i32) -> image::RgbaImage {
    let mut out = image::RgbaImage::new(a.width(), a.height());
    for (x, y, p) in out.enumerate_pixels_mut() {
        let (u, v) = (a.get_pixel(x, y).0, b.get_pixel(x, y).0);
        let d = |i: usize| (u[i].abs_diff(v[i]) as i32 * gain).min(255) as u8;
        *p = image::Rgba([d(0), d(1), d(2), 255]);
    }
    out
}

/// Pixels that sit on a one-pixel ridge.
///
/// A texture edge is a **step**: the pixel above a boundary and the
/// pixel below it differ, and the boundary itself is one of the
/// two. A hairline is a **spike**: one row unlike both of its
/// neighbours while those two agree with each other. Counting only
/// spikes is what lets this be pointed at a world made of 32-pixel
/// pictures without simply counting the pictures.
///
/// Both axes, because a seam between two blocks runs whichever way
/// the blocks do.
fn thin_lines(image: &image::RgbaImage) -> usize {
    let (w, h) = image.dimensions();
    let luma = |x: u32, y: u32| {
        let p = image.get_pixel(x, y).0;
        0.2126 * p[0] as f32 + 0.7152 * p[1] as f32 + 0.0722 * p[2] as f32
    };
    // Twenty levels of spike between two rows that agree to within
    // eight. Below that the terrain's own mottling (five per cent
    // of the albedo, see `BLOCK_VARIATION`) starts being counted.
    const SPIKE: f32 = 20.0;
    const AGREE: f32 = 8.0;
    let mut found = 0;
    for y in 1..h - 1 {
        for x in 1..w - 1 {
            let here = luma(x, y);
            let (up, down) = (luma(x, y - 1), luma(x, y + 1));
            let (left, right) = (luma(x - 1, y), luma(x + 1, y));
            let row = (up - down).abs() < AGREE && (here - 0.5 * (up + down)).abs() > SPIKE;
            let col =
                (left - right).abs() < AGREE && (here - 0.5 * (left + right)).abs() > SPIKE;
            if row || col {
                found += 1;
            }
        }
    }
    found
}

/// **A floor, photographed from every height one jump passes
/// through.**
///
/// ```text
/// JUMP_REPRO_DIR=shots cargo test -p primitive_client --lib \
///     what_a_jump_does_to_the_floor -- --ignored --nocapture
/// ```
///
/// The report is "lines on the blocks, sometimes, when I jump".
/// Nothing about a jump moves the world, the sun or the mesh: it
/// moves the eye up by `JUMP_VELOCITY^2 / 2 GRAVITY` -- 1.45 blocks,
/// which nearly doubles the height of the eye over the floor -- and
/// puts it back. So whatever this is, it is a function of
/// `camera.position.y` and of nothing else, and a still frame taken
/// from the standing height cannot contain it.
///
/// One seat, one heading, seven heights up the arc. The frames are
/// written out to be flicked between, and each is also differenced
/// against the standing one and the difference multiplied up: a
/// change of two levels out of 255 is invisible in a photograph and
/// unmistakable in a difference amplified sixteen times.
///
/// `JUMP_SHADER=min` runs the same sweep through a shader with the
/// `crisp_uv` bail-out taken per axis instead of over the pair, so
/// the before and the after come out of one run and are lit,
/// meshed and seated identically.
#[test]
#[ignore = "a tool: needs a GPU; photographs a floor from the heights one jump passes through"]
fn what_a_jump_does_to_the_floor() {
    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("JUMP_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let tag = std::env::var("JUMP_TAG").unwrap_or_else(|_| "before".to_string());
    // The reporting player's window. `JUMP_SIZE=5120x2880` renders
    // the same seat at four times the side, which box-filtered back
    // down is a supersampled reference: what the frame *should*
    // look like if nothing under-filtered. See the crawl
    // measurement below.
    let size = std::env::var("JUMP_SIZE")
        .ok()
        .and_then(|raw| {
            let (w, h) = raw.split_once(['x', 'X'])?;
            Some((w.trim().parse().ok()?, h.trim().parse().ok()?))
        })
        .unwrap_or((1280u32, 720u32));

    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    // The reporting player's own settings: 95 degrees of lens and
    // sixteen taps of anisotropy. A repro at the defaults is a
    // repro of a machine nobody is playing on.
    let settings = crate::settings::ClientSettings {
        anisotropy: 16,
        fov_degrees: 95.0,
        ..Default::default()
    };
    // Four, which is what `default_msaa` gives a desktop and what
    // the F3 line on the reporting machine says. A one-sample
    // picture is a different renderer: see the `samples` argument
    // of `draw_scene`.
    let samples = std::env::var("JUMP_MSAA")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(settings.msaa);
    println!("msaa {samples}x, aniso {}x, fov {}", settings.anisotropy, settings.fov_degrees);
    let textures = TextureManager::load(device, queue, assets, settings.anisotropy)
        .expect("textures load");

    // **A flat meadow, built rather than found.** Two seats in a
    // generated world were tried first and both answered a
    // different question: the flattest column of seed 1337 is a
    // beach (a picture of the water shader) and the flattest dry
    // one has a tree standing on it (a picture of leaves). What
    // the report is about is an open floor running away from the
    // eye, and the cheapest way to have one is to lay it.
    use crate::logic::chunk_manager::ChunkManager;
    use primitive_shared::lighting::LightMap;
    use primitive_shared::types::{
        Chunk, BLOCK_AIR, BLOCK_GRASS, BLOCK_STONE, CHUNK_SIZE_X, CHUNK_SIZE_Z, CHUNK_VOLUME,
    };
    let span = 9i32;
    let floor_block = match std::env::var("JUMP_FLOOR").as_deref() {
        Ok("stone") => BLOCK_STONE,
        Ok("sand") => primitive_shared::types::BLOCK_SAND,
        _ => BLOCK_GRASS,
    };
    let mut chunks = ChunkManager::new(64);
    for cz in 0..span {
        for cx in 0..span {
            let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
            for z in 0..CHUNK_SIZE_Z {
                for x in 0..CHUNK_SIZE_X {
                    blocks[Chunk::index(x, 0, z)] = BLOCK_STONE;
                    // `JUMP_FLOOR=stone` lays the floor in stone
                    // instead. Grass is eight levels of one green
                    // and hides a two-per-cent difference; the
                    // cobble is four greys with hard edges, which
                    // is the surface a seam shows on -- and the
                    // surface a player is standing on in a mine.
                    blocks[Chunk::index(x, 1, z)] = floor_block;
                }
            }
            chunks.insert(Chunk { pos: ChunkPos::new(cx, cz), blocks });
        }
    }
    let mut light = LightMap::new();
    for cz in 0..span {
        for cx in 0..span {
            light.load_chunk(&chunks, ChunkPos::new(cx, cz));
        }
    }
    let world = primitive_shared::worldgen::WorldGen::new(0);
    let mut meshes = Vec::new();
    for cz in 0..span {
        for cx in 0..span {
            let pos = ChunkPos::new(cx, cz);
            let mut cache = crate::engine::mesh::Neighbourhood::default();
            cache.fill(pos, &chunks, &light);
            let mut buffers = crate::engine::mesh::MeshBuffers::default();
            crate::engine::mesh::build_mesh(
                pos,
                &cache,
                &textures.face_layers(),
                &world,
                &mut buffers,
            );
            meshes.push((pos, buffers));
        }
    }
    // Standing in the middle of it, so the floor runs away in every
    // direction and nothing the scene ends at is in the frame.
    let middle = (span * CHUNK_SIZE_X as i32) as f32 * 0.5;
    let ground = Vec3::new(middle + 0.5, 2.0, middle + 0.5);

    // Noon: the floor is lit flat and evenly, so anything that
    // draws a line across it is the renderer and not the sun.
    let sky = crate::engine::sky::Sky::new(0.5, 900.0);

    // The bail-out in `sample_block`, quoted so a patched copy of
    // the shader can be built out of the real one rather than out
    // of a stale duplicate of it.
    const BAIL: &str = "    if (max(ramp.x, ramp.y) >= 1.0) {
        return plain;
    }";
    let source = match std::env::var("JUMP_SHADER").as_deref() {
        // The bail-out taken per axis. When both axes are minified
        // `crisp_uv` provably returns its argument, so this is the
        // same picture with the discontinuity taken out.
        Ok("min") => include_str!("shader.wgsl")
            .replace("if (max(ramp.x, ramp.y) >= 1.0) {", "if (min(ramp.x, ramp.y) >= 1.0) {"),
        // Which fragments take which path, painted. Red is the
        // minified side that returns `plain` and does no snapping;
        // everything else went through `crisp_uv`. The boundary
        // between the two is the thing being looked for.
        Ok("paint") => include_str!("shader.wgsl").replace(
            BAIL,
            "    if (max(ramp.x, ramp.y) >= 1.0) {
        return vec4<f32>(plain.rgb * vec3<f32>(1.6, 0.25, 0.25), plain.a);
    }",
        ),
        // How far the snapped fetch is from the unsnapped one,
        // amplified. This is the size of the step the player sees
        // where the two paths meet: on the far side it is nought
        // by construction, so anything bright up against the
        // boundary is a visible edge and not a gradient.
        Ok("step") => include_str!("shader.wgsl")
            .replace(BAIL, "    if (max(ramp.x, ramp.y) >= 1.0) {
        return vec4<f32>(0.0, 0.0, 0.0, plain.a);
    }")
            .replace(
                "    let snapped = crisp_uv(uv, resolution, ramp);
    return textureSampleGrad(block_textures, block_sampler, snapped, i32(layer), ddx, ddy);",
                "    let snapped = crisp_uv(uv, resolution, ramp);
    let crisped = textureSampleGrad(block_textures, block_sampler, snapped, i32(layer), ddx, ddy);
    return vec4<f32>(abs(crisped.rgb - plain.rgb) * 6.0, plain.a);",
            ),
        // No snapping at all: `sample_block` returns what
        // `textureSample` gave it, everywhere. The control for
        // "is the crisping what is drawing this".
        Ok("plain") => include_str!("shader.wgsl").replace(
            BAIL,
            "    if (true) {
        return plain;
    }",
        ),
        // The snap ramp taken from the *blurrier* axis, so it
        // reaches identity exactly where the bail-out fires.
        Ok("soft") => include_str!("shader.wgsl").replace(
            "    let snapped = crisp_uv(uv, resolution, ramp);",
            "    let snapped = crisp_uv(uv, resolution, vec2<f32>(max(ramp.x, ramp.y)));",
        ),
        // Every plain interpolant given `centroid`. With several
        // samples a pixel, a plain one is *extrapolated* on any
        // pixel whose centre falls outside the face -- which is
        // every pixel on an edge -- and `centroid` moves the
        // evaluation point to a covered sample instead. `uv`
        // already has it (see `VertexOutput`); this asks what the
        // other four are doing.
        Ok("centroid") => include_str!("shader.wgsl")
            .replace(
                "@location(2) view_distance: f32,",
                "@location(2) @interpolate(perspective, centroid) view_distance: f32,",
            )
            .replace(
                "@location(3) light_terms: vec3<f32>,",
                "@location(3) @interpolate(perspective, centroid) light_terms: vec3<f32>,",
            )
            .replace(
                "@location(7) shade_cell: vec3<f32>,",
                "@location(7) @interpolate(perspective, centroid) shade_cell: vec3<f32>,",
            ),
        _ => include_str!("shader.wgsl").to_string(),
    };
    assert!(
        source.contains("crisp_uv"),
        "the patched shader lost the function it was patched around",
    );
    // A `replace` that matches nothing returns the string it was
    // given, and a tool that quietly photographs the unpatched
    // shader while claiming otherwise is worse than no tool.
    if std::env::var("JUMP_SHADER").is_ok() {
        assert_ne!(
            source,
            include_str!("shader.wgsl"),
            "JUMP_SHADER named a patch that matched nothing in shader.wgsl",
        );
    }

    // Standing, and then up the arc. `EYE_HEIGHT` plus nothing is
    // the frame every other tool in this file takes; the rest are
    // heights the player is at for a few frames each on the way up
    // and again on the way down.
    const EYE: f32 = 1.62;
    let rise = [0.0f32, 0.2, 0.45, 0.75, 1.05, 1.30, 1.45];
    let mut frames = Vec::new();
    for lift in rise {
        let mut camera = Camera::new(
            (Vec3::new(ground.x, ground.y + EYE + lift, ground.z)).as_dvec3(),
            size.0 as f32 / size.1 as f32,
        );
        camera.yaw = 0.7;
        // Down at the floor, which is where a floor artefact is.
        camera.pitch = (-32.0f32).to_radians();
        camera.fov_y_radians = settings.fov_degrees.to_radians();
        let png = draw_scene(
            device,
            queue,
            &textures,
            &settings,
            &camera,
            &sky,
            &meshes,
            size,
            &source,
            None,
            None,
            false,
            samples,
        );
        let path = format!("{out}/jump_{tag}_{:03}.png", (lift * 100.0) as i32);
        png.save(&path).expect("write png");
        println!("  eye +{lift:.2} -> {path}");
        frames.push((lift, png));
    }

    // **The flicker: two heights a fiftieth of a block apart.**
    //
    // A jump is 1.45 blocks in about forty frames, so consecutive
    // frames differ by a few hundredths -- and *that* is the
    // comparison a "sometimes, when I jump" report is about. The
    // difference between standing and the top of the arc changes
    // every pixel in the frame and says nothing; the difference
    // between one frame of a jump and the next should be almost
    // nothing, and whatever is left in it is the artefact.
    {
        let shot = |lift: f32| {
            let mut camera = Camera::new(
                (Vec3::new(ground.x, ground.y + EYE + 0.6 + lift, ground.z)).as_dvec3(),
                size.0 as f32 / size.1 as f32,
            );
            camera.yaw = 0.7;
            camera.pitch = (-32.0f32).to_radians();
            camera.fov_y_radians = settings.fov_degrees.to_radians();
            draw_scene(
                device, queue, &textures, &settings, &camera, &sky, &meshes, size, &source,
                None, None, false, samples,
            )
        };
        let (a, b, c) = (shot(0.0), shot(0.02), shot(0.04));
        let mut moved = 0usize;
        // **The second difference, not the first.** A jump slides
        // the ground across the pixel grid -- at ten blocks, two
        // hundredths of a block of eye height is a pixel and a half
        // of image -- so a first difference is mostly that slide
        // and would call a perfectly filtered frame broken. Three
        // frames, and the middle one measured against the other
        // two: `|a - 2b + c|`.
        //
        // **And it is still not a fault detector, which is worth
        // knowing before it is trusted.** Measured: the mean is
        // 11.96 through the real shader, 9.85 with the crisping
        // switched off entirely (`JUMP_SHADER=plain`) -- and 12.77
        // for the same three frames rendered at sixteen times the
        // samples and box-filtered down (`JUMP_SIZE=5120x2880`),
        // which is as unaliased as this scene gets. A supersampled
        // reference scoring *higher* than the frame under test says
        // the number is dominated by the image genuinely moving,
        // not by the renderer failing to filter it. Kept because
        // "does this change make the ground crawl more" is still
        // worth asking; not to be read as "the ground crawls".
        let mut jerk = image::RgbaImage::new(size.0, size.1);
        let mut worst = 0i32;
        let mut total = 0f64;
        for (x, y, out_pixel) in jerk.enumerate_pixels_mut() {
            let (p, q, r) = (a.get_pixel(x, y).0, b.get_pixel(x, y).0, c.get_pixel(x, y).0);
            let mut here = 0i32;
            for i in 0..3 {
                let d = (p[i] as i32 - 2 * q[i] as i32 + r[i] as i32).abs();
                here = here.max(d);
            }
            worst = worst.max(here);
            total += here as f64;
            if here > 16 {
                moved += 1;
            }
            let v = (here * 6).min(255) as u8;
            *out_pixel = image::Rgba([v, v, v, 255]);
        }
        let path = format!("{out}/jump_{tag}_crawl.png");
        jerk.save(&path).expect("write png");
        // The three frames themselves, so the same three can be
        // measured again after a downsample.
        for (name, frame) in [("a", &a), ("b", &b), ("c", &c)] {
            frame
                .save(format!("{out}/jump_{tag}_crawl_{name}.png"))
                .expect("write png");
        }
        println!(
            "  three frames of a jump: mean jerk {:.2}, worst {worst}, {moved} pixel(s) over 16 -> {path}",
            total / (size.0 * size.1) as f64,
        );
    }

    // The difference against standing, sixteen times life size. A
    // ring that moves with the eye shows here as a bright arc even
    // when the frames themselves look identical.
    let base = frames[0].1.clone();
    for (lift, png) in frames.iter().skip(1) {
        let mut diff = image::RgbaImage::new(size.0, size.1);
        for (x, y, p) in diff.enumerate_pixels_mut() {
            let a = base.get_pixel(x, y).0;
            let b = png.get_pixel(x, y).0;
            let d = |i: usize| {
                ((a[i] as i32 - b[i] as i32).abs() * 16).min(255) as u8
            };
            *p = image::Rgba([d(0), d(1), d(2), 255]);
        }
        let path = format!("{out}/jump_{tag}_diff_{:03}.png", (lift * 100.0) as i32);
        diff.save(&path).expect("write png");
        println!("  diff against standing at +{lift:.2} -> {path}");
    }
}



/// **A stepped bank three blocks from the eye, at every height a
/// jump passes through, with the background swapped underneath it.**
///
/// ```text
/// SLOPE_REPRO_DIR=shots-jump/report cargo test -p primitive_client --lib \
///     a_stepped_bank_above_the_eye_lets_no_background_through -- --ignored --nocapture
/// ```
///
/// The report, in the player's own words: lines that are "either
/// white or green", seen while jumping, "not that far away", and
/// only "where the blocks are higher than the player". Nothing in
/// this world is white, and nothing is that green in the near
/// field -- but the daytime sky is white and the top of a block is
/// green. So the colour is not the block's, it is **the
/// background's**, and the line is a gap that lets the background
/// through.
///
/// The earlier sweeps (`what_a_jump_does_to_the_seams`,
/// `what_a_jump_does_to_the_floor`) missed it three ways at once,
/// and all three are answered here:
///
///   * they photographed a **flat meadow** and a distant hillside;
///     the player is standing *under* a bank, where the eye passes
///     through the plane of a step's top face and every quad up
///     there is seen at a grazing angle;
///   * they stepped the eye by five hundredths of a block, and a
///     crack half a pixel wide lives in a far narrower band of
///     heights than that -- this steps by five thousandths;
///   * they scored a **difference between frames**, which a moving
///     image swamps (see the measured note on the crawl figure).
///     This draws the same view twice over two different backdrops
///     and keeps the pixels that changed. A pixel that follows the
///     backdrop *is showing the backdrop*, at any coverage, and
///     there is no threshold to argue about.
///
/// The bank is laid rather than found, so that it carries both
/// junctions the report needs. It crosses the chunk seam at x = 16,
/// which is the one place the T-junction cure cannot see -- the
/// corner lattice in `mark_corners` is a chunk's own. And its step
/// edges are ragged along z, which is what makes rectangles of
/// *different lengths* meet inside a chunk; a bank whose steps run
/// straight is meshed into rectangles that all end together and has
/// no T-junctions at all to find.
#[test]
#[ignore = "a tool: needs a GPU; hunts a background leak in a bank above the eye"]
fn a_stepped_bank_above_the_eye_lets_no_background_through() {
    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("SLOPE_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let tag = std::env::var("SLOPE_TAG").unwrap_or_else(|_| "before".to_string());
    let size = std::env::var("SLOPE_SIZE")
        .ok()
        .and_then(|raw| {
            let (w, h) = raw.split_once(['x', 'X'])?;
            Some((w.trim().parse().ok()?, h.trim().parse().ok()?))
        })
        .unwrap_or((1280u32, 720u32));

    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    // The reporting player's own settings, which is the whole point
    // of running this rather than the defaults: 95 degrees of lens,
    // sixteen taps of anisotropy, four samples a pixel.
    let settings = crate::settings::ClientSettings {
        anisotropy: 16,
        fov_degrees: 95.0,
        transparent_leaves_chunks: if std::env::var("SLOPE_LEAVES").as_deref() == Ok("0") {
            0
        } else {
            crate::engine::lod::LEAVES_SEE_THROUGH_EVERYWHERE
        },
        ..Default::default()
    };
    let samples = std::env::var("SLOPE_MSAA")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(settings.msaa);
    let textures = TextureManager::load(device, queue, assets, settings.anisotropy)
        .expect("textures load");

    let (chunks, span, seat) = stepped_bank(
        std::env::var("SLOPE_SCENE").as_deref() == Ok("wall"),
        std::env::var("SLOPE_LEAVES").as_deref() != Ok("0"),
    );
    let world = primitive_shared::worldgen::WorldGen::new(0);
    let mut light = primitive_shared::lighting::LightMap::new();
    for cz in 0..span.1 {
        for cx in 0..span.0 {
            light.load_chunk(&chunks, ChunkPos::new(cx, cz));
        }
    }
    let mut meshes = Vec::new();
    for cz in 0..span.1 {
        for cx in 0..span.0 {
            let pos = ChunkPos::new(cx, cz);
            let mut cache = crate::engine::mesh::Neighbourhood::default();
            cache.fill(pos, &chunks, &light);
            let mut buffers = crate::engine::mesh::MeshBuffers::default();
            crate::engine::mesh::build_mesh(
                pos,
                &cache,
                &textures.face_layers(),
                &world,
                &mut buffers,
            );
            meshes.push((pos, buffers));
        }
    }
    // Noon: the sky is at its whitest and the bank at its most
    // evenly lit, which is the frame the player described.
    let sky = crate::engine::sky::Sky::new(0.5, 900.0);

    let (eye_x, floor, eye_z) = (seat.x, seat.y, seat.z);
    const EYE: f32 = 1.62;

    println!(
        "scene {} | eye {eye_x:.1},{:.2},{eye_z:.1} | \
         {}x{} msaa {samples}x aniso {}x fov {} leaves {} | merge {}",
        std::env::var("SLOPE_SCENE").unwrap_or_else(|_| "steps".to_string()),
        floor + EYE,
        size.0,
        size.1,
        settings.anisotropy,
        settings.fov_degrees,
        settings.transparent_leaves_chunks,
        crate::engine::mesh::MERGE_COPLANAR_FACES,
    );

    // Two backdrops that share no channel, so a pixel showing any
    // fraction of either cannot come out the same in both frames.
    let magenta = wgpu::Color { r: 1.0, g: 0.0, b: 1.0, a: 1.0 };
    let olive = wgpu::Color { r: 0.0, g: 1.0, b: 0.0, a: 1.0 };
    let shot = |lift: f32, yaw: f32, pitch: f32, backdrop: Option<wgpu::Color>| {
        let mut camera = Camera::new(
            (Vec3::new(eye_x, floor + EYE + lift, eye_z)).as_dvec3(),
            size.0 as f32 / size.1 as f32,
        );
        camera.yaw = yaw.to_radians();
        camera.pitch = pitch.to_radians();
        camera.fov_y_radians = settings.fov_degrees.to_radians();
        draw_scene(
            device,
            queue,
            &textures,
            &settings,
            &camera,
            &sky,
            &meshes,
            size,
            include_str!("shader.wgsl"),
            None,
            backdrop,
            false,
            samples,
        )
    };

    // **The fine sweep.** A jump is 1.45 blocks; two hundred and
    // ninety-one heights over it is a step of five thousandths of a
    // block, which at three blocks' range is a hundredth of a pixel
    // of image. Nothing that depends on where the eye is can hide
    // between two of these.
    let pitch = std::env::var("SLOPE_PITCH")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(6.0f32);
    let mut worst: Option<(usize, f32, f32, f32)> = None;
    let mut ever = 0usize;
    let mut leaky_heights = 0usize;
    for step in 0..=290 {
        let lift = step as f32 * 0.005;
        let a = shot(lift, 0.0, pitch, Some(magenta));
        let b = shot(lift, 0.0, pitch, Some(olive));
        let gaps = enclosed_background(&a, &b);
        ever += gaps.len();
        if !gaps.is_empty() {
            leaky_heights += 1;
            println!("  eye +{lift:.3}: {} pixel(s) of background inside the bank", gaps.len());
        }
        if worst.is_none_or(|(n, ..)| gaps.len() > n) {
            worst = Some((gaps.len(), lift, 0.0, pitch));
        }
    }
    println!(
        "fine sweep: {ever} background pixel(s) inside the silhouette over 291 heights; \
         {leaky_heights} height(s) leaked"
    );

    // **The angles, coarsely.** A crack is a rounding accident and
    // rounding depends on the heading as much as on the height, so
    // the same bank is walked at four headings and four pitches --
    // including one that puts the eye's own plane through the top
    // of a step, which is the shallowest angle a top face can be
    // seen at and the one the report points to.
    for &yaw in &[0.0f32, 3.7, -7.3, 11.9] {
        for &pitch in &[-4.0f32, 2.0, 12.0, 26.0] {
            let mut here = 0usize;
            for step in 0..=29 {
                let lift = step as f32 * 0.05;
                let a = shot(lift, yaw, pitch, Some(magenta));
                let b = shot(lift, yaw, pitch, Some(olive));
                let gaps = enclosed_background(&a, &b);
                here += gaps.len();
                if worst.is_none_or(|(n, ..)| gaps.len() > n) {
                    worst = Some((gaps.len(), lift, yaw, pitch));
                }
            }
            println!("  yaw {yaw:>5.1} pitch {pitch:>5.1}: {here} background pixel(s)");
        }
    }

    // The evidence, whichever way it fell. The heights are the ones
    // a jump is actually at: standing, halfway up, and the top of
    // the arc where the eye is level with the third step's grass.
    let (count, worst_lift, worst_yaw, worst_pitch) = worst.expect("the sweep ran");
    for (name, lift, yaw, pitch) in [
        ("01_standing", 0.0f32, 0.0f32, pitch),
        ("02_midjump", 0.72, 0.0, pitch),
        ("03_apex", 1.45, 0.0, pitch),
        ("04_worst", worst_lift, worst_yaw, worst_pitch),
    ] {
        let lit = shot(lift, yaw, pitch, None);
        let a = shot(lift, yaw, pitch, Some(magenta));
        let b = shot(lift, yaw, pitch, Some(olive));
        let gaps = enclosed_background(&a, &b);
        let path = format!("{out}/{name}_{tag}_lit.png");
        lit.save(&path).expect("write png");
        // The same frame with every background pixel inside the
        // silhouette painted, so a three-pixel crack is not a
        // matter of opinion.
        let mut marked = lit.clone();
        for &(x, y) in &gaps {
            marked.put_pixel(x, y, image::Rgba([255, 0, 0, 255]));
        }
        marked.save(format!("{out}/{name}_{tag}_gaps.png")).expect("write png");
        // ...and a magnified crop, because a hairline is not
        // visible at life size in a screenshot of a screenshot.
        // Magnified from the *marked* frame, not the plain one: a
        // three-pixel crack is invisible at life size and the red
        // is what says which three pixels are meant.
        let centre = gaps.first().copied().unwrap_or((size.0 / 2, size.1 / 2));
        magnify(&marked, centre, 40, 8)
            .save(format!("{out}/{name}_{tag}_zoom.png"))
            .expect("write png");
        println!(
            "  {name}: eye +{lift:.3} yaw {yaw:.1} pitch {pitch:.1}, {} gap pixel(s) -> {path}",
            gaps.len(),
        );
    }
    println!(
        "worst {count} background pixel(s) at eye +{worst_lift:.3} \
         yaw {worst_yaw:.1} pitch {worst_pitch:.1}"
    );

    // **The frame against a reference that cannot alias.**
    //
    // Everything above asks one question -- does the background get
    // through -- and answers it exactly. A line the player can see
    // need not be a gap at all: it could be a row of pixels shaded
    // wrongly, and no hole counter would ever notice. So the same
    // seat is drawn a second time at four times the side and box
    // filtered back down: sixteen samples a pixel through the whole
    // shader, rather than four samples of coverage with one
    // shading. Anything the real frame has that the reference does
    // not is the renderer failing to filter something, whatever the
    // cause of it.
    //
    // Off by default because it is sixteen times the pixels;
    // `SLOPE_REFERENCE=1` turns it on.
    if std::env::var("SLOPE_REFERENCE").as_deref() == Ok("1") {
        let big = (size.0 * 4, size.1 * 4);
        for lift in [0.0f32, 0.31, 0.38, 0.62, 0.9, 1.2, 1.38, 1.45] {
            let mut camera = Camera::new(
                (Vec3::new(eye_x, floor + EYE + lift, eye_z)).as_dvec3(),
                size.0 as f32 / size.1 as f32,
            );
            camera.yaw = 0.0;
            camera.pitch = pitch.to_radians();
            camera.fov_y_radians = settings.fov_degrees.to_radians();
            let reference = draw_scene(
                device,
                queue,
                &textures,
                &settings,
                &camera,
                &sky,
                &meshes,
                big,
                include_str!("shader.wgsl"),
                None,
                None,
                false,
                1,
            );
            let mut ideal = image::RgbaImage::new(size.0, size.1);
            for (x, y, p) in ideal.enumerate_pixels_mut() {
                let mut sum = [0u32; 3];
                for dy in 0..4 {
                    for dx in 0..4 {
                        let q = reference.get_pixel(x * 4 + dx, y * 4 + dy).0;
                        for (channel, total) in sum.iter_mut().enumerate() {
                            *total += q[channel] as u32;
                        }
                    }
                }
                *p = image::Rgba([
                    (sum[0] / 16) as u8,
                    (sum[1] / 16) as u8,
                    (sum[2] / 16) as u8,
                    255,
                ]);
            }
            let lit = shot(lift, 0.0, pitch, None);
            let mut over = 0usize;
            let mut peak = (0u8, 0u32, 0u32);
            for y in 0..size.1 {
                for x in 0..size.0 {
                    let (u, v) = (lit.get_pixel(x, y).0, ideal.get_pixel(x, y).0);
                    let d = (0..3).map(|i| u[i].abs_diff(v[i])).max().unwrap_or(0);
                    if d > 24 {
                        over += 1;
                    }
                    if d > peak.0 {
                        peak = (d, x, y);
                    }
                }
            }
            let name = format!("{out}/06_reference_{tag}_{:03}", (lift * 100.0) as i32);
            ideal.save(format!("{name}_ideal.png")).expect("write png");
            lit.save(format!("{name}_frame.png")).expect("write png");
            amplify(&lit, &ideal, 8).save(format!("{name}_diff.png")).expect("write png");
            magnify(&lit, (peak.1, peak.2), 40, 8)
                .save(format!("{name}_zoom.png"))
                .expect("write png");
            println!(
                "  eye +{lift:.2}: {over} pixel(s) over 24 levels from the reference, \
                 worst {} at {},{} -> {name}_diff.png",
                peak.0, peak.1, peak.2,
            );
        }
    }
}


/// **The eye rising through the plane of a step's top face, four
/// thousandths of a block at a time.**
///
/// ```text
/// SLOPE_REPRO_DIR=shots-jump/report cargo test -p primitive_client --lib \
///     a_step_top_the_eye_rises_through_draws_no_line -- --ignored --nocapture
/// ```
///
/// The other half of the report. A gap is not the only way to draw
/// a line the player did not ask for: a jump lifts the eye from
/// 3.62 to 5.07, so it passes exactly through the planes y = 4 and
/// y = 5, and any block top at those heights goes from *behind* the
/// eye to *in front of* it. At the crossing the top face is
/// edge-on: it projects to nothing, then to a sliver, and a sliver
/// of grass on a bank of dirt is a bright green line drawn across
/// blocks higher than the player. Whether that sliver arrives
/// smoothly or arrives already a pixel thick is a question about
/// this renderer and not about the geometry, and it can only be
/// asked at a step small enough to see the sliver being born.
///
/// The number reported per height is `thin_lines`: pixels that are
/// a *spike* rather than a step -- one row unlike both of its
/// neighbours while those two agree. A face growing out of a plane
/// smoothly adds those one at a time; a face that appears already
/// wide adds a whole row at once.
#[test]
#[ignore = "a tool: needs a GPU; photographs a block top being crossed by the eye"]
fn a_step_top_the_eye_rises_through_draws_no_line() {
    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("SLOPE_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let tag = std::env::var("SLOPE_TAG").unwrap_or_else(|_| "before".to_string());
    let size = (1280u32, 720u32);
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let settings = crate::settings::ClientSettings {
        anisotropy: 16,
        fov_degrees: 95.0,
        ..Default::default()
    };
    let textures = TextureManager::load(device, queue, assets, settings.anisotropy)
        .expect("textures load");

    let (chunks, span, seat) = stepped_bank(
        std::env::var("SLOPE_SCENE").as_deref() == Ok("wall"),
        std::env::var("SLOPE_LEAVES").as_deref() != Ok("0"),
    );
    let world = primitive_shared::worldgen::WorldGen::new(0);
    let mut light = primitive_shared::lighting::LightMap::new();
    for cz in 0..span.1 {
        for cx in 0..span.0 {
            light.load_chunk(&chunks, ChunkPos::new(cx, cz));
        }
    }
    let mut meshes = Vec::new();
    for cz in 0..span.1 {
        for cx in 0..span.0 {
            let pos = ChunkPos::new(cx, cz);
            let mut cache = crate::engine::mesh::Neighbourhood::default();
            cache.fill(pos, &chunks, &light);
            let mut buffers = crate::engine::mesh::MeshBuffers::default();
            crate::engine::mesh::build_mesh(
                pos,
                &cache,
                &textures.face_layers(),
                &world,
                &mut buffers,
            );
            meshes.push((pos, buffers));
        }
    }
    let sky = crate::engine::sky::Sky::new(0.5, 900.0);
    let (eye_x, eye_z) = (seat.x, seat.z);

    // Level, so a face in the plane of the eye lands on the row
    // through the middle of the frame and the crop below always
    // holds it.
    let pitch = 0.0f32;
    for plane in [4.0f32, 5.0] {
        let mut previous: Option<(f32, usize)> = None;
        for step in 0..=20 {
            let height = plane - 0.04 + step as f32 * 0.004;
            let mut camera = Camera::new(
                (Vec3::new(eye_x, height, eye_z)).as_dvec3(),
                size.0 as f32 / size.1 as f32,
            );
            camera.yaw = 0.0;
            camera.pitch = pitch.to_radians();
            camera.fov_y_radians = settings.fov_degrees.to_radians();
            let lit = draw_scene(
                device,
                queue,
                &textures,
                &settings,
                &camera,
                &sky,
                &meshes,
                size,
                include_str!("shader.wgsl"),
                None,
                None,
                false,
                settings.msaa,
            );
            let spikes = thin_lines(&lit);
            // The step against the previous height: a face being
            // born adds pixels a few at a time, and a jump in this
            // number is a row of them arriving at once.
            let jump = previous.map(|(_, before)| spikes as i64 - before as i64).unwrap_or(0);
            println!("  eye {height:.3} (plane y {plane}): {spikes} hairline pixel(s), {jump:+}");
            previous = Some((height, spikes));
            let name = format!("{out}/05_plane{}_{tag}_{:03}", plane as i32, step);
            lit.save(format!("{name}.png")).expect("write png");
            // The middle of the frame at eight times life size: the
            // row the crossing face lands on, magnified enough that
            // a one-pixel line is a one-centimetre band.
            magnify(&lit, (size.0 / 2, size.1 / 2), 48, 8)
                .save(format!("{name}_zoom.png"))
                .expect("write png");
        }
    }
}


/// **Terrain above the eye lets nothing of the background through,
/// at any height a jump passes through.**
///
/// The report this was written for: lines "either white or green",
/// close by, seen while jumping, "where the blocks are higher than
/// the player". Nothing in this world is white and nothing near the
/// eye is that green -- but the daytime sky is white and the top of
/// a block is green, so a line of either colour is not the block's
/// colour at all, it is the *background's*, showing through a gap
/// between two quads.
///
/// The gap a merged mesh can make is the T-junction (see
/// `mesh::t_points`), and the reason it takes a test of this shape
/// to catch one is that it depends on where the eye is: a jump
/// lifts it 1.45 blocks in a couple of dozen frames, and each of
/// those heights is a fresh throw of the rounding dice. Standing
/// still proves nothing.
///
/// **How the gap is found, and why not by its colour.** The same
/// view is drawn twice over two backdrops that share no channel. A
/// pixel the terrain covers completely comes out identical in both;
/// a pixel showing any fraction of the background does not. That is
/// exact rather than a threshold, which matters because under four
/// samples a crack a quarter of a pixel wide never comes out
/// *mostly* the backdrop colour and a colour test would miss it.
/// The sky around the silhouette is background by right, so what
/// counts is background that cannot be walked out to the edge of
/// the frame.
///
/// The bank is laid rather than found because a bank whose steps
/// run dead straight is meshed into rectangles that all end
/// together, which is the one shape a greedy merge cannot make a
/// T-junction out of. Its step edges are ragged along z, and with
/// `PRIMITIVE_NO_TSPLIT=1` -- the switch that leaves the junctions
/// open -- this scene does leak, which is what says the test can
/// still see one.
///
/// No leaves: a leaf is a picture with holes in it and the sky
/// through one of them is not a crack.
#[test]
fn a_bank_above_the_eye_shows_no_background_at_any_height_a_jump_reaches() {
    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    // The reporting player's window. Measured: at 640x360 this
    // scene does not leak even with `PRIMITIVE_NO_TSPLIT=1`, so a
    // smaller frame would be a test that cannot fail.
    let size = (1280u32, 720u32);
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    // The reporting player's own settings. A repro at the defaults
    // is a repro of a machine nobody is playing on.
    let settings = crate::settings::ClientSettings {
        anisotropy: 16,
        fov_degrees: 95.0,
        ..Default::default()
    };
    let textures = TextureManager::load(device, queue, assets, settings.anisotropy)
        .expect("textures load");
    // **Without the lips of the cuts** (`mesh::TurfLip`), and the reason
    // is what this reads rather than what the lips are. A lip stands a
    // sixteenth proud of the brow, so the bank's silhouette has an
    // overhang in it, and under an overhang the sky narrows to a wedge
    // that tapers below a pixel: a few pixels with some sky in them that
    // the walk out to the frame's edge cannot reach, which this counts as
    // a crack and is not one. A lip cannot open a crack -- it is a box
    // that overlaps the meadow by `BITE` rather than meeting it edge to
    // edge -- and the one real hole it made, the square between two lips
    // at an outside corner, is closed (`push_turf_lip`) and was found by
    // this test before the lips were taken out of it.
    crate::engine::mesh::NO_TURF_LIPS.with(|cell| cell.set(true));
    let (chunks, span, seat) = stepped_bank(false, false);
    let world = primitive_shared::worldgen::WorldGen::new(0);
    let mut light = primitive_shared::lighting::LightMap::new();
    for cz in 0..span.1 {
        for cx in 0..span.0 {
            light.load_chunk(&chunks, ChunkPos::new(cx, cz));
        }
    }
    let mut meshes = Vec::new();
    for cz in 0..span.1 {
        for cx in 0..span.0 {
            let pos = ChunkPos::new(cx, cz);
            let mut cache = crate::engine::mesh::Neighbourhood::default();
            cache.fill(pos, &chunks, &light);
            let mut buffers = crate::engine::mesh::MeshBuffers::default();
            crate::engine::mesh::build_mesh(
                pos,
                &cache,
                &textures.face_layers(),
                &world,
                &mut buffers,
            );
            meshes.push((pos, buffers));
        }
    }
    let sky = crate::engine::sky::Sky::new(0.5, 900.0);
    let magenta = wgpu::Color { r: 1.0, g: 0.0, b: 1.0, a: 1.0 };
    let olive = wgpu::Color { r: 0.0, g: 1.0, b: 0.0, a: 1.0 };
    let mut leaks = Vec::new();
    // The whole arc of a jump in twentieths of a block, which is
    // about a frame apart at sixty a second.
    for step in 0..=29 {
        let lift = step as f32 * 0.05;
        // Three headings and none of them square on. A crack is a
        // rounding accident and the rounding depends on the angle
        // as much as on the height: with the cure switched off this
        // scene leaks at 3.7, -7.3 and 11.9 degrees and at none of
        // the round numbers.
        for yaw in [3.7f32, -7.3, 11.9] {
            let shot = |backdrop| {
                let mut camera = Camera::new(
                    (Vec3::new(seat.x, seat.y + 1.62 + lift, seat.z)).as_dvec3(),
                    size.0 as f32 / size.1 as f32,
                );
                camera.yaw = yaw.to_radians();
                // Four degrees below level, which puts the eye
                // just under the grass of the steps in front of it
                // -- the shallowest angle their top faces are ever
                // seen at, and the only pitch this scene has ever
                // been made to leak at.
                camera.pitch = (-4f32).to_radians();
                camera.fov_y_radians = settings.fov_degrees.to_radians();
                draw_scene(
                    device,
                    queue,
                    &textures,
                    &settings,
                    &camera,
                    &sky,
                    &meshes,
                    size,
                    include_str!("shader.wgsl"),
                    None,
                    Some(backdrop),
                    false,
                    settings.msaa,
                )
            };
            let gaps = enclosed_background(&shot(magenta), &shot(olive));
            if !gaps.is_empty() {
                leaks.push(format!(
                    "eye +{lift:.2} yaw {yaw:.1}: {} pixel(s), first at {:?}",
                    gaps.len(),
                    gaps[0],
                ));
            }
        }
    }
    assert!(
        leaks.is_empty(),
        "the background shows through a bank standing over the eye:\n  {}",
        leaks.join("\n  "),
    );
}

/// The bank's floor: solid from y = 0, so the surface a player
/// stands on is y = 2.
const BANK_GROUND: i32 = 2;
/// The first riser, three blocks in front of the eye. Chosen so the
/// steps straddle the chunk seam at x = 16.
const BANK_FOOT: i32 = 14;
/// Six steps: the ridge is four blocks over the standing eye and
/// still over it at the top of a jump, which is the "blocks higher
/// than the player" the report names.
const BANK_STEPS: i32 = 6;

/// **Terrain above the eye, laid by hand, in the two shapes the
/// report can mean.** Returns the world, its size in chunks, and
/// where the player is standing in it.
///
/// `SLOPE_SCENE=steps` (the default) is a **stepped bank**: height
/// rises one block per block of x from `BANK_FOOT`, and the line
/// each step breaks on is shifted along z by nought, one or two
/// cells. The shift is the point -- a bank whose steps run dead
/// straight is meshed into rectangles that all begin and end
/// together, which is the one shape a greedy merge cannot make a
/// T-junction out of.
///
/// `SLOPE_SCENE=wall` is **a wall of changing height running along
/// z**, and it exists because the stepped bank turned out to test
/// only half of the question. On that bank every top face is one
/// cell deep in x and every side face stands on its own plane, so
/// no rectangle in it ever *crosses* a chunk seam -- and the
/// T-junction cure is a chunk's own business (`mark_corners` fills
/// a lattice seventeen cells wide and knows nothing of the
/// neighbour). A wall running along z merges into long rectangles
/// that stop dead at z = 16, 32, 48; if the wall is a different
/// height on the far side, the shorter rectangle's top corner
/// lands in the middle of the taller one's edge, on the seam, where
/// nothing can see it. Heights therefore change at every seam here
/// by construction: in a played world that happens wherever a slope
/// crosses a chunk boundary, which is everywhere.
///
/// Beyond the terrain there is nothing at all, so whatever is
/// behind it is the backdrop and can be swapped.
fn stepped_bank(wall: bool, leaves: bool) -> (crate::logic::chunk_manager::ChunkManager, (i32, i32), Vec3) {
    use primitive_shared::types::{
        Chunk, BLOCK_AIR, BLOCK_DIRT, BLOCK_GRASS, BLOCK_LEAVES, BLOCK_STONE, CHUNK_SIZE_X,
        CHUNK_SIZE_Z, CHUNK_VOLUME,
    };
    let span = (3i32, 5i32);
    // A hash rather than a noise field: this scene has to be the
    // same on every machine that photographs it, and "the crack was
    // at eye +0.615" is worth nothing if the bank is not.
    let hash = |n: i32| -> u32 {
        let mut h = (n as u32).wrapping_mul(2_654_435_761);
        h ^= h >> 13;
        h.wrapping_mul(1_274_126_177) >> 15
    };
    let brink = BANK_FOOT + BANK_STEPS + 3;
    let column = move |x: i32, z: i32| -> i32 {
        if wall {
            if x < BANK_FOOT {
                return BANK_GROUND;
            }
            if x >= BANK_FOOT + 2 {
                return 0;
            }
            // Runs of five cells, restarted at every chunk seam, so
            // a merged rectangle stops at the seam with a different
            // height on each side of it four times in five.
            let run = z.div_euclid(CHUNK_SIZE_Z as i32) * 4
                + z.rem_euclid(CHUNK_SIZE_Z as i32) / 5;
            return BANK_GROUND + 2 + (hash(run) % 5) as i32;
        }
        if x >= brink {
            return 0;
        }
        BANK_GROUND + (x - BANK_FOOT + (hash(z) % 3) as i32).clamp(0, BANK_STEPS)
    };
    let mut chunks = crate::logic::chunk_manager::ChunkManager::new(64);
    for cz in 0..span.1 {
        for cx in 0..span.0 {
            let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
            for z in 0..CHUNK_SIZE_Z {
                for x in 0..CHUNK_SIZE_X {
                    let wx = cx * CHUNK_SIZE_X as i32 + x as i32;
                    let wz = cz * CHUNK_SIZE_Z as i32 + z as i32;
                    let top = column(wx, wz);
                    for y in 0..top {
                        blocks[Chunk::index(x, y as usize, z)] = if y == top - 1 {
                            BLOCK_GRASS
                        } else if y + 3 >= top {
                            BLOCK_DIRT
                        } else {
                            BLOCK_STONE
                        };
                    }
                    // A hedge along the ridge, so the cutout pass
                    // has something to draw against the sky: leaves
                    // are the one thing in the terrain drawn with no
                    // back-face culling and an alpha test, and
                    // "does the leak need them" is a question worth
                    // being able to answer by switching them off.
                    if leaves && !wall && top > 0 && wx >= brink - 3 && (wz % 5) < 3 {
                        blocks[Chunk::index(x, top as usize, z)] = BLOCK_LEAVES;
                    }
                }
            }
            chunks.insert(Chunk { pos: ChunkPos::new(cx, cz), blocks });
        }
    }
    // Three blocks back from the face. For the wall, square on to
    // the seam at z = 32 and a little off it, so the seam is a
    // couple of degrees from the middle of the frame rather than
    // exactly on the axis, where a symmetry could hide it.
    let eye = if wall {
        Vec3::new(BANK_FOOT as f32 - 2.5, BANK_GROUND as f32, 31.7)
    } else {
        Vec3::new(
            BANK_FOOT as f32 - 3.0 + 0.5,
            BANK_GROUND as f32,
            (span.1 * CHUNK_SIZE_Z as i32) as f32 * 0.5 + 0.5,
        )
    };
    (chunks, span, eye)
}

/// **The dots on blocks that do not fill their cell.**
///
/// ```text
/// GPU_REPRO_DIR=<absolute dir> cargo test -p primitive_client --lib \
///     where_part_height_blocks_let_the_background_through -- --ignored --nocapture
/// ```
///
/// The report: the dots and crosses that were closed on whole cubes
/// are back on blocks that are not whole -- layers, furniture, the
/// hearth, the models. The yard (`part_height_yard`) is photographed
/// twice from every seat: as laid, and with every block that is not a
/// whole cube swapped for stone. The stone yard is cubes, which the
/// T-junction cure closes, so what the first leaks and the second does
/// not belongs to the part-height blocks. Counted by
/// `enclosed_background`, which sees a crack a quarter of a pixel wide
/// under four samples. `YARD_SAMPLES` overrides the sample count.
#[test]
#[ignore = "a tool: needs a GPU; counts the background through part-height blocks"]
fn where_part_height_blocks_let_the_background_through() {
    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let size = (1280u32, 720u32);
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let mut settings = crate::settings::ClientSettings {
        anisotropy: 16,
        fov_degrees: 95.0,
        ..Default::default()
    };
    if let Some(samples) = std::env::var("YARD_SAMPLES").ok().and_then(|s| s.parse().ok()) {
        settings.msaa = samples;
    }
    let textures = TextureManager::load(device, queue, assets, settings.anisotropy)
        .expect("textures load");
    let sky = crate::engine::sky::Sky::new(0.5, 900.0);
    let magenta = wgpu::Color { r: 1.0, g: 0.0, b: 1.0, a: 1.0 };
    let olive = wgpu::Color { r: 0.0, g: 1.0, b: 0.0, a: 1.0 };
    for control in [false, true] {
        // The control: everything that does not fill its cell, stone.
        // The rack's table row is a whole block and its model is not.
        let (chunks, span) = part_height_yard(&|id| {
            use primitive_shared::types::{block_kind, block_layers, BLOCK_DRYING_RACK, LAYERS_PER_BLOCK};
            let whole = block_layers(id) == LAYERS_PER_BLOCK && block_kind(id) != BLOCK_DRYING_RACK;
            let whole = whole && block_kind(id) != primitive_shared::types::BLOCK_HIDE_FRAME;
            if control && !whole {
                primitive_shared::types::BLOCK_STONE
            } else {
                id
            }
        });
        let meshes = mesh_laid_world(&textures, &chunks, span);
        let label = if control { "stone" } else { "yard" };
        let mut total = 0usize;
        let mut worst: Option<(usize, String, image::RgbaImage, (u32, u32))> = None;
        for (seat, x, z, heading) in YARD_SEATS {
            let mut seat_total = 0usize;
            for lift in [0.0f32, 0.13, 0.37, 0.61, 0.92, 1.18] {
                for turn in [3.7f32, -7.3, 11.9, -21.3] {
                    for pitch in [-4f32, -14.0] {
                        let shot = |backdrop| {
                            let mut camera = Camera::new(
                                (Vec3::new(x, YARD_FLOOR as f32 + 1.62 + lift, z)).as_dvec3(),
                                size.0 as f32 / size.1 as f32,
                            );
                            camera.yaw = (heading + turn).to_radians();
                            camera.pitch = pitch.to_radians();
                            camera.fov_y_radians = settings.fov_degrees.to_radians();
                            draw_scene(
                                device,
                                queue,
                                &textures,
                                &settings,
                                &camera,
                                &sky,
                                &meshes,
                                size,
                                include_str!("shader.wgsl"),
                                None,
                                Some(backdrop),
                                false,
                                settings.msaa,
                            )
                        };
                        let over_magenta = shot(magenta);
                        let gaps = enclosed_background(&over_magenta, &shot(olive));
                        seat_total += gaps.len();
                        if !gaps.is_empty()
                            && worst.as_ref().is_none_or(|(count, ..)| gaps.len() > *count)
                        {
                            worst = Some((
                                gaps.len(),
                                format!("{seat} +{lift:.2} yaw {:.1} pitch {pitch}", heading + turn),
                                over_magenta,
                                gaps[0],
                            ));
                        }
                    }
                }
            }
            println!("{label}: {seat:12} {seat_total} pixel(s)");
            total += seat_total;
        }
        println!("{label}: {total} pixel(s) of background in all");
        // **One frame taken whatever it leaks**, so a before and an
        // after can be laid side by side from the same place: the seat
        // that leaked most before the fix, zoomed where it leaked first.
        let mut camera = Camera::new(
            (Vec3::new(16.3, YARD_FLOOR as f32 + 1.62 + 0.13, 18.4)).as_dvec3(),
            size.0 as f32 / size.1 as f32,
        );
        camera.yaw = 93.7f32.to_radians();
        camera.pitch = (-14f32).to_radians();
        camera.fov_y_radians = settings.fov_degrees.to_radians();
        let report = draw_scene(
            device,
            queue,
            &textures,
            &settings,
            &camera,
            &sky,
            &meshes,
            size,
            include_str!("shader.wgsl"),
            None,
            Some(magenta),
            false,
            settings.msaa,
        );
        let _ = report.save(format!("{out}/{label}_report.png"));
        let _ = magnify(&report, (1163, 336), 24, 12).save(format!("{out}/{label}_report_zoom.png"));
        if let Some((count, at, picture, first)) = worst {
            println!("{label}: worst {count} at {at}, first at {first:?}");
            let _ = picture.save(format!("{out}/{label}_worst.png"));
            let _ = magnify(&picture, first, 24, 12).save(format!("{out}/{label}_worst_zoom.png"));
        }
    }
}

/// The floor of the yard: solid from y = 0, so things stand at y = 2.
const YARD_FLOOR: i32 = 2;

/// Where the yard is photographed from: a name, the eye's x and z, and
/// the heading in degrees (0 looks along +x, 90 along +z). Each row is
/// seen from in front and from behind, near and far, and two rows are
/// seen along their length, where their faces are nearly edge-on.
const YARD_SEATS: [(&str, f32, f32, f32); 10] = [
    ("A front", 16.3, 3.2, 90.0),
    ("A far", 16.3, -6.0, 90.0),
    ("A back", 16.3, 8.6, -90.0),
    ("along A", -3.0, 5.0, 3.0),
    ("B front", 16.3, 8.6, 90.0),
    ("C front", 16.3, 11.6, 90.0),
    ("C back", 16.3, 18.6, -90.0),
    ("D front", 16.3, 18.4, 90.0),
    ("along D", -3.0, 19.4, 2.0),
    ("E front", 16.3, 22.6, 90.0),
];

/// **A yard of everything that does not fill its cell**, laid by hand
/// across a chunk seam at x = 16, over a grass floor. Every block laid
/// goes through `swap` first, which is how the controls are made: the
/// stone yard of `where_part_height_blocks_let_the_background_through`
/// and the yards with one kind of thing taken out of
/// `whose_leak_the_yard_step_is`.
///
/// * row A (z = 6): whole blocks, furniture, a hearth and a pack in one
///   line, so a part-height side stands in the same plane as a whole
///   block's side;
/// * row B (z = 10) and patch C (z = 13..17): what were layers of snow
///   and sand of different depths, and are whole blocks now that loose
///   material has no depth -- kept as the whole-cube rows of the yard;
/// * row D (z = 20): furniture, a hearth and whole blocks against a
///   step of stone;
/// * row E (z = 24): the models -- jug, barrel, nest, carcass, bones,
///   rack -- in front of a wall two blocks high.
fn part_height_yard(
    swap: &dyn Fn(primitive_shared::types::BlockId) -> primitive_shared::types::BlockId,
) -> (crate::logic::chunk_manager::ChunkManager, (i32, i32)) {
    use primitive_shared::body::Water;
    use primitive_shared::types::{
        barrel_of, with_layers, BlockId, Chunk, BLOCK_AIR, BLOCK_BACKPACK, BLOCK_BED,
        BLOCK_BONES, BLOCK_CAMPFIRE, BLOCK_CARCASS_BOAR, BLOCK_DIRT, BLOCK_DRYING_RACK,
        BLOCK_GRASS, BLOCK_JUG, BLOCK_NEST_EGGS, BLOCK_PLANKS, BLOCK_SAND, BLOCK_SNOW,
        BLOCK_STONE, BLOCK_STOOL, BLOCK_STRAW_BED, BLOCK_TABLE, CHUNK_SIZE_X, CHUNK_SIZE_Z,
        CHUNK_VOLUME,
    };
    let span = (3i32, 2i32);
    let hash = |n: i32| -> u32 {
        let mut h = (n as u32).wrapping_mul(2_654_435_761);
        h ^= h >> 13;
        h.wrapping_mul(1_274_126_177) >> 15
    };
    let standing = |x: i32, z: i32| -> Option<BlockId> {
        if !(4..=28).contains(&x) {
            return None;
        }
        let k = (x - 4) as usize;
        match z {
            6 => Some(
                [
                    BLOCK_STONE, BLOCK_BED, BLOCK_STONE, BLOCK_STOOL, BLOCK_PLANKS, BLOCK_TABLE,
                    BLOCK_STONE, BLOCK_CAMPFIRE, BLOCK_BACKPACK, BLOCK_STONE, BLOCK_STRAW_BED,
                    BLOCK_TABLE, BLOCK_STOOL, with_layers(BLOCK_SNOW, 3), BLOCK_STONE,
                ][k % 15],
            ),
            10 => {
                let depth = (k % 7) as u8 + 1;
                Some(with_layers(if k % 14 < 7 { BLOCK_SNOW } else { BLOCK_SAND }, depth))
            }
            13..=17 => Some(with_layers(BLOCK_SNOW, (hash(x * 31 + z) % 8) as u8 + 1)),
            20 => [
                Some(with_layers(BLOCK_SNOW, 2)),
                None,
                Some(BLOCK_TABLE),
                Some(with_layers(BLOCK_SNOW, 5)),
                Some(BLOCK_STOOL),
                None,
                Some(BLOCK_CAMPFIRE),
                Some(with_layers(BLOCK_SAND, 3)),
                Some(BLOCK_BED),
            ][(hash(x) % 9) as usize],
            21 | 25 => Some(BLOCK_STONE),
            24 if k.is_multiple_of(2) => Some(
                [
                    BLOCK_JUG,
                    barrel_of(Water::Fresh, 3),
                    BLOCK_NEST_EGGS,
                    BLOCK_CARCASS_BOAR,
                    BLOCK_BONES,
                    BLOCK_DRYING_RACK,
                ][(k / 2) % 6],
            ),
            _ => None,
        }
    };
    let mut chunks = crate::logic::chunk_manager::ChunkManager::new(64);
    // **A ring of bare floor round the yard**, and the reason is a jug.
    // The first yard stopped at x = 0, four blocks from the models, and
    // from in front of the step a ray that grazed past the tip of the
    // jug's handle and the end of the wall behind it came down to the
    // floor at x = -0.4 -- off the edge of the world, onto the backdrop.
    // Jug, wall and floor closed round that sliver on screen, so
    // `enclosed_background` counted fifteen pixels of it as a crack;
    // taking the jug out took all fifteen, and growing the part-height
    // cubes changed none of them. The edge is sixteen blocks further
    // off now. See `whose_leak_the_yard_step_is`.
    for cz in -1..=span.1 {
        for cx in -1..=span.0 {
            let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
            for z in 0..CHUNK_SIZE_Z {
                for x in 0..CHUNK_SIZE_X {
                    let wx = cx * CHUNK_SIZE_X as i32 + x as i32;
                    let wz = cz * CHUNK_SIZE_Z as i32 + z as i32;
                    for y in 0..YARD_FLOOR as usize {
                        blocks[Chunk::index(x, y, z)] =
                            if y + 1 == YARD_FLOOR as usize { BLOCK_GRASS } else { BLOCK_DIRT };
                    }
                    if let Some(id) = standing(wx, wz).map(swap) {
                        blocks[Chunk::index(x, YARD_FLOOR as usize, z)] = id;
                        if wz == 25 {
                            blocks[Chunk::index(x, YARD_FLOOR as usize + 1, z)] = BLOCK_STONE;
                        }
                    }
                }
            }
            chunks.insert(Chunk { pos: ChunkPos::new(cx, cz), blocks });
        }
    }
    (chunks, span)
}

/// Lights and meshes every chunk of a laid world the way the game
/// does: a chunk at a time, each with its real neighbours in the cache.
fn mesh_laid_world(
    textures: &TextureManager,
    chunks: &crate::logic::chunk_manager::ChunkManager,
    span: (i32, i32),
) -> Vec<(ChunkPos, crate::engine::mesh::MeshBuffers)> {
    let world = primitive_shared::worldgen::WorldGen::new(0);
    let mut light = primitive_shared::lighting::LightMap::new();
    // The ring of floor round the span as well: see `part_height_yard`.
    for cz in -1..=span.1 {
        for cx in -1..=span.0 {
            light.load_chunk(chunks, ChunkPos::new(cx, cz));
        }
    }
    let mut meshes = Vec::new();
    for cz in -1..=span.1 {
        for cx in -1..=span.0 {
            let pos = ChunkPos::new(cx, cz);
            let mut cache = crate::engine::mesh::Neighbourhood::default();
            cache.fill(pos, chunks, &light);
            let mut buffers = crate::engine::mesh::MeshBuffers::default();
            crate::engine::mesh::build_mesh(pos, &cache, &textures.face_layers(), &world, &mut buffers);
            meshes.push((pos, buffers));
        }
    }
    meshes
}

/// **Whose the leak in front of the step is**, found by taking the
/// yard apart.
///
/// ```text
/// GPU_REPRO_DIR=<absolute dir> cargo test -p primitive_client --lib \
///     whose_leak_the_yard_step_is -- --ignored --nocapture
/// ```
///
/// Growing the part-height cubes off the lattice closed every leak in
/// row A of `where_part_height_blocks_let_the_background_through` and
/// none in front of row D: the same fifteen pixels, and a worst frame
/// identical to the byte. So those were somebody else's. This takes the
/// forty-eight frames of that one seat with one kind of thing taken out
/// of the yard at a time, and paints the leaked pixels of each worst
/// frame yellow over the magenta sky, so they can be found by eye.
///
/// **They were the yard's own edge.** Only taking the jugs out cleared
/// them, and the ray through the worst pixel, worked out by hand, grazes
/// the tip of the jug's handle and the end of the wall and comes down to
/// the floor at x = -0.4, where the laid world stopped. Nothing in the
/// mesh was open; the instrument was looking off the map through a
/// sliver it could not tell from a crack. `part_height_yard` has a ring
/// of floor round it since, and the seat counts nought with the fix and
/// without it.
#[test]
#[ignore = "a tool: needs a GPU; takes the yard apart to find whose a leak is"]
fn whose_leak_the_yard_step_is() {
    use primitive_shared::types::{
        block_kind, is_barrel, is_bones, is_carcass, BlockId, BLOCK_AIR, BLOCK_BACKPACK,
        BLOCK_CAMPFIRE, BLOCK_CAMPFIRE_LIT, BLOCK_DRYING_RACK, BLOCK_JUG, BLOCK_NEST_EGGS,
        BLOCK_STONE,
    };
    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("GPU_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let size = (1280u32, 720u32);
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let settings = crate::settings::ClientSettings {
        anisotropy: 16,
        fov_degrees: 95.0,
        ..Default::default()
    };
    let textures = TextureManager::load(device, queue, assets, settings.anisotropy)
        .expect("textures load");
    let sky = crate::engine::sky::Sky::new(0.5, 900.0);
    let magenta = wgpu::Color { r: 1.0, g: 0.0, b: 1.0, a: 1.0 };
    let olive = wgpu::Color { r: 0.0, g: 1.0, b: 0.0, a: 1.0 };

    fn furniture(id: BlockId) -> bool {
        crate::engine::mesh::is_furniture(id)
    }
    fn model(id: BlockId) -> bool {
        is_carcass(id)
            || is_bones(id)
            || is_barrel(id)
            || matches!(block_kind(id), BLOCK_JUG | BLOCK_NEST_EGGS | BLOCK_DRYING_RACK)
    }
    fn hearth_or_pack(id: BlockId) -> bool {
        matches!(block_kind(id), BLOCK_CAMPFIRE | BLOCK_CAMPFIRE_LIT | BLOCK_BACKPACK)
    }
    // **Found so far**, at seat 7: taking the furniture out, or the
    // hearth and the pack, or turning the furniture to stone changes
    // nothing -- the same fifteen pixels at the same places. Taking the
    // models out of row E takes all fifteen. The one-kind variants
    // below say which model.
    type Swap = fn(BlockId) -> BlockId;
    let variants: [(&str, Swap); 11] = [
        ("as_laid", |id| id),
        ("no_furniture", |id| if furniture(id) { BLOCK_AIR } else { id }),
        ("no_models", |id| if model(id) { BLOCK_AIR } else { id }),
        ("no_hearth_or_pack", |id| if hearth_or_pack(id) { BLOCK_AIR } else { id }),
        ("furniture_as_stone", |id| if furniture(id) { BLOCK_STONE } else { id }),
        ("no_jug", |id| if block_kind(id) == BLOCK_JUG { BLOCK_AIR } else { id }),
        ("no_barrel", |id| if is_barrel(id) { BLOCK_AIR } else { id }),
        ("no_nest", |id| if block_kind(id) == BLOCK_NEST_EGGS { BLOCK_AIR } else { id }),
        ("no_carcass", |id| if is_carcass(id) { BLOCK_AIR } else { id }),
        ("no_bones", |id| if is_bones(id) { BLOCK_AIR } else { id }),
        ("no_rack", |id| if block_kind(id) == BLOCK_DRYING_RACK { BLOCK_AIR } else { id }),
    ];
    // `YARD_SEAT` picks the seat (an index into `YARD_SEATS`, 7 by
    // default), `YARD_ONLY` a comma list of variants, and
    // `YARD_SHOT=lift,yaw,pitch` with `YARD_ZOOM=x,y` one frame saved
    // whatever it leaks, so a before and an after come from one place.
    let seat_index: usize = std::env::var("YARD_SEAT").ok().and_then(|s| s.parse().ok()).unwrap_or(7);
    let only = std::env::var("YARD_ONLY").ok();
    let numbers = |name: &str| -> Vec<f32> {
        std::env::var(name)
            .map(|raw| raw.split(',').filter_map(|n| n.trim().parse().ok()).collect())
            .unwrap_or_default()
    };
    let (shot_at, zoom_at) = (numbers("YARD_SHOT"), numbers("YARD_ZOOM"));
    let (_, x, z, heading) = YARD_SEATS[seat_index];
    for (label, swap) in variants {
        if only.as_ref().is_some_and(|names| !names.split(',').any(|name| name == label)) {
            continue;
        }
        let label = format!("seat{seat_index}_{label}");
        let label = label.as_str();
        let (chunks, span) = part_height_yard(&swap);
        let meshes = mesh_laid_world(&textures, &chunks, span);
        let mut total = 0usize;
        // Where the worst frame was taken, the frame, and its leaked pixels.
        type Worst = (String, image::RgbaImage, Vec<(u32, u32)>);
        let mut worst: Option<Worst> = None;
        for lift in [0.0f32, 0.13, 0.37, 0.61, 0.92, 1.18] {
            for turn in [3.7f32, -7.3, 11.9, -21.3] {
                for pitch in [-4f32, -14.0] {
                    let shot = |backdrop| {
                        let mut camera = Camera::new(
                            (Vec3::new(x, YARD_FLOOR as f32 + 1.62 + lift, z)).as_dvec3(),
                            size.0 as f32 / size.1 as f32,
                        );
                        camera.yaw = (heading + turn).to_radians();
                        camera.pitch = pitch.to_radians();
                        camera.fov_y_radians = settings.fov_degrees.to_radians();
                        draw_scene(
                            device,
                            queue,
                            &textures,
                            &settings,
                            &camera,
                            &sky,
                            &meshes,
                            size,
                            include_str!("shader.wgsl"),
                            None,
                            Some(backdrop),
                            false,
                            settings.msaa,
                        )
                    };
                    let over_magenta = shot(magenta);
                    let gaps = enclosed_background(&over_magenta, &shot(olive));
                    total += gaps.len();
                    if !gaps.is_empty() {
                        println!(
                            "{label}: +{lift:.2} yaw {:.1} pitch {pitch}: {} at {:?}",
                            heading + turn,
                            gaps.len(),
                            gaps
                        );
                    }
                    if worst.as_ref().is_none_or(|(_, _, seen)| gaps.len() > seen.len()) && !gaps.is_empty() {
                        worst = Some((
                            format!("+{lift:.2} yaw {:.1} pitch {pitch}", heading + turn),
                            over_magenta,
                            gaps,
                        ));
                    }
                }
            }
        }
        println!("{label}: {total} pixel(s) of background in all");
        if let [lift, yaw, pitch] = shot_at[..] {
            let mut camera = Camera::new(
                (Vec3::new(x, YARD_FLOOR as f32 + 1.62 + lift, z)).as_dvec3(),
                size.0 as f32 / size.1 as f32,
            );
            camera.yaw = yaw.to_radians();
            camera.pitch = pitch.to_radians();
            camera.fov_y_radians = settings.fov_degrees.to_radians();
            let picture = draw_scene(
                device,
                queue,
                &textures,
                &settings,
                &camera,
                &sky,
                &meshes,
                size,
                include_str!("shader.wgsl"),
                None,
                Some(magenta),
                false,
                settings.msaa,
            );
            let _ = picture.save(format!("{out}/{label}_shot.png"));
            if let [zoom_x, zoom_y] = zoom_at[..] {
                let _ = magnify(&picture, (zoom_x as u32, zoom_y as u32), 24, 12)
                    .save(format!("{out}/{label}_shot_zoom.png"));
            }
        }
        if let Some((at, mut picture, gaps)) = worst {
            println!("{label}: worst at {at}");
            // Zoom on gaps at least thirty pixels apart, so three
            // pictures are three places and not one place three times.
            let mut centres: Vec<(u32, u32)> = Vec::new();
            for &gap in &gaps {
                let far = centres.iter().all(|c| c.0.abs_diff(gap.0) + c.1.abs_diff(gap.1) > 30);
                if far && centres.len() < 3 {
                    centres.push(gap);
                }
            }
            for (index, centre) in centres.iter().enumerate() {
                let _ = magnify(&picture, *centre, 24, 12).save(format!("{out}/{label}_gap{index}.png"));
            }
            for &(gx, gy) in &gaps {
                picture.put_pixel(gx, gy, image::Rgba([255, 255, 0, 255]));
            }
            let _ = picture.save(format!("{out}/{label}_worst.png"));
        }
    }
}

/// **Pixels that follow the backdrop and cannot be walked out to
/// the edge of the frame without crossing terrain.**
///
/// Two renders of one view over two backdrops that share no
/// channel: a pixel the terrain covers completely comes out
/// identical in both, and a pixel showing any fraction of the
/// background does not. That is an exact test rather than a
/// threshold, which is what lets it see a crack a quarter of a
/// pixel wide -- the magenta hole counter it replaces needed the
/// pixel to come out *mostly* magenta, and under four-sample
/// coverage a crack never does.
///
/// **The enclosure test is a flood fill, and the first version of
/// it was a column test that lied.** "Background with terrain above
/// it in the same column" calls every notch in a ridge a hole: a
/// step falling away behind the skyline has real sky in it, with
/// the corner of a nearer block above. Photographed, that scored
/// three thousand pixels on a mesh with nothing wrong with it.
/// Sky reaches the edge of the frame; a crack between two quads
/// does not.
fn enclosed_background(a: &image::RgbaImage, b: &image::RgbaImage) -> Vec<(u32, u32)> {
    let (w, h) = a.dimensions();
    let shows_backdrop = |x: u32, y: u32| a.get_pixel(x, y).0 != b.get_pixel(x, y).0;
    let idx = |x: u32, y: u32| (y * w + x) as usize;
    let mut background = vec![false; (w * h) as usize];
    for y in 0..h {
        for x in 0..w {
            background[idx(x, y)] = shows_backdrop(x, y);
        }
    }
    let mut open = vec![false; (w * h) as usize];
    let mut stack = Vec::new();
    for y in 0..h {
        for x in [0, w - 1] {
            if background[idx(x, y)] && !open[idx(x, y)] {
                open[idx(x, y)] = true;
                stack.push((x, y));
            }
        }
    }
    for x in 0..w {
        for y in [0, h - 1] {
            if background[idx(x, y)] && !open[idx(x, y)] {
                open[idx(x, y)] = true;
                stack.push((x, y));
            }
        }
    }
    while let Some((x, y)) = stack.pop() {
        let mut visit = |nx: u32, ny: u32, stack: &mut Vec<(u32, u32)>| {
            if background[idx(nx, ny)] && !open[idx(nx, ny)] {
                open[idx(nx, ny)] = true;
                stack.push((nx, ny));
            }
        };
        if x > 0 {
            visit(x - 1, y, &mut stack);
        }
        if x + 1 < w {
            visit(x + 1, y, &mut stack);
        }
        if y > 0 {
            visit(x, y - 1, &mut stack);
        }
        if y + 1 < h {
            visit(x, y + 1, &mut stack);
        }
    }
    let mut found = Vec::new();
    for y in 0..h {
        for x in 0..w {
            if background[idx(x, y)] && !open[idx(x, y)] {
                found.push((x, y));
            }
        }
    }
    found
}

/// A crop blown up by nearest neighbour, so a hairline survives
/// being looked at.
fn magnify(
    image: &image::RgbaImage,
    centre: (u32, u32),
    half: u32,
    scale: u32,
) -> image::RgbaImage {
    let (w, h) = image.dimensions();
    let side = 2 * half + 1;
    let x0 = centre.0.saturating_sub(half).min(w.saturating_sub(side));
    let y0 = centre.1.saturating_sub(half).min(h.saturating_sub(side));
    let mut out = image::RgbaImage::new(side * scale, side * scale);
    for (x, y, p) in out.enumerate_pixels_mut() {
        *p = *image.get_pixel(x0 + x / scale, y0 + y / scale);
    }
    out
}

/// **White specks: does the terrain leak the background?**
///
/// ```text
/// HOLES_REPRO_DIR=shots cargo test -p primitive_client --lib
///     where_the_terrain_lets_the_background_through -- --ignored --nocapture
/// ```
///
/// The report is white speckle "on the seams between blocks", in a
/// grid, everywhere, thicker toward the horizon, moving when the
/// camera turns. That is the signature of an uncovered pixel rather
/// than of a shaded one: in the frame the game draws, whatever the
/// terrain fails to cover is filled by the sky pass, and the sky is
/// the brightest thing there is.
///
/// The suspect is the greedy merge. Merging coplanar faces makes
/// quads of different lengths meet edge to edge, and a long quad's
/// edge crossing a short quad's corner is a T-junction: the two
/// share a line but not a vertex, so the rasteriser interpolates one
/// of them and rounds the other, and where the rounding goes the
/// wrong way a pixel belongs to neither triangle. At a grazing angle
/// a whole row of blocks is a few pixels tall and every one of those
/// junctions lands in it.
///
/// So: the same patch of world, cleared to magenta with the sky pass
/// left out. Nothing in this game is magenta, so a magenta pixel is
/// a hole and nothing else. The sweep turns through a circle,
/// because a crack is a rounding accident and a rounding accident
/// depends on the angle.
#[test]
#[ignore = "a tool: needs a GPU; counts pixels the terrain fails to cover"]
fn where_the_terrain_lets_the_background_through() {
    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("HOLES_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let size = std::env::var("HOLES_SIZE")
        .ok()
        .and_then(|raw| {
            let (w, h) = raw.split_once(['x', 'X'])?;
            Some((w.trim().parse().ok()?, h.trim().parse().ok()?))
        })
        .unwrap_or((1920u32, 1080u32));
    let seed: u32 = std::env::var("HOLES_SEED")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(12345);

    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let settings = crate::settings::ClientSettings {
        anisotropy: 4,
        fov_degrees: 70.0,
        ..Default::default()
    };
    let textures = TextureManager::load(device, queue, assets, settings.anisotropy)
        .expect("textures load");

    let world = primitive_shared::worldgen::WorldGen::with_preset(
        seed,
        primitive_shared::worldgen::Preset::Normal,
    );
    let radius = settings.render_distance_chunks;
    let flattest = (0..primitive_shared::types::CHUNK_SIZE_X as i32)
        .flat_map(|x| (0..primitive_shared::types::CHUNK_SIZE_Z as i32).map(move |z| (x, z)))
        .map(|(x, z)| {
            let here = world.height_at(x, z);
            let roughness: i32 = (-6..=6)
                .flat_map(|dx| (-6..=6).map(move |dz| (dx, dz)))
                .map(|(dx, dz)| (world.height_at(x + dx, z + dz) - here).abs())
                .sum();
            (roughness, x, z, here)
        })
        // **`HOLES_ROUGH=1` sits on the worst ground instead of the
        // best.** The flattest column is where this tool started,
        // and it is the wrong seat for the fault it hunts: a crack
        // is where quads of *different lengths* meet, and a meadow
        // is a floor of quads all one size. Measured from the flat
        // seat, turning the greedy merge off changed the count by
        // forty-two pixels in two hundred and ninety thousand --
        // which says nothing about merging and everything about
        // where the camera was sitting.
        //
        // **And the rough seat is not the answer either** -- it was
        // tried: the eye lands inside a hillside, the frame is
        // terrain edge to edge, and the count is a clean nought
        // because there is no sky left to leak. What this tool
        // really counts is sky and the gaps in a leaf canopy, both
        // of which are supposed to be there. It is kept because
        // "did this change make the terrain leakier" is still a
        // question worth asking of it; it is not the instrument for
        // a speck on a seam.
        .min_by_key(|(roughness, x, z, y)| {
            if std::env::var("HOLES_ROUGH").is_ok() {
                (-*roughness, *x, *z, *y)
            } else {
                (*roughness, *x, *z, *y)
            }
        })
        .expect("the chunk has columns");
    let eye = Vec3::new(
        flattest.1 as f32 + 0.5,
        flattest.3 as f32 + 2.6,
        flattest.2 as f32 + 0.5,
    );
    let meshes = terrain_patch(&world, ChunkPos::new(0, 0), radius, textures.face_layers());
    let sky = crate::engine::sky::Sky::new(0.32, 900.0);

    println!(
        "seed {seed} at {:.0},{:.0},{:.0} | {}x{} fov {} | merge = {}",
        eye.x,
        eye.y,
        eye.z,
        size.0,
        size.1,
        settings.fov_degrees,
        crate::engine::mesh::MERGE_COPLANAR_FACES,
    );
    let mut worst = (0usize, 0.0f32, 0.0f32);
    let mut total = 0usize;
    // Fractions of a degree as well as whole ones: a crack is a
    // rounding accident, and two angles a tenth of a degree apart
    // round differently. A sweep in whole degrees would report a
    // clean world by only ever asking lucky questions.
    for yaw_step in 0..24 {
        for pitch in [-14.0f32, -8.0, -4.0, -1.5, 0.0] {
            let yaw = yaw_step as f32 * 15.37;
            let mut camera = Camera::new(eye.as_dvec3(), size.0 as f32 / size.1 as f32);
            camera.yaw = yaw.to_radians();
            camera.pitch = pitch.to_radians();
            camera.fov_y_radians = settings.fov_degrees.to_radians();
            let png = draw_scene(
                device,
                queue,
                &textures,
                &settings,
                &camera,
                &sky,
                &meshes,
                size,
                include_str!("shader.wgsl"),
                None,
                Some(wgpu::Color { r: 1.0, g: 0.0, b: 1.0, a: 1.0 }),
                false,
                1,
            );
            // Above the horizon is open sky and magenta by right.
            // Only holes *inside* the terrain count, so the sky is
            // found and skipped: a magenta pixel is a hole when
            // there is terrain above it in the same column.
            let holes = holes_below_the_skyline(&png);
            total += holes;
            if holes > worst.0 {
                worst = (holes, yaw, pitch);
                png.save(format!("{out}/holes_worst.png")).expect("write png");
            }
        }
    }
    println!(
        "{total} uncovered pixel(s) over 120 views; worst {} at yaw {:.1} pitch {:.1} -> {out}/holes_worst.png",
        worst.0, worst.1, worst.2,
    );
}

/// Magenta pixels that have terrain above them in their own column.
///
/// The clear colour is the whole background, so the open sky is
/// magenta too and counting the frame flat would report a quarter of
/// a million holes in a perfect mesh. A pixel with terrain above it
/// in the same column is inside the world, and a magenta one there
/// is a hole.
fn holes_below_the_skyline(image: &image::RgbaImage) -> usize {
    let (w, h) = image.dimensions();
    let magenta = |x: u32, y: u32| {
        let p = image.get_pixel(x, y).0;
        p[0] > 200 && p[1] < 60 && p[2] > 200
    };
    let mut holes = 0;
    for x in 0..w {
        let mut seen_terrain = false;
        for y in 0..h {
            if !magenta(x, y) {
                seen_terrain = true;
            } else if seen_terrain {
                holes += 1;
            }
        }
    }
    holes
}

/// **A tree, at three distances, and a meadow under it.**
///
/// ```text
/// CANOPY_REPRO_DIR=shots CANOPY_TAG=after cargo test -p primitive_client --lib
///     a_canopy_near_and_far_through_the_real_shader -- --ignored --nocapture
/// ```
///
/// The picture the mip fix has to be judged on. A leaf texture is a
/// mask, its mips are box averages, and the cutout is a hard
/// threshold -- so what a canopy looks like at fifty metres is
/// decided by arithmetic nobody looked at until it was measured
/// (`texture::held_to_coverage`). Near, middle and far in one run,
/// because the fault is a *change* with distance and one frame of a
/// tree cannot show it.
///
/// `CANOPY_TAG` names the run, so a before and an after can sit in
/// one directory and be flicked between.
#[test]
#[ignore = "a tool: needs a GPU; photographs a canopy at three distances"]
fn a_canopy_near_and_far_through_the_real_shader() {
    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("CANOPY_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let tag = std::env::var("CANOPY_TAG").unwrap_or_else(|_| "run".to_string());
    let size = std::env::var("CANOPY_SIZE")
        .ok()
        .and_then(|raw| {
            let (w, h) = raw.split_once(['x', 'X'])?;
            Some((w.trim().parse().ok()?, h.trim().parse().ok()?))
        })
        .unwrap_or((1920u32, 1080u32));
    let seed: u32 = std::env::var("CANOPY_SEED")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(12345);

    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let settings = crate::settings::ClientSettings {
        anisotropy: 4,
        fov_degrees: 70.0,
        ..Default::default()
    };
    let textures = TextureManager::load(device, queue, assets, settings.anisotropy)
        .expect("textures load");

    let world = primitive_shared::worldgen::WorldGen::with_preset(
        seed,
        primitive_shared::worldgen::Preset::Normal,
    );
    let radius = settings.render_distance_chunks;
    let meshes = terrain_patch(&world, ChunkPos::new(0, 0), radius, textures.face_layers());

    // A canopy to point at, found in the generated world rather than
    // typed in: the tree that is here today is a fact about the
    // generator, and a hard-coded one becomes thin air the moment it
    // changes.
    let mut canopy = None;
    'search: for cz in -1..=1 {
        for cx in -1..=1 {
            let chunk = world.generate_chunk(ChunkPos::new(cx, cz));
            for y in (0..primitive_shared::types::CHUNK_SIZE_Y as i32).rev() {
                for z in 0..primitive_shared::types::CHUNK_SIZE_Z as i32 {
                    for x in 0..primitive_shared::types::CHUNK_SIZE_X as i32 {
                        let block = chunk.blocks[primitive_shared::types::Chunk::index(
                            x as usize,
                            y as usize,
                            z as usize,
                        )];
                        if block == primitive_shared::types::BLOCK_LEAVES
                            || block == primitive_shared::types::BLOCK_BIRCH_LEAVES
                        {
                            canopy = Some(Vec3::new(
                                (cx * primitive_shared::types::CHUNK_SIZE_X as i32 + x) as f32
                                    + 0.5,
                                y as f32 + 0.5,
                                (cz * primitive_shared::types::CHUNK_SIZE_Z as i32 + z) as f32
                                    + 0.5,
                            ));
                            break 'search;
                        }
                    }
                }
            }
        }
    }
    let Some(canopy) = canopy else {
        println!("no tree within a chunk of the middle of seed {seed}; nothing to photograph");
        return;
    };
    let sky = crate::engine::sky::Sky::new(0.32, 900.0);
    println!("seed {seed}: canopy at {:.0},{:.0},{:.0}", canopy.x, canopy.y, canopy.z);

    for metres in [7.0f32, 22.0, 55.0] {
        // Along +X, standing on the ground rather than floating at
        // the height of the leaves: a viewpoint in mid-air puts the
        // world's edge under the tree and photographs the end of the
        // patch instead of the canopy.
        let stand = (canopy.x + metres) as i32;
        let ground = world.height_at(stand, canopy.z as i32) as f32 + 1.7;
        let eye = Vec3::new(stand as f32 + 0.5, ground, canopy.z);
        let mut camera = Camera::new(eye.as_dvec3(), size.0 as f32 / size.1 as f32);
        // Looking back along -X: yaw 180 in the convention
        // `Camera::forward` uses, and tilted up at the leaves.
        camera.yaw = std::f32::consts::PI;
        camera.pitch = ((canopy.y - eye.y) / metres).atan();
        camera.fov_y_radians = settings.fov_degrees.to_radians();
        let png = draw_scene(
            device, queue, &textures, &settings, &camera, &sky, &meshes, size,
            include_str!("shader.wgsl"), None, None, false, 1,
        );
        let name = format!("{out}/canopy_{tag}_{:02}m.png", metres as u32);
        png.save(&name).expect("write png");
        println!("  {metres:>5} m -> {name}");
    }
}

/// **The seam between two tiles of one picture.**
///
/// ```text
/// SEAM_REPRO_DIR=shots SEAM_SIZE=1920x1080 cargo test -p primitive_client --lib
///     the_tile_seam_through_the_real_shader -- --ignored --nocapture
/// ```
///
/// The block sampler addresses `Repeat`, because a merged rectangle
/// of sixteen blocks is one quad whose coordinate runs 0..16 and the
/// address mode is the only thing that turns that into sixteen tiles
/// (see `texture::BLOCK_ADDRESS_MODE`). The consequence nobody
/// measured is what a *filter* does at the join: a footprint that
/// straddles a tile boundary averages the picture's last column with
/// its first, and a block texture is not drawn to tile seamlessly,
/// so those two columns are unrelated. That is a line of foreign
/// colour on every block edge -- which is what the player is
/// describing when they say the speckle sits on the seams.
///
/// The control is the fix in its crudest form: the coordinate held
/// half a texel inside its own tile, so no fetch can reach across
/// the join. Both variants are drawn by one process from one mesh,
/// so the difference picture *is* the artefact, with everything it
/// is multiplied into left in place.
#[test]
#[ignore = "a tool: needs a GPU; measures what the tile join costs"]
fn the_tile_seam_through_the_real_shader() {
    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("SEAM_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let size = std::env::var("SEAM_SIZE")
        .ok()
        .and_then(|raw| {
            let (w, h) = raw.split_once(['x', 'X'])?;
            Some((w.trim().parse().ok()?, h.trim().parse().ok()?))
        })
        .unwrap_or((1920u32, 1080u32));
    let seed: u32 = std::env::var("SEAM_SEED")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(12345);
    let anisotropy: u16 = std::env::var("SEAM_ANISO")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(4);

    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let settings = crate::settings::ClientSettings {
        anisotropy,
        fov_degrees: 70.0,
        ..Default::default()
    };
    let textures = TextureManager::load(device, queue, assets, settings.anisotropy)
        .expect("textures load");

    let world = primitive_shared::worldgen::WorldGen::with_preset(
        seed,
        primitive_shared::worldgen::Preset::Normal,
    );
    let radius = settings.render_distance_chunks;
    let flattest = (0..primitive_shared::types::CHUNK_SIZE_X as i32)
        .flat_map(|x| (0..primitive_shared::types::CHUNK_SIZE_Z as i32).map(move |z| (x, z)))
        .map(|(x, z)| {
            let here = world.height_at(x, z);
            let roughness: i32 = (-6..=6)
                .flat_map(|dx| (-6..=6).map(move |dz| (dx, dz)))
                .map(|(dx, dz)| (world.height_at(x + dx, z + dz) - here).abs())
                .sum();
            (roughness, x, z, here)
        })
        .min_by_key(|(roughness, _, _, _)| *roughness)
        .expect("the chunk has columns");
    let eye = Vec3::new(
        flattest.1 as f32 + 0.5,
        flattest.3 as f32 + 2.6,
        flattest.2 as f32 + 0.5,
    );
    let meshes = terrain_patch(&world, ChunkPos::new(0, 0), radius, textures.face_layers());
    let sky = crate::engine::sky::Sky::new(0.32, 900.0);

    let shipped = include_str!("shader.wgsl");
    // Two controls, because there are two sampling paths and they
    // do not cost the same to fix. `crisp` holds the coordinate
    // inside its tile only on the magnified path, which already
    // fetches with explicit gradients and where the clamp is
    // therefore free. `both` does it on the minified path as well,
    // which means paying for `textureSampleGrad` on every pixel of
    // terrain -- the very purchase `sample_block` refused, at about
    // two thirds of the frame. The gap between the two is what that
    // purchase would buy.
    let crisp_only = shipped.replace(
        "    return textureSampleGrad(block_textures, block_sampler, snapped, i32(layer), ddx, ddy);",
        "    let tile_c = floor(uv);\n\
         \x20   let inset_c = 0.5 / resolution;\n\
         \x20   let safe_c = tile_c\n\
         \x20       + clamp(snapped - tile_c, vec2<f32>(inset_c), vec2<f32>(1.0 - inset_c));\n\
         \x20   return textureSampleGrad(block_textures, block_sampler, safe_c, i32(layer), ddx, ddy);",
    );
    assert!(crisp_only != shipped, "the crisp control was not patched");
    let both = crisp_only.replace(
        // `plain_fetch` is the one-line call `sample_block` makes
        // for the minified path; see the note beside it in
        // shader.wgsl for why that fetch is a function.
        "    let plain = plain_fetch(uv, i32(layer));",
        "    let inset_p = select(0.0, 0.5 / resolution, resolution > 0.0);\n\
         \x20   let tile_p = floor(uv);\n\
         \x20   let safe_p = tile_p\n\
         \x20       + clamp(uv - tile_p, vec2<f32>(inset_p), vec2<f32>(1.0 - inset_p));\n\
         \x20   let plain = textureSampleGrad(\n\
         \x20       block_textures, block_sampler, safe_p, i32(layer), dpdx(uv), dpdy(uv));",
    );
    assert!(both != crisp_only, "the minified control was not patched");

    println!(
        "seed {seed} at {:.0},{:.0},{:.0} | {}x{} fov {} aniso {anisotropy}",
        eye.x, eye.y, eye.z, size.0, size.1, settings.fov_degrees,
    );
    // Two seats: level with the ground, which is where a surface is
    // most nearly edge-on and a footprint longest, and steeply down,
    // where the same surface is face-on. If the join is the fault it
    // has to be worse on the first.
    for (name, pitch) in [("level", -2.0f32), ("down", -35.0)] {
        let frame = |source: &str, yaw: f32| {
            let mut camera = Camera::new(eye.as_dvec3(), size.0 as f32 / size.1 as f32);
            camera.yaw = yaw.to_radians();
            camera.pitch = pitch.to_radians();
            camera.fov_y_radians = settings.fov_degrees.to_radians();
            draw_scene(
                device, queue, &textures, &settings, &camera, &sky, &meshes, size, source,
                None, None, false, 1,
            )
        };
        let reference = frame(shipped, 0.0);
        reference
            .save(format!("{out}/seam_{name}_shipped.png"))
            .expect("write png");
        // A twentieth of a degree: what a hand does to a phone that
        // is being held still. Flicker is the difference between
        // two frames, so every variant is asked for two.
        let turned = frame(shipped, 0.05);
        println!(
            "  {name:>5} pitch {pitch:>6}: a 0.05 deg turn moves {:.3} levels per pixel",
            mean_difference(&reference, &turned),
        );
        for (variant, source) in [("crisp", &crisp_only), ("both", &both)] {
            let picture = frame(source, 0.0);
            picture
                .save(format!("{out}/seam_{name}_{variant}.png"))
                .expect("write png");
            let mut diff = image::RgbaImage::new(size.0, size.1);
            let mut over_two = 0usize;
            let mut worst = 0.0f64;
            for (x, y, pixel) in diff.enumerate_pixels_mut() {
                let d = (luma_at(&reference, x, y) - luma_at(&picture, x, y)).abs();
                if d > 2.0 {
                    over_two += 1;
                }
                worst = worst.max(d);
                let v = (d * 12.0).min(255.0) as u8;
                *pixel = image::Rgba([v, v, v, 255]);
            }
            diff.save(format!("{out}/seam_{name}_{variant}_difference.png"))
                .expect("write png");
            let turned_variant = frame(source, 0.05);
            println!(
                "        {variant:>5}: {over_two:>6} pixel(s) differ by more than two levels \
                 ({:.2}% of the frame), worst {worst:>6.1}; the same turn moves {:.3}",
                100.0 * over_two as f64 / (size.0 as f64 * size.1 as f64),
                mean_difference(&picture, &turned_variant),
            );
        }
    }
}

/// Mean absolute luminance change between two whole frames.
fn mean_difference(a: &image::RgbaImage, b: &image::RgbaImage) -> f64 {
    let (w, h) = a.dimensions();
    let mut sum = 0.0;
    for y in 0..h {
        for x in 0..w {
            sum += (luma_at(a, x, y) - luma_at(b, x, y)).abs();
        }
    }
    sum / (w as f64 * h as f64)
}

/// Luminance in 0..255, sRGB as stored. Fine for a *comparison*:
/// both sides of every figure here go through the same curve.
fn luma_at(image: &image::RgbaImage, x: u32, y: u32) -> f64 {
    let p = image.get_pixel(x, y).0;
    0.2126 * p[0] as f64 + 0.7152 * p[1] as f64 + 0.0722 * p[2] as f64
}

/// How far each pixel sits from the average of its four neighbours,
/// averaged over a horizontal band.
///
/// A Laplacian rather than a gradient, and that is the point: a
/// gradient counts every edge in the picture, and a frame of
/// terrain is made of edges. This counts only what is *not*
/// explicable by the pixels around it -- which is the definition of
/// the fault being looked for.
fn banded_grain<const N: usize>(image: &image::RgbaImage) -> [f64; N] {
    let (w, h) = image.dimensions();
    let mut sums = [0.0f64; N];
    let mut counts = [0.0f64; N];
    for y in 1..h - 1 {
        let band = ((y as usize * N) / h as usize).min(N - 1);
        for x in 1..w - 1 {
            let around = (luma_at(image, x - 1, y)
                + luma_at(image, x + 1, y)
                + luma_at(image, x, y - 1)
                + luma_at(image, x, y + 1))
                / 4.0;
            sums[band] += (luma_at(image, x, y) - around).abs();
            counts[band] += 1.0;
        }
    }
    std::array::from_fn(|i| sums[i] / counts[i].max(1.0))
}

/// Mean absolute luminance change between two frames, by band.
fn banded_difference<const N: usize>(
    a: &image::RgbaImage,
    b: &image::RgbaImage,
) -> [f64; N] {
    let (w, h) = a.dimensions();
    let mut sums = [0.0f64; N];
    let mut counts = [0.0f64; N];
    for y in 0..h {
        let band = ((y as usize * N) / h as usize).min(N - 1);
        for x in 0..w {
            sums[band] += (luma_at(a, x, y) - luma_at(b, x, y)).abs();
            counts[band] += 1.0;
        }
    }
    std::array::from_fn(|i| sums[i] / counts[i].max(1.0))
}

/// The menu's own frame: sky, then terrain, at the size the
/// interface is reviewed at.
///
/// A copy of the parts of `GraphicsState::render` this needs rather
/// than a call into it, and the reason is structural: `render`
/// draws into a swapchain image, a swapchain comes from a surface,
/// and a surface comes from a window. A tool that needed a window
/// would be a tool nobody could run from a terminal, which is most
/// of the point of it.
fn draw_menu_backdrop(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    textures: &TextureManager,
    settings: &crate::settings::ClientSettings,
    camera: &Camera,
    meshes: &[(ChunkPos, crate::engine::mesh::MeshBuffers)],
    view_radius: f32,
) -> image::RgbaImage {
    // The same clock the menu sets, so the light and the sky are
    // the ones a player sees.
    let sky = crate::engine::sky::Sky::new(crate::logic::menu_scene::TIME_OF_DAY, 900.0);
    draw_scene(
        device,
        queue,
        textures,
        settings,
        camera,
        &sky,
        meshes,
        (1280, 720),
        include_str!("shader.wgsl"),
        Some(view_radius),
        None,
        false,
        1,
    )
}

thread_local! {
    /// Which cloud layer a tool draws (`engine::clouds`), or `None` for what
    /// the settings' lighting step would draw on a desktop.
    /// `DRAW_SCENE_CLOUDS=flat|volume` says the same from the environment.
    pub(crate) static OFFSCREEN_CLOUDS: std::cell::Cell<Option<crate::engine::clouds::CloudPath>> =
        const { std::cell::Cell::new(None) };
    /// The sky's source, for a tool drawing another sky than this build's:
    /// the "before" of a before-and-after, out of git. `DRAW_SCENE_SKY_FROM=
    /// <file>` says the same from the environment, and is also how a shader
    /// edit is looked at without a rebuild.
    pub(crate) static OFFSCREEN_SKY_SOURCE: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
    /// Set, and the next `draw_scene` on this thread times its passes on the
    /// card's clock: the clouds' march and the first main pass, in
    /// milliseconds, into `OFFSCREEN_PASS_MS`. Where the device has no
    /// timestamps both stay `None`.
    pub(crate) static OFFSCREEN_TIME_PASSES: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    pub(crate) static OFFSCREEN_PASS_MS: std::cell::Cell<(Option<f64>, Option<f64>)> = const { std::cell::Cell::new((None, None)) };
    /// Whether the volume is gathered over frames (`clouds::CloudVolume`),
    /// or `None` for what the game does.
    pub(crate) static OFFSCREEN_CLOUD_GATHER: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
    /// Set, and every `draw_scene` on this thread hands its cloud volume to
    /// the next: a run of draws is a run of frames, the gathered picture
    /// carried from one to the next as the game carries it.
    pub(crate) static OFFSCREEN_CLOUD_KEEP: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    pub(crate) static OFFSCREEN_CLOUD_KEPT: std::cell::RefCell<Vec<crate::engine::clouds::CloudVolume>> =
        const { std::cell::RefCell::new(Vec::new()) };
    /// The march's scale for a tool's draws, or `None` for the game's.
    pub(crate) static OFFSCREEN_CLOUD_SCALE: std::cell::Cell<Option<u32>> = const { std::cell::Cell::new(None) };
}

thread_local! {
    /// `DRAW_SCENE_CUTOUT_PREPASS` for a test, which cannot set the
    /// environment without racing every other test in the binary.
    pub(crate) static CUTOUT_PREPASS_HERE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

thread_local! {
    /// Cells of water over a submerged camera, for a tool photographing the
    /// murk at depth (`Fog::go_deeper`). Nought, the surface, unless set.
    pub(crate) static OFFSCREEN_OVERHEAD: std::cell::Cell<f32> = const { std::cell::Cell::new(0.0) };
}

thread_local! {
    /// Where the frame's render origin stands, for a tool asking what the
    /// picture does while the eye is away from it. `None`, the block under
    /// the eye, unless set -- which is the one place the game's origin is
    /// only on the frame after it moves: the game lets the eye walk
    /// `ORIGIN_STEP` (64) blocks from it first, and a tool that always drew
    /// from under the eye measured the best frame there is and no other
    /// (`litter_repro::litter_while_the_eye_walks_off_the_origin`).
    pub(crate) static OFFSCREEN_ORIGIN: std::cell::Cell<Option<Vec3>> = const { std::cell::Cell::new(None) };
}

thread_local! {
    /// Things drawn in the item format -- a drop on the grass, an arrow, a
    /// stone in the air -- for the next `draw_scene` on this thread, about
    /// the frame's render origin (the block under the eye, or
    /// `OFFSCREEN_ORIGIN`). Taken by the draw, so they are drawn once.
    ///
    /// **A scenario's picture drew none of them**: the chunks and the
    /// animals go down the terrain's pipeline, and everything cut from a
    /// sprite has its own vertex and entry point (`vs_item`), which this tool
    /// never built. So a picture of a thrown stone was a picture of the
    /// field without it. Empty -- every other caller -- builds nothing.
    pub(crate) static OFFSCREEN_ITEMS: std::cell::RefCell<(Vec<crate::engine::item_model::ItemVertex>, Vec<u32>)> =
        const { std::cell::RefCell::new((Vec::new(), Vec::new())) };
}

thread_local! {
    /// Figures in the actor format (`remote_players::ActorVertex`) for the
    /// next `draw_scene` on this thread, about the same origin as
    /// `OFFSCREEN_ITEMS`. Taken by the draw. What a scenario's picture of the
    /// player's own body under the eye goes down (`Scenario::shoot_own_body`):
    /// the game draws it with the actors (`vs_actor`), and this tool had no
    /// such pipeline, so a look back at one's own back was a picture of the
    /// deck with nobody on it.
    pub(crate) static OFFSCREEN_ACTORS: std::cell::RefCell<(Vec<crate::net::remote_players::ActorVertex>, Vec<u32>)> =
        const { std::cell::RefCell::new((Vec::new(), Vec::new())) };
}

thread_local! {
    /// The prints in the ground (`engine::tracks`) for the next `draw_scene`
    /// on this thread, about the same origin as `OFFSCREEN_ITEMS`. Taken by
    /// the draw. A scenario's picture of a trail draws them through the
    /// game's own pipeline (`tracks::pipeline`), plain, as a frame without
    /// shadows does -- this tool has no shadow map.
    /// The height in the world of the water the Full step mirrors in, for
    /// the next `draw_scene` on this thread -- what the frame loop finds
    /// with `reflection::plane_for` and a tool has to say. Taken by the
    /// draw; without it the Full step draws no mirror and its water falls
    /// back to the screen's ray, as the frame does over no water.
    pub(crate) static OFFSCREEN_WATER_PLANE: std::cell::Cell<Option<f32>> = const { std::cell::Cell::new(None) };
    /// The water reflection step the next `draw_scene`s on this thread draw
    /// at, in place of the player's (`opt::water_reflections`): its pictures
    /// and passes. The shader handed in must be compiled for the same step
    /// (`opt::water_step`). Not taken by the draw -- a tool sets it once for
    /// a run of pictures.
    pub(crate) static OFFSCREEN_REFLECTIONS: std::cell::Cell<Option<crate::engine::water::Reflections>> =
        const { std::cell::Cell::new(None) };
}

thread_local! {
    pub(crate) static OFFSCREEN_TRACKS: std::cell::RefCell<(Vec<crate::engine::tracks::TrackVertex>, Vec<u32>)> =
        const { std::cell::RefCell::new((Vec::new(), Vec::new())) };
}

/// The same frame, with the four things a *tool* has to be able to
/// change: how big it is, what hour it is, how far the fog is held
/// back, and -- the one that matters -- **which terrain shader is
/// used**.
///
/// The last of those is what makes a control build possible without
/// a build. Proving that some artefact comes from one term in the
/// shader means rendering the same view with that term switched off,
/// and doing it by editing the file, rebuilding and rendering again
/// compares two runs on two binaries -- which is exactly the
/// comparison that failed three times in the water investigation,
/// because everything else moved too. Here both variants are drawn
/// by one process on one device from one mesh, and the only
/// difference between the two pictures is the source string.
/// **In plain water**, which is what a tool gets when it has no world
/// to ask.
///
/// This function is handed meshes and a camera and no generator, so it
/// cannot know what water its camera is standing in -- and the murk is
/// that water's own colour now (`water::WaterTint::murk`). A tool that
/// puts its eye in a marsh or a glacier lake says which with
/// `draw_scene_in_water`, or it photographs the right surface over the
/// wrong haze.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_scene(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    textures: &TextureManager,
    settings: &crate::settings::ClientSettings,
    camera: &Camera,
    sky: &crate::engine::sky::Sky,
    meshes: &[(ChunkPos, crate::engine::mesh::MeshBuffers)],
    size: (u32, u32),
    chunk_source: &str,
    fog_clamp: Option<f32>,
    backdrop: Option<wgpu::Color>,
    submerged: bool,
    samples: u32,
) -> image::RgbaImage {
    draw_scene_in_water(
        device,
        queue,
        textures,
        settings,
        camera,
        sky,
        meshes,
        size,
        chunk_source,
        fog_clamp,
        backdrop,
        submerged,
        samples,
        crate::engine::water::WaterTint::PLAIN,
    )
}

/// The same, with the water named. See `draw_scene`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_scene_in_water(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    textures: &TextureManager,
    settings: &crate::settings::ClientSettings,
    camera: &Camera,
    sky: &crate::engine::sky::Sky,
    meshes: &[(ChunkPos, crate::engine::mesh::MeshBuffers)],
    (width, height): (u32, u32),
    chunk_source: &str,
    fog_clamp: Option<f32>,
    // `None` draws the sky the way the frame does. `Some(colour)`
    // clears to that colour and leaves the sky pass out, which is
    // how a hole in the terrain is told from a dark texture: the
    // game fills a hole with sky, and sky is a plausible colour
    // for a pixel to be.
    backdrop: Option<wgpu::Color>,
    // Whether the eye is in water. `shade` reads this out of
    // `globals.extra.z` and absorbs red with distance before the fog
    // ever runs, so a submerged seat photographed with it clear is a
    // seat in a lake that behaves like open air -- which is the one
    // thing the underwater code was written to stop looking like.
    submerged: bool,
    // Samples a pixel, as `ClientSettings::msaa` sets it.
    //
    // **One is not the frame the game draws**, and a whole class of
    // fault cannot be photographed at one sample: with several,
    // a pixel on the edge of a face is covered by some of them and
    // not others, the fragment shader still runs at the pixel
    // *centre* -- which is outside the face -- and every plain
    // interpolant is evaluated there by extrapolation. That is the
    // mechanism behind the hairline over a flower's top (see
    // `a_plant_under_multisampling_has_no_hairline_over_its_top`),
    // and this tool could not have found it.
    samples: u32,
    // Which water the eye is in, where it is in one. See `draw_scene`.
    water: crate::engine::water::WaterTint,
) -> image::RgbaImage {
    use wgpu::util::DeviceExt;

    // The fog is the other half of being under water: eighteen
    // blocks of it in the water's own colour, against two hundred
    // and forty in the sky's. Handing `submerged` to the shader and
    // not to the fog would photograph a lake with a dry horizon in
    // it.
    let mut fog = crate::engine::fog::Fog::for_frame(
        settings,
        sky,
        settings.render_distance_chunks,
        true,
        submerged.then_some(water),
    );
    fog.go_deeper(OFFSCREEN_OVERHEAD.with(std::cell::Cell::get));
    if let Some(radius) = fog_clamp {
        fog.clamp_to(radius);
    }

    let origin = OFFSCREEN_ORIGIN.with(std::cell::Cell::get).unwrap_or(Vec3::new(
        (camera.position.x.floor()) as f32,
        (camera.position.y.floor()) as f32,
        (camera.position.z.floor()) as f32,
    ));
    let view_proj = camera.view_proj_about(origin);
    let camera_rel = (camera.position - origin.as_dvec3()).as_vec3();
    let sun = sky.sun_direction();
    let lit = OFFSCREEN_LIT.with(std::cell::Cell::get);
    let (sun_color, fill_color) = if lit {
        (sky.sun_color_for(settings.lighting), sky.fill_color_for(settings.lighting))
    } else {
        (sky.sun_color(), sky.fill_color())
    };

    let mut globals: Globals = bytemuck::Zeroable::zeroed();
    globals.view_proj = view_proj.to_cols_array_2d();
    globals.inv_view_proj = view_proj.inverse().to_cols_array_2d();
    globals.camera_pos = [camera_rel.x, camera_rel.y, camera_rel.z, 0.0];
    globals.sun = [sun.x, sun.y, sun.z, sky.sun_intensity()];
    globals.sun_color = [sun_color.x, sun_color.y, sun_color.z, 1.0];
    globals.fill_color = [fill_color.x, fill_color.y, fill_color.z, 1.0];
    globals.fog_color = [fog.color.x, fog.color.y, fog.color.z, 1.0];
    globals.fog_params = [
        fog.start,
        fog.end,
        settings.ambient_light,
        width as f32 / height as f32,
    ];
    globals.extra = [
        settings.block_light_boost,
        settings.ambient_occlusion,
        if submerged { 1.0 } else { 0.0 },
        1.0,
    ];
    // The resolution only when filtering is on, exactly as the frame
    // hands it over. This used to be the resolution always, so the tool
    // photographed the filtered path at every setting -- and the
    // unfiltered one, which is what a player with anisotropy off sees,
    // could not be photographed at all (see `aniso_repro`).
    globals.texture_params = [
        if settings.anisotropy > 1 { textures.resolution as f32 } else { 0.0 },
        1.0,
        0.0,
        0.0,
    ];
    // The weather as the sky has got to it, and the deck where the wind
    // has carried it, so a tool photographing a storm photographs one.
    globals.sky_params = [
        sky.time_of_day,
        settings.cloudiness,
        0.0,
        sky.overcast(),
    ];
    globals.weather = [sky.rain_arrived(), OFFSCREEN_CURVE.with(std::cell::Cell::get), 0.0, 0.0];
    globals.glow_dir = {
        let mut bearing = glow_dir(sky.sun_direction());
        bearing[1] = sky.cloud_drift().x;
        bearing[3] = sky.cloud_drift().y;
        bearing
    };
    globals.render_origin = [origin.x, origin.y, origin.z, 0.0];
    if lit {
        globals.horizon_glow = fog.glow.to_array();
        globals.sun_haze = fog.haze.to_array();
    }
    // The turf's blades to the settings' line, and a still day unless a
    // tool asked for a wind (`OFFSCREEN_BREEZE`): zeroed, the line was
    // nought and every blade was sunk into the ground before it was
    // drawn.
    globals.breeze = OFFSCREEN_BREEZE
        .with(std::cell::Cell::get)
        .unwrap_or(crate::engine::sway::Breeze::CALM)
        .uniform(settings.grass_reach.fade_line());
    globals.anim = [
        textures.flame_layer() as f32,
        crate::engine::texture::FLAME_FRAMES as f32,
        crate::engine::texture::FLAME_FPS,
        crate::engine::texture::ANIMATED_LAYERS as f32,
    ];

    let globals_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("menu backdrop globals"),
        contents: bytemuck::bytes_of(&globals),
        usage: wgpu::BufferUsages::UNIFORM,
    });
    let globals_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("menu backdrop globals layout"),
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
        label: Some("menu backdrop globals bind"),
        layout: &globals_layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: globals_buffer.as_entire_binding(),
        }],
    });

    let texture_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("menu backdrop texture layout"),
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
        label: Some("menu backdrop texture bind"),
        layout: &texture_layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&textures.texture_view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(&textures.sampler),
            },
        ],
    });

    let cloud_layout = crate::engine::texture::CloudTexture::bind_group_layout(device);
    let cloud_bind = textures.clouds().bind_group(device, &cloud_layout);

    // The pipelines and the attachments are built from the same
    // number, as in `GraphicsState::new`; see `choose_sample_count`
    // for why a mismatch is a validation error rather than a
    // picture.
    let multisample = wgpu::MultisampleState {
        count: samples,
        mask: !0,
        alpha_to_coverage_enabled: false,
    };
    let format = wgpu::TextureFormat::Rgba8UnormSrgb;
    let chunk_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("menu backdrop chunk shader"),
        source: wgpu::ShaderSource::Wgsl(crate::engine::opt::terrain_interpolation(chunk_source.into())),
    });
    let sky_text: String = OFFSCREEN_SKY_SOURCE
        .with(|source| source.borrow().clone())
        .or_else(|| {
            std::env::var("DRAW_SCENE_SKY_FROM")
                .ok()
                .map(|path| std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("DRAW_SCENE_SKY_FROM={path}: {e}")))
        })
        .unwrap_or_else(|| crate::engine::sky::wgsl().to_string());
    // A sky from before the volume has no volume to draw.
    let cloud_path = if sky_text.contains("fn fs_sky_volume(") {
        use crate::engine::clouds::CloudPath;
        OFFSCREEN_CLOUDS
            .with(std::cell::Cell::get)
            .or_else(|| match std::env::var("DRAW_SCENE_CLOUDS").as_deref() {
                Ok("volume") => Some(CloudPath::Volume),
                Ok("flat") => Some(CloudPath::Flat),
                _ => None,
            })
            .unwrap_or_else(|| crate::engine::clouds::default_path(settings.lighting, wgpu::Backend::Vulkan))
    } else {
        crate::engine::clouds::CloudPath::Flat
    };
    let volume_on = cloud_path == crate::engine::clouds::CloudPath::Volume;
    let sky_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("menu backdrop sky shader"),
        // Graded or not with the frame: see `engine::opt::graded`.
        source: wgpu::ShaderSource::Wgsl(crate::engine::opt::graded(if lit {
            settings.lighting.specialise(&sky_text)
        } else {
            sky_text.as_str().into()
        })),
    });

    let chunk_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("menu backdrop chunk layout"),
        bind_group_layouts: &[&globals_layout, &texture_layout],
        push_constant_ranges: &[],
    });
    // **Each stage gets the state the frame gives it, not one
    // compromise for all three.** This closure used to build every
    // stage with `cull_mode: Back` and alpha blending, and both of
    // those are wrong for two of the three passes it stands in for:
    //
    //   * `chunk_pipeline` blends nothing (`BlendState::REPLACE`)
    //     and culls back faces; `cutout_pipeline` blends nothing and
    //     culls **nothing**; `transparent_pipeline` blends, writes
    //     no depth and culls nothing.
    //   * The culling is the one that shows. `transparent_pipeline`
    //     draws with `cull_mode: None` precisely so the underside of
    //     a lake is drawn when the player is swimming under it -- so
    //     a tool that culls back faces photographs a submerged
    //     camera looking at bare sky, which is a frame the game has
    //     never drawn. That was this tool's answer until it was
    //     asked the question.
    let chunk_pipeline = |entry: &str, blend: wgpu::BlendState, cull: Option<wgpu::Face>, write_depth: bool| {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("menu backdrop chunk pipeline"),
            layout: Some(&chunk_layout),
            vertex: wgpu::VertexState {
                module: &chunk_shader,
                entry_point: "vs_main",
                buffers: &[Vertex::layout(), Vertex::instance_layout()],
            },
            fragment: Some(wgpu::FragmentState {
                module: &chunk_shader,
                entry_point: entry,
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(blend),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                strip_index_format: None,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: cull,
                polygon_mode: wgpu::PolygonMode::Fill,
                unclipped_depth: false,
                conservative: false,
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: depth_format(),
                depth_write_enabled: write_depth,
                depth_compare: wgpu::CompareFunction::Less,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample,
            multiview: None,
        })
    };
    let solid_pipeline = chunk_pipeline(
        "fs_solid",
        wgpu::BlendState::REPLACE,
        Some(wgpu::Face::Back),
        true,
    );
    let cutout_pipeline =
        chunk_pipeline("fs_cutout", wgpu::BlendState::REPLACE, None, true);
    // **The water as the frame draws it**: `fs_water` over the water's
    // layout, reading what the step in force mirrors (`engine::reflection`):
    // the sky's picture, the screen's copy and the mirror, each made and
    // taken below exactly as `render` takes them.
    // The step a tool asked for (`OFFSCREEN_REFLECTIONS`), or the player's;
    // the tool hands a shader compiled for it (`opt::water_step`).
    let reflections = OFFSCREEN_REFLECTIONS.with(std::cell::Cell::get).unwrap_or_else(crate::engine::opt::water_reflections);
    let reflection_layout = crate::engine::reflection::layout(device);
    let water_layout =
        crate::engine::reflection::water_pipeline_layout(device, &globals_layout, &texture_layout, &reflection_layout);
    // A shader from before the water had an entry point of its own (a
    // `before` read out of git) is drawn the way it was drawn then.
    let blended_pipeline = if chunk_source.contains("fn fs_water(") {
        crate::engine::reflection::water_pipeline(device, &chunk_shader, &water_layout, format, multisample)
    } else {
        chunk_pipeline("fs_cutout", wgpu::BlendState::ALPHA_BLENDING, None, false)
    };
    // **The shine as the frame draws it** (`engine::shine`), when the shader
    // handed in carries it -- the tool's caller decides, with
    // `shine::specialise`, as it decides the reflection step.
    let shine_pipeline = chunk_source
        .contains("fn fs_shine(")
        .then(|| crate::engine::shine::pipeline(device, &chunk_shader, &water_layout, format, multisample));
    // `DRAW_SCENE_CUTOUT_PREPASS=1` draws the whole cut-out the way
    // `render` draws it inside `opt::cutout_prepass`'s line: its depth,
    // then its colour over it. The picture and the timing below both.
    let prepass = CUTOUT_PREPASS_HERE.with(std::cell::Cell::get)
        || std::env::var("DRAW_SCENE_CUTOUT_PREPASS").is_ok_and(|v| v.trim() == "1");
    let cutout_prepass = CutoutPrepass::new(device, &chunk_shader, &chunk_layout, format, multisample);
    let cutout_pipelines: Vec<&wgpu::RenderPipeline> =
        if prepass { vec![&cutout_prepass.depth, &cutout_prepass.shade] } else { vec![&cutout_pipeline] };

    let sky_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("menu backdrop sky layout"),
        bind_group_layouts: &[&globals_layout, &cloud_layout],
        push_constant_ranges: &[],
    });
    // The volume as the frame draws it (`engine::clouds`): its picture, the
    // march into it, and the sky that lays it over the clear sky.
    // Gathered over frames where the game gathers it, and kept from one
    // draw to the next where a tool asks (`OFFSCREEN_CLOUD_KEEP`): a single
    // draw of a gathered volume is its first frame, the stretch.
    let cloud_layouts = crate::engine::clouds::CloudLayouts::new(device, &globals_layout, &cloud_layout);
    let sky_volume_layout = &cloud_layouts.sky;
    let mut volume = volume_on.then(|| {
        use crate::engine::clouds::CloudVolume;
        let gather = OFFSCREEN_CLOUD_GATHER.with(std::cell::Cell::get).unwrap_or_else(crate::engine::clouds::gathers);
        let scale = OFFSCREEN_CLOUD_SCALE.with(std::cell::Cell::get).unwrap_or_else(|| crate::engine::clouds::scale_for(settings.lighting));
        let kept = OFFSCREEN_CLOUD_KEPT.with(|kept| {
            let mut kept = kept.borrow_mut();
            let at = kept.iter().position(|volume| volume.fits((width, height), gather, scale))?;
            Some(kept.swap_remove(at))
        });
        (
            kept.unwrap_or_else(|| CloudVolume::marched_at(device, &cloud_layouts, (width, height), gather, scale)),
            cloud_layouts.pipelines(device, &sky_shader),
        )
    });
    let sky_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("menu backdrop sky pipeline"),
        layout: Some(if volume_on { sky_volume_layout } else { &sky_layout }),
        vertex: wgpu::VertexState {
            module: &sky_shader,
            entry_point: "vs_sky",
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module: &sky_shader,
            entry_point: if volume_on { "fs_sky_volume" } else { "fs_sky" },
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::REPLACE),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            strip_index_format: None,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: None,
            polygon_mode: wgpu::PolygonMode::Fill,
            unclipped_depth: false,
            conservative: false,
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: depth_format(),
            depth_write_enabled: false,
            depth_compare: wgpu::CompareFunction::LessEqual,
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample,
        multiview: None,
    });

    // One buffer per chunk, and one instance offset each: the same
    // arrangement the frame uses, minus the arena.
    struct Uploaded {
        vertices: wgpu::Buffer,
        indices: wgpu::Buffer,
        instance: wgpu::Buffer,
        solid: u32,
        leaf_end: u32,
        /// As built: `mesh::MeshBuffers::twig_from`.
        twig_from: u32,
        /// Flat distance from the eye to the chunk's middle, squared
        /// -- the figure `render` sorts and thresholds on.
        distance_squared: f32,
        sprite_end: u32,
        /// As built: `mesh::MeshBuffers::leaves_solid`.
        leaves_solid: bool,
        /// As built: `mesh::MeshBuffers::shines`.
        shines: bool,
        total: u32,
    }
    let uploaded: Vec<Uploaded> = meshes
        .iter()
        .filter(|(_, m)| !m.indices.is_empty())
        .map(|(pos, mesh)| Uploaded {
            vertices: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("menu backdrop vertices"),
                contents: bytemuck::cast_slice(&mesh.vertices),
                usage: wgpu::BufferUsages::VERTEX,
            }),
            indices: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("menu backdrop indices"),
                contents: bytemuck::cast_slice(&mesh.indices),
                usage: wgpu::BufferUsages::INDEX,
            }),
            instance: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("menu backdrop instance"),
                contents: bytemuck::cast_slice(&[[
                    (pos.x * primitive_shared::types::CHUNK_SIZE_X as i32) as f32 - origin.x,
                    -origin.y,
                    (pos.z * primitive_shared::types::CHUNK_SIZE_Z as i32) as f32 - origin.z,
                    0.0,
                ]]),
                usage: wgpu::BufferUsages::VERTEX,
            }),
            solid: mesh.solid_index_count,
            leaf_end: mesh.leaf_end,
            twig_from: mesh.twig_from,
            distance_squared: {
                let centre_x = (pos.x as f32 + 0.5) * 16.0;
                let centre_z = (pos.z as f32 + 0.5) * 16.0;
                let dx = centre_x - camera.position.x as f32;
                let dz = centre_z - camera.position.z as f32;
                dx * dx + dz * dz
            },
            sprite_end: mesh.sprite_end,
            leaves_solid: mesh.leaves_solid,
            shines: mesh.shines,
            total: mesh.indices.len() as u32,
        })
        .collect();

    // The item-format things asked for (`OFFSCREEN_ITEMS`), through the
    // frame's own item pipeline: `vs_item`, `fs_cutout` for the transparent
    // corners, no culling for a plate one texel thick -- as `draw_terrain_lit`
    // builds it, and as `GraphicsState::new` does.
    let (item_vertices, item_indices) = OFFSCREEN_ITEMS.with(|items| std::mem::take(&mut *items.borrow_mut()));
    let items = (!item_indices.is_empty()).then(|| {
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("scene item pipeline"),
            layout: Some(&chunk_layout),
            vertex: wgpu::VertexState {
                module: &chunk_shader,
                entry_point: "vs_item",
                buffers: &[crate::engine::item_model::ItemVertex::layout()],
            },
            fragment: Some(wgpu::FragmentState {
                module: &chunk_shader,
                entry_point: "fs_cutout",
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: depth_format(),
                depth_write_enabled: true,
                depth_compare: wgpu::CompareFunction::Less,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample,
            multiview: None,
        });
        let vertices = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("scene item vertices"),
            contents: bytemuck::cast_slice(&item_vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let indices = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("scene item indices"),
            contents: bytemuck::cast_slice(&item_indices),
            usage: wgpu::BufferUsages::INDEX,
        });
        (pipeline, vertices, indices, item_indices.len() as u32)
    });

    // The actor-format figures asked for (`OFFSCREEN_ACTORS`), through the
    // frame's own actor entry points, opaque and culled as the frame draws
    // somebody else.
    let (actor_vertices, actor_indices) = OFFSCREEN_ACTORS.with(|actors| std::mem::take(&mut *actors.borrow_mut()));
    let actors = (!actor_indices.is_empty()).then(|| {
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("scene actor pipeline"),
            layout: Some(&chunk_layout),
            vertex: wgpu::VertexState {
                module: &chunk_shader,
                entry_point: "vs_actor",
                buffers: &[crate::net::remote_players::ActorVertex::layout()],
            },
            fragment: Some(wgpu::FragmentState {
                module: &chunk_shader,
                entry_point: "fs_actor",
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState { cull_mode: Some(wgpu::Face::Back), ..Default::default() },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: depth_format(),
                depth_write_enabled: true,
                depth_compare: wgpu::CompareFunction::Less,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample,
            multiview: None,
        });
        let vertices = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("scene actor vertices"),
            contents: bytemuck::cast_slice(&actor_vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let indices = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("scene actor indices"),
            contents: bytemuck::cast_slice(&actor_indices),
            usage: wgpu::BufferUsages::INDEX,
        });
        (pipeline, vertices, indices, actor_indices.len() as u32)
    });

    let (track_vertices, track_indices) = OFFSCREEN_TRACKS.with(|tracks| std::mem::take(&mut *tracks.borrow_mut()));
    let tracks = (!track_indices.is_empty()).then(|| {
        let pipeline = crate::engine::tracks::pipeline(
            device,
            "scene track pipeline",
            &chunk_layout,
            &chunk_shader,
            "vs_track",
            "fs_track",
            format,
            depth_format(),
            multisample,
        );
        let vertices = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("scene track vertices"),
            contents: bytemuck::cast_slice(&track_vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let indices = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("scene track indices"),
            contents: bytemuck::cast_slice(&track_indices),
            usage: wgpu::BufferUsages::INDEX,
        });
        (pipeline, vertices, indices, track_indices.len() as u32)
    });

    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("menu backdrop target"),
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let depth = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("menu backdrop depth"),
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: samples,
        dimension: wgpu::TextureDimension::D2,
        format: depth_format(),
        usage: crate::engine::reflection::depth_usage(reflections),
        view_formats: &[],
    });
    let target_view = target.create_view(&Default::default());
    let depth_view = depth.create_view(&Default::default());
    // Above one sample the pass draws into a sample buffer and
    // resolves into `target` as it ends, exactly as the frame does
    // (`render`, "main pass"); the readback below never knows.
    let sample_target = (samples > 1).then(|| {
        device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("menu backdrop sample target"),
                size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: samples,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            })
            .create_view(&Default::default())
    });

    // **Solid leaves everywhere, for a tool, without a remesh.** The
    // frame draws leaves solid exactly where the mesh was built solid
    // (`MeshBuffers::leaves_solid`); a tool that wants the same mesh
    // photographed both ways sets the setting to zero instead, and gets
    // the old "leaves off" frame -- solid, with the crowns' insides
    // still in it, which is what "what the cut-out alone changes" means.
    let all_leaves_solid = settings.transparent_leaves_chunks <= 0;

    // Which indices of a chunk go out in which stage: 0 the opaque
    // pipeline, 2 the cut-out one, anything else the blend. One
    // closure for the picture and for `DRAW_SCENE_PASS_TIMING` below,
    // so the two can never be measuring different frames.
    let stage_range = |mesh: &Uploaded, stage: u32| -> std::ops::Range<u32> {
        let leaves_solid = mesh.leaves_solid || all_leaves_solid;
        match stage {
            0 if leaves_solid => 0..mesh.twig_from,
            0 => 0..mesh.solid,
            2 => cutout_range((mesh.solid, mesh.twig_from, mesh.leaf_end, mesh.sprite_end), leaves_solid, true),
            _ => mesh.sprite_end..mesh.total,
        }
    };

    // What the water mirrors, as `render` makes and takes it: the sky's
    // picture before the pass, and at the steps that read the screen the
    // pass broken before the water, the mirror drawn and the world copied.
    let reflection = crate::engine::reflection::Targets::new(
        device,
        crate::engine::reflection::TargetsFor {
            level: reflections,
            format,
            size: (width, height),
            samples,
            depth: Some(&crate::engine::renderer::depth_read_view(&depth)),
            globals_layout: &globals_layout,
            layout: &reflection_layout,
            depth_format: crate::engine::opt::depth_format(),
            mirror: crate::engine::opt::mirror_resolution(),
        },
    );
    let dome_pipeline = reflections
        .takes_the_sky()
        .then(|| crate::engine::reflection::dome_pipeline(device, &sky_shader, &sky_layout, format));
    let mirror_pipelines = reflections
        .draws_the_mirror()
        .then(|| crate::engine::reflection::mirror_pipelines(device, &chunk_shader, &chunk_layout, format));
    let mirror_plane = OFFSCREEN_WATER_PLANE.with(std::cell::Cell::take).filter(|_| !submerged).map(|height| height - origin.y);
    let mirror_globals = mirror_plane.map(|plane| {
        let (view_proj, eye) = crate::engine::reflection::mirror_view_proj(
            camera.view_to_world_about(origin).inverse(),
            camera.fov_y_radians,
            camera.aspect,
            camera.z_near,
            camera.z_far,
            camera_rel,
            plane,
        );
        Globals {
            view_proj: view_proj.to_cols_array_2d(),
            inv_view_proj: view_proj.inverse().to_cols_array_2d(),
            camera_pos: [eye.x, eye.y, eye.z, globals.camera_pos[3]],
            ..globals
        }
    });
    reflection.write(queue, mirror_plane, (width, height), mirror_globals.as_ref().map(bytemuck::bytes_of));
    let before_water = reflection.world_before_the_water().filter(|_| !submerged);
    let mut encoder = device.create_command_encoder(&Default::default());
    if let Some(pipeline) = dome_pipeline.as_ref().filter(|_| !submerged) {
        reflection.take_sky(&mut encoder, pipeline, &globals_bind, &cloud_bind);
    }
    // Four stamps on the card's clock: either side of the march, either
    // side of the first main pass (`OFFSCREEN_TIME_PASSES`).
    let stamps = (OFFSCREEN_TIME_PASSES.with(std::cell::Cell::get)
        && device.features().contains(wgpu::Features::TIMESTAMP_QUERY))
    .then(|| {
        device.create_query_set(&wgpu::QuerySetDescriptor {
            label: Some("draw_scene pass times"),
            ty: wgpu::QueryType::Timestamp,
            count: 4,
        })
    });
    if let Some((volume, pipelines)) = &mut volume {
        volume.march(
            &mut encoder,
            queue,
            pipelines,
            &globals_bind,
            &cloud_bind,
            view_proj,
            stamps.as_ref().map(|set| wgpu::RenderPassTimestampWrites {
                query_set: set,
                beginning_of_pass_write_index: Some(0),
                end_of_pass_write_index: Some(1),
            }),
        );
    }
    {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("menu backdrop pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: match (&sample_target, before_water) {
                    (Some(samples), _) => samples,
                    (None, Some(resolved)) => resolved,
                    (None, None) => &target_view,
                },
                resolve_target: match (&sample_target, before_water) {
                    (Some(_), Some(resolved)) => Some(resolved),
                    (Some(_), None) => Some(&target_view),
                    (None, _) => None,
                },
                ops: wgpu::Operations {
                    // The fog colour, which is what the frame clears
                    // to: terrain fades into exactly what is behind
                    // it. See `FrameParams::fog_color`.
                    load: wgpu::LoadOp::Clear(backdrop.unwrap_or_else(|| {
                        let clear = crate::engine::grade::grade(fog.color);
                        wgpu::Color {
                            r: clear.x as f64,
                            g: clear.y as f64,
                            b: clear.z as f64,
                            a: 1.0,
                        }
                    })),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &depth_view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: stamps.as_ref().map(|set| wgpu::RenderPassTimestampWrites {
                query_set: set,
                beginning_of_pass_write_index: Some(2),
                end_of_pass_write_index: Some(3),
            }),
            occlusion_query_set: None,
        });

        // Opaque, then the sky into what it did not cover, then the
        // cut-out and blended ranges over both -- the frame's own
        // order, and it matters: water has to composite over sky.
        for stage in 0..4 {
            // The break before the water, as `render` makes it.
            if let (3, Some(_)) = (stage, before_water) {
                drop(pass);
                if let (Some(_), Some((solid, cutout))) = (mirror_plane, &mirror_pipelines) {
                    if let Some(mut mirror) = reflection.mirror_pass(&mut encoder) {
                        mirror.set_bind_group(0, &reflection.mirror_globals_bind, &[]);
                        mirror.set_bind_group(1, &texture_bind, &[]);
                        for (pipeline, stage) in [(solid, 0), (cutout, 2)] {
                            mirror.set_pipeline(pipeline);
                            for mesh in &uploaded {
                                let range = stage_range(mesh, stage);
                                if range.is_empty() {
                                    continue;
                                }
                                mirror.set_vertex_buffer(0, mesh.vertices.slice(..));
                                mirror.set_vertex_buffer(1, mesh.instance.slice(..));
                                mirror.set_index_buffer(mesh.indices.slice(..), wgpu::IndexFormat::Uint32);
                                mirror.draw_indexed(range, 0, 0..1);
                            }
                        }
                    }
                }
                reflection.copy_scene(&mut encoder, &globals_bind, &target_view);
                pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("menu backdrop water pass"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: sample_target.as_ref().unwrap_or(&target_view),
                        resolve_target: sample_target.as_ref().map(|_| &target_view),
                        ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                    })],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: &depth_view,
                        depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }),
                        stencil_ops: None,
                    }),
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });
                // The shine, straight after the copy and before the water,
                // as `render` draws it.
                if let Some(shine) = &shine_pipeline {
                    pass.set_pipeline(shine);
                    pass.set_bind_group(0, &globals_bind, &[]);
                    pass.set_bind_group(1, &texture_bind, &[]);
                    pass.set_bind_group(2, &reflection.bind_group, &[]);
                    let reach = crate::engine::shine::REACH * crate::engine::shine::REACH;
                    for mesh in uploaded.iter().filter(|mesh| mesh.shines && mesh.distance_squared <= reach) {
                        // The solid range and the cut-out one, where ice is.
                        let range = 0..mesh.leaf_end;
                        if range.is_empty() {
                            continue;
                        }
                        pass.set_vertex_buffer(0, mesh.vertices.slice(..));
                        pass.set_vertex_buffer(1, mesh.instance.slice(..));
                        pass.set_index_buffer(mesh.indices.slice(..), wgpu::IndexFormat::Uint32);
                        pass.draw_indexed(range, 0, 0..1);
                    }
                }
            }
            if stage == 1 {
                if backdrop.is_some() {
                    continue;
                }
                pass.set_pipeline(&sky_pipeline);
                pass.set_bind_group(0, &globals_bind, &[]);
                pass.set_bind_group(1, &cloud_bind, &[]);
                if let Some((volume, _)) = &volume {
                    pass.set_bind_group(2, volume.bind_group(), &[]);
                }
                pass.draw(0..3, 0..1);
                continue;
            }
            // The items, over the opaque world and the sky and under the
            // water, as the frame orders them.
            if stage == 2 {
                for (pipeline, vertices, indices, count) in items.iter().chain(actors.iter()) {
                    pass.set_pipeline(pipeline);
                    pass.set_bind_group(0, &globals_bind, &[]);
                    pass.set_bind_group(1, &texture_bind, &[]);
                    pass.set_vertex_buffer(0, vertices.slice(..));
                    pass.set_index_buffer(indices.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..*count, 0, 0..1);
                }
            }
            // The prints, over everything that writes depth and under the
            // water, where the frame draws them.
            if stage == 3 {
                if let Some((pipeline, vertices, indices, count)) = &tracks {
                    pass.set_pipeline(pipeline);
                    pass.set_bind_group(0, &globals_bind, &[]);
                    pass.set_bind_group(1, &texture_bind, &[]);
                    pass.set_vertex_buffer(0, vertices.slice(..));
                    pass.set_index_buffer(indices.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..*count, 0, 0..1);
                }
            }
            let pipelines: Vec<&wgpu::RenderPipeline> = match stage {
                0 => vec![&solid_pipeline],
                2 => cutout_pipelines.clone(),
                _ => vec![&blended_pipeline],
            };
            for pipeline in pipelines {
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &globals_bind, &[]);
            pass.set_bind_group(1, &texture_bind, &[]);
            if stage == 3 {
                pass.set_bind_group(2, &reflection.bind_group, &[]);
            }
            // **Near to far for everything that writes depth, far
            // to near for the blend.** With blending the draw order
            // *is* the composite order, and `render` walks its
            // sorted list backwards for exactly this pass -- two
            // ponds at different distances come out wrong if the
            // near one is blended in first. This tool used to walk
            // the caller's list in whatever order it arrived, which
            // for a patch built by a scan is north-west to
            // south-east and has nothing to do with the camera.
            let mut order: Vec<&Uploaded> = uploaded.iter().collect();
            order.sort_by(|a, b| a.distance_squared.total_cmp(&b.distance_squared));
            if stage == 3 {
                order.reverse();
            }
            for mesh in order {
                // **Leaves built solid are drawn solid, and a tool
                // that forgot it would lie.** `render` sends a chunk
                // meshed past the see-through canopy line through the
                // opaque pipeline; anything measured about leaves has
                // to be measured on the same rule, or it is measured
                // on a frame the game never draws.
                let range = stage_range(mesh, stage);
                if range.is_empty() {
                    continue;
                }
                pass.set_vertex_buffer(0, mesh.vertices.slice(..));
                pass.set_vertex_buffer(1, mesh.instance.slice(..));
                pass.set_index_buffer(mesh.indices.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(range, 0, 0..1);
            }
            }
        }
    }

    // The pass times, read straight back: the stamps are resolved into a
    // buffer in this encoder's tail, and the frame is waited for below
    // anyway.
    if let Some(set) = &stamps {
        let resolve = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("draw_scene stamps"),
            size: 512,
            usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let read = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("draw_scene stamps read"),
            size: 512,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        // Only the stamps that were written -- a query never written is
        // undefined to resolve -- each pair at its own 256 bytes, the
        // alignment a resolve wants.
        if volume.is_some() {
            encoder.resolve_query_set(set, 0..2, &resolve, 0);
        }
        encoder.resolve_query_set(set, 2..4, &resolve, 256);
        encoder.copy_buffer_to_buffer(&resolve, 0, &read, 0, 512);
        queue.submit(std::iter::once(std::mem::replace(&mut encoder, device.create_command_encoder(&Default::default())).finish()));
        read.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        device.poll(wgpu::Maintain::Wait);
        let ticks: Vec<u64> = bytemuck::cast_slice(&read.slice(..).get_mapped_range()).to_vec();
        let period = f64::from(queue.get_timestamp_period()) / 1.0e6;
        let span = |a: usize, b: usize| (ticks[b] > ticks[a]).then(|| (ticks[b] - ticks[a]) as f64 * period);
        OFFSCREEN_PASS_MS.with(|out| out.set((volume.as_ref().and_then(|_| span(0, 1)), span(32, 33))));
    }
    if OFFSCREEN_CLOUD_KEEP.with(std::cell::Cell::get) {
        if let Some((kept, _)) = volume.take() {
            OFFSCREEN_CLOUD_KEPT.with(|slot| slot.borrow_mut().push(kept));
        }
    }

    // **What the water's reflection costs, stage by stage, on this frame.**
    //
    // `DRAW_SCENE_REFLECTION_TIMING=<repeats>` times, each in an encoder of
    // its own submitted and waited for, as the pass timing below does: the
    // sky's picture, the mirrored world, the copy of the screen, the break
    // itself (a pass that loads and stores the frame's colour and depth and
    // draws nothing, which is what breaking the main pass adds), the water
    // drawn over the finished world, and an empty submit -- the floor every
    // other number stands on. Medians and bests in milliseconds, after as
    // many rounds again unmeasured. The frame
    // is left as drawn: the water stage draws over a copy of it.
    if let Some(repeats) = std::env::var("DRAW_SCENE_REFLECTION_TIMING")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .filter(|n| *n > 0)
    {
        queue.submit(std::iter::once(std::mem::replace(&mut encoder, device.create_command_encoder(&Default::default())).finish()));
        device.poll(wgpu::Maintain::Wait);
        let mut order: Vec<&Uploaded> = uploaded.iter().collect();
        order.sort_by(|a, b| b.distance_squared.total_cmp(&a.distance_squared));
        let scratch = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("reflection timing scratch"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let scratch_view = scratch.create_view(&Default::default());
        let time = |record: &dyn Fn(&mut wgpu::CommandEncoder)| -> (f64, f64) {
            let mut times = Vec::with_capacity(repeats);
            // As many again unmeasured first: a card that has been idle
            // clocks down, and the first dozen of anything are its waking.
            for round in 0..repeats * 2 {
                let mut encoder = device.create_command_encoder(&Default::default());
                record(&mut encoder);
                let started = std::time::Instant::now();
                queue.submit(std::iter::once(encoder.finish()));
                device.poll(wgpu::Maintain::Wait);
                if round >= repeats {
                    times.push(started.elapsed().as_secs_f64() * 1000.0);
                }
            }
            times.sort_by(|a, b| a.total_cmp(b));
            (times[0], times[times.len() / 2])
        };
        let empty = time(&|_| {});
        let dome = dome_pipeline.as_ref().map(|pipeline| time(&|encoder| reflection.take_sky(encoder, pipeline, &globals_bind, &cloud_bind)));
        let mirror = mirror_pipelines.as_ref().filter(|_| mirror_plane.is_some()).map(|(solid, cutout)| {
            time(&|encoder| {
                if let Some(mut mirror) = reflection.mirror_pass(encoder) {
                    mirror.set_bind_group(0, &reflection.mirror_globals_bind, &[]);
                    mirror.set_bind_group(1, &texture_bind, &[]);
                    for (pipeline, stage) in [(solid, 0), (cutout, 2)] {
                        mirror.set_pipeline(pipeline);
                        for mesh in &uploaded {
                            let range = stage_range(mesh, stage);
                            if !range.is_empty() {
                                mirror.set_vertex_buffer(0, mesh.vertices.slice(..));
                                mirror.set_vertex_buffer(1, mesh.instance.slice(..));
                                mirror.set_index_buffer(mesh.indices.slice(..), wgpu::IndexFormat::Uint32);
                                mirror.draw_indexed(range, 0, 0..1);
                            }
                        }
                    }
                }
            })
        });
        let copy = before_water.map(|_| time(&|encoder| reflection.copy_scene(encoder, &globals_bind, &scratch_view)));
        let break_cost = before_water.map(|_| {
            time(&|encoder| {
                let _pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("reflection timing break"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: sample_target.as_ref().unwrap_or(&target_view),
                        resolve_target: sample_target.as_ref().map(|_| &target_view),
                        ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                    })],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: &depth_view,
                        depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }),
                        stencil_ops: None,
                    }),
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });
            })
        });
        let water = time(&|encoder| {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("reflection timing water"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: sample_target.as_ref().unwrap_or(&target_view),
                    resolve_target: sample_target.as_ref().map(|_| &target_view),
                    ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &depth_view,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&blended_pipeline);
            pass.set_bind_group(0, &globals_bind, &[]);
            pass.set_bind_group(1, &texture_bind, &[]);
            pass.set_bind_group(2, &reflection.bind_group, &[]);
            for mesh in &order {
                let range = stage_range(mesh, 3);
                if !range.is_empty() {
                    pass.set_vertex_buffer(0, mesh.vertices.slice(..));
                    pass.set_vertex_buffer(1, mesh.instance.slice(..));
                    pass.set_index_buffer(mesh.indices.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(range, 0, 0..1);
                }
            }
        });
        let show = |name: &str, at: Option<(f64, f64)>| match at {
            Some((best, median)) => format!("{name} {median:.3} ({best:.3} best)"),
            None => format!("{name} -"),
        };
        println!(
            "[reflection timing] {reflections:?} at {width}x{height}x{samples}: {}; {}; {}; {}; {}; {} -- ms, median of {repeats}",
            show("empty submit", Some(empty)),
            show("sky picture", dome),
            show("mirror", mirror),
            show("copy", copy),
            show("break", break_cost),
            show("water", Some(water)),
        );
    }

    // **What the opaque and the cut-out pass each cost, on this frame.**
    //
    // `DRAW_SCENE_PASS_TIMING=<repeats>` draws the opaque stage and
    // then the cut-out stage over it, each in an encoder of its own
    // submitted and waited for, and prints the median wall time of
    // each alongside the triangles it sent. Waiting on the device is
    // what makes a wall clock a GPU clock here: nothing else is queued.
    // No sky and no blend: those do not move when leaves change pass,
    // and leaving them out keeps the two numbers about what does.
    if let Some(repeats) = std::env::var("DRAW_SCENE_PASS_TIMING")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .filter(|n| *n > 0)
    {
        let mut order: Vec<&Uploaded> = uploaded.iter().collect();
        order.sort_by(|a, b| a.distance_squared.total_cmp(&b.distance_squared));
        let mut times = [Vec::new(), Vec::new()];
        let mut triangles = [0u32; 2];
        // **How many fragments the cut-out shades a pixel**, where the
        // adapter can say: a pipeline-statistics query round the cut-out
        // stage counts fragment shader invocations, which is the
        // overdraw the discard makes -- every layer of leaf the depth
        // test let through because the nearer one had not been drawn yet.
        let statistics = device.features().contains(wgpu::Features::PIPELINE_STATISTICS_QUERY).then(|| {
            let set = device.create_query_set(&wgpu::QuerySetDescriptor {
                label: Some("cut-out fragments"),
                ty: wgpu::QueryType::PipelineStatistics(wgpu::PipelineStatisticsTypes::FRAGMENT_SHADER_INVOCATIONS),
                count: 2,
            });
            let resolve = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("cut-out fragments resolve"),
                size: 16,
                usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            });
            let read = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("cut-out fragments read"),
                size: 16,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            (set, resolve, read)
        });
        let mut fragments: Option<[u64; 2]> = None;
        for round in 0..repeats {
            for (slot, stage) in [0u32, 2].into_iter().enumerate() {
                let load_colour = if stage == 0 {
                    wgpu::LoadOp::Clear(wgpu::Color::BLACK)
                } else {
                    wgpu::LoadOp::Load
                };
                let load_depth = if stage == 0 { wgpu::LoadOp::Clear(1.0) } else { wgpu::LoadOp::Load };
                let mut encoder = device.create_command_encoder(&Default::default());
                triangles[slot] = 0;
                {
                    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("pass timing"),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: sample_target.as_ref().unwrap_or(&target_view),
                            resolve_target: sample_target.as_ref().map(|_| &target_view),
                            ops: wgpu::Operations { load: load_colour, store: wgpu::StoreOp::Store },
                        })],
                        depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                            view: &depth_view,
                            depth_ops: Some(wgpu::Operations { load: load_depth, store: wgpu::StoreOp::Store }),
                            stencil_ops: None,
                        }),
                        timestamp_writes: None,
                        occlusion_query_set: None,
                    });
                    let counted = stage == 2 && round == 0;
                    let pipelines: Vec<&wgpu::RenderPipeline> =
                        if stage == 0 { vec![&solid_pipeline] } else { cutout_pipelines.clone() };
                    for (index, pipeline) in pipelines.into_iter().enumerate() {
                        if let (true, Some((set, _, _))) = (counted, &statistics) {
                            pass.begin_pipeline_statistics_query(set, index as u32);
                        }
                        pass.set_pipeline(pipeline);
                        pass.set_bind_group(0, &globals_bind, &[]);
                        pass.set_bind_group(1, &texture_bind, &[]);
                        for &mesh in &order {
                            let range = stage_range(mesh, stage);
                            if range.is_empty() {
                                continue;
                            }
                            triangles[slot] += (range.end - range.start) / 3;
                            pass.set_vertex_buffer(0, mesh.vertices.slice(..));
                            pass.set_vertex_buffer(1, mesh.instance.slice(..));
                            pass.set_index_buffer(mesh.indices.slice(..), wgpu::IndexFormat::Uint32);
                            pass.draw_indexed(range, 0, 0..1);
                        }
                        if let (true, Some(_)) = (counted, &statistics) {
                            pass.end_pipeline_statistics_query();
                        }
                    }
                }
                if let (true, Some((set, resolve, read))) = (stage == 2 && round == 0, &statistics) {
                    let used = if prepass { 2 } else { 1 };
                    encoder.resolve_query_set(set, 0..used, resolve, 0);
                    encoder.copy_buffer_to_buffer(resolve, 0, read, 0, 8 * u64::from(used));
                }
                let started = std::time::Instant::now();
                queue.submit(std::iter::once(encoder.finish()));
                device.poll(wgpu::Maintain::Wait);
                times[slot].push(started.elapsed().as_secs_f64() * 1000.0);
                if let (true, Some((_, _, read))) = (stage == 2 && round == 0, &statistics) {
                    let slice = read.slice(..);
                    slice.map_async(wgpu::MapMode::Read, |_| {});
                    device.poll(wgpu::Maintain::Wait);
                    let bytes = slice.get_mapped_range();
                    let word = |at: usize| u64::from_le_bytes(bytes[at..at + 8].try_into().expect("eight bytes"));
                    fragments = Some([word(0), if prepass { word(8) } else { 0 }]);
                    drop(bytes);
                    read.unmap();
                }
            }
        }
        if let Some([first, second]) = fragments {
            let pixels = f64::from(width * height);
            if prepass {
                println!(
                    "[overdraw] cut-out with its depth prepass: {first} depth fragments ({:.2} a pixel),                          {second} shaded ({:.2} a pixel)",
                    first as f64 / pixels,
                    second as f64 / pixels,
                );
            } else {
                println!("[overdraw] cut-out: {first} fragments shaded, {:.2} a pixel of the frame", first as f64 / pixels);
            }
        }
        // Best and median: on a machine doing anything else the best is
        // the one number another process could not have added to.
        let best_and_median = |v: &mut Vec<f64>| {
            v.sort_by(|a, b| a.total_cmp(b));
            (v[0], v[v.len() / 2])
        };
        let [mut solid, mut cutout] = times;
        let (solid_best, solid_median) = best_and_median(&mut solid);
        let (cutout_best, cutout_median) = best_and_median(&mut cutout);
        println!(
            "[pass timing] opaque {solid_best:.3} ms best, {solid_median:.3} median, {} triangles;                  cut-out {cutout_best:.3} ms best, {cutout_median:.3} median, {} triangles ({repeats} repeats)",
            triangles[0], triangles[1],
        );
    }

    let bytes_per_row = width * 4;
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("menu backdrop readback"),
        size: (bytes_per_row * height) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    encoder.copy_texture_to_buffer(
        wgpu::ImageCopyTexture {
            texture: &target,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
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
    queue.submit(std::iter::once(encoder.finish()));

    let slice = readback.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |result| {
        let _ = tx.send(result);
    });
    device.poll(wgpu::Maintain::Wait);
    rx.recv().expect("map never completed").expect("map failed");
    let data = slice.get_mapped_range().to_vec();
    readback.unmap();
    image::RgbaImage::from_raw(width, height, data).expect("buffer is the right size")
}




/// **What the canopy loses when its leaves stop being cut out.**
///
/// ```text
/// LEAF_REPRO_DIR=shots cargo test -p primitive_client --lib
///     what_a_canopy_loses_when_it_stops_being_cut_out -- --ignored --nocapture
/// ```
///
/// `render` stops cutting leaves out past the see-through canopy line
/// (`lod::leaves_see_through_at`; a hidden 0.45 of the view distance
/// when this was written) and sends those chunks through `fs_solid`
/// instead, in the same draw as the terrain under them. The reason is early-Z and it is a
/// good one; the claim attached to it is that **nothing changes on
/// screen**, because the mip chain has already averaged the holes
/// away and `bleed_into_transparency` has filled them with the
/// colour the filter was returning anyway.
///
/// That is a claim about a picture, so here is the picture. The same
/// wood from the same seat, once with the cutout and once without,
/// one process and one mesh -- which is the only comparison that
/// answers it, because a canopy photographed on two runs differs by
/// the weather.
#[test]
#[ignore = "a tool: needs a GPU; measures the distant-canopy switch"]
fn what_a_canopy_loses_when_it_stops_being_cut_out() {
    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("LEAF_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let settings = crate::settings::ClientSettings {
        anisotropy: 16,
        fov_degrees: 95.0,
        ..Default::default()
    };
    let textures = TextureManager::load(device, queue, assets, settings.anisotropy)
        .expect("textures load");
    let world = primitive_shared::worldgen::WorldGen::with_preset(
        12345,
        primitive_shared::worldgen::Preset::Normal,
    );
    let radius = settings.render_distance_chunks;
    let meshes = terrain_patch(&world, ChunkPos::new(0, 0), radius, textures.face_layers());
    let sky = crate::engine::sky::Sky::new(0.32, 900.0);
    let size = (1280u32, 720u32);

    let eye = Vec3::new(
        0.5,
        world.height_at(0, 16) as f32 + 1.7,
        16.5,
    );
    let mut camera = Camera::new(eye.as_dvec3(), size.0 as f32 / size.1 as f32);
    // Along +X, level: the horizon is where the far canopies are,
    // and the far canopies are the ones the switch reaches.
    camera.yaw = 0.0;
    camera.pitch = 0.0;
    camera.fov_y_radians = settings.fov_degrees.to_radians();

    let mut differing = 0usize;
    let mut worst = 0u8;
    let mut amplified = image::RgbaImage::new(size.0, size.1);
    let cut = draw_scene(
        device, queue, &textures, &settings, &camera, &sky, &meshes, size,
        include_str!("shader.wgsl"), None, None, false, 1,
    );
    let solid = draw_scene(
        device,
        queue,
        &textures,
        &crate::settings::ClientSettings { transparent_leaves_chunks: 0, ..settings.clone() },
        &camera,
        &sky,
        &meshes,
        size,
        include_str!("shader.wgsl"),
        None,
        None,
        false,
        1,
    );
    for (x, y, pixel) in amplified.enumerate_pixels_mut() {
        let a = cut.get_pixel(x, y).0;
        let b = solid.get_pixel(x, y).0;
        let gap = (0..3).map(|c| a[c].abs_diff(b[c])).max().unwrap_or(0);
        worst = worst.max(gap);
        if gap > 0 {
            differing += 1;
        }
        let shown = (gap as u32 * 4).min(255) as u8;
        *pixel = image::Rgba([shown, shown, shown, 255]);
    }
    cut.save(format!("{out}/leaves_cut_out.png")).expect("write png");
    solid.save(format!("{out}/leaves_drawn_solid.png")).expect("write png");
    amplified
        .save(format!("{out}/leaves_difference.png"))
        .expect("write png");
    println!(
        "  {differing} pixels of {} differ, worst {worst} levels of 255",
        size.0 * size.1
    );
}

/// **What the blended pass costs by not sorting its own quads.**
///
/// ```text
/// WATER_REPRO_DIR=shots cargo test -p primitive_client --lib
///     what_the_water_costs_by_being_drawn_in_emission_order -- --ignored --nocapture
/// ```
///
/// `render` sorts the *chunks* far to near for this pass, and stops
/// there: inside one chunk the water is drawn in the order the
/// mesher emitted it, which is a scan through the cells and has
/// nothing to do with where the camera is. With blending the draw
/// order is the composite order, so the claim that this does not
/// matter is a claim that wants measuring rather than asserting.
///
/// So: the same scene twice, one process, one device, one mesh. The
/// only difference is that the second run re-sorts each chunk's
/// blended range quad by quad, back to front, from this camera --
/// which is the answer a correct sort would give. What is printed is
/// how far apart the two pictures are; the difference image is
/// amplified twenty times, because a compositing error between two
/// sheets of the same water is a few levels and invisible at unit
/// gain.
#[test]
#[ignore = "a tool: needs a GPU; measures the unsorted blended pass against a sorted one"]
fn what_the_water_costs_by_being_drawn_in_emission_order() {
    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("WATER_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let settings = crate::settings::ClientSettings {
        anisotropy: 16,
        fov_degrees: 95.0,
        ..Default::default()
    };
    let textures = TextureManager::load(device, queue, assets, settings.anisotropy)
        .expect("textures load");
    let meshes = water_world(textures.face_layers());
    let sky = crate::engine::sky::Sky::new(0.32, 900.0);
    let size = (1280u32, 720u32);

    for (name, eye, yaw, pitch, submerged) in [
        ("fall", Vec3::new(24.5, 11.0, 38.5), 0.0f32, -6.0f32, false),
        ("fall_across", Vec3::new(34.5, 11.0, 20.5), 90.0, -4.0, false),
        ("under_up", Vec3::new(40.5, 5.5, 38.5), 0.0, 55.0, true),
    ] {
        let mut camera = Camera::new(eye.as_dvec3(), size.0 as f32 / size.1 as f32);
        camera.yaw = yaw.to_radians();
        camera.pitch = pitch.to_radians();
        camera.fov_y_radians = settings.fov_degrees.to_radians();

        // Back to front, quad by quad, from this seat. A quad is six
        // indices pushed together by `build_mesh`, so the grouping
        // is the emission and not a guess about it.
        //
        // A second build rather than a copy of the first: the mesh
        // buffers are pooled and deliberately not `Clone` -- a chunk
        // is supposed to cost no allocation, and a tool is no reason
        // to hand the rest of the codebase a way of breaking that.
        let mut sorted = water_world(textures.face_layers());
        for (pos, mesh) in sorted.iter_mut() {
            let offset = Vec3::new(
                (pos.x * primitive_shared::types::CHUNK_SIZE_X as i32) as f32,
                0.0,
                (pos.z * primitive_shared::types::CHUNK_SIZE_Z as i32) as f32,
            );
            let start = mesh.sprite_end as usize;
            let vertices = &mesh.vertices;
            let depth = |quad: &&[u32]| {
                let centre: Vec3 = quad
                    .iter()
                    .map(|&i| Vec3::from_array(vertices[i as usize].position))
                    .sum::<Vec3>()
                    / quad.len() as f32;
                (centre + offset - camera.position.as_vec3()).length_squared()
            };
            let mut quads: Vec<&[u32]> = mesh.indices[start..].chunks_exact(6).collect();
            quads.sort_by(|a, b| depth(b).total_cmp(&depth(a)));
            let reordered: Vec<u32> = quads.concat();
            mesh.indices.truncate(start);
            mesh.indices.extend_from_slice(&reordered);
        }

        let shipped = draw_scene(
            device, queue, &textures, &settings, &camera, &sky, &meshes, size,
            include_str!("shader.wgsl"), None, None, submerged, 1,
        );
        let fixed = draw_scene(
            device, queue, &textures, &settings, &camera, &sky, &sorted, size,
            include_str!("shader.wgsl"), None, None, submerged, 1,
        );
        let mut worst = 0u8;
        let mut differing = 0usize;
        let mut amplified = image::RgbaImage::new(size.0, size.1);
        for (x, y, pixel) in amplified.enumerate_pixels_mut() {
            let a = shipped.get_pixel(x, y).0;
            let b = fixed.get_pixel(x, y).0;
            let gap = (0..3)
                .map(|c| a[c].abs_diff(b[c]))
                .max()
                .unwrap_or(0);
            worst = worst.max(gap);
            if gap > 0 {
                differing += 1;
            }
            let shown = (gap as u32 * 20).min(255) as u8;
            *pixel = image::Rgba([shown, shown, shown, 255]);
        }
        shipped
            .save(format!("{out}/sort_{name}_shipped.png"))
            .expect("write png");
        fixed
            .save(format!("{out}/sort_{name}_sorted.png"))
            .expect("write png");
        amplified
            .save(format!("{out}/sort_{name}_difference.png"))
            .expect("write png");
        println!(
            "  {name:>12}: {differing} pixels differ, worst {worst} levels of 255"
        );
    }
}

/// **The view model through its own pipeline**, which is the only
/// place the flame on a lit torch can be judged.
///
/// ```text
/// HAND_REPRO_DIR=shots cargo test -p primitive_client --lib
///     the_hand_through_the_real_pipeline -- --ignored --nocapture
/// ```
///
/// `ui::snapshot::hand_pose` draws the grip and is a painter: no
/// depth buffer, no back-face culling, and -- the part that matters
/// here -- it calls `ItemModel::append_transformed` directly and so
/// never builds the flame quad at all. Every question about the fire
/// is a question about depth (does it fight the plate it lies on?)
/// and about the cutout (does the alpha come out as a black rim?),
/// and a painter can answer neither.
///
/// So: `Hand::build_into`, the real `vs_held` and `fs_held` from
/// shader.wgsl, the real blend, depth and cull state, and the same
/// narrowed depth range the frame draws the hand into. A swing is
/// photographed frame by frame because z-fighting is a thing that
/// happens at *one* angle: a still of the rest pose proves nothing
/// about the blow.
#[test]
#[ignore = "a tool: needs a GPU; photographs the view model through the hand pipeline"]
fn the_hand_through_the_real_pipeline() {
    use wgpu::util::DeviceExt;

    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let out = std::env::var("HAND_REPRO_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&out).expect("output directory");
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, 16).expect("textures load");
    let layers = textures.face_layers();

    const WIDTH: u32 = 960;
    const HEIGHT: u32 = 540;
    let format = wgpu::TextureFormat::Rgba8UnormSrgb;

    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("repro hand shader"),
        // At a step past Simple, so the picture is the light a player who
        // chose the colour sees; the entry points are the same at every
        // step.
        source: wgpu::ShaderSource::Wgsl(
            crate::engine::lighting::Quality::Balanced.specialise(include_str!("shader.wgsl")),
        ),
    });
    let globals_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("repro hand globals layout"),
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
    let texture_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("repro hand texture layout"),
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
    // The **UI** sampler, which is what `render` binds for this
    // pass: always nearest, no mip. A view model bound to the
    // terrain's filtered sampler is a different picture at every
    // frame of the swing.
    let texture_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("repro hand texture bind"),
        layout: &texture_layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&textures.texture_view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(&textures.ui_sampler),
            },
        ],
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("repro hand pipeline layout"),
        bind_group_layouts: &[&globals_layout, &texture_layout],
        push_constant_ranges: &[],
    });
    // Every field of this is `hand_pipeline`'s, and the reason to
    // copy it rather than approximate it is that three of the four
    // are the question: `REPLACE` (so the cutout is a cutout and not
    // a blend), depth written and tested (so the flame either clears
    // the plate or fights it), and `cull_mode: None` (so a quad
    // wound the wrong way is *drawn* rather than silently missing,
    // which is what makes the winding a lighting fault and not a
    // hole).
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("repro hand pipeline"),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: "vs_held",
            buffers: &[crate::logic::hand::HandVertex::layout()],
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: "fs_held",
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::REPLACE),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            strip_index_format: None,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: None,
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
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
    });

    let mut globals: Globals = bytemuck::Zeroable::zeroed();
    globals.hand_view_proj = glam::Mat4::perspective_rh(
        HAND_FOV_Y,
        WIDTH as f32 / HEIGHT as f32,
        0.01,
        4.0,
    )
    .to_cols_array_2d();
    // Broad daylight, an ordinary block-light boost, and the torch
    // in this very hand alight at full emission -- the three terms
    // `shade_lit` mixes. See `carried_level`. White light and a white
    // sky, because both colours are multipliers there and a zeroed
    // block of globals would be a black hand.
    globals.sun = [-0.4, -0.8, -0.3, 1.0];
    globals.sun_color = [1.0, 1.0, 1.0, 0.0];
    globals.fill_color = [1.0, 1.0, 1.0, 0.0];
    globals.extra = [1.0, 0.45, 0.0, 1.0];
    globals.fog_params = [1000.0, 2000.0, 0.06, WIDTH as f32 / HEIGHT as f32];
    globals.texture_params = [textures.resolution as f32, 0.0, 14.0, 0.0];
    let globals_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("repro hand globals"),
        contents: bytemuck::bytes_of(&globals),
        usage: wgpu::BufferUsages::UNIFORM,
    });
    let globals_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("repro hand globals bind"),
        layout: &globals_layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: globals_buffer.as_entire_binding(),
        }],
    });

    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("repro hand target"),
        size: wgpu::Extent3d { width: WIDTH, height: HEIGHT, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let depth = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("repro hand depth"),
        size: wgpu::Extent3d { width: WIDTH, height: HEIGHT, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: depth_format(),
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let target_view = target.create_view(&Default::default());
    let depth_view = depth.create_view(&Default::default());

    let block_named = |name: &str| {
        primitive_shared::types::ALL_BLOCK_IDS
            .iter()
            .find(|(_, known)| *known == name)
            .map(|&(id, _)| id)
            .expect("a block this build knows")
    };

    // A whole blow, sampled: rest, the wind-up, the moment the blow
    // lands, and two points of the recovery. `swing_curve` is
    // steepest before impact, which is where a quad laid on another
    // quad has the least room, so that stretch is sampled twice.
    let phases: [(&str, f32); 6] = [
        ("rest", 0.0),
        ("windup", 0.10),
        ("strike", 0.22),
        ("impact", 0.30),
        ("recover", 0.55),
        ("settle", 0.85),
    ];
    for (held, alight) in [("torch_lit", true), ("torch", false), ("stone_axe", false)] {
        let block = block_named(held);
        for (label, phase) in phases {
            let mut hand = crate::logic::hand::Hand::new();
            hand.strike(Some(block));
            // Advanced in one step to the wanted fraction of a blow:
            // the animation is a pure function of elapsed time, so
            // this is the same pose the frame would build there.
            hand.update(phase * 0.28, false, 0.0, true, Some(block));
            let mut vertices = Vec::new();
            let mut indices = Vec::new();
            hand.build_into(
                true,
                Some(block),
                &layers,
                Some(&textures),
                (15, 15),
                alight.then(|| textures.torch_flame_layer()),
                &mut vertices,
                &mut indices,
            );
            if indices.is_empty() {
                println!("{held}: nothing built");
                continue;
            }
            let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("repro hand vertices"),
                contents: bytemuck::cast_slice(&vertices),
                usage: wgpu::BufferUsages::VERTEX,
            });
            let index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("repro hand indices"),
                contents: bytemuck::cast_slice(&indices),
                usage: wgpu::BufferUsages::INDEX,
            });

            let mut encoder = device.create_command_encoder(&Default::default());
            {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("repro hand pass"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &target_view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            // A flat mid grey. Not black: a black rim
                            // round a cut-out sprite is one of the
                            // things being looked for, and it cannot
                            // be seen against black.
                            load: wgpu::LoadOp::Clear(wgpu::Color {
                                r: 0.35,
                                g: 0.38,
                                b: 0.42,
                                a: 1.0,
                            }),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: Some(
                        wgpu::RenderPassDepthStencilAttachment {
                            view: &depth_view,
                            depth_ops: Some(wgpu::Operations {
                                load: wgpu::LoadOp::Clear(1.0),
                                store: wgpu::StoreOp::Store,
                            }),
                            stencil_ops: None,
                        },
                    ),
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });
                // The narrowed depth range the frame draws this pass
                // into. It changes what lands in the depth buffer,
                // and therefore how much room two nearly coplanar
                // quads have to be told apart -- which is the whole
                // question about the flame.
                pass.set_viewport(
                    0.0,
                    0.0,
                    WIDTH as f32,
                    HEIGHT as f32,
                    0.0,
                    HAND_DEPTH_SLICE,
                );
                pass.set_pipeline(&pipeline);
                pass.set_bind_group(0, &globals_bind, &[]);
                pass.set_bind_group(1, &texture_bind, &[]);
                pass.set_vertex_buffer(0, vertex_buffer.slice(..));
                pass.set_index_buffer(index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..indices.len() as u32, 0, 0..1);
            }
            let bytes_per_row = WIDTH * 4;
            let readback = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("repro hand readback"),
                size: (bytes_per_row * HEIGHT) as u64,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            encoder.copy_texture_to_buffer(
                wgpu::ImageCopyTexture {
                    texture: &target,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                wgpu::ImageCopyBuffer {
                    buffer: &readback,
                    layout: wgpu::ImageDataLayout {
                        offset: 0,
                        bytes_per_row: Some(bytes_per_row),
                        rows_per_image: Some(HEIGHT),
                    },
                },
                wgpu::Extent3d { width: WIDTH, height: HEIGHT, depth_or_array_layers: 1 },
            );
            queue.submit(std::iter::once(encoder.finish()));
            let slice = readback.slice(..);
            let (tx, rx) = std::sync::mpsc::channel();
            slice.map_async(wgpu::MapMode::Read, move |result| {
                let _ = tx.send(result);
            });
            device.poll(wgpu::Maintain::Wait);
            rx.recv().expect("map never completed").expect("map failed");
            let data = slice.get_mapped_range().to_vec();
            readback.unmap();
            let png = image::RgbaImage::from_raw(WIDTH, HEIGHT, data)
                .expect("buffer is the right size");
            let path = format!("{out}/hand_{held}_{label}.png");
            png.save(&path).expect("write png");
            println!("  {held:>10} {label:>8} -> {path}");
        }
    }
}

fn draw_at(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    textures: &TextureManager,
    vertices: &[Vertex],
    indices: &[u32],
    eye: Vec3,
    at: Vec3,
) -> image::RgbaImage {
    draw_over(device, queue, textures, vertices, indices, eye, at, NIGHT)
}

/// What the terrain is drawn against when nothing else is asked for:
/// near-black, so a picture is about the mesh and not the backdrop.
const NIGHT: wgpu::Color = wgpu::Color { r: 0.05, g: 0.06, b: 0.08, a: 1.0 };

/// **A plant drawn with several samples a pixel has nothing above
/// its own top.** The player photographed a small bright cross
/// hanging over every flower the day the frame became multisampled:
/// the top edge of the two crossed quads, drawn as a hairline in the
/// colours of the picture's *bottom* row. A pixel on that edge is
/// covered by some of its samples and not others, the shader still
/// runs at the pixel centre -- outside the quad -- and a plain
/// interpolant is extrapolated there: `v` a little below zero, which
/// the block sampler wraps to the stem and the soil. `centroid`
/// interpolation on `uv` (see `VertexOutput`) is the fix, and this is
/// the only kind of picture that can show it: at one sample the
/// centre is always inside the face and the frame is clean.
///
/// A tuft of tall grass on an island of turf against a magenta
/// backdrop, seen from a little above so the quads' top edge stands
/// against the backdrop and not against the ground. The blades stop
/// nine rows short of the picture's top, so a hairline on the edge
/// is half a block above anything the one-sample frame draws. Skips
/// without a GPU, as every picture here does.
#[test]
fn a_plant_under_multisampling_has_no_hairline_over_its_top() {
    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, 16).expect("textures load");

    use crate::logic::chunk_manager::ChunkManager;
    use primitive_shared::lighting::LightMap;
    use primitive_shared::types::{
        Chunk, ChunkPos, BLOCK_AIR, BLOCK_GRASS, BLOCK_STONE, BLOCK_TALL_GRASS, CHUNK_VOLUME,
    };
    let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
    for z in 6..=10 {
        for x in 6..=10 {
            blocks[Chunk::index(x, 0, z)] = BLOCK_STONE;
            blocks[Chunk::index(x, 1, z)] = BLOCK_GRASS;
        }
    }
    blocks[Chunk::index(8, 2, 8)] = BLOCK_TALL_GRASS;
    let pos = ChunkPos::new(0, 0);
    let mut chunks = ChunkManager::new(4);
    chunks.insert(Chunk { pos, blocks });
    let mut light = LightMap::new();
    light.load_chunk(&chunks, pos);
    let mut cache = crate::engine::mesh::Neighbourhood::default();
    cache.fill(pos, &chunks, &light);
    let mut mesh = crate::engine::mesh::MeshBuffers::default();
    crate::engine::mesh::build_mesh(
        pos,
        &cache,
        &textures.face_layers(),
        &primitive_shared::worldgen::WorldGen::new(0),
        &mut mesh,
    );
    let indices = &mesh.indices[..mesh.sprite_end as usize];

    let magenta = wgpu::Color { r: 1.0, g: 0.0, b: 1.0, a: 1.0 };
    let eye = Vec3::new(8.5, 3.3, 12.0);
    let at = Vec3::new(8.5, 2.5, 8.5);
    let is_drawn = |p: &image::Rgba<u8>| {
        (255 - p[0] as i32) + p[1] as i32 + (255 - p[2] as i32) > 60
    };
    let top_row = |png: &image::RgbaImage| {
        (0..png.height()).find(|&y| (0..png.width()).any(|x| is_drawn(png.get_pixel(x, y))))
    };

    let one = draw_cutout_sampled(
        device, queue, &textures, &mesh.vertices, indices, eye, at, magenta, 1,
    );
    let four = draw_cutout_sampled(
        device, queue, &textures, &mesh.vertices, indices, eye, at, magenta, 4,
    );
    if let Ok(dir) = std::env::var("GPU_REPRO_DIR") {
        std::fs::create_dir_all(&dir).expect("output directory");
        one.save(format!("{dir}/gpu_plant_1x.png")).expect("write png");
        four.save(format!("{dir}/gpu_plant_4x.png")).expect("write png");
    }
    let top_one = top_row(&one).expect("the one-sample frame shows the plant");
    let top_four = top_row(&four).expect("the four-sample frame shows the plant");
    // Multisampling may soften the blades' own top by a pixel; a
    // hairline on the quads' edge is dozens of rows higher.
    assert!(
        top_four + 2 >= top_one,
        "something is drawn {} rows above the plant's top at four samples (rows {top_four} vs {top_one})",
        top_one - top_four
    );
}

/// The same, with the backdrop chosen by the caller.
///
/// **A dark backdrop hides the one fault a picture is the only way
/// to find.** A hole in the mesh -- a crack between two quads that
/// should share an edge -- shows whatever was behind the terrain,
/// and in the game that is the sky. Underground, where a player
/// reported white specks, the sky behind a wall is the brightest
/// thing on the screen and a one-pixel crack reads as a star. On
/// this near-black clear colour the same crack is invisible, which
/// is how a repro can show a clean picture of a broken mesh. So a
/// scene hunting cracks asks for a backdrop that cannot be mistaken
/// for stone.
#[allow(clippy::too_many_arguments)]
fn draw_over(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    textures: &TextureManager,
    vertices: &[Vertex],
    indices: &[u32],
    eye: Vec3,
    at: Vec3,
    backdrop: wgpu::Color,
) -> image::RgbaImage {
    draw_world(
        device, queue, textures, vertices, indices, &[], &[], eye, at, backdrop,
    )
}

/// Terrain and dropped items in one frame, through both real
/// pipelines and one depth buffer.
///
/// Two draws rather than one, because a dropped item has its own
/// vertex format and its own entry point (`vs_item`) and is drawn
/// with culling off -- see `item_pipeline`. They share the pass on
/// purpose: an item's size and how deep it stands in the floor are
/// only questions at all when the floor is in the same picture,
/// depth-tested against the same buffer the game uses.
#[allow(clippy::too_many_arguments)]
fn draw_world(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    textures: &TextureManager,
    vertices: &[Vertex],
    indices: &[u32],
    item_vertices: &[crate::engine::item_model::ItemVertex],
    item_indices: &[u32],
    eye: Vec3,
    at: Vec3,
    backdrop: wgpu::Color,
) -> image::RgbaImage {
    draw_terrain_as(
        device,
        queue,
        textures,
        vertices,
        indices,
        item_vertices,
        item_indices,
        eye,
        at,
        backdrop,
        "fs_solid",
        1,
    )
}

/// Terrain through the cutout entry point at `samples` samples a
/// pixel, resolved to a plain picture -- the frame the game draws
/// with `msaa` above one. A fault that only multisampling produces
/// (an interpolant evaluated outside its face) cannot be
/// photographed at one sample, however the scene is arranged.
#[allow(clippy::too_many_arguments)]
fn draw_cutout_sampled(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    textures: &TextureManager,
    vertices: &[Vertex],
    indices: &[u32],
    eye: Vec3,
    at: Vec3,
    backdrop: wgpu::Color,
    samples: u32,
) -> image::RgbaImage {
    draw_terrain_as(
        device, queue, textures, vertices, indices, &[], &[], eye, at, backdrop, "fs_cutout",
        samples,
    )
}

/// The same, saying which fragment entry point the terrain goes
/// through.
///
/// The frame has two: `fs_solid` for everything opaque and
/// `fs_cutout` for the ranges the game draws leaves and grass in.
/// A scene about a canopy has to ask for the second one or it is a
/// picture of something the player never sees -- and the two differ
/// by a `discard`, which is the whole of what a leaf texture's
/// alpha is for.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_terrain_as(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    textures: &TextureManager,
    vertices: &[Vertex],
    indices: &[u32],
    item_vertices: &[crate::engine::item_model::ItemVertex],
    item_indices: &[u32],
    eye: Vec3,
    at: Vec3,
    backdrop: wgpu::Color,
    terrain_entry: &str,
    samples: u32,
) -> image::RgbaImage {
    draw_terrain_lit(
        device, queue, textures, vertices, indices, item_vertices, item_indices, eye, at,
        backdrop, terrain_entry, samples, None,
    )
}

/// `draw_terrain_as` at an hour of the day, lit by the game's own
/// `Sky` for that hour rather than by the flat white noon every other
/// picture here uses.
///
/// **A night report cannot be answered by a noon picture.** A model
/// whose vertices carry no sky light is merely dim at noon, because
/// the fill and the sun both scale with that light and the eye forgives
/// it; at midnight the floor it falls to is the cave's, while the
/// ground beside it gets the moonlit one, and it is black. `None` is
/// the old flat light, so every existing caller is unchanged.
#[allow(clippy::too_many_arguments)]
fn draw_terrain_lit(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    textures: &TextureManager,
    vertices: &[Vertex],
    indices: &[u32],
    item_vertices: &[crate::engine::item_model::ItemVertex],
    item_indices: &[u32],
    eye: Vec3,
    at: Vec3,
    backdrop: wgpu::Color,
    terrain_entry: &str,
    samples: u32,
    hour: Option<f32>,
) -> image::RgbaImage {
    use wgpu::util::DeviceExt;
    const SIZE: u32 = 512;
    // The pipelines and the attachments are built from the same
    // number, as in `GraphicsState::new`; see `choose_sample_count`
    // for why a mismatch is a validation error rather than a picture.
    let multisample = wgpu::MultisampleState {
        count: samples,
        mask: !0,
        alpha_to_coverage_enabled: false,
    };

    let view_m = glam::Mat4::look_at_rh(eye, at, Vec3::Y);
    // 95 degrees, not the default 70: the field of view the reports
    // come from, and a wide lens is exactly what pushes near
    // geometry to the frame's edge where artefacts live.
    let proj = glam::Mat4::perspective_rh(95.0f32.to_radians(), 1.0, 0.05, 100.0);
    let mut globals: Globals = bytemuck::Zeroable::zeroed();
    globals.view_proj = (proj * view_m).to_cols_array_2d();
    globals.camera_pos = [eye.x, eye.y, eye.z, 1.0];
    globals.sun = [-0.4, -0.8, -0.3, 1.0];
    globals.sun_color = [1.0, 1.0, 1.0, 1.0];
    globals.fill_color = [1.0, 1.0, 1.0, 1.0];
    // Fog off, ordinary light terms; the blur being hunted lives in
    // the sampler, and everything else is set to get out of its way.
    globals.extra = [1.0, 0.45, 0.0, 0.0];
    // The ambient floor the game actually ships with, read from the
    // settings rather than written down again here. A repro lit
    // differently from the game is a repro that answers a question
    // nobody asked -- and this floor is the *whole* of what lights a
    // cave, so a stale copy of it would make a mine look nothing
    // like a mine. See `ClientSettings::ambient_light`.
    globals.fog_params = [
        1000.0,
        2000.0,
        crate::settings::ClientSettings::default().ambient_light,
        1.0,
    ];
    // The half the test is about: the real resolution, so the
    // shader takes the same crisp_uv path the game takes.
    globals.texture_params = [textures.resolution as f32, 0.0, 0.0, 0.0];
    if let Some(time_of_day) = hour {
        // The same four numbers `render` takes from the sky each frame.
        let sky = crate::engine::sky::Sky::new(time_of_day, 900.0);
        let (sun, sun_colour, fill) = (sky.sun_direction(), sky.sun_color(), sky.fill_color());
        globals.sun = [sun.x, sun.y, sun.z, sky.sun_intensity()];
        globals.sun_color = [sun_colour.x, sun_colour.y, sun_colour.z, 0.0];
        globals.fill_color = [fill.x, fill.y, fill.z, 0.0];
        let settings = crate::settings::ClientSettings::default();
        globals.extra = [settings.block_light_boost, settings.ambient_occlusion, 0.0, 0.0];
        globals.sky_params = [time_of_day, settings.cloudiness, 0.0, 0.0];
    }

    let globals_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("repro globals"),
        contents: bytemuck::bytes_of(&globals),
        usage: wgpu::BufferUsages::UNIFORM,
    });
    let globals_layout =
        device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("repro globals layout"),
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
        label: Some("repro globals bind"),
        layout: &globals_layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: globals_buffer.as_entire_binding(),
        }],
    });

    let texture_layout =
        device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("repro texture layout"),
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
        label: Some("repro texture bind"),
        layout: &texture_layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&textures.texture_view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(&textures.sampler),
            },
        ],
    });

    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("repro chunk shader"),
        source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("repro pipeline layout"),
        bind_group_layouts: &[&globals_layout, &texture_layout],
        push_constant_ranges: &[],
    });
    let format = wgpu::TextureFormat::Rgba8UnormSrgb;
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("repro pipeline"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: "vs_main",
            buffers: &[Vertex::layout(), Vertex::instance_layout()],
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: terrain_entry,
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::REPLACE),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            strip_index_format: None,
            front_face: wgpu::FrontFace::Ccw,
            // **The cutout pass does not cull, and copying that here
            // is not a detail.** A tuft of grass is two crossed
            // quads with one winding each, so with back faces culled
            // half of every plant in the scene disappears and the
            // other half does when the camera walks round it -- a
            // meadow that is simply not there, which is a picture of
            // the repro's own pipeline and not of the game's. See
            // `GraphicsState::new`, where the real `cutout_pipeline`
            // says the same thing.
            cull_mode: if terrain_entry == "fs_cutout" {
                None
            } else {
                Some(wgpu::Face::Back)
            },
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
        multisample,
        multiview: None,
    });

    // Likewise: a scene of nothing but items -- the yaw row -- has
    // no terrain at all, and a zero-length buffer is a validation
    // error rather than an empty draw.
    let terrain_buffers = (!indices.is_empty()).then(|| {
        (
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("repro vertices"),
                contents: bytemuck::cast_slice(vertices),
                usage: wgpu::BufferUsages::VERTEX,
            }),
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("repro indices"),
                contents: bytemuck::cast_slice(indices),
                usage: wgpu::BufferUsages::INDEX,
            }),
        )
    });
    let instance_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("repro instance"),
        contents: bytemuck::cast_slice(&[[0.0f32, 0.0, 0.0, 0.0]]),
        usage: wgpu::BufferUsages::VERTEX,
    });

    // The item pipeline, copied from `GraphicsState::new` down to
    // the culling: `vs_item` for the sprite vertex, `fs_cutout` for
    // the transparent corners, and no culling because a plate one
    // texel thick is seen from either side.
    let item_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("repro item pipeline"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: "vs_item",
            buffers: &[crate::engine::item_model::ItemVertex::layout()],
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: "fs_cutout",
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::REPLACE),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            strip_index_format: None,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: None,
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
        multisample,
        multiview: None,
    });
    // An empty buffer is not a legal one, so a scene with no items
    // -- which is every other caller -- makes none at all.
    let item_buffers = (!item_indices.is_empty()).then(|| {
        (
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("repro item vertices"),
                contents: bytemuck::cast_slice(item_vertices),
                usage: wgpu::BufferUsages::VERTEX,
            }),
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("repro item indices"),
                contents: bytemuck::cast_slice(item_indices),
                usage: wgpu::BufferUsages::INDEX,
            }),
        )
    });

    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("repro target"),
        size: wgpu::Extent3d { width: SIZE, height: SIZE, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let depth = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("repro depth"),
        size: wgpu::Extent3d { width: SIZE, height: SIZE, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: samples,
        dimension: wgpu::TextureDimension::D2,
        format: depth_format(),
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let target_view = target.create_view(&Default::default());
    let depth_view = depth.create_view(&Default::default());
    // Above one sample the pass draws into a sample buffer and
    // resolves into `target` as it ends, exactly as the frame does
    // (`render`, "main pass"); the readback below never knows.
    let sample_target = (samples > 1).then(|| {
        device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("repro sample target"),
                size: wgpu::Extent3d { width: SIZE, height: SIZE, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: samples,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            })
            .create_view(&Default::default())
    });
    let color_attachment = match &sample_target {
        Some(sample_view) => wgpu::RenderPassColorAttachment {
            view: sample_view,
            resolve_target: Some(&target_view),
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(backdrop),
                store: wgpu::StoreOp::Discard,
            },
        },
        None => wgpu::RenderPassColorAttachment {
            view: &target_view,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(backdrop),
                store: wgpu::StoreOp::Store,
            },
        },
    };

    let mut encoder = device.create_command_encoder(&Default::default());
    {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("repro pass"),
            color_attachments: &[Some(color_attachment)],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &depth_view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        pass.set_bind_group(0, &globals_bind, &[]);
        pass.set_bind_group(1, &texture_bind, &[]);
        if let Some((vertex_buffer, index_buffer)) = &terrain_buffers {
            pass.set_pipeline(&pipeline);
            pass.set_vertex_buffer(0, vertex_buffer.slice(..));
            pass.set_vertex_buffer(1, instance_buffer.slice(..));
            pass.set_index_buffer(index_buffer.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..indices.len() as u32, 0, 0..1);
        }
        if let Some((vertex_buffer, index_buffer)) = &item_buffers {
            pass.set_pipeline(&item_pipeline);
            pass.set_vertex_buffer(0, vertex_buffer.slice(..));
            pass.set_index_buffer(index_buffer.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..item_indices.len() as u32, 0, 0..1);
        }
    }

    let bytes_per_row = SIZE * 4; // 2048: already a multiple of 256
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("repro readback"),
        size: (bytes_per_row * SIZE) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    encoder.copy_texture_to_buffer(
        wgpu::ImageCopyTexture {
            texture: &target,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::ImageCopyBuffer {
            buffer: &readback,
            layout: wgpu::ImageDataLayout {
                offset: 0,
                bytes_per_row: Some(bytes_per_row),
                rows_per_image: Some(SIZE),
            },
        },
        wgpu::Extent3d { width: SIZE, height: SIZE, depth_or_array_layers: 1 },
    );
    queue.submit(std::iter::once(encoder.finish()));

    let slice = readback.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |result| {
        let _ = tx.send(result);
    });
    device.poll(wgpu::Maintain::Wait);
    rx.recv().expect("map never completed").expect("map failed");
    let data = slice.get_mapped_range().to_vec();
    readback.unmap();
    image::RgbaImage::from_raw(SIZE, SIZE, data).expect("buffer is the right size")
}

/// **Gulls over a beach, and the small life at a pond's edge**, through
/// the real shaders.
///
/// ```text
/// GPU_REPRO_DIR=C:/abs/shots cargo test -p primitive_client --release --lib \
///     what_gulls_and_the_small_life_look_like -- --ignored --nocapture
/// ```
///
/// The gull standing on the sand, walking, gliding, at the top and the
/// bottom of a beat, and skimming the sea -- the poses `animal_model::GULL`
/// has to get right, each where a player sees it from. Then a meadow in
/// flower round a pond at noon and the same pond at dusk, **populated by
/// the game's own spawner** (`Critters::update` run for forty seconds)
/// rather than by critters placed by hand, and drawn through the real
/// particle pipeline, so the picture is what the frame would draw.
///
/// Its own drawing function (`draw_with_particles`) rather than a new
/// parameter on `draw_terrain_lit`: every other tool here calls that one,
/// and a change under all of them for a picture of butterflies is not
/// this tool's to make. **Give `GPU_REPRO_DIR` an absolute directory**: a
/// test runs in the crate's own.
#[test]
#[ignore = "a tool: needs a GPU; writes pictures of gulls and the small life to GPU_REPRO_DIR"]
fn what_gulls_and_the_small_life_look_like() {
    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let Ok(dir) = std::env::var("GPU_REPRO_DIR") else {
        println!("set GPU_REPRO_DIR to keep the pictures");
        return;
    };
    let _ = std::fs::create_dir_all(&dir);
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, 16).expect("textures load");

    use crate::engine::critters::{Critters, Surroundings};
    use crate::logic::chunk_manager::ChunkManager;
    use primitive_shared::animals::Species;
    use primitive_shared::lighting::LightMap;
    use primitive_shared::types::{
        BlockId, Chunk, ChunkPos, BLOCK_AIR, BLOCK_FLOWER, BLOCK_GRASS, BLOCK_REEDS, BLOCK_SAND,
        BLOCK_STONE, BLOCK_WATER, CHUNK_SIZE_X, CHUNK_SIZE_Z, CHUNK_VOLUME,
    };
    let layers = textures.face_layers();

    // Three chunks by three, from a function of the cell.
    let world = |cell: &dyn Fn(i32, usize, i32) -> BlockId| -> (ChunkManager, Vec<Vertex>, Vec<u32>) {
        let mut chunks = ChunkManager::new(4);
        for cx in 0..3 {
            for cz in 0..3 {
                let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
                for lz in 0..CHUNK_SIZE_Z {
                    for lx in 0..CHUNK_SIZE_X {
                        for y in 0..12 {
                            blocks[Chunk::index(lx, y, lz)] =
                                cell(cx * CHUNK_SIZE_X as i32 + lx as i32, y, cz * CHUNK_SIZE_Z as i32 + lz as i32);
                        }
                    }
                }
                chunks.insert(Chunk { pos: ChunkPos::new(cx, cz), blocks });
            }
        }
        let mut light = LightMap::new();
        for cx in 0..3 {
            for cz in 0..3 {
                light.load_chunk(&chunks, ChunkPos::new(cx, cz));
            }
        }
        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        for cx in 0..3 {
            for cz in 0..3 {
                let pos = ChunkPos::new(cx, cz);
                let mut cache = crate::engine::mesh::Neighbourhood::default();
                cache.fill(pos, &chunks, &light);
                let mut mesh = crate::engine::mesh::MeshBuffers::default();
                crate::engine::mesh::build_mesh(pos, &cache, &layers, &primitive_shared::worldgen::WorldGen::new(0), &mut mesh);
                let base = vertices.len() as u32;
                for mut vertex in mesh.vertices.iter().copied() {
                    vertex.position[0] += (cx * CHUNK_SIZE_X as i32) as f32;
                    vertex.position[2] += (cz * CHUNK_SIZE_Z as i32) as f32;
                    vertices.push(vertex);
                }
                // Every range, the water's included: drawn opaque here,
                // which reads as the top of the sea and hides the bed.
                indices.extend(mesh.indices.iter().map(|i| i + base));
            }
        }
        (chunks, vertices, indices)
    };
    let sky = wgpu::Color { r: 0.62, g: 0.74, b: 0.9, a: 1.0 };
    let right_of = |eye: Vec3, at: Vec3| {
        let forward = (at - eye).with_y(0.0).normalize_or(Vec3::X);
        Vec3::new(-forward.z, 0.0, forward.x)
    };

    // ---- the beach ----
    //
    // Sand to x = 22 with its top at y = 4, the sea past it with its top
    // cell at y = 3, and a rock on the tideline.
    let (_, mut beach, mut beach_indices) = world(&|x, y, z| match (x >= 22, y) {
        (_, 0) => BLOCK_STONE,
        (false, 1..=3) | (true, 1) => BLOCK_SAND,
        (true, 2..=3) => BLOCK_WATER,
        (false, 4..=5) if (18..20).contains(&x) && (26..29).contains(&z) => BLOCK_STONE,
        _ => BLOCK_AIR,
    });
    let mut gull = |feet: Vec3, yaw: f32, speed: f32, beat: f32| {
        let (mut v, mut i) = (Vec::new(), Vec::new());
        crate::logic::animal_model::build(
            Species::Gull,
            feet + Vec3::new(0.0, Species::Gull.height() * 0.5, 0.0),
            yaw,
            crate::logic::animal_model::Motion { walked: beat, speed, beat, ..Default::default() },
            &layers,
            (15, 0),
            &mut v,
            &mut i,
        );
        let base = beach.len() as u32;
        beach.extend(v);
        beach_indices.extend(i.iter().map(|index| index + base));
    };
    // The phase is in whole beats now (`animal_model::Motion::beat`), so
    // a quarter is the top of one and three quarters the bottom.
    let (top_of_beat, bottom_of_beat) = (0.25, 0.75);
    gull(Vec3::new(14.5, 4.0, 20.5), 0.4, 0.0, 0.0);
    gull(Vec3::new(16.2, 4.0, 22.4), 2.2, 0.0, 0.0);
    gull(Vec3::new(12.8, 4.0, 23.0), -0.8, 1.2, 0.6);
    gull(Vec3::new(30.0, 10.0, 20.0), 0.5, 5.0, 9.0);
    gull(Vec3::new(27.0, 11.5, 27.0), 2.6, 7.2, top_of_beat);
    gull(Vec3::new(35.0, 9.0, 24.0), 4.0, 7.2, bottom_of_beat);
    gull(Vec3::new(33.0, 4.3, 17.0), 1.2, 7.2, 0.1);
    let beach_views = [
        ("gulls_beach", Vec3::new(6.0, 7.0, 21.0), Vec3::new(28.0, 7.5, 23.0)),
        ("gulls_on_the_sand", Vec3::new(11.0, 5.2, 18.0), Vec3::new(15.0, 4.3, 21.5)),
        ("gulls_over_the_sea", Vec3::new(22.0, 12.0, 14.0), Vec3::new(31.0, 9.5, 23.0)),
        ("gull_from_below", Vec3::new(27.5, 5.0, 15.5), Vec3::new(30.0, 10.0, 20.0)),
    ];
    for (name, eye, at) in beach_views {
        let picture = draw_with_particles(device, queue, &textures, &beach, &beach_indices, &[], &[], eye, at, sky, None);
        let _ = picture.save(format!("{dir}/{name}.png"));
    }

    // ---- a meadow in flower round a pond ----
    let (meadow_chunks, meadow, meadow_indices) = world(&|x, y, z| {
        let pond = (18..26).contains(&x) && (18..26).contains(&z);
        let bank = (16..28).contains(&x) && (16..28).contains(&z);
        match y {
            0..=2 => BLOCK_STONE,
            3 if pond => BLOCK_WATER,
            3 => BLOCK_GRASS,
            4 if !pond && bank && (x + z).rem_euclid(3) == 0 => BLOCK_REEDS,
            4 if !bank && (x + 2 * z).rem_euclid(4) == 0 => BLOCK_FLOWER,
            _ => BLOCK_AIR,
        }
    });
    let warm_swamp = |_: i32, _: i32, _: i32| {
        (
            primitive_shared::worldgen::Biome::Swamp,
            primitive_shared::worldgen::CLIMATE_FREEZING + 0.5,
            1.0,
        )
    };
    let summer = |hour: f32| {
        primitive_shared::season::MIDSUMMER_DAY_OF_YEAR.floor() - primitive_shared::season::WORLD_OPENS_ON_DAY + hour
    };
    // Forty seconds of the spawner round `player`, then drawn for a
    // camera at `eye` looking at `at`.
    let small_life = |hour: f32, player: Vec3, eye: Vec3, at: Vec3| {
        let mut critters = Critters::new();
        for _ in 0..(40 * 30) {
            critters.update(
                &Surroundings {
                    chunks: &meadow_chunks,
                    player,
                    world_time: summer(hour),
                    wet: false,
                    country: &warm_swamp,
                    light: &primitive_shared::lighting::LightMap::new(),
                    lantern: false,
                },
                1.0 / 30.0,
            );
        }
        let (mut v, mut i) = (Vec::new(), Vec::new());
        // An empty map reads as open sky (`entities::sampled_light`), the
        // light these pictures were always drawn in.
        let light = primitive_shared::lighting::LightMap::new();
        critters.build_into(Vec3::ZERO, right_of(eye, at), Vec3::Y, &layers, &light, &mut v, &mut i);
        (critters.len(), v, i)
    };
    let pond_views = [
        // Noon: butterflies over the flowers. (The frogs on the bank that
        // had a picture here are the server's now: `engine::critters`.)
        ("meadow_noon", 0.5, Vec3::new(8.0, 4.0, 8.0), Vec3::new(10.5, 5.6, 10.5), Vec3::new(21.0, 4.2, 21.0)),
        // Dusk: the fireflies, lit by the game's own sky for the hour.
        ("pond_at_dusk", 0.86, Vec3::new(12.0, 4.0, 12.0), Vec3::new(12.0, 5.6, 12.0), Vec3::new(22.0, 4.8, 22.0)),
    ];
    for (name, hour, player, eye, at) in pond_views {
        let (alive, v, i) = small_life(hour, player, eye, at);
        let lit = (hour > 0.7).then_some(hour);
        let picture = draw_with_particles(device, queue, &textures, &meadow, &meadow_indices, &v, &i, eye, at, sky, lit);
        let _ = picture.save(format!("{dir}/{name}.png"));
        println!("{name}: {alive} critters");
    }
    println!("gull and small-life pictures in {dir}");
}

/// **Fireflies along a brook at dusk, the player at two places thirty
/// blocks apart**, through the real particle pipeline: from above the meadow,
/// the player marked by a magenta post, and from the player's own eye along
/// the brook -- each picture the brightest of two dozen frames over two and a half
/// seconds, so every firefly that blinks in that time is in it.
///
/// ```text
/// GPU_REPRO_DIR=C:/abs/shots/fireflies FIREFLY_TAG=before cargo test -p primitive_client --lib \
///     where_the_fireflies_are_from_two_places -- --ignored --nocapture
/// ```
///
/// Written for "светлячки появляются только возле игрока и это прям
/// заметно": `FIREFLY_TAG` names the run, so a before built from one tree and
/// an after from another sit side by side. Only the public face of the pool
/// (`Critters::update`, `build_into`) is used, so the same tool photographs
/// either.
#[test]
#[ignore = "a tool: needs a GPU; writes pictures of fireflies seen from two places to GPU_REPRO_DIR"]
fn where_the_fireflies_are_from_two_places() {
    use crate::engine::critters::{Critters, Surroundings};
    use crate::logic::chunk_manager::ChunkManager;
    use primitive_shared::lighting::LightMap;
    use primitive_shared::types::{Chunk, ChunkPos, BLOCK_AIR, BLOCK_GRASS, BLOCK_REEDS, BLOCK_STONE, BLOCK_WATER, CHUNK_SIZE_X, CHUNK_SIZE_Z, CHUNK_VOLUME};
    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let Ok(dir) = std::env::var("GPU_REPRO_DIR") else {
        println!("set GPU_REPRO_DIR to keep the pictures");
        return;
    };
    let tag = std::env::var("FIREFLY_TAG").unwrap_or_else(|_| "after".to_string());
    let _ = std::fs::create_dir_all(&dir);
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, 16).expect("textures load");
    let layers = textures.face_layers();
    // Seven chunks by three of meadow with a brook along it, reeds here and
    // there on its banks: the one place in it a firefly belongs (asked as
    // plains, so the open grass is not firefly country and only the bank is).
    // Long, so that a walk of thirty blocks along it is a walk past fireflies.
    const LONG: i32 = 7;
    let cell = |x: i32, y: usize, z: i32| {
        let brook = (22..25).contains(&z);
        let bank = (20..27).contains(&z);
        match y {
            0..=2 => BLOCK_STONE,
            3 if brook => BLOCK_WATER,
            3 => BLOCK_GRASS,
            4 if !brook && bank && (x * 7 + z * 3).rem_euclid(5) == 0 => BLOCK_REEDS,
            _ => BLOCK_AIR,
        }
    };
    let mut chunks = ChunkManager::new(4);
    for cx in 0..LONG {
        for cz in 0..3 {
            let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
            for lz in 0..CHUNK_SIZE_Z {
                for lx in 0..CHUNK_SIZE_X {
                    for y in 0..12 {
                        blocks[Chunk::index(lx, y, lz)] = cell(cx * CHUNK_SIZE_X as i32 + lx as i32, y, cz * CHUNK_SIZE_Z as i32 + lz as i32);
                    }
                }
            }
            chunks.insert(Chunk { pos: ChunkPos::new(cx, cz), blocks });
        }
    }
    let mut light = LightMap::new();
    for cx in 0..LONG {
        for cz in 0..3 {
            light.load_chunk(&chunks, ChunkPos::new(cx, cz));
        }
    }
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    for cx in 0..LONG {
        for cz in 0..3 {
            let pos = ChunkPos::new(cx, cz);
            let mut cache = crate::engine::mesh::Neighbourhood::default();
            cache.fill(pos, &chunks, &light);
            let mut mesh = crate::engine::mesh::MeshBuffers::default();
            crate::engine::mesh::build_mesh(pos, &cache, &layers, &primitive_shared::worldgen::WorldGen::new(0), &mut mesh);
            let base = vertices.len() as u32;
            for mut vertex in mesh.vertices.iter().copied() {
                vertex.position[0] += (cx * CHUNK_SIZE_X as i32) as f32;
                vertex.position[2] += (cz * CHUNK_SIZE_Z as i32) as f32;
                vertices.push(vertex);
            }
            indices.extend(mesh.indices.iter().map(|i| i + base));
        }
    }
    let plains = |_: i32, _: i32, _: i32| (primitive_shared::worldgen::Biome::Plains, primitive_shared::worldgen::CLIMATE_FREEZING + 0.5, 1.0);
    let hour = 0.86;
    let time = primitive_shared::season::MIDSUMMER_DAY_OF_YEAR.floor() - primitive_shared::season::WORLD_OPENS_ON_DAY + hour;
    let dusk = wgpu::Color { r: 0.10, g: 0.12, b: 0.22, a: 1.0 };
    let unlit = LightMap::new();
    // Thirty blocks apart, either side of the pond.
    for (place, player) in [("west", Vec3::new(36.5, 4.0, 30.5)), ("east", Vec3::new(66.5, 4.0, 30.5))] {
        let mut critters = Critters::new();
        let step = |critters: &mut Critters, seconds: f32| {
            for _ in 0..(seconds * 30.0).round() as usize {
                let around = Surroundings { chunks: &chunks, player, world_time: time, wet: false, country: &plains, light: &unlit, lantern: false };
                critters.update(&around, 1.0 / 30.0);
            }
        };
        step(&mut critters, 40.0);
        let views = [
            ("above", Vec3::new(51.5, 34.0, 50.0), Vec3::new(51.5, 3.0, 22.0)),
            ("eye", player + Vec3::new(0.0, 1.6, 0.0), player + Vec3::new(-6.0, 0.4, -14.0)),
        ];
        let mut brightest: Vec<Option<image::RgbaImage>> = vec![None, None];
        for _ in 0..24 {
            step(&mut critters, 0.1);
            for (k, (_, eye, at)) in views.iter().enumerate() {
                let forward = (*at - *eye).with_y(0.0).normalize_or(Vec3::X);
                let right = Vec3::new(-forward.z, 0.0, forward.x);
                let (mut v, mut i) = (Vec::new(), Vec::new());
                critters.build_into(Vec3::ZERO, right, Vec3::Y, &layers, &unlit, &mut v, &mut i);
                // The player, as a magenta post seen from above.
                if k == 0 {
                    let blob = layers.extra(crate::engine::texture::EXTRA_SNOW);
                    for side in [Vec3::X, Vec3::Z] {
                        let (a, b) = (side * 0.35, Vec3::Y * 1.8);
                        crate::engine::critters::quad(
                            &mut v,
                            &mut i,
                            [player - a, player + a, player + a + b, player - a + b],
                            (0.45, 0.45, 0.55, 0.55),
                            blob,
                            crate::engine::mesh::pack_light(15, 15, 3, 0),
                            [1.0, 0.1, 0.9, 1.0],
                        );
                    }
                }
                let picture = draw_with_particles(device, queue, &textures, &vertices, &indices, &v, &i, *eye, *at, dusk, Some(hour));
                brightest[k] = Some(match brightest[k].take() {
                    None => picture,
                    Some(mut kept) => {
                        for (a, b) in kept.pixels_mut().zip(picture.pixels()) {
                            for c in 0..3 {
                                a.0[c] = a.0[c].max(b.0[c]);
                            }
                        }
                        kept
                    }
                });
            }
        }
        for (k, (view, _, _)) in views.iter().enumerate() {
            let path = format!("{dir}/{tag}-{place}-{view}.png");
            brightest[k].as_ref().expect("a picture").save(&path).expect("write png");
            println!("{path}");
        }
    }
}

/// **The four moments of a flight**, through the real shaders: a bird
/// pushing off and beating hard, one banked round a circle, one gliding
/// down on held wings, and one flaring onto a branch with its tail fanned
/// and its feet out.
///
/// ```text
/// GPU_REPRO_DIR=C:/abs/shots/birds cargo test -p primitive_client --lib \
///     what_a_bird_in_flight_looks_like -- --ignored --nocapture
/// ```
///
/// **Posed from the numbers the client would have measured**, not from
/// hand-picked angles: each row is a speed across, a rise and a turn, and
/// everything the model does with them -- the bank, the pitch, the beat,
/// the tail, the legs -- is worked out by `animal_model::build` exactly
/// as it is for an animal arriving on a snapshot. A picture drawn from
/// angles chosen here would prove that the boxes can be put in those
/// positions, which was never in doubt; this proves the flight puts them
/// there.
#[test]
#[ignore = "a tool: needs a GPU; writes pictures of birds in flight to GPU_REPRO_DIR"]
fn what_a_bird_in_flight_looks_like() {
    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let Ok(dir) = std::env::var("GPU_REPRO_DIR") else {
        println!("set GPU_REPRO_DIR to keep the pictures");
        return;
    };
    let _ = std::fs::create_dir_all(&dir);
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = TextureManager::load(device, queue, assets, 16).expect("textures load");
    let layers = textures.face_layers();
    use primitive_shared::animals::Species;
    use primitive_shared::types::{
        BlockId, Chunk, ChunkPos, BLOCK_AIR, BLOCK_GRASS, BLOCK_LEAVES, BLOCK_LOG, BLOCK_SAND,
        BLOCK_STONE, BLOCK_WATER, CHUNK_SIZE_X, CHUNK_SIZE_Z, CHUNK_VOLUME,
    };
    use primitive_shared::lighting::LightMap;
    use crate::logic::chunk_manager::ChunkManager;

    // Sand to x = 24, the sea past it, and a lone tree on the dune for
    // something to land on.
    let cell = |x: i32, y: usize, z: i32| -> BlockId {
        let trunk = x == 12 && z == 20;
        let crown = (10..=14).contains(&x) && (18..=22).contains(&z);
        match (x >= 24, y) {
            (_, 0) => BLOCK_STONE,
            (false, 1..=3) => BLOCK_SAND,
            (true, 1) => BLOCK_SAND,
            (true, 2..=3) => BLOCK_WATER,
            (false, 4) if !crown => BLOCK_GRASS,
            (false, 4..=7) if trunk => BLOCK_LOG,
            (false, 8..=10) if crown => BLOCK_LEAVES,
            _ => BLOCK_AIR,
        }
    };
    let mut chunks = ChunkManager::new(4);
    for cx in 0..3 {
        for cz in 0..3 {
            let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
            for lz in 0..CHUNK_SIZE_Z {
                for lx in 0..CHUNK_SIZE_X {
                    for y in 0..12 {
                        blocks[Chunk::index(lx, y, lz)] = cell(
                            cx * CHUNK_SIZE_X as i32 + lx as i32,
                            y,
                            cz * CHUNK_SIZE_Z as i32 + lz as i32,
                        );
                    }
                }
            }
            chunks.insert(Chunk { pos: ChunkPos::new(cx, cz), blocks });
        }
    }
    let mut light = LightMap::new();
    for cx in 0..3 {
        for cz in 0..3 {
            light.load_chunk(&chunks, ChunkPos::new(cx, cz));
        }
    }
    let (mut terrain, mut terrain_indices) = (Vec::new(), Vec::new());
    for cx in 0..3 {
        for cz in 0..3 {
            let pos = ChunkPos::new(cx, cz);
            let mut cache = crate::engine::mesh::Neighbourhood::default();
            cache.fill(pos, &chunks, &light);
            let mut mesh = crate::engine::mesh::MeshBuffers::default();
            crate::engine::mesh::build_mesh(pos, &cache, &layers, &primitive_shared::worldgen::WorldGen::new(0), &mut mesh);
            let base = terrain.len() as u32;
            for mut vertex in mesh.vertices.iter().copied() {
                vertex.position[0] += (cx * CHUNK_SIZE_X as i32) as f32;
                vertex.position[2] += (cz * CHUNK_SIZE_Z as i32) as f32;
                terrain.push(vertex);
            }
            terrain_indices.extend(mesh.indices.iter().map(|i| i + base));
        }
    }
    let sky = wgpu::Color { r: 0.62, g: 0.74, b: 0.9, a: 1.0 };

    // species, centre, yaw, speed across, rise, turn, beat
    let bird = |species: Species, at: Vec3, yaw: f32, speed: f32, rise: f32, turning: f32, beat: f32| {
        let (mut v, mut i) = (Vec::new(), Vec::new());
        crate::logic::animal_model::build(
            species,
            at,
            yaw,
            crate::logic::animal_model::Motion {
                walked: beat,
                speed,
                rise,
                beat,
                turning,
                ..Default::default()
            },
            &layers,
            (15, 0),
            &mut v,
            &mut i,
        );
        (v, i)
    };
    // Each picture is the terrain plus one or two birds, so nothing in it
    // hides the pose being looked at.
    /// A bird in a scene: what it is, where, its facing, its speed
    /// across, its rise, how fast it is turning, and where it is in its
    /// beat. Named so the table below reads as rows rather than as a
    /// tuple nobody can count the fields of.
    type Flier = (Species, Vec3, f32, f32, f32, f32, f32);
    let scenes: [(&str, Vec<Flier>, Vec3, Vec3); 5] = [
        // Off the sand and climbing: nose up, wings at the top of a hard
        // beat, legs just drawn in.
        (
            "take_off",
            vec![(Species::Gull, Vec3::new(18.0, 6.6, 20.0), 0.6, 4.5, 3.2, 0.0, 0.26)],
            Vec3::new(15.6, 6.9, 17.6),
            Vec3::new(18.0, 6.7, 20.0),
        ),
        // Circling: three gulls on one wheel, each banked into its own
        // turn, which is the shot that says "bank" and not "lean".
        (
            "circling",
            vec![
                (Species::Gull, Vec3::new(20.0, 11.0, 18.0), 1.2, 6.0, 0.9, 1.5, 0.4),
                (Species::Gull, Vec3::new(26.0, 12.4, 23.0), 2.6, 6.4, -0.6, 1.1, 4.7),
                (Species::Gull, Vec3::new(23.0, 10.2, 27.0), 4.1, 5.6, 0.4, -1.3, 8.2),
            ],
            Vec3::new(17.0, 10.0, 15.0),
            Vec3::new(23.0, 11.3, 22.5),
        ),
        // Gliding down: wings held out and still, nose down, legs up.
        (
            "gliding",
            vec![(Species::Gull, Vec3::new(28.0, 9.0, 20.0), 3.3, 6.2, -2.4, 0.2, 6.0)],
            Vec3::new(25.6, 9.6, 17.6),
            Vec3::new(28.0, 9.0, 20.0),
        ),
        // The flare onto the crown of the tree: reared, tail fanned, feet
        // out in front. The one a player sees closest.
        (
            "landing",
            vec![(Species::Fowl, Vec3::new(15.4, 12.2, 20.0), 3.1, 3.0, -0.9, -0.3, 2.2)],
            Vec3::new(17.8, 12.6, 17.8),
            Vec3::new(15.4, 12.1, 20.0),
        ),
        // ...and the four of them together, from where a player stands.
        (
            "from_the_beach",
            vec![
                (Species::Gull, Vec3::new(18.0, 6.6, 20.0), 0.6, 4.5, 3.2, 0.0, 0.26),
                (Species::Gull, Vec3::new(26.0, 12.4, 23.0), 2.6, 6.4, -0.6, 1.1, 4.7),
                (Species::Gull, Vec3::new(28.0, 9.0, 20.0), 3.3, 6.2, -2.4, 0.2, 6.0),
                (Species::Fowl, Vec3::new(15.4, 12.2, 20.0), 3.1, 3.0, -0.9, -0.3, 2.2),
            ],
            Vec3::new(11.0, 7.5, 27.0),
            Vec3::new(22.0, 10.0, 21.0),
        ),
    ];
    for (name, birds, eye, at) in scenes {
        let (mut v, mut i) = (terrain.clone(), terrain_indices.clone());
        for (species, centre, yaw, speed, rise, turning, beat) in birds {
            let (bv, bi) = bird(species, centre, yaw, speed, rise, turning, beat);
            let base = v.len() as u32;
            v.extend(bv);
            i.extend(bi.iter().map(|index| index + base));
        }
        let picture = draw_with_particles(device, queue, &textures, &v, &i, &[], &[], eye, at, sky, None);
        let _ = picture.save(format!("{dir}/{name}.png"));
    }
    // **The wings on the ground, either side of a flight**, on the dune's
    // turf (its top is y = 5)
    // (`Motion::wings`): a gull standing on the sand with its wings going
    // out before its feet have left it, and one just down with them still
    // raised over its back as they fold.
    let on_the_sand = Vec3::new(18.0, 5.0 + Species::Gull.height() * 0.5, 20.0);
    for (name, spread) in [("wings_opening_on_the_sand", 0.45), ("wings_out_at_the_touch", 0.95), ("wings_folding_after_the_touch", 0.3)] {
        let (mut v, mut i) = (terrain.clone(), terrain_indices.clone());
        let (mut bv, mut bi) = (Vec::new(), Vec::new());
        crate::logic::animal_model::build(
            Species::Gull,
            on_the_sand,
            0.6,
            crate::logic::animal_model::Motion { wings: Some(spread), ..Default::default() },
            &layers,
            (15, 0),
            &mut bv,
            &mut bi,
        );
        let base = v.len() as u32;
        v.extend(bv);
        i.extend(bi.iter().map(|index| index + base));
        let eye = on_the_sand + Vec3::new(-1.6, 0.7, -1.6);
        let picture = draw_with_particles(device, queue, &textures, &v, &i, &[], &[], eye, on_the_sand, sky, None);
        let _ = picture.save(format!("{dir}/{name}.png"));
    }
    println!("bird-flight pictures in {dir}");
}

/// `draw_terrain_lit`'s scene with the particle pass over it, drawn the
/// way the frame draws particles: blended, depth-tested and not
/// depth-writing, through `particles.wgsl`. One sample, the cutout
/// entry, no items.
#[allow(clippy::too_many_arguments)]
fn draw_with_particles(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    textures: &TextureManager,
    vertices: &[Vertex],
    indices: &[u32],
    particle_vertices: &[crate::engine::particles::ParticleVertex],
    particle_indices: &[u32],
    eye: Vec3,
    at: Vec3,
    backdrop: wgpu::Color,
    hour: Option<f32>,
) -> image::RgbaImage {
    use wgpu::util::DeviceExt;
    const SIZE: u32 = 512;
    let format = wgpu::TextureFormat::Rgba8UnormSrgb;
    let view_m = glam::Mat4::look_at_rh(eye, at, Vec3::Y);
    let proj = glam::Mat4::perspective_rh(95.0f32.to_radians(), 1.0, 0.05, 100.0);
    let mut globals: Globals = bytemuck::Zeroable::zeroed();
    globals.view_proj = (proj * view_m).to_cols_array_2d();
    globals.camera_pos = [eye.x, eye.y, eye.z, 1.0];
    globals.sun = [-0.4, -0.8, -0.3, 1.0];
    globals.sun_color = [1.0, 1.0, 1.0, 1.0];
    globals.fill_color = [1.0, 1.0, 1.0, 1.0];
    globals.extra = [1.0, 0.45, 0.0, 0.0];
    globals.fog_params = [1000.0, 2000.0, crate::settings::ClientSettings::default().ambient_light, 1.0];
    globals.texture_params = [textures.resolution as f32, 0.0, 0.0, 0.0];
    if let Some(time_of_day) = hour {
        let sky = crate::engine::sky::Sky::new(time_of_day, 900.0);
        let (sun, sun_colour, fill) = (sky.sun_direction(), sky.sun_color(), sky.fill_color());
        globals.sun = [sun.x, sun.y, sun.z, sky.sun_intensity()];
        globals.sun_color = [sun_colour.x, sun_colour.y, sun_colour.z, 0.0];
        globals.fill_color = [fill.x, fill.y, fill.z, 0.0];
        let settings = crate::settings::ClientSettings::default();
        globals.extra = [settings.block_light_boost, settings.ambient_occlusion, 0.0, 0.0];
        globals.sky_params = [time_of_day, settings.cloudiness, 0.0, 0.0];
    }
    let globals_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("critter repro globals"),
        contents: bytemuck::bytes_of(&globals),
        usage: wgpu::BufferUsages::UNIFORM,
    });
    let globals_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("critter repro globals layout"),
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
        label: Some("critter repro globals bind"),
        layout: &globals_layout,
        entries: &[wgpu::BindGroupEntry { binding: 0, resource: globals_buffer.as_entire_binding() }],
    });
    let texture_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("critter repro texture layout"),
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
        label: Some("critter repro texture bind"),
        layout: &texture_layout,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&textures.texture_view) },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&textures.sampler) },
        ],
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("critter repro pipeline layout"),
        bind_group_layouts: &[&globals_layout, &texture_layout],
        push_constant_ranges: &[],
    });
    let no_cull = wgpu::PrimitiveState {
        topology: wgpu::PrimitiveTopology::TriangleList,
        strip_index_format: None,
        front_face: wgpu::FrontFace::Ccw,
        cull_mode: None,
        polygon_mode: wgpu::PolygonMode::Fill,
        unclipped_depth: false,
        conservative: false,
    };
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("critter repro chunk shader"),
        source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
    });
    let terrain_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("critter repro terrain pipeline"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: "vs_main",
            buffers: &[Vertex::layout(), Vertex::instance_layout()],
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: "fs_cutout",
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::REPLACE),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: no_cull,
        depth_stencil: Some(wgpu::DepthStencilState {
            format: depth_format(),
            depth_write_enabled: true,
            depth_compare: wgpu::CompareFunction::Less,
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
    });
    let particle_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("critter repro particle shader"),
        source: wgpu::ShaderSource::Wgsl(include_str!("particles.wgsl").into()),
    });
    // `GraphicsState::new`'s particle pipeline, down to the depth write.
    let particle_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("critter repro particle pipeline"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &particle_shader,
            entry_point: "vs_main",
            buffers: &[crate::engine::particles::ParticleVertex::layout()],
        },
        fragment: Some(wgpu::FragmentState {
            module: &particle_shader,
            entry_point: "fs_main",
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: no_cull,
        depth_stencil: Some(wgpu::DepthStencilState {
            format: depth_format(),
            depth_write_enabled: false,
            depth_compare: wgpu::CompareFunction::Less,
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
    });
    let buffers = |label: &str, v: &[u8], i: &[u8]| {
        (
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents: v,
                usage: wgpu::BufferUsages::VERTEX,
            }),
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents: i,
                usage: wgpu::BufferUsages::INDEX,
            }),
        )
    };
    let terrain = (!indices.is_empty())
        .then(|| buffers("critter repro terrain", bytemuck::cast_slice(vertices), bytemuck::cast_slice(indices)));
    let particles = (!particle_indices.is_empty()).then(|| {
        buffers("critter repro particles", bytemuck::cast_slice(particle_vertices), bytemuck::cast_slice(particle_indices))
    });
    let instance_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("critter repro instance"),
        contents: bytemuck::cast_slice(&[[0.0f32, 0.0, 0.0, 0.0]]),
        usage: wgpu::BufferUsages::VERTEX,
    });
    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("critter repro target"),
        size: wgpu::Extent3d { width: SIZE, height: SIZE, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let depth = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("critter repro depth"),
        size: wgpu::Extent3d { width: SIZE, height: SIZE, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: depth_format(),
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let (target_view, depth_view) = (target.create_view(&Default::default()), depth.create_view(&Default::default()));
    let mut encoder = device.create_command_encoder(&Default::default());
    {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("critter repro pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &target_view,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(backdrop), store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &depth_view,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        pass.set_bind_group(0, &globals_bind, &[]);
        pass.set_bind_group(1, &texture_bind, &[]);
        if let Some((vertex_buffer, index_buffer)) = &terrain {
            pass.set_pipeline(&terrain_pipeline);
            pass.set_vertex_buffer(0, vertex_buffer.slice(..));
            pass.set_vertex_buffer(1, instance_buffer.slice(..));
            pass.set_index_buffer(index_buffer.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..indices.len() as u32, 0, 0..1);
        }
        if let Some((vertex_buffer, index_buffer)) = &particles {
            pass.set_pipeline(&particle_pipeline);
            pass.set_vertex_buffer(0, vertex_buffer.slice(..));
            pass.set_index_buffer(index_buffer.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..particle_indices.len() as u32, 0, 0..1);
        }
    }
    let bytes_per_row = SIZE * 4;
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("critter repro readback"),
        size: (bytes_per_row * SIZE) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    encoder.copy_texture_to_buffer(
        wgpu::ImageCopyTexture { texture: &target, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
        wgpu::ImageCopyBuffer {
            buffer: &readback,
            layout: wgpu::ImageDataLayout { offset: 0, bytes_per_row: Some(bytes_per_row), rows_per_image: Some(SIZE) },
        },
        wgpu::Extent3d { width: SIZE, height: SIZE, depth_or_array_layers: 1 },
    );
    queue.submit(std::iter::once(encoder.finish()));
    let slice = readback.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |result| {
        let _ = tx.send(result);
    });
    device.poll(wgpu::Maintain::Wait);
    rx.recv().expect("map never completed").expect("map failed");
    let data = slice.get_mapped_range().to_vec();
    readback.unmap();
    image::RgbaImage::from_raw(SIZE, SIZE, data).expect("buffer is the right size")
}

/// **No light stripes over a swimmer's head.** The water's picture is a
/// blue field crossed by light dashes -- the sky caught on the wavelets --
/// and it was drawn on the underside of the surface as on its top, at
/// three quarters of the colour. With the lid a block or less over the
/// eye, every dash ran out to the vanishing point: a fan of pale rays
/// across the upper part of every underwater frame, the "светлые полосы
/// под водой" (see `water_glint` in the shader). Counted here as the steps
/// of three levels or more between neighbouring pixels across the top
/// quarter of the frame, where only the lid is: over a thousand with the
/// dashes painted on, none without. Skips without a GPU.
#[test]
fn the_underside_of_the_water_is_not_striped_with_its_glints() {
    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let settings = crate::settings::ClientSettings { anisotropy: 16, fov_degrees: 90.0, ..Default::default() };
    let textures = TextureManager::load(device, queue, assets, settings.anisotropy).expect("textures load");
    let meshes = water_world(textures.face_layers());
    let sky = crate::engine::sky::Sky::new(0.5, 900.0);
    let size = (640u32, 360u32);
    let seats = [("under the lid", Vec3::new(40.5, 8.5, 38.5), 0.0f32, -8.0f32), ("at the shore", Vec3::new(22.5, 8.4, 38.5), 180.0, -15.0)];
    for (name, eye, yaw, pitch) in seats {
        let mut camera = Camera::new(eye.as_dvec3(), size.0 as f32 / size.1 as f32);
        camera.yaw = yaw.to_radians();
        camera.pitch = pitch.to_radians();
        camera.fov_y_radians = settings.fov_degrees.to_radians();
        let png = draw_scene(
            device, queue, &textures, &settings, &camera, &sky, &meshes, size,
            include_str!("shader.wgsl"), None, None, true, 1,
        );
        let luma = |x: u32, y: u32| {
            let p = png.get_pixel(x, y);
            (u32::from(p[0]) * 3 + u32::from(p[1]) * 6 + u32::from(p[2])) / 10
        };
        let steps = (0..size.1 / 4)
            .flat_map(|y| (1..size.0).map(move |x| (x, y)))
            .filter(|&(x, y)| luma(x, y).abs_diff(luma(x - 1, y)) >= 3)
            .count();
        println!("{name}: {steps} steps");
        assert!(steps < 60, "the surface seen from {name} is striped: {steps} steps of three levels across its top quarter");
    }
}

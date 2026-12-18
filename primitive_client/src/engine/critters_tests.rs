use super::*;
use primitive_shared::types::{Chunk, ChunkPos, BLOCK_AIR, BLOCK_GRASS, BLOCK_STONE, BLOCK_WATER, CHUNK_VOLUME};

/// Grass at y = 10 over stone, nine chunks of it; a four-by-four pond
/// at x, z in 0..4 if asked for; a flower on every third cell if asked
/// for.
fn meadow(pond: bool, flowers: bool) -> ChunkManager {
    meadow_with(pond, flowers, &[])
}

/// `meadow`, with some cells written over it afterwards.
fn meadow_with(pond: bool, flowers: bool, cells: &[((i32, i32, i32), BlockId)]) -> ChunkManager {
    let mut chunks = ChunkManager::new(4);
    for cx in -1..=1 {
        for cz in -1..=1 {
            let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
            for lz in 0..16usize {
                for lx in 0..16usize {
                    let (x, z) = (cx * 16 + lx as i32, cz * 16 + lz as i32);
                    for y in 0..10 {
                        blocks[Chunk::index(lx, y, lz)] = BLOCK_STONE;
                    }
                    let water = pond && (0..4).contains(&x) && (0..4).contains(&z);
                    blocks[Chunk::index(lx, 10, lz)] = if water { BLOCK_WATER } else { BLOCK_GRASS };
                    if flowers && !water && (x + 2 * z).rem_euclid(3) == 0 {
                        blocks[Chunk::index(lx, 11, lz)] = types::BLOCK_FLOWER;
                    }
                    for &((cx_, cy_, cz_), block) in cells {
                        if (cx_, cz_) == (x, z) {
                            blocks[Chunk::index(lx, cy_ as usize, lz)] = block;
                        }
                    }
                }
            }
            chunks.insert(Chunk { pos: ChunkPos::new(cx, cz), blocks });
        }
    }
    chunks
}

/// The generator's climate, well into warm.
fn warm() -> f32 {
    primitive_shared::worldgen::CLIMATE_FREEZING + 0.5
}

/// A world time in the middle of summer, at an hour.
fn summer(hour: f32) -> f32 {
    primitive_shared::season::MIDSUMMER_DAY_OF_YEAR.floor() - primitive_shared::season::WORLD_OPENS_ON_DAY + hour
}

#[allow(clippy::too_many_arguments)]
fn run(critters: &mut Critters, chunks: &ChunkManager, player: Vec3, time: f32, temperature: f32, seconds: f32, mut each: impl FnMut(&Critters)) {
    let country = move |_: i32, _: i32, _: i32| (Biome::Swamp, temperature, 1.0);
    let frames = (seconds * 30.0) as usize;
    for frame in 0..frames {
        let around = Surroundings {
            chunks,
            player,
            world_time: time + frame as f32 / 30.0 / 1200.0,
            wet: false,
            country: &country,
            light: &LightMap::new(),
            lantern: false,
        };
        critters.update(&around, 1.0 / 30.0);
        each(critters);
    }
}

#[test]
fn bees_fly_round_a_hive_on_a_warm_day_and_twice_as_many_round_a_robbed_one_and_none_in_the_cold() {
    use primitive_shared::bees::{hive_holding, HIVE_FULL};
    let player = Vec3::new(8.0, 11.0, 12.0);
    let most = |honey: u8, temperature: f32, hour: f32| {
        let trunk = (8, 13, 8);
        let world = meadow_with(false, false, &[(trunk, types::BLOCK_LOG), ((9, 13, 8), hive_holding(honey))]);
        let mut critters = Critters::new();
        let mut most = 0;
        run(&mut critters, &world, player, summer(hour), temperature, 20.0, |c| {
            for bee in c.live.iter().filter(|b| b.kind == Kind::Bee && !b.leaving) {
                assert!(
                    (bee.position.as_vec3() - bee.home).length() < 3.5,
                    "a bee from a calm hive wandered {:.1} blocks off",
                    (bee.position.as_vec3() - bee.home).length()
                );
            }
            most = most.max(c.count(Kind::Bee));
        });
        most
    };
    let calm = most(HIVE_FULL, warm(), 0.5);
    assert!(calm > 0, "a full hive on a summer noon had no bees round it");
    assert!(most(0, warm(), 0.5) > calm, "a robbed hive had no more bees than a full one");
    let cold = primitive_shared::worldgen::CLIMATE_FREEZING - 0.05;
    assert_eq!(most(HIVE_FULL, cold, 0.5), 0, "bees flew on a freezing day");
    assert_eq!(most(HIVE_FULL, warm(), 0.95), 0, "bees flew at night");
}

#[test]
fn the_small_life_never_outnumbers_its_caps() {
    let world = meadow(true, true);
    let mut critters = Critters::new();
    for hour in [0.5, 0.85, 0.1] {
        run(&mut critters, &world, Vec3::new(8.0, 11.0, 8.0), summer(hour), warm(), 40.0, |c| {
            assert!(c.count(Kind::Butterfly) <= MAX_BUTTERFLIES);
            assert!(c.count(Kind::Firefly) <= MAX_FIREFLIES);
        });
    }
}

/// **The small life is voxels too**: every edge of every body and wing a
/// whole number of texels (`logic::voxel_grid` holds the models of the
/// world to the same; these are drawn as particles and it cannot see
/// them). The firefly's halo is light and is let off.
#[test]
fn every_bee_bat_and_butterfly_is_a_whole_number_of_texels() {
    let chunks = meadow(false, false);
    let light = LightMap::new();
    let layers = FaceLayers::empty_for_test();
    let mut critters = Critters::new();
    for (kind, state) in [
        (Kind::Butterfly, State::Resting),
        (Kind::Butterfly, State::Flying),
        (Kind::Bee, State::Flying),
        (Kind::Bat, State::Resting),
        (Kind::Bat, State::Flying),
    ] {
        let c = Critter { kind, state, facing: 0.7, phase: 0.3, ..critters.blank(Vec3::new(3.3, 12.1, 2.7)) };
        critters.add(c);
    }
    let _ = &chunks;
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    critters.build_into(Vec3::ZERO, Vec3::X, Vec3::Y, &layers, &light, &mut vertices, &mut indices);
    assert!(!vertices.is_empty(), "nothing was drawn");
    for quad in vertices.chunks_exact(4) {
        for k in 0..2 {
            let a = Vec3::from_array(quad[k].position);
            let b = Vec3::from_array(quad[k + 1].position);
            let texels = (b - a).length() * 16.0;
            assert!((texels - texels.round()).abs() < 0.02 && texels.round() >= 1.0, "an edge {texels:.3} texels long");
        }
    }
}

#[test]
fn butterflies_keep_to_the_flowers_by_day_and_are_gone_after_dark() {
    let world = meadow(false, true);
    let mut critters = Critters::new();
    let player = Vec3::new(8.0, 11.0, 8.0);
    let mut seen = 0;
    run(&mut critters, &world, player, summer(0.5), warm(), 30.0, |c| {
        for b in c.live.iter().filter(|b| b.kind == Kind::Butterfly && b.state != State::Fleeing && !b.leaving) {
            let flower = b.home;
            assert!(
                (b.position.as_vec3() - flower).with_y(0.0).length() < 4.5,
                "a butterfly has wandered {:.1} blocks from its flower",
                (b.position.as_vec3() - flower).with_y(0.0).length()
            );
        }
        seen = seen.max(c.count(Kind::Butterfly));
    });
    assert!(seen > 0, "a meadow in flower at noon in summer had no butterflies");
    run(&mut critters, &world, player, summer(0.9), warm(), 8.0, |_| {});
    assert_eq!(critters.count(Kind::Butterfly), 0, "butterflies stayed out after dark");
}

#[test]
fn fireflies_come_out_on_a_warm_evening_and_not_in_the_cold_or_the_day() {
    let world = meadow(true, false);
    let player = Vec3::new(8.0, 11.0, 8.0);
    let count = |time: f32, temperature: f32| {
        let mut critters = Critters::new();
        let mut most = 0;
        run(&mut critters, &world, player, time, temperature, 20.0, |c| most = most.max(c.count(Kind::Firefly)));
        most
    };
    assert!(count(summer(0.85), warm()) > 0, "no fireflies over a warm swamp at dusk");
    assert_eq!(count(summer(0.5), warm()), 0, "fireflies at noon");
    let cold = primitive_shared::worldgen::CLIMATE_FREEZING - 0.05;
    assert_eq!(count(summer(0.85), cold), 0, "fireflies on a freezing night");
}

#[test]
fn a_butterfly_keeps_its_distance_from_someone_who_runs_at_it() {
    let world = meadow(false, true);
    let mut critters = Critters::new();
    run(&mut critters, &world, Vec3::new(8.0, 11.0, 8.0), summer(0.5), warm(), 20.0, |_| {});
    let target = critters
        .live
        .iter()
        .find(|c| c.kind == Kind::Butterfly && !c.leaving)
        .copied()
        .expect("a butterfly to run at");
    let country = |_: i32, _: i32, _: i32| (Biome::Plains, warm(), 1.0);
    let start = target.position.as_vec3() + Vec3::new(-6.0, 0.0, 0.0);
    let mut fled = false;
    for frame in 0..60 {
        // Seven blocks a second, straight at where it was.
        let player = start + Vec3::new(7.0 * frame as f32 / 30.0, 0.0, 0.0);
        let around = Surroundings {
            chunks: &world,
            player,
            world_time: summer(0.5),
            wet: false,
            country: &country,
            light: &LightMap::new(),
            lantern: false,
        };
        critters.update(&around, 1.0 / 30.0);
        if let Some(b) = critters.live.iter().find(|c| c.id == target.id) {
            fled |= b.state == State::Fleeing;
        }
    }
    assert!(fled, "a butterfly let somebody run straight at it without moving");
}

#[test]
fn fireflies_never_rise_over_a_savanna_waterhole_and_still_rise_over_a_meadow_pond() {
    // "откуда светлячки в саванне?" The same warm summer dusk and the
    // same pond, asked as three countries: the savanna and the beach get
    // none however long they are watched, a meadow pond still lights up.
    let world = meadow(true, false);
    let player = Vec3::new(8.0, 11.0, 8.0);
    let most = |biome: Biome| {
        let country = move |_: i32, _: i32, _: i32| (biome, warm(), 1.0);
        let mut critters = Critters::new();
        let mut most = 0;
        // Two minutes: a pond's bank is a few columns in a ring of
        // fourteen hundred, so a half-minute watch can miss it honestly.
        for frame in 0..(30 * 120) {
            let around = Surroundings {
                chunks: &world,
                player,
                world_time: summer(0.85) + frame as f32 / 30.0 / 1200.0,
                wet: false,
                    country: &country,
                light: &LightMap::new(),
                lantern: false,
            };
            critters.update(&around, 1.0 / 30.0);
            most = most.max(critters.count(Kind::Firefly));
        }
        most
    };
    assert_eq!(most(Biome::Savanna), 0, "fireflies over a waterhole in the savanna");
    assert_eq!(most(Biome::Beach), 0, "fireflies on a salt shore");
    assert!(most(Biome::Plains) > 0, "no fireflies over a warm meadow pond at dusk");
}

/// One frame of the pool for a player at `player`, at a summer `hour`, in a
/// warm swamp unless `country` says otherwise.
fn dusk_frame(critters: &mut Critters, chunks: &ChunkManager, player: Vec3, hour: f32, country: &dyn Fn(i32, i32, i32) -> (Biome, f32, f32)) {
    let around = Surroundings { chunks, player, world_time: summer(hour), wet: false, country, light: &LightMap::new(), lantern: false };
    critters.update(&around, 1.0 / 30.0);
}

fn warm_swamp(_: i32, _: i32, _: i32) -> (Biome, f32, f32) {
    (Biome::Swamp, warm(), 1.0)
}

/// **"Светлячки появляются только возле игрока и это прям заметно"**: a
/// player walking thirty blocks across a warm swamp at dusk moves none of the
/// fireflies -- every one this walker sees is, on every frame, exactly where
/// the same firefly is for somebody who stood still the whole time at the
/// start of the walk, short of the few parted round either of them.
///
/// They used to be put down in a ring round the player and forgotten behind
/// them, so a walk along a ditch was a lit ring walking with the walker.
#[test]
fn walking_thirty_blocks_moves_none_of_the_fireflies() {
    let world = meadow(true, false);
    let start = Vec3::new(-10.0, 11.0, 8.0);
    let (mut walker, mut stayer) = (Critters::new(), Critters::new());
    let (mut compared, mut seen_by_walker) = (0usize, std::collections::HashSet::new());
    // Ten seconds' walk at three blocks a second, after three standing.
    for frame in 0..(13 * 30) {
        let walked = ((frame as f32 / 30.0 - 3.0).max(0.0) * 3.0).min(30.0);
        let here = start + Vec3::new(walked, 0.0, 0.0);
        dusk_frame(&mut walker, &world, here, 0.85, &warm_swamp);
        dusk_frame(&mut stayer, &world, start, 0.85, &warm_swamp);
        let clear = |p: glam::DVec3| [here, start].iter().all(|player| (p - (*player + Vec3::Y).as_dvec3()).length() > f64::from(FIREFLY_ROOM) + 0.5);
        for fly in walker.shown.iter().filter(|fly| clear(fly.position)) {
            seen_by_walker.insert(fly.id);
            if let Some(same) = stayer.shown.iter().find(|other| other.id == fly.id) {
                assert!(
                    (same.position - fly.position).length() < 1e-9,
                    "{walked:.1} blocks into the walk a firefly is at {:?} for the walker and {:?} for one who stood still",
                    fly.position,
                    same.position
                );
                compared += 1;
            }
        }
    }
    assert!(compared > 1000, "only {compared} sightings of one firefly by both: the walk proves nothing");
    assert!(seen_by_walker.len() > 10, "the walker saw only {} fireflies", seen_by_walker.len());
}

/// **A glade is where the ground puts it, whoever is looking**: two players
/// thirty blocks apart in the same swamp find the same glades in every square
/// both have surveyed -- the same place, the same number of fireflies -- and a
/// third arriving on another evening finds them again. Where a glade is is a
/// function of its square and the ground in it (`survey`), never of where the
/// player stood when it was read.
#[test]
fn a_glade_is_where_the_ground_puts_it_whoever_looks_and_on_every_evening() {
    let world = meadow(true, false);
    let pool = |player: Vec3, hour: f32| {
        let mut critters = Critters::new();
        for _ in 0..(4 * 30) {
            dusk_frame(&mut critters, &world, player, hour, &warm_swamp);
        }
        critters
    };
    let (west, east, next_evening) = (pool(Vec3::new(-12.0, 11.0, 8.0), 0.85), pool(Vec3::new(18.0, 11.0, 8.0), 0.85), pool(Vec3::new(4.0, 11.0, 20.0), 1.88));
    let mut shared = 0;
    for (square, glade) in &west.glades {
        for other in [&east, &next_evening] {
            if let Some(theirs) = other.glades.get(square) {
                let place = |g: &Option<Glade>| g.map(|g| (g.at, g.flies, g.seed));
                assert_eq!(place(glade), place(theirs), "square {square:?} is a different glade from two places");
                shared += 1;
            }
        }
    }
    assert!(shared > 40, "only {shared} squares surveyed from both places");
    assert!(west.glades.values().flatten().count() > 3, "a warm swamp with hardly a glade in it");
}

/// **Seen from across the meadow a glade's fireflies come up as it is
/// walked towards, and never start at a ring round the player**: walking
/// straight at the pond from sixty blocks off, every firefly is first drawn
/// faint -- under a tenth of what it will be -- and grows by no more than a
/// twentieth a frame. It used to appear whole, six to twenty-two blocks from
/// the walker, wherever the walker happened to be.
#[test]
fn a_glade_s_fireflies_fade_in_with_distance_rather_than_appear_round_the_player() {
    let world = meadow(true, false);
    let plains = |_: i32, _: i32, _: i32| (Biome::Plains, warm(), 1.0);
    let mut critters = Critters::new();
    let mut last: std::collections::HashMap<(u32, u32), f32> = std::collections::HashMap::new();
    let mut nearest_first = f32::MAX;
    for frame in 0..(20 * 30) {
        // Two seconds standing far off for the evening to come up, then
        // walking at three blocks a second.
        let walked = ((frame as f32 / 30.0 - 2.0).max(0.0) * 3.0).min(58.0);
        let player = Vec3::new(62.0 - walked, 11.0, 2.0);
        dusk_frame(&mut critters, &world, player, 0.85, &plains);
        for fly in &critters.shown {
            let before = last.get(&fly.id).copied();
            match before {
                None => {
                    assert!(fly.presence < 0.1, "a firefly came into being at {:.2} of itself", fly.presence);
                    nearest_first = nearest_first.min((fly.position - player.as_dvec3()).length() as f32);
                }
                Some(before) => assert!(fly.presence - before < 0.05, "a firefly brightened from {before:.2} to {:.2} in a frame", fly.presence),
            }
            last.insert(fly.id, fly.presence);
        }
    }
    assert!(!last.is_empty(), "no fireflies at the pond at all");
    assert!(nearest_first > GLADE_FULL, "a firefly first appeared {nearest_first:.1} blocks from the walker");
}

#[test]
fn a_butterfly_in_a_dark_cell_is_drawn_dark_and_one_in_the_open_is_not() {
    // "лягушки игнорируют освещение": every critter was drawn with a
    // constant full-sky light word. The frogs that found it are the
    // server's now, and the rule is everybody's: one butterfly resting
    // in the open and one in a sealed pocket in the rock under it, each
    // built alone; the light word is the low sixteen bits of `packed`,
    // the layer the rest.
    let mut world = meadow(false, false);
    let mut chunk = world.get(ChunkPos::new(0, 0)).unwrap().clone();
    chunk.set(3, 5, 3, BLOCK_AIR);
    world.insert(chunk);
    let mut light = LightMap::new();
    for cx in -1..=1 {
        for cz in -1..=1 {
            light.load_chunk(&world, ChunkPos::new(cx, cz));
        }
    }
    let words = |at: Vec3| {
        let mut critters = Critters::new();
        let butterfly = Critter { kind: Kind::Butterfly, state: State::Resting, ..critters.blank(at) };
        critters.add(butterfly);
        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        let layers = FaceLayers::empty_for_test();
        critters.build_into(Vec3::ZERO, Vec3::X, Vec3::Y, &layers, &light, &mut vertices, &mut indices);
        assert!(!vertices.is_empty(), "no butterfly drawn at {at:?}");
        vertices.iter().map(|v| v.packed & 0xFFFF).collect::<Vec<u32>>()
    };
    let dark = pack_light(0, 0, 3, 0);
    for word in words(Vec3::new(3.5, 5.0, 3.5)) {
        assert_eq!(word, dark, "a butterfly shut in the rock was drawn with light word {word:#x}");
    }
    let open = pack_light(15, 0, 3, 0);
    for word in words(Vec3::new(8.5, 11.0, 8.5)) {
        assert_eq!(word, open, "a butterfly in the open was drawn with light word {word:#x}");
    }
}

/// What the pool costs a frame, full.
///
/// ```text
/// cargo test -p primitive_client --lib what_the_small_life_costs_a_frame -- --ignored --nocapture
/// ```
#[test]
#[ignore = "a measurement, not an assertion"]
fn what_the_small_life_costs_a_frame() {
    let world = meadow(true, true);
    let mut critters = Critters::new();
    let player = Vec3::new(8.0, 11.0, 8.0);
    run(&mut critters, &world, player, summer(0.85), warm(), 60.0, |_| {});
    let layers = FaceLayers::empty_for_test();
    let light = LightMap::new();
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    let country = |_: i32, _: i32, _: i32| (Biome::Swamp, warm(), 1.0);
    let started = std::time::Instant::now();
    const FRAMES: u32 = 600;
    for _ in 0..FRAMES {
        let around = Surroundings { chunks: &world, player, world_time: summer(0.85), wet: false, country: &country, light: &light, lantern: false };
        critters.update(&around, 1.0 / 60.0);
        vertices.clear();
        indices.clear();
        critters.build_into(Vec3::ZERO, Vec3::X, Vec3::Y, &layers, &light, &mut vertices, &mut indices);
    }
    println!(
        "critters: {} alive, {:.1} us a frame to think and build, {} vertices",
        critters.len(),
        started.elapsed().as_secs_f64() * 1e6 / FRAMES as f64,
        vertices.len()
    );
}

/// The light over a test world, worked out as the game does.
fn lit(chunks: &ChunkManager) -> LightMap {
    let mut light = LightMap::new();
    for cx in -1..=1 {
        for cz in -1..=1 {
            light.load_chunk(chunks, ChunkPos::new(cx, cz));
        }
    }
    light
}

/// `run`, with the world's light and a torch in the hand or not, and the
/// bats' cap asserted every frame.
#[allow(clippy::too_many_arguments)]
fn run_lit(
    critters: &mut Critters,
    chunks: &ChunkManager,
    light: &LightMap,
    player: Vec3,
    time: f32,
    lantern: bool,
    seconds: f32,
    mut each: impl FnMut(&Critters),
) {
    let country = |_: i32, _: i32, _: i32| (Biome::Plains, warm(), 1.0);
    for frame in 0..(seconds * 30.0) as usize {
        let around = Surroundings {
            chunks,
            player,
            world_time: time + frame as f32 / 30.0 / 1200.0,
            wet: false,
            country: &country,
            light,
            lantern,
        };
        critters.update(&around, 1.0 / 30.0);
        assert!(critters.count(Kind::Bat) <= MAX_BATS, "{} bats, over the cap", critters.count(Kind::Bat));
        each(critters);
    }
}

/// A sealed cavern in the stone under the meadow: air at y = 3..=7 over
/// twenty blocks square, with the stone and the turf -- three courses --
/// over it.
fn cavern() -> ChunkManager {
    let mut cells = Vec::new();
    for x in -6..14 {
        for z in -6..14 {
            for y in 3..=7 {
                cells.push(((x, y, z), BLOCK_AIR));
            }
        }
    }
    meadow_with(false, false, &cells)
}

/// A stone hill from x = 10 to 30 with a gallery two wide and two high
/// driven into it from its west face at z = 4..=5, nineteen blocks deep:
/// light at the mouth, dark at the back.
fn hill_with_a_gallery() -> ChunkManager {
    let mut cells = Vec::new();
    for x in 10..=30 {
        for z in -4..=12 {
            for y in 11..=15 {
                let gallery = x <= 28 && (4..=5).contains(&z) && y <= 12;
                if !gallery {
                    cells.push(((x, y, z), BLOCK_STONE));
                }
            }
        }
    }
    meadow_with(false, false, &cells)
}

#[test]
fn bats_live_only_in_dark_hollows_under_the_ground_and_never_on_the_surface() {
    let cave = cavern();
    let light = lit(&cave);
    let mut critters = Critters::new();
    let mut most = 0;
    run_lit(&mut critters, &cave, &light, Vec3::new(4.5, 3.0, 4.5), summer(0.95), false, 30.0, |c| {
        for bat in c.live.iter().filter(|b| b.kind == Kind::Bat) {
            let sky = sky_light(&light, bat.position.as_vec3());
            assert!(sky.is_some_and(|sky| sky <= BAT_DARK_SKY), "a bat in the cavern at {:?} is in sky light {sky:?}", bat.position);
        }
        most = most.max(c.count(Kind::Bat));
    });
    assert!(most > 0, "a player in a dark cavern at midnight met no bats");

    // The same world without the hollow, walked at midnight and at dusk.
    let field = meadow(false, false);
    let light = lit(&field);
    for hour in [0.95, 0.78, 0.5] {
        let mut critters = Critters::new();
        run_lit(&mut critters, &field, &light, Vec3::new(8.0, 11.0, 8.0), summer(hour), false, 20.0, |c| {
            assert_eq!(c.count(Kind::Bat), 0, "a bat over a meadow with no cave under it, at hour {hour}");
        });
    }

    // A dark hut on the meadow -- one course of roof -- is not a cave.
    let mut hut = Vec::new();
    for x in 4..=12 {
        for z in 4..=12 {
            hut.push(((x, 14, z), BLOCK_STONE));
            if x == 4 || x == 12 || z == 4 || z == 12 {
                for y in 11..14 {
                    hut.push(((x, y, z), BLOCK_STONE));
                }
            }
        }
    }
    let barn = meadow_with(false, false, &hut);
    let light = lit(&barn);
    let mut critters = Critters::new();
    run_lit(&mut critters, &barn, &light, Vec3::new(8.5, 11.0, 8.5), summer(0.95), false, 20.0, |c| {
        assert_eq!(c.count(Kind::Bat), 0, "bats roosting under a hut's one course of roof");
    });
}

#[test]
fn at_dusk_bats_stream_out_of_a_cave_mouth_and_at_noon_the_open_has_none() {
    let hill = hill_with_a_gallery();
    let light = lit(&hill);
    let in_front = Vec3::new(8.5, 11.0, 4.5);

    let mut critters = Critters::new();
    let mut emerged = 0;
    let mut out_in_the_open = false;
    run_lit(&mut critters, &hill, &light, in_front, summer(0.76), false, 40.0, |c| {
        for bat in c.live.iter().filter(|b| b.kind == Kind::Bat) {
            assert_eq!(bat.state, State::Emerging, "a bat out of its roost at dusk that is not leaving the cave");
            out_in_the_open |= bat.position.x < 10.0;
        }
        emerged = emerged.max(c.count(Kind::Bat));
    });
    assert!(emerged > 0, "no bats came out of a dark gallery at dusk");
    assert!(out_in_the_open, "the bats at dusk never got out of the hill");

    let mut critters = Critters::new();
    run_lit(&mut critters, &hill, &light, in_front, summer(0.5), false, 40.0, |c| {
        assert_eq!(c.count(Kind::Bat), 0, "bats in front of a cave at noon");
    });

    // ...and at noon, inside, there is a colony, and it keeps to the dark.
    let mut critters = Critters::new();
    let mut inside = 0;
    run_lit(&mut critters, &hill, &light, Vec3::new(24.5, 11.0, 4.5), summer(0.5), false, 40.0, |c| {
        for bat in c.live.iter().filter(|b| b.kind == Kind::Bat) {
            let sky = sky_light(&light, bat.position.as_vec3());
            assert!(
                sky.is_some_and(|sky| sky <= BAT_DARK_SKY + 2),
                "a roosting bat at noon strayed to {:?}, sky light {sky:?}",
                bat.position
            );
        }
        inside = inside.max(c.count(Kind::Bat));
    });
    assert!(inside > 0, "no colony at the dark back of the gallery");
}

#[test]
fn a_roosting_colony_goes_up_round_a_player_and_from_further_off_round_a_torch() {
    let cave = cavern();
    let light = lit(&cave);
    let mut critters = Critters::new();
    let corner = Vec3::new(-5.5, 3.0, -5.5);
    run_lit(&mut critters, &cave, &light, corner, summer(0.5), false, 30.0, |_| {});
    let hanging = critters
        .live
        .iter()
        .find(|c| c.kind == Kind::Bat && c.state == State::Resting)
        .copied()
        .expect("no bat hanging in a dark cavern at noon after half a minute");
    // A player whose head is eight blocks off: past a bat's wariness of a
    // person, inside its wariness of a torch.
    let eight_off = hanging.position.as_vec3() + Vec3::new(8.0, 0.0, 0.0) - Vec3::Y * 1.5;
    let state = |critters: &Critters| critters.live.iter().find(|c| c.id == hanging.id).map(|c| c.state);
    run_lit(&mut critters, &cave, &light, eight_off, summer(0.5), false, 1.0, |_| {});
    assert_eq!(state(&critters), Some(State::Resting), "a bat took flight from a player eight blocks off in the dark");
    run_lit(&mut critters, &cave, &light, eight_off, summer(0.5), true, 1.0, |_| {});
    assert_ne!(state(&critters), Some(State::Resting), "a bat hung on with a torch eight blocks off");
}

/// The closest two bats of one state come, and how far the colony's
/// bats lie on average from their own middle.
fn crowding(c: &Critters, state: impl Fn(State) -> bool) -> Option<(f32, f32, usize)> {
    let bats: Vec<Vec3> =
        c.live.iter().filter(|b| b.kind == Kind::Bat && !b.leaving && state(b.state)).map(|b| b.position.as_vec3()).collect();
    if bats.len() < 3 {
        return None;
    }
    let middle = bats.iter().copied().sum::<Vec3>() / bats.len() as f32;
    let spread = bats.iter().map(|b| (*b - middle).length()).sum::<f32>() / bats.len() as f32;
    let mut closest = f32::INFINITY;
    for (i, a) in bats.iter().enumerate() {
        for b in &bats[i + 1..] {
            closest = closest.min((*a - *b).length());
        }
    }
    Some((closest, spread, bats.len()))
}

/// **"летучие мыши скапливаются в одном пикселе"**: a colony flying in
/// a gallery too narrow for most of its wander points came down on the
/// one point every refused wander fell back to -- its home -- and hung
/// there as a single dark speck with wings. Five minutes of night in
/// the gallery and in the open cavern, every frame looked at.
#[test]
fn a_colony_never_collapses_to_one_point_in_flight_or_at_its_roost() {
    for (name, world, player, by_day) in [
        ("gallery", hill_with_a_gallery(), Vec3::new(14.5, 11.0, 4.5), Vec3::new(24.5, 11.0, 4.5)),
        ("cavern", cavern(), Vec3::new(-5.5, 3.0, -5.5), Vec3::new(-5.5, 3.0, -5.5)),
    ] {
        let light = lit(&world);
        let mut critters = Critters::new();
        let (mut frames, mut huddled, mut tightest) = (0usize, 0usize, f32::INFINITY);
        run_lit(&mut critters, &world, &light, player, summer(0.95), false, 300.0, |c| {
            if let Some((closest, spread, _)) = crowding(c, |s| matches!(s, State::Flying | State::Fleeing)) {
                frames += 1;
                tightest = tightest.min(spread);
                if closest < 0.12 {
                    huddled += 1;
                }
            }
        });
        println!("{name}: {frames} frames of a flying colony, {huddled} with two bats in one place, tightest spread {tightest:.2}");
        assert!(frames > 0, "no colony flew in the {name} at night");
        assert!(tightest > 0.25, "the colony in the {name} drew in to {tightest:.2} of a block about its middle");
        assert!(
            (huddled as f32) < frames as f32 * 0.05,
            "two bats of the colony in the {name} were in one place in {huddled} of {frames} frames"
        );

        // By day, hung from the roof: side by side, never one on another.
        let mut critters = Critters::new();
        let mut hung = 0usize;
        run_lit(&mut critters, &world, &light, by_day, summer(0.5), false, 120.0, |c| {
            let hanging: Vec<Vec3> =
                c.live.iter().filter(|b| b.kind == Kind::Bat && b.state == State::Resting).map(|b| b.position.as_vec3()).collect();
            for (i, a) in hanging.iter().enumerate() {
                for b in &hanging[i + 1..] {
                    assert!((*a - *b).length() >= BAT_HANG_APART - 1e-3, "two bats hung {:.3} apart at {a:?}", (*a - *b).length());
                }
            }
            hung = hung.max(hanging.len());
        });
        println!("{name}: at most {hung} hanging at once");
        // The gallery's colony roosts at its dark back, too close to
        // anywhere a player can stand in the dark to stay hung; the
        // cavern's is left alone.
        if name == "cavern" {
            assert!(hung >= 3, "no colony hung from the roof of the {name} by day");
        }
    }
}

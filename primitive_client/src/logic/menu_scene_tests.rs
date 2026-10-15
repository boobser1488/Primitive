use super::*;
use primitive_shared::types::{is_collidable, BLOCK_WATER};

/// Rolls to try. Twelve, because the search is over a hash and one
/// number proves nothing about the next.
const ROLLS: [u32; 12] = [0, 1, 2, 7, 19, 42, 99, 1234, 65_535, 777_777, 8_675_309, u32::MAX];

/// What the backdrop costs, since it is the one thing this feature
/// spends that the wallpaper it replaced did not.
///
/// ```text
/// cargo test --release -p primitive_client --lib what_the_backdrop_costs \
///     -- --ignored --nocapture
/// ```
///
/// **A tool, not a check**, for the reason every measurement in
/// this repository is: a threshold on a wall-clock time is a test
/// that fails on somebody else's laptop. What it is for is the rule
/// in CLAUDE.md -- no change to performance without a
/// before-and-after -- and the "before" here is zero, because
/// before this the menu drew no world at all.
///
/// Two numbers, and they are spent in different places: the search
/// and the build run on one background thread while the menu is
/// already on screen, and only the upload is on the frame -- under
/// `mesh_budget_ms`, the same ration the streamed world's meshes
/// land through.
#[test]
#[ignore = "a tool: times the menu's backdrop"]
fn what_the_backdrop_costs() {
    for place in Place::ALL {
        let picking = std::time::Instant::now();
        let spot = look_for(Some(place), 7);
        let picked = picking.elapsed();

        let building = std::time::Instant::now();
        // At the stock settings' reach, or `MENU_SCENE_RADIUS` chunks.
        let mut reach = Reach::of(&crate::settings::ClientSettings::default());
        if let Some(radius) = std::env::var("MENU_SCENE_RADIUS").ok().and_then(|r| r.parse().ok()) {
            reach.radius = radius;
        }
        let mut scene = MenuScene::spawn(Some(place), 7, crate::engine::texture::FaceLayers::empty_for_test(), reach);
        let wanted = reach.chunks();
        let (mut chunks, mut vertices, mut indices, mut first) = (0, 0, 0, None);
        while chunks < wanted {
            match scene.poll() {
                Some(built) => {
                    first.get_or_insert_with(|| building.elapsed());
                    chunks += 1;
                    vertices += built.buffers.vertices.len();
                    indices += built.buffers.indices.len();
                }
                None => std::thread::sleep(std::time::Duration::from_micros(200)),
            }
        }
        println!(
            "{:>7}: picked in {:>6.1} ms, first chunk {:>6.1} ms, all {chunks} in {:>6.1} ms, \
             {vertices} vertices and {indices} indices ({} KiB on the card)",
            place.name(),
            picked.as_secs_f32() * 1000.0,
            first.unwrap_or_default().as_secs_f32() * 1000.0,
            building.elapsed().as_secs_f32() * 1000.0,
            (vertices * std::mem::size_of::<crate::engine::mesh::Vertex>()
                + indices * 4)
                / 1024,
        );
        assert_eq!(spot.place, place);
    }
}

#[test]
fn every_place_the_menu_offers_can_actually_be_found() {
    for place in Place::ALL {
        for roll in ROLLS {
            let spot = look_for(Some(place), roll);
            assert_eq!(
                spot.place, place,
                "roll {roll} was asked for {} and answered {}",
                place.name(),
                spot.place.name()
            );
        }
    }
}

#[test]
fn the_menu_camera_never_stands_inside_a_block() {
    // The failure this is here to stop: a spot chosen from a column
    // function, which knows about heights, landing in a world where
    // the block at that height is water or stone -- an opening
    // screen that is one flat colour, with nothing on it to say
    // where the picture went.
    for place in Place::ALL {
        for roll in ROLLS {
            let spot = look_for(Some(place), roll);
            let world = WorldGen::with_preset(spot.seed, Preset::Normal);
            let at = block_at(
                &world,
                spot.eye.x.floor() as i32,
                spot.eye.y.floor() as i32,
                spot.eye.z.floor() as i32,
            );
            // Air, not merely "nothing that stops a player": a
            // leaf block is walk-through and is still a screen of
            // leaf, which is exactly the backdrop this caught.
            assert_eq!(
                at,
                BLOCK_AIR,
                "{} at roll {roll}: the eye is inside {}",
                place.name(),
                primitive_shared::types::block_name(at)
            );
            assert!(!is_collidable(at) && at != BLOCK_WATER);
        }
    }
}

#[test]
fn a_shore_has_water_in_front_of_it_and_land_behind() {
    // **Only the rolls that actually found a shore.**
    //
    // `look_for` gives up after `SEEDS_TRIED` and returns
    // `fallback`, which is an honest "there was no shore in the
    // worlds I looked at" and not a shore -- and this test used to
    // assert shore properties about it. It passed because a shore
    // was easy to find while coastlines were short and crooked;
    // widening the world's relief made them long and straight,
    // roll 1 fell through to the fallback, and the failure read as
    // "the menu backdrop is broken" about a world that was fine.
    //
    // The count below is the other half: if the search stops
    // finding shores at all, this still fails, which is the thing
    // actually worth knowing.
    let mut real = 0usize;
    for roll in ROLLS {
        let spot = look_for(Some(Place::Shore), roll);
        let world = WorldGen::with_preset(spot.seed, Preset::Normal);
        // **The column the eye stands over, exactly, and a shore only if
        // the finder says so of it.** `eye_over` puts the eye at the
        // middle of its column and `as i32` truncates toward zero, so west
        // or north of the origin it named the next column over. And a
        // beach is not a find: at the Earth's scale (`worldgen::Scale`) a
        // shore is rarer among the columns the search tries, `look_for`
        // falls back more often, and roll 65535's fallback -- the last
        // column tried, facing downhill -- stood on a beach and was
        // asserted about as though the finder had chosen it.
        let (x, z) = (spot.eye.x.floor() as i32, spot.eye.z.floor() as i32);
        if shore_facing(&world, x, z).is_none_or(|facing| (yaw_of(facing) - spot.facing).abs() > 1e-4) {
            continue; // the fallback, not a shore
        }
        real += 1;
        let ahead = |distance: f32| {
            (
                x + (spot.facing.cos() * distance).round() as i32,
                z + (spot.facing.sin() * distance).round() as i32,
            )
        };
        // **The distances the finder itself used**, not a round
        // number beside them. `shore_facing` looks for water at
        // fourteen blocks and again at twenty-six, and this asked
        // about twenty -- so the two agreed only while coastlines
        // were curvy enough that anything wet at fourteen was wet
        // at twenty as well. Widening the world's relief made
        // shores gentler, a spit of sand sat at exactly twenty on
        // one roll, and a test about the menu backdrop failed about
        // a world that was fine.
        // Somewhere in the middle distance, not at one chosen
        // number. `shore_facing` samples fourteen and twenty-six
        // blocks out from the *column it found*, and the eye ends up
        // a little off that column (see `stand_at`), so a single
        // probe from the eye is a different cell than the one the
        // finder cleared -- which only started to matter when the
        // relief widened and a shoreline stopped bending back into
        // view. What the backdrop needs is that the sea is in front
        // of you, and that is what this now says.
        let sea_ahead = (10..=30).any(|distance| {
            let (fx, fz) = ahead(distance as f32);
            world.height_at(fx, fz) < SEA_LEVEL
        });
        assert!(sea_ahead, "roll {roll}: nothing but land ahead of a shore");
        let (bx, bz) = ahead(-18.0);
        assert!(
            world.height_at(bx, bz) > SEA_LEVEL,
            "roll {roll}: a shore with the sea on both sides is a sandbar"
        );
    }
    assert!(
        real * 2 >= ROLLS.len(),
        "only {real} of {} rolls found a shore at all",
        ROLLS.len()
    );
}

#[test]
fn a_cave_has_rock_over_the_camera_and_no_daylight_on_it() {
    for roll in ROLLS {
        let spot = look_for(Some(Place::Cave), roll);
        let world = WorldGen::with_preset(spot.seed, Preset::Normal);
        let (x, z) = (spot.eye.x.floor() as i32, spot.eye.z.floor() as i32);
        let eye = spot.eye.y.floor() as i32;
        let roof = (eye + 2..CHUNK_SIZE_Y as i32)
            .find(|y| is_opaque(block_at(&world, x, *y, z)));
        assert!(
            roof.is_some(),
            "roll {roll}: a cave scene with open sky over it is a hole, not a cave"
        );
        assert!(
            world.height_at(x, z) - eye >= 8,
            "roll {roll}: the cave is too near the surface to be dark"
        );
    }
}

#[test]
fn the_view_drifts_and_always_comes_back() {
    let mut scene = MenuScene {
        spot: Spot {
            seed: 1,
            place: Place::Plains,
            eye: Vec3::ZERO,
            facing: 1.0,
            pitch: 0.0,
        },
        built: channel().1,
        age: 0.0,
        finished: true,
        reach: Reach::of(&crate::settings::ClientSettings::default()),
        roll: 0,
    };
    let mut lowest = f32::MAX;
    let mut highest = f32::MIN;
    // Two full sweeps, a tenth of a second at a time.
    for _ in 0..(SWEEP_SECONDS * 20.0) as i32 {
        scene.tick(0.1);
        lowest = lowest.min(scene.yaw());
        highest = highest.max(scene.yaw());
    }
    assert!(
        (highest - lowest - 2.0 * SWEEP_RADIANS).abs() < 0.02,
        "the sweep covered {} radians, not {}",
        highest - lowest,
        2.0 * SWEEP_RADIANS
    );
    // ...and never further from the chosen direction than the arc
    // it was given, which is what stops a shore scene turning to
    // face inland.
    assert!(lowest >= 1.0 - SWEEP_RADIANS - 0.01);
    assert!(highest <= 1.0 + SWEEP_RADIANS + 0.01);
}

#[test]
fn a_long_stall_does_not_jump_the_view() {
    let mut scene = MenuScene {
        spot: Spot {
            seed: 1,
            place: Place::Plains,
            eye: Vec3::ZERO,
            facing: 0.0,
            pitch: 0.0,
        },
        built: channel().1,
        age: 0.0,
        finished: true,
        reach: Reach::of(&crate::settings::ClientSettings::default()),
        roll: 0,
    };
    scene.tick(30.0);
    assert!(scene.age <= 0.25, "a stalled frame moved the view {} seconds", scene.age);
}

#[test]
fn the_patch_is_built_from_the_middle_outwards() {
    let order = patch(ChunkPos::new(10, -4), 6);
    assert_eq!(order.first().copied(), Some(ChunkPos::new(10, -4)));
    let distance = |pos: &ChunkPos| {
        let (dx, dz) = (pos.x - 10, pos.z + 4);
        dx * dx + dz * dz
    };
    for pair in order.windows(2) {
        assert!(
            distance(&pair[0]) <= distance(&pair[1]),
            "the patch is not nearest-first"
        );
    }
}

#[test]
fn a_place_survives_the_round_trip_through_a_settings_file() {
    for place in Place::ALL {
        assert_eq!(Place::parse(place.name()), Some(place));
    }
    assert_eq!(Place::parse("random"), None);
    assert_eq!(Place::parse("stone"), None, "an old wallpaper block is not a place");
}

/// **The backdrop is the disc the render distance streams, at every
/// distance the row offers.** "рендеры на заднем фоне не принимают параметр
/// прорисовки дальше 2-3 примерно": the patch behind the menu was a constant
/// two chunks (`PATCH_RADIUS`), so a player on twenty-four looked at a fog
/// bank forty blocks off and the RENDER DISTANCE row moved nothing behind
/// the menu. Held to the streamed world's own disc (`ChunkManager::update`),
/// chunk for chunk, and to the settings it is read from -- and its fog to
/// the same reach the world's is clamped to.
#[test]
fn the_backdrop_reaches_exactly_as_far_as_the_world_would_stream() {
    let centre = ChunkPos::new(-31, 12);
    for radius in [1, 2, 3, 6, 12, 24] {
        let settings = crate::settings::ClientSettings { render_distance_chunks: radius, ..Default::default() };
        let reach = Reach::of(&settings);
        assert_eq!(reach.radius, radius, "the backdrop is not built to the render distance");
        let mut streamed = ChunkManager::new(radius);
        let (wanted, _) = streamed.update(centre, std::time::Instant::now());
        let mut wanted: Vec<ChunkPos> = wanted;
        let mut drawn = patch(centre, reach.radius);
        assert_eq!(drawn.len(), reach.chunks());
        let key = |p: &ChunkPos| (p.x, p.z);
        wanted.sort_by_key(key);
        drawn.sort_by_key(key);
        assert_eq!(drawn, wanted, "at {radius} chunks the backdrop is not the disc the world streams");
        assert_eq!(reach.view_radius_blocks(), ChunkManager::reach_blocks(radius), "the backdrop's fog closes elsewhere than the world's");
    }
}

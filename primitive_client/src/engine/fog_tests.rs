use super::*;
use primitive_shared::types::{
    BlockId, Chunk, ChunkPos, BLOCK_AIR, BLOCK_LEAVES, BLOCK_STONE, BLOCK_WATER, CHUNK_SIZE_X,
    CHUNK_SIZE_Z, CHUNK_VOLUME,
};

fn sky_at(time: f32) -> Sky {
    Sky::new(time, 600.0)
}

#[test]
fn a_storm_hides_the_outer_chunks_in_a_darker_horizon() {
    let settings = ClientSettings::default();
    let mut sky = sky_at(0.5);
    sky.set_weather(primitive_shared::weather::Weather::Storm);
    for _ in 0..600 {
        sky.tick(0.05);
    }
    let fog = Fog::for_frame(&settings, &sky, 12, true, None);
    let (start, end) = settings.fog_range(12);
    assert!(fog.end < end - 16.0 && fog.start < start * 0.6);
    let fair_haze = Fog::color(&sky, None, settings.lighting);
    assert!(fog.color.max_element() < fair_haze.max_element() * 0.6);
}

/// A 3x3 patch of loaded chunks around the origin, all air, with a
/// floor -- everything under an open sky until a test roofs part of
/// it over.
///
/// Nine chunks rather than one because the ring of samples reaches
/// six blocks out, and a fixture one chunk wide would answer "not
/// loaded" -- which is "open sky" -- for a third of the ring
/// wherever the eye stood near an edge. That is the fixture lying
/// about the thing under test.
fn open_world() -> ChunkManager {
    let mut chunks = ChunkManager::new(4);
    for cz in -1..=1 {
        for cx in -1..=1 {
            let mut chunk = Chunk {
                pos: ChunkPos::new(cx, cz),
                blocks: vec![BLOCK_AIR; CHUNK_VOLUME],
            };
            for lz in 0..CHUNK_SIZE_Z {
                for lx in 0..CHUNK_SIZE_X {
                    chunk.set(lx, 0, lz, BLOCK_STONE);
                }
            }
            chunks.insert(chunk);
        }
    }
    chunks
}

/// Lays `block` over a square of `half_width` blocks either side of
/// the origin, at height `y`.
fn roof_over(chunks: &mut ChunkManager, half_width: i32, y: usize, block: BlockId) {
    let mut patched: Vec<primitive_shared::packed::PackedChunk> = Vec::new();
    for cz in -1..=1 {
        for cx in -1..=1 {
            let pos = ChunkPos::new(cx, cz);
            let mut chunk = chunks.get(pos).expect("fixture chunk").clone();
            for lz in 0..CHUNK_SIZE_Z {
                for lx in 0..CHUNK_SIZE_X {
                    let gx = cx * CHUNK_SIZE_X as i32 + lx as i32;
                    let gz = cz * CHUNK_SIZE_Z as i32 + lz as i32;
                    if gx.abs() <= half_width && gz.abs() <= half_width {
                        chunk.set(lx, y, lz, block);
                    }
                }
            }
            patched.push(chunk);
        }
    }
    for chunk in patched {
        chunks.insert(chunk);
    }
}

/// Where the fraction settles, given a world -- the smoothing run
/// out rather than sampled once, because one frame of it is by
/// design nowhere near the answer.
fn settled(chunks: &ChunkManager, eye: Vec3) -> f32 {
    let mut under = Underground::default();
    // Six seconds of frames: eight time constants, which is as
    // settled as an exponential gets before the float stops caring.
    let mut at = 0.0;
    for _ in 0..360 {
        at = under.advance(chunks, eye, 1.0 / 60.0);
    }
    at
}

#[test]
fn a_deep_cave_is_under_ground_and_a_ravine_in_the_open_is_not() {
    // The whole reason this is not a height test. Both eyes are at
    // the same depth; one has rock over it and one has sky.
    let mut roofed = open_world();
    roof_over(&mut roofed, 30, 40, BLOCK_STONE);
    assert!(
        settled(&roofed, Vec3::new(0.5, 10.0, 0.5)) > 0.99,
        "rock overhead in every direction is as under ground as it gets"
    );
    assert_eq!(
        settled(&open_world(), Vec3::new(0.5, 10.0, 0.5)),
        0.0,
        "a cut in the ground open to the sky is not a cave"
    );
}

#[test]
fn a_canopy_is_not_a_roof_and_a_pane_of_water_is_not_either() {
    // The same rule the server shelters a player from rain with:
    // a forest is outdoors, and so is the bottom of a pond. Get this
    // wrong and every wood in the game goes black at midday.
    let mut leaves = open_world();
    roof_over(&mut leaves, 30, 40, BLOCK_LEAVES);
    assert_eq!(settled(&leaves, Vec3::new(0.5, 10.0, 0.5)), 0.0);

    let mut pond = open_world();
    roof_over(&mut pond, 30, 40, BLOCK_WATER);
    assert_eq!(settled(&pond, Vec3::new(0.5, 10.0, 0.5)), 0.0);
}

#[test]
fn a_hut_is_not_a_cave_but_a_hall_is() {
    // A player under their own roof is looking out of a window at a
    // world that has to still be there. The line is the width of the
    // ring: a nine-block hut is a hut, and a hall thirty across is
    // somewhere the sky genuinely cannot be seen from.
    let mut hut = open_world();
    roof_over(&mut hut, 4, 20, BLOCK_STONE);
    assert_eq!(settled(&hut, Vec3::new(0.5, 10.0, 0.5)), 0.0);

    let mut hall = open_world();
    roof_over(&mut hall, 15, 20, BLOCK_STONE);
    assert!(settled(&hall, Vec3::new(0.5, 10.0, 0.5)) > 0.99);
}

#[test]
fn the_mouth_of_a_cave_still_looks_out_at_daylight() {
    // Half the ring open is a mouth, an overhang or a ledge, and
    // there is one fog colour a frame -- so blackening it there
    // would black out the sky that is visible through the opening.
    let mut mouth = open_world();
    // Roofed on one side of the eye only.
    let mut patched: Vec<primitive_shared::packed::PackedChunk> = Vec::new();
    for cz in -1..=1 {
        for cx in -1..=1 {
            let pos = ChunkPos::new(cx, cz);
            let mut chunk = mouth.get(pos).expect("fixture chunk").clone();
            for lz in 0..CHUNK_SIZE_Z {
                for lx in 0..CHUNK_SIZE_X {
                    let gx = cx * CHUNK_SIZE_X as i32 + lx as i32;
                    if gx < 0 {
                        chunk.set(lx, 20, lz, BLOCK_STONE);
                    }
                }
            }
            patched.push(chunk);
        }
    }
    for chunk in patched {
        mouth.insert(chunk);
    }
    assert_eq!(settled(&mouth, Vec3::new(0.5, 10.0, 0.5)), 0.0);
}

#[test]
fn walking_into_a_cave_darkens_over_seconds_rather_than_frames() {
    // A fog that switched would flicker under every ledge; a fog
    // that fades by a fixed share per *frame* would darken twice as
    // fast on a machine drawing twice as many.
    let mut slow = Underground::default();
    let mut fast = Underground::default();
    let mut after_a_second_at_30 = 0.0;
    let mut after_a_second_at_240 = 0.0;
    for _ in 0..30 {
        after_a_second_at_30 = slow.approach(1.0, 1.0 / 30.0);
    }
    for _ in 0..240 {
        after_a_second_at_240 = fast.approach(1.0, 1.0 / 240.0);
    }
    assert!(
        (after_a_second_at_30 - after_a_second_at_240).abs() < 0.01,
        "one second of walking is one second of walking: {after_a_second_at_30} vs {after_a_second_at_240}"
    );
    assert!(
        after_a_second_at_30 < 0.95,
        "a second should not be most of the way there"
    );

    // A frame that stalled -- a load, a resume, a breakpoint -- must
    // not be a jump cut.
    let mut stalled = Underground::default();
    assert!(
        stalled.approach(1.0, 30.0) < 0.95,
        "a long frame is still a frame"
    );
}

#[test]
fn out_of_doors_the_fog_is_not_touched_at_all() {
    // The surface is the case that must not move: a fraction of
    // zero has to leave the frame bit-identical, or every meadow in
    // the game pays for a mechanic about caves.
    let settings = ClientSettings::default();
    for hour in [0.0, 0.25, 0.5, 0.75] {
        for underwater in [None, Some(WaterTint::PLAIN)] {
            let plain = Fog::for_frame(&settings, &sky_at(hour), 12, true, underwater);
            let mut same = plain;
            same.go_underground(0.0);
            assert_eq!(same, plain, "at {hour} the open air moved");
        }
    }
}

#[test]
fn under_ground_the_distance_is_black_and_much_nearer() {
    let settings = ClientSettings::default();
    let surface = Fog::for_frame(&settings, &sky_at(0.5), 12, true, None);
    let mut cave = surface;
    cave.go_underground(1.0);
    assert!(cave.end < surface.end, "the cave has to close the world in");
    assert!(cave.start < cave.end, "the fog starts after it ends");
    assert!(
        cave.color.length() < 0.01,
        "distance under ground is the colour of nothing, not of the sky"
    );

    // Half way in it is half way there, rather than either end.
    let mut halfway = surface;
    halfway.go_underground(0.5);
    assert!(halfway.end < surface.end && halfway.end > cave.end);
    assert!(halfway.color.length() < surface.color.length());
    assert!(halfway.color.length() > cave.color.length());
}

#[test]
fn a_cave_never_hands_back_more_view_than_the_open_air_had() {
    // At a short render distance the surface fog is already nearer
    // than the cave's own range, and walking into a cave must not be
    // a way to see further than the setting allows.
    let settings = ClientSettings::default();
    for chunks in [2, 4, 8, 16, 24] {
        let surface = Fog::for_frame(&settings, &sky_at(0.5), chunks, true, None);
        let mut cave = surface;
        cave.go_underground(1.0);
        assert!(
            cave.end <= surface.end,
            "at {chunks} chunks the cave pushed the fade out to {} from {}",
            cave.end,
            surface.end
        );
        assert!(cave.start >= 0.0 && cave.start < cave.end);
    }
}

#[test]
fn the_fog_switch_is_still_a_switch_under_ground() {
    // The colour is not only the fog's -- the frame is cleared to it
    // and the sky is drawn from it -- so a black one with the haze
    // switched off would be a black sky nobody asked for.
    let settings = ClientSettings::default();
    let off = Fog::for_frame(&settings, &sky_at(0.5), 12, false, None);
    let mut still_off = off;
    still_off.go_underground(1.0);
    assert_eq!(still_off, off, "F is a switch, and it was off");
}

#[test]
fn a_flooded_cave_is_dark_water_at_the_range_of_water() {
    // Two claims about the same frame: the water decides how far
    // anything can be seen, and the rock decides that no daylight is
    // arriving to make it green.
    let settings = ClientSettings::default();
    let lake = Fog::for_frame(&settings, &sky_at(0.5), 12, true, Some(WaterTint::PLAIN));
    let mut flooded = lake;
    flooded.go_underground(1.0);
    assert_eq!(flooded.end, lake.end, "the water's range is the water's");
    assert_eq!(flooded.start, lake.start);
    assert!(flooded.color.length() < lake.color.length());
}

#[test]
fn night_on_the_surface_and_a_cave_at_noon_are_not_the_same_picture() {
    // Midnight sky is already almost black, so if the *colour* were
    // the whole mechanic it would be invisible after dark. What says
    // "cave" at any hour is that the distance closes in: at night on
    // the surface the far hills are still drawn, and underground
    // they are not.
    let settings = ClientSettings::default();
    let midnight = Fog::for_frame(&settings, &sky_at(0.0), 12, true, None);
    let mut cave = Fog::for_frame(&settings, &sky_at(0.5), 12, true, None);
    cave.go_underground(1.0);
    assert!(
        cave.end < midnight.end * 0.5,
        "a cave has to be a nearer world than a dark one: {} vs {}",
        cave.end,
        midnight.end
    );

    let mut cave_at_night = midnight;
    cave_at_night.go_underground(1.0);
    assert!(cave_at_night.end < midnight.end);
}

#[test]
fn there_is_no_sunset_in_a_lake_or_at_the_end_of_a_tunnel() {
    // The glow is daylight on a horizon, and neither place has one.
    let settings = ClientSettings {
        lighting: crate::engine::lighting::Quality::High,
        ..ClientSettings::default()
    };
    let sunset = sky_at(0.75);
    let open = Fog::for_frame(&settings, &sunset, 12, true, None);
    assert!(open.glow.w > 0.5 && open.haze.length() > 0.1, "the open air lost its sunset");

    let lake = Fog::for_frame(&settings, &sunset, 12, true, Some(WaterTint::PLAIN));
    assert_eq!((lake.glow, lake.haze), (glam::Vec4::ZERO, glam::Vec4::ZERO), "orange in a lake");

    let mut tunnel = open;
    tunnel.go_underground(1.0);
    assert_eq!(tunnel.glow.w, 0.0, "the far end of a tunnel glows");
    assert_eq!(tunnel.haze, glam::Vec4::ZERO);
}

#[test]
fn under_water_the_range_collapses_and_the_colour_changes() {
    let settings = ClientSettings::default();
    let air = Fog::for_frame(&settings, &sky_at(0.5), 12, true, None);
    let water = Fog::for_frame(&settings, &sky_at(0.5), 12, true, Some(WaterTint::PLAIN));

    assert!(water.end < air.end, "water should close the world in");
    assert!(water.start < water.end);
    assert_ne!(water.color, air.color);
    assert_eq!(water.color, WaterTint::PLAIN.murk());
    // ...and it is *this* water and not one colour for every water.
    let marsh = WaterTint { chill: 0.35, silt: 0.0, depth: 1.0 };
    let bog = Fog::for_frame(&settings, &sky_at(0.5), 12, true, Some(marsh));
    assert_ne!(bog.color, water.color, "a marsh and a lake are the same murk");
}

/// **A lake at night is as dark as the night over it.** The colour
/// under water was a constant, and the murk mixes up to 85% of every
/// fragment toward it: at midnight the world above was black and the
/// water a bright teal box. Held as the property -- under water is never
/// brighter than the same hour's air -- and with noon left exactly where
/// every other measurement of the water was taken.
#[test]
fn under_water_at_night_is_no_brighter_than_the_night_over_it() {
    let settings = ClientSettings::default();
    for quality in crate::engine::lighting::Quality::ALL {
        let settings = ClientSettings { lighting: quality, ..settings.clone() };
        let noon = Fog::for_frame(&settings, &sky_at(0.5), 12, true, Some(WaterTint::PLAIN));
        assert_eq!(noon.color, WaterTint::PLAIN.murk(), "noon moved at {quality:?}");
        for hour in [0.0, 0.1, 0.9, 0.95] {
            let water = Fog::for_frame(&settings, &sky_at(hour), 12, true, Some(WaterTint::PLAIN));
            let air = Fog::for_frame(&settings, &sky_at(hour), 12, true, None);
            assert!(
                water.color.length() <= air.color.length(),
                "at {hour} ({quality:?}) the water {:?} is brighter than the air {:?}",
                water.color,
                air.color
            );
            assert!(water.color.length() < noon.color.length() * 0.25, "at {hour} the water is lit like day");
        }
    }
}

#[test]
fn the_colour_follows_the_sky_rather_than_being_a_grey() {
    // The whole trick: terrain has to fade into the horizon, so the
    // fog is the sky's own colour and changes with the hour.
    let settings = ClientSettings::default();
    let noon = Fog::for_frame(&settings, &sky_at(0.5), 12, true, None);
    let midnight = Fog::for_frame(&settings, &sky_at(0.0), 12, true, None);
    assert_ne!(noon.color, midnight.color);
    assert!(noon.color.length() > midnight.color.length(), "night is darker");
}

#[test]
fn distance_culling_is_offered_only_where_it_is_free() {
    let settings = ClientSettings::default();
    let plain = Fog::for_frame(&settings, &sky_at(0.5), 12, true, None);
    assert_eq!(plain.cull_distance(), Some(plain.end));

    // Off: nothing is invisible at distance any more.
    assert_eq!(
        Fog::for_frame(&settings, &sky_at(0.5), 12, false, None).cull_distance(),
        None
    );
    // Under water the terrain and the sky finish on one colour now
    // (`UNDERWATER`), so the cull is free there too -- which is what
    // stopped a swimmer drawing the whole disc to paint it flat. The
    // GPU half of that claim is
    // `under_water_the_terrain_past_the_fog_is_the_colour_of_the_sky_behind_it`.
    let lake = Fog::for_frame(&settings, &sky_at(0.5), 12, true, Some(WaterTint::PLAIN));
    assert_eq!(lake.cull_distance(), Some(lake.end));
    // ...but not with F pressed: the murk still dims the far bed, and
    // without the fog it never lands on the sky's colour.
    assert_eq!(
        Fog::for_frame(&settings, &sky_at(0.5), 12, false, Some(WaterTint::PLAIN)).cull_distance(),
        None
    );
    // ...and not in a flooded cave, for the cave's reason below.
    let mut flooded = lake;
    flooded.go_underground(1.0);
    assert_eq!(flooded.cull_distance(), None);
    // ...and under ground they do not agree either, in the way that
    // shows: the culled wall would be replaced by the sky pass, sun
    // and clouds and all, sixty blocks below the grass.
    let mut cave = plain;
    cave.go_underground(1.0);
    assert_eq!(cave.cull_distance(), None);
    // Even a little way under, because a little way under is already
    // a range shorter than the world that is loaded.
    let mut ledge = plain;
    ledge.go_underground(0.05);
    assert_eq!(ledge.cull_distance(), None);
}

#[test]
fn the_fade_never_outlives_the_terrain() {
    // At a render distance of eight the streamed disc stops 107 blocks
    // out at its nearest, and a fade that ran to 121 would have open
    // sky under its last eighth. The range is laid out against that
    // reach now, so it is finished there before any clamp is asked.
    let settings = ClientSettings::default();
    let mut fog = Fog::for_frame(&settings, &sky_at(0.5), 8, true, None);
    let reach = ChunkManager::reach_blocks(8);
    assert!(fog.end <= reach, "the fade ends at {} past the disc at {reach}", fog.end);
    // The clamp still matters where something nearer ends the world:
    // the menu's patch of scenery is eighty blocks across.
    let unclamped = fog.end;
    fog.clamp_to(60.0);
    assert!(fog.end < unclamped, "the fade was not pulled in");
    assert_eq!(fog.end, 60.0);
    assert!(fog.start < fog.end, "the fog starts after it ends");
    assert!(fog.start >= 0.0);

    // A reach further out than the fade already is changes nothing:
    // the player's own setting is the shorter of the two and stays.
    let mut wide = Fog::for_frame(&settings, &sky_at(0.5), 8, true, None);
    wide.clamp_to(10_000.0);
    assert_eq!(wide.end, unclamped);
    // ...and neither does nonsense.
    let mut junk = Fog::for_frame(&settings, &sky_at(0.5), 8, true, None);
    junk.clamp_to(f32::NAN);
    junk.clamp_to(-5.0);
    assert_eq!(junk.end, unclamped);
}

#[test]
fn the_fog_leaves_most_of_the_distance_clear_and_is_done_where_the_world_ends() {
    // **"24 looks like 10 to 15, and the fog hides half of it."** The
    // fog began at 55% of `render distance x 16` -- 211 blocks of the
    // 362 the disc reaches at 24 -- so the tint started thirteen chunks
    // out. Stated as the two things a render distance has to mean, at
    // every distance the row offers: nothing is tinted before the
    // share of the reach the settings name, and the fade is complete
    // exactly where the streamed world ends -- not before it, which
    // throws away terrain that was loaded, and not after it, which is
    // the line round the edge of the world.
    let settings = ClientSettings::default();
    for chunks in 4..=crate::settings::MAX_RENDER_DISTANCE {
        let reach = ChunkManager::reach_blocks(chunks);
        let fog = Fog::for_frame(&settings, &sky_at(0.5), chunks, true, None);
        assert_eq!(fog.end, reach, "at {chunks} chunks the fog ends at {} and the world at {reach}", fog.end);
        assert!(
            fog.start >= reach * settings.fog_start_share - 1e-3,
            "at {chunks} chunks the fog begins at {} of {reach}",
            fog.start
        );
        assert!(fog.start < fog.end);
    }
    // At the report's own distance, in the report's terms: the fog does
    // not begin before the three-quarter mark.
    let at_24 = Fog::for_frame(&settings, &sky_at(0.5), 24, true, None);
    assert!(at_24.start / 16.0 > 16.0, "the fog begins {} chunks out at 24", at_24.start / 16.0);
}

#[test]
fn an_old_settings_file_does_not_bring_the_old_fog_back() {
    // Every file ever saved says `fog_start_ratio = 0.55`. Those keys
    // mean a share of a distance the world never reaches, and read as
    // the new share they would put the old fog straight back -- so
    // they are a different name and are ignored.
    let old: ClientSettings = toml::from_str(
        "render_distance_chunks = 24\nfog_start_ratio = 0.550000011920929\nfog_end_ratio = 0.949999988079071\n",
    )
    .expect("a file from before the share must still parse");
    assert_eq!(old.fog_start_share, ClientSettings::default().fog_start_share);
}

#[test]
fn the_range_widens_with_the_render_distance() {
    // Fog that ends at a fixed distance is fog that hides the world
    // on a machine that could draw it.
    let settings = ClientSettings::default();
    let near = Fog::for_frame(&settings, &sky_at(0.5), 4, true, None);
    let far = Fog::for_frame(&settings, &sky_at(0.5), 16, true, None);
    assert!(far.end > near.end);
    assert!(far.start > near.start);
}

#[test]
fn smoke_closes_the_view_in_and_colours_it_even_with_the_haze_off() {
    let settings = ClientSettings::default();
    let sky = sky_at(12.0);
    let clear = Fog::for_frame(&settings, &sky, 12, true, None);
    let mut smoky = clear;
    smoky.fill_with_smoke(1.0);
    assert!(smoky.end <= SMOKE_END + 1e-3, "full smoke still sees {} blocks", smoky.end);
    assert!((smoky.color - SMOKE).length() < 1e-3);
    let mut off = Fog::for_frame(&settings, &sky, 12, false, None);
    off.fill_with_smoke(1.0);
    assert!(off.enabled && off.end <= SMOKE_END + 1e-3, "switching haze off hid the smoke");
    let mut none = clear;
    none.fill_with_smoke(0.0);
    assert_eq!(none, clear, "no smoke changed the fog");
    let mut under = Fog::for_frame(&settings, &sky, 12, true, Some(WaterTint::PLAIN));
    let water = under;
    under.fill_with_smoke(1.0);
    assert_eq!(under, water, "smoke got under the water");
}

#[test]
fn the_dawn_mist_closes_the_view_without_closing_it_to_a_room() {
    let settings = ClientSettings::default();
    let sky = sky_at(12.0);
    let clear = Fog::for_frame(&settings, &sky, 12, true, None);
    let mut misty = clear;
    misty.lie_as_mist(1.0);
    assert!(misty.end < clear.end, "the mist did not close the view at all");
    assert!(
        misty.end > SMOKE_END * 4.0,
        "the mist closed in like a smoky hut: {} blocks",
        misty.end
    );
    // Half as thick is nearer than nothing and further than all of
    // it: a mist that stepped on would be a wall between two frames.
    let mut half = clear;
    half.lie_as_mist(0.5);
    assert!(half.end > misty.end && half.end < clear.end);
    // Nothing hangs on a mist, so a player who turned the haze off
    // keeps it off -- unlike the smoke, which is a warning.
    let mut off = Fog::for_frame(&settings, &sky, 12, false, None);
    let was = off;
    off.lie_as_mist(1.0);
    assert_eq!(off, was, "the mist turned the distance haze back on");
    let mut under = Fog::for_frame(&settings, &sky, 12, true, Some(WaterTint::PLAIN));
    let water = under;
    under.lie_as_mist(1.0);
    assert_eq!(under, water, "the mist got under the water");
}

/// Vivid brings the fog's start in under a low sun and leaves its end --
/// where the terrain meets the sky -- where it was; every other step and
/// every other hour is untouched.
#[test]
fn vivid_draws_the_fog_closer_at_dawn_and_dusk_and_nowhere_else() {
    use crate::engine::lighting::Quality;
    let fog = |quality, hour| {
        let settings = ClientSettings { lighting: quality, ..ClientSettings::default() };
        Fog::for_frame(&settings, &sky_at(hour), 12, true, None)
    };
    for hour in [0.0, 0.25, 0.5, 0.745, 0.76] {
        for quality in [Quality::Simple, Quality::Balanced, Quality::High] {
            assert_eq!(fog(quality, hour).start, fog(Quality::Balanced, 0.5).start, "{quality:?} moved the fog at {hour}");
        }
        assert_eq!(fog(Quality::Vivid, hour).end, fog(Quality::Balanced, hour).end, "Vivid moved the fog's end at {hour}");
    }
    assert_eq!(fog(Quality::Vivid, 0.5).start, fog(Quality::Balanced, 0.5).start, "Vivid moved noon's fog");
    assert_eq!(fog(Quality::Vivid, 0.0).start, fog(Quality::Balanced, 0.0).start, "Vivid moved midnight's fog");
    let sunset = fog(Quality::Vivid, 0.75).start;
    assert!(sunset < fog(Quality::Balanced, 0.75).start * 0.8, "Vivid's sunset fog starts at {sunset}");
}

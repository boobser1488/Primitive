// Cobblestone rather than stone: dressed stone stopped being
// placeable when it stopped being breakable by hand, and these
// tests need a block a player can actually put down.
use super::*;
use primitive_shared::types::{BLOCK_COBBLESTONE, BLOCK_WATER};

fn cfg() -> AntiCheatSettings {
    AntiCheatSettings::default()
}

fn empty_world() -> World {
    // No chunks cached => every `cached_block` is None => the
    // world-aware checks stay neutral, which is what we want when
    // testing the purely kinematic rules.
    World::new(1, 64)
}

/// A world with a floor of cobble at y = 19 and one half-height
/// block -- a campfire -- standing on it at x = 1.
fn world_with_a_campfire() -> World {
    use primitive_shared::types::{Chunk, ChunkPos, BLOCK_AIR, BLOCK_CAMPFIRE, CHUNK_VOLUME};
    let world = World::new(1, 64);
    let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
    for z in 0..16 {
        for x in 0..16 {
            blocks[Chunk::index(x, 19, z)] = BLOCK_COBBLESTONE;
        }
    }
    blocks[Chunk::index(1, 20, 1)] = BLOCK_CAMPFIRE;
    world.insert(Chunk {
        pos: ChunkPos::new(0, 0),
        blocks,
    });
    world
}

/// A world with a floor of cobble at y = 19, sixteen blocks either way.
fn a_floor() -> World {
    use primitive_shared::types::{Chunk, ChunkPos, BLOCK_AIR, CHUNK_VOLUME};
    let world = World::new(1, 64);
    for (cx, cz) in [(0, 0), (1, 0), (2, 0), (3, 0)] {
        let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
        for z in 0..16 {
            for x in 0..16 {
                blocks[Chunk::index(x, 19, z)] = BLOCK_COBBLESTONE;
            }
        }
        world.insert(Chunk { pos: ChunkPos::new(cx, cz), blocks });
    }
    world
}

/// Transforms of a saddle going along x at `speed` and up at `climb`
/// blocks a second, `n` of them about a twentieth of a second apart --
/// **placed by the time that really passed**, because a sleep on Windows
/// is a sixteenth of a second as often as a twentieth, and a path laid
/// out by the count of sleeps is a slower path than it says.
fn ride_along(ac: &mut AntiCheat, world: &World, speed: f32, climb: f32, n: u32) -> Vec<Verdict> {
    let saddle = 20.0 + f64::from(primitive_shared::horse::RIDER_LIFT);
    let start = Instant::now();
    (1..=n)
        .map(|i| {
            std::thread::sleep(Duration::from_millis(50));
            let t = start.elapsed().as_secs_f64();
            let x = 1.5 + f64::from(speed) * t;
            ac.check_transform(x, saddle + f64::from(climb) * t, 8.5, climb == 0.0, i, world)
        })
        .collect()
}

#[test]
fn a_galloping_rider_and_one_catching_up_with_the_servers_horse_are_inside_the_mounted_allowance() {
    let world = a_floor();
    let saddle = 20.0 + f64::from(primitive_shared::horse::RIDER_LIFT);
    let mut riding = AntiCheat::new(cfg(), 8, (1.5, saddle, 8.5));
    riding.set_mounted(true);
    let gallop = primitive_shared::horse::GALLOP;
    let verdicts = ride_along(&mut riding, &world, gallop, 0.0, 40);
    assert!(verdicts.iter().all(Verdict::is_allowed), "a gallop was flagged: {:?}", riding.last_reason);
    // A prediction a round trip ahead of the server's horse, catching up:
    // faster than a walker is ever allowed, and a rider's slack.
    let fast = cfg().max_horizontal_speed + 2.0;
    assert!(fast < MOUNTED_SPEED);
    let mut catching_up = AntiCheat::new(cfg(), 8, (1.5, saddle, 8.5));
    catching_up.set_mounted(true);
    let verdicts = ride_along(&mut catching_up, &world, fast, 0.0, 40);
    assert!(verdicts.iter().all(Verdict::is_allowed), "a rider catching up was flagged: {:?}", catching_up.last_reason);
}

/// **A knock the server handed out is paid for.** A stride past the whole
/// of a walker's budget is flagged; the same stride after a blow the
/// server says carries two blocks is not -- and the credit is spent, not
/// kept: a second one like it straight after is flagged again.
#[test]
fn a_knock_the_server_handed_out_is_paid_for_and_not_billed_as_speed() {
    let world = a_floor();
    let past = f64::from(cfg().max_horizontal_speed * 1.5) + 0.6;
    let mut unknocked = AntiCheat::new(cfg(), 8, (1.5, 20.0, 8.5));
    std::thread::sleep(Duration::from_millis(20));
    assert!(
        !unknocked.check_transform(1.5 + past, 20.0, 8.5, true, 1, &world).is_allowed(),
        "a stride past the whole budget was let through without a knock"
    );
    let mut knocked = AntiCheat::new(cfg(), 8, (1.5, 20.0, 8.5));
    knocked.credit_shove(2.0);
    std::thread::sleep(Duration::from_millis(20));
    let verdict = knocked.check_transform(1.5 + past, 20.0, 8.5, true, 1, &world);
    assert!(verdict.is_allowed(), "a body knocked back by the server was corrected: {verdict:?}");
    std::thread::sleep(Duration::from_millis(20));
    assert!(
        !knocked.check_transform(1.5 + 2.0 * past, 20.0, 8.5, true, 2, &world).is_allowed(),
        "the credit of one knock paid for a second stride"
    );
}

#[test]
fn a_rider_whose_saddle_climbs_into_the_sky_is_caught_as_a_flyer() {
    let world = a_floor();
    let saddle = 20.0 + f64::from(primitive_shared::horse::RIDER_LIFT);
    let mut riding = AntiCheat::new(cfg(), 8, (1.5, saddle, 8.5));
    riding.set_mounted(true);
    // Two blocks a second upward at a trot, claiming no ground: a horse
    // jumps a block and a quarter and comes down.
    let verdicts = ride_along(&mut riding, &world, 6.0, 2.0, 60);
    assert!(verdicts.iter().any(|v| !v.is_allowed()), "a flying rider was never caught");
    // ...and one galloping at forty blocks a second is not on a horse.
    let mut racing = AntiCheat::new(cfg(), 8, (1.5, saddle, 8.5));
    racing.set_mounted(true);
    let verdicts = ride_along(&mut racing, &world, 40.0, 0.0, 60);
    assert!(verdicts.iter().any(|v| !v.is_allowed()), "a saddle at forty blocks a second passed");
}

#[test]
fn stepping_onto_a_campfire_is_not_a_flight_cheat() {
    // **The bug this test exists for.** Half-height blocks arrived in
    // 1.5 and with them, for the first time, something a player can
    // step *onto*. The client raises the player before it moves them
    // horizontally into the block's column -- so for a frame they are
    // above the ground they are leaving, rising, and honestly
    // reporting that they are standing on something. That is the
    // exact signature of the flight cheat this check hunts, and
    // every player who tried to stand on their own campfire was
    // kicked for it.
    //
    // The player's centre is deliberately still over the *empty*
    // column here: that is the frame that did it.
    let world = world_with_a_campfire();
    let mut ac = AntiCheat::new(cfg(), 8, (1.45, 20.0, 1.5));
    std::thread::sleep(Duration::from_millis(20));
    let verdict = ac.check_transform(1.45, 20.5, 1.5, true, 1, &world);
    assert!(
        verdict.is_allowed(),
        "stepping onto a campfire was refused: {verdict:?}"
    );
    assert_eq!(ac.total_violations, 0);
}

#[test]
fn hovering_over_nothing_at_all_is_still_caught() {
    // The other half: widening the probe to the whole footprint must
    // not blind it. A player rising with air under every corner is
    // the cheat, and is still flagged.
    let world = world_with_a_campfire();
    let mut ac = AntiCheat::new(cfg(), 8, (8.5, 24.0, 8.5));
    std::thread::sleep(Duration::from_millis(20));
    let verdict = ac.check_transform(8.5, 24.4, 8.5, true, 1, &world);
    assert!(!verdict.is_allowed(), "a flight cheat was allowed");
}

/// **A walk over a planet's date line is a walk**: the transforms a
/// client sends cross from the east end of the server's range to the
/// west end, a lap in the numbers and a stride on the ground, and the
/// judge sees a stride -- no teleport, no speed, no kick at the border --
/// and a block a stride over the line is in reach, and a chunk over it
/// is in view.
#[test]
fn walking_over_the_date_line_is_never_flagged() {
    use primitive_shared::worldgen::{PlanetSize, Preset, Scale, Zone};
    let world = World::with_planet(5, Preset::Normal, Zone::Temperate, Scale::Planet, PlanetSize::Small, 64);
    let wrap = world.wrap();
    // The walk is along z nought.
    let row = primitive_shared::wrap::Row(0);
    let lap = f64::from(wrap.circumference().expect("a planet"));
    let east = wrap.wrap(-1.0, row) + lap / 2.0;
    let east = wrap.wrap(east.floor() - 0.5, row);
    let west_end = (east - lap / 2.0).floor();
    let start = wrap.wrap(west_end - 1.0, row);
    let mut ac = AntiCheat::new(cfg(), 8, (start, 80.0, 0.0)).with_wrap(wrap);
    let mut x = start;
    for seq in 1..40u32 {
        std::thread::sleep(Duration::from_millis(20));
        x = wrap.wrap(x + 0.11, row);
        let verdict = ac.check_transform(x, 80.0, 0.0, true, seq, &world);
        assert!(verdict.is_allowed(), "a step over the date line at {x} was flagged: {verdict:?}");
    }
    assert_eq!(ac.total_violations, 0);
    // The block a stride east of the line, named by its own x, is in reach
    // of a player a stride west of it...
    let block_x = wrap.wrap_block(x.floor() as i32 + 2, row);
    assert!(ac.check_reach(block_x, 81, 0).is_allowed(), "a block over the date line was out of reach");
    // ...and the chunk over the line is in view.
    let here = ChunkPos::from_world(x, 0.0);
    let over = ChunkPos::new(wrap.wrap_chunk(here.x - 3, row), 0);
    assert!(ac.check_chunk_request(over).is_allowed(), "a chunk over the date line was out of view");
}

/// **A Small globe with no search in it**: its origin and its seam given,
/// as a save's file gives them (`WorldGen::with_origin`), so a test of the
/// judge does not pay for a landing or a seam. The seam runs straight down
/// a meridian a hundred degrees round; the judge never reads the ground.
fn a_small_globe() -> World {
    use primitive_shared::worldgen::{Edition, PlanetSize, Preset, Scale, SeamPath, WorldGen, WorldOrigin, Zone};
    let origin = WorldOrigin {
        planet_origin: (12_288, 0),
        origin_degrees: 45,
        landed: None,
        edition: Edition::Globe,
        seam: SeamPath::parse(&format!("100 0 {}", "4".repeat(179))),
    };
    let gen = WorldGen::with_origin(5, Preset::Normal, Zone::Temperate, Scale::Planet, PlanetSize::Small, origin);
    World::from_generator(gen, (0, 0), 64)
}

/// **The anticheat's border in z is the end of the polar tube**: a body
/// walking north up the tube is let walk to the pole and is put back where
/// it stood when it steps past -- a wall, not a kick, and nothing on its
/// score -- and the same at the south pole. A cylinder has no poles and
/// keeps the lap border it always had.
#[test]
fn the_anticheat_border_in_z_is_the_end_of_the_tube() {
    let world = a_small_globe();
    let wrap = world.wrap();
    let (north, south) = wrap.poles().expect("a globe has poles");
    assert!(north < 0.0 && south > 0.0 && south - north > 0.4 * f64::from(wrap.circumference().unwrap()));
    for (pole, toward) in [(north, -1.0), (south, 1.0)] {
        let start = pole - toward * 2.0;
        let mut ac = AntiCheat::new(cfg(), 8, (0.0, 80.0, start)).with_wrap(wrap);
        let (mut z, mut stopped) = (start, None);
        for seq in 1..40u32 {
            std::thread::sleep(Duration::from_millis(20));
            z += toward * 0.11;
            match ac.check_transform(0.0, 80.0, z, true, seq, &world) {
                Verdict::Allow => assert!((z - pole) * toward <= 0.0, "a step past the pole to {z} was let through"),
                Verdict::Reject { reason, correction } => {
                    assert!((z - pole) * toward > 0.0, "a step short of the pole, at {z}, was stopped: {reason}");
                    let back = correction.expect("put back where it stood").2;
                    assert!((back - pole) * toward <= 0.0, "put back past the pole, at {back}");
                    stopped = Some(z);
                    break;
                }
                Verdict::Kick(reason) => panic!("kicked at the pole: {reason}"),
            }
        }
        assert!(stopped.is_some(), "a walk past the pole at {pole} was never stopped");
        assert_eq!(ac.score(), 0.0, "the pole is a wall, not a violation");
    }
    use primitive_shared::worldgen::{PlanetSize, Preset, Scale, Zone};
    let cylinder = World::with_planet(5, Preset::Test, Zone::Temperate, Scale::Planet, PlanetSize::Small, 64);
    assert_eq!(cylinder.wrap().poles(), None, "a cylinder grew poles");
}

/// **A walk over a globe's date line is a walk at every latitude**, each
/// row closed round its own ring (`Wrap::rings_about_home`): at sixty
/// degrees the line is half that row's ring from home, half the equator's
/// half, and a step over it is a stride to the judge.
#[test]
fn walking_over_a_globes_date_line_at_sixty_degrees_is_never_flagged() {
    let world = a_small_globe();
    let wrap = world.wrap();
    let (north, south) = wrap.poles().expect("a globe has poles");
    let z = (north + south) / 2.0 - (south - north) / 3.0;
    let row = primitive_shared::wrap::Row::of(z);
    let ring = f64::from(wrap.ring(row).expect("a ring"));
    assert!(ring < 0.55 * f64::from(wrap.circumference().unwrap()), "the row at sixty degrees is {ring} round");
    let east_end = f64::from(wrap.west(row)) + ring - 2.0;
    let mut ac = AntiCheat::new(cfg(), 8, (east_end, 80.0, z)).with_wrap(wrap);
    let mut x = east_end;
    for seq in 1..40u32 {
        std::thread::sleep(Duration::from_millis(20));
        x = wrap.wrap(x + 0.11, row);
        let verdict = ac.check_transform(x, 80.0, z, true, seq, &world);
        assert!(verdict.is_allowed(), "a step over a globe's date line at {x} was flagged: {verdict:?}");
    }
    assert!(x < 0.0, "the walk never crossed the line: {x}");
    assert_eq!(ac.total_violations, 0);
}

#[test]
fn normal_walking_is_never_flagged() {
    let world = empty_world();
    let mut ac = AntiCheat::new(cfg(), 8, (0.0, 30.0, 0.0));
    let mut x = 0.0f32;
    for seq in 1..40u32 {
        std::thread::sleep(Duration::from_millis(20));
        x += 0.11; // ~5.5 b/s at 50 ms per update
        let verdict = ac.check_transform(f64::from(x), 30.0, 0.0, true, seq, &world);
        assert!(verdict.is_allowed(), "walking flagged: {verdict:?}");
    }
    assert_eq!(ac.total_violations, 0);
}

/// A granted flyer climbing steadily is doing what they were told
/// they may. Without the exemption this is the exact signature of
/// the cheat the module exists to catch, so the first thing a
/// flight mod would do is get its own players kicked.
#[test]
fn a_granted_flyer_is_not_flagged_for_flying() {
    let world = empty_world();
    let mut ac = AntiCheat::new(cfg(), 8, (0.0, 64.0, 0.0));
    ac.set_flying(true);
    let mut y = 64.0;
    for sequence in 1..60 {
        y += 0.5;
        let verdict = ac.check_transform(0.0, y, 0.0, false, sequence, &world);
        assert!(
            verdict.is_allowed(),
            "flagged at y={y}: {verdict:?}"
        );
    }
    assert_eq!(ac.score(), 0.0, "a granted flyer collected violations");
}

/// ...and the exemption is withdrawn with the grant, rather than
/// leaving the player permanently unwatched.
#[test]
fn withdrawing_flight_puts_the_checks_back() {
    let world = empty_world();
    let mut ac = AntiCheat::new(cfg(), 8, (0.0, 64.0, 0.0));
    ac.set_flying(true);
    let mut y = 64.0;
    for sequence in 1..20 {
        y += 0.5;
        ac.check_transform(0.0, y, 0.0, false, sequence, &world);
    }
    ac.set_flying(false);
    assert!(!ac.is_flying());

    // Now climb far enough to trip the ascent run.
    let mut flagged = false;
    for sequence in 20..200 {
        y += 0.5;
        if !ac.check_transform(0.0, y, 0.0, false, sequence, &world).is_allowed() {
            flagged = true;
            break;
        }
    }
    assert!(flagged, "climbing was still unwatched after flight ended");
}

/// The exemption is not "the anti-cheat off". A position that is not
/// a number is a kick whoever sent it.
#[test]
fn a_flyer_is_still_held_to_the_things_that_are_never_negotiable() {
    let world = empty_world();
    let mut ac = AntiCheat::new(cfg(), 8, (0.0, 64.0, 0.0));
    ac.set_flying(true);
    assert!(matches!(
        ac.check_transform(f64::from(f32::NAN), 64.0, 0.0, false, 1, &world),
        Verdict::Kick(_)
    ));
    assert!(matches!(
        ac.check_transform(0.0, 1.0e9, 0.0, false, 2, &world),
        Verdict::Kick(_)
    ));
}

#[test]
fn teleporting_across_the_map_is_caught() {
    let world = empty_world();
    let mut ac = AntiCheat::new(cfg(), 8, (0.0, 30.0, 0.0));
    let verdict = ac.check_transform(5000.0, 30.0, 5000.0, true, 1, &world);
    assert!(!verdict.is_allowed(), "teleport was allowed");
    match verdict {
        Verdict::Reject { correction, .. } => {
            assert_eq!(correction, Some((0.0, 30.0, 0.0)), "must rubber-band back");
        }
        other => panic!("expected a rejection, got {other:?}"),
    }
}

#[test]
fn a_crawling_body_is_held_to_a_crawl_and_a_walk_still_passes_on_its_feet() {
    // Every crawl in the table is under the share the budget allows.
    for cause in primitive_shared::downed::Cause::ALL {
        if let Some(profile) = cause.profile() {
            assert!(profile.crawl <= FASTEST_CRAWL, "{cause:?} crawls faster than the anticheat allows");
        }
    }
    // Paced on the clock, as `sustained_speedhack_exhausts_the_budget`
    // is and for its reason: a sleep is not a duration on a busy machine.
    let world = empty_world();
    let pace = 8.0f32; // a hurried walk, well inside a walker's twelve
    let run = |crawling: bool| {
        let mut ac = AntiCheat::new(cfg(), 8, (0.0, 30.0, 0.0));
        ac.set_crawling(crawling);
        let mut x = 0.0f32;
        let begun = std::time::Instant::now();
        let mut last = begun;
        let mut seq = 0u32;
        while begun.elapsed() < Duration::from_secs(4) {
            std::thread::sleep(Duration::from_millis(20));
            let now = std::time::Instant::now();
            x += (pace * now.duration_since(last).as_secs_f32()).min(2.0);
            last = now;
            seq += 1;
            if !ac.check_transform(f64::from(x), 30.0, 0.0, true, seq, &world).is_allowed() {
                return true;
            }
        }
        false
    };
    assert!(!run(false), "a player on their feet was flagged at {pace} b/s");
    assert!(run(true), "a downed body crawled at {pace} b/s and nothing noticed");
}

#[test]
fn a_body_under_more_than_it_can_carry_is_held_where_it_stands_and_let_go_when_it_is_not() {
    // A client that ignored `load::speed_scale` and walked off with a
    // quarter of a tonne: an ordinary walk, caught once rooted, passed
    // once the pack is light again.
    let world = empty_world();
    let pace = 4.3f32;
    let run = |rooted: bool| {
        let mut ac = AntiCheat::new(cfg(), 8, (0.0, 30.0, 0.0));
        ac.set_rooted(rooted);
        let mut x = 0.0f32;
        let begun = std::time::Instant::now();
        let mut last = begun;
        let mut seq = 0u32;
        while begun.elapsed() < Duration::from_secs(4) {
            std::thread::sleep(Duration::from_millis(20));
            let now = std::time::Instant::now();
            x += (pace * now.duration_since(last).as_secs_f32()).min(2.0);
            last = now;
            seq += 1;
            if !ac.check_transform(f64::from(x), 30.0, 0.0, true, seq, &world).is_allowed() {
                return true;
            }
        }
        false
    };
    assert!(run(true), "a body under more than it can carry walked at {pace} b/s and nothing noticed");
    assert!(!run(false), "a light walker was flagged at {pace} b/s");
}

#[test]
fn a_downed_body_carried_by_running_water_is_not_pulled_back_upstream() {
    // **The rubber band in the river.** A floor at y = 19, a wall at
    // z = 7 and a row of full water at z = 8 spilling into the air at
    // z = 9: every cell of the row is handing on four eighths a step,
    // which carries a body at two blocks a second (`fluid::running`).
    // The body goes along it at 5.5 -- over a crawl's 4.2, under the
    // crawl plus the water -- and must not be put back; the same pace on
    // the dry floor beside it still must.
    use primitive_shared::types::{Chunk, ChunkPos, BLOCK_AIR, CHUNK_VOLUME};
    let world = World::new(1, 64);
    for cx in 0..4 {
        let mut blocks = vec![BLOCK_AIR; CHUNK_VOLUME];
        for z in 0..16 {
            for x in 0..16 {
                blocks[Chunk::index(x, 19, z)] = BLOCK_COBBLESTONE;
            }
            blocks[Chunk::index(z, 20, 7)] = BLOCK_COBBLESTONE;
            blocks[Chunk::index(z, 20, 8)] = BLOCK_WATER;
        }
        world.insert(Chunk { pos: ChunkPos::new(cx, 0), blocks });
    }
    assert!(water_carries(&world, 3.5, 20.0, 8.5) >= 1.9, "the test's water is not running");
    let pace = 5.5f32;
    assert!(pace > cfg().max_horizontal_speed * FASTEST_CRAWL);
    let flagged = |z: f64| {
        let mut ac = AntiCheat::new(cfg(), 8, (0.5, 20.0, z));
        ac.set_crawling(true);
        let mut x = 0.5f32;
        let begun = std::time::Instant::now();
        let mut last = begun;
        let mut seq = 0u32;
        // Six seconds: 1.3 b/s over the crawl has to outlast the budget's
        // 6.3 blocks of burst before the dry run can be caught at all.
        while begun.elapsed() < Duration::from_secs(6) {
            std::thread::sleep(Duration::from_millis(20));
            let now = std::time::Instant::now();
            x += (pace * now.duration_since(last).as_secs_f32()).min(2.0);
            last = now;
            seq += 1;
            if !ac.check_transform(f64::from(x), 20.0, z, true, seq, &world).is_allowed() {
                return Some(ac.last_reason.clone());
            }
        }
        None
    };
    assert_eq!(flagged(8.5), None, "a body the water was carrying was put back");
    assert!(flagged(4.5).is_some(), "the water's allowance reached a crawl on dry ground");
}

#[test]
fn sustained_speedhack_exhausts_the_budget() {
    let world = empty_world();
    let mut ac = AntiCheat::new(cfg(), 8, (0.0, 30.0, 0.0));
    let mut x = 0.0f32;
    let mut rejected = false;
    // **Paced on the clock rather than on the sleep.** This moved two
    // blocks per twenty-millisecond sleep and called that 100 b/s --
    // which it is only while the sleep is twenty milliseconds. On a
    // machine busy compiling, each sleep stretched towards 150 ms,
    // the real speed fell to thirteen blocks a second against a
    // legal twelve, the budget took fourteen seconds to drain and
    // thirty-nine updates were six: the test went red with the rule
    // working. Each step is now what 100 b/s covers in the time that
    // actually passed, kept under the teleport distance so a long
    // stall is still measured as speed and not flagged as a jump.
    let mut last = std::time::Instant::now();
    for seq in 1..400u32 {
        std::thread::sleep(Duration::from_millis(20));
        let now = std::time::Instant::now();
        x += (100.0 * now.duration_since(last).as_secs_f32()).min(20.0);
        last = now;
        if !ac.check_transform(f64::from(x), 30.0, 0.0, true, seq, &world).is_allowed() {
            rejected = true;
            break;
        }
    }
    assert!(rejected, "a 100 b/s speedhack was never flagged");
}

#[test]
fn a_lag_burst_is_tolerated() {
    // Four updates arriving back-to-back after a stall: each covers a
    // legal distance, they just arrive with almost no `dt` between
    // them. A naive distance/dt check would kick here.
    let world = empty_world();
    let mut ac = AntiCheat::new(cfg(), 8, (0.0, 30.0, 0.0));
    std::thread::sleep(Duration::from_millis(400));
    let mut x = 0.0f32;
    for seq in 1..5u32 {
        x += 0.5;
        assert!(
            ac.check_transform(f64::from(x), 30.0, 0.0, true, seq, &world).is_allowed(),
            "honest player punished for a lag burst"
        );
    }
}

#[test]
fn climbing_forever_while_airborne_is_flight() {
    let world = empty_world();
    let mut ac = AntiCheat::new(cfg(), 8, (0.0, 30.0, 0.0));
    let mut y = 30.0f32;
    let mut flagged = false;
    for seq in 1..30u32 {
        std::thread::sleep(Duration::from_millis(10));
        y += 0.4;
        if !ac.check_transform(0.0, f64::from(y), 0.0, false, seq, &world).is_allowed() {
            flagged = true;
            break;
        }
    }
    assert!(flagged, "unbounded ascent was never flagged as flight");
}

/// A world with water filling y = 20..=40 in the chunk at the origin.
///
/// The chunk has to be *cached* for `cached_block` to see it -- an
/// edit alone only goes into the overlay, and the anti-cheat
/// deliberately never generates terrain just to answer a question.
fn flooded_world() -> World {
    let world = World::new(1, 64);
    let chunk = world.generate(ChunkPos::new(0, 0));
    world.insert(chunk);
    for y in 20..=40 {
        world.set_block(0, y, 0, BLOCK_WATER);
    }
    world
}

#[test]
fn swimming_upward_is_not_flight() {
    // Regression guard for the whole water feature: buoyancy means a
    // long climb with no ground contact, which is exactly the flight
    // signature. Without the water check, adding swimming would have
    // started kicking anyone who jumped in a lake.
    let world = flooded_world();
    let mut ac = AntiCheat::new(cfg(), 8, (0.5, 22.0, 0.5));
    let mut y = 22.0f32;
    for seq in 1..40u32 {
        std::thread::sleep(Duration::from_millis(10));
        y += 0.15; // steady swim upward
        let verdict = ac.check_transform(0.5, f64::from(y), 0.5, false, seq, &world);
        assert!(verdict.is_allowed(), "swimming flagged at y={y}: {verdict:?}");
    }
    assert_eq!(ac.total_violations, 0);
}

#[test]
fn claiming_to_swim_in_mid_air_is_still_flight() {
    // The world decides, not the client: the same ascent away from
    // the water must still be caught.
    let world = flooded_world();
    let mut ac = AntiCheat::new(cfg(), 8, (60.0, 22.0, 60.0));
    let mut y = 22.0f32;
    let mut flagged = false;
    for seq in 1..40u32 {
        std::thread::sleep(Duration::from_millis(10));
        y += 0.15;
        if !ac.check_transform(60.0, f64::from(y), 60.0, false, seq, &world).is_allowed() {
            flagged = true;
            break;
        }
    }
    assert!(flagged, "ascent outside water should still be flight");
}

#[test]
fn an_ordinary_jump_is_not_flight() {
    let world = empty_world();
    let mut ac = AntiCheat::new(cfg(), 8, (0.0, 30.0, 0.0));
    // Client physics: jump 8.0 m/s, gravity -22 => apex ~1.45 blocks.
    let arc = [0.35, 0.30, 0.24, 0.16, 0.07, -0.07, -0.16, -0.24, -0.30, -0.35];
    let mut y = 30.0f32;
    for (i, dy) in arc.iter().enumerate() {
        std::thread::sleep(Duration::from_millis(10));
        y += dy;
        let verdict = ac.check_transform(0.0, f64::from(y), 0.0, false, i as u32 + 1, &world);
        assert!(verdict.is_allowed(), "a normal jump was flagged: {verdict:?}");
    }
}

#[test]
fn reach_is_measured_from_the_last_known_position() {
    let mut ac = AntiCheat::new(cfg(), 8, (0.0, 30.0, 0.0));
    assert!(ac.check_block_edit(2, 30, 0, BLOCK_COBBLESTONE).is_allowed());
    let far = ac.check_block_edit(400, 30, 0, BLOCK_COBBLESTONE);
    assert!(!far.is_allowed(), "a 400-block reach was allowed");
}

#[test]
fn placing_an_impossible_block_is_refused() {
    let mut ac = AntiCheat::new(cfg(), 8, (0.0, 30.0, 0.0));
    assert!(!ac.check_block_edit(1, 30, 0, 60000).is_allowed(), "unknown id");
    assert!(!ac.check_block_edit(1, 30, 0, BLOCK_WATER).is_allowed(), "water");
    // Breaking (placing air) stays legal.
    assert!(ac.check_block_edit(1, 30, 0, BLOCK_AIR).is_allowed());
}

#[test]
fn a_chest_may_be_put_down_facing_any_of_the_four_ways() {
    // The client turns a chest toward whoever placed it, so the id
    // that arrives carries a facing three times out of four. This
    // refused all three of those, and each refusal was a quarter of
    // a kick.
    use primitive_shared::types::{faced, Facing, BLOCK_CHEST, BLOCK_KILN};
    let mut ac = AntiCheat::new(cfg(), 8, (0.0, 30.0, 0.0));
    for facing in [Facing::North, Facing::East, Facing::South, Facing::West] {
        for kind in [BLOCK_CHEST, BLOCK_KILN] {
            let verdict = ac.check_block_edit(1, 30, 0, faced(kind, facing));
            assert!(
                verdict.is_allowed(),
                "a {kind} facing {facing:?} was refused: {verdict:?}"
            );
        }
    }
}

#[test]
fn a_rack_cannot_be_placed_with_a_hide_already_on_it() {
    // What is on a rack is server state keyed by position; the bit
    // in the id only says how to draw it. A client that set it would
    // be drawing a skin it never had.
    use primitive_shared::types::{faced, rack_with_hide, Facing, BLOCK_DRYING_RACK};
    let mut ac = AntiCheat::new(cfg(), 8, (0.0, 30.0, 0.0));
    let empty = faced(BLOCK_DRYING_RACK, Facing::South);
    assert!(ac.check_block_edit(1, 30, 0, empty).is_allowed());
    let loaded = rack_with_hide(empty, true);
    assert!(!ac.check_block_edit(1, 30, 0, loaded).is_allowed());
}

#[test]
fn the_rack_refusal_names_the_fault_that_actually_happened() {
    // `edit refused: {reason}` is what a player and an operator both
    // read (see `net::connection`, which sends this string straight
    // back over the wire). The check fires when the placed rack
    // *claims a hide*, so a reason claiming the opposite -- "placed
    // empty" -- tells whoever reads it the wrong story: it says the
    // rack is missing something the client actually over-claimed.
    use primitive_shared::types::{faced, rack_with_hide, Facing, BLOCK_DRYING_RACK};
    let mut ac = AntiCheat::new(cfg(), 8, (0.0, 30.0, 0.0));
    let loaded = rack_with_hide(faced(BLOCK_DRYING_RACK, Facing::South), true);
    let Verdict::Reject { reason, .. } = ac.check_block_edit(1, 30, 0, loaded) else {
        panic!("a loaded rack placement was not refused at all");
    };
    assert!(
        !reason.contains("empty"),
        "the rack was refused for claiming a hide, not for being empty: {reason:?}"
    );
}

#[test]
fn a_slice_off_a_rock_is_let_through_and_an_invented_bite_is_not() {
    // A dig writes a block id into the world on every swing, so it
    // comes through the same door every other edit does -- and the
    // question asked of it cannot be `is_placeable`: nobody puts down
    // three quarters of a granite block, and an ore that cannot be
    // placed at all would have made every swing at a vein a violation.
    // What still has to hold is that the id names a real bite, which
    // is what stops a client claiming the last quarter on the first
    // swing or a bite on a block nobody quarries.
    use primitive_shared::dig;
    let mut ac = AntiCheat::new(cfg(), 8, (0.0, 30.0, 0.0));
    let slice = dig::next_bite(primitive_shared::types::BLOCK_STONE, dig::Side::PosX).unwrap();
    assert!(ac.check_block_edit(1, 30, 0, slice).is_allowed(), "an honest swing was refused");
    // A face of six that names nothing, and a bite on planks. (Not on
    // a log any more: on a log that bit is the water in it, and a wet
    // log is a real placement -- `wet`, "Put down wet".)
    assert!(!ac
        .check_block_edit(1, 30, 0, primitive_shared::types::BLOCK_STONE | dig::DUG | (7 << primitive_shared::types::VARIANT_SHIFT))
        .is_allowed());
    assert!(!ac
        .check_block_edit(1, 30, 0, primitive_shared::types::BLOCK_PLANKS | dig::DUG)
        .is_allowed());
    // ...and a dig across the valley is still a dig across the valley.
    assert!(!ac.check_block_edit(400, 30, 400, slice).is_allowed(), "reach is not asked of a dig");
}

#[test]
fn chunk_requests_far_from_the_player_are_refused() {
    let mut ac = AntiCheat::new(cfg(), 8, (0.0, 30.0, 0.0));
    assert!(ac.check_chunk_request(ChunkPos::new(3, 3)).is_allowed());
    assert!(!ac.check_chunk_request(ChunkPos::new(9999, 0)).is_allowed());
}

#[test]
fn flooding_block_edits_hits_the_rate_limit_then_the_kick_threshold() {
    let mut ac = AntiCheat::new(cfg(), 8, (0.0, 30.0, 0.0));
    let mut kicked = false;
    for _ in 0..200 {
        if let Verdict::Kick(_) = ac.check_block_edit(1, 30, 0, BLOCK_COBBLESTONE) {
            kicked = true;
            break;
        }
    }
    assert!(kicked, "an unlimited edit flood never resulted in a kick");
}

#[test]
fn violations_decay_so_a_bad_second_is_survivable() {
    let mut settings = cfg();
    settings.violation_decay_per_sec = 100.0;
    let mut ac = AntiCheat::new(settings, 8, (0.0, 30.0, 0.0));
    let world = empty_world();
    let _ = ac.check_transform(500.0, 30.0, 0.0, true, 1, &world); // teleport
    assert!(ac.score() > 0.0);
    std::thread::sleep(Duration::from_millis(120));
    let _ = ac.check_message();
    assert_eq!(ac.score(), 0.0, "score should have decayed back to zero");
}

#[test]
fn disabling_the_anticheat_allows_everything() {
    let mut settings = cfg();
    settings.enabled = false;
    let mut ac = AntiCheat::new(settings, 8, (0.0, 30.0, 0.0));
    let world = empty_world();
    assert!(ac.check_transform(99999.0, 30.0, 0.0, false, 1, &world).is_allowed());
    assert!(ac.check_block_edit(9999, 30, 0, BLOCK_COBBLESTONE).is_allowed());
}

/// **A run is forwards, and a stride that is one is billed only going
/// backwards.** The same stride -- inside a walker's whole budget, past the
/// one for backing off -- is let through facing the way it goes and
/// corrected facing away from it; and a walk backwards, sampled the way a
/// client sends it for two seconds, is never corrected.
#[test]
fn a_stride_backwards_is_billed_against_the_pace_for_backing_off_and_a_walk_backwards_is_not() {
    let world = a_floor();
    let stride = f64::from(BACKING_SPEED * 1.5) + 1.0;
    assert!(stride < f64::from(cfg().max_horizontal_speed * 1.5), "the stride would be past the walker's budget anyway");

    let mut ahead = AntiCheat::new(cfg(), 8, (1.5, 20.0, 8.5));
    ahead.set_facing(0.0);
    std::thread::sleep(Duration::from_millis(20));
    let verdict = ahead.check_transform(1.5 + stride, 20.0, 8.5, true, 1, &world);
    assert!(verdict.is_allowed(), "a stride facing the way it went was corrected: {verdict:?}");

    let mut backing = AntiCheat::new(cfg(), 8, (1.5 + stride, 20.0, 8.5));
    backing.set_facing(0.0);
    std::thread::sleep(Duration::from_millis(20));
    assert!(
        !backing.check_transform(1.5, 20.0, 8.5, true, 1, &world).is_allowed(),
        "a stride backwards past the pace for backing off was let through"
    );

    // The walk, backwards, for two seconds by the clock.
    let mut walker = AntiCheat::new(cfg(), 8, (40.5, 20.0, 8.5));
    walker.set_facing(0.0);
    let start = Instant::now();
    for i in 1..=40 {
        std::thread::sleep(Duration::from_millis(50));
        let x = 40.5 - 4.3 * start.elapsed().as_secs_f64();
        let verdict = walker.check_transform(x, 20.0, 8.5, true, i, &world);
        assert!(verdict.is_allowed(), "a walk backwards was corrected: {verdict:?}");
    }
}

/// **A teleport is not undone by the transform that was already on its
/// way.** Fourteen blocks is inside the walker's burst, so the transform
/// sent from where the player stood before `/tp` was paid for and taken --
/// the server's player put back -- and the first honest step from the new
/// place was then flagged as sustained speed and corrected to the old one
/// (`TELEPORT_FENCE`). Now the late transform is sent back to the new
/// place, unscored, and the steps from there are steps.
#[test]
fn a_transform_sent_before_a_teleport_is_turned_back_to_where_the_teleport_put_the_player() {
    let world = a_floor();
    let mut ac = AntiCheat::new(cfg(), 8, (0.5, 20.0, 8.5));
    let there = (14.5, 20.0, 8.5);
    ac.teleported_to(there);
    std::thread::sleep(Duration::from_millis(50));
    match ac.check_transform(0.6, 20.0, 8.5, true, 1, &world) {
        Verdict::Reject { correction, .. } => assert_eq!(correction, Some(there), "the late transform was sent somewhere else"),
        other => panic!("a transform from before the teleport was taken as a move: {other:?}"),
    }
    assert_eq!(ac.total_violations, 0, "an honest client racing a teleport was scored as a cheat");
    for step in 1..=10 {
        std::thread::sleep(Duration::from_millis(50));
        let x = there.0 + 0.2 * f64::from(step);
        let verdict = ac.check_transform(x, 20.0, 8.5, true, 1 + step, &world);
        assert!(verdict.is_allowed(), "step {step} from where the teleport put the player was refused: {verdict:?}");
    }
}

/// Transforms straight up from (8.5, `from`, 8.5) by the steps given, a
/// fortieth of a second apart, each claiming `on_ground`: the verdicts.
fn climb(ac: &mut AntiCheat, world: &World, from: f64, steps: &[f64], on_ground: bool) -> Vec<Verdict> {
    let mut y = from;
    steps
        .iter()
        .enumerate()
        .map(|(i, step)| {
            std::thread::sleep(Duration::from_millis(25));
            y += step;
            ac.check_transform(8.5, y, 8.5, on_ground, i as u32 + 1, world)
        })
        .collect()
}

/// The audit's B1: a client that said "standing" while it rose a hair under
/// the fake-ground test's twentieth a sample climbed for ever. Over air the
/// claim no longer zeroes the climb.
#[test]
fn rising_a_hair_a_sample_over_air_while_claiming_ground_is_a_flight() {
    let world = a_floor();
    let mut ac = AntiCheat::new(cfg(), 8, (8.5, 30.0, 8.5));
    let verdicts = climb(&mut ac, &world, 30.0, &[0.049; 100], true);
    assert!(verdicts.iter().any(|v| !v.is_allowed()), "five blocks up over air, claiming ground, was never flagged");
}

/// ...and a body that claims ground over air honestly -- on a raft's deck,
/// on somebody's head -- bobs up and down and nets nothing.
#[test]
fn bobbing_over_air_while_claiming_ground_is_not_a_flight() {
    let world = a_floor();
    let mut ac = AntiCheat::new(cfg(), 8, (8.5, 30.0, 8.5));
    let bob: Vec<f64> = (0..100).map(|i| if i % 2 == 0 { 0.04 } else { -0.04 }).collect();
    let verdicts = climb(&mut ac, &world, 30.0, &bob, true);
    assert!(verdicts.iter().all(Verdict::is_allowed), "a bob was flagged: {:?}", ac.last_reason);
}

/// The audit's B1 again: 3.9 blocks up, a twentieth down, and up again was
/// never four blocks without ground, because any drop zeroed the run.
#[test]
fn a_flight_that_dips_a_hair_every_four_blocks_is_still_a_flight() {
    let world = a_floor();
    let mut ac = AntiCheat::new(cfg(), 8, (8.5, 30.0, 8.5));
    let mut steps = vec![0.15; 26];
    steps.push(-0.06);
    steps.extend([0.15; 26]);
    let verdicts = climb(&mut ac, &world, 30.0, &steps, false);
    assert!(verdicts.iter().any(|v| !v.is_allowed()), "a flight with a dip in it was never flagged");
}

/// ...but a pillar built under one's own jump is a climb with ground under
/// every landing, however seldom the landing itself is sent: up a block and
/// a quarter, a block laid, down a quarter onto it, ten times over.
#[test]
fn a_pillar_built_under_ones_own_jump_is_not_a_flight() {
    let world = a_floor();
    let mut ac = AntiCheat::new(cfg(), 8, (8.5, 20.0, 8.5));
    let mut y = 20.0;
    let mut seq = 0;
    for laid in 0..10 {
        for step in [0.45, 0.4, 0.3, 0.1, -0.1, -0.15] {
            std::thread::sleep(Duration::from_millis(25));
            y += step;
            seq += 1;
            let verdict = ac.check_transform(8.5, y, 8.5, false, seq, &world);
            assert!(verdict.is_allowed(), "the pillar's block {laid} was a flight: {:?}", ac.last_reason);
            if step == 0.1 {
                world.set_block(8, 20 + laid, 8, BLOCK_COBBLESTONE);
            }
        }
    }
}

/// The audit's B1, its second half: a drop down a cliff told as "standing"
/// all the way. The fall tracker is handed the ground the server saw, and
/// over air that is none, however the client put it -- and once: a move a
/// mod judged without asking is not answered with an older move's ground.
#[test]
fn ground_claimed_over_air_on_the_way_down_is_seen_as_air_and_on_the_floor_as_ground() {
    let world = a_floor();
    let mut ac = AntiCheat::new(cfg(), 8, (8.5, 30.0, 8.5));
    let mut y = 30.0;
    for seq in 1..=8 {
        std::thread::sleep(Duration::from_millis(25));
        y -= 0.3;
        assert!(ac.check_transform(8.5, y, 8.5, true, seq, &world).is_allowed(), "{:?}", ac.last_reason);
        assert_eq!(ac.take_ground_seen(), Some(false), "standing over air at {y} was believed");
        assert_eq!(ac.take_ground_seen(), None, "the ground under one move answered for the next");
    }
    let mut ac = AntiCheat::new(cfg(), 8, (8.5, 20.0, 8.5));
    std::thread::sleep(Duration::from_millis(25));
    assert!(ac.check_transform(8.6, 20.0, 8.5, true, 1, &world).is_allowed(), "{:?}", ac.last_reason);
    assert_eq!(ac.take_ground_seen(), Some(true), "standing on the floor was not ground");
}

/// The audit's B2: a break whenever the client said so. Swings sent as fast
/// as the socket goes run out of the banked time and are refused; swings at
/// the tool's own pace never are.
#[test]
fn digging_faster_than_the_tool_is_refused_and_at_its_pace_never() {
    let mut ac = AntiCheat::new(cfg(), 8, (8.5, 20.0, 8.5));
    let allowed = (0..10).filter(|_| ac.check_dig_time(1.0).is_allowed()).count();
    assert!(allowed <= 4, "{allowed} one-second swings let through in an instant");

    let mut ac = AntiCheat::new(cfg(), 8, (8.5, 20.0, 8.5));
    for swing in 0..30 {
        std::thread::sleep(Duration::from_millis(100));
        assert!(ac.check_dig_time(0.1).is_allowed(), "swing {swing} at the tool's pace refused: {:?}", ac.last_reason);
    }
}

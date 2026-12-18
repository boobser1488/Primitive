use super::*;
use crate::logic::falling::tests::TestWorld;
use primitive_shared::types::{
    oriented, Axis, BLOCK_AIR, BLOCK_BURNING_PLANKS, BLOCK_CAMPFIRE_LIT, BLOCK_CHARRED_LOG,
    BLOCK_CHARRED_PLANKS, BLOCK_COBBLESTONE, BLOCK_LEAVES, BLOCK_LOG, BLOCK_PLANKS, BLOCK_STONE,
};

const FIRE: Cell = (0, 10, 0);
const PLAYER: [(f32, f32, f32); 1] = [(3.0, 10.0, 3.0)];

/// A stone floor under a campfire.
fn camp() -> TestWorld {
    let world = TestWorld::default();
    for x in -8..=8 {
        for z in -8..=8 {
            world.put(x, 9, z, BLOCK_STONE);
        }
    }
    world.put(FIRE.0, FIRE.1, FIRE.2, BLOCK_CAMPFIRE_LIT);
    world
}

/// Runs the mechanic for `seconds` at twenty ticks a second.
fn run(wildfire: &mut Wildfire, world: &TestWorld, hearths: &[Cell], players: &[(f32, f32, f32)], seconds: f32) -> Stepped {
    let mut all = Stepped::default();
    for _ in 0..(seconds * 20.0) as usize {
        let stepped = wildfire.step(world, hearths, players, 0.05, 64);
        all.changes.extend(stepped.changes);
        all.news.extend(stepped.news);
    }
    all
}

#[test]
fn boards_beside_a_campfire_smoke_first_catch_in_about_a_minute_and_burn_to_char() {
    let world = camp();
    let boards = (1, 10, 0);
    world.put(boards.0, boards.1, boards.2, BLOCK_PLANKS);
    let mut wildfire = Wildfire::new();

    let early = run(&mut wildfire, &world, &[FIRE], &PLAYER, 30.0);
    assert_eq!(world.get(boards.0, boards.1, boards.2), BLOCK_PLANKS, "boards caught in half a minute");

    let later = run(&mut wildfire, &world, &[FIRE], &PLAYER, 50.0);
    assert_eq!(world.get(boards.0, boards.1, boards.2), BLOCK_BURNING_PLANKS, "boards had not caught after eighty seconds");
    let smoking = early.news.iter().chain(&later.news).position(|(at, text)| *at == boards && text.contains("smoking"));
    let caught = later.news.iter().position(|(at, text)| *at == boards && text.contains("caught"));
    assert!(smoking.is_some() && caught.is_some(), "the boards caught without smoking first");

    run(&mut wildfire, &world, &[FIRE], &PLAYER, rules::BOARDS_BURN_SECONDS + 2.0);
    assert_eq!(world.get(boards.0, boards.1, boards.2), BLOCK_CHARRED_PLANKS, "the boards did not burn to char");
    assert_eq!(wildfire.burning(), 0);
}

#[test]
fn a_fire_in_dry_grass_runs_downwind_and_leaves_ash_behind_it() {
    use primitive_shared::types::{BLOCK_ASH, BLOCK_DRY_GRASS};
    // A meadow round a campfire, in a wind out of the west.
    let world = camp();
    for x in -4..=4 {
        for z in -4..=4 {
            if (x, z) != (0, 0) {
                world.put(x, 10, z, BLOCK_DRY_GRASS);
            }
        }
    }
    let mut wildfire = Wildfire::new();
    wildfire.set_weather(primitive_shared::weather::Weather::Clear, (1.0, 0.0));
    // High summer: the season the fire is a hazard in.
    wildfire.set_calendar(primitive_shared::season::MIDSUMMER_WORLD_TIME);
    run(&mut wildfire, &world, &[FIRE], &PLAYER, 8.0);

    // Seconds, not minutes: a tuft beside a fire in August is the
    // fastest thing in the fuel table, and what it leaves is ash.
    assert!(caught(world.get(1, 10, 0)), "the tuft beside the fire did not burn");
    let burnt = |ahead: bool| {
        (1..=4)
            .filter(|&d| {
                let x = if ahead { d } else { -d };
                caught(world.get(x, 10, 0))
            })
            .count()
    };
    assert!(
        burnt(true) > burnt(false),
        "the fire ran upwind as fast as down: {} ahead, {} behind",
        burnt(true),
        burnt(false)
    );

    // ...and it keeps going: left alone, the meadow burns out to the
    // edge of what the fire can reach, which is what makes a grass
    // fire a thing a player runs from rather than stamps on.
    run(&mut wildfire, &world, &[FIRE], &PLAYER, 60.0);
    let left = (-4..=4)
        .flat_map(|x| (-4..=4).map(move |z| (x, z)))
        .filter(|&(x, z)| world.get(x, 10, z) == BLOCK_DRY_GRASS)
        .count();
    assert!(left < 40, "{left} tufts of eighty survived the fire");
    assert_eq!(world.get(4, 10, 0), BLOCK_ASH, "the fire did not cross the meadow downwind");
}

#[test]
fn a_drought_lights_the_meadow_sooner_and_the_fire_runs_further() {
    use primitive_shared::types::BLOCK_DRY_GRASS;
    // The same meadow round the same campfire in the same spring -- the
    // season it is least a hazard in -- with and without a drought on
    // it. What a drought adds is the brief's two clauses: it catches
    // easier, and it goes faster.
    let burn = |severity: f32, seconds: f32| {
        let world = camp();
        world.set_drought(severity);
        for x in -4..=4 {
            for z in -4..=4 {
                if (x, z) != (0, 0) {
                    world.put(x, 10, z, BLOCK_DRY_GRASS);
                }
            }
        }
        let mut wildfire = Wildfire::new();
        wildfire.set_weather(primitive_shared::weather::Weather::Clear, (0.0, 0.0));
        wildfire.set_calendar(0.0);
        run(&mut wildfire, &world, &[FIRE], &PLAYER, seconds);
        (-4..=4)
            .flat_map(|x| (-4..=4).map(move |z| (x, z)))
            .filter(|&(x, z)| caught(world.get(x, 10, z)))
            .count()
    };
    let ordinary = burn(0.0, 10.0);
    let parched = burn(1.0, 10.0);
    assert!(parched > ordinary, "ten seconds burnt {parched} tufts in a drought and {ordinary} without");
}

#[test]
fn a_storm_over_the_desert_does_not_put_the_fire_out() {
    use primitive_shared::weather::Weather;
    // The same burning roof, twice, under the same storm: once in a
    // meadow, where the rain reaches it, and once in hot dry country,
    // where the storm is a dust storm and there is no sky to wait
    // for. See `rained_on`.
    let quenched = |climate: Option<(f32, f32)>| {
        let world = camp();
        let open = (0, 12, 0);
        world.put(open.0, open.1, open.2, BLOCK_BURNING_PLANKS);
        world.set_climate(climate);
        let mut wildfire = Wildfire::new();
        wildfire.on_block_changed(open.0, open.1, open.2);
        wildfire.set_weather(Weather::Storm, (0.0, 0.0));
        run(&mut wildfire, &world, &[], &PLAYER, 3.0);
        world.get(open.0, open.1, open.2) == BLOCK_CHARRED_PLANKS
    };
    assert!(quenched(None), "the rain did not put out a fire in a world with no climate");
    assert!(quenched(Some((0.5, 0.8))), "the rain did not reach a fire in a marsh");
    assert!(!quenched(Some((0.95, 0.1))), "a dust storm put a fire out in the desert");
}

#[test]
fn a_fire_moved_in_time_did_nothing() {
    let world = camp();
    let boards = (1, 10, 0);
    world.put(boards.0, boards.1, boards.2, BLOCK_PLANKS);
    let mut wildfire = Wildfire::new();
    run(&mut wildfire, &world, &[FIRE], &PLAYER, 30.0);
    // Put out: no hearth any more.
    world.put(FIRE.0, FIRE.1, FIRE.2, BLOCK_AIR);
    run(&mut wildfire, &world, &[], &PLAYER, 120.0);
    assert_eq!(world.get(boards.0, boards.1, boards.2), BLOCK_PLANKS);
    assert!(wildfire.warm.is_empty(), "the boards never cooled");
}

#[test]
fn nothing_happens_where_nobody_is() {
    let world = camp();
    world.put(1, 10, 0, BLOCK_PLANKS);
    let mut wildfire = Wildfire::new();
    let far = [(500.0, 10.0, 500.0)];
    run(&mut wildfire, &world, &[FIRE], &far, 300.0);
    assert_eq!(world.get(1, 10, 0), BLOCK_PLANKS, "a fire nobody was near spread");
}

#[test]
fn a_burning_log_wall_spreads_but_never_more_than_the_cap_at_once() {
    // A long wall of logs lit at one end: it spreads along, a step at a
    // time, and the number alight never passes the cap however long it
    // runs.
    let world = camp();
    for x in 1..=40 {
        for y in 10..=12 {
            world.put(x, y, 0, oriented(BLOCK_LOG, Axis::X));
        }
    }
    let mut wildfire = Wildfire::new();
    let players = [(20.0, 10.0, 3.0)];
    let mut most_caught_in_a_step = 0;
    for _ in 0..600 * 20 {
        let stepped = wildfire.step(&world, &[FIRE], &players, 0.05, 64);
        let caught = stepped
            .changes
            .iter()
            .filter(|c| is_blazing(c.block_id))
            .count();
        most_caught_in_a_step = most_caught_in_a_step.max(caught);
        assert!(wildfire.burning() <= MAX_BURNING);
    }
    assert!(most_caught_in_a_step <= MAX_CATCHES_PER_STEP, "{most_caught_in_a_step} caught in one step");
    let charred = (1..=40).filter(|&x| block_kind(world.get(x, 10, 0)) == BLOCK_CHARRED_LOG).count();
    assert!(charred > 3, "a burning log wall did not spread along itself ({charred} charred)");
}

#[test]
fn rain_puts_out_a_burning_roof_and_leaves_one_under_cover_burning() {
    let world = camp();
    let open = (5, 10, 5);
    let covered = (-5, 10, -5);
    world.put(covered.0, covered.1 + 3, covered.2, BLOCK_COBBLESTONE);
    for at in [open, covered] {
        world.put(at.0, at.1, at.2, BLOCK_BURNING_PLANKS);
    }
    let mut wildfire = Wildfire::new();
    wildfire.on_block_changed(open.0, open.1, open.2);
    wildfire.on_block_changed(covered.0, covered.1, covered.2);
    wildfire.set_weather(Weather::Rain, (0.0, 0.0));
    run(&mut wildfire, &world, &[], &[(0.0, 10.0, 0.0)], 3.0);
    assert_eq!(world.get(open.0, open.1, open.2), BLOCK_CHARRED_PLANKS, "the rain did not put out an open fire");
    assert_eq!(world.get(covered.0, covered.1, covered.2), BLOCK_BURNING_PLANKS, "the rain reached under a roof");
}

/// Has this tuft caught -- alight now, or ash already? A tuft burns for
/// `UNDERGROWTH_BURN_SECONDS` before it is ash, so "how far has the fire
/// run" is both.
fn caught(block: primitive_shared::types::BlockId) -> bool {
    block == primitive_shared::types::BLOCK_ASH || block_kind(block) == primitive_shared::types::BLOCK_BURNING_GRASS
}

#[test]
fn a_canopy_over_a_campfire_goes_up_fast_burns_a_while_and_leaves_air() {
    let world = camp();
    let leaf = (0, 11, 0);
    world.put(leaf.0, leaf.1, leaf.2, BLOCK_LEAVES);
    let mut wildfire = Wildfire::new();
    run(&mut wildfire, &world, &[FIRE], &PLAYER, 12.0);
    assert_eq!(
        block_kind(world.get(leaf.0, leaf.1, leaf.2)),
        primitive_shared::types::BLOCK_BURNING_LEAVES,
        "a leaf over a campfire had not caught in twelve seconds"
    );
    run(&mut wildfire, &world, &[FIRE], &PLAYER, rules::CROWN_BURN_SECONDS + 2.0);
    assert_eq!(world.get(leaf.0, leaf.1, leaf.2), BLOCK_AIR, "a burning leaf never burnt away");
}

#[test]
fn a_crown_alight_lights_the_trunk_under_it_and_the_grass_beneath() {
    use primitive_shared::types::{BLOCK_BURNING_LOG, BLOCK_DRY_GRASS};
    // A tree with nothing licking it from the side: a trunk, a crown on it,
    // a crown leaf out over the grass. Fire used to reach only sideways and
    // up, so a crown alight could light neither -- the bolt that lit the
    // leaves left a standing tree and a green floor.
    let world = TestWorld::default();
    for x in -6..=6 {
        for z in -6..=6 {
            world.put(x, 9, z, BLOCK_STONE);
        }
    }
    for y in 10..=13 {
        world.put(0, y, 0, BLOCK_LOG);
    }
    world.put(0, 14, 0, primitive_shared::wildfire::alight(BLOCK_LEAVES).unwrap());
    world.put(1, 14, 0, primitive_shared::wildfire::alight(BLOCK_LEAVES).unwrap());
    world.put(1, 10, 0, BLOCK_DRY_GRASS);
    let mut wildfire = Wildfire::new();
    wildfire.set_calendar(primitive_shared::season::MIDSUMMER_WORLD_TIME);
    for at in [(0, 14, 0), (1, 14, 0)] {
        wildfire.on_block_changed(at.0, at.1, at.2);
    }
    run(&mut wildfire, &world, &[], &PLAYER, 10.0);
    assert!(caught(world.get(1, 10, 0)), "the embers off a burning crown never lit the grass under it");
    run(&mut wildfire, &world, &[], &PLAYER, rules::CROWN_BURN_SECONDS);
    assert_eq!(block_kind(world.get(0, 13, 0)), BLOCK_BURNING_LOG, "a crown burnt out over its trunk and left it standing");
}

#[test]
fn snow_round_a_campfire_melts_and_snow_beyond_its_reach_stays() {
    use primitive_shared::types::{BLOCK_SNOW, BLOCK_SNOW_COVER};
    let world = camp();
    let near = (1, 10, 1);
    let deep = (-2, 10, 0);
    let far = (5, 10, 0);
    world.put(near.0, near.1, near.2, BLOCK_SNOW_COVER);
    world.put(deep.0, deep.1, deep.2, primitive_shared::dig::lowered(BLOCK_SNOW, 3));
    world.put(far.0, far.1, far.2, BLOCK_SNOW_COVER);
    let mut wildfire = Wildfire::new();
    run(&mut wildfire, &world, &[FIRE], &PLAYER, rules::MELT_STEP_SECONDS * 5.0);
    assert_eq!(world.get(near.0, near.1, near.2), BLOCK_AIR, "the cover beside the fire did not melt");
    assert_eq!(world.get(deep.0, deep.1, deep.2), BLOCK_AIR, "three quarters of snow two from the fire did not melt");
    assert_eq!(world.get(far.0, far.1, far.2), BLOCK_SNOW_COVER, "the snow melted five blocks from a campfire");
}

#[test]
fn the_wind_brings_the_downwind_wall_down_first() {
    let world = camp();
    let (downwind, upwind) = ((1, 10, 0), (-1, 10, 0));
    world.put(downwind.0, downwind.1, downwind.2, BLOCK_PLANKS);
    world.put(upwind.0, upwind.1, upwind.2, BLOCK_PLANKS);
    let mut wildfire = Wildfire::new();
    wildfire.set_weather(Weather::Clear, (0.8, 0.0));
    run(&mut wildfire, &world, &[FIRE], &PLAYER, 40.0);
    assert_eq!(world.get(downwind.0, downwind.1, downwind.2), BLOCK_BURNING_PLANKS, "downwind had not caught in a strong wind");
    assert_eq!(world.get(upwind.0, upwind.1, upwind.2), BLOCK_PLANKS, "upwind caught as fast as downwind");
}

/// A shut cobble hut round the fire: walls at 2, roof at 13.
fn hut(world: &TestWorld, door: bool) {
    for x in -2i32..=2 {
        for z in -2i32..=2 {
            world.put(x, 13, z, BLOCK_COBBLESTONE);
            for y in 10..13 {
                if (x.abs() == 2 || z.abs() == 2) && !(door && x == 2 && z == 0 && y <= 11) {
                    world.put(x, y, z, BLOCK_COBBLESTONE);
                }
            }
        }
    }
}

#[test]
fn a_shut_hut_fills_with_smoke_and_opening_the_door_thins_it_and_a_roof_hole_more() {
    let world = camp();
    hut(&world, false);
    let mut wildfire = Wildfire::new();
    let head = (1, 11, 1);
    run(&mut wildfire, &world, &[FIRE], &PLAYER, 120.0);
    let thick = wildfire.smoke_at(head);
    assert!(thick >= rules::SMOKE_CHOKES, "two minutes in a shut hut with a fire and the smoke is only {thick}");

    // A doorway lets some out and the room is still smoky: a house with a
    // way in is still a house with a fire in it.
    world.put(2, 10, 0, BLOCK_AIR);
    world.put(2, 11, 0, BLOCK_AIR);
    run(&mut wildfire, &world, &[FIRE], &PLAYER, 60.0);
    let doorway = wildfire.smoke_at(head);
    assert!(doorway < thick, "an open door let no smoke out: {doorway} against {thick}");
    assert!(doorway > 0.2, "an open door cleared the smoke out of a house altogether: {doorway}");

    // ...and a hole in the roof over the fire takes it down further.
    world.put(0, 13, 0, BLOCK_AIR);
    run(&mut wildfire, &world, &[FIRE], &PLAYER, 60.0);
    let holed = wildfire.smoke_at(head);
    assert!(holed < doorway, "a smoke hole did nothing a doorway had not: {holed} against {doorway}");
}

/// **Green or wet fuel smokes harder** (`SMOULDER_SMOKE`), which the room
/// and the soot learn from the fire map (`set_smouldering`): the same hut
/// fills twice as fast, and its ceiling blackens in half the time.
#[test]
fn green_wood_fills_a_hut_with_smoke_faster_and_soots_its_ceiling_sooner() {
    let burn = |smouldering: bool, seconds: f32| {
        let world = camp();
        hut(&world, true);
        let mut wildfire = Wildfire::new();
        if smouldering {
            wildfire.set_smouldering(vec![FIRE]);
        }
        run(&mut wildfire, &world, &[FIRE], &PLAYER, seconds);
        (wildfire.smoke_at((1, 11, 1)), soot(world.get(0, 13, 0)))
    };
    let (dry, _) = burn(false, 30.0);
    let (green, _) = burn(true, 30.0);
    assert!(green > dry * 1.5, "green wood smoked no harder than dry: {green} against {dry}");
    let early = SOOT_STAGE_SECONDS * 0.5 + 10.0;
    assert_eq!(burn(false, early).1, 0, "dry wood sooted the ceiling early");
    assert_eq!(burn(true, early).1, 1, "green wood sooted the ceiling no sooner than dry");
}

#[test]
fn the_ceiling_over_a_hearth_blackens_a_stage_at_a_time() {
    let world = camp();
    hut(&world, true);
    let mut wildfire = Wildfire::new();
    run(&mut wildfire, &world, &[FIRE], &PLAYER, SOOT_STAGE_SECONDS - 10.0);
    assert_eq!(soot(world.get(0, 13, 0)), 0, "the ceiling sooted before its time");
    run(&mut wildfire, &world, &[FIRE], &PLAYER, 20.0);
    assert_eq!(soot(world.get(0, 13, 0)), 1);
    assert_eq!(block_kind(world.get(0, 13, 0)), BLOCK_COBBLESTONE);
    assert_eq!(soot(world.get(1, 13, 0)), 0, "soot spread across the roof rather than over the fire");
}

#[test]
fn a_torch_on_a_wall_burns_what_its_wad_had_left_and_goes_out_facing_the_same_way() {
    // The wall torch is the hand torch's wad on a wall (`types::
    // BLOCK_WALL_TORCH`): it burns for what the hand left it, not for a
    // fresh wad, and goes out where it is -- the same wall, the same way
    // out of it. A torch adopted with no clock (a save from before the
    // clock, a torch the generator might write) gets a tarred hand
    // torch's whole fifteen minutes -- only a tarred torch goes on a
    // wall -- and not a pole's twenty.
    use primitive_shared::types::{faced, Facing, BLOCK_WALL_TORCH, BLOCK_WALL_TORCH_OUT};
    let world = camp();
    let at = (3, 11, 3);
    let lit = faced(BLOCK_WALL_TORCH, Facing::East);
    world.put(at.0, at.1, at.2, lit);
    let mut wildfire = Wildfire::new();
    wildfire.light_torch(at, 10.0);
    wildfire.on_block_changed(at.0, at.1, at.2);
    run(&mut wildfire, &world, &[], &PLAYER, 8.0);
    assert_eq!(world.get(at.0, at.1, at.2), lit, "the torch on the wall went out before its wad did");
    run(&mut wildfire, &world, &[], &PLAYER, 4.0);
    assert_eq!(world.get(at.0, at.1, at.2), faced(BLOCK_WALL_TORCH_OUT, Facing::East), "it did not go out on its wall, facing out of it");

    let fresh = (5, 11, 5);
    world.put(fresh.0, fresh.1, fresh.2, lit);
    wildfire.on_block_changed(fresh.0, fresh.1, fresh.2);
    run(&mut wildfire, &world, &[], &PLAYER, 1.0);
    let left = wildfire.torch_seconds_left(fresh).expect("a lit wall torch was not adopted");
    assert!(left <= primitive_shared::types::TARRED_TORCH_SECONDS, "a wall torch was given {left} seconds, a pole's wad");
}

#[test]
fn a_standing_torch_burns_out_and_resin_lights_it_again() {
    let world = camp();
    let top = (3, 11, 3);
    world.put(3, 10, 3, primitive_shared::types::BLOCK_STANDING_TORCH);
    world.put(top.0, top.1, top.2, BLOCK_STANDING_TORCH_LIT);
    let mut wildfire = Wildfire::new();
    wildfire.on_block_changed(top.0, top.1, top.2);
    // In the rain the whole time: resin does not care.
    wildfire.set_weather(Weather::Storm, (0.0, 0.0));
    run(&mut wildfire, &world, &[], &PLAYER, TORCH_SECONDS - 5.0);
    assert_eq!(world.get(top.0, top.1, top.2), BLOCK_STANDING_TORCH_LIT, "the rain or the clock put the torch out early");
    run(&mut wildfire, &world, &[], &PLAYER, 10.0);
    assert_eq!(world.get(top.0, top.1, top.2), BLOCK_STANDING_TORCH_OUT);
    assert!(wildfire.rewad_torch(&world, top));
    assert_eq!(world.get(top.0, top.1, top.2), BLOCK_STANDING_TORCH_LIT);
    assert!(!wildfire.rewad_torch(&world, top), "a lit torch took more resin");
}

#[test]
fn what_is_alight_survives_a_restart() {
    let dir = std::env::temp_dir().join(format!("primitive-wildfire-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let world = camp();
    world.put(4, 10, 4, BLOCK_BURNING_PLANKS);
    let mut wildfire = Wildfire::new();
    wildfire.on_block_changed(4, 10, 4);
    run(&mut wildfire, &world, &[], &PLAYER, 10.0);
    let left = wildfire.burn_seconds_left((4, 10, 4)).unwrap();
    assert!(wildfire.is_dirty());
    assert_eq!(wildfire.save(&dir).unwrap(), 1);
    let mut back = Wildfire::new();
    assert_eq!(back.load(&dir).unwrap(), 1);
    assert_eq!(back.burn_seconds_left((4, 10, 4)), Some(left));
    let _ = std::fs::remove_dir_all(&dir);
}

/// **A grown tree a grass fire reaches burns, chars in its own shape, and
/// leaves no leaf in the air.** The report: "после пожара листва остаётся
/// висеть в воздухе, стволы не горят и не падают". A tree the generator
/// grows is twigs and boughs, and neither was fuel -- a wood on fire burnt
/// its crowns and its floor, the trunks stood green, and every leaf the
/// flames had only met at a corner hung on over a bare black meadow. An
/// oak and a birch here, as the generator grows them, over dry grass lit at
/// one side, for twelve minutes of high summer.
#[test]
fn a_grown_tree_in_a_grass_fire_chars_where_it_stood_and_leaves_no_leaf_in_the_air() {
    use primitive_shared::types::{branch_width, is_bough, is_leafy, is_twig, BLOCK_BIRCH_LEAVES, BLOCK_CHARRED_BOUGH, BLOCK_DRY_GRASS};
    use primitive_shared::worldgen::tree_stage_cells;
    let world = TestWorld::default();
    for x in -16..=16 {
        for z in -16..=16 {
            world.put(x, 9, z, BLOCK_STONE);
            world.put(x, 10, z, BLOCK_DRY_GRASS);
        }
    }
    let mut wood = Vec::new();
    for (root, variant, leaves) in [((-4, 0), 7, BLOCK_LEAVES), ((5, 2), 12, BLOCK_BIRCH_LEAVES)] {
        for ((dx, dy, dz), id) in tree_stage_cells(3, variant, leaves, |_, _| 0).unwrap() {
            let at = (root.0 + dx, 9 + dy, root.1 + dz);
            world.put(at.0, at.1, at.2, id);
            if is_twig(id) || is_bough(id) {
                wood.push((at, id));
            }
        }
    }
    let mut wildfire = Wildfire::new();
    wildfire.set_calendar(primitive_shared::season::MIDSUMMER_WORLD_TIME);
    world.put(-8, 10, 0, primitive_shared::wildfire::alight(BLOCK_DRY_GRASS).unwrap());
    wildfire.on_block_changed(-8, 10, 0);
    run(&mut wildfire, &world, &[], &[(0.0, 10.0, 0.0)], 720.0);

    let mut charred = 0;
    for &(at, was) in &wood {
        let now = world.get(at.0, at.1, at.2);
        assert!(
            now == BLOCK_AIR || block_kind(now) == BLOCK_CHARRED_BOUGH,
            "a {} at {at:?} came through twelve minutes of fire as {}",
            primitive_shared::types::block_name(was),
            primitive_shared::types::block_name(now),
        );
        if now != BLOCK_AIR {
            assert_eq!(branch_width(now), branch_width(was), "a bough at {at:?} charred to another width");
            charred += 1;
        } else {
            assert!(is_twig(was), "a bough at {at:?} burnt away instead of charring");
        }
    }
    assert!(charred > 0, "nothing of either trunk is left standing");
    let look = |x, y, z| primitive_server_look(&world, x, y, z);
    let hanging = primitive_shared::wildfire::unsupported_leaves(look, (0, 16, 0), 12);
    assert!(hanging.is_empty(), "leaves left in the air: {hanging:?}");
    let left = (-16..=16)
        .flat_map(|x| (11..30).flat_map(move |y| (-16..=16).map(move |z| (x, y, z))))
        .filter(|&(x, y, z)| is_leafy(world.get(x, y, z)))
        .count();
    println!("{charred} charred boughs stand; {left} leaves are left, every one on wood");
}

/// **A twig that burns through is handed to the server to fell from**, and
/// what it held comes down by the felling's own rule: a limb standing on a
/// twig in the middle of a young tree's stem is on nothing once the twig is
/// gone ("стволы ... не падают"). The wildfire cannot fell -- the felling
/// is the server's -- so the step says where (`Stepped::burnt_through`).
#[test]
fn a_twig_that_burns_through_is_handed_out_and_what_stood_on_it_falls() {
    use primitive_shared::types::{branch, is_branch};
    let world = camp();
    world.put(4, 10, 4, branch(6));
    let alight = primitive_shared::wildfire::alight(branch(4)).unwrap();
    world.put(4, 11, 4, alight);
    for y in 12..=14 {
        world.put(4, y, 4, branch(4));
    }
    let mut wildfire = Wildfire::new();
    wildfire.on_block_changed(4, 11, 4);
    let mut through = Vec::new();
    for _ in 0..((primitive_shared::wildfire::TWIG_BURN_SECONDS + 2.0) * 20.0) as usize {
        through.extend(wildfire.step(&world, &[], &PLAYER, 0.05, 64).burnt_through);
        if !through.is_empty() {
            break;
        }
    }
    assert_eq!(through, vec![(4, 11, 4)], "the burnt-through twig was not handed out");
    let plan = crate::logic::felling::fell((4, 11, 4), |x, y, z| Some(world.get(x, y, z)), None);
    assert!(
        (12..=14).all(|y| plan.cleared.contains(&(4, y, 4)) || !is_branch(world.get(4, y, 4))),
        "the stem over the burnt twig stands on nothing: {plan:?}"
    );
}

fn primitive_server_look(world: &TestWorld, x: i32, y: i32, z: i32) -> Option<primitive_shared::types::BlockId> {
    Some(world.get(x, y, z))
}

/// **A leaf on a burnt twig falls; a leaf on the trunk stays.** The
/// spread's own call (`drop_unsupported_leaves`) on the cell a twig burnt
/// out of, with a clump the fire never licked on each side of it.
#[test]
fn the_leaves_a_burnt_twig_held_come_down_and_the_leaves_on_the_trunk_do_not() {
    use primitive_shared::types::branch;
    let world = camp();
    for y in 10..=14 {
        world.put(0, y, 4, branch(12));
    }
    // A twig out of the trunk's top, with a clump of leaves at its end --
    // and a clump on the trunk itself, touching it at a corner.
    world.put(1, 14, 4, branch(4));
    world.put(2, 14, 4, BLOCK_LEAVES);
    world.put(3, 15, 4, BLOCK_LEAVES);
    world.put(-1, 15, 5, BLOCK_LEAVES);
    // The twig burns through.
    world.put(1, 14, 4, BLOCK_AIR);
    let fell = drop_unsupported_leaves(&world, (1, 14, 4));
    let fell: Vec<_> = fell.iter().map(|c| (c.global_x, c.global_y, c.global_z)).collect();
    assert_eq!(fell, vec![(2, 14, 4), (3, 15, 4)], "the wrong leaves came down");
    assert_eq!(world.get(-1, 15, 5), BLOCK_LEAVES, "a leaf on the trunk came down with the twig's");
}

/// A fir or a pine as `worldgen::place_conifer` grows one: a column of its
/// logs `height` tall, rings of needles from a quarter of the way up, and a
/// needle on the tip.
fn conifer(
    world: &TestWorld,
    (x, z): (i32, i32),
    height: i32,
    (log, needles): (primitive_shared::types::BlockId, primitive_shared::types::BlockId),
) {
    let top = 9 + height;
    for y in (10 + height / 4)..=top {
        let radius = (1 + (top - y) / 2).min(2);
        for dz in -radius..=radius {
            for dx in -radius..=radius {
                if (dx.abs() == radius && dz.abs() == radius && radius > 1) || (dx, dz) == (0, 0) {
                    continue;
                }
                if world.get(x + dx, y, z + dz) == BLOCK_AIR {
                    world.put(x + dx, y, z + dz, needles);
                }
            }
        }
    }
    world.put(x, top + 1, z, needles);
    for y in 10..=top {
        world.put(x, y, z, log);
    }
}

/// The six cells sharing a face with `at`, and `at`.
fn and_beside(at: Cell) -> impl Iterator<Item = Cell> {
    std::iter::once(at).chain(
        [(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)].map(|d| (at.0 + d.0, at.1 + d.1, at.2 + d.2)),
    )
}

/// **A burnt grove is snags at many heights with bare branches, and trunks
/// down beside their stumps -- and nothing in the air.** Oaks, birches, firs
/// and pines, a dozen of them, in a meadow of dry grass lit at one side in
/// high summer, and the whole fire played out with both of the answers the
/// server gives to wood going out: the twig burnt through is felled from
/// (`fell`), and the tree whose fire is out is settled (`burnt_tree`).
#[test]
fn a_grove_that_burns_out_leaves_snags_and_fallen_trunks_and_nothing_in_the_air() {
    use crate::logic::felling::{burnt_tree, fell};
    use primitive_shared::snag::Fate;
    use primitive_shared::types::{
        block_kind, is_branch, is_leafy, BLOCK_BIRCH_LEAVES, BLOCK_DRY_GRASS, BLOCK_FIR_LOG, BLOCK_FIR_NEEDLES,
        BLOCK_PINE_LOG, BLOCK_PINE_NEEDLES,
    };
    use primitive_shared::worldgen::tree_stage_cells;
    let world = TestWorld::default();
    world.set_drought(1.0);
    for x in -22..=22 {
        for z in -22..=22 {
            world.put(x, 9, z, BLOCK_STONE);
            world.put(x, 10, z, BLOCK_DRY_GRASS);
        }
    }
    let feet = [
        (-12, -8),
        (-5, -10),
        (3, -9),
        (11, -7),
        (-13, 1),
        (-4, 0),
        (5, 2),
        (12, 0),
        (-10, 9),
        (-2, 10),
        (6, 8),
        (13, 10),
    ];
    for (k, &(x, z)) in feet.iter().enumerate() {
        match k % 4 {
            0 | 1 => {
                let leaves = if k % 4 == 0 { BLOCK_LEAVES } else { BLOCK_BIRCH_LEAVES };
                for ((dx, dy, dz), id) in tree_stage_cells(3, 5 + 13 * k as u32, leaves, |_, _| 0).unwrap() {
                    world.put(x + dx, 9 + dy, z + dz, id);
                }
            }
            2 => conifer(&world, (x, z), 9 + (k as i32 % 3), (BLOCK_FIR_LOG, BLOCK_FIR_NEEDLES)),
            _ => conifer(&world, (x, z), 10 + (k as i32 % 2), (BLOCK_PINE_LOG, BLOCK_PINE_NEEDLES)),
        }
    }
    let mut wildfire = Wildfire::new();
    wildfire.set_calendar(primitive_shared::season::MIDSUMMER_WORLD_TIME);
    for z in -22..=22 {
        world.put(-22, 10, z, primitive_shared::wildfire::alight(BLOCK_DRY_GRASS).unwrap());
        wildfire.on_block_changed(-22, 10, z);
    }
    let look = |x, y, z| Some(world.get(x, y, z));
    let mut settled = Vec::new();
    let mut seconds = 0.0;
    while seconds < 2400.0 {
        let stepped = wildfire.step(&world, &[], &[(0.0, 10.0, 0.0)], 0.05, 256);
        seconds += 0.05;
        let mut touched: Vec<Cell> = Vec::new();
        for &at in &stepped.burnt_through {
            let plan = fell(at, look, None);
            for &c in &plan.cleared {
                world.put(c.0, c.1, c.2, BLOCK_AIR);
                touched.push(c);
            }
            for &(c, block) in &plan.laid {
                world.put(c.0, c.1, c.2, block);
                touched.push(c);
            }
            for change in drop_unsupported_leaves(&world, at) {
                touched.push((change.global_x, change.global_y, change.global_z));
            }
        }
        for &at in &stepped.wood_out {
            for cell in and_beside(at) {
                let Some(burnt) = burnt_tree(cell, look, |_| false) else {
                    continue;
                };
                if !wildfire.settle(burnt.foot) {
                    continue;
                }
                for &(c, block) in &burnt.dressed {
                    world.put(c.0, c.1, c.2, block);
                    touched.push(c);
                }
                if let Some((_, plan)) = &burnt.fall {
                    for &c in &plan.cleared {
                        world.put(c.0, c.1, c.2, BLOCK_AIR);
                        touched.push(c);
                    }
                    for &(c, block) in &plan.laid {
                        world.put(c.0, c.1, c.2, block);
                        touched.push(c);
                    }
                    for c in primitive_shared::wildfire::unsupported_leaves(look, burnt.foot, 9) {
                        world.put(c.0, c.1, c.2, BLOCK_AIR);
                    }
                }
                settled.push(burnt);
            }
        }
        for c in touched {
            wildfire.on_block_changed(c.0, c.1, c.2);
        }
        if seconds > 60.0 && wildfire.burning() == 0 {
            break;
        }
    }
    println!("the fire was out after {seconds:.0} s; {} trees settled", settled.len());
    for b in &settled {
        println!("  {:?}: {:?}, {} dressed, fall {}", b.foot, b.fate, b.dressed.len(), b.fall.is_some());
    }

    // Every tree settled, each once, and both fates among them.
    let mut feet_settled: Vec<(i32, i32)> = settled.iter().map(|b| (b.foot.0, b.foot.2)).collect();
    feet_settled.sort_unstable();
    let mut planted: Vec<(i32, i32)> = feet.to_vec();
    planted.sort_unstable();
    assert_eq!(feet_settled, planted, "not every burnt tree was settled, or one was settled twice");
    let fell_over = settled.iter().filter(|b| matches!(b.fate, Fate::Falls { .. })).count();
    let snapped = settled.iter().filter(|b| matches!(b.fate, Fate::Snaps { .. })).count();
    assert!(fell_over >= 2 && snapped >= 2, "{fell_over} fell and {snapped} stood");

    // Nothing in the air: no leaf on nothing, and every piece and every log
    // joined through wood to something solid that is not wood.
    let loose = primitive_shared::wildfire::unsupported_leaves(look, (0, 20, 0), 26);
    assert!(loose.is_empty(), "leaves left in the air: {loose:?}");
    let left = (-26..=26)
        .flat_map(|x| (11..40).flat_map(move |y| (-26..=26).map(move |z| (x, y, z))))
        .filter(|&(x, y, z)| is_leafy(world.get(x, y, z)))
        .count();
    println!("{left} leaves the flames never reached are left, every one on wood");
    let is_wood = |b: primitive_shared::types::BlockId| {
        is_branch(b) || block_kind(b) == BLOCK_CHARRED_LOG || primitive_shared::wood::is_log(b)
    };
    let mut wood = HashSet::new();
    let mut held = Vec::new();
    for x in -26..=26 {
        for z in -26..=26 {
            for y in 10..40 {
                let here = world.get(x, y, z);
                if is_wood(here) {
                    wood.insert((x, y, z));
                    let under = world.get(x, y - 1, z);
                    if !is_wood(under) && primitive_shared::types::is_collidable(under) {
                        held.push((x, y, z));
                    }
                }
            }
        }
    }
    let mut reached: HashSet<Cell> = held.iter().copied().collect();
    while let Some(at) = held.pop() {
        for near in and_beside(at) {
            if wood.contains(&near) && reached.insert(near) {
                held.push(near);
            }
        }
    }
    let mut hanging: Vec<&Cell> = wood.iter().filter(|c| !reached.contains(c)).collect();
    hanging.sort_unstable();
    assert!(hanging.is_empty(), "wood left in the air: {hanging:?}");
    // ...and no pole of char cubes standing where a conifer stood.
    for &(x, z) in &feet {
        assert!(
            !(block_kind(world.get(x, 10, z)) == BLOCK_CHARRED_LOG && block_kind(world.get(x, 11, z)) == BLOCK_CHARRED_LOG),
            "a pole of char cubes still stands at {:?}",
            (x, z)
        );
    }
}

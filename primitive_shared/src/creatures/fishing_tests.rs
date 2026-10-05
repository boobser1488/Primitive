use super::*;
use crate::types::{BLOCK_AIR, BLOCK_STONE, BLOCK_WATER};
use std::collections::HashSet;

/// A world of stone with water where it is listed and air above y = 20,
/// and somewhere to put weed in it and a bank over it.
struct Pond {
    water: HashSet<(i32, i32, i32)>,
    /// Cells of the water that are kelp rather than open water.
    weed: HashSet<(i32, i32, i32)>,
    /// Cells of stone hanging in the air: a bank cut, a jetty.
    roof: HashSet<(i32, i32, i32)>,
}

impl Pond {
    /// A pool `w` by `l` and `depth` deep, its surface at y = 20.
    fn dug(w: i32, l: i32, depth: i32) -> Self {
        let mut water = HashSet::new();
        for x in 0..w {
            for z in 0..l {
                for y in (21 - depth)..=20 {
                    water.insert((x, y, z));
                }
            }
        }
        Pond {
            water,
            weed: HashSet::new(),
            roof: HashSet::new(),
        }
    }

    fn block(&self, x: i32, y: i32, z: i32) -> Option<BlockId> {
        Some(if self.weed.contains(&(x, y, z)) {
            crate::types::BLOCK_KELP
        } else if self.water.contains(&(x, y, z)) {
            BLOCK_WATER
        } else if self.roof.contains(&(x, y, z)) {
            BLOCK_STONE
        } else if y > 20 {
            BLOCK_AIR
        } else {
            BLOCK_STONE
        })
    }
}

fn spot(pond: &Pond, at: (i32, i32, i32)) -> Option<Spot> {
    survey(|x, y, z| pond.block(x, y, z), at)
}

/// The wait in water nobody has fished lately, in spring, on a bare
/// hook: the shape most of these tests ask about, with the three new
/// terms held still.
fn wait(spot: Spot, kind: Water, time_of_day: f32, weather: Weather, water_c: f32) -> Option<f32> {
    rod_wait_seconds(spot, kind, Moment::plain(time_of_day, weather, water_c), 0.0, 0, None)
}

#[test]
fn dry_land_is_not_water_to_fish() {
    let pond = Pond::dug(6, 6, 3);
    assert_eq!(spot(&pond, (20, 20, 20)), None, "stone surveyed as water");
    assert_eq!(spot(&pond, (2, 22, 2)), None, "air over a pond surveyed as water");
}

#[test]
fn a_puddle_one_block_across_holds_no_fish_for_a_rod_or_a_trap() {
    let puddle = Pond::dug(1, 1, 1);
    let found = spot(&puddle, (0, 20, 0)).expect("the puddle is water");
    assert_eq!(found.cells, 1);
    assert!(!found.holds_fish());
    for kind in [Water::Fresh, Water::Standing, Water::Salt] {
        assert_eq!(wait(found, kind, 0.25, Weather::Rain, 20.0), None, "a bite in a puddle");
        assert_eq!(trap_chance(found, kind, 20.0), 0.0, "a fish swam into a trap in a puddle");
    }
}

#[test]
fn a_pond_a_player_digs_is_water_a_fish_lives_in() {
    let pond = Pond::dug(3, 3, 3);
    let found = spot(&pond, (1, 20, 1)).expect("water");
    assert_eq!(found.depth, 3);
    assert_eq!(found.cells, 27);
    assert!(wait(found, Water::Standing, 0.5, Weather::Clear, 20.0).is_some());
}

#[test]
fn the_survey_is_the_same_from_any_depth_of_the_same_column() {
    let pond = Pond::dug(5, 5, 4);
    assert_eq!(spot(&pond, (2, 20, 2)), spot(&pond, (2, 17, 2)));
}

#[test]
fn a_float_on_the_bottom_of_the_shallows_takes_nothing() {
    let shallows = Pond::dug(9, 9, 1);
    let found = spot(&shallows, (4, 20, 4)).expect("water");
    assert!(found.holds_fish(), "eighty-one cells is plenty of water");
    assert_eq!(wait(found, Water::Fresh, 0.25, Weather::Clear, 20.0), None);
}

#[test]
fn deep_wide_water_bites_sooner_than_a_small_pond() {
    let small = spot(&Pond::dug(3, 4, 2), (1, 20, 1)).expect("water");
    let lake = spot(&Pond::dug(12, 12, 6), (6, 20, 6)).expect("water");
    let bite = |s| wait(s, Water::Standing, 0.5, Weather::Clear, 20.0).expect("a bite");
    assert!(bite(lake) * 2.0 < bite(small), "lake {} s against pond {} s", bite(lake), bite(small));
}

#[test]
fn the_rod_and_the_trap_want_different_water() {
    let shallows = spot(&Pond::dug(9, 9, 2), (4, 20, 4)).expect("water");
    let deep = spot(&Pond::dug(9, 9, 7), (4, 20, 4)).expect("water");
    // The trap: a river's shallows over a deep lake over the sea.
    let river_shallows = trap_chance(shallows, Water::Fresh, 20.0);
    assert!(river_shallows > trap_chance(deep, Water::Standing, 20.0));
    assert!(trap_chance(deep, Water::Standing, 20.0) > trap_chance(deep, Water::Salt, 20.0));
    assert!(river_shallows > trap_chance(deep, Water::Fresh, 20.0), "a trap liked deep water");
    // The rod: the deep sea over the river shallows.
    let rod = |s, k| wait(s, k, 0.5, Weather::Clear, 20.0).expect("a bite");
    assert!(rod(deep, Water::Salt) < rod(shallows, Water::Fresh), "the rod liked the shallows");
}

#[test]
fn dusk_bites_better_than_noon_and_noon_better_than_midnight() {
    for dusk in [0.25, 0.75] {
        assert!(hour_factor(dusk) > hour_factor(0.5) * 1.5, "twilight at {dusk} is no better than noon");
    }
    assert!(hour_factor(0.5) > hour_factor(0.0));
    // And no cliff anywhere in the day: a minute later is never twice
    // as good.
    let minute = 1.0 / (24.0 * 60.0);
    let mut t = 0.0;
    while t < 1.0 {
        let (a, b) = (hour_factor(t), hour_factor(t + minute));
        assert!((a / b - 1.0).abs() < 0.05, "a step in the hour at {t}: {a} then {b}");
        t += minute;
    }
}

#[test]
fn rain_brings_the_fish_up_and_a_storm_puts_them_down() {
    assert!(weather_factor(Weather::Rain) > weather_factor(Weather::Clear));
    assert!(weather_factor(Weather::Storm) < weather_factor(Weather::Clear));
}

#[test]
fn cold_water_is_slow_water_and_still_water_to_fish() {
    assert!(cold_factor(0.0) < cold_factor(8.0));
    assert!(cold_factor(8.0) < cold_factor(20.0));
    assert!(cold_factor(-30.0) > 0.0, "winter stopped the fish altogether");
    assert!((cold_factor(12.0) - 1.0).abs() < 1e-5, "warm water still slowed the fish");
}

#[test]
fn each_kind_of_water_offers_the_fish_that_lives_in_it() {
    // **The rod agrees with the water.** What can take the hook is drawn
    // from the fish that live in that place (`rod_odds`), so the deep sea
    // is the only water that can give a cod, a lake deep enough to swim
    // in is the only one that can give a pike, cold running water is the
    // trout's, and the school is in all of them. The table itself is
    // `animals::Species::lives_in`; this is the rod reading it.
    use crate::worldgen::Biome;
    // On a worm, which is the bait every fish in the game will take
    // something of: what this is about is the *water*, so the hook is
    // held still. A bare hook would narrow it to the school and the
    // herring (`Bait::tempts`), which is the test below.
    let here = |biome, spot| -> Vec<&'static str> {
        rod_odds(biome, spot, Habitat::plain(Water::Fresh), Some(Bait::Worm)).into_iter().map(|(species, _)| species.name()).collect()
    };
    let deep_sea = spot(&Pond::dug(9, 9, 9), (4, 20, 4)).expect("water");
    let shallow = spot(&Pond::dug(9, 9, 2), (4, 20, 4)).expect("water");
    let lake = spot(&Pond::dug(9, 9, 5), (4, 20, 4)).expect("water");

    assert!(here(Biome::Ocean, deep_sea).contains(&"cod"), "no cod off a nine-block shelf");
    assert!(!here(Biome::Ocean, shallow).contains(&"cod"), "a cod in the surf");
    assert!(here(Biome::Ocean, shallow).contains(&"herring"), "no herring in the shallow sea");

    assert!(here(Biome::Plains, lake).contains(&"pike"), "no pike in a meadow lake");
    assert!(!here(Biome::Plains, shallow).contains(&"pike"), "a pike in two blocks of pond");
    assert!(!here(Biome::River, lake).contains(&"pike"), "a pike in running water");

    assert!(here(Biome::River, shallow).contains(&"trout"), "no trout in a river");
    assert!(!here(Biome::Plains, lake).contains(&"trout"), "a trout in a warm lake");

    // ...and the school is everywhere there is water at all to fish.
    for (biome, water) in [(Biome::Ocean, deep_sea), (Biome::River, shallow), (Biome::Plains, lake)] {
        assert!(here(biome, water).contains(&"fish"), "no school in {}", biome.name());
    }
}

/// Every fish that could take this hook, in this water, with this on it.
fn could_take(biome: Biome, spot: Spot, bait: Option<Bait>) -> Vec<Species> {
    rod_odds(biome, spot, Habitat::plain(Water::Fresh), bait).into_iter().map(|(species, _)| species).collect()
}

#[test]
fn a_fish_is_only_caught_in_water_that_has_it() {
    let deep_sea = spot(&Pond::dug(9, 9, 9), (4, 20, 4)).expect("water");
    let shallow_sea = spot(&Pond::dug(9, 9, 3), (4, 20, 4)).expect("water");
    let lake = spot(&Pond::dug(12, 12, 5), (6, 20, 6)).expect("water");
    // The cod is off the shelf and nowhere else -- not in the shallows
    // over the same sand, and not up a river.
    assert!(could_take(Biome::Ocean, deep_sea, Some(Bait::Scrap)).contains(&Species::Cod));
    assert!(!could_take(Biome::Ocean, shallow_sea, Some(Bait::Scrap)).contains(&Species::Cod), "a cod in the surf");
    assert!(!could_take(Biome::River, deep_sea, Some(Bait::Scrap)).contains(&Species::Cod), "a cod up a river");
    // The pike wants a lake it has to be swum in, and lives in warm
    // standing water rather than in the river.
    assert!(could_take(Biome::Plains, lake, Some(Bait::Scrap)).contains(&Species::Pike));
    assert!(!could_take(Biome::River, lake, Some(Bait::Scrap)).contains(&Species::Pike), "a pike in the river");
    // The trout is the river and the cold country.
    assert!(could_take(Biome::River, lake, Some(Bait::Worm)).contains(&Species::Trout));
    assert!(!could_take(Biome::Plains, lake, Some(Bait::Worm)).contains(&Species::Trout), "a trout in a warm pond");
    // ...and whatever the roll, nothing comes out of water that has
    // nothing in it.
    for roll in 0..20 {
        let roll = roll as f32 / 20.0;
        let caught = rod_species(Biome::River, deep_sea, Habitat::plain(Water::Fresh), Some(Bait::Scrap), roll);
        assert!(caught != Some(Species::Cod) && caught != Some(Species::Pike), "{caught:?} came up a river");
    }
}

#[test]
fn what_a_fish_is_worth_is_the_fish_and_not_a_second_table() {
    // The count comes off `Species::drops`, so a cod is three fish and
    // a herring is one without `fishing` holding a number of its own.
    let fish = |species: Species| -> u32 {
        species.drops().iter().filter(|&&(block, _)| block == crate::types::BLOCK_RAW_FISH).map(|&(_, n)| n).sum()
    };
    assert_eq!(fish(Species::Cod), 3);
    assert_eq!(fish(Species::Pike), 3);
    assert_eq!(fish(Species::Trout), 2);
    assert_eq!(fish(Species::Herring), 1);
    assert_eq!(fish(Species::Fish), 1);
}

#[test]
fn different_bait_catches_different_fish_and_a_bare_hook_catches_the_commonest() {
    let sea = spot(&Pond::dug(9, 9, 9), (4, 20, 4)).expect("water");
    let river = spot(&Pond::dug(9, 9, 4), (4, 20, 4)).expect("water");
    // Meat takes the fish that eat fish, and nothing else wants it much.
    assert!(Bait::tempts(Some(Bait::Scrap), Species::Pike) > Bait::tempts(Some(Bait::Worm), Species::Pike));
    assert!(Bait::tempts(Some(Bait::Scrap), Species::Cod) > Bait::tempts(Some(Bait::Grub), Species::Cod));
    // The fly and the grub are the trout's, and a berry is nobody's.
    assert!(Bait::tempts(Some(Bait::Fly), Species::Trout) > Bait::tempts(Some(Bait::Worm), Species::Trout));
    assert_eq!(Bait::tempts(Some(Bait::Berry), Species::Pike), 0.0, "a pike ate a berry");
    assert!(!could_take(Biome::Plains, river, Some(Bait::Berry)).contains(&Species::Pike));
    // **The bare hook is never nothing**: the school still takes it,
    // slowly, so a player who has dug no worms is never stopped.
    let bare = could_take(Biome::Ocean, sea, None);
    assert!(bare.contains(&Species::Fish), "a bare hook caught nothing at all");
    assert!(!bare.contains(&Species::Cod), "a bare hook took a cod");
    let slow = wait(sea, Water::Salt, 0.5, Weather::Clear, 20.0).expect("a bite");
    let baited =
        rod_wait_seconds(sea, Water::Salt, Moment::plain(0.5, Weather::Clear, 20.0), 0.0, 0, Some(Bait::Worm))
            .expect("a bite");
    assert!(baited < slow, "a worm ({baited} s) was no faster than a bare hook ({slow} s)");
    // ...and the fly is the one that is not eaten.
    assert!(Bait::keeps(Bait::Fly));
    for bait in [Bait::Worm, Bait::Grub, Bait::Berry, Bait::Bread, Bait::Scrap] {
        assert!(!bait.keeps(), "{bait:?} stayed on the hook");
    }
    // Every bait is an item, and every one of those items is that bait.
    for bait in Bait::ALL {
        assert_eq!(Bait::of_block(bait.block()), Some(bait));
    }
    assert_eq!(Bait::of_block(crate::types::BLOCK_STONE), None);
}

#[test]
fn a_spot_fished_out_bites_slower_and_comes_back_on_its_own() {
    let lake = spot(&Pond::dug(12, 12, 5), (6, 20, 6)).expect("water");
    let rested = wait(lake, Water::Standing, 0.5, Weather::Clear, 20.0).expect("a bite");
    let spent = rod_wait_seconds(lake, Water::Standing, Moment::plain(0.5, Weather::Clear, 20.0), SPOT_HOLDS, 0, None)
        .expect("a bite");
    assert!(spent > rested * 3.0, "a fished-out lake ({spent} s) fishes like a rested one ({rested} s)");
    assert!(spent <= ROD_LONGEST_SECONDS, "a spot said \"not here\" in {spent} s, which reads as a broken rod");
    // Never dead, though: the float still goes under eventually, because
    // a spot that stopped would read as a bug.
    assert!(spent.is_finite() && spent > 0.0);
    // And it comes back by itself, all the way, in its own time.
    assert!(pressure_recovered(SPOT_HOLDS, SPOT_RECOVERS_SECONDS) < SPOT_HOLDS);
    assert_eq!(pressure_recovered(SPOT_HOLDS, SPOT_RECOVERS_SECONDS * SPOT_HOLDS), 0.0);
    assert_eq!(pressure_recovered(0.0, 10.0), 0.0, "a rested spot went into debt");
    // Two casts a few blocks apart are one spot; twenty blocks apart are
    // two.
    assert_eq!(spot_key((100, 20, 100)), spot_key((102, 20, 103)));
    assert_ne!(spot_key((100, 20, 100)), spot_key((124, 20, 100)));
}

#[test]
fn weed_and_shade_are_worth_something_and_never_worth_more_than_the_hour() {
    let open = Pond::dug(9, 9, 4);
    let bare = spot(&open, (4, 20, 4)).expect("water");
    assert_eq!(bare.weeds, 0);
    assert!(!bare.shade, "open water read as shaded");
    // The same pool with weed through it and a bank over the float.
    let mut weedy = Pond::dug(9, 9, 4);
    weedy.weed.extend((2..7).flat_map(|x| (2..7).map(move |z| (x, 20, z))));
    weedy.roof.insert((4, 23, 4));
    let cover = spot(&weedy, (4, 20, 4)).expect("water");
    assert!(cover.weeds > 0, "a reedbed counted as open water");
    assert!(cover.shade, "a bank over the float was not shade");
    assert!(cover_factor(cover) > cover_factor(bare));
    // ...and it is a third at most: dusk is still the bigger decision.
    assert!(cover_factor(cover) < 1.4, "weed is worth {} of a spot", cover_factor(cover));
    assert!(
        hour_factor(0.25) / hour_factor(0.5) > cover_factor(cover) / cover_factor(bare),
        "a reedbed at noon beats open water at dusk"
    );
}

#[test]
fn the_season_moves_the_fish_and_the_cold_moves_them_again() {
    assert!(season_factor(Season::Spring) > season_factor(Season::Autumn));
    assert!(season_factor(Season::Autumn) > season_factor(Season::Winter));
    // The two are separate: a warm pool in winter still fishes badly,
    // and a cold one in spring does too.
    let lake = spot(&Pond::dug(12, 12, 5), (6, 20, 6)).expect("water");
    let one = |season, water_c| {
        let moment = Moment { time_of_day: 0.5, weather: Weather::Clear, coming: None, water_c, season };
        rod_wait_seconds(lake, Water::Standing, moment, 0.0, 0, None).expect("a bite")
    };
    assert!(one(Season::Winter, 18.0) > one(Season::Spring, 18.0), "winter fished as well as spring");
    assert!(one(Season::Spring, 0.0) > one(Season::Spring, 18.0), "an ice hole fished as well as May");
}

#[test]
fn casting_distance_follows_the_hold() {
    // Nothing held is the shortest throw there is, and it is still a
    // throw: a flick over the reeds at your feet.
    assert!(cast_distance(cast_power(0.0)) >= CAST_NEAREST - 0.01);
    assert!(cast_distance(cast_power(CAST_CHARGE_SECONDS)) >= CAST_FARTHEST - 0.01);
    // Holding it longer never throws it shorter, and holding it past the
    // wind-up never throws it further.
    let mut last = 0.0;
    let mut held = 0.0;
    while held < CAST_CHARGE_SECONDS * 2.0 {
        let distance = cast_distance(cast_power(held));
        assert!(distance >= last - 1e-5, "holding {held}s threw {distance} after {last}");
        assert!(distance <= CAST_FARTHEST + 1e-5, "a throw carried {distance}");
        last = distance;
        held += 0.02;
    }
    // The leash has to reach past the longest throw, and this is the
    // assertion that says so: a float at the far end of a full cast is
    // still a line in the water.
    assert!(cast_holds((0.0, 21.0, 0.0), (0, 20, CAST_FARTHEST as i32)));
}

#[test]
fn a_full_throw_over_a_wide_lake_comes_down_inside_the_lines_own_leash_from_a_low_bank_and_a_high_one() {
    // A lake whose surface is the top of y = 20, as wide as anybody
    // could throw over.
    let lake = |x: i32, y: i32, z: i32| {
        Some(if (-40..40).contains(&x) && (2..80).contains(&z) && y <= 20 && y > 14 {
            BLOCK_WATER
        } else if y > 20 || (z >= 2 && y > 14) {
            BLOCK_AIR
        } else {
            BLOCK_STONE
        })
    };
    for bank in [0.0f32, 1.0, 4.0] {
        // Standing on the bank `bank` blocks over the water, looking out.
        let eye = (0.5, 21.0 + bank + 1.6, 1.5);
        let at = cast_target(eye, (0.0, -0.3, 1.0), 1.0, lake).expect("a full throw found no lake");
        let out = (at.2 as f32 + 0.5 - eye.2).abs();
        assert!(out <= CAST_FARTHEST + 0.75, "from a bank {bank} up, a full throw came down {out:.1} blocks out");
        assert!(cast_holds(eye, at), "from a bank {bank} up, a full throw to {at:?} is past the line's leash");
    }
}

#[test]
fn a_throw_lands_where_it_was_aimed_and_stops_at_what_is_in_the_way() {
    // A pond from z = 6 to z = 15, the player on the bank at z = 1.
    let pond = |x: i32, y: i32, z: i32| {
        Some(if (0..20).contains(&x) && (3..18).contains(&z) && y <= 20 && y > 15 {
            BLOCK_WATER
        } else if y > 20 {
            BLOCK_AIR
        } else {
            BLOCK_STONE
        })
    };
    let eye = (10.5, 21.6, 1.5);
    let flat = (0.0, -0.06, 1.0);
    let near = cast_target(eye, flat, 0.0, pond).expect("a flick reaches the near edge");
    let far = cast_target(eye, flat, 1.0, pond).expect("a full throw reaches");
    assert!(far.2 > near.2, "the full throw ({}) landed nearer than the flick ({})", far.2, near.2);
    // Aimed left, it lands left: the hold is the distance and the aim is
    // the direction.
    let left = cast_target(eye, (-0.6, -0.06, 1.0), 1.0, pond).expect("a throw across the pond");
    assert!(left.0 < far.0, "a throw aimed left landed at x {} against {}", left.0, far.0);
    // A wall between the player and the water stops it.
    let walled = |x: i32, y: i32, z: i32| {
        if z == 2 && y > 20 && y < 25 {
            Some(BLOCK_STONE)
        } else {
            pond(x, y, z)
        }
    };
    assert_eq!(cast_target(eye, flat, 1.0, walled), None, "the line went through a wall");
    // Straight up is not a cast.
    assert_eq!(cast_target(eye, (0.0, 1.0, 0.0), 1.0, pond), None);
    // A chunk this side has not got is not water.
    assert_eq!(cast_target(eye, flat, 1.0, |_, _, _| None), None);
}

#[test]
fn a_big_fish_fought_carelessly_parts_the_line_and_a_small_one_forgives_it() {
    // Hauling without pause: the strain gets away on a pike and does
    // not on the school.
    let hauled = |species| {
        let mut fight = Fight::new(species);
        let mut out = Fought::On;
        for _ in 0..600 {
            out = fight.step(0.05, true);
            if out != Fought::On {
                break;
            }
        }
        out
    };
    assert_eq!(hauled(Species::Pike), Fought::Lost, "a pike hauled at came straight in");
    assert_eq!(hauled(Species::Fish), Fought::Landed, "the first fish a player ever hooks got away");
    // A line given whenever the fish runs comes in, however big it is.
    let mut fight = Fight::new(Species::Cod);
    let mut out = Fought::On;
    for _ in 0..3000 {
        let reeling = fight.running() < 0.45 && fight.strain < 0.7;
        out = fight.step(0.05, reeling);
        if out != Fought::On {
            break;
        }
    }
    assert_eq!(out, Fought::Landed, "a cod played properly still got away");
    // And doing nothing at all loses ground without ever losing the
    // fish outright: the line goes slack, it does not part.
    let mut idle = Fight::new(Species::Trout);
    for _ in 0..200 {
        assert_eq!(idle.step(0.05, false), Fought::On);
    }
    assert_eq!(idle.strain, 0.0, "a slack line was still under strain");
    assert_eq!(idle.gained, 0.0);
}

#[test]
fn a_trap_is_in_the_water_only_with_water_on_two_sides() {
    let mut river = Pond::dug(9, 9, 2);
    // On the bank beside the pond: one face to the water.
    assert!(trap_water(|x, y, z| river.block(x, y, z), (9, 20, 4)).is_none(), "a basket on the bank fished");
    // Set in the water: the cell is the trap, and water round it.
    river.water.remove(&(4, 20, 4));
    let (found, side) = trap_water(|x, y, z| river.block(x, y, z), (4, 20, 4)).expect("a trap in a pond");
    assert!(found.holds_fish());
    assert!(river.water.contains(&side), "the trap was told its water is {side:?}, which is not water");
    // ...and in a puddle-sized notch it is in the water and fishes nothing.
    let mut notch = Pond::dug(3, 1, 1);
    notch.water.remove(&(1, 20, 0));
    let (found, _) = trap_water(|x, y, z| notch.block(x, y, z), (1, 20, 0)).expect("water on two sides");
    assert_eq!(trap_chance(found, Water::Fresh, 20.0), 0.0, "a trap in a ditch caught a fish");
}

#[test]
fn a_trap_fills_in_about_a_day_and_a_half_in_the_best_water_and_never_overnight() {
    let best = spot(&Pond::dug(12, 12, 2), (6, 20, 6)).expect("water");
    let per_day = trap_chance(best, Water::Fresh, 20.0) * 4.0;
    assert!((1.5..=2.5).contains(&per_day), "{per_day} fish a day in the best river");
    assert!(f32::from(TRAP_HOLDS) / per_day > 1.0, "a trap is full in under a day");
}

#[test]
fn a_cast_ends_when_the_fisher_walks_away() {
    assert!(cast_holds((0.5, 21.6, 0.5), (3, 20, 0)));
    assert!(!cast_holds((20.5, 21.6, 0.5), (3, 20, 0)));
}

// ---- the water decides the fish ----

/// The share of every catch this fish is, in this water.
fn share(biome: Biome, spot: Spot, habitat: Habitat, bait: Option<Bait>, species: Species) -> f32 {
    let odds = rod_odds(biome, spot, habitat, bait);
    let total: f32 = odds.iter().map(|&(_, w)| w).sum();
    odds.iter().filter(|&&(s, _)| s == species).map(|&(_, w)| w).sum::<f32>() / total.max(1e-6)
}

#[test]
fn the_colour_of_the_water_decides_which_fish_takes() {
    let river = spot(&Pond::dug(9, 9, 4), (4, 20, 4)).expect("water");
    // A cold clear stream and a warm brown one, in the same country.
    let cold = Habitat { kind: Water::Fresh, chill: 0.9, silt: 0.6 };
    let brown = Habitat { kind: Water::Fresh, chill: 0.15, silt: 0.05 };
    let trout = |h| share(Biome::River, river, h, Some(Bait::Worm), Species::Trout);
    assert!(
        trout(cold) > trout(brown) * 2.0,
        "a cold clear river is {} trout and a warm brown one {}",
        trout(cold),
        trout(brown)
    );
    // ...and the pike is the other corner: the warm marsh, not the milk
    // off a glacier.
    let marsh = Habitat { kind: Water::Standing, chill: 0.1, silt: 0.05 };
    let glacier = Habitat { kind: Water::Standing, chill: 0.9, silt: 0.95 };
    let lake = spot(&Pond::dug(12, 12, 5), (6, 20, 6)).expect("water");
    let pike = |h| share(Biome::Swamp, lake, h, Some(Bait::Scrap), Species::Pike);
    assert!(pike(marsh) > pike(glacier) * 1.5, "a marsh {} pike, a glacier lake {}", pike(marsh), pike(glacier));
    // A weight and never a gate: the rare fish is rare, not gone.
    assert!(trout(brown) > 0.0, "a trout was ruled out of a river by its colour");
    for species in Species::ALL.iter().copied().filter(|s| s.swims()) {
        for h in [cold, brown, marsh, glacier] {
            assert!(habitat_weight(species, h) > 0.0, "{species:?} cannot live in {h:?}");
        }
    }
}

#[test]
fn a_marsh_gives_small_fish_and_a_deep_clear_lake_big_ones() {
    let lake = spot(&Pond::dug(12, 12, 6), (6, 20, 6)).expect("water");
    let bog = spot(&Pond::dug(4, 4, 2), (1, 20, 1)).expect("water");
    let clear = Habitat { kind: Water::Standing, chill: 0.4, silt: 0.5 };
    let peat = Habitat { kind: Water::Standing, chill: 0.3, silt: 0.05 };
    let [lake_small, _, lake_big] = size_odds(lake, clear, 0.0, Some(Bait::Worm));
    let [bog_small, _, bog_big] = size_odds(bog, peat, 0.0, Some(Bait::Worm));
    assert!(lake_big > bog_big * 3.0, "a deep lake is {lake_big} big fish, a bog {bog_big}");
    assert!(bog_small > lake_small * 1.5, "a bog is {bog_small} small fish, a deep lake {lake_small}");
    for odds in [size_odds(lake, clear, 0.0, None), size_odds(bog, peat, SPOT_HOLDS, Some(Bait::Scrap))] {
        assert!((odds.iter().sum::<f32>() - 1.0).abs() < 1e-4, "{odds:?} are not odds");
    }
}

#[test]
fn meat_on_the_hook_is_fewer_bites_of_bigger_fish() {
    let lake = spot(&Pond::dug(12, 12, 5), (6, 20, 6)).expect("water");
    let water = Habitat::plain(Water::Standing);
    let big = |bait| size_odds(lake, water, 0.0, bait)[2];
    assert!(big(Some(Bait::Scrap)) > big(Some(Bait::Worm)) * 1.5, "meat took no bigger fish than a worm");
    assert!(big(Some(Bait::Worm)) > big(Some(Bait::Grub)), "a grub took bigger fish than a worm");
    assert!(Bait::Scrap.appeal() < Bait::Worm.appeal(), "meat brought bites as often as a worm");
}

#[test]
fn a_frog_on_the_hook_is_for_the_pike_and_brings_the_biggest_fish() {
    // The frog's whole case as bait: the pike wants it more than it wants
    // anything else, the sea's small fish will not have it, and what it
    // brings is bigger than meat brings -- for fewer bites than a worm.
    for bait in Bait::ALL.into_iter().filter(|&b| b != Bait::Frog) {
        assert!(
            Bait::tempts(Some(Bait::Frog), Species::Pike) > Bait::tempts(Some(bait), Species::Pike),
            "a pike wants {bait:?} as much as a frog"
        );
    }
    assert_eq!(Bait::tempts(Some(Bait::Frog), Species::Herring), 0.0, "a herring took a frog");
    let lake = spot(&Pond::dug(12, 12, 5), (6, 20, 6)).expect("water");
    let water = Habitat::plain(Water::Standing);
    let big = |bait| size_odds(lake, water, 0.0, bait)[2];
    assert!(big(Some(Bait::Frog)) > big(Some(Bait::Scrap)), "a frog took no bigger fish than meat");
    assert!(Bait::Frog.appeal() < Bait::Worm.appeal(), "a frog brought bites as often as a worm");
    assert_eq!(Bait::of_block(crate::types::BLOCK_FROG), Some(Bait::Frog));
    assert!(!Bait::Frog.keeps(), "a frog stayed on the hook after the pike took it");
}

#[test]
fn a_fished_bank_loses_its_big_fish_before_it_loses_its_bites() {
    let lake = spot(&Pond::dug(12, 12, 5), (6, 20, 6)).expect("water");
    let water = Habitat::plain(Water::Standing);
    let rested = size_odds(lake, water, 0.0, Some(Bait::Worm))[2];
    let tired = size_odds(lake, water, SPOT_HOLDS * 0.5, Some(Bait::Worm))[2];
    let moment = Moment::plain(0.25, Weather::Clear, 18.0);
    let wait = |taken| rod_wait_seconds(lake, Water::Standing, moment, taken, 0, Some(Bait::Worm)).expect("a bite");
    // Half fished: the big fish much fewer, the bites only slower.
    assert!(tired < rested * 0.75, "big fish {rested} rested and {tired} half fished out");
    assert!(wait(SPOT_HOLDS * 0.5) < wait(0.0) * 2.0, "half a bank fished stopped the bites");
}

#[test]
fn a_big_fish_is_more_fish_and_a_small_one_is_never_nothing() {
    for species in Species::ALL.iter().copied().filter(|s| s.swims()) {
        let [small, middling, big] = Size::ALL.map(|size| catch_count(species, size));
        assert!(small >= 1, "a small {species:?} was no fish at all");
        assert!(small <= middling && middling < big, "{species:?}: {small} {middling} {big}");
    }
    assert_eq!(catch_count(Species::Pike, Size::Big), 5, "a big pike is a day's food");
    assert_eq!(catch_count(Species::Fish, Size::Middling), 1);
    for size in Size::ALL {
        assert_eq!(Size::of_code(size.code()), size, "{size:?} did not survive the wire");
    }
}

// ---- the hour and the sky ----

#[test]
fn the_last_minutes_before_rain_are_the_best_bite_there_is() {
    let soon = Some((Weather::Rain, 20.0));
    assert!(front_factor(Weather::Clear, soon) > weather_factor(Weather::Rain), "the rain itself beat the front");
    assert!(front_factor(Weather::Clear, Some((Weather::Storm, 20.0))) > 1.5, "a storm coming is no front");
    // Too far off, dry to dry, and wet to dry are nothing; nobody
    // knowing is nothing.
    assert_eq!(front_factor(Weather::Clear, Some((Weather::Rain, FRONT_SECONDS + 60.0))), 1.0);
    assert_eq!(front_factor(Weather::Clear, Some((Weather::Clear, 5.0))), 1.0);
    assert_eq!(front_factor(Weather::Rain, Some((Weather::Clear, 5.0))), 1.0);
    assert_eq!(front_factor(Weather::Clear, None), 1.0);
    // No cliff: a second nearer is never much better.
    let mut t = FRONT_SECONDS + 10.0;
    while t > 0.0 {
        let a = front_factor(Weather::Clear, Some((Weather::Rain, t)));
        let b = front_factor(Weather::Clear, Some((Weather::Rain, t - 1.0)));
        assert!(b >= a && b - a < 0.02, "a step in the front at {t} s: {a} then {b}");
        t -= 1.0;
    }
    // ...and it is a bite the rod gives, not only a number.
    let lake = spot(&Pond::dug(12, 12, 5), (6, 20, 6)).expect("water");
    let calm = Moment::plain(0.4, Weather::Clear, 18.0);
    let coming = Moment { coming: soon, ..calm };
    let wait = |m| rod_wait_seconds(lake, Water::Standing, m, 0.0, 0, Some(Bait::Worm)).expect("a bite");
    assert!(wait(coming) < wait(calm) * 0.7, "rain coming made the wait {} against {}", wait(coming), wait(calm));
}

#[test]
fn a_clear_noon_puts_the_fish_off_the_shallows_and_not_off_the_deep_hole() {
    let shallow_noon = glare_factor(0.5, Weather::Clear, 2, false);
    assert!(shallow_noon <= 0.55, "a clear noon over two blocks of water is {shallow_noon}");
    assert!(glare_factor(0.5, Weather::Clear, 6, true) > 0.9, "the deep hole under the willow is off at noon");
    assert!(glare_factor(0.5, Weather::Rain, 2, false) > 0.8, "an overcast noon was as bright as a clear one");
    for dusk in [0.25, 0.75, 0.0] {
        assert!((glare_factor(dusk, Weather::Clear, 2, false) - 1.0).abs() < 1e-4, "glare at {dusk}");
    }
    // So noon is the worst hour of the daylight in the shallows, and not
    // in the deep water.
    let day = |t: f32, depth| hour_factor(t) * glare_factor(t, Weather::Clear, depth, false);
    assert!(day(0.5, 2) < day(0.35, 2) * 0.7, "noon fished the shallows as well as the morning");
    assert!(day(0.5, 7) > day(0.35, 7) * 0.8, "noon put the deep water off as badly as the shallows");
}

#[test]
fn winter_is_slow_and_a_hole_in_the_ice_gives_some_of_it_back() {
    // A lake under a lid of ice, with one hole cut in it.
    let mut lake = Pond::dug(9, 9, 4);
    let mut ice = HashSet::new();
    for x in 0..9 {
        for z in 0..9 {
            if (x, z) != (4, 4) {
                lake.water.remove(&(x, 20, z));
                ice.insert((x, 20, z));
            }
        }
    }
    let world = |x: i32, y: i32, z: i32| {
        if ice.contains(&(x, y, z)) {
            Some(crate::types::BLOCK_ICE)
        } else {
            lake.block(x, y, z)
        }
    };
    let hole = survey(world, (4, 20, 4)).expect("the hole is water");
    assert!(hole.iced >= ICED_LID, "a lake under ice read as open water: {} iced", hole.iced);
    assert!(hole.holds_fish() && hole.depth >= MIN_ROD_DEPTH);
    // A throw at the ice meets the ice. A line lowered into the hole
    // goes down it.
    let eye = (4.5, 22.6, 3.3);
    assert_eq!(cast_target(eye, (0.0, -0.06, 1.0), 0.5, world), None, "a throw went through the ice");
    let down = (0.0, -2.1, 1.2);
    assert_eq!(cast_target(eye, down, 0.0, world), Some((4, 20, 4)), "a line lowered missed the hole");
    // ...and the hole draws the fish: slower than spring, faster than
    // the same winter water with no ice on it.
    let open = spot(&Pond::dug(9, 9, 4), (4, 20, 4)).expect("water");
    let winter = Moment { season: Season::Winter, ..Moment::plain(0.3, Weather::Clear, 1.0) };
    let spring = Moment::plain(0.3, Weather::Clear, 14.0);
    let wait = |s, m| rod_wait_seconds(s, Water::Standing, m, 0.0, 0, Some(Bait::Worm)).expect("a bite");
    assert!(wait(hole, winter) < wait(open, winter) * 0.75, "the hole was no better than open winter water");
    assert!(wait(hole, winter) > wait(open, spring), "a hole in the ice fished like May");
    // A line lowered into stone is no line.
    assert_eq!(lowered_line(eye, (0.0, -1.0, 0.0), |_, _, _| Some(BLOCK_STONE)), None, "a line was lowered into stone");
}

#[test]
fn a_shoal_at_the_float_is_worth_walking_to_and_never_worth_more_than_the_hour() {
    assert_eq!(shoal_factor(0), 1.0);
    assert!(shoal_factor(SHOAL_FULL) > shoal_factor(1));
    assert_eq!(shoal_factor(SHOAL_FULL), shoal_factor(SHOAL_FULL * 5), "more fish than a shoal kept paying");
    assert!(hour_factor(0.25) / hour_factor(0.5) > shoal_factor(SHOAL_FULL), "a shoal at noon beats dusk");
}

// ---- the float ----

#[test]
fn the_strike_window_is_fair_for_every_fish() {
    for species in Species::ALL.iter().copied().filter(|s| s.swims()) {
        let bite = bite_of(species);
        // A second and a half: a slow hand and a slow line with a second
        // to spare.
        assert!(bite.window() >= 1.5, "{species:?} gives {} s to strike", bite.window());
        // A tremble long enough to be seen, and a dip that is its own
        // movement rather than a flicker.
        assert!(bite.nibble >= 0.6 && bite.dip >= 0.5, "{species:?}: {bite:?}");
        // Some trembles come to nothing, and most do not.
        assert!(bite.nothing > 0.0 && bite.nothing < 0.5, "{species:?}: {bite:?}");
    }
    // The float says what is down there: the school pecks longest, the
    // pike runs longest.
    assert!(bite_of(Species::Fish).nibble > bite_of(Species::Pike).nibble);
    assert!(bite_of(Species::Pike).take > bite_of(Species::Fish).take);
}

// ---- the fight and the rod ----

/// Plays a fight with a hand that reads only the gauge, a tenth of a
/// second late: reels until it reads `high`, gives line until `low`.
fn by_the_gauge(mut fight: Fight, low: f32, high: f32) -> (Fought, f32) {
    let mut reeling = true;
    let mut seen = std::collections::VecDeque::from([fight.tension(), fight.tension()]);
    for _ in 0..6000 {
        let late = seen.pop_front().unwrap_or(0.0);
        if reeling && late >= high {
            reeling = false;
        } else if !reeling && late <= low {
            reeling = true;
        }
        let out = fight.step(0.05, reeling);
        seen.push_back(fight.tension());
        if out != Fought::On {
            return (out, fight.age);
        }
    }
    (Fought::On, fight.age)
}

/// Plays one with a hand that also watches the rod: never reels into a
/// run.
fn by_the_run(mut fight: Fight) -> Fought {
    for _ in 0..6000 {
        let reeling = fight.running() < 0.45 && fight.tension() < 0.7;
        let out = fight.step(0.05, reeling);
        if out != Fought::On {
            return out;
        }
    }
    Fought::On
}

#[test]
fn every_fish_of_every_size_comes_in_to_a_player_who_gives_line_when_it_runs() {
    for species in Species::ALL.iter().copied().filter(|s| s.swims()) {
        for size in Size::ALL {
            let out = by_the_run(Fight::sized(species, size, 1.0));
            assert_eq!(out, Fought::Landed, "a {size:?} {species:?} played well got away");
        }
    }
    // Reading the gauge alone brings in everything but the heaviest sea
    // fish, which is the deep sea's prize and wants the rod watched too.
    for species in [Species::Fish, Species::Trout, Species::Pike, Species::Herring] {
        for size in Size::ALL {
            let (out, age) = by_the_gauge(Fight::sized(species, size, 1.0), 0.3, 0.6);
            assert_eq!(out, Fought::Landed, "a {size:?} {species:?} on the gauge alone: {out:?} at {age} s");
        }
    }
    // And a big fish is a longer fight, not a shorter one.
    let (_, middling) = by_the_gauge(Fight::sized(Species::Pike, Size::Middling, 1.0), 0.3, 0.6);
    let (_, big) = by_the_gauge(Fight::sized(Species::Pike, Size::Big, 1.0), 0.3, 0.6);
    assert!(big > middling * 1.5, "a big pike took {big} s and a middling one {middling} s");
}

#[test]
fn a_worn_rod_parts_its_line_sooner_and_a_lost_big_fish_can_break_it() {
    assert_eq!(line_limit(1.0), 1.0);
    assert_eq!(line_limit(0.3), 1.0, "a rod with most of its life left was already weak");
    assert!(line_limit(0.05) < 0.85, "a rod on its last fish held like a new one");
    // The gauge says so: the same strain reads nearer parting.
    let mut worn = Fight::sized(Species::Pike, Size::Middling, line_limit(0.0));
    let mut sound = Fight::sized(Species::Pike, Size::Middling, 1.0);
    worn.strain = 0.6;
    sound.strain = 0.6;
    assert!(worn.tension() > sound.tension());
    // ...and it parts sooner: the same pike hauled at the same way goes
    // earlier on the worn rod.
    let parted = |limit| {
        let mut fight = Fight::sized(Species::Pike, Size::Middling, limit);
        while fight.step(0.01, true) == Fought::On {}
        fight.age
    };
    assert!(parted(line_limit(0.0)) < parted(1.0) * 0.9, "a worn rod held as long as a sound one");
    // What a parted line costs: a lot more for a heavy fish -- more
    // than a worn rod has left -- and never a new rod at one go.
    let durability = crate::types::tool_durability(crate::types::BLOCK_FISHING_ROD).expect("a rod wears");
    assert!(snap_shock(Species::Cod, Size::Big) >= 8, "a big cod lost cost the rod {}", snap_shock(Species::Cod, Size::Big));
    assert!(snap_shock(Species::Fish, Size::Small) <= 2);
    assert!(snap_shock(Species::Cod, Size::Big) < durability / 4, "one lost fish breaks a new rod");
}

// ---- the water seen from the bank ----

#[test]
fn fish_rise_most_at_dusk_before_rain_and_least_at_a_clear_winter_noon() {
    let dusk_before_rain = Moment { coming: Some((Weather::Rain, 30.0)), ..Moment::plain(0.75, Weather::Clear, 16.0) };
    let winter_noon = Moment { season: Season::Winter, ..Moment::plain(0.5, Weather::Clear, 1.0) };
    let ordinary = Moment::plain(0.4, Weather::Clear, 16.0);
    assert!(rise_rate(dusk_before_rain) > rise_rate(ordinary) * 2.0);
    assert!(rise_rate(winter_noon) < rise_rate(ordinary) * 0.3, "a winter noon rose {}", rise_rate(winter_noon));
    // The rise *is* the bite: what makes the fish bite makes them rise.
    let lake = spot(&Pond::dug(12, 12, 5), (6, 20, 6)).expect("water");
    let bite = |m| 1.0 / rod_wait_seconds(lake, Water::Standing, m, 0.0, 0, Some(Bait::Worm)).expect("a bite");
    assert!(
        (rise_rate(dusk_before_rain) / rise_rate(ordinary)) > 0.5 * (bite(dusk_before_rain) / bite(ordinary)),
        "the water rose less than the fish bit"
    );
}

#[test]
fn fish_jumping_is_a_forecast_of_rain() {
    let calm = Moment::plain(0.3, Weather::Clear, 16.0);
    let coming = Moment { coming: Some((Weather::Rain, 15.0)), ..calm };
    for species in Species::ALL.iter().copied().filter(|s| s.swims()) {
        assert!(leap_share(species, coming) > leap_share(species, calm) * 2.0, "{species:?} did not jump more before rain");
        assert!(leap_share(species, coming) < 1.0, "every rise of a {species:?} was a leap");
    }
    // The trout is the one that leaps; the school dimples.
    assert!(leap_share(Species::Trout, calm) > leap_share(Species::Fish, calm));
}

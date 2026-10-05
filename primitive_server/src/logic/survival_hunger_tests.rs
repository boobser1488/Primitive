use super::*;
use primitive_shared::types::{BLOCK_BERRIES, BLOCK_COBBLESTONE, BLOCK_COOKED_MEAT};

/// Runs `seconds` of game time through `digest` at a 20 Hz tick.
fn live_for(vitals: &mut Vitals, seconds: f32, effort: Effort) {
    let dt = 1.0 / 20.0;
    for _ in 0..((seconds / dt) as usize) {
        vitals.digest(effort, dt);
    }
}

#[test]
fn a_jug_of_mead_warms_a_cold_body_on_a_full_stomach_and_never_past_comfortable() {
    use primitive_shared::types::BLOCK_JUG_MEAD;
    let mut vitals = Vitals::new();
    vitals.set_warmth(body::CHILLED, 0.0);
    assert_eq!(vitals.eat(BLOCK_JUG_MEAD), Outcome::Changed, "a cold player could not drink it");
    assert!((vitals.body_c - (body::CHILLED + food::MEAD_WARMTH_C)).abs() < 1e-4);
    // Warm already: no hotter.
    let mut warm = Vitals::new();
    warm.set_warmth(body::COMFORT_HIGH - 1.0, 0.0);
    warm.warm_by(food::MEAD_WARMTH_C);
    assert_eq!(warm.body_c, body::COMFORT_HIGH);
}

#[test]
fn a_new_player_starts_full() {
    let vitals = Vitals::new();
    assert_eq!(vitals.nourishment_fraction(), 1.0);
    assert!(!vitals.needs_food_report(), "a fresh player is already in sync");
}

#[test]
fn standing_about_for_ten_minutes_barely_registers() {
    // The first claim the rates make: what makes you hungry is what
    // you did, not how long you were logged in. Ten minutes is a
    // whole in-game day at the default clock.
    let mut vitals = Vitals::new();
    live_for(&mut vitals, 600.0, Effort::IDLE);
    assert!(
        vitals.nourishment_fraction() > 0.7,
        "ten idle minutes took the bar to {}",
        vitals.nourishment_fraction()
    );
    // ...and specifically, it has not crossed the line where wounds
    // stop closing, or standing still would be a punishment.
    assert!(vitals.nourishment_fraction() >= food::REGEN_THRESHOLD);
}

#[test]
fn an_evening_of_digging_does() {
    let mut idle = Vitals::new();
    let mut working = Vitals::new();
    live_for(&mut idle, 600.0, Effort::IDLE);
    live_for(&mut working, 600.0, Effort { sprinting: false, mining: true, swimming: false });
    assert!(
        working.nourishment() < idle.nourishment() - 2.0,
        "ten minutes of mining cost {} against an idle {}",
        20.0 - working.nourishment(),
        20.0 - idle.nourishment()
    );
}

#[test]
fn sprinting_and_digging_at_once_costs_both() {
    let mut one = Vitals::new();
    let mut both = Vitals::new();
    live_for(&mut one, 300.0, Effort { sprinting: true, mining: false, swimming: false });
    live_for(&mut both, 300.0, Effort { sprinting: true, mining: true, swimming: false });
    assert!(both.nourishment() < one.nourishment());
}

/// **Drink from something that is going somewhere.** The three
/// waters, as the three things they do to a player: see
/// `body::Water`.
#[test]
fn a_stream_quenches_a_pond_makes_you_ill_and_the_sea_makes_you_thirstier() {
    use primitive_shared::body::Water;
    let mouthful = body::DRINK_HYDRATION;

    let mut river = Vitals::new();
    river.set_hydration(body::MAX_HYDRATION * 0.5);
    assert!(river.drink_water(Water::Fresh, mouthful));
    assert!(river.hydration() > body::MAX_HYDRATION * 0.5, "a stream did not quench");
    assert_eq!(river.sick_for(), 0.0, "running water made somebody ill");

    let mut pond = Vitals::new();
    pond.set_hydration(body::MAX_HYDRATION * 0.5);
    pond.catch_the_next_illness();
    assert!(pond.drink_water(Water::Standing, mouthful));
    assert!(pond.hydration() > body::MAX_HYDRATION * 0.5, "a pond did not quench at all");
    assert!(pond.illness_owed() > 0.0, "an unlucky mouthful of a pond cost nothing");

    // ...and the sea takes water out of a body rather than putting
    // it in, which is the one thing everybody knows about drinking
    // at sea and no game ever models.
    let mut sea = Vitals::new();
    sea.set_hydration(body::MAX_HYDRATION * 0.5);
    sea.catch_the_next_illness();
    let before = sea.hydration();
    assert!(sea.drink_water(Water::Salt, mouthful));
    assert!(sea.hydration() < before, "the sea quenched thirst");
    assert!(sea.illness_owed() > pond.illness_owed(), "the sea is no worse than a pond");

    // The illness takes health slowly and stops a wound closing
    // while it lasts -- which is most of what it costs.
    let mut ill = Vitals::new();
    // Thirsty enough to drink at all: a full player cannot, which
    // is `drink`'s own rule and the reason a pond is only ever a
    // mistake somebody had a reason to make.
    ill.set_hydration(body::MAX_HYDRATION * 0.5);
    ill.hurt(5.0, "a boar");
    ill.last_damage = Instant::now() - std::time::Duration::from_secs_f32(REGEN_DELAY_SECS + 1.0);
    ill.catch_the_next_illness();
    ill.drink_water(Water::Standing, mouthful);
    ill.digest_now();
    let health = ill.health();
    assert_eq!(ill.regenerate(10.0), Outcome::Unchanged, "an ill player healed");
    assert!(!matches!(ill.sicken(10.0), Outcome::Unchanged), "being ill cost nothing");
    assert!(ill.health() < health, "the sickness took no health");

    // ...and it ends.
    let mut over = Vitals::new();
    over.catch_the_next_illness();
    over.drink_water(Water::Standing, mouthful);
    over.digest_now();
    over.sicken(body::SICKNESS_SECONDS.0 + 1.0);
    assert_eq!(over.sick_for(), 0.0, "the illness never wore off");
}

/// **Two in five, and later.** A pond makes about forty drinkers in a
/// hundred ill (`body::WATER_ILLNESS_CHANCE`), and none of them feels it
/// until `body::DIGESTION_SECONDS` have gone by.
#[test]
fn a_pond_makes_two_drinkers_in_five_ill_and_only_after_the_water_has_gone_down() {
    use primitive_shared::body::Water;
    let mut ill = 0;
    let drinkers = 2000;
    for seed in 0..drinkers {
        let mut vitals = Vitals::new();
        vitals.set_roll_seed(seed * 7919);
        vitals.set_hydration(body::MAX_HYDRATION * 0.5);
        assert!(vitals.drink_water(Water::Standing, body::DRINK_HYDRATION));
        ill += usize::from(vitals.illness_owed() > 0.0);
    }
    let share = ill as f32 / drinkers as f32;
    assert!((share - body::WATER_ILLNESS_CHANCE).abs() < 0.04, "{share} of pond drinkers fell ill");

    let mut vitals = Vitals::new();
    vitals.set_hydration(body::MAX_HYDRATION * 0.5);
    vitals.catch_the_next_illness();
    vitals.drink_water(Water::Standing, body::DRINK_HYDRATION);
    let health = vitals.health();
    let tick = 0.05;
    let mut t = 0.0;
    while t < body::DIGESTION_SECONDS - 1.0 {
        vitals.sicken(tick);
        t += tick;
    }
    assert_eq!(vitals.sick_for(), 0.0, "the illness arrived {t}s after the mouthful, before digestion");
    assert_eq!(vitals.health(), health, "a player was hurt by water still on its way down");
    for _ in 0..40 {
        vitals.sicken(tick);
    }
    assert!(vitals.sick_for() > 0.0, "the illness never arrived");
    assert!(vitals.health() < health, "the illness arrived and took nothing");
}

#[test]
fn a_second_bad_mouthful_does_not_put_off_the_first() {
    use primitive_shared::body::Water;
    let mut vitals = Vitals::new();
    vitals.set_hydration(0.0);
    vitals.catch_the_next_illness();
    vitals.drink_water(Water::Standing, 1.0);
    vitals.sicken(body::DIGESTION_SECONDS * 0.75);
    vitals.catch_the_next_illness();
    vitals.drink_water(Water::Standing, 1.0);
    vitals.sicken(body::DIGESTION_SECONDS * 0.3);
    assert!(vitals.sick_for() > 0.0, "drinking again reset the clock of the first mouthful");
}

/// **Swimming is work, and swimming loaded is harder work.** The
/// player asked for both; the numbers are `Effort::swimming` and
/// `load::swim_effort`.
#[test]
fn swimming_costs_more_than_walking_and_a_loaded_swimmer_costs_most() {
    let spent = |effort: Effort, kilograms: f32| -> f32 {
        let mut vitals = Vitals::new();
        vitals.set_carried_weight(kilograms);
        let before = vitals.nourishment();
        vitals.digest(effort, 60.0);
        before - vitals.nourishment()
    };
    let walking = spent(Effort::IDLE, 0.0);
    let swimming = spent(
        Effort {
            swimming: true,
            ..Effort::IDLE
        },
        0.0,
    );
    let loaded = spent(
        Effort {
            swimming: true,
            ..Effort::IDLE
        },
        primitive_shared::load::SWIM_SINK_KG,
    );
    assert!(swimming > walking * 3.0, "a minute of swimming cost {swimming}");
    assert!(
        loaded > swimming * 1.5,
        "swimming with a stone pack cost {loaded} against {swimming} empty"
    );
}

/// **Past half a load, a swimmer does not float at all.** The other
/// half of the same mechanic, and the half the client acts on: see
/// `load::buoyancy`, which the physics multiplies its lift by.
#[test]
fn a_heavy_pack_takes_a_swimmer_under() {
    use primitive_shared::load::{buoyancy, SWIM_FREE_KG, SWIM_SINK_KG};
    assert_eq!(buoyancy(0.0), 1.0, "an empty player sank");
    assert_eq!(buoyancy(SWIM_FREE_KG), 1.0, "a light pack cost buoyancy");
    assert_eq!(buoyancy(SWIM_SINK_KG), 0.0, "half a load still floated");
    assert_eq!(buoyancy(SWIM_SINK_KG * 4.0), 0.0);
    let middle = buoyancy((SWIM_FREE_KG + SWIM_SINK_KG) / 2.0);
    assert!((middle - 0.5).abs() < 0.01, "the ramp is not a ramp: {middle}");
    // ...and nonsense from a save or a mod floats rather than
    // drowning somebody: the safe direction, as everywhere else in
    // this file.
    assert_eq!(buoyancy(f32::NAN), 1.0);
}

#[test]
fn a_night_at_home_makes_the_next_half_day_cost_a_quarter_less_food_and_then_it_is_gone() {
    use primitive_shared::comfort::{RESTED_HUNGER, RESTED_SECONDS};
    use primitive_shared::food::MAX_NOURISHMENT;
    let spent = |rested: bool, seconds: f32| {
        let mut vitals = Vitals::new();
        vitals.set_nourishment(MAX_NOURISHMENT);
        if rested {
            vitals.rest_at_home();
        }
        vitals.digest(Effort::IDLE, seconds);
        MAX_NOURISHMENT - vitals.nourishment()
    };
    let (plain, rested) = (spent(false, 300.0), spent(true, 300.0));
    assert!(
        (rested / plain - RESTED_HUNGER).abs() < 0.01,
        "five minutes rested cost {rested} against {plain} tired"
    );
    // After the half day, the ordinary rate again.
    let mut vitals = Vitals::new();
    vitals.set_nourishment(MAX_NOURISHMENT);
    vitals.rest_at_home();
    for _ in 0..(RESTED_SECONDS as usize) {
        vitals.digest(Effort::IDLE, 1.0);
    }
    assert_eq!(vitals.rested_for(), 0.0, "the rest outlasted its half day");
    let before = vitals.nourishment();
    vitals.digest(Effort::IDLE, 300.0);
    assert!((before - vitals.nourishment() - plain).abs() < 1e-3, "the rest was still at work after it ran out");
}

#[test]
fn a_hungry_player_stops_healing_before_they_start_starving() {
    // The order matters more than either rule: hunger is supposed to
    // be noticed as "why am I not getting better" long before it is
    // noticed as damage.
    let mut vitals = Vitals::new();
    vitals.hurt(8.0, "a boar");
    vitals.last_damage = Instant::now() - std::time::Duration::from_secs_f32(REGEN_DELAY_SECS + 1.0);
    assert_eq!(vitals.regenerate(1.0), Outcome::Changed, "a fed player heals");

    vitals.set_nourishment(food::MAX_NOURISHMENT * (food::REGEN_THRESHOLD - 0.05));
    let held = vitals.health();
    assert_eq!(vitals.regenerate(10.0), Outcome::Unchanged, "a hungry player healed");
    assert_eq!(vitals.health(), held);
    // ...and is still nowhere near dying of it.
    assert!(!vitals.is_dead());
}

/// **A mixed diet heals three times as fast as one thing.** The
/// mechanic the player asked for, stated as the only number it
/// touches: variety is not a bar and not a buff, it is how quickly
/// a wound closes -- see `food::diet_regen_factor`.
#[test]
fn a_player_who_eats_one_thing_heals_a_third_as_fast_as_one_who_eats_three() {
    let heal = |groups: &[food::Group]| -> f32 {
        let mut vitals = Vitals::new();
        vitals.hurt(10.0, "a boar");
        vitals.last_damage =
            Instant::now() - std::time::Duration::from_secs_f32(REGEN_DELAY_SECS + 1.0);
        let now = Instant::now();
        for &group in groups {
            vitals.ate_group(group, now);
        }
        let before = vitals.health();
        assert_eq!(vitals.regenerate(10.0), Outcome::Changed);
        vitals.health() - before
    };

    let one = heal(&[food::Group::Meat]);
    let two = heal(&[food::Group::Meat, food::Group::Plant]);
    let three = heal(&food::Group::ALL);
    assert!(one > 0.0, "a player living on meat alone never heals");
    assert!(two > one, "the second group bought nothing");
    assert!(three > two, "the third group bought nothing");
    assert!(
        (three / one - 3.0).abs() < 0.01,
        "three groups heal {:.2} times as fast as one, not three",
        three / one
    );

    // ...and a meal is forgotten. A player who ate bread two days
    // ago is a player who has not eaten bread.
    let mut stale = Vitals::new();
    stale.ate_group(
        food::Group::Grain,
        Instant::now() - std::time::Duration::from_secs_f32(food::DIET_MEMORY_SECS + 1.0),
    );
    assert_eq!(stale.diet_groups(), 0, "a forgotten meal still counted");
}

#[test]
fn an_empty_stomach_eventually_kills_and_says_why() {
    let mut vitals = Vitals::new();
    vitals.set_hunger_seed(5);
    vitals.set_nourishment(0.0);
    // A one-second day, so the days of grace are seconds and what is
    // under test is the rolls after them.
    vitals.set_day_length(1.0);
    let mut cause = None;
    // An hour at 20 Hz: the rolls are chance, so long enough for any
    // seed. See `food::STARVATION_ROLL_SECONDS`.
    // ...and the clock on the ground after it, which is where a starving
    // body dies now (`downed`).
    for _ in 0..72_000 {
        let outcome = match vitals.digest(Effort::IDLE, 0.05) {
            Outcome::Died { cause } => Outcome::Died { cause },
            _ => vitals.step_downed(0.05),
        };
        if let Outcome::Died { cause: why } = outcome {
            cause = Some(why);
            break;
        }
    }
    assert_eq!(cause.as_deref(), Some("starved"));
    assert!(vitals.is_dead());
}

#[test]
fn starving_takes_long_enough_to_do_something_about() {
    // About eight minutes from the bar emptying, at full health, and never
    // a minute and a half: the rolls are chance, so the bounds are wide
    // and every seed of a handful has to fall inside them.
    for seed in 0..8u64 {
        let mut vitals = Vitals::new();
        vitals.set_hunger_seed(seed);
        vitals.set_nourishment(0.0);
        // The grace in seconds: see the test above.
        vitals.set_day_length(1.0);
        let mut seconds = 0.0;
        while !vitals.is_dead() && seconds < 3600.0 {
            vitals.digest(Effort::IDLE, 0.05);
            vitals.step_downed(0.05);
            seconds += 0.05;
        }
        assert!(seconds > 180.0, "seed {seed}: starved to death in {seconds}s");
        assert!(seconds < 1800.0, "seed {seed}: starvation is not a threat at {seconds}s");
    }
}

#[test]
fn an_empty_stomach_takes_one_point_at_a_time_and_only_every_five_seconds() {
    // Never a drain: health goes in whole points, and never two inside
    // one five-second roll.
    let mut vitals = Vitals::new();
    vitals.set_hunger_seed(3);
    vitals.set_nourishment(0.0);
    vitals.set_day_length(1.0);
    let mut last = vitals.health();
    let mut since_last_hit = f32::INFINITY;
    for _ in 0..(600.0 / 0.05) as usize {
        vitals.digest(Effort::IDLE, 0.05);
        since_last_hit += 0.05;
        let now = vitals.health();
        if now < last {
            assert!((last - now - 1.0).abs() < 1e-4, "hunger took {} in one tick", last - now);
            assert!(since_last_hit > 4.9, "two points of hunger {since_last_hit}s apart");
            since_last_hit = 0.0;
        }
        last = now;
    }
    assert!(vitals.health() < MAX_HEALTH, "ten minutes of an empty stomach took nothing");
}

/// One long step -- a night slept through, which the server charges
/// in a single `digest` and `drink_down` -- has to cost what the same
/// hours cost a tick at a time.
///
/// It did not: the bar emptying *anywhere* inside the step billed
/// starvation for the whole of it, so a player who lay down with a
/// few mouthfuls left was charged four hundred seconds of an empty
/// stomach for the forty it was really empty, and woke dead from full
/// health.
#[test]
fn a_night_slept_through_in_one_step_starves_and_parches_no_harder_than_the_same_night_lived_tick_by_tick() {
    const NIGHT: f32 = 405.0;
    // Food for all but the last forty-five seconds of the night.
    let food = Effort::IDLE.drain(NIGHT - 45.0, 0.0);
    let mut ticked = Vitals::new();
    let mut slept = Vitals::new();
    ticked.set_hunger_seed(11);
    slept.set_hunger_seed(11);
    ticked.set_nourishment(food);
    slept.set_nourishment(food);
    for _ in 0..(NIGHT / 0.05) as usize {
        ticked.digest(Effort::IDLE, 0.05);
    }
    slept.digest(Effort::IDLE, NIGHT);
    assert!(!ticked.is_dead(), "the night lived tick by tick should be survivable");
    assert!(!slept.is_dead(), "slept through, the same night killed");
    assert!(
        (ticked.health() - slept.health()).abs() < 1.0,
        "hunger: ticked {} against slept {}",
        ticked.health(),
        slept.health()
    );

    // ...and the same for thirst.
    let resting = body::Exertion::RESTING;
    let water = resting.thirst_per_second() * (NIGHT - 5.0);
    let mut ticked = Vitals::new();
    let mut slept = Vitals::new();
    ticked.set_hydration(water);
    slept.set_hydration(water);
    for _ in 0..(NIGHT / 0.05) as usize {
        ticked.drink_down(resting, 0.05);
    }
    slept.drink_down(resting, NIGHT);
    assert!(!ticked.is_dead(), "the dry night lived tick by tick should be survivable");
    assert!(!slept.is_dead(), "slept through, the same dry night killed");
    assert!(
        (ticked.health() - slept.health()).abs() < 1.0,
        "thirst: ticked {} against slept {}",
        ticked.health(),
        slept.health()
    );
}

/// **Cooking had to stop being an optimisation.**
///
/// A roast filled more of the bar than the raw haunch, and that is a
/// sum: a player in a hurry skips the fire and loses a little. Now
/// raw flesh leaves them ill for three quarters of a minute, which
/// makes eating it a decision with a wrong answer most of the time
/// and a right one when you are starving in the dark with no fire.
///
/// The illness is the *same* one a stale river gives, on purpose --
/// see `food::sickness_seconds`.
#[test]
fn raw_flesh_and_bad_mushrooms_leave_a_player_ill_and_cooking_does_not() {
    use primitive_shared::types::{
        BLOCK_COOKED_MEAT, BLOCK_RAW_MEAT, BLOCK_ROTTEN, BLOCK_TOADSTOOL,
    };
    let mut vitals = Vitals::new();
    vitals.nourishment = 2.0;
    vitals.eat(BLOCK_COOKED_MEAT);
    assert_eq!(vitals.illness_owed(), 0.0, "a roast should not make anybody ill");

    // Owed rather than felt: a meal's illness waits for digestion
    // (`body::DIGESTION_SECONDS`), and what this test is about is how
    // much of it there will be.
    let mut vitals = Vitals::new();
    vitals.nourishment = 2.0;
    vitals.eat(BLOCK_RAW_MEAT);
    let raw = vitals.illness_owed();
    assert!(raw > 0.0, "raw flesh should sit badly");

    // ...and the worse things are worse, in the order anybody would
    // guess: a bad mushroom is the longest of the three.
    let illness = |block| {
        let mut vitals = Vitals::new();
        vitals.nourishment = 2.0;
        vitals.eat(block);
        vitals.illness_owed()
    };
    assert!(illness(BLOCK_ROTTEN) > raw, "rot should be worse than raw");
    assert!(
        illness(BLOCK_TOADSTOOL) > illness(BLOCK_ROTTEN),
        "a toadstool should be the worst of them"
    );

    // **Two raw haunches are one bad afternoon, not two.** Taken as
    // the longer of the two rather than added, or a player who ate
    // three would be ill for the rest of the day and would read that
    // as the game being broken.
    let mut vitals = Vitals::new();
    vitals.nourishment = 0.0;
    vitals.eat(BLOCK_RAW_MEAT);
    vitals.eat(BLOCK_RAW_MEAT);
    assert!(
        (vitals.illness_owed() - raw).abs() < 1e-3,
        "two raw meals gave {} of illness against one meal's {raw}",
        vitals.illness_owed()
    );
}

#[test]
fn eating_fills_and_spends_and_a_full_player_does_neither() {
    let mut vitals = Vitals::new();
    let ate = |outcome: Outcome| !matches!(outcome, Outcome::Unchanged);
    assert!(!ate(vitals.eat(BLOCK_COOKED_MEAT)), "ate on a full stomach");
    assert_eq!(vitals.nourishment(), food::MAX_NOURISHMENT);

    vitals.set_nourishment(4.0);
    assert!(ate(vitals.eat(BLOCK_BERRIES)));
    assert_eq!(vitals.nourishment(), 6.0);
    assert!(ate(vitals.eat(BLOCK_COOKED_MEAT)));
    assert_eq!(vitals.nourishment(), 16.0);
    // Stone is not a meal, and asking to eat it spends nothing.
    assert!(!ate(vitals.eat(BLOCK_COBBLESTONE)));
    assert_eq!(vitals.nourishment(), 16.0);
}

#[test]
fn a_toadstool_is_eaten_and_then_paid_for() {
    // The mistake, end to end on the vitals: it goes down (so the
    // gesture is not refused), it takes health *through the path
    // that announces a death*, and it empties rather than fills.
    let mut vitals = Vitals::new();
    vitals.set_nourishment(12.0);
    let before = vitals.health();
    let outcome = vitals.eat(primitive_shared::types::BLOCK_TOADSTOOL);
    assert!(!matches!(outcome, Outcome::Unchanged), "the game refused the mistake");
    assert!(vitals.health() < before, "it cost nothing");
    assert!(vitals.nourishment() < 12.0, "a bad mushroom fed somebody");

    // ...and on somebody already nearly gone it is the last thing
    // they can take: it puts them on the ground (`downed`), reported
    // as a change rather than swallowed as a scratch.
    let mut dying = Vitals::new();
    dying.set_health(2.0);
    assert_eq!(dying.eat(primitive_shared::types::BLOCK_TOADSTOOL), Outcome::Changed);
    assert!(dying.is_downed(), "a toadstool on the last two points left the eater standing");
}

#[test]
fn the_dead_neither_starve_nor_eat() {
    let mut vitals = Vitals::new();
    vitals.hurt(f32::MAX, "killed");
    vitals.set_nourishment(0.0);
    assert_eq!(vitals.digest(Effort::IDLE, 10.0), Outcome::Unchanged);
    assert_eq!(vitals.eat(BLOCK_COOKED_MEAT), Outcome::Unchanged);
    vitals.jumped();
    assert_eq!(vitals.nourishment(), 0.0);
}

#[test]
fn coming_back_comes_back_fed() {
    // Respawning starving is not a death penalty, it is a loop: two
    // minutes to live, no food, and the same death again.
    let mut vitals = Vitals::new();
    vitals.set_hunger_seed(5);
    vitals.set_nourishment(0.0);
    while !vitals.is_dead() {
        vitals.digest(Effort::IDLE, 1.0);
        vitals.step_downed(1.0);
    }
    vitals.respawn();
    assert_eq!(vitals.nourishment_fraction(), 1.0);
    assert!(vitals.needs_food_report(), "the client was never told");
}

#[test]
fn only_a_visible_change_is_worth_a_packet() {
    // This runs twenty times a second per player for a number that
    // takes forty minutes to cross the bar.
    let mut vitals = Vitals::new();
    vitals.digest(Effort::IDLE, 0.05);
    assert!(!vitals.needs_food_report(), "reporting noise-level changes");
    vitals.set_nourishment(4.0);
    vitals.mark_food_reported();
    assert!(!vitals.needs_food_report());
    vitals.eat(BLOCK_COOKED_MEAT);
    assert!(vitals.needs_food_report(), "a whole meal went unreported");
}

#[test]
fn a_stored_value_off_a_disk_is_clamped_rather_than_believed() {
    let mut vitals = Vitals::new();
    vitals.set_nourishment(f32::NAN);
    assert_eq!(vitals.nourishment(), food::MAX_NOURISHMENT);
    vitals.set_nourishment(-5.0);
    assert_eq!(vitals.nourishment(), 0.0);
    vitals.set_nourishment(1e9);
    assert_eq!(vitals.nourishment(), food::MAX_NOURISHMENT);
    // ...and zero is zero, not "start fresh": somebody who logged
    // out starving logs back in starving.
    vitals.set_nourishment(0.0);
    assert_eq!(vitals.nourishment(), 0.0);
}

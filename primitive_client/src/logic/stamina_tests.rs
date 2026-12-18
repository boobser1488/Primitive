// --- holding things up ---

#[test]
fn holding_a_shield_up_runs_the_tank_down_even_standing_still() {
    let mut stamina = Stamina::new();
    let full = stamina.current();
    for _ in 0..600 {
        stamina.strain(0.5, 1.0 / 60.0);
        stamina.update(1.0 / 60.0, 0.0, false);
    }
    assert!(stamina.current() < full - 4.0, "ten seconds behind a shield cost {}", full - stamina.current());
    // ...and let go, it comes back.
    let held = stamina.current();
    for _ in 0..120 {
        stamina.update(1.0 / 60.0, 0.0, false);
    }
    assert!(stamina.current() > held);
}

// --- hauling ---

#[test]
fn a_staggering_load_is_carried_a_dozen_paces_at_a_time_with_a_rest_between() {
    // Ninety kilos, walking whenever the body is allowed to: the first
    // stop comes within seconds, the rest lasts seconds, and then it
    // walks again -- a haul, not a lockout and not a slow walk.
    use primitive_shared::load::{load_fraction, must_rest};
    let kg = 90.0;
    let step = 1.0 / 60.0;
    let mut stamina = Stamina::new();
    let (mut walked, mut first_stop, mut rest_began, mut rest_ended) = (0.0f32, None, None, None);
    for frame in 0..60 * 60 {
        let t = frame as f32 * step;
        let walking = !must_rest(kg, stamina.is_winded());
        if walking {
            walked += step;
            if rest_began.is_some() && rest_ended.is_none() {
                rest_ended = Some(t);
            }
        } else if first_stop.is_none() {
            first_stop = Some(t);
            rest_began = Some(t);
        }
        stamina.haul(kg, walking, step);
        stamina.update(step, load_fraction(kg), false);
    }
    let first_stop = first_stop.expect("ninety kilos were walked for a minute without a rest");
    assert!((5.0..12.0).contains(&first_stop), "the first rest came after {first_stop:.1} s of walking");
    let rest = rest_ended.expect("the rest never ended") - rest_began.unwrap();
    assert!((4.0..12.0).contains(&rest), "the rest lasted {rest:.1} s");
    assert!(walked > 20.0 && walked < 45.0, "{walked:.0} s of a minute were walked");
}

#[test]
fn a_heavy_load_that_is_only_slow_costs_no_extra_breath_to_walk() {
    let mut walking = Stamina::new();
    let mut standing = Stamina::new();
    walking.spend(10.0);
    standing.spend(10.0);
    for _ in 0..120 {
        walking.haul(60.0, true, 1.0 / 60.0);
        walking.update(1.0 / 60.0, primitive_shared::load::load_fraction(60.0), false);
        standing.update(1.0 / 60.0, primitive_shared::load::load_fraction(60.0), false);
    }
    assert_eq!(walking.current(), standing.current(), "sixty kilos were billed like a staggering load");
}

// --- climbing ---

#[test]
fn a_climb_is_dearer_than_a_jump_heavier_under_a_load_and_rests_between_pulls() {
    let light = Stamina::climb_cost(0.0);
    let laden = Stamina::climb_cost(primitive_shared::load::CARRY_CAPACITY_KG);
    assert!(light >= JUMP_COST * 2.0, "a pull up a tree costs no more than a hop: {light}");
    assert!(laden > light * 2.0, "a pack of stone made a climb no harder: {laden} against {light}");

    let mut stamina = Stamina::new();
    assert!(stamina.can_climb(0.0));
    stamina.spend_climb(0.0);
    assert!(!stamina.can_climb(0.0), "a second pull came straight after the first");
    stamina.update(CLIMB_REST * 0.5, 0.0, false);
    assert!(!stamina.can_climb(0.0), "the rest between pulls was cut short");
    for _ in 0..20 {
        stamina.update(0.1, 0.0, false);
    }
    assert!(stamina.can_climb(0.0), "the climber never got their breath for the next pull");

    // A full tank is a few pulls, not a tree.
    let mut stamina = Stamina::new();
    let mut pulls = 0;
    while stamina.current() >= Stamina::climb_cost(0.0) && pulls < 100 {
        stamina.spend_climb(0.0);
        pulls += 1;
    }
    assert!(pulls <= 5, "a full tank took {pulls} pulls up a tree");
}

// --- digging ---

#[test]
fn digging_costs_what_the_swing_took() {
    use primitive_shared::types::{break_seconds, BLOCK_PLANKS, BLOCK_SNOW};
    let mut stamina = Stamina::new();
    let before = stamina.current();
    stamina.spend_dig(break_seconds(BLOCK_PLANKS).unwrap());
    let planks = before - stamina.current();
    assert!(planks > 0.0, "digging was free");

    // Softness, not depth. A drift used to be cheap because it was
    // an eighth of a block; snow is a whole block now and is cheap
    // because it is snow.
    let mut light_work = Stamina::new();
    light_work.spend_dig(break_seconds(BLOCK_SNOW).unwrap());
    let snow = MAX_STAMINA - light_work.current();
    assert!(
        snow < planks,
        "clearing snow ({snow}) cost as much as digging out planks ({planks})"
    );
}

#[test]
fn a_swing_that_broke_nothing_is_not_billed() {
    let mut stamina = Stamina::new();
    stamina.spend_dig(0.0);
    stamina.spend_dig(-1.0);
    stamina.spend_dig(f32::NAN);
    assert_eq!(stamina.current(), MAX_STAMINA);
}

#[test]
fn an_exhausted_player_digs_slower_rather_than_not_at_all() {
    // Being unable to break the block in front of you is how a
    // player ends up stuck in a hole with no way out but waiting.
    let mut stamina = Stamina::new();
    assert_eq!(stamina.dig_rate(), 1.0);
    for _ in 0..40 {
        stamina.spend_dig(2.0);
    }
    assert!(stamina.is_exhausted(), "the tank should be empty by now");
    assert!(stamina.dig_rate() > 0.0, "digging stopped altogether");
    assert!(stamina.dig_rate() < 1.0, "exhaustion cost nothing");
}

#[test]
fn digging_and_jumping_draw_on_the_same_tank() {
    // One bar, and everything that is work comes out of it --
    // otherwise the answer to an empty bar is to stop running and
    // start digging, which is the harder work of the two.
    let mut stamina = Stamina::new();
    stamina.spend_dig(6.0);
    let after_digging = stamina.current();
    assert!(after_digging < MAX_STAMINA);
    stamina.spend_jump();
    assert!(stamina.current() < after_digging);
}

use super::*;

fn run_for(stamina: &mut Stamina, seconds: f32, load: f32, sprinting: bool) {
    let step = 1.0 / 60.0;
    for _ in 0..((seconds / step) as usize) {
        stamina.update(step, load, sprinting);
    }
}

#[test]
fn a_fresh_player_can_sprint() {
    let stamina = Stamina::new();
    assert!(stamina.can_sprint());
    assert_eq!(stamina.fraction(), 1.0);
}

#[test]
fn a_comfortable_player_gets_their_breath_back_faster_than_a_miserable_one() {
    let mut snug = Stamina::new();
    let mut cold = Stamina::new();
    snug.set_recovery(primitive_shared::comfort::FASTEST_RECOVERY);
    cold.set_recovery(primitive_shared::comfort::SLOWEST_RECOVERY);
    for stamina in [&mut snug, &mut cold] {
        stamina.current = 0.0;
        for _ in 0..20 {
            stamina.update(0.05, 1.0, false);
        }
    }
    assert!(cold.current() > 0.0, "a fully laden miserable player never recovered");
    assert!(snug.current() > cold.current() * 2.0, "comfort did not speed recovery");
    // ...and a hostile number off the socket is held to the rule's range.
    let mut cheat = Stamina::new();
    cheat.set_recovery(1000.0);
    assert_eq!(cheat.recovery_scale, primitive_shared::comfort::FASTEST_RECOVERY);
    cheat.set_recovery(f32::NAN);
    assert_eq!(cheat.recovery_scale, 1.0);
}

#[test]
fn sprinting_drains_and_resting_recovers() {
    let mut stamina = Stamina::new();
    run_for(&mut stamina, 4.0, 0.0, true);
    let spent = stamina.current();
    assert!(spent < MAX_STAMINA, "sprinting cost nothing");
    assert!(spent > 0.0, "four seconds should not empty the tank");

    run_for(&mut stamina, 4.0, 0.0, false);
    assert!(stamina.current() > spent, "resting did not recover");
}

#[test]
fn a_load_makes_sprinting_dearer_and_recovery_slower() {
    let mut light = Stamina::new();
    let mut heavy = Stamina::new();
    run_for(&mut light, 3.0, 0.0, true);
    run_for(&mut heavy, 3.0, 1.0, true);
    assert!(
        heavy.current() < light.current(),
        "weight did not affect the sprint: {} vs {}",
        heavy.current(),
        light.current()
    );

    // And the same again for getting it back.
    let mut light = Stamina::new();
    let mut heavy = Stamina::new();
    light.current = 1.0;
    heavy.current = 1.0;
    run_for(&mut light, 2.0, 0.0, false);
    run_for(&mut heavy, 2.0, 1.0, false);
    assert!(
        heavy.current() < light.current(),
        "weight did not slow recovery"
    );
}

#[test]
fn even_a_full_load_recovers_eventually() {
    // The deadlock this guards against: if carrying cost more than
    // resting returned, a fully laden player could never sprint
    // again and would have no way to find out why.
    let mut stamina = Stamina::new();
    stamina.current = 0.0;
    stamina.exhausted = true;
    // Fifteen seconds of standing still, up from ten now that
    // recovery is deliberately slower. It is still a *bounded* wait
    // with the worst possible pack on, which is the property that
    // matters: longer than this and the player has no way to tell
    // recovery from a lockout.
    run_for(&mut stamina, 15.0, 1.0, false);
    assert!(
        stamina.can_sprint(),
        "a fully laden player never got their breath back: {}",
        stamina.current()
    );
}

#[test]
fn resting_under_a_full_load_gains_ground_at_a_useful_rate() {
    // The failure mode this guards against is a net recovery that is
    // positive but tiny: technically fine, and indistinguishable
    // from being stuck.
    let net = RECOVERY * (1.0 - RECOVERY_LOAD_PENALTY) - CARRY_DRAIN;
    assert!(
        net > 0.3,
        "a full load recovers at {net:.2} a second, which is a lockout in disguise"
    );
}

#[test]
fn running_out_locks_the_sprint_until_a_real_recovery() {
    // Otherwise the player pumps Shift against an empty bar and
    // moves in stutters, which reads as broken controls.
    let mut stamina = Stamina::new();
    run_for(&mut stamina, 30.0, 0.0, true);
    assert_eq!(stamina.current(), 0.0);
    assert!(stamina.is_exhausted());
    assert!(!stamina.can_sprint());

    // A sliver back is not enough.
    run_for(&mut stamina, 0.2, 0.0, false);
    assert!(
        !stamina.can_sprint(),
        "sprinting came back at {:.0}%",
        stamina.fraction() * 100.0
    );

    run_for(&mut stamina, 5.0, 0.0, false);
    assert!(stamina.can_sprint(), "never recovered");
    assert!(!stamina.is_exhausted());
}

#[test]
fn stamina_never_leaves_its_range() {
    let mut stamina = Stamina::new();
    run_for(&mut stamina, 60.0, 1.0, true);
    assert!(stamina.current() >= 0.0);
    run_for(&mut stamina, 120.0, 0.0, false);
    assert!(stamina.current() <= MAX_STAMINA);
    assert!(stamina.fraction() <= 1.0 && stamina.fraction() >= 0.0);
}

#[test]
fn nonsense_input_does_not_break_it() {
    let mut stamina = Stamina::new();
    // A long stall must not drain the whole tank in one frame.
    stamina.update(10.0, 0.0, true);
    assert!(stamina.current() > MAX_STAMINA * 0.9);
    // Loads outside 0..1 are clamped rather than trusted.
    stamina.update(1.0 / 60.0, 50.0, true);
    stamina.update(1.0 / 60.0, -50.0, false);
    assert!(stamina.current().is_finite());
}

#[test]
fn a_jump_costs_a_lump_of_the_tank() {
    let mut stamina = Stamina::new();
    assert!(stamina.can_jump());
    stamina.spend_jump();
    assert_eq!(stamina.current(), MAX_STAMINA - JUMP_COST);
    // Standing still puts it back.
    run_for(&mut stamina, 2.0, 0.0, false);
    assert!(stamina.current() > MAX_STAMINA - JUMP_COST);
}

#[test]
fn hopping_across_the_world_runs_you_out_of_breath() {
    // The whole reason jumps are billed: with only the sprint
    // charged, the cheapest way to travel was to hop.
    let mut stamina = Stamina::new();
    let mut jumps = 0;
    while stamina.can_jump() {
        stamina.spend_jump();
        jumps += 1;
        // Hops come about twice a second, and what recovers in
        // between is nothing like what one costs.
        run_for(&mut stamina, 0.5, 0.0, false);
    }
    assert!(jumps >= 8, "only {jumps} hops before the bar gave out");
    assert!(jumps <= 40, "{jumps} hops on one tank is not a cost at all");
    assert!(!stamina.can_jump());
}

#[test]
fn an_empty_bar_refuses_the_jump_rather_than_going_negative() {
    let mut stamina = Stamina::new();
    run_for(&mut stamina, 60.0, 0.0, true);
    assert!(stamina.is_exhausted());
    assert!(!stamina.can_jump(), "an exhausted player jumped");
    stamina.spend_jump();
    assert_eq!(stamina.current(), 0.0, "the tank went past empty");
}

#[test]
fn a_jump_that_empties_the_tank_exhausts_the_player() {
    // Or the bar would sit at zero saying the sprint is available.
    let mut stamina = Stamina::new();
    stamina.current = JUMP_COST;
    stamina.spend_jump();
    assert!(stamina.is_exhausted());
    assert!(!stamina.can_sprint());
}

#[test]
fn respawning_gives_a_clean_slate() {
    let mut stamina = Stamina::new();
    run_for(&mut stamina, 30.0, 1.0, true);
    assert!(stamina.is_exhausted());
    stamina.reset();
    assert!(stamina.can_sprint());
    assert_eq!(stamina.fraction(), 1.0);
}

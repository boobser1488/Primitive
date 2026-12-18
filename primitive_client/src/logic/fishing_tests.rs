use super::*;
use primitive_shared::types::{trap_holding, BLOCK_AIR, BLOCK_STONE, BLOCK_WATER};

/// Stone, with a pool `w` across and `depth` deep whose surface is y = 20.
fn pool(w: i32, depth: i32) -> impl Fn(i32, i32, i32) -> Option<BlockId> {
    move |x, y, z| {
        Some(if (0..w).contains(&x) && (0..w).contains(&z) && y <= 20 && y > 20 - depth {
            BLOCK_WATER
        } else if y > 20 {
            BLOCK_AIR
        } else {
            BLOCK_STONE
        })
    }
}

/// A float on `at`, waiting, in water nothing is biting in.
fn a_float(at: (i32, i32, i32), slot: usize) -> Float {
    Float {
        at,
        slot,
        fish_before: 0,
        age: 0.0,
        phase: Phase::Waiting,
        strain: 0.0,
        liveliness: 0.0,
        since: 0.0,
        run: 0.0,
    }
}

#[test]
fn a_cast_at_a_puddle_is_refused_here_in_words_and_a_cast_at_a_pond_is_not() {
    assert_eq!(cast_refusal(pool(1, 1), (0, 20, 0)), Some(Notice::TooSmall));
    assert_eq!(cast_refusal(pool(9, 1), (4, 20, 4)), Some(Notice::TooShallow));
    assert_eq!(cast_refusal(pool(5, 3), (2, 20, 2)), None);
    // Stone is not a cast at all, and says nothing.
    assert_eq!(cast_refusal(pool(5, 3), (20, 10, 20)), None);
}

#[test]
fn every_fishing_notice_has_a_line_in_every_language() {
    for notice in [
        Notice::TooSmall,
        Notice::TooShallow,
        Notice::TrapEmpty,
        Notice::TrapDry,
        Notice::NoWater,
        Notice::SnareEmpty,
        Notice::PanDrying,
        Notice::PanWantsSea,
        Notice::PanFreshWater,
    ] {
        for language in crate::ui::lang::Language::ALL {
            assert!(!language.text(notice.msg()).is_empty(), "{notice:?} in {language:?}");
        }
    }
}

#[test]
fn a_set_snare_and_a_drying_pan_are_said_and_a_full_one_is_left_to_the_server() {
    use primitive_shared::types::{
        jug_of, BLOCK_BREAD, BLOCK_SALT_PAN, BLOCK_SALT_PAN_SALT, BLOCK_SNARE, BLOCK_SNARE_SPRUNG,
    };
    assert_eq!(set_notice(BLOCK_SNARE, Some(BLOCK_BREAD)), Some(Notice::SnareEmpty));
    assert_eq!(set_notice(primitive_shared::snare::caught(1), None), None, "a hare was not taken");
    assert_eq!(set_notice(BLOCK_SNARE_SPRUNG, None), None, "a robbed snare could not be set again");
    assert_eq!(set_notice(primitive_shared::saltpan::brine(3), None), Some(Notice::PanDrying));
    assert_eq!(set_notice(BLOCK_SALT_PAN_SALT, None), None, "salt was not scraped");
    assert_eq!(set_notice(BLOCK_SALT_PAN, None), Some(Notice::PanWantsSea));
    let sea = jug_of(primitive_shared::body::Water::Salt);
    let river = jug_of(primitive_shared::body::Water::Fresh);
    assert_eq!(set_notice(BLOCK_SALT_PAN, Some(river)), Some(Notice::PanFreshWater));
    assert_eq!(set_notice(BLOCK_SALT_PAN, Some(sea)), None, "the sea was not poured in");
}

#[test]
fn an_empty_trap_says_whether_it_is_in_the_water_and_a_full_one_says_nothing() {
    let world = pool(9, 2);
    let in_pond = |x, y, z| if (x, y, z) == (4, 20, 4) { Some(BLOCK_FISH_TRAP) } else { world(x, y, z) };
    assert_eq!(trap_notice(in_pond, (4, 20, 4), BLOCK_FISH_TRAP), Some(Notice::TrapEmpty));
    assert_eq!(trap_notice(in_pond, (4, 20, 4), trap_holding(1)), None);
    assert_eq!(trap_notice(pool(9, 2), (30, 21, 30), BLOCK_FISH_TRAP), Some(Notice::TrapDry));
}

#[test]
fn the_float_goes_when_the_line_would() {
    let world = pool(9, 3);
    let float = a_float((4, 20, 4), 1);
    let eye = (4.5, 22.6, 0.5);
    assert!(float.holds(eye, 1, Some(BLOCK_FISHING_ROD), &world));
    assert!(!float.holds(eye, 2, Some(BLOCK_FISHING_ROD), &world), "another slot in hand");
    assert!(!float.holds(eye, 1, Some(BLOCK_STONE), &world), "the rod swapped for a stone");
    assert!(!float.holds((40.5, 22.6, 0.5), 1, Some(BLOCK_FISHING_ROD), &world), "walked off");
    assert!(!float.holds(eye, 1, Some(BLOCK_FISHING_ROD), pool(0, 0)), "the pond drained");
}

#[test]
fn how_far_the_throw_goes_follows_how_long_it_was_held() {
    // A pond nine across, fifteen blocks out from where the player
    // stands, so a weak throw falls on the bank and a full one reaches.
    let world = |x: i32, y: i32, z: i32| {
        Some(if (0..24).contains(&x) && (3..20).contains(&z) && y <= 20 && y > 16 {
            BLOCK_WATER
        } else if y > 20 {
            BLOCK_AIR
        } else {
            BLOCK_STONE
        })
    };
    let eye = (12.5, 21.6, 1.5);
    // Level, looking down the z axis at the water.
    let look = (0.0, -0.08, 1.0);
    let reach = |held: f32| {
        let power = primitive_shared::fishing::cast_power(held);
        cast_along(eye, look, power, world).map(|at| (at.2 as f32 - eye.2).abs())
    };
    let short = reach(0.15).expect("a flick reaches the near edge");
    let full = reach(primitive_shared::fishing::CAST_CHARGE_SECONDS).expect("a full throw reaches");
    assert!(full > short + 4.0, "a held throw went {full} blocks against a flick's {short}");
    // ...and the hold is monotone: every step of the wind-up is at
    // least as far as the one before, so a player learns one rule.
    let mut last = 0.0;
    let mut held = 0.05;
    while held <= primitive_shared::fishing::CAST_CHARGE_SECONDS {
        if let Ok(distance) = reach(held) {
            assert!(distance + 0.5 >= last, "holding longer threw shorter at {held}s: {distance} after {last}");
            last = distance;
        }
        held += 0.05;
    }
    // Looking up does not throw further -- the hold does that, and the
    // aim only says which way -- so a throw at the sky with the same
    // bearing lands where the level one did.
    assert_eq!(reach(0.4).ok(), reach(0.4).ok());
    let skyward = cast_along(eye, (0.0, 1.0, 1.0), 1.0, world).expect("a throw aimed high still fishes");
    assert_eq!(skyward, cast_along(eye, look, 1.0, world).expect("a level throw"));
    // Straight up has no bearing at all, and is no cast.
    assert_eq!(cast_along(eye, (0.0, 1.0, 0.0), 1.0, world), Err(Notice::NoWater));
}

#[test]
fn a_float_with_a_fish_on_it_is_plainly_further_under_than_one_being_nudged() {
    let mut lively = a_float((4, 20, 4), 0);
    lively.liveliness = 1.0;
    // The deepest twitch a lively spot ever gives, over a few seconds.
    let mut deepest: f32 = 0.0;
    let mut t = 0.0;
    while t < 8.0 {
        lively.age = t;
        deepest = deepest.max(lively.sunk());
        t += 1.0 / 60.0;
    }
    let mut dipping = lively;
    dipping.phase = Phase::Dipping;
    dipping.since = 0.3;
    assert!(
        dipping.sunk() > deepest * 2.0,
        "a bite ({}) is not plainly deeper than a twitch ({deepest})",
        dipping.sunk()
    );
    // ...and dead water does not twitch at all, which is the other half
    // of reading a spot.
    let mut dead = a_float((4, 20, 4), 0);
    dead.age = 3.3;
    assert_eq!(dead.sunk(), 0.0, "a fished-out pond was still twitching the float");
}

#[test]
fn one_button_throws_strikes_and_reels_and_never_two_of_them_at_once() {
    let mut hold = Hold::default();
    // Held down from a frame where there was no rod: nothing, until it
    // has been let go of. (Otherwise selecting the rod with the button
    // already down would throw it.)
    assert!(hold.step(0.1, true, false, false, false, false).is_empty());
    assert!(hold.step(0.1, true, true, false, false, false).is_empty(), "a rod selected mid-press threw itself");
    assert!(hold.step(0.1, false, true, false, false, false).is_empty());
    // Pressed, held a quarter second, let go: a short throw.
    assert!(hold.step(0.1, true, true, false, false, false).is_empty());
    assert!(hold.step(0.25, true, true, false, false, false).is_empty());
    let thrown = hold.step(0.0, false, true, false, false, false);
    match thrown.as_slice() {
        [Order::Cast(power)] => assert!(*power > 0.0 && *power < 0.5, "a quarter-second throw at {power}"),
        other => panic!("letting go did not throw: {other:?}"),
    }
    // Held past the wind-up: it goes by itself, at full strength, and
    // only once.
    let mut full = Hold::default();
    full.step(0.0, true, true, false, false, false);
    let mut orders = Vec::new();
    for _ in 0..60 {
        orders.extend(full.step(0.05, true, true, false, false, false));
    }
    assert_eq!(orders, vec![Order::Cast(1.0)], "a held button threw {orders:?}");
    // With a line in the water, a tap is a strike and the sprint key
    // makes it a reel-in instead.
    let mut out = Hold::default();
    assert_eq!(out.step(0.05, true, true, true, false, false), vec![Order::Strike]);
    assert!(out.step(0.05, true, true, true, false, false).is_empty(), "a held button struck twice");
    out.step(0.05, false, true, true, false, false);
    assert_eq!(out.step(0.05, true, true, true, false, true), vec![Order::In]);
    // With a fish on, the button is the reel, and it is sent on the
    // change and not every frame.
    let mut fight = Hold::default();
    assert_eq!(fight.step(0.05, true, true, true, true, false), vec![Order::Reel(true)]);
    assert!(fight.step(0.05, true, true, true, true, false).is_empty());
    assert_eq!(fight.step(0.05, false, true, true, true, false), vec![Order::Reel(false)]);
    // A screen opened mid-wind-up is not a throw.
    let mut interrupted = Hold::default();
    interrupted.step(0.0, true, true, false, false, false);
    interrupted.step(0.4, true, true, false, false, false);
    interrupted.cancel();
    assert!(interrupted.step(0.05, false, true, false, false, false).is_empty(), "closing a screen threw the line");
    assert_eq!(interrupted.charge(), None);
}

#[test]
fn on_glass_a_tap_throws_strikes_and_takes_the_reel_up_and_off_a_tap_at_a_time() {
    let mut glass = Hold::default();
    let wound = |glass: &mut Hold| {
        let mut orders = glass.tap(true, false, false, false);
        for _ in 0..60 {
            orders.extend(glass.glass_frame(0.05, true));
        }
        orders
    };
    assert_eq!(wound(&mut glass), vec![Order::Cast(1.0)], "a tap did not throw, or threw twice");
    assert_eq!(glass.tap(true, true, false, false), vec![Order::Strike], "a second tap did not strike");
    assert_eq!(glass.tap(true, true, true, false), vec![Order::Reel(true)]);
    assert_eq!(glass.tap(true, true, true, false), vec![Order::Reel(false)], "the reel could not be let off");
    assert_eq!(glass.tap(true, true, false, true), vec![Order::In]);
    assert_eq!(wound(&mut glass), vec![Order::Cast(1.0)], "the line came in and would not go out again");
    assert!(glass.tap(false, false, false, false).is_empty(), "a tap with no rod threw");
}

#[test]
fn the_float_sits_on_the_surface_even_when_cast_from_under_it() {
    let world = pool(9, 4);
    let deep = a_float((4, 18, 4), 0);
    let (_, y, _) = deep.position(&world);
    assert!((20.8..=21.05).contains(&y), "the float is at {y}, not on the water at 21");
}

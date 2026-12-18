use super::*;
use primitive_shared::animals::Species;
use primitive_shared::types::{BLOCK_AIR, BLOCK_STONE};

const AT: TrapPos = (3, 40, -9);

fn listed(fishing: &mut Fishing, block: BlockId) {
    fishing.on_block_changed(AT.0, AT.1, AT.2);
    fishing.reconcile(64, |_| Some(block));
}

#[test]
fn setting_a_trap_lists_it_and_lifting_it_forgets_it() {
    let mut fishing = Fishing::seeded(5);
    listed(&mut fishing, BLOCK_STONE);
    assert_eq!(fishing.traps(), 0, "a stone was listed as a trap");
    listed(&mut fishing, BLOCK_FISH_TRAP);
    assert_eq!(fishing.traps(), 1);
    listed(&mut fishing, BLOCK_AIR);
    assert_eq!(fishing.traps(), 0, "a lifted trap is still fished");
}

#[test]
fn a_snare_and_a_salt_pan_are_listed_and_stepped_as_a_trap_is() {
    use primitive_shared::types::{BLOCK_SALT_PAN_SALT, BLOCK_SNARE, BLOCK_SNARE_SPRUNG};
    let mut fishing = Fishing::seeded(9);
    listed(&mut fishing, BLOCK_SNARE);
    assert_eq!(fishing.traps(), 1, "a snare was not listed");
    // A certain catch, then a day in the noose: robbed.
    let mut block = BLOCK_SNARE;
    for _ in 0..8 {
        for change in fishing.step_traps(|_| Some((block, Setting::Ground(1.0)))) {
            block = change.block_id;
        }
    }
    assert_eq!(block, BLOCK_SNARE_SPRUNG, "a hare left out for two days was still in the snare");
    // A pan of the sea under a warm dry sky is a crust in a day, and owed
    // steps count while nobody has the shore loaded.
    let mut pans = Fishing::seeded(9);
    let brine = saltpan::brine(0);
    listed(&mut pans, brine);
    for _ in 0..3 {
        assert!(pans.step_traps(|_| None).is_empty());
    }
    let sky = Setting::Sky { rained_on: false, roofed: false, air_c: 28.0 };
    let changes = pans.step_traps(|_| Some((brine, sky)));
    assert_eq!(changes.first().map(|c| c.block_id), Some(BLOCK_SALT_PAN_SALT), "the owed sun dried nothing");
}

#[test]
fn a_trap_in_good_water_fills_and_stops_at_what_it_holds() {
    let mut fishing = Fishing::seeded(5);
    listed(&mut fishing, BLOCK_FISH_TRAP);
    let mut block = BLOCK_FISH_TRAP;
    for _ in 0..100 {
        for change in fishing.step_traps(|_| Some((block, Setting::Water(1.0)))) {
            block = change.block_id;
        }
    }
    assert_eq!(trap_catch(block), TRAP_HOLDS, "a certain catch never filled the trap");
    assert!(primitive_shared::types::is_known_block(block), "a full trap is an invented id");
}

#[test]
fn a_trap_in_water_that_holds_no_fish_stays_empty() {
    let mut fishing = Fishing::seeded(5);
    listed(&mut fishing, BLOCK_FISH_TRAP);
    for _ in 0..400 {
        assert!(fishing.step_traps(|_| Some((BLOCK_FISH_TRAP, Setting::Water(0.0)))).is_empty(), "a fish in a puddle");
    }
}

#[test]
fn a_trap_nobody_has_loaded_is_owed_its_steps_and_fills_when_it_is_seen_again() {
    let mut fishing = Fishing::seeded(5);
    listed(&mut fishing, BLOCK_FISH_TRAP);
    for _ in 0..OWED_STEPS_MAX + 5 {
        assert!(fishing.step_traps(|_| None).is_empty());
    }
    let changes = fishing.step_traps(|_| Some((BLOCK_FISH_TRAP, Setting::Water(1.0))));
    assert_eq!(changes.len(), 1, "a trap out of sight for three days came back empty");
    assert_eq!(trap_catch(changes[0].block_id), TRAP_HOLDS);
    // ...and what it was owed is paid once, not again.
    let again = fishing.step_traps(|_| Some((BLOCK_FISH_TRAP, Setting::Water(0.0))));
    assert!(again.is_empty(), "the owed steps were paid twice");
}

/// A line in the water with `bait` on it, already settled.
fn a_line(bait: Option<primitive_shared::fishing::Bait>, bite_in: f32) -> Cast {
    Cast {
        float: (0, 20, 0),
        slot: 2,
        bite_in,
        mean: 30.0,
        bait: bait.map(|bait| (3, bait)),
        hooked: None,
        habitat: primitive_shared::fishing::Habitat::plain(primitive_shared::body::Water::Standing),
        taken: 0.0,
        rod_left: 1.0,
        phase: Phase::Waiting,
        reeling: false,
        liveliness: 128,
        joined_at: Instant::now(),
    }
}

/// Steps a line, with the fisher holding on and a middling trout on
/// offer.
fn step(fishing: &mut Fishing, dt: f32) -> Vec<(PlayerId, Cast, CastEvent)> {
    fishing.step_casts(dt, |_, _| true, |_, _, _, _| Some((Species::Trout, Size::Middling)))
}

/// Steps a line a twentieth of a second at a time until something in
/// `wanted` happens to it, and says what did; `None` after a minute of
/// nothing. Every event on the way is handed to `saw`.
fn until(
    fishing: &mut Fishing,
    wanted: impl Fn(&CastEvent) -> bool,
    mut saw: impl FnMut(&CastEvent),
) -> Option<CastEvent> {
    for _ in 0..(20 * 600) {
        for (_, _, event) in step(fishing, 0.05) {
            saw(&event);
            if wanted(&event) {
                return Some(event);
            }
        }
    }
    None
}

#[test]
fn a_float_trembles_when_the_wait_is_up_and_not_before() {
    let mut fishing = Fishing::seeded(5);
    fishing.cast(9, a_line(None, 10.0));
    assert!(step(&mut fishing, 9.0).is_empty(), "a bite before its time");
    let events = step(&mut fishing, 2.0);
    assert_eq!(events.len(), 1);
    assert!(matches!(events[0].2, CastEvent::Nibbled), "the wait ran out and nothing happened");
    assert!(matches!(events[0].1.phase, Phase::Nibbling { .. }));
    assert!(fishing.cast_of(9).is_some(), "the line came out of the water on a bite");
}

#[test]
fn a_line_let_go_of_lands_nothing() {
    let mut fishing = Fishing::seeded(5);
    fishing.cast(4, a_line(None, 1.0));
    let events = fishing.step_casts(5.0, |_, _| false, |_, _, _, _| Some((Species::Fish, Size::Big)));
    assert!(
        events.iter().all(|(_, _, event)| matches!(event, CastEvent::Ended)),
        "a fish came up on a rod nobody held"
    );
    assert!(fishing.cast_of(4).is_none());
}

#[test]
fn the_server_refuses_a_strike_before_the_float_goes_under() {
    let mut fishing = Fishing::seeded(5);
    fishing.cast(1, a_line(None, 10.0));
    assert_eq!(fishing.strike(1), Strike::TooEarly, "a strike into open water was allowed");
    assert!(fishing.cast_of(1).is_none(), "striking at nothing left the line in the water");
    // ...and a strike with no line at all is neither a catch nor a
    // scolding.
    assert_eq!(fishing.strike(1), Strike::NotFishing);
    // A float still landing is not a float that has been taken.
    let mut settling = a_line(None, 10.0);
    settling.phase = Phase::Settling(primitive_shared::fishing::SETTLE_SECONDS);
    fishing.cast(2, settling);
    assert_eq!(fishing.strike(2), Strike::TooEarly, "a strike at the splash of the cast hooked something");
}

#[test]
fn a_strike_on_the_tremble_loses_the_fish_and_keeps_the_bait() {
    let mut fishing = Fishing::seeded(5);
    fishing.cast(1, a_line(Some(primitive_shared::fishing::Bait::Worm), 0.5));
    let mut spent = false;
    let nibbled = until(&mut fishing, |e| matches!(e, CastEvent::Nibbled), |e| {
        spent |= matches!(e, CastEvent::Missed | CastEvent::Landed(..) | CastEvent::Lost(..));
    });
    assert_eq!(nibbled, Some(CastEvent::Nibbled), "the float never trembled");
    assert_eq!(fishing.strike(1), Strike::TooEarly, "a strike at a tremble hooked the fish");
    assert!(fishing.cast_of(1).is_none(), "a strike at a tremble left the line in the water");
    // Nothing said the bait went: the server spends it only on the
    // events that mean a fish had it.
    assert!(!spent, "the worm went on a fish that only nosed it");
}

#[test]
fn a_strike_on_the_dip_or_the_take_hooks_the_fish_and_one_after_it_does_not() {
    // On the dip.
    let mut fishing = Fishing::seeded(5);
    fishing.cast(1, a_line(Some(primitive_shared::fishing::Bait::Worm), 0.5));
    assert_eq!(until(&mut fishing, |e| matches!(e, CastEvent::Dipped), |_| {}), Some(CastEvent::Dipped));
    assert_eq!(fishing.strike(1), Strike::Hooked);
    assert!(matches!(fishing.cast_of(1).expect("on").phase, Phase::Fighting(_)));

    // On the take, the last moment there is.
    let mut late = Fishing::seeded(5);
    late.cast(1, a_line(Some(primitive_shared::fishing::Bait::Worm), 0.5));
    assert_eq!(until(&mut late, |e| matches!(e, CastEvent::Took), |_| {}), Some(CastEvent::Took));
    assert_eq!(late.strike(1), Strike::Hooked, "a strike while the float was going under missed");

    // Past it: the fish has the bait and the float is back on the water.
    let mut too_late = Fishing::seeded(5);
    too_late.cast(1, a_line(Some(primitive_shared::fishing::Bait::Worm), 0.5));
    assert_eq!(until(&mut too_late, |e| matches!(e, CastEvent::Missed), |_| {}), Some(CastEvent::Missed));
    assert!(matches!(too_late.cast_of(1).expect("still in").phase, Phase::Waiting));
    assert!(too_late.cast_of(1).unwrap().bait.is_none(), "the next fish still smells the worm that was eaten");
    assert_eq!(too_late.strike(1), Strike::TooEarly, "a strike after the take hooked a fish");
}

#[test]
fn a_tremble_sometimes_comes_to_nothing_and_costs_nothing() {
    // Many bites, struck at none: some trembles lead nowhere, and those
    // never take the bait.
    let mut fishing = Fishing::seeded(77);
    fishing.cast(1, a_line(Some(primitive_shared::fishing::Bait::Worm), 0.1));
    let (mut left, mut dipped) = (0, 0);
    let mut last = None;
    for _ in 0..(20 * 60 * 30) {
        for (_, cast, event) in step(&mut fishing, 0.05) {
            match event {
                CastEvent::LeftIt => {
                    left += 1;
                    assert!(cast.hooked.is_none(), "a fish that swam off was still on the line");
                }
                CastEvent::Dipped => dipped += 1,
                // A bait eaten is only ever eaten after a dip.
                CastEvent::Missed => assert_eq!(last, Some(CastEvent::Took), "the bait went without a dip"),
                _ => {}
            }
            last = Some(event);
        }
        if left + dipped >= 40 {
            break;
        }
    }
    assert!(left > 0, "every tremble became a dip, so a count of two is a strategy");
    assert!(dipped > left, "most trembles came to nothing: {left} against {dipped}");
}

#[test]
fn bait_is_spent_on_a_bite_and_never_on_a_cast_that_came_to_nothing() {
    // The events are what spends it (`crate::spend_bait`), so this is
    // the test that the events only say so when a fish took it.
    let mut fishing = Fishing::seeded(5);
    fishing.cast(1, a_line(Some(primitive_shared::fishing::Bait::Worm), 30.0));
    let quiet: Vec<CastEvent> = (0..60).flat_map(|_| step(&mut fishing, 0.25)).map(|(_, _, e)| e).collect();
    assert!(
        !quiet.iter().any(|e| matches!(e, CastEvent::Missed | CastEvent::Landed(..) | CastEvent::Lost(..))),
        "a worm went missing off a line nothing had touched: {quiet:?}"
    );
    // ...and a line nothing in the water wants waits for ever without
    // ever losing its bait.
    let mut nobody = Fishing::seeded(7);
    nobody.cast(1, a_line(Some(primitive_shared::fishing::Bait::Berry), 0.1));
    let events: Vec<CastEvent> = (0..40)
        .flat_map(|_| nobody.step_casts(0.5, |_, _| true, |_, _, _, _| None))
        .map(|(_, _, e)| e)
        .collect();
    assert!(events.is_empty(), "a berry in a sea of cod cost the player something: {events:?}");
}

#[test]
fn a_fish_fought_carelessly_breaks_the_line_and_one_fought_well_comes_in() {
    // Reeling without ever letting go: the strain gets away on the
    // first run.
    let mut hard = Fishing::seeded(5);
    let mut cast = a_line(Some(primitive_shared::fishing::Bait::Scrap), 0.0);
    cast.hooked = Some((Species::Pike, Size::Middling));
    cast.phase = Phase::Fighting(primitive_shared::fishing::Fight::new(Species::Pike));
    cast.reeling = true;
    hard.cast(1, cast);
    let mut ending = None;
    for _ in 0..400 {
        for (_, _, event) in hard.step_casts(0.05, |_, _| true, |_, _, _, _| None) {
            if matches!(event, CastEvent::Lost(..) | CastEvent::Landed(..)) {
                ending = Some(event);
            }
        }
    }
    assert!(
        matches!(ending, Some(CastEvent::Lost(Species::Pike, Size::Middling))),
        "a pike hauled at without pause came in: {ending:?}"
    );

    // The same pike, given line whenever it runs.
    let mut careful = Fishing::seeded(5);
    let mut cast = a_line(Some(primitive_shared::fishing::Bait::Scrap), 0.0);
    cast.hooked = Some((Species::Pike, Size::Middling));
    cast.phase = Phase::Fighting(primitive_shared::fishing::Fight::new(Species::Pike));
    careful.cast(1, cast);
    let mut ending = None;
    for _ in 0..1200 {
        let pulling = match careful.cast_of(1).map(|cast| cast.phase) {
            Some(Phase::Fighting(fight)) => fight.running() < 0.45 && fight.strain < 0.7,
            _ => false,
        };
        careful.reel(1, pulling);
        for (_, _, event) in careful.step_casts(0.05, |_, _| true, |_, _, _, _| None) {
            if matches!(event, CastEvent::Lost(..) | CastEvent::Landed(..)) {
                ending = Some(event);
            }
        }
    }
    assert!(
        matches!(ending, Some(CastEvent::Landed(Species::Pike, Size::Middling))),
        "a pike played properly still got away: {ending:?}"
    );
}

#[test]
fn a_worn_rod_hooks_a_fish_on_a_line_that_parts_sooner() {
    let mut fishing = Fishing::seeded(5);
    let mut worn = a_line(Some(primitive_shared::fishing::Bait::Worm), 0.5);
    worn.rod_left = 0.02;
    fishing.cast(1, worn);
    until(&mut fishing, |e| matches!(e, CastEvent::Dipped), |_| {});
    assert_eq!(fishing.strike(1), Strike::Hooked);
    match fishing.cast_of(1).map(|cast| cast.phase) {
        Some(Phase::Fighting(fight)) => assert!(fight.limit < 0.85, "a rod on its last fish held at {}", fight.limit),
        other => panic!("no fight: {other:?}"),
    }
}

#[test]
fn fish_rise_only_where_there_are_fish_near_the_top() {
    use primitive_shared::fishing::Moment;
    use primitive_shared::weather::Weather;
    let mut fishing = Fishing::seeded(11);
    let dusk = Moment::plain(0.75, Weather::Clear, 16.0);
    // One fish a block under a surface at 20, one down on the bottom.
    let fish = [(Species::Trout, (3.5, 19.0, 3.5)), (Species::Pike, (30.5, 12.0, 30.5))];
    let surface = |at: (f32, f32, f32)| (20.0 - at.1 <= primitive_shared::fishing::RISE_DEPTH).then_some(20.9);
    let mut rises = Vec::new();
    for _ in 0..(20 * 600) {
        rises.extend(fishing.rises(0.05, dusk, &fish, surface));
    }
    assert!(!rises.is_empty(), "ten minutes of dusk and a trout under the surface never rose");
    for rise in &rises {
        assert_eq!(rise.species, Species::Trout, "a fish on the bottom broke the surface");
        assert_eq!((rise.at.0, rise.at.2), (3.5, 3.5), "a ring where there was no fish");
        assert_eq!(rise.at.1, 20.9, "a ring under the water");
    }
    // ...and an empty lake is a flat one.
    assert!((0..2000).all(|_| fishing.rises(0.05, dusk, &[], surface).is_empty()));
}

#[test]
fn the_same_spot_fishes_out_and_comes_back() {
    use primitive_shared::fishing::{pressure_factor, SPOT_HOLDS, SPOT_RECOVERS_SECONDS};
    let mut fishing = Fishing::seeded(5);
    let hole = (40, 20, -12);
    let start = Instant::now();
    assert_eq!(fishing.pressure_at(hole, start), 0.0, "an untouched pool was already tired");
    for _ in 0..SPOT_HOLDS as u32 {
        fishing.fish_taken(hole, start);
    }
    let spent = fishing.pressure_at(hole, start);
    assert!(spent >= SPOT_HOLDS - 0.01, "six fish out of one hole left it at {spent}");
    assert!(pressure_factor(spent) < 0.25, "a hole fished out still fishes at {}", pressure_factor(spent));
    // ...and the water twenty paces along is untouched, which is the
    // whole point of a spot being a place.
    assert_eq!(fishing.pressure_at((40 + 20, 20, -12), start), 0.0, "the next bay was tired too");
    // An hour later it is itself again, and forgotten.
    let later = start + std::time::Duration::from_secs_f32(SPOT_RECOVERS_SECONDS * SPOT_HOLDS + 60.0);
    assert_eq!(fishing.pressure_at(hole, later), 0.0, "the pool never came back");
    fishing.fish_taken((900, 20, 900), later);
    assert_eq!(fishing.tired_spots(), 1, "a pool that had come back was still being remembered");
}

#[test]
fn the_traps_and_what_they_are_owed_survive_a_restart() {
    let dir = std::env::temp_dir().join(format!("primitive-traps-{}", std::process::id()));
    let mut fishing = Fishing::seeded(5);
    listed(&mut fishing, BLOCK_FISH_TRAP);
    fishing.step_traps(|_| None);
    assert!(fishing.is_dirty());
    assert_eq!(fishing.save(&dir).expect("saved"), 1);
    let mut back = Fishing::new();
    assert_eq!(back.load(&dir).expect("loaded"), 1);
    assert_eq!(back.traps.get(&AT), Some(&1), "the owed step was lost across a restart");
    let _ = std::fs::remove_dir_all(&dir);
}

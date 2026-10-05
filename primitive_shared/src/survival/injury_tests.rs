use super::*;

/// Runs `seconds` of mending at 20 Hz and answers the blood it cost.
fn live(injuries: &mut Injuries, seconds: f32, asleep: bool) -> f32 {
    let dt = 1.0 / 20.0;
    let mut blood = 0.0;
    for _ in 0..(seconds / dt) as usize {
        blood += injuries.step(dt, asleep).blood;
    }
    blood
}

#[test]
fn a_shallow_cut_closes_on_its_own_and_a_deep_one_bleeds_until_it_is_bandaged() {
    let mut scratch = Injuries::default();
    scratch.inflict(Part::LeftArm, Kind::Cut, 0.2);
    live(&mut scratch, 120.0, false);
    assert!(scratch.is_whole(), "a scratch was still open two minutes later");

    let mut bite = Injuries::default();
    bite.inflict(Part::LeftArm, Kind::Cut, 0.6);
    let blood = live(&mut bite, 600.0, false);
    assert!(bite.is_bleeding(), "a deep cut stopped bleeding on its own");
    assert!(blood > 10.0, "ten minutes of a deep cut cost only {blood}");
    assert_eq!(bite.wound(Part::LeftArm, Kind::Cut).severity, 0.6, "a deep cut closed undressed");

    assert_eq!(bite.treat(Part::LeftArm, BLOCK_BANDAGE), Ok(Kind::Cut));
    assert!(!bite.is_bleeding(), "a bandage did not stop the bleeding");
    assert_eq!(live(&mut bite, 1.0, false), 0.0);
}

#[test]
fn a_dressed_wound_mends_a_little_at_a_time_rather_than_at_once() {
    // What the mannequin is for: watching the arm fade, not seeing it
    // wiped clean by a click.
    let mut injuries = Injuries::default();
    injuries.inflict(Part::RightArm, Kind::Cut, 1.0);
    injuries.treat(Part::RightArm, BLOCK_BANDAGE).expect("a cut takes a bandage");
    let mut last = 1.0;
    for minute in 1..=4 {
        live(&mut injuries, 60.0, false);
        let now = injuries.wound(Part::RightArm, Kind::Cut).severity;
        assert!(now < last && now > 0.0, "minute {minute}: {last} went to {now}");
        last = now;
    }
    live(&mut injuries, 90.0, false);
    assert!(injuries.is_whole(), "a bandaged cut never closed");
}

#[test]
fn sleep_mends_faster_than_waiting() {
    let broken = || {
        let mut injuries = Injuries::default();
        injuries.inflict(Part::LeftLeg, Kind::Fracture, 1.0);
        injuries.treat(Part::LeftLeg, BLOCK_SPLINT).expect("a break takes a splint");
        injuries
    };
    let (mut awake, mut asleep) = (broken(), broken());
    live(&mut awake, 300.0, false);
    live(&mut asleep, 300.0, true);
    assert!(
        asleep.wound(Part::LeftLeg, Kind::Fracture).severity
            < awake.wound(Part::LeftLeg, Kind::Fracture).severity,
        "five minutes in bed mended no more than five minutes up"
    );
}

#[test]
fn a_break_does_not_knit_until_it_is_splinted() {
    let mut injuries = Injuries::default();
    injuries.fall(crate::body::FRACTURE_DAMAGE + 1.0, 0.1);
    assert!(injuries.leg_broken(), "a hard landing broke nothing");
    live(&mut injuries, 3600.0, true);
    assert!(injuries.leg_broken(), "an unset leg knitted in bed");
    let leg = Part::ALL
        .into_iter()
        .find(|&p| injuries.wound(p, Kind::Fracture).is_open())
        .expect("a broken leg somewhere");
    injuries.treat(leg, BLOCK_SPLINT).expect("a splint fits a break");
    // Ten seconds past the half hour: 36,000 steps of float
    // subtraction leave a crumb, and a crumb is still a broken leg.
    live(&mut injuries, crate::body::FRACTURE_SECONDS + 10.0, false);
    assert!(!injuries.leg_broken(), "a splinted leg never knitted");
}

#[test]
fn every_treatment_is_refused_where_it_helps_nothing_and_changes_nothing() {
    let mut injuries = Injuries::default();
    injuries.inflict(Part::LeftLeg, Kind::Cut, 0.8);
    let before = injuries;
    // A splint on a cut, a poultice on a cut, a bandage on a clean arm.
    assert_eq!(injuries.treat(Part::LeftLeg, BLOCK_SPLINT), Err(Refusal::NothingItHelps));
    assert_eq!(injuries.treat(Part::LeftLeg, BLOCK_POULTICE), Err(Refusal::NothingItHelps));
    assert_eq!(injuries.treat(Part::LeftArm, BLOCK_BANDAGE), Err(Refusal::NothingItHelps));
    assert_eq!(
        injuries.treat(Part::LeftLeg, crate::types::BLOCK_STONE),
        Err(Refusal::NotATreatment)
    );
    assert_eq!(injuries, before, "a refused treatment changed the body");
    // ...and a second bandage on a dressed cut is refused too, or a
    // player could spend a stack on one bite.
    injuries.treat(Part::LeftLeg, BLOCK_BANDAGE).expect("the first one fits");
    assert_eq!(injuries.treat(Part::LeftLeg, BLOCK_BANDAGE), Err(Refusal::NothingItHelps));
}

#[test]
fn willow_bark_takes_a_bruise_down_in_a_third_of_the_time_and_dresses_nothing_else() {
    let bruised = |bark: bool| {
        let mut injuries = Injuries::default();
        injuries.inflict(Part::LeftLeg, Kind::Bruise, 0.9);
        if bark {
            assert_eq!(injuries.treat(Part::LeftLeg, BLOCK_WILLOW_BARK), Ok(Kind::Bruise));
        }
        live(&mut injuries, 30.0, false);
        injuries.wound(Part::LeftLeg, Kind::Bruise).severity
    };
    let (left, bound) = (0.9 - bruised(false), 0.9 - bruised(true));
    assert!((bound / left - BARK_FACTOR).abs() < 0.05, "bark mended {bound} against {left}");
    let mut cut = Injuries::default();
    cut.inflict(Part::LeftArm, Kind::Cut, 0.5);
    assert_eq!(cut.treat(Part::LeftArm, BLOCK_WILLOW_BARK), Err(Refusal::NothingItHelps), "bark stopped a bleed");
}

#[test]
fn a_poultice_heals_a_burn_faster_than_a_bandage_does() {
    let burnt = |with| {
        let mut injuries = Injuries::default();
        injuries.inflict(Part::Torso, Kind::Burn, 0.9);
        injuries.treat(Part::Torso, with).expect("a burn takes both");
        live(&mut injuries, 60.0, false);
        injuries.wound(Part::Torso, Kind::Burn).severity
    };
    assert!(burnt(BLOCK_POULTICE) < burnt(BLOCK_BANDAGE));
    // ...and a bad burn left open is a body that does not mend.
    let mut open = Injuries::default();
    open.inflict(Part::Torso, Kind::Burn, 0.9);
    assert!(open.stops_mending(), "a bad open burn let the body mend");
    let mut light = Injuries::default();
    light.inflict(Part::Torso, Kind::Burn, 0.2);
    assert!(!light.stops_mending(), "a light burn stopped the body mending");
}

#[test]
fn a_bruised_limb_breaks_under_the_next_heavy_blow_and_a_clean_one_does_not() {
    // The warning first: one boar's worth on a clean leg bruises it.
    let low_roll = 0.8; // `Reach::Low` puts 0.65..1.0 on the right leg.
    let mut injuries = Injuries::default();
    let part = injuries.take_blow(Blow::Tusk, 4.0, low_roll);
    assert_eq!(part, Some(Part::RightLeg));
    assert!(!injuries.leg_broken(), "a first blow on a clean leg broke it");
    assert!(injuries.wound(Part::RightLeg, Kind::Bruise).severity >= BRUISE_BREAKS_AT);
    // ...and the same blow again is the break it warned of.
    injuries.take_blow(Blow::Tusk, 4.0, low_roll);
    assert!(injuries.leg_broken(), "a heavy blow on a bruised leg left it whole");

    // A fist never does, however bruised the arm.
    let mut scuffle = Injuries::default();
    for _ in 0..20 {
        scuffle.take_blow(Blow::Blunt, crate::combat::MELEE_DAMAGE, 0.55);
    }
    assert!(!scuffle.arm_broken() && !scuffle.leg_broken(), "fists broke a bone");
}

#[test]
fn a_head_is_bruised_where_a_leg_would_break() {
    let mut injuries = Injuries::default();
    injuries.inflict(Part::Head, Kind::Fracture, 1.0);
    assert!(!injuries.wound(Part::Head, Kind::Fracture).is_open(), "a skull broke");
    assert!(injuries.wound(Part::Head, Kind::Bruise).is_open());
}

#[test]
fn a_fresh_wound_tears_the_dressing_off() {
    let mut injuries = Injuries::default();
    injuries.inflict(Part::LeftArm, Kind::Cut, 0.5);
    injuries.treat(Part::LeftArm, BLOCK_BANDAGE).expect("fits");
    injuries.inflict(Part::LeftArm, Kind::Cut, 0.2);
    assert!(injuries.is_bleeding(), "a bitten bandage kept a new cut from bleeding");
}

#[test]
fn a_broken_leg_stops_the_sprint_and_a_broken_arm_weakens_the_swing() {
    let mut injuries = Injuries::default();
    assert!(injuries.may_sprint());
    assert_eq!(injuries.strength_factor(), 1.0);
    assert_eq!(injuries.speed_factor(), 1.0);
    injuries.inflict(Part::LeftLeg, Kind::Fracture, 1.0);
    assert!(!injuries.may_sprint());
    assert_eq!(injuries.speed_factor(), crate::body::FRACTURE_SPEED);
    assert_eq!(injuries.strength_factor(), 1.0, "a leg weakened an arm");
    injuries.inflict(Part::RightArm, Kind::Fracture, 1.0);
    assert_eq!(injuries.strength_factor(), BROKEN_ARM_STRENGTH);
}

#[test]
fn a_struck_leg_limps_less_than_a_broken_one_and_the_limp_fades_with_the_wound() {
    let mut injuries = Injuries::default();
    injuries.take_blow_on(Blow::Blunt, 3.0, Part::RightLeg);
    let limping = injuries.speed_factor();
    assert!(limping < 1.0, "a bruised thigh ran at full pace");
    assert!(limping > crate::body::FRACTURE_SPEED, "a bruise limped like a break");
    for _ in 0..600 {
        injuries.step(1.0, false);
    }
    assert_eq!(injuries.speed_factor(), 1.0, "the limp outlasted the bruise");
}

#[test]
fn a_struck_arm_is_a_slower_arm_and_a_broken_one_is_the_slowest() {
    let mut injuries = Injuries::default();
    assert_eq!(injuries.arm_hurt(), 0.0);
    injuries.take_blow_on(Blow::Edge, 2.0, Part::RightArm);
    let cut = injuries.arm_hurt();
    assert!(cut > 0.0 && cut < 1.0);
    injuries.inflict(Part::LeftArm, Kind::Fracture, 1.0);
    assert_eq!(injuries.arm_hurt(), 1.0);
    assert_eq!(injuries.leg_hurt(), 0.0, "an arm hurt a leg");
}

#[test]
fn the_same_edge_bleeds_the_trunk_harder_than_an_arm() {
    let (mut body, mut arm) = (Injuries::default(), Injuries::default());
    body.take_blow_on(Blow::Edge, 2.0, Part::Torso);
    arm.take_blow_on(Blow::Edge, 2.0, Part::LeftArm);
    assert!(body.bleeding_per_second() > arm.bleeding_per_second());
}

#[test]
fn an_aimed_blow_lands_where_it_was_aimed_and_nowhere_a_roll_would_put_it() {
    // A boar's reach never lands on a head; an aimed blow does.
    let mut injuries = Injuries::default();
    assert_eq!(injuries.take_blow_on(Blow::Tusk, 2.0, Part::Head), Some(Part::Head));
    assert!(injuries.wound(Part::Head, Kind::Bruise).is_open());
}

#[test]
fn every_reach_lands_somewhere_it_can_reach_and_every_part_can_be_landed_on() {
    let mut landed = [false; PARTS];
    for reach in [Reach::Low, Reach::Limbs, Reach::High, Reach::Any] {
        let weights = reach.weights();
        assert!((weights.iter().sum::<f32>() - 1.0).abs() < 1e-4, "{reach:?} does not sum to one");
        for n in 0..1000 {
            let part = reach.pick(n as f32 / 1000.0);
            assert!(weights[part.index()] > 0.0, "{reach:?} landed on {part:?}");
            landed[part.index()] = true;
        }
        assert!(weights[reach.pick(f32::NAN).index()] > 0.0);
        assert!(weights[reach.pick(7.0).index()] > 0.0);
    }
    assert!(landed.iter().all(|&l| l), "a part no blow can reach: {landed:?}");
    // ...and the seeded roll stays in range.
    for seed in 0..10_000u64 {
        let r = roll(seed);
        assert!((0.0..1.0).contains(&r), "roll({seed}) = {r}");
    }
}

#[test]
fn nonsense_off_a_file_or_a_socket_is_not_contagious() {
    let mut injuries = Injuries::default();
    injuries.parts[Part::Head.index()].fracture.severity = 0.7;
    injuries.parts[Part::LeftArm.index()].cut.severity = f32::NAN;
    injuries.parts[Part::RightLeg.index()].burn.severity = 40.0;
    injuries.sanitize();
    assert!(!injuries.wound(Part::Head, Kind::Fracture).is_open());
    assert!(!injuries.wound(Part::LeftArm, Kind::Cut).is_open());
    assert_eq!(injuries.wound(Part::RightLeg, Kind::Burn).severity, 1.0);
    // ...and nonsense in, nothing out.
    injuries.inflict(Part::Torso, Kind::Cut, f32::NAN);
    injuries.take_blow(Blow::Claw, f32::INFINITY, 0.5);
    injuries.scorch(f32::NAN);
    assert_eq!(injuries.step(f32::NAN, false), Mending::default());
    assert!(!injuries.wound(Part::Torso, Kind::Cut).is_open());
}

#[test]
fn a_small_change_is_not_worth_a_message_and_a_dressing_always_is() {
    let mut injuries = Injuries::default();
    injuries.inflict(Part::LeftArm, Kind::Cut, 0.5);
    let told = injuries;
    let mut drifted = told;
    drifted.parts[Part::LeftArm.index()].cut.severity = 0.49;
    assert!(!drifted.worth_reporting(&told));
    let mut dressed = told;
    dressed.treat(Part::LeftArm, BLOCK_BANDAGE).expect("fits");
    assert!(dressed.worth_reporting(&told));
    assert!(Injuries::default().worth_reporting(&told), "a wound closing was not worth saying");
}

#[test]
fn a_bleeding_cut_shows_a_few_drops_a_second_and_never_a_fountain() {
    let mut injuries = Injuries::default();
    assert_eq!(injuries.drips_per_second(), 0.0, "a whole body leaked");

    // A bruise, a break and a burn open no skin.
    injuries.inflict(Part::Torso, Kind::Bruise, 1.0);
    injuries.inflict(Part::LeftLeg, Kind::Fracture, 1.0);
    injuries.inflict(Part::RightArm, Kind::Burn, 1.0);
    assert_eq!(injuries.drips_per_second(), 0.0, "a wound that is not a cut leaked");

    injuries.inflict(Part::LeftArm, Kind::Cut, 0.05);
    let scratch = injuries.drips_per_second();
    assert!(scratch > 0.0, "an open cut showed nothing");

    // Every part of the body cut to the bone is still a leak, not a spray.
    for part in Part::ALL {
        injuries.inflict(part, Kind::Cut, 1.0);
    }
    let worst = injuries.drips_per_second();
    assert!(worst >= scratch, "a deeper cut showed less than a scratch");
    assert!(worst <= MAX_DRIPS_PER_SECOND, "the worst bleeding shows {worst} drops a second");
    const { assert!(MAX_DRIPS_PER_SECOND < BLOW_DROPS as f32 / 4.0) };

    // ...and the bandage stops it showing, as it stops it costing.
    for part in Part::ALL {
        let _ = injuries.treat(part, BLOCK_BANDAGE);
    }
    assert_eq!(injuries.drips_per_second(), 0.0, "a dressed body leaked");
}

#[test]
fn a_blow_that_cuts_sprays_and_a_blow_that_bruises_only_shows() {
    for blow in [Blow::Bite, Blow::Tusk, Blow::Claw, Blow::Edge] {
        assert_eq!(blow.drops(), BLOW_DROPS, "{blow:?}");
    }
    for blow in [Blow::Blunt, Blow::Crush] {
        assert!(blow.drops() > 0 && blow.drops() < BLOW_DROPS, "{blow:?}");
    }
}

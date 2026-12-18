
#[test]
fn lying_on_straw_does_not_tire_a_fresh_body() {
    let mut body = Vitals::new();
    body.set_fatigue(0.0);
    body.rest(0.05, body::SLEEP_RECOVERY_PER_SECOND, 1.0 - body::Rest::Straw.recovery());
    assert_eq!(body.fatigue(), 0.0);
}

#[test]
fn sleeping_past_the_last_second_of_home_rest_costs_the_same_food_as_living_it() {
    let ready = || {
        let mut body = Vitals::new();
        body.rest_at_home();
        body.digest(Effort::IDLE, primitive_shared::comfort::RESTED_SECONDS - 1.0);
        body.set_nourishment(food::MAX_NOURISHMENT);
        body
    };
    let (mut asleep, mut awake) = (ready(), ready());
    asleep.digest(Effort::IDLE, 600.0);
    awake.digest(Effort::IDLE, 1.0);
    awake.digest(Effort::IDLE, 599.0);
    assert!((asleep.nourishment() - awake.nourishment()).abs() < 1e-4);
}

#[test]
fn a_body_that_comes_back_comes_back_mended() {
    // **A leg broken in a life that ended stays in it.** A player
    // who respawned still limping was carrying an injury they could
    // do nothing about -- the leg belonged to a corpse -- and the
    // only cure in the game is a bed they now have to limp to. The
    // profile has always mended the dead on the way back in; this
    // is the same rule for the player who never disconnected.
    let mut vitals = Vitals::new();
    let mut wounds = Injuries::default();
    wounds.inflict(injury::Part::LeftLeg, injury::Kind::Fracture, 1.0);
    wounds.inflict(injury::Part::Torso, injury::Kind::Cut, 0.8);
    vitals.set_injuries(wounds);
    vitals.set_fatigue(1.0);
    vitals.hurt(f32::MAX, "fell from a great height");
    assert!(vitals.is_dead());

    vitals.respawn();
    assert!(vitals.injuries().is_whole(), "a corpse's wounds came back with it");
    assert_eq!(vitals.fatigue(), 0.0, "and so did its exhaustion");
    assert_eq!(vitals.rest_speed_factor(), 1.0, "a fresh body walks at a walk");
}

/// The leg a wound is on, whichever the roll chose.
fn broken_leg(vitals: &Vitals) -> Option<injury::Part> {
    [injury::Part::LeftLeg, injury::Part::RightLeg]
        .into_iter()
        .find(|&leg| vitals.injuries().wound(leg, injury::Kind::Fracture).is_open())
}

#[test]
fn a_broken_left_leg_limps_on_the_left_and_a_broken_right_leg_on_the_right() {
    // The limp always favoured the right, whichever leg the fall took.
    // See `protocol::PlayerState::limp_left`.
    for (leg, left) in [(injury::Part::LeftLeg, true), (injury::Part::RightLeg, false)] {
        let mut vitals = Vitals::new();
        assert!(!vitals.limp_left(), "a sound player limps on the left");
        vitals.injuries.inflict(leg, injury::Kind::Fracture, 1.0);
        assert!(vitals.limp() > 0.5, "a broken {leg:?} did not limp");
        assert_eq!(vitals.limp_left(), left, "a broken {leg:?} limped on the wrong side");
    }
    // Tiredness has no side, and keeps the right it always had.
    let mut spent = Vitals::new();
    spent.set_health(MAX_HEALTH * 0.05);
    assert!(spent.limp() > 0.0 && !spent.limp_left(), "a failing body limped on the left");
}

#[test]
fn a_broken_leg_slows_the_walk_until_it_is_splinted_and_healed() {
    // **This used to mend in bed on its own**, and the test said so:
    // "a night in a bed is what mends it". A leg that set itself made
    // the bed the whole answer and the break a wait. Now the bone does
    // not knit unset -- the splint is the decision, the bed is still
    // what makes it quick -- and the limp lasts until it has knitted,
    // because a splint holds a leg straight and does not make it a leg
    // you can run on.
    use primitive_shared::types::BLOCK_SPLINT;
    let mut vitals = Vitals::new();
    assert!(vitals.injuries().is_whole(), "a new player starts in one piece");

    // A short drop hurts and breaks nothing.
    vitals.set_health(MAX_HEALTH);
    vitals.on_transform(30.0, false, 0);
    vitals.on_transform(24.0, true, 0);
    assert!(!vitals.injuries().leg_broken(), "a six block fall broke a leg");

    // ...and a long one breaks it.
    vitals.set_health(MAX_HEALTH);
    vitals.on_transform(40.0, false, 0);
    vitals.on_transform(24.0, true, 0);
    let leg = broken_leg(&vitals).expect("a sixteen block fall left the legs alone");
    let limping = primitive_shared::body::FRACTURE_SPEED;
    assert!((vitals.rest_speed_factor() - limping).abs() < 1e-5, "a broken leg cost nothing to walk on");

    // A whole night in bed does nothing for a leg nobody set.
    let outcome = vitals.mend(8.0 * 60.0, true);
    assert_eq!(outcome, Outcome::Unchanged, "a break cost health to lie on");
    assert!(vitals.injuries().leg_broken(), "an unset leg knitted in bed");

    // Splinted, and still limping: the splint is what lets it knit.
    assert_eq!(vitals.treat(leg, BLOCK_SPLINT), Ok(injury::Kind::Fracture));
    assert!((vitals.rest_speed_factor() - limping).abs() < 1e-5, "a splint gave the leg back at once");

    // ...and it knits a little at a time, six times as fast lying down.
    let severity = |v: &Vitals| v.injuries().wound(leg, injury::Kind::Fracture).severity;
    let before = severity(&vitals);
    vitals.mend(60.0, false);
    let awake = before - severity(&vitals);
    let before = severity(&vitals);
    vitals.mend(60.0, true);
    let asleep = before - severity(&vitals);
    assert!(awake > 0.0 && severity(&vitals) > 0.0, "a splinted leg did not knit gradually");
    assert!(asleep > awake * 5.0, "sleeping mended no faster than walking about");

    // Two nights clear it, which is the promise the bed still makes.
    vitals.mend(2.0 * 8.0 * 60.0, true);
    assert!(!vitals.injuries().leg_broken(), "two nights did not knit a splinted leg");
    assert_eq!(vitals.rest_speed_factor(), 1.0);
}

#[test]
fn a_bite_leaves_a_cut_that_bleeds_until_it_is_bandaged() {
    use primitive_shared::types::BLOCK_BANDAGE;
    let mut vitals = Vitals::new();
    vitals.set_health(MAX_HEALTH - 2.0);
    // A wolf's bite, through nothing.
    let part = vitals
        .take_blow(injury::Blow::Bite, 3.0)
        .expect("a bite landed nowhere");
    assert!(vitals.injuries().is_bleeding(), "a bare wolf bite did not bleed");

    let before = vitals.health();
    for _ in 0..60 {
        let outcome = vitals.mend(1.0, false);
        assert_ne!(outcome, Outcome::Unchanged, "a bleeding second took nothing");
    }
    assert!(before - vitals.health() > 0.5, "a minute of a bite cost {}", before - vitals.health());
    assert_eq!(vitals.regenerate(1.0), Outcome::Unchanged, "a bleeding body mended");

    assert_eq!(vitals.treat(part, BLOCK_BANDAGE), Ok(injury::Kind::Cut));
    let dressed = vitals.health();
    assert_eq!(vitals.mend(1.0, false), Outcome::Unchanged, "a bandaged cut still bled");
    assert_eq!(vitals.health(), dressed);
    assert_eq!(vitals.regenerate(1.0), Outcome::Changed, "a bandaged body did not mend");
}

#[test]
fn a_bandage_on_a_leg_with_no_cut_is_refused_and_changes_nothing() {
    use primitive_shared::types::BLOCK_BANDAGE;
    let mut vitals = Vitals::new();
    let mut wounds = Injuries::default();
    wounds.inflict(injury::Part::LeftArm, injury::Kind::Cut, 0.8);
    vitals.set_injuries(wounds);
    assert_eq!(
        vitals.treat(injury::Part::LeftLeg, BLOCK_BANDAGE),
        Err(injury::Refusal::NothingItHelps)
    );
    assert_eq!(vitals.injuries(), &wounds, "a refused bandage touched the body");
}

#[test]
fn bleeding_to_death_is_a_death() {
    // **An outcome that has to go somewhere.** A starving sleeper was
    // once immortal because the tick loop dropped the `Died` its step
    // handed back; bleeding is the same shape of rule, and this is the
    // half of it that lives here -- the step says `Died`, with a cause
    // the death screen can print, exactly once.
    let mut vitals = Vitals::new();
    vitals.set_health(0.5);
    let mut wounds = Injuries::default();
    for part in [injury::Part::Torso, injury::Part::LeftArm, injury::Part::RightArm] {
        wounds.inflict(part, injury::Kind::Cut, 1.0);
    }
    vitals.set_injuries(wounds);
    // Down first and dead when the clock runs out (`downed`), with the
    // words of the bleeding either way.
    let mut died = None;
    for _ in 0..1200 {
        let outcome = match vitals.mend(0.05, false) {
            Outcome::Died { cause } => Outcome::Died { cause },
            _ => vitals.step_downed(0.05),
        };
        if let Outcome::Died { cause } = outcome {
            died = Some(cause);
            break;
        }
    }
    assert_eq!(died.as_deref(), Some("bled to death"));
    assert!(vitals.is_dead());
    assert_eq!(vitals.mend(1.0, false), Outcome::Unchanged, "a corpse died twice");
}

#[test]
fn bleeding_does_not_wake_a_sleeper_or_count_as_being_struck() {
    // See `lose`: a cut that counted as a blow would turn every bed
    // away and wake every sleeper, every tick, for as long as it bled.
    let mut vitals = Vitals::new();
    let mut wounds = Injuries::default();
    wounds.inflict(injury::Part::Torso, injury::Kind::Cut, 0.6);
    vitals.set_injuries(wounds);
    vitals.mend(1.0, true);
    assert!(vitals.health() < MAX_HEALTH, "the cut did not bleed");
    assert!(vitals.last_blow_elapsed() > 60.0, "a bleeding cut counted as a blow");
}

/// The five ways a body kills itself, and none of them is a blow.
///
/// They all were, and the bed read `last_damage` to decide whether to
/// take a sleeper: a player freezing in a blizzard was told "you cannot
/// sleep while something is hurting you" with nothing anywhere near
/// them. Mending still waits on every one of them -- health going is
/// health going -- which is the other half of the property and the
/// reason there are two clocks rather than one.
#[test]
fn the_cold_the_heat_the_hunger_the_thirst_and_a_sickness_take_health_and_none_of_them_is_a_blow() {
    /// A way the body kills itself, and what it is called in a failure.
    type Ailment = (&'static str, fn(&mut Vitals));
    let cases: [Ailment; 5] = [
        ("the cold", |v| {
            v.set_warmth(body::FREEZING - 6.0, 0.0);
            v.warm(body::Exposure::air(-40.0), 0.0, 0.0, 0.0, 1.0);
        }),
        ("the heat", |v| {
            v.set_warmth(body::SCALDING + 6.0, 0.0);
            v.warm(body::Exposure::air(80.0), 0.0, 0.0, 0.0, 1.0);
        }),
        // Both on a one-second day, so their days of grace are seconds.
        // The starvation rolls are seeded from the wall clock, so now and
        // then every roll of the minute missed and a full run went red
        // that passed on its own. A fixed seed makes it a fact.
        ("hunger", |v| {
            v.set_day_length(1.0);
            v.set_hunger_seed(7);
            v.set_nourishment(0.0);
            v.digest(Effort::IDLE, 60.0);
        }),
        ("thirst", |v| {
            v.set_day_length(1.0);
            v.set_hydration(0.0);
            v.drink_down(body::Exertion::RESTING, 60.0);
        }),
        ("a sickness", |v| {
            v.swallow_illness(30.0);
            // Past `body::DIGESTION_SECONDS` in one step, so what was
            // swallowed has arrived and is being felt.
            v.sicken(300.0);
        }),
    ];
    for (what, harm) in cases {
        let mut vitals = Vitals::new();
        // A blow long ago, so the clocks start together and a test that
        // passes by never having been touched is not possible.
        vitals.last_damage = Instant::now() - std::time::Duration::from_secs(3600);
        vitals.last_blow = vitals.last_damage;
        harm(&mut vitals);
        assert!(vitals.health() < MAX_HEALTH, "{what} took no health at all");
        assert!(vitals.last_blow_elapsed() > 60.0, "{what} was counted as a blow");
        assert!(
            vitals.last_damage.elapsed().as_secs_f32() < REGEN_DELAY_SECS,
            "{what} took health and left the body mending through it",
        );
    }
}

#[test]
fn an_empty_stomach_is_a_weaker_colder_body_for_days_before_it_takes_health() {
    // Half-hour days, the server's own, a second at a time.
    let day = 1800.0;
    let mut vitals = Vitals::new();
    vitals.set_day_length(day);
    vitals.set_hunger_seed(7);
    let fed_recovery = vitals.recovery();
    vitals.set_nourishment(0.0);
    assert!(vitals.is_starving());
    assert!(vitals.strength_factor() < 1.0, "an empty stomach swung as hard as a full one");
    assert!(vitals.recovery() < fed_recovery, "an empty stomach got its breath back as fast");
    let mut seconds = 0.0;
    while seconds < (food::STARVATION_GRACE_DAYS - 0.1) * day {
        vitals.digest(Effort::IDLE, 1.0);
        seconds += 1.0;
    }
    assert_eq!(vitals.health(), MAX_HEALTH, "hunger took health inside its days of grace");
    // ...and past them it does, before long.
    let mut past = 0.0;
    while vitals.health() >= MAX_HEALTH && past < 0.5 * day {
        vitals.digest(Effort::IDLE, 1.0);
        past += 1.0;
    }
    assert!(vitals.health() < MAX_HEALTH, "half a day past the grace and hunger took nothing");
    // A mouthful ends all of it.
    vitals.set_nourishment(5.0);
    assert!(!vitals.is_starving() && vitals.strength_factor() == 1.0);
}

#[test]
fn a_starving_body_is_colder_in_the_cold_and_no_cooler_in_the_heat() {
    let cold = body::Exposure::air(0.0);
    let (mut fed, mut hungry) = (Vitals::new(), Vitals::new());
    hungry.set_nourishment(0.0);
    for _ in 0..600 {
        fed.warm(cold, 0.0, 0.0, 0.0, 1.0);
        hungry.warm(cold, 0.0, 0.0, 0.0, 1.0);
    }
    assert!(hungry.temperature() < fed.temperature() - 1.0, "an empty stomach kept a body as warm: {} and {}", hungry.temperature(), fed.temperature());
}

#[test]
fn an_empty_skin_is_thirst_then_weakness_then_a_faint_and_a_drink_gets_the_body_up() {
    use primitive_shared::downed::Cause;
    let day = 1800.0;
    let mut vitals = Vitals::new();
    vitals.set_day_length(day);
    let watered = vitals.recovery();
    vitals.set_hydration(0.0);
    let dry = |vitals: &mut Vitals, days: f32| {
        let mut left = days * day;
        while left > 0.0 && !vitals.is_downed() {
            vitals.drink_down(body::Exertion::RESTING, 1.0);
            left -= 1.0;
        }
    };
    // Thirsty: the breath comes back slower, and nothing else.
    dry(&mut vitals, 0.4);
    assert_eq!(vitals.thirst(), body::Thirst::Thirsty);
    assert_eq!(vitals.health(), MAX_HEALTH, "thirst took health before the body even weakened");
    assert!(vitals.recovery() < watered, "a thirsty body got its breath back as fast");
    assert_eq!(vitals.strength_factor(), 1.0);
    // Weak: slower and softer, and the body reads as worn out.
    dry(&mut vitals, 0.3);
    assert_eq!(vitals.thirst(), body::Thirst::Weak);
    assert_eq!(vitals.health(), MAX_HEALTH);
    assert!(vitals.felt_fatigue() >= body::WEAK_FATIGUE, "a weak body did not feel worn out");
    assert!(vitals.rest_speed_factor() < 1.0, "a weak body walked at a walk");
    assert!(vitals.strength_factor() < 1.0, "a weak body swung as hard");
    assert_eq!(vitals.fatigue(), 0.0, "the weakness was written into the slept-off meter");
    // A faint, on the thirst's own clock.
    dry(&mut vitals, 1.0);
    assert!(vitals.is_downed(), "a day and a quarter dry and the body still stands");
    assert_eq!(vitals.downed().map(|d| d.cause), Some(Cause::Thirst));
    assert!(!vitals.is_dead());
    // A drink, and up -- and the weakness goes with the water.
    assert!(vitals.drink(body::DRINK_HYDRATION));
    vitals.step_downed(0.05);
    assert!(!vitals.is_downed(), "a drink did not raise a body downed by thirst");
    assert_eq!(vitals.thirst(), body::Thirst::Watered);
    assert!(vitals.felt_fatigue() < body::WEAK_FATIGUE);
}

#[test]
fn the_stages_of_thirst_are_counted_in_the_worlds_days() {
    // A day twice as long is a thirst twice as long.
    assert_eq!(body::Thirst::after(1000.0, 1800.0), body::Thirst::Weak);
    assert_eq!(body::Thirst::after(1000.0, 3600.0), body::Thirst::Thirsty);
    assert_eq!(body::Thirst::after(0.0, 1800.0), body::Thirst::Watered);
    assert_eq!(body::Thirst::after(f32::NAN, 1800.0), body::Thirst::Watered);
}

#[test]
fn a_broken_arm_weakens_a_blow() {
    let mut vitals = Vitals::new();
    assert_eq!(vitals.strength_factor(), 1.0);
    let mut wounds = Injuries::default();
    wounds.inflict(injury::Part::RightArm, injury::Kind::Fracture, 1.0);
    vitals.set_injuries(wounds);
    assert_eq!(vitals.strength_factor(), injury::BROKEN_ARM_STRENGTH);
    // ...and the legs do not care about an arm.
    assert_eq!(vitals.rest_speed_factor(), 1.0);
}


#[test]
fn a_day_awake_costs_a_body_something_and_a_night_in_a_bed_gives_it_back() {
    // The whole of the mechanic in one test. Tiredness fills on a
    // clock (`body::WAKING_SECONDS`), it costs healing and pace
    // once past `body::TIRED_AT`, and a night in a real bed clears
    // it while a night on straw does not quite.
    let mut vitals = Vitals::new();
    assert_eq!(vitals.fatigue(), 0.0, "a new player starts the day rested");
    assert_eq!(vitals.rest_regen_factor(), 1.0);
    assert_eq!(vitals.rest_speed_factor(), 1.0);

    // Most of a day awake, and it is still free: the costs are at
    // the top of the scale, not spread over the whole of it.
    vitals.tire(primitive_shared::body::WAKING_SECONDS * 0.5);
    assert!(vitals.fatigue() > 0.4 && vitals.fatigue() < 0.6);
    assert_eq!(vitals.rest_speed_factor(), 1.0, "half a day cost a player their pace");

    // ...and the whole of it is not.
    vitals.tire(primitive_shared::body::WAKING_SECONDS);
    assert_eq!(vitals.fatigue(), 1.0, "tiredness ran past the end of its scale");
    assert!(
        (vitals.rest_speed_factor() - primitive_shared::body::EXHAUSTED_SPEED).abs() < 1e-5
    );
    assert!(
        (vitals.rest_regen_factor() - primitive_shared::body::EXHAUSTED_REGEN).abs() < 1e-5
    );

    // A night on straw leaves a fifth of it -- which is what makes
    // the bed worth building and the straw worth having.
    let night = 8.0 * 60.0;
    let straw = primitive_shared::body::Rest::Straw;
    vitals.rest(
        night,
        primitive_shared::body::SLEEP_RECOVERY_PER_SECOND,
        1.0 - straw.recovery(),
    );
    assert!(
        (vitals.fatigue() - 0.2).abs() < 1e-5,
        "a night on straw left {} rather than a fifth",
        vitals.fatigue()
    );

    // ...and a night in a bed takes all of it.
    let bed = primitive_shared::body::Rest::Bed;
    vitals.rest(
        night,
        primitive_shared::body::SLEEP_RECOVERY_PER_SECOND,
        1.0 - bed.recovery(),
    );
    assert_eq!(vitals.fatigue(), 0.0, "a bed did not clear the night");
}

#[test]
fn a_tired_body_mends_slowly_and_a_rested_one_does_not_notice() {
    // The cost that actually bites, and the check that it compounds
    // with the diet rather than replacing it: a tired player on a
    // poor diet heals at the product of the two, which is a ninth,
    // and neither rule on its own is fatal.
    let mut fresh = Vitals::new();
    fresh.set_health(10.0);
    fresh.set_nourishment(food::MAX_NOURISHMENT);
    let mut tired = Vitals::new();
    tired.set_health(10.0);
    tired.set_nourishment(food::MAX_NOURISHMENT);
    tired.set_fatigue(1.0);

    assert!(
        fresh.rest_regen_factor() > tired.rest_regen_factor(),
        "being finished cost nothing"
    );
    // ...and the two costs multiply rather than one replacing the
    // other: a tired player on one food group heals at a ninth.
    let poor_diet = food::diet_regen_factor(1);
    assert!(
        (poor_diet * tired.rest_regen_factor() - 1.0 / 9.0).abs() < 1e-5,
        "the two rules stopped compounding"
    );

    // The healing itself, over a second each, from the same state.
    let heal = |v: &mut Vitals| {
        let before = v.health();
        v.regenerate(1.0);
        v.health() - before
    };
    let by_fresh = heal(&mut fresh);
    let by_tired = heal(&mut tired);
    assert!(
        by_fresh > by_tired,
        "a finished body healed as fast as a rested one: {by_fresh} against {by_tired}"
    );
}


#[test]
fn standing_in_a_fire_burns_and_stepping_out_stops_it() {
    // **The comment on `types::is_burning` has claimed this since
    // the day fire was added, and nothing did it.** A player could
    // stand in the middle of a burning campfire indefinitely.
    let mut vitals = Vitals::new();
    let full = vitals.health();

    assert!(matches!(vitals.burn(false, 1.0), Outcome::Unchanged), "burned by no fire");
    assert_eq!(vitals.health(), full);

    assert!(!matches!(vitals.burn(true, 1.0), Outcome::Unchanged), "a fire did nothing");
    let after = vitals.health();
    assert!(after < full, "standing in a fire cost nothing");
    // Survivable if you step out: a campfire is something a player
    // builds at their feet in the dark and walks into by accident.
    assert!(after > 0.0, "one second in a fire was fatal");

    // ...and stepping out stops it, rather than leaving something
    // burning down.
    assert!(matches!(vitals.burn(false, 1.0), Outcome::Unchanged));
    assert_eq!(vitals.health(), after);
}

#[test]
fn standing_on_a_burning_pit_burns_as_standing_in_a_campfire_does() {
    // **"сделай урон от огненной ямы".** A burning pit kiln and a burning
    // charcoal pile fill their cells, so whoever stands on one has their
    // feet in the air cell above -- and only the cells a body was in were
    // asked. One fire in a dirt floor at y = 10, and a player's two points.
    use primitive_shared::pit::log_pile_lit;
    use primitive_shared::types::{
        BlockId, BLOCK_AIR, BLOCK_CAMPFIRE_LIT, BLOCK_DIRT, BLOCK_FIREPIT_LIT, BLOCK_KILN_LIT,
        BLOCK_PIT_KILN_LIT, BLOCK_PIT_KILN_LOGS,
    };
    const EYE: [f32; 1] = [1.62];
    let world = |fire: BlockId, y: i32| {
        move |cx: i32, cy: i32, cz: i32| {
            Some(match (cx, cy, cz) {
                (0, _, 0) if cy == y => fire,
                (_, 10, _) => BLOCK_DIRT,
                _ => BLOCK_AIR,
            })
        }
    };
    for fire in [BLOCK_PIT_KILN_LIT, log_pile_lit(5)] {
        let pit = world(fire, 10);
        assert!(touches_fire((0.5, 11.0, 0.5), &EYE, pit), "standing on a burning pit {fire:#x} burned nothing");
        assert!(!touches_fire((0.5, 11.4, 0.5), &EYE, pit), "jumping over a pit {fire:#x} burned");
        assert!(!touches_fire((1.5, 11.0, 0.5), &EYE, pit), "the ground beside a pit {fire:#x} burned");
    }
    // The fires a body stands *in* still burn it there.
    for fire in [BLOCK_CAMPFIRE_LIT, BLOCK_FIREPIT_LIT] {
        let hearth = world(fire, 11);
        assert!(touches_fire((0.5, 11.25, 0.5), &EYE, hearth), "standing in a lit {fire:#x} burned nothing");
        assert!(!touches_fire((1.5, 11.0, 0.5), &EYE, hearth), "beside a lit {fire:#x} burned");
    }
    // A pit not yet lit is logs in a hole, and a kiln's roof is clay.
    assert!(!touches_fire((0.5, 11.0, 0.5), &EYE, world(BLOCK_PIT_KILN_LOGS, 10)), "an unlit pit burned");
    assert!(!touches_fire((0.5, 11.0, 0.5), &EYE, world(BLOCK_KILN_LIT, 10)), "the roof of a lit kiln burned");
}

#[test]
fn a_fire_kills_in_seconds_rather_than_in_a_frame_or_a_minute() {
    // The rate is the whole design: fast enough that nobody stands
    // in one long enough to wonder, slow enough that walking through
    // one is a mistake rather than a death.
    let seconds = MAX_HEALTH / BURNING_PER_SECOND;
    assert!(seconds > 2.0, "a fire kills in {seconds}s -- a step through one is fatal");
    assert!(seconds < 15.0, "a fire kills in {seconds}s -- nobody would notice");
}

// ---- breathing ----

#[test]
fn thin_smoke_is_only_seen_and_thick_smoke_takes_the_breath_slower_than_water() {
    let mut thin = Vitals::new();
    for _ in 0..2000 {
        assert!(matches!(thin.breathe_smoke(0.3, 0.05), Outcome::Unchanged));
    }
    assert_eq!(thin.breath_fraction(), 1.0, "thin smoke took breath");

    let mut smoke = Vitals::new();
    let mut water = Vitals::new();
    for _ in 0..40 {
        smoke.breathe_smoke(0.6, 0.05);
        water.breathe(true, 0.05);
    }
    assert!(smoke.breath_fraction() < 1.0, "smoke over the line took no breath");
    assert!(smoke.breath_fraction() > water.breath_fraction(), "smoke choked as fast as water drowns");

    // Out of breath in the thickest smoke, it hurts, and gently.
    let mut choking = Vitals::new();
    for _ in 0..((BREATH_SECONDS + 2.0) / 0.05) as usize {
        choking.breathe_smoke(1.0, 0.05);
    }
    let lost = MAX_HEALTH - choking.health();
    assert!(lost > 0.0 && lost < DROWNING_PER_SECOND * 2.0 * 0.5, "two seconds out of breath in smoke cost {lost}");
}

#[test]
fn a_head_above_water_never_runs_out_of_air() {
    let mut vitals = Vitals::new();
    for _ in 0..600 {
        assert!(matches!(vitals.breathe(false, 0.05), Outcome::Unchanged));
    }
    assert_eq!(vitals.health(), MAX_HEALTH);
    assert_eq!(vitals.breath_fraction(), 1.0);
}

#[test]
fn a_long_dive_costs_nothing_and_a_longer_one_costs_everything() {
    // The shape of it: a lake crossing is free, staying under is
    // not, and the line between them is somewhere a player can feel
    // rather than a slow tax on swimming at all.
    let mut vitals = Vitals::new();
    let mut elapsed = 0.0;
    while elapsed < BREATH_SECONDS - 0.1 {
        vitals.breathe(true, 0.05);
        elapsed += 0.05;
    }
    assert_eq!(vitals.health(), MAX_HEALTH, "hurt before the air ran out");
    assert!(vitals.breath_fraction() < 0.02, "the meter did not empty");

    for _ in 0..40 {
        vitals.breathe(true, 0.05);
    }
    assert!(vitals.health() < MAX_HEALTH, "out of air and unharmed");
}

#[test]
fn drowning_kills_and_says_so() {
    let mut vitals = Vitals::new();
    let mut cause = None;
    for _ in 0..2000 {
        if let Outcome::Died { cause: why } = vitals.breathe(true, 0.05) {
            cause = Some(why);
            break;
        }
    }
    assert_eq!(cause.as_deref(), Some("drowned"));
    assert!(vitals.is_dead());
}

#[test]
fn the_meter_has_something_to_say_when_the_air_comes_back() {
    // The bug this pairs with lived in the tick loop rather than
    // here: readings were sent only while the head was under water,
    // so the last thing a client ever heard was "nearly out of air"
    // and it drew that bar for the rest of the session. The tick
    // loop now sends on *change*, which only works if surfacing is
    // a change this can see.
    let mut vitals = Vitals::new();
    for _ in 0..100 {
        vitals.breathe(true, 0.05);
    }
    let underwater = vitals.breath_fraction();
    assert!(underwater < 1.0);
    vitals.breathe(false, 0.05);
    assert!(
        (vitals.breath_fraction() - underwater).abs() > 0.01,
        "surfacing looked like no change at all"
    );
    assert_eq!(vitals.breath_fraction(), 1.0);
}

#[test]
fn surfacing_is_a_whole_lungful() {
    // Metering the recovery would only make the second dive a worse
    // version of the first, which is a rule players work around by
    // waiting rather than by playing differently.
    let mut vitals = Vitals::new();
    for _ in 0..200 {
        vitals.breathe(true, 0.05);
    }
    assert!(vitals.breath_fraction() < 0.5);
    vitals.breathe(false, 0.05);
    assert_eq!(vitals.breath_fraction(), 1.0);
}

#[test]
fn a_slow_tick_does_not_hand_out_free_seconds_under_water() {
    // The server can hitch. A tick worth two seconds must cost two
    // seconds of air, or a laggy server is a server where nobody
    // drowns.
    let mut quick = Vitals::new();
    for _ in 0..(BREATH_SECONDS / 0.05) as usize + 40 {
        quick.breathe(true, 0.05);
    }
    let mut slow = Vitals::new();
    for _ in 0..((BREATH_SECONDS + 2.0) / 1.0) as usize {
        slow.breathe(true, 1.0);
    }
    assert!(slow.health() < MAX_HEALTH, "a hitching server drowns nobody");
    assert!(quick.health() < MAX_HEALTH);
}

#[test]
fn the_tick_the_air_runs_out_is_billed_for_the_part_that_was_dry() {
    // The tick that crosses zero is nearly all breathing and a
    // sliver of drowning, and only the sliver is charged. Charging
    // the whole tick takes a bite out of somebody who surfaced
    // almost in time -- and at a one-second tick, which a hitching
    // server produces, "almost" is a second of damage they did not
    // earn.
    //
    // Staged as one long tick that lands just past empty, so the
    // overshoot is a known number rather than whatever the loop
    // happened to leave behind.
    let mut vitals = Vitals::new();
    let overshoot = 0.1;
    vitals.breathe(true, BREATH_SECONDS + overshoot);
    let charged = MAX_HEALTH - vitals.health();
    let expected = DROWNING_PER_SECOND * overshoot;
    assert!(
        (charged - expected).abs() < 1e-3,
        "a tick with {overshoot}s of it out of air cost {charged} rather than {expected}"
    );

    // ...and the tick after it, which was out of air from end to
    // end, costs the whole of itself. The `min` has to keep doing
    // both jobs.
    let before = vitals.health();
    vitals.breathe(true, 0.5);
    let charged = before - vitals.health();
    assert!(
        (charged - DROWNING_PER_SECOND * 0.5).abs() < 1e-3,
        "a tick wholly under water was billed {charged}"
    );
}

#[test]
fn coming_back_comes_back_with_air() {
    let mut vitals = Vitals::new();
    for _ in 0..2000 {
        vitals.breathe(true, 0.05);
    }
    assert!(vitals.is_dead());
    vitals.respawn();
    assert_eq!(vitals.breath_fraction(), 1.0);
    assert_eq!(vitals.health(), MAX_HEALTH);
}

use super::*;

#[test]
fn a_short_drop_is_free() {
    assert_eq!(fall_damage(0.0, 0, 0.0), 0.0);
    assert_eq!(fall_damage(SAFE_FALL_BLOCKS, 0, 0.0), 0.0);
    assert_eq!(fall_damage(SAFE_FALL_BLOCKS - 1.0, 0, 0.0), 0.0);
}

#[test]
fn a_long_drop_hurts_more_than_in_proportion() {
    // The quadratic term is the point. Doubling the distance has to
    // do *more* than double the damage, or height is a linear cost
    // and the difference between a ledge and a cliff is arithmetic
    // rather than a decision.
    let five = fall_damage(5.0 + SAFE_FALL_BLOCKS, 0, 0.0);
    let ten = fall_damage(10.0 + SAFE_FALL_BLOCKS, 0, 0.0);
    let twenty = fall_damage(20.0 + SAFE_FALL_BLOCKS, 0, 0.0);
    assert!(five > 0.0);
    assert!(ten > five * 2.0, "twice the drop did not more than double the damage");
    assert!(twenty > ten * 2.0);
}

#[test]
fn the_numbers_that_matter_land_where_they_are_meant_to() {
    // The three the whole curve was tuned for, and the reason to
    // write them down: they are what "more fall damage" actually
    // means, and a change to either constant that quietly moves the
    // fatal cliff to forty blocks would pass every other test here.
    assert!(fall_damage(6.0, 0, 0.0) < MAX_HEALTH * 0.25, "a six-block drop should scratch");
    let half = fall_damage(12.0, 0, 0.0);
    assert!(
        (MAX_HEALTH * 0.35..MAX_HEALTH * 0.75).contains(&half),
        "twelve blocks took {half} of {MAX_HEALTH}"
    );
    assert!(
        fall_damage(18.0, 0, 0.0) >= MAX_HEALTH,
        "eighteen blocks should be the end of it"
    );
}

#[test]
fn deep_water_breaks_a_fall_and_a_puddle_over_rock_does_not() {
    let drop = 15.0;
    let on_rock = fall_damage(drop, 0, 0.0);
    assert!(on_rock > 0.0);
    assert_eq!(fall_damage(drop, 1, 0.0), on_rock, "a cell of water over rock softened the landing");
    let two = fall_damage(drop, 2, 0.0);
    let three = fall_damage(drop, 3, 0.0);
    assert!(two < on_rock && three < two, "deeper water took no more: {two} then {three}");
    assert_eq!(fall_damage(drop, DEEP_ENOUGH_TO_DIVE_INTO, 0.0), 0.0, "a deep pool from fifteen blocks hurt");
    // Even a full pack does not stop deep water working.
    assert_eq!(fall_damage(drop, 10, primitive_shared::load::CARRY_CAPACITY_KG), 0.0);
}

#[test]
fn from_high_enough_water_is_as_hard_as_the_ground() {
    let high = WATER_STOPS_SAVING + 1.0;
    assert_eq!(fall_damage(high, 20, 0.0), fall_damage(high, 0, 0.0), "a sea saved a body from {high} blocks");
    // ...and the help fades on the way there rather than stopping dead.
    let mut last = 0.0;
    for tenth in 150..=260 {
        let drop = tenth as f32 / 10.0;
        let hurt = fall_damage(drop, 10, 0.0);
        assert!(hurt >= last, "a higher dive into the same sea hurt less at {drop}");
        assert!(hurt - last < 3.0, "the water's help fell off a cliff at {drop}: {last} to {hurt}");
        last = hurt;
    }
}

#[test]
fn a_dive_into_a_deep_pool_is_unhurt_and_into_a_shallow_one_is_a_landing_on_its_floor() {
    let fall = |depth: u32| {
        let mut vitals = Vitals::new();
        vitals.on_transform(40.0, false, 0);
        // The surface at 28: twelve blocks.
        let outcome = vitals.on_transform(28.0, false, depth);
        if depth >= DEEP_ENOUGH_TO_LAND_IN {
            return (outcome, vitals.health());
        }
        // Shallow: through it to the floor a block down.
        let outcome = vitals.on_transform(27.0, true, 0);
        (outcome, vitals.health())
    };
    let (_, deep) = fall(DEEP_ENOUGH_TO_DIVE_INTO);
    assert_eq!(deep, MAX_HEALTH, "a deep pool hurt");
    let (outcome, shallow) = fall(1);
    assert!(shallow < MAX_HEALTH, "a cell of water broke a twelve-block fall: {outcome:?}");
}

#[test]
fn a_loaded_landing_hurts_more() {
    let light = fall_damage(20.0, 0, 0.0);
    let heavy = fall_damage(20.0, 0, primitive_shared::load::CARRY_CAPACITY_KG);
    assert!(heavy > light, "weight did not make the landing worse");
    assert!(
        heavy <= light * 2.0 + 1e-4,
        "weight more than doubled the fall: {light} then {heavy}"
    );
}

#[test]
fn a_reported_weight_is_clamped_rather_than_believed() {
    // The number comes off the wire from the client, so a broken or
    // hostile one must not be able to reach the damage maths.
    let mut vitals = Vitals::new();
    vitals.set_carried_weight(f32::NAN);
    assert_eq!(vitals.carried_weight(), 0.0);
    vitals.set_carried_weight(-500.0);
    assert_eq!(vitals.carried_weight(), 0.0);
    vitals.set_carried_weight(1e30);
    assert!(vitals.carried_weight() <= primitive_shared::load::MAX_BELIEVABLE_KG);
    vitals.set_carried_weight(120.0);
    assert_eq!(vitals.carried_weight(), 120.0);
}

#[test]
fn carrying_a_load_turns_a_survivable_fall_into_one_that_puts_you_on_the_ground() {
    // The point of the whole mechanic: the trip down a shaft is
    // survivable empty-handed and a decision with a full pack.
    // Thirteen blocks is thirteen and a half points empty-handed and
    // twenty-seven with a full pack: comfortably either side of the
    // twenty that kills.
    let drop = 13.0;
    let mut empty = Vitals::new();
    assert_eq!(take_a_fall(&mut empty, drop, 0.0), Outcome::Changed);
    assert!(!empty.is_dead(), "the empty-handed fall should be survivable");

    // Down with broken legs rather than dead: the fall that "kills" by a
    // few points is the fall `downed` gives ninety seconds and a splint.
    let mut laden = Vitals::new();
    laden.set_carried_weight(primitive_shared::load::CARRY_CAPACITY_KG);
    take_a_fall(&mut laden, drop, 0.0);
    assert_eq!(
        laden.downed().map(|down| down.cause),
        Some(primitive_shared::downed::Cause::Fall),
        "the same fall with a full pack should not be"
    );
}

#[test]
fn what_you_can_still_step_off_is_what_you_could_step_off_before() {
    // The other half of making falls hurt: the short drops a player
    // takes constantly -- off a bench in the terrain, down a bank,
    // out of a doorway -- have to stay free, or moving around the
    // world becomes a chore rather than height becoming dangerous.
    // The safe distance is deliberately unchanged.
    for drop in [0.0, 1.0, 2.0, SAFE_FALL_BLOCKS] {
        assert_eq!(fall_damage(drop, 0, 0.0), 0.0, "a {drop}-block drop cost health");
    }
    // ...and one step past it is a scratch rather than a cliff.
    assert!(fall_damage(SAFE_FALL_BLOCKS + 1.0, 0, 0.0) < 2.0);
}

/// Walks a player through a fall: leave the ground, rise, drop, land.
fn take_a_fall(vitals: &mut Vitals, from: f32, to: f32) -> Outcome {
    vitals.on_transform(from, false, 0);
    // A few sampled points on the way down.
    let mut y = from;
    while y > to {
        y -= 2.0;
        vitals.on_transform(y.max(to), false, 0);
    }
    vitals.on_transform(to, true, 0)
}

#[test]
fn landing_after_a_long_fall_costs_health() {
    let mut vitals = Vitals::new();
    let outcome = take_a_fall(&mut vitals, 40.0, 28.0);
    assert_eq!(outcome, Outcome::Changed);
    assert!(vitals.health() < MAX_HEALTH, "the fall did nothing");
    assert!(vitals.health() > 0.0, "a twelve block fall should not be fatal");
}

#[test]
fn a_fall_from_the_top_of_the_world_is_fatal() {
    // The other end of the curve: survivable cliffs are only worth
    // having if something is still lethal.
    let mut vitals = Vitals::new();
    let outcome = take_a_fall(&mut vitals, 60.0, 0.0);
    assert!(
        matches!(outcome, Outcome::Died { .. }),
        "a sixty block fall should kill, got {outcome:?}"
    );
}

#[test]
fn a_drop_onto_a_stalagmite_that_rock_would_forgive_cuts_a_leg_and_bleeds() {
    // Two and a half blocks: under the three a fall onto rock hurts at.
    let mut rock = Vitals::new();
    assert_eq!(take_a_fall(&mut rock, 12.5, 10.0), Outcome::Unchanged);
    let mut spiked = Vitals::new();
    spiked.set_on_spike(true);
    assert_eq!(take_a_fall(&mut spiked, 12.5, 10.0), Outcome::Changed);
    assert!(spiked.health() < MAX_HEALTH, "the spike did nothing");
    assert!(spiked.injuries().is_bleeding(), "a spike cut that does not bleed is a scratch");
}

#[test]
fn walking_through_stakes_cuts_a_leg_once_a_second_and_edging_through_does_not() {
    use std::time::{Duration, Instant};
    let start = Instant::now();
    // Twenty transforms a second across the ground at a walk, among
    // stakes the whole way: one cut on entering and one a second after.
    let mut walker = Vitals::new();
    let mut cuts = 0;
    for step in 0..=30 {
        let at = start + Duration::from_millis(step * 50);
        let x = step as f64 * 0.05 * 4.3;
        if walker.on_stakes(true, x, 0.0, at) != Outcome::Unchanged {
            cuts += 1;
        }
    }
    assert_eq!(cuts, 2, "a second and a half among stakes at a walk");
    assert!(walker.health() < MAX_HEALTH && walker.injuries().is_bleeding(), "a cut from stakes that does not bleed");
    // ...and the same ground at a shuffle.
    let mut edger = Vitals::new();
    for step in 0..=30 {
        let at = start + Duration::from_millis(step * 50);
        assert_eq!(edger.on_stakes(true, step as f64 * 0.05 * 0.6, 0.0, at), Outcome::Unchanged);
    }
    assert_eq!(edger.health(), MAX_HEALTH, "edging through the points cut anyway");
    // ...and a walk that never touches one.
    let mut clear = Vitals::new();
    for step in 0..=30 {
        let at = start + Duration::from_millis(step * 50);
        assert_eq!(clear.on_stakes(false, step as f64 * 0.05 * 4.3, 0.0, at), Outcome::Unchanged);
    }
}

#[test]
fn a_hop_onto_a_stalagmite_does_not_cut() {
    let mut vitals = Vitals::new();
    vitals.set_on_spike(true);
    assert_eq!(take_a_fall(&mut vitals, 11.4, 10.0), Outcome::Unchanged);
    assert!(!vitals.injuries().is_bleeding());
}

#[test]
fn landing_after_a_hop_costs_nothing() {
    let mut vitals = Vitals::new();
    let outcome = take_a_fall(&mut vitals, 12.0, 10.0);
    assert_eq!(outcome, Outcome::Unchanged);
    assert_eq!(vitals.health(), MAX_HEALTH);
}

#[test]
fn walking_along_the_ground_never_hurts() {
    // Regression risk: every update says `on_ground`, and if the
    // tracker treated each one as a landing it would charge damage
    // for standing still.
    let mut vitals = Vitals::new();
    for _ in 0..100 {
        assert_eq!(vitals.on_transform(10.0, true, 0), Outcome::Unchanged);
    }
    assert_eq!(vitals.health(), MAX_HEALTH);
}

#[test]
fn a_fall_into_a_deep_lake_is_free_from_a_ledge_and_not_from_the_sky() {
    // From a ledge ten blocks up: the surface takes it, and settling to
    // the bottom eight blocks down is a swim and not a second fall.
    let mut vitals = Vitals::new();
    vitals.on_transform(30.0, false, 0);
    vitals.on_transform(20.0, false, 8);
    let outcome = vitals.on_transform(12.0, true, 0);
    assert_eq!(outcome, Outcome::Unchanged);
    assert_eq!(vitals.health(), MAX_HEALTH, "a deep lake did not break a ten-block fall");
    // From forty: the same lake is as hard as the ground.
    let mut vitals = Vitals::new();
    vitals.on_transform(60.0, false, 0);
    vitals.on_transform(20.0, false, 8);
    assert!(vitals.health() < MAX_HEALTH || vitals.is_downed() || vitals.is_dead(), "water broke a forty-block fall");
}

#[test]
fn a_teleport_downwards_is_not_a_fall() {
    // `clear_fall` is what the anti-cheat's rubber-band and the
    // `/tp` command both rely on.
    let mut vitals = Vitals::new();
    vitals.on_transform(50.0, false, 0);
    vitals.clear_fall();
    let outcome = vitals.on_transform(5.0, true, 0);
    assert_eq!(outcome, Outcome::Unchanged);
    assert_eq!(vitals.health(), MAX_HEALTH);
}

#[test]
fn enough_damage_kills_and_death_is_reported_once() {
    let mut vitals = Vitals::new();
    // Two bars and a bit: past `downed::OVERKILL`, so dead at once.
    let outcome = vitals.hurt(MAX_HEALTH * 2.0 + 5.0, "crushed");
    assert!(matches!(outcome, Outcome::Died { .. }));
    assert!(vitals.is_dead());
    assert_eq!(vitals.health(), 0.0);
    // Further damage on a corpse is not a second death.
    assert_eq!(vitals.hurt(5.0, "again"), Outcome::Unchanged);
}

#[test]
fn the_dead_do_not_take_fall_damage() {
    let mut vitals = Vitals::new();
    vitals.hurt(f32::MAX, "killed");
    let outcome = take_a_fall(&mut vitals, 60.0, 0.0);
    assert_eq!(outcome, Outcome::Unchanged);
}

#[test]
fn respawning_restores_everything() {
    let mut vitals = Vitals::new();
    vitals.hurt(f32::MAX, "killed");
    vitals.respawn();
    assert!(!vitals.is_dead());
    assert_eq!(vitals.health(), MAX_HEALTH);
    // And no fall is left in progress from before the death.
    assert_eq!(vitals.on_transform(0.0, true, 0), Outcome::Unchanged);
}

#[test]
fn a_player_killed_by_bad_water_does_not_come_back_still_ill() {
    let mut vitals = Vitals::new();
    vitals.set_hydration(0.0);
    vitals.catch_the_next_illness();
    assert!(vitals.drink_water(body::Water::Standing, 1.0), "a thirsty player could not drink a pond");
    vitals.digest_now();
    assert!(vitals.sick_for() > 0.0, "a pond made nobody ill");
    vitals.set_health(0.01);
    let mut died = false;
    for _ in 0..10_000 {
        let sick = vitals.sicken(0.05);
        if matches!(sick, Outcome::Died { .. }) || matches!(vitals.step_downed(0.05), Outcome::Died { .. }) {
            died = true;
            break;
        }
    }
    assert!(died, "bad water never killed a player at a hundredth of a heart");
    vitals.respawn();
    assert_eq!(vitals.sick_for(), 0.0, "a fresh body came back carrying the illness that killed the last one");
    assert_eq!(vitals.sicken(1.0), Outcome::Unchanged, "a respawned player was still being hurt by old water");
}

/// **The chain the fish-and-fountain report ran down.** Raw fish makes a
/// player ill (`food::sickness_seconds`), the illness takes health a crumb
/// a tick through `hurt`, and none of that is a wound -- so none of it may
/// open a cut or shed a drop, whatever the client once drew for the health
/// it lost. A minute at the server's own tick, past the end of the illness,
/// with every step the tick loop runs on a body.
#[test]
fn eating_raw_fish_makes_a_player_ill_and_never_starts_bleeding() {
    let mut vitals = Vitals::new();
    vitals.set_nourishment(food::MAX_NOURISHMENT / 2.0);
    assert!(
        !matches!(vitals.eat(primitive_shared::types::BLOCK_RAW_FISH), Outcome::Unchanged),
        "a hungry player could not eat a raw fish"
    );
    assert!(vitals.illness_owed() > 0.0, "raw fish made nobody ill");
    vitals.digest_now();
    assert!(vitals.sick_for() > 0.0, "raw fish, digested, made nobody ill");
    let before = vitals.health();
    let mut drops = 0u32;
    for _ in 0..(60 * 20) {
        vitals.sicken(0.05);
        vitals.mend(0.05, false);
        drops += u32::from(vitals.drips(0.05));
    }
    assert!(vitals.health() < before, "the illness cost nothing");
    assert!(vitals.injuries().is_whole(), "a fish left a wound: {:?}", vitals.injuries());
    assert_eq!(drops, 0, "a poison tick shed {drops} drops of blood");
}

/// A cut is the one harm that leaks, and it leaks a drop at a time: every
/// part of a body cut to the bone, for half a minute of ticks, shows no more
/// than `injury::MAX_DRIPS_PER_SECOND` a second and never two seconds' worth
/// in one.
#[test]
fn a_bleeding_cut_sheds_no_more_than_a_few_drops_a_second() {
    let mut vitals = Vitals::new();
    let mut wounds = *vitals.injuries();
    for part in injury::Part::ALL {
        wounds.inflict(part, injury::Kind::Cut, 1.0);
    }
    vitals.set_injuries(wounds);
    let (seconds, dt) = (30.0f32, 0.05f32);
    let (mut drops, mut this_second, mut worst_second) = (0u32, 0u32, 0u32);
    for tick in 0..(seconds / dt) as usize {
        let shed = u32::from(vitals.drips(dt));
        drops += shed;
        this_second += shed;
        if (tick + 1) % 20 == 0 {
            worst_second = worst_second.max(this_second);
            this_second = 0;
        }
    }
    assert!(drops > 0, "a body cut to the bone never showed a drop");
    assert!(
        drops as f32 <= injury::MAX_DRIPS_PER_SECOND * seconds + 1.0,
        "{drops} drops in {seconds}s"
    );
    assert!(worst_second <= 2, "one second of bleeding showed {worst_second} drops");
}

#[test]
fn regeneration_waits_and_then_heals() {
    let mut vitals = Vitals::new();
    vitals.hurt(5.0, "ouch");
    let hurt = vitals.health();
    // Immediately after the hit, nothing happens.
    assert_eq!(vitals.regenerate(1.0), Outcome::Unchanged);
    assert_eq!(vitals.health(), hurt);

    // Pretend the delay has passed.
    vitals.last_damage = Instant::now()
        - std::time::Duration::from_secs_f32(REGEN_DELAY_SECS + 1.0);
    assert_eq!(vitals.regenerate(1.0), Outcome::Changed);
    assert!(vitals.health() > hurt, "no healing happened");
}

#[test]
fn a_roofed_room_with_a_bed_heals_faster_than_a_cold_wet_field_beside_dung() {
    use primitive_shared::types::{BLOCK_AIR, BLOCK_BED, BLOCK_DUNG, BLOCK_PLANKS, BLOCK_STONE};
    // A plank hut, three by three inside, on stone at y = 9 -- or the same
    // ground with no hut and two pats of dung beside the feet.
    let hut = |x: i32, y: i32, z: i32| {
        Some(if y < 10 {
            BLOCK_STONE
        } else if (x, y, z) == (1, 10, 1) {
            BLOCK_BED
        } else if (-2..=2).contains(&x) && (-2..=2).contains(&z) && (y == 12 || (y < 12 && (x.abs() == 2 || z.abs() == 2))) {
            BLOCK_PLANKS
        } else {
            BLOCK_AIR
        })
    };
    let field = |x: i32, y: i32, z: i32| {
        Some(if y < 10 {
            BLOCK_STONE
        } else if y == 10 && (x, z) != (0, 0) && x.abs() <= 1 && z == 1 {
            BLOCK_DUNG
        } else {
            BLOCK_AIR
        })
    };
    let home = primitive_shared::comfort::survey(hut, (0, 10, 0));
    let out = primitive_shared::comfort::survey(field, (0, 10, 0));
    let ready = |vitals: &mut Vitals| {
        for &group in &food::Group::ALL {
            vitals.ate_group(group, Instant::now());
        }
        vitals.set_health(10.0);
        vitals.last_damage = Instant::now() - std::time::Duration::from_secs_f32(REGEN_DELAY_SECS + 1.0);
    };
    let mut indoors = Vitals::new();
    ready(&mut indoors);
    let mut outdoors = Vitals::new();
    ready(&mut outdoors);
    // Chilled and soaked, but not past the line where healing stops
    // outright: this is the rate, not the gate.
    outdoors.set_warmth(body::CHILLED, 1.0);
    for _ in 0..(90 * 20) {
        indoors.settle_comfort(home, false, 0.0, false, false, 0.05);
        outdoors.settle_comfort(out, false, 0.0, false, true, 0.05);
    }
    assert!(indoors.comfort_level() > 0.4, "a furnished hut was not comfortable: {}", indoors.comfort_level());
    assert!(outdoors.comfort_level() < -0.4, "a wet field by dung was not miserable: {}", outdoors.comfort_level());
    let (a, b) = (indoors.health(), outdoors.health());
    indoors.regenerate(10.0);
    outdoors.regenerate(10.0);
    let (home_gain, field_gain) = (indoors.health() - a, outdoors.health() - b);
    assert!(
        home_gain > field_gain * 1.5,
        "ten seconds healed {home_gain} at home and {field_gain} in the field"
    );
}

#[test]
fn eating_a_day_of_food_owes_dung_that_waits_for_the_door() {
    let mut vitals = Vitals::new();
    use primitive_shared::types::BLOCK_COOKED_MEAT;
    while vitals.dung_owed < primitive_shared::comfort::DUNG_PER_BAR {
        vitals.nourishment = 0.0;
        vitals.eat(BLOCK_COOKED_MEAT);
    }
    assert!(!vitals.goes_now(1.0), "went on the floor as soon as it was due");
    assert!(vitals.goes_now(0.0));
    vitals.went();
    assert!(!vitals.goes_now(0.0), "went twice for one debt");
}

#[test]
fn healing_from_near_death_to_full_takes_about_half_a_day() {
    // The rate stated as the thing it is for. A wound is a reason
    // to go home: a full bar is minutes, not seconds -- and not a
    // whole session either, or a scratch becomes a tax. The default
    // day is nine hundred seconds.
    //
    // Measured on a **full diet**, which is what `REGEN_PER_SECOND`
    // means: the diet multiplier is a share of this rate, and a
    // player living on one thing takes three times as long (see
    // `food::diet_regen_factor`). Without the meals below this test
    // would be measuring the slow rate and calling it the rate.
    let mut vitals = Vitals::new();
    let now = Instant::now();
    for &group in &food::Group::ALL {
        vitals.ate_group(group, now);
    }
    vitals.hurt(MAX_HEALTH - 1.0, "a cliff");
    vitals.last_damage = Instant::now()
        - std::time::Duration::from_secs_f32(REGEN_DELAY_SECS + 1.0);
    let mut seconds = 0.0;
    while vitals.health() < MAX_HEALTH - 0.01 && seconds < 3600.0 {
        vitals.regenerate(0.05);
        seconds += 0.05;
    }
    assert!(seconds > 240.0, "near death to full took {seconds}s -- a wound that heals in a walk");
    assert!(seconds < 900.0, "near death to full took {seconds}s -- longer than a whole day");
    // ...and the eight points a boar takes are a matter of minutes,
    // not of the whole afternoon.
    let boar = 8.0 / REGEN_PER_SECOND;
    assert!((60.0..300.0).contains(&boar), "a boar's worth heals in {boar}s");
}

#[test]
fn a_freezing_player_does_not_heal_until_they_are_warm_again() {
    // The cold takes and the body does not give back at the same
    // time. The gate is the body temperature, not the damage
    // having happened: a player carried in from the snow who is
    // still below the line is still not healing, however long ago
    // the last point was taken.
    let mut vitals = Vitals::new();
    vitals.hurt(6.0, "a wolf");
    vitals.last_damage = Instant::now()
        - std::time::Duration::from_secs_f32(REGEN_DELAY_SECS + 1.0);
    let hurt = vitals.health();

    vitals.set_warmth(body::FREEZING - 2.0, 0.0);
    assert_eq!(vitals.regenerate(5.0), Outcome::Unchanged, "healed while freezing");
    assert_eq!(vitals.health(), hurt);
    vitals.set_warmth(body::SCALDING + 2.0, 0.0);
    assert_eq!(vitals.regenerate(5.0), Outcome::Unchanged, "healed with heatstroke");
    assert_eq!(vitals.health(), hurt);

    // Merely cold is not the line: shivering costs food, not the
    // right to mend. See `body::being_cold_makes_a_player_hungry_before_it_hurts_them`.
    vitals.set_warmth(body::CHILLED - 1.0, 0.0);
    assert_eq!(vitals.regenerate(5.0), Outcome::Changed, "a cold player could not heal");
    assert!(vitals.health() > hurt);
}

#[test]
fn regeneration_stops_at_full_and_never_revives_the_dead() {
    let mut vitals = Vitals::new();
    assert_eq!(vitals.regenerate(10.0), Outcome::Unchanged);
    assert_eq!(vitals.health(), MAX_HEALTH);

    vitals.hurt(f32::MAX, "killed");
    vitals.last_damage = Instant::now()
        - std::time::Duration::from_secs_f32(REGEN_DELAY_SECS + 1.0);
    assert_eq!(vitals.regenerate(100.0), Outcome::Unchanged);
    assert!(vitals.is_dead(), "regeneration resurrected a dead player");
}

#[test]
fn only_meaningful_changes_are_worth_a_message() {
    let mut vitals = Vitals::new();
    assert!(!vitals.needs_report(), "a fresh player is already in sync");

    vitals.hurt(3.0, "ouch");
    assert!(vitals.needs_report());
    vitals.mark_reported();
    assert!(!vitals.needs_report());

    // A sliver of regeneration is not worth a packet.
    vitals.last_damage = Instant::now()
        - std::time::Duration::from_secs_f32(REGEN_DELAY_SECS + 1.0);
    vitals.regenerate(0.01);
    assert!(!vitals.needs_report(), "reporting noise-level changes");
}

#[test]
fn a_death_of_a_snakes_venom_is_told_as_one_and_not_as_bad_water() {
    // Every illness died of "drank bad water", the cobra's too: a player
    // bitten on the savanna, nowhere near a pond, was told they had drunk
    // something (`Vitals::venom_words`).
    let die = |venom: Option<&'static str>| {
        let mut vitals = Vitals::new();
        vitals.set_health(1.0);
        match venom {
            Some(words) => vitals.envenom_by(240.0, words),
            None => vitals.envenom(240.0),
        }
        for _ in 0..4000 {
            let outcome = match vitals.sicken(0.05) {
                Outcome::Died { cause } => Outcome::Died { cause },
                _ => vitals.step_downed(0.05),
            };
            if let Outcome::Died { cause } = outcome {
                return Some(cause);
            }
        }
        None
    };
    assert_eq!(die(Some("died of a snake's venom")).as_deref(), Some("died of a snake's venom"));
    assert_eq!(die(None).as_deref(), Some("drank bad water"), "a bee's sting or a poisoned point took a snake's name");
}

use super::*;

#[test]
fn a_chair_rests_you_faster_than_a_stool_and_no_seat_rests_you_like_a_bed() {
    // The chair's reason to exist over the stool it is built from. If
    // the two rested alike, the cheaper one would be the only answer;
    // if a chair rested like a bed, nobody would build the bed.
    use crate::types::{faced, Facing, BLOCK_CHAIR, BLOCK_STONE, BLOCK_STOOL};
    let chair = sitting_recovery(faced(BLOCK_CHAIR, Facing::West));
    let stool = sitting_recovery(BLOCK_STOOL);
    assert!(chair > stool, "a chair rests {chair} a second and a stool {stool}");
    assert!(chair < SLEEP_RECOVERY_PER_SECOND / 2.0, "a chair rests like a bed");
    assert_eq!(stool, SITTING_RECOVERY_PER_SECOND);
    assert_eq!(sitting_recovery(BLOCK_STONE), 0.0, "a rock is a seat");
}

/// Runs `seconds` of game time at 20 Hz through the temperature
/// step, and answers where the body ended up.
fn soak(mut body: f32, ambient: f32, insulation: f32, wetness: f32, seconds: f32) -> f32 {
    let dt = 1.0 / 20.0;
    let rate = adjust_rate(insulation, wetness, ambient);
    let target = felt_ambient(ambient, insulation, wetness);
    let mut elapsed = 0.0;
    while elapsed < seconds {
        body = step_temperature(body, target, rate, dt);
        elapsed += dt;
    }
    body
}

#[test]
fn a_comfortable_world_leaves_a_body_alone() {
    let after = soak(NEUTRAL_C, NEUTRAL_C, 0.0, 0.0, 600.0);
    assert!((after - NEUTRAL_C).abs() < 0.01);
    assert_eq!(Comfort::of(after), Comfort::Comfortable);
    assert_eq!(exposure_damage_per_second(after), 0.0);
}

#[test]
fn the_cold_arrives_gradually_rather_than_all_at_once() {
    // The whole claim of the mechanic: walking into a snowfield is
    // free and standing in one is not. Ten seconds must leave a
    // player comfortable; three minutes must not.
    //
    // **Two minutes, until [`METABOLIC_LIFT_C`] arrived.** Freezing
    // air used to pull a bare body all the way down to zero, and it
    // now pulls it to twelve -- the gap is smaller, so closing
    // enough of it to feel takes longer. The claim is unchanged and
    // its clock moved: the number here is the new measurement, not
    // a loosened threshold. Anything that makes the cold arrive
    // *slower* than this is a regression and this is what catches
    // it.
    let ambient = 0.0;
    let brief = soak(NEUTRAL_C, ambient, 0.0, 0.0, 10.0);
    assert_eq!(
        Comfort::of(brief),
        Comfort::Comfortable,
        "crossing a cold patch cost something"
    );
    let long = soak(NEUTRAL_C, ambient, 0.0, 0.0, 180.0);
    assert!(
        matches!(Comfort::of(long), Comfort::Cold | Comfort::Freezing),
        "three minutes in freezing air did nothing: {long}"
    );
}

/// The world a player wakes up in is survivable with nothing on.
///
/// **It was not, and that is what "the temperature is broken"
/// meant.** Every number below is the real generator's, seed 1337,
/// sampled at sea level: the spawn column is 16 degrees at *noon*,
/// the median column is 15.3, and nine columns in ten are below the
/// comfortable band at the warmest hour of the day. With no
/// metabolic term a bare body drifted to exactly those numbers, so
/// a player was cold in a meadow, at midday, in fair weather,
/// before they had any way to make clothing.
///
/// The five cases are the design, and the constant was chosen
/// against them rather than picked: the meadow is comfortable, its
/// night is not, a lake is not, the cold tenth of the map is not,
/// and a desert is still hot. Change [`METABOLIC_LIFT_C`] and this
/// says which half of the world you broke.
#[test]
fn the_world_a_player_wakes_up_in_is_survivable_with_no_clothes() {
    // Measured, not invented. `worldgen::climate_column` over 1764
    // columns, mapped through `climate::COLDEST_C..HOTTEST_C`.
    const SPAWN_NOON: f32 = 16.0;
    const SPAWN_NIGHT: f32 = 4.1;
    const COLD_TENTH: f32 = 3.7;
    const DESERT_NOON: f32 = 41.8;
    // `climate::WATER_C`, which is a ceiling rather than an offset.
    const IN_WATER: f32 = 12.0;

    let bare = |ambient, wetness| felt_ambient(ambient, 0.0, wetness);

    let meadow = bare(SPAWN_NOON, 0.0);
    assert_eq!(
        Comfort::of(meadow),
        Comfort::Comfortable,
        "a player waking in the starting meadow at noon is {meadow}, which is not comfortable",
    );
    assert!(
        (COMFORT_LOW..=COMFORT_HIGH).contains(&meadow),
        "the meadow is {meadow}, outside the band the gauge stays hidden for",
    );

    // ...and the three things that are supposed to be a problem
    // still are.
    for (what, target) in [
        ("the night the meadow turns into", bare(SPAWN_NIGHT, 0.0)),
        ("the cold tenth of the map", bare(COLD_TENTH, 0.0)),
        // Soaked: water takes half the body's own heat with it,
        // which is what makes a lake colder than the air over it.
        ("swimming", bare(IN_WATER, 1.0)),
    ] {
        assert!(
            target < COMFORT_LOW,
            "{what} settles at {target}, inside the comfortable band",
        );
    }

    // A desert is untouched: the lift is one-sided, so nothing here
    // has made hot places cooler.
    let desert = bare(DESERT_NOON, 0.0);
    assert!(
        desert > OVERHEATED,
        "the desert settles at {desert}, which is no longer hot",
    );
}

#[test]
fn a_coat_buys_time_and_does_not_buy_immunity() {
    // Both halves matter. A coat that did nothing would make the
    // whole equipment system decoration; a coat that made a player
    // immune would abolish fire and shelter as answers.
    let bare = soak(NEUTRAL_C, -5.0, 0.0, 0.0, 180.0);
    let clothed = soak(NEUTRAL_C, -5.0, 9.0, 0.0, 180.0);
    assert!(clothed > bare + 2.0, "the coat bought nothing");
    let forever = soak(NEUTRAL_C, -5.0, 9.0, 0.0, 3600.0);
    assert!(
        forever < COMFORT_LOW,
        "an hour in freezing air in a coat was survivable: {forever}"
    );
}

#[test]
fn a_soaked_coat_is_no_coat() {
    let dry = soak(NEUTRAL_C, 2.0, 9.0, 0.0, 240.0);
    let wet = soak(NEUTRAL_C, 2.0, 9.0, 1.0, 240.0);
    assert!(wet < dry - 2.0, "being drenched cost nothing: {wet} vs {dry}");
    // ...and a set that sheds rain keeps most of what it had.
    let shed = soak(NEUTRAL_C, 2.0, 9.0, 0.1, 240.0);
    assert!(shed > wet + 1.0);
}

#[test]
fn clothing_does_not_cool_anybody_down() {
    // The one asymmetry, stated so it cannot be tidied away: a coat
    // in a desert is not air conditioning. If insulation were
    // two-sided, the answer to a hot biome would be "wear more",
    // which is the opposite of what anyone would do.
    let hot = 44.0;
    assert!(felt_ambient(hot, 20.0, 0.0) > hot, "a coat shed heat");
    let bare = soak(NEUTRAL_C, hot, 0.0, 0.0, 900.0);
    let dressed = soak(NEUTRAL_C, hot, 20.0, 0.0, 900.0);
    assert!(dressed > bare, "a coat cooled somebody down: {dressed} vs {bare}");
}

#[test]
fn a_coat_never_heats_past_neutral() {
    // Otherwise a player in full leather standing in a chilly wood
    // would run a fever, which is the sort of thing an offset
    // without a ceiling does.
    for ambient in [-30.0f32, -10.0, 0.0, 10.0, 25.0, 29.9] {
        let target = felt_ambient(ambient, 40.0, 0.0);
        assert!(target <= NEUTRAL_C + 1e-4, "{ambient} -> {target}");
    }
}

#[test]
fn damage_ramps_in_rather_than_switching_on() {
    assert_eq!(exposure_damage_per_second(FREEZING + 0.1), 0.0);
    let first = exposure_damage_per_second(FREEZING - 0.5);
    let worse = exposure_damage_per_second(FREEZING - 8.0);
    assert!(first > 0.0);
    assert!(worse > first * 2.0, "the ramp is flat: {first} then {worse}");
    // ...and the same shape at the other end, so neither is special.
    assert_eq!(exposure_damage_per_second(SCALDING - 0.1), 0.0);
    assert!(exposure_damage_per_second(SCALDING + 8.0) > 0.0);
}

#[test]
fn a_long_hitch_cannot_teleport_a_body_across_the_scale() {
    // `dt` comes from a real clock. A frame that took five seconds
    // -- a breakpoint, a laptop waking up -- must not be five
    // seconds of freezing applied at once.
    let one_big = step_temperature(NEUTRAL_C, -40.0, adjust_rate(0.0, 0.0, -40.0), 5.0);
    let many_small = soak(NEUTRAL_C, -40.0, 0.0, 0.0, 0.5);
    assert!((one_big - many_small).abs() < 0.5, "{one_big} vs {many_small}");
}

#[test]
fn a_nonsense_temperature_is_not_contagious() {
    // These numbers pass through a network message and a save file.
    assert_eq!(felt_ambient(f32::NAN, 5.0, 0.0), NEUTRAL_C);
    assert_eq!(adjust_rate(5.0, 0.0, f32::NAN), BASE_ADJUST_PER_SECOND);
    assert_eq!(exposure_damage_per_second(f32::NAN), 0.0);
    assert_eq!(thirst_multiplier(f32::NAN), 1.0);
    assert_eq!(Comfort::of(f32::NAN), Comfort::Comfortable);
    let stepped = step_temperature(20.0, f32::NAN, 0.05, 0.05);
    assert!(
        stepped.is_finite(),
        "a nonsense target produced a nonsense body temperature"
    );
}

#[test]
fn work_costs_water_and_resting_costs_less() {
    assert!(
        Exertion::RESTING.thirst_per_second() < Exertion {
            moving: true,
            ..Exertion::RESTING
        }
        .thirst_per_second()
    );
    let sprint = Exertion {
        moving: true,
        sprinting: true,
        working: false,
    };
    assert!(sprint.thirst_per_second() > WALK_THIRST_PER_SECOND);
    // ...and the heat multiplies it rather than replacing it.
    assert_eq!(thirst_multiplier(NEUTRAL_C), 1.0);
    assert!(thirst_multiplier(SCALDING) > 1.4);
}

#[test]
fn a_full_skin_lasts_longer_than_a_day() {
    // The relationship thirst has to have with the clock: a player
    // who drinks in the morning should not be looking for water
    // again before evening, or the meter is a chore rather than a
    // provision to make.
    let seconds = MAX_HYDRATION / IDLE_THIRST_PER_SECOND;
    assert!(
        seconds > 900.0,
        "a full skin runs out in {seconds}s, inside one default day"
    );
}

#[test]
fn being_cold_makes_a_player_hungry_before_it_hurts_them() {
    // The order of the warnings. At the chilled threshold hunger is
    // already running faster and nothing has taken any health yet.
    assert_eq!(exposure_damage_per_second(CHILLED), 0.0);
    assert!(shiver_hunger_multiplier(CHILLED) > 1.0);
    assert_eq!(shiver_hunger_multiplier(NEUTRAL_C), 1.0);
    assert!(shiver_hunger_multiplier(FREEZING) > shiver_hunger_multiplier(CHILLED));
}

/// `soak`, under a sky: the same 20 Hz run through the whole model --
/// the sun through what is worn, the shade, the water.
fn bask(mut body: f32, exposure: Exposure, insulation: f32, shade: f32, wetness: f32, seconds: f32) -> f32 {
    let dt = 1.0 / 20.0;
    let rate = adjust_rate_under_sky(exposure, insulation, shade, wetness);
    let target = felt_under_sky(exposure, insulation, shade, wetness);
    let mut elapsed = 0.0;
    while elapsed < seconds {
        body = step_temperature(body, target, rate, dt);
        elapsed += dt;
    }
    body
}

/// The open desert at a clear noon: the server's hot desert (warmth
/// 0.9, no season) and its full sun. Written out because this crate
/// cannot see `climate`; `climate`'s own tests run the real sample.
const DESERT_NOON: Exposure = Exposure {
    air_c: 38.4,
    sun_c: 14.0,
    in_water: false,
};

#[test]
fn the_sun_arrives_faster_than_the_cold_and_crossing_it_is_still_free() {
    // The cold side's promise, kept on the hot side at the pace a day
    // allows (`HOT_ADJUST_FACTOR`): a dash across the open is free,
    // standing in it is not, and the shade is felt as soon as it is
    // reached.
    let dash = bask(NEUTRAL_C, DESERT_NOON, 0.0, 0.0, 0.0, 30.0);
    assert_eq!(
        Comfort::of(dash),
        Comfort::Comfortable,
        "thirty seconds across the open desert left the skin at {dash}"
    );
    let stood = bask(NEUTRAL_C, DESERT_NOON, 0.0, 0.0, 0.0, 240.0);
    assert_eq!(
        Comfort::of(stood),
        Comfort::Scorching,
        "four minutes bare in the desert sun left the skin at only {stood}"
    );
    // Told "heatstroke" and walked into shade: out of the damage in
    // twenty seconds.
    let shaded = bask(SCALDING + 1.0, Exposure::air(DESERT_NOON.air_c), 0.0, 0.0, 0.0, 20.0);
    assert!(
        exposure_damage_per_second(shaded) == 0.0,
        "twenty seconds in the shade left the skin at {shaded}, still burning"
    );
}

#[test]
fn a_dip_in_the_river_buys_time_on_the_open_plain() {
    // The decision water exists for in hot country. A player a degree
    // off heatstroke who walks on is burning in seconds; the same
    // player after half a minute in a river has most of a minute of
    // open sun in hand -- and that is with the soaking assumed gone
    // the moment they climb out, which in the desert is nearly true
    // (`climate::HEAT_DRYING`). Without `WATER_ADJUST_FACTOR` the
    // same dip bought about thirty-five seconds.
    let river = Exposure {
        // `climate::WATER_C`: a lake in a desert is not a hot lake.
        air_c: 12.0,
        sun_c: 0.0,
        in_water: true,
    };
    let seconds_until_scalded = |mut body: f32| {
        let mut seconds = 0.0;
        while body <= SCALDING && seconds < 900.0 {
            body = bask(body, DESERT_NOON, 0.0, 0.0, 0.0, 1.0);
            seconds += 1.0;
        }
        seconds
    };
    let hot = SCALDING - 1.0;
    let walked_on = seconds_until_scalded(hot);
    let dipped = bask(hot, river, 0.0, 0.0, 1.0, 30.0);
    let after_the_dip = seconds_until_scalded(dipped);
    assert!(walked_on < 15.0, "a body a degree off heatstroke took {walked_on}s to get there");
    assert!(
        after_the_dip > 60.0,
        "thirty seconds in a river ({hot} -> {dipped}) bought only {after_the_dip}s of sun"
    );
}

#[test]
fn a_soaked_body_is_cooler_in_the_heat_and_never_cold_for_it() {
    let dry = felt_ambient(44.0, 0.0, 0.0);
    let soaked = felt_ambient(44.0, 0.0, 1.0);
    assert!(
        (dry - soaked - WET_COOLING_C).abs() < 1e-4,
        "a soaking took {} off a 44-degree day",
        dry - soaked
    );
    // Never below neutral however the day goes, and no step anywhere
    // on the way up -- in particular none at `COMFORT_HIGH`, where the
    // hot branch begins. See `WET_COOLING_C` on the ramp.
    let mut air = 20.0f32;
    let mut last = felt_ambient(air, 0.0, 1.0);
    while air < 60.0 {
        air += 0.05;
        let now = felt_ambient(air, 0.0, 1.0);
        // Below neutral a soaking is the cold side's business, and it
        // is meant to chill there (`WET_METABOLIC_LOSS`).
        assert!(
            air < NEUTRAL_C || now >= NEUTRAL_C - 1e-3,
            "soaked in {air} degrees heads for {now}, which is cold"
        );
        assert!((now - last).abs() < 0.2, "a soaked body's target stepped by {} at {air}", now - last);
        last = now;
    }
    // ...and the cold side is exactly what it was: water in the cold
    // is still the danger, not the relief.
    assert_eq!(felt_ambient(12.0, 0.0, 1.0), 12.0 + METABOLIC_LIFT_C * (1.0 - WET_METABOLIC_LOSS));
    // Nonsense in, nothing out.
    assert_eq!(felt_ambient(40.0, 0.0, f32::NAN), felt_ambient(40.0, 0.0, 0.0));
    assert_eq!(sun_on_skin(f32::NAN, 0.0), 0.0);
    assert_eq!(sun_on_skin(10.0, f32::NAN), 10.0);
    assert_eq!(
        felt_under_sky(Exposure::air(f32::NAN), 0.0, 0.0, 0.0),
        NEUTRAL_C
    );
}

#[test]
fn cloth_keeps_the_sun_off_and_a_coat_does_not() {
    // `GARMENT_SLOTS`, not `SLOTS`: the fifth slot is the back,
    // which holds a rucksack and never a garment. See
    // `equipment::GARMENT_SLOTS`.
    use crate::equipment::{garment, Worn, GARMENT_SLOTS, SLOTS};
    use crate::types::*;
    let set = |blocks: [BlockId; GARMENT_SLOTS]| {
        let mut pieces = [None; SLOTS];
        for (piece, block) in pieces.iter_mut().zip(blocks) {
            *piece = garment(block);
        }
        Worn::total(pieces)
    };
    let cloth = set([BLOCK_CLOTH_CAP, BLOCK_CLOTH_TUNIC, BLOCK_CLOTH_TROUSERS, BLOCK_CLOTH_WRAPS]);
    let leather = set([BLOCK_LEATHER_CAP, BLOCK_LEATHER_TUNIC, BLOCK_LEATHER_LEGGINGS, BLOCK_LEATHER_BOOTS]);
    let wool = set([BLOCK_WOOL_CAP, BLOCK_WOOL_TUNIC, BLOCK_WOOL_LEGGINGS, BLOCK_WOOL_BOOTS]);
    let iron = set([BLOCK_IRON_HELM, BLOCK_IRON_CUIRASS, BLOCK_IRON_GREAVES, BLOCK_IRON_BOOTS]);
    let in_the_sun = |w: Worn| felt_under_sky(DESERT_NOON, w.insulation, w.shade, 0.0);

    let bare = felt_under_sky(DESERT_NOON, 0.0, 0.0, 0.0);
    assert!(bare > SCALDING, "bare skin in the desert sun heads for only {bare}");
    // Measured: cloth heads for about 38, bare skin for 52.4 -- the
    // difference between a warning and a death.
    assert!(
        in_the_sun(cloth) < SCALDING && in_the_sun(cloth) < bare - 10.0,
        "a full cloth set in the desert sun heads for {} against bare skin's {bare}",
        in_the_sun(cloth)
    );
    // Hide, fleece and plate keep none of it off, and trap what they
    // trap: never cooler than skin in the sun.
    for (name, worn) in [("leather", leather), ("wool", wool), ("iron", iron)] {
        assert!(
            in_the_sun(worn) >= bare,
            "{name} kept the sun off: {} against bare skin's {bare}",
            in_the_sun(worn)
        );
    }
    assert!(in_the_sun(wool) > in_the_sun(leather), "wool was no hotter in the sun than leather");

    // A hat keeps the sun off a head, all of it and no more.
    let cap = set([BLOCK_CLOTH_CAP, BLOCK_AIR, BLOCK_AIR, BLOCK_AIR]);
    let head = crate::equipment::Slot::Head.heat_share();
    assert!(
        (sun_on_skin(14.0, cap.shade) - 14.0 * (1.0 - head)).abs() < 1e-4,
        "a cloth cap let {} of 14 degrees of sun through",
        sun_on_skin(14.0, cap.shade)
    );
    // ...and nothing anybody adds keeps off more than all the sun on
    // its own slot, or a shirt would shade a head.
    for &(id, name) in ALL_BLOCK_IDS {
        if let Some(g) = garment(id) {
            assert!(
                g.shade <= SHADE_KEEPS_OFF_ALL_THE_SUN_C,
                "{name} casts {} degrees of shade, more than keeps all the sun off",
                g.shade
            );
        }
    }
}

// ---- the sleeper's head ----

/// A room with a bed in it, and whatever the caller floods it with.
///
/// The bed lies along x: its foot at (0, 10, 0) and its head at
/// (1, 10, 0), on a stone floor at y 9, which is what `lying_place`
/// puts a body across. The sleeper's feet go at the seam between the
/// two, which is why the eye is in the head's cell and not the foot's.
fn bedroom(water: &[(i32, i32, i32)]) -> impl Fn(i32, i32, i32) -> Option<crate::types::BlockId> {
    let water: Vec<_> = water.to_vec();
    move |x, y, z| {
        if water.contains(&(x, y, z)) {
            return Some(crate::types::BLOCK_WATER);
        }
        Some(match (x, y, z) {
            (_, 9, _) => crate::types::BLOCK_STONE,
            (0 | 1, 10, 0) => crate::types::BLOCK_BED,
            _ => crate::types::BLOCK_AIR,
        })
    }
}

/// Where the server lays a body on that bed: the middle of the two
/// cells, on top of the mattress.
fn on_the_bed() -> (f32, f32, f32) {
    (1.0, 10.0 + crate::types::collision_height(crate::types::BLOCK_BED), 0.5)
}

/// The yaw that points from the middle of the body toward the head at
/// (1, 10, 0): along +x.
const HEAD_ALONG_X: f32 = 0.0;

#[test]
fn a_sleeper_in_a_flooded_bedroom_has_their_head_under_the_water_a_standing_one_would_be_dry_in() {
    // One cell of water, standing on the floor all round the bed. A
    // standing head at `EYE_HEIGHT` is a block and a third above it and
    // finds nothing but air -- which is exactly what the server used to
    // ask, and why this room drowned nobody.
    let flooded = bedroom(&[(1, 10, 1), (1, 10, -1), (2, 10, 0), (0, 10, 1)]);
    assert!(
        sleeper_head_under_water(on_the_bed(), HEAD_ALONG_X, &flooded),
        "a sleeper lying in a flooded room was breathing",
    );
    let eye = crate::geometry::lying_eye(on_the_bed(), HEAD_ALONG_X);
    assert_eq!(
        (eye.0.floor() as i32, eye.1.floor() as i32, eye.2.floor() as i32),
        (1, 10, 0),
        "the eye left the bed's head cell; the rest of this test is about somewhere else",
    );
    let standing = on_the_bed().1 + crate::geometry::EYE_HEIGHT;
    assert!(
        flooded(1, standing.floor() as i32, 0) != Some(crate::types::BLOCK_WATER),
        "the room was flooded past a standing head, so this proves nothing",
    );
}

#[test]
fn a_dry_bedroom_and_a_pool_across_the_floor_leave_a_sleeper_breathing() {
    // Nothing at all...
    assert!(
        !sleeper_head_under_water(on_the_bed(), HEAD_ALONG_X, bedroom(&[])),
        "a sleeper drowned in a dry room",
    );
    // ...and water that is in the room but not against the bed. The
    // four cells the bed's open half opens onto are the whole of what
    // is asked, so a pool two strides away is a pool.
    let across_the_room = bedroom(&[(4, 10, 0), (4, 10, 1), (5, 10, 0)]);
    assert!(
        !sleeper_head_under_water(on_the_bed(), HEAD_ALONG_X, &across_the_room),
        "a puddle across the room drowned a sleeper in a dry bed",
    );
}

#[test]
fn a_pillow_against_a_wall_is_asked_about_the_water_and_not_about_the_wall() {
    // The bed's head cell is stone: a lone bed half with its pillow
    // shoved against the wall, where the reach along the bed puts the
    // eye inside the stone. The reach is dropped and the question is
    // asked over the feet -- which is a cell of the room, and the room
    // is under water.
    let walled = |x: i32, y: i32, z: i32| -> Option<crate::types::BlockId> {
        Some(match (x, y, z) {
            (_, 9, _) => crate::types::BLOCK_STONE,
            (1, 10, 0) => crate::types::BLOCK_STONE,
            (0, 10, 0) => crate::types::BLOCK_BED,
            (_, 10, _) => crate::types::BLOCK_WATER,
            _ => crate::types::BLOCK_AIR,
        })
    };
    // The feet on the lone half, which is where `lying_place` puts them.
    let feet = (0.5, 10.0 + crate::types::collision_height(crate::types::BLOCK_BED), 0.5);
    assert!(
        sleeper_head_under_water(feet, HEAD_ALONG_X, walled),
        "the wall the pillow is against was asked whether it was wet",
    );
    // ...and a dry room with the same wall still leaves them breathing.
    let dry = |x: i32, y: i32, z: i32| -> Option<crate::types::BlockId> {
        Some(match (x, y, z) {
            (_, 9, _) => crate::types::BLOCK_STONE,
            (1, 10, 0) => crate::types::BLOCK_STONE,
            (0, 10, 0) => crate::types::BLOCK_BED,
            _ => crate::types::BLOCK_AIR,
        })
    };
    assert!(!sleeper_head_under_water(feet, HEAD_ALONG_X, dry), "a dry walled bed drowned its sleeper");
}

#[test]
fn a_sleepers_eye_is_at_the_pillow_and_a_standing_ones_is_not() {
    // The two numbers this all turns on, stated once: the eye is a hand
    // above the mattress and most of a half-body along the bed. A rule
    // that lowered the eye and forgot the reach would answer about the
    // sleeper's navel.
    let eye = crate::geometry::lying_eye((10.0, 4.0, 10.0), std::f32::consts::FRAC_PI_2);
    assert!((eye.1 - (4.0 + crate::geometry::LYING_EYE)).abs() < 1e-5, "{eye:?}");
    assert!((eye.2 - (10.0 + crate::geometry::LYING_HEAD_REACH)).abs() < 1e-5, "the head did not reach along the bed: {eye:?}");
    assert!((eye.0 - 10.0).abs() < 1e-5, "the head reached across the bed: {eye:?}");
}

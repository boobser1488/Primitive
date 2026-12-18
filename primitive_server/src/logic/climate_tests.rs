use super::*;
use crate::logic::survival::Vitals;
use primitive_shared::types::{
    BLOCK_AIR, BLOCK_CAMPFIRE_LIT, BLOCK_LEAVES, BLOCK_STONE, BLOCK_WATER,
};
use primitive_shared::worldgen::Preset;

/// A world at the test preset -- whose climate is one value
/// everywhere, which is exactly what a test of *everything else*
/// wants -- with the sky over the patch these tests stand on cleared
/// out.
///
/// The clearing is not tidiness. The test world is a built one: it
/// has a plaza with things on it, and a sample taken under one of
/// them would be a sample of shelter rather than of sky. Every test
/// below is about what the *weather* does, so the weather has to be
/// able to reach the ground.
fn flat_world() -> Arc<World> {
    let world = Arc::new(World::with_preset(7, Preset::Test, 1024));
    for cx in -1..=1 {
        for cz in -1..=1 {
            let pos = primitive_shared::types::ChunkPos::new(cx, cz);
            let chunk = world.generate(pos);
            world.insert(chunk);
        }
    }
    let ground = primitive_shared::showcase::GROUND_Y;
    for x in -4..=10 {
        for z in -4..=10 {
            for y in (ground + 1)..primitive_shared::types::CHUNK_SIZE_Y as i32 {
                world.set_block(x, y, z, BLOCK_AIR);
            }
        }
    }
    world
}

fn ground(_world: &Arc<World>) -> f32 {
    (primitive_shared::showcase::GROUND_Y + 1) as f32
}

fn sample(world: &Arc<World>, fires: &Fires, at: (f32, f32, f32), t: f32, w: Weather) -> Ambient {
    Ambient::of(world, fires, at, t, w)
}

/// The world day that puts an hour in the middle of winter, and the
/// middle of summer. Whole days, so `day + hour` reads as a clock.
fn midwinter() -> f32 {
    (season::MIDWINTER_DAY_OF_YEAR - season::WORLD_OPENS_ON_DAY).floor()
}
fn midsummer() -> f32 {
    (season::MIDSUMMER_DAY_OF_YEAR - season::WORLD_OPENS_ON_DAY).floor()
}

/// The world day whose *night* carries no seasonal offset to speak
/// of: the autumn day the cosine crosses zero on its way down.
///
/// Not day zero. A world opens in late spring on the way up,
/// and its first nights are already on the warm side
/// -- kind to a player with nothing, and the wrong reference for a
/// test of what the night itself does. Derived from the constants
/// rather than written as `4.0`, so retuning the season moves it.
fn no_offset_day() -> f32 {
    let mid = (season::SUMMER_PEAK_C + season::WINTER_TROUGH_C) * 0.5;
    let amplitude = (season::SUMMER_PEAK_C - season::WINTER_TROUGH_C) * 0.5;
    let crossing = season::MIDSUMMER_DAY_OF_YEAR
        + (-mid / amplitude).acos() / std::f32::consts::TAU * season::YEAR_DAYS
        - season::WORLD_OPENS_ON_DAY;
    // The night straddling the crossing starts the evening before.
    let day = (crossing - 1.0).round();
    let at_midnight = season::ambient_offset_c(day + 1.0);
    assert!(at_midnight.abs() < 0.5, "the reference night is {at_midnight} degrees off");
    day
}

/// A player's cell at `(x, z)` on the ground, with a stone roof
/// three up and stone walls `reach` cells out on four sides, two
/// high. A hut with no door; the tests knock a wall out when they
/// want one.
fn build_room(world: &Arc<World>, x: i32, z: i32, reach: i32) {
    let y = ground(world) as i32;
    world.set_block(x, y + 3, z, BLOCK_STONE);
    for (wx, wz) in [(x + reach, z), (x - reach, z), (x, z + reach), (x, z - reach)] {
        world.set_block(wx, y, wz, BLOCK_STONE);
        world.set_block(wx, y + 1, wz, BLOCK_STONE);
    }
}

fn build_hut(world: &Arc<World>, x: i32, z: i32) {
    build_room(world, x, z, 2);
}

/// What a night does to a bare body.
///
/// Runs a player from dusk to mid-morning at the default clock
/// (fifteen minutes a day), sampling the world twice a second the
/// way the tick loop does and stepping the body every tick, and
/// reports the coldest the skin and the air got, what the skin was
/// at sunrise, and how much health the night took. Mid-morning
/// rather than sunrise because the body lags the air by minutes
/// and the coldest skin of the night is a little after the sun is
/// up. The whole chain -- generator, sky, shelter, fire, body,
/// damage -- because the claim under test is about what a *player*
/// experiences and not about any one term.
struct Night {
    coldest_c: f32,
    coldest_air_c: f32,
    at_sunrise_c: f32,
    health_lost: f32,
    survived: bool,
}

fn a_night(world: &Arc<World>, fires: &Fires, at: (f32, f32, f32), day: f32) -> Night {
    const DAY_SECONDS: f32 = 900.0;
    const TICK: f32 = 0.05;
    let ticks_per_sample = (SAMPLE_INTERVAL_SECS / TICK) as usize;
    let sunrise = (0.5 * DAY_SECONDS / TICK) as usize;
    let ticks = (0.6 * DAY_SECONDS / TICK) as usize;
    let mut vitals = Vitals::new();
    let mut coldest = body::NEUTRAL_C;
    let mut coldest_air = f32::INFINITY;
    let mut at_sunrise = body::NEUTRAL_C;
    let mut ambient = Ambient::default();
    for tick in 0..ticks {
        let hour = 0.75 + tick as f32 * TICK / DAY_SECONDS;
        if tick % ticks_per_sample == 0 {
            ambient = sample(world, fires, at, day + hour, Weather::Clear);
            coldest_air = coldest_air.min(ambient.temperature_c);
        }
        vitals.warm(ambient.exposure(), 0.0, 0.0, 0.0, TICK);
        // ...and the clock on the ground, as the tick loop runs it: the
        // cold puts a body down before it kills it (`downed`), and a
        // night that only put it down and stopped there would read as
        // survived.
        let _ = vitals.step_downed(TICK);
        coldest = coldest.min(vitals.temperature());
        if tick == sunrise {
            at_sunrise = vitals.temperature();
        }
    }
    Night {
        coldest_c: coldest,
        coldest_air_c: coldest_air,
        at_sunrise_c: at_sunrise,
        health_lost: crate::logic::survival::MAX_HEALTH - vitals.health(),
        // Down in the cold at dawn is not surviving the night: the body
        // is on the ground with a minute's clock and nothing to warm it,
        // and where the night ends is where this measurement stops, not
        // where the clock would have.
        survived: !vitals.is_dead() && !vitals.is_downed(),
    }
}

#[test]
fn a_storm_over_the_desert_does_not_soak_the_player_and_a_storm_over_a_meadow_does() {
    // «сделай погоду в биомах нормальной». One sky over the world,
    // and what reaches the ground decided by the column it reaches:
    // a player caught out in a desert storm is hot and gritty, not
    // soaked and chilled. See `weather::Precipitation`.
    let world = flat_world();
    let fires = Fires::new();
    let at = (0.5, ground(&world), 0.5);
    let meadow = (0.5, 0.5);
    let under = |climate: (f32, f32), weather| {
        Ambient::of_in(&world, &fires, at, 0.5, weather, None, |_, _, _| climate).0
    };

    let soaked = under(meadow, Weather::Storm);
    assert!(soaked.rained_on && soaked.getting_wet, "a storm over a meadow did not wet anybody");
    let gritty = under(DESERT, Weather::Storm);
    assert!(!gritty.rained_on && !gritty.getting_wet, "a dust storm soaked a player in the desert");

    // ...and it does not chill them either: the chill is the water,
    // so the desert under a storm is only as cool as the cloud over
    // it makes it.
    assert!(
        gritty.temperature_c > soaked.temperature_c,
        "the desert in a storm ({}) came out no warmer than the meadow ({})",
        gritty.temperature_c,
        soaked.temperature_c
    );
    assert!(
        gritty.temperature_c > under(DESERT, Weather::Clear).temperature_c - 1.0,
        "the dust storm chilled the desert as rain would"
    );
    // The sun is still behind the cloud, though: the sky is overcast
    // in either country, and only what falls out of it differs.
    assert_eq!(gritty.sun_c, 0.0, "the sun shone through a storm");
}

#[test]
fn night_is_colder_than_noon() {
    let world = flat_world();
    let fires = Fires::new();
    let y = ground(&world);
    let noon = sample(&world, &fires, (0.5, y, 0.5), 0.5, Weather::Clear);
    let midnight = sample(&world, &fires, (0.5, y, 0.5), 0.0, Weather::Clear);
    assert!(
        midnight.temperature_c < noon.temperature_c - 5.0,
        "midnight {} was not much colder than noon {}",
        midnight.temperature_c,
        noon.temperature_c
    );
}

#[test]
fn the_coldest_hour_is_the_one_before_dawn() {
    // The shape of the night, stated: it gets colder all night and
    // the worst of it is just before sunrise, not at midnight -- and
    // by mid-morning it has lifted.
    let world = flat_world();
    let fires = Fires::new();
    let at = (0.5, ground(&world), 0.5);
    // On a day with no season on it, so the season's own drift
    // across the small hours -- most of a degree on the day the
    // world opens -- does not stand in for the night's shape.
    let day = no_offset_day();
    let read = |t: f32| sample(&world, &fires, at, day + t, Weather::Clear).temperature_c;
    let dusk = read(0.75);
    let midnight = read(1.0);
    // Half past four. The cosine has begun to recover by then and
    // the ground has not, and the two together bottom out here --
    // a degree or two under midnight rather than ten, because the
    // cosine is most of the night and this term is the rest of it.
    let before_dawn = read(1.18);
    let mid_morning = read(1.4);
    assert!(midnight < dusk, "midnight {midnight} was no colder than dusk {dusk}");
    assert!(
        before_dawn < midnight - 1.0,
        "the hour before dawn ({before_dawn}) was not the coldest; midnight was {midnight}"
    );
    assert!(
        mid_morning > before_dawn + 8.0,
        "mid-morning {mid_morning} had not thawed from {before_dawn}"
    );
    // ...and the curve has no step in it anywhere: no minute of the
    // day moves the air by more than a degree.
    let mut t = 0.75;
    while t < 1.75 {
        let step = (read(t + 1.0 / 1440.0) - read(t)).abs();
        assert!(step < 1.0, "the air jumped {step} degrees in a minute at {t}");
        t += 1.0 / 96.0;
    }
    assert_eq!(pre_dawn_chill(0.5), 0.0);
    assert!((pre_dawn_chill(0.25) - 1.0).abs() < 1e-5);
    assert_eq!(pre_dawn_chill(f32::NAN), 0.0);
}

#[test]
fn a_player_outdoors_on_a_temperate_night_without_a_fire_is_chilled_by_dawn() {
    // The claim the whole change rests on, with no season on it: a
    // night in the open with nothing on ends Cold -- hunger running
    // at double, the gauge on screen -- with the air heading for
    // the line where it starts to cost health. Not over it: without
    // a season the night is the warning. The season is the verdict
    // (below), and the two have to arrive in that order.
    //
    // The test meadow is three degrees warmer than the real spawn
    // column (18.8 against 16 at noon), so every number here is a
    // shade kinder than a new world's; the same run on the spawn
    // column bottoms the air at zero exactly.
    let world = flat_world();
    let fires = Fires::new();
    let at = (0.5, ground(&world), 0.5);
    let night = a_night(&world, &fires, at, no_offset_day());
    assert!(
        night.at_sunrise_c < body::CHILLED,
        "a night in the open left the skin at {} at sunrise, which is not even cold",
        night.at_sunrise_c
    );
    let heading_for = body::felt_ambient(night.coldest_air_c, 0.0, 0.0);
    assert!(
        heading_for < body::FREEZING + 4.0,
        "the air bottomed out at {} ({heading_for} on the skin), nowhere near the line",
        night.coldest_air_c
    );
    assert!(night.survived, "a night with no season on it killed a healthy player");
    assert!(
        night.health_lost < 1.0,
        "a night with no season on it took {} health -- that is winter's job",
        night.health_lost
    );

    // ...and the season turns the warning into the verdict, in
    // steps a player can feel coming. Measured on this meadow: the
    // open night costs nothing until the offset passes about minus
    // seven, the last night of autumn takes a few points, and by
    // midwinter it kills a healthy bare player where they lie --
    // which, after a season of Cold nights and a night of blood,
    // is the sentence "a house or a fire is mandatory" meant.
    // As shares of the year rather than days, so the year's length can
    // change without the nights moving to other seasons: these were
    // three and two days when the year was twelve, and a forty-day
    // year that kept "three" put mid-autumn a week into winter.
    let autumn_day = midwinter() - (season::YEAR_DAYS * 0.225).round();
    let mid_autumn = a_night(&world, &fires, at, autumn_day);
    assert_eq!(mid_autumn.health_lost, 0.0, "a mid-autumn night already drew blood");
    assert!(mid_autumn.coldest_c < body::CHILLED, "a mid-autumn night was not cold: {}", mid_autumn.coldest_c);

    let last_of_autumn = a_night(&world, &fires, at, midwinter() - (season::YEAR_DAYS * 0.15).round());
    assert!(
        last_of_autumn.health_lost > 0.5,
        "the last night of autumn cost nothing -- winter arrives as a wall"
    );
    assert!(last_of_autumn.survived, "the last night of autumn killed a healthy player");

    let winter = a_night(&world, &fires, at, midwinter());
    assert!(
        winter.coldest_c < body::FREEZING,
        "a midwinter night in the open never crossed the line: {}",
        winter.coldest_c
    );
    assert!(
        winter.health_lost > last_of_autumn.health_lost + 5.0,
        "midwinter ({}) was no worse than the last night of autumn ({})",
        winter.health_lost,
        last_of_autumn.health_lost
    );
    assert!(!winter.survived, "a midwinter night in the open, bare, with no fire, was survivable");
}

#[test]
fn a_roof_and_three_walls_take_the_bite_out_of_the_night() {
    // Three nights, one meadow: open, under a roof, behind walls.
    // They have to be three *different* nights or the player cannot
    // tell what they built.
    let world = flat_world();
    let fires = Fires::new();
    let y = ground(&world);
    let day = no_offset_day();
    let open = a_night(&world, &fires, (0.5, y, 0.5), day);

    world.set_block(4, y as i32 + 3, 4, BLOCK_STONE);
    assert_eq!(shelter_at(&world, 4, y as i32, 4), Shelter::Roofed);
    let roofed = a_night(&world, &fires, (4.5, y, 4.5), day);

    build_hut(&world, 8, 8);
    assert_eq!(shelter_at(&world, 8, y as i32, 8), Shelter::Enclosed);
    let walled = a_night(&world, &fires, (8.5, y, 8.5), day);

    // Measured: nineteen, twenty-five and twenty-eight on the skin
    // at the coldest. Cold, cool, comfortable.
    assert!(
        open.coldest_c < body::CHILLED,
        "a night in the open was not even cold: {}",
        open.coldest_c
    );
    assert!(
        roofed.coldest_c > open.coldest_c + 2.0,
        "a roof was worth nothing: {} under it against {} in the open",
        roofed.coldest_c,
        open.coldest_c
    );
    assert!(
        walled.coldest_c > roofed.coldest_c + 2.0,
        "walls were worth nothing over a roof: {} against {}",
        walled.coldest_c,
        roofed.coldest_c
    );
    assert!(
        walled.coldest_c > body::COMFORT_LOW,
        "a night in a hut with no season on it was not comfortable: {}",
        walled.coldest_c
    );
    assert_eq!(walled.health_lost, 0.0);

    // A house without a fire is merely cold: in midwinter the hut
    // keeps the night out and the season in, and the player is Cold
    // and unhurt.
    let winter_hut = a_night(&world, &fires, (8.5, y, 8.5), midwinter());
    assert!(
        winter_hut.coldest_c < body::COMFORT_LOW,
        "an unheated hut in midwinter was comfortable: {}",
        winter_hut.coldest_c
    );
    assert!(
        winter_hut.coldest_c > body::FREEZING,
        "an unheated hut in midwinter cost health: skin at {}",
        winter_hut.coldest_c
    );
    assert_eq!(winter_hut.health_lost, 0.0);
}

#[test]
fn three_walls_are_a_room_and_two_are_a_passage() {
    // The doorway is allowed and the corridor is not. A player who
    // leaves the door open has still built a house; a player in a
    // straight tunnel has not.
    let world = flat_world();
    let y = ground(&world) as i32;
    build_hut(&world, 5, 5);
    assert_eq!(shelter_at(&world, 5, y, 5), Shelter::Enclosed);

    // Knock a doorway through: still a room.
    world.set_block(7, y, 5, BLOCK_AIR);
    world.set_block(7, y + 1, 5, BLOCK_AIR);
    assert_eq!(shelter_at(&world, 5, y, 5), Shelter::Enclosed, "a doorway unmade the house");

    // Knock the opposite wall out too: a passage, and the wind is
    // through it.
    world.set_block(3, y, 5, BLOCK_AIR);
    world.set_block(3, y + 1, 5, BLOCK_AIR);
    assert_eq!(shelter_at(&world, 5, y, 5), Shelter::Roofed, "a corridor counted as a room");

    // A fence -- walls one block high -- is not a wall.
    world.set_block(3, y, 5, BLOCK_STONE);
    world.set_block(7, y, 5, BLOCK_STONE);
    assert_eq!(shelter_at(&world, 5, y, 5), Shelter::Roofed, "a fence counted as a wall");

    // ...nor is a hedge, for the reason a canopy is not a roof.
    world.set_block(3, y + 1, 5, BLOCK_LEAVES);
    world.set_block(7, y + 1, 5, BLOCK_LEAVES);
    assert_eq!(shelter_at(&world, 5, y, 5), Shelter::Roofed, "a hedge counted as a wall");

    // And walls with no roof are nothing at all -- see `Shelter`.
    world.set_block(5, y + 3, 5, BLOCK_AIR);
    world.set_block(3, y + 1, 5, BLOCK_STONE);
    world.set_block(7, y + 1, 5, BLOCK_STONE);
    assert_eq!(shelter_at(&world, 5, y, 5), Shelter::Open, "a walled yard counted as shelter");
}

#[test]
fn a_lit_campfire_in_a_hut_makes_a_winter_night_survivable() {
    // The end of the progression: roof, walls, fire, midwinter,
    // comfortable. And the fire has to be *in the room* for the
    // room to matter -- the same fire four blocks off in the open
    // is a fire the cold still bites at the edge of.
    let world = flat_world();
    let y = ground(&world);
    let mut fires = Fires::new();

    // A big room -- walls at the limit of the search -- with the
    // fire in its far corner, four and a half blocks from where the
    // player stands: well past the distance at which a fire in the
    // open still keeps somebody comfortable.
    let player = (8.5, y, 8.5);
    build_room(&world, 8, 8, WALL_SEARCH);
    assert_eq!(shelter_at(&world, 8, y as i32, 8), Shelter::Enclosed);
    let hearth = (8 + 4, y as i32, 8 + 2);
    world.set_block(hearth.0, hearth.1, hearth.2, BLOCK_CAMPFIRE_LIT);
    fires.light(hearth);
    let warmed = a_night(&world, &fires, player, midwinter());
    assert!(
        warmed.coldest_c >= body::COMFORT_LOW,
        "a room with a fire in it was cold in midwinter: skin at {}",
        warmed.coldest_c
    );
    assert_eq!(warmed.health_lost, 0.0);

    // The same fire at the same distance, no walls: the edge bites.
    let mut open_fires = Fires::new();
    let camp = (4, y as i32, 2);
    world.set_block(camp.0, camp.1, camp.2, BLOCK_CAMPFIRE_LIT);
    open_fires.light(camp);
    let at_the_edge = sample(&world, &open_fires, (0.5, y, 0.5), midwinter() + 0.2, Weather::Clear);
    assert!(at_the_edge.near_fire);
    let in_the_room = sample(&world, &fires, player, midwinter() + 0.2, Weather::Clear);
    assert!(
        in_the_room.temperature_c > at_the_edge.temperature_c + 5.0,
        "a fire in a room ({}) was worth no more than one in the open ({}) at the same distance",
        in_the_room.temperature_c,
        at_the_edge.temperature_c
    );
    assert!(
        body::felt_ambient(at_the_edge.temperature_c, 0.0, 0.0) < body::COMFORT_LOW,
        "the edge of a fire in the open in midwinter was comfortable: {}",
        at_the_edge.temperature_c
    );
}

#[test]
fn a_temperate_day_is_still_comfortable_in_nothing_but_skin() {
    // The other half of making the night cold: the day must not
    // be. From mid-morning to late afternoon -- on the day the
    // world opens, on a day with no season on it, and in midsummer
    // -- a bare player in the test meadow is inside the comfortable
    // band; in midwinter the same noon is cold and never harmful.
    // Late afternoon rather than dusk: by dusk the cosine has
    // taken five degrees off and the skin is at the band's edge,
    // which is the evening telling you to go in.
    let world = flat_world();
    let fires = Fires::new();
    let at = (0.5, ground(&world), 0.5);
    for day in [0.0, no_offset_day(), midsummer()] {
        let mut hour = 0.4;
        while hour <= 0.7 {
            // Under the sun as well as in its air. The sun is real
            // here and small (`SUN_FROM_C`), and this is what keeps
            // it small: a meadow noon that pushed bare skin out of
            // the band would be hot country everywhere.
            let ambient = sample(&world, &fires, at, day + hour, Weather::Clear);
            let air = ambient.temperature_c;
            let skin = body::felt_under_sky(ambient.exposure(), 0.0, 0.0, 0.0);
            assert!(
                (body::COMFORT_LOW..=body::COMFORT_HIGH).contains(&skin),
                "day {day} at {hour}: air {air}, sun {}, skin heading for {skin}",
                ambient.sun_c
            );
            hour += 1.0 / 48.0;
        }
    }
    let winter_noon = sample(&world, &fires, at, midwinter() + 0.5, Weather::Clear).temperature_c;
    let skin = body::felt_ambient(winter_noon, 0.0, 0.0);
    assert!(skin < body::COMFORT_LOW, "a midwinter noon was comfortable bare: {skin}");
    assert!(skin > body::FREEZING, "a midwinter noon cost health bare: {skin}");
}

#[test]
fn the_season_moves_every_temperature_by_the_same_amount() {
    // The season is one number added everywhere, and it is added
    // *before* shelter so a hut does not keep winter out. Open air
    // and a closed room at the same hour in summer and winter have
    // to differ by exactly the offset.
    let world = flat_world();
    let fires = Fires::new();
    let y = ground(&world);
    build_hut(&world, 6, 6);
    let offset = season::ambient_offset_c(midsummer() + 0.5) - season::ambient_offset_c(midwinter() + 0.5);
    for at in [(0.5, y, 0.5), (6.5, y, 6.5)] {
        let summer = sample(&world, &fires, at, midsummer() + 0.5, Weather::Clear).temperature_c;
        let winter = sample(&world, &fires, at, midwinter() + 0.5, Weather::Clear).temperature_c;
        assert!(
            (summer - winter - offset).abs() < 0.05,
            "at {at:?} summer {summer} and winter {winter} differ by other than the offset {offset}"
        );
    }
    // ...and the span the season is written against is the one the
    // server actually uses. See `season::CLIMATE_SPAN_C`.
    assert_eq!(season::CLIMATE_SPAN_C, HOTTEST_C - COLDEST_C);
}

#[test]
fn the_mean_pre_dawn_chill_is_the_average_of_the_chill() {
    let samples = 20_000;
    let sum: f32 = (0..samples)
        .map(|i| pre_dawn_chill(i as f32 / samples as f32))
        .sum();
    let mean = sum / samples as f32;
    assert!(
        (mean - MEAN_PRE_DAWN_CHILL).abs() < 0.002,
        "the chill averages {mean}, the constant says {MEAN_PRE_DAWN_CHILL}"
    );
}

#[test]
fn a_deep_cave_is_cool_in_summer_and_mild_in_winter() {
    // A chamber eight blocks under the meadow, with seven of earth over
    // it: the place a root cellar is dug.
    let world = flat_world();
    let fires = Fires::new();
    let y = ground(&world);
    let floor = primitive_shared::showcase::GROUND_Y - 7;
    for x in -1..=1 {
        for z in -1..=1 {
            world.set_block(x, floor, z, BLOCK_AIR);
            world.set_block(x, floor + 1, z, BLOCK_AIR);
        }
    }
    let cave = (0.5, floor as f32, 0.5);
    let open = (6.5, y, 6.5);
    let at = |where_: (f32, f32, f32), t: f32| sample(&world, &fires, where_, t, Weather::Clear).temperature_c;

    let summer_noon = midsummer() + 0.5;
    let winter_dawn = midwinter() + 0.24;
    assert!(
        at(cave, summer_noon) < at(open, summer_noon) - 5.0,
        "a cave at midsummer noon ({}) was not cooler than the meadow ({})",
        at(cave, summer_noon),
        at(open, summer_noon)
    );
    assert!(
        at(cave, winter_dawn) > at(open, winter_dawn) + 15.0,
        "a cave before a midwinter dawn ({}) was not milder than the meadow ({})",
        at(cave, winter_dawn),
        at(open, winter_dawn)
    );
    // The year hardly reaches it: less than a fifth of the season's
    // swing between midsummer noon and midwinter dawn.
    let cave_swing = at(cave, summer_noon) - at(cave, winter_dawn);
    let open_swing = at(open, summer_noon) - at(open, winter_dawn);
    assert!(
        cave_swing.abs() < open_swing * 0.2,
        "the cave swung {cave_swing} against the meadow's {open_swing}"
    );
    // ...and in a temperate meadow that average is cellar-cold: under
    // the line food keeps longer at, over the frost.
    let mean = at(cave, midsummer() + 0.5);
    assert!(
        mean > crate::logic::rot::KEEPS_BELOW_C && mean < crate::logic::rot::COOL_BELOW_C,
        "a temperate cellar sits at {mean}, not between freezing and cool"
    );
}

#[test]
fn one_roof_is_not_a_cellar() {
    assert_eq!(earth_shares(0), (0.0, 0.0));
    assert_eq!(earth_shares(1), (0.0, 0.0));
    let (daily, annual) = earth_shares(3);
    assert_eq!(daily, 1.0, "two blocks past the roof still let the night in");
    assert!(annual > 0.4 && annual < 0.7, "three blocks kept out {annual} of the year");
}

#[test]
fn rain_is_colder_than_a_clear_sky_and_a_storm_is_colder_still() {
    let world = flat_world();
    let fires = Fires::new();
    let y = ground(&world);
    let clear = sample(&world, &fires, (0.5, y, 0.5), 0.5, Weather::Clear);
    let rain = sample(&world, &fires, (0.5, y, 0.5), 0.5, Weather::Rain);
    let storm = sample(&world, &fires, (0.5, y, 0.5), 0.5, Weather::Storm);
    assert!(rain.temperature_c < clear.temperature_c);
    assert!(storm.temperature_c < rain.temperature_c);
    assert!(rain.getting_wet && storm.getting_wet && !clear.getting_wet);
}

#[test]
fn a_roof_keeps_the_rain_and_the_night_off() {
    // Both halves through the one test, because they are the one
    // mechanism: the roof is asked for once and used twice.
    let world = flat_world();
    let fires = Fires::new();
    let y = ground(&world);
    let at = (0.5, y, 0.5);
    let open = sample(&world, &fires, at, 0.5, Weather::Storm);
    assert!(!open.sheltered);

    world.set_block(0, y as i32 + 3, 0, BLOCK_STONE);
    let under = sample(&world, &fires, at, 0.5, Weather::Storm);
    assert!(under.sheltered, "a stone slab overhead was not a roof");
    assert!(!under.getting_wet, "it rained through a stone roof");
    assert!(under.temperature_c > open.temperature_c);

    // ...and a canopy does *not*, which is the other half of using
    // the lighting engine's own number rather than a list of block
    // names: leaves are nearly transparent to it, and a wood is not
    // a house.
    world.set_block(0, y as i32 + 3, 0, BLOCK_AIR);
    world.set_block(0, y as i32 + 4, 0, BLOCK_LEAVES);
    let wooded = sample(&world, &fires, at, 0.5, Weather::Clear);
    assert!(!wooded.sheltered, "a single leaf counted as a house");
}

/// A real house: inside x and z 2..=5, air three high, walls and a flat
/// roof of `wall` all round. Returns the cell a player stands in, in
/// its far corner from the hearth's (2, 2).
fn build_house(world: &Arc<World>, wall: primitive_shared::types::BlockId) -> (i32, i32, i32) {
    let y = ground(world) as i32;
    for x in 1..=6 {
        for z in 1..=6 {
            world.set_block(x, y + 3, z, wall);
            if x == 1 || x == 6 || z == 1 || z == 6 {
                for dy in 0..3 {
                    world.set_block(x, y + dy, z, wall);
                }
            }
        }
    }
    (5, y, 5)
}

/// A player's sample in the room they stand in, the way the tick loop
/// takes it.
fn in_room(
    world: &Arc<World>,
    fires: &Fires,
    shelters: &mut crate::logic::shelters::Shelters,
    feet: (i32, i32, i32),
    t: f32,
    wind: Wind,
) -> (Ambient, Reading) {
    let room = shelters.room_at(world, feet);
    let indoors = room.as_deref().map(|room| Indoors {
        room,
        wind,
        afterglow: shelters.warmth(room, f64::from(t)),
    });
    let at = (feet.0 as f32 + 0.5, feet.1 as f32, feet.2 as f32 + 0.5);
    let (ambient, reading, hearth) = Ambient::of_player(world, fires, at, t, Weather::Clear, indoors);
    if let Some(room) = &room {
        shelters.warmed(room, wind, hearth, f64::from(t));
    }
    (ambient, reading)
}

#[test]
fn the_roof_alone_is_one_number_on_both_sides() {
    assert_eq!(primitive_shared::shelter::ROOF_ALONE, ROOF_EVENS_OUT);
}

#[test]
fn a_smoke_hole_over_the_hearth_makes_the_hut_cooler() {
    let world = flat_world();
    let feet = build_house(&world, BLOCK_STONE);
    let mut fires = Fires::new();
    let hearth = (2, feet.1, 2);
    world.set_block(hearth.0, hearth.1, hearth.2, BLOCK_CAMPFIRE_LIT);
    fires.light(hearth);
    let night = midwinter() + 0.0;
    let mut shelters = crate::logic::shelters::Shelters::new();
    let (shut, said) = in_room(&world, &fires, &mut shelters, feet, night, Wind::CALM);
    assert!(said.indoors, "a stone house was not a room");
    assert!(!said.roof_open);

    world.set_block(hearth.0, feet.1 + 3, hearth.2, BLOCK_AIR);
    let mut fresh = crate::logic::shelters::Shelters::new();
    let (holed, said) = in_room(&world, &fires, &mut fresh, feet, night, Wind::CALM);
    assert!(said.indoors, "a smoke hole unmade the house");
    assert!(said.roof_open, "the page was not told the heat is going up the hole");
    assert!(
        holed.temperature_c < shut.temperature_c - 3.0,
        "a smoke hole cost nothing: {} with it, {} without",
        holed.temperature_c,
        shut.temperature_c
    );
    assert!(holed.temperature_c > body::COMFORT_LOW - 10.0, "a holed hut with a fire was a field: {}", holed.temperature_c);
}

#[test]
fn a_door_into_the_wind_lets_the_night_in_and_the_same_door_in_the_lee_does_not() {
    let world = flat_world();
    let feet = build_house(&world, BLOCK_STONE);
    let y = feet.1;
    // A doorway in the east wall.
    world.set_block(6, y, 3, BLOCK_AIR);
    world.set_block(6, y + 1, 3, BLOCK_AIR);
    let fires = Fires::new();
    let night = no_offset_day() + 0.2;
    // `toward` is where the wind goes: PI blows from the east, into the door.
    let into = Wind { toward: std::f32::consts::PI, strength: 1.0 };
    let lee = Wind { toward: 0.0, strength: 1.0 };
    let mut shelters = crate::logic::shelters::Shelters::new();
    let (windward, said) = in_room(&world, &fires, &mut shelters, feet, night, into);
    assert!(said.draught > 0.4, "a storm into the door was a draught of {}", said.draught);
    let (sheltered, said) = in_room(&world, &fires, &mut shelters, feet, night, lee);
    assert!(said.draught < 0.25, "the lee door was a draught of {}", said.draught);
    assert!(
        sheltered.temperature_c > windward.temperature_c + 1.0,
        "the door's side of the wind made no difference: {} in the lee, {} into it",
        sheltered.temperature_c,
        windward.temperature_c
    );
}

#[test]
fn a_log_house_keeps_more_of_the_night_out_than_a_plank_one() {
    use primitive_shared::types::{BLOCK_LOG, BLOCK_PLANKS};
    let night = no_offset_day() + 0.2;
    let mut air = Vec::new();
    for wall in [BLOCK_PLANKS, BLOCK_LOG] {
        let world = flat_world();
        let feet = build_house(&world, wall);
        let mut shelters = crate::logic::shelters::Shelters::new();
        air.push(in_room(&world, &Fires::new(), &mut shelters, feet, night, Wind::CALM).0.temperature_c);
    }
    assert!(air[1] > air[0] + 0.5, "logs ({}) were no warmer than boards ({})", air[1], air[0]);
}

#[test]
fn a_stone_house_is_still_warm_after_its_fire_dies_and_a_plank_one_is_not() {
    use primitive_shared::types::BLOCK_PLANKS;
    let night = midwinter() + 0.0;
    let mut after = Vec::new();
    for wall in [BLOCK_STONE, BLOCK_PLANKS] {
        let world = flat_world();
        let feet = build_house(&world, wall);
        let mut fires = Fires::new();
        let hearth = (2, feet.1, 2);
        world.set_block(hearth.0, hearth.1, hearth.2, BLOCK_CAMPFIRE_LIT);
        fires.light(hearth);
        let mut shelters = crate::logic::shelters::Shelters::new();
        let (lit, _) = in_room(&world, &fires, &mut shelters, feet, night, Wind::CALM);
        // Out, and two hours on.
        world.set_block(hearth.0, hearth.1, hearth.2, primitive_shared::types::BLOCK_CAMPFIRE);
        let (cold, _) = in_room(&world, &Fires::new(), &mut shelters, feet, night + 2.0 / 24.0, Wind::CALM);
        let (unwarmed, _) = in_room(
            &world,
            &Fires::new(),
            &mut crate::logic::shelters::Shelters::new(),
            feet,
            night + 2.0 / 24.0,
            Wind::CALM,
        );
        assert!(lit.temperature_c > cold.temperature_c);
        after.push(cold.temperature_c - unwarmed.temperature_c);
    }
    assert!(after[0] > 5.0, "a stone house two hours after its fire held {} degrees of it", after[0]);
    assert!(after[1] < 1.0, "a plank house two hours after its fire held {} degrees of it", after[1]);
}

#[test]
fn a_fire_is_the_answer_to_a_cold_night() {
    // The claim the whole mechanic rests on: when a player gets cold
    // the first thing they will try is a fire, and it has to work.
    let world = flat_world();
    let y = ground(&world);
    let mut fires = Fires::new();
    let cell = (2, y as i32, 0);
    world.set_block(cell.0, cell.1, cell.2, BLOCK_CAMPFIRE_LIT);
    fires.light(cell);

    let cold = sample(&world, &Fires::new(), (2.5, y, 0.5), 0.0, Weather::Storm);
    let warm = sample(&world, &fires, (2.5, y, 0.5), 0.0, Weather::Storm);
    assert!(warm.near_fire);
    assert!(
        warm.temperature_c > body::COMFORT_LOW,
        "a fire in a storm at midnight left a player at {}",
        warm.temperature_c
    );
    assert!(warm.temperature_c > cold.temperature_c + 10.0);
}

#[test]
fn a_fire_across_the_camp_is_not_a_fire_you_are_sitting_at() {
    let world = flat_world();
    let y = ground(&world);
    let mut fires = Fires::new();
    let cell = (0, y as i32, 0);
    world.set_block(cell.0, cell.1, cell.2, BLOCK_CAMPFIRE_LIT);
    fires.light(cell);

    let close = sample(&world, &fires, (0.5, y, 1.0), 0.0, Weather::Clear);
    let across = sample(&world, &fires, (0.5, y, 4.5), 0.0, Weather::Clear);
    assert!(close.temperature_c > across.temperature_c);
    // ...and past the range it is not there at all.
    let away = sample(&world, &fires, (0.5, y, 12.0), 0.0, Weather::Clear);
    assert!(!away.near_fire);
    // The last block inside the range is the falloff and nothing
    // else: a fire's edge on a winter night is a winter night. It
    // used to be a strip of exactly zero degrees.
    let no_fire = sample(&world, &Fires::new(), (0.5, y, 5.4), midwinter() + 0.2, Weather::Clear);
    let edge = sample(&world, &fires, (0.5, y, 5.4), midwinter() + 0.2, Weather::Clear);
    assert!(edge.near_fire, "the edge was not inside the range");
    assert!(
        edge.temperature_c - no_fire.temperature_c < 2.0,
        "the very edge of a fire was worth {} degrees",
        edge.temperature_c - no_fire.temperature_c
    );
}

#[test]
fn standing_in_water_is_cold_and_makes_you_wet() {
    let world = flat_world();
    let fires = Fires::new();
    let y = ground(&world);
    world.set_block(0, y as i32, 0, BLOCK_WATER);
    let wet = sample(&world, &fires, (0.5, y, 0.5), 0.5, Weather::Clear);
    assert!(wet.in_water && wet.getting_wet);
    assert!(wet.temperature_c <= WATER_C);
}

#[test]
fn getting_wet_is_fast_and_drying_off_is_not() {
    let soaking = Ambient {
        in_water: true,
        swimming: true,
        getting_wet: true,
        ..Ambient::default()
    };
    let dry_air = Ambient::default();
    let after_a_dunk = soaking.step_wetness(0.0, 2.0);
    assert!(after_a_dunk > 0.5, "two seconds in a lake left {after_a_dunk}");
    let ten_seconds_later = dry_air.step_wetness(after_a_dunk, 10.0);
    assert!(
        ten_seconds_later > after_a_dunk * 0.5,
        "a soaking dried off in ten seconds"
    );
    // ...and it does dry, eventually. In steps, because
    // `step_wetness` clamps its own `dt` -- a frame that took five
    // seconds must not be five seconds of rain applied at once, and
    // the clamp is what says so.
    let mut soaked = 1.0;
    for _ in 0..60 {
        soaked = dry_air.step_wetness(soaked, 1.0);
    }
    assert_eq!(soaked, 0.0);
}

#[test]
fn a_player_in_an_unloaded_column_is_left_alone() {
    // A teleport puts somebody in a chunk nobody has for a tick or
    // two. Guessing "very cold" there would mean a `/tp` across the
    // map came with a dose of hypothermia.
    let world = Arc::new(World::with_preset(7, Preset::Test, 1024));
    let fires = Fires::new();
    let out_there = sample(&world, &fires, (900_000.0, 30.0, 900_000.0), 0.0, Weather::Storm);
    assert_eq!(out_there, Ambient::default());
}

#[test]
fn a_nonsense_position_or_time_is_refused_rather_than_floored() {
    let world = flat_world();
    let fires = Fires::new();
    for bad in [
        (f32::NAN, 30.0, 0.0),
        (0.0, f32::INFINITY, 0.0),
        (0.0, 30.0, f32::NEG_INFINITY),
    ] {
        assert_eq!(sample(&world, &fires, bad, 0.5, Weather::Clear), Ambient::default());
    }
    // A nonsense clock is noon on the day the world opened, not a
    // NaN that the body then drifts toward.
    let at = (0.5, ground(&world), 0.5);
    let odd = sample(&world, &fires, at, f32::NAN, Weather::Clear);
    assert!(odd.temperature_c.is_finite());
    assert_eq!(odd, sample(&world, &fires, at, 0.5, Weather::Clear));
}

// ---- the heat ----

/// The hot desert: the climate field at warmth 0.9, very dry -- the
/// generator's hot tenth. Its air at a noon with no season: 38.4.
const DESERT: (f32, f32) = (0.9, 0.1);

fn in_the_desert(world: &Arc<World>, fires: &Fires, at: (f32, f32, f32), t: f32, w: Weather) -> Ambient {
    Ambient::of_in(world, fires, at, t, w, None, |_, _, _| DESERT).0
}

/// What a clear desert day does to a body that stands in one place
/// from sunrise to dusk -- `a_night`'s other half, through the same
/// chain: the sample twice a second, the body every tick.
struct Day {
    hottest_c: f32,
    warm_after_s: Option<f32>,
    scorching_after_s: Option<f32>,
    health_lost: f32,
}

fn a_hot_day(
    world: &Arc<World>,
    at: (f32, f32, f32),
    day: f32,
    climate: (f32, f32),
    insulation: f32,
    shade: f32,
) -> Day {
    const DAY_SECONDS: f32 = 900.0;
    const TICK: f32 = 0.05;
    let fires = Fires::new();
    let ticks_per_sample = (SAMPLE_INTERVAL_SECS / TICK) as usize;
    let ticks = (0.5 * DAY_SECONDS / TICK) as usize;
    let mut vitals = Vitals::new();
    let mut result = Day {
        hottest_c: f32::NEG_INFINITY,
        warm_after_s: None,
        scorching_after_s: None,
        health_lost: 0.0,
    };
    let mut ambient = Ambient::default();
    for tick in 0..ticks {
        let hour = 0.25 + tick as f32 * TICK / DAY_SECONDS;
        if tick % ticks_per_sample == 0 {
            ambient = Ambient::of_in(world, &fires, at, day + hour, Weather::Clear, None, |_, _, _| climate).0;
        }
        vitals.warm(ambient.exposure(), insulation, shade, 0.0, TICK);
        let skin = vitals.temperature();
        let seconds = tick as f32 * TICK;
        result.hottest_c = result.hottest_c.max(skin);
        if skin > body::OVERHEATED && result.warm_after_s.is_none() {
            result.warm_after_s = Some(seconds);
        }
        if skin > body::SCALDING && result.scorching_after_s.is_none() {
            result.scorching_after_s = Some(seconds);
        }
    }
    result.health_lost = crate::logic::survival::MAX_HEALTH - vitals.health();
    result
}

#[test]
fn the_open_desert_at_noon_overheats_a_bare_player_and_the_shade_of_a_roof_does_not() {
    let world = flat_world();
    let y = ground(&world);
    let day = no_offset_day();
    let open = a_hot_day(&world, (0.5, y, 0.5), day, DESERT, 0.0, 0.0);
    world.set_block(4, y as i32 + 3, 4, BLOCK_STONE);
    let roofed = a_hot_day(&world, (4.5, y, 4.5), day, DESERT, 0.0, 0.0);
    // Measured, on a clear day whose noon the season has put two
    // degrees on the warm side: Warm 142 seconds after sunrise
    // (09:47), heatstroke at 204 (11:26), and a player who never
    // moves is dead by the afternoon. Under the roof the same day
    // peaks at 39.1 -- Warm, and unhurt.
    let scorched = open
        .scorching_after_s
        .unwrap_or_else(|| panic!("a whole bare day in the open desert peaked at {}", open.hottest_c));
    let warned = open.warm_after_s.expect("heatstroke with no Warm before it");
    assert!(scorched < 300.0, "heatstroke took {scorched}s of standing in the desert sun");
    assert!(
        scorched - warned > 45.0,
        "Warm at {warned}s and heatstroke at {scorched}s: the warning is not one"
    );
    assert!(open.health_lost > 5.0, "a day stood in the open desert cost {}", open.health_lost);
    assert!(
        roofed.hottest_c < body::SCALDING,
        "a day under a roof in the same desert reached {}",
        roofed.hottest_c
    );
    assert_eq!(roofed.health_lost, 0.0);
}

/// A player's worn set, from the clothing blocks in slot order.
///
/// **`LAYERED` and not `SLOTS`**: this is about what the weather
/// finds, and the fifth slot is a rucksack (`equipment::Slot::Back`),
/// which has no insulation and no shade. Spelled the narrow way round so
/// that the day a sixth *garment* slot appears these arrays fail to
/// compile, which is the reminder wanted, and the day another carried
/// thing appears they do not.
fn dressed_in(
    blocks: [primitive_shared::types::BlockId; primitive_shared::equipment::LAYERED],
) -> primitive_shared::equipment::Worn {
    let mut pieces = [None; primitive_shared::equipment::SLOTS];
    for (piece, block) in pieces.iter_mut().zip(blocks) {
        *piece = primitive_shared::equipment::garment(block);
    }
    primitive_shared::equipment::Worn::total(pieces.into_iter().flatten())
}

fn full_cloth() -> primitive_shared::equipment::Worn {
    use primitive_shared::types::{BLOCK_CLOTH_CAP, BLOCK_CLOTH_TROUSERS, BLOCK_CLOTH_TUNIC, BLOCK_CLOTH_WRAPS};
    dressed_in([BLOCK_CLOTH_CAP, BLOCK_CLOTH_TUNIC, BLOCK_CLOTH_TROUSERS, BLOCK_CLOTH_WRAPS])
}

#[test]
fn the_savanna_noon_is_hot_in_the_open_and_comfortable_in_cloth_or_shade() {
    // What a hot climate in the savanna is in play: not a killer --
    // that is the desert -- but a noon that asks for a shirt or a
    // tree. Measured, on the same clear day as the desert above: bare
    // in the open the skin peaks at 40.8 (Warm, thirsty, unhurt), in
    // cloth at 32.6, under a roof at 30.1. In midsummer the open
    // noon peaks at 44.7, a degree off heatstroke.
    const SAVANNA: (f32, f32) = (0.72, 0.55);
    let world = flat_world();
    let y = ground(&world);
    let day = no_offset_day();
    world.set_block(4, y as i32 + 3, 4, BLOCK_STONE);
    let cloth = full_cloth();
    let open = a_hot_day(&world, (0.5, y, 0.5), day, SAVANNA, 0.0, 0.0);
    let dressed = a_hot_day(&world, (0.5, y, 0.5), day, SAVANNA, cloth.insulation, cloth.shade);
    let shaded = a_hot_day(&world, (4.5, y, 4.5), day, SAVANNA, 0.0, 0.0);
    assert!(
        open.warm_after_s.is_some(),
        "a bare savanna noon in the open never got hot: the skin peaked at {}",
        open.hottest_c
    );
    assert_eq!(open.health_lost, 0.0, "a savanna noon hurt a bare player; that is the desert's job");
    for (what, day) in [("cloth", dressed), ("the shade", shaded)] {
        assert!(
            day.hottest_c <= body::OVERHEATED,
            "a savanna noon in {what} still reached {}",
            day.hottest_c
        );
    }
}

#[test]
fn cloth_carries_a_player_through_a_desert_noon_that_kills_one_in_wool() {
    // The decision the cloth rows exist for, through the sun as well
    // as the air. Measured: full cloth in the open desert peaks at
    // 38.0 and is never hurt; full wool is in heatstroke by about
    // eleven in the morning and dead before the afternoon is out.
    use primitive_shared::types::{BLOCK_WOOL_BOOTS, BLOCK_WOOL_CAP, BLOCK_WOOL_LEGGINGS, BLOCK_WOOL_TUNIC};
    let world = flat_world();
    let y = ground(&world);
    let at = (0.5, y, 0.5);
    let day = no_offset_day();
    let cloth = full_cloth();
    let wool = dressed_in([BLOCK_WOOL_CAP, BLOCK_WOOL_TUNIC, BLOCK_WOOL_LEGGINGS, BLOCK_WOOL_BOOTS]);
    let in_cloth = a_hot_day(&world, at, day, DESERT, cloth.insulation, cloth.shade);
    let in_wool = a_hot_day(&world, at, day, DESERT, wool.insulation, wool.shade);
    assert!(
        in_cloth.hottest_c < body::SCALDING && in_cloth.health_lost == 0.0,
        "a desert day in full cloth peaked at {} and cost {}",
        in_cloth.hottest_c,
        in_cloth.health_lost
    );
    assert!(
        in_wool.scorching_after_s.is_some_and(|s| s < 240.0) && in_wool.health_lost > 5.0,
        "a desert day in full wool: heatstroke at {:?}, cost {}",
        in_wool.scorching_after_s,
        in_wool.health_lost
    );
}

#[test]
fn a_tree_canopy_keeps_the_sun_off_and_is_still_no_roof() {
    let world = flat_world();
    let fires = Fires::new();
    let y = ground(&world);
    let at = (0.5, y, 0.5);
    let noon = no_offset_day() + 0.5;
    let open = in_the_desert(&world, &fires, at, noon, Weather::Clear);
    assert!(open.sun_c > SUN_C * 0.99, "the open desert noon had a sun of {}", open.sun_c);

    world.set_block(0, y as i32 + 4, 0, BLOCK_LEAVES);
    let under = in_the_desert(&world, &fires, at, noon, Weather::Clear);
    assert_eq!(under.sun_c, 0.0, "a tree cast no shade");
    assert!(!under.sheltered, "a tree became a roof");
    assert_eq!(
        under.temperature_c, open.temperature_c,
        "the shade changed the air rather than the sun"
    );
    // ...and what that is worth: a whole day under one tree is hot
    // and harmless.
    let rested = a_hot_day(&world, at, no_offset_day(), DESERT, 0.0, 0.0);
    assert!(rested.hottest_c < body::SCALDING, "a day under a tree reached {}", rested.hottest_c);
    assert_eq!(rested.health_lost, 0.0);
}

#[test]
fn the_sun_counts_only_in_hot_country_by_day_and_under_an_open_sky() {
    assert_eq!(solar_heat_c(18.8, 0.5), 0.0, "the temperate noon had a sun");
    assert!((solar_heat_c(SUN_FROM_C + SUN_RAMP_C, 0.5) - SUN_C).abs() < 1e-3);
    for hour in [0.0, 0.1, 0.2, 0.25, 0.75, 0.8, 0.95] {
        assert!(solar_heat_c(40.0, hour) < 1e-3, "a sun of {} at {hour}", solar_heat_c(40.0, hour));
    }
    let mid_morning = solar_heat_c(40.0, 0.375);
    assert!(mid_morning > 0.5 * SUN_C && mid_morning < SUN_C, "nine in the morning had {mid_morning}");
    assert_eq!(solar_heat_c(f32::NAN, 0.5), 0.0);

    // Rain puts it out, and so does a lake.
    let world = flat_world();
    let fires = Fires::new();
    let y = ground(&world);
    let noon = no_offset_day() + 0.5;
    assert_eq!(in_the_desert(&world, &fires, (0.5, y, 0.5), noon, Weather::Rain).sun_c, 0.0);
    world.set_block(2, y as i32, 2, BLOCK_WATER);
    assert_eq!(in_the_desert(&world, &fires, (2.5, y, 2.5), noon, Weather::Clear).sun_c, 0.0);
    // The starting meadow in midsummer has a little of it; what that
    // does to a body is `a_temperate_day_is_still_comfortable_in_nothing_but_skin`.
    let meadow = sample(&world, &fires, (0.5, y, 0.5), midsummer() + 0.5, Weather::Clear);
    assert!(meadow.sun_c < 8.0, "a midsummer meadow noon had a sun of {}", meadow.sun_c);
}

#[test]
fn night_in_the_desert_still_cools_a_body_off() {
    // The other half of the diurnal range: the sun is gone, the air
    // falls a long way, and a body that spent the noon burning is
    // heading back into comfort by dawn. Not *cold* in the hottest
    // tenth of the map, and that is measured rather than wished --
    // a dry desert at warmth 0.9 bottoms out near twenty before dawn,
    // which bare skin lifts to neutral. The cooler deserts are cold
    // at night; this one is only not hot.
    let world = flat_world();
    let fires = Fires::new();
    let y = ground(&world);
    let at = (0.5, y, 0.5);
    let day = no_offset_day();
    let noon = in_the_desert(&world, &fires, at, day + 0.5, Weather::Clear);
    let before_dawn = in_the_desert(&world, &fires, at, day + 1.2, Weather::Clear);
    assert_eq!(before_dawn.sun_c, 0.0);
    assert!(
        before_dawn.temperature_c < noon.temperature_c - 15.0,
        "the desert went from {} at noon to only {} before dawn",
        noon.temperature_c,
        before_dawn.temperature_c
    );
    let heading = body::felt_under_sky(before_dawn.exposure(), 0.0, 0.0, 0.0);
    assert!(heading <= body::COMFORT_HIGH, "a desert dawn heads bare skin for {heading}");
}

#[test]
fn a_wet_player_dries_faster_in_the_desert_sun_than_in_the_meadow() {
    let world = flat_world();
    let fires = Fires::new();
    let y = ground(&world);
    let at = (0.5, y, 0.5);
    let noon = no_offset_day() + 0.5;
    let meadow = sample(&world, &fires, at, noon, Weather::Clear);
    let desert = in_the_desert(&world, &fires, at, noon, Weather::Clear);
    assert_eq!(
        meadow.drying_per_second, DRYING_PER_SECOND,
        "a temperate noon changed how fast a player dries"
    );
    assert!(
        desert.drying_per_second > meadow.drying_per_second * 1.5,
        "the desert sun dries at {} against the meadow's {}",
        desert.drying_per_second,
        meadow.drying_per_second
    );
    // ...and never faster than the cap: a soaking is the minute after
    // a dip, not nothing.
    assert!(desert.drying_per_second <= DRYING_PER_SECOND * (1.0 + HEAT_DRYING) + 1e-6);
    let seconds_to_dry = |a: Ambient| {
        let mut wet = 1.0;
        let mut seconds = 0;
        while wet > 0.0 {
            wet = a.step_wetness(wet, 1.0);
            seconds += 1;
        }
        seconds
    };
    assert!(seconds_to_dry(desert) < seconds_to_dry(meadow));
}

#[test]
fn a_lean_to_keeps_the_rain_off_and_half_the_night_out() {
    use primitive_shared::types::{bed_half_of, Facing, BLOCK_LEAN_TO};
    let world = flat_world();
    let fires = Fires::new();
    let y = ground(&world);
    let night = midwinter();
    let open = sample(&world, &fires, (0.5, y + 0.125, 0.5), night, Weather::Rain);
    assert!(open.getting_wet && open.rained_on);
    world.set_block(0, y as i32, 0, bed_half_of(BLOCK_LEAN_TO, Facing::South, false));
    let inside = sample(&world, &fires, (0.5, y + 0.125, 0.5), night, Weather::Rain);
    assert!(inside.sheltered, "the leaves were not a roof");
    assert!(!inside.getting_wet && !inside.rained_on, "it rained into a lean-to");
    assert!(inside.temperature_c > open.temperature_c + 2.0, "a lean-to was no warmer than the open: {} vs {}", inside.temperature_c, open.temperature_c);
    // ...and it is a lean-to, not a house: standing beside it is the rain.
    let beside = sample(&world, &fires, (2.5, y, 0.5), night, Weather::Rain);
    assert!(beside.rained_on, "the lean-to sheltered the cell next to it");
}

#[test]
fn a_ford_wets_the_legs_and_a_swim_wets_the_body() {
    let wading = Ambient { in_water: true, getting_wet: true, ..Ambient::default() };
    let swimming = Ambient { swimming: true, ..wading };
    let (mut legs, mut body) = (0.0, 0.0);
    for _ in 0..20 {
        legs = wading.step_wetness(legs, 1.0);
        body = swimming.step_wetness(body, 1.0);
    }
    assert_eq!(legs, WADING_WETNESS, "a minute in a ford soaked a body through");
    assert_eq!(body, 1.0);
    // A body already soaked is not dried by standing in a river.
    assert_eq!(wading.step_wetness(0.9, 1.0), 0.9);
}

#[test]
fn a_coat_that_sheds_the_rain_keeps_its_wearer_drier_and_one_that_does_not_does_not() {
    let rain = Ambient { getting_wet: true, rained_on: true, ..Ambient::default() };
    let wool = primitive_shared::equipment::garment(primitive_shared::types::BLOCK_WOOL_TUNIC).unwrap().shed_rain;
    let leather = primitive_shared::equipment::garment(primitive_shared::types::BLOCK_LEATHER_TUNIC).unwrap().shed_rain;
    let after = |shed| (0..10).fold(0.0, |w, _| rain.step_wetness_dressed(w, 1.0, shed));
    assert!(after(leather) < after(wool), "leather let the rain in as fast as wool");
    assert!(after(wool) < after(0.0) + 1e-6);
    assert_eq!(after(1.0), 0.0, "a coat that sheds everything let rain in");
    // ...and no coat keeps a river out.
    let swim = Ambient { in_water: true, swimming: true, getting_wet: true, ..Ambient::default() };
    assert_eq!(swim.step_wetness_dressed(0.0, 1.0, 1.0), swim.step_wetness(0.0, 1.0));
}

/// The generator's climate field for a column whose midwinter noon is about
/// `air_c`, on the test world's latitude: the season's trough and the
/// field's own span, nothing else (no night at noon, no sea).
fn climate_for_noon_in_midwinter(air_c: f32) -> (f32, f32) {
    let season = season::ambient_offset_c(midwinter() + 0.5) * season::seasonal_swing(Some(45.0));
    ((air_c - season - COLDEST_C) / (HOTTEST_C - COLDEST_C), 0.5)
}

/// Seconds of `ambient` until a body that came out dry is `wet`, or `None`
/// within `seconds`.
fn seconds_to_wet(ambient: Ambient, wet: f32, seconds: u32) -> Option<u32> {
    let mut wetness = 0.0;
    for second in 1..=seconds {
        wetness = ambient.step_wetness_dressed(wetness, 1.0, 0.0);
        if wetness >= wet {
            return Some(second);
        }
    }
    None
}

/// **Dry snow at eight below barely wets anybody** -- "снегопад мочит как
/// дождь": a hungry player in the owner's world was downed by the cold a
/// minute or so into a snowfall, because the snow soaked them through in five
/// seconds as rain does and a soaked coat keeps nothing out. Falling snow at
/// a hard frost lands on a coat and is brushed off it; three minutes in it
/// leaves the coat dry, and the air no colder than the frost already is.
#[test]
fn dry_snow_at_eight_below_does_not_soak_a_player_who_stands_in_it_for_three_minutes() {
    let world = flat_world();
    let fires = Fires::new();
    let at = (0.5, ground(&world), 0.5);
    let climate = climate_for_noon_in_midwinter(-8.0);
    let noon = midwinter() + 0.5;
    let under = |weather| Ambient::of_in(&world, &fires, at, noon, weather, None, |_, _, _| climate).0;
    let snowing = under(Weather::Rain);
    let dry = under(Weather::Clear);
    assert!(
        season::falls_as_snow_with_swing(climate.0, noon, season::seasonal_swing(Some(45.0))),
        "the column chosen is not under snow"
    );
    assert!((-10.0..-6.0).contains(&dry.temperature_c), "the frost chosen is {} degrees", dry.temperature_c);
    assert!(snowing.rained_on, "the snow did not reach a player under an open sky");
    let mut wetness = 0.0;
    for _ in 0..180 {
        wetness = snowing.step_wetness_dressed(wetness, 1.0, 0.0);
    }
    assert!(wetness < 0.25, "three minutes of dry snow at {} degrees left a player {wetness:.2} wet", dry.temperature_c);
    assert!(
        snowing.temperature_c > dry.temperature_c - 1.0,
        "dry snow chilled the air like rain: {} under it, {} in the dry",
        snowing.temperature_c,
        dry.temperature_c
    );
    // ...and rain over the same ground in a mild month soaks them as it did.
    let rain = Ambient::of_in(&world, &fires, at, noon, Weather::Rain, None, |_, _, _| (0.6, 0.5)).0;
    assert!(seconds_to_wet(rain, 0.9, 30).is_some(), "rain no longer soaks anybody");
}

/// **Snow that melts on a body wets it**: by a fire in a snowfall, where the
/// air the player stands in is above freezing, the flakes land as water.
/// Slower than rain -- a wet snowflake is less water than a raindrop on the
/// same coat -- and it does soak.
#[test]
fn wet_snow_by_a_fire_soaks_a_player_but_slower_than_rain() {
    let world = flat_world();
    let y = ground(&world);
    let mut fires = Fires::new();
    let cell = (0, y as i32, 0);
    world.set_block(cell.0, cell.1, cell.2, BLOCK_CAMPFIRE_LIT);
    fires.light(cell);
    let climate = climate_for_noon_in_midwinter(-3.0);
    let noon = midwinter() + 0.5;
    // Out from the fire until the air by it is a degree or two over freezing.
    let by_the_fire = (0..60)
        .map(|step| (0.5, y, 1.0 + step as f32 * 0.075))
        .map(|at| Ambient::of_in(&world, &fires, at, noon, Weather::Rain, None, |_, _, _| climate).0)
        .find(|a| (0.5..2.5).contains(&a.temperature_c))
        .expect("nowhere by the fire is the air just above freezing");
    assert!(by_the_fire.rained_on, "the snow did not reach a player by an open fire");
    let rain = Ambient { temperature_c: by_the_fire.temperature_c, ..Ambient::of_in(&world, &fires, (0.5, y, 4.0), noon, Weather::Rain, None, |_, _, _| (0.6, 0.5)).0 };
    let snow = seconds_to_wet(by_the_fire, 0.8, 600);
    let rain = seconds_to_wet(rain, 0.8, 600);
    println!("[wet snow] at {:.1} degrees by a fire: soaked in {snow:?} s; rain: {rain:?} s", by_the_fire.temperature_c);
    let (Some(snow), Some(rain)) = (snow, rain) else {
        panic!("wet snow {snow:?} s, rain {rain:?} s: one of them never soaked anybody");
    };
    assert!(snow > rain, "wet snow soaked a player in {snow} s, as fast as rain ({rain} s)");
    assert!(snow <= 180, "wet snow took {snow} s to soak anybody: it is not wetting");
}

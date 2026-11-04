//! The planet's date line, played: a walk, a ride and a throw over it, and
//! two players either side of it. See `primitive_shared::wrap` and
//! `worldgen::planet`.
//!
//! **On the small planet**, a lap of sixty-five kilometres, because the date
//! line is what is being played and every size has one: the arithmetic that
//! closes a lap is the same arithmetic whatever its length, and the small
//! planet keeps every coordinate in this file inside what an `f32` -- the
//! scenario harness's `stand_at` -- holds to the block.

use super::*;
use primitive_shared::protocol::EntityKind;
use primitive_shared::wrap::Row;
use primitive_shared::types as t;
use primitive_shared::worldgen::{Edition, PlanetSize, Preset, Scale, WorldGen, Zone};

const SEED: u32 = 4242;

/// A new planet world, made the way one is made now: in the newest edition.
fn planet_settings() -> primitive_server::settings::ServerSettings {
    planet_settings_in(None)
}

/// **The cylinder**, which every planet world made before the globe still
/// is, and which those worlds' players still walk over the date line of.
/// The date-line scenarios here are pinned to it rather than left to the
/// newest edition: when the globe became the newest (step 6 of
/// `docs/world/sphere_plan.md`) they would otherwise all have moved to it,
/// and the cylinder's line -- one lap for every row -- would have been
/// played by nothing, while its worlds are on players' disks. The globe's
/// line is played by the same bodies in `globe_tests`.
fn cylinder_settings() -> primitive_server::settings::ServerSettings {
    planet_settings_in(Some(Edition::Catchments))
}

/// `planet_settings`, a new world drawn in `edition` (`globe_tests`).
pub(super) fn planet_settings_in(edition: Option<Edition>) -> primitive_server::settings::ServerSettings {
    primitive_server::settings::ServerSettings {
        world_edition: edition,
        world_seed: SEED,
        world_preset: Preset::Normal,
        world_zone: Zone::Temperate,
        world_scale: Scale::Planet,
        world_planet: PlanetSize::Small,
        ..scenario_settings()
    }
}

pub(super) fn no_corrections(s: &Scenario) {
    assert!(s.corrections.is_empty(), "the server corrected the player: {:#?}", s.corrections);
}

/// Where the date line is in the world's own x, approached from the west:
/// the east end of the server's range, one past its last column.
pub(super) struct Line {
    pub(super) gen: WorldGen,
    pub(super) wrap: primitive_shared::wrap::Wrap,
    pub(super) east: i32,
    pub(super) z: i32,
    /// The height of a walkway laid over the line: a block over the highest
    /// ground within `REACH` of it on the row, so nothing on either side is
    /// in the way.
    pub(super) floor: i32,
}

/// How far either side of the line the scenarios walk.
const REACH: i32 = 40;

impl Line {
    /// The line on row nought of the cylinder (`cylinder_settings`).
    fn find() -> Line {
        Line::find_in(Edition::Catchments, 0)
    }

    /// The line on the row of world z `z` of a world drawn in `edition`.
    pub(super) fn find_in(edition: Edition, z: i32) -> Line {
        // Cut as the server cuts a world made now: a scenario's server has
        // no folder and nothing saved (`world::laid_planet`).
        let gen = WorldGen::laid_new_in(edition, SEED, Preset::Normal, Zone::Temperate, Scale::Planet, PlanetSize::Small, None);
        let wrap = gen.wrap();
        let row = Row::of_block(z);
        // The row's own ring: the equator's lap on a cylinder, the row's
        // parallel on a globe (`Wrap::ring`).
        let lap = wrap.ring(row).expect("a planet");
        // The range is [west, west + lap): the line is its east end.
        let east = wrap.west(row) + lap;
        let floor = (east - REACH - 8..east + REACH + 8)
            .map(|x| gen.height_at(wrap.wrap_block(x, row), z).max(primitive_shared::worldgen::SEA_LEVEL))
            .max()
            .expect("columns")
            + 2;
        Line { gen, wrap, east, z, floor }
    }

    /// A walkway of stone over the line on the row, `half` either side of
    /// it, with the air over it cleared for a rider. Leaves the player
    /// standing on its east end.
    ///
    /// **Laid a stretch at a time, walking out along it.** `Scenario::fill`
    /// waits until the client has every block it set, and the harness's
    /// client loads three chunks round itself: eighty blocks laid from one
    /// end were blocks in chunks it would never be sent, and the scenario
    /// went red at the first one past its reach -- which, laid from the
    /// west, was the first one over the line, and looked for an hour like
    /// the line's fault. Twenty-four blocks from the feet is never more
    /// than two chunks east.
    pub(super) fn lay_walkway(&self, s: &mut Scenario, half: i32) {
        const STRETCH: i32 = 24;
        let (mut west, east) = (self.east - REACH, self.east + REACH);
        // Down to the ground under the first stretch: the walkway is a
        // block over everything, so this is a short fall onto the country.
        s.stand_at(self.feet(f64::from(west + STRETCH / 2) + 0.5));
        while west <= east {
            let end = (west + STRETCH - 1).min(east);
            s.fill((west, self.floor, self.z - half), (end, self.floor, self.z + half), t::BLOCK_COBBLESTONE);
            s.fill((west, self.floor + 1, self.z - half), (end, self.floor + 4, self.z + half), t::BLOCK_AIR);
            s.stand_at(self.feet(f64::from(end) + 0.5));
            west = end + 1;
        }
    }

    pub(super) fn feet(&self, x: f64) -> (f64, f64, f64) {
        (x, f64::from(self.floor) + 1.0, f64::from(self.z) + 0.5)
    }
}

/// **A walk over the date line is a walk.** A player walks east off the end
/// of the server's range and on into the west end of it: the server never
/// corrects them, their own x keeps growing as they walk (the client keeps
/// it as it walked), the chunks on both sides are loaded, and every block
/// the client has on either side is the block the server has at the same
/// place.
///
/// **And what crosses with them crosses**: a stack thrown over the line
/// lies on the far side, in the server's range and a stride from the
/// thrower on the ground; a horse ridden over it is ridden over it, the
/// server's horse beside the client's.
#[test]
fn a_walk_a_throw_and_a_ride_over_the_date_line_are_never_corrected() {
    over_the_line(Line::find(), cylinder_settings());
}

/// The walk, the throw and the ride of `a_walk_a_throw_and_a_ride_over_the_
/// date_line_are_never_corrected`, at `line` of a world made with
/// `settings`: the cylinder's above, a globe's in `globe_tests`.
pub(super) fn over_the_line(line: Line, settings: primitive_server::settings::ServerSettings) {
    let mut s = Scenario::with(settings);
    assert!(s.net.wrap.is_planet(), "the client was never told it is on a planet");
    assert_eq!(s.net.wrap, line.wrap, "the client's date line is not the server's");
    line.lay_walkway(&mut s, 2);
    s.stand_at(line.feet(f64::from(line.east - 20) + 0.5));

    // ---- on foot ----
    s.face(0.0);
    s.hold(Action::Forward);
    let over = s.until(25.0, |s| s.feet().x > f64::from(line.east + 20));
    s.release_all();
    s.seconds(0.5);
    assert!(over, "never got over the line: at {:?}", s.feet());
    no_corrections(&s);
    let feet = s.feet();
    assert!(feet.x > f64::from(line.east), "the client's x jumped back a lap at the line: {feet:?}");
    let server = s.server().position_named("scenario").expect("the server has the player");
    assert_eq!(server.0, line.wrap.wrap(server.0, Row::of(server.2)), "the server kept an x outside its range");
    assert!(
        (line.wrap.near(server.0, Row::of(server.2), feet.x) - feet.x).abs() < 1.5,
        "the server has the player at {server:?}, a lap from where the client stands at {feet:?}"
    );
    // The chunks either side of the line are loaded, and they are the
    // server's chunks: two either side, which is what the harness's three
    // chunks of reach promise from twenty blocks over.
    for x in [line.east - 24, line.east - 1, line.east, line.east + 24] {
        assert!(s.chunks.is_loaded(ChunkPos::from_world(x, line.z)), "the chunk at {x} is not loaded");
    }
    for x in line.east - 24..line.east + 24 {
        for y in (primitive_shared::worldgen::SEA_LEVEL - 20)..(line.floor + 6) {
            let z = line.z + 4;
            assert_eq!(
                s.block((x, y, z)),
                s.server().block_at(line.wrap.wrap_block(x, Row::of_block(z)), y, z),
                "the client's block at {x},{y},{z} is not the server's"
            );
        }
    }

    // ---- a throw ----
    // Back to half a stride west of the line, facing over it, and a stack
    // let go. **Half, not a whole one**: let go from a stride off, the stack
    // came down short of the line and used to get over it on the hop it went
    // on with after landing, which is gone (`landing::landing`) -- a lob
    // carries a block and a half and stops where it comes down.
    s.stand_at(line.feet(f64::from(line.east - 1) + 0.5));
    s.face(0.0);
    s.give(t::BLOCK_COBBLESTONE, 4);
    s.select(t::BLOCK_COBBLESTONE);
    s.send(ClientMessage::DropSlot { slot: s.input.hotbar_slot as u8, whole_stack: true });
    let landed = s.until(5.0, |s| {
        s.server().items_of(t::BLOCK_COBBLESTONE).iter().any(|at| at.0 < f64::from(line.east - 40))
    });
    let items = s.server().items_of(t::BLOCK_COBBLESTONE);
    assert!(landed, "the stack never landed over the line in the server's range: {items:?}");
    let seen = s.until(3.0, |s| {
        s.entities.values().any(|e| matches!(e.kind, EntityKind::Item { .. }) && e.x > f64::from(line.east) && e.x < f64::from(line.east + 12))
    });
    assert!(seen, "the client does not see the stack over the line beside it");

    // ---- a ride ----
    s.stand_at(line.feet(f64::from(line.east - 24) + 0.5));
    let horse = saddled_horse(&mut s, line.east - 22, line.z, line.floor);
    s.send(ClientMessage::Mount { horse });
    let on = s.until(3.0, |s| s.horseback.as_ref().is_some_and(|h| h.horse == horse));
    assert!(on, "never got on the horse");
    s.face(0.0);
    s.seconds(0.3);
    s.hold(Action::Forward);
    let rode_over = s.until(20.0, |s| s.horseback.as_ref().is_some_and(|h| h.feet().x > f64::from(line.east + 12)));
    s.release_all();
    s.seconds(1.5);
    assert!(
        rode_over,
        "the horse never crossed: rider at {:?} on {:?}, server horse at {:?}, corrections {:?}, said {:?}",
        s.feet(),
        s.horseback.as_ref().map(|h| h.feet()),
        s.server().animal_position(horse),
        s.corrections,
        s.heard
            .iter()
            .filter(|m| matches!(m, ServerMessage::Chat { .. } | ServerMessage::Error(_) | ServerMessage::Notice { .. } | ServerMessage::Mounted { .. }))
            .collect::<Vec<_>>()
    );
    no_corrections(&s);
    let server = s.server().animal_position(horse).expect("the horse is gone");
    let client = s.horseback.as_ref().expect("fell off").feet();
    let row = Row::of(server.2);
    assert_eq!(f64::from(server.0), line.wrap.wrap(f64::from(server.0), row), "the server's horse is outside its range");
    let apart = (line.wrap.near(f64::from(server.0), row, client.x) - client.x).hypot(client.z - f64::from(server.2));
    assert!(apart < 1.5, "the client's horse stopped {apart:.2} blocks from the server's over the line");
}

/// A broken, saddled horse on the walkway at `x`, facing east.
fn saddled_horse(s: &mut Scenario, x: i32, z: i32, floor: i32) -> primitive_shared::protocol::EntityId {
    use primitive_shared::husbandry::Keeping;
    let at = (x as f32 + 0.5, (floor + 1) as f32, z as f32 + 0.5);
    let horse = s.server().spawn_animal(primitive_shared::animals::Species::Horse, at).expect("no room for a horse");
    let keep = Keeping { trust: 1.0, tame: true, home: Some(at), hunger: 0.0, well_fed: 1.0, ..Keeping::wild() };
    let gear = primitive_shared::horse::Gear { saddle: true, bags: None, rides: 0 };
    s.server().keep_animal(horse, keep, Some(gear));
    s.server().face_animal(horse, 0.0);
    let seen = s.until(3.0, |s| s.entities.contains_key(&horse));
    assert!(seen, "the horse never reached the client");
    horse
}

/// **Two players either side of the date line see each other and the same
/// ground.** One stands a few blocks west of the line, the other a few
/// blocks east of it -- at the two ends of the server's range, a lap apart
/// in the numbers -- and each has the other in sight a dozen blocks off. A
/// block one of them sets down over the line is the block the other sees at
/// their own feet, and every column between them is the same column to
/// both.
#[test]
fn two_players_either_side_of_the_date_line_see_each_other_and_the_same_ground() {
    either_side_of_the_line(Line::find(), cylinder_settings());
}

/// The two players of `two_players_either_side_of_the_date_line_see_each_
/// other_and_the_same_ground`, at `line` of a world made with `settings`:
/// the cylinder's above, a globe's in `globe_tests`.
pub(super) fn either_side_of_the_line(line: Line, settings: primitive_server::settings::ServerSettings) {
    let mut west = Scenario::with(settings);
    let mut east = west.join("east");
    line.lay_walkway(&mut west, 2);
    // `west` stands at the east end of the range, looking east over the
    // line; `east` stands over it, at the west end of the range.
    west.stand_at(line.feet(f64::from(line.east - 6) + 0.5));
    let over = line.wrap.wrap(f64::from(line.east + 6) + 0.5, Row::of_block(line.z));
    east.stand_at(line.feet(over));
    let see = west.until_both(&mut east, 10.0, |w, e| {
        let near = |s: &Scenario| s.remote.iter_positions().any(|p| (p - s.feet()).length() < 16.0);
        near(w) && near(e)
    });
    assert!(see, "the two never saw each other: west at {:?} sees {:?}, east at {:?} sees {:?}",
        west.feet(),
        west.remote.iter_positions().collect::<Vec<_>>(),
        east.feet(),
        east.remote.iter_positions().collect::<Vec<_>>());
    // The same ground: what each has at every column of the walk between
    // them is what the other has at the same place.
    for x in line.east - 10..line.east + 10 {
        for y in line.floor - 4..line.floor + 3 {
            let theirs = line.wrap.near_block(x, Row::of_block(line.z + 1), east.feet().x.floor() as i32);
            assert_eq!(west.block((x, y, line.z + 1)), east.block((theirs, y, line.z + 1)), "the two see {x},{y} differently");
        }
    }
    // A block set down over the line by the one is the other's block.
    let cell = (line.east + 2, line.floor + 1, line.z);
    west.build(&[(cell, t::BLOCK_PLANKS)]);
    let at_east = (line.wrap.near_block(cell.0, Row::of_block(cell.2), east.feet().x.floor() as i32), cell.1, cell.2);
    let told = east.until(5.0, |s| s.block(at_east) == Some(t::BLOCK_PLANKS));
    assert!(told, "the other side of the line never saw the block: it has {:?}", east.block(at_east));
    no_corrections(&west);
    no_corrections(&east);
}

/// **The landing, played**: the planet looked at from orbit through the
/// menu's own globe, a tap on land in the tropics -- far from the temperate
/// country the world's zone would have landed it in -- and the world made
/// from that answer, with two players. Both wake up round the mark, on dry
/// ground, see each other, and are never corrected.
///
/// The tap goes through `Orbit::tap`, the same hit test a finger and a
/// mouse reach, against the globe drawn turned to face the place; so a
/// globe whose picking had drifted from its drawing lands the world
/// somewhere the player never pointed.
#[test]
fn a_world_landed_from_orbit_wakes_both_players_where_the_mark_was() {
    use crate::ui::orbit::{Orbit, View, COLUMNS, ROWS};
    let gen = WorldGen::with_planet(SEED, Preset::Normal, Zone::Temperate, Scale::Planet, PlanetSize::Small);
    let map = gen.planet_overview(COLUMNS, ROWS).expect("a planet");
    // A tropical cell well inland, so the overview's coarse coast is not
    // what is being tested.
    let inland = |c: &primitive_shared::worldgen::PlanetCell| {
        let (row, column) = (((90.0 - c.latitude) / 180.0 * ROWS as f32) as usize, ((c.longitude + 180.0) / 360.0 * COLUMNS as f32) as usize);
        (-2i32..=2).all(|dy| {
            (-2i32..=2).all(|dx| {
                let r = (row as i32 + dy).clamp(0, ROWS as i32 - 1) as usize;
                let k = (column as i32 + dx).rem_euclid(COLUMNS as i32) as usize;
                map.at(k, r).land
            })
        })
    };
    let target = *map
        .cells
        .iter()
        .find(|c| c.latitude.abs() < 20.0 && inland(c))
        .expect("the planet has land in the tropics");
    let mut orbit = Orbit::from_map(0, SEED, PlanetSize::Small, &map);
    orbit.area = crate::ui::widgets::Rect::new(-1.0, -1.0, 1.0, 1.0);
    orbit.view = View { longitude: target.longitude, latitude: target.latitude, zoom: 1.0 };
    orbit.tap((0.0, 0.0));
    let (latitude, longitude) = orbit.picked.expect("a tap in the middle of the globe picks");
    assert!(
        orbit.cell_at(latitude, longitude).is_some_and(|c| c.land),
        "the tap at the middle of a globe turned to land picked the sea at {latitude},{longitude}"
    );
    let settings = primitive_server::settings::ServerSettings {
        world_landing: Some((f64::from(latitude), f64::from(longitude))),
        ..planet_settings()
    };
    let mut first = Scenario::with(settings);
    let mut second = first.join("second");
    // Cut as the server cuts a world made now (`WorldGen::laid_new`).
    let landed = WorldGen::laid_new(
        SEED,
        Preset::Normal,
        Zone::Temperate,
        Scale::Planet,
        PlanetSize::Small,
        Some((f64::from(latitude), f64::from(longitude))),
    );
    for (who, s) in [("first", &first), ("second", &second)] {
        let feet = s.feet();
        let (lat, lon) = landed.coordinates_of(feet.x.floor() as i32, feet.z.floor() as i32).expect("a planet");
        let off = primitive_shared::placenames::arc_degrees((lat as f32, lon as f32), (latitude, longitude));
        // A small planet's degree is 182 blocks; the spawn search walks up
        // to three thousand looking for gentle ground.
        assert!(off < 8.0, "{who} woke at {lat:.1},{lon:.1}, {off:.1} degrees from the mark at {latitude:.1},{longitude:.1}");
        assert!(lat.abs() < 30.0, "{who} woke at {lat:.1} north: the zone's temperate landing, not the mark");
        let under = s.block(cell_of(feet - DVec3::new(0.0, 0.5, 0.0)));
        assert!(
            under.is_some_and(|b| b != t::BLOCK_AIR && !t::is_liquid(b)),
            "{who} stands on {under:?}"
        );
    }
    let see = first.until_both(&mut second, 10.0, |a, b| a.remote.iter_positions().count() > 0 && b.remote.iter_positions().count() > 0);
    assert!(see, "the two players never saw each other");
    // What the first player wakes up to, through the real renderer, when
    // `PRIMITIVE_SCENARIO_SHOTS` asks.
    first.shot("landed-from-orbit");
    no_corrections(&first);
    no_corrections(&second);
}

/// **What a new player wakes up to**, landed from orbit at the equator, in
/// the dry belt, in the temperate west and east, in the north, at the pole
/// (which comes down off the ice, `landed_near`) and on the date line, on a
/// planet of each middle size: four directions from the spawn through the
/// real renderer. A diagnostic, not a check:
///
/// ```text
/// PRIMITIVE_SCENARIO_SHOTS=<absolute dir> cargo test -p primitive_client --lib scenario::planet_tests::pictures_of_where_new_worlds_wake_their_player -- --ignored
/// ```
#[test]
#[ignore = "pictures"]
fn pictures_of_where_new_worlds_wake_their_player() {
    let landings: [(&str, PlanetSize, (f64, f64)); 7] = [
        ("equator", PlanetSize::Medium, (0.0, 20.0)),
        ("dry_belt", PlanetSize::Medium, (24.0, -40.0)),
        ("temperate_west", PlanetSize::Large, (48.0, -100.0)),
        ("temperate_east", PlanetSize::Earth, (48.0, 120.0)),
        ("north", PlanetSize::Large, (63.0, 30.0)),
        ("pole", PlanetSize::Earth, (85.0, 0.0)),
        ("date_line", PlanetSize::Medium, (-30.0, -179.95)),
    ];
    for (name, size, landing) in landings {
        let settings = primitive_server::settings::ServerSettings {
            world_landing: Some(landing),
            world_planet: size,
            ..planet_settings()
        };
        let mut s = Scenario::with(settings);
        s.seconds(2.0);
        let feet = s.feet();
        for i in 0..4 {
            let yaw = i as f32 * std::f32::consts::FRAC_PI_2;
            s.face(yaw);
            s.camera.pitch = -0.12;
            s.frames(2);
            s.camera.pitch = -0.12;
            s.shot(&format!("worldgen/{name}_{:?}_{i}", size));
        }
        let under = s.block(cell_of(feet - DVec3::new(0.0, 0.5, 0.0)));
        println!("{name} {size:?} {landing:?}: feet {feet:?} on {:?}", under.map(t::block_name));
    }
}

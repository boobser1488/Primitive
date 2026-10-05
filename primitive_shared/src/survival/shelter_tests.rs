use super::*;
use crate::types::{
    BLOCK_AIR, BLOCK_LOG, BLOCK_PLANKS, BLOCK_STONE, BLOCK_THATCH_SLAB,
};
use std::collections::HashMap;

/// A hut on a stone floor at y 0: inside is x and z 0..=3, air at y 1..=3,
/// walls of `wall` round it and a roof of `roof` at y 4, and a doorway,
/// if asked for, in the east wall at (4, 1..=2, 1). Everything else in
/// a sixteen-cell square is air, and past it nothing is loaded.
fn hut(wall: BlockId, roof: BlockId, door_east: bool) -> HashMap<(i32, i32, i32), BlockId> {
    let mut cells = HashMap::new();
    for x in -6..=10 {
        for z in -6..=10 {
            for y in 0..=12 {
                cells.insert((x, y, z), if y == 0 { BLOCK_STONE } else { BLOCK_AIR });
            }
        }
    }
    for x in -1..=4 {
        for z in -1..=4 {
            cells.insert((x, 4, z), roof);
            if x == -1 || x == 4 || z == -1 || z == 4 {
                for y in 1..=3 {
                    cells.insert((x, y, z), wall);
                }
            }
        }
    }
    if door_east {
        cells.insert((4, 1, 1), BLOCK_AIR);
        cells.insert((4, 2, 1), BLOCK_AIR);
    }
    cells
}

fn room(cells: &HashMap<(i32, i32, i32), BlockId>) -> Room {
    survey(|x, y, z| cells.get(&(x, y, z)).copied(), (1, 1, 1)).expect("the hut is not a room")
}

/// Wind blowing toward +x (from the west) at full strength, and the
/// other way.
fn east_wind(strength: f32) -> Wind {
    Wind { toward: 0.0, strength }
}
fn west_wind(strength: f32) -> Wind {
    Wind { toward: std::f32::consts::PI, strength }
}

#[test]
fn a_shut_hut_is_a_room_with_no_draught_whatever_the_wind() {
    let shut = room(&hut(BLOCK_STONE, BLOCK_STONE, false));
    assert!(shut.is_enclosed());
    assert!(shut.side.is_empty() && shut.roof == 0);
    assert_eq!(shut.draught(west_wind(1.0)), 0.0);
    assert_eq!(shut.heat_kept(west_wind(1.0)), 1.0);
}

#[test]
fn a_doorway_into_the_wind_is_a_draught_and_the_same_doorway_in_the_lee_is_not() {
    let open = room(&hut(BLOCK_LOG, BLOCK_LOG, true));
    assert!(open.is_enclosed(), "a doorway unmade the room");
    assert_eq!(open.side.len(), 2, "a doorway two high is two open faces");
    // The door is in the east wall. A wind from the east blows into it.
    let into = open.draught(west_wind(1.0));
    let lee = open.draught(east_wind(1.0));
    assert!(into > 0.5, "a storm into the doorway was a draught of {into}");
    assert!(lee < into / 3.0, "the lee doorway ({lee}) was nearly as draughty as the windward one ({into})");
    assert_eq!(open.draught(Wind::CALM), 0.0, "still air made a draught");
    assert!(open.evens_out(west_wind(1.0)) < open.evens_out(east_wind(1.0)));
    assert!(open.heat_kept(west_wind(1.0)) < open.heat_kept(east_wind(1.0)));
}

#[test]
fn a_smoke_hole_lets_out_some_of_the_heat_and_less_of_it_than_the_smoke() {
    let mut cells = hut(BLOCK_STONE, BLOCK_STONE, false);
    cells.insert((1, 4, 1), BLOCK_AIR);
    let holed = room(&cells);
    assert!(holed.is_enclosed(), "a smoke hole unmade the room");
    assert_eq!(holed.roof, 1);
    assert!(holed.side.is_empty(), "the shaft under a smoke hole read as {} gaps in the walls", holed.side.len());
    assert_eq!(holed.draught(west_wind(1.0)), 0.0, "a smoke hole made a draught");
    let heat = holed.heat_kept(Wind::CALM);
    let smoke = crate::wildfire::smoke_kept(0, 1);
    assert!(heat < 1.0, "a hole in the roof kept all the heat");
    assert!(heat > smoke, "the hole let out as much heat ({heat}) as smoke ({smoke}): nobody would cut one");
}

#[test]
fn thatch_keeps_the_night_out_and_stone_keeps_the_fire_in() {
    let thatch = material(BLOCK_THATCH_SLAB);
    let stone = material(BLOCK_STONE);
    let planks = material(BLOCK_PLANKS);
    let earth = material(BLOCK_DIRT);
    let snow = material(BLOCK_SNOW);
    assert!(thatch.keeps_out > stone.keeps_out, "stone kept the night out better than thatch");
    assert!(stone.holds_days > thatch.holds_days * 3.0, "stone held a fire no longer than thatch");
    assert!(planks.keeps_out < material(BLOCK_LOG).keeps_out, "boards were as warm as logs");
    assert!(earth.keeps_out >= thatch.keeps_out && earth.holds_days >= stone.holds_days, "earth was not the best of both");
    assert!(snow.keeps_out > stone.keeps_out && snow.holds_days < stone.holds_days, "an igloo was not warm and quick to cool");

    let log_room = room(&hut(BLOCK_LOG, BLOCK_LOG, false));
    let board_room = room(&hut(BLOCK_PLANKS, BLOCK_PLANKS, false));
    assert!(log_room.evens_out(Wind::CALM) > board_room.evens_out(Wind::CALM));
    assert!(log_room.evens_out(Wind::CALM) <= BEST_EVENS_OUT);
    assert!(board_room.evens_out(Wind::CALM) > ROOF_ALONE, "four walls of boards were worth no more than a roof");
}

/// A wall laid to the top, dried: what a hut of it is walled with.
fn finished(held: BlockId, start: BlockId) -> BlockId {
    let mut cell = start;
    while crate::build::builds_on(cell, held) {
        cell = crate::build::dried(crate::build::lay(cell, held, false, BLOCK_STONE, true).unwrap().result);
    }
    cell
}

#[test]
fn a_cob_hut_is_the_warmest_and_a_dry_stone_one_lets_the_wind_through() {
    use crate::types::{BLOCK_COB, BLOCK_DAUB, BLOCK_PEBBLE, BLOCK_STAKE, BLOCK_STICK};
    let cob = finished(BLOCK_COB, BLOCK_AIR);
    let wattle = finished(BLOCK_DAUB, finished(BLOCK_STICK, BLOCK_STAKE));
    let dry_stone = finished(BLOCK_PEBBLE, BLOCK_PEBBLE);
    let rooms: Vec<Room> = [cob, wattle, dry_stone, BLOCK_STONE].iter().map(|&w| room(&hut(w, BLOCK_STONE, false))).collect();
    for (wall, r) in [cob, wattle, dry_stone].iter().zip(&rooms) {
        assert!(r.is_enclosed(), "a hut walled with {wall:#06x} is not a room");
    }
    let (cob, wattle, dry_stone, stone) = (&rooms[0], &rooms[1], &rooms[2], &rooms[3]);
    assert!(cob.evens_out(Wind::CALM) > stone.evens_out(Wind::CALM), "cob kept the night out no better than stone");
    assert!(cob.holds_days(Wind::CALM) > stone.holds_days(Wind::CALM), "cob held the fire no longer than stone");
    assert!(wattle.evens_out(Wind::CALM) > stone.evens_out(Wind::CALM), "daub kept out no more than stone");
    assert!(wattle.holds_days(Wind::CALM) < stone.holds_days(Wind::CALM), "a daubed hurdle held heat like stone");
    assert!(dry_stone.evens_out(Wind::CALM) < stone.evens_out(Wind::CALM), "a dry stone wall was as tight as a mortared one");
}

#[test]
fn a_stone_room_is_still_warm_after_the_fire_when_a_plank_one_is_not() {
    let stone = room(&hut(BLOCK_STONE, BLOCK_STONE, false)).holds_days(Wind::CALM);
    let planks = room(&hut(BLOCK_PLANKS, BLOCK_PLANKS, false)).holds_days(Wind::CALM);
    // A quarter of a day: from a fire gone out at midnight to dawn.
    let (warm_stone, warm_planks) = (afterglow(0.55, 0.25, stone), afterglow(0.55, 0.25, planks));
    assert!(warm_stone > 0.1, "a stone room kept {warm_stone} of the fire till dawn");
    assert!(warm_planks < 0.01, "a plank room kept {warm_planks} of the fire till dawn");
    assert_eq!(afterglow(0.5, 0.0, stone), 0.5);
    assert_eq!(afterglow(f32::NAN, 0.1, stone), 0.0);
    assert_eq!(afterglow(0.5, f32::INFINITY, stone), 0.0);
}

#[test]
fn open_air_and_an_unloaded_neighbourhood_are_not_rooms() {
    let field: HashMap<(i32, i32, i32), BlockId> =
        (-4..=4).flat_map(|x| (-4..=4).flat_map(move |z| (0..=10).map(move |y| ((x, y, z), BLOCK_AIR)))).collect();
    assert!(survey(|x, y, z| field.get(&(x, y, z)).copied(), (0, 1, 0)).is_none());
    let mut cells = hut(BLOCK_STONE, BLOCK_STONE, false);
    cells.remove(&(2, 2, 2));
    assert!(survey(|x, y, z| cells.get(&(x, y, z)).copied(), (1, 1, 1)).is_none(), "a hole in the loaded world was walled");
}

#[test]
fn a_shed_with_its_walls_gone_is_not_a_room() {
    let mut cells = hut(BLOCK_STONE, BLOCK_STONE, false);
    for z in 0..=3 {
        for y in 1..=3 {
            cells.insert((4, y, z), BLOCK_AIR);
        }
    }
    let shed = room(&cells);
    assert!(!shed.is_enclosed(), "a hut with a whole wall open was a room: {} side faces", shed.side.len());
}

#[test]
fn a_reading_is_sent_again_on_a_degree_and_not_on_a_breath() {
    let a = Reading { air_c: 10.0, indoors: true, draught: 0.2, keeps_out: 0.8, roof_open: false };
    assert!(!a.differs(&Reading { air_c: 10.4, ..a }));
    assert!(a.differs(&Reading { air_c: 11.2, ..a }));
    assert!(a.differs(&Reading { roof_open: true, ..a }));
}

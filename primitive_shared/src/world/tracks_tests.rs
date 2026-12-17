use super::*;
use crate::types::*;

#[test]
fn digging_the_top_or_side_does_not_leave_a_print_over_empty_space() {
    let lowered = crate::dig::next_bite(BLOCK_DIRT, crate::dig::Side::PosY).unwrap();
    assert_eq!(print_height(10, lowered), 10.75);
    let side = crate::dig::next_bite(BLOCK_DIRT, crate::dig::Side::PosX).unwrap();
    assert!(!takes_prints(side));
}

#[test]
fn snow_sand_mud_and_earth_keep_a_print_and_stone_and_turf_do_not() {
    for block in [BLOCK_SNOW, BLOCK_SNOW_COVER, BLOCK_SAND, BLOCK_MUD, BLOCK_DIRT, BLOCK_SANDY_SOIL, BLOCK_ASH, BLOCK_LOAM, BLOCK_GRANITE_SAND] {
        assert!(takes_prints(block), "{} kept no print", block_name(block));
    }
    for block in [
        BLOCK_STONE,
        BLOCK_GRASS,
        BLOCK_DRY_TURF,
        BLOCK_GRAVEL,
        BLOCK_GRANITE_GRAVEL,
        BLOCK_COBBLESTONE,
        BLOCK_WATER,
        BLOCK_LEAF_LITTER,
        BLOCK_HAYSTACK,
        BLOCK_DUNG,
        BLOCK_PLANKS,
        BLOCK_AIR,
    ] {
        assert!(!takes_prints(block), "{} kept a print", block_name(block));
    }
}

#[test]
fn everything_that_keeps_a_print_is_ground_a_shovel_moves() {
    // Read off the table rather than a list, so a new loose row that keeps
    // prints it should not is caught here by what it is.
    let mut keeping = Vec::new();
    for id in 0..4096u32 {
        let id = id as BlockId;
        if !is_known_block(id) || block_kind(id) != id {
            continue;
        }
        if takes_prints(id) {
            let def = crate::blocks::definition(id);
            assert!(
                def.matter == crate::blocks::Matter::Loose || is_snow(id),
                "{} keeps prints and is not loose",
                block_name(id)
            );
            assert!(!is_flower(id) && !is_cross(id), "{} keeps prints and is a plant", block_name(id));
            keeping.push(block_name(id));
        }
    }
    assert!(keeping.len() >= 8, "only {keeping:?} keep prints");
}

#[test]
fn a_print_is_plain_when_new_paler_with_age_and_melts_away_by_five_minutes() {
    assert!((strength(0.0) - 1.0).abs() < 1e-6);
    let mut last = 1.0;
    let mut second = 0.0;
    while second < LIFETIME + 5.0 {
        let s = strength(second);
        assert!(s <= last + 1e-6, "a print got plainer at {second}s");
        // No step anywhere: a trail ends in a fade, not at a line.
        assert!(last - s < 0.02, "a print lost {} in one second at {second}s", last - s);
        last = s;
        second += 1.0;
    }
    assert_eq!(strength(LIFETIME), 0.0);
    assert!(strength(120.0) > 0.4 && strength(120.0) < 0.6, "two minutes: {}", strength(120.0));
    // Freshness is readable: an old print is distinctly paler than a new one.
    assert!(strength(30.0) - strength(200.0) > 0.4);
}

#[test]
fn rain_wears_a_print_out_faster_than_still_air_and_a_storm_faster_still() {
    use crate::weather::Weather;
    let gone_in = |weather| LIFETIME / wear_rate(weather);
    assert_eq!(gone_in(Weather::Clear), 300.0);
    assert!(gone_in(Weather::Rain) < gone_in(Weather::Clear));
    assert!(gone_in(Weather::Storm) < gone_in(Weather::Rain));
}

#[test]
fn no_snake_and_nothing_that_swims_leaves_a_print() {
    for species in [
        Species::Python,
        Species::GrassSnake,
        Species::Adder,
        Species::SandViper,
        Species::Cobra,
        Species::RatSnake,
        Species::Fish,
        Species::Cod,
        Species::Trout,
        Species::Pike,
        Species::Herring,
    ] {
        assert!(Gait::of(species, 1.0).is_none(), "{species:?} leaves prints");
    }
}

#[test]
fn hooves_pads_and_birds_feet_come_in_the_right_numbers_and_shapes() {
    let gait = |species| Gait::of(species, 1.0).unwrap_or_else(|| panic!("{species:?} leaves nothing"));
    for (species, shape, legs) in [
        (Species::Horse, Shape::Hoof, 4),
        (Species::Deer, Shape::Cloven, 4),
        (Species::Boar, Shape::Cloven, 4),
        (Species::Sheep, Shape::Cloven, 4),
        (Species::Wolf, Shape::Paw, 4),
        (Species::Lion, Shape::Paw, 4),
        (Species::Bear, Shape::Paw, 4),
        (Species::Fowl, Shape::Claw, 2),
        (Species::Ostrich, Shape::Claw, 2),
    ] {
        let g = gait(species);
        assert_eq!((g.shape, g.legs), (shape, legs), "{species:?}");
    }
    assert!(gait(Species::Horse).print > gait(Species::Sheep).print, "a horse's hoof is bigger than a sheep's");
    assert!(gait(Species::Bear).print > gait(Species::Fox).print);
    assert!(gait(Species::Ostrich).print > gait(Species::Fowl).print);
}

#[test]
fn a_fawn_leaves_a_smaller_print_closer_together_than_its_mother() {
    let grown = Gait::of(Species::Deer, 1.0).expect("deer");
    let fawn = Gait::of(Species::Deer, 0.0).expect("deer");
    assert!(fawn.print < grown.print * 0.8, "fawn {} against {}", fawn.print, grown.print);
    assert!(fawn.step_walk < grown.step_walk);
}

fn walk(gait: &Gait, from: (f64, f64), heading: (f64, f64), speed: f64, seconds: f64) -> Vec<FootFall> {
    let mut walker = Walker::new(from);
    let mut out = Vec::new();
    let dt = 0.05;
    let mut t = 0.0;
    while t < seconds {
        t += dt;
        let at = (from.0 + heading.0 * speed * t, from.1 + heading.1 * speed * t);
        walker.step(at, dt as f32, true, gait, |fall| out.push(fall));
    }
    out
}

#[test]
fn a_person_walking_leaves_left_and_right_prints_in_turn_pointing_the_way_they_went() {
    let gait = Gait::person(false, false);
    let falls = walk(&gait, (0.0, 0.0), (0.0, -1.0), 4.3, 3.0);
    // 12.9 blocks at three quarters of a block a step is seventeen.
    assert!((15..=18).contains(&falls.len()), "{} prints in thirteen blocks", falls.len());
    for pair in falls.windows(2) {
        assert_ne!(pair[0].foot, pair[1].foot, "two prints of one foot in a row");
    }
    for fall in &falls {
        // Walking north (-z): forward is -z, the left foot is to the west.
        assert!(fall.forward.1 < -0.99, "a print pointing {:?}", fall.forward);
        if fall.foot == 0 {
            assert!(fall.x < 0.0, "the left foot landed east");
        } else {
            assert!(fall.x > 0.0, "the right foot landed west");
        }
    }
}

#[test]
fn a_deer_sets_down_four_feet_and_a_grouse_two() {
    for (species, legs) in [(Species::Deer, 4usize), (Species::Horse, 4), (Species::Wolf, 4), (Species::Fowl, 2)] {
        let gait = Gait::of(species, 1.0).expect("leaves prints");
        let falls = walk(&gait, (0.0, 0.0), (1.0, 0.0), f64::from(gait.walk), 6.0);
        let mut feet: Vec<u8> = falls.iter().map(|f| f.foot).collect();
        feet.sort_unstable();
        feet.dedup();
        assert_eq!(feet.len(), legs, "{species:?} set down feet {feet:?}");
    }
}

#[test]
fn a_running_animal_leaves_its_prints_further_apart_than_a_walking_one() {
    let gait = Gait::of(Species::Deer, 1.0).expect("deer");
    let walking = walk(&gait, (0.0, 0.0), (1.0, 0.0), f64::from(gait.walk), 4.0);
    let running = walk(&gait, (0.0, 0.0), (1.0, 0.0), f64::from(gait.run), 4.0);
    let spacing = |falls: &[FootFall]| {
        let fronts: Vec<f64> = falls.iter().filter(|f| f.foot == 0).map(|f| f.x).collect();
        (fronts[fronts.len() - 1] - fronts[0]) / (fronts.len() - 1) as f64
    };
    assert!(spacing(&running) > spacing(&walking) * 1.5);
}

#[test]
fn standing_still_or_in_the_air_leaves_nothing_and_a_teleport_is_not_a_stride() {
    let gait = Gait::person(true, false);
    let mut walker = Walker::new((0.0, 0.0));
    let mut out = 0;
    for _ in 0..100 {
        walker.step((0.0, 0.0), 0.05, true, &gait, |_| out += 1);
    }
    for i in 0..100 {
        walker.step((f64::from(i) * 0.2, 0.0), 0.05, false, &gait, |_| out += 1);
    }
    walker.step((500.0, 0.0), 0.05, true, &gait, |_| out += 1);
    assert_eq!(out, 0);
}

#[test]
fn a_print_packs_its_place_and_heading_finely_enough_to_draw() {
    let print = Print::at((-1234.567, 98765.4321), 64, (0.6, -0.8), Shape::Cloven, 0.16, 3, 42.0);
    let (x, z) = print.centre();
    assert!((x + 1234.567).abs() < 1.0 / 256.0 + 1e-9);
    assert!((z - 98765.4321).abs() < 1.0 / 256.0 + 1e-9);
    let (fx, fz) = print.forward();
    assert!((fx - 0.6).abs() < 0.02 && (fz + 0.8).abs() < 0.02, "{fx} {fz}");
    assert_eq!(print.shape(), Some(Shape::Cloven));
    assert!((print.side() - 0.16).abs() < 0.01);
    assert!(!print.is_left());
    assert!((print.age_seconds() - 42.0).abs() < 0.1);
}

#[test]
fn a_print_is_found_on_the_sand_under_the_feet_on_a_snow_cover_and_not_in_the_air() {
    let world = |cells: Vec<((i32, i32, i32), BlockId)>| {
        move |x: i32, y: i32, z: i32| Some(cells.iter().find(|(at, _)| *at == (x, y, z)).map_or(BLOCK_AIR, |(_, b)| *b))
    };
    let sand = world(vec![((0, 64, 0), BLOCK_SAND)]);
    assert_eq!(surface_under((0.5, 65.0, 0.5), &sand).map(|(y, _, b)| (y, b)), Some((64, BLOCK_SAND)));
    assert_eq!(surface_under((0.5, 66.0, 0.5), &sand), None, "a print from a body in the air");
    let covered = world(vec![((0, 64, 0), BLOCK_GRASS), ((0, 65, 0), BLOCK_SNOW_COVER)]);
    let (cell, top, block) = surface_under((0.5, 65.0, 0.5), &covered).expect("snow on a field keeps a print");
    assert_eq!((cell, block), (65, BLOCK_SNOW_COVER));
    assert!((top - 65.0).abs() < 1e-6);
    let turf = world(vec![((0, 64, 0), BLOCK_GRASS)]);
    assert_eq!(surface_under((0.5, 65.0, 0.5), &turf), None, "the meadow kept a print");
    let ford = world(vec![((0, 64, 0), BLOCK_SAND), ((0, 65, 0), BLOCK_WATER)]);
    assert_eq!(surface_under((0.5, 65.0, 0.5), &ford), None, "a river bed kept a print");
}

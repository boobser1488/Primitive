use super::*;

#[test]
fn a_coconut_rolls_a_stick_kicks_over_a_stone_digs_in_and_a_hide_flops() {
    assert_eq!(shape(t::BLOCK_COCONUT), Shape::Round);
    assert_eq!(shape(t::BLOCK_STICK), Shape::Long);
    assert_eq!(shape(t::BLOCK_STONE_AXE), Shape::Long, "a tool is a haft with a head on it");
    assert_eq!(shape(t::BLOCK_FLINT_SPEAR), Shape::Long);
    assert_eq!(shape(t::BLOCK_PEBBLE), Shape::Lump);
    assert_eq!(shape(t::BLOCK_COBBLESTONE), Shape::Lump);
    assert_eq!(shape(t::BLOCK_COPPER_INGOT), Shape::Lump);
    assert_eq!(shape(t::BLOCK_HIDE), Shape::Soft);
    assert_eq!(shape(t::BLOCK_FIBER), Shape::Soft);
    assert_eq!(shape(t::BLOCK_PLANKS), Shape::Lump, "a board is wood, not a soft thing that weighs what wood does");
}

#[test]
fn turf_sand_ice_and_rock_are_told_apart_and_an_earth_nobody_listed_is_turf() {
    assert_eq!(ground(t::BLOCK_GRASS), Ground::Turf);
    assert_eq!(ground(t::BLOCK_DIRT), Ground::Turf);
    assert_eq!(ground(t::BLOCK_STONE), Ground::Hard);
    assert_eq!(ground(t::BLOCK_COBBLESTONE), Ground::Hard);
    assert_eq!(ground(t::BLOCK_PLANKS), Ground::Hard);
    assert_eq!(ground(t::BLOCK_SAND), Ground::Loose);
    assert_eq!(ground(t::BLOCK_ICE), Ground::Ice);
    for soil in crate::ground::SOILS {
        assert_eq!(ground(soil), Ground::Turf, "{} landed on as if it were rock", t::block_name(soil));
    }
}

#[test]
fn a_hide_never_bounces_and_stops_sooner_than_a_stone_which_stops_sooner_than_a_coconut() {
    let on = t::BLOCK_GRASS;
    let (hide, stone, coconut) = (landing(t::BLOCK_HIDE, on), landing(t::BLOCK_PEBBLE, on), landing(t::BLOCK_COCONUT, on));
    assert_eq!(hide.rebound, 0.0);
    assert!(hide.grip > stone.grip && stone.grip > coconut.grip, "{hide:?} {stone:?} {coconut:?}");
    assert!(coconut.tumble > stone.tumble && stone.tumble > hide.tumble);
}

#[test]
fn a_stone_comes_off_rock_harder_than_off_turf_and_dies_in_sand_and_metal_rings_off_rock() {
    let pebble = |on| landing(t::BLOCK_PEBBLE, on).rebound;
    assert!(pebble(t::BLOCK_STONE) > pebble(t::BLOCK_GRASS) && pebble(t::BLOCK_GRASS) > pebble(t::BLOCK_SAND));
    assert!(landing(t::BLOCK_IRON_INGOT, t::BLOCK_STONE).rebound > pebble(t::BLOCK_STONE));
    assert!(landing(t::BLOCK_PEBBLE, t::BLOCK_ICE).grip < landing(t::BLOCK_PEBBLE, t::BLOCK_GRASS).grip / 5.0, "ice gripped like turf");
}

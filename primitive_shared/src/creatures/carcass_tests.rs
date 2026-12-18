use super::*;
use crate::types::{block_kind, is_known_block, BLOCK_AIR, BLOCK_GRASS, BLOCK_STONE};

/// Every species that leaves a carcass, at every cut.
fn every_carcass() -> impl Iterator<Item = (Species, usize, BlockId)> {
    Species::ALL.iter().copied().filter(|s| s.carcass().is_some()).flat_map(|species| {
        (0..species.butchering().len()).map(move |stage| (species, stage, crate::animals::carcass_at_stage(species, stage)))
    })
}

#[test]
fn every_carcass_has_a_figure_at_every_cut() {
    for (species, stage, _) in every_carcass() {
        let figure = figure(species, stage).unwrap_or_else(|| panic!("a {} carcass at cut {stage} has no figure", species.name()));
        assert!(figure.iter().all(|&f| f > 0.05), "a {} carcass at cut {stage} is {figure:?}", species.name());
    }
}

/// **The figure never stands further out of its cell than a collider looks**
/// (`geometry::BOX_OVERHANG`): the cell is the anchor, and a deer's head two
/// cells off would be walked through by every collider that asks the ring.
#[test]
fn a_carcass_is_centred_on_its_cell_and_no_further_out_of_it_than_a_collider_looks() {
    let reach = crate::geometry::BOX_OVERHANG;
    for (species, stage, block) in every_carcass() {
        for quarter in 0..4 {
            let laid = with_quarter(block, quarter);
            let (min, max) = lie_box(laid).expect("a carcass has a box");
            for axis in [0, 2] {
                assert!((min[axis] + max[axis] - 1.0).abs() < 1e-5, "a {} lies off the middle of its cell", species.name());
                assert!(min[axis] >= -reach && max[axis] <= 1.0 + reach, "a {} at cut {stage} lies {min:?}..{max:?}", species.name());
            }
            assert_eq!(min[1], 0.0, "a {} does not lie on its floor", species.name());
            // Along the way its head points: the long side is x for 0 and 2.
            let [along, _, across] = figure(species, stage).expect("figure");
            let (x, z) = (max[0] - min[0], max[2] - min[2]);
            let (want_x, want_z) = if quarter % 2 == 0 { (along, across) } else { (across, along) };
            assert!((x - 2.0 * want_x).abs() < 1e-5 && (z - 2.0 * want_z).abs() < 1e-5, "a {} lying {quarter} is {x} by {z}", species.name());
            let (foot, top) = lie_collider(laid).expect("a carcass has a collider");
            assert_eq!((foot, [top[0], top[2]]), (min, [max[0], max[2]]), "a {} is walked into somewhere it is not drawn", species.name());
            assert!(top[1] <= STOOD_ON && top[1] <= max[1], "a {} is stood on {} high", species.name(), top[1]);
        }
    }
}

/// **A cut and a rot keep the way it lies.** The server writes the next stage
/// of a carcass and its skeleton out of `carcass_at_stage` and `bones_of`,
/// which know nothing about lying; a deer that turned a quarter at every cut
/// would be a carcass that jumps under the knife.
#[test]
fn a_carcass_keeps_the_way_it_lies_through_every_cut_and_into_its_bones() {
    for (species, stage, block) in every_carcass() {
        let laid = with_quarter(block, 3);
        if let Some(crate::animals::Butchered::Cut { next, .. }) = crate::animals::butcher(laid, Some(crate::types::BLOCK_FLINT_KNIFE)) {
            if next != BLOCK_AIR {
                assert_eq!(quarter_of(next), 3, "a {} turned under the knife at cut {stage}", species.name());
                assert!(is_laid(next));
            }
        }
        let bones = lying_as(crate::types::bones_of(species), laid);
        assert_eq!(crate::types::species_in_bones(bones), Some(species));
        assert_eq!(quarter_of(bones), 3);
    }
}

/// **Every way of lying is a block the rules know**, on a carcass and on a
/// skeleton: an id the anti-cheat calls invented is a carcass nobody can
/// stand next to, and a world with one in it that does not load.
#[test]
fn every_way_a_carcass_or_its_bones_can_lie_is_a_known_block() {
    for (species, _, block) in every_carcass() {
        for quarter in 0..4 {
            let laid = with_quarter(block, quarter);
            assert!(is_known_block(laid), "a {} carcass lying {quarter} is not a block", species.name());
            assert_eq!(Species::of_carcass(laid), Some(species));
            let bones = lying_as(crate::types::bones_of(species), laid);
            assert!(is_known_block(bones), "a {} skeleton lying {quarter} is not a block", species.name());
            assert!(crate::types::is_bones(bones) && block_kind(bones) == block_kind(crate::types::bones_of(species)));
        }
    }
}

#[test]
fn a_carcass_lies_the_way_the_animal_fell_unless_that_is_into_a_wall() {
    let open = |_: i32, _: i32| Ground::Floor(0.0);
    for (yaw, want) in [(0.1, 0), (1.5, 1), (3.2, 2), (-1.4, 3), (5.0, 3)] {
        assert_eq!(choose(Species::Deer, 0, yaw, open), want, "a deer falling at {yaw} on open ground");
    }
    // A wall a block high along the +x side: a deer that fell facing it
    // lies across it instead, its head not in the stone.
    let walled = |dx: i32, _: i32| if dx >= 1 { Ground::Wall(1.0) } else { Ground::Floor(0.0) };
    let quarter = choose(Species::Deer, 0, 0.0, walled);
    assert!(quarter % 2 == 1, "a deer fell into the wall it faced: lying {quarter}");
    // ...and the world's own reading of the same wall.
    let near = |dx: i32, dy: i32, _dz: i32| match (dx, dy) {
        (_, -1) => BLOCK_GRASS,
        (1.., 0) => BLOCK_STONE,
        _ => BLOCK_AIR,
    };
    let laid = laid_down(crate::animals::carcass_at_stage(Species::Deer, 0), 0.0, near);
    assert!(is_laid(laid) && quarter_of(laid) % 2 == 1, "laid into the wall: {}", quarter_of(laid));
}

#[test]
fn a_player_on_a_deers_head_out_over_the_next_cell_is_standing_on_the_carcass() {
    let laid = with_quarter(crate::animals::carcass_at_stage(Species::Deer, 0), 0);
    let (min, max) = lie_box(laid).expect("box");
    assert!(max[0] > 1.1, "a deer is not longer than its cell: {min:?}..{max:?}");
    let look = |x: i32, y: i32, z: i32| Some(if (x, y, z) == (10, 5, 10) { laid } else { BLOCK_AIR });
    let feet = |x: f64, z: f64| ((x - 0.3, z - 0.3), (x + 0.3, z + 0.3));
    let on_head = carcass_under(feet(10.0 + f64::from(max[0]) + 0.25, 10.5), 5, look);
    assert_eq!(on_head, Some(5.0 + max[1].min(STOOD_ON)));
    assert_eq!(carcass_under(feet(10.0 + f64::from(max[0]) + 0.35, 10.5), 5, look), None);
    // ...and astride a narrow one, every corner of the feet over the grass.
    let beaver = with_quarter(crate::animals::carcass_at_stage(Species::Beaver, 0), 0);
    let look = |x: i32, y: i32, z: i32| Some(if (x, y, z) == (10, 5, 10) { beaver } else { BLOCK_AIR });
    let (min, _) = lie_box(beaver).expect("box");
    assert!(min[2] > 0.2, "a beaver is as wide as a player: {min:?}");
    assert!(carcass_under(feet(10.5, 10.5), 5, look).is_some(), "a player astride a beaver is standing on air");
}

#[test]
fn the_nearest_quarter_is_the_nearest_quarter() {
    use std::f32::consts::{FRAC_PI_2, PI, TAU};
    assert_eq!(nearest_quarter(0.0), 0);
    assert_eq!(nearest_quarter(FRAC_PI_2 * 0.9), 1);
    assert_eq!(nearest_quarter(PI), 2);
    assert_eq!(nearest_quarter(-FRAC_PI_2), 3);
    assert_eq!(nearest_quarter(TAU - 0.1), 0);
}

/// **A hare carried whole goes off, and keeps its cut while it does.** Its age
/// rides in the lie's bits, a step of the rot clock at a time, and on the step
/// a carcass spoils on the ground it is rot in the pack too -- it used to keep
/// in a chest for ever. Every cut it has been through stays through every step.
#[test]
fn a_hare_carried_whole_goes_off_on_the_carcass_clock_and_keeps_its_cut() {
    for stage in 0..Species::Hare.butchering().len() {
        let mut hare = as_carried(crate::animals::carcass_at_stage(Species::Hare, stage));
        assert!(crate::food::is_perishable(hare), "a carried hare never goes off");
        for age in 0..STEPS_TO_SPOIL {
            assert_eq!(carried_age(hare), age, "a hare cut {stage} times is the wrong age");
            assert_eq!(crate::food::rot_stage(hare), age);
            assert_eq!(crate::animals::butchering_stage(hare), stage, "ageing undid a cut");
            assert!(is_known_block(hare), "a hare {age} steps old is an id the anti-cheat calls invented");
            hare = crate::food::aged(hare);
        }
        assert_eq!(hare, crate::types::BLOCK_ROTTEN, "a hare {STEPS_TO_SPOIL} steps old is not rot");
    }
}

/// **Meat off an old carcass is old meat**, on the meat's own clock; the skin,
/// the sinew and the bone come off as they are.
#[test]
fn a_cut_off_an_old_carcass_is_as_old_as_the_body() {
    use crate::types::{BLOCK_HARE_MEAT, BLOCK_PELT};
    assert_eq!(cut_at_age(BLOCK_HARE_MEAT, 0), BLOCK_HARE_MEAT);
    let old = cut_at_age(BLOCK_HARE_MEAT, 2);
    assert_eq!(block_kind(old), BLOCK_HARE_MEAT);
    assert_eq!(crate::food::rot_stage(old), 2 * crate::food::rot_per_step(BLOCK_HARE_MEAT), "meat two steps dead is not two steps old");
    assert_eq!(cut_at_age(BLOCK_PELT, 4), BLOCK_PELT, "a pelt went off");
    assert_eq!(crate::food::rot_stage(cut_at_age(BLOCK_HARE_MEAT, STEPS_TO_SPOIL)), crate::food::LAST_ROT_STAGE);
}

/// **Only the small three come up whole**, and as they are carried they lie no
/// way at all.
#[test]
fn a_hare_a_bird_and_a_fox_come_up_whole_and_a_deer_does_not() {
    for (species, whole) in [(Species::Hare, true), (Species::Fowl, true), (Species::Fox, true), (Species::Deer, false), (Species::Beaver, false)] {
        let lying = with_quarter(crate::animals::carcass_at_stage(species, 1), 3);
        assert_eq!(carried_whole(lying), whole, "{species:?}");
        assert_eq!(crate::types::block_drop(lying), whole.then(|| as_carried(lying)), "{species:?} came up as the wrong thing");
    }
}

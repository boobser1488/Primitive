use super::*;
use crate::logic::falling::tests::TestWorld;
use primitive_shared::types::{BLOCK_AIR, BLOCK_STONE, BLOCK_WATER};

const NOON: f32 = 0.5;

/// A flat world of grass at y = 20, air above, out to `span` either side.
fn meadow(span: i32) -> TestWorld {
    let world = TestWorld::default();
    for z in -span..=span {
        for x in -span..=span {
            world.put(x, 19, z, BLOCK_STONE);
            world.put(x, 20, z, BLOCK_GRASS);
            for y in 21..32 {
                world.put(x, y, z, BLOCK_AIR);
            }
        }
    }
    world
}

/// The meadow with a pond two deep filling everything from `x = edge`
/// eastward: its surface (y = 21) level with the ground beside it.
fn meadow_with_a_pond(span: i32, edge: i32) -> TestWorld {
    let world = meadow(span);
    for z in -span..=span {
        for x in edge..=span {
            world.put(x, 20, z, BLOCK_WATER);
            world.put(x, 21, z, BLOCK_WATER);
        }
    }
    world
}

/// Somebody standing far off in a corner of the fixture: an animal with
/// no player anywhere is forgotten (`forget_the_distant`), and one with a
/// player too near is only ever running from them.
fn far_off() -> Vec<(PlayerId, (f32, f32, f32))> {
    vec![(1, (-22.0, 21.0, -22.0))]
}

fn figure(at: (f32, f32, f32), loudness: f32) -> Figure {
    Figure { who: 1, at, loudness, visibility: 1.0, facing: None, wounded: false, asleep: false, held: None, reek: 0.0, mounted: false }
}

/// The living animal `id`, to change or to hand to a function.
fn the(animals: &mut Animals, id: EntityId) -> &mut Animal {
    animals.find_mut_for_test(id).expect("alive")
}

fn quiet() -> Neighbours {
    Neighbours {
        centre: None,
        company: 0,
        alarm: None,
        quarry: None,
        threat: None,
        packmate: None,
        leader: None,
        straggler: None,
    }
}

#[test]
fn a_grazing_deer_freezes_at_a_distant_fright_and_then_does_not_freeze_again() {
    let mut animals = Animals::seeded(3);
    let id = animals.spawn(Species::Deer, (0.5, 21.0, 0.5)).expect("deer");
    let mut rng = Rng::seeded(3);
    let deer = animals.find_mut_for_test(id).expect("deer");
    deer.mind = Mind::Idle;
    assert!(freeze(deer, (10.5, 21.0, 0.5), 10.0, &mut rng), "a grazing deer bolted without a look");
    assert_eq!(deer.mind, Mind::Watch);
    assert_eq!(deer.attitude, Attitude::Startled, "the freeze does not show");
    assert!(deer.wants_yaw.abs() < 0.01, "it froze looking away from what it heard");
    // The next thought: still there, and this time it goes.
    deer.mind = Mind::Idle;
    assert!(!freeze(deer, (10.5, 21.0, 0.5), 10.0, &mut rng), "it froze twice at one fright");
    // ...and close up there is no freeze at all.
    let other = animals.spawn(Species::Deer, (0.5, 21.0, 4.5)).expect("deer");
    let near = animals.find_mut_for_test(other).expect("deer");
    near.mind = Mind::Idle;
    assert!(!freeze(near, (3.5, 21.0, 4.5), 3.0, &mut rng), "a deer froze with a person three strides off");
}

#[test]
fn a_lying_deer_gets_up_before_it_can_run() {
    let world = meadow(20);
    let mut animals = Animals::seeded(4);
    let id = animals.spawn(Species::Deer, (0.5, 21.0, 0.5)).expect("deer");
    let start = {
        let deer = animals.find_mut_for_test(id).expect("deer");
        deer.attitude = Attitude::Resting;
        bolt(deer, &world, 0.0, &quiet());
        assert_eq!(deer.attitude, Attitude::Startled, "a lying deer ran without getting up");
        assert!(deer.rising_for > 0.0);
        deer.at()
    };
    // Half the getting up: not a step taken.
    for _ in 0..6 {
        walk(animals.find_mut_for_test(id).expect("deer"), &world, 0.05);
    }
    let risen = animals.find_mut_for_test(id).expect("deer").at();
    assert!((risen.0 - start.0).abs() < 0.05, "it moved {:.2} while still getting up", risen.0 - start.0);
}

#[test]
fn a_cow_elk_with_her_calf_fights_and_one_without_does_not() {
    let mut animals = Animals::seeded(9);
    let cow = animals.spawn(Species::Elk, (0.5, 21.0, 0.5)).expect("cow");
    let calf = animals.spawn(Species::Elk, (2.5, 21.0, 0.5)).expect("calf");
    assert!(!animals.find(cow).expect("cow").fights(), "an elk on its own fights");
    animals.find_mut_for_test(cow).expect("cow").young = Some(calf);
    let mother = animals.find(cow).expect("cow");
    assert!(mother.fights(), "a cow with her calf does not fight");
    assert_eq!(provoke_range(mother), DEFEND_RANGE);
    assert!(Species::Elk.damage() > Species::Wolf.damage(), "an elk's kick is lighter than a wolf's bite");
}

#[test]
fn a_denned_bear_sleeps_through_a_creeper_and_wakes_to_a_walker() {
    let mut animals = Animals::seeded(11);
    let id = animals.spawn(Species::Bear, (0.5, 21.0, 0.5)).expect("bear");
    let (mut edits, mut taken) = (Vec::new(), Vec::new());
    let mut wild = Wild { season: Season::Winter, meat: &[], running: &[], edits: &mut edits, taken: &mut taken };
    let bear = animals.find_mut_for_test(id).expect("bear");
    bear.denned = true;
    assert!(!bear.fights(), "a sleeping bear fights");
    // Creeping past two blocks off: nothing.
    assert!(hibernate(bear, &[figure((2.5, 21.0, 0.5), 0.3)], &wild));
    assert!(bear.denned, "a creeper at arm's length woke a bear");
    assert_eq!(bear.attitude, Attitude::Resting, "a sleeping bear is not lying down");
    // Walking up to look at it from four blocks: awake, slow, then angry.
    hibernate(bear, &[figure((4.5, 21.0, 0.5), 1.0)], &wild);
    assert!(!bear.denned, "a walker four blocks off did not wake it");
    assert!(bear.groggy_for > 0.0 && pace(bear) < 0.5, "a woken bear is on its feet at once");
    assert!(bear.angry_for > Species::Bear.grudge_seconds(), "a woken bear is no angrier than a struck one");
    // And the spring gets it up on its own.
    bear.denned = true;
    wild.season = Season::Spring;
    assert!(!hibernate(bear, &[], &wild));
    assert!(!bear.denned, "a bear slept into the spring");
}

#[test]
fn a_bear_in_autumn_eats_at_a_berry_bush_and_minds_it() {
    use primitive_shared::types::BLOCK_BERRY_BUSH;
    let world = meadow(20);
    world.put(3, 21, 0, BLOCK_BERRY_BUSH);
    let mut animals = Animals::seeded(12);
    let id = animals.spawn(Species::Bear, (0.5, 21.0, 0.5)).expect("bear");
    let (mut edits, mut taken) = (Vec::new(), Vec::new());
    let mut wild = Wild { season: Season::Autumn, meat: &[], running: &[], edits: &mut edits, taken: &mut taken };
    let mut rng = Rng::seeded(12);
    let bear = animals.find_mut_for_test(id).expect("bear");
    // The scan clock is `think`'s to run down; here it has.
    bear.next_home_scan = 0.0;
    let summer_temper = provoke_range(bear);
    for _ in 0..40 {
        forage(bear, &[], &world, &mut rng, &mut wild);
        walk(bear, &world, 0.1);
        tick(bear, 0.1);
        if !wild.edits.is_empty() {
            break;
        }
    }
    assert!(wild.edits.contains(&Edit::Forage((3, 21, 0))), "the bear never ate at the bush: {:?}", wild.edits);
    assert_eq!(bear.attitude, Attitude::Feeding);
    assert!(provoke_range(bear) > summer_temper, "a bear at its food is no quicker to anger than one walking by");
    // In summer it walks past.
    let other = animals.spawn(Species::Bear, (0.5, 21.0, 4.5)).expect("bear");
    wild.season = Season::Summer;
    assert!(!forage(animals.find_mut_for_test(other).expect("bear"), &[], &world, &mut rng, &mut wild));
}

#[test]
fn a_frog_goes_quiet_when_somebody_walks_up_and_sings_again_when_they_have_gone() {
    let world = meadow(20);
    let mut animals = Animals::seeded(13);
    let id = animals.spawn(Species::Frog, (0.5, 21.0, 0.5)).expect("frog");
    let mut rng = Rng::seeded(13);
    let singing = frog(the(&mut animals, id), &[], &quiet(), &world, &mut rng);
    assert!(singing);
    assert_eq!(the(&mut animals, id).attitude, Attitude::Easy, "a frog alone is not singing");
    // A walker nine blocks off: quiet, and still sitting.
    frog(the(&mut animals, id), &[figure((9.5, 21.0, 0.5), 1.0)], &quiet(), &world, &mut rng);
    assert_eq!(the(&mut animals, id).attitude, Attitude::Alert, "the chorus did not stop for a walker");
    assert_eq!(the(&mut animals, id).mind, Mind::Idle, "a hushed frog ran from somebody nine blocks off");
    // ...a creeper at nine is not heard...
    let other = animals.spawn(Species::Frog, (0.5, 21.0, 4.5)).expect("frog");
    let creeper = figure((9.5, 21.0, 4.5), 0.3);
    frog(animals.find_mut_for_test(other).expect("frog"), &[creeper], &quiet(), &world, &mut rng);
    assert_eq!(animals.find(other).expect("frog").attitude, Attitude::Easy, "a frog heard a creeper at nine blocks");
    // ...and the quiet ends when the hush does. (`think` runs `wary_for`
    // down a tick at a time; here it has simply run out.)
    assert!(the(&mut animals, id).wary_for >= HUSH_SECONDS - 0.01, "the hush is shorter than a silence");
    the(&mut animals, id).wary_for = 0.0;
    frog(the(&mut animals, id), &[], &quiet(), &world, &mut rng);
    assert_eq!(the(&mut animals, id).attitude, Attitude::Easy, "the frog never sang again");
}

/// **Whenever its last thought fell, a frog a player walks up to goes quiet
/// well before it bolts.** Forty frogs, forty sets of dice for when each
/// thinks, and a walker coming straight at every one: the hush has to come
/// further off than the frog's ears alone would have caught the walker,
/// which is what `frog_would_hush` is for. Without it, thirty of the forty
/// went quiet only five to seven blocks off, one at five with the walker on
/// top of it, and one bolted for the water without going quiet at all.
#[test]
fn a_frog_a_player_walks_up_to_goes_quiet_well_before_it_bolts_whenever_it_last_thought() {
    let world = meadow(30);
    const WALK: f32 = 4.3;
    const DT: f32 = 0.05;
    for seed in 0..40 {
        let mut animals = Animals::seeded(seed);
        animals.hold_spawning();
        let id = animals.spawn(Species::Frog, (0.5, 21.0, 0.5)).expect("frog");
        // ...and from forty starting places a little apart, so that where
        // the listen falls on the walk (once a half second, counted from the
        // frog's birth) is not the same for all of them either.
        let mut player = 20.5 + (seed as f32 * 0.37) % 2.5;
        let mut hushed_at = None;
        for _ in 0..120 {
            animals.step(&world, &[(1, (player, 21.0, 0.5))], DT, 0.9);
            let frog = animals.find(id).expect("frog");
            if let EntityKind::Animal { attitude: Attitude::Alert, .. } = frog.state().kind {
                hushed_at = Some((player - frog.at().0).hypot(0.5 - frog.at().2));
                break;
            }
            player -= WALK * DT;
        }
        let distance = hushed_at.unwrap_or_else(|| panic!("seed {seed}: the frog never went quiet for a walker"));
        assert!(
            distance > Species::Frog.hearing(),
            "seed {seed}: the frog only went quiet with the walker {distance:.1} blocks off, inside what its ears alone hear"
        );
    }
}

#[test]
fn a_frog_goes_quiet_for_a_wolf_passing_the_marsh_that_would_never_eat_it() {
    let world = meadow_with_a_pond(30, 4);
    let mut animals = Animals::seeded(22);
    let frog_id = animals.spawn(Species::Frog, (2.5, 21.0, 0.5)).expect("frog");
    animals.spawn(Species::Wolf, (2.5, 21.0, 10.5)).expect("wolf");
    for _ in 0..40 {
        animals.step(&world, &far_off(), 0.05, 0.0);
    }
    let frog = animals.find(frog_id).expect("frog");
    let EntityKind::Animal { attitude, .. } = frog.state().kind else {
        panic!("a frog that is not an animal");
    };
    assert_eq!(attitude, Attitude::Alert, "the chorus sang on with a wolf ten blocks along the bank");
    assert!(!Species::Wolf.hunts(Species::Frog), "the wolf is a frog's hunter now, and this says nothing");
}

#[test]
fn a_beaver_goes_to_moving_water_and_lays_a_stick_in_it() {
    let world = meadow_with_a_pond(24, 6);
    let mut animals = Animals::seeded(14);
    let id = animals.spawn(Species::Beaver, (0.5, 21.0, 0.5)).expect("beaver");
    let moving = (8, 21, 0);
    animals.hear_running_water([moving]);
    let mut laid = Vec::new();
    for _ in 0..600 {
        animals.step(&world, &far_off(), 0.05, NOON);
        laid.extend(animals.take_edits());
        if !laid.is_empty() {
            break;
        }
        // The water keeps moving until something stops it.
        animals.hear_running_water([moving]);
    }
    assert_eq!(laid, [Edit::Dam(moving)], "the beaver did nothing about the moving water");
    let beaver = animals.find(id).expect("beaver");
    assert!(beaver.afloat || beaver.at().0 > 5.0, "the beaver built from the dry bank");
}

#[test]
fn a_beaver_on_the_water_dives_when_frightened_and_on_the_bank_runs_for_the_water() {
    let world = meadow_with_a_pond(24, 6);
    let mut animals = Animals::seeded(15);
    let swimming = animals.spawn(Species::Beaver, (9.5, 20.5, 0.5)).expect("beaver");
    for _ in 0..20 {
        animals.step(&world, &far_off(), 0.05, NOON);
    }
    let beaver = animals.find_mut_for_test(swimming).expect("beaver");
    assert!(beaver.afloat, "a beaver in the pond is not swimming");
    assert!(plunge(beaver, &world, 0.0));
    assert!(beaver.under_for > 0.0, "a frightened beaver in the water stayed on top");
    let surface = beaver.at().1;
    for _ in 0..30 {
        walk(animals.find_mut_for_test(swimming).expect("beaver"), &world, 0.05);
    }
    assert!(animals.find(swimming).expect("beaver").at().1 < surface - 0.3, "the dive did not go down");
    // On the bank, the bolt is toward the water, not away from the fright.
    let banked = animals.spawn(Species::Beaver, (3.5, 21.0, 0.5)).expect("beaver");
    let beaver = animals.find_mut_for_test(banked).expect("beaver");
    // Frightened from the water side: away would be west, the water is east.
    assert!(plunge(beaver, &world, std::f32::consts::PI));
    assert!(beaver.wants_yaw.cos() > 0.5, "a beaver on the bank ran away from the water");
}

#[test]
fn a_beaver_frightened_at_the_top_of_its_bob_still_goes_under() {
    // A floating beaver's middle crosses the surface as it bobs, so on
    // some ticks nothing asked at its middle says it is in the water.
    // The fright that lands on one of those used to send it paddling
    // across its own pond "to the water".
    //
    // A floating body no longer bobs (`FLOAT_GAIN`), so the moment is put
    // together by hand: a beaver come up from a dive a little proud of the
    // water, its middle over the surface and its feet still in it.
    let world = meadow_with_a_pond(24, 6);
    let mut animals = Animals::seeded(15);
    let id = animals.spawn(Species::Beaver, (9.5, 20.5, 0.5)).expect("beaver");
    animals.step(&world, &far_off(), 0.05, NOON);
    let beaver = animals.find_mut_for_test(id).expect("beaver");
    beaver.position.1 = 22.05 - f64::from(Species::Beaver.height() * 0.5);
    beaver.afloat = false;
    assert!(!in_liquid(&world, beaver.position, Species::Beaver), "the beaver's middle is still in the water, so this says nothing");
    assert!(plunge(beaver, &world, 0.0));
    assert!(beaver.under_for > 0.0, "a beaver at the top of its bob swam for the water it was in");
}

#[test]
fn a_duck_on_its_pond_floats_on_it_and_dabbles() {
    let world = meadow_with_a_pond(24, 4);
    let mut animals = Animals::seeded(16);
    let id = animals.spawn(Species::Duck, (10.5, 21.6, 0.5)).expect("duck");
    animals.find_mut_for_test(id).expect("duck").home = Some((10.5, 0.5));
    let mut dabbled = false;
    for _ in 0..800 {
        animals.step(&world, &far_off(), 0.05, NOON);
        let duck = animals.find(id).expect("duck");
        if let EntityKind::Animal { attitude, .. } = duck.state().kind {
            dabbled |= attitude == Attitude::Feeding && duck.afloat;
            // Its wings stay shut on the water, bob or no bob, unless it
            // is going somewhere by air: a duck flies home.
            let going = matches!(duck.mind, Mind::Flee | Mind::Homing | Mind::Soar);
            assert!(attitude != Attitude::Flying || going, "a duck bobbing on its pond at {:?} has its wings open ({:?})", duck.at(), duck.mind);
        }
    }
    // **Afloat in the last second, not on the last tick**: a duck sits on
    // the water with its middle at the surface and bobs, and at the top of
    // a bob its middle is out of it (`plunge`'s note) -- the last tick is
    // as likely to be a bob as not.
    let mut afloat = false;
    for _ in 0..20 {
        animals.step(&world, &far_off(), 0.05, NOON);
        afloat |= animals.find(id).expect("duck").afloat;
    }
    let duck = animals.find(id).expect("duck");
    assert!(afloat, "the duck is not on the water");
    assert!(duck.at().0 > 4.0, "the duck walked out of its pond");
    let middle = duck.at().1 + Species::Duck.height() * 0.5;
    assert!((20.8..22.4).contains(&middle), "the duck floats at {middle:.2}, not at the surface");
    assert!(dabbled, "the duck never put its head under");
}

#[test]
fn a_fox_that_kills_a_grouse_carries_it_off_and_drops_it_when_struck() {
    use primitive_shared::horse::TACK_CARRYING;
    let world = meadow(24);
    let mut animals = Animals::seeded(17);
    let grouse = animals.spawn(Species::Fowl, (1.6, 21.0, 0.5)).expect("grouse");
    let fox = animals.spawn(Species::Fox, (0.5, 21.0, 0.5)).expect("fox");
    {
        // The fox thinking now and the grouse not yet: the bite is settled
        // on the tick the fox first looks, before the grouse has seen it.
        let fox = animals.find_mut_for_test(fox).expect("fox");
        fox.yaw = 0.0;
        fox.quarry = Some(grouse);
        fox.next_thought = 0.0;
        fox.fed_for = 0.0;
        animals.find_mut_for_test(grouse).expect("grouse").next_thought = 5.0;
    }
    for _ in 0..20 {
        animals.step(&world, &far_off(), 0.05, NOON);
        if animals.find(grouse).is_none() {
            break;
        }
    }
    assert!(animals.find(grouse).is_none(), "the fox never caught the grouse beside it");
    let carrying = animals.find(fox).expect("fox").carrying;
    assert_eq!(carrying, Some(Carried::Kill(Species::Fowl)), "the fox ate the grouse where it fell");
    let EntityKind::Animal { tack, .. } = animals.find(fox).expect("fox").state().kind else {
        panic!("a fox that is not an animal");
    };
    assert!(tack & TACK_CARRYING != 0, "nobody watching can see the grouse in its jaws");
    // Hit on the way: the grouse goes down where the fox was.
    let at = animals.find(fox).expect("fox").at();
    let _ = animals.take_fallen();
    animals.strike(fox, (at.0 - 1.0, at.1 + 1.0, at.2), 3.0, 0.5);
    let dropped: Vec<Species> = animals.take_fallen().into_iter().map(|d| d.species).collect();
    assert_eq!(dropped, [Species::Fowl], "the fox kept the grouse when it was hit");
    assert_eq!(animals.find(fox).expect("fox").carrying, None);
}

#[test]
fn a_fox_with_a_kill_in_the_back_corner_of_a_hen_house_finds_the_door() {
    // Stone walls round a three-by-three floor, a roof on top, and one
    // door a cell wide in the middle of the west wall: the coop of the
    // scenario, where a fox making for its last open spot in a straight
    // line slid along the wall beside the door instead of through it.
    let world = meadow(24);
    for x in 0..5 {
        for z in 0..5 {
            let edge = x == 0 || x == 4 || z == 0 || z == 4;
            for y in 21..=22 {
                if edge && !(x == 0 && z == 2) {
                    world.put(x, y, z, BLOCK_STONE);
                }
            }
            world.put(x, 23, z, BLOCK_STONE);
        }
    }
    for corner in [(3.4, 1.4), (3.4, 3.6), (1.3, 1.3), (1.3, 3.7)] {
        let mut animals = Animals::seeded(5);
        let fox = animals.spawn(Species::Fox, (corner.0, 21.0, corner.1)).expect("fox");
        {
            let fox = animals.find_mut_for_test(fox).expect("fox");
            fox.carrying = Some(Carried::Kill(Species::Fowl));
            fox.fed_for = Species::Fox.fed_seconds();
            fox.next_thought = 0.0;
        }
        let mut out = false;
        for _ in 0..160 {
            animals.step(&world, &far_off(), 0.05, NOON);
            let at = animals.find(fox).expect("fox").at();
            if !(-0.3..5.3).contains(&at.0) || !(-0.3..5.3).contains(&at.2) {
                out = true;
                break;
            }
        }
        let at = animals.find(fox).expect("fox").at();
        assert!(out, "a fox with a grouse at {corner:?} in a hen house was still inside eight seconds later, at {at:?}");
    }
}

/// **...and finds its way in.** A fox that came up beside the door rather
/// than in front of it aimed straight at the bird, through the jamb, and
/// stood pressed into the stone while the grouse walked out past it: the
/// scenario of the open coop went red one run in three, always with the fox
/// at the wall a stride north or south of the doorway. From either side of
/// the door, close and a few strides back, it goes in and takes the bird.
#[test]
fn a_fox_beside_the_door_of_a_hen_house_goes_in_by_the_door_and_takes_the_grouse() {
    let world = meadow(24);
    for x in 0..5 {
        for z in 0..5 {
            let edge = x == 0 || x == 4 || z == 0 || z == 4;
            for y in 21..=22 {
                if edge && !(x == 0 && z == 2) {
                    world.put(x, y, z, BLOCK_STONE);
                }
            }
            world.put(x, 23, z, BLOCK_STONE);
        }
    }
    for start in [(-0.6, 3.5), (-0.6, 1.5), (-3.5, 3.9), (-3.5, 1.1)] {
        let mut animals = Animals::seeded(5);
        let grouse = animals.spawn(Species::Fowl, (3.6, 21.0, 3.6)).expect("grouse");
        let fox = animals.spawn(Species::Fox, (start.0, 21.0, start.1)).expect("fox");
        {
            let fox = animals.find_mut_for_test(fox).expect("fox");
            fox.fed_for = 0.0;
            fox.next_thought = 0.0;
        }
        let mut caught = false;
        for _ in 0..200 {
            // The bird sits in its corner: what is under test is the fox's
            // way to it, not a grouse's luck.
            animals.find_mut_for_test(grouse).expect("grouse").next_thought = 5.0;
            animals.step(&world, &far_off(), 0.05, NOON);
            if animals.find(grouse).is_none() {
                caught = true;
                break;
            }
        }
        let at = animals.find(fox).expect("fox").at();
        assert!(caught, "a fox starting at {start:?} beside a hen house's door never reached the grouse; it is at {at:?}");
    }
}

#[test]
fn a_fox_takes_meat_left_out_and_leaves_meat_by_a_fire_or_under_a_nose() {
    let world = meadow(24);
    let mut animals = Animals::seeded(18);
    let id = animals.spawn(Species::Fox, (0.5, 21.0, 0.5)).expect("fox");
    let mut rng = Rng::seeded(18);
    let meat = [(1.0, 21.1, 0.5)];
    let (mut edits, mut taken) = (Vec::new(), Vec::new());
    let mut wild = Wild { season: Season::Summer, meat: &meat, running: &[], edits: &mut edits, taken: &mut taken };
    // Somebody standing beside it by day: left alone.
    fox(the(&mut animals, id), &[figure((3.0, 21.0, 0.5), 0.0)], &quiet(), &world, &mut rng, NOON, &mut wild);
    assert!(wild.taken.is_empty(), "a fox took meat from under a person's nose at noon");
    // Nobody near: taken.
    fox(the(&mut animals, id), &[], &quiet(), &world, &mut rng, NOON, &mut wild);
    assert_eq!(wild.taken.as_slice(), [(id, meat[0])], "a fox left meat nobody was minding");
    // The tick loop found it there: the fox is carrying it.
    animals.fox_took(id, Some(primitive_shared::types::BLOCK_RAW_MEAT));
    assert!(matches!(animals.find(id).expect("fox").carrying, Some(Carried::Meat(_))));
}

#[test]
fn a_winter_bear_is_found_only_asleep_under_a_roof() {
    let world = meadow(80);
    let mut animals = Animals::seeded(19);
    animals.season = Season::Winter;
    // Only bears: every other species' weight is nothing, which is what a
    // spawner asked for a bear and nothing else would see. Done by hand:
    // the meadow has no roof, so a bear drawn here is not put down.
    for _ in 0..400 {
        animals.populate(&world, &[(1, (0.5, 21.0, 0.5))], false);
    }
    assert!(
        animals.animals.iter().all(|a| a.species != Species::Bear || a.denned),
        "a bear walking about in the winter"
    );
    assert!(
        !animals.animals.iter().any(|a| a.species == Species::Bear),
        "a bear denned in an open meadow"
    );
}

#[test]
fn a_resting_herd_lies_down_and_a_bird_never_does() {
    let mut rng = Rng::seeded(7);
    let lying = (0..400).filter(|_| rest(Species::Deer, &mut rng) == Attitude::Resting).count();
    assert!((160..320).contains(&lying), "a deer lay down {lying} times in 400 rests");
    for species in [Species::Fowl, Species::Duck, Species::Gull, Species::Frog, Species::Crab] {
        assert!((0..50).all(|_| rest(species, &mut rng) == Attitude::Dozing), "a {} lay down", species.name());
    }
}

#[test]
fn a_bear_hears_a_creeper_at_arms_length_and_a_walker_across_the_den() {
    // The rule `WAKES_PER_LOUDNESS` is written for, as distances.
    let creeping = 0.3 * WAKES_PER_LOUDNESS;
    let walking = 1.0 * WAKES_PER_LOUDNESS;
    assert!(creeping < 1.6, "a creeping player wakes a bear at {creeping} blocks");
    assert!(walking > 4.0, "a walking player can stand {walking} blocks from a sleeping bear");
}

#[test]
fn only_the_water_three_come_from_the_bank_and_none_of_them_in_winter() {
    let banked: Vec<&str> = Species::ALL.iter().copied().filter(|&s| from_the_bank(s)).map(Species::name).collect();
    assert_eq!(banked, ["beaver", "duck", "frog"]);
    for species in Species::ALL.iter().copied().filter(|&s| from_the_bank(s)) {
        assert!(!in_season(species, Season::Winter), "a {} in winter", species.name());
        assert!(in_season(species, Season::Spring));
    }
}

/// The meadow with a pond `depth` deep from `x = 4` eastward, its surface
/// cell at y = 21 (drawn a twelfth under y = 22) and stone under its bed.
fn meadow_with_a_deep_pond(depth: i32) -> TestWorld {
    let world = meadow(24);
    for z in -24..=24 {
        for x in 4..=24 {
            world.put(x, 21 - depth, z, BLOCK_STONE);
            for y in (22 - depth)..=21 {
                world.put(x, y, z, BLOCK_WATER);
            }
        }
    }
    world
}

/// Where the drawn surface of `meadow_with_a_deep_pond` is.
fn deep_pond_surface() -> f32 {
    21.0 + primitive_shared::fluid::surface_height(BLOCK_WATER)
}

#[test]
fn a_duck_left_alone_on_its_pond_floats_still_rather_than_bouncing() {
    // The water was a switch: `BUOYANCY` while the middle was in a liquid
    // cell, a bird's landing sink the tick it was not. A duck on a still
    // pond bounced four tenths of a block at nearly two beats a second and
    // fell out of `afloat` -- and so out of `Swimming` on the client -- for
    // most of every bounce.
    let world = meadow_with_a_deep_pond(4);
    let mut animals = Animals::seeded(16);
    let id = animals.spawn(Species::Duck, (10.5, 21.6, 0.5)).expect("duck");
    the(&mut animals, id).home = Some((10.5, 0.5));
    for _ in 0..60 {
        animals.step(&world, &far_off(), 0.05, NOON);
    }
    let (mut low, mut high, mut dry_ticks) = (f32::MAX, f32::MIN, 0);
    for _ in 0..200 {
        animals.step(&world, &far_off(), 0.05, NOON);
        let duck = animals.find(id).expect("duck");
        low = low.min(duck.at().1);
        high = high.max(duck.at().1);
        dry_ticks += usize::from(!duck.afloat);
    }
    assert!(high - low < 0.05, "a duck on a still pond went up and down {:.2} of a block", high - low);
    assert_eq!(dry_ticks, 0, "a duck sitting on its pond was not afloat for {dry_ticks} ticks of 200");
    let middle = animals.find(id).expect("duck").at().1 + Species::Duck.height() * 0.5;
    assert!((middle - deep_pond_surface()).abs() < 0.2, "the duck rests with its middle at {middle:.2}, not at the surface");
}

#[test]
fn a_duck_put_up_off_a_deep_pond_climbs_away_and_never_goes_under() {
    // A grouse's and a duck's flight was held over what they could *stand*
    // on, which over a pond is the bed: a duck flushed off a pond six deep
    // flew three blocks down to the mud with its wings open, and off one
    // three deep it skimmed half a block under the surface before it rose.
    //
    // **Which way it was facing decided it**, which is why the owner saw it
    // as random: a duck facing the bank it was put up from read the grass
    // five blocks down its nose (`flight_floor`'s look-ahead) and climbed
    // over it; one facing open water read only the bed.
    for (depth, facing) in [2, 3, 6].into_iter().flat_map(|d| [0.0, std::f32::consts::FRAC_PI_2, std::f32::consts::PI].map(|f| (d, f))) {
        let world = meadow_with_a_deep_pond(depth);
        let mut animals = Animals::seeded(16);
        let id = animals.spawn(Species::Duck, (10.5, 21.6, 0.5)).expect("duck");
        the(&mut animals, id).home = Some((10.5, 0.5));
        for _ in 0..100 {
            animals.step(&world, &far_off(), 0.05, NOON);
        }
        let duck = the(&mut animals, id);
        (duck.yaw, duck.wants_yaw) = (facing, facing);
        let surface = deep_pond_surface();
        let (mut frightened, mut lowest, mut highest) = (false, f32::MAX, f32::MIN);
        for t in 0..200 {
            // A player walking down to the water's edge.
            let walker = ((-6.0 + t as f32 * 0.25).min(4.0), 21.0, 0.5);
            animals.step(&world, &[(1, walker)], 0.05, NOON);
            let duck = animals.find(id).expect("duck");
            frightened |= duck.mind == Mind::Flee;
            if frightened {
                let middle = duck.at().1 + Species::Duck.height() * 0.5;
                lowest = lowest.min(middle - surface);
                highest = highest.max(duck.at().1 - surface);
            }
        }
        assert!(frightened, "the duck on a pond {depth} deep never saw the player");
        assert!(lowest > -0.3, "a duck put up off a pond {depth} deep went {:.2} under its surface", -lowest);
        assert!(highest > 2.5, "a duck put up off a pond {depth} deep only got {highest:.2} over the water");
    }
}

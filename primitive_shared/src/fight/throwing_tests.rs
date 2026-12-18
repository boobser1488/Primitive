use super::*;
use crate::archery::{Flight, Landed};
use crate::types as t;

#[test]
fn a_stone_a_stick_a_bone_and_a_knife_can_be_thrown() {
    for thing in [t::BLOCK_PEBBLE, t::BLOCK_FLINT, t::BLOCK_STICK, t::BLOCK_BONE, t::BLOCK_FLINT_KNIFE, t::BLOCK_IRON_KNIFE] {
        let throw = throwable(thing).unwrap_or_else(|| panic!("{} cannot be thrown", t::block_name(thing)));
        assert!(throw.speed > 8.0 && throw.speed < 25.0, "{} leaves the hand at {}", t::block_name(thing), throw.speed);
        assert!(throw.spin > 0.0, "{} does not turn over", t::block_name(thing));
    }
}

#[test]
fn a_log_a_block_and_a_full_jug_are_carried_not_thrown() {
    for heavy in [t::BLOCK_LOG, t::BLOCK_STONE, t::BLOCK_COBBLESTONE, t::BLOCK_PLANKS, t::BLOCK_JUG_WATER, t::BLOCK_IRON_CUIRASS] {
        assert!(throwable(heavy).is_none(), "{} can be thrown", t::block_name(heavy));
    }
    // ...nor an arrow (the bow's), nor a flame.
    assert!(throwable(crate::arms::BLOCK_FLINT_ARROW).is_none());
    assert!(throwable(t::BLOCK_TORCH_LIT).is_none());
    // Nothing the table can name is thrown at more than the arm's speed or
    // heavier than the hand takes.
    for def in crate::blocks::BLOCKS {
        if let Some(throw) = throwable(def.id) {
            assert!(throw.weight <= MOST_THROWN_KG, "{} weighs {}", def.name, throw.weight);
            assert!(throw.speed <= ARM_SPEED && throw.speed.is_finite(), "{}", def.name);
        }
    }
}

#[test]
fn a_light_thing_flies_further_and_a_heavy_one_lands_harder() {
    let pebble = throwable(t::BLOCK_PEBBLE).unwrap();
    let stick = throwable(t::BLOCK_STICK).unwrap();
    assert!(pebble.speed > stick.speed);
    // Thrown at the same angle over flat ground, by the arrow's own flight.
    let range = |throw: Throw| {
        let (s, c) = std::f32::consts::FRAC_PI_4.sin_cos();
        let mut flight = Flight::loose((0.0, 10.0, 0.0), (c, s, 0.0), throw.speed).unwrap();
        let floor = |_: i32, y: i32, _: i32| Some(if y < 10 { t::BLOCK_STONE } else { t::BLOCK_AIR });
        match flight.fly(10.0, (0.0, 0.0), floor, |_, _| None::<((), f32)>) {
            Some(Landed::Block { at, .. }) => at.0,
            other => panic!("a throw came down as {other:?}"),
        }
    };
    let (far, near) = (range(pebble), range(stick));
    assert!(far > 18.0, "a pebble carried {far} blocks");
    assert!(near > 6.0 && near < far * 0.6, "a stick carried {near} against a pebble's {far}");
    // ...and the heavier blow on arrival.
    let pebble_hits = thrown_damage(t::BLOCK_PEBBLE, pebble.speed);
    let stick_hits = thrown_damage(t::BLOCK_STICK, stick.speed);
    assert!(stick_hits > pebble_hits, "a stick lands {stick_hits} and a pebble {pebble_hits}");
    assert!(pebble_hits > 1.0, "a pebble lands {pebble_hits}");
}

#[test]
fn nothing_thrown_hits_harder_than_it_would_have_held() {
    for def in crate::blocks::BLOCKS {
        if let Some(throw) = throwable(def.id) {
            let thrown = thrown_damage(def.id, throw.speed);
            let held = crate::combat::person_damage(Some(def.id));
            assert!(thrown <= held + 1e-6, "{} thrown hits {thrown}, held {held}", def.name);
        }
    }
    assert_eq!(thrown_damage(t::BLOCK_PEBBLE, f32::NAN), 0.0);
    assert_eq!(thrown_damage(t::BLOCK_PEBBLE, -3.0), 0.0);
    // A berry flies, and lands for nothing; a knife lands as a knife.
    let berries = throwable(t::BLOCK_BERRIES).expect("berries are a handful");
    assert_eq!(thrown_damage(t::BLOCK_BERRIES, berries.speed), 0.0);
    let knife = throwable(t::BLOCK_FLINT_KNIFE).unwrap();
    assert!(thrown_damage(t::BLOCK_FLINT_KNIFE, knife.speed) > 1.5);
}

#[test]
fn a_longer_hold_throws_faster_up_to_the_whole_throw_and_never_past_it() {
    let pebble = throwable(t::BLOCK_PEBBLE).unwrap();
    let mut last = 0.0;
    for tenth in 0..=10 {
        let speed = speed_at(pebble.speed, charge(tenth as f32 / 10.0));
        assert!(speed > last, "a hold of {tenth} tenths threw at {speed}, no faster than {last}");
        last = speed;
    }
    assert!((speed_at(pebble.speed, 1.0) - pebble.speed).abs() < 1e-5, "a whole throw is not the throw");
    assert!((speed_at(pebble.speed, 0.0) - LEAST_SPEED).abs() < 1e-5);
    // Past a second is a second; a hostile power is clamped, not obeyed.
    assert_eq!(charge(5.0), 1.0);
    assert_eq!(charge(f32::NAN), 0.0);
    assert_eq!(speed_at(pebble.speed, 40.0), pebble.speed);
    assert_eq!(speed_at(pebble.speed, f32::INFINITY), LEAST_SPEED);
    assert_eq!(speed_at(pebble.speed, -1.0), LEAST_SPEED);
    // A tap is a drop: under a frame of a slow phone is under the floor.
    assert!(charge(0.1) < DROPS_BELOW);
    assert!(charge(0.2) >= DROPS_BELOW);
}

/// The angle between two directions, in degrees.
fn degrees_between(a: (f32, f32, f32), b: (f32, f32, f32)) -> f32 {
    let dot = a.0 * b.0 + a.1 * b.1 + a.2 * b.2;
    let la = (a.0 * a.0 + a.1 * a.1 + a.2 * a.2).sqrt();
    let lb = (b.0 * b.0 + b.1 * b.1 + b.2 * b.2).sqrt();
    (dot / (la * lb)).clamp(-1.0, 1.0).acos().to_degrees()
}

#[test]
fn a_whole_throw_strays_three_degrees_at_most_a_weak_one_none_and_every_way_round() {
    for aim in [(1.0, 0.0, 0.0), (0.3, 0.4, -0.8), (0.0, 1.0, 0.0), (0.0, -2.0, 0.0), (5.0, 1.0, 2.0)] {
        let mut widest: f32 = 0.0;
        let mut ways = [false; 4];
        for i in 0..400 {
            let out = (i % 20) as f32 / 19.0;
            let round = (i / 20) as f32 / 20.0;
            let thrown = scattered(aim, 1.0, out, round);
            let off = degrees_between(aim, thrown);
            assert!(off <= SCATTER_DEGREES + 1e-3, "a whole throw along {aim:?} strayed {off} degrees");
            // The same length: the speed is the flight's, not the stray's.
            let length = |v: (f32, f32, f32)| (v.0 * v.0 + v.1 * v.1 + v.2 * v.2).sqrt();
            assert!((length(thrown) - length(aim)).abs() < 1e-3, "a stray changed the throw's length");
            widest = widest.max(off);
            // Which quarter round the line it went.
            if out > 0.5 {
                ways[((round * 4.0) as usize).min(3)] = true;
            }
        }
        assert!(widest > SCATTER_DEGREES * 0.95, "a whole throw along {aim:?} never strayed past {widest}");
        assert!(ways.iter().all(|&w| w), "a whole throw along {aim:?} strayed only some ways: {ways:?}");
        // Half a throw, half the stray; a weak one, none.
        for i in 0..50 {
            let half = degrees_between(aim, scattered(aim, 0.5, 1.0, i as f32 / 50.0));
            assert!((half - SCATTER_DEGREES * 0.5).abs() < 0.05, "half a throw strayed {half}");
            assert!(degrees_between(aim, scattered(aim, 0.0, 1.0, i as f32 / 50.0)) < 0.05);
        }
    }
    // A power or a roll that is not a number strays nothing; an aim of no
    // length stays one.
    assert!(degrees_between((1.0, 0.0, 0.0), scattered((1.0, 0.0, 0.0), f32::NAN, 1.0, 0.3)) < 0.05);
    assert!(degrees_between((1.0, 0.0, 0.0), scattered((1.0, 0.0, 0.0), 1.0, f32::NAN, f32::NAN)) < 0.05);
    assert!(degrees_between((1.0, 0.0, 0.0), scattered((1.0, 0.0, 0.0), 50.0, 1.0, 0.0)) <= SCATTER_DEGREES + 1e-3);
    assert_eq!(scattered((0.0, 0.0, 0.0), 1.0, 1.0, 0.5), (0.0, 0.0, 0.0));
}

#[test]
fn a_thrown_thing_comes_to_rest_on_the_near_side_of_what_it_hit() {
    // Into a wall at x = 5, going east: it rests west of the face.
    let at = comes_to_rest((5.12, 10.5, 0.5), (12.0, -1.0, 0.0));
    assert!(at.0 < 5.0, "it rests at {} -- inside the wall", at.0);
    assert!(at.0 > 4.4);
    // Still: nowhere to come back from.
    assert_eq!(comes_to_rest((1.0, 2.0, 3.0), (0.0, 0.0, 0.0)), (1.0, 2.0, 3.0));
}

#[test]
fn a_knife_or_an_axe_thrown_hard_into_wood_sticks_and_a_stone_never_does() {
    let blades = [
        t::BLOCK_FLINT_KNIFE,
        t::BLOCK_COPPER_KNIFE,
        t::BLOCK_BRONZE_KNIFE,
        t::BLOCK_IRON_KNIFE,
        t::BLOCK_STONE_AXE,
        t::BLOCK_COPPER_AXE,
        t::BLOCK_BRONZE_AXE,
        t::BLOCK_IRON_AXE,
    ];
    for blade in blades {
        let whole = throwable(blade).unwrap_or_else(|| panic!("{} cannot be thrown", t::block_name(blade))).speed;
        assert!(sticks(blade, false, whole), "{} thrown as hard as an arm goes did not stick", t::block_name(blade));
        assert!(!sticks(blade, true, whole), "{} stuck in stone", t::block_name(blade));
        assert!(!sticks(blade, false, LEAST_SPEED), "{} stuck from a toss at the feet", t::block_name(blade));
    }
    for not_a_blade in [t::BLOCK_PEBBLE, t::BLOCK_FLINT, t::BLOCK_STICK, t::BLOCK_BONE] {
        assert!(!sticks(not_a_blade, false, 20.0), "{} stuck", t::block_name(not_a_blade));
    }
    assert!(!sticks(t::BLOCK_IRON_KNIFE, false, f32::NAN), "a speed that is not a number stuck a knife");
}

#[test]
fn a_hold_of_half_a_second_sticks_a_knife_but_an_axe_wants_more() {
    let knife = throwable(t::BLOCK_IRON_KNIFE).unwrap().speed;
    let axe = throwable(t::BLOCK_IRON_AXE).unwrap().speed;
    let half = charge(0.5);
    assert!(sticks(t::BLOCK_IRON_KNIFE, false, speed_at(knife, half)));
    assert!(!sticks(t::BLOCK_IRON_AXE, false, speed_at(axe, half)), "an axe at half a hold stuck: it should be a decision how hard to throw it");
}

/// "доработай втыкание ножа в стволы ... чтобы не висел в воздухе": a blade
/// is stopped at the cell's wall, and a bough is a post narrower than its
/// cell, so it has to be carried on to the bark. A whole log's wall *is*
/// its bark, and the blade goes in where it always did.
#[test]
fn a_knife_in_a_thin_trunk_is_in_the_bark_and_in_a_log_where_it_always_was() {
    use crate::archery::BITES_IN;
    let cell = (10, 40, 10);
    let wall = (f64::from(cell.0) + f64::from(BITES_IN), 40.5, 10.5);
    let air = |_: i32, _: i32, _: i32| t::BLOCK_AIR;

    let log = stuck_point(wall, (1.0, 0.0, 0.0), cell, t::BLOCK_LOG, air).expect("a log is all wood");
    assert!((log.0 - wall.0).abs() < 1e-4, "a knife in a log moved from its wall to {log:?}");

    let bough = t::BLOCK_BOUGH;
    let (lo, _) = crate::geometry::block_box(bough, cell.0, cell.1, cell.2).expect("a bough has wood");
    assert!(lo[0] > cell.0 as f32 + 0.05, "this bough is not narrower than its cell, so it proves nothing");
    let at = stuck_point(wall, (1.0, 0.0, 0.0), cell, bough, air).expect("thrown at its middle, it meets the bough");
    let bark = f64::from(lo[0]);
    assert!(
        (at.0 - (bark + f64::from(BITES_IN))).abs() < 1e-3,
        "the knife is at {} and the bark at {bark}: it hangs off the trunk",
        at.0
    );

    // Past the post's side, close by the cell's corner: nothing to go into.
    let corner = (f64::from(cell.0) + f64::from(BITES_IN), 40.5, f64::from(cell.2) + 0.02);
    assert!(stuck_point(corner, (1.0, 0.0, 0.0), cell, bough, air).is_none(), "a knife stuck in the air beside a bough");
}

/// "улью насрать что я в него кидаю камни": a pebble of any rock the ground
/// is made of, thrown as hard as a hand throws it, is a blow -- and a hive
/// it lands on is stirred, not ignored.
#[test]
fn a_pebble_of_every_rock_thrown_at_a_hive_stirs_it() {
    use crate::ground::{Form, ROCKS};
    for rock in ROCKS {
        let pebble = rock.form(Form::Pebble);
        let speed = throwable(pebble).unwrap_or_else(|| panic!("{} cannot be thrown", t::block_name(pebble))).speed;
        let damage = thrown_damage(pebble, speed);
        assert!(
            damage >= crate::bees::MIN_STIRRING_DAMAGE,
            "{} hits for {damage}, softer than a hive notices",
            t::block_name(pebble)
        );
        let hit = crate::bees::thrown_at(t::BLOCK_WILD_HIVE, t::block_weight(pebble), damage, false, 20.0);
        assert!(hit.stings > 0 || hit.combs > 0, "a hive did nothing when hit by {}", t::block_name(pebble));
    }
}

/// "бросал предметы в пещере наверх ... скользили вверх и исчезали в
/// блоках": thrown up so that it meets a side wall at a graze, a thing comes
/// to rest in the air in front of the wall, clear of the rock -- not inside
/// it, where the item physics pushed it up the wall into the ceiling.
#[test]
fn a_thing_thrown_up_a_cave_wall_at_a_graze_comes_to_rest_in_front_of_the_wall() {
    use crate::archery::BITES_IN;
    let cell = (10, 40, 10);
    // Going nearly straight up and a little toward +x, into the wall's -x face.
    let velocity = (1.5f32, 14.0, 0.0);
    let speed = (velocity.0 * velocity.0 + velocity.1 * velocity.1).sqrt();
    let bite = f64::from(BITES_IN / speed);
    let entry = (f64::from(cell.0), 40.4, 10.5);
    let at = (entry.0 + f64::from(velocity.0) * bite, entry.1 + f64::from(velocity.1) * bite, entry.2);

    let old = comes_to_rest(at, velocity);
    assert!(old.0 > f64::from(cell.0) - 0.1, "the old rest was already clear of the wall ({old:?}), so this proves nothing");

    let rest = comes_to_rest_off(at, velocity, cell);
    assert!(
        rest.0 <= f64::from(cell.0) - BOUNCES_BACK + 1e-9,
        "the thing came to rest at {rest:?}, inside or against the wall at x = {}",
        cell.0
    );
    // ...and at the height it met the wall, not shoved up or down it.
    assert!((rest.1 - entry.1).abs() < 0.05, "it moved along the wall to {rest:?}");
}

/// Where a whole throw from a standing eye at `degrees` over flat ground
/// comes down, in blocks from the thrower's feet: the arrow's own flight, as
/// the server flies it, with the eye at `geometry::EYE_HEIGHT` over a floor
/// of stone.
fn spear_carry(speed: f32, degrees: f32) -> f64 {
    let ground = 10;
    let eye = (0.0, f64::from(ground) + f64::from(crate::geometry::EYE_HEIGHT), 0.0);
    let (s, c) = degrees.to_radians().sin_cos();
    let mut flight = Flight::loose(eye, (c, s, 0.0), speed).expect("a throw");
    let floor = |_: i32, y: i32, _: i32| Some(if y < ground { t::BLOCK_STONE } else { t::BLOCK_AIR });
    match flight.fly(10.0, (0.0, 0.0), floor, |_, _| None::<((), f32)>) {
        Some(Landed::Block { at, .. }) => at.0,
        other => panic!("a spear came down as {other:?}"),
    }
}

/// "пусть ... метается далеко": a hunter's spear carries thirty to fifty
/// metres; the game's arc is steeper than the world's, and the band asked
/// for is thirty to forty blocks at a strong throw of thirty-five to
/// forty-five degrees. See `SPEAR_SPEED`.
#[test]
fn a_whole_spear_throw_at_forty_degrees_carries_thirty_to_forty_blocks() {
    for spear in [t::BLOCK_FLINT_SPEAR, t::BLOCK_BONE_SPEAR, t::BLOCK_COPPER_SPEAR, t::BLOCK_BRONZE_SPEAR, t::BLOCK_IRON_SPEAR] {
        let throw = throwable(spear).unwrap_or_else(|| panic!("{} cannot be thrown", t::block_name(spear)));
        let whole = speed_at(throw.speed, charge(FULL_CHARGE_SECONDS));
        for degrees in [35.0, 40.0, 45.0] {
            let carry = spear_carry(whole, degrees);
            assert!((30.0..=40.0).contains(&carry), "{} at {degrees} degrees carried {carry:.1} blocks", t::block_name(spear));
        }
    }
    // ...which is the spear's own speed, and not what its weight would leave a
    // flick of the wrist: thrown as a stick of its weight it goes a third as far.
    let stick = ARM_SPEED / (1.0 + t::block_weight(t::BLOCK_FLINT_SPEAR) / ARM_KG).sqrt();
    assert!(spear_carry(stick, 40.0) < 12.0, "a spear thrown as a stick of its weight is not the short throw it was");
}

#[test]
fn a_spear_flies_point_first_and_does_not_turn_over() {
    for spear in [t::BLOCK_FLINT_SPEAR, t::BLOCK_IRON_SPEAR, t::BLOCK_BONE_SPEAR] {
        let throw = throwable(spear).unwrap_or_else(|| panic!("{} cannot be thrown", t::block_name(spear)));
        assert_eq!(throw.spin, 0.0, "{} tumbles", t::block_name(spear));
        assert_eq!(throw.speed, SPEAR_SPEED);
    }
    // ...and everything else flung by the hand still does.
    assert!(throwable(t::BLOCK_FLINT_KNIFE).unwrap().spin > 0.0);
}

#[test]
fn a_thrown_spear_stands_in_wood_and_earth_and_rings_off_stone() {
    for spear in [t::BLOCK_FLINT_SPEAR, t::BLOCK_BONE_SPEAR, t::BLOCK_COPPER_SPEAR, t::BLOCK_BRONZE_SPEAR, t::BLOCK_IRON_SPEAR] {
        let whole = throwable(spear).unwrap().speed;
        // Arriving at the end of its furthest throw, slower than it left.
        let arriving = whole * 0.85;
        for soft in [t::BLOCK_LOG, t::BLOCK_DIRT, t::BLOCK_GRASS, t::BLOCK_SAND] {
            assert!(sticks_into(spear, soft, arriving), "{} did not stand in {}", t::block_name(spear), t::block_name(soft));
        }
        assert!(!sticks_into(spear, t::BLOCK_STONE, arriving), "{} stood in stone", t::block_name(spear));
        assert!(!sticks_into(spear, t::BLOCK_DIRT, LEAST_SPEED), "{} let fall at the feet stood up in the earth", t::block_name(spear));
    }
}

#[test]
fn a_thrown_spear_hits_an_animal_about_as_an_arrow_of_its_point_does_and_a_person_as_a_held_one() {
    use crate::arms::{arrow_damage, Head};
    for (spear, head) in [
        (t::BLOCK_BONE_SPEAR, Head::Bone),
        (t::BLOCK_FLINT_SPEAR, Head::Flint),
        (t::BLOCK_COPPER_SPEAR, Head::Copper),
        (t::BLOCK_BRONZE_SPEAR, Head::Bronze),
        (t::BLOCK_IRON_SPEAR, Head::Iron),
    ] {
        let thrown = thrown_at_animal(spear, SPEAR_SPEED);
        let arrow = arrow_damage(head, crate::arms::REFERENCE_SPEED);
        assert!((thrown / arrow - 1.0).abs() < 0.12, "{} thrown takes {thrown} off an animal, an arrow of its point {arrow}", t::block_name(spear));
        // Under the thrust it gives up the grip for.
        let thrust = crate::combat::MELEE_DAMAGE * crate::tools::SPEAR_THRUST * crate::tools::spear_head(spear);
        assert!(thrown < thrust * 0.6, "{} thrown hits as hard as it is driven", t::block_name(spear));
        // A lob lands softer than a throw.
        assert!(thrown_at_animal(spear, SPEAR_SPEED * 0.5) < thrown);
        // A person takes what a held spear gives, and no more.
        assert!(thrown_damage(spear, SPEAR_SPEED) <= crate::combat::person_damage(Some(spear)) + 1e-6);
    }
    assert_eq!(thrown_at_animal(t::BLOCK_FLINT_SPEAR, f32::NAN), 0.0);
    // Anything else is the same blow on an animal as on a person.
    assert_eq!(thrown_at_animal(t::BLOCK_PEBBLE, 20.0), thrown_damage(t::BLOCK_PEBBLE, 20.0));
}

#[test]
fn a_thing_thrown_at_a_slant_into_the_ground_hops_and_skids_on_the_way_it_was_going() {
    // **The owner's report**: "физика приземления предмета странная и не
    // реалистичная" -- a stick thrown across a meadow met the grass and was
    // a stick lying still, at full speed one tick and none the next. Off the
    // ground it comes up a little and goes on, slower, the way it went.
    let cell = (4, 10, 4);
    let velocity = (9.0, -6.0, 0.0);
    // Stopped a bite inside the cell's top, having come in from above.
    let at = (4.5, 11.0 - f64::from(crate::archery::BITES_IN) * 6.0 / 10.8, 4.5);
    let (x, y, z) = rebound_off(t::BLOCK_STICK, t::BLOCK_GRASS, at, velocity, cell);
    assert!(y > 0.0 && y < 6.0 * 0.5, "off the ground at {y} up: no hop, or a bounce of a ball");
    // ...and a hide thrown the same way does not come up at all.
    let (_, hide_up, _) = rebound_off(t::BLOCK_HIDE, t::BLOCK_GRASS, at, velocity, cell);
    assert_eq!(hide_up, 0.0, "a hide hopped off the grass");
    assert!(x > 0.0 && x < 9.0, "on along the ground at {x}: stopped dead, or not slowed at all");
    assert_eq!(z, 0.0, "it went off sideways");
}

#[test]
fn a_thing_thrown_square_at_a_wall_comes_back_off_it_slowly_and_falls() {
    // Flat into a wall's west face: the part into the face comes back cut
    // to the rebound, and nothing was going along it to keep.
    let cell = (8, 11, 4);
    let velocity = (12.0, 0.0, 0.0);
    let at = (8.0 + f64::from(crate::archery::BITES_IN), 11.5, 4.5);
    let (x, y, z) = rebound_off(t::BLOCK_PEBBLE, t::BLOCK_STONE, at, velocity, cell);
    assert!(x < 0.0 && x > -12.0 * 0.5, "off the wall at {x}: not back off it, or back at a ball's speed");
    assert_eq!((y, z), (0.0, 0.0), "a square blow sent it along the wall");
}

#[test]
fn a_ground_never_sends_a_skidding_thing_back_the_way_it_came() {
    // Friction stops a skid; a blow hard enough to take more than all of
    // the run takes all of it and no more.
    let cell = (4, 10, 4);
    let velocity = (1.0, -20.0, 0.5);
    let at = (4.5, 11.0 - f64::from(crate::archery::BITES_IN) * 20.0 / 20.03, 4.5);
    let (x, _, z) = rebound_off(t::BLOCK_PEBBLE, t::BLOCK_GRASS, at, velocity, cell);
    assert!(x.abs() < 1e-6 && z.abs() < 1e-6, "a steep blow sent it ({x}, {z}) along the ground");
}

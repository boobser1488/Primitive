
#[test]
fn a_fire_or_a_shut_door_keeps_the_night_off_a_sleeper_and_a_roof_only_halves_it() {
    use super::{found_asleep_odds, FOUND_IN_THE_OPEN, FOUND_UNDER_A_ROOF};
    let open = 0.0;
    let lean_to = crate::shelter::LEAN_TO_ENCLOSURE;
    let doorway = crate::comfort::HOME_ENCLOSURE;
    let shut = 1.0;
    assert_eq!(found_asleep_odds(open, false), FOUND_IN_THE_OPEN, "the open");
    assert_eq!(found_asleep_odds(lean_to, false), FOUND_UNDER_A_ROOF, "a lean-to with no fire");
    assert_eq!(
        found_asleep_odds(doorway, false),
        FOUND_UNDER_A_ROOF,
        "a room with a doorway and no door was taken for a shut one"
    );
    assert_eq!(found_asleep_odds(shut, false), 0.0, "a shut room let the night in");
    for enclosure in [open, lean_to, doorway, shut] {
        assert_eq!(found_asleep_odds(enclosure, true), 0.0, "a fire at {enclosure} kept nothing off");
    }
    // The two numbers the balance rests on, stated so moving either says
    // what it did: a roof is better than the open, and the open is a bet
    // rather than a sentence.
    const { assert!(FOUND_UNDER_A_ROOF < FOUND_IN_THE_OPEN) };
    const { assert!(FOUND_IN_THE_OPEN < 1.0, "a night in the open with no fire became certain death") };
}

#[test]
fn breaking_a_body_gives_nothing_and_the_knife_gives_everything() {
    // **The rule that makes butchering the only way to eat what you
    // killed.** A carcass used to come apart under the fist for one
    // cut of meat, and that single line undid the whole mechanism:
    // the blade, the order of the cuts and the choice between
    // hide-first and meat-now were an option for players who felt
    // like doing it properly, and punching the deer was faster.
    //
    // Every body in the world now drops nothing when it is broken,
    // and every body still gives its full table under a knife -- but a
    // hare, a bird and a fox come up *whole* (`carcass::carried_whole`):
    // the fist lifts them, and the knife still has every cut to make.
    for species in carcassed() {
        let body = species.carcass().expect("carcassed");
        let whole = crate::carcass::carried_whole(body);
        assert_eq!(
            crate::types::block_drop(body),
            whole.then_some(body),
            "breaking a {} pays something other than the body",
            species.name()
        );
        assert!(
            !species.butchering().is_empty(),
            "{} gives nothing to a knife either, which leaves no way to use it",
            species.name()
        );
        // ...and it is slow enough that nobody destroys one by
        // accident with a stray swing.
        let seconds = crate::types::break_seconds(body).expect("a body can be cleared away");
        assert!(
            seconds >= 1.0,
            "a {} comes apart in {seconds}s, which is one careless click",
            species.name()
        );
    }
}

use super::*;

/// Every species that dies into a carcass -- which is every species
/// but the two that swim (`Species::carcass`). The butchery tests are
/// sentences about a body on the ground, and a fish is not one.
fn carcassed() -> impl Iterator<Item = Species> {
    Species::ALL.iter().copied().filter(|s| s.carcass().is_some())
}

#[test]
fn every_animal_has_one_skin_and_as_much_meat_as_it_has_body() {
    use crate::types::{BLOCK_COOKED_MEAT, DEFAULT_DAY_SECONDS};
    let skins = |cuts: &[(BlockId, u32)]| -> u32 {
        cuts.iter()
            .filter(|&&(b, _)| matches!(b, BLOCK_HIDE | BLOCK_PELT | BLOCK_BEAR_HIDE))
            .map(|&(_, n)| n)
            .sum()
    };
    let meat = |cuts: &[(BlockId, u32)]| -> u32 {
        cuts.iter()
            .filter(|&&(b, _)| matches!(b, BLOCK_RAW_MEAT | BLOCK_BEAR_MEAT | BLOCK_WOLF_MEAT | BLOCK_HARE_MEAT))
            .map(|&(_, n)| n)
            .sum()
    };
    for species in Species::ALL.iter().copied() {
        for list in [species.butchering(), species.drops()] {
            assert!(skins(list) <= 1, "{} has {} skins", species.name(), skins(list));
        }
    }
    // The size of the animal in pieces, in the ranges a butcher would
    // give, and in order of size.
    for (species, low, high) in [
        (Species::Hare, 1, 2),
        (Species::Sheep, 5, 7),
        (Species::Boar, 6, 10),
        (Species::Deer, 8, 12),
        (Species::Bear, 15, 20),
    ] {
        let pieces = meat(species.butchering());
        assert!((low..=high).contains(&pieces), "a {} gave {pieces} pieces of meat", species.name());
    }
    let order = [Species::Hare, Species::Sheep, Species::Boar, Species::Deer, Species::Zebra, Species::Horse, Species::Bear, Species::Elk];
    for pair in order.windows(2) {
        assert!(
            meat(pair[0].butchering()) <= meat(pair[1].butchering()),
            "a {} gave more meat than a {}",
            pair[0].name(),
            pair[1].name()
        );
    }
    // **A deer feeds one person for days**, cooked: what makes keeping it
    // the decision -- the rack, the smoke, the salt -- rather than eating
    // it. Days of a body at rest, which is the least a body eats.
    let cooked = crate::food::nutrition(BLOCK_COOKED_MEAT).expect("cooked meat is food");
    let a_day = crate::food::IDLE_DRAIN_PER_SECOND * DEFAULT_DAY_SECONDS;
    let days = meat(Species::Deer.butchering()) as f32 * cooked / a_day;
    assert!(days >= 3.0, "a deer is {days:.1} days of eating");
}

/// Runs a carcass all the way down with one tool, the way the
/// server does it: click, read what came off, click the block that
/// is left. Returns everything that came off, in order.
fn butcher_all(species: Species, held: Option<BlockId>) -> Vec<(BlockId, u32)> {
    let mut block = carcass_at_stage(species, 0);
    let mut taken = Vec::new();
    // One more click than the longest list, so an endless carcass
    // fails loudly here instead of spinning.
    for _ in 0..=8 {
        match butcher(block, held) {
            Some(Butchered::Cut { took, next }) => {
                taken.extend(took);
                if crate::types::is_air(next) {
                    return taken;
                }
                block = next;
            }
            Some(Butchered::NeedsATool) => return taken,
            None => panic!("{} stopped being a carcass mid-way", species.name()),
        }
    }
    panic!("{} never came apart", species.name());
}

#[test]
fn a_blunt_knife_tears_the_skin_and_a_dull_one_takes_less_meat() {
    use crate::tools::{with_edge, BLUNTEST};
    use crate::types::BLOCK_COPPER_KNIFE;
    let count = |taken: &[(BlockId, u32)], what: BlockId| taken.iter().filter(|t| t.0 == what).map(|t| t.1).sum::<u32>();
    let sharp = butcher_all(Species::Deer, Some(BLOCK_COPPER_KNIFE));
    let dull = butcher_all(Species::Deer, Some(with_edge(BLOCK_COPPER_KNIFE, 2)));
    let blunt = butcher_all(Species::Deer, Some(with_edge(BLOCK_COPPER_KNIFE, BLUNTEST)));
    assert!(count(&sharp, BLOCK_HIDE) > 0, "a sharp knife lost the hide");
    assert_eq!(count(&dull, BLOCK_HIDE), count(&sharp, BLOCK_HIDE), "a dull knife tore the hide");
    assert_eq!(count(&blunt, BLOCK_HIDE), 0, "a blunt knife skinned a deer as well as a sharp one");
    let meat = |taken: &[(BlockId, u32)]| taken.iter().filter(|t| t.0 != BLOCK_HIDE).map(|t| t.1).sum::<u32>();
    assert!(meat(&dull) < meat(&sharp), "a dull knife took as much off the deer as a sharp one");
    assert!(meat(&dull) > 0, "a dull knife took nothing at all");
}

#[test]
fn a_knife_takes_a_carcass_apart_in_the_order_a_butcher_works() {
    use crate::types::BLOCK_FLINT_KNIFE;
    for species in carcassed() {
        let taken = butcher_all(species, Some(BLOCK_FLINT_KNIFE));
        assert_eq!(taken, species.butchering(), "{}", species.name());
        // ...and each cut moves the stage on by exactly one, so the
        // block in the world is always the carcass it was.
        let first = butcher(carcass_at_stage(species, 0), Some(BLOCK_FLINT_KNIFE));
        assert_eq!(
            first,
            Some(Butchered::Cut {
                took: Some(species.butchering()[0]),
                next: carcass_at_stage(species, 1),
            }),
            "{}",
            species.name()
        );
        assert_eq!(Species::of_carcass(carcass_at_stage(species, 1)), Some(species));
    }
    // Every knife is the same knife here: the tier buys speed on
    // the hunt, not more meat off the table.
    for knife in [
        crate::types::BLOCK_COPPER_KNIFE,
        crate::types::BLOCK_BRONZE_KNIFE,
        crate::types::BLOCK_IRON_KNIFE,
    ] {
        assert_eq!(butcher_all(Species::Deer, Some(knife)), Species::Deer.butchering());
    }
}

#[test]
fn an_axe_ruins_the_skin_and_gets_the_rest() {
    use crate::types::{BLOCK_STONE_AXE, BLOCK_STONE_PICKAXE, BLOCK_HOE};
    for tool in [BLOCK_STONE_AXE, BLOCK_STONE_PICKAXE, BLOCK_HOE] {
        for species in carcassed() {
            let taken = butcher_all(species, Some(tool));
            // Every skin and the feathers: the list is the one in
            // `butcher`, and the two have to be the same list or
            // the test is checking a rule of its own.
            let ruined = |what: BlockId| {
                matches!(
                    what,
                    BLOCK_HIDE | BLOCK_WOOL | BLOCK_PELT | BLOCK_BEAR_HIDE | BLOCK_FEATHER
                )
            };
            let wanted: Vec<(BlockId, u32)> = species
                .butchering()
                .iter()
                .copied()
                .filter(|&(what, _)| !ruined(what))
                .collect();
            assert_eq!(taken, wanted, "{} with {}", species.name(), tool);
            assert!(
                taken.iter().any(|&(what, _)| crate::food::is_food(what)),
                "{}: the axe got no dinner",
                species.name()
            );
            assert!(
                !taken.iter().any(|&(what, _)| ruined(what)),
                "{}: the axe took the skin",
                species.name()
            );
        }
    }
    // The sheep loses both the fleece and the skin under it: an axe
    // through a sheep is an axe through wool.
    let sheep = butcher_all(Species::Sheep, Some(BLOCK_STONE_AXE));
    assert!(!sheep.iter().any(|&(what, _)| what == BLOCK_WOOL));
}

#[test]
fn bare_hands_take_nothing_off_a_carcass() {
    use crate::types::{BLOCK_DIRT, BLOCK_FLINT};
    for species in carcassed() {
        let body = carcass_at_stage(species, 0);
        assert_eq!(butcher(body, None), Some(Butchered::NeedsATool));
        // A rock in the fist is a fist, and so is a nodule of flint
        // that has not been knapped into anything.
        assert_eq!(butcher(body, Some(BLOCK_DIRT)), Some(Butchered::NeedsATool));
        assert_eq!(butcher(body, Some(BLOCK_FLINT)), Some(Butchered::NeedsATool));
        // ...and at every stage, not only the first.
        for stage in 1..species.butchering().len() {
            assert_eq!(
                butcher(carcass_at_stage(species, stage), None),
                Some(Butchered::NeedsATool)
            );
        }
    }
    // Something that is not a carcass is not this function's
    // business at all.
    assert_eq!(butcher(BLOCK_DIRT, Some(crate::types::BLOCK_FLINT_KNIFE)), None);
}

#[test]
fn the_last_cut_takes_the_carcass_away() {
    use crate::types::{is_air, BLOCK_FLINT_KNIFE};
    for species in carcassed() {
        let last = species.butchering().len() - 1;
        let block = carcass_at_stage(species, last);
        match butcher(block, Some(BLOCK_FLINT_KNIFE)) {
            Some(Butchered::Cut { took, next }) => {
                assert_eq!(took, Some(species.butchering()[last]));
                assert!(is_air(next), "{} left something behind", species.name());
            }
            other => panic!("{}: {other:?}", species.name()),
        }
        // A stage nothing writes -- past the end of the list -- is
        // cleared rather than left in the world forever.
        let stale = carcass_at_stage(species, 7);
        assert_eq!(
            butcher(stale, Some(BLOCK_FLINT_KNIFE)),
            Some(Butchered::Cut {
                took: None,
                next: crate::types::BLOCK_AIR
            })
        );
    }
}

#[test]
fn every_stage_of_every_carcass_fits_in_the_variant_field() {
    // Three bits, eight values, and the sheep has the longest list.
    // A list of nine would wrap the field on the last cut and put a
    // whole carcass back on the ground.
    for species in carcassed() {
        let cuts = species.butchering().len();
        assert!(cuts >= 2, "{} comes apart in one piece", species.name());
        let room = (crate::types::VARIANT_MASK >> crate::types::VARIANT_SHIFT) as usize + 1;
        assert!(
            cuts <= room,
            "{} needs {cuts} stages and the field holds {room}",
            species.name()
        );
        for stage in 0..cuts {
            let block = carcass_at_stage(species, stage);
            assert_eq!(butchering_stage(block), stage);
            assert_eq!(Species::of_carcass(block), Some(species));
            assert!(crate::types::is_known_block(block), "{} stage {stage}", species.name());
        }
    }
}

#[test]
fn a_sheep_is_the_only_thing_carrying_wool() {
    // The point of the animal. If anything else dropped wool, the
    // flock would be a convenience rather than a reason to go
    // looking -- and the whole clothing chain would have a second
    // entrance nobody designed.
    for &species in Species::ALL {
        let carries_wool = species
            .drops()
            .iter()
            .any(|(block, _)| *block == BLOCK_WOOL);
        assert_eq!(
            carries_wool,
            species == Species::Sheep,
            "{} and wool disagree",
            species.name(),
        );
    }
}

#[test]
fn a_sheep_cannot_outrun_a_walking_player() {
    // **The animal is a resource, not a hunt.** Everything else out
    // there is either a chase or a threat; catching this one is
    // meant to be a decision about carrying capacity rather than
    // about stamina. A sheep that had to be run down would put the
    // warm clothes behind the same skill gate the meat is behind,
    // and being cold is a much earlier problem than being hungry.
    //
    // Against the *walk*, not the sprint: a player who has to
    // sprint at a sheep is a player who can be outrun by one while
    // exhausted.
    const NOMINAL_WALK: f32 = NOMINAL_SPRINT_SPEED / 1.6;
    assert!(
        Species::Sheep.run_speed() < NOMINAL_WALK,
        "a sheep runs at {:.1} and a player walks at {NOMINAL_WALK:.1}",
        Species::Sheep.run_speed(),
    );
}

#[test]
fn a_sheep_never_fights_back() {
    // It has no damage, no provocation range and no memory of being
    // hit. All three, because any one of them left on would make a
    // flock something a player has to be careful around -- and a
    // dangerous sheep is a joke the second time and a bug the
    // first.
    assert_eq!(Species::Sheep.damage(), 0.0);
    assert_eq!(Species::Sheep.provoke_range(), 0.0);
    assert_eq!(Species::Sheep.grudge_seconds(), 0.0);
    assert!(!Species::Sheep.is_hostile());
}

#[test]
fn a_flock_is_worth_walking_across_a_field_for() {
    // One sheep is not a coat and should not be. What the group
    // size and the drop have to add up to is: finding a flock is
    // finding enough wool to dress with, so the walk was worth it.
    let (fewest, _) = group_size(Species::Sheep);
    let per_animal: u32 = Species::Sheep
        .drops()
        .iter()
        .filter(|(block, _)| *block == BLOCK_WOOL)
        .map(|(_, count)| count)
        .sum();
    // A tunic is the dearest of the four garments at five fleeces;
    // the smallest flock has to cover at least that.
    assert!(
        fewest * per_animal >= 5,
        "the smallest flock yields {} wool, which does not clothe anybody",
        fewest * per_animal,
    );
}

#[test]
fn every_species_is_a_complete_row() {
    for &species in Species::ALL {
        assert!(!species.name().is_empty());
        assert!(species.height() > 0.0, "{}", species.name());
        assert!(species.width() > 0.0 && species.width() < 1.0, "{}", species.name());
        assert!(species.health() > 0.0, "{}", species.name());
        assert!(
            species.run_speed() > species.walk_speed(),
            "{} does not run faster than it walks",
            species.name()
        );
        assert!(species.awareness() > 0.0, "{} never notices anything", species.name());
        assert!(!species.drops().is_empty(), "{} drops nothing", species.name());
        for &(block, count) in species.drops() {
            assert!(count > 0, "{} drops zero of something", species.name());
            assert!(
                crate::types::is_known_block(block),
                "{} drops an unknown block",
                species.name()
            );
        }
    }
}

#[test]
fn the_four_that_fight_back_are_dangerous_in_four_different_ways() {
    // Everything that ran would make hunting one verb; everything
    // that charged would make a walk in the woods a fight. Four of
    // ten, and each of them is a different sentence -- if two ever
    // collapse into one, one of them is a picture rather than an
    // animal. It was three of seven until the savanna had a hunter of
    // its own: the list grew by one and the property did not bend.
    //
    // **The snakes are hostile and are not a fifth sentence of this
    // kind**, and the test says why rather than leaving them out: each of
    // them takes offence at a stride or two and no further, and every one
    // of them is slower than a walking player. The four come *at* you;
    // a snake bites the foot that came down beside it. So a snake is the
    // opposite danger from these four -- the one you did not see -- and
    // the rule that keeps it that is the two numbers below.
    let hostile: Vec<&str> = Species::ALL
        .iter()
        .filter(|s| s.is_hostile())
        .map(|s| s.name())
        .collect();
    assert_eq!(hostile, ["boar", "wolf", "bear", "lion", "adder", "sand viper", "cobra", "python", "rat snake"]);
    for snake in [Species::Adder, Species::SandViper, Species::Cobra, Species::Python, Species::RatSnake] {
        assert!(snake.provoke_range() < Species::Boar.provoke_range(), "a {} comes at people across the grass", snake.name());
        assert!(snake.run_speed() < 4.3, "a {} cannot be walked away from", snake.name());
    }
    // ...and the lion is the fourth sentence: the wolf's hunt without
    // the wolf's arithmetic. It comes alone where a wolf waits for a
    // second, it bites harder than a boar and softer than a bear, and
    // -- the bear's number, not granted -- a sprint still gets you
    // away from it.
    assert!(Species::Wolf.needs_company() && !Species::Lion.needs_company());
    assert!(Species::Lion.damage() > Species::Boar.damage());
    assert!(Species::Lion.damage() < Species::Bear.damage());
    assert!(Species::Lion.run_speed() < NOMINAL_SPRINT_SPEED);
    assert!(Species::Lion.is_predator(), "a lion that hunts nothing is a boar with a mane");
    // The boar hits harder than the wolf and the wolf reaches
    // further: one is a thing you blunder into and the other is a
    // thing that arrives.
    assert!(Species::Boar.damage() > Species::Wolf.damage());
    assert!(Species::Wolf.provoke_range() > Species::Boar.provoke_range());
    assert!(Species::Wolf.awareness() > Species::Boar.awareness());
    // ...and the bear is the third sentence: it hits hardest, it
    // holds a grudge longest, and -- the number that matters -- it
    // is the only thing here that a running player cannot leave.
    assert!(Species::Bear.damage() > Species::Boar.damage());
    assert!(Species::Bear.grudge_seconds() > Species::Wolf.grudge_seconds());
    assert!(
        Species::Bear.run_speed() > Species::Boar.run_speed(),
        "a bear slower than a boar is a boar with a bigger picture"
    );
}

/// **What the hide is worth, stated as the fight it makes.** The
/// mechanic the player asked for: a huge boar should not go down to
/// bare hands. See `Species::hide_armour`.
#[test]
fn bare_hands_are_hopeless_against_a_big_animal_and_fine_against_a_small_one() {
    // The three numbers `primitive_server::hunting_damage` produces
    // for a fist, a flint knife and a flint spear. Written out
    // rather than imported: this crate cannot see the server, and
    // the point of the test is the *ratio*, which would survive a
    // change to either side.
    let (fist, knife, spear) = (1.5, 4.2, 8.6);
    let blows = |species: Species, damage: f32| species.health() / species.hurt_by(damage);

    // **A ratio, and it has to be one since `TOUGHNESS`.** This said
    // "a hare should still be three punches", and three punches is
    // not what the hide decides -- five times the health is thirteen
    // punches for a hare and five times as many for everything else,
    // and the sentence the hide is actually making survives that
    // untouched: hands are for the small animals and useless on the
    // big ones. Stated as the gap between the two, the absolute
    // counts are pinned separately in
    // `what_five_times_the_health_costs_in_blows`, which is where a
    // hunt that has become unplayably long shows up.
    assert!(Species::Hare.hurt_by(fist) >= fist);
    let hare = blows(Species::Hare, fist);
    let boar = blows(Species::Boar, fist);
    assert!(
        boar > 30.0 * hare,
        "a boar is {boar:.0} punches against a hare's {hare:.0}, which is the same animal twice"
    );

    // A boar is not for fists. A hundreds-of-punches figure is the
    // game saying "not like this" without ever refusing the swing.
    assert!(boar > 100.0, "a boar goes down in {boar:.0} punches");
    // ...and a knife or a spear is the answer, in that order, each a
    // real step and not a rounding.
    assert!(blows(Species::Boar, spear) * 2.0 < blows(Species::Boar, knife));
    assert!(blows(Species::Boar, knife) * 2.0 < boar);

    // A bear cannot be punched to death at all, and can be speared --
    // and it is a longer fight than a boar with the same spear, which
    // is the hide doing its job on the biggest animal in the world.
    assert_eq!(Species::Bear.hurt_by(fist), 0.0, "a bear went down to fists");
    assert!(Species::Bear.hurt_by(spear) > 5.0);
    assert!(blows(Species::Bear, spear) > blows(Species::Boar, spear));
}

/// **What five times the health costs, in blows.** The player asked
/// for it -- "сделай животным в 5 раз больше здоровья" -- and this is
/// the bill, written down where a change to either side of it fails
/// the build rather than the evening.
///
/// Every number here is a *count of landed hits*, which is the thing
/// a player actually experiences; `TOUGHNESS` is asserted beside them
/// so that moving it without looking at them is impossible.
///
/// **It was a warning, and the warning was taken.** Written first with
/// the health alone raised, this fixture said thirty-four spear thrusts
/// into a bear -- out of the seventy a flint spear survives (`blocks`,
/// its `durability`), half a spear for one animal, and therefore an
/// animal you always walk away from. [`WEAPON_BITE`] is the answer, and
/// the counts below are what it bought: the hunt costs twice what it
/// did before the health went up, not five times.
#[test]
fn what_five_times_the_health_costs_in_blows() {
    let (fist, knife, spear) = (1.5, 4.2, 8.6);
    let blows =
        |species: Species, damage: f32| (species.health() / species.hurt_by(damage)).ceil() as u32;

    assert_eq!(TOUGHNESS, 5.0, "the bill below was drawn up against five");
    assert_eq!(WEAPON_BITE, 2.5, "...and against a blow worth two and a half");

    // The first morning: a hare with bare hands, and with the first
    // knife that gets knapped.
    assert_eq!(blows(Species::Hare, fist), 6);
    assert_eq!(blows(Species::Hare, knife), 2);
    assert_eq!(blows(Species::Fowl, knife), 2);

    // The spear, on the three animals it exists for.
    assert_eq!(blows(Species::Deer, spear), 3);
    assert_eq!(blows(Species::Boar, spear), 4);
    assert_eq!(blows(Species::Bear, spear), 14);

    // Shearing a flock is still a job rather than a walk, and it is
    // a longer job than it was.
    assert_eq!(blows(Species::Sheep, knife), 5);

    // **And the hide still says what it said.** A boar is beaten to
    // death with fists in two hundred and eighty punches, which is
    // the answer "not like this" -- see `hide_armour`.
    assert_eq!(blows(Species::Boar, fist), 280);
}

#[test]
fn nothing_worth_eating_can_be_run_down_in_a_straight_line() {
    // **Both of them are over a sprint now, and that is the
    // mechanic.** The deer used to be under one, which made the
    // answer to a deer "hold shift until it tires" -- a chase with a
    // single input in it. Neither can be run down in a straight
    // line; a deer is taken by cutting it off, by the ground, or by
    // reach (`combat::SPEAR_REACH`).
    let sprint = NOMINAL_SPRINT_SPEED;
    assert!(
        Species::Hare.run_speed() > sprint,
        "a hare at {} is caught by walking after it",
        Species::Hare.run_speed()
    );
    assert!(
        Species::Deer.run_speed() > sprint,
        "a deer at {} is caught by holding the sprint key",
        Species::Deer.run_speed()
    );
    // ...and the hare is still the faster of the two, or the burst
    // animal is the easy one and the design is upside down.
    assert!(
        Species::Hare.run_speed() > Species::Deer.run_speed(),
        "a hare is meant to be the fastest thing in the meadow"
    );
    // ...and the savanna's two grazers keep the same rule: both over a
    // sprint, and both under the hare. (The ostrich is over both and over
    // the hare as well -- the one thing faster than the hare, and not a
    // grazer the hare's joke is about: see `a_flock_of_ostriches_is_the_one_thing_nobody_outruns`.)
    for grazer in [Species::Zebra, Species::Antelope] {
        assert!(
            grazer.run_speed() > sprint,
            "a {} at {} is caught by holding the sprint key",
            grazer.name(),
            grazer.run_speed()
        );
        assert!(
            Species::Hare.run_speed() > grazer.run_speed(),
            "a {} outruns the hare, which makes the hare a slower {}",
            grazer.name(),
            grazer.name()
        );
    }
}

#[test]
fn a_bear_is_the_one_dangerous_thing_a_sprint_does_not_get_you_away_from() {
    // **The sentence this file has always written about the bear,
    // finally true of the number.** `run_speed` was 6.0 against a
    // sprint of 8.8, so the animal described as "the thing you run
    // from" was for a long time a thing you ran from successfully, by
    // holding shift. Everything else about it -- the grudge, the
    // wind, the hide -- was paying for a promise nothing kept.
    //
    // What the mechanic asks for instead is terrain: break the line
    // of sight, put water or a ledge between you, or do not be there.
    let sprint = NOMINAL_SPRINT_SPEED;
    assert!(
        Species::Bear.run_speed() > sprint,
        "a bear at {:.1} against a sprint of {sprint:.1} is a boar with a bigger picture",
        Species::Bear.run_speed()
    );
    // ...and it is the *only* one that is dangerous and faster than a
    // sprint. A boar or a wolf you cannot walk away from is not a
    // danger, it is a punishment -- see `run_speed`.
    for &species in Species::ALL {
        if species == Species::Bear || !species.is_hostile() {
            continue;
        }
        assert!(
            species.run_speed() < sprint,
            "a {} at {:.1} cannot be left behind either",
            species.name(),
            species.run_speed()
        );
    }
    // The hare is over a sprint too and is not a threat, and it is
    // faster than the bear: the animal worth nothing is the one nobody
    // can catch, which is the joke the hare exists for.
    assert!(
        Species::Hare.run_speed() > Species::Bear.run_speed(),
        "a bear runs down a hare, which makes the hare a slower deer"
    );
}

#[test]
fn everything_that_runs_is_worth_running_from_except_the_sheep() {
    // **The raise, stated as the property it was for.** The speeds
    // went up when the animals were made rare (see
    // `MAX_ANIMALS_PER_PLAYER`), because three encounters in an
    // afternoon each have to be worth the walk they interrupted --
    // and an animal a player overtakes at a stroll is not one.
    //
    // Two exceptions, and both are designed. The sheep is a
    // resource that happens to move. The rat is the other end of the
    // same idea: it is not an encounter at all, it is a thing in your
    // storeroom, and it has to be killable by somebody who has just
    // woken up and is holding a torch. A rat that had to be *chased*
    // would turn a nuisance into a game of tag round the furniture,
    // which is the chore this mechanic is most at risk of becoming.
    //
    // Three now, and the crab is the third: it cannot outwalk anybody
    // and it is not meant to. What a crab escapes into is a *stone*
    // (the server's `scuttle`), which is two blocks away and not two
    // hundred -- so the property this test states is really "nothing
    // escapes by distance unless it can", and the crab escapes by
    // arriving somewhere a hand cannot follow.
    const NOMINAL_WALK: f32 = NOMINAL_SPRINT_SPEED / 1.6;
    for &species in Species::ALL {
        assert_eq!(
            species.run_speed() > NOMINAL_WALK,
            // ...and the beaver and the frog, which are slow on land and
            // are never on land for long: what saves them is the water a
            // step away (`Species::dives`), so the chase is decided by
            // whether a player got between them and it, not by legs.
            // ...and the turtle and the six snakes, which is the same
            // sentence with no water in it: nothing about any of them is a
            // chase. A turtle escapes into its shell and a snake into the
            // grass it was never seen in, and a player who has seen one
            // has already won the part of the meeting that was the danger.
            !matches!(
                species,
                Species::Sheep
                    | Species::Rat
                    | Species::Crab
                    | Species::Beaver
                    | Species::Frog
                    | Species::Turtle
                    | Species::GrassSnake
                    | Species::Adder
                    | Species::SandViper
                    | Species::Cobra
                    | Species::Python
                    | Species::RatSnake
            ),
            "{} runs at {:.1} against a walk of {NOMINAL_WALK:.1}",
            species.name(),
            species.run_speed(),
        );
        // ...and nothing *wandering* keeps pace with a walking
        // player, sheep included. A world where the scenery follows
        // you about at your own speed is a world that is chasing you.
        assert!(
            species.walk_speed() < NOMINAL_WALK,
            "a wandering {} keeps up with a walking person",
            species.name()
        );
    }
}

#[test]
fn a_meeting_is_an_event_rather_than_a_backdrop() {
    // **What "make the animals rare" means, as a number.** Six per
    // player inside a ninety-six block bubble meant something was
    // always grazing somewhere, so meeting a deer meant nothing and
    // meeting a bear meant only that this patch of scenery bit. Three
    // was then too few the other way (`MAX_ANIMALS_PER_PLAYER`): one
    // group was everything alive. Five then, and eight since the owner
    // asked for more («животных сделай чаще», 2026-10-12): the field
    // is now twice that, a dozen, where every way a player turns has a
    // herd in it.
    const {
        assert!(
            MAX_ANIMALS_PER_PLAYER < 12,
            "that many animals a player is a field, not an encounter"
        )
    };
    // ...and the group sizes have to come down with it, or the first
    // flock a player walks into is the last animal they see for as
    // long as they stand there. The general rule is next door in
    // `a_group_is_a_group_and_never_bigger_than_the_pack_limit`;
    // what is here is the one that pays for it -- the flock is still
    // a coat.
    let (fewest, most) = group_size(Species::Sheep);
    assert!(most as usize <= MAX_ANIMALS_PER_PLAYER);
    let wool: u32 = Species::Sheep
        .drops()
        .iter()
        .filter(|(block, _)| *block == BLOCK_WOOL)
        .map(|(_, count)| count)
        .sum();
    assert!(
        fewest * wool >= 5,
        "the smallest flock is now {} wool, which does not clothe anybody",
        fewest * wool
    );
}

#[test]
fn nothing_here_can_run_flat_out_for_ever_and_the_wolf_blows_before_the_deer() {
    // The row that turns a chase into a race rather than a
    // comparison of two speeds. Two properties, and the second is
    // the mechanic: a wolf is faster than a deer, so if it also had
    // the longer wind it would catch every deer it ever saw and the
    // meadows would empty on their own.
    for &species in Species::ALL {
        assert!(
            species.stamina_seconds() > 0.0,
            "{} can sprint for ever",
            species.name()
        );
        assert!(
            species.stamina_seconds() < 60.0,
            "{} has a minute of sprint in it, which is not a wind, it is a vehicle",
            species.name()
        );
    }
    assert!(
        Species::Wolf.stamina_seconds() < Species::Deer.stamina_seconds(),
        "a wolf that outlasts its dinner catches every deer there is"
    );
    // The same race on the savanna, where there is no wood to run for:
    // the zebra's whole escape is its wind.
    assert!(
        Species::Lion.stamina_seconds() < Species::Zebra.stamina_seconds(),
        "a lion that outlasts its dinner catches every zebra there is"
    );
    // ...and the two burst animals have the least of it. A hare is
    // faster than a sprinting player and a bird gets off the ground:
    // neither is ever run down, both are caught by being cut off,
    // and the thing that gives a player the chance is that the burst
    // ends. Anything with a hare's speed and a deer's wind would
    // simply leave.
    // ...and the pike is the third of them, under water: its whole
    // trade is the first two blocks out of the weed (`Species::Pike`).
    // ...and the rat is the fourth, for a different reason: it has
    // nowhere to run *to* but the gap in the wall, and it is never
    // more than a few blocks from one. Wind is what an animal needs
    // to cross a field, and a rat never crosses one.
    // ...and the crab is the fifth, and the shortest-winded thing
    // alive: two seconds, which is the width of a beach between one
    // stone and the next.
    // ...and the frog is the sixth: two hops and a splash.
    // ...and the squirrel, the turtle and the five snakes that are not the
    // rat snake: a dash to a trunk, a shuffle to the water, a lunge and a
    // few yards into the grass. None of them escapes by distance.
    const BURSTS: [Species; 13] = [
        Species::Hare,
        Species::Fowl,
        Species::Pike,
        Species::Rat,
        Species::Crab,
        Species::Frog,
        Species::Squirrel,
        Species::Turtle,
        Species::GrassSnake,
        Species::Adder,
        Species::SandViper,
        Species::Cobra,
        Species::Python,
    ];
    for burst in BURSTS {
        assert!(
            Species::ALL
                .iter()
                .filter(|s| !BURSTS.contains(s))
                .all(|s| s.stamina_seconds() > burst.stamina_seconds()),
            "a {} has as much wind as something that has to be run down",
            burst.name()
        );
    }
    // The bear keeps its promise: nothing else can hold a run for as
    // long, which is what "you cannot outrun a bear" costs.
    assert!(
        Species::ALL
            .iter()
            .all(|s| *s == Species::Bear || s.stamina_seconds() < Species::Bear.stamina_seconds()),
        "something outlasts a bear, and a bear you can outlast is a boar"
    );
}

#[test]
fn the_hard_work_is_where_the_skin_is() {
    // Leather is what the metal tools are bound with, so which
    // animals carry a skin decides what the metal age costs. A hare
    // that gave a full hide would make the bronze age a rabbit
    // farm -- so it gives a *pelt*, which cures to the same leather
    // and takes as many hares as a hare is small.
    for &species in Species::ALL {
        let skin = species
            .drops()
            .iter()
            .any(|&(b, _)| matches!(b, BLOCK_HIDE | BLOCK_PELT | BLOCK_BEAR_HIDE));
        // Two exceptions, and each says why. A bird is plucked, not
        // skinned, and feathers are not leather. A sheep gives its
        // fleece instead: a sheepskin is wool with a skin attached,
        // and giving it both would make the flock the answer to the
        // leather chain as well as the wool one.
        // ...and a fish, which has scales and gives itself (`drops`).
        // ...and every bird, the gull as much as the grouse: plucked.
        // ...and the rat, which is too small: a pelt is a hare's
        // skin and a hare is a big animal beside this. A rat pelt
        // would also be a fourth way to leather that costs nothing
        // to get, which is the one thing `drops` is most careful
        // about (see the rat's own row).
        // ...and the shore's two. A crab has a shell and no skin at
        // all. A monkey has a skin and nothing in this world tans one,
        // and that is a *decision* rather than an omission: a troop that
        // paid out leather would make the palm grove the cheapest
        // tannery on the map -- three to five animals that come to you,
        // in the open, worth two hits apiece -- and the leather chain is
        // the one price in this game that must stay a walk into the
        // country. See the rat's row for the same argument at the other
        // end of the scale.
        // ...and the turtle and the small snakes, which is the crab's and
        // the rat's reasons again: a shell, and a skin too small to be a
        // strap -- a snakeskin that cured to leather would make every warm
        // stone a tannery. The python is the one snake with a hide, and it
        // is three blocks of animal with a grip that holds a person. And
        // the ostrich, which is plucked like every other bird; what hide
        // it has comes off under the knife (`butchering`), not in the
        // heap that falls in the water.
        let expected = !(species.flies()
            || species.swims()
            || matches!(
                species,
                Species::Sheep
                    | Species::Rat
                    | Species::Monkey
                    | Species::Crab
                    | Species::Frog
                    | Species::Turtle
                    | Species::GrassSnake
                    | Species::Adder
                    | Species::SandViper
                    | Species::Cobra
                    | Species::RatSnake
                    | Species::Ostrich
            ));
        assert_eq!(
            skin,
            expected,
            "{} disagrees about whether it is worth skinning",
            species.name()
        );
    }
    // ...and the *full* hide -- the one a strap is cut from -- comes
    // off few animals, which is the number that actually prices the
    // metal age. The wolf gives pelts now and the bear gives its own
    // hide; both cure to the same leather, and both take a fight to
    // get.
    //
    // **Three, and it was two.** The third is the zebra, and it is
    // there because the deer and the boar do not live on the savanna
    // (`lives_in`): without it the hot country would have no full hide
    // at all, and its metal age would begin with a walk to a wood.
    // Still one meal animal's hide per country, which is the price the
    // two-animal rule was holding.
    //
    // **Four, and the fourth is the horse** -- which does not break the
    // rule so much as price it. A horse killed for its two hides is a
    // horse nobody rides home, and taming one costs a week of feeding;
    // nobody hunts the plains' best mount for leather while there are
    // deer, and anybody who does has made the decision the horse is for.
    //
    // **Five, and the fifth is the elk**, which prices the rule the other
    // way: three hides from one animal, and the animal is the hardest in
    // the world to get close to (`Species::Elk`) and lives only in the
    // north and the bog. A player who wants leather in bulk goes where the
    // elk are and learns the wind, which is a journey and not a chore.
    let full_hide: Vec<&str> = Species::ALL
        .iter()
        .filter(|s| s.drops().iter().any(|&(b, _)| b == BLOCK_HIDE))
        .map(|s| s.name())
        .collect();
    //
    // **Six, and the sixth is the python**, which prices the rule the
    // elk's way in the hot wet country: two hides from an animal that
    // takes hold of the person who comes for it (`Species::Python`) and
    // is best taken by two of them. The palm coast had no hide at all.
    assert_eq!(full_hide, ["deer", "boar", "zebra", "horse", "elk", "python"]);
}

#[test]
fn something_hunts_and_something_is_hunted() {
    // The asymmetry, written down: without it the animals only ever
    // react to the player, which is a zoo rather than a world.
    let predators: Vec<&str> = Species::ALL
        .iter()
        .filter(|s| s.is_predator())
        .map(|s| s.name())
        .collect();
    // One hunter per country: the wolf in the woods and meadows, the
    // lion on the savanna. ...and three snakes, each of which eats one
    // thing a player already knows: the frog, the rat, the monkey.
    assert_eq!(predators, ["wolf", "lion", "fox", "grass snake", "python", "rat snake"]);
    let hunted: Vec<&str> = Species::ALL
        .iter()
        .filter(|&&s| Species::ALL.iter().any(|p| p.hunts(s)))
        .map(|s| s.name())
        .collect();
    // ...and the horse, by both: the pack on the plain and the lion at
    // the savanna's edge (`lives_in`).
    assert_eq!(
        hunted,
        ["hare", "deer", "sheep", "fowl", "zebra", "antelope", "rat", "horse", "monkey", "elk", "duck", "frog"]
    );
    // Nothing hunts itself, and the ones that fight back are left out
    // of each other's business.
    for &species in Species::ALL {
        assert!(!species.hunts(species), "{} hunts its own kind", species.name());
    }
    assert!(!Species::Wolf.hunts(Species::Boar));
    assert!(!Species::Boar.hunts(Species::Wolf));
    for fighter in [Species::Boar, Species::Wolf, Species::Bear] {
        assert!(!Species::Lion.hunts(fighter), "a lion hunts the {}", fighter.name());
        assert!(!fighter.hunts(Species::Lion), "the {} hunts lions", fighter.name());
    }
    // **A hunter and its dinner live in the same country**, or the
    // hunt is a rule that never happens anywhere a player could see
    // it.
    for &hunter in Species::ALL {
        for &prey in Species::ALL {
            // The rat lives in houses and nowhere on the biome map
            // (`Species::Rat`): the fox meets it where people are, which
            // is the whole of why a fox is a rat-catcher.
            if hunter.hunts(prey) && prey != Species::Rat {
                assert!(
                    crate::worldgen::Biome::ALL
                        .iter()
                        .any(|&biome| hunter.lives_in(biome) && prey.lives_in(biome)),
                    "the {} hunts the {} and they never meet",
                    hunter.name(),
                    prey.name()
                );
            }
        }
    }
    // A predator is the only thing with a stomach clock.
    for &species in Species::ALL {
        assert_eq!(
            species.fed_seconds() > 0.0,
            species.is_predator(),
            "{} disagrees about whether it eats",
            species.name()
        );
    }
}

#[test]
fn prey_is_common_and_predators_are_not() {
    // An even split over four species makes a quarter of everything
    // alive a wolf, which is what the spawner did before it was
    // weighted.
    //
    // **Asked per country now**, because the spawner only ever draws
    // among the animals that live where it is standing (`lives_in`, and
    // the server's `pick_species`). Summed over all ten the savanna's
    // odds would be diluted by deer it never spawns, and a lion-heavy
    // savanna would pass because the meadow's sheep were counted.
    // "Prey" is everything that does not fight back -- what was a hand
    // list of four, and would have silently left the zebra out.
    use crate::worldgen::Biome;
    for biome in [Biome::Plains, Biome::Forest, Biome::Savanna] {
        let here: Vec<Species> = Species::ALL.iter().copied().filter(|s| !s.swims() && s.lives_in(biome)).collect();
        for night in [false, true] {
            let total: u32 = here.iter().map(|s| s.spawn_weight(night)).sum();
            assert!(total > 0, "nothing spawns in the {} at all", biome.name());
            let prey: u32 = here
                .iter()
                .filter(|s| !s.is_hostile())
                .map(|s| s.spawn_weight(night))
                .sum();
            assert!(
                prey * 2 > total,
                "most of what is alive in the {} should be something that runs (night: {night})",
                biome.name()
            );
        }
    }
    // ...and the night belongs to the thing that hunts, in both
    // countries.
    assert!(Species::Wolf.spawn_weight(true) > Species::Wolf.spawn_weight(false));
    assert!(Species::Lion.spawn_weight(true) > Species::Lion.spawn_weight(false));
    assert!(Species::Hare.spawn_weight(true) < Species::Hare.spawn_weight(false));
}

#[test]
fn a_beach_at_midnight_is_a_different_place_from_the_same_beach_at_noon() {
    // **The crab's whole mechanic, as one number against another.** A
    // player who walks the tideline in daylight meets the odd crab; the
    // same walk after dark is what the first hungry night on a coast is
    // for. If these two ever come level, the beach has stopped having an
    // hour worth choosing.
    let (day, night) = (Species::Crab.spawn_weight(false), Species::Crab.spawn_weight(true));
    assert!(night >= day * 4, "a beach at night draws {night} crabs against {day} by day");
    // ...and it is the only land animal here that is commoner after
    // dark. The hunters are out more at night too, but a wolf is not
    // *four times* the wolf it was, and a player who has learned that the
    // sand crawls at midnight has learned something about the crab and
    // not about the dark.
    for &species in Species::ALL {
        // The rat is not drawn by the biome spawner at all -- both its
        // weights are nought (`spawn_weight`) -- and "nought is not four
        // times nought" is arithmetic rather than a fact about rats.
        if species == Species::Crab || species.swims() || species == Species::Rat {
            continue;
        }
        assert!(
            species.spawn_weight(true) < species.spawn_weight(false) * 4,
            "{} is as much a night animal as the crab",
            species.name()
        );
    }
}

#[test]
fn a_monkey_is_caught_on_the_sand_and_never_in_the_palms() {
    // **The two halves of the troop, and they have to disagree.** On the
    // ground a monkey is slower than a sprinting player, so a thief that
    // took your dinner and ran along the beach is a thief you catch. Up
    // a trunk it is out of reach of everything this world has -- there is
    // no bow -- so the answer to a troop is never "kill the troop", it is
    // where you put the stores (`Species::Monkey`).
    assert!(
        Species::Monkey.run_speed() < NOMINAL_SPRINT_SPEED,
        "a monkey outruns a sprinting player at {:.1}",
        Species::Monkey.run_speed()
    );
    assert!(Species::Monkey.climbs(), "a monkey that cannot climb is a small slow deer");
    // Nothing else climbs, and nothing that climbs flies: a climber with
    // wings would be a bird with a second altitude rule (`Species::climbs`).
    for &species in Species::ALL {
        assert!(!(species.climbs() && species.flies()), "{} both climbs and flies", species.name());
    }
    // A troop, never a lone one: the alarm is half of what the animal is
    // for, and one monkey has nobody to call to.
    assert!(group_size(Species::Monkey).0 >= 3, "a troop of two is a pair");
}

#[test]
fn nothing_that_lands_a_blow_without_walking_toward_you_counts_as_hostile() {
    // **The line the crab drew between `damage` and `is_hostile`.** Four
    // animals come at a person; the crab lands a blow and comes at
    // nobody. Before the crab the two were one list, and the day they
    // parted is the day this test was written -- see `Species::is_hostile`
    // for the four wrong answers the old definition gave.
    assert!(Species::Crab.damage() > 0.0, "a crab that does not pinch is a slow stone");
    assert!(!Species::Crab.is_hostile(), "a crab is coming for you");
    //
    // The snakes are hostile and do not walk toward anybody either, and
    // they are on the other side of the same line for the reason that
    // puts them there: a snake takes offence at a distance (a stride or
    // two), where a crab takes none at all. See
    // `the_four_that_fight_back_are_dangerous_in_four_different_ways`.
    let hostile: Vec<&str> = Species::ALL.iter().filter(|s| s.is_hostile()).map(|s| s.name()).collect();
    assert_eq!(hostile, ["boar", "wolf", "bear", "lion", "adder", "sand viper", "cobra", "python", "rat snake"]);
    // ...and every one of *them* names its own death, because a player
    // killed by an animal has to be told which. The crab names one too,
    // and it is the only harmless-looking thing in the world that has to.
    for &species in Species::ALL.iter().filter(|s| s.damage() > 0.0) {
        assert_eq!(
            Species::of_death_cause(species.death_cause()),
            Some(species),
            "{} shares its death with somebody else",
            species.name()
        );
    }
}

#[test]
fn the_savanna_keeps_its_own_animals_and_the_woods_keep_theirs() {
    // What a player walking from a meadow into dry grass should see
    // change: the deer, the boar, the wolf, the sheep and the bear stay
    // behind, and the zebra, the antelope and the lion begin. The hare
    // and the bird are on both sides, which is what makes the border a
    // place rather than a wall.
    use crate::worldgen::Biome;
    let living_in = |biome: Biome| -> Vec<&str> {
        // The land's animals: a school lives in any water in any
        // country (`Species::Fish`), and is not what this border is about.
        Species::ALL.iter().filter(|s| !s.swims() && s.lives_in(biome)).map(|s| s.name()).collect()
    };
    // The horse is on both sides of this one border and no other: the
    // plains' own, grazing out onto the straw (`Species::Horse`'s
    // `lives_in` row, and `spawn_weight_in` for how rarely).
    // ...and the hot country's four newcomers: the turtle, the cobra and
    // the ostrich on the straw, and nothing of them in the meadow but the
    // grass snake by its water.
    assert_eq!(living_in(Biome::Savanna), ["hare", "fowl", "zebra", "antelope", "lion", "horse", "turtle", "cobra", "ostrich"]);
    assert_eq!(
        living_in(Biome::Plains),
        ["hare", "deer", "boar", "wolf", "sheep", "bear", "fowl", "horse", "fox", "duck", "frog", "grass snake"]
    );
    // ...and the shore has two animals that are nowhere else at all. The
    // beach is not a *closed* country the way the savanna is -- a deer
    // walks down to the sand and a wolf follows it -- but nothing walks
    // inland and finds a crab.
    for inland in Biome::ALL.iter().copied().filter(|&b| !matches!(b, Biome::Beach | Biome::Ocean)) {
        for shore in [Species::Monkey, Species::Crab] {
            assert!(!shore.lives_in(inland), "a {} in the {inland:?}", shore.name());
        }
    }
    assert!(Species::Monkey.lives_in(Biome::Beach) && Species::Crab.lives_in(Biome::Beach));
    // What puts a monkey in a grove rather than on a bare dune is not
    // the biome at all: it is the timber round the spot, which the
    // spawner reads off the blocks (see its `lives_in` row).
    assert!(Species::Monkey.needs_trees(), "a monkey spawns on bare sand");
    // Every species lives somewhere -- except the one whose country
    // is a kitchen. A rat is not put into the world by biome at all
    // (see its `lives_in` row and `vermin::may_appear`), and giving
    // it a biome so that this loop passes would be putting rats in
    // meadows to satisfy a test.
    for &species in Species::ALL.iter().filter(|&&s| s != Species::Rat) {
        assert!(
            Biome::ALL.iter().any(|&biome| species.lives_in(biome)),
            "the {} lives nowhere",
            species.name()
        );
    }
    assert!(
        Biome::ALL.iter().all(|&biome| !Species::Rat.lives_in(biome)),
        "a rat has moved into the countryside"
    );
    // ...and both countries have something that runs and something that
    // hunts it, or one of them is scenery.
    for biome in [Biome::Plains, Biome::Savanna] {
        let here: Vec<Species> = Species::ALL.iter().copied().filter(|s| !s.swims() && s.lives_in(biome)).collect();
        assert!(here.iter().any(|s| s.is_predator()), "nothing hunts in the {}", biome.name());
        assert!(
            here.iter().any(|s| here.iter().any(|p| p.hunts(*s))),
            "nothing in the {} is hunted",
            biome.name()
        );
    }
}

#[test]
fn a_lion_loses_a_straight_race_to_both_its_meals_and_wins_by_getting_close() {
    // **The savanna's hunt, in numbers.** Both grazers outrun a lion
    // flat out, so a lion that is seen early eats nothing...
    for prey in [Species::Zebra, Species::Antelope] {
        assert!(
            prey.run_speed() > Species::Lion.run_speed(),
            "a lion runs a {} down in a straight line",
            prey.name()
        );
    }
    // ...the antelope sees it first, and sees you first...
    assert!(Species::Antelope.awareness() > Species::Lion.awareness());
    assert!(
        Species::Antelope.awareness() > Species::Zebra.awareness(),
        "the antelope is meant to be the first thing on the grass to bolt"
    );
    // ...the zebra gets away on its wind and the antelope on its swerve,
    // and an antelope with a zebra's wind would never need to swerve.
    assert!(Species::Zebra.stamina_seconds() > Species::Lion.stamina_seconds());
    assert!(Species::Antelope.stamina_seconds() < Species::Lion.stamina_seconds());
    let names = |rule: fn(Species) -> bool| -> Vec<&'static str> {
        Species::ALL.iter().copied().filter(|&s| rule(s)).map(Species::name).collect()
    };
    assert_eq!(names(Species::zigzags), ["hare", "antelope"]);
    // **The lion's manners: the wolf's where they are the night's, its
    // own where they are the pack's.** Short lists on purpose; each
    // name on them is a branch of the server's `think_hunter`.
    // ...and the fox, whose meat-thieving is answered by the same fire.
    assert_eq!(names(Species::shies_from_fire), ["wolf", "lion", "fox"]);
    assert_eq!(names(Species::flanks), ["wolf", "lion"]);
    assert_eq!(names(Species::needs_company), ["wolf"]);
    assert_eq!(names(Species::falls_back_when_hurt), ["wolf"]);
}

#[test]
fn every_species_comes_back_out_of_its_own_skeleton() {
    use crate::types::{
        block_kind, bones_of, is_bones, is_known_block, species_in_bones, BLOCK_BONES,
        BLOCK_BONES_2, VARIANT_MASK, VARIANT_SHIFT,
    };
    // Three bits name eight animals, and the ninth used to write a bit
    // the field does not have: an antelope's skeleton would have read
    // back as a hare's, silently, with nothing anywhere refusing it.
    // See `types::BLOCK_BONES_2`.
    const {
        assert!(
            Species::ALL.len() <= crate::types::SKELETON_ROOM,
            "the skeleton blocks are full; the next species needs another entry in types::SKELETON_BLOCKS"
        )
    };
    let mut ids = std::collections::HashSet::new();
    for &species in Species::ALL {
        let bones = bones_of(species);
        assert!(is_bones(bones) && is_known_block(bones), "{}'s skeleton is not a skeleton", species.name());
        assert_eq!(species_in_bones(bones), Some(species), "{}'s skeleton is somebody else's", species.name());
        assert!(ids.insert(bones), "the {} shares a skeleton id", species.name());
    }
    // ...and the first eight are exactly where they always were, so every
    // skeleton already lying in an old world is still the animal it was.
    for (index, &species) in Species::ALL.iter().enumerate().take(8) {
        let bones = bones_of(species);
        assert_eq!(block_kind(bones), BLOCK_BONES, "{}", species.name());
        assert_eq!(((bones & VARIANT_MASK) >> VARIANT_SHIFT) as usize, index, "{}", species.name());
    }
    assert_eq!(block_kind(bones_of(Species::Antelope)), BLOCK_BONES_2);
    // ...and every block in the table is a skeleton the rest of the game
    // knows: a name, a definition, and `is_bones` for the mesher. The
    // fourth has no species in it yet, which is the one way it could be
    // missing from a list and nothing else notice.
    for &block in crate::types::SKELETON_BLOCKS.iter() {
        assert!(is_bones(block) && is_known_block(block), "skeleton block {block} is not a known skeleton");
    }
}

#[test]
fn every_animal_has_a_long_way_and_a_short_way_and_the_crab_is_the_one_turned_sideways() {
    // Not a fussy detail: it is why the hit box is oriented at all. A
    // creature as wide as it is long could be tested with a sphere, and
    // none of these is.
    //
    // **This test was called `every_animal_is_longer_than_it_is_wide`,
    // and the crab is why it is not.** A crab's long axis runs *across*
    // its heading -- that is the whole animal, and `Species::sidles` is
    // what the rest of the game reads it as. The property actually being
    // defended is that a body has a long way and a short way and the box
    // knows which is which; it survives the crab intact, with the sign
    // turned round.
    for &species in Species::ALL {
        assert_ne!(
            species.length(),
            species.width(),
            "{} is as wide as it is long and could be a sphere",
            species.name()
        );
        let (x, y, z) = species.half_extents();
        assert!(x > 0.0 && y > 0.0 && z > 0.0);
        let sideways = species.sidles();
        assert_eq!(
            z > x,
            !sideways,
            "{}: the hit box lies the wrong way for what this animal is",
            species.name()
        );
        assert_eq!(
            species.length() > species.width(),
            !sideways,
            "{}: the body lies the wrong way for what this animal is",
            species.name()
        );
    }
}

#[test]
fn a_group_is_a_group_and_never_bigger_than_a_pack() {
    for &species in Species::ALL {
        let (low, high) = group_size(species);
        assert!(low >= 1, "{} arrives as nothing", species.name());
        assert!(high >= low, "{}: a backwards range", species.name());
        // The land's groups are spawned whole and bounded by the largest
        // pack (`MAX_GROUP`); the sea's and the shore's are still checked
        // member by member against their own class's allowance, so there
        // the allowance is the bound.
        let bound = if species.swims() || species.soars() { per_player_cap(species) } else { MAX_GROUP };
        assert!(
            high as usize <= bound,
            "{} arrives {high} at a time against a bound of {bound}",
            species.name()
        );
    }
    // **A pack is three or more.** Two wolves were a pair that took turns;
    // the stalk-and-wait-for-your-back rules need somebody to wait.
    assert!(group_size(Species::Wolf).0 >= 3, "a pack of two is a pair");
    assert!(group_size(Species::Wolf).1 as usize <= MAX_GROUP);
    assert_eq!(group_size(Species::Bear), (1, 1), "bears keep company with nobody");
    assert_eq!(Species::Bear.grouping(), Grouping::Alone);
    for herd in [Species::Deer, Species::Sheep, Species::Zebra, Species::Antelope] {
        assert_eq!(herd.grouping(), Grouping::Herd, "{} is not a herd", herd.name());
        assert!(group_size(herd).0 >= 2, "a herd of one {}", herd.name());
    }
}

#[test]
fn prey_sees_nearly_all_round_and_hunters_see_what_is_in_front_of_them() {
    // The one fact about eyes a player can use: come at a grazing deer
    // from dead behind, and at a wolf from anywhere behind its shoulders.
    for &species in Species::ALL {
        if species.swims() {
            continue;
        }
        // A hunter is a hunter whether or not it will come at a person:
        // the fox's eyes are in front of its head for the vole it is
        // about to pounce on.
        if species.is_hostile() || species.is_predator() {
            assert!(species.view_cone() >= -0.5, "a {} sees behind itself", species.name());
        } else {
            assert!(species.view_cone() <= -0.75, "a {} has a blind half", species.name());
        }
        // Hearing is not a longer sight: nothing hears a *walker* twice as
        // far as it sees one, or creeping would be pointless.
        assert!(
            species.hearing() <= species.awareness() * 2.0,
            "a {} hears a walker at {} and sees one at {}",
            species.name(),
            species.hearing(),
            species.awareness()
        );
    }
    // ...and the nose is the hunters' and the deer's, not the birds'.
    assert!(Species::Wolf.nose() > Species::Deer.nose());
    assert_eq!(Species::Fowl.nose(), 0.0);
}

#[test]
fn a_wood_is_cover_and_a_wall_of_leaves_hides_a_deer_but_grass_hides_only_a_hare() {
    use crate::types::{
        BLOCK_AIR, BLOCK_BIRCH_LEAVES, BLOCK_CAMPFIRE, BLOCK_DIRT, BLOCK_LEAVES, BLOCK_LOG,
        BLOCK_STONE, BLOCK_TALL_GRASS, BLOCK_WATER,
    };
    // What a fleeing animal makes for: trunks, canopies, tall grass.
    for block in [BLOCK_LEAVES, BLOCK_BIRCH_LEAVES, BLOCK_LOG, BLOCK_TALL_GRASS] {
        assert!(is_cover(block), "{block} is not cover");
    }
    // ...and a boulder, which is the cover a shore has instead of a
    // wood -- the whole of a crab's escape (`Species::hides_in_cover`).
    for block in [crate::types::BLOCK_COBBLESTONE, crate::types::BLOCK_GRANITE] {
        assert!(is_cover(block), "a boulder of {block} is not cover");
    }
    // ...and not the ground it is running over, or the wall it is
    // running from, or a pond -- a deer that made for the nearest
    // rock face would be a deer that runs into corners.
    for block in [BLOCK_AIR, BLOCK_DIRT, BLOCK_STONE, BLOCK_WATER, BLOCK_CAMPFIRE] {
        assert!(!is_cover(block), "{block} counts as cover");
    }

    let deer_eye = Species::Deer.height() * 0.9;
    let hare_eye = Species::Hare.height() * 0.9;
    // Leaves let light through and stop eyes: the whole reason this
    // is not `is_opaque`.
    assert!(blocks_sight(BLOCK_LEAVES, deer_eye));
    assert!(blocks_sight(BLOCK_LOG, deer_eye));
    assert!(blocks_sight(BLOCK_STONE, deer_eye));
    for block in [BLOCK_AIR, BLOCK_WATER, BLOCK_CAMPFIRE] {
        assert!(!blocks_sight(block, deer_eye), "{block} hides a deer");
    }
    // A tuft is over a hare's head and under a deer's chin.
    assert!(blocks_sight(BLOCK_TALL_GRASS, hare_eye), "a hare in grass is in plain view");
    assert!(!blocks_sight(BLOCK_TALL_GRASS, deer_eye), "grass hides a deer");
}

#[test]
fn the_caps_are_a_crowd_rather_than_a_herd_or_a_plague() {
    const { assert!(MAX_ANIMALS_PER_PLAYER >= 2) };
    const { assert!(MAX_ANIMALS >= MAX_ANIMALS_PER_PLAYER) };
    const { assert!(MAX_ANIMALS <= 1000, "an unbounded entity list with a network cost") };
    // ...and the sea's, on the same terms: room for a school, and a
    // ceiling on what twenty players on one coast cost the wire.
    const { assert!(MAX_FISH_PER_PLAYER >= 5, "no room for a school") };
    const { assert!(MAX_FISH >= MAX_FISH_PER_PLAYER) };
    const { assert!(MAX_FISH + MAX_ANIMALS <= 1000, "an unbounded entity list with a network cost") };
    // The shore's allowance is a flock, and it is spent from the land's
    // hard ceiling (`MAX_ANIMALS`), so it adds nothing to that sum.
    const { assert!(MAX_SEABIRDS_PER_PLAYER >= 2, "no room for a flock") };
    const { assert!(MAX_SEABIRDS_PER_PLAYER <= MAX_ANIMALS) };
}

#[test]
fn a_fish_lives_in_the_water_and_no_rule_about_legs_applies_to_it() {
    use crate::worldgen::Biome;
    let swimmers: Vec<&str> = Species::ALL.iter().filter(|s| s.swims()).map(|s| s.name()).collect();
    assert_eq!(swimmers, ["fish", "cod", "trout", "pike", "herring"]);
    for species in Species::ALL.iter().copied().filter(|s| s.swims()) {
        // It gives itself where it dies, and there is no body to cut.
        assert_eq!(species.carcass(), None, "a {} left a carcass", species.name());
        assert!(species.butchering().is_empty());
        assert_eq!(carcass_at_stage(species, 0), crate::types::BLOCK_AIR);
        assert!(
            species.drops().iter().all(|&(b, _)| b == crate::types::BLOCK_RAW_FISH),
            "a {} drops something that is not fish",
            species.name()
        );
        // Harmless, and nothing hunts it or is hunted by it.
        assert!(!species.is_hostile() && !species.is_predator());
        assert!(Species::ALL.iter().all(|s| !s.hunts(species)));
        assert!(!species.flies() && !species.needs_trees());
    }
    // A school is several; a cod is one, and only in the sea.
    assert!(group_size(Species::Fish).0 >= 3, "a school of fewer than three is two fish");
    assert_eq!(group_size(Species::Cod), (1, 1));
    assert!(Species::Cod.lives_in(Biome::Ocean));
    assert!(!Species::Cod.lives_in(Biome::River), "a cod in a river");
    assert!(Species::Fish.lives_in(Biome::River) && Species::Fish.lives_in(Biome::Ocean));
    // ...and a cod is the bigger meal, which is what the deep water is for.
    let fish = |s: Species| s.drops().iter().map(|&(_, n)| n).sum::<u32>();
    assert!(fish(Species::Cod) > fish(Species::Fish));
}

#[test]
fn each_kind_of_water_has_its_own_fish_and_only_the_school_is_in_all_of_them() {
    // **The map of the water, as the spawner reads it.** The whole point
    // of three more swimmers is that where a player fishes decides what
    // they get: cold running water is a trout, a warm still lake is a
    // pike, the shallow sea is a herring and the deep sea is a cod. If
    // any two of those tables ever overlap, the place stops deciding and
    // the fish are decoration again -- so this test is the rule.
    use crate::worldgen::Biome;
    let lives = |species: Species| -> Vec<&'static str> {
        Biome::ALL.iter().filter(|&&b| species.lives_in(b)).map(|b| b.name()).collect()
    };
    assert_eq!(
        lives(Species::Trout),
        ["birch forest", "bog", "taiga", "tundra", "mountains", "snowy peaks", "river"],
        "the trout has left the cold running water"
    );
    assert_eq!(
        lives(Species::Pike),
        ["savanna", "plains", "forest", "dead forest", "swamp", "steppe", "hills"],
        "the pike has left the warm still water"
    );
    assert_eq!(lives(Species::Herring), ["ocean", "beach"], "the herring has left the coast");
    // No country holds both of the fresh-water two: that is the cold
    // half and the warm half of the land, and walking from one to the
    // other is the mechanic.
    assert!(
        !Biome::ALL.iter().any(|&b| Species::Trout.lives_in(b) && Species::Pike.lives_in(b)),
        "a trout and a pike in the same water"
    );
    // ...and neither of them is ever in the sea, where the cod and the
    // herring are, and the herring is never inland.
    for &salt in &[Biome::Ocean, Biome::Beach] {
        assert!(!Species::Trout.lives_in(salt) && !Species::Pike.lives_in(salt));
    }
    assert!(!Species::Herring.lives_in(Biome::River));
    // The plain school is still the fish that is everywhere: something
    // has to be in the pond a player dug.
    assert!(Biome::ALL.iter().all(|&b| Species::Fish.lives_in(b)));
    // And the size of the catch is the size of the fish, which is what
    // makes one water worth walking to over another. See `drops`.
    let fish = |s: Species| s.drops().iter().map(|&(_, n)| n).sum::<u32>();
    assert_eq!(fish(Species::Herring), fish(Species::Fish));
    assert!(fish(Species::Fish) < fish(Species::Trout));
    assert!(fish(Species::Trout) < fish(Species::Pike));
    assert_eq!(fish(Species::Pike), fish(Species::Cod));
}

#[test]
fn a_gull_lives_on_the_coast_and_nowhere_inland() {
    use crate::worldgen::Biome;
    for &biome in Biome::ALL {
        assert_eq!(
            Species::Gull.lives_in(biome),
            matches!(biome, Biome::Ocean | Biome::Beach),
            "a gull and the {} disagree",
            biome.name()
        );
    }
    // The one that soars is a bird, and the only one.
    let soaring: Vec<&str> = Species::ALL.iter().filter(|s| s.soars()).map(|s| s.name()).collect();
    assert_eq!(soaring, ["gull"]);
    assert!(Species::ALL.iter().all(|s| !s.soars() || s.flies()), "something soars without flying");
}

#[test]
fn a_gull_is_hunted_by_getting_near_it_and_gives_feathers_where_it_falls() {
    // **The hunt is the stalk**: it notices you further off than a spear
    // reaches, and not so far that nothing on a beach can hide you.
    let reach = crate::combat::SPEAR_REACH;
    assert!(Species::Gull.awareness() > reach, "a gull lets a spear walk up to it");
    assert!(Species::Gull.awareness() < Species::Fowl.awareness(), "a gull warier than a grouse");
    assert!(!Species::Gull.is_hostile());
    assert!(Species::Gull.health() <= Species::Fowl.health(), "a gull is more than one good hit");
    // No body; feathers and a mouthful instead, and feathers are
    // something (kindling) rather than a dead end.
    assert_eq!(Species::Gull.carcass(), None);
    assert!(Species::Gull.drops().iter().any(|&(b, _)| b == BLOCK_FEATHER));
    assert!(
        crate::hearth::fuel_seconds(BLOCK_FEATHER).is_some(),
        "a feather burns for nothing, which makes the gull's drop a dead end"
    );
    // ...and its flock is counted against the shore, not the meadow.
    assert_eq!(per_player_cap(Species::Gull), MAX_SEABIRDS_PER_PLAYER);
    assert!(group_size(Species::Gull).1 as usize <= MAX_SEABIRDS_PER_PLAYER);
}

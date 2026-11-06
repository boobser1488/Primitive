use super::*;
// The table's rows moved to `crafting/`, and the block names went with them.
use crate::types::*;
use crate::inventory::{MAX_STACK, SLOTS};

/// `craft` with the blow landing, as a bool: did it come out?
///
/// Nearly every test here is about *what a recipe costs and makes*,
/// not about the knapping roll, and for those the roll is noise.
/// The tests that are about the roll call `craft` themselves with
/// `Attempt::Fails`.
fn made(pack: &mut Inventory, recipe: &Recipe, heat: Heat) -> bool {
    craft(pack, recipe, heat, Attempt::Succeeds).is_made()
}

/// Standing at every hearth and every workshop at once: what a row
/// asks for is never the station.
const ANYWHERE: Heat = Heat { fire: true, kiln: true, bloomery: true, workshops: 0b1111 };

/// A chest loaded with everything a row asks for, twice over -- twice
/// because a rework wants one of the thing it works *and* the thing it
/// works it with, and the second copy is what stops the two fighting.
fn everything_for(recipe: &Recipe) -> Inventory {
    let mut pack = Inventory::chest();
    for &(block, amount) in recipe.inputs {
        pack.add(block, amount * 2);
    }
    pack
}

/// **Nothing to say is the one answer a refusal may never give.** The
/// player's complaint that started this was that the ladder is
/// invisible, and a row that is greyed out for a reason the screen
/// does not name is the ladder at its most invisible: the menu knows
/// exactly why and keeps it.
#[test]
fn every_recipe_that_cannot_be_made_names_what_is_missing() {
    for recipe in RECIPES {
        let empty = Inventory::new();
        let short = shortfall(&empty, recipe, Heat::NONE);
        assert!(!short.is_empty(), "{} refuses an empty-handed player silently", recipe.name);
        // ...and it names a *thing*, not only a place to stand: told
        // only "go to the kiln", a player walks to the kiln and is
        // refused again for the ore they never had.
        assert!(
            short.iter().any(|s| !matches!(s, Shortfall::Station(_) | Shortfall::NoRoom)),
            "{} tells an empty-handed player where to stand and never what to bring",
            recipe.name,
        );
    }
}

/// The list and the verdict are one thing said twice, so they have to
/// agree everywhere -- a row with nothing missing that is then refused
/// is a menu that lies, and a row that is offered with something still
/// named is a menu that nags.
#[test]
fn a_recipe_is_short_of_nothing_exactly_when_it_can_be_made() {
    // A retired row is never offered, so no list is ever read for it.
    for recipe in RECIPES.iter().filter(|r| !is_retired(r)) {
        for (heat, where_) in [(Heat::NONE, "in a field"), (ANYWHERE, "at every fire")] {
            for (pack, what) in [(Inventory::new(), "empty-handed"), (everything_for(recipe), "loaded")] {
                let ready = feasibility(&pack, recipe, heat).is_ready();
                let short = shortfall(&pack, recipe, heat);
                assert_eq!(
                    ready,
                    short.is_empty(),
                    "{} {what} {where_}: ready is {ready} and the list is {short:?}",
                    recipe.name,
                );
            }
        }
    }
}

/// Take one thing away and that is the one thing named -- with the
/// count, because "you need flint" to somebody holding one flint of
/// the two a row wants is a sentence that reads as a lie.
#[test]
fn taking_one_ingredient_out_of_the_pack_names_that_ingredient_and_how_many() {
    let planks = RECIPES.iter().find(|r| r.name == "planks").expect("planks");
    let (log, need) = planks.inputs[0];
    let mut pack = Inventory::new();
    pack.add(log, need);
    pack.add(BLOCK_STONE_AXE, 1);
    assert!(shortfall(&pack, planks, ANYWHERE).is_empty(), "a loaded pack was short of something");
    pack.take_exact(log, need);
    assert_eq!(
        shortfall(&pack, planks, ANYWHERE),
        vec![Shortfall::Ingredient { block: log, have: 0, need }],
    );
}

/// A row done at a kiln says so *as well as* naming the ore, because
/// the two are different walks. See `Feasibility::NeedsForge`.
#[test]
fn a_hearth_row_in_a_meadow_names_the_hearth_as_well_as_what_is_short() {
    let copper = RECIPES
        .iter()
        .find(|r| r.station == Station::Forge && !r.inputs.is_empty())
        .expect("a forge row");
    let short = shortfall(&Inventory::new(), copper, Heat::NONE);
    assert!(short.contains(&Shortfall::Station(Station::Forge)), "{short:?}");
    assert!(short.iter().any(|s| matches!(s, Shortfall::Ingredient { .. })), "{short:?}");
    // ...and standing at the kiln takes that line away and leaves the
    // ore: the player has done the half they were told to do.
    let at_the_kiln = Heat { kiln: true, ..Heat::NONE };
    assert!(!shortfall(&Inventory::new(), copper, at_the_kiln).iter().any(|s| matches!(s, Shortfall::Station(_))));
}

/// **"What is this for" is a question the table can answer.** A player
/// holding their first flint is not looking for a recipe called flint;
/// there is none. See [`uses`].
#[test]
fn a_thing_in_the_hand_can_be_asked_what_it_is_for() {
    let rows: Vec<&str> = uses(BLOCK_FLINT).map(|(_, r)| r.name).collect();
    assert!(!rows.is_empty(), "flint goes into nothing");
    assert!(rows.contains(&"flint flakes"), "knapping is not among what flint is for: {rows:?}");
    // ...and every row it names really does take one, by kind: a lit
    // kiln in the hand finds the rows a cold one is in.
    for (index, recipe) in uses(BLOCK_KILN) {
        assert_eq!(RECIPES[index].name, recipe.name);
        assert!(recipe.inputs.iter().any(|&(b, _)| crate::types::block_kind(b) == BLOCK_KILN));
    }
    // A thing nothing is made of is an honest empty answer, not a panic.
    assert_eq!(uses(crate::types::KIND_MASK).count(), 0);
}

#[test]
fn a_light_can_be_made_out_of_a_wood_that_has_no_grass_growing_in_it() {
    // The hole the fungus was added to close. Every torch row asked
    // for fibre, fibre comes off tall grass, and the dead forest,
    // the bog and the deep taiga grow none -- so the dark places
    // were the places a player could not make a light, and the
    // answer was to remember to bring one.
    //
    // Nothing here mentions fibre or a fire: a stick, a fungus off
    // a fallen trunk, and hands.
    //
    // The rows that make a *light* out of a fungus. The poultice
    // spends a fungus too (see `injury`) and is not a light, so it is
    // left out rather than counted as a third torch that is not one.
    let fungus_rows: Vec<&Recipe> = RECIPES
        .iter()
        .filter(|r| r.output.0 != BLOCK_POULTICE)
        .filter(|r| r.inputs.iter().any(|&(b, _)| b == BLOCK_BRACKET_FUNGUS))
        .collect();
    assert_eq!(fungus_rows.len(), 2, "the wad and the re-wad");
    for row in &fungus_rows {
        assert_eq!(row.station, Station::Hands);
        assert!(!row.inputs.iter().any(|&(b, _)| b == BLOCK_FIBER));
        assert_eq!(row.output.0, BLOCK_TORCH);
    }

    let mut pack = Inventory::new();
    pack.add(BLOCK_STICK, 1);
    pack.add(BLOCK_BRACKET_FUNGUS, 1);
    let wad = RECIPES
        .iter()
        .find(|r| r.name == "fungus torch")
        .expect("the fungus torch");
    assert!(made(&mut pack, wad, Heat::NONE));
    assert_eq!(pack.count(BLOCK_TORCH), 1);

    // ...and it is the *same* torch the fibre makes. A better one
    // would make the grass row the wrong answer everywhere, and
    // then this would be a replacement rather than a second way.
    let grass = RECIPES
        .iter()
        .find(|r| r.name == "torch")
        .expect("the fibre torch");
    assert_eq!(wad.output, grass.output);
}

#[test]
fn fly_agaric_goes_onto_a_spear_and_the_spear_is_still_the_same_spear() {
    // **The poison is a bit of the weapon's own id**, which is what
    // makes it survive a save, a chest and a dropped stack without
    // a new item or a new field anywhere. What this holds is the
    // two halves of that: every spear has a row that puts the paste
    // on, and what comes out is the *same weapon* with one bit set
    // -- not a different weapon that happens to look similar.
    use crate::types::{is_poisoned, is_weapon, block_kind, unpoisoned};
    let spears = [
        BLOCK_FLINT_SPEAR,
        BLOCK_BONE_SPEAR,
        BLOCK_COPPER_SPEAR,
        BLOCK_BRONZE_SPEAR,
        BLOCK_IRON_SPEAR,
    ];
    for spear in spears {
        let row = RECIPES
            .iter()
            .find(|r| {
                r.inputs.iter().any(|&(b, _)| b == spear)
                    && r.inputs.iter().any(|&(b, _)| b == BLOCK_TOADSTOOL)
            })
            .unwrap_or_else(|| panic!("{} cannot be poisoned", crate::types::block_name(spear)));
        assert_eq!(row.station, Station::Hands, "smearing a mushroom is not hot work");
        assert!(is_poisoned(row.output.0), "{} came out clean", row.name);
        assert_eq!(
            unpoisoned(row.output.0),
            spear,
            "{} came out as a different weapon",
            row.name
        );
        assert!(is_weapon(row.output.0) && block_kind(row.output.0) == spear);
    }

    // ...and it is made by hand, out of two toadstools, which are
    // the one thing in the world that is deliberately not food.
    let mut pack = Inventory::new();
    pack.add(BLOCK_FLINT_SPEAR, 1);
    pack.add(BLOCK_TOADSTOOL, 2);
    let row = RECIPES.iter().find(|r| r.name == "poison spear").expect("the row");
    assert!(made(&mut pack, row, Heat::NONE));
    assert_eq!(pack.count(BLOCK_TOADSTOOL), 0, "the toadstools were not spent");
    // Counted by *exact id* rather than by `count`, which answers
    // by kind: a poisoned spear is still a flint spear as far as
    // stacking, weight and the hotbar are concerned, and that is
    // the point of putting the paste in the variant field. What
    // must be true is that the pack now holds the poisoned one and
    // not the clean one.
    let held: Vec<crate::types::BlockId> = pack
        .slots()
        .iter()
        .flatten()
        .filter(|s| crate::types::is_weapon(s.block))
        .map(|s| s.block)
        .collect();
    assert_eq!(held, vec![crate::types::poisoned(BLOCK_FLINT_SPEAR)]);
}

#[test]
fn every_ingredient_in_the_game_can_actually_be_got() {
    // **The progression audit, as one closure.** A recipe that asks
    // for something nothing in the world produces is a dead end,
    // and it is the kind of dead end nobody notices: the row is in
    // the menu, it is greyed out for ever, and the player assumes
    // they have not found the thing yet.
    //
    // So: everything a player can *come by* is gathered here --
    // what a block drops when it is broken, what it leaves behind,
    // what an animal gives under a knife, what a rack cures, what a
    // hearth cooks, and what every recipe makes or hands back --
    // and then every ingredient of every recipe has to be in that
    // set. Nothing here is about *when* a thing becomes available,
    // which is the tech tree's business; this is the weaker and
    // more important question of whether it becomes available at
    // all.
    use crate::types::{block_kind, block_name};
    let mut gettable: std::collections::HashSet<BlockId> = std::collections::HashSet::new();

    // What the world gives when you break it, and what a picked
    // plant leaves standing.
    for def in crate::blocks::BLOCKS {
        if let Some(drop) = def.drop {
            gettable.insert(block_kind(drop));
        }
        if let Some(rest) = def.leaves_behind {
            gettable.insert(block_kind(rest));
        }
    }
    // ...what an animal is worth under a knife, and what it drops
    // where it fell.
    for species in crate::animals::Species::ALL {
        for &(block, _) in species.butchering() {
            gettable.insert(block_kind(block));
        }
        for &(block, _) in species.drops() {
            gettable.insert(block_kind(block));
        }
    }
    // ...and what a thing becomes *on its own*, which is the source
    // that is neither a drop nor a recipe: a lit torch burns down to
    // a spent one in the pack (see the torch clock in `inventory`),
    // a picked bush fills again, a robbed nest is laid in again. The
    // first run of this audit forgot the torch and called the two
    // re-wadding rows unreachable -- the audit being wrong about the
    // world rather than the world being wrong, which is exactly the
    // mistake a list like this invites.
    gettable.insert(block_kind(crate::types::BLOCK_TORCH_SPENT));
    // ...a bowl held under a kept ewe (`husbandry`), and what a young
    // cheese and a must become on their own (`ferment`).
    gettable.insert(crate::types::BLOCK_BOWL_MILK);
    gettable.insert(crate::types::BLOCK_CHEESE);
    gettable.insert(crate::types::BLOCK_JUG_MEAD);
    // ...and the dairy's: a jug held under the ewe, rennet out of a young
    // one's heap (`youth::drops`), the young cheese lifted out of a barrel
    // with salt (`dairy`).
    gettable.insert(crate::types::BLOCK_JUG_MILK);
    gettable.insert(crate::types::BLOCK_RENNET);
    gettable.insert(crate::types::BLOCK_CURD);
    for &(id, _) in crate::types::ALL_BLOCK_IDS {
        if let Some(ripe) = crate::types::ripens_into(id) {
            gettable.insert(block_kind(ripe));
        }
    }


    // ...what a rack cures and a hearth cooks.
    for &(id, _) in crate::types::ALL_BLOCK_IDS {
        if let Some(cured) = crate::rack::cures_into(id) {
            gettable.insert(block_kind(cured));
        }
    }
    // ...and what every recipe makes or gives back. Recipes feed
    // each other, so this is a closure rather than one pass: flour
    // is only gettable because grain is, and dough only because
    // flour is.
    loop {
        let before = gettable.len();
        for recipe in RECIPES {
            let inputs_known = recipe
                .inputs
                .iter()
                .all(|&(block, _)| gettable.contains(&block_kind(block)));
            if !inputs_known {
                continue;
            }
            gettable.insert(block_kind(recipe.output.0));
            for &(block, _) in recipe.returns {
                gettable.insert(block_kind(block));
            }
        }
        if gettable.len() == before {
            break;
        }
    }

    let missing: Vec<&str> = RECIPES
        .iter()
        .flat_map(|r| r.inputs.iter())
        .map(|&(block, _)| block_kind(block))
        .filter(|block| !gettable.contains(block))
        .map(block_name)
        .collect();
    assert!(
        missing.is_empty(),
        "nothing in the world produces: {missing:?}"
    );

    // ...and the other half of the same question: every recipe has
    // to be reachable, or it is a row nobody can ever run.
    let stranded: Vec<&str> = RECIPES
        .iter()
        .filter(|r| {
            !r.inputs
                .iter()
                .all(|&(block, _)| gettable.contains(&block_kind(block)))
        })
        .map(|r| r.name)
        .collect();
    assert!(stranded.is_empty(), "these rows can never be run: {stranded:?}");
}

#[test]
fn there_is_a_spear_for_every_age_and_the_bone_one_is_the_worst() {
    // The ladder the four spears exist to make. Bone comes before
    // flint and is worse than it, which is the whole reason to knap
    // one; each metal outlasts the last. Damage is the server's
    // (`hunting_damage`), so what this holds is the half that lives
    // here: what each costs and how long it lasts.
    use crate::blocks::definition;
    let order = [
        BLOCK_BONE_SPEAR,
        BLOCK_FLINT_SPEAR,
        BLOCK_COPPER_SPEAR,
        BLOCK_BRONZE_SPEAR,
        BLOCK_IRON_SPEAR,
    ];
    let mut last = 0;
    for spear in order {
        let thrusts = definition(spear).durability.expect("a spear wears out");
        assert!(
            thrusts > last,
            "{} lasts {thrusts} thrusts, which is no better than the one before it",
            crate::types::block_name(spear)
        );
        last = thrusts;
        assert!(crate::types::is_weapon(spear));
    }

    // ...and the bone one costs nothing that has to be knapped: a
    // bone, a haft and a cord, all of which a player has on their
    // first evening. That is the rung it exists to be.
    let bone = RECIPES.iter().find(|r| r.name == "bone spear").expect("the row");
    assert_eq!(bone.station, Station::Hands);
    assert!(bone.inputs.iter().any(|&(b, _)| b == BLOCK_BONE));
    assert!(!bone.inputs.iter().any(|&(b, _)| b == BLOCK_FLINT));
}

#[test]
fn a_hunter_can_dress_in_fur_before_there_is_a_tannery() {
    // What the fur set is for. Leather is a kill, a rack and a
    // wait; wool is a sheep and shears. Both are answers a player
    // has on their third day and neither is an answer they have on
    // their first cold night -- so the coat that costs one animal
    // and its own sinew is the rung the ladder was missing.
    //
    // No fire, no fibre, no rack: everything this asks for came off
    // the animal.
    let mut pack = Inventory::new();
    pack.add(BLOCK_PELT, 4);
    pack.add(BLOCK_SINEW, 2);
    let cloak = RECIPES
        .iter()
        .find(|r| r.name == "fur cloak")
        .expect("the fur cloak");
    assert_eq!(cloak.station, Station::Hands);
    assert!(made(&mut pack, cloak, Heat::NONE));
    assert_eq!(pack.count(BLOCK_FUR_CLOAK), 1);
    assert!(crate::equipment::is_wearable(BLOCK_FUR_CLOAK));

    // A bear does it in one, because a bear's hide is one piece of
    // skin the size of four.
    let mut from_a_bear = Inventory::new();
    from_a_bear.add(BLOCK_BEAR_HIDE, 2);
    from_a_bear.add(BLOCK_SINEW, 2);
    let bear = RECIPES
        .iter()
        .find(|r| r.name == "bear cloak")
        .expect("the bear cloak");
    assert!(made(&mut from_a_bear, bear, Heat::NONE));
    assert_eq!(from_a_bear.count(BLOCK_FUR_CLOAK), 1);
}

#[test]
fn a_stand_of_wild_cotton_is_the_start_of_a_shirt() {
    // The whole chain, link by link, so the day a link is lost the
    // assertion that fails names it. A wild stand gives a boll and its
    // seed; the seed goes in tilled earth and nowhere wilder; it ripens
    // in two stages; the ripe plant gives two bolls and its seed back;
    // four bolls are a bolt; a bolt and thread are each of the four
    // garments, by hand; and each of those goes on in a slot of its own.
    use crate::blocks::definition;
    use crate::equipment::{slot_of, Slot};
    use crate::types::{
        also_drops, block_drop_count, can_grow_on, is_placeable, ripens_into,
        BLOCK_COTTON_PLANT, BLOCK_COTTON_RIPE, BLOCK_COTTON_SEEDS, BLOCK_FARMLAND,
        BLOCK_GRASS, BLOCK_WILD_COTTON,
    };
    assert_eq!(definition(BLOCK_WILD_COTTON).drop, Some(BLOCK_COTTON));
    assert_eq!(also_drops(BLOCK_WILD_COTTON), Some((BLOCK_COTTON_SEEDS, 1)));
    assert_eq!(ripens_into(BLOCK_WILD_COTTON), None, "a wild stand of cotton grows back");
    assert!(can_grow_on(BLOCK_WILD_COTTON, BLOCK_GRASS));
    assert!(!can_grow_on(BLOCK_WILD_COTTON, BLOCK_FARMLAND), "a wild stand can be sown as a crop");

    assert!(is_placeable(BLOCK_COTTON_SEEDS), "cotton seed cannot be sown");
    assert!(can_grow_on(BLOCK_COTTON_SEEDS, BLOCK_FARMLAND));
    assert!(!can_grow_on(BLOCK_COTTON_SEEDS, BLOCK_GRASS), "cotton grows without a hoe");
    assert_eq!(ripens_into(BLOCK_COTTON_SEEDS), Some(BLOCK_COTTON_PLANT));
    assert_eq!(ripens_into(BLOCK_COTTON_PLANT), Some(BLOCK_COTTON_RIPE));
    assert_eq!(ripens_into(BLOCK_COTTON_RIPE), None);
    assert_eq!(definition(BLOCK_COTTON_PLANT).drop, Some(BLOCK_COTTON_SEEDS));
    assert_eq!(definition(BLOCK_COTTON_RIPE).drop, Some(BLOCK_COTTON));
    assert_eq!(block_drop_count(BLOCK_COTTON_RIPE), 2);
    assert_eq!(also_drops(BLOCK_COTTON_RIPE), Some((BLOCK_COTTON_SEEDS, 1)));

    let bolt = RECIPES
        .iter()
        .find(|r| r.output.0 == BLOCK_CLOTH)
        .expect("nothing weaves cloth");
    assert_eq!(bolt.inputs.to_vec(), vec![(BLOCK_COTTON, 4)]);
    assert_eq!(bolt.station, Station::Hands, "weaving wants a station nobody can build");
    for (garment, slot) in [
        (BLOCK_CLOTH_CAP, Slot::Head),
        (BLOCK_CLOTH_TUNIC, Slot::Chest),
        (BLOCK_CLOTH_TROUSERS, Slot::Legs),
        (BLOCK_CLOTH_WRAPS, Slot::Feet),
    ] {
        let recipe = RECIPES
            .iter()
            .find(|r| r.output.0 == garment)
            .unwrap_or_else(|| panic!("nothing sews {garment}"));
        assert_eq!(recipe.station, Station::Hands, "{} needs a station", recipe.name);
        for (input, _) in recipe.inputs {
            assert!(
                matches!(*input, BLOCK_CLOTH | BLOCK_FIBER),
                "{} wants {input}, which a cotton field does not give",
                recipe.name,
            );
        }
        assert_eq!(slot_of(garment), Some(slot), "{} goes on nowhere", recipe.name);
    }
}

#[test]
fn every_crop_gives_back_the_seed_it_was_sown_from() {
    // A field has to be able to sow itself again, or every harvest
    // sends the player back to the wild stand -- see
    // `types::also_drops`. Walked from every seed a player can put in
    // tilled earth to the last stage it ripens into, so a third crop
    // added without its seed row goes red here the day it is added.
    use crate::types::{
        also_drops, block_name, can_grow_on, ripens_into, BLOCK_FARMLAND, BLOCK_GRASS,
        PLACEABLE_BLOCKS,
    };
    let mut crops = 0;
    for &seed in PLACEABLE_BLOCKS {
        let sown = can_grow_on(seed, BLOCK_FARMLAND)
            && !can_grow_on(seed, BLOCK_GRASS)
            && ripens_into(seed).is_some();
        if !sown {
            continue;
        }
        let mut ripe = seed;
        while let Some(next) = ripens_into(ripe) {
            ripe = next;
        }
        assert_eq!(
            also_drops(ripe),
            Some((seed, 1)),
            "a ripe {} does not give back one {}",
            block_name(ripe),
            block_name(seed)
        );
        crops += 1;
    }
    assert!(crops >= 2, "only {crops} crop(s) found; the walk is reading the wrong list");
}

#[test]
fn wool_dresses_a_player_with_no_fire_and_no_metal() {
    // **The gate this material exists to open.** Warm clothing used
    // to sit behind the hunt: leather means a kill, a rack and a
    // wait, and the north means leather. Wool is meant to be
    // reachable by somebody who has done none of that -- so every
    // one of the four has to be `Hands`, not a fire and certainly
    // not a forge. One row moved to `Heat` and the whole point of
    // the chain is gone, silently.
    let woollens = [
        BLOCK_WOOL_CAP,
        BLOCK_WOOL_TUNIC,
        BLOCK_WOOL_LEGGINGS,
        BLOCK_WOOL_BOOTS,
    ];
    for want in woollens {
        let recipe = RECIPES
            .iter()
            .find(|r| r.output.0 == want)
            .unwrap_or_else(|| panic!("nothing makes {want}"));
        assert_eq!(
            recipe.station,
            Station::Hands,
            "{} needs a station a cold player has not got",
            recipe.name,
        );
        // ...and out of wool and thread, with nothing smelted,
        // fired or tanned anywhere in it.
        for (input, _) in recipe.inputs {
            assert!(
                matches!(*input, BLOCK_WOOL | BLOCK_FIBER),
                "{} wants {input}, which is not something a sheep and a field provide",
                recipe.name,
            );
        }
    }
}

/// A lit campfire within reach and nothing else.
const FIRE: Heat = Heat { fire: true, ..Heat::NONE };
/// A lit kiln, which is a fire as well -- see `Heat::allows`. Most
/// of the tests below want "every station available" and this is it.
const KILN: Heat = Heat { kiln: true, ..Heat::NONE };
/// Standing between all three, which no player ever is and every
/// test that is not *about* stations wants.
const ANY_FIRE: Heat = Heat { fire: true, kiln: true, bloomery: true, workshops: 0 };
use crate::types::{is_item, is_known_block, is_placeable};

#[test]
fn every_recipe_is_made_of_real_blocks() {
    for r in RECIPES {
        assert!(!r.name.is_empty(), "a recipe with no name");
        // The menu draws the name beside the row's status text, in a
        // column the width of the slot grid. Prose does not fit --
        // see the note on the field.
        assert!(r.name.len() <= 14, "'{}' is too long for a recipe row", r.name);
        assert!(!r.inputs.is_empty(), "{} costs nothing", r.name);
        for &(block, amount) in r.inputs {
            assert!(is_known_block(block), "{} takes an unknown block", r.name);
            assert!(amount > 0, "{} takes zero of something", r.name);
        }
        assert!(is_known_block(r.output.0), "{} makes an unknown block", r.name);
        assert!(r.output.1 > 0, "{} makes nothing", r.name);
        // Everything craftable has to be placeable *or* an item with
        // a use. An unplaceable output that nothing else wants is a
        // slot the player fills once and can never empty.
        //
        // The tools are the reason this is not simply "placeable":
        // a pickaxe is the first craftable thing in the game that is
        // neither put down nor consumed, it is *used*, and what
        // makes it legitimate is `break_seconds_with` asking for it.
        assert!(
            is_placeable(r.output.0) || is_item(r.output.0),
            "{} makes something that can neither be placed nor carried",
            r.name
        );
        if is_item(r.output.0) {
            let is_tool = crate::blocks::definition(r.output.0).tool.is_some();
            let feeds_something = RECIPES
                .iter()
                .any(|other| other.inputs.iter().any(|&(b, _)| b == r.output.0));
            // **The exception list is empty, and that is the news.**
            // Bronze and iron used to be smelted and then sit there:
            // the tools they were for had been taken out, so the
            // metal chain ended in a chest of ingots nothing wanted.
            // The nine metal tools are what closed it. Anything an
            // item is made for is now either a tool or an
            // ingredient, with no third case -- and if a fourth
            // dead-end item ever appears, this is where it will
            // fail rather than in a player's pack.
            //
            // Food is a tool in the sense that matters here: it is
            // used rather than placed or consumed by a recipe.
            let is_food = crate::food::is_food(r.output.0);
            // ...and the fourth case the note above predicted, which
            // arrived with the hoe: a thing that is used *on the
            // world* rather than mined with, built from or eaten.
            // See `types::is_implement`, which is a list rather than
            // a name checked here.
            let is_implement = crate::types::is_implement(r.output.0);
            // ...and the fifth and sixth, which arrived together in
            // 1.7: a garment, which is spent by stopping blows until
            // it is gone, and a jug, which is spent by being drunk
            // from. Both are "used rather than placed or consumed by
            // a recipe", which is the category `is_tool` and
            // `is_food` were already standing in for.
            let is_worn = crate::equipment::is_wearable(r.output.0);
            let is_vessel = crate::types::is_vessel(r.output.0);
            // ...and the seventh, which arrived with the dark: a
            // torch, which is spent by *burning* and is the only
            // thing here whose use is neither a swing nor a
            // mouthful. See `types::is_torch`.
            let is_torch = crate::types::is_torch(r.output.0);
            // ...and the eighth: a weapon, spent on animals. See
            // `types::is_weapon`.
            let is_weapon = crate::types::is_weapon(r.output.0);
            // ...and the ninth: a raft, spent by being launched onto
            // water (`raft::launch`). A single id rather than a list,
            // because nothing else in the game becomes a body.
            let is_boat = crate::types::block_kind(r.output.0) == crate::types::BLOCK_RAFT;
            // ...and the tenth: a dressing, spent by being put on a
            // wound (`injury::Injuries::treat`). Checked through
            // `Treatment::of`, which is the one list of what dresses
            // what, so a new dressing is a row there and not a name
            // here.
            let is_dressing = crate::injury::Treatment::of(r.output.0).is_some();
            // ...and the eleventh: a rod, spent by the fish it lands,
            // and the bait, spent by the fish that takes it
            // (`fishing`). Not an implement: `is_implement` is also what
            // butchery asks for an edge, and a rod has none.
            // ...and the bait on its hook, spent by the fish that takes
            // it (`fishing::Bait`). Asked through `Bait::of_block`, so a
            // bait added there needs nothing here.
            let is_tackle = crate::types::block_kind(r.output.0) == crate::types::BLOCK_FISHING_ROD
                || crate::fishing::Bait::of_block(r.output.0).is_some();
            // ...and the twelfth: a hammer or a chisel, which is held
            // *while* something else is made -- at the bench, at the
            // mason's block and at the anvil. See
            // `types::is_workshop_tool` for why it is not any of the
            // eleven above.
            let is_workshop_tool = crate::types::is_workshop_tool(r.output.0);
            // ...and the thirteenth: an instrument, read in the hand
            // and spent on nothing. See `types::is_instrument`.
            let is_instrument = crate::types::is_instrument(r.output.0);
            // ...and the fourteenth: a lump of daub or cob, spent by being
            // laid into a wall where it stands (`build::is_laid`).
            let is_laid = crate::build::is_laid(r.output.0);
            // ...and the fifteenth: tack, spent by being put on a horse.
            // See `types::is_tack`.
            let is_tack = crate::types::is_tack(r.output.0);
            // ...and the sixteenth: a must or a young cheese, spent by
            // becoming something else on its own (`ferment`) -- and the
            // three things set on the ground and left to work
            // (`snare`, `pitfall`, `saltpan`), spent by the world.
            // ...and the seventeenth: the arms -- a bow spent by shooting,
            // an arrow by being shot, a shield by the blows it turns, a
            // club by the ones it lands (`arms`). The heads are not here:
            // an arrow is what they are for.
            let is_arm = crate::arms::ALL.contains(&crate::types::block_kind(r.output.0))
                && !crate::arms::is_arrowhead(r.output.0);
            let is_working = crate::ferment::is_working(r.output.0)
                || crate::snare::is_snare(r.output.0)
                || crate::saltpan::is_pan(r.output.0)
                || crate::types::block_kind(r.output.0) == crate::types::BLOCK_PIT_COVER;
            assert!(
                is_tool
                    || is_arm
                    || is_working
                    || is_tack
                    || is_instrument
                    || is_laid
                    || is_workshop_tool
                    || is_tackle
                    || is_dressing
                    || is_boat
                    || is_weapon
                    || feeds_something
                    || is_food
                    || is_implement
                    || is_worn
                    || is_vessel
                    || is_torch,
                "{} makes an item with nothing to do",
                r.name
            );
        }
    }
}

#[test]
fn no_recipe_makes_its_own_ingredient_for_free() {
    // A recipe whose output is also one of its inputs, at a higher
    // count, is an infinite item generator.
    for r in RECIPES {
        for &(block, amount) in r.inputs {
            if block == r.output.0 {
                // A hone takes one tool and hands back that one tool,
                // worked: the same count, and not a generator.
                assert!(
                    r.output.1 < amount || (is_rework(r) && r.output.1 == amount),
                    "{} turns {amount} into {} of the same block",
                    r.name,
                    r.output.1
                );
            }
        }
    }
}

#[test]
fn a_recipe_loop_cannot_multiply_blocks() {
    // Planks and logs used to convert both ways, and a round trip had to
    // lose material or a player could sit in the menu making logs. Now
    // they go one way only: a log of any wood split into boards stays
    // boards, whatever else in the table is run on them after.
    for wood in crate::wood::WOODS.iter() {
        let mut pack = Inventory::new();
        pack.add(wood.log, 4);
        pack.add(BLOCK_STONE_AXE, 1);
        let split = RECIPES
            .iter()
            .find(|r| r.output.0 == wood.planks && r.inputs.contains(&(wood.log, 1)) && !is_retired(r))
            .unwrap_or_else(|| panic!("no way to split {}", crate::types::block_name(wood.log)));
        while made(&mut pack, split, KILN) {}
        // Every row, a few times over: bounded, because a row that hands
        // its own tool back would otherwise spin here forever.
        for _ in 0..4 {
            for row in RECIPES {
                for _ in 0..16 {
                    made(&mut pack, row, KILN);
                }
            }
        }
        assert_eq!(pack.count(wood.log), 0, "{} came back out of its own boards", crate::types::block_name(wood.log));
    }
}

#[test]
fn a_campfire_of_any_rocks_cobble_is_a_campfire_and_no_rock_is_crushed_into_common_stone() {
    use crate::ground::{Form, ROCKS};
    let campfire = named("campfire");
    for rock in &ROCKS[1..] {
        let cobble = rock.form(Form::Cobble);
        let name = crate::types::block_name(cobble);
        let mut pack = Inventory::new();
        pack.add(cobble, 3);
        pack.add(BLOCK_STICK, 4);
        assert_eq!(feasibility(&pack, campfire, Heat::NONE), Feasibility::Ready, "{name} is not a fire ring");
        assert!(made(&mut pack, campfire, Heat::NONE), "{name} would not make a campfire");
        assert_eq!(pack.count(cobble), 0, "the campfire left {name} behind");
        assert_eq!(pack.count(crate::types::BLOCK_CAMPFIRE), 1);
        // ...and a row that *makes* rubble takes only the common stone it
        // names: a granite cobble crushed into common pebbles would be
        // a rock turned into another rock by a menu.
        let mut pack = Inventory::new();
        pack.add(cobble, 4);
        for row in RECIPES.iter().filter(|r| crate::ground::is_ground_form(r.output.0)) {
            assert_ne!(feasibility(&pack, row, Heat::NONE), Feasibility::Ready, "'{}' took {name}", row.name);
        }
    }
    // Any soil stands in for dirt, too.
    assert!(crate::ground::SOILS.iter().all(|&soil| crate::ground::stand_ins(crate::types::BLOCK_DIRT).any(|b| b == soil)));
}

/// The owner, twenty minutes into a game with a friend: "a campfire takes
/// cobble, not pebbles, and only of one kind". Each rock alone was already
/// pinned above; a pack of three rocks' cobble, one of each, and a pack of
/// eight pebbles picked up wherever they lay are what a player has.
#[test]
fn a_campfire_is_made_of_three_rocks_cobble_mixed_or_of_eight_pebbles_of_any_rocks() {
    use crate::ground::{Form, ROCKS};
    let mut pack = Inventory::new();
    for rock in &ROCKS[..3] {
        pack.add(rock.form(Form::Cobble), 1);
    }
    pack.add(BLOCK_STICK, 4);
    assert!(made(&mut pack, named("campfire"), Heat::NONE), "three rocks' cobble, one of each, is not a fire ring");
    assert_eq!(pack.count(crate::types::BLOCK_CAMPFIRE), 1);

    let mut pack = Inventory::new();
    for rock in ROCKS.iter().cycle().take(8) {
        pack.add(rock.form(Form::Pebble), 1);
    }
    pack.add(BLOCK_STICK, 4);
    assert!(made(&mut pack, named("pebble fire"), Heat::NONE), "eight pebbles of mixed rocks are not a ring");
    assert_eq!(pack.count(crate::types::BLOCK_CAMPFIRE), 1);
    assert!(ROCKS.iter().all(|rock| pack.count(rock.form(Form::Pebble)) == 0), "the ring left pebbles behind");
}

/// **Furniture is the wood it was made of**, one table in six woods rather
/// than six tables (`types::furniture_wood`), and it is that wood again
/// when it is broken.
#[test]
fn a_table_of_pine_boards_is_a_pine_table_and_breaks_back_into_one() {
    use crate::types::{block_drop, block_kind, furniture_wood, in_wood, is_known_block, BLOCK_PINE_PLANKS};
    let pine = crate::wood::WOODS.iter().position(|wood| wood.planks == BLOCK_PINE_PLANKS).unwrap();
    let mut pack = Inventory::new();
    pack.add(BLOCK_PINE_PLANKS, 4);
    pack.add(crate::types::BLOCK_FRAME, 1);
    pack.add(BLOCK_STICK, 4);
    let table = named("table");
    let at_bench = Heat::NONE.with_workshop(Station::Bench);
    assert!(made(&mut pack, table, at_bench), "pine boards at a bench are not a table");
    let made_table = in_wood(BLOCK_TABLE, pine);
    assert_eq!(pack.count(made_table), 1, "the table did not come out pine");
    assert_eq!(block_kind(made_table), BLOCK_TABLE, "a pine table is not a table");
    assert_eq!(furniture_wood(made_table), pine);
    assert!(is_known_block(made_table), "a pine table is an id the anti-cheat refuses");
    assert_eq!(block_drop(made_table), Some(made_table), "a pine table broke into another wood");
    // Oak planks, or none at all, are the oak's.
    assert_eq!(furniture_wood(BLOCK_TABLE), 0);
    // ...and nothing else carries a wood.
    //
    // **A leaf and not a stone, and the difference is the point.** The
    // wood field is the three bits `dig` spends on a bite -- the flag
    // and how many quarters have gone -- and which of the two an id
    // means is decided by its kind. On a leaf, which is neither
    // furniture nor anything anybody quarries, the bits mean nothing
    // and the anti-cheat says so; on a stone the same bits are a block
    // three quarters of the way through being dug, which is a real id
    // the server writes. Asked of a stone, this test read "a stone
    // carries a wood" and was looking at a quarry.
    let wood_bits = in_wood(BLOCK_TABLE, pine) & crate::types::WOOD_MASK;
    assert!(!is_known_block(wood_bits | crate::types::BLOCK_LEAVES), "a leaf carries a wood");
    assert!(
        !crate::types::is_wooden_furniture(wood_bits | crate::types::BLOCK_STONE),
        "a stone carries a wood"
    );
}

#[test]
fn a_chest_of_fir_boards_is_a_chest_and_a_fir_log_is_never_sawn_into_oak() {
    use crate::types::{BLOCK_FIR_LOG, BLOCK_FIR_PLANKS, BLOCK_SAXAUL_PLANKS};
    // Any wood stands in where a row names oak and the wood has no row
    // of its own: six boards of two woods, round a frame, are a chest.
    let mut pack = Inventory::new();
    pack.add(BLOCK_FIR_PLANKS, 4);
    pack.add(BLOCK_SAXAUL_PLANKS, 2);
    pack.add(crate::types::BLOCK_FRAME, 1);
    pack.add(BLOCK_PEG, 4);
    let chest = named("chest");
    assert_eq!(feasibility(&pack, chest, Heat::NONE), Feasibility::Ready, "fir and saxaul boards are not a chest");
    assert!(made(&mut pack, chest, Heat::NONE));
    assert_eq!(pack.count(BLOCK_FIR_PLANKS) + pack.count(BLOCK_SAXAUL_PLANKS), 0, "the chest left boards behind");
    // ...and it is a fir chest: fir is most of what went into it.
    assert_eq!(pack.count(crate::types::in_wood(BLOCK_CHEST, 2)), 1, "four fir boards of six made no fir chest");

    // ...but boards are the boards of the log they came from.
    let mut pack = Inventory::new();
    pack.add(BLOCK_FIR_LOG, 1);
    pack.add(BLOCK_STONE_AXE, 1);
    assert_eq!(possible_crafts(&pack, named("planks")), 0, "a fir log was offered as oak planks");
    assert_eq!(possible_crafts(&pack, named("fir planks")), 1);
    assert!(made(&mut pack, named("fir planks"), Heat::NONE));
    assert_eq!(pack.count(BLOCK_FIR_PLANKS), 4);
    assert_eq!(pack.count(BLOCK_PLANKS), 0);
}

#[test]
fn a_wood_with_a_row_of_its_own_is_not_offered_the_oak_row_as_well() {
    // Birch had its own rows before any wood stood in for another. A
    // birch log listed under both "strip a log" and "strip birch" would
    // be one craft shown twice.
    let mut pack = Inventory::new();
    pack.add(BLOCK_BIRCH_LOG, 1);
    assert_eq!(possible_crafts(&pack, named("strip a log")), 0, "a birch log was offered the oak row too");
    assert_eq!(possible_crafts(&pack, named("strip birch")), 1);
    // A fir has no row for it, so the oak row takes it.
    let mut pack = Inventory::new();
    pack.add(crate::types::BLOCK_FIR_LOG, 1);
    assert_eq!(possible_crafts(&pack, named("strip a log")), 1, "a fir log cannot be stripped");
}

#[test]
fn a_recipe_runs_when_the_ingredients_are_there() {
    let mut inventory = Inventory::new();
    inventory.add(BLOCK_LOG, 1);
    inventory.add(BLOCK_STONE_AXE, 1);
    assert_eq!(feasibility(&inventory, &RECIPES[0], KILN), Feasibility::Ready);
    assert!(made(&mut inventory, &RECIPES[0], KILN));
    assert_eq!(inventory.count(BLOCK_LOG), 0);
    assert_eq!(inventory.count(BLOCK_PLANKS), 4);
}

#[test]
fn a_recipe_without_its_ingredients_changes_nothing() {
    let mut inventory = Inventory::new();
    inventory.add(BLOCK_PLANKS, 1); // one short of "sticks"
    let sticks = named("sticks");
    assert_eq!(feasibility(&inventory, sticks, KILN), Feasibility::MissingIngredients);
    assert!(!made(&mut inventory, sticks, KILN));
    assert_eq!(inventory.count(BLOCK_PLANKS), 1, "a failed craft consumed something");
}

#[test]
fn porridge_is_one_step_at_a_fire_and_gives_the_jug_back_and_bread_is_four() {
    use crate::types::{BLOCK_MILLET, BLOCK_MILLET_PORRIDGE};
    let row = |name: &str| RECIPES.iter().find(|r| r.name == name).unwrap_or_else(|| panic!("no '{name}' row"));
    let porridge = row("porridge");
    assert_eq!(porridge.station, Station::Heat);
    assert_eq!(porridge.output.0, BLOCK_MILLET_PORRIDGE);
    assert!(porridge.inputs.contains(&(BLOCK_MILLET, 3)) && porridge.inputs.contains(&(BLOCK_JUG_WATER, 1)));
    assert_eq!(porridge.returns, &[(BLOCK_JUG, 1)], "the pot kept the jug");
    // Bread is grind, wet, bake: three rows between grain and a meal,
    // and the meal is the bigger one.
    for step in ["grind grain", "dough", "bread"] {
        row(step);
    }
    let bread = crate::food::nutrition(crate::types::BLOCK_BREAD).unwrap();
    let bowl = crate::food::nutrition(BLOCK_MILLET_PORRIDGE).unwrap();
    assert!(bowl < bread, "porridge fed as well as bread, and the quicker meal won outright");
    // Both go off, porridge in two days and a loaf in four; the grain
    // they are made of keeps, which is why it is the thing to store.
    assert!(crate::food::is_perishable(BLOCK_MILLET_PORRIDGE), "porridge keeps for ever");
    assert!(crate::food::is_perishable(crate::types::BLOCK_BREAD), "bread keeps for ever");
    assert!(crate::food::rot_every(crate::types::BLOCK_BREAD) > crate::food::rot_every(BLOCK_MILLET_PORRIDGE), "porridge keeps as long as a loaf");
    assert!(!crate::food::is_perishable(crate::types::BLOCK_GRAIN), "the grain went off");
}

#[test]
fn a_frame_can_be_lashed_from_cane_with_no_flint_and_no_iron() {
    use crate::types::{BLOCK_CANE, BLOCK_FRAME};
    let mut pack = Inventory::new();
    pack.add(BLOCK_CANE, 6);
    pack.add(BLOCK_CORD, 2);
    let row = RECIPES.iter().find(|r| r.name == "cane frame").expect("a cane frame row");
    assert!(made(&mut pack, row, KILN));
    assert_eq!(pack.count(BLOCK_FRAME), 1);
    assert_eq!(crate::types::block_drop(crate::types::BLOCK_ARUNDO), Some(BLOCK_CANE));
    assert_eq!(crate::types::block_drop_count(crate::types::BLOCK_ARUNDO), 2);
}

#[test]
fn a_multi_ingredient_recipe_needs_all_of_them() {
    // Boards: a log, and the axe that splits it.
    let planks = named("planks");
    let mut inventory = Inventory::new();
    inventory.add(BLOCK_LOG, 1);
    assert!(!made(&mut inventory, planks, KILN), "a log was split into boards by hand");
    inventory.add(BLOCK_STONE_AXE, 1);
    assert!(made(&mut inventory, planks, KILN));
    assert_eq!(inventory.count(BLOCK_PLANKS), 4);
    assert_eq!(inventory.count(BLOCK_LOG), 0);
    assert_eq!(inventory.count(BLOCK_STONE_AXE), 1, "splitting a log spent the axe");
}

#[test]
fn nothing_is_made_out_of_what_it_could_never_be() {
    // The rows retired for making one thing out of another it is not:
    // never offered, never made, whatever the pack holds.
    let mut pack = Inventory::new();
    for (block, count) in [
        (BLOCK_PLANKS, 6),
        (crate::types::BLOCK_LEAF_HANDFUL, 8),
        (BLOCK_DIRT, 2),
        (BLOCK_FIBER, 8),
        (BLOCK_PEBBLE, 4),
        (BLOCK_FLINT, 2),
        (crate::types::BLOCK_REEDS, 4),
    ] {
        pack.add(block, count);
    }
    for wood in crate::wood::WOODS.iter() {
        pack.add(wood.planks, 6);
    }
    for name in RETIRED {
        let row = named(name);
        assert!(is_retired(row));
        assert_eq!(possible_crafts(&pack, row), 0, "{name} was offered");
        assert!(!made(&mut pack, row, KILN), "{name} was made");
        assert!(
            row.inputs.iter().all(|&(input, _)| uses(input).all(|(_, r)| r.name != *name)),
            "{name} is still a use"
        );
    }
    // Earth, sod, living grass and a living crown are nobody's output:
    // they are dug, cut and grown. Earth comes out of a row only as itself
    // -- four handfuls a spade took off the ground packed back into the
    // block they were ("pack earth").
    for row in RECIPES.iter().filter(|r| !is_retired(r)) {
        let kind = crate::types::block_kind(row.output.0);
        if kind == crate::types::block_kind(BLOCK_DIRT) {
            assert_eq!(row.inputs, &[(crate::types::BLOCK_HANDFUL_EARTH, 4)], "\"{}\" makes earth out of something else", row.name);
        }
        for (block, what) in [
            (crate::types::BLOCK_GRASS, "sod"),
            (crate::types::BLOCK_TALL_GRASS, "living grass"),
            (crate::types::BLOCK_LEAVES, "a living crown"),
        ] {
            assert_ne!(kind, crate::types::block_kind(block), "\"{}\" makes {what}", row.name);
        }
    }
    // ...and what they made comes from the world: sand from the shore
    // or a hammer, earth by digging, cobble with a pick.
    let mut pack = Inventory::new();
    pack.add(BLOCK_COBBLESTONE, 2);
    assert!(!made(&mut pack, named("sand"), KILN), "two cobbles were rubbed into sand by hand");
    pack.add(crate::types::BLOCK_STONE_HAMMER, 1);
    assert!(made(&mut pack, named("sand"), KILN), "a hammer would not crush cobble");
    assert_eq!(pack.count(BLOCK_SAND), 1, "crushing made more sand than rock");
}

#[test]
fn a_full_inventory_refuses_rather_than_destroying_the_ingredients() {
    // The worst bug this could have: consume the inputs, find
    // nowhere for the output, and eat both.
    let mut inventory = Inventory::new();
    // Every slot full of something unrelated.
    for _ in 0..SLOTS {
        inventory.add(BLOCK_SAND, MAX_STACK);
    }
    // ...and no room at all. Swap one slot's worth for the input.
    inventory.take_from(0, MAX_STACK);
    inventory.add(BLOCK_LOG, 1);
    assert!(inventory.has_room_for(BLOCK_LOG, 1));

    // Now the bar is full again except for that one part-slot.
    inventory.add(BLOCK_SAND, MAX_STACK - 1);
    let before = inventory.count(BLOCK_LOG);
    if feasibility(&inventory, &RECIPES[0], KILN) == Feasibility::NoRoom {
        assert!(!made(&mut inventory, &RECIPES[0], KILN));
        assert_eq!(
            inventory.count(BLOCK_LOG),
            before,
            "a refused craft ate the ingredients"
        );
    }
}

#[test]
fn freeing_a_slot_with_the_ingredients_counts_as_room() {
    // Four cobblestone out of an otherwise full bar leaves exactly
    // the slot the stone needs. A naive room check would refuse.
    let mut inventory = Inventory::new();
    for _ in 0..(SLOTS - 1) {
        inventory.add(BLOCK_SAND, MAX_STACK);
    }
    inventory.add(BLOCK_COBBLESTONE, 1);
    assert_eq!(
        feasibility(&inventory, &RECIPES[2], KILN),
        Feasibility::Ready,
        "the slot the ingredients free was not counted"
    );
    assert!(made(&mut inventory, &RECIPES[2], KILN));
    assert_eq!(inventory.count(BLOCK_PEBBLE), 3);
}

#[test]
fn the_menu_can_say_how_many_are_possible() {
    let mut inventory = Inventory::new();
    assert_eq!(possible_crafts(&inventory, &RECIPES[0]), 0);
    inventory.add(BLOCK_LOG, 3);
    inventory.add(BLOCK_STONE_AXE, 1);
    // One axe splits all three: a tool handed back is no limit.
    assert_eq!(possible_crafts(&inventory, &RECIPES[0]), 3);

    // Limited by the scarcest ingredient, not the most plentiful.
    inventory.add(BLOCK_FIBER, 40);
    inventory.add(BLOCK_PLANKS, 2);
    assert_eq!(possible_crafts(&inventory, named("bound sticks")), 2, "bound sticks: a board each");
}

#[test]
fn the_menu_can_say_what_is_missing() {
    let mut inventory = Inventory::new();
    assert_eq!(missing_ingredient(&inventory, &RECIPES[1]), Some((BLOCK_PLANKS, 6)));
    inventory.add(BLOCK_PLANKS, 5);
    assert_eq!(missing_ingredient(&inventory, &RECIPES[1]), Some((BLOCK_PLANKS, 1)));
    inventory.add(BLOCK_PLANKS, 1);
    assert_eq!(missing_ingredient(&inventory, &RECIPES[1]), None);
}

#[test]
fn what_is_possible_agrees_with_what_can_be_made() {
    // The two are read off the same inventory a click apart, so a
    // menu that says "x3" over a recipe the craft then refuses is a
    // menu that lies. (A retired row is never offered at all.)
    for r in RECIPES.iter().filter(|r| !is_retired(r)) {
        let mut inventory = Inventory::new();
        for &(block, amount) in r.inputs {
            // A hone is only a craft with something blunt to hone.
            let block = match worked_kind(r) {
                Some(kind) if kind == crate::types::block_kind(block) => {
                    crate::tools::with_edge(block, crate::tools::BLUNTEST)
                }
                _ => block,
            };
            // ...and a jug of the water the row wants: the salt row is
            // the sea's and refuses the river (`refuses`).
            let block = if refuses(r, block) { crate::types::jug_of(crate::body::Water::Salt) } else { block };
            inventory.add(block, amount);
        }
        assert_eq!(possible_crafts(&inventory, r), 1, "{}", r.name);
        assert_eq!(missing_ingredient(&inventory, r), None, "{}", r.name);
        // Run it the way the world runs it: by hand if it is a hand
        // recipe, and in the hearth that serves it if it is not.
        let made = match r.station {
            Station::Hands => made(&mut inventory, r, ANY_FIRE),
            // ...and beside every workshop, for a workshop row.
            Station::Bench | Station::Mason | Station::Wheel | Station::Leather => {
                made(&mut inventory, r, Heat { workshops: u8::MAX, ..ANY_FIRE })
            }
            Station::Heat => smelt(&mut inventory, r, crate::hearth::Kind::Campfire),
            Station::Forge => smelt(&mut inventory, r, crate::hearth::Kind::Kiln),
            Station::Bloomery => smelt(&mut inventory, r, crate::hearth::Kind::Bloomery),
        };
        assert!(made, "{} could not be made", r.name);
        assert_eq!(possible_crafts(&inventory, r), 0, "{}", r.name);
    }
}

/// The stone age, walked from an empty pack.
///
/// Everything below is one claim: **a player who has picked up flint,
/// sticks and grass can end up holding all three tools**, and cannot
/// get there any other way. It is worth a test rather than a
/// playthrough because the chain is four steps deep and the failure
/// mode is silent -- a head that needs a flake the flake recipe
/// cannot supply is not a compile error, it is a game whose first
/// tool is unreachable.
fn named(name: &str) -> &'static Recipe {
    RECIPES
        .iter()
        .find(|r| r.name == name)
        .unwrap_or_else(|| panic!("no recipe called {name:?}"))
}

#[test]
fn the_whole_chain_runs_on_what_the_world_leaves_lying_about() {
    // Exactly the four things a player can gather bare-handed: a
    // nodule of flint, a fallen branch, loose stones, a handful of
    // grass. No shortcuts are added to the inventory at any point --
    // every ingredient after this line has to come out of a recipe
    // above it, which is what makes this a chain rather than a list.
    //
    // With the blow landing every time: what the roll costs is the
    // next test's business, and a chain test that could fail on a
    // die would be a chain test nobody trusted when it went red.
    let mut pack = Inventory::new();
    pack.add(BLOCK_FLINT, 2);
    pack.add(BLOCK_STICK, 3);
    pack.add(BLOCK_PEBBLE, 7);
    pack.add(BLOCK_FIBER, 18);

    // Step one: two nodules into six flakes. Two, not six: the only
    // flint in a stone tool kit now is the knife's blade, and the
    // flakes that whittle the hafts.
    for _ in 0..2 {
        assert!(made(&mut pack, named("flint flakes"), KILN), "knapping failed");
    }
    assert_eq!(pack.count(BLOCK_FLINT_FLAKE), 6);
    assert_eq!(pack.count(BLOCK_FLINT), 0, "the nodules should be spent");

    // Step two: three hafts, each whittled with a flake -- and note
    // that nothing in the pack is a tool yet. This is the step that
    // would deadlock if a haft needed a finished knife.
    for _ in 0..3 {
        assert!(made(&mut pack, named("worked stick"), KILN), "whittling failed");
    }
    assert_eq!(pack.count(BLOCK_WORKED_STICK), 3);
    assert_eq!(pack.count(BLOCK_STICK), 0);

    // Step three: the heads. The knife's is knapped from what is
    // left of the flakes; the axe's and the pick's are pecked from
    // loose stones -- three and four -- and no block of cobble comes
    // into it, because there is no pick yet to cut one.
    assert!(made(&mut pack, named("knife head"), KILN), "the blade could not be knapped");
    assert_eq!(pack.count(BLOCK_FLINT_FLAKE), 1, "one flake over, and no more flint anywhere");
    for head in ["axe head", "pick head"] {
        assert!(made(&mut pack, named(head), KILN), "{head} could not be ground");
    }
    assert_eq!(pack.count(BLOCK_PEBBLE), 0, "the grinding stones should be worn away");
    assert_eq!(pack.count(BLOCK_COBBLESTONE), 0);

    // Step four: the cord, then the binding. Eighteen fibre is three
    // cords, one a tool -- which is the whole grass cost of the kit.
    for _ in 0..3 {
        assert!(made(&mut pack, named("cord"), KILN), "cord could not be twisted");
    }
    assert_eq!(pack.count(BLOCK_FIBER), 0, "the cord is where the grass goes");
    for tool in ["flint knife", "stone axe", "stone pick"] {
        assert!(made(&mut pack, named(tool), KILN), "{tool} could not be bound");
    }
    assert_eq!(pack.count(BLOCK_FLINT_KNIFE), 1);
    assert_eq!(pack.count(BLOCK_STONE_AXE), 1);
    assert_eq!(pack.count(BLOCK_STONE_PICKAXE), 1);
    assert_eq!(pack.count(BLOCK_CORD), 0);
}

#[test]
fn a_stone_head_is_ground_from_stone_and_a_flint_one_is_knapped() {
    // The player's rule, as a table check: flint pierces, so the
    // knife head and the spear's point are flint; stone is hard, so
    // the axe and the pick heads are stone -- and nothing about a
    // stone head touches flint at all, or the "flint axe" is back
    // under another name.
    for head in ["axe head", "pick head"] {
        let r = named(head);
        for &(b, _) in r.inputs {
            assert!(
                matches!(b, BLOCK_COBBLESTONE | BLOCK_PEBBLE),
                "{head} is ground from {b}, which is not stone"
            );
        }
        assert_eq!(r.failure, 0.0, "{head} is ground, and grinding does not shatter");
    }
    let knife = named("knife head");
    assert!(
        knife.inputs.iter().all(|&(b, _)| b == BLOCK_FLINT_FLAKE),
        "a knife head is struck from flint and nothing else"
    );
    // ...and the spear's point is the knife's head: the same knapped
    // flint, because piercing is the one thing it is for.
    assert!(
        named("flint spear").inputs.iter().any(|&(b, _)| b == BLOCK_FLINT_KNIFE_HEAD),
        "the spear's point is not the knapped blade"
    );
}

#[test]
fn knapping_a_knife_head_fails_about_half_the_time_and_eats_the_flint_when_it_does() {
    // The chance is on the row, and it is the row's whole character:
    // a knife head that never failed would be the menu entry it used
    // to be. Half, near enough -- and the flakes are lower, because
    // striking them off is the forgiving half of the craft.
    let knife = named("knife head");
    let flakes = named("flint flakes");
    assert!((0.4..=0.6).contains(&knife.failure), "a knife head fails {}", knife.failure);
    assert!((0.25..=0.45).contains(&flakes.failure), "flakes fail {}", flakes.failure);
    assert!(flakes.failure < knife.failure, "shaping should be the harder blow");

    // Knapping is the *only* thing that fails. A pot thrown badly is
    // thrown again from the same clay; a haft is a stick until it is
    // a haft. A row elsewhere in the table growing a chance would be
    // a player losing an ingot to a die, and this is where that is
    // refused.
    for r in RECIPES {
        // ...and the arrowheads, which are the same blow at a smaller
        // point (`arms`): a flake that shatters under the last tap.
        let knaps = matches!(r.name, "knife head" | "flint flakes" | "flint points");
        assert_eq!(r.failure > 0.0, knaps, "{} has a failure chance of {}", r.name, r.failure);
        assert!((0.0..1.0).contains(&r.failure), "{} can never succeed", r.name);
    }

    // And what a failure costs: the flakes, and nothing else -- no
    // head, and nothing in the pack that was not there.
    let mut pack = Inventory::new();
    pack.add(BLOCK_FLINT_FLAKE, 2);
    assert_eq!(craft(&mut pack, knife, Heat::NONE, Attempt::Fails), Crafted::Failed);
    assert_eq!(pack.count(BLOCK_FLINT_FLAKE), 0, "a shattered blade gives its flakes back");
    assert_eq!(pack.count(BLOCK_FLINT_KNIFE_HEAD), 0, "a shattered blade is a blade");
    assert!(pack.slots().iter().all(Option::is_none), "something appeared out of a failure");

    // A failure is only ever where a success would have been: with
    // one flake short, the roll is not consulted and nothing is
    // spent -- a player without the flakes is refused, not robbed.
    let mut short = Inventory::new();
    short.add(BLOCK_FLINT_FLAKE, 1);
    assert_eq!(craft(&mut short, knife, Heat::NONE, Attempt::Fails), Crafted::Refused);
    assert_eq!(short.count(BLOCK_FLINT_FLAKE), 1, "a refused attempt spent a flake");

    // ...and a row that cannot fail does not, whatever was rolled:
    // the die belongs to the recipe, not to the caller.
    let mut sticks = Inventory::new();
    sticks.add(BLOCK_PLANKS, 2);
    assert_eq!(craft(&mut sticks, named("sticks"), Heat::NONE, Attempt::Fails), Crafted::Made);
    assert_eq!(sticks.count(BLOCK_STICK), 4);
}

#[test]
fn a_cord_is_six_fibre_and_a_reed_bank_is_where_fibre_is() {
    // The price of a hafted tool is the cord, and the cord is the
    // grass. Six fibre a cord; a tuft yields fibre one time in two
    // (the server's `spawn_block_drop`) and a reed yields two, so a
    // cord is a dozen tufts or three reeds -- the arithmetic that
    // makes the riverbank the place to go for it.
    let cord = named("cord");
    assert_eq!(cord.inputs, &[(BLOCK_FIBER, 6)]);
    assert_eq!(cord.output, (BLOCK_CORD, 1));
    let reed = named("reed fibre");
    assert_eq!(reed.inputs, &[(BLOCK_REEDS, 1)]);
    assert_eq!(reed.output.0, BLOCK_FIBER);
    let reeds_a_cord = 6u32.div_ceil(reed.output.1);
    assert_eq!(reeds_a_cord, 3, "a cord should be three reeds, not {reeds_a_cord}");

    // And every stone-age haft is bound with a cord or a sinew,
    // never with loose fibre: a handful of grass round a joint is
    // the thing this replaced.
    for tool in ["flint knife", "stone axe", "stone pick", "flint spear"] {
        let r = named(tool);
        assert!(
            r.inputs.iter().any(|&(b, _)| b == BLOCK_CORD),
            "{tool} is not bound with a cord"
        );
        assert!(
            !r.inputs.iter().any(|&(b, _)| b == BLOCK_FIBER),
            "{tool} is lashed with loose grass"
        );
    }
    for tool in ["sinewed knife", "sinewed axe", "sinewed pick"] {
        assert!(
            named(tool).inputs.iter().any(|&(b, _)| b == BLOCK_SINEW),
            "{tool} is not bound with sinew"
        );
    }
}

#[test]
fn a_lashed_tool_is_wedged_into_the_one_that_fells_a_tree() {
    // The wedging step takes the finished lashed tool and hands
    // back the same tool one tier up -- not a new tool from parts.
    // What it costs is pegs, which the player is already splitting
    // for their roof, and it costs them *in the hand*: no fire, no
    // third item, no wait. That is the whole of what replaced the
    // glue chain.
    for (row, wedged, lashed) in [
        ("wedged axe", BLOCK_WEDGED_AXE, BLOCK_STONE_AXE),
        ("wedged pick", BLOCK_WEDGED_PICKAXE, BLOCK_STONE_PICKAXE),
    ] {
        let r = named(row);
        assert_eq!(r.output, (wedged, 1));
        assert!(r.inputs.iter().any(|&(b, _)| b == lashed), "{row} is not made from the lashed tool");
        assert!(r.inputs.iter().any(|&(b, _)| b == BLOCK_PEG), "{row} is not wedged with pegs");
        assert_eq!(r.station, Station::Hands, "{row} needs a fire it should not");
        assert_eq!(
            crate::blocks::definition(wedged).tool,
            Some(crate::blocks::Tier::Flint),
            "{row} is not the tier that fells a tree"
        );
        assert_eq!(crate::blocks::definition(lashed).tool, Some(crate::blocks::Tier::Stone));
    }
    // ...and the chain it replaced is gone rather than orphaned: no
    // row makes glue or resin, and nothing asks for either.
    for name in ["glue", "resin"] {
        assert!(
            !RECIPES.iter().any(|r| r.name == name),
            "the {name} recipe is still in the table"
        );
    }
}

#[test]
fn a_bed_a_chair_a_table_and_a_joined_chest_are_built_round_a_frame_and_a_stool_is_not() {
    use crate::types::{BLOCK_FRAME, BLOCK_NAILS};
    let takes = |row: &str, block: BlockId| named(row).inputs.iter().any(|&(b, _)| b == block);
    for row in ["bed", "chair", "table", "chest"] {
        assert!(takes(row, BLOCK_FRAME), "{row} is not built round a frame");
        // The frame is where the fastening was chosen; a row that asked
        // for nails as well would put the piece behind iron either way.
        assert!(!takes(row, BLOCK_NAILS), "{row} asks for nails on top of its frame");
    }
    assert!(!takes("stool", BLOCK_FRAME), "the camp's seat needs a frame");
    assert!(takes("stool", BLOCK_PEG), "the stool's legs are not wedged");
    // A nail through a stave is a leak.
    assert!(!takes("barrel", BLOCK_NAILS), "the barrel is nailed");
    assert_eq!(named("nailed chest").output, (BLOCK_CHEST, 1));
    assert!(!takes("nailed chest", BLOCK_FRAME), "a nailed box still wants a frame");
}

#[test]
fn a_frame_is_one_frame_whether_it_was_pegged_or_nailed() {
    use crate::types::{BLOCK_FRAME, BLOCK_NAILS};
    let pegged = named("pegged frame");
    let nailed = named("nailed frame");
    assert_eq!(pegged.output, (BLOCK_FRAME, 1));
    assert_eq!(nailed.output, pegged.output, "the two fastenings make different things");
    let has = |r: &Recipe, block: BlockId| r.inputs.iter().any(|&(b, _)| b == block);
    // The whole of the decision: flint work one way, iron the other.
    assert!(has(pegged, BLOCK_WORKED_STICK) && has(pegged, BLOCK_PEG));
    assert!(!has(pegged, BLOCK_NAILS), "the stone-age frame needs iron");
    assert!(has(nailed, BLOCK_NAILS));
    assert!(
        !has(nailed, BLOCK_WORKED_STICK) && !has(nailed, BLOCK_PEG),
        "a nailed frame still costs the flint the nails were meant to save"
    );
    assert_eq!((pegged.station, nailed.station), (Station::Hands, Station::Hands));
}

#[test]
fn a_door_is_a_frame_boarded_over_at_a_bench_in_any_wood_pegged_or_nailed() {
    use crate::types::{BLOCK_BIRCH_PLANKS, BLOCK_DOOR, BLOCK_FIR_PLANKS, BLOCK_FRAME, BLOCK_NAILS};
    let door = named("door");
    assert_eq!(door.station, Station::Bench, "a door is hung anywhere but at a bench");
    assert!(door.inputs.iter().any(|&(b, _)| b == BLOCK_FRAME), "a door is not built round a frame");
    assert!(!door.inputs.iter().any(|&(b, _)| b == BLOCK_NAILS), "a door asks for nails on top of its frame");
    // Fir and birch boards round a frame are a door.
    let mut pack = Inventory::new();
    pack.add(BLOCK_FIR_PLANKS, 2);
    pack.add(BLOCK_BIRCH_PLANKS, 2);
    pack.add(BLOCK_FRAME, 1);
    assert_eq!(feasibility(&pack, door, Heat::NONE), Feasibility::NeedsWorkshop(Station::Bench), "a door hung in a field");
    let bench = Heat::NONE.with_workshop(Station::Bench);
    assert_eq!(feasibility(&pack, door, bench), Feasibility::Ready, "fir and birch boards are not a door");
    assert!(made(&mut pack, door, bench));
    assert_eq!(pack.count(BLOCK_DOOR), 1);
    // ...and a frame nailed out of plain sticks hangs one as well: the
    // iron age's door is the same door.
    let mut pack = Inventory::new();
    pack.add(BLOCK_STICK, 4);
    pack.add(BLOCK_NAILS, 4);
    pack.add(BLOCK_PLANKS, 4);
    assert!(made(&mut pack, named("nailed frame"), Heat::NONE));
    assert!(made(&mut pack, door, bench), "a nailed frame hangs no door");
    assert_eq!(pack.count(BLOCK_DOOR), 1);
}

#[test]
fn a_house_is_furnished_before_there_is_any_iron_and_the_camp_by_hand() {
    use crate::types::BLOCK_FRAME;
    // Everything a room has, out of what the stone age has: boards,
    // sticks, flakes, pegs and a cured hide. No fire at all.
    let mut pack = Inventory::new();
    // Worked sticks: four to a frame for four frames, and six for the
    // twenty-four pegs the frames, the chest and the stool drive.
    let worked = 4 * 4 + 6;
    pack.add(BLOCK_PLANKS, 6 + 3 + 2 + 4 + 2);
    pack.add(BLOCK_STICK, worked + 2 + 4 + 3);
    pack.add(BLOCK_FLINT_FLAKE, worked);
    pack.add(BLOCK_LEATHER, 2);
    for _ in 0..worked {
        assert!(made(&mut pack, named("worked stick"), Heat::NONE));
    }
    for _ in 0..6 {
        assert!(made(&mut pack, named("pegs"), Heat::NONE));
    }
    for _ in 0..4 {
        assert!(made(&mut pack, named("pegged frame"), Heat::NONE), "no pegged frame by hand");
    }
    assert_eq!(pack.count(BLOCK_FRAME), 4);
    for (row, piece) in [
        ("chest", BLOCK_CHEST),
        ("bed", BLOCK_BED),
        ("chair", BLOCK_CHAIR),
        ("table", BLOCK_TABLE),
        ("stool", BLOCK_STOOL),
    ] {
        // The camp's pieces by hand; the house's at a bench, which is
        // itself stone-age work (`every_workshop_is_built_by_hand_without_fire_or_metal`).
        let at = match named(row).station {
            Station::Hands => Heat::NONE,
            station => {
                assert!(!matches!(row, "chest" | "stool"), "a {row} wants {station:?}, and the camp needs one");
                Heat::NONE.with_workshop(station)
            }
        };
        assert!(made(&mut pack, named(row), at), "no {row}: {:?}", feasibility(&pack, named(row), at));
        assert_eq!(pack.count(piece), 1);
    }
    assert_eq!(pack.count(BLOCK_FRAME), 0, "a frame was left over");
}

#[test]
fn every_workshop_is_built_by_hand_without_fire_or_metal() {
    use crate::types::{BLOCK_NAILS, BLOCK_TIN_INGOT};
    for station in Station::WORKSHOPS {
        let block = station.workshop_block().expect("a workshop is a block");
        assert_eq!(Station::of_workshop(block), Some(station), "{station:?} is not found by its own block");
        let row = RECIPES
            .iter()
            .find(|r| r.output.0 == block)
            .unwrap_or_else(|| panic!("nothing builds {station:?}"));
        assert_eq!(row.station, Station::Hands, "{station:?} needs a station to build");
        for &(input, _) in row.inputs {
            assert!(
                ![BLOCK_NAILS, BLOCK_IRON_INGOT, BLOCK_COPPER_INGOT, BLOCK_TIN_INGOT, BLOCK_BRONZE_INGOT].contains(&input),
                "{station:?} is built out of metal"
            );
        }
    }
    assert_eq!(Station::of_workshop(BLOCK_PLANKS), None);
    assert!(Station::WORKSHOPS.iter().all(|s| !s.is_hearth()), "a workshop was taken for a fire");
}

/// **The rule that keeps a workshop a decision.** Every row a workshop
/// runs either has a hand row making the same thing at a higher price --
/// so the field can always do it, worse -- or is one of the four pieces
/// of joinery the bench exists to open. A workshop row with no hand row
/// and not in that list is a new gate, and a gate on survival is the
/// chore `Station::Bench` refuses.
#[test]
fn a_workshop_row_is_a_cheaper_way_or_a_piece_of_the_house() {
    use crate::types::{BLOCK_DOOR, BLOCK_FRAME};
    // **A tool held is not an ingredient spent**, so it is not counted:
    // a chisel goes back in the pack a point blunter (`used_tool`), and
    // counting it would say a row that saves two boards costs one more
    // thing than the row it replaces.
    let total = |r: &Recipe| {
        let tool = used_tool(r);
        r.inputs.iter().filter(|&&(b, _)| tool != Some(b)).map(|&(_, n)| n).sum::<u32>() as f32
            / r.output.1 as f32
    };
    for row in RECIPES.iter().filter(|r| Station::WORKSHOPS.contains(&r.station)) {
        if [BLOCK_BED, BLOCK_CHAIR, BLOCK_TABLE, BLOCK_DOOR].contains(&row.output.0) {
            continue;
        }
        // **...and the third case: the workshop's own tool.** A stone
        // hammer is neither a cheaper way to a thing nor a piece of the
        // house -- it is the thing a mason's block is for, and it is
        // pecked on one. Nothing is locked behind it: the block itself is
        // a hand row (four cobbles and a log), and every row the hammer
        // cheapens has its hammerless twin. See `types::BLOCK_STONE_HAMMER`.
        if crate::types::is_workshop_tool(row.output.0) {
            continue;
        }
        let by_hand: Vec<&Recipe> =
            RECIPES.iter().filter(|r| r.station == Station::Hands && r.output.0 == row.output.0).collect();
        assert!(!by_hand.is_empty(), "{} can only be made at {:?}", row.name, row.station);
        // A frame is priced in flint, not in count: the bench's saves the
        // worked sticks, and is checked by name below.
        if row.output.0 == BLOCK_FRAME {
            assert!(!row.inputs.iter().any(|&(b, _)| b == BLOCK_WORKED_STICK), "the bench frame still costs flint");
            continue;
        }
        assert!(
            by_hand.iter().all(|hand| total(hand) > total(row)),
            "{} at {:?} is no cheaper than by hand",
            row.name,
            row.station
        );
    }
}

#[test]
fn a_workshop_row_is_refused_in_a_field_and_at_the_wrong_workshop_and_made_at_its_own() {
    let quern = named("quern flour");
    let mut pack = Inventory::new();
    pack.add(BLOCK_GRAIN, 3);
    assert_eq!(feasibility(&pack, quern, Heat::NONE), Feasibility::NeedsWorkshop(Station::Mason));
    let wrong = Heat { fire: true, kiln: true, bloomery: true, ..Heat::NONE }.with_workshop(Station::Bench);
    assert_eq!(feasibility(&pack, quern, wrong), Feasibility::NeedsWorkshop(Station::Mason), "a bench ground grain");
    assert_eq!(craft(&mut pack, quern, wrong, Attempt::Succeeds), Crafted::Refused);
    let mason = Heat::NONE.with_workshop(Station::Mason);
    assert!(made(&mut pack, quern, mason));
    assert_eq!(pack.count(BLOCK_FLOUR), 3, "the quern left grain in the husk");
    assert!(mason.has_workshop(Station::Mason) && !mason.has_workshop(Station::Wheel));
}

/// The chisel and the hammer: the rows they cheapen, what they cost the
/// tool, and the promise that neither of them locks anything.
#[test]
fn a_chisel_makes_a_door_out_of_less_wood_and_comes_back_a_point_blunter() {
    use crate::types::{BLOCK_DOOR, BLOCK_FLINT_CHISEL, BLOCK_FRAME};
    let plain = named("door");
    let pared = named("pared door");
    let boards = |r: &Recipe| {
        r.inputs.iter().find(|&&(b, _)| b == BLOCK_PLANKS).map(|&(_, n)| n).unwrap_or(0)
    };
    assert!(boards(pared) < boards(plain), "the chisel saved no wood");

    let bench = Heat::NONE.with_workshop(Station::Bench);
    let mut pack = Inventory::new();
    pack.add(BLOCK_FRAME, 1);
    pack.add(BLOCK_PLANKS, 2);
    pack.add(BLOCK_FLINT_CHISEL, 1);
    assert!(made(&mut pack, pared, bench), "a chisel and two boards made no door");
    assert_eq!(pack.count(BLOCK_DOOR), 1);
    // The chisel is still there, and it is one point nearer the end of
    // its life: this is the whole of `used_tool`.
    assert_eq!(pack.count(BLOCK_FLINT_CHISEL), 1, "the chisel was spent");
    let worn = pack
        .slots()
        .iter()
        .flatten()
        .find(|stack| stack.block == BLOCK_FLINT_CHISEL)
        .expect("the chisel");
    assert_eq!(worn.damage, 1, "the chisel came back new");

    // ...and the plain row is still there for a player with no chisel at
    // all: nothing was taken away to add this.
    let mut hands = Inventory::new();
    hands.add(BLOCK_FRAME, 1);
    hands.add(BLOCK_PLANKS, boards(plain));
    assert!(made(&mut hands, plain, bench), "the chisel-less door is gone");
}

#[test]
fn a_row_that_names_the_cheap_tool_takes_the_dear_one_and_wears_the_cheap_one_first() {
    use crate::types::{BLOCK_BRONZE_CHISEL, BLOCK_FLINT_CHISEL, BLOCK_FRAME};
    let pared = named("pared door");
    let bench = Heat::NONE.with_workshop(Station::Bench);
    // A bronze chisel alone satisfies a row that names the flint one.
    let mut bronze = Inventory::new();
    bronze.add(BLOCK_FRAME, 1);
    bronze.add(BLOCK_PLANKS, 2);
    bronze.add(BLOCK_BRONZE_CHISEL, 1);
    assert_eq!(missing_ingredient(&bronze, pared), None, "a bronze chisel is not a chisel");
    assert!(made(&mut bronze, pared, bench), "a bronze chisel would not pare a door");
    assert_eq!(bronze.count(BLOCK_BRONZE_CHISEL), 1);

    // ...and with both in the pack it is the flint one that wears, which
    // is the choice a player would make for themselves.
    let mut both = Inventory::new();
    both.add(BLOCK_FRAME, 1);
    both.add(BLOCK_PLANKS, 2);
    both.add(BLOCK_FLINT_CHISEL, 1);
    both.add(BLOCK_BRONZE_CHISEL, 1);
    assert!(made(&mut both, pared, bench));
    let damage = |kind| {
        both.slots().iter().flatten().find(|s| s.block == kind).map(|s| s.damage).expect("the tool")
    };
    assert_eq!(damage(BLOCK_FLINT_CHISEL), 1, "the cheap chisel was spared");
    assert_eq!(damage(BLOCK_BRONZE_CHISEL), 0, "the dear chisel was ground away");
}

#[test]
fn one_hammer_dresses_a_whole_quarry_and_is_not_counted_as_a_stone() {
    use crate::types::{BLOCK_SANDSTONE, BLOCK_SANDSTONE_BRICKS, BLOCK_STONE_HAMMER};
    let dressed = named("dressed ashlar");
    let mason = Heat::NONE.with_workshop(Station::Mason);
    let mut pack = Inventory::new();
    pack.add(BLOCK_SANDSTONE, 9);
    pack.add(BLOCK_STONE_HAMMER, 1);
    // Three courses off one hammer, not one: a tool that is handed back
    // is not a limit on how many (`possible_crafts`).
    assert_eq!(possible_crafts(&pack, dressed), 3, "one hammer offered one course");
    for _ in 0..3 {
        assert!(made(&mut pack, dressed, mason));
    }
    assert_eq!(pack.count(BLOCK_SANDSTONE_BRICKS), 9, "the hammer bought no stone");
    assert_eq!(pack.count(BLOCK_SANDSTONE), 0);
    assert_eq!(pack.count(BLOCK_STONE_HAMMER), 1, "the hammer was spent");

    // ...and with no hammer at all the row is simply not offered, while
    // the hammerless one still is.
    let mut bare = Inventory::new();
    bare.add(BLOCK_SANDSTONE, 3);
    assert_eq!(possible_crafts(&bare, dressed), 0);
    assert_eq!(feasibility(&bare, dressed, mason), Feasibility::MissingIngredients);
    assert!(made(&mut bare, named("ashlar"), mason), "the hammerless course is gone");
}

#[test]
fn a_tool_handed_back_is_only_ever_a_tool_and_never_an_ingredient() {
    // The rule `used_tool` turns on, held to the whole table: the
    // crucible and the mould are in `inputs` and `returns` together and
    // must *not* be picked up by it, because a pot has no wear and
    // wearing one would be an item that quietly disappears.
    for row in RECIPES {
        let Some(tool) = used_tool(row) else { continue };
        assert!(
            crate::types::tool_durability(tool).is_some(),
            "{} works a {tool} that cannot wear out",
            row.name
        );
        // ...or the axe a log is split with: the one tool that is used
        // on the world and at the chopping block both ("planks").
        assert!(
            crate::types::is_workshop_tool(tool) || tool == BLOCK_STONE_AXE,
            "{} holds a {tool}, which is a tool used on the world and not at a bench",
            row.name
        );
        // One tool a row, or `tool_slot` would have to choose.
        let held = row
            .inputs
            .iter()
            .filter(|&&(b, _)| crate::types::tool_durability(b).is_some())
            .filter(|&&(b, _)| row.returns.iter().any(|&(back, _)| back == b))
            .count();
        assert_eq!(held, 1, "{} is worked with more than one tool", row.name);
    }
    for name in ["hoe casting", "shovel casting"] {
        assert_eq!(used_tool(named(name)), None, "{name} wears its crucible out");
    }
}

#[test]
fn nails_are_a_dozen_to_a_bar_at_the_kiln_and_a_nailed_chest_needs_no_flint() {
    use crate::types::BLOCK_NAILS;
    let nails = named("nails");
    let mut pack = Inventory::new();
    pack.add(BLOCK_IRON_INGOT, 1);
    assert_eq!(feasibility(&pack, nails, Heat::NONE), Feasibility::NeedsForge);
    let campfire = Heat { fire: true, ..Heat::NONE };
    assert_eq!(feasibility(&pack, nails, campfire), Feasibility::NeedsForge, "a campfire draws iron");
    assert!(smelt(&mut pack, nails, crate::hearth::Kind::Kiln), "a kiln loaded with a bar made no nails");
    assert_eq!(pack.count(BLOCK_NAILS), 12);
    assert!(crate::hearth::needs_degrees(nails).is_some(), "a kiln would run nails at no heat");

    pack.add(BLOCK_PLANKS, 6);
    assert!(made(&mut pack, named("nailed chest"), Heat::NONE));
    assert_eq!(pack.count(BLOCK_CHEST), 1);
    pack.add(BLOCK_STICK, 4);
    assert!(made(&mut pack, named("nailed frame"), Heat::NONE));
    assert_eq!(pack.count(BLOCK_NAILS), 0, "a bar is a chest and a frame, exactly");
}

/// **A copper bar alone is hooks, and a copper bar meant for anything
/// else is not.** The hooks row asks for one bar and nothing more, so the
/// knife, the spear and the castings that load the same bar and more must
/// all still be what a hearth makes of their loads.
#[test]
fn a_hearth_loaded_for_a_copper_knife_or_a_casting_does_not_bend_the_bar_into_hooks() {
    use crate::hearth::{next_recipe, Kind, INPUT_SLOTS};
    let loads: [&[(BlockId, u32)]; 3] = [
        &[(BLOCK_COPPER_INGOT, 1), (BLOCK_WORKED_STICK, 1), (BLOCK_SINEW, 1)],
        &[(BLOCK_COPPER_INGOT, 1), (BLOCK_WORKED_STICK, 1), (BLOCK_CORD, 1)],
        &[(BLOCK_COPPER_INGOT, 1), (BLOCK_MOULD, 1)],
    ];
    for load in loads {
        let mut tray = Inventory::new();
        for &(block, count) in load {
            tray.add_within(INPUT_SLOTS, block, count);
        }
        let made = next_recipe(Kind::Kiln, &tray).map(|(_, r)| r.name);
        assert!(made.is_some(), "a kiln loaded with {load:?} made nothing");
        assert_ne!(made, Some("copper hooks"), "a bar loaded with {load:?} was bent into hooks");
    }
    let mut bar = Inventory::new();
    bar.add_within(INPUT_SLOTS, BLOCK_COPPER_INGOT, 1);
    assert_eq!(next_recipe(Kind::Kiln, &bar).map(|(_, r)| r.name), Some("copper hooks"));
    assert_eq!(named("copper hooks").output, (crate::types::BLOCK_COPPER_HOOK, 4));
}

#[test]
fn a_kiln_loaded_for_steel_or_a_knife_does_not_cut_the_bar_into_nails() {
    use crate::hearth::{next_recipe, Kind, INPUT_SLOTS};
    let mut steel = Inventory::new();
    steel.add_within(INPUT_SLOTS, BLOCK_IRON_INGOT, 1);
    steel.add_within(INPUT_SLOTS, BLOCK_COAL, 2);
    assert_eq!(next_recipe(Kind::Kiln, &steel).map(|(_, r)| r.name), Some("steel"));

    let mut knife = Inventory::new();
    knife.add_within(INPUT_SLOTS, BLOCK_IRON_INGOT, 1);
    knife.add_within(INPUT_SLOTS, BLOCK_WORKED_STICK, 1);
    knife.add_within(INPUT_SLOTS, BLOCK_CORD, 1);
    let loaded = next_recipe(Kind::Kiln, &knife).map(|(_, r)| r.name);
    assert_ne!(loaded, Some("nails"), "a hafted bar was cut into nails");

    let mut bar = Inventory::new();
    bar.add_within(INPUT_SLOTS, BLOCK_IRON_INGOT, 1);
    assert_eq!(next_recipe(Kind::Kiln, &bar).map(|(_, r)| r.name), Some("nails"));
}

#[test]
fn bog_iron_costs_twelve_rusty_stones_a_bloom() {
    // The effort the player asked for, in numbers: a bloom without a
    // mine is many rusty stones crushed and smelted long -- four
    // stones a dust, three dust a bloom, and the same three charcoal
    // the ore bloom burns. Twelve stones at twenty columns apart on
    // a riverbank is a long walk, which is the point of it.
    let dust = named("iron dust");
    let bloom = named("bog iron bloom");
    assert_eq!(dust.inputs, &[(BLOCK_RUSTY_STONE, 4)]);
    assert_eq!(dust.output, (BLOCK_IRON_DUST, 1));
    let dust_a_bloom = bloom
        .inputs
        .iter()
        .find(|&&(b, _)| b == BLOCK_IRON_DUST)
        .map(|&(_, n)| n)
        .expect("the bog bloom is not made of dust");
    assert_eq!(dust_a_bloom * dust.inputs[0].1, 12, "a bloom is not twelve stones");
    assert_eq!(bloom.output, (BLOCK_IRON_BLOOM, 1));
    assert_eq!(bloom.station, Station::Bloomery, "bog iron is smelted in the shaft like any iron");
    let ore = named("iron bloom");
    assert_eq!(
        bloom.inputs.iter().find(|&&(b, _)| b == BLOCK_COAL),
        ore.inputs.iter().find(|&&(b, _)| b == BLOCK_COAL),
        "the bog bloom burns a different amount of charcoal from the ore bloom"
    );
    // Crushing is hand work, anywhere: the stones are knocked
    // together, not fired.
    assert_eq!(dust.station, Station::Hands);
}

#[test]
fn no_tool_can_be_made_without_its_head_and_its_haft() {
    // The old one-click recipe is gone, and this is what makes sure
    // it has not grown back somewhere: every tool in the game is
    // bound from a head and a haft, and neither of them is raw
    // material. A recipe that took flint and sticks straight to a
    // pickaxe would pass every other test in this file.
    for r in RECIPES {
        // A hone hands back a tool that already has its head and haft.
        if is_rework(r) {
            continue;
        }
        // **The stone-age tools, and only them.** A metal tool is
        // cast rather than knapped or ground: one step, at a fire,
        // out of an ingot -- see `types::BLOCK_COPPER_KNIFE`. Asking
        // a copper knife for a knapped head would be asking the
        // bronze age to chip stone, which is the thing it stopped
        // doing. Both stone tiers are in: the lashed tool and the
        // glued one it becomes.
        if !matches!(
            crate::blocks::definition(r.output.0).tool,
            Some(crate::blocks::Tier::Stone | crate::blocks::Tier::Flint)
        ) {
            continue;
        }
        // A glued tool is a lashed one set in glue: its head and
        // its haft came in with the lashed tool. See `BLOCK_GLUE`.
        let lashed = r
            .inputs
            .iter()
            .any(|&(b, _)| crate::blocks::definition(b).tool == Some(crate::blocks::Tier::Stone));
        let head = lashed
            || r.inputs.iter().any(|&(b, _)| {
                matches!(
                    b,
                    BLOCK_FLINT_KNIFE_HEAD | BLOCK_STONE_AXE_HEAD | BLOCK_STONE_PICK_HEAD
                )
            });
        let haft = lashed || r.inputs.iter().any(|&(b, _)| b == BLOCK_WORKED_STICK);
        assert!(head, "{} is made without a head", r.name);
        assert!(haft, "{} is made without a worked haft", r.name);
        for &(b, _) in r.inputs {
            assert_ne!(b, BLOCK_STICK, "{} takes a raw branch", r.name);
            assert_ne!(b, BLOCK_FLINT, "{} takes an unknapped nodule", r.name);
        }
    }
    // ...and a head is not a tool: holding one is holding a stone.
    for head in [
        BLOCK_FLINT_KNIFE_HEAD,
        BLOCK_STONE_AXE_HEAD,
        BLOCK_STONE_PICK_HEAD,
    ] {
        assert!(crate::blocks::definition(head).tool.is_none());
    }
}

#[test]
fn a_tool_cannot_be_assembled_out_of_order() {
    // The steps are a sequence, and skipping one has to fail rather
    // than half-happen. A pack with everything the last step needs
    // except the head gets nothing, and loses nothing.
    let mut pack = Inventory::new();
    pack.add(BLOCK_WORKED_STICK, 1);
    pack.add(BLOCK_CORD, 2);
    assert!(!made(&mut pack, named("stone pick"), KILN), "a pick with no head");
    assert_eq!(pack.count(BLOCK_CORD), 2, "a refused craft spent cord");

    // ...and a haft cannot be whittled by wishing, either.
    let mut bare = Inventory::new();
    bare.add(BLOCK_STICK, 4);
    assert!(!made(&mut bare, named("worked stick"), KILN), "whittled with what?");
}

#[test]
fn the_metal_picks_came_back_at_the_end_of_the_table() {
    // They were recipes 22, 23 and 24 once, then they were nothing,
    // and now they are at the end -- which is the only place a
    // recipe may ever come back to, because the index into this
    // table is a recipe's identity on the wire. A returning name in
    // its *old* slot would be an older client spending a player's
    // flint on the wrong thing.
    for back in ["copper pick", "bronze pick", "iron pick"] {
        let at = RECIPES
            .iter()
            .position(|r| r.name == back)
            .unwrap_or_else(|| panic!("{back} is missing"));
        assert!(at > 24, "{back} is at index {at}, where an older one used to be");
    }
}

#[test]
fn everything_that_melts_or_cooks_asks_for_a_fire() {
    // The rule stated as a list, because the failure mode is silent:
    // a smelting recipe left at `Station::Hands` is a player casting
    // bronze in an empty field, and nothing else in the game would
    // ever complain.
    for r in RECIPES {
        // **Melting is named by its apparatus, not by its output**,
        // and that is a correction rather than a refinement. The
        // rule used to read the output: an ingot, or anything whose
        // tier was above flint. That was a proxy for "this recipe
        // melts metal" and it stopped being one the moment a copper
        // axe became a head tied to a stick -- hafting produces a
        // copper tool and wants no fire at all, and the old rule
        // called it a bronze pour in a meadow.
        //
        // What actually cannot happen without a fire is metal going
        // liquid, and the crucible and the mould are exactly the
        // things a recipe reaches for when it does. So they are the
        // test. Every row this used to catch is still caught: a
        // smelt left at `Hands` has a vessel in it.
        // ...and the pot of earth is the exception the proxy has to name:
        // a crucible in that row is a *pot*, filled with soil and grown
        // in (`types::BLOCK_PLANTER`), and nothing about it is molten.
        // ...and the cache's lidded pot (`cache`): a crucible with a bowl
        // turned over it for a lid, which is a pot again and holds no
        // metal.
        let melts = r
            .inputs
            .iter()
            .any(|&(b, _)| b == BLOCK_VESSEL || b == BLOCK_MOULD)
            && r.output.0 != crate::types::BLOCK_PLANTER
            && r.output.0 != crate::cache::BLOCK_CACHE_POT;
        let is_metal = melts
            || r.output.0 == BLOCK_COPPER_INGOT
            || r.output.0 == BLOCK_TIN_INGOT
            || r.output.0 == BLOCK_BRONZE_INGOT
            || r.output.0 == BLOCK_IRON_INGOT;
        let is_cooking = r.output.0 == BLOCK_COOKED_MEAT;
        if is_metal {
            // **Never by hand, and never all at the same fire.**
            // Melting ore happens in a crucible, which a campfire
            // will heat; alloying wants the kiln; iron wants the
            // bloomery. What the rule has to catch is a metal recipe
            // that needs no fire at all.
            assert_ne!(r.station, Station::Hands, "{} is melted in a meadow", r.name);
            if r.station == Station::Heat {
                assert!(
                    r.inputs.iter().any(|&(b, _)| b == BLOCK_VESSEL),
                    "{} melts over an open fire with nothing to melt it in",
                    r.name
                );
            }
        } else if is_cooking {
            assert_eq!(r.station, Station::Heat, "{} happens without a fire", r.name);
        }
    }
    // ...and the other way: nothing a player needs in the first ten
    // minutes may ask for one, or the fire is a wall rather than a
    // step. The campfire itself is the sharp end of that.
    for r in RECIPES {
        if r.output.0 == BLOCK_CAMPFIRE {
            assert_eq!(r.station, Station::Hands, "the fire needs a fire to build");
        }
    }
    for r in RECIPES.iter().filter(|r| {
        crate::blocks::definition(r.output.0).tool == Some(crate::blocks::Tier::Flint)
    }) {
        assert_eq!(r.station, Station::Hands, "{} needs a fire", r.name);
    }
}

/// Runs a fire recipe **the way the world runs it now**: load a
/// hearth with the ingredients, let it finish the batch, and take
/// what came out back into the pack.
///
/// The tests below check the *chain* -- that clay becomes a pot and
/// the pot melts ore and the ore becomes an ingot -- and the chain
/// did not change when the fire grew an inside. What changed is who
/// runs the step, so this is the two lines that used to be `craft`.
fn smelt(pack: &mut Inventory, recipe: &Recipe, kind: crate::hearth::Kind) -> bool {
    use crate::hearth::{complete, next_recipe, INPUT_SLOTS};
    let mut fire = Inventory::new();
    for &(block, count) in recipe.inputs {
        // The stack the row accepts, not the id it names: the salt row
        // names a jug of water and means the sea (`refuses`), and a fire
        // loaded with the river is not loaded for it.
        let block = pack
            .slots()
            .iter()
            .flatten()
            .map(|stack| stack.block)
            .find(|&held| crate::types::block_kind(held) == crate::types::block_kind(block) && !refuses(recipe, held))
            .unwrap_or(block);
        if !pack.take_exact(block, count) {
            return false;
        }
        fire.add_within(INPUT_SLOTS, block, count);
    }
    // **Through `next_recipe`, not past it.** This helper is the
    // tests' model of a fire, and a model that ran the recipe it was
    // handed was a model of something the game does not have: the
    // player cannot name a recipe, they can only load a hearth, and
    // `next_recipe` is the whole of what reads the load.
    //
    // It mattered. For two versions the hearth answered a loaded
    // pick with a knife (see `hearth::next_recipe`), and the chain
    // tests below -- including the one that says the metal age is
    // reachable -- were green throughout, because they never asked
    // the question the world asks.
    // By name rather than by address: `RECIPES` is a `const`, so a
    // reference taken at one use site is not the same pointer as one
    // taken at another, and `std::ptr::eq` on two of them is false
    // even when they name the same row.
    let asked_for = next_recipe(kind, &fire).is_some_and(|(_, found)| found.name == recipe.name);
    if !kind.runs(recipe.station) || !asked_for || !complete(&mut fire, recipe) {
        // Put the ingredients back: a refused batch costs nothing,
        // which is the same promise the old hand-craft made.
        for &(block, count) in recipe.inputs {
            pack.add(block, count);
        }
        return false;
    }
    // Everything the fire has when the batch is done: the result
    // from the output tray, and the apparatus that went back into
    // the input slots.
    for slot in 0..crate::hearth::USED_SLOTS {
        if let Some(stack) = fire.slots()[slot] {
            pack.add(stack.block, stack.count);
        }
    }
    true
}

#[test]
fn a_hot_recipe_in_a_cold_field_is_refused_and_costs_nothing() {
    let mut pack = Inventory::new();
    pack.add(BLOCK_COPPER_ORE, 4);
    pack.add(BLOCK_COAL, 4);
    pack.add(BLOCK_VESSEL, 1);
    pack.add(BLOCK_MOULD, 1);
    let recipe = named("copper ingot");

    assert_eq!(feasibility(&pack, recipe, Heat::NONE), Feasibility::NeedsFire);
    // **By hand, never** -- not in a meadow and not standing in the
    // flames. What a fire makes is made in the fire now.
    assert!(!made(&mut pack, recipe, Heat::NONE), "smelted copper in a meadow");
    assert!(!made(&mut pack, recipe, FIRE), "smelted copper by hand at a fire");
    assert_eq!(pack.count(BLOCK_COPPER_ORE), 4, "a refused craft ate the ore");
    assert_eq!(pack.count(BLOCK_COAL), 4);
    assert_eq!(pack.count(BLOCK_VESSEL), 1, "a refused craft ate the crucible");

    // ...and in a hearth it simply works -- and the equipment comes
    // back out of it.
    assert!(smelt(&mut pack, recipe, crate::hearth::Kind::Campfire));
    assert_eq!(pack.count(BLOCK_COPPER_INGOT), 1);
    assert_eq!(pack.count(BLOCK_VESSEL), 1, "the crucible was spent like an ingredient");
    assert_eq!(pack.count(BLOCK_MOULD), 1, "the mould was spent like an ingredient");
}

#[test]
fn what_is_worth_listing_does_not_depend_on_standing_at_a_fire() {
    // The menu asks `has_ingredients`, not `feasibility`, and this
    // is why: the station check short-circuits, so an empty-handed
    // player in a field "passes" every metal recipe and a player who
    // lights a fire watches them all vanish.
    let empty = Inventory::new();
    let smelt = named("bronze ingot");
    assert!(!has_ingredients(&empty, smelt));
    assert_eq!(feasibility(&empty, smelt, Heat::NONE), Feasibility::NeedsForge);
    assert_eq!(
        feasibility(&empty, smelt, KILN),
        Feasibility::MissingIngredients,
        "the answer changed with the fire, so the list must not"
    );
}

#[test]
fn a_campfire_smelts_only_with_a_pot_in_it() {
    // The rung the kiln adds, as the two answers a player gets while
    // standing at a blazing campfire holding ore.
    let mut pack = Inventory::new();
    pack.add(BLOCK_COPPER_ORE, 3);
    pack.add(BLOCK_COAL, 2);
    pack.add(BLOCK_RAW_MEAT, 1);

    // **The equipment is the gate, not the fire.** A player with ore
    // and a blazing campfire and no crucible is short of a crucible,
    // and the menu has to say so rather than sending them off to
    // build a hotter fire.
    assert_eq!(
        feasibility(&pack, named("copper ingot"), FIRE),
        Feasibility::MissingIngredients,
        "it melted copper in a bare fire"
    );
    pack.add(BLOCK_VESSEL, 1);
    pack.add(BLOCK_MOULD, 1);
    assert_eq!(
        feasibility(&pack, named("copper ingot"), FIRE),
        Feasibility::Ready,
        "a pot in a fire is how copper was got for three thousand years"
    );
    assert_eq!(
        feasibility(&pack, named("copper ingot"), Heat::NONE),
        Feasibility::NeedsFire,
        "the pot melted its own ore"
    );
    assert_eq!(
        feasibility(&pack, named("cooked meat"), FIRE),
        Feasibility::Ready,
        "a campfire could not cook dinner"
    );
    // ...and the kiln does both, because it is the hotter of the
    // two and asking a player to lay a second fire beside it would
    // be a chore rather than a decision.
    assert_eq!(feasibility(&pack, named("cooked meat"), KILN), Feasibility::Ready);
}

#[test]
fn a_field_feeds_you_end_to_end() {
    // The whole of farming as one walk: a stand of wild wheat, the
    // seed off it, three stages of crop, grain, flour, dough,
    // bread. Every arrow in it is either a block table row or a
    // recipe, and this is the only place that checks they join up.
    use crate::types::{ripens_into, BLOCK_SEEDS, BLOCK_WHEAT, BLOCK_WHEAT_RIPE};
    // **Where the first seed comes from**, now that a tuft of grass
    // does not give one. If this row ever goes, farming becomes
    // unreachable in a new world and every test below it still
    // passes -- which is exactly why the check is here.
    assert_eq!(
        crate::blocks::definition(crate::types::BLOCK_WILD_WHEAT).drop,
        Some(BLOCK_SEEDS),
        "nothing in the world gives a seed"
    );
    assert_eq!(ripens_into(BLOCK_SEEDS), Some(BLOCK_WHEAT));
    assert_eq!(ripens_into(BLOCK_WHEAT), Some(BLOCK_WHEAT_RIPE));
    assert_eq!(ripens_into(BLOCK_WHEAT_RIPE), None, "ripe wheat keeps growing");
    assert_eq!(
        crate::blocks::definition(BLOCK_WHEAT_RIPE).drop,
        Some(BLOCK_GRAIN),
        "cutting a ripe field yields nothing"
    );

    let mut pack = Inventory::new();
    pack.add(BLOCK_GRAIN, 3);
    // Ground with a stone, and the stone comes back: a player who
    // spends their last pebble on flour has been robbed rather than
    // charged.
    pack.add(crate::types::BLOCK_PEBBLE, 1);
    assert!(made(&mut pack, named("grind grain"), Heat::NONE), "flour by hand");
    assert_eq!(pack.count(crate::types::BLOCK_PEBBLE), 1, "the quern-stone was eaten");
    assert_eq!(pack.count(crate::types::BLOCK_FLOUR), 2);
    // ...and wetted, which is what makes the jug a baker's tool as
    // well as a canteen. The jug comes back empty.
    pack.add(crate::types::BLOCK_JUG_WATER, 1);
    assert!(made(&mut pack, named("dough"), Heat::NONE), "dough by hand");
    assert_eq!(pack.count(crate::types::BLOCK_JUG), 1, "the jug went into the dough");
    assert_eq!(pack.count(crate::types::BLOCK_JUG_WATER), 0, "the water was not spent");
    assert_eq!(
        feasibility(&pack, named("bread"), Heat::NONE),
        Feasibility::NeedsFire,
        "bread baked itself in a field"
    );
    assert!(smelt(&mut pack, named("bread"), crate::hearth::Kind::Campfire), "bread in a fire");
    assert_eq!(pack.count(BLOCK_BREAD), 1);
    // ...and it is worth eating, which is the point of all of it.
    assert!(crate::food::is_food(BLOCK_BREAD));
    assert!(
        crate::food::nutrition(BLOCK_BREAD) < crate::food::nutrition(BLOCK_COOKED_MEAT),
        "a loaf should not beat a roast"
    );
    assert!(
        crate::food::nutrition(BLOCK_BREAD) > crate::food::nutrition(crate::types::BLOCK_BERRIES),
        "a loaf should beat a handful of berries"
    );
}

#[test]
fn nothing_grows_without_being_tilled_first() {
    // The one rule the hoe exists for. Without it a seed goes
    // anywhere a tuft of grass does, and a field is something you
    // scatter rather than something you make.
    use crate::types::{
        can_grow_on, BLOCK_DIRT, BLOCK_FARMLAND, BLOCK_GRASS, BLOCK_SEEDS, BLOCK_STONE,
        BLOCK_WHEAT,
    };
    assert!(can_grow_on(BLOCK_SEEDS, BLOCK_FARMLAND));
    assert!(can_grow_on(BLOCK_WHEAT, BLOCK_FARMLAND));
    for ground in [BLOCK_GRASS, BLOCK_DIRT, BLOCK_STONE] {
        assert!(
            !can_grow_on(BLOCK_SEEDS, ground),
            "seed rooted in {}",
            crate::types::block_name(ground)
        );
    }
    // The hoe is the only implement, and it is not one of the three
    // tools -- see `types::is_implement`.
    assert!(crate::types::is_implement(crate::types::BLOCK_HOE));
    assert_eq!(crate::blocks::definition(crate::types::BLOCK_HOE).tool, None);
}

#[test]
fn the_pot_is_the_smelting_equipment_and_it_survives() {
    // **The claim the whole copper age rests on.** Pottery is not a
    // step before metal, it is the *apparatus*: ore melts inside a
    // fired pot and is poured into a fired mould, and both come out
    // of the fire to be used again. A chain that consumed them would
    // be a chain where the pot is an ingredient, which is another
    // way of saying there is no pot.
    let mut pack = Inventory::new();
    pack.add(BLOCK_CLAY, 8);
    pack.add(BLOCK_SAND, 1);
    assert!(made(&mut pack, named("clay vessel"), Heat::NONE), "thrown by hand");
    assert!(made(&mut pack, named("ingot mould"), Heat::NONE), "pressed by hand");
    assert_eq!(pack.count(BLOCK_VESSEL_RAW), 1);

    // Unfired clay is not equipment. It has to go through the kiln,
    // which is the kiln's real job.
    pack.add(BLOCK_COAL, 4);
    assert_eq!(
        feasibility(&pack, named("fire vessel"), FIRE),
        Feasibility::NeedsForge,
        "a campfire fired pottery"
    );
    assert!(smelt(&mut pack, named("fire vessel"), crate::hearth::Kind::Kiln));
    assert!(smelt(&mut pack, named("fire mould"), crate::hearth::Kind::Kiln));
    assert_eq!(pack.count(BLOCK_VESSEL), 1);

    // Now the ore, at an ordinary campfire -- because what makes the
    // heat is the pot.
    pack.add(BLOCK_COPPER_ORE, 6);
    for _ in 0..2 {
        assert!(
            smelt(&mut pack, named("copper ingot"), crate::hearth::Kind::Campfire),
            "melting"
        );
    }
    assert_eq!(pack.count(BLOCK_COPPER_INGOT), 2);
    assert_eq!(pack.count(BLOCK_VESSEL), 1, "the pot was eaten");
    assert_eq!(pack.count(BLOCK_MOULD), 1, "the mould was eaten");

    // ...and without the pot the same fire does nothing.
    pack.take_exact(BLOCK_VESSEL, 1);
    assert_eq!(
        feasibility(&pack, named("copper ingot"), FIRE),
        Feasibility::MissingIngredients
    );
}

#[test]
fn copper_can_be_had_without_ever_swinging_a_pick() {
    // Native copper is the metal you find rather than mine, and it
    // is the reason the copper age can start above ground. Two
    // nuggets and the pot, and no fuel at all: it is already metal,
    // so there is nothing to reduce.
    let melt = named("melt nuggets");
    assert!(
        !melt.inputs.iter().any(|&(b, _)| b == BLOCK_COAL),
        "melting native copper should not need a reducing fire"
    );
    let mut pack = Inventory::new();
    pack.add(BLOCK_NATIVE_COPPER, 2);
    pack.add(BLOCK_VESSEL, 1);
    pack.add(BLOCK_MOULD, 1);
    assert!(smelt(&mut pack, melt, crate::hearth::Kind::Campfire), "a nugget in a pot over a fire");
    assert_eq!(pack.count(BLOCK_COPPER_INGOT), 1);
    // It is picked up rather than mined -- the whole point of it
    // being the first metal anybody meets.
    assert_eq!(crate::blocks::definition(BLOCK_NATIVE_COPPER).needs, crate::blocks::Tier::Hand);
}

#[test]
fn iron_goes_through_the_shaft_and_not_through_the_pot() {
    // The physical fact this world now models: copper melts at a
    // temperature a crucible reaches and iron does not melt at all
    // at any temperature the ancient world could make. Iron is
    // *reduced* in a shaft and comes out as a bloom.
    let bloom = named("iron bloom");
    assert_eq!(bloom.station, Station::Bloomery);
    assert!(
        !bloom.inputs.iter().any(|&(b, _)| b == BLOCK_VESSEL),
        "iron was melted in a pot"
    );

    let mut pack = Inventory::new();
    pack.add(BLOCK_IRON_ORE, 3);
    pack.add(BLOCK_COAL, 5);
    let shaft = Heat { bloomery: true, ..Heat::NONE };
    assert_eq!(feasibility(&pack, bloom, KILN), Feasibility::NeedsBloomery);
    let _ = shaft;
    assert!(smelt(&mut pack, bloom, crate::hearth::Kind::Bloomery), "the shaft");
    assert_eq!(pack.count(BLOCK_IRON_BLOOM), 1);
    assert!(
        !smelt(&mut pack, bloom, crate::hearth::Kind::Kiln),
        "a kiln won iron"
    );

    // ...and the bloom is not iron yet.
    assert!(
        smelt(&mut pack, named("wrought iron"), crate::hearth::Kind::Bloomery),
        "working the bloom"
    );
    assert_eq!(pack.count(BLOCK_IRON_INGOT), 1);
}

#[test]
fn there_is_a_fuel_that_does_not_need_a_mine() {
    // Coal used to be the only fuel, and coal is a seam behind a
    // flint pick -- so the first ingot a player smelted was gated on
    // digging a mine, which is backwards. Charcoal comes out of the
    // fire they already have.
    let mut pack = Inventory::new();
    pack.add(BLOCK_LOG, 3);
    let burn = named("charcoal");
    assert_eq!(burn.station, Station::Heat, "charcoal wants a furnace to make fuel");
    assert!(
        smelt(&mut pack, burn, crate::hearth::Kind::Campfire),
        "could not burn wood in a fire"
    );
    assert_eq!(pack.count(BLOCK_COAL), 1);
}

#[test]
fn the_kiln_is_built_by_hand_out_of_the_riverbank() {
    // If the kiln itself needed heat, the whole chain would need a
    // kiln to make a kiln.
    let kiln = named("kiln");
    assert_eq!(kiln.station, Station::Hands);
    let mut pack = Inventory::new();
    pack.add(BLOCK_CLAY, 8);
    pack.add(BLOCK_COBBLESTONE, 4);
    assert!(made(&mut pack, kiln, Heat::NONE), "could not build a kiln in a field");
    assert_eq!(pack.count(BLOCK_KILN), 1);
}

#[test]
fn nothing_that_melts_is_offered_at_a_campfire() {
    // The rule, checked over the whole table rather than at the one
    // recipe a test happened to name: anything whose ingredients are
    // ore or metal is forge work.
    for r in RECIPES {
        let metal = r.inputs.iter().any(|&(b, _)| {
            matches!(
                b,
                BLOCK_COPPER_ORE
                    | BLOCK_TIN_ORE
                    | BLOCK_IRON_ORE
                    | BLOCK_COPPER_INGOT
                    | BLOCK_TIN_INGOT
                    | BLOCK_BRONZE_INGOT
                    | BLOCK_IRON_INGOT
            )
        });
        // **A bar beaten cold under a hammer is not smelting**, and the
        // rows that do it say so by holding one (`used_tool`): an
        // arrowhead cut off a bar, a rim beaten round a shield (`arms`).
        // Nothing in them melts, so nothing in them needs the kiln -- and
        // the kiln could not take them anyway, because a bar alone in its
        // tray is already hooks and nails.
        let cold = used_tool(r).is_some_and(|tool| {
            TOOL_LADDERS[0].contains(&crate::types::block_kind(tool))
        });
        if metal && !cold {
            assert_ne!(r.station, Station::Hands, "{} is smelted in a meadow", r.name);
        }
    }
}

#[test]
fn the_fire_is_the_only_thing_a_cold_recipe_can_be_short_of() {
    // A recipe that needs no fire must behave exactly as it did
    // before stations existed, whether or not there is one nearby.
    // Otherwise every hand recipe quietly became a fireside one.
    let mut pack = Inventory::new();
    pack.add(BLOCK_LOG, 1);
    pack.add(BLOCK_STONE_AXE, 1);
    assert_eq!(feasibility(&pack, &RECIPES[0], Heat::NONE), Feasibility::Ready);
    assert!(made(&mut pack, &RECIPES[0], Heat::NONE));
    assert_eq!(pack.count(BLOCK_PLANKS), 4);
}

#[test]
fn the_whole_metal_age_is_reachable_from_the_stone_one() {
    // The counterpart of `the_whole_chain_runs_on_what_the_world_
    // leaves_lying_about`, one age up: **a player with ore, coal, a
    // haft, a sinew and a fire ends up holding an iron pick**, and
    // every ingredient after the first line comes out of a recipe.
    //
    // Worth a test for the same reason: the chain is five steps
    // deep, it crosses two ages and a hunt, and the failure mode is
    // silent -- a bronze recipe asking for an ingot count the smelt
    // cannot supply is a metal age nobody can enter.
    let mut pack = Inventory::new();
    pack.add(BLOCK_COPPER_ORE, 27);
    pack.add(BLOCK_TIN_ORE, 6);
    pack.add(BLOCK_COAL, 24);
    pack.add(BLOCK_WORKED_STICK, 2);
    pack.add(BLOCK_SINEW, 3);
    pack.add(BLOCK_CLAY, 8);
    pack.add(BLOCK_SAND, 1);

    // **The pottery comes first, and that is the whole change.** No
    // amount of ore and fuel is copper without a pot to melt it in
    // and a mould to pour it into -- so the walk starts at a
    // riverbank and goes through the kiln.
    assert!(made(&mut pack, named("clay vessel"), Heat::NONE), "throwing the pot");
    assert!(made(&mut pack, named("ingot mould"), Heat::NONE), "pressing the mould");
    assert!(smelt(&mut pack, named("fire vessel"), crate::hearth::Kind::Kiln), "firing the pot");
    assert!(smelt(&mut pack, named("fire mould"), crate::hearth::Kind::Kiln), "firing the mould");

    for _ in 0..9 {
        assert!(smelt(&mut pack, named("copper ingot"), crate::hearth::Kind::Campfire), "copper");
    }
    for _ in 0..3 {
        assert!(smelt(&mut pack, named("tin ingot"), crate::hearth::Kind::Campfire), "tin");
    }
    assert_eq!(pack.count(BLOCK_COPPER_INGOT), 9);
    // ...and one pot did all twelve pours.
    assert_eq!(pack.count(BLOCK_VESSEL), 1, "the crucible did not survive the age");

    // A copper pick first -- which is the point of copper, because
    // iron ore is the one block in the game a tier *gates*.
    //
    // **Two steps now**, and the walk says so: the kiln pours a head
    // and the player ties it to a stick by hand. See the copper
    // bench in the table above for why the second step is not a
    // formality.
    assert!(smelt(&mut pack, named("pick casting"), crate::hearth::Kind::Kiln), "pick head");
    assert_eq!(pack.count(BLOCK_COPPER_PICK_HEAD), 1);
    assert!(made(&mut pack, named("copper pick"), Heat::NONE), "hafting the pick");
    assert_eq!(pack.count(BLOCK_COPPER_PICKAXE), 1);
    // ...and the crucible and the mould came back out of the fire,
    // as they do from every other pour. A chain that spent them
    // would be a chain that needs a new pot per tool.
    assert_eq!(pack.count(BLOCK_VESSEL), 1, "the crucible did not survive the pour");
    assert_eq!(pack.count(BLOCK_MOULD), 1, "the mould did not survive the pour");
    assert!(
        crate::types::is_breakable_with(BLOCK_IRON_ORE, Some(BLOCK_COPPER_PICKAXE)),
        "the copper pick does not open iron ore, which is what it is for"
    );
    assert!(
        !crate::types::is_breakable_with(BLOCK_IRON_ORE, Some(BLOCK_STONE_PICKAXE)),
        "flint still opens iron ore, so copper is a formality"
    );

    // ...then bronze, out of what is left.
    assert!(smelt(&mut pack, named("bronze ingot"), crate::hearth::Kind::Kiln), "bronze");
    assert_eq!(pack.count(BLOCK_BRONZE_INGOT), 5);
    assert!(smelt(&mut pack, named("bronze pick"), crate::hearth::Kind::Kiln), "bronze pick");
    assert_eq!(pack.count(BLOCK_BRONZE_PICKAXE), 1);
}

#[test]
fn all_four_copper_tools_can_actually_be_made() {
    // **The trap this guards against is silent**, which is why it is
    // a test and not a comment. A hearth is not told what to make:
    // it infers a recipe from what is in the tray, so two castings
    // asking for the same load are one casting and the other is
    // unreachable for ever -- no error, no warning, just a recipe in
    // the table nobody in the world can run. Four castings of one
    // metal in one mould is exactly the shape that goes wrong.
    //
    // So: pour each of the four and haft it, from one pack, with one
    // crucible and one mould.
    let mut pack = Inventory::new();
    pack.add(BLOCK_COPPER_INGOT, 7);
    pack.add(BLOCK_VESSEL, 1);
    pack.add(BLOCK_MOULD, 1);
    pack.add(BLOCK_WORKED_STICK, 4);
    pack.add(BLOCK_SINEW, 4);

    for (casting, head, hafting, tool) in [
        ("hoe casting", BLOCK_COPPER_HOE_HEAD, "copper hoe", BLOCK_COPPER_HOE),
        (
            "shovel casting",
            BLOCK_COPPER_SHOVEL_HEAD,
            "copper shovel",
            BLOCK_COPPER_SHOVEL,
        ),
        ("axe casting", BLOCK_COPPER_AXE_HEAD, "copper axe", BLOCK_COPPER_AXE),
        (
            "pick casting",
            BLOCK_COPPER_PICK_HEAD,
            "copper pick",
            BLOCK_COPPER_PICKAXE,
        ),
    ] {
        assert!(
            smelt(&mut pack, named(casting), crate::hearth::Kind::Kiln),
            "{casting} could not be poured"
        );
        assert_eq!(pack.count(head), 1, "{casting} poured nothing");
        // **By hand, and that is the half the forge was hiding.**
        // Tying a head to a stick wants a dry seat, not a thousand
        // degrees -- and it is the station the flint chain hafts at.
        assert!(
            made(&mut pack, named(hafting), Heat::NONE),
            "{hafting} could not be hafted away from a fire"
        );
        assert_eq!(pack.count(tool), 1, "{hafting} made nothing");
        assert_eq!(pack.count(head), 0, "{hafting} left the head behind");
    }
    // Seven ingots in, four tools out, and the apparatus still in the
    // pack: one pot and one mould did every pour, as they do for
    // every other thing this game melts.
    assert_eq!(pack.count(BLOCK_COPPER_INGOT), 0, "the metal did not all go in");
    assert_eq!(pack.count(BLOCK_VESSEL), 1, "the crucible did not survive");
    assert_eq!(pack.count(BLOCK_MOULD), 1, "the mould did not survive");
}

#[test]
fn every_wound_can_be_dressed_by_hand_with_what_a_first_evening_gathers() {
    // **A player is hurt before they have a fire.** The wolf comes on
    // the first night, so every dressing is `Hands` and every input is
    // something a meadow, a wood or a cotton field gives without a
    // station -- one row moved to a kiln and a bite on day one is a
    // death rather than a decision.
    use crate::injury::{Kind, Treatment};
    for (dressing, heals) in [
        (BLOCK_BANDAGE, Kind::Cut),
        (BLOCK_SPLINT, Kind::Fracture),
        (BLOCK_POULTICE, Kind::Burn),
    ] {
        let rows: Vec<&Recipe> = RECIPES.iter().filter(|r| r.output.0 == dressing).collect();
        assert!(!rows.is_empty(), "nothing makes a {dressing}");
        assert!(
            rows.iter().any(|r| r.inputs.iter().all(|&(b, _)| {
                matches!(b, BLOCK_FIBER | BLOCK_STICK | BLOCK_BRACKET_FUNGUS)
            })),
            "no {dressing} is made of what the first evening gathers"
        );
        for r in &rows {
            assert_eq!(r.station, Station::Hands, "{} needs a station", r.name);
            assert_eq!(r.failure, 0.0, "{} can fail", r.name);
        }
        let treatment = Treatment::of(dressing).expect("a dressing is a treatment");
        assert!(treatment.suits().contains(&heals), "a {dressing} does not dress a {heals:?}");
    }
}

#[test]
fn a_metal_tool_cannot_be_bound_with_grass() {
    // What ties the metal age to the animals: fibre held a flint
    // head on and will not hold a metal one, so every metal tool
    // asks for sinew -- which only a butchered carcass gives up.
    // It used to be a strip of hide; see the copper bench.
    for r in RECIPES {
        let tier = crate::blocks::definition(r.output.0).tool;
        // A hone is not a binding: the sinew came in on the tool.
        if !tier.is_some_and(|t| t > crate::blocks::Tier::Flint) || is_rework(r) {
            continue;
        }
        assert!(
            r.inputs.iter().any(|&(b, _)| b == BLOCK_SINEW),
            "{} is bound with something that is not sinew",
            r.name
        );
        assert!(
            !r.inputs.iter().any(|&(b, _)| b == BLOCK_FIBER),
            "{} is lashed with grass",
            r.name
        );
    }
}

#[test]
fn an_unknown_recipe_index_is_not_a_panic() {
    assert!(recipe(RECIPES.len()).is_none());
    assert!(recipe(usize::MAX).is_none());
}

#[test]
fn a_hone_takes_the_bluntest_tool_and_hands_that_one_back_sharp() {
    use crate::inventory::Stack;
    use crate::tools::{blunt_step, edge_swings, with_edge, BLUNTEST};
    let hone = RECIPES
        .iter()
        .find(|r| r.name == "hone" && r.output.0 == BLOCK_COPPER_AXE)
        .expect("no row hones a copper axe");
    let edge = edge_swings(BLOCK_COPPER_AXE).unwrap();

    // A sharp axe alone is not honed: that would grind metal off for
    // nothing.
    let mut pack = Inventory::new();
    pack.put_in_slot(0, Stack::worn(BLOCK_COPPER_AXE, 1, 10));
    pack.add(crate::types::BLOCK_WHETSTONE, 1);
    assert_eq!(feasibility(&pack, hone, Heat::NONE), Feasibility::MissingIngredients, "a sharp axe was honed");
    assert_eq!(possible_crafts(&pack, hone), 0);

    // With a blunt one beside it, the blunt one is the axe honed, and it
    // is the same axe: its wear carried on to the next edge, not reset.
    pack.put_in_slot(5, Stack::worn(with_edge(BLOCK_COPPER_AXE, BLUNTEST), 1, 3 * edge + 7));
    assert!(made(&mut pack, hone, Heat::NONE), "the blunt axe could not be honed");
    let axes: Vec<Stack> = pack
        .slots()
        .iter()
        .flatten()
        .filter(|s| crate::types::block_kind(s.block) == BLOCK_COPPER_AXE)
        .copied()
        .collect();
    assert_eq!(axes.len(), 2, "a hone made or lost an axe");
    let honed = axes.iter().find(|s| s.damage == 4 * edge).expect("the blunt axe was not the one honed");
    assert_eq!(blunt_step(honed.block), 0, "the honed axe is still blunt");
    assert!(
        axes.iter().any(|s| s.damage == 10 && blunt_step(s.block) == 0),
        "the sharp axe was worked instead"
    );
    assert_eq!(pack.count(crate::types::BLOCK_WHETSTONE), 1, "the whetstone was used up");
}

#[test]
fn horsetail_hones_an_edge_as_the_whetstone_does_and_is_spent_doing_it() {
    use crate::inventory::Stack;
    use crate::tools::{blunt_step, edge_swings, with_edge, BLUNTEST};
    use crate::types::BLOCK_HORSETAIL;
    let rush = RECIPES
        .iter()
        .find(|r| r.name == "hone" && r.output.0 == BLOCK_COPPER_AXE && r.inputs.iter().any(|i| i.0 == BLOCK_HORSETAIL))
        .expect("no row hones a copper axe on horsetail");
    let edge = edge_swings(BLOCK_COPPER_AXE).unwrap();
    let mut pack = Inventory::new();
    pack.put_in_slot(0, Stack::worn(with_edge(BLOCK_COPPER_AXE, BLUNTEST), 1, 3 * edge + 7));
    pack.add(BLOCK_HORSETAIL, 3);
    assert!(made(&mut pack, rush, Heat::NONE), "the blunt axe could not be honed on horsetail");
    let axe = pack.slots().iter().flatten().find(|s| crate::types::block_kind(s.block) == BLOCK_COPPER_AXE).copied();
    assert_eq!(axe.map(|s| blunt_step(s.block)), Some(0), "the axe is still blunt");
    assert_eq!(pack.count(BLOCK_HORSETAIL), 1, "the hone did not spend two bundles");
    // ...and a sharp one is not honed on it either: a hone is a hone.
    assert_eq!(feasibility(&pack, rush, Heat::NONE), Feasibility::MissingIngredients);
    // Every edge the whetstone keeps, horsetail keeps.
    for stone in RECIPES.iter().filter(|r| r.name == "hone" && r.inputs.iter().any(|i| i.0 == crate::types::BLOCK_WHETSTONE)) {
        assert!(
            RECIPES.iter().any(|r| r.name == "hone"
                && r.output.0 == stone.output.0
                && r.inputs.iter().any(|i| i.0 == BLOCK_HORSETAIL)),
            "{} is honed on a whetstone and not on horsetail",
            crate::types::block_name(stone.output.0)
        );
    }
}

#[test]
fn smearing_paste_on_a_worn_spear_does_not_mend_it() {
    // The bug the rework path closed: a poisoned spear used to come out
    // of the menu new, so two toadstools were a repair.
    use crate::inventory::Stack;
    let mut pack = Inventory::new();
    pack.put_in_slot(0, Stack::worn(BLOCK_FLINT_SPEAR, 1, 50));
    pack.add(BLOCK_TOADSTOOL, 2);
    assert!(made(&mut pack, named("poison spear"), Heat::NONE));
    let spear = pack
        .slots()
        .iter()
        .flatten()
        .find(|s| crate::types::is_weapon(s.block))
        .copied()
        .expect("the spear went missing");
    assert!(crate::types::is_poisoned(spear.block));
    assert_eq!(spear.damage, 50, "two toadstools mended a spear");
}

#[test]
fn dough_is_kneaded_with_river_or_pond_water_and_never_the_sea() {
    use crate::body::Water;
    use crate::types::{jug_of, BLOCK_FLOUR};
    let dough = named("dough");
    let mut pack = Inventory::new();
    pack.add(BLOCK_FLOUR, 2);
    pack.add(jug_of(Water::Salt), 1);
    assert!(!has_ingredients(&pack, dough), "sea water counted for dough");
    assert_eq!(missing_ingredient(&pack, dough), Some((BLOCK_JUG_WATER, 1)));
    assert!(!made(&mut pack, dough, Heat::NONE), "bread was kneaded with the sea");
    assert_eq!(pack.count(BLOCK_JUG_WATER), 1, "a refused dough spent the jug");

    // A pond jug beside it: the pond goes in, the sea stays where it was.
    pack.add(jug_of(Water::Standing), 1);
    assert!(made(&mut pack, dough, Heat::NONE), "pond water refused, though the oven makes it safe");
    let left: Vec<BlockId> = pack
        .slots()
        .iter()
        .flatten()
        .filter(|s| crate::types::block_kind(s.block) == BLOCK_JUG_WATER)
        .map(|s| s.block)
        .collect();
    assert_eq!(left, vec![jug_of(Water::Salt)], "the wrong jug went into the dough");
}

/// What `craft` answers for a row by hand: `None` where it refuses one.
fn crafting_at_hand(recipe: &'static Recipe) -> Option<Crafted> {
    let mut pack = Inventory::new();
    for &(block, amount) in recipe.inputs {
        pack.add(block, amount);
    }
    match craft(&mut pack, recipe, Heat { fire: true, ..Heat::NONE }, Attempt::Succeeds) {
        Crafted::Refused => None,
        made => Some(made),
    }
}

#[test]
fn mead_is_set_in_fresh_water_and_never_in_the_sea() {
    use crate::types::{jug_of, BLOCK_HONEY, BLOCK_JUG_MUST};
    let row = named("set mead");
    let mut sea = Inventory::new();
    sea.add(BLOCK_HONEY, 2);
    sea.add(jug_of(crate::body::Water::Salt), 1);
    assert!(!made(&mut sea, row, Heat::NONE), "honey was set to work in brine");
    let mut river = Inventory::new();
    river.add(BLOCK_HONEY, 2);
    river.add(jug_of(crate::body::Water::Fresh), 1);
    assert!(made(&mut river, row, Heat::NONE));
    assert_eq!(river.count(BLOCK_JUG_MUST), 1);
}

#[test]
fn pemmican_feeds_what_its_meat_fed_keeps_a_month_and_weighs_a_fraction() {
    use crate::food::{nutrition, rot_every, ROT_STAGES};
    use crate::types::{block_weight, BLOCK_DRIED_MEAT, BLOCK_PEMMICAN};
    let row = named("pemmican");
    let made_worth = nutrition(BLOCK_PEMMICAN).unwrap() * row.output.1 as f32;
    let meat_worth = nutrition(BLOCK_DRIED_MEAT).unwrap() * 2.0;
    assert!(made_worth >= meat_worth, "pounding lost food: {made_worth} from {meat_worth}");
    let days = rot_every(BLOCK_PEMMICAN) * u32::from(ROT_STAGES) / crate::food::ROT_STEPS_PER_DAY;
    assert!(days >= 28, "pemmican keeps {days} days");
    assert!(block_weight(BLOCK_PEMMICAN) < block_weight(BLOCK_DRIED_MEAT), "pemmican weighs more than the meat");
}

#[test]
fn a_nettle_bolt_costs_more_bast_than_a_cotton_bolt_costs_bolls() {
    let nettle = named("nettle cloth");
    let cotton = named("cloth");
    assert_eq!(nettle.output, cotton.output, "the two rows make different cloth");
    assert!(nettle.inputs[0].1 > cotton.inputs[0].1, "the north's cloth came cheaper than the south's");
}

#[test]
fn salt_is_boiled_out_of_the_sea_at_a_fire_and_never_out_of_the_river() {
    use crate::body::Water;
    use crate::types::{jug_of, BLOCK_SALT};
    // A hearth row, so it is run at the hearth: `craft` refuses those by
    // hand, which is what stops a fire being a fuel-free furnace.
    use crate::hearth::{next_recipe, Kind, INPUT_SLOTS};
    let boil = named("boil salt");
    assert!(boil.station.is_hearth(), "salt is boiled, not made in the hand");
    assert_eq!(crafting_at_hand(boil), None, "salt was made in the hand");

    let mut tray = Inventory::new();
    tray.put_in_slot(INPUT_SLOTS.start, crate::inventory::Stack::new(jug_of(Water::Fresh), 1));
    assert!(
        next_recipe(Kind::Campfire, &tray).is_none_or(|(_, row)| row.name != "boil salt"),
        "the river was loaded for salt"
    );
    let mut tray = Inventory::new();
    tray.put_in_slot(INPUT_SLOTS.start, crate::inventory::Stack::new(jug_of(Water::Salt), 1));
    assert_eq!(
        next_recipe(Kind::Campfire, &tray).map(|(_, row)| row.name),
        Some("boil salt"),
        "a jug of the sea on the fire is not loaded for salt"
    );
    assert_eq!(boil.output.0, BLOCK_SALT);
    assert_eq!(boil.returns, &[(BLOCK_JUG, 1)], "the jug is spent with the water");
}

#[test]
fn meat_and_fish_are_salted_by_hand_two_to_a_handful() {
    use crate::types::{BLOCK_RAW_FISH, BLOCK_SALT, BLOCK_SALTED_FISH, BLOCK_SALTED_MEAT};
    for (raw, salted, name) in [
        (BLOCK_RAW_MEAT, BLOCK_SALTED_MEAT, "salt meat"),
        (BLOCK_RAW_FISH, BLOCK_SALTED_FISH, "salt fish"),
    ] {
        let recipe = named(name);
        assert_eq!(recipe.station, Station::Hands, "{name} wants a station");
        let mut pack = Inventory::new();
        pack.add(raw, 2);
        assert!(!made(&mut pack, recipe, Heat::NONE), "{name} with no salt");
        pack.add(BLOCK_SALT, 1);
        assert!(made(&mut pack, recipe, Heat::NONE), "{name} refused");
        assert_eq!(pack.count(salted), 2);
        assert_eq!(pack.count(BLOCK_SALT), 0, "the salt was not spent");
        assert_eq!(pack.count(raw), 0);
    }
}

#[test]
fn steel_is_a_bar_carburised_in_a_kiln_and_the_edge_is_quenched_in_water() {
    use crate::types::{jug_of, BLOCK_STEEL_INGOT};
    let steel = named("steel");
    assert_eq!(steel.station, Station::Forge);
    let mut pack = Inventory::new();
    pack.add(BLOCK_IRON_INGOT, 2);
    pack.add(BLOCK_COAL, 4);
    assert!(
        !smelt(&mut pack, steel, crate::hearth::Kind::Bloomery),
        "the shaft's draught carburised a bar it should have burnt"
    );
    for _ in 0..2 {
        assert!(smelt(&mut pack, steel, crate::hearth::Kind::Kiln), "carburising in a kiln");
    }
    assert_eq!(pack.count(BLOCK_STEEL_INGOT), 2);

    pack.add(BLOCK_WORKED_STICK, 1);
    pack.add(BLOCK_SINEW, 2);
    pack.add(jug_of(crate::body::Water::Salt), 1);
    assert!(smelt(&mut pack, named("steel axe"), crate::hearth::Kind::Kiln), "quenching");
    let axe = pack
        .slots()
        .iter()
        .flatten()
        .find(|s| crate::types::block_kind(s.block) == BLOCK_IRON_AXE)
        .copied()
        .expect("no axe came out of the quench");
    assert!(crate::tools::is_hardened(axe.block), "the quench left the axe soft");
    assert_eq!(pack.count(BLOCK_JUG), 1, "the jug did not come back empty");
}

#[test]
fn birch_burns_to_charcoal_at_a_fire_as_oak_does() {
    let mut pack = Inventory::new();
    pack.add(BLOCK_BIRCH_LOG, 3);
    assert!(smelt(&mut pack, named("birch charcoal"), crate::hearth::Kind::Campfire));
    assert_eq!(pack.count(BLOCK_COAL), 1);
    assert_eq!(pack.count(BLOCK_BIRCH_LOG), 0);
}

#[test]
fn fat_wax_resin_and_tar_make_a_tarred_torch_and_never_tar_one_twice() {
    use crate::types::{is_tarred_torch, BLOCK_TAR, TARRED};
    let mut pack = Inventory::new();
    pack.add(BLOCK_STICK, 2);
    pack.add(BLOCK_FAT, 1);
    assert!(made(&mut pack, named("fat torch"), Heat::NONE));
    assert_eq!(pack.count(BLOCK_TORCH), 2);
    assert!(pack.slots().iter().flatten().all(|s| is_tarred_torch(s.block)), "tallow made a grass torch");
    // A made grass torch soaked after the fact...
    let mut pack = Inventory::new();
    pack.add(BLOCK_TORCH, 1);
    pack.add(BLOCK_RESIN, 1);
    assert!(made(&mut pack, named("resin torch"), Heat::NONE));
    assert_eq!(pack.block_in(0).map(is_tarred_torch), Some(true));
    // ...and a tarred one is never soaked again: the tar goes on the
    // grass torch beside it, or nowhere.
    let mut pack = Inventory::new();
    pack.add(BLOCK_TORCH | TARRED, 4);
    pack.add(BLOCK_TAR, 1);
    assert_eq!(possible_crafts(&pack, named("pitch torch")), 0, "tar was offered on torches already tarred");
    pack.add(BLOCK_TORCH, 4);
    assert!(made(&mut pack, named("pitch torch"), Heat::NONE));
    let tarred: u32 = pack.slots().iter().flatten().filter(|s| is_tarred_torch(s.block)).map(|s| s.count).sum();
    assert_eq!(tarred, 8, "the tar did not go on the grass torches");
    // The cheap rows stay cheap and short.
    for row in ["torch", "fungus torch", "rewad torch"] {
        assert!(!is_tarred_torch(named(row).output.0), "{row} makes a tarred torch out of grass");
    }
}

#[test]
fn a_sawn_log_is_six_boards_and_the_saw_comes_back_a_point_more_worn() {
    use crate::types::{BLOCK_COPPER_SAW, BLOCK_IRON_SAW, BLOCK_PINE_LOG, BLOCK_PINE_PLANKS};
    let mut pack = Inventory::new();
    pack.add(BLOCK_LOG, 1);
    pack.add(BLOCK_COPPER_SAW, 1);
    assert!(made(&mut pack, named("sawn planks"), Heat::NONE), "a log and a saw made nothing");
    assert_eq!(pack.count(BLOCK_PLANKS), 6, "a sawn log is not six boards");
    let saw = pack.slots().iter().flatten().find(|s| s.block == BLOCK_COPPER_SAW).expect("the saw was spent");
    assert_eq!(saw.wear(), 1, "sawing a log did not wear the saw");
    // Split with an axe it is four: the saw is the difference, and
    // the decision.
    let mut pack = Inventory::new();
    pack.add(BLOCK_LOG, 1);
    pack.add(BLOCK_STONE_AXE, 1);
    assert!(made(&mut pack, named("planks"), Heat::NONE));
    assert_eq!(pack.count(BLOCK_PLANKS), 4);
    // An iron saw does the copper saw's row, and a pine log is pine boards.
    let mut pack = Inventory::new();
    pack.add(BLOCK_PINE_LOG, 1);
    pack.add(BLOCK_IRON_SAW, 1);
    assert!(made(&mut pack, named("sawn pine"), Heat::NONE), "an iron saw would not saw");
    assert_eq!(pack.count(BLOCK_PINE_PLANKS), 6);
    assert_eq!(pack.count(BLOCK_PLANKS), 0, "a pine log was sawn into oak");
}

#[test]
fn a_log_is_felled_and_never_made() {
    // The mill `Station::Bench` refused, asked of every wood, and then the
    // stronger rule the owner made of it: no row makes a log at all. A log
    // of any wood comes off a tree; boards, sawn or split, are never glued
    // back into one. A row that did would be a beam, and every beam is
    // retired.
    let logs: Vec<_> = crate::wood::WOODS.iter().map(|wood| crate::types::block_kind(wood.log)).collect();
    for row in RECIPES.iter().filter(|r| !is_retired(r)) {
        assert!(!logs.contains(&crate::types::block_kind(row.output.0)), "\"{}\" makes a log", row.name);
    }
    for name in ["beam", "birch beam", "fir beam", "saxaul beam", "pine beam", "willow beam"] {
        assert!(is_retired(named(name)), "{name} is still made");
    }
    // ...and the saw still has its six boards out of a log of every wood,
    // which is what it is bought for.
    for wood in crate::wood::WOODS.iter() {
        let saw_row = RECIPES
            .iter()
            .find(|r| r.output.0 == wood.planks && r.inputs.iter().any(|&(b, _)| b == crate::types::BLOCK_COPPER_SAW))
            .unwrap_or_else(|| panic!("no sawn row for {}", crate::types::block_name(wood.log)));
        let mut pack = Inventory::new();
        pack.add(wood.log, 2);
        pack.add(crate::types::BLOCK_IRON_SAW, 1);
        while made(&mut pack, saw_row, Heat::NONE) {}
        assert_eq!(pack.count(wood.log), 0, "the saw would not take {}", crate::types::block_name(wood.log));
        assert_eq!(pack.count(wood.planks), 12, "two {} did not saw into twelve boards", crate::types::block_name(wood.log));
    }
}

#[test]
fn a_piece_begun_at_the_sawhorse_never_takes_a_finer_one_already_in_the_pack() {
    // Red before the fix: the piece was lifted back out of the pack by its
    // block, and a chair of the finest work already carried was the one
    // taken -- the plain one just made left in its place.
    use crate::quality::Quality;
    use crate::types::BLOCK_PINE_PLANKS;
    let bench = Heat::NONE.with_workshop(Station::Bench);
    let inputs = |pack: &mut Inventory| {
        pack.add(BLOCK_PINE_PLANKS, 2);
        pack.add(crate::types::BLOCK_FRAME, 1);
        pack.add(BLOCK_STICK, 2);
    };
    let mut first = Inventory::new();
    inputs(&mut first);
    let (chair, _, _) = begin_piece(&mut first, named("chair"), bench).expect("no chair");
    let fine = crate::inventory::Stack::new(chair, 1).with_quality(Quality::FINEST);
    let mut pack = Inventory::new();
    assert!(pack.put_in_slot(0, fine).is_none());
    inputs(&mut pack);
    begin_piece(&mut pack, named("chair"), bench).expect("no second chair");
    assert_eq!(pack.slots()[0], Some(fine), "the finest chair in the pack was taken for the plain one being made");
}

#[test]
fn a_piece_begun_at_the_sawhorse_is_of_the_wood_its_boards_were() {
    use crate::types::{furniture_wood, BLOCK_PINE_PLANKS};
    let pine = crate::wood::WOODS.iter().position(|wood| wood.planks == BLOCK_PINE_PLANKS).unwrap();
    let mut pack = Inventory::new();
    pack.add(BLOCK_PINE_PLANKS, 2);
    pack.add(crate::types::BLOCK_FRAME, 1);
    pack.add(BLOCK_STICK, 2);
    let bench = Heat::NONE.with_workshop(Station::Bench);
    let (piece, count, boards) = begin_piece(&mut pack, named("chair"), bench).expect("pine boards made no chair");
    assert_eq!((crate::types::block_kind(piece), count), (BLOCK_CHAIR, 1));
    assert_eq!(furniture_wood(piece), pine, "a chair of pine boards is not pine");
    assert_eq!(boards, BLOCK_PINE_PLANKS, "the offcut of a pine chair is not pine");
    assert_eq!(pack.count(piece), 0, "the piece stayed in the pack before the cut was judged");
    assert_eq!(pack.count(BLOCK_PINE_PLANKS), 0, "the boards were not spent");
    // ...and a pack that cannot pay is left as it was.
    let mut short = Inventory::new();
    short.add(BLOCK_PLANKS, 1);
    let was = short.clone();
    assert!(begin_piece(&mut short, named("chair"), bench).is_none());
    assert_eq!(short.count(BLOCK_PLANKS), was.count(BLOCK_PLANKS));
}

#[test]
fn a_blunt_chisel_makes_worse_work_than_a_sharp_one() {
    use crate::tools::{with_edge, BLUNTEST};
    use crate::types::BLOCK_BRONZE_CHISEL;
    let row = RECIPES.iter().find(|r| used_tool(r).is_some_and(|t| crate::types::block_kind(t) == crate::types::BLOCK_FLINT_CHISEL)).expect("no chisel row");
    let with = |chisel| {
        let mut pack = Inventory::new();
        pack.add(chisel, 1);
        tool_goodness(&pack, row)
    };
    assert!(
        with(with_edge(BLOCK_BRONZE_CHISEL, BLUNTEST)) < with(BLOCK_BRONZE_CHISEL),
        "the edge of a chisel does not reach the bench"
    );
}

/// **Every recipe keeps the index it had before the table was split by
/// station.** The index is a recipe's name on the wire and in a mod's
/// hands, and the split moved every row into another file; this is the list
/// the table was, read off it before anything moved. A new recipe goes on the
/// end, after the last name here -- a row inserted anywhere else turns this
/// red at the first name it pushed along.
#[test]
fn every_recipe_keeps_the_index_it_had_before_the_table_was_split() {
    const BEFORE: &[&str] = &[
        "planks",           // 0
        "beam",             // 1
        "split cobble",     // 2
        "mulch",            // 3
        "turf",             // 4
        "sand",             // 5
        "sticks",           // 6
        "cactus sticks",    // 7
        "thatch",           // 8
        "grass tuft",       // 9
        "knapped stone",    // 10
        "bound sticks",     // 11
        "flint knapping",   // 12
        "chest",            // 13
        "sifted gravel",    // 14
        "birch planks",     // 15
        "birch beam",       // 16
        "bundle leaves",    // 17
        "flint flakes",     // 18
        "worked stick",     // 19
        "knife head",       // 20
        "axe head",         // 21
        "pick head",        // 22
        "flint knife",      // 23
        "torch",            // 24
        "haft torch",       // 25
        "rewad torch",      // 26
        "fungus torch",     // 27
        "fungus rewad",     // 28
        "stone axe",        // 29
        "sinewed axe",      // 30
        "sinewed pick",     // 31
        "sinewed knife",    // 32
        "cord",             // 33
        "pegs",             // 34
        "wedged axe",       // 35
        "wedged pick",      // 36
        "flint spear",      // 37
        "poison spear",     // 38
        "poison bone",      // 39
        "poison copper",    // 40
        "poison bronze",    // 41
        "poison iron",      // 42
        "bone spear",       // 43
        "copper spear",     // 44
        "bronze spear",     // 45
        "iron spear",       // 46
        "stone pick",       // 47
        "copper ingot",     // 48
        "tin ingot",        // 49
        "bronze ingot",     // 50
        "iron bloom",       // 51
        "iron dust",        // 52
        "bog iron bloom",   // 53
        "wrought iron",     // 54
        "campfire",         // 55
        "reed fibre",       // 56
        "reed thatch",      // 57
        "cooked meat",      // 58
        "cook hare",        // 59
        "cook fowl",        // 60
        "cook bear",        // 61
        "cook wolf",        // 62
        "roast flesh",      // 63
        "boil salt",        // 64
        "salt meat",        // 65
        "salt fish",        // 66
        "roast grubs",      // 67
        "cook fish",        // 68
        "roast ribs",       // 69
        "standing torch",   // 70
        "fat torch",        // 71
        "fat rewad",        // 72
        "copper knife",     // 73
        "hoe casting",      // 74
        "shovel casting",   // 75
        "axe casting",      // 76
        "pick casting",     // 77
        "copper axe",       // 78
        "copper pick",      // 79
        "copper shovel",    // 80
        "copper hoe",       // 81
        "bronze knife",     // 82
        "bronze axe",       // 83
        "bronze pick",      // 84
        "iron knife",       // 85
        "iron axe",         // 86
        "iron pick",        // 87
        "charcoal",         // 88
        "kiln",             // 89
        "bricks",           // 90
        "clay mortar",      // 91
        "sand brickwork",   // 92
        "hoe",              // 93
        "bone hoe",         // 94
        "grind grain",      // 95
        "dough",            // 96
        "bread",            // 97
        "clay vessel",      // 98
        "fire vessel",      // 99
        "ingot mould",      // 100
        "fire mould",       // 101
        "bloomery",         // 102
        "melt nuggets",     // 103
        "drying rack",      // 104
        "hide cap",         // 105
        "hide tunic",       // 106
        "hide leggings",    // 107
        "hide boots",       // 108
        "straw bed",        // 109
        "bed",              // 110
        "stool",            // 111
        "chair",            // 112
        "table",            // 113
        "door",             // 114
        "barrel",           // 115
        "fur hood",         // 116
        "bear hood",        // 117
        "fur cloak",        // 118
        "bear cloak",       // 119
        "wool cap",         // 120
        "wool tunic",       // 121
        "wool leggings",    // 122
        "wool boots",       // 123
        "cloth",            // 124
        "cloth cap",        // 125
        "cloth tunic",      // 126
        "cloth trousers",   // 127
        "cloth wraps",      // 128
        "bronze helm",      // 129
        "br. cuirass",      // 130
        "br. greaves",      // 131
        "bronze boots",     // 132
        "iron helm",        // 133
        "iron cuirass",     // 134
        "iron greaves",     // 135
        "iron boots",       // 136
        "clay jug",         // 137
        "fire jug",         // 138
        "bare planks",      // 139
        "strip a log",      // 140
        "strip birch",      // 141
        "roast a root",     // 142
        "roast a pad",      // 143
        "bandage",          // 144
        "cloth bandages",   // 145
        "splint",           // 146
        "poultice",         // 147
        "sail",             // 148
        "cloth sail",       // 149
        "oar",              // 150
        "raft",             // 151
        "raw bricks",       // 152
        "fire bricks",      // 153
        "leaf poultice",    // 154
        "birch charcoal",   // 155
        "whetstone",        // 156
        "steel",            // 157
        "steel knife",      // 158
        "steel axe",        // 159
        "steel pick",       // 160
        "hone",             // 161
        "hone",             // 162
        "hone",             // 163
        "hone",             // 164
        "hone",             // 165
        "hone",             // 166
        "hone",             // 167
        "hone",             // 168
        "hone",             // 169
        "hone",             // 170
        "hone",             // 171
        "hone",             // 172
        "hone",             // 173
        "hone",             // 174
        "fir planks",       // 175
        "fir beam",         // 176
        "saxaul planks",    // 177
        "saxaul beam",      // 178
        "fir charcoal",     // 179
        "saxaul coal",      // 180
        "nails",            // 181
        "pegged frame",     // 182
        "nailed frame",     // 183
        "nailed chest",     // 184
        "fish trap",        // 185
        "copper hooks",     // 186
        "fishing rod",      // 187
        "porridge",         // 188
        "cane frame",       // 189
        "wax torch",        // 190
        "wax rewad",        // 191
        "cane rod",         // 192
        "pine planks",      // 193
        "pine beam",        // 194
        "pine charcoal",    // 195
        "willow planks",    // 196
        "willow beam",      // 197
        "willow coal",      // 198
        "moss dressing",    // 199
        "workbench",        // 200
        "mason block",      // 201
        "potter's wheel",   // 202
        "leather bench",    // 203
        "bench frame",      // 204
        "quern flour",      // 205
        "ashlar",           // 206
        "split hones",      // 207
        "thrown vessel",    // 208
        "thrown jug",       // 209
        "cut cap",          // 210
        "cut tunic",        // 211
        "cut leggings",     // 212
        "cut boots",        // 213
        "plank stairs",     // 214
        "stone stairs",     // 215
        "roof tiles",       // 216
        "tiled roof",       // 217
        "thatch roof",      // 218
        "thatched roof",    // 219
        "branch roofing",   // 220
        "branch roof",      // 221
        "pit prop",         // 222
        "stakes",           // 223
        "planter",          // 224
        "window lattice",   // 225
        "stone hammer",     // 226
        "bronze hammer",    // 227
        "iron hammer",      // 228
        "flint chisel",     // 229
        "bronze chisel",    // 230
        "anvil",            // 231
        "pared door",       // 232
        "pared chair",      // 233
        "pared table",      // 234
        "pared bed",        // 235
        "dressed ashlar",   // 236
        "struck hones",     // 237
        "fishing fly",      // 238
        "hide rucksack",    // 239
        "sewn rucksack",    // 240
        "pinched bowl",     // 241
        "thrown bowl",      // 242
        "fire bowl",        // 243
        "shell bowl",       // 244
        "blown egg",        // 245
        "stew in bowls",    // 246
        "hide frame",       // 247
        "cairn",            // 248
        "water compass",    // 249
        "stall",            // 250
        "pack earth",       // 251
        "pack sand",        // 252
        "pack gravel",      // 253
        "pack clay",        // 254
        "heap chips",       // 255
        "burn limestone",   // 256
        "burn chalk",       // 257
        "lime mortar",      // 258
        "daub",             // 259
        "cob",              // 260
        "copper saw",       // 261
        "bronze saw",       // 262
        "iron saw",         // 263
        "sawn planks",      // 264
        "sawn birch",       // 265
        "sawn fir",         // 266
        "sawn saxaul",      // 267
        "sawn pine",        // 268
        "sawn willow",      // 269
        "sawhorse",         // 270
        "honing stone",     // 271
        "hone",             // 272
        "hone",             // 273
        "hone",             // 274
        "hone",             // 275
        "saddle",           // 276
        "saddlebags",       // 277
        "rough saddle",     // 278
        "rough bags",       // 279
        "lean-to",          // 280
        "press cheese",     // 281
        "set mead",         // 282
        "pemmican",         // 283
        "distil tar",       // 284
        "tar coat",         // 285
        "snare",            // 286
        "pit cover",        // 287
        "salt pan",         // 288
        "snowshoes",        // 289
        "nettle cloth",     // 290
        "cook mussels",     // 291
        "cook crab",        // 292
        "haystack",         // 293
        "map",              // 294
        "cut map",          // 295
        "herb poultice",    // 296
        "tumbleweed tow",   // 297
        "bow",              // 298
        "composite bow",    // 299
        "flint points",     // 300
        "bone points",      // 301
        "copper points",    // 302
        "bronze points",    // 303
        "iron points",      // 304
        "flint arrows",     // 305
        "bone arrows",      // 306
        "copper arrows",    // 307
        "bronze arrows",    // 308
        "iron arrows",      // 309
        "venom flint",      // 310
        "venom bone",       // 311
        "venom copper",     // 312
        "venom bronze",     // 313
        "venom iron",       // 314
        "wooden shield",    // 315
        "hide shield",      // 316
        "bound shield",     // 317
        "club",             // 318
        "hide bundle",      // 319
        "lidded pot",       // 320
        "hone",             // 321
        "hone",             // 322
        "hone",             // 323
        "hone",             // 324
        "hone",             // 325
        "hone",             // 326
        "hone",             // 327
        "hone",             // 328
        "hone",             // 329
        "hone",             // 330
        "hone",             // 331
        "hone",             // 332
        "hone",             // 333
        "hone",             // 334
        "hone",             // 335
        "hone",             // 336
        "hone",             // 337
        "hone",             // 338
        "tallow dip",       // 339
        "resin torch",      // 340
        "pitch torch",      // 341
        "burn shells",      // 342
        "burn starfish",    // 343
        "seagrass roof",    // 344
        "seagrass bed",     // 345
    ];
    assert!(RECIPES.len() >= BEFORE.len(), "the table lost rows: {} where there were {}", RECIPES.len(), BEFORE.len());
    for (index, name) in BEFORE.iter().enumerate() {
        assert_eq!(RECIPES[index].name, *name, "recipe {index} is not the one it was");
    }
}

/// **"Ready" has to mean the thing made will fit.** `feasibility` checks
/// the room for `recipe.output` as a *plain* stack of the row's own id
/// (`has_room_for` matches on the block alone, and the dry run lands it with
/// `add`), while `craft_made` lands a *judged* one -- `with_quality`, which
/// `add_worn` refuses to merge with a plain stack -- in the wood or rock of
/// what went in (`in_wood_of`, `in_rock_of`). So a full pack whose only room
/// is a part-stack of the same thing made on another day passes the check,
/// spends the inputs, and `add_worn`'s remainder is dropped on the floor of
/// `craft_made` (its answer is never read): the meal, the arrows or the
/// bricks are simply gone.
#[test]
fn a_craft_the_pack_is_ready_for_never_loses_what_it_makes() {
    use crate::inventory::Stack;
    let fillers = [BLOCK_STONE, BLOCK_DIRT, BLOCK_SAND, BLOCK_GRAVEL, BLOCK_CLAY];
    let mut lost = Vec::new();
    for recipe in RECIPES {
        if recipe.station.is_hearth() || crate::types::stack_limit(recipe.output.0) < 2 {
            continue;
        }
        let output_kind = block_kind(recipe.output.0);
        let touches = |block: BlockId| {
            let kind = block_kind(block);
            kind == output_kind
                || recipe.inputs.iter().any(|&(b, _)| block_kind(b) == kind)
                || recipe.returns.iter().any(|&(b, _)| block_kind(b) == kind)
        };
        if recipe.inputs.iter().any(|&(b, _)| block_kind(b) == output_kind) {
            continue;
        }
        let Some(&filler) = fillers.iter().find(|&&f| !touches(f)) else { continue };

        // Every input with one to spare, so no input's slot frees up; one
        // of the thing made, made another day (plain); and every other
        // square full of something else.
        let mut pack = Inventory::new();
        for &(block, amount) in recipe.inputs {
            pack.add(block, amount + 1);
        }
        let Some(free) = pack.slots().iter().position(|s| s.is_none()) else { continue };
        pack.put_in_slot(free, Stack::new(recipe.output.0, 1));
        while let Some(empty) = pack.slots().iter().position(|s| s.is_none()) {
            pack.put_in_slot(empty, Stack::new(filler, crate::types::stack_limit(filler)));
        }
        if !feasibility(&pack, recipe, ANYWHERE).is_ready() {
            continue;
        }
        let before = pack.count(recipe.output.0);
        let crafted = craft_made(&mut pack, recipe, ANYWHERE, Attempt::Succeeds, crate::quality::Quality::FINEST);
        let after = pack.count(recipe.output.0);
        if crafted == Crafted::Made && after != before + recipe.output.1 {
            lost.push(format!("{} ({} made, {} landed)", recipe.name, recipe.output.1, after.saturating_sub(before)));
        }
    }
    assert!(lost.is_empty(), "the pack was ready, the inputs were spent, and the output vanished: {lost:?}");
}

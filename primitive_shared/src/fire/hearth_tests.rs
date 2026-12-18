use super::*;

use crate::inventory::Stack;
use crate::types::{BLOCK_COAL, BLOCK_COOKED_MEAT, BLOCK_LOG, BLOCK_RAW_MEAT, BLOCK_STONE};

fn loaded(slots: &[(usize, BlockId, u32)]) -> Inventory {
    let mut inventory = Inventory::new();
    for &(slot, block, count) in slots {
        inventory.put_in_slot(slot, Stack::new(block, count));
    }
    inventory
}

#[test]
fn the_slots_do_not_overlap_and_fit_the_inventory() {
    const { assert!(INPUT_SLOTS.end <= FUEL_SLOT) };
    const { assert!(FUEL_SLOT < OUTPUT_SLOTS.start) };
    const { assert!(OUTPUT_SLOTS.end == ASH_SLOT) };
    const { assert!(ASH_SLOT + 1 == USED_SLOTS) };
    const { assert!(USED_SLOTS <= crate::inventory::SLOTS) };
}

#[test]
fn nothing_may_be_put_into_the_output_or_the_ash() {
    for slot in OUTPUT_SLOTS.chain(ASH_SLOT..ASH_SLOT + 1) {
        assert!(!accepts(slot, BLOCK_STONE));
        assert!(!accepts(slot, BLOCK_COAL), "even fuel");
        assert!(!accepts(slot, crate::types::BLOCK_ASH), "even ash, in slot {slot}");
    }
}

#[test]
fn the_fuel_slot_takes_fuel_and_nothing_else() {
    assert!(accepts(FUEL_SLOT, BLOCK_COAL));
    assert!(accepts(FUEL_SLOT, BLOCK_LOG));
    assert!(!accepts(FUEL_SLOT, BLOCK_STONE));
    // ...and the input slots take whatever, including fuel: coal is
    // an ingredient of every smelt in the game.
    assert!(accepts(0, BLOCK_COAL));
    assert!(accepts(0, BLOCK_STONE));
}

#[test]
fn a_hearth_makes_the_thing_it_was_loaded_for_rather_than_the_cheapest_one() {
    // **A hearth has no recipe picker.** What the player wants is
    // said entirely by what they put in it, so this is the whole of
    // the conversation -- and for two versions it answered the wrong
    // half of it.
    //
    // The table runs cheapest-first inside a family, and a knife's
    // ingredients are a strict subset of a pick's. Taking the first
    // match therefore meant a kiln loaded with three copper ingots,
    // a haft and a strap made a *knife* and spent the haft and strap
    // doing it. The copper pick could not be made at all -- and it
    // is the only tool that touches iron ore, so the iron age was
    // shut. The same shadow covered every piece of armour but the
    // two helms: twelve recipes in the table that nothing in the
    // world could reach.
    use crate::types::*;
    let forge = |blocks: &[(BlockId, u32)]| {
        let mut fire = Inventory::new();
        for &(block, count) in blocks {
            fire.add_within(INPUT_SLOTS, block, count);
        }
        fire
    };
    let makes = |kind: Kind, fire: &Inventory| {
        next_recipe(kind, fire).map(|(_, recipe)| recipe.output.0)
    };

    // **The castings, one rung at a time**, which is where the tool
    // family lives now: a kiln pours a head and a person hafts it
    // (see the copper bench in `crafting`). What comes out is what
    // the metal in the tray was enough for, exactly as before -- the
    // ladder moved from finished tools to the pieces they are made
    // of, and the shadowing rule did not change at all.
    let pour = [(BLOCK_VESSEL, 1), (BLOCK_MOULD, 1)];
    for (ingots, wanted) in [
        (1, BLOCK_COPPER_SHOVEL_HEAD),
        (2, BLOCK_COPPER_AXE_HEAD),
        (3, BLOCK_COPPER_PICK_HEAD),
    ] {
        let mut load = vec![(BLOCK_COPPER_INGOT, ingots)];
        load.extend_from_slice(&pour);
        assert_eq!(
            makes(Kind::Kiln, &forge(&load)),
            Some(wanted),
            "{ingots} copper ingots made the wrong thing"
        );
    }
    // ...and the hoe blade, the one casting poured without a
    // crucible: a finger of metal straight into the mould. That is
    // *why* it is drawn that way -- two castings asking for the same
    // load would be one casting, with the second unreachable for
    // ever.
    assert_eq!(
        makes(Kind::Kiln, &forge(&[(BLOCK_COPPER_INGOT, 1), (BLOCK_MOULD, 1)])),
        Some(BLOCK_COPPER_HOE_HEAD),
        "a mould and one ingot made the wrong thing"
    );
    // The knife stays whole, and is still the plainest thing a kiln
    // makes. See its recipe for why a blade is beaten rather than
    // cast.
    assert_eq!(
        makes(
            Kind::Kiln,
            &forge(&[
                (BLOCK_COPPER_INGOT, 1),
                (BLOCK_WORKED_STICK, 1),
                (BLOCK_SINEW, 1)
            ])
        ),
        Some(BLOCK_COPPER_KNIFE),
        "a haft, a sinew and an ingot made the wrong thing"
    );

    // ...and the armour family, whose four rungs are not in cost
    // order in the table, so this is the case that says the rule is
    // about *what is asked for* rather than about the row number.
    for (ingots, leather, wanted) in [
        (2, 1, BLOCK_BRONZE_HELM),
        (3, 1, BLOCK_BRONZE_BOOTS),
        (4, 1, BLOCK_BRONZE_GREAVES),
        (5, 2, BLOCK_BRONZE_CUIRASS),
    ] {
        assert_eq!(
            makes(
                Kind::Bloomery,
                &forge(&[(BLOCK_BRONZE_INGOT, ingots), (BLOCK_LEATHER, leather)])
            ),
            Some(wanted),
            "{ingots} bronze and {leather} leather made the wrong thing"
        );
    }
}

#[test]
fn the_only_recipes_that_shadow_each_other_are_the_ones_that_should() {
    // The other half of the rule: passing a recipe over is only safe
    // where the two loads are genuinely comparable. A hearth that
    // preferred whatever was *dearest* would make a crucible out of
    // the clay somebody meant for bricks.
    //
    // So the shadowing has to stay confined to the families it was
    // written for -- tools and armour, where one rung really is the
    // next rung with more metal in it. This is the list, and anything
    // that joins it has to say so here.
    //
    // Per hearth, because that is how `next_recipe` asks: a recipe
    // is only ever passed over for one the *same fire* could run, so
    // a bloomery row can never shadow something a campfire makes.
    let mut shadowed: Vec<&str> = Vec::new();
    for kind in [Kind::Campfire, Kind::Kiln, Kind::Bloomery] {
        for plainer in RECIPES.iter().filter(|r| kind.runs(r.station)) {
            if RECIPES
                .iter()
                .filter(|r| kind.runs(r.station))
                .any(|richer| asks_for_more(richer, plainer))
            {
                shadowed.push(plainer.name);
            }
        }
    }
    shadowed.sort_unstable();
    shadowed.dedup();
    // Five ladders -- three of tools and two of armour -- and what
    // is shadowed is every rung of each but its top. Nothing outside
    // them, which is the property that matters: no smelt, no
    // firing, no cooking and no tanning is comparable with anything
    // else, so none of them changed at all.
    //
    // **Copper's ladder is the four castings now**, not the finished
    // tools: a copper axe is hafted by hand and a hearth never sees
    // it. Same relation, one step earlier in the chain -- see the
    // copper bench in `crafting`, where the loads were chosen to
    // make exactly this ladder, because a hearth infers its recipe
    // from what is in the tray and two equal loads are one recipe.
    // The copper knife is off the list for the same reason it used
    // to be on it: what shadowed it was the copper axe.
    //
    // **And one entry here is not a ladder at all**, which is the
    // first time that has been true and is worth saying out loud:
    // the *bronze ingot* shadows the pick casting. Three copper, a
    // crucible and a mould is what a pick head costs; the same load
    // with a lump of tin in it is bronze. They are comparable
    // because they are the same pour with one thing added, and the
    // answer the hearth gives is the right one -- nobody drops tin
    // in the fire by accident, and a tray with tin in it is a tray
    // that meant bronze. To cast a pick head, do not put tin in it.
    // **And "boil salt" is shadowed by the rows that want a jug and more**
    // -- the dough and the porridge. That is the right answer too: a tray
    // with flour and a jug in it meant bread, and nobody loads a fire with
    // supper and a jug of the sea to get salt out of it.
    // **And "cooked meat" and "roast a root" are shadowed by the stew**,
    // for the same reason: a tray with a haunch, a root, a jug of water
    // and two bowls in it is a tray that meant stew. To roast them, leave
    // the bowls out -- which is the whole decision `types::BLOCK_STEW` is
    // about, made by what the player puts on the fire.
    assert_eq!(
        shadowed,
        [
            "axe casting",
            "boil salt",
            "br. greaves",
            "bronze axe",
            "bronze boots",
            // **The smith's own two, and their ladder is "add a
            // lashing".** A hammer and a chisel are driven into their
            // hafts and nothing is tied round them (see the rows in
            // `crafting`), so their loads are the metal tools' loads with
            // the sinew left out -- and a tray with sinew in it is a tray
            // that meant an edge. One bar and a haft is a chisel; add a
            // tendon and it is a knife. Two bars and a haft is a hammer;
            // add a tendon and it is an axe. That is the right answer
            // every time: nobody drops a tendon in a fire by accident.
            "bronze chisel",
            "bronze hammer",
            "bronze helm",
            "bronze knife",
            "cooked meat",
            // A copper bar alone is hooks, on the nails' terms: a bar with
            // a haft, a mould or a crucible beside it is what those were
            // for. See the "copper hooks" row in `crafting`.
            "copper hooks",
            "hoe casting",
            "iron axe",
            "iron boots",
            "iron greaves",
            // ...and the iron hammer, shadowed by the iron axe for the
            // reason the bronze one is shadowed by the bronze axe.
            "iron hammer",
            "iron helm",
            "iron knife",
            // A bar alone is nails, and a bar with anything else in the
            // tray is what the anything was for: the foot of the iron
            // ladder, on purpose. See the "nails" row in `crafting`.
            "nails",
            "pick casting",
            // **...and the porridge, by the porridge with butter in it**
            // (`churn`): a tray with millet, a jug and a pat of butter in it
            // meant the buttered pot. To boil it plain, leave the butter out.
            "porridge",
            "roast a root",
            "shovel casting",
            // The steeled tools are a ladder of their own, the iron
            // ones' shape with steel bars and a jug of water in it.
            "steel axe",
            "steel knife",
        ]
    );
    // Nothing shadows itself, and the relation cannot point both
    // ways -- either would make which batch runs depend on the order
    // the check happened to walk the table in.
    for a in RECIPES {
        assert!(!asks_for_more(a, a), "{} shadows itself", a.name);
        for b in RECIPES {
            assert!(
                !(asks_for_more(a, b) && asks_for_more(b, a)),
                "{} and {} shadow each other",
                a.name,
                b.name
            );
        }
    }
}

#[test]
fn a_campfire_cooks_meat_and_a_kiln_does_not_melt_iron() {
    let meat = loaded(&[(0, BLOCK_RAW_MEAT, 3)]);
    let (_, recipe) = next_recipe(Kind::Campfire, &meat).expect("a campfire cooks meat");
    assert_eq!(recipe.output.0, BLOCK_COOKED_MEAT);

    // The ladder, checked at its two edges: a campfire runs nothing
    // that needs a kiln, and only a bloomery wins iron.
    assert!(!Kind::Campfire.runs(Station::Forge));
    assert!(!Kind::Kiln.runs(Station::Bloomery));
    assert!(Kind::Kiln.runs(Station::Heat), "a kiln is still a fire");
}

#[test]
fn what_is_in_the_output_is_not_an_ingredient() {
    // The whole reason the slots have ranges. Cooked meat sitting in
    // the output must not be counted as raw meat's neighbour, and
    // fuel in the fuel slot must not be smelted -- a hearth that ate
    // its own results would empty its output tray for ever.
    let mut inventory = loaded(&[(FUEL_SLOT, BLOCK_COAL, 8), (5, BLOCK_RAW_MEAT, 4)]);
    assert!(
        next_recipe(Kind::Campfire, &inventory).is_none(),
        "it cooked what was in the fuel and output slots"
    );
    inventory.put_in_slot(0, Stack::new(BLOCK_RAW_MEAT, 1));
    assert!(next_recipe(Kind::Campfire, &inventory).is_some());
}

#[test]
fn a_full_output_stops_it_rather_than_losing_the_result() {
    let inventory = loaded(&[
        (0, BLOCK_RAW_MEAT, 4),
        (5, BLOCK_STONE, crate::inventory::MAX_STACK),
        (6, BLOCK_STONE, crate::inventory::MAX_STACK),
    ]);
    assert!(
        next_recipe(Kind::Campfire, &inventory).is_none(),
        "it started a batch it had nowhere to put"
    );
}

#[test]
fn running_a_batch_moves_exactly_what_the_recipe_says() {
    let mut inventory = loaded(&[(0, BLOCK_RAW_MEAT, 3)]);
    let (_, recipe) = next_recipe(Kind::Campfire, &inventory).unwrap();
    assert!(complete(&mut inventory, recipe));
    assert_eq!(
        inventory.count_within(INPUT_SLOTS, BLOCK_RAW_MEAT),
        3 - recipe.inputs[0].1
    );
    assert_eq!(
        inventory.count_within(OUTPUT_SLOTS, recipe.output.0),
        recipe.output.1
    );
}

#[test]
fn the_crucible_stays_in_the_fire() {
    // The apparatus goes back into the input slots, so a hearth
    // loaded with a pot, a mould, ore and charcoal smelts batch
    // after batch without a player shuttling the pot back across the
    // screen between each one.
    use crate::types::{BLOCK_COPPER_ORE, BLOCK_MOULD, BLOCK_VESSEL};
    // Three smelts' worth: three ore and two charcoal a pour.
    let mut inventory = loaded(&[
        (0, BLOCK_COPPER_ORE, 9),
        (1, BLOCK_COAL, 6),
        (2, BLOCK_VESSEL, 1),
        (3, BLOCK_MOULD, 1),
    ]);
    for batch in 0..3 {
        let (_, recipe) = next_recipe(Kind::Campfire, &inventory)
            .unwrap_or_else(|| panic!("nothing to smelt on batch {batch}"));
        assert!(complete(&mut inventory, recipe));
        assert_eq!(
            inventory.count_within(INPUT_SLOTS, BLOCK_VESSEL),
            1,
            "the crucible left the fire after batch {batch}"
        );
        assert_eq!(inventory.count_within(INPUT_SLOTS, BLOCK_MOULD), 1);
    }
    assert_eq!(
        inventory.count_within(OUTPUT_SLOTS, crate::types::BLOCK_COPPER_INGOT),
        3
    );
}

#[test]
fn a_batch_whose_ingredients_went_away_does_not_run() {
    // A player can empty the input slots while it cooks; the tick
    // that finishes the batch is not the tick that started it.
    let mut inventory = loaded(&[(0, BLOCK_RAW_MEAT, 3)]);
    let (_, recipe) = next_recipe(Kind::Campfire, &inventory).unwrap();
    inventory.take_within(INPUT_SLOTS, BLOCK_RAW_MEAT, 3);
    assert!(!complete(&mut inventory, recipe));
    assert!(inventory.is_empty(), "it produced something out of nothing");
}

#[test]
fn every_recipe_for_a_fire_can_be_run_by_some_hearth() {
    // The rule that keeps the two tables honest now that the player
    // cannot run these at all: a recipe whose station no hearth
    // serves is a recipe nobody can ever make.
    for recipe in RECIPES {
        if !recipe.station.is_hearth() {
            continue;
        }
        assert!(
            [Kind::Campfire, Kind::Kiln, Kind::Bloomery]
                .iter()
                .any(|kind| kind.runs(recipe.station)),
            "'{}' needs a station no hearth is",
            recipe.name
        );
    }
}

/// Every id a block can have, stripped of its variant.
fn every_block() -> impl Iterator<Item = BlockId> {
    (0..(1u32 << crate::types::VARIANT_SHIFT)).map(|id| id as BlockId)
}

const HEARTHS: [Kind; 3] = [Kind::Campfire, Kind::Kiln, Kind::Bloomery];

#[test]
fn everything_that_burns_says_how_hot_as_well_as_how_long() {
    // A fuel with a burn time and no temperature is a fuel the fire
    // takes and cannot heat on; the other way round, a fuel the slot
    // refuses that the fire would have burned hot.
    for block in every_block() {
        assert_eq!(
            fuel_seconds(block).is_some(),
            fuel_degrees(block).is_some(),
            "block {block} burns for a time or at a heat, and not both"
        );
    }
}

#[test]
fn a_wet_pot_in_the_kiln_can_crack_and_a_dry_one_never_does() {
    use crate::types::{BLOCK_BRICK, BLOCK_BRICK_RAW};
    let row = RECIPES.iter().find(|r| r.inputs == [(BLOCK_BRICK_RAW, 4)]).expect("the brick row");
    let batch = |raw: BlockId, rolls: &[f32]| {
        let mut kiln = Inventory::new();
        kiln.put_in_slot(0, Stack::new(raw, 4));
        let mut rolls = rolls.iter().copied();
        let cracked = complete_fired(&mut kiln, row, None, || rolls.next().unwrap_or(0.99)).expect("the batch ran");
        (cracked, kiln.count_within(OUTPUT_SLOTS, BLOCK_BRICK))
    };
    // Wet: two of the four rolls land under a half, and two bricks come out.
    assert_eq!(batch(BLOCK_BRICK_RAW, &[0.1, 0.9, 0.3, 0.7]), (2, 2));
    // Bone-dry: the same dice crack nothing.
    let dry = crate::clay::with_dryness(BLOCK_BRICK_RAW, crate::clay::Dryness::BoneDry);
    assert_eq!(batch(dry, &[0.1, 0.9, 0.3, 0.7]), (0, 4));
    // ...and the rolls a wet batch needs are not all bad luck: a batch
    // whose dice all land high comes out whole, wet or not.
    assert_eq!(batch(BLOCK_BRICK_RAW, &[0.9; 4]), (0, 4));
}

#[test]
fn green_wood_cooks_supper_and_fires_no_pot() {
    // The seasoning decision, in the hearth's numbers: a log off the
    // stump is fuel for supper and not for the kiln, in any hearth, and
    // the same log seasoned fires a pot in a kiln.
    for wood in crate::wood::WOODS {
        let green = crate::wood::green(wood.log);
        for kind in HEARTHS {
            let heat = kind.reaches(green).expect("a green log is still fuel");
            assert!(heat >= COOKING_C, "green {} cannot cook in a {kind:?}", crate::types::block_name(wood.log));
            assert!(
                heat < FIRING_C,
                "green {} reaches {heat} in a {kind:?}, enough to fire a pot",
                crate::types::block_name(wood.log)
            );
        }
        assert!(
            fuel_seconds(green) < fuel_seconds(wood.log),
            "green {} burns as long as seasoned",
            crate::types::block_name(wood.log)
        );
    }
    assert!(Kind::Kiln.reaches(BLOCK_LOG).is_some_and(|heat| heat >= FIRING_C), "seasoned oak no longer fires a pot");
}

#[test]
fn every_batch_a_hearth_runs_names_a_heat_some_fire_can_reach() {
    // A recipe with no temperature would run at none, and one whose
    // temperature no fuel in any hearth that runs it can reach is a
    // recipe the heat has quietly taken out of the game.
    let hottest = |kind: Kind| {
        every_block()
            .filter_map(|fuel| kind.reaches(fuel))
            .fold(0.0f32, f32::max)
    };
    for recipe in RECIPES.iter().filter(|r| r.station.is_hearth()) {
        let needs = needs_degrees(recipe)
            .unwrap_or_else(|| panic!("'{}' does not say how hot it wants the fire", recipe.name));
        assert!(
            HEARTHS
                .iter()
                .any(|&kind| kind.runs(recipe.station) && hottest(kind) >= needs),
            "'{}' wants {needs} and no hearth that runs it gets that hot",
            recipe.name
        );
    }
}

#[test]
fn molten_metal_wants_charcoal_whatever_the_hearth() {
    // **The line the fuel table is drawn to.** Everything that pours
    // copper -- ingots, castings, the bronze that is copper with tin in
    // it -- wants charcoal in the fuel slot, in every hearth that can
    // run it. If sticks in a kiln could do it, the charcoal chain is
    // three logs for nothing.
    use crate::types::BLOCK_COAL;
    for recipe in RECIPES.iter().filter(|r| r.station.is_hearth()) {
        let needs = needs_degrees(recipe).expect("every hearth recipe has a heat");
        if needs < COPPER_MELTS_C {
            continue;
        }
        for kind in HEARTHS.into_iter().filter(|kind| kind.runs(recipe.station)) {
            for fuel in every_block().filter(|&b| is_fuel(b) && block_kind(b) != BLOCK_COAL) {
                let heat = kind.reaches(fuel).expect("a fuel");
                assert!(
                    heat < needs,
                    "a {} on block {fuel} reaches {heat}, enough for '{}' without charcoal",
                    kind.name(),
                    recipe.name
                );
            }
        }
        assert!(
            HEARTHS.iter().any(|&kind| kind.runs(recipe.station)
                && kind.reaches(BLOCK_COAL).is_some_and(|heat| heat >= needs)),
            "'{}' cannot be made even on charcoal",
            recipe.name
        );
    }
}

#[test]
fn a_campfire_on_anything_but_charcoal_cooks_supper_and_never_chars_it() {
    // The other half of the decision the fuel slot is: wood is for
    // eating, charcoal is for metal, and the fire that is good at one
    // is bad at the other.
    use crate::types::BLOCK_COAL;
    for fuel in every_block().filter(|&b| is_fuel(b) && block_kind(b) != BLOCK_COAL) {
        let heat = Kind::Campfire.reaches(fuel).expect("a fuel");
        assert!(heat >= COOKING_C, "block {fuel} burns at {heat}, too cool to cook on");
        assert!(heat < CHAR_C, "block {fuel} burns at {heat} and chars the supper");
    }
    assert!(
        Kind::Campfire.reaches(BLOCK_COAL).is_some_and(|heat| heat >= CHAR_C),
        "a charcoal fire is a safe place to leave supper, and the choice is gone"
    );
}

#[test]
fn a_kiln_fires_pottery_on_what_a_bog_gives_it() {
    // Peat is the fuel of the place with no trees, and a kiln built
    // there has to be able to make the pot the copper is melted in.
    use crate::types::{BLOCK_BIRCH_LOG, BLOCK_DRIED_PEAT, BLOCK_LOG};
    for fuel in [BLOCK_DRIED_PEAT, BLOCK_LOG, BLOCK_BIRCH_LOG] {
        let heat = Kind::Kiln.reaches(fuel).expect("a fuel");
        assert!(heat >= FIRING_C, "a kiln on block {fuel} reaches {heat}, short of a pot");
    }
}

#[test]
fn boiling_makes_pond_water_safe_and_leaves_the_sea_salt() {
    use crate::body::Water;
    use crate::types::{jug_of, vessel_water};
    assert_eq!(boils_into(jug_of(Water::Standing)), Some(jug_of(Water::Fresh)));
    assert_eq!(boils_into(jug_of(Water::Salt)), None, "boiling took the salt out of the sea");
    assert_eq!(boils_into(jug_of(Water::Fresh)), None, "fresh water has nothing to boil off");
    assert_eq!(boils_into(BLOCK_STONE), None);

    // In place: the jug is where it was put, and is river water now.
    let mut fire = loaded(&[(2, jug_of(Water::Standing), 1)]);
    assert!(matches!(next_batch(Kind::Campfire, &fire), Some(Batch::Boil)));
    assert!(boil(&mut fire));
    assert_eq!(fire.block_in(2).map(vessel_water), Some(Water::Fresh));
    assert!(next_batch(Kind::Campfire, &fire).is_none(), "it would boil fresh water for ever");
    assert!(!boil(&mut fire));

    // ...and it waits behind the steaks it was put in beside.
    let mut supper = loaded(&[(0, BLOCK_RAW_MEAT, 2), (1, jug_of(Water::Standing), 1)]);
    assert!(matches!(next_batch(Kind::Campfire, &supper), Some(Batch::Recipe(_))));
    supper.take_within(INPUT_SLOTS, BLOCK_RAW_MEAT, 2);
    assert!(matches!(next_batch(Kind::Campfire, &supper), Some(Batch::Boil)));
}

#[test]
fn food_left_in_the_tray_at_orange_heat_chars_a_piece_at_a_time() {
    let mut fire = loaded(&[(OUTPUT_SLOTS.start, BLOCK_COOKED_MEAT, 3)]);
    assert!(!is_charring(&fire, CHAR_C - 1.0), "a wood fire burnt the supper");
    assert!(is_charring(&fire, CHAR_C));

    assert!(char_one(&mut fire));
    assert_eq!(fire.count_within(OUTPUT_SLOTS, BLOCK_COOKED_MEAT), 2, "it took the whole stack");
    assert_eq!(fire.block_in(ASH_SLOT), Some(crate::types::BLOCK_ASH));

    // Metal in the tray is not supper, and does not burn.
    let ingots = loaded(&[(OUTPUT_SLOTS.start, crate::types::BLOCK_COPPER_INGOT, 3)]);
    assert!(!is_charring(&ingots, 1500.0), "an ingot charred");
    // Neither does what is still raw: it is cooking, not waiting.
    let raw = loaded(&[(0, BLOCK_RAW_MEAT, 3)]);
    assert!(!is_charring(&raw, 1500.0), "raw meat in the ingredients charred");
}

#[test]
fn the_heat_colours_climb_in_order_and_start_where_terrafirmacraft_starts_them() {
    for pair in Glow::ALL.windows(2) {
        assert!(pair[0].starts_at() < pair[1].starts_at(), "{pair:?} out of order");
    }
    for glow in Glow::ALL.into_iter().skip(1) {
        assert_eq!(Glow::of(glow.starts_at()), glow);
    }
    assert_eq!(Glow::of(0.0), Glow::Cold);
    assert_eq!(Glow::of(f32::NAN), Glow::Cold);
    // The two lines the rest of the fire is drawn against.
    assert_eq!(Glow::of(CHAR_C), Glow::Orange, "food chars somewhere other than orange");
    assert_eq!(Glow::of(COOKING_C), Glow::Hot);
}

fn a_row_making(output: BlockId) -> &'static Recipe {
    RECIPES
        .iter()
        .find(|r| r.station.is_hearth() && block_kind(r.output.0) == output)
        .unwrap_or_else(|| panic!("no hearth row makes {output}"))
}

#[test]
fn a_bloom_is_an_evening_and_supper_is_not() {
    // The order the batches take is the order the work took: a steak,
    // a burn of charcoal, a pot, a bloom. When every batch in a hearth
    // was one number, charcoal came off a campfire as fast as supper.
    use crate::types::{BLOCK_IRON_BLOOM, BLOCK_VESSEL};
    let steak = batch_seconds(a_row_making(BLOCK_COOKED_MEAT), Kind::Campfire);
    let charcoal = batch_seconds(a_row_making(BLOCK_COAL), Kind::Campfire);
    let pot = batch_seconds(a_row_making(BLOCK_VESSEL), Kind::Kiln);
    let bloom = batch_seconds(a_row_making(BLOCK_IRON_BLOOM), Kind::Bloomery);
    assert!(
        steak < charcoal && charcoal < pot && pot < bloom,
        "steak {steak}, charcoal {charcoal}, pot {pot}, bloom {bloom}"
    );
    // A bloom is most of a working day of the world, and never the whole
    // of one: a shaft that ran past nightfall would be a shaft a player
    // cannot tend around sleeping.
    const HOUR: f32 = 900.0 / 24.0;
    assert!(bloom >= 6.0 * HOUR, "a bloom is shorter than six hours: {bloom}");
    assert!(bloom < 900.0, "a bloom takes a whole day: {bloom}");
    // ...and supper did not move.
    assert_eq!(steak, Kind::Campfire.cook_seconds());
}

/// **Float is ore in the hand**: three lumps of malachite picked off a
/// hillside are three copper ore, and a crucible of them is an ingot --
/// the small smelt a prospector makes before the lode is opened.
#[test]
fn three_lumps_of_malachite_off_the_ground_smelt_to_a_copper_ingot() {
    use crate::types::{BLOCK_COPPER_INGOT, BLOCK_MALACHITE, BLOCK_MOULD, BLOCK_VESSEL};
    let ore = crate::blocks::definition(BLOCK_MALACHITE).drop.expect("malachite comes up as something");
    let mut smelt = loaded(&[(0, ore, 3), (1, BLOCK_COAL, 2), (2, BLOCK_VESSEL, 1), (3, BLOCK_MOULD, 1)]);
    let (_, recipe) = next_recipe(Kind::Campfire, &smelt).expect("malachite does not smelt");
    assert!(complete(&mut smelt, recipe));
    assert_eq!(smelt.count_within(OUTPUT_SLOTS, BLOCK_COPPER_INGOT), 1);
}

#[test]
fn a_smelt_leaves_its_slag_in_the_tray_and_a_melt_leaves_none() {
    use crate::types::{BLOCK_COPPER_INGOT, BLOCK_COPPER_ORE, BLOCK_MOULD, BLOCK_NATIVE_COPPER, BLOCK_SLAG, BLOCK_VESSEL};
    let mut smelt = loaded(&[
        (0, BLOCK_COPPER_ORE, 3),
        (1, BLOCK_COAL, 2),
        (2, BLOCK_VESSEL, 1),
        (3, BLOCK_MOULD, 1),
    ]);
    let (_, recipe) = next_recipe(Kind::Campfire, &smelt).expect("a copper smelt");
    assert!(complete(&mut smelt, recipe));
    assert_eq!(smelt.count_within(OUTPUT_SLOTS, BLOCK_COPPER_INGOT), 1);
    assert_eq!(smelt.count_within(OUTPUT_SLOTS, BLOCK_SLAG), 1, "ore smelted clean");

    let mut melt = loaded(&[(0, BLOCK_NATIVE_COPPER, 2), (1, BLOCK_VESSEL, 1), (2, BLOCK_MOULD, 1)]);
    let (_, recipe) = next_recipe(Kind::Campfire, &melt).expect("a melt");
    assert!(complete(&mut melt, recipe));
    assert_eq!(melt.count_within(OUTPUT_SLOTS, BLOCK_SLAG), 0, "melting metal made slag");

    // A tray with room for the ingot and none for the slag does not
    // start: the slag is not thrown away to make the batch fit.
    let jammed = loaded(&[
        (0, BLOCK_COPPER_ORE, 3),
        (1, BLOCK_COAL, 2),
        (2, BLOCK_VESSEL, 1),
        (3, BLOCK_MOULD, 1),
        (5, BLOCK_STONE, crate::inventory::MAX_STACK),
        (6, BLOCK_COPPER_INGOT, 1),
    ]);
    assert!(next_recipe(Kind::Campfire, &jammed).is_none(), "it smelted with nowhere for the slag");
}

#[test]
fn a_kiln_takes_minutes_over_clay_and_metal_keeps_its_time() {
    use crate::types::{BLOCK_BRICK, BLOCK_BRONZE_KNIFE, BLOCK_IRON_INGOT, BLOCK_JUG, BLOCK_MOULD, BLOCK_VESSEL};
    for pot in [BLOCK_VESSEL, BLOCK_MOULD, BLOCK_JUG] {
        let seconds = batch_seconds(a_row_making(pot), Kind::Kiln);
        assert_eq!(seconds, CLAY_BATCH_SECONDS);
        assert!((180.0..=300.0).contains(&seconds), "a pot is three to five minutes in a kiln, not {seconds} s");
    }
    assert_eq!(batch_seconds(a_row_making(BLOCK_BRICK), Kind::Kiln), BRICK_BATCH_SECONDS);
    // Metalwork was not touched: the smith's times are the same as before.
    assert_eq!(batch_seconds(a_row_making(BLOCK_IRON_INGOT), Kind::Bloomery), 120.0);
    assert_eq!(batch_seconds(a_row_making(BLOCK_BRONZE_KNIFE), Kind::Kiln), 45.0);
}

#[test]
fn a_kiln_burns_wood_for_every_second_of_a_pot_and_a_dozen_pots_are_most_of_an_hour() {
    use crate::types::{BLOCK_LOG, BLOCK_VESSEL};
    let pot = batch_seconds(a_row_making(BLOCK_VESSEL), Kind::Kiln);
    let log = fuel_seconds(BLOCK_LOG).expect("a log burns");
    let logs_for_a_dozen = 12.0 * pot / log;
    assert!(12.0 * pot >= 2400.0, "a dozen pots take {} s", 12.0 * pot);
    assert!(logs_for_a_dozen >= 12.0, "a dozen pots burn only {logs_for_a_dozen} logs");
}

use super::*;
use primitive_shared::animals::carcass_at_stage;
use primitive_shared::inventory::Stack;
use primitive_shared::types::{BLOCK_AIR, BLOCK_BONE, BLOCK_HIDE, BLOCK_ROTTEN};

const AT: CarcassPos = (4, 12, -7);

fn deer() -> BlockId {
    carcass_at_stage(Species::Deer, 0)
}

#[test]
fn a_carcass_nobody_comes_back_for_is_bones_and_carrion_by_the_second_day() {
    let mut carrion = Carrion::new();
    carrion.on_block_changed(AT.0, AT.1, AT.2);
    carrion.reconcile(16, |_| Some(deer()));
    assert_eq!(carrion.len(), 1, "the kill was not noticed");

    // Four steps is one day, and it is still a deer.
    for step in 1..STEPS_TO_SPOIL {
        let spoiled = carrion.step(|_| Some((deer(), false)));
        assert!(spoiled.is_empty(), "it went at step {step}");
    }
    let spoiled = carrion.step(|_| Some((deer(), false)));
    assert_eq!(spoiled.len(), 1, "it never went");
    assert_eq!(spoiled[0].at, AT);
    // The skin and a lump of carrion on the grass -- and the frame
    // left *standing*, which is the difference between a world that
    // tidies up after a player and one where something happened.
    let left = &spoiled[0].leaves;
    assert!(left.contains(&(BLOCK_HIDE, 1)), "the skin was lost: {left:?}");
    assert!(
        !left.iter().any(|&(block, _)| block == BLOCK_BONE),
        "the bones fell on the grass instead of staying up: {left:?}"
    );
    assert_eq!(
        spoiled[0].bones,
        Some(primitive_shared::types::bones_of(Species::Deer)),
        "no skeleton was left where the deer was"
    );
    assert!(
        left.iter().any(|&(block, _)| block == BLOCK_ROTTEN),
        "nothing spoiled: {left:?}"
    );
    assert!(
        !left.iter().any(|&(block, _)| block
            == primitive_shared::types::BLOCK_RAW_MEAT),
        "a day-and-a-half-old kill gave fresh meat: {left:?}"
    );
    assert!(carrion.is_empty(), "the entry outlived the carcass");
}

/// What a knife took is gone, and rot does not bring it back.
///
/// The carcass used to spoil into the whole animal's list whatever
/// stage it was cut to, so a deer skinned and left lying grew a second
/// hide by the next day -- and one cut down to the meat stood up again
/// as a skeleton full of the bones already in the player's pack.
#[test]
fn a_carcass_already_cut_does_not_grow_back_what_the_knife_took_as_it_rots() {
    use primitive_shared::types::block_name;
    for (stage, what) in [(1, "skinned"), (4, "cut down to the meat")] {
        let block = carcass_at_stage(Species::Deer, stage);
        let mut carrion = Carrion::new();
        carrion.on_block_changed(AT.0, AT.1, AT.2);
        carrion.reconcile(16, |_| Some(block));
        let mut spoiled = Vec::new();
        for _ in 0..STEPS_TO_SPOIL {
            spoiled = carrion.step(|_| Some((block, false)));
        }
        assert_eq!(spoiled.len(), 1, "{what}: it never went");
        for &(taken, _) in &Species::Deer.butchering()[..stage] {
            if taken == BLOCK_BONE {
                assert_eq!(spoiled[0].bones, None, "{what}: the bones in the pack stood up again as a skeleton");
                continue;
            }
            assert!(
                !spoiled[0].leaves.iter().any(|&(left, _)| left == taken),
                "{what}: the {} the knife took came back: {:?}",
                block_name(taken),
                spoiled[0].leaves
            );
        }
    }
}

/// **Frozen meat keeps, and a carcass is meat.** The same test the
/// packs and the chests get (`rot::keeps`): a kill left in the snow
/// is a larder, which is the one thing a winter is good for.
#[test]
fn a_carcass_in_the_frost_does_not_spoil_at_all() {
    let mut carrion = Carrion::new();
    carrion.on_block_changed(AT.0, AT.1, AT.2);
    carrion.reconcile(16, |_| Some(deer()));
    for _ in 0..STEPS_TO_SPOIL * 4 {
        assert!(carrion.step(|_| Some((deer(), true))).is_empty());
    }
    assert_eq!(carrion.age_at(AT), 0, "the frost let it age");
}

/// A cell that stopped being a carcass -- butchered to the last cut,
/// broken, or built over -- is forgotten, and a cell nobody has
/// loaded is left exactly as it was.
#[test]
fn a_butchered_carcass_is_forgotten_and_an_unloaded_one_is_left_alone() {
    let mut carrion = Carrion::new();
    carrion.on_block_changed(AT.0, AT.1, AT.2);
    carrion.reconcile(16, |_| Some(deer()));

    // Unloaded: no ageing, no forgetting.
    assert!(carrion.step(|_| None).is_empty());
    assert_eq!(carrion.len(), 1, "an unloaded kill was thrown away");
    assert_eq!(carrion.age_at(AT), 0);

    // Taken apart: the entry goes with it, and nothing is left on
    // the ground -- the player has it.
    assert!(carrion.step(|_| Some((BLOCK_AIR, false))).is_empty());
    assert!(carrion.is_empty(), "a butchered carcass is still being aged");
}

/// **A player's body outlasts any animal, and then it is bones.**
///
/// The two numbers are the whole mechanic: a deer is gone in a day
/// and a quarter, and a body holds everything for two days -- long
/// enough that a death four hundred blocks out is a trip somebody
/// can choose how to make, rather than a race they have already
/// lost by the time they stand up.
#[test]
fn a_body_holds_everything_for_two_days_and_is_bones_on_the_third() {
    use primitive_shared::types::{BLOCK_CORPSE, BLOCK_REMAINS};
    let mut carrion = Carrion::new();
    carrion.on_block_changed(AT.0, AT.1, AT.2);
    carrion.reconcile(16, |_| Some(BLOCK_CORPSE));
    assert_eq!(carrion.len(), 1, "the body was not noticed");

    // A deer would have been bones five steps in. The body is not.
    for step in 1..CORPSE_STEPS_TO_ROT {
        let spoiled = carrion.step(|_| Some((BLOCK_CORPSE, false)));
        assert!(
            spoiled.is_empty(),
            "the body rotted at step {step}, before its two days were up"
        );
    }
    let spoiled = carrion.step(|_| Some((BLOCK_CORPSE, false)));
    assert_eq!(spoiled.len(), 1, "the body never rotted at all");
    assert_eq!(spoiled[0].at, AT);
    assert!(spoiled[0].player_body, "the caller was not told this was somebody");
    assert_eq!(
        spoiled[0].bones,
        Some(BLOCK_REMAINS),
        "the body left no bones behind"
    );
    // **Nothing is thrown on the grass.** Drops despawn, so a body
    // that spilled would be a body that emptied itself while the
    // owner was walking to it.
    assert!(spoiled[0].leaves.is_empty(), "the body spilled: {:?}", spoiled[0].leaves);
    assert!(carrion.is_empty(), "the bones are still being aged");
}

/// The same frost that keeps a kill keeps a body. Dying in the
/// mountains in winter buys time, which is the one kindness the
/// winter in this game offers.
#[test]
fn a_body_in_the_frost_does_not_rot_either() {
    use primitive_shared::types::BLOCK_CORPSE;
    let mut carrion = Carrion::new();
    carrion.on_block_changed(AT.0, AT.1, AT.2);
    carrion.reconcile(16, |_| Some(BLOCK_CORPSE));
    for _ in 0..CORPSE_STEPS_TO_ROT * 3 {
        assert!(carrion.step(|_| Some((BLOCK_CORPSE, true))).is_empty());
    }
    assert_eq!(carrion.age_at(AT), 0, "the frost let a body rot");
}

/// **The bones do not rot a second time.**
///
/// `BLOCK_REMAINS` is deliberately outside `rots_where_it_lies`: a
/// cell that rotted twice would end as air, and everything still
/// filed against it -- the iron, the ingots, the tools the whole
/// mechanic promises are still there -- would be filed against
/// nothing.
#[test]
fn bones_are_the_end_of_it_and_do_not_rot_again() {
    use primitive_shared::types::BLOCK_REMAINS;
    let mut carrion = Carrion::new();
    carrion.on_block_changed(AT.0, AT.1, AT.2);
    carrion.reconcile(16, |_| Some(BLOCK_REMAINS));
    assert!(carrion.is_empty(), "the bones were put on the ageing list");
}

/// What the ground takes out of a body, and what it leaves.
///
/// The decision this mechanic exists to create, stated as an
/// inventory: hurry back and the leather and the food are still
/// there; take the safe road and the iron is waiting for you in the
/// bones. See `types::BLOCK_REMAINS` for the argument.
#[test]
fn the_ground_takes_the_leather_and_leaves_the_iron() {
    use primitive_shared::inventory::Inventory;
    use primitive_shared::types::{
        BLOCK_COOKED_MEAT, BLOCK_IRON_CUIRASS, BLOCK_IRON_INGOT, BLOCK_IRON_PICKAXE,
        BLOCK_LEATHER_TUNIC, BLOCK_STONE,
    };
    let mut pack = Inventory::new();
    pack.put_in_slot(0, Stack::new(BLOCK_IRON_PICKAXE, 1));
    pack.put_in_slot(1, Stack::new(BLOCK_LEATHER_TUNIC, 1));
    pack.put_in_slot(2, Stack::new(BLOCK_COOKED_MEAT, 6));
    pack.put_in_slot(3, Stack::new(BLOCK_IRON_INGOT, 9));
    pack.put_in_slot(4, Stack::new(BLOCK_IRON_CUIRASS, 1));
    pack.put_in_slot(5, Stack::new(BLOCK_STONE, 40));

    assert!(what_the_ground_takes(&mut pack), "the ground took nothing at all");

    assert_eq!(pack.block_in(0), Some(BLOCK_IRON_PICKAXE), "the pick rotted");
    assert_eq!(pack.block_in(1), None, "the leather tunic survived the grave");
    assert_eq!(pack.block_in(2), None, "the food survived the grave");
    assert_eq!(pack.count_in(3), 9, "the ingots rotted");
    assert_eq!(pack.block_in(4), Some(BLOCK_IRON_CUIRASS), "the iron harness rotted");
    assert_eq!(pack.count_in(5), 40, "the stone rotted");
    // Everything that stayed stayed *where it was*: a player opening
    // their remains should see the gaps where the leather was rather
    // than a tidy list they have to audit from memory.
    assert_eq!(pack.block_in(5), Some(BLOCK_STONE));
    // ...and a second pass has nothing left to take, which is what
    // stops the pass marking the container dirty for ever.
    assert!(!what_the_ground_takes(&mut pack));
}

#[test]
fn what_is_saved_comes_back_and_a_missing_file_is_a_fresh_world() {
    let dir = std::env::temp_dir().join(format!("primitive-carrion-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);

    let mut carrion = Carrion::new();
    carrion.on_block_changed(AT.0, AT.1, AT.2);
    carrion.reconcile(16, |_| Some(deer()));
    carrion.step(|_| Some((deer(), false)));
    assert_eq!(carrion.age_at(AT), 1);
    assert_eq!(carrion.save(&dir).unwrap(), 1);
    assert!(!carrion.is_dirty(), "saving left it dirty");

    let mut read = Carrion::new();
    assert_eq!(read.load(&dir).unwrap(), 1);
    assert_eq!(read.age_at(AT), 1, "the kill came back fresh");

    let mut empty = Carrion::new();
    assert_eq!(empty.load(&dir.join("nowhere")).unwrap(), 0);
    let _ = std::fs::remove_dir_all(&dir);
}

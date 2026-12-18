use crate::acts::creatures::butchering_tests::{a_hunter, errors, hold, on_the_ground, FLOOR};
use super::*;
use primitive_shared::inventory::{Stack, SLOTS};
use primitive_shared::types::{
    BLOCK_AIR, BLOCK_APPLE, BLOCK_APPLE_LEAVES, BLOCK_APPLE_LEAVES_FRUIT,
    BLOCK_APPLE_LEAVES_PICKED, BLOCK_BREAD, BLOCK_LOG, BLOCK_STONE,
};

/// The cell over the hunter's column, a stride from where they stand
/// and well inside a punch's reach.
const IN_THE_TREE: (i32, i32, i32) = (0, FLOOR + 2, 0);

fn apples(handle: &Arc<players::PlayerHandle>) -> u32 {
    handle.state.lock().unwrap().inventory.count(BLOCK_APPLE)
}

#[test]
fn a_right_click_on_apples_puts_them_in_the_pack_and_leaves_the_leaves_standing() {
    // **What the player asked for, in one test**: the apple is in the
    // pack, the leaves are still in the tree -- as the leaf that grows
    // apples again -- and nothing was knocked to the ground. Bread in
    // hand, because the server must not care what the hand holds.
    let (ctx, handle, _rx) = a_hunter();
    hold(&handle, Some(Stack::new(BLOCK_BREAD, 1)));
    let (x, y, z) = IN_THE_TREE;
    assert!(ctx.world.set_block(x, y, z, BLOCK_APPLE_LEAVES_FRUIT));

    use_block(&ctx, &handle, IN_THE_TREE);

    assert_eq!(apples(&handle), 1, "the apple did not reach the pack");
    assert_eq!(
        ctx.world.cached_block(x, y, z),
        Some(BLOCK_APPLE_LEAVES_PICKED),
        "picking the apple did not leave the leaves standing, ready to fruit again"
    );
    assert!(
        on_the_ground(&ctx).is_empty(),
        "the apple was knocked down rather than picked: {:?}",
        on_the_ground(&ctx)
    );
    assert_eq!(
        handle.state.lock().unwrap().inventory.count(BLOCK_BREAD),
        1,
        "the bread in hand was spent on a pick"
    );

    // ...and the same click on the leaves it left is nothing at all.
    use_block(&ctx, &handle, IN_THE_TREE);
    assert_eq!(apples(&handle), 1, "a second apple came out of picked leaves");
    assert_eq!(ctx.world.cached_block(x, y, z), Some(BLOCK_APPLE_LEAVES_PICKED));
}

#[test]
fn a_full_pack_leaves_the_apples_on_the_tree_and_says_so() {
    let (ctx, handle, mut rx) = a_hunter();
    {
        let mut state = handle.state.lock().unwrap();
        for slot in 0..SLOTS {
            let _ = state.inventory.put_in_slot(slot, Stack::new(BLOCK_STONE, 1));
        }
    }
    let (x, y, z) = IN_THE_TREE;
    assert!(ctx.world.set_block(x, y, z, BLOCK_APPLE_LEAVES_FRUIT));

    use_block(&ctx, &handle, IN_THE_TREE);

    assert_eq!(
        ctx.world.cached_block(x, y, z),
        Some(BLOCK_APPLE_LEAVES_FRUIT),
        "the tree was picked bare into a pack with no room"
    );
    assert_eq!(apples(&handle), 0);
    assert!(on_the_ground(&ctx).is_empty(), "the apple was dropped instead of left on the tree");
    let said = errors(&mut rx);
    assert!(
        said.iter().any(|text| text == "PackFull"),
        "the player was not told why nothing came off: {said:?}"
    );
}

#[test]
fn about_one_iron_cell_in_eight_is_a_lodestone_and_always_the_same_one() {
    use primitive_shared::types::{BLOCK_IRON_ORE, BLOCK_LODESTONE, BLOCK_STONE};
    let cells: Vec<(i32, i32, i32)> =
        (0..40).flat_map(|x| (0..40).map(move |z| (x - 20, 30 + (x * z) % 7, z - 20))).collect();
    let found = cells.iter().filter(|&&at| lodestone_in(BLOCK_IRON_ORE, at).is_some()).count();
    let share = found as f32 / cells.len() as f32;
    assert!((0.08..0.17).contains(&share), "{found} lodestones in {} iron cells", cells.len());
    for &at in &cells {
        assert_eq!(lodestone_in(BLOCK_IRON_ORE, at), lodestone_in(BLOCK_IRON_ORE, at), "{at:?} answered twice differently");
        assert_eq!(lodestone_in(BLOCK_STONE, at), None, "plain stone at {at:?} gave a lodestone");
    }
    assert!(cells.iter().any(|&at| lodestone_in(BLOCK_IRON_ORE, at) == Some(BLOCK_LODESTONE)));
}

#[test]
fn a_felled_apple_tree_drops_the_apples_that_were_on_it() {
    // A clearing of stone with a trunk of five in it, a crown of apple
    // leaves, and two apples in the crown. The foot is cut the way an
    // axe leaves it, and the tree comes down.
    let (ctx, _handle, _rx) = a_hunter();
    let (x, z) = (6, 6);
    for cx in x - 3..=x + 3 {
        for cz in z - 3..=z + 3 {
            for y in FLOOR - 1..=FLOOR + 12 {
                let block = if y <= FLOOR { BLOCK_STONE } else { BLOCK_AIR };
                assert!(ctx.world.set_block(cx, y, cz, block));
            }
        }
    }
    for y in FLOOR + 2..=FLOOR + 6 {
        assert!(ctx.world.set_block(x, y, z, BLOCK_LOG));
    }
    for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (-1, -1)] {
        assert!(ctx.world.set_block(x + dx, FLOOR + 5, z + dz, BLOCK_APPLE_LEAVES));
    }
    assert!(ctx.world.set_block(x + 1, FLOOR + 6, z, BLOCK_APPLE_LEAVES_FRUIT));
    assert!(ctx.world.set_block(x - 1, FLOOR + 6, z, BLOCK_APPLE_LEAVES_FRUIT));
    assert!(ctx.world.set_block(x, FLOOR + 7, z, BLOCK_APPLE_LEAVES));

    let felled = fell_tree(&ctx, (x, FLOOR + 1, z), None);

    assert!(felled > 0, "the tree did not come down");
    for (cx, cz) in [(x + 1, z), (x - 1, z)] {
        assert_eq!(
            ctx.world.cached_block(cx, FLOOR + 6, cz),
            Some(BLOCK_AIR),
            "an apple was left hanging over the stump"
        );
    }
    let apples_down: u32 = on_the_ground(&ctx)
        .iter()
        .filter(|&&(block, _)| block == BLOCK_APPLE)
        .map(|&(_, count)| count)
        .sum();
    assert_eq!(
        apples_down,
        2,
        "a felled tree with two apples on it left {apples_down} on the ground: {:?}",
        on_the_ground(&ctx)
    );
}

/// A clearing of stone round (x, z) with the generator's palm on it --
/// variant 3, nine pieces and both steps, leaning toward +x -- and where
/// each of its cells went.
fn a_palm_on_stone(ctx: &Arc<Context>, (x, z): (i32, i32)) -> Vec<((i32, i32, i32), primitive_shared::types::BlockId)> {
    for cx in x - 6..=x + 6 {
        for cz in z - 6..=z + 6 {
            for y in FLOOR - 1..=FLOOR + 14 {
                let block = if y <= FLOOR { primitive_shared::types::BLOCK_STONE } else { primitive_shared::types::BLOCK_AIR };
                assert!(ctx.world.set_block(cx, y, cz, block));
            }
        }
    }
    let cells: Vec<_> = primitive_shared::worldgen::palm_cells(3, (1, 0))
        .into_iter()
        .map(|((dx, dy, dz), id)| ((x + dx, FLOOR + dy, z + dz), id))
        .collect();
    for &((cx, cy, cz), id) in &cells {
        assert!(ctx.world.set_block(cx, cy, cz, id));
    }
    cells
}

fn is_trunk(id: primitive_shared::types::BlockId) -> bool {
    primitive_shared::types::block_kind(id) == primitive_shared::types::BLOCK_PALM_TRUNK
}

#[test]
fn a_palm_crown_comes_down_when_its_heart_or_the_top_of_its_trunk_is_broken() {
    // "пальмовые листья не осыпаются после уничтожения основы листа".
    // Both ways the crown loses its footing, each on a palm of its own:
    // the heart over the trunk broken, and the top piece under the heart
    // broken. Either way not one frond or cluster is left in the air, the
    // trunk below the break stands, and the coconuts are on the ground.
    for breaks_the_heart in [true, false] {
        let (ctx, _handle, _rx) = a_hunter();
        let cells = a_palm_on_stone(&ctx, (7, 7));
        let top = cells
            .iter()
            .filter(|(_, id)| is_trunk(*id))
            .map(|(at, _)| *at)
            .max_by_key(|at| at.1)
            .expect("a palm with no trunk");
        let heart = (top.0, top.1 + 1, top.2);
        assert!(
            cells.iter().any(|(at, id)| *at == heart && !is_trunk(*id)),
            "the generator's palm has no crown cell over its trunk"
        );
        let broken = if breaks_the_heart { heart } else { top };
        // What the break path has done by the time it asks: the cell is air.
        assert!(ctx.world.set_block(broken.0, broken.1, broken.2, primitive_shared::types::BLOCK_AIR));

        let fell = drop_unheld_palm_crown(&ctx, broken);

        let what = if breaks_the_heart { "the heart" } else { "the top of the trunk" };
        assert!(fell > 0, "breaking {what} brought nothing down");
        for &((x, y, z), id) in &cells {
            if (x, y, z) == broken {
                continue;
            }
            let now = ctx.world.cached_block(x, y, z);
            if is_trunk(id) {
                assert_eq!(now, Some(id), "breaking {what} took the trunk at {:?}", (x, y, z));
            } else {
                assert_eq!(
                    now,
                    Some(primitive_shared::types::BLOCK_AIR),
                    "breaking {what} left crown block {id} hanging at {:?}",
                    (x, y, z)
                );
            }
        }
        let coconuts: u32 = on_the_ground(&ctx)
            .iter()
            .filter(|&&(block, _)| block == primitive_shared::types::BLOCK_COCONUT)
            .map(|&(_, count)| count)
            .sum();
        assert!(coconuts >= 2, "breaking {what} shook down {coconuts} coconuts from two clusters");
    }
}

#[test]
fn breaking_one_frond_of_a_palm_leaves_the_rest_of_its_crown_standing() {
    // The other side of the rule: the heart still sits on its trunk, so a
    // frond's tip torn off is that tip and nothing more.
    let (ctx, _handle, _rx) = a_hunter();
    let cells = a_palm_on_stone(&ctx, (7, 7));
    let tip = cells
        .iter()
        .filter(|(_, id)| primitive_shared::types::block_kind(*id) == primitive_shared::types::BLOCK_PALM_FRONDS)
        .map(|(at, _)| *at)
        .max_by_key(|at| at.0)
        .expect("a crown with no fronds");
    assert!(ctx.world.set_block(tip.0, tip.1, tip.2, primitive_shared::types::BLOCK_AIR));

    assert_eq!(drop_unheld_palm_crown(&ctx, tip), 0, "one frond torn off brought more of the crown down");
    for &((x, y, z), id) in &cells {
        if (x, y, z) != tip {
            assert_eq!(ctx.world.cached_block(x, y, z), Some(id), "the crown lost {:?}", (x, y, z));
        }
    }
}

//! **Things lying on the ground**, played: a heap tipped out in one cell,
//! a thing picked up by looking at it and bending for it, a drop and an
//! arrow that outlive a quit, and a field reaped into the pack.
//!
//! The report behind the first: "предметы складываются в кучу, и у кучи
//! сломанный свет" -- ten things put down in one cell were one point in
//! space, every one of them inside every other, and what a player saw of
//! them was a lump lit like nothing beside it. A heap is the commonest way
//! anything lies on the ground (a pack emptied, a chest broken, a body's
//! things), so it is asked here as a player would see it: from standing,
//! through the real renderer, beside the grass they are lying in.

use super::*;
use primitive_shared::types as t;

fn no_corrections(s: &Scenario) {
    assert!(s.corrections.is_empty(), "the server corrected {}: {:?}", s.name, s.corrections);
}

/// Ten different things -- none of which folds into another, which is what
/// two of one kind would do (`items::merge_nearby`) -- in the order a pack
/// is tipped out.
const HEAP: [t::BlockId; 10] = [
    t::BLOCK_STONE,
    t::BLOCK_FLINT,
    t::BLOCK_STICK,
    t::BLOCK_LOG,
    t::BLOCK_DIRT,
    t::BLOCK_APPLE,
    t::BLOCK_BERRIES,
    t::BLOCK_BONE,
    t::BLOCK_CLAY,
    t::BLOCK_HIDE,
];

/// Side of a thing on the ground (`items::ITEM_SIZE`).
const SIDE: f64 = 0.3;

/// Every drop the server has on its ground, as `(block, middle)`.
fn on_the_ground(s: &Scenario) -> Vec<(t::BlockId, (f64, f64, f64))> {
    HEAP.iter().flat_map(|&block| s.server().items_of(block).into_iter().map(move |at| (block, at))).collect()
}

/// How much of two things' boxes is the same space, in cubic blocks.
fn shared(a: (f64, f64, f64), b: (f64, f64, f64)) -> f64 {
    let along = |p: f64, q: f64| (SIDE - (p - q).abs()).max(0.0);
    along(a.0, b.0) * along(a.1, b.1) * along(a.2, b.2)
}

/// The heap tipped out at the middle of `cell`'s floor, a hand above it, the
/// way `spill_chest` and a body's pack let things go -- and waited out until
/// it lies still.
fn tip_out(s: &mut Scenario, cell: (i32, i32, i32)) {
    let at = (f64::from(cell.0) + 0.5, f64::from(cell.1) + 0.5, f64::from(cell.2) + 0.5);
    for block in HEAP {
        assert!(s.server().drop_item(block, at), "the store refused {block}");
    }
    // Long enough for the last of ten to have landed, been pushed off the
    // others and come to rest, and for the client to have heard all of it.
    s.seconds(4.0);
    assert!(
        s.until(3.0, |s| s.entities.values().filter(|e| matches!(e.kind, primitive_shared::protocol::EntityKind::Item { .. })).count() >= HEAP.len()),
        "the client never saw the whole heap"
    );
}

/// The light the client draws each thing in the heap with, beside the light
/// it draws a thing lying alone on the open grass with: the game's own
/// `sampled_light` over the client's own light map, for the things where the
/// client has them.
fn lit_as(s: &Scenario, cell: (i32, i32, i32)) -> (Vec<(u8, u8)>, (u8, u8)) {
    let mut light = primitive_shared::lighting::LightMap::new();
    let centre = ChunkPos::from_world(cell.0, cell.2);
    for dz in -1..=1 {
        for dx in -1..=1 {
            let pos = ChunkPos::new(centre.x + dx, centre.z + dz);
            if s.chunks.is_loaded(pos) {
                light.load_chunk(&s.chunks, pos);
            }
        }
    }
    let heap = s
        .entities
        .values()
        .filter(|e| matches!(e.kind, primitive_shared::protocol::EntityKind::Item { .. }))
        .map(|e| crate::logic::entities::sampled_light(DVec3::new(e.x, e.y, e.z), &light))
        .collect();
    // A thing alone, three blocks off on the same grass: what "lit like the
    // ground beside it" means.
    let alone = DVec3::new(f64::from(cell.0) + 3.5, f64::from(cell.1) + SIDE / 2.0, f64::from(cell.2) + 0.5);
    (heap, crate::logic::entities::sampled_light(alone, &light))
}

/// **Ten things tipped out in one cell lie as a heap a hand high, side by
/// side and a few on top, every one of them out of every other and out of
/// the ground -- and each is lit as a thing alone on the same grass is.**
///
/// It was one point: no drop knew any other was there, so ten of them lay
/// at the same middle, each inside the other nine, and the picture was one
/// lump of ten pictures through each other. No tower either: a heap spills
/// sideways before it grows, as gravel off a shovel does.
#[test]
fn ten_things_tipped_out_in_one_cell_lie_as_a_low_heap_lit_like_the_grass_beside_them() {
    let mut s = Scenario::new();
    let (x, z) = FIELD;
    s.stand_at(feet_on(x, z));
    let cell = (x + 2, GROUND + 1, z);
    s.look_at(DVec3::new(f64::from(cell.0) + 0.5, f64::from(GROUND) + 1.1, f64::from(cell.2) + 0.5));
    tip_out(&mut s, cell);
    s.shot("litter/heap-in-the-open");
    // ...and once more from beside it, low, where a lump shows as a lump.
    s.camera.position = DVec3::new(f64::from(cell.0) + 0.5, f64::from(GROUND) + 1.7, f64::from(cell.2) - 1.3);
    s.camera.yaw = std::f32::consts::FRAC_PI_2;
    s.camera.pitch = -0.75;
    s.shot("litter/heap-in-the-open-close");

    let lying = on_the_ground(&s);
    assert_eq!(lying.len(), HEAP.len(), "not every thing tipped out is on the ground: {lying:?}");
    let floor = f64::from(GROUND + 1);
    for &(block, at) in &lying {
        // Two layers at most: the ground, and one thing on top of a thing.
        assert!(
            at.1 - floor <= SIDE * 1.5 + 0.02,
            "{block} lies {:.2} above the grass: the heap is a tower",
            at.1 - floor - SIDE / 2.0
        );
        assert!(at.1 - floor >= SIDE / 2.0 - 0.02, "{block} lies {:.2} into the grass", floor + SIDE / 2.0 - at.1);
    }
    for (i, &(a, pa)) in lying.iter().enumerate() {
        for &(b, pb) in &lying[i + 1..] {
            let overlap = shared(pa, pb);
            assert!(
                overlap < 0.002,
                "{a} at {pa:?} and {b} at {pb:?} are {:.0}% inside each other",
                100.0 * overlap / (SIDE * SIDE * SIDE)
            );
        }
    }
    let (heap, alone) = lit_as(&s, cell);
    assert_eq!(heap.len(), HEAP.len());
    for lit in heap {
        assert_eq!(lit, alone, "a thing in the heap is lit {lit:?} where one alone on the grass is {alone:?}");
    }
    no_corrections(&s);
}

/// **...and against a wall, where the heap meets stone, nothing is pushed
/// into it**: a thing spilled off the heap toward the wall stops at its face
/// and is lit by the air it lies in, not by the stone behind it.
#[test]
fn a_heap_tipped_out_against_a_wall_spills_along_it_and_never_into_it() {
    let mut s = Scenario::new();
    let (x, z) = FIELD;
    let x = x + 10;
    s.stand_at(feet_on(x, z));
    let cell = (x + 2, GROUND + 1, z);
    // A wall two high along the far side of the cell and round its corner.
    s.build(&[
        ((cell.0 + 1, cell.1, cell.2), t::BLOCK_STONE),
        ((cell.0 + 1, cell.1 + 1, cell.2), t::BLOCK_STONE),
        ((cell.0 + 1, cell.1, cell.2 + 1), t::BLOCK_STONE),
        ((cell.0, cell.1, cell.2 + 1), t::BLOCK_STONE),
    ]);
    s.look_at(DVec3::new(f64::from(cell.0) + 0.5, f64::from(GROUND) + 1.1, f64::from(cell.2) + 0.5));
    tip_out(&mut s, cell);
    s.shot("litter/heap-against-a-wall");
    let lying = on_the_ground(&s);
    assert_eq!(lying.len(), HEAP.len(), "not every thing tipped out is on the ground: {lying:?}");
    for &(block, at) in &lying {
        for corner in [(-1.0, -1.0), (-1.0, 1.0), (1.0, -1.0), (1.0, 1.0)] {
            let probe = (at.0 + corner.0 * (SIDE / 2.0 - 0.01), at.1, at.2 + corner.1 * (SIDE / 2.0 - 0.01));
            let inside = (probe.0.floor() as i32, probe.1.floor() as i32, probe.2.floor() as i32);
            assert!(!s.physics_solid(inside), "{block} at {at:?} is partly inside the wall at {inside:?}");
        }
    }
    for (i, &(a, pa)) in lying.iter().enumerate() {
        for &(b, pb) in &lying[i + 1..] {
            assert!(shared(pa, pb) < 0.002, "{a} at {pa:?} and {b} at {pb:?} are inside each other");
        }
    }
    let (heap, alone) = lit_as(&s, cell);
    for lit in heap {
        assert_eq!(lit.0, alone.0, "a thing against the wall has the sky {lit:?}, one alone on the grass {alone:?}");
    }
    no_corrections(&s);
}

/// The pick-up key pressed once, as a player taps it.
fn press_pick_up(s: &mut Scenario) {
    s.key(crate::platform::Key::KeyE, true);
    s.frame();
    s.key(crate::platform::Key::KeyE, false);
}

/// **The pick-up key takes the thing in the crosshair, and only that, and
/// it is heard where it lay** -- the hand closing and the thing lifted. And
/// standing on a stone for two seconds puts nothing in the pack: things are
/// bent down for, not walked up.
#[test]
fn the_pick_up_key_takes_the_thing_looked_at_with_a_sound_and_walking_over_things_takes_nothing() {
    let mut s = Scenario::new();
    let (x, z) = FIELD;
    let x = x + 20;
    s.stand_at(feet_on(x, z));
    let flint = (f64::from(x) + 1.7, f64::from(GROUND) + 1.5, f64::from(z) + 0.5);
    let bone = (f64::from(x) + 1.7, f64::from(GROUND) + 1.5, f64::from(z) - 0.6);
    let underfoot = (f64::from(x) + 0.5, f64::from(GROUND) + 1.5, f64::from(z) + 0.5);
    assert!(s.server().drop_item(t::BLOCK_FLINT, flint));
    assert!(s.server().drop_item(t::BLOCK_BONE, bone));
    assert!(s.server().drop_item(t::BLOCK_STONE, underfoot));
    s.seconds(2.0);
    assert_eq!(s.inventory.count(t::BLOCK_STONE), 0, "the stone underfoot was walked into the pack");
    assert_eq!(s.inventory.count(t::BLOCK_FLINT), 0);

    let lying = s.server().items_of(t::BLOCK_FLINT)[0];
    s.look_at(DVec3::new(lying.0, lying.1, lying.2));
    s.frame();
    s.shot("litter/looking-at-the-flint");
    let heard_before = s.sounds().len();
    press_pick_up(&mut s);
    assert!(s.until(2.0, |s| s.inventory.count(t::BLOCK_FLINT) == 1), "the flint in the crosshair never reached the pack");
    assert!(s.server().items_of(t::BLOCK_FLINT).is_empty(), "the flint is in the pack and on the ground");
    assert_eq!(s.server().items_of(t::BLOCK_BONE).len(), 1, "the bone beside it went too");
    assert_eq!(s.inventory.count(t::BLOCK_BONE), 0);
    assert!(
        s.until(1.0, |s| s.sounds()[heard_before..].contains(&crate::audio::Sfx::Pickup)),
        "the flint went into the pack without a sound"
    );
    assert!(
        s.heard_any(|m| matches!(m, ServerMessage::PickedUp { block, .. } if t::block_kind(*block) == t::BLOCK_FLINT)),
        "the server never said where the flint was taken up"
    );

    // ...and the use button aimed at the bone: the tap on a phone.
    let lying = s.server().items_of(t::BLOCK_BONE)[0];
    s.look_at(DVec3::new(lying.0, lying.1, lying.2));
    s.frame();
    s.use_aimed();
    assert!(s.until(2.0, |s| s.inventory.count(t::BLOCK_BONE) == 1), "the use button at the bone did not pick it up");
    no_corrections(&s);
}

/// **A dropped thing and an arrow in a tree are still there after the game
/// is closed and opened again** -- where they were, and both still to be
/// picked up.
#[test]
fn a_dropped_thing_and_an_arrow_stuck_in_a_tree_outlive_a_quit_and_are_picked_up_after_it() {
    let dir = std::env::temp_dir().join(format!("primitive-scenario-litter-{}-{:?}", std::process::id(), std::thread::current().id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a folder for the world");
    let mut settings = scenario_settings();
    settings.world_dir = dir.to_string_lossy().into_owned();
    let (x, z) = FIELD;
    let x = x + 30;
    let trunk = (x + 3, GROUND + 1, z);
    let stuck_at = (f64::from(trunk.0) + 0.1, f64::from(GROUND) + 1.6, f64::from(z) + 0.5);
    let skin = (f64::from(x) + 1.5, f64::from(GROUND) + 1.5, f64::from(z) + 1.5);
    let skin_lay;
    {
        let mut s = Scenario::with(settings.clone());
        s.stand_at(feet_on(x, z));
        s.build(&[(trunk, t::BLOCK_LOG), ((trunk.0, trunk.1 + 1, trunk.2), t::BLOCK_LOG)]);
        assert!(s.server().drop_item(t::BLOCK_HIDE, skin));
        s.server().stick_arrow(primitive_shared::arms::BLOCK_FLINT_ARROW, stuck_at, trunk);
        s.seconds(2.0);
        skin_lay = s.server().items_of(t::BLOCK_HIDE)[0];
        // Dropped: the last client holding the server stops it, and a stop
        // saves (`Server::stop`).
    }
    let mut s = Scenario::with(settings);
    s.stand_at(feet_on(x, z));
    let back = s.server().items_of(t::BLOCK_HIDE);
    assert_eq!(back.len(), 1, "the skin did not come back after the restart");
    let at = back[0];
    assert!(
        (at.0 - skin_lay.0).abs() + (at.1 - skin_lay.1).abs() + (at.2 - skin_lay.2).abs() < 0.01,
        "the skin came back at {at:?}, not where it lay at {skin_lay:?}"
    );
    assert_eq!(s.server().arrows().len(), 1, "the arrow did not come back to the tree");
    assert!(
        s.until(3.0, |s| s.entities.values().any(|e| matches!(e.kind, primitive_shared::protocol::EntityKind::Arrow { stuck: true, .. }))),
        "the arrow is not in the tree for the client"
    );
    s.look_at(DVec3::new(at.0, at.1, at.2));
    s.frame();
    s.shot("litter/after-a-restart");

    // Both still picked up by hand.
    press_pick_up(&mut s);
    assert!(s.until(2.0, |s| s.inventory.count(t::BLOCK_HIDE) == 1), "the skin that came back could not be picked up");
    s.look_at(DVec3::new(stuck_at.0 - 0.45, stuck_at.1, stuck_at.2));
    s.frame();
    press_pick_up(&mut s);
    assert!(
        s.until(2.0, |s| s.inventory.count(primitive_shared::arms::BLOCK_FLINT_ARROW) == 1),
        "the arrow that came back could not be pulled out of the tree"
    );
    no_corrections(&s);
    drop(s);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Breaks the plant at `cell` with the hand, the way a player does.
fn reap(s: &mut Scenario, cell: (i32, i32, i32)) {
    let found = [0.3f64, 0.5, 0.15].into_iter().any(|up| {
        s.look_at(DVec3::new(f64::from(cell.0) + 0.5, f64::from(cell.1) + up, f64::from(cell.2) + 0.5));
        s.frame();
        s.aimed().map(|(at, _)| at) == Some(cell)
    });
    assert!(found, "the wheat at {cell:?} could not be aimed at");
    let was = s.block(cell);
    s.input.breaking = true;
    let changed = s.until(6.0, |s| s.block(cell) != was);
    s.input.breaking = false;
    s.seconds(0.5);
    assert!(changed, "the wheat at {cell:?} would not come down");
}

/// What of a harvest is lying on the server's ground.
fn harvest_lying(s: &Scenario) -> usize {
    [t::BLOCK_GRAIN, t::BLOCK_WHEAT_RIPE, t::BLOCK_SEEDS].iter().map(|&b| s.server().items_of(b).len()).sum()
}

/// **Wheat reaped goes into the pack** -- the reaper's other hand gathers
/// what the first cuts -- and nothing of it is left on the ground; with the
/// pack full, it falls where it was cut.
#[test]
fn ripe_wheat_reaped_by_hand_goes_into_the_pack_and_onto_the_ground_only_when_the_pack_is_full() {
    let mut s = Scenario::new();
    let (x, z) = FIELD;
    let x = x + 40;
    s.stand_at(feet_on(x, z));
    let crop = (x + 2, GROUND + 1, z);
    let other = (x + 2, GROUND + 1, z + 1);
    s.build(&[
        ((crop.0, GROUND, crop.2), t::BLOCK_FARMLAND),
        (crop, t::BLOCK_WHEAT_RIPE),
        ((other.0, GROUND, other.2), t::BLOCK_FARMLAND),
        (other, t::BLOCK_WHEAT_RIPE),
    ]);
    s.seconds(0.5);
    let before = s.inventory.total_items();
    reap(&mut s, crop);
    assert!(
        s.until(2.0, |s| s.inventory.total_items() > before),
        "the reaped wheat did not go into the pack: it holds {:?}",
        s.inventory.slots().iter().flatten().map(|stack| t::block_name(stack.block)).collect::<Vec<_>>()
    );
    assert_eq!(harvest_lying(&s), 0, "part of the harvest was left on the ground");
    assert!(s.sounds().contains(&crate::audio::Sfx::Pickup), "the harvest went into the pack without a sound");

    // A pack with no room: the second sheaf falls where it was cut.
    // Topped up with the harvest itself too, or the sheaf would go onto the
    // stacks of it the first reap left.
    for filler in [t::BLOCK_GRAIN, t::BLOCK_WHEAT_RIPE, t::BLOCK_SEEDS, t::BLOCK_STONE, t::BLOCK_DIRT, t::BLOCK_COBBLESTONE, t::BLOCK_PLANKS, t::BLOCK_CLAY] {
        s.server().give(filler, 4000);
    }
    s.seconds(0.5);
    reap(&mut s, other);
    assert!(s.until(2.0, |s| harvest_lying(s) > 0), "a full pack swallowed the harvest");
    no_corrections(&s);
}

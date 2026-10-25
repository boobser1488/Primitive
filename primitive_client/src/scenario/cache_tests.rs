//! The cache and the seal, played by two people on one server: one puts a
//! hide bundle in a hole by the road, fills it with three stacks and buries
//! it, and the other walks over it, sees earth, digs in the wrong place and
//! then the right one and opens what comes up; one seals a jug of water and
//! sets it down, and the other picks it up and breaks the seal.
//!
//! Two clients and not one, because both mechanics are about what one
//! player is told because of what the *other* did: a cache is worth exactly
//! as much as the second client cannot learn about it, and a seal is a fact
//! that has to cross from one pack to the other through the ground.

use super::*;
use primitive_shared::cache::{BLOCK_CACHE_BUNDLE, BLOCK_CACHE_POT, BUNDLE_SLOTS, POT_SLOTS};
use primitive_shared::notice::Notice;
use primitive_shared::seal::{self, Seal};
use primitive_shared::types as t;

fn no_corrections(s: &Scenario) {
    assert!(s.corrections.is_empty(), "the server corrected the player: {:?}", s.corrections);
}

/// A picture of the hole at `cell` from `back` blocks off and `up` over its
/// floor, the camera put back where it was after.
fn photograph(s: &mut Scenario, cell: (i32, i32, i32), back: f64, up: f64, name: &str) {
    let at = DVec3::new(cell.0 as f64 + 0.5, cell.1 as f64 + 0.35, cell.2 as f64 + 0.5);
    let from = at + DVec3::new(-back, up, back * 0.35);
    let kept = (s.camera.position, s.camera.yaw, s.camera.pitch);
    let dir = (at - from).as_vec3().normalize();
    s.camera.position = from;
    s.camera.yaw = dir.z.atan2(dir.x);
    s.camera.pitch = dir.y.asin();
    s.shot(name);
    (s.camera.position, s.camera.yaw, s.camera.pitch) = kept;
}

/// Aims at `cell` from the heights a player tries, until the crosshair is on
/// it.
fn aim_at(s: &mut Scenario, cell: (i32, i32, i32)) -> bool {
    [0.3f64, 0.5, 0.15, 0.65, 0.06].into_iter().any(|up| {
        s.look_at(DVec3::new(cell.0 as f64 + 0.5, cell.1 as f64 + up, cell.2 as f64 + 0.5));
        s.frame();
        s.aimed().map(|(at, _)| at) == Some(cell)
    })
}

/// The pack square holding `block`, as the container screen's hit test
/// finds it.
fn pack_square(s: &Scenario, block: t::BlockId) -> (f32, f32) {
    let slot = (0..crate::logic::inventory::SLOTS)
        .find(|&slot| s.inventory.block_in(slot).is_some_and(|b| t::block_kind(b) == t::block_kind(block)))
        .unwrap_or_else(|| panic!("no {} in the pack", t::block_name(block)));
    let rect = crate::ui::chest_screen::slot_rect(primitive_shared::protocol::Side::Pack, slot);
    (rect.centre_x(), rect.centre_y())
}

/// What the last `ChestState` a client was sent says is in the container.
fn last_contents(s: &Scenario) -> primitive_shared::inventory::Inventory {
    s.heard
        .iter()
        .rev()
        .find_map(|m| match m {
            ServerMessage::ChestState { inventory, .. } => Some(inventory.clone()),
            _ => None,
        })
        .expect("never told what is in the container")
}

/// Puts `holder` into the hole at `hole` the ordinary way -- the right
/// click, a tap on glass -- aimed at the hole's floor.
fn put_in_the_hole(s: &mut Scenario, holder: t::BlockId, hole: (i32, i32, i32)) {
    s.give(holder, 1);
    s.select(holder);
    s.look_at_face((hole.0, hole.1 - 1, hole.2), (0, 1, 0));
    s.frame();
    s.use_aimed();
    assert!(
        s.until(3.0, |s| s.block(hole) == Some(holder)),
        "the {} was not put in the hole: {:?}; aimed {:?}; heard {:?}",
        t::block_name(holder),
        s.block(hole),
        s.aimed(),
        s.heard.iter().filter(|m| matches!(m, ServerMessage::Notice { .. } | ServerMessage::BlockUpdate(_))).collect::<Vec<_>>()
    );
}

/// An empty square of the belt in the hand: earth in the hand at a bundle
/// in a hole buries it, and a hand that only means to open it must hold
/// nothing that fills.
fn empty_hand(s: &mut Scenario) {
    let slot = (0..crate::logic::inventory::HOTBAR_SLOTS)
        .find(|&slot| s.inventory.block_in(slot).is_none())
        .expect("no empty square on the belt");
    s.input.hotbar_slot = slot;
    s.send(ClientMessage::SelectSlot { slot: slot as u8 });
    s.frames(3);
}

/// Opens the holder in the hole, as a chest is opened.
fn open(s: &mut Scenario, hole: (i32, i32, i32)) {
    s.close_screens();
    empty_hand(s);
    assert!(aim_at(s, hole), "the {:?} in the hole could not be aimed at", s.block(hole).map(t::block_name));
    s.use_aimed();
    assert!(s.until(3.0, |s| s.chest_screen.is_open()), "the cache did not open");
}

/// Digs the block at `cell` out by hand from where the player stands.
///
/// **A turf is two jobs**: the first swing mows it (`garden::MOWN`) and the
/// held button stops there, as a player's does; the second press digs the
/// earth. So the button is let go and pressed again until the cell is open.
fn dig(s: &mut Scenario, cell: (i32, i32, i32)) {
    // Gone is air -- or, at a cache, the holder already standing where the
    // earth was (`logic::caches`, a tick after the last slice).
    let open = |s: &Scenario| s.block(cell).is_none_or(|b| t::is_air(b) || primitive_shared::cache::is_holder(b));
    for _ in 0..8 {
        if open(s) {
            s.seconds(0.5);
            return;
        }
        let found = [0.5f64, 0.8, 0.95, 0.3, 0.15, 0.05].into_iter().any(|up| {
            s.look_at(DVec3::new(cell.0 as f64 + 0.5, cell.1 as f64 + up, cell.2 as f64 + 0.5));
            s.frame();
            s.aimed().map(|(at, _)| at) == Some(cell)
        });
        assert!(found, "{cell:?} could not be aimed at to dig: {:?} is aimed at, the cell is {:?}, the feet at {:?}", s.aimed(), s.block(cell), s.feet());
        s.input.breaking = true;
        let done = s.until(6.0, open);
        s.input.breaking = false;
        s.frames(3);
        if done {
            s.seconds(0.5);
            return;
        }
    }
    panic!("{cell:?} would not dig out by hand: {:?}", s.block(cell).map(t::block_name));
}

#[test]
fn a_cache_buried_by_one_player_is_earth_to_another_until_they_dig_in_the_right_place() {
    let mut host = Scenario::new();
    host.server().console_command("/time noon");
    let (x0, z) = FIELD;
    let hole = (x0 + 3, GROUND, z + 1);
    let decoy = (x0 + 3, GROUND, z + 4);

    // A hole, dug by the road: one cell of the turf out.
    host.server().place_block(hole.0, hole.1, hole.2, t::BLOCK_AIR);
    host.stand_at(feet_on(hole.0 - 1, hole.2));
    assert!(host.until(5.0, |s| s.block(hole) == Some(t::BLOCK_AIR)), "the hole never arrived");
    // Whatever stood on the turf fell into the hole when it went; it is
    // taken out by hand before the bundle goes in, or the click aimed into
    // the hole is a hand reaching for it (`interact::right_click_on_a_thing_lying`).
    host.seconds(0.6);
    host.pick_up_round(3.0);

    // The bundle into it: an ordinary placement, a tap on glass. **Big and
    // plain in the open pit**, the owner's word -- photographed close and
    // from three steps.
    put_in_the_hole(&mut host, BLOCK_CACHE_BUNDLE, hole);
    photograph(&mut host, hole, 1.0, 2.3, "cache/bundle_close");
    photograph(&mut host, hole, 3.0, 2.27, "cache/bundle_three_steps");

    // Three stacks go in and a fourth does not: a hide is tied round one
    // load. The container screen's own shift-click, a tap on glass.
    for (block, count) in [(t::BLOCK_COPPER_INGOT, 12), (t::BLOCK_FLINT, 5), (t::BLOCK_BONE, 3), (t::BLOCK_STICK, 7)] {
        host.give(block, count);
    }
    open(&mut host, hole);
    for block in [t::BLOCK_COPPER_INGOT, t::BLOCK_FLINT, t::BLOCK_BONE, t::BLOCK_STICK] {
        host.chest_shift_click(pack_square(&host, block));
        host.frames(10);
    }
    assert!(
        host.until(3.0, |s| last_contents(s).count(t::BLOCK_COPPER_INGOT) == 12 && last_contents(s).count(t::BLOCK_BONE) == 3),
        "the stacks never went into the bundle"
    );
    let held = last_contents(&host);
    assert_eq!(held.slots().iter().flatten().count(), BUNDLE_SLOTS, "a bundle held other than three stacks");
    assert_eq!(held.count(t::BLOCK_STICK), 0, "a fourth stack went into a three-square bundle");
    assert_eq!(host.inventory.count(t::BLOCK_STICK), 7, "the fourth stack left the pack for nowhere");
    host.close_screens();

    // ...and earth over it: the ordinary placement, aimed at the bundle.
    host.give(t::BLOCK_DIRT, 2);
    host.select(t::BLOCK_DIRT);
    assert!(aim_at(&mut host, hole), "the bundle in the hole could not be aimed at");
    host.use_aimed();
    assert!(host.until(3.0, |s| s.block(hole) == Some(t::BLOCK_DIRT)), "the earth never went over the bundle: {:?}", host.block(hole));
    assert_eq!(host.inventory.count(t::BLOCK_DIRT), 1, "burying cost other than one clod");
    let (holder, buried) = host.server().cache_at(hole).expect("the server does not hold the cache");
    assert_eq!(holder, BLOCK_CACHE_BUNDLE);
    assert_eq!(buried.count(t::BLOCK_COPPER_INGOT), 12, "the server does not hold what was buried");
    photograph(&mut host, hole, 3.0, 2.27, "cache/buried");

    // **The other player comes later and walks over it.** What their client
    // has for the cell is earth -- the same earth the host's has -- and it
    // was never told anything was ever put there.
    let mut guest = host.join("digger");
    guest.stand_at(feet_on(hole.0, hole.2));
    guest.seconds(0.5);
    assert_eq!(guest.block(hole), Some(t::BLOCK_DIRT), "the guest's client does not have plain earth there");
    assert_eq!(guest.block(hole), host.block(hole), "the two clients disagree about the cell");
    assert!(guest.physics_solid(hole) && guest.player.grounded, "the guest does not stand on it as on earth");
    assert!(
        !guest.heard_any(|m| matches!(m, ServerMessage::ChestState { .. })),
        "the guest was told what is in a container it never opened"
    );
    assert!(
        guest.heard.iter().all(|m| !format!("{m:?}").contains(&format!("{hole:?}"))),
        "some message to the guest names the cache's cell"
    );
    photograph(&mut guest, hole, 2.2, 1.9, "cache/walked_over");

    // In the wrong place: earth, and nothing under it.
    guest.stand_at(feet_on(decoy.0 - 2, decoy.2));
    dig(&mut guest, decoy);
    assert_eq!(guest.block(decoy), Some(t::BLOCK_AIR), "a hole dug in the wrong place has something in it");

    // In the right one: the bundle stands in the open hole again, with the
    // three stacks in it, and opens for whoever dug it out.
    guest.stand_at(feet_on(hole.0 - 2, hole.2));
    dig(&mut guest, hole);
    assert!(
        guest.until(3.0, |s| s.block(hole) == Some(BLOCK_CACHE_BUNDLE)),
        "the bundle did not come back into the hole it was dug out of: {:?}",
        guest.block(hole)
    );
    assert!(guest.server().cache_at(hole).is_none(), "the cache is still listed after it was dug up");
    photograph(&mut guest, hole, 1.0, 2.3, "cache/dug_up");
    // The earth that came off it lies in the hole on the bundle; it is
    // taken up first, or the click at the bundle is a hand for the earth.
    guest.pick_up_round(3.0);
    open(&mut guest, hole);
    assert!(
        guest.until(3.0, |s| last_contents(s).count(t::BLOCK_COPPER_INGOT) == 12),
        "the guest opened the bundle and the ingots were not in it"
    );
    guest.send(ClientMessage::ChestQuickMove { side: primitive_shared::protocol::Side::Chest, slot: 0 });
    assert!(guest.until(3.0, |s| s.inventory.count(t::BLOCK_COPPER_INGOT) == 12), "the ingots never reached the guest's pack");
    no_corrections(&host);
    no_corrections(&guest);
}

#[test]
fn a_lidded_pot_goes_only_into_a_hole_and_holds_six() {
    let mut s = Scenario::new();
    s.server().console_command("/time noon");
    let (x0, z) = FIELD;
    let hole = (x0 + 3, GROUND, z + 8);
    s.stand_at(feet_on(hole.0 - 1, hole.2));

    // On open ground it is refused, and the player is told why.
    s.give(BLOCK_CACHE_POT, 1);
    s.select(BLOCK_CACHE_POT);
    let open_ground = (hole.0, hole.1 + 1, hole.2 + 2);
    s.look_at_face((open_ground.0, open_ground.1 - 1, open_ground.2), (0, 1, 0));
    s.frame();
    s.use_aimed();
    assert!(
        s.until(3.0, |s| s.heard_any(|m| matches!(m, ServerMessage::Notice { what: Notice::CacheGoesInAHole }))),
        "a pot on open ground was not refused in words"
    );
    s.seconds(0.5);
    assert_ne!(s.block(open_ground), Some(BLOCK_CACHE_POT), "a pot stood on open ground");
    assert_eq!(s.inventory.count(BLOCK_CACHE_POT), 1, "the refused pot was spent");

    // In a hole it stands, big, with its lid on -- and takes six stacks.
    s.server().place_block(hole.0, hole.1, hole.2, t::BLOCK_AIR);
    assert!(s.until(5.0, |s| s.block(hole) == Some(t::BLOCK_AIR)), "the hole never arrived");
    s.look_at_face((hole.0, hole.1 - 1, hole.2), (0, 1, 0));
    s.frame();
    s.use_aimed();
    assert!(s.until(3.0, |s| s.block(hole) == Some(BLOCK_CACHE_POT)), "the pot was not put in the hole");
    photograph(&mut s, hole, 1.0, 2.3, "cache/pot_close");
    photograph(&mut s, hole, 3.0, 2.27, "cache/pot_three_steps");
    let stacks = [t::BLOCK_COPPER_INGOT, t::BLOCK_FLINT, t::BLOCK_BONE, t::BLOCK_STICK, t::BLOCK_FIBER, t::BLOCK_CORD, t::BLOCK_PEBBLE];
    for block in stacks {
        s.give(block, 2);
    }
    open(&mut s, hole);
    for block in stacks {
        s.chest_shift_click(pack_square(&s, block));
        s.frames(10);
    }
    assert!(
        s.until(3.0, |s| last_contents(s).slots().iter().flatten().count() == POT_SLOTS),
        "the pot did not fill its six squares"
    );
    assert_eq!(
        stacks.iter().filter(|&&b| s.inventory.count(b) == 2).count(),
        1,
        "a seventh stack went into a six-square pot, or fewer than six did"
    );
    no_corrections(&s);
}

#[test]
fn a_jug_sealed_by_one_player_is_set_down_and_opened_by_another() {
    let mut host = Scenario::new();
    host.server().console_command("/time noon");
    let (x0, z) = FIELD;
    let spot = (x0 + 2, GROUND + 1, z + 6);
    host.stand_at(feet_on(spot.0 - 2, spot.2));
    let water = t::jug_of(primitive_shared::body::Water::Fresh);
    host.give(water, 1);
    host.give(t::BLOCK_BEESWAX, 2);

    // The wax dropped on the jug: what the pack screen sends for the drag
    // (`inventory_screen::Intent::SealJug`, tested there by the finger).
    let from = (0..host.inventory.slots().len()).find(|&i| host.inventory.block_in(i) == Some(t::BLOCK_BEESWAX)).unwrap();
    let jug = (0..host.inventory.slots().len()).find(|&i| host.inventory.block_in(i) == Some(water)).unwrap();
    host.send(ClientMessage::SealJug { from: from as u8, jug: jug as u8 });
    assert!(
        host.until(3.0, |s| s.inventory.block_in(jug).is_some_and(|b| seal::seal_of(b) == Some(Seal::Wax))),
        "the jug was never sealed: {:?}",
        host.inventory.block_in(jug)
    );
    assert_eq!(host.inventory.count(t::BLOCK_BEESWAX), 1, "a seal cost other than one lump of wax");
    let sealed = host.inventory.block_in(jug).unwrap();
    assert_eq!(
        crate::ui::names::condition(sealed, crate::ui::lang::Language::Russian).as_deref(),
        Some("под воском"),
        "the tooltip does not say what the jug is sealed with"
    );

    // Set down on the grass: the modifier and the use gesture.
    host.select(sealed);
    host.look_at_face((spot.0, spot.1 - 1, spot.2), (0, 1, 0));
    host.hold(Action::Sprint);
    host.use_aimed();
    host.release(Action::Sprint);
    assert!(host.until(3.0, |s| s.block(spot).is_some_and(t::is_set_down)), "the sealed jug was never set down");
    {
        // From beside and above, at the jug on the grass, drawn in as a
        // speck wearing its own picture -- the offscreen tool draws no item
        // lying in a cell.
        let at = DVec3::new(spot.0 as f64 + 0.5, spot.1 as f64 + 0.2, spot.2 as f64 + 0.5);
        let from = at + DVec3::new(-1.6, 1.3, 0.4);
        let kept = (host.camera.position, host.camera.yaw, host.camera.pitch);
        let dir = (at - from).as_vec3().normalize();
        host.camera.position = from;
        host.camera.yaw = dir.z.atan2(dir.x);
        host.camera.pitch = dir.y.asin();
        host.shot_with("seal/set_down", &[(at, 0.2, sealed)]);
        (host.camera.position, host.camera.yaw, host.camera.pitch) = kept;
    }

    // The other player comes, takes it up and opens it.
    let mut guest = host.join("thirsty");
    guest.stand_at(feet_on(spot.0 + 2, spot.2));
    assert!(guest.until(3.0, |s| s.block(spot).is_some_and(t::is_set_down)), "the guest never saw the jug on the grass");
    assert!(aim_at(&mut guest, spot), "the guest could not aim at the jug");
    guest.use_aimed();
    assert!(
        guest.until(3.0, |s| (0..s.inventory.slots().len()).any(|i| s.inventory.block_in(i) == Some(sealed))),
        "the guest did not take the jug up still sealed"
    );
    guest.select(sealed);
    guest.look_at_face((spot.0 + 3, GROUND, spot.2), (0, 1, 0));
    guest.use_aimed();
    assert!(
        guest.until(3.0, |s| s.inventory.count(water) == 1 && (0..s.inventory.slots().len()).all(|i| s.inventory.block_in(i) != Some(sealed))),
        "using the sealed jug did not break the seal and leave the water"
    );
    assert_eq!(guest.inventory.count(t::BLOCK_BEESWAX), 0, "breaking the seal gave the wax back");
    no_corrections(&host);
    no_corrections(&guest);
}

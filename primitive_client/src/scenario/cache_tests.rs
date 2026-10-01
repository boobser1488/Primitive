//! The cache and the seal, played by two people on one server: one buries a
//! stack in a hole by the road and the other walks over it, sees earth,
//! digs in the wrong place and then the right one; one seals a jug of water
//! and sets it down, and the other picks it up and breaks the seal.
//!
//! Two clients and not one, because both mechanics are about what one
//! player is told because of what the *other* did: a cache is worth exactly
//! as much as the second client cannot learn about it, and a seal is a fact
//! that has to cross from one pack to the other through the ground.

use super::*;
use primitive_shared::inventory::Stack;
use primitive_shared::seal::{self, Seal};
use primitive_shared::types as t;

fn no_corrections(s: &Scenario) {
    assert!(s.corrections.is_empty(), "the server corrected the player: {:?}", s.corrections);
}

/// A picture of the top of `cell` from a pace back and above, the camera put
/// back where it was after.
fn photograph(s: &mut Scenario, cell: (i32, i32, i32), name: &str) {
    let at = DVec3::new(cell.0 as f64 + 0.5, cell.1 as f64 + 1.0, cell.2 as f64 + 0.5);
    let from = at + DVec3::new(-2.2, 1.9, 0.6);
    let kept = (s.camera.position, s.camera.yaw, s.camera.pitch);
    let dir = (at - from).as_vec3().normalize();
    s.camera.position = from;
    s.camera.yaw = dir.z.atan2(dir.x);
    s.camera.pitch = dir.y.asin();
    s.shot(name);
    (s.camera.position, s.camera.yaw, s.camera.pitch) = kept;
}

/// Aims at `cell` from the heights a player tries, until the crosshair is on
/// it: a stack lying in a hole is a small thing at the bottom of a cell.
fn aim_at(s: &mut Scenario, cell: (i32, i32, i32)) -> bool {
    [0.06f64, 0.12, 0.25, 0.45].into_iter().any(|up| {
        s.look_at(DVec3::new(cell.0 as f64 + 0.5, cell.1 as f64 + up, cell.2 as f64 + 0.5));
        s.frame();
        s.aimed().map(|(at, _)| at) == Some(cell)
    })
}

/// Digs the block at `cell` out by hand from where the player stands, and
/// then steps down into what is left to pick up whatever came out of it.
fn dig_and_step_in(s: &mut Scenario, cell: (i32, i32, i32)) {
    let found = [0.5f64, 0.8, 0.95].into_iter().any(|up| {
        s.look_at(DVec3::new(cell.0 as f64 + 0.5, cell.1 as f64 + up, cell.2 as f64 + 0.5));
        s.frame();
        s.aimed().map(|(at, _)| at) == Some(cell)
    });
    assert!(found, "{cell:?} could not be aimed at to dig");
    s.input.breaking = true;
    // Twenty-five seconds, the clay bank's: dirt by hand is a few, and the
    // rest is a machine with a whole suite on it.
    let gone = s.until(25.0, |s| s.block(cell).is_none_or(|b| b == t::BLOCK_AIR));
    s.input.breaking = false;
    assert!(gone, "{cell:?} would not dig out by hand: {:?}", s.block(cell).map(t::block_name));
    s.seconds(0.3);
    s.stand_at((cell.0 as f64 + 0.5, cell.1 as f64, cell.2 as f64 + 0.5));
    s.seconds(1.0);
}

#[test]
fn a_cache_buried_by_one_player_is_earth_to_another_until_they_dig_in_the_right_place() {
    use crate::platform::touch::{Hit, Touch};
    use crate::platform::{Size, TouchPhase};
    let mut host = Scenario::new();
    host.server().console_command("/time noon");
    let (x0, z) = FIELD;
    let hole = (x0 + 3, GROUND, z + 1);
    let decoy = (x0 + 3, GROUND, z + 4);

    // A hole, dug by the road: one cell of the turf out.
    host.server().place_block(hole.0, hole.1, hole.2, t::BLOCK_AIR);
    host.stand_at(feet_on(hole.0 - 1, hole.2));
    assert!(host.until(5.0, |s| s.block(hole) == Some(t::BLOCK_AIR)), "the hole never arrived");

    // Twelve copper ingots into it -- **by HIDE on the glass**, the one
    // thumb a phone has for it, pressed where it is drawn.
    host.give(t::BLOCK_COPPER_INGOT, 12);
    host.select(t::BLOCK_COPPER_INGOT);
    host.look_at_face((hole.0, hole.1 - 1, hole.2), (0, 1, 0));
    host.frame();
    let phone = Size { width: 2712, height: 1220 };
    let arrangement = crate::settings::TouchLayout::default();
    let slot = (0..crate::settings::TouchLayout::BUTTONS)
        .find(|&i| arrangement.buttons[i].emits == crate::settings::Emits::Act)
        .expect("the arrangement has no act button");
    let mut touch = Touch::default();
    touch.resize(phone, arrangement, 1.0);
    let held = host.inventory.block_in(host.input.hotbar_slot);
    touch.set_hide_here(crate::hole_to_hide_in(&host.chunks, &host.camera, held).is_some());
    let button = touch.layout().buttons[slot];
    assert!(button.shown, "HIDE did not come on the glass over the hole with ingots in hand");
    assert_eq!(
        crate::settings::Emits::Act.label_as(touch.layout().act(), crate::ui::lang::Language::Russian),
        "СПРЯТАТЬ",
        "the act button over a hole is not HIDE"
    );
    assert_eq!(touch.handle(9, TouchPhase::Started, button.centre.0, button.centre.1, std::time::Instant::now()), Hit::Pressed(slot));
    assert!(touch.take_hide(), "the press over the hole was not handed to the game");
    assert!(crate::hide_in_the_hole(&host.chunks, &host.camera, held, &host.net), "HIDE sent nothing");
    touch.handle(9, TouchPhase::Ended, button.centre.0, button.centre.1, std::time::Instant::now());
    assert!(
        host.until(3.0, |s| s.block(hole).is_some_and(t::is_set_down) && s.inventory.count(t::BLOCK_COPPER_INGOT) == 0),
        "the whole stack did not go into the hole: {:?}, {} left in the pack",
        host.block(hole),
        host.inventory.count(t::BLOCK_COPPER_INGOT)
    );
    // The offscreen tool draws no item lying in a cell, so the ingots are
    // drawn in as a speck where they lie (`Scenario::shot_with`).
    host.shot_with(
        "cache/laid_in_the_hole",
        &[(DVec3::new(hole.0 as f64 + 0.5, hole.1 as f64 + 0.12, hole.2 as f64 + 0.5), 0.12, t::BLOCK_COPPER_INGOT)],
    );

    // ...and earth over it: the ordinary placement, aimed into the hole.
    host.give(t::BLOCK_DIRT, 2);
    host.select(t::BLOCK_DIRT);
    assert!(aim_at(&mut host, hole), "the stack in the hole could not be aimed at");
    host.use_aimed();
    assert!(host.until(3.0, |s| s.block(hole) == Some(t::BLOCK_DIRT)), "the earth never went over the stack: {:?}", host.block(hole));
    assert_eq!(host.inventory.count(t::BLOCK_DIRT), 1, "burying cost other than one clod");
    assert_eq!(
        host.server().cache_at(hole),
        Some(Stack::new(t::BLOCK_COPPER_INGOT, 12)),
        "the server does not hold the cache"
    );
    host.shot("cache/buried");

    // **The other player comes later and walks over it.** What their client
    // has for the cell is earth -- the same earth the host's has -- and it
    // was never told anything was ever laid there.
    let mut guest = host.join("digger");
    guest.stand_at(feet_on(hole.0, hole.2));
    guest.seconds(0.5);
    assert_eq!(guest.block(hole), Some(t::BLOCK_DIRT), "the guest's client does not have plain earth there");
    assert_eq!(guest.block(hole), host.block(hole), "the two clients disagree about the cell");
    assert!(guest.physics_solid(hole) && guest.player.grounded, "the guest does not stand on it as on earth");
    assert!(
        !guest.heard_any(|m| matches!(m, ServerMessage::SetDownItem { .. }) || matches!(m, ServerMessage::ChestState { .. })),
        "the guest was told something lies in the ground"
    );
    assert!(
        guest.heard.iter().all(|m| !format!("{m:?}").contains(&format!("{hole:?}"))),
        "some message to the guest names the cache's cell"
    );
    // What the guest's client draws there, from a pace back: earth.
    photograph(&mut guest, hole, "cache/walked_over");

    // In the wrong place: earth, and nothing in it.
    guest.stand_at(feet_on(decoy.0 - 1, decoy.2));
    dig_and_step_in(&mut guest, decoy);
    assert_eq!(guest.inventory.count(t::BLOCK_COPPER_INGOT), 0, "a hole dug in the wrong place gave ingots");

    // In the right one: the ingots come up with the last of the earth.
    guest.stand_at(feet_on(hole.0 - 1, hole.2));
    dig_and_step_in(&mut guest, hole);
    assert!(
        guest.until(5.0, |s| s.inventory.count(t::BLOCK_COPPER_INGOT) == 12),
        "digging the cache out did not give the ingots: {} in the pack",
        guest.inventory.count(t::BLOCK_COPPER_INGOT)
    );
    assert_eq!(guest.server().cache_at(hole), None, "the cache is still listed after it was dug up");
    guest.shot("cache/dug_up");
    no_corrections(&host);
    no_corrections(&guest);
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

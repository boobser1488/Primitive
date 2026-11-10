//! The spit, played: set up over a lit campfire, a fish put on it, the use
//! button held with an empty hand so it turns a quarter at a time until
//! every side is done, and taken off crouched -- finer than the fire's
//! screen makes it. And the failure: a haunch put on and left alone, its
//! underside charred black while its top stays raw, and taken off raw.
//!
//! Through the real client and the real server: the placement, the click
//! and the held button are the game's own, the turns are counted against
//! the mortar's floor and land as block changes, the heat is the server's
//! (`logic::spits`) and told back (`ServerMessage::Roasting`), and the
//! piece comes round on the client's spring (`logic::spit`).
//!
//! ```text
//! PRIMITIVE_SCENARIO_SHOTS=<absolute dir> cargo test -p primitive_client --lib scenario::spit_tests -- --nocapture
//! ```

use super::*;
use primitive_shared::spit::{self, BLOCK_SPIT};
use primitive_shared::types as t;

fn no_corrections(s: &Scenario) {
    assert!(s.corrections.is_empty(), "the server corrected the player: {:?}", s.corrections);
}

fn photograph(s: &mut Scenario, cell: (i32, i32, i32), name: &str) {
    // From the south, across the spit's axis, and low enough to have the
    // fire under it in the picture: the roast is judged by whether the fire
    // is under its middle.
    photograph_from(s, cell, name, DVec3::new(0.0, 0.8, 1.7));
}

/// The same from a corner, for the posts: their feet stand on the ground
/// outside the ring, and from the front the ring hides where.
fn photograph_diagonal(s: &mut Scenario, cell: (i32, i32, i32), name: &str) {
    photograph_from(s, cell, name, DVec3::new(-1.5, 0.9, 1.4));
}

fn photograph_from(s: &mut Scenario, cell: (i32, i32, i32), name: &str, offset: DVec3) {
    let at = DVec3::new(cell.0 as f64 + 0.5, cell.1 as f64 + 0.05, cell.2 as f64 + 0.5);
    let from = at + offset;
    let kept = (s.camera.position, s.camera.yaw, s.camera.pitch);
    let dir = (at - from).as_vec3().normalize();
    s.camera.position = from;
    s.camera.yaw = dir.z.atan2(dir.x);
    s.camera.pitch = dir.y.asin();
    s.shot(name);
    (s.camera.position, s.camera.yaw, s.camera.pitch) = kept;
}

fn aim_at(s: &mut Scenario, cell: (i32, i32, i32)) -> bool {
    [0.65f64, 0.6, 0.7, 0.5, 0.4].into_iter().any(|up| {
        s.look_at(DVec3::new(cell.0 as f64 + 0.5, cell.1 as f64 + up, cell.2 as f64 + 0.5));
        s.frame();
        s.aimed().map(|(at, _)| at) == Some(cell)
    })
}

fn empty_hand(s: &mut Scenario) {
    let slot = (0..crate::logic::inventory::HOTBAR_SLOTS)
        .find(|&slot| s.inventory.block_in(slot).is_none())
        .expect("no empty square on the belt");
    s.input.hotbar_slot = slot;
    s.send(ClientMessage::SelectSlot { slot: slot as u8 });
    s.frames(3);
}

/// The last thing heard of the roast at `cell`.
fn roasting(s: &Scenario, cell: (i32, i32, i32)) -> Option<[u8; 4]> {
    s.heard.iter().rev().find_map(|m| match m {
        ServerMessage::Roasting { at, sides } if *at == cell => Some(*sides),
        _ => None,
    })
}

/// A lit campfire with logs in it, and a spit set up over it by the
/// player's own click at the fire. Answers the spit's cell.
fn a_spit_over_a_fire(s: &mut Scenario) -> (i32, i32, i32) {
    use primitive_shared::inventory::{Inventory, Stack};
    s.server().console_command("/time noon");
    let (x0, z) = FIELD;
    let fire = (x0 + 3, GROUND + 1, z + 1);
    // Stood there first: the fire is built into a chunk the client has.
    s.stand_at(feet_on(fire.0 - 2, fire.2));
    s.seconds(0.5);
    s.build(&[(fire, t::BLOCK_CAMPFIRE_LIT)]);
    let mut store = Inventory::chest();
    store.put_in_slot(primitive_shared::hearth::FUEL_SLOT, Stack::new(t::BLOCK_LOG, 3));
    s.server().fill_container(fire, store);
    let over = (fire.0, fire.1 + 1, fire.2);
    s.give(BLOCK_SPIT, 1);
    s.select(BLOCK_SPIT);
    // At the fire's embers, low: the ring is a low model and a look at the
    // top of its cell goes over it.
    let on_fire = [0.1f64, 0.2, 0.05, 0.3].into_iter().any(|up| {
        s.look_at(DVec3::new(fire.0 as f64 + 0.5, fire.1 as f64 + up, fire.2 as f64 + 0.5));
        s.frame();
        s.aimed().map(|(at, _)| at) == Some(fire)
    });
    assert!(on_fire, "the fire could not be aimed at");
    s.use_aimed();
    assert!(
        s.until(3.0, |s| s.block(over) == Some(BLOCK_SPIT)),
        "the spit was not set up over the fire: {:?} (aimed {:?}, fire {:?}, told {:?})",
        s.block(over),
        s.aimed(),
        s.block(fire),
        s.heard.iter().filter(|m| matches!(m, ServerMessage::Notice { .. })).collect::<Vec<_>>()
    );
    over
}

/// Puts one `raw` on the spit at `cell` with the ordinary click.
fn put_on(s: &mut Scenario, cell: (i32, i32, i32), raw: t::BlockId) {
    s.give(raw, 1);
    s.select(raw);
    assert!(aim_at(s, cell), "the spit could not be aimed at");
    s.use_aimed();
    assert!(s.until(2.0, |s| s.block(cell).and_then(spit::piece).is_some()), "the piece did not go on: {:?}", s.block(cell));
}

/// Takes the piece off crouched, and answers the stack it came off as.
fn take_off(s: &mut Scenario, cell: (i32, i32, i32), comes_as: t::BlockId) -> primitive_shared::inventory::Stack {
    empty_hand(s);
    s.hold(Action::Rein);
    s.frames(3);
    assert!(aim_at(s, cell));
    s.use_aimed();
    assert!(s.until(2.0, |s| s.block(cell) == Some(BLOCK_SPIT)), "the piece did not come off");
    s.release(Action::Rein);
    s.frames(3);
    let slot = (0..crate::logic::inventory::SLOTS)
        .find(|&slot| s.inventory.block_in(slot).is_some_and(|b| t::block_kind(b) == comes_as))
        .unwrap_or_else(|| panic!("no {} in the pack", t::block_name(comes_as)));
    s.inventory.slots()[slot].expect("the slot it was found in")
}

#[test]
fn a_fish_turned_on_a_held_button_roasts_on_every_side_and_comes_off_finer_than_the_embers_make_it() {
    let mut s = Scenario::new();
    let at = a_spit_over_a_fire(&mut s);
    photograph(&mut s, at, "spit/bare");
    put_on(&mut s, at, t::BLOCK_RAW_FISH);
    photograph(&mut s, at, "spit/raw");
    photograph_diagonal(&mut s, at, "spit/raw_diagonal");

    // **Turned**: the use button held with an empty hand at the spit.
    empty_hand(&mut s);
    assert!(aim_at(&mut s, at));
    s.press_use(true);
    let mut turns_seen = 0;
    let mut last_facing = s.block(at).map(spit::facing);
    let done = s.until(240.0, |s| {
        let facing = s.block(at).map(spit::facing);
        if facing != last_facing {
            turns_seen += 1;
            last_facing = facing;
        }
        roasting(s, at).is_some_and(|sides| sides.iter().all(|&h| h >= 128))
    });
    s.press_use(false);
    assert!(done, "a held button never got every side done: {:?}", roasting(&s, at));
    assert!(turns_seen >= 8, "the spit turned only {turns_seen} times");
    let sides = roasting(&s, at).unwrap();
    assert!(sides.iter().all(|&h| h < 255), "a side charred under steady turning: {sides:?}");
    assert!(s.sounds().contains(&crate::audio::Sfx::FireCrackle), "no sizzle of fat in the fire");
    // A quarter turn, caught on its way round.
    s.press_use(true);
    let mut caught = false;
    for _ in 0..120 {
        s.frame();
        let moving = s.chunks.spits.moving(|(x, y, z)| s.chunks.block_at(x, y, z).filter(|&b| spit::piece(b).is_some()).map(spit::facing));
        if moving && !caught {
            photograph(&mut s, at, "spit/mid_turn");
            caught = true;
        }
    }
    s.press_use(false);
    assert!(caught, "the piece was never seen coming round");
    s.seconds(1.0);
    photograph(&mut s, at, "spit/done");
    photograph_diagonal(&mut s, at, "spit/done_diagonal");

    let roast = take_off(&mut s, at, t::BLOCK_COOKED_FISH);
    assert!(
        roast.quality().byte() >= spit::DONE_QUALITY,
        "an evenly turned fish came off at quality {}",
        roast.quality().byte()
    );
    no_corrections(&s);
}

#[test]
fn a_haunch_left_unturned_chars_underneath_while_its_top_stays_raw_and_comes_off_raw() {
    let mut s = Scenario::new();
    let at = a_spit_over_a_fire(&mut s);
    put_on(&mut s, at, t::BLOCK_RAW_MEAT);
    // Walked away from: nothing turns it, and the fire does what it does.
    let charred = s.until(150.0, |s| roasting(s, at).is_some_and(|sides| sides[0] == 255));
    assert!(charred, "the side down never charred: {:?}", roasting(&s, at));
    let sides = roasting(&s, at).unwrap();
    assert!(sides[2] < 64, "the top was not raw when the bottom was black: {sides:?}");
    photograph(&mut s, at, "spit/charred_underneath");
    let back = take_off(&mut s, at, t::BLOCK_RAW_MEAT);
    assert_eq!(t::block_kind(back.block), t::BLOCK_RAW_MEAT, "a haunch raw on top came off as anything but raw");
    no_corrections(&s);
}

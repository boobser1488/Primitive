//! The mortar, played: put down by the road, three cornflowers into it, the
//! use button held over it with an empty hand until the bowl is paste, the
//! paste taken out, and a wool tunic dyed blue with it and put on.
//!
//! Through the real client and the real server: the click and the held
//! button are the game's own (`interact::right_click_on_the_world`,
//! `frame::hands`), the strokes are counted by the server against its floor,
//! the pestle and the bowl's contents are moved by what it says
//! (`ServerMessage::Pounded`, `logic::mortar`), and the crumbs and the knock
//! are the frame's.

use super::*;
use primitive_shared::dye::{dye_of, Dye};
use primitive_shared::mortar::{self, BLOCK_DYE_BLUE, BLOCK_MORTAR_BOWL};
use primitive_shared::types as t;

fn no_corrections(s: &Scenario) {
    assert!(s.corrections.is_empty(), "the server corrected the player: {:?}", s.corrections);
}

/// A picture of the bowl at `cell`, close and from above, the camera put
/// back after.
fn photograph(s: &mut Scenario, cell: (i32, i32, i32), name: &str) {
    let at = DVec3::new(cell.0 as f64 + 0.5, cell.1 as f64 + 0.3, cell.2 as f64 + 0.5);
    let from = at + DVec3::new(-0.75, 0.85, 0.45);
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
    [0.3f64, 0.15, 0.4, 0.05].into_iter().any(|up| {
        s.look_at(DVec3::new(cell.0 as f64 + 0.5, cell.1 as f64 + up, cell.2 as f64 + 0.5));
        s.frame();
        s.aimed().map(|(at, _)| at) == Some(cell)
    })
}

/// An empty square of the belt in the hand: the hand that holds the pestle.
fn empty_hand(s: &mut Scenario) {
    let slot = (0..crate::logic::inventory::HOTBAR_SLOTS)
        .find(|&slot| s.inventory.block_in(slot).is_none())
        .expect("no empty square on the belt");
    s.input.hotbar_slot = slot;
    s.send(ClientMessage::SelectSlot { slot: slot as u8 });
    s.frames(3);
}

fn slot_of(s: &Scenario, kind: t::BlockId) -> usize {
    (0..crate::logic::inventory::SLOTS)
        .find(|&slot| s.inventory.block_in(slot).is_some_and(|b| t::block_kind(b) == kind))
        .unwrap_or_else(|| panic!("no {} in the pack", t::block_name(kind)))
}

/// The last stroke the server counted at `cell`: done, of.
fn pounded(s: &Scenario, cell: (i32, i32, i32)) -> Option<(u8, u8)> {
    s.heard.iter().rev().find_map(|m| match m {
        ServerMessage::Pounded { at, done, of } if *at == cell => Some((*done, *of)),
        _ => None,
    })
}

#[test]
fn a_bowl_of_cornflowers_is_pounded_to_blue_and_a_tunic_dyed_with_it() {
    let mut s = Scenario::new();
    s.server().console_command("/time noon");
    let (x0, z) = FIELD;
    let bowl = (x0 + 3, GROUND + 1, z + 1);
    s.stand_at(feet_on(bowl.0 - 1, bowl.2));
    s.seconds(0.5);

    // **Put down** like any block: the ordinary right click at the turf.
    s.give(BLOCK_MORTAR_BOWL, 1);
    s.select(BLOCK_MORTAR_BOWL);
    s.look_at_face((bowl.0, bowl.1 - 1, bowl.2), (0, 1, 0));
    s.frame();
    s.use_aimed();
    assert!(s.until(3.0, |s| s.block(bowl) == Some(BLOCK_MORTAR_BOWL)), "the mortar was not put down: {:?}", s.block(bowl));
    photograph(&mut s, bowl, "mortar/empty");

    // **Three cornflowers in**, a click each.
    s.give(t::BLOCK_CORNFLOWER, 3);
    s.select(t::BLOCK_CORNFLOWER);
    for n in 1..=3u32 {
        assert!(aim_at(&mut s, bowl), "the bowl could not be aimed at");
        s.use_aimed();
        assert!(
            s.until(2.0, |s| s.block(bowl).and_then(mortar::contents).is_some_and(|c| c.count == n)),
            "handful {n} did not go in: {:?}",
            s.block(bowl).and_then(mortar::contents)
        );
    }
    assert_eq!(s.inventory.count(t::BLOCK_CORNFLOWER), 0, "the flowers stayed in the pack");
    photograph(&mut s, bowl, "mortar/raw");

    // **Pounded**: the use button held over the bowl with an empty hand.
    empty_hand(&mut s);
    assert!(aim_at(&mut s, bowl));
    let needed = mortar::GRINDS[mortar::grind_of(t::BLOCK_CORNFLOWER).unwrap()].strokes * 3;
    s.press_use(true);
    let ground = s.until(needed as f32 * mortar::STROKE_SECONDS + 4.0, |s| {
        s.block(bowl).and_then(mortar::contents).is_some_and(|c| c.ground)
    });
    s.press_use(false);
    assert!(ground, "{needed} strokes' worth of holding did not make paste: last heard {:?}", pounded(&s, bowl));
    assert_eq!(pounded(&s, bowl), Some((needed as u8, needed as u8)), "the strokes were not counted one by one to the end");
    let strokes = s.heard.iter().filter(|m| matches!(m, ServerMessage::Pounded { .. })).count();
    assert_eq!(strokes, needed as usize, "held for the bowl, {strokes} strokes were counted where {needed} were wanted");
    no_corrections(&s);
    photograph(&mut s, bowl, "mortar/paste");

    // **The paste out**: a click with the empty hand.
    assert!(aim_at(&mut s, bowl));
    s.use_aimed();
    assert!(s.until(2.0, |s| s.inventory.count(BLOCK_DYE_BLUE) == 3), "the paste did not come out: {:?}", s.block(bowl));
    assert_eq!(s.block(bowl), Some(BLOCK_MORTAR_BOWL), "the bowl was not empty after");

    // **A tunic dyed**: the paste dropped on it in the pack (the screen's
    // `Intent::Dye`, a message of two slots), then put on.
    s.give(t::BLOCK_WOOL_TUNIC, 1);
    s.frames(5);
    let (paste, tunic) = (slot_of(&s, BLOCK_DYE_BLUE), slot_of(&s, t::BLOCK_WOOL_TUNIC));
    s.send(ClientMessage::Dye { paste: paste as u8, garment: tunic as u8 });
    assert!(
        s.until(2.0, |s| s.inventory.block_in(tunic).and_then(dye_of) == Some(Dye::Blue)),
        "the tunic did not come out blue: {:?}",
        s.inventory.block_in(tunic)
    );
    assert_eq!(s.inventory.count(BLOCK_DYE_BLUE), 1, "a tunic soaks up two pastes");
    s.send(ClientMessage::Equip { slot: tunic as u8 });
    assert!(
        s.until(2.0, |s| s.equipment.slots().iter().flatten().any(|w| dye_of(w.block) == Some(Dye::Blue))),
        "the blue tunic was not put on"
    );
    let worn = s.equipment.slots().iter().flatten().find(|w| t::block_kind(w.block) == t::BLOCK_WOOL_TUNIC).expect("worn");
    assert_ne!(
        crate::logic::player_model::garment_layer(worn.block),
        crate::logic::player_model::garment_layer(t::BLOCK_WOOL_TUNIC),
        "the blue tunic is drawn on the body in the undyed wool's sheet"
    );
    no_corrections(&s);
}

#[test]
fn the_pestle_goes_round_and_down_and_throws_crumbs_while_the_button_is_held() {
    let mut s = Scenario::new();
    s.server().console_command("/time noon");
    let (x0, z) = FIELD;
    let bowl = (x0 + 6, GROUND + 1, z + 1);
    s.stand_at(feet_on(bowl.0 - 1, bowl.2));
    s.seconds(0.5);
    s.server().place_block(bowl.0, bowl.1, bowl.2, mortar::loaded(mortar::Contents { grind: 2, count: 4, ground: false }));
    assert!(s.until(3.0, |s| s.block(bowl).is_some_and(mortar::is_mortar)), "the bowl never arrived");
    photograph(&mut s, bowl, "mortar/stones_0");

    empty_hand(&mut s);
    assert!(aim_at(&mut s, bowl));
    s.press_use(true);
    let rest = crate::engine::mesh::PestlePose::REST;
    let mut poses_off_rest = 0;
    let mut crumbs = 0;
    let mut mid_shot = false;
    let mut half_shot = false;
    let needed = mortar::GRINDS[2].strokes * 4;
    for _ in 0..(needed as f32 * mortar::STROKE_SECONDS * 60.0 + 240.0) as usize {
        s.frame();
        let pose = s.chunks.mortars.drawn().find(|(c, _, _)| *c == bowl).map(|(_, _, p)| crate::logic::mortar::pestle_pose(p));
        if pose.is_some_and(|p| p != rest) {
            poses_off_rest += 1;
        }
        crumbs = crumbs.max(s.specks_thrown());
        let ground = s.chunks.mortars.drawn_at(bowl);
        // Mid-stroke, the pestle well out on its round: a picture of it.
        if !mid_shot && pose.is_some_and(|p| p.offset[0] < -1.5 / 16.0) {
            photograph(&mut s, bowl, "mortar/mid_stroke");
            mid_shot = true;
        }
        if !half_shot && ground >= 0.5 && pose == Some(rest) {
            photograph(&mut s, bowl, "mortar/stones_50");
            half_shot = true;
        }
        if s.block(bowl).and_then(mortar::contents).is_some_and(|c| c.ground) {
            break;
        }
    }
    s.press_use(false);
    s.seconds(1.0);
    photograph(&mut s, bowl, "mortar/stones_100");
    assert_eq!(s.block(bowl).and_then(mortar::contents).map(|c| c.ground), Some(true), "four stones were not pounded to ochre");
    assert!(poses_off_rest > 60, "the pestle hardly moved: {poses_off_rest} frames off its rest");
    assert!(mid_shot, "the pestle never went out round the bowl");
    assert!(crumbs > 0, "no crumbs flew");
    assert!(s.sounds().contains(&crate::audio::Sfx::WorkMason), "no knock of stone on stone");
    // And it comes to rest: no frame of it left moving once the work stops.
    assert!(!s.chunks.mortars.moving(), "the pestle went on moving after the last stroke");
    no_corrections(&s);
}

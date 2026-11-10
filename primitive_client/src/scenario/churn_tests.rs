//! The churn, played: put down, a jug of milkings poured in, the use button
//! held over it with an empty hand -- let go halfway, which brings no
//! butter, and held again until it comes -- the butter lifted out and the
//! buttermilk dipped into a bowl. And the same churning from a phone's
//! glass, with the act button held as WORK.
//!
//! Through the real client and the real server: the click and the held
//! button are the game's own (`interact::right_click_on_the_world`,
//! `frame::hands`), the strokes are counted by the server against the
//! mortar's floor and told back in the pestle's message
//! (`ServerMessage::Pounded`), the dasher and the milk are moved by what it
//! says (`logic::mortar`), and the drops and the slosh are the frame's.
//!
//! ```text
//! PRIMITIVE_SCENARIO_SHOTS=<absolute dir> cargo test -p primitive_client --lib scenario::churn_tests -- --nocapture
//! ```

use super::*;
use primitive_shared::churn::{self, Stage, BLOCK_BOWL_BUTTERMILK, BLOCK_BUTTER, BLOCK_CHURN};
use primitive_shared::types as t;

fn no_corrections(s: &Scenario) {
    assert!(s.corrections.is_empty(), "the server corrected the player: {:?}", s.corrections);
}

/// A picture of the churn at `cell`, close and from above, the camera put
/// back after.
fn photograph(s: &mut Scenario, cell: (i32, i32, i32), name: &str) {
    // Aimed at the lid, from far enough over it to look down the hole, where
    // the milk and the butter are seen (the tub is a block and an eighth
    // tall and its dasher's handle another half over that).
    let at = DVec3::new(cell.0 as f64 + 0.5, cell.1 as f64 + 1.0, cell.2 as f64 + 0.5);
    let from = at + DVec3::new(-0.55, 1.15, 0.8);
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
    [0.5f64, 0.3, 0.7, 0.15].into_iter().any(|up| {
        s.look_at(DVec3::new(cell.0 as f64 + 0.5, cell.1 as f64 + up, cell.2 as f64 + 0.5));
        s.frame();
        s.aimed().map(|(at, _)| at) == Some(cell)
    })
}

/// An empty square of the belt in the hand: the hand on the dasher.
fn empty_hand(s: &mut Scenario) {
    let slot = (0..crate::logic::inventory::HOTBAR_SLOTS)
        .find(|&slot| s.inventory.block_in(slot).is_none())
        .expect("no empty square on the belt");
    s.input.hotbar_slot = slot;
    s.send(ClientMessage::SelectSlot { slot: slot as u8 });
    s.frames(3);
}

/// What is in the churn at `cell`, as the client has it.
fn inside(s: &Scenario, cell: (i32, i32, i32)) -> Option<churn::Contents> {
    s.block(cell).and_then(churn::contents)
}

/// A churn put down by the ordinary click at the turf, with a full jug of
/// milk poured into it.
fn a_churn_of_milk(s: &mut Scenario) -> (i32, i32, i32) {
    s.server().console_command("/time noon");
    let (x0, z) = FIELD;
    let tub = (x0 + 3, GROUND + 1, z + 1);
    s.stand_at(feet_on(tub.0 - 1, tub.2));
    s.seconds(0.5);
    s.give(BLOCK_CHURN, 1);
    s.select(BLOCK_CHURN);
    s.look_at_face((tub.0, tub.1 - 1, tub.2), (0, 1, 0));
    s.frame();
    s.use_aimed();
    assert!(s.until(3.0, |s| s.block(tub) == Some(BLOCK_CHURN)), "the churn was not put down: {:?}", s.block(tub));
    photograph(s, tub, "churn/empty");

    let jug = primitive_shared::dairy::jug_of_milk(churn::HOLDS);
    s.give(jug, 1);
    s.select(jug);
    assert!(aim_at(s, tub), "the churn could not be aimed at");
    s.use_aimed();
    assert!(
        s.until(2.0, |s| inside(s, tub).is_some_and(|c| c.measures == churn::HOLDS)),
        "the jug did not pour: {:?}",
        inside(s, tub)
    );
    assert!(s.inventory.count(t::BLOCK_JUG) == 1, "the jug did not come back empty");
    photograph(s, tub, "churn/milk");
    tub
}

#[test]
fn a_jug_of_milk_is_churned_to_butter_only_when_the_strokes_are_all_given_and_the_buttermilk_is_dipped() {
    let mut s = Scenario::new();
    let tub = a_churn_of_milk(&mut s);
    let needed = churn::Contents { stage: Stage::Milk, measures: churn::HOLDS }.strokes_needed();

    // **Let go halfway**: the dasher stops, and milk is still milk.
    empty_hand(&mut s);
    assert!(aim_at(&mut s, tub));
    s.press_use(true);
    let mut down_frames = 0;
    let mut mid_shot = false;
    for _ in 0..(needed as f32 * 0.5 * churn::STROKE_SECONDS * 60.0) as usize {
        s.frame();
        let phase = s.chunks.mortars.drawn().find(|(c, _, _)| *c == tub).and_then(|(_, _, p)| p);
        let drop = crate::logic::mortar::dasher_drop(phase);
        if drop > 0.0 {
            down_frames += 1;
        }
        if !mid_shot && drop > crate::logic::mortar::DASHER_TRAVEL * 0.8 {
            photograph(&mut s, tub, "churn/mid_stroke");
            mid_shot = true;
        }
    }
    s.press_use(false);
    s.seconds(1.5);
    let half = s.chunks.mortars.drawn_at(tub);
    assert!(half > 0.3 && half < 0.7, "half the holding was {half} of the churning");
    assert_eq!(inside(&s, tub).map(|c| c.stage), Some(Stage::Milk), "the butter came from half the strokes");
    assert!(!s.chunks.mortars.moving(), "the dasher went on moving after the button was let go");
    assert!(down_frames > 60, "the dasher hardly moved: {down_frames} frames off its rest");
    assert!(mid_shot, "the dasher never went down the tub");
    photograph(&mut s, tub, "churn/half");

    // **Held again until it comes**: the count goes on from where it was.
    assert!(aim_at(&mut s, tub));
    s.press_use(true);
    let come = s.until(needed as f32 * churn::STROKE_SECONDS + 4.0, |s| {
        inside(s, tub).is_some_and(|c| c.stage == Stage::Come)
    });
    s.press_use(false);
    assert!(come, "the butter never came: {:?}", inside(&s, tub));
    let strokes = s.heard.iter().filter(|m| matches!(m, ServerMessage::Pounded { at, .. } if *at == tub)).count();
    assert_eq!(strokes, needed as usize, "{strokes} strokes were counted where {needed} were wanted");
    assert!(s.specks_thrown() > 0, "no milk flew out of the churn");
    assert!(s.sounds().contains(&crate::audio::Sfx::Wade), "no slosh");
    s.seconds(1.0);
    photograph(&mut s, tub, "churn/come");

    // **The butter out**: a click with the empty hand.
    assert!(aim_at(&mut s, tub));
    s.use_aimed();
    assert!(
        s.until(2.0, |s| s.inventory.count(BLOCK_BUTTER) == churn::butter_from(churn::HOLDS)),
        "the butter did not come out: {:?}",
        inside(&s, tub)
    );
    assert_eq!(inside(&s, tub).map(|c| c.stage), Some(Stage::Buttermilk));
    photograph(&mut s, tub, "churn/buttermilk");

    // **A bowl dips the buttermilk**, and the bowl of it is drunk.
    s.give(t::BLOCK_BOWL, 1);
    s.select(t::BLOCK_BOWL);
    assert!(aim_at(&mut s, tub));
    s.use_aimed();
    assert!(s.until(2.0, |s| s.inventory.count(BLOCK_BOWL_BUTTERMILK) == 1), "the bowl did not dip any buttermilk");
    assert_eq!(inside(&s, tub).map(|c| c.measures), Some(churn::HOLDS - 1), "the dip took more than a bowl");
    no_corrections(&s);
}

#[test]
fn on_glass_the_work_button_churns_for_as_long_as_the_thumb_is_held_and_goes_when_the_butter_comes() {
    use crate::platform::touch::{ActOnGlass, Hit, Touch};
    use crate::platform::{Size, TouchPhase};
    let mut s = Scenario::new();
    let tub = a_churn_of_milk(&mut s);
    empty_hand(&mut s);
    assert!(aim_at(&mut s, tub));

    let phone = Size { width: 2712, height: 1220 };
    let mut touch = Touch::default();
    let arrangement = crate::settings::TouchLayout::default();
    let slot = (0..crate::settings::TouchLayout::BUTTONS)
        .find(|&i| arrangement.buttons[i].emits == crate::settings::Emits::Act)
        .expect("the arrangement has no act button");
    // The glass, as the frame keeps it: laid out, and told what is aimed at
    // by the same test the event loop makes.
    let glass = |s: &Scenario, touch: &mut Touch| {
        touch.resize(phone, arrangement, 1.0);
        let held = s.inventory.block_in(s.input.hotbar_slot);
        let here = s.aimed().is_some_and(|(_, block)| crate::logic::mortar::worked_by_holding(block, held, s.player.crouched));
        touch.set_work_here(here);
    };
    glass(&s, &mut touch);
    let button = touch.layout().buttons[slot];
    assert!(button.shown, "no act button stood on the glass at a churn of milk");
    assert_eq!(touch.layout().act(), ActOnGlass::Work);
    assert_eq!(
        crate::settings::Emits::Act.label_as(touch.layout().act(), crate::ui::lang::Language::English),
        "WORK",
        "the act button at a churn of milk is not WORK"
    );
    let hit = touch.handle(7, TouchPhase::Started, button.centre.0, button.centre.1, std::time::Instant::now());
    assert_eq!(hit, Hit::Pressed(slot), "a thumb on the drawn button pressed something else");

    // Held, it churns -- and the thumb stays down two seconds after the
    // butter has come, as a player's does.
    let needed = churn::Contents { stage: Stage::Milk, measures: churn::HOLDS }.strokes_needed();
    let mut came = false;
    let mut after = 0;
    for _ in 0..((needed as f32 * churn::STROKE_SECONDS + 6.0) / FRAME) as usize {
        glass(&s, &mut touch);
        s.input.working = touch.is_working();
        s.frame();
        if inside(&s, tub).is_some_and(|c| c.stage == Stage::Come) {
            came = true;
        }
        if came {
            after += 1;
            if after as f32 * FRAME > 2.0 {
                break;
            }
        }
    }
    touch.handle(7, TouchPhase::Ended, button.centre.0, button.centre.1, std::time::Instant::now());
    s.input.working = false;
    assert!(came, "a thumb held on WORK never brought the butter: {:?}", inside(&s, tub));
    let strokes = s.heard.iter().filter(|m| matches!(m, ServerMessage::Pounded { at, .. } if *at == tub)).count();
    assert_eq!(strokes, needed as usize, "the held thumb went on churning after the butter came: {strokes} strokes");
    glass(&s, &mut touch);
    assert_ne!(touch.layout().act(), ActOnGlass::Work, "WORK stayed on the glass at a churn whose butter has come");
    no_corrections(&s);
}

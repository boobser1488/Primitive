//! Scraping a hide, played: a knife at a hide frame laces a fresh skin out
//! of the pack, the screen opens on it, and the knife is drawn across it
//! through the screen's own pointer -- patiently, cell by cell, for a good
//! hide that cures into two leather; carelessly, raking whole rows, for a
//! torn one; cut short by a wolf's bite; and cancelled before a stroke.
//!
//! Through the real client and the real server with the anticheat on: the
//! click is the game's (`UseGesture::Scrape`), the strokes are the screen's
//! (`ui::scrape_screen`) fed to the shared worker, the run is replayed on the
//! server against its own clock (`handwork::replay`), and the skin on the
//! frame is what the server says it is.
//!
//! ```text
//! cargo test -p primitive_client --lib scenario::scrape_tests -- --nocapture
//! ```

use super::*;
use primitive_shared::quality::Band;
use primitive_shared::rack::{HIDE_SLOT, LEATHER_SLOT};
use primitive_shared::scraping::Ending;
use primitive_shared::types as t;

fn no_corrections(s: &Scenario) {
    assert!(s.corrections.is_empty(), "the server corrected the player: {:?}", s.corrections);
}

/// A hide frame beside the player, a sharp iron knife in the hand and a
/// fresh deer's skin in the pack. Answers the frame's cell.
fn at_a_frame(s: &mut Scenario) -> (i32, i32, i32) {
    let (x0, z) = FIELD;
    let frame = (x0 + 2, GROUND + 1, z);
    s.stand_at(feet_on(x0, z));
    s.build(&[(frame, t::BLOCK_HIDE_FRAME)]);
    s.give(t::BLOCK_IRON_KNIFE, 1);
    s.give(t::BLOCK_HIDE, 1);
    s.select(t::BLOCK_IRON_KNIFE);
    frame
}

/// The crosshair on the frame: a frame is a cell tall and thin across the
/// way it faces, so a few heights are tried until the ray stops on it --
/// `spit_tests`' way with a spit.
fn aim_at(s: &mut Scenario, cell: (i32, i32, i32)) -> bool {
    [0.5f64, 0.65, 0.35, 0.8, 0.2].into_iter().any(|up| {
        s.look_at(DVec3::new(cell.0 as f64 + 0.5, cell.1 as f64 + up, cell.2 as f64 + 0.5));
        s.frame();
        s.aimed().map(|(at, _)| at) == Some(cell)
    })
}

/// The knife at the frame, and the hide's screen open on the skin.
fn open_the_work(s: &mut Scenario, frame: (i32, i32, i32)) {
    assert!(aim_at(s, frame), "the frame could not be aimed at");
    s.use_aimed();
    assert!(
        s.until(3.0, |s| s.station_screen.is_working()),
        "the knife at the frame opened nothing: {:?}",
        s.heard.iter().rev().take(4).collect::<Vec<_>>()
    );
    assert_eq!(s.inventory.count(t::BLOCK_HIDE), 0, "the skin never left the pack");
    let laced = s.server().container_at(frame.0, frame.1, frame.2);
    assert_eq!(laced.block_in(HIDE_SLOT), Some(t::BLOCK_HIDE), "the skin was not laced into the frame");
}

/// What the server said the work came to, once it has said it.
fn ending(s: &mut Scenario) -> Ending {
    assert!(
        s.until(4.0, |s| s.heard_any(|m| matches!(m, ServerMessage::WorkEnded { .. }))),
        "the work was never judged: {:?}",
        s.heard.iter().rev().take(4).collect::<Vec<_>>()
    );
    s.frames(3);
    s.heard
        .iter()
        .rev()
        .find_map(|m| match m {
            ServerMessage::WorkEnded { ending } => Some(*ending),
            _ => None,
        })
        .expect("no ending")
}

/// Every cell with fur on it tapped once a layer, reading the hide the
/// screen draws before each tap -- a careful player's work.
fn scrape_patiently(s: &mut Scenario) {
    loop {
        let next = {
            let piece = s.station_screen.work().expect("the hide shut").piece();
            (0..piece.cells.len() as u8).find(|&i| piece.cell(i).is_some_and(|c| c.present && !c.is_broken() && c.left > 0)).map(|i| piece.xy(i))
        };
        let Some(cell) = next else { break };
        s.scrape_stroke(&[cell], 3);
    }
}

/// Every row raked end to end, three times over, at a brisk drag: what a
/// player does who does not look at the hide.
fn scrape_carelessly(s: &mut Scenario) {
    let (width, height) = {
        let piece = s.station_screen.work().expect("the hide shut").piece();
        (piece.width, piece.height)
    };
    for _ in 0..3 {
        for y in 0..height {
            let row: Vec<(u8, u8)> = (0..width).map(|x| (x, y)).collect();
            s.scrape_stroke(&row, 5);
        }
    }
}

#[test]
fn a_hide_scraped_cell_by_cell_comes_off_good_and_cures_into_two_leather() {
    let mut s = Scenario::new();
    let frame = at_a_frame(&mut s);
    open_the_work(&mut s, frame);
    let before = s.station_screen.ui_key();
    scrape_patiently(&mut s);
    assert_ne!(s.station_screen.ui_key(), before, "the scraped hide would not be redrawn");
    let tally = s.station_screen.work().unwrap().piece().tally();
    assert_eq!(tally.left, 0, "fur left on a hide scraped cell by cell");
    s.scrape_button(true);
    let ended = ending(&mut s);
    let Ending::Scraped { quality, leather } = ended else {
        panic!("a careful scraping came to {ended:?}");
    };
    assert!(
        matches!(quality.band(), Some(Band::Good | Band::Fine)),
        "a clean hide judged {:?} ({tally:?})",
        quality.band()
    );
    assert_eq!(leather, 2);
    // The skin on the frame carries the judgement, and the frame turns it
    // into two leather when it has cured.
    let on_frame = s.server().container_at(frame.0, frame.1, frame.2);
    let skin = on_frame.slots()[HIDE_SLOT].expect("the scraped skin left the frame");
    assert_eq!(skin.quality(), quality, "the frame holds a different judgement from the one told");
    s.server().finish_drying(frame);
    let cured = s.server().container_at(frame.0, frame.1, frame.2);
    assert_eq!(cured.count_in(LEATHER_SLOT), 2, "a good skin cured into {} leather", cured.count_in(LEATHER_SLOT));
    // ...and the knife paid a point for the sitting.
    let knife = s.inventory.slots()[s.input.hotbar_slot].expect("the knife is gone");
    assert!(knife.wear() >= 1, "the knife did not wear");
    s.scrape_button(true);
    assert!(s.until(2.0, |s| !s.station_screen.is_open()), "DONE did not shut the judged hide");
    no_corrections(&s);
}

#[test]
fn a_hide_raked_end_to_end_comes_off_torn_or_poor() {
    let mut s = Scenario::new();
    let frame = at_a_frame(&mut s);
    open_the_work(&mut s, frame);
    scrape_carelessly(&mut s);
    let holes = s.station_screen.work().unwrap().piece().tally().broken;
    assert!(holes > 0, "three rakes over a belly left it whole");
    s.scrape_button(true);
    match ending(&mut s) {
        Ending::Ruined { cord } => {
            assert_eq!(s.inventory.count(t::BLOCK_CORD), u32::from(cord), "the torn skin's cord never reached the pack");
            let on_frame = s.server().container_at(frame.0, frame.1, frame.2);
            assert!(on_frame.block_in(HIDE_SLOT).is_none(), "a torn skin was left on the frame");
        }
        Ending::Scraped { quality, leather } => {
            assert_eq!(leather, 1, "a raked hide with {holes} holes judged {:?}", quality.band());
        }
        Ending::Untouched => panic!("a raked hide came back untouched"),
    }
    no_corrections(&s);
}

#[test]
fn a_punch_does_not_stop_the_work_and_a_bite_does() {
    use primitive_shared::injury::Blow;
    let mut s = Scenario::new();
    let frame = at_a_frame(&mut s);
    open_the_work(&mut s, frame);
    s.scrape_stroke(&[(2, 2), (3, 2), (4, 2)], 5);
    // A bare-handed blow: it hurts, and the hands stay on the hide.
    s.server().strike_player(1.0, "player", Blow::Blunt);
    s.frames(20);
    assert!(!s.heard_any(|m| matches!(m, ServerMessage::WorkInterrupted)), "a punch knocked the knife off");
    assert!(s.station_screen.work().is_some_and(|work| work.is_live()), "a punch ended the work");
    // A wolf's bite does not.
    s.server().strike_player(3.0, "wolf", Blow::Bite);
    let ended = ending(&mut s);
    assert!(s.heard_any(|m| matches!(m, ServerMessage::WorkInterrupted)), "the bite was never said");
    // Three cells scraped a layer each before it: judged as it was left.
    match ended {
        Ending::Scraped { leather, .. } => assert_eq!(leather, 1, "a hide three cells into the work cured into {leather}"),
        other => panic!("work cut short came to {other:?}"),
    }
    let on_frame = s.server().container_at(frame.0, frame.1, frame.2);
    assert!(on_frame.slots()[HIDE_SLOT].is_some_and(|skin| skin.quality().is_marked()), "the skin was not judged as left");
}

#[test]
fn cancelling_before_a_stroke_leaves_the_skin_as_it_was_laced() {
    let mut s = Scenario::new();
    let frame = at_a_frame(&mut s);
    open_the_work(&mut s, frame);
    s.scrape_button(false);
    assert_eq!(ending(&mut s), Ending::Untouched);
    let on_frame = s.server().container_at(frame.0, frame.1, frame.2);
    let skin = on_frame.slots()[HIDE_SLOT].expect("the skin left the frame");
    assert!(!skin.quality().is_marked(), "a skin nobody scraped was judged");
    // ...and it can be scraped yet: the knife opens it again.
    s.scrape_button(true);
    assert!(s.until(2.0, |s| !s.station_screen.is_open()));
    s.frames(5);
    s.use_aimed();
    assert!(s.until(3.0, |s| s.station_screen.is_working()), "the cancelled skin could not be scraped again");
    no_corrections(&s);
}

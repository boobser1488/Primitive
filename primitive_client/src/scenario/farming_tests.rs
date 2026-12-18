//! **A field, a tree and a bush, worked by two friends on one server.**
//!
//! Every part of the farm has its unit tests -- the growth machine's stages
//! and thirst and frost (`growth`), the ash in the furrow (`wildfire`), the
//! young tree's shapes (`branches`) -- and none of them is a player with a
//! hoe. What the owner will do with a friend is the whole chain: turn the
//! turf with a hoe and hear whether water is near, sow, come back to green
//! stalks and then gold, reap by hand and walk over the grain, find the
//! earth tired, dress it with ash, sow again; watch a sapling become a tree
//! and bring it down with an axe; pick a bush and find it full again. Each
//! of those crosses the wire twice -- the one who did it, and the friend who
//! must see the same field -- and that crossing is what nothing else tests.
//!
//! Time is the server's growth step run on by hand (`Server::advance_
//! growth`): a crop's quarter of an hour is not a thing a test waits for,
//! and the step it runs is the tick's own, with the same broadcast.

use super::*;
use primitive_server::logic::growth::{CROP_STAGE_SECONDS, REGROW_SECONDS, TREE_STAGE_SECONDS};
use primitive_shared::notice::Notice;
use primitive_shared::types as t;

/// The server's corrections, none of them: a farm is worked standing still.
fn no_corrections(s: &Scenario) {
    assert!(s.corrections.is_empty(), "{} was corrected: {:?}", s.name, s.corrections);
}

/// How many of `kind` are in the pack, whatever their stage.
fn count_of(s: &Scenario, kind: t::BlockId) -> u32 {
    s.inventory.slots().iter().flatten().filter(|stack| t::block_kind(stack.block) == kind).map(|stack| stack.count).sum()
}

/// Was this player told this, as a notice or as a line in the log?
fn told(s: &Scenario, what: Notice) -> bool {
    s.heard_any(|m| match m {
        ServerMessage::Notice { what: w } => *w == what,
        ServerMessage::Said { said, .. } => said.what == what,
        _ => false,
    })
}

/// Breaks whatever is at `cell` with what is in the hand, the way a player
/// does: aimed at until it is aimed at, the button held until it goes.
fn break_it(s: &mut Scenario, cell: (i32, i32, i32), seconds: f32) {
    let found = [0.12f64, 0.35, 0.6].into_iter().any(|up| {
        s.look_at(DVec3::new(cell.0 as f64 + 0.5, cell.1 as f64 + up, cell.2 as f64 + 0.5));
        s.frame();
        s.aimed().map(|(at, _)| at) == Some(cell)
    });
    assert!(found, "{}: {:?} could not be aimed at", s.name, s.block(cell).map(t::block_name));
    let was = s.block(cell);
    s.input.breaking = true;
    let changed = s.until(seconds, |s| s.block(cell) != was);
    s.input.breaking = false;
    s.seconds(0.2);
    assert!(
        changed,
        "{}: {:?} ({:?}) would not break with {:?} in {:?} s; told {:?}; corrected {:?}",
        s.name,
        was.map(t::block_name),
        was,
        s.inventory.block_in(s.input.hotbar_slot).map(t::block_name),
        was.map(|b| t::break_seconds_with(b, s.inventory.block_in(s.input.hotbar_slot))),
        s.heard.iter().filter(|m| matches!(m, ServerMessage::Notice { .. } | ServerMessage::Said { .. } | ServerMessage::Error(_))).collect::<Vec<_>>(),
        s.corrections
    );
}

/// Both players' copies of a cell, and whether they agree on `want`.
fn both_see(a: &mut Scenario, b: &mut Scenario, cell: (i32, i32, i32), seconds: f32, want: impl Fn(Option<t::BlockId>) -> bool) -> bool {
    a.until_both(b, seconds, |a, b| want(a.block(cell)) && want(b.block(cell)) && a.block(cell) == b.block(cell))
}

#[test]
fn two_friends_till_sow_reap_dress_with_ash_and_sow_again_and_both_see_one_field() {
    let mut host = Scenario::new();
    let mut friend = host.join("friend");
    host.server().console_command("/time noon");
    let (x0, z) = FIELD;
    let turf = (x0 + 3, GROUND, z);
    let ditch = (x0 + 5, GROUND, z);
    // Grass to turn, open sky over it, and a ditch two blocks off: inside
    // the four a field is watered from (`growth::WATER_REACH`).
    host.server().place_block(turf.0, turf.1, turf.2, t::BLOCK_GRASS);
    for dy in 1..=3 {
        host.server().place_block(turf.0, turf.1 + dy, turf.2, t::BLOCK_AIR);
    }
    host.server().place_block(ditch.0, ditch.1, ditch.2, t::BLOCK_WATER);
    host.stand_at(feet_on(x0, z));
    friend.stand_at(feet_on(x0 + 3, z + 3));
    assert!(both_see(&mut host, &mut friend, turf, 5.0, |b| b == Some(t::BLOCK_GRASS)), "the turf never reached both players");

    // ---- tilled with a hoe, and told the water is near ----
    host.give(t::BLOCK_HOE, 1);
    host.select(t::BLOCK_HOE);
    host.look_at_face(turf, (0, 1, 0));
    host.use_aimed();
    assert!(
        both_see(&mut host, &mut friend, turf, 3.0, |b| b.map(t::block_kind) == Some(t::BLOCK_FARMLAND)),
        "the hoe did not turn the turf for both: host {:?}, friend {:?}",
        host.block(turf).map(t::block_name),
        friend.block(turf).map(t::block_name)
    );
    let watered = [Notice::SoilWatered, Notice::RichSoilWatered, Notice::ThinSoilWatered];
    assert!(host.until(2.0, |s| watered.iter().any(|&n| told(s, n))), "the hoe did not say the water was near");

    // ---- sown ----
    let crop = (turf.0, turf.1 + 1, turf.2);
    host.give(t::BLOCK_SEEDS, 2);
    host.select(t::BLOCK_SEEDS);
    host.look_at_face(turf, (0, 1, 0));
    host.use_aimed();
    assert!(both_see(&mut host, &mut friend, crop, 3.0, |b| b == Some(t::BLOCK_SEEDS)), "the seed was not sown for both");

    // ---- green, then gold, for both ----
    host.server().advance_growth(CROP_STAGE_SECONDS * 1.4);
    assert!(
        both_see(&mut host, &mut friend, crop, 5.0, |b| b == Some(t::BLOCK_WHEAT)),
        "the seed did not come up green for both: host {:?}, friend {:?}",
        host.block(crop).map(t::block_name),
        friend.block(crop).map(t::block_name)
    );
    host.server().advance_growth(CROP_STAGE_SECONDS * 1.4);
    assert!(
        both_see(&mut host, &mut friend, crop, 5.0, |b| b == Some(t::BLOCK_WHEAT_RIPE)),
        "the wheat did not ripen for both: host {:?}, friend {:?}",
        host.block(crop).map(t::block_name),
        friend.block(crop).map(t::block_name)
    );
    let mid = DVec3::new(f64::from(crop.0) + 0.5, f64::from(crop.1) + 0.3, f64::from(crop.2) + 0.5);
    look_from(&mut friend, mid + DVec3::new(-2.5, 1.6, -2.5), mid);
    friend.shot("farming/ripe_wheat_seen_by_the_friend");

    // ---- reaped by the friend's hands: grain and a seed back ----
    let (grain, seeds) = (count_of(&friend, t::BLOCK_GRAIN), count_of(&friend, t::BLOCK_SEEDS));
    friend.stand_at((f64::from(crop.0) + 2.5, f64::from(crop.1), f64::from(crop.2) + 0.5));
    friend.seconds(0.3);
    break_it(&mut friend, crop, 6.0);
    assert!(both_see(&mut host, &mut friend, crop, 3.0, |b| b == Some(t::BLOCK_AIR)), "the reaped wheat still stands for one of them");
    friend.stand_at((f64::from(crop.0) + 0.5, f64::from(crop.1), f64::from(crop.2) + 0.5));
    assert!(
        friend.until(3.0, |s| count_of(s, t::BLOCK_GRAIN) > grain && count_of(s, t::BLOCK_SEEDS) > seeds),
        "the reaper did not pick up grain and a seed: grain {grain} -> {}, seeds {seeds} -> {}",
        count_of(&friend, t::BLOCK_GRAIN),
        count_of(&friend, t::BLOCK_SEEDS)
    );

    // ---- the furrow is tired, and both see it so; ash dresses it ----
    let tired = host.block(turf);
    assert_eq!(tired.map(t::block_kind), Some(t::BLOCK_FARMLAND), "the harvest took the furrow away");
    assert!(both_see(&mut host, &mut friend, turf, 2.0, |b| b == tired), "the two see the harvested furrow differently");
    friend.stand_at(feet_on(x0 + 3, z + 3));
    host.give(t::BLOCK_ASH, 1);
    host.select(t::BLOCK_ASH);
    host.look_at_face(turf, (0, 1, 0));
    host.use_aimed();
    assert!(
        both_see(&mut host, &mut friend, turf, 3.0, |b| b != tired && b.map(t::block_kind) == Some(t::BLOCK_FARMLAND)),
        "ash did not go into the furrow for both: {:?} -> host {:?}, friend {:?}",
        tired,
        host.block(turf),
        friend.block(turf)
    );
    assert_eq!(count_of(&host, t::BLOCK_ASH), 0, "the ash was not spent");

    // ---- and sown again from what the harvest gave back ----
    friend.select(t::BLOCK_SEEDS);
    friend.look_at_face(turf, (0, 1, 0));
    friend.use_aimed();
    assert!(both_see(&mut host, &mut friend, crop, 3.0, |b| b == Some(t::BLOCK_SEEDS)), "the seed the harvest gave back would not sow");
    no_corrections(&host);
    no_corrections(&friend);
}

/// **On a phone the hoe tills with a short tap, and is explained the first
/// time it is in the hand.**
///
/// "I still have not figured out how to use a hoe ... they only break the
/// dirt, not turn it into farmland. I tried Shift long hold nor shift click
/// works either" -- a 1.5.1 player on itch, on Android. Two things were
/// wrong for him, and this plays both on the glass as the frame plays it:
/// the tap in the look area becomes the right click (`Touch::take_place`,
/// which the frame turns into `MouseButton::Right` and the harness's
/// `use_aimed` sends down the game's own right-click path), and the line
/// the hand gets says which gesture is which -- because a held finger is
/// the left button, and the left button on turf digs it.
///
/// First the held finger, to show it is not a till: it is mining by a
/// quarter of a second and asks for no placement when it lifts. Then the
/// tap, and the turf is farmland for the server and for this client.
#[test]
fn on_a_phone_a_short_tap_with_a_hoe_tills_the_turf_and_the_hoe_says_so_the_first_time_it_is_held() {
    use crate::platform::touch::Touch;
    use crate::platform::{Size, TouchPhase};
    let mut s = Scenario::new();
    s.server().console_command("/time noon");
    let (x0, z) = FIELD;
    let turf = (x0 + 2, GROUND, z);
    s.server().place_block(turf.0, turf.1, turf.2, t::BLOCK_GRASS);
    for dy in 1..=3 {
        s.server().place_block(turf.0, turf.1 + dy, turf.2, t::BLOCK_AIR);
    }
    s.stand_at(feet_on(x0, z));
    assert!(s.until(5.0, |s| s.block(turf) == Some(t::BLOCK_GRASS)), "the turf never arrived");

    // ---- the hoe in the hand for the first time: what it is for ----
    s.give(t::BLOCK_HOE, 1);
    s.select(t::BLOCK_HOE);
    s.frames(3);
    let told = s.settings.language.text(crate::ui::lang::Msg::HoeHow);
    assert!(notice_now(&s).is_some_and(|(text, _)| text == told), "a hoe in the hand for the first time said nothing: {:?}", notice_now(&s));
    assert_eq!(
        crate::ui::hints::hand_hint(Some(t::BLOCK_HOE)).map(|hint| hint.text(s.settings.language, true)),
        Some(s.settings.language.text(crate::ui::lang::Msg::HoeHowTouch)),
        "on glass the hoe is not explained by the tap",
    );
    s.notice = None;
    s.seconds(0.5);
    assert!(notice_now(&s).is_none(), "the hoe was explained twice: {:?}", notice_now(&s));

    // The glass, as the frame keeps it, and a point in the look area well
    // clear of every button: the upper middle of the right half.
    let phone = Size::new(2712, 1220);
    let mut touch = Touch::default();
    touch.resize(phone, crate::settings::TouchLayout::default(), 1.0);
    touch.set_holding(Default::default());
    let look = (phone.width as f32 * 0.62, phone.height as f32 * 0.38);
    assert_eq!(touch.layout().button_at(look.0, look.1), None, "the look point is on a button");
    s.look_at_face(turf, (0, 1, 0));
    s.frame();
    assert_eq!(s.aimed().map(|(at, _)| at), Some(turf), "the crosshair is not on the turf");

    // ---- a held finger is the pick, not the hoe ----
    let t0 = std::time::Instant::now();
    touch.handle(1, TouchPhase::Started, look.0, look.1, t0);
    assert!(!touch.is_mining(t0 + std::time::Duration::from_millis(90)), "a finger down for a tap's length is already mining");
    assert!(touch.is_mining(t0 + std::time::Duration::from_millis(300)), "a held finger in the look area is not the left button");
    touch.handle(1, TouchPhase::Ended, look.0, look.1, t0 + std::time::Duration::from_millis(320));
    assert!(!touch.take_place(), "a held finger asked for the right click as it lifted");

    // ---- a short tap is the right click, and the hoe tills ----
    let t1 = std::time::Instant::now();
    touch.handle(2, TouchPhase::Started, look.0, look.1, t1);
    assert!(!touch.is_mining(t1 + std::time::Duration::from_millis(60)));
    touch.handle(2, TouchPhase::Ended, look.0, look.1, t1 + std::time::Duration::from_millis(90));
    assert!(touch.take_place(), "a short tap in the look area was not the right click");
    s.use_aimed();
    assert!(
        s.until(3.0, |s| s.block(turf).map(t::block_kind) == Some(t::BLOCK_FARMLAND)),
        "a tap with a hoe did not turn the turf: {:?}; told {:?}",
        s.block(turf).map(t::block_name),
        notice_now(&s)
    );
    assert_eq!(
        s.server().block_at(turf.0, turf.1, turf.2).map(t::block_kind),
        Some(t::BLOCK_FARMLAND),
        "the client drew a furrow the server never cut"
    );
    let mid = DVec3::new(f64::from(turf.0) + 0.5, f64::from(turf.1) + 1.0, f64::from(turf.2) + 0.5);
    look_from(&mut s, mid + DVec3::new(-2.2, 1.8, -2.2), mid);
    s.shot("farming/tilled_by_a_tap_on_the_glass");
    no_corrections(&s);
}

/// The camera at `eye`, looking at `target` -- for a picture, taken before
/// the next frame puts the camera back on the player.
fn look_from(s: &mut Scenario, eye: DVec3, target: DVec3) {
    let dir = (target - eye).as_vec3().normalize();
    s.camera.position = eye;
    s.camera.yaw = dir.z.atan2(dir.x);
    s.camera.pitch = dir.y.asin();
}

#[test]
fn a_sapling_grows_into_a_tree_both_friends_see_and_an_axe_brings_it_down_for_both() {
    use primitive_shared::worldgen::{tree_stage_cells, young_tree_variant, GROWN_FOOT, TREE_STAGES};
    let mut host = Scenario::new();
    let mut friend = host.join("friend");
    host.server().console_command("/time noon");
    let (x0, z) = FIELD;
    let root = (x0 + 6, GROUND, z);
    // A clear lawn round it, and the sapling the generator plants.
    for dz in -5..=5 {
        for dx in -5..=5 {
            host.server().place_block(root.0 + dx, GROUND, root.2 + dz, t::BLOCK_GRASS);
            for dy in 1..=14 {
                host.server().place_block(root.0 + dx, GROUND + dy, root.2 + dz, t::BLOCK_AIR);
            }
        }
    }
    let variant = young_tree_variant(root.0, root.2);
    for ((dx, dy, dz), id) in tree_stage_cells(0, variant, t::BLOCK_LEAVES, |_, _| 0).expect("a sapling") {
        host.server().place_block(root.0 + dx, root.1 + dy, root.2 + dz, id);
    }
    host.stand_at(feet_on(x0, z));
    friend.stand_at(feet_on(x0, z + 4));
    let foot = (root.0, root.1 + 1, root.2);
    let stem = |s: &Scenario| (1..20).take_while(|&dy| s.block((root.0, root.1 + dy, root.2)).is_some_and(t::is_branch)).count();
    let width = |s: &Scenario| s.block(foot).and_then(t::branch_width).unwrap_or(0);
    assert!(host.until_both(&mut friend, 5.0, |h, f| stem(h) > 0 && stem(f) > 0), "the sapling never reached both");
    let planted = (stem(&host), width(&host));

    // Every stage, with a trees' wait and a margin for the jitter.
    for _ in 0..TREE_STAGES {
        host.server().advance_growth(TREE_STAGE_SECONDS * 1.4);
        host.seconds(0.5);
    }
    let grown = host.until_both(&mut friend, 6.0, |h, f| width(h) >= GROWN_FOOT && width(h) == width(f) && stem(h) == stem(f));
    assert!(
        grown,
        "the sapling ({planted:?}) is not a grown tree both see: host {:?}, friend {:?}",
        (stem(&host), width(&host)),
        (stem(&friend), width(&friend))
    );
    // The friend's copy of the whole tree is the host's.
    let mut differ = Vec::new();
    for dz in -5..=5 {
        for dx in -5..=5 {
            for dy in 1..=14 {
                let c = (root.0 + dx, root.1 + dy, root.2 + dz);
                if host.block(c) != friend.block(c) {
                    differ.push(c);
                }
            }
        }
    }
    assert!(differ.is_empty(), "the friends see two different trees at {} cells, e.g. {:?}", differ.len(), &differ[..differ.len().min(5)]);
    let crown = DVec3::new(f64::from(root.0) + 0.5, f64::from(root.1) + 4.0, f64::from(root.2) + 0.5);
    look_from(&mut friend, crown + DVec3::new(-9.0, 1.0, -6.0), crown);
    friend.shot("farming/a_sapling_grown_into_a_tree");

    // ---- felled with an axe at the foot ----
    // The wedged axe: a head only lashed to its haft cannot take the
    // shock of a trunk (`blocks::Tier::Stone`).
    host.give(t::BLOCK_WEDGED_AXE, 1);
    host.select(t::BLOCK_WEDGED_AXE);
    host.stand_at((f64::from(foot.0) - 1.5, f64::from(foot.1), f64::from(foot.2) + 0.5));
    host.seconds(0.3);
    // A grown foot is a bough: nine of hardness, three times over for a
    // branch (`types::work_slowdown`).
    break_it(&mut host, foot, 60.0);
    let standing = |s: &Scenario| (1..14).any(|dy| s.block((root.0, root.1 + dy, root.2)).is_some_and(t::is_branch));
    assert!(
        host.until_both(&mut friend, 8.0, |h, f| !standing(h) && !standing(f)),
        "the felled tree still stands for one of them: host {}, friend {}",
        standing(&host),
        standing(&friend)
    );
    no_corrections(&host);
    no_corrections(&friend);
}

#[test]
fn a_berry_bush_picked_by_one_friend_is_bare_for_both_and_fills_again_for_both() {
    let mut host = Scenario::new();
    let mut friend = host.join("friend");
    host.server().console_command("/time noon");
    let (x0, z) = FIELD;
    let bush = (x0 + 3, GROUND + 1, z);
    host.server().place_block(bush.0, GROUND, bush.2, t::BLOCK_GRASS);
    host.server().place_block(bush.0, bush.1, bush.2, t::BLOCK_BERRY_BUSH);
    host.stand_at((f64::from(bush.0) - 1.5, f64::from(GROUND + 1), f64::from(bush.2) + 0.5));
    friend.stand_at(feet_on(x0 + 3, z + 3));
    assert!(both_see(&mut host, &mut friend, bush, 5.0, |b| b == Some(t::BLOCK_BERRY_BUSH)), "the bush never reached both");
    let berries = count_of(&host, t::BLOCK_BERRIES);
    break_it(&mut host, bush, 6.0);
    let bare = host.block(bush);
    assert!(
        bare.is_some_and(|b| b != t::BLOCK_BERRY_BUSH && b != t::BLOCK_AIR),
        "picking took the bush away rather than leaving it bare: {:?}",
        bare.map(t::block_name)
    );
    assert!(both_see(&mut host, &mut friend, bush, 3.0, |b| b == bare), "the friend does not see the bush bare");
    host.stand_at((f64::from(bush.0) - 0.5, f64::from(GROUND + 1), f64::from(bush.2) + 0.5));
    assert!(host.until(3.0, |s| count_of(s, t::BLOCK_BERRIES) > berries), "the berries never reached the picker's pack");
    host.stand_at((f64::from(bush.0) - 2.5, f64::from(GROUND + 1), f64::from(bush.2) + 0.5));

    // A bush's wait of warm weather and its jitter, and it is full again
    // for both.
    host.server().advance_growth(REGROW_SECONDS * 1.6);
    assert!(
        both_see(&mut host, &mut friend, bush, 5.0, |b| b == Some(t::BLOCK_BERRY_BUSH)),
        "the bush did not fill again for both: host {:?}, friend {:?}",
        host.block(bush).map(t::block_name),
        friend.block(bush).map(t::block_name)
    );
    no_corrections(&host);
    no_corrections(&friend);
}

/// The notice on this player's screen, if any, and when it was put there.
fn notice_now(s: &Scenario) -> Option<(String, std::time::Instant)> {
    s.notice.clone()
}

/// **A tool that cannot do the job says why**, once and not every frame: a
/// lashed stone axe at a standing trunk names the wedged axe, a hoe at stone
/// says what it tills, and a seed on turf asks for a furrow. Each of these
/// was a click or a held button that did nothing and said nothing.
#[test]
fn an_axe_that_cannot_fell_a_tree_a_hoe_at_stone_and_a_seed_on_turf_each_say_why() {
    use crate::ui::lang::Msg;
    let mut s = Scenario::new();
    s.server().console_command("/time noon");
    let (x0, z) = FIELD;
    let trunk = (x0 + 2, GROUND + 1, z);
    for dy in 0..4 {
        s.server().place_block(trunk.0, trunk.1 + dy, trunk.2, t::BLOCK_LOG);
    }
    s.server().place_block(trunk.0, trunk.1 + 4, trunk.2, t::BLOCK_LEAVES);
    let stone = (x0 + 1, GROUND, z + 2);
    s.server().place_block(stone.0, stone.1, stone.2, t::BLOCK_STONE);
    let turf = (x0 + 1, GROUND, z - 2);
    s.server().place_block(turf.0, turf.1, turf.2, t::BLOCK_GRASS);
    s.server().place_block(turf.0, turf.1 + 1, turf.2, t::BLOCK_AIR);
    s.stand_at(feet_on(x0, z));
    assert!(s.until(5.0, |s| s.block(trunk) == Some(t::BLOCK_LOG) && s.block(stone) == Some(t::BLOCK_STONE)), "the ground never arrived");
    let said = |s: &Scenario, msg: Msg| notice_now(s).is_some_and(|(text, _)| text == s.settings.language.text(msg));

    // ---- the lashed stone axe at a standing trunk ----
    s.give(t::BLOCK_STONE_AXE, 1);
    s.select(t::BLOCK_STONE_AXE);
    s.look_at_face(trunk, (-1, 0, 0));
    s.input.breaking = true;
    s.frames(10);
    assert!(said(&s, Msg::TreeNeedsWedgedAxe), "the axe said nothing at the tree: {:?}", notice_now(&s));
    let first = notice_now(&s).map(|(_, at)| at);
    s.seconds(2.0);
    assert_eq!(notice_now(&s).map(|(_, at)| at), first, "the refusal was said again inside its wait: it would spam");
    s.input.breaking = false;
    assert_eq!(s.block(trunk), Some(t::BLOCK_LOG), "the trunk came apart with a lashed axe");

    // ...and the wedged axe has nothing to say: it cuts.
    s.notice = None;
    s.give(t::BLOCK_WEDGED_AXE, 1);
    s.select(t::BLOCK_WEDGED_AXE);
    s.look_at_face(trunk, (-1, 0, 0));
    s.input.breaking = true;
    s.frames(30);
    s.input.breaking = false;
    assert!(notice_now(&s).is_none(), "the wedged axe was refused: {:?}", notice_now(&s));

    // ---- a hoe at stone ----
    s.give(t::BLOCK_HOE, 1);
    s.select(t::BLOCK_HOE);
    s.look_at_face(stone, (0, 1, 0));
    s.use_aimed();
    assert!(said(&s, Msg::HoeWantsSoil), "the hoe at stone said nothing: {:?}", notice_now(&s));

    // ---- a seed on turf ----
    s.give(t::BLOCK_SEEDS, 2);
    s.select(t::BLOCK_SEEDS);
    s.look_at_face(turf, (0, 1, 0));
    s.use_aimed();
    assert!(said(&s, Msg::SowInAFurrow), "the seed on turf said nothing: {:?}", notice_now(&s));
    s.frames(20);
    assert_eq!(s.block((turf.0, turf.1 + 1, turf.2)), Some(t::BLOCK_AIR), "a seed was sown on turf");
    no_corrections(&s);
}

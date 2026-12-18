//! **Two players on one server, and what each sees of the other.**
//!
//! "анимации игрока странные, ломает блоки и чуть ли не на 360 крутит рукой с
//! огромной скоростью, и старая проблема -- анимация работает будто в 30 фпс
//! и с задержками". The owner plays with a friend, and every one of those is
//! about the friend's figure on the owner's screen: so the friend's client
//! here watches, frame by frame, what the other one does -- digs a stone with
//! a pick, runs, draws a bow and lets go -- through the real server, the real
//! snapshots and the real playback (`RemotePlayers`), and is asked what a
//! person watching would see.

use super::*;
use crate::logic::player_pose::{haft_angle, Arm, HAFT_REACH, MAX_TURN_PER_FRAME};
use primitive_shared::types as t;

#[test]
fn a_friend_sees_the_other_player_dig_run_and_shoot_in_smooth_poses_in_the_skin_the_server_gave() {
    let mut player = Scenario::new();
    let mut friend = player.join("friend");
    let (x0, z) = FIELD;
    player.stand_at(feet_on(x0, z));
    friend.stand_at(feet_on(x0 + 3, z + 3));
    // **The skin the server gave them** (`protocol::default_skin`): picked
    // by this server's key and the player's id, with nothing from the
    // player's own client, and that figure on the friend's screen.
    let given = primitive_shared::protocol::default_skin(
        &player.server().public_key(),
        primitive_server::logic::profiles::Uuid::of_name(&player.name).0,
    );
    let seen = player.until_both(&mut friend, 3.0, |_, f| f.remote.iter().any(|p| p.skin == given));
    assert!(seen, "the friend never saw the skin the server gave the player");

    // ---- digging ----
    // A bank of earth to work at: when one block comes away the next is
    // behind it, so the work does not stop inside the second watched.
    let bank = (x0 + 2, GROUND + 1, z);
    player.fill(bank, (x0 + 6, GROUND + 1, z), t::BLOCK_DIRT);
    player.give(t::BLOCK_STONE_PICKAXE, 1);
    player.select(t::BLOCK_STONE_PICKAXE);
    player.look_at_face(bank, (-1, 0, 0));
    player.input.mouse_grabbed = true;
    player.input.breaking = true;
    // Up into the work first, then a second of it watched frame by frame.
    player.until_both(&mut friend, 0.6, |_, _| false);
    let mut hafts = Vec::new();
    let mut rigs = Vec::new();
    for _ in 0..60 {
        player.frame();
        friend.frame();
        let figure = friend.remote.iter().next().expect("the friend sees the player");
        hafts.push(haft_angle(&figure.rig));
        rigs.push(figure.rig);
    }
    player.input.breaking = false;
    let (low, high) = hafts.iter().fold((f32::MAX, f32::MIN), |(a, b), &h| (a.min(h), b.max(h)));
    assert!(high - low > 0.6, "the friend saw the player dig with a haft that moved {:.0} degrees", (high - low).to_degrees());
    assert!(high <= HAFT_REACH + 1e-3, "the haft went {:.0} degrees round, behind the head", high.to_degrees());
    let moved = hafts.windows(2).filter(|w| (w[0] - w[1]).abs() > 1e-5).count();
    assert!(moved >= 55, "the digging arm moved on {moved} of 59 frames: it steps");
    for pair in rigs.windows(2) {
        let (a, b) = (pair[0].values(), pair[1].values());
        let worst = (1..a.len()).map(|i| (a[i] - b[i]).abs()).fold(0.0f32, f32::max);
        assert!(worst <= MAX_TURN_PER_FRAME + 1e-4, "a joint jumped {:.0} degrees in one frame", worst.to_degrees());
    }

    // ---- running ----
    player.face(std::f32::consts::FRAC_PI_2);
    player.hold(Action::Forward);
    player.hold(Action::Sprint);
    player.until_both(&mut friend, 0.6, |_, _| false);
    let mut places = Vec::new();
    let mut strides = Vec::new();
    for _ in 0..90 {
        player.frame();
        friend.frame();
        let figure = friend.remote.iter().next().expect("the friend sees the runner");
        places.push(figure.interpolated_pos);
        strides.push(figure.pose().phase);
    }
    player.release_all();
    let steps: Vec<f64> = places.windows(2).map(|w| (w[1] - w[0]).length()).collect();
    let mean = steps.iter().sum::<f64>() / steps.len() as f64;
    let still = steps.iter().filter(|&&s| s < mean * 0.25).count();
    assert!(mean > 0.05, "the friend saw the runner cover {mean} blocks a frame");
    assert!(still <= 1, "the runner stood still on {still} of the friend's frames");
    let legs = strides.windows(2).filter(|w| (w[0] - w[1]).abs() > 1e-6).count();
    assert!(legs >= 85, "the runner's legs moved on {legs} of 89 frames");

    // ---- the bow ----
    player.give(primitive_shared::arms::BLOCK_BOW, 1);
    player.give(primitive_shared::arms::BLOCK_FLINT_ARROW, 3);
    player.select(primitive_shared::arms::BLOCK_BOW);
    player.face(0.0);
    player.press_use(true);
    let drawn = player.until_both(&mut friend, 2.0, |_, f| f.remote.iter().any(|p| p.pose().draw > 0.5));
    assert!(drawn, "the friend never saw the bow drawn");
    player.press_use(false);
    let loosed = player.until_both(&mut friend, 2.0, |_, f| f.remote.iter().any(|p| matches!(p.pose().arm, Some(Arm::Loose(_)))));
    assert!(loosed, "the friend never saw the string let go");
    assert!(player.corrections.is_empty(), "the server corrected the player: {:?}", player.corrections);
}

/// Plays both clients for up to `seconds`, holding the figure the friend sees
/// of the player to what a body can do between two frames -- no joint further
/// than `MAX_TURN_PER_FRAME`, no haft past `HAFT_REACH` -- and says whether
/// `seen` was true of it on any frame.
fn watch(player: &mut Scenario, friend: &mut Scenario, seconds: f32, what: &str, seen: impl Fn(&crate::net::remote_players::RemotePlayer) -> bool) -> bool {
    let mut last: Option<[f32; 27]> = None;
    let mut saw = false;
    for _ in 0..(seconds / FRAME) as u32 {
        player.frame();
        friend.frame();
        let Some(figure) = friend.remote.iter().next() else {
            continue;
        };
        let now = figure.rig.values();
        if let Some(before) = last {
            let worst = (1..now.len()).map(|i| (now[i] - before[i]).abs()).fold(0.0f32, f32::max);
            assert!(worst <= MAX_TURN_PER_FRAME + 1e-4, "{what}: a joint of the player jumped {:.0} degrees in one frame", worst.to_degrees());
        }
        assert!(haft_angle(&figure.rig) <= HAFT_REACH + 1e-3, "{what}: the arm went {:.0} degrees round", haft_angle(&figure.rig).to_degrees());
        last = Some(now);
        saw |= seen(figure);
    }
    saw
}

/// The pack square holding a thing of this kind, if any.
fn slot_holding(s: &Scenario, kind: t::BlockId) -> Option<usize> {
    s.inventory.slots().iter().position(|stack| stack.as_ref().is_some_and(|stack| t::block_kind(stack.block) == kind))
}

/// **Every other thing a friend sees a player's body do**, through the real
/// server and the real playback: a jump and its landing, a block set down, a
/// meal and a drink, a torch in the hand, grass mown, a swim, a seat, a bed,
/// a saddle, and a fall that puts them down crawling -- each seen, and each
/// drawn without a joint jumping or an arm going round. The dig, the run and
/// the bow are the test above.
#[test]
fn a_friend_sees_the_other_player_jump_place_eat_drink_mow_swim_sit_sleep_ride_and_crawl() {
    use crate::logic::player_pose::Arm;
    use primitive_shared::protocol::Posture;
    let mut player = Scenario::new();
    let mut friend = player.join("friend");
    player.server().console_command("/time noon");
    let (x0, z) = FIELD;
    player.stand_at(feet_on(x0, z));
    friend.stand_at(feet_on(x0 + 4, z + 4));
    assert!(player.until_both(&mut friend, 3.0, |_, f| f.remote.iter().next().is_some()), "the friend never saw the player");
    let mut missed = Vec::new();

    // ---- a jump and a landing ----
    player.hold(Action::Jump);
    let rose = watch(&mut player, &mut friend, 0.4, "the jump", |p| p.pose().air > 0.5);
    player.release(Action::Jump);
    let landed = watch(&mut player, &mut friend, 1.2, "the landing", |p| p.pose().land > 0.2);
    if !rose {
        missed.push("the jump: the figure never left the ground");
    }
    if !landed {
        missed.push("the landing: the knees never gave");
    }

    // ---- a block set down ----
    player.give(t::BLOCK_DIRT, 4);
    player.select(t::BLOCK_DIRT);
    player.look_at_face((x0 + 2, GROUND, z), (0, 1, 0));
    player.use_aimed();
    if !watch(&mut player, &mut friend, 1.0, "the placing", |p| matches!(p.pose().arm, Some(Arm::Place(_)))) {
        missed.push("a block set down: no reach to it");
    }

    // ---- a meal and a drink ----
    player.server().set_nourishment_named(&player.name, 0.0);
    player.give(t::BLOCK_BREAD, 1);
    player.frames(10);
    let slot = slot_holding(&player, t::BLOCK_BREAD).expect("the bread");
    player.send(ClientMessage::Eat { slot: slot as u8 });
    if !watch(&mut player, &mut friend, 2.0, "the meal", |p| matches!(p.pose().arm, Some(Arm::Eat(_)))) {
        missed.push("a meal: no hand to the mouth");
    }
    player.give(t::BLOCK_JUG_WATER, 1);
    player.frames(10);
    let slot = slot_holding(&player, t::BLOCK_JUG_WATER).expect("the jug");
    player.send(ClientMessage::Eat { slot: slot as u8 });
    if !watch(&mut player, &mut friend, 2.0, "the drink", |p| matches!(p.pose().arm, Some(Arm::Drink(_)))) {
        missed.push("a drink: the jug never went to the lips");
    }

    // ---- a torch in the hand ----
    player.give(t::BLOCK_TORCH, 1);
    player.select(t::BLOCK_TORCH);
    if !watch(&mut player, &mut friend, 1.0, "the torch", |p| t::block_kind(p.pose().outfit.holding) == t::BLOCK_TORCH) {
        missed.push("a torch: the friend never saw it in the hand");
    }

    // ---- grass mown with a knife ----
    let turf = (x0 + 1, GROUND, z + 2);
    player.server().place_block(turf.0, turf.1, turf.2, t::BLOCK_GRASS);
    player.server().place_block(turf.0, turf.1 + 1, turf.2, t::BLOCK_AIR);
    player.frames(10);
    player.give(t::BLOCK_FLINT_KNIFE, 1);
    player.select(t::BLOCK_FLINT_KNIFE);
    player.look_at_face(turf, (0, 1, 0));
    player.input.mouse_grabbed = true;
    player.input.breaking = true;
    let mowed = watch(&mut player, &mut friend, 2.0, "the mowing", |p| matches!(p.pose().arm, Some(Arm::Mow(_))));
    player.input.breaking = false;
    if !mowed {
        missed.push("grass mown: no sweep of the blade");
    }

    // ---- a swim ----
    let pool = (x0 + 10, z);
    player.fill((pool.0 - 2, GROUND - 3, pool.1 - 2), (pool.0 + 2, GROUND, pool.1 + 2), t::BLOCK_WATER);
    player.frames(20);
    player.stand_at((f64::from(pool.0) + 0.5, f64::from(GROUND - 2), f64::from(pool.1) + 0.5));
    if !watch(&mut player, &mut friend, 3.0, "the swim", |p| p.posture == Posture::Swimming) {
        missed.push("a swim: drawn standing in the water");
    }
    player.stand_at(feet_on(x0, z));
    // Out of the water as the server has it, not after half a second: on a
    // busy machine the server still had the player swimming when the stool
    // was used, refused the seat to a swimmer, and the friend "never saw a
    // seat" one run in five.
    let ashore = player.until(5.0, |s| s.remote.own_state().is_some_and(|own| own.posture == Posture::Standing));
    assert!(ashore, "the server still has the player swimming on dry land");

    // ---- a seat ----
    let seat = (x0 + 2, GROUND + 1, z - 2);
    // Built and waited for, not placed and given twenty frames: on a busy
    // machine the stool had not always reached the client by then, and the
    // use aimed at nothing.
    player.build(&[((seat.0, seat.1, seat.2), t::BLOCK_STOOL)]);
    player.look_at(DVec3::new(f64::from(seat.0) + 0.5, f64::from(seat.1) + 0.3, f64::from(seat.2) + 0.5));
    player.use_aimed();
    if !watch(&mut player, &mut friend, 2.0, "the seat", |p| p.posture == Posture::Sitting) {
        missed.push("a seat: never drawn sitting");
    }
    player.send(ClientMessage::StandUp);
    player.seconds(0.5);

    // ---- a bed ----
    player.server().console_command("/time night");
    let bed = (x0 - 3, GROUND + 1, z + 2);
    player.server().place_block(bed.0, bed.1, bed.2, t::BLOCK_STRAW_BED);
    player.server().set_nourishment_named(&player.name, 100.0);
    player.stand_at(feet_on(x0 - 1, z + 2));
    player.frames(20);
    player.look_at(DVec3::new(f64::from(bed.0) + 0.5, f64::from(bed.1) + 0.2, f64::from(bed.2) + 0.5));
    player.use_aimed();
    if !watch(&mut player, &mut friend, 2.0, "the bed", |p| p.posture == Posture::Lying) {
        missed.push("a bed: never drawn lying");
    }
    player.send(ClientMessage::StandUp);
    player.server().console_command("/time noon");
    player.seconds(0.5);

    // ---- a saddle ----
    let at = ((x0 + 2) as f32 + 0.5, (GROUND + 1) as f32, (z - 5) as f32 + 0.5);
    player.stand_at(feet_on(x0, z - 5));
    let horse = player.server().spawn_animal(primitive_shared::animals::Species::Horse, at).expect("no room for a horse");
    let keep = primitive_shared::husbandry::Keeping { trust: 1.0, tame: true, home: Some(at), hunger: 0.0, well_fed: 1.0, ..primitive_shared::husbandry::Keeping::wild() };
    let gear = primitive_shared::horse::Gear { saddle: true, bags: None, rides: 0 };
    player.server().keep_animal(horse, keep, Some(gear));
    assert!(player.until(3.0, |s| s.entities.contains_key(&horse)), "the horse never reached the player");
    player.send(ClientMessage::Mount { horse });
    if !watch(&mut player, &mut friend, 3.0, "the saddle", |p| p.posture == Posture::Mounted) {
        missed.push("a saddle: never drawn astride");
    }
    player.send(ClientMessage::Dismount);
    player.seconds(1.0);

    // ---- down, and crawling ----
    player.server().hurt_named(&player.name, 30.0, "fell");
    if !watch(&mut player, &mut friend, 3.0, "the fall", |p| p.posture == Posture::Crawling) {
        missed.push("downed: never drawn crawling");
    }
    assert!(missed.is_empty(), "the friend did not see: {missed:#?}");
}

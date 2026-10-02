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

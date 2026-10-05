use super::*;
use primitive_shared::arms::{BLOCK_BOW, BLOCK_FLINT_ARROW, BLOCK_WOODEN_SHIELD};
use primitive_shared::injury::{Kind, Part};
use primitive_shared::inventory::Stack;
use primitive_shared::protocol::PlayerId;
use primitive_shared::types::{BLOCK_AIR, BLOCK_FLINT_SPEAR, BLOCK_STONE};

const FLOOR: i32 = 19;

type Rx = tokio::sync::mpsc::Receiver<players::Outgoing>;

fn a_field() -> Arc<Context> {
    let ctx = crate::test_context(crate::settings::ServerSettings::default(), crate::RunOptions::embedded());
    let chunk = ctx.world.generate(primitive_shared::types::ChunkPos { x: 0, z: 0 });
    ctx.world.insert(chunk);
    for x in 0..16 {
        for z in 0..16 {
            for y in 0..primitive_shared::types::CHUNK_SIZE_Y as i32 {
                let block = if y <= FLOOR { BLOCK_STONE } else { BLOCK_AIR };
                assert!(ctx.world.set_block(x, y, z, block));
            }
        }
    }
    ctx
}

/// A person at `(x, z)` on the floor, facing `yaw`.
fn someone(ctx: &Arc<Context>, id: PlayerId, x: f64, z: f64, yaw: f32) -> (Arc<players::PlayerHandle>, Rx) {
    let feet = (x, f64::from(FLOOR + 1), z);
    let (tx, rx) = tokio::sync::mpsc::channel(4096);
    let (chunk_tx, chunk_rx) = tokio::sync::mpsc::channel(8);
    std::mem::forget(chunk_rx);
    let handle = Arc::new(players::PlayerHandle::new(
        id,
        format!("player{id}"),
        "127.0.0.1:1".parse().unwrap(),
        tx,
        chunk_tx,
        10_000,
        feet,
        crate::logic::anticheat::AntiCheat::new(crate::settings::AntiCheatSettings::default(), 8, feet),
    ));
    handle.state.lock().unwrap().yaw = yaw;
    assert!(ctx.registry.insert_unique(Arc::clone(&handle)));
    (handle, rx)
}

fn hold(handle: &Arc<players::PlayerHandle>, block: BlockId) {
    let mut state = handle.state.lock().unwrap();
    state.selected_slot = 0;
    state.inventory.put_in_slot(0, Stack::new(block, 1));
}

fn struck(rx: &mut Rx) -> Vec<(u8, bool, f32, bool)> {
    let mut out = Vec::new();
    while let Ok(message) = rx.try_recv() {
        if let players::Outgoing::Message(ServerMessage::Struck { part, blocked, dazed, disarmed, .. }) = message {
            out.push((part, blocked, dazed, disarmed));
        }
    }
    out
}

/// A striker two blocks west of a target at (5.5, 8.5), both facing each
/// other, the striker with `held`.
fn a_duel(held: Option<BlockId>) -> (Arc<Context>, Arc<players::PlayerHandle>, Arc<players::PlayerHandle>, Rx) {
    let ctx = a_field();
    let (striker, rx) = someone(&ctx, 1, 3.5, 8.5, 0.0);
    std::mem::forget(rx);
    let (target, target_rx) = someone(&ctx, 2, 5.5, 8.5, std::f32::consts::PI);
    if let Some(held) = held {
        hold(&striker, held);
    }
    (ctx, striker, target, target_rx)
}

/// The look from the striker's eye to a height `up` on the target, `side`
/// blocks to the target's right.
fn look_at(striker: &Arc<players::PlayerHandle>, target: &Arc<players::PlayerHandle>, up: f64, side: f64) -> [f32; 3] {
    let eye = {
        let s = striker.state.lock().unwrap();
        (s.position.0, s.position.1 + f64::from(primitive_shared::geometry::EYE_HEIGHT), s.position.2)
    };
    let (feet, yaw) = {
        let t = target.state.lock().unwrap();
        (t.position, t.yaw)
    };
    let (rx, rz) = primitive_shared::hit::right_of(yaw);
    let point = (feet.0 + f64::from(rx) * side, feet.1 + up, feet.2 + f64::from(rz) * side);
    [(point.0 - eye.0) as f32, (point.1 - eye.1) as f32, (point.2 - eye.2) as f32]
}

fn health(handle: &Arc<players::PlayerHandle>) -> f32 {
    handle.state.lock().unwrap().vitals.health()
}

#[test]
fn a_blow_at_the_head_lands_on_the_head_dazes_and_costs_more_than_one_at_the_body() {
    let (ctx, striker, target, mut rx) = a_duel(Some(BLOCK_FLINT_SPEAR));
    let full = health(&target);
    let aim = look_at(&striker, &target, 1.62, 0.0);
    crate::melee_attack(&ctx, &striker, 2, Some(aim));
    let head = full - health(&target);
    let said = struck(&mut rx);
    assert_eq!(said.first().map(|s| s.0), Some(Part::Head.index() as u8), "{said:?}");
    assert!(said[0].2 > 0.0, "a spear in the head dazed nobody");
    assert!(target.state.lock().unwrap().fight.is_dazed(Instant::now()));

    let (ctx, striker, target, mut rx) = a_duel(Some(BLOCK_FLINT_SPEAR));
    let aim = look_at(&striker, &target, 1.1, 0.0);
    crate::melee_attack(&ctx, &striker, 2, Some(aim));
    let body = full - health(&target);
    assert_eq!(struck(&mut rx).first().map(|s| s.0), Some(Part::Torso.index() as u8));
    assert!(head > body * 1.3, "the head cost {head} and the body {body}");
    assert!(!target.state.lock().unwrap().fight.is_dazed(Instant::now()), "a spear in the chest dazed");
}

#[test]
fn a_blow_at_the_shins_lames_the_leg_it_landed_on() {
    let (ctx, striker, target, mut rx) = a_duel(Some(BLOCK_FLINT_SPEAR));
    // The target faces west; their right is north (-z), and a point
    // a little to their right at the shin is the right leg.
    let aim = look_at(&striker, &target, 0.4, 0.12);
    crate::melee_attack(&ctx, &striker, 2, Some(aim));
    assert_eq!(struck(&mut rx).first().map(|s| s.0), Some(Part::RightLeg.index() as u8));
    let state = target.state.lock().unwrap();
    let injuries = state.vitals.injuries();
    assert!(injuries.wound(Part::RightLeg, Kind::Cut).is_open(), "the spear left the leg whole");
    assert!(injuries.speed_factor() < 1.0, "a speared shin ran at full pace");
}

#[test]
fn a_heavy_blow_on_the_weapon_arm_knocks_what_it_holds_to_the_ground() {
    let (ctx, striker, target, mut rx) = a_duel(Some(primitive_shared::arms::BLOCK_CLUB));
    hold(&target, BLOCK_FLINT_SPEAR);
    let aim = look_at(&striker, &target, 1.2, 0.24);
    crate::melee_attack(&ctx, &striker, 2, Some(aim));
    let said = struck(&mut rx);
    assert_eq!(said.first().map(|s| (s.0, s.3)), Some((Part::RightArm.index() as u8, true)), "{said:?}");
    assert_eq!(target.state.lock().unwrap().inventory.block_in(0), None, "the spear stayed in a clubbed hand");
    let lying = ctx.items.lock().unwrap().iter().any(|item| item.block == BLOCK_FLINT_SPEAR);
    assert!(lying, "the spear knocked out of the hand is nowhere");
}

#[test]
fn a_shield_held_up_turns_a_blow_from_the_front_and_not_one_from_behind() {
    let (ctx, striker, target, mut rx) = a_duel(Some(BLOCK_FLINT_SPEAR));
    target.state.lock().unwrap().inventory.put_in_slot(3, Stack::new(BLOCK_WOODEN_SHIELD, 1));
    guard(&target, true);
    assert!(target.state.lock().unwrap().fight.is_guarding(), "the shield in the belt would not come up");
    let full = health(&target);
    crate::melee_attack(&ctx, &striker, 2, Some(look_at(&striker, &target, 1.1, 0.0)));
    let turned = full - health(&target);
    let said = struck(&mut rx);
    assert!(said.first().is_some_and(|s| s.1), "a blow at a raised shield was not blocked: {said:?}");
    let worn = target.state.lock().unwrap().inventory.slots()[3].expect("the shield").damage;
    assert_eq!(worn, 1, "the shield took a blow and did not wear");

    // The same blow from behind: the target turned their back.
    let (ctx, striker, target, mut rx) = a_duel(Some(BLOCK_FLINT_SPEAR));
    target.state.lock().unwrap().inventory.put_in_slot(3, Stack::new(BLOCK_WOODEN_SHIELD, 1));
    target.state.lock().unwrap().yaw = 0.0;
    guard(&target, true);
    crate::melee_attack(&ctx, &striker, 2, Some(look_at(&striker, &target, 1.1, 0.0)));
    let open = full - health(&target);
    assert!(struck(&mut rx).first().is_some_and(|s| !s.1), "a shield turned a blow in the back");
    assert!(turned < open * 0.6, "the shield turned {turned} of a blow that was worth {open} from behind");
}

#[test]
fn a_thrust_whose_wind_up_is_struck_is_lost() {
    let (ctx, striker, target, mut rx) = a_duel(Some(BLOCK_FLINT_SPEAR));
    wind_up(&striker);
    // Somebody else hits the striker while the spear is drawn back.
    let (third, third_rx) = someone(&ctx, 3, 3.5, 10.5, -std::f32::consts::FRAC_PI_2);
    std::mem::forget(third_rx);
    crate::melee_attack(&ctx, &third, 1, None);
    let full = health(&target);
    crate::melee_attack(&ctx, &striker, 2, Some(look_at(&striker, &target, 1.1, 0.0)));
    assert_eq!(health(&target), full, "a thrust interrupted in its wind-up landed");
    assert!(struck(&mut rx).is_empty());
}

/// Looses an arrow from `archer` along `aim` off a full draw, and flies
/// the arrows until none is in the air.
fn shoot(ctx: &Arc<Context>, archer: &Arc<players::PlayerHandle>, aim: [f32; 3]) {
    {
        let mut state = archer.state.lock().unwrap();
        let bow = state.inventory.block_in(state.selected_slot).expect("a bow in the hand");
        state.fight.let_down();
        let drawn = Instant::now().checked_sub(Duration::from_secs_f32(2.0)).unwrap();
        state.fight.draw = Some((drawn, bow));
    }
    loose(ctx, archer, aim);
    let handles = ctx.registry.handles();
    for _ in 0..80 {
        tick_arrows(ctx, &handles, 0.05);
        if ctx.arrows.lock().unwrap().iter().all(|a| !a.is_flying()) {
            break;
        }
    }
}

#[test]
fn a_poisoned_arrow_poisons_a_person_and_the_paste_is_spent_a_dose_a_hit() {
    let ctx = a_field();
    let (archer, archer_rx) = someone(&ctx, 1, 2.5, 8.5, 0.0);
    std::mem::forget(archer_rx);
    let (target, target_rx) = someone(&ctx, 2, 10.5, 8.5, std::f32::consts::PI);
    std::mem::forget(target_rx);
    hold(&archer, BLOCK_BOW);
    let smeared = primitive_shared::arms::with_doses(BLOCK_FLINT_ARROW, primitive_shared::arms::POISON_DOSES);
    archer.state.lock().unwrap().inventory.put_in_slot(5, Stack::new(smeared, 1));
    let full = health(&target);
    shoot(&ctx, &archer, look_at(&archer, &target, 1.1, 0.0));
    assert!(health(&target) < full, "an arrow at a person standing still missed");
    assert!(target.state.lock().unwrap().vitals.sick_for() > 0.0, "the paste did nothing to a person");
    // What fell at their feet is the arrow with one dose fewer -- or
    // nothing, if it broke.
    let lying: Vec<BlockId> =
        ctx.items.lock().unwrap().iter().map(|item| item.block).filter(|&b| primitive_shared::arms::is_arrow(b)).collect();
    for arrow in lying {
        assert_eq!(primitive_shared::arms::arrow_doses(arrow), primitive_shared::arms::POISON_DOSES - 1);
    }
}

#[test]
fn a_poisoned_arrow_is_clean_after_three_hits_that_land() {
    let ctx = a_field();
    let (archer, archer_rx) = someone(&ctx, 1, 2.5, 8.5, 0.0);
    std::mem::forget(archer_rx);
    let (target, target_rx) = someone(&ctx, 2, 10.5, 8.5, std::f32::consts::PI);
    std::mem::forget(target_rx);
    hold(&archer, BLOCK_BOW);
    // One arrow, shot three times: picked back up off the ground between
    // shots, the way a player walks out and gets it.
    let mut arrow = primitive_shared::arms::with_doses(BLOCK_FLINT_ARROW, primitive_shared::arms::POISON_DOSES);
    let mut doses = Vec::new();
    for _ in 0..3 {
        archer.state.lock().unwrap().inventory.put_in_slot(5, Stack::new(arrow, 1));
        ctx.items.lock().unwrap().clear_near((10.5, 20.0, 8.5), 50.0);
        shoot(&ctx, &archer, look_at(&archer, &target, 1.1, 0.0));
        let lying: Vec<BlockId> = ctx.items.lock().unwrap().iter().map(|i| i.block).filter(|&b| primitive_shared::arms::is_arrow(b)).collect();
        // A broken arrow ends the test's arrow, not the rule.
        let Some(&back) = lying.first() else { return };
        doses.push(primitive_shared::arms::arrow_doses(back));
        arrow = back;
    }
    assert_eq!(doses, vec![2, 1, 0], "the paste was not spent a dose a hit");
}

#[test]
fn an_arrow_in_a_deers_leg_lames_it_and_one_in_its_flank_bleeds_it() {
    use primitive_shared::animals::Species;
    let ctx = a_field();
    let (archer, archer_rx) = someone(&ctx, 1, 2.5, 8.5, 0.0);
    std::mem::forget(archer_rx);
    hold(&archer, BLOCK_BOW);
    archer.state.lock().unwrap().inventory.put_in_slot(5, Stack::new(BLOCK_FLINT_ARROW, 8));
    let deer = ctx.animals.lock().unwrap().spawn(Species::Deer, (9.5, FLOOR as f32 + 1.0, 8.5)).expect("a deer");
    let pose = |ctx: &Arc<Context>| ctx.animals.lock().unwrap().pose(deer).expect("the deer");
    // Broadside: turn it to face north, so the archer sees its flank.
    ctx.animals.lock().unwrap().turn_for_test(deer, -std::f32::consts::FRAC_PI_2);
    let eye = {
        let s = archer.state.lock().unwrap();
        (s.position.0, s.position.1 + f64::from(primitive_shared::geometry::EYE_HEIGHT), s.position.2)
    };
    let aim_at = |p: (f64, f64, f64)| [(p.0 - eye.0) as f32, (p.1 - eye.1) as f32, (p.2 - eye.2) as f32];
    // Low on its body: the legs.
    let legs = {
        let p = pose(&ctx);
        (p.centre.0, p.centre.1 - f64::from(p.half.1) * 0.55 + 0.2, p.centre.2 + f64::from(p.half.2) * 0.4)
    };
    shoot(&ctx, &archer, aim_at(legs));
    let lame = ctx.animals.lock().unwrap().wounds(deer).map(|w| w.lame());
    assert!(lame.is_some_and(|l| l > 0.3), "an arrow at the deer's legs left it lame {lame:?}");
    assert!(!ctx.animals.lock().unwrap().wounds(deer).unwrap().is_bleeding(), "a leg wound bled like a body wound");
    // ...and another deer, with one in the middle of its flank.
    let second = ctx.animals.lock().unwrap().spawn(Species::Deer, (9.5, FLOOR as f32 + 1.0, 12.5)).expect("a deer");
    ctx.animals.lock().unwrap().turn_for_test(second, -std::f32::consts::FRAC_PI_2);
    let flank = {
        let p = ctx.animals.lock().unwrap().pose(second).expect("the second deer");
        (p.centre.0, p.centre.1 + 0.2, p.centre.2)
    };
    shoot(&ctx, &archer, aim_at(flank));
    let wounds = ctx.animals.lock().unwrap().wounds(second).expect("one flint arrow killed a deer outright");
    assert!(wounds.is_bleeding(), "an arrow in the flank did not bleed");
}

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

/// Throws what `thrower` holds along `aim` and flies it until it is down.
fn throw_and_fly(ctx: &Arc<Context>, thrower: &Arc<players::PlayerHandle>, aim: [f32; 3]) {
    throw(ctx, thrower, aim, 1.0);
    let handles = ctx.registry.handles();
    for _ in 0..80 {
        tick_arrows(ctx, &handles, 0.05);
        if ctx.arrows.lock().unwrap().iter().all(|a| !a.is_flying()) {
            break;
        }
    }
}

/// A thrower at the west end of the field with `count` of `block` in hand,
/// and a person six blocks east, facing them.
fn a_throw(block: BlockId, count: u32) -> (Arc<Context>, Arc<players::PlayerHandle>, Arc<players::PlayerHandle>) {
    let ctx = a_field();
    let (thrower, thrower_rx) = someone(&ctx, 1, 2.5, 8.5, 0.0);
    std::mem::forget(thrower_rx);
    let (target, target_rx) = someone(&ctx, 2, 8.5, 8.5, std::f32::consts::PI);
    std::mem::forget(target_rx);
    {
        let mut state = thrower.state.lock().unwrap();
        state.selected_slot = 0;
        state.inventory.put_in_slot(0, Stack::new(block, count));
        // The stray on a stream the test repeats: a pebble aimed at a chest
        // six blocks off and rolled to the edge of the cone the wrong way
        // misses by a hair, and a test that hits on a coin is no test.
        state.fight.seed_aim(7);
    }
    (ctx, thrower, target)
}

fn lying(ctx: &Arc<Context>, block: BlockId) -> Vec<(f64, f64, f64)> {
    ctx.items.lock().unwrap().iter().filter(|item| item.block == block).map(|item| item.position).collect()
}

#[test]
fn a_thrown_stone_hurts_the_person_it_hits_and_lies_at_their_feet() {
    use primitive_shared::types::BLOCK_PEBBLE;
    let (ctx, thrower, target) = a_throw(BLOCK_PEBBLE, 3);
    let full = health(&target);
    // A little above the chest: a pebble drops over six blocks.
    throw_and_fly(&ctx, &thrower, look_at(&thrower, &target, 1.4, 0.0));
    assert!(health(&target) < full, "a pebble thrown at a person standing still missed");
    assert_eq!(thrower.state.lock().unwrap().inventory.count_in(0), 2, "the throw did not cost a pebble");
    let down = lying(&ctx, BLOCK_PEBBLE);
    assert_eq!(down.len(), 1, "the pebble is not on the ground: {down:?}");
    let feet = target.state.lock().unwrap().position;
    assert!(
        (down[0].0 - feet.0).abs() < 1.0 && (down[0].2 - feet.2).abs() < 1.0,
        "it lies at {:?}, the target at {feet:?}",
        down[0]
    );
}

#[test]
fn a_thrown_knife_lands_as_worn_as_it_left_and_comes_off_the_wall_it_hit() {
    use primitive_shared::types::BLOCK_FLINT_KNIFE;
    let (ctx, thrower, target) = a_throw(BLOCK_FLINT_KNIFE, 1);
    ctx.registry.remove(target.id);
    {
        let mut state = thrower.state.lock().unwrap();
        let mut knife = Stack::new(BLOCK_FLINT_KNIFE, 1);
        knife.damage = 7;
        state.inventory.take_from(0, 1);
        assert!(state.inventory.put_in_slot(0, knife).is_none());
    }
    // A wall at x = 7 across the throw.
    for y in FLOOR + 1..FLOOR + 6 {
        for z in 4..13 {
            assert!(ctx.world.set_block(7, y, z, BLOCK_STONE));
        }
    }
    throw_and_fly(&ctx, &thrower, [1.0, 0.05, 0.0]);
    assert!(thrower.state.lock().unwrap().inventory.block_in(0).is_none(), "the knife is still in the hand");
    let items = ctx.items.lock().unwrap();
    let knife = items.iter().find(|item| item.block == BLOCK_FLINT_KNIFE).expect("the knife never came down");
    assert_eq!(knife.damage, 7, "a thrown knife came back mended");
    assert!(knife.position.0 < 7.0, "the knife lies at {:?}, inside the wall", knife.position);
}

#[test]
fn a_log_is_not_thrown_and_a_second_throw_too_soon_is_refused() {
    use primitive_shared::types::{BLOCK_LOG, BLOCK_PEBBLE};
    let (ctx, thrower, _target) = a_throw(BLOCK_LOG, 1);
    throw(&ctx, &thrower, [1.0, 0.2, 0.0], 1.0);
    assert!(ctx.arrows.lock().unwrap().is_empty(), "a log flew");
    assert_eq!(thrower.state.lock().unwrap().inventory.count_in(0), 1, "a refused throw took the log");

    let (ctx, thrower, _target) = a_throw(BLOCK_PEBBLE, 5);
    throw(&ctx, &thrower, [1.0, 0.2, 0.0], 1.0);
    throw(&ctx, &thrower, [1.0, 0.2, 0.0], 1.0);
    assert_eq!(ctx.arrows.lock().unwrap().len(), 1, "two throws in one instant both flew");
    assert_eq!(thrower.state.lock().unwrap().inventory.count_in(0), 4, "the refused throw cost a pebble");
    // ...and nothing from a ringing head, whatever the clock says.
    {
        let mut state = thrower.state.lock().unwrap();
        state.fight = Fighter::default();
        state.fight.daze(Instant::now(), 2.0);
    }
    throw(&ctx, &thrower, [1.0, 0.2, 0.0], 1.0);
    assert_eq!(ctx.arrows.lock().unwrap().len(), 1, "a dazed hand threw");
}

#[test]
fn a_thrown_stick_hurts_a_deer() {
    use primitive_shared::animals::Species;
    use primitive_shared::types::BLOCK_STICK;
    let (ctx, thrower, target) = a_throw(BLOCK_STICK, 1);
    ctx.registry.remove(target.id);
    let deer = ctx.animals.lock().unwrap().spawn(Species::Deer, (6.5, FLOOR as f32 + 1.0, 8.5)).expect("a deer");
    ctx.animals.lock().unwrap().turn_for_test(deer, -std::f32::consts::FRAC_PI_2);
    let before = ctx.animals.lock().unwrap().health(deer).expect("the deer");
    let centre = ctx.animals.lock().unwrap().pose(deer).expect("the deer").centre;
    let eye = {
        let s = thrower.state.lock().unwrap();
        (s.position.0, s.position.1 + f64::from(primitive_shared::geometry::EYE_HEIGHT), s.position.2)
    };
    // **Into its body, not under its belly**: a throw meets the drawn deer
    // (`flesh`) now, and the hit box's middle a little high -- where this
    // aimed -- came down between its legs. The lift that puts a whole throw's
    // flight into the body, from the middle of the lifts that do.
    let pose = ctx.animals.lock().unwrap().pose(deer).expect("the deer");
    let speed = primitive_shared::throwing::speed_at(primitive_shared::throwing::throwable(BLOCK_STICK).expect("a stick throws").speed, 1.0);
    let into = |lift: f64| {
        let aim = ((centre.0 - eye.0) as f32, (centre.1 + lift - eye.1) as f32, (centre.2 - eye.2) as f32);
        let mut flight = primitive_shared::archery::Flight::loose(eye, aim, speed).expect("a flight");
        let landed = flight.fly(2.0, (0.0, 0.0), |_, _, _| None, |from, to| {
            primitive_shared::flesh::meets(pose.species, from, to, pose.centre, pose.yaw, pose.half).map(|t| ((), t))
        });
        matches!(landed, Some(primitive_shared::archery::Landed::Body { .. }))
    };
    let lifts: Vec<f64> = (0..60).map(|n| f64::from(n) * 0.025 - 0.25).filter(|&lift| into(lift)).collect();
    let lift = lifts[lifts.len() / 2];
    let aim = [(centre.0 - eye.0) as f32, (centre.1 + lift - eye.1) as f32, (centre.2 - eye.2) as f32];
    throw_and_fly(&ctx, &thrower, aim);
    let after = ctx.animals.lock().unwrap().health(deer).expect("one stick killed a deer");
    assert!(after < before, "a stick thrown into a deer's flank did nothing: {before} -> {after}");
    assert_eq!(lying(&ctx, BLOCK_STICK).len(), 1, "the stick is not on the ground");
}

/// How fast the one thing in the server's air is going.
fn flying_speed(ctx: &Arc<Context>) -> Option<f32> {
    let arrows = ctx.arrows.lock().unwrap();
    let flying: Vec<_> = arrows.iter().filter(|a| a.is_flying()).map(|a| a.state()).collect();
    assert!(flying.len() <= 1, "more than one thing in the air: {flying:?}");
    flying.first().map(|state| match state.kind {
        primitive_shared::protocol::EntityKind::Arrow { velocity: [x, y, z], .. } => (x * x + y * y + z * z).sqrt(),
        _ => unreachable!(),
    })
}

/// **The hold is the client's word, and the word buys nothing past a whole
/// throw.** The server never saw the key, so it cannot know how long it was
/// held: a client claiming fifty times a whole throw throws a pebble exactly
/// as hard as one claiming a whole one -- which is exactly as hard as the F
/// key always threw -- and a power that is not a number is no throw at all.
/// Under `throwing::DROPS_BELOW` it is the old drop key: the pebble at the
/// feet, nothing in the air.
#[test]
fn a_client_claiming_more_than_a_whole_throw_throws_no_harder_than_one() {
    use primitive_shared::throwing;
    use primitive_shared::types::BLOCK_PEBBLE;
    let whole = throwing::throwable(BLOCK_PEBBLE).unwrap().speed;
    for claim in [1.0, 50.0, f32::MAX] {
        let (ctx, thrower, _target) = a_throw(BLOCK_PEBBLE, 3);
        throw(&ctx, &thrower, [1.0, 0.0, 0.0], claim);
        let speed = flying_speed(&ctx).unwrap_or_else(|| panic!("a claim of {claim} threw nothing"));
        assert!(speed <= whole + 1e-3, "a claim of {claim} threw at {speed}, a whole throw is {whole}");
        assert!(speed > whole * 0.95, "a claim of {claim} threw at {speed}, a whole throw is {whole}");
    }
    // Not a number, and not a hold a hand can make: no throw, no drop, and
    // nothing out of the pack for it.
    for claim in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let (ctx, thrower, _target) = a_throw(BLOCK_PEBBLE, 3);
        throw(&ctx, &thrower, [1.0, 0.0, 0.0], claim);
        assert!(ctx.arrows.lock().unwrap().is_empty(), "a power of {claim} threw");
        assert!(lying(&ctx, BLOCK_PEBBLE).is_empty(), "a power of {claim} dropped");
        assert_eq!(thrower.state.lock().unwrap().inventory.count_in(0), 3);
    }
    // Half a throw is slower, and a tap is the drop at the feet.
    let (ctx, thrower, _target) = a_throw(BLOCK_PEBBLE, 3);
    throw(&ctx, &thrower, [1.0, 0.0, 0.0], 0.5);
    let half = flying_speed(&ctx).expect("half a throw threw nothing");
    assert!((half - throwing::speed_at(whole, 0.5)).abs() < 1e-3, "half a throw went at {half}");
    let (ctx, thrower, _target) = a_throw(BLOCK_PEBBLE, 3);
    throw(&ctx, &thrower, [1.0, 0.0, 0.0], 0.05);
    assert!(ctx.arrows.lock().unwrap().is_empty(), "a tap threw");
    assert_eq!(lying(&ctx, BLOCK_PEBBLE).len(), 1, "a tap did not let the pebble fall");
    assert_eq!(thrower.state.lock().unwrap().inventory.count_in(0), 2);
}

/// **A whole throw claimed every time is the old throw's rate and no
/// faster**: the rest between throws is the server's clock
/// (`Fighter::throws`), whatever power is claimed.
#[test]
fn a_whole_throw_claimed_over_and_over_is_held_to_the_rest_between_throws() {
    use primitive_shared::types::BLOCK_PEBBLE;
    let (ctx, thrower, _target) = a_throw(BLOCK_PEBBLE, 9);
    for _ in 0..8 {
        throw(&ctx, &thrower, [1.0, 0.0, 0.0], 1.0);
    }
    assert_eq!(ctx.arrows.lock().unwrap().len(), 1, "eight whole throws in an instant: more than one flew");
    assert_eq!(thrower.state.lock().unwrap().inventory.count_in(0), 8);
}

/// The direction the one thing in the server's air left the hand along, on
/// the throw's own instant (nothing has flown yet: no gravity in it).
fn flying_along(ctx: &Arc<Context>) -> Option<[f32; 3]> {
    let arrows = ctx.arrows.lock().unwrap();
    let state = arrows.iter().find(|a| a.is_flying()).map(|a| a.state())?;
    match state.kind {
        primitive_shared::protocol::EntityKind::Arrow { velocity, .. } => Some(velocity),
        _ => None,
    }
}

/// **The stray is the server's, and it is three degrees at most.** A
/// hundred whole throws along one aim, each by a fresh arm on the clock's
/// dice: none leaves more than `throwing::SCATTER_DEGREES` off the aim, they
/// do not all leave along one line, and they go every way round it. A weak
/// throw keeps its line to a fifth of that. The client sent only the aim:
/// the angle is nothing it could pick.
#[test]
fn a_whole_throw_strays_up_to_three_degrees_by_the_servers_dice_and_a_weak_one_hardly() {
    use primitive_shared::throwing::{self, SCATTER_DEGREES};
    use primitive_shared::types::BLOCK_PEBBLE;
    let aim = [0.8f32, 0.3, -0.4];
    let length = (aim[0] * aim[0] + aim[1] * aim[1] + aim[2] * aim[2]).sqrt();
    let degrees = |v: [f32; 3]| {
        let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        ((v[0] * aim[0] + v[1] * aim[1] + v[2] * aim[2]) / (l * length)).clamp(-1.0, 1.0).acos().to_degrees()
    };
    let mut strays = Vec::new();
    let mut sides = std::collections::HashSet::new();
    for _ in 0..100 {
        let (ctx, thrower, _target) = a_throw(BLOCK_PEBBLE, 1);
        // The clock's dice, as a real arm has them -- not the test's seed.
        thrower.state.lock().unwrap().fight = Fighter::default();
        throw(&ctx, &thrower, aim, 1.0);
        let along = flying_along(&ctx).expect("a whole throw threw nothing");
        let off = degrees(along);
        assert!(off <= SCATTER_DEGREES + 0.01, "a whole throw strayed {off} degrees");
        strays.push(off);
        // Which side of the aim: left or right of it across the ground, and
        // over or under it.
        let l = (along[0] * along[0] + along[1] * along[1] + along[2] * along[2]).sqrt();
        let across = along[0] * aim[2] - along[2] * aim[0];
        let over = along[1] / l - aim[1] / length;
        sides.insert((across > 0.0, over > 0.0));
    }
    let widest = strays.iter().copied().fold(0.0f32, f32::max);
    let narrowest = strays.iter().copied().fold(f32::MAX, f32::min);
    assert!(widest > SCATTER_DEGREES * 0.6, "a hundred whole throws never strayed past {widest} degrees");
    assert!(widest - narrowest > 0.5, "a hundred whole throws all strayed the same: {narrowest}..{widest}");
    assert_eq!(sides.len(), 4, "a hundred whole throws strayed only some ways round: {sides:?}");
    // A fifth of a throw, a fifth of the stray.
    for _ in 0..30 {
        let (ctx, thrower, _target) = a_throw(BLOCK_PEBBLE, 1);
        thrower.state.lock().unwrap().fight = Fighter::default();
        throw(&ctx, &thrower, aim, 0.2);
        let off = degrees(flying_along(&ctx).expect("a fifth of a throw threw nothing"));
        assert!(off <= throwing::scatter_radians(0.2).to_degrees() + 0.01, "a fifth of a throw strayed {off} degrees");
    }
}

/// Every breath this player's client was told it spent (`Exerted`).
fn exerted(rx: &mut Rx) -> Vec<f32> {
    let mut out = Vec::new();
    while let Ok(message) = rx.try_recv() {
        if let players::Outgoing::Message(ServerMessage::Exerted { spent }) = message {
            out.push(spent);
        }
    }
    out
}

fn breath(handle: &Arc<players::PlayerHandle>) -> f32 {
    let mut state = handle.state.lock().unwrap();
    let recovery = state.vitals.recovery();
    state.fight.breath_left(Instant::now(), recovery)
}

/// **A throw costs its weight's breath, on the server, and the client is
/// told**: a whole throw of a pebble its `breath::effort`, half a throw
/// half that, a tap at the feet nothing. And with no breath for it the
/// pebble leaves the hand at half the speed -- but it leaves.
#[test]
fn a_throw_spends_breath_on_the_server_and_a_breathless_one_goes_at_half_the_speed() {
    use primitive_shared::breath::{effort, MAX_STAMINA};
    use primitive_shared::types::BLOCK_PEBBLE;
    let ctx = a_field();
    let (thrower, mut rx) = someone(&ctx, 1, 2.5, 8.5, 0.0);
    hold(&thrower, BLOCK_PEBBLE);
    thrower.state.lock().unwrap().inventory.add(BLOCK_PEBBLE, 5);
    let cost = effort(Some(BLOCK_PEBBLE));
    throw(&ctx, &thrower, [1.0, 0.0, 0.0], 1.0);
    let whole = flying_speed(&ctx).expect("a whole throw threw nothing");
    assert!((MAX_STAMINA - breath(&thrower) - cost).abs() < 0.05, "a whole throw left {} of {MAX_STAMINA}", breath(&thrower));
    assert_eq!(exerted(&mut rx), vec![cost], "the client was not told what the throw cost");
    // A tap: the drop, and nothing spent or said.
    let before = breath(&thrower);
    throw(&ctx, &thrower, [1.0, 0.0, 0.0], 0.05);
    assert!(breath(&thrower) >= before - 1e-3, "a tap at the feet cost breath");
    assert!(exerted(&mut rx).is_empty(), "a tap at the feet was billed");

    // Out of breath: a whole throw goes, at half the speed.
    let (ctx, thrower, _target) = a_throw(BLOCK_PEBBLE, 3);
    thrower.state.lock().unwrap().fight.empty_breath(Instant::now());
    throw(&ctx, &thrower, [1.0, 0.0, 0.0], 1.0);
    let tired = flying_speed(&ctx).expect("a breathless throw was refused");
    assert!((tired - whole * 0.5).abs() < 0.05, "a breathless throw went at {tired}, a whole one at {whole}");
    assert!(breath(&thrower) < cost, "a breathless throw put breath back: {}", breath(&thrower));
}

/// **The client's word can only lower the server's copy.** A report of a
/// full tank after a throw does not put the throw's breath back; a report
/// of an empty one empties it, and the next blow is a tired one; and the
/// copy refills on its own no faster than a resting body breathes.
#[test]
fn a_client_saying_its_tank_is_full_gets_no_breath_back_and_one_saying_empty_is_tired() {
    use primitive_shared::breath::{effort, MAX_STAMINA, RECOVERY};
    let mut fighter = Fighter::default();
    let now = Instant::now();
    let cost = effort(None);
    assert_eq!(fighter.exert(now, 1.0, cost), 1.0);
    fighter.breath_said(now, 1.0, MAX_STAMINA);
    assert!(fighter.breath_left(now, 1.0) <= MAX_STAMINA - cost + 1e-3, "a word of a full tank undid a blow");
    fighter.breath_said(now, 1.0, 1e9);
    assert!(fighter.breath_left(now, 1.0) <= MAX_STAMINA - cost + 1e-3);
    fighter.breath_said(now, 1.0, f32::NAN);
    assert!(fighter.breath_left(now, 1.0) <= MAX_STAMINA - cost + 1e-3);
    // Empty, said: the next blow is half.
    fighter.breath_said(now, 1.0, 0.0);
    assert_eq!(fighter.breath_left(now, 1.0), 0.0);
    assert_eq!(fighter.exert(now, 1.0, cost), 0.5, "a blow from an empty tank was a whole one");
    // Two seconds on, unsaid: at most two seconds of a resting body's breath.
    let later = now + Duration::from_secs(3);
    assert!(fighter.breath_left(later, 1.0) <= RECOVERY * 3.0 + 1e-3);
}

/// **A blow at a person costs its breath, and a blow with none is half a
/// blow** -- through `melee_attack`, at the same part of the same person.
/// A fist, a stone in the fist and a log heaved, each against a fresh duel.
#[test]
fn a_blow_costs_breath_and_a_blow_with_none_for_it_lands_at_half() {
    use primitive_shared::breath::{effort, MAX_STAMINA};
    use primitive_shared::types::{BLOCK_LOG, BLOCK_PEBBLE};
    for held in [None, Some(BLOCK_PEBBLE), Some(BLOCK_LOG)] {
        let blow = |tired: bool| {
            let ctx = a_field();
            let (striker, mut rx) = someone(&ctx, 1, 3.5, 8.5, 0.0);
            let (target, target_rx) = someone(&ctx, 2, 5.0, 8.5, std::f32::consts::PI);
            std::mem::forget(target_rx);
            if let Some(held) = held {
                hold(&striker, held);
            }
            if tired {
                striker.state.lock().unwrap().fight.empty_breath(Instant::now());
            }
            let full = health(&target);
            let aim = look_at(&striker, &target, 1.1, 0.0);
            crate::melee_attack(&ctx, &striker, 2, Some(aim));
            (full - health(&target), MAX_STAMINA - breath(&striker), exerted(&mut rx))
        };
        let (fresh, spent, said) = blow(false);
        let (weary, _, _) = blow(true);
        let cost = effort(held);
        assert!(fresh > 0.0, "a blow with {held:?} cost the one struck nothing");
        assert!((spent - cost).abs() < 0.05, "a blow with {held:?} spent {spent}, it costs {cost}");
        assert_eq!(said, vec![cost], "the striker's client was not told what the blow with {held:?} cost");
        assert!((weary - fresh * 0.5).abs() < 0.02, "a breathless blow with {held:?} took {weary}, a fresh one {fresh}");
    }
}

/// **The arrow that kills a deer goes down in it and lies in its carcass**,
/// or breaks on the roll any arrow into flesh has. It was first asked to
/// lodge in an animal already taken out of the living (`Animals::fell`),
/// which answered "broke" for every one -- the arrow that brought the deer
/// down was the one arrow of the hunt never found -- and then fell out onto
/// the grass at the kill. Shot into the flank the carcass lies with up, it
/// stands in the carcass; into the one it lies on, it is on the grass
/// beside it (`Arrows::into_carcass`).
#[test]
fn the_arrow_that_kills_a_deer_lies_in_its_carcass_or_beside_it() {
    use primitive_shared::animals::Species;
    for (facing, stands_in_it) in [(std::f32::consts::FRAC_PI_2, true), (-std::f32::consts::FRAC_PI_2, false)] {
        let ctx = a_deer_shot_dead(facing);
        assert!(lying(&ctx, BLOCK_FLINT_ARROW).is_empty(), "the arrow fell out onto the grass at the kill, before the deer was down");
        // Down, and laid -- as the tick loop does it.
        let here = [(1, (2.5f32, FLOOR as f32 + 1.0, 8.5f32))];
        let mut laid = Vec::new();
        for _ in 0..200 {
            let mut animals = ctx.animals.lock().unwrap();
            animals.step(&*ctx.world, &here, 0.05, 0.5);
            laid.extend(animals.take_fallen());
            if !laid.is_empty() {
                break;
            }
        }
        assert_eq!(laid.len(), 1, "the deer never came to rest");
        for death in laid {
            crate::lay_carcass(&ctx, death);
        }
        tick_arrows(&ctx, &[], 0.05);
        let stuck: Vec<_> = ctx.arrows.lock().unwrap().iter().filter(|a| a.is_stuck()).map(|a| a.position()).collect();
        let on_grass = lying(&ctx, BLOCK_FLINT_ARROW);
        if stands_in_it {
            assert_eq!((stuck.len(), on_grass.len()), (1, 0), "the arrow in the flank it lies with up is not in the carcass");
            let at = stuck[0];
            let cell = (at.0.floor() as i32, (at.1 - 0.01).floor() as i32, at.2.floor() as i32);
            let carcass = (-1..=1)
                .flat_map(|dx| (-1..=1).map(move |dz| (dx, dz)))
                .filter_map(|(dx, dz)| ctx.world.cached_block(cell.0 + dx, cell.1, cell.2 + dz))
                .any(|block| Species::of_carcass(block).is_some());
            assert!(carcass, "the arrow stands at {at:?}, nowhere near the carcass");
        } else {
            assert_eq!((stuck.len(), on_grass.len()), (0, 1), "the arrow under the carcass is not on the grass beside it");
        }
    }
}

/// A deer at (9.5, 8.5), run nearly to death, turned to face `facing`, and
/// shot dead in the flank by an archer standing at (2.5, 8.5).
fn a_deer_shot_dead(facing: f32) -> Arc<Context> {
    use primitive_shared::animals::Species;
    let ctx = a_field();
    let (archer, archer_rx) = someone(&ctx, 1, 2.5, 8.5, 0.0);
    std::mem::forget(archer_rx);
    hold(&archer, BLOCK_BOW);
    archer.state.lock().unwrap().inventory.put_in_slot(5, Stack::new(BLOCK_FLINT_ARROW, 1));
    // Rolls that never break a flint arrow into flesh, so what is tested is
    // the kill and not the dice.
    let seed = (0u64..).find(|s| (1..8).all(|n| primitive_shared::injury::roll(s + n) > 0.9)).unwrap();
    ctx.arrows.lock().unwrap().set_seed(seed);
    let deer = ctx.animals.lock().unwrap().spawn(Species::Deer, (9.5, FLOOR as f32 + 1.0, 8.5)).expect("a deer");
    // Run nearly to death already: a sliver of life left for the arrow.
    {
        let mut animals = ctx.animals.lock().unwrap();
        while animals.health(deer).expect("the deer died before the arrow") > 1.5 {
            let struck = animals.strike(deer, (8.5, FLOOR as f32 + 1.0, 8.5), 3.0, 0.25);
            assert!(matches!(struck, crate::logic::animals::Struck::Hurt), "the deer was not left a sliver: {struck:?}");
        }
    }
    // Turned after the blows, which turn it from whoever struck them.
    ctx.animals.lock().unwrap().turn_for_test(deer, facing);
    let flank = ctx.animals.lock().unwrap().pose(deer).expect("the deer").centre;
    let eye = {
        let s = archer.state.lock().unwrap();
        (s.position.0, s.position.1 + f64::from(primitive_shared::geometry::EYE_HEIGHT), s.position.2)
    };
    // Over the middle of the box by the drop over seven blocks, so it comes
    // down into the body (`flesh`) and not under the belly.
    shoot(&ctx, &archer, [(flank.0 - eye.0) as f32, (flank.1 + 0.35 - eye.1) as f32, (flank.2 - eye.2) as f32]);
    assert!(ctx.animals.lock().unwrap().health(deer).is_none(), "the arrow did not kill the deer");
    ctx
}

/// **A thing thrown at what is gone by the time it lands still comes down**,
/// and so does an arrow: the animal it met was killed by another blow in the
/// same tick, or the person it met has left. Both used to go with them.
#[test]
fn a_stone_and_an_arrow_that_meet_an_animal_already_gone_lie_where_they_met_it() {
    use crate::logic::arrows::Struck as Met;
    use primitive_shared::types::BLOCK_PEBBLE;
    let ctx = a_field();
    let gone = primitive_shared::protocol::entity_id(primitive_shared::protocol::EntitySource::Animal, 999_999);
    let at = (6.5, f64::from(FLOOR) + 1.5, 8.5);
    thrown_lands(&ctx, BLOCK_PEBBLE, 0, 1, Met::Animal(gone), at, (10.0, 0.0, 0.0));
    assert_eq!(lying(&ctx, BLOCK_PEBBLE).len(), 1, "a stone thrown at an animal already dead vanished");
    thrown_lands(&ctx, BLOCK_PEBBLE, 0, 1, Met::Player(424_242), at, (10.0, 0.0, 0.0));
    assert_eq!(lying(&ctx, BLOCK_PEBBLE).len(), 2, "a stone thrown at a person who has left vanished");
    let arrow = ctx.arrows.lock().unwrap().stick(1, BLOCK_FLINT_ARROW, at, (6, FLOOR + 1, 8));
    arrow_in_animal(&ctx, arrow, BLOCK_FLINT_ARROW, 1, gone, at, (30.0, 0.0, 0.0));
    assert_eq!(lying(&ctx, BLOCK_FLINT_ARROW).len(), 1, "an arrow into an animal already dead vanished");
}

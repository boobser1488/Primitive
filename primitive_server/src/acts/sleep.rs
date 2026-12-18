//! Lying down and getting up: beds, the lean-to, sitting, doors, the rest
//! a structure offers, and the night that passes when everybody is asleep.
//!
//! The hours of a night are lived rather than skipped -- every meter that
//! would have moved is moved by hand -- so a bed is the morning and not
//! the answer to hunger. Sitting is here because it is the same question
//! as lying: where a body fits, and where it stands when it gets up.

use crate::*;

/// Winds the world forward to dawn and wakes everybody.
///
/// **The hours are lived rather than skipped**, and that is the whole
/// design of this function. A night that cost nothing would make a bed
/// the answer to hunger, to thirst and to the cold -- lie down at dusk,
/// stand up fed. So the clock jumps, and every meter that would have
/// moved during those hours is moved by hand: hunger and thirst by the
/// idle rate, tiredness *down* by what the bed is worth.
///
/// Dawn rather than a fixed number of hours, because what a player wants
/// from a bed is the morning; and forward only -- a player who lies down
/// at breakfast sleeps a whole day round to the next dawn, which is
/// silly of them and is what they asked for.
///
/// **Morning wakes a sleeper and leaves them lying there.** It used to
/// stand everybody up, and with the night passing the tick after the one
/// player in a singleplayer world lay down, that was the whole of sleep as
/// a player met it: click the bed, be on your feet at dawn, having watched
/// the sun jump. Now the eyes open in bed -- `ServerMessage::Asleep` goes
/// false and the posture stays lying -- and the player gets up when they
/// press something (`ClientMessage::StandUp`).
pub(crate) fn sleep_through_to_dawn(ctx: &Arc<Context>, handles: &[Arc<players::PlayerHandle>]) {
    sleep_until(ctx, handles, DAWN, &[]);
}

/// When morning is, as a fraction of the day. A quarter: midnight is zero
/// and noon is a half, so this is six in the morning -- the hour the light
/// comes back (see the client's `sky`).
pub(crate) const DAWN: f32 = 0.25;

/// **The night passes -- unless it finds somebody first.** What the tick
/// loop calls when everybody is asleep, in front of `sleep_through_to_dawn`.
///
/// Each sleeper's bed is asked what the night would have made of it
/// (`animals::found_asleep_odds`: a fire near it or a shut door is never
/// found, a lean-to a quarter of the time, the open a half) and the animals
/// roll it (`Animals::find_the_sleeper`), which puts the pack down if it
/// comes. Only after dark: a day slept through is a day, and the wolves are
/// few and fed in it.
///
/// If nobody is found the night passes to dawn exactly as it always has. If
/// somebody is, **the clock stops halfway to dawn** -- the hour they came --
/// and everything up to it is charged as a night is; the found are stood
/// up, told (`Notice::WokenByWolves`), and the pack is already running in. Everybody else sleeps on: the night will pass for them when the
/// found are back in bed, if they get back to it.
///
/// Halfway, and not a random hour, because the hour is not a decision
/// anybody can make and a number nobody can see does not need to vary; and
/// not *at once*, because a night that woke you the moment your eyes shut
/// would read as the bed refusing you rather than as something finding you
/// in the dark.
pub(crate) fn pass_the_night(ctx: &Arc<Context>, handles: &[Arc<players::PlayerHandle>]) {
    let now = ctx.clock.time_of_day();
    if !logic::animals::is_night(now) {
        sleep_through_to_dawn(ctx, handles);
        return;
    }
    // Where each sleeper lies and how exposed it is. Each player's own lock
    // is taken and let go of again before the world is walked, and the
    // animals are asked afterwards, so no player lock is ever held across
    // the animals' one.
    //
    // **The room round the bed is looked at now, not remembered.** It used
    // to be `surroundings`, which is the periodic survey and is up to
    // `comfort::SURVEY_SECONDS` -- four seconds -- old, while the night is
    // judged `body::NIGHT_PASSES_AFTER_SECONDS` -- two and a half -- after
    // the eyes close. A player who walked in, shut the door behind them and
    // clicked the bed was therefore as likely as not judged on the reading
    // taken while they were still standing outside it, and the wolves came
    // through a wall: a shut door is the dearest answer to the night there
    // is (`animals::found_asleep_odds`) and it has to be read, not recalled.
    // One flood fill per sleeper per night, and the reading is kept, so the
    // night's other question -- whether this was a night at home
    // (`comfort::rests_at_home`) -- is answered off the same one.
    let mut asked: Vec<(PlayerId, (f32, f32, f32), f32)> = Vec::new();
    for handle in handles {
        let Some(at) = ({
            let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            state
                .sleeping_in
                .map(|_| primitive_shared::geometry::narrow(state.position))
        }) else {
            continue;
        };
        let feet = (at.0.floor() as i32, at.1.floor() as i32, at.2.floor() as i32);
        let place = primitive_shared::comfort::survey(
            |x, y, z| ctx.world.cached_block(x, y, z),
            feet,
        );
        {
            let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            state.surroundings = place;
            state.since_survey = 0.0;
        }
        asked.push((handle.id, at, place.enclosure));
    }
    let mut found: Vec<PlayerId> = Vec::new();
    {
        let mut animals = ctx.animals.lock().unwrap_or_else(|e| e.into_inner());
        for (who, at, enclosure) in asked {
            let fire = logic::animals::fire_keeps_the_night_off(&*ctx.world, at);
            let odds = primitive_shared::animals::found_asleep_odds(enclosure, fire);
            if !animals.find_the_sleeper(&*ctx.world, at, odds).is_empty() {
                found.push(who);
            }
        }
    }
    if found.is_empty() {
        sleep_through_to_dawn(ctx, handles);
        return;
    }
    let ahead = (DAWN - now).rem_euclid(1.0);
    sleep_until(ctx, handles, (now + ahead * 0.5).rem_euclid(1.0), &found);
}

/// Winds the clock to `until`, charging every sleeper for the hours, and
/// wakes them -- all of them into the morning when `found` is empty, and
/// only the `found` (onto their feet, with the notice) when it is not. See
/// `pass_the_night` for why the two are one function: the hours up to the
/// wolves are billed exactly as the hours up to dawn are.
pub(crate) fn sleep_until(ctx: &Arc<Context>, handles: &[Arc<players::PlayerHandle>], until: f32, found: &[PlayerId]) {
    let now = ctx.clock.time_of_day();
    // How far forward, never backwards and never zero: a player who
    // lies down exactly at dawn sleeps the day round rather than
    // finding the clock refusing to move.
    let ahead = (until - now).rem_euclid(1.0);
    let ahead = if ahead == 0.0 { 1.0 } else { ahead };
    let seconds = ahead * ctx.clock.day_length_seconds();
    // Setting just the hour is the operator command: it keeps yesterday's
    // date when the bed crosses midnight.
    ctx.clock.set_world_days(ctx.clock.world_days() + ahead);
    // A night cut short is not a morning: nobody else wakes, nobody is
    // told they slept well, and no lean-to falls in.
    let morning = found.is_empty();

    for handle in handles {
        // **The new hour first, and to this player's own queue.** The
        // periodic sync is up to a couple of seconds away, and the client
        // lifts its dark screen when it is told it is awake: a morning
        // sent after the waking would be a night sky the player opens
        // their eyes on, snapping to day a moment later. One queue keeps
        // the order; a broadcast is a second path to race this one.
        handle.send(ctx.clock.sync());
        let woken = found.contains(&handle.id);
        let outcome = {
            let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            // Awake, and still in the bed -- see the note above. Or, on a
            // night cut short, asleep still unless it was them it found.
            if morning || woken {
                state.asleep_since = None;
            }
            let rest = state
                .sleeping_in
                .and_then(|at| ctx.world.cached_block(at.0, at.1, at.2))
                .and_then(primitive_shared::body::Rest::of)
                .unwrap_or(primitive_shared::body::Rest::Straw);
            // The night's tiredness, all at once and down to what this
            // sort of bed leaves behind.
            let floor = 1.0 - rest.recovery();
            state.vitals.rest(seconds, primitive_shared::body::SLEEP_RECOVERY_PER_SECOND, floor);
            // ...and the night's hunger and thirst, at the resting
            // rate. A sleeping body is the cheapest a body gets and it
            // is not free.
            // The stages are counted in the world's days, as in the tick.
            state.vitals.set_day_length(ctx.clock.day_length_seconds());
            let hunger = state.vitals.digest(survival::Effort::IDLE, seconds);
            let thirst = state
                .vitals
                .drink_down(primitive_shared::body::Exertion::RESTING, seconds);
            // **A night at home** -- a bed, a shut room, a fire lit beside it
            // (`comfort::rests_at_home`) -- keeps the next half day's hunger
            // down, and it is said. After the night's own hunger, so the
            // night is not billed at the rested rate: the reward is the day
            // ahead. The place is the last survey, taken while lying in the
            // bed or on the way to it (`SURVEY_SECONDS`).
            if morning && state.sleeping_in.is_some() && primitive_shared::comfort::rests_at_home(&state.surroundings) {
                state.vitals.rest_at_home();
                handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::SleptAtHome });
            }
            // **Whatever the night did, reported as it happened.** Both
            // outcomes used to be thrown away and "changed" sent in their
            // place, so a night that starved a sleeper to death marked
            // them dead on the server and told nobody: no death screen,
            // health at nothing, and -- because a dead body takes no more
            // damage -- a player who could no longer be hurt by anything.
            // A player reported exactly that: lay down, felt a blow, and
            // woke immortal at zero health.
            let died = |outcome: &survival::Outcome| matches!(outcome, survival::Outcome::Died { .. });
            let illness = state.vitals.sicken(seconds);
            if died(&hunger) {
                hunger
            } else if died(&thirst) {
                thirst
            } else if died(&illness) {
                illness
            } else {
                survival::Outcome::Changed
            }
        };
        // **A body the night killed is taken out of the bed; a living one
        // is not.** Death lets go of a seat and not of a bed (a blow wakes
        // a sleeper first, so it never had to), and a night that starves
        // somebody strikes nothing -- so without this the corpse would be
        // drawn lying in the bed on every other screen until the respawn,
        // and the bed would turn the next player away.
        if matches!(outcome, survival::Outcome::Died { .. }) {
            stand_up(ctx, handle, None);
        } else if woken {
            // **On their feet, and told why.** Stood up rather than left
            // lying, because what woke them is running at the bed and a
            // player who had to press a key to get up first would lose the
            // two seconds the pack was put down far enough off to give.
            stand_up(ctx, handle, None);
            handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::WokenByWolves });
        } else if morning {
            // No line in the chat: "you wake at first light" was English
            // on every screen. The client says it, in the player's
            // language, once the dark has lifted.
            send_asleep(handle);
            // ...and a lean-to slept in falls in with the morning.
            collapse_lean_to(ctx, handle);
        }
        send_body(handle);
        report_vitals(ctx, handle, outcome);
    }
}

/// **A lean-to slept in falls in at dawn** (`types::BLOCK_LEAN_TO`), and the
/// sleeper wakes beside a heap of what is left of it (`LEAN_TO_REMAINS`).
///
/// **At the morning the night passed, not when the sleeper gets up.** Waiting
/// for the gesture would make a lean-to that lasts as long as its sleeper
/// stays lying in it -- a player who never stands up would keep the roof for
/// the day -- and the price is the night, which has been paid by now. The
/// sleeper is stood up first, out of cells that are about to be nothing.
///
/// Rejected: *a lean-to that wears out over nights*, a count of three or
/// five. It is a number nobody could see in a heap of leaves, and "one
/// night" is a rule a player plans a trip around.
pub(crate) fn collapse_lean_to(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>) {
    use primitive_shared::types::{BLOCK_AIR, LEAN_TO_REMAINS};
    let Some(key) = handle.state.lock().unwrap_or_else(|e| e.into_inner()).sleeping_in else {
        return;
    };
    let Some(anchor) = ctx.world.cached_block(key.0, key.1, key.2).filter(|&b| primitive_shared::lean_to::is_lean_to(b)) else {
        return;
    };
    // All fifteen cells that are still this hut, not the bed's two: the walls
    // and the roof fall in with the bed they were over.
    let cells: Vec<(i32, i32, i32)> = primitive_shared::lean_to::cells(
        primitive_shared::lean_to::anchor(key, anchor),
        primitive_shared::types::block_facing(anchor),
    )
    .into_iter()
    .filter(|&(cell, shape)| ctx.world.cached_block(cell.0, cell.1, cell.2) == Some(shape))
    .map(|(cell, _)| cell)
    .collect();
    stand_up(ctx, handle, None);
    for &cell in &cells {
        if !ctx.world.set_block(cell.0, cell.1, cell.2, BLOCK_AIR) {
            continue;
        }
        ctx.metrics.block_edits.fetch_add(1, Ordering::Relaxed);
        broadcast_block(ctx, cell, BLOCK_AIR);
        ctx.falling.lock().unwrap_or_else(|e| e.into_inner()).on_block_changed(cell.0, cell.1, cell.2);
        notify_mechanics(ctx, cell.0, cell.1, cell.2);
    }
    let centre = (key.0 as f32 + 0.5, key.1 as f32 + 0.5, key.2 as f32 + 0.5);
    let mut items = ctx.items.lock().unwrap_or_else(|e| e.into_inner());
    for (block, count) in LEAN_TO_REMAINS {
        items.spawn(block, count, primitive_shared::geometry::wide(centre), (0.0, 0.0, 0.0), None, Instant::now());
    }
}

/// Whether the night may pass now: everybody on the server is asleep, and
/// has been for long enough that their screen is already dark.
///
/// **Everybody, and for a while.** Everybody is the old rule and is kept --
/// one sleeper on a server of five does not decide the hour for the other
/// four, and a sleeper whose friends are awake simply lies there resting,
/// on a black screen that says why the night is not passing. *For a while*
/// is the new half, and it is `body::NIGHT_PASSES_AFTER_SECONDS`: the clock
/// used to jump on the first tick everybody was in bed, which in
/// singleplayer is the tick after lying down, in front of eyes that had not
/// had time to close.
///
/// Rejected: the client asking for the night once its fade has finished.
/// It is one message fewer to trust the other way -- but a server that
/// waited for word from every client would be a server one stalled client
/// can keep in the dark for ever, and a modified one could ask on the first
/// frame. The fade's length is a rule both sides already share.
pub(crate) fn night_may_pass(handles: &[Arc<players::PlayerHandle>]) -> bool {
    let wait = std::time::Duration::from_secs_f32(primitive_shared::body::NIGHT_PASSES_AFTER_SECONDS);
    !handles.is_empty()
        && handles.iter().all(|h| {
            h.state
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .asleep_since
                .is_some_and(|since| since.elapsed() >= wait)
        })
}

/// A player lies down on a bed or a heap of straw.
///
/// **What sleep is here, and what it deliberately is not.** It is not a
/// cutscene and it is not a skip button: the player lies down, the
/// server stops taking their movement (see `ServerMessage::Asleep`),
/// and tiredness drains at `body::SLEEP_RECOVERY_PER_SECOND` while they
/// lie there. If *everybody* on the server is asleep, the clock is
/// wound forward to dawn -- and the hours it skipped are charged for:
/// hunger, thirst and the body's own drift all advance as if they had
/// been lived through, because a night that fed you would make sleeping
/// the answer to hunger.
///
/// Refused with a reason rather than in silence in three cases: standing
/// too far from the bed to be on it, being in danger, and already being
/// asleep. The middle one is the interesting one -- sleeping through a
/// wolf is not a mechanic anybody wants to discover the morning after.
pub(crate) fn lie_down(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    at: (i32, i32, i32),
    rest: primitive_shared::body::Rest,
) {
    let block = ctx.world.cached_block(at.0, at.1, at.2).unwrap_or(0);
    let key = bed_key(ctx, at, block);
    // **The same gesture gets you up again**, which is why this is a
    // toggle rather than a refusal -- and it is the same bed from either
    // end, because the state names the bed by its key and not by the half
    // that was clicked.
    {
        let already = {
            let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            state.sleeping_in == Some(key)
        };
        if already {
            // Silently: the player pressed the key and saw themselves stand.
            // A chat line saying so was the game narrating its own
            // animation, which is noise in a chat, not news.
            stand_up(ctx, handle, None);
            return;
        }
    }

    let refusal = {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.sleeping_in.is_some() {
            Some(primitive_shared::notice::Notice::AlreadyAsleep)
        } else if state.vitals.last_blow_elapsed() < HURT_RECENTLY_SECS {
            // Being hit is the one thing that must stop this, and the
            // check is "were you hit *recently*" rather than "is
            // something near you": the server would otherwise have to
            // scan for animals, and a scan that says "no" the instant
            // before a boar arrives is a scan that bought nothing.
            //
            // **Struck, and only struck** (`survival::Harm::Blow`). This
            // read `last_damage_elapsed`, which every path that took health
            // set -- so the hungry, the parched, the frozen, the sunstruck
            // and the poisoned were all told "you cannot sleep while
            // something is hurting you" and went looking for the something.
            // Four of the five now say what is actually wrong; the fifth,
            // bad water, is a thing you can sleep off and no longer keeps
            // anybody up at all.
            Some(primitive_shared::notice::Notice::HurtCannotSleep)
        } else if state.vitals.exposed_to_death() {
            // **The blizzard and the salt flat**, on the same argument the
            // empty stomach below gets: past `body::FREEZING` the cold is
            // taking health every second, the night is charged in one step,
            // and a player who lies down there is a player who wakes up
            // dead. Refusing turns it into the decision it should be --
            // light a fire, shut the door, put the wool on. Asked of the
            // body's own temperature rather than of a damage clock, because
            // the cold is a state and not an event: a clock would let a
            // freezing player into bed in the gap between two ticks of it.
            let cold = state.vitals.temperature() < primitive_shared::body::FREEZING;
            Some(if cold {
                primitive_shared::notice::Notice::TooColdToSleep
            } else {
                primitive_shared::notice::Notice::TooHotToSleep
            })
        } else if state.vitals.nourishment() <= 0.0 {
            // **An empty stomach or an empty waterskin keeps you up.**
            // The night's hunger and thirst are charged all at once when
            // everybody sleeps (`sleep_through_to_dawn`), and a body that
            // is already starving takes that as damage in one step: the
            // player lies down and is dead by the time the screen goes
            // dark. Refusing with a reason turns it into the decision it
            // should be -- eat first, or stay up.
            Some(primitive_shared::notice::Notice::TooHungryToSleep)
        } else if state.vitals.hydration() <= 0.0 {
            Some(primitive_shared::notice::Notice::TooThirstyToSleep)
        } else {
            None
        }
    };
    // ...and one body to a bed. Two players lying down from its two ends
    // were put in the same place, one inside the other.
    let taken = || {
        ctx.registry.handles().iter().any(|other| {
            other.id != handle.id
                && other.state.lock().unwrap_or_else(|e| e.into_inner()).sleeping_in == Some(key)
        })
    };
    let refusal = refusal.or_else(|| taken().then_some(primitive_shared::notice::Notice::BedTaken));
    if let Some(what) = refusal {
        handle.send(ServerMessage::Notice { what });
        return;
    }

    let player_yaw = handle.state.lock().unwrap_or_else(|e| e.into_inner()).yaw;
    let (place, yaw) = lying_place(ctx, &bed_cells(ctx, key), player_yaw);
    {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        state.sleeping_in = Some(key);
        // The moment the eyes close, which the night waits on: see
        // `night_may_pass`.
        state.asleep_since = Some(std::time::Instant::now());
        state.sitting_on = None;
        // On the bed rather than beside it, so a sleeper is where the
        // bed is on every other player's screen -- across the middle of
        // it, lying the way it runs (the snapshot's yaw; see
        // `protocol::Posture`).
        state.position = primitive_shared::geometry::wide(place);
        state.yaw = yaw;
        state.anticheat.reset_to(primitive_shared::geometry::wide(place));
    }
    send_asleep(handle);
    handle.send(ServerMessage::Posture {
        posture: primitive_shared::protocol::Posture::Lying,
        at: Some(primitive_shared::geometry::wide(place)),
        yaw,
    });
    let _ = rest;
    game::rules::slept(ctx, handle, at);
}

/// Swings a door: both halves, open if they were shut and shut if they were
/// open, told to everyone who can see either.
///
/// **The client has already done it**, on its own screen, the moment the
/// player clicked (`primitive_client`'s `swing_door_locally`): a door that
/// waited a round trip to move would be a door that sticks on every server
/// further than the next room. This is the authority it predicted, and what
/// it broadcasts is what every client -- the swinger's included -- ends up
/// showing.
///
/// Only the half that is the clicked half's partner goes with it, so a lone
/// half an edit left behind swings alone rather than taking a stranger's
/// door along. Nobody standing in the doorway stops it: a door swung into a
/// player is a door the player is pushed out of the way of, which the
/// collider already does for anything that appears round a body.
///
/// **Both halves are swung only over what was read, and together**
/// (`World::replace_blocks`), and the answer says whether they were. They
/// were two plain writes, and a break landing between the swing's read and
/// its writes took the door, dropped it, and then had both halves written
/// back over the air, swung: a door on the ground and the same door in the
/// frame. A swing that finds the door changed swings nothing, and its
/// caller puts the swinger's screen back (`unswing_door`).
pub(crate) fn swing_door(ctx: &Arc<Context>, at: (i32, i32, i32), block: primitive_shared::types::BlockId) -> bool {
    use primitive_shared::types::{door_partner, door_swung};
    let mut cells = vec![(at, block, door_swung(block))];
    if let Some((other, expected)) = door_partner(at, block) {
        if ctx.world.cached_block(other.0, other.1, other.2) == Some(expected) {
            cells.push((other, expected, door_swung(expected)));
        }
    }
    if !ctx.world.replace_blocks(&cells) {
        return false;
    }
    for (cell, _, swung) in cells {
        broadcast_block(ctx, cell, swung);
        notify_mechanics(ctx, cell.0, cell.1, cell.2);
    }
    true
}

/// Tells one player how a door they could not reach really hangs, both
/// halves: the correction for a swing their client predicted and the
/// server refused. Nothing for a cell that is not a door.
pub(crate) fn unswing_door(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>, at: (i32, i32, i32)) {
    let Some(block) = ctx.world.cached_block(at.0, at.1, at.2) else {
        return;
    };
    if !primitive_shared::types::is_door(block) {
        return;
    }
    let mut cells = vec![(at, block)];
    if let Some((other, _)) = primitive_shared::types::door_partner(at, block) {
        if let Some(there) = ctx.world.cached_block(other.0, other.1, other.2) {
            cells.push((other, there));
        }
    }
    for ((x, y, z), block_id) in cells {
        handle.send(ServerMessage::BlockUpdate(BlockChange { global_x: x, global_y: y, global_z: z, block_id }));
    }
}

/// The cell a bed is known by, whichever half was clicked: its head, or
/// the cell itself for a heap of straw or for a lone half an older save
/// left behind.
///
/// **One name per bed**, so that clicking the foot of the bed you are
/// asleep in gets you up (the toggle compares cells), a bed broken at its
/// foot is noticed by a sleeper named at its head, and two players cannot
/// lie down in one bed from its two ends.
pub(crate) fn bed_key(
    ctx: &Arc<Context>,
    at: (i32, i32, i32),
    block: primitive_shared::types::BlockId,
) -> (i32, i32, i32) {
    // **A lean-to is known by its middle**, whichever of its fifteen cells was
    // clicked: its walls and its roof are no bed (`types::is_bed`), and a
    // sleeper named by the wall they clicked would be laid in the wall. The
    // middle is the head of the bed it is, so what follows is the bed's.
    if primitive_shared::lean_to::is_lean_to(block) {
        let anchor = primitive_shared::lean_to::anchor(at, block);
        if ctx.world.cached_block(anchor.0, anchor.1, anchor.2).is_some_and(primitive_shared::lean_to::is_anchor) {
            return anchor;
        }
    }
    match primitive_shared::types::bed_partner(at, block) {
        Some((head, expected))
            if !primitive_shared::types::is_bed_head(block)
                && ctx.world.cached_block(head.0, head.1, head.2) == Some(expected) =>
        {
            head
        }
        _ => at,
    }
}

/// The cells of the bed a key names, head first: two for a whole bed,
/// one for anything else.
pub(crate) fn bed_cells(ctx: &Arc<Context>, key: (i32, i32, i32)) -> Vec<(i32, i32, i32)> {
    let block = ctx.world.cached_block(key.0, key.1, key.2).unwrap_or(0);
    match primitive_shared::types::bed_partner(key, block) {
        Some((foot, expected))
            if primitive_shared::types::is_bed_head(block)
                && ctx.world.cached_block(foot.0, foot.1, foot.2) == Some(expected) =>
        {
            vec![key, foot]
        }
        _ => vec![key],
    }
}

/// Where a body lies on a bed, and which way its head points.
///
/// Across the seam of a whole bed, head toward the head half: the body is
/// two cells long and lies in both. On one cell -- a lone half an older
/// save left behind, a pallet of straw from before it was two cells among
/// them -- the middle of it, head behind the way it faces. Anything else a
/// body can lie on is laid the way the player was facing, turned to the
/// nearest side, because a body lying across a diagonal of its cell would
/// hang out of two corners.
/// How far a thing that stands at `cell` is lowered onto the lip under it
/// (`geometry::standing_rest`), read off the world: the seat and the
/// mattress go down with the stool and the bed, or a sitter sits a quarter
/// over the seat drawn under them.
pub(crate) fn standing_rest_at(ctx: &Arc<Context>, cell: (i32, i32, i32), block: primitive_shared::types::BlockId) -> f32 {
    primitive_shared::geometry::standing_rest(block, |dx, dy, dz| {
        ctx.world.cached_block(cell.0 + dx, cell.1 + dy, cell.2 + dz).unwrap_or(primitive_shared::types::BLOCK_AIR)
    })
}

pub(crate) fn lying_place(
    ctx: &Arc<Context>,
    cells: &[(i32, i32, i32)],
    player_yaw: f32,
) -> ((f32, f32, f32), f32) {
    let key = cells[0];
    let block = ctx.world.cached_block(key.0, key.1, key.2).unwrap_or(0);
    let count = cells.len() as f32;
    let (sx, sz) = cells
        .iter()
        .fold((0.0, 0.0), |(x, z), c| (x + c.0 as f32 + 0.5, z + c.2 as f32 + 0.5));
    // On the bed's top -- which in a lean-to is the bed of leaves inside it,
    // not the top of its cell: the cell is as tall as the thatch over the
    // bed (`types::collision_height`), and a sleeper put there lay on the
    // roof.
    let lies_on = if primitive_shared::lean_to::is_lean_to(block) {
        primitive_shared::lean_to::BED_TOP
    } else {
        primitive_shared::types::collision_height(block)
    };
    // ...on a bed that stands on a lip, a quarter lower (`geometry::standing_rest`).
    let place = (sx / count, key.1 as f32 + lies_on - standing_rest_at(ctx, key, block), sz / count);
    let yaw = if let [head, foot] = cells {
        ((head.2 - foot.2) as f32).atan2((head.0 - foot.0) as f32)
    } else if primitive_shared::types::is_bed(block) {
        // A lone half: its head is behind the way it faces.
        let (dx, dz) = primitive_shared::types::block_facing(block).step();
        (-dz as f32).atan2(-dx as f32)
    } else {
        (player_yaw / std::f32::consts::FRAC_PI_2).round() * std::f32::consts::FRAC_PI_2
    };
    (place, yaw)
}

/// A player sits down on a stool.
///
/// **On it, and seen on it.** Sitting used to set a claim and say "you sit
/// down" in the chat, and nothing else happened: the player stood where
/// they had clicked from, a stride away, their camera at standing height,
/// and every other player saw them standing there too. The body goes onto
/// the seat now -- a seat is the top of the stool's collider, so the feet
/// rest on something -- and the client is told, so the eye comes down
/// (`ServerMessage::Posture`).
///
/// Refused where a seated body would not fit (a stool under a low shelf),
/// because putting the collider there would be putting a player inside a
/// block. Sitting is still not a lock: walking away gets you up, and so
/// does the same click.
///
/// **A chair is sat in facing the way it faces**, and that is the one
/// thing it does a stool does not. The server turns the body to the chair
/// (`types::seat_yaw`) and remembers the turn (`PlayerRuntime::seat_facing`),
/// because a sitter's own transforms keep arriving while they look round:
/// the snapshot's yaw would otherwise be wherever their camera points, and
/// every other screen would draw a figure swivelling on a chair with a
/// back. The body is also set back from the middle of the cell toward the
/// back (`CHAIR_SEAT_BACK`), so the figure leans on it rather than
/// perching a hand's width in front of it.
///
/// **One body to a seat.** The stool never asked, and two players clicking
/// one were put in the same place, one inside the other -- the bed's bug,
/// which `lie_down` answered long ago with the same question.
pub(crate) fn sit_down(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    at: (i32, i32, i32),
    block: primitive_shared::types::BlockId,
) {
    /// How far a chair's sitter is set back from the middle of its cell,
    /// in blocks: a sixteenth, which puts the back of the figure's torso
    /// (two model units deep either side of its middle) against the front
    /// of the uprights at four and three quarter sixteenths from the back
    /// edge (`mesh::CHAIR`). The collider still fits: it reaches three
    /// tenths either side, and the back is not collided with.
    const CHAIR_SEAT_BACK: f32 = 1.0 / 16.0;
    let facing = primitive_shared::types::seat_yaw(block);
    let (back_x, back_z) = facing.map_or((0.0, 0.0), |yaw| {
        (-yaw.cos() * CHAIR_SEAT_BACK, -yaw.sin() * CHAIR_SEAT_BACK)
    });
    let seat = (
        at.0 as f32 + 0.5 + back_x,
        at.1 as f32 + primitive_shared::types::collision_height(block) - standing_rest_at(ctx, at, block),
        at.2 as f32 + 0.5 + back_z,
    );
    let (already, asleep, looking) = {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        (state.sitting_on == Some(at), state.sleeping_in.is_some(), state.yaw)
    };
    if already {
        stand_up(ctx, handle, None);
        return;
    }
    if asleep {
        return; // a sleeper's clicks belong to the bed they are in
    }
    let taken = ctx.registry.handles().iter().any(|other| {
        other.id != handle.id
            && other.state.lock().unwrap_or_else(|e| e.into_inner()).sitting_on == Some(at)
    });
    if taken {
        handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::SeatTaken });
        return;
    }
    if !body_fits(ctx, seat) {
        handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::NoRoomToSit });
        return;
    }
    let yaw = facing.unwrap_or(looking);
    {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        state.sitting_on = Some(at);
        // Written every time a seat is taken, `None` for a stool, so a
        // chair's turn never outlives the chair into the next seat.
        state.seat_facing = facing;
        state.position = primitive_shared::geometry::wide(seat);
        if let Some(yaw) = facing {
            state.yaw = yaw;
        }
        state.anticheat.reset_to(primitive_shared::geometry::wide(seat));
    }
    handle.send(ServerMessage::Posture {
        posture: primitive_shared::protocol::Posture::Sitting,
        at: Some(primitive_shared::geometry::wide(seat)),
        yaw,
    });
    // **No "you sit down" in the chat.** The posture is the answer; a line
    // repeating what the screen already shows pushed the lines that
    // mattered -- who arrived, what was refused -- up and out of sight.
    // Refusals still speak (`ServerMessage::Error`), because a refusal is
    // the one thing the screen cannot show.
}

/// Gets a player off whatever they are lying or sitting on, whether they
/// asked to or not.
///
/// One place, because there are six ways it happens -- they asked, they
/// walked off, the bed or the stool was broken, morning came, something
/// hurt them -- and every one of them has to do the same things: clear the
/// state, tell the client (which may not be predicting), and put the body
/// somewhere it can stand. That last one is new, and it is the bug: waking
/// left the collider where the server had laid it, on the mattress, so a
/// bed against a wall woke its sleeper with the headboard through their
/// shoulders, and a player woken by a broken bed was standing in the air
/// over the hole. See `standing_place`. Getting off a stool leaves the body
/// where it is: it is already standing on something, the seat or the floor
/// it walked to.
pub(crate) fn stand_up(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>, why: Option<&str>) {
    let (bed, seat, rowing, position) = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        // Out of bed is awake, however they got out of it.
        state.asleep_since = None;
        (state.sleeping_in.take(), state.sitting_on.take(), state.rowing.take(), state.position)
    };
    // **Getting up from the oars** is getting up from a seat: the body stays
    // on the deck where it sat (`aboard` is left alone), and the raft has
    // nobody pulling.
    if rowing.is_some() {
        rafts::forget(ctx, handle.id);
        handle.send(ServerMessage::Oars { raft: None });
    }
    // ...and getting up off a horse is getting off it.
    if handle.state.lock().unwrap_or_else(|e| e.into_inner()).riding.is_some() {
        horses::dismount(ctx, handle, why);
        return;
    }
    if bed.is_none() && seat.is_none() && rowing.is_none() {
        return;
    }
    let at = bed.map(|key| {
        let place = standing_place(ctx, &bed_cells(ctx, key), primitive_shared::geometry::narrow(position));
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        state.position = primitive_shared::geometry::wide(place);
        state.anticheat.reset_to(primitive_shared::geometry::wide(place));
        place
    });
    send_asleep(handle);
    handle.send(ServerMessage::Posture {
        posture: primitive_shared::protocol::Posture::Standing,
        at: at.map(primitive_shared::geometry::wide),
        yaw: 0.0,
    });
    if let Some(text) = why {
        handle.send(ServerMessage::Chat {
            from: None,
            username: "server".to_string(),
            text: text.to_string(),
        });
    }
    // Out of a *bed*: getting up off a stool or the oars is not waking.
    if bed.is_some() {
        game::rules::woke(ctx, handle);
    }
}

/// Whether a player's whole collider fits with its feet at `feet`: nothing
/// solid anywhere inside it, and every cell it reaches loaded. Touching is
/// fitting -- feet resting exactly on a seat are not inside the seat.
pub(crate) fn body_fits(ctx: &Arc<Context>, feet: (f32, f32, f32)) -> bool {
    use primitive_shared::geometry::{for_each_block_box, BOX_OVERHANG, PLAYER_HALF_WIDTH, PLAYER_HEIGHT};
    const TOUCH: f32 = 1e-3;
    let min = [feet.0 - PLAYER_HALF_WIDTH, feet.1, feet.2 - PLAYER_HALF_WIDTH];
    let max = [feet.0 + PLAYER_HALF_WIDTH, feet.1 + PLAYER_HEIGHT, feet.2 + PLAYER_HALF_WIDTH];
    // **The cells round the body as well as under it**: a leaning palm's bark
    // stands out of the piece it grew in by up to `BOX_OVERHANG`, and the
    // client's collider looks that far (`physics::for_each_solid`). Those
    // cells need not be loaded; the ones the body is in still must.
    let inner = |x: i32, z: i32| {
        (min[0].floor() as i32..=max[0].floor() as i32).contains(&x)
            && (min[2].floor() as i32..=max[2].floor() as i32).contains(&z)
    };
    for x in (min[0] - BOX_OVERHANG).floor() as i32..=(max[0] + BOX_OVERHANG).floor() as i32 {
        for y in min[1].floor() as i32..=max[1].floor() as i32 {
            for z in (min[2] - BOX_OVERHANG).floor() as i32..=(max[2] + BOX_OVERHANG).floor() as i32 {
                let Some(block) = ctx.world.cached_block(x, y, z) else {
                    if inner(x, z) {
                        return false;
                    }
                    continue;
                };
                let mut inside = false;
                let near = |dx: i32, dy: i32, dz: i32| {
                    ctx.world.cached_block(x + dx, y + dy, z + dz).unwrap_or(primitive_shared::types::BLOCK_AIR)
                };
                for_each_block_box(block, x, y, z, near, |lo, hi| {
                    inside |= (0..3).all(|a| lo[a] < max[a] - TOUCH && hi[a] > min[a] + TOUCH);
                });
                if inside {
                    return false;
                }
            }
        }
    }
    true
}

/// Where a player getting out of a bed stands.
///
/// **Beside it, on the floor, and never inside anything.** The cells round
/// the bed are tried in turn -- beside it before past its ends, because
/// that is the way out of a bed -- for one with a whole floor under it and
/// room for a body; if none has, the top of the bed, which always has a
/// floor and is where they already were.
pub(crate) fn standing_place(
    ctx: &Arc<Context>,
    cells: &[(i32, i32, i32)],
    fallback: (f32, f32, f32),
) -> (f32, f32, f32) {
    let (ax, az) = match cells {
        [head, foot] => (head.0 - foot.0, head.2 - foot.2),
        _ => (1, 0),
    };
    let around = [(-az, ax), (az, -ax), (ax, az), (-ax, -az)];
    for &(cx, cy, cz) in cells {
        for (dx, dz) in around {
            let (x, z) = (cx + dx, cz + dz);
            if cells.contains(&(x, cy, z)) {
                continue;
            }
            let floor = ctx
                .world
                .cached_block(x, cy - 1, z)
                .map_or(0.0, primitive_shared::types::collision_height);
            let feet = (x as f32 + 0.5, cy as f32, z as f32 + 0.5);
            if floor >= 1.0 && body_fits(ctx, feet) {
                return feet;
            }
        }
    }
    fallback
}

/// Takes the other half of a bed away once one half has gone, without a
/// second drop.
///
/// **One bed, one item, whichever half went first.** A bed is placed as
/// two cells from one item (see `types::BED_HEAD`), so breaking it gives
/// one item back -- the drop of the half that was broken -- and must not
/// leave the other half standing: half a bed is a pillow on the floor that
/// sleeps as well as a whole one.
///
/// Called from every path a cell stops being a bed on -- the collapse of
/// something whose floor went, a mod's `break_block` -- but the player's
/// break, which pays and so claims the other half with its own in one write
/// (`structure_rest`). It takes the partner only if it still is the
/// matching half, so a lone half from an older save, or a cell somebody has
/// already built over, is left alone.
///
/// **And a door's other half** (`types::door_partner`), open or shut as the
/// half that went was: a door broken at its top gives one door, and does not
/// leave its bottom half standing as a door a cell tall.
///
/// **And a tall plant's other half, on the same terms** (`types::plant_partner`):
/// a nettle pulled up by its top gives its fibre once and takes its stalk with
/// it, and one cut at the foot does not leave its upper half standing on air
/// for the collapse pass to pay out a second time.
pub(crate) fn break_bed_partner(
    ctx: &Arc<Context>,
    at: (i32, i32, i32),
    removed: primitive_shared::types::BlockId,
) {
    // Cell by cell, each only over what it was read as: nobody is paid for
    // these, so a cell somebody else took in between is simply theirs. The
    // player's break does not come here -- it claims the rest with its own
    // cell in one write (`structure_rest`).
    for (cell, there, ours) in structure_rest(ctx, at, removed) {
        if ours && ctx.world.replace_block(cell.0, cell.1, cell.2, there, primitive_shared::types::BLOCK_AIR) {
            rest_taken(ctx, &[(cell, there, ours)]);
        }
    }
}

/// Every other cell of the thing `removed` was a cell of, with exactly what
/// stands in it and whether that still is the thing's -- for a claim that
/// takes the thing's cells and holds the rest to what was read
/// (`World::replace_blocks`). Empty for a thing of one cell; a cell in no
/// loaded chunk is left out.
///
/// **The cells that are not the thing's are in it too**, compared and not
/// taken, and that is the half of this that is not obvious. A door swung
/// open and shut again between the break's read of its own half (shut) and
/// its read of the other (open) found the other no match and claimed its
/// own half alone, and the door's top stood on over its own drop -- for a
/// second breaker to claim alone and drop again. Held to "open" in the
/// claim, the top that is shut again fails it, and the break reads the door
/// afresh.
///
/// **A rack comes down whole, all four cells** (`types::rack_partners`):
/// any one of them broken is the frame taken apart, and a cell left
/// standing would be a rack that is a rack to the eye and to nothing
/// else. The goods bits are left out of the match: what hangs on a
/// column does not decide whether a cell is part of this rack.
/// ...and a lean-to all fifteen, on the same terms: one cell taken is the
/// hut taken apart, and the one item it gave is the hut
/// (`lean_to::partners`). Only the cells that still are this hut's go.
///
/// Split from [`break_bed_partner`] so the player's break can claim these
/// with the cell it was swung at, in one write: two players at the two ends
/// of one bed each claimed only their own end, each won, and each dropped a
/// bed.
pub(crate) fn structure_rest(
    ctx: &Arc<Context>,
    at: (i32, i32, i32),
    removed: primitive_shared::types::BlockId,
) -> Vec<((i32, i32, i32), primitive_shared::types::BlockId, bool)> {
    use primitive_shared::types::BlockId;
    /// What a partner cell has to hold to be the thing's.
    #[derive(Clone, Copy)]
    enum Wants {
        Exactly(BlockId),
        /// A rack cell of this shape, whatever hangs on it.
        RackShape(BlockId),
    }
    let partners: Vec<((i32, i32, i32), Wants)> = if primitive_shared::lean_to::is_lean_to(removed) {
        primitive_shared::lean_to::partners(at, removed).into_iter().map(|(cell, shape)| (cell, Wants::Exactly(shape))).collect()
    } else if primitive_shared::rack::is_rack(removed) {
        primitive_shared::types::rack_partners(at, removed).into_iter().map(|(cell, shape)| (cell, Wants::RackShape(shape))).collect()
    } else {
        primitive_shared::types::bed_partner(at, removed)
            .or_else(|| primitive_shared::types::plant_partner(at, removed))
            .or_else(|| primitive_shared::wildfire::standing_torch_partner(at, removed))
            .or_else(|| primitive_shared::types::door_partner(at, removed))
            .map(|(cell, expected)| (cell, Wants::Exactly(expected)))
            .into_iter()
            .collect()
    };
    let ours = |wants: Wants, there: BlockId| match wants {
        Wants::RackShape(shape) => primitive_shared::types::rack_shape(there) == shape,
        // A standing torch's top is its pole's whether it is burning or
        // burnt out, so the match there is by what the top is, not by the
        // one id `standing_torch_partner` writes on placement.
        Wants::Exactly(expected) => {
            there == expected
                || (primitive_shared::wildfire::is_standing_torch_top(expected)
                    && primitive_shared::wildfire::is_standing_torch_top(there))
        }
    };
    partners
        .into_iter()
        .filter_map(|(cell, wants)| {
            let there = ctx.world.cached_block(cell.0, cell.1, cell.2)?;
            Some((cell, there, ours(wants, there)))
        })
        .collect()
}

/// What follows a thing's other cells being taken (`structure_rest`): every
/// client told, the falling blocks and the mechanics woken at each of the
/// thing's own. The cells that were only compared are not told anything.
pub(crate) fn rest_taken(ctx: &Arc<Context>, cells: &[((i32, i32, i32), primitive_shared::types::BlockId, bool)]) {
    for &(cell, _, ours) in cells {
        if !ours {
            continue;
        }
        broadcast_block(ctx, cell, primitive_shared::types::BLOCK_AIR);
        {
            let mut sim = ctx.falling.lock().unwrap_or_else(|e| e.into_inner());
            sim.on_block_changed(cell.0, cell.1, cell.2);
        }
        notify_mechanics(ctx, cell.0, cell.1, cell.2);
    }
}

/// Tells a client whether it is asleep, if that has changed since last
/// time. The same on-change contract `send_body` has, and for the same
/// reason: this is a state, not an event.
///
/// **Eyes closed, not in bed** (`asleep_since`, not `sleeping_in`): the
/// client lifts its dark screen on the change, and a player the morning
/// woke is still lying in the bed.
pub(crate) fn send_asleep(handle: &Arc<players::PlayerHandle>) {
    let asleep = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let asleep = state.asleep_since.is_some();
        if state.asleep_reported == asleep {
            return;
        }
        state.asleep_reported = asleep;
        asleep
    };
    handle.send(ServerMessage::Asleep { asleep });
}

/// How recently a blow counts as "something is hurting you", in seconds.
///
/// Ten. Long enough that a player cannot lie down between a boar's
/// charges, short enough that a fall on the way home does not cost them
/// the night.
pub(crate) const HURT_RECENTLY_SECS: f32 = 10.0;

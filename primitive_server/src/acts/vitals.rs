//! A player's body as the server keeps it and tells it: blows, arrows and
//! healing, the meters, going down and being helped up, a fight between
//! players, respawning beside nobody, and what the world does to a body --
//! nettles, bees, a snake, a kick, the coils of something holding on.
//!
//! Everything that changes a body sends it in the same breath
//! (`send_body`, `send_health`, `send_injuries`), because a meter the
//! server moved and did not say it moved is a client that predicts a
//! player alive who is lying on the ground.

use crate::*;
use primitive_shared::wrap::Row;

/// A blow landing on somebody, with what they are wearing taken off it.
///
/// **Every hit from another body goes through here**, and that is the
/// whole of what makes armour armour: there is no second path where a
/// boar's tusk or a bronze knife reaches `Vitals::hurt` directly, so
/// there is nowhere for a damage source to be added that quietly ignores
/// a cuirass.
///
/// What does *not* come through here is deliberate and is the other half
/// of the design. Drowning, starving, thirst and exposure are not blows:
/// a helmet does not help you breathe, and a coat that stopped
/// hypothermia by "absorbing" it would be doing the same job twice --
/// insulation is already in the temperature maths (`body::felt_ambient`)
/// and counting it again here would make a full leather set immune to
/// the cold rather than slow to feel it. Falls are the third exception,
/// and armour makes those *worse* rather than better, through the weight
/// it adds to the load the fall is judged against.
///
/// The set is charged one point of wear per blow it actually stopped
/// something of. A blow that gets through untouched -- because nothing
/// is worn -- costs nothing, which is what keeps a naked player's
/// equipment screen from filling up with wear on garments they do not
/// have.
///
/// **And every blow says what it was.** `blow` is what the hit leaves on
/// the body -- a cut, a bruise, a break (see `injury::Blow`) -- and it is a
/// parameter rather than something worked out here for the reason the
/// armour is applied here: this is the one door every blow comes through,
/// so a damage source added later cannot forget to leave a wound, and it
/// cannot leave one the armour did not see first. What the wound is sized
/// by is what got *through*, so a tunic turns a bite into a scratch.
pub(crate) fn strike_player(
    ctx: &Arc<Context>,
    victim: &Arc<players::PlayerHandle>,
    damage: f32,
    cause: &str,
    blow: primitive_shared::injury::Blow,
) -> survival::Outcome {
    strike_player_aimed(ctx, victim, damage, cause, blow, logic::fight::Aimed::default()).outcome
}

/// One arrow as a scenario sees it: where its point is, which way it is
/// going, and whether it has stopped. See `Server::arrows`.
pub type ArrowSeen = ((f64, f64, f64), [f32; 3], bool);

/// What `strike_player_aimed` did, beyond the health.
#[derive(Debug, Clone)]
pub(crate) struct Landing {
    pub outcome: survival::Outcome,
    /// The shield took it.
    pub blocked: bool,
}

/// `strike_player`, knowing where the blow came from and, for an aimed
/// one, where it lands (`logic::fight::Aimed`).
///
/// **The one door is still one door.** Every blow on a player comes in
/// here, the unaimed ones through `strike_player`, and the order of what
/// happens to it is the same for all of them:
///
/// 1. **The shield**, if it is up and the blow came from in front of it
///    (`fight::shield_takes`): it turns its share, and what is left lands
///    on the shield arm as a bruise. A club or a blow heavier than the
///    shield knocks the arm aside; a boar knocks its holder down.
/// 2. **Where it lands**: the part it was aimed at, or a roll by the blow's
///    reach (`Vitals::roll_part`) -- an animal's teeth go where they go. An
///    aimed blow is worth what its part is worth (`combat::on_part`); a
///    rolled one is an animal's, whose damage is already the average over
///    where it lands, and is not weighted twice.
/// 3. **The armour on that part, and only that part**
///    (`Equipment::protection_on`): a cap turns a blow on the head and
///    nothing on the shins. Only the pieces there wear.
/// 4. **What it does to the next seconds**: a head struck hard is dazed
///    (`combat::DAZED_SECONDS`); a weapon arm struck hard drops what it holds
///    (`combat::DISARMS_FROM`); any blow that gets through interrupts a
///    wind-up (`fight::Fighter::lands`) and spoils a draw.
///
/// The mod hook is asked with the number that will actually land, after
/// the shield and the armour, for the reason it always was.
pub(crate) fn strike_player_aimed(
    ctx: &Arc<Context>,
    victim: &Arc<players::PlayerHandle>,
    damage: f32,
    cause: &str,
    blow: primitive_shared::injury::Blow,
    aimed: logic::fight::Aimed,
) -> Landing {
    use primitive_shared::combat;
    use primitive_shared::injury::Part;
    let unchanged = Landing { outcome: survival::Outcome::Unchanged, blocked: false };
    let now = Instant::now();
    // **The plan, read under the lock and changed nothing.** A mod deciding
    // whether somebody may be hurt needs to see what it would cost after the
    // shield and the armour; everything is worked out first and applied
    // after the hook says yes.
    let (part, blocked, before_armour, through) = {
        let mut state = victim.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.vitals.is_dead() {
            return unchanged;
        }
        let guarding = if state.fight.is_guarding() { logic::fight::shield_in_belt(&state.inventory) } else { None };
        let blocked = logic::fight::shield_takes(guarding, state.position, state.yaw, &aimed, damage);
        let part = match (blocked, aimed.part) {
            (Some(_), _) => Part::LeftArm,
            (None, Some(part)) => part,
            (None, None) => state.vitals.roll_part(blow),
        };
        let before_armour = match (blocked, aimed.part) {
            (Some(taken), _) => taken.through,
            (None, Some(part)) => combat::on_part(part, damage),
            (None, None) => damage,
        };
        let protection = state.equipment.protection_on(part);
        let through = primitive_shared::equipment::through_protection(protection, before_armour);
        (part, blocked, before_armour, through)
    };
    if !player_hurt(ctx, victim.id, through, cause) {
        return unchanged;
    }

    let (mut dazed, mut guard_down, mut shove) = (0.0f32, 0.0f32, [0.0f32; 3]);
    let (outcome, broke, bled, shield_wear, disarm, at) = {
        let mut state = victim.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.vitals.is_dead() {
            return unchanged;
        }
        let stopped = before_armour - through > 1e-4;
        let broke = if stopped {
            let worn_out = state.equipment.take_a_blow_on(part);
            if !worn_out.is_empty() {
                state.equipment_dirty = true;
            }
            worn_out
                .into_iter()
                .filter(|(_, wear)| matches!(wear, primitive_shared::inventory::Wear::Broke))
                .map(|(slot, _)| slot)
                .collect::<Vec<_>>()
        } else {
            Vec::new()
        };
        // **The shield wears a point for every blow it turns**, as a bow does
        // a shot and a spear a thrust: `durability` is how many blows it has
        // in it.
        let shield_wear = blocked.map(|taken| {
            let wear = state.inventory.wear_tool(taken.slot);
            state.inventory_dirty |= !matches!(wear, primitive_shared::inventory::Wear::None);
            wear
        });
        // The wound before the damage, so a blow that kills still leaves
        // one -- the order of cause and effect should not depend on who
        // survived it. What a shield let through is a knock on the arm
        // behind it: a bruise, whatever the edge was.
        let wound = if blocked.is_some() { primitive_shared::injury::Blow::Blunt } else { blow };
        state.vitals.take_blow_on(wound, through, part);
        let mut disarm = None;
        match blocked {
            Some(taken) => {
                if taken.knocked {
                    state.fight.knock_guard(now, primitive_shared::arms::KNOCKED_SECONDS);
                    guard_down = primitive_shared::arms::KNOCKED_SECONDS;
                }
                if let Some(v) = taken.shove {
                    state.fight.daze(now, logic::fight::BOAR_DAZE);
                    dazed = logic::fight::BOAR_DAZE;
                    shove = [v.0, v.1, v.2];
                }
            }
            None if through > 0.0 => {
                state.fight.hurt(now);
                // **Thrown back by it**, away from whoever struck: see
                // `combat::KNOCKBACK`. The struck client puts it on its own
                // velocity (`ServerMessage::Struck::shove`).
                if let Some(v) = logic::fight::knock_back(state.position, &aimed) {
                    shove = v;
                }
                if part == Part::Head && through >= combat::DAZES_FROM {
                    state.fight.daze(now, combat::DAZED_SECONDS);
                    dazed = combat::DAZED_SECONDS;
                }
                // **The weapon hand is the right one**, and only an aimed
                // blow reaches for it: a wolf's bite on the forearm is a
                // bite, and a player losing their spear to one would be a
                // player losing it to the dice.
                let holding = state.inventory.block_in(state.selected_slot).is_some();
                if part == Part::RightArm && aimed.part.is_some() && through >= combat::DISARMS_FROM && holding {
                    disarm = Some(state.selected_slot);
                }
            }
            None => {}
        }
        // Whatever throws the body, the anticheat is told what it can
        // carry, so the knock is not corrected as a sprint (`credit_shove`).
        if shove != [0.0; 3] {
            state.anticheat.credit_shove(combat::shove_carries(shove));
        }
        // **Blood for a blow that got through, and only here.** This is the
        // one door every blow comes in by (see above), which makes it the one
        // place a spray can be sent from without a damage-over-time path ever
        // being able to send one. A blow the armour or a shield stopped
        // entirely shows nothing: it did not reach skin.
        let bled = (through > 0.0 && blocked.is_none())
            .then(|| (chest_of(primitive_shared::geometry::narrow(state.position), lying_down(&state)), blow.drops()));
        (state.vitals.hurt(through, cause), broke, bled, shield_wear, disarm, state.position)
    };
    // **A blow that would daze knocks the knife off a hide** (`scraping::
    // INTERRUPTS_FROM`): the work stops where it is. Here, at the one door,
    // so no damage source can reach a player at a frame without being asked.
    if through >= primitive_shared::scraping::INTERRUPTS_FROM {
        interrupt_work(victim);
    }
    // With the victim's lock let go: telling everybody near takes each of
    // their locks in turn, the victim's among them.
    if let Some((at, drops)) = bled {
        broadcast_blood(ctx, primitive_shared::geometry::wide(at), drops);
    }
    for slot in broke {
        use primitive_shared::equipment::Slot;
        use primitive_shared::notice::Notice;
        victim.send(ServerMessage::Notice {
            what: match slot {
                Slot::Head => Notice::HeadArmourFell,
                Slot::Chest => Notice::ChestArmourFell,
                Slot::Legs => Notice::LegsArmourFell,
                Slot::Feet => Notice::FeetArmourFell,
                Slot::Back => Notice::BackArmourFell,
                // Nothing worn on the hands or the shoulders has a life
                // (`blocks`: mittens and cloaks stop no blow and are never
                // charged for one), so neither can break; the nearest
                // words, rather than a notice of their own nobody reads.
                Slot::Hands | Slot::Shoulders => Notice::ChestArmourFell,
            },
        });
    }
    match shield_wear {
        Some(primitive_shared::inventory::Wear::Broke) => {
            send_inventory(victim);
            victim.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::ToolBroke });
        }
        Some(primitive_shared::inventory::Wear::Worn) => send_inventory(victim),
        _ => {}
    }
    victim.send(ServerMessage::Struck {
        part: part.index() as u8,
        blocked: blocked.is_some(),
        dazed,
        guard_down,
        shove,
        disarmed: disarm.is_some(),
    });
    logic::fight::broadcast_near(
        ctx,
        at,
        ServerMessage::Flinch { player: Some(victim.id), entity: None, part: part.index() as u8, blocked: blocked.is_some() },
    );
    // **Knocked out of the hand, onto the ground at the feet**: the drop a
    // player makes with their own key, so it is theirs to pick up and every
    // mod that watches drops sees it.
    if let Some(slot) = disarm {
        drop_from_slot(ctx, victim, slot, true);
    }
    // The worn set changed, so the client has to be told: it draws the
    // equipment screen from this and works out its own speed from it.
    send_equipment(victim);
    // ...and the weight, because a piece that broke is a piece nobody is
    // carrying any more -- and weight is what a fall costs.
    refresh_carried_weight(victim);
    Landing { outcome, blocked: blocked.is_some() }
}

/// Puts health back and says so.
///
/// **One path, so `Event::PlayerHealed` fires for both kinds of heal.**
/// Health comes back two ways -- a mod handing it over and the body's
/// own regeneration -- and an event that fired for one of them would be
/// an event a mod could not build a rule on. See the note on the event
/// for why it is not cancellable.
///
/// **In every build now, and it was behind the `mods` feature**, on the
/// argument that nothing but a mod hands a player health outright and a
/// helper nobody calls is one the dead-code pass is right about. The
/// owner's rules (`game::Player::heal`) are in every build, the phone's
/// included, and they hand it out -- through this, so a rule's heal is
/// the mods' `PlayerHealed` too and never raises a corpse.
pub(crate) fn heal_player(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    amount: f32,
) -> survival::Outcome {
    if !amount.is_finite() || amount <= 0.0 {
        return survival::Outcome::Unchanged;
    }
    let gained = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        // **A corpse is not healed.** `set_health` is the loading path and
        // clears `dead` as it writes -- rightly, for a profile coming in
        // off disk -- so a heal that went through it on a dead player
        // raised them where they fell: alive at the death site with the
        // death screen still up, the pack already on the ground, and the
        // respawn button refused because the server no longer thought
        // they were dead. A mod healing everyone nearby every tick did
        // that to every death in range. Coming back is `respawn_player`.
        if state.vitals.is_dead() {
            return survival::Outcome::Unchanged;
        }
        let before = state.vitals.health();
        state
            .vitals
            .set_health((before + amount).min(survival::MAX_HEALTH));
        state.vitals.health() - before
    };
    if gained <= 0.0 {
        return survival::Outcome::Unchanged;
    }
    player_healed(ctx, handle.id, gained);
    survival::Outcome::Changed
}

/// Tells a player what their health is now, and handles the case where
/// the answer is "none".
///
/// Health is only ever pushed from here, so the "did it change enough to
/// be worth a message" decision lives in exactly one place.
pub(crate) fn report_vitals(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    outcome: survival::Outcome,
) {
    match outcome {
        survival::Outcome::Unchanged => {}
        survival::Outcome::Changed => send_health(handle),
        survival::Outcome::Died { cause } => {
            send_health(handle);
            // A corpse is not standing at a chest. Closed here rather
            // than left for the next gesture to refuse, so the screen
            // does not sit open behind the death screen.
            let was_at_chest = {
                let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                let was_at_chest = state.open_chest.take();
                // ...and a corpse is not sitting in a chair. The seat used
                // to be let go of only at the respawn, so for as long as the
                // death screen stood the body was drawn seated on every
                // other screen and the chair refused the next player who
                // tried it ("somebody is already sitting there").
                state.sitting_on = None;
                was_at_chest
            };
            handle.send(ServerMessage::ChestClosed);
            // A mod told the chest was opened is told it was shut, or the
            // corpse stands at that chest in its books for ever.
            // ...and the lid comes down, or a chest stands open over a body.
            if let Some(at) = was_at_chest {
                container_closed(ctx, handle.id, at);
                tell_chest_lid(ctx, at);
            }
            // Before `Died`, and that ordering is the whole of what the
            // client sees: the pack is already in the world by the time
            // the death screen goes up, so the empty inventory that
            // arrives with it is the truth rather than a state the
            // client has to be corrected out of a moment later.
            leave_corpse(ctx, handle);
            handle.send(ServerMessage::Died {
                cause: cause.clone(),
            });
            if ctx.options.logging {
                say!(ctx.admin.log, "[survival] {} {cause}", handle.username);
            }
            // Everyone hears about it. Deaths are the most interesting
            // thing that happens on a small server. **As a code, not as
            // English** (`notice::Said::death`): this was the last line
            // of the server's own voice that reached the chat untranslated.
            ctx.registry.broadcast(ServerMessage::Said {
                said: primitive_shared::notice::Said::death(&handle.username, &cause),
                to_log: true,
            });
            fire_plugin_hook(
                ctx,
                "on_death",
                vec![
                    plugins::Value::Int(handle.id as i64),
                    plugins::Value::Text(cause),
                ],
                None,
            );
        }
    }
}

/// Pushes the inventory to its owner, if it has changed.
///
/// A snapshot rather than a delta: forty slots is under half a kilobyte,
/// and a snapshot cannot drift out of step with the server the way a
/// stream of deltas can after one dropped message.
pub(crate) fn send_inventory(handle: &Arc<players::PlayerHandle>) {
    // **What was held is noted here, because this is the one door.** A
    // pick-up, a craft, a chest emptied into the pack, a mod's gift: every
    // change to a pack leaves the server through this function, so a
    // kind noted here is a kind noted whatever put it there -- and a
    // hook in each of those paths would be a recipe book with a hole
    // wherever somebody added a path and forgot. See `discovery`.
    let (inventory, learned) = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        if !state.inventory_dirty {
            return;
        }
        state.inventory_dirty = false;
        let inventory = state.inventory.clone();
        let learned = state
            .discovered
            .note_inventory(&inventory)
            .then(|| state.discovered.kinds().to_vec());
        (inventory, learned)
    };
    // **A snapshot the queue refused is still owed.** The flag was taken
    // down above, under the lock, and a send refused by a full queue
    // (`PlayerHandle::send`) used to leave it down: the client went on
    // drawing the pack it had, and nothing ever told it otherwise until the
    // pack happened to change again. That was a block of earth in the hand
    // that the server had already spent -- set down once, the snapshot
    // saying so lost behind a queue full of chunks, and the second try
    // answered "you are not carrying that" about a block the bar still
    // showed. Put back up, the tick sends it again (`resend_owed`) as soon
    // as there is room.
    if !handle.send(ServerMessage::InventoryState { inventory }) {
        handle.state.lock().unwrap_or_else(|e| e.into_inner()).inventory_dirty = true;
    }
    if let Some(kinds) = learned {
        handle.send(ServerMessage::Discovered { kinds });
    }
}

/// Tells a player everything they have held. On join; after that
/// `send_inventory` sends it whenever it grows.
pub(crate) fn send_discovered(handle: &Arc<players::PlayerHandle>) {
    let kinds = {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        state.discovered.kinds().to_vec()
    };
    handle.send(ServerMessage::Discovered { kinds });
}

/// Tells a player how warm they are and how much water they have left.
pub(crate) fn send_body(handle: &Arc<players::PlayerHandle>) {
    let (temperature_c, comfort, hydration, fatigue, recovery, wetness, grime, diet_groups) = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let temperature_c = state.vitals.temperature();
        let hydration = state.vitals.hydration_fraction();
        // The tiredness the body *feels* (`Vitals::felt_fatigue`): a body
        // weak from thirst walks and reads as worn out, and the client
        // predicts the pace from this number.
        state.body_reported = (temperature_c, hydration, state.vitals.felt_fatigue());
        state.recovery_reported = state.vitals.recovery();
        (
            temperature_c,
            state.vitals.comfort(),
            hydration,
            state.vitals.felt_fatigue(),
            state.vitals.recovery(),
            // **Read on this message's gate, not on one of their own.**
            // Wetness, grime and the diet count are read by the pack
            // screen's health page and by nothing that has to be exact:
            // a number a tenth of a second stale on a page the player
            // opened deliberately is invisible, and three more gates
            // would be three more reasons to send a packet.
            state.vitals.wetness(),
            state.vitals.grime(),
            state.vitals.diet_groups().min(u8::MAX as usize) as u8,
        )
    };
    handle.send(ServerMessage::Body {
        temperature_c,
        comfort,
        hydration,
        fatigue,
        recovery,
        wetness,
        grime,
        diet_groups,
    });
}

/// Tells a player what is wrong with them, if it has changed enough to
/// draw since they were last told. See `Injuries::worth_reporting`.
///
/// Called every tick and almost always free: the comparison is two
/// hundred-byte values side by side, and it is what stands between a
/// bleeding player and a packet a tick.
pub(crate) fn send_injuries(handle: &Arc<players::PlayerHandle>) {
    let injuries = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        if !state.vitals.needs_injury_report(&state.injuries_reported) {
            return;
        }
        let now = *state.vitals.injuries();
        state.injuries_reported = now;
        now
    };
    handle.send(ServerMessage::Injuries { injuries });
}

/// Tells a player they are on the ground, or up off it, when that changed
/// -- or when something took time off the clock. See
/// `ServerMessage::Downed` for why the clock itself is not sent.
pub(crate) fn send_downed(handle: &Arc<players::PlayerHandle>) {
    let down = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        if !state.vitals.take_downed_report() {
            return;
        }
        state.vitals.downed()
    };
    handle.send(ServerMessage::Downed { down });
}

/// One tick of a downed body, from the tick loop: its clock, and getting
/// it off whatever it was on when it went down.
///
/// **A body that gives out comes off whatever it was on.** Getting into a
/// bed, onto a seat, a horse or the oars is refused from the ground
/// (`use_block`, `barred_while_downed`) -- and so is every way *off* them:
/// `StandUp`, `Dismount`, `Rein`, `Row`. A rider downed by a bite was
/// therefore carried on by a horse nobody could steer or leave, a rower sat
/// pinned at the oars (a rower's transforms are dropped) and could not crawl
/// to anything, and a sleeper the night starved woke in a bed they could not
/// get out of -- until the clock ran out on every one of them. Here, once a
/// tick, rather than at each of the twenty places health is taken: a tick
/// late is a twentieth of a second on the saddle.
pub(crate) fn step_downed_body(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>, dt: f32) {
    let (outcome, perched) = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let outcome = state.vitals.step_downed(dt);
        let perched = state.vitals.is_downed()
            && (state.sleeping_in.is_some()
                || state.sitting_on.is_some()
                || state.rowing.is_some()
                || state.riding.is_some());
        (outcome, perched)
    };
    if perched {
        stand_up(ctx, handle, None);
    }
    report_vitals(ctx, handle, outcome);
    send_downed(handle);
}

/// A downed player lets go: dead now, down the ordinary path, with the
/// words of whatever put them on the ground. The respawn key while down,
/// and a connection closing on a body that is down (see the field note on
/// `survival::Vitals::downed` for why leaving is dying). Nothing for
/// anybody who is not down.
pub(crate) fn give_up(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>) {
    let outcome = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        state.vitals.give_up()
    };
    report_vitals(ctx, handle, outcome);
    send_downed(handle);
}

/// **Another player's hands on a downed body**: `ClientMessage::HelpUp`.
///
/// What the helper is holding has to be what the body is waiting for
/// (`downed::Rescue::can_be_helped`): a dressing on a bite, a splint on a
/// fall, something to eat for the starving and a jug for the parched or
/// the sick. It is spent from the *helper's* pack and done to the *downed*
/// body through the same `Vitals` calls the body would have made itself --
/// `treat`, `eat`, `drink_water` -- so a mouthful given is billed and
/// credited exactly as a mouthful taken, and the raise comes on the downed
/// player's next tick through `step_downed`, the one door every rescue uses.
///
/// Rejected: **helping up with an empty hand.** It would make a second
/// player a free rescue from anything, and the table in `downed` is a
/// table of *what saves you*; a friend is somebody who brought it, not a
/// substitute for it. The states -- warmth, cool, clean air -- cannot be
/// handed over at all, and nothing carries a player to them; a friend can
/// still build the fire where the body lies, which is the same rescue
/// arrived at by the world.
///
/// **Three locks, never two at once**, as `melee_attack` takes them: two
/// players helping each other on two connection tasks would otherwise be a
/// deadlock. The item is taken out first and put back if the body turns
/// out not to want it after all (dead in between, or raised by somebody
/// else), so nothing is spent on nothing.
pub(crate) fn help_up(ctx: &Arc<Context>, helper: &Arc<players::PlayerHandle>, target: PlayerId) {
    use primitive_shared::downed::Rescue;
    use primitive_shared::injury::{Part, Treatment};
    if target == helper.id {
        return;
    }
    let Some(downed) = ctx.registry.get(target) else {
        return;
    };
    let (from, slot, held) = {
        let state = helper.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.vitals.is_dead() || state.vitals.is_downed() {
            return;
        }
        (state.position, state.selected_slot, state.inventory.block_in(state.selected_slot))
    };
    let Some(held) = held else {
        return;
    };
    let rescue = {
        let state = downed.state.lock().unwrap_or_else(|e| e.into_inner());
        if !primitive_shared::combat::within_reach(from, state.position, None) {
            return;
        }
        match state.vitals.downed() {
            Some(down) => down.rescue(),
            None => return,
        }
    };
    // What the hand holds, as the rescue it is. A food that comes in a bowl
    // is the downed player's own to eat: handing somebody stew leaves the
    // question of whose pack the bowl goes back into, and the answer
    // "nobody's" is a bowl that stopped existing.
    let fits = match rescue {
        Rescue::Dressing | Rescue::Splint => Treatment::of(held).is_some_and(|t| rescue.by_treatment(t)),
        Rescue::Food => {
            primitive_shared::food::is_food(held) && primitive_shared::food::served_in(held).is_none()
        }
        Rescue::Water => primitive_shared::types::emptied_vessel(held).is_some(),
        Rescue::Warmth | Rescue::Cooling | Rescue::Air => false,
    };
    if !fits {
        return;
    }
    // Out of the helper's hand...
    {
        let mut state = helper.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.inventory.block_in(slot) != Some(held) {
            return;
        }
        // Room for the empty jug before the full one goes, on
        // `drink_from_slot`'s rule: the last one in a slot leaves its own
        // room, and anything else has to find some.
        if let Some(empty) = primitive_shared::types::emptied_vessel(held) {
            if state.inventory.count_in(slot) > 1 && !state.inventory.has_room_for(empty, 1) {
                return;
            }
        }
        if state.inventory.take_from(slot, 1) == 0 {
            return;
        }
        state.inventory_dirty = true;
    }
    // ...onto the body...
    let done = {
        let mut state = downed.state.lock().unwrap_or_else(|e| e.into_inner());
        state.vitals.is_downed()
            && match rescue {
                Rescue::Dressing | Rescue::Splint => state.vitals.treat(Part::Torso, held).is_ok(),
                Rescue::Food => !matches!(state.vitals.eat(held), survival::Outcome::Unchanged),
                Rescue::Water => state.vitals.drink_water(
                    primitive_shared::types::vessel_water(held),
                    primitive_shared::body::JUG_HYDRATION,
                ),
                Rescue::Warmth | Rescue::Cooling | Rescue::Air => false,
            }
    };
    // ...and what comes back, or the thing itself if it was not wanted.
    {
        let mut state = helper.state.lock().unwrap_or_else(|e| e.into_inner());
        let back = if done { primitive_shared::types::emptied_vessel(held) } else { Some(held) };
        if let Some(back) = back {
            // Room was made for it above: the thing itself goes back where it
            // came from, and the jug's room was asked for before it was taken.
            let left = state.inventory.add(back, 1);
            debug_assert_eq!(left, 0, "what the helper held had nowhere to go back to");
            state.inventory_dirty = true;
        }
    }
    send_inventory(helper);
    refresh_carried_weight(helper);
    if done {
        send_injuries(&downed);
        send_nourishment(&downed);
        send_body(&downed);
        if ctx.options.logging {
            say!(ctx.admin.log, "[survival] {} helps {} up", helper.username, downed.username);
        }
    }
}

/// Puts what is in a slot of the pack on a part of the body.
///
/// **Read, judged and spent under one lock**, so the bandage that is
/// checked is the bandage that is taken: a pack snapshot changing between
/// "is this a bandage" and "take one" would be a player dressing a wound
/// with a stone. A refusal keeps the item and says why, in words -- a
/// silent nothing on the mannequin reads as the drop having missed, and
/// the player tries again with the same bandage on the same clean leg.
pub(crate) fn treat_from_slot(handle: &Arc<players::PlayerHandle>, slot: usize, part: usize) {
    use primitive_shared::injury::{Part, Refusal, Treatment};
    let Some(part) = Part::from_index(part) else {
        return;
    };
    let verdict = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let Some(block) = state.inventory.block_in(slot) else {
            return;
        };
        match state.vitals.treat(part, block) {
            Ok(kind) => {
                state.inventory.take_from(slot, 1);
                state.inventory_dirty = true;
                Ok(kind)
            }
            Err(refusal) => Err((refusal, Treatment::of(block))),
        }
    };
    match verdict {
        Ok(_) => {
            send_inventory(handle);
            send_injuries(handle);
            // A bandage weighs next to nothing, and the load is still the
            // load a fall is judged against.
            refresh_carried_weight(handle);
        }
        Err((Refusal::NotATreatment, _)) | Err((_, None)) => {}
        // The part and the dressing are not named: the player has just
        // chosen both, and naming them was English the client could not
        // put into their language.
        Err((Refusal::NothingItHelps, Some(_))) => {
            handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::NothingItWouldHelp });
        }
    }
}

/// Tells the client how full it is, and notes that it has been told.
pub(crate) fn send_nourishment(handle: &Arc<players::PlayerHandle>) {
    let fraction = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        state.vitals.mark_food_reported();
        state.vitals.nourishment_fraction()
    };
    handle.send(ServerMessage::Nourishment { fraction });
}

/// Recomputes what a player is carrying, which is what a fall costs and
/// whether they can move at all.
///
/// **The armour is in it**, as it is in the client's pace: worn iron is
/// carried iron. Counted on one side only, a player in full mail with a
/// hundred kilos in the pack was walked by the client and held by the
/// server -- a rubber band nobody could explain.
///
/// **Crossing the line is said** (`Notice::TooHeavyToMove`): a player who
/// picks up one stone too many stops dead, and without a word that reads as
/// the game freezing rather than as a load. Said on the way over only, not
/// every time the pack is weighed while it stays over.
pub(crate) fn refresh_carried_weight(handle: &Arc<players::PlayerHandle>) {
    use primitive_shared::load::{burden, Burden};
    let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
    let before = burden(state.vitals.carried_weight());
    let kilograms = state.inventory.total_weight() + state.equipment.weight();
    state.vitals.set_carried_weight(kilograms);
    let after = burden(state.vitals.carried_weight());
    state.anticheat.set_rooted(after == Burden::Immovable);
    drop(state);
    if after == Burden::Immovable && before != Burden::Immovable {
        handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::TooHeavyToMove });
    }
}

pub(crate) fn send_health(handle: &Arc<players::PlayerHandle>) {
    let current = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        state.vitals.mark_reported();
        state.vitals.health()
    };
    handle.send(ServerMessage::Health {
        current,
        max: survival::MAX_HEALTH,
    });
}

/// One player swinging at another.
///
/// Everything the client said is the *target*, and even that is only a
/// name: the distance is measured between the server's own copies of the
/// two positions, the damage figure is the server's, and the rate is
/// limited here rather than by the client's restraint. A client that
/// strips out its own cooldown, aims at someone across the map, or
/// swings while dead is asking a question this already has the answer
/// to.
///
/// Silence is the response to every refusal. A hit that did not land
/// looks exactly like a miss from the attacker's side, and telling them
/// which of the several reasons applied is telling a cheat client what
/// to fix.
pub(crate) fn melee_attack(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    target: PlayerId,
    aim: Option<[f32; 3]>,
) {
    use primitive_shared::combat;

    if target == handle.id {
        return; // nobody punches themselves
    }
    let Some(victim) = ctx.registry.get(target) else {
        return; // they left between the swing and it arriving
    };

    // The attacker's half: alive, and not swinging faster than a person --
    // a person with this in hand and this arm (`combat::swing_seconds_hurt`).
    let (from, held, strength) = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.vitals.is_dead() {
            return;
        }
        let now = std::time::Instant::now();
        let held = state.inventory.block_in(state.selected_slot);
        let arm = state.vitals.arm_hurt();
        let ready = state.last_swing.is_none_or(|last| {
            now.saturating_duration_since(last).as_secs_f32()
                >= combat::swing_seconds_hurt(held, arm) - combat::COOLDOWN_SLACK_SECS
        });
        if !ready {
            return;
        }
        state.last_swing = Some(now);
        // A wind-up the client announced has set the figure swinging already
        // (`fight::wind_up`); asked before `lands`, which takes it.
        let shown = state.fight.winding(now, held);
        // Struck while winding up, or dazed: the swing is spent and lands
        // nothing. See `fight::Fighter::lands`.
        if state.fight.lands(now, held).is_err() {
            return;
        }
        // Seen by everybody near, hit or miss: the arm moved either way.
        if !shown {
            state.gesture.made(primitive_shared::protocol::Action::Strike);
        }
        // **The blow's breath** (`breath::effort`), spent whether it lands
        // or not, and half the blow without breath for it (`Fighter::exert`).
        let cost = primitive_shared::breath::effort(held);
        let recovery = state.vitals.recovery();
        let tired = state.fight.exert(now, recovery, cost);
        handle.send(ServerMessage::Exerted { spent: cost });
        (state.position, held, state.vitals.strength_factor() * tired)
    };

    // The victim's half. Note the lock is taken *after* the attacker's
    // is released: two players punching each other at the same instant
    // on two connection tasks would otherwise be a deadlock, and the
    // only thing needed from the first lock is a position.
    // Reach is judged before anything is taken off the blow, because
    // being out of range is not a hit that was stopped -- it is a miss,
    // and a miss must not wear anybody's armour out.
    let eye = (from.0, from.1 + f64::from(primitive_shared::geometry::EYE_HEIGHT), from.2);
    let part = {
        let state = victim.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.vitals.is_dead() || !combat::within_reach(from, state.position, held) {
            return;
        }
        // **Where it lands is the server's**: the look the client sent, cast
        // from the server's own copy of the striker's eye at its own copy of
        // the victim (`hit`). No look is a blow that lands where a roll puts
        // it, as every blow did before there was a look to send.
        aim.map(|aim| primitive_shared::hit::person_part_along(eye, (aim[0], aim[1], aim[2]), state.position, state.yaw))
    };
    // **The owner's rules, last, with the reach already judged** -- a rule
    // is asked about a blow that would land, not about a swing at the air.
    // Said, unlike the refusals above: their silence keeps a cheat from
    // learning which check it failed, and a rule's refusal is a rule of the
    // server's that an honest player has to be able to read.
    if let Some(why) = game::rules::may_strike_player(ctx, handle, target) {
        game::rules::tell_refused(handle, &why);
        return;
    }
    let landing = strike_player_aimed(
        ctx,
        &victim,
        // **What is in the hand decides the weight** (`combat::person_damage`),
        // and a broken arm swings at half, at a person as at a boar.
        combat::person_damage(held) * strength,
        &format!("was struck down by {}", handle.username),
        blow_of(held),
        logic::fight::Aimed {
            part,
            held,
            heavy: held.is_some_and(primitive_shared::arms::is_club),
            knocks: combat::KNOCKBACK,
            ..logic::fight::Aimed::from(eye)
        },
    );
    // **Fly agaric on the point works on a person too**, through the body's
    // own sickness (`Vitals::envenom`) -- the same paste, the same thrust
    // that spends it, and a shield that turned the thrust kept it off.
    let poisoned = held.is_some_and(primitive_shared::types::is_poisoned);
    if poisoned && !landing.blocked && !matches!(landing.outcome, survival::Outcome::Unchanged) {
        victim.state.lock().unwrap_or_else(|e| e.into_inner()).vitals.envenom(combat::PERSON_POISON_SECONDS);
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        let slot = state.selected_slot;
        if let Some(block) = state.inventory.block_in(slot) {
            let clean = primitive_shared::types::unpoisoned(block);
            if clean != block {
                state.inventory.retype_slot(slot, clean);
                state.inventory_dirty = true;
            }
        }
    }
    report_vitals(ctx, &victim, landing.outcome);
}

/// How close across the ground the server will put somebody down beside
/// somebody already standing there.
///
/// Wider than two bodies (`PLAYER_HALF_WIDTH` twice, 0.6), because the
/// trouble was never only the collider: two new players of one server
/// were both put down on the spawn column, one inside the other, and the
/// second one's eyes were inside the first one's head -- the whole screen
/// was the back of a black cube (`04_mp_player_head_in_face_full.png` of
/// the night check). A neighbour a whole block off is a person you can
/// see; one 0.7 off is still most of the view. Under a block, so that the
/// next column over always counts as clear.
pub(crate) const PERSONAL_SPACE: f64 = 0.9;

/// How far round the wanted place a free column is looked for. The same
/// reach as `World::OUT_OF_THE_TREES`: a step aside, never another spawn.
pub(crate) const ROOM_BESIDE: i32 = 4;

/// How far up or down from the wanted place a column beside it may stand
/// and still count as "beside": a block and a half is a step a player
/// takes without thinking; more is the top of a trunk or the bottom of a
/// gully, which is a different place rather than the one next door.
pub(crate) const STEP_BESIDE: f64 = 1.5;

/// One placement at a time.
///
/// Two players can be in their handshakes at once -- every connection is
/// its own task -- and each reading the registry before the other is in
/// it is exactly the race that puts them in one spot again, just less
/// often. Choosing and *being seen to have chosen* (written into the
/// player's state) happen under this lock, so the second one to get it
/// sees where the first was put.
pub(crate) static PLACING: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// `wanted`, or the nearest column beside it where nobody else in the
/// world is already standing.
///
/// **Two newcomers used to share one body.** Every first visit and every
/// respawn is put at `World::spawn_point`, which is one column, and
/// nothing looked at who was already on it: the second player of a
/// server woke with their eyes in the first one's head and could see
/// nothing but the inside of it until one of them walked off.
///
/// The ring is walked nearest first, a block at a time, and a column
/// counts only if a player stands on it within `STEP_BESIDE` of the
/// wanted height (`World::standing_height` -- the same question the spawn
/// itself is answered by), so the step aside is never up a trunk or down a
/// cliff. Nobody there is the common case and costs one look at each
/// player; a crowd with no room in four blocks keeps the wanted place,
/// which is no worse than it was.
///
/// Rejected: **spreading arrivals at random round the spawn**. It solves
/// the overlap only usually, and two friends who join together land in
/// arbitrarily different places every time. Rejected too: **pushing
/// overlapping players apart in the tick loop**, which is what a physics
/// engine would do -- the first frames of the world would still be the
/// inside of a head, and the client, which is the one that moves its own
/// body, would be corrected sideways the moment it arrived.
pub(crate) fn beside_other_players(
    ctx: &Arc<Context>,
    wanted: (f64, f64, f64),
    me: primitive_shared::protocol::PlayerId,
) -> (f64, f64, f64) {
    let others: Vec<(f64, f64, f64)> = ctx
        .registry
        .handles()
        .into_iter()
        .filter(|other| other.id != me)
        .map(|other| other.state.lock().unwrap_or_else(|e| e.into_inner()).position)
        .collect();
    let taken = |at: (f64, f64, f64)| {
        others.iter().any(|&(x, y, z)| {
            let (dx, dz) = (x - at.0, z - at.2);
            dx * dx + dz * dz < PERSONAL_SPACE * PERSONAL_SPACE
                && (y - at.1).abs() < f64::from(primitive_shared::geometry::PLAYER_HEIGHT)
        })
    };
    if !taken(wanted) {
        return wanted;
    }
    let (gx, gz) = (wanted.0.floor() as i32, wanted.2.floor() as i32);
    for r in 1..=ROOM_BESIDE {
        for i in -r..=r {
            for (x, z) in [(gx + i, gz - r), (gx + i, gz + r), (gx - r, gz + i), (gx + r, gz + i)] {
                let y = f64::from(ctx.world.standing_height(x, z));
                let at = (ctx.world.wrap().wrap(f64::from(x) + 0.5, Row::of_block(z)), y, f64::from(z) + 0.5);
                if (y - wanted.1).abs() <= STEP_BESIDE && !taken(at) {
                    return at;
                }
            }
        }
    }
    wanted
}

/// Moves a player who is already in the registry off anybody they were
/// put down inside, and says where they ended up. See
/// `beside_other_players`; this is its locked half.
pub(crate) fn make_room_for(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    wanted: (f64, f64, f64),
) -> (f64, f64, f64) {
    let _one_at_a_time = PLACING.lock().unwrap_or_else(|e| e.into_inner());
    let placed = beside_other_players(ctx, wanted, handle.id);
    let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
    state.position = placed;
    // The anti-cheat measures the first move from here, not from the
    // spot the player was never really at.
    state.anticheat.reset_to(placed);
    placed
}

/// Puts a dead player back in the world at full health.
pub(crate) fn respawn_player(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>) {
    let spawn = ctx.world.spawn_point();
    let was_at_chest = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        state.vitals.respawn();
        state.position = primitive_shared::geometry::wide(spawn);
        // Whatever they were rummaging in is a long way away now. Its lid
        // is told below, once this lock is let go of (`tell_chest_lid`
        // takes every player's).
        let was_at_chest = state.open_chest.take();
        // ...and so is whatever they were sitting or lying on. Death woke
        // a sleeper already (a blow does), but a seat was only let go of
        // when the next tick noticed the distance, and until then a fresh
        // spawn was resting on a stool across the map.
        state.sleeping_in = None;
        state.asleep_since = None;
        state.sitting_on = None;
        // ...and the fight is over: a shield that was up when the body fell
        // is not up on the one that got up, and the client, which forgets its
        // arms on a respawn, has nothing to lower it with.
        state.fight = logic::fight::Fighter::default();
        // The anti-cheat has to be told, or the jump from the death site
        // to the spawn point looks exactly like the teleport hack it
        // exists to catch.
        state.anticheat.reset_to(primitive_shared::geometry::wide(spawn));
        was_at_chest
    };
    if let Some(at) = was_at_chest {
        tell_chest_lid(ctx, at);
    }
    // ...and not inside whoever is standing on the spawn: two people who
    // died to one wolf get up side by side, not one in the other's head.
    // After the lock above is let go of, because finding room looks at
    // everybody's state.
    let (x, y, z) = make_room_for(ctx, handle, primitive_shared::geometry::wide(spawn));
    handle.send(ServerMessage::Respawned { x, y, z });
    send_health(handle);
}

/// How much health a nettle takes from the hand that pulls it up, out of
/// `survival::MAX_HEALTH`.
///
/// **One, a twentieth**: enough that a player who clears a riverbank of
/// nettles by hand has paid for the cord with a real share of their health,
/// and little enough that pulling one in an emergency is still a choice.
pub(crate) const NETTLE_STING: f32 = 1.0;

/// Stings the player who pulled up a nettle with no knife in hand
/// (`types::nettle_stings`).
///
/// **Never the last of a player's health.** A sting that killed would be a
/// death by gardening, and a death screen for pulling a weed teaches nothing
/// but to distrust the world; at two health or less the nettle is pulled and
/// nothing happens, which a player that low has more pressing things to learn
/// from.
/// A nettle cut with a blade: one strip of bast where the stalk stood, in
/// place of the handful of fibre the drop table gives. Answers whether it
/// did, so the break path knows not to drop the fibre as well.
///
/// One strip for the whole plant -- the other half of a tall nettle goes
/// with it giving nothing (`break_bed_partner`), as it always has.
pub(crate) fn strip_nettle(
    ctx: &Arc<Context>,
    broken: primitive_shared::types::BlockId,
    held: Option<primitive_shared::types::BlockId>,
    at: (i32, i32, i32),
) -> bool {
    if !primitive_shared::types::strips_bast(broken, held) {
        return false;
    }
    ctx.items.lock().unwrap_or_else(|e| e.into_inner()).spawn(
        primitive_shared::types::BLOCK_NETTLE_BAST,
        1,
        (f64::from(at.0) + 0.5, f64::from(at.1) + 0.5, f64::from(at.2) + 0.5),
        (0.0, 0.0, 0.0),
        None,
        Instant::now(),
    );
    true
}

pub(crate) fn sting_from_nettle(
    handle: &Arc<players::PlayerHandle>,
    broken: primitive_shared::types::BlockId,
    held: Option<primitive_shared::types::BlockId>,
) {
    if !primitive_shared::types::nettle_stings(broken, held) {
        return;
    }
    let stung = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.vitals.is_dead() || state.vitals.health() <= NETTLE_STING * 2.0 {
            false
        } else {
            // Named by what did it: a death line, if it ever were one, that
            // blamed nettles for a cactus would be a lie about the desert.
            let how = if primitive_shared::types::block_kind(broken) == primitive_shared::types::BLOCK_CACTUS {
                "was pricked by a prickly pear"
            } else {
                "was stung by nettles"
            };
            !matches!(state.vitals.hurt(NETTLE_STING, how), survival::Outcome::Unchanged)
        }
    };
    if stung {
        send_health(handle);
    }
}

/// Health a raid on a hive never takes a player below, stings and venom
/// together, out of `survival::MAX_HEALTH`.
///
/// **The nettle's floor, for the nettle's reason** (`sting_from_nettle`): a
/// death by honey teaches nothing but to distrust the woods. A player this
/// low is stung for nothing, and still gets the honey.
pub(crate) const BEE_STING_FLOOR: f32 = 2.0;

/// Is anything smoking the hive at `hive`: a lit torch in the hand that took
/// the comb, something burning within `bees::SMOKE_REACH` of it, or a room
/// full of smoke round it?
///
/// **The hand first**, because it is the gesture: a player who has learnt
/// what calms bees walks up with a torch. The fire under the tree is the
/// other way -- slower to set up, and it does not need a hand free. A box of
/// seven by seven, from three under the hive to three over, is a few hundred
/// reads, once per raid.
pub(crate) fn hive_is_smoked(
    ctx: &Arc<Context>,
    hive: (i32, i32, i32),
    held: Option<primitive_shared::types::BlockId>,
) -> bool {
    use primitive_shared::bees::{smokes_bees, SMOKE_REACH};
    if held.is_some_and(primitive_shared::types::is_lit_torch) {
        return true;
    }
    for dy in -SMOKE_REACH..=SMOKE_REACH {
        for dz in -SMOKE_REACH..=SMOKE_REACH {
            for dx in -SMOKE_REACH..=SMOKE_REACH {
                if ctx
                    .world
                    .cached_block(hive.0 + dx, hive.1 + dy, hive.2 + dz)
                    .is_some_and(smokes_bees)
                {
                    return true;
                }
            }
        }
    }
    ctx.wildfire.lock().unwrap_or_else(|e| e.into_inner()).smoke_at(hive) > 0.0
}

/// Stings the player who broke into a wild hive: `bees::stings` of them, for
/// the air at the hive and whether it was smoked (`hive_is_smoked`).
///
/// **Only the raider.** Everybody standing near was weighed, and it makes a
/// friend's raid a thing that happens *to* you, with nothing you did to
/// decide it; the bees go for the hands in the comb.
pub(crate) fn sting_from_bees(
    ctx: &Arc<Context>,
    handle: &Arc<players::PlayerHandle>,
    broken: primitive_shared::types::BlockId,
    at: (i32, i32, i32),
    held: Option<primitive_shared::types::BlockId>,
) {
    if !primitive_shared::bees::is_hive(broken) {
        return;
    }
    let weather = ctx.sky.lock().unwrap_or_else(|e| e.into_inner()).weather();
    let air = water_c_at(ctx, at, weather);
    let count = primitive_shared::bees::stings(broken, hive_is_smoked(ctx, at, held), air);
    if sting_player(handle, count) {
        send_health(handle);
    }
}

/// `count` stings on one player: the health at once, the venom on the
/// illness clock. Says whether anything was taken, for the health message.
///
/// **Held above [`BEE_STING_FLOOR`], venom included.** The stings stop at the
/// floor, and the venom is cut to what the illness clock could take before
/// reaching it -- so no raid ends in a death some seconds later, on the walk
/// away from the tree.
pub(crate) fn sting_player(handle: &Arc<players::PlayerHandle>, count: u8) -> bool {
    use primitive_shared::bees::{STING_HEALTH, VENOM_SECONDS};
    let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
    let mut stung = false;
    for _ in 0..count {
        if state.vitals.is_dead() || state.vitals.health() - STING_HEALTH <= BEE_STING_FLOOR {
            break;
        }
        stung |= !matches!(state.vitals.hurt(STING_HEALTH, "was stung to death by bees"), survival::Outcome::Unchanged);
        // What the illness already owed is counted against the floor first:
        // a player sick from a pond is nearer it than their health says.
        let owed = state.vitals.illness_owed() * primitive_shared::body::SICKNESS_PER_SECOND;
        let room = (state.vitals.health() - BEE_STING_FLOOR - owed).max(0.0);
        let venom = VENOM_SECONDS.min(room / primitive_shared::body::SICKNESS_PER_SECOND);
        state.vitals.envenom(venom);
    }
    stung
}

/// **A snake's venom, in the one it bit**: the species' own length of illness
/// (`Species::venom`) on the clock the bees' stings already use
/// (`survival::Vitals::envenom`) -- felt at once, added to whatever is
/// already there.
///
/// **A boot keeps out most of a sand viper's** (`SHOD_VENOM`): it strikes the
/// foot that comes down on it, from under the sand, and that foot is the one
/// thing on a person that is ever armoured against it. The adder and the
/// cobra strike higher, at whatever is nearest, and a boot is no help.
///
/// Nothing here holds the venom above a floor the way `sting_player` holds
/// the stings: a cobra's bite is meant to be able to kill, and the clock that
/// carries it is slow enough to walk home on and be tended.
pub(crate) fn snake_bite(victim: &Arc<players::PlayerHandle>, species: primitive_shared::animals::Species) {
    let venom = species.venom();
    if venom <= 0.0 {
        return;
    }
    let mut state = victim.state.lock().unwrap_or_else(|e| e.into_inner());
    let shod = state.equipment.shod();
    let venom = if shod && species == primitive_shared::animals::Species::SandViper {
        venom * primitive_shared::animals::SHOD_VENOM
    } else {
        venom
    };
    // Told by its own words if it kills (`Vitals::venom_words`): a cobra's
    // death used to read "drank bad water".
    state.vitals.envenom_by(venom, "died of a snake's venom");
}

/// How far an ostrich's kick throws a person, in blocks: a stride and a half,
/// straight away from the bird -- off their feet and out of the fight, which
/// is what "it knocks you down" comes to in a world where a player is never
/// on the ground.
///
/// **A push and not a fall**: the player is put down where the kick sends
/// them (`teleport`, the server's one way of moving somebody), on a spot they
/// fit, or left where they are if there is none. Rejected: a velocity handed
/// to the client, which is a new message and a new code path in the client's
/// physics for one bird.
pub(crate) const KICK_SHOVE: f32 = 1.5;

pub(crate) fn kicked(ctx: &Arc<Context>, victim: &Arc<players::PlayerHandle>, from: (f32, f32, f32)) {
    let at = {
        let state = victim.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.vitals.is_dead() {
            return;
        }
        state.position
    };
    let (dx, dz) = (at.0 as f32 - from.0, at.2 as f32 - from.2);
    let flat = dx.hypot(dz);
    if flat < 1e-3 {
        return;
    }
    let to = (at.0 as f32 + dx / flat * KICK_SHOVE, at.1 as f32, at.2 as f32 + dz / flat * KICK_SHOVE);
    // Room for a body where it lands: the two cells it would stand in are
    // not solid. A kick into a wall is a kick that stops at the wall.
    let (x, y, z) = (to.0.floor() as i32, to.1.floor() as i32, to.2.floor() as i32);
    let clear = |y: i32| !ctx.world.cached_block(x, y, z).is_none_or(primitive_shared::types::is_collidable);
    if clear(y) && clear(y + 1) {
        teleport(victim, to.0, to.1, to.2, "kicked by an ostrich");
    }
}

/// **Who a python has hold of is held.** Each tick the pythons say who and
/// where (`Animals::take_holds`), and the one held is told so
/// (`ServerMessage::Held`): their own client keeps the body within
/// `GRIP_HOLD` of the point and says when it pulls against it
/// (`ClientMessage::Struggle`, counted in `struggle_against_the_coils`).
/// They can turn and swing, which is the quick way free, and every pull
/// counts toward the slow one.
///
/// **Told, not put back.** It used to say nothing: the client walked on as
/// though nothing held it, and every time it got past `GRIP_HOLD` it was put
/// back -- nineteen `PositionCorrection`s in the four and a half seconds it
/// took to pull free, a snap of most of a block four times a second, the
/// friend watching seeing the same, and the only word on the screen the
/// anticheat's "moved back". See `a_held_player_is_never_moved_back_and_pulls_free`.
/// The putting back is still here, past `HOLD_SLACK`, for a client that
/// does not keep to the coils -- an older one, or one that will not.
pub(crate) fn hold_the_held(ctx: &Arc<Context>, holds: Vec<logic::animals::Held>, dt: f32) {
    for handle in ctx.registry.handles() {
        let hold = holds.iter().find(|&&(who, _, _)| who == handle.id).map(|&(_, at, freed)| (at, freed));
        let (dead, far, tell) = {
            let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            let dead = state.vitals.is_dead();
            let far = hold.is_some_and(|(at, _)| {
                let (dx, dz) = (state.position.0 - at.0, state.position.2 - at.2);
                dx.hypot(dz) > f64::from(logic::animals::GRIP_HOLD + HOLD_SLACK)
            });
            // **On change, and once a second while it lasts**: the line on
            // the screen that says what is happening is a notice, and a
            // notice goes when it is not said again (`hud::NOTICE_SECONDS`).
            // The progress is rounded to a twentieth, so a hold being
            // beaten on is not a message every tick.
            let rounded = |held: Option<((f64, f64, f64), f32)>| held.map(|(at, freed)| (at, (freed * 20.0).round()));
            let now = hold.filter(|_| !dead);
            state.held_told_ago += dt;
            let tell = if rounded(state.held) != rounded(now) || (now.is_some() && state.held_told_ago >= HELD_RETOLD) {
                state.held = now;
                state.held_told_ago = 0.0;
                Some(now)
            } else {
                None
            };
            (dead, far, tell)
        };
        if let Some(held) = tell {
            handle.send(ServerMessage::Held {
                at: held.map(|(at, _)| at),
                reach: logic::animals::GRIP_HOLD,
                freed: held.map_or(0.0, |(_, freed)| freed),
            });
        }
        let Some((at, _)) = hold else {
            continue;
        };
        // **Not the dead.** The tick loop hands the animals everybody, dead
        // or alive, so a python went on holding a body that died in it, and
        // the tick after the respawn put the player back in its coils from
        // the spawn point -- squeezed to death again, and again. See
        // `a_python_lets_go_of_a_person_who_dies_in_its_coils`.
        if dead {
            ctx.animals.lock().unwrap_or_else(|e| e.into_inner()).let_go_of(handle.id);
            continue;
        }
        if far {
            // ...and the pull counts toward getting free (`snakes::STRUGGLE`).
            ctx.animals.lock().unwrap_or_else(|e| e.into_inner()).struggle(handle.id);
            teleport(&handle, at.0, at.1, at.2, "held by a python");
        }
    }
}

/// How far past `GRIP_HOLD` a held body may be before it is put back, in
/// blocks. The client keeps itself inside the hold, but it is told of it a
/// tick or two after the seizing, and a body that was walking has gone on a
/// little by then: put back for that, the first thing a player felt of the
/// coils would be the snap they no longer have.
pub(crate) const HOLD_SLACK: f32 = 0.35;

/// How often a hold that has not changed is said again, in seconds: well
/// inside the time a notice stays up.
pub(crate) const HELD_RETOLD: f32 = 1.0;

/// **A pull against the coils** (`ClientMessage::Struggle`): counted toward
/// the python letting go, from a body at the rim of the hold -- which is
/// where a client that keeps to the coils is while its player pushes out of
/// them. One that says it from the middle is not pulling. At most one counts
/// a `snakes::STRUGGLE_EVERY`, however often it is said.
pub(crate) fn struggle_against_the_coils(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>) {
    let at_the_rim = {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        state.held.is_some_and(|(at, _)| {
            let (dx, dz) = (state.position.0 - at.0, state.position.2 - at.2);
            dx.hypot(dz) >= f64::from(logic::animals::GRIP_HOLD * STRUGGLE_RIM)
        })
    };
    if at_the_rim {
        ctx.animals.lock().unwrap_or_else(|e| e.into_inner()).struggle(handle.id);
    }
}

/// How far out of the middle of the hold a body must be for a pull to count,
/// as a fraction of `GRIP_HOLD`: inside the rim the client keeps it to,
/// because the server hears where the body is a little after it got there.
pub(crate) const STRUGGLE_RIM: f32 = 0.7;

#[cfg(test)]
#[path = "downed_help_tests.rs"]
mod downed_help_tests;

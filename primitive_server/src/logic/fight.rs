//! The fighting body: a shield held up, a blow wound up, a bow drawn, a
//! head that has just been struck.
//!
//! ## Why this is its own state and not more fields on `Vitals`
//!
//! `Vitals` is a body over minutes -- health, hunger, wounds, the cold --
//! and it is saved. Everything here is over seconds and is not: a shield
//! is up for as long as a button is held, a daze lasts one, a draw five.
//! A player who logs out mid-fight comes back with the shield down and the
//! string slack, which is the truth about a body that was not there.
//!
//! ## What the server decides here, and what it leaves
//!
//! **Every fact that changes what a blow does is kept here**: whether the
//! shield was up when the blow arrived, whether a wind-up was under way
//! when the striker was hit, how long the string was drawn. A client says
//! "up", "winding", "drawing", "loose" -- intentions -- and this is what
//! makes them true or refuses them. What is *not* here is the stamina a
//! shield and a draw cost: that is the client's tank, for the reason
//! `stamina` gives -- it only restrains the player who owns it, and the
//! server's own limits (a draw held no longer than `arms::LONGEST_HOLD`, a
//! shield knocked aside by what knocks it) are what a client that ignored
//! its tank would still meet.

use std::sync::Arc;
use std::time::{Duration, Instant};

use primitive_shared::arms;
use primitive_shared::combat;
use primitive_shared::protocol::ServerMessage;
use primitive_shared::types::BlockId;

use crate::net::players;
use crate::Context;

/// How hard a boar's charge taken on a shield throws the one holding it,
/// in blocks a second.
///
/// **A boar does not bite a shield; it goes through the person behind it.**
/// Six blocks a second, backwards and a little up, which is about a block
/// and a half of ground -- the shield turned the tusk, and the weight
/// behind the tusk is still a boar's. With it the shield comes down
/// (`arms::KNOCKED_SECONDS`) and the head rings for a moment
/// (`BOAR_DAZE`), so the second charge finds the player off balance. A
/// shield is the answer to a wolf and not to a boar, and this is where
/// that is written.
pub const BOAR_SHOVE: f32 = 6.0;
/// ...and how long the one knocked back is dazed for.
pub const BOAR_DAZE: f32 = 0.7;

/// The fighting half of a player, kept beside `Vitals`. See the module note.
#[derive(Debug, Default, Clone)]
pub struct Fighter {
    /// When the shield went up, if it is up.
    guard_since: Option<Instant>,
    /// Until when the shield arm is knocked aside and cannot be raised.
    guard_down_until: Option<Instant>,
    /// When the last slow blow began, for the interruption rule.
    windup: Option<Instant>,
    /// When a blow last got through to this body.
    last_hurt: Option<Instant>,
    /// Until when this player is dazed.
    dazed_until: Option<Instant>,
    /// When the string was drawn, and on which bow.
    draw: Option<(Instant, BlockId)>,
    /// Until when the last swing is still recovering: the shield cannot come
    /// up while the arm is still coming back.
    swinging_until: Option<Instant>,
}

/// Why a blow was refused, for the tests that say so.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// Dazed from a blow on the head.
    Dazed,
    /// Struck while winding up: the blow is lost.
    Interrupted,
}

impl Fighter {
    fn until(at: Option<Instant>, now: Instant) -> bool {
        at.is_some_and(|until| now < until)
    }

    pub fn is_dazed(&self, now: Instant) -> bool {
        Self::until(self.dazed_until, now)
    }

    /// Whether the shield is up.
    pub fn is_guarding(&self) -> bool {
        self.guard_since.is_some()
    }

    /// Raises the shield, if the arm is free to: not dazed, not knocked
    /// aside, not in the middle of a swing, not drawing a bow. Answers
    /// whether it is up now.
    ///
    /// **A swing lowers the shield and the shield waits for the swing**:
    /// one arm guards and the other strikes, and the body between them
    /// turns to do either. Letting both happen at once would make the
    /// shield a free upgrade to every weapon, and the whole decision -- guard
    /// or strike -- would go.
    pub fn raise(&mut self, now: Instant) -> bool {
        if self.is_dazed(now)
            || Self::until(self.guard_down_until, now)
            || Self::until(self.swinging_until, now)
            || self.draw.is_some()
        {
            self.guard_since = None;
            return false;
        }
        self.guard_since.get_or_insert(now);
        true
    }

    pub fn lower(&mut self) {
        self.guard_since = None;
    }

    /// The shield arm struck aside for `seconds`.
    pub fn knock_guard(&mut self, now: Instant, seconds: f32) {
        self.guard_since = None;
        self.guard_down_until = Some(now + Duration::from_secs_f32(seconds.max(0.0)));
    }

    pub fn daze(&mut self, now: Instant, seconds: f32) {
        let until = now + Duration::from_secs_f32(seconds.max(0.0));
        self.dazed_until = Some(self.dazed_until.map_or(until, |was| was.max(until)));
        // A ringing head drops what it was holding up and lets the string go
        // slack: nothing that needs a steady arm survives it.
        self.guard_since = None;
        self.draw = None;
        self.windup = None;
    }

    /// A blow got through to this body. What it interrupts is read off this
    /// in [`Fighter::lands`].
    pub fn hurt(&mut self, now: Instant) {
        self.last_hurt = Some(now);
        // **A string held at full draw slips when its archer is struck.**
        // The arrow is not loosed -- it drops -- and the draw starts again.
        self.draw = None;
    }

    /// A slow blow has begun.
    pub fn wind_up(&mut self, now: Instant) {
        self.windup = Some(now);
        self.guard_since = None;
    }

    /// Whether a blow may land now, with this in hand, and the rate check
    /// already passed.
    ///
    /// **The interruption rule**: a blow with a wind-up (`combat::windup_seconds`)
    /// whose wind-up began before a blow got through to this body, and less
    /// than a wind-up and a swing ago, is lost. Checked against the wind-up
    /// the client announced; a client that never announces one is judged as
    /// though it began one wind-up before the landing, which is when it must
    /// have begun -- so leaving out `WindUp` buys a cheating client nothing.
    pub fn lands(&mut self, now: Instant, held: Option<BlockId>) -> Result<(), Refused> {
        if self.is_dazed(now) {
            return Err(Refused::Dazed);
        }
        let windup = combat::windup_seconds(held);
        let swing = combat::swing_seconds(held);
        // The arm is committed for the whole swing from here.
        self.swinging_until = Some(now + Duration::from_secs_f32((swing - windup).max(0.0)));
        self.guard_since = None;
        if windup <= 0.0 {
            self.windup = None;
            return Ok(());
        }
        let longest = Duration::from_secs_f32(windup + swing);
        let began = self
            .windup
            .take()
            .filter(|at| now.saturating_duration_since(*at) <= longest)
            .unwrap_or_else(|| now.checked_sub(Duration::from_secs_f32(windup)).unwrap_or(now));
        match self.last_hurt {
            Some(hurt) if hurt >= began && hurt <= now => Err(Refused::Interrupted),
            _ => Ok(()),
        }
    }

    /// The string drawn on `bow`. Refused while dazed or with a shield up
    /// (the shield arm is the bow arm).
    pub fn begin_draw(&mut self, now: Instant, bow: BlockId) -> bool {
        if self.is_dazed(now) || !arms::is_bow(bow) {
            return false;
        }
        self.guard_since = None;
        self.draw = Some((now, bow));
        true
    }

    pub fn let_down(&mut self) {
        self.draw = None;
    }

    /// Lets go: the bow and how long it was drawn, if it was drawn -- on the
    /// bow still in the hand. A draw held past `arms::LONGEST_HOLD` and a
    /// second is a draw the arms gave up on: nothing flies.
    pub fn loose(&mut self, now: Instant, in_hand: Option<BlockId>) -> Option<(BlockId, f32)> {
        let (since, bow) = self.draw.take()?;
        if in_hand.map(primitive_shared::types::block_kind) != Some(primitive_shared::types::block_kind(bow)) {
            return None;
        }
        let held = now.saturating_duration_since(since).as_secs_f32();
        let limit = arms::bow(bow).map_or(0.0, |b| b.draw_seconds) + arms::LONGEST_HOLD + 1.0;
        (held <= limit).then_some((bow, held))
    }

    /// How far the string is drawn now, 0..1, for the figure others see.
    pub fn drawn(&self, now: Instant) -> f32 {
        self.draw.map_or(0.0, |(since, bow)| {
            arms::bow(bow).map_or(0.0, |b| arms::draw_power(b, now.saturating_duration_since(since).as_secs_f32()))
        })
    }

    /// `PlayerState::arms`, with the shield that is up.
    pub fn arms_byte(&self, now: Instant, shield: Option<BlockId>) -> u8 {
        primitive_shared::protocol::Arms {
            guard: self.is_guarding(),
            shield_index: shield.and_then(arms::shield_index).unwrap_or(0),
            draw: self.drawn(now),
        }
        .to_wire()
    }
}

/// The first shield in the belt, and its square.
///
/// **In the belt, not in the hand.** A shield is worn on the other arm: the
/// hand keeps its spear or its axe, and the shield is raised by its own key
/// (or by the use button, with the shield itself in the hand). A shield that
/// had to be the selected item would be a shield nobody could strike from
/// behind, which is a shield and nothing else to hold.
pub fn shield_in_belt(inventory: &primitive_shared::inventory::Inventory) -> Option<(usize, BlockId)> {
    (0..primitive_shared::inventory::HOTBAR_SLOTS)
        .find_map(|slot| inventory.block_in(slot).filter(|&b| arms::is_shield(b)).map(|b| (slot, b)))
}

/// A player raises or lowers the shield.
pub(crate) fn guard(handle: &Arc<players::PlayerHandle>, up: bool) {
    let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
    if !up || state.vitals.is_dead() || shield_in_belt(&state.inventory).is_none() {
        state.fight.lower();
        return;
    }
    state.fight.raise(Instant::now());
}

/// A slow blow has begun.
pub(crate) fn wind_up(handle: &Arc<players::PlayerHandle>) {
    let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
    if state.vitals.is_dead() {
        return;
    }
    state.fight.wind_up(Instant::now());
}

/// The string drawn, or let down.
pub(crate) fn draw(handle: &Arc<players::PlayerHandle>, drawing: bool) {
    let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
    if !drawing || state.vitals.is_dead() {
        state.fight.let_down();
        return;
    }
    let held = state.inventory.block_in(state.selected_slot);
    let has_arrow = has_arrow(&state.inventory);
    match held {
        Some(bow) if arms::is_bow(bow) && has_arrow => {
            state.fight.begin_draw(Instant::now(), bow);
        }
        _ => state.fight.let_down(),
    }
}

/// Lets the string go: an arrow out of the pack along `aim`, as hard as the
/// draw the server timed.
///
/// **Nothing flies under `arms::LEAST_DRAW`**, and nothing is spent: a flick
/// of the string is not a shot. What a shot costs is one arrow (the one
/// `arrow_to_loose` picks) and a point of the bow's wear.
pub(crate) fn loose(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>, aim: [f32; 3]) {
    let now = Instant::now();
    let (eye, arrow, speed, bow_wear) = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.vitals.is_dead() {
            return;
        }
        let slot = state.selected_slot;
        let held = state.inventory.block_in(slot);
        let Some((bow_id, drawn)) = state.fight.loose(now, held) else { return };
        let Some(bow) = arms::bow(bow_id) else { return };
        let power = arms::draw_power(bow, drawn);
        if power < arms::LEAST_DRAW {
            return;
        }
        let Some((from, arrow)) = arrow_to_loose(&state.inventory) else { return };
        state.inventory.take_from(from, 1);
        let wear = state.inventory.wear_tool(slot);
        state.inventory_dirty = true;
        state.gesture.made(primitive_shared::protocol::Action::Loose);
        let (x, y, z) = state.position;
        ((x, y + f64::from(primitive_shared::geometry::EYE_HEIGHT), z), arrow, arms::loose_speed(bow, power), wear)
    };
    if let Some(flight) = primitive_shared::archery::Flight::loose(eye, (aim[0], aim[1], aim[2]), speed) {
        ctx.arrows.lock().unwrap_or_else(|e| e.into_inner()).loose(handle.id, arrow, flight);
    }
    crate::send_inventory(handle);
    if matches!(bow_wear, primitive_shared::inventory::Wear::Broke) {
        handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::ToolBroke });
    }
}

/// One tick of the arrows, from the tick loop: fly them, and settle what they
/// met -- a person through the one door every blow comes in by
/// (`strike_player_aimed`), an animal through `Animals::strike_on`, the world
/// with a sound -- and let whoever walks up to a stuck one take it.
pub(crate) fn tick_arrows(ctx: &Arc<Context>, handles: &[Arc<players::PlayerHandle>], dt: f32) {
    use crate::logic::arrows::{self as arrows_mod, Body, Event};
    let quiet = ctx.arrows.lock().unwrap_or_else(|e| e.into_inner()).is_empty();
    if quiet {
        return;
    }
    let bodies: Vec<Body> = handles
        .iter()
        .filter_map(|h| {
            let state = h.state.lock().unwrap_or_else(|e| e.into_inner());
            (!state.vitals.is_dead()).then_some(Body { id: h.id, feet: state.position })
        })
        .collect();
    let wind = {
        let weather = ctx.sky.lock().unwrap_or_else(|e| e.into_inner()).weather();
        primitive_shared::raft::wind(ctx.clock.world_days(), weather).vector()
    };
    let events = {
        let mut arrows = ctx.arrows.lock().unwrap_or_else(|e| e.into_inner());
        let animals = ctx.animals.lock().unwrap_or_else(|e| e.into_inner());
        arrows.step(dt, wind, &*ctx.world, &bodies, &animals)
    };
    for event in events {
        match event {
            Event::Landed { at, into } => {
                broadcast_near(
                    ctx,
                    at,
                    ServerMessage::ArrowStruck { x: at.0 as f32, y: at.1 as f32, z: at.2 as f32, into: arrows_mod::heard(into) },
                );
            }
            Event::Fell { block, at } => {
                ctx.items.lock().unwrap_or_else(|e| e.into_inner()).spawn(block, 1, at, (0.0, 0.0, 0.0), None, Instant::now());
            }
            Event::Player { arrow, block, shooter, victim, at, velocity } => {
                ctx.arrows.lock().unwrap_or_else(|e| e.into_inner()).remove(arrow);
                arrow_in_person(ctx, block, shooter, victim, at, velocity);
            }
            Event::Animal { arrow, block, animal, at, velocity, .. } => {
                arrow_in_animal(ctx, arrow, block, animal, at, velocity);
            }
        }
    }
    // Walking up to a stuck arrow takes it.
    for handle in handles {
        let feet = {
            let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            if state.vitals.is_dead() {
                continue;
            }
            state.position
        };
        let taken = ctx.arrows.lock().unwrap_or_else(|e| e.into_inner()).take_near(feet);
        if taken.is_empty() {
            continue;
        }
        let mut back = Vec::new();
        {
            let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            for arrow in taken {
                if state.inventory.add(arrow.block, 1) > 0 {
                    back.push(arrow);
                } else {
                    state.inventory_dirty = true;
                }
            }
        }
        if !back.is_empty() {
            let mut arrows = ctx.arrows.lock().unwrap_or_else(|e| e.into_inner());
            for arrow in back {
                arrows.put_back(arrow);
            }
        }
        crate::send_inventory(handle);
    }
}

/// The point a step back along a flight from where it arrived: where an
/// arrow "came from", for the shield to be asked about.
fn behind(at: (f64, f64, f64), velocity: (f32, f32, f32)) -> (f64, f64, f64) {
    let speed = speed_of(velocity).max(1e-3);
    (
        at.0 - f64::from(velocity.0 / speed),
        at.1 - f64::from(velocity.1 / speed),
        at.2 - f64::from(velocity.2 / speed),
    )
}

fn speed_of(velocity: (f32, f32, f32)) -> f32 {
    (velocity.0 * velocity.0 + velocity.1 * velocity.1 + velocity.2 * velocity.2).sqrt()
}

/// An arrow into a person: where it went in (`hit::person_part_at`), what
/// the shield made of it, the paste, and the arrow itself -- at their feet,
/// or broken.
fn arrow_in_person(
    ctx: &Arc<Context>,
    block: BlockId,
    shooter: primitive_shared::protocol::PlayerId,
    victim: primitive_shared::protocol::PlayerId,
    at: (f64, f64, f64),
    velocity: (f32, f32, f32),
) {
    use crate::logic::arrows::{BROKE, INTO_FLESH, INTO_SHIELD};
    let Some(handle) = ctx.registry.get(victim) else { return };
    let Some(head) = arms::arrow_head(block) else { return };
    let (feet, yaw) = {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        (state.position, state.yaw)
    };
    let part = primitive_shared::hit::person_part_at(at, feet, yaw);
    let damage = arms::arrow_damage(head, speed_of(velocity)) * arms::PERSON_SHARE;
    let cause = match ctx.registry.get(shooter) {
        Some(archer) => format!("was struck down by {}", archer.username),
        None => "was shot".to_string(),
    };
    let landing = crate::strike_player_aimed(
        ctx,
        &handle,
        damage,
        &cause,
        primitive_shared::injury::Blow::Edge,
        Aimed { part: Some(part), held: Some(block), ..Aimed::from(behind(at, velocity)) },
    );
    let doses = arms::arrow_doses(block);
    let reached = !landing.blocked && !matches!(landing.outcome, crate::logic::survival::Outcome::Unchanged);
    if doses > 0 && reached {
        handle.state.lock().unwrap_or_else(|e| e.into_inner()).vitals.envenom(combat::PERSON_POISON_SECONDS);
    }
    crate::report_vitals(ctx, &handle, landing.outcome);
    // **What is left of the arrow falls where the person stands**: out of
    // the wound or off the shield. A dose is spent only on skin.
    let left = if reached { arms::spend_dose(block) } else { block };
    let breaks = {
        let roll = primitive_shared::injury::roll(at.0.to_bits() ^ at.2.to_bits().rotate_left(17));
        roll < head.breaks() * if landing.blocked { 1.0 } else { 0.5 }
    };
    let into = if breaks {
        BROKE
    } else if landing.blocked {
        INTO_SHIELD
    } else {
        INTO_FLESH
    };
    broadcast_near(ctx, at, ServerMessage::ArrowStruck { x: at.0 as f32, y: at.1 as f32, z: at.2 as f32, into });
    if !breaks {
        ctx.items.lock().unwrap_or_else(|e| e.into_inner()).spawn(
            left,
            1,
            (feet.0, feet.1 + 0.3, feet.2),
            (0.0, 0.0, 0.0),
            None,
            Instant::now(),
        );
    }
}

/// An arrow into an animal: where it went in, the blow, the paste, and the
/// arrow lodged in the animal -- to fall out where it falls.
fn arrow_in_animal(
    ctx: &Arc<Context>,
    arrow: primitive_shared::protocol::EntityId,
    block: BlockId,
    animal: primitive_shared::protocol::EntityId,
    at: (f64, f64, f64),
    velocity: (f32, f32, f32),
) {
    use crate::logic::arrows::{BROKE, INTO_FLESH};
    let Some(head) = arms::arrow_head(block) else { return };
    let damage = arms::arrow_damage(head, speed_of(velocity));
    let doses = arms::arrow_doses(block);
    let poison = if doses > 0 { combat::POISON_SECONDS } else { 0.0 };
    let (struck, part, lodged) = {
        let mut animals = ctx.animals.lock().unwrap_or_else(|e| e.into_inner());
        let Some(pose) = animals.pose(animal) else {
            ctx.arrows.lock().unwrap_or_else(|e| e.into_inner()).remove(arrow);
            return;
        };
        let part = primitive_shared::hit::animal_part_at(pose.species, at, pose.centre, pose.yaw, pose.half);
        // From a step back along the flight, with a reach that covers it:
        // the arrow is *at* the animal, and the reach is the flight's.
        let struck = animals.strike_on(
            animal,
            primitive_shared::geometry::narrow(behind(at, velocity)),
            2.5,
            damage,
            poison,
            part,
        );
        let mut arrows = ctx.arrows.lock().unwrap_or_else(|e| e.into_inner());
        let lodged = arrows.lodge(arrow, animal, &animals);
        // A dose is spent in the animal; the arrow that falls out of it
        // later carries what is left.
        if doses > 0 && lodged {
            arrows.retype(arrow, arms::spend_dose(block));
        }
        (struck, part, lodged)
    };
    if matches!(struck, crate::logic::animals::Struck::Missed) {
        return;
    }
    broadcast_near(
        ctx,
        at,
        ServerMessage::ArrowStruck { x: at.0 as f32, y: at.1 as f32, z: at.2 as f32, into: if lodged { INTO_FLESH } else { BROKE } },
    );
    broadcast_near(ctx, at, ServerMessage::Flinch { player: None, entity: Some(animal), part: part.index() as u8, blocked: false });
}

/// Whether there is an arrow anywhere in the pack.
pub fn has_arrow(inventory: &primitive_shared::inventory::Inventory) -> bool {
    arrow_to_loose(inventory).is_some()
}

/// Which arrow a bow takes next: **a poisoned one before a clean one**, and
/// among those the one with the most paste on it, then the pack's order.
///
/// Poison first because a player who smeared arrows did it to shoot them,
/// and one who wants the clean ones first can carry the smeared ones in a
/// chest. Rejected: a quiver slot of its own -- a sixth equipment square for
/// one kind of thing, which is the slot `equipment::Slot` refuses to be.
pub fn arrow_to_loose(inventory: &primitive_shared::inventory::Inventory) -> Option<(usize, BlockId)> {
    inventory
        .slots()
        .iter()
        .enumerate()
        .filter_map(|(slot, stack)| stack.map(|s| (slot, s.block)))
        .filter(|&(_, block)| arms::is_arrow(block))
        .max_by_key(|&(slot, block)| (arms::arrow_doses(block), std::cmp::Reverse(slot)))
}

/// Tells everybody near `at` -- out to the snapshot's radius -- something
/// that happened there.
pub(crate) fn broadcast_near(ctx: &Arc<Context>, at: (f64, f64, f64), message: ServerMessage) {
    let radius = f64::from(ctx.settings.interest_radius_blocks);
    let Some(frame) = players::frame(&message) else { return };
    for handle in ctx.registry.handles() {
        let near = {
            let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            let (dx, dy, dz) = (state.position.0 - at.0, state.position.1 - at.1, state.position.2 - at.2);
            dx * dx + dy * dy + dz * dz <= radius * radius
        };
        if near {
            handle.send_raw(Arc::clone(&frame));
        }
    }
}

/// Where a blow came from and what the part is, for `strike_player`.
///
/// `Default` is an unaimed blow from nowhere in particular -- a fall
/// through a roof, a bee, a mod -- which lands where a roll puts it and
/// that no shield can turn, because a shield is turned *towards* something.
#[derive(Debug, Clone, Copy, Default)]
pub struct Aimed {
    /// Where the blow came from: the striker's eye, the animal's middle, the
    /// arrow's point a step back along its flight. What the shield is asked
    /// about.
    pub from: Option<(f64, f64, f64)>,
    /// Where it lands, if something aimed it. `None` rolls by the blow's
    /// reach, which is what an animal's teeth do.
    pub part: Option<primitive_shared::injury::Part>,
    /// What it was struck with, for `combat::knocks_guard`.
    pub held: Option<BlockId>,
    /// A charge with weight behind it: taken on a shield, it knocks the
    /// shield down and the player back (`BOAR_SHOVE`).
    pub shoves: bool,
    /// Knocks the shield arm aside whatever the shield: a club, or anything
    /// that says so.
    pub heavy: bool,
    /// How hard a blow that gets through throws its victim away from `from`,
    /// in blocks a second (`combat::KNOCKBACK`). Zero for what does not: an
    /// arrow, a bite, a fall -- a person's blow is the one that pushes.
    pub knocks: f32,
}

/// The shove a blow that got through gives a body at `victim_at`: `knocks`
/// blocks a second straight away from `from` across the ground, and
/// `combat::KNOCKBACK_LIFT` up in proportion. `None` for a blow with no
/// knock or no direction -- one struck from exactly overhead has no away.
pub fn knock_back(victim_at: (f64, f64, f64), aimed: &Aimed) -> Option<[f32; 3]> {
    let from = aimed.from?;
    if aimed.knocks.is_nan() || aimed.knocks <= 0.0 {
        return None;
    }
    let (dx, dz) = ((victim_at.0 - from.0) as f32, (victim_at.2 - from.2) as f32);
    let flat = dx.hypot(dz);
    if flat < 1e-3 {
        return None;
    }
    let lift = combat::KNOCKBACK_LIFT * aimed.knocks / combat::KNOCKBACK;
    Some([dx / flat * aimed.knocks, lift, dz / flat * aimed.knocks])
}

impl Aimed {
    pub fn from(from: (f64, f64, f64)) -> Aimed {
        Aimed { from: Some(from), ..Aimed::default() }
    }
}

/// What a raised shield made of a blow. See `strike_player`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Blocked {
    /// The shield's square in the belt, for its wear.
    pub slot: usize,
    /// What is left of the blow after the shield, which lands on the shield
    /// arm as a bruise.
    pub through: f32,
    /// The shield arm knocked aside.
    pub knocked: bool,
    /// Thrown back, at this velocity.
    pub shove: Option<(f32, f32, f32)>,
}

/// Whether a raised shield takes a blow, and what is left of it.
///
/// **Only from the front** (`arms::GUARD_ARC_COS`), only with the shield up,
/// and only for a blow that came from somewhere. Pure over its inputs, so
/// the rule is testable without a server.
pub fn shield_takes(
    guarding: Option<(usize, BlockId)>,
    victim_at: (f64, f64, f64),
    victim_yaw: f32,
    aimed: &Aimed,
    damage: f32,
) -> Option<Blocked> {
    let (slot, block) = guarding?;
    let shield = arms::shield(block)?;
    let from = aimed.from?;
    if !primitive_shared::hit::in_front(victim_yaw, victim_at, from, arms::GUARD_ARC_COS) {
        return None;
    }
    let knocked = aimed.heavy || aimed.shoves || combat::knocks_guard(aimed.held, damage, shield);
    let shove = aimed.shoves.then(|| {
        let (dx, dz) = ((victim_at.0 - from.0) as f32, (victim_at.2 - from.2) as f32);
        let flat = (dx * dx + dz * dz).sqrt().max(1e-3);
        (dx / flat * BOAR_SHOVE, BOAR_SHOVE * 0.35, dz / flat * BOAR_SHOVE)
    });
    Some(Blocked { slot, through: damage * (1.0 - shield.stops), knocked, shove })
}

/// The whole of it on a real server context: two people in a field, one
/// with something in the hand, and the other on the end of it.
#[cfg(test)]
mod field_tests {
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use primitive_shared::arms::{BLOCK_BOW, BLOCK_CLUB, BLOCK_WOODEN_SHIELD};
    use primitive_shared::types::BLOCK_FLINT_SPEAR;

    fn at(now: Instant, seconds: f32) -> Instant {
        now + Duration::from_secs_f32(seconds)
    }

    #[test]
    fn a_shield_held_up_takes_a_blow_from_the_front_and_not_from_behind() {
        let victim = (0.0, 40.0, 0.0);
        let shield = Some((3, BLOCK_WOODEN_SHIELD));
        let from_front = Aimed::from((3.0, 41.0, 0.0));
        let from_behind = Aimed::from((-3.0, 41.0, 0.0));
        let from_side = Aimed::from((0.0, 41.0, 3.0));
        let front = shield_takes(shield, victim, 0.0, &from_front, 3.0).expect("the shield let a blow through its face");
        assert!(front.through < 3.0 && front.through > 0.0, "the shield turned {}", 3.0 - front.through);
        assert!(!front.knocked, "a spear's weight knocked a shield aside");
        assert!(shield_takes(shield, victim, 0.0, &from_behind, 3.0).is_none(), "a shield turned a blow in the back");
        assert!(shield_takes(shield, victim, 0.0, &from_side, 3.0).is_none(), "a shield turned a blow round its edge");
        assert!(shield_takes(None, victim, 0.0, &from_front, 3.0).is_none(), "a lowered shield turned a blow");
        assert!(shield_takes(shield, victim, 0.0, &Aimed::default(), 3.0).is_none(), "a blow from nowhere met a shield");
    }

    #[test]
    fn a_club_and_a_blow_heavier_than_the_shield_knock_it_aside() {
        let victim = (0.0, 40.0, 0.0);
        let shield = Some((0, BLOCK_WOODEN_SHIELD));
        let club = Aimed { held: Some(BLOCK_CLUB), ..Aimed::from((3.0, 41.0, 0.0)) };
        assert!(shield_takes(shield, victim, 0.0, &club, 3.6).unwrap().knocked);
        let bear = Aimed::from((3.0, 41.0, 0.0));
        assert!(shield_takes(shield, victim, 0.0, &bear, 12.0).unwrap().knocked);
        let boar = Aimed { shoves: true, ..Aimed::from((3.0, 40.5, 0.0)) };
        let taken = shield_takes(shield, victim, 0.0, &boar, 4.0).unwrap();
        let shove = taken.shove.expect("a boar's charge on a shield moved nobody");
        assert!(shove.0 < 0.0, "the boar knocked its victim towards itself");
        assert!(taken.knocked);
    }

    #[test]
    fn a_wind_up_struck_before_it_lands_loses_the_blow() {
        let now = Instant::now();
        let spear = Some(BLOCK_FLINT_SPEAR);
        let mut fighter = Fighter::default();
        fighter.wind_up(now);
        fighter.hurt(at(now, 0.2));
        assert_eq!(fighter.lands(at(now, 0.42), spear), Err(Refused::Interrupted));
        // The next one, begun after the blow, lands.
        fighter.wind_up(at(now, 1.5));
        assert_eq!(fighter.lands(at(now, 1.92), spear), Ok(()));
    }

    #[test]
    fn a_client_that_never_says_it_is_winding_up_is_judged_as_though_it_did() {
        let now = Instant::now();
        let spear = Some(BLOCK_FLINT_SPEAR);
        let mut fighter = Fighter::default();
        fighter.hurt(at(now, 0.3));
        assert_eq!(fighter.lands(at(now, 0.5), spear), Err(Refused::Interrupted));
    }

    #[test]
    fn a_fist_has_no_wind_up_to_interrupt() {
        let now = Instant::now();
        let mut fighter = Fighter::default();
        fighter.hurt(now);
        assert_eq!(fighter.lands(now, None), Ok(()));
    }

    #[test]
    fn a_dazed_head_cannot_strike_guard_or_draw() {
        let now = Instant::now();
        let mut fighter = Fighter::default();
        fighter.daze(now, combat::DAZED_SECONDS);
        assert_eq!(fighter.lands(at(now, 0.5), None), Err(Refused::Dazed));
        assert!(!fighter.raise(at(now, 0.5)));
        assert!(!fighter.begin_draw(at(now, 0.5), BLOCK_BOW));
        assert!(fighter.raise(at(now, combat::DAZED_SECONDS + 0.1)), "the daze never wore off");
    }

    #[test]
    fn a_swing_lowers_the_shield_and_it_waits_for_the_arm_to_come_back() {
        let now = Instant::now();
        let spear = Some(BLOCK_FLINT_SPEAR);
        let mut fighter = Fighter::default();
        assert!(fighter.raise(now));
        fighter.wind_up(at(now, 0.1));
        assert!(!fighter.is_guarding(), "a thrust began behind a raised shield");
        assert_eq!(fighter.lands(at(now, 0.52), spear), Ok(()));
        assert!(!fighter.raise(at(now, 0.7)), "the shield came up with the spear still out");
        assert!(fighter.raise(at(now, 1.2)));
    }

    #[test]
    fn a_knocked_shield_arm_stays_down_for_its_time() {
        let now = Instant::now();
        let mut fighter = Fighter::default();
        fighter.raise(now);
        fighter.knock_guard(now, arms::KNOCKED_SECONDS);
        assert!(!fighter.is_guarding());
        assert!(!fighter.raise(at(now, 1.0)));
        assert!(fighter.raise(at(now, arms::KNOCKED_SECONDS + 0.1)));
    }

    #[test]
    fn a_draw_is_timed_by_the_server_and_a_hit_spoils_it() {
        let now = Instant::now();
        let mut fighter = Fighter::default();
        assert!(fighter.begin_draw(now, BLOCK_BOW));
        let (bow, held) = fighter.loose(at(now, 0.5), Some(BLOCK_BOW)).expect("a drawn bow did not loose");
        assert_eq!(bow, BLOCK_BOW);
        assert!((held - 0.5).abs() < 0.01);
        fighter.begin_draw(now, BLOCK_BOW);
        fighter.hurt(at(now, 0.3));
        assert!(fighter.loose(at(now, 0.6), Some(BLOCK_BOW)).is_none(), "a struck archer still loosed");
        // A bow put away mid-draw looses nothing.
        fighter.begin_draw(now, BLOCK_BOW);
        assert!(fighter.loose(at(now, 0.6), None).is_none());
        // Held until the arms gave out: nothing.
        fighter.begin_draw(now, BLOCK_BOW);
        assert!(fighter.loose(at(now, 30.0), Some(BLOCK_BOW)).is_none());
    }
}

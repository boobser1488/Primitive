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
//!
//! ## ...except the breath a blow and a throw cost
//!
//! **That decides how hard somebody else is hit**, so it is here
//! (`Fighter::exert`, the rule in `primitive_shared::breath`): every blow at
//! a body and every throw takes its weight's share out of a copy of the tank
//! the server keeps, and a blow with less breath left than it costs lands at
//! half. The copy is the server's own -- refilled no faster than a resting
//! body breathes at this player's comfort -- and the client's word on its
//! tank (`ClientMessage::Breath`, for the running and the jumping the server
//! never sees) can only lower it. The client is told what was spent
//! (`ServerMessage::Exerted`) and draws that.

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
    /// When the last throw left the hand (`throws`).
    last_throw: Option<Instant>,
    /// The dice a throw's stray is rolled on (`throwing::scattered`): the
    /// server's own, seeded from the clock the first time this arm throws,
    /// so the client never picks the angle and two players never share a
    /// stream. See `aim_dice`.
    dice: Option<crate::logic::rng::Rng>,
    /// The server's copy of the stamina tank. See the module note and
    /// [`Fighter::exert`].
    breath: Breath,
}

/// How long the client's word on its tank stands (`ClientMessage::Breath`):
/// a client sends it a few times a second while the tank is not full, so a
/// word this old is from a tank that has since filled, or from a client
/// that has stopped saying -- and the server's own copy is the one left.
const SAID_LAPSES: Duration = Duration::from_secs(2);

/// The server's copy of a player's stamina tank, in its units
/// (`breath::MAX_STAMINA`). See [`Fighter::exert`].
#[derive(Debug, Default, Clone)]
struct Breath {
    /// How far below full the server's own copy was at `at`. Below and not
    /// left, so the default is a full tank -- a player who has just come in
    /// has their breath.
    spent: f32,
    at: Option<Instant>,
    /// The client's last word on its tank, and when it came.
    said: Option<(f32, Instant)>,
}

/// Why a blow was refused, for the tests that say so.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// Dazed from a blow on the head.
    Dazed,
    /// Struck while winding up: the blow is lost.
    Interrupted,
    /// Sooner after the last than an arm can do it again, or with the bow
    /// drawn in the hand that would throw.
    NotReady,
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

    /// A blow has begun: its wind-up (`combat::windup_seconds`).
    pub fn wind_up(&mut self, now: Instant) {
        self.windup = Some(now);
        self.guard_since = None;
    }

    /// Whether a wind-up the client announced is under way, for a blow with
    /// `held` landing `now`: the figure everybody sees was set swinging when
    /// it began (`wind_up` below), and a landing that set it swinging again
    /// would start the same blow twice.
    pub fn winding(&self, now: Instant, held: Option<BlockId>) -> bool {
        let longest = Duration::from_secs_f32(combat::windup_seconds(held) + combat::swing_seconds(held));
        self.windup.is_some_and(|at| now.saturating_duration_since(at) <= longest)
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
        // **No later than a wind-up before the landing**, whatever the
        // client said. It took the announced moment as it came, so a
        // `WindUp` sent a hair before the landing -- after the blow that
        // should have cost it -- made a wind-up nobody could interrupt: the
        // one lie that bought more than saying nothing. Never moves an
        // honest one, which began a whole wind-up before it lands.
        let latest = now.checked_sub(Duration::from_secs_f32(windup)).unwrap_or(now);
        let began = self
            .windup
            .take()
            .filter(|at| now.saturating_duration_since(*at) <= longest)
            .map_or(latest, |at| at.min(latest));
        match self.last_hurt {
            Some(hurt) if hurt >= began && hurt <= now => Err(Refused::Interrupted),
            _ => Ok(()),
        }
    }

    /// Whether a throw may leave the hand now. **The server's own clock**, as
    /// the swing's is: a throw sooner than `throwing::THROW_SECONDS` after
    /// the last (less the swing's slack for jitter) is refused, and so is one
    /// from a ringing head or with the string drawn -- the throwing arm is
    /// the bow arm. A throw that goes lowers the shield and commits the arm
    /// for half its time, as a blow does (`lands`).
    pub fn throws(&mut self, now: Instant) -> Result<(), Refused> {
        self.may_throw(now)?;
        self.last_throw = Some(now);
        self.guard_since = None;
        self.swinging_until = Some(now + Duration::from_secs_f32(primitive_shared::throwing::THROW_SECONDS * 0.5));
        Ok(())
    }

    /// Two rolls for a throw's stray (`throwing::scattered`): how far out,
    /// and which way round.
    pub fn aim_dice(&mut self) -> (f32, f32) {
        let dice = self.dice.get_or_insert_with(crate::logic::rng::Rng::from_clock);
        (dice.next_f32(), dice.next_f32())
    }

    /// The stray's dice set to a stream a test can repeat.
    #[cfg(test)]
    pub fn seed_aim(&mut self, seed: u64) {
        self.dice = Some(crate::logic::rng::Rng::seeded(seed));
    }

    /// The server's copy of the tank brought up to `now`: refilled at
    /// `breath::RECOVERY` times `recovery` (the comfort's multiplier,
    /// `Vitals::recovery`) since it was last looked at -- the fastest a
    /// body standing still unladen gets its breath back, so the copy is
    /// never behind an honest client and a cheating one gains nothing.
    fn settle_breath(&mut self, now: Instant, recovery: f32) {
        let recovery = if recovery.is_finite() { recovery.max(0.0) } else { 1.0 };
        if let Some(at) = self.breath.at {
            let seconds = now.saturating_duration_since(at).as_secs_f32();
            self.breath.spent = (self.breath.spent - primitive_shared::breath::RECOVERY * recovery * seconds).max(0.0);
        }
        self.breath.at = Some(now);
    }

    /// What is left in the tank now, as the server holds it: its own copy,
    /// or the client's last word on it if that is lower and recent.
    pub fn breath_left(&mut self, now: Instant, recovery: f32) -> f32 {
        use primitive_shared::breath::MAX_STAMINA;
        self.settle_breath(now, recovery);
        let own = MAX_STAMINA - self.breath.spent;
        match self.breath.said {
            Some((said, at)) if now.saturating_duration_since(at) <= SAID_LAPSES => own.min(said),
            _ => own,
        }
    }

    /// The client's word on its tank (`ClientMessage::Breath`). **It can
    /// only lower the server's copy**, never raise it: a client that claims
    /// a full tank is judged by the copy, which knows every blow and throw
    /// it paid for. Not a number is no word at all.
    pub fn breath_said(&mut self, now: Instant, recovery: f32, left: f32) {
        use primitive_shared::breath::MAX_STAMINA;
        if !left.is_finite() {
            return;
        }
        self.settle_breath(now, recovery);
        let left = left.clamp(0.0, MAX_STAMINA);
        self.breath.said = Some((left, now));
        self.breath.spent = self.breath.spent.max(MAX_STAMINA - left);
    }

    /// What is left of a blow costing `cost` from the tank as it is now,
    /// without spending it: all of it, or half (`breath::strength`).
    pub fn breath_strength(&mut self, now: Instant, recovery: f32, cost: f32) -> f32 {
        let left = self.breath_left(now, recovery);
        primitive_shared::breath::strength(left, cost)
    }

    /// Spends `cost` out of the tank, down to nothing and no further. The
    /// client's last word is spent with it, so a word sent before it heard
    /// of the spend cannot put the breath back.
    pub fn spend_breath(&mut self, now: Instant, recovery: f32, cost: f32) {
        use primitive_shared::breath::MAX_STAMINA;
        if !cost.is_finite() || cost <= 0.0 {
            return;
        }
        let left = (self.breath_left(now, recovery) - cost).max(0.0);
        self.breath.spent = MAX_STAMINA - left;
        if let Some((said, _)) = self.breath.said.as_mut() {
            *said = said.min(left);
        }
    }

    /// **A blow at a body: what is left of it, and its breath spent.** All
    /// of it with breath enough for it, half without (`breath::strength`),
    /// and never refused -- see `primitive_shared::breath` for why tired is
    /// weaker and not helpless. The caller tells the client what was spent
    /// (`ServerMessage::Exerted`).
    pub fn exert(&mut self, now: Instant, recovery: f32, cost: f32) -> f32 {
        let strength = self.breath_strength(now, recovery, cost);
        self.spend_breath(now, recovery, cost);
        strength
    }

    /// The tank emptied, for the scenarios: what a player who has just run
    /// themselves out has.
    pub fn empty_breath(&mut self, now: Instant) {
        self.breath = Breath { spent: primitive_shared::breath::MAX_STAMINA, at: Some(now), said: None };
    }

    /// [`Fighter::throws`] asked and nothing changed: whether a throw would go.
    pub fn may_throw(&self, now: Instant) -> Result<(), Refused> {
        if self.is_dazed(now) {
            return Err(Refused::Dazed);
        }
        let wait = primitive_shared::throwing::THROW_SECONDS - combat::COOLDOWN_SLACK_SECS;
        let rested = self.last_throw.is_none_or(|last| now.saturating_duration_since(last).as_secs_f32() >= wait);
        if !rested || self.draw.is_some() {
            return Err(Refused::NotReady);
        }
        Ok(())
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

/// A blow has begun: drawn back now, landing a wind-up from now.
///
/// **Seen by everybody near from here**, not from the landing: the figure
/// draws the blow back and brings it down (`player_pose::swing`) over the
/// time the striker's own arm does, so it has to start when the striker's
/// does. Started at the landing, every other player's blow was wound up
/// after it had already hit.
pub(crate) fn wind_up(handle: &Arc<players::PlayerHandle>) {
    let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
    let now = Instant::now();
    if state.vitals.is_dead() || state.fight.is_dazed(now) {
        return;
    }
    state.fight.wind_up(now);
    state.gesture.made(primitive_shared::protocol::Action::Strike);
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
    let (flight, arrow, bow_wear) = {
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
        let (x, y, z) = state.position;
        let eye = (x, y + f64::from(primitive_shared::geometry::EYE_HEIGHT), z);
        let speed = arms::loose_speed(bow, power);
        // **The flight first, and the arrow only once there is one.** This
        // took the arrow and wore the bow and then asked `Flight::loose`,
        // which answers `None` for an aim of no length -- and a zero aim is
        // finite, so it passes every check before this one. One packet with
        // `[0, 0, 0]` in it spent an arrow that never flew, as `throw` below
        // deleted a knife the same way.
        let Some(flight) = primitive_shared::archery::Flight::loose(eye, (aim[0], aim[1], aim[2]), speed) else {
            return;
        };
        state.inventory.take_from(from, 1);
        let wear = state.inventory.wear_tool(slot);
        state.inventory_dirty = true;
        state.gesture.made(primitive_shared::protocol::Action::Loose);
        (flight, arrow, wear)
    };
    ctx.arrows.lock().unwrap_or_else(|e| e.into_inner()).loose(handle.id, arrow, flight);
    crate::send_inventory(handle);
    if matches!(bow_wear, primitive_shared::inventory::Wear::Broke) {
        handle.send(ServerMessage::Notice { what: primitive_shared::notice::Notice::ToolBroke });
    }
}

/// Throws one of what is in the hand along `aim`: off the server's own copy
/// of the selected slot, from its own copy of the eye, at the speed
/// `throwing::throwable` gives that thing at `power` of a whole throw
/// (`throwing::speed_at`).
///
/// **The power is the one number the server takes on trust**, because it
/// is how long a key was held and the server never saw the key. So it is
/// held to 0..1 here, and all it can buy is a speed between the drop's and
/// the whole throw's: a client that always claims 1 throws exactly as hard
/// as the F key always did, no oftener (`Fighter::throws`), and never
/// harder. Under `throwing::DROPS_BELOW` it is no throw at all but the drop
/// at the feet (`drop_from_slot`), which is what a tap of the key always
/// was -- no flight, no blow.
///
/// **Refused in silence**, as a blow is (`melee_attack`): nothing to throw,
/// a thing too heavy to throw, too soon after the last, a ringing head, a
/// body asleep or dead. Nothing leaves the pack for a refused throw, and a
/// mod that will not let a thing be dropped will not let it be thrown
/// (`item_dropped`): a throw is a drop at a distance.
///
/// What flies is the `Arrows` flight (`arrows::Arrows::throw`), and what it
/// lands as is the dropped stack it was, wear and all.
///
/// **It costs breath** (`breath::throw_effort`: the thing's blow times how
/// hard it was thrown), and thrown with less breath left than that it
/// leaves the hand at half the speed (`Fighter::exert`). The drop under
/// `DROPS_BELOW` costs nothing: it is not a throw.
pub(crate) fn throw(ctx: &Arc<Context>, handle: &Arc<players::PlayerHandle>, aim: [f32; 3], power: f32) {
    let power = if power.is_finite() { power.clamp(0.0, 1.0) } else { return };
    if power < primitive_shared::throwing::DROPS_BELOW {
        let slot = handle.state.lock().unwrap_or_else(|e| e.into_inner()).selected_slot;
        crate::drop_from_slot(ctx, handle, slot, false);
        return;
    }
    let (slot, block) = {
        let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.vitals.is_dead() || state.sleeping_in.is_some() || state.fight.may_throw(Instant::now()).is_err() {
            return;
        }
        let slot = state.selected_slot;
        let Some(block) = state.inventory.block_in(slot) else { return };
        (slot, block)
    };
    let Some(throw) = primitive_shared::throwing::throwable(block) else { return };
    if !crate::item_dropped(ctx, handle.id, block, 1) {
        return;
    }
    let now = Instant::now();
    let thrown = {
        let mut state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
        // Read again under the lock that takes it: the slot may have changed
        // while the mods were asked.
        if state.inventory.block_in(slot) != Some(block) {
            return;
        }
        // **The flight is built before anything leaves the hand**, and a
        // throw with none is refused like any other. This used to take the
        // knife out of the slot first and then ask `Flight::loose`, which
        // answers `None` for an aim of no length -- a zero aim is finite, so
        // nothing before it objected -- and the `if let` that would have put
        // the knife in the air did nothing: one packet deleted whatever was
        // in the hand, wear and all. Before `throws` too, so a refused throw
        // does not spend the arm's rest either.
        let (x, y, z) = state.position;
        let eye = (x, y + f64::from(primitive_shared::geometry::EYE_HEIGHT), z);
        let recovery = state.vitals.recovery();
        let cost = primitive_shared::breath::throw_effort(block, power);
        let tired = state.fight.breath_strength(now, recovery, cost);
        let speed = primitive_shared::throwing::speed_at(throw.speed, power) * tired;
        // **The stray is the server's roll** (`throwing::scattered`), up to
        // `SCATTER_DEGREES` at a whole throw and nothing at a weak one. The
        // client draws its own copy of the throw along the aim it sent
        // (`logic::arms::Arms::thrown`), and the thing lands where this one
        // goes: a block off at the far end of a pebble's reach, which is
        // what a stray is. Rolled before the arm is spent, as the flight is
        // built before: a refused throw rolls nothing worth keeping.
        let (out, round) = state.fight.aim_dice();
        let aim = primitive_shared::throwing::scattered((aim[0], aim[1], aim[2]), power, out, round);
        let Some(flight) = primitive_shared::archery::Flight::loose(eye, aim, speed) else {
            return;
        };
        if state.fight.throws(now).is_err() {
            return;
        }
        let wear = state.inventory.slots().get(slot).copied().flatten().map_or(0, |stack| stack.damage);
        if state.inventory.take_from(slot, 1) == 0 {
            return;
        }
        state.inventory_dirty = true;
        state.fight.spend_breath(now, recovery, cost);
        // Seen by everybody near: the arm whipped over (`Action::Throw`). It
        // was a `Strike`, which a spear in the hand turns into a thrust.
        state.gesture.made(primitive_shared::protocol::Action::Throw);
        (flight, wear, cost)
    };
    let (flight, wear, cost) = thrown;
    ctx.arrows.lock().unwrap_or_else(|e| e.into_inner()).throw(handle.id, block, wear, flight);
    crate::send_inventory(handle);
    handle.send(ServerMessage::Exerted { spent: cost });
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
            (!state.vitals.is_dead()).then_some(Body { id: h.id, feet: state.position, riding: state.riding })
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
            Event::Landed { at, into, shooter } => {
                // **And the animals hear it come down** -- «животные не
                // боятся стрел которые падают рядом с ними»: a shaft in the
                // turf beside a grazing deer lifts its head, and one at its
                // feet sends it off. See `animals::fright`.
                ctx.animals.lock().unwrap_or_else(|e| e.into_inner()).startle_near(primitive_shared::geometry::narrow(at), Some(shooter));
                broadcast_near(
                    ctx,
                    at,
                    ServerMessage::ArrowStruck { x: at.0 as f32, y: at.1 as f32, z: at.2 as f32, into: arrows_mod::heard(into) },
                );
            }
            Event::Fell { block, wear, at } => {
                ctx.items.lock().unwrap_or_else(|e| e.into_inner()).spawn_worn(block, 1, wear, at, (0.0, 0.0, 0.0), None, Instant::now());
            }
            Event::Player { arrow, block, shooter, victim, at, velocity } => {
                ctx.arrows.lock().unwrap_or_else(|e| e.into_inner()).remove(arrow);
                arrow_in_person(ctx, block, shooter, victim, at, velocity);
            }
            Event::Animal { arrow, block, shooter, animal, at, velocity } => {
                arrow_in_animal(ctx, arrow, block, shooter, animal, at, velocity);
            }
            Event::Thrown { block, wear, thrower, struck, at, velocity } => {
                thrown_lands(ctx, block, wear, thrower, struck, at, velocity);
            }
        }
    }
    // A stuck arrow is pulled out by a hand that reaches for it
    // (`crate::pick_up`); walking past it used to take it, into a pack that
    // had not asked. See `arrows::Arrows::pull_out`.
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

/// A thrown thing comes down: on a person, through the door every blow comes
/// in by (`strike_player_aimed`, the shield and all); on an animal, through
/// `Animals::strike_on`; on the world, with a sound -- and then it is a
/// dropped stack where it came to rest, as worn as it left the hand.
///
/// **What it is worth is its weight and its speed** (`throwing::thrown_damage`)
/// -- the speed it *arrived* at, so a stone at the end of a long lob lands
/// softer than one thrown flat across a few blocks -- and the same on a
/// person and an animal, as a punch is, but for a spear, which an animal
/// takes by its point (`throwing::thrown_at_animal`).
#[allow(clippy::too_many_arguments)]
fn thrown_lands(
    ctx: &Arc<Context>,
    block: BlockId,
    wear: u32,
    thrower: primitive_shared::protocol::PlayerId,
    struck: crate::logic::arrows::Struck,
    at: (f64, f64, f64),
    velocity: (f32, f32, f32),
) {
    use crate::logic::arrows::{Struck, INTO_FLESH, INTO_SHIELD};
    let damage = primitive_shared::throwing::thrown_damage(block, speed_of(velocity));
    // What it comes off with: off the world, the hop and skid of the blow
    // (`throwing::rebound_off`); off a body, nothing -- it falls at their feet.
    let mut off = (0.0, 0.0, 0.0);
    let lies = match struck {
        Struck::World { into, cell, off: rebound } => {
            broadcast_near(ctx, at, ServerMessage::ArrowStruck { x: at.0 as f32, y: at.1 as f32, z: at.2 as f32, into });
            hive_struck(ctx, block, damage, cell);
            off = rebound;
            at
        }
        // **Whatever it met, it comes down.** The two below used to `return`
        // when what it met was gone by the time the tick got to it -- the
        // person left, the animal killed by another blow this same tick --
        // and the thing thrown went with them: a knife thrown at a deer a
        // friend's arrow dropped first was never seen again.
        Struck::Player(victim) if ctx.registry.get(victim).is_none() => at,
        Struck::Animal(animal) if ctx.animals.lock().unwrap_or_else(|e| e.into_inner()).pose(animal).is_none() => at,
        Struck::Player(victim) => {
            let Some(handle) = ctx.registry.get(victim) else { return };
            let (feet, yaw) = {
                let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
                (state.position, state.yaw)
            };
            let part = primitive_shared::hit::person_part_at(at, feet, yaw);
            let cause = match ctx.registry.get(thrower) {
                Some(by) => format!("was struck down by {}", by.username),
                None => "was hit by something thrown".to_string(),
            };
            let landing = crate::strike_player_aimed(
                ctx,
                &handle,
                damage,
                &cause,
                crate::blow_of(Some(block)),
                Aimed { part: Some(part), held: Some(block), ..Aimed::from(behind(at, velocity)) },
            );
            crate::report_vitals(ctx, &handle, landing.outcome);
            let into = if landing.blocked { INTO_SHIELD } else { INTO_FLESH };
            broadcast_near(ctx, at, ServerMessage::ArrowStruck { x: at.0 as f32, y: at.1 as f32, z: at.2 as f32, into });
            // Off the body and at its feet, where a struck thing falls.
            (feet.0, feet.1 + 0.3, feet.2)
        }
        Struck::Animal(animal) => {
            let struck = {
                let mut animals = ctx.animals.lock().unwrap_or_else(|e| e.into_inner());
                let Some(pose) = animals.pose(animal) else { return };
                let part = primitive_shared::hit::animal_part_at(pose.species, at, pose.centre, pose.yaw, pose.half);
                let struck = animals.strike_on(
                    animal,
                    primitive_shared::geometry::narrow(behind(at, velocity)),
                    2.5,
                    // A spear by its point and its thrust, where everything
                    // else is the blow it was on a person
                    // (`throwing::thrown_at_animal`).
                    primitive_shared::throwing::thrown_at_animal(block, speed_of(velocity)),
                    0.0,
                    part,
                );
                (struck, part)
            };
            if !matches!(struck.0, crate::logic::animals::Struck::Missed) {
                broadcast_near(ctx, at, ServerMessage::ArrowStruck { x: at.0 as f32, y: at.1 as f32, z: at.2 as f32, into: INTO_FLESH });
                broadcast_near(ctx, at, ServerMessage::Flinch { player: None, entity: Some(animal), part: struck.1.index() as u8, blocked: false });
            }
            at
        }
    };
    let mut items = ctx.items.lock().unwrap_or_else(|e| e.into_inner());
    match struck {
        Struck::World { .. } => items.spawn_moving(block, 1, wear, lies, off, Instant::now()),
        _ => items.spawn_worn(block, 1, wear, lies, (0.0, 0.0, 0.0), None, Instant::now()),
    };
}

/// **A thing thrown at a wild hive** (`bees::thrown_at`): the combs it knocks
/// out fall at the hive's foot and the hive is left with what it still holds;
/// the swarm stings everybody within `SWARM_REACH` of the tree, the thrower
/// among them if they stand that near.
///
/// What the thing weighs and what it hurts are the two numbers the rule
/// reads, and both are already here: the weight is the pack's own, and the
/// damage is what the same throw would take off a body (`thrown_damage`), at
/// the speed it arrived at.
fn hive_struck(ctx: &Arc<Context>, thrown: BlockId, damage: f32, cell: (i32, i32, i32)) {
    use primitive_shared::bees;
    let Some(hive) = ctx.world.cached_block(cell.0, cell.1, cell.2).filter(|&b| bees::is_hive(b)) else {
        return;
    };
    let weather = ctx.sky.lock().unwrap_or_else(|e| e.into_inner()).weather();
    let air = crate::water_c_at(ctx, cell, weather);
    let smoked = crate::hive_is_smoked(ctx, cell, None);
    let hit = bees::thrown_at(hive, primitive_shared::types::block_weight(thrown), damage, smoked, air);
    if hit == bees::HiveHit::NONE {
        return;
    }
    if hit.combs > 0 {
        // The same hive, its bark kept (`bees::with_honey`), and only if it is
        // still the hive that was struck (`World::replace_block`).
        let left = bees::with_honey(hive, bees::honey_in(hive) - hit.combs);
        if ctx.world.replace_block(cell.0, cell.1, cell.2, hive, left) {
            ctx.metrics.block_edits.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            crate::broadcast_block(ctx, cell, left);
            crate::notify_mechanics(ctx, cell.0, cell.1, cell.2);
        }
        // **From the cell in front of the comb, so that it falls to the foot of
        // the tree.** A dropped thing is stopped by a hive's whole cell (the
        // collider of `geometry::block_box` is the cube, kept whole for the
        // aim), though the comb is drawn on one half of it: a comb spawned
        // inside the cell was pushed up out of the block and lay on the
        // hive's own roof, out of anybody's reach. The cell on the side away
        // from the bark is air on any hive a tree carries; where it is not,
        // the roof is what is left.
        let (away_x, away_z) = primitive_shared::types::hive_side(hive).step();
        let front = (cell.0 - away_x, cell.1, cell.2 - away_z);
        let open = ctx.world.cached_block(front.0, front.1, front.2).is_none_or(|b| !primitive_shared::types::is_collidable(b));
        let foot = if open {
            (f64::from(front.0) + 0.5, f64::from(cell.1) + 0.3, f64::from(front.2) + 0.5)
        } else {
            (f64::from(cell.0) + 0.5, f64::from(cell.1) + 1.2, f64::from(cell.2) + 0.5)
        };
        let mut items = ctx.items.lock().unwrap_or_else(|e| e.into_inner());
        for _ in 0..hit.combs {
            items.spawn(primitive_shared::types::BLOCK_HONEY, 1, foot, (0.0, 0.0, 0.0), None, Instant::now());
        }
    }
    if hit.stings == 0 {
        return;
    }
    let centre = (f64::from(cell.0) + 0.5, f64::from(cell.1) + 0.5, f64::from(cell.2) + 0.5);
    let reach = f64::from(bees::SWARM_REACH);
    for handle in ctx.registry.handles() {
        let near = {
            let state = handle.state.lock().unwrap_or_else(|e| e.into_inner());
            // From the middle of the body, not the feet: the swarm is round
            // the head.
            let (dx, dy, dz) = (state.position.0 - centre.0, state.position.1 + 0.9 - centre.1, state.position.2 - centre.2);
            dx * dx + dy * dy + dz * dz <= reach * reach
        };
        if near && crate::sting_player(&handle, hit.stings) {
            crate::send_health(&handle);
        }
    }
}

/// An arrow into an animal: where it went in, the blow, the paste, and the
/// arrow lodged in the animal -- to fall out where it falls.
fn arrow_in_animal(
    ctx: &Arc<Context>,
    arrow: primitive_shared::protocol::EntityId,
    block: BlockId,
    shooter: primitive_shared::protocol::PlayerId,
    animal: primitive_shared::protocol::EntityId,
    at: (f64, f64, f64),
    velocity: (f32, f32, f32),
) {
    use crate::logic::arrows::{BROKE, INTO_FLESH};
    let Some(head) = arms::arrow_head(block) else { return };
    let damage = arms::arrow_damage(head, speed_of(velocity));
    let doses = arms::arrow_doses(block);
    let poison = if doses > 0 { combat::POISON_SECONDS } else { 0.0 };
    // Where the archer stands, read before the animals are locked: a player's
    // state is never locked inside the animals' lock (`tick_arrows` reads the
    // bodies the same way round).
    let archer_at = ctx.registry.get(shooter).map(|h| h.state.lock().unwrap_or_else(|e| e.into_inner()).position);
    let (struck, part, lodged, fell) = {
        let mut animals = ctx.animals.lock().unwrap_or_else(|e| e.into_inner());
        let Some(pose) = animals.pose(animal) else {
            // **Gone since its step**: killed by something else this same
            // tick. The arrow met nothing, and falls where it was -- it used
            // to be taken out of the world without a trace.
            let gone = ctx.arrows.lock().unwrap_or_else(|e| e.into_inner()).take(arrow);
            if let Some(block) = gone {
                ctx.items.lock().unwrap_or_else(|e| e.into_inner()).spawn(block, 1, at, (0.0, 0.0, 0.0), None, Instant::now());
            }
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
        // **...and the herd hears it, and runs from the archer** -- «можно
        // расстрелять животное но стадо проигнорирует». The shot one runs
        // from the archer rather than from the shaft, and its kind within
        // hearing go after it, each a moment later; a killed one too, which
        // could alarm nobody once it was taken out of the living. See
        // `animals::fright`.
        if !matches!(struck, crate::logic::animals::Struck::Missed) {
            if let Some(feet) = archer_at {
                animals.shot_by(animal, pose.species, primitive_shared::geometry::narrow(at), shooter, primitive_shared::geometry::narrow(feet));
            }
        }
        let mut arrows = ctx.arrows.lock().unwrap_or_else(|e| e.into_inner());
        // **The arrow that kills falls out with the body**, or breaks on the
        // roll it would have had going in. It used to be asked to lodge, in
        // an animal `Animals::fell` had already taken out of the living --
        // which answered "broke" for every one: the arrow that brought a
        // deer down was the one arrow of the hunt that was never found.
        let killed = matches!(struck, crate::logic::animals::Struck::Killed { .. });
        let (lodged, fell) = if killed {
            (false, arrows.fall_out_of_the_dead(arrow))
        } else {
            (arrows.lodge(arrow, animal, &animals), None)
        };
        // A dose is spent in the animal; the arrow that falls out of it
        // later carries what is left.
        if doses > 0 && lodged {
            arrows.retype(arrow, arms::spend_dose(block));
        }
        let fell = fell.map(|whole| if doses > 0 { arms::spend_dose(whole) } else { whole });
        (struck, part, lodged, fell)
    };
    if let Some(whole) = fell {
        ctx.items.lock().unwrap_or_else(|e| e.into_inner()).spawn(whole, 1, at, (0.0, 0.0, 0.0), None, Instant::now());
    }
    if matches!(struck, crate::logic::animals::Struck::Missed) {
        return;
    }
    let into = if lodged || fell.is_some() { INTO_FLESH } else { BROKE };
    broadcast_near(ctx, at, ServerMessage::ArrowStruck { x: at.0 as f32, y: at.1 as f32, z: at.2 as f32, into });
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
            handle.send_frame(Arc::clone(&frame), &message);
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
#[path = "fight_field_tests.rs"]
mod field_tests;

#[cfg(test)]
#[path = "fight_tests.rs"]
mod tests;

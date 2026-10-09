//! What a player is good at: five traits of the person and six crafts.
//!
//! **Stored and grown, not yet worth anything.** Nothing in the game reads
//! a value here to make a player faster, a blow harder or a pot finer. The
//! rules of how a trait moves are settled first, as pure functions with
//! tests, so that when an effect is attached it is attached to numbers that
//! were collected honestly from the start -- and not to a meter introduced
//! on the same day as the thing it pays for, which nobody could judge.
//!
//! ## The shape of a trait
//!
//! Each one is a [`Skill`]: where it stands, the **floor** it cannot be
//! forgotten below, the **ceiling** practice approaches and never passes,
//! and how long it has gone unpractised.
//!
//! * **Growth** is a fraction of the distance left to the ceiling
//!   ([`grow`]): quick for a beginner, slow near the top, never over. A flat
//!   step a practice would make the last tenth cost what the first did,
//!   which is the "number goes up" CLAUDE.md warns against; a fraction of
//!   what is left makes mastery the long road it is.
//! * **Forgetting** ([`forget`]) begins only after a grace of
//!   [`GRACE_SECONDS`] without practice, and then halves what stands above
//!   the floor every [`HALF_LIFE_SECONDS`]. The grace is the decision: an
//!   evening spent on pottery must not cost the smith anything, or keeping
//!   two crafts up becomes a rota -- a chore. A month of play without
//!   touching one is a different matter, and that is what makes "nobody is
//!   good at everything" true without anybody being told they cannot be.
//! * **Seconds lived, not seconds of the clock.** [`Aptitudes::live`] is
//!   fed the time a player is actually in the world. Rejected: the world's
//!   clock, which runs while a player is away -- a holiday from a server
//!   would come back as a player who had unlearned their trade, which
//!   punishes absence rather than neglect.
//! * **Death** ([`after_death`]) takes a share of what stands above the
//!   floor: a quarter of the body's training ([`DEATH_LOSS_BODY`]), a tenth
//!   of what the hands and the head learned ([`DEATH_LOSS_LEARNED`]).
//!   Partly, as the owner asked: a death that wiped a craft would make the
//!   game's longest work the thing a fall into a ravine can take, and one
//!   that cost nothing would leave a trait the one thing dying never
//!   touches. The body loses more because it is the body that died.
//!
//! ## Where a player starts
//!
//! [`Aptitudes::rolled`] gives the five traits of the person a small
//! deviation each, **summing to nothing**: frail but a little sharper, or
//! the other way round, never better at everything. The deviation moves
//! the ceiling too, twice as far ([`CEILING_SPREAD`]) -- otherwise practice
//! would wash every player out to the same peak and the roll would be a
//! first-evening curiosity, where the owner asked for differences that
//! last. Seeded per world and per player ([`seed_for`]), so the same name
//! is a slightly different person on another server, and the same person
//! every time on this one.
//!
//! The six crafts are **not** rolled: they "grow only by practice", in the
//! owner's words, and a craft talent handed out at birth would be exactly
//! the thing those words rule out. A player's crafts differ from another's
//! by what each of them has done.
//!
//! ## Words, not numbers
//!
//! A trait is shown the way health is: as a word ([`word`]). The bands are
//! even fifths, so a word means the same distance from the next one
//! whichever trait it is said of.

use serde::{Deserialize, Serialize};

/// One trait. **Appended to, never reordered**: bincode stores a variant
/// by its index, and a saved profile is a list of these.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Aptitude {
    /// How fast they go on foot.
    Speed,
    /// How long they last before the body asks for a rest.
    Stamina,
    /// How quickly they understand: the bestiary and pondering lean on it.
    Intellect,
    /// How well they fight hand to hand.
    Combat,
    /// How true a throw or a shot goes.
    Accuracy,
    /// Knapping, grinding, dressing stone.
    Stone,
    /// Cutting, carving, joining wood.
    Wood,
    /// Shaping and firing clay.
    Clay,
    /// Casting, forging, smelting.
    Metal,
    /// Hides, leather, cordage and cloth.
    Leather,
    /// Cooking and keeping food.
    Food,
}

impl Aptitude {
    /// The five traits of the person. Rolled at birth; see the module docs.
    pub const PERSONAL: [Aptitude; 5] =
        [Aptitude::Speed, Aptitude::Stamina, Aptitude::Intellect, Aptitude::Combat, Aptitude::Accuracy];
    /// The six crafts. Grown only by practice.
    pub const CRAFTS: [Aptitude; 6] =
        [Aptitude::Stone, Aptitude::Wood, Aptitude::Clay, Aptitude::Metal, Aptitude::Leather, Aptitude::Food];
    pub const ALL: [Aptitude; 11] = [
        Aptitude::Speed,
        Aptitude::Stamina,
        Aptitude::Intellect,
        Aptitude::Combat,
        Aptitude::Accuracy,
        Aptitude::Stone,
        Aptitude::Wood,
        Aptitude::Clay,
        Aptitude::Metal,
        Aptitude::Leather,
        Aptitude::Food,
    ];

    pub fn is_craft(self) -> bool {
        Aptitude::CRAFTS.contains(&self)
    }

    /// What dying takes of the training above the floor. See
    /// [`DEATH_LOSS_BODY`].
    pub fn death_loss(self) -> f32 {
        match self {
            Aptitude::Speed | Aptitude::Stamina | Aptitude::Combat | Aptitude::Accuracy => DEATH_LOSS_BODY,
            _ => DEATH_LOSS_LEARNED,
        }
    }
}

/// Where a trait of the person starts before the roll moves it.
pub const PERSONAL_BASE: f32 = 0.3;
/// Where every craft starts: a person who has seen it done, no more.
pub const CRAFT_BASE: f32 = 0.1;
/// The ceiling of a trait of the person before the roll moves it. Short of
/// one so that a lucky roll has somewhere to go.
pub const PEAK: f32 = 0.85;
/// The largest deviation a roll gives one trait of the person. Small on
/// purpose: a word apart at most (a band is 0.2), so nobody is born unable.
pub const SPREAD: f32 = 0.08;
/// How much further the ceiling moves than the start. See the module docs
/// for why it moves at all.
pub const CEILING_SPREAD: f32 = 2.0;
/// What one ordinary practice closes of the distance to the ceiling.
///
/// About two hundred practices take a craft from [`CRAFT_BASE`] to two
/// thirds of the way up -- an evening's work for each of its first words,
/// weeks for its last.
pub const PRACTICE_RATE: f32 = 0.005;
/// The most one call to [`grow`] counts as. A caller -- or a mod -- handing
/// in a thousand is a bug, not a thousand practices.
pub const MAX_EFFORT: f32 = 10.0;
/// How long a trait can go unpractised before anything is forgotten: two
/// hours of play. See the module docs.
pub const GRACE_SECONDS: f32 = 2.0 * 3600.0;
/// After the grace, how long it takes to lose half of what stands above
/// the floor: twenty hours of play.
pub const HALF_LIFE_SECONDS: f32 = 20.0 * 3600.0;
/// The share of the training above the floor that dying takes from the
/// body's traits.
pub const DEATH_LOSS_BODY: f32 = 0.25;
/// ...and from the crafts and the intellect.
pub const DEATH_LOSS_LEARNED: f32 = 0.10;

/// One trait as it stands. All four numbers are kept rather than derived,
/// because the floor and ceiling come from a roll that cannot be repeated
/// once the seed's inputs change.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Skill {
    /// 0..=1. What the trait is.
    pub value: f32,
    /// What it cannot be forgotten or died below: where the player started.
    pub floor: f32,
    /// What practice approaches and never reaches.
    pub ceiling: f32,
    /// Seconds lived since it was last practised, up to [`GRACE_SECONDS`];
    /// at the grace it stops counting and forgetting runs instead. Capped
    /// because an `f32` that counts a year of play in twentieths of a
    /// second stops being able to add a twentieth.
    pub idle: f32,
}

impl Skill {
    /// A trait nobody has rolled or practised.
    pub fn base(kind: Aptitude) -> Skill {
        if kind.is_craft() {
            Skill { value: CRAFT_BASE, floor: CRAFT_BASE, ceiling: 1.0, idle: 0.0 }
        } else {
            Skill { value: PERSONAL_BASE, floor: PERSONAL_BASE, ceiling: PEAK, idle: 0.0 }
        }
    }

    /// In range, in order: `0 <= floor <= value <= ceiling <= 1`. A
    /// number that is not one at all puts the trait back to its base.
    fn sanitize(&mut self, kind: Aptitude) {
        if ![self.value, self.floor, self.ceiling, self.idle].iter().all(|v| v.is_finite()) {
            *self = Skill::base(kind);
            return;
        }
        self.floor = self.floor.clamp(0.0, 1.0);
        self.ceiling = self.ceiling.clamp(self.floor, 1.0);
        self.value = self.value.clamp(self.floor, self.ceiling);
        self.idle = self.idle.clamp(0.0, GRACE_SECONDS);
    }
}

/// One practice of `effort` (1 = one ordinary deliberate act done
/// properly). Closes [`PRACTICE_RATE`] of the distance left to the ceiling
/// per unit, and starts the grace again.
pub fn grow(skill: Skill, effort: f32) -> Skill {
    let effort = if effort.is_finite() { effort.clamp(0.0, MAX_EFFORT) } else { 0.0 };
    if effort == 0.0 {
        return skill;
    }
    // `1 - (1 - r)^effort` rather than `r * effort`: two half-practices
    // are worth exactly one whole one, so how a caller slices its effort
    // cannot change what is learned.
    let closed = 1.0 - (1.0 - PRACTICE_RATE).powf(effort);
    let value = skill.value + (skill.ceiling - skill.value).max(0.0) * closed;
    Skill { value: value.min(skill.ceiling), idle: 0.0, ..skill }
}

/// `seconds` more of life without practising this trait.
pub fn forget(skill: Skill, seconds: f32) -> Skill {
    if seconds.is_nan() || seconds <= 0.0 {
        return skill;
    }
    let idle = skill.idle + seconds;
    let past = (idle - GRACE_SECONDS).max(0.0);
    let idle = idle.min(GRACE_SECONDS);
    if past == 0.0 {
        return Skill { idle, ..skill };
    }
    let kept = 0.5f32.powf(past / HALF_LIFE_SECONDS);
    let value = skill.floor + (skill.value - skill.floor).max(0.0) * kept;
    Skill { value, idle, ..skill }
}

/// What a death leaves of a trait: `loss` of the training above the floor
/// is gone, and the grace starts again (being rebuilt is not neglect).
pub fn after_death(skill: Skill, loss: f32) -> Skill {
    let loss = loss.clamp(0.0, 1.0);
    let value = skill.floor + (skill.value - skill.floor).max(0.0) * (1.0 - loss);
    Skill { value, idle: 0.0, ..skill }
}

/// Every trait a player has. Empty and unrolled by default -- which is
/// what a profile saved before traits existed reads as, and what the
/// server rolls on that player's next join ([`Aptitudes::ensure`]).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Aptitudes {
    /// Whether the birth roll has been made. Its own flag rather than "the
    /// list is not empty", so a practice recorded before the roll -- by a
    /// test, or by a mod on the first tick -- cannot cost a player theirs.
    rolled: bool,
    /// Only the traits that differ from [`Skill::base`] need to be here;
    /// a missing one reads as its base. A list of pairs so a trait added
    /// later needs no new save format -- see `mind`.
    skills: Vec<(Aptitude, Skill)>,
}

impl Aptitudes {
    /// A new player's traits, rolled from `seed`. See the module docs.
    pub fn rolled(seed: u64) -> Aptitudes {
        let mut traits = Aptitudes::default();
        traits.ensure(seed);
        traits
    }

    pub fn is_rolled(&self) -> bool {
        self.rolled
    }

    /// Rolls the birth deviations if they have never been rolled. Answers
    /// whether it did, which is whether there is anything new to save.
    pub fn ensure(&mut self, seed: u64) -> bool {
        if self.rolled {
            return false;
        }
        for (kind, deviation) in Aptitude::PERSONAL.into_iter().zip(deviations(seed)) {
            let skill = self.entry(kind);
            skill.floor = PERSONAL_BASE + deviation;
            skill.ceiling = (PEAK + deviation * CEILING_SPREAD).min(1.0);
            skill.value = skill.value.max(skill.floor).min(skill.ceiling);
        }
        self.rolled = true;
        true
    }

    /// One trait as it stands.
    pub fn skill(&self, kind: Aptitude) -> Skill {
        self.skills.iter().find(|(k, _)| *k == kind).map(|(_, s)| *s).unwrap_or_else(|| Skill::base(kind))
    }

    /// One trait's value, 0..=1.
    pub fn value(&self, kind: Aptitude) -> f32 {
        self.skill(kind).value
    }

    fn entry(&mut self, kind: Aptitude) -> &mut Skill {
        let at = match self.skills.iter().position(|(k, _)| *k == kind) {
            Some(at) => at,
            None => {
                self.skills.push((kind, Skill::base(kind)));
                self.skills.len() - 1
            }
        };
        &mut self.skills[at].1
    }

    /// One practice of `kind`. See [`grow`].
    pub fn practise(&mut self, kind: Aptitude, effort: f32) {
        let skill = self.entry(kind);
        *skill = grow(*skill, effort);
    }

    /// `seconds` of life in the world: every trait not practised in that
    /// time edges towards forgetting. See [`forget`].
    pub fn live(&mut self, seconds: f32) {
        for (_, skill) in &mut self.skills {
            *skill = forget(*skill, seconds);
        }
    }

    /// A death. See [`after_death`].
    pub fn on_death(&mut self) {
        for (kind, skill) in &mut self.skills {
            *skill = after_death(*skill, kind.death_loss());
        }
    }

    /// Repairs what came off a file: each trait once, each number in range.
    pub fn sanitize(&mut self) {
        let mut seen = Vec::with_capacity(self.skills.len());
        self.skills.retain(|(kind, _)| {
            let first = !seen.contains(kind);
            seen.push(*kind);
            first
        });
        for (kind, skill) in &mut self.skills {
            skill.sanitize(*kind);
        }
    }
}

/// The five deviations of a birth roll, in [`Aptitude::PERSONAL`] order.
///
/// Drawn, centred so they **sum to zero**, and scaled so the largest is
/// between half of [`SPREAD`] and all of it. Centring is what makes the
/// traits compensate one another rather than merely vary; the scale keeps
/// the largest from being a rounding error in one roll and from passing
/// a word's width in another.
pub fn deviations(seed: u64) -> [f32; 5] {
    let mut state = seed;
    let mut unit = || (splitmix(&mut state) >> 40) as f32 / (1u64 << 24) as f32;
    let mut d = [0.0f32; 5];
    for x in &mut d {
        *x = unit() * 2.0 - 1.0;
    }
    let mean = d.iter().sum::<f32>() / d.len() as f32;
    for x in &mut d {
        *x -= mean;
    }
    let largest = d.iter().fold(0.0f32, |m, x| m.max(x.abs()));
    let size = SPREAD * (0.5 + 0.5 * unit());
    if largest > 0.0 {
        for x in &mut d {
            *x *= size / largest;
        }
    }
    d
}

/// The seed of one player's birth in one world.
///
/// The world's seed and the player's uuid both, so the same name is a
/// slightly different person on another server (the owner's "each
/// world starts the player with small random deviations") and always the
/// same person on this one.
pub fn seed_for(world_seed: u32, uuid: u128) -> u64 {
    let mut state = u64::from(world_seed) ^ (uuid as u64) ^ ((uuid >> 64) as u64).rotate_left(29);
    splitmix(&mut state)
}

fn splitmix(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// How a trait is said. Five even bands of the value; the interface
/// chooses the words, a ladder for the person and another for the crafts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Word {
    Poor,
    Fair,
    Good,
    Excellent,
    Superb,
}

impl Word {
    pub const ALL: [Word; 5] = [Word::Poor, Word::Fair, Word::Good, Word::Excellent, Word::Superb];
}

/// The word for a value. Not-a-number is the lowest word rather than a
/// panic: a value is shown, and a screen must never be what crashes.
pub fn word(value: f32) -> Word {
    match value {
        v if v >= 0.8 => Word::Superb,
        v if v >= 0.6 => Word::Excellent,
        v if v >= 0.4 => Word::Good,
        v if v >= 0.2 => Word::Fair,
        _ => Word::Poor,
    }
}

#[cfg(test)]
#[path = "aptitude_tests.rs"]
mod tests;

//! Where an animal was struck, and what that does to it.
//!
//! ## Why an animal has parts now
//!
//! A blow on a deer was a number off its health and a flinch, wherever it
//! landed: a spear in the haunch and a spear in the skull were the same
//! spear. So there was one way to hunt -- close in and hit it until it
//! stopped -- and nothing the hunter did with the crosshair mattered once
//! it was on the animal at all.
//!
//! Now the place is read off the shared box (`hit::animal_part`), and each
//! part asks something different of the hunter:
//!
//! * **the head** takes half again (`combat::HEAD_TAKES`) and stuns: the
//!   animal stands for [`DAZED_SECONDS`], which is the second arrow's
//!   chance -- the smallest target, for the best reward;
//! * **the legs** lame it, and the lameness stays: a deer with an arrow in
//!   its hind leg runs at a fraction of its pace (`pace`) and does not get
//!   far, which is the answer to "how do I catch a deer" that does not end
//!   with it over the next hill;
//! * **the forelegs** lame it too, and slow the blows it strikes with them
//!   (`strike_interval`): a boar that has been hit in the shoulder gores
//!   less often;
//! * **the body** bleeds: it takes a share of the blow again over
//!   [`BLEED_SECONDS`], so a deer struck in the flank that runs is a deer
//!   that is running out -- follow it.
//!
//! ## What this file may touch
//!
//! Its own `Wounds` on each animal, and the three questions `walk`, `think`
//! and `gore` ask of it. The models, the minds and the herd are the
//! animals' own, and the part map is `hit`'s: see the note there on the
//! one function a new model answers.

use primitive_shared::injury::Part;
use primitive_shared::protocol::{EntityId, PlayerId};

use super::{Animal, Animals, Struck};

/// How long a blow on the head leaves an animal standing, in seconds.
pub const DAZED_SECONDS: f32 = 1.5;
/// A blow on the head lighter than this, after the hide, only hurts: a
/// fist does not stun a boar.
pub const DAZES_FROM: f32 = 6.0;
/// How long a body wound bleeds, in seconds...
pub const BLEED_SECONDS: f32 = 8.0;
/// ...and what it takes over that time, as a share of the blow that opened
/// it (after the hide).
pub const BLEED_SHARE: f32 = 0.3;
/// How lame a leg blow makes an animal, per point of it after the hide, and
/// the most a body can be lamed.
pub const LAME_PER_POINT: f32 = 1.0 / 30.0;
pub const MOST_LAME: f32 = 0.8;
/// What a leg lame as badly as it gets takes off the pace: three quarters.
/// A deer at its worst runs at under half its speed -- slower than a
/// walking person, which is the point.
pub const LAME_SLOWS: f32 = 0.75;
/// How much longer between its blows an animal struck in the forelegs
/// waits, at the worst.
pub const FORE_SLOWS: f32 = 0.6;

/// Everything wrong with an animal's body, beyond its health.
#[derive(Debug, Clone, Copy, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Wounds {
    /// 0 sound .. `MOST_LAME`. **Never heals**: an animal that has been
    /// lamed is lame until it is dead or out of the world. A deer that
    /// walked it off in a minute would make the leg shot a delay rather
    /// than a decision.
    lame: f32,
    /// 0..1: how hurt the forelegs are, for the blows it strikes.
    fore: f32,
    /// Seconds left standing stunned.
    dazed_for: f32,
    /// Seconds of bleeding left, and health a second while it lasts.
    bleed_for: f32,
    bleed_rate: f32,
}

impl Wounds {
    pub fn is_dazed(&self) -> bool {
        self.dazed_for > 0.0
    }

    pub fn lame(&self) -> f32 {
        self.lame
    }

    pub fn is_bleeding(&self) -> bool {
        self.bleed_for > 0.0
    }

    /// What a blow that took `hurt` health (after the hide) leaves on `part`.
    pub fn take(&mut self, part: Part, hurt: f32) {
        if !hurt.is_finite() || hurt <= 0.0 {
            return;
        }
        match part {
            Part::Head => {
                if hurt >= DAZES_FROM {
                    self.dazed_for = self.dazed_for.max(DAZED_SECONDS);
                }
            }
            Part::Torso => {
                // The longer of two bleeds at the heavier rate: two cuts in
                // one flank are one flank bleeding harder, not twice as long.
                let rate = hurt * BLEED_SHARE / BLEED_SECONDS;
                self.bleed_rate = if self.bleed_for > 0.0 { self.bleed_rate.max(rate) } else { rate };
                self.bleed_for = BLEED_SECONDS;
            }
            Part::LeftArm | Part::RightArm => {
                self.lame = (self.lame + hurt * LAME_PER_POINT * 0.6).min(MOST_LAME);
                self.fore = (self.fore + hurt * LAME_PER_POINT).min(1.0);
            }
            Part::LeftLeg | Part::RightLeg => {
                self.lame = (self.lame + hurt * LAME_PER_POINT).min(MOST_LAME);
            }
        }
    }

    /// One tick: the daze wears off, the bleeding takes its share. Answers
    /// the health it took.
    pub fn step(&mut self, dt: f32) -> f32 {
        if !dt.is_finite() || dt <= 0.0 {
            return 0.0;
        }
        self.dazed_for = (self.dazed_for - dt).max(0.0);
        if self.bleed_for <= 0.0 {
            return 0.0;
        }
        let spent = dt.min(self.bleed_for);
        self.bleed_for -= spent;
        self.bleed_rate * spent
    }

    /// What its legs leave of its pace: nothing while it stands stunned.
    pub fn pace(&self) -> f32 {
        if self.is_dazed() {
            0.0
        } else {
            1.0 - LAME_SLOWS * self.lame
        }
    }

    /// How much longer it waits between blows.
    pub fn strike_interval(&self) -> f32 {
        1.0 + FORE_SLOWS * self.fore
    }
}

/// One tick of an animal's wounds, from `think`.
pub(super) fn tick(animal: &mut Animal, dt: f32) {
    let bled = animal.wounds.step(dt);
    animal.health -= bled;
}

/// What its wounds leave of its pace, for `walk`.
pub(super) fn pace(animal: &Animal) -> f32 {
    animal.wounds.pace()
}

/// Whether it is standing stunned, for `gore`: a dazed boar strikes nobody.
pub(super) fn dazed(animal: &Animal) -> bool {
    animal.wounds.is_dazed()
}

/// How much longer between its blows, for `gore`.
pub(super) fn strike_interval(animal: &Animal) -> f32 {
    animal.wounds.strike_interval()
}

/// Whether a wolf, a lion or anything else that goes round should go round
/// this victim rather than bite into the face of a shield.
///
/// **A pack animal does not bite a raised shield; it works round it.** A
/// wolf in front of a guard (inside `arms::GUARD_ARC_COS` of the way its
/// victim is facing) keeps off and circles to the side the shield is not
/// on, and bites when it gets there -- so a lone wolf against a shield is a
/// standoff the player has to turn to keep, and two wolves are one in front
/// and one behind. A boar does not: it charges the shield and knocks its
/// holder down (`fight::BOAR_SHOVE`).
pub(super) fn circles_the_guard(animal: &Animal, guards: &[(PlayerId, f32)], victim: PlayerId, at: (f32, f32, f32)) -> Option<f32> {
    if !animal.species.flanks() {
        return None;
    }
    let &(_, facing) = guards.iter().find(|(id, _)| *id == victim)?;
    let me = animal.at();
    let front = primitive_shared::hit::in_front(
        facing,
        primitive_shared::geometry::wide(at),
        primitive_shared::geometry::wide(me),
        primitive_shared::arms::GUARD_ARC_COS,
    );
    if !front {
        return None;
    }
    // Round the side it is already nearer, a quarter turn from where it is.
    let (dx, dz) = (me.0 - at.0, me.2 - at.2);
    let bearing = dz.atan2(dx);
    let (sin, cos) = facing.sin_cos();
    let side = if -sin * dx + cos * dz >= 0.0 { 1.0 } else { -1.0 };
    let round = bearing + side * 0.9;
    let radius = 3.5f32;
    let aim = (at.0 + round.cos() * radius, at.2 + round.sin() * radius);
    Some((aim.1 - me.2).atan2(aim.0 - me.0))
}

/// Where an animal is for a blow or an arrow to be judged against.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    pub species: primitive_shared::animals::Species,
    /// The middle of its box.
    pub centre: (f64, f64, f64),
    pub yaw: f32,
    /// `Species::half_extents` at its size: (across, up, along).
    pub half: (f32, f32, f32),
    /// A bird with its wings out (`Attitude::Flying`): an arrow meets its
    /// spread wings, not its folded ones (`flesh::lumps_aloft`).
    pub aloft: bool,
}

impl Animal {
    fn pose(&self) -> Pose {
        let (a, u, l) = self.species.half_extents();
        let size = self.size();
        // **The middle, not the feet**: `position` is the feet, and what a
        // client draws and aims at is the snapshot's point, which is half the
        // body's height up (`Animal::state`). A box centred on the feet would
        // put half the deer under the meadow and every arrow at its legs
        // into the turf.
        let centre = (self.position.0, self.position.1 + f64::from(self.frame().height * 0.5), self.position.2);
        Pose { species: self.species, centre, yaw: self.yaw, half: (a * size, u * size, l * size), aloft: self.wings_open() }
    }
}

impl Animals {
    /// Where a living animal is, for a blow or an arrow. `None` for one that
    /// is gone or already going down.
    pub fn pose(&self, id: EntityId) -> Option<Pose> {
        self.animals.iter().find(|a| a.id == id).map(Animal::pose)
    }

    /// The wounds on a living animal, for the tests and the log.
    pub fn wounds(&self, id: EntityId) -> Option<Wounds> {
        self.animals.iter().find(|a| a.id == id).map(|a| a.wounds)
    }

    /// The part a blow from `eye` along `dir` lands on.
    pub fn aimed_part(&self, id: EntityId, eye: (f64, f64, f64), dir: (f32, f32, f32)) -> Option<Part> {
        let pose = self.pose(id)?;
        let eye = (self.wrap.near(eye.0, primitive_shared::wrap::Row::of(eye.2), pose.centre.0), eye.1, eye.2);
        Some(primitive_shared::hit::animal_part_along(pose.species, eye, dir, pose.centre, pose.yaw, pose.half))
    }

    /// A blow on a named part: `strike_poisoned`, worth what the part is
    /// worth (`combat::on_part`), and leaving what the part leaves.
    pub fn strike_on(
        &mut self,
        id: EntityId,
        from: (f32, f32, f32),
        reach: f32,
        damage: f32,
        poison_seconds: f32,
        part: Part,
    ) -> Struck {
        let damage = primitive_shared::combat::on_part(part, damage);
        let struck = self.strike_poisoned(id, from, reach, damage, poison_seconds);
        if matches!(struck, Struck::Hurt) {
            if let Some(animal) = self.animals.iter_mut().find(|a| a.id == id) {
                let hurt = animal.species.hurt_by(damage);
                animal.wounds.take(part, hurt);
            }
        }
        struck
    }

    /// The nearest living animal a segment of an arrow's flight meets, and
    /// how far along it (0..1) -- passing over `except`, the horse under the
    /// one who shot it (`arrows::Body::riding`).
    ///
    /// **Its body, not its hit box** (`primitive_shared::flesh`): the hit box
    /// is nine tenths air on a deer, and an arrow that stopped there hung in
    /// the air beside it for as long as it lived. The hit box is asked first
    /// only because it is one box and the body is a dozen, and the body is
    /// inside it -- standing. A bird on the wing is two blocks across its
    /// spread wings and its hit box is the bird standing, so it is asked of
    /// its body alone.
    pub fn arrow_meets(&self, from: (f64, f64, f64), to: (f64, f64, f64), except: Option<EntityId>) -> Option<(EntityId, f32)> {
        self.animals
            .iter()
            .filter(|a| a.health > 0.0 && Some(a.id) != except)
            .filter_map(|a| {
                let pose = a.pose();
                if !pose.aloft {
                    primitive_shared::archery::segment_meets_turned_box(from, to, pose.centre, pose.yaw, pose.half)?;
                }
                primitive_shared::flesh::meets_posed(pose.species, from, to, pose.centre, pose.yaw, pose.half, pose.aloft).map(|t| (a.id, t))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// Turns an animal to face `yaw` and keeps it there, for a test that
    /// needs its flank towards the archer.
    #[cfg(test)]
    pub fn turn_for_test(&mut self, id: EntityId, yaw: f32) {
        if let Some(animal) = self.animals.iter_mut().find(|a| a.id == id) {
            animal.yaw = yaw;
            animal.wants_yaw = yaw;
        }
    }

    /// Which way each guarding player faces, replaced every tick. See
    /// `circles_the_guard`.
    pub fn guards(&mut self, guards: Vec<(PlayerId, f32)>) {
        self.guards = guards;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_leg_struck_is_a_leg_that_stays_lame_and_slows_the_run() {
        let mut wounds = Wounds::default();
        assert_eq!(wounds.pace(), 1.0);
        wounds.take(Part::LeftLeg, 24.0);
        let lame = wounds.pace();
        assert!(lame < 0.5, "an arrow in the leg left a deer running at {lame}");
        for _ in 0..600 {
            wounds.step(1.0);
        }
        assert_eq!(wounds.pace(), lame, "the leg healed in ten minutes");
    }

    #[test]
    fn a_blow_on_the_head_stuns_for_a_moment_and_a_tap_does_not() {
        let mut wounds = Wounds::default();
        wounds.take(Part::Head, 2.0);
        assert!(!wounds.is_dazed(), "a fist stunned a boar");
        wounds.take(Part::Head, 20.0);
        assert!(wounds.is_dazed());
        assert_eq!(wounds.pace(), 0.0, "a stunned animal walked");
        wounds.step(DAZED_SECONDS + 0.1);
        assert!(!wounds.is_dazed());
    }

    #[test]
    fn a_body_wound_bleeds_a_share_of_the_blow_and_then_stops() {
        let mut wounds = Wounds::default();
        wounds.take(Part::Torso, 30.0);
        let mut bled = 0.0;
        for _ in 0..200 {
            bled += wounds.step(0.1);
        }
        assert!((bled - 30.0 * BLEED_SHARE).abs() < 0.05, "a flank wound bled {bled}");
        assert!(!wounds.is_bleeding());
    }

    #[test]
    fn a_wolf_goes_round_a_raised_shield_and_a_boar_does_not() {
        use primitive_shared::animals::Species;
        let mut animals = Animals::new();
        let wolf = animals.spawn(Species::Wolf, (0.5, 40.0, 0.5)).expect("a wolf");
        let boar = animals.spawn(Species::Boar, (0.5, 40.0, 0.5)).expect("a boar");
        let at = (3.5, 40.0, 0.5);
        let of = |id| animals.animals.iter().find(|a| a.id == id).expect("spawned");
        // Facing the wolf with the shield up: it turns aside, not in.
        let heading = circles_the_guard(of(wolf), &[(1, std::f32::consts::PI)], 1, at).expect("the wolf bit into a shield");
        let straight_in = 0.0f32;
        assert!((heading - straight_in).abs() > 0.3, "the wolf's way round was straight at the shield");
        // Back turned, or no shield: it comes on.
        assert!(circles_the_guard(of(wolf), &[(1, 0.0)], 1, at).is_none(), "a wolf circled a back");
        assert!(circles_the_guard(of(wolf), &[], 1, at).is_none());
        // A boar charges the shield (and knocks its holder down; see `fight`).
        assert!(circles_the_guard(of(boar), &[(1, std::f32::consts::PI)], 1, at).is_none());
    }

    #[test]
    fn a_foreleg_struck_slows_the_blows() {
        let mut wounds = Wounds::default();
        wounds.take(Part::RightArm, 30.0);
        assert!(wounds.strike_interval() > 1.0);
        assert!(wounds.pace() < 1.0);
    }
}

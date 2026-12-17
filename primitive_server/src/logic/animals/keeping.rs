//! Kept animals: tending, the pen, the horse and its rider, the
//! saddlebags, the raids on a pen, and the herd file that outlives a
//! restart.
//!
//! A kept animal is the one kind the herd may not forget when nobody is
//! near, so everything about it has to survive being parked, being
//! saved and being loaded by a newer build -- which is why the file
//! format and its old versions live beside the rules that fill it.

use super::*;

/// How near somebody has to come to a parked flock for it to be put back in
/// the world, in blocks. **Well inside `DESPAWN_DISTANCE`**, so an animal
/// at the edge is not parked and unparked on alternate ticks as a player
/// paces about -- each of which is an entity appearing and vanishing on
/// every screen near it.
pub(super) const UNPARK_DISTANCE: f32 = 64.0;

/// How far off a raid on the pens starts, in blocks: outside the pen and
/// out of the lamplight, inside what a wolf can smell (`Species::awareness`).
pub(super) const RAID_DISTANCE: (f32, f32) = (14.0, 20.0);

/// The chance, at each of the spawner's tries through a night, that the
/// night's raid comes now. Rolled until it comes once, then not again until
/// the next night (`Animals::raided`): most nights, at a time nobody can
/// wait up for.
pub(super) const RAID_CHANCE: f32 = 0.05;

/// Near enough to put a hand on it, in blocks from the eye to the animal's
/// feet: a block reach and a body's width more, because an animal is not a
/// cell and a sheep's back is a metre from its feet.
pub(super) const TEND_REACH: f32 = 3.5;

/// Tame: a kept animal, counted against `MAX_KEPT` and never against the
/// wild's caps.
pub(super) fn is_kept(animal: &Animal) -> bool {
    animal.keep.is_some_and(|k| k.tame)
}

/// What a right click with something in hand did to a kept animal. See
/// `Animals::tend`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tended {
    /// It took the feed -- `tamed` if that was the feed that did it --
    /// `gentled` if it was the feed that made a horse willing to be tried
    /// (`husbandry::needs_breaking`).
    Fed { tamed: bool, gentled: bool },
    /// A saddle went on its back: the one in the hand is spent.
    Saddled,
    /// Saddlebags went on: the pair in the hand is spent.
    Bagged,
    /// Sheared: this much wool.
    Shorn(u32),
    /// A bowl of milk.
    Milked,
    /// Nothing happened, and this is why, as the code the player's client
    /// says in their language (`notice`).
    Refused(Notice),
}

/// What a knife on a horse's buckles came to. See `Animals::unbuckle`.
#[derive(Debug, Clone)]
pub enum Unbuckled {
    /// Its saddlebags came off, with this in them.
    Bags(primitive_shared::inventory::Inventory),
    /// Its saddle came off.
    Saddle,
    /// Nothing came off, and why.
    Refused(Notice),
}

/// A kept animal as the save file holds it: what it is, where, and what
/// people have made of it. **Not the whole `Animal`** -- a wolf's grudge, a
/// deer's thirst and a bird's nest are this minute's business and are born
/// fresh after a restart; what a player did to it is what has to last.
#[derive(serde::Serialize, serde::Deserialize)]
pub(super) struct KeptRecord {
    species: Species,
    position: (f64, f64, f64),
    yaw: f32,
    health: f32,
    growth: f32,
    birth_rest: f32,
    /// Its mother, as an index into the same file's list.
    mother: Option<u32>,
    keep: husbandry::Keeping,
    /// The world day it was parked on, if it was.
    parked_on: Option<f32>,
    /// A horse's saddle, bags and load, and how far its breaking got. See
    /// `HERD_FORMAT_VERSION` for why this is at the end.
    gear: Option<horse::Gear>,
}

/// **Two: the horse's gear went on the end of every record.** bincode writes
/// a struct field by field with no names, so a version-one file read as the
/// new shape would take the next animal's species for this one's gear. The
/// old shape is read and comes in with no gear, which is what every animal
/// in it had -- nothing was ever saddled before this.
/// Three keeps the V2 record layout and appends one (stallion, remaining
/// poison) pair per record. Old saves have neither piece of information.
// Four appends the loose animal's wind and wounds; neither a trip to
// the title screen nor saving while mounted is a night of recovery.
pub(super) const HERD_FORMAT_VERSION: u32 = 4;

#[derive(serde::Serialize, serde::Deserialize)]
pub(super) struct HerdFile {
    version: u32,
    /// The world day it was written on: what an animal that was in the world
    /// at the time counts its absence from.
    day: f32,
    animals: Vec<KeptRecord>,
}

/// Version one's record: `KeptRecord` before the horse. See
/// `HERD_FORMAT_VERSION`.
#[derive(serde::Deserialize)]
pub(super) struct KeptRecordV1 {
    species: Species,
    position: (f64, f64, f64),
    yaw: f32,
    health: f32,
    growth: f32,
    birth_rest: f32,
    mother: Option<u32>,
    keep: husbandry::Keeping,
    parked_on: Option<f32>,
}

#[derive(serde::Deserialize)]
pub(super) struct HerdFileV1 {
    #[allow(dead_code)]
    version: u32,
    day: f32,
    animals: Vec<KeptRecordV1>,
}

#[derive(serde::Deserialize)]
pub(super) struct HerdVersion {
    version: u32,
}

/// What a right click on a horse's back came to. See `Animals::mount`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Mounting {
    /// On, and riding: where the horse is, and what it has in it.
    Riding { body: horse::Mount, fettle: horse::Fettle, broke: bool },
    /// A gentled horse had them off (`husbandry::thrown`): where it stood.
    Thrown { at: (f64, f64, f64) },
    /// Not on, and why (`notice`).
    Refused(Notice),
}

impl Animals {
    /// A right click on animal `id` from a player whose eye is at `from`,
    /// with `held` in hand: feed, knife or bowl. What the item does to the
    /// pack is the caller's -- this file never sees a pack -- and it does it
    /// only on the answer this gives.
    pub fn tend(
        &mut self,
        id: EntityId,
        from: (f32, f32, f32),
        held: Option<primitive_shared::types::BlockId>,
    ) -> Tended {
        use primitive_shared::types::{block_kind, is_knife, BLOCK_BOWL};
        let Some(held) = held else {
            return Tended::Refused(Notice::NothingInHand);
        };
        if primitive_shared::types::is_tack(held) {
            return self.saddle_up(id, from, held);
        }
        // Her lamb, while it is still one: asked before the mutable borrow.
        let has_lamb = self
            .find(id)
            .and_then(|a| a.young)
            .and_then(|young| self.find(young))
            .is_some_and(|young| youth::is_young(young.growth));
        let Some(animal) = self.animals.iter_mut().find(|a| a.id == id) else {
            return Tended::Refused(Notice::AnimalGone);
        };
        let at = animal.at();
        let from = super::herd::beside(self.wrap, from, at.0);
        let (dx, dy, dz) = (at.0 - from.0, at.1 - from.1, at.2 - from.2);
        if (dx * dx + dy * dy + dz * dz).sqrt() > TEND_REACH + animal.species.width() * 0.5 {
            return Tended::Refused(Notice::TooFarAway);
        }
        if !husbandry::tameable(animal.species) {
            return Tended::Refused(Notice::CannotBeKept);
        }
        let tame = animal.keep.is_some_and(|k| k.tame);
        if is_knife(held) {
            if animal.species != Species::Sheep {
                return Tended::Refused(Notice::NothingToShear);
            }
            if !tame {
                return Tended::Refused(Notice::TameItFirst);
            }
            return match animal.keep.as_mut().and_then(|k| k.shear()) {
                Some(wool) => Tended::Shorn(wool),
                None => Tended::Refused(Notice::FleeceNotGrown),
            };
        }
        // A bowl, or a jug to carry the milk to a barrel in (`dairy`): the
        // ewe asks the same of both, and the pack decides what it became.
        if block_kind(held) == BLOCK_BOWL || primitive_shared::dairy::milks_into(held) {
            // A full jug is said before she is asked, so a full jug at her
            // does not spend the day's milking on nothing.
            if block_kind(held) != BLOCK_BOWL {
                if let Err(why) = primitive_shared::dairy::jug_after_milking(held) {
                    return Tended::Refused(why);
                }
            }
            if animal.species != Species::Sheep || youth::is_young(animal.growth) || !tame || !has_lamb {
                return Tended::Refused(Notice::OnlyEweGivesMilk);
            }
            return if animal.keep.as_mut().is_some_and(|k| k.milk(has_lamb)) {
                Tended::Milked
            } else {
                Tended::Refused(Notice::NoMilkYet)
            };
        }
        // **A wild horse will not eat from a hand it is running from.** The
        // approach is the taming: a horse sees a walker at fourteen blocks
        // and bolts (`Species::awareness`), and the player who reaches one
        // is the player who crept (`Gait`). A horse caught at the end of a
        // bolt by somebody who sprinted after it is still bolting.
        let wild = !animal.keep.is_some_and(|k| k.tame);
        if animal.species == Species::Horse && wild && animal.mind == Mind::Flee {
            return Tended::Refused(Notice::ShiesAway);
        }
        let fresh = animal.keep.is_none();
        let was_gentled = animal.keep.is_some_and(|k| k.gentled());
        let keep = animal.keep.get_or_insert_with(husbandry::Keeping::wild);
        match keep.feed(animal.species, held, at) {
            Ok(tamed) => {
                let gentled = keep.gentled() && !was_gentled;
                // Its head is in your hand: whatever it was wary of, it is
                // not now.
                animal.wary_for = 0.0;
                animal.threat_at = None;
                animal.target = None;
                if animal.mind != Mind::Flee {
                    animal.mind = Mind::Idle;
                }
                // **Her young comes with her**: see `keep_young_of`.
                let mother = tamed.then_some((animal.young, *keep));
                if let Some((young, mother)) = mother {
                    self.keep_young_of(young, mother);
                }
                Tended::Fed { tamed, gentled }
            }
            Err(refused) => {
                // Offered the wrong thing, a wild animal is still nobody's:
                // a keeping put on it only to be refused would be an animal
                // parked and saved for having been shown a plank.
                if fresh {
                    animal.keep = None;
                }
                Tended::Refused(match refused {
                    husbandry::Refused::Sated => Notice::NotHungry,
                    husbandry::Refused::NotItsFood => Notice::DoesNotEatThat,
                })
            }
        }
    }

    /// **Her young comes with her**: the young one at the side of a mother
    /// who has just become tame is kept as one born to her is
    /// (`Keeping::born_to`). A young one already grown, or kept already, is
    /// left as it is.
    ///
    /// A wild ewe met with a lamb at foot used to be tamed and the lamb not:
    /// it went on running from people, and she -- who keeps to her young
    /// before anything (`keep_family`, the last word every tick) -- stood in
    /// the field facing wherever it had bolted to and would not follow the
    /// grain a step. The lamb's flight was a neighbour's alarm besides, which
    /// is what set the flock going.
    pub(super) fn keep_young_of(&mut self, young: Option<EntityId>, mother: husbandry::Keeping) {
        let Some(young) = young.and_then(|young| self.animals.iter_mut().find(|a| a.id == young)) else {
            return;
        };
        if !youth::is_young(young.growth) || young.keep.is_some_and(|k| k.tame) {
            return;
        }
        young.keep = Some(husbandry::Keeping::born_to(&mother));
        young.target = None;
        young.threat_at = None;
        if young.mind == Mind::Flee {
            young.mind = Mind::Idle;
        }
    }

    /// Where kept animals left dung since the tick loop last asked.
    pub fn take_dung(&mut self) -> Vec<(f64, f64, f64)> {
        std::mem::take(&mut self.dung)
    }

    /// The haystacks kept animals ate from since the tick loop last asked,
    /// a cell a bite.
    pub fn take_hay_eaten(&mut self) -> Vec<(i32, i32, i32)> {
        std::mem::take(&mut self.hay_eaten)
    }

    /// What dead horses left on the ground since the tick loop last asked:
    /// see `Animals::spilled`.
    pub fn take_spilled(&mut self) -> Vec<Spilled> {
        std::mem::take(&mut self.spilled)
    }

    /// Who the monkeys robbed since the tick loop last asked, and which
    /// monkey did each: see `Animals::thefts`.
    pub fn take_thefts(&mut self) -> Vec<(PlayerId, EntityId)> {
        std::mem::take(&mut self.thefts)
    }

    /// Tells the animals whether it is raining, for the kept horses standing
    /// out in it. A setter for `carrying_fire`'s reason.
    pub fn rain(&mut self, raining: bool) {
        self.raining = raining;
    }

    /// A saddle or saddlebags held out to animal `id`: on, if it is a broken
    /// horse and not already wearing one.
    ///
    /// **Only on a tame horse.** A gentled one throws its rider still, and a
    /// saddle on a horse nobody can sit is a saddle a player has to take the
    /// word of the game for; the breaking is bareback, as it is.
    pub(super) fn saddle_up(&mut self, id: EntityId, from: (f32, f32, f32), held: primitive_shared::types::BlockId) -> Tended {
        let Some(animal) = self.animals.iter_mut().find(|a| a.id == id) else {
            return Tended::Refused(Notice::AnimalGone);
        };
        let at = animal.at();
        let from = super::herd::beside(self.wrap, from, at.0);
        let (dx, dy, dz) = (at.0 - from.0, at.1 - from.1, at.2 - from.2);
        if (dx * dx + dy * dy + dz * dz).sqrt() > TEND_REACH + animal.species.width() * 0.5 {
            return Tended::Refused(Notice::TooFarAway);
        }
        if animal.species != Species::Horse {
            return Tended::Refused(Notice::GoesOnAHorse);
        }
        if !animal.keep.is_some_and(|k| k.tame) {
            return Tended::Refused(Notice::BreakItFirst);
        }
        if youth::is_young(animal.growth) {
            return Tended::Refused(Notice::TooYoungToCarry);
        }
        let gear = animal.gear.get_or_insert_with(Default::default);
        if primitive_shared::types::block_kind(held) == primitive_shared::types::BLOCK_SADDLE {
            if gear.saddle {
                return Tended::Refused(Notice::AlreadySaddled);
            }
            gear.saddle = true;
            Tended::Saddled
        } else {
            if gear.bags.is_some() {
                return Tended::Refused(Notice::AlreadyBagged);
            }
            gear.bags = Some(primitive_shared::inventory::Inventory::new());
            Tended::Bagged
        }
    }

    /// **A knife on a horse's buckles**: its saddlebags off, or -- when it
    /// wears none -- its saddle. What the item does to the pack is the
    /// caller's; `takes` says whether the pack has room for the bags and
    /// everything in them, and is asked only when there are bags to take.
    ///
    /// ## Why a knife, and why the bags first
    ///
    /// The knife is already the tool for taking something *off* an animal --
    /// the fleece -- and a horse had nothing for it to do. A gesture of its
    /// own (the rein key and a click is the bags' door, `OpenBags`) would be
    /// one more thing to be told. The bags come first because they hang over
    /// the saddle: two clicks strip a horse, and one takes off only the load.
    ///
    /// ## Where the load goes
    ///
    /// **Into the player's pack with the bags, or the bags stay on.** Three
    /// ways were weighed. Bags that come off only when empty make unloading a
    /// chore of dragging every stack out first, for a rule with no decision
    /// in it. Bags that spill what will not fit on the ground would lose a
    /// load in the grass to a mis-click. So the bags come off whole when the
    /// pack can take them and all they hold, and otherwise they stay on and
    /// the player is told: nothing is lost, and nothing is a chore when there
    /// is room.
    pub fn unbuckle(
        &mut self,
        id: EntityId,
        from: (f32, f32, f32),
        takes: impl FnOnce(&primitive_shared::inventory::Inventory) -> bool,
    ) -> Unbuckled {
        let Some(animal) = self.animals.iter_mut().find(|a| a.id == id) else {
            return Unbuckled::Refused(Notice::AnimalGone);
        };
        let at = animal.at();
        let from = super::herd::beside(self.wrap, from, at.0);
        let (dx, dy, dz) = (at.0 - from.0, at.1 - from.1, at.2 - from.2);
        if (dx * dx + dy * dy + dz * dz).sqrt() > TEND_REACH + animal.species.width() * 0.5 {
            return Unbuckled::Refused(Notice::TooFarAway);
        }
        if animal.ride.is_some() {
            return Unbuckled::Refused(Notice::SomebodyOnIt);
        }
        let Some(gear) = animal.gear.as_mut() else {
            return Unbuckled::Refused(Notice::NothingToUnbuckle);
        };
        if let Some(bags) = &gear.bags {
            if !takes(bags) {
                return Unbuckled::Refused(Notice::PackCannotTakeBags);
            }
            return Unbuckled::Bags(gear.bags.take().expect("the bags were just there"));
        }
        if gear.saddle {
            gear.saddle = false;
            return Unbuckled::Saddle;
        }
        Unbuckled::Refused(Notice::NothingToUnbuckle)
    }

    /// A player at `from` getting on horse `id`.
    ///
    /// **Three answers, and the middle one is the breaking.** A tame horse
    /// stands for its rider. A gentled one -- fed enough, never sat on
    /// (`Keeping::gentled`) -- is tried: `husbandry::thrown` on the times it
    /// has been got on already, and a throw puts the rider on the ground and
    /// the horse off a few strides and unwilling for `SETTLE_SECONDS`. A horse
    /// that stays still under them is broken on the spot, and home is where
    /// it happened. Anything else refuses to be got near.
    pub fn mount(&mut self, id: EntityId, rider: PlayerId, from: (f32, f32, f32)) -> Mounting {
        if self.animals.iter().any(|a| a.ride.is_some_and(|r| r.rider == rider)) {
            return Mounting::Refused(Notice::AlreadyRiding);
        }
        let roll = self.rng.range(0.0, 1.0);
        let Some(animal) = self.animals.iter_mut().find(|a| a.id == id) else {
            return Mounting::Refused(Notice::AnimalGone);
        };
        if animal.species != Species::Horse {
            return Mounting::Refused(Notice::CannotRideThat);
        }
        let at = animal.at();
        let from = super::herd::beside(self.wrap, from, at.0);
        if (at.0 - from.0).hypot(at.2 - from.2) > horse::MOUNT_REACH + animal.species.width() * 0.5
            || (at.1 - from.1).abs() > 2.5
        {
            return Mounting::Refused(Notice::TooFarAway);
        }
        if animal.ride.is_some() {
            return Mounting::Refused(Notice::SomebodyOnIt);
        }
        if youth::is_young(animal.growth) {
            return Mounting::Refused(Notice::TooYoungToRide);
        }
        let Some(keep) = animal.keep.as_mut() else {
            return Mounting::Refused(Notice::GentleItFirst);
        };
        let mut broke = false;
        if !keep.tame {
            if !keep.gentled() {
                return Mounting::Refused(Notice::GentleItFirst);
            }
            if animal.settle_for > 0.0 {
                return Mounting::Refused(Notice::LetItSettle);
            }
            let gear = animal.gear.get_or_insert_with(Default::default);
            let attempt = gear.rides;
            gear.rides = gear.rides.saturating_add(1);
            if husbandry::thrown(attempt, roll) {
                animal.settle_for = husbandry::SETTLE_SECONDS;
                // Off a few strides, the way from the rider it threw, and
                // then it stands: a thrown rider is looking at a horse that
                // has not gone anywhere, which is what makes the next try
                // a decision rather than a chase.
                let away = (at.2 - from.2).atan2(at.0 - from.0);
                animal.mind = Mind::Flee;
                animal.wants_yaw = away;
                animal.next_thought = 1.2;
                return Mounting::Thrown { at: animal.position };
            }
            keep.break_in(at);
            broke = true;
        }
        // A broken mare's foal is kept with her, as a tamed ewe's lamb is
        // (`keep_young_of`): a foal left wild bolts from the rider and its
        // mother stands facing where it went (`keep_family`).
        if broke {
            let (young, mother) = (animal.young, animal.keep);
            if let Some(mother) = mother {
                self.keep_young_of(young, mother);
            }
        }
        let Some(animal) = self.animals.iter_mut().find(|a| a.id == id) else {
            return Mounting::Refused(Notice::AnimalGone);
        };
        let fettle = fettle_of(animal.keep.as_ref(), animal.gear.as_deref());
        let (x, y, z) = animal.position;
        // Convert the remaining fraction: the rider and the loose horse
        // have different gallop budgets, but changing seats is not rest.
        let wind = fettle.most_wind * (animal.stamina / animal.species.stamina_seconds()).clamp(0.0, 1.0);
        let body = horse::Mount::standing(x, y, z, animal.yaw, wind);
        animal.ride = Some(Ride { rider, body, reins: horse::Reins::SLACK, reins_age: 0.0, jump_for: 0.0 });
        animal.mind = Mind::Idle;
        animal.target = None;
        animal.velocity = (0.0, 0.0, 0.0);
        Mounting::Riding { body, fettle, broke }
    }

    /// Off horse `id`, if `rider` is the one on it. Answers where the horse
    /// stood.
    pub fn dismount(&mut self, id: EntityId, rider: PlayerId) -> Option<horse::Mount> {
        let animal = self.animals.iter_mut().find(|a| a.id == id)?;
        let ride = animal.ride.filter(|r| r.rider == rider)?;
        let cap = fettle_of(animal.keep.as_ref(), animal.gear.as_deref()).most_wind;
        animal.stamina = animal.species.stamina_seconds() * (ride.body.wind / cap.max(f32::EPSILON)).clamp(0.0, 1.0);
        animal.ride = None;
        animal.velocity = (0.0, 0.0, 0.0);
        animal.mind = Mind::Idle;
        animal.next_thought = 2.0;
        Some(ride.body)
    }

    /// The reins, from `rider`, for horse `id`. Ignored unless they are the
    /// one on it -- a passer-by's reins steer nothing.
    pub fn rein(&mut self, id: EntityId, rider: PlayerId, reins: horse::Reins) -> bool {
        let Some(ride) = self.animals.iter_mut().find(|a| a.id == id).and_then(|a| a.ride.as_mut()) else {
            return false;
        };
        if ride.rider != rider {
            return false;
        }
        ride.reins = reins.clamped();
        ride.reins_age = 0.0;
        if reins.jump {
            ride.jump_for = JUMP_LATCH;
        }
        true
    }

    /// The horse `rider` is on, where it is, and what it has in it.
    pub fn ridden_by(&self, rider: PlayerId) -> Option<(EntityId, horse::Mount, horse::Fettle)> {
        self.animals.iter().find_map(|a| {
            let ride = a.ride.filter(|r| r.rider == rider)?;
            Some((a.id, ride.body, fettle_of(a.keep.as_ref(), a.gear.as_deref())))
        })
    }

    /// Everybody on a horse, and which: the tick loop's list, for putting the
    /// riders on their saddles (`horses::tick`).
    pub fn riders(&self) -> Vec<(PlayerId, EntityId, horse::Mount)> {
        self.animals.iter().filter_map(|a| a.ride.map(|r| (r.rider, a.id, r.body))).collect()
    }

    /// A player went away: off whatever they were riding.
    pub fn forget_rider(&mut self, rider: PlayerId) {
        if let Some((id, _, _)) = self.ridden_by(rider) {
            self.dismount(id, rider);
        }
    }

    /// The saddlebags on horse `id`, if it wears a pair and is within reach
    /// of an eye at `from`: what `OpenBags` and every gesture at them ask.
    pub fn bags_within(&mut self, id: EntityId, from: (f32, f32, f32), reach: f32) -> Option<&mut primitive_shared::inventory::Inventory> {
        let animal = self.animals.iter_mut().find(|a| a.id == id)?;
        let at = animal.at();
        let from = super::herd::beside(self.wrap, from, at.0);
        if (at.0 - from.0).hypot(at.2 - from.2) > reach + animal.species.width() * 0.5 || (at.1 - from.1).abs() > 3.0 {
            return None;
        }
        animal.gear.as_mut()?.bags.as_mut()
    }

    /// Every horse in the world whose bags hold something `changing` would
    /// answer yes for, and where its bags are: the rot clock's list
    /// (`rot::Rot::pass`). Parked horses are not on it, as a chest in a chunk
    /// nobody has loaded is not.
    pub fn bags_to_age(
        &self,
        changing: impl Fn(&primitive_shared::inventory::Inventory) -> bool,
    ) -> Vec<(EntityId, (f32, f32, f32))> {
        self.animals
            .iter()
            .filter(|a| a.gear.as_ref().and_then(|g| g.bags.as_ref()).is_some_and(&changing))
            .map(|a| {
                let at = a.at();
                (a.id, (at.0, at.1 + 1.0, at.2))
            })
            .collect()
    }

    /// `edit` over the bags of each horse named, with what was sampled for
    /// it. Answers the horses whose bags changed.
    pub fn edit_bags<A>(
        &mut self,
        which: &[(EntityId, A)],
        mut edit: impl FnMut(&mut primitive_shared::inventory::Inventory, &A) -> bool,
    ) -> Vec<EntityId> {
        let mut changed = Vec::new();
        for (id, sampled) in which {
            let bags = self.animals.iter_mut().find(|a| a.id == *id).and_then(|a| a.gear.as_mut()).and_then(|g| g.bags.as_mut());
            if bags.is_some_and(|bags| edit(bags, sampled)) {
                changed.push(*id);
            }
        }
        changed
    }

    /// Puts a keeping and gear on an animal outright: scenarios and mods, for
    /// an animal somebody is meant to have kept already.
    pub fn put_keeping(&mut self, id: EntityId, keep: husbandry::Keeping, gear: Option<horse::Gear>) {
        if let Some(animal) = self.animals.iter_mut().find(|a| a.id == id) {
            animal.keep = Some(keep);
            animal.gear = gear.map(Box::new);
        }
    }

    /// What a horse wears and carries.
    pub fn gear(&self, id: EntityId) -> Option<horse::Gear> {
        self.find(id).and_then(|a| a.gear.as_deref().cloned())
    }

    /// Where horse `id` is. A dead or forgotten horse is nowhere.
    pub fn horse_at(&self, id: EntityId) -> Option<(f64, f64, f64)> {
        self.find(id).filter(|a| a.species == Species::Horse).map(|a| a.position)
    }

    /// What a horse is wearing, for tests.
    #[cfg(test)]
    pub fn gear_for_test(&mut self, id: EntityId) -> Option<&mut horse::Gear> {
        let animal = self.animals.iter_mut().find(|a| a.id == id)?;
        Some(animal.gear.get_or_insert_with(Default::default))
    }

    /// Whether this animal is its herd's stallion. Tests.
    #[cfg(test)]
    pub fn is_stallion(&self, id: EntityId) -> bool {
        self.find(id).is_some_and(|a| a.stallion)
    }

    /// Makes one its herd's stallion. Tests.
    #[cfg(test)]
    pub fn make_stallion_for_test(&mut self, id: EntityId) {
        if let Some(animal) = self.animals.iter_mut().find(|a| a.id == id) {
            animal.stallion = true;
        }
    }

    /// The days that went by, for every kept animal in the world: hunger,
    /// fleece, trust, condition and dung (`Keeping::winter_through`).
    /// **Grazing is asked of the ground under it and of the season**, so a
    /// pen on turf is half a flock's keep in summer and none in winter, and a
    /// pen on bare earth is none at all -- and **a haystack in reach is eaten
    /// from** when an animal is getting hungry, which is what a flock lives on
    /// in winter while nobody is there to feed it.
    pub(super) fn keep_the_kept(&mut self, world: &dyn BlockWorld, days: f32) {
        if days <= 0.0 {
            return;
        }
        self.manger_clock = self.manger_clock.wrapping_add(1);
        // A lump of days (a night slept through) always looks: the whole of
        // it is decided in this one call.
        let look = days > 0.01 || self.manger_clock.is_multiple_of(MANGER_LOOK_EVERY);
        let from_day = self.calendar.map(|today| today - days);
        let mut taken = std::collections::HashMap::new();
        for animal in &mut self.animals {
            let Some(keep) = animal.keep.as_mut() else {
                continue;
            };
            let (x, y, z) = animal.position;
            let grazing = world
                .block(x.floor() as i32, y.floor() as i32 - 1, z.floor() as i32)
                .is_some_and(is_pasture);
            let wants_hay = look
                && keep.tame
                && husbandry::eats_hay(animal.species)
                && keep.hunger + days >= husbandry::STACK_AFTER_DAYS;
            let stacks = if wants_hay { stacks_in_reach(world, animal.position, keep.home, &taken) } else { Vec::new() };
            let mut hay = stacks.iter().map(|&(_, left)| left).sum();
            let (dung, eaten) = keep.winter_through(animal.species, days, from_day, grazing, &mut hay);
            take_bites(&stacks, eaten, &mut taken, &mut self.hay_eaten);
            for _ in 0..dung {
                self.dung.push(animal.position);
            }
            // **A kept horse out in the rain** loses condition: see
            // `husbandry::EXPOSED_CONDITION_PER_DAY`. The sky over its head,
            // read from the cell its head is in; a roof anywhere above it is
            // shelter, a tree included -- which is the lean-to's argument for
            // a stable, not a rule against a wood.
            if self.raining && animal.species == Species::Horse && keep.tame {
                let head = (x.floor() as i32, y.floor() as i32 + 1, z.floor() as i32);
                if primitive_shared::pit::open_to_the_sky(|bx, by, bz| world.block(bx, by, bz), head) {
                    keep.exposed(days);
                }
            }
            if keep.forgotten() {
                animal.keep = None;
                shed_the_tack(animal, &mut self.spilled);
            }
        }
    }

    /// Puts parked animals back in the world when somebody comes near, with
    /// the days they were alone passed over them.
    ///
    /// **The absence counts as bare ground unless it is turf**, read off the
    /// cell it was left standing on: a flock parked in a meadow pen grazed
    /// while nobody watched. No dung is laid for the absence -- a week of
    /// pats landing in one tick is a pen buried the moment a player looks at
    /// it -- and that is the one thing a parked flock does differently from
    /// a watched one.
    pub(super) fn unpark(&mut self, world: &dyn BlockWorld, players: &[(PlayerId, (f32, f32, f32))]) {
        if self.parked.is_empty() || players.is_empty() {
            return;
        }
        // Bites already promised out of each stack this call, so two sheep
        // met again together do not both eat the stack's last bite.
        let mut parked_bites = std::collections::HashMap::new();
        // Snapshot when each ewe was milked before restoring any of them:
        // her lamb's ration must not depend on their order in the save.
        let until = self.calendar.unwrap_or_default() - self.days_pending;
        let milkings: std::collections::HashMap<_, _> = self.parked.iter().map(|(a, day)| (a, *day))
            .chain(self.animals.iter().map(|a| (a, until)))
            .filter_map(|(a, day)| Some((a.young?, day - a.keep?.since_milked)))
            .collect();
        let mut index = 0;
        while index < self.parked.len() {
            let at = self.parked[index].0.at();
            let (bx, by, bz) = (at.0.floor() as i32, at.1.floor() as i32, at.2.floor() as i32);
            let near = players.iter().any(|&(_, p)| (p.0 - at.0).hypot(p.2 - at.2) <= UNPARK_DISTANCE);
            // **Only onto ground that is there.** Put back over a chunk the
            // server has not loaded yet, it would fall through the world.
            let under = world.block(bx, by - 1, bz);
            if !near || under.is_none() || world.block(bx, by, bz).is_none() {
                index += 1;
                continue;
            }
            let (mut animal, since) = self.parked.swap_remove(index);
            if let Some(today) = self.calendar {
                // **Up to where the step's own days begin, and not to
                // today.** The days still pending (`days_pending`) are passed
                // over every animal in the world by `keep_the_kept` and
                // `raise_young` later in this same step -- this one included,
                // now that it is back -- so an absence counted to today was
                // the last of it lived twice: a flock met again after a jump
                // of the calendar came back doubly hungry, and with a stack
                // beside it ate that stack twice over.
                let away = (today - self.days_pending - since).max(0.0);
                let grazing = under.is_some_and(is_pasture);
                if let Some(keep) = animal.keep.as_mut() {
                    // **The stack by the pen fed it while nobody was there**,
                    // bite by bite through the absence exactly as a watched
                    // pen's would have (`Keeping::winter_through`): a flock
                    // left for the winter with hay beside it is a flock that
                    // was fed, and the stack is lower by what it ate.
                    //
                    // **And from the pen's stack, not only from the one it
                    // happened to freeze beside**: see `stacks_in_reach`.
                    // This is the call the two boxes were written for.
                    let stacks = if keep.tame && husbandry::eats_hay(animal.species) {
                        stacks_in_reach(world, animal.position, keep.home, &parked_bites)
                    } else {
                        Vec::new()
                    };
                    let mut hay = stacks.iter().map(|&(_, left)| left).sum();
                    let (_pats_nobody_saw, eaten) =
                        keep.winter_through(animal.species, away, Some(since), grazing, &mut hay);
                    take_bites(&stacks, eaten, &mut parked_bites, &mut self.hay_eaten);
                    if keep.forgotten() {
                        animal.keep = None;
                        shed_the_tack(&mut animal, &mut self.spilled);
                    }
                }
                if youth::is_young(animal.growth) {
                    let before = youth::strength(animal.growth);
                    let short = milkings.get(&animal.id).map_or(0.0, |&milked| {
                        ((milked + husbandry::MILK_EVERY_DAYS).min(until) - milked.max(since)).clamp(0.0, away)
                    });
                    let growth_days = away - short * (1.0 - husbandry::MILKED_LAMB_GROWTH);
                    animal.growth = (animal.growth + growth_days / youth::GROWN_DAYS).min(youth::GROWN);
                    animal.health += animal.species.health() * (youth::strength(animal.growth) - before);
                    if !youth::is_young(animal.growth) {
                        // The mare can still be parked, including when she
                        // is about to return later in this very loop.
                        if let Some(mother) = animal.mother.take() {
                            for parent in self.animals.iter_mut().chain(self.parked.iter_mut().map(|(a, _)| a)) {
                                if parent.id == mother && parent.young == Some(animal.id) {
                                    parent.young = None;
                                }
                            }
                        }
                    }
                }
                animal.birth_rest = (animal.birth_rest - away).max(0.0);
            }
            self.births.push((animal.id, at));
            self.animals.push(animal);
        }
    }

    /// **Something comes for the pens at night.** Once a night at most, at a
    /// random try (`RAID_CHANCE`), a hunter that lives in that country and
    /// eats what is kept is put down `RAID_DISTANCE` from one kept animal's
    /// home -- and from there it is an ordinary hungry wolf: it finds the
    /// flock by `survey`'s quarry, and it gets in or it does not.
    ///
    /// **What keeps it out is the pen, not a rule here.** Two blocks of wall
    /// is more than anything steps (`STEP_HEIGHT`), a fire inside keeps a
    /// wolf off as it does in the open (`FIRE_RADIUS`), and a flock grazing
    /// loose on its leash has no wall at all. A one-block wall is a step for
    /// the wolf and the sheep alike; a ring of stakes cuts the flock every
    /// time one of them is shoved against it (`stakes`), which makes it a pen
    /// that butchers what it keeps.
    ///
    /// Rejected: **a raid that always comes.** Then the pen is a tax paid in
    /// walls, and there is no night on which leaving the flock out is a bet
    /// that might come off.
    pub(super) fn raid_the_pens(&mut self, world: &dyn BlockWorld, night: bool) {
        let Some(today) = self.calendar else {
            return;
        };
        // Noon to noon: one number for the whole of one night.
        let this_night = (today + 0.5).floor() as i64;
        if !night || self.raided == Some(this_night) || self.rng.range(0.0, 1.0) >= RAID_CHANCE {
            return;
        }
        let homes: Vec<(Species, (f32, f32, f32))> = self
            .animals
            .iter()
            .filter_map(|a| a.keep.filter(|k| k.tame).and_then(|k| k.home).map(|home| (a.species, home)))
            .collect();
        let Some(&(prey, home)) = self.rng.pick(&homes) else {
            return;
        };
        self.raided = Some(this_night);
        self.raid(world, prey, home);
    }

    /// The raid itself: hunters of `prey` round `home`, as many as the
    /// smallest group of their kind. Split out so a test can send one.
    pub(super) fn raid(&mut self, world: &dyn BlockWorld, prey: Species, home: (f32, f32, f32)) -> Vec<EntityId> {
        let country = world.biome(home.0.floor() as i32, home.2.floor() as i32).unwrap_or(UNKNOWN_COUNTRY);
        let hunters: Vec<Species> = Species::ALL
            .iter()
            .copied()
            .filter(|h| h.is_predator() && h.hunts(prey) && h.lives_in(country) && !h.needs_trees())
            .collect();
        let Some(&hunter) = self.rng.pick(&hunters) else {
            return Vec::new();
        };
        let bearing = self.rng.range(0.0, std::f32::consts::TAU);
        let distance = self.rng.range(RAID_DISTANCE.0, RAID_DISTANCE.1);
        let (low, _) = primitive_shared::animals::group_size(hunter);
        let mut sent = Vec::new();
        for n in 0..low.max(1) {
            let heading = bearing + n as f32 * 0.3;
            let (x, z) = (home.0 + heading.cos() * distance, home.2 + heading.sin() * distance);
            let Some(ground) = surface_under(world, x, home.1 + 16.0, z) else {
                continue;
            };
            if fits(world, (f64::from(x), f64::from(ground as f32), f64::from(z)), hunter) {
                sent.extend(self.spawn(hunter, (x, ground as f32, z)));
            }
        }
        sent
    }

    /// **The night that is skipped, asked whether it would have found a
    /// sleeper.** `odds` is `animals::found_asleep_odds` for the place round
    /// the bed; rolled once, and if it comes up, the night's hunters are put
    /// down `SLEEPER_FOUND_DISTANCE` from the bed and their ids come back --
    /// an empty list is a night that passed quietly.
    ///
    /// **Why the night has to be asked at all.** It passes the moment
    /// everybody is asleep (`night_may_pass`), which in singleplayer is two
    /// and a half seconds after lying down, and no wolf walking about in the
    /// world can find anybody in that. Without this, the rule that a pack
    /// comes for a sleeper after dark (`think_hunter`'s `sleeper`) would only
    /// ever apply on a server where somebody else was still awake -- and
    /// sleeping in the open would be exactly as safe as sleeping behind a
    /// door for everyone playing alone.
    ///
    /// **They come in at once** (`FOUND_GRUDGE`), from two seconds' run
    /// away (`SLEEPER_FOUND_DISTANCE`): this is the attack the sleeper wakes
    /// to, not a pack that might wander up later.
    ///
    /// **What comes is whatever hunts at night here** (`shies_from_fire`: a
    /// wolf in the woods and meadows, a lion on the savanna), and in the
    /// smallest number that has the nerve to come at a standing person: two
    /// wolves (`needs_company`), one lion. Not the three a pen raid sends
    /// (`raid`): this is somebody who has just been woken with nothing in
    /// their hand, and a pair is a fight a spear can win or a fire can end.
    /// Where nothing hunts at night -- a beach, a desert, the high ground --
    /// nothing comes, and the night passes; the country is part of the bet.
    ///
    /// **Once a night.** A sleeper who was found, dealt with it and lay down
    /// again is not rolled for twice: whatever is still out there is out
    /// there for real, and comes or does not by its own rules.
    ///
    /// Rejected: *a pack spawned in the world when somebody lies down, left to
    /// find them on its own.* The night would have passed before it had
    /// taken a step. *Holding the night back while a sleeper is exposed*
    /// makes the bed stop working in the open, which is a rule and not a
    /// risk.
    pub fn find_the_sleeper(&mut self, world: &dyn BlockWorld, bed: (f32, f32, f32), odds: f32) -> Vec<EntityId> {
        let this_night = self.calendar.map(|today| (today + 0.5).floor() as i64);
        if this_night.is_some() && self.found_sleeper == this_night {
            return Vec::new();
        }
        if odds <= 0.0 {
            return Vec::new();
        }
        let roll = match self.sleeper_dice {
            Some(rigged) => rigged,
            None => self.rng.range(0.0, 1.0),
        };
        if roll >= odds {
            return Vec::new();
        }
        let country = world.biome(bed.0.floor() as i32, bed.2.floor() as i32).unwrap_or(UNKNOWN_COUNTRY);
        let hunters: Vec<Species> = Species::ALL
            .iter()
            .copied()
            .filter(|h| h.shies_from_fire() && h.is_hostile() && h.lives_in(country) && !h.needs_trees())
            .collect();
        let Some(&hunter) = self.rng.pick(&hunters) else {
            return Vec::new();
        };
        let count = if hunter.needs_company() { 2 } else { 1 };
        let bearing = self.rng.range(0.0, std::f32::consts::TAU);
        let mut sent = Vec::new();
        for n in 0..count {
            // The second a little round from the first, so the pair is a
            // pair and not one animal drawn twice -- and so `flank` has two
            // sides to work from.
            let heading = bearing + n as f32 * 0.7;
            let distance = self.rng.range(SLEEPER_FOUND_DISTANCE.0, SLEEPER_FOUND_DISTANCE.1);
            let (x, z) = (bed.0 + heading.cos() * distance, bed.2 + heading.sin() * distance);
            let Some(ground) = surface_under(world, x, bed.1 + 8.0, z) else {
                continue;
            };
            if fits(world, (f64::from(x), f64::from(ground as f32), f64::from(z)), hunter) {
                if let Some(id) = self.spawn(hunter, (x, ground as f32, z)) {
                    // Facing the bed, and coming: they came *for* it.
                    if let Some(animal) = self.animals.iter_mut().find(|a| a.id == id) {
                        animal.yaw = (bed.2 - z).atan2(bed.0 - x);
                        animal.wants_yaw = animal.yaw;
                        animal.angry_for = FOUND_GRUDGE;
                    }
                    sent.push(id);
                }
            }
        }
        if !sent.is_empty() {
            self.found_sleeper = this_night;
        }
        sent
    }

    /// Stops the spawner for good -- the meadow, the pens' raids and the
    /// water alike -- and the wild births, so a scenario has only the
    /// animals it put there. **The births too**, because a wild mare lured
    /// to a player's hand could foal there, and a wild foal bolts from people
    /// with its mother after it: forty blocks off, in one run in four.
    pub fn hold_spawning(&mut self) {
        self.next_spawn = f32::INFINITY;
        self.births_held = true;
    }

    /// Every roll the animals make from now on -- where one wanders, which
    /// way one bolts, how far up a monkey climbs -- taken from a stream that
    /// starts at `seed`, as `seeded` makes one: for a scenario that has to
    /// play the same way every run. See `Server::seed_dice`.
    pub fn reseed(&mut self, seed: u64) {
        self.rng = crate::logic::rng::Rng::seeded(seed);
    }

    /// Rigs `find_the_sleeper`'s roll to `dice` -- `None` rolls again. For
    /// a scenario: see `sleeper_dice`.
    pub fn set_sleeper_dice(&mut self, dice: Option<f32>) {
        self.sleeper_dice = dice;
    }

    /// Where every living one of `species` is. For a scenario.
    pub fn positions_of(&self, species: Species) -> Vec<(f32, f32, f32)> {
        self.animals.iter().filter(|a| a.species == species).map(|a| a.at()).collect()
    }

    /// Writes every kept animal -- in the world and parked -- to `herd.bin`
    /// beside the other saves, atomically, the way the carcasses are written.
    pub fn save_herd(&self, dir: &std::path::Path) -> std::io::Result<usize> {
        let day = self.calendar.unwrap_or(0.0);
        let kept: Vec<(&Animal, Option<f32>)> = self
            .animals
            .iter()
            .filter(|a| a.keep.is_some())
            .map(|a| (a, None))
            .chain(self.parked.iter().map(|(a, since)| (a, Some(*since))))
            .collect();
        let index_of = |id: EntityId| kept.iter().position(|(a, _)| a.id == id).map(|i| i as u32);
        let animals: Vec<KeptRecord> = kept
            .iter()
            .filter_map(|&(a, parked_on)| {
                Some(KeptRecord {
                    species: a.species,
                    position: a.position,
                    yaw: a.yaw,
                    health: a.health,
                    growth: a.growth,
                    birth_rest: a.birth_rest,
                    mother: a.mother.and_then(index_of),
                    keep: a.keep?,
                    parked_on,
                    gear: a.gear.as_deref().cloned(),
                })
            })
            .collect();
        let count = animals.len();
        let extras: Vec<_> = kept.iter().filter(|(a, _)| a.keep.is_some()).map(|(a, _)| (a.stallion, a.poison_for)).collect();
        let bodies: Vec<_> = kept.iter().filter(|(a, _)| a.keep.is_some()).map(|(a, _)| {
            let stamina = a.ride.map_or(a.stamina, |r| a.species.stamina_seconds()
                * (r.body.wind / fettle_of(a.keep.as_ref(), a.gear.as_deref()).most_wind.max(f32::EPSILON)).clamp(0.0, 1.0));
            (stamina, a.wounds)
        }).collect();
        let bytes = bincode::serialize(&(HerdFile { version: HERD_FORMAT_VERSION, day, animals }, extras, bodies))
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        std::fs::create_dir_all(dir)?;
        let final_path = dir.join("herd.bin");
        crate::stores::put(&final_path, &bytes)?;
        Ok(count)
    }

    /// Reads the kept animals back, **parked**: each comes into the world the
    /// first time somebody is near it (`unpark`), with the days since the
    /// save passed over it. A missing, unreadable or older file is a world
    /// with no kept animals -- the carcasses' bargain: losing a flock is bad,
    /// and refusing to open the world over it is worse.
    pub fn load_herd(&mut self, dir: &std::path::Path) -> std::io::Result<usize> {
        let bytes = match std::fs::read(dir.join("herd.bin")) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(0),
            Err(e) => return Err(e),
        };
        let Ok(version) = bincode::deserialize::<HerdVersion>(&bytes) else {
            return Ok(0);
        };
        let mut extras = Vec::new();
        let mut bodies = Vec::new();
        let file = match version.version {
            HERD_FORMAT_VERSION => match bincode::deserialize::<(HerdFile, Vec<(bool, f32)>, Vec<(f32, super::wounds::Wounds)>)>(&bytes) {
                Ok((file, saved, conditions)) if saved.len() == file.animals.len() && conditions.len() == saved.len() => {
                    extras = saved;
                    bodies = conditions;
                    file
                }
                _ => return Ok(0),
            },
            3 => match bincode::deserialize::<(HerdFile, Vec<(bool, f32)>)>(&bytes) {
                Ok((file, saved)) if saved.len() == file.animals.len() => {
                    extras = saved;
                    file
                }
                _ => return Ok(0),
            },
            2 => match bincode::deserialize::<HerdFile>(&bytes) {
                Ok(file) => file,
                Err(_) => return Ok(0),
            },
            // Before the horse: the same records with no gear on them.
            1 => match bincode::deserialize::<HerdFileV1>(&bytes) {
                Ok(old) => HerdFile {
                    version: HERD_FORMAT_VERSION,
                    day: old.day,
                    animals: old
                        .animals
                        .into_iter()
                        .map(|r| KeptRecord {
                            species: r.species,
                            position: r.position,
                            yaw: r.yaw,
                            health: r.health,
                            growth: r.growth,
                            birth_rest: r.birth_rest,
                            mother: r.mother,
                            keep: r.keep,
                            parked_on: r.parked_on,
                            gear: None,
                        })
                        .collect(),
                },
                Err(_) => return Ok(0),
            },
            _ => return Ok(0),
        };
        // Index in the file to the animal made for it, so the family can be
        // tied back up below. A record with a bad position is skipped, and
        // its lamb is simply motherless.
        let mut made: Vec<Option<EntityId>> = Vec::with_capacity(file.animals.len());
        for record in &file.animals {
            let (x, y, z) = record.position;
            if !x.is_finite() || !y.is_finite() || !z.is_finite() {
                made.push(None);
                continue;
            }
            let mut animal = self.make(record.species, primitive_shared::geometry::narrow(record.position));
            if let Some(&(stamina, wounds)) = bodies.get(made.len()) {
                if stamina.is_finite() { animal.stamina = stamina.clamp(0.0, animal.species.stamina_seconds()); }
                animal.wounds = wounds;
            }
            if let Some(&(stallion, poison)) = extras.get(made.len()) {
                animal.stallion = stallion && animal.species == Species::Horse;
                animal.poison_for = if poison.is_finite() { poison.max(0.0) } else { 0.0 };
            }
            animal.position = record.position;
            animal.yaw = record.yaw;
            animal.wants_yaw = record.yaw;
            animal.health = record.health.clamp(0.1, record.species.health());
            animal.growth = if record.growth.is_finite() { record.growth.clamp(0.0, youth::GROWN) } else { youth::GROWN };
            animal.birth_rest = record.birth_rest.max(0.0);
            animal.keep = Some(record.keep);
            // **The bags repaired as a pack is** (`Inventory::sanitize`): a
            // thing the game no longer has comes back as what it is now --
            // a barter stall packed on a horse is a chest. This was the one
            // store of carried things that read its inventory as it lay.
            animal.gear = record.gear.clone().map(|mut gear| {
                if let Some(bags) = gear.bags.as_mut() {
                    bags.sanitize();
                }
                Box::new(gear)
            });
            made.push(Some(animal.id));
            self.parked.push((animal, record.parked_on.unwrap_or(file.day)));
        }
        for (n, record) in file.animals.iter().enumerate() {
            let (Some(young), Some(Some(mother))) =
                (made[n], record.mother.and_then(|m| made.get(m as usize).copied()))
            else {
                continue;
            };
            for (animal, _) in &mut self.parked {
                if animal.id == young {
                    animal.mother = Some(mother);
                } else if animal.id == mother {
                    animal.young = Some(young);
                }
            }
        }
        Ok(made.iter().flatten().count())
    }

    /// Kept animals out of the world just now.
    pub fn parked_count(&self) -> usize {
        self.parked.len()
    }

    /// What people have made of one animal. Tests and mods.
    pub fn keeping(&self, id: EntityId) -> Option<husbandry::Keeping> {
        self.find(id).and_then(|a| a.keep)
    }

    /// Every kept animal in the world, and what it is. Tests.
    #[cfg(test)]
    pub fn kept(&self) -> Vec<(EntityId, Species, husbandry::Keeping)> {
        self.animals.iter().filter_map(|a| a.keep.map(|k| (a.id, a.species, k))).collect()
    }

    /// Puts a keeping on an animal outright. Tests only: a test about a
    /// pen should not have to spend a day and a half taming its flock.
    #[cfg(test)]
    pub fn keep_for_test(&mut self, id: EntityId, keep: husbandry::Keeping) {
        if let Some(animal) = self.animals.iter_mut().find(|a| a.id == id) {
            animal.keep = Some(keep);
        }
    }
}

/// Keeping animals: the lure, the home, the pen, parking, the save, and what a
/// kept flock gives. See `primitive_shared::husbandry` for the day rules, which
/// are tested there.
#[cfg(test)]
#[path = "husbandry_tests.rs"]
mod husbandry_tests;

#[cfg(test)]
#[path = "horse_tests.rs"]
mod horse_tests;

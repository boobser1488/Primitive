//! Arrows in the world: in the air, stuck in a tree, stuck in a deer.
//!
//! ## The shape of it
//!
//! An arrow is loosed by `lib::loose` (the pack gives one up, the bow wears a
//! point), flown here in `archery`'s fixed steps against the world, the
//! players and the animals, and ends one of four ways:
//!
//! * **in a block** -- it stays, point in, shaft out along the way it was
//!   going, until somebody reaches for it (`pull_out`) or the block goes --
//!   and it stays over a quit (`save`);
//! * **in an animal** -- it stays in the animal, moving with it, and falls
//!   to the ground where the animal falls;
//! * **in a person** -- it is spent on them (`lib::arrow_hit_player`) and
//!   drops at their feet, or on their shield;
//! * **lost** -- it fell out of the bottom of the world, or flew
//!   `archery::LONGEST_FLIGHT` into nothing.
//!
//! Every stop rolls the head's chance of breaking (`arms::Head::breaks`),
//! softer into wood and earth than into stone, so an arrow is a thing you
//! walk out and get back *most* of the time -- which is what makes a shot a
//! cost and not a free throw.
//!
//! ## A thrown thing is flown here too
//!
//! A stone, a stick or a knife thrown by hand (`throwing`, `fight::throw`)
//! is an `Arrow` whose `block` is not an arrow. It flies the same flight
//! against the same bodies, and it ends differently: **it never breaks**.
//! Into a block it comes back off the face (`throwing::comes_to_rest_off`) and
//! is a dropped stack there; into a body it lands its blow and falls at the
//! body's feet. Either way it is what it was, wear and all, and it is picked
//! up the way anything dropped is -- which is the whole of "and it can be
//! picked up again".
//!
//! **A knife or an axe that arrives hard enough into something it can bite
//! sticks** (`throwing::sticks`): it is stuck exactly as an arrow is, point
//! in and shaft out along its flight, pulled out by a hand, saved over a quit
//! -- with its wear, which an arrow has none of. It used to be "never
//! sticks", written down here as the rule; the player asked for the blade to
//! stand in the trunk, and the rule had been a way of not having the second
//! kind of stuck thing, not a reason against it. A blade that goes into stone
//! still comes back off it.
//!
//! Rejected: **a second collection beside this one, and a second entity
//! kind** (`EntityKind::Thrown`). Everything a thrown thing needs is already
//! here -- the fixed-step flight, the bodies it can meet, the shooter's own
//! body left out for its first moments, the cap, the snapshot -- and on the
//! client the shot this player made is paired with the server's copy of it
//! by exactly the code that pairs an arrow (`Entities::set_own_arrows`). A
//! second kind would be all of that twice, for a thing whose only
//! difference is where it ends up.
//!
//! ## Why stuck arrows are not dropped items
//!
//! A dropped item is its picture lying on the ground. An arrow in a tree is
//! at head height, pointing the way it flew. Both are taken the same way --
//! looked at and reached for (`ClientMessage::PickUp`, `crate::pick_up`) --
//! and the picture is the arrow's own (`EntityKind::Arrow`). What falls out
//! of a dead animal or off a shield *is* a dropped item: it is lying on the
//! ground, and it should look like it.

use primitive_shared::archery::{Flight, Landed};
use primitive_shared::arms;
use primitive_shared::protocol::{entity_id, EntityId, EntityKind, EntitySource, EntityState, Lodged, PlayerId};
use primitive_shared::types::BlockId;

use crate::logic::animals::Animals;
use crate::logic::falling::BlockWorld;

/// How long an arrow stays stuck in the world before it is gone, in seconds.
///
/// Ten minutes: twice a dropped stack's, because an arrow in a tree is
/// easier to lose track of than a stack at your feet and harder to miss
/// once you know where you shot. A server carrying every arrow ever shot
/// into a hillside would be carrying them for ever.
pub const STUCK_SECONDS: f32 = 600.0;

/// The most arrows the world keeps at once, stuck or flying. Past it, the
/// oldest stuck one goes -- a quiver's worth of arrows shot into a cliff by
/// somebody holding the button is a leak, not a feature.
pub const MOST_ARROWS: usize = 512;

/// How long the archer's own body is invisible to their arrow, in seconds.
/// Long enough to be well clear of it, short enough that an arrow shot
/// straight up comes down on the archer who shot it.
const OWN_BODY_SECONDS: f32 = 0.3;

/// How long after it stuck before a stuck arrow can be pulled out: long
/// enough to see it land.
const TAKE_AFTER: f32 = 0.6;

/// The chance of breaking is this much lower into something soft -- wood,
/// earth, sand, snow, flesh -- than into stone.
const SOFT_BREAKS: f32 = 0.5;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Where {
    Flying(Flight),
    /// Point in a block.
    Stuck { at: (f64, f64, f64), heading: (f32, f32, f32), cell: (i32, i32, i32) },
    /// Point in an animal, in its own frame: an offset from its middle and a
    /// heading, both turned by minus its yaw.
    InAnimal { animal: EntityId, offset: (f32, f32, f32), heading: (f32, f32, f32), at: (f64, f64, f64), world_heading: (f32, f32, f32) },
}

#[derive(Debug, Clone, Copy)]
pub struct Arrow {
    pub id: EntityId,
    /// Which arrow, paste and all.
    pub block: BlockId,
    pub shooter: PlayerId,
    /// The wear on it, for a thrown tool: carried through the air and onto
    /// the ground with it, so a thrown knife is not a mended one. Nought on
    /// every arrow.
    pub wear: u32,
    place: Where,
    /// Seconds since it stopped moving.
    still_for: f32,
}

impl Arrow {
    /// Whether its point is in a block -- a log, the ground, a carcass.
    #[cfg(test)]
    pub fn is_stuck(&self) -> bool {
        matches!(self.place, Where::Stuck { .. })
    }

    pub fn position(&self) -> (f64, f64, f64) {
        match self.place {
            Where::Flying(flight) => flight.at,
            Where::Stuck { at, .. } | Where::InAnimal { at, .. } => at,
        }
    }

    pub fn is_flying(&self) -> bool {
        matches!(self.place, Where::Flying(_))
    }

    pub fn state(&self) -> EntityState {
        let (at, velocity, stuck, lodged) = match self.place {
            Where::Flying(flight) => (flight.at, flight.velocity, false, None),
            Where::Stuck { at, heading, .. } => (at, heading, true, None),
            // Where it is in the animal, for the client to put it on the
            // part it went into as that part is drawn (`protocol::Lodged`);
            // `at` stays the server's word, for a client that has not got
            // the animal.
            Where::InAnimal { animal, offset, heading, at, world_heading } => (
                at,
                world_heading,
                true,
                Some(Lodged { animal, offset: [offset.0, offset.1, offset.2], heading: [heading.0, heading.1, heading.2] }),
            ),
        };
        EntityState {
            id: self.id,
            kind: EntityKind::Arrow {
                block: self.block,
                velocity: [velocity.0, velocity.1, velocity.2],
                stuck,
                shooter: self.shooter,
                lodged,
            },
            x: at.0,
            y: at.1,
            z: at.2,
        }
    }
}

/// A player's body, for an arrow to meet.
#[derive(Debug, Clone, Copy)]
pub struct Body {
    pub id: PlayerId,
    pub feet: (f64, f64, f64),
    /// **The horse under them**, which their own arrow and their own throw
    /// pass over for the whole flight. A horse is a box from its hooves to
    /// over its head, reaching nearly two blocks ahead of the saddle, so a
    /// shot from the saddle at anything near the forefeet -- the wolf at
    /// them -- went into the rider's own horse at once. Not only while the
    /// flight is young, as the archer's own body is: an arrow lobbed from a
    /// galloping horse comes down where the horse is going.
    pub riding: Option<EntityId>,
}

/// What an arrow did this tick, for the tick loop to act on: the bodies are
/// the tick loop's, and so are the sounds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Event {
    /// Into a person, at `at`, going `velocity`.
    Player { arrow: EntityId, block: BlockId, shooter: PlayerId, victim: PlayerId, at: (f64, f64, f64), velocity: (f32, f32, f32) },
    /// Into an animal.
    Animal { arrow: EntityId, block: BlockId, shooter: PlayerId, animal: EntityId, at: (f64, f64, f64), velocity: (f32, f32, f32) },
    /// Into the world: `into` as `ServerMessage::ArrowStruck` counts it.
    /// `shooter` is who loosed it, for the animals that hear it come down
    /// (`Animals::startle_near`).
    Landed { at: (f64, f64, f64), into: u8, shooter: PlayerId },
    /// Something that was holding an arrow let it go, and it is lying here now.
    /// `wear` is nought for an arrow and a blade's own for a thrown knife.
    Fell { block: BlockId, wear: u32, at: (f64, f64, f64) },
    /// A thrown thing (not an arrow) met a person, an animal or the world:
    /// `struck` says which, and it is out of the air already. The tick loop
    /// lands the blow and lays it down where it came to rest.
    Thrown { block: BlockId, wear: u32, thrower: PlayerId, struck: Struck, at: (f64, f64, f64), velocity: (f32, f32, f32) },
}

/// What a thrown thing met.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Struck {
    Player(PlayerId),
    Animal(EntityId),
    /// A block, with `into` as `ServerMessage::ArrowStruck` counts it (for
    /// the sound): what it comes to rest against, and the cell it met -- for
    /// a hive, which answers a hit (`bees::thrown_at`) -- and `off`, the
    /// velocity it comes off the face with (`throwing::rebound_off`).
    World { into: u8, cell: (i32, i32, i32), off: (f32, f32, f32) },
}

/// `ServerMessage::ArrowStruck::into`.
pub const INTO_WOOD: u8 = 0;
pub const INTO_GROUND: u8 = 1;
pub const INTO_FLESH: u8 = 2;
pub const INTO_SHIELD: u8 = 3;
pub const BROKE: u8 = 4;

#[derive(Default)]
pub struct Arrows {
    arrows: Vec<Arrow>,
    next: u64,
    /// The rolls for breaking come off this.
    seed: u64,
}

impl Arrows {
    pub fn new() -> Self {
        Arrows { arrows: Vec::new(), next: 0, seed: 0x9E37_79B9_7F4A_7C15 }
    }

    pub fn len(&self) -> usize {
        self.arrows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.arrows.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &Arrow> {
        self.arrows.iter()
    }

    pub fn states(&self) -> Vec<EntityState> {
        self.arrows.iter().map(Arrow::state).collect()
    }

    fn roll(&mut self) -> f32 {
        self.seed = self.seed.wrapping_add(1);
        primitive_shared::injury::roll(self.seed)
    }

    /// Puts an arrow in the air. Answers its id.
    pub fn loose(&mut self, shooter: PlayerId, block: BlockId, flight: Flight) -> EntityId {
        self.next += 1;
        let id = entity_id(EntitySource::Arrow, self.next);
        if self.arrows.len() >= MOST_ARROWS {
            if let Some(oldest) = self
                .arrows
                .iter()
                .enumerate()
                .filter(|(_, a)| !a.is_flying())
                .max_by(|a, b| a.1.still_for.total_cmp(&b.1.still_for))
                .map(|(i, _)| i)
            {
                self.arrows.swap_remove(oldest);
            }
        }
        self.arrows.push(Arrow { id, block, shooter, wear: 0, place: Where::Flying(flight), still_for: 0.0 });
        id
    }

    /// Puts a thrown thing in the air (`fight::throw`): `block` is what it is
    /// and `wear` what it had on it. Answers its id.
    pub fn throw(&mut self, thrower: PlayerId, block: BlockId, wear: u32, flight: Flight) -> EntityId {
        let id = self.loose(thrower, block, flight);
        if let Some(thrown) = self.arrows.iter_mut().find(|a| a.id == id) {
            thrown.wear = wear;
        }
        id
    }

    /// One tick of everything the arrows do: fly, follow the animals they
    /// are in, fall out of what went away, and age.
    ///
    /// `bodies` are the living players, `wind` is `raft::Wind::vector`.
    pub fn step(
        &mut self,
        dt: f32,
        wind: (f32, f32),
        world: &dyn BlockWorld,
        bodies: &[Body],
        animals: &Animals,
    ) -> Vec<Event> {
        let mut events = Vec::new();
        let mut gone = Vec::new();
        for index in 0..self.arrows.len() {
            let arrow = self.arrows[index];
            match arrow.place {
                Where::Flying(mut flight) => {
                    let shooter = arrow.shooter;
                    // The archer's own body is not there for the arrow's
                    // first moments (`OWN_BODY_SECONDS`).
                    let young = flight.age < OWN_BODY_SECONDS;
                    // ...and the horse under them is never (`Body::riding`).
                    let mount = bodies.iter().find(|b| b.id == shooter).and_then(|b| b.riding);
                    let landed = flight.fly(
                        dt,
                        wind,
                        |x, y, z| world.block(x, y, z),
                        |from, to| {
                            let person = bodies
                                .iter()
                                .filter(|b| b.id != shooter || !young)
                                .filter_map(|b| {
                                    let half = f64::from(primitive_shared::geometry::PLAYER_HALF_WIDTH);
                                    let lo = (b.feet.0 - half, b.feet.1, b.feet.2 - half);
                                    let hi = (b.feet.0 + half, b.feet.1 + f64::from(primitive_shared::geometry::PLAYER_HEIGHT), b.feet.2 + half);
                                    primitive_shared::archery::segment_meets_box(from, to, lo, hi).map(|t| (Target::Player(b.id), t))
                                })
                                .min_by(|a, b| a.1.total_cmp(&b.1));
                            let beast = animals.arrow_meets(from, to, mount).map(|(id, t)| (Target::Animal(id), t));
                            match (person, beast) {
                                (Some(p), Some(a)) => Some(if p.1 <= a.1 { p } else { a }),
                                (p, a) => p.or(a),
                            }
                        },
                    );
                    // **A thrown thing ends where it meets anything**: it never
                    // sticks and never breaks (see the module note).
                    if !arms::is_arrow(arrow.block) {
                        let thrown = |struck, at| Event::Thrown {
                            block: arrow.block,
                            wear: arrow.wear,
                            thrower: shooter,
                            struck,
                            at,
                            velocity: flight.velocity,
                        };
                        match landed {
                            None => self.arrows[index].place = Where::Flying(flight),
                            Some(Landed::Lost) => gone.push(index),
                            Some(Landed::Body { what: Target::Player(victim), at }) => {
                                events.push(thrown(Struck::Player(victim), at));
                                gone.push(index);
                            }
                            Some(Landed::Body { what: Target::Animal(animal), at }) => {
                                events.push(thrown(Struck::Animal(animal), at));
                                gone.push(index);
                            }
                            Some(Landed::Block { cell, at }) => {
                                let block = world.block(cell.0, cell.1, cell.2).unwrap_or(primitive_shared::types::BLOCK_AIR);
                                let into = into_what(block);
                                // In the wood the block really has, not at its
                                // cell's wall (`throwing::stuck_point`); a throw
                                // past a thin post's side does not stick.
                                let wood = primitive_shared::throwing::stuck_point(at, flight.velocity, cell, block, |dx, dy, dz| {
                                    world
                                        .block(cell.0 + dx, cell.1 + dy, cell.2 + dz)
                                        .unwrap_or(primitive_shared::types::BLOCK_AIR)
                                });
                                let sticks = primitive_shared::throwing::sticks_into(arrow.block, block, flight.speed());
                                if let (true, Some(at)) = (sticks, wood) {
                                    // **A blade goes in**, no breaking roll: it is
                                    // pulled out as it went in, wear and all.
                                    let speed = flight.speed().max(1e-3);
                                    let v = flight.velocity;
                                    events.push(Event::Landed { at, into, shooter });
                                    self.arrows[index].place =
                                        Where::Stuck { at, heading: (v.0 / speed, v.1 / speed, v.2 / speed), cell };
                                    self.arrows[index].still_for = 0.0;
                                } else {
                                    let rest = primitive_shared::throwing::comes_to_rest_off(at, flight.velocity, cell);
                                    let off = primitive_shared::throwing::rebound_off(arrow.block, block, at, flight.velocity, cell);
                                    events.push(thrown(Struck::World { into: heard(into), cell, off }, rest));
                                    gone.push(index);
                                }
                            }
                        }
                        continue;
                    }
                    match landed {
                        None => self.arrows[index].place = Where::Flying(flight),
                        Some(Landed::Lost) => gone.push(index),
                        Some(Landed::Body { what: Target::Player(victim), at }) => {
                            events.push(Event::Player {
                                arrow: arrow.id,
                                block: arrow.block,
                                shooter,
                                victim,
                                at,
                                velocity: flight.velocity,
                            });
                            gone.push(index);
                        }
                        Some(Landed::Body { what: Target::Animal(animal), at }) => {
                            events.push(Event::Animal {
                                arrow: arrow.id,
                                block: arrow.block,
                                shooter,
                                animal,
                                at,
                                velocity: flight.velocity,
                            });
                            // Kept flying in place until the tick loop says
                            // whether it lodged (`lodge`) or broke.
                            self.arrows[index].place = Where::Flying(Flight { at, ..flight });
                        }
                        Some(Landed::Block { cell, at }) => {
                            let block = world.block(cell.0, cell.1, cell.2).unwrap_or(primitive_shared::types::BLOCK_AIR);
                            let into = into_what(block);
                            let breaks = self.breaks(arrow.block, into);
                            events.push(Event::Landed { at, into: if breaks { BROKE } else { into }, shooter });
                            if breaks {
                                gone.push(index);
                            } else {
                                let speed = flight.speed().max(1e-3);
                                let v = flight.velocity;
                                self.arrows[index].place =
                                    Where::Stuck { at, heading: (v.0 / speed, v.1 / speed, v.2 / speed), cell };
                                self.arrows[index].still_for = 0.0;
                            }
                        }
                    }
                }
                Where::Stuck { at, cell, .. } => {
                    self.arrows[index].still_for += dt;
                    let holds = world.block(cell.0, cell.1, cell.2).is_none_or(primitive_shared::types::is_collidable);
                    if !holds {
                        events.push(Event::Fell { block: arrow.block, wear: arrow.wear, at });
                        gone.push(index);
                    } else if self.arrows[index].still_for > STUCK_SECONDS {
                        // An arrow in a tree is gone; a knife is not lost
                        // with it: it comes out and lies there, to last as
                        // long as anything dropped does.
                        if !arms::is_arrow(arrow.block) {
                            events.push(Event::Fell { block: arrow.block, wear: arrow.wear, at });
                        }
                        gone.push(index);
                    }
                }
                Where::InAnimal { animal, offset, heading, at, .. } => {
                    self.arrows[index].still_for += dt;
                    match animals.pose(animal) {
                        Some(pose) => {
                            let (sin, cos) = pose.yaw.sin_cos();
                            let turn = |v: (f32, f32, f32)| (v.0 * cos - v.2 * sin, v.1, v.0 * sin + v.2 * cos);
                            let o = turn(offset);
                            self.arrows[index].place = Where::InAnimal {
                                animal,
                                offset,
                                heading,
                                at: (pose.centre.0 + f64::from(o.0), pose.centre.1 + f64::from(o.1), pose.centre.2 + f64::from(o.2)),
                                world_heading: turn(heading),
                            };
                        }
                        // **Going down: it goes down with it**, to be laid
                        // into the carcass where it went in (`into_carcass`).
                        // It used to fall out onto the grass at the kill.
                        None if animals.is_falling(animal) => {}
                        // Dead with no carcass to lie in, or gone: it falls
                        // where the animal was.
                        None => {
                            events.push(Event::Fell { block: arrow.block, wear: arrow.wear, at });
                            gone.push(index);
                        }
                    }
                }
            }
        }
        gone.sort_unstable();
        gone.dedup();
        for index in gone.into_iter().rev() {
            self.arrows.swap_remove(index);
        }
        events
    }

    /// Whether an arrow of `block` breaks going into `into`. Rolled here, on
    /// the server's own seed.
    fn breaks(&mut self, block: BlockId, into: u8) -> bool {
        let Some(head) = arms::arrow_head(block) else { return true };
        let chance = if into == INTO_GROUND_HARD { head.breaks() } else { head.breaks() * SOFT_BREAKS };
        self.roll() < chance
    }

    /// The arrow that hit an animal goes into it, turned into its frame --
    /// or breaks, on the head's roll. Answers whether it lodged.
    pub fn lodge(&mut self, arrow: EntityId, animal: EntityId, animals: &Animals) -> bool {
        match animals.pose(animal) {
            Some(pose) => self.lodge_in(arrow, animal, pose),
            None => {
                self.remove(arrow);
                false
            }
        }
    }

    /// `lodge`, into an animal standing as `pose` -- which for the arrow that
    /// killed it is where it stood when the arrow arrived: it is already out
    /// of the living (`Animals::fell`), and goes down with this arrow in it.
    pub fn lodge_in(&mut self, arrow: EntityId, animal: EntityId, pose: crate::logic::animals::Pose) -> bool {
        let Some(index) = self.arrows.iter().position(|a| a.id == arrow) else { return false };
        let block = self.arrows[index].block;
        let Where::Flying(flight) = self.arrows[index].place else {
            self.arrows.swap_remove(index);
            return false;
        };
        if self.breaks(block, INTO_FLESH) {
            self.arrows.swap_remove(index);
            return false;
        }
        let (sin, cos) = (-pose.yaw).sin_cos();
        let turn = |v: (f32, f32, f32)| (v.0 * cos - v.2 * sin, v.1, v.0 * sin + v.2 * cos);
        let speed = flight.speed().max(1e-3);
        let heading = (flight.velocity.0 / speed, flight.velocity.1 / speed, flight.velocity.2 / speed);
        // The point goes in, as it goes into a log (`flesh::bitten`): it
        // used to stop on the hide, and the whole shaft was drawn outside.
        let at = primitive_shared::flesh::bitten(flight.at, flight.velocity);
        let offset = ((at.0 - pose.centre.0) as f32, (at.1 - pose.centre.1) as f32, (at.2 - pose.centre.2) as f32);
        self.arrows[index].place =
            Where::InAnimal { animal, offset: turn(offset), heading: turn(heading), at, world_heading: heading };
        self.arrows[index].still_for = 0.0;
        true
    }

    /// An arrow out of the world, whole: what it was, for the caller to lay
    /// on the ground.
    pub fn take(&mut self, arrow: EntityId) -> Option<BlockId> {
        let index = self.arrows.iter().position(|a| a.id == arrow)?;
        Some(self.arrows.swap_remove(index).block)
    }

    /// What an arrow is, changed where it is: a dose of paste spent in the
    /// animal it is lodged in.
    pub fn retype(&mut self, arrow: EntityId, block: BlockId) {
        if let Some(a) = self.arrows.iter_mut().find(|a| a.id == arrow) {
            a.block = block;
        }
    }

    /// **The arrows in a body that has come to rest go into its carcass**,
    /// where they went into the animal (`flesh::in_carcass`): stuck in the
    /// carcass's cell like a shaft in a log, pulled out the same way, and
    /// falling out when the cell no longer holds a body to hold them
    /// (`Where::Stuck`'s `holds`). Answers the ones on the side it lies on,
    /// pressed into the ground under it, with where to lay them -- the
    /// caller puts those on the grass beside it, as every arrow in a kill
    /// used to be.
    ///
    /// Rejected: **keeping them `InAnimal` on a carcass**. A carcass is a
    /// block, not an animal: it has no id an arrow could follow, is cut and
    /// rots by block changes, and a shaft stuck in a cell is already a thing
    /// the world knows how to keep, save, send and pull out.
    pub fn into_carcass(
        &mut self,
        animal: EntityId,
        species: primitive_shared::animals::Species,
        stage: usize,
        cell: (i32, i32, i32),
        quarter: u8,
    ) -> Vec<(BlockId, u32, (f64, f64, f64))> {
        let mut under = Vec::new();
        let floor = (f64::from(cell.0) + 0.5, f64::from(cell.1) + 0.3, f64::from(cell.2) + 0.5);
        self.arrows.retain_mut(|arrow| {
            let Where::InAnimal { animal: id, offset, heading, .. } = arrow.place else { return true };
            if id != animal {
                return true;
            }
            match primitive_shared::flesh::in_carcass(species, stage, offset, heading, cell, quarter) {
                Some((at, heading)) => {
                    arrow.place = Where::Stuck { at, heading, cell };
                    arrow.still_for = 0.0;
                    true
                }
                None => {
                    under.push((arrow.block, arrow.wear, floor));
                    false
                }
            }
        });
        under
    }

    /// Takes an arrow out of the world without a trace: spent on a person.
    pub fn remove(&mut self, arrow: EntityId) {
        self.arrows.retain(|a| a.id != arrow);
    }

    /// What the stuck arrow `id` is and where its shaft is, if it is stuck
    /// in a block and has been long enough to be seen there: what a hand
    /// reaching for it (`crate::pick_up`) is measured to. `None` for one in
    /// the air or in an animal -- an arrow in a deer is the deer's until it
    /// falls out of it.
    pub fn stuck(&self, id: EntityId) -> Option<(BlockId, (f64, f64, f64))> {
        self.arrows
            .iter()
            .find(|a| a.id == id && matches!(a.place, Where::Stuck { .. }) && a.still_for >= TAKE_AFTER)
            .map(|a| (a.block, a.position()))
    }

    /// **The middle of what stands out of the wood**, for a stuck spear: half
    /// its length (`throwing::SPEAR_LENGTH`) back from the point along the way
    /// it went in. The point is where `stuck` says the thing is, and a spear
    /// thrown into the ground stands a block up out of it -- a player reaching
    /// for the haft at the edge of a hand's reach was a block and more short
    /// of the point under the turf, and the server refused what the crosshair
    /// was on. The point itself for anything else, whose length is a hand's.
    pub fn stands_out_at(&self, id: EntityId) -> Option<(f64, f64, f64)> {
        let arrow = self.arrows.iter().find(|a| a.id == id)?;
        let Where::Stuck { at, heading, .. } = arrow.place else { return None };
        if !primitive_shared::types::is_weapon(arrow.block) {
            return Some(at);
        }
        let back = f64::from(primitive_shared::throwing::SPEAR_LENGTH) * 0.5;
        Some((at.0 - f64::from(heading.0) * back, at.1 - f64::from(heading.1) * back, at.2 - f64::from(heading.2) * back))
    }

    /// **Pulls the stuck arrow `id` out**, whole -- the breaking was rolled
    /// when it went in -- and answers what it was. See `stuck`.
    ///
    /// It used to come out of the tree by itself the moment a body walked
    /// within `TAKE_REACH` of it, into a pack that had not asked: a hunter
    /// crossing a glade picked up arrows they had not looked at. Now it is a
    /// hand on the shaft, the same as anything on the ground (`ClientMessage::PickUp`).
    pub fn pull_out(&mut self, id: EntityId) -> Option<BlockId> {
        self.pull_out_worn(id).map(|(block, _)| block)
    }

    /// The wear on the stuck thing `id`: nought for an arrow, a blade's own
    /// for a knife thrown into a tree. What the pack must be given back with
    /// it (`inventory.add_worn`), or a knife pulled from a trunk would come
    /// out mended.
    pub fn stuck_wear(&self, id: EntityId) -> u32 {
        self.arrows.iter().find(|a| a.id == id).map_or(0, |a| a.wear)
    }

    /// `pull_out`, with the wear it came out with.
    pub fn pull_out_worn(&mut self, id: EntityId) -> Option<(BlockId, u32)> {
        let index = self
            .arrows
            .iter()
            .position(|a| a.id == id && matches!(a.place, Where::Stuck { .. }) && a.still_for >= TAKE_AFTER)?;
        let taken = self.arrows.swap_remove(index);
        Some((taken.block, taken.wear))
    }

    /// **Writes every arrow stuck in a block**, atomically: what it is, who
    /// shot it, where its point is, which way it points, the cell holding it
    /// and how long it has been there -- so a volley into a hillside is still
    /// in the hillside after a quit, and ten minutes are counted from when it
    /// went in (`STUCK_SECONDS`).
    ///
    /// Not the arrows in the air, which are a second of flight, nor the ones
    /// in an animal: the wild animals are not kept, and an arrow in a deer
    /// that is not there tomorrow is an arrow that went with it.
    pub fn save(&self, dir: &std::path::Path) -> std::io::Result<usize> {
        std::fs::create_dir_all(dir)?;
        let arrows: Vec<SavedArrow> = self
            .arrows
            .iter()
            .filter_map(|a| match a.place {
                Where::Stuck { at, heading, cell } => Some(SavedArrow {
                    block: a.block,
                    shooter: a.shooter,
                    at,
                    heading,
                    cell,
                    still_for: a.still_for,
                    wear: a.wear,
                }),
                _ => None,
            })
            .collect();
        let count = arrows.len();
        let bytes = bincode::serialize(&ArrowsFile { version: ARROWS_FILE_VERSION, arrows })
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let final_path = dir.join("arrows.bin");
        crate::stores::put(&final_path, &bytes)?;
        Ok(count)
    }

    /// Reads them back, stuck where they were, under ids of this process.
    /// A missing, unreadable or newer file is no arrows -- see
    /// `items::Items::load` for the bargain, and the version read first for
    /// the same reason it is there.
    pub fn load(&mut self, dir: &std::path::Path) -> std::io::Result<usize> {
        let bytes = match std::fs::read(dir.join("arrows.bin")) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(0),
            Err(e) => return Err(e),
        };
        let version: Option<u32> = bytes.get(..4).and_then(|head| bincode::deserialize(head).ok());
        let file = match version {
            Some(ARROWS_FILE_VERSION) => match bincode::deserialize::<ArrowsFile>(&bytes) {
                Ok(file) => file,
                Err(_) => return Ok(0),
            },
            Some(ARROWS_FILE_VERSION_WITHOUT_WEAR) => match bincode::deserialize::<ArrowsFileV1>(&bytes) {
                Ok(old) => ArrowsFile {
                    version: ARROWS_FILE_VERSION,
                    arrows: old
                        .arrows
                        .into_iter()
                        .map(|a| SavedArrow {
                            block: a.block,
                            shooter: a.shooter,
                            at: a.at,
                            heading: a.heading,
                            cell: a.cell,
                            still_for: a.still_for,
                            wear: 0,
                        })
                        .collect(),
                },
                Err(_) => return Ok(0),
            },
            _ => return Ok(0),
        };
        let mut loaded = 0;
        for saved in file.arrows {
            let finite = [saved.at.0, saved.at.1, saved.at.2].iter().all(|v| v.is_finite()) && saved.still_for.is_finite();
            if !finite || !primitive_shared::types::is_known_block(saved.block) || self.arrows.len() >= MOST_ARROWS {
                continue;
            }
            self.next += 1;
            self.arrows.push(Arrow {
                id: entity_id(EntitySource::Arrow, self.next),
                block: saved.block,
                shooter: saved.shooter,
                wear: saved.wear,
                place: Where::Stuck { at: saved.at, heading: saved.heading, cell: saved.cell },
                still_for: saved.still_for.clamp(0.0, STUCK_SECONDS),
            });
            loaded += 1;
        }
        Ok(loaded)
    }

    /// An arrow put straight into a block, for a test or a scenario
    /// (`Server::stick_arrow`).
    pub fn stick(&mut self, shooter: PlayerId, block: BlockId, at: (f64, f64, f64), cell: (i32, i32, i32)) -> EntityId {
        self.next += 1;
        let id = entity_id(EntitySource::Arrow, self.next);
        self.arrows.push(Arrow { id, block, shooter, wear: 0, place: Where::Stuck { at, heading: (1.0, 0.0, 0.0), cell }, still_for: TAKE_AFTER });
        id
    }

    /// Fixes the breaking rolls, for a test that must know whether an arrow
    /// breaks.
    pub fn set_seed(&mut self, seed: u64) {
        self.seed = seed;
    }
}

/// The version `arrows.bin` is written at. See `Arrows::load`.
///
/// **Two, since a knife can be stuck in a tree** and a knife is worn: version
/// one had no wear because an arrow has none. Version one is still read --
/// a world saved with arrows in it keeps them -- with no wear on any of them.
const ARROWS_FILE_VERSION: u32 = 2;

/// The version before wear (`SavedArrowV1`).
const ARROWS_FILE_VERSION_WITHOUT_WEAR: u32 = 1;

#[derive(serde::Serialize, serde::Deserialize)]
struct ArrowsFile {
    version: u32,
    arrows: Vec<SavedArrow>,
}

/// One arrow stuck in a block, as `arrows.bin` holds it.
#[derive(serde::Serialize, serde::Deserialize)]
struct SavedArrow {
    block: BlockId,
    shooter: PlayerId,
    at: (f64, f64, f64),
    heading: (f32, f32, f32),
    cell: (i32, i32, i32),
    still_for: f32,
    /// A thrown blade's wear; nought on an arrow.
    wear: u32,
}

/// Version one of the file: the same, without the wear.
#[derive(serde::Serialize, serde::Deserialize)]
struct ArrowsFileV1 {
    version: u32,
    arrows: Vec<SavedArrowV1>,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct SavedArrowV1 {
    block: BlockId,
    shooter: PlayerId,
    at: (f64, f64, f64),
    heading: (f32, f32, f32),
    cell: (i32, i32, i32),
    still_for: f32,
}

/// What a flight met: a person or an animal.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Target {
    Player(PlayerId),
    Animal(EntityId),
}

/// Stone, ore, brick: the hard things an arrow breaks on at the head's full
/// chance. Counted apart from `INTO_GROUND` so the sound can still be the
/// earth's.
const INTO_GROUND_HARD: u8 = 5;

/// What a block is to an arrow's point: wood, soft ground, or hard.
fn into_what(block: BlockId) -> u8 {
    use primitive_shared::blocks::{definition, Work};
    match definition(block).work {
        Work::Wood | Work::Plant => INTO_WOOD,
        Work::Ground => INTO_GROUND,
        Work::Stone => INTO_GROUND_HARD,
        Work::Any => INTO_GROUND,
    }
}

/// `into` as the client hears it: a hard block sounds like the ground.
pub fn heard(into: u8) -> u8 {
    if into == INTO_GROUND_HARD {
        INTO_GROUND
    } else {
        into
    }
}

#[cfg(test)]
#[path = "arrows_tests.rs"]
mod tests;

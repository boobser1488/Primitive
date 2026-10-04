//! Arrows in the world: in the air, stuck in a tree, stuck in a deer.
//!
//! ## The shape of it
//!
//! An arrow is loosed by `lib::loose` (the pack gives one up, the bow wears a
//! point), flown here in `archery`'s fixed steps against the world, the
//! players and the animals, and ends one of four ways:
//!
//! * **in a block** -- it stays, point in, shaft out along the way it was
//!   going, until somebody walks up to it (`take_near`) or the block goes;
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
//! ## Why stuck arrows are not dropped items
//!
//! A dropped item is a spinning cube of its picture lying on the ground,
//! picked up by walking over it. An arrow in a tree is at head height,
//! pointing the way it flew, and is picked up by walking up to the tree.
//! The pick-up rule is the item's (`items::PICKUP_RANGE`'s distance to the
//! body), and the picture is its own (`EntityKind::Arrow`). What falls out of
//! a dead animal or off a shield *is* a dropped item: it is lying on the
//! ground, and it should look like it.

use primitive_shared::archery::{Flight, Landed};
use primitive_shared::arms;
use primitive_shared::protocol::{entity_id, EntityId, EntityKind, EntitySource, EntityState, PlayerId};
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

/// How close a body has to come to a stuck arrow to take it: the dropped
/// stack's reach, to the body's box.
const TAKE_REACH: f64 = 1.4;
/// ...and how long after it stuck before it can be: long enough to see it
/// land.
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
    place: Where,
    /// Seconds since it stopped moving.
    still_for: f32,
}

impl Arrow {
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
        let (at, velocity, stuck) = match self.place {
            Where::Flying(flight) => (flight.at, flight.velocity, false),
            Where::Stuck { at, heading, .. } => (at, heading, true),
            Where::InAnimal { at, world_heading, .. } => (at, world_heading, true),
        };
        EntityState {
            id: self.id,
            kind: EntityKind::Arrow {
                block: self.block,
                velocity: [velocity.0, velocity.1, velocity.2],
                stuck,
                shooter: self.shooter,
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
    Landed { at: (f64, f64, f64), into: u8 },
    /// Something that was holding an arrow let it go, and it is lying here now.
    Fell { block: BlockId, at: (f64, f64, f64) },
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
        self.arrows.push(Arrow { id, block, shooter, place: Where::Flying(flight), still_for: 0.0 });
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
                            let beast = animals.arrow_meets(from, to).map(|(id, t)| (Target::Animal(id), t));
                            match (person, beast) {
                                (Some(p), Some(a)) => Some(if p.1 <= a.1 { p } else { a }),
                                (p, a) => p.or(a),
                            }
                        },
                    );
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
                            events.push(Event::Landed { at, into: if breaks { BROKE } else { into } });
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
                        events.push(Event::Fell { block: arrow.block, at });
                        gone.push(index);
                    } else if self.arrows[index].still_for > STUCK_SECONDS {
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
                        // Dead, or gone: it falls where the animal was.
                        None => {
                            events.push(Event::Fell { block: arrow.block, at });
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
        let Some(index) = self.arrows.iter().position(|a| a.id == arrow) else { return false };
        let block = self.arrows[index].block;
        let (Some(pose), Where::Flying(flight)) = (animals.pose(animal), self.arrows[index].place) else {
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
        let at = flight.at;
        let offset = ((at.0 - pose.centre.0) as f32, (at.1 - pose.centre.1) as f32, (at.2 - pose.centre.2) as f32);
        self.arrows[index].place =
            Where::InAnimal { animal, offset: turn(offset), heading: turn(heading), at, world_heading: heading };
        self.arrows[index].still_for = 0.0;
        true
    }

    /// What an arrow is, changed where it is: a dose of paste spent in the
    /// animal it is lodged in.
    pub fn retype(&mut self, arrow: EntityId, block: BlockId) {
        if let Some(a) = self.arrows.iter_mut().find(|a| a.id == arrow) {
            a.block = block;
        }
    }

    /// Takes an arrow out of the world without a trace: spent on a person.
    pub fn remove(&mut self, arrow: EntityId) {
        self.arrows.retain(|a| a.id != arrow);
    }

    /// The stuck arrows a body at `feet` is close enough to take, taken out
    /// of the world. The caller puts them in the pack and gives back
    /// (`put_back`) what does not fit.
    pub fn take_near(&mut self, feet: (f64, f64, f64)) -> Vec<Arrow> {
        let half = f64::from(primitive_shared::geometry::PLAYER_HALF_WIDTH);
        let top = f64::from(primitive_shared::geometry::PLAYER_HEIGHT);
        let near = |at: (f64, f64, f64)| {
            let dx = (at.0 - feet.0).abs() - half;
            let dz = (at.2 - feet.2).abs() - half;
            let dy = if at.1 < feet.1 { feet.1 - at.1 } else { (at.1 - (feet.1 + top)).max(0.0) };
            let (dx, dz) = (dx.max(0.0), dz.max(0.0));
            dx * dx + dy * dy + dz * dz <= TAKE_REACH * TAKE_REACH
        };
        let mut taken = Vec::new();
        self.arrows.retain(|a| {
            let takes = matches!(a.place, Where::Stuck { .. }) && a.still_for >= TAKE_AFTER && near(a.position());
            if takes {
                taken.push(*a);
            }
            !takes
        });
        taken
    }

    /// An arrow that was taken and would not fit, back where it was.
    pub fn put_back(&mut self, arrow: Arrow) {
        self.arrows.push(arrow);
    }

    /// An arrow put straight into a block, for a test or a scenario.
    #[cfg(test)]
    pub fn stick(&mut self, shooter: PlayerId, block: BlockId, at: (f64, f64, f64), cell: (i32, i32, i32)) -> EntityId {
        self.next += 1;
        let id = entity_id(EntitySource::Arrow, self.next);
        self.arrows.push(Arrow { id, block, shooter, place: Where::Stuck { at, heading: (1.0, 0.0, 0.0), cell }, still_for: TAKE_AFTER });
        id
    }

    /// Fixes the breaking rolls, for a test that must know whether an arrow
    /// breaks.
    pub fn set_seed(&mut self, seed: u64) {
        self.seed = seed;
    }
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
mod tests {
    use super::*;
    use primitive_shared::types::{BLOCK_AIR, BLOCK_LOG};

    struct Wall;
    impl BlockWorld for Wall {
        fn block(&self, x: i32, _: i32, _: i32) -> Option<BlockId> {
            Some(if x == 12 { BLOCK_LOG } else { BLOCK_AIR })
        }
        fn set(&self, _: i32, _: i32, _: i32, _: BlockId) {}
    }

    struct Open;
    impl BlockWorld for Open {
        fn block(&self, _: i32, _: i32, _: i32) -> Option<BlockId> {
            Some(BLOCK_AIR)
        }
        fn set(&self, _: i32, _: i32, _: i32, _: BlockId) {}
    }

    fn fly_until_still(arrows: &mut Arrows, world: &dyn BlockWorld, bodies: &[Body]) -> Vec<Event> {
        let animals = Animals::new();
        let mut all = Vec::new();
        for _ in 0..100 {
            all.extend(arrows.step(0.05, (0.0, 0.0), world, bodies, &animals));
            if arrows.iter().all(|a| !a.is_flying()) {
                break;
            }
        }
        all
    }

    #[test]
    fn an_arrow_into_a_tree_stays_in_it_point_first_and_can_be_walked_up_to_and_taken() {
        let mut arrows = Arrows::new();
        // A seed whose first roll does not break a flint arrow into wood.
        let seed = (0u64..).find(|s| primitive_shared::injury::roll(s + 1) > 0.5).unwrap();
        arrows.set_seed(seed);
        let flight = Flight::loose((0.5, 40.5, 0.5), (1.0, 0.0, 0.0), 36.0).unwrap();
        arrows.loose(1, arms::BLOCK_FLINT_ARROW, flight);
        let events = fly_until_still(&mut arrows, &Wall, &[]);
        assert!(events.iter().any(|e| matches!(e, Event::Landed { into: INTO_WOOD, .. })), "{events:?}");
        let stuck = arrows.iter().next().expect("the arrow is gone");
        assert!(!stuck.is_flying());
        assert!(stuck.position().0 > 12.0, "the point is not in the wood");
        match stuck.state().kind {
            EntityKind::Arrow { stuck: true, velocity, .. } => assert!(velocity[0] > 0.9, "the shaft points the wrong way"),
            other => panic!("{other:?}"),
        }
        // Too far to take from the archer's spot; close enough from beside the tree.
        assert!(arrows.take_near((0.5, 40.0, 0.5)).is_empty());
        let _ = arrows.step(1.0, (0.0, 0.0), &Wall, &[], &Animals::new());
        let taken = arrows.take_near((11.0, 39.8, 0.5));
        assert_eq!(taken.len(), 1, "walking up to the tree did not take the arrow");
        assert!(arrows.is_empty());
    }

    /// **An arrow shot at the sky comes down, sticks, and can be fetched**:
    /// the whole of its life, from the strongest bow, at the server's own
    /// tick. It was given up on at four seconds, on its way back down, and
    /// vanished in the air.
    #[test]
    fn an_arrow_shot_straight_up_comes_down_sticks_in_the_ground_and_is_taken_where_it_fell() {
        struct Ground;
        impl BlockWorld for Ground {
            fn block(&self, _: i32, y: i32, _: i32) -> Option<BlockId> {
                Some(if y < 40 { primitive_shared::types::BLOCK_DIRT } else { BLOCK_AIR })
            }
            fn set(&self, _: i32, _: i32, _: i32, _: BlockId) {}
        }
        let mut arrows = Arrows::new();
        // A seed whose first roll does not break a flint arrow into earth.
        let seed = (0u64..).find(|s| primitive_shared::injury::roll(s + 1) > 0.5).unwrap();
        arrows.set_seed(seed);
        let flight = Flight::loose((0.5, 41.6, 0.5), (0.03, 1.0, 0.0), 48.0).unwrap();
        arrows.loose(1, arms::BLOCK_FLINT_ARROW, flight);
        let animals = Animals::new();
        let (mut events, mut highest, mut ticks) = (Vec::new(), 0.0f64, 0);
        while arrows.iter().any(Arrow::is_flying) && ticks < 20 * 30 {
            events.extend(arrows.step(0.05, (0.0, 0.0), &Ground, &[], &animals));
            highest = arrows.iter().map(|a| a.position().1).fold(highest, f64::max);
            ticks += 1;
        }
        assert!(highest > 100.0, "the arrow only rose to {highest}");
        assert!(events.iter().any(|e| matches!(e, Event::Landed { into: INTO_GROUND, .. })), "it never landed: {events:?}");
        let stuck = arrows.iter().next().expect("the arrow vanished");
        let at = stuck.position();
        assert!(!stuck.is_flying() && at.1 < 40.0 && at.1 > 39.5, "the arrow is at {at:?}, not point-down in the ground");
        match stuck.state().kind {
            EntityKind::Arrow { stuck: true, velocity, .. } => assert!(velocity[1] < -0.9, "the shaft points {velocity:?}, not down"),
            other => panic!("{other:?}"),
        }
        let _ = arrows.step(1.0, (0.0, 0.0), &Ground, &[], &animals);
        assert_eq!(arrows.take_near((at.0 + 0.6, 40.0, at.2)).len(), 1, "walking up to where it fell did not take it");
    }

    #[test]
    fn an_arrow_shot_at_a_person_meets_them_and_not_the_archer() {
        let mut arrows = Arrows::new();
        let flight = Flight::loose((0.5, 41.6, 0.5), (1.0, 0.0, 0.0), 36.0).unwrap();
        arrows.loose(1, arms::BLOCK_FLINT_ARROW, flight);
        let bodies = [Body { id: 1, feet: (0.5, 40.0, 0.5) }, Body { id: 2, feet: (8.5, 40.0, 0.5) }];
        let events = fly_until_still(&mut arrows, &Open, &bodies);
        let hit = events.iter().find_map(|e| match e {
            Event::Player { victim, at, .. } => Some((*victim, *at)),
            _ => None,
        });
        let (victim, at) = hit.expect("the arrow missed a person standing in front of it");
        assert_eq!(victim, 2);
        assert!((at.0 - 8.2).abs() < 0.1, "met at {at:?}");
    }

    #[test]
    fn an_arrow_stuck_in_a_block_that_goes_falls_out_of_it() {
        struct Gone;
        impl BlockWorld for Gone {
            fn block(&self, _: i32, _: i32, _: i32) -> Option<BlockId> {
                Some(BLOCK_AIR)
            }
            fn set(&self, _: i32, _: i32, _: i32, _: BlockId) {}
        }
        let mut arrows = Arrows::new();
        arrows.stick(1, arms::BLOCK_FLINT_ARROW, (12.1, 40.5, 0.5), (12, 40, 0));
        let events = arrows.step(0.05, (0.0, 0.0), &Gone, &[], &Animals::new());
        assert!(matches!(events.as_slice(), [Event::Fell { .. }]), "{events:?}");
        assert!(arrows.is_empty());
    }
}

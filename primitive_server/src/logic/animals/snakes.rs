//! The six snakes: what each does about a person, and the python's grip.
//!
//! ## Why a module of its own
//!
//! For `woods`' reason: a snake is not a deer with no legs. Every rule in
//! `think` that a snake would walk through is a rule about an animal that
//! *goes* -- grazes, bolts, stalks, charges across a clearing -- and a snake
//! is the animal that stays where it is and is stepped on. So a snake's whole
//! thought is here (`think_first`), and the shared body is asked for exactly
//! what a snake shares with everything: the slide away (`bolt`), the lunge
//! (`Mind::Charge`, which `gore` turns into a blow), the hunt (`bite`), the
//! wander when nothing is near (`graze`).
//!
//! ## The rule every snake keeps
//!
//! **It answers the footfall, not the sight of you** (`Species::hearing`,
//! scaled by how loud a person is being): a person creeping through snake
//! country is felt at a stride and a half and a person running at a dozen,
//! so the careful walker is the one who sees the snake first. And **it
//! strikes only what comes within its reach** (`Species::provoke_range`, a
//! stride or two) -- or what treads on it unfelt. It never comes across the
//! grass at anybody; every snake is slower than a walk (`run_speed`). The
//! decision a snake makes for a player is *where to put your feet*.
//!
//! ## And what each does differently
//!
//! * **The grass snake** never strikes. It slides off to the water, and
//!   cornered it rears and hisses (`Attitude::Warning`) and does nothing
//!   else. It eats frogs.
//! * **The adder** basks on the warm ground in the morning, slow to feel
//!   anything (`BASKING`), and that is when it is trodden on.
//! * **The sand viper** lies under the sand by day (`Attitude::Hiding`) and
//!   hunts at night, and its bite on a bare foot is the worst of the three
//!   venoms a boot can stop (`SHOD_VENOM`, applied by the tick loop).
//! * **The cobra** warns: it rears and spreads its hood at `COBRA_WARNS` and
//!   holds it there for `COBRA_PATIENCE` before it strikes, so a person who
//!   backs off at the hood is let go.
//! * **The python** lies still and takes hold (`seize`), and what it has hold
//!   of is held -- pulled back to where it was seized (`GRIP_HOLD`, the tick
//!   loop's) and squeezed every `SQUEEZE_EVERY` -- until it has taken
//!   `GRIP_BREAK` of blows, from the one it holds or from a friend.
//! * **The rat snake** is quick for a snake, bites hard and has no venom, and
//!   hunts rats.

use super::*;
use primitive_shared::protocol::Attitude;
use primitive_shared::season::Season;

/// How near a cobra lets a person come before it rears, in blocks: twice its
/// strike (`Species::provoke_range`), so the hood is seen with a stride to
/// spare.
pub(super) const COBRA_WARNS: f32 = 5.0;

/// How long a cobra holds its hood up at somebody before it strikes, in
/// seconds. A person inside its reach for less than this -- one who stepped
/// in, saw the hood and stepped back -- is never struck.
pub(super) const COBRA_PATIENCE: f32 = 1.5;

/// How near a person comes before a snake that is not going to strike slides
/// off, in blocks.
const SLIDES_OFF: f32 = 3.5;

/// How near a grass snake lets a person come before it goes for the water.
const GRASS_SNAKE_GOES: f32 = 5.0;

/// ...and how near before, cornered, it rears and hisses instead.
const CORNERED: f32 = 1.2;

/// The adder's morning on the warm stone, as fractions of the day: from a
/// little after sunrise to the middle of the morning. While it basks it feels
/// a footfall at half the distance (`BASKING_DULL`) -- it is cold and slow
/// -- which is what makes the morning the time it is trodden on.
const BASKING: (f32, f32) = (0.27, 0.4);
const BASKING_DULL: f32 = 0.5;

/// **Trodden on**: nearer than this fraction of its reach, a snake strikes
/// whether or not it felt the person coming. A creep gets a careful walker
/// closer than a stride and a half; it does not get them onto the snake.
const TRODDEN: f32 = 0.6;

/// How long a python's squeezes are apart, in seconds.
pub(super) const SQUEEZE_EVERY: f32 = 1.0;

/// **How much of a beating a python takes before it lets go**, in health
/// taken off it while it holds. Six punches, two strokes of a flint knife,
/// one thrust of a spear (`Species::hurt_by` through its hide): a person with
/// a blade gets out in a second, a person with nothing gets out in several
/// and pays for each of them, and a friend with a spear gets them out at once.
pub(super) const GRIP_BREAK: f32 = 12.0;

/// How far a held person may get from where they were seized before the grip
/// pulls them back, in blocks: a struggle, not a walk.
pub(crate) const GRIP_HOLD: f32 = 0.6;

/// How long a python that has let go waits before it takes hold again, in
/// seconds: long enough to get clear of it.
const GRIP_REST: f32 = 30.0;

/// What a snake's jaws do to what it hunts: one bite is the whole of a frog or
/// a rat, which is how a snake eats -- whole, at once. A python's is a
/// monkey's or a hare's health, held and squeezed until it is still.
pub(super) fn prey_bite(species: Species) -> f32 {
    match species {
        Species::Python => 60.0,
        _ => 16.0,
    }
}

/// How far off a snake goes after what it hunts, in blocks: a snake ambushes,
/// and a frog across the marsh is not dinner.
const HUNTS_WITHIN: f32 = 8.0;

/// A python's hold on somebody: who, where they were seized (where both of
/// them stay), the time to the next squeeze, and how much of a beating it has
/// taken since it took hold.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Grip {
    pub who: PlayerId,
    pub at: (f64, f64, f64),
    pub squeeze_in: f32,
    pub taken: f32,
}

/// **A snake's whole thought.** `true` for every snake: nothing in the shared
/// mind is asked after this but what is asked from here (see the module
/// doc). `false` for everything else.
#[allow(clippy::too_many_arguments)]
pub(super) fn think_first(
    animal: &mut Animal,
    figures: &[Figure],
    seen: &Neighbours,
    world: &dyn BlockWorld,
    rng: &mut Rng,
    time_of_day: f32,
    season: Season,
) -> bool {
    let species = animal.species;
    if !species.is_snake() {
        return false;
    }
    // **In the ground for the winter**: a snake still about when the frost
    // comes lies where it is, cold and still, and strikes nothing -- the
    // spawner puts no more out until the spring (`Species::sleeps_through_winter`).
    if season == Season::Winter {
        animal.mind = Mind::Idle;
        animal.attitude = Attitude::Dozing;
        animal.target = None;
        animal.next_thought = 2.0;
        return true;
    }
    // A python with somebody in its coils does nothing but hold: see `hold`.
    if animal.grip.is_some() {
        animal.next_thought = 0.25;
        return true;
    }
    let t = time_of_day.rem_euclid(1.0);
    let night = is_night(time_of_day);
    let basking = species == Species::Adder && (BASKING.0..BASKING.1).contains(&t);
    let buried = species == Species::SandViper && !night;

    // The nearest person, and whether it felt them: the footfall at its
    // hearing, scaled by how loud they are, and the sight of them at its eyes.
    let nearest = figures
        .iter()
        .filter(|f| !f.asleep)
        .map(|f| (f, (f.at.0 - animal.at().0).hypot(f.at.2 - animal.at().2)))
        .min_by(|a, b| a.1.total_cmp(&b.1));
    let dull = if basking { BASKING_DULL } else { 1.0 };
    let reach = species.provoke_range();
    let felt = nearest.filter(|(f, d)| {
        *d <= species.hearing() * f.loudness * dull || *d <= species.awareness() * f.visibility * dull || *d <= reach * TRODDEN
    });

    // ---- the grass snake: away to the water, or a hiss ----
    if species == Species::GrassSnake {
        if let Some((f, d)) = felt.filter(|(_, d)| *d <= GRASS_SNAKE_GOES) {
            animal.threat_at = Some((f.at.0, f.at.2));
            if d <= CORNERED {
                rear_at(animal, f.at);
                animal.next_thought = 0.5;
                return true;
            }
            animal.attitude = Attitude::Easy;
            animal.target = Some(f.who);
            let away = (animal.at().2 - f.at.2).atan2(animal.at().0 - f.at.0);
            bolt(animal, world, away, seen);
            return true;
        }
        if hunt(animal, seen) {
            return true;
        }
        lie_about(animal, seen, world, rng, time_of_day);
        return true;
    }

    // ---- the cobra's hood ----
    if species == Species::Cobra {
        if let Some((f, d)) = felt.filter(|(_, d)| *d <= COBRA_WARNS) {
            rear_at(animal, f.at);
            animal.target = Some(f.who);
            if d <= reach && animal.warned_for >= COBRA_PATIENCE {
                strike(animal, f);
            }
            animal.next_thought = 0.25;
            return true;
        }
        animal.warned_for = 0.0;
    }

    // ---- the strike, and the python's seizing ----
    if let Some((f, d)) = felt {
        if d <= reach {
            if species == Species::Python {
                if animal.grip_rest <= 0.0 {
                    seize(animal, f);
                    return true;
                }
            } else {
                strike(animal, f);
                animal.next_thought = 0.25;
                return true;
            }
        }
        // ...and short of its reach, a snake that is not lying in wait slides
        // off rather than wait to be trodden on. A buried viper and a python
        // stay where they are: that is the whole of what they are.
        if d <= SLIDES_OFF && !buried && species != Species::Python {
            animal.attitude = Attitude::Easy;
            animal.threat_at = Some((f.at.0, f.at.2));
            let away = (animal.at().2 - f.at.2).atan2(animal.at().0 - f.at.0);
            bolt(animal, world, away, seen);
            return true;
        }
    }

    // ---- nothing near: its own day ----
    if buried {
        // **Under the sand**, eyes and horns at the top of it.
        animal.mind = Mind::Idle;
        animal.attitude = Attitude::Hiding;
        animal.target = None;
        animal.next_thought = 1.0;
        return true;
    }
    if basking {
        animal.mind = Mind::Idle;
        animal.attitude = Attitude::Dozing;
        animal.target = None;
        animal.next_thought = 1.0;
        return true;
    }
    if hunt(animal, seen) {
        return true;
    }
    lie_about(animal, seen, world, rng, time_of_day);
    true
}

/// The snakes' clocks, run down every tick from the top of `think`: a python's
/// rest after letting go, and how long a cobra has been reared -- counted
/// while it is, and nought the moment it is not, so the patience is with the
/// person in front of it now and not with whoever was there an hour ago.
pub(super) fn tick(animal: &mut Animal, dt: f32) {
    animal.grip_rest = (animal.grip_rest - dt).max(0.0);
    animal.warned_for = if animal.species == Species::Cobra && animal.attitude == Attitude::Warning {
        animal.warned_for + dt
    } else {
        0.0
    };
}

/// Up off the ground and facing it: the cobra's hood, the grass snake's
/// bluff. `Attitude::Warning` is what the client draws the hood on.
fn rear_at(animal: &mut Animal, at: (f32, f32, f32)) {
    animal.mind = Mind::Watch;
    animal.attitude = Attitude::Warning;
    animal.threat_at = Some((at.0, at.2));
    animal.wants_yaw = (at.2 - animal.at().2).atan2(at.0 - animal.at().0);
    animal.yaw = animal.wants_yaw;
}

/// **The strike**: a lunge at where the person is standing, which `gore` turns
/// into a blow if they are in front of it and in reach when it arrives. Turned
/// to face them at once -- a snake does not swing round to bite, it is
/// already looking.
fn strike(animal: &mut Animal, f: &Figure) {
    animal.target = Some(f.who);
    animal.mind = Mind::Charge;
    animal.charge_at = Some((f.at.0, f.at.2));
    animal.angry_for = animal.species.grudge_seconds();
    animal.threat_at = Some((f.at.0, f.at.2));
    animal.wants_yaw = (f.at.2 - animal.at().2).atan2(f.at.0 - animal.at().0);
    animal.yaw = animal.wants_yaw;
    if animal.species != Species::Cobra {
        animal.attitude = Attitude::Easy;
    }
}

/// **The python takes hold.** It moves onto the person -- its coils are round
/// them, and the model draws them so (`Attitude::Gripping`) -- and the hold is
/// worked from then on by `hold`, a tick at a time.
fn seize(animal: &mut Animal, f: &Figure) {
    let at = primitive_shared::geometry::wide(f.at);
    animal.grip = Some(Grip { who: f.who, at, squeeze_in: SQUEEZE_EVERY, taken: 0.0 });
    animal.position = at;
    animal.velocity = (0.0, 0.0, 0.0);
    animal.target = Some(f.who);
    animal.mind = Mind::Idle;
    animal.attitude = Attitude::Gripping;
    animal.angry_for = animal.species.grudge_seconds();
    animal.next_thought = 0.25;
}

/// Who a python holds and the point it holds them to.
type Held = (PlayerId, (f64, f64, f64));

/// **One tick of a python's hold**: the squeeze, when it is due, as a blow on
/// the one held; and where they are held, for the tick loop to keep them
/// there (`Animals::take_holds`). It lets go of somebody who has gone -- dead,
/// carried off, out of the world.
pub(super) fn hold(
    animal: &mut Animal,
    players: &[(PlayerId, (f32, f32, f32))],
    dt: f32,
) -> (Option<Blow>, Option<Held>) {
    let Some(mut grip) = animal.grip else {
        return (None, None);
    };
    if !players.iter().any(|&(id, _)| id == grip.who) {
        release(animal);
        return (None, None);
    }
    // Where it took hold is where both of them stay.
    animal.position = grip.at;
    animal.velocity = (0.0, 0.0, 0.0);
    animal.attitude = Attitude::Gripping;
    grip.squeeze_in -= dt;
    let blow = if grip.squeeze_in <= 0.0 {
        grip.squeeze_in += SQUEEZE_EVERY;
        Some(Blow {
            victim: grip.who,
            damage: animal.species.damage() * youth::strength(animal.growth),
            species: animal.species,
            from: animal.at(),
        })
    } else {
        None
    };
    animal.grip = Some(grip);
    (blow, Some((grip.who, grip.at)))
}

/// What a blow on a snake does that a blow on anything else does not: a
/// python holding somebody counts it toward letting go (`GRIP_BREAK`).
/// `taken` is what the blow took off it, after its hide.
pub(super) fn struck(animal: &mut Animal, taken: f32) {
    if let Some(mut grip) = animal.grip {
        grip.taken += taken;
        if grip.taken >= GRIP_BREAK {
            release(animal);
        } else {
            animal.grip = Some(grip);
        }
    }
}

/// Lets go, and goes: away from whoever it held, and not again for a while.
fn release(animal: &mut Animal) {
    animal.grip = None;
    animal.grip_rest = GRIP_REST;
    animal.attitude = Attitude::Easy;
    animal.mind = Mind::Flee;
    animal.target = None;
    animal.next_thought = FLEE_SECONDS;
}

/// **After what it eats**, if it is hungry and the thing is near: a frog, a
/// rat, a monkey. A slow chase -- a snake's run is under a walk -- and the
/// bite that ends it is the snake's own (`prey_bite`).
fn hunt(animal: &mut Animal, seen: &Neighbours) -> bool {
    if animal.fed_for > 0.0 {
        return false;
    }
    let Some((id, at)) = seen.quarry else {
        return false;
    };
    let (dx, dz) = (at.0 - animal.at().0, at.2 - animal.at().2);
    if dx * dx + dz * dz > HUNTS_WITHIN * HUNTS_WITHIN {
        return false;
    }
    animal.quarry = Some(id);
    animal.mind = Mind::Chase;
    animal.attitude = Attitude::Easy;
    animal.wants_yaw = dz.atan2(dx);
    animal.next_thought = 0.5;
    true
}

/// Nothing near and nothing to hunt: the shared idle, at a snake's pace -- a
/// slow wander, a drink, lying still. A snake that has just struck or slid off
/// comes back to this.
fn lie_about(animal: &mut Animal, seen: &Neighbours, world: &dyn BlockWorld, rng: &mut Rng, time_of_day: f32) {
    animal.target = None;
    if matches!(animal.attitude, Attitude::Warning | Attitude::Hiding) {
        animal.attitude = Attitude::Easy;
    }
    graze(animal, seen, world, rng, time_of_day);
    // A snake lies still far longer than it moves.
    if animal.mind == Mind::Idle {
        animal.next_thought = animal.next_thought.max(rng.range(2.0, 5.0));
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::logic::falling::tests::TestWorld;
    use primitive_shared::types::{BLOCK_AIR, BLOCK_GRASS, BLOCK_STONE};

    const NOON: f32 = 0.5;

    /// A flat world of grass at y = 20 with air above, out to `span` either
    /// side: the ground the new animals' tests stand on.
    pub(in crate::logic::animals) fn meadow(span: i32) -> TestWorld {
        let world = TestWorld::default();
        for z in -span..=span {
            for x in -span..=span {
                world.put(x, 19, z, BLOCK_STONE);
                world.put(x, 20, z, BLOCK_GRASS);
                for y in 21..32 {
                    world.put(x, y, z, BLOCK_AIR);
                }
            }
        }
        world
    }

    /// Somebody standing far off, so nothing is forgotten and nothing is
    /// frightened.
    pub(in crate::logic::animals) fn far_off() -> Vec<(PlayerId, (f32, f32, f32))> {
        vec![(1, (-22.0, 21.0, -22.0))]
    }

    /// A snake on flat ground in the spring, and a player standing
    /// `distance` east of it: what it does about them over `seconds`.
    fn meet(species: Species, distance: f32, time_of_day: f32, seconds: f32) -> (Animals, EntityId, Vec<Blow>) {
        let world = meadow(24);
        let mut animals = Animals::seeded(7);
        let id = animals.spawn(species, (0.5, 21.0, 0.5)).expect("snake");
        let player = (1, (0.5 + distance, 21.0, 0.5));
        let mut blows = Vec::new();
        let ticks = (seconds / 0.05) as usize;
        for _ in 0..ticks {
            blows.extend(animals.step(&world, &[player], 0.05, time_of_day));
        }
        (animals, id, blows)
    }

    /// **A grass snake never bites anybody**, and every snake that bites
    /// bites whoever stands within its reach -- the python by taking hold.
    #[test]
    fn a_grass_snake_never_bites_and_every_other_snake_bites_whoever_stands_within_its_reach() {
        let (_, _, blows) = meet(Species::GrassSnake, 0.9, NOON, 10.0);
        assert!(blows.is_empty(), "a grass snake bit somebody: {blows:?}");
        for species in [Species::Adder, Species::SandViper, Species::Cobra, Species::RatSnake] {
            let (_, _, blows) = meet(species, species.provoke_range() * 0.7, NOON, 6.0);
            assert!(blows.iter().any(|b| b.species == species && b.victim == 1), "a {} let a person stand in its reach", species.name());
        }
        let (animals, id, blows) = meet(Species::Python, 1.0, NOON, 3.0);
        assert!(blows.iter().any(|b| b.species == Species::Python), "a python squeezed nobody");
        assert!(animals.find(id).expect("python").grip.is_some(), "a python bit and did not hold");
    }

    /// **The venoms are three strengths**, and only the three venomous snakes
    /// have one: the cobra's the longest and the adder's the shortest.
    #[test]
    fn the_harmless_snakes_carry_no_venom_and_the_three_venoms_differ_in_strength() {
        for species in [Species::GrassSnake, Species::Python, Species::RatSnake] {
            assert_eq!(species.venom(), 0.0, "a {} is venomous", species.name());
        }
        assert!(Species::Adder.venom() > 0.0);
        assert!(Species::SandViper.venom() > Species::Adder.venom());
        assert!(Species::Cobra.venom() > Species::SandViper.venom());
        // ...and a boot takes most of a sand viper's.
        const { assert!(primitive_shared::animals::SHOD_VENOM < 0.5) };
    }

    /// **A cobra warns before it strikes**: a person who comes inside its reach
    /// and steps out again before `COBRA_PATIENCE` is never bitten, and one who
    /// stays is.
    #[test]
    fn a_cobra_rears_at_a_person_and_strikes_only_one_who_stays() {
        let world = meadow(24);
        let mut animals = Animals::seeded(3);
        let id = animals.spawn(Species::Cobra, (0.5, 21.0, 0.5)).expect("cobra");
        // In for most of a second, out again.
        let mut reared = false;
        for tick in 0..60 {
            let x = if tick < 16 { 2.5 } else { 9.0 };
            let blows = animals.step(&world, &[(1, (0.5 + x, 21.0, 0.5))], 0.05, NOON);
            assert!(blows.is_empty(), "the cobra struck a person who was backing off");
            if let EntityKind::Animal { attitude, .. } = animals.find(id).expect("cobra").state().kind {
                reared |= attitude == Attitude::Warning;
            }
        }
        assert!(reared, "the cobra never spread its hood");
        // In, and staying.
        let mut struck = false;
        for _ in 0..120 {
            struck |= !animals.step(&world, &[(1, (2.5, 21.0, 0.5))], 0.05, NOON).is_empty();
        }
        assert!(struck, "the cobra let a person stand in its reach for six seconds");
    }

    /// **A python lets go when it is beaten off**, and not before: the held
    /// person is kept where they were seized, and enough blows free them.
    #[test]
    fn a_python_holds_who_it_seizes_until_it_has_taken_enough_blows() {
        let world = meadow(24);
        let mut animals = Animals::seeded(5);
        let id = animals.spawn(Species::Python, (0.5, 21.0, 0.5)).expect("python");
        let player = (1, (1.5, 21.0, 0.5));
        let mut held = false;
        for _ in 0..40 {
            animals.step(&world, &[player], 0.05, NOON);
            held |= animals.take_holds().iter().any(|&(who, _)| who == 1);
        }
        assert!(held, "the python took hold of nobody");
        // Punches: each is what a fist gets through its hide.
        let mut punches = 0;
        while animals.find(id).expect("python").grip.is_some() && punches < 20 {
            animals.strike(id, player.1, 3.0, 1.5);
            punches += 1;
        }
        assert!(animals.find(id).expect("python").grip.is_none(), "twenty punches did not free anybody");
        assert!(punches >= 3, "a python let go after {punches} punches: that is no grip");
        // ...and a spear does it in one.
        let id = animals.spawn(Species::Python, (10.5, 21.0, 0.5)).expect("python");
        let other = (2, (11.5, 21.0, 0.5));
        for _ in 0..40 {
            animals.step(&world, &[other], 0.05, NOON);
        }
        assert!(animals.find(id).expect("python").grip.is_some(), "the second python took hold of nobody");
        animals.strike(id, other.1, 3.0, 8.6);
        assert!(animals.find(id).expect("python").grip.is_none(), "a spear thrust did not free anybody");
    }

    /// **A sand viper is under the sand by day**, and out after dark.
    #[test]
    fn a_sand_viper_lies_buried_by_day_and_comes_up_by_night() {
        let world = meadow(24);
        let mut animals = Animals::seeded(9);
        let id = animals.spawn(Species::SandViper, (0.5, 21.0, 0.5)).expect("viper");
        for _ in 0..60 {
            animals.step(&world, &far_off(), 0.05, NOON);
        }
        let EntityKind::Animal { attitude, .. } = animals.find(id).expect("viper").state().kind else { unreachable!() };
        assert_eq!(attitude, Attitude::Hiding, "a sand viper lay on top of the sand at noon");
        for _ in 0..120 {
            animals.step(&world, &far_off(), 0.05, 0.95);
        }
        let EntityKind::Animal { attitude, .. } = animals.find(id).expect("viper").state().kind else { unreachable!() };
        assert_ne!(attitude, Attitude::Hiding, "a sand viper stayed under the sand at midnight");
    }
}

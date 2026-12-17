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
//!   of is held -- kept within `GRIP_HOLD` of where it was seized, by the
//!   held player's own client once told so, and squeezed every
//!   `SQUEEZE_EVERY` -- until it has taken `GRIP_BREAK` of blows and pulls,
//!   from the one it holds or from a friend.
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

/// **A struggle counts too.** Each time the held person pulls past
/// `GRIP_HOLD` and is put back, at most once every `STRUGGLE_EVERY`, this much
/// goes toward `GRIP_BREAK`: four seconds of pulling away gets anybody out.
///
/// The player could not run and was "teleported back", over and over, with
/// nothing to say that pulling was doing anything -- the only way out was to
/// turn round and hit a snake they often could not see in their own coils.
/// Hitting is still the quick way (a knife is a second); pulling is the way
/// that needs nothing in the hand, and it costs the squeezes it takes.
///
/// Rejected: **no hold at all**, the python a biter like the others. The hold
/// is what makes the python a different decision from the adder -- look where
/// you step in the jungle -- and a hold that a walk ignores is no hold.
pub(super) const STRUGGLE: f32 = 0.75;
pub(super) const STRUGGLE_EVERY: f32 = 0.25;

/// **The coils only close on what the python can touch**: a body within this
/// height of it and with nothing solid between them (`within_coils`). It felt
/// people by hearing through rock and measured its reach on the flat, so a
/// python under a floor, or behind a wall, or on the ledge below, seized a
/// player who never saw it -- and the pull then held them to a snake they
/// could not reach to hit.
const COILS_REACH_UP: f32 = 1.2;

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

/// A python's hold on somebody: who, where they were seized (what the hold
/// is measured from), the time to the next squeeze, and how much of a beating it has
/// taken since it took hold.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Grip {
    pub who: PlayerId,
    pub at: (f64, f64, f64),
    pub squeeze_in: f32,
    pub taken: f32,
    /// Seconds since a struggle last counted (`STRUGGLE_EVERY`).
    pub pulled_ago: f32,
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
    // **In the water, the bank**, for the four that are not water snakes
    // (`Species::takes_to_water`), and the heading the shared thought gives
    // everything else (`shore_heading`). That thought's "in the water: get
    // out of it" comes after this one and was never asked for a snake: an
    // adder knocked off a bank by a blow wandered about in the pond on
    // whatever heading it had. See `an_adder_in_a_pond_makes_for_the_bank`.
    //
    // **The feet, or the water just under them.** A snake is flat, and one
    // that reaches the bank first rests on its lip: its body on the dry
    // block, its middle still over the pond, its feet exactly on the
    // water's top face -- the cell *at* the feet is air. Asked only that,
    // it thought itself ashore at the first touch, lay down to bask with
    // its middle in the pond and stayed there (one run in five of the
    // scenario). Asking the cell under the feet as well keeps it going
    // until its middle is over ground; the feet alone still answer for one
    // wading on a shallow bed, whose next cell down is the floor.
    let (x, y, z) = animal.position;
    let wet = enters_liquid(world, animal.position) || enters_liquid(world, (x, y - 0.3, z));
    if !species.takes_to_water() && animal.mind != Mind::Charge && wet {
        if let Some(heading) = shore_heading(world, animal) {
            animal.mind = Mind::Wander;
            animal.attitude = Attitude::Easy;
            animal.target = None;
            animal.wants_yaw = heading;
            animal.next_thought = 0.5;
            return true;
        }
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
            // **To the water**, when there is water on the far side of it
            // from the person (`water_near`, the herd's own search). `bolt`
            // alone runs straight away and round anything wet, so a grass
            // snake on the bank of a pond with a person behind it slid off
            // along the bank and never into the water the module doc and
            // the guide send it to.
            if let Some((wx, wz)) = water_near(world, animal) {
                let toward = (wz - animal.at().2).atan2(wx - animal.at().0);
                if (toward - away).cos() > 0.0 {
                    animal.wants_yaw = toward;
                }
            }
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
                if animal.grip_rest <= 0.0 && within_coils(world, animal, f) {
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
    animal.grip = Some(Grip { who: f.who, at, squeeze_in: SQUEEZE_EVERY, taken: 0.0, pulled_ago: STRUGGLE_EVERY });
    animal.position = at;
    animal.velocity = (0.0, 0.0, 0.0);
    animal.target = Some(f.who);
    animal.mind = Mind::Idle;
    animal.attitude = Attitude::Gripping;
    animal.angry_for = animal.species.grudge_seconds();
    animal.next_thought = 0.25;
}

/// Whether a python could close its coils on `f`: near enough in height, the
/// middle of the body in the open from its head (`COILS_REACH_UP`) -- and on
/// its own feet.
///
/// **Not a rider.** A python took hold of a person riding past it, at the
/// saddle's height, which is within its reach upward: the tick loop then
/// put the rider back to the point fifteen times in a second while the
/// horse carried them on, until the anticheat took them for a speeder and
/// they were off the horse on the ground -- held by coils still hanging in
/// the air at the height of the saddle they had left. A horse's legs are
/// between a python and its rider; the rider passes. See
/// `a_python_lets_a_rider_go_past`.
fn within_coils(world: &dyn BlockWorld, animal: &Animal, f: &Figure) -> bool {
    !f.mounted && (f.at.1 - animal.at().1).abs() <= COILS_REACH_UP && sees(world, animal, (f.at.0, f.at.1 + 0.9, f.at.2))
}

/// Who a python holds, the point it holds them to, and how much of the way
/// out of it they are (`Grip::taken` over `GRIP_BREAK`), for the line on
/// their screen (`ServerMessage::Held`).
pub(crate) type Held = (PlayerId, (f64, f64, f64), f32);

/// **One tick of a python's hold**: the squeeze, when it is due, as a blow on
/// the one held; and where they are held, for the tick loop to keep them
/// there (`Animals::take_holds`). It lets go of somebody who has gone out of
/// the world; the dead are not gone from `players`, and are let go of by the
/// tick loop, which can see who is dead (`Animals::let_go_of`).
pub(super) fn hold(
    animal: &mut Animal,
    players: &[(PlayerId, (f32, f32, f32))],
    dt: f32,
) -> (Option<Blow>, Option<Held>) {
    let Some(mut grip) = animal.grip else {
        return (None, None);
    };
    let Some(&(_, them)) = target_copy(players, grip.who, grip.at.0, |&(id, at)| (id, at.0)) else {
        release(animal);
        return (None, None);
    };
    // **Its coils are where the body in them is**: on the one held, as far
    // as the hold lets them go from where it took hold, and on the ground it
    // took hold on. It used to stay on the point itself while the one held
    // twisted up to `GRIP_HOLD` away from it -- and a body pulling against
    // the hold is at the rim the whole time, so what the friend who came to
    // help saw was a ring of coils with nobody in it and the person standing
    // beside it. See `a_python_s_coils_go_with_the_body_they_hold`.
    let (dx, dz) = (f64::from(them.0) - grip.at.0, f64::from(them.2) - grip.at.2);
    let off = dx.hypot(dz);
    let keep = if off > f64::from(GRIP_HOLD) { f64::from(GRIP_HOLD) / off } else { 1.0 };
    animal.position = (grip.at.0 + dx * keep, grip.at.1, grip.at.2 + dz * keep);
    animal.velocity = (0.0, 0.0, 0.0);
    animal.attitude = Attitude::Gripping;
    grip.squeeze_in -= dt;
    grip.pulled_ago += dt;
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
    (blow, Some((grip.who, grip.at, (grip.taken / GRIP_BREAK).clamp(0.0, 1.0))))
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

/// The one held pulled past the hold and was put back (`STRUGGLE`).
pub(super) fn struggled(animal: &mut Animal) {
    if let Some(mut grip) = animal.grip {
        if grip.pulled_ago < STRUGGLE_EVERY {
            return;
        }
        grip.pulled_ago = 0.0;
        grip.taken += STRUGGLE;
        if grip.taken >= GRIP_BREAK {
            release(animal);
        } else {
            animal.grip = Some(grip);
        }
    }
}

/// Lets go, and goes: away from whoever it held, and not again for a while.
pub(super) fn release(animal: &mut Animal) {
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
#[path = "snakes_tests.rs"]
pub(super) mod tests;

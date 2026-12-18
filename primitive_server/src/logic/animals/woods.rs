//! The woods' and the water's animals, the bear's year, and the two things
//! every animal's body now says before it runs: that it was lying down, and
//! that it has just heard you.
//!
//! ## Why a module of its own
//!
//! `animals.rs` is one mind for twenty species, and it earns that: a deer, a
//! zebra and a horse are one animal with three sets of numbers. What is here
//! is the part that is *not* numbers -- a fox that carries a kill away, a
//! beaver that plugs moving water, a frog that goes quiet, a bear asleep for
//! the winter -- and each of them is a few decisions taken before the shared
//! mind is asked anything (`think_first`), plus a handful of hooks where the
//! shared body has to know (`walk`'s pace, `bolt`'s first step). Written
//! into `think` it would be five more `if species ==` in a function every
//! other animal walks through; here it is one call, and a new reader can see
//! all of a beaver in one place.
//!
//! It is a child of `animals` so it can read an `Animal`'s fields, which
//! stay private to everybody else.
//!
//! ## The two things every body says now
//!
//! * **Lying down costs something.** A herd resting through the middle of
//!   the day or the small hours lies down (`Attitude::Resting`) rather than
//!   dozing on its feet, and a lying animal has to get up before it can run
//!   (`RISING_SECONDS`). That is what makes a bedded herd the one herd a
//!   careful player can reach -- and it is on the wire, so the player can
//!   see which herd that is.
//! * **A fright is a freeze first.** Something noticed at a distance gets
//!   half a second of an animal frozen with its head flung up
//!   (`Attitude::Startled`) before it goes (`freeze`). A player who stops
//!   dead in that half second, and is not seen again, has turned a bolt
//!   into a wary animal that grazes on -- which is the oldest trick in
//!   stalking, and the one decision the old instant bolt left no room for.

use super::*;
use primitive_shared::protocol::Attitude;
use primitive_shared::season::Season;
use primitive_shared::types::BlockId;

/// What the woods' animals need from the tick that nothing else in `think`
/// does, and where they put what they did.
///
/// **A context rather than six more arguments** to a function that already
/// takes ten, and rather than fields on `Animals` read through `&self`: the
/// loop that thinks holds the animals mutably, and these are the parts of
/// the herd's world that loop can lend out beside them.
pub(super) struct Wild<'a> {
    pub season: Season,
    /// Meat lying on the ground, as the tick loop last saw it
    /// (`Animals::meat_lying`).
    pub meat: &'a [(f32, f32, f32)],
    /// Cells where water moved in the last few seconds
    /// (`Animals::hear_running_water`).
    pub running: &'a [(i32, i32, i32)],
    /// What the animals did to the world this tick, for the tick loop to
    /// write (`Animals::take_edits`).
    pub edits: &'a mut Vec<Edit>,
    /// Meat a fox has its jaws on: which fox, and where the meat was
    /// (`Animals::take_meat_taken`).
    pub taken: &'a mut Vec<(EntityId, (f32, f32, f32))>,
}

/// Something an animal did to a cell of the world.
///
/// **Handed out, not written**, for the reason every other change an animal
/// makes is (`take_dung`, `take_hay_eaten`): `set_block` and its broadcast
/// are the tick loop's, and they happen after the animals' lock is let go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edit {
    /// A beaver laid a stick of its dam in this cell of moving water.
    Dam((i32, i32, i32)),
    /// A bear ate at a berry bush or a wild hive in this cell.
    Forage((i32, i32, i32)),
    /// A fox ate into a carcass lying in this cell: one cut's worth goes.
    Gnaw((i32, i32, i32)),
    /// A squirrel buried nuts in this cell of the forest floor (`hoard`).
    Cache((i32, i32, i32)),
    /// ...and dug a cache up again, in winter, and ate it.
    Dig((i32, i32, i32)),
    /// A flock of ostriches scraped a nest here and laid this many eggs in it
    /// (`ostrich`).
    Nest((i32, i32, i32), u8),
}

/// What a fox has in its jaws.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Carried {
    /// Something it killed: struck, it drops the body (`Animals::strike`).
    Kill(Species),
    /// A piece of meat it took off the ground: struck, it drops the piece.
    Meat(BlockId),
}

// ---- the body ----

/// How long an animal that was lying down takes to get up, in seconds.
///
/// **Seven tenths**: long enough that a player within a spear's throw of a
/// bedded deer gets the throw, short enough that a herd resting in the open
/// is still a herd a wolf has to be quick about. See the module doc.
pub(super) const RISING_SECONDS: f32 = 0.7;

/// How long a startled animal stands frozen before it decides, in seconds.
const FREEZE_SECONDS: (f32, f32) = (0.45, 0.85);

/// Nearer than this, in blocks, there is no freeze: a person three strides
/// away is not a sound to be placed, it is a person, and the animal goes.
const FREEZE_NEAR: f32 = 6.0;

/// How long after a freeze before an animal will freeze again, in seconds:
/// otherwise a player who froze with it and moved again would be frozen at
/// for ever, one half second at a time, and never bolted from.
const FREEZE_AGAIN: f32 = 6.0;

/// Of the animals resting, how many lie down rather than doze on their feet.
const LIE_CHANCE: f32 = 0.6;

/// Does this animal lie down to rest? The four-legged grazers and hunters.
/// Not a bird, a fish, a crab, a rat or a frog -- which rest as they stand,
/// or have no standing to rest from -- and not the beaver, which rests in
/// its lodge where nobody sees it.
pub(super) fn lies_down(species: Species) -> bool {
    matches!(
        species,
        Species::Hare
            | Species::Deer
            | Species::Boar
            | Species::Wolf
            | Species::Sheep
            | Species::Bear
            | Species::Zebra
            | Species::Antelope
            | Species::Lion
            | Species::Horse
            | Species::Fox
            | Species::Elk
    )
}

/// What a resting animal does with its body: lies down, or dozes on its
/// feet. See `lies_down`.
pub(super) fn rest(species: Species, rng: &mut Rng) -> Attitude {
    if lies_down(species) && rng.chance(LIE_CHANCE) {
        Attitude::Resting
    } else {
        Attitude::Dozing
    }
}

/// The first step of a bolt, for an animal that was lying down: it gets up.
/// Called from `bolt`, which is where every fright ends.
pub(super) fn rise(animal: &mut Animal) {
    if animal.attitude == Attitude::Resting {
        animal.rising_for = RISING_SECONDS;
        animal.attitude = Attitude::Startled;
    }
}

/// **The freeze**: something noticed at a distance, the head flung up and
/// the body still, for half a second before the bolt.
///
/// `true` when it froze, and the caller does not bolt. Only an animal that
/// was at ease -- grazing, walking, drinking -- freezes: one already wary
/// goes at once, and one that froze a moment ago does not freeze again
/// (`FREEZE_AGAIN`). Nothing that fights and nothing that flies: a flushed
/// bird is in the air before it has thought about it.
pub(super) fn freeze(animal: &mut Animal, at: (f32, f32, f32), distance: f32, rng: &mut Rng) -> bool {
    if animal.fights()
        || animal.species.flies()
        || animal.species.swims()
        || animal.freeze_for > 0.0
        || animal.wary_for > 0.0
        || distance < FREEZE_NEAR
        || !matches!(animal.mind, Mind::Idle | Mind::Wander | Mind::Drink)
    {
        return false;
    }
    let seconds = rng.range(FREEZE_SECONDS.0, FREEZE_SECONDS.1);
    animal.freeze_for = seconds + FREEZE_AGAIN;
    animal.mind = Mind::Watch;
    animal.attitude = if animal.attitude == Attitude::Resting {
        // Lying, it lifts its head where it lies; it has to get up anyway
        // before it can go (`rise`).
        Attitude::Resting
    } else {
        Attitude::Startled
    };
    animal.threat_at = Some((at.0, at.2));
    animal.wants_yaw = (at.2 - animal.at().2).atan2(at.0 - animal.at().0);
    animal.next_thought = seconds;
    true
}

/// The timers of this module, run down every tick from the top of `think`.
pub(super) fn tick(animal: &mut Animal, dt: f32) {
    animal.rising_for = (animal.rising_for - dt).max(0.0);
    animal.freeze_for = (animal.freeze_for - dt).max(0.0);
    animal.under_for = (animal.under_for - dt).max(0.0);
    animal.dam_for = (animal.dam_for - dt).max(0.0);
    animal.groggy_for = (animal.groggy_for - dt).max(0.0);
    animal.guard_for = (animal.guard_for - dt).max(0.0);
}

/// How fast it may go this tick, as a fraction of what its mind asked for.
///
/// Nought while it is getting up or asleep in its den; a third while a woken
/// bear is still half asleep (`GROGGY_SECONDS`). Read by `walk`.
pub(super) fn pace(animal: &Animal) -> f32 {
    if animal.rising_for > 0.0 || animal.denned {
        0.0
    } else if animal.groggy_for > 0.0 {
        GROGGY_PACE
    } else {
        1.0
    }
}

/// How fast it goes in the water, as a fraction of what it would go on land.
///
/// **The four that take to the water are not wading**, which is what
/// `WADE_SPEED` is for -- a deer that fell in and is floundering for the
/// bank. A duck paddles at its walk, a beaver is quicker in the water than
/// out of it (`Species::Beaver`), a frog kicks, and an elk swims as a horse
/// does: slowly, and without stopping.
pub(super) fn swim_pace(species: Species) -> f32 {
    match species {
        Species::Duck => 1.0,
        Species::Beaver => 1.35,
        Species::Frog => 0.8,
        Species::Elk => 0.55,
        // **A turtle is quick in the water** and nowhere else: its own walk is
        // a third of a block a second, and the water is where it goes when it
        // has the chance. A grass snake swims with its head up at its walk,
        // and a python as well as it moves anywhere.
        Species::Turtle => 2.5,
        Species::GrassSnake => 1.0,
        Species::Python => 1.5,
        _ => WADE_SPEED,
    }
}

/// How far an animal will stir to take what it wants, in blocks: its
/// temper, as it is today. See `Animal::fights`.
///
/// **One figure a species, with two exceptions that are about where it is
/// and not what it is**:
///
/// * *A cow elk with her calf* (`DEFEND_RANGE`). An elk is not a fighter,
///   and one that came at anybody who walked by would be a bear with
///   antlers; a mother between a player and the young one in the willows is
///   the one elk that does, and a player who sees the calf first has been
///   told.
/// * *A bear at its food in autumn* (`GUARD_RANGE`). A bear is half again
///   as quick to take offence at a berry patch or a hive it is eating from
///   as it is walking through a wood: see `forage`.
pub(super) fn provoke_range(animal: &Animal) -> f32 {
    if animal.denned {
        return 0.0;
    }
    match animal.species {
        Species::Elk if animal.young.is_some() => DEFEND_RANGE,
        Species::Bear if animal.guard_for > 0.0 => GUARD_RANGE,
        // ...and an ostrich on its watch at the nest: see `ostrich`.
        Species::Ostrich if super::ostrich::guarding(animal) => super::ostrich::NEST_GUARD,
        species => species.provoke_range(),
    }
}

/// How far a cow elk will let anybody come at her calf, in blocks.
const DEFEND_RANGE: f32 = 8.0;

/// How near a bear at its food lets anybody come, in blocks: twice its
/// temper on the move.
const GUARD_RANGE: f32 = 9.0;

/// How long a bear keeps guarding the food it ate at, in seconds.
const GUARD_SECONDS: f32 = 25.0;

/// What a fox's jaws do to what it catches: a grouse, a duck or a rat in
/// one bite, a hare in two. `Species::damage` is nought for the fox, because
/// it has no blow for a person, and that figure is the one `bite` uses for a
/// wolf's. Taken off the prey's health as it stands (`settle_bites`) -- one
/// bite has to be the whole of a bird, because a grouse that survives the
/// first is in the air before the second.
pub(super) const FOX_BITE: f32 = 16.0;

// ---- the whole of it, asked first ----

/// **What the woods' animals think before anything else is asked.**
///
/// `true` when it took the thought and `think` goes no further. Called once
/// per thought (not per tick), after the shared timers and before the
/// shore, the senses or the grazing.
#[allow(clippy::too_many_arguments)]
pub(super) fn think_first(
    animal: &mut Animal,
    figures: &[Figure],
    seen: &Neighbours,
    world: &dyn BlockWorld,
    rng: &mut Rng,
    time_of_day: f32,
    wild: &mut Wild<'_>,
) -> bool {
    match animal.species {
        Species::Bear => hibernate(animal, figures, wild) || forage(animal, figures, world, rng, wild),
        Species::Fox => fox(animal, figures, seen, world, rng, time_of_day, wild),
        Species::Beaver => beaver(animal, figures, world, rng, wild),
        Species::Duck => duck(animal, figures, rng),
        Species::Frog => frog(animal, figures, seen, world, rng),
        Species::Elk => {
            // **Dawn and dusk at the water.** An elk goes to stand in the bog
            // or the lake at the two ends of the day, and nothing else about
            // it is as reliable: the place to wait for one is the water's
            // edge at first light, with the wind in your face. Through the
            // thirst the herd already has, so it walks there by the same
            // rule a deer does and stands there by the same `Mind::Drink`.
            let t = time_of_day.rem_euclid(1.0);
            let twilight = (0.2..0.32).contains(&t) || (0.68..0.8).contains(&t);
            if twilight && animal.thirst < THIRSTY_AT && animal.wary_for <= 0.0 && rng.chance(0.3) {
                animal.thirst = THIRSTY_AT;
            }
            false
        }
        _ => false,
    }
}

// ---- the bear's year ----

/// How long a bear woken in its den stays half asleep, in seconds, and how
/// fast it moves meanwhile.
///
/// **The mercy in waking one**: three and a half seconds of an animal that
/// can barely stand, which is how long a player has to be somewhere else --
/// and then the angriest thing in the world (`wake`), with a grudge twice
/// its summer one. Whoever woke it had the three seconds to decide.
const GROGGY_SECONDS: f32 = 3.5;
const GROGGY_PACE: f32 = 0.3;

/// How far a sleeping bear hears, in blocks per unit of loudness
/// (`Gait::loudness`).
///
/// **A bear hears as far as the noise carries**, which is the whole rule:
/// creeping (0.3) is under a block and a half, so a player can crawl into a
/// den and out again; walking (1.0) is four and a half, so walking up to
/// look at it wakes it; running or working (2.0 and more) is nine and more,
/// so chopping a tree beside a den is how most people find one.
const WAKES_PER_LOUDNESS: f32 = 4.5;

/// **A bear asleep for the winter.** `true` while it sleeps.
///
/// It lies where the spawner put it -- under a roof of rock or roots
/// (`Animals::populate`) -- and does not move, feed or notice anything it
/// cannot hear. What wakes it is a blow (`struck`) or a person loud enough,
/// near enough (`WAKES_PER_LOUDNESS`), and the spring.
fn hibernate(animal: &mut Animal, figures: &[Figure], wild: &Wild<'_>) -> bool {
    if !animal.denned {
        return false;
    }
    if wild.season != Season::Winter {
        // The spring: it gets up of its own accord, hungry.
        animal.denned = false;
        animal.attitude = Attitude::Easy;
        return false;
    }
    for figure in figures {
        let distance = (figure.at.0 - animal.at().0).hypot(figure.at.2 - animal.at().2);
        if distance <= figure.loudness * WAKES_PER_LOUDNESS {
            wake(animal, figure.at, GROGGY_SECONDS);
            return true;
        }
    }
    animal.mind = Mind::Idle;
    animal.attitude = Attitude::Resting;
    animal.next_thought = 1.0;
    true
}

/// A denned bear woken: slow for `groggy` seconds, and then furious.
pub(super) fn wake(animal: &mut Animal, by: (f32, f32, f32), groggy: f32) {
    animal.denned = false;
    animal.groggy_for = groggy;
    animal.angry_for = animal.species.grudge_seconds() * 2.0;
    animal.threat_at = Some((by.0, by.2));
    animal.wants_yaw = (by.2 - animal.at().2).atan2(by.0 - animal.at().0);
    animal.mind = Mind::Recover;
    animal.attitude = Attitude::Startled;
    animal.next_thought = groggy;
}

/// What a blow does to an animal that this module keeps a state for: a
/// denned bear wakes (quicker than one that was only heard -- it has been
/// hurt), and a fox lets go of what it was carrying. Called from
/// `Animals::strike` before the blow is settled; what the fox dropped comes
/// back for the caller to put on the ground.
pub(super) fn struck(animal: &mut Animal, from: (f32, f32, f32)) -> Option<Carried> {
    if animal.denned {
        wake(animal, from, GROGGY_SECONDS * 0.4);
    }
    animal.carrying.take()
}

/// How far, in blocks, a bear in autumn looks for berries and wild hives.
const FORAGE_REACH: i32 = 9;

/// How often a bear looks for food, in seconds: the scan is a disc of
/// columns, and a bear ambling between two bushes has no need to repeat it
/// every thought.
const FORAGE_SCAN_SECONDS: f32 = 8.0;

/// How often a feeding bear takes a mouthful, in seconds: a berry bush is
/// stripped in one, a full hive in three.
const FORAGE_BITE_SECONDS: f32 = 6.0;

/// **A bear in autumn goes to the berries and the hives, and minds them.**
///
/// What an autumn wood is, and why a player's own honey is not safe in one:
/// a bear that has found a berry patch or a wild hive eats it bare
/// (`Edit::Forage`) and stands its ground over it (`guard_for`, and
/// `GUARD_RANGE` in `provoke_range`). So the berry bushes a player picked all
/// summer are a place to look before walking into in September, and a hive
/// with a bear at it is a hive that can wait.
///
/// The target is kept in `bound_for` -- a bird's field, meaning the same
/// thing, "where it is going" -- and looked for once every
/// `FORAGE_SCAN_SECONDS` (`next_home_scan`, another bird's field for its own
/// scan clock).
fn forage(animal: &mut Animal, figures: &[Figure], world: &dyn BlockWorld, rng: &mut Rng, wild: &mut Wild<'_>) -> bool {
    // **Not "nobody in its head"**: a bear smells a person across a whole
    // clearing (`Species::nose`) and keeps them as its `target` while it
    // watches, and a bear that would not eat while anybody was downwind of it
    // never ate. What stops the meal is a grudge, or somebody inside the guard
    // (below).
    if wild.season != Season::Autumn || animal.angry_for > 0.0 {
        return false;
    }
    // **A person inside the guard comes first**, whether or not it is already
    // eating: the shared mind decides about them (`think_hunter`), and a bear
    // minding its food is quicker to come at them there (`provoke_range`).
    // Asked only of the guard, so it could not be a bear that goes on eating
    // with somebody standing at the hive -- which is what this said when it
    // let a feeding bear keep the thought.
    if figures.iter().any(|f| (f.at.0 - animal.at().0).hypot(f.at.2 - animal.at().2) <= GUARD_RANGE) {
        return false;
    }
    if animal.bound_for.is_none() && animal.next_home_scan <= 0.0 {
        animal.next_home_scan = FORAGE_SCAN_SECONDS;
        animal.bound_for = autumn_food(world, animal.at());
    }
    let Some((fx, fz)) = animal.bound_for else {
        return false;
    };
    let (dx, dz) = (fx - animal.at().0, fz - animal.at().2);
    if dx.hypot(dz) > FEEDING_REACH + 0.6 {
        animal.mind = Mind::Wander;
        animal.wants_yaw = open_heading(world, animal, dz.atan2(dx));
        animal.next_thought = rng.range(0.5, 1.0);
        return true;
    }
    // At the food: head down in it, and minding it.
    animal.mind = Mind::Idle;
    animal.attitude = Attitude::Feeding;
    animal.wants_yaw = dz.atan2(dx);
    animal.guard_for = GUARD_SECONDS;
    animal.next_thought = rng.range(1.0, 2.0);
    if animal.dam_for <= 0.0 {
        animal.dam_for = FORAGE_BITE_SECONDS;
        let cell = (fx.floor() as i32, animal.at().1.floor() as i32, fz.floor() as i32);
        match food_cell(world, cell) {
            Some(cell) => wild.edits.push(Edit::Forage(cell)),
            // Eaten bare (or picked while it walked over): look again.
            None => animal.bound_for = None,
        }
    }
    true
}

/// Is this block a bear's autumn food: a bush with berries on it, or a wild
/// hive with honey in it?
pub(super) fn is_autumn_food(block: BlockId) -> bool {
    use primitive_shared::types::{block_kind, BLOCK_BERRY_BUSH, BLOCK_WILD_HIVE};
    match block_kind(block) {
        BLOCK_BERRY_BUSH => true,
        BLOCK_WILD_HIVE => primitive_shared::bees::honey_in(block) > 0,
        _ => false,
    }
}

/// The food cell at or beside `near`, three high: a hive hangs on a trunk
/// and a bush stands a block up a bank.
fn food_cell(world: &dyn BlockWorld, near: (i32, i32, i32)) -> Option<(i32, i32, i32)> {
    for dy in -1..=2 {
        for (dx, dz) in [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)] {
            let cell = (near.0 + dx, near.1 + dy, near.2 + dz);
            if world.block(cell.0, cell.1, cell.2).is_some_and(is_autumn_food) {
                return Some(cell);
            }
        }
    }
    None
}

/// The nearest berry bush or honey hive within `FORAGE_REACH`, as a point on
/// the ground.
fn autumn_food(world: &dyn BlockWorld, at: (f32, f32, f32)) -> Option<(f32, f32)> {
    let (cx, cy, cz) = (at.0.floor() as i32, at.1.floor() as i32, at.2.floor() as i32);
    let mut best: Option<((f32, f32), i32)> = None;
    for dz in -FORAGE_REACH..=FORAGE_REACH {
        for dx in -FORAGE_REACH..=FORAGE_REACH {
            let d2 = dx * dx + dz * dz;
            if d2 > FORAGE_REACH * FORAGE_REACH || best.is_some_and(|(_, b)| b <= d2) {
                continue;
            }
            if (-1..=3).any(|dy| world.block(cx + dx, cy + dy, cz + dz).is_some_and(is_autumn_food)) {
                best = Some((((cx + dx) as f32 + 0.5, (cz + dz) as f32 + 0.5), d2));
            }
        }
    }
    best.map(|(at, _)| at)
}

// ---- the fox ----

/// How long a fox carries a kill before it has eaten it where it was going,
/// in seconds.
const CARRY_SECONDS: f32 = 60.0;

/// How far a fox smells meat left lying, in blocks.
const MEAT_SMELLED: f32 = 18.0;

/// How near a fox has to be to take a piece of meat, in blocks.
const JAWS_REACH: f32 = 1.2;

/// How near a person has to be to a piece of meat for a fox to leave it, in
/// blocks: by day, and at night. **The dark is half the fox's nerve**: a
/// haunch left by the fire at dusk is a haunch a fox walks up to while the
/// cook is ten paces off with their back turned.
const MEAT_GUARDED: (f32, f32) = (12.0, 5.0);

/// **The fox**: carry the kill away, take the meat left out, eat into the
/// carcass nobody came back for, and hunt what is small. See `Species::Fox`
/// for what each of those asks of a player.
///
/// Running from people is not here: a fox runs from a person by the same
/// senses and the same bolt a hare does, which is `think`'s, and this
/// returns `false` whenever there is nothing of its own to do.
#[allow(clippy::too_many_arguments)]
fn fox(
    animal: &mut Animal,
    figures: &[Figure],
    seen: &Neighbours,
    world: &dyn BlockWorld,
    rng: &mut Rng,
    time_of_day: f32,
    wild: &mut Wild<'_>,
) -> bool {
    let nearest_person = figures
        .iter()
        .map(|f| (f.at, (f.at.0 - animal.at().0).hypot(f.at.2 - animal.at().2)))
        .min_by(|a, b| a.1.total_cmp(&b.1));
    // **Carrying: going home**, away from whoever is nearest and into cover,
    // at a trot. The kill is eaten where it was going; nothing of it comes
    // back unless somebody stops the fox on the way (`struck`).
    if animal.carrying.is_some() {
        if animal.fed_for < Species::Fox.fed_seconds() - CARRY_SECONDS {
            animal.carrying = None;
            return false;
        }
        let away = match nearest_person {
            Some((at, _)) => (animal.at().2 - at.2).atan2(animal.at().0 - at.0),
            None => animal.wants_yaw,
        };
        animal.mind = Mind::Wander;
        animal.attitude = Attitude::Easy;
        // **Out of a building the way it came in**: under a roof, by the
        // first step of the shortest way to open sky (`way_to_the_sky`), and
        // re-aimed every few strides so it takes the next one. None of
        // `way_out`'s sixteen headings threads a one-cell door from the back
        // of a hen house, which is why the search is here at all.
        //
        // **Not a line to where it last stood outside.** That was the version
        // before this: `home` kept the last open spot it thought on, and the fox
        // made for it in a straight line. From a back corner that line
        // crosses the wall beside the door, not the door, and the fox slid
        // along the stone toward the gap at a fifth of a block a second: a
        // full run of the scenarios watched it do that for twelve seconds
        // with the grouse in its jaws, and runs that passed had it crawling.
        let covered = roofed(world, animal.at());
        animal.wants_yaw = match covered.then(|| way_to_the_sky(world, animal)).flatten() {
            Some(yaw) => yaw,
            None => way_out(world, animal, away),
        };
        animal.next_thought = if covered { rng.range(0.15, 0.3) } else { rng.range(0.6, 1.2) };
        return true;
    }
    if animal.fed_for > 0.0 {
        return false;
    }
    // **Something small in sight**: the wolf's chase, at a fox's size.
    if let Some((prey, prey_at)) = seen.quarry {
        animal.quarry = Some(prey);
        let (dx, dz) = (prey_at.0 - animal.at().0, prey_at.2 - animal.at().2);
        animal.mind = if dx.hypot(dz) <= animal.species.awareness() * CHASE_FRACTION {
            Mind::Chase
        } else {
            Mind::Wander
        };
        animal.attitude = Attitude::Stalking;
        // **Through the door, not at the wall beside it.** Straight at the
        // bird is right in the open and wrong at a hen house: a fox that came
        // up a stride to one side of the door aimed through the jamb and
        // stood pressed into the stone for the rest of the minute, while the
        // grouse wandered out past it and away -- "a fox at the open door of
        // a coop with a grouse in it came away with nothing", one run of the
        // scenarios in three, the runs being the ones whose fox set off on a
        // first heading that put it north of the doorway. Where the
        // straight line is walled, the first step of the shortest way over
        // the floor to the bird's cell (`way_to`) -- the search the carrying
        // fox already makes for the way *out* (`way_to_the_sky`).
        let distance = dx.hypot(dz);
        let straight = dz.atan2(dx);
        // ...and walled too where the line is clear and the *head* is not: a
        // fox standing in the doorway a hand off its middle, aimed at a bird
        // in the far corner, has the line through the room and its muzzle in
        // the jamb (`nose_in_a_wall`), and stood pushing at it for the rest
        // of the minute. It came up the doorway on that line once the turn
        // was eased (`motion::turn`) where it used to swing in square.
        let walled = clear_run(world, animal, straight, distance.floor()) + 1.0 < distance.floor()
            || nose_in_a_wall_at(world, animal, straight);
        animal.wants_yaw = if walled { way_to(world, animal, prey_at).unwrap_or(straight) } else { straight };
        animal.next_thought = if walled { rng.range(0.15, 0.3) } else { rng.range(0.25, 0.5) };
        return true;
    }
    animal.quarry = None;
    // **Meat left out**, with nobody near enough and no fire beside it.
    let guarded = if is_night(time_of_day) { MEAT_GUARDED.1 } else { MEAT_GUARDED.0 };
    let meat = wild
        .meat
        .iter()
        .copied()
        .filter(|&m| (m.0 - animal.at().0).hypot(m.2 - animal.at().2) <= MEAT_SMELLED)
        .filter(|&m| !figures.iter().any(|f| (f.at.0 - m.0).hypot(f.at.2 - m.2) <= guarded))
        .filter(|&m| lit_fire_near(world, m, FIRE_RADIUS).is_none())
        .min_by(|a, b| {
            let d = |m: &(f32, f32, f32)| (m.0 - animal.at().0).hypot(m.2 - animal.at().2);
            d(a).total_cmp(&d(b))
        });
    if let Some(m) = meat {
        let (dx, dz) = (m.0 - animal.at().0, m.2 - animal.at().2);
        animal.wants_yaw = dz.atan2(dx);
        if dx.hypot(dz) <= JAWS_REACH {
            wild.taken.push((animal.id, m));
            animal.mind = Mind::Idle;
            animal.next_thought = 0.3;
        } else {
            animal.mind = Mind::Wander;
            animal.attitude = Attitude::Stalking;
            animal.next_thought = rng.range(0.3, 0.6);
        }
        return true;
    }
    // **A carcass nobody came back for**: it eats into it, a cut at a time.
    if let Some(carrion) = carrion_near(world, animal.at(), CARRION_RADIUS) {
        let (dx, dz) = (carrion.0 - animal.at().0, carrion.2 - animal.at().2);
        animal.wants_yaw = dz.atan2(dx);
        if dx.hypot(dz) <= FEEDING_REACH {
            wild.edits.push(Edit::Gnaw((carrion.0.floor() as i32, carrion.1.floor() as i32, carrion.2.floor() as i32)));
            animal.fed_for = Species::Fox.fed_seconds() * 0.5;
            animal.mind = Mind::Idle;
            animal.attitude = Attitude::Feeding;
            animal.next_thought = rng.range(2.0, 4.0);
        } else {
            animal.mind = Mind::Wander;
            animal.wants_yaw = open_heading(world, animal, dz.atan2(dx));
            animal.next_thought = rng.range(0.4, 0.9);
        }
        return true;
    }
    false
}

/// **Which way a fox with a kill goes**: the heading with the most open
/// ground in front of it, with "away from whoever is watching" to settle the
/// ties.
///
/// Two ways were tried first and both left the fox standing in a hen house
/// with the bird in its jaws. *Straight away*, or the nearest cover that way,
/// is the back wall -- stone is cover (`is_cover`). *A flight's weighing*
/// (`escape_heading`) still pays most for away and treats a heading toward
/// the person as a cost, and the door of a coop is on the side the person is
/// watching from. What a fox leaving a coop actually does is go out the way
/// it came in, which is the one way with any room in it: so room counts
/// most, `WAY_OUT_REACH` blocks of it, and away is worth two.
fn way_out(world: &dyn BlockWorld, animal: &Animal, away: f32) -> f32 {
    const HEADINGS: usize = 16;
    let mut best = (away, f32::MIN);
    for i in 0..HEADINGS {
        let yaw = i as f32 / HEADINGS as f32 * std::f32::consts::TAU;
        let room = clear_run(world, animal, yaw, WAY_OUT_REACH);
        let score = room + 2.0 * (yaw - away).cos();
        if score > best.1 {
            best = (yaw, score);
        }
    }
    best.0
}

/// **The first step out from under a roof**: a heading at the centre of the
/// next cell on the shortest way, over the floor, to a cell with open sky
/// above it -- or `None` if there is none within `SKY_SEARCH` cells.
///
/// **A search, where everything else an animal does is steering**, and the
/// parent module's rule against paths still holds, because of what it
/// searches: only floor under a roof, a cell at a time by `footing` -- the
/// same step up and step down `walk` allows. A pit is open to the sky, so an
/// animal in one never searches at all; one whose walls are too tall to step
/// has no way out to find. What it finds is a door, which is the thing a
/// fox in a hen house needs and nothing a trap depends on.
///
/// The target is the *centre* of the neighbouring cell: from anywhere in its
/// own cell a line to that point stays inside the two cells, so it never
/// crosses the jamb of the door it is going through.
fn way_to_the_sky(world: &dyn BlockWorld, animal: &Animal) -> Option<f32> {
    first_step(world, animal, |_, centre, stands| !roofed(world, (centre.0, stands, centre.2)))
}

/// **The first step over the floor toward `target`'s cell**: the same search
/// as `way_to_the_sky`, ending at the cell the quarry stands in rather than
/// at open sky. What takes a hunting fox through the door of a hen house
/// instead of into the wall beside it; `None` if the cell is not within
/// `SKY_SEARCH` cells of floor, which leaves the straight line.
fn way_to(world: &dyn BlockWorld, animal: &Animal, target: (f32, f32, f32)) -> Option<f32> {
    let goal = (target.0.floor() as i32, target.2.floor() as i32);
    first_step(world, animal, |cell, _, _| cell == goal)
}

/// The heading at the centre of the first cell on the shortest way over the
/// floor, a cell at a time by `footing`, to a cell `arrived` says yes to.
fn first_step(
    world: &dyn BlockWorld,
    animal: &Animal,
    arrived: impl Fn((i32, i32), (f32, f32, f32), f32) -> bool,
) -> Option<f32> {
    let start = animal.at();
    let origin = (start.0.floor() as i32, start.2.floor() as i32);
    let mut seen = std::collections::HashSet::from([origin]);
    let mut queue = std::collections::VecDeque::from([(origin, start.1, None::<(i32, i32)>)]);
    while let Some((cell, y, first)) = queue.pop_front() {
        for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let next = (cell.0 + dx, cell.1 + dz);
            if seen.len() >= SKY_SEARCH || !seen.insert(next) {
                continue;
            }
            let centre = (next.0 as f32 + 0.5, y, next.1 as f32 + 0.5);
            let Some(stands) = footing(world, centre, animal.species) else {
                continue;
            };
            let first = first.unwrap_or(next);
            if arrived(next, centre, stands) {
                let (tx, tz) = (first.0 as f32 + 0.5, first.1 as f32 + 0.5);
                return Some((tz - start.2).atan2(tx - start.0));
            }
            queue.push_back((next, stands, Some(first)));
        }
    }
    None
}

/// How many cells `way_to_the_sky` looks at before it gives up: a barn's
/// floor. Every tick of a carrying fox under a roof can ask, so this is its
/// whole cost -- a hundred block reads a quarter of a second, for the one
/// fox that has a bird in its jaws.
const SKY_SEARCH: usize = 96;

/// How far ahead `way_out` counts room, in blocks: past the door of a hen
/// house and a stride into the open.
const WAY_OUT_REACH: f32 = 8.0;

/// What a fox did when the tick loop took the meat it had its jaws on off
/// the ground: `Some` block if there was still something there.
pub(super) fn took(animal: &mut Animal, block: Option<BlockId>) {
    if let Some(block) = block {
        animal.carrying = Some(Carried::Meat(block));
        animal.fed_for = Species::Fox.fed_seconds();
    }
}

// ---- the beaver ----

/// How far from its stretch of water a beaver goes, in blocks.
const BEAVER_RANGE: f32 = 14.0;

/// How far a beaver hears moving water, in blocks.
///
/// **It is the sound that sends it**, and that is the animal as it really
/// is: a beaver piles sticks on the noise of water going somewhere, and the
/// only water going anywhere in this world is water somebody or something
/// has let out (`water`). So a drain cut from a pond, a trench led off a
/// river to a field, a lake let out through its bank -- anything that
/// *moves* within twenty blocks of a beaver -- gets a dam on it.
const RUNNING_WATER_HEARD: f32 = 20.0;

/// How near a beaver has to be to lay a stick, in blocks.
const DAM_REACH: f32 = 1.8;

/// How long a beaver takes over each stick, in seconds.
const DAM_SECONDS: f32 = 7.0;

/// How long a beaver stays under after it dives, in seconds: less than a
/// breath (`survival::BREATH_SECONDS`), and long enough that whoever made
/// it dive has walked on.
const DIVE_SECONDS: (f32, f32) = (6.0, 11.0);

/// **The beaver**: keep to its water, dive when anybody comes, and go to the
/// sound of moving water and stop it.
fn beaver(animal: &mut Animal, figures: &[Figure], world: &dyn BlockWorld, rng: &mut Rng, wild: &mut Wild<'_>) -> bool {
    // A person near: the shared mind's bolt, which dives if it is in the
    // water (`plunge`).
    if figures.iter().any(|f| (f.at.0 - animal.at().0).hypot(f.at.2 - animal.at().2) <= animal.species.awareness()) {
        return false;
    }
    // Moving water it can hear: the nearest cell of it, and a stick on it.
    let heard = wild
        .running
        .iter()
        .map(|&c| ((c.0 as f32 + 0.5, c.1 as f32, c.2 as f32 + 0.5), c))
        .filter(|(at, _)| (at.0 - animal.at().0).hypot(at.2 - animal.at().2) <= RUNNING_WATER_HEARD)
        .min_by(|a, b| {
            let d = |at: &(f32, f32, f32)| (at.0 - animal.at().0).hypot(at.2 - animal.at().2);
            d(&a.0).total_cmp(&d(&b.0))
        });
    if let Some((at, cell)) = heard {
        let (dx, dz) = (at.0 - animal.at().0, at.2 - animal.at().2);
        animal.wants_yaw = dz.atan2(dx);
        if dx.hypot(dz) <= DAM_REACH {
            animal.mind = Mind::Idle;
            // Working: head down at the water.
            animal.attitude = Attitude::Feeding;
            animal.next_thought = rng.range(1.0, 2.0);
            if animal.dam_for <= 0.0 {
                animal.dam_for = DAM_SECONDS;
                wild.edits.push(Edit::Dam(cell));
            }
        } else {
            animal.mind = Mind::Wander;
            animal.next_thought = rng.range(0.4, 0.8);
        }
        return true;
    }
    // Keep to its water.
    if let Some((hx, hz)) = animal.home {
        let (dx, dz) = (hx - animal.at().0, hz - animal.at().2);
        if dx.hypot(dz) > BEAVER_RANGE {
            animal.mind = Mind::Wander;
            animal.wants_yaw = open_heading(world, animal, dz.atan2(dx));
            animal.next_thought = rng.range(1.0, 2.0);
            return true;
        }
    }
    false
}

/// **Into the water, or under it**: the first step of a bolt for an animal
/// that dives. `true` when it took the bolt.
///
/// In the water already, it goes under (`under_for`), and `walk` sinks it
/// instead of floating it. On the bank, it makes for the water rather than
/// away from what frightened it -- which is the whole of why a beaver is
/// caught on the bank by somebody between it and the stream, and never by
/// somebody behind it.
pub(super) fn plunge(animal: &mut Animal, world: &dyn BlockWorld, away: f32) -> bool {
    if !animal.species.dives() {
        return false;
    }
    animal.mind = Mind::Flee;
    animal.next_thought = FLEE_SECONDS;
    // **On the water is its feet in it**, not its middle. A beaver floats
    // with its middle at the surface, and bobs: `afloat` and `in_liquid`
    // (both asked at the middle) are true one tick and false the next. A
    // fright that landed on a false tick used to send the beaver "to the
    // water" -- across the surface of the pond it was already swimming in,
    // with a player on the bank watching it paddle off instead of going
    // under, one run in three of the scenario that says it goes under.
    let feet = (animal.position.0.floor() as i32, animal.position.1.floor() as i32, animal.position.2.floor() as i32);
    let feet_wet = world.block(feet.0, feet.1, feet.2).is_some_and(primitive_shared::types::is_liquid);
    if animal.afloat || feet_wet || in_liquid(world, animal.position, animal.species) {
        // How long this dive is, from the animal and where it went under:
        // `bolt` has no dice to hand, and two beavers diving off one bank
        // should not come up together.
        let salt = u64::from(animal.at().0.to_bits()) ^ u64::from(animal.at().2.to_bits()).rotate_left(21);
        animal.under_for = DIVE_SECONDS.0 + (DIVE_SECONDS.1 - DIVE_SECONDS.0) * spread(animal.id, salt);
        animal.wants_yaw = away;
        return true;
    }
    match water_near(world, animal) {
        Some((wx, wz)) => {
            animal.wants_yaw = (wz - animal.at().2).atan2(wx - animal.at().0);
            true
        }
        None => false,
    }
}

// ---- the duck ----

/// How far from its water a duck walks before it flies back instead, in
/// blocks.
const DUCK_WALKS: f32 = 10.0;

/// **The duck**: on its water, and back to it. The fright is the fowl's --
/// up and away (`bolt` for anything that `flies`) -- and what is here is
/// the coming back: a flock that went up off a pond comes down on the same
/// pond, which is what makes waiting in the reeds for it worth doing.
fn duck(animal: &mut Animal, figures: &[Figure], rng: &mut Rng) -> bool {
    if figures.iter().any(|f| (f.at.0 - animal.at().0).hypot(f.at.2 - animal.at().2) <= animal.species.awareness()) {
        return false;
    }
    if animal.afloat {
        // On the water: paddle about and dabble. The dabble is the feeding
        // attitude on the water (`attitude_now`), drawn tail-up.
        if rng.chance(0.45) {
            animal.mind = Mind::Idle;
            animal.attitude = Attitude::Feeding;
            animal.next_thought = rng.range(2.0, 4.5);
        } else {
            animal.mind = Mind::Wander;
            animal.attitude = Attitude::Easy;
            animal.wants_yaw += rng.range(-1.2, 1.2);
            animal.next_thought = rng.range(1.5, 3.5);
        }
        return true;
    }
    let Some(home) = animal.home else {
        return false;
    };
    let (dx, dz) = (home.0 - animal.at().0, home.1 - animal.at().2);
    let out = dx.hypot(dz);
    if out > DUCK_WALKS {
        // Too far to waddle: fly. The bird's own flight home, landing where
        // it lands -- on the water it was making for.
        animal.bound_for = Some(home);
        animal.flight_ceiling = f32::NEG_INFINITY;
        animal.mind = Mind::Homing;
        animal.wants_yaw = dz.atan2(dx);
        animal.next_thought = rng.range(0.4, 0.8);
        return true;
    }
    if out > 1.0 {
        animal.mind = Mind::Wander;
        animal.attitude = Attitude::Easy;
        animal.wants_yaw = dz.atan2(dx);
        animal.next_thought = rng.range(0.6, 1.2);
        return true;
    }
    false
}

// ---- the frog ----

/// How long a frog stays quiet after something moved near it, in seconds.
///
/// **Long enough to be heard as a silence**: a chorus that dropped out for
/// two seconds is a hiccup, one that is out for a quarter of a minute on
/// one side of the marsh is somebody over there.
const HUSH_SECONDS: f32 = 15.0;

/// How far a frog goes quiet round anything that means harm -- a wolf, a
/// boar, a bear, a fox -- in blocks. Twelve, the old chorus's number: wider
/// than any frog runs from, so the silence travels with whatever is moving
/// along the bank, and under a wolf's own awareness (eighteen), so a player
/// who hears the frogs stop has a few seconds before the wolf has them.
pub(super) const FROG_HUSHES_FOR: f32 = 12.0;

/// How far a frog hears a person, in blocks: four, and six more for every
/// unit of how loud they are (`Gait::loudness`). A creeping player is heard
/// at six, a walking one at ten, a running one at sixteen.
const HUSH_REACH: (f32, f32) = (4.0, 6.0);

/// Does a frog hear this person, this far off? See `HUSH_REACH`.
fn frog_hears(figure: &Figure, distance: f32) -> bool {
    distance <= HUSH_REACH.0 + HUSH_REACH.1 * figure.loudness
}

/// **Would a frog that is still singing go quiet for somebody, if it thought
/// now?** Asked by `think`'s listen between thoughts, twice a second, which
/// brings the next thought forward when it says yes.
///
/// **The frog's own reach, not the shared ears'.** The listen used to be
/// `notice` and nothing else, which hears a walker at `Species::hearing` --
/// seven blocks for a frog -- while the frog goes quiet at ten and bolts
/// inside five (`awareness`). At ease a frog thinks every two to five
/// seconds, so a frog went quiet at ten only if one of those thoughts
/// happened to fall in the second and a bit the walk spends between ten and
/// five. Otherwise the listen was its only other chance, and that left it two
/// blocks, seven to five, while a walker covers two and a bit between
/// listens: mostly the frog went quiet with the player a few strides off,
/// and now and then the listen stepped clean over the two blocks and the
/// frog bolted for the water without going quiet first. The marsh scenario
/// went red so in one or two runs of sixteen with four copies of it running
/// at once. The dice it lost on come from the clock (`Animals::new`), so a
/// player walking up to a pond drew the same lottery. With the listen
/// reaching as far as the hush, a walker is heard between ten and eight
/// blocks off, still more than half a second short of the bolt.
///
/// Only for people: an animal that means harm (`FROG_HUSHES_FOR`) is still
/// noticed at the thought, which is the only tick the neighbour scan is paid
/// for.
pub(super) fn frog_would_hush(animal: &Animal, figures: &[Figure]) -> bool {
    animal.species == Species::Frog
        && animal.wary_for <= 0.0
        && figures.iter().any(|f| frog_hears(f, (f.at.0 - animal.at().0).hypot(f.at.2 - animal.at().2)))
}

/// **The frog**: goes quiet when anything comes near, and keeps to its water.
///
/// The quiet is `Attitude::Alert` held for `HUSH_SECONDS` -- the client's
/// chorus is sung only by frogs at ease (`soundscape::calls`) -- and the frog
/// is still sitting there while it is quiet: it is not afraid yet, it has
/// only stopped. Near enough to be a danger, the shared mind's bolt sends it
/// for the water (`plunge`).
fn frog(animal: &mut Animal, figures: &[Figure], seen: &Neighbours, world: &dyn BlockWorld, rng: &mut Rng) -> bool {
    let heard = figures
        .iter()
        .map(|f| (f.at, (f.at.0 - animal.at().0).hypot(f.at.2 - animal.at().2), f))
        .find(|&(_, d, f)| frog_hears(f, d))
        .map(|(at, d, _)| (at, d))
        .or_else(|| seen.threat.map(|at| (at, (at.0 - animal.at().0).hypot(at.2 - animal.at().2))));
    if let Some((at, distance)) = heard {
        animal.wary_for = animal.wary_for.max(HUSH_SECONDS);
        animal.threat_at = Some((at.0, at.2));
        if distance <= animal.species.awareness() {
            // Near: the shared mind decides, and the bolt is for the water.
            return false;
        }
        animal.mind = Mind::Idle;
        animal.attitude = Attitude::Alert;
        animal.next_thought = rng.range(0.8, 1.6);
        return true;
    }
    if animal.wary_for > 0.0 {
        // Still quiet, still sitting.
        animal.mind = Mind::Idle;
        animal.attitude = Attitude::Alert;
        animal.next_thought = rng.range(1.0, 2.0);
        return true;
    }
    if let Some((hx, hz)) = animal.home {
        let (dx, dz) = (hx - animal.at().0, hz - animal.at().2);
        if dx.hypot(dz) > 5.0 {
            animal.mind = Mind::Wander;
            animal.wants_yaw = open_heading(world, animal, dz.atan2(dx));
            animal.next_thought = rng.range(0.8, 1.6);
            return true;
        }
    }
    // Sitting, singing: the frog's whole calm.
    animal.mind = if rng.chance(0.15) { Mind::Wander } else { Mind::Idle };
    animal.attitude = Attitude::Easy;
    animal.next_thought = rng.range(2.0, 5.0);
    true
}

// ---- where they come from ----

/// How many of the water's three a player has about them at most.
const BANK_ANIMALS_PER_PLAYER: usize = 4;

/// Does this species come from the bank spawner (`populate_banks`) rather
/// than the meadow's?
pub(super) fn from_the_bank(species: Species) -> bool {
    matches!(species, Species::Beaver | Species::Duck | Species::Frog)
}

/// Is it about in this season? The duck is gone south and the frog is in the
/// mud for the winter; the beaver is under the ice, which is to say gone as
/// far as a player can tell.
fn in_season(species: Species, season: Season) -> bool {
    !(from_the_bank(species) && season == Season::Winter)
}

impl Animals {
    /// Hands in where meat is lying on the ground, for the foxes.
    ///
    /// **Positions and nothing else**: the fox walks to one and the tick
    /// loop, which owns the items, takes what is really there when it
    /// arrives (`take_meat_taken`, `fox_took`) -- so a haunch a player
    /// picked up in the meantime is simply not there to be taken.
    pub fn meat_lying(&mut self, at: Vec<(f32, f32, f32)>) {
        self.meat_lying = at;
    }

    /// Hands in the cells of water the flow simulation just moved, for the
    /// beavers. Remembered for `RUNNING_MEMORY` seconds, because the flow
    /// runs slower than the tick and a stream that moved a moment ago is
    /// still moving as far as an ear is concerned.
    pub fn hear_running_water(&mut self, cells: impl IntoIterator<Item = (i32, i32, i32)>) {
        for cell in cells {
            if let Some(entry) = self.running_water.iter_mut().find(|(c, _)| *c == cell) {
                entry.1 = RUNNING_MEMORY;
            } else if self.running_water.len() < RUNNING_CELLS {
                self.running_water.push((cell, RUNNING_MEMORY));
            }
        }
    }

    /// Runs the memory of moving water down. Called once a tick from `step`.
    pub(super) fn forget_running_water(&mut self, dt: f32) {
        self.running_water.retain_mut(|(_, left)| {
            *left -= dt;
            *left > 0.0
        });
    }

    /// What the animals did to the world, for the tick loop to write.
    pub fn take_edits(&mut self) -> Vec<Edit> {
        std::mem::take(&mut self.edits)
    }

    /// The foxes that have their jaws on meat, and where it was.
    pub fn take_meat_taken(&mut self) -> Vec<(EntityId, (f32, f32, f32))> {
        std::mem::take(&mut self.meat_taken)
    }

    /// What the tick loop found when a fox took the meat: see `took`.
    pub fn fox_took(&mut self, fox: EntityId, block: Option<BlockId>) {
        if let Some(animal) = self.animals.iter_mut().find(|a| a.id == fox) {
            took(animal, block);
        }
    }

    /// **The water's three: beavers on a wooded stream, ducks on still
    /// water, frogs at a marsh's edge** -- put where they live, which is a
    /// bank, rather than on a meadow's turf by `populate`.
    ///
    /// Against a cap of their own (`BANK_ANIMALS_PER_PLAYER`) as well as the
    /// world's, so a lake's ducks do not stop a wood from having deer in it.
    /// Where to look is `populate_shore`'s ring of bearings round a player;
    /// what counts is a water surface in fresh-water country with a bank
    /// beside it, and for the beaver trees near it too.
    pub(super) fn populate_banks(&mut self, world: &dyn BlockWorld, players: &[(PlayerId, (f32, f32, f32))], night: bool) {
        let wild = |animals: &[Animal]| animals.iter().filter(|a| !is_kept(a)).count();
        let banked = |animals: &[Animal]| animals.iter().filter(|a| from_the_bank(a.species)).count();
        if players.is_empty() || wild(&self.animals) >= MAX_ANIMALS {
            return;
        }
        if banked(&self.animals) >= players.len() * BANK_ANIMALS_PER_PLAYER {
            return;
        }
        let Some(&(_, origin)) = self.rng.pick(players) else {
            return;
        };
        let angle = self.rng.range(0.0, std::f32::consts::TAU);
        let distance = self.rng.range(SPAWN_MIN * 0.6, SPAWN_MAX);
        let (x, z) = (origin.0 + angle.cos() * distance, origin.2 + angle.sin() * distance);
        let Some(surface) = water_surface_under(world, x, origin.1 + 16.0, z) else {
            return;
        };
        let biome = world.biome(x.floor() as i32, z.floor() as i32).unwrap_or(UNKNOWN_COUNTRY);
        let season = self.season;
        let choices: Vec<Species> = Species::ALL
            .iter()
            .copied()
            .filter(|&s| from_the_bank(s) && s.lives_in(biome) && in_season(s, season))
            .collect();
        let total: u32 = choices.iter().map(|s| s.spawn_weight(night)).sum();
        if total == 0 {
            return;
        }
        let mut roll = self.rng.range(0.0, total as f32);
        let Some(species) = choices.iter().copied().find(|s| {
            roll -= s.spawn_weight(night) as f32;
            roll <= 0.0
        }) else {
            return;
        };
        let bank = bank_beside(world, (x, surface as f32, z));
        if species == Species::Beaver {
            let Some(bank) = bank else {
                return;
            };
            if !wooded(world, bank.0, bank.1 as i32, bank.2) {
                return;
            }
        }
        let (low, high) = primitive_shared::animals::group_size(species);
        let wanted = low + self.rng.below(high - low + 1);
        for i in 0..wanted {
            if wild(&self.animals) >= MAX_ANIMALS {
                return;
            }
            let (ox, oz) = if i == 0 {
                (0.0, 0.0)
            } else {
                let bearing = self.rng.range(0.0, std::f32::consts::TAU);
                let spread = self.rng.range(1.0, 3.0);
                (bearing.cos() * spread, bearing.sin() * spread)
            };
            let at = match (species, bank) {
                // **On the water**, feet a little under the surface so the
                // body floats where the buoyancy leaves it.
                (Species::Duck, _) => {
                    let (dx, dz) = (x + ox, z + oz);
                    match water_surface_under(world, dx, surface as f32 + 1.0, dz) {
                        Some(y) => (dx, y as f32 + 0.6, dz),
                        None => continue,
                    }
                }
                // **On the bank**, beside the water it keeps to.
                (_, Some(bank)) => {
                    let (bx, bz) = (bank.0 + ox * 0.5, bank.2 + oz * 0.5);
                    match surface_under(world, bx, bank.1 + 2.0, bz) {
                        Some(y) => (bx, y as f32, bz),
                        None => continue,
                    }
                }
                _ => return,
            };
            if !fits(world, (f64::from(at.0), f64::from(at.1), f64::from(at.2)), species) {
                continue;
            }
            if self.spawn(species, at).is_some() {
                if let Some(animal) = self.animals.last_mut() {
                    animal.home = Some((x, z));
                }
            }
        }
    }
}

/// How long a cell of moving water is remembered, in seconds.
const RUNNING_MEMORY: f32 = 6.0;

/// The most cells of moving water remembered at once. A lake let out through
/// its bank moves hundreds of cells, and a beaver needs to hear one.
const RUNNING_CELLS: usize = 96;

/// A bank beside a water surface: the nearest column within three blocks
/// whose top is dry ground within a block of the water's own level.
fn bank_beside(world: &dyn BlockWorld, water: (f32, f32, f32)) -> Option<(f32, f32, f32)> {
    let level = water.1 as i32;
    for reach in 1..=3 {
        for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (-1, -1), (1, -1), (-1, 1)] {
            let (x, z) = (water.0 + (dx * reach) as f32, water.2 + (dz * reach) as f32);
            let Some(ground) = surface_under(world, x, water.1 + 3.0, z) else {
                continue;
            };
            if (ground - 1 - level).abs() > 1 {
                continue;
            }
            let top = world.block(x.floor() as i32, ground - 1, z.floor() as i32);
            if top.is_some_and(|b| !is_liquid(b)) {
                return Some((x, ground as f32, z));
            }
        }
    }
    None
}

#[cfg(test)]
#[path = "woods_tests.rs"]
mod tests;

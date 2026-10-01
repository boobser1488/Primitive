//! The squirrel's caches and the turtle's shell: the two small animals that
//! came with the snakes, each one habit over the shared body.
//!
//! ## The squirrel
//!
//! Everything a squirrel does about a person is already the monkey's -- up the
//! nearest trunk (`Species::climbs`, `hides_in_cover`) -- and is the shared
//! mind's. What is its own is the year:
//!
//! * **In autumn it buries nuts**, one cache every minute or so
//!   (`CACHE_EVERY`), in the forest floor where it happens to be
//!   (`Edit::Cache`): a scuff of turned leaves with a handful of nuts under it
//!   (`types::BLOCK_SQUIRREL_CACHE`). A squirrel lays `CACHES` in its life.
//! * **In winter it digs them up again**, the ones it can find within
//!   `DIG_REACH` (`Edit::Dig`), a cache every minute or two.
//!
//! So the woods hold a larder that is there in November and gone by March, and
//! a player who watched where the squirrels went in October knows where it is.
//! That is the decision: rob it now, or leave it and the squirrels eat it.
//!
//! ## The turtle
//!
//! **It goes into its shell** (`Attitude::Hiding`) when a person comes within
//! `HIDES_AT`, or the moment it is struck, and stays in while anybody is
//! near; a blow on it then is a blow on a stone (`HIDDEN_BLOW`, taken off in
//! `Animals::strike`). It comes out when nobody has been within `PEEKS_AT`
//! for `PEEK_SECONDS`. So the turtle is taken by waiting at a distance and
//! being quick when the head comes out -- or by spending a spear's edge on the
//! shell.

use super::*;
use primitive_shared::protocol::Attitude;
use primitive_shared::season::Season;
use primitive_shared::types::{block_kind, BLOCK_AIR, BLOCK_SQUIRREL_CACHE};

/// How many caches one squirrel lays in its life: a winter's worth for one
/// squirrel, which is a meal or two for a person who finds them all.
pub(super) const CACHES: u8 = 6;

/// Seconds between one cache and the next, at the least and the most.
const CACHE_EVERY: (f32, f32) = (40.0, 90.0);

/// How far off a squirrel in winter finds a cache, in blocks, and how often it
/// looks.
const DIG_REACH: i32 = 8;
const DIG_EVERY: (f32, f32) = (45.0, 100.0);

/// ...and how near it has to be to dig.
const AT_THE_CACHE: f32 = 1.2;

/// How near a person comes before a turtle on land goes into its shell.
pub(super) const HIDES_AT: f32 = 3.0;

/// How far off everybody has to be before it puts its head out again, and
/// for how long.
const PEEKS_AT: f32 = 6.0;
pub(super) const PEEK_SECONDS: f32 = 6.0;

/// **What of a blow gets to a turtle in its shell**: a fifth. With the shell's
/// own `hide_armour` before it, a fist does nothing at all, a flint knife
/// takes most of an afternoon and a spear a dozen thrusts -- "blows on a
/// hidden one barely pass" -- where the same turtle with its head out is two
/// thrusts.
pub(super) const HIDDEN_BLOW: f32 = 0.2;

/// **What a squirrel or a turtle thinks first.** `true` when it took the
/// thought.
#[allow(clippy::too_many_arguments)]
pub(super) fn think_first(
    animal: &mut Animal,
    figures: &[Figure],
    world: &dyn BlockWorld,
    rng: &mut Rng,
    season: Season,
    edits: &mut Vec<woods::Edit>,
) -> bool {
    match animal.species {
        Species::Squirrel => squirrel(animal, world, rng, season, edits),
        Species::Turtle => turtle(animal, figures),
        _ => false,
    }
}

fn squirrel(animal: &mut Animal, world: &dyn BlockWorld, rng: &mut Rng, season: Season, edits: &mut Vec<woods::Edit>) -> bool {
    // Nothing of this while it is frightened or up a tree: the shared mind's.
    if matches!(animal.mind, Mind::Flee) || !animal.on_ground {
        return false;
    }
    match season {
        Season::Autumn if animal.caches < CACHES && animal.cache_for <= 0.0 => {
            animal.cache_for = rng.range(CACHE_EVERY.0, CACHE_EVERY.1);
            // **Where it stands**, if that is soft ground under the trees:
            // the cell its feet are in, over earth, with nothing in it.
            let (x, y, z) = (animal.at().0.floor() as i32, animal.at().1.floor() as i32, animal.at().2.floor() as i32);
            let floor = world.block(x, y - 1, z);
            let here = world.block(x, y, z);
            if here == Some(BLOCK_AIR) && floor.is_some_and(is_pasture) {
                edits.push(woods::Edit::Cache((x, y, z)));
                animal.caches += 1;
                // Head down at the ground for a moment: digging.
                animal.mind = Mind::Idle;
                animal.attitude = Attitude::Feeding;
                animal.velocity = (0.0, 0.0, 0.0);
                animal.next_thought = 3.0;
                return true;
            }
            false
        }
        Season::Winter => {
            // Going to one it found.
            if let Some((cx, cz)) = animal.bound_for {
                let (dx, dz) = (cx - animal.at().0, cz - animal.at().2);
                if dx.hypot(dz) <= AT_THE_CACHE {
                    let cell = (cx.floor() as i32, animal.at().1.floor() as i32, cz.floor() as i32);
                    edits.push(woods::Edit::Dig(cell));
                    animal.bound_for = None;
                    animal.mind = Mind::Idle;
                    animal.attitude = Attitude::Feeding;
                    animal.velocity = (0.0, 0.0, 0.0);
                    animal.next_thought = 3.0;
                    return true;
                }
                animal.mind = Mind::Wander;
                animal.attitude = Attitude::Easy;
                animal.wants_yaw = dz.atan2(dx);
                animal.next_thought = 1.0;
                return true;
            }
            if animal.cache_for <= 0.0 {
                animal.cache_for = rng.range(DIG_EVERY.0, DIG_EVERY.1);
                animal.bound_for = cache_near(world, animal.at());
            }
            false
        }
        _ => false,
    }
}

/// The squirrel's clock to its next cache or dig, run down every tick from the
/// top of `think`: a squirrel thinks every few seconds while it forages, and
/// a clock run down by its thoughts ran at a fifth of the real one.
pub(super) fn tick(animal: &mut Animal, dt: f32) {
    if animal.species == Species::Squirrel {
        animal.cache_for = (animal.cache_for - dt).max(-1.0);
    }
}

/// The nearest squirrel's cache within `DIG_REACH`, on the ground: a disc of
/// columns a few cells up and down, once a minute or two for an animal that
/// is looking.
fn cache_near(world: &dyn BlockWorld, at: (f32, f32, f32)) -> Option<(f32, f32)> {
    let (x0, y0, z0) = (at.0.floor() as i32, at.1.floor() as i32, at.2.floor() as i32);
    let mut best: Option<((i32, i32), i32)> = None;
    for dz in -DIG_REACH..=DIG_REACH {
        for dx in -DIG_REACH..=DIG_REACH {
            let d = dx * dx + dz * dz;
            if d > DIG_REACH * DIG_REACH || best.is_some_and(|(_, b)| b <= d) {
                continue;
            }
            for dy in -2..=2 {
                if world.block(x0 + dx, y0 + dy, z0 + dz).is_some_and(|b| block_kind(b) == BLOCK_SQUIRREL_CACHE) {
                    best = Some(((x0 + dx, z0 + dz), d));
                    break;
                }
            }
        }
    }
    best.map(|((x, z), _)| (x as f32 + 0.5, z as f32 + 0.5))
}

fn turtle(animal: &mut Animal, figures: &[Figure]) -> bool {
    // In the water a turtle is quick and dives (`Species::dives`): the shared
    // mind's. The shell is for the land.
    if animal.afloat {
        return false;
    }
    let nearest = figures
        .iter()
        .filter(|f| !f.asleep)
        .map(|f| (f, (f.at.0 - animal.at().0).hypot(f.at.2 - animal.at().2)))
        .min_by(|a, b| a.1.total_cmp(&b.1));
    if animal.attitude == Attitude::Hiding {
        // **In the shell**, still, until nobody has been near for a while.
        animal.mind = Mind::Idle;
        animal.velocity = (0.0, 0.0, 0.0);
        if nearest.is_some_and(|(_, d)| d < PEEKS_AT) {
            animal.peek_for = PEEK_SECONDS;
        } else {
            animal.peek_for -= THINK_INTERVAL;
        }
        if animal.peek_for <= 0.0 {
            animal.attitude = Attitude::Easy;
            return false;
        }
        animal.next_thought = THINK_INTERVAL;
        return true;
    }
    if let Some((f, d)) = nearest.filter(|(_, d)| *d <= HIDES_AT) {
        hide(animal);
        animal.threat_at = Some((f.at.0, f.at.2));
        let _ = d;
        return true;
    }
    false
}

/// Into the shell, now.
pub(super) fn hide(animal: &mut Animal) {
    animal.attitude = Attitude::Hiding;
    animal.mind = Mind::Idle;
    animal.velocity = (0.0, 0.0, 0.0);
    animal.peek_for = PEEK_SECONDS;
    animal.next_thought = THINK_INTERVAL;
}

/// What of a blow reaches this animal before its hide is counted: all of it,
/// except on a turtle in its shell (`HIDDEN_BLOW`). Read by
/// `Animals::strike`.
pub(super) fn blow_through_shell(animal: &Animal, damage: f32) -> f32 {
    if animal.species == Species::Turtle && animal.attitude == Attitude::Hiding {
        damage * HIDDEN_BLOW
    } else {
        damage
    }
}

#[cfg(test)]
mod tests {
    use super::super::snakes::tests::{far_off, meadow};
    use super::*;

    const NOON: f32 = 0.5;

    /// **A turtle walked up to goes into its shell, and the shell takes the
    /// blow**: a spear thrust on a hidden turtle does a fraction of what the
    /// same thrust does to one with its head out.
    #[test]
    fn a_turtle_goes_into_its_shell_when_approached_and_a_blow_on_the_shell_barely_passes() {
        let world = meadow(24);
        let mut animals = Animals::seeded(4);
        let hidden = animals.spawn(Species::Turtle, (0.5, 21.0, 0.5)).expect("turtle");
        for _ in 0..40 {
            animals.step(&world, &[(1, (2.0, 21.0, 0.5))], 0.05, NOON);
        }
        let EntityKind::Animal { attitude, .. } = animals.find(hidden).expect("turtle").state().kind else { unreachable!() };
        assert_eq!(attitude, Attitude::Hiding, "a turtle a stride and a half from a person has its head out");
        let before = animals.find(hidden).expect("turtle").health;
        animals.strike(hidden, (1.5, 21.5, 0.5), 3.0, 8.6);
        let shell_took = before - animals.find(hidden).expect("turtle").health;
        let open = animals.spawn(Species::Turtle, (-10.5, 21.0, 0.5)).expect("turtle");
        let before = animals.find(open).expect("turtle").health;
        animals.strike(open, (-9.5, 21.5, 0.5), 3.0, 8.6);
        let open_took = before - animals.find(open).expect("turtle").health;
        assert!(shell_took * 4.0 <= open_took, "the shell took {shell_took:.2} of a thrust that took {open_took:.2} off an open turtle");
    }

    /// **...and comes out again** once nobody is near.
    #[test]
    fn a_hidden_turtle_comes_out_when_everybody_has_gone() {
        let world = meadow(24);
        let mut animals = Animals::seeded(4);
        let id = animals.spawn(Species::Turtle, (0.5, 21.0, 0.5)).expect("turtle");
        hide(animals.find_mut_for_test(id).expect("turtle"));
        for _ in 0..((PEEK_SECONDS + 3.0) / 0.05) as usize {
            animals.step(&world, &far_off(), 0.05, NOON);
        }
        let EntityKind::Animal { attitude, .. } = animals.find(id).expect("turtle").state().kind else { unreachable!() };
        assert_ne!(attitude, Attitude::Hiding, "a turtle stayed in its shell with nobody about");
    }

    /// The first day of `season` in the calendar, for a test that needs one.
    fn a_day_in(season: Season) -> f32 {
        (0..4000).map(|d| d as f32 * 0.25).find(|&day| Season::at(day) == season).expect("a year has every season")
    }

    /// **A squirrel buries nuts in autumn and digs them up in winter.**
    #[test]
    fn a_squirrel_buries_nuts_in_autumn_and_digs_them_up_in_winter() {
        // A wide meadow: a squirrel foraging for five minutes covers twenty
        // blocks and more, and one that walked off the edge of the fixture
        // fell out of the test.
        let world = meadow(80);
        let mut animals = Animals::seeded(8);
        animals.calendar(a_day_in(Season::Autumn));
        let id = animals.spawn(Species::Squirrel, (0.5, 21.0, 0.5)).expect("squirrel");
        let mut cached = Vec::new();
        // Somebody a long way off on the same meadow: never noticed, and near
        // enough that the squirrel is not forgotten (`DESPAWN_DISTANCE`).
        let watcher = vec![(1, (0.5, 21.0, 60.0))];
        // ...and never thirsty: a meadow with no water in it sends a thirsty
        // animal walking until it finds some, which is off the fixture.
        // ...and kept to its own patch of wood: a squirrel in a meadow with no
        // trees in it wanders off across it, and one that wandered out of
        // everybody's sight was forgotten (`DESPAWN_DISTANCE`) halfway through
        // the test. Where it is does not matter here; that it buries does.
        let slake = |animals: &mut Animals| {
            if let Some(squirrel) = animals.find_mut_for_test(id) {
                squirrel.thirst = 0.0;
                if squirrel.position.0.hypot(squirrel.position.2) > 20.0 {
                    squirrel.position = (0.5, 21.0, 0.5);
                }
            }
        };
        for _ in 0..(300.0 / 0.05) as usize {
            slake(&mut animals);
            animals.step(&world, &watcher, 0.05, NOON);
            for edit in animals.take_edits() {
                if let woods::Edit::Cache(cell) = edit {
                    world.put(cell.0, cell.1, cell.2, BLOCK_SQUIRREL_CACHE);
                    cached.push(cell);
                }
            }
        }
        assert!(cached.len() >= 2, "a squirrel buried {} caches in five autumn minutes", cached.len());
        assert!(animals.find(id).expect("squirrel").caches as usize == cached.len());
        animals.calendar(a_day_in(Season::Winter));
        let mut dug = 0;
        for _ in 0..(400.0 / 0.05) as usize {
            slake(&mut animals);
            animals.step(&world, &watcher, 0.05, NOON);
            for edit in animals.take_edits() {
                if let woods::Edit::Dig(cell) = edit {
                    assert!(cached.contains(&cell), "the squirrel dug where nothing was buried");
                    world.put(cell.0, cell.1, cell.2, BLOCK_AIR);
                    dug += 1;
                }
            }
        }
        assert!(dug >= 1, "a squirrel dug up nothing in a winter");
    }
}

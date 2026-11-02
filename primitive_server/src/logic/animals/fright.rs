//! **A fright from outside the animal's own senses**: a herd-mate shot or
//! killed beside it, an arrow thudding into the turf at its feet, and the
//! long run and the long watch that follow being shot at.
//!
//! ## What was wrong, in the owner's words
//!
//! * «можно расстрелять животное но стадо проигнорирует» -- the herd's
//!   alarm (`Neighbours::alarm`) is read off animals that are *running from
//!   a person they noticed* (`target`). A deer struck by an arrow from forty
//!   blocks had noticed nobody: `strike` is told where the blow came from,
//!   not who, so it ran with `target` empty, and the rest of the herd went
//!   on grazing round it. A killed one was taken out of the living at the
//!   blow and could alarm nothing at all.
//! * «животные не боятся стрел которые падают рядом с ними» -- nothing at
//!   all listened to an arrow landing. It was a sound for the players.
//! * «стадо ... убегает на 50 метров и стоит ждёт» -- a run lasted while
//!   the animal could perceive its pursuer and not a step longer, and an
//!   archer is out past every sense a deer has (`Species::awareness` is a
//!   stalking distance, a dozen blocks). So the shot herd ran one burst,
//!   stopped with nobody it knew of behind it, and stood -- and a hunter
//!   walking up across open grass was not seen again until he was a dozen
//!   blocks off.
//!
//! ## What it does now
//!
//! A fright is *told* to an animal (`Animals::startle`, `startle_near`,
//! `shot_by`) and reacted to a moment later (`REACTION`, plus
//! `ALARM_CARRIES` a block for a herd-mate further off), so a herd goes
//! from the shot animal outward rather than on one tick as one mind.
//! Being shot at, or seeing one's herd shot at, leaves the animal
//! **alarmed** (`ALARMED_SECONDS`): it runs until it has put its flight
//! distance between itself and where the danger was (`flight_distance`,
//! further for a wounded one), whether or not it can still sense it -- and
//! while the alarm lasts its eyes reach `ALARMED_SIGHT` further, so a man
//! walking after the herd across open ground is seen and run from again
//! long before he is in bow range. There it stops, turns and watches its
//! back trail (`arrived`), never further than `FARTHEST_FLIGHT` from the
//! danger.
//!
//! Rejected: **making `strike` take the shooter**. It is the door every
//! blow comes in by -- a wolf's bite, a fall, a mod's `entity_kill` -- and
//! most of them have nobody behind them; the arrow is the one that has a
//! somebody, and says so after the blow (`shot_by`).
//!
//! Rejected: **a longer `FLEE_SECONDS`**. Every flight would be longer,
//! the hare's whole design included (it bolts and stops, and catching one
//! is cutting it off); what was missing was a reason to keep going, not a
//! longer burst.
//!
//! **Only prey.** Anything that `fights` -- a boar, a wolf, a bear -- has
//! its own answer to being hurt (`strike`'s grudge, `hunter`) and is not
//! sent running by a noise; a tame animal has nothing to fear from people.

use super::*;

/// How long being shot at -- or seeing the herd shot at -- keeps an animal
/// alarmed, in seconds: two minutes. Long enough that the herd a hunter
/// shot into is still the herd that watches its back trail when he follows
/// it; short enough that coming back to the same meadow after the time it
/// takes to walk round a hill finds it grazing again (warily, for
/// `WARY_SECONDS` more).
pub const ALARMED_SECONDS: f32 = 120.0;

/// How much further an alarmed animal sees, against its ordinary
/// `Species::awareness`. Two and a half: a deer's dozen blocks becomes
/// thirty, and with `KEEN` on top, thirty-seven -- a person walking in the
/// open is seen at a good bow shot and a little more. A creeping one in
/// cover is still a stalk (`Figure::visibility` takes its share first).
pub const ALARMED_SIGHT: f32 = 2.5;

/// How far a frightened animal runs from where the danger was, as so many
/// of its own sights (`Species::awareness`): four, so forty-eight blocks
/// for a deer and twenty-four for a sheep -- past where it could see the
/// danger even alarmed, which is what "out of sight" means to it.
pub const FLIGHT_SIGHTS: f32 = 4.0;

/// ...and never less than this much further than it was when it was
/// frightened, in blocks: a herd shot into from fifty blocks does not count
/// itself safe where it stands.
pub const RUN_ON: f32 = 20.0;

/// How much further a wounded animal runs: an arrow in it is a reason to
/// keep going that a noise is not.
pub const WOUNDED_FLIGHT: f32 = 1.5;

/// How near an arrow landing is heard by prey, in blocks: the thud into
/// the turf, the shaft quivering in it.
pub const HEARD_LANDING: f32 = 7.0;

/// ...and how near it sends one off rather than lifting its head: a shaft
/// in the ground within a body's length or so is not a thing to look at.
pub const BOLT_LANDING: f32 = 3.0;

/// How long a startled animal takes to react, in seconds, spread between
/// these two per animal (from its id, so a seeded world plays the same).
/// A frightened herd that all moved on one tick read as a machine.
pub const REACTION: (f32, f32) = (0.15, 0.4);

/// How much later a herd-mate further off reacts, in seconds a block: the
/// alarm goes out from the shot animal rather than reaching every ear at
/// once.
pub const ALARM_CARRIES: f32 = 0.04;

/// What a fright asks of the animal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Startle {
    /// Head up, facing it, wary -- and a second one while it is already
    /// wary or watching is a bolt.
    Alert,
    /// Away from it, now.
    Bolt,
}

/// A fright told to an animal and not yet reacted to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Fright {
    /// Where the danger is: what it runs from.
    pub from: (f32, f32, f32),
    /// Who, if a person: what it then runs from, and what its own bolt
    /// alarms the herd with (`Neighbours::alarm` reads `target`).
    pub who: Option<PlayerId>,
    pub how: Startle,
    /// Seconds until it reacts.
    pub due: f32,
    /// Whether it leaves the animal alarmed (`ALARMED_SECONDS`): being shot
    /// at, or its herd being, does; a noise does not.
    pub alarmed: bool,
}

/// How far from where the danger was a frightened animal runs before it
/// stops: see `FLIGHT_SIGHTS`.
pub(super) fn flight_distance(species: Species) -> f32 {
    species.awareness() * FLIGHT_SIGHTS
}

/// How much further this animal's eyes reach just now: `ALARMED_SIGHT`
/// while it is alarmed, one otherwise.
pub(super) fn sight_factor(animal: &Animal) -> f32 {
    if animal.alarmed_for > 0.0 {
        ALARMED_SIGHT
    } else {
        1.0
    }
}

/// Whether this animal is one a fright reaches at all.
fn frightened_by_people(animal: &Animal) -> bool {
    animal.health > 0.0 && !animal.fights() && !animal.keep.is_some_and(|k| k.tame) && animal.ride.is_none()
}

/// This animal's own reaction time: see `REACTION`.
fn reaction(id: EntityId) -> f32 {
    REACTION.0 + (REACTION.1 - REACTION.0) * spread(id, 0x51A7_7E1D)
}

/// Sets the distance a flight from a fright `distance` blocks off runs to,
/// for an alarmed animal: see `flight_distance` and `RUN_ON`. **Only at the
/// fright** (`react`, `shot_by`) -- see `run_on` for the rest of the run.
pub(super) fn run_to(animal: &mut Animal, distance: f32) {
    if animal.alarmed_for <= 0.0 {
        return;
    }
    animal.safe_at = animal.safe_at.max(far_enough(animal)).max(distance + RUN_ON).min(FARTHEST_FLIGHT);
}

/// **Never further than this from where the danger was**, in blocks. A
/// flight that stops at its goal is still a gallop for the rest of its
/// burst (`FLEE_SECONDS`, some seventeen blocks), and a herd shot into from
/// fifty blocks that meant to be seventy off ran out of the part of the
/// world anybody's presence keeps (`DESPAWN_DISTANCE`, ninety-six) and was
/// forgotten -- which to the hunter is a herd that went nowhere, gone.
pub const FARTHEST_FLIGHT: f32 = 64.0;

/// Whether an alarmed animal is already as far from the danger as it meant
/// to be: then it stops running from a person it can no longer see, rather
/// than for as long as he is inside its widest sense (`furthest_sense`, the
/// ordinary bound, which is a fire at night) -- the shot herd galloped on
/// for the five seconds `HIDDEN_SECONDS` gives a lost pursuer, thirty blocks
/// past its goal and over the edge of the world.
pub(super) fn far_enough_from(animal: &Animal, distance: f32) -> bool {
    animal.alarmed_for > 0.0 && animal.safe_at > 0.0 && distance >= animal.safe_at
}

/// ...and an alarmed animal that sees its hunter again, or still senses him
/// as it runs, runs its whole flight distance from where he is now -- but
/// not `RUN_ON` past wherever it has got to. That was `run_to` at every
/// thought of the run, and every thought moved the goal twenty blocks on: a
/// herd shot into from forty blocks ran a hundred and was forgotten off the
/// edge of the world (`DESPAWN_DISTANCE`) eight seconds later.
pub(super) fn run_on(animal: &mut Animal) {
    if animal.alarmed_for > 0.0 {
        animal.safe_at = animal.safe_at.max(far_enough(animal)).min(FARTHEST_FLIGHT);
    }
}

/// `flight_distance`, and further for a wounded one (`WOUNDED_FLIGHT`).
fn far_enough(animal: &Animal) -> f32 {
    let wounded = animal.health < animal.species.health() * youth::strength(animal.growth);
    flight_distance(animal.species) * if wounded { WOUNDED_FLIGHT } else { 1.0 }
}

/// A danger to run from: who, if a person; where; and how far off.
pub(super) type Danger = (Option<PlayerId>, (f32, f32, f32), f32);

/// **An alarmed animal runs on until it is as far as it meant to be**,
/// whether or not it can still sense what it ran from: where it was is
/// enough (`threat_at`). Answers the danger to keep running from, in the
/// shape `think`'s `running_from` has.
pub(super) fn keep_running(animal: &Animal) -> Option<Danger> {
    if animal.mind != Mind::Flee || animal.alarmed_for <= 0.0 || animal.fights() {
        return None;
    }
    let (tx, tz) = animal.threat_at?;
    let distance = (tx - animal.at().0).hypot(tz - animal.at().2);
    (distance < animal.safe_at).then_some((animal.target, (tx, animal.at().1, tz), distance))
}

/// **The reaction, when it is due**: called every tick from `think`, before
/// the herd's alarm and the thought. Answers whether it decided this tick.
pub(super) fn react(animal: &mut Animal, world: &dyn BlockWorld, seen: &Neighbours, rng: &mut Rng, dt: f32) -> bool {
    animal.alarmed_for = (animal.alarmed_for - dt).max(0.0);
    if animal.alarmed_for <= 0.0 {
        animal.safe_at = 0.0;
    }
    if arrived(animal, rng) {
        return true;
    }
    let Some(mut fright) = animal.fright else { return false };
    fright.due -= dt;
    if fright.due > 0.0 {
        animal.fright = Some(fright);
        return false;
    }
    animal.fright = None;
    if !frightened_by_people(animal) {
        return false;
    }
    let (dx, dz) = (fright.from.0 - animal.at().0, fright.from.2 - animal.at().2);
    let distance = dx.hypot(dz);
    // A second noise while it is already looking about is the one that
    // sends it: the stalker's maybe-then-gone rule (`ALERT_BAND`), for a
    // sound it did not make itself.
    let bolts = fright.how == Startle::Bolt
        || animal.mind == Mind::Watch
        || animal.wary_for > 0.0
        || animal.mind == Mind::Flee;
    if !bolts {
        animal.mind = Mind::Watch;
        animal.wants_yaw = dz.atan2(dx);
        animal.attitude = primitive_shared::protocol::Attitude::Alert;
        animal.wary_for = animal.wary_for.max(WARY_SECONDS * 0.25);
        animal.threat_at = Some((fright.from.0, fright.from.2));
        animal.next_thought = rng.range(1.0, 2.0);
        return true;
    }
    if fright.alarmed {
        animal.alarmed_for = animal.alarmed_for.max(ALARMED_SECONDS);
    }
    animal.target = fright.who.or(animal.target);
    animal.hidden_for = 0.0;
    animal.threat_at = Some((fright.from.0, fright.from.2));
    animal.wary_for = animal.wary_for.max(WARY_SECONDS);
    run_to(animal, distance);
    let away = if distance > 1e-3 { (-dz).atan2(-dx) } else { animal.yaw };
    bolt(animal, world, away, seen);
    true
}

/// **Far enough: it stops, turns, and looks back.** An alarmed animal that
/// has put its flight between itself and where the danger was stands and
/// watches its back trail, on the tick it gets there -- head up, wary, and
/// running from nobody, so its own run no longer alarms the herd
/// (`Neighbours::alarm` reads `target`).
///
/// Without it the run went on past the goal for whatever was left of the
/// burst (`FLEE_SECONDS`) and of the lost pursuer's grace (`HIDDEN_SECONDS`),
/// and each deer still galloping set the ones that had stopped going again:
/// a herd shot into from forty blocks ran ninety-five, and was forgotten off
/// the edge of the world (`DESPAWN_DISTANCE`). Stopping and looking back is
/// also what a deer that has outrun a shot does.
fn arrived(animal: &mut Animal, rng: &mut Rng) -> bool {
    if animal.mind != Mind::Flee || animal.alarmed_for <= 0.0 || animal.safe_at <= 0.0 || animal.fights() {
        return false;
    }
    let Some((tx, tz)) = animal.threat_at else { return false };
    let (dx, dz) = (tx - animal.at().0, tz - animal.at().2);
    if dx.hypot(dz) < animal.safe_at {
        return false;
    }
    animal.mind = Mind::Watch;
    animal.target = None;
    animal.wants_yaw = dz.atan2(dx);
    animal.attitude = primitive_shared::protocol::Attitude::Alert;
    animal.wary_for = animal.wary_for.max(WARY_SECONDS);
    // Soon: it is looking for him. Two to four seconds -- a grazer's pause
    // -- let a hunter walking after the herd come from twenty blocks to five
    // while it stood watching the very way he came.
    animal.next_thought = rng.range(0.4, 0.9);
    true
}

impl Animals {
    /// **Tells one animal of a fright**, to be reacted to after its own
    /// `REACTION` plus `after` seconds: the entry point for anything that
    /// frightens prey without being a person it noticed -- an arrow, a
    /// herd-mate's death, a whistle. `from` is where the danger is, `who`
    /// the person it is, if one. Answers whether the animal is one a fright
    /// reaches (prey, wild, alive).
    ///
    /// A fright already pending is kept if it is the stronger or the
    /// sooner: a bolt is never turned into a glance by a later noise.
    pub fn startle(&mut self, id: EntityId, from: (f32, f32, f32), who: Option<PlayerId>, how: Startle, after: f32) -> bool {
        let Some(animal) = self.animals.iter_mut().find(|a| a.id == id) else { return false };
        tell(animal, from, who, how, after, false)
    }

    /// **An arrow (or a thrown thing) landed at `at`**: every prey animal
    /// that hears it looks up, and the ones it nearly hit run. Answers how
    /// many were told.
    pub fn startle_near(&mut self, at: (f32, f32, f32), who: Option<PlayerId>) -> usize {
        let mut told = 0;
        for animal in &mut self.animals {
            let (dx, dy, dz) = (animal.at().0 - at.0, animal.at().1 - at.1, animal.at().2 - at.2);
            let distance = (dx * dx + dy * dy + dz * dz).sqrt();
            if distance > HEARD_LANDING {
                continue;
            }
            let how = if distance <= BOLT_LANDING { Startle::Bolt } else { Startle::Alert };
            // The shaft is where it came down, not who loosed it: it runs
            // from the thud. Alarmed only by one close enough to run from.
            if tell(animal, at, who, how, 0.0, how == Startle::Bolt) {
                told += 1;
            }
        }
        told
    }

    /// **An animal was shot by `who`, standing at `shooter_at`**, the arrow
    /// going in at `at`: called after the blow (`strike_on`), whether it
    /// lived or not. The shot one, if alive and running, runs from the
    /// archer rather than from the shaft (its target now, so its own bolt
    /// alarms the herd), and its kind within hearing of the blow are told
    /// to run from the archer too, each a little after the last.
    pub fn shot_by(&mut self, id: EntityId, species: Species, at: (f32, f32, f32), who: PlayerId, shooter_at: (f32, f32, f32)) {
        if let Some(animal) = self.animals.iter_mut().find(|a| a.id == id) {
            if frightened_by_people(animal) && animal.mind == Mind::Flee {
                animal.target = Some(who);
                animal.hidden_for = 0.0;
                animal.threat_at = Some((shooter_at.0, shooter_at.2));
                animal.alarmed_for = animal.alarmed_for.max(ALARMED_SECONDS);
                let distance = (shooter_at.0 - animal.at().0).hypot(shooter_at.2 - animal.at().2);
                run_to(animal, distance);
            }
        }
        for animal in &mut self.animals {
            if animal.id == id || animal.species != species {
                continue;
            }
            let (dx, dz) = (animal.at().0 - at.0, animal.at().2 - at.2);
            let distance = dx.hypot(dz);
            if distance > animal.species.hearing().max(ALARM_RADIUS) {
                continue;
            }
            tell(animal, shooter_at, Some(who), Startle::Bolt, distance * ALARM_CARRIES, true);
        }
    }

    /// Whether one has a fright pending or is alarmed, for the tests.
    #[cfg(test)]
    pub(crate) fn is_alarmed(&self, id: EntityId) -> bool {
        self.animals.iter().any(|a| a.id == id && (a.alarmed_for > 0.0 || a.fright.is_some()))
    }
}

/// `Animals::startle` for one animal in hand.
fn tell(animal: &mut Animal, from: (f32, f32, f32), who: Option<PlayerId>, how: Startle, after: f32, alarmed: bool) -> bool {
    if !frightened_by_people(animal) {
        return false;
    }
    let due = reaction(animal.id) + after;
    let fright = Fright { from, who, how, due, alarmed };
    animal.fright = match animal.fright {
        Some(old) if old.how == Startle::Bolt && how == Startle::Alert => Some(old),
        Some(old) if old.how == how && old.due <= due => Some(Fright { alarmed: old.alarmed || alarmed, ..old }),
        _ => Some(fright),
    };
    true
}

#[cfg(test)]
#[path = "fright_tests.rs"]
mod tests;

//! What an animal decides: `think`, and everything it asks to decide.
//!
//! The senses (sight, hearing, scent on the wind), fear and where to run
//! from it (`bolt`, `escape_heading`, cover), food and water and shade,
//! the hours of the day, the fire it will not come near, and the skulking
//! of the small thieves. A thought ends in a `Mind` and a heading; turning
//! that into steps is `motion`'s, and a hunter's own thinking is in
//! `hunter`.

use super::*;

/// Decides what an animal is doing, at most once a second.
///
/// Split in two because the two halves have nothing in common beyond the
/// word "animal": everything that runs answers one question (is anybody
/// near?), and the boar answers four.
#[allow(clippy::too_many_arguments)]
pub(super) fn think(
    animal: &mut Animal,
    players: &[(PlayerId, (f32, f32, f32))],
    senses: &mut Senses<'_>,
    fire_bearers: &[PlayerId],
    seen: &Neighbours,
    world: &dyn BlockWorld,
    rng: &mut Rng,
    dt: f32,
    time_of_day: f32,
    wild: &mut woods::Wild<'_>,
) {
    animal.angry_for = (animal.angry_for - dt).max(0.0);
    animal.next_thought -= dt;
    woods::tick(animal, dt);
    snakes::tick(animal, dt);
    hoard::tick(animal, dt);

    // ---- the meters a body keeps, whether or not it thinks this tick ----
    //
    // Wind and thirst, in one place because one fact decides both: is it
    // running? Splitting them -- thirst here and stamina down in `walk`
    // -- was the first shape, and it meant two copies of that question
    // which could disagree the day a state was added to one list and not
    // the other. `walk` reads `stamina` and `graze` reads `thirst`;
    // neither writes them.
    let running = matches!(animal.mind, Mind::Flee | Mind::Charge | Mind::Chase);
    if running {
        animal.stamina = (animal.stamina - dt).max(0.0);
    } else {
        animal.stamina = (animal.stamina + dt * STAMINA_RECOVERS).min(animal.species.stamina_seconds());
    }
    animal.thirst = if animal.mind == Mind::Drink {
        // Counted down rather than cleared, so an interrupted drink is a
        // partial one -- see `SLAKED_PER_SECOND`.
        (animal.thirst - SLAKED_PER_SECOND * dt).max(0.0)
    } else {
        let rate = if running { RUNNING_THIRST } else { 1.0 };
        // **A drought makes every animal thirstier** (`drought::thirst_factor`)
        // -- the herd that drank twice an afternoon walks to the river and
        // stays by it, and so do the wolves, which is the waterhole a player
        // is told is both the richest and the most dangerous place in a dry
        // summer. Asked of the ground the animal stands on, which costs
        // nothing outside a dry spell (`World::drought_at`).
        let (x, y, z) = animal.at();
        let drought = world.drought(x.floor() as i32, y.floor() as i32, z.floor() as i32);
        let rate = rate * primitive_shared::drought::thirst_factor(drought);
        (animal.thirst + dt * rate).min(THIRST_CAP)
    };
    if animal.thirst <= 0.0 {
        // Slaked: whatever water it had in mind is nothing to it now, and
        // the next thirst looks for water from wherever it has got to.
        //
        // **Empty, not merely under `THIRSTY_AT`.** It used to be the
        // threshold, which was the same line as "start being thirsty" -- so
        // once the mouthfuls got short (see `DRINK_SECONDS`) an animal drank
        // down to exactly the threshold, forgot where the water was, stood
        // there getting thirsty again at a second a second, and walked back
        // to the same bank it was standing on. A drink is finished, not
        // abandoned as soon as it stops being urgent.
        animal.water = None;
    }
    animal.next_water_scan = (animal.next_water_scan - dt).max(0.0);
    // The bird's counterpart, counted here beside the water one so the
    // two rationed searches in this file are visibly the same mechanism.
    // It is only ever *spent* by a bird with no nest -- see `homing`.
    animal.next_home_scan = (animal.next_home_scan - dt).max(0.0);
    // A gull's dive runs on the tick, not the thought: a plunge that waited a
    // second to end would be a gull sitting on the sea.
    animal.dive_for = (animal.dive_for - dt).max(0.0);
    animal.homing_for = if animal.mind == Mind::Homing { animal.homing_for + dt } else { 0.0 };
    // Wariness wears off, and with it the memory of which way the danger was.
    if animal.wary_for > 0.0 {
        animal.wary_for = (animal.wary_for - dt).max(0.0);
        if animal.wary_for == 0.0 && animal.mind != Mind::Flee {
            animal.threat_at = None;
        }
    }

    // Memory fades. Guarded on `is_empty` so the animal that has never
    // been hurt -- nearly all of them -- pays one branch here and not a
    // retain over nothing.
    if !animal.dangers.is_empty() {
        animal.dangers.retain_mut(|d| {
            d.left -= dt;
            d.left > 0.0
        });
    }

    // **Is it still being watched?** Only while fleeing a *person*, and
    // only on one tick in `LOOK_EVERY`: a line of sight is a couple of
    // dozen block lookups, and a herd that cast one every tick apiece
    // would spend more of the frame on rays than on running. The time
    // credited is the whole interval, so `hidden_for` counts real
    // seconds however often the ray is actually cast. See `sees` and
    // the thought below, which is where `hidden_for` is read.
    //
    // **Still being noticed, not only still in sight.** It used to ask for a
    // ray and nothing else, so a player sprinting after a deer through a
    // wood lost it at the first trunk: the deer stopped, three seconds
    // later, with a person crashing through the undergrowth four blocks
    // behind it. Now it is the same `perceive` that started the run -- heard
    // is as good as seen -- with the ray only paid for when the ears have
    // not already answered.
    if animal.mind == Mind::Flee && !animal.fights() {
        if let Some(target) = animal.target {
            animal.looks = animal.looks.wrapping_add(1);
            if animal.looks.is_multiple_of(LOOK_EVERY) {
                if let Some(figure) = target_copy(senses.figures, target, animal.position.0, |f| (f.who, f.at.0)) {
                    let acuity = seabird_reach(animal, 1.0, world, time_of_day);
                    match perceive(world, animal, figure, senses.wind, acuity, senses.rays) {
                        Perception::Sure | Perception::Maybe => {
                            animal.hidden_for = 0.0;
                            animal.threat_at = Some((figure.at.0, figure.at.2));
                        }
                        Perception::Nothing => animal.hidden_for += dt * LOOK_EVERY as f32,
                        // Look again next tick rather than wait a whole
                        // interval on a question the budget would not ask.
                        Perception::Deferred => animal.looks = animal.looks.wrapping_sub(1),
                    }
                }
            }
        }
    }

    // **A fright it was told of** (an arrow at its feet, a herd-mate shot):
    // reacted to on the tick it falls due, not at the next thought. See
    // `fright`.
    if fright::react(animal, world, seen, rng, dt) {
        return;
    }

    // **Panic does not wait its turn.** Everything else in this
    // function happens once a second, which is right for deciding
    // whether to walk somewhere and wrong for noticing that the animal
    // beside you has just left: a deer that took up to three seconds to
    // look up is a deer standing alone in a field its herd has already
    // cleared out of.
    //
    // Only for the things that run, and only from a standing start --
    // an animal already fleeing has somewhere to be, and a boar does
    // not take its lead from other boars.
    //
    // **...and not a tame one.** What a neighbour bolts from is a person
    // (`Neighbours::alarm` is read off animals running with a `target`), and
    // a tame animal has nothing to fear from one. It used to go with them: a
    // ewe fed tame and led off with grain in hand saw a wild ewe of the
    // meadow run from her keeper, ran with it, and was re-startled by the
    // same runner at every thought until the two were forty blocks off --
    // a flock that empties its pen the first time a stranger's sheep goes
    // past it.
    if !animal.fights() && animal.mind != Mind::Flee && !animal.keep.is_some_and(|k| k.tame) {
        if let Some(heading) = seen.alarm {
            bolt(animal, world, heading, seen);
            return;
        }
    }

    // **A sound does not wait its turn either.** An animal standing over
    // grass thinks every four to seven seconds (`FEEDING_SECONDS`), and the
    // senses used to be asked only then -- so a person could sprint thirty
    // blocks up to a grazing deer between two of its thoughts. Twice a
    // second, between thoughts, it listens and sniffs: touch, hearing and
    // scent only, with no ray (the eyes wait for the thought), and anything
    // at all brings the next thought forward to the next tick -- the next,
    // not this one, because the neighbour scan a thought reads is only paid
    // for on the tick `survey` sees one is due. Not while it is running,
    // charging or chasing, which re-think often anyway, and not while it is
    // already watching something, which is the look this would cut short.
    // ...not for a tame animal, which has nothing to decide about a person:
    // woken early by every passer-by, its grazing would be re-rolled ten
    // times a second and it would stand twitching in the pen.
    if animal.next_thought > dt
        && !matches!(animal.mind, Mind::Flee | Mind::Charge | Mind::Chase | Mind::Watch)
        && animal.angry_for <= 0.0
        && !animal.keep.is_some_and(|k| k.tame)
    {
        animal.looks = animal.looks.wrapping_add(1);
        if animal.looks.is_multiple_of(LOOK_EVERY) {
            let acuity = seabird_reach(animal, 1.0, world, time_of_day);
            let mut no_rays = 0;
            let mut ears = Senses { figures: senses.figures, wind: senses.wind, rays: &mut no_rays };
            // ...and a frog listens out to where it would go quiet, which is
            // further than its ears reach for anything else: see
            // `woods::frog_would_hush`.
            if matches!(notice(world, animal, &mut ears, acuity), Some((_, _, _, Perception::Sure | Perception::Maybe)))
                || woods::frog_would_hush(animal, senses.figures)
            {
                animal.next_thought = 0.0;
            }
        }
    }

    if animal.next_thought > 0.0 {
        return;
    }
    animal.next_thought = THINK_INTERVAL;
    // **Re-rolled here, not fixed for life.** `Animal::drift`'s own doc
    // comment has always said "re-rolled at every thought" and the code
    // never did it -- `drift` was set once, from the id, at `spawn` and
    // never touched again. A bend that never changes is not an animal
    // picking its way, it is an animal walking a slow circle, and it is
    // the *same* circle every time this one wanders: whichever way its
    // id happened to hash is the way it always curves. That is most of
    // what "the whole herd turns together" turned out to be -- not one
    // shared random source, but several animals each individually stuck
    // with a single, permanent bend, so a herd that spawned facing
    // roughly the same way kept curving the same way for as long as it
    // lived. Drawing a fresh value here, once a second, gives each
    // animal its own changing phase instead of a fixed one. See
    // `two_sheep_side_by_side_do_not_walk_the_same_path`.
    animal.drift = rng.range(-0.25, 0.25);

    animal.fed_for = (animal.fed_for - dt).max(0.0);

    // **The woods' and the water's own decisions first** -- a bear asleep, a
    // fox with a kill, a beaver at moving water, a duck off its pond, a frog
    // gone quiet. See `woods`, and its module doc for why they are there.
    if woods::think_first(animal, senses.figures, seen, world, rng, time_of_day, wild) {
        return;
    }
    // ...and the snakes', the ostrich's, the squirrel's and the turtle's.
    if snakes::think_first(animal, senses.figures, seen, world, rng, time_of_day, wild.season)
        || ostrich::think_first(animal, senses.figures, world, time_of_day)
        || hoard::think_first(animal, senses.figures, world, rng, wild.season, wild.edits)
    {
        return;
    }

    // **In the water: get out of it.**
    //
    // Before every other decision, because an animal that is swimming is
    // not doing anything else -- and because the decisions below are all
    // about ground it is not standing on. What was here before was
    // nothing at all: `footing` stops an animal *walking* into a lake
    // (and that rule stays, it is what keeps animals from floating out
    // of reach), but an animal that was pushed in, spawned in, or chased
    // in had no idea it was in water. It wandered on whatever heading it
    // last picked, at `WADE_SPEED`, and buoyancy held it at the surface
    // -- so what a player saw was an animal milling about in a pond
    // until it happened to drift against the bank.
    //
    // The heading only. A fleeing or chasing animal keeps its state, so
    // the alarm still spreads from a deer that is in the river and a
    // startled bird still climbs; what changes is that it makes for dry
    // land while it does it. The shore it picks is the *nearest*, not
    // the one furthest from whatever frightened it -- a deer that swam
    // the long way across a lake to keep a player at its back would
    // drown a good deal more often than it would escape, and the water
    // is not where that decision belongs.
    //
    // A charge is exempt, exactly as it is exempt from the rule about
    // not walking into water in the first place: it has committed, and
    // what happens to it is the player's doing.
    // The *feet*, not the body. `in_liquid` -- the middle of the animal,
    // which is what decides whether it is wading -- goes false the
    // moment buoyancy lifts a floating body's back above the surface,
    // and it does that every few ticks: a bobbing animal would have
    // looked for the shore on half its thoughts and wandered off on the
    // other half. Feet in water is the question being asked anyway, and
    // it is one lookup.
    // A gull is exempt: it sits on the water it comes down on, and gets off
    // it the way it gets off the sand -- by going up (`seabird`). Making for
    // the bank on foot is a grouse's answer.
    // (...and not for an animal that lives in the water: see
    // `Species::takes_to_water`.)
    if animal.mind != Mind::Charge
        && !animal.species.soars()
        && !animal.species.takes_to_water()
        && enters_liquid(world, animal.position)
    {
        if let Some(heading) = shore_heading(world, animal) {
            animal.wants_yaw = heading;
            if !matches!(animal.mind, Mind::Flee | Mind::Chase) {
                animal.mind = Mind::Wander;
            }
            // Sooner than a full thought: a wading animal covers a third
            // of a block a second, and a heading held for a whole second
            // while the bank slides past is how it misses the bank.
            animal.next_thought = 0.5;
            return;
        }
    }

    // **Food held out, and a home to go back to**, before any question of
    // who to run from or charge: see `tend_thought`.
    if tend_thought(animal, senses.figures, seen, world, rng, time_of_day) {
        return;
    }

    // How keen its senses are just now: everything's own, except a gull's,
    // which is nothing in the air and a half on a dark beach.
    let acuity = seabird_reach(animal, 1.0, world, time_of_day);

    if animal.fights() {
        // **An angry animal does not have to notice anybody**: it keeps its
        // quarry well past the distance it would have noticed them at. That
        // is what a grudge *is*, and without it backing off four metres
        // cancels a fight you started.
        let nearest = if animal.angry_for > 0.0 {
            players
                .iter()
                .map(|&(id, at)| (id, at, (at.0 - animal.at().0).hypot(at.2 - animal.at().2)))
                .filter(|&(_, _, distance)| distance <= animal.species.awareness() * 2.0)
                .min_by(|a, b| a.2.total_cmp(&b.2))
        } else {
            // A hunter does not lift its head at a maybe the way prey does:
            // a sound it is not sure of is a sound it goes to look at, which
            // is what `think_hunter`'s watching already is.
            match notice(world, animal, senses, acuity) {
                Some((id, at, distance, Perception::Sure | Perception::Maybe)) => Some((id, at, distance)),
                Some((_, _, _, Perception::Deferred)) => {
                    animal.next_thought = 0.05;
                    return;
                }
                _ => None,
            }
        };
        let figure = nearest.and_then(|(id, at, _)| target_copy(senses.figures, id, f64::from(at.0), |f| (f.who, f.at.0)).copied());
        think_hunter(animal, nearest, figure, fire_bearers, seen, world, rng, time_of_day);
        return;
    }

    // **A person it cannot see is a person it does not know about.**
    //
    // Awareness used to be a radius and nothing else, so a deer twelve
    // blocks away behind a hill knew exactly where you were -- which is
    // why running into the trees never worked: the trees hid you from
    // the deer and not the deer from a radius. Now a grazing animal has
    // to *see* you to start, and a fleeing one keeps running only until
    // it has been out of your sight for `HIDDEN_SECONDS` (kept up by the
    // per-tick check above). A deer that is fleeing and can still see
    // you does not pay a second ray here: `hidden_for` is that answer.
    //
    // The ray is cast once a second per prey animal with a player in
    // range, which is the cheapest place it could be -- see `sees`.
    //
    // ...and now: a person it has not *noticed* is a person it does not know
    // about. Seen, heard or smelled -- see `perceive` -- and a sound or a
    // scent from the far edge of its reach is a maybe, which lifts its head
    // rather than sending it off (`ALERT_BAND`).
    let running_from = match animal.target {
        Some(target) if animal.mind == Mind::Flee && animal.hidden_for < HIDDEN_SECONDS =>
            target_copy(senses.figures, target, animal.position.0, |f| (f.who, f.at.0))
            .map(|f| (Some(target), f.at, (f.at.0 - animal.at().0).hypot(f.at.2 - animal.at().2)))
            // Not past anything any of its senses could reach, however
            // recently it was running: a person who has been carried off
            // (a bed, a death) is not a person it is still running from.
            // Not stretched by an alarm (`fright::sight_factor`): that is
            // for seeing a person again, and a flight that ran on while he
            // was within two and a half of these ran on while he stood
            // still a hundred blocks back. Past them, `keep_running` takes
            // it to where it meant to be, and stops it there.
            .filter(|&(_, _, distance)| distance <= furthest_sense(animal.species, acuity))
            // ...and not once an alarmed one is as far as it meant to be
            // (`fright::far_enough_from`).
            .filter(|&(_, _, distance)| !fright::far_enough_from(animal, distance)),
        _ => None,
    };
    // **...and an alarmed one runs on to where it meant to be**, sensed or
    // not: an archer is out past everything a deer can sense, and a run that
    // ended when he could not be sensed ended a burst after the shot -- the
    // owner's herd «убегает на 50 метров и стоит ждёт». See
    // `fright::keep_running`.
    let running_from = running_from.or_else(|| fright::keep_running(animal));
    let mut deferred = false;
    let mut maybe = None;
    // **A tame animal does not run from people**, whatever else set it
    // running. A wolf puts it in `Mind::Flee`, which `tend_thought` steps
    // aside for, and from there this is the ordinary prey's rule: without
    // this it found the nearest person and bolted from *them* at the next
    // thought, and the one after that, so the wolf's fright became a fright
    // of the keeper walking up to see what happened. A wolf is still a wolf
    // (`from_beast` below).
    let tame = animal.keep.is_some_and(|k| k.tame);
    let running_from = running_from.filter(|_| !tame);
    let from_player = running_from.or_else(|| if tame { None } else { match notice(world, animal, senses, acuity) {
        Some((id, at, distance, Perception::Sure)) => Some((Some(id), at, distance)),
        // **A second maybe in a row is enough.** It looked up at the last one
        // and the thing is still there: it goes. A player who froze when the
        // head came up is a player the sound went with.
        Some((id, at, distance, Perception::Maybe)) if animal.mind == Mind::Watch => Some((Some(id), at, distance)),
        Some((id, at, _, Perception::Maybe)) => {
            maybe = Some((id, at));
            None
        }
        Some((_, _, _, Perception::Deferred)) => {
            deferred = true;
            None
        }
        _ => None,
    } });
    match from_player {
        // It has lost you, or been lost. Either way the run is over and
        // the next one starts from scratch.
        None if animal.mind == Mind::Flee && animal.target.is_some() => {
            animal.hidden_for = 0.0;
            animal.cover = None;
            // **And it stays wary.** See `WARY_SECONDS`: the run is over, the
            // fright is not.
            animal.wary_for = WARY_SECONDS;
        }
        // Somebody new, or somebody seen afresh: the clock on being
        // hidden from them starts now, not where the last chase left it.
        Some((who, _, _)) if who != animal.target => animal.hidden_for = 0.0,
        _ => {}
    }

    // **A wolf is as frightening as a person, and usually nearer.**
    //
    // Whichever danger is closer wins. Before this the only thing prey
    // knew about was the player: a deer grazed beside a hunting wolf
    // until it was bitten, which is the single most stupid-looking thing
    // an animal in this world could do.
    let from_beast = seen.threat.map(|at| {
        let (dx, dz) = (at.0 - animal.at().0, at.2 - animal.at().2);
        (None, at, (dx * dx + dz * dz).sqrt())
    });
    let danger = match (from_player, from_beast) {
        (Some(a), Some(b)) if b.2 < a.2 => Some(b),
        (Some(a), _) => Some(a),
        (None, b) => b,
    };
    // ...and a gull in the air minds a wolf on the dunes no more than it
    // minds a person there: see `seabird_reach`.
    let danger = if seabird_reach(animal, 1.0, world, time_of_day) < 0.0 {
        None
    } else {
        danger
    };

    // **A maybe, and nothing worse: head up.** It stops, faces the sound or
    // the scent, and is keen for a while -- which is all a stalker gets by
    // way of warning, and the moment to stop moving.
    if danger.is_none() {
        if let Some((_, at)) = maybe {
            animal.mind = Mind::Watch;
            animal.target = None;
            animal.wants_yaw = (at.2 - animal.at().2).atan2(at.0 - animal.at().0);
            // Head up, and everybody watching can see that it is: this is the
            // warning a stalker gets, and a warning nothing draws is not one.
            animal.attitude = primitive_shared::protocol::Attitude::Alert;
            animal.wary_for = animal.wary_for.max(WARY_SECONDS * 0.25);
            animal.threat_at = Some((at.0, at.2));
            animal.next_thought = rng.range(1.0, 2.0);
            return;
        }
    }

    // **A troop does not run from a person, it comes for what they have.**
    // Before the flight, because for a monkey the sight of somebody is the
    // *opportunity* rather than the fright -- and after `maybe`, because a
    // half-noticed figure is not something to steal from. A monkey that has
    // been hit goes back to running like everything else: see `raid`, which
    // reads the grudge.
    if animal.species.pilfers() {
        if let Some((Some(who), at, distance)) = danger {
            let held = senses.figures.iter().find(|f| f.who == who).and_then(|f| f.held);
            if raid(animal, Mark { who, at, distance, held }, seen, world, rng) {
                return;
            }
        }
    }

    match danger {
        Some((who, at, distance)) => {
            // **A freeze before the bolt**, for an animal that was at ease and
            // is far enough off to place the sound first: see `woods::freeze`.
            if woods::freeze(animal, at, distance, rng) {
                animal.target = who;
                return;
            }
            // A `target` only exists for people. What it is *for* is the
            // grudge and the alarm, and neither has any meaning aimed at
            // an animal -- but the alarm does have to spread, so a deer
            // running from a wolf must still count as running from
            // something it can see. See `Neighbours::alarm`, which reads
            // `target`, and note that a beast-driven bolt sets it to
            // `None`: the deer that saw the wolf startles its neighbours
            // through the wolf's own `quarry` chase instead, one ring at
            // a time, because a herd that all bolted from an unseen wolf
            // would be a herd with one mind.
            animal.target = who;
            animal.threat_at = Some((at.0, at.2));
            // An alarmed animal that has seen its hunter again runs its
            // whole flight from where he is now (`fright::run_on`).
            fright::run_on(animal);
            let (dx, dz) = (at.0 - animal.at().0, at.2 - animal.at().2);
            bolt(animal, world, (-dz).atan2(-dx), seen);
        }
        None => {
            animal.target = None;
            // **A bird has somewhere to be.** Everything else in this
            // world grazes where it happens to be standing, which is
            // what `graze` is; a bird has a nest, and the first thing it
            // does with nothing else going on is decide whether it is at
            // it. `homing` hands back `false` when the answer is "it is
            // home and has nothing to do about it", and then the bird
            // forages, drinks and idles exactly as a deer does -- which
            // is why the flying is a layer over `graze` and not a second
            // copy of it.
            // ...except the gull, which has a shore rather than a nest and
            // does not graze at all: everything it does with nothing in sight
            // is in `seabird`.
            if animal.species.soars() {
                seabird(animal, players, seen, world, rng, time_of_day);
                return;
            }
            // Not the duck, whose home is a pond and whose coming back to it is
            // `woods::think_first`'s: `homing` looks for a nest in a canopy.
            if animal.species.flies() && animal.species != Species::Duck && homing(animal, world, rng, time_of_day) {
                return;
            }
            graze(animal, seen, world, rng, time_of_day);
            hold_off(animal, rng);
            if deferred {
                // It wanted a look the tick had no ray for: look next tick.
                animal.next_thought = animal.next_thought.min(0.05);
            }
        }
    }
}

/// How near the place it was frightened a wary animal will not walk back
/// toward, as a share of its awareness. See `hold_off`.
pub(super) const HOLD_OFF_REACH: f32 = 2.0;

/// **A wary animal does not walk back toward what frightened it.**
///
/// `graze` decides where an animal at ease goes -- its herd, its fawn, the
/// next tuft -- and a struck deer at the end of its run is an animal at
/// ease to it: nobody it has noticed is there. Its herd and its fawn were
/// back the way it came, so it turned round and walked toward the person
/// who had just hit it, was frightened afresh, bolted, and turned round
/// again -- the owner's doe "darting from side to side". Measured in
/// `a_struck_deer_runs_one_way_and_does_not_dart_back_and_forth`.
///
/// So a wander that would take it back toward the place (`threat_at`),
/// while it is wary and still within `HOLD_OFF_REACH` of its awareness of
/// it, becomes a stand with its head up and turned to the place
/// (`Mind::Watch`, whose maybe is a bolt): what a deer that has been shot
/// at does at the edge of the wood, looking back. The herd comes to it, or
/// the wariness wears off (`WARY_SECONDS`) and it goes to the herd -- and a
/// wary deer whose water is past the place waits to drink, which is the
/// same decision.
///
/// Rejected: **forbidding the heading and picking another**, which sends it
/// further off on every thought until it has left its herd for good -- a
/// struck doe that abandons her fawn because the fawn was the wrong way.
fn hold_off(animal: &mut Animal, rng: &mut Rng) {
    if animal.mind != Mind::Wander || animal.wary_for <= 0.0 {
        return;
    }
    let Some((tx, tz)) = animal.threat_at else {
        return;
    };
    let (dx, dz) = (tx - animal.at().0, tz - animal.at().2);
    let distance = dx.hypot(dz);
    if distance > animal.species.awareness() * HOLD_OFF_REACH || distance < 1e-3 {
        return;
    }
    let toward = (animal.wants_yaw.cos() * dx + animal.wants_yaw.sin() * dz) / distance;
    if toward > 0.0 {
        animal.mind = Mind::Watch;
        // The body stays as it stands, and the head goes back over the
        // shoulder (`Animal::glance` reads `threat_at`). Turned to face the
        // place, the whole deer pivoted round toward the person it was
        // keeping away from, which from where they stand is the walk back
        // again, a step short.
        animal.wants_yaw = animal.yaw;
        animal.attitude = primitive_shared::protocol::Attitude::Alert;
        animal.next_thought = rng.range(1.0, 2.5);
    }
}

/// What a bird does about its nest, and `false` when the answer is
/// "nothing" -- at which point the caller lets it graze like anything
/// else.
///
/// The state machine the module comment tabulates, in the order the
/// decisions are actually made. Reached only from `think`'s "nothing in
/// sight" branch, which is what makes every rule below outranked by a
/// person, a wolf and a fright without a line of code saying so.
/// How far off feed held out is noticed by an animal nobody has tamed, in
/// blocks -- and only from somebody creeping or standing (`LURE_LOUDNESS`).
///
/// **Inside the distance it would bolt at**, so the lure is a thing done
/// slowly: a player who walks up to a flock with grain in hand scatters it
/// as anybody would, and one who creeps the last ten blocks and stands has
/// them come to the hand.
pub(super) const LURE_RANGE: f32 = 10.0;

/// ...and by a tame one, from anybody walking or running: a flock follows
/// the sack. **This is how animals are moved**, into a pen or across a
/// valley, and there is no lead rope because the grain is the rope.
///
/// Rejected: following only the person who tamed it. A flock is then
/// unstealable, and a server where a neighbour's sheep can be walked off
/// with a handful of grain is a server with a reason to build a gate.
pub(super) const FOLLOW_RANGE: f32 = 16.0;

/// Loudest a person may be, against a walk, and still lure a wild animal:
/// creeping (0.3) or standing (0). See `Gait::loudness`.
pub(super) const LURE_LOUDNESS: f32 = 0.5;

/// Near enough to the feed: it stops and waits at the hand rather than
/// walking into the player.
pub(super) const LURE_CLOSE: f32 = 1.6;

/// **How far a tame animal lets itself graze from home** before it turns
/// back, in blocks. A pen is a few blocks across, so inside it this never
/// bites and the walls do the holding; outside one, it is what keeps a
/// flock from drifting off across the map while nobody watches it.
pub(super) const KEPT_LEASH: f32 = 5.0;

/// The part of a thought that is about people as keepers rather than as
/// danger. `true` if it decided what the animal does.
///
/// Three things, in order. **A predator beats everything**: a sheep with a
/// wolf in sight runs whatever is held out to it -- and a boar, which does
/// not run from wolves, is let through to its own rules. **Feed beats
/// home**: a tame animal follows food from `FOLLOW_RANGE`, a wild one comes
/// to a still hand from `LURE_RANGE`. And **a tame animal with nothing to
/// follow grazes near home**, and never flees or charges a person at all --
/// the rest of `think` is not asked, so a kept boar is not a boar that
/// gores whoever opens the pen.
pub(super) fn tend_thought(
    animal: &mut Animal,
    figures: &[Figure],
    seen: &Neighbours,
    world: &dyn BlockWorld,
    rng: &mut Rng,
    time_of_day: f32,
) -> bool {
    if !husbandry::tameable(animal.species) || animal.angry_for > 0.0 || animal.mind == Mind::Flee {
        return false;
    }
    if seen.threat.is_some() && !animal.fights() {
        return false;
    }
    let tame = animal.keep.is_some_and(|k| k.tame);
    let reach = if tame { FOLLOW_RANGE } else { LURE_RANGE };
    let at = animal.at();
    let lure = figures
        .iter()
        .filter(|f| f.held.is_some_and(|held| husbandry::ration(animal.species, held).is_some()))
        .filter(|f| tame || f.loudness <= LURE_LOUDNESS)
        .map(|f| (f.at, (f.at.0 - at.0).hypot(f.at.2 - at.2)))
        .filter(|&(_, distance)| distance <= reach)
        .min_by(|a, b| a.1.total_cmp(&b.1));
    if let Some((to, distance)) = lure {
        animal.target = None;
        animal.charge_at = None;
        animal.attitude = primitive_shared::protocol::Attitude::Easy;
        // Through `open_heading_kept`, so a fence between them is walked along
        // rather than pushed at -- and the swerve it took at the last bump
        // is kept, where aiming straight at the hand again every half
        // second turned the animal back into the fence four times a second.
        let toward = (to.2 - at.2).atan2(to.0 - at.0);
        animal.mind = if distance > LURE_CLOSE { Mind::Wander } else { Mind::Idle };
        animal.wants_yaw = if animal.mind == Mind::Wander { open_heading_kept(world, animal, toward) } else { toward };
        animal.next_thought = 0.5;
        return true;
    }
    if !tame {
        return false;
    }
    animal.target = None;
    animal.charge_at = None;
    if let Some(home) = animal.keep.and_then(|k| k.home) {
        let (dx, dz) = (home.0 - at.0, home.2 - at.2);
        if dx.hypot(dz) > KEPT_LEASH {
            animal.mind = Mind::Wander;
            animal.attitude = primitive_shared::protocol::Attitude::Easy;
            animal.wants_yaw = open_heading(world, animal, dz.atan2(dx));
            animal.next_thought = rng.range(1.0, 2.0);
            return true;
        }
    }
    let facing = animal.wants_yaw;
    graze(animal, seen, world, rng, time_of_day);
    // **Asked again soon**, whatever `graze` chose: a wander held for five
    // seconds carried a tame sheep that far past its leash before the leash
    // was next looked at, and a flock left in the open drifted off by
    // whole wanders at a time.
    let own = animal.next_thought;
    animal.next_thought = own.min(1.5);
    // **...without looking round four times as often.** Half of `graze`'s
    // stands come with a glance somewhere else, and a stand cut from six
    // seconds to one and a half made a kept sheep glance left and right
    // every second and a half where a wild one does it every six -- a pen
    // of animals twitching their heads round on the spot. The glance is
    // kept at the share of the stand that was kept, so a minute in a pen
    // has the glances a minute in the wild has.
    if animal.mind == Mind::Idle && own > animal.next_thought && !rng.chance(animal.next_thought / own) {
        animal.wants_yaw = facing;
    }
    true
}

/// Runs, in the best direction available rather than in the one asked
/// for.
///
/// **The heading is checked against the world.** A bolt used to be set
/// straight away from the player and nothing else, which is right in a
/// field and wrong everywhere a field is not: a deer with its back to a
/// cliff ran off it, a deer against a rock face ran into it and stood
/// there vibrating, and a hare cornered against a lake waded in and
/// floated away. All three read as an animal that cannot see. See
/// `open_heading`.
///
/// **And, for prey, it is aimed at cover rather than at open ground.**
/// Straight away from the threat is the right answer for one burst and
/// the wrong answer for a chase: a deer that runs down the line you are
/// already on across a meadow is caught by anyone who can sprint, and
/// there was nothing else a player could *do* about a deer. Now the
/// first burst picks the nearest wood in the half of the world that is
/// not toward you, and keeps it between bursts (see `Animal::cover`),
/// so a chase has terrain in it: the player who follows into the trees
/// loses the deer to a trunk (see `sees`), and the one who waits at the
/// edge gets it back when it wanders out.
///
/// A hare or an antelope adds a swerve on top, alternating sides every
/// burst -- see `HARE_DODGE` and `Species::zigzags`. Hostile animals get none of this: a beaten boar runs
/// straight, which is the one time a boar is easy to follow.
///
/// **And it runs the heading it has weighed, not the first one that was
/// open.** See `escape_heading`: sixteen headings scored on getting away,
/// making for its cover or its herd, keeping to the line it is already on,
/// and how far each can actually be run -- which is what takes a deer round
/// the end of a wall instead of into the corner beside it.
/// How fast a climber goes up a trunk, in blocks a second.
///
/// A little under its own walk, which is what climbing is: the same effort
/// turned through a right angle. Fast enough that a monkey with a player
/// under it is out of a spear's reach in a second and a half, which is the
/// number the whole animal turns on.
pub(super) const TRUNK_CLIMB_SPEED: f32 = 1.6;

/// ...and how fast it comes back down: quicker, because coming down a trunk
/// is a controlled fall and every animal that climbs does it that way.
pub(super) const TRUNK_DESCEND_SPEED: f32 = 2.4;

/// **What holds a climber up, and which way it is going.**
///
/// `None` for anything that is not a climber, and for a climber with no
/// timber against it -- both of which fall like everything else, which is the
/// half of this that makes it a climb rather than a flight.
///
/// The rule is the whole animal in four lines: a climber whose own cell or
/// the cell it faces is a trunk or a crown (`animals::is_cover`, which is
/// already this game's word for "standing timber") is *held*, and it goes up
/// while it has a reason to be up and down when it has not. The reason is
/// `Mind::Flee`: a monkey that has been frightened goes up the nearest thing,
/// and a monkey with nothing to fear comes down to the fruit. Nothing else
/// about it is special -- the collider, the turning, the speed across the
/// ground and the fall when it lets go are every other animal's.
///
/// **Rejected: a target altitude, the bird's way** (`FLIGHT_HEIGHT`). It is
/// three lines fewer and wrong in all of them: a height is a place in the
/// *air*, so a monkey would have held it over open sand with nothing under
/// it, and the palms would have been scenery it happened to hover among
/// rather than the thing it was in. The whole point of a troop is that the
/// grove is where they are safe and the beach is where they are not.
///
/// **Rejected: climbing only while a player is looking.** It is cheaper and
/// it is the kind of cheat that is found the first time somebody watches a
/// grove through the dark with a torch out.
pub(super) fn climbing(animal: &Animal, world: &dyn BlockWorld) -> Option<f32> {
    if !animal.species.climbs() {
        return None;
    }
    hold(animal, world)?;
    Some(if animal.mind == Mind::Flee { TRUNK_CLIMB_SPEED } else { -TRUNK_DESCEND_SPEED })
}

/// **The column of timber a climber has a hand on**, if any: its own middle,
/// the cell its nose is in -- a monkey against a trunk is not standing inside
/// it, and half a block ahead is inside the next cell for anything this size
/// -- or, failing both, a cell beside it at the same height.
///
/// The cells beside are for a palm. Its trunk leans, a cell sideways at each
/// bend (`worldgen::palm_cells`), and a monkey going straight up the column
/// it started in let go at the first bend, with the trunk one cell over and
/// no longer in front of its nose, and fell back to the sand. A hand reaches
/// a trunk beside the body; the climb draws the body over to it
/// (`walk`'s climbing arm).
pub(super) fn hold(animal: &Animal, world: &dyn BlockWorld) -> Option<(i32, i32)> {
    let (x, y, z) = animal.at();
    let (sin, cos) = animal.yaw.sin_cos();
    let ahead = (x + cos * 0.6, z + sin * 0.6);
    let level = y.floor() as i32;
    let timber = |cx: i32, cz: i32| world.block(cx, level, cz).is_some_and(|block| is_cover(block) || is_palm(block));
    let (own, nose) = ((x.floor() as i32, z.floor() as i32), (ahead.0.floor() as i32, ahead.1.floor() as i32));
    if timber(own.0, own.1) {
        return Some(own);
    }
    if timber(nose.0, nose.1) {
        return Some(nose);
    }
    [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)]
        .into_iter()
        .map(|(dx, dz)| (own.0 + dx, own.1 + dz))
        .find(|&(cx, cz)| timber(cx, cz))
}

/// How hard a climber is drawn to the trunk it holds, in blocks a second for
/// each block it is off the middle of it: half a block off is a scramble at
/// the climbing speed, and on the trunk it is still.
pub(super) const TRUNK_DRAW: f32 = 4.0;

/// **A palm's trunk and crown, which a climber holds on to** as it holds on
/// to timber (`is_cover`). A palm's trunk is a *branch* to every rule in the
/// game (`types::is_branch`) and its crown is fronds rather than leaves, so
/// `is_cover` has never heard of either -- and a monkey frightened at the
/// foot of a palm stood on the sand at the foot of it, in the one grove the
/// troop lives in. Found by `scenario::aloft_tests`, which went to shoot a
/// monkey in a palm's crown and could not get one up there. Here rather than
/// in `is_cover`, which is also what a deer hides in and a hare crouches in:
/// a palm grove on a beach is not a wood to them, and nothing about that was
/// wrong.
pub(super) fn is_palm(block: primitive_shared::types::BlockId) -> bool {
    use primitive_shared::types::{block_kind, BLOCK_PALM_COCONUTS, BLOCK_PALM_FRONDS, BLOCK_PALM_TRUNK};
    matches!(block_kind(block), BLOCK_PALM_TRUNK | BLOCK_PALM_FRONDS | BLOCK_PALM_COCONUTS)
}

/// How close a monkey has to get to a person to have their dinner off them,
/// in blocks.
///
/// **An arm's length, and it is the whole of what makes the theft fair.** A
/// troop that lifted things from six blocks away would be a tax; at an arm's
/// length the player can see it coming, can back away, can throw a stone
/// (`Species::grudge_seconds`), and can simply not stand there. What it costs
/// is attention -- which is exactly the thing a camp with stores in it is
/// asking for.
pub(super) const STEAL_REACH: f32 = 1.5;

/// How far off a monkey will start a raid, in blocks.
///
/// Well inside its `awareness` of twenty: a monkey sees a person across the
/// grove and does nothing about it, and comes in when they are close enough
/// that crossing the ground is a dash rather than a march. A troop that set
/// off at twenty blocks would be at the camp before the player got back to
/// it, which is a theft nobody watched happen -- and a theft nobody watched
/// is the rat's mechanic, indoors, at night (`Species::Rat`), not this one.
pub(super) const RAID_RANGE: f32 = 9.0;

/// **What a monkey does about a person instead of running from one.**
///
/// `true` when it decided the thought. Three states, in order, and they are
/// the three halves of a theft anybody has ever watched happen:
///
/// * **Nothing, if it has been hit.** `angry_for` is the grudge every other
///   animal spends *coming at you*; a monkey spends it staying away, which is
///   the same field meaning the same thing -- "this person and I have had
///   words" -- read by an animal that was never going to fight. A stone
///   thrown at a monkey buys two minutes (`Species::grudge_seconds`), and the
///   player who works that out has the tool the mechanic is for.
/// * **Come, while there is something to come for.** Food in the hand is the
///   whole of what it wants, and that is deliberately the *only* thing it
///   reads: a monkey that raided a pack it could not see would be a monkey
///   with x-ray eyes, and a player would never learn what drew it. What draws
///   it is what they are holding, and they can see that too.
/// * **Take it and go.** Inside `STEAL_REACH` it marks the theft for the tick
///   loop to settle against the pack (`Animals::take_thefts`) and bolts, with
///   the same grudge set on itself: a monkey that has just robbed somebody
///   does not come back for seconds.
///
/// Rejected: **a mind that went for the *chest*** rather than for the hand. It
/// is what the player asked for in so many words ("steals food from a
/// player's camp"), and it is a worse mechanic: a container the animals could
/// open is a larder that empties while nobody is there, which is the thing
/// the rat's own note says is a bad feeling, and the defence against it is a
/// wall -- built once, thought about never. The hand is the version that
/// happens *in front of you*, and a camp is guarded by being at it.
/// Who a monkey has decided to rob and what it can see of them: the three
/// facts `raid` reads about a person, together, so the function takes a
/// person rather than three of a person's parts.
#[derive(Debug, Clone, Copy)]
pub(super) struct Mark {
    who: PlayerId,
    at: (f32, f32, f32),
    distance: f32,
    /// What is in their hand: see `PlayerSign::held`.
    held: Option<primitive_shared::types::BlockId>,
}

pub(super) fn raid(animal: &mut Animal, mark: Mark, seen: &Neighbours, world: &dyn BlockWorld, rng: &mut Rng) -> bool {
    let Mark { who, at, distance, held } = mark;
    if animal.angry_for > 0.0 || distance > RAID_RANGE {
        return false;
    }
    if !held.is_some_and(primitive_shared::food::is_food) {
        return false;
    }
    animal.target = Some(who);
    animal.threat_at = None;
    let toward = (at.2 - animal.at().2).atan2(at.0 - animal.at().0);
    if distance <= STEAL_REACH {
        animal.stole_from = Some(who);
        // Its own grudge, set on itself: see the doc above.
        animal.angry_for = animal.species.grudge_seconds();
        bolt(animal, world, toward + std::f32::consts::PI, seen);
        return true;
    }
    animal.mind = Mind::Chase;
    animal.wants_yaw = toward;
    animal.attitude = primitive_shared::protocol::Attitude::Alert;
    animal.next_thought = rng.range(0.15, 0.35);
    true
}

pub(super) fn bolt(animal: &mut Animal, world: &dyn BlockWorld, away: f32, seen: &Neighbours) {
    // A lying animal gets up first, and one that lives in the water makes
    // for it or goes under it. See `woods::rise` and `woods::plunge`.
    woods::rise(animal);
    if woods::plunge(animal, world, away) {
        return;
    }
    animal.mind = Mind::Flee;
    animal.next_thought = FLEE_SECONDS;
    let mut wanted = away;
    // **A gull flies straight away, over whatever is there.** Cover is a
    // wood to run into and `open_heading` asks whether the ground ahead can
    // be walked -- and a gull going up off the tideline would otherwise be
    // steered away from the sea, which is exactly where it is safest.
    let soars = animal.species.soars();
    // Only what hides in a wood runs for one (`Species::hides_in_cover`): a
    // zebra's safety is its herd on open ground, which `escape_heading`
    // weighs instead.
    if !animal.fights() && !soars && animal.species.hides_in_cover() {
        if let Some((cx, cz)) = animal.cover {
            let (dx, dz) = (cx - animal.at().0, cz - animal.at().2);
            if dx * dx + dz * dz <= COVER_REACHED * COVER_REACHED {
                // Arrived. The next patch is looked for from here.
                animal.cover = None;
            }
        }
        if animal.cover.is_none() {
            animal.cover = cover_heading(world, animal, away);
        }
        if let Some((cx, cz)) = animal.cover {
            wanted = (cz - animal.at().2).atan2(cx - animal.at().0);
        }
    }
    if !animal.fights() && !soars {
        // Asked of the species rather than written as the hare's: the
        // antelope swerves too, and one figure serves both -- the same
        // fraction of a right angle is the same trick at either size.
        if animal.species.zigzags() {
            animal.dodge = -animal.dodge;
            wanted += animal.dodge * HARE_DODGE;
        }
    }
    // A bird goes up and over whatever is there (see the gull above, and
    // `homing` on why a flight is not steered by what the ground allows);
    // everything on legs weighs its way out.
    animal.wants_yaw = if soars {
        wanted
    } else if animal.species.flies() || plain_swerve() {
        open_heading(world, animal, wanted)
    } else {
        escape_heading(world, animal, away, wanted, seen)
    };
}

#[cfg(test)]
thread_local! {
    /// The flee as it was before `escape_heading`, for measuring the two in
    /// one binary (`fleeing_round_an_obstacle_course`). Per thread, because
    /// tests run side by side.
    pub(super) static PLAIN_SWERVE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(test)]
pub(super) fn plain_swerve() -> bool {
    PLAIN_SWERVE.with(|flag| flag.get())
}

#[cfg(not(test))]
#[inline]
pub(super) fn plain_swerve() -> bool {
    false
}

/// The heading a fleeing animal actually takes: the best of
/// `ESCAPE_HEADINGS` round the compass, never back toward the threat.
///
/// **Why a score and not the old nearest-open-swerve.** `open_heading` asks
/// one question -- can I run three blocks this way? -- and takes the first
/// yes nearest the heading it wanted. Against a wall that is a swerve along
/// the wall, whichever side happened to be tried first, into whatever is at
/// the end of that side; and every burst asked afresh from wherever the
/// threat now was, so a deer whose best line kept shifting ran a curve that
/// brought it back past the player. Here each heading is weighed on all of
/// it at once (see the weights at `ESCAPE_AWAY`), and the run is probed
/// `ESCAPE_PROBE` blocks out.
///
/// **Bounded, not exhaustive.** Every term but the probe is arithmetic, so
/// headings are tried best-first and the probing stops as soon as no
/// remaining heading could beat the best even with a clear run. In the open
/// that is one probe -- straight away is clear and nothing can beat it --
/// and against a wall a handful: eight footings each, a couple of hundred
/// block reads a heading, once a burst.
pub(super) fn escape_heading(world: &dyn BlockWorld, animal: &Animal, away: f32, wanted: f32, seen: &Neighbours) -> f32 {
    use std::f32::consts::TAU;
    // Toward the middle of its herd, for a herd animal, when that is not
    // back the way the threat is.
    let herd = match (animal.species.grouping(), seen.centre) {
        (Grouping::Herd, Some((cx, cz))) if !animal.species.zigzags() => {
            let (dx, dz) = (cx - animal.at().0, cz - animal.at().2);
            let toward = dz.atan2(dx);
            (dx.hypot(dz) > HERD_COMFORT * 0.5 && (toward - away).cos() >= 0.0).then_some(toward)
        }
        _ => None,
    };
    // The line it is already running, except for a zig-zagger, whose whole
    // trick is not keeping it.
    let keep = (animal.mind == Mind::Flee && !animal.species.zigzags()).then_some(animal.wants_yaw);
    let partial = |yaw: f32| {
        ESCAPE_AWAY * (yaw - away).cos()
            + ESCAPE_WANTED * (yaw - wanted).cos()
            + keep.map_or(0.0, |k| ESCAPE_KEEP * (yaw - k).cos())
            + herd.map_or(0.0, |h| ESCAPE_HERD * (yaw - h).cos())
    };
    let mut candidates = [(0.0f32, f32::NEG_INFINITY); ESCAPE_HEADINGS + 1];
    let mut count = 0;
    for i in 0..=ESCAPE_HEADINGS {
        let yaw = if i == ESCAPE_HEADINGS {
            wanted
        } else {
            away + i as f32 / ESCAPE_HEADINGS as f32 * TAU
        };
        if (yaw - away).cos() < ESCAPE_TOWARD {
            continue;
        }
        candidates[count] = (yaw, partial(yaw));
        count += 1;
    }
    let candidates = &mut candidates[..count];
    candidates.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mut best: Option<(f32, f32)> = None;
    // **What it was making for, if it can run it.** The cover it chose and
    // the zig-zag are decisions already, and in open ground re-weighing them
    // against a compass of headings only bent them: a hare's swerve came out
    // at twenty-two degrees instead of thirty-five because that was where
    // the nearest heading on the grid scored. So the wanted line is probed
    // first, and taken as it is when the whole probe is clear -- unless a
    // herd animal's herd is there to be weighed.
    if herd.is_none() && clear_run(world, animal, wanted, ESCAPE_PROBE) >= ESCAPE_PROBE {
        return wanted.rem_euclid(TAU);
    }
    for &(yaw, part) in candidates.iter() {
        if best.is_some_and(|(_, score)| part + ESCAPE_CLEAR <= score) {
            break;
        }
        let score = part + ESCAPE_CLEAR * clear_run(world, animal, yaw, ESCAPE_PROBE) / ESCAPE_PROBE;
        if best.is_none_or(|(_, b)| score > b) {
            best = Some((yaw, score));
        }
    }
    best.map_or(wanted, |(yaw, _)| yaw.rem_euclid(TAU))
}

/// How far, up to `most` blocks, this animal could run along a heading
/// before the ground refuses it: a wall, a drop, water, the edge of what is
/// loaded. `way_is_open` asks the same question as a yes or no.
pub(super) fn clear_run(world: &dyn BlockWorld, animal: &Animal, yaw: f32, most: f32) -> f32 {
    let (sin, cos) = yaw.sin_cos();
    let mut at = animal.at();
    let mut run = 0.0;
    while run < most {
        let ahead = (at.0 + cos, at.1, at.2 + sin);
        let Some(y) = footing(world, ahead, animal.species) else {
            break;
        };
        at = (ahead.0, y, ahead.2);
        run += 1.0;
    }
    run
}

/// What the per-tick part of `step` hands every mind: how every player looks
/// and sounds, the wind, and what is left of this tick's rays.
pub(super) struct Senses<'a> {
    pub(super) figures: &'a [Figure],
    pub(super) wind: (f32, f32),
    pub(super) rays: &'a mut u32,
}

/// How much of a nose's reach the wind leaves between a person at `from` and
/// an animal at `to`. See `SCENT_STILL`.
pub(super) fn scent_carry(wind: (f32, f32), from: (f32, f32, f32), to: (f32, f32, f32)) -> f32 {
    let (dx, dz) = (to.0 - from.0, to.2 - from.2);
    let length = dx.hypot(dz);
    let along = if length > 1e-3 { (wind.0 * dx + wind.1 * dz) / length } else { 0.0 };
    (SCENT_STILL + SCENT_CARRY * along).clamp(SCENT_RANGE.0, SCENT_RANGE.1)
}

/// Is this animal keyed up -- wary, running, watching, or already taken up
/// with somebody? Then its senses are `KEEN` and it looks all the way round.
pub(super) fn is_keen(animal: &Animal) -> bool {
    animal.wary_for > 0.0 || animal.target.is_some() || matches!(animal.mind, Mind::Flee | Mind::Watch)
}

/// What one animal makes of one person: touch, hearing and scent first, and
/// the ray last and only if it could change the answer.
///
/// `acuity` scales every reach: a roosting gull's half, or nothing at all
/// for a gull in the air (`seabird_reach`).
pub(super) fn perceive(
    world: &dyn BlockWorld,
    animal: &Animal,
    figure: &Figure,
    wind: (f32, f32),
    acuity: f32,
    rays: &mut u32,
) -> Perception {
    if acuity <= 0.0 {
        return Perception::Nothing;
    }
    let (dx, dz) = (figure.at.0 - animal.at().0, figure.at.2 - animal.at().2);
    let distance = dx.hypot(dz);
    if distance <= PRESENCE && (figure.at.1 - animal.at().1).abs() < 3.0 {
        return Perception::Sure;
    }
    let species = animal.species;
    let keen = if is_keen(animal) { KEEN } else { 1.0 };
    let mut maybe = false;
    // Hearing and scent: distance only, and a maybe in the outer band.
    for reach in [
        species.hearing() * figure.loudness * keen * acuity,
        species.nose() * scent_carry(wind, figure.at, animal.at()) * figure.reek * acuity,
    ] {
        if distance <= reach {
            if distance <= reach * ALERT_BAND {
                return Perception::Sure;
            }
            maybe = true;
        }
    }
    // Sight: the reach, then the cone, and only then the ray.
    // ...and an alarmed one's eyes reach further (`fright::ALARMED_SIGHT`):
    // it is watching its back trail for the person who shot at it.
    let sight = species.awareness() * figure.visibility * keen * acuity * fright::sight_factor(animal);
    if distance <= sight {
        let (sin, cos) = animal.yaw.sin_cos();
        let looking = keen > 1.0 || (dx * cos + dz * sin) / distance.max(1e-3) >= species.view_cone();
        if looking {
            if *rays == 0 {
                // No ray to spare. A maybe is still a maybe; otherwise it
                // looks again next tick rather than deciding it saw nothing.
                return if maybe { Perception::Maybe } else { Perception::Deferred };
            }
            *rays -= 1;
            if sees(world, animal, player_eye(figure.at)) {
                return Perception::Sure;
            }
        }
    }
    if maybe {
        Perception::Maybe
    } else {
        Perception::Nothing
    }
}

/// The furthest any sense of this animal could possibly reach, so people
/// nowhere near are skipped without asking.
pub(super) fn furthest_sense(species: Species, acuity: f32) -> f32 {
    let hear = species.hearing() * WORKING_LOUDNESS;
    // ...the smell as far as the rankest coat carries it (`equipment::reek`).
    let smell = species.nose() * SCENT_RANGE.1 * primitive_shared::equipment::TAR_REEK;
    // The brightest a person can be is sitting by a fire at night: a scan
    // cut at the torch's reach would never find the camp the fire lit.
    let see = species.awareness() * TORCH_AT_NIGHT.max(FIRE_SEEN_AT_NIGHT) * Gait::Running.visibility();
    hear.max(smell).max(see) * KEEN * acuity.max(0.0)
}

/// Who was noticed, where they are, how far off, and how surely.
pub(super) type Noticed = (PlayerId, (f32, f32, f32), f32, Perception);

/// The person this animal has noticed, if any: the nearest it is sure of, or
/// failing that the nearest it has a maybe about -- or `Deferred` if the only
/// answer was a look the tick had no ray left for.
pub(super) fn notice(
    world: &dyn BlockWorld,
    animal: &Animal,
    senses: &mut Senses<'_>,
    acuity: f32,
) -> Option<Noticed> {
    let furthest = furthest_sense(animal.species, acuity) * fright::sight_factor(animal);
    // A handful of people at most, nearest first, so the first sure answer
    // is the right one and the rays go on the nearest.
    let mut near: Vec<(usize, f32)> = senses
        .figures
        .iter()
        .enumerate()
        .map(|(i, f)| (i, (f.at.0 - animal.at().0).hypot(f.at.2 - animal.at().2)))
        .filter(|&(_, d)| d <= furthest)
        .collect();
    near.sort_by(|a, b| a.1.total_cmp(&b.1));
    let mut fallback: Option<Noticed> = None;
    for (index, distance) in near {
        let figure = senses.figures[index];
        match perceive(world, animal, &figure, senses.wind, acuity, senses.rays) {
            Perception::Sure => return Some((figure.who, figure.at, distance, Perception::Sure)),
            Perception::Maybe if !matches!(fallback, Some((_, _, _, Perception::Maybe))) => {
                fallback = Some((figure.who, figure.at, distance, Perception::Maybe));
            }
            Perception::Deferred if fallback.is_none() => {
                fallback = Some((figure.who, figure.at, distance, Perception::Deferred));
            }
            _ => {}
        }
    }
    fallback
}

/// Where a player looks from, given where they stand.
///
/// `EYE_HEIGHT` is the client's own number for the same thing, so a
/// deer decides whether it can see you from the point you see it from.
pub(super) fn player_eye(feet: (f32, f32, f32)) -> (f32, f32, f32) {
    (
        feet.0,
        feet.1 + primitive_shared::geometry::EYE_HEIGHT,
        feet.2,
    )
}

/// Can this animal see that point from where it stands?
///
/// A ray from its eye to the point, sampled a quarter of a block at a
/// time and asked of each new cell it enters whether `blocks_sight` --
/// so leaves and trunks stop it and water and grass (for anything taller
/// than a hare) do not. The cell the animal's own eye is in and the cell
/// the target is in are skipped: a deer standing *in* tall grass is not
/// blind, and a player whose head is in a bush is still a player.
///
/// **Sampled rather than a proper voxel walk**, and the trade is
/// deliberate: a quarter-block step can miss a cell the ray only clips
/// the corner of, which is a leaf the deer sees round -- and nobody will
/// ever notice that. What they would notice is the cost, and this is
/// forty lookups at the outside for a ray the length of a deer's
/// awareness, cast twice a second per fleeing animal (see `LOOK_EVERY`)
/// and once a second per grazing one with a person in range. A cell the
/// world has not loaded is treated as something in the way: an animal
/// must not act on a person in terrain that has not arrived.
pub(super) fn sees(world: &dyn BlockWorld, animal: &Animal, to: (f32, f32, f32)) -> bool {
    let from = animal.eye();
    let eye_height = from.1 - animal.at().1;
    let (dx, dy, dz) = (to.0 - from.0, to.1 - from.1, to.2 - from.2);
    let length = (dx * dx + dy * dy + dz * dz).sqrt();
    if length < 1e-3 {
        return true;
    }
    let cell_of = |p: (f32, f32, f32)| (p.0.floor() as i32, p.1.floor() as i32, p.2.floor() as i32);
    let (start, end) = (cell_of(from), cell_of(to));
    let steps = (length * 4.0).ceil().max(1.0) as i32;
    let mut last = start;
    for i in 1..steps {
        let t = i as f32 / steps as f32;
        let cell = cell_of((from.0 + dx * t, from.1 + dy * t, from.2 + dz * t));
        if cell == last || cell == start || cell == end {
            continue;
        }
        last = cell;
        match world.block(cell.0, cell.1, cell.2) {
            None => return false,
            Some(block) if blocks_sight(block, eye_height) => return false,
            Some(_) => {}
        }
    }
    true
}

/// The nearest patch of cover a fleeing animal can make for, on the
/// ground, if there is one within `COVER_RANGE` that is not back toward
/// the threat.
///
/// Twelve headings, thirty degrees apart, sampled outward two blocks at
/// a time; a heading is only considered if it is not *toward* `away`'s
/// opposite -- sideways is allowed, because a wood beside you is a wood,
/// and straight back at the player is not. A column counts as cover if
/// anything from a block under the animal's feet to four over them is
/// `is_cover` (a trunk at foot level, a canopy overhead, grass around
/// the legs); it is not asked whether the animal can *stand* there,
/// because `open_heading` answers that on the way, and a deer aimed at
/// a tree it has to go round is exactly the deer that is wanted.
///
/// The nearest wins, which sends the deer to the edge of the wood and
/// not its middle -- the next burst, from the edge, finds the middle. At
/// most about forty columns of six lookups, once per bolt that does not
/// already have cover in mind (see `Animal::cover`), which is the same
/// order of cost as `food_heading` and paid a good deal less often.
pub(super) fn cover_heading(world: &dyn BlockWorld, animal: &Animal, away: f32) -> Option<(f32, f32)> {
    const HEADINGS: usize = 12;
    let (away_sin, away_cos) = away.sin_cos();
    let foot = animal.at().1.floor() as i32;
    let mut best: Option<((f32, f32), f32)> = None;
    for point in 0..HEADINGS {
        let yaw = point as f32 / HEADINGS as f32 * std::f32::consts::TAU;
        let (sin, cos) = yaw.sin_cos();
        // Not back toward whatever it is running from. `-0.05` rather
        // than zero so a heading at exactly a right angle is not lost
        // to rounding; that heading is sideways, and sideways is safe.
        if cos * away_cos + sin * away_sin < -0.05 {
            continue;
        }
        let mut distance = 2.0;
        while distance <= COVER_RANGE {
            if best.is_some_and(|(_, near)| near <= distance) {
                break;
            }
            let (x, z) = (
                animal.at().0 + cos * distance,
                animal.at().2 + sin * distance,
            );
            let (cx, cz) = (x.floor() as i32, z.floor() as i32);
            let covered = (foot - 1..=foot + 4)
                .any(|y| world.block(cx, y, cz).is_some_and(is_cover));
            if covered {
                best = Some(((x, z), distance));
                break;
            }
            distance += 2.0;
        }
    }
    best.map(|(at, _)| at)
}

/// Is there a fire lit near enough to `at` to keep a night hunter off it?
///
/// The same circle a pack will not step into (`FIRE_RADIUS`), asked by the
/// server of a bed before the night is let pass (`find_the_sleeper`) -- one
/// answer to "does this fire keep them off", so the bed and the wolf can
/// never disagree about whether a fire counted.
pub fn fire_keeps_the_night_off(world: &dyn BlockWorld, at: (f32, f32, f32)) -> bool {
    lit_fire_near(world, at, FIRE_RADIUS).is_some()
}

/// The nearest lit fire within `radius` of a point, if there is one:
/// a burning hearth (`is_burning`) or a torch left standing lit.
///
/// A disc of columns, four cells tall from a block under the feet to
/// two over the head -- a fire on the ground, a torch in a wall at eye
/// level. About three hundred lookups at `FIRE_RADIUS`, which is why
/// it is asked only by a wolf, only after dark, and only on the thought
/// at which it would otherwise have come in (see `think_hunter`); a
/// scan every tick for every animal would be the most expensive thing
/// in the file for a fact that changes once an evening.
///
/// Cells that are not loaded are skipped rather than treated as fire:
/// a wolf must not be kept off you by a chunk that has not arrived.
pub(super) fn lit_fire_near(world: &dyn BlockWorld, at: (f32, f32, f32), radius: f32) -> Option<(f32, f32, f32)> {
    let (cx, cy, cz) = (at.0.floor() as i32, at.1.floor() as i32, at.2.floor() as i32);
    let reach = radius.ceil() as i32;
    let mut best: Option<((f32, f32, f32), f32)> = None;
    for dz in -reach..=reach {
        for dx in -reach..=reach {
            if dx * dx + dz * dz > reach * reach {
                continue;
            }
            for dy in -1..=2 {
                let Some(block) = world.block(cx + dx, cy + dy, cz + dz) else {
                    continue;
                };
                if !is_burning(block) && !is_lit_torch(block) {
                    continue;
                }
                let fire = (
                    (cx + dx) as f32 + 0.5,
                    (cy + dy) as f32,
                    (cz + dz) as f32 + 0.5,
                );
                let distance_sq = (fire.0 - at.0).powi(2) + (fire.2 - at.2).powi(2);
                if distance_sq > radius * radius {
                    continue;
                }
                match best {
                    Some((_, near)) if near <= distance_sq => {}
                    _ => best = Some((fire, distance_sq)),
                }
            }
        }
    }
    best.map(|(fire, _)| fire)
}

/// How far off a hungry scavenger smells carrion, in blocks.
///
/// Ten: shorter than a wolf's awareness of a *person* (eighteen), so a
/// player in the open still outranks a kill in the grass, and long
/// enough that a carcass left near a camp draws whatever is in the wood
/// behind it. The scan it pays for is the fire scan's shape at half the
/// radius, and it is asked only when there is nobody to hunt.
///
/// One radius for a dead animal and a dead player alike. A second number
/// for bodies would be a second thing to tune and a second thing to
/// explain, and there is nothing about a person lying in a wood that
/// carries further than a deer lying in the same wood.
pub(super) const CARRION_RADIUS: f32 = 10.0;

/// How near a scavenger has to be to carrion to be eating it.
pub(super) const FEEDING_REACH: f32 = 1.8;

/// The nearest thing worth eating within `radius`, if there is one.
///
/// `lit_fire_near`'s disc, one band shallower: carrion lies on the floor
/// and there is no such thing as a carcass in a wall. Cells that are not
/// loaded are skipped rather than guessed at, which is the rule
/// everywhere in this file.
///
/// **A dead player counts** (`types::draws_scavengers`), and the nearest
/// wins whichever it is -- a wolf choosing a deer over a body because one
/// of them is a player would be the world knowing something it has no way
/// of knowing.
pub(super) fn carrion_near(
    world: &dyn BlockWorld,
    at: (f32, f32, f32),
    radius: f32,
) -> Option<(f32, f32, f32)> {
    let (cx, cy, cz) = (at.0.floor() as i32, at.1.floor() as i32, at.2.floor() as i32);
    let reach = radius.ceil() as i32;
    let mut best: Option<((f32, f32, f32), f32)> = None;
    for dz in -reach..=reach {
        for dx in -reach..=reach {
            if dx * dx + dz * dz > reach * reach {
                continue;
            }
            for dy in -1..=1 {
                let Some(block) = world.block(cx + dx, cy + dy, cz + dz) else {
                    continue;
                };
                if !primitive_shared::types::draws_scavengers(block) {
                    continue;
                }
                let kill = (
                    (cx + dx) as f32 + 0.5,
                    (cy + dy) as f32,
                    (cz + dz) as f32 + 0.5,
                );
                let distance_sq = (kill.0 - at.0).powi(2) + (kill.2 - at.2).powi(2);
                if distance_sq > radius * radius {
                    continue;
                }
                match best {
                    Some((_, near)) if near <= distance_sq => {}
                    _ => best = Some((kill, distance_sq)),
                }
            }
        }
    }
    best.map(|(kill, _)| kill)
}

/// Is it dark out?
///
/// The sun is up between a quarter past and three quarters through the
/// day -- see `Sky::sun_elevation`, which is the same sine. This is that
/// comparison and nothing more, so the two cannot drift apart into a
/// world where the animals are asleep in the sunshine.
pub fn is_night(time_of_day: f32) -> bool {
    let t = time_of_day.rem_euclid(1.0);
    !(0.25..0.75).contains(&t)
}

/// Is the sun near the top of the sky?
///
/// The four hours of a sixteen-hour day either side of noon, on the same
/// clock `is_night` reads so the two cannot describe different days. Read by
/// one thing: the animal that would rather be lying up in the shade than
/// standing in a meadow being looked at (see `MIDDAY_REST`).
pub(super) fn is_midday(time_of_day: f32) -> bool {
    let t = time_of_day.rem_euclid(1.0);
    (0.42..0.58).contains(&t)
}

/// How often a grazing animal in the shade at noon settles instead of
/// carrying on, and for how long.
///
/// **A herd that feeds at the same rate at noon as at six in the morning is a
/// herd on a timer.** The hours an animal is actually up and eating are the
/// ends of the day; the middle of it is spent standing in whatever shade
/// there is, which is why a hunter who walks a meadow at midday finds it
/// empty and one who walks the wood's edge finds everything in it. That is a
/// decision -- where to look, and when -- which is the bar a mechanic has to
/// clear here.
///
/// Only in shade, and shade is what `wooded` already answers for the birds.
/// An animal caught in the open at noon does not lie down in it: it goes on
/// grazing, uncomfortably, which is also what one does.
pub(super) const MIDDAY_REST: (f32, f32) = (12.0, 22.0);

/// ...and the odds it takes the chance when it is standing in the shade with
/// nothing happening. Not one, because a herd that all settled on the same
/// thought would settle in unison -- the lockstep `Animal::pace` exists to
/// break up, arriving by another door.
///
/// **Rolled last of the three conditions, and that is not a style choice.**
/// `Rng` is one stream shared by every animal on the server, so a draw taken
/// on a branch that then decides nothing still moves every later draw along --
/// which is a change of behaviour everywhere, reproducible and impossible to
/// attribute. The cheap certain tests come first and the die is rolled only
/// when it can actually decide something.
pub(super) const MIDDAY_CHANCE: f32 = 0.45;

/// How far up an animal looks for something over its head.
///
/// Eight blocks: a canopy, a rock overhang, a roof somebody built. Everything
/// that reads as shade from underneath, which is the question being asked --
/// `wooded` answers a different and much more expensive one (a hundred and
/// twenty columns), and what it is for is deciding whether a *place* is a
/// wood, not whether this animal is out of the sun.
pub(super) const SHADE_REACH: i32 = 8;

/// Is there anything over this animal's head?
///
/// One column, at most `SHADE_REACH` reads, and it stops at the first thing it
/// finds. Cheap enough to ask on an idle thought without a die roll in front
/// of it -- see `MIDDAY_CHANCE` for why that matters more than it looks.
pub(super) fn in_shade(world: &dyn BlockWorld, animal: &Animal) -> bool {
    let at = animal.at();
    let (bx, bz) = (at.0.floor() as i32, at.2.floor() as i32);
    let head = (at.1 + animal.species.height()).floor() as i32;
    (1..=SHADE_REACH).any(|dy| {
        world
            .block(bx, head + dy, bz)
            .is_some_and(|block| block != primitive_shared::types::BLOCK_AIR)
    })
}

/// How much of a settled night an animal spends with its head down.
///
/// **Not sleep**, for the reason the night's own `restless` is not sleep:
/// everything above `graze` ran first, so a dozing deer still startles, still
/// hears and still runs. What it is is the difference between a field of
/// boxes standing to attention at three in the morning and a field of animals
/// -- and it is the thing that makes a torch at night worth carrying, because
/// what the light finds is an animal that has not got its head up yet.
pub(super) const NIGHT_DOZE: f32 = 0.7;

/// Standing about, or wandering off: the nine tenths of an animal's life
/// nobody is watching.
///
/// Mostly standing. An animal that is always walking is a thing on
/// rails, and the pauses are most of what makes a grazing herd read as
/// one.
pub(super) fn graze(
    animal: &mut Animal,
    seen: &Neighbours,
    world: &dyn BlockWorld,
    rng: &mut Rng,
    time_of_day: f32,
) {
    // **Nothing much happens at night.** An animal that wanders the
    // hours of darkness at the same rate it wanders noon is a thing on
    // a timer rather than a thing that is alive -- and a world where
    // the deer stand still after dark is a world with a reason to hunt
    // then, which is the one time a player with a torch has the
    // advantage. It is a settled herd rather than sleep: they still
    // startle, because everything above this ran first.
    let restless = if is_night(time_of_day) { 0.1 } else { 0.35 };

    // **Not here.** Before the herd, before the grass: an animal
    // standing where it or its herd was hurt walks out of the place
    // first, whatever else it wanted. This is checked ahead of the
    // herd-centre pull on purpose -- the centre of a herd that was shot
    // at is *in* the danger, and a deer that went back to its herd
    // before leaving the meadow would never leave the meadow. The herd
    // follows instead: each animal walks out on its own, the centre
    // moves with them, and the stragglers are pulled after it. See
    // `Animal::dangers` and `DANGER_RADIUS`.
    // **Head up until something puts it down.** Every path out of this
    // function that is not a mouthful, a drink or a doze is an animal walking
    // or standing with its head where a head normally is, and writing that
    // once here is cheaper -- and much harder to forget -- than writing it in
    // the eleven places below that return. What it *was* is kept, because the
    // feeding bout below is an alternation and an alternation needs to know
    // which half it is in.
    let was = animal.attitude;
    animal.attitude = primitive_shared::protocol::Attitude::Easy;

    if let Some((dx, dz)) = animal.danger_underfoot() {
        animal.mind = Mind::Wander;
        animal.wants_yaw = open_heading(world, animal, (-dz).atan2(-dx));
        animal.next_thought = rng.range(1.5, 3.5);
        return;
    }

    // **Thirsty: go to the water.**
    //
    // After the remembered danger and before the herd, and both
    // positions are decisions. A place the herd was shot at is worth
    // leaving whatever else the animal wanted -- thirst is a need and a
    // hunter is a reason to be somewhere else entirely. But thirst beats
    // the herd pull, because an animal that went back to the middle of
    // its herd before every drink would never reach a river the herd is
    // not standing on, and what a watering place *is* is the thing that
    // pulls a herd off its own centre for a minute.
    //
    // Nothing here is reached with anything at all in sight: `graze` is
    // only ever called when there is no player, no threat and no quarry
    // (see `think` and `think_hunter`), which is what makes "fleeing
    // beats thirst" true without a line of code saying so.
    // Thirsty enough to go looking, or already at the water and not yet
    // done: see the note on `Animal::water` being cleared only when the
    // thirst is spent.
    if animal.thirst >= THIRSTY_AT || (animal.water.is_some() && animal.thirst > 0.0) {
        if animal.water.is_none() && animal.next_water_scan <= 0.0 {
            // Charged whether or not anything is found: a dry meadow
            // must not cost a scan a second. See `WATER_SCAN_INTERVAL`.
            animal.next_water_scan = WATER_SCAN_INTERVAL;
            animal.water = water_near(world, animal);
        }
        if let Some((wx, wz)) = animal.water {
            let (dx, dz) = (wx - animal.at().0, wz - animal.at().2);
            if dx * dx + dz * dz <= DRINK_REACH * DRINK_REACH {
                animal.mind = Mind::Drink;
                // Facing the water, because that is where its head is.
                animal.wants_yaw = dz.atan2(dx);
                animal.attitude = primitive_shared::protocol::Attitude::Drinking;
                animal.next_thought = rng.range(DRINK_SECONDS.0, DRINK_SECONDS.1);
            } else {
                animal.mind = Mind::Wander;
                animal.wants_yaw = open_heading(world, animal, dz.atan2(dx));
                // Often, and this is the whole of what keeps an animal
                // from swimming in the pond it came to drink from: a
                // deer walks two blocks in a second, `DRINK_REACH` is
                // one and a half, and an approach re-aimed once a second
                // therefore steps straight past the point at which it
                // should have stopped -- into the water, where `walk`
                // turns it away, and round the pond for ever.
                animal.next_thought = rng.range(0.3, 0.6);
            }
            return;
        }
    }

    // **Wary: keep drifting off from where the danger was**, and do not
    // stand long anywhere. See `WARY_SECONDS`.
    let mut restless: f32 = restless;
    if let (true, Some((tx, tz))) = (animal.wary_for > 0.0, animal.threat_at) {
        let (dx, dz) = (animal.at().0 - tx, animal.at().2 - tz);
        if dx.hypot(dz) < animal.species.awareness() * 1.5 && rng.chance(0.6) {
            animal.mind = Mind::Wander;
            animal.wants_yaw = open_heading(world, animal, dz.atan2(dx) + rng.range(-0.6, 0.6));
            animal.next_thought = rng.range(1.0, 2.5);
            return;
        }
        restless = restless.max(0.5);
    }

    // **A rat keeps to the walls.** Everything below is a grazer's day --
    // a herd, a tuft to walk to, a random heading across open ground --
    // and a rat that took it crossed the middle of the storeroom like a
    // hare crossing a meadow. See `skulk`.
    if animal.species == Species::Rat {
        skulk(animal, world, rng);
        return;
    }

    // ---- the herd and the pack ----
    //
    // **A herd follows somebody.** What was here was one rule -- drift back
    // to the middle of the others when you have strayed -- and a herd made of
    // only that moves when one animal happens to wander and the rest are
    // pulled after it, a few seconds late, one at a time: a scatter that
    // reassembles rather than a herd going somewhere. Now there is a leader
    // (`Neighbours::leader`), and three rules in order: do not stand on top
    // of one another (`PERSONAL_SPACE`), go with the leader when it moves
    // (`HERD_FOLLOW`), and graze near it when it does not -- more patiently
    // than it does, so the leader is the one that sets the herd off.
    let grouping = animal.species.grouping();
    // **The stallion goes for the one that has strayed**, before any rule
    // about his own place in the herd: out past her, so the herd's own rules
    // -- which put her back toward the middle of whoever is near -- have him
    // on the far side to put her back toward.
    if let Some((sx, sz)) = seen.straggler {
        let (dx, dz) = (sx - animal.at().0, sz - animal.at().2);
        animal.mind = Mind::Wander;
        animal.wants_yaw = open_heading(world, animal, dz.atan2(dx));
        animal.next_thought = rng.range(0.8, 1.6);
        return;
    }
    if matches!(grouping, Grouping::Herd | Grouping::Pack) {
        if let Some((_, mate)) = seen.packmate {
            let (dx, dz) = (animal.at().0 - mate.0, animal.at().2 - mate.2);
            if dx.hypot(dz) < PERSONAL_SPACE {
                animal.mind = Mind::Wander;
                animal.wants_yaw = open_heading(world, animal, dz.atan2(dx) + rng.range(-0.5, 0.5));
                animal.next_thought = rng.range(0.4, 0.8);
                return;
            }
        }
        if let Some(leader) = seen.leader {
            let gap = if grouping == Grouping::Pack { PACK_FOLLOW } else { HERD_FOLLOW };
            let (dx, dz) = (leader.at.0 - animal.at().0, leader.at.2 - animal.at().2);
            let behind = dx.hypot(dz);
            if (leader.moving && behind > gap * 0.6) || behind > gap * 1.2 {
                // Along the leader's line, bent toward the leader the further
                // back it is: a herd moving in file, not converging on a point.
                let toward = dz.atan2(dx);
                let pull = ((behind - gap * 0.6) / gap).clamp(0.0, 1.0);
                let heading = if leader.moving {
                    let (sin, cos) = (
                        leader.heading.sin() * (1.0 - pull) + toward.sin() * pull,
                        leader.heading.cos() * (1.0 - pull) + toward.cos() * pull,
                    );
                    sin.atan2(cos)
                } else {
                    toward
                };
                animal.mind = Mind::Wander;
                animal.wants_yaw = open_heading(world, animal, heading);
                animal.next_thought = rng.range(0.6, 1.4);
                return;
            }
            // Near a leader that is standing: stand too, mostly.
            restless *= 0.4;
        }
    }

    // Drifting back to the others. Only when it has actually strayed:
    // an animal that steered at the middle of its herd from inside it
    // would pile the whole herd onto one block, which is not a herd, it
    // is a heap. How far is straying is the kind's own (`Grouping`): a
    // hare two meadows' width from the next is still where hares are.
    let comfort = match grouping {
        Grouping::Herd => HERD_COMFORT,
        Grouping::Pack => PACK_COMFORT,
        _ => LOOSE_COMFORT,
    };
    if let Some((cx, cz)) = seen.centre {
        let (dx, dz) = (cx - animal.at().0, cz - animal.at().2);
        if dx * dx + dz * dz > comfort * comfort {
            animal.mind = Mind::Wander;
            animal.wants_yaw = open_heading(world, animal, dz.atan2(dx));
            animal.next_thought = rng.range(1.5, 3.5);
            return;
        }
    }

    if rng.chance(restless) {
        animal.mind = Mind::Wander;
        // Toward something worth walking to, if there is any. A wander
        // aimed at nothing is a random walk with an animal drawn on it;
        // a wander aimed at the nearest tuft is the same cost and reads
        // as foraging. Failing that, somewhere it can at least walk --
        // see `open_heading`, without which a wander into a wall is
        // three seconds of an animal pressed against it.
        let wanted = if animal.species.is_predator() {
            None
        } else {
            food_heading(world, animal)
        };
        animal.wants_yaw = match wanted {
            Some(yaw) => yaw,
            None => match wander_room(world, animal, rng.range(0.0, std::f32::consts::TAU)) {
                Some(yaw) => yaw,
                // Nowhere to go at all: it stands, facing as it was.
                None => {
                    animal.mind = Mind::Idle;
                    animal.wants_yaw
                }
            },
        };
        animal.next_thought = rng.range(1.5, 5.0);
        // **In company, a short wander and not away from the one in front.**
        // Five seconds at a walk is ten blocks, and a herd animal that took
        // one of those the wrong way was past `HERD_RADIUS` of everything --
        // out of sight of its herd, with no herd rule left that could reach
        // it, for the rest of its life. Measured on
        // `wolves_of_one_pack_stay_within_sixteen_blocks_of_each_other`: one
        // wolf of five was fifty blocks off after two minutes.
        if matches!(grouping, Grouping::Herd | Grouping::Pack) && seen.company > 0 {
            animal.next_thought = rng.range(1.0, 2.5);
            if let Some(leader) = seen.leader {
                let gap = if grouping == Grouping::Pack { PACK_FOLLOW } else { HERD_FOLLOW };
                let (dx, dz) = (leader.at.0 - animal.at().0, leader.at.2 - animal.at().2);
                if dx.hypot(dz) > gap * 0.8 {
                    animal.wants_yaw = open_heading(world, animal, dz.atan2(dx) + rng.range(-0.8, 0.8));
                }
            }
        }
    } else {
        // **What it is standing over decides how long it stands there.**
        //
        // Not *whether* -- that was the first shape of this and it was
        // wrong in a way the tests caught: on grassland `standing_in_food`
        // is true everywhere, so an animal that fed instead of deciding
        // fed for ever and a meadow full of deer never moved again.
        //
        // Lengthening the pause is the whole effect that was wanted. An
        // animal that stops for the same second and a half wherever it
        // happens to be is a random walk with a drawing on it; one that
        // stops for six seconds where the grass is has a reason to be
        // standing there, and that reading costs one field lookup.
        animal.mind = Mind::Idle;
        // **Standing is not being switched off.** An idle animal used to
        // be perfectly still for up to ten seconds, which is a statue
        // with a walk cycle; half the time it now looks somewhere else
        // while it stands, which costs one number and is most of what
        // makes a field of grazing deer read as alive.
        if rng.chance(0.5) {
            animal.wants_yaw += rng.range(-1.1, 1.1);
        }
        use primitive_shared::protocol::Attitude;
        let feet = primitive_shared::geometry::narrow(animal.position);
        let grass = !animal.species.is_predator() && standing_in_food(world, feet);
        animal.next_thought = if animal.wary_for > 0.0 {
            // Head up again soon: a wary animal feeds in snatches.
            //
            // **And the head is actually up.** This branch is the one an
            // animal takes when something has frightened it and gone: the
            // pause is short because it will not settle, and it spends the
            // pause looking, which is the difference between a wary animal
            // and a hungry one standing in the same spot.
            animal.attitude = Attitude::Alert;
            rng.range(0.8, 2.0)
        } else if is_night(time_of_day) {
            if rng.chance(NIGHT_DOZE) {
                animal.attitude = woods::rest(animal.species, rng);
            }
            rng.range(4.0, 10.0)
        } else if is_midday(time_of_day) && in_shade(world, animal) && rng.chance(MIDDAY_CHANCE) {
            // **Lying up in the shade through the middle of the day.** See
            // `MIDDAY_REST`. Charged one `wooded` scan, and only on the
            // thought that is already standing still, at noon, on the
            // fraction of thoughts `MIDDAY_CHANCE` lets through -- which is
            // a few block reads a minute for an animal in a wood and none at
            // all for one in a meadow, because `is_midday` is a compare and
            // it is tested first.
            animal.attitude = woods::rest(animal.species, rng);
            rng.range(MIDDAY_REST.0, MIDDAY_REST.1)
        } else if grass {
            // **Mouthfuls, with the head coming up between them.** A herd
            // that grazed with every head down for six seconds at a time
            // looked like a herd of animals looking for something they had
            // dropped; what one actually does is take two or three bites and
            // then stand up and look round, because a head in the grass
            // cannot see a wolf. Alternated on the thought rather than run on
            // a clock of its own, so a bout is a whole number of decisions
            // and the two never fall out of step.
            if was == Attitude::Feeding {
                animal.attitude = Attitude::Alert;
                rng.range(1.2, 2.6)
            } else {
                animal.attitude = Attitude::Feeding;
                rng.range(FEEDING_SECONDS.0, FEEDING_SECONDS.1)
            }
        } else {
            rng.range(1.0, 4.0)
        };
    }
}

/// Is there something to eat in the cell an animal is standing in, or in
/// the one under its feet?
///
/// Two lookups. What counts is what a grazing animal would actually put
/// its head down for: a tuft of grass, a berry bush, reeds, a flower --
/// anything the world calls foliage -- or plain turf, which is grass and
/// is the commonest thing under an animal's feet in this world.
pub(super) fn standing_in_food(world: &dyn BlockWorld, feet: (f32, f32, f32)) -> bool {
    let (x, z) = (feet.0.floor() as i32, feet.2.floor() as i32);
    let y = feet.1.floor() as i32;
    let here = world
        .block(x, y, z)
        .is_some_and(primitive_shared::types::is_foliage);
    let under = world.block(x, y - 1, z).is_some_and(is_pasture);
    here || under
}

/// Ground a herd stands on and grazes: turf, and the savanna's dry turf.
///
/// **One answer for spawning and for grazing**, because the savanna's floor
/// stopped being `BLOCK_GRASS` the day it became dry turf
/// (`types::BLOCK_DRY_TURF`) -- and three separate "is it grass" checks
/// meant a savanna whose zebra and antelope could neither arrive nor find
/// anything to eat on the one ground they are allowed to live on.
///
/// Asked as "would that ground's own grass grow here", with the tuft that
/// belongs on it, so a field of turf under a roof or on a cave ledge is
/// still refused exactly as it was.
/// Is this a floor the spawner will put `species` down on?
///
/// **Grass for everything that grazes or hunts, and the shore's own floor
/// for the shore's two** (`Species::walks_on_sand`, which carries the whole
/// argument). `is_pasture` on its own was the answer for eighteen species
/// and would have meant a world with no crabs and no monkeys in it: a beach
/// is sand, and sand grows nothing.
///
/// The shore's list is what a tideline is made of and deliberately not "any
/// solid block": an animal standing on a rock face, on a cave floor or on
/// somebody's roof is still an animal that came from nowhere, which is what
/// the pasture test was protecting.
pub(super) fn spawn_ground(species: Species, under: primitive_shared::types::BlockId) -> bool {
    use primitive_shared::types::{block_kind, BLOCK_COBBLESTONE, BLOCK_GRAVEL, BLOCK_SAND};
    is_pasture(under)
        || (species.walks_on_sand()
            && matches!(block_kind(under), BLOCK_SAND | BLOCK_GRAVEL | BLOCK_COBBLESTONE))
}

/// How many of `keep_the_kept`'s calls pass between two looks for a stack by
/// an animal that wants one: forty ticks, two seconds.
///
/// **Not every tick**, because the look is eighteen hundred cells
/// (`MANGER_REACH` round and `MANGER_RISE` up and down, and twice that for an
/// animal standing away from its home) and an animal with no stack in reach
/// wants one every tick from the moment it passes `STACK_AFTER_DAYS` until
/// somebody feeds it. Two seconds late to a stack is nothing to an animal
/// that has half a day before it is hungry.
pub(super) const MANGER_LOOK_EVERY: u32 = 40;

/// The haystacks a kept animal can eat from, nearest its feet first, with the
/// hay each still holds once `taken` (bites already promised this step) is
/// counted off.
///
/// **Two boxes: where it is standing, and where it lives.** The feet alone
/// were the whole rule, and that made a week away turn on which cell a sheep
/// happened to be standing in when the server stopped watching it: `unpark`
/// feeds the absence from `stacks_in_reach` too, so a flock parked by the
/// gate of a long pen came back thin while the flock parked by the stack came
/// back fat, out of the same pen, on the same hay, for no reason a player
/// could see or plan against. Where an animal froze is not a decision anybody
/// made; where its home is (`Keeping::home` -- the place it was last fed while
/// tame) is the one the player made when they built the pen.
///
/// Rejected: **home only.** Then a tame sheep walked out to a stack in a field
/// and standing on top of it would starve beside it, which is the opposite
/// bug and a worse one, because the player can see that stack.
///
/// The home box is skipped when the home is the feet's own cell, and its cells
/// inside the feet's box are skipped, so the common case -- an animal at home
/// -- pays for one box and no hay is ever counted twice.
pub(super) fn stacks_in_reach(
    world: &dyn BlockWorld,
    feet: (f64, f64, f64),
    home: Option<(f32, f32, f32)>,
    taken: &std::collections::HashMap<(i32, i32, i32), u32>,
) -> Vec<((i32, i32, i32), u32)> {
    use husbandry::{MANGER_REACH, MANGER_RISE};
    let (fx, fy, fz) = (feet.0.floor() as i32, feet.1.floor() as i32, feet.2.floor() as i32);
    let mut found = Vec::new();
    // Sorted by the distance from the feet even for a stack found round the
    // home, because "nearest first" is what `take_bites` spends, and the
    // nearest stack to the animal is the one it is standing at.
    let mut look = |ox: i32, oy: i32, oz: i32, skip_feet_box: bool| {
        for dy in -MANGER_RISE..=MANGER_RISE {
            for dz in -MANGER_REACH..=MANGER_REACH {
                for dx in -MANGER_REACH..=MANGER_REACH {
                    let cell = (ox + dx, oy + dy, oz + dz);
                    if skip_feet_box
                        && (cell.0 - fx).abs() <= MANGER_REACH
                        && (cell.1 - fy).abs() <= MANGER_RISE
                        && (cell.2 - fz).abs() <= MANGER_REACH
                    {
                        continue;
                    }
                    let Some(left) = world.block(cell.0, cell.1, cell.2).and_then(primitive_shared::types::hay_in_stack) else {
                        continue;
                    };
                    let left = u32::from(left).saturating_sub(taken.get(&cell).copied().unwrap_or(0));
                    if left > 0 {
                        let (ax, ay, az) = (cell.0 - fx, cell.1 - fy, cell.2 - fz);
                        found.push((cell, left, ax * ax + ay * ay + az * az));
                    }
                }
            }
        }
    };
    look(fx, fy, fz, false);
    if let Some((hx, hy, hz)) = home {
        let (hx, hy, hz) = (hx.floor() as i32, hy.floor() as i32, hz.floor() as i32);
        if (hx, hy, hz) != (fx, fy, fz) {
            look(hx, hy, hz, true);
        }
    }
    found.sort_by_key(|&(_, _, far)| far);
    found.into_iter().map(|(cell, left, _)| (cell, left)).collect()
}

/// `eaten` bites out of `stacks`, nearest first, written down both as bites
/// promised (`taken`) and as bites for the tick loop to take out of the world.
pub(super) fn take_bites(
    stacks: &[((i32, i32, i32), u32)],
    mut eaten: u32,
    taken: &mut std::collections::HashMap<(i32, i32, i32), u32>,
    bites: &mut Vec<(i32, i32, i32)>,
) {
    for &(cell, left) in stacks {
        if eaten == 0 {
            break;
        }
        let here = eaten.min(left);
        eaten -= here;
        *taken.entry(cell).or_insert(0) += here;
        bites.extend(std::iter::repeat_n(cell, here as usize));
    }
}

pub(super) fn is_pasture(under: primitive_shared::types::BlockId) -> bool {
    use primitive_shared::types::{block_kind, BLOCK_DRY_GRASS, BLOCK_DRY_TURF, BLOCK_TALL_GRASS};
    match block_kind(under) {
        BLOCK_GRASS => can_grow_on(BLOCK_TALL_GRASS, under),
        BLOCK_DRY_TURF => can_grow_on(BLOCK_DRY_GRASS, under),
        _ => false,
    }
}

/// A heading toward the nearest thing worth eating, if there is one
/// within `FORAGE_RANGE`.
///
/// Eight compass points, sampled outward. Not a search of every cell in
/// the radius -- that is two hundred lookups for an animal that only has
/// to end up *facing* roughly the right way, and it thinks again in a
/// second and a half. The heading is passed through `open_heading`, so
/// the animal never sets off toward a tuft on the far side of a lake.
pub(super) fn food_heading(world: &dyn BlockWorld, animal: &Animal) -> Option<f32> {
    const POINTS: usize = 8;
    let mut best: Option<(f32, f32)> = None;
    for point in 0..POINTS {
        let yaw = point as f32 / POINTS as f32 * std::f32::consts::TAU;
        let (sin, cos) = yaw.sin_cos();
        let mut distance = 2.0;
        while distance <= FORAGE_RANGE {
            let at = (
                animal.at().0 + cos * distance,
                animal.at().1,
                animal.at().2 + sin * distance,
            );
            // Only where the animal could stand, so a tuft on a ledge
            // over its head is not food.
            if let Some(y) = footing(world, at, animal.species) {
                if standing_in_food(world, (at.0, y, at.2)) {
                    match best {
                        Some((_, near)) if near <= distance => {}
                        _ => best = Some((yaw, distance)),
                    }
                    break;
                }
            }
            distance += 2.0;
        }
    }
    best.map(|(yaw, _)| open_heading(world, animal, yaw))
}

/// The nearest heading to the one wanted that the animal could actually
/// take, looking `LOOK_AHEAD` blocks down each.
///
/// Not a pathfinder and not trying to be. It answers one question --
/// "can I run that way?" -- and when the answer is no it asks again a
/// few degrees round, nearest first. That is enough for every case the
/// terrain here produces: a wall to swerve along, a ledge to turn from,
/// a pond to go round. What it deliberately will not do is find its way
/// out of a pit, because an animal that could is an animal a player
/// cannot trap, and trapping one is a legitimate way to catch dinner.
///
/// If nothing is open it returns the heading it was given: cornered is a
/// real answer, and one the player has earned.
pub(super) fn open_heading(world: &dyn BlockWorld, animal: &Animal, wanted: f32) -> f32 {
    if way_is_open(world, animal, wanted) {
        return wanted;
    }
    for swerve in SWERVES {
        for side in [swerve, -swerve] {
            if way_is_open(world, animal, wanted + side) {
                return wanted + side;
            }
        }
    }
    wanted
}

/// [`open_heading`], keeping the swerve the animal is already on while it
/// is still open: for an animal walking *to* something (a lure, a wander),
/// never for one getting away from something.
///
/// **A swerve already taken is kept while it is still open and still
/// within the fan.** Picked afresh, nearest first, at every thought,
/// the answer flipped: a tame sheep in its pen with the grain on the
/// far side of the fence was aimed at the grain, bumped, was swerved
/// along the fence, thought again a twelfth of a second later
/// (`steer_around`), was aimed at the grain again, bumped -- four
/// turns a second, left and right, on the spot, for as long as the
/// grain was there (236 reversals a minute, measured). The owner saw
/// it as animals spinning when they have nowhere to go. Kept, the
/// swerve is a walk along the fence, which is what an animal that
/// wants to be on the other side of one does.
///
/// **Not in `open_heading` itself**, where it was first put: a duck put up
/// off a pond bolts through it, and kept the heading it had been sitting on
/// rather than the one away from the player -- it never got up off the
/// water (`a_duck_put_up_off_a_deep_pond_goes_up_smoothly_on_the_screen_and_never_under`).
/// A fright wants the way away from it every time it is asked.
pub(super) fn open_heading_kept(world: &dyn BlockWorld, animal: &Animal, wanted: f32) -> f32 {
    if way_is_open(world, animal, wanted) {
        return wanted;
    }
    let kept = animal.wants_yaw;
    let off = (kept - wanted).rem_euclid(std::f32::consts::TAU);
    let off = off.min(std::f32::consts::TAU - off);
    if off > 1e-3 && off <= SWERVES[SWERVES.len() - 1] + 1e-3 && way_is_open(world, animal, kept) {
        return kept;
    }
    open_heading(world, animal, wanted)
}

/// A heading for a wander that has nothing to walk to, or `None` when
/// there is no room to wander in at all.
///
/// **Hemmed in, the most room and the least turn.** `open_heading` asks for
/// `LOOK_AHEAD` blocks clear, and in a pen three blocks across no heading
/// has them: it handed back the random heading it was given, and a kept
/// sheep spent its day turning on the spot to face a fence chosen at
/// random, walking a step into it, and turning again at the bump's
/// rethink -- two and a half turns a minute standing still, which is the
/// animals the owner saw spinning when they had nowhere to go. Now, short
/// of an open way, it takes the compass point with the longest clear run
/// and, of those equally long, the one nearest where it already faces --
/// so a penned animal paces its pen rather than pirouetting in it -- and
/// with not one block clear anywhere it does not wander.
pub(super) fn wander_room(world: &dyn BlockWorld, animal: &Animal, wanted: f32) -> Option<f32> {
    use std::f32::consts::TAU;
    let open = open_heading_kept(world, animal, wanted);
    if way_is_open(world, animal, open) {
        return Some(open);
    }
    const POINTS: usize = 8;
    let mut best: Option<(f32, f32, f32)> = None;
    for point in 0..POINTS {
        let yaw = point as f32 / POINTS as f32 * TAU;
        let run = clear_run(world, animal, yaw, LOOK_AHEAD);
        if run < 1.0 {
            continue;
        }
        let turn = (yaw - animal.yaw).rem_euclid(TAU);
        let turn = turn.min(TAU - turn);
        if best.is_none_or(|(_, most, least)| run > most || (run == most && turn < least)) {
            best = Some((yaw, run, turn));
        }
    }
    // **Standing still is only for an animal hemmed in on dry ground.** In
    // the water every heading has no footing -- `footing` calls a lake the
    // far side of a wall -- and so does a bird on the wing; both still go
    // where they were going, as they did before this asked.
    match best {
        Some((yaw, _, _)) => Some(yaw),
        None if animal.on_ground && !animal.wet => None,
        None => Some(open),
    }
}

/// The four sides of a cell, in the order `walls_beside` answers them.
pub(super) const SIDES: [(i32, i32); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];

/// How far a rat in the open looks for a wall to run to, in blocks.
///
/// Six: the middle of any room a player builds is within six of a wall,
/// so inside a house the answer is always found; out in a field it is
/// not, and a rat there wanders -- which is right, a field is not where
/// it lives.
pub(super) const SKULK_LOOK: f32 = 6.0;

/// Which sides of the cell `at` stands in have something solid at body
/// height beside it: a wall, a chest, the leg of a bench.
pub(super) fn walls_beside(world: &dyn BlockWorld, at: (f32, f32, f32)) -> [bool; 4] {
    let (x, y, z) = (at.0.floor() as i32, at.1.floor() as i32, at.2.floor() as i32);
    SIDES.map(|(dx, dz)| world.block(x + dx, y, z + dz).is_some_and(|b| stand_height(b) > 0.0))
}

/// Whether something with a box hangs over the cell a step or two up --
/// a table, a shelf, a low roof: the "under the furniture" a rat hides in.
pub(super) fn roofed(world: &dyn BlockWorld, at: (f32, f32, f32)) -> bool {
    let (x, y, z) = (at.0.floor() as i32, at.1.floor() as i32, at.2.floor() as i32);
    (1..=2).any(|up| world.block(x, y + up, z).is_some_and(|b| stand_height(b) > 0.0))
}

/// A rat's day with nothing in sight: along a wall, into a corner, still.
///
/// **Steering and not a search.** It reads the four cells beside it once
/// per thought (a second or less), plus at most eight short runs of
/// `clear_run` when it is out in the open -- a few dozen block reads a
/// second for a house that holds four rats at most (`vermin::MOST_RATS`).
/// Three shapes were weighed:
///
/// * **A wall-following heading, re-aimed often** (this): with a wall
///   beside it, it runs along it, keeping the way it was going; in a
///   corner or under something it stops and stays a while; in the open
///   it makes for the nearest wall. Cheap, and it reads as a rat.
/// * **A path to the nearest dark corner** (`pathfinder`-style): the
///   right answer for "where would it go", at the price of a search per
///   rat per decision -- and the walk it produces is a beeline across
///   the floor to the corner, which is exactly the thing not wanted.
/// * **A bias on `open_heading`** toward headings with a wall beside
///   them: one line, but it only ever touches the moment of choosing,
///   and a rat that chose well then ran four seconds straight out of
///   the corner into the middle of the room anyway.
///
/// The thoughts are short (under a second and a half) for the same
/// reason the last one fails: a heading along a wall is only along it
/// until the wall ends, and a rat that is not asked again at the corner
/// runs on into the room.
pub(super) fn skulk(animal: &mut Animal, world: &dyn BlockWorld, rng: &mut Rng) {
    let at = animal.at();
    let walls = walls_beside(world, at);
    let beside = walls.iter().filter(|&&w| w).count();
    // Hidden: a corner, or something over it. It stays -- most of a rat's
    // night in a house is spent not being seen -- but not for ever, or
    // the first corner it found would be the only place it ever was.
    if (beside >= 2 || (beside >= 1 && roofed(world, at))) && rng.chance(0.6) {
        animal.mind = Mind::Idle;
        animal.next_thought = rng.range(2.0, 6.0);
        return;
    }
    animal.mind = Mind::Wander;
    if beside > 0 {
        // Along the wall, the way it was already facing if that is one of
        // the two ways along it: a rat that picked afresh each second
        // would shuttle back and forth over the same block.
        let (sin, cos) = animal.yaw.sin_cos();
        let mut best: Option<(f32, f32)> = None;
        for (side, &wall) in SIDES.iter().zip(walls.iter()) {
            if !wall {
                continue;
            }
            for along in [(-side.1, side.0), (side.1, -side.0)] {
                let yaw = (along.1 as f32).atan2(along.0 as f32);
                if !way_is_open(world, animal, yaw) {
                    continue;
                }
                // Now and then it turns back: a rat pacing one wall to
                // its end and back is a rat, one circling the room for
                // ever is a clockwork toy.
                let keep = along.0 as f32 * cos + along.1 as f32 * sin + rng.range(-0.6, 0.6);
                if best.is_none_or(|(_, k)| keep > k) {
                    best = Some((yaw, keep));
                }
            }
        }
        if let Some((yaw, _)) = best {
            animal.wants_yaw = yaw;
            animal.next_thought = rng.range(0.4, 1.2);
            return;
        }
    }
    // In the open (or boxed in): make for the nearest wall it can see.
    // A run that stops short of `SKULK_LOOK` stopped at something.
    let nearest = (0..8)
        .map(|k| k as f32 * std::f32::consts::FRAC_PI_4 + animal.yaw)
        .map(|yaw| (yaw, clear_run(world, animal, yaw, SKULK_LOOK)))
        .filter(|&(_, run)| run < SKULK_LOOK)
        .min_by(|a, b| a.1.total_cmp(&b.1));
    animal.wants_yaw = match nearest {
        // Nearly there: the run is to the last open block, so go straight.
        Some((yaw, _)) => yaw,
        None => open_heading(world, animal, rng.range(0.0, std::f32::consts::TAU)),
    };
    animal.next_thought = rng.range(0.4, 1.0);
}

/// Could this animal walk `LOOK_AHEAD` blocks along that heading?
pub(super) fn way_is_open(world: &dyn BlockWorld, animal: &Animal, yaw: f32) -> bool {
    let (sin, cos) = yaw.sin_cos();
    let mut at = animal.at();
    let mut left = LOOK_AHEAD;
    while left > 0.0 {
        let ahead = (at.0 + cos, at.1, at.2 + sin);
        let Some(y) = footing(world, ahead, animal.species) else {
            return false;
        };
        // Prefer a path between beds. Escape scoring uses clear_run instead:
        // a field is not a fence when a predator is closing in.
        let under = world.block(ahead.0.floor() as i32, y as i32 - 1, ahead.2.floor() as i32);
        if under.is_some_and(|b| primitive_shared::types::block_kind(b) == primitive_shared::types::BLOCK_FARMLAND) {
            return false;
        }
        at = (ahead.0, y, ahead.2);
        left -= 1.0;
    }
    true
}

/// Where an animal's feet would end up one block along, or `None` if
/// there is nowhere to put them.
///
/// The same three rules `walk` enforces a tick at a time -- climb what
/// is a step high, drop what is a safe step down, do not go in the water
/// -- asked a block *before* walking into them instead of after. That is
/// the whole of the difference between an animal that looks where it is
/// going and one that finds out on arrival.
pub(super) fn footing(world: &dyn BlockWorld, at: (f32, f32, f32), species: Species) -> Option<f32> {
    let highest = (at.1 + STEP_HEIGHT).floor() as i32;
    let lowest = (at.1 - SAFE_STEP_DOWN).floor() as i32;
    for y in (lowest.max(1)..=highest).rev() {
        let feet = (at.0, y as f32, at.2);
        // Something to stand on. Unloaded ground is not footing: an
        // animal must not plan a route through terrain that has not
        // arrived.
        let under = world.block(at.0.floor() as i32, y - 1, at.2.floor() as i32)?;
        // Even a short cutting the animal could step over is prickly.
        if primitive_shared::opuntia::stage(under).is_some() {
            return None;
        }
        if stand_height(under) <= 0.0 {
            continue;
        }
        if !fits(world, primitive_shared::geometry::wide(feet), species) {
            continue;
        }
        // Water is the far side of a wall, not a floor. Nothing here
        // swims, so a route into a lake is a route to floating about in
        // the middle of one where no player can reach it.
        if enters_liquid(world, primitive_shared::geometry::wide(feet)) {
            return None;
        }
        return Some(y as f32);
    }
    None
}

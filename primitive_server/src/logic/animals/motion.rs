//! An animal's body in the world: walking, stepping up and down,
//! steering round what is in the way, water underfoot, and what the
//! world does to a body -- drowning, burning, the stakes in a pit, a
//! young one kept beside its mother, and a dead one lying still.
//!
//! `walk` is long because a body is: every case in it is one a player
//! found as an animal stuck, sliding or vibrating against a wall, and
//! the comment beside each says which.

use super::*;

/// Moves an animal, one axis at a time, against the world.
///
/// Momentum rather than teleportation: what an animal *wants* is a
/// direction and a speed, and what it gets is an acceleration toward
/// that. Three things fall out of the change and all three are the boar
/// -- a charge takes a moment to wind up, it cannot turn on the spot at
/// full tilt, and it carries on past where it was aimed. The shape this
/// replaced set the velocity directly, which made a charging boar a
/// cursor that happened to have a speed limit.
///
/// Returns fall damage, if this tick's landing carried any -- the one
/// piece of this function's own business that the tick loop still needs
/// afterwards, to fold into the same hazard list fire and held breath
/// use. See `Animals::step`.
pub(super) fn walk(animal: &mut Animal, world: &dyn BlockWorld, dt: f32) -> f32 {
    let mut wanted = match animal.mind {
        Mind::Idle | Mind::Watch | Mind::Recover | Mind::Drink => 0.0,
        Mind::Wander => animal.species.walk_speed(),
        // A cruise, not a bolt -- see `CRUISE_FRACTION`. It is also the
        // one moving state `think` does not count as running, so a bird
        // that has flown home still has its wind for the fright that
        // finds it there.
        Mind::Homing | Mind::Soar => flat_out(animal.species) * CRUISE_FRACTION,
        Mind::Flee | Mind::Charge | Mind::Chase => flat_out(animal.species),
    };
    // Slowing on the final approach -- see `APPROACH_SLOWEST`. Four arrival
    // radii out it is still the cruise; over the spot, the slowest.
    if animal.mind == Mind::Homing && animal.species.flies() {
        if let Some((tx, tz)) = animal.bound_for {
            let left = (tx - animal.at().0).hypot(tz - animal.at().2);
            wanted *= (left / (HOME_REACH * 4.0)).clamp(APPROACH_SLOWEST, 1.0);
        }
    }

    // **A blown animal is still running, and it is slower.**
    //
    // The meter is counted in `think`, which is the one place that
    // decides whether this animal is running at all; what happens here
    // is the only thing that reads it. Applied to `wanted` before the
    // wade and the pace, so it is a fact about the animal's legs rather
    // than about the ground: a tired deer in a river is tired and
    // wading, and the two multiply.
    //
    // It is not applied to a walk. An animal that could not *walk*
    // properly after a chase would be an animal that limps for a minute
    // every time anything startles it, and nobody would read that as
    // tiredness -- they would read it as an animal stuck on something.
    // See `Species::stamina_seconds` for what the numbers buy and
    // `BLOWN_SPEED` for why it is three fifths and not a stop.
    //
    // **...and a bird in the air is not running.** Its wind is its legs'
    // (`Species::stamina_seconds`, three seconds for a grouse) and it was
    // charged for the whole of a flight: three seconds after a flush the bird
    // was "blown" and slowed to three fifths in mid-air -- the braking a
    // player saw, and the reason a sprinting player caught up with it. A
    // wing's work is paid for in the climb and the glide (`SPEED_PER_SINK`),
    // not in a meter that runs out.
    if animal.stamina <= 0.0 && !(animal.species.flies() && !animal.on_ground) {
        wanted *= BLOWN_SPEED;
    }

    // In the water it *wades*, and this has to be decided here rather
    // than beside the buoyancy below: what follows turns `wanted` into a
    // velocity, and a slowdown applied after that is a slowdown applied
    // to nothing -- which is what it was until the compiler pointed out
    // that the assignment was never read.
    //
    // Buoyancy alone floats an animal to the surface and leaves it
    // walking across the top of a lake at full speed, because nothing
    // horizontal is in its way. From the shore that looks exactly like
    // an animal that cannot tell water from ground.
    let wading = in_liquid(world, animal.position, animal.species);
    if wading {
        // Wading for everything that fell in, swimming for the four that
        // live there: see `woods::swim_pace`.
        wanted *= if animal.species.takes_to_water() { woods::swim_pace(animal.species) } else { WADE_SPEED };
    }
    animal.afloat = wading && animal.species.takes_to_water() && animal.under_for <= 0.0;
    // **The wings open before the feet leave the ground.** See
    // `WINGS_OPEN_SECONDS`: while they are opening, the bird stands.
    // In the water at its middle, or with its feet in it: a duck at the top of
    // its bob has its middle in the air and its feet still wet.
    animal.wet = wading || {
        let feet = animal.position.1 - 0.25;
        world
            .block(animal.position.0.floor() as i32, feet.floor() as i32, animal.position.2.floor() as i32)
            .is_some_and(primitive_shared::types::is_liquid)
    };
    let wants_air = animal.species.flies() && matches!(animal.mind, Mind::Flee | Mind::Homing | Mind::Soar);
    let grounded = animal.on_ground || animal.afloat || animal.wet;
    let winding = if !wants_air {
        animal.spreading = 0.0;
        false
    } else if grounded && animal.spreading < WINGS_OPEN_SECONDS {
        animal.spreading += dt;
        true
    } else {
        animal.spreading = WINGS_OPEN_SECONDS;
        false
    };
    // Getting up, asleep in a den, or woken and not yet awake. See
    // `woods::pace`.
    wanted *= woods::pace(animal);
    // ...and its wounds: a lame leg, a stunned head. See `wounds::pace`.
    wanted *= wounds::pace(animal);
    // ...and this animal's own pace, so a herd is several animals
    // rather than one animal drawn four times. See `Animal::pace`.
    wanted *= animal.pace;
    // A young one's legs, and a mother keeping to them. See `keep_family`.
    wanted *= youth::speed(animal.growth);
    wanted = wanted.min(animal.speed_cap);

    // A walk bends. The drift is re-rolled at every thought and applied
    // while it is actually going somewhere -- a standing animal that
    // slowly rotated would be a weathervane.
    // **Only while wandering.** A fleeing animal that curved as well
    // read beautifully and quietly broke the hunt: the margin between a
    // wolf's run and a deer's is a designed number, and a deer that
    // spends part of its speed on turning is a deer that is never
    // caught. A run is a straight line for a reason.
    // **...and only while it is actually going.** A wander pressed against
    // a fence is still `Mind::Wander`, and the drift went on bending its
    // nose a few degrees one way and, re-rolled at every bump's rethink a
    // third of a second later, the other: a sheep with its head to the
    // rails twitching left and right for as long as it stood there.
    let going = animal.velocity.0.hypot(animal.velocity.2) > STANDING_STILL * 0.5;
    if animal.mind == Mind::Wander && going {
        // Wrapped for the same reason `turn_towards` wraps its own
        // result: an accumulator that only ever grows loses precision
        // once it is large enough, and this one used to grow for as
        // long as the animal kept wandering the same way.
        animal.wants_yaw = (animal.wants_yaw + animal.drift * dt).rem_euclid(std::f32::consts::TAU);
    }

    // **A soaring gull flies a circle**, re-aimed every tick rather than every
    // thought: a heading held for a second at a cruise is five blocks of
    // straight line, and a circle of ten made of five-block chords is a
    // pentagon.
    if animal.mind == Mind::Soar {
        if let Some(centre) = animal.bound_for {
            animal.wants_yaw = circling(animal, centre);
        }
    }

    // A charge steers toward the patch of ground it was aimed at, not
    // toward the player. Everything else simply goes where it is facing.
    if let (Mind::Charge, Some((tx, tz))) = (animal.mind, animal.charge_at) {
        let (dx, dz) = (tx - animal.at().0, tz - animal.at().2);
        if dx * dx + dz * dz > 0.25 {
            animal.wants_yaw = dz.atan2(dx);
        }
    }

    // Turn toward where it wants to be pointing rather than snapping
    // there. A thought lands once a second and can reverse the facing,
    // and a body that reversed with it was the "it keeps changing which
    // way round it is" -- an animal spinning on the spot between frames.
    //
    // The client draws the yaw it is sent and interpolates only
    // position, so this is the only place a turn can be made to take
    // time.
    // **How fast it comes round is a fact about the animal.** One rate
    // for everything turned a hare and a deer at the same speed, which
    // is most of what made them read as the same object in different
    // skins: a hare pivots, a deer sweeps. Small things turn faster, and
    // anything running turns faster than anything grazing.
    let agility = nimbleness(animal.species);
    let urgency = match animal.mind {
        Mind::Flee | Mind::Chase => 1.4,
        // Not slower. A charge already commits by aiming at a patch of
        // ground rather than at the target (see `charge_at`), and
        // slowing the turn on top of that stretched the wind-up far
        // enough that a wolf's pounce stopped landing at all.
        _ => 1.0,
    };
    // **A charge at speed cannot turn.** The wind-up is exempt -- the
    // animal is standing still while it comes round to face its mark,
    // and capping *that* is the mistake the comment above records --
    // but once it is doing better than half its run it is committed:
    // the mark it was aimed at is where it goes, and the mark is a
    // point on the ground three blocks past where you were. A sidestep
    // at the last moment is therefore a clean miss, and the second the
    // boar spends in `Recover` turning round is the second its back is
    // to you (see `Animal::exposed_back`). The speed test rather than a
    // flag, because speed is the physical fact: a boar that has hit a
    // wall and stopped can turn, whatever state it is in.
    let speed_sq = animal.velocity.0 * animal.velocity.0 + animal.velocity.2 * animal.velocity.2;
    let committed_at = animal.species.run_speed() * animal.pace * COMMITTED_FRACTION;
    let committed = animal.mind == Mind::Charge && speed_sq > committed_at * committed_at;
    let most = if committed {
        CHARGE_TURN_RATE
    } else {
        TURN_RATE * agility * urgency
    };
    // **A bird in the air banks.** See `AIR_TURN_ACCEL` for what the
    // drone was: two hundred degrees a second of instant turn, which on the
    // ground is a hare pivoting and in the air is a thing with rotors.
    let airborne_bird = animal.species.flies() && !animal.on_ground && !wading;
    // **A bird does not fly a ruler line.** See `WEAVE`: a wander on the
    // heading it *wants*, so what comes of it is the ordinary banked turn and
    // not a body sliding sideways -- and faded out over the last
    // `WEAVE_FADES_AT` blocks of an approach, because a bird that weaved
    // while it was landing would never find the branch. A circle
    // (`Mind::Soar`) already bends every tick and is left alone.
    let aim = if airborne_bird && matches!(animal.mind, Mind::Homing | Mind::Flee) {
        let close = match animal.bound_for {
            Some((tx, tz)) => ((tx - animal.at().0).hypot(tz - animal.at().2) / WEAVE_FADES_AT).min(1.0),
            None => 1.0,
        };
        let turns = animal.air_phase / AIR_CYCLE * WEAVES_PER_CYCLE * std::f32::consts::TAU;
        animal.wants_yaw + WEAVE * close * turns.sin()
    } else {
        animal.wants_yaw
    };
    if airborne_bird {
        let speed = animal.velocity.0.hypot(animal.velocity.2);
        let rate_cap = (AIR_TURN_ACCEL / speed.max(min_airspeed(animal.species))).min(AIR_TURN_MOST);
        let delta = (aim - animal.yaw).rem_euclid(std::f32::consts::TAU);
        let delta = if delta > std::f32::consts::PI { delta - std::f32::consts::TAU } else { delta };
        let desired = (delta * AIR_TURN_GAIN).clamp(-rate_cap, rate_cap);
        let roll = AIR_ROLL * dt;
        animal.turn_rate = (animal.turn_rate + (desired - animal.turn_rate).clamp(-roll, roll)).clamp(-rate_cap, rate_cap);
        animal.yaw = (animal.yaw + animal.turn_rate * dt).rem_euclid(std::f32::consts::TAU);
    } else {
        // **A body cannot be turned and driven at once.**
        //
        // Four legs push along the body's own length, so a body pointing
        // across the line it is already travelling on has to spend its grip
        // redirecting what it has before any of it goes into going faster.
        // Nothing here said so, and what that looked like was an animal at a
        // full run changing direction without losing a block an hour -- a
        // thing steered rather than a thing running. A deer that has to slow
        // to come round a rock is a deer a player can cut the corner on,
        // which is what a chase through a wood is about.
        //
        // **Charged on the angle between the nose and the momentum**, not on
        // how fast the yaw is moving. That distinction is the whole of
        // whether this behaves: a rate charge bills an animal for holding a
        // steady curve, so anything swerving down a corridor paid a third of
        // its speed every tick for as long as it was in the corridor and
        // never got it back. This one is self-clearing -- the velocity swings
        // round to the new heading over the next few ticks and the charge
        // falls away with it -- and it is the physical statement besides.
        //
        // A quarter turn is the whole cost; anything stood still pays
        // nothing, because it has no momentum to redirect.
        //
        // **Only what is running.** A walk is slow enough that the grip is
        // never the limit -- a deer ambling to a river is not at the edge of
        // what its feet can do, and billing it a third of a walking pace for
        // every bend in its wander is a deer that takes half again as long to
        // cross a meadow for a reason nobody can see. It is also, measured,
        // the difference between a suite that passes and one that does not:
        // `a_thirsty_deer_walks_to_the_lake_and_not_into_it` and the herd's
        // own follow test are both about an animal getting somewhere at a
        // walk in the time a test gives it.
        let speed = animal.velocity.0.hypot(animal.velocity.2);
        // Read off the nose before this tick's turn, which is made below
        // once the speed it is asking for is settled (`turn`).
        if running_mind(animal.mind) && speed > STANDING_STILL {
            let heading = animal.velocity.2.atan2(animal.velocity.0);
            let off = (animal.yaw - heading).rem_euclid(std::f32::consts::TAU);
            let off = off.min(std::f32::consts::TAU - off);
            wanted *= 1.0 - TURN_COST * (off / std::f32::consts::FRAC_PI_2).clamp(0.0, 1.0);
        }
    }

    // **A charge that has run through its mark is over.** The timer in
    // `CHARGE_SECONDS` is the upper bound -- a mark off a cliff or in a
    // lake is one the animal never reaches -- but the mark itself is
    // the end of the run: three blocks past where you stood, and then
    // it digs its hooves in and comes round. This has to be here, and
    // not left to the timer, *because* of the turn cap above. Uncapped,
    // an animal past its mark turned back toward it and ended the burst
    // circling the spot; capped, it kept straight on for whatever was
    // left of the timer -- a boar provoked at three blocks ran seven
    // past you, and a pack's second pass carried both wolves out of
    // their own provoking range, where they stood and watched a player
    // who had not moved. Judged by whether the mark is behind the nose,
    // and only while committed: during the wind-up the mark is often
    // behind an animal that has not yet turned to face it.
    //
    // The velocity is cut rather than zeroed. Zero is the "cursor" a
    // charge was rebuilt not to be; two fifths reads as an animal
    // braking, and stops it about a block on -- which keeps a wolf's
    // overshoot inside the range it re-engages from.
    if committed {
        if let Some((tx, tz)) = animal.charge_at {
            let (dx, dz) = (tx - animal.at().0, tz - animal.at().2);
            let (sin, cos) = animal.yaw.sin_cos();
            if dx * cos + dz * sin < 0.0 {
                animal.mind = Mind::Recover;
                animal.charge_at = None;
                animal.next_thought = RECOVER_SECONDS.0;
                animal.velocity.0 *= 0.4;
                animal.velocity.2 *= 0.4;
                wanted = 0.0;
            }
        }
    }

    // **A charge winds up.** Until it is roughly facing where it is
    // going, a charging animal turns on the spot instead of running.
    //
    // Without this it accelerates while it is still coming round, which
    // is a car and not a boar: it curves past its target sideways,
    // arrives with its flank forward, and -- because a boar gores with
    // the end that has tusks on it -- cannot land the blow the whole
    // charge was for. It also gives the player the half second of
    // warning that makes a charge fair rather than merely fast.
    if animal.mind == Mind::Charge {
        let off = (animal.wants_yaw - animal.yaw).abs();
        let off = off.min(std::f32::consts::TAU - off);
        if off > CHARGE_AIM {
            wanted = 0.0;
        }
    }

    // **And now it turns** -- after everything above has settled how fast it
    // means to go, because how fast it can come round depends on it: see
    // `turn`, and the comparison at `GROUND_TURN_ACCEL`.
    let heft = if animal.species.flies() { 1.0 } else { agility };
    if airborne_bird {
        // Banked above.
    } else if winding || animal.species.sidles() {
        // **A bird opening its wings to go turns to where it is going**,
        // on the spot: a flush leaves away from the fright, not wherever the
        // bird was facing while it pecked. Without it a grouse facing the
        // player who flushed it went up toward them and spent its first
        // second in the air banking round -- inside their reach.
        //
        // **...and a sidler has no front to bring round** (`nimbleness` says
        // why a crab is exempt from a body's width): it keeps the plain turn,
        // and the turn it carries into the air or the water is none.
        animal.turn_rate = 0.0;
        let most = if winding { most.max(WINDING_TURN) } else { most };
        animal.yaw = turn_towards(animal.yaw, animal.wants_yaw, most * dt);
    } else {
        // Not a committed charge: it does not mean to turn, and its mark is
        // where it goes whatever the nose says (`CHARGE_TURN_RATE`).
        if !committed {
            wanted = brake_for_turn(animal, wanted, running_mind(animal.mind));
        }
        turn(animal, Turn { most, quickness: agility * urgency, grip: GROUND_GRIP * agility, wanted, heft, committed }, dt);
    }

    let (sin, cos) = animal.yaw.sin_cos();
    let (want_x, want_z) = (cos * wanted, sin * wanted);
    let wanted_speed = wanted;
    // Only while there is ground under them, so nothing steers in
    // mid-air.
    // **A gull grips the air only while it is flying somewhere.** In the
    // last block of a landing it has nowhere to be, and at `GLIDE_GRIP` it
    // braked to a standstill in a third of a second and came down with its
    // wings folded -- the client opens them on horizontal speed
    // (`animal_model::AIRBORNE_SPEED`). At `AIR_CONTROL` it carries on across
    // on what it had, and the wings stay open until its feet are down.
    let flying_somewhere = matches!(animal.mind, Mind::Flee | Mind::Homing | Mind::Soar);
    let grip = if animal.on_ground {
        1.0
    } else if animal.species.soars() && flying_somewhere {
        GLIDE_GRIP
    } else {
        AIR_CONTROL
    };
    // **A bear does not start like a hare.** One acceleration for every
    // species meant the heaviest animal in the world reaching its run in the
    // same third of a second a hare does, and stopping in it: what a player
    // saw was a heavy animal that moved like a light one, and a charge with
    // no weight behind it. The same number that decides how fast a body comes
    // round decides how fast it gets going, because both are one fact about
    // how much of it there is to move -- and it gives the stopping distance
    // for nothing, since the approach to a wanted speed of zero is the same
    // exponential run backwards.
    //
    // **Four legs only.** A bird's thrust is its wings, and they have their
    // own numbers already (`WING_ACCEL` in the air, `TAKE_OFF_ACCEL` off the
    // ground) which were tuned against this constant as it stood; a gull is
    // narrow, so `nimbleness` reads it as light and nearly doubled the punch
    // of a take-off run, which put the bird into the air on a different arc
    // and out of the reach of everything that was measured against the old
    // one. Width is a fact about a body that walks.
    let rate = (ACCELERATION * heft * grip * dt).min(1.0);
    if airborne_bird {
        // Left for the wings: see the flight below, which knows how high it is.
    } else if winding {
        // Standing while the wings open: see `WINGS_OPEN_SECONDS`.
        animal.velocity.0 -= animal.velocity.0 * rate;
        animal.velocity.2 -= animal.velocity.2 * rate;
    } else if animal.species.flies() {
        // **A take-off is a run and a lift, not a launch.** On its feet a
        // bird accelerates as anything does, but never faster than
        // `TAKE_OFF_ACCEL`: the exponential grip reached a grouse's full
        // speed in a fifth of a second from a standstill, which is the
        // punch of a drone's throttle.
        let most = TAKE_OFF_ACCEL * dt;
        let (dx, dz) = ((want_x - animal.velocity.0) * rate, (want_z - animal.velocity.2) * rate);
        let length = dx.hypot(dz);
        let scale = if length > most { most / length } else { 1.0 };
        animal.velocity.0 += dx * scale;
        animal.velocity.2 += dz * scale;
    } else {
        animal.velocity.0 += (want_x - animal.velocity.0) * rate;
        animal.velocity.2 += (want_z - animal.velocity.2) * rate;
    }

    // **An animal that has decided to stand still stands still.**
    //
    // The decay above is exponential, so it never actually reaches zero:
    // an idling deer drifts at a hundredth of a block a second for ever,
    // which is invisible on its own and is exactly what made the legs
    // fidget -- the client swings them from distance covered, and an
    // animal that never stops covering distance never stops walking.
    if wanted == 0.0 && !airborne_bird {
        let creep = animal.velocity.0 * animal.velocity.0 + animal.velocity.2 * animal.velocity.2;
        if creep < STANDING_STILL * STANDING_STILL {
            animal.velocity.0 = 0.0;
            animal.velocity.2 = 0.0;
        }
    }

    // Water holds an animal up rather than swallowing it. None of the
    // three swims, and none of them should sink to the bed of a lake and
    // pace about down there either -- so a body in water floats, slowly,
    // until it is at the surface and can walk out.
    // **A bird in the air.** The one animal in this world that leaves
    // the ground, and it leaves it for exactly as long as it has a
    // reason to be up: `Mind::Flee` -- something frightened it -- or
    // `Mind::Homing`, which is the same altitude with a destination
    // instead of a fright (see `homing`). Both come down on the timers
    // every other animal already uses; nothing here hovers.
    //
    // Two states rather than one is the whole of what turned a bird from
    // a thing that jumps when poked into a thing that lives somewhere.
    //
    // Written as a *target altitude* rather than a jump and a glide:
    // what a flushed grouse does is get three or four blocks up, hold
    // it, and go -- and an altitude the flier is pulled toward gives
    // that in one line, without a second physics mode to keep in step
    // with the walking one. Everything else about it -- the collision,
    // the turning, the speed -- is the same code every animal uses.
    // **A bird on its feet is not half way through a glide.** The cycle
    // clock is reset while it is standing, so the next take-off begins at
    // the bottom of a climb rather than wherever the last flight left off --
    // a gull that leapt off the sand already sinking is a gull that falls
    // back onto it. See `Animal::air_phase`.
    if animal.on_ground {
        animal.air_phase = 0.0;
    }
    let ground_below = animal.species.flies().then(|| {
        // The ground under it and, while it is travelling, the ground it is
        // about to be over: see `flight_floor` for the canopy this stops it
        // flying into.
        //
        // **A column it cannot read is not a reason to fall.** This used to
        // answer "where it is", which made a bird with no reason to be up
        // exactly at ground level -- not flying -- and handed it to gravity:
        // twenty-two blocks a second squared from the height of a crown,
        // whenever the ground under it was out of the scan's reach or not
        // loaded. A cruise under where it is holds a flight level and lets a
        // bird with nowhere to be glide down.
        let cruise = if animal.species.soars() { SOAR_HEIGHT } else { FLIGHT_HEIGHT };
        flight_floor(world, animal).unwrap_or((animal.at().1 - cruise, 0.0))
    });
    // Airborne while it is frightened, and **still flying while it comes
    // down**: the target drops to the ground when the fright passes and
    // the bird descends under the same spring. Switching gravity back on
    // instead was the first shape and it killed the bird -- three and a
    // half blocks of fall on three points of health -- which is a bird
    // that dies of having been startled.
    let aloft = matches!(animal.mind, Mind::Flee | Mind::Homing | Mind::Soar) && !winding;
    // **A bird on the water is swimming, not landing.** Over a pond the
    // floor is the pond's bed, and a duck sitting on the surface is well
    // above it -- so without this the landing spring pulled every duck down
    // through the water to the mud and drowned it there. On the water and not
    // taking off, the buoyancy below has it (`Species::takes_to_water`).
    let flying = ground_below.is_some_and(|(ground, _)| aloft || (animal.at().1 > ground + 0.2 && !wading));
    if let (true, Some((ground, slope))) = (flying, ground_below) {
        // A journey is flown over the higher of what is under the bird
        // and what it is going to land on -- see `Animal::flight_ceiling`
        // for the bird that arrived under its own tree every time. A
        // fright has no destination and simply clears what is below it.
        let floor = if animal.mind == Mind::Homing {
            ground.max(animal.flight_ceiling)
        } else {
            ground
        };
        let cruise = if animal.species.soars() { SOAR_HEIGHT } else { FLIGHT_HEIGHT };
        let diving = aloft && animal.dive_for > 0.0;
        // **The glide path.** A homing bird holds less height the less way
        // it has left, reaching what it lands on as it reaches the spot --
        // see `GLIDE_SLOPE`. Anything else aloft cruises.
        let glide = match (animal.mind, animal.bound_for) {
            (Mind::Homing, Some((tx, tz))) => {
                let left = (tx - animal.at().0).hypot(tz - animal.at().2);
                (left - HOME_REACH).max(0.0) * GLIDE_SLOPE
            }
            _ => f32::INFINITY,
        };
        // **The climb and the glide, and what the hill gives.** See
        // `AIR_CYCLE`: the height a bird holds breathes about its cruise, so
        // it is always either going up or coming down, and it is handed the
        // rise in the ground ahead for nothing. The clock runs only while it
        // is up here, which is what makes a take-off the start of a climb.
        //
        // The cycle is kept off a bird that is coming in to land -- `glide`
        // is finite only then -- because a landing approach that bobbed
        // would be a bird that could not find the branch.
        animal.air_phase = (animal.air_phase + dt).rem_euclid(AIR_CYCLE);
        let ride = SLOPE_LIFT * slope
            + if glide.is_finite() {
                0.0
            } else {
                CYCLE_LIFT * (animal.air_phase / AIR_CYCLE * std::f32::consts::TAU).sin()
            };
        let (wanted, landing_on) = if diving {
            (floor + DIVE_SKIM, floor)
        } else if aloft {
            (floor + cruise.min(glide) + ride, floor)
        } else {
            (ground, ground)
        };
        // A spring toward the height, clamped: fast enough to clear a
        // fence in the first second, slow enough that a bird does not
        // shoot into the sky like a thrown block. A dive is let fall faster.
        //
        // **Up and down are clamped apart.** Up: a fright at `FLIGHT_SPEED`,
        // anything calmer at `CALM_CLIMB`. Down: never steeper than the bird
        // is flying across (`STEEPEST_GLIDE`), and through the last block at
        // `LANDING_SINK` -- one limit for both ways was the gull that fell
        // nine blocks onto the sand. See the section above `GLIDE_SLOPE`.
        let height = animal.at().1 - landing_on;
        // **A flush**: frightened, low, and going up. See `FLUSH_CLIMB`.
        let bursting = animal.mind == Mind::Flee && aloft && !diving && height < FLUSH_HEIGHT && animal.velocity.1 >= 0.0;
        // **The wings, along the nose.** In the air a bird goes where it
        // points and changes speed by flapping, at `WING_ACCEL`: no sideways
        // slide, no stop in mid-air. Above the flare it never drops under
        // its stall (`min_airspeed`) -- a bird that has lost its reason to be up glides
        // down on a line rather than being lowered on a string -- and
        // through the flare it bleeds off toward whatever its mind wants,
        // which on a landing is nothing.
        if airborne_bird {
            let speed = animal.velocity.0.hypot(animal.velocity.2);
            // **Height is speed, and it is traded both ways**: see
            // `SPEED_PER_SINK`. A sinking bird is going faster than its mind
            // asked for and a climbing one slower, which is why the same
            // bird crossing the same bay is never at the same speed twice.
            // Not through the flare, where what the wings are doing is
            // stopping.
            let traded = -animal.velocity.1 * SPEED_PER_SINK;
            // ...and a bird that has arrived -- out of its flight within
            // `ARRIVAL_HEIGHT` of what it came down on -- is landing: it is let
            // slow as it settles, as it is through the flare, or a gull put
            // down on a cliff top three blocks wide sailed off the far edge of
            // it at its stall.
            let landing = !aloft && height <= ARRIVAL_HEIGHT;
            let target = if height > FLARE_HEIGHT && !landing {
                (wanted_speed + traded).max(min_airspeed(animal.species))
            } else {
                wanted_speed
            };
            // A flush gains its speed as hard as the take-off run would have
            // (`TAKE_OFF_ACCEL`): the burst is across as well as up.
            let gain = if bursting { TAKE_OFF_ACCEL } else { WING_ACCEL };
            let speed = (speed + (target - speed).clamp(-WING_ACCEL * dt, gain * dt)).max(0.0);
            let (sin, cos) = animal.yaw.sin_cos();
            // Toward that, by no more than a wing and a bank can pull in a
            // tick: a bird that left the ground running one way and pointing
            // another swings onto its heading rather than snapping onto it.
            let (dx, dz) = (cos * speed - animal.velocity.0, sin * speed - animal.velocity.2);
            let length = dx.hypot(dz);
            let most = (gain + AIR_TURN_ACCEL) * dt;
            let scale = if length > most { most / length } else { 1.0 };
            animal.velocity.0 += dx * scale;
            animal.velocity.2 += dz * scale;
        }
        let across = animal.velocity.0.hypot(animal.velocity.2);
        let (rise, sink) = if diving {
            (DIVE_SPEED, DIVE_SPEED)
        } else {
            let rise = if animal.mind == Mind::Flee { FLIGHT_SPEED } else { CALM_CLIMB };
            // **Lift comes from going.** A wing climbs in proportion to the
            // air going over it; a bird that rose at seven blocks a second
            // from a standstill went straight up like a lift.
            // ...and the air going up a hillside is a climb the wings do not
            // have to pay for, which is what tops a ridge with room. See
            // `SLOPE_CLIMB`. Held under `FLIGHT_SPEED`, which is the fastest
            // anything in this world goes up.
            let base = if bursting { FLUSH_CLIMB } else { CLIMB_BASE };
            let rise = (rise.min(base + across * CLIMB_PER_SPEED) + slope * SLOPE_CLIMB).min(FLIGHT_SPEED);
            let sink = if height < FLARE_HEIGHT {
                LANDING_SINK
            } else if !aloft && height > ARRIVAL_HEIGHT {
                // Letting itself down with nowhere to be: a glide, not a
                // dive. See `LET_DOWN_SLOPE`. Not once it has arrived over
                // what it lands on, which is a touch-down (below).
                (across * LET_DOWN_SLOPE).clamp(LANDING_SINK, FLIGHT_SPEED)
            } else {
                // Never steeper than it flies across, and never faster than it
                // could still slow to a touch-down by the flare: a stopping
                // distance, at seven tenths of what the wings can take off, so
                // the last block is `LANDING_SINK` without a jolt.
                let stopping = (LANDING_SINK * LANDING_SINK + 2.0 * LIFT_ACCEL * 0.7 * (height - FLARE_HEIGHT)).sqrt();
                (across * STEEPEST_GLIDE).clamp(LANDING_SINK, FLIGHT_SPEED).min(stopping)
            };
            (rise, sink)
        };
        let target = ((wanted - animal.at().1) * FLIGHT_CLIMB).clamp(-sink, rise);
        // **And the climb and the sink change at a rate a body can.** The
        // spring used to *be* the vertical speed, so a bird went from
        // climbing at seven to sinking at seven between one tick and the
        // next. A plunge is allowed its own, much harder, pull.
        let pull = if diving {
            DIVE_ACCEL
        } else if bursting {
            FLUSH_ACCEL
        } else {
            LIFT_ACCEL
        } * dt;
        animal.velocity.1 += (target - animal.velocity.1).clamp(-pull, pull);
        // ...except that nothing may keep sinking faster than the flare allows
        // once it is in it: a limit it is already past is a limit it obeys now.
        if !diving && height < FLARE_HEIGHT {
            animal.velocity.1 = animal.velocity.1.max(-LANDING_SINK);
        }
    } else if animal.species.flies() && !animal.on_ground && !wading {
        // **The last fifth of a block, or a step down, under its wings.** A
        // bird below the spring's reach but not yet standing used to be
        // handed to gravity, and for the ticks until its feet met something
        // it fell -- which on a ledge or the lip of a roof was a bird dropping
        // like a stone off the edge it had been standing on.
        let pull = LIFT_ACCEL * dt;
        animal.velocity.1 += (-LANDING_SINK - animal.velocity.1).clamp(-pull, pull);
    } else if wading && animal.under_for > 0.0 {
        // **Under**: a diving beaver or frog is held down rather than floated
        // up (`woods::plunge`), and comes up when the dive is over.
        animal.velocity.1 = (animal.velocity.1 - BUOYANCY * dt).max(-SWIM_RISE);
    } else if wading {
        // **Toward the float line, not up until out**: see `FLOAT_GAIN` for
        // the bounce this was. A column whose top is out of the scan's reach
        // is a body deep under, and deep under is the full rise.
        let half = animal.species.height() * 0.5;
        let middle = animal.at().1 + half;
        // ...never so low that its head is under -- a body shorter than twice
        // `FLOAT_HEAD`, a snake, rides higher -- and inside the cell the line
        // is in whatever else: a middle over the top of it is not wading
        // (`in_liquid`), falls back in, and that is the bounce again.
        let rest = |line: f32| (line + (FLOAT_HEAD - half).max(0.0)).min(line.ceil() - 0.02);
        let rise = float_line(world, animal.position, animal.species)
            .map_or(SWIM_RISE, |line| ((rest(line) - middle) * FLOAT_GAIN).clamp(-SWIM_RISE, SWIM_RISE));
        let pull = BUOYANCY * dt;
        animal.velocity.1 += (rise - animal.velocity.1).clamp(-pull, pull);
    } else if let Some(up) = climbing(animal, world) {
        // **A monkey holding on to a tree.** See `climbing` for the whole
        // of it; what happens here is only that the timber replaces gravity
        // while a hand is on it, which is what a climb is.
        animal.velocity.1 = up;
        // **...and on the way up the hands keep the body at the wood.** An
        // oak's log stopped a fleeing monkey by being solid, so its climb
        // never needed this; a palm's trunk is a pole a body runs past
        // (`types::is_branch`), and the monkey that took hold of one ran on
        // through it, let go a third of a block up and stood in the sand
        // (`a_frightened_monkey_goes_up_a_palm_as_it_goes_up_any_trunk`).
        // Coming down it walks off as it likes.
        // Drawn over to the trunk it has hold of, a palm's that leans away
        // included (`hold`), at no more than a scramble.
        if up > 0.0 {
            let (x, _, z) = animal.at();
            let (toward_x, toward_z) = hold(animal, world).map_or((0.0, 0.0), |(cx, cz)| {
                (cx as f32 + 0.5 - x, cz as f32 + 0.5 - z)
            });
            let pull = (toward_x.hypot(toward_z) * TRUNK_DRAW).min(TRUNK_CLIMB_SPEED);
            let length = toward_x.hypot(toward_z).max(1e-3);
            animal.velocity.0 = toward_x / length * pull;
            animal.velocity.2 = toward_z / length * pull;
        }
    } else {
        animal.velocity.1 = (animal.velocity.1 + GRAVITY * dt).max(TERMINAL_VELOCITY);
    }

    let step = (
        animal.velocity.0 * dt,
        animal.velocity.1 * dt,
        animal.velocity.2 * dt,
    );

    // **Read before the vertical move, and used by everything below.**
    //
    // The vertical move clears `on_ground` the instant the animal leaves
    // the floor, and a scramble up a step leaves the floor by
    // definition -- so a climb gated on the *current* flag made its own
    // second tick impossible. The animal rose a fifth of a block, fell
    // back, and did it again for as long as anybody watched.
    //
    // That is a deer penned in by a kerb, and it is why the world read
    // as a set of corridors. The client's own physics has had this
    // exactly right since step-up was added to it -- see
    // `physics::Player::update` and its `was_grounded` -- and this is
    // the same fix on the other side of the wire.
    let was_on_ground = animal.on_ground;

    // Vertical first, so an animal that has just walked off a ledge is
    // falling rather than hovering into the next horizontal test.
    let try_y = (
        animal.position.0,
        animal.position.1 + f64::from(step.1),
        animal.position.2,
    );
    if fits(world, try_y, animal.frame()) {
        animal.position = try_y;
        animal.on_ground = false;
    } else {
        if animal.velocity.1 < 0.0 {
            animal.on_ground = true;
            // Settle exactly on top of whatever stopped it, rather than
            // a fraction of a block inside it -- a herd that sinks into
            // the ground over a few minutes is what happens without
            // this.
            //
            // **This used to be `animal.at().1.floor()`, which is
            // the right answer only when the thing that stopped the fall
            // fills its whole cell.** A full block's top always sits on
            // a whole number, so flooring the pre-collision height and
            // the true landing height agree by coincidence. A campfire's
            // top does not -- it is a quarter of a block up -- and
            // flooring drove the animal's feet straight through it into
            // the block itself. Once embedded, the climb in `walk` (which
            // rises *in place* to clear whatever is ahead) had nothing
            // open to rise into, because the cell it was standing in was
            // now the obstruction: every further step failed the same
            // `fits` check landing had just failed, and the animal stood
            // there, shoved to a dead stop, for good. See
            // `resting_height` and
            // `an_animal_can_walk_over_a_campfire_the_way_a_player_can`.
            animal.position.1 = resting_height(world, animal.position, try_y.1, animal.frame());
        }
        animal.velocity.1 = 0.0;
    }

    // **A fall is judged the instant the ground catches it**, the same
    // moment `Vitals::on_transform` judges a player's landing.
    // `fall_peak_y` is that function's `fall_peak_y` again: the highest
    // point reached since the animal was last standing on something,
    // `None` while it still is. Landing turns the gap between that peak
    // and where it came down into a distance, and asks
    // `survival::fall_damage` -- the player's own formula, not a second
    // copy of it -- the same question a player's landing does. Zero
    // kilograms throughout: nothing here carries a pack.
    let mut fall_damage = 0.0f32;
    if flying {
        // **A bird coming down under its own wings is not falling.**
        //
        // The descent from `FLIGHT_HEIGHT` is a spring, not gravity --
        // it is capped at `FLIGHT_SPEED` and it is the animal's own
        // decision -- but the bookkeeping below could not tell the two
        // apart: it measured the drop from the highest point since the
        // feet last touched anything and charged the player's own fall
        // formula for it. Three and a half blocks is on the edge of what
        // that formula forgives, so a bird that had merely been
        // *startled* landed hurt, and one that had flown over a wood --
        // which is a longer way down the other side -- landed at half
        // health and died of the third fright of its life. Nobody would
        // read that as a fall; they would read it as birds dying for no
        // reason.
        //
        // Cleared rather than skipped, so the tick the bird actually
        // touches down has no peak on record and is a landing rather
        // than an arrival.
        animal.fall_peak_y = None;
    } else if !animal.on_ground {
        animal.fall_peak_y = Some(match animal.fall_peak_y {
            Some(peak) => peak.max(animal.at().1),
            None => animal.at().1,
        });
    } else if let Some(peak) = animal.fall_peak_y.take() {
        // How deep the water under it is, on the player's terms
        // (`survival::water_cushion`): an animal is not saved by a puddle.
        let depth = if in_liquid(world, animal.position, animal.species) {
            let (x, y, z) = (animal.position.0.floor() as i32, animal.position.1.floor() as i32, animal.position.2.floor() as i32);
            (0..crate::logic::survival::DEEP_ENOUGH_TO_DIVE_INTO as i32)
                .take_while(|&dy| world.block(x, y - dy, z).is_some_and(primitive_shared::types::is_liquid))
                .count()
                .max(1) as u32
        } else {
            0
        };
        fall_damage = crate::logic::survival::fall_damage(peak - animal.at().1, depth, 0.0);
    }

    if animal.velocity.0 == 0.0 && animal.velocity.2 == 0.0 {
        return fall_damage;
    }

    // **The head is not walked into a wall.** The collider is a square
    // footprint about the middle (`Frame`), and a deer or a horse is twice
    // as long as it is wide: walked up to a wall it stopped with its middle a
    // hand off the stone and its head and neck buried in it, and stood there
    // pushing -- "звери суют голову в блоки". So the head's own column is
    // asked too, a head's width at the nose (`nose_in_a_wall`), and a body
    // whose head would go into a wall is turned the way it can go before it
    // gets there. Not a charge: a boar that has committed meets the wall with
    // its tusks, and that is the end of the charge (below).
    let walking_on = animal.velocity.0 * animal.yaw.cos() + animal.velocity.2 * animal.yaw.sin() > 0.0;
    if walking_on && animal.mind != Mind::Charge && !airborne_bird && nose_in_a_wall(world, animal) {
        steer_around(animal, world);
        return fall_damage;
    }

    // **A step is met at its height, not stopped at and then climbed.** The
    // climb below rises in place once the body is against the riser, so a
    // walk up a hillside was a walk, a halt, a lift and a walk again at every
    // block -- the stutter the owner saw as animals tripping ("запинаются").
    // Seen coming, the same climb starts while the body is still a climb's
    // worth of ground short of the step (`CLIMB_SECONDS`), so the rise and
    // the stride overlap and the riser is reached at its top. The pace of the
    // rise is the scramble's own, so a climb still takes several ticks.
    if was_on_ground && !wading && !airborne_bird {
        let speed = animal.velocity.0.hypot(animal.velocity.2);
        if speed > STANDING_STILL {
            let by = f64::from(speed * CLIMB_SECONDS + 0.05);
            let (ux, uz) = (f64::from(animal.velocity.0 / speed), f64::from(animal.velocity.2 / speed));
            let ahead = (animal.position.0 + ux * by, animal.position.1, animal.position.2 + uz * by);
            let a_step = !fits(world, ahead, animal.frame())
                && fits(world, (ahead.0, ahead.1 + f64::from(STEP_HEIGHT), ahead.2), animal.frame());
            let rise = f64::from((CLIMB_SPEED * dt).min(STEP_HEIGHT));
            let up = (animal.position.0, animal.position.1 + rise, animal.position.2);
            if a_step && fits(world, up, animal.frame()) {
                animal.position = up;
                animal.velocity.1 = animal.velocity.1.max(0.0);
                animal.on_ground = true;
            }
        }
    }

    // **A charging animal commits; everything else looks where it is
    // putting its feet.** A boar that runs off a cliff after you is
    // characterful, and is also the player's doing; a deer that grazes
    // its way over one is a deer nobody put there.
    //
    // A *chase* is careful, which is the one place the two hunting states
    // differ besides steering: a wolf that ran off every ledge its dinner
    // jumped down would be a wolf that dies of the ecosystem.
    // Same flag, same reason: an animal a fifth of the way up a step is
    // not airborne in any sense a cliff check cares about, and treating
    // it as such is how a scrambling deer stops minding the drop behind
    // it.
    //
    // A bird setting off on a flight is exempt too, and for a plainer
    // reason: it is about to be three blocks up. The first tick of a
    // take-off is still on the ground, so without this a bird whose nest
    // is across a pond stops at the water's edge and never leaves.
    let careful = was_on_ground && !matches!(animal.mind, Mind::Charge | Mind::Homing | Mind::Soar);

    for (dx, dz) in [(step.0, 0.0), (0.0, step.2)] {
        if dx == 0.0 && dz == 0.0 {
            continue;
        }
        let want = (
            animal.position.0 + f64::from(dx),
            animal.position.1,
            animal.position.2 + f64::from(dz),
        );
        if fits(world, want, animal.frame()) {
            // **It does not walk into the water.**
            //
            // Nothing here swims, and an animal that strolls into a lake
            // is an animal that floats out into the middle of it and
            // paddles about where no player can reach it. So water is
            // treated the way a cliff is: something to stop at.
            //
            // A charging boar goes in anyway, for the same reason it
            // goes off a cliff -- it has committed, and what happens
            // next is the player's doing.
            if careful && !wading && !animal.species.takes_to_water() && enters_liquid(world, want) {
                steer_around(animal, world);
                continue;
            }
            if careful && drop_below(world, want) > SAFE_STEP_DOWN {
                // A ledge: turn along it rather than stand on the lip of
                // it. `steer_around` keeps the heading when there is
                // nothing better, so an animal cornered against a cliff
                // still stops -- what it will not do any more is stand
                // there twitching at the drop for as long as it takes to
                // have another idea.
                steer_around(animal, world);
                continue;
            }
            animal.position = want;
            continue;
        }
        // Blocked. Climb, which is what makes terrain walkable: the
        // world is full of single-block benches, and anything that has
        // to path around them spends its life walking into walls.
        //
        // A little at a time, and *without* the horizontal move: the
        // animal rises where it stands until the way ahead is clear and
        // then walks on, which is a scramble. Taking the whole block in
        // one tick -- which is what this did -- is a teleport, and it is
        // the thing that makes an animal look like it is skipping over
        // the ground rather than walking on it.
        // **Or wading, which is the other kind of not being in mid-air.**
        //
        // The `was_on_ground` gate is there to stop an animal climbing
        // the air while it falls, and an animal in water is not falling:
        // buoyancy is holding it at the surface. Without this clause the
        // bank of any pond whose water sits below the ground beside it
        // was a two-block wall to anything floating in it -- the animal
        // pressed against it, failed `fits`, failed the climb for want
        // of a flag, and was steered along the shore instead of up it.
        // That is the second half of getting out of the water, and the
        // first half (`shore_heading`, in `think`) is worth nothing
        // without it: an animal that knows exactly where the bank is and
        // cannot climb it is a worse sight than one that never knew.
        let stepped = (want.0, want.1 + f64::from(STEP_HEIGHT), want.2);
        if (was_on_ground || wading) && fits(world, stepped, animal.frame()) {
            let rise = (CLIMB_SPEED * dt).min(STEP_HEIGHT);
            let climbing = (animal.position.0, animal.position.1 + f64::from(rise), animal.position.2);
            if fits(world, climbing, animal.frame()) {
                animal.position = climbing;
                animal.velocity.1 = animal.velocity.1.max(0.0);
                // **Still on the ground.** An animal scrambling up a
                // step is in contact with the step -- it is not falling
                // and it is not jumping. Saying so is what lets the
                // climb carry on to the next tick, and it is also the
                // truth about what the animal is doing.
                animal.on_ground = true;
                continue;
            }
        }
        // Ran into something. A charge that hits a wall is over -- the
        // recovery is the animal shaking its head, and without it a boar
        // grinds against the rock behind you for as long as you stand
        // there.
        if animal.mind == Mind::Charge {
            animal.velocity.0 = 0.0;
            animal.velocity.2 = 0.0;
            animal.mind = Mind::Recover;
            animal.charge_at = None;
            animal.next_thought = RECOVER_SECONDS.0;
        } else {
            steer_around(animal, world);
        }
    }
    fall_damage
}

/// Is this a mind that runs? The one list `walk`'s turn and brake read, so
/// a state added to one cannot be missing from the other.
fn running_mind(mind: Mind) -> bool {
    matches!(mind, Mind::Flee | Mind::Chase | Mind::Charge)
}

/// What a body on its feet brings to this tick's turn. See `turn`.
struct Turn {
    /// The fastest it may come round, standing: `TURN_RATE` and the
    /// animal's own quickness, or `CHARGE_TURN_RATE` for a committed charge.
    most: f32,
    /// `nimbleness` and urgency: how fast it gathers and sheds the turn.
    quickness: f32,
    /// `GROUND_GRIP`, for this body.
    grip: f32,
    /// The speed it is asking for this tick, after every brake.
    wanted: f32,
    /// How fast it closes on `wanted` (`ACCELERATION`'s multiplier).
    heft: f32,
    /// A committed charge's cap is a wall, not a slope: see `CHARGE_TURN_RATE`.
    committed: bool,
}

/// How much of `wanted` an animal keeps while it is pointing well off
/// where it wants to go. See `BRAKE_FROM`.
///
/// **On the turn it has still to make**, not on the one it is making: the
/// brake comes first and the turn after, which is the order a body does it
/// in -- a deer checks, then swings. Billed on the rate instead, it slowed
/// only once the body was already coming round, and the corner was taken
/// at speed and then crawled out of.
fn brake_for_turn(animal: &Animal, wanted: f32, running: bool) -> f32 {
    let off = turn_left(animal).abs();
    let share = ((off - BRAKE_FROM) / (BRAKE_FULL - BRAKE_FROM)).clamp(0.0, 1.0);
    let floor = if running { RUN_BRAKE_FLOOR } else { 0.0 };
    wanted * (1.0 - (1.0 - floor) * share)
}

/// The signed turn from where it faces to where it wants to, the short way.
pub(super) fn turn_left(animal: &Animal) -> f32 {
    use std::f32::consts::{PI, TAU};
    let delta = (animal.wants_yaw - animal.yaw).rem_euclid(TAU);
    if delta > PI {
        delta - TAU
    } else {
        delta
    }
}

/// Brings a body on its feet round toward `wants_yaw`, for one tick. See
/// `GROUND_TURN_ACCEL` for what this replaced and why.
///
/// **The fastest it may turn is the least of three:** `most` standing; what
/// its grip leaves over from braking, over its speed (a friction circle --
/// the feet push one way at a time, and a body slowing hard has nothing to
/// turn with); and the rate from which it can still stop on the heading at
/// `GROUND_TURN_ACCEL`, which is what makes it ease off onto the heading
/// rather than halt there. Its actual rate follows that at no more than the
/// same acceleration either way.
///
/// **Only braking is charged against the grip**, not getting going. The
/// allowance is deliberate: a deer that bolts has to swing away and run in
/// one movement, and it does -- a start billed like a stop held every
/// frightened animal turning on the spot while the thing that frightened it
/// walked up. Braking is where the arc was.
fn turn(animal: &mut Animal, t: Turn, dt: f32) {
    let speed = animal.velocity.0.hypot(animal.velocity.2);
    let braking = (speed - t.wanted).max(0.0) * ACCELERATION * t.heft;
    let left = (t.grip * t.grip - braking * braking).max(0.0).sqrt();
    let cap = if speed > 1e-3 { t.most.min(left / speed) } else { t.most };
    let accel = GROUND_TURN_ACCEL * t.quickness;
    let delta = turn_left(animal);
    // The profile that stops on the heading: the fastest rate `v` from
    // which this tick's turn and a stop at `accel` after it still fit in
    // what is left, `v dt + v^2 / 2a <= delta`. The continuous form,
    // `sqrt(2 a delta)`, forgets the tick it is spent in and arrived a
    // twentieth of a second late every time -- an overshoot and a swing
    // back, which is a weathervane.
    let step = accel * dt;
    let stoppable = (step * step + 2.0 * accel * delta.abs()).sqrt() - step;
    let desired = delta.signum() * cap.min(stoppable);
    animal.turn_rate += (desired - animal.turn_rate).clamp(-step, step);
    if t.committed {
        animal.turn_rate = animal.turn_rate.clamp(-t.most, t.most);
    }
    animal.yaw = (animal.yaw + animal.turn_rate * dt).rem_euclid(std::f32::consts::TAU);
    // **Arrived**: on the heading and turning slowly enough that stopping
    // is within one tick's change. Without it the last hundredth of a
    // radian is chased for ever at a rate too small to see and too large
    // to call nought, and the head-lead and the strike both read a body
    // that is still, by a hair, turning.
    if turn_left(animal).abs() < 0.01 && animal.turn_rate.abs() <= step {
        animal.yaw = animal.wants_yaw.rem_euclid(std::f32::consts::TAU);
        animal.turn_rate = 0.0;
    }
}

/// Whether the head of an animal walking on would go into a wall: a box a
/// head's width (half the body's) and the body's height, ending at the muzzle
/// (`half_extents`' reach along), clear neither where it is nor a step up.
///
/// **A step up is not a wall**, which is why the second question: a head over
/// a one-block bank is a head going up it, and the climb is what follows. Two
/// blocks, a fence, a trunk are walls. Asked of the head's own narrow box and
/// not the body's, so a body lined up on a gate a block wide still has the
/// head through it -- a body-wide box at the nose would turn every horse away
/// from every gate it did not meet dead centre.
///
/// **Leaves are not a wall to a head.** The body meets a bush as a branch
/// (`stand_height`), and that stays; but a deer puts its head into foliage to
/// browse and to hide, and one turned away from every hedge it walked up to
/// stopped short of cover it was running for -- it stood in the open and
/// was seen.
pub(super) fn nose_in_a_wall(world: &dyn BlockWorld, animal: &Animal) -> bool {
    nose_in_a_wall_at(world, animal, animal.yaw)
}

/// `nose_in_a_wall`, for the head turned to `yaw` rather than where it is:
/// the question a mind asks of a heading before it takes it.
pub(super) fn nose_in_a_wall_at(world: &dyn BlockWorld, animal: &Animal, yaw: f32) -> bool {
    let frame = animal.frame();
    let along = animal.species.half_extents().2 * animal.size();
    if along - frame.width * 0.5 < NOSE_SHORT {
        return false;
    }
    let (sin, cos) = yaw.sin_cos();
    let half = f64::from(frame.width * 0.25);
    // The head's box ends at the muzzle, where the model does.
    let reach = along - frame.width * 0.25;
    let (x, z) = (animal.position.0 + f64::from(cos * reach), animal.position.2 + f64::from(sin * reach));
    let blocked = |feet: f64| {
        let (y0, y1) = (feet.floor() as i32, (feet + f64::from(frame.height) - 1e-3).floor() as i32);
        for cx in (x - half).floor() as i32..=(x + half).floor() as i32 {
            for cz in (z - half).floor() as i32..=(z + half).floor() as i32 {
                for cy in y0..=y1 {
                    let Some(block) = world.block(cx, cy, cz) else {
                        return true;
                    };
                    if is_liquid(block) || primitive_shared::types::is_leafy(block) {
                        continue;
                    }
                    let top = f64::from(cy) + f64::from(stand_height(block));
                    if top > feet && f64::from(cy) < feet + f64::from(frame.height) && stand_height(block) > 0.0 {
                        return true;
                    }
                }
            }
        }
        false
    };
    blocked(animal.position.1) && blocked(animal.position.1 + f64::from(STEP_HEIGHT))
}

/// A number in 0..1 from an id and a salt.
///
/// What gives each animal its own pace and its own bend without touching
/// the decision stream -- see `Animal::pace`.
pub(super) fn spread(id: EntityId, salt: u64) -> f32 {
    let mut h = id.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ salt;
    h ^= h >> 29;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 32;
    (h % 10_000) as f32 / 10_000.0
}

/// An animal that has just walked into something gets to think about it
/// soon, rather than at whatever time it had already scheduled.
///
/// Only ever brings a thought *forward*. Pushing one back would let a
/// bumpy hillside postpone a deer's next decision indefinitely, one
/// scrape at a time.
pub(super) fn rethink(animal: &mut Animal) {
    animal.next_thought = animal.next_thought.min(BLOCKED_RETHINK);
}

/// An animal that has run into something turns to where it *can* go,
/// now, rather than standing there until its next thought.
///
/// **This is the difference between an animal and a thing that walks
/// into walls.** Stopping and rescheduling a thought was the whole of
/// the old answer: what a player saw was a deer with its nose against a
/// rock, twitching, for up to half a second at a time -- and then
/// choosing a heading at random, which is as likely to be into the rock
/// again. Now it looks for a way past before it has stopped: the same
/// `open_heading` a bolt uses, from where it is standing, so it slides
/// along the obstacle instead of pounding on it.
///
/// The heading it wants is kept if nothing better is found, so an animal
/// in a dead end still stops -- and being stopped is then a fact about
/// the terrain rather than about the code.
pub(super) fn steer_around(animal: &mut Animal, world: &dyn BlockWorld) {
    // A bird in the air that meets a trunk is turned, not stopped dead: a
    // flier that halted in mid-air against a branch and then accelerated off
    // at right angles was the other half of the drone.
    let airborne_bird = animal.species.flies() && !animal.on_ground;
    if !airborne_bird {
        animal.velocity.0 = 0.0;
        animal.velocity.2 = 0.0;
    }
    // **A bird goes over what stopped it, and picks its way round by the
    // air rather than by the ground.** Both halves are the same bug: a
    // flier steered with `open_heading` is steered by whether it could
    // *walk* three blocks along a heading, which over a crown says yes and
    // over a lake says no -- so a grouse blocked by leaves was turned into
    // the wood and a gull blocked by a rock was turned inland. See
    // `air_is_clear` and `BUMP_CLIMB`.
    if airborne_bird {
        animal.velocity.1 = animal.velocity.1.max(BUMP_CLIMB);
        let open = air_heading(world, animal, animal.wants_yaw);
        if open != animal.wants_yaw {
            animal.wants_yaw = open;
            animal.next_thought = animal.next_thought.min(BLOCKED_RETHINK * 0.25);
            return;
        }
        rethink(animal);
        return;
    }
    let open = open_heading(world, animal, animal.wants_yaw);
    if open != animal.wants_yaw {
        animal.wants_yaw = open;
        // Its next step is the new way, rather than a thought away.
        //
        // **...except in a flight, which keeps the way it was steered.** The
        // thought brought forward re-ran the bolt, and the bolt aims at what
        // it was running for -- often the very thing it had just been
        // steered off, the leaves of a thicket it cannot get into -- so the
        // two headings swapped every two ticks: a deer in the corner of a
        // leafy pen with its heading flicking a radian left and right, which
        // is the dart the owner saw. Under the eased turn (`turn`) a body
        // cannot follow a heading that flips that fast at all, and it spun
        // in the corner until it was out of sight. A flight steered along
        // the obstacle runs the rest of its burst along it, and is steered
        // again if that is blocked too.
        if animal.mind != Mind::Flee {
            animal.next_thought = animal.next_thought.min(BLOCKED_RETHINK * 0.25);
        }
        return;
    }
    rethink(animal);
}

/// How far the ground falls away from a cell an animal is about to step
/// into, in blocks.
///
/// Bounded, because "there is no bottom" and "it is twenty deep" are the
/// same answer to the only question being asked.
pub(super) fn drop_below(world: &dyn BlockWorld, at: (f64, f64, f64)) -> f32 {
    let (x, z) = (at.0.floor() as i32, at.2.floor() as i32);
    let foot = at.1.floor() as i32;
    for step in 1..=(SAFE_STEP_DOWN as i32 + 2) {
        let y = foot - step;
        if y < 0 {
            break;
        }
        match world.block(x, y, z) {
            // Unloaded ground reads as solid: an animal must not walk
            // off the edge of the world because the chunk beyond it has
            // not arrived yet.
            None => return 0.0,
            Some(block) if stand_height(block) > 0.0 => {
                return (step - 1) as f32;
            }
            Some(_) => {}
        }
    }
    SAFE_STEP_DOWN + 2.0
}

/// Would an animal standing here have its feet in water?
///
/// The *feet*, not the body: what this is asked about is a step it has
/// not taken yet, and the question is whether taking it puts the animal
/// in the water at all -- not whether it would be swimming.
pub(super) fn enters_liquid(world: &dyn BlockWorld, feet: (f64, f64, f64)) -> bool {
    world
        .block(
            feet.0.floor() as i32,
            feet.1.floor() as i32,
            feet.2.floor() as i32,
        )
        .is_some_and(primitive_shared::types::is_liquid)
}

/// Is this animal's body in water?
///
/// Its middle, which is the one sample that gives the answer a player
/// would give: a boar standing in a puddle is not swimming, and one with
/// its back under is.
pub(super) fn in_liquid(world: &dyn BlockWorld, feet: (f64, f64, f64), species: Species) -> bool {
    let middle = feet.1 + f64::from(species.height() * 0.5);
    world
        .block(
            feet.0.floor() as i32,
            middle.floor() as i32,
            feet.2.floor() as i32,
        )
        .is_some_and(primitive_shared::types::is_liquid)
}

/// The height of the water's surface over a body whose middle is in it: the
/// top of the column its middle is in, where the mesher draws it
/// (`fluid::surface_height_with_above`), so a duck rests on the surface a
/// player sees and not on the top of the cell a twelfth above it. `None`
/// when the middle is not in water, or the top is more than a lake's depth
/// above it.
pub(super) fn float_line(world: &dyn BlockWorld, feet: (f64, f64, f64), species: Species) -> Option<f32> {
    let (bx, bz) = (feet.0.floor() as i32, feet.2.floor() as i32);
    let mut y = (feet.1 + f64::from(species.height() * 0.5)).floor() as i32;
    let mut here = world.block(bx, y, bz).filter(|&b| is_liquid(b))?;
    for _ in 0..48 {
        let above = world.block(bx, y + 1, bz)?;
        if !is_liquid(above) {
            return Some(y as f32 + primitive_shared::fluid::surface_height_with_above(here, above));
        }
        (y, here) = (y + 1, above);
    }
    None
}

/// The nearest open water an animal could walk to and drink from, as a
/// point on the ground.
///
/// **Spokes, not a disc**, and that is the whole reason the mechanic is
/// affordable. `lit_fire_near` sweeps every column in its radius because
/// a fire five blocks away that the wolf misses is a fire that stops
/// working; a pond eleven blocks away that a deer misses is a deer that
/// looks again in four seconds, from somewhere else, and finds it. So
/// this is `cover_heading`'s shape: twelve headings thirty degrees
/// apart, sampled outward every block and a half, nearest wins. Ninety-
/// six columns of three lookups against the disc's five hundred of the
/// same, and the cost is argued in full at `WATER_SCAN_INTERVAL`.
///
/// What counts is a *surface*: a liquid cell with something other than
/// liquid above it. The cell under a lake is water an animal could never
/// put its head in, and aiming at one would send a deer walking at the
/// middle of a pond.
///
/// Three bands -- a block under its feet to a block over them -- because
/// a bank is not level with the water it holds and a river cut into a
/// meadow sits a block down. Wider than that is a waterfall or a lake on
/// a shelf, and neither is somewhere an animal can stand and drink.
///
/// It is not asked whether the animal can *get* there: the heading goes
/// through `open_heading` at the call site, which is the same trade
/// `food_heading` makes, so an animal never sets off toward water on the
/// far side of a cliff and is never clever enough to find its way round
/// one either.
pub(super) fn water_near(world: &dyn BlockWorld, animal: &Animal) -> Option<(f32, f32)> {
    const HEADINGS: usize = 12;
    const STEP: f32 = 1.5;
    let foot = animal.at().1.floor() as i32;
    let surface = |cx: i32, cz: i32| {
        (foot - 1..=foot + 1).any(|y| {
            world.block(cx, y, cz).is_some_and(is_liquid)
                && !world.block(cx, y + 1, cz).is_some_and(is_liquid)
        })
    };
    let cell = |yaw: f32, distance: f32| {
        let (sin, cos) = yaw.sin_cos();
        (
            (animal.at().0 + cos * distance).floor() as i32,
            (animal.at().2 + sin * distance).floor() as i32,
        )
    };

    // ...and further in a drought, when what water there is is the river
    // (`drought::water_range_factor`): the whole of the herd's walk to it.
    let (x, y, z) = animal.at();
    let range = WATER_RANGE
        * primitive_shared::drought::water_range_factor(world.drought(x.floor() as i32, y.floor() as i32, z.floor() as i32));
    let mut best: Option<(f32, f32)> = None;
    for point in 0..HEADINGS {
        let yaw = point as f32 / HEADINGS as f32 * std::f32::consts::TAU;
        let mut distance = STEP;
        while distance <= range {
            if best.is_some_and(|(_, near)| near <= distance) {
                break;
            }
            let (cx, cz) = cell(yaw, distance);
            if surface(cx, cz) {
                best = Some((yaw, distance));
                break;
            }
            distance += STEP;
        }
    }
    let (yaw, coarse) = best?;

    // **And then walk the winning spoke back in to the bank.**
    //
    // A stride of a block and a half means the cell the search *found*
    // can be that much out into the lake, and the animal is going to
    // stop `DRINK_REACH` short of whatever it is given -- so aiming at
    // the found cell puts the stopping point in the shallows, where
    // `walk`'s no-water rule turns the animal away, and the deer walks
    // round the pond it came to drink from. Twenty-odd lookups on one
    // heading buys the near edge instead: the first surface cell along
    // the ray, which is the bit of water the animal is actually going to
    // put its nose in.
    let mut distance = 0.5;
    while distance < coarse {
        let (cx, cz) = cell(yaw, distance);
        if surface(cx, cz) {
            // The middle of the cell, so `DRINK_REACH` measures from the
            // water rather than from the corner of its column.
            return Some((cx as f32 + 0.5, cz as f32 + 0.5));
        }
        distance += 0.5;
    }
    let (cx, cz) = cell(yaw, coarse);
    Some((cx as f32 + 0.5, cz as f32 + 0.5))
}

/// The heading toward the nearest dry ground an animal in the water
/// could stand on, if there is any within `SHORE_RANGE`.
///
/// `water_near`'s search read backwards, and it asks `footing` -- the
/// file's own answer to "could I stand there", which already refuses
/// liquid, refuses a drop it would not take and refuses ground that has
/// not loaded. Reusing it rather than writing a second opinion is what
/// keeps a shore the animal swims to from being a shore it cannot climb
/// out onto.
///
/// Eight headings rather than twelve, and eight blocks rather than
/// twelve: this is a search for the *nearest* dry cell and a coarse fan
/// finds one wherever there is one to find. Paid once a second by an
/// animal that is actually in water, which in an ordinary world is none
/// of them.
pub(super) fn shore_heading(world: &dyn BlockWorld, animal: &Animal) -> Option<f32> {
    const HEADINGS: usize = 8;
    const STEP: f32 = 1.0;
    let mut best: Option<(f32, f32)> = None;
    for point in 0..HEADINGS {
        let yaw = point as f32 / HEADINGS as f32 * std::f32::consts::TAU;
        let (sin, cos) = yaw.sin_cos();
        let mut distance = STEP;
        while distance <= SHORE_RANGE {
            if best.is_some_and(|(_, near)| near <= distance) {
                break;
            }
            let at = (
                animal.at().0 + cos * distance,
                animal.at().1,
                animal.at().2 + sin * distance,
            );
            if footing(world, at, animal.species).is_some() {
                best = Some((yaw, distance));
                break;
            }
            distance += STEP;
        }
    }
    best.map(|(yaw, _)| yaw)
}

/// A tick a fish spends out of the water, as damage -- once it has run out
/// of what it can stand.
///
/// **`suffocate` turned inside out**, and on the same numbers
/// (`BREATH_SECONDS`, `DROWNING_PER_SECOND`), because they are the same
/// thing: a body in the medium it cannot breathe. Fifteen seconds is long
/// enough that a fish flipped onto a bank by a player's spear can be picked
/// up alive -- which it cannot, but the death is not instant -- and short
/// enough that a drained pond is a pond of dead fish by the time anybody
/// walks back to it.
pub(super) fn gasp(animal: &mut Animal, world: &dyn BlockWorld, dt: f32) -> f32 {
    if in_water(world, animal.position, animal.species) {
        animal.breath = crate::logic::survival::BREATH_SECONDS;
        return 0.0;
    }
    animal.breath -= dt;
    if animal.breath > 0.0 {
        return 0.0;
    }
    crate::logic::survival::DROWNING_PER_SECOND * dt.min(-animal.breath)
}

/// A tick spent standing in a fire, as damage.
///
/// **The same rate a player burns at, read off `logic::survival`
/// rather than written down a second time.** A player who builds a
/// campfire under a hostile animal to be rid of it, or corners a deer
/// against a burning wall, should get the fire they lit -- and a second
/// copy of `BURNING_PER_SECOND` here is a number that can quietly stop
/// agreeing with the player's own the next time somebody tunes it.
///
/// Checked by the rule a player is checked by (`survival::touches_fire`),
/// at the feet and at the middle of the body: a fire an animal is standing
/// *in* reaches its feet, a wider one reaches into its flank, and a burning
/// pit it stands *on* reaches it from under its feet.
/// A ridden horse, a tick on: `horse::step` with the rider's reins, and the
/// animal put where the body went.
///
/// **The same step the rider's client predicts with** (`horse`'s module note):
/// what the server adds is the authority -- a stale rein runs out
/// (`REINS_TIMEOUT`), and the wind, hunger and load are the server's own
/// keeping and gear (`fettle_of`), never the client's word.
/// Where a ridden horse's feet are, for the animal it is again the moment
/// nobody is on it.
///
/// **On the surface, not a hair into it.** `horse::step` lands a body by
/// halving the fall against `horse::fits`, which forgives a ten-thousandth of
/// overlap, so a horse at rest under a rider stands at 68.9999 on a block
/// whose top is 69. The animal's own `fits` forgives nothing: handed that
/// height when the rider got down, it read the horse as inside the turf,
/// `resting_height` floored it to 68, and the horse stood buried to the
/// fetlocks -- and, got on again, did not move at all, because `horse::step`
/// will not move a body that does not fit where it stands. A broken horse
/// that would not go a step after its first dismount. Every top a body
/// stands on is a whole sixteenth, so the sliver is taken up to the one just
/// above; a body anywhere else is left where it is.
pub(super) fn standing_height(body: &horse::Mount) -> f64 {
    let up = (body.y * 16.0).ceil() / 16.0;
    if body.on_ground && up - body.y < 1e-3 {
        up
    } else {
        body.y
    }
}

pub(super) fn carry(animal: &mut Animal, world: &dyn BlockWorld, dt: f32) {
    let fettle = fettle_of(animal.keep.as_ref(), animal.gear.as_deref());
    let Some(ride) = animal.ride.as_mut() else {
        return;
    };
    ride.reins_age += dt;
    let mut reins = if ride.reins_age > REINS_TIMEOUT { horse::Reins::SLACK } else { ride.reins };
    reins.jump = ride.jump_for > 0.0;
    let was_up = !ride.body.on_ground;
    horse::step(&mut ride.body, reins, fettle, &|x, y, z| world.block(x, y, z), dt);
    // Spent by the jump it made, or run out: see `Ride::jump_for`.
    ride.jump_for = if !was_up && !ride.body.on_ground && ride.body.vy > 0.0 { 0.0 } else { (ride.jump_for - dt).max(0.0) };
    let body = ride.body;
    animal.position = (body.x, standing_height(&body), body.z);
    animal.yaw = body.yaw;
    animal.wants_yaw = body.yaw;
    animal.velocity = (body.vx, body.vy, body.vz);
    animal.on_ground = body.on_ground;
    animal.mind = Mind::Idle;
    animal.next_thought = 1.0;
    // **Swimming when it swims** (`horse::swimming`), which is what every
    // client draws its legs by -- paddling, nose up. Always `Easy`, a ridden
    // horse out of its depth was drawn trotting along the river bed under
    // the surface it was floating at.
    let block = |x, y, z| world.block(x, y, z);
    animal.attitude = if horse::swimming(body.x, body.y, body.z, &block) {
        primitive_shared::protocol::Attitude::Swimming
    } else {
        primitive_shared::protocol::Attitude::Easy
    };
    animal.fall_peak_y = None;
}

pub(super) fn burn(animal: &Animal, world: &dyn BlockWorld, dt: f32) -> f32 {
    let middle = animal.species.height() * 0.5;
    if !crate::logic::survival::touches_fire(animal.at(), &[middle], |x, y, z| world.block(x, y, z)) {
        return 0.0;
    }
    crate::logic::survival::BURNING_PER_SECOND * dt
}

/// A push through sharpened stakes, as damage (`spikes`).
///
/// **What a ring of stakes is for.** An animal was never cut by them, so the
/// palisade a player planted round a camp was a picture: a boar ran through
/// it as through grass. The same rule the player is held to, at the speed the
/// body is actually going, and not again while it is still flinching from
/// the last blow (`hurt_for`) -- which is also what keeps a body stood among
/// the points from being cut every tick. `hurt` is what makes it bolt.
pub(super) fn stakes(animal: &Animal, world: &dyn BlockWorld) -> f32 {
    if animal.hurt_for > 0.0 {
        return 0.0;
    }
    let (hx, hy, hz) = animal.species.half_extents();
    let (x, y, z) = animal.position;
    let min = [x - f64::from(hx), y, z - f64::from(hz)];
    let max = [x + f64::from(hx), y + 2.0 * f64::from(hy), z + f64::from(hz)];
    if !primitive_shared::spikes::touches(min, max, |bx, by, bz| world.block(bx, by, bz).unwrap_or(primitive_shared::types::BLOCK_AIR)) {
        return 0.0;
    }
    let speed = animal.velocity.0.hypot(animal.velocity.2);
    primitive_shared::spikes::harm(speed).map_or(0.0, |(damage, _)| damage)
}

/// A tick spent with its head under water, as damage -- once its breath
/// has run out.
///
/// **The same shape `Vitals::breathe` is, reimplemented rather than
/// shared**, and that is a deliberate line rather than a shortcut: a
/// `Vitals` carries hunger, body temperature and wetness along with the
/// breath meter, and giving every animal a full one to use two fields
/// of would drag three player-only systems into a file that does not
/// have them. What *is* shared is the part that would otherwise drift
/// -- `BREATH_SECONDS` and `DROWNING_PER_SECOND`, both read off
/// `logic::survival` -- so the two meters run out at the same rate even
/// though they are counted in different places.
///
/// **Why an animal needs this at all, given none of them swim.**
/// Buoyancy (`walk`'s `BUOYANCY`/`SWIM_RISE`) gets a body back to the
/// surface of almost anything, which is why nothing here has ever had
/// to hold its breath before. What it cannot do is get a body out from
/// under a ceiling: a cave passage that floods, or a pen a player built
/// with the roof underwater, traps an animal at the surface of a space
/// with no surface in it. That is the one case this exists for.
pub(super) fn suffocate(animal: &mut Animal, world: &dyn BlockWorld, dt: f32) -> f32 {
    // The top of the body rather than its middle -- `in_liquid` (which
    // decides whether an animal is *wading*, and answers to the middle)
    // is asking a different question. This is asking whether its head
    // is under, which is the top of it minus a hair, so a body floating
    // with its back just breaking the surface is not treated as
    // drowning.
    let head = (
        animal.at().0,
        animal.at().1 + animal.species.height() - 0.05,
        animal.at().2,
    );
    // **Under the drawn surface, not merely in a cell of water**: the top
    // twelfth of an open cell is air a player breathes (`fluid::covers_with_above`,
    // which the player's own drowning reads). Asked by the cell, a duck
    // floating still -- its head a tenth over the surface everybody can see
    // -- drowned in forty seconds; it was the bounce `FLOAT_GAIN` took away
    // that used to lift it into the next cell for a breath. **But a twelfth
    // pressed against a roof is not air**: water under a block with a box is
    // drawn short of it the way an open surface is, and a chamber flooded to
    // its ceiling would otherwise be breathed in for ever.
    let (hx, hy, hz) = (head.0.floor() as i32, head.1.floor() as i32, head.2.floor() as i32);
    let head_under = match (world.block(hx, hy, hz), world.block(hx, hy + 1, hz)) {
        (Some(cell), Some(above)) => {
            primitive_shared::fluid::covers_with_above(cell, above, head.1 - hy as f32) || (is_liquid(cell) && stand_height(above) > 0.0)
        }
        (Some(cell), None) => is_liquid(cell),
        _ => false,
    };
    if !head_under {
        animal.breath = crate::logic::survival::BREATH_SECONDS;
        return 0.0;
    }
    animal.breath -= dt;
    if animal.breath > 0.0 {
        return 0.0;
    }
    // Billed for the part of *this* tick spent out of air, not the
    // whole of it -- the same overshoot-only charge `Vitals::breathe`
    // uses, so a tick that crosses zero mid-way is not charged for the
    // half of it that still had air.
    let seconds = dt.min(-animal.breath);
    crate::logic::survival::DROWNING_PER_SECOND * seconds
}

/// A boar's blow, if it is close enough and has waited long enough.
/// What an animal's family does to what it has just decided, this tick.
///
/// **After `think`, every tick, and last word**, because the family is the one
/// thing that outranks a thought: a fawn that has decided to graze where it
/// stands, with its mother running, runs. Written as an override rather than
/// as a rule inside `think`, `graze` and `bolt` each, because those are five
/// places a young one's mother would have had to be remembered in, and the
/// first one forgotten is a fawn left standing in a field its herd has left.
///
/// * **The young follows.** It runs with a running mother, aimed a little
///   ahead of her along the way she is going, so it comes up beside her rather
///   than into her back. Otherwise it keeps within `youth::MOTHER_LEASH`,
///   walking back to her when it has drifted -- unless she is in a fight,
///   when it is left to its own fright (which, being young, is running).
/// * **The mother waits.** Running, she keeps to `youth::MOTHER_PACE` of the
///   young's pace, and slows further when it has fallen `FLEE_LEASH` behind,
///   so she never leaves it: the doe is the slower deer, and that is the whole
///   cost of the fawn. Grazing, she stops when it has strayed past the leash
///   and turns to face it until it comes back -- the head up and watching.
///
/// Rejected: **a herd rule** -- young keeping to the herd's centre, as the
/// herd already does (`Neighbours::centre`). A boar is not a herd animal, and
/// "keeps near the herd" is exactly the fawn that ends the day ten deer away
/// from its mother because the herd's middle moved.
pub(super) fn keep_family(animal: &mut Animal, family: Family) {
    animal.speed_cap = f32::INFINITY;
    if let Some(mother) = family.mother {
        let (dx, dz) = (mother.at.0 - animal.at().0, mother.at.2 - animal.at().2);
        let apart = dx.hypot(dz);
        if mother.fleeing {
            // Where she will be in a moment, which is where to run to.
            let (sin, cos) = mother.heading.sin_cos();
            let (ax, az) = (dx + cos * 1.5, dz + sin * 1.5);
            animal.mind = Mind::Flee;
            animal.wants_yaw = az.atan2(ax);
            animal.next_thought = animal.next_thought.max(0.25);
        } else if !mother.fighting && apart > youth::MOTHER_LEASH && animal.mind != Mind::Flee {
            animal.mind = Mind::Wander;
            animal.wants_yaw = dz.atan2(dx);
            animal.attitude = primitive_shared::protocol::Attitude::Easy;
        }
    }
    if let Some(young) = family.young {
        let (dx, dz) = (young.at.0 - animal.at().0, young.at.2 - animal.at().2);
        let apart = dx.hypot(dz);
        if animal.mind == Mind::Flee {
            // Never faster than it can follow, and a good deal slower when it
            // has fallen behind: it closes, and then they go on together.
            let pace = if apart > youth::FLEE_LEASH { 0.4 } else { youth::MOTHER_PACE };
            animal.speed_cap = young.run * pace;
        } else if matches!(animal.mind, Mind::Idle | Mind::Wander) && apart > youth::MOTHER_LEASH {
            animal.mind = Mind::Idle;
            animal.wants_yaw = dz.atan2(dx);
            animal.attitude = primitive_shared::protocol::Attitude::Alert;
        }
    }
}

/// A dead body going down: its last shove bleeding off, gravity, and nothing
/// else. See `FALL_SECONDS`.
///
/// **Not `walk`**, which is a living animal's legs: it steers toward a wanted
/// heading, refuses ledges (`SAFE_STEP_DOWN`), climbs steps and holds a bird
/// at its flight height. A body does none of it -- a deer killed at the edge of
/// a bank goes over it, and a grouse shot out of the air comes down. The two
/// things it shares with `walk` are the ones that must agree with the living:
/// what `fits` and where it comes to rest (`resting_height`).
pub(super) fn lie_still(body: &mut Animal, world: &dyn BlockWorld, dt: f32) {
    let frame = body.frame();
    let drag = (1.0 - FALL_DRAG * dt).max(0.0);
    body.velocity.0 *= drag;
    body.velocity.2 *= drag;
    body.velocity.1 = (body.velocity.1 + GRAVITY * dt).max(TERMINAL_VELOCITY);
    let try_y = (body.position.0, body.position.1 + f64::from(body.velocity.1 * dt), body.position.2);
    if fits(world, try_y, frame) {
        body.position = try_y;
        body.on_ground = false;
    } else {
        if body.velocity.1 < 0.0 {
            body.on_ground = true;
            body.position.1 = resting_height(world, body.position, try_y.1, frame);
        }
        body.velocity.1 = 0.0;
    }
    for (dx, dz) in [(body.velocity.0 * dt, 0.0), (0.0, body.velocity.2 * dt)] {
        let want = (body.position.0 + f64::from(dx), body.position.1, body.position.2 + f64::from(dz));
        if (dx != 0.0 || dz != 0.0) && fits(world, want, frame) {
            body.position = want;
        }
    }
}

/// Would an animal of this species standing here be clear of the world?
///
/// The whole collider, in one function, because every caller wants the
/// same question: the physics step asks it three times a tick and the
/// spawner asks it once. Cells nobody has loaded count as **blocked** --
/// the safe way round, since the alternative is animals walking off into
/// terrain that has not arrived and falling through it.
pub(super) fn fits(world: &dyn BlockWorld, feet: (f64, f64, f64), frame: impl Into<Frame>) -> bool {
    let frame = frame.into();
    // Across in `f64`, which is where the cells a body spans are decided a
    // long way from zero; up in `f32`, which never leaves a few hundred.
    let half = f64::from(frame.width * 0.5);
    let height = frame.height;
    let (x0, x1) = ((feet.0 - half).floor() as i32, (feet.0 + half).floor() as i32);
    let (z0, z1) = ((feet.2 - half).floor() as i32, (feet.2 + half).floor() as i32);
    let feet = (feet.0, feet.1 as f32, feet.2);
    let y0 = feet.1.floor() as i32;
    let y1 = (feet.1 + height - 1e-3).floor() as i32;
    if y0 < 0 || y1 >= CHUNK_SIZE_Y as i32 {
        return false;
    }
    for z in z0..=z1 {
        for x in x0..=x1 {
            for y in y0..=y1 {
                let Some(block) = world.block(x, y, z) else {
                    return false;
                };
                // Water is not a wall -- an animal that treats a puddle
                // as one is an animal that cannot cross a stream -- but
                // nothing here swims either, so deep water is somewhere
                // they simply sink through and then walk along the
                // bottom of. That is a poor outcome and a rare one, and
                // the alternative is buoyancy for three species.
                if is_liquid(block) {
                    continue;
                }
                // Anything with no box at all -- air, a tuft of grass, a
                // stone lying on the ground. **This guard is the whole
                // function.** Without it `collision_height` answers zero
                // for air, `top` comes out as the cell's own floor, and
                // every cell above the animal's feet reads as
                // overlapping it: an animal so surrounded by walls that
                // it can neither walk nor fall, standing wherever it
                // spawned forever.
                // **A step is its tread and its riser**, not the cube its
                // row is: read as a whole cell it stood a sheep on the
                // top of the riser over the tread, half a block of air
                // under its front hooves.
                if let Some(boxes) = step_boxes_at(world, block, (x, y, z)) {
                    let clear = boxes.iter().all(|(min, max)| {
                        let across = f64::from(x) + f64::from(min[0]) < feet.0 + half
                            && f64::from(x) + f64::from(max[0]) > feet.0 - half
                            && f64::from(z) + f64::from(min[2]) < feet.2 + half
                            && f64::from(z) + f64::from(max[2]) > feet.2 - half;
                        !(across && y as f32 + max[1] > feet.1 && (y as f32 + min[1]) < feet.1 + height)
                    });
                    if !clear {
                        return false;
                    }
                    continue;
                }
                let solid = stand_height(block);
                if solid <= 0.0 {
                    continue;
                }
                let top = y as f32 + solid;
                if top > feet.1 && (y as f32) < feet.1 + height {
                    return false;
                }
            }
            // **Nor on the cope stones of a finished dry stone wall**
            // (`build::bars_animals`): a row of stones on edge is not a place
            // an animal puts its feet, so it neither climbs onto one nor
            // plans a route over it -- which is how a wall a player steps
            // over holds a flock at one cell high. Asked here, of the cells
            // under the feet, because this is the one question both the
            // climb and the route (`footing`) put.
            let resting = feet.1 - (y0 as f32) < 0.5;
            if resting && world.block(x, y0 - 1, z).is_some_and(primitive_shared::build::bars_animals) {
                return false;
            }
        }
    }
    true
}

/// The height to rest at once a fall has been stopped by something
/// below `was_at`, worked out from the actual top of whatever is in the
/// way rather than assumed to be a whole number.
///
/// **Read `fits`'s footprint and take the highest surface that does not
/// put the animal above where it already was.** `was_at` is known good
/// -- it is the position the previous tick left the animal standing in,
/// and `fits` passed there -- so the true landing height is somewhere
/// between the failed `low` and `was_at`, and it is exactly the top of
/// whichever colliding cell reaches furthest up without passing
/// `was_at`. For a full block that is the same number `.floor()` used
/// to give, because a full block's top always sits on a whole number;
/// for anything shorter -- a campfire, a drying rack, a future slab --
/// it is not, and `.floor()` drove the animal through the top it had
/// just failed to clear. See the call site in `walk` and
/// `an_animal_can_walk_over_a_campfire_the_way_a_player_can`.
pub(super) fn resting_height(world: &dyn BlockWorld, at: (f64, f64, f64), low: f64, frame: impl Into<Frame>) -> f64 {
    let frame = frame.into();
    let (was_at, low) = (at.1 as f32, low as f32);
    let half = f64::from(frame.width * 0.5);
    let (x0, x1) = ((at.0 - half).floor() as i32, (at.0 + half).floor() as i32);
    let (z0, z1) = ((at.2 - half).floor() as i32, (at.2 + half).floor() as i32);
    // The fall that triggered this call cannot have covered more than a
    // tick's worth of height, so the cells worth asking about are the
    // handful between where it started and where it was stopped --
    // never the whole column down to bedrock.
    let (y0, y1) = (low.floor() as i32, was_at.floor() as i32);
    let mut highest = was_at.floor();
    for z in z0..=z1 {
        for x in x0..=x1 {
            for y in y0..=y1 {
                let Some(block) = world.block(x, y, z) else {
                    continue;
                };
                if is_liquid(block) {
                    continue;
                }
                // A step's boxes under the footprint, for `fits`'s reason.
                if let Some(boxes) = step_boxes_at(world, block, (x, y, z)) {
                    for (min, max) in boxes.iter() {
                        let across = f64::from(x) + f64::from(min[0]) < at.0 + half
                            && f64::from(x) + f64::from(max[0]) > at.0 - half
                            && f64::from(z) + f64::from(min[2]) < at.2 + half
                            && f64::from(z) + f64::from(max[2]) > at.2 - half;
                        let top = y as f32 + max[1];
                        if across && top <= was_at {
                            highest = highest.max(top);
                        }
                    }
                    continue;
                }
                let solid = stand_height(block);
                if solid <= 0.0 {
                    continue;
                }
                let top = y as f32 + solid;
                // Never above `was_at`: a cell whose top is higher than
                // where the animal already stood a moment ago is not
                // what stopped this fall, and resting on it would lift
                // the animal through ground it had not yet reached.
                if top <= was_at {
                    highest = highest.max(top);
                }
            }
        }
    }
    f64::from(highest)
}

/// The first solid surface below a point, as the y of the cell to stand
/// *in*.
///
/// `None` if there is nothing under it within the world, which is what a
/// spawn attempt over a chasm or in an unloaded chunk gets -- and the
/// correct answer to both is to give up rather than to guess.
/// Is there enough standing timber round here to call it a wood?
///
/// **The spawner's answer to "which biome is this".** It has a
/// `BlockWorld` and no generator, so the question is asked of what is
/// actually there: trunks and canopy within a few blocks. That is true
/// of a forest and a taiga, false of a meadow, a steppe, a desert and a
/// tundra -- and true of a wood somebody planted, which is the right
/// answer and one a biome lookup would have got wrong.
///
/// Twelve cells of a box eleven across and six high: about one tree.
/// Counted rather than "any", because a single log lying in a field is
/// deadfall and not a forest.
pub(super) fn wooded(world: &dyn BlockWorld, x: f32, ground: i32, z: f32) -> bool {
    use primitive_shared::types::{
        block_kind, BLOCK_ACACIA_LEAVES, BLOCK_APPLE_LEAVES, BLOCK_APPLE_LEAVES_FRUIT,
        BLOCK_BIRCH_LEAVES, BLOCK_BIRCH_LOG, BLOCK_LEAVES, BLOCK_LOG,
    };
    let (bx, bz) = (x.floor() as i32, z.floor() as i32);
    let mut wood = 0;
    for dz in -5..=5 {
        for dx in -5..=5 {
            for dy in 0..6 {
                let Some(block) = world.block(bx + dx, ground + dy, bz + dz) else {
                    continue;
                };
                if primitive_shared::wood::is_log(block)
                    || primitive_shared::wood::is_wood_leaves(block)
                    || matches!(
                    block_kind(block),
                    BLOCK_LOG
                        | BLOCK_BIRCH_LOG
                        | BLOCK_LEAVES
                        | BLOCK_BIRCH_LEAVES
                        | BLOCK_APPLE_LEAVES
                        | BLOCK_APPLE_LEAVES_FRUIT
                        | BLOCK_ACACIA_LEAVES
                        | primitive_shared::types::BLOCK_MAPLE_LEAVES
                        | primitive_shared::types::BLOCK_POPLAR_LEAVES
                        // **...and a palm**, whose trunk is a *branch* to
                        // every rule in the game (`types::is_branch`) and
                        // whose crown is fronds rather than leaves -- so
                        // neither of the two lists above had ever heard of
                        // it. A grove on a hot shore was "not wooded", and
                        // the one animal that lives in one (`Species::Monkey`)
                        // would never have been put in a world at all. A bear
                        // reads the same line and is none the worse for it:
                        // there are no bears on a tropical beach
                        // (`Species::lives_in`).
                        | primitive_shared::types::BLOCK_PALM_TRUNK
                        | primitive_shared::types::BLOCK_PALM_FRONDS
                        | primitive_shared::types::BLOCK_PALM_COCONUTS
                ) {
                    wood += 1;
                    if wood >= 12 {
                        return true;
                    }
                }
            }
        }
    }
    false
}

pub(super) fn surface_under(world: &dyn BlockWorld, x: f32, from_y: f32, z: f32) -> Option<i32> {
    let (bx, bz) = (x.floor() as i32, z.floor() as i32);
    let start = (from_y.floor() as i32).min(CHUNK_SIZE_Y as i32 - 1);
    for y in (1..=start).rev() {
        let here = world.block(bx, y, bz)?;
        let below = world.block(bx, y - 1, bz)?;
        // Leaves count, and that is the same split `stand_height`
        // makes: a canopy is a thicket to a player and a branch to a
        // bird. `has_full_top` asks the *player's* question, so asking
        // it here dropped every perching bird through the crown it was
        // aiming at and onto the turf below.
        let footing = primitive_shared::types::has_full_top(below)
            || primitive_shared::types::is_leafy(below);
        if primitive_shared::types::is_air(here) && footing {
            return Some(y);
        }
    }
    None
}

/// The cell a **bird** comes to rest in over this column: one above the
/// first thing with a box in it, looking down from `from_y`.
///
/// **`surface_under` asks for air over footing, and there is exactly one
/// column in this world where that never happens: the one a nest is in.**
/// A nest sits *on* a canopy and fills the only air cell over it, so the
/// scan walks past the crown, past the trunk, and on down into the ground
/// -- and in a solid world it reaches bedrock and answers nothing at all.
/// That answer went into `Animal::flight_ceiling` as "no ceiling", the
/// glide then aimed at whatever was under the bird instead, and a grouse
/// flying home to its nest came down in the *shade of its own tree* and
/// stood at the foot of the trunk for the rest of the day. That is what
/// the player was looking at when they said birds бездельничают: not a
/// bird with nothing to do, a bird that never got up into the tree it
/// lives in.
///
/// The rule here is the one a falling body obeys, and it is the same one
/// `sea_or_ground_under` gives a gull with the sea taken out: the first
/// cell with a collision box is the thing you land on, whatever is
/// stacked on it. Anything with no box -- a tuft, a flower, the air --
/// is looked through, which is also the right answer for the grass a
/// bird pecks in. Forty-eight cells at most, and `None` on ground that
/// has not loaded.
pub(super) fn perch_over(world: &dyn BlockWorld, x: f32, from_y: f32, z: f32) -> Option<i32> {
    let (bx, bz) = (x.floor() as i32, z.floor() as i32);
    let start = (from_y.floor() as i32).min(CHUNK_SIZE_Y as i32 - 1);
    for y in ((start - 48).max(1)..=start).rev() {
        if stand_height(world.block(bx, y, bz)?) > 0.0 {
            return Some(y + 1);
        }
    }
    None
}

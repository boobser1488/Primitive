//! The animals that hunt: the wolf's pack, the boar's charge, and the
//! blow at the end of either.
//!
//! Stalking, circling, flanking and shadowing are separate functions
//! because each is a thing a player can learn to see coming. A charge
//! commits and a chase steers, and both exist for that reason -- see
//! `Mind::Chase`.

use super::*;

/// What fraction of its awareness a hunter breaks into a run at.
///
/// Two thirds. Beyond it a wolf walks -- a stalk, and the deer may not
/// have noticed it yet; inside it the walk is pointless, because anything
/// worth hunting has seen it by then and is already leaving.
pub(super) const CHASE_FRACTION: f32 = 0.66;

/// How close a hunter has to get before it bites, in blocks.
///
/// The same reach it gores a player with. A bite is a gore with a
/// different noun.
pub(super) const BITE_RANGE: f32 = GORE_RANGE;

/// How far off the line of a charge a hunter aims, in blocks, to leave
/// room for the rest of the pack.
///
/// Two, which at a wolf's width is a body and a half. Without it every
/// wolf in a pack runs down the same line at the same point and they
/// arrive as a queue -- which looks like one animal with a rendering
/// bug, and which a player can hold off in a doorway forever. The offset
/// is fixed per animal rather than rolled, so a given wolf always takes
/// the same side and the pack fans out instead of shuffling.
pub(super) const PACK_SPREAD: f32 = 2.0;

/// How far a grazing animal will look for something to eat, in blocks.
///
/// Eight. Far enough that there is usually something in range on
/// grassland, near enough that the search is a handful of block lookups
/// on a path taken once a second. See `food_heading`.
pub(super) const FORAGE_RANGE: f32 = 8.0;

/// How long an animal stands over food, in seconds.
///
/// The longest pause in the file, and it is the one that reads as
/// *eating* rather than as idling: an animal that stops for the same
/// second and a half everywhere is an animal wandering at random with
/// pauses in it, and one that stops for six seconds where the grass is
/// has a reason to be standing there.
pub(super) const FEEDING_SECONDS: (f32, f32) = (4.0, 7.0);

/// How many of its own kind a wolf needs beside it before it will come
/// at a person.
///
/// One. Two wolves are a pack and a wolf on its own is a coward, which
/// is both true of wolves and the thing that keeps this animal from
/// making the whole map hostile: a player can *count* what is in front
/// of them and know whether it is a problem.
pub(super) const PACK: usize = 1;

/// The boar and the wolf, which are the animals with a decision to make.
///
/// Four states in a ring, and every arrow between them is a distance or
/// a timer rather than a die roll:
///
/// ```text
///   nobody near ─► graze
///        ▲            │ somebody at seven metres
///        │            ▼
///     give up ◄──── watch ◄──── they came to three metres,
///        ▲            ▲          or they hit me
///        │            │              │
///     recover ◄──── charge ◄─────────┘
/// ```
///
/// `Watch` is the state that matters. A boar that charged everything it
/// could see made the wood it stood in impassable; one that stops and
/// looks at you gives the player the choice the whole animal exists to
/// offer -- leave it alone, or start something.
#[allow(clippy::too_many_arguments)]
pub(super) fn think_hunter(
    animal: &mut Animal,
    nearest: Option<(PlayerId, (f32, f32, f32), f32)>,
    figure: Option<Figure>,
    fire_bearers: &[PlayerId],
    seen: &Neighbours,
    world: &dyn BlockWorld,
    rng: &mut Rng,
    time_of_day: f32,
) {
    // **Head up until something below puts it down**, the same way `graze`
    // does it and for the same reason: this function has a dozen ways out,
    // and a crouch left set in one of them is a wolf that walks home from a
    // fight still stalking.
    animal.attitude = primitive_shared::protocol::Attitude::Easy;

    // **A bear goes home.** Before anything else, a grudge included: past
    // `TERRITORY_LEASH` from its den it has driven whoever it was after off
    // its ground, and that is all a bear wanted. See `Species::keeps_territory`.
    if let (true, Some(den)) = (animal.species.keeps_territory(), animal.home) {
        let (hx, hz) = (den.0 - animal.at().0, den.1 - animal.at().2);
        if hx.hypot(hz) > TERRITORY_LEASH {
            animal.angry_for = 0.0;
            animal.target = None;
            animal.charge_at = None;
            animal.flank_to = None;
            animal.mind = Mind::Wander;
            animal.wants_yaw = open_heading(world, animal, hz.atan2(hx));
            animal.next_thought = rng.range(1.0, 2.0);
            return;
        }
    }
    let Some((id, at, distance)) = nearest else {
        animal.biting_player = None;
        animal.target = None;
        animal.flank_to = None;
        // **Nobody about: go and find dinner.**
        //
        // Checked before the fall back to grazing, because a hungry
        // predator with a deer in sight is not grazing. A charge is a
        // charge whether it is aimed at a person or at an animal, so
        // this reuses the same three states: watch, commit, recover.
        if let Some((prey, prey_at)) = seen.quarry {
            animal.quarry = Some(prey);
            let (dx, dz) = (prey_at.0 - animal.at().0, prey_at.2 - animal.at().2);
            let distance_sq = dx * dx + dz * dz;
            let toward = dz.atan2(dx);
            match animal.mind {
                // The burst is over; every charge ends in a pause.
                Mind::Charge => {
                    animal.mind = Mind::Recover;
                    animal.charge_at = None;
                    animal.next_thought = rng.range(RECOVER_SECONDS.0, RECOVER_SECONDS.1);
                    animal.wants_yaw = toward;
                }
                // Near enough to pounce.
                _ if distance_sq <= woods::provoke_range(animal).powi(2) => {
                    start_charge(animal, prey_at, pack_lane(animal, seen), rng)
                }
                // **Inside the run: chase it.**
                //
                // A stalk cannot close this gap and never could -- a deer
                // that has seen a wolf leaves at six metres a second and
                // a walk is two. The first shape of this hunt walked the
                // whole way in and the wolf simply followed a fleeing
                // deer across the map for ever, never gaining a metre.
                _ if distance_sq <= (animal.species.awareness() * CHASE_FRACTION).powi(2) => {
                    animal.mind = Mind::Chase;
                    animal.wants_yaw = toward;
                    // Often, because a chase that re-aims once a second
                    // is a chase that runs where the deer *was*.
                    animal.next_thought = rng.range(0.25, 0.5);
                }
                // Further off than that: walk, and do not be seen doing
                // it. Sprinting at a deer from eighteen metres only
                // teaches the deer to leave.
                _ => {
                    animal.mind = Mind::Wander;
                    animal.wants_yaw = open_heading(world, animal, toward);
                    animal.next_thought = rng.range(0.5, 1.2);
                }
            }
            return;
        }
        animal.quarry = None;
        animal.charge_at = None;

        // **A kill left lying is dinner, and the wolves know it.**
        //
        // Checked only when there is nobody about and nothing alive to
        // chase, and only by a hungry wolf, which is where the scan is
        // affordable -- the same argument `lit_fire_near` makes. What it
        // buys is the answer to a question the carcass mechanic asked
        // and had no reply to: what happens to a deer you shot and did
        // not butcher. It gets eaten, and the thing that eats it is
        // standing over it when you come back.
        //
        // The wolf does not remove the carcass; it feeds beside it
        // (`Species::fed_seconds`) and the carcass goes off on its own
        // clock (`logic::carrion`). A wolf that ate the block would be
        // a wolf that deletes a player's kill in the time it takes them
        // to fetch a knife -- and being *followed home* by a fed pack
        // is the better story anyway.
        //
        // ---- and a dead player is meat too ----
        //
        // `types::draws_scavengers` says yes to `BLOCK_CORPSE`, so a body
        // in a wood draws whatever is hungry in it, exactly as a deer
        // does. That is the whole of the change, and everything it does
        // *not* do was chosen as carefully as what it does.
        //
        // **What happens when the wolf arrives: it eats, and it stays.**
        // Nothing else. The body is not removed, nothing comes out of it,
        // and its two-day clock is untouched. What the mechanic produces
        // is a picture at the moment of return -- you come back over the
        // ridge for your things and there is a fed wolf standing on your
        // grave -- and a choice that goes with it: go in, wait it out, or
        // come round the other side. That is a decision made with
        // everything visible, which is the shape this game wants
        // (`BLOCK_REMAINS` argues the same point at length).
        //
        // Three louder versions were weighed and all three fail the same
        // test, which is that the player cannot see them coming and so
        // cannot decide anything about them:
        //
        // * **The scavenger takes the soft half.** "I came back and my
        //   furs are gone" is a punishment, not a choice: nothing told
        //   the player it was happening, nothing they could have done
        //   would have changed it, and the loss is indistinguishable
        //   from the rot that was going to take the same things anyway.
        //   It is also a second, hidden clock beside the one the body
        //   already has.
        // * **The scavenger hurries the rot.** The same fault at one
        //   remove. Two days is the number a player plans the trip back
        //   against; a two-day clock that secretly ran in one because
        //   something walked past is a world that lies about its own
        //   rules.
        // * **The body becomes a carcass.** A corpse you can open with a
        //   knife for meat and hide is a different game, and it is the
        //   reason `is_carcass` says no to `BLOCK_CORPSE` and must go on
        //   saying no (`types::BLOCK_CORPSE`).
        //
        // The bones are not in `draws_scavengers` either: there is
        // nothing left on them to smell.
        if animal.species.scavenges() && animal.fed_for <= 0.0 {
            if let Some(carrion) = carrion_near(world, animal.at(), CARRION_RADIUS) {
                let (dx, dz) = (
                    carrion.0 - animal.at().0,
                    carrion.2 - animal.at().2,
                );
                if dx * dx + dz * dz <= FEEDING_REACH * FEEDING_REACH {
                    animal.fed_for = animal.species.fed_seconds();
                    animal.mind = Mind::Idle;
                    animal.next_thought = rng.range(1.0, 2.0);
                } else {
                    animal.mind = Mind::Wander;
                    animal.wants_yaw = open_heading(world, animal, dz.atan2(dx));
                    animal.next_thought = rng.range(0.4, 0.9);
                }
                return;
            }
        }

        // Nobody in reach. A boar mid-charge does not stop dead -- it is
        // running at a place rather than at a person, and a charge that
        // evaporates because its target stepped behind a hill is a
        // charge that never had any weight -- but *this is the thought
        // that ends the burst*, so it ends here into the same recovery
        // any other charge ends into.
        //
        // Leaving it in `Charge` was the first shape and it is a boar
        // that runs in a straight line for ever: the burst is timed by
        // `next_thought`, and a branch that returns without spending one
        // is a timer that never fires.
        if animal.mind == Mind::Charge {
            animal.mind = Mind::Recover;
            animal.next_thought = rng.range(RECOVER_SECONDS.0, RECOVER_SECONDS.1);
        } else {
            graze(animal, seen, world, rng, time_of_day);
        }
        return;
    };

    animal.target = Some(id);
    if animal.biting_player != Some(id) { animal.biting_player = None; }
    // A person in reach outranks whatever it was eating.
    animal.quarry = None;
    let (dx, dz) = (at.0 - animal.at().0, at.2 - animal.at().2);
    let facing = if dx != 0.0 || dz != 0.0 {
        dz.atan2(dx)
    } else {
        animal.yaw
    };

    // **A beaten animal runs.** Nothing alive fights to the death every
    // time, and a boar that did was the one thing in this world with no
    // way out of a fight it was losing -- which made every fight with
    // one a fight to somebody's death, and usually the player's if they
    // had opened it with a flint knife.
    //
    // Below a third it breaks off, and the grudge goes with it: an
    // animal that ran and then remembered it was angry would turn round
    // four metres later, which is not breaking off, it is a feint.
    //
    // **A wolf does not break off; it falls back.** Below half -- above
    // the third everything else runs at, because a wolf gives up on the
    // *fight* sooner and on *you* never -- it backs off to twelve blocks
    // and keeps you in sight from there. What a player sees is a wolf at
    // the edge of the torchlight that will not come and will not go,
    // which is what a wounded wolf is, and which turns "I hit it and it
    // ran" into "it is still out there". See `shadow`.
    //
    // The lion does not (`Species::falls_back_when_hurt`): it is the one
    // hostile animal that comes alone, and one that also followed you home
    // when it lost would make every fight with it a fight to the end.
    if animal.species.falls_back_when_hurt()
        && animal.health <= animal.species.health() * WOLF_SHADOWS_BELOW
    {
        animal.biting_player = None;
        shadow(animal, world, facing, distance, rng);
        return;
    }
    if animal.health <= animal.species.health() * BREAKS_OFF_BELOW {
        animal.angry_for = 0.0;
        animal.charge_at = None;
        bolt(animal, world, facing + std::f32::consts::PI, seen);
        return;
    }

    // **Fire is the answer to the night.** A wolf will not come inside
    // `FIRE_RADIUS` of a lit hearth, a standing torch, or a person
    // carrying one, after dark -- grudge or no grudge, pack or no pack.
    // It stands outside the light and watches, and if it finds itself
    // inside the circle (you walked at it with the torch) it backs out.
    // After dark only: by day a wolf is shy of *you*, not of a campfire
    // it can see is a campfire, and a rule that kept wolves off every
    // hearth at noon would make the campfire a fence rather than a
    // decision about when to be out. See `lit_fire_near`, and
    // `Animals::carrying_fire` for how a held torch is known about.
    //
    // A lion keeps the same rule (`Species::shies_from_fire`): it is the
    // savanna's night, and a fire has to be the answer to that night too.
    if animal.species.shies_from_fire() && is_night(time_of_day) {
        let fire = if fire_bearers.contains(&id) {
            Some(at)
        } else {
            lit_fire_near(world, at, FIRE_RADIUS)
        };
        if let Some(fire) = fire {
            animal.biting_player = None;
            animal.charge_at = None;
            animal.flank_to = None;
            let (fx, fz) = (fire.0 - animal.at().0, fire.2 - animal.at().2);
            let off = fx.hypot(fz);
            if off < FIRE_RADIUS + 1.0 {
                // Inside the light: out, at a walk. Not a bolt -- it
                // is not frightened of you, it is declining the fire.
                animal.mind = Mind::Wander;
                animal.wants_yaw = open_heading(world, animal, (-fz).atan2(-fx));
                animal.next_thought = rng.range(0.5, 1.0);
            } else if off > FIRE_EDGE + 1.0 {
                // **Drawn to it from the dark**, at a stalk: the fire is
                // what it saw (`FIRE_SEEN_AT_NIGHT`), and it comes to the
                // edge of the light to look. Not a chase -- nothing here
                // is going to be run down -- so it walks, low.
                animal.mind = Mind::Wander;
                animal.attitude = primitive_shared::protocol::Attitude::Stalking;
                animal.wants_yaw = open_heading(world, animal, fz.atan2(fx));
                animal.next_thought = rng.range(0.5, 1.0);
            } else if rng.chance(FIRE_EDGE_PAUSE) {
                // Stops, and looks in at you.
                animal.mind = Mind::Watch;
                animal.attitude = primitive_shared::protocol::Attitude::Alert;
                animal.wants_yaw = facing;
                animal.next_thought = rng.range(0.8, 1.6);
            } else {
                // **At the edge: round it.** The ring `FIRE_EDGE` out,
                // the way a pack walks round a person (`ring_round`), so the
                // shapes out there are moving -- which is what an eye
                // picks out of the dark, and what makes them read as
                // something waiting rather than as scenery.
                animal.mind = Mind::Wander;
                animal.attitude = primitive_shared::protocol::Attitude::Stalking;
                animal.wants_yaw = open_heading(world, animal, ring_round(animal, fire, FIRE_EDGE));
                animal.next_thought = rng.range(0.4, 0.8);
            }
            return;
        }
    }

    // Stalking finds an opening; once in reach, stop running past the
    // opening. The strike still checks facing, shield, stun and cooldown.
    if animal.biting_player == Some(id) || (animal.species == Species::Wolf
        && (animal.angry_for > 0.0 || matches!(animal.mind, Mind::Charge | Mind::Chase))
        && distance <= GORE_RANGE * 1.4) {
        animal.charge_at = None;
        animal.flank_to = None;
        animal.wants_yaw = facing;
        animal.mind = if distance <= GORE_RANGE * 0.8 { Mind::Watch } else { Mind::Chase };
        animal.next_thought = 0.12;
        return;
    }

    // **A sleeper after dark is the one opening a lone wolf takes.** Lying
    // in a bed with the eyes shut is somebody who cannot see anything
    // coming, and a wolf that will not face a standing person alone
    // (`needs_company`) does not have to face this one. Night only: by day a
    // sleeper in a meadow is a sleeper in plain view of everything, and the
    // day is when the wolves are few and fed (`spawn_weight`). The fire
    // above has already had its say, so a sleeper by a lit fire is never
    // this -- which is the whole of why a fire is worth its fuel.
    let sleeper = figure.is_some_and(|f| f.asleep) && is_night(time_of_day);

    // **Nerve.** A boar has it always: it is defending the patch of wood
    // it is standing in, and it does not care how many of it there are.
    // A wolf is doing something else entirely -- it is hunting, and
    // nothing hunts a thing its own size on its own. So a lone wolf
    // watches from six metres and follows you about, and the moment
    // there is a second one nearby they both come.
    //
    // Being hit is nerve of its own for either of them. An animal that
    // took a spear and then decided it was outnumbered would be an
    // animal you could farm.
    //
    // The lion is the boar's side of this and not the wolf's: it hunts
    // alone, and a lone lion five blocks off is a lion that comes. What
    // keeps that fair is its speed, not its nerve (`Species::needs_company`).
    //
    // **A hurt person is nerve enough on their own.** What a pack waits for
    // is somebody bleeding, and a lone wolf that finds one does not wait for
    // company either.
    let wounded = figure.is_some_and(|f| f.wounded);
    let pack = animal.species.needs_company() && seen.company >= PACK;
    let bold = !animal.species.needs_company() || pack || wounded || sleeper;
    // A wolf that is already working round you is committed: the
    // circle it runs is wider than its provoking range at the far side
    // of a chord, and a wolf that dropped the engagement every time the
    // arc carried it a block outside six stood there and watched a
    // player who had not moved. See `flank`.
    let circling = animal.flank_to.is_some();
    // **An opening.** A hunter that hunts with others comes in from
    // further than its provoking range when the person has their back to it
    // or is hurt -- see `STALK_RADIUS` for the ring it waits on and
    // `BACK_TURNED` for what counts. A boar and a bear do not stalk: they
    // defend where they stand.
    let back_turned = figure.and_then(|f| f.facing).is_some_and(|facing| {
        let (dx, dz) = (animal.at().0 - at.0, animal.at().2 - at.2);
        let length = dx.hypot(dz).max(1e-3);
        (facing.cos() * dx + facing.sin() * dz) / length < BACK_TURNED
    });
    let opening = animal.species.flanks()
        && bold
        && (back_turned || wounded || sleeper)
        && distance <= animal.species.awareness() * OPENING_FRACTION;
    // **Trespass.** A bear that has had one look at somebody on its ground
    // comes, from wherever it is. The look first (`Mind::Watch`), so there
    // is always a moment in which the thing to do is back off the way you
    // came.
    let trespass = animal.species.keeps_territory()
        && animal.mind == Mind::Watch
        && animal.target == Some(id)
        && animal.home.is_some_and(|den| (at.0 - den.0).hypot(at.2 - den.1) <= TERRITORY_RADIUS);
    let provoked = animal.angry_for > 0.0
        || opening
        || trespass
        || (bold && (circling || distance <= woods::provoke_range(animal)));

    match animal.mind {
        // Mid-run: the burst is over, because `next_thought` is what
        // ends one. Whatever happens next, it has to stop first.
        Mind::Charge => {
            animal.mind = Mind::Recover;
            animal.charge_at = None;
            animal.next_thought = rng.range(RECOVER_SECONDS.0, RECOVER_SECONDS.1);
            animal.wants_yaw = facing;
        }
        // Blown, and deciding. Angry or crowded means going again.
        Mind::Recover if provoked => engage(animal, at, seen, world, rng),
        // Anything else: watch, unless there is a reason not to.
        _ if provoked => engage(animal, at, seen, world, rng),
        // **A pack that has found somebody walks round them**, on a ring out
        // of reach, waiting for an opening -- see `STALK_RADIUS`. Only a
        // pack: a lone wolf watches and follows, which is the rule a player
        // counts wolves by.
        _ if pack && animal.species.flanks() => {
            animal.target = Some(id);
            animal.flank_to = None;
            animal.mind = Mind::Wander;
            // Low, and everybody can see it. The ring has been walked since
            // `STALK_RADIUS` existed and nothing about the body said so: a
            // wolf circling a camp at nine blocks was drawn exactly as a wolf
            // trotting home, and the one warning a player got was the count
            // of wolves. See `protocol::Attitude::Stalking`.
            animal.attitude = primitive_shared::protocol::Attitude::Stalking;
            animal.wants_yaw = open_heading(world, animal, stalking(animal, at));
            // Often, for the reason the gull's circle is re-aimed every
            // tick: a ring made of long chords is a polygon.
            animal.next_thought = rng.range(0.4, 0.8);
        }
        _ => {
            animal.mind = Mind::Watch;
            animal.flank_to = None;
            animal.attitude = primitive_shared::protocol::Attitude::Alert;
            animal.next_thought = rng.range(0.6, 1.4);
            animal.wants_yaw = facing;
        }
    }
}

/// The heading that walks a ring of `STALK_RADIUS` round a person: along
/// it, bent in or out by how far off it the wolf is. Which way round is the
/// wolf's own, from its id, so a pack spreads round both sides rather than
/// filing round one.
pub(super) fn stalking(animal: &Animal, at: (f32, f32, f32)) -> f32 {
    ring_round(animal, at, STALK_RADIUS)
}

/// The heading that walks a ring of `radius` round `centre`: `stalking`'s
/// ring, and the one a night hunter walks round the edge of a fire's light
/// (`FIRE_EDGE`). One function, so the two rings bend in and out the same
/// way and a wolf does not change its gait between a person and a camp.
pub(super) fn ring_round(animal: &Animal, centre: (f32, f32, f32), radius: f32) -> f32 {
    let (dx, dz) = (animal.at().0 - centre.0, animal.at().2 - centre.2);
    let distance = dx.hypot(dz);
    let around = dz.atan2(dx);
    let hand = if animal.id.is_multiple_of(2) { 1.0 } else { -1.0 };
    let bend = ((distance - radius) / radius).clamp(-0.9, 0.9);
    around + hand * (std::f32::consts::FRAC_PI_2 + bend)
}

/// Comes at a person: straight in, or round the side first.
///
/// A boar, a lone wolf, a wolf that has been hit, and the *first* wolf
/// of a pack all charge (see `start_charge`). The second wolf of a pack
/// -- the one with the higher id, so the choice is stable and nobody
/// waits for anybody -- works round to the side opposite its packmate
/// before it does, one arc per thought, and commits once it is there.
/// See `flank` for what that buys.
pub(super) fn engage(
    animal: &mut Animal,
    at: (f32, f32, f32),
    seen: &Neighbours,
    world: &dyn BlockWorld,
    rng: &mut Rng,
) {
    if let Some((heading, toward)) = flank(animal, at, seen) {
        animal.flank_to = Some(toward);
        animal.charge_at = None;
        animal.mind = Mind::Chase;
        animal.wants_yaw = open_heading(world, animal, heading);
        // Often, for the reason a chase re-aims often: an arc that was
        // corrected once a second would be a polygon.
        animal.next_thought = rng.range(0.25, 0.4);
        return;
    }
    start_charge(animal, at, pack_lane(animal, seen), rng);
}

/// The heading a circling wolf takes next and the bearing it is working
/// round to, or `None` if it is in position and should come in.
///
/// **So that facing one wolf puts your back to the other.** A pack that
/// arrived from one direction, however well fanned out, was a pack you
/// could back against a rock and swing at; the whole of what makes two
/// wolves worse than one is that they are not in the same place. So the
/// second wolf's target is the point on a circle of `CIRCLE_RADIUS`
/// round you that is opposite where its packmate is, and it gets there
/// by going *round* -- at most a radian of arc per thought, always the
/// short way -- rather than through you, which is what steering straight
/// at the far point would have meant.
///
/// Only the follower flanks (the lower id leads and charges straight),
/// only while the mate is in sight, and never once it has been hit: a
/// wolf that is angry comes straight, which is nerve, and a pair that
/// each tried to get behind the other would orbit you for ever, which
/// is the failure the id rule exists to prevent. The side is chosen
/// once per engagement -- see `Animal::flank_to` for the oscillation
/// that choosing it every thought produced.
pub(super) fn flank(animal: &Animal, at: (f32, f32, f32), seen: &Neighbours) -> Option<(f32, f32)> {
    use std::f32::consts::PI;
    // A pair of lions works round you the way a pair of wolves does
    // (`Species::flanks`); two boars are two charges.
    if !animal.species.flanks() || animal.angry_for > 0.0 {
        return None;
    }
    let (mate, mate_at) = seen.packmate?;
    if animal.id < mate {
        return None;
    }
    let mine = (animal.at().2 - at.2).atan2(animal.at().0 - at.0);
    let opposite = animal.flank_to.unwrap_or_else(|| {
        (mate_at.2 - at.2).atan2(mate_at.0 - at.0) + PI
    });
    let delta = (opposite - mine).rem_euclid(2.0 * PI);
    let delta = if delta > PI { delta - 2.0 * PI } else { delta };
    if delta.abs() <= FLANK_TOLERANCE {
        return None;
    }
    // A short arc per thought, and a shorter one from inside the
    // circle. The chord of a long arc passes well inside the circle --
    // a radian at five blocks dips to four and a half, and a wolf still
    // turning from a random facing dips further -- and a wolf that cut
    // to three blocks was a wolf that ran through the player it was
    // meant to be going round. From inside, most of the step is spent
    // getting back out to the ring.
    let (dx, dz) = (animal.at().0 - at.0, animal.at().2 - at.2);
    let inside = (dx * dx + dz * dz).sqrt() < CIRCLE_RADIUS - 1.0;
    let arc = if inside { 0.3 } else { 0.6 };
    let bearing = mine + delta.clamp(-arc, arc);
    let (sin, cos) = bearing.sin_cos();
    let aim = (at.0 + cos * CIRCLE_RADIUS, at.2 + sin * CIRCLE_RADIUS);
    Some((
        (aim.1 - animal.at().2).atan2(aim.0 - animal.at().0),
        opposite,
    ))
}

/// A wounded wolf keeps its distance and keeps you in sight.
///
/// Three bands round `SHADOW_DISTANCE`: too near and it runs -- a short
/// run, not a bolt, because it is putting a few blocks between you and
/// not leaving; too far and it walks after you; in between it stands
/// and faces you. The grudge and any charge in progress go, so a wolf
/// at five health is a wolf that has stopped coming, and the quarry
/// goes too, because a wolf that is watching you is not eating.
///
/// What this replaces is `bolt`, which is what a beaten boar does and
/// what a beaten wolf did: it ran, was out of awareness in three
/// seconds, and the night was over. A wolf that leaves is a wolf you
/// beat; one that shadows is one you have to *deal* with -- go home,
/// light a fire, or turn and finish it while it is slow.
pub(super) fn shadow(animal: &mut Animal, world: &dyn BlockWorld, facing: f32, distance: f32, rng: &mut Rng) {
    animal.angry_for = 0.0;
    animal.charge_at = None;
    animal.flank_to = None;
    animal.quarry = None;
    if distance < SHADOW_DISTANCE * 0.75 {
        animal.mind = Mind::Flee;
        animal.wants_yaw = open_heading(world, animal, facing + std::f32::consts::PI);
        animal.next_thought = 0.6;
    } else if distance > SHADOW_DISTANCE * 1.33 {
        animal.mind = Mind::Wander;
        animal.wants_yaw = open_heading(world, animal, facing);
        animal.next_thought = rng.range(0.5, 1.2);
    } else {
        animal.mind = Mind::Watch;
        animal.wants_yaw = facing;
        animal.next_thought = rng.range(0.6, 1.4);
    }
}

/// Which side of the line this animal takes when it charges.
///
/// **Zero unless it is in a pack.** Three wolves that all run down the
/// same line arrive nose to tail, which looks like one animal with a
/// rendering fault and which a player can hold off in a doorway for
/// ever; so each takes a fixed side, from its own id, and they fan out
/// across the front.
///
/// A boar gets nothing, and neither does a wolf on its own. The offset
/// is a *miss* when there is nobody else to make it worth having: the
/// gore arc is sixty degrees off the nose, and a charge aimed two metres
/// to one side of a person arrives with its flank forward. That is
/// exactly the bug this function exists to have prevented -- the first
/// version gave every charge a lane and the boar stopped being able to
/// hit anybody at all.
pub(super) fn pack_lane(animal: &Animal, seen: &Neighbours) -> f32 {
    if !animal.species.is_predator() || seen.company == 0 {
        return 0.0;
    }
    match animal.id % 3 {
        0 => 0.0,
        1 => PACK_SPREAD,
        _ => -PACK_SPREAD,
    }
}

/// Commits to a run at a patch of ground.
///
/// **Past** the player rather than at them, because that is what a
/// charge is: an animal that stops exactly where you were standing has
/// aimed at you, and one that runs through the spot has aimed at the
/// spot. The overshoot is also what gives the player the half second on
/// the far side of it in which nothing at all is coming at them.
pub(super) fn start_charge(animal: &mut Animal, at: (f32, f32, f32), lane: f32, rng: &mut Rng) {
    let (dx, dz) = (at.0 - animal.at().0, at.2 - animal.at().2);
    let length = (dx * dx + dz * dz).sqrt().max(0.001);
    // Sideways is the line turned a quarter, which is `(-dz, dx)`
    // normalised. See `pack_lane` for who gets a non-zero one -- and note
    // that a lone animal gets zero, because a charge aimed two metres to
    // the left of a player is a charge that misses.
    let (side_x, side_z) = (-dz / length * lane, dx / length * lane);
    // In position, or never needed one: the next engagement picks its
    // own side.
    animal.flank_to = None;
    animal.charge_at = Some((
        at.0 + dx / length * CHARGE_OVERSHOOT + side_x,
        at.2 + dz / length * CHARGE_OVERSHOOT + side_z,
    ));
    animal.wants_yaw = dz.atan2(dx);
    animal.mind = Mind::Charge;
    animal.next_thought = rng.range(CHARGE_SECONDS.0, CHARGE_SECONDS.1);
}

pub(super) fn gore(
    animal: &mut Animal,
    players: &[(primitive_shared::protocol::PlayerId, (f32, f32, f32))],
    guards: &[(PlayerId, f32)],
    dt: f32,
) -> Option<Blow> {
    animal.gore_cooldown = (animal.gore_cooldown - dt).max(0.0);
    // A stunned animal strikes nobody. See `wounds`.
    if !animal.fights() || animal.gore_cooldown > 0.0 || wounds::dazed(animal) {
        return None;
    }
    // **A snake bites in its strike and nowhere else** (`snakes::strike`, the
    // one place a snake is put in `Charge`). A cobra rearing at somebody has
    // them as its `target` for the whole of its hood, and a python has the
    // one in its coils; asked only for a target, this bit a person a stride
    // from a cobra 0.4 s after the hood went up -- not the `COBRA_PATIENCE`
    // the guide promises for backing off -- and two full venoms landed in
    // five seconds. See `a_cobra_lets_a_person_who_backs_off_at_the_hood_go`.
    if animal.species.is_snake() && animal.mind != Mind::Charge {
        return None;
    }
    let target = animal.target?;
    let (_, at) = target_copy(players, target, animal.position.0, |&(id, at)| (id, at.0))?;
    let (dx, dy, dz) = (
        at.0 - animal.at().0,
        at.1 - animal.at().1,
        at.2 - animal.at().2,
    );
    if dx * dx + dy * dy + dz * dz > GORE_RANGE * GORE_RANGE {
        return None;
    }
    // **In front of it.** A boar gores with its tusks, and the tusks are
    // at the end with the face on it.
    //
    // Without this a boar that has charged past you keeps hitting you
    // with its backside for as long as you stand behind it, which is
    // both absurd to watch and impossible to answer: the whole reason a
    // charge overshoots is to give the player a moment on the far side
    // of it, and a rear-facing hitbox takes that moment away again.
    let (facing_x, facing_z) = animal.yaw.sin_cos();
    let flat = (dx * dx + dz * dz).sqrt().max(1e-4);
    let ahead = (dx * facing_z + dz * facing_x) / flat;
    // **...and aimed, and settled.** In front used to be `GORE_ARC`, sixty
    // degrees, and that is wide enough that a boar swinging round to face
    // you landed the blow as its nose passed the edge of it: the gore came
    // off the side of a turn, which is the owner's "it strikes while it is
    // still turning, like a robot". Now it has to have come round to you
    // (`STRIKE_AIM`) and stopped coming round (`STRIKE_SETTLED`) -- which
    // also gives the person beside a turning boar the moment the turn
    // takes, to hit it or to go.
    if ahead < STRIKE_AIM.cos() || animal.turn_rate.abs() > STRIKE_SETTLED {
        return None;
    }
    // **Not into the face of a raised shield**, for the animals that go
    // round: it turns to circle to the open side and bites when it is
    // there. See `wounds::circles_the_guard`.
    if let Some(heading) = wounds::circles_the_guard(animal, guards, target, *at) {
        animal.wants_yaw = heading;
        animal.mind = Mind::Chase;
        animal.next_thought = animal.next_thought.min(0.35);
        return None;
    }
    // ...and a foreleg that has been struck is slower to strike again.
    animal.gore_cooldown = GORE_INTERVAL * wounds::strike_interval(animal);
    if animal.species == Species::Wolf {
        animal.biting_player = Some(target);
        animal.next_thought = 0.0;
        animal.charge_at = None;
    }
    Some(Blow {
        victim: target,
        damage: animal.species.damage() * youth::strength(animal.growth),
        species: animal.species,
        from: animal.at(),
    })
}

/// A hunter's bite on the animal it is chasing, if it has caught up.
///
/// The same three questions `gore` asks about a player -- in range, in
/// front, and off cooldown -- against the animal it is hunting instead.
/// It shares the cooldown with `gore` deliberately: a wolf has one set
/// of teeth, and one that could bite a deer and a person in the same
/// tick would be two wolves.
pub(super) fn bite(animal: &mut Animal, seen: &Neighbours) -> Option<Bite> {
    // A dazed hunter can't strike a player; prey already within reach
    // shouldn't still take damage from the same motionless jaws.
    if animal.gore_cooldown > 0.0 || wounds::dazed(animal) {
        return None;
    }
    let quarry = animal.quarry?;
    let (id, at) = seen.quarry?;
    if id != quarry {
        return None; // it has lost the one it was after
    }
    let (dx, dy, dz) = (
        at.0 - animal.at().0,
        at.1 - animal.at().1,
        at.2 - animal.at().2,
    );
    if dx * dx + dy * dy + dz * dz > BITE_RANGE * BITE_RANGE {
        return None;
    }
    // In front of it, for the reason a gore has to be: an animal that
    // bites with its hindquarters is an animal that cannot be escaped by
    // getting behind it.
    let (facing_x, facing_z) = animal.yaw.sin_cos();
    let flat = (dx * dx + dz * dz).sqrt().max(1e-4);
    if (dx * facing_z + dz * facing_x) / flat < GORE_ARC {
        return None;
    }
    animal.gore_cooldown = GORE_INTERVAL;
    Some(Bite {
        at: quarry,
        by: animal.id,
        // A fox has no blow for a person (`Species::damage` is nought) and
        // jaws for a hare: see `woods::FOX_BITE`.
        // ...and a snake swallows what it bites (`snakes::prey_bite`).
        damage: if animal.species == Species::Fox {
            woods::FOX_BITE
        } else if animal.species.is_snake() {
            snakes::prey_bite(animal.species)
        } else {
            animal.species.damage()
        },
        from: animal.at(),
    })
}

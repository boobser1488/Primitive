//! The water's animals: where fish are made, how deep they want to be,
//! how a school keeps together, and how a fish swims.
//!
//! They have their own spawner and their own idea of up and down,
//! because the rest of the herd lives on a floor and a fish lives in a
//! column.

use super::*;

// ---- the water's animals ----

/// Nearest a school is put down from a player, in blocks.
///
/// Close enough to be inside the underwater fog's eighteen blocks at the
/// far end of the range, far enough that nothing appears in front of a
/// swimmer's mask.
pub(super) const FISH_SPAWN_MIN: f32 = 10.0;
/// ...and furthest. Well inside `SPAWN_MIN` of the land's, because the
/// land's is chosen against a horizon and this one against a fog.
pub(super) const FISH_SPAWN_MAX: f32 = 36.0;
/// Beyond this from every player a swimmer is forgotten. See
/// `forget_the_distant`.
pub(super) const FISH_DESPAWN_DISTANCE: f32 = 64.0;
/// How many places `populate_water` looks for water on one call. See the
/// note there.
pub(super) const WATER_LOOKS: usize = 4;
/// How far round the first fish the rest of a school is put.
pub(super) const SCHOOL_SPREAD: f32 = 2.5;
/// How far from the middle of its school a fish drifts before it turns
/// back toward it. Tighter than a herd's `HERD_COMFORT`: a school is a
/// knot, and one spread across a reef reads as fish that happen to be near
/// each other.
pub(super) const SCHOOL_COMFORT: f32 = 2.5;
/// How far above the floor and below the surface a swimming body keeps.
pub(super) const SWIM_MARGIN: f32 = 0.15;
/// How fast a fish changes depth, in blocks a second, at most.
pub(super) const SWIM_CLIMB: f32 = 1.2;

/// How many blocks of water a kind wants over its floor before it will be
/// put in it.
///
/// Two for a school, which is a pond or a river; eight for a cod, which is
/// the sea past the surf -- and the reason a cod is worth diving for is
/// that it is down there.
pub(super) fn needs_depth(species: Species) -> f32 {
    match species {
        Species::Cod => 8.0,
        // **A pike wants a lake and not a ditch.** Three blocks is the
        // difference between water a player waded across on the way here
        // and water they have to swim in, and the best single catch in
        // fresh water should be in the second kind. It is also what stops
        // the pond somebody dug behind their house from being a pike farm:
        // dig it deep and it is a pike farm they earned.
        Species::Pike => 3.0,
        // Everything else swims in anything it fits in: a trout in a river
        // two deep is a trout where trout are.
        _ => 2.0,
    }
}

/// The band of heights a swimmer's feet may be at in a column of water,
/// floor to surface. A cod keeps to the bottom third of it.
pub(super) fn swimming_band(species: Species, floor: f32, surface: f32) -> (f32, f32) {
    let bottom = floor + SWIM_MARGIN;
    let top = surface - species.height() - SWIM_MARGIN;
    let third = (surface - floor) / 3.0;
    match species {
        Species::Cod => (bottom, top.min(bottom + third)),
        // **A shoal is at the top of the water and that is how it is
        // caught.** The cod's rule upside down: a herring within a spear's
        // length of the surface is a fish somebody standing chest-deep in
        // the sea can reach, which is the whole reason the shallow sea is
        // worth wading into on the first evening. A pike lies near the bed
        // among the weed, and is found by going down for it.
        Species::Herring => (bottom.max(top - third), top),
        Species::Pike => (bottom, top.min(bottom + third * 1.5)),
        _ => (bottom, top),
    }
}

/// Is every cell this body overlaps water, and is its top under the surface?
///
/// **The swimmer's `fits`.** `swim` refuses any move that makes this false,
/// which is the whole of why a fish never leaves the water: not a decision
/// it makes, a thing its body cannot do. Unloaded cells are not water, for
/// `fits`'s safe-way-round reason.
pub(super) fn in_water(world: &dyn BlockWorld, feet: (f64, f64, f64), species: Species) -> bool {
    let half = f64::from(species.width() * 0.5);
    let top = feet.1 as f32 + species.height();
    let (x0, x1) = ((feet.0 - half).floor() as i32, (feet.0 + half).floor() as i32);
    let (z0, z1) = ((feet.2 - half).floor() as i32, (feet.2 + half).floor() as i32);
    let (y0, y1) = ((feet.1 as f32).floor() as i32, (top - 1e-3).floor() as i32);
    if y0 < 0 || y1 + 1 >= CHUNK_SIZE_Y as i32 {
        return false;
    }
    for z in z0..=z1 {
        for x in x0..=x1 {
            for y in y0..=y1 {
                if !world.block(x, y, z).is_some_and(is_liquid) {
                    return false;
                }
            }
            // The top of the body under the water's own surface, which in
            // the top cell of a column is short of the top of the cell
            // (`fluid::SURFACE_DROP`): a fin standing out of the sea is a
            // fish on the surface, and the next step is a fish in the air.
            let (Some(cell), Some(above)) = (world.block(x, y1, z), world.block(x, y1 + 1, z)) else {
                return false;
            };
            if !primitive_shared::fluid::covers_with_above(cell, above, top - y1 as f32) {
                return false;
            }
        }
    }
    true
}

/// The water a point is in, as (floor, surface): the y of the first cell
/// of it and the height its top is drawn at. `None` if the point is not in
/// water or the column runs into an unloaded cell.
pub(super) fn water_column(world: &dyn BlockWorld, x: f32, y: f32, z: f32) -> Option<(f32, f32)> {
    let (bx, by, bz) = (x.floor() as i32, y.floor() as i32, z.floor() as i32);
    if !is_liquid(world.block(bx, by, bz)?) {
        return None;
    }
    let mut floor = by;
    while floor > 0 && is_liquid(world.block(bx, floor - 1, bz)?) {
        floor -= 1;
    }
    let mut top = by;
    while top + 1 < CHUNK_SIZE_Y as i32 && is_liquid(world.block(bx, top + 1, bz)?) {
        top += 1;
    }
    let above = world.block(bx, top + 1, bz).unwrap_or(primitive_shared::types::BLOCK_AIR);
    let surface = top as f32 + primitive_shared::fluid::surface_height_with_above(world.block(bx, top, bz)?, above);
    Some((floor as f32, surface))
}

/// The top cell of the water under a point, looking down through air.
///
/// Stops at the first cell that is neither air nor water: a school is not
/// put in a cave pool under a hill because the spawner saw through the
/// hill. Forty-eight cells at most, for the reason `surface_under` is
/// bounded.
pub(super) fn water_surface_under(world: &dyn BlockWorld, x: f32, from_y: f32, z: f32) -> Option<i32> {
    let (bx, bz) = (x.floor() as i32, z.floor() as i32);
    let start = (from_y.floor() as i32).min(CHUNK_SIZE_Y as i32 - 1);
    for y in ((start - 48).max(1)..=start).rev() {
        let here = world.block(bx, y, bz)?;
        if is_liquid(here) {
            return Some(y);
        }
        if !primitive_shared::types::is_air(here) {
            return None;
        }
    }
    None
}

/// The nearest heading to `wanted` a swimmer can take and still be in water
/// a body's length on, if there is one.
///
/// **The shore is a wall to a fish**, and this is `steer_around` for it:
/// eight probes rather than `open_heading`'s footing test, because what a
/// fish asks of the way ahead is not "could I stand there" but "is it sea".
pub(super) fn open_water_heading(world: &dyn BlockWorld, animal: &Animal, wanted: f32) -> Option<f32> {
    const HEADINGS: usize = 8;
    let reach = animal.species.length().max(1.0);
    let mut best: Option<(f32, f32)> = None;
    for point in 0..HEADINGS {
        let yaw = wanted + point as f32 / HEADINGS as f32 * std::f32::consts::TAU;
        let (sin, cos) = yaw.sin_cos();
        let at = (animal.at().0 + cos * reach, animal.at().1, animal.at().2 + sin * reach);
        if !fits(world, primitive_shared::geometry::wide(at), animal.frame()) || !in_water(world, primitive_shared::geometry::wide(at), animal.species) {
            continue;
        }
        let off = (yaw - wanted).rem_euclid(std::f32::consts::TAU);
        let off = off.min(std::f32::consts::TAU - off);
        if best.is_none_or(|(_, least)| off < least) {
            best = Some((yaw, off));
        }
    }
    best.map(|(yaw, _)| yaw.rem_euclid(std::f32::consts::TAU))
}

/// What a fish decides, at most every second or so.
///
/// **A school is three rules**, and each is one a herd already has, said
/// under water:
///
/// * *Somebody close is somebody to leave.* No line of sight: water is as
///   murky one way as the other, and `Species::awareness` is already short
///   enough to be the fog. The bolt sets `target`, which is what makes the
///   rest of the school see it bolt (`survey`'s alarm), so a school
///   scatters as one rather than a fish at a time.
/// * *A fish away from its school turns back to it* (`SCHOOL_COMFORT`).
/// * *Otherwise it drifts*, and now and then picks another depth in the
///   column it is in -- which is what makes a school over a reef rise and
///   fall rather than slide along one plane.
///
/// What it deliberately does not do is feed, drink, rest at night or
/// remember where it was speared. Each is a rule the land animals earned by
/// making a decision for a player; a fish that did them would be a longer
/// file and the same fish.
pub(super) fn think_fish(
    animal: &mut Animal,
    players: &[(PlayerId, (f32, f32, f32))],
    seen: &Neighbours,
    world: &dyn BlockWorld,
    rng: &mut Rng,
    dt: f32,
) {
    let fleeing = animal.mind == Mind::Flee;
    if fleeing {
        animal.stamina = (animal.stamina - dt).max(0.0);
    } else {
        animal.stamina = (animal.stamina + dt * STAMINA_RECOVERS).min(animal.species.stamina_seconds());
    }
    // A school's panic does not wait for a thought, for the herd's reason.
    if !fleeing {
        if let Some(heading) = seen.alarm {
            animal.mind = Mind::Flee;
            animal.next_thought = FLEE_SECONDS * 0.6;
            animal.wants_yaw = open_water_heading(world, animal, heading).unwrap_or(heading);
            return;
        }
    }
    animal.next_thought -= dt;
    if animal.next_thought > 0.0 {
        return;
    }
    animal.next_thought = rng.range(0.6, 1.4);
    animal.drift = rng.range(-0.4, 0.4);

    let middle = (
        animal.at().0,
        animal.at().1 + animal.species.height() * 0.5,
        animal.at().2,
    );
    let nearest = players
        .iter()
        .map(|&(id, at)| {
            // The player's middle, not their feet: a swimmer is a body in
            // the water, and a fish below one is near its chest.
            let body = (at.0, at.1 + 0.9, at.2);
            let (dx, dy, dz) = (body.0 - middle.0, body.1 - middle.1, body.2 - middle.2);
            (id, body, (dx * dx + dy * dy + dz * dz).sqrt())
        })
        .min_by(|a, b| a.2.total_cmp(&b.2))
        .filter(|&(_, _, distance)| distance <= animal.species.awareness());
    let column = water_column(world, middle.0, middle.1, middle.2);

    if let Some((id, at, _)) = nearest {
        animal.target = Some(id);
        animal.mind = Mind::Flee;
        animal.next_thought = FLEE_SECONDS * 0.6;
        let away = (animal.at().2 - at.2).atan2(animal.at().0 - at.0);
        animal.wants_yaw = open_water_heading(world, animal, away).unwrap_or(away);
        // ...and away in depth as well: down from somebody above it, up
        // from somebody on the bottom. The band keeps it in the water.
        if let Some((floor, surface)) = column {
            let (bottom, top) = swimming_band(animal.species, floor, surface);
            let wanted = if at.1 > middle.1 { animal.at().1 - 1.5 } else { animal.at().1 + 1.5 };
            animal.swim_depth = wanted.clamp(bottom, top.max(bottom));
        }
        return;
    }

    animal.target = None;
    let to_school = seen.centre.and_then(|(cx, cz)| {
        let (dx, dz) = (cx - animal.at().0, cz - animal.at().2);
        (dx * dx + dz * dz > SCHOOL_COMFORT * SCHOOL_COMFORT).then(|| dz.atan2(dx))
    });
    match to_school {
        Some(heading) => {
            animal.mind = Mind::Wander;
            animal.wants_yaw = heading;
        }
        None if rng.chance(0.2) => animal.mind = Mind::Idle,
        None => {
            animal.mind = Mind::Wander;
            animal.wants_yaw = (animal.wants_yaw + rng.range(-0.9, 0.9)).rem_euclid(std::f32::consts::TAU);
        }
    }
    if let Some((floor, surface)) = column {
        let (bottom, top) = swimming_band(animal.species, floor, surface);
        if top >= bottom && rng.chance(0.35) {
            animal.swim_depth = rng.range(bottom, top);
        }
    }
}

/// One tick of a swimming body.
///
/// `walk` with the ground taken out: the same turn rate, the same easing
/// toward a wanted velocity, the same collider -- and in place of gravity a
/// depth it is pulled toward (`Animal::swim_depth`), in place of a cliff
/// check the edge of the water (`in_water`). A move that would leave the
/// water is not taken, and the fish turns along the shore instead.
///
/// **Out of the water, gravity**, and no swimming: a fish on a bank lies
/// where it fell. See `gasp` for what that costs it.
pub(super) fn swim(animal: &mut Animal, world: &dyn BlockWorld, dt: f32) {
    let wet = in_water(world, animal.position, animal.species);
    let mut wanted = match animal.mind {
        Mind::Flee => animal.species.run_speed(),
        Mind::Wander => animal.species.walk_speed(),
        _ => 0.0,
    };
    if animal.stamina <= 0.0 {
        wanted *= BLOWN_SPEED;
    }
    wanted *= animal.pace;
    if !wet {
        wanted = 0.0;
    }

    if animal.mind == Mind::Wander {
        animal.wants_yaw = (animal.wants_yaw + animal.drift * dt).rem_euclid(std::f32::consts::TAU);
    }
    let agility = nimbleness(animal.species);
    let urgency = if animal.mind == Mind::Flee { 1.4 } else { 1.0 };
    animal.yaw = turn_towards(animal.yaw, animal.wants_yaw, TURN_RATE * agility * urgency * dt);

    let (sin, cos) = animal.yaw.sin_cos();
    let rate = (ACCELERATION * dt).min(1.0);
    animal.velocity.0 += (cos * wanted - animal.velocity.0) * rate;
    animal.velocity.2 += (sin * wanted - animal.velocity.2) * rate;
    if wanted == 0.0 {
        let creep = animal.velocity.0 * animal.velocity.0 + animal.velocity.2 * animal.velocity.2;
        if creep < STANDING_STILL * STANDING_STILL {
            animal.velocity.0 = 0.0;
            animal.velocity.2 = 0.0;
        }
    }
    if wet {
        let toward = ((animal.swim_depth - animal.at().1) * 2.0).clamp(-SWIM_CLIMB, SWIM_CLIMB);
        animal.velocity.1 += (toward - animal.velocity.1) * rate;
    } else {
        animal.velocity.1 = (animal.velocity.1 + GRAVITY * dt).max(TERMINAL_VELOCITY);
    }

    // Vertical first, as `walk` does it.
    if animal.velocity.1 != 0.0 {
        let try_y = (animal.position.0, animal.position.1 + f64::from(animal.velocity.1 * dt), animal.position.2);
        let allowed = fits(world, try_y, animal.frame()) && (!wet || in_water(world, try_y, animal.species));
        if allowed {
            animal.position = try_y;
            animal.on_ground = false;
        } else {
            if !wet && animal.velocity.1 < 0.0 {
                animal.on_ground = true;
                animal.position.1 = resting_height(world, animal.position, try_y.1, animal.frame());
            }
            animal.velocity.1 = 0.0;
            // The floor or the surface said no: the depth it was making for
            // is on the other side of it, and holding it would push against
            // the edge for ever.
            if wet {
                animal.swim_depth = animal.at().1;
            }
        }
    }

    for (dx, dz) in [(animal.velocity.0 * dt, 0.0), (0.0, animal.velocity.2 * dt)] {
        if dx == 0.0 && dz == 0.0 {
            continue;
        }
        let want = (animal.position.0 + f64::from(dx), animal.position.1, animal.position.2 + f64::from(dz));
        if fits(world, want, animal.frame()) && in_water(world, want, animal.species) {
            animal.position = want;
            continue;
        }
        // The edge of the water or a rock in it. Turn along it now rather
        // than nosing at it until the next thought -- `steer_around`'s
        // lesson, for the same reason.
        animal.velocity.0 = 0.0;
        animal.velocity.2 = 0.0;
        if let Some(open) = open_water_heading(world, animal, animal.wants_yaw) {
            animal.wants_yaw = open;
        } else {
            animal.wants_yaw = (animal.wants_yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU);
        }
        break;
    }
    animal.fall_peak_y = None;
}

//! **What of an animal an arrow can go into**: the boxes its drawn model is
//! made of, rather than the one box that holds them all.
//!
//! «Стрелы висят в воздухе возле оленя.» An arrow was tested against
//! `Species::half_extents` -- the symmetric box blows are aimed and checked
//! with -- and stopped where it met that box. For a deer that box is 10 by 32
//! by 38 sixteenths and the body in it 8 by 8 by 18: nine tenths of it is air
//! over the back up to the antlers, under the belly between the legs, behind
//! the tail and before the chest. An arrow through any of that stopped in the
//! air, and then rode along beside the deer for as long as it lived. Even one
//! square on the flank stopped a sixteenth short of the hide, with no bite
//! into it, so the whole shaft was drawn outside the animal.
//!
//! So a flight is tested against these boxes ([`meets`]), and the point goes
//! [`crate::archery::BITES_IN`] past where it met them ([`bitten`]) --
//! the same depth it goes into a log. An arrow through the air beside a
//! deer's legs flies on, as it would.
//!
//! **The table is the model.** `flesh_lumps.rs` is written from
//! `assets/models/animals/*.bbmodel` by the client's
//! `animal_model::the_shared_flesh_is_the_model_that_is_drawn`, which fails
//! the build when the two differ and rewrites the table with
//! `FLESH_LUMPS_BLESS=1` -- the way `engine_gates/wire_bytes.txt` is kept.
//! Change an animal in Blockbench and the test says so; bless, and the
//! arrows go into the new shape.
//!
//! Rejected:
//! * **A smaller hit box.** Blows are aimed and validated with the hit box,
//!   and it has to hold the whole drawn animal or there is a part of it you
//!   can see and never strike (`the_shared_hit_box_is_the_model_that_is_drawn`).
//!   And no one box is a deer at any size: shrink it to the body and the
//!   legs and the head stop taking arrows; keep the legs and the air under
//!   the belly is back.
//! * **The server reading the `.bbmodel` files.** The rules crate does no
//!   I/O, the parser lives in the client, and a dedicated server would carry
//!   the client's assets to know where a deer is solid. The table is a few
//!   hundred numbers and a test keeps it honest.
//! * **Testing the arrow against the posed model, legs mid-stride.** The
//!   server does not know where a leg is in its swing -- the stride is the
//!   client's drawing -- and a leg is a sixteenth or two of the target. The
//!   boxes are the animal standing.

use crate::animals::Species;

/// One box of an animal's body: middle and half-size, in sixteenths, about
/// the animal's middle (the hit box's), as `(along, up, across)` -- along
/// positive toward the head, the frame `hit::animal_part` works in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lump {
    pub at: [f32; 3],
    pub half: [f32; 3],
}

/// A sixteenth, in blocks.
const SIXTEENTH: f64 = 1.0 / 16.0;

#[path = "flesh_lumps.rs"]
mod lumps;

/// How a carcass of each species is shifted once it is rolled onto its side
/// (`animal_model::fallen_pose`), in sixteenths, whole and with its first
/// cut made: written into the table beside the body, by the same test.
pub use lumps::LYING;

/// The boxes an arrow can go into on `species`, or `None` for a species the
/// table has not heard of -- which then takes arrows on its hit box, as every
/// animal did before (a new species added without a bless is not a species
/// arrows pass through).
pub fn lumps(species: Species) -> Option<&'static [Lump]> {
    let index = Species::ALL.iter().position(|&s| s == species)?;
    lumps::LUMPS.get(index).copied().filter(|l| !l.is_empty())
}

/// ...and on the wing: a bird's spread wings instead of its folded ones
/// (`Gait::Wing`, drawn while `Attitude::Flying`), the same as standing for
/// everything else.
///
/// «Двенадцать стрел в чайку в воздухе, и ни одна не вошла.» The standing
/// body is what a gull is on the ground -- a hand long, its wings folded to
/// five sixteenths across -- and on the wing it is two blocks from tip to
/// tip. Shot from below, an arrow through the spread wing a player saw went
/// through air where the table had nothing.
pub fn lumps_aloft(species: Species) -> Option<&'static [Lump]> {
    let index = Species::ALL.iter().position(|&s| s == species)?;
    lumps::LUMPS_ALOFT.get(index).copied().filter(|l| !l.is_empty()).or_else(|| lumps(species))
}

/// Where a segment of a flight first meets the body of `species` standing at
/// `centre` facing `yaw`, as a share of the segment (0..1). `half` is the
/// animal's hit box as the server has it (`(across, up, along)`): a young
/// one's is smaller (`youth::size`), and its body shrinks with it, axis by
/// axis, the way the client draws it.
pub fn meets(
    species: Species,
    from: (f64, f64, f64),
    to: (f64, f64, f64),
    centre: (f64, f64, f64),
    yaw: f32,
    half: (f32, f32, f32),
) -> Option<f32> {
    meets_posed(species, from, to, centre, yaw, half, false)
}

/// `meets`, with a bird's wings spread if it is `aloft` (`lumps_aloft`).
pub fn meets_posed(
    species: Species,
    from: (f64, f64, f64),
    to: (f64, f64, f64),
    centre: (f64, f64, f64),
    yaw: f32,
    half: (f32, f32, f32),
    aloft: bool,
) -> Option<f32> {
    let lumps = if aloft { lumps_aloft(species) } else { lumps(species) };
    let Some(lumps) = lumps else {
        return crate::archery::segment_meets_turned_box(from, to, centre, yaw, half);
    };
    let adult = species.half_extents();
    let grown = |now: f32, full: f32| if full > 1e-6 { f64::from(now / full) } else { 1.0 };
    let size = [grown(half.2, adult.2), grown(half.1, adult.1), grown(half.0, adult.0)];
    // Into the frame `archery::segment_meets_turned_box` turns into: x along,
    // z across. One turn of the two ends, then a plain box test per lump.
    let (sin, cos) = (-yaw).sin_cos();
    let local = |p: (f64, f64, f64)| {
        let (x, y, z) = ((p.0 - centre.0) as f32, (p.1 - centre.1) as f32, (p.2 - centre.2) as f32);
        (f64::from(x * cos - z * sin), f64::from(y), f64::from(x * sin + z * cos))
    };
    let (a, b) = (local(from), local(to));
    lumps
        .iter()
        .filter_map(|lump| {
            let edge = |axis: usize, sign: f64| (f64::from(lump.at[axis]) + sign * f64::from(lump.half[axis])) * SIXTEENTH * size[axis];
            let corner = |sign: f64| (edge(0, sign), edge(1, sign), edge(2, sign));
            crate::archery::segment_meets_box(a, b, corner(-1.0), corner(1.0))
        })
        .min_by(|x, y| x.total_cmp(y))
}

/// Where an arrow's point is, in the world, and which way its shaft points.
pub type Laid = ((f64, f64, f64), (f32, f32, f32));

/// **Where an arrow in a living animal is once it lies as a carcass**, and
/// which way its shaft points: the carcass in `cell`, lying along `quarter`
/// (`carcass::quarter_of`), with `stage` cuts made. `offset` and `heading`
/// are the arrow's in the living animal's turned frame, `(along, up,
/// across)` in blocks -- what `arrows::Where::InAnimal` keeps. `None` for an
/// arrow on the side it lies on: under the carcass, in the ground.
///
/// «Стрелы остаются на туше.» An arrow lodged in a deer used to fall out
/// onto the grass the moment it died, wherever it had been; the hunter
/// walked up to a carcass with nothing in it and a few shafts lying round
/// it. Now they are where they went in, on the side it lies with up.
///
/// The carcass is the living model rolled a quarter turn about its length,
/// its right side (+across) up, shifted by [`LYING`] so its torso lies on
/// the floor, and turned to its quarter about the middle of the cell's
/// floor -- `animal_model::build_fallen`, the same arithmetic in the same
/// order; `the_shared_carcass_lies_where_it_is_drawn` holds the two
/// together.
pub fn in_carcass(
    species: Species,
    stage: usize,
    offset: (f32, f32, f32),
    heading: (f32, f32, f32),
    cell: (i32, i32, i32),
    quarter: u8,
) -> Option<Laid> {
    let index = Species::ALL.iter().position(|&s| s == species)?;
    let shift = lumps::LYING.get(index)?[stage.min(1)];
    let shift = (f64::from(shift[0]) * SIXTEENTH, f64::from(shift[1]) * SIXTEENTH, f64::from(shift[2]) * SIXTEENTH);
    let (along, up, across) = (f64::from(offset.0), f64::from(offset.1), f64::from(offset.2));
    // Rolled: the model's (across, up, -along) goes to (-up, across, -along),
    // less the shift; then the model's -z is the way the carcass faces.
    let (fx, y, fz) = (along + shift.2, across - shift.1, -up - shift.0);
    let (hx, hy, hz) = (heading.0, heading.2, -heading.1);
    // **Under it**: a point in the ground, or a shaft that went in rising --
    // in through the flank it lies on, its feathers in the earth. The point
    // alone is not enough: the bite puts it inside the body, a hand above
    // the floor, whichever side it came in by.
    if y < 0.02 || hy > 0.25 {
        return None;
    }
    let (sin, cos) = f64::from(crate::carcass::lie_yaw(quarter)).sin_cos();
    let at = (
        f64::from(cell.0) + 0.5 + fx * cos - fz * sin,
        f64::from(cell.1) + y,
        f64::from(cell.2) + 0.5 + fx * sin + fz * cos,
    );
    let (sin, cos) = (sin as f32, cos as f32);
    Some((at, (hx * cos - hz * sin, hy, hx * sin + hz * cos)))
}

/// Where the point of an arrow that met a body at `at` going along `velocity`
/// comes to rest: [`crate::archery::BITES_IN`] further on. Without it the
/// point stood on the hide and the shaft was all outside it.
pub fn bitten(at: (f64, f64, f64), velocity: (f32, f32, f32)) -> (f64, f64, f64) {
    let speed = (velocity.0 * velocity.0 + velocity.1 * velocity.1 + velocity.2 * velocity.2).sqrt();
    if speed < 1e-3 {
        return at;
    }
    let bite = f64::from(crate::archery::BITES_IN / speed);
    (
        at.0 + f64::from(velocity.0) * bite,
        at.1 + f64::from(velocity.1) * bite,
        at.2 + f64::from(velocity.2) * bite,
    )
}

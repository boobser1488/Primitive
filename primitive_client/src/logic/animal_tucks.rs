//! **Where an animal's moving parts are drawn a fifth of a texel in**, so
//! a part that swings past a neighbour drawn flush with it never shares that
//! neighbour's plane.
//!
//! The report was "перекрывающиеся и дрожащие текстуры на 3D-моделях", and
//! the part of it a standing animal cannot show is the part a player watches.
//! A leg swings, a head nods and a tail swishes about the axis across the
//! animal, and a head turns to look about the upright: each keeps some of its
//! faces in the planes they were drawn in. Where the file draws one flush
//! with a neighbour that does not move with it -- a wolf's leg as wide as its
//! flank, a horse's neck as wide as its chest, a boar's head as wide as its
//! forelegs, a hare's cheek as high as its back -- the moving corner sweeps
//! into the neighbour along that plane, and over that patch two pictures sit
//! at one depth. The depth buffer picks a winner by rounding, differently at
//! every pixel and every frame, and the patch boils. 2606 such pairs over
//! the five gaits `model_overlap` first asked, in twenty-two species.
//!
//! **The settlement: every such face is drawn a fifth of a texel off the
//! plane while its part is moving** (`Part::tuck`, applied in
//! `animal_model::posed_local_glancing`). A fifth because the depth buffer
//! needs `animal_model::CLEARANCE`, 0.15 of a texel, to keep two surfaces
//! apart at sixty-four blocks; a fifth of a texel is an eightieth of a block,
//! which no silhouette at any distance a player stands from an animal shows.
//!
//! **Only while it moves**, and that is the whole reason this is not in the
//! model files. Swung by nothing, a part only *touches* its neighbours --
//! the rest pose is held to that (`model_overlap`) -- and a box standing a
//! fifth of a texel off the grid at rest is the sliver of a texel the
//! models were rebuilt to be rid of (`logic::voxel_grid`). A swung part is
//! turned off the grid anyway, so that is where the fifth goes; the moment
//! it is put back, so is the face.
//!
//! **How each is tucked, in order of preference**:
//!
//! * **A whole limb moved sideways** (`inward`; a negative amount is
//!   outward): every box hung from one hip moved together, so no texel of
//!   the leg is narrower than another and the joints down it still meet.
//!   Which way is whichever does not run the limb into something else --
//!   in toward the body where the body is wider, out where a belly or the
//!   other leg is in the way.
//! * **A part narrowed** (`narrow`), both sides in: a neck or a head as
//!   wide as the thing it rises from, which cannot be moved sideways off
//!   both of its planes at once.
//! * **One face** (`outer`, `top`, `bottom`, `front`, `back`): the side of a
//!   leg against a flank, the top of a cheek level with a back.
//!
//! **And a face that touches a part moving with it moves the joint, not
//! only itself.** A boar's ear tucked down from the level of its back would
//! open a fifth of a texel of sky between the ear and its tip; so the tip's
//! foot comes down with it (`bottom(-T)`). Standing a face *out* into such
//! a neighbour instead fights that neighbour along every side the two share
//! -- which the first table here did, to the tune of 495 new pairs.
//!
//! Rejected, both tried before this:
//!
//! * **A fifth of a texel in the model files.** Always there, so always off
//!   the grid -- at rest, close up, where a sliver shows -- and kept nowhere
//!   Blockbench would keep it: a `.bbmodel` box has no field for it, and the
//!   editor drops what it does not know the next time it saves.
//! * **An inset found from the model**: every moving face flush with a
//!   neighbour, pulled in by a rank. It took the count to 94 and broke
//!   silhouettes doing it: ranking several moving parts in one plane put a
//!   bear's cheek on the side of its head, and the insets between a spread
//!   wing's feathers opened gaps. Which face gives way, and which way, is a
//!   decision about the animal, and the table below is where it is made --
//!   by name, so a box renamed in Blockbench is caught by
//!   `every_tucked_part_is_in_its_model`.
//!
//! **What it does not settle**: at a full gallop the fore and hind leg of one
//! side pass through each other -- they are drawn in one column -- and for a
//! frame, at the angle where one's sole lies in the other's shin, two faces
//! square to different axes meet in one plane. That is legs crossing inside
//! each other, which no fifth of a texel undoes; `model_overlap` asks a walk
//! and a run, not the gallop.

use primitive_shared::animals::Species;
use primitive_shared::animals::Species::*;

/// Per face, in the mesher's order -- +Y, -Y, +X, -X, +Z, -Z -- in sixteenths:
/// how far inside its box the face is drawn while the part moves.
pub(crate) type Tuck = [f32; 6];

/// A fifth of a texel: past `animal_model::CLEARANCE` (0.15) with room for
/// the swing tilting the face a little off the plane it was drawn in.
const T: f32 = 0.2;

/// Which side of the animal a part is on, for the tucks that move it
/// sideways: `RIGHT` is +X.
const RIGHT: bool = true;
const LEFT: bool = false;

/// The whole part moved `by` toward the animal's middle (negative: away).
const fn inward(right: bool, by: f32) -> Tuck {
    if right {
        [0.0, 0.0, by, -by, 0.0, 0.0]
    } else {
        [0.0, 0.0, -by, by, 0.0, 0.0]
    }
}

/// Both sides in by `by` (negative: both out).
const fn narrow(by: f32) -> Tuck {
    [0.0, 0.0, by, by, 0.0, 0.0]
}

/// The side away from the animal's middle in by `by`.
const fn outer(right: bool, by: f32) -> Tuck {
    if right {
        [0.0, 0.0, by, 0.0, 0.0, 0.0]
    } else {
        [0.0, 0.0, 0.0, by, 0.0, 0.0]
    }
}

const fn top(by: f32) -> Tuck {
    [by, 0.0, 0.0, 0.0, 0.0, 0.0]
}

const fn bottom(by: f32) -> Tuck {
    [0.0, by, 0.0, 0.0, 0.0, 0.0]
}

/// The face toward the tail (+Z).
const fn back(by: f32) -> Tuck {
    [0.0, 0.0, 0.0, 0.0, by, 0.0]
}

/// The face toward the nose (-Z).
const fn front(by: f32) -> Tuck {
    [0.0, 0.0, 0.0, 0.0, 0.0, by]
}

/// Every tuck, by species and box name. A box named in several rows takes
/// all of them, added.
const TUCKS: &[(Species, &[&str], Tuck)] = &[
    // **Hare.** A head as wide as the body and a cheek as high as its back:
    // narrowed, and the cheek's top let down. The muzzle is as wide as the
    // forefeet are apart and hangs over them when it grazes, so it is
    // broadened instead -- the feet are already a fifth in from the chest.
    (Hare, &["head", "cheek"], narrow(T)),
    (Hare, &["muzzle"], narrow(-T)),
    (Hare, &["cheek"], top(T)),
    (Hare, &["foreleg right", "fore foot right"], outer(RIGHT, T)),
    (Hare, &["foreleg left", "fore foot left"], outer(LEFT, T)),
    // **Deer.** All four legs flush with the belly, and a fore and a hind
    // in one column: the forelegs a fifth in, the hind two. The foreleg's
    // front is flush with the body's and swings past it, so it stands a
    // fifth proud -- drawn back instead, it shortened the stride a test
    // measures (`legs_come_up_to_speed_rather_than_snapping_into_a_stride`)
    // past what that test calls a stride at all. The neck is as
    // wide as the withers and as high, the throat as high as the chest --
    // and the throat holds up the upper neck, so the joint between them
    // comes down with the throat's top.
    (Deer, &["foreleg right", "fore knee right", "fore cannon right", "fore hoof right"], inward(RIGHT, T)),
    (Deer, &["foreleg left", "fore knee left", "fore cannon left", "fore hoof left"], inward(LEFT, T)),
    (Deer, &["hind leg right", "hock right", "hind cannon right", "hind hoof right"], inward(RIGHT, 2.0 * T)),
    (Deer, &["hind leg left", "hock left", "hind cannon left", "hind hoof left"], inward(LEFT, 2.0 * T)),
    (Deer, &["foreleg left", "foreleg right"], front(-T)),
    // The raised thigh overlaps the rear face of the body in stance.
    (Deer, &["hind leg left", "hind leg right"], back(T)),
    (Deer, &["neck"], narrow(T)),
    (Deer, &["neck"], top(T)),
    (Deer, &["throat"], top(1.5 * T)),
    (Deer, &["neck upper"], bottom(-1.5 * T)),
    // **Boar.** The head is as wide as the forelegs are apart and grazes
    // between them, its jowl as wide as the belly and as low: narrowed and
    // lifted, and the jowl's top lifted with it so the two still meet. The
    // ears stand level with the back and the tips with the shoulders, so
    // both come down, the tip's foot with the ear's top. The forelegs go a
    // fifth out (the head is narrowed in), the hind a fifth in -- off the
    // rump and off the forelegs' column.
    (Boar, &["cheek", "head"], narrow(T)),
    (Boar, &["head"], bottom(T)),
    (Boar, &["cheek"], top(-T)),
    (Boar, &["ear left", "ear right"], top(T)),
    (Boar, &["eartip left", "eartip right"], top(T)),
    (Boar, &["eartip left", "eartip right"], bottom(-T)),
    (Boar, &["foreleg right", "fore cannon right", "fore hoof right"], inward(RIGHT, -T)),
    (Boar, &["foreleg left", "fore cannon left", "fore hoof left"], inward(LEFT, -T)),
    (Boar, &["hind leg right", "hind cannon right", "hind hoof right"], inward(RIGHT, T)),
    (Boar, &["hind leg left", "hind cannon left", "hind hoof left"], inward(LEFT, T)),
    // Keep the thigh over the cannon and below the belly as the foot lifts.
    (Boar, &["hind leg left", "hind leg right"], bottom(-T)),
    (Boar, &["hind cannon left", "hind cannon right"], top(T)),
    // **Wolf.** Every leg flush with the flank, and the belly against their
    // inner sides: the forelegs' outer side in, the hind legs a fifth out
    // (so the two pairs are not one column either). The neck's top is the
    // back's.
    (Wolf, &["foreleg right", "fore pastern right", "fore foot right"], outer(RIGHT, T)),
    (Wolf, &["foreleg left", "fore pastern left", "fore foot left"], outer(LEFT, T)),
    (Wolf, &["hind leg right", "hock right", "hind pastern right", "hind foot right"], inward(RIGHT, -T)),
    (Wolf, &["hind leg left", "hock left", "hind pastern left", "hind foot left"], inward(LEFT, -T)),
    (Wolf, &["neck"], top(T)),
    // **Sheep.** The curl of a horn hangs flush with the fleece at the
    // shoulder, its top level with it: in and down, the turn above it
    // reaching down to meet it. The forelegs are flush with the brisket's
    // wool and in one column with the hind: forelegs a fifth out, hind a
    // fifth in. The neck's top is the brisket's.
    (Sheep, &["horn right down tip", "horn right under tip"], outer(RIGHT, T)),
    (Sheep, &["horn left down tip", "horn left under tip"], outer(LEFT, T)),
    (Sheep, &["horn left down tip", "horn right down tip"], top(T)),
    (Sheep, &["horn left back tip", "horn right back tip"], bottom(-T)),
    (Sheep, &["foreleg right", "fore hoof right"], inward(RIGHT, -T)),
    (Sheep, &["foreleg left", "fore hoof left"], inward(LEFT, -T)),
    (Sheep, &["hind leg right", "hock right", "hind hoof right"], inward(RIGHT, T)),
    (Sheep, &["hind leg left", "hock left", "hind hoof left"], inward(LEFT, T)),
    (Sheep, &["neck"], top(T)),
    // **Bear.** The cheeks are as wide as the forelegs and come down past
    // them when it noses the ground: narrowed, and the forelegs a fifth out.
    // The hind legs a fifth in, off the rump and off the fore column, and
    // the hind paw's sole lifted, where at a stride it lies across the
    // fore paw's. Nothing else of the head is touched: narrowed by a fifth,
    // the cheek still stands a texel and four fifths proud of the skull --
    // where the inset found from the model had put it flush with the skull's
    // side, which read as a bear with no cheeks.
    (Bear, &["cheek"], narrow(T)),
    (Bear, &["foreleg right", "fore paw right", "fore claws right"], inward(RIGHT, -T)),
    (Bear, &["foreleg left", "fore paw left", "fore claws left"], inward(LEFT, -T)),
    (Bear, &["hind leg right", "hind paw right", "hind claws right"], inward(RIGHT, T)),
    (Bear, &["hind leg left", "hind paw left", "hind claws left"], inward(LEFT, T)),
    (Bear, &["hind paw left", "hind paw right"], bottom(T)),
    // **Fowl, duck and gull**: the legs flush with the body's sides, a tail
    // as wide as the body and a tail fan level with its own tip, a neck as
    // wide as the breast. The spread wing is not cut anywhere it meets
    // itself: the coverts' leading edge and the trailing feathers' back
    // edge are the only faces moved -- the coverts flush with the wing's
    // leading edge, the trailing edge flush with the body's tail end --
    // and every edge where one feather meets the next is left touching.
    (Fowl, &["leg right"], inward(RIGHT, T)),
    (Fowl, &["leg left"], inward(LEFT, T)),
    (Fowl, &["tail", "tail feathers"], narrow(T)),
    (Fowl, &["tail feathers"], top(T)),
    (Fowl, &["neck"], narrow(T)),
    (Fowl, &["wing left coverts", "wing right coverts"], front(T)),
    (Fowl, &["wing left trailing", "wing right trailing"], back(T)),
    (Duck, &["leg right"], inward(RIGHT, T)),
    (Duck, &["leg left"], inward(LEFT, T)),
    (Duck, &["tail", "tail feathers"], narrow(T)),
    (Duck, &["tail feathers"], top(T)),
    (Duck, &["neck"], narrow(T)),
    (Duck, &["wing left coverts", "wing right coverts"], front(T)),
    (Duck, &["wing left trailing", "wing right trailing"], back(T)),
    (Gull, &["leg right"], inward(RIGHT, T)),
    (Gull, &["leg left"], inward(LEFT, T)),
    (Gull, &["tail"], narrow(T)),
    (Gull, &["tail"], top(T)),
    (Gull, &["neck"], narrow(T)),
    (Gull, &["wing left coverts", "wing right coverts"], front(T)),
    (Gull, &["wing left trailing", "wing right trailing"], back(T)),
    // **Zebra and antelope**: the hind legs in one column with the fore, and
    // a belly against their inner sides: a fifth out. The zebra's neck is
    // as wide as its withers, and its tail's tuft swishes forward past a
    // belly as wide as itself.
    (Zebra, &["neck", "tail tuft"], narrow(T)),
    (Zebra, &["hind leg right", "hock right", "hind cannon right", "hind hoof right"], inward(RIGHT, -T)),
    (Zebra, &["hind leg left", "hock left", "hind cannon left", "hind hoof left"], inward(LEFT, -T)),
    (Antelope, &["hind leg right", "hock right", "hind cannon right", "hind hoof right"], inward(RIGHT, -T)),
    (Antelope, &["hind leg left", "hock left", "hind cannon left", "hind hoof left"], inward(LEFT, -T)),
    // **Lion.** The head and the mane under the chin as wide as the
    // forelegs, which they come down between: narrowed, the forelegs a fifth
    // out, the hind a fifth in.
    (Lion, &["head", "mane chin"], narrow(T)),
    (Lion, &["foreleg right", "fore pastern right", "fore foot right"], inward(RIGHT, -T)),
    (Lion, &["foreleg left", "fore pastern left", "fore foot left"], inward(LEFT, -T)),
    (Lion, &["hind leg right", "hock right", "hind pastern right", "hind foot right"], inward(RIGHT, T)),
    (Lion, &["hind leg left", "hock left", "hind pastern left", "hind foot left"], inward(LEFT, T)),
    // **Cod, trout and pike**: the tail's lower lobe swishes over the anal
    // fin, a texel wide like it.
    (Cod, &["tail lobe lower"], narrow(T)),
    (Trout, &["tail lobe lower"], narrow(T)),
    (Pike, &["tail lobe lower"], narrow(T)),
    // **Rat.** Every leg flush with the body and the head as wide as it:
    // the head narrowed, the haunches a fifth in and the forelegs two, past
    // the narrowed head they stand under. The neck's underside is the
    // body's.
    (Rat, &["foreleg right"], inward(RIGHT, 2.0 * T)),
    (Rat, &["foreleg left"], inward(LEFT, 2.0 * T)),
    (Rat, &["haunch right"], inward(RIGHT, T)),
    (Rat, &["haunch left"], inward(LEFT, T)),
    (Rat, &["head"], narrow(T)),
    (Rat, &["neck"], bottom(T)),
    // **Horse.** The neck as wide as the chest and its crest level with the
    // withers: narrowed, and the crest raised into the mane on it -- whose
    // back edge, flush with the neck's, comes forward. The mane falling down
    // the right of the neck lies on the flank. The forelegs are flush with
    // the belly and the chest: a fifth out, past the narrowed neck when it
    // grazes. The hind legs flush with the belly and the rump, and in one
    // column with the fore: two in, which also takes them off the tail's
    // strands.
    (Horse, &["foreleg right", "fore knee right", "fore cannon right", "fore fetlock right", "fore hoof right"], inward(RIGHT, -T)),
    (Horse, &["foreleg left", "fore knee left", "fore cannon left", "fore fetlock left", "fore hoof left"], inward(LEFT, -T)),
    (Horse, &["hind leg right", "hock right", "hind cannon right", "hind fetlock right", "hind hoof right"], inward(RIGHT, 2.0 * T)),
    (Horse, &["hind leg left", "hock left", "hind cannon left", "hind fetlock left", "hind hoof left"], inward(LEFT, 2.0 * T)),
    (Horse, &["neck"], narrow(T)),
    (Horse, &["neck"], top(-1.5 * T)),
    (Horse, &["mane"], back(T)),
    (Horse, &["mane fall"], outer(RIGHT, T)),
    // **Monkey.** A head as wide as its chest and shoulders, ears flush with
    // the body's sides; the arms flush with the chest, and in one column
    // with the legs: arms a fifth in, legs two.
    (Monkey, &["head", "brow", "muzzle"], narrow(T)),
    (Monkey, &["ear right"], outer(RIGHT, T)),
    (Monkey, &["ear left"], outer(LEFT, T)),
    (Monkey, &["arm right", "forearm right", "hand right"], inward(RIGHT, T)),
    (Monkey, &["arm left", "forearm left", "hand left"], inward(LEFT, T)),
    (Monkey, &["leg right", "shin right", "foot right"], inward(RIGHT, 2.0 * T)),
    (Monkey, &["leg left", "shin left", "foot left"], inward(LEFT, 2.0 * T)),
    // **Crab.** The head is the carapace's front, as wide and as thick, on
    // the body's top and flush with its front: narrowed, its top let down,
    // its foot let into the body and its front drawn back -- and the eyes on
    // it reach down with it, their outer sides in from the carapace's. A
    // claw is flush with the front walking leg on both its sides, and the
    // two walking legs of a side are one column: the claw narrowed, the
    // back pair a fifth in.
    (Crab, &["head", "muzzle"], narrow(T)),
    (Crab, &["head"], top(T)),
    (Crab, &["head"], bottom(-T)),
    (Crab, &["head"], front(T)),
    (Crab, &["eye right"], outer(RIGHT, T)),
    (Crab, &["eye left"], outer(LEFT, T)),
    (Crab, &["eye left", "eye right"], bottom(-T)),
    (Crab, &["claw left", "claw right"], narrow(T)),
    (Crab, &["leg right back", "foot right back"], inward(RIGHT, T)),
    (Crab, &["leg left back", "foot left back"], inward(LEFT, T)),
    // **Fox.** Every leg flush with the flank and the two of a side in one
    // column, the hind pair touching each other in the middle: the forelegs'
    // outer side in, the hind legs a fifth out. A neck as wide as the
    // chest, and a tail whose underside is the body's.
    (Fox, &["foreleg right", "fore foot right"], outer(RIGHT, T)),
    (Fox, &["foreleg left", "fore foot left"], outer(LEFT, T)),
    (Fox, &["hind leg right", "hind pastern right", "hind foot right"], inward(RIGHT, -T)),
    (Fox, &["hind leg left", "hind pastern left", "hind foot left"], inward(LEFT, -T)),
    (Fox, &["neck"], narrow(T)),
    (Fox, &["tail"], bottom(1.5 * T)),
    // **Elk.** The forelegs flush with the chest: a fifth out. The hind a
    // fifth in, off the fore column -- and at a run the fore cannon's back
    // and the hind cannon's back come square to one another, so the one is
    // drawn a fifth forward and the other a fifth back.
    (Elk, &["foreleg right", "fore knee right", "fore cannon right", "fore hoof right"], inward(RIGHT, -T)),
    (Elk, &["foreleg left", "fore knee left", "fore cannon left", "fore hoof left"], inward(LEFT, -T)),
    (Elk, &["hind leg right", "hock right", "hind cannon right", "hind hoof right"], inward(RIGHT, T)),
    (Elk, &["hind leg left", "hock left", "hind cannon left", "hind hoof left"], inward(LEFT, T)),
    (Elk, &["fore cannon right", "fore hoof right", "fore cannon left", "fore hoof left"], back(T)),
    (Elk, &["hind cannon left", "hind cannon right"], back(-T)),
    // **Beaver.** The head as wide as the forelegs are apart and as low as
    // the body; ears level with the back. The hind feet are flush with the
    // flank and a belly lies between the hind legs: a fifth out.
    (Beaver, &["head"], narrow(T)),
    (Beaver, &["head"], bottom(T)),
    (Beaver, &["ear left", "ear right"], top(T)),
    (Beaver, &["hind leg right", "hind foot right"], inward(RIGHT, -T)),
    (Beaver, &["hind leg left", "hind foot left"], inward(LEFT, -T)),
    // **Frog**: the forelegs flush with the head's sides.
    (Frog, &["foreleg right"], inward(RIGHT, T)),
    (Frog, &["foreleg left"], inward(LEFT, T)),
    // **Squirrel.** The forelegs flush with the body, a belly between them;
    // the head and the root of the tail as wide as the body, the tail's
    // underside the body's.
    (Squirrel, &["foreleg right"], outer(RIGHT, T)),
    (Squirrel, &["foreleg left"], outer(LEFT, T)),
    (Squirrel, &["head", "snout", "tail"], narrow(T)),
    (Squirrel, &["tail"], bottom(T)),
    // **Ostrich**: the collar's top is the back's, and the neck stands on
    // it -- so the joint between them comes down.
    (Ostrich, &["collar"], top(T)),
    (Ostrich, &["neck"], bottom(-T)),
];

/// What `name` of `species` is drawn tucked by while it moves: every row
/// that names it, added.
pub(crate) fn tuck(species: Species, name: &str) -> Tuck {
    let mut tuck = [0.0; 6];
    for (_, _, row) in TUCKS.iter().filter(|(s, names, _)| *s == species && names.contains(&name)) {
        for (face, by) in tuck.iter_mut().zip(row) {
            *face += by;
        }
    }
    tuck
}

#[cfg(test)]
#[path = "animal_tucks_tests.rs"]
mod tests;

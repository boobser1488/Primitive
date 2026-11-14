//! Player collider geometry, shared so the client and the server can't
//! disagree about it.
//!
//! This exists because of one rule: **you can't place a block inside a
//! player.** The client needs it to grey out the placement locally (so
//! the block never flickers into existence), and the server needs the
//! exact same numbers to enforce it authoritatively. Two copies of
//! "how wide is a player" that drift apart would mean the client
//! predicting one thing and the server rejecting it, which looks like
//! random lag to the player.

use crate::types::{block_facing, block_kind, collision_depth, collision_height, is_branch, BlockId, BLOCK_AIR, BLOCK_PALM_TRUNK};

/// How far past the side of its own cell a block's box may reach, in blocks.
///
/// **Nothing reached past it until the palm**, and every gatherer of boxes
/// was written knowing so: the client's collider walked the cells its box
/// spans and nothing more. A palm's trunk is drawn along a line that leans
/// out of the piece it was grown in -- a third of a cell over the middle of
/// a run, half a cell and half the trunk's width at a step (`palm`) -- and
/// the slices it is walked into as are that line. A gatherer that did not
/// look this much further would let a player stand in the next cell with
/// their shoulder in the bark.
///
/// Half a cell was the most a slice can reach whatever its width: the course
/// never runs past the shared face of a step, and no piece is wider than its
/// cell. `palm::tests` holds the generator's palms under it.
///
/// **A whole cell since a dead body lies along its cell** (`corpse`): a body
/// lying with its feet against one wall of its cell reaches nine tenths of a
/// cell past the other, and a gatherer looking half a cell further let a
/// player walk through its head from the cell beside it.
pub const BOX_OVERHANG: f32 = 1.0;

/// Every box the block at (bx, by, bz) occupies, in world space, handed to
/// `visit`; `near(dx, dy, dz)` is the block at an offset from it.
///
/// **What `block_box` answers when it can see the world.** For everything
/// but a tree it is `block_box`, once. A piece of palm is the slices its
/// course is drawn in (`palm::trunk_slices`), because where its bark is
/// depends on the pieces above, below and beside it, and a box that does not
/// know that is the whole cell the player complained about -- or, asked
/// alone, an upright post the lean has moved away from.
///
/// **Every other piece of a tree is its wood** -- the post and the arms
/// `branch::wood_boxes` finds from the pieces beside it -- and that is a
/// twig as much as a bough: "добавь коллизию веткам". A bough was its whole
/// cell and a twig was nothing; see `branch` for the three ways weighed.
///
/// Callers that gather boxes from a region look `BOX_OVERHANG` past it. A
/// branch's boxes never leave their cell, so it needs no more than that.
pub fn for_each_block_box(
    block: BlockId,
    bx: i32,
    by: i32,
    bz: i32,
    near: impl Fn(i32, i32, i32) -> BlockId,
    mut visit: impl FnMut([f32; 3], [f32; 3]),
) {
    // **The snow a cell holds without its id saying so** (`drift`): round a
    // thing standing in a field of it, and in the hollow of a lip, a dug
    // floor or a slab under a layer. Here, where every body on both sides of
    // the wire asks for its boxes, so a player walks over a buried stool on
    // the client and the server alike -- read off the cells round it rather
    // than stored, which is what keeps the two from disagreeing.
    // ...and the snow on a step's tread (`drift::on_the_tread`), whose layer
    // is in the cell over the step and is no box of its own there.
    if crate::dig::snow_eighths(block).is_some() && crate::drift::on_a_step(near(0, -1, 0)) {
        return;
    }
    let drifted = crate::drift::drift_in(block, &near);
    if let Some(eighths) = crate::drift::on_the_tread(block, near(0, 1, 0)) {
        let (x, y, z) = (bx as f32, by as f32, bz as f32);
        let top = 0.5 + f32::from(eighths) / f32::from(crate::dig::SNOW_LAYERS);
        visit([x, y + 0.5, z], [x + 1.0, y + top, z + 1.0]);
    } else if drifted > 0 {
        let (x, y, z) = (bx as f32, by as f32, bz as f32);
        let top = f32::from(drifted) / f32::from(crate::dig::SNOW_LAYERS);
        visit([x, y, z], [x + 1.0, y + top, z + 1.0]);
    } else if let Some((rest, top)) = crate::drift::fill_from(block, &near) {
        let (x, y, z) = (bx as f32, by as f32, bz as f32);
        visit([x, y + rest, z], [x + 1.0, y + top, z + 1.0]);
    }
    // A bite is one box and nothing round it depends on the world, so the
    // world-aware gatherer and the lone one give the same answer -- which
    // is what keeps a half-dug wall the same wall to the collider, to the
    // dropped stack rolling past it and to the animal walking along it.
    if let Some((min, max)) = crate::dig::part_box(block) {
        let (x, y, z) = (bx as f32, by as f32, bz as f32);
        visit([x + min[0], y + min[1], z + min[2]], [x + max[0], y + max[1], z + max[2]]);
        return;
    }
    // **A prickly pear's crown is the knot on its trunk in its own cell**
    // (`opuntia::crown_body`), not the shrub's fan it does not draw: that box
    // was an invisible block at the top of every tree.
    if block_kind(block) == crate::types::BLOCK_CACTUS {
        if let Some((min, max)) = crate::opuntia::crown_body(near(0, -1, 0)) {
            let (x, y, z) = (bx as f32, by as f32, bz as f32);
            visit([x + min[0], y + min[1], z + min[2]], [x + max[0], y + max[1], z + max[2]]);
            return;
        }
    }
    // **A cutting is walked through, as the grass beside it is.** «Если идти
    // в росток опунции, то будет так же дёргать»: one pad a hand high was a
    // box under the step height, so a walker was lifted onto it and dropped
    // off its far side -- half a block up and down in a stride, with nobody
    // having jumped. A clump of two pads and up is still walked into. The
    // crosshair still finds the cutting (`block_box_for_aim_near` asks
    // `opuntia::body` itself). Rejected: **a cutting that stops a body** --
    // a wall a hand high in the sand, which is the invisible metre of air
    // `opuntia::body` was written to be rid of, made visible.
    if crate::opuntia::stage(block) == Some(crate::opuntia::Stage::Cutting) {
        return;
    }
    if block_kind(block) == BLOCK_PALM_TRUNK {
        let (x, y, z) = (bx as f32, by as f32, bz as f32);
        for slice in crate::palm::trunk_slices(block, near) {
            let (min, max) = slice.bounds();
            visit([x + min[0], y + min[1], z + min[2]], [x + max[0], y + max[1], z + max[2]]);
        }
        return;
    }
    if is_branch(block) {
        let (x, y, z) = (bx as f32, by as f32, bz as f32);
        for wood in crate::branch::wood_boxes(block, crate::branch::joins(near)) {
            let (min, max) = wood.bounds();
            visit([x + min[0], y + min[1], z + min[2]], [x + max[0], y + max[1], z + max[2]]);
        }
        return;
    }
    // **A cell of a lean-to is the thatch it holds** (`lean_to::boxes`): the
    // hut's columns cut to the cell, the hollow over the bed left open. Its
    // cell would be a cube of air round a slope of leaves, and the old
    // pallet's two eighths let a body walk through the roof.
    if crate::lean_to::is_lean_to(block) {
        let (x, y, z) = (bx as f32, by as f32, bz as f32);
        crate::lean_to::boxes(block, |min, max| {
            visit([x + min[0], y + min[1], z + min[2]], [x + max[0], y + max[1], z + max[2]]);
        });
        return;
    }
    // **A step is its boxes** (`step_boxes`), and never its cell: the
    // cell is a metre wall, and a staircase of walls is a thing a player
    // jumps up rather than walks. `block_box` still answers the whole cell,
    // which is right for what asks it -- a placement beside a body, and the
    // outline. The ray is asked of these boxes (`physics::ray_enters_block`).
    if crate::types::is_step(block) {
        let (x, y, z) = (bx as f32, by as f32, bz as f32);
        for (min, max) in step_boxes(block, near).iter() {
            visit([x + min[0], y + min[1], z + min[2]], [x + max[0], y + max[1], z + max[2]]);
        }
        return;
    }
    // **A pit prop is a post**, half a cell across: in the middle of its cell
    // or against the wall it faces (`types::PROP_CENTRED`).
    // ...and a window lattice is its panel (`types::lattice_box`).
    if crate::types::is_lattice(block) {
        let (x, y, z) = (bx as f32, by as f32, bz as f32);
        let (min, max) = crate::types::lattice_box(block);
        visit([x + min[0], y + min[1], z + min[2]], [x + max[0], y + max[1], z + max[2]]);
        return;
    }
    if crate::types::is_prop(block) {
        let (x, y, z) = (bx as f32, by as f32, bz as f32);
        let (min, max) = crate::types::prop_box(block);
        visit([x + min[0], y + min[1], z + min[2]], [x + max[0], y + max[1], z + max[2]]);
        // ...and the walls laid against a post, carried up to it as they
        // are drawn (`types::prop_walls`): what stops a body is what the
        // eye sees stop. Only here, where the world is seen -- the aim and
        // the outline keep the post, so a click at what reads as the end of
        // a wall does not take the post down with it.
        for (_, min, max) in crate::types::prop_walls(block, &near) {
            visit([x + min[0], y + min[1], z + min[2]], [x + max[0], y + max[1], z + max[2]]);
        }
        return;
    }
    // **A pile of logs is its logs**, one box each (`pit::pile_log_boxes`,
    // where the three ways it could have collided are weighed): one log is
    // stepped over, and a full pile is a block.
    if crate::pit::pile_extent(block).is_some() {
        let (x, y, z) = (bx as f32, by as f32, bz as f32);
        for (min, max) in crate::pit::pile_log_boxes(block) {
            visit([x + min[0], y + min[1], z + min[2]], [x + max[0], y + max[1], z + max[2]]);
        }
        return;
    }

    // **A hollow log is its four walls** (`hollow::walls`): what a hare
    // runs through and a dropped stone rolls into is the core the eye sees
    // through. Its row's cube would have been a log a player saw daylight
    // through and could not put a stick into.
    if crate::hollow::is_hollow_log(block) {
        let (x, y, z) = (bx as f32, by as f32, bz as f32);
        for (min, max) in crate::hollow::walls(crate::hollow::axis(block)) {
            visit([x + min[0], y + min[1], z + min[2]], [x + max[0], y + max[1], z + max[2]]);
        }
        return;
    }

    // **A wild hive is a comb against a trunk**, not a cube of its cell: the
    // box is the half of the cell next to the tree (`types::hive_side`), so
    // a player climbing brushes the comb where the comb is drawn.
    //
    // **The half toward the wall the bits name, and that is the whole of a
    // bug report.** These four arms used to be turned by two quarters --
    // north named the +z half -- so the comb sat against the far wall of its
    // cell and the trunk was seven sixteenths behind it, with daylight in
    // between ("улей не прикреплён к дереву"). `hive_side` is the side it is
    // stuck to, not the way it looks: north is -z, and north is the -z half.
    if crate::bees::is_hive(block) {
        let (x, y, z) = (bx as f32, by as f32, bz as f32);
        const THIN: f32 = 9.0 / 16.0;
        const EDGE: f32 = 2.0 / 16.0;
        let (min, max) = match block_facing_of_hive(block) {
            0 => ([EDGE, 0.0, 0.0], [1.0 - EDGE, 1.0, THIN]),
            1 => ([1.0 - THIN, 0.0, EDGE], [1.0, 1.0, 1.0 - EDGE]),
            2 => ([EDGE, 0.0, 1.0 - THIN], [1.0 - EDGE, 1.0, 1.0]),
            _ => ([0.0, 0.0, EDGE], [THIN, 1.0, 1.0 - EDGE]),
        };
        visit([x + min[0], y + min[1], z + min[2]], [x + max[0], y + max[1], z + max[2]]);
        return;
    }

    // **A standing torch is its pole**, not its two cells: a body walked
    // into an invisible metre-wide pillar round a stick two sixteenths
    // thick. The box is a little fatter than the pole drawn
    // (`mesh::standing_torch_block`, 7..9) so a shoulder does not clip the
    // wad on the top cell, and the top cell stops where the wad does.
    // `block_box` keeps the whole cell for placement and aim, as for a step.
    if let Some(top) = standing_torch_top(block) {
        let (x, y, z) = (bx as f32, by as f32, bz as f32);
        const LO: f32 = 5.5 / 16.0;
        const HI: f32 = 10.5 / 16.0;
        visit([x + LO, y, z + LO], [x + HI, y + top, z + HI]);
        return;
    }
    if let Some((mut min, mut max)) = block_box(block, bx, by, bz) {
        // **A thing that stands is walked into where it stands**
        // (`standing_rest`): on a lip, a quarter down into the lip's cell.
        let drop = standing_rest(block, &near);
        min[1] -= drop;
        max[1] -= drop;
        visit(min, max);
    }
}

/// Which quarter turn from north a hive's comb is stuck at, as a number.
fn block_facing_of_hive(block: BlockId) -> u32 {
    crate::types::hive_side(block).quarters()
}

/// How tall a standing torch's collider is in this cell, if it is one: the
/// whole pole in the lower cell, and up to the top of the wad in the upper.
fn standing_torch_top(block: BlockId) -> Option<f32> {
    use crate::types::{BLOCK_STANDING_TORCH, BLOCK_STANDING_TORCH_LIT, BLOCK_STANDING_TORCH_OUT};
    match block_kind(block) {
        BLOCK_STANDING_TORCH => Some(1.0),
        BLOCK_STANDING_TORCH_LIT | BLOCK_STANDING_TORCH_OUT => Some(0.5),
        _ => None,
    }
}

/// How deep a step's tread is, from its front edge to the riser: half a
/// cell, so the two halves of a step are the same step twice.
///
/// **It was eleven sixteenths, and the upper half five**, to let a body
/// (`PLAYER_HALF_WIDTH` twice, 0.6) stand on the tread without its toes in
/// the riser -- the cure for "it puts me straight onto the second step".
/// That report had another cause, found in the same week:
/// `physics::settle_onto_step` lifted a body onto any box in the cells it
/// spanned, the riser included, touched or not. With that fixed a tread
/// half a cell deep is stood on as a stair is anywhere -- the middle of
/// the body over the tread, the heel over the edge -- and the deep tread
/// was left costing what a player sees first: "вторая ступень слишком
/// маленькая", an upper half a third the size of the lower, a ledge rather
/// than a step, and a roof whose courses did not match.
///
/// Rejected: keeping the deep tread and drawing the riser deeper than it
/// collides -- a step drawn one way and walked into another is the thing
/// `a_step_is_drawn_exactly_where_it_is_walked_into` exists to refuse.
pub const STEP_TREAD: f32 = 0.5;

/// Which shape a step takes from the steps beside it, in its written pose
/// (back to +z, as north's is): `Side` is the side of that pose, -x or +x,
/// the corner turns toward.
///
/// **A step at the corner of two flights is a corner**, the way a mason
/// cuts one. Without this the corner cell was a straight step like its
/// row, and an L of steps had a riser standing out past the other flight
/// by the depth of a tread at an outside corner and a hole the size of one
/// at an inside corner -- drawn, walked into and aimed at alike, which is
/// why it read as a strange model *and* a strange collision.
///
/// The rule, read off the two cells a corner can be made by:
///
/// * **Outside**: the step *behind* this one is a step turned a quarter
///   from it. Its riser and this one's meet in the one quarter they share,
///   and that quarter is all of this riser that is left -- a post the two
///   flights' risers both run into.
/// * **Inside**: the step *in front* is turned a quarter. This riser keeps
///   its whole length, and a second one runs along the side the other
///   flight rises toward, so the two flights' risers join round the corner.
///
/// Either way only if the cell on the far side of the turn is not a step
/// facing this one's way: that is the middle of a straight flight with a
/// crossing flight ending at it, and bending it would put a notch in a
/// flight that was straight.
///
/// Rejected: *corners as blocks of their own* (two more ids per material,
/// ten rows, placed by hand). The player would have to know they exist and
/// which of four to pick, and a flight that was built and then turned would
/// keep a straight step at its corner until somebody broke it -- what this
/// shape does from the neighbours, a row does from the player's memory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepShape {
    Straight,
    Outside(StepSide),
    Inside(StepSide),
}

/// A side of a step's written pose: toward -x or toward +x.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepSide {
    Minus,
    Plus,
}

/// Where a point of a step's written pose lands for a step of this facing,
/// on the x/z plane of the cell. **The table `block_box` turns a frame by**
/// and `mesh::turned_from_north` turns a model by: a quarter from north is
/// east, whose back is -x. A step turned one way and collided another is a
/// staircase whose treads are where its risers are drawn, and
/// `a_step_is_drawn_exactly_where_it_is_walked_into` holds the two together.
fn step_pose_to_cell(quarters: u32, x: f32, z: f32) -> (f32, f32) {
    match quarters % 4 {
        1 => (1.0 - z, x),
        2 => (1.0 - x, 1.0 - z),
        3 => (z, 1.0 - x),
        _ => (x, z),
    }
}

/// The step, if `id` is one, and which way its back is in the world.
fn step_back(id: BlockId) -> Option<(i32, i32)> {
    crate::types::is_step(id).then(|| {
        let (fx, fz) = block_facing(id).step();
        (-fx, -fz)
    })
}

/// Which shape the step `block` takes; `near(dx, dy, dz)` is the block at an
/// offset from it. See [`StepShape`].
pub fn step_shape(block: BlockId, near: impl Fn(i32, i32, i32) -> BlockId) -> StepShape {
    let facing = block_facing(block);
    let (fx, fz) = facing.step();
    let (bx, bz) = (-fx, -fz);
    // The written pose's +x, in the world.
    let (ex, ez) = match facing.quarters() % 4 {
        1 => (0, 1),
        2 => (-1, 0),
        3 => (0, -1),
        _ => (1, 0),
    };
    let side_of = |(x, z): (i32, i32)| if x * ex + z * ez > 0 { StepSide::Plus } else { StepSide::Minus };
    let same_way = |dx: i32, dz: i32| {
        let other = near(dx, 0, dz);
        crate::types::is_step(other) && block_facing(other) == facing
    };
    // Turned a quarter: its back is across this one's, not along it.
    let across = |(x, z): (i32, i32)| x * bx + z * bz == 0;
    if let Some(back) = step_back(near(bx, 0, bz)).filter(|&back| across(back)) {
        if !same_way(-back.0, -back.1) {
            return StepShape::Outside(side_of(back));
        }
    }
    if let Some(back) = step_back(near(fx, 0, fz)).filter(|&back| across(back)) {
        if !same_way(back.0, back.1) {
            return StepShape::Inside(side_of(back));
        }
    }
    StepShape::Straight
}

/// The boxes of a step, at most three.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StepBoxes {
    boxes: [([f32; 3], [f32; 3]); 3],
    len: usize,
}

impl StepBoxes {
    pub fn iter(&self) -> impl Iterator<Item = ([f32; 3], [f32; 3])> + '_ {
        self.boxes[..self.len].iter().copied()
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
}

/// A step's boxes in its written pose, back to +z, relative to its cell's
/// corner: the lower half of the cell whole (the tread), and over it the
/// riser behind the tread (`STEP_TREAD`) -- cut to a corner post, or joined
/// by a second riser round an inside corner, as `shape` says.
///
/// **What `mesh::step_block` draws**, turned by its facing there, and what
/// [`step_boxes`] collides, turned by the same table here: one list of
/// boxes, so the drawing and the collider cannot grow apart when a shape is
/// added.
///
/// Half a cell each rise because `PLAYER_STEP_HEIGHT` is half a cell and a
/// hair: the step-up rides both, so a flight is walked.
pub fn step_pose_boxes(shape: StepShape) -> StepBoxes {
    let t = STEP_TREAD;
    let tread = ([0.0, 0.0, 0.0], [1.0, 0.5, 1.0]);
    let riser = ([0.0, 0.5, t], [1.0, 1.0, 1.0]);
    // The strip of the upper half a riser round the corner stands on, on
    // one side of the pose: as deep as a riser, from the front of the cell
    // to the riser it meets.
    let span = |side: StepSide| match side {
        StepSide::Minus => (0.0, 1.0 - t),
        StepSide::Plus => (t, 1.0),
    };
    let mut boxes = [tread, riser, riser];
    let len = match shape {
        StepShape::Straight => 2,
        StepShape::Outside(side) => {
            let (x0, x1) = span(side);
            boxes[1] = ([x0, 0.5, t], [x1, 1.0, 1.0]);
            2
        }
        StepShape::Inside(side) => {
            let (x0, x1) = span(side);
            boxes[2] = ([x0, 0.5, 0.0], [x1, 1.0, t]);
            3
        }
    };
    StepBoxes { boxes, len }
}

/// The boxes of a step, relative to its cell's corner: [`step_pose_boxes`]
/// of its [`step_shape`], turned to face the way it faces -- the low side
/// toward the placer, so the side they walk up from.
pub fn step_boxes(block: BlockId, near: impl Fn(i32, i32, i32) -> BlockId) -> StepBoxes {
    let quarters = block_facing(block).quarters();
    let mut out = step_pose_boxes(step_shape(block, near));
    for (min, max) in out.boxes.iter_mut().take(out.len) {
        let (ax, az) = step_pose_to_cell(quarters, min[0], min[2]);
        let (bx, bz) = step_pose_to_cell(quarters, max[0], max[2]);
        (min[0], max[0]) = (ax.min(bx), ax.max(bx));
        (min[2], max[2]) = (az.min(bz), az.max(bz));
    }
    out
}

/// `for_each_block_box`, in `f64` world coordinates that are exact however
/// far the cell is from zero.
///
/// **The `f32` form cannot say where a face is a long way out.** It adds the
/// cell to the shape in `f32`, and past 16 777 216 there is no `f32` between
/// two whole numbers -- nor, at ten million, any half: a slab's top at
/// `10 000 000.5` came back as a whole block, and a dropped stone rested on
/// air or sank into the slab depending on which way it rounded. A shape never
/// depends on where its cell is (every branch of `block_box` only *adds* the
/// cell), so the shape is asked for at the origin and the cell is added in
/// `f64`. `near` is asked by offset from the cell, as it always was.
pub fn for_each_block_box_f64(
    block: BlockId,
    bx: i32,
    by: i32,
    bz: i32,
    near: impl Fn(i32, i32, i32) -> BlockId,
    mut visit: impl FnMut([f64; 3], [f64; 3]),
) {
    let (x, y, z) = (f64::from(bx), f64::from(by), f64::from(bz));
    for_each_block_box(block, 0, 0, 0, near, |min, max| {
        visit(
            [x + f64::from(min[0]), y + f64::from(min[1]), z + f64::from(min[2])],
            [x + f64::from(max[0]), y + f64::from(max[1]), z + f64::from(max[2])],
        );
    });
}

/// The box round every slice of a piece of palm, relative to its cell's
/// corner: what a ray stops at and what the outline is drawn round.
fn palm_extent(block: BlockId, near: impl Fn(i32, i32, i32) -> BlockId) -> Option<([f32; 3], [f32; 3])> {
    crate::palm::trunk_slices(block, near).map(|slice| slice.bounds()).reduce(|(lo, hi), (min, max)| {
        (
            [lo[0].min(min[0]), lo[1].min(min[1]), lo[2].min(min[2])],
            [hi[0].max(max[0]), hi[1].max(max[1]), hi[2].max(max[2])],
        )
    })
}

/// **Where a thing set down lies**, as an offset from the middle of its own
/// cell's floor: down by [`crate::types::set_down_drop`] of `ground`, the
/// cell under it, and -- on a step -- across onto the tread. `None` where it
/// cannot lie at all. `near` is asked by offset from the *ground* cell, which
/// is what a step's shape is read from.
///
/// **A step's tread is the front half of its cell**, half a cell down; the
/// back half is the riser, whose top is the cell's own top. Lowered and left
/// in the middle, a knife lay half in the riser. So it goes to the middle of
/// the front half -- and round an inside corner, where the second riser takes
/// one side of the front half too, to the quarter that is left. A drawing
/// 0.45 across fits a quarter of a cell. Rejected: *laying it on the riser's
/// top*, which is the cell's own top and so needs no drop: a hand reaching
/// down a staircase puts a thing on the stair it can see, the tread, and the
/// riser's top is a sixteenth-deep lip nobody aims at.
pub fn set_down_rest(ground: BlockId, near: impl Fn(i32, i32, i32) -> BlockId) -> Option<[f32; 3]> {
    let drop = crate::types::set_down_drop(ground)?;
    if !crate::types::is_step(ground) {
        return Some([0.0, -drop, 0.0]);
    }
    // In the step's written pose the riser is toward +z and the tread is
    // z in 0..STEP_TREAD; an inside corner's second riser stands on one side
    // of that strip (`step_pose_boxes`).
    let across = match step_shape(ground, near) {
        StepShape::Inside(StepSide::Minus) => 0.75,
        StepShape::Inside(StepSide::Plus) => 0.25,
        _ => 0.5,
    };
    let (x, z) = step_pose_to_cell(block_facing(ground).quarters(), across, STEP_TREAD * 0.5);
    Some([x - 0.5, -drop, z - 0.5])
}

/// **How far below the floor of its own cell a thing that stands is drawn,
/// collided with and aimed at** (`types::is_standing_model`): the drop of
/// the ground under the cell it was put down in (`types::standing_drop`),
/// and nought for anything else. `near` is asked by offset from `block`'s
/// own cell.
///
/// **One drop for the whole thing, read under its anchor**: the near bottom
/// cell of a rack (`types::rack_anchor`) for all four of its cells, the
/// foot of a bed for its head. Read under each cell, a rack's top row would
/// ask the rack's own bottom row, which is no floor, and a bed whose head
/// was dug a quarter lower after it was made would come apart at the seam.
/// Whether the two columns agree is asked once, where it is put down
/// (`standing_footing`), and refused there when they do not.
pub fn standing_rest(block: BlockId, near: impl Fn(i32, i32, i32) -> BlockId) -> f32 {
    // ...and a dead player's body, on the highest ground under the whole of
    // it (`corpse::rest_drop`): it is longer than its cell.
    if crate::corpse::lies_along(block) {
        return crate::corpse::rest_drop(crate::corpse::lie_of(block), crate::corpse::ground_round(near));
    }
    // ...and its bones, on the lip they lie on (`types::rests_on_its_ground`).
    if !crate::types::rests_on_its_ground(block) {
        return 0.0;
    }
    let (ax, ay, az) = standing_anchor(block);
    crate::types::standing_drop(near(ax, ay - 1, az)).unwrap_or(0.0)
}

/// Where the cell a standing thing was put down in is, as an offset from
/// `block`'s own: the near bottom of a rack, the foot of a bed, and the cell
/// itself for everything one cell big.
pub fn standing_anchor(block: BlockId) -> (i32, i32, i32) {
    if crate::rack::is_rack(block) {
        return crate::types::rack_anchor((0, 0, 0), block);
    }
    if crate::types::is_bed_head(block) {
        if let Some((foot, _)) = crate::types::bed_partner((0, 0, 0), block) {
            return foot;
        }
    }
    (0, 0, 0)
}

/// **Do the columns of a thing that stands all stand at one height?** Asked
/// where a bed or a rack is put down, of its ground-row cells (a bed's two,
/// a rack's near and far bottom); `ground` answers the block at a cell.
/// Whether each column has a top at all is `types::can_grow_on`'s question,
/// asked of each cell before this one.
///
/// **Refused rather than levelled**, for a bed half on a lip and half on the
/// turf beside it: drawn at the lip's drop its foot is a quarter into the
/// turf, and at the turf's its head stands a quarter over the lip -- the
/// floating this exists to remove, at one end instead of both. A quarter is
/// the least two tops can differ by (`dig::SLICES`), so "too much" is any.
/// The player is told why (`Notice::BedUneven`, `Notice::RackUneven`), and
/// turning it along the slope is the answer.
pub fn standing_level(cells: impl IntoIterator<Item = (i32, i32, i32)>, ground: impl Fn(i32, i32, i32) -> BlockId) -> bool {
    let mut first: Option<f32> = None;
    for (x, y, z) in cells {
        // Against a wall with nothing under it stands at nought, as it is
        // drawn (`standing_rest`).
        let here = crate::types::standing_drop(ground(x, y - 1, z)).unwrap_or(0.0);
        match first {
            Some(drop) if (drop - here).abs() > 1e-4 => return false,
            _ => first = Some(here),
        }
    }
    true
}

/// `block_box_for_aim`, for a caller that can see the world round the block.
///
/// **A leaning palm is aimed at where it leans.** One box round the cell's
/// slices rather than the slices themselves: an outline is one box, and the
/// few sixteenths of air it takes in beside a lean are a place a ray that
/// was going to hit the bark anyway stops a hair early.
pub fn block_box_for_aim_near(
    block: BlockId,
    bx: i32,
    by: i32,
    bz: i32,
    include_liquid: bool,
    near: impl Fn(i32, i32, i32) -> BlockId,
) -> Option<([f32; 3], [f32; 3])> {
    if block_kind(block) == BLOCK_PALM_TRUNK {
        let (min, max) = palm_extent(block, near)?;
        let (x, y, z) = (bx as f32, by as f32, bz as f32);
        return Some(([x + min[0], y + min[1], z + min[2]], [x + max[0], y + max[1], z + max[2]]));
    }
    // **A prickly pear's crown is outlined where it leaves its trunk**
    // (`opuntia::crown_body`): the box of the shrub's fan it used to be was
    // outlined round empty air. Not round the whole crown, which is seven
    // cells of mostly air for the cracks to be drawn across. The ray itself
    // meets the pieces (`crown_entry`), not this box.
    if block_kind(block) == crate::types::BLOCK_CACTUS {
        if let Some((min, max)) = crate::opuntia::crown_body(near(0, -1, 0)) {
            let (x, y, z) = (bx as f32, by as f32, bz as f32);
            return Some(([x + min[0], y + min[1], z + min[2]], [x + max[0], y + max[1], z + max[2]]));
        }
    }
    // **A piece of branch is aimed at where its wood is**: one box round its
    // post and its arms. Seen alone (`block_box_for_aim`) a twig is the middle
    // half of its cell, and the tip of a limb is mostly *arm* -- a bar from the
    // knot to the next piece that the middle half does not reach -- so a ray at
    // the wood a player could see went on to whatever stood behind it.
    //
    // Never thinner than `AIMABLE` on any axis, centred on the wood and kept
    // in its cell: a stem two sixteenths across is twelve centimetres, and a
    // box that size is a target only a steady hand hits, which is the pebble's
    // argument in `block_box_for_aim`.
    if is_branch(block) {
        const AIMABLE: f32 = 0.25;
        let (mut min, mut max) = crate::branch::wood_boxes(block, crate::branch::joins(near))
            .map(|wood| wood.bounds())
            .reduce(|(lo, hi), (min, max)| {
                ([lo[0].min(min[0]), lo[1].min(min[1]), lo[2].min(min[2])], [hi[0].max(max[0]), hi[1].max(max[1]), hi[2].max(max[2])])
            })?;
        for (lo, hi) in min.iter_mut().zip(max.iter_mut()) {
            if *hi - *lo < AIMABLE {
                let middle = (*lo + *hi) * 0.5;
                *lo = (middle - AIMABLE * 0.5).clamp(0.0, 1.0 - AIMABLE);
                *hi = *lo + AIMABLE;
            }
        }
        let (x, y, z) = (bx as f32, by as f32, bz as f32);
        return Some(([x + min[0], y + min[1], z + min[2]], [x + max[0], y + max[1], z + max[2]]));
    }
    // **A thing set down is aimed at where it lies** (`set_down_rest`): on a
    // lip, a slab or a step's tread, and not a wafer of air over it that a
    // ray at the knife passed under.
    if crate::types::is_set_down(block) {
        let rest = set_down_rest(near(0, -1, 0), |dx, dy, dz| near(dx, dy - 1, dz)).unwrap_or([0.0; 3]);
        let (mut min, mut max) = block_box_for_aim(block, bx, by, bz, include_liquid)?;
        // Kept in its column: moved onto a tread, the box a little wider than
        // the drawing would lean a twentieth into the next cell, which the
        // ray walking cells never asks this one about.
        let corner = [bx as f32, by as f32, bz as f32];
        for axis in 0..3 {
            min[axis] += rest[axis];
            max[axis] += rest[axis];
            if axis != 1 {
                min[axis] = min[axis].max(corner[axis]);
                max[axis] = max[axis].min(corner[axis] + 1.0);
            }
        }
        return Some((min, max));
    }
    // **Snow on a lip is aimed at on the lip**, where it is drawn
    // (`types::rest_drop`): the box of its own cell's floor was a wafer of
    // air a quarter of a block over the snow, and a sweep of the hand at the
    // white went through to the turf under it.
    // ...and a flower on a lip is aimed at on the lip, for the same reason
    // (`types::stand_drop`): a plant is drawn on the real top of its ground.
    if crate::types::is_flat(block) || crate::types::is_cross(block) {
        let under = if crate::types::is_plant_top(block) { near(0, -2, 0) } else { crate::types::BLOCK_AIR };
        let drop = crate::types::stand_drop(block, near(0, -1, 0), under);
        let (mut min, mut max) = block_box_for_aim(block, bx, by, bz, include_liquid)?;
        min[1] -= drop;
        max[1] -= drop;
        return Some((min, max));
    }
    // ...and a thing that stands, on a lip or a slab (`standing_rest`): a ray
    // at a rack's legs went through to the turf the legs stood on. ...and a
    // body, whose figure a ray passed under to the lip it lay on.
    if crate::types::rests_on_its_ground(block) {
        let drop = standing_rest(block, &near);
        let (mut min, mut max) = block_box_for_aim(block, bx, by, bz, include_liquid)?;
        min[1] -= drop;
        max[1] -= drop;
        return Some((min, max));
    }
    block_box_for_aim(block, bx, by, bz, include_liquid)
}

/// Half the collider's width on X and Z.
pub const PLAYER_HALF_WIDTH: f32 = 0.3;
/// Total collider height, feet to crown.
pub const PLAYER_HEIGHT: f32 = 1.8;
/// Camera height above the feet.
pub const EYE_HEIGHT: f32 = 1.62;

/// **The collider of a crouched body, feet to crown** -- knees bent, back
/// bowed, head down: 1.4, where a standing one is [`PLAYER_HEIGHT`].
///
/// **Under a block and a half, and over a block and a quarter**, and both
/// edges are the mechanic. A body that fits a gap one and a half blocks
/// high (a slab laid as a roof over a crawl, a log fallen across two
/// stones) can stalk under it where a standing one cannot; one that fitted
/// under a single block would be a crawl, which is a downed body's and
/// nobody's choice (`downed`). Shared, because the server lays the body
/// out by the same number the client collides with -- a crouched figure
/// drawn a head taller than the gap it is in is a figure in the roof.
pub const CROUCH_HEIGHT: f32 = 1.4;

/// The eye of a crouched body, over the feet: the crown less the same
/// sixth of a block a standing head keeps over its eye
/// ([`PLAYER_HEIGHT`] - [`EYE_HEIGHT`]), so the view under a low roof is
/// never inside it.
pub const CROUCH_EYE: f32 = CROUCH_HEIGHT - (PLAYER_HEIGHT - EYE_HEIGHT);

/// How fast a crouched body goes, as a share of a walk: a third.
///
/// **A third, because that is where the ear's line is.** The server hears a
/// person by their pace (`animals::Gait`): under 2.2 blocks a second is a
/// creep, heard at three tenths of a walk. A third of the walk's 4.3 is
/// 1.43, well under that line with a pack and a slope eating into it, so a
/// crouch is always a creep to a deer -- and a creep is what the key is
/// for. Half a walk (2.15) sat on the line, and a player crouched on
/// level ground would have been heard as a walker one step in three.
pub const CROUCH_SPEED_SHARE: f32 = 1.0 / 3.0;

/// How high the eye is above the mattress, lying: a head on a pillow.
///
/// **Here and not in the client**, because the server has to ask the world
/// the same questions at the same point the client draws from. It asked them
/// at [`EYE_HEIGHT`], which is a standing head: a sleeper's breath was being
/// judged a block and a third above the sleeper's face, so a bedroom flooded
/// to the top of the bed took no breath at all while the client drew the
/// water. The downed body was the same bug and was fixed on its own
/// (`downed::CRAWL_EYE`); this is the other half of it.
pub const LYING_EYE: f32 = 0.28;

/// How far toward the head of the bed the eye is from the middle of the
/// body, which is where the server lays a sleeper's feet: most of a
/// body's half-length, so the view is from the pillow and not from the
/// sleeper's navel.
pub const LYING_HEAD_REACH: f32 = 0.72;

/// Where a sleeper's eye is, given where the server laid their feet and
/// which way their head points (`protocol::Posture::Lying`'s yaw, in the
/// `Camera::forward` convention).
///
/// **Both parts of it, and the horizontal one is the part that gets
/// forgotten.** A body lying across two cells has its feet at the seam and
/// its head most of a half-body along -- so the cell the eye is in is not
/// the cell the feet are in, and a rule that only lowers the eye answers
/// about the wrong column. Everything that asks about a sleeper's head --
/// the camera, the fog, the breath -- comes through here.
#[inline]
pub fn lying_eye(feet: (f32, f32, f32), head_yaw: f32) -> (f32, f32, f32) {
    let (sin, cos) = head_yaw.sin_cos();
    (
        feet.0 + cos * LYING_HEAD_REACH,
        feet.1 + LYING_EYE,
        feet.2 + sin * LYING_HEAD_REACH,
    )
}

/// The tallest lip a walking player rides over instead of stopping
/// dead against.
///
/// **This number existed because layers did**, and layers are gone. Half
/// a metre of drifted snow that a player had to *jump* was not drifted
/// snow, it was a wall the height of a chair; the step let a walker
/// ride over it. Snow fills its cell now and so does every other loose
/// material.
///
/// **It did not stop firing, and a comment here used to say it had.**
/// Two blocks are still shorter than their cell -- a campfire at a
/// quarter and a backpack at a half -- and walking into either of them
/// is a step-up, every time. Half a metre is exactly a backpack, which
/// is why the constant has the epsilon on it: without the `1e-3` a
/// player would walk into their own pack and stop dead against it.
///
/// Under a block, so no wall is ever climbed for free. Shared because
/// the server's anti-cheat has to expect whatever the client does --
/// and a step is the one ordinary move that looks like flight from the
/// server's side, which is what
/// `stepping_onto_a_part_height_block_is_never_mistaken_for_flying`
/// exists to hold down.
pub const PLAYER_STEP_HEIGHT: f32 = 0.5 + 1e-3;

/// A box given from a cell's corner, moved to the cell.
fn cell_box(bx: i32, by: i32, bz: i32, (min, max): ([f32; 3], [f32; 3])) -> ([f32; 3], [f32; 3]) {
    let (x, y, z) = (bx as f32, by as f32, bz as f32);
    ([x + min[0], y + min[1], z + min[2]], [x + max[0], y + max[1], z + max[2]])
}

/// The box a block occupies inside its cell, as (min, max) in world
/// space, or `None` if there is nothing solid there.
///
/// Loose material used to fill its cell in eighths and no longer does,
/// so *most* solids are their whole cell. Not all of them: a campfire
/// is a quarter of one and a backpack is a half, and those two are the
/// reason this returns a height rather than a yes. Anything you cannot
/// walk into is 0.0.
///
/// The height is not decoration. It is what the collider rests on, what
/// `PLAYER_STEP_HEIGHT` is measured against, and -- through
/// `collision_height` -- what the server's ground probe expects to find
/// under a player's feet. One answer, one place, because the client
/// walks on this while the server decides what may be built into it.
pub fn block_box(block: BlockId, bx: i32, by: i32, bz: i32) -> Option<([f32; 3], [f32; 3])> {
    // **A piece of branch asked without the world round it is a knot**: the
    // post `branch::wood_boxes` gives a piece with nothing beside it, which is
    // what the mesher draws of one alone. Where its wood really is depends on
    // its neighbours (`for_each_block_box`). Asked before the height, because
    // a twig's row is not collidable -- that line is about what a *cell* is to
    // the rules that rest things on one (`types::is_collidable`) -- and its
    // wood still stops a body.
    // **A block with a bite out of it is the box of what is left**, and it
    // is asked first because everything below assumes a block stands on its
    // own cell floor and reaches the walls of its cell. A bite out of the
    // underside does neither. One box, from `dig::bite_box`, so the thing a
    // player walks into is exactly the thing the mesher drew.
    if let Some((min, max)) = crate::dig::part_box(block) {
        let (x, y, z) = (bx as f32, by as f32, bz as f32);
        return Some(([x + min[0], y + min[1], z + min[2]], [x + max[0], y + max[1], z + max[2]]));
    }
    if is_branch(block) && block_kind(block) != BLOCK_PALM_TRUNK {
        let (min, max) = crate::branch::wood_boxes(block, crate::branch::joins(|_, _, _| BLOCK_AIR)).next()?.bounds();
        let (x, y, z) = (bx as f32, by as f32, bz as f32);
        return Some(([x + min[0], y + min[1], z + min[2]], [x + max[0], y + max[1], z + max[2]]));
    }
    // **A spike of dripstone is its body**, for the twig's reason and asked
    // before the height for the same one: its row is not collidable, and a
    // stalactite's box hangs from the top of its cell, which a height
    // measured up from the floor cannot describe. See `dripstone::body`.
    // A pit prop is its post, for the aim and the placement beside a body
    // as much as for the collider (`types::prop_box`).
    if crate::types::is_lattice(block) {
        let (min, max) = crate::types::lattice_box(block);
        let (x, y, z) = (bx as f32, by as f32, bz as f32);
        return Some(([x + min[0], y + min[1], z + min[2]], [x + max[0], y + max[1], z + max[2]]));
    }
    if crate::types::is_prop(block) {
        let (min, max) = crate::types::prop_box(block);
        let (x, y, z) = (bx as f32, by as f32, bz as f32);
        return Some(([x + min[0], y + min[1], z + min[2]], [x + max[0], y + max[1], z + max[2]]));
    }
    if crate::dripstone::in_tiers(block) {
        let (min, max) = crate::dripstone::body(block);
        let (x, y, z) = (bx as f32, by as f32, bz as f32);
        return Some(([x + min[0], y + min[1], z + min[2]], [x + max[0], y + max[1], z + max[2]]));
    }
    // **A prickly pear is the box round its pads** (`opuntia::body`), which
    // stand the way the cell turns them: the whole cell was a metre of air a
    // body stopped against beside a cutting a hand high.
    if block_kind(block) == crate::types::BLOCK_CACTUS {
        let (min, max) = crate::opuntia::body(block, (bx, by, bz));
        let (x, y, z) = (bx as f32, by as f32, bz as f32);
        return Some(([x + min[0], y + min[1], z + min[2]], [x + max[0], y + max[1], z + max[2]]));
    }
    // A pile of logs is the box round its logs: one log is a third of the
    // cell across, and the whole cell would be a metre of air a placement
    // beside a body is refused for.
    // ...and a cell of a lean-to is the box round the thatch it holds, which
    // is what a ray at it stops at (`lean_to::extent`).
    if let Some((min, max)) = crate::lean_to::extent(block) {
        let (x, y, z) = (bx as f32, by as f32, bz as f32);
        return Some(([x + min[0], y + min[1], z + min[2]], [x + max[0], y + max[1], z + max[2]]));
    }
    if let Some((min, max)) = crate::pit::pile_extent(block) {
        let (x, y, z) = (bx as f32, by as f32, bz as f32);
        return Some(([x + min[0], y + min[1], z + min[2]], [x + max[0], y + max[1], z + max[2]]));
    }
    // **A body is the figure lying on it** (`corpse`): along its cell and out
    // of it at the ends, as wide and as high as a body lying face down. It
    // was half a cell high and one across, in the column of the feet, and
    // the figure lay from the feet out of it -- "коллайдер за спиной".
    if crate::corpse::lies_along(block) {
        return Some(cell_box(bx, by, bz, crate::corpse::lie_collider(crate::corpse::lie_of(block))));
    }
    // ...and so is a carcass (`carcass`): the animal on its side, along its
    // cell, as long and as wide as it is drawn. It was the row's slab, three
    // eighths high and the cell across, under a deer twice that long lying at
    // any angle -- walked through at the head, stopped against air at the
    // belly.
    if let Some(collider) = crate::carcass::lie_collider(block) {
        return Some(cell_box(bx, by, bz, collider));
    }
    let height = collision_height(block);
    if height <= 0.0 {
        return None;
    }
    let (x, y, z) = (bx as f32, by as f32, bz as f32);
    // **A piece of palm, asked without the world round it, is an upright
    // post** -- not its cell. Where its bark really is depends on its
    // neighbours (`for_each_block_box`); the cell was the invisible wall a
    // player walked into beside every trunk.
    if block_kind(block) == BLOCK_PALM_TRUNK {
        let (min, max) = palm_extent(block, |_, _, _| BLOCK_AIR)?;
        return Some(([x + min[0], y + min[1], z + min[2]], [x + max[0], y + max[1], z + max[2]]));
    }
    // **A model narrower than its cell is walked into where it stands**
    // (`model_footprint`), not at the walls of its cell.
    if let Some((lo, hi)) = model_footprint(block) {
        return Some(([x + lo.0, y, z + lo.1], [x + hi.0, y + height, z + hi.1]));
    }
    // Most solids are their whole cell across, and saying so first
    // keeps the common path a pair of adds.
    let Some((near, far)) = collision_depth(block) else {
        return Some(([x, y, z], [x + 1.0, y + height, z + 1.0]));
    };
    // A frame stands across one axis only, and which axis is which way
    // it was placed. The model is drawn along x when the block faces
    // north (see `mesh::rack_block`), and `push_box` turns it by
    // quarter turns from there -- so the box turns by the same quarters
    // from the same start, or the thing a player walks into is at right
    // angles to the thing they can see.
    // ...and a door turns one quarter further when it is open, about the
    // corner its two positions share (`types::door_quarters`).
    let quarters = if crate::types::is_door(block) {
        crate::types::door_quarters(block)
    } else {
        block_facing(block).quarters()
    };
    let ((x0, x1), (z0, z1)) = match quarters {
        1 => ((1.0 - far, 1.0 - near), (0.0, 1.0)),
        2 => ((0.0, 1.0), (1.0 - far, 1.0 - near)),
        3 => ((near, far), (0.0, 1.0)),
        _ => ((0.0, 1.0), (near, far)),
    };
    Some((
        [x + x0, y, z + z0],
        [x + x1, y + height, z + z1],
    ))
}

/// What of its cell a model stands on, as ((x, z) low, (x, z) high) in cells,
/// turned the way the block faces -- or `None` for a block that is as wide as
/// its cell, or whose box is answered elsewhere.
///
/// "Найди, у каких моделей коллизия не совпадает с видом." These collided as
/// their whole cell across, every one of them: a jug half a cell across was a
/// metre of invisible wall, a stool a quarter of a cell of air on every side,
/// an anvil a hand's width in front of its horn. A body could not stand
/// beside a jug, or pass between two stools, where the eye said there was
/// room. The numbers are the drawing's (`assets/models`, the client's
/// emitters), in whole sixteenths, as each is drawn facing north; the
/// client's `every_model_is_walked_into_where_it_is_drawn` holds every one
/// of them, in every facing, to what the mesher draws.
///
/// **Not a table, a barrel or a mason's block**: they stand a sixteenth in
/// from their cell's walls, and a sixteenth of air is not a wall anybody
/// meets. **Not a chest or a cache** either, though each is drawn
/// up to two sixteenths in from its cell or under its top: each has a whole
/// top things are put on (`types::has_full_top`), and a collider narrower or
/// lower than that top is a torch stood on a chest over air
/// (`nothing_is_a_floor_that_has_no_whole_floor_at_the_top_of_its_cell`). Rejected: *the boxes of each model as its collider*, which is what
/// the lean-to does (`lean_to::boxes`). A stool would be four legs a body
/// walks between and a board it bumps its head on; the box round it is what
/// a body meets of a stool.
pub fn model_footprint(block: BlockId) -> Option<((f32, f32), (f32, f32))> {
    use crate::types as t;
    // (x0, z0, x1, z1) in sixteenths, drawn facing north.
    let written: (f32, f32, f32, f32) = match block_kind(block) {
        // The handle sticks out to the east of the body.
        t::BLOCK_JUG => (4.0, 4.0, 14.0, 12.0),
        t::BLOCK_NEST | t::BLOCK_NEST_EGGS => (2.0, 2.0, 14.0, 14.0),
        t::BLOCK_STOOL => (3.0, 3.0, 13.0, 13.0),
        // The seat and its legs; the back over the seat is not collided at
        // all (a sitter's feet rest on the seat, `types::collision_height`).
        t::BLOCK_CHAIR => (2.0, 2.0, 14.0, 13.0),
        t::BLOCK_CAIRN => (3.0, 3.0, 13.0, 13.0),
        t::BLOCK_ANVIL => (3.0, 3.0, 15.0, 13.0),
        t::BLOCK_HONING_STONE => (2.0, 3.0, 15.0, 15.0),
        t::BLOCK_POTTERS_WHEEL => (2.0, 2.0, 14.0, 15.0),
        t::BLOCK_SAWHORSE => (1.0, 2.0, 15.0, 14.0),
        t::BLOCK_WORKBENCH => (0.0, 0.0, 16.0, 14.0),
        t::BLOCK_LEATHER_BENCH => (1.0, 1.0, 15.0, 14.0),
        // The mortar's bowl (`mesh::mortar_block`), not its pestle, which
        // leans out over the east rim and is let off as a chair's back is:
        // it was a whole cell, and a body stood three sixteenths off the
        // bowl on every side but the one the pestle hangs over.
        crate::mortar::BLOCK_MORTAR_BOWL | crate::mortar::BLOCK_MORTAR_LOADED => (3.0, 3.0, 13.0, 13.0),
        // The churn's tub, six out at the foot (`mesh::churn_block`); the
        // dasher's handle over it is let off as the pestle is.
        crate::churn::BLOCK_CHURN | crate::churn::BLOCK_CHURN_FULL => (2.0, 2.0, 14.0, 14.0),
        // The spit's pole across the fire, east to west, and the two forked
        // sticks at its ends (`mesh::spit_block`): what a body walking over
        // the fire meets of it.
        crate::spit::BLOCK_SPIT | crate::spit::BLOCK_SPIT_LOADED => (0.0, 7.0, 16.0, 9.0),
        _ => return None,
    };
    // Turned as the mesher turns the model: a quarter from north to east
    // carries (x, z) to (16 - z, x), and so on round.
    let (mut x0, mut z0, mut x1, mut z1) = written;
    for _ in 0..block_facing(block).quarters() {
        (x0, z0, x1, z1) = (16.0 - z1, x0, 16.0 - z0, x1);
    }
    const T: f32 = 1.0 / 16.0;
    Some(((x0 * T, z0 * T), (x1 * T, z1 * T)))
}

/// How tall a model is to what stands on it, in cells, where its drawing is
/// lower than its table row says -- or `None` where the row is right.
///
/// A nest is two sixteenths of twigs and its row a quarter: a body stood a
/// hand over it. The client's `every_model_is_walked_into_where_it_is_drawn`
/// holds these to the drawing. **Not a chest or a cache**, which are drawn two
/// sixteenths under their rows too: their tops are whole floors things are
/// put on (`model_footprint`).
pub fn model_top(block: BlockId) -> Option<f32> {
    use crate::types as t;
    let sixteenths = match block_kind(block) {
        t::BLOCK_NEST => 2.0,
        // The wheel, not the frame under it: thirteen sixteenths up.
        t::BLOCK_POTTERS_WHEEL => 13.0,
        // A mortar's rim, six sixteenths up: what a foot meets of a bowl.
        // The pestle standing over it is let off, as a chair's back is.
        crate::mortar::BLOCK_MORTAR_BOWL | crate::mortar::BLOCK_MORTAR_LOADED => 6.0,
        // The churn's lid, eighteen sixteenths up (`mesh::churn_block`): a
        // tub a block and an eighth tall.
        crate::churn::BLOCK_CHURN | crate::churn::BLOCK_CHURN_FULL => 18.0,
        // The top of the spit's pole, seven sixteenths up its cell.
        crate::spit::BLOCK_SPIT | crate::spit::BLOCK_SPIT_LOADED => 7.0,
        _ => return None,
    };
    Some(sixteenths / 16.0)
}

/// The box a build/break ray may stop at, or `None` for something a ray
/// goes straight through.
///
/// **Not the same box as `block_box`, and not the same question.** What
/// you collide with is what holds you up; what you aim at is what you
/// can see. A tuft of grass holds nothing up and is very much aimable,
/// and a stone lying on the ground is a quad two centimetres thick that
/// you must nonetheless be able to pick up.
///
/// The sizes track what the mesher draws, because a selection box that
/// does not fit what is inside it is worse than no selection box: the
/// old one was the whole cell for everything, so a blade of grass came
/// with a metre cube around it, and aiming at the empty air beside a
/// pebble picked the pebble up from a block away.
pub fn block_target_box(block: BlockId, bx: i32, by: i32, bz: i32) -> Option<([f32; 3], [f32; 3])> {
    block_box_for_aim(block, bx, by, bz, false)
}

/// What of a cell a stake driven into the wall to its north is drawn over,
/// (min, max) in cells: the extent of `misc/stake_wall.bbmodel`, rounded out
/// to the next quarter of a sixteenth.
pub const DRIVEN_STAKE_AIM: ([f32; 3], [f32; 3]) = ([1.5 / 16.0, 3.75 / 16.0, 0.0], [14.5 / 16.0, 12.25 / 16.0, 12.0 / 16.0]);

/// A box written against the wall to the north (-z), turned so that wall is
/// the one `types::support_at` says holds the block up: `quarters` of the
/// client's `push_box` turn, (x, z) about the middle to (z, -x), which is
/// the turn `wall_behind` makes of (0, -1).
pub fn turned_against_its_wall((lo, hi): ([f32; 3], [f32; 3]), quarters: u32) -> ([f32; 3], [f32; 3]) {
    let turn = |x: f32, z: f32| {
        let (mut cx, mut cz) = (x - 0.5, z - 0.5);
        for _ in 0..quarters {
            (cx, cz) = (cz, -cx);
        }
        (cx + 0.5, cz + 0.5)
    };
    let (ax, az) = turn(lo[0], lo[2]);
    let (bx, bz) = turn(hi[0], hi[2]);
    ([ax.min(bx), lo[1], az.min(bz)], [ax.max(bx), hi[1], az.max(bz)])
}

/// The same box, and whether water counts.
///
/// **This is the whole of "I cannot drink from anything".** The ray
/// under the crosshair stops at what `is_targetable` calls a target, and
/// water has never been one -- correctly, because a ray that stopped at
/// the surface of a lake would be a ray that cannot reach the sand under
/// it, and mining, placing and the crack overlay all ride on this. So a
/// right click at a river reached no cell at all, the client sent
/// nothing, and every drinking rule the server had grown was
/// unreachable: what the player saw was a game that quietly ignored
/// them.
///
/// The fix is not to make water targetable -- it is to let the *reason
/// for looking* decide. Breaking and placing ask the question they
/// always asked; the right click asks a wider one, and gets the surface
/// of the lake it is pointed at.
pub fn block_box_for_aim(
    block: BlockId,
    bx: i32,
    by: i32,
    bz: i32,
    include_liquid: bool,
) -> Option<([f32; 3], [f32; 3])> {
    use crate::types::{block_height, is_cross, is_flat, is_liquid, is_targetable};
    if !is_targetable(block) {
        // A mouthful is taken from the *surface*: the box is the cell's
        // own liquid height, so a player aiming at a river bank does not
        // drink from the block beside them.
        if include_liquid && is_liquid(block) {
            let top = by as f32 + block_height(block).max(0.1);
            return Some((
                [bx as f32, by as f32, bz as f32],
                [bx as f32 + 1.0, top, bz as f32 + 1.0],
            ));
        }
        return None;
    }
    // **A body is aimed at and outlined where its figure lies** (`corpse`),
    // which is out of its cell along it: the outline was half a cell round
    // the legs, and the head and the chest were outside it.
    if crate::corpse::lies_along(block) {
        return Some(cell_box(bx, by, bz, crate::corpse::lie_box(crate::corpse::lie_of(block))));
    }
    // **A block half quarried is aimed at where the rock still is.** The
    // outline is drawn round this box and the ray stops at it, so the
    // second swing lands on the face the first one opened rather than on
    // the metre of air in front of it -- and a player who has cut a
    // doorway three quarters of the way through a wall can put their
    // crosshair through the gap onto what is behind.
    if let Some((min, max)) = crate::dig::part_box(block) {
        let (x, y, z) = (bx as f32, by as f32, bz as f32);
        return Some(([x + min[0], y + min[1], z + min[2]], [x + max[0], y + max[1], z + max[2]]));
    }
    // A drying rack is the one block that is thin along *one* axis
    // rather than short or narrow all round: a frame of poles standing
    // on end, flat across the way it faces (see `mesh::rack_block`).
    // Nothing below can express that -- the inset is one number for both
    // horizontal axes -- so it is answered here.
    //
    // Worth answering rather than letting the frame keep the whole cell:
    // this box is what a ray stops at *and* what the breaking cracks are
    // drawn on, so a full cell would put half a metre of crack in the
    // air in front of the frame and let a player break it while aiming
    // at the gap beside it.
    // A pit prop is aimed at where its post is, so a second prop clicked
    // onto the side of the first lands beside the post it was aimed at
    // (`types::prop_box`).
    if crate::types::is_lattice(block) {
        let (min, max) = crate::types::lattice_box(block);
        let (x, y, z) = (bx as f32, by as f32, bz as f32);
        return Some(([x + min[0], y + min[1], z + min[2]], [x + max[0], y + max[1], z + max[2]]));
    }
    if crate::types::is_prop(block) {
        let (min, max) = crate::types::prop_box(block);
        let (x, y, z) = (bx as f32, by as f32, bz as f32);
        return Some(([x + min[0], y + min[1], z + min[2]], [x + max[0], y + max[1], z + max[2]]));
    }
    // **The hide frame is aimed at where it is walked into**: its drawing is
    // its collider to a quarter of a sixteenth (`types::collision_depth`), and
    // the whole cell would put the cracks in the air in front of the skin.
    if block_kind(block) == crate::types::BLOCK_HIDE_FRAME {
        return block_box(block, bx, by, bz);
    }
    if block_kind(block) == crate::types::BLOCK_DRYING_RACK {
        // **The whole frame, splayed feet and all**: two A-frames whose poles
        // stand 2.5..13.5 of sixteen apart at the floor
        // (`assets/models/misc/drying_rack.bbmodel`), centred in the cell, so
        // one box holds every turn of it. The outline is drawn on this box,
        // and an outline that cut the feet off was a frame drawn in a box too
        // small for it. Do not "correct" it to match `types::collision_depth`:
        // what you *stand against* is the ridge at your chest, and what you
        // *aim at* is everything you can see.
        const THIN: f32 = 2.5 / 16.0;
        const THICK: f32 = 13.5 / 16.0;
        let (x, y, z) = (bx as f32, by as f32, bz as f32);
        return Some(match crate::types::block_facing(block) {
            crate::types::Facing::North | crate::types::Facing::South => {
                ([x, y, z + THIN], [x + 1.0, y + 1.0, z + THICK])
            }
            _ => ([x + THIN, y, z], [x + THICK, y + 1.0, z + 1.0]),
        });
    }

    // **A twig seen alone is aimed at in the middle of its cell**, half a
    // cell across and the whole of it tall. The whole cell would put a
    // metre of crack in the air round a pencil-thin stem and let a player
    // break a sapling while aiming at the grass beside it. The exact wood is
    // not knowable here -- which way its arms reach depends on the wood next
    // to it -- so the box is the part every twig has, the knot at the centre.
    // A caller that can see the world aims at the wood itself
    // (`block_box_for_aim_near`), and the ray under the crosshair does.
    // **A spike of dripstone is aimed at round its whole drawing**: the foot
    // of the largest is half a cell across, and a box the width of its body
    // would let a ray at the base go on to the rock behind. The full height
    // of its spike, so the cracks are drawn where the spike is.
    if crate::dripstone::in_tiers(block) {
        let (x, y, z) = (bx as f32, by as f32, bz as f32);
        let (lo, hi) = crate::dripstone::tiers(block).fold(([16.0f32; 3], [0.0f32; 3]), |(lo, hi), (from, to)| {
            ([lo[0].min(from[0]), lo[1].min(from[1]), lo[2].min(from[2])], [hi[0].max(to[0]), hi[1].max(to[1]), hi[2].max(to[2])])
        });
        return Some((
            [x + lo[0] / 16.0, y + lo[1] / 16.0, z + lo[2] / 16.0],
            [x + hi[0] / 16.0, y + hi[1] / 16.0, z + hi[2] / 16.0],
        ));
    }
    if crate::types::is_twig(block) {
        let (x, y, z) = (bx as f32, by as f32, bz as f32);
        return Some(([x + 0.25, y, z + 0.25], [x + 0.75, y + 1.0, z + 0.75]));
    }
    // **Stakes driven into a wall are aimed at round their spikes**
    // (`misc/stake_wall.bbmodel`): out from the wall three quarters of the
    // cell, from under a quarter up to three quarters. The cross box below
    // is the whole cell, which put the cracks and the click in the empty
    // corners round three points. A stake standing on the ground leans out
    // to every side of its cell and to its top, and the cross box is what
    // is drawn of it already. The client holds both to the drawing
    // (`a_stake_is_aimed_at_round_what_is_drawn_of_it`).
    if crate::types::is_stake(block) && !crate::types::stake_is_upright(block) {
        let (lo, hi) = turned_against_its_wall(DRIVEN_STAKE_AIM, crate::types::block_facing(block).quarters());
        let (x, y, z) = (bx as f32, by as f32, bz as f32);
        return Some(([x + lo[0], y + lo[1], z + lo[2]], [x + hi[0], y + hi[1], z + hi[2]]));
    }
    // A piece of palm with nothing known round it: its upright post. See
    // `block_box_for_aim_near` for the palm as it stands.
    if block_kind(block) == BLOCK_PALM_TRUNK {
        return block_box(block, bx, by, bz);
    }

    // **A door is aimed at where its boards are**, the box it is walked
    // into: the rack's argument, and a sharper one, because the thing a
    // player aims at through an open doorway is the room beyond it -- a
    // whole-cell box would put the doorway itself in the way of every
    // swing through it, and draw the breaking cracks in the air where the
    // door used to be shut.
    if crate::types::is_door(block) {
        return block_box(block, bx, by, bz);
    }
    // ...and a prickly pear round its pads, for the same reason.
    if block_kind(block) == crate::types::BLOCK_CACTUS {
        return block_box(block, bx, by, bz);
    }
    // ...and a pile of logs round its logs, for the same reason: a lone log
    // aimed at through a whole cell of outline was the cube it no longer is.
    if crate::pit::pile_extent(block).is_some() {
        return block_box(block, bx, by, bz);
    }
    // ...and a cell of a lean-to round the thatch it holds (`lean_to::extent`):
    // its row's two eighths would be a box on the floor under a roof.
    if crate::lean_to::is_lean_to(block) {
        return block_box(block, bx, by, bz);
    }

    // **A chair is aimed at up to the top of its back**, which is the
    // whole cell tall. Its row collides at the seat -- a sitter's feet
    // rest there -- and the table-row box below would stop at the seat
    // too, so a player aiming at the back of a chair would have hit
    // whatever stood behind it and broken that instead.
    if crate::types::block_kind(block) == crate::types::BLOCK_CHAIR {
        let (x, y, z) = (bx as f32, by as f32, bz as f32);
        return Some(([x, y, z], [x + 1.0, y + 1.0, z + 1.0]));
    }

    // Fractions of the cell: (inset on x/z, height).
    // A carcass is aimed at as the animal lying on its side, not as the
    // slab its table row collides as: the whole cell across, and as
    // tall as the animal is wide, or the top half of a deer's flank
    // could not be hit and the settling outline drew a plate under it.
    // The client's model has the exact figure; this is the shared
    // approximation both sides agree on.
    //
    // **The figure itself now** (`carcass::lie_box`): the client draws the
    // model along the way the block lies, and this is that model's box, out of
    // the cell at its ends. It was the whole cell and six tenths high whatever
    // the animal -- a hare's carcass outlined as a crate, a deer's head
    // outside its own outline.
    if let Some(figure) = crate::carcass::lie_box(block) {
        return Some(cell_box(bx, by, bz, figure));
    }
    // **A thing set down is aimed at round what is drawn**, not across its
    // cell: its row's eighth is the whole cell wide, and a click at the grass
    // beside a knife would take the knife. A little wider than the drawing
    // (`logic::entities::SET_DOWN_DRAWN` is 0.45 across), so a short blade
    // turned any way is still inside it.
    if crate::types::is_set_down(block) {
        let (x, y, z) = (bx as f32, by as f32, bz as f32);
        return Some(([x + 0.2, y, z + 0.2], [x + 0.8, y + 0.125, z + 0.8]));
    }
    // **A plant is aimed at where it is drawn** (`plant_spot`): the box
    // round its two planes, wherever in its cell they stand and whichever
    // way they are turned. It was the whole cell less a hundredth -- "the
    // tallest and widest a tuft may come out" -- while the mesher's jitter
    // was a fourteenth of a block; with a plant that wanders a sixth and
    // turns any way, the whole cell is a click on the bare grass beside a
    // flower that pulls the flower up.
    //
    // Never narrower than `AIMABLE_PLANT` across, kept in the cell: a small
    // plant turned square to the grid is two thirds of a block wide, and a
    // box the width of its stem would be the pebble's problem again.
    //
    // **Plants only** -- what a knife or a hand gathers (`Work::Plant`).
    // Every other cross that reaches this far keeps the whole cell below:
    // it is drawn by the same planes, and a box bigger than a drawing is a
    // click a hair early, where a box smaller than it is a click that goes
    // through the thing into the ground behind.
    // **A bine of hop is aimed at round its two strands** (`plant_spot::
    // bine_strands`), which are not the cross a spot's planes are: the box of
    // the cross was half as wide again as anything drawn ("коллизия больше
    // самой лианы"). Not widened to `AIMABLE_PLANT` below -- the strands are
    // square to each other, so the box is never a sliver from any side.
    if block_kind(block) == crate::types::BLOCK_HOP {
        let (min, max) = crate::plant_spot::bine_bounds([bx, by, bz]);
        let (x, y, z) = (bx as f32, by as f32, bz as f32);
        return Some(([x + min[0], y + min[1], z + min[2]], [x + max[0], y + max[1], z + max[2]]));
    }
    if is_cross(block) && crate::blocks::definition(block).work == crate::blocks::Work::Plant {
        const AIMABLE_PLANT: f32 = 0.5;
        let spot = crate::plant_spot::spot([bx, by, bz], block);
        let (mut min, mut max) = spot.bounds();
        for axis in [0, 2] {
            if max[axis] - min[axis] < AIMABLE_PLANT {
                let middle = (min[axis] + max[axis]) * 0.5;
                min[axis] = (middle - AIMABLE_PLANT * 0.5).clamp(0.0, 1.0 - AIMABLE_PLANT);
                max[axis] = min[axis] + AIMABLE_PLANT;
            }
        }
        let (x, y, z) = (bx as f32, by as f32, bz as f32);
        return Some(([x + min[0], y + min[1], z + min[2]], [x + max[0], y + max[1], z + max[2]]));
    }
    // **A pebble is aimed at round its stones** (`ground::pebble_bounds`),
    // which stand three sixteenths tall and reach two from the cell's edge:
    // the box of a stone picture, a wafer a thirteenth in from the edge, left
    // their tops and their outer flanks outside what a ray could hit -- a
    // stone drawn where it could not be broken.
    if crate::ground::is_pebble(block) {
        let (min, max) = crate::ground::pebble_bounds();
        let (x, y, z) = (bx as f32, by as f32, bz as f32);
        return Some(([x + min[0], y + min[1], z + min[2]], [x + max[0], y + max[1], z + max[2]]));
    }
    let (inset, height) = if is_flat(block) {
        // A stone lying on the ground. Thin, but not infinitely thin --
        // a zero-height box can only be hit by a ray exactly level with
        // it, which is a box nobody can click. The inset comes from the
        // block, because a coating of ash covers its cell and a pebble
        // does not: see `types::flat_inset`.
        //
        // The height starts where the quad does, so the box a coating
        // offers begins at the floor of its cell and the box an object
        // offers begins at the lift it is drawn at. Aiming at the ash
        // *under* a pebble is then a question the geometry can answer.
        (crate::types::flat_inset(block), crate::types::flat_lift(block) + 0.08)
    } else if is_cross(block) {
        // Any other cross: the whole cell, a hair in -- the tallest and
        // widest the planes may come out (`plant_spot`).
        (0.01, 1.0)
    } else {
        (0.0, block_height(block))
    };
    let (x, y, z) = (bx as f32, by as f32, bz as f32);
    Some((
        [x + inset, y, z + inset],
        [x + 1.0 - inset, y + height, z + 1.0 - inset],
    ))
}

/// Where along a ray it enters an axis-aligned box, if it does at all.
///
/// The slab method, the same one `ray_hits_player` uses on a player: a
/// box is the intersection of three pairs of parallel planes, so the ray
/// is inside it over the intersection of the three intervals. Shared by
/// the client's block raycast, which needs it per candidate cell.
pub fn ray_hits_box(
    origin: [f32; 3],
    dir: [f32; 3],
    min: [f32; 3],
    max: [f32; 3],
    max_distance: f32,
) -> Option<f32> {
    ray_box_entry(origin, dir, min, max, max_distance).map(|(distance, _)| distance)
}

/// Where a ray first meets a pad or a limb of the crown drawn by the clump
/// `block` whose world cell is `cell`, a crown of `size`
/// (`opuntia::crown_size`), standing at `at` in the ray's own frame: the
/// distance and the face, as [`ray_box_entry`] gives them. See
/// `opuntia::crown_extent` for why the pieces and not a box round them.
///
/// **Two cells, because the shape is the world cell's** (`opuntia::turn_of`
/// and the crown's rolls hash it) while a ray is cast in a frame round the
/// eye (`physics::Local`): asked with the frame's cell, the crown hit was
/// a different crown from the one drawn.
pub fn crown_entry(
    block: BlockId,
    cell: (i32, i32, i32),
    at: (i32, i32, i32),
    size: u8,
    origin: [f32; 3],
    dir: [f32; 3],
    max_distance: f32,
) -> Option<(f32, Option<usize>)> {
    let (x, y, z) = (at.0 as f32, at.1 as f32, at.2 as f32);
    crate::opuntia::crown_boxes(block, cell, size)
        .filter_map(|(min, max)| {
            ray_box_entry(origin, dir, [x + min[0], y + min[1], z + min[2]], [x + max[0], y + max[1], z + max[2]], max_distance)
        })
        .filter(|&(distance, _)| distance <= max_distance)
        .min_by(|a, b| a.0.total_cmp(&b.0))
}

/// `ray_hits_box`, and **which face it came in through**.
///
/// The face is the axis whose near plane the entry distance came from,
/// or `None` for a ray that began inside the box, where there is no face
/// to name.
///
/// Placing a block is what needs it. A new block goes in the cell across
/// the face that was clicked, and while everything filled its cell that
/// was the same thing as the cell the ray came from -- so the caller
/// could simply remember the previous cell and never ask. It stopped
/// being the same thing when blocks started filling part of a cell: a
/// shallow look along a drift of snow crosses several cells *above* the
/// drift and then enters one of them through the drift's top, so the
/// cell the ray came from is the drift next door and the face that was
/// hit points at the sky.
pub fn ray_box_entry(
    origin: [f32; 3],
    dir: [f32; 3],
    min: [f32; 3],
    max: [f32; 3],
    max_distance: f32,
) -> Option<(f32, Option<usize>)> {
    let mut enter = 0.0f32;
    let mut leave = max_distance;
    let mut face = None;
    for axis in 0..3 {
        if dir[axis].abs() < 1e-9 {
            // Parallel to this pair of planes: either always between
            // them or never.
            if origin[axis] < min[axis] || origin[axis] > max[axis] {
                return None;
            }
            continue;
        }
        let inverse = 1.0 / dir[axis];
        let mut near = (min[axis] - origin[axis]) * inverse;
        let mut far = (max[axis] - origin[axis]) * inverse;
        if near > far {
            std::mem::swap(&mut near, &mut far);
        }
        // The last axis to push the entry back is the one whose plane
        // the ray is actually crossing when it goes in; the others were
        // already behind it. An entry still at zero means the ray
        // started inside, and no face was crossed at all.
        if near > enter {
            enter = near;
            face = Some(axis);
        }
        leave = leave.min(far);
        if enter > leave {
            return None;
        }
    }
    Some((enter, face))
}

/// Does the block at (bx, by, bz) overlap the player standing with
/// their feet at `feet`?
///
/// Touching exactly counts as not overlapping: standing precisely on top
/// of a block must not make the block you're standing on unplaceable,
/// and the same goes for a wall you're flush against.
///
/// Takes the block rather than only its cell because a layer of snow at
/// your feet is not inside you and a full block is. Refusing to lay a
/// single layer on the ground you are standing on would make the
/// commonest placement in the game impossible.
///
/// **What you can step onto is not inside you.** A block whose top ends
/// up no more than `PLAYER_STEP_HEIGHT` above the feet is something the
/// player stands *on*: the physics lifts them onto it in the same frame
/// it appears (see the client's `settle_onto_step`), so calling it an
/// obstruction would refuse the one placement players make constantly
/// -- looking down and laying material where they stand -- to prevent a
/// burial that cannot happen. A whole block is a metre tall and stays
/// refused, which is the case this check was written for.
///
/// `feet` is an `f64`, and the test is made from the block's own cell: the
/// feet are moved into it rather than the box out to the world, because a
/// box out at ten million blocks has no half-blocks left in `f32` (see
/// `for_each_block_box_f64`) and a placement beside a player there was
/// refused or let through by a rounding.
pub fn block_overlaps_player(
    feet: (f64, f64, f64),
    bx: i32,
    by: i32,
    bz: i32,
    block: BlockId,
) -> bool {
    let Some((min_b, max_b)) = block_box(block, 0, by, 0) else {
        return false;
    };
    let (px, py, pz) = ((feet.0 - f64::from(bx)) as f32, feet.1 as f32, (feet.2 - f64::from(bz)) as f32);
    if max_b[1] - py <= PLAYER_STEP_HEIGHT {
        return false;
    }
    let min_x = px - PLAYER_HALF_WIDTH;
    let max_x = px + PLAYER_HALF_WIDTH;
    let min_y = py;
    let max_y = py + PLAYER_HEIGHT;
    let min_z = pz - PLAYER_HALF_WIDTH;
    let max_z = pz + PLAYER_HALF_WIDTH;

    min_x < max_b[0]
        && max_x > min_b[0]
        && min_y < max_b[1]
        && max_y > min_b[1]
        && min_z < max_b[2]
        && max_z > min_b[2]
}

/// How far along a ray a player's collider starts, if the ray reaches
/// it at all.
///
/// The slab method: a box is the intersection of three pairs of parallel
/// planes, so the ray is inside it over the intersection of the three
/// intervals it spends between each pair. Cheap, exact, and it needs no
/// special case for a ray parallel to an axis -- the division by zero
/// gives an infinite interval, which is the right answer.
///
/// Here rather than in the client because it answers the same question
/// `block_overlaps_player` does -- where a player *is* -- and the client
/// aiming at someone the server does not think is there is exactly the
/// disagreement this module exists to prevent. `dir` need not be
/// normalised; the distance comes back in units of it, so pass a unit
/// vector if the answer is to be in blocks.
///
/// Measured from the eye: `feet` less `origin` in `f64`, and only then
/// narrowed, for `block_overlaps_player`'s reason.
pub fn ray_hits_player(
    origin: (f64, f64, f64),
    dir: (f32, f32, f32),
    feet: (f64, f64, f64),
    max_distance: f32,
) -> Option<f32> {
    let feet = ((feet.0 - origin.0) as f32, (feet.1 - origin.1) as f32, (feet.2 - origin.2) as f32);
    let min = [
        feet.0 - PLAYER_HALF_WIDTH,
        feet.1,
        feet.2 - PLAYER_HALF_WIDTH,
    ];
    let max = [
        feet.0 + PLAYER_HALF_WIDTH,
        feet.1 + PLAYER_HEIGHT,
        feet.2 + PLAYER_HALF_WIDTH,
    ];
    let origin = [0.0f32; 3];
    let dir = [dir.0, dir.1, dir.2];

    let mut enter = 0.0f32;
    let mut leave = max_distance;
    for axis in 0..3 {
        let inverse = 1.0 / dir[axis];
        let mut near = (min[axis] - origin[axis]) * inverse;
        let mut far = (max[axis] - origin[axis]) * inverse;
        if near > far {
            std::mem::swap(&mut near, &mut far);
        }
        // NaN, which is what a zero direction on an axis the origin is
        // exactly on produces, must not widen the interval.
        if near.is_nan() || far.is_nan() {
            return None;
        }
        enter = enter.max(near);
        leave = leave.min(far);
        if enter > leave {
            return None;
        }
    }
    Some(enter)
}

/// A world position widened to the `f64` it is kept in. See
/// `PROTOCOL_VERSION`'s fifty-seven for why positions are `f64`.
#[inline]
pub fn wide(p: (f32, f32, f32)) -> (f64, f64, f64) {
    (f64::from(p.0), f64::from(p.1), f64::from(p.2))
}

/// A world position narrowed to `f32`, for the reads that decide rather than
/// move -- an animal choosing where to run, a chest asked whether somebody is
/// at it -- where a sixteenth of a block a million blocks out changes nothing.
/// Nothing that is moved, collided or drawn goes through here.
#[inline]
pub fn narrow(p: (f64, f64, f64)) -> (f32, f32, f32) {
    (p.0 as f32, p.1 as f32, p.2 as f32)
}

#[cfg(test)]
#[path = "geometry_tests.rs"]
mod tests;

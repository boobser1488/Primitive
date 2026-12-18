//! Builds a lived-in Bronze Age homestead into a real world and saves it,
//! without a person at the keyboard.
//!
//! ## Why this exists
//!
//! The game is called a Minecraft clone by everybody who has seen one
//! screenshot of it, and the screenshots were the reason: a wide view of
//! a generated hillside is a wide view of cubes, whatever the cubes are
//! made to mean. What this game has that the other one does not is in a
//! *settlement* -- walls laid as wattle and daubed, a dry stone wall a
//! sheep will not climb, a thatched roof with a smoke hole over a lit
//! hearth, hides stretched on frames, fish hung on a rack, a haystack by
//! the pen, a field with a ditch off the river, a raft at a jetty -- and
//! no player has one in the first hour. So a photograph of it needs one
//! built, and built the same way every time: the next release wants the
//! same pictures retaken, and a trailer wants the same place filmed.
//!
//! ```text
//! PRIMITIVE_WORLD_DIR=C:/.../flatcraft/saves/homestead \
//!     cargo test --release -p primitive_server --test homestead -- --ignored --nocapture
//! ```
//!
//! writes a summer world at that path, and a winter one beside it with
//! `-winter` on the name -- the same buildings under snow, the river
//! frozen at the bank, the field put to bed. Both open with
//! `PRIMITIVE_AUTOSTART`, and `tools/checks/shoot_homestead.ps1` photographs
//! them from `tools/checks/homestead_shots.txt`.
//!
//! ## How it builds
//!
//! **Through the server, with blocks the game has and states the game
//! can reach.** Every wall is laid through `build::lay` exactly as a
//! player's trowel lays it -- stake, rods, daub, dried -- so a wall here
//! is the id a player's wall would be, not an id that only looks right.
//! The racks are hung through the server's own rack store, the animals
//! are spawned and kept the way a scenario keeps them, the raft is put on
//! the water by the launch a player's click makes. Nothing is a block
//! the game cannot make; the tool only saves the evenings of play.
//!
//! **On a real generated world**, seed `SEED`: a level meadow on a river
//! bank found by `cargo run -p primitive_shared --example scout`, its
//! `homestead` list. The plan is written in a frame of its own -- `u`
//! toward the water, `v` along the bank -- and turned onto the world by
//! `Plan::at`, so moving the homestead to another bank is changing four
//! constants rather than rewriting every wall.
//!
//! Rejected: **building it in the test world**. It is flat to the horizon
//! and laid out in plots, which is exactly the picture this is meant to
//! replace. Rejected too: **a structure the generator draws** (as ruins
//! are). It would put a finished house in every world a player makes,
//! which is the opposite of the game.

use std::time::Duration;

use primitive_server::settings::ServerSettings;
use primitive_server::RunOptions;
use primitive_shared::animals::Species;
use primitive_shared::build::{dried, lay};
use primitive_shared::husbandry::Keeping;
use primitive_shared::inventory::Inventory;
use primitive_shared::types::{Axis, BlockId, Facing};
use primitive_shared::types::*;
use primitive_shared::worldgen::{Preset, Scale, WorldGen, Zone};

/// The world's seed.
const SEED: u32 = 1337;
/// The middle of the yard, in world columns: the doorstep is a few
/// blocks toward the land from here. A meadow at the edge of the birch
/// wood on the east bank of the river that runs down to the sea west of
/// the origin, with the hills and the snow on the peaks behind it to the
/// east -- the top of `scout 1337 temperate 24`'s `homestead` list once
/// the beaches are left out (a beach is no place for a field).
const ORIGIN: (i32, i32) = (-85, -24);
/// Which way the water is from the yard.
const WATER: Facing = Facing::West;
/// How far the first column of river is from `ORIGIN`, along `WATER`.
const SHORE: i32 = 14;

/// The homestead's own frame laid on the world: `u` runs toward the water
/// and `v` along the bank, both from `ORIGIN`, and `y` is the world's.
struct Plan<'a> {
    server: &'a primitive_server::Server,
    gen: WorldGen,
    /// The house's floor: a pad cut a block above the yard.
    y0: i32,
    /// The yard's turf, the level everything outside stands on.
    yard: i32,
    /// The river's surface.
    water: i32,
    /// What the meadow's turf and the soil under it are here, so a pad
    /// that was cut or filled is the same ground as the field beside it.
    turf: BlockId,
    soil: BlockId,
}

impl Plan<'_> {
    /// The world column of a cell of the plan.
    fn at(&self, u: i32, v: i32) -> (i32, i32) {
        let (wx, wz) = WATER.step();
        let (ax, az) = self.turn(Facing::East).step();
        (ORIGIN.0 + u * wx + v * ax, ORIGIN.1 + u * wz + v * az)
    }

    /// A facing written in the plan's frame -- `South` is toward the
    /// water, `East` along the bank toward `+v` -- as the world has it.
    fn turn(&self, local: Facing) -> Facing {
        let quarter = |f: Facing| f as i32;
        let by = (quarter(WATER) - quarter(Facing::South)).rem_euclid(4);
        match (quarter(local) + by).rem_euclid(4) {
            0 => Facing::North,
            1 => Facing::East,
            2 => Facing::South,
            _ => Facing::West,
        }
    }

    /// Whether a run along the plan's `v` is a run along the world's x --
    /// which decides which way a log lies and a wattle panel runs.
    fn v_is_x(&self) -> bool {
        matches!(WATER, Facing::North | Facing::South)
    }

    fn axis_along_v(&self) -> Axis {
        if self.v_is_x() { Axis::X } else { Axis::Z }
    }

    fn axis_along_u(&self) -> Axis {
        if self.v_is_x() { Axis::Z } else { Axis::X }
    }

    fn set(&self, u: i32, y: i32, v: i32, block: BlockId) {
        let (x, z) = self.at(u, v);
        self.server.place_block(x, y, z, block);
    }

    fn get(&self, u: i32, y: i32, v: i32) -> BlockId {
        let (x, z) = self.at(u, v);
        self.server.block_at(x, y, z).unwrap_or(BLOCK_AIR)
    }

    /// The top of the ground in a column -- turf, soil, rock, sand -- with
    /// the trees, the plants and the water over it left out. `None` where
    /// the column is water to its bed.
    fn ground(&self, u: i32, v: i32) -> (i32, bool) {
        let (x, z) = self.at(u, v);
        let guess = self.gen.height_at(x, z);
        let mut y = guess + 24;
        let mut wet = false;
        while y > guess - 24 {
            let block = self.server.block_at(x, y, z).unwrap_or(BLOCK_AIR);
            if is_ground(block) {
                return (y, wet);
            }
            if is_liquid(block) {
                wet = true;
            }
            y -= 1;
        }
        (guess, wet)
    }

    /// Cuts or fills a column to `top`: turf on top (or `cap`), the soil
    /// under it down to whatever was there, and air above it to the sky
    /// -- trees, grass and all.
    fn level(&self, u: i32, v: i32, top: i32, cap: BlockId) {
        let (ground, _) = self.ground(u, v);
        for y in (top + 1)..=(top.max(ground) + 30) {
            if self.get(u, y, v) != BLOCK_AIR {
                self.set(u, y, v, BLOCK_AIR);
            }
        }
        for y in (ground.min(top) - 3)..top {
            if !is_ground(self.get(u, y, v)) || y > ground {
                self.set(u, y, v, self.soil);
            }
        }
        self.set(u, top, v, cap);
    }

    /// Takes away everything standing on the ground of a rectangle of the
    /// plan: grass, flowers, saplings. Trees go with `fell_trees`.
    fn weed(&self, u0: i32, u1: i32, v0: i32, v1: i32) {
        for u in u0..=u1 {
            for v in v0..=v1 {
                let (ground, wet) = self.ground(u, v);
                if wet {
                    continue;
                }
                for y in ground + 1..=ground + 3 {
                    let block = self.get(u, y, v);
                    if block != BLOCK_AIR && !is_collidable(block) {
                        self.set(u, y, v, BLOCK_AIR);
                    }
                }
            }
        }
    }

    /// Takes down every tree whose trunk stands in a rectangle of the plan,
    /// crown and all -- the clearing a settler makes -- and nothing else.
    ///
    /// A flood from the foot of each trunk through wood and leaves, held to
    /// a few blocks round the trunk: a tree's crown is its own, and a flood
    /// with no bound would take the next tree it touched and the next.
    fn fell_trees(&self, u0: i32, u1: i32, v0: i32, v1: i32) {
        let mut trunks = Vec::new();
        for u in u0..=u1 {
            for v in v0..=v1 {
                // The lowest timber a few cells either side of the ground:
                // a trunk does not always stand on the turf `ground` finds --
                // on a boulder, on its own roots, in a hollow -- and a trunk
                // missed here is a trunk that holds up the crown afterwards.
                let (ground, _) = self.ground(u, v);
                let (x, z) = self.at(u, v);
                // A young tree's trunk is a bough, not a log (`types::branch`):
                // thin wood is wood too.
                if let Some(y) = (ground - 3..=ground + 4)
                    .find(|&y| self.server.block_at(x, y, z).is_some_and(|b| is_timber(b) || is_branch(b)))
                {
                    trunks.push((x, y, z));
                }
            }
        }
        for (tx, ty, tz) in trunks {
            let mut stack = vec![(tx, ty, tz)];
            let mut seen = std::collections::HashSet::new();
            while let Some((x, y, z)) = stack.pop() {
                if !seen.insert((x, y, z)) || (x - tx).abs() > 9 || (z - tz).abs() > 9 || y > ty + 40 || y < ty {
                    continue;
                }
                let block = self.server.block_at(x, y, z).unwrap_or(BLOCK_AIR);
                if !is_tree(block) {
                    continue;
                }
                self.server.place_block(x, y, z, BLOCK_AIR);
                for (dx, dy, dz) in [(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)] {
                    stack.push((x + dx, y + dy, z + dz));
                }
            }
        }
    }

    /// The box, in world cells, that a rectangle of the plan covers with
    /// `margin` more round it, from a little under the river to well over
    /// the tallest crown.
    fn world_box(&self, u0: i32, u1: i32, v0: i32, v1: i32, margin: i32) -> Box3 {
        let (a, b) = (self.at(u0 - margin, v0 - margin), self.at(u1 + margin, v1 + margin));
        Box3 { x0: a.0.min(b.0), x1: a.0.max(b.0), z0: a.1.min(b.1), z1: a.1.max(b.1), y0: self.water - 2, y1: self.yard + 48 }
    }

    /// Every tree cell in `area` that a standing tree holds up: the wood
    /// flooded from each trunk on the ground through timber and limbs, and
    /// the leaves and hives that wood reaches **in six cells or fewer**.
    ///
    /// Bounded on purpose. The first version let leaves hold leaves, and a
    /// wood is one canopy leaf to leaf from end to end: every orphan in the
    /// clearing was held up by a birch fifty blocks off, and the first
    /// photographs had red squares hanging in the sky over the yard. Six
    /// is a little over the reach a leaf has from its twig in the trees this
    /// world grows: four took the outer leaves off crowns nobody felled.
    fn held_trees(&self, area: &Box3) -> std::collections::HashSet<(i32, i32, i32)> {
        const LEAF_REACH: u8 = 6;
        const SIDES: [(i32, i32, i32); 6] = [(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)];
        let block = |x: i32, y: i32, z: i32| self.server.block_at(x, y, z).unwrap_or(BLOCK_AIR);
        let mut held = std::collections::HashSet::new();
        let mut stack = Vec::new();
        for x in area.x0..=area.x1 {
            for z in area.z0..=area.z1 {
                for y in area.y0..=area.y1 {
                    let under = block(x, y - 1, z);
                    if is_wood(block(x, y, z)) && is_collidable(under) && !is_tree(under) {
                        stack.push((x, y, z));
                    }
                }
            }
        }
        while let Some((x, y, z)) = stack.pop() {
            if !area.contains(x, y, z) || held.contains(&(x, y, z)) || !is_wood(block(x, y, z)) {
                continue;
            }
            held.insert((x, y, z));
            for (dx, dy, dz) in SIDES {
                stack.push((x + dx, y + dy, z + dz));
            }
        }
        let mut front: Vec<(i32, i32, i32)> = held.iter().copied().collect();
        for _ in 0..LEAF_REACH {
            let mut next = Vec::new();
            for (x, y, z) in front {
                for (dx, dy, dz) in SIDES {
                    let at = (x + dx, y + dy, z + dz);
                    if area.contains(at.0, at.1, at.2) && !held.contains(&at) && is_tree(block(at.0, at.1, at.2)) {
                        held.insert(at);
                        next.push(at);
                    }
                }
            }
            front = next;
        }
        held
    }

    /// Takes down everything of a tree in a rectangle of the plan that no
    /// standing trunk holds up any more -- leaves, limbs, a hive -- after
    /// the felling. The flood that decides it runs over a margin past the
    /// rectangle, so a tree outside keeps the part of its crown that leans
    /// in.
    fn clear_orphans(&self, u0: i32, u1: i32, v0: i32, v1: i32) {
        let held = self.held_trees(&self.world_box(u0, u1, v0, v1, 10));
        let inner = self.world_box(u0, u1, v0, v1, 0);
        for x in inner.x0..=inner.x1 {
            for z in inner.z0..=inner.z1 {
                for y in inner.y0..=inner.y1 {
                    let block = self.server.block_at(x, y, z).unwrap_or(BLOCK_AIR);
                    if is_tree(block) && !held.contains(&(x, y, z)) {
                        self.server.place_block(x, y, z, BLOCK_AIR);
                    }
                }
            }
        }
    }

    /// **Nothing in the pictures hangs in the air.** Every tree cell in a
    /// rectangle of the plan held up by a standing trunk, and every plant
    /// standing on ground it can grow on (`types::can_grow_on`) -- or the
    /// list of what is not, which the builder refuses to save over.
    ///
    /// A check rather than a hope, because the eye finds a floating leaf in
    /// a photograph before it finds the house: the first set of pictures was
    /// sent back for exactly that, twice.
    fn floating(&self, u0: i32, u1: i32, v0: i32, v1: i32) -> Vec<String> {
        let held = self.held_trees(&self.world_box(u0, u1, v0, v1, 10));
        let inner = self.world_box(u0, u1, v0, v1, 0);
        let mut wrong = Vec::new();
        for x in inner.x0..=inner.x1 {
            for z in inner.z0..=inner.z1 {
                for y in inner.y0..=inner.y1 {
                    let block = self.server.block_at(x, y, z).unwrap_or(BLOCK_AIR);
                    let kind = block_name(block_kind(block));
                    if is_tree(block) && !held.contains(&(x, y, z)) {
                        wrong.push(format!("{kind} at {x},{y},{z} is held up by no tree"));
                    } else if is_plant(block) {
                        let under = self.server.block_at(x, y - 1, z).unwrap_or(BLOCK_AIR);
                        let ok = can_grow_on(block, under) || is_plant_top(block) && block_kind(under) == block_kind(block);
                        if !ok {
                            wrong.push(format!("{kind} at {x},{y},{z} stands on {}", block_name(block_kind(under))));
                        }
                    }
                }
            }
        }
        wrong
    }

    /// **Nothing in the pictures is a thing no player could have put
    /// there**: every cell of a rectangle of the plan that `misplaced`
    /// refuses, or the list of them, which the builder refuses to save over.
    ///
    /// `floating` asks it of plants and trees; this asks it of what the
    /// builder set down itself, which `set` takes on trust. Written for two
    /// that got through: a bowl and a jug of water on the house floor, and a
    /// pair of torches by the path that were only their flames.
    fn unplaceable(&self, u0: i32, u1: i32, v0: i32, v1: i32) -> Vec<String> {
        let inner = self.world_box(u0, u1, v0, v1, 0);
        let mut wrong = Vec::new();
        for x in inner.x0..=inner.x1 {
            for z in inner.z0..=inner.z1 {
                for y in inner.y0..=inner.y1 {
                    let block = self.server.block_at(x, y, z).unwrap_or(BLOCK_AIR);
                    if block == BLOCK_AIR || is_plant(block) {
                        continue;
                    }
                    let (dx, dy, dz) = support_at(block);
                    let support = self.server.block_at(x + dx, y + dy, z + dz).unwrap_or(BLOCK_AIR);
                    if let Some(why) = misplaced(block, support) {
                        wrong.push(format!("{} at {x},{y},{z} {why}", block_name(block_kind(block))));
                    }
                }
            }
        }
        wrong
    }

    /// Takes away the generator's boulders and the stones lying loose in a
    /// rectangle of the plan: any rock over the generator's own ground.
    ///
    /// **For the pictures, not for the world.** A boulder is a fine thing to
    /// find on a walk, and in a photograph of a clearing a scatter of pale
    /// cubes on the grass reads as blocks somebody left there; the owner's
    /// first look at the set was that they float. What stands under water
    /// is given back to the river rather than to the air.
    fn clear_boulders(&self, u0: i32, u1: i32, v0: i32, v1: i32) {
        let area = self.world_box(u0, u1, v0, v1, 0);
        for x in area.x0..=area.x1 {
            for z in area.z0..=area.z1 {
                let natural = self.gen.height_at(x, z);
                for y in natural + 1..=natural + 6 {
                    let block = self.server.block_at(x, y, z).unwrap_or(BLOCK_AIR);
                    if primitive_shared::ground::rock_of(block).is_none() {
                        continue;
                    }
                    let wet = y <= self.water
                        && [(1, 0), (-1, 0), (0, 1), (0, -1)]
                            .into_iter()
                            .any(|(dx, dz)| self.server.block_at(x + dx, y, z + dz).is_some_and(is_liquid));
                    self.server.place_block(x, y, z, if wet { BLOCK_WATER } else { BLOCK_AIR });
                }
            }
        }
    }

    /// **Nothing built stands over a hole.** Every column of a rectangle,
    /// from its top ground down six cells, filled where the cut and fill
    /// left air under turf -- an overhang of grass under the pen's fence was
    /// the one the owner found, at the edge of a levelled margin.
    fn fill_hollows(&self, u0: i32, u1: i32, v0: i32, v1: i32) {
        let area = self.world_box(u0, u1, v0, v1, 0);
        for x in area.x0..=area.x1 {
            for z in area.z0..=area.z1 {
                let Some(top) = (area.y0..=self.yard + 12).rev().find(|&y| self.server.block_at(x, y, z).is_some_and(is_ground)) else {
                    continue;
                };
                for y in (top - 6).max(area.y0)..top {
                    let block = self.server.block_at(x, y, z).unwrap_or(BLOCK_AIR);
                    if block == BLOCK_AIR || (!is_collidable(block) && !is_liquid(block)) {
                        self.server.place_block(x, y, z, self.soil);
                    }
                }
            }
        }
    }

    /// Takes out every plant in a rectangle standing on what it cannot grow
    /// on -- a tuft on a stone, a flower left on a wall top -- the plants'
    /// half of `floating`, put right rather than reported.
    fn weed_misplaced(&self, u0: i32, u1: i32, v0: i32, v1: i32) {
        let inner = self.world_box(u0, u1, v0, v1, 0);
        for x in inner.x0..=inner.x1 {
            for z in inner.z0..=inner.z1 {
                for y in inner.y0..=inner.y1 {
                    let block = self.server.block_at(x, y, z).unwrap_or(BLOCK_AIR);
                    if !is_plant(block) {
                        continue;
                    }
                    let under = self.server.block_at(x, y - 1, z).unwrap_or(BLOCK_AIR);
                    let tall = is_plant_top(block) && block_kind(under) == block_kind(block);
                    if !can_grow_on(block, under) && !tall {
                        self.server.place_block(x, y, z, BLOCK_AIR);
                        if is_tall_plant(block) && !is_plant_top(block) {
                            self.server.place_block(x, y + 1, z, BLOCK_AIR);
                        }
                    }
                }
            }
        }
    }

    /// A wall cell of wattle, daubed and dried, running along `v` (or `u`):
    /// a stake, three rods woven through it, two trowels of daub, and a dry
    /// day. `build::lay` is asked at every stage, so this is the id a
    /// player's own wall would be.
    fn wattle(&self, u: i32, y: i32, v: i32, along_v: bool) {
        let along_x = along_v == self.v_is_x();
        let stake = BLOCK_STAKE | STAKE_UPRIGHT;
        let woven = lay(stake, BLOCK_STICK, false, BLOCK_COBBLESTONE, along_x).expect("rods on a stake").result;
        let daubed = lay(woven, BLOCK_DAUB, false, BLOCK_COBBLESTONE, along_x).expect("daub on rods").result;
        self.set(u, y, v, dried(daubed));
    }

    /// A hurdle: a stake with rods woven through it and no daub -- the
    /// fence a pen is made of, see-through and a cell high.
    fn hurdle(&self, u: i32, y: i32, v: i32, along_v: bool) {
        let along_x = along_v == self.v_is_x();
        let stake = BLOCK_STAKE | STAKE_UPRIGHT;
        let woven = lay(stake, BLOCK_STICK, false, BLOCK_COBBLESTONE, along_x).expect("rods on a stake").result;
        self.set(u, y, v, woven);
    }

    /// A finished dry stone wall cell: a footing stone and four courses,
    /// capped -- the one wall a sheep will not climb at a cell high.
    fn dry_stone(&self, u: i32, y: i32, v: i32) {
        let under = self.get(u, y - 1, v);
        let under = if has_full_top(under) { under } else { BLOCK_COBBLESTONE };
        let mut cell = lay(BLOCK_PEBBLE, BLOCK_PEBBLE, false, under, true).expect("a first course").result;
        for _ in 0..3 {
            cell = lay(cell, BLOCK_PEBBLE, false, under, true).expect("another course").result;
        }
        self.set(u, y, v, cell);
    }

    /// A block that turns, turned the plan's way.
    fn faced(&self, block: BlockId, local: Facing) -> BlockId {
        faced(block, self.turn(local))
    }

    fn log(&self, axis: Axis) -> BlockId {
        oriented(BLOCK_LOG, axis)
    }

    /// The yaw an animal or a raft faces to look along a plan facing:
    /// nought along +x, a quarter turn along +z.
    fn yaw_of(&self, local: Facing) -> f32 {
        let (fx, fz) = self.turn(local).step();
        (fz as f32).atan2(fx as f32)
    }
}

/// Ground, as the plan means it: what a house could stand on.
fn is_ground(block: BlockId) -> bool {
    let kind = block_kind(block);
    primitive_shared::ground::is_turf(block)
        || primitive_shared::ground::is_soil(block)
        || primitive_shared::ground::rock_of(block).is_some()
        || primitive_shared::ground::GRASSES.contains(&kind)
        || matches!(
            kind,
            BLOCK_DIRT
                | BLOCK_GRASS
                | BLOCK_SAND
                | BLOCK_GRAVEL
                | BLOCK_CLAY
                | BLOCK_MUD
                | BLOCK_PEAT
                | BLOCK_SANDY_SOIL
                | BLOCK_DRY_TURF
                | BLOCK_MOSS
                | BLOCK_STONE
                | BLOCK_FARMLAND
        )
}

/// **Why a player could not have this block here, held up by `support`**
/// (the cell `types::support_at` names), or `None` when they could.
///
/// * **An item** (`types::is_item`): a bowl, a jug of water -- things that
///   are carried and never set down, so nothing draws them in the world but
///   the mesher's last resort, a whole cube wearing the item's picture. The
///   brown box with a bowl on its sides by the stool was one.
/// * **A set-down thing on what its own rule refuses** (`types::can_grow_on`,
///   the rule every placement is held to): the top half of a standing
///   torch stands on its own pole and on nothing else, so one put straight
///   on the turf is a flame on the grass with no pole under it.
fn misplaced(block: BlockId, support: BlockId) -> Option<&'static str> {
    if is_item(block) {
        return Some("is an item, which no player can set down");
    }
    if needs_support(block) && !can_grow_on(block, support) {
        return Some("stands on what its own placement rule refuses");
    }
    None
}

#[test]
fn a_flame_with_no_pole_and_a_bowl_on_the_floor_are_things_no_player_could_have_put_there() {
    // The two the house and the path were photographed with. A tool test
    // (`a_homestead_on_the_river_bank_summer_and_winter`) runs for minutes
    // and is ignored, so its check is pinned here where it is cheap.
    for top in [BLOCK_STANDING_TORCH_LIT, BLOCK_STANDING_TORCH_OUT] {
        assert!(misplaced(top, BLOCK_GRASS).is_some(), "a torch's flame on the turf passed");
        assert!(misplaced(top, BLOCK_DIRT).is_some(), "a torch's flame on the path passed");
        assert_eq!(misplaced(top, BLOCK_STANDING_TORCH), None, "a torch's flame on its pole was refused");
    }
    assert_eq!(misplaced(BLOCK_STANDING_TORCH, BLOCK_GRASS), None, "a torch's pole on the turf was refused");
    for item in [BLOCK_BOWL, BLOCK_JUG_WATER] {
        assert!(misplaced(item, BLOCK_DIRT).is_some(), "{} on a floor passed", block_name(item));
    }
    assert_eq!(misplaced(BLOCK_JUG, BLOCK_DIRT), None, "a jug set down on a floor was refused");
}

/// A box of world cells, ends included.
struct Box3 {
    x0: i32,
    x1: i32,
    z0: i32,
    z1: i32,
    y0: i32,
    y1: i32,
}

impl Box3 {
    fn contains(&self, x: i32, y: i32, z: i32) -> bool {
        (self.x0..=self.x1).contains(&x) && (self.z0..=self.z1).contains(&z) && (self.y0..=self.y1).contains(&y)
    }
}

/// The wood of a tree: a trunk, or a limb -- and a young tree's trunk *is*
/// a limb (`types::branch`), which the first felling missed: thin birches
/// were left standing through the pen wall.
fn is_wood(block: BlockId) -> bool {
    is_timber(block) || is_branch(block)
}

/// Anything that is part of a tree or hangs on one.
///
/// **`is_leafy`, not `is_foliage`.** The second reads like the right
/// question and is not: it is "tinted by the climate it grew in", which is
/// the turf and every tuft as well as most leaves -- and not a maple's red
/// crown, which is why the first clearing left maple leaves hanging over the
/// yard and the second, asked both ways, set about the meadow.
fn is_tree(block: BlockId) -> bool {
    is_wood(block) || is_leafy(block) || hangs_in_trees(block)
}

/// A plant standing in its cell: a tuft, a flower, a crop -- drawn as a
/// cross and walked through. A fire's flames are drawn the same way and
/// are not a plant.
fn is_plant(block: BlockId) -> bool {
    is_cross(block)
        && !is_collidable(block)
        && !is_liquid(block)
        && !is_hearth(block)
        && !is_torch(block)
        && !matches!(block_kind(block), BLOCK_STANDING_TORCH | BLOCK_STANDING_TORCH_LIT | BLOCK_STANDING_TORCH_OUT)
}

/// What a tree carries that is not the tree: a wild hive, a nest, a
/// bracket fungus. Felled with it, or it hangs in the air where the tree was.
fn hangs_in_trees(block: BlockId) -> bool {
    matches!(block_kind(block), BLOCK_WILD_HIVE | BLOCK_NEST | BLOCK_NEST_EGGS | BLOCK_BRACKET_FUNGUS | BLOCK_HANGING_MOSS)
}

fn is_timber(block: BlockId) -> bool {
    primitive_shared::wood::is_log(block) || block_kind(block) == BLOCK_PALM_TRUNK
}

/// The settings both worlds are made with: an ordinary new world, at the
/// scale every new world is drawn at.
fn settings(dir: &str, name: &str) -> ServerSettings {
    ServerSettings {
        bind_addr: "127.0.0.1:0".to_string(),
        server_name: name.to_string(),
        world_dir: dir.to_string(),
        plugin_dir: String::new(),
        mod_dir: String::new(),
        stats_interval_secs: 0.0,
        world_seed: SEED,
        world_preset: Preset::Normal,
        world_zone: Zone::Temperate,
        world_scale: Scale::Landforms,
        // **The ground holds still.** A slide off the graded bank or a
        // quake in the middle of a shot is a ruined photograph and a
        // homestead that is not the one built; the world is made with the
        // ground's own events off, which is a choice its new-world form
        // offers every player (`upheaval::Frequency::Off`).
        ground_events: primitive_shared::upheaval::Frequency::Off,
        ..Default::default()
    }
}

/// The client's list of worlds reads this; without it the directory is
/// not a world at all.
fn write_world_toml(dir: &str, name: &str) {
    std::fs::write(
        std::path::Path::new(dir).join("world.toml"),
        format!(
            "name = \"{name}\"\nseed = {SEED}\npreset = \"normal\"\nzone = \"temperate\"\nscale = \"landforms\"\nground_events = \"off\"\nlast_played = 0\n"
        ),
    )
    .expect("world.toml");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "a tool: writes two worlds to disk where PRIMITIVE_WORLD_DIR says"]
async fn a_homestead_on_the_river_bank_summer_and_winter() {
    let dir = std::env::var("PRIMITIVE_WORLD_DIR").expect("PRIMITIVE_WORLD_DIR");
    let winter_dir = format!("{}-winter", dir.trim_end_matches(['/', '\\']));
    for d in [&dir, &winter_dir] {
        // A rerun is a rebuild: what an older run left would otherwise be
        // loaded under the new walls, chests and herd and all.
        let _ = std::fs::remove_dir_all(d);
        std::fs::create_dir_all(d).expect("world directory");
    }
    let name = std::path::Path::new(&dir).file_name().unwrap().to_string_lossy().into_owned();

    build(&dir, &name, false).await;
    build(&winter_dir, &format!("{name}-winter"), true).await;
}

async fn build(dir: &str, name: &str, winter: bool) {
    let server = primitive_server::start(settings(dir, name), RunOptions::embedded()).await.expect("server");
    // **Midsummer, or the middle of the winter**: the world's calendar is
    // where the season is, and the shot list only moves the hour.
    let summer = primitive_shared::season::MIDSUMMER_WORLD_TIME.floor();
    let days = if winter { summer + 2.0 * primitive_shared::season::SEASON_DAYS } else { summer };
    server.set_world_days(days + 0.40);
    // Clear sky, and no drought held over the field: a summer that has
    // gone dry withers the grain, and the pictures are of a good year.
    for command in ["/weather clear", "/drought 0", "/events off"] {
        for line in server.console_command(command) {
            println!("[{command}] {line}");
        }
    }

    let (x, z) = ORIGIN;
    server.cache_area((x - 64, z - 64), (x + 64, z + 64));
    let gen = WorldGen::with_scale(SEED, Preset::Normal, Zone::Temperate, Scale::Landforms);
    let mut plan = Plan { server: &server, gen, y0: 0, yard: 0, water: 0, turf: BLOCK_GRASS, soil: BLOCK_DIRT };
    let (yard, _) = plan.ground(0, 0);
    plan.yard = yard;
    plan.y0 = yard + 1;
    plan.turf = server.block_at(x, yard, z).unwrap_or(BLOCK_GRASS);
    plan.soil = server.block_at(x, yard - 1, z).filter(|b| is_ground(*b)).unwrap_or(BLOCK_DIRT);
    // The river's surface, read off the river two columns out from the
    // bank: the top water cell over its bed.
    let (rx, rz) = plan.at(SHORE + 2, 0);
    plan.water = (0..200).rev().find(|&y| server.block_at(rx, y, rz).is_some_and(is_liquid)).expect("a river where SHORE says");
    println!(
        "[homestead] yard at {x},{yard},{z}, river at {}: turf {}, soil {}",
        plan.water,
        block_name(block_kind(plan.turf)),
        block_name(block_kind(plan.soil))
    );

    homestead(&plan);
    if winter {
        put_to_winter(&plan);
    }
    // Refused rather than saved: a world with a leaf hanging in the air
    // over the yard is a world whose every picture has to be taken again.
    let floating = plan.floating(-30, SHORE + 8, -34, 34);
    for line in floating.iter().take(40) {
        println!("[floating] {line}");
    }
    assert!(floating.is_empty(), "{} thing(s) in the pictures hang in the air or stand where nothing grows", floating.len());
    // ...and refused for a thing a player could not have put where it is,
    // which the game draws as something it is not.
    let unplaceable = plan.unplaceable(-30, SHORE + 8, -34, 34);
    for line in unplaceable.iter().take(40) {
        println!("[unplaceable] {line}");
    }
    assert!(unplaceable.is_empty(), "{} thing(s) in the pictures no player could have put there", unplaceable.len());

    // The flow and the falling settle on the server's own tick; a few
    // seconds of it before the save, so the water in the ditch is where
    // the river put it rather than where the tool did.
    tokio::time::sleep(Duration::from_secs(4)).await;
    for line in server.console_command("/save") {
        println!("[save] {line}");
    }
    server.request_shutdown();
    tokio::time::sleep(Duration::from_secs(2)).await;
    write_world_toml(dir, name);
}

/// Everything, in the order a settler would: clear, level, build, stock.
fn homestead(p: &Plan) {
    // ---- the clearing ----
    p.fell_trees(-24, SHORE - 1, -26, 26);
    p.clear_orphans(-30, SHORE + 8, -34, 34);
    p.clear_boulders(-30, SHORE + 8, -34, 34);
    p.weed(-16, SHORE - 1, -24, 24);
    grade_bank(p);
    // The yard in front of the house, trodden level.
    for u in -1..=4 {
        for v in -9..=9 {
            p.level(u, v, p.yard, p.turf);
        }
    }

    let (h_u0, h_u1, _, h_v1) = HOUSE;
    house(p);

    // ---- the yard, between the door and the water ----
    let yard = p.yard;
    // A woodpile along the east gable under the eaves: logs laid crosswise
    // two high, the way split wood is stacked to dry.
    for u in h_u0 + 1..=h_u1 - 1 {
        for y in p.y0 + 1..=p.y0 + 2 {
            p.set(u, y, h_v1 + 1, p.log(p.axis_along_u()));
        }
    }
    // The yard fire on bare ground, ringed with stones, a log to sit on
    // and two stools round it. Bare ground, because the meadow's tufts are
    // the one thing a campfire lights by itself (`wildfire`, "the
    // undergrowth") -- `weed` has taken them off the whole yard.
    let fire = (1, -4);
    for (du, dv) in [(-1, -1), (-1, 0), (-1, 1), (0, -1), (0, 1), (1, -1), (1, 0), (1, 1), (0, 0)] {
        p.set(fire.0 + du, yard, fire.1 + dv, BLOCK_DIRT);
    }
    p.set(fire.0, yard + 1, fire.1, BLOCK_CAMPFIRE_LIT);
    for (du, dv) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
        p.set(fire.0 + du, yard + 1, fire.1 + dv, BLOCK_PEBBLE);
    }
    p.set(fire.0 - 1, yard + 1, fire.1 + 2, p.log(p.axis_along_u()));
    p.set(fire.0, yard + 1, fire.1 + 2, p.log(p.axis_along_u()));
    p.set(fire.0 + 2, yard + 1, fire.1 - 1, BLOCK_STOOL);
    p.set(fire.0 - 2, yard + 1, fire.1 - 1, BLOCK_STOOL);

    // Hide frames in a row, skins on them part way cured, and the larder
    // rack of two by two with a catch of fish hung on it.
    for (n, v) in [3, 5, 7].into_iter().enumerate() {
        let (wx, wz) = p.at(0, v);
        p.set(0, yard + 1, v, p.faced(BLOCK_HIDE_FRAME, Facing::South));
        p.server.hang_on_rack((wx, yard + 1, wz), if n == 1 { BLOCK_PELT } else { BLOCK_HIDE }, 1, 0.3 + 0.2 * n as f32);
    }
    let (rx, rz) = p.at(3, 5);
    for ((cx, cy, cz), cell) in rack_cells((rx, yard + 1, rz), p.turn(Facing::West)) {
        p.server.place_block(cx, cy, cz, cell);
    }
    p.server.hang_on_rack((rx, yard + 1, rz), BLOCK_RAW_FISH, 8, 0.4);

    // A standing torch either side of the path where it leaves the yard
    // for the water.
    //
    // No pots of flowers by the door, though the game has potted plants:
    // a pot set down is `BLOCK_PLANTER`, a whole cube with a pot's picture
    // on it, and a row of those reads as crates. They go back on the plan
    // when the pot is a pot-sized model.
    //
    // **The pole and its flame, the two cells a player's click puts down**
    // (`wildfire::standing_torch_partner`). The flame alone was set here at
    // first, straight on the turf, and the photograph had two fires burning
    // on the grass with nothing under them.
    for v in [-1, 1] {
        let (x, z) = p.at(4, v);
        let pole = BLOCK_STANDING_TORCH;
        let (top_at, top) = primitive_shared::wildfire::standing_torch_partner((x, yard + 1, z), pole).expect("a standing torch has a top");
        p.set(4, yard + 1, v, pole);
        p.server.place_block(top_at.0, top_at.1, top_at.2, top);
    }

    // The path from the door to the jetty: the turf worn to earth.
    for u in h_u1 + 1..SHORE {
        let (g, wet) = p.ground(u, 0);
        if wet {
            break;
        }
        p.set(u, g, 0, BLOCK_DIRT);
    }

    pen(p);
    field(p);
    jetty(p);
    // Once more at the end: the grading and the levelling cut through the
    // trunks of trees standing past the felling, and a crown whose trunk
    // went with the bank is a crown in the air.
    p.clear_orphans(-30, SHORE + 8, -34, 34);
    p.weed_misplaced(-30, SHORE + 8, -34, 34);
    p.fill_hollows(-30, SHORE + 8, -34, 34);
}

/// The house: eleven along the bank and seven deep, its door toward the
/// river, on a pad cut a block above the yard.
const HOUSE: (i32, i32, i32, i32) = (-10, -4, -5, 5);

/// **The bank, graded.** A river in this world runs in a channel cut four
/// blocks into the country (`scout`'s `homestead` list says how far over
/// the water a place stands), and a field is watered from a ditch at its
/// own level or one below. So the bank is laid back the way a settler
/// would: a slope down from the yard a block every two, to a terrace one
/// block over the water that the field and the jetty stand on. It fades
/// back into the bank as it was at either end, so the cut is a reach of
/// shore rather than a notch.
fn grade_bank(p: &Plan) {
    for v in -30..=30 {
        for u in 5..SHORE + 2 {
            let (g, wet) = p.ground(u, v);
            if wet {
                break;
            }
            let laid = (p.yard - (u - 3) / 2).max(p.water + 1);
            let fade = ((v.abs() - 20) as f32 / 8.0).clamp(0.0, 1.0);
            let target = (laid as f32 + (g - laid) as f32 * fade).round() as i32;
            if target != g {
                p.level(u, v, target, p.turf);
            }
        }
    }
}

fn house(p: &Plan) {
    let y0 = p.y0;
    let (h_u0, h_u1, h_v0, h_v1) = HOUSE;
    // ---- the pad, a plinth of field stone, wattle above ----
    for u in h_u0 - 2..=h_u1 + 2 {
        for v in h_v0 - 2..=h_v1 + 2 {
            let inside = (h_u0..=h_u1).contains(&u) && (h_v0..=h_v1).contains(&v);
            p.level(u, v, y0, if inside { BLOCK_DIRT } else { p.turf });
        }
    }
    let wall = |u: i32, v: i32| u == h_u0 || u == h_u1 || v == h_v0 || v == h_v1;
    let corner = |u: i32, v: i32| (u == h_u0 || u == h_u1) && (v == h_v0 || v == h_v1);
    for u in h_u0..=h_u1 {
        for v in h_v0..=h_v1 {
            if !wall(u, v) {
                continue;
            }
            if corner(u, v) {
                for y in y0 + 1..=y0 + 3 {
                    p.set(u, y, v, p.log(Axis::Y));
                }
                continue;
            }
            p.dry_stone(u, y0 + 1, v);
            let along_v = u == h_u0 || u == h_u1;
            for y in y0 + 2..=y0 + 3 {
                p.wattle(u, y, v, along_v);
            }
        }
    }
    // Posts either side of the door, and the door itself in the middle of
    // the river side, standing open: a lit room seen through a doorway is
    // the picture of somebody being at home.
    for v in [-1, 1] {
        for y in y0 + 1..=y0 + 3 {
            p.set(h_u1, y, v, p.log(Axis::Y));
        }
    }
    let door = p.faced(BLOCK_DOOR, Facing::South);
    let (_, top) = door_partner((0, y0 + 1, 0), door).expect("a door has a top");
    p.set(h_u1, y0 + 1, 0, door_swung(door));
    p.set(h_u1, y0 + 2, 0, door_swung(top));
    p.set(h_u1, y0 + 3, 0, p.log(p.axis_along_v()));
    // Lattice windows, one each side of the door and one in each gable.
    for v in [-3, 3] {
        p.set(h_u1, y0 + 2, v, p.faced(BLOCK_WINDOW_LATTICE, Facing::South));
    }
    for v in [h_v0, h_v1] {
        p.set(h_u0 + 3, y0 + 2, v, p.faced(BLOCK_WINDOW_LATTICE, Facing::East));
    }

    // ---- the roof: thatch in steps, a ridge pole, a smoke hole ----
    //
    // Two slopes stepping up a block a row from eaves that hang one cell
    // past the walls, meeting on a log laid along the ridge. Thatch is the
    // warm roof and the one a spark lights -- which is why the hearth is
    // five cells under it and the hole is straight over the fire: a flame
    // licks two cells up (`wildfire::licked`) and no further.
    let ridge_u = (h_u0 + h_u1) / 2;
    let hearth = (ridge_u, -2);
    let pole_y = y0 + 3 + (ridge_u - (h_u0 - 1)) - 1;
    for v in h_v0 - 1..=h_v1 + 1 {
        for (row, u) in (h_u0 - 1..ridge_u).enumerate() {
            p.set(u, y0 + 3 + row as i32, v, p.faced(BLOCK_THATCH_ROOF, Facing::North));
        }
        for (row, u) in (ridge_u + 1..=h_u1 + 1).rev().enumerate() {
            p.set(u, y0 + 3 + row as i32, v, p.faced(BLOCK_THATCH_ROOF, Facing::South));
        }
        if v == hearth.1 {
            continue;
        }
        p.set(ridge_u, pole_y, v, p.log(p.axis_along_v()));
        p.set(ridge_u, pole_y + 1, v, BLOCK_THATCH_SLAB);
    }
    // The gables, wattle up under the slopes: a slope's step over a
    // column is `rise` rows above the wall top, and the ridge pole caps
    // the middle.
    for v in [h_v0, h_v1] {
        for u in h_u0 + 1..h_u1 {
            let rise = (u - h_u0).min(h_u1 - u);
            for y in y0 + 4..(y0 + 4 + rise).min(pole_y) {
                p.wattle(u, y, v, false);
            }
        }
    }

    // ---- inside ----
    // The hearth: a stone under a lit fire, under the hole.
    p.set(hearth.0, y0, hearth.1, BLOCK_COBBLESTONE);
    p.set(hearth.0, y0 + 1, hearth.1, BLOCK_CAMPFIRE_LIT);
    // The bed and a pallet along the back wall, heads to it.
    let foot = p.turn(Facing::South);
    p.set(h_u0 + 2, y0 + 1, 3, bed_half(foot, false));
    p.set(h_u0 + 1, y0 + 1, 3, bed_half(foot, true));
    p.set(h_u0 + 2, y0 + 1, 1, bed_half_of(BLOCK_STRAW_BED, foot, false));
    p.set(h_u0 + 1, y0 + 1, 1, bed_half_of(BLOCK_STRAW_BED, foot, true));
    // A chest and a barrel of grain in the back corner, the table and a
    // chair and stools by the fire, the benches along the walls.
    p.set(h_u0 + 1, y0 + 1, -4, p.faced(BLOCK_CHEST, Facing::South));
    p.set(h_u0 + 1, y0 + 1, -3, BLOCK_BARREL_GRAIN);
    p.set(ridge_u + 1, y0 + 1, 2, BLOCK_TABLE);
    p.set(ridge_u + 1, y0 + 1, 1, p.faced(BLOCK_CHAIR, Facing::East));
    p.set(ridge_u, y0 + 1, 2, BLOCK_STOOL);
    p.set(ridge_u + 2, y0 + 1, -2, BLOCK_STOOL);
    p.set(h_u1 - 1, y0 + 1, -4, p.faced(BLOCK_WORKBENCH, Facing::North));
    p.set(h_u1 - 1, y0 + 1, 4, p.faced(BLOCK_POTTERS_WHEEL, Facing::North));
    p.set(h_u0 + 1, y0 + 1, -1, p.faced(BLOCK_LEATHER_BENCH, Facing::South));
    p.set(h_u1 - 1, y0 + 1, 2, barrel_of(primitive_shared::body::Water::Fresh, 6));
    // A jug by the water barrel, set down as a player sets one down. It was
    // a jug *of water* and a bowl beside the stool, which are things carried
    // and never put on a floor (`types::is_item`): the game has no model for
    // either in the world, and each was drawn as a brown cube wearing its
    // picture on every side. No bowl, then, until a bowl is a thing set down.
    p.set(h_u1 - 1, y0 + 1, 3, BLOCK_JUG);

    // What the chest holds: the household's stores and tools.
    let mut chest = Inventory::chest();
    for (block, n) in [
        (BLOCK_BREAD, 4),
        (BLOCK_DRIED_MEAT, 8),
        (BLOCK_CHEESE, 2),
        (BLOCK_WOOL, 6),
        (BLOCK_LEATHER, 3),
        (BLOCK_CORD, 8),
        (BLOCK_BRONZE_AXE, 1),
        (BLOCK_BRONZE_KNIFE, 1),
        (BLOCK_COPPER_HOE, 1),
        (BLOCK_FLINT, 6),
    ] {
        chest.add(block, n);
    }
    let (cx, cz) = p.at(h_u0 + 1, -4);
    p.server.fill_container((cx, y0 + 1, cz), chest);
}

/// A dry stone pen with two haystacks in it, the flock, and the horse in
/// the yard by its gate.
fn pen(p: &Plan) {
    // On the level strip of meadow north of the yard: the first place
    // tried, behind the house, climbed four blocks from one wall to the
    // other and its fence went up the slope in steps.
    let (u0, u1, v0, v1) = (-3, 4, -23, -11);
    let gate_u = 0;
    // **The pen's floor, levelled to the lowest of the meadow under it**,
    // and a cell round it outside to the same, so the fence stands on one
    // level and nothing under it shows. Two ways that went wrong first: cut
    // to the height of its middle, the pen stood on a plinth of bare earth
    // a block over the yard; laid on the meadow as it lay, the fence went
    // over the generator's boulders in steps and over its dips with a dark
    // gap under the stones. The strip it stands on is chosen level enough
    // that the lowest is at most a block under the rest.
    let floor = (u0..=u1)
        .flat_map(|u| (v0..=v1).map(move |v| (u, v)))
        .map(|(u, v)| {
            let (x, z) = p.at(u, v);
            p.gen.height_at(x, z)
        })
        .min()
        .expect("a pen has cells");
    for u in u0 - 1..=u1 + 1 {
        for v in v0 - 1..=v1 + 1 {
            p.level(u, v, floor, p.turf);
        }
    }
    // **A wall a pen reads as.** A course of dry stone -- the one wall a
    // sheep will not climb at a cell high (`build::bars_animals`) -- with a
    // woven hurdle on it, posts of whole logs at the corners and every few
    // cells, and a plank gate between two posts on the yard side. The first
    // pen was the stone course alone, a cell high, and in the photograph it
    // was a line of rubble in the grass that nobody took for a pen.
    for u in u0..=u1 {
        for v in v0..=v1 {
            let edge_u = u == u0 || u == u1;
            let edge_v = v == v0 || v == v1;
            if !(edge_u || edge_v) {
                continue;
            }
            // Posts at the corners, either side of the gate, and every
            // third cell between -- but never two side by side, which is
            // what a post every fourth cell counted from the corner made
            // beside the gate's own posts.
            let gate_post = v == v1 && (u == gate_u - 1 || u == gate_u + 1);
            let near_gate = v == v1 && (u - gate_u).abs() <= 2;
            let post = (edge_u && edge_v)
                || gate_post
                || (edge_v && !near_gate && (u - u0) % 3 == 0 && u1 - u >= 2)
                || (edge_u && (v - v0) % 3 == 0 && v1 - v >= 2);
            if v == v1 && u == gate_u {
                continue;
            }
            // A post is a prop -- the timber a mine's roof stands on,
            // half a block square and stood in the middle of its cell --
            // two high. Whole logs were the first posts, and a log is a
            // cube: the fence read as a palisade of tree trunks.
            if post {
                for y in floor + 1..=floor + 2 {
                    p.set(u, y, v, BLOCK_PROP | PROP_CENTRED);
                }
                continue;
            }
            p.dry_stone(u, floor + 1, v);
            p.hurdle(u, floor + 2, v, edge_u);
        }
    }
    let gate = p.faced(BLOCK_DOOR, Facing::East);
    let (_, top) = door_partner((0, floor + 1, 0), gate).expect("a gate has a top");
    p.set(gate_u, floor + 1, v1, gate);
    p.set(gate_u, floor + 2, v1, top);
    for (u, v) in [(u0 + 1, v0 + 1), (u0 + 2, v0 + 1), (u0 + 1, v0 + 2)] {
        p.set(u, floor + 1, v, haystack_holding(HAYSTACK_HOLDS));
    }
    let middle = ((u0 + u1) / 2, (v0 + v1) / 2);
    let (mx, mz) = p.at(middle.0, middle.1);
    let home = (mx as f32 + 0.5, (p.ground(middle.0, middle.1).0 + 1) as f32, mz as f32 + 0.5);
    for (du, dv) in [(-2, -2), (1, -3), (3, 1), (-3, 2), (0, 3), (2, -1)] {
        let (x, z) = p.at(middle.0 + du, middle.1 + dv);
        let y = p.ground(middle.0 + du, middle.1 + dv).0 + 1;
        if let Some(sheep) = p.server.spawn_animal(Species::Sheep, (x as f32 + 0.5, y as f32, z as f32 + 0.5)) {
            let keep = Keeping { trust: 1.0, tame: true, home: Some(home), hunger: 0.0, well_fed: 1.0, fleece: 1.0, ..Keeping::wild() };
            p.server.keep_animal(sheep, keep, None);
        }
    }
    // The horse, saddled and bagged, standing in the yard by the pen gate.
    let (hu, hv) = (0, -8);
    let (x, z) = p.at(hu, hv);
    let y = p.ground(hu, hv).0 + 1;
    let at = (x as f32 + 0.5, y as f32, z as f32 + 0.5);
    if let Some(horse) = p.server.spawn_animal(Species::Horse, at) {
        let keep = Keeping { trust: 1.0, tame: true, home: Some(at), hunger: 0.0, well_fed: 1.0, ..Keeping::wild() };
        let gear = primitive_shared::horse::Gear { saddle: true, bags: Some(Inventory::new()), rides: 3 };
        p.server.keep_animal(horse, keep, Some(gear));
        p.server.face_animal(horse, p.yaw_of(Facing::South));
    }
}

/// Rows of grain on the terrace by the river, and a ditch through them off
/// the river, at the river's own level -- the only level a ditch from a
/// river can hold water at.
fn field(p: &Plan) {
    let (u0, u1, v0, v1) = (9, SHORE - 1, 3, 18);
    let ditch_u = 11;
    let land = p.water + 1;
    for u in u0..=u1 {
        for v in v0..=v1 {
            let (_, wet) = p.ground(u, v);
            if wet {
                continue;
            }
            if u == ditch_u {
                p.level(u, v, p.water - 1, BLOCK_CLAY);
                p.set(u, p.water, v, BLOCK_WATER);
                continue;
            }
            p.level(u, v, land, BLOCK_FARMLAND);
            let crop = match (v - v0) % 6 {
                0..=2 => BLOCK_WHEAT_RIPE,
                3 => BLOCK_WHEAT,
                _ => BLOCK_MILLET_PLANT,
            };
            p.set(u, land + 1, v, crop);
        }
    }
    // ...and the ditch's mouth, across the terrace into the river.
    for u in ditch_u..=SHORE + 1 {
        let (_, wet) = p.ground(u, v1 + 1);
        if wet {
            break;
        }
        p.level(u, v1 + 1, p.water - 1, BLOCK_CLAY);
        p.set(u, p.water, v1 + 1, BLOCK_WATER);
    }
    // A scarecrow's worth of the farmer: a barrel of seed at the field's
    // head and a hoe's work on the end row left half done.
    p.set(u0, land + 1, v0 - 1, BLOCK_BARREL_SEEDS);
}

/// A jetty of planks on log piles out over the water, and a raft at it.
fn jetty(p: &Plan) {
    let mut u = SHORE - 2;
    while !p.ground(u, 0).1 {
        u += 1;
        if u > SHORE + 8 {
            return;
        }
    }
    let deck = p.water + 1;
    for du in 0..4 {
        for v in [-1, 0, 1] {
            p.set(u + du, deck, v, BLOCK_PLANKS);
            if (du == 1 || du == 3) && v != 0 {
                let mut y = deck - 1;
                while y > deck - 8 && !is_ground(p.get(u + du, y, v)) {
                    p.set(u + du, y, v, p.log(Axis::Y));
                    y -= 1;
                }
            }
        }
    }
    // Moored along the bank just upstream of the jetty: three blocks long
    // and two wide (`raft::HALF_LENGTH`), so it is put down clear of the
    // deck -- a hull touching a plank does not fit (`raft::fits`) -- and
    // tried a little further off if the river is narrow there.
    let launched = [(2, -4), (2, -5), (3, -5), (2, 4), (2, 5)].into_iter().find_map(|(du, v)| {
        let (x, z) = p.at(u + du, v);
        p.server.launch_raft([x as f64 + 0.5, p.water as f64 + 0.9, z as f64 + 0.5], p.yaw_of(Facing::East))
    });
    println!("[homestead] raft: {launched:?}");
    // No ducks on the river, though there were: a duck takes off, and a
    // duck in flight seen edge-on is a pale stick hanging in the air beside
    // the roof, which is what the first pictures were sent back for.
}

/// Snow on every open top round the homestead, ice along the banks, the
/// field cleared to stubble and the hides taken in.
fn put_to_winter(p: &Plan) {
    // The field in winter is bare earth under snow.
    for u in 9..=SHORE {
        for v in 3..=18 {
            let (g, _) = p.ground(u, v);
            let above = p.get(u, g + 1, v);
            if matches!(block_kind(above), BLOCK_WHEAT_RIPE | BLOCK_WHEAT | BLOCK_MILLET_PLANT) {
                p.set(u, g + 1, v, BLOCK_AIR);
            }
        }
    }
    let r = 56;
    for u in -r..=r {
        for v in -r..=r {
            let (x, z) = p.at(u, v);
            let mut y = p.gen.height_at(x, z) + 30;
            while y > 1 {
                let block = p.server.block_at(x, y, z).unwrap_or(BLOCK_AIR);
                if block == BLOCK_AIR {
                    y -= 1;
                    continue;
                }
                if is_liquid(block) {
                    // Ice where the water is still and shallow enough to
                    // freeze: along the banks, not the middle of the stream.
                    let near_bank = [(1, 0), (-1, 0), (0, 1), (0, -1), (2, 0), (-2, 0), (0, 2), (0, -2)]
                        .into_iter()
                        .any(|(dx, dz)| p.server.block_at(x + dx, y, z + dz).is_some_and(|b| !is_liquid(b) && b != BLOCK_AIR));
                    if near_bank && block_kind(block) == BLOCK_WATER {
                        p.server.place_block(x, y, z, BLOCK_ICE);
                    }
                    break;
                }
                // A meadow's tuft or flower is buried rather than snowed
                // round: the cover takes its cell, as winter does. Anything
                // else that is not a level top -- a fire, a torch, a stone
                // set down, a crown of leaves -- is left as it stands, the
                // way `snowfall` leaves it (`coating_rests_at`).
                if !is_collidable(block) && is_cross(block) {
                    let under = p.server.block_at(x, y - 1, z).unwrap_or(BLOCK_AIR);
                    if has_full_top(under) && !is_tree(under) {
                        p.server.place_block(x, y, z, BLOCK_SNOW_COVER);
                    }
                } else if has_full_top(block) && !is_tree(block) {
                    p.server.place_block(x, y + 1, z, BLOCK_SNOW_COVER);
                }
                break;
            }
        }
    }
}

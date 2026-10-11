//! What a player looks like: ten boxes on the texel grid, wearing one of
//! several skins.
//!
//! ## What this replaces
//!
//! Six boxes on a grid of thirty-seconds of the player's height, a straight
//! arm and a straight leg each, wearing one 64x32 skin. Every one of those
//! three was a fault a player could name:
//!
//! * **Off the grid.** A thirty-second of 1.8 blocks is nine tenths of a
//!   sixteenth, so every face of the figure wore its picture a tenth too
//!   small, on a world where everything else is drawn a texel to a
//!   sixteenth -- and `logic::voxel_grid`, which holds every other model in
//!   the game to that, had to leave the player out. The figure is measured
//!   in sixteenths of a block now, the same as an animal, and is held to the
//!   same test.
//! * **No elbows and no knees.** An arm that turns only at the shoulder can
//!   lift a pick to the shoulder only by lifting the whole arm over the head,
//!   which is the spinning arm the owner reported; a leg that cannot bend
//!   cannot step without sliding. Each limb is two boxes now, cut from the
//!   one picture of the limb (`Part::band`), turning at a knee and an elbow
//!   whose pivot sits on the edge the joint folds away from -- the front of
//!   the knee, the back of the elbow -- so a bend tucks one box into the
//!   other instead of opening a gap.
//! * **One face for everybody.** "Сделай несколько текстур игроков": eight
//!   skins (`SKINS`), given by the server (`protocol::default_skin`, or a
//!   plugin's `set_skin`) and sent to everybody (`PlayerState::skin`).
//!
//! ## Why the skin is its own picture and not atlas layers
//!
//! A terrain vertex names a whole picture per face and cannot put an eye
//! anywhere but the middle of one. The player rides the actor pipeline,
//! which has its own texture with ordinary coordinates that address a
//! rectangle of it per face -- a texture array now, one layer a skin and
//! one more for the garments (`GARMENT_LAYER`), chosen per vertex by the
//! bits of `ActorVertex::light` above the light (`SKIN_LAYER_SHIFT`). See
//! `net`, `vs_actor` in `engine/shader.wgsl` and `renderer::player_skin`.
//!
//! ## Who is drawn with this
//!
//! **Other players**, the preview in the skin chooser, and **the player's
//! own body seen from inside it** (`append_first_person`, stepped by
//! `logic::own_body`): the same boxes, the same skin and the same clothes,
//! less the head the eye is in and the arms `logic::hand` already draws in
//! view space. There is no third-person camera, so this is the only way the
//! local player is ever drawn in the world.
//!
//! ## What moves it
//!
//! `logic::player_pose`: one moment of a body as joint angles (`Rig`), from
//! clocks stepped every frame (`Animator`). This file is the geometry those
//! angles turn.

use glam::{Mat3, Mat4, Quat, Vec3};

use primitive_shared::equipment::Slot;
use primitive_shared::protocol::{Outfit, Posture};
use primitive_shared::types::{BlockId, BLOCK_AIR};

use crate::engine::item_model::ItemVertex;
use crate::engine::mesh::{face_uv, faces, Vertex};
use crate::engine::texture::FaceLayers;
use crate::net::remote_players::ActorVertex;

pub use crate::logic::player_pose::{
    held_up, Arm, Pose, Rig, Side, DRINK_SECONDS, EAT_SECONDS, PLACE_SECONDS, STEP_BLOCKS, WALKING,
};
// Only `rider_foot` posed a figure by hand outside the tests, and it is a
// test's measure now.
#[cfg(test)]
pub use crate::logic::player_pose::rig;

/// How tall the model is in its own units -- sixteenths of a block, the
/// texel grid every other model in the game is built on.
///
/// **Twenty-eight, against a collider of 28.8.** It was twenty-nine -- the
/// grid has no 28.8, and a figure a fifth of a sixteenth over the box it
/// walks in is one nobody can see -- until the head came down a sixteenth
/// ("чуть-чуть уменьши голову игрокам"). Four fifths of a sixteenth under a
/// doorframe is a twentieth of a block: the gap the old figure had over it,
/// the other way.
#[cfg(test)]
pub const TALL: f32 = 28.0;

/// One model unit, in blocks.
pub const SCALE: f32 = 1.0 / 16.0;

/// The skin sheet, in texels: one texel to a model unit, by construction.
///
/// A resource pack may hand over a bigger one -- the coordinates below are
/// fractions of these two numbers, so a 128x64 redraw of the same layout
/// works with no code change. What may not change is the layout: see `net`.
pub const SHEET_WIDTH: f32 = 64.0;
pub const SHEET_HEIGHT: f32 = 32.0;

/// How many skins there are, and the pictures.
///
/// **Eight, and each one a whole person**: a skin colour, hair, and stone-age
/// clothes -- a hide wrap, a woven tunic, a fur cape -- so two friends on one
/// server are told apart across a clearing by more than a tint. Drawn by
/// `tools/skins.py` into this sheet's layout.
// The number is the protocol's: the server hands the skins out.
pub const SKINS: usize = primitive_shared::protocol::SKINS as usize;
pub const SKIN_FILES: [&str; SKINS] = [
    "players/skin_0.png",
    "players/skin_1.png",
    "players/skin_2.png",
    "players/skin_3.png",
    "players/skin_4.png",
    "players/skin_5.png",
    "players/skin_6.png",
    "players/skin_7.png",
];

/// The garments' picture: the same layout as a skin, in grey, worn over the
/// body where a garment is and tinted with the garment's colour
/// (`garment_colour`). A layer of the skins' own array, after them.
pub const GARMENT_FILE: &str = "players/garments.png";
pub const GARMENT_LAYER: u32 = SKINS as u32;

/// Where the skin's layer rides in `ActorVertex::light`: above the fourteen
/// bits the light word uses (`LIGHT_MASK` in shader.wgsl). The vertex stays
/// the size it was, and the outline and the cracks -- which carry no picture
/// -- carry a zero there and read nothing from it.
pub const SKIN_LAYER_SHIFT: u32 = 16;

/// Which skin a number names, or the first for anything out of range: an
/// older server, a corrupt byte, a resource pack with fewer.
pub fn skin_layer(skin: u8) -> u32 {
    if usize::from(skin) < SKINS {
        u32::from(skin)
    } else {
        0
    }
}

/// What a box turns with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bone {
    /// The torso, about the hips.
    Torso,
    /// On the neck, riding the torso.
    Head,
    /// The upper arm on the shoulder, and the forearm on the elbow below it.
    Upper(Side),
    Fore(Side),
    /// The thigh on the hip, and the shin on the knee below it.
    Thigh(Side),
    Shin(Side),
}

/// One box of a player.
#[derive(Debug, Clone, Copy)]
pub struct Part {
    /// What it is, for a person and for the tests; nothing that draws reads it.
    #[allow(dead_code)]
    pub name: &'static str,
    /// Centre of the box, in units, from the point between the feet.
    pub at: [f32; 3],
    /// How big, in units.
    pub size: [f32; 3],
    pub bone: Bone,
    /// Top-left of the *whole limb's* net on the sheet, in texels, and the
    /// whole limb's size: an upper arm and a forearm are two boxes cut from
    /// the one picture of an arm, so the sheet is painted as a limb and the
    /// cut is the model's business, not the painter's.
    pub sheet: [f32; 2],
    pub limb: [f32; 3],
    /// Which band of the limb this box is, from the top, 0..1.
    pub band: (f32, f32),
}

/// The player, standing at rest.
///
/// **Every number is a whole sixteenth**, and that is the rule
/// `logic::voxel_grid` holds the figure to -- but for the legs' gap and the
/// head's half below. A head seven across on shoulders
/// six -- a head is what identifies a person at thirty blocks, and one in
/// proportion is four pixels there -- arms and legs three across and four
/// deep, the whole figure twelve across against a collider nine and a half
/// through: the overhang is the outer face of an arm.
///
/// **The head is seven, where it was eight**: "чуть-чуть уменьши голову
/// игрокам". Seven rather than six because six is a quarter off -- a pin
/// head on shoulders twelve across -- and the owner asked for a little. An
/// odd width centred over the neck puts its sides on half-sixteenths, a grid
/// of its own as the legs have, and gives the face a middle column for the
/// nose (`tools/skins.py` draws the net seven texels a side, so a texel is
/// still a sixteenth). Squeezing the eight-texel picture onto seven was
/// weighed and refused: a head of smaller pixels than the body under it.
///
/// **The legs stand apart** -- a sixteenth at first, each half a sixteenth
/// out from where it was: "сделай небольшое расстояние между ногами". Two legs flush, in one
/// picture, read as one block from in front and as one rectangle from the
/// eye above them ("ноги слиты в один прямоугольник"). Moved, not widened or
/// redrawn: every box keeps its size and its net on the sheet, so a skin is
/// worn exactly as it was painted -- off the texel grid across, which
/// `voxel_grid` measures the legs on their own for. **Half a sixteenth
/// apart now, each a quarter out**: the owner moved them in a quarter in
/// Blockbench (88f9ab2) and kept it -- still two legs from above, and
/// closer to how a person stands.
/// Weighed and turned down: a new figure with a gap of two and a wider chest
/// (a new sheet; "верни старую"), and legs apart in the first person only
/// (the owner asked for them apart for everybody).
///
/// **Parts meet flush, and that is safe here**: this pipeline culls back
/// faces, and two boxes sharing a plane face opposite ways across it, so one
/// of the pair is culled from any viewpoint. Where faces pointing the same
/// way share a plane they share only an edge.
///
/// **Read from `assets/models/player.bbmodel`** (`logic::player_file`), where
/// every number of the table that stood here is now, by the same names --
/// "вынеси модели игрока в ассеты". `PARTS` still reads as the slice it was:
/// indexed, iterated and counted, the file read once at start-up
/// (`models::load`) and the built-in copy before that.
pub static PARTS: Parts = Parts;

/// The figure's boxes, as a slice: see [`PARTS`].
pub struct Parts;

impl std::ops::Deref for Parts {
    type Target = [Part];
    fn deref(&self) -> &[Part] {
        &figure_file().parts
    }
}

/// The whole figure as the file says it: boxes, joints, the fist, the pack,
/// the garments' bands.
fn figure_file() -> &'static crate::logic::player_file::PlayerModel {
    crate::logic::models::player()
}

/// How many boxes a player is: one matrix a box in a posed figure.
pub use crate::logic::player_file::PART_COUNT;

// Which row of `PARTS` is which. Named because the garments, the hand and
// the tests address the table by number, and a table addressed by bare
// integers is one nobody can safely reorder -- a test says these still name
// what they say.
pub const HEAD: usize = 0;
pub const TORSO: usize = 1;
pub const ARM_RIGHT: usize = 2;
pub const FOREARM_RIGHT: usize = 3;
pub const ARM_LEFT: usize = 4;
pub const FOREARM_LEFT: usize = 5;
pub const LEG_RIGHT: usize = 6;
pub const SHIN_RIGHT: usize = 7;
pub const LEG_LEFT: usize = 8;
pub const SHIN_LEFT: usize = 9;

// The joints, in units, at rest. A limb turns about the joint at its top;
// the knee about the *front* of the leg and the elbow about the *back* of the
// arm -- the side each folds away from -- so a bent knee folds the shin's top
// into the thigh rather than opening a wedge of daylight behind it.
fn hips() -> Vec3 {
    Vec3::from(figure_file().hips)
}
fn neck() -> Vec3 {
    Vec3::from(figure_file().neck)
}
/// A joint of the right side as the file has it, on `side`.
fn sided(joint: [f32; 3], side: Side) -> Vec3 {
    Vec3::new(side.sign() * joint[0].abs(), joint[1], joint[2])
}
const MIDDLE: Vec3 = Vec3::new(0.0, crate::logic::player_pose::LYING_MIDDLE, 0.0);
fn shoulder(side: Side) -> Vec3 {
    sided(figure_file().shoulder, side)
}
/// Where a limb is spread out from: the *top inner* edge of an arm and the
/// *top outer* edge of a leg, so spreading turns the limb away from the body
/// next to it. About the middle, an arm spread by a hair put its inner top
/// corner into the torso's front face, in the torso's plane (`model_overlap`).
fn armpit(side: Side) -> Vec3 {
    sided(figure_file().armpit, side)
}
fn hip_edge(side: Side) -> Vec3 {
    sided(figure_file().hip_edge, side)
}
fn elbow(side: Side) -> Vec3 {
    sided(figure_file().elbow, side)
}
fn hip(side: Side) -> Vec3 {
    sided(figure_file().hip, side)
}
fn knee(side: Side) -> Vec3 {
    sided(figure_file().knee, side)
}

/// Which garment covers which band of which part, in units up from the feet.
///
/// **Worn on the body, not over it.** A garment was a shell a third of a
/// unit outside the part, wearing the part's own picture in the garment's
/// colour: off the grid, a tunic that was the wearer's own face and laces in
/// iron blue, and two padded legs that met in the middle and fought
/// (`model_overlap`). Now the band of the body a garment covers is drawn in
/// the garment's own picture (`GARMENT_FILE`), tinted -- on the grid, with
/// nothing to fight, and a cap that stops above the eyes rather than a
/// helmet that covers the face.
///
/// The bands themselves are hidden cubes of `player.bbmodel` named
/// `<slot> over <part>`.
fn covers() -> &'static [(usize, Slot, f32, f32)] {
    &figure_file().covers
}

/// The rucksack on a player's back: a box hanging off the torso, its front
/// face against the torso's back (opposite faces, so one is always culled),
/// high on the back where a framed pack rides and clear of the swinging
/// arms. On the garment sheet at (32, 0).
/// The box and its net are the cube `pack` in `player.bbmodel`.
fn pack_min() -> [f32; 3] {
    figure_file().pack_min
}
fn pack_max() -> [f32; 3] {
    figure_file().pack_max
}
fn pack_sheet() -> [f32; 2] {
    figure_file().pack_sheet
}

/// What colour the rucksack is drawn: hide and a stick frame. A constant
/// rather than a row in `types::garment_tint`, because that table is read by
/// the systems that decide how warm a player is, and a pack has nothing to
/// say to them.
const PACK_TINT: [f32; 3] = [0.62, 0.45, 0.30];

/// **A piece of a garment that stands off the body**: a helmet's shell, a
/// pauldron, a belt, a cloak's cape, a boot's toe, a snowshoe's frame, a
/// rucksack's straps. In model units at rest, riding `part`'s bone, and
/// reading the top-left of `patch` on the garment sheet a texel a sixteenth.
///
/// **Why there are any.** A garment was only ever its band of the body
/// repainted (`covers`), and the band is one grey picture tinted: an iron
/// cuirass was a leather tunic in blue-grey, a helmet a cap in a metal's
/// colour, a fur cloak a tunic in brown, and snowshoes a pair of pale
/// boots. The band is still what covers the body; these are what make the
/// material a shape -- plate stands off the shoulder, a hood stands round
/// the face, a snowshoe is wider than the foot.
///
/// **Why in code and not in `player.bbmodel`.** The file's hidden cubes are
/// bands *per slot* (`<slot> over <part>`), which is what every garment in
/// a slot shares. These belong to one *item* -- a helmet's shell is not a
/// cap's -- and the file has no word for an item. Weighed: a cube per item
/// named `<item> on <part>`, which would put every block name the game has
/// into a Blockbench file and make renaming an item a model edit.
///
/// **The rules every one of them keeps, and the tests that hold them to it**:
/// * whole sixteenths on the grid the part they ride is on, so a face
///   wears whole texels (`voxel_grid`);
/// * no face in a plane another face of the figure looks out of the same
///   way over the same patch -- a pauldron's top is a sixteenth over the
///   shoulder, not on it -- or the two fight (`model_overlap`);
/// * no deeper into the rest of the body, in any posture, than the part it
///   rides already goes (`a_garment_stands_off_the_body_in_every_posture`);
/// * where a blow would land on it is where it would have landed on the part
///   it covers (`a_blow_on_a_garment_lands_on_the_part_it_covers`).
#[derive(Debug, Clone, Copy)]
pub(crate) struct Trim {
    pub part: usize,
    pub min: [f32; 3],
    pub max: [f32; 3],
    patch: [f32; 2],
    /// Drawn again mirrored across the body, on the other side's part: a
    /// pauldron, a knee, a boot, a strap.
    paired: bool,
    /// Hung on the back, where the eye inside the body cannot see it --
    /// left out of the first person the way the rucksack is.
    behind: bool,
}

// Where on the garment sheet the pieces read, drawn by `tools/skins.py`
// (`trim_patches`): hide and cloth with a seam along a face's first row,
// beaten metal with a bright rim and rivets, and a snowshoe's lacing.
const SOFT: [f32; 2] = [52.0, 0.0];
const PLATE: [f32; 2] = [52.0, 11.0];
const LATTICE: [f32; 2] = [52.0, 22.0];

const fn trim(part: usize, min: [f32; 3], max: [f32; 3], patch: [f32; 2]) -> Trim {
    Trim { part, min, max, patch, paired: false, behind: false }
}
const fn pair(part: usize, min: [f32; 3], max: [f32; 3], patch: [f32; 2]) -> Trim {
    Trim { part, min, max, patch, paired: true, behind: false }
}

/// A helmet: a shell a half-sixteenth out round the head and a sixteenth
/// over it, open at the face -- its front is *inside* the head, a
/// half-sixteenth behind the face, so from in front only its rim shows round
/// the face and the band (`covers`) is the brow. And a nasal down the middle
/// column of the face, which is what makes it a helmet and not a hat --
/// over the nose and not the mouth: three long, it was a bar across the
/// whole face.
/// A sixteenth over the head is a fifth of one over the collider
/// (`TALL`): no ceiling a player can stand under is that low.
const HELM: [Trim; 2] = [
    trim(HEAD, [-4.0, 24.0, -3.0], [4.0, 29.0, 4.0], PLATE),
    trim(HEAD, [-0.5, 23.0, -4.5], [0.5, 25.0, -3.5], PLATE),
];
/// A hood: the helmet's shell in fur, without the nasal. It hung to a
/// sixteenth over the jaw at first, and a swimmer's forearm went through
/// its lower corners at every stroke where it passed clear of the head --
/// half a sixteenth wider than the head, the shell can only come down as
/// far as nothing passes beside the head.
const HOOD: [Trim; 1] = [trim(HEAD, [-4.0, 24.0, -3.0], [4.0, 29.0, 4.0], SOFT)];
/// A knitted cap's rolled brim, round the cap a row over its edge. Not on
/// the edge: the cap's band ends there, and the brim's underside lay in the
/// plane of the band's.
const BRIM: [Trim; 1] = [trim(HEAD, [-4.0, 26.0, -4.0], [4.0, 27.0, 4.0], SOFT)];
/// A leather cap's peak, over the eyes.
const PEAK: [Trim; 1] = [trim(HEAD, [-2.5, 25.0, -4.5], [2.5, 26.0, -3.5], SOFT)];
/// A belt, a half-sixteenth proud of the chest and the back. Narrower than
/// the torso: at its full width its ends would lie in the torso's sides,
/// and wider it would be in the forearms hanging beside it. A sixteenth
/// over the torso's bottom, whose underside it would otherwise share.
const BELT: Trim = trim(TORSO, [-2.5, 14.0, -2.5], [2.5, 15.0, 2.5], SOFT);
const GIRDLE: Trim = trim(TORSO, [-2.5, 14.0, -2.5], [2.5, 15.0, 2.5], PLATE);
/// **A pauldron, on the outer half of the shoulder only.** Over the whole
/// shoulder it was in the head whenever the head turned: a seven-wide head
/// turned on its neck sweeps its corners out to 4.95 sixteenths from the
/// middle, so the inner edge is at five. A sixteenth over the shoulder,
/// because *on* it its top lies in the arm's top.
const PAULDRONS: [Trim; 2] = [pair(ARM_RIGHT, [5.0, 18.0, -3.0], [7.0, 22.0, 3.0], PLATE), GIRDLE];
/// A fur cloak: the pauldrons' shape in fur over the shoulders, and the cape
/// down the back to the hips -- not past them, where a thigh swung back would
/// go through it. Its top a sixteenth under the shoulders, which is where a
/// head looking up comes down to.
const CLOAK: [Trim; 2] = [
    pair(ARM_RIGHT, [5.0, 18.0, -3.0], [7.0, 22.0, 3.0], SOFT),
    Trim { part: TORSO, min: [-3.0, 12.0, 2.0], max: [3.0, 20.0, 3.0], patch: SOFT, paired: false, behind: true },
];
/// A greave's knee plate, on the front of the shin under the knee: under it,
/// because the shin turns about the front of the knee and a plate over it
/// would fold into the thigh.
const KNEE: [Trim; 1] = [pair(SHIN_RIGHT, [0.75, 3.0, -3.0], [2.75, 6.0, -2.0], PLATE)];
/// A boot's toe, a sixteenth out in front of the foot: what makes a foot
/// read as shod from across a clearing.
const TOE: [Trim; 1] = [pair(SHIN_RIGHT, [0.25, 0.0, -3.0], [3.25, 1.0, -2.0], SOFT)];
const SABATON: [Trim; 1] = [pair(SHIN_RIGHT, [0.25, 0.0, -3.0], [3.25, 1.0, -2.0], PLATE)];
/// A snowshoe: a frame four wide and ten long under the foot, out to the
/// side and not in -- in, the two frames would lie in one plane between the
/// feet -- and starting a half-sixteenth in from the foot's inner side,
/// whose face it would otherwise share.
const SNOWSHOE: [Trim; 1] = [pair(SHIN_RIGHT, [0.75, 0.0, -6.0], [4.75, 1.0, 4.0], LATTICE)];
/// A rucksack's straps down the chest, which is how a pack is seen from in
/// front, clear of the belt. A sixteenth in from the chest's outer one:
/// out there the hit test calls a body an arm (`hit::ARMS_FROM`), and a
/// blow on a strap would have been a blow on the arm.
const STRAPS: [Trim; 1] = [pair(TORSO, [1.0, 15.0, -3.0], [2.0, 20.0, -2.0], SOFT)];

/// What stands off the body for one thing worn.
fn trims_of(block: BlockId) -> &'static [Trim] {
    use primitive_shared::types as t;
    match t::block_kind(block) {
        t::BLOCK_BRONZE_HELM | t::BLOCK_IRON_HELM => &HELM,
        t::BLOCK_FUR_HOOD => &HOOD,
        t::BLOCK_WOOL_CAP => &BRIM,
        t::BLOCK_LEATHER_CAP => &PEAK,
        t::BLOCK_BRONZE_CUIRASS | t::BLOCK_IRON_CUIRASS => &PAULDRONS,
        t::BLOCK_LEATHER_TUNIC | t::BLOCK_WOOL_TUNIC | t::BLOCK_CLOTH_TUNIC | t::BLOCK_TARRED_TUNIC => {
            std::slice::from_ref(&BELT)
        }
        t::BLOCK_FUR_CLOAK => &CLOAK,
        t::BLOCK_BRONZE_GREAVES | t::BLOCK_IRON_GREAVES => &KNEE,
        t::BLOCK_LEATHER_BOOTS | t::BLOCK_WOOL_BOOTS => &TOE,
        t::BLOCK_BRONZE_BOOTS | t::BLOCK_IRON_BOOTS => &SABATON,
        t::BLOCK_SNOWSHOES => &SNOWSHOE,
        t::BLOCK_RUCKSACK => &STRAPS,
        _ => &[],
    }
}

/// **Whether a garment is drawn on the band it covers at all.** Everything
/// but snowshoes: a snowshoe is a frame strapped under whatever the wearer
/// has on their feet, and drawn as the band it was a pair of pale wooden
/// boots.
fn draws_band(block: BlockId) -> bool {
    primitive_shared::types::block_kind(block) != primitive_shared::types::BLOCK_SNOWSHOES
}

/// The other side's half of a paired piece.
fn mirrored(t: Trim) -> Trim {
    let part = match t.part {
        ARM_RIGHT => ARM_LEFT,
        FOREARM_RIGHT => FOREARM_LEFT,
        LEG_RIGHT => LEG_LEFT,
        SHIN_RIGHT => SHIN_LEFT,
        other => other,
    };
    Trim { part, min: [-t.max[0], t.min[1], t.min[2]], max: [-t.min[0], t.max[1], t.max[2]], ..t }
}

/// Every piece standing off a body in this outfit, with what it is part of.
pub(crate) fn worn_trims(outfit: &Outfit) -> Vec<(Trim, BlockId)> {
    let mut all = Vec::new();
    for slot in primitive_shared::equipment::ALL_SLOTS {
        let block = outfit.worn_in(slot);
        if block == BLOCK_AIR {
            continue;
        }
        for &t in trims_of(block) {
            all.push((t, block));
            if t.paired {
                all.push((mirrored(t), block));
            }
        }
    }
    all
}

/// What colour a piece is drawn: its garment's, or the rucksack's leather.
fn trim_colour(block: BlockId, tint: [f32; 3]) -> [f32; 3] {
    if primitive_shared::types::block_kind(block) == primitive_shared::types::BLOCK_RUCKSACK {
        [PACK_TINT[0] * tint[0], PACK_TINT[1] * tint[1], PACK_TINT[2] * tint[2]]
    } else {
        garment_colour(block, tint)
    }
}

/// Where a piece's face reads the sheet: the top-left of its patch, as big
/// as the face is in sixteenths.
fn trim_net(t: &Trim, face_index: usize) -> [f32; 4] {
    let size = [t.max[0] - t.min[0], t.max[1] - t.min[1], t.max[2] - t.min[2]];
    let (w, h) = match face_index {
        0 | 1 => (size[0], size[2]),
        2 | 3 => (size[2], size[1]),
        _ => (size[0], size[1]),
    };
    [t.patch[0], t.patch[1], w, h]
}

/// The rucksack's box for an outfit: **over a cape, not in it** -- a cloak's
/// cape lies where the pack's front would, and the two in one plane fought.
/// A pack is slung over a cloak, so it is pushed back by the cape's depth.
fn pack_box(outfit: &Outfit) -> ([f32; 3], [f32; 3]) {
    let (mut min, mut max) = (pack_min(), pack_max());
    let behind = worn_trims(outfit).iter().filter(|(t, _)| t.behind).map(|(t, _)| t.max[2]).fold(min[2], f32::max);
    let push = behind - min[2];
    min[2] += push;
    max[2] += push;
    (min, max)
}

/// Where one face of a box sits on the sheet, in texels, `[x, y, w, h]`.
///
/// **The classic unfolded box**: four sides in a strip, the top and the
/// bottom above them, offset by the depth -- arithmetic on the limb's own
/// size, so a part that changes size takes its picture with it. A part that
/// is a band of a limb wears the same band of the limb's sides; its top and
/// bottom wear the limb's crown and sole, which are what the joint between
/// two bands looks like if anybody ever sees it.
///
/// **Both arms share one net, and both legs another**: the two sides of a
/// box are mirror images (`face_uv` maps `u = 1 - z` on +X and `u = z` on
/// -X), which on a sleeve is invisible because a sleeve is symmetric.
#[cfg(test)]
pub fn net(part: &Part, face_index: usize) -> [f32; 4] {
    band_net(part.sheet, part.limb, face_index, part.band)
}

fn limb_net(sheet: [f32; 2], size: [f32; 3], face_index: usize) -> [f32; 4] {
    let [x, y] = sheet;
    let [w, h, d] = size;
    // The mesher's face order is 0 +Y, 1 -Y, 2 +X, 3 -X, 4 +Z, 5 -Z, and a
    // player faces -Z in their own space -- so face 5 is the face.
    match face_index {
        0 => [x + d, y, w, d],
        1 => [x + d + w, y, w, d],
        2 => [x, y + d, d, h],
        3 => [x + d + w, y + d, d, h],
        4 => [x + d + w + d, y + d, w, h],
        _ => [x + d, y + d, w, h],
    }
}

pub(crate) fn band_net(sheet: [f32; 2], size: [f32; 3], face_index: usize, band: (f32, f32)) -> [f32; 4] {
    let [x, y, w, h] = limb_net(sheet, size, face_index);
    if face_index < 2 {
        return [x, y, w, h];
    }
    [x, y + band.0 * h, w, (band.1 - band.0) * h]
}

/// How far a rider is let down, in model units: so the seat of their
/// trousers -- the bottom of the torso, at the hip -- is on the saddle.
///
/// **Measured off the horse, not written down here**: the server puts a
/// rider's feet `horse::RIDER_LIFT` over the horse's, and the saddle is laid
/// on the horse model's back, so a horse made taller takes its rider up.
pub fn mount_drop() -> f32 {
    let seat = crate::logic::animal_model::saddle_top() - primitive_shared::horse::RIDER_LIFT;
    hips().y - seat / SCALE
}

/// A turn about a point, in the model's units.
fn about(pivot: Vec3, turn: Quat) -> Mat4 {
    Mat4::from_translation(pivot) * Mat4::from_quat(turn) * Mat4::from_translation(-pivot)
}

/// **One figure, posed**: where every box of it is, as a matrix a box at
/// rest is put through, and the turn of the whole.
///
/// Built once a figure a frame and asked of every corner, every carried
/// thing and every hand: one copy of the arithmetic, so a tool cannot hang a
/// foot away from the fist holding it.
pub struct Figure {
    /// The model's units to the caller's space: the feet, the facing, the
    /// scale, the drop and the turn onto the back or the face.
    root: Mat4,
    /// ...the same without the translation and the scale: a pure turn.
    turn: Quat,
    /// Each part, rest to posed, in model units.
    bones: [Mat4; PART_COUNT],
    pub rig: Rig,
    /// **Where the tops of the thighs are held**, for the body the eye sees:
    /// every point of a thigh on the hip line is placed through this rather
    /// than the thigh's own bone (`pin_the_hips`). `None` for everybody else.
    hips: Option<Mat4>,
}

impl Figure {
    pub fn new(pose: &Pose, rig: &Rig, feet: Vec3) -> Figure {
        // The model faces -Z and a yaw of nought looks along +X: the quarter
        // turn that maps one onto the other, then the yaw. A turn and never a
        // reflection -- a reflected box is wound inside out.
        let facing = Quat::from_rotation_y(-pose.yaw - std::f32::consts::FRAC_PI_2);
        let incline = Quat::from_rotation_x(-rig.incline);
        let root = Mat4::from_translation(feet)
            * Mat4::from_quat(facing)
            * Mat4::from_scale(Vec3::splat(SCALE))
            * Mat4::from_translation(Vec3::new(0.0, -rig.drop, 0.0))
            * about(MIDDLE, incline);
        let torso = torso_frame(rig);
        let head = torso * about(neck(), Quat::from_rotation_y(rig.head[1]) * Quat::from_rotation_x(rig.head[0]));
        let upper = |side: Side| {
            let [flex, spread, across] = rig.shoulder[side.index()];
            torso
                * about(shoulder(side), Quat::from_rotation_y(side.sign() * across) * Quat::from_rotation_x(flex))
                * about(armpit(side), Quat::from_rotation_z(side.sign() * spread))
        };
        let fore = |side: Side| upper(side) * about(elbow(side), Quat::from_rotation_x(rig.elbow[side.index()]));
        // The leg drawn longer from the hip to reach its ground
        // (`Rig::reach`), before any joint turns it: the thigh and the shin
        // alike, the knee carried down to where the longer thigh ends.
        // Everybody else's legs, and the eye's on level ground, are the
        // figure exactly as it was: no matrix at all, not an identity
        // rounded twice.
        let long = |side: Side| {
            let reach = rig.reach[side.index()];
            if reach <= 0.0 {
                return Mat4::IDENTITY;
            }
            let k = (crate::logic::player_pose::LEG + reach) / crate::logic::player_pose::LEG;
            let at = hip(side);
            Mat4::from_translation(at) * Mat4::from_scale(Vec3::new(1.0, k, 1.0)) * Mat4::from_translation(-at)
        };
        let knee_at = |side: Side| long(side).transform_point3(knee(side));
        let thigh_turn = |side: Side| {
            let [flex, spread, turn] = rig.hip[side.index()];
            about(hip(side), Quat::from_rotation_y(-side.sign() * turn) * Quat::from_rotation_x(flex))
                * about(hip_edge(side), Quat::from_rotation_z(side.sign() * spread))
        };
        let thigh = |side: Side| thigh_turn(side) * long(side);
        let shin = |side: Side| {
            thigh_turn(side)
                * about(knee_at(side), Quat::from_rotation_x(-rig.knee[side.index()]))
                * about(knee_at(side) * Vec3::new(1.0, 1.0, 0.0), Quat::from_rotation_z(-side.sign() * rig.shin_in[side.index()]))
                * long(side)
        };
        let bones = std::array::from_fn(|i| match PARTS[i].bone {
            Bone::Torso => torso,
            Bone::Head => head,
            Bone::Upper(side) => upper(side),
            Bone::Fore(side) => fore(side),
            Bone::Thigh(side) => thigh(side),
            Bone::Shin(side) => shin(side),
        });
        Figure { root, turn: facing * incline, bones, rig: *rig, hips: None }
    }

    /// Where a point of a part, at rest in model units, is drawn.
    pub fn place(&self, part: usize, unit: Vec3) -> Vec3 {
        if let (Some(hips), Bone::Thigh(_)) = (self.hips, PARTS[part].bone) {
            let p = &PARTS[part];
            if unit.y >= p.at[1] + p.size[1] * 0.5 - 1e-3 {
                let half = PARTS[TORSO].size[0] * 0.5;
                let held = Vec3::new(unit.x.clamp(-half, half), unit.y, unit.z);
                return self.root.transform_point3(hips.transform_point3(held));
            }
        }
        self.root.transform_point3(self.bones[part].transform_point3(unit))
    }

    /// The turn a part has in the caller's space.
    pub fn orientation(&self, part: usize) -> Quat {
        self.turn * Quat::from_mat4(&self.bones[part])
    }

    /// The body's own facing in the caller's space, without any limb's turn.
    pub fn body_turn(&self) -> Quat {
        self.turn
    }
}

/// One box of the figure, emitted through a figure's part.
///
/// `sheet` answers, per face, which rectangle of the sheet the box wears and
/// `layer` which layer of the array. The normal is the cross product of the
/// corners just emitted, never a table turned alongside them: a table is the
/// same answer written twice, and a box wound inside out would be lit as
/// though it were not.
#[allow(clippy::too_many_arguments)]
fn push_box(
    placed: impl Fn(Vec3) -> Vec3,
    min: [f32; 3],
    max: [f32; 3],
    sheet: impl Fn(usize) -> [f32; 4],
    keep: impl Fn(usize) -> bool,
    layer: u32,
    tint: [f32; 3],
    vertices: &mut Vec<ActorVertex>,
    indices: &mut Vec<u32>,
) {
    push_box_topped(placed, min, max, |_, _| 1.0, sheet, keep, layer, tint, vertices, indices);
}

/// `push_box` with the top of each of its four upright edges at its own
/// height: `top(x, z)`, for the edge at the box's corner `x`, `z` (each 0 or
/// 1), is how far up the box that edge stands, 1 being all of it. The top
/// face is then the plane through the four, and each side's picture is cut
/// where its edges are, not squeezed -- a corner at half the height wears
/// the middle of the picture (`face_uv` reads the side faces' `v` off `y`).
///
/// For a box cut by a slanting plane (`append_first_person`); every other
/// box is `push_box`, all four edges whole, the same vertices as ever.
#[allow(clippy::too_many_arguments)]
fn push_box_topped(
    placed: impl Fn(Vec3) -> Vec3,
    min: [f32; 3],
    max: [f32; 3],
    top: impl Fn(f32, f32) -> f32,
    sheet: impl Fn(usize) -> [f32; 4],
    keep: impl Fn(usize) -> bool,
    layer: u32,
    tint: [f32; 3],
    vertices: &mut Vec<ActorVertex>,
    indices: &mut Vec<u32>,
) {
    let up = |c: [f32; 3]| if c[1] > 0.5 { [c[0], top(c[0], c[2]), c[2]] } else { c };
    for (face_index, face) in faces().iter().enumerate().filter(|&(face_index, _)| keep(face_index)) {
        let [rx, ry, rw, rh] = sheet(face_index);
        let base = vertices.len() as u32;
        let corners: [[f32; 3]; 4] = std::array::from_fn(|slot| {
            let c = up(face.corners[slot]);
            placed(Vec3::new(
                min[0] + c[0] * (max[0] - min[0]),
                min[1] + c[1] * (max[1] - min[1]),
                min[2] + c[2] * (max[2] - min[2]),
            ))
            .to_array()
        });
        let normal = face_normal(&corners);
        for (slot, corner) in face.corners.iter().enumerate() {
            let [u, v] = face_uv(face_index, up(*corner));
            vertices.push(ActorVertex {
                position: corners[slot],
                color: tint,
                normal,
                uv: [(rx + u * rw) / SHEET_WIDTH, (ry + v * rh) / SHEET_HEIGHT],
                // The light is the caller's to write (`build_actor_mesh_into`,
                // which knows the light map); the layer rides above it.
                light: crate::net::remote_players::OPEN_AIR | (layer << SKIN_LAYER_SHIFT),
            });
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
}

/// The bands a part is drawn in, bottom to top: `(low, high, what covers it)`
/// in units up from the feet. One band and nothing worn is the bare part.
fn bands(part: usize, outfit: &Outfit) -> Vec<(f32, f32, Option<BlockId>)> {
    let p = &PARTS[part];
    let (low, high) = (p.at[1] - p.size[1] * 0.5, p.at[1] + p.size[1] * 0.5);
    let mut cuts = vec![low, high];
    let worn: Vec<(f32, f32, BlockId)> = covers()
        .iter()
        .filter(|(index, ..)| *index == part)
        .filter_map(|&(_, slot, a, b)| {
            let block = outfit.worn_in(slot);
            (block != BLOCK_AIR && draws_band(block)).then_some((a.max(low), b.min(high), block))
        })
        .collect();
    for &(a, b, _) in &worn {
        cuts.push(a);
        cuts.push(b);
    }
    cuts.sort_by(|a, b| a.total_cmp(b));
    cuts.dedup();
    cuts.windows(2)
        .map(|pair| {
            let middle = (pair[0] + pair[1]) * 0.5;
            let cover = worn.iter().find(|&&(a, b, _)| middle > a && middle < b).map(|&(_, _, block)| block);
            (pair[0], pair[1], cover)
        })
        .collect()
}

/// The whole figure, appended to an actor mesh, at its pose's own moment.
///
/// `feet` is the point the server sends -- the bottom centre of the
/// collider -- already in render-origin space.
#[cfg(test)]
pub fn append(pose: &Pose, feet: Vec3, tint: [f32; 3], vertices: &mut Vec<ActorVertex>, indices: &mut Vec<u32>) {
    append_rigged(pose, &rig(pose), feet, tint, vertices, indices);
}

/// ...with the body's angles handed in: the rig another player's animator
/// has already limited to what a frame may move (`Animator::shown`).
///
/// **The body first, part by part, and the pack last.** A bare figure is
/// exactly `PARTS.len()` boxes in part order, which is what lets the tests
/// find a part by arithmetic; a garment splits the part it covers into bands
/// in place.
pub fn append_rigged(
    pose: &Pose,
    rig: &Rig,
    feet: Vec3,
    tint: [f32; 3],
    vertices: &mut Vec<ActorVertex>,
    indices: &mut Vec<u32>,
) {
    append_parts(pose, rig, feet, tint, |_, _| true, |_| f32::INFINITY, vertices, indices);
}

/// The rucksack's number, for `append_parts`' `keep`: after every part.
const PACK: usize = PART_COUNT;

/// `append_rigged`, keeping only the faces `keep(part, face)` says -- `PACK`
/// for the rucksack's -- and each part only up to `cut(part)`, in units up
/// from the feet at rest: cut, not squeezed, so what is left wears the
/// picture it wore and the cut is closed by the part's own top.
#[allow(clippy::too_many_arguments)]
fn append_parts(
    pose: &Pose,
    rig: &Rig,
    feet: Vec3,
    tint: [f32; 3],
    keep: impl Fn(usize, usize) -> bool,
    cut: impl Fn(usize) -> f32,
    vertices: &mut Vec<ActorVertex>,
    indices: &mut Vec<u32>,
) {
    append_figure_parts(&Figure::new(pose, rig, feet), pose, tint, keep, |part, _, _| cut(part), vertices, indices);
}

/// `append_parts` through a figure already posed -- one whose arms
/// `append_first_person_arms` has aimed by hand -- and cut column by
/// column: `cut(part, x, z)` is how high the part's upright edge at `x`, `z`
/// (in units, at rest) is kept, so a part can be cut by a slanting plane
/// (`append_first_person`).
#[allow(clippy::too_many_arguments)]
fn append_figure_parts(
    figure: &Figure,
    pose: &Pose,
    tint: [f32; 3],
    keep: impl Fn(usize, usize) -> bool,
    cut: impl Fn(usize, f32, f32) -> f32,
    vertices: &mut Vec<ActorVertex>,
    indices: &mut Vec<u32>,
) {
    let skin = skin_layer(pose.skin);
    for (index, part) in PARTS.iter().enumerate() {
        let inset = joint_inset(part);
        let (x0, x1) = (part.at[0] - part.size[0] * 0.5 + inset, part.at[0] + part.size[0] * 0.5 - inset);
        let (z0, z1) = (part.at[2] - part.size[2] * 0.5, part.at[2] + part.size[2] * 0.5);
        let limb_top = limb_top(part);
        let cuts = [[cut(index, x0, z0), cut(index, x0, z1)], [cut(index, x1, z0), cut(index, x1, z1)]];
        let highest = cuts.iter().flatten().fold(f32::MIN, |a, &b| a.max(b));
        for (low, high, cover) in bands(index, &pose.outfit).into_iter().filter(|&(low, ..)| low < highest) {
            let high = high.min(highest);
            let band = ((limb_top - high) / part.limb[1], (limb_top - low) / part.limb[1]);
            let (layer, colour) = match cover {
                Some(block) => (GARMENT_LAYER, garment_colour(block, tint)),
                None => (skin, tint),
            };
            // Each edge up to its own cut, inside the band: a band wholly
            // over an edge's cut stands nought high there.
            let edge = |x: f32, z: f32| (cuts[usize::from(x > 0.5)][usize::from(z > 0.5)].clamp(low, high) - low) / (high - low);
            push_box_topped(
                |unit| figure.place(index, unit),
                [x0, low, z0],
                [x1, high, z1],
                edge,
                |face| band_net(part.sheet, part.limb, face, band),
                |face| keep(index, face),
                layer,
                colour,
                vertices,
                indices,
            );
        }
    }
    if pose.outfit.worn_in(Slot::Back) != BLOCK_AIR {
        let (min, max) = pack_box(&pose.outfit);
        push_box(
            |unit| figure.place(TORSO, unit),
            min,
            max,
            |face| limb_net(pack_sheet(), pack_size(), face),
            |face| keep(PACK, face),
            GARMENT_LAYER,
            [PACK_TINT[0] * tint[0], PACK_TINT[1] * tint[1], PACK_TINT[2] * tint[2]],
            vertices,
            indices,
        );
    }
    // **The pieces standing off the body, last**: after the pack, so a bare
    // figure and a packed one are still the boxes the tests count by.
    for (t, block) in worn_trims(&pose.outfit) {
        let host = if t.behind { PACK } else { t.part };
        let cuts = [[cut(t.part, t.min[0], t.min[2]), cut(t.part, t.min[0], t.max[2])], [cut(t.part, t.max[0], t.min[2]), cut(t.part, t.max[0], t.max[2])]];
        let highest = cuts.iter().flatten().fold(f32::MIN, |a, &b| a.max(b));
        if t.min[1] >= highest {
            continue;
        }
        let high = t.max[1].min(highest);
        let edge = |x: f32, z: f32| (cuts[usize::from(x > 0.5)][usize::from(z > 0.5)].clamp(t.min[1], high) - t.min[1]) / (high - t.min[1]);
        push_box_topped(
            |unit| figure.place(t.part, unit),
            t.min,
            [t.max[0], high, t.max[2]],
            edge,
            |face| trim_net(&t, face),
            |face| keep(host, face),
            GARMENT_LAYER,
            trim_colour(block, tint),
            vertices,
            indices,
        );
    }
}

// ---- the player's own body, from inside it ----

/// **Which parts the eye sees of its own body: the legs, and the torso
/// over them while it is upright.**
///
/// "Видно только ноги, туловища нету": the body was the legs alone, because
/// the torso drawn as everybody else sees it was, from an eye a sixth of a
/// block over its top, its top or its inside -- a flat plate across every
/// look down, or a trough of tunic floating ahead of the boots in a crouch
/// ("непонятна и сломана"). Three answers were weighed:
///
/// * *A first-person torso of its own, shaped for the view*: the second
///   figure `own_body` refuses, and a tunic bought would have to be drawn
///   on both.
/// * *The torso as it stands, with its upper chest cut away*: tried
///   (`shots/fp-torso/try`), and a cut torso seen from above is still a
///   lid -- a featureless square of the tunic's shoulder, bigger the closer
///   the cut comes to the eye.
/// * **The figure's own torso, upright on the hips, with the eye over the
///   front of the chest (`EYE_OVER_CHEST`)** (chosen). It was leaned back
///   from the hips as the look went down, so a box showed the eye its front
///   the way a bulging chest does -- and the owner saw a body arching
///   backwards and its back going through the wall behind it
///   (`own_body::OwnBody::seen_by_the_eye` has the arithmetic). Upright it
///   is the figure everybody else sees, over the hips the collider holds;
///   the shadow is cast by the figure bowed forward, as a body looking at
///   its feet is (`own_body::build_shadow_into`).
///
/// Not on the belly or the back -- swimming, crawling, in bed -- where the
/// chest lies along the look under the face and is only ever its back or
/// its lid; there the legs are what is drawn, as before.
///
/// Not the head, because the eye is in it -- drawn, its inside faces are
/// culled and its front is a wall a hair past the near plane the moment the
/// player looks down. Not the arms here either: they are drawn on their own
/// (`append_first_person_arms`), reaching for what the hand holds, in the
/// hand's slice of the depth range -- posed as everybody else sees them they
/// hung at the sides while the tool floated in the corner of the frame. The
/// rucksack rides on the back, where the eye cannot be.
pub fn drawn_in_first_person(part: usize, posture: Posture) -> bool {
    match PARTS[part].bone {
        Bone::Thigh(_) | Bone::Shin(_) => true,
        Bone::Torso => matches!(posture, Posture::Standing | Posture::Sitting | Posture::Mounted),
        _ => false,
    }
}

/// **Whether the body is on a seat** -- a stool, a chair, the stern of a
/// raft, a saddle -- and so drawn where it sits rather than behind the eye.
///
/// A seated body's thighs run forward under the look, so the lap is in front
/// of the eye and a look down finds it where it is; and a rider's boots are
/// in stirrups hung from where the server sits them
/// (`animal_model::append_tack`), so a rider set back from the eye would
/// have their boots a third of a block behind the irons. The eye is over
/// the chest instead, and the chest is cut under it
/// (`first_person_torso_top`) rather than the body let down off the seat.
fn seated(posture: Posture) -> bool {
    matches!(posture, Posture::Sitting | Posture::Mounted)
}

/// How far in front of the chest the eye is on a level look, and looking
/// straight down, in blocks, for a body not on its feet.
const AHEAD_LEVEL: f32 = SCALE;
const AHEAD_DOWN: f32 = 5.0 * SCALE;

/// **How far behind the eye the hips of a body on its feet stand**, in
/// model units: the chest's front half a unit behind the eye's plumb line,
/// which is where a face's eyes are over a chest.
///
/// Under the eye -- where the legs alone stood -- the chest drawn over them
/// is the whole bottom of a look down, and the legs behind it are hidden:
/// a box's belly is exactly as far forward as its toes. Two and a half
/// back, a look down passes the chest's front to the knees and the toes,
/// and the collider still holds the boots (`feet_in_collider`). Five back
/// -- the first try at a torso -- put the boots a third of a block off
/// the collider.
///
/// **Three and a half, with the body the eye sees thinned**
/// (`FIRST_PERSON_DEPTH`): a thinner chest and shorter boots fit the
/// collider further back, and set back this far the chest's front is an
/// eighth of a block behind the eye's plumb line -- a look down at 45 to 90
/// degrees sees its face and the belt, where at two and a half it stood a
/// fiftieth of a block behind, edge on ("игрок всё ещё не видит грудь").
const EYE_OVER_CHEST: f32 = 3.5;

/// **How far behind the eye the neck is put**, in blocks, along the look:
/// `EYE_OVER_CHEST` for a body on its feet, nothing
/// for one on a seat (`seated`), and for one on its belly or its back --
/// lying along the look -- the chest's half-depth and the eye's place in
/// front of it, which grows as the look goes down, so the legs stay behind
/// the eye where they are.
pub fn first_person_back(posture: Posture, pitch: f32) -> f32 {
    if seated(posture) {
        return 0.0;
    }
    if posture == Posture::Standing {
        return EYE_OVER_CHEST * SCALE;
    }
    let down = (-pitch).clamp(0.0, std::f32::consts::FRAC_PI_2);
    let t = ((down - 0.9) / 0.6).clamp(0.0, 1.0);
    let bow = t * t * (3.0 - 2.0 * t);
    PARTS[TORSO].size[2] * 0.5 * SCALE + AHEAD_LEVEL + (AHEAD_DOWN - AHEAD_LEVEL) * bow
}

/// **How far under the eye the top of the body is kept**, at the least, in
/// blocks: twice the camera's near plane (`Camera::z_near`, 0.05).
///
/// A body placed by its feet does not know where the eye is, and in two
/// postures the eye is lower than the figure: a sleeper's eye is
/// `geometry::LYING_EYE` (0.28) over the feet and the chest of the figure
/// lying on its back is 0.375, so the camera would sit *inside* the torso
/// and the screen would be its back faces; a crawler's is 0.45 against a
/// back at 0.375,
/// close enough for the near plane to slice it. Those are let down until
/// they are clear -- into the mattress, by a fifth of a block, which from
/// the pillow nobody can see -- and every other posture already is.
pub const FIRST_PERSON_CLEAR: f32 = 0.1;

/// **Where the first-person body's feet go**, from where the physics puts
/// the feet, where the eye is, and which way it looks.
///
/// **Under the eye by the neck, on the ground by the feet.** The neck is
/// set `first_person_back` behind the eye -- along the way the body faces
/// on its feet, along the look lying down -- across the ground only: a lean or a crouch then moves the hips and the legs, and
/// the shoulders stay where the eye expects them. Up and down the feet are
/// where the physics says -- anchoring the figure at the eye instead would
/// lift a crouching body off the ground, because the eye does not crouch -- and
/// only let down where the body would reach `FIRST_PERSON_CLEAR` of the eye.
pub fn first_person_feet(pose: &Pose, rig: &Rig, feet: Vec3, eye: Vec3, look_yaw: f32, pitch: f32) -> Vec3 {
    let figure = Figure::new(pose, rig, feet);
    let neck = figure.place(TORSO, neck());
    if seated(pose.posture) {
        // Where the seat put it: see `seated`. Only let down, if it must be.
        let top = drawn_corners(&figure).map(|corner| corner.y).fold(f32::MIN, f32::max);
        return feet - Vec3::Y * (top - (eye.y - FIRST_PERSON_CLEAR)).max(0.0);
    }
    // **Behind the eye along the way the body faces, on its feet** -- along
    // the look only for a body lying along it. "Тело крутится даже когда
    // зажимаю alt": the neck was put behind the eye along the *look*, so a
    // head turned on a body that stood still -- a free look, or any look
    // round inside the neck's dead zone -- swung the whole body round the
    // eye, the boots sliding a third of a block across the ground for a
    // right angle of look. A head turns on a neck that stays put. Behind
    // along the body's own facing, the body stands where it stands until
    // the body itself turns (`Animator`), and the head is the only thing a
    // look moves.
    let along = if pose.posture == Posture::Standing { pose.yaw } else { look_yaw };
    let back = Vec3::new(along.cos(), 0.0, along.sin()) * first_person_back(pose.posture, pitch);
    let want = eye - back;
    let top = drawn_corners(&figure).map(|corner| corner.y).fold(f32::MIN, f32::max);
    let lower = (top - (eye.y - FIRST_PERSON_CLEAR)).max(0.0);
    // **...but never off the collider.** The neck put under the eye looking
    // straight down set the whole body back by most of half a block, and
    // the feet went with it: a player standing against a wall saw their
    // boots a third of a block from it, and at the edge of a slab one boot
    // stood over the grass the collider was not on ("плохо стыкуются с
    // коллизией и ландшафтом"). The feet go no further from the collider's
    // middle than keeps a whole boot inside it; looking down past that, the
    // chest comes into the bottom of the view, as a person's does.
    // On the feet only: a swimmer or a crawler lies along the look, and its
    // feet are nowhere near the floor the collider is on.
    // **On its feet, by the hips**: the legs hang from them and the torso
    // leans about them, so placed by the hips the legs stand where they
    // stand whatever the chest does (`own_body::build_shadow_into`) -- by the neck,
    // a bow carried the legs forward.
    let anchor = if pose.posture == Posture::Standing { figure.place(TORSO, hips()) } else { neck };
    let shift = Vec3::new(want.x - anchor.x, 0.0, want.z - anchor.z);
    let mut shift = if pose.posture == Posture::Standing { shift.clamp_length_max(feet_in_collider()) } else { shift };
    // **...and the chest over the collider too**, on its feet -- the
    // collider's breadth and depth as the body faces, not the world's square.
    // The boots are held to a circle, and the chest is wider than a boot:
    // whatever of it stands further than half the collider's width from its
    // middle, along the way the body faces or across it, is taken back off
    // the shift.
    //
    // **Turned with the body, because the world's square held the chest
    // under the eye.** The chest is as wide as the collider
    // (`first_person_width`), and a box that wide fits the square turned
    // fifteen degrees only with its middle on the square's: the shift that
    // puts the neck behind the eye was taken back to nothing at any facing
    // off the four axes, and the eye stood over the middle of the chest's
    // top. From over the top no cut through the eye hides it (`chest_cut`);
    // only the body stood back off the collider did, and that is had only
    // where there is air behind (`own_body::OwnBody::setback_room`). With a
    // wall, a pit, or ground rising behind -- "на плавных переходах да и не
    // только" -- the whole top of the chest was drawn, a flat plate with the
    // neck in it across the middle of a look down. Held in the collider as
    // the body faces, the chest's front is an eighth of a block behind the
    // eye at every facing, wherever the body stands.
    //
    // What a diagonal takes past the world's square is the back corners of
    // the chest and the heels, by a tenth of a block at most, and the eye
    // sees no face of them: the back and the outer sides face away from an
    // eye inside the body's width and the top is cut edge on, so into a
    // block they are under that block's own faces, and out over a ledge
    // they hide nothing the boots' fronts do not.
    if pose.posture == Posture::Standing {
        // Where each corner stands from the feet the figure is placed by,
        // so a correction made for one corner is seen by the next.
        let figure = Figure::new(pose, rig, Vec3::ZERO);
        let torso = &PARTS[TORSO];
        let half = primitive_shared::geometry::PLAYER_HALF_WIDTH;
        let (along, across) = (Vec3::new(pose.yaw.cos(), 0.0, pose.yaw.sin()), Vec3::new(-pose.yaw.sin(), 0.0, pose.yaw.cos()));
        for corner in 0..8 {
            // The chest as the eye's body has it (`FIRST_PERSON_DEPTH`,
            // `first_person_width`).
            let deep = |axis: usize| match axis {
                0 => first_person_width(),
                2 => FIRST_PERSON_DEPTH,
                _ => 1.0,
            };
            let pick = |axis: usize, bit: usize| {
                torso.at[axis] + if corner & bit == 0 { -0.5 } else { 0.5 } * torso.size[axis] * deep(axis)
            };
            let at = figure.place(TORSO, Vec3::new(pick(0, 1), pick(1, 2), pick(2, 4)));
            for way in [along, across] {
                let out = (at + shift).dot(way);
                shift -= way * ((out - half).max(0.0) + (out + half).min(0.0));
            }
        }
    }
    feet + shift - Vec3::Y * lower
}

/// How far the first-person body's feet may stand from the middle of the
/// collider, in blocks: its half-width less half a boot's length, so the
/// whole of each boot is over what the collider stands on.
fn feet_in_collider() -> f32 {
    primitive_shared::geometry::PLAYER_HALF_WIDTH - PARTS[SHIN_RIGHT].size[2] * 0.5 * SCALE * FIRST_PERSON_DEPTH
}



/// Where each sole's middle is, right then left, for the eye's own figure
/// posed by `rig` with its feet at `feet`: where the ground under a foot is
/// looked for (`own_body`).
pub fn soles(pose: &Pose, rig: &Rig, feet: Vec3) -> [Vec3; 2] {
    // As the eye's body draws them, widened to the collider
    // (`first_person_width`): a sole looked for where the figure's narrower
    // one would be found the slab beside a boot that stood over the grass.
    let mut figure = Figure::new(pose, rig, feet);
    thin_the_body(&mut figure);
    [SHIN_RIGHT, SHIN_LEFT].map(|part| figure.place(part, Vec3::new(PARTS[part].at[0], 0.0, PARTS[part].at[2])))
}

/// Every corner of the legs the first-person body draws, posed: what is let
/// down to clear the eye. Not the torso, which is cut under the eye instead
/// (`first_person_torso_top`) -- let down by it, a rider sank through the
/// saddle.
fn drawn_corners(figure: &Figure) -> impl Iterator<Item = Vec3> + '_ {
    PARTS
        .iter()
        .enumerate()
        .filter(|&(index, _)| matches!(PARTS[index].bone, Bone::Thigh(_) | Bone::Shin(_)))
        .map(|(index, part)| {
            let half = [part.size[0] * 0.5, part.size[1] * 0.5, part.size[2] * 0.5];
            let min = [part.at[0] - half[0], part.at[1] - half[1], part.at[2] - half[2]];
            let max = [part.at[0] + half[0], part.at[1] + half[1], part.at[2] + half[2]];
            (index, min, max)
        })
        .flat_map(move |(index, min, max)| {
            (0..8).map(move |corner| {
                let pick = |axis: usize| if corner & (1 << axis) == 0 { min[axis] } else { max[axis] };
                figure.place(index, Vec3::new(pick(0), pick(1), pick(2)))
            })
        })
}

/// **The player's own body, as the eye inside it sees it**: the legs, the
/// torso while upright, and what is worn on them, placed by
/// `first_person_feet`.
/// See `drawn_in_first_person` for what is left out and why.
#[allow(clippy::too_many_arguments)]
pub fn append_first_person(
    pose: &Pose,
    rig: &Rig,
    feet: Vec3,
    eye: Vec3,
    look_yaw: f32,
    pitch: f32,
    view: Vec3,
    vertices: &mut Vec<ActorVertex>,
    indices: &mut Vec<u32>,
) {
    let placed = first_person_feet(pose, rig, feet, eye, look_yaw, pitch);
    let mut figure = Figure::new(pose, rig, placed);
    let top = first_person_torso_top(&figure, eye);
    thin_the_body(&mut figure);
    if pose.posture == Posture::Standing {
        raise_the_chest(&mut figure, view);
    }
    let keep = |part: usize, _face: usize| part != PACK && drawn_in_first_person(part, pose.posture);
    // On its feet, the chest's top along a plane through the eye and the
    // top of its front (`over_the_cut_at`); on a seat, where the eye is over
    // the middle of the chest, level under it as ever.
    let kept = (pose.posture == Posture::Standing).then(|| chest_cut(&figure, view)).flatten();
    let cut = |part: usize, x: f32, z: f32| match (part, kept) {
        (TORSO, Some(kept)) => over_the_cut_at(&figure, part, x, z, view, kept).unwrap_or(f32::INFINITY),
        (TORSO, None) if pose.posture == Posture::Standing => f32::INFINITY,
        (TORSO, None) => top,
        _ => f32::INFINITY,
    };
    // White, for `build_actor_mesh_into`'s reason: the skin is drawn as it is.
    append_figure_parts(&figure, pose, [1.0, 1.0, 1.0], keep, cut, vertices, indices);
    append_first_person_feet(&figure, pose, keep, vertices, indices);
}

/// **How far under the eye the front of the chest the eye sees runs up
/// to**, in blocks, on its feet (`raise_the_chest`).
///
/// "Всё ещё видно срез тела": the chest is the figure's, its top 0.31
/// under the eye, and looking down at a field of a hundred and twenty the
/// bottom of the frame looks sixty degrees past the plumb line. The front
/// of the chest is never more than 0.33 behind that line with the head
/// bowed over it (`own_body::CHEST_FRONT_CLEAR` and `own_body::BOWED_HEAD`)
/// and less at sixty degrees down, where the head is not bowed, so its top
/// edge was in the frame: a body ending square across the bottom of the
/// picture with the grass going on past it, its top cut away along a plane
/// through the eye (`chest_cut`). A real chest goes on up to the chin, and
/// the chin is at the edge of a look down. Run up to an eighth of a block
/// under the eye, the top edge of the front is seventy degrees past the
/// plumb line looking straight down from the nearest the chest stands --
/// out of every frame the settings offer, with room for a stride's bob.
const CHEST_UNDER_EYE: f32 = 0.12;

/// **The chest the eye sees, run up to `CHEST_UNDER_EYE` under the view**:
/// stretched from the hips, so the hip line, the legs and where the body
/// stands are as they were, and only the front goes on up under the chin.
///
/// Weighed:
///
/// * *The body stood further from the eye's plumb line*, so the edge falls
///   under the frame: the field decides how far, and a field-dependent
///   setback was the shake on a lip this file has already been rid of
///   (`own_body::SETBACK`); and a wall behind leaves no room.
/// * *A collar box of its own over the chest*: a second top edge to cut and
///   to keep out of the frame, for the same picture.
/// * **The chest's own box taller** (chosen): one front, one top edge, and
///   the cut through the eye (`chest_cut`) still lays its top edge on.
///   Nobody else sees this chest; the shadow is cast by the figure as it is.
fn raise_the_chest(figure: &mut Figure, view: Vec3) {
    let torso = &PARTS[TORSO];
    let (low, high) = (torso.at[1] - torso.size[1] * 0.5, torso.at[1] + torso.size[1] * 0.5);
    let at = |y: f32| figure.place(TORSO, Vec3::new(torso.at[0], y, torso.at[2])).y;
    let (bottom, top) = (at(low), at(high));
    let want = view.y - CHEST_UNDER_EYE;
    if top - bottom > 1e-4 && want > top {
        let k = (want - bottom) / (top - bottom);
        let hips = Vec3::new(0.0, low, 0.0);
        figure.bones[TORSO] = figure.bones[TORSO] * Mat4::from_translation(hips) * Mat4::from_scale(Vec3::new(1.0, k, 1.0)) * Mat4::from_translation(-hips);
    }
}

/// **How far the eye's own foot reaches out in front of its shin**, in
/// model units of the body as drawn (`FIRST_PERSON_DEPTH` thins the rest),
/// and how high the toe stands.
///
/// "Ноги обрезаны прямым торцом": the figure has no foot -- a shin is a
/// box to the ground, which from the side, where everybody else sees it, is
/// a leg in a boot. From the eye it is end on, and the end of a leg looked
/// down at is the bottom edge of its front: two columns stopping square,
/// with nothing to say the ground stops them. Two units -- a foot of four
/// and a half with the shin's own depth, about a shoe -- puts the top of a
/// toe under the look, lit from the sky the way the ground round it is,
/// some thirty pixels of a 720-line frame at ninety degrees past the end of
/// each leg, looking straight down: a boot, standing. Shorter, the toe was a sliver the eye did not read as
/// anything (`TOE`, a leather boot's, is a sixteenth); longer, the feet
/// were flippers.
///
/// **The eye's body only.** The figure's box legs are what the owner drew
/// for everybody, and from the side they read as legs in boots; a foot of
/// its own would be a new figure to keep in step with the skins, for a
/// difference that only shows from inside.
const FOOT_AHEAD: f32 = 2.0;
const FOOT_HIGH: f32 = 1.5;

/// **The toes shod as the shin is at the sole**, in its picture: a box a
/// hair wider than the shin, so a boot's own toe (`TOE`, `SABATON`), whose
/// sides are the shin's, is inside it rather than in the same plane.
const FOOT_WIDER: f32 = 0.1;

/// A foot in front of each shin of the eye's own `figure` (`FOOT_AHEAD`),
/// in the picture of the bottom of that shin -- the boots, or the skin --
/// its top face wearing the shoe's front, since a shin's top is the inside
/// of a trouser leg. On its feet only: a seat's boots hang in stirrups or
/// under a stool, and a body lying along the look has its toes pointing at
/// the sky beside the eye.
///
/// **Flat on the ground, not turned with the shin**: hung from the bottom
/// of the shin's front and laid along the body's own facing, as an ankle
/// keeps a foot. Turned with the shin, a knee bent at a dig tipped the toe
/// a tenth of a block into the ground; and it reaches back into the shin
/// to its middle, so a shin leaning either way never opens a gap behind it.
fn append_first_person_feet(
    figure: &Figure,
    pose: &Pose,
    keep: impl Fn(usize, usize) -> bool,
    vertices: &mut Vec<ActorVertex>,
    indices: &mut Vec<u32>,
) {
    if pose.posture != Posture::Standing {
        return;
    }
    let skin = skin_layer(pose.skin);
    // The body as `thin_the_body` draws it.
    let thin = Vec3::new(first_person_width(), 1.0, FIRST_PERSON_DEPTH);
    for part in [SHIN_RIGHT, SHIN_LEFT] {
        let p = &PARTS[part];
        let (x0, x1) = (p.at[0] - p.size[0] * 0.5 - FOOT_WIDER, p.at[0] + p.size[0] * 0.5 + FOOT_WIDER);
        let low = p.at[1] - p.size[1] * 0.5;
        let front = p.at[2] - p.size[2] * 0.5;
        let high = low + FOOT_HIGH;
        let ankle = Vec3::new(p.at[0], low, front);
        let at = figure.place(part, ankle);
        // The shin's band at the sole, and its cover: a boot, or the skin.
        let cover = bands(part, &pose.outfit).into_iter().find(|&(a, b, _)| a <= low + 1e-3 && b > low).and_then(|(_, _, cover)| cover);
        let (layer, colour) = match cover {
            Some(block) => (GARMENT_LAYER, garment_colour(block, [1.0, 1.0, 1.0])),
            None => (skin, [1.0, 1.0, 1.0]),
        };
        let limb_top = limb_top(p);
        let band = ((limb_top - high) / p.limb[1], (limb_top - low) / p.limb[1]);
        push_box(
            |unit| at + figure.root.transform_vector3((unit - ankle) * thin),
            [x0, low, front - FOOT_AHEAD / FIRST_PERSON_DEPTH],
            [x1, high, p.at[2]],
            |face| band_net(p.sheet, p.limb, if face == 0 { 5 } else { face }, band),
            |face| keep(part, face),
            layer,
            colour,
            vertices,
            indices,
        );
    }
}

/// **How far in front of the top edge of the chest's front the eye is**,
/// across the ground along the way the body faces, in blocks, for a body
/// stood from `feet` under `eye` as `append_first_person` draws it: what
/// `own_body::CHEST_FRONT_CLEAR` keeps up, so the cut across the top of the
/// chest stays out of sight (`chest_cut`). Nothing for a body with no chest
/// drawn.
pub fn first_person_chest_front(pose: &Pose, rig: &Rig, feet: Vec3, eye: Vec3, look_yaw: f32, pitch: f32) -> f32 {
    if !drawn_in_first_person(TORSO, pose.posture) {
        return f32::INFINITY;
    }
    let mut figure = Figure::new(pose, rig, first_person_feet(pose, rig, feet, eye, look_yaw, pitch));
    thin_the_body(&mut figure);
    let torso = &PARTS[TORSO];
    let ahead = Vec3::new(pose.yaw.cos(), 0.0, pose.yaw.sin());
    let high = torso.at[1] + torso.size[1] * 0.5;
    [-0.5f32, 0.5]
        .iter()
        .map(|side| figure.place(TORSO, Vec3::new(torso.at[0] + side * torso.size[0], high, torso.at[2] - torso.size[2] * 0.5)))
        .map(|corner| (eye - corner).dot(ahead))
        .fold(f32::INFINITY, f32::min)
}

/// **The box the first-person body stands in**, every corner of every part
/// `append_first_person` draws, posed and placed as it draws them: what the
/// room for it off the collider is asked about (`own_body::OwnBody`).
///
/// The parts' own corners and not the collider's square: the boots are
/// held in a circle and the chest in the square, but a thigh turned across
/// a diagonal stood a few thousandths past both -- into a wall the
/// collider was touching.
pub fn first_person_bounds(pose: &Pose, rig: &Rig, feet: Vec3, eye: Vec3, look_yaw: f32, pitch: f32) -> (Vec3, Vec3) {
    let mut figure = Figure::new(pose, rig, first_person_feet(pose, rig, feet, eye, look_yaw, pitch));
    thin_the_body(&mut figure);
    let mut bounds = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    for (index, part) in PARTS.iter().enumerate().filter(|&(index, _)| drawn_in_first_person(index, pose.posture)) {
        for corner in 0..8 {
            let pick = |axis: usize| part.at[axis] + if corner & (1 << axis) == 0 { -0.5 } else { 0.5 } * part.size[axis];
            let at = figure.place(index, Vec3::new(pick(0), pick(1), pick(2)));
            bounds = (bounds.0.min(at), bounds.1.max(at));
        }
    }
    bounds
}

/// **The square the first-person body's soles stand on**: the bottom
/// corners of its shins, posed and placed as `first_person_bounds` places
/// them -- what has to have a floor under it when the body is stood off
/// the collider (`own_body::OwnBody::setback_room`).
///
/// The whole body's box was asked for a floor, chest and all, and up a lip
/// the chest's back over the step below it found none: the body could not
/// stand back, and the top of the chest stayed in the bottom of the frame
/// at every field. A chest over a drop is a chest in the air, which is
/// where a chest is; boots over a drop are not.
pub fn first_person_footprint(pose: &Pose, rig: &Rig, feet: Vec3, eye: Vec3, look_yaw: f32, pitch: f32) -> (Vec3, Vec3) {
    let mut figure = Figure::new(pose, rig, first_person_feet(pose, rig, feet, eye, look_yaw, pitch));
    thin_the_body(&mut figure);
    let mut bounds = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    for index in [SHIN_RIGHT, SHIN_LEFT] {
        let part = &PARTS[index];
        for corner in 0..4 {
            let pick = |axis: usize, bit: usize| part.at[axis] + if corner & bit == 0 { -0.5 } else { 0.5 } * part.size[axis];
            let at = figure.place(index, Vec3::new(pick(0, 1), part.at[1] - part.size[1] * 0.5, pick(2, 2)));
            bounds = (bounds.0.min(at), bounds.1.max(at));
        }
    }
    bounds
}

/// **How deep the body the eye sees is**, as a share of the figure's: the
/// chest, the hips and the legs alike, about the figure's middle.
///
/// "Глядя вниз, вижу плоскую плиту": the eye is a sixth of a block in front
/// of the chest's middle and a third of a block over its top, so a look
/// straight down had the whole top of a chest four units deep across the
/// bottom half of the frame -- a lid -- and the chest's front face stood a
/// fiftieth of a block behind the eye's plumb line, seen edge on. Moving the
/// eye forward of it is not to be had: the body is already as far back as
/// keeps the boots and the chest over the collider (`first_person_feet`).
/// Thinner, the lid is a band of shoulders between the arms and the front of
/// the chest is a twelfth of a block behind the plumb line, where a look down
/// sees it.
///
/// **The whole body, not the chest alone.** The chest alone, thinned about
/// its front, left the thighs as deep as they were under a chest half their
/// depth: from above, the legs stood out of the body at the hips ("ноги
/// выходят из тела"). Nobody sees the depth of their own body from inside
/// it, and the sun's shadow and everybody else are drawn from the whole
/// figure. The arms are not thinned: they reach forward, and their depth is
/// their length.
const FIRST_PERSON_DEPTH: f32 = 0.6;

/// **How wide the body the eye sees is**, as a share of the figure's: the
/// outsides of the two boots as far apart as the collider is wide, less a
/// hundredth of a block a side.
///
/// "Ноги меньше коллизии игрока": the figure's legs are six and a half
/// units across the outsides, 0.41 of a block, and the collider the player
/// stands with is 0.6. Looking down at a ledge, the boots stood a tenth of
/// a block in from where the player was in fact held up -- a foot that
/// seemed to be over the drop was on the edge, and a gap the boots seemed
/// to fit was one the collider did not. Widened, the boots are where the
/// collider's sides are. The chest goes with them: the tops of the thighs
/// are held inside its width (`pin_the_hips`), so legs widened alone were
/// pinched together at the hips. Not taller: the soles are on the floor
/// and the hips where they were, so nothing about where the body stands
/// changes but its breadth.
pub(crate) fn first_person_width() -> f32 {
    let shin = &PARTS[SHIN_RIGHT];
    let outside = (shin.at[0].abs() + shin.size[0] * 0.5) * SCALE;
    (primitive_shared::geometry::PLAYER_HALF_WIDTH - 0.01) / outside
}

/// The torso and the legs of `figure` made `FIRST_PERSON_DEPTH` as deep and
/// `first_person_width` as wide, in the figure's own frame, about its middle.
///
/// **Thinned, never leaned.** "Когда смотрю вниз ноги и тело изгибаются":
/// the legs were sheared forward from the hip line under a look down, so
/// the boots stood out ahead of the eye where the look could find them --
/// and a chest upright over legs slanting forward from it is a body bent at
/// the hips, the bend growing and going as the look went down. The body the
/// eye sees stands as a standing body stands, chest and legs on one plumb
/// line; what brings the legs into a look down is where the body stands
/// under the eye and the head bowed over it (`own_body::bowed_head`), never
/// their shape.
fn thin_the_body(figure: &mut Figure) {
    let thin = Mat4::from_scale(Vec3::new(first_person_width(), 1.0, FIRST_PERSON_DEPTH));
    for part in [TORSO, LEG_RIGHT, SHIN_RIGHT, LEG_LEFT, SHIN_LEFT] {
        figure.bones[part] = thin * figure.bones[part];
    }
    let chest = figure.bones[TORSO];
    pin_the_hips(figure, chest);
}

/// **The plane the top of the chest the eye sees is cut along**: through
/// `view` and the top edge of the chest's front, as the normal pointing to
/// the side kept -- or nothing for an eye not in front of that edge, where
/// no plane through the eye keeps the whole front.
fn chest_cut(figure: &Figure, view: Vec3) -> Option<Vec3> {
    let torso = &PARTS[TORSO];
    let (half_x, half_z) = (torso.size[0] * 0.5, torso.size[2] * 0.5);
    let high = torso.at[1] + torso.size[1] * 0.5;
    // The figure faces -z: the front is the low z.
    let corner = |x: f32, y: f32, z: f32| figure.place(TORSO, Vec3::new(torso.at[0] + x, y, torso.at[2] + z));
    let (left, right) = (corner(-half_x, high, -half_z), corner(half_x, high, -half_z));
    let (under, behind) = (corner(0.0, torso.at[1] - torso.size[1] * 0.5, -half_z), corner(0.0, high, half_z));
    let normal = (left - view).cross(right - view);
    // Kept: the bottom of the chest's front, under the edge the plane goes
    // through.
    let kept = if normal.dot(under - view) < 0.0 { -normal } else { normal };
    // An eye over or behind the front sees down onto the top whatever is
    // cut: no plane through it keeps the front and hides the top.
    let ahead = (left + right) * 0.5 - behind;
    let in_front = (view - (left + right) * 0.5).dot(Vec3::new(ahead.x, 0.0, ahead.z)) > 0.0;
    (in_front && kept.y < 0.0 && kept.length_squared() > 1e-12).then_some(kept)
}

/// **Where the upright edge at `x`, `z` of `part` goes over the plane
/// through `view` whose normal `kept` points to the side kept**, in units
/// up the part at rest -- or nothing if it is the edge's bottom and not its
/// top that is over it.
///
/// **The top of the chest the eye sees is cut along a plane through the
/// eye and the top of the chest's front** (`chest_cut`), and so is never
/// seen, whatever the look and whatever the field.
/// "На большом fov плавные переходы дают тряску тела ног": the chest's top
/// was a lid cut level under the eye, and a frame whose bottom edge looks
/// back past the plumb line saw it -- so the whole body was stood back off
/// the collider until the lid was under the frame, by an amount that grew
/// with the field: none at seventy, a fifth of a block at a hundred and
/// twenty, and every change of height under the feet changed it again, at
/// once. Up a lip the body slid a tenth of a block under the eye in nine
/// frames at the widest field and half that at seventy; turned on the spot
/// beside one, the room for that setback came and went with the look, and
/// the lid with it ("если крутиться возле переходов плавных видно срез").
/// A face in a plane through the eye is seen edge on from the eye, which
/// is the one place it is ever seen from: there is nothing to keep out of
/// the frame, and where the body stands no longer asks how wide the frame
/// is.
///
/// Weighed:
///
/// * *The lid kept out of the frame by standing the body back* (what this
///   replaced): the body moved with the field, the look and the ground, and
///   where a wall or a lip left no room for it the lid came back.
/// * *The chest cut along the bottom edge of the frame*: as unseen, for a
///   look straight ahead of the body -- but a look turned on a body that
///   stands still (`first_person_feet`) sees the chest past the side of
///   the frame's bottom, where a level cut is a lid again.
/// * *A plane through the eye at a fixed slope*: where the slope passed
///   over the top of the chest's front, the chest's own top was kept there,
///   a lid again.
/// * **The plane through the eye and the top edge of the chest's front**
///   (chosen): the chest keeps all of its front, the top falls away from
///   that edge behind it, unseen from the eye at every look; and it is
///   fixed to the body, so turning the head does not move it either.
///
/// Through the eye the picture is drawn from (`view`), bob and all: through
/// the eye the body was placed by, a bob of a few hundredths lifted the
/// view over the plane and the cut showed as a sliver along the chest.
fn over_the_cut_at(figure: &Figure, part: usize, x: f32, z: f32, view: Vec3, kept: Vec3) -> Option<f32> {
    let p = &PARTS[part];
    let (low, high) = (p.at[1] - p.size[1] * 0.5, p.at[1] + p.size[1] * 0.5);
    let side = |y: f32| kept.dot(figure.place(part, Vec3::new(x, y, z)) - view);
    let (bottom, top) = (side(low), side(high));
    // A placed edge is a straight line, so how far it is to the kept side of
    // the plane goes along it linearly.
    (top < bottom).then(|| low + (high - low) * bottom / (bottom - top))
}

/// **The tops of the eye's own thighs stay on the hips, under the chest**,
/// whatever the stride does to the rest of them: `hips` is the chest's own
/// bone, whose bottom the hip line is, so a chest twisted on the hips takes
/// the thighs' tops round with it.
///
/// "Увидеть срез своих ног можно, бегая и прыгая": a thigh turns about the
/// middle of its top, so a leg swung back by a stride dropped the front of
/// its top under the chest's bottom by half its depth times the sine of the
/// swing -- and the eye, in front of the belly and over it, looked down
/// under the belly into the leg's top face, a flat cut across a leg. Out
/// past the chest's sides by a quarter unit it was a sliver of the same cut
/// from above at every step. Held on the hip line and inside the chest's
/// width, the top of a thigh is always the chest's bottom, and the swing is
/// a lean of the leg from it: every face is still flat (the hip line and the
/// knee are both straight across the leg), the knee and everything under it
/// are the bone's as before, and nobody outside sees the difference, because
/// nobody outside is drawn this way.
fn pin_the_hips(figure: &mut Figure, hips: Mat4) {
    figure.hips = Some(hips);
}

/// **The arms of the player's own body, and what is in the right hand**
/// ("добавь руки и положи в них предмет").
///
/// The held thing floated in the corner of the frame, drawn in a space of its
/// own with nothing holding it, and a look down found a chest with no
/// shoulders. Now the figure's own arms, sleeves and all, run from its
/// shoulders to fists `fists` puts them at -- in the caller's space, the
/// render origin's -- and what is held is drawn *in the right fist* the way
/// another player's is (`append_held_on`): the haft through the fist, the
/// block on the palm. A blow moves the fist and the tool goes with it,
/// because it is in it. `None` for a fist is an arm left to hang.
///
/// **Each arm the eye sees is one straight box** ("руки смятые"), the
/// figure's whole arm -- upper arm and forearm, shoulder to fist, in the
/// arm's own section -- turned about the shoulder to point at its fist, as
/// a first-person arm is in the game the owner held up as the picture. What
/// it replaced bent at the elbow to reach a fist at any distance and
/// rounded both joints with turned cubes; seen from the eye, the upper arm,
/// the caps, the forearm and the fist were four boxes at four angles, a
/// crumpled heap with bright wedges where the cubes stood out of each
/// other. A straight arm needs no joint, so there is none to show; and its
/// fist is a fixed reach off the shoulder (`arm_reach`), which the view
/// model stands its shoulders by (`own_body::view_shoulder`).
///
/// Rejected, each tried and photographed (`first_person_body_repro`):
///
/// * *The arms reaching for the old view model* -- the tool kept where
///   `logic::hand` draws it, in its own projection, and the fists put on the
///   line of sight to its grip. The tool stayed a picture in the corner and
///   the arms were boxes beside it; a hand never closed on anything.
/// * *The arm drawn in the hand's view space*, as a box beside the tool. That
///   space is drawn through the block atlas, where a player's skin is not: a
///   flat-coloured box, which is what `logic::hand` threw out three times.
/// * *The jointed arm with its elbow bent* (above): every other player's arm
///   still is, and must be -- a walk and a blow are read off the elbow from
///   outside. From inside nothing reads it; it only crumples.
///
/// `append_straight_arms` draws the arms of a figure posed by this, and
/// nothing else of it.
#[allow(clippy::too_many_arguments)]
pub(crate) fn first_person_arm_figure(
    pose: &Pose,
    rig: &Rig,
    feet: Vec3,
    eye: Vec3,
    look_yaw: f32,
    pitch: f32,
    fists: [Option<Vec3>; 2],
) -> Option<Figure> {
    if !drawn_in_first_person(TORSO, pose.posture) {
        return None;
    }
    let placed = first_person_feet(pose, rig, feet, eye, look_yaw, pitch);
    let mut figure = Figure::new(pose, rig, placed);
    let torso = figure.bones[TORSO];
    let to_model = (figure.root * torso).inverse();
    for side in [Side::Right, Side::Left] {
        let (upper, fore) = match side {
            Side::Right => (ARM_RIGHT, FOREARM_RIGHT),
            Side::Left => (ARM_LEFT, FOREARM_LEFT),
        };
        let pivot = shoulder(side);
        let turn = match fists[side.index()] {
            // Hanging, the arm runs straight down from the shoulder through
            // the fist: the shortest turn that lays that line on the fist's,
            // then **rolled about the arm until the knuckles face up**. The
            // shortest turn alone leaves whatever roll the reach happens to
            // give, and an arm reaching in from a bottom corner had its
            // knuckles -- and the haft standing out of them -- leaning in
            // across the frame at forty-five degrees.
            Some(fist) => {
                let along = (fist_local(side) - pivot).normalize();
                arm_turn(along, (to_model.transform_point3(fist) - pivot).try_normalize().unwrap_or(along))
            }
            None => Quat::from_rotation_x(ARM_HANG),
        };
        // **One bone for both halves**: the forearm rides the upper arm
        // unbent, so what is held in its fist is at the one box's end.
        let bone = torso * about(pivot, turn);
        figure.bones[upper] = bone;
        figure.bones[fore] = bone;
    }
    Some(figure)
}

/// **The turn that lays an arm's line `along` (in the chest's frame, from
/// the shoulder) on `aim`**, rolled about it until the knuckles face up
/// (`first_person_arm_figure`).
fn arm_turn(along: Vec3, aim: Vec3) -> Quat {
    let reach = Quat::from_rotation_arc(along, aim);
    let knuckles = reach * Vec3::NEG_Z;
    match (Vec3::Y - aim * aim.y).try_normalize() {
        Some(up) => {
            let roll = knuckles.cross(up).dot(aim).atan2(knuckles.dot(up));
            Quat::from_axis_angle(aim, roll) * reach
        }
        None => reach,
    }
}

/// **An arm of `figure` drawn out or drawn in along itself until its fist
/// is at `fist`**, in the caller's space, and turned to it from its
/// shoulder as `first_person_arm_figure` turns it.
///
/// For the eye's arm reaching from where the body's own shoulder is
/// (`first_person_body_shoulders`) rather than from where the view model
/// stands it (`own_body::view_shoulder`): the view model's fist is put
/// where the work is seen, not a straight arm's reach from that shoulder,
/// and an arm left at its own length either stopped short of the tool or
/// ran through it. Lengthened along the box's own long axis, so its
/// section stays square, and the section scaled by `section`.
pub(crate) fn reach_arm_to(figure: &mut Figure, side: Side, fist: Vec3, section: f32) {
    let (upper, fore) = match side {
        Side::Right => (ARM_RIGHT, FOREARM_RIGHT),
        Side::Left => (ARM_LEFT, FOREARM_LEFT),
    };
    let torso = figure.bones[TORSO];
    let to_model = (figure.root * torso).inverse();
    let pivot = shoulder(side);
    let local = fist_local(side) - pivot;
    let wanted = to_model.transform_point3(fist) - pivot;
    let across = local.x * local.x + local.z * local.z;
    // Never folded to nothing nor drawn out past three times: a fist that
    // far off its shoulder is a frame in which something else is wrong.
    let k = ((wanted.length_squared() - across).max(0.0).sqrt() / local.y.abs().max(1e-4)).clamp(0.3, 3.0);
    let stretched = Vec3::new(local.x, local.y * k, local.z);
    let along = stretched.normalize();
    let turn = arm_turn(along, wanted.try_normalize().unwrap_or(along));
    let bone = torso * about(pivot, turn) * Mat4::from_translation(pivot) * Mat4::from_scale(Vec3::new(section, k, section)) * Mat4::from_translation(-pivot);
    figure.bones[upper] = bone;
    figure.bones[fore] = bone;
}

/// **Where the shoulders of the body the eye sees are**, right then left,
/// in the caller's space: the figure `append_first_person` draws, thinned
/// as it draws it, so an arm reaching from here comes out of the side of
/// the chest the eye sees beside it. Not run up under the eye
/// (`raise_the_chest`): that is the chest's front kept in a look down, and
/// a shoulder taken up with it put the arm a tenth of a block from the eye,
/// filling the frame. And `BODY_SHOULDER_DROP` under the joint.
pub(crate) fn first_person_body_shoulders(pose: &Pose, rig: &Rig, feet: Vec3, eye: Vec3, look_yaw: f32, pitch: f32) -> [Vec3; 2] {
    let placed = first_person_feet(pose, rig, feet, eye, look_yaw, pitch);
    let mut figure = Figure::new(pose, rig, placed);
    thin_the_body(&mut figure);
    [Side::Right, Side::Left].map(|side| figure.place(TORSO, shoulder(side) - Vec3::Y * BODY_SHOULDER_DROP))
}

/// **How far under the shoulder joint the eye's arm is hung from, under a
/// free look**, in model units. The arms are drawn over everything
/// (`renderer::HAND_DEPTH_SLICE`), so nothing of the chest hides where an
/// arm ends; and the top of the chest the eye sees is cut away along a
/// plane through the eye (`chest_cut`), which from a head turned to the
/// side passes under the joint. Hung from the joint itself, the arm's end
/// stood square in the air over the cut ("рвётся"); three units down it
/// ends on the chest's side, under that plane, where it reads as the arm
/// coming out of the body.
const BODY_SHOULDER_DROP: f32 = 3.0;

/// **How thick the arms the eye sees are**, as a share of the figure's
/// arm's section: "немного уменьши руки". Seen from inside, an arm a
/// tenth of a block from the eye fills the corner of the frame however its
/// figure is drawn from outside; thinned about its own middle, the fist and
/// what it holds stay where they are and the arm is a fifth less of the
/// picture. Its length is not touched: the shoulder end has to stay off
/// the frame (`the_arms_come_into_the_frame_whole_from_off_its_edges`).
pub(crate) const EYE_ARM_THIN: f32 = 0.82;

/// **The first-person arms as one box each** (see `first_person_arm_figure`),
/// `shown` right then left. The box is the upper arm's section from the
/// shoulder's top to the fist's end, cut lengthways into the bands the
/// garments cover -- the sleeve where one is worn, the skin under it --
/// which share every side plane, so a band's edge is a line across a face
/// and never a step. Only the top of the topmost band and the end of the
/// bottommost are drawn: a cap between two bands is inside the box.
pub(crate) fn append_straight_arms(figure: &Figure, pose: &Pose, shown: [bool; 2], vertices: &mut Vec<ActorVertex>, indices: &mut Vec<u32>) {
    let skin = skin_layer(pose.skin);
    for (side, upper, fore) in [(0, ARM_RIGHT, FOREARM_RIGHT), (1, ARM_LEFT, FOREARM_LEFT)] {
        if !shown[side] {
            continue;
        }
        let section = &PARTS[upper];
        let half = |axis: usize| section.size[axis] * 0.5 * EYE_ARM_THIN;
        let (x0, x1) = (section.at[0] - half(0), section.at[0] + half(0));
        let (z0, z1) = (section.at[2] - half(2), section.at[2] + half(2));
        let mut cut: Vec<(usize, f32, f32, Option<BlockId>)> = Vec::new();
        for part in [upper, fore] {
            cut.extend(bands(part, &pose.outfit).into_iter().map(|(low, high, cover)| (part, low, high, cover)));
        }
        let top = cut.iter().map(|b| b.2).fold(f32::MIN, f32::max);
        let end = cut.iter().map(|b| b.1).fold(f32::MAX, f32::min);
        for (part, low, high, cover) in cut {
            let p = &PARTS[part];
            let limb_top = limb_top(p);
            let band = ((limb_top - high) / p.limb[1], (limb_top - low) / p.limb[1]);
            let (layer, colour) = match cover {
                Some(block) => (GARMENT_LAYER, garment_colour(block, [1.0; 3])),
                None => (skin, [1.0; 3]),
            };
            push_box(
                |unit| figure.place(upper, unit),
                [x0, low, z0],
                [x1, high, z1],
                |face| band_net(p.sheet, p.limb, face, band),
                |face| match face {
                    0 => high >= top,
                    1 => low <= end,
                    _ => true,
                },
                layer,
                colour,
                vertices,
                indices,
            );
        }
    }
}

/// Where the first-person arms' figure's shoulders are, right then left,
/// in the caller's space, for a figure stood at `feet` under `eye` looking
/// level: what each view-model arm is stood from
/// (`OwnBody::build_hands_into`).
pub(crate) fn first_person_shoulders(pose: &Pose, rig: &Rig, feet: Vec3, eye: Vec3, look_yaw: f32) -> [Vec3; 2] {
    let figure = Figure::new(pose, rig, first_person_feet(pose, rig, feet, eye, look_yaw, 0.0));
    [Side::Right, Side::Left].map(|side| figure.place(TORSO, shoulder(side)))
}

/// How far a straight arm reaches, shoulder to the middle of the fist, in
/// blocks: what a view-model arm is stood back from its fist by
/// (`own_body::view_shoulder`). Straight through, not round the elbow: the
/// eye's arm is unbent (`first_person_arm_figure`), and the elbow sits on
/// the back of the arm, off the line.
pub(crate) fn arm_reach(side: Side) -> f32 {
    (fist_local(side) - shoulder(side)).length() * SCALE
}

/// How far past the shoulder the top of an arm's box stands, in blocks:
/// the end of the box the eye's arm must keep off the frame.
#[cfg(test)]
pub(crate) fn arm_overhang(side: Side) -> f32 {
    let part = &PARTS[if side == Side::Right { ARM_RIGHT } else { ARM_LEFT }];
    (part.at[1] + part.size[1] * 0.5 - shoulder(side).y) * SCALE
}

/// Where a figure's fist is, in the figure's space.
pub(crate) fn fist_of(figure: &Figure, side: Side) -> Vec3 {
    figure.place(if side == Side::Right { FOREARM_RIGHT } else { FOREARM_LEFT }, fist_local(side))
}

/// **A drawn bow as its own archer sees it**, in a pose of its own: the stave
/// upright with `up`, its belly along `ahead`, the grip at `grip`; the string
/// drawn back `draw` of a full draw -- the nock `full_draw` blocks behind the
/// grip -- in two lengths from the nocks to the arrow's tail; the arrow from
/// the nock over `rest`, its point past the bow hand.
///
/// Not `append_drawn_bow`: that is the bow between two fists of a body seen
/// from outside, sized against it and laid along the line from one fist to
/// the other. From the eye the drawing fist is beside the cheek, a third of a
/// block off, and every bow laid that way was a stave edge on, taller than
/// the frame, with the forearm over it. This is the picture a player expects
/// of their own drawn bow -- upright left of the crosshair at its height,
/// the arrow running to it -- with the body's left fist on the grip.
///
/// Returns where the string's middle is drawn back to, for the drawing fist
/// to be put there (`own_body::OwnBody::build_hands_into`): an arrow whose
/// tail is not in the hand drawing it was a stick floating by the cheek.
#[allow(clippy::too_many_arguments)]
pub(crate) fn append_bow_at_the_eye(
    block: BlockId,
    arrow: Option<BlockId>,
    grip: Vec3,
    ahead: Vec3,
    up: Vec3,
    rest: Vec3,
    height: f32,
    draw: f32,
    full_draw: f32,
    origin: Vec3,
    layers: &FaceLayers,
    light: &primitive_shared::lighting::LightMap,
    textures: &crate::engine::texture::TextureManager,
    item_vertices: &mut Vec<ItemVertex>,
    item_indices: &mut Vec<u32>,
) -> Option<Vec3> {
    let parts = textures.bow_parts(block)?;
    let (frame, span) = bow_at_the_eye_frame(parts, grip, ahead, up, height);
    let lit = crate::logic::entities::sampled_light(origin.as_dvec3() + grip.as_dvec3(), light);
    let layer = layers.layer_for_item(block).unwrap_or_else(|| layers.layer_for_face(block, 0));
    // **Drawn back to where the caller says**, `full_draw` blocks behind the
    // grip at a full draw, whatever size the picture is drawn at: a share of
    // the body's full draw put the nock wherever that share of the
    // picture's size happened to land -- past the cheek, or a hand's width
    // off the stave.
    let full_pull = eye_bow_full_pull(parts, span, height, full_draw);
    let pull = draw * full_pull;
    parts.append_drawn_cord(frame, pull, layer, None, lit.0, lit.1, EYE_CORD, item_vertices, item_indices);
    // Where the string's middle is drawn back to: the drawing fist's place,
    // the arrow's tail in its fingers.
    let nock = frame.transform_point3(parts.nock_point(pull));
    // **The arrow from the nock over `rest`**, beside the stave on the bow
    // hand, not in the stave's own plane: the plane runs from the nock
    // through the grip (`own_body::BOW_NOCK`), and the knuckles the shaft
    // rests on are over it, not in it. As long as a full draw and a little
    // past the hand; flat to the view's upright, so from the eye it is a
    // shaft and fletching, not an edge.
    if let Some((model, arrow)) = arrow.and_then(|arrow| Some((textures.item_model(arrow)?, arrow))) {
        let arrow_layer = layers.layer_for_item(arrow).unwrap_or_else(|| layers.layer_for_face(arrow, 0));
        let along = (rest - nock).try_normalize().unwrap_or(ahead);
        let length = (rest - frame.transform_point3(parts.nock_point(full_pull))).length() + EYE_ARROW_PAST;
        let (low, high) = model.drawn_box();
        let drawn = Vec3::new(high[0] - low[0], high[1] - low[1], 0.0);
        let drawn_length = drawn.length().max(1e-3);
        let d = drawn / drawn_length;
        let flat = (up - along * along.dot(up)).try_normalize().unwrap_or(Vec3::Y);
        let turn = Mat3::from_cols(along, flat.cross(along), flat) * Mat3::from_cols(d, Vec3::Z.cross(d), Vec3::Z).transpose();
        let transform = Mat4::from_translation(nock)
            * Mat4::from_mat3(turn)
            * Mat4::from_scale(Vec3::splat(length / drawn_length))
            * Mat4::from_translation(-Vec3::new(low[0], low[1], 0.0));
        model.append_transformed(item_vertices, item_indices, transform, arrow_layer, lit.0, lit.1);
    }
    Some(nock)
}

/// How far along the picture a full draw pulls the string's middle, for a
/// picture `span` from nock to nock drawn `height` tall, so that it ends
/// `full_draw` blocks behind the grip.
pub(crate) fn eye_bow_full_pull(parts: &crate::engine::item_model::BowParts, span: f32, height: f32, full_draw: f32) -> f32 {
    (full_draw * span / height - parts.belly).max(0.0)
}

/// How far past the bow hand the eye's own arrow's point stands at a full
/// draw, in blocks: the head just past the stave, as a real one is at full
/// draw.
pub(crate) const EYE_ARROW_PAST: f32 = 0.08;

/// The frame `append_bow_at_the_eye` draws the picture through, and the
/// picture's span from nock to nock: the string's line along `up`, the belly
/// along `ahead`, the grip at `grip`, `height` tall from nock to nock.
pub(crate) fn bow_at_the_eye_frame(
    parts: &crate::engine::item_model::BowParts,
    grip: Vec3,
    ahead: Vec3,
    up: Vec3,
    height: f32,
) -> (Mat4, f32) {
    use crate::engine::item_model::{BOW_BELLY_AXIS, BOW_STRING_AXIS};
    let [sx, sy] = BOW_STRING_AXIS;
    let [bx, by] = BOW_BELLY_AXIS;
    let rotation = Mat3::from_cols(up, ahead, up.cross(ahead))
        * Mat3::from_cols(Vec3::new(sx, sy, 0.0), Vec3::new(bx, by, 0.0), Vec3::Z).transpose();
    let [a, b] = parts.nocks;
    let span = Vec3::new(a[0] - b[0], a[1] - b[1], 0.0).length().max(0.1);
    let picture_grip = parts.string_middle() + Vec3::new(bx, by, 0.0) * parts.belly;
    let frame = Mat4::from_translation(grip)
        * Mat4::from_mat3(rotation)
        * Mat4::from_scale(Vec3::splat(height / span))
        * Mat4::from_translation(-picture_grip);
    (frame, span)
}

/// How thick the eye's own bowstring is, in texels of the picture.
const EYE_CORD: f32 = 0.25;

/// How far forward of hanging a first-person arm with nothing to reach for
/// is, in radians at the shoulder.
const ARM_HANG: f32 = 0.3;

/// **Where the first-person torso is cut**, in model units up from the
/// feet at rest: the highest whole unit at which every corner of it is
/// `TORSO_CLEAR` under the eye -- the whole torso, on the feet; less of the
/// chest on a seat, where the eye is low over it. Cut on the texel grid, so
/// what is left wears its picture as painted, and closed by its own top.
fn first_person_torso_top(figure: &Figure, eye: Vec3) -> f32 {
    let torso = &PARTS[TORSO];
    let (low, high) = (torso.at[1] - torso.size[1] * 0.5, torso.at[1] + torso.size[1] * 0.5);
    let (half_x, half_z) = (torso.size[0] * 0.5, torso.size[2] * 0.5);
    let clears = |y: f32| {
        [(-1.0f32, -1.0f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)].iter().all(|&(sx, sz)| {
            let corner = figure.place(TORSO, Vec3::new(torso.at[0] + sx * half_x, y, torso.at[2] + sz * half_z));
            corner.y <= eye.y - TORSO_CLEAR
        })
    };
    let mut top = high;
    while top > low && !clears(top) {
        top = (top - 1.0).ceil().max(low);
    }
    top
}

/// **How far under the eye the first-person torso's top is kept**, in
/// blocks: a quarter of a block, five near planes. Nearer, the top of the
/// chest is a plate across the bottom of the view however it is painted;
/// on the feet the whole torso is further off than this, and on a seat the
/// chest is cut down to it.
pub const TORSO_CLEAR: f32 = 0.25;

fn pack_size() -> [f32; 3] {
    [pack_max()[0] - pack_min()[0], pack_max()[1] - pack_min()[1], pack_max()[2] - pack_min()[2]]
}

/// **How far the lower half of a limb is drawn inside the upper half's sides**,
/// in model units: a fiftieth of a sixteenth, inside the bite
/// `logic::voxel_grid` forgives.
///
/// A knee and an elbow turn about the axis across the limb, so the two halves'
/// side faces stay in one plane as the joint bends, and the corner of the
/// lower half that folds into the upper one lies in that plane over a
/// triangle -- two faces at one depth, flickering at every bent knee. A hair
/// inside, the lower half's corner is behind the upper half's face and
/// always loses. Straight -- as the figure stands at rest -- the two halves
/// only meet at an edge, which is what `model_overlap` checks.
const JOINT_INSET: f32 = 0.02;

fn joint_inset(part: &Part) -> f32 {
    match part.bone {
        Bone::Fore(_) | Bone::Shin(_) => JOINT_INSET,
        _ => 0.0,
    }
}

/// The top of the whole limb a part is a band of, in units.
fn limb_top(part: &Part) -> f32 {
    part.at[1] + part.size[1] * 0.5 + part.band.0 * part.limb[1]
}

/// What colour a garment is drawn in, over whatever tint the figure already
/// carries.
///
/// **Through `hotbar::icon_tint`, which is the one place this decision is
/// made**: the pack screen, the hotbar and the hand all ask it what a bronze
/// cuirass looks like, and a model that asked separately would be a fourth
/// answer waiting to disagree.
fn garment_colour(block: BlockId, base: [f32; 3]) -> [f32; 3] {
    let material = crate::ui::hotbar::icon_tint(block, [1.0; 4]);
    [base[0] * material[0], base[1] * material[1], base[2] * material[2]]
}

/// Where a rider's right sole is, in blocks from the point the server puts
/// their feet, in the figure's own frame: x to their right, -z ahead.
///
/// **Where the stirrup under a rider was hung from**, to the nearest texel,
/// when the tack was laid in code; the tack is a file now
/// (`assets/models/animals/horse_tack.bbmodel`), and
/// `the_tack_lies_on_the_horse_it_was_laid_on` holds its ridden irons
/// under this. The left is this mirrored.
#[cfg(test)]
pub(crate) fn rider_foot() -> Vec3 {
    let pose = Pose { posture: Posture::Mounted, yaw: -std::f32::consts::FRAC_PI_2, ..Pose::default() };
    let figure = Figure::new(&pose, &rig(&pose), Vec3::ZERO);
    figure.place(SHIN_RIGHT, Vec3::new(PARTS[SHIN_RIGHT].at[0], 0.0, 0.0))
}

/// A torch in somebody's hand, as its model laid on its icon's `transform`
/// (`mesh::HAND_TORCH_FOOT`: the cell's 0..1 is the sprite's -0.5..0.5).
/// False, and nothing drawn, for anything that is not a torch.
pub(crate) fn append_held_torch(
    transform: Mat4,
    block: BlockId,
    layers: &FaceLayers,
    lit: (u8, u8),
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) -> bool {
    if !primitive_shared::types::is_torch(block) {
        return false;
    }
    let mut torch = (Vec::new(), Vec::new());
    if !crate::engine::mesh::carried_model(block, layers, &mut torch.0, &mut torch.1) {
        return false;
    }
    let laid = transform * Mat4::from_translation(Vec3::splat(-0.5));
    crate::engine::mesh::place_carried(&torch.0, &torch.1, laid, lit, vertices, indices);
    true
}

// ---- what is in the other player's hand ----
//
// The first-person hand (`logic::hand`) answers "what am I holding" for the
// person holding it, in view space, at a size chosen against the frame. This
// answers the same question about somebody else, in the world, at a size
// chosen against a body -- so the two share the fact (`Outfit::holding`) and
// the picture (`engine::item_model`) and nothing else.
//
// A hand holds four kinds of thing, each placed by the part of it that is
// *in* the hand: a haft gripped near the butt, the head leading; a spear
// gripped behind its middle and levelled as it is driven; something small in
// front of the knuckles; a block held out in front of the fist. Every one is
// built in the fist's own frame -- the forearm's turn and the wrist's -- so
// nothing held can be anywhere the hand is not.

// Where in the forearm the fist is, in model units above the bottom of it
// (the locator `fist right` in `player.bbmodel`): on its centre line, because a haft goes
// *through* the fist round it.

/// How long a haft is drawn, butt to head, in blocks, and where along it the
/// fist closes: a forearm and a hand again, gripped near the end.
const HAFT_GRIP: f32 = 0.18;
const HAFT_LENGTH: f32 = 0.72;

/// **How a rod is held**: by the very end of its butt, far longer than a
/// tool, and square to the forearm -- which is carried forward and up, so the
/// rod stands out over the water at about forty degrees and its line hangs
/// from a tip over the fisher's head.
const ROD_RISE: f32 = 0.0;
const ROD_GRIP: f32 = 0.06;
const ROD_LENGTH: f32 = 1.6;

/// A spear's length in blocks, where along it from the butt the fist is, and
/// how it is carried and driven, in radians above level: towards the butt,
/// because the fist is out at arm's length when the point is.
const SPEAR_LENGTH: f32 = 1.7;
const SPEAR_GRIP: f32 = 0.3;
const SPEAR_CARRY: f32 = 1.0;
const SPEAR_LEVEL: f32 = 0.08;

/// Something held in the palm: a hand's width across, at the fingers' end of
/// the fist and in front of the knuckles.
const PALM_ACROSS: f32 = 0.24;
// ...and where, in the fist's frame: the locator `palm right` in `player.bbmodel`.

/// A block in the hand, in blocks across, and where its middle is in the
/// fist's frame, in model units: held out in front, smaller than a sprite
/// because a cube has bulk where a plate has none.
const HELD_BLOCK: f32 = 0.35;
// ...and where: the locator `held block right` in `player.bbmodel`.

/// How a thing in the hand is gripped. See the note at the head of this
/// section.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grip {
    Haft,
    /// A fishing rod: a haft held by its end and far longer (`ROD_RISE`).
    Rod,
    Spear,
    Palm,
    Block,
}

impl Grip {
    /// **The table decides, not the picture**: `durability` is `Some` for
    /// exactly the things that are swung. A torch and a stick are hafts too;
    /// a garment is worn out rather than swung, and goes in the palm.
    pub fn of(block: BlockId, has_sprite: bool) -> Grip {
        use primitive_shared::types as t;
        // A torch has a model and is still a haft: its model is laid out on
        // its icon, and held the way the icon is (`append_held_rigged`).
        if !has_sprite || (crate::engine::mesh::has_carried_model(block) && !t::is_torch(block)) {
            Grip::Block
        } else if t::is_weapon(block) {
            Grip::Spear
        } else if t::block_kind(block) == t::BLOCK_FISHING_ROD {
            Grip::Rod
        } else if t::is_torch(block)
            || t::block_kind(block) == t::BLOCK_STICK
            || (primitive_shared::blocks::definition(block).durability.is_some()
                && !primitive_shared::equipment::is_wearable(block))
        {
            Grip::Haft
        } else {
            Grip::Palm
        }
    }
}

/// The fist of a side, in model units of the figure at rest.
fn fist_local(side: Side) -> Vec3 {
    let arm = &PARTS[if side == Side::Right { FOREARM_RIGHT } else { FOREARM_LEFT }];
    Vec3::new(arm.at[0], arm.at[1] - arm.size[1] * 0.5 + figure_file().fist, arm.at[2])
}

/// Where the right hand is, in whatever space `feet` was given in.
#[cfg(test)]
pub fn hand_point(pose: &Pose, feet: Vec3) -> Vec3 {
    Figure::new(pose, &rig(pose), feet).place(FOREARM_RIGHT, fist_local(Side::Right))
}

/// The fist's frame: origin at the hand, axes the forearm's own -- +Y back
/// up the arm, -Z the way the knuckles face when it hangs -- turned by the
/// wrist, in blocks.
fn fist_frame(figure: &Figure, side: Side) -> Mat4 {
    let part = if side == Side::Right { FOREARM_RIGHT } else { FOREARM_LEFT };
    let at = figure.place(part, fist_local(side));
    Mat4::from_translation(at)
        * Mat4::from_quat(figure.orientation(part))
        * Mat4::from_rotation_x(figure.rig.wrist[side.index()])
}

/// The rotation carrying a sprite's own plane onto one where `along` is the
/// way the drawing's `drawn` direction points and `normal` is, as nearly as
/// it can be, the way its face looks. Both bases right-handed: a turn and
/// never a reflection, which would be wound inside out.
fn laid_along(drawn: Vec3, along: Vec3, normal: Vec3) -> Mat4 {
    let drawn_axis = drawn.normalize_or_zero();
    let drawn_across = Vec3::new(-drawn_axis.y, drawn_axis.x, 0.0);
    let normal = (normal - along * along.dot(normal)).normalize_or_zero();
    let across = normal.cross(along);
    Mat4::from_mat3(Mat3::from_cols(along, across, normal) * Mat3::from_cols(drawn_axis, drawn_across, Vec3::Z).transpose())
}

/// Where a sprite held with `grip` goes: the transform from the sprite's own
/// space to the world less `origin`, for a figure posed by `rig` at `feet`.
#[cfg(test)]
pub fn held_sprite_transform(
    pose: &Pose,
    rig: &Rig,
    feet: Vec3,
    origin: Vec3,
    grip: Grip,
    model: &crate::engine::item_model::ItemModel,
) -> Mat4 {
    held_sprite_transform_on(&Figure::new(pose, rig, feet - origin), pose, grip, model, HeldFor::OTHERS)
}

/// **Who a held thing is drawn for**: anybody watching the holder. The
/// holder's own eye had a second set of these and has its own hold now
/// (`eye_held_transform`), laid in the eye's terms and not the arm's; what
/// is left is the one way everybody else sees it, kept a type so a second
/// viewer is one constant and not a fork of the arithmetic.
///
/// Two things differ, and both because the eye is a third of a block from
/// the fist rather than a few blocks off. A tool is laid with its face to
/// the holder's right, so whoever stands beside them sees the picture as it
/// was drawn -- and from the holder's own eye, behind and to the left of
/// the fist, that is the tool's edge: a pick seen as a stick. And a drawn
/// bow is sized against a body (`ARCHER_DRAW`), which held out at the eye's
/// own arm's length is a stave taller than the frame.
#[derive(Debug, Clone, Copy)]
pub(crate) struct HeldFor {
    /// Which way the picture's face looks, in the fist's own frame.
    pub face: Vec3,
    /// A drawn bow's size, as a share of the body-sized one.
    pub bow_size: f32,
    /// How far a drawn bow's top leans out of the body's upright, in
    /// radians to the archer's left: seen from the eye behind the string a
    /// bow upright is its own edge, a stick; leaned, its belly and string
    /// open into the bow they are.
    pub bow_cant: f32,
    /// How much further forward a haft leans out of the fist, in radians.
    /// The eye's arm reaches forward with its knuckles up
    /// (`first_person_arm_figure`), so the angle a hanging arm carries a
    /// haft at -- along the forearm more than across it -- laid the tool
    /// out flat ahead of the fist. A little back of that it stands up out of
    /// the fist and a little away, as the sword in the owner's picture of a
    /// first-person arm does.
    pub haft_lean: f32,
    /// A bow is carried in the left fist: the hand that will hold it out.
    pub bow_left: bool,
}

impl HeldFor {
    pub const OTHERS: HeldFor = HeldFor { face: Vec3::X, bow_size: 1.0, bow_cant: 0.0, haft_lean: 0.0, bow_left: false };
}

/// `held_sprite_transform` in a figure already posed -- the player's own,
/// whose arms reach for what the eye sees them hold
/// (`first_person_arm_figure`).
pub(crate) fn held_sprite_transform_on(
    figure: &Figure,
    pose: &Pose,
    grip: Grip,
    model: &crate::engine::item_model::ItemModel,
    seen: HeldFor,
) -> Mat4 {
    let left = seen.bow_left && primitive_shared::arms::is_bow(pose.outfit.holding);
    // In the left fist the right fist's face, mirrored across the body.
    let seen = if left { HeldFor { face: Vec3::new(-seen.face.x, seen.face.y, seen.face.z), ..seen } } else { seen };
    let (low, high) = model.drawn_box();
    let (low, high) = (Vec3::new(low[0], low[1], 0.0), Vec3::new(high[0], high[1], 0.0));
    // The drawing's own long axis, butt (bottom left) to head (top right):
    // how every tool and spear in the pack is drawn.
    let drawn = high - low;
    let length = drawn.length().max(1.0 / 16.0);
    match grip {
        Grip::Haft | Grip::Rod | Grip::Spear => {
            let (frame, rise, reach, grip_at) = match grip {
                // The haft leaves the fist `HAFT_OFFSET` forward of the
                // forearm -- the angle `player_pose::haft_angle` measures.
                Grip::Haft => (
                    fist_frame(figure, if left { Side::Left } else { Side::Right }),
                    crate::logic::player_pose::HAFT_OFFSET - std::f32::consts::FRAC_PI_2 - seen.haft_lean,
                    HAFT_LENGTH,
                    HAFT_GRIP,
                ),
                Grip::Rod => (fist_frame(figure, Side::Right), ROD_RISE, ROD_LENGTH, ROD_GRIP),
                _ => {
                    // Levelled as the thrust comes up to its point, and
                    // carried high again as the arm comes home -- in the
                    // body's frame, not the arm's: an arm that turned a
                    // spear with it would thrust it at the sky.
                    let driving = match pose.arm {
                        Some(Arm::Thrust(t)) => held_up(t),
                        _ => 0.0,
                    };
                    let rise = SPEAR_CARRY + (SPEAR_LEVEL - SPEAR_CARRY) * driving;
                    let hand = figure.place(FOREARM_RIGHT, fist_local(Side::Right));
                    (Mat4::from_translation(hand) * Mat4::from_quat(figure.body_turn()), rise, SPEAR_LENGTH, SPEAR_GRIP)
                }
            };
            let along = Vec3::new(0.0, rise.sin(), -rise.cos());
            // **Where the model says the hand goes**, for a haft or a spear
            // built of parts (its `grip` locator, `item_parts`); a plate is
            // gripped a share of the way up its drawing's diagonal. The rod
            // keeps its share: it is held by the very end of whatever is
            // drawn, which no locator could say better.
            let fist = match (grip, model.grip) {
                (Grip::Haft | Grip::Spear, Some(at)) => Vec3::from(at),
                _ => low + drawn * grip_at,
            };
            // The picture's face to the figure's right, so the side a
            // right-handed tool is watched from shows it as it was drawn.
            frame
                * laid_along(drawn, along, seen.face)
                * Mat4::from_scale(Vec3::splat(reach / length))
                * Mat4::from_translation(-fist)
        }
        Grip::Palm | Grip::Block => {
            let [width, height] = model.silhouette();
            let middle = (low + high) * 0.5;
            // Upright and turned a little toward the front, so it is seen
            // from ahead as well as from the side.
            let normal = Vec3::new(0.8, 0.0, -0.6);
            fist_frame(figure, Side::Right)
                * Mat4::from_translation(Vec3::from(figure_file().palm) * SCALE)
                * laid_along(Vec3::X, Vec3::Y.cross(normal).normalize(), normal)
                * Mat4::from_scale(Vec3::splat(PALM_ACROSS / width.max(height).max(1.0 / 16.0)))
                * Mat4::from_translation(-middle)
        }
    }
}

/// **How big a thing in the eye's own fist is drawn**: blocks to a whole
/// picture's width, the same for everything, so a knife is a knife's size
/// beside an axe and a spear is longer than both -- each model's own texels
/// are its size, as they are on the ground.
///
/// What it replaced stretched every haft to one length (`HAFT_LENGTH`) along
/// the arm, in a fist whose frame was the arm's: an axe and a chisel the
/// same, both leaning away from the eye down the arm's line and half of
/// each inside the arm -- "предметы тонут и выглядят маленькими". At this
/// size a tool's head stands above the fist a third of the frame high, as
/// the sword does in the owner's picture of a first-person arm.
pub(crate) const EYE_ITEM_SCALE: f32 = 0.74;

/// Where a hafted thing without a `grip` locator is held, as a share of its
/// drawing's diagonal from the butt.
const EYE_HAFT_SHARE: f32 = 0.2;

/// A block in the eye's fist, in blocks across, and how far over the
/// knuckles its middle sits; a small thing in the palm, how far over them.
const EYE_BLOCK: f32 = 0.32;
const EYE_BLOCK_LIFT: f32 = 0.17;
const EYE_PALM_LIFT: f32 = 0.08;
/// ...and a thing in the palm drawn smaller than a tool, blocks to a whole
/// picture: a loaf, a fish, a mouthful is a hand's size, and at the scale
/// of a haft a cut of meat brought to the mouth filled half the frame.
const EYE_PALM_SCALE: f32 = 0.34;

/// **The transform of a thing in the eye's own fist**, from its picture's
/// space to the caller's: gripped at `fist`, its drawing's long axis (butt to
/// head) along `along` and the way its head stands off the haft (the
/// picture's upper left) along `across`; a thing in the palm upright along
/// `along`, its picture's width along `across` and its face to whoever
/// `across` is the right of. Sized by `EYE_ITEM_SCALE`.
///
/// Its own frame, not the arm's (`fist_frame`): the eye's arm reaches in from
/// a corner of the frame at whatever angle its rest and its motion give it,
/// and a tool laid in the arm's frame leaned wherever the arm did -- down the
/// arm, away from the eye, edge on. The caller says where the head points, in
/// the eye's own terms (`own_body::HAFT_UP`).
pub(crate) fn eye_held_transform(model: &crate::engine::item_model::ItemModel, grip: Grip, fist: Vec3, along: Vec3, across: Vec3) -> Mat4 {
    let along = along.normalize_or_zero();
    let across = (across - along * along.dot(across)).normalize_or_zero();
    let (low, high) = model.drawn_box();
    let (low, high) = (Vec3::new(low[0], low[1], 0.0), Vec3::new(high[0], high[1], 0.0));
    let drawn = high - low;
    match grip {
        Grip::Palm | Grip::Block => {
            // The picture's x across, its y up: its face to the eye.
            let turn = Mat3::from_cols(across, along, across.cross(along));
            Mat4::from_translation(fist + along * EYE_PALM_LIFT)
                * Mat4::from_mat3(turn)
                * Mat4::from_scale(Vec3::splat(EYE_PALM_SCALE))
                * Mat4::from_translation(-(low + high) * 0.5)
        }
        _ => {
            let held = match (grip, model.grip) {
                (Grip::Haft | Grip::Spear, Some(at)) => Vec3::from(at),
                _ => low + drawn * EYE_HAFT_SHARE,
            };
            let d = drawn.normalize_or_zero();
            let picture = Mat3::from_cols(d, Vec3::new(-d.y, d.x, 0.0), Vec3::Z);
            let turn = Mat3::from_cols(along, across, along.cross(across)) * picture.transpose();
            Mat4::from_translation(fist) * Mat4::from_mat3(turn) * Mat4::from_scale(Vec3::splat(EYE_ITEM_SCALE)) * Mat4::from_translation(-held)
        }
    }
}

/// **What the eye's own fist holds**, at `fist` laid by `along` and `across`
/// (`eye_held_transform`): a tool or a spear by its grip, a small thing on
/// the palm, a torch as its model with its fire, a block or a carried model
/// over the knuckles. Into the same three meshes as everybody's held things.
#[allow(clippy::too_many_arguments)]
pub(crate) fn append_held_at_the_eye(
    block: BlockId,
    fist: Vec3,
    along: Vec3,
    across: Vec3,
    origin: Vec3,
    layers: &FaceLayers,
    light: &primitive_shared::lighting::LightMap,
    models: Option<&crate::engine::texture::TextureManager>,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    item_vertices: &mut Vec<ItemVertex>,
    item_indices: &mut Vec<u32>,
) {
    if block == BLOCK_AIR {
        return;
    }
    let lit = crate::logic::entities::sampled_light(origin.as_dvec3() + fist.as_dvec3(), light);
    let sprite = models.and_then(|m| m.item_model(block));
    match sprite.map(|model| (Grip::of(block, true), model)) {
        Some((grip, model)) if grip != Grip::Block => {
            let transform = eye_held_transform(model, grip, fist, along, across);
            if append_held_torch(transform, block, layers, lit, vertices, indices) {
                return;
            }
            let layer = layers.layer_for_item(block).unwrap_or_else(|| layers.layer_for_face(block, 0));
            model.append_transformed(item_vertices, item_indices, transform, layer, lit.0, lit.1);
        }
        _ => {
            let mut model = (Vec::new(), Vec::new());
            if !crate::engine::mesh::carried_model(block, layers, &mut model.0, &mut model.1) {
                model = cube_model(block, layers);
            }
            let (low, high) = crate::engine::mesh::extent(&model.0);
            let scale = EYE_BLOCK / (high - low).max_element().max(1.0 / 16.0);
            let up = along.normalize_or_zero();
            let side = (across - up * up.dot(across)).normalize_or_zero();
            let transform = Mat4::from_translation(fist + up * EYE_BLOCK_LIFT)
                * Mat4::from_mat3(Mat3::from_cols(side, up, side.cross(up)))
                * Mat4::from_scale(Vec3::splat(scale))
                * Mat4::from_translation(-(low + high) * 0.5);
            crate::engine::mesh::place_carried(&model.0, &model.1, transform, lit, vertices, indices);
        }
    }
}

/// A unit cube of a block's own six pictures -- the shape `mesh::carried_model`
/// hands over for a model, so a plain block is placed by the same arithmetic
/// as a barrel.
fn cube_model(block: BlockId, layers: &FaceLayers) -> (Vec<Vertex>, Vec<u32>) {
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    for (face_index, face) in faces().iter().enumerate() {
        let base = vertices.len() as u32;
        for corner in face.corners.iter() {
            vertices.push(Vertex::new(
                *corner,
                face_uv(face_index, *corner),
                layers.layer_for_face(block, face_index),
                crate::engine::mesh::pack_light(15, 0, 3, face_index as u8),
            ));
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    (vertices, indices)
}

/// Whatever this player is carrying, in their right hand, at the pose's own
/// moment. See `append_held_rigged`.
#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub fn append_held(
    pose: &Pose,
    feet: glam::DVec3,
    origin: Vec3,
    layers: &FaceLayers,
    light: &primitive_shared::lighting::LightMap,
    models: Option<&crate::engine::texture::TextureManager>,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    item_vertices: &mut Vec<ItemVertex>,
    item_indices: &mut Vec<u32>,
) {
    append_held_rigged(pose, &rig(pose), feet, origin, layers, light, models, vertices, indices, item_vertices, item_indices);
}

/// Whatever this player is carrying, in their right hand.
///
/// Two output pairs: a tool is a sprite with a thickness and goes down the
/// item pipeline, a block or a model is geometry in the terrain's format.
/// `feet` is in world coordinates and `origin` is the frame's render origin:
/// the light is sampled where the hand actually is, the geometry is measured
/// from the origin.
#[allow(clippy::too_many_arguments)]
pub fn append_held_rigged(
    pose: &Pose,
    rig: &Rig,
    feet: glam::DVec3,
    origin: Vec3,
    layers: &FaceLayers,
    light: &primitive_shared::lighting::LightMap,
    models: Option<&crate::engine::texture::TextureManager>,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    item_vertices: &mut Vec<ItemVertex>,
    item_indices: &mut Vec<u32>,
) {
    let block = pose.outfit.holding;
    // Nothing in the hand of a sleeper or of the dead: a carried thing on a
    // lying figure stood upright in the air above the pillow.
    if block == BLOCK_AIR || matches!(pose.posture, Posture::Lying | Posture::Fallen) {
        return;
    }
    let feet = (feet - origin.as_dvec3()).as_vec3();
    append_held_on(pose, &Figure::new(pose, rig, feet), HeldFor::OTHERS, origin, layers, light, models, vertices, indices, item_vertices, item_indices);
}

/// `append_held_rigged` in a figure already posed: the player's own, whose
/// arms reach for what the eye sees them hold (`first_person_arm_figure`),
/// and somebody else's, posed by their animator.
#[allow(clippy::too_many_arguments)]
pub(crate) fn append_held_on(
    pose: &Pose,
    figure: &Figure,
    seen: HeldFor,
    origin: Vec3,
    layers: &FaceLayers,
    light: &primitive_shared::lighting::LightMap,
    models: Option<&crate::engine::texture::TextureManager>,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    item_vertices: &mut Vec<ItemVertex>,
    item_indices: &mut Vec<u32>,
) {
    let block = pose.outfit.holding;
    if block == BLOCK_AIR || matches!(pose.posture, Posture::Lying | Posture::Fallen) {
        return;
    }
    // **A bow being drawn is in the other hand**, upright, its string back
    // to this one. See `append_drawn_bow`.
    if primitive_shared::arms::is_bow(block) && pose.draw > BOW_CHANGES_HANDS {
        if let Some(textures) = models.filter(|m| m.bow_parts(block).is_some()) {
            append_drawn_bow(pose, figure, seen, block, origin, layers, light, textures, item_vertices, item_indices);
            return;
        }
    }
    let hand = figure.place(FOREARM_RIGHT, fist_local(Side::Right));
    let lit = crate::logic::entities::sampled_light(origin.as_dvec3() + hand.as_dvec3(), light);
    let sprite = models.and_then(|m| m.item_model(block));
    match sprite.map(|model| (Grip::of(block, true), model)) {
        Some((grip, model)) if grip != Grip::Block => {
            let transform = held_sprite_transform_on(figure, pose, grip, model, seen);
            // **A torch somebody else is holding is the torch's model**, held
            // through its icon's transform -- the model is laid out on the
            // icon (`mesh::HAND_TORCH_FOOT`) -- and its fire burns on the head
            // in boxes the shader animates (`mesh::torch_head`). It was the
            // icon with a flat quad of fire a hair proud of each face, which
            // from beside the holder was a line of fire and a line of stick.
            if append_held_torch(transform, block, layers, lit, vertices, indices) {
                return;
            }
            model.append_transformed(
                item_vertices,
                item_indices,
                transform,
                // The *carried* picture where a block has one: that is the
                // picture the silhouette was cut from.
                layers.layer_for_item(block).unwrap_or_else(|| layers.layer_for_face(block, 0)),
                lit.0,
                lit.1,
            );
        }
        _ => {
            // **A block with a model of its own is carried as that model**;
            // anything else with no picture is a cube. Both turn with the arm.
            let mut model = (Vec::new(), Vec::new());
            if !crate::engine::mesh::carried_model(block, layers, &mut model.0, &mut model.1) {
                model = cube_model(block, layers);
            }
            let (low, high) = crate::engine::mesh::extent(&model.0);
            let scale = HELD_BLOCK / (high - low).max_element().max(1.0 / 16.0);
            let transform = fist_frame(figure, Side::Right)
                * Mat4::from_translation(Vec3::from(figure_file().block) * SCALE)
                * Mat4::from_scale(Vec3::splat(scale))
                * Mat4::from_translation(-(low + high) * 0.5);
            crate::engine::mesh::place_carried(&model.0, &model.1, transform, lit, vertices, indices);
        }
    }
}

/// How far into a draw a bow is in the left hand: as soon as it starts --
/// the arms come up over the ease, and the bow goes with the arm that holds
/// it out.
const BOW_CHANGES_HANDS: f32 = 0.05;
/// **Where an archer's two hands are**, in model units in the frame of
/// the look (its yaw, not its pitch): the line the arrow lies on, half a
/// head out to the right of the face and at the height of the shoulders
/// under the jaw, and how far the bow fist is from its own shoulder.
///
/// **Beside the head, because a string through the middle of the face is
/// a string through the head.** A real archer anchors under the chin and
/// the string touches the nose; this head is a box seven across with no
/// neck under it, so a line through its middle passes through it or
/// through the top of the chest. Out at `x = 4.5` the string clears the
/// head (3.5) and a helmet over it whatever the pitch -- the look tips the
/// line about the bow shoulder, and a turn about the across axis never
/// moves anything across. It is the right side because the chest is
/// turned that way (`ARCHER_TWIST`): out on the left, the drawing hand
/// had to reach round the archer's back.
///
/// The bow arm is held 7.2 out of the 7.5 an arm reaches, as straight as
/// it goes and not locked; from there `ARCHER_DRAW` is what is left
/// between the bow fist and a drawing hand that still reaches the jaw.
pub(crate) const ARCHER_LINE: [f32; 2] = [4.5, 20.0];
pub(crate) const ARCHER_BOW_REACH: f32 = 7.2;
/// How far the string comes back from the grip at a full draw, in model
/// units: nine sixteenths, the most both arms reach along one line. The
/// bow is scaled to it (`drawn_bow_frame`) -- about two thirds of a block
/// nock to nock, a short bow, because these arms are short: the bow of a
/// block it was put the string at rest behind the drawing hand, which
/// then pulled at nothing, and its top limb through the archer's face.
pub(crate) const ARCHER_DRAW: f32 = 9.0;
/// The shipped bows' stave depth, string to grip, in their pictures' units
/// (`BowParts::belly`): what the pose plans the hands with before any
/// picture is loaded. A bow drawn differently is still strung to the hand
/// -- the frame measures the hands, not this.
pub(crate) const SHIPPED_BELLY: f32 = 0.33;
/// How far drawn the string is at least while an arrow is on it, as the
/// figure shows it: the drawing hand cannot reach forward to the string at
/// rest at the end of a straight bow arm, and a hand hanging short of the
/// string it is meant to be holding is the "strange pull" that was
/// reported. So the figure nocks at half a draw and draws on from there;
/// the player's own bow (`hand`) shows every bit of it.
pub(crate) const ARCHER_LEAST_DRAW: f32 = 0.5;
/// How far a look up or down tips the archer's line, held where the arms
/// still reach both ends of it.
const ARCHER_PITCH: f32 = 0.8;
/// How far a bent elbow folds, in radians: the most `reach_for` asks of it.
pub(crate) const ELBOW_FOLD: f32 = 2.1;

/// Where an archer's hands go, in model units: the bow fist out along the
/// shot and the drawing fist back along it by the draw, both on
/// [`ARCHER_LINE`], for the rig's shoulders as they stand (after the twist
/// and the head have turned them). See [`ARCHER_LINE`].
pub(crate) fn archer_hands(pose: &Pose, rig: &Rig) -> (Vec3, Vec3) {
    let look = Quat::from_rotation_y(-pose.head_yaw);
    let rise = Quat::from_rotation_x(pose.pitch.clamp(-ARCHER_PITCH, ARCHER_PITCH));
    let torso = torso_frame(rig);
    let shoulder = look.inverse() * torso.transform_point3(self::shoulder(Side::Left));
    let [x, y] = ARCHER_LINE;
    let ahead = (ARCHER_BOW_REACH.powi(2) - (x - shoulder.x).powi(2) - (y - shoulder.y).powi(2)).max(0.0).sqrt();
    let level = Vec3::new(x, y, shoulder.z - ahead);
    let bow = shoulder + rise * (level - shoulder);
    let along = rise * Vec3::NEG_Z;
    let pulled = pose.draw.clamp(ARCHER_LEAST_DRAW, 1.0);
    let full = SHIPPED_BELLY + crate::logic::hand::BOW_PULL;
    let string = bow - along * ARCHER_DRAW * (SHIPPED_BELLY + pulled * crate::logic::hand::BOW_PULL) / full;
    (look * bow, look * string)
}

/// The torso's own turn, about the hips, in model units: what every arm
/// hangs from.
fn torso_frame(rig: &Rig) -> Mat4 {
    about(hips(), Quat::from_rotation_y(rig.twist) * Quat::from_rotation_x(-rig.lean) * Quat::from_rotation_z(-rig.tilt))
}

/// **The shoulder and the elbow that put a fist at `target`** (model
/// units), as `(forward, out, across)` and the elbow, for the rig's torso as
/// it stands.
///
/// With nothing spread an arm is flat: the upper arm and the forearm turn
/// in one plane through the shoulder, swung about the vertical by `across`
/// and raised in it by `forward`. So the elbow is what makes the distance
/// (a fold of `e` brings the fist that far from the shoulder, found by
/// halving -- the distance only shrinks as the elbow folds, up to
/// [`ELBOW_FOLD`]) and the shoulder is what points the arm at the target.
/// A target out of reach gets the arm straight at it; one too near, the
/// elbow at its fold.
///
/// It was angles picked by eye for the archer, one set for every look and
/// every draw, and the string was then drawn to wherever the hand had not
/// got to: a drawing hand a third of a block off its own string, the bow
/// fist in front of the face. Solved for the hands, the bow and the string
/// are where the fists are, every frame.
pub(crate) fn reach_for(rig: &Rig, side: Side, target: Vec3) -> ([f32; 3], f32) {
    let local = torso_frame(rig).inverse().transform_point3(target) - shoulder(side);
    let (upper, fore) = (elbow(side) - shoulder(side), fist_local(side) - elbow(side));
    let arm = |e: f32| upper + Quat::from_rotation_x(e) * fore;
    let distance = local.length();
    let (mut straight, mut folded) = (0.0f32, ELBOW_FOLD);
    for _ in 0..24 {
        let middle = (straight + folded) * 0.5;
        if arm(middle).length() > distance {
            straight = middle;
        } else {
            folded = middle;
        }
    }
    let fold = (straight + folded) * 0.5;
    let reached = arm(fold);
    let across = (-local.x).atan2(-local.z);
    let level = (local.x * local.x + local.z * local.z).sqrt();
    let mut forward = (-level).atan2(local.y) - reached.z.atan2(reached.y);
    while forward > std::f32::consts::PI {
        forward -= std::f32::consts::TAU;
    }
    while forward <= -std::f32::consts::PI {
        forward += std::f32::consts::TAU;
    }
    ([forward, 0.0, side.sign() * across], fold)
}

/// **A bow drawn by somebody else**: in the left fist at the end of the arm
/// held out along the shot, upright, the string drawn back from the nocks
/// to the right hand at the cheek, and an arrow on it from the right hand
/// out past the grip.
///
/// It stayed in the right hand as a tool is carried while the pose put
/// that hand at the cheek and the empty left one out along the shot -- so
/// an archer at full draw was a figure holding a stick by its ear, and the
/// draw could only be read off the arms. The bow is the same pieces the
/// first-person one is (`item_model::BowParts`), laid in the plane of the
/// shot and the body's up.
///
/// **The string goes to the hand**: the bow is laid along the line from
/// the drawing fist to the bow fist and drawn back exactly as far as they
/// are apart (`drawn_bow_frame`), and the pose puts the fists on that line
/// (`archer_hands`, `reach_for`), so the pose's own draw, eased, is what
/// pulls it. The arrow is on it only while the
/// last word was a draw (`Pose::nocked`): a shot lets go at once.
///
/// The arrow is a flint one whatever is in their quiver: what is nocked is
/// not on the wire, and a head two texels across at the far end of a shaft
/// is not worth a field of every snapshot.
#[allow(clippy::too_many_arguments)]
fn append_drawn_bow(
    pose: &Pose,
    figure: &Figure,
    seen: HeldFor,
    block: BlockId,
    origin: Vec3,
    layers: &FaceLayers,
    light: &primitive_shared::lighting::LightMap,
    textures: &crate::engine::texture::TextureManager,
    item_vertices: &mut Vec<ItemVertex>,
    item_indices: &mut Vec<u32>,
) {
    let Some(parts) = textures.bow_parts(block) else { return };
    let left = figure.place(FOREARM_LEFT, fist_local(Side::Left));
    let lit = crate::logic::entities::sampled_light(origin.as_dvec3() + left.as_dvec3(), light);
    let (frame, pull) = drawn_bow_frame_sized(pose, figure, parts, seen);
    let arrow = pose.nocked.then(|| textures.item_model(primitive_shared::arms::BLOCK_FLINT_ARROW)).flatten().map(|model| {
        let arrow = primitive_shared::arms::BLOCK_FLINT_ARROW;
        let layer = layers.layer_for_item(arrow).unwrap_or_else(|| layers.layer_for_face(arrow, 0));
        // On the archer's left of the stave, as a right hand draws it.
        (model, layer, crate::logic::hand::arrow_on_string(parts), 1.0)
    });
    let layer = layers.layer_for_item(block).unwrap_or_else(|| layers.layer_for_face(block, 0));
    parts.append_drawn(frame, pull, layer, arrow, lit.0, lit.1, item_vertices, item_indices);
}

/// Where another player's drawn bow is: the transform from its picture to
/// the figure's space, and how far its string is back (`BowParts::append_drawn`).
#[cfg(test)]
pub(crate) fn drawn_bow_frame(pose: &Pose, figure: &Figure, parts: &crate::engine::item_model::BowParts) -> (Mat4, f32) {
    drawn_bow_frame_sized(pose, figure, parts, HeldFor::OTHERS)
}

/// `drawn_bow_frame` as `seen` wants it: sized and leaned (`HeldFor`).
pub(crate) fn drawn_bow_frame_sized(
    pose: &Pose,
    figure: &Figure,
    parts: &crate::engine::item_model::BowParts,
    seen: HeldFor,
) -> (Mat4, f32) {
    let size = seen.bow_size;
    use crate::engine::item_model::{BOW_BELLY_AXIS, BOW_STRING_AXIS};
    let left = figure.place(FOREARM_LEFT, fist_local(Side::Left));
    let right = figure.place(FOREARM_RIGHT, fist_local(Side::Right));
    let full = crate::logic::hand::BOW_PULL;
    // **Along the line from the drawing fist to the bow fist**, which the
    // pose puts along the look (`archer_hands`): the string's middle is
    // then on the drawing fist by construction, whatever the picture's
    // depth. It was laid along the look from the bow fist and the string
    // drawn back as far as the drawing hand was along the look -- a third
    // of a block beside the hand it was meant to be in. Coming down from a
    // shot (nothing nocked) it is the look, the string at rest.
    let rise = pose.pitch.clamp(-ARCHER_PITCH, ARCHER_PITCH);
    let look = Quat::from_rotation_y(-(pose.yaw + pose.head_yaw) - std::f32::consts::FRAC_PI_2)
        * Vec3::new(0.0, rise.sin(), -rise.cos());
    let drawn = left - right;
    let ahead = if pose.nocked { drawn.try_normalize().unwrap_or(look) } else { look };
    let up = figure.body_turn() * Vec3::Y;
    let up = (up - ahead * ahead.dot(up)).try_normalize().unwrap_or(Vec3::Y);
    let up = Quat::from_axis_angle(ahead, -seen.bow_cant) * up;
    let [sx, sy] = BOW_STRING_AXIS;
    let [bx, by] = BOW_BELLY_AXIS;
    // The picture's string to the body's up and its belly along the shot:
    // a turn, both bases right-handed.
    let rotation = Mat3::from_cols(up, ahead, up.cross(ahead))
        * Mat3::from_cols(Vec3::new(sx, sy, 0.0), Vec3::new(bx, by, 0.0), Vec3::Z).transpose();
    // Scaled so a full draw is `ARCHER_DRAW` from grip to string.
    let scale = size * ARCHER_DRAW * SCALE / (parts.belly + full).max(0.1);
    let grip = parts.string_middle() + Vec3::new(bx, by, 0.0) * parts.belly;
    let frame = Mat4::from_translation(left)
        * Mat4::from_mat3(rotation)
        * Mat4::from_scale(Vec3::splat(scale))
        * Mat4::from_translation(-grip);
    let pull = if pose.nocked { (drawn.length() / scale - parts.belly).clamp(0.0, full) } else { 0.0 };
    (frame, pull)
}

/// A shield held up in the left hand, if one is (`Pose::guard`): the picture
/// square to the front and in front of the chest, at the left fist as the
/// guard lifts the arm.
#[allow(clippy::too_many_arguments)]
pub fn append_shield(
    pose: &Pose,
    rig: &Rig,
    feet: glam::DVec3,
    origin: Vec3,
    layers: &FaceLayers,
    light: &primitive_shared::lighting::LightMap,
    models: Option<&crate::engine::texture::TextureManager>,
    item_vertices: &mut Vec<ItemVertex>,
    item_indices: &mut Vec<u32>,
) {
    let (Some(block), Some(models)) = (pose.shield, models) else { return };
    if pose.guard <= 0.05 || matches!(pose.posture, Posture::Lying | Posture::Fallen | Posture::Crawling) {
        return;
    }
    let Some(model) = models.item_model(block) else { return };
    let figure = Figure::new(pose, rig, (feet - origin.as_dvec3()).as_vec3());
    let hand = figure.place(FOREARM_LEFT, fist_local(Side::Left));
    let lit = crate::logic::entities::sampled_light(origin.as_dvec3() + hand.as_dvec3(), light);
    let [width, height] = model.silhouette();
    let (low, high) = model.drawn_box();
    let middle = Vec3::new((low[0] + high[0]) * 0.5, (low[1] + high[1]) * 0.5, 0.0);
    // Its face to the front: the body's own turn maps the model's front (-Z)
    // onto the facing, so a plate in the XY plane already faces out.
    let transform = Mat4::from_translation(hand)
        * Mat4::from_quat(figure.body_turn())
        * Mat4::from_translation(Vec3::new(0.0, 0.0, -0.18) * pose.guard.clamp(0.0, 1.0))
        * Mat4::from_scale(Vec3::splat(SHIELD_ACROSS / width.max(height).max(1.0 / 16.0)))
        * Mat4::from_translation(-middle);
    let layer = layers.layer_for_item(block).unwrap_or_else(|| layers.layer_for_face(block, 0));
    model.append_transformed(item_vertices, item_indices, transform, layer, lit.0, lit.1);
}

/// How wide a shield is drawn on another player, in blocks.
const SHIELD_ACROSS: f32 = 0.7;

// ---- a body on the ground ----
//
// **What a death leaves is the figure above, lying down**, wearing the
// player's own skin and whatever of their clothes is still in it, drawn on
// the actor pipeline with the other figures -- the same sheet, the same
// `net`, the same garments -- so the body on the ground is the person who
// was walking about and cannot drift from them. The bones it rots into stay
// in the chunk mesh (`build_fallen`): a skeleton is ivory, which *is* an
// atlas tile.
//
// The lying-down itself is the carcass's arithmetic, not a second copy of it:
// `animal_model::resting_pose` measures the posed boxes and puts their
// underside on the floor, and `posed_quads` places the corners.

/// One model unit in sixteenths of a block, which is the unit the
/// lying-down machinery in `animal_model` measures in. One, now that the
/// figure is on the same grid.
const SIXTEENTHS: f32 = SCALE * 16.0;

/// **How a fallen body lies**: how far each part is swung about its own
/// joint, in radians, before the whole figure is rolled onto its side -- one
/// arm thrown out in front, the other behind the back, the top leg drawn up
/// and the head tipped toward the chest. A figure on its side with every
/// limb flat against it is a shop mannequin on a floor.
///
/// In `PARTS` order; an upper arm and its forearm, a thigh and its shin,
/// swing as one.
const LIMP: [f32; 10] = [0.26, 0.0, 0.45, 0.45, -0.28, -0.28, 0.26, 0.26, -0.06, -0.06];

/// Which stage of a dead player a cell holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dead {
    /// A body, with everything they were carrying still on it.
    Body,
    /// ...and what two days of nobody coming back leaves.
    Bones,
}

impl Dead {
    /// Is this cell a dead player, and at which stage?
    pub fn of(block: BlockId) -> Option<Dead> {
        use primitive_shared::types as t;
        match t::block_kind(block) {
            t::BLOCK_CORPSE => Some(Dead::Body),
            t::BLOCK_REMAINS => Some(Dead::Bones),
            _ => None,
        }
    }
}

/// One box of a fallen figure: where it is and how far it is swung.
struct Limb {
    part: crate::logic::animal_model::Part,
    swing: f32,
}

/// ...and, for a body, what it wears: where on the sheet each face reads,
/// which layer, and the tint over it.
struct Dressed {
    limb: Limb,
    sheet: [[f32; 4]; 6],
    layer: u32,
    tint: [f32; 3],
}

/// A box of the figure, handed over in the sixteenths `animal_model`
/// measures in, swinging about `pivot` -- the joint of the whole limb, so a
/// forearm and its upper arm turn as one piece.
fn limb(name: &'static str, at: [f32; 3], size: [f32; 3], pivot: f32, swing: f32) -> Limb {
    Limb {
        part: crate::logic::animal_model::Part {
            name,
            at: [at[0] * SIXTEENTHS, at[1] * SIXTEENTHS, at[2] * SIXTEENTHS],
            size: [size[0] * SIXTEENTHS, size[1] * SIXTEENTHS, size[2] * SIXTEENTHS],
            pivot: Some([pivot * SIXTEENTHS, 0.0]),
            ..crate::logic::animal_model::PART
        },
        swing,
    }
}

/// The joint a part's limb turns about when the body is laid down, in units.
fn lying_pivot(part: &Part) -> f32 {
    match part.bone {
        Bone::Head => neck().y,
        Bone::Torso => neck().y,
        Bone::Upper(_) | Bone::Fore(_) => shoulder(Side::Right).y,
        Bone::Thigh(_) | Bone::Shin(_) => hips().y,
    }
}

/// The body, as boxes: the living figure's own parts in their bands, wearing
/// its own skin and its garments, and the pack if it died in one.
fn dressed(worn: &[BlockId; primitive_shared::equipment::SLOTS], skin: u8) -> Vec<Dressed> {
    let white = [1.0; 3];
    let outfit = Outfit { worn: *worn, ..Outfit::BARE };
    let mut boxes = Vec::new();
    for (index, part) in PARTS.iter().enumerate() {
        let top = limb_top(part);
        for (low, high, cover) in bands(index, &outfit) {
            let band = ((top - high) / part.limb[1], (top - low) / part.limb[1]);
            let (layer, tint) = match cover {
                Some(block) => (GARMENT_LAYER, garment_colour(block, white)),
                None => (skin_layer(skin), white),
            };
            boxes.push(Dressed {
                limb: limb(part.name, [part.at[0], (low + high) * 0.5, part.at[2]], [part.size[0], high - low, part.size[2]], lying_pivot(part), LIMP[index]),
                sheet: std::array::from_fn(|face| band_net(part.sheet, part.limb, face, band)),
                layer,
                tint,
            });
        }
    }
    if worn[Slot::Back.index()] != BLOCK_AIR {
        let size = pack_size();
        let (min, max) = pack_box(&outfit);
        boxes.push(Dressed {
            limb: limb(
                "rucksack",
                [(min[0] + max[0]) * 0.5, (min[1] + max[1]) * 0.5, (min[2] + max[2]) * 0.5],
                size,
                neck().y,
                LIMP[TORSO],
            ),
            sheet: std::array::from_fn(|face| limb_net(pack_sheet(), size, face)),
            layer: GARMENT_LAYER,
            tint: PACK_TINT,
        });
    }
    // The pieces standing off it, swung with the part each rides.
    for (t, block) in worn_trims(&outfit) {
        let part = &PARTS[t.part];
        let centre = [0, 1, 2].map(|a| (t.min[a] + t.max[a]) * 0.5);
        let size = [0, 1, 2].map(|a| t.max[a] - t.min[a]);
        boxes.push(Dressed {
            limb: limb(part.name, centre, size, lying_pivot(part), LIMP[t.part]),
            sheet: std::array::from_fn(|face| trim_net(&t, face)),
            layer: GARMENT_LAYER,
            tint: trim_colour(block, white),
        });
    }
    boxes
}

/// What is left of the body two days later: a skeleton, in the pose the body
/// was in, written upright in the living figure's own frame and rolled by the
/// same quarter turn, wearing the same `LIMP` -- so the bones lie where the
/// body lay. A skull and a jaw, a column of vertebrae, four ribs on a
/// breastbone, a pelvis, two bones to each limb and feet; a bone that runs
/// into another is thinner than it on every axis, so no two faces share a
/// plane (`animal_model::CLEARANCE`).
fn bones() -> Vec<Limb> {
    let mut bones = Vec::new();
    let mut bone = |name, at: [f32; 3], size: [f32; 3], pivot: f32, swing: f32| {
        bones.push(limb(name, at, size, pivot, swing));
    };
    let (head, torso) = (LIMP[HEAD], LIMP[TORSO]);
    bone("skull", [0.0, 24.75, -0.55], [4.5, 4.95, 5.4], 21.6, head);
    bone("jaw", [0.0, 21.8, -1.0], [3.05, 1.25, 3.8], 21.6, head);
    for i in 0..5 {
        bone("vertebra", [0.0, 12.15 + i as f32 * 2.25, 1.0], [1.7, 1.7, 1.7], 21.6, torso);
    }
    for i in 0..4 {
        bone("rib", [0.0, 13.7 + i as f32 * 1.98, -0.2], [5.05, 1.0, 3.05], 21.6, torso);
    }
    bone("breastbone", [0.0, 16.6, -1.8], [1.55, 8.0, 0.8], 21.6, torso);
    bone("pelvis", [0.0, 11.35, 0.0], [4.7, 2.35, 3.05], 21.6, torso);
    for (side, arm) in [(1.0, ARM_RIGHT), (-1.0, ARM_LEFT)] {
        let x = PARTS[arm].at[0].abs() * side;
        bone("upper arm", [x, 18.9, 0.0], [1.35, 5.05, 1.35], 20.0, LIMP[arm]);
        bone("forearm", [x, 13.3, 0.0], [1.1, 5.05, 1.1], 20.0, LIMP[arm]);
    }
    for (side, leg) in [(1.0, LEG_RIGHT), (-1.0, LEG_LEFT)] {
        let x = PARTS[leg].at[0].abs() * side;
        bone("thigh", [x, 8.1, 0.0], [1.7, 5.2, 1.7], 12.0, LIMP[leg]);
        // A tenth off the ground rather than on it: the foot's underside is
        // the lowest face there is.
        bone("shin", [x, 2.7, 0.0], [1.35, 5.05, 1.35], 12.0, LIMP[leg]);
        bone("foot", [x, 0.36, -1.25], [0.9, 0.72, 2.9], 12.0, LIMP[leg]);
    }
    bones
}

/// The pose that lays these boxes on the ground: rolled a quarter turn onto
/// their side, the way a carcass is, and shifted so the lowest point rests on
/// the ground. On its side and not face up: a body flat on its back is as
/// thin as a tile from the one angle a player meets it at, standing over it.
fn lying_pose(limbs: &[&Limb]) -> crate::logic::animal_model::Pose {
    let parts: Vec<_> = limbs.iter().map(|limb| limb.part).collect();
    crate::logic::animal_model::resting_pose(&parts, std::f32::consts::FRAC_PI_2, |i| limbs[i].swing)
}

/// The boxes of a dead player at a stage, bare, with the pose that lays them
/// down: what the cracks are drawn on and what the tests measure.
fn fallen(stage: Dead) -> (Vec<Limb>, crate::logic::animal_model::Pose) {
    let limbs = match stage {
        Dead::Body => dressed(&[BLOCK_AIR; primitive_shared::equipment::SLOTS], 0).into_iter().map(|dressed| dressed.limb).collect(),
        Dead::Bones => bones(),
    };
    let pose = lying_pose(&limbs.iter().collect::<Vec<_>>());
    (limbs, pose)
}

/// A dead player's *bones*, lying where they fell, appended to a chunk mesh.
/// A body emits nothing here: it wears the skin sheet, which the terrain
/// cannot reach, and is drawn with the other figures (`append_lying`).
#[allow(clippy::too_many_arguments)]
pub fn build_fallen(
    stage: Dead,
    ground: Vec3,
    yaw: f32,
    layers: &FaceLayers,
    light: (u8, u8),
    vertices: &mut Vec<crate::engine::mesh::Vertex>,
    indices: &mut Vec<u32>,
) {
    use crate::logic::animal_model::{ivory, material_cut, push_posed_box};
    if stage == Dead::Body {
        return;
    }
    let (limbs, pose) = fallen(stage);
    let bone = ivory(layers);
    for limb in &limbs {
        push_posed_box(
            &limb.part,
            ground,
            yaw,
            limb.swing,
            pose,
            |face| (bone, Some(material_cut(limb.part.size, face))),
            light,
            vertices,
            indices,
        );
    }
}

/// A dead player's body lying on the ground, in their own skin and in
/// `worn`, appended to an actor mesh.
///
/// `ground` is the point under the middle of the body, already measured
/// from the render origin; `yaw` which way the figure's front faces.
pub fn append_lying(
    ground: Vec3,
    yaw: f32,
    worn: &[BlockId; primitive_shared::equipment::SLOTS],
    skin: u8,
    vertices: &mut Vec<ActorVertex>,
    indices: &mut Vec<u32>,
) {
    let boxes = dressed(worn, skin);
    let limbs: Vec<&Limb> = boxes.iter().map(|dressed| &dressed.limb).collect();
    let pose = lying_pose(&limbs);
    let parts: Vec<_> = limbs.iter().map(|limb| limb.part).collect();
    let mut quads = Vec::with_capacity(parts.len() * 6);
    crate::logic::animal_model::posed_quads(&parts, pose, ground, yaw, |i| limbs[i].swing, &mut quads);
    // Six faces a box, in `faces()` order with the corners in each face's
    // own order -- the order `face_uv` reads.
    for (index, quad) in quads.iter().enumerate() {
        let (dressed, face_index) = (&boxes[index / 6], index % 6);
        let [rx, ry, rw, rh] = dressed.sheet[face_index];
        let normal = face_normal(quad);
        let base = vertices.len() as u32;
        for (slot, corner) in faces()[face_index].corners.iter().enumerate() {
            let [u, v] = face_uv(face_index, *corner);
            vertices.push(ActorVertex {
                position: quad[slot],
                color: dressed.tint,
                normal,
                uv: [(rx + u * rw) / SHEET_WIDTH, (ry + v * rh) / SHEET_HEIGHT],
                light: crate::net::remote_players::OPEN_AIR | (dressed.layer << SKIN_LAYER_SHIFT),
            });
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
}

/// The quads a fallen player is drawn with, and nothing else: what the
/// mining cracks go on (`animal_model::posed_quads`, whose arithmetic it is).
pub fn fallen_quads(stage: Dead, ground: Vec3, yaw: f32, out: &mut Vec<[[f32; 3]; 4]>) {
    let (limbs, pose) = fallen(stage);
    let parts: Vec<_> = limbs.iter().map(|limb| limb.part).collect();
    crate::logic::animal_model::posed_quads(&parts, pose, ground, yaw, |i| limbs[i].swing, out);
}

/// The outward normal of a quad, from the order its corners are in:
/// counter-clockwise seen from outside, as `FrontFace::Ccw` means.
fn face_normal(corners: &[[f32; 3]; 4]) -> [f32; 3] {
    let a = Vec3::from(corners[0]);
    let edge1 = Vec3::from(corners[1]) - a;
    let edge2 = Vec3::from(corners[2]) - a;
    edge1.cross(edge2).normalize_or_zero().to_array()
}

#[cfg(test)]
#[path = "player_model_tests.rs"]
mod tests;

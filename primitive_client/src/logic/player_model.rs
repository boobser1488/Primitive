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
//! one a garment's material (`GARMENT_FILES`), chosen per vertex by the
//! bits of `ActorVertex::light` above the light (`SKIN_LAYER_SHIFT`). See
//! `net`, `vs_actor` in `engine/shader.wgsl` and `renderer::player_skin`.
//!
//! ## Who is drawn with this
//!
//! **Other players**, the preview in the skin chooser, and **the player's
//! own body seen from inside it** (`append_first_person`, stepped by
//! `logic::own_body`): the same boxes, the same skin and the same clothes,
//! less the head the eye is in -- and less the arms while the eye's own are
//! on the screen (`own_body::OwnBody::screen_hands`). There is no third-person camera, so this is the only way the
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
/// `tools/textures/skins.py` into this sheet's layout.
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

/// **The garments' pictures, one a material**: the same layout as a skin,
/// worn over the band of the body a garment covers, drawn in the material's
/// own colours by `tools/textures/draw_garments.py`. Layers of the skins'
/// own array, after them (`FIRST_GARMENT_LAYER`, `garment_layer`).
///
/// **Ten pictures and no tint**, where there was one grey picture tinted
/// with `hotbar::icon_tint`: "большую часть одежды сделай текстурой". In
/// grey every garment was the same cloth in another colour -- a wool tunic
/// a leather one gone pale, a quilted jacket a tunic gone brown, an iron
/// cuirass a tunic gone blue -- and what told them apart was the boxes
/// standing off the body (`Trim`), which is most of what the owner saw as
/// lumps. A garment's slot covers its own band of the sheet (the head's top
/// rows, the torso and sleeves, the legs, the feet, the hands), and no two
/// slots' bands overlap, so a material's cap, tunic, leggings and boots are
/// one sheet, each painted where its slot reads -- and two garments worn in
/// one place are never one picture
/// (`two_garments_worn_in_one_place_are_never_one_picture`). One sheet an
/// item was weighed: thirty pictures, each four-fifths empty, for nothing a
/// material's sheet does not already say.
///
/// **...and twelve more: wool and cloth in each of the six dyes** (`dye`),
/// after the ten so every material keeps its layer. Recoloured from the
/// undyed sheets by `tools/textures/draw_dyed_garments.py`, the six of wool
/// and then the six of cloth, each in `Dye::ALL`'s order
/// (`DYED_GARMENT_SHEET`).
pub const GARMENTS: usize = 22;
pub const GARMENT_FILES: [&str; GARMENTS] = [
    "players/garments/leather.png",
    "players/garments/wool.png",
    "players/garments/cloth.png",
    "players/garments/fur.png",
    "players/garments/bronze.png",
    "players/garments/iron.png",
    "players/garments/quilted.png",
    "players/garments/tarred.png",
    "players/garments/rawhide.png",
    "players/garments/straw.png",
    "players/garments/wool_ochre.png",
    "players/garments/wool_black.png",
    "players/garments/wool_blue.png",
    "players/garments/wool_yellow.png",
    "players/garments/wool_brown.png",
    "players/garments/wool_red.png",
    "players/garments/cloth_ochre.png",
    "players/garments/cloth_black.png",
    "players/garments/cloth_blue.png",
    "players/garments/cloth_yellow.png",
    "players/garments/cloth_brown.png",
    "players/garments/cloth_red.png",
];

/// Where the dyed sheets start in `GARMENT_FILES`.
const DYED_GARMENT_SHEET: u32 = 10;
pub const FIRST_GARMENT_LAYER: u32 = SKINS as u32;

/// **Which picture a garment is drawn from**: its material's sheet. The
/// rucksack is hide and rides the leather sheet, in the net no band reads
/// (`pack_sheet`); snowshoes are ash and rawhide, beside the hide shoes they
/// never share a band with -- a snowshoe draws none (`draws_band`).
pub(crate) fn garment_layer(block: BlockId) -> u32 {
    use primitive_shared::types as t;
    let sheet = match t::block_kind(block) {
        t::BLOCK_LEATHER_CAP | t::BLOCK_LEATHER_TUNIC | t::BLOCK_LEATHER_LEGGINGS | t::BLOCK_LEATHER_BOOTS | t::BLOCK_RUCKSACK => 0,
        t::BLOCK_WOOL_CAP | t::BLOCK_WOOL_TUNIC | t::BLOCK_WOOL_LEGGINGS | t::BLOCK_WOOL_BOOTS | t::BLOCK_WOOL_CLOAK => 1,
        t::BLOCK_CLOTH_CAP | t::BLOCK_CLOTH_TUNIC | t::BLOCK_CLOTH_TROUSERS | t::BLOCK_CLOTH_WRAPS => 2,
        t::BLOCK_FUR_HOOD | t::BLOCK_FUR_CLOAK | t::BLOCK_FUR_MITTENS => 3,
        t::BLOCK_BRONZE_HELM | t::BLOCK_BRONZE_CUIRASS | t::BLOCK_BRONZE_GREAVES | t::BLOCK_BRONZE_BOOTS => 4,
        t::BLOCK_IRON_HELM | t::BLOCK_IRON_CUIRASS | t::BLOCK_IRON_GREAVES | t::BLOCK_IRON_BOOTS => 5,
        t::BLOCK_QUILTED_JACKET => 6,
        t::BLOCK_TARRED_TUNIC => 7,
        t::BLOCK_LEATHER_SHOES | t::BLOCK_SNOWSHOES => 8,
        t::BLOCK_GRASS_CAPE => 9,
        // Nothing else is worn. A wearable added without a row here would
        // be drawn in leather, and
        // `two_garments_worn_in_one_place_are_never_one_picture` says so.
        _ => 0,
    };
    // **A dyed garment wears its dye's sheet** (`dye`): wool's six, then
    // cloth's.
    if let Some(dye) = primitive_shared::dye::dye_of(block) {
        let colour = primitive_shared::dye::Dye::ALL.iter().position(|&d| d == dye).unwrap_or(0) as u32;
        let cloth = u32::from(sheet == 2);
        return FIRST_GARMENT_LAYER + DYED_GARMENT_SHEET + cloth * 6 + colour;
    }
    FIRST_GARMENT_LAYER + sheet
}

/// Where the skin's layer rides in `ActorVertex::light`: above the fourteen
/// bits the light word uses (`LIGHT_MASK` in shader.wgsl). The vertex stays
/// the size it was, and the outline and the cracks -- which carry no picture
/// -- carry a zero there and read nothing from it.
pub const SKIN_LAYER_SHIFT: u32 = 16;

/// The same eight people with nothing on at all -- the pictures drawn while
/// "Цензура наготы" is off (`ClientSettings::censor_nudity`). Layers after
/// the garments' (`BARE_LAYER`). Nothing but one frame's vertices holds a
/// layer's number, so the garments' ten moving these along costs nothing.
pub const BARE_FILES: [&str; SKINS] = [
    "players/bare_0.png",
    "players/bare_1.png",
    "players/bare_2.png",
    "players/bare_3.png",
    "players/bare_4.png",
    "players/bare_5.png",
    "players/bare_6.png",
    "players/bare_7.png",
];
pub const BARE_LAYER: u32 = FIRST_GARMENT_LAYER + GARMENTS as u32;

/// **Whether bodies are drawn with the loincloth** -- the client's
/// "Цензура наготы", on unless the player turned it off, as in Rust.
///
/// A switch for the whole process rather than an argument, because a
/// figure is built from six places (other players, the player's own body,
/// a body on the ground, the skin chooser, the tools that photograph them)
/// and the one fact they all need is the same for every figure on this
/// screen: what this player chose to see. Threaded through every one of
/// them it would be an argument nobody but the last caller reads, and a
/// path that forgot it would draw one figure differently from the rest.
/// Nothing on the server reads it: it is not a fact about the world.
static CENSOR_NUDITY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// Sets "Цензура наготы" for every figure drawn from now on.
pub fn set_censor_nudity(on: bool) {
    CENSOR_NUDITY.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Which skin a number names, or the first for anything out of range: an
/// older server, a corrupt byte, a resource pack with fewer -- the
/// loincloth's picture or the bare one, as the setting says.
pub fn skin_layer(skin: u8) -> u32 {
    let person = if usize::from(skin) < SKINS { u32::from(skin) } else { 0 };
    if CENSOR_NUDITY.load(std::sync::atomic::Ordering::Relaxed) {
        person
    } else {
        BARE_LAYER + person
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
/// nose (`tools/textures/skins.py` draws the net seven texels a side, so a texel is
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

/// **Where the forearm turns at a fold of `fold`**: the elbow on the back of
/// the arm, until the fold is so tight that the forearm's end, cut by the
/// held mitre ([`ELBOW_MITRE_FOLD`]), would stand out through the back of
/// the upper arm -- from 120 degrees -- and from there exactly as far
/// forward into the arm as keeps that corner on the upper arm's back: 1.46
/// sixteenths at 150 (`Figure::place_corner`).
///
/// **As far as it has to, and no sooner.** Brought forward over a range of
/// folds from 70 degrees, the pivot gave the tighter folds a box's worth of
/// forearm in front of the upper arm -- and took the fist of a drawn bow so
/// far from the shoulder that the hand at the cheek no longer reached the
/// string within the elbow's fold
/// (`an_archer_s_bow_and_string_stay_in_the_fists_and_out_of_the_head_and_body`,
/// 0.04 of a block short). Folded that far on the back edge the forearm lies
/// in the upper arm, because the fist is that near the shoulder. Here every
/// fold to 120 -- every one the game holds, a drawn bow's included -- turns
/// on the back edge as it always did, and only a bow let go, for the instant
/// it is let go, turns further in.
fn elbow_pivot(side: Side, fold: f32) -> Vec3 {
    let depth = PARTS[if side == Side::Right { ARM_RIGHT } else { ARM_LEFT }].size[2];
    // Where the forearm's end's front corner, slid onto the held mitre, is
    // across the upper arm, per unit of the arm's depth in front of the
    // pivot: below nought it is behind the pivot, and the pivot comes in
    // until it is no further behind than the back is.
    let (sin, cos) = fold.sin_cos();
    let across = (0.5 * fold.clamp(0.0, ELBOW_MITRE_FOLD)).tan() * sin + cos;
    let forward = (-depth * across / (1.0 - across)).max(0.0);
    // -Z is the front.
    elbow(side) - Vec3::Z * forward
}

/// **How far the elbow's mitre turns with the fold**, in radians: to 60
/// degrees it halves the fold, and past it stays where it was
/// (`Figure::place_corner`). Turning on, it cut each half to a wedge; held
/// here, each keeps its whole depth across its middle and a half's front is
/// never shorter than half its back -- and a dig, 54 degrees at the top of
/// the wind-up, is a mitre all the way. 70 was tried: the front a little
/// under half, and from the side at 90 degrees a half read as a wedge.
pub(crate) const ELBOW_MITRE_FOLD: f32 = 60.0 * std::f32::consts::PI / 180.0;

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
/// the garment's own picture (`GARMENT_FILES`) -- on the grid, with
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
/// arms. On the leather sheet at (32, 0).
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

/// **A piece of a garment that stands off the body**: a helmet's shell, a
/// pauldron, a cloak's cape, a snowshoe's frame, a rucksack's straps. In
/// model units at rest, riding `part`'s bone, and reading the top-left of
/// `patch` on its garment's own sheet (`garment_layer`) a texel a sixteenth.
///
/// **Why there are any, and why so few now.** A garment is its band of the
/// body repainted (`covers`). When the band was one grey picture tinted, an
/// iron cuirass was a leather tunic in blue-grey and snowshoes a pair of
/// pale boots, and boxes were what made a material a shape: a belt, a cap's
/// brim and peak, a hood's shell, a boot's toe. "Большую часть одежды
/// сделай текстурой": seen on a figure those were lumps -- a slab on top
/// of every cap, a block on every toe, a hood that was a second head -- and
/// each garment has its own picture now (`GARMENT_FILES`), so the belt is
/// painted across the tunic's waist, the brim and the peak on the cap's
/// lowest row, the hood's edge round the face and the toe cap on the front
/// of the boot (`tools/textures/draw_garments.py`), and those boxes are
/// gone.
///
/// **What stayed is what really stands off a body**, and what the owner
/// asked to keep standing: metal armour -- "броню объёмной" -- whose helm,
/// pauldrons, girdle, knee plates and sabatons are plate a sixteenth proud
/// of what is under it, which a painted band cannot say; a cloak's cape
/// hanging down the back, which a picture on the torso's back would draw
/// *in* the back; a snowshoe's frame, wider than the foot it is under; and
/// the rucksack's straps (`STRAPS`, which says why they are not painted).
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

// Where on its garment's sheet a piece reads, drawn by
// `tools/textures/draw_garments.py`: the material with a seam or a hem along
// a face's first row (a cloak's cape, a strap), beaten metal with a bright
// rim (armour's plates), and a snowshoe's lacing on the rawhide sheet.
const SOFT: [f32; 2] = [52.0, 0.0];
const PLATE: [f32; 2] = [52.0, 11.0];
const LATTICE: [f32; 2] = [52.0, 22.0];

const fn trim(part: usize, min: [f32; 3], max: [f32; 3], patch: [f32; 2]) -> Trim {
    Trim { part, min, max, patch, paired: false, behind: false }
}
const fn pair(part: usize, min: [f32; 3], max: [f32; 3], patch: [f32; 2]) -> Trim {
    Trim { part, min, max, patch, paired: true, behind: false }
}

/// **A helmet, still a box** -- the owner's "броню объёмной": a beaten
/// shell over the head is the one garment whose whole shape is that it
/// stands off it, and painted on the head's band it was a metal cap.
/// A shell a half-sixteenth out round the head and a sixteenth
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
// **Gone, painted instead** ("большую часть одежды сделай текстурой"): the
// fur hood's shell, which stood half a sixteenth round the whole head and
// a sixteenth over it -- a second, bigger head of fur; the wool cap's
// rolled brim and the leather cap's peak, a slab round the head and a
// shelf over the eyes; the tunics' and the jacket's belt, a box across the
// waist; and the boots' and shoes' toes, a block on the front of each
// foot. Each is now a row of its garment's picture where the box stood.
// Kept painted only because their garments are cloth and hide: the metal
// versions of the same pieces stay boxes (`HELM`, `GIRDLE`, `SABATON`).

/// A cuirass's girdle, a half-sixteenth proud of the chest and the back.
/// Narrower than the torso: at its full width its ends would lie in the
/// torso's sides, and wider it would be in the forearms hanging beside it.
/// A sixteenth over the torso's bottom, whose underside it would otherwise
/// share. Plate, and so a box: "броню объёмной".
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
/// A greave's knee plate -- plate, so a box ("броню объёмной") -- on the
/// front of the shin under the knee: under it,
/// because the shin turns about the front of the knee and a plate over it
/// would fold into the thigh.
const KNEE: [Trim; 1] = [pair(SHIN_RIGHT, [0.75, 3.0, -3.0], [2.75, 6.0, -2.0], PLATE)];
/// A metal boot's toe plate, a sixteenth out in front of the foot -- a box,
/// where a hide boot's toe is painted, because it is armour ("броню
/// объёмной").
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
///
/// **Boxes still, where the rest of the clothing became pictures.** The
/// straps belong to the rucksack and lie over whatever the chest has on --
/// bare skin, any of seven tunics and coats, two cuirasses. Painted, every
/// chest picture would have to be drawn twice, with straps and without, or
/// the actor shader would have to read a second picture over the first;
/// and a strap is a thong standing off the chest, which is the one thing a
/// box says truly.
const STRAPS: [Trim; 1] = [pair(TORSO, [1.0, 15.0, -3.0], [2.0, 20.0, -2.0], SOFT)];

/// What stands off the body for one thing worn.
fn trims_of(block: BlockId) -> &'static [Trim] {
    use primitive_shared::types as t;
    match t::block_kind(block) {
        t::BLOCK_BRONZE_HELM | t::BLOCK_IRON_HELM => &HELM,
        t::BLOCK_BRONZE_CUIRASS | t::BLOCK_IRON_CUIRASS => &PAULDRONS,
        t::BLOCK_FUR_CLOAK | t::BLOCK_WOOL_CLOAK | t::BLOCK_GRASS_CAPE => &CLOAK,
        t::BLOCK_BRONZE_GREAVES | t::BLOCK_IRON_GREAVES => &KNEE,
        t::BLOCK_BRONZE_BOOTS | t::BLOCK_IRON_BOOTS => &SABATON,
        t::BLOCK_SNOWSHOES => &SNOWSHOE,
        t::BLOCK_RUCKSACK => &STRAPS,
        // Caps, the hood, tunics, the jacket, the coat, leggings, trousers,
        // boots, shoes, wraps and mittens: their picture, nothing standing
        // off it (`a_worn_tunic_adds_no_box_to_the_figure`).
        _ => &[],
    }
}

/// **Whether a garment is drawn on the band it covers at all.** Everything
/// but snowshoes: a snowshoe is a frame strapped under whatever the wearer
/// has on their feet, and drawn as the band it was a pair of pale wooden
/// boots.
fn draws_band(block: BlockId) -> bool {
    // **Nor a cloak**: it hangs from the shoulders down the back
    // (`CLOAK`) over whatever the chest has on, and drawn as a band it was
    // a fur tunic that hid the cuirass it was thrown over.
    primitive_shared::types::block_kind(block) != primitive_shared::types::BLOCK_SNOWSHOES
        && primitive_shared::equipment::slot_of(block) != Some(Slot::Shoulders)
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
        // What stands off the clothing only where nothing is worn over it:
        // a cuirass's girdle over a jacket is the cuirass's, and whatever a
        // garment under a helm had would be inside the helm.
        let outer = outfit.worn_in(slot);
        let block = if outer == BLOCK_AIR { outfit.under_in(slot) } else { outer };
        if block == BLOCK_AIR {
            continue;
        }
        // **A cloak's shoulders are where a cuirass's pauldrons are**: the
        // same box on the same arm. Under a cloak the pauldrons go and the
        // girdle stays -- the fur is what is on the shoulder, and two
        // boxes in one place fight for every pixel.
        let cloaked = outfit.worn_in(Slot::Shoulders) != BLOCK_AIR;
        for &t in trims_of(block) {
            if cloaked && slot == Slot::Chest && t.part == ARM_RIGHT {
                continue;
            }
            all.push((t, block));
            if t.paired {
                all.push((mirrored(t), block));
            }
        }
    }
    all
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
    /// How far each elbow is folded in `bones`, right then left: what the
    /// elbow's mitre is turned by (`Figure::mitred`). Nought for an arm laid
    /// straight by hand (`first_person_arm_figure_rolled`).
    fold: [f32; 2],
    pub rig: Rig,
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
        let fore = |side: Side| {
            let fold = rig.elbow[side.index()];
            upper(side) * about(elbow_pivot(side, fold), Quat::from_rotation_x(fold))
        };
        let thigh_turn = |side: Side| {
            let [flex, spread, turn] = rig.hip[side.index()];
            about(hip(side), Quat::from_rotation_y(-side.sign() * turn) * Quat::from_rotation_x(flex))
                * about(hip_edge(side), Quat::from_rotation_z(side.sign() * spread))
        };
        let thigh = thigh_turn;
        let shin = |side: Side| {
            thigh_turn(side)
                * about(knee(side), Quat::from_rotation_x(-rig.knee[side.index()]))
                * about(knee(side) * Vec3::new(1.0, 1.0, 0.0), Quat::from_rotation_z(-side.sign() * rig.shin_in[side.index()]))
        };
        let bones = std::array::from_fn(|i| match PARTS[i].bone {
            Bone::Torso => torso,
            Bone::Head => head,
            Bone::Upper(side) => upper(side),
            Bone::Fore(side) => fore(side),
            Bone::Thigh(side) => thigh(side),
            Bone::Shin(side) => shin(side),
        });
        Figure { root, turn: facing * incline, bones, fold: rig.elbow, rig: *rig }
    }

    /// Where a point of a part, at rest in model units, is drawn.
    pub fn place(&self, part: usize, unit: Vec3) -> Vec3 {
        self.root.transform_point3(self.bones[part].transform_point3(unit))
    }

    /// **Where a corner of a box is drawn**: `place`, but at the elbow the
    /// two halves of the arm are cut where they meet. `low..high` is the band
    /// of the part the corner is of, in units up from the feet.
    ///
    /// "Тут будто на последних кадрах проблема с рукавом": the top of a dig's
    /// wind-up, looked at from the eye seventy-five degrees down. The forearm
    /// turned as a rigid box about the back edge of the elbow, so its top
    /// front corner swung up *into* the upper arm, and the upper arm's bottom
    /// front corner stood down *into* the forearm. The two side faces lie in
    /// one plane, so where they overlapped the sleeve's won (`JOINT_INSET`):
    /// a notch of sleeve standing down into the bare forearm at the inside of
    /// the elbow, and a wedge of skin standing up beside the sleeve in front
    /// of it -- from above, the sleeve's edge stepped where the forearm went
    /// on. Past a right angle the forearm's top corner came out
    /// through the *back* of the upper arm, a skin-coloured tooth on the
    /// outside of the elbow -- and at the 132 degrees of a bow let go, most
    /// of the forearm's end with it.
    ///
    /// **Three things, by how far the elbow is folded:**
    ///
    /// * **To [`ELBOW_MITRE_FOLD`], a mitre.** Each half ends on the plane
    ///   halving the fold through the pivot: a corner in front of the pivot
    ///   that would stand past it is slid back along its own edge, along the
    ///   limb, onto it. The two meet on one plane -- the back of the elbow a
    ///   corner, the inside a crease, the sleeve's edge one straight line
    ///   across the joint -- and neither is in the other. A dig is all here.
    /// * **Past it, the mitre stops turning.** Each half is cut as it was at
    ///   that fold, and the two overlap inside the crease by what is left of
    ///   the fold; the upper arm's side wins there (`JOINT_INSET`, the
    ///   forearm a hair narrower), so the sleeve's edge is still the one
    ///   straight cut and not a corner. Turning on, the mitre left each half
    ///   a wedge as thin as the fold was tight -- 36 degrees of box at 108,
    ///   "лезвия" from the side at 90 and past (`the_elbow_at_every_fold`).
    ///   Held, every half keeps its whole depth across its middle.
    /// * **Past 120 degrees the pivot comes forward** (`elbow_pivot`), into
    ///   the arm, just far enough that the forearm's end stays inside the
    ///   upper arm's back instead of standing out through it. On the back
    ///   edge it cannot: two boxes four deep hinged there put the forearm's
    ///   whole front behind the upper arm by 150 degrees, and no cut of
    ///   either keeps both a box. What it costs: the fist of a fold that
    ///   tight is a little further forward than the back edge put it -- a
    ///   bow let go, for the instant it is let go -- and the outside of the
    ///   elbow opens a crease as deep as the pivot came in, 1.46 sixteenths
    ///   at 150, the two halves' ends meeting at the pivot like any box
    ///   figure's elbow. Never daylight through the arm: each half is closed.
    ///
    /// **Slid along the edge, not turned about the pivot.** The first mitre
    /// turned the joint's corners half the fold about the elbow, which is the
    /// same plane but not the same corners: the front corner left the arm's
    /// front face and went into the arm's middle, and past a hundred degrees
    /// each half was an arrowhead.
    ///
    /// Weighed and turned down:
    ///
    /// * *The pivot in the middle of the arm at every fold*, as most box
    ///   figures turn a joint: the outside of every bend, the dig's too, opens
    ///   the crease the back-edge pivot was put there to close (see the top
    ///   of this file), and every keyframe's fist moves.
    /// * *Closing that crease with the halves' backs run on to the mitre*:
    ///   at 150 degrees each would run a third of a block past the elbow, a
    ///   spike longer than the forearm; and run on only as far as the pivot
    ///   came in, toward the mitre, the forearm's back leaned in far enough
    ///   to let the sleeve's front corner out through it.
    /// * *A cap over the elbow*, a short box between the two halves: tried on
    ///   the eye's own arms and taken out ("руки смятые") -- boxes at three
    ///   angles with bright wedges where each stood out of the next; and over
    ///   the back of a 130-degree elbow it would have to stand two sixteenths
    ///   proud of the arm to hide the tooth.
    /// * *A sleeve a little longer and wider than the forearm*, as the
    ///   Minecraft animation mods hide the seam under the jacket's outer
    ///   layer: a garment here is a band of the body and not a shell over it
    ///   (see `covers`) -- a shell was off the texel grid and fought the
    ///   body's own faces -- and a bare arm has no sleeve to hide anything
    ///   under.
    /// * *Bending the eye's arms less*: the owner's picture is the eye's, but
    ///   the fault is the figure's and everybody else sees it on every blow;
    ///   and a first-person fix that depends on the look is the patchwork the
    ///   first person was rebuilt to be rid of.
    ///
    /// Straight, nothing is past anything, and a figure standing still is
    /// drawn exactly as it was; to 120 degrees -- every fold the game holds,
    /// a drawn bow's too -- every bone is what it was, so the fist, what it
    /// holds and every keyframe stand where they stood.
    ///
    /// **One band an arm.** A corner slid along its edge is right for the
    /// band at the elbow; a band above it, cut across its near end and its
    /// front, would need a fifth corner, and without it would open a sliver.
    /// No garment cuts an arm into bands today, and
    /// `the_elbow_is_one_bent_limb_at_every_fold` says so for every one there
    /// is.
    ///
    /// Not the knee: the shin turns about a second axis under it
    /// (`Rig::shin_in`), so no one plane halves the turn; and nothing worn
    /// ends at the knee the way a sleeve ends at the elbow -- leggings cover
    /// both halves -- so a fold there shows no edge. `JOINT_INSET` still
    /// settles it.
    pub(crate) fn place_corner(&self, part: usize, unit: Vec3, low: f32, high: f32) -> Vec3 {
        let (side, upper) = match PARTS[part].bone {
            Bone::Upper(side) => (side, true),
            Bone::Fore(side) => (side, false),
            _ => return self.place(part, unit),
        };
        // A fold back past straight is drawn as the boxes are.
        let fold = self.fold[side.index()].max(0.0);
        let pivot = elbow_pivot(side, fold);
        // In the half's own terms: along it away from the elbow's plane, and
        // in front of the pivot.
        let away = |y: f32| if upper { y - pivot.y } else { pivot.y - y };
        let (along, ahead) = (away(unit.y), pivot.z - unit.z);
        // The mitre, as a slope: how far along the limb from the elbow's
        // plane it is, for each unit in front of the pivot.
        let mitre = ahead.max(0.0) * (0.5 * fold.min(ELBOW_MITRE_FOLD)).tan();
        if along >= mitre {
            return self.place(part, unit);
        }
        // Past it: slid along the limb onto it, and never past the band's
        // far end.
        let along = mitre.min(away(if upper { high } else { low }));
        let y = if upper { pivot.y + along } else { pivot.y - along };
        self.place(part, Vec3::new(unit.x, y, unit.z))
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
    // Pose the eight actual corners once. Adjacent faces and stacked
    // sleeve bands must meet at the same endpoint, not a reconstructed
    // `min + (max - min)` that can round to the other side of a sample.
    let mut points = [None; 8];
    for (face_index, face) in faces().iter().enumerate().filter(|&(face_index, _)| keep(face_index)) {
        let [rx, ry, rw, rh] = sheet(face_index);
        let [u0, u1] = crate::engine::item_model::face_uv_span(rx, rx + rw);
        let [v0, v1] = crate::engine::item_model::face_uv_span(ry, ry + rh);
        let base = vertices.len() as u32;
        let corners: [[f32; 3]; 4] = std::array::from_fn(|slot| {
            let c = face.corners[slot];
            let i = c[0] as usize + 2 * c[1] as usize + 4 * c[2] as usize;
            *points[i].get_or_insert_with(|| placed(Vec3::new(
                if i & 1 == 0 { min[0] } else { max[0] },
                if i & 2 == 0 { min[1] } else { max[1] },
                if i & 4 == 0 { min[2] } else { max[2] },
            )).to_array())
        });
        let normal = face_normal(&corners);
        for (slot, corner) in face.corners.iter().enumerate() {
            let [u, v] = face_uv(face_index, *corner);
            vertices.push(ActorVertex {
                position: corners[slot],
                color: tint,
                normal,
                uv: [(if u == 0.0 { u0 } else { u1 }) / SHEET_WIDTH, (if v == 0.0 { v0 } else { v1 }) / SHEET_HEIGHT],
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
    // Both layers, the outer first: where a cuirass and the shirt under it
    // both cover a band the cuirass is what is seen, and where the cuirass
    // stops -- it has no sleeves -- the shirt is.
    let layer = |pick: &dyn Fn(Slot) -> BlockId| -> Vec<(f32, f32, BlockId)> {
        covers()
            .iter()
            .filter(|(index, ..)| *index == part)
            .filter_map(|&(_, slot, a, b)| {
                let block = pick(slot);
                (block != BLOCK_AIR && draws_band(block) && covers_part(block, part))
                    .then_some((a.max(low), b.min(high), block))
            })
            .collect()
    };
    let over = layer(&|slot| outfit.worn_in(slot));
    let under = layer(&|slot| outfit.under_in(slot));
    for &(a, b, _) in over.iter().chain(&under) {
        cuts.push(a);
        cuts.push(b);
    }
    cuts.sort_by(|a, b| a.total_cmp(b));
    cuts.dedup();
    cuts.windows(2)
        .map(|pair| {
            let middle = (pair[0] + pair[1]) * 0.5;
            let cover = over
                .iter()
                .chain(&under)
                .find(|&&(a, b, _)| middle > a && middle < b)
                .map(|&(_, _, block)| block);
            (pair[0], pair[1], cover)
        })
        .collect()
}

/// **Whether a garment covers this part of the band its slot covers.** A
/// cuirass is a shell round the trunk with no sleeves, so a shirt under it
/// shows on the arms; a greave is a plate on the shin, so trousers under it
/// show on the thigh. Everything else covers its slot's whole band.
fn covers_part(block: BlockId, part: usize) -> bool {
    use primitive_shared::types as t;
    match t::block_kind(block) {
        t::BLOCK_BRONZE_CUIRASS | t::BLOCK_IRON_CUIRASS => !matches!(part, ARM_RIGHT | ARM_LEFT),
        t::BLOCK_BRONZE_GREAVES | t::BLOCK_IRON_GREAVES => !matches!(part, LEG_RIGHT | LEG_LEFT),
        _ => true,
    }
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
    append_figure_parts(&Figure::new(pose, rig, feet), pose, tint, |_, _| true, vertices, indices);
}

/// The rucksack's number, for `append_figure_parts`' `keep`: after every part.
const PACK: usize = PART_COUNT;

/// `append_rigged` through a figure already posed, keeping only the faces
/// `keep(part, face)` says -- `PACK` for the rucksack's.
///
/// Every box whole. A part used to be cut column by column along a
/// slanting plane, for the top of the chest the eye saw (`chest_cut`, gone
/// with the rest of that body: see `own_body`); a body drawn as everybody
/// else's has nothing cut.
fn append_figure_parts(
    figure: &Figure,
    pose: &Pose,
    tint: [f32; 3],
    keep: impl Fn(usize, usize) -> bool,
    vertices: &mut Vec<ActorVertex>,
    indices: &mut Vec<u32>,
) {
    let skin = skin_layer(pose.skin);
    for (index, part) in PARTS.iter().enumerate() {
        let inset = joint_inset(part);
        let (x0, x1) = (part.at[0] - part.size[0] * 0.5 + inset, part.at[0] + part.size[0] * 0.5 - inset);
        let (z0, z1) = (part.at[2] - part.size[2] * 0.5, part.at[2] + part.size[2] * 0.5);
        let limb_top = limb_top(part);
        for (low, high, cover) in bands(index, &pose.outfit) {
            let band = ((limb_top - high) / part.limb[1], (limb_top - low) / part.limb[1]);
            let layer = cover.map_or(skin, garment_layer);
            push_box(
                |unit| figure.place_corner(index, unit, low, high),
                [x0, low, z0],
                [x1, high, z1],
                |face| band_net(part.sheet, part.limb, face, band),
                |face| keep(index, face),
                layer,
                tint,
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
            garment_layer(primitive_shared::types::BLOCK_RUCKSACK),
            tint,
            vertices,
            indices,
        );
    }
    // **The pieces standing off the body, last**: after the pack, so a bare
    // figure and a packed one are still the boxes the tests count by.
    for (t, block) in worn_trims(&pose.outfit) {
        let host = if t.behind { PACK } else { t.part };
        push_box(
            |unit| figure.place(t.part, unit),
            t.min,
            t.max,
            |face| trim_net(&t, face),
            |face| keep(host, face),
            garment_layer(block),
            tint,
            vertices,
            indices,
        );
    }
}

// ---- the player's own body, from inside it ----

/// **The player's own body, as the eye inside it sees it**: the figure
/// everybody else sees, in the pose everybody else sees, less the head --
/// and less the arms while the eye's own arms are on the screen
/// (`own_body::OwnBody::screen_hands`), so there is never a second pair.
///
/// `feet` is where the body is drawn from, already stood back from the
/// collider (`own_body::OwnBody::drawn_feet`).
///
/// Not the head, because the eye is in it: its faces would be a wall a
/// hair past the near plane, seen from inside and culled to nothing or
/// drawn over the whole view. What is worn on the head goes with it. With
/// the head gone the top of the chest is the top of a closed box -- the
/// shoulders, which a look straight down finds at the bottom of the frame
/// as a person finds their own -- never an opening into the figure.
///
/// `left_out` is a bit a part -- the pack at `PART_COUNT` -- of what is not
/// drawn at all, whole box and all that is worn on it: what the eye's body
/// has in a wall (`own_body::OwnBody::leave_out_the_buried`).
pub fn append_first_person(
    pose: &Pose,
    rig: &Rig,
    feet: Vec3,
    arms: bool,
    left_out: u32,
    vertices: &mut Vec<ActorVertex>,
    indices: &mut Vec<u32>,
) {
    let figure = Figure::new(pose, rig, feet);
    let keep = |part: usize, _face: usize| {
        left_out & (1 << part) == 0
            && match PARTS.get(part).map(|p| p.bone) {
                Some(Bone::Head) => false,
                Some(Bone::Upper(_) | Bone::Fore(_)) => arms,
                _ => true,
            }
    };
    // White, for `build_actor_mesh_into`'s reason: the skin is drawn as it is.
    append_figure_parts(&figure, pose, [1.0, 1.0, 1.0], keep, vertices, indices);
}

/// **The eight corners of the torso, posed**, for a figure stood at `feet`:
/// the one box no stride swings, which the tests hold still under the eye
/// through a blow and against a wall (`own_body::OwnBody::drawn_torso`) --
/// and the one a sleeper's own figure is laid in the bed by
/// (`own_body::lying_place`).
pub(crate) fn torso_corners(pose: &Pose, rig: &Rig, feet: Vec3) -> [Vec3; 8] {
    let torso = &PARTS[TORSO];
    let figure = Figure::new(pose, rig, feet);
    std::array::from_fn(|i| {
        let half = |bit: usize, axis: usize| torso.size[axis] * if i & (1 << bit) == 0 { -0.5 } else { 0.5 };
        figure.place(TORSO, Vec3::new(torso.at[0] + half(0, 0), torso.at[1] + half(1, 1), torso.at[2] + half(2, 2)))
    })
}

/// **Every box `append_first_person` can draw, with the part it is left out
/// by**, for a figure stood at `feet`: each part but the head whole (a
/// garment's bands are slices of their part, inside it), the pack, and each
/// piece standing off the body (`worn_trims`) under the part its faces are
/// kept by -- the pack for what is slung behind. Eight corners a box, bit 0
/// across it, bit 1 up it, bit 2 along it, as `torso_corners` gives them.
/// What `own_body::OwnBody::leave_out_the_buried` asks the walls about.
pub(crate) fn first_person_boxes(pose: &Pose, rig: &Rig, feet: Vec3) -> Vec<(usize, [Vec3; 8])> {
    let figure = Figure::new(pose, rig, feet);
    let corners = |part: usize, min: [f32; 3], max: [f32; 3]| -> [Vec3; 8] {
        std::array::from_fn(|i| {
            let pick = |bit: usize, axis: usize| if i & (1 << bit) == 0 { min[axis] } else { max[axis] };
            figure.place(part, Vec3::new(pick(0, 0), pick(1, 1), pick(2, 2)))
        })
    };
    let mut boxes = Vec::new();
    for (index, part) in PARTS.iter().enumerate() {
        if part.bone == Bone::Head {
            continue;
        }
        let min = std::array::from_fn(|a| part.at[a] - part.size[a] * 0.5);
        let max = std::array::from_fn(|a| part.at[a] + part.size[a] * 0.5);
        boxes.push((index, corners(index, min, max)));
    }
    if pose.outfit.worn_in(Slot::Back) != BLOCK_AIR {
        let (min, max) = pack_box(&pose.outfit);
        boxes.push((PACK, corners(TORSO, min, max)));
    }
    for (t, _) in worn_trims(&pose.outfit) {
        let host = if t.behind { PACK } else { t.part };
        if host != HEAD {
            boxes.push((host, corners(t.part, t.min, t.max)));
        }
    }
    boxes
}

/// **The middle of the chest's top front edge, posed**, for a figure stood
/// at `feet`: the edge a look straight down meets first, which the eye's
/// own body is stood back by (`own_body::OwnBody::drawn_feet`). Posed,
/// because a run leans it forward and a crouch lowers it.
pub(crate) fn neck_front(pose: &Pose, rig: &Rig, feet: Vec3) -> Vec3 {
    let torso = &PARTS[TORSO];
    let edge = Vec3::new(torso.at[0], torso.at[1] + torso.size[1] * 0.5, torso.at[2] - torso.size[2] * 0.5);
    Figure::new(pose, rig, feet).place(TORSO, edge)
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
#[cfg(test)]
pub(crate) fn first_person_arm_figure(pose: &Pose, rig: &Rig, feet: Vec3, fists: [Option<Vec3>; 2]) -> Figure {
    first_person_arm_figure_rolled(pose, rig, feet, fists, [0.0; 2])
}

/// `first_person_arm_figure`, each reaching arm then **rolled about its own
/// length** by `rolls` (radians, right then left) from knuckles-up: the
/// forearm turning over, which is how an arm with no wrist drawn turns an
/// axe's edge onto the wood (`keyframes::Reach::roll`). A roll is a turn of
/// the whole box about its own line, so what is in the fist turns with it
/// and the arm stays where it was.
pub(crate) fn first_person_arm_figure_rolled(pose: &Pose, rig: &Rig, feet: Vec3, fists: [Option<Vec3>; 2], rolls: [f32; 2]) -> Figure {
    let mut figure = Figure::new(pose, rig, feet);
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
                let aim = (to_model.transform_point3(fist) - pivot).try_normalize().unwrap_or(along);
                Quat::from_axis_angle(aim, -rolls[side.index()]) * arm_turn(along, aim)
            }
            None => Quat::from_rotation_x(ARM_HANG),
        };
        // **One bone for both halves**: the forearm rides the upper arm
        // unbent, so what is held in its fist is at the one box's end.
        let bone = torso * about(pivot, turn);
        figure.bones[upper] = bone;
        figure.bones[fore] = bone;
        figure.fold[side.index()] = 0.0;
    }
    figure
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

/// **How thick the arms the eye sees are**, as a share of the figure's
/// arm's section: "немного уменьши руки". Seen from inside, an arm a
/// tenth of a block from the eye fills the corner of the frame however its
/// figure is drawn from outside; thinned about its own middle, the fist and
/// what it holds stay where they are and the arm is a fifth less of the
/// picture. Its length is not touched: the shoulder end has to stay off
/// the frame (`the_arms_come_into_the_frame_whole_from_off_its_edges`).
pub(crate) const EYE_ARM_THIN: f32 = 0.82;

/// **How far the eye's arm runs on past its shoulder**, in blocks: the box
/// is longer at the shoulder end than the figure's arm is, in the top
/// band's sleeve. That end is behind the eye at rest and through a blow;
/// carried down to the figure's fist as the look goes down
/// (`own_body::HANDOFF`) and swung to the mouth on the way, it came round in
/// front of the eye and showed in the bottom of the frame as a cut box end.
/// Run on, what shows there is more arm.
const EYE_ARM_PAST_SHOULDER: f32 = 0.5;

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
        // The shoulder end run on past the shoulder (`EYE_ARM_PAST_SHOULDER`),
        // in the top band's own sleeve.
        if let Some(&(part, _, high, cover)) = cut.iter().find(|b| b.2 >= top) {
            cut.push((part, high, high + EYE_ARM_PAST_SHOULDER / SCALE, cover));
        }
        let top = top + EYE_ARM_PAST_SHOULDER / SCALE;
        for (part, low, high, cover) in cut {
            let p = &PARTS[part];
            let limb_top = limb_top(p);
            // Past the limb's top -- the run-on -- the top row of the
            // sleeve, drawn down it.
            let band = (((limb_top - high) / p.limb[1]).max(0.0), ((limb_top - low) / p.limb[1]).max(0.0));
            let layer = cover.map_or(skin, garment_layer);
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
                [1.0; 3],
                vertices,
                indices,
            );
        }
    }
}

/// **The box `append_straight_arms` draws for one arm**, as the transform
/// from the caller's space into the arm's own model units and the box's two
/// corners there: what a held thing is kept out of
/// (`own_body::seat_out_of_the_arm`).
pub(crate) fn eye_arm_box(figure: &Figure, side: Side) -> (Mat4, Vec3, Vec3) {
    let (upper, fore) = if side == Side::Right { (ARM_RIGHT, FOREARM_RIGHT) } else { (ARM_LEFT, FOREARM_LEFT) };
    let section = &PARTS[upper];
    let half = |axis: usize| section.size[axis] * 0.5 * EYE_ARM_THIN;
    // Clothing subdivides the two boxes; it never changes their extents.
    let limb = &PARTS[fore];
    let top = (section.at[1] + section.size[1] * 0.5).max(limb.at[1] + limb.size[1] * 0.5) + EYE_ARM_PAST_SHOULDER / SCALE;
    let end = (section.at[1] - section.size[1] * 0.5).min(limb.at[1] - limb.size[1] * 0.5);
    let to_unit = (figure.root * figure.bones[upper]).inverse();
    (to_unit, Vec3::new(section.at[0] - half(0), end, section.at[2] - half(2)), Vec3::new(section.at[0] + half(0), top, section.at[2] + half(2)))
}

/// Where the first-person arms' figure's shoulders are, right then left,
/// in the caller's space, for a figure stood at `feet`: what each
/// view-model arm is stood from (`OwnBody::build_hands_into`).
pub(crate) fn first_person_shoulders(pose: &Pose, rig: &Rig, feet: Vec3) -> [Vec3; 2] {
    let figure = Figure::new(pose, rig, feet);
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
    layers: &FaceLayers,
    lit: (u8, u8),
    textures: &crate::engine::texture::TextureManager,
    item_vertices: &mut Vec<ItemVertex>,
    item_indices: &mut Vec<u32>,
) -> Option<Vec3> {
    let parts = textures.bow_parts(block)?;
    let (frame, span) = bow_at_the_eye_frame(parts, grip, ahead, up, height);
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
///
/// **The elbow too, past its mitre.** To 70 degrees the forearm meets the
/// upper arm on one plane and nothing is shared; past it the two overlap
/// inside the crease (`Figure::place_corner`), and there the sleeve's side
/// must be the one seen.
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

/// **How a haft is held, in the holder's own frame at rest** -- x to the
/// right, y up, z back, as the view model's space is: the haft stands up
/// out of the fist, a little to the left and a little away, as the sword in
/// the owner's picture of a first-person arm does; and its head points
/// forward and a little left, the blade away from the holder, the flat of it
/// to their eye ("остриём чуть влево").
///
/// **One hold for both fists that draw it.** The screen's fist lays these
/// straight into the view model (`own_body`); the figure's -- everybody
/// else's view, and the eye's past thirty degrees down -- has them carried
/// into its fist's own frame (`haft_in_fist`): the same grip, the same size,
/// the head forward and the flat of the blade to the holder's left, tipped
/// forward as a whole by `FIGURE_HAFT_TIP` as its arm rests
/// (`player_pose::haft_carry_wrist`). The figure had a
/// hold of its own: the haft fifty degrees forward of the forearm, laid
/// level ahead of a let-down arm, and the head off its far end standing up
/// -- the blade to the sky -- so that the screen's axe and the one the eye
/// saw in the figure's fist, looking down, were a quarter turn apart and
/// the head on opposite sides: "старая рука хороша и правильная, а новая
/// неправильна. Топор в ней держится не так, как в обычной".
pub(crate) const HAFT_UP: Vec3 = Vec3::new(-0.22, 1.0, -0.30);
pub(crate) const HEAD_WAY: Vec3 = Vec3::new(-0.45, 0.0, -1.0);
/// **A spear is carried pointing forward and up**, and driven level along
/// the look (`SPEAR_DRIVEN`) as the thrust goes out -- in the holder's own
/// frame, as `HAFT_UP`; its picture's top edge up.
///
/// **Straight ahead of the right fist, not in towards the middle.** It
/// leaned a fifth of a radian to the left, which a spear a block long could
/// afford; at two (`throwing::SPEAR_LENGTH`) the head crossed in front of the
/// holder's own face seen from the front, and in the eye's fist it stood
/// over the crosshair, on whatever was being aimed at.
pub(crate) const SPEAR_CARRIED: Vec3 = Vec3::new(0.0, 0.65, -1.0);
pub(crate) const SPEAR_DRIVEN: Vec3 = Vec3::new(-0.24, 0.20, -1.0);
/// **A spear drawn back to be thrown lies along the look**, its point a
/// little up and a little in towards the line of sight from the right
/// shoulder it is carried over: the way it will fly (`throwing::SPEAR_SPEED`
/// sends it along the aim).
pub(crate) const SPEAR_AIMED: Vec3 = Vec3::new(-0.03, 0.10, -1.0);

/// **How much further forward the figure carries a haft than the eye's
/// fist does**, in radians: the eye's own hold tipped forward about the
/// fist as a whole, nothing in it changed. Drawn exactly as the view model
/// holds it, the axe stood upright out of a fist under the figure's own
/// eye, and looking down at sixty degrees the head was a black wall across
/// half the frame and in the eye itself. The view model's fist is two
/// thirds of a block out in front of the eye; the figure's is at its hip.
/// Tipped this far the head is out ahead of the face at the height of the
/// chest, forward and up from the fist, the blade leading.
pub(crate) const FIGURE_HAFT_TIP: f32 = 0.7;

/// The haft's angle in the eye's fist (`HAFT_UP`), from straight down swung
/// forward, in the body's side plane.
fn eye_haft_angle() -> f32 {
    (-HAFT_UP.z).atan2(-HAFT_UP.y)
}

/// **The figure's haft's angle at rest**, from straight down swung forward:
/// the eye's tipped by `FIGURE_HAFT_TIP`. What a resting arm carrying a
/// haft is posed for (`player_pose::upper_body`).
pub(crate) fn haft_carried() -> f32 {
    eye_haft_angle() - FIGURE_HAFT_TIP
}

/// **`HAFT_UP` and `HEAD_WAY` in a fist's own frame** (`fist_frame`): turned
/// back by the angle the haft's own offset in the fist
/// (`player_pose::HAFT_OFFSET`) leaves the forearm and the wrist at in the
/// eye's hold -- so a figure resting at `haft_carried` holds the view
/// model's haft tipped by `FIGURE_HAFT_TIP` and by nothing else, the haft
/// stays at the angle `player_pose` measures blows by (`haft_angle`), and a
/// blow, which turns the forearm and the wrist, turns what is in the fist
/// with them. In the left fist, mirrored across the body.
fn haft_in_fist(side: Side) -> (Vec3, Vec3) {
    let back = Mat3::from_rotation_x(crate::logic::player_pose::HAFT_OFFSET - eye_haft_angle());
    let mirror = if side == Side::Left { Vec3::new(-1.0, 1.0, 1.0) } else { Vec3::ONE };
    (back * (HAFT_UP * mirror), back * (HEAD_WAY * mirror))
}

/// **How a rod is held**: by the very end of its butt, far longer than a
/// tool, and square to the forearm -- which is carried forward and up, so the
/// rod stands out over the water at about forty degrees and its line hangs
/// from a tip over the fisher's head.
const ROD_RISE: f32 = 0.0;
const ROD_GRIP: f32 = 0.06;
const ROD_LENGTH: f32 = 1.6;


// A thing in the palm and a block are held by the eye's hold in both fists
// (`in_the_fist`): the locator `held block right` in `player.bbmodel` is
// what the figure held a block by before; `palm right` is where a thing in
// the palm's middle is (`palm_in_fist`).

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

pub(crate) fn compact_material(block: BlockId) -> bool {
    use primitive_shared::types as t;
    matches!(t::block_kind(block), t::BLOCK_CLAY | t::BLOCK_HANDFUL_CLAY | t::BLOCK_IRON_BLOOM)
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
    held_sprite_transform_on(&Figure::new(pose, rig, feet - origin), pose, grip, model)
}

/// **Who a drawn bow is drawn for**: anybody watching the holder. The
/// holder's own eye has its own bow (`append_bow_at_the_eye`); what is left
/// is the one way everybody else sees it, kept a type so a second viewer is
/// one constant and not a fork of the arithmetic. A drawn bow is sized
/// against a body (`ARCHER_DRAW`), which held out at the eye's own arm's
/// length is a stave taller than the frame.
///
/// It said which way a tool's face looked, and how far a haft leaned, as
/// well: a tool was laid with its face to the holder's right for everybody
/// else and turned to the eye for the eye. Both fists hold a tool one way
/// now (`HAFT_UP`), the eye's -- seen from beside, the flat of an axe's
/// blade is to the holder's left, as it is to a woodsman's eye.
#[derive(Debug, Clone, Copy)]
pub(crate) struct HeldFor {
    /// A drawn bow's size, as a share of the body-sized one.
    pub bow_size: f32,
    /// How far a drawn bow's top leans out of the body's upright, in
    /// radians to the archer's left: seen from the eye behind the string a
    /// bow upright is its own edge, a stick; leaned, its belly and string
    /// open into the bow they are.
    pub bow_cant: f32,
}

impl HeldFor {
    pub const OTHERS: HeldFor = HeldFor { bow_size: 1.0, bow_cant: 0.0 };
}

/// `held_sprite_transform` in a figure already posed -- the player's own,
/// whose arms reach for what the eye sees them hold
/// (`first_person_arm_figure`).
///
/// **A haft and a spear are laid by the eye's own arithmetic**
/// (`eye_held_transform`): gripped at the model's grip, at the eye's size
/// (`EYE_ITEM_SCALE`), turned as the eye's fist turns it (`HAFT_UP`) -- in
/// the fist's frame for a haft, in the body's for a spear. It stretched
/// every haft to one length (`HAFT_LENGTH`, 0.72 of a block) and a spear to
/// 1.7: a knife as long as an axe, and a spear in the figure's fist, seen
/// from its own eye looking down, a pole across half the frame.
pub(crate) fn held_sprite_transform_on(figure: &Figure, pose: &Pose, grip: Grip, model: &crate::engine::item_model::ItemModel) -> Mat4 {
    let (low, high) = model.drawn_box();
    let (low, high) = (Vec3::new(low[0], low[1], 0.0), Vec3::new(high[0], high[1], 0.0));
    // The drawing's own long axis, butt (bottom left) to head (top right):
    // how every tool and spear in the pack is drawn.
    let drawn = high - low;
    let length = drawn.length().max(1.0 / 16.0);
    match grip {
        Grip::Haft => {
            // **A bow is carried in the left fist**, the hand that will
            // hold it out, as the eye carries it: it used to be in the
            // right like an axe and change hands the moment it was drawn.
            let side = if primitive_shared::arms::is_bow(pose.outfit.holding) { Side::Left } else { Side::Right };
            let (along, across) = haft_in_fist(side);
            fist_frame(figure, side) * eye_held_transform(model, Grip::Haft, Vec3::ZERO, along, across)
        }
        Grip::Spear => {
            // Levelled as the thrust comes up to its point, and carried
            // high again as the arm comes home -- in the body's frame, not
            // the arm's: an arm that turned a spear with it would thrust it
            // at the sky.
            let driving = match pose.arm {
                Some(Arm::Thrust(t)) => held_up(t),
                _ => 0.0,
            };
            // ...and laid along the look over the shoulder as it is drawn
            // back to be thrown (`Arm::Poise`), and through the throw.
            let aiming = match pose.arm {
                Some(Arm::Poise(raised)) => raised.clamp(0.0, 1.0),
                Some(Arm::Hurl(_)) => 1.0,
                _ => 0.0,
            };
            let along = SPEAR_CARRIED.normalize().lerp(SPEAR_DRIVEN.normalize(), driving).lerp(SPEAR_AIMED.normalize(), aiming);
            let hand = figure.place(FOREARM_RIGHT, fist_local(Side::Right));
            Mat4::from_translation(hand) * Mat4::from_quat(figure.body_turn()) * eye_held_transform(model, Grip::Spear, Vec3::ZERO, along, Vec3::Y)
        }
        Grip::Rod => {
            let along = Vec3::new(0.0, ROD_RISE.sin(), -ROD_RISE.cos());
            // The rod keeps its share: it is held by the very end of
            // whatever is drawn, which no locator could say better. Its
            // face to the figure's right, so the side a right-handed rod is
            // watched from shows it as it was drawn.
            fist_frame(figure, Side::Right)
                * laid_along(drawn, along, Vec3::X)
                * Mat4::from_scale(Vec3::splat(ROD_LENGTH / length))
                * Mat4::from_translation(-(low + drawn * ROD_GRIP))
        }
        Grip::Palm | Grip::Block => {
            // **The eye's own hold, carried into the fist** (`in_the_fist`):
            // its face to the holder's eye (`palm_at_rest`), its middle in
            // the fingers (`palm_in_fist`).
            let (along, across) = palm_at_rest(pose.outfit.holding);
            let seat = fist_frame(figure, Side::Right)
                * Mat4::from_translation(palm_in_fist())
                * in_the_fist(pose.outfit.holding);
            let scale = if compact_material(pose.outfit.holding) { MATERIAL_SCALE } else { 1.0 };
            seat * Mat4::from_scale(Vec3::splat(scale))
                * eye_held_transform(model, Grip::Palm, -along * palm_middle(model), along, across)
        }
    }
}

/// **How a thing in the palm and a block stand in the eye's fist**, in the
/// holder's own frame at rest (x right, y up, z back, as `HAFT_UP`): upright
/// over the knuckles, a little back towards the eye, a palm thing's face to
/// it and a block turned a little to show two of its sides. One hold for
/// both fists, as the haft's is: the figure's has these carried into its
/// fist's frame (`in_the_fist`).
pub(crate) const EYE_PALM_UP: Vec3 = Vec3::new(0.0, 1.0, 0.25);
pub(crate) const EYE_PALM_ACROSS: Vec3 = Vec3::new(1.0, 0.0, 0.35);
pub(crate) const EYE_BLOCK_UP: Vec3 = Vec3::Y;
pub(crate) const EYE_BLOCK_ACROSS: Vec3 = Vec3::new(1.0, 0.0, -0.75);

/// **The holder's frame at rest, seen from the right fist's own**: the turn
/// that lays the eye's hold (`EYE_PALM_UP`, `EYE_BLOCK_UP`) in the fist of a
/// figure standing still with `held` -- the forearm carried forward
/// (`player_pose::upper_body`) -- so that at rest the figure's thing stands
/// exactly as the eye's does, and any turn of the forearm or the wrist after
/// that turns it with the fist.
///
/// "Камень в руке крутится как попало, частично внутри руки". The figure
/// had a hold of its own for a thing in the palm -- standing on the fist's
/// side, its face turned out to the right and forward for somebody watching
/// -- a quarter turn off the eye's, which shows its face to the eye. Looking
/// down from ten degrees to forty, where the screen's fist carries what it
/// holds to the figure's (`own_body::HANDOFF`), the pebble turned through
/// that quarter turn in the screen's fist, edge on by thirty degrees and in
/// through the arm holding it by forty; a block, which the figure held out
/// square in front of the knuckles, turned a third of one. The haft had
/// been given one hold for both fists for the same report about an axe
/// (`HAFT_UP`); the palm and the block had not. Weighed:
///
/// * *The turn taken later in the hand-over*: the same quarter turn, faster.
/// * *The screen's hold turned to the figure's*: a pebble seen edge on at
///   every look, which is what the owner sent back.
/// * **The eye's hold in both fists** (chosen): the thing turns between the
///   two only by what the look and the figure's arm do -- the look's own
///   tilt, and the arm's swing -- the way an axe does.
fn in_the_fist(held: BlockId) -> Mat4 {
    let (fist, to_holder) = fist_at_rest(held);
    let (_, turn, _) = fist.to_scale_rotation_translation();
    Mat4::from_quat((to_holder * turn).inverse())
}

/// The right fist's frame of a figure standing still with `held`, at its
/// feet facing +x, and the turn from the world into the holder's own frame.
fn fist_at_rest(held: BlockId) -> (Mat4, Quat) {
    let pose = Pose { posture: Posture::Standing, outfit: Outfit { holding: held, ..Outfit::BARE }, ..Pose::default() };
    let figure = Figure::new(&pose, &crate::logic::player_pose::rig(&pose), Vec3::ZERO);
    (fist_frame(&figure, Side::Right), figure.body_turn().inverse())
}

/// **How a thing in the palm stands in a figure's fist at rest**, in the
/// holder's frame: its face to the holder's own eye, its top away from it
/// -- the eye's hold (`EYE_PALM_UP`), which shows the thing's face to the
/// eye, where the eye sees it from. The screen's fist is out in front of the
/// eye, so its face is to the back and its top up; the figure's is under
/// the eye at the hip, so its face is up and its top forward.
///
/// The eye's hold *as it stands* (`EYE_PALM_UP`, upright) put in the
/// figure's fist was a plate stood on end under the eye, which a look down
/// sees edge on: the pebble turned to a sliver as the look came down to the
/// figure's fist, and the last of the turn took it into the screen's arm.
fn palm_at_rest(held: BlockId) -> (Vec3, Vec3) {
    let (fist, to_holder) = fist_at_rest(held);
    let at = to_holder * fist.transform_point3(palm_in_fist());
    let face = (Vec3::Y * primitive_shared::geometry::EYE_HEIGHT - at).normalize_or(Vec3::Z);
    let forward = Vec3::NEG_Z;
    let top = (forward - face * forward.dot(face)).normalize_or(Vec3::Y);
    (top, top.cross(face))
}

/// **Where in a figure's fist the middle of a thing in the palm is**, in
/// blocks in the fist's own frame (`fist_frame`): the locator `palm right`
/// in `player.bbmodel`, half a sixteenth short of the hand's end on the face the
/// knuckles look out of -- where the fingers close over it.
///
/// "Выглядит как будто камень в кисти": looking down at the figure's fist, a
/// pebble lay across the back of the wrist and on the skin of the forearm,
/// and the fist at the end of the arm was empty. The hold stood the
/// drawing's *foot* on the fist's middle -- the fist's frame is on the
/// forearm's centre line, a sixteenth and a half up from its end -- and
/// lifted it half the forearm's depth towards the eye to clear the box. But
/// a carried forearm points forward and *down*, half a right angle under
/// the level, and the drawing lies near level, face up: started from the
/// middle of the hand and lifted, it ran back along the arm nearly three
/// sixteenths, half a sixteenth past the wrist, its middle three quarters
/// of a sixteenth off the knuckles -- the eye above saw it on the arm.
///
/// Weighed:
///
/// * *Its middle on the fist's middle*, the drawing in the hand. Inside a
///   box four deep it is all inside but two slivers out of the sides: a
///   fist with nothing in it, which is what the lift was put in for.
/// * *Its middle on the end of the hand.* The hand points down, so the
///   knuckles' edge stands out over its end: seen from above, the front
///   half is under the knuckles and the back half in the hand.
/// * **Its middle on that edge, the palm's locator** (chosen): the half
///   ahead of the knuckles stands out of the fist in front of them, the
///   half behind is in the fingers, and none of it reaches the wrist.
fn palm_in_fist() -> Vec3 {
    Vec3::from(figure_file().palm) * SCALE
}

/// How far along `along` a thing in the palm's middle is from the point
/// `eye_held_transform` stands its foot on, in blocks: what puts its middle,
/// and not its foot, on `palm_in_fist`.
fn palm_middle(model: &crate::engine::item_model::ItemModel) -> f32 {
    let (low, high) = model.drawn_box();
    EYE_PALM_LIFT + (high[1] - low[1]) * EYE_PALM_SCALE * 0.5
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
const MATERIAL_SCALE: f32 = 0.232 / EYE_BLOCK;
///
/// **A thing in the palm stands on the knuckles, its drawing's foot just
/// into them** -- not its middle on the fist, which put the lower half of a
/// handful of pebbles inside the end of the arm ("частично внутри руки").
const EYE_PALM_LIFT: f32 = 0.03;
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
/// the eye's own terms (`HAFT_UP`).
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
                * Mat4::from_translation(-Vec3::new((low.x + high.x) * 0.5, low.y, 0.0))
        }
        _ => {
            let held = match (grip, model.grip) {
                (Grip::Haft | Grip::Spear, Some(at)) => Vec3::from(at),
                _ => low + drawn * EYE_HAFT_SHARE,
            };
            let d = drawn.normalize_or_zero();
            let picture = Mat3::from_cols(d, Vec3::new(-d.y, d.x, 0.0), Vec3::Z);
            let turn = Mat3::from_cols(along, across, along.cross(across)) * picture.transpose();
            // **A spear is two metres whoever holds it** (`item_model::spear_scale`);
            // at the texels' size it was a block, shorter than the arm's span.
            let scale = if grip == Grip::Spear { crate::engine::item_model::spear_scale(model) } else { EYE_ITEM_SCALE };
            Mat4::from_translation(fist) * Mat4::from_mat3(turn) * Mat4::from_scale(Vec3::splat(scale)) * Mat4::from_translation(-held)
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
    layers: &FaceLayers,
    lit: (u8, u8),
    models: Option<&crate::engine::texture::TextureManager>,
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    item_vertices: &mut Vec<ItemVertex>,
    item_indices: &mut Vec<u32>,
) {
    if block == BLOCK_AIR {
        return;
    }
    let sprite = models.and_then(|m| m.item_model(block));
    match sprite.map(|model| (Grip::of(block, true), model)) {
        Some((grip, model)) if grip != Grip::Block => {
            let transform = eye_item_frame(block, model, grip, fist, along, across);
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
            let transform = eye_block_frame(block, fist, along, across) * laid_in_frame(block, low, high);
            crate::engine::mesh::place_carried(&model.0, &model.1, transform, lit, vertices, indices);
        }
    }
}

/// **A carried model in the frame it is held in** (`eye_block_frame`,
/// `block_frame`): a unit across its widest, its middle on the frame's
/// origin -- or, for a plant dug up whole, the top of its clod, so the earth
/// is in the fingers and the plant stands out of the fist. By its middle, the
/// clod of a plant a block tall over a lump a sixth of that sat inside the
/// end of the arm, a dark notch through the back of the hand.
fn laid_in_frame(block: BlockId, low: Vec3, high: Vec3) -> Mat4 {
    let middle = (low + high) * 0.5;
    let held = match primitive_shared::garden::is_rooted(block) {
        true => Vec3::new(middle.x, crate::engine::mesh::ROOTED_FOOT, middle.z),
        false => middle,
    };
    Mat4::from_scale(Vec3::splat(1.0 / (high - low).max_element().max(1.0 / 16.0))) * Mat4::from_translation(-held)
}

/// **A block or a carried model in the eye's fist**: its middle over the
/// knuckles, upright along `along`, `EYE_BLOCK` across -- the frame its
/// own extent is laid in.
fn eye_block_frame(block: BlockId, fist: Vec3, along: Vec3, across: Vec3) -> Mat4 {
    let up = along.normalize_or_zero();
    let side = (across - up * up.dot(across)).normalize_or_zero();
    let scale = if compact_material(block) { MATERIAL_SCALE } else { 1.0 };
    Mat4::from_translation(fist + up * (EYE_BLOCK_LIFT * scale))
        * Mat4::from_mat3(Mat3::from_cols(side, up, side.cross(up)))
        * Mat4::from_scale(Vec3::splat(EYE_BLOCK * scale))
}

// Keep the anchor used during the hand-over identical to the drawn item.
fn eye_item_frame(block: BlockId, model: &crate::engine::item_model::ItemModel, grip: Grip, fist: Vec3, along: Vec3, across: Vec3) -> Mat4 {
    let frame = eye_held_transform(model, grip, fist, along, across);
    if !compact_material(block) {
        return frame;
    }
    let fingers = fist + along.normalize_or_zero() * 0.053;
    Mat4::from_translation(fingers) * Mat4::from_scale(Vec3::splat(MATERIAL_SCALE)) * Mat4::from_translation(-fist) * frame
}

/// ...and in a figure's: the eye's, carried into its fist (`in_the_fist`).
/// It was its own -- square in front of the knuckles, `HELD_BLOCK` across --
/// and turned a third of a right angle in the screen's fist as the look came
/// down to the figure's.
fn block_frame(figure: &Figure, held: BlockId) -> Mat4 {
    let (up, across) = block_at_rest(held);
    if compact_material(held) || crate::engine::mesh::is_pebble(held) || primitive_shared::types::block_kind(held) == primitive_shared::types::BLOCK_FLINT {
        // A flat stone is a carried mesh, not a sprite, but its centre
        // belongs at the palm locator too. The cube's upward lift puts it
        // back along the visible forearm when the player looks down.
        let lift = EYE_BLOCK_LIFT * if compact_material(held) { MATERIAL_SCALE } else { 1.0 };
        return fist_frame(figure, Side::Right) * Mat4::from_translation(palm_in_fist())
            * in_the_fist(held) * eye_block_frame(held, -up.normalize_or_zero() * lift, up, across);
    }
    fist_frame(figure, Side::Right) * in_the_fist(held) * eye_block_frame(held, Vec3::ZERO, up, across)
}

/// **Which way a block or a carried model stands in a figure's fist**, in
/// the holder's frame at rest (`in_the_fist`): upright, as the eye's fist
/// holds it -- except a plant dug up with its root, which is held by its
/// clod with its top away from the holder's eye, as a thing in the palm is
/// (`palm_at_rest`).
///
/// "Растения, выкопанные с корнем, при взгляде вниз лежат в локте". Upright
/// is right for a cube or a jug, which have no length to point anywhere. A
/// plant is a clod a sixth of a block across under a block of leaves, and
/// the figure's fist is under the eye at the hip: stood upright there it
/// pointed its leaves straight at the eye, and from the eye a thing pointing
/// at it lies down the frame towards the bottom edge -- the way the arm comes
/// in, over the forearm, where the owner saw it lying in the elbow
/// (`the_rod_and_the_dug_plants_at_every_look`, sixty degrees down: the
/// flower beside the arm a forearm's length short of the fist). A cube in the
/// same place covers the fist and reads as held; the plant's sparse planes do
/// not. Turned top away, the clod is in the fingers and the plant stands out
/// past the knuckles, away from the arm, the way a bunch of flowers is held
/// looking down at it.
fn block_at_rest(held: BlockId) -> (Vec3, Vec3) {
    if primitive_shared::garden::is_rooted(held) {
        palm_at_rest(held)
    } else {
        (EYE_BLOCK_UP, EYE_BLOCK_ACROSS)
    }
}

/// **Where the thing in the eye's right fist is, as one frame**: the
/// transform its picture is laid by (`eye_held_transform`), or for a block
/// the frame its extent is laid in (`eye_block_frame`). What the hand-over
/// from the screen's fist to the figure's carries
/// (`own_body::OwnBody::handed_over`); `held_anchor_on` is the same for
/// the figure's.
pub(crate) fn eye_held_anchor(
    block: BlockId,
    fist: Vec3,
    along: Vec3,
    across: Vec3,
    models: Option<&crate::engine::texture::TextureManager>,
) -> Option<Mat4> {
    if block == BLOCK_AIR {
        return None;
    }
    Some(match models.and_then(|m| m.item_model(block)).map(|model| (Grip::of(block, true), model)) {
        Some((grip, model)) if grip != Grip::Block => eye_item_frame(block, model, grip, fist, along, across),
        _ => eye_block_frame(block, fist, along, across),
    })
}

/// **Where the thing in a figure's right fist is, as one frame** -- see
/// `eye_held_anchor`. Nothing for a bow being drawn, which is in the other
/// hand, nor for a fist with nothing in it.
pub(crate) fn held_anchor_on(pose: &Pose, figure: &Figure, models: Option<&crate::engine::texture::TextureManager>) -> Option<Mat4> {
    let block = pose.outfit.holding;
    if block == BLOCK_AIR || primitive_shared::arms::is_bow(block) {
        return None;
    }
    Some(match models.and_then(|m| m.item_model(block)).map(|model| (Grip::of(block, true), model)) {
        Some((grip, model)) if grip != Grip::Block => held_sprite_transform_on(figure, pose, grip, model),
        _ => block_frame(figure, block),
    })
}

/// **The corners of what a figure's right fist holds, where it is drawn**
/// (`append_held_on`): a picture's quads through the transform it is laid
/// by, a block's cube through its frame; the fist itself for an empty hand;
/// nothing for a bow being drawn, which is in the other hand. What the eye's
/// own figure measures its blow against (`own_body::OwnBody::eye_rig`).
pub(crate) fn held_points_on(pose: &Pose, figure: &Figure, models: Option<&crate::engine::texture::TextureManager>, mut visit: impl FnMut(Vec3)) {
    let block = pose.outfit.holding;
    if block == BLOCK_AIR {
        return visit(fist_of(figure, Side::Right));
    }
    if primitive_shared::arms::is_bow(block) && pose.draw > BOW_CHANGES_HANDS {
        return;
    }
    match models.and_then(|m| m.item_model(block)).map(|model| (Grip::of(block, true), model)) {
        Some((grip, model)) if grip != Grip::Block => {
            let transform = held_sprite_transform_on(figure, pose, grip, model);
            for quad in &model.quads {
                for corner in quad.corners {
                    visit(transform.transform_point3(Vec3::from(corner)));
                }
            }
        }
        // A carried block is scaled to a unit across its widest and centred
        // in its frame (`append_held_on`): the cube round it bounds it.
        _ => {
            let frame = block_frame(figure, block);
            for i in 0..8u8 {
                visit(frame.transform_point3(Vec3::new(f32::from(i & 1) - 0.5, f32::from((i >> 1) & 1) - 0.5, f32::from((i >> 2) & 1) - 0.5)));
            }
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
            let transform = held_sprite_transform_on(figure, pose, grip, model);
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
            let transform = block_frame(figure, block) * laid_in_frame(block, low, high);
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
    // The pivot as the figure turns it at that fold (`elbow_pivot`).
    let arm = |e: f32| {
        let pivot = elbow_pivot(side, e);
        (pivot - shoulder(side)) + Quat::from_rotation_x(e) * (fist_local(side) - pivot)
    };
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
// **What a death leaves is the figure above, fallen** (`player_pose`'s
// `Fallen`), wearing the player's own skin and whatever of their clothes is
// still in it, drawn on the actor pipeline with the other figures
// (`remote_players::append_body`) and lying the way its block says
// (`corpse`). The bones it rots into stay in the chunk mesh (`build_fallen`):
// a skeleton is ivory, which *is* an atlas tile. They are laid out after the
// body as it used to be drawn -- on its side, the carcass's arithmetic
// (`animal_model::resting_pose`, `posed_quads`) -- which is where they still
// lie, in their cell.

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

/// The body as it used to be laid down, bare, as boxes: the living figure's
/// own parts in their bands. What the bones are laid out after
/// (`the_bones_of_a_body_lie_where_the_body_lay`); the body itself is drawn
/// as the figure that fell (`dead_body_quads`, `remote_players::append_body`).
fn body_limbs() -> Vec<Limb> {
    let mut limbs = Vec::new();
    for (index, part) in PARTS.iter().enumerate() {
        for (low, high, _) in bands(index, &Outfit::BARE) {
            limbs.push(limb(part.name, [part.at[0], (low + high) * 0.5, part.at[2]], [part.size[0], high - low, part.size[2]], lying_pivot(part), LIMP[index]));
        }
    }
    limbs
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

/// The bones of a skeleton on its side, each cut where it would go under the
/// ribcage's underside and left out where all of it would
/// (`animal_model::cut_under`): the down-side arm lies under the ribs, where
/// a ribcage resting on the ground hides it.
fn laid_on_the_ribs(bones: Vec<Limb>) -> Vec<Limb> {
    use crate::logic::animal_model::{cut_under, rolled_low};
    let trunk = |name: &str| ["rib", "vertebra", "breastbone", "pelvis"].contains(&name);
    let floor = bones.iter().filter(|bone| trunk(bone.part.name)).map(|bone| rolled_low(&bone.part)).fold(f32::MAX, f32::min);
    bones.into_iter().filter_map(|bone| cut_under(&bone.part, floor).map(|part| Limb { part, swing: bone.swing })).collect()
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
///
/// **The bones lie on their ribs** (`laid_on_the_ribs`), not on the arm under
/// them: on its side the skeleton's down-side arm is a bone's width beside
/// the ribcage and so a bone's width under it, and the whole ribcage and
/// spine hung two and a half texels over the ground on one upper arm -- the
/// carcasses' fault ("туши висят над землёй"), and their answer
/// (`animal_model::fallen_pose`).
fn fallen(stage: Dead) -> (Vec<Limb>, crate::logic::animal_model::Pose) {
    let limbs = match stage {
        Dead::Body => body_limbs(),
        Dead::Bones => laid_on_the_ribs(bones()),
    };
    let pose = lying_pose(&limbs.iter().collect::<Vec<_>>());
    (limbs, pose)
}

/// A dead player's *bones*, lying where they fell, appended to a chunk mesh.
/// A body emits nothing here: it wears the skin sheet, which the terrain
/// cannot reach, and is drawn with the other figures
/// (`remote_players::append_body`).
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
    use crate::logic::animal_model::{bone_at, bone_layer, material_cut, push_posed_box};
    if stage == Dead::Body {
        return;
    }
    let (limbs, pose) = fallen(stage);
    let bone = bone_layer(layers);
    for limb in &limbs {
        push_posed_box(
            &limb.part,
            ground,
            yaw,
            limb.swing,
            pose,
            |face| {
                let [_, _, du, dv] = material_cut(limb.part.size, face);
                let [u, v] = bone_at(limb.part.at, limb.part.size, face);
                (bone, Some([f32::from(u) / 16.0, f32::from(v) / 16.0, du, dv]))
            },
            light,
            vertices,
            indices,
        );
    }
}

/// **The quads of a dead player's body as it is drawn**, what the mining
/// cracks go on: the figure that fell (`player_pose::lying_dead`), feet at
/// `feet` and turned to `yaw` -- the drawing `remote_players::append_body`
/// makes and the box the body is walked into holds (`corpse::FIGURE`). The
/// cracks went on the old figure on its side at a turn hashed from the cell,
/// which nobody had drawn there since the body became the crawl gone still.
pub fn dead_body_quads(feet: Vec3, yaw: f32, out: &mut Vec<[[f32; 3]; 4]>) {
    let pose = crate::logic::player_pose::lying_dead(Pose::default(), yaw);
    let rig = crate::logic::player_pose::rig(&pose);
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    append_rigged(&pose, &rig, feet, [1.0; 3], &mut vertices, &mut indices);
    // Four corners a face, in the order the two triangles name them.
    for face in indices.chunks_exact(6) {
        let corner = |i: u32| vertices[i as usize].position;
        out.push([corner(face[0]), corner(face[1]), corner(face[2]), corner(face[5])]);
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
///
/// **Across the diagonals**, not along two edges from one corner: a mitred
/// elbow folded far enough draws a side of an arm as a quad with two
/// corners in one place (`Figure::place_corner`), and two edges from that
/// corner are one of them nought long -- an unlit black triangle. For any
/// flat quad the two give the same normal.
fn face_normal(corners: &[[f32; 3]; 4]) -> [f32; 3] {
    let [a, b, c, d] = corners.map(Vec3::from);
    (c - a).cross(d - b).normalize_or_zero().to_array()
}

#[cfg(test)]
#[path = "player_model_tests.rs"]
mod tests;

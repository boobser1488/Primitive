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
    held_up, rig, Arm, Pose, Rig, Side, DRINK_SECONDS, EAT_SECONDS, PLACE_SECONDS, STEP_BLOCKS, WALKING,
};

/// How tall the model is in its own units -- sixteenths of a block, the
/// texel grid every other model in the game is built on.
///
/// **Twenty-nine, against a collider of 28.8**: the grid has no 28.8, and a
/// figure a fifth of a sixteenth taller than the box it walks in is one
/// nobody can see, where one a whole sixteenth shorter is a head under the
/// doorframe the player bumped.
#[cfg(test)]
pub const TALL: f32 = 29.0;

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
/// `logic::voxel_grid` holds the figure to.
///
/// **A grown person, five heads tall**: a head six across on a chest eight
/// wide, arms twelve long hanging to mid-thigh, legs fourteen -- half the
/// height, as a person's are -- and the legs a hand apart, two units of
/// daylight between them. The whole figure is fourteen across, the shoulders
/// with the arms on them nearly twice the hips, against a collider nine and
/// a half through: the overhang is the outer face of an arm.
///
/// **What it was, and why it is not**: a head eight across on shoulders six
/// and legs twelve, the two legs touching. A head that is the widest thing
/// on the body is a child's, and a body three and a half heads tall reads
/// as one at any distance -- "игроки какие-то маленькие и узенькие", of a
/// figure exactly as tall as the collider. And two legs flush side by side
/// in one picture are one box from above: looking down at their own feet
/// the player saw a single rectangle ("ноги слиты в один прямоугольник").
/// The head was eight because a head identifies a person at thirty blocks;
/// at six it is still three pixels there, and the face is drawn for six
/// (`tools/skins.py`).
///
/// **Parts meet flush, and that is safe here**: this pipeline culls back
/// faces, and two boxes sharing a plane face opposite ways across it, so one
/// of the pair is culled from any viewpoint. Where faces pointing the same
/// way share a plane they share only an edge.
pub const PARTS: &[Part] = &[
    Part { name: "head", at: [0.0, 26.0, 0.0], size: [6.0, 6.0, 6.0], bone: Bone::Head, sheet: [0.0, 0.0], limb: [6.0, 6.0, 6.0], band: (0.0, 1.0) },
    Part { name: "torso", at: [0.0, 18.5, 0.0], size: [8.0, 9.0, 4.0], bone: Bone::Torso, sheet: [0.0, 16.0], limb: [8.0, 9.0, 4.0], band: (0.0, 1.0) },
    Part { name: "arm right", at: [5.5, 19.0, 0.0], size: [3.0, 6.0, 4.0], bone: Bone::Upper(Side::Right), sheet: [24.0, 0.0], limb: ARM, band: (0.0, 0.5) },
    Part { name: "forearm right", at: [5.5, 13.0, 0.0], size: [3.0, 6.0, 4.0], bone: Bone::Fore(Side::Right), sheet: [24.0, 0.0], limb: ARM, band: (0.5, 1.0) },
    Part { name: "arm left", at: [-5.5, 19.0, 0.0], size: [3.0, 6.0, 4.0], bone: Bone::Upper(Side::Left), sheet: [24.0, 0.0], limb: ARM, band: (0.0, 0.5) },
    Part { name: "forearm left", at: [-5.5, 13.0, 0.0], size: [3.0, 6.0, 4.0], bone: Bone::Fore(Side::Left), sheet: [24.0, 0.0], limb: ARM, band: (0.5, 1.0) },
    Part { name: "leg right", at: [2.5, 10.5, 0.0], size: [3.0, 7.0, 4.0], bone: Bone::Thigh(Side::Right), sheet: [38.0, 0.0], limb: LEG, band: (0.0, 0.5) },
    Part { name: "shin right", at: [2.5, 3.5, 0.0], size: [3.0, 7.0, 4.0], bone: Bone::Shin(Side::Right), sheet: [38.0, 0.0], limb: LEG, band: (0.5, 1.0) },
    Part { name: "leg left", at: [-2.5, 10.5, 0.0], size: [3.0, 7.0, 4.0], bone: Bone::Thigh(Side::Left), sheet: [38.0, 0.0], limb: LEG, band: (0.0, 0.5) },
    Part { name: "shin left", at: [-2.5, 3.5, 0.0], size: [3.0, 7.0, 4.0], bone: Bone::Shin(Side::Left), sheet: [38.0, 0.0], limb: LEG, band: (0.5, 1.0) },
];

/// An arm and a leg, whole: three across, twelve and fourteen long, four
/// deep.
const ARM: [f32; 3] = [3.0, 12.0, 4.0];
const LEG: [f32; 3] = [3.0, 14.0, 4.0];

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
const HIPS: Vec3 = Vec3::new(0.0, 14.0, 0.0);
const NECK: Vec3 = Vec3::new(0.0, 23.0, 0.0);
const MIDDLE: Vec3 = Vec3::new(0.0, crate::logic::player_pose::LYING_MIDDLE, 0.0);
fn shoulder(side: Side) -> Vec3 {
    Vec3::new(side.sign() * 5.5, 21.0, 0.0)
}
/// Where a limb is spread out from: the *top inner* edge of an arm and the
/// *top outer* edge of a leg, so spreading turns the limb away from the body
/// next to it. About the middle, an arm spread by a hair put its inner top
/// corner into the torso's front face, in the torso's plane (`model_overlap`).
fn armpit(side: Side) -> Vec3 {
    Vec3::new(side.sign() * 4.0, 22.0, 0.0)
}
fn hip_edge(side: Side) -> Vec3 {
    Vec3::new(side.sign() * 4.0, 14.0, 0.0)
}
fn elbow(side: Side) -> Vec3 {
    Vec3::new(side.sign() * 5.5, 16.0, 2.0)
}
fn hip(side: Side) -> Vec3 {
    Vec3::new(side.sign() * 2.5, 14.0, 0.0)
}
fn knee(side: Side) -> Vec3 {
    Vec3::new(side.sign() * 2.5, 7.0, -2.0)
}
/// The line a shin turns back in under its knee about (`Rig::shin_in`): the
/// knee's height, through the middle of the leg.
fn shin_in(side: Side) -> Vec3 {
    Vec3::new(side.sign() * 2.5, 7.0, 0.0)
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
const COVERS: &[(usize, Slot, f32, f32)] = &[
    (HEAD, Slot::Head, 27.0, 29.0),
    (TORSO, Slot::Chest, 14.0, 23.0),
    (ARM_RIGHT, Slot::Chest, 16.0, 22.0),
    (ARM_LEFT, Slot::Chest, 16.0, 22.0),
    (LEG_RIGHT, Slot::Legs, 7.0, 14.0),
    (LEG_LEFT, Slot::Legs, 7.0, 14.0),
    (SHIN_RIGHT, Slot::Legs, 3.0, 7.0),
    (SHIN_LEFT, Slot::Legs, 3.0, 7.0),
    (SHIN_RIGHT, Slot::Feet, 0.0, 3.0),
    (SHIN_LEFT, Slot::Feet, 0.0, 3.0),
];

/// The rucksack on a player's back: a box hanging off the torso, its front
/// face against the torso's back (opposite faces, so one is always culled),
/// high on the back where a framed pack rides and clear of the swinging
/// arms. On the garment sheet at (24, 18).
const PACK_MIN: [f32; 3] = [-3.0, 15.0, 2.0];
const PACK_MAX: [f32; 3] = [3.0, 22.0, 5.0];
const PACK_SHEET: [f32; 2] = [24.0, 18.0];

/// What colour the rucksack is drawn: hide and a stick frame. A constant
/// rather than a row in `types::garment_tint`, because that table is read by
/// the systems that decide how warm a player is, and a pack has nothing to
/// say to them.
const PACK_TINT: [f32; 3] = [0.62, 0.45, 0.30];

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

fn band_net(sheet: [f32; 2], size: [f32; 3], face_index: usize, band: (f32, f32)) -> [f32; 4] {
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
    HIPS.y - seat / SCALE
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
    bones: [Mat4; PARTS.len()],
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
        let torso = about(
            HIPS,
            Quat::from_rotation_y(rig.twist) * Quat::from_rotation_x(-rig.lean) * Quat::from_rotation_z(-rig.tilt),
        );
        let head = torso * about(NECK, Quat::from_rotation_y(rig.head[1]) * Quat::from_rotation_x(rig.head[0]));
        let upper = |side: Side| {
            let [flex, spread, across] = rig.shoulder[side.index()];
            torso
                * about(shoulder(side), Quat::from_rotation_y(side.sign() * across) * Quat::from_rotation_x(flex))
                * about(armpit(side), Quat::from_rotation_z(side.sign() * spread))
        };
        let fore = |side: Side| upper(side) * about(elbow(side), Quat::from_rotation_x(rig.elbow[side.index()]));
        let thigh = |side: Side| {
            let [flex, spread, turn] = rig.hip[side.index()];
            about(hip(side), Quat::from_rotation_y(-side.sign() * turn) * Quat::from_rotation_x(flex))
                * about(hip_edge(side), Quat::from_rotation_z(side.sign() * spread))
        };
        let shin = |side: Side| {
            thigh(side)
                * about(knee(side), Quat::from_rotation_x(-rig.knee[side.index()]))
                * about(shin_in(side), Quat::from_rotation_z(-side.sign() * rig.shin_in[side.index()]))
        };
        let bones = std::array::from_fn(|i| match PARTS[i].bone {
            Bone::Torso => torso,
            Bone::Head => head,
            Bone::Upper(side) => upper(side),
            Bone::Fore(side) => fore(side),
            Bone::Thigh(side) => thigh(side),
            Bone::Shin(side) => shin(side),
        });
        Figure { root, turn: facing * incline, bones, rig: *rig }
    }

    /// Where a point of a part, at rest in model units, is drawn.
    pub fn place(&self, part: usize, unit: Vec3) -> Vec3 {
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
    for (face_index, face) in faces().iter().enumerate().filter(|&(face_index, _)| keep(face_index)) {
        let [rx, ry, rw, rh] = sheet(face_index);
        let base = vertices.len() as u32;
        let corners: [[f32; 3]; 4] = std::array::from_fn(|slot| {
            let c = face.corners[slot];
            placed(Vec3::new(
                min[0] + c[0] * (max[0] - min[0]),
                min[1] + c[1] * (max[1] - min[1]),
                min[2] + c[2] * (max[2] - min[2]),
            ))
            .to_array()
        });
        let normal = face_normal(&corners);
        for (slot, corner) in face.corners.iter().enumerate() {
            let [u, v] = face_uv(face_index, *corner);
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
    let worn: Vec<(f32, f32, BlockId)> = COVERS
        .iter()
        .filter(|(index, ..)| *index == part)
        .filter_map(|&(_, slot, a, b)| {
            let block = outfit.worn_in(slot);
            (block != BLOCK_AIR).then_some((a.max(low), b.min(high), block))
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
    append_parts(pose, rig, feet, tint, |_, _| true, vertices, indices);
}

/// The rucksack's number, for `append_parts`' `keep`: after every part.
const PACK: usize = PARTS.len();

/// `append_rigged`, keeping only the faces `keep(part, face)` says -- `PACK`
/// for the rucksack's.
#[allow(clippy::too_many_arguments)]
fn append_parts(
    pose: &Pose,
    rig: &Rig,
    feet: Vec3,
    tint: [f32; 3],
    keep: impl Fn(usize, usize) -> bool,
    vertices: &mut Vec<ActorVertex>,
    indices: &mut Vec<u32>,
) {
    let figure = Figure::new(pose, rig, feet);
    let skin = skin_layer(pose.skin);
    for (index, part) in PARTS.iter().enumerate() {
        let inset = joint_inset(part);
        let (x0, x1) = (part.at[0] - part.size[0] * 0.5 + inset, part.at[0] + part.size[0] * 0.5 - inset);
        let (z0, z1) = (part.at[2] - part.size[2] * 0.5, part.at[2] + part.size[2] * 0.5);
        let limb_top = limb_top(part);
        for (low, high, cover) in bands(index, &pose.outfit) {
            let band = ((limb_top - high) / part.limb[1], (limb_top - low) / part.limb[1]);
            let (layer, colour) = match cover {
                Some(block) => (GARMENT_LAYER, garment_colour(block, tint)),
                None => (skin, tint),
            };
            push_box(
                |unit| figure.place(index, unit),
                [x0, low, z0],
                [x1, high, z1],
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
        push_box(
            |unit| figure.place(TORSO, unit),
            PACK_MIN,
            PACK_MAX,
            |face| limb_net(PACK_SHEET, pack_size(), face),
            |face| keep(PACK, face),
            GARMENT_LAYER,
            [PACK_TINT[0] * tint[0], PACK_TINT[1] * tint[1], PACK_TINT[2] * tint[2]],
            vertices,
            indices,
        );
    }
}

// ---- the player's own body, from inside it ----

/// **Which parts the eye sees of its own body: the torso and the legs.**
///
/// Not the head, because the eye is in it -- drawn, its inside faces are
/// culled and its front is a wall a hair past the near plane the moment the
/// player looks down. Not the arms either, and that is not to save quads:
/// `logic::hand` draws the arm that works, in view space and at a size
/// chosen against the frame, and a second pair hung off the shoulders in
/// the world would be two right hands, one of them a frame late and
/// clipped by the wall the other is kept out of. The rucksack rides on the
/// torso and stays with it.
pub fn drawn_in_first_person(part: usize) -> bool {
    !matches!(PARTS[part].bone, Bone::Head | Bone::Upper(_) | Bone::Fore(_))
}

/// **Whether the body is on a seat** -- a stool, a chair, the stern of a
/// raft, a saddle -- and so drawn where it sits rather than behind the eye.
///
/// A seated body's thighs run forward under the look, so the lap is in front
/// of the eye and a look down finds it where it is; and a rider's boots are
/// in stirrups hung from where the server sits them
/// (`animal_model::append_tack`), so a rider set back from the eye would
/// have their boots a third of a block behind the irons. The eye is over
/// the chest instead, and the chest is left open at the top
/// (`append_first_person`): from inside it every other face of the torso
/// faces away and is culled, and the shoulders' plate a hand under the
/// eye is the one face that would be seen -- across the bottom of the view,
/// over the very lap the look is for.
fn seated(posture: Posture) -> bool {
    matches!(posture, Posture::Sitting | Posture::Mounted)
}

/// How far in front of the chest the eye is on a level look, and looking
/// straight down, in blocks.
const AHEAD_LEVEL: f32 = SCALE;
const AHEAD_DOWN: f32 = 5.0 * SCALE;

/// **How far behind the eye the neck is put**, in blocks, along the look,
/// for a body on its feet (or its belly, or its back): nothing for one on a
/// seat (`seated`).
///
/// **The chest's half-depth and the eye's place in front of it, which
/// grows as the look goes down** -- the head bowing on the neck carries
/// the eye forward of the chest, and the eye is the fixed point here, so
/// the body goes back by as much.
///
/// * **Level: a sixteenth in front of the chest.** No corner of the torso
///   is ahead of the eye by more than half a unit whichever way the body has
///   turned under the look (`player_pose::NECK` lets it lag by most of a
///   right angle), a third of a block below it: outside the widest field of
///   view the settings allow (120 degrees).
/// * **Straight down: five sixteenths in front.** The look passes the
///   chest's front to the boots: the belly across the lower half of the
///   view, the legs under it, the boots a little below the middle. With the
///   eye over the chest -- the first try, three units back at every pitch --
///   the pictures were the tops of the shoulders and the pack and nothing
///   else, because the feet are straight under the chest.
/// * **Between, it stays near the level value until the look is past sixty
///   degrees**, because a body on its feet is below and *behind* the plumb
///   line of any eye that can see its front: a look sixty degrees down in a
///   seventy-degree view reaches five degrees past the plumb line and no
///   further, so the most there is to see is the boots and the shins at the
///   bottom edge, and the body set further back loses even that. The lap
///   filling the lower view at sixty degrees is what a seated body and a
///   stride give; a standing one cannot without its feet leaving the ground.
pub fn first_person_back(posture: Posture, pitch: f32) -> f32 {
    if seated(posture) {
        return 0.0;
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
/// set `first_person_back` behind the eye along the look, across the
/// ground only: a lean or a crouch then moves the hips and the legs, and
/// the shoulders stay where the eye expects them. Up and down the feet are
/// where the physics says -- anchoring the figure at the eye instead would
/// lift a crouching body off the ground, because the eye does not crouch -- and
/// only let down where the body would reach `FIRST_PERSON_CLEAR` of the eye.
pub fn first_person_feet(pose: &Pose, rig: &Rig, feet: Vec3, eye: Vec3, look_yaw: f32, pitch: f32) -> Vec3 {
    let figure = Figure::new(pose, rig, feet);
    let neck = figure.place(TORSO, NECK);
    if seated(pose.posture) {
        // Where the seat put it: see `seated`. Only let down, if it must be.
        let top = drawn_corners(&figure, &pose.outfit).map(|corner| corner.y).fold(f32::MIN, f32::max);
        return feet - Vec3::Y * (top - (eye.y - FIRST_PERSON_CLEAR)).max(0.0);
    }
    let back = Vec3::new(look_yaw.cos(), 0.0, look_yaw.sin()) * first_person_back(pose.posture, pitch);
    let want = eye - back;
    let top = drawn_corners(&figure, &pose.outfit).map(|corner| corner.y).fold(f32::MIN, f32::max);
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
    let shift = Vec3::new(want.x - neck.x, 0.0, want.z - neck.z);
    let shift = if pose.posture == Posture::Standing { shift.clamp_length_max(FEET_IN_COLLIDER) } else { shift };
    feet + shift - Vec3::Y * lower
}

/// How far the first-person body's feet may stand from the middle of the
/// collider, in blocks: its half-width less half a boot's length, so the
/// whole of each boot is over what the collider stands on.
const FEET_IN_COLLIDER: f32 = primitive_shared::geometry::PLAYER_HALF_WIDTH - LEG[2] * 0.5 * SCALE;

/// Where each sole's middle is, right then left, for a figure posed by `rig`
/// with its feet at `feet`: where the ground under a foot is looked for
/// (`own_body`).
pub fn soles(pose: &Pose, rig: &Rig, feet: Vec3) -> [Vec3; 2] {
    let figure = Figure::new(pose, rig, feet);
    [SHIN_RIGHT, SHIN_LEFT].map(|part| figure.place(part, Vec3::new(PARTS[part].at[0], 0.0, PARTS[part].at[2])))
}

/// Every corner of every box the first-person body draws, posed.
fn drawn_corners<'a>(figure: &'a Figure, outfit: &Outfit) -> impl Iterator<Item = Vec3> + 'a {
    let pack = (outfit.worn_in(Slot::Back) != BLOCK_AIR).then_some((TORSO, PACK_MIN, PACK_MAX));
    PARTS
        .iter()
        .enumerate()
        .filter(|&(index, _)| drawn_in_first_person(index))
        .map(|(index, part)| {
            let half = [part.size[0] * 0.5, part.size[1] * 0.5, part.size[2] * 0.5];
            let min = [part.at[0] - half[0], part.at[1] - half[1], part.at[2] - half[2]];
            let max = [part.at[0] + half[0], part.at[1] + half[1], part.at[2] + half[2]];
            (index, min, max)
        })
        .chain(pack)
        .flat_map(move |(index, min, max)| {
            (0..8).map(move |corner| {
                let pick = |axis: usize| if corner & (1 << axis) == 0 { min[axis] } else { max[axis] };
                figure.place(index, Vec3::new(pick(0), pick(1), pick(2)))
            })
        })
}

/// **The player's own body, as the eye inside it sees it**: the torso, the
/// legs, what is worn on them and the pack, placed by `first_person_feet`.
/// See `drawn_in_first_person` for what is left out and why.
#[allow(clippy::too_many_arguments)]
pub fn append_first_person(
    pose: &Pose,
    rig: &Rig,
    feet: Vec3,
    eye: Vec3,
    look_yaw: f32,
    pitch: f32,
    vertices: &mut Vec<ActorVertex>,
    indices: &mut Vec<u32>,
) {
    let placed = first_person_feet(pose, rig, feet, eye, look_yaw, pitch);
    // On a seat the eye is inside the chest's outline, and the chest is left
    // open at the top -- every band's top, the joins between a tunic and the
    // skin included, which seen down an open chest would be ledges in it
    // (`seated`). The pack goes with the lid: the chest that hid it from
    // the eye is open, and the first pictures of a rider looking down were
    // the top of their own rucksack across the bottom of the view.
    //
    // **On the feet too**, now the feet stay on the collider
    // (`FEET_IN_COLLIDER`): the eye is then just ahead of the chest and a
    // hand over it, and the chest's lid -- eight sixteenths of grey plate --
    // was a quarter of every look down, over the legs it was for. Open, the
    // chest is what a person looking down sees of theirs: its front, going
    // down to the belt.
    let open = seated(pose.posture) || pose.posture == Posture::Standing;
    let keep = |part: usize, face: usize| match part {
        TORSO if open => face != 0,
        PACK => !open,
        part => drawn_in_first_person(part),
    };
    // White, for `build_actor_mesh_into`'s reason: the skin is drawn as it is.
    append_parts(pose, rig, placed, [1.0, 1.0, 1.0], keep, vertices, indices);
}

fn pack_size() -> [f32; 3] {
    [PACK_MAX[0] - PACK_MIN[0], PACK_MAX[1] - PACK_MIN[1], PACK_MAX[2] - PACK_MIN[2]]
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
/// **What the stirrup under a rider is hung from** (`animal_model::append_tack`),
/// so the iron is under the boot however the rider's legs are bent. The left
/// is this mirrored.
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

/// Where in the forearm the fist is, in model units above the bottom of it:
/// on its centre line, because a haft goes *through* the fist round it.
const FIST: f32 = 1.5;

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
const PALM_AT: [f32; 3] = [0.0, -1.0, -2.0];

/// A block in the hand, in blocks across, and where its middle is in the
/// fist's frame, in model units: held out in front, smaller than a sprite
/// because a cube has bulk where a plate has none.
const HELD_BLOCK: f32 = 0.35;
const BLOCK_AT: [f32; 3] = [0.0, -1.0, -3.8];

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
    Vec3::new(arm.at[0], arm.at[1] - arm.size[1] * 0.5 + FIST, arm.at[2])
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
pub fn held_sprite_transform(
    pose: &Pose,
    rig: &Rig,
    feet: Vec3,
    origin: Vec3,
    grip: Grip,
    model: &crate::engine::item_model::ItemModel,
) -> Mat4 {
    let figure = Figure::new(pose, rig, feet - origin);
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
                Grip::Haft => (fist_frame(&figure, Side::Right), crate::logic::player_pose::HAFT_OFFSET - std::f32::consts::FRAC_PI_2, HAFT_LENGTH, HAFT_GRIP),
                Grip::Rod => (fist_frame(&figure, Side::Right), ROD_RISE, ROD_LENGTH, ROD_GRIP),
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
            // The picture's face to the figure's right, so the side a
            // right-handed tool is watched from shows it as it was drawn.
            frame
                * laid_along(drawn, along, Vec3::X)
                * Mat4::from_scale(Vec3::splat(reach / length))
                * Mat4::from_translation(-(low + drawn * grip_at))
        }
        Grip::Palm | Grip::Block => {
            let [width, height] = model.silhouette();
            let middle = (low + high) * 0.5;
            // Upright and turned a little toward the front, so it is seen
            // from ahead as well as from the side.
            let normal = Vec3::new(0.8, 0.0, -0.6);
            fist_frame(&figure, Side::Right)
                * Mat4::from_translation(Vec3::from(PALM_AT) * SCALE)
                * laid_along(Vec3::X, Vec3::Y.cross(normal).normalize(), normal)
                * Mat4::from_scale(Vec3::splat(PALM_ACROSS / width.max(height).max(1.0 / 16.0)))
                * Mat4::from_translation(-middle)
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
    let figure = Figure::new(pose, rig, feet);
    // **A bow being drawn is in the other hand**, upright, its string back
    // to this one. See `append_drawn_bow`.
    if primitive_shared::arms::is_bow(block) && pose.draw > BOW_CHANGES_HANDS {
        if let Some(textures) = models.filter(|m| m.bow_parts(block).is_some()) {
            append_drawn_bow(pose, &figure, block, origin, layers, light, textures, item_vertices, item_indices);
            return;
        }
    }
    let hand = figure.place(FOREARM_RIGHT, fist_local(Side::Right));
    let lit = crate::logic::entities::sampled_light(origin.as_dvec3() + hand.as_dvec3(), light);
    let sprite = models.and_then(|m| m.item_model(block));
    match sprite.map(|model| (Grip::of(block, true), model)) {
        Some((grip, model)) if grip != Grip::Block => {
            let transform = held_sprite_transform(pose, rig, feet, Vec3::ZERO, grip, model);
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
            let transform = fist_frame(&figure, Side::Right)
                * Mat4::from_translation(Vec3::from(BLOCK_AT) * SCALE)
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
/// How long a bow is on another player, nock to nock, in blocks: from the
/// hip to over the head of a figure 1.8 tall -- shorter than a real self
/// bow, because this figure's arms are short and a longer stave puts the
/// string at rest behind the drawing hand.
const BOW_LENGTH: f32 = 1.0;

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
/// **The string goes back with the hand**, as far behind the string's rest
/// as the right fist is along the shot -- capped at a full draw -- so the
/// pose's own draw, eased, is what pulls it, and a figure letting down
/// lets the string down with the arm. The arrow is on it only while the
/// last word was a draw (`Pose::nocked`): a shot lets go at once.
///
/// The arrow is a flint one whatever is in their quiver: what is nocked is
/// not on the wire, and a head two texels across at the far end of a shaft
/// is not worth a field of every snapshot.
#[allow(clippy::too_many_arguments)]
fn append_drawn_bow(
    pose: &Pose,
    figure: &Figure,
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
    let (frame, pull) = drawn_bow_frame(pose, figure, parts);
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
pub(crate) fn drawn_bow_frame(pose: &Pose, figure: &Figure, parts: &crate::engine::item_model::BowParts) -> (Mat4, f32) {
    use crate::engine::item_model::{BOW_BELLY_AXIS, BOW_STRING_AXIS};
    let left = figure.place(FOREARM_LEFT, fist_local(Side::Left));
    let right = figure.place(FOREARM_RIGHT, fist_local(Side::Right));
    // Along the shot: where they look, raised as the bow arm is
    // (`player_pose`, four fifths of the look's pitch). Not along the bow
    // arm, which the pose carries in across the chest: laid along that,
    // the bow was turned a third of the way to the archer's right and its
    // string sat in their chest.
    let rise = 0.8 * pose.pitch.clamp(-1.0, 0.8);
    let ahead = Quat::from_rotation_y(-(pose.yaw + pose.head_yaw) - std::f32::consts::FRAC_PI_2)
        * Vec3::new(0.0, rise.sin(), -rise.cos());
    let up = figure.body_turn() * Vec3::Y;
    let up = (up - ahead * ahead.dot(up)).try_normalize().unwrap_or(Vec3::Y);
    let [sx, sy] = BOW_STRING_AXIS;
    let [bx, by] = BOW_BELLY_AXIS;
    // The picture's string to the body's up and its belly along the shot:
    // a turn, both bases right-handed.
    let rotation = Mat3::from_cols(up, ahead, up.cross(ahead))
        * Mat3::from_cols(Vec3::new(sx, sy, 0.0), Vec3::new(bx, by, 0.0), Vec3::Z).transpose();
    let [a, b] = parts.nocks;
    let scale = BOW_LENGTH / Vec3::new(a[0] - b[0], a[1] - b[1], 0.0).length().max(1.0 / 16.0);
    let grip = parts.string_middle() + Vec3::new(bx, by, 0.0) * parts.belly;
    let frame = Mat4::from_translation(left)
        * Mat4::from_mat3(rotation)
        * Mat4::from_scale(Vec3::splat(scale))
        * Mat4::from_translation(-grip);
    let rest = frame.transform_point3(parts.string_middle());
    let full = crate::logic::hand::BOW_PULL;
    let pull = if pose.nocked { ((rest - right).dot(ahead) / scale).clamp(0.0, full) } else { 0.0 };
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
        Bone::Head => NECK.y,
        Bone::Torso => NECK.y,
        Bone::Upper(_) | Bone::Fore(_) => shoulder(Side::Right).y,
        Bone::Thigh(_) | Bone::Shin(_) => HIPS.y,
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
        boxes.push(Dressed {
            limb: limb(
                "rucksack",
                [(PACK_MIN[0] + PACK_MAX[0]) * 0.5, (PACK_MIN[1] + PACK_MAX[1]) * 0.5, (PACK_MIN[2] + PACK_MAX[2]) * 0.5],
                size,
                NECK.y,
                LIMP[TORSO],
            ),
            sheet: std::array::from_fn(|face| limb_net(PACK_SHEET, size, face)),
            layer: GARMENT_LAYER,
            tint: PACK_TINT,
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
    // Measured off the living figure (`PARTS`): the skull in the head, the
    // ribs and the spine in the torso, a bone down the middle of each limb.
    bone("skull", [0.0, 26.3, -0.4], [4.3, 4.4, 4.9], 23.6, head);
    bone("jaw", [0.0, 23.7, -0.9], [2.9, 1.0, 3.4], 23.6, head);
    for i in 0..5 {
        bone("vertebra", [0.0, 14.15 + i as f32 * 2.25, 1.0], [1.7, 1.7, 1.7], 23.6, torso);
    }
    for i in 0..4 {
        bone("rib", [0.0, 15.7 + i as f32 * 1.98, -0.2], [6.85, 1.0, 3.05], 23.6, torso);
    }
    bone("breastbone", [0.0, 18.6, -1.8], [1.55, 8.0, 0.8], 23.6, torso);
    bone("pelvis", [0.0, 13.35, 0.0], [6.3, 2.35, 3.05], 23.6, torso);
    for (side, arm) in [(1.0, ARM_RIGHT), (-1.0, ARM_LEFT)] {
        let x = PARTS[arm].at[0].abs() * side;
        bone("upper arm", [x, 18.95, 0.0], [1.35, 6.05, 1.35], 21.0, LIMP[arm]);
        bone("forearm", [x, 12.95, 0.0], [1.1, 5.85, 1.1], 21.0, LIMP[arm]);
    }
    for (side, leg) in [(1.0, LEG_RIGHT), (-1.0, LEG_LEFT)] {
        let x = PARTS[leg].at[0].abs() * side;
        bone("thigh", [x, 9.45, 0.0], [1.7, 6.2, 1.7], 14.0, LIMP[leg]);
        // A tenth off the ground rather than on it: the foot's underside is
        // the lowest face there is.
        bone("shin", [x, 3.2, 0.0], [1.35, 6.05, 1.35], 14.0, LIMP[leg]);
        bone("foot", [x, 0.36, -1.25], [0.9, 0.72, 2.9], 14.0, LIMP[leg]);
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

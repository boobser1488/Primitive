//! **The player's figure, read from `assets/models/player.toml`.**
//!
//! "Вынеси модели игрока в ассеты": every box, joint and attachment point
//! of the figure was a table in `player_model`, and changing a head meant a
//! rebuild. It is a file now, read at start-up beside the animals
//! (`models::load`), a copy beside the game preferred to the built-in one.
//!
//! ## Why TOML and not a Blockbench project like the animals
//!
//! * *A `.bbmodel`.* Rejected: Blockbench knows boxes, pivots and groups,
//!   and the player is also a net on a skin sheet per *limb* cut into bands
//!   (`Part::band`), joints that are not the boxes' corners (a knee on the
//!   front of the leg, an elbow on the back of the arm), garment bands and a
//!   fist's frame -- none of which Blockbench keeps, and all of which would
//!   have to be smuggled through names, as the animals' pictures are.
//! * *Rust kept as the source and the file generated from it.* Rejected:
//!   two copies, and the file the one nobody can trust.
//! * **TOML, one table a box (chosen)**: every number the code read from
//!   its own tables, by the names the code gave them, and a parse that
//!   refuses a file which names the boxes in another order -- the rows are
//!   addressed by number (`player_model::HEAD` and the rest).
//!
//! ## What happens to a file that does not read
//!
//! The animals' rule: a warning naming the file and the reason, and the
//! built-in figure. A half-finished edit should not cost a player their
//! world.

use primitive_shared::equipment::Slot;
use serde::Deserialize;

use crate::logic::player_model::{Bone, Part, Side};

/// The rows, in the order the code addresses them, and the bone each turns
/// with.
pub const ROWS: [(&str, Bone); PART_COUNT] = [
    ("head", Bone::Head),
    ("torso", Bone::Torso),
    ("arm right", Bone::Upper(Side::Right)),
    ("forearm right", Bone::Fore(Side::Right)),
    ("arm left", Bone::Upper(Side::Left)),
    ("forearm left", Bone::Fore(Side::Left)),
    ("leg right", Bone::Thigh(Side::Right)),
    ("shin right", Bone::Shin(Side::Right)),
    ("leg left", Bone::Thigh(Side::Left)),
    ("shin left", Bone::Shin(Side::Left)),
];

/// How many boxes a player is. A constant because a posed figure keeps one
/// matrix a box in an array (`player_model::Figure`).
pub const PART_COUNT: usize = 10;

/// The figure, as the code uses it.
#[derive(Debug, Clone)]
pub struct PlayerModel {
    pub parts: Vec<Part>,
    /// The joints at rest, the right side's where there are two.
    pub hips: [f32; 3],
    pub neck: [f32; 3],
    pub shoulder: [f32; 3],
    pub armpit: [f32; 3],
    pub hip_edge: [f32; 3],
    pub elbow: [f32; 3],
    pub hip: [f32; 3],
    pub knee: [f32; 3],
    /// Up the forearm from its bottom, where the fist closes; a thing in the
    /// palm and a block in the hand, in the fist's frame.
    pub fist: f32,
    pub palm: [f32; 3],
    pub block: [f32; 3],
    pub pack_min: [f32; 3],
    pub pack_max: [f32; 3],
    pub pack_sheet: [f32; 2],
    /// `(part, slot, from, to)`: the band of a part a garment covers.
    pub covers: Vec<(usize, Slot, f32, f32)>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    joints: Joints,
    hand: Hand,
    pack: Pack,
    part: Vec<PartRow>,
    #[serde(default)]
    cover: Vec<CoverRow>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Joints {
    hips: [f32; 3],
    neck: [f32; 3],
    shoulder: [f32; 3],
    armpit: [f32; 3],
    hip_edge: [f32; 3],
    elbow: [f32; 3],
    hip: [f32; 3],
    knee: [f32; 3],
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Hand {
    fist: f32,
    palm: [f32; 3],
    block: [f32; 3],
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Pack {
    min: [f32; 3],
    max: [f32; 3],
    sheet: [f32; 2],
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PartRow {
    name: String,
    bone: String,
    at: [f32; 3],
    size: [f32; 3],
    sheet: [f32; 2],
    limb: [f32; 3],
    band: [f32; 2],
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CoverRow {
    part: String,
    slot: String,
    from: f32,
    to: f32,
}

fn bone_named(name: &str) -> Option<Bone> {
    let (what, side) = match name.split_once(' ') {
        Some((what, "right")) => (what, Some(Side::Right)),
        Some((what, "left")) => (what, Some(Side::Left)),
        Some(_) => return None,
        None => (name, None),
    };
    Some(match (what, side) {
        ("head", None) => Bone::Head,
        ("torso", None) => Bone::Torso,
        ("upper", Some(side)) => Bone::Upper(side),
        ("fore", Some(side)) => Bone::Fore(side),
        ("thigh", Some(side)) => Bone::Thigh(side),
        ("shin", Some(side)) => Bone::Shin(side),
        _ => return None,
    })
}

fn slot_named(name: &str) -> Option<Slot> {
    Some(match name {
        "head" => Slot::Head,
        "chest" => Slot::Chest,
        "legs" => Slot::Legs,
        "feet" => Slot::Feet,
        "back" => Slot::Back,
        _ => return None,
    })
}

impl PlayerModel {
    /// Reads a figure, or says what is wrong with the text.
    pub fn parse(text: &str) -> Result<PlayerModel, String> {
        let file: File = toml::from_str(text).map_err(|e| e.to_string())?;
        if file.part.len() != PART_COUNT {
            return Err(format!("{} parts, where a player is {PART_COUNT}", file.part.len()));
        }
        let mut parts = Vec::with_capacity(PART_COUNT);
        for (row, (&(name, bone), part)) in ROWS.iter().zip(&file.part).enumerate() {
            if part.name != name {
                return Err(format!("part {row} is {:?}, where the code expects {name:?} there", part.name));
            }
            if bone_named(&part.bone) != Some(bone) {
                return Err(format!("{name:?} turns with {:?}, which is not its bone", part.bone));
            }
            if part.size.iter().chain(&part.limb).any(|&v| !(v > 0.0 && v.is_finite())) {
                return Err(format!("{name:?} has a size that is not a size"));
            }
            if !(0.0..=1.0).contains(&part.band[0]) || !(part.band[0] < part.band[1] && part.band[1] <= 1.0) {
                return Err(format!("{name:?} has a band {:?} that is not a part of 0..1", part.band));
            }
            parts.push(Part {
                name,
                at: part.at,
                size: part.size,
                bone,
                sheet: part.sheet,
                limb: part.limb,
                band: (part.band[0], part.band[1]),
            });
        }
        let mut covers = Vec::with_capacity(file.cover.len());
        for cover in &file.cover {
            let part = ROWS
                .iter()
                .position(|&(name, _)| name == cover.part)
                .ok_or_else(|| format!("a cover on {:?}, which is not a part", cover.part))?;
            let slot = slot_named(&cover.slot).ok_or_else(|| format!("a cover in {:?}, which is not a slot", cover.slot))?;
            covers.push((part, slot, cover.from, cover.to));
        }
        let j = file.joints;
        Ok(PlayerModel {
            parts,
            hips: j.hips,
            neck: j.neck,
            shoulder: j.shoulder,
            armpit: j.armpit,
            hip_edge: j.hip_edge,
            elbow: j.elbow,
            hip: j.hip,
            knee: j.knee,
            fist: file.hand.fist,
            palm: file.hand.palm,
            block: file.hand.block,
            pack_min: file.pack.min,
            pack_max: file.pack.max,
            pack_sheet: file.pack.sheet,
            covers,
        })
    }

    /// The figure a `player.toml` under `models` describes, or the built-in
    /// one -- with a warning that names the file -- where it does not read.
    pub fn read(models: Option<&std::path::Path>) -> PlayerModel {
        if let Some(path) = models.map(|dir| dir.join(FILE)).filter(|path| path.is_file()) {
            match std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|text| PlayerModel::parse(&text)) {
                Ok(model) => return model,
                Err(e) => eprintln!("warning: {}: {e}; drawing the built-in player instead", path.display()),
            }
        }
        PlayerModel::parse(crate::embedded::PLAYER_MODEL).unwrap_or_else(|e| panic!("the built-in {FILE} does not read: {e}"))
    }
}

/// The file, under `assets/models`.
pub const FILE: &str = "player.toml";

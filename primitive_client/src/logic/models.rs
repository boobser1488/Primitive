//! The models, read from `assets/models` -- Blockbench projects.
//!
//! ## Why files and not tables
//!
//! An animal was a `const` table of boxes in `animal_model`, a bed a
//! table in `mesh`, and that was the right answer for as long as the only
//! people changing a model were reading Rust. A player asked to change
//! them in the tool people change boxes in, and a `.bbmodel` *is* a table
//! of boxes: a cube with a from, a to and a pivot, in sixteenths of a
//! block, which is the unit the tables were already written in.
//!
//! So `assets/models/animals/boar.bbmodel` is the boar, and there is **no
//! second copy in the code**. The tables were written out once by the
//! exporter (the boxes, the pictures and the gait of every one of them),
//! the game was drawn from both and compared vertex for vertex, and then
//! the tables were deleted.
//!
//! Rejected: keeping the tables as a fallback for a missing or broken
//! file. The file is compiled into the binary (`embedded::MODELS`), so it
//! cannot be missing; and a fallback that is right on the day it is
//! written and wrong the first time somebody moves an ear in Blockbench
//! is the silent second copy `obj_export` was written to avoid.
//!
//! ## The folder still wins
//!
//! As with textures, a file under `<assets>/models` beside the game is
//! preferred over the built-in one, so an edit shows up on the next start
//! without a rebuild. **A file that does not read is a warning, not a
//! crash**: the built-in model is drawn and the message names the file,
//! the line and what was wrong -- a half-finished edit should not cost a
//! player their world.
//!
//! ## Read once, and the hot path does not know
//!
//! `load` parses every file at start-up into exactly the structures the
//! tables were -- `animal_model::Part` and `mesh::PropBox` -- and leaks
//! them into a `OnceLock`. The mesher asks `animal` or `prop` and gets a
//! `&'static` slice, the same type a `const` gave it; what it pays is one
//! already-initialised `OnceLock` read per model, not per box. Anything
//! that asks before `load` (a test, `--export-models`) gets the built-in
//! files.
//!
//! ## What Blockbench does not know, and where it is written instead
//!
//! Blockbench knows boxes, pivots, groups and textures. The game also
//! needs which *picture* a face wears, how a part moves, and which boxes
//! show only when a block is loaded. All of it is carried by things
//! Blockbench already keeps -- a texture's `name`, a face's `uv`, a group's
//! `name` and `origin` -- and **no custom field**: an unknown field is a
//! promise about another program's save code, and a name is not.
//!
//! **An animal** (`animals/*.bbmodel`):
//!
//! * Every cube is inside one outer group, the *root*, whose `origin` is
//!   the animal's centre -- the point the server sends. The files stand
//!   the animal on y = 0, the way a model sits on Blockbench's grid, and
//!   the root's origin says how far up its middle is.
//! * **The picture a face wears is the square of the sheet its `uv`
//!   starts in** (four across and three down, `Skin::slot`): hide, head,
//!   head mirrored, face, snout, nose, ear, hoof, fur, tusk, antler, horn.
//!   `up`, `down` and `south` must agree -- that is the part's own skin;
//!   `north` is its front and `east`/`west` its two sides.
//! * **How a part moves is the first word of the innermost group it is
//!   in**: `still`, `head` (nods), `leg_front` and `leg_back` (swing in
//!   opposite phase), `folded` (a wing shown on the ground) and `wing` (a
//!   wing shown in the air, rolled about a hinge at the group's `origin`
//!   x). A part in no such group is `still`.
//! * **A cube's own `origin` is its joint**: where it swings from. Left on
//!   the middle of its top, it swings about its top.
//! * A cube may not be rotated: a living part turns only as it walks.
//!
//! **A piece of furniture or anything else of boxes**
//! (`furniture/*.bbmodel`, `misc/*.bbmodel`): from and to in sixteenths of
//! the cell, `0..16`, facing the way its placer looks from; every face of
//! a cube wears one texture, and the texture's `name` is the material:
//! `boards`, `pole`, `straw`, `wool`, `hide`, `stretched_hide`,
//! `stretched_leather`, `leather`, `timber`, `post`, `iron`, `fur`, `stone`,
//! `clay`, `chest`. A cube inside a group named `loaded` is drawn only when
//! the block carries its load (the rack's skin), and one inside a group
//! named `bare` only when it does not (a hide frame's loose cords).
//!
//! `assets/models/README.md` says the same for a player, shorter.
//!
//! ## What stayed in code, and why
//!
//! * **The player was, and is a file now** (`player.bbmodel`, read by
//!   `player_file`). It stayed in code because its sizes are the layout of
//!   the skin sheet and a file that moved a head would stop the drawing
//!   matching the picture on it; what changed is that the mismatch is
//!   caught -- `voxel_grid` fails any box that wears more or fewer texels
//!   than it has sixteenths -- so the file can say what the code said, and
//!   a head is changed with `tools/textures/skins.py` beside it rather than with a
//!   rebuild. A dead player's limbs are cut from the same rows.
//! * **Variants that are arithmetic on an animal's file**: a young animal
//!   laid out again at its size (`animal_model::young`), a shorn sheep's
//!   cropped body, a landing bird's fanned tail. Each is a function of age
//!   or of a moment, and a file of one of them is wrong at every other.
//!
//! **What moved out of code last** (October 2026): the herd stallion
//! (`animals/horse_stallion.bbmodel`), a horse's tack
//! (`animals/horse_tack.bbmodel`, `TACK_GROUPS`) and every skeleton
//! (`skeletons/*.bbmodel`). All three were arithmetic on the living model --
//! the mare grown, straps laid on the back, bones measured off the body --
//! and were written out once from it, drawn through the real shader before
//! and after (`engine::animal_repro`, identical to the byte), and the
//! arithmetic deleted. What that gave up is that an edited horse no longer
//! drags its saddle, its stallion and its skeleton along; the tests that
//! hold them together say so instead
//! (`a_stallion_is_the_mare_with_a_heavier_neck_and_mane`,
//! `the_tack_lies_on_the_horse_it_was_laid_on`). Kept in code: the grouse a
//! fox carries, one box hung under whatever its muzzle is.
//! * **Models that are arithmetic on the block**: a barrel's contents, a
//!   door's swing, a jug's handle, a kiln's load, pottery by kind, a
//!   palm's fronds, a nest's eggs. Each is a function of the block's state
//!   or its neighbours, not a fixed set of boxes, and a file of the boxes
//!   one state happens to have would be a file that is wrong in all the
//!   others.
//! * **Held and dropped items** (`item_model`) are extruded from their
//!   16x16 picture: the picture *is* the model.

use std::path::Path;
use std::sync::OnceLock;

use primitive_shared::animals::Species;

use crate::engine::mesh::{Material, PropBox};
use crate::engine::texture::{SHEET_COLUMNS, SHEET_ROWS};
use crate::logic::animal_model::{Gait, Part, Skin, TackBox};
use crate::logic::bbmodel::{self, Document, Group, Json};
use crate::logic::obj_export::{sheet_of, skin_of};

/// A model of boxes that is not an animal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Prop {
    BedHead,
    BedFoot,
    StrawBedHead,
    StrawBedFoot,
    Stool,
    Chair,
    Table,
    DryingRack,
    /// The rack of four cells: two along its ridge, two high.
    DryingRack2x2,
    Chest,
    Workbench,
    MasonBlock,
    PottersWheel,
    LeatherBench,
    /// The anvil: a bronze block on an oak stump. See `types::BLOCK_ANVIL`.
    Anvil,
    /// A bundle of sharpened poles stood in the ground, pointing out and up
    /// (`types::BLOCK_STAKE` with `STAKE_UPRIGHT`).
    Stake,
    /// Sharpened poles driven into the wall to the north, points out.
    StakeWall,
    /// A skin laced into a standing frame of poles (`types::BLOCK_HIDE_FRAME`).
    HideFrame,
    /// A beam on four legs with a board being sawn (`types::BLOCK_SAWHORSE`).
    Sawhorse,
    /// A slab of stone on a stump (`types::BLOCK_HONING_STONE`).
    HoningStone,
    /// A hand-thick slab of end grain on four squat legs, with a cleaver
    /// that stands in its top when one is driven in
    /// (`types::BLOCK_BUTCHER_TABLE`).
    ButcherTable,
    /// A debris hut (`types::BLOCK_LEAN_TO`): all fifteen cells of it, written
    /// round its middle cell with its mouth toward +z (`lean_to`).
    LeanTo,
    /// A kiln of daub, its stoke hole toward north (`types::BLOCK_KILN`,
    /// `mesh::furnace_block`).
    Kiln,
    /// A bloomery's shaft of clay, its tap toward north and its tuyere to the
    /// east (`types::BLOCK_BLOOMERY`, `mesh::furnace_block`).
    Bloomery,
}

impl Prop {
    pub(crate) const ALL: [Prop; 24] = [
        Prop::BedHead,
        Prop::BedFoot,
        Prop::StrawBedHead,
        Prop::StrawBedFoot,
        Prop::Stool,
        Prop::Chair,
        Prop::Table,
        Prop::DryingRack,
        Prop::DryingRack2x2,
        Prop::Chest,
        Prop::Workbench,
        Prop::MasonBlock,
        Prop::PottersWheel,
        Prop::LeatherBench,
        Prop::Anvil,
        Prop::Stake,
        Prop::StakeWall,
        Prop::HideFrame,
        Prop::Sawhorse,
        Prop::HoningStone,
        Prop::ButcherTable,
        Prop::LeanTo,
        Prop::Kiln,
        Prop::Bloomery,
    ];

    /// Its file under `assets/models`.
    pub(crate) fn file(self) -> &'static str {
        match self {
            Prop::BedHead => "furniture/bed_head.bbmodel",
            Prop::BedFoot => "furniture/bed_foot.bbmodel",
            Prop::StrawBedHead => "furniture/straw_bed_head.bbmodel",
            Prop::StrawBedFoot => "furniture/straw_bed_foot.bbmodel",
            Prop::Stool => "furniture/stool.bbmodel",
            Prop::Chair => "furniture/chair.bbmodel",
            Prop::Table => "furniture/table.bbmodel",
            Prop::DryingRack => "misc/drying_rack.bbmodel",
            Prop::DryingRack2x2 => "misc/drying_rack_2x2.bbmodel",
            Prop::Chest => "furniture/chest.bbmodel",
            Prop::Workbench => "workstations/workbench.bbmodel",
            Prop::MasonBlock => "workstations/mason_block.bbmodel",
            Prop::PottersWheel => "workstations/potters_wheel.bbmodel",
            Prop::LeatherBench => "workstations/leather_bench.bbmodel",
            Prop::Anvil => "workstations/anvil.bbmodel",
            Prop::Stake => "misc/stake.bbmodel",
            Prop::StakeWall => "misc/stake_wall.bbmodel",
            Prop::HideFrame => "misc/hide_frame.bbmodel",
            Prop::Sawhorse => "workstations/sawhorse.bbmodel",
            Prop::HoningStone => "workstations/honing_stone.bbmodel",
            Prop::ButcherTable => "workstations/butcher_table.bbmodel",
            Prop::LeanTo => "furniture/lean_to.bbmodel",
            Prop::Kiln => "workstations/kiln.bbmodel",
            Prop::Bloomery => "workstations/bloomery.bbmodel",
        }
    }
}

/// An animal's file under `assets/models`.
pub(crate) fn animal_file(species: Species) -> String {
    // "grass snake" is a name and `grass_snake` a file: a space in a path is
    // a quoting problem in every script that ever touches the folder.
    format!("animals/{}.bbmodel", species.name().replace(' ', "_"))
}

/// The herd stallion: the horse, heavier in the neck and the mane.
pub(crate) const STALLION_FILE: &str = "animals/horse_stallion.bbmodel";

/// Everything a horse can wear: saddle, bags, halter and reins.
pub(crate) const TACK_FILE: &str = "animals/horse_tack.bbmodel";

/// The skeleton a species' carcass turns into, under `assets/models`.
pub(crate) fn skeleton_file(species: Species) -> String {
    format!("skeletons/{}.bbmodel", species.name().replace(' ', "_"))
}

/// **The groups the game moves an animal by**, which its file must keep:
/// the code finds a bone by the name of the group it is in (`gait_named`),
/// so a file that lost one draws an animal that cannot walk, fly or rear --
/// and is refused, with the built-in model drawn instead and the missing
/// name printed.
///
/// What every one means is in `assets/models/README.md`. A snake's lengths
/// are `coil 0`, `coil 1`, ... down from the head, as many as the file has;
/// only the first is required.
pub(crate) fn required_groups(species: Species) -> &'static [&'static str] {
    use Species::*;
    match species {
        _ if species.is_snake() && matches!(species, Cobra | Python) => &["coil 0 unposed", "posed"],
        _ if species.is_snake() => &["coil 0"],
        Duck | Fowl | Gull => &["still", "head", "leg_front", "leg_back", "folded", "wing left", "wing right"],
        Fish | Cod | Herring | Pike | Trout | Frog => &["still", "leg_front", "leg_back"],
        Turtle => &["still", "unposed", "leg_front", "leg_back"],
        _ => &["still", "head", "leg_front", "leg_back"],
    }
}

/// The parts of `species` read from `doc`, refused if a group the code
/// moves it by is missing (`required_groups`).
pub(crate) fn species_parts(doc: &Document, species: Species) -> Result<Vec<Part>, String> {
    let mut parts = animal_parts(doc)?;
    // What each part is drawn tucked by while it moves: kept beside the
    // files, by the box's name (`animal_tucks`).
    for part in &mut parts {
        part.tuck = crate::logic::animal_tucks::tuck(species, part.name);
    }
    for &wanted in required_groups(species) {
        if !parts.iter().any(|part| gait_group(part.gait).0 == wanted) {
            return Err(format!(
                "there is no group \"{wanted}\", and the game moves a {} by it (assets/models/README.md)",
                species.name()
            ));
        }
    }
    Ok(parts)
}

/// Every model, read.
pub(crate) struct Library {
    /// By `species as usize`.
    animals: Vec<&'static [Part]>,
    /// The herd stallion (`STALLION_FILE`).
    stallion: &'static [Part],
    /// A horse's tack (`TACK_FILE`).
    tack: &'static [TackBox],
    /// By `species as usize`: what its carcass rots to (`skeleton_file`).
    skeletons: Vec<&'static [Part]>,
    /// By `prop as usize`.
    props: Vec<&'static [PropBox]>,
    /// The player (`player_file`, `player.bbmodel`).
    player: &'static crate::logic::player_file::PlayerModel,
    /// The items built of parts, by their row's name (`item_parts`).
    items: Vec<(&'static str, &'static crate::logic::item_parts::PartsModel)>,
}

static LIBRARY: OnceLock<Library> = OnceLock::new();

/// Reads every model, preferring `<assets_dir>/models` to the built-in
/// copies. Called once, at start-up, before anything is drawn.
pub fn load(assets_dir: &Path) {
    let library = Library::read(Some(&assets_dir.join("models")));
    if LIBRARY.set(library).is_err() {
        eprintln!("warning: the models were drawn before they were loaded; the built-in ones stay");
    }
}

fn library() -> &'static Library {
    LIBRARY.get_or_init(|| Library::read(None))
}

/// The model of a species.
#[inline]
pub fn animal(species: Species) -> &'static [Part] {
    library().animals[species as usize]
}

/// The herd stallion's model.
#[inline]
pub fn stallion() -> &'static [Part] {
    library().stallion
}

/// Every box of tack a horse can wear, in the order they are drawn.
#[inline]
pub(crate) fn tack() -> &'static [TackBox] {
    library().tack
}

/// The skeleton of a species.
#[inline]
pub fn skeleton(species: Species) -> &'static [Part] {
    library().skeletons[species as usize]
}

/// The player's figure.
#[inline]
pub fn player() -> &'static crate::logic::player_file::PlayerModel {
    library().player
}

/// The boxes of a prop.
#[inline]
pub(crate) fn prop(prop: Prop) -> &'static [PropBox] {
    library().props[prop as usize]
}

/// The parts of an item, by its row's name in `blocks.toml`, if it has a
/// file (`item_parts`). Asked once a row, while the atlas is built.
pub(crate) fn item(row: &str) -> Option<&'static crate::logic::item_parts::PartsModel> {
    library().items.iter().find(|(name, _)| *name == row).map(|(_, parts)| *parts)
}

/// Every row that has a parts model.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn item_rows() -> impl Iterator<Item = &'static str> {
    library().items.iter().map(|(name, _)| *name)
}

impl Library {
    /// Every model from `disk` where it has a file that reads, else the
    /// built-in one.
    pub(crate) fn read(disk: Option<&Path>) -> Library {
        let slots = Species::ALL.iter().map(|&s| s as usize).max().unwrap_or(0) + 1;
        let mut animals: Vec<&'static [Part]> = vec![&[]; slots];
        let mut skeletons: Vec<&'static [Part]> = vec![&[]; slots];
        for &species in Species::ALL {
            let parts = read_one(disk, &animal_file(species), |doc| species_parts(doc, species));
            animals[species as usize] = Box::leak(parts.into_boxed_slice());
            let bones = read_one(disk, &skeleton_file(species), skeleton_bones);
            skeletons[species as usize] = Box::leak(bones.into_boxed_slice());
        }
        let stallion = Box::leak(read_one(disk, STALLION_FILE, |doc| species_parts(doc, Species::Horse)).into_boxed_slice());
        let tack = Box::leak(read_one(disk, TACK_FILE, tack_boxes).into_boxed_slice());
        let props = Prop::ALL
            .iter()
            .map(|p| &*Box::leak(read_one(disk, p.file(), prop_boxes).into_boxed_slice()))
            .collect();
        let player = Box::leak(Box::new(read_one(
            disk,
            crate::logic::player_file::FILE,
            crate::logic::player_file::PlayerModel::from_document,
        )));
        // **The built-in list is the list of items**, as `Prop::ALL` is of
        // props: a file beside the game replaces one, and a file nobody
        // built in is not looked for -- a row gains a model by a rebuild,
        // which is what puts it in the APK too.
        let items = crate::embedded::MODELS
            .iter()
            .filter_map(|(path, _)| path.strip_prefix(crate::logic::item_parts::FOLDER)?.strip_suffix(".bbmodel"))
            .map(|row| {
                let parts = read_one(disk, &crate::logic::item_parts::file(row), crate::logic::item_parts::parts_of);
                (row, &*Box::leak(Box::new(parts)))
            })
            .collect();
        Library { animals, stallion, tack, skeletons, props, player, items }
    }

    #[cfg(test)]
    pub(crate) fn animal(&self, species: Species) -> &'static [Part] {
        self.animals[species as usize]
    }

    #[cfg(test)]
    pub(crate) fn prop(&self, prop: Prop) -> &'static [PropBox] {
        self.props[prop as usize]
    }
}

fn read_one<T>(disk: Option<&Path>, file: &str, convert: impl Fn(&Document) -> Result<T, String>) -> T {
    if let Some(path) = disk.map(|dir| dir.join(file)).filter(|path| path.is_file()) {
        let read = std::fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|text| Document::parse(&text))
            .and_then(|doc| convert(&doc));
        match read {
            Ok(model) => return model,
            Err(e) => eprintln!("warning: {}: {e}; drawing the built-in model instead", path.display()),
        }
    }
    let text = crate::embedded::model(file).unwrap_or_else(|| panic!("{file} is not in embedded::MODELS"));
    Document::parse(text)
        .and_then(|doc| convert(&doc))
        .unwrap_or_else(|e| panic!("the built-in {file} does not read: {e}"))
}

/// A name from a file, for a field that is `&'static str` because the
/// tables it replaces were. Read once per start, so what leaks is a few
/// kilobytes, once.
fn leak(name: &str) -> &'static str {
    Box::leak(name.to_string().into_boxed_str())
}

/// An `f32` as the decimal a person wrote it as, widened.
///
/// `-0.3f32 as f64` is `-0.30000001192092896`, and a file of numbers like
/// that is unreadable. The shortest decimal that reads back as the same
/// `f32` is what was typed into the table, and reading it back narrows to
/// the same bits.
fn decimal(x: f32) -> f64 {
    format!("{x}").parse().unwrap_or(x as f64)
}

/// A number read from a file, narrowed to the `f32` a table held.
///
/// **Rounded to a millionth first**, as `bbmodel` writes it: a centre is
/// computed as the middle of a from and a to less the root's lift, and
/// a fish's head at y = 0 came back as -1.1e-16 -- nothing on screen, and a
/// different vertex to the bit from the table it was written from.
///
/// Only when the millionth is noise, though: a number a real digit off it
/// (`bbmodel::number` writes such a one to a billionth -- a bone lying at an
/// angle) is narrowed as it is, or it comes back a bit off.
fn narrow(x: f64) -> f32 {
    let typed = (x * 1e6).round() / 1e6;
    // `+ 0.0` turns the negative zero that rounding -1.1e-16 gives into the
    // zero a table wrote: the same place, and not the same bits.
    let x = if (typed - x).abs() < 1e-9 { typed } else { x };
    (x + 0.0) as f32
}

/// How many pixels one square of an animal's sheet is, in the shipped
/// pictures and so in the files' `uv`s.
const TILE: u32 = 16;

/// Where a skin's square is on the sheet, in `uv` units: left, top, right,
/// bottom.
fn tile_uv(skin: Skin) -> [f64; 4] {
    let slot = skin.slot() as u32;
    let (column, row) = (slot % SHEET_COLUMNS, slot / SHEET_COLUMNS);
    [column * TILE, row * TILE, (column + 1) * TILE, (row + 1) * TILE].map(|n| n as f64)
}

/// The rectangle of the sheet one face of an animal's part wears, in `uv`
/// units: the square of its skin, from the texel its part names
/// (`Part::cuts`), exactly as many texels as the face is sixteenths -- which
/// is what the game draws, so Blockbench shows the same piece.
fn face_uv_of(part: &Part, face: usize) -> [f64; 4] {
    let [left, top, _, _] = tile_uv(skin_of(part, face));
    let [_, _, du, dv] = crate::logic::animal_model::material_cut(part.size, face);
    let [u, v] = part.cuts[face].map(f64::from);
    let (wide, high) = (decimal(du) * TILE as f64, decimal(dv) * TILE as f64);
    [left + u, top + v, left + u + wide, top + v + high]
}

/// The group a gait is written as: its name and the x of its origin.
///
/// A snake's length carries its place in the name (`coil 3`), because the
/// origin's x is the one number a group has and a wing already spends it.
fn gait_group(gait: Gait) -> (String, f64) {
    match gait {
        Gait::Still => ("still".into(), 0.0),
        Gait::LegFront => ("leg_front".into(), 0.0),
        Gait::LegBack => ("leg_back".into(), 0.0),
        Gait::Head => ("head".into(), 0.0),
        Gait::Folded => ("folded".into(), 0.0),
        Gait::Wing(hinge) if hinge < 0 => ("wing left".into(), f64::from(hinge) * 0.5),
        Gait::Wing(hinge) => ("wing right".into(), f64::from(hinge) * 0.5),
        Gait::Coil(n) => (format!("coil {n}"), 0.0),
        Gait::CoilUnposed(n) => (format!("coil {n} unposed"), 0.0),
        Gait::Posed => ("posed".into(), 0.0),
        Gait::Unposed => ("unposed".into(), 0.0),
    }
}

/// The gait a group means, if its name starts with one.
fn gait_named(group: &Group) -> Result<Option<Gait>, String> {
    let mut words = group.name.split_whitespace();
    Ok(Some(match words.next().unwrap_or("") {
        "still" => Gait::Still,
        "head" => Gait::Head,
        "leg_front" => Gait::LegFront,
        "leg_back" => Gait::LegBack,
        "folded" => Gait::Folded,
        "posed" => Gait::Posed,
        "unposed" => Gait::Unposed,
        "coil" => {
            let n = words.next().and_then(|w| w.parse::<i8>().ok()).filter(|n| *n >= 0);
            let Some(n) = n else {
                return Err(format!("the group \"{}\" is a coil with no place: \"coil 3\" is the fourth length", group.name));
            };
            match words.next() {
                None => Gait::Coil(n),
                Some("unposed") => Gait::CoilUnposed(n),
                Some(other) => {
                    return Err(format!("the group \"{}\" says \"{other}\" after its coil, and only \"unposed\" means anything", group.name))
                }
            }
        }
        "wing" => {
            // In half-sixteenths: see `Gait::Wing`.
            let x = group.origin[0];
            let hinge = (x * 2.0).round();
            if (x * 2.0 - hinge).abs() > 1e-6 || !(-128.0..=127.0).contains(&hinge) {
                return Err(format!(
                    "the group \"{}\" hinges its wing at x = {x}, and a hinge is a whole number of half-sixteenths",
                    group.name
                ));
            }
            Gait::Wing(hinge as i8)
        }
        _ => return Ok(None),
    }))
}

/// An animal as a Blockbench project.
///
/// `source` carries the sheet inside the file (`--export-models`); without
/// it the texture points at the sheet in `assets/textures`, which is what
/// the shipped files do.
pub(crate) fn animal_project(species: Species, parts: &[Part], source: Option<String>) -> Json {
    model_project(species.name(), species as u32 + 1, species, parts, source)
}

/// The herd stallion as a Blockbench project (`STALLION_FILE`).
pub(crate) fn stallion_project(parts: &[Part], source: Option<String>) -> Json {
    model_project("horse stallion", 0x300, Species::Horse, parts, source)
}

/// A skeleton as a Blockbench project (`skeleton_file`): bones on the
/// species' own sheet, a leg lying at an angle turned about the vertical.
pub(crate) fn skeleton_project(species: Species, bones: &[Part], source: Option<String>) -> Json {
    model_project(&format!("{} skeleton", species.name()), 0x400 + species as u32, species, bones, source)
}

/// How far up a model's middle is from its floor: the file stands it on
/// y = 0 and the table's origin was the animal's middle.
fn lift_of(parts: &[Part]) -> f64 {
    let lift = -parts.iter().map(|p| decimal(p.at[1]) - decimal(p.size[1]) / 2.0).fold(f64::INFINITY, f64::min);
    (lift * 1e6).round() / 1e6
}

fn model_project(name: &str, seed: u32, species: Species, parts: &[Part], source: Option<String>) -> Json {
    // Stood on the grid, the way the `.obj` is: the file's floor is y = 0
    // and the table's origin was the animal's middle.
    let lift = lift_of(parts);

    let mut elements = Vec::new();
    let mut groups: Vec<(Gait, Vec<Json>)> = Vec::new();
    for (index, part) in parts.iter().enumerate() {
        let uuid = bbmodel::uuid(seed, index);
        let at = part.at.map(decimal);
        let size = part.size.map(decimal);
        let from = [at[0] - size[0] / 2.0, at[1] - size[1] / 2.0 + lift, at[2] - size[2] / 2.0];
        let to = [from[0] + size[0], from[1] + size[1], from[2] + size[2]];
        // The joint: the top of the box unless the table named one -- the
        // point the game swings the part about (`Part::pivot`), so a person
        // animating it in Blockbench turns it where the game does.
        let origin = match part.pivot {
            None => [at[0], at[1] + size[1] / 2.0 + lift, at[2]],
            Some([y, z]) => [at[0], decimal(y) + lift, decimal(z)],
        };
        let faces = std::array::from_fn(|face| (face_uv_of(part, face), 0));
        let element = bbmodel::element(part.name, &uuid, from, to, origin, faces);
        // A bone lying at an angle (`Part::turn`): about the vertical through
        // its middle, which is where its origin already is.
        let element = match part.turn {
            0.0 => element,
            turn => bbmodel::turned(element, [0.0, decimal(turn).to_degrees(), 0.0]),
        };
        elements.push(element);
        match groups.iter_mut().find(|(gait, _)| *gait == part.gait) {
            Some((_, children)) => children.push(bbmodel::text(&uuid)),
            None => groups.push((part.gait, vec![bbmodel::text(&uuid)])),
        }
    }
    let children = groups
        .into_iter()
        .enumerate()
        .map(|(index, (gait, children))| {
            let (name, x) = gait_group(gait);
            bbmodel::group(&name, &bbmodel::uuid(seed, 0x1000 + index), [x, lift, 0.0], children)
        })
        .collect();
    let root = bbmodel::group(name, &bbmodel::uuid(seed, 0xF0), [0.0, lift, 0.0], children);

    let sheet = sheet_of(species);
    let leaf = Path::new(sheet).file_name().and_then(|s| s.to_str()).unwrap_or("hide.png");
    let relative = format!("../../textures/{sheet}");
    let relative = source.is_none().then_some(relative.as_str());
    let texture = bbmodel::texture(leaf, &bbmodel::uuid(seed, 0xF1), relative, source);
    bbmodel::project(name, [SHEET_COLUMNS * TILE, SHEET_ROWS * TILE], elements, vec![root], vec![texture])
}

/// An animal from its project. See the module notes for what each thing
/// in the file means.
pub(crate) fn animal_parts(doc: &Document) -> Result<Vec<Part>, String> {
    parts_of(doc, false)
}

/// A skeleton from its project: an animal's parts, except that a bone may
/// lie turned about the vertical (`Part::turn`) -- a leg on the ground
/// angled forward -- and about nothing else.
pub(crate) fn skeleton_bones(doc: &Document) -> Result<Vec<Part>, String> {
    parts_of(doc, true)
}

fn parts_of(doc: &Document, turning: bool) -> Result<Vec<Part>, String> {
    let tile = [doc.resolution[0] / SHEET_COLUMNS as f64, doc.resolution[1] / SHEET_ROWS as f64];
    let mut parts = Vec::with_capacity(doc.elements.len());
    for element in &doc.elements {
        let name = &element.name;
        let root = match element.groups.first() {
            Some(root) if gait_named(root)?.is_none() => root,
            _ => {
                return Err(format!(
                    "\"{name}\" is not inside the animal's own group, whose origin is the animal's centre"
                ))
            }
        };
        let [across, upright, along] = element.rotation;
        let turn = if turning && across == 0.0 && along == 0.0 {
            // Degrees in the file, radians in the game; not `narrow`ed, which
            // rounds radians to a millionth and would move the leg's end.
            upright.to_radians() as f32
        } else if element.rotation.iter().any(|&r| r != 0.0) {
            return Err(if turning {
                format!("\"{name}\" is turned about more than the vertical, and a bone lies flat on the ground")
            } else {
                format!("\"{name}\" is rotated, and a living part only turns as it walks")
            });
        } else {
            0.0
        };
        let lift = root.origin[1];
        let size: [f64; 3] = std::array::from_fn(|a| element.to[a] - element.from[a]);
        if size.iter().any(|&s| s < 0.0) {
            return Err(format!("\"{name}\" has a \"to\" below its \"from\""));
        }
        let at = [
            (element.from[0] + element.to[0]) / 2.0,
            (element.from[1] + element.to[1]) / 2.0 - lift,
            (element.from[2] + element.to[2]) / 2.0,
        ];

        let mut skins = [Skin::Hide; 6];
        let mut cuts = [[0u8; 2]; 6];
        for (face, skin) in skins.iter_mut().enumerate() {
            let Some(drawn) = &element.faces[face] else {
                return Err(format!("\"{name}\" has no {} face", bbmodel::FACE_NAMES[face]));
            };
            let [x1, y1, x2, y2] = drawn.uv;
            // The square the face starts in. A hair in, so a uv written as
            // 15.9999 is not taken for the square to its left.
            let column = ((x1.min(x2) + 1e-3) / tile[0]).floor();
            let row = ((y1.min(y2) + 1e-3) / tile[1]).floor();
            // ...and where in that square it starts, in texels of the
            // sixteen-texel picture (`Part::cuts`). How far the rectangle
            // runs is not read: the game cuts a piece the face's own size,
            // one texel to a sixteenth, whatever the file says -- a file
            // whose rectangle is another size is a Blockbench preview that
            // disagrees with the game, which `every_face_of_every_model_is_on_the_texel_grid`
            // holds the shipped files to, and not a reason to stretch.
            let texel = |along: f64, start: f64, tile: f64| {
                ((along - start * tile) * TILE as f64 / tile).round().clamp(0.0, TILE as f64 - 1.0) as u8
            };
            cuts[face] = [texel(x1.min(x2), column, tile[0]), texel(y1.min(y2), row, tile[1])];
            let slot = row * SHEET_COLUMNS as f64 + column;
            *skin = usize::try_from(slot as i64)
                .ok()
                .filter(|_| column >= 0.0 && column < SHEET_COLUMNS as f64)
                .and_then(|slot| Skin::ALL.get(slot).copied())
                .ok_or_else(|| {
                    format!("the {} face of \"{name}\" is off the sheet", bbmodel::FACE_NAMES[face])
                })?;
        }
        let skin = skins[0];
        if skins[1] != skin || skins[4] != skin {
            return Err(format!(
                "\"{name}\" wears {skin:?} on top but {:?} underneath and {:?} behind; only its north (front), \
                 east and west faces may wear something else",
                skins[1], skins[4]
            ));
        }
        let front = (skins[5] != skin).then_some(skins[5]);
        let sides = (skins[2] != skin || skins[3] != skin).then_some((skins[2], skins[3]));

        let mut gait = Gait::Still;
        for group in element.groups.iter().rev() {
            if let Some(named) = gait_named(group)? {
                gait = named;
                break;
            }
        }

        let top = at[1] + size[1] / 2.0;
        let joint = [element.origin[1] - lift, element.origin[2]];
        let pivot = if (joint[0] - top).abs() < 1e-6 && (joint[1] - at[2]).abs() < 1e-6 {
            None
        } else {
            Some(joint.map(narrow))
        };

        parts.push(Part {
            name: leak(name),
            at: at.map(narrow),
            size: size.map(narrow),
            skin,
            front,
            sides,
            gait,
            pivot,
            cuts,
            turn,
            tuck: [0.0; 6],
        });
    }
    if parts.is_empty() {
        return Err("there are no boxes in it".into());
    }
    Ok(parts)
}

/// When a box of tack is worn: the group it is in, what that group needs
/// set among `horse::TACK_*` and what it needs clear, and whether it rides
/// the head (nods with it, about the head's joint) rather than the body.
///
/// **Groups, not one group a piece**: a stirrup hangs in one place empty
/// and in another under a rider's boot, so the saddle's two pairs of irons
/// are two groups beside the saddle's own, and the reins a group beside
/// the halter's.
const TACK_GROUPS: [(&str, u8, u8, bool); 6] = {
    use primitive_shared::horse::{TACK_BAGS, TACK_HALTER, TACK_RIDDEN, TACK_SADDLE};
    [
        ("saddle", TACK_SADDLE, 0, false),
        ("saddle unridden", TACK_SADDLE, TACK_RIDDEN, false),
        ("saddle ridden", TACK_SADDLE | TACK_RIDDEN, 0, false),
        ("bags", TACK_BAGS, 0, false),
        ("halter", TACK_HALTER, 0, true),
        ("halter ridden", TACK_HALTER | TACK_RIDDEN, 0, true),
    ]
};

/// A horse's tack as a Blockbench project (`TACK_FILE`), in the horse's
/// own frame -- stood on y = 0 as `horse` is, so the two open side by side
/// with the saddle on the back -- each texture a material, as a prop's is.
pub(crate) fn tack_project(tack: &[TackBox], horse: &[Part]) -> Json {
    let seed = 0x500;
    let lift = lift_of(horse);
    let head = horse.iter().find(|part| part.name == "head");
    let joint = head.map_or([0.0, 0.0], |head| head.pivot.unwrap_or([head.at[1] + head.size[1] * 0.5, head.at[2]]));
    let mut materials: Vec<Material> = Vec::new();
    let mut elements = Vec::new();
    let mut groups: Vec<Vec<Json>> = vec![Vec::new(); TACK_GROUPS.len()];
    for (index, strap) in tack.iter().enumerate() {
        if !materials.contains(&strap.of) {
            materials.push(strap.of);
        }
        let texture = materials.iter().position(|&m| m == strap.of).unwrap_or(0);
        let uuid = bbmodel::uuid(seed, index);
        let from = [decimal(strap.from[0]), decimal(strap.from[1]) + lift, decimal(strap.from[2])];
        let to = [decimal(strap.to[0]), decimal(strap.to[1]) + lift, decimal(strap.to[2])];
        let size = std::array::from_fn(|a| strap.to[a] - strap.from[a]);
        // The piece the game cuts (`animal_model::append_tack`), so
        // Blockbench previews what is drawn: leather from inside its laced
        // margin, two texels in.
        let start = if strap.of == Material::Leather { 2.0 } else { 0.0 };
        let faces = std::array::from_fn(|face| {
            let [_, _, du, dv] = crate::logic::animal_model::material_cut(size, face);
            ([start, start, start + decimal(du) * 16.0, start + decimal(dv) * 16.0], texture)
        });
        let centre = std::array::from_fn(|a| (from[a] + to[a]) / 2.0);
        elements.push(bbmodel::element(strap.name, &uuid, from, to, centre, faces));
        let group = TACK_GROUPS
            .iter()
            .position(|&(_, needs, refuses, on_head)| (needs, refuses, on_head) == (strap.needs, strap.refuses, strap.on_head))
            .expect("every strap is in one of the tack's groups");
        groups[group].push(bbmodel::text(&uuid));
    }
    let children = TACK_GROUPS
        .iter()
        .zip(groups)
        .enumerate()
        .filter(|(_, (_, members))| !members.is_empty())
        .map(|(index, (&(name, _, _, on_head), members))| {
            let origin = if on_head { [0.0, decimal(joint[0]) + lift, decimal(joint[1])] } else { [0.0, lift, 0.0] };
            bbmodel::group(name, &bbmodel::uuid(seed, 0x1000 + index), origin, members)
        })
        .collect();
    let root = bbmodel::group("horse tack", &bbmodel::uuid(seed, 0xF0), [0.0, lift, 0.0], children);
    let textures = materials
        .iter()
        .enumerate()
        .map(|(index, m)| bbmodel::texture(m.name(), &bbmodel::uuid(seed, 0x2000 + index), None, None))
        .collect();
    bbmodel::project("horse tack", [16, 16], elements, vec![root], textures)
}

/// A horse's tack from its project. Every box is in one of `TACK_GROUPS`,
/// inside a root group whose `origin` is the horse's middle (as an
/// animal's is), and made of one material: `leather`, `wool` or `iron`.
pub(crate) fn tack_boxes(doc: &Document) -> Result<Vec<TackBox>, String> {
    let mut boxes = Vec::with_capacity(doc.elements.len());
    for element in &doc.elements {
        let name = &element.name;
        let Some(root) = element.groups.first() else {
            return Err(format!("\"{name}\" is not inside the tack's own group, whose origin is the horse's centre"));
        };
        let lift = root.origin[1];
        let worn = element.groups.iter().rev().find_map(|group| TACK_GROUPS.iter().find(|row| row.0 == group.name));
        let Some(&(_, needs, refuses, on_head)) = worn else {
            let known: Vec<&str> = TACK_GROUPS.iter().map(|row| row.0).collect();
            return Err(format!("\"{name}\" is in no group that says when it is worn: {}", known.join(", ")));
        };
        if element.rotation.iter().any(|&r| r != 0.0) {
            return Err(format!("\"{name}\" is rotated, and tack lies square on the horse"));
        }
        let mut textures = element.faces.iter().map(|face| face.as_ref().and_then(|f| f.texture));
        let first = textures.next().flatten();
        if textures.any(|t| t != first) {
            return Err(format!("\"{name}\" wears more than one texture, and a box is made of one material"));
        }
        let texture = first
            .and_then(|t| doc.textures.get(t))
            .ok_or_else(|| format!("\"{name}\" has a face with no texture"))?;
        let of = [Material::Leather, Material::Wool, Material::Iron]
            .into_iter()
            .find(|m| m.name() == texture)
            .ok_or_else(|| format!("\"{name}\" wears \"{texture}\", and tack is leather, wool or iron"))?;
        let down = [0.0, lift, 0.0];
        boxes.push(TackBox {
            name: leak(name),
            from: std::array::from_fn(|a| narrow(element.from[a] - down[a])),
            to: std::array::from_fn(|a| narrow(element.to[a] - down[a])),
            of,
            on_head,
            needs,
            refuses,
        });
    }
    if boxes.is_empty() {
        return Err("there are no boxes in it".into());
    }
    Ok(boxes)
}

/// Where a face of a prop's box sits on a sixteen-texel picture: the piece
/// under it, which is what the game draws on a material (`push_box`). For
/// Blockbench's preview only -- the game does not read it back.
#[cfg_attr(not(test), allow(dead_code))]
fn prop_uv(from: [f64; 3], to: [f64; 3], face: usize) -> [f64; 4] {
    match face {
        0 | 1 => [from[0], from[2], to[0], to[2]],
        2 | 3 => [from[2], 16.0 - to[1], to[2], 16.0 - from[1]],
        _ => [from[0], 16.0 - to[1], to[0], 16.0 - from[1]],
    }
}

/// A prop as a Blockbench project.
///
/// Nothing in the game writes one -- the shipped files came from the one-off
/// export, and a player edits them in Blockbench -- but it is the inverse
/// the reader is held to (`a_model_read_back_from_its_file_is_the_model_that_was_written`),
/// and the way to write a new prop out of boxes built in code.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn prop_project(prop: Prop, boxes: &[PropBox]) -> Json {
    let seed = 0x100 + prop as u32;
    let mut materials: Vec<Material> = Vec::new();
    for piece in boxes {
        if !materials.contains(&piece.material) {
            materials.push(piece.material);
        }
    }
    let mut elements = Vec::new();
    let mut outliner = Vec::new();
    let mut loaded = Vec::new();
    let mut bare = Vec::new();
    let mut inside = Vec::new();
    for (index, piece) in boxes.iter().enumerate() {
        let uuid = bbmodel::uuid(seed, index);
        let from = piece.from.map(decimal);
        let to = piece.to.map(decimal);
        let texture = materials.iter().position(|&m| m == piece.material).unwrap_or(0);
        let faces = std::array::from_fn(|face| (prop_uv(from, to, face), texture));
        let centre = std::array::from_fn(|a| (from[a] + to[a]) / 2.0);
        let element = match piece.tilt {
            None => bbmodel::element(piece.name, &uuid, from, to, centre, faces),
            Some(tilt) => {
                let mut rotation = [0.0; 3];
                rotation[tilt.axis] = decimal(tilt.degrees);
                bbmodel::turned(
                    bbmodel::element(piece.name, &uuid, from, to, tilt.origin.map(decimal), faces),
                    rotation,
                )
            }
        };
        elements.push(element);
        if piece.loaded {
            loaded.push(bbmodel::text(&uuid));
        } else if piece.bare {
            bare.push(bbmodel::text(&uuid));
        } else if piece.inside {
            inside.push(bbmodel::text(&uuid));
        } else {
            outliner.push(bbmodel::text(&uuid));
        }
    }
    if !loaded.is_empty() {
        outliner.push(bbmodel::group("loaded", &bbmodel::uuid(seed, 0xF0), [8.0, 0.0, 8.0], loaded));
    }
    if !bare.is_empty() {
        outliner.push(bbmodel::group("bare", &bbmodel::uuid(seed, 0xF1), [8.0, 0.0, 8.0], bare));
    }
    if !inside.is_empty() {
        outliner.push(bbmodel::group("inside", &bbmodel::uuid(seed, 0xF2), [8.0, 0.0, 8.0], inside));
    }
    let textures = materials
        .iter()
        .enumerate()
        .map(|(index, m)| bbmodel::texture(m.name(), &bbmodel::uuid(seed, 0x2000 + index), None, None))
        .collect();
    let name = Path::new(prop.file()).file_stem().and_then(|s| s.to_str()).unwrap_or("model");
    bbmodel::project(name, [16, 16], elements, outliner, textures)
}

/// A prop from its project.
pub(crate) fn prop_boxes(doc: &Document) -> Result<Vec<PropBox>, String> {
    let mut boxes = Vec::with_capacity(doc.elements.len());
    for element in &doc.elements {
        let name = &element.name;
        // **Turned about one axis or none** (`mesh::Swing` says why not
        // three), and about its own `origin`, as Blockbench turns it.
        let turned: Vec<usize> = (0..3).filter(|&a| element.rotation[a] != 0.0).collect();
        let tilt = match turned[..] {
            [] => None,
            [axis] => Some(crate::engine::mesh::Tilt {
                axis,
                origin: element.origin.map(narrow),
                degrees: narrow(element.rotation[axis]),
            }),
            _ => {
                return Err(format!(
                    "\"{name}\" is turned about more than one axis, and a box of a block turns about one:                      the order Blockbench turns three in is not in the file"
                ))
            }
        };
        let mut textures = element.faces.iter().map(|face| face.as_ref().and_then(|f| f.texture));
        let first = textures.next().flatten();
        if textures.any(|t| t != first) {
            return Err(format!("\"{name}\" wears more than one texture, and a box is made of one material"));
        }
        let texture = first
            .and_then(|t| doc.textures.get(t))
            .ok_or_else(|| format!("\"{name}\" has a face with no texture"))?;
        let material = Material::ALL.iter().copied().find(|m| m.name() == texture).ok_or_else(|| {
            let known: Vec<&str> = Material::ALL.iter().map(|m| m.name()).collect();
            format!("\"{name}\" wears \"{texture}\", which is none of the materials: {}", known.join(", "))
        })?;
        boxes.push(PropBox {
            name: leak(name),
            from: element.from.map(narrow),
            to: element.to.map(narrow),
            material,
            loaded: element.groups.iter().any(|g| g.name.split_whitespace().next() == Some("loaded")),
            bare: element.groups.iter().any(|g| g.name.split_whitespace().next() == Some("bare")),
            inside: element.groups.iter().any(|g| g.name.split_whitespace().next() == Some("inside")),
            tilt,
        });
    }
    if boxes.is_empty() {
        return Err("there are no boxes in it".into());
    }
    Ok(boxes)
}

#[cfg(test)]
#[path = "models_tests.rs"]
mod tests;

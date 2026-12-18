//! **The player's figure, read from `assets/models/player.bbmodel`.**
//!
//! "Вынеси модели игрока в ассеты": every box, joint and attachment point
//! of the figure was a table in `player_model`, and changing a head meant a
//! rebuild. It is a file now, read at start-up beside the animals
//! (`models::load`), a copy beside the game preferred to the built-in one.
//!
//! ## Why a Blockbench project, when it was TOML
//!
//! "Хочу bbmodel для игрока": the owner draws in Blockbench, and a figure in
//! a format of the game's own is a figure nobody can open in it. The TOML
//! was chosen because Blockbench seemed to keep too little of the player --
//! a net per limb cut into bands, joints that are not a box's corners, the
//! garments' bands, the fist -- and every one of those turned out to have a
//! Blockbench thing that says it without smuggling it through a name:
//!
//! * **a joint is a group's `origin`** -- a bone, which is what Blockbench
//!   calls a group -- and the two pivots that are not a bone's (where an
//!   arm and a leg are spread out from) and the fist are **locators** in
//!   the bone they ride with;
//! * **a band of a limb is a cube's per-face `uv`**: an upper arm wears the
//!   top half of the arm's unfolded box and a forearm the bottom half, which
//!   is what the file says face by face, and what Blockbench draws;
//! * **a garment's band is a hidden cube** named `<slot> over <part>`, in
//!   the garments' picture: switched on in Blockbench it shows where a tunic
//!   is worn; the game reads only how high it runs;
//! * **the rucksack is a cube** called `pack`, in the garments' picture.
//!
//! Rejected: keeping the TOML and writing a `.bbmodel` beside it -- two
//! copies of one figure, and the one Blockbench edits is the one not read.
//! `assets/models/player.bbmodel` was written from the TOML by `project`
//! below, which stays as the inverse of the reader and is held to it.
//!
//! ## What the file must have
//!
//! **The bones, by these names** (`BONES`): the animation is code
//! (`player_pose`), and it finds what to turn by name. A file that renames
//! one is refused, not drawn with a limb that never moves:
//!
//! | group         | its origin is            | holds the cube    |
//! |---------------|--------------------------|-------------------|
//! | `torso`       | the hips                 | `torso`, `pack`   |
//! | `head`        | the neck                 | `head`            |
//! | `upper right` | the shoulder             | `arm right`       |
//! | `fore right`  | the elbow (back of arm)  | `forearm right`   |
//! | `thigh right` | the hip                  | `leg right`       |
//! | `shin right`  | the knee (front of leg)  | `shin right`      |
//!
//! and the same `left`, mirrored across x. The locators `armpit right`
//! (in `upper right`), `hip edge right` (in `thigh right`), and `fist
//! right`, `palm right`, `held block right` (in `fore right`) say the rest.
//! The game reads the right side and draws the left as its mirror.
//!
//! **Every cube unturned, and every face a piece of one unfolded box**: a
//! limb's sides are cut from the classic net of the whole limb
//! (`player_model::limb_net`), so the skins painted for it (`tools/textures/skins.py`,
//! 64x32) are worn as painted. The `uv`s are read, not trusted: a face that
//! is not where that net puts it is refused with the cube's name.
//!
//! ## What happens to a file that does not read
//!
//! The animals' rule: a warning naming the file and the reason, and the
//! built-in figure. A half-finished edit should not cost a player their
//! world.

use primitive_shared::equipment::Slot;

use crate::logic::bbmodel::{self, Document, Element, Json};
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

/// **The groups the animation turns, by the names it finds them by**, in
/// `ROWS`' order: what a `player.bbmodel` must have (see the module's
/// table).
pub const BONES: [&str; PART_COUNT] = [
    "head",
    "torso",
    "upper right",
    "fore right",
    "upper left",
    "fore left",
    "thigh right",
    "shin right",
    "thigh left",
    "shin left",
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

const SLOTS: [(&str, Slot); 7] = [
    ("head", Slot::Head),
    ("chest", Slot::Chest),
    ("legs", Slot::Legs),
    ("feet", Slot::Feet),
    ("back", Slot::Back),
    ("hands", Slot::Hands),
    ("shoulders", Slot::Shoulders),
];

fn slot_named(name: &str) -> Option<Slot> {
    SLOTS.iter().find(|(n, _)| *n == name).map(|&(_, slot)| slot)
}

fn slot_name(slot: Slot) -> &'static str {
    SLOTS.iter().find(|(_, s)| *s == slot).map_or("chest", |(n, _)| n)
}

/// A number from the file, as the `f32` a table held: `models::narrow`'s
/// rounding, for its reason.
fn narrow(x: f64) -> f32 {
    ((x * 1e6).round() / 1e6 + 0.0) as f32
}

fn narrow3(v: [f64; 3]) -> [f32; 3] {
    v.map(narrow)
}

/// `Part`'s `sheet`, `limb` and `band`.
type Net = ([f32; 2], [f32; 3], (f32, f32));

/// **Where a cube's net starts and how big the limb it is cut from is**,
/// out of its faces' `uv`s: the top face is the limb's crown at
/// `(x + d, y)`, the right side starts at `x`, and the limb runs down as
/// far as the lowest band of any cube wearing the same crown -- an upper arm
/// and a forearm are one picture. `(sheet, limb, band)`, `Part`'s terms.
fn net_of(cube: &Element, all: &[Element]) -> Result<Net, String> {
    let name = &cube.name;
    let face = |element: &Element, index: usize| -> Result<[f64; 4], String> {
        let face = element.faces[index]
            .as_ref()
            .ok_or_else(|| format!("\"{}\" has no {} face", element.name, bbmodel::FACE_NAMES[index]))?;
        let [x1, y1, x2, y2] = face.uv;
        Ok([x1.min(x2), y1.min(y2), x1.max(x2), y1.max(y2)])
    };
    let crown = face(cube, 0)?;
    let side = face(cube, 2)?;
    let front = face(cube, 5)?;
    let (w, d) = (crown[2] - crown[0], crown[3] - crown[1]);
    let top = crown[3];
    let mut bottom = front[3];
    for other in all {
        if other.faces[0].is_some() && other.faces[5].is_some() && face(other, 0)? == crown {
            bottom = bottom.max(face(other, 5)?[3]);
        }
    }
    let h = bottom - top;
    if !(w > 0.0 && d > 0.0 && h > 0.0) {
        return Err(format!("\"{name}\" wears a net with no size"));
    }
    let sheet = [narrow(side[0]), narrow(crown[1])];
    let limb = [narrow(w), narrow(h), narrow(d)];
    let band = (narrow((front[1] - top) / h), narrow((front[3] - top) / h));
    // Every face where the net puts it, or the file is a picture the game
    // would wear differently from the way Blockbench shows it.
    for index in 0..6 {
        let [x, y, fw, fh] = crate::logic::player_model::band_net(sheet, limb, index, band);
        let want = [x, y, x + fw, y + fh].map(f64::from);
        let got = face(cube, index)?;
        if want.iter().zip(got).any(|(a, b)| (a - b).abs() > 1e-3) {
            return Err(format!(
                "the {} face of \"{name}\" is at {got:?}, where the unfolded box of its limb puts it at {want:?}",
                bbmodel::FACE_NAMES[index]
            ));
        }
    }
    Ok((sheet, limb, band))
}

impl PlayerModel {
    /// Reads a figure out of the text of a Blockbench project.
    #[cfg(test)]
    pub fn parse(text: &str) -> Result<PlayerModel, String> {
        PlayerModel::from_document(&Document::parse(text)?)
    }

    /// Reads a figure out of a Blockbench project, or says what is wrong
    /// with it.
    pub fn from_document(doc: &Document) -> Result<PlayerModel, String> {
        let cube = |name: &str| {
            doc.elements.iter().find(|e| e.name == name).ok_or_else(|| format!("there is no cube called {name:?}"))
        };
        let bone = |name: &str| {
            doc.elements
                .iter()
                .flat_map(|e| &e.groups)
                .chain(doc.points.iter().flat_map(|p| &p.groups))
                .find(|g| g.name == name)
                .map(|g| narrow3(g.origin))
                .ok_or_else(|| format!("there is no group called {name:?}: the animation turns it by that name"))
        };
        let point = |name: &str| {
            doc.points.iter().find(|p| p.name == name).map(|p| p.position).ok_or_else(|| format!("there is no locator called {name:?}"))
        };
        for name in BONES {
            bone(name)?;
        }
        let mut parts = Vec::with_capacity(PART_COUNT);
        for (&(name, bone), group) in ROWS.iter().zip(BONES) {
            let element = cube(name)?;
            if element.groups.last().map(|g| g.name.as_str()) != Some(group) {
                return Err(format!("{name:?} is not in the group {group:?}, which is what turns it"));
            }
            if element.rotation.iter().any(|&r| r != 0.0) {
                return Err(format!("{name:?} is turned; the player's boxes stand square and the code turns them"));
            }
            let size = narrow3(std::array::from_fn(|i| element.to[i] - element.from[i]));
            if size.iter().any(|&v| !(v > 0.0 && v.is_finite())) {
                return Err(format!("{name:?} has a size that is not a size"));
            }
            let (sheet, limb, band) = net_of(element, &doc.elements)?;
            parts.push(Part {
                name,
                at: narrow3(std::array::from_fn(|i| (element.from[i] + element.to[i]) * 0.5)),
                size,
                bone,
                sheet,
                limb,
                band,
            });
        }
        let mut covers = Vec::new();
        for element in &doc.elements {
            let Some((slot, part)) = element.name.split_once(" over ") else { continue };
            let slot = slot_named(slot).ok_or_else(|| format!("{:?} is over {slot:?}, which is not a slot", element.name))?;
            let part = ROWS
                .iter()
                .position(|&(name, _)| name == part)
                .ok_or_else(|| format!("{:?} is over {part:?}, which is not a part", element.name))?;
            covers.push((part, slot, narrow(element.from[1]), narrow(element.to[1])));
        }
        // By part: the file keeps a garment beside the box it is over, and
        // which of a part's garments is read first changes nothing -- their
        // bands do not overlap (`player_model::bands`).
        covers.sort_by_key(|cover| cover.0);
        let pack = cube("pack")?;
        let (pack_sheet, ..) = net_of(pack, &doc.elements)?;
        let fist = point("fist right")?;
        let forearm = cube("forearm right")?;
        let from_fist = |at: [f64; 3]| narrow3(std::array::from_fn(|i| at[i] - fist[i]));
        Ok(PlayerModel {
            parts,
            hips: bone("torso")?,
            neck: bone("head")?,
            shoulder: bone("upper right")?,
            armpit: narrow3(point("armpit right")?),
            hip_edge: narrow3(point("hip edge right")?),
            elbow: bone("fore right")?,
            hip: bone("thigh right")?,
            knee: bone("shin right")?,
            fist: narrow(fist[1] - forearm.from[1].min(forearm.to[1])),
            palm: from_fist(point("palm right")?),
            block: from_fist(point("held block right")?),
            pack_min: narrow3(std::array::from_fn(|i| pack.from[i].min(pack.to[i]))),
            pack_max: narrow3(std::array::from_fn(|i| pack.from[i].max(pack.to[i]))),
            pack_sheet,
            covers,
        })
    }

    /// **The figure written as a Blockbench project**: the inverse of
    /// `from_document`, and what wrote `assets/models/player.bbmodel` out of
    /// the TOML it replaced. Both sides, mirrored, so the file opens as the
    /// whole figure; the skin and the garments' picture by path, so painting
    /// in Blockbench paints what the game loads.
    pub fn project(&self) -> Json {
        let mut w = Writer::default();
        let f = f64::from;
        let mirror = |p: [f32; 3], side: Side| [f(side.sign() * p[0].abs()), f(p[1]), f(p[2])];
        let word = |side: Side| if side == Side::Right { "right" } else { "left" };
        let faces = |sheet: [f32; 2], limb: [f32; 3], band: (f32, f32), texture: usize| -> [([f64; 4], usize); 6] {
            std::array::from_fn(|index| {
                let [x, y, fw, fh] = crate::logic::player_model::band_net(sheet, limb, index, band);
                ([f(x), f(y), f(x + fw), f(y + fh)], texture)
            })
        };
        // A part's bone: its cube, the garments over it, hidden, and then
        // whatever else rides on it.
        let bone = |w: &mut Writer, index: usize, pivot: [f64; 3], inside: Vec<Json>| -> Json {
            let part = &self.parts[index];
            let from = |low: f32| [f(part.at[0] - part.size[0] * 0.5), f(low), f(part.at[2] - part.size[2] * 0.5)];
            let to = |high: f32| [f(part.at[0] + part.size[0] * 0.5), f(high), f(part.at[2] + part.size[2] * 0.5)];
            let (low, high) = (part.at[1] - part.size[1] * 0.5, part.at[1] + part.size[1] * 0.5);
            let id = w.id();
            w.cubes.push(bbmodel::element(part.name, &id, from(low), to(high), pivot, faces(part.sheet, part.limb, part.band, 0)));
            let mut children = vec![bbmodel::text(&id)];
            let limb_top = high + part.band.0 * part.limb[1];
            for &(_, slot, a, b) in self.covers.iter().filter(|c| c.0 == index) {
                let band = ((limb_top - b) / part.limb[1], (limb_top - a) / part.limb[1]);
                let id = w.id();
                let name = format!("{} over {}", slot_name(slot), part.name);
                w.cubes.push(hidden(bbmodel::element(&name, &id, from(a), to(b), pivot, faces(part.sheet, part.limb, band, 1))));
                children.push(bbmodel::text(&id));
            }
            children.extend(inside);
            let id = w.id();
            bbmodel::group(BONES[index], &id, pivot, children)
        };
        let mut arms = Vec::new();
        for (upper, fore, side) in [(2, 3, Side::Right), (4, 5, Side::Left)] {
            let forearm = &self.parts[fore];
            let fist = [f(forearm.at[0]), f(forearm.at[1] - forearm.size[1] * 0.5 + self.fist), f(forearm.at[2])];
            let held = |by: [f32; 3]| [fist[0] + f(by[0]), fist[1] + f(by[1]), fist[2] + f(by[2])];
            let hand = vec![
                w.point(&format!("fist {}", word(side)), fist),
                w.point(&format!("palm {}", word(side)), held(self.palm)),
                w.point(&format!("held block {}", word(side)), held(self.block)),
            ];
            let fore = bone(&mut w, fore, mirror(self.elbow, side), hand);
            let armpit = w.point(&format!("armpit {}", word(side)), mirror(self.armpit, side));
            arms.push(bone(&mut w, upper, mirror(self.shoulder, side), vec![armpit, fore]));
        }
        let head = bone(&mut w, 0, self.neck.map(f), Vec::new());
        let pack = w.id();
        let pack_size = std::array::from_fn(|i| self.pack_max[i] - self.pack_min[i]);
        w.cubes.push(bbmodel::element(
            "pack",
            &pack,
            self.pack_min.map(f),
            self.pack_max.map(f),
            self.hips.map(f),
            faces(self.pack_sheet, pack_size, (0.0, 1.0), 1),
        ));
        let mut on_torso = vec![bbmodel::text(&pack), head];
        on_torso.extend(arms);
        let mut outliner = vec![bone(&mut w, 1, self.hips.map(f), on_torso)];
        for (thigh, shin, side) in [(6, 7, Side::Right), (8, 9, Side::Left)] {
            let shin = bone(&mut w, shin, mirror(self.knee, side), Vec::new());
            let edge = w.point(&format!("hip edge {}", word(side)), mirror(self.hip_edge, side));
            outliner.push(bone(&mut w, thigh, mirror(self.hip, side), vec![edge, shin]));
        }
        let mut elements = w.cubes;
        elements.extend(w.points);
        let textures = vec![
            bbmodel::texture("skin_0.png", &bbmodel::uuid(SEED, 0xF1), Some("../textures/players/skin_0.png"), None),
            // The leather sheet, which holds the rucksack's net: every
            // garment's band reads the same place on its own material's sheet.
            bbmodel::texture("leather.png", &bbmodel::uuid(SEED, 0xF2), Some("../textures/players/garments/leather.png"), None),
        ];
        let sheet = [crate::logic::player_model::SHEET_WIDTH as u32, crate::logic::player_model::SHEET_HEIGHT as u32];
        bbmodel::project("player", sheet, elements, outliner, textures)
    }
}

/// What `project` is writing: the cubes and the locators so far, and the
/// next identifier.
#[derive(Default)]
struct Writer {
    cubes: Vec<Json>,
    points: Vec<Json>,
    next: usize,
}

const SEED: u32 = 0x91A7E;

impl Writer {
    fn id(&mut self) -> String {
        self.next += 1;
        bbmodel::uuid(SEED, self.next)
    }

    /// A locator, and the reference a group holds it by.
    fn point(&mut self, name: &str, at: [f64; 3]) -> Json {
        let id = self.id();
        self.points.push(bbmodel::locator(name, &id, at));
        bbmodel::text(&id)
    }
}

/// A cube Blockbench opens switched off.
fn hidden(cube: Json) -> Json {
    match cube {
        Json::Object(mut pairs) => {
            pairs.push(("visibility".to_string(), Json::Bool(false)));
            Json::Object(pairs)
        }
        other => other,
    }
}

/// The file, under `assets/models`.
pub const FILE: &str = "player.bbmodel";


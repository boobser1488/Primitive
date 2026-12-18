//! Items built of parts: `assets/models/items/<row>.bbmodel`.
//!
//! ## Why boxes, and why in the picture's frame
//!
//! An axe in the hand was its icon given a texel of thickness
//! (`engine::item_model`): right from the front, and from the edge a
//! brown stick with an orange rim and no head across it. What a person
//! recognises an axe by from the side -- a haft, and a head standing
//! across it with a lashing round the joint -- is not in a picture of it at
//! all, and has to be built. So the things held most are built the way the
//! furniture and the animals are: boxes, in a Blockbench project a person
//! can open and change.
//!
//! **Each model stands in its picture's own frame**: x and y are the
//! picture's texels (0..16, y up, the bottom-left corner at the origin) and
//! the picture's plane is z = 8. That is the whole trick, and the reason it
//! needed no new pose anywhere: every grip, every lay of a spear, the drawn
//! bow, the dropped stack's foot -- all of it was tuned on the picture's
//! frame and reads the model's corners the way it read the plate's. A
//! haft is laid where the icon draws its haft, and is held where the icon
//! was held.
//!
//! **Built upright, laid by one group.** A tool's icon runs corner to
//! corner, head at the top right. Boxes laid along that diagonal one by
//! one would each be turned about a point of its own, which is unworkable
//! to edit; so the tool is modelled standing up -- haft along +y, blade to
//! -x -- inside one group turned -45 degrees about z through the middle of
//! the frame, and Blockbench shows and edits it upright inside that turn.
//! The haft's grain runs up it because the post's picture does.
//!
//! ## What a file says, and nothing else
//!
//! * **A texture is a picture already in the atlas**, named by its path
//!   under `assets/textures` (`furniture/post.png`, `metal/copper_metal.png`)
//!   -- the same path its `relative_path` leads Blockbench to. A face wears
//!   the piece of it its `uv` says, as Blockbench draws it. Nothing new is
//!   drawn and no layer is spent: a picture not in the atlas is refused
//!   (`texture::TextureManager::load` names the file and the texture).
//!   The two exceptions are the knives' blades (`tools/knife_blades.png`,
//!   in `EXTRA_TEXTURES`): no block has a face with an honed edge on one
//!   side and a spine on the other, and an ingot's face worn as a blade
//!   read as a flat bar of metal; and the self bow's stave and grip
//!   (`arms/bow_stave.png`), whose limbs wore texel-wide slivers of the
//!   post, one flat brown a box, and from the eye were plastic.
//! * **A face's `uv` must lie on opaque texels** of its picture: the item
//!   pass cannot discard what it was not told to, and a corner of a face
//!   on a transparent margin is a hole. The tests hold every face of every
//!   file to it.
//! * **The locator `grip`** is where the fist closes: other players hold a
//!   haft and a spear there (`player_model::held_sprite_transform`), and it
//!   must lie inside a box of the group `handle`.
//! * **Everything in the group `upright`**: a pot, a loaf, an ingot stands
//!   on its foot when it comes to rest, dropped or set down, where anything
//!   else falls on its back like the plate did.
//! * **A box in the group `string`** is a bow's string, drawn while the bow
//!   is carried and left out while it is drawn, where the string is pulled
//!   back to the fingers as its own piece (`item_model::BowParts`).
//! * Each box and each group may be turned about **one** axis, as with the
//!   furniture: the order Blockbench turns three in is not in the file.
//!
//! Rejected: one file a shape, with the metal named per item in code (an
//! axe file worn in copper, bronze or iron). Fewer files, and a table in
//! code saying what each axe's head is made of -- which is the second copy
//! `logic::models` exists to avoid. A file an item is one thing to open,
//! and an iron axe that should be heavier than a copper one can be.

use glam::{Mat4, Vec3};

use crate::engine::item_model::{ItemModel, Quad};
use crate::logic::bbmodel::{Document, Group};

/// The folder under `assets/models` the item files are in, and the prefix
/// their names in `embedded::MODELS` carry.
pub(crate) const FOLDER: &str = "items/";

/// The file of a block row's model: its name in `blocks.toml`.
pub(crate) fn file(row: &str) -> String {
    format!("{FOLDER}{row}.bbmodel")
}

/// One face of a box: the picture and the piece of it, in texels of a
/// sixteen-texel picture, left, top, right, bottom as Blockbench writes it.
#[derive(Debug, Clone)]
pub(crate) struct PartFace {
    pub texture: String,
    pub uv: [f32; 4],
}

/// One box, where it ends up.
#[derive(Debug, Clone)]
pub(crate) struct PlacedBox {
    #[cfg_attr(not(test), allow(dead_code))]
    pub name: String,
    /// The corners as the file writes them, in texels.
    pub from: [f32; 3],
    pub to: [f32; 3],
    /// The file's texels, turned by the box and its groups, to the sprite's
    /// own space (-0.5..0.5 across the picture).
    pub transform: Mat4,
    /// In the mesher's face order: up, down, east, west, south, north.
    pub faces: [PartFace; 6],
    /// In the group `handle`: what the fist may close on.
    pub handle: bool,
    /// In the group `string`: a bow's string.
    pub string: bool,
}

/// A model of parts, read and placed, not yet given its layers -- which are
/// the atlas's to say and are not known until the atlas is built.
#[derive(Debug, Clone)]
pub(crate) struct PartsModel {
    pub boxes: Vec<PlacedBox>,
    /// The `grip` locator, in the sprite's own space.
    pub grip: Option<Vec3>,
    /// Every box in the group `upright`: it stands on its foot at rest.
    pub upright: bool,
}

/// Turned about one axis through a point, or not at all, as Blockbench
/// turns a box or a bone. `what` names it for the error.
fn turn(rotation: [f64; 3], origin: [f64; 3], what: &str) -> Result<Mat4, String> {
    let turned: Vec<usize> = (0..3).filter(|&a| rotation[a] != 0.0).collect();
    let (axis, degrees) = match turned[..] {
        [] => return Ok(Mat4::IDENTITY),
        [axis] => (axis, rotation[axis] as f32),
        _ => {
            return Err(format!(
                "{what} is turned about more than one axis: the order Blockbench turns three in is not in the file"
            ))
        }
    };
    let angle = degrees.to_radians();
    let spin = match axis {
        0 => Mat4::from_rotation_x(angle),
        1 => Mat4::from_rotation_y(angle),
        _ => Mat4::from_rotation_z(angle),
    };
    let pivot = Vec3::new(origin[0] as f32, origin[1] as f32, origin[2] as f32);
    Ok(Mat4::from_translation(pivot) * spin * Mat4::from_translation(-pivot))
}

/// The file's texels to the sprite's own space: the picture's sixteen
/// texels to -0.5..0.5, its plane (z = 8) to z = 0.
fn to_sprite() -> Mat4 {
    Mat4::from_translation(Vec3::splat(-0.5)) * Mat4::from_scale(Vec3::splat(1.0 / 16.0))
}

/// Every group a thing is in, turned innermost first, then the sprite.
fn through_groups(groups: &[Group]) -> Result<Mat4, String> {
    let mut transform = Mat4::IDENTITY;
    for group in groups {
        transform *= turn(group.rotation, group.origin, &format!("the group \"{}\"", group.name))?;
    }
    Ok(to_sprite() * transform)
}

fn in_group(groups: &[Group], name: &str) -> bool {
    groups.iter().any(|g| g.name.split_whitespace().next() == Some(name))
}

/// A model from its project.
pub(crate) fn parts_of(doc: &Document) -> Result<PartsModel, String> {
    let [width, height] = doc.resolution.map(|r| r as f32);
    let mut boxes = Vec::with_capacity(doc.elements.len());
    for element in &doc.elements {
        let name = &element.name;
        let what = format!("\"{name}\"");
        let own = turn(element.rotation, element.origin, &what)?;
        let transform = through_groups(&element.groups)? * own;
        let from = element.from.map(|v| v as f32);
        let to = element.to.map(|v| v as f32);
        // **No flat boxes.** A box with no depth has two faces in one plane
        // and nothing between them, and a model the tests hold to being
        // closed cannot be; a string is a thin box, not a sheet.
        if (0..3).any(|a| to[a] - from[a] <= 0.0) {
            return Err(format!("{what} has no depth along one axis; give it at least a fraction of a texel"));
        }
        let mut faces = Vec::with_capacity(6);
        for (index, face) in element.faces.iter().enumerate() {
            let face_name = crate::logic::bbmodel::FACE_NAMES[index];
            // **Every face, or the model has a hole** -- and a hole in a
            // pass that does not cull is a box seen from inside.
            let face = face.as_ref().ok_or_else(|| format!("{what} has no {face_name} face"))?;
            let texture = face
                .texture
                .and_then(|t| doc.textures.get(t))
                .ok_or_else(|| format!("{what}'s {face_name} face wears no texture"))?;
            let [a, b, c, d] = face.uv.map(|v| v as f32);
            faces.push(PartFace {
                texture: texture.clone(),
                uv: [a * 16.0 / width, b * 16.0 / height, c * 16.0 / width, d * 16.0 / height],
            });
        }
        let faces: [PartFace; 6] = faces.try_into().map_err(|_| format!("{what} does not have six faces"))?;
        boxes.push(PlacedBox {
            name: name.clone(),
            from,
            to,
            transform,
            faces,
            handle: in_group(&element.groups, "handle"),
            string: in_group(&element.groups, "string"),
        });
    }
    if boxes.is_empty() {
        return Err("there are no boxes in it".into());
    }
    let grip = match doc.points.iter().find(|p| p.name == "grip") {
        Some(point) => {
            let at = Vec3::new(point.position[0] as f32, point.position[1] as f32, point.position[2] as f32);
            Some(through_groups(&point.groups)?.transform_point3(at))
        }
        None => None,
    };
    let upright = doc.elements.iter().all(|e| in_group(&e.groups, "upright"));
    Ok(PartsModel { boxes, grip, upright })
}

/// The four corners of a face of the box `from..to`, as they are seen from
/// outside: top left, top right, bottom right, bottom left -- the order a
/// Blockbench `uv` runs in (left, top) to (right, bottom).
///
/// **Blockbench's own unwrap**, face by face: south seen from +z with +x to
/// the right, north from -z with +x to the left, east from +x with -z to
/// the right, west from -x with +z to the right, up from above with north
/// at the top, down from below with south at the top. Anything else draws
/// the grain of a haft across it in the game and along it in Blockbench.
fn face_corners(face: usize, from: [f32; 3], to: [f32; 3]) -> [Vec3; 4] {
    let [x0, y0, z0] = from;
    let [x1, y1, z1] = to;
    let v = Vec3::new;
    match face {
        0 => [v(x0, y1, z0), v(x1, y1, z0), v(x1, y1, z1), v(x0, y1, z1)],
        1 => [v(x0, y0, z1), v(x1, y0, z1), v(x1, y0, z0), v(x0, y0, z0)],
        2 => [v(x1, y1, z1), v(x1, y1, z0), v(x1, y0, z0), v(x1, y0, z1)],
        3 => [v(x0, y1, z0), v(x0, y1, z1), v(x0, y0, z1), v(x0, y0, z0)],
        4 => [v(x0, y1, z1), v(x1, y1, z1), v(x1, y0, z1), v(x0, y0, z1)],
        _ => [v(x1, y1, z0), v(x0, y1, z0), v(x0, y0, z0), v(x1, y0, z0)],
    }
}

impl PlacedBox {
    /// Whether a point of the sprite's own space is inside this box.
    pub(crate) fn contains(&self, point: Vec3) -> bool {
        let local = self.transform.inverse().transform_point3(point);
        (0..3).all(|a| local[a] >= self.from[a] - 1e-4 && local[a] <= self.to[a] + 1e-4)
    }
}

impl PartsModel {
    /// The model, every face wearing the layer `layer_of` gives its picture,
    /// with the boxes `keep` keeps. `Err` names the first picture the atlas
    /// does not have.
    ///
    /// Six quads a box, wound anticlockwise seen from outside -- the one
    /// statement a quad makes about which way it points
    /// (`ItemModel::append_transformed`).
    pub(crate) fn build(
        &self,
        layer_of: impl Fn(&str) -> Option<u32>,
        keep: impl Fn(&PlacedBox) -> bool,
    ) -> Result<ItemModel, String> {
        let mut quads = Vec::with_capacity(self.boxes.len() * 6);
        for part in self.boxes.iter().filter(|b| keep(b)) {
            for (index, face) in part.faces.iter().enumerate() {
                let layer = layer_of(&face.texture)
                    .ok_or_else(|| format!("\"{}\" wears \"{}\", which is no picture in the atlas", part.name, face.texture))?;
                let [top_left, top_right, bottom_right, bottom_left] =
                    face_corners(index, part.from, part.to).map(|c| part.transform.transform_point3(c).to_array());
                let [a, b, c, d] = face.uv;
                let [u0, u1] = crate::engine::item_model::face_uv_span(a, c).map(|t| t / 16.0);
                let [v0, v1] = crate::engine::item_model::face_uv_span(b, d).map(|t| t / 16.0);
                quads.push(Quad {
                    corners: [bottom_left, bottom_right, top_right, top_left],
                    uv: [[u0, v1], [u1, v1], [u1, v0], [u0, v0]],
                    layer: Some(layer),
                });
            }
        }
        Ok(ItemModel { quads, grip: self.grip.map(|g| g.to_array()), stands: self.upright })
    }

    /// **Where a bow's string is tied**, upper then lower, in the sprite's
    /// own space: the two ends of its `string` boxes furthest apart along
    /// the picture's string diagonal (`item_model::BOW_STRING_AXIS`), each
    /// the middle of the box's end. `None` for a file with no string.
    ///
    /// What a drawn bow's string runs from (`item_model::BowParts`). It was
    /// taken from the bow's *picture* -- the last string texel on the
    /// diagonal -- while the stave drawn was this model's, whose limbs curve
    /// off the diagonal towards the belly and end a texel or two past it:
    /// the drawn string started in the air beside the limb, short of its tip
    /// ("тетива не касается лука").
    pub(crate) fn string_ends(&self) -> Option<[[f32; 2]; 2]> {
        let axis = Vec3::new(crate::engine::item_model::BOW_STRING_AXIS[0], crate::engine::item_model::BOW_STRING_AXIS[1], 0.0);
        let mut ends: Vec<Vec3> = Vec::new();
        for b in self.boxes.iter().filter(|b| b.string) {
            let size = Vec3::from(b.to) - Vec3::from(b.from);
            let long = (0..3).max_by(|&i, &j| size[i].abs().total_cmp(&size[j].abs())).unwrap_or(1);
            let middle = (Vec3::from(b.from) + Vec3::from(b.to)) * 0.5;
            for end in [b.from[long], b.to[long]] {
                let mut at = middle;
                at[long] = end;
                ends.push(b.transform.transform_point3(at));
            }
        }
        let upper = ends.iter().copied().max_by(|a, b| a.dot(axis).total_cmp(&b.dot(axis)))?;
        let lower = ends.iter().copied().min_by(|a, b| a.dot(axis).total_cmp(&b.dot(axis)))?;
        Some([[upper.x, upper.y], [lower.x, lower.y]])
    }

    /// Whether the grip is inside something the hand can close on.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn grip_in_handle(&self) -> bool {
        self.grip.is_some_and(|grip| self.boxes.iter().any(|b| b.handle && b.contains(grip)))
    }
}

#[cfg(test)]
#[path = "item_parts_tests.rs"]
mod tests;

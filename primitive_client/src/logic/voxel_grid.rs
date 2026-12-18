//! **Every model is voxels**: every box on the texel grid, a whole number of
//! texels in every direction, and every face wearing its picture one texel to
//! a sixteenth of a block.
//!
//! The report was "всё должно быть воксельным -- сейчас есть элементы меньше
//! одного пикселя". It was true in three ways at once, and each needs its own
//! eye to see:
//!
//! * **A box off the grid.** A fox's leg from x = -1.8 to -0.4, a table's leg
//!   a half-texel in from its corner: the edge of the box falls inside a
//!   texel, so the box shows a sliver of texel along it -- a stripe a fifth
//!   of a pixel wide, on a world where everything else is whole pixels.
//! * **A box sunk by a hair.** Two faces in one plane fight for the depth
//!   buffer (`model_overlap`), and the cheap way out was to push one of them
//!   a tenth or a fifth of a sixteenth inside the other. It stops the fight
//!   and draws the sliver above, on purpose. The way out that is not cheap is
//!   laying the boxes out so that no two faces pointing the same way share a
//!   plane over any area, and that is what the models do now.
//! * **A face wearing more picture than it has room for.** A feature was
//!   squeezed whole onto whatever face wore it -- an eye a fifth of a texel
//!   across on the side of a hare's head (`animal_model::Part::cuts`).
//!
//! So the test reads what is *drawn*, not the tables: every quad every model
//! emits, placed with no turn, no swing and no bob. Its corners must lie on
//! one grid of sixteenths -- the block's own grid for anything that stands in
//! a cell, and the model's own for anything that walks, since an animal is
//! never anywhere in particular -- and the picture across it must run exactly
//! as many texels as the face runs sixteenths, starting on a texel.
//!
//! **What it forgives, and why.** `mesh::BITE` and `animal_model::SEAM_BITE`
//! grow every box by a fiftieth of a sixteenth so a face that only *touches*
//! another is buried in it rather than fighting it; that is a fiftieth of a
//! pixel, which nothing on a screen can show, and the tolerance below is
//! the bite and a hair. A quad that is not square to the axes -- a stake
//! driven in at a slant, a spike -- is a box turned whole, and a turned box
//! has its sixteenths along its own edges, so for it the edges are measured
//! and not the corners.

use glam::Vec3;

use crate::engine::mesh::Vertex;

/// How far off the grid a corner may be, in sixteenths: the bite a box is
/// grown by on each side, and a hair for the arithmetic.
const OFF_GRID: f32 = 0.035;

/// How far a face's picture may run from its own size, in texels: two bites
/// of geometry the picture does not follow, and a hair.
const OFF_TEXEL: f32 = 0.06;

/// One quad as drawn: its corners in sixteenths and its picture coordinates
/// in texels.
struct Quad {
    corners: [Vec3; 4],
    uv: [[f32; 2]; 4],
    /// Whether it wears a place in its picture (`mesh::FINE_UV_BIT`) rather
    /// than whole cells of it.
    fine: bool,
}

fn quads(vertices: &[Vertex]) -> Vec<Quad> {
    vertices
        .chunks_exact(4)
        .map(|quad| Quad {
            corners: [0, 1, 2, 3].map(|k| Vec3::from(quad[k].position) * 16.0),
            uv: [0, 1, 2, 3].map(|k| quad[k].uv().map(|c| c * 16.0)),
            fine: quad[0].uv & crate::engine::mesh::FINE_UV_BIT != 0,
        })
        .collect()
}

/// How far `x` is from the nearest whole number offset by `offset`.
fn off(x: f32, offset: f32) -> f32 {
    let d = (x - offset).rem_euclid(1.0);
    d.min(1.0 - d)
}

/// Is this quad square to the axes: does every edge run along one axis?
/// A face of a box turned about the axis it faces lies in a plane of the
/// grid and is still turned, so the plane is not enough.
fn square(quad: &Quad) -> bool {
    (0..4).all(|k| {
        let edge = (quad.corners[(k + 1) % 4] - quad.corners[k]).abs();
        let longest = edge.max_element();
        longest < 1e-4 || edge.x.min(edge.y).min(edge.z) + (edge.x + edge.y + edge.z - longest - edge.x.min(edge.y).min(edge.z)) < 1e-3
    })
}

/// Where a model's own grid sits, per axis: the fraction of a sixteenth its
/// first square corner is off the block's grid. Nought for a model that
/// stands in a cell.
fn grid_of(quads: &[Quad], own_grid: bool) -> Vec3 {
    if !own_grid {
        return Vec3::ZERO;
    }
    quads
        .iter()
        .find(|q| square(q))
        .map(|q| Vec3::new(q.corners[0].x.rem_euclid(1.0), q.corners[0].y.rem_euclid(1.0), q.corners[0].z.rem_euclid(1.0)))
        .unwrap_or(Vec3::ZERO)
}

/// Everything wrong with one model, described so a person can find the box.
pub(super) fn off_the_grid(name: &str, vertices: &[Vertex], own_grid: bool) -> Vec<String> {
    off_the_grid_quads(name, &quads(vertices), own_grid)
}

/// The same, of another player's figure: its corners in sixteenths and its
/// picture in texels of the skin sheet (`player_model::SHEET_WIDTH`), which is
/// a place in a picture and never whole cells of one.
fn actor_quads(vertices: &[crate::net::remote_players::ActorVertex]) -> Vec<Quad> {
    use crate::logic::player_model::{SHEET_HEIGHT, SHEET_WIDTH};
    vertices
        .chunks_exact(4)
        .map(|quad| Quad {
            corners: [0, 1, 2, 3].map(|k| Vec3::from(quad[k].position) * 16.0),
            uv: [0, 1, 2, 3].map(|k| [quad[k].uv[0] * SHEET_WIDTH, quad[k].uv[1] * SHEET_HEIGHT]),
            fine: true,
        })
        .collect()
}

fn off_the_grid_quads(name: &str, quads: &[Quad], own_grid: bool) -> Vec<String> {
    let grid = grid_of(quads, own_grid);
    let mut found = Vec::new();
    for quad in quads {
        // **A sprite is a picture, not a box**: a flame over a hearth is two
        // crossed quads each wearing its whole picture, as grass is, and it
        // has no sixteenths to lay on a grid.
        if !quad.fine && !square(quad) {
            continue;
        }
        let lo = quad.corners.iter().fold(Vec3::MAX, |m, p| m.min(*p));
        let hi = quad.corners.iter().fold(Vec3::MIN, |m, p| m.max(*p));
        let at = format!("[{:.2}, {:.2}, {:.2}]..[{:.2}, {:.2}, {:.2}]", lo.x, lo.y, lo.z, hi.x, hi.y, hi.z);
        if square(quad) {
            let stray = quad.corners.iter().any(|p| (0..3).any(|a| off(p[a], grid[a]) > OFF_GRID));
            if stray {
                found.push(format!("{name}: a face off the grid at {at}"));
                continue;
            }
        } else {
            for k in 0..2 {
                let length = (quad.corners[k + 1] - quad.corners[k]).length();
                if off(length, 0.0) > OFF_GRID * 2.0 {
                    found.push(format!("{name}: a turned face {length:.3} sixteenths along an edge at {at}"));
                }
            }
        }
        for k in 0..2 {
            let length = (quad.corners[k + 1] - quad.corners[k]).length();
            let [du, dv] = [0, 1].map(|c| quad.uv[k + 1][c] - quad.uv[k][c]);
            let texels = du.hypot(dv);
            if (texels - length).abs() > OFF_TEXEL {
                found.push(format!("{name}: a face {length:.2} sixteenths across wears {texels:.2} texels at {at}"));
                break;
            }
        }
        if quad.uv.iter().any(|uv| uv.iter().any(|&c| off(c, 0.0) > OFF_TEXEL)) {
            found.push(format!("{name}: a face's picture starts between two texels at {at}: {:?}", quad.uv[0]));
        }
    }
    found
}

fn report(found: Vec<String>) {
    assert!(
        found.is_empty(),
        "{} faces are not voxels (a box off the grid, a picture stretched or squeezed, or one starting between texels):\n{}",
        found.len(),
        found.join("\n")
    );
}

/// Every model built of boxes in the terrain's vertex: the blocks drawn as
/// models, in each state that changes their shape, a raft in each rigging,
/// and every animal standing, fallen at each stage and as bones -- the list
/// `model_overlap` holds to its own rule.
#[test]
fn every_face_of_every_model_is_on_the_texel_grid_and_one_texel_to_a_sixteenth() {
    let mut found = Vec::new();
    // **The fish and the meat on a rack are left out, and that is the
    // owner's call, not a tolerance.** They were put on the grid with
    // everything else -- a fish as three bricks of whole texels, the meat as
    // three planks -- and the owner asked for them back as they were: a
    // fish's own outline hung plumb at half a sixteenth a texel, and strips
    // half a sixteenth thick (`mesh::hang_goods`). Both are off the grid by
    // what they are. The rack's frame is still held to it, bare and with
    // every other good on it.
    let off_the_grid_by_choice: Vec<String> = primitive_shared::rack::HANGING
        .iter()
        .enumerate()
        .filter(|(_, item)| item.is_some_and(crate::engine::mesh::hangs_as_written))
        .map(|(row, _)| format!("a whole rack hung with row {row}"))
        .collect();
    for (name, vertices) in super::model_overlap::every_terrain_model() {
        if off_the_grid_by_choice.contains(&name) {
            continue;
        }
        // **A mortar's pestle is off the grid on purpose** (`mesh::mortar_moving`:
        // a shaft two across on an end three across cannot share a middle on
        // whole sixteenths, and it leans and moves); its bowl is held to it.
        if name == "mortar_bowl" || name == "mortar_loaded" {
            let block = if name == "mortar_bowl" {
                primitive_shared::mortar::BLOCK_MORTAR_BOWL
            } else {
                primitive_shared::mortar::BLOCK_MORTAR_LOADED
            };
            let (mut bowl, mut indices) = (Vec::new(), Vec::new());
            let layers = crate::engine::texture::FaceLayers::empty_for_test();
            crate::engine::mesh::mortar_block([0.0; 3], block, &layers, 0xFF, &mut bowl, &mut indices);
            found.extend(off_the_grid(&name, &bowl, false));
            continue;
        }
        // An animal and a raft go anywhere, so their grid is their own; a
        // block's model stands in a cell, and its grid is the cell's.
        let animal = primitive_shared::animals::Species::ALL.iter().any(|s| name.starts_with(&format!("{} ", s.name())));
        let own = animal || name.starts_with("raft");
        found.extend(off_the_grid(&name, &vertices, own));
    }
    // ...and every animal newborn, which is its model laid out again at its
    // size (`animal_model::young`), and a horse in all its tack, which is
    // built in code on the horse's own boxes...
    for &species in primitive_shared::animals::Species::ALL {
        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        let motion = crate::logic::animal_model::Motion { youth: 1.0, ..Default::default() };
        let layers = crate::engine::texture::FaceLayers::empty_for_test();
        crate::logic::animal_model::build(species, Vec3::ZERO, 0.0, motion, &layers, (15, 0), &mut vertices, &mut indices);
        found.extend(off_the_grid(&format!("{} newborn", species.name()), &vertices, true));
    }
    {
        use primitive_shared::horse::{TACK_BAGS, TACK_HALTER, TACK_SADDLE};
        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        let motion = crate::logic::animal_model::Motion { tack: TACK_SADDLE | TACK_BAGS | TACK_HALTER, ..Default::default() };
        let layers = crate::engine::texture::FaceLayers::empty_for_test();
        let horse = primitive_shared::animals::Species::Horse;
        crate::logic::animal_model::build(horse, Vec3::ZERO, 0.0, motion, &layers, (15, 0), &mut vertices, &mut indices);
        found.extend(off_the_grid("a horse in its tack", &vertices, true));
    }
    // ...and every skeleton, which is built in code from the living model
    // (`animal_model::skeleton_parts`) and was never in that list.
    let layers = crate::engine::texture::FaceLayers::empty_for_test();
    for &species in primitive_shared::animals::Species::ALL {
        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        crate::logic::animal_model::build_bones(species, Vec3::ZERO, 0.0, &layers, (15, 0), &mut vertices, &mut indices);
        found.extend(off_the_grid(&format!("{} bones", species.name()), &vertices, true));
    }
    report(found);
}

/// **Another player is voxels too**: every box of the figure on the texel
/// grid, a texel to a sixteenth, bare and dressed and in every skin.
///
/// The player was the one model left out of this test, because it was built
/// on a grid of thirty-seconds of its own height -- nine tenths of a
/// sixteenth -- tied to the layout of its skin. Measured in sixteenths now
/// (`player_model::TALL`), the figure is held to the same rule as every
/// animal: its own grid, since a person is never anywhere in particular.
#[test]
fn every_face_of_a_player_is_on_the_texel_grid_and_one_texel_to_a_sixteenth() {
    use crate::logic::player_model::{append, Pose, SKINS};
    use primitive_shared::equipment::Slot;
    use primitive_shared::types::{BLOCK_IRON_BOOTS, BLOCK_IRON_CUIRASS, BLOCK_IRON_GREAVES, BLOCK_IRON_HELM, BLOCK_RUCKSACK};
    let mut dressed = primitive_shared::protocol::Outfit::BARE;
    for block in [BLOCK_IRON_HELM, BLOCK_IRON_CUIRASS, BLOCK_IRON_GREAVES, BLOCK_IRON_BOOTS] {
        let slot = primitive_shared::equipment::slot_of(block).expect("a garment");
        dressed.worn[slot.index()] = block;
    }
    dressed.worn[Slot::Back.index()] = BLOCK_RUCKSACK;
    // ...and everything else that stands off the body (`player_model::Trim`):
    // a hood, a cloak's cape and mantle, snowshoes, and the two caps' brim
    // and peak over a tunic's belt and boots' toes.
    let set = |blocks: &[primitive_shared::types::BlockId]| {
        let mut outfit = primitive_shared::protocol::Outfit::BARE;
        for &block in blocks {
            outfit.worn[primitive_shared::equipment::slot_of(block).expect("worn").index()] = block;
        }
        outfit
    };
    use primitive_shared::types as t;
    let furred = set(&[t::BLOCK_FUR_HOOD, t::BLOCK_FUR_CLOAK, t::BLOCK_SNOWSHOES, BLOCK_RUCKSACK]);
    let capped = set(&[t::BLOCK_WOOL_CAP, t::BLOCK_LEATHER_TUNIC, t::BLOCK_LEATHER_BOOTS]);
    let peaked = set(&[t::BLOCK_LEATHER_CAP]);
    let mut found = Vec::new();
    for skin in 0..SKINS as u8 {
        let outfits = [
            ("bare", primitive_shared::protocol::Outfit::BARE),
            ("dressed", dressed),
            ("furred", furred),
            ("capped", capped),
            ("peaked", peaked),
        ];
        for (what, outfit) in outfits {
            let pose = Pose { skin, outfit, ..Pose::default() };
            let (mut vertices, mut indices) = (Vec::new(), Vec::new());
            append(&pose, Vec3::ZERO, [1.0; 3], &mut vertices, &mut indices);
            // **The legs on grids of their own across**: each stands a
            // quarter of a sixteenth out from the middle -- the owner moved
            // them in from a half in Blockbench (88f9ab2), and kept them
            // there -- so across the body their faces lie between the
            // torso's, one leg's on quarters and the other's, its
            // mirror, on three-quarters. Each is still held to a grid and to
            // a texel a sixteenth -- only not to one grid with the other, or
            // with the body. At a half each, the two had shared one grid.
            // **And the head on one more**: seven across, centred over the
            // neck, so its sides are on half-sixteenths across and through
            // (`player_model::PARTS`, "чуть-чуть уменьши голову"). It is
            // the only thing on halves now that the legs are not.
            let on = |at: f32| move |q: &Quad| q.corners.iter().any(|p| (0..3).any(|a| (p[a].rem_euclid(1.0) - at).abs() < 0.1));
            let (right, rest): (Vec<Quad>, Vec<Quad>) = actor_quads(&vertices).into_iter().partition(on(0.25));
            let (left, rest): (Vec<Quad>, Vec<Quad>) = rest.into_iter().partition(on(0.75));
            let (head, rest): (Vec<Quad>, Vec<Quad>) = rest.into_iter().partition(on(0.5));
            found.extend(off_the_grid_quads(&format!("a {what} player in skin {skin}"), &rest, true));
            found.extend(off_the_grid_quads(&format!("the leg on quarters of a {what} player in skin {skin}"), &right, true));
            found.extend(off_the_grid_quads(&format!("the leg on three-quarters of a {what} player in skin {skin}"), &left, true));
            found.extend(off_the_grid_quads(&format!("the head of a {what} player in skin {skin}"), &head, true));
        }
    }
    report(found);
}

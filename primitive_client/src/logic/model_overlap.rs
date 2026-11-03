//! **No two faces of any model fight over one plane.**
//!
//! The report was "модели мерцают из-за наложения текстур". A model here is
//! a handful of boxes, and two boxes whose faces look the same way from the
//! same plane over the same patch are two surfaces the depth buffer cannot
//! tell apart: which one wins is decided by rounding, differently at every
//! pixel and on every frame the camera moves, and where the two wear
//! different pictures -- a hoop over staves, a snout on a face, a blanket
//! over a mattress -- the patch boils between them.
//!
//! `mesh::BITE` and `animal_model::SEAM_BITE` settle two boxes that only
//! *touch*: each is grown a hair, so the face that meets the other ends up
//! buried inside it. Neither can settle two faces that lie flush, because
//! growing both boxes alike leaves flush faces flush. The skeletons were
//! built against that and hold themselves to it
//! (`no_two_bones_of_a_skeleton_fight_over_one_plane`); this is the same
//! rule asked of everything else that is drawn as boxes, on the faces as
//! they are emitted rather than on the tables that describe them, so a
//! model built by arithmetic -- a raft's oars, a turned chair -- is held to
//! it as firmly as one written out by hand.
//!
//! **The rule, in numbers**: two faces pointing the same way, within
//! `CLEARANCE` of one another along that way, may overlap by no more than
//! two bites -- which is what two boxes grown by a bite overlap by when
//! they only touch. `CLEARANCE` is `animal_model`'s, and the arithmetic for
//! it (a `Depth32Float` buffer with a near plane of 0.05 resolves two
//! surfaces 0.005 of a block apart at sixty-four blocks) is written there.
//! Undersides lying on the floor the model stands on are let off: nothing
//! above the floor can see them.

use glam::Vec3;
use primitive_shared::types::{self as t, BlockId};

use crate::engine::mesh::{self, Vertex};
use crate::engine::texture::FaceLayers;

/// A sixteenth of a block, the unit every model is written in.
const SIXTEENTH: f32 = 1.0 / 16.0;

/// How far apart two same-facing faces have to be for the depth buffer to
/// keep them apart: `animal_model::CLEARANCE`, 0.15 of a sixteenth.
const CLEARANCE: f32 = 0.15 * SIXTEENTH;

/// How much two faces that only touch are allowed to overlap: the two
/// bites the boxes they belong to were grown by, and a hair for the
/// arithmetic.
const TOUCH: f32 = 2.0 * mesh::BITE * SIXTEENTH + 1e-5;

/// One face as it is drawn: its outward normal from its winding, its
/// corners in blocks, and which picture it wears.
struct Face {
    normal: Vec3,
    corners: [Vec3; 4],
    picture: u32,
}

fn faces_of(vertices: &[Vertex]) -> Vec<Face> {
    vertices
        .chunks_exact(4)
        .map(|quad| {
            let corners = [0, 1, 2, 3].map(|k| Vec3::from(quad[k].position));
            Face {
                normal: (corners[1] - corners[0]).cross(corners[2] - corners[1]).normalize_or_zero(),
                corners,
                picture: quad[0].tex_layer(),
            }
        })
        .collect()
}

/// How far two quads in parallel planes overlap seen along their normal:
/// the least overlap of their shadows on any edge of either (separating
/// axes -- for rectangles the edges are the axes). Negative when apart.
fn overlap(a: &[Vec3; 4], b: &[Vec3; 4]) -> f32 {
    let mut least = f32::MAX;
    for quad in [a, b] {
        for k in 0..4 {
            let edge = (quad[(k + 1) % 4] - quad[k]).normalize_or_zero();
            let shadow = |q: &[Vec3; 4]| q.iter().map(|p| p.dot(edge)).fold((f32::MAX, f32::MIN), |(lo, hi), x| (lo.min(x), hi.max(x)));
            let ((a_lo, a_hi), (b_lo, b_hi)) = (shadow(a), shadow(b));
            least = least.min(a_hi.min(b_hi) - a_lo.max(b_lo));
        }
    }
    least
}

/// Where a face lies, in sixteenths, for a message a person can find in a
/// table of boxes.
fn extent(face: &Face) -> String {
    let lo = face.corners.iter().fold(Vec3::MAX, |m, p| m.min(*p)) * 16.0;
    let hi = face.corners.iter().fold(Vec3::MIN, |m, p| m.max(*p)) * 16.0;
    format!("[{:.2}, {:.2}, {:.2}]..[{:.2}, {:.2}, {:.2}]", lo.x, lo.y, lo.z, hi.x, hi.y, hi.z)
}

/// Every pair of faces in `faces` that fights, described.
fn fights(name: &str, faces: &[Face]) -> Vec<String> {
    fights_within(name, faces, CLEARANCE, true)
}

/// `fights`, with two faces `clearance` blocks apart or nearer counted as
/// one plane -- and the undersides on the floor let off only for a model
/// that `stands` on one: an item in the hand is turned every way, and its
/// bottom is as much in sight as its top.
fn fights_within(name: &str, faces: &[Face], clearance: f32, stands: bool) -> Vec<String> {
    let floor = faces.iter().flat_map(|f| f.corners.map(|p| p.y)).fold(f32::MAX, f32::min);
    let mut found = Vec::new();
    for (index, a) in faces.iter().enumerate() {
        for b in &faces[index + 1..] {
            if a.normal.dot(b.normal) < 0.9999 {
                continue;
            }
            let apart = a.normal.dot(b.corners[0] - a.corners[0]).abs();
            if apart >= clearance {
                continue;
            }
            let on_the_floor =
                stands && a.normal.y < -0.9999 && a.corners.iter().chain(b.corners.iter()).all(|p| (p.y - floor).abs() < 1e-4);
            if on_the_floor {
                continue;
            }
            let covered = overlap(&a.corners, &b.corners);
            if covered > TOUCH {
                found.push(format!(
                    "{name}: faces {:.3}/16 apart facing {:?} overlap by {:.3}/16 -- {} (picture {}) and {} (picture {})",
                    apart * 16.0,
                    a.normal.round(),
                    covered * 16.0,
                    extent(a),
                    a.picture,
                    extent(b),
                    b.picture,
                ));
            }
        }
    }
    found
}

/// Every model that is built of boxes in the terrain's vertex, by name: the
/// blocks drawn as models in the world and in the hand, in each state that
/// changes their shape, a raft in each rigging, and every animal standing,
/// fallen at each stage and as bones.
pub(super) fn every_terrain_model() -> Vec<(String, Vec<Vertex>)> {
    use primitive_shared::animals::Species;
    use primitive_shared::raft::{Body, Wind};
    let layers = FaceLayers::empty_for_test();
    let mut models = Vec::new();
    let mut build = |name: String, emit: &mut dyn FnMut(&mut Vec<Vertex>, &mut Vec<u32>)| {
        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        emit(&mut vertices, &mut indices);
        assert_eq!(indices.len(), vertices.len() / 4 * 6, "{name} is not made of quads");
        models.push((name, vertices));
    };

    let mut blocks: Vec<(BlockId, String)> =
        t::ALL_BLOCK_IDS.iter().filter(|(block, _)| mesh::has_carried_model(*block)).map(|&(block, name)| (block, name.to_string())).collect();
    for water in [primitive_shared::body::Water::Fresh, primitive_shared::body::Water::Salt] {
        for jugs in 1..=t::BARREL_JUGS {
            blocks.push((t::barrel_of(water, jugs), format!("barrel of {water:?} x{jugs}")));
        }
    }
    blocks.push((t::rack_with_hide(t::BLOCK_DRYING_RACK, true), "drying rack with a hide".to_string()));
    // A plant dug up whole, fresh and nearly dead: its clod and roots are
    // boxes, and the plain kinds in the list above never draw them.
    for plant in [t::BLOCK_FLOWER, t::BLOCK_TALL_GRASS, t::BLOCK_BERRY_BUSH] {
        let fresh = primitive_shared::garden::rooted(plant).expect("a transplantable plant");
        let late = t::block_kind(plant) | (BlockId::from(primitive_shared::garden::LAST_STAGE) << t::VARIANT_SHIFT);
        blocks.push((fresh, format!("{} dug up whole", t::block_name(plant))));
        blocks.push((late, format!("{} dug up and nearly dead", t::block_name(plant))));
    }
    // An ostrich's scrape with its whole clutch in it, and an eggshell set
    // down: both drawn from their variant, which the bare id does not show.
    blocks.push((t::ostrich_nest(t::OSTRICH_CLUTCH), "a full clutch in its scrape".to_string()));
    blocks.push((t::BLOCK_JUG | t::JUG_SHELL, "eggshell jug".to_string()));
    // A hide frame is carried bare; its skin and the lacing run to it are
    // the boxes most likely to lie on each other, raw and cured.
    blocks.push((t::hide_frame_showing(t::BLOCK_HIDE_FRAME, true, false), "hide frame with a raw skin".to_string()));
    blocks.push((t::hide_frame_showing(t::BLOCK_HIDE_FRAME, false, true), "hide frame with a cured skin".to_string()));
    for (block, name) in blocks {
        build(name, &mut |v, i| {
            mesh::carried_model(block, &layers, v, i);
        });
    }
    // Every shape a lump of rubble lies in (`mesh::LUMPS`): the bare id above
    // is only the shape its rock is held in, and the other two are the ones
    // whose bodies and lumps run into each other most.
    for shape in 0..3 {
        build(format!("a lump of rubble, shape {shape}"), &mut |v, i| {
            mesh::lump_block([0.0; 3], t::BLOCK_STONE_CHIPS, shape, &layers, 0x0F, v, i)
        });
    }
    // A pebble cell as the world lays it: no undersides, turned each way.
    for turn in 0..4 {
        build(format!("pebbles lying, turned {turn}"), &mut |v, i| {
            mesh::pebble_block([0.0; 3], turn, true, t::BLOCK_PEBBLE, &layers, 0x0F, v, i)
        });
    }
    // The world's own variants the hand never holds.
    for head in [true, false] {
        build(format!("a lone bed half (head {head})"), &mut |v, i| {
            mesh::furniture_block([0.0; 3], t::bed_half(t::Facing::South, head), false, &layers, 0x0F, v, i)
        });
    }
    // A whole rack with each thing it hangs: three fish to a column are
    // wider than the cords are apart (`mesh::hang_goods`).
    let whole_rack = t::rack_cells((0, 0, 0), t::Facing::North)[0].1;
    for goods in 1..primitive_shared::rack::HANGING.len() as u8 {
        build(format!("a whole rack hung with row {goods}"), &mut |v, i| {
            mesh::rack_block([0.0; 3], whole_rack, mesh::RackColumns::Whole(goods, goods), &layers, 0x0F, v, i)
        });
    }
    // A pile of logs is logs pressed against logs on every side, flank to
    // flank and course on course: the model most likely to lay two faces in
    // one plane.
    for logs in 1..=primitive_shared::pit::PILE_LOGS_MAX {
        build(format!("a pile of {logs} logs"), &mut |v, i| {
            mesh::log_pile_block([0.0; 3], primitive_shared::pit::log_pile(logs), &layers, 0x0F, v, i)
        });
    }
    // A standing torch's two cells as the world draws them: the carried one
    // above is the pole and a head of resin, and the fire is only ever lit
    // on a top.
    for top in [t::BLOCK_STANDING_TORCH_LIT, t::BLOCK_STANDING_TORCH_OUT] {
        build(format!("{} in the world", t::block_name(top)), &mut |v, i| {
            let mut flames = Vec::new();
            mesh::standing_torch_block([0.0; 3], top, &layers, 0x0F, v, i, &mut flames);
            i.extend(flames);
        });
    }
    build("bracket fungus".to_string(), &mut |v, i| {
        mesh::bracket_block([0.0; 3], t::BLOCK_BRACKET_FUNGUS, &layers, 0x0F, v, i)
    });
    // Every form of dripstone, the spikes and the six past them
    // (`dripstone::Form`), and every icicle.
    for kind in [t::BLOCK_STALAGMITE, t::BLOCK_STALACTITE] {
        for variant in 0..primitive_shared::dripstone::VARIANTS {
            let block = kind | (t::BlockId::from(variant) << t::VARIANT_SHIFT);
            build(format!("dripstone {block:#x}"), &mut |v, i| mesh::dripstone_block([0.0; 3], block, &layers, 0x0F, v, i));
        }
    }
    for size in 0..primitive_shared::dripstone::SIZES - 1 {
        let block = primitive_shared::dripstone::sized(t::BLOCK_ICICLE, size);
        build(format!("icicle {block:#x}"), &mut |v, i| mesh::dripstone_block([0.0; 3], block, &layers, 0x0F, v, i));
    }
    // Every stage of a prickly pear, with a clump on it and without, in cells
    // turned every way: the pads are joined edge to edge so that none of
    // them shares a plane with another (`opuntia::pads`).
    for stage in primitive_shared::opuntia::Stage::ALL {
        for place in [(true, false, None), (true, true, None), (false, false, None), (false, true, None), (true, false, Some(0)), (true, false, Some(2)), (true, false, Some(3)), (true, false, Some(4))] {
            for cell in [(0, 0, 0), (1, 0, 0), (2, 0, 0), (3, 0, 0), (0, 0, 5), (7, 3, 1)] {
                let block = primitive_shared::opuntia::at_stage(stage);
                build(format!("prickly pear {stage:?} {place:?} at {cell:?}"), &mut |v, i| {
                    mesh::opuntia_block([0.0; 3], block, cell, place, &layers, 0x0F, v, i)
                });
            }
        }
    }
    for (joins, what) in [
        ([Some(16), Some(16), Some(2), Some(2), Some(2), Some(2)], "a trunk with four twigs"),
        ([None, None, Some(4), Some(4), Some(4), None], "a limb with a fork"),
    ] {
        build(format!("branch: {what}"), &mut |v, i| mesh::branch_block([0.0; 3], t::BLOCK_TWIG, (joins, mesh::ALONE), &layers, 0x0F, v, i));
    }

    let wind = Wind { toward: 0.4, strength: 0.8 };
    // Square, braced round one way and braced round the other: the yard is
    // the one part of a raft that moves without the raft moving, so a pass
    // that only ever saw it square would miss every overlap it can make.
    for (sail, angle, stroke) in [(true, 0.0, None), (false, -1.1, Some(1.0)), (true, 1.1, Some(4.0))] {
        let rigging = crate::logic::raft_model::Rigging { sail, angle, wind, stroke, hurt: None };
        build(format!("raft (sail {sail} at {angle}, stroke {stroke:?})"), &mut |v, i| {
            crate::logic::raft_model::build(&Body::at_rest(0.0, 0.0, 0.0, 0.0), &rigging, Vec3::ZERO, &layers, (15, 0), v, i)
        });
    }

    for &species in Species::ALL {
        let animal = crate::logic::animal_model::build;
        build(format!("{} standing", species.name()), &mut |v, i| {
            animal(species, Vec3::ZERO, 0.0, crate::logic::animal_model::Motion::default(), &layers, (15, 0), v, i)
        });
        for stage in 0..3 {
            build(format!("{} fallen, stage {stage}", species.name()), &mut |v, i| {
                crate::logic::animal_model::build_fallen(species, Vec3::ZERO, 0.0, stage, &layers, (15, 0), v, i)
            });
        }
    }
    // **A horse in its tack**, which is laid on by arithmetic
    // (`animal_model::append_tack`) and was never asked: the animals above
    // stand bare. The flicker a rider saw on the saddle's back edge and along
    // the reins was here -- the pad's top in the croup's plane, the bag strap
    // inside the croup, a rein laid exactly over a cheek strap -- and in a
    // wild herd's stallion, whose heavier neck (`horse_stallion.bbmodel`)
    // took in its own mane. A stallion is wild (the server's `tack`), so it
    // is asked bare.
    {
        use primitive_shared::horse::{TACK_BAGS, TACK_HALTER, TACK_RIDDEN, TACK_SADDLE, TACK_STALLION};
        let all = TACK_SADDLE | TACK_BAGS | TACK_HALTER;
        for tack in [TACK_SADDLE, TACK_BAGS, TACK_HALTER, all, all | TACK_RIDDEN, TACK_STALLION] {
            build(format!("horse in tack {tack:#04x}"), &mut |v, i| {
                let motion = crate::logic::animal_model::Motion { tack, ..Default::default() };
                crate::logic::animal_model::build(Species::Horse, Vec3::ZERO, 0.0, motion, &layers, (15, 0), v, i)
            });
        }
    }
    models
}

/// The test's whole message: every fight in every model, or nothing.
fn report(found: Vec<String>) {
    assert!(found.is_empty(), "{} pairs of faces fight over one plane:\n{}", found.len(), found.join("\n"));
}

#[test]
fn no_two_faces_of_a_block_model_a_raft_or_an_animal_fight_over_one_plane() {
    let mut found = Vec::new();
    for (name, vertices) in every_terrain_model() {
        found.extend(fights(&name, &faces_of(&vertices)));
    }
    report(found);
}

/// Another player, as the figure is built without anything on.
///
/// A separate test because a figure is built in its own vertex.
#[test]
fn no_two_faces_of_a_bare_player_fight_over_one_plane() {
    let pose = crate::logic::player_model::Pose { outfit: primitive_shared::protocol::Outfit::BARE, ..Default::default() };
    report(fights("a bare player", &player_faces(&pose)));
}

/// The faces of a player as they are drawn, each wearing the layer it reads.
fn player_faces(pose: &crate::logic::player_model::Pose) -> Vec<Face> {
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    crate::logic::player_model::append(pose, Vec3::ZERO, [1.0; 3], &mut vertices, &mut indices);
    vertices
        .chunks_exact(4)
        .map(|quad| {
            let corners = [0, 1, 2, 3].map(|k| Vec3::from(quad[k].position));
            Face {
                normal: (corners[1] - corners[0]).cross(corners[2] - corners[1]).normalize_or_zero(),
                corners,
                picture: quad[0].light >> crate::logic::player_model::SKIN_LAYER_SHIFT,
            }
        })
        .collect()
}

/// **A dressed player, in every two things that can be worn together.**
///
/// Bare only, this test once was, and the reason was a finding: garments
/// were padded shells and two padded legs met between the knees. They are
/// bands of the body now, and the pieces that stand off it
/// (`player_model::Trim`) are laid so no face of one lies in a plane a face
/// of the body looks out of -- a pauldron a sixteenth over the shoulder, a
/// belt a sixteenth over the torso's underside, a pack pushed back off a
/// cloak's cape. Standing: a bent knee's two boxes are let a fiftieth of a
/// sixteenth into one another on purpose (`player_model::JOINT_INSET`),
/// bare as dressed, and that is not a garment's to answer for.
#[test]
fn no_two_faces_of_a_dressed_player_fight_over_one_plane() {
    use primitive_shared::equipment::slot_of;
    use primitive_shared::protocol::Outfit;
    let all: Vec<BlockId> = (0..1024u16).map(|kind| kind as BlockId).filter(|&block| slot_of(block).is_some()).collect();
    let mut found = Vec::new();
    for (i, &a) in all.iter().enumerate() {
        for &b in &all[i..] {
            let (sa, sb) = (slot_of(a).expect("worn"), slot_of(b).expect("worn"));
            if a != b && sa == sb {
                continue;
            }
            let mut outfit = Outfit::BARE;
            outfit.worn[sa.index()] = a;
            outfit.worn[sb.index()] = b;
            let pose = crate::logic::player_model::Pose { outfit, ..Default::default() };
            let name = format!("a player in {} and {}", t::block_name(a), t::block_name(b));
            found.extend(fights(&name, &player_faces(&pose)));
        }
    }
    report(found);
}

/// **Every tool, pot and loaf built of parts, as the hand holds it.**
///
/// "Перекрывающиеся и дрожащие текстуры на 3D-моделях": the items were
/// never asked. A hoe's haft ran up through its eye to end flush with the
/// eye's top, an apple's two halves shared their top and bottom, a pot's
/// two bellies their rims -- two pictures in one plane, and the hand
/// turning the thing a degree swapped which one showed. Held, an item is
/// half a block from the eye and a sixth of the frame, which is where such
/// a patch is the most seen thing on the screen.
///
/// **The bar is the item's own, not a block model's.** The file's sixteen
/// texels are the sprite's unit (`item_parts::to_sprite`), and the smallest
/// an item is ever drawn is lying on the ground, three tenths of that
/// (`entities::ITEM_SCALE`). `Depth32Float` with a near plane of 0.05
/// resolves `d² × 2⁻²⁴ / 0.05` blocks at `d` (see `animal_model::CLEARANCE`):
/// a fiftieth of a texel is 0.000375 of a block on the ground and is kept
/// apart out to 17 blocks, where a dropped item is a dozen pixels across at
/// a field of seventy; in the hand, half a block off, it is kept apart by a
/// thousand times what the buffer needs. The block models' bar, 0.15 of a
/// texel, would have asked for every arrow's nock, every knife's bolster and
/// every step of a bow's tapering limb to be moved for a fight that nothing
/// on the screen can show.
#[test]
fn no_two_faces_of_an_item_built_of_parts_fight_over_one_plane() {
    const ITEM_CLEARANCE: f32 = 0.02 * SIXTEENTH;
    let mut found = Vec::new();
    for row in crate::logic::models::item_rows() {
        let parts = crate::logic::models::item(row).expect("listed, so read");
        // A picture a texture name, so a fight between the haft's grain and
        // the head's metal says which two it is.
        let mut names: Vec<&str> = Vec::new();
        for b in &parts.boxes {
            for face in &b.faces {
                if !names.contains(&face.texture.as_str()) {
                    names.push(&face.texture);
                }
            }
        }
        let model = parts.build(|name| names.iter().position(|n| *n == name).map(|i| i as u32), |_| true).expect("every picture has a layer");
        let faces: Vec<Face> = model
            .quads
            .iter()
            .map(|quad| {
                let corners = quad.corners.map(Vec3::from);
                Face { normal: (corners[1] - corners[0]).cross(corners[2] - corners[1]).normalize_or_zero(), corners, picture: quad.layer.unwrap_or(0) }
            })
            .collect();
        found.extend(fights_within(row, &faces, ITEM_CLEARANCE, false));
    }
    report(found);
}

/// **Every animal on the move**: walking and running through a whole
/// stride, a bird beating up and gliding down, a head down to the grass, a
/// head turned to look and a tail swishing. The rest pose is asked above;
/// this is the pose a player watches, and parts that only show in it -- a
/// wing spread, a leg lifted, a neck stretched -- were never held to the
/// rule.
///
/// A leg swings, a head nods and a tail swishes about the axis across the
/// animal, and a head turns about the upright, so some of their faces stay
/// in the planes they were drawn in; where the file draws one flush with a
/// neighbour that does not move with it -- a horse's neck as wide as its
/// chest, a boar's head as wide as its forelegs -- the moving corner swings
/// into the neighbour along that plane. That was 2606 pairs over the first
/// five of these motions, when this test was written and set aside; each is
/// settled now by drawing the moving face a fifth of a texel off the plane
/// while it moves (`logic::animal_tucks`, which says why that and not the
/// two ways tried before it).
///
/// Not the gallop: there the fore and hind leg of a side pass through each
/// other, and that is not a plane two faces share (`animal_tucks`).
#[test]
fn no_two_faces_of_an_animal_on_the_move_fight_over_one_plane() {
    use crate::logic::animal_model::{build, Motion};
    use primitive_shared::animals::Species;
    let layers = FaceLayers::empty_for_test();
    let mut found = Vec::new();
    for &species in Species::ALL {
        for (speed, rise, head, turning, glance) in ON_THE_MOVE {
            for step in 0..STRIDE_STEPS {
                let motion = Motion { walked: step as f32 * 0.17, speed, rise, beat: step as f32 * 0.125, head, turning, glance, age: step as f32 * 0.37, ..Default::default() };
                let (mut vertices, mut indices) = (Vec::new(), Vec::new());
                build(species, Vec3::ZERO, 0.0, motion, &layers, (15, 0), &mut vertices, &mut indices);
                let name = format!("{} at {speed} rising {rise} head {head} turning {turning} glancing {glance}, step {step}", species.name());
                found.extend(fights(&name, &faces_of(&vertices)));
            }
        }
    }
    report(found);
}

/// The motions an animal is asked in on the move, as `(speed, rise, head,
/// turning, glance)`: a walk, a run with the head down a little, grazing,
/// a bird climbing round a turn and one coming in to land -- and a head
/// turned to look, standing with it half down and walking with it up.
const ON_THE_MOVE: [(f32, f32, f32, f32, f32); 7] = [
    (1.2, 0.0, 0.0, 0.0, 0.0),
    (4.0, 0.0, -0.3, 0.0, 0.0),
    (0.0, 0.0, -1.0, 0.0, 0.0),
    (2.0, 1.5, 0.2, 0.8, 0.0),
    (3.0, -1.0, 0.0, -0.8, 0.0),
    (0.0, 0.0, -0.5, 0.0, 0.7),
    (1.2, 0.0, 0.0, 0.0, -0.7),
];

/// How many places through the stride each motion is asked at: a seventeenth
/// of a block apart, twenty of them -- one whole stride (`animal_model::STRIDE`
/// turns a block walked into two radians of it) and a little over.
const STRIDE_STEPS: usize = 20;

/// **A player on the move**: through a walk and a run, a chop and a
/// crouch, in a tunic, leggings and boots and in nothing -- the figure
/// another player watches, and the eye's own. At rest every limb hangs
/// clear (above); a swinging arm brings its forearm down past the hip, and
/// a bent knee its shin into the thigh's planes.
///
/// **Against the joint's own bar.** A knee and an elbow keep their two
/// halves' sides in one plane as they bend, and the lower half is drawn a
/// fiftieth of a sixteenth inside on purpose (`player_model::JOINT_INSET`):
/// 0.00125 of a block, which `Depth32Float` keeps apart out to 32 blocks
/// (`d² × 2⁻²⁴ / 0.05`), where a whole figure is fifty pixels tall and its
/// elbow a pixel. So two faces closer than three quarters of that are one
/// plane here -- a joint that lost its inset is still caught.
#[test]
fn no_two_faces_of_a_player_on_the_move_fight_over_one_plane() {
    use crate::logic::player_model::Pose;
    use crate::logic::player_pose::Arm;
    use primitive_shared::equipment::Slot;
    use primitive_shared::protocol::Outfit;
    let mut dressed = Outfit::BARE;
    dressed.worn[Slot::Chest.index()] = t::BLOCK_LEATHER_TUNIC;
    dressed.worn[Slot::Legs.index()] = t::BLOCK_WOOL_LEGGINGS;
    dressed.worn[Slot::Feet.index()] = t::BLOCK_LEATHER_BOOTS;
    let mut found = Vec::new();
    for (outfit, what) in [(Outfit::BARE, "bare"), (dressed, "dressed")] {
        for (speed, crouch, chop) in [(1.0, 0.0, false), (3.0, 0.0, false), (0.0, 1.0, false), (0.0, 0.0, true)] {
            for step in 0..8 {
                let phase = step as f32 / 8.0;
                let arm = chop.then_some(Arm::Chop { phase, raised: 1.0 });
                let pose = Pose { outfit, speed, phase, crouch, arm, ..Default::default() };
                let name = format!("a {what} player at {speed} crouched {crouch} chopping {chop}, step {step}");
                found.extend(fights_within(&name, &player_faces(&pose), 0.015 * SIXTEENTH, true));
            }
        }
    }
    report(found);
}

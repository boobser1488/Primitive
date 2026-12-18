//! **Every model is walked into where it is drawn.**
//!
//! ```text
//! cargo test -p primitive_client --lib where_models_collide -- --ignored --nocapture
//! ```

use glam::Vec3;
use primitive_shared::types::{BlockId, Facing, BLOCK_AIR};

use crate::engine::mesh::{self, Vertex};
use crate::engine::texture::FaceLayers;

/// One of every block drawn as a model of its own, in each way it can face,
/// as it is drawn standing in the world (`mesh::carried_model` calls the
/// world's emitters with a cell at nought), with its name.
pub(super) fn every_model() -> Vec<(BlockId, String, Vec<Vertex>)> {
    let layers = FaceLayers::empty_for_test();
    let mut out = Vec::new();
    for kind in 0..1024u32 {
        let base = kind as BlockId;
        if !primitive_shared::types::is_known_block(base) || !mesh::has_carried_model(base) {
            continue;
        }
        for facing in [Facing::North, Facing::East, Facing::South, Facing::West] {
            let id = primitive_shared::types::faced(base, facing);
            if !primitive_shared::types::is_known_block(id) || (facing != Facing::North && id == base) {
                continue;
            }
            let (mut v, mut i) = (Vec::new(), Vec::new());
            if !mesh::carried_model(id, &layers, &mut v, &mut i) || v.is_empty() || v.len() % 4 != 0 {
                continue;
            }
            // **A mortar is met at its bowl.** Its pestle is drawn with it
            // here, leaning out over the east rim, but it is the frame's
            // moving part (`mesh::mortar_moving`) and stands over the bowl
            // as a chair's back stands over its seat: the collider is the
            // bowl's (`geometry::model_footprint`), so the bowl is what it
            // is held to.
            if primitive_shared::mortar::is_mortar(id) {
                (v, i) = (Vec::new(), Vec::new());
                mesh::mortar_block([0.0; 3], id, &layers, 0xFF, &mut v, &mut i);
            }
            // **A spit is met at its pole**, for the same reason: the roast
            // on it is the frame's and as big as the piece, and the forked
            // sticks reach down into the fire's cell, where the fire is
            // what a body meets.
            // ...and a churn at its tub, the dasher let off as the pestle is.
            if primitive_shared::churn::is_churn(id) {
                (v, i) = (Vec::new(), Vec::new());
                mesh::churn_block([0.0; 3], id, &layers, 0xFF, &mut v, &mut i);
            }
            if primitive_shared::spit::is_spit(id) {
                (v, i) = (Vec::new(), Vec::new());
                mesh::spit_moving([0.0; 3], primitive_shared::spit::BLOCK_SPIT, [0; 4], 0.0, &layers, 0xFF, &mut v, &mut i);
            }
            out.push((id, format!("{} {facing:?}", primitive_shared::types::block_name(id)), v));
        }
    }
    out
}

/// What a block collides as, the box round all of it, with nothing beside it.
pub(super) fn collided(id: BlockId) -> Option<(Vec3, Vec3)> {
    let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    let mut any = false;
    primitive_shared::geometry::for_each_block_box(id, 0, 0, 0, |_, _, _| BLOCK_AIR, |a, b| {
        any = true;
        lo = lo.min(Vec3::from(a));
        hi = hi.max(Vec3::from(b));
    });
    any.then_some((lo, hi))
}

#[test]
#[ignore = "a diagnostic: prints how every model's collider sits against its drawing"]
fn where_models_collide() {
    for (id, name, model) in every_model() {
        let (lo, hi) = mesh::extent(&model);
        let fit = match collided(id) {
            Some((clo, chi)) => format!("collides {clo:.3}..{chi:.3}  off by x {:.3}/{:.3} z {:.3}/{:.3} top {:.3}", clo.x - lo.x, hi.x - chi.x, clo.z - lo.z, hi.z - chi.z, hi.y - chi.y),
            None => "collides as nothing".to_string(),
        };
        println!("{id:5} {name:34} drawn {lo:.3}..{hi:.3}  {fit}");
    }
}

/// **Every model is walked into where it is drawn**: the box round what a
/// block collides as stands, on every side and at its top, within a texel of
/// the box round what the mesher draws -- in every way the block can face.
///
/// "Найди, у каких моделей коллизия не совпадает с видом." Every model here
/// but a few collided as its whole cell across: a jug was a metre of
/// invisible wall round something half a cell wide, a stool a quarter of a
/// cell of air on every side, and a nest held a body a hand over its twigs
/// (`geometry::model_footprint`, `geometry::model_top`). The ones let off are
/// let off for a reason each, written beside it.
#[test]
fn every_model_is_walked_into_where_it_is_drawn() {
    use primitive_shared::types as t;
    // A texel, and the bites the drawing is grown by.
    const TEXEL: f32 = 1.0 / 16.0 + 2.0 * mesh::BITE / 16.0 + 1e-3;
    let mut wrong = Vec::new();
    for (id, name, model) in every_model() {
        let kind = t::block_kind(id);
        // Not models a body is meant to meet at their drawing:
        let let_off = t::is_branch(id) // the wood is read off its neighbours (`branch`)
            || t::is_door(id) // drawn as two cells from either
            || t::is_bed(id) // drawn as both halves, collided as one
            || primitive_shared::lean_to::is_lean_to(id) // `lean_to_tests`
            || kind == t::BLOCK_DRYING_RACK // stood against at its ridge: `geometry::block_box_for_aim`
            || name.starts_with("standing_torch") // walked into at its pole; the flame is wider
            || collided(id).is_none(); // nothing to walk into: a torch, a nut, a nest on the sand
        if let_off {
            continue;
        }
        let Some((clo, chi)) = collided(id) else { continue };
        let (lo, hi) = mesh::extent(&model);
        let lo = lo.max(Vec3::ZERO);
        // **A spit's pole runs on past its cell into its posts' cells**
        // (`mesh::spit_block`): the collider is the part inside this one, as
        // it is for whatever hangs over the west side, and nobody is stopped
        // by a post they could walk round.
        let hi = if primitive_shared::spit::is_spit(id) { hi.min(Vec3::new(1.0, f32::MAX, 1.0)) } else { hi };
        // Over the top, what stands above where a body stands is let off: a
        // chair's back over its seat, the flames of a fire, a sawhorse's legs
        // crossed over the beam, the tools on a bench.
        // A chest and a cache have a whole top things are put on
        // (`types::has_full_top`), and their collider is that top: a chest's
        // lid two sixteenths under it.
        let floor_on_top = matches!(kind, t::BLOCK_CHEST | t::BLOCK_CACHE_BUNDLE | t::BLOCK_CACHE_POT);
        let tall_on_top = matches!(
            kind,
            t::BLOCK_CHAIR | t::BLOCK_SAWHORSE | t::BLOCK_WORKBENCH | t::BLOCK_CAMPFIRE_LIT | t::BLOCK_FIREPIT_LIT
        ) || primitive_shared::types::is_campfire(id);
        let mut off = vec![
            ("west", clo.x - lo.x),
            ("east", hi.x - chi.x),
            ("north", clo.z - lo.z),
            ("south", hi.z - chi.z),
        ];
        if floor_on_top {
            off.clear();
        }
        if !tall_on_top && !floor_on_top {
            off.push(("top", hi.y - chi.y));
        }
        for (side, by) in off {
            if by.abs() > TEXEL {
                wrong.push(format!("{name}: collides {by:+.3} off its drawing to the {side}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{} sides of models are walked into away from where they are drawn:\n{}", wrong.len(), wrong.join("\n"));
}

use super::*;
use crate::engine::texture::FaceLayers;
use crate::logic::animal_model::{build_parts, Motion, Part};

/// A row naming a box its model does not have tucks nothing, silently: the
/// box was renamed in Blockbench, and the flicker it was there for is back.
#[test]
fn every_tucked_part_is_in_its_model() {
    let mut missing = Vec::new();
    for (species, names, _) in TUCKS {
        let model = crate::logic::animal_model::parts(*species);
        for name in *names {
            if !model.iter().any(|part| part.name == *name) {
                missing.push(format!("{} has no \"{name}\"", species.name()));
            }
        }
    }
    assert!(missing.is_empty(), "rows in animal_tucks name boxes that are gone:\n{}", missing.join("\n"));
}

/// **A tuck is never drawn at rest**: a standing animal is its file to the
/// bit, tucked or not -- which is what keeps it on the texel grid
/// (`logic::voxel_grid`) and the reason the tucks are not in the files.
#[test]
fn a_standing_animal_is_drawn_exactly_as_its_file_whatever_it_is_tucked_by() {
    let layers = FaceLayers::empty_for_test();
    for &species in Species::ALL {
        let tucked = crate::logic::animal_model::parts(species);
        let bare: Vec<Part> = tucked.iter().map(|part| Part { tuck: [0.0; 6], ..*part }).collect();
        let draw = |model: &[Part]| {
            let (mut vertices, mut indices) = (Vec::new(), Vec::new());
            build_parts(model, species, glam::Vec3::ZERO, 0.0, Motion::default(), &layers, (15, 0), &mut vertices, &mut indices);
            vertices.iter().map(|v| v.position).collect::<Vec<_>>()
        };
        assert_eq!(draw(tucked), draw(&bare), "a standing {} is drawn tucked", species.name());
    }
}

/// ...and a walking one is drawn tucked, by exactly the table: a leg the
/// table moves a fifth of a texel is a fifth of a texel from where the bare
/// model puts it, a part with no row is not moved at all, and nothing is
/// moved by more than its row says.
#[test]
fn a_walking_wolf_draws_its_legs_where_the_table_puts_them() {
    let layers = FaceLayers::empty_for_test();
    let tucked = crate::logic::animal_model::parts(Species::Wolf);
    let bare: Vec<Part> = tucked.iter().map(|part| Part { tuck: [0.0; 6], ..*part }).collect();
    let walking = Motion { speed: Species::Wolf.walk_speed(), walked: 0.4, ..Default::default() };
    let draw = |model: &[Part]| {
        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        build_parts(model, Species::Wolf, glam::Vec3::ZERO, 0.0, walking, &layers, (15, 0), &mut vertices, &mut indices);
        vertices
    };
    let (a, b) = (draw(tucked), draw(&bare));
    assert_eq!(a.len(), b.len());
    // Each part is 24 vertices, in the model's order.
    for (index, part) in tucked.iter().enumerate() {
        let most = (index * 24..index * 24 + 24)
            .map(|k| (glam::Vec3::from(a[k].position) - glam::Vec3::from(b[k].position)).length() * 16.0)
            .fold(0.0, f32::max);
        let largest = part.tuck.iter().fold(0.0f32, |m, t| m.max(t.abs()));
        assert!(most <= largest + 1e-3, "the wolf's {} moved {most} sixteenths for a tuck of {largest}", part.name);
        if part.gait != crate::logic::animal_model::Gait::Still {
            assert!((most - largest).abs() < 1e-3, "the wolf's {} moved {most} sixteenths for a tuck of {largest}", part.name);
        }
    }
}

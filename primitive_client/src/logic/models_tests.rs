use super::*;
use crate::engine::mesh::Vertex;
use crate::logic::animal_model::build_parts;

fn animal_mesh(model: &[Part], species: Species, walked: f32, speed: f32) -> Vec<Vertex> {
    let layers = crate::engine::texture::FaceLayers::empty_for_test();
    let (mut v, mut i) = (Vec::new(), Vec::new());
    let motion = crate::logic::animal_model::Motion { walked, speed, ..Default::default() };
    build_parts(model, species, glam::Vec3::new(3.0, 60.0, -2.0), 0.7, motion, &layers, (15, 0), &mut v, &mut i);
    v
}

fn prop_mesh(boxes: &[PropBox], loaded: bool) -> Vec<Vertex> {
    let layers = crate::engine::texture::FaceLayers::empty_for_test();
    let (mut v, mut i) = (Vec::new(), Vec::new());
    crate::engine::mesh::push_prop([1.0, 2.0, 3.0], boxes, 1, loaded, crate::engine::mesh::Hinged::Whole, |_| 0, 0, &layers, 0xA7, &mut v, &mut i);
    v
}

fn bytes(v: &[Vertex]) -> &[u8] {
    bytemuck::cast_slice(v)
}

/// Standing, walking, running and -- for a bird -- flying: every gait
/// a part can be drawn in, so a pivot or a hinge that moved shows.
const PACES: [(f32, f32); 4] = [(0.0, 0.0), (0.4, 3.0), (1.3, 4.5), (2.2, 9.0)];

fn same_animal(a: &[Part], b: &[Part], species: Species) -> bool {
    PACES.iter().all(|&(walked, speed)| {
        bytes(&animal_mesh(a, species, walked, speed)) == bytes(&animal_mesh(b, species, walked, speed))
    })
}

#[test]
fn every_file_in_assets_models_is_built_in_and_every_built_in_model_reads() {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../assets/models");
    let mut on_disk = Vec::new();
    for folder in ["animals", "furniture", "misc", "workstations"] {
        for entry in std::fs::read_dir(root.join(folder)).expect("the folder is there") {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|e| e == "bbmodel") {
                on_disk.push(format!("{folder}/{}", path.file_name().unwrap().to_string_lossy()));
            }
        }
    }
    // ...and the player, at the top (`player_file`).
    if root.join(crate::logic::player_file::FILE).is_file() {
        on_disk.push(crate::logic::player_file::FILE.to_string());
    }
    on_disk.sort();
    let mut built_in: Vec<String> = crate::embedded::MODELS.iter().map(|(name, _)| name.to_string()).collect();
    built_in.sort();
    assert_eq!(on_disk, built_in, "embedded::MODELS and assets/models disagree");

    // Reading panics on a built-in file that does not read, naming it.
    let library = Library::read(None);
    for &species in Species::ALL {
        assert!(!library.animal(species).is_empty(), "{species:?} has no model");
    }
    for prop in Prop::ALL {
        assert!(!library.prop(prop).is_empty(), "{prop:?} has no model");
    }
}

/// The writer and the reader are exact inverses, to the bit of every
/// vertex -- which is what let the tables be written out once and
/// deleted, and what keeps `--export-models` honest.
#[test]
fn a_model_read_back_from_its_file_is_the_model_that_was_written() {
    for &species in Species::ALL {
        let model = animal(species);
        let text = animal_project(species, model, None).pretty();
        let read = animal_parts(&Document::parse(&text).unwrap()).unwrap();
        assert!(same_animal(model, &read, species), "{species:?} changed on the way through its file");
        let names: Vec<&str> = read.iter().map(|p| p.name).collect();
        assert_eq!(names, model.iter().map(|p| p.name).collect::<Vec<_>>());
    }
    for p in Prop::ALL {
        let model = prop(p);
        let text = prop_project(p, model).pretty();
        let read = prop_boxes(&Document::parse(&text).unwrap()).unwrap();
        for loaded in [false, true] {
            assert!(bytes(&prop_mesh(model, loaded)) == bytes(&prop_mesh(&read, loaded)), "{p:?}");
        }
    }
}

/// The boar's file with its bristles -- the ridge along its back, its
/// highest box -- a quarter of a block taller.
fn taller_boar() -> String {
    let mut json = Json::parse(crate::embedded::model("animals/boar.bbmodel").unwrap()).unwrap();
    let Some(Json::List(elements)) = json.get_mut("elements") else { panic!("no elements") };
    let body = elements.iter_mut().find(|e| e.get("name").and_then(Json::as_str) == Some("bristles")).unwrap();
    let Some(Json::List(to)) = body.get_mut("to") else { panic!("no to") };
    let Json::Number(y) = &mut to[1] else { panic!("no y") };
    *y += 4.0;
    json.pretty()
}

fn top(v: &[Vertex]) -> f32 {
    v.iter().map(|v| v.position[1]).fold(f32::MIN, f32::max)
}

#[test]
fn a_model_file_edited_beside_the_game_changes_what_is_drawn() {
    let dir = std::env::temp_dir().join(format!("primitive-models-edit-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("animals")).unwrap();
    std::fs::write(dir.join("animals/boar.bbmodel"), taller_boar()).unwrap();
    let edited = Library::read(Some(&dir));
    let _ = std::fs::remove_dir_all(&dir);

    let (before, after) = (animal(Species::Boar), edited.animal(Species::Boar));
    let rise = top(&animal_mesh(after, Species::Boar, 0.0, 0.0)) - top(&animal_mesh(before, Species::Boar, 0.0, 0.0));
    assert!((rise - 0.25).abs() < 1e-3, "four sixteenths on the bristles raised the boar by {rise}");
    // Nothing but the file that was there changed.
    assert!(same_animal(animal(Species::Deer), edited.animal(Species::Deer), Species::Deer));
}

#[test]
fn a_model_file_that_does_not_read_is_drawn_as_the_built_in_one() {
    let dir = std::env::temp_dir().join(format!("primitive-models-broken-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("animals")).unwrap();
    std::fs::create_dir_all(dir.join("furniture")).unwrap();
    // Half a save, and a stool made of something nobody has heard of.
    let boar = taller_boar();
    std::fs::write(dir.join("animals/boar.bbmodel"), &boar[..boar.len() / 2]).unwrap();
    let stool = crate::embedded::model("furniture/stool.bbmodel").unwrap().replace("\"post\"", "\"marble\"");
    std::fs::write(dir.join("furniture/stool.bbmodel"), &stool).unwrap();
    let library = Library::read(Some(&dir));
    let _ = std::fs::remove_dir_all(&dir);

    assert!(same_animal(animal(Species::Boar), library.animal(Species::Boar), Species::Boar));
    assert!(bytes(&prop_mesh(prop(Prop::Stool), false)) == bytes(&prop_mesh(library.prop(Prop::Stool), false)));
    // ...and what was wrong is said in words a person can act on.
    let error = prop_boxes(&Document::parse(&stool).unwrap()).unwrap_err();
    assert!(error.contains("\"marble\"") && error.contains("boards"), "{error}");
    let error = Document::parse(&boar[..boar.len() / 2]).unwrap_err();
    assert!(error.starts_with("line "), "{error}");
}

#[test]
fn a_face_wears_the_square_of_the_sheet_its_uv_starts_in() {
    for (slot, skin) in Skin::ALL.into_iter().enumerate() {
        assert_eq!(skin.slot(), slot, "Skin::ALL is out of slot order at {skin:?}");
        let [x1, y1, x2, y2] = tile_uv(skin);
        assert!(x2 <= (SHEET_COLUMNS * TILE) as f64 && y2 <= (SHEET_ROWS * TILE) as f64, "{skin:?} runs off the sheet");
        assert_eq!((x2 - x1, y2 - y1), (TILE as f64, TILE as f64));
    }
}

#[test]
fn a_wing_is_a_group_whose_origin_is_its_hinge_and_a_leg_a_group_by_its_name() {
    let gull = animal(Species::Gull);
    assert!(gull.iter().any(|p| matches!(p.gait, Gait::Wing(h) if h != 0)), "the gull lost its hinged wings");
    assert!(gull.iter().any(|p| p.gait == Gait::Folded));
    let boar = animal(Species::Boar);
    assert!(boar.iter().any(|p| p.gait == Gait::LegFront) && boar.iter().any(|p| p.gait == Gait::LegBack));
    let bear = animal(Species::Bear);
    assert!(bear.iter().any(|p| p.pivot.is_some()), "the bear's paws no longer swing from its shoulders");
}

/// Blockbench 5 keeps a group's name and origin in a top-level `groups`
/// list and only uuids in the outliner, and the shipped gull was saved
/// that way: its wings have to come out hinged and folded, not still.
#[test]
fn a_blockbench_five_file_keeps_its_groups_out_of_the_outliner_and_still_moves() {
    let text = crate::embedded::model("animals/gull.bbmodel").unwrap();
    let parts = animal_parts(&Document::parse(text).unwrap()).unwrap();
    assert!(parts.iter().any(|p| matches!(p.gait, Gait::Wing(h) if h != 0)), "the gull's wings lost their hinge");
    assert!(parts.iter().any(|p| p.gait == Gait::Folded), "the gull's folded wings are still");
    let five = r#"{"elements": [{"name": "leg", "uuid": "e", "from": [0, 0, 0], "to": [1, 2, 1], "origin": [0.5, 2, 0.5],
            "faces": {"up": {"uv": [0, 0, 16, 16]}, "down": {"uv": [0, 0, 16, 16]}, "east": {"uv": [0, 0, 16, 16]},
            "west": {"uv": [0, 0, 16, 16]}, "south": {"uv": [0, 0, 16, 16]}, "north": {"uv": [0, 0, 16, 16]}}}],
            "resolution": {"width": 64, "height": 48},
            "groups": [{"name": "hare", "uuid": "r", "origin": [0, 1, 0]}, {"name": "leg_back", "uuid": "g", "origin": [0, 1, 0]}],
            "outliner": [{"uuid": "r", "children": [{"uuid": "g", "children": ["e"]}]}]}"#;
    let parts = animal_parts(&Document::parse(five).unwrap()).unwrap();
    assert_eq!(parts[0].gait, Gait::LegBack);
    assert_eq!(parts[0].at, [0.5, 0.0, 0.5], "the root's origin was not taken as the centre");
}

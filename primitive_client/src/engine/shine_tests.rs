use super::*;

/// A table like the atlas's: ice low, a metal past the eighth bit and one
/// past the tenth, where a layer's top bits ride in the `uv` word.
fn a_table() -> Vec<(u32, Material)> {
    vec![(37, ICE), (300, WORKED_METAL), (301, WORKED_METAL), (1100, WEATHERED_BRONZE)]
}

#[test]
fn with_the_row_off_the_terrain_shader_is_the_file_it_was() {
    let file = include_str!("shader.wgsl");
    let out = specialise(Cow::Borrowed(file), false, &a_table());
    assert!(matches!(out, Cow::Borrowed(_)), "off must hand the text back without copying it");
    assert_eq!(out.as_ref(), file, "off must be the stock shader to the byte");
    assert!(!file.contains("fn fs_shine("), "the stock file must carry no shine of its own");
}

#[test]
fn with_the_row_on_the_shader_carries_the_entry_point_and_every_shiny_layer() {
    let out = specialise(Cow::Borrowed(include_str!("shader.wgsl")), true, &a_table());
    assert!(out.contains("fn fs_shine("));
    for layer in ["37u", "300u, 301u", "1100u"] {
        assert!(out.contains(&format!("case {layer}:")), "no case for {layer}");
    }
}

/// **The shine compiles whole and split, at the lighting steps and the
/// reflection steps it can be drawn at**: an appended entry point nobody
/// compiles until a player turns the row on is a shader that fails on that
/// player's machine and nowhere else -- and split, its one fetch from the
/// atlas has to go through `AtlasSplit::specialise` with every other.
#[test]
fn the_shine_compiles_whole_and_split_at_every_step_it_is_drawn_at() {
    use crate::engine::lighting::Quality;
    use crate::engine::water::Reflections;
    use naga::valid::{Capabilities, ValidationFlags, Validator};
    for quality in [Quality::Simple, Quality::Vivid, Quality::High] {
        for step in [Reflections::Screen, Reflections::Full] {
            let lit = quality.specialise(include_str!("shader.wgsl"));
            let stepped = crate::engine::opt::water_step(lit, step);
            let shining = specialise(stepped, true, &a_table());
            for arrays in [1u32, 5] {
                let split = crate::engine::texture::AtlasSplit { per_array: crate::engine::texture::MIN_PER_ARRAY, arrays };
                let text = split.specialise(Cow::Borrowed(shining.as_ref()));
                let module = naga::front::wgsl::parse_str(&text)
                    .unwrap_or_else(|e| panic!("{quality:?} {step:?} in {arrays} array(s):\n{}", e.emit_to_string(&text)));
                Validator::new(ValidationFlags::all(), Capabilities::all())
                    .validate(&module)
                    .unwrap_or_else(|e| panic!("{quality:?} {step:?} in {arrays} array(s): {e:?}"));
                assert!(module.entry_points.iter().any(|e| e.name == "fs_shine"));
            }
        }
    }
}

/// **Ice and the worked metals shine, and the stone does not** -- by the
/// picture, so every block that wears ice's picture shines with it, and a
/// picture renamed on disk is a test gone red rather than a shine gone
/// quietly.
#[test]
fn ice_and_the_metal_plates_shine_and_stone_does_not() {
    for (file, _) in PICTURES {
        assert!(crate::embedded::texture(file).is_some(), "{file} shines but is no picture the game carries");
    }
    assert_eq!(material_of("terrain/ice.png"), Some(ICE));
    for metal in ["copper", "tin", "bronze", "iron", "steel"] {
        assert!(material_of(&format!("metal/{metal}_metal.png")).is_some_and(|m| m.metal), "{metal} should shine as a metal");
    }
    for dull in ["terrain/stone.png", "rocks/marble.png", "pottery/bricks.png", "terrain/water.png", "metal/copper_ore.png"] {
        assert_eq!(material_of(dull), None, "{dull} should not shine");
    }
    // Ice is the faintest straight on and the brightest along: water's F0,
    // and the strongest of them.
    assert!(PICTURES.iter().all(|(_, m)| m.f0 >= ICE.f0 && m.strength <= ICE.strength));
}

/// What the atlas the game loads publishes: the ice, each metal plate and
/// the bronze pictures, and every block that wears the ice's picture --
/// a sheet and an icicle too -- on a shiny layer.
#[test]
fn the_loaded_atlas_marks_every_ice_block_and_no_stone() {
    use primitive_shared::types::{BLOCK_ICE, BLOCK_ICE_SHEET, BLOCK_MARBLE, BLOCK_STONE};
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let textures = crate::engine::texture::TextureManager::load(device, queue, assets, 1).expect("textures load");
    let layers = textures.face_layers();
    assert_eq!(textures.shiny_layers().len(), PICTURES.len(), "one layer a shiny picture: {:?}", textures.shiny_layers());
    for block in [BLOCK_ICE, BLOCK_ICE_SHEET] {
        assert!(layers.shines(layers.layer_for_face(block, 0)), "block {block} should shine");
    }
    for block in [BLOCK_STONE, BLOCK_MARBLE] {
        assert!(!layers.shines(layers.layer_for_face(block, 0)), "block {block} should not shine");
    }
}

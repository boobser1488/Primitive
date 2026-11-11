use super::*;

fn validates(name: &str, source: &str) {
    let module = naga::front::wgsl::parse_str(source).unwrap_or_else(|e| panic!("{name} does not parse: {e}"));
    naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all())
        .validate(&module)
        .unwrap_or_else(|e| panic!("{name} does not validate: {e:?}"));
}

/// The sky as this crate ships it -- a plain moon, no grade -- is a shader
/// on its own: a renderer with no game behind it can draw it.
#[test]
fn the_engine_s_own_sky_compiles_without_a_game_s_look() {
    validates("the shipped sky", SKY_WGSL);
    validates("the default look", &SkyLook::default().wgsl());
    assert_eq!(SkyLook::default().wgsl(), SKY_WGSL, "the default look rewrote the file");
}

/// A stand-in grade -- not this crate's, and not any game's -- and a moon
/// of every tone go in where they belong and the sky still compiles: what
/// a game's look has to satisfy is the three names the block declares.
#[test]
fn a_game_s_grade_and_moon_are_written_in_and_the_sky_still_compiles() {
    let block = format!(
        "{GRADE_FROM}\n// a stand-in grade\nconst GRADE: bool = true;\nconst GRADE_LUMA: vec3<f32> = vec3<f32>(0.3, 0.6, 0.1);\n\
         fn grade(colour: vec3<f32>) -> vec3<f32> {{ return colour * 0.5; }}\n"
    );
    let rows = [0x1b1b_1b1b, 0xe4e4_e4e4, 0, 0xffff_ffff, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12];
    let text = SkyLook { grade: Some(&block), moon_rows: Some(rows) }.wgsl();
    validates("the stand-in look", &text);
    assert!(text.contains("// a stand-in grade"));
    assert!(!text.contains("The grade's place, and no grade in it"), "the engine's empty grade is still there");
    assert!(text.contains(&moon_rows_wgsl(&rows)));
    assert!(!text.contains(&moon_rows_wgsl(&PLAIN_MOON)), "the plain moon is still there");
}

/// The rows are written the way the file has always had them, so a game
/// that reads its moon back off the text reads the words it handed in.
#[test]
fn the_moon_s_rows_are_written_as_the_file_writes_them() {
    let mut rows = PLAIN_MOON;
    rows[1] = 0xaaa5_56aa;
    let written = moon_rows_wgsl(&rows);
    assert!(written.starts_with("array<u32, 16>(0xaaaaaaaau, 0xaaa556aau, 0xaaaaaaaau"), "{written}");
    assert!(SKY_WGSL.contains(&format!("var<private> MOON_ROWS: array<u32, 16> = {};", moon_rows_wgsl(&PLAIN_MOON))));
}

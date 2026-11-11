use super::*;

const SOURCE: &str = "const A: f32 = 1.0;\r\n// <from>\r\nfn f() -> f32 { return 0.0; }\r\n// <to>\r\nvar<private> ROWS: array<u32, 2> = array<u32, 2>(1u, 2u);\r\nconst AB: f32 = 3.0;\r\n";

#[test]
fn a_block_is_swapped_between_its_markers_in_the_source_s_line_endings() {
    let out = splice(SOURCE, "// <from>", "// <to>", "// <from>\nfn f() -> f32 { return 1.0; }\n");
    assert_eq!(
        out,
        "const A: f32 = 1.0;\r\n// <from>\r\nfn f() -> f32 { return 1.0; }\r\n// <to>\r\nvar<private> ROWS: array<u32, 2> = array<u32, 2>(1u, 2u);\r\nconst AB: f32 = 3.0;\r\n"
    );
}

/// The value is written over and nothing else on the line moves: the name
/// `A` does not catch `AB`, and a private array is a declaration too.
#[test]
fn a_value_is_written_over_its_own_declaration_and_no_other() {
    let out = set_value(SOURCE, "A", "2.5");
    assert!(out.starts_with("const A: f32 = 2.5;\r\n"), "{out}");
    assert!(out.contains("const AB: f32 = 3.0;\r\n"));
    let out = set_value(&out, "ROWS", "array<u32, 2>(7u, 8u)");
    assert!(out.contains("var<private> ROWS: array<u32, 2> = array<u32, 2>(7u, 8u);\r\n"), "{out}");
}

/// Writing back the value a line already has gives the text it was, to the
/// byte: what lets a game prove its specialised shader is the file it was.
#[test]
fn writing_back_what_is_there_changes_nothing() {
    assert_eq!(set_value(SOURCE, "ROWS", "array<u32, 2>(1u, 2u)"), SOURCE);
    assert_eq!(splice(SOURCE, "// <from>", "// <to>", "// <from>\r\nfn f() -> f32 { return 0.0; }\r\n"), SOURCE);
}

#[test]
#[should_panic(expected = "`MISSING` is declared 0 times")]
fn a_name_the_shader_does_not_declare_is_refused() {
    set_value(SOURCE, "MISSING", "1.0");
}

#[test]
#[should_panic(expected = "the shader has no `// <gone>`")]
fn a_marker_the_shader_does_not_have_is_refused() {
    splice(SOURCE, "// <gone>", "// <to>", "// <gone>\n");
}

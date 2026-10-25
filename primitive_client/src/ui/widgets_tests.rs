//! The game's own checks on the widgets: that its screens write at the
//! named sizes, and that its pictures are where the atlas put them. The
//! widgets' own tests -- every hit test against what draws it, the
//! layout's arithmetic, the text -- moved with them to Bad Engine
//! (`bad_engine_ui`'s `widgets_tests.rs`).

use super::*;

/// **The stone screens write at the five named sizes and at no
/// others**, and this reads the source to say so.
///
/// ## Why a test that parses Rust
///
/// Because the property is about what somebody types. Every other
/// way of checking it needs the scale to stop being an `f32`, and
/// making it a newtype means touching a hundred call sites in six
/// files to catch a mistake nobody makes twice a year. What this
/// costs is forty lines of bracket matching; what it buys is that
/// `p.text(..., 0.62, ...)` -- the exact line that gave one screen
/// two captions at two sizes -- cannot be committed again.
///
/// ## What it allows
///
/// A named size, a variable, or a call. `fitted_scale(word,
/// size::caption(), room, 0.7)` is *right*: the ceiling is one of the
/// five and the floor is how far a long word may come down before it
/// is left to overflow. What it refuses is a scale argument that
/// *starts* with a digit, which is the shape every one of the
/// thirteen sizes had.
///
/// ## What it does not cover
///
/// The HUD and the menu. They are different surfaces and they have
/// always had sizes of their own -- see the note on `widgets::size`.
#[test]
fn the_stone_screens_write_at_the_named_sizes_and_at_no_others() {
    // The screens the player was talking about: the pack, the
    // things that share its widgets, and the journal's pages.
    let sources: [(&str, &str); 9] = [
        ("inventory_screen.rs", include_str!("inventory_screen.rs")),
        ("chest_screen.rs", include_str!("chest_screen.rs")),
        ("station_screen.rs", include_str!("station_screen.rs")),
        ("mannequin.rs", include_str!("mannequin.rs")),
        ("ladder_screen.rs", include_str!("ladder_screen.rs")),
        ("recipe_book.rs", include_str!("recipe_book.rs")),
        ("give_screen.rs", include_str!("give_screen.rs")),
        ("map_screen.rs", include_str!("map_screen.rs")),
        ("journal.rs", include_str!("journal.rs")),
    ];
    // Which argument of each call is the size.
    let calls: [(&str, usize); 5] = [
        (".text(", 3),
        (".text_centred(", 3),
        (".label_in(", 2),
        (".label_left(", 3),
        (".label_in_two_tones(", 2),
    ];
    let mut offenders = Vec::new();
    for (name, source) in sources {
        for (call, index) in calls {
            let mut from = 0;
            while let Some(at) = source[from..].find(call) {
                let open = from + at + call.len();
                from = open;
                let Some(args) = balanced(&source[open..]) else {
                    continue;
                };
                let Some(scale) = split_top_level(args).into_iter().nth(index) else {
                    continue;
                };
                let scale = scale.trim();
                if scale.starts_with(|c: char| c.is_ascii_digit()) {
                    let line = source[..open].matches('\n').count() + 1;
                    offenders.push(format!("{name}:{line} writes at {scale}"));
                }
            }
        }
    }
    // ...and the back door: a file that writes `SCALE` at the call
    // site and defines `const SCALE: f32 = 0.62;` ten lines up has
    // named nothing. Every `*_SCALE` on these screens has to be one
    // of the five or derived from one.
    for (name, source) in sources {
        for (at, text) in source.lines().enumerate() {
            let text = text.trim();
            // The map's zoom is a scale too and it is not a text
            // one: `MIN_SCALE` is blocks to the pixel. Named here
            // rather than guessed from the identifier, because a
            // guess is how a real offender gets waved through.
            let zoom = ["MIN_SCALE", "MAX_SCALE", "DEFAULT_SCALE"]
                .iter()
                .any(|name| text.contains(name));
            let is_size = text.starts_with("const ")
                && text.contains("SCALE")
                && text.contains(": f32 =")
                && !zoom;
            if is_size && !text.contains("size::") {
                offenders.push(format!("{name}:{} defines {text}", at + 1));
            }
        }
    }
    assert!(
        offenders.is_empty(),
        "a size nobody named -- use one of `widgets::size`:\n{}",
        offenders.join("\n"),
    );
    // ...and the scan itself has to be doing something, or a
    // refactor that renamed `text` would make this pass forever.
    assert!(
        sources.iter().any(|(_, s)| s.contains("size::caption()")),
        "the scan found no named sizes at all: has `Painter::text` been renamed?",
    );
}

/// The text of a call's arguments: everything up to the `)` that
/// closes the `(` just consumed.
fn balanced(after_open: &str) -> Option<&str> {
    let mut depth = 1usize;
    for (at, c) in after_open.char_indices() {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(&after_open[..at]);
                }
            }
            _ => {}
        }
    }
    None
}

/// Splits on the commas that are not inside a nested call.
fn split_top_level(args: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let (mut depth, mut start) = (0usize, 0usize);
    for (at, c) in args.char_indices() {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                parts.push(&args[start..at]);
                start = at + 1;
            }
            _ => {}
        }
    }
    parts.push(&args[start..]);
    parts
}

#[test]
fn every_piece_of_the_skin_is_the_picture_the_atlas_loads_for_it() {
    // The lookup is arithmetic -- base plus piece number -- so the
    // two lists are one list written twice. A picture moved in
    // either draws a heart where a tab's mark belongs, at run time, on a
    // graphics card, with nothing anywhere to say so.
    use crate::engine::texture::{EXTRA_TEXTURES, EXTRA_STRETCHED_LEATHER, EXTRA_UI_SKIN, UI_SKIN_PIECES};
    assert_eq!(UI_SKIN_PIECES, Piece::ALL.len(), "the run is not as long as the skin");
    for (index, piece) in Piece::ALL.into_iter().enumerate() {
        assert_eq!(piece.file(), EXTRA_TEXTURES[EXTRA_UI_SKIN + index], "{piece:?}");
        assert!(
            crate::embedded::texture(piece.file()).is_some(),
            "{piece:?} names {} and nothing is compiled in under it",
            piece.file(),
        );
        assert_eq!(Skin::at(100).layer(piece), Some(100 + index as u32));
        assert_eq!(Skin::NONE.layer(piece), None);
    }
    // ...and the run really is at the end of the list, which is what
    // `EXTRA_STRETCHED_LEATHER` is derived from.
    assert_eq!(EXTRA_TEXTURES[EXTRA_STRETCHED_LEATHER], "hide/stretched_leather.png");
    assert_eq!(EXTRA_UI_SKIN + UI_SKIN_PIECES, EXTRA_TEXTURES.len());
}

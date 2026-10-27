use super::*;

const SNOWMAN: char = '\u{2603}';

/// The baseline: the last row a letter that does not descend inks.
const BASELINE: usize = ABOVE + CAP_HEIGHT - 1;
/// The first row of a small letter's x-height.
const X_TOP: usize = 5;

/// The letters that hang below the baseline, in all three alphabets.
///
/// Written out rather than derived, because the point of the list is
/// that it is a decision: `р` and `у` belong here and did not use to
/// be, and nothing but a person can say that `ф` does and `Ф` does
/// not. `tools/textures/draw_font.py` holds the same list.
const DESCENDING: &[char] = &[
    ',', ';', '_', 'g', 'j', 'p', 'q', 'y', 'Д', 'Ц', 'Щ', 'д', 'р', 'у', 'ф', 'ц', 'щ', 'Ą',
    'ą', 'Ę', 'ę',
];

fn at(c: char, row: usize, column: usize) -> bool {
    lit(&glyph(c), row, column)
}

#[test]
fn every_character_the_font_promises_is_actually_drawn() {
    // A character falling through to the box is a hole in the font,
    // and the menus draw arbitrary text the player has typed. This
    // walks the whole of `ORDER` rather than printable ASCII, which
    // is what the old version of it did -- and that is exactly why
    // the faults in the Cyrillic and the Polish went unseen.
    for c in ORDER.chars() {
        if c == ' ' {
            continue;
        }
        assert_ne!(glyph(c), MISSING, "{c:?} has no drawing of its own");
        assert!(glyph(c).iter().any(|r| *r != 0), "{c:?} is blank");
    }
}

#[test]
fn no_letter_in_any_alphabet_touches_the_next_one() {
    // **The fault this test was written for.** The gap between
    // characters lives in column 9 of each cell, and the check for
    // it used to walk `0x20..=0x7e` -- so `Д`, `Щ`, `Ю`, `д`, `щ`
    // and `ю` had ink in it for as long as the game has spoken
    // Russian, and `ЮЖНЫЙ ЩИТ` came out as a run of blots.
    for c in ORDER.chars() {
        if c == '_' {
            continue; // deliberately joins up, see the module docs
        }
        for row in 0..CELL {
            assert!(!at(c, row, GLYPH_WIDTH - 1), "{c:?} touches the next glyph on row {row}");
        }
    }
}

#[test]
fn no_glyph_is_wider_than_its_advance() {
    // The six columns past the advance are never drawn -- the quad
    // stops at ten -- so ink there is ink nobody sees.
    for c in ORDER.chars() {
        for row in 0..CELL {
            for column in GLYPH_WIDTH..CELL {
                assert!(!at(c, row, column), "{c:?} is wider than {GLYPH_WIDTH} px on row {row}");
            }
        }
    }
}

#[test]
fn only_the_letters_that_should_hang_below_the_line_do() {
    // Anything else that did would collide with the line beneath.
    for c in ORDER.chars() {
        let descends = glyph(c)[BASELINE + 1..].iter().any(|r| *r != 0);
        assert_eq!(descends, DESCENDING.contains(&c), "{c:?} descends: {descends}");
    }
}

#[test]
fn the_letters_with_descenders_actually_use_them() {
    // The whole reason for the rows under the line -- and the reason
    // the Cyrillic was redrawn: `путь` and `цель` were squashed into
    // the x-height while `player` was not.
    for &c in DESCENDING {
        assert!(glyph(c)[BASELINE + 1..].iter().any(|r| *r != 0), "{c:?} is still sitting on the baseline");
    }
}

#[test]
fn nothing_but_a_mark_over_a_capital_reaches_above_the_cap_line() {
    // The two rows over `top` hang into the leading of the line above,
    // which is room for a mark and for nothing else: a bracket or a
    // tall `f` up there would touch a descender of that line.
    let marked = "ЁЙĆŃÓŚŹŻ";
    for c in ORDER.chars() {
        let above = glyph(c)[..ABOVE].iter().any(|r| *r != 0);
        assert_eq!(above, marked.contains(c), "{c:?} reaches over the cap line: {above}");
    }
}

#[test]
fn the_typewriter_stands_its_stems_on_slabs() {
    // What makes this face the one the owner chose: a foot across every
    // stem that meets the baseline, three pixels wide, on capitals and
    // small letters alike -- and the same feet in both alphabets.
    for c in ['H', 'Н', 'K', 'П', 'h', 'n', 'm', 'н', 'п'] {
        assert!(
            at(c, BASELINE, 0) && at(c, BASELINE, 1) && at(c, BASELINE, 2),
            "{c:?} has no foot under its left stem"
        );
    }
    for c in ['T', 'Т', 'I', 'l', 'i', '1'] {
        assert!(at(c, BASELINE, 3) && at(c, BASELINE, 4) && at(c, BASELINE, 5), "{c:?} has no slab");
    }
    // ...and the heads: the top of a capital's stem carries one too.
    for c in ['H', 'N', 'K', 'U', 'Ш', 'Ч'] {
        assert!(at(c, ABOVE, 0) && at(c, ABOVE, 1), "{c:?} has no head on its left stem");
    }
}

#[test]
fn the_a_and_the_g_have_two_storeys() {
    // The reference's two most typewriter letters. A one-storey `a` is
    // a bowl and a stem; this one has a closed bowl *under* an arch,
    // so the column through its middle crosses ink three times.
    let crossings = |c: char, column: usize| {
        let rows = glyph(c);
        (1..CELL).filter(|&row| lit(&rows, row, column) && !lit(&rows, row - 1, column)).count()
    };
    assert!(crossings('a', 3) >= 3, "a is one storey");
    assert!(crossings('g', 2) >= 3, "g is one storey");
}

/// How many pixels tell two letters apart.
fn apart(a: char, b: char) -> u32 {
    glyph(a).iter().zip(glyph(b).iter()).map(|(x, y)| (x ^ y).count_ones()).sum()
}

/// **The pairs a reader can mistake, each held apart.**
///
/// The floors are what the face was drawn to, less a pixel or two of
/// room for a redrawing. Two have a history: `Н`/`И` was the pair the
/// six-by-nine book-hand lost (a serif in the counter) and is now
/// fifteen pixels apart, and `З`/`Э` was the pair this face's own
/// first drawing lost -- `Э` was `З` with a straight back, and in a
/// specimen `ЗЭ3` read `333`. `Ш`/`Щ` and `Е`/`Ё` are allowed to be
/// close because what separates them stands clear of the letter (a
/// tail below, two dots above).
#[test]
fn confusable_letters_stay_apart() {
    for (a, b, floor) in [
        ('Н', 'И', 12),
        ('N', 'И', 16),
        ('H', 'N', 12),
        ('Ы', 'Ь', 14),
        ('П', 'Л', 16),
        ('Ш', 'Щ', 3),
        ('O', 'Q', 5),
        ('O', '0', 30),
        ('l', 'I', 5),
        ('I', '1', 8),
        ('l', '1', 4),
        ('h', 'b', 6),
        ('n', 'h', 4),
        ('E', 'F', 5),
        ('T', 'Г', 20),
        ('Е', 'Ё', 2),
        ('и', 'н', 10),
        ('З', 'Э', 18),
        ('З', '3', 18),
        ('c', 'e', 6),
    ] {
        let d = apart(a, b);
        assert!(d >= floor, "{a:?} and {b:?} are {d} pixels apart, closer than {floor}");
    }
}

#[test]
fn an_m_is_not_an_r_beside_an_n() {
    // `rn` is two advances and `m` one, so a fixed grid already keeps
    // them apart in width -- what is left to hold is the letter: an
    // `m` crosses three stems at its middle, an `n` two and an `r` one.
    let stems = |c: char| {
        let rows = glyph(c);
        let row = 9;
        (0..GLYPH_WIDTH).filter(|&x| lit(&rows, row, x) && (x == 0 || !lit(&rows, row, x - 1))).count()
    };
    assert_eq!((stems('m'), stems('n'), stems('r')), (3, 2, 1));
}

/// **`РЮКЗАК` read `PIOKЗAK`.** The `Ю`'s stem and its `O` had one column of
/// air between them, the bar was the only ink in it and the stem's slab feet
/// ran into the `O`'s corners, so the letter was an `I` set against an `O`.
/// Above and below the bar, both the capital and the small one keep two clear
/// columns between the stem and the bowl -- and the bar crosses both.
#[test]
fn the_yu_is_a_stem_a_bar_and_an_o_and_not_an_i_beside_an_o() {
    for (c, rows, bar) in [('Ю', ABOVE + 1..BASELINE, ABOVE + 5), ('ю', X_TOP + 1..BASELINE, X_TOP + 3)] {
        for row in rows {
            let ink: Vec<usize> = (0..GLYPH_WIDTH).filter(|&x| at(c, row, x)).collect();
            if row == bar {
                assert!(at(c, row, 2) && at(c, row, 3), "{c:?}: the bar does not cross the gap at row {row}");
            } else {
                assert!(!at(c, row, 2) && !at(c, row, 3), "{c:?}: the stem and the O touch at row {row}: {ink:?}");
                assert!(at(c, row, 1) && at(c, row, 4), "{c:?}: no stem or no O at row {row}: {ink:?}");
            }
        }
    }
}

#[test]
fn every_capital_reaches_the_cap_line_and_stands_on_the_baseline() {
    // `Ц`, `Щ` and `Д` used to be a row shorter than every other
    // capital, because their tails were folded up into the cap
    // height instead of hanging below it -- so a word with one in it
    // had a letter that looked slightly shrunk.
    for c in ORDER.chars().filter(|c| c.is_alphabetic() && c.is_uppercase()) {
        let rows = glyph(c);
        assert_ne!(rows[ABOVE], 0, "{c:?} does not reach the top of the line");
        assert_ne!(rows[BASELINE], 0, "{c:?} does not stand on the baseline");
    }
}

#[test]
fn every_small_letter_stands_on_the_baseline() {
    // `ż` used to end a row early, so `żółty` had one letter
    // floating a pixel above the other four.
    for c in ORDER.chars().filter(|c| c.is_alphabetic() && c.is_lowercase()) {
        assert_ne!(glyph(c)[BASELINE], 0, "{c:?} floats above the line the rest of the word stands on");
    }
}

#[test]
fn a_mark_over_a_letter_leaves_the_letter_alone() {
    // **The rule the Cyrillic already followed and the Polish did
    // not.** `й` is `и` with a breve in the rows an x-height letter
    // leaves empty, and `ё` is `е` with a diaeresis. But `ć ń ó ś ź`
    // were each once their own, shorter drawing of the letter
    // underneath -- `ś` had lost the row that makes an `s` an `s` --
    // so Polish text mixed two sizes of the same alphabet.
    for (accented, base, from) in [
        ('й', 'и', X_TOP),
        ('ё', 'е', X_TOP),
        ('ć', 'c', X_TOP),
        ('ń', 'n', X_TOP),
        ('ó', 'o', X_TOP),
        ('ś', 's', X_TOP),
        ('ź', 'z', X_TOP),
        ('ż', 'z', X_TOP),
        ('Й', 'И', ABOVE),
        ('Ё', 'Е', ABOVE),
        ('Ć', 'C', ABOVE),
        ('Ń', 'N', ABOVE),
        ('Ó', 'O', ABOVE),
        ('Ś', 'S', ABOVE),
        ('Ź', 'Z', ABOVE),
        ('Ż', 'Z', ABOVE),
    ] {
        assert_eq!(glyph(accented)[from..], glyph(base)[from..], "{accented:?} is not {base:?} with a mark above it");
        assert!(glyph(accented)[..from].iter().any(|r| *r != 0), "{accented:?} has lost its mark");
    }
}

#[test]
fn a_mark_under_a_letter_leaves_the_letter_alone() {
    // The same rule downwards. `Ą` broke it in the worst way
    // available: it was not an `A` with an ogonek at all, it was the
    // Cyrillic `А`, which was a column narrower -- so a Polish word
    // held two different letter As.
    for (accented, base) in [('Ą', 'A'), ('ą', 'a'), ('Ę', 'E'), ('ę', 'e')] {
        assert_eq!(
            glyph(accented)[..=BASELINE],
            glyph(base)[..=BASELINE],
            "{accented:?} is not {base:?} with an ogonek under it"
        );
        assert!(glyph(accented)[BASELINE + 1..].iter().any(|r| *r != 0), "{accented:?} has lost its ogonek");
    }
}

#[test]
fn a_cyrillic_letter_that_is_a_latin_letter_is_that_letter() {
    // `ОКНО` set beside `OKNO` must not be two typefaces.
    for (cyrillic, latin) in [('А', 'A'), ('В', 'B'), ('Е', 'E'), ('К', 'K'), ('М', 'M'), ('Н', 'H'), ('О', 'O'), ('Р', 'P'), ('С', 'C'), ('Т', 'T'), ('Х', 'X'), ('а', 'a'), ('е', 'e'), ('о', 'o'), ('р', 'p'), ('с', 'c'), ('у', 'y'), ('х', 'x')] {
        assert_eq!(glyph(cyrillic), glyph(latin), "{cyrillic:?} is drawn apart from {latin:?}");
    }
}

#[test]
fn a_stroked_letter_still_contains_the_letter_it_strikes_through() {
    // `Ł` is an `L` with a bar across it and `ł` is an `l`. Drawn
    // separately they drifted: `ł`'s stem stood a column to the left
    // of `l`'s, so a word with both in it had two different stems.
    for (stroked, base) in [('Ł', 'L'), ('ł', 'l')] {
        let (stroked_rows, base_rows) = (glyph(stroked), glyph(base));
        for (row, (a, b)) in stroked_rows.iter().zip(base_rows.iter()).enumerate() {
            assert_eq!(a & b, *b, "{stroked:?} has lost row {row} of {base:?}");
        }
        assert_ne!(stroked_rows, base_rows, "{stroked:?} has no stroke");
    }
}

#[test]
fn a_space_is_blank_and_a_letter_is_not() {
    assert!(glyph(' ').iter().all(|r| *r == 0));
    assert!(glyph('A').iter().any(|r| *r != 0));
}

#[test]
fn an_unmapped_character_shows_a_box_rather_than_nothing() {
    assert_eq!(glyph(SNOWMAN), MISSING);
    assert!(glyph(SNOWMAN).iter().any(|r| *r != 0), "must be visible");
    // ...the size of a capital, inside the advance.
    assert!(lit(&MISSING, ABOVE, 0) && lit(&MISSING, BASELINE, 8) && !lit(&MISSING, ABOVE, GLYPH_WIDTH - 1));
}

#[test]
fn width_is_a_fixed_grid() {
    assert_eq!(text_width(""), 0);
    assert_eq!(text_width("A"), GLYPH_WIDTH);
    assert_eq!(text_width("AB"), GLYPH_WIDTH * 2);
}

#[test]
fn the_font_in_the_binary_is_a_sheet_of_the_right_shape() {
    // The picture is the font now, so a build whose picture will not
    // decode is a build with no letters in it -- and the fallback
    // for that is deliberately a screen full of boxes, which nobody
    // would want to discover from a player's screenshot.
    let sheet = decode_sheet(EMBEDDED_SHEET).expect("the shipped font sheet decodes");
    assert_eq!(sheet.len(), ORDER.chars().count());
}

fn png(image: &image::RgbaImage) -> Vec<u8> {
    let mut bytes = std::io::Cursor::new(Vec::new());
    image.write_to(&mut bytes, image::ImageFormat::Png).expect("the fixture encodes");
    bytes.into_inner()
}

#[test]
fn a_replacement_sheet_of_the_wrong_shape_is_refused() {
    // A pack that ships half a font must not silently become a game
    // whose Polish is missing: the loader keeps the font it has and
    // says why.
    let mut small = image::RgbaImage::new((SHEET_COLUMNS * CELL) as u32, (CELL * 2) as u32);
    small.put_pixel(0, 0, image::Rgba([255, 255, 255, 255]));
    assert!(decode_sheet(&png(&small)).is_err(), "too few rows of cells");
    assert!(decode_sheet(b"not a picture at all").is_err());
    // ...and so is a pack still carrying the six-by-nine sheet: read
    // as sixteen-pixel cells it would be every letter off the middle
    // of six others.
    let rows = ORDER.chars().count().div_ceil(SHEET_COLUMNS);
    let old = image::RgbaImage::new((SHEET_COLUMNS * 6) as u32, (rows * 9) as u32);
    assert!(decode_sheet(&png(&old)).is_err(), "the old cell was taken for this one");
}

#[test]
fn ink_is_alpha_and_not_colour() {
    // A pack may draw its font in any colour that is easy to see in
    // an editor; the game tints the text itself. Reading brightness
    // instead would turn a black-on-transparent sheet into a font
    // with no letters in it.
    let mut sheet = image::RgbaImage::new(
        (SHEET_COLUMNS * CELL) as u32,
        (ORDER.chars().count().div_ceil(SHEET_COLUMNS) * CELL) as u32,
    );
    sheet.put_pixel(0, 0, image::Rgba([0, 0, 0, 255]));
    let decoded = decode_sheet(&png(&sheet)).expect("the fixture is the right shape");
    assert!(lit(&decoded[0], 0, 0), "black ink is still ink");
}

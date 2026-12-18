//! What the composer does whatever book it is given. What a *game's*
//! music sounds like -- no beat, no squeal, no note leaned on -- is a
//! property of its book as much as of this file, and is tested beside the
//! book, in the game.

use super::*;

/// A book for the engine's own tests, and nobody's music: one plain phrase
/// of each colour and two moods. Shared with the mixer's and the ring's
/// tests, which need a composer running and do not care what it plays.
pub(crate) static TEST_BOOK: MotifBook = MotifBook {
    motifs: &[
        Motif { notes: &[(0, 2), (2, 2), (4, 2)], colour: Colour::Settled },
        Motif { notes: &[(0, 1), (2, 1), (4, 3)], colour: Colour::Rising },
        Motif { notes: &[(4, 2), (2, 1), (0, 3)], colour: Colour::Falling },
        Motif { notes: &[(0, 2), (1, 4)], colour: Colour::Open },
        Motif { notes: &[(2, 3), (REST, 2), (0, 3)], colour: Colour::Sparse },
        Motif { notes: &[(0, 1), (1, 1), (0, 1), (2, 2)], colour: Colour::Restless },
    ],
    moods: &[
        Recipe {
            root: 200.0,
            scale: MAJOR,
            progression: &[0, 2, 4, 1],
            note_gap: (5.0, 10.0),
            drone_gap: (10.0, 20.0),
            centre_gap: (20.0, 40.0),
            colours: &[Colour::Settled, Colour::Rising, Colour::Open],
            melody: 0.5,
            bass: 0.5,
            pad: 1.0,
            reverb: 0.3,
        },
        Recipe {
            root: 150.0,
            scale: MINOR,
            progression: &[0, 3, 0, 4],
            note_gap: (6.0, 12.0),
            drone_gap: (12.0, 24.0),
            centre_gap: (30.0, 60.0),
            colours: &[Colour::Sparse, Colour::Falling, Colour::Restless],
            melody: 0.4,
            bass: 0.6,
            pad: 0.9,
            reverb: 0.4,
        },
    ],
};

/// Degrees are written relative to a chord root and routinely go
/// negative. Rust's `%` would put those below the tonic *and* in the
/// wrong octave.
#[test]
fn negative_degrees_land_an_octave_down() {
    let composer = Composer::new(&TEST_BOOK, 22_050.0, 1);
    let recipe = &TEST_BOOK.moods[0];
    let tonic = composer.degree_hz(recipe, 0, 2);
    let octave_up = composer.degree_hz(recipe, recipe.scale.len() as i32, 2);
    assert!((octave_up / tonic - 2.0).abs() < 0.001);
    let octave_down = composer.degree_hz(recipe, -(recipe.scale.len() as i32), 2);
    assert!((tonic / octave_down - 2.0).abs() < 0.001);
}

/// ...and the fold that keeps the sung line in its register moves notes
/// by octaves, so what comes out is still the note that was asked for.
#[test]
fn folding_a_note_into_the_register_keeps_its_pitch_class() {
    for hz in [55.0f32, 130.81, 261.63, 1046.5, 2637.0, 4186.0] {
        let folded = fold_into_register(hz);
        assert!((LEAD_FLOOR..=LEAD_CEILING).contains(&folded));
        let octaves = (folded / hz).log2();
        assert!(
            (octaves - octaves.round()).abs() < 1e-4,
            "{hz} became {folded}, which is {octaves} octaves"
        );
    }
    // A frequency that could not be a note at all must not spin the
    // loop for ever.
    assert_eq!(fold_into_register(0.0), LEAD_FLOOR);
    assert_eq!(fold_into_register(f32::NAN), LEAD_FLOOR);
}

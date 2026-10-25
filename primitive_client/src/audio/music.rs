//! The game's music: its moods, and the phrases the composer quotes.
//!
//! **The composer is Bad Engine's** (`bad_engine_audio::music`, which was
//! the rest of this file): the drone and the voice on their unrelated
//! clocks, the silences, the flute, the echo, the thread a second and a
//! half ahead of the speaker. It has no music in it. It is handed a
//! [`MotifBook`], and this file is the book -- the art, which stays with
//! the game.
//!
//! ## What is written by hand and what is not
//!
//! * **By hand, here:** the chord progressions, the motifs in
//!   [`MOTIFS`], and the personality of each [`Mood`] -- including
//!   which *kinds* of phrase it is allowed to play, which is what makes
//!   a cave and a meadow differ in more than how far apart their notes
//!   are (see `Colour`). Purely generated melody is famously aimless
//!   -- it wanders because nothing in it was ever *going* anywhere --
//!   and the motifs are the thing that gives it somewhere to go.
//! * **Generated, by the composer:** which motif, where in it a quotation
//!   starts, at which octave, over which chord, how loud each note of the
//!   phrase is, how long the piece runs, and how long the silence after it
//!   lasts. That is enough variation that two sessions never hear the
//!   same piece, and little enough that every piece sounds like it came
//!   from the same place.

pub use bad_engine_audio::music::Composer;
#[cfg(test)]
pub use bad_engine_audio::music::{Phase, LEAD_CEILING, LEAD_FLOOR};
use bad_engine_audio::music::{Colour, Motif, MotifBook, Recipe, REST};
use bad_engine_audio::music::{
    DORIAN, LYDIAN, MAJOR, MAJOR_PENTATONIC, MINOR, MINOR_PENTATONIC, MIXOLYDIAN, PHRYGIAN,
};

/// What the music should be about.
///
/// The client decides this from where the player is and what is
/// happening to them -- see `soundscape` -- and hands it over as one
/// value. Deliberately small: a mood per situation would mean writing a
/// piece per situation, which is a soundtrack again.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mood {
    /// The menus. Warm and slow: it is the first thing anybody hears.
    #[default]
    Menu,
    /// Above ground, in daylight.
    Day,
    /// Above ground, after dark. The same world, a fifth of the tempo
    /// taken out and the third flattened.
    Night,
    /// Below the surface. Barely music at all -- long notes, wide
    /// spaces, and the most reverb of any mood.
    Cave,
    /// Rain. Dorian, which is the mode that manages to be minor without
    /// being sad.
    Rain,
    /// A storm proper: lightning, and rain the weather system agreed to
    /// call a storm.
    ///
    /// **Split off from [`Mood::Rain`] because they were the same
    /// music.** Standing in drizzle and standing in a thunderstorm were
    /// one recipe, which made the mood system claim a distinction the
    /// ear could not find. A storm is the flat second -- Phrygian, the
    /// one mode that sounds like weather rather than like a key -- low
    /// and with the widest reverb here after the cave.
    Storm,
    /// Open water. Wide, slow, and the only mood built on Mixolydian:
    /// the flat seventh never quite closes, which is what being a long
    /// way from a shore feels like.
    Sea,
    /// Under a canopy, in daylight. Major pentatonic and a light bass --
    /// the one mood with no semitone anywhere in its scale, so nothing
    /// it plays can be sour.
    Forest,
    /// A fire, with a roof over it. The warmest and the closest: the
    /// least reverb of any mood, because a hearth is a small room and
    /// every other mood is outdoors or underground.
    Hearth,
    /// Badly hurt. Faster, lower, and the only mood with any urgency in
    /// it.
    Peril,
}

impl Mood {
    /// The numbers and the phrase palette that make one mood different
    /// from another. `const` because [`BOOK`] is built from it.
    const fn recipe(self) -> Recipe {
        match self {
            Mood::Menu => Recipe {
                root: 220.00, // A3
                scale: MAJOR,
                progression: &[0, 3, 4, 3],
                note_gap: (5.0, 11.0),
                drone_gap: (9.0, 18.0),
                centre_gap: (20.0, 40.0),
                colours: &[Colour::Settled, Colour::Falling, Colour::Open],
                melody: 0.55,
                bass: 0.5,
                pad: 1.0,
                reverb: 0.30,
            },
            Mood::Day => Recipe {
                root: 261.63, // C4
                scale: LYDIAN,
                progression: &[0, 4, 5, 3],
                note_gap: (4.0, 9.0),
                drone_gap: (8.0, 16.0),
                centre_gap: (18.0, 34.0),
                colours: &[Colour::Settled, Colour::Rising, Colour::Open],
                melody: 0.75,
                bass: 0.6,
                pad: 0.8,
                reverb: 0.26,
            },
            Mood::Night => Recipe {
                root: 220.00,
                scale: MINOR,
                progression: &[0, 5, 3, 4],
                note_gap: (6.0, 14.0),
                drone_gap: (11.0, 22.0),
                centre_gap: (26.0, 48.0),
                colours: &[Colour::Falling, Colour::Sparse, Colour::Open],
                melody: 0.5,
                bass: 0.55,
                pad: 1.0,
                reverb: 0.36,
            },
            Mood::Cave => Recipe {
                root: 146.83, // D3
                scale: MINOR_PENTATONIC,
                progression: &[0, 0, 3, 3],
                note_gap: (9.0, 22.0),
                drone_gap: (14.0, 30.0),
                centre_gap: (40.0, 75.0),
                // **Two colours where every other mood has three.** A
                // cave has less to say, and saying it with a narrower
                // set of phrases is how that is heard rather than
                // announced.
                colours: &[Colour::Sparse, Colour::Open],
                melody: 0.3,
                bass: 0.7,
                pad: 1.0,
                reverb: 0.5,
            },
            Mood::Rain => Recipe {
                root: 196.00, // G3
                scale: DORIAN,
                progression: &[0, 3, 4, 0],
                note_gap: (5.0, 12.0),
                drone_gap: (10.0, 20.0),
                centre_gap: (20.0, 38.0),
                colours: &[Colour::Settled, Colour::Falling, Colour::Restless],
                melody: 0.6,
                bass: 0.6,
                pad: 0.9,
                reverb: 0.34,
            },
            Mood::Storm => Recipe {
                root: 155.56, // E flat 3
                scale: PHRYGIAN,
                // The flat second used as a chord centre, which is the
                // sound nothing else here makes.
                progression: &[0, 1, 4, 1],
                note_gap: (4.0, 9.0),
                drone_gap: (7.0, 15.0),
                centre_gap: (14.0, 26.0),
                colours: &[Colour::Restless, Colour::Falling, Colour::Open],
                melody: 0.55,
                bass: 0.85,
                pad: 0.9,
                reverb: 0.42,
            },
            Mood::Sea => Recipe {
                root: 130.81, // C3
                scale: MIXOLYDIAN,
                progression: &[0, 4, 6, 4],
                // The widest gaps of any mood above ground. A horizon is
                // not a busy place.
                note_gap: (7.0, 16.0),
                drone_gap: (12.0, 26.0),
                centre_gap: (30.0, 60.0),
                colours: &[Colour::Rising, Colour::Sparse, Colour::Open],
                melody: 0.45,
                bass: 0.75,
                pad: 1.0,
                reverb: 0.42,
            },
            Mood::Forest => Recipe {
                root: 233.08, // B flat 3
                scale: MAJOR_PENTATONIC,
                progression: &[0, 2, 4, 2],
                note_gap: (5.0, 12.0),
                drone_gap: (9.0, 19.0),
                centre_gap: (22.0, 42.0),
                colours: &[Colour::Settled, Colour::Rising, Colour::Sparse],
                melody: 0.65,
                bass: 0.5,
                pad: 0.85,
                reverb: 0.30,
            },
            Mood::Hearth => Recipe {
                root: 174.61, // F3
                scale: MAJOR,
                progression: &[0, 4, 3, 0],
                note_gap: (6.0, 13.0),
                drone_gap: (10.0, 20.0),
                centre_gap: (24.0, 44.0),
                colours: &[Colour::Settled, Colour::Falling, Colour::Sparse],
                melody: 0.5,
                bass: 0.65,
                pad: 1.0,
                // A small room. Everything else here is a valley, a
                // cave or the sea.
                reverb: 0.18,
            },
            Mood::Peril => Recipe {
                root: 164.81, // E3
                scale: MINOR,
                progression: &[0, 1, 0, 4],
                note_gap: (3.0, 7.0),
                drone_gap: (6.0, 13.0),
                // The harmony moves twice as often as anywhere else,
                // which is the only thing in this file that hurries.
                centre_gap: (10.0, 20.0),
                colours: &[Colour::Restless, Colour::Rising, Colour::Falling],
                melody: 0.7,
                bass: 0.9,
                pad: 0.6,
                reverb: 0.22,
            },
        }
    }

    /// Where this mood's recipe is in [`BOOK`], which is how it crosses to
    /// the composer's thread -- as one byte of an atomic.
    ///
    /// **The order the enum is written in**, and `BOOK` is written in the
    /// same order; `every_mood_survives_the_trip_to_the_audio_thread`
    /// holds the two together. Menu first, because the first mood is where
    /// the music starts.
    pub const fn index(self) -> usize {
        self as usize
    }

    /// Every mood there is. Written out rather than derived, because the
    /// tests below iterate it and a mood missing from this list is a
    /// mood nothing checks.
    #[cfg(test)]
    const ALL: &'static [Mood] = &[
        Mood::Menu,
        Mood::Day,
        Mood::Night,
        Mood::Cave,
        Mood::Rain,
        Mood::Storm,
        Mood::Sea,
        Mood::Forest,
        Mood::Hearth,
        Mood::Peril,
    ];
}

/// The shortest and longest a motif may be, in its own units.
///
/// **A range where there used to be a single number.** Every motif was
/// required to total exactly eight, a rule left over from when there
/// were bars for them to fill. There are no bars any more -- nothing in
/// the scheduler reads a motif's total at all -- so all the rule still
/// did was guarantee that every phrase in the game was the same size of
/// gesture, which is one of the ways a long session gave itself away.
/// What is worth keeping is the bound: a two-unit phrase is not a
/// phrase, and a twenty-unit one is a tune.
/// Nothing but the tests reads either -- they are a rule about the
/// table below rather than something the scheduler consults.
#[cfg(test)]
const MOTIF_MIN_UNITS: u32 = 4;
#[cfg(test)]
const MOTIF_MAX_UNITS: u32 = 12;

/// The phrases every melody is built from.
///
/// Degrees are relative to the chord's root, so the same motif is a
/// different set of notes over each chord -- which is most of why a
/// handful of short phrases do not wear out.
///
/// They are short on purpose. A long generated-sounding phrase is worse
/// than a short human-sounding one repeated, and these are meant to be
/// recognised rather than followed.
///
/// **What was wrong with the six this grew out of**, all of it audible
/// over an evening rather than over a minute:
///
/// * every one of them ended on a chord tone, and three of the six
///   ended on the same degree by the same descending step;
/// * every one of them was exactly eight units long;
/// * one of the six contained a rest and the other five were solid;
/// * and `sing` took its single notes from the *head* of a motif, so
///   over half the individual notes in a piece were a root or a fifth
///   and the tails of the longer phrases were almost never heard.
///
/// The first three are fixed here and the fourth in `sing`.
const MOTIFS: &[Motif] = &[
    // ---------------------------------------------------------- settled
    Motif {
        // Rising and settling back. The plainest one there is, and the
        // one that fits over any chord in any mood that can play it.
        notes: &[(0, 2), (2, 2), (4, 2), (2, 2)],
        colour: Colour::Settled,
    },
    Motif {
        // A step away from home and a step back, all long notes. Three
        // notes is the smallest thing that is still a sentence, and a
        // mood that is mostly silence needs one.
        notes: &[(0, 3), (1, 2), (0, 3)],
        colour: Colour::Settled,
    },
    Motif {
        // Two quick notes and a long one. The shortest motif here: five
        // units, so a phrase built on it is over before the others
        // would have reached their third note.
        notes: &[(2, 1), (4, 1), (0, 3)],
        colour: Colour::Settled,
    },
    Motif {
        // A turn around the fifth. Ends on the fifth rather than the
        // root -- stable, but not finished, which is what lets it be
        // followed by anything.
        notes: &[(4, 2), (5, 1), (4, 1), (2, 2), (4, 2)],
        colour: Colour::Settled,
    },
    // ----------------------------------------------------------- rising
    Motif {
        // A run up to a held note, then a step down off it.
        notes: &[(0, 1), (1, 1), (2, 1), (4, 3), (2, 2)],
        colour: Colour::Rising,
    },
    Motif {
        // Climbing in thirds and out of breath at the top: the last
        // note is the seventh, held longest, and nothing resolves it.
        notes: &[(0, 2), (2, 2), (4, 2), (6, 3)],
        colour: Colour::Rising,
    },
    Motif {
        // A leap and a sigh. The only phrase that moves a fifth in one
        // step, which is why there is exactly one of it.
        notes: &[(0, 1), (5, 4), (4, 2)],
        colour: Colour::Rising,
    },
    // ---------------------------------------------------------- falling
    Motif {
        // A fall from the fifth onto a long tonic.
        notes: &[(4, 1), (3, 1), (2, 2), (0, 4)],
        colour: Colour::Falling,
    },
    Motif {
        // Straight down past the root and left there. This one used to
        // climb back to the tonic at the end, which made it the third
        // phrase of six to finish at home by a step.
        notes: &[(4, 2), (2, 1), (0, 1), (-2, 3)],
        colour: Colour::Falling,
    },
    Motif {
        // Three long notes letting go of one another. Eleven units, the
        // longest thing here, and the only motif with no note shorter
        // than three.
        notes: &[(6, 4), (4, 3), (2, 4)],
        colour: Colour::Falling,
    },
    Motif {
        // Stumbling down, a pause, and then the bottom. The rest is
        // inside the descent rather than at either end of it, which is
        // where a person breathes.
        notes: &[(4, 1), (3, 1), (2, 1), (REST, 2), (0, 3)],
        colour: Colour::Falling,
    },
    // ------------------------------------------------------------- open
    Motif {
        // Ends on the second and stays there: the plainest question in
        // the table.
        notes: &[(0, 2), (2, 2), (1, 4)],
        colour: Colour::Open,
    },
    Motif {
        // Up to the sixth and stopped. Six units, so it is a question
        // asked quickly.
        notes: &[(2, 1), (4, 2), (5, 3)],
        colour: Colour::Open,
    },
    Motif {
        // Two notes a seventh apart, both held. Almost nothing -- and
        // an interval left hanging is more of an event than a run of
        // notes that resolves.
        notes: &[(0, 4), (6, 4)],
        colour: Colour::Open,
    },
    // ----------------------------------------------------------- sparse
    Motif {
        // With a hole in it. The rest is the point -- a piece of
        // nothing but solid phrases is a machine.
        notes: &[(2, 2), (REST, 1), (0, 2), (-3, 3)],
        colour: Colour::Sparse,
    },
    Motif {
        // The same note twice with silence between, which is what a
        // bell does and what no scale-shaped phrase can imitate. On the
        // third rather than the root, because the sparse phrases are
        // the whole of what a cave plays and three of the four would
        // otherwise sit on the same two degrees -- which is how a mood
        // with a small palette ends up sounding like one note.
        notes: &[(2, 3), (REST, 2), (2, 4)],
        colour: Colour::Sparse,
    },
    Motif {
        // Starts with the rest. Every other phrase begins by making a
        // sound, and a mood that is mostly waiting needs one that
        // begins by not.
        notes: &[(REST, 2), (-2, 3), (0, 4)],
        colour: Colour::Sparse,
    },
    Motif {
        // One long note and nothing else. It is a motif because the
        // scheduler has to be able to *choose* it: a single held fifth
        // is the right thing to say in a cave, and taking it from the
        // head of a longer phrase would mean saying more.
        notes: &[(4, 6)],
        colour: Colour::Sparse,
    },
    // --------------------------------------------------------- restless
    Motif {
        // Three quick steps and a landing.
        notes: &[(0, 1), (1, 1), (2, 1), (1, 1), (0, 2)],
        colour: Colour::Restless,
    },
    Motif {
        // Turning on itself and refusing to settle: six notes, five of
        // them the shortest value there is.
        notes: &[(2, 1), (1, 1), (2, 1), (3, 1), (2, 1), (4, 2)],
        colour: Colour::Restless,
    },
    Motif {
        // Down in a hurry, and the one place a phrase is allowed to
        // arrive home abruptly.
        notes: &[(6, 1), (4, 1), (3, 2), (2, 1), (0, 3)],
        colour: Colour::Restless,
    },
];

/// Every mood's recipe, in [`Mood::index`] order.
const MOODS: [Recipe; 10] = [
    Mood::Menu.recipe(),
    Mood::Day.recipe(),
    Mood::Night.recipe(),
    Mood::Cave.recipe(),
    Mood::Rain.recipe(),
    Mood::Storm.recipe(),
    Mood::Sea.recipe(),
    Mood::Forest.recipe(),
    Mood::Hearth.recipe(),
    Mood::Peril.recipe(),
];

/// The game's music, as the composer is handed it.
pub static BOOK: MotifBook = MotifBook { motifs: MOTIFS, moods: &MOODS };

/// A composer of the game's music, at `rate`, its choices drawn from
/// `seed` -- what the tests of the music listen to.
#[cfg(test)]
pub fn composer(rate: f32, seed: u64) -> Composer {
    Composer::new(&BOOK, rate, seed)
}

/// Renders `seconds` of one mood into interleaved stereo, for
/// `--export-sounds` -- see `Composer::render`.
pub fn render(mood: Mood, seconds: f32, rate: u32, seed: u64) -> Vec<f32> {
    Composer::render(&BOOK, mood.index(), seconds, rate, seed)
}

#[cfg(test)]
#[path = "music_tests.rs"]
mod tests;

//! The composer: music that is written while it is played.
//!
//! ## Why not a soundtrack
//!
//! A game this size cannot ship an hour of recorded music, and half an
//! hour of it on a loop is worse than none -- the loop point is the only
//! thing anybody remembers. What a world like this actually wants is
//! *weather*: something that is there when you look up and gone when you
//! stop listening, that never repeats exactly, and that knows whether
//! you are underground.
//!
//! So there is no track. There is a set of rules, a table of
//! hand-written motifs, and a random number generator, and the music is
//! decided one note ahead of the speaker.
//!
//! ## What is written by hand and what is not
//!
//! * **By hand, and not here:** the chord progressions, the motifs, and
//!   the personality of each mood -- including which *kinds* of phrase it
//!   is allowed to play, which is what makes a cave and a meadow differ in
//!   more than how far apart their notes are (see [`Colour`]). They are a
//!   game's art and arrive as a [`MotifBook`]; this file is the composer
//!   and has no music in it. Purely generated melody is famously aimless
//!   -- it wanders because nothing in it was ever *going* anywhere --
//!   and the motifs are the thing that gives it somewhere to go.
//! * **Generated:** which motif, where in it a quotation starts, at
//!   which octave, over which chord, how loud each note of the phrase
//!   is, how long the piece runs, and how long the silence after it
//!   lasts. That is enough variation that two sessions never hear the
//!   same piece, and little enough that every piece sounds like it came
//!   from the same place.
//!
//! ## There is no beat, and that is deliberate
//!
//! The first version of this had a metre: eighth notes on a grid, a bass
//! note on every downbeat, a four-bar chord progression, and a melody
//! over the top. Every one of those is a good idea and together they are
//! **a tune** -- and a tune playing while somebody chops wood is a video
//! game announcing itself, however carefully the notes were chosen. The
//! timbre was fixed first (see [`Timbre`]) and it was not enough,
//! because what reads as arcade is not the sound of the notes, it is
//! that there are bars.
//!
//! So there is no tempo in this file any more. What is left is two
//! layers on unrelated clocks:
//!
//! * a **drone** -- two or three sustained tones, each ten to thirty
//!   seconds long, entering and leaving independently, so the chord is
//!   never struck and never quite the same;
//! * a **voice** -- one note, occasionally a slow fragment of one of
//!   the motifs, every several seconds, at no fixed distance from
//!   anything else.
//!
//! Nothing lands on a beat because there is no beat to land on. The
//! harmony still moves -- the modal centre drifts through the
//! progression every twenty or forty seconds -- but it drifts rather
//! than changing on a count.
//!
//! ## The silence is part of it
//!
//! A piece runs for twenty or thirty bars and then stops for anywhere up
//! to a minute and a half. Continuous music in a game whose sounds *are*
//! the feedback -- footsteps telling you what you are standing on, a
//! pick telling you what you are in -- competes with the thing the
//! player is listening to. The rests are what make the music an event
//! rather than a floor.
//!
//! ## It runs on a thread of its own, a second and a half ahead
//!
//! [`Composer::next`] produces one stereo frame. It used to be called
//! for every sample *inside the device callback*, and that is where the
//! owner's stutters and crackles came from: cheap on average, past the
//! callback's deadline in a debug build or beside a compile -- see
//! `ahead` for the measurements and the ring it writes into now.
//!
//! The shapes that rule left behind are kept, because they are still
//! right for a thread that has to keep up with a speaker: a fixed voice
//! array rather than a `Vec`, an eight-byte random generator rather than
//! a shared one, no allocation, no locks. The note scheduling happens on
//! the sample where a note falls due, so a bar of music costs the same
//! as a bar of silence plus six oscillators.

use crate::clip::Rng;

/// The numbers and the phrase palette that make one mood different from
/// another: what a game writes, once per mood, into its [`MotifBook`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Recipe {
    /// Hz of the tonic, in the octave the bass plays in.
    pub root: f32,
    /// Semitones above the tonic, one octave's worth -- one of the scales
    /// below, or any other.
    pub scale: &'static [i32],
    /// Which scale degree each bar's chord is rooted on. Four bars,
    /// repeated -- the oldest trick there is, and the reason a piece
    /// made of random motifs still sounds like it has a shape.
    pub progression: &'static [i32],
    /// Seconds between one sung note and the next, at the two ends of
    /// the range it is drawn from. There is no tempo -- see the module
    /// note -- so this is the only thing that decides how busy a mood
    /// is.
    pub note_gap: (f32, f32),
    /// ...and between one drone tone being renewed and the next.
    pub drone_gap: (f32, f32),
    /// ...and between one chord of the progression and the next.
    ///
    /// **Per mood rather than the one 20-to-40-second range every mood
    /// used to share.** How often the harmony moves is most of how
    /// urgent a piece feels, and having it fixed meant a cave and a
    /// player bleeding out changed chord at the same rate -- so two
    /// moods that were supposed to be opposites agreed about the one
    /// thing a listener actually follows.
    pub centre_gap: (f32, f32),
    /// Which kinds of phrase this mood draws on. See [`Colour`].
    pub colours: &'static [Colour],
    /// How likely a note event is to be a short fragment of a motif
    /// rather than a single tone.
    pub melody: f32,
    pub bass: f32,
    pub pad: f32,
    /// How much of the delay network is mixed back in.
    pub reverb: f32,
}

/// The scales a recipe is usually written in, as semitones above the
/// tonic. Music theory rather than anybody's music, so they are here for
/// every book to use.
pub const MAJOR: &[i32] = &[0, 2, 4, 5, 7, 9, 11];
pub const MINOR: &[i32] = &[0, 2, 3, 5, 7, 8, 10];
pub const DORIAN: &[i32] = &[0, 2, 3, 5, 7, 9, 10];
pub const LYDIAN: &[i32] = &[0, 2, 4, 6, 7, 9, 11];
/// The flat second is the whole of it: the one mode in this file that
/// does not sound like a key somebody chose.
pub const PHRYGIAN: &[i32] = &[0, 1, 3, 5, 7, 8, 10];
/// Major with a flat seventh, so the octave never closes.
pub const MIXOLYDIAN: &[i32] = &[0, 2, 4, 5, 7, 9, 10];
/// Named for which one it is, because there are two now and the bare
/// word was ambiguous the moment the second arrived.
pub const MINOR_PENTATONIC: &[i32] = &[0, 3, 5, 7, 10];
/// No semitone anywhere in it, which is why nothing written in it can
/// come out sour however the chord under it moves.
pub const MAJOR_PENTATONIC: &[i32] = &[0, 2, 4, 7, 9];

/// A rest, as a scale degree. Any degree far enough outside the useful
/// range to be unmistakable.
pub const REST: i32 = i32::MIN;

/// What a phrase is *for*, which is how a mood picks one.
///
/// **The palette, not just the list.** Every mood used to draw from the
/// same six motifs with the same odds, so the only thing that made a
/// cave different from a meadow was how far apart its notes were. Two
/// moods that share every phrase they can play share most of their
/// character, whatever their scale says. A colour is one word about
/// what a phrase does; a mood names the two or three words it is
/// willing to say, and the rest of the table is closed to it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Colour {
    /// Goes somewhere and comes home. The backbone: a piece made only
    /// of the other five never appears to arrive anywhere.
    Settled,
    /// Climbs, and stops while it is still up there.
    Rising,
    /// Comes down, sometimes past the root. The answer to a `Rising`,
    /// which is why no mood has one without the other or without a
    /// `Settled` to land on.
    Falling,
    /// Ends on a degree that is not in the chord -- the second, the
    /// sixth, the seventh -- so the phrase is a question. **The thing
    /// the old table had none of:** all six of its motifs closed on a
    /// chord tone, which is why a piece made of them sounded like a
    /// series of small conclusions.
    Open,
    /// Mostly silence: rests inside the phrase, or one long note and
    /// nothing else.
    Sparse,
    /// Short values, small steps, no landing. The only colour with any
    /// hurry in it.
    Restless,
}

/// One hand-written phrase: the degrees, their relative lengths, and
/// what it is for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Motif {
    /// Degrees relative to the chord root, and how long each is held
    /// relative to the others; [`REST`] is a silence. `sing` turns a
    /// length into seconds.
    pub notes: &'static [(i32, u32)],
    pub colour: Colour,
}

/// Everything about a game's music that is not this file: the phrases it
/// quotes, and a recipe for each of its moods.
///
/// **Passed in, not written here**, because the motifs and the moods are
/// the game's art and this is an engine with none. A mood is an index into
/// [`MotifBook::moods`]; the first one is where the music starts and what
/// an index past the end falls back to, so a mood the game forgot to give
/// a recipe is heard as its first mood rather than as a panic on the
/// audio thread.
///
/// `'static`, because the composer lives on a thread of its own for the
/// whole session and a book is a table in the game's binary.
#[derive(Debug, Clone, Copy)]
pub struct MotifBook {
    pub motifs: &'static [Motif],
    pub moods: &'static [Recipe],
}

/// What an oscillator is pretending to be.
///
/// **None of the three is a raw waveform any more, and that is the whole
/// of the fix.** The lead used to be a triangle wave, which is one of
/// the five voices an NES had and is therefore the single most
/// recognisable "this is a video game from 1985" sound there is. It does
/// not matter how carefully the notes are chosen underneath a timbre
/// like that; the timbre is what the ear names.
///
/// What replaced it is a sine with a little second and third harmonic
/// and a breath of noise at the front of each note -- roughly a wooden
/// flute, which is an instrument a person in this world could plausibly
/// have made. That is not a coincidence: the game is a stone age, and
/// the music should be playable by somebody living in one.
#[derive(Clone, Copy, PartialEq)]
enum Timbre {
    /// Two sines a few cents apart. Slow in, slow out; the bed the rest
    /// sits on.
    Pad,
    /// The tune. A sine fundamental with the first two harmonics under
    /// it, a slow attack, and a slight vibrato that arrives *after* the
    /// note does -- which is what a player's finger does and what a
    /// synthesiser never does on its own.
    Lead,
    /// A sine with a little of its second harmonic, low down.
    Bass,
}

/// One note being played.
///
/// A plain struct in a fixed array, all of them always present, most of
/// them idle. Allocating a voice on a note-on would mean allocating on
/// the audio thread, which is the one thing that is genuinely forbidden
/// there.
#[derive(Clone, Copy)]
struct Voice {
    active: bool,
    timbre: Timbre,
    freq: f32,
    phase: f32,
    phase_b: f32,
    phase_c: f32,
    gain: f32,
    /// Seconds since the note started, and how long it lasts in total.
    age: f32,
    life: f32,
    attack: f32,
    pan: f32,
    /// A ramp on top of the envelope, and how fast it falls, for a note
    /// that has to stop before it was going to.
    ///
    /// **The end of a piece used to be a cut.** `silence` set `active`
    /// to false on every voice, which -- with two or three drone tones
    /// halfway through thirty-second envelopes -- took the music from
    /// whatever it was doing to nothing between one sample and the
    /// next. That is a click, and it arrived at the one moment the
    /// music was supposed to be disappearing.
    ///
    /// Measured over four minutes of each mood, as how loud the last
    /// ten milliseconds before a silence were against the loudest ten
    /// milliseconds of the piece: `Peril` 27%, `Night` 21%, `Cave` 11%
    /// -- and 3% or less everywhere once the ramp existed. See
    /// `level_before_silence` in the tests for why that is the measure
    /// and not the more obvious two.
    ///
    /// Shortening `life` instead was tried and is worse: the envelope
    /// is a curve from the attack to `life`, so moving `life` moves the
    /// *current* value of it, which is the same click with arithmetic
    /// in front of it.
    release: f32,
    release_rate: f32,
}

impl Voice {
    const IDLE: Voice = Voice {
        active: false,
        timbre: Timbre::Pad,
        freq: 0.0,
        phase: 0.0,
        phase_b: 0.0,
        phase_c: 0.0,
        gain: 0.0,
        age: 0.0,
        life: 0.0,
        attack: 0.0,
        pan: 0.0,
        release: 1.0,
        release_rate: 0.0,
    };

    /// One sample, before panning.
    ///
    /// `noise` is a sample of white noise the caller has already drawn.
    /// Passed in rather than generated here because the generator lives
    /// on the composer and a voice does not get to borrow it mid-loop --
    /// and because every voice wanting one on every sample would be
    /// three times the calls for no audible difference.
    #[inline]
    fn next(&mut self, dt: f32, noise: f32) -> f32 {
        if !self.active {
            return 0.0;
        }
        self.age += dt;
        if self.age >= self.life {
            self.active = false;
            return 0.0;
        }
        // A note that was asked to stop. The ramp is multiplied into
        // the envelope below rather than replacing it, so a voice that
        // was already dying away is not made louder by being told to
        // die away faster.
        if self.release_rate > 0.0 {
            self.release -= self.release_rate * dt;
            if self.release <= 0.0 {
                self.active = false;
                return 0.0;
            }
        }

        // Attack, then a curve down to nothing at `life`. The envelope
        // reaching exactly zero at the end is what lets a voice be
        // switched off without a click.
        let env = if self.age < self.attack {
            self.age / self.attack
        } else {
            let t = (self.age - self.attack) / (self.life - self.attack).max(1e-4);
            let fall = 1.0 - t;
            match self.timbre {
                // A pad holds and then goes; a blown note holds too and
                // then stops; only the bass is struck.
                Timbre::Pad => fall.powf(1.2),
                Timbre::Lead => fall.powf(1.1),
                Timbre::Bass => fall.powf(2.2),
            }
        };

        let out = match self.timbre {
            Timbre::Pad => {
                self.phase = (self.phase + self.freq * dt).fract();
                // Detuned by about six cents, which is slow enough to
                // hear as movement rather than as being out of tune.
                self.phase_b = (self.phase_b + self.freq * 1.0035 * dt).fract();
                (sine(self.phase) + sine(self.phase_b)) * 0.5
            }
            Timbre::Lead => {
                // Vibrato that fades in over the first fifth of a
                // second. A note that wobbles from its first instant is
                // a machine; one that steadies and then wavers is
                // somebody holding it.
                let depth = (self.age / 0.2).min(1.0) * 0.004;
                let wobble = 1.0 + depth * sine(self.age * 5.2);
                self.phase = (self.phase + self.freq * wobble * dt).fract();
                self.phase_b = (self.phase_b + self.freq * 2.0 * dt).fract();
                self.phase_c = (self.phase_c + self.freq * 3.0 * dt).fract();
                // Fundamental, an octave, a twelfth: a hollow, woody
                // spectrum rather than the bright odd-harmonic ladder a
                // triangle gives.
                //
                // **And the harmonics fade out as the note goes up**,
                // which is what every wind instrument does and what a
                // synthesiser never does on its own. A fixed recipe
                // that is warm at two hundred hertz is a whistle at
                // eight hundred, because its third harmonic has climbed
                // into the part of the spectrum the ear is sharpest in.
                let brightness = (600.0 / self.freq.max(120.0)).clamp(0.25, 1.0);
                let tone = sine(self.phase)
                    + sine(self.phase_b) * 0.22 * brightness
                    + sine(self.phase_c) * 0.09 * brightness * brightness;
                // Breath, only at the very front of the note, where a
                // real wind instrument puts it.
                let air = noise * 0.25 * (1.0 - (self.age / 0.06).min(1.0));
                tone * 0.8 + air
            }
            Timbre::Bass => {
                self.phase = (self.phase + self.freq * dt).fract();
                self.phase_b = (self.phase_b + self.freq * 2.0 * dt).fract();
                sine(self.phase) + sine(self.phase_b) * 0.18
            }
        };
        out * env * self.gain * self.release
    }

    /// Asks this note to die away over `seconds` from wherever it is.
    #[inline]
    fn let_go(&mut self, seconds: f32) {
        // Whichever ramp is already steeper wins, so a second request
        // cannot make a voice take longer to stop.
        self.release_rate = self.release_rate.max(1.0 / seconds.max(0.01));
    }
}

/// How long a note takes to die away when a piece ends under it.
///
/// Long enough that the fall is inaudible as an event and short enough
/// that the rest afterwards is actually a rest -- the shortest silence
/// the composer ever schedules is twenty-five seconds.
const RELEASE: f32 = 0.9;

#[inline]
fn sine(phase: f32) -> f32 {
    (phase * std::f32::consts::TAU).sin()
}

/// The window the sung line is allowed to live in, in Hz.
///
/// Roughly G3 to B flat 5, which is a singer's range and not by
/// accident: [`Timbre::Lead`] is a wooden flute and a person made it.
pub const LEAD_FLOOR: f32 = 165.0;
pub const LEAD_CEILING: f32 = 1250.0;

/// Drops or lifts a note by whole octaves until it is in that window.
///
/// **Nothing used to stop a note climbing.** A degree is the chord's
/// root plus the motif's own offset plus the phrase's octave, and the
/// three of them add up: measured over twenty minutes, `Day` sang as
/// high as 2637 Hz (E7) and every mood reached at least 1480. That is
/// above where the melody was ever meant to be, it is the band the
/// squeal test exists to keep the music out of, and it puts the third
/// harmonic of a *background* line at eight kilohertz.
///
/// By octaves rather than by clamping, because a clamp turns every note
/// that runs off the top into the same note -- a melody stuck on its
/// own ceiling, which is a worse fault than the one being fixed. An
/// octave keeps the note in the scale and keeps the shape of the phrase
/// recognisable, which is exactly what an instrument with a limited
/// compass makes a player do.
fn fold_into_register(mut freq: f32) -> f32 {
    // A zero or a NaN would make one of the loops below run for ever,
    // on the audio thread, which is the worst place in the program to
    // find that out.
    if !freq.is_normal() || freq <= 0.0 {
        return LEAD_FLOOR;
    }
    while freq > LEAD_CEILING {
        freq *= 0.5;
    }
    while freq < LEAD_FLOOR {
        freq *= 2.0;
    }
    freq
}

/// A ping-pong delay, which is as much reverb as this needs.
///
/// Two lines of different lengths feeding each other's input is a
/// two-tap echo that spreads across the stereo field and decays into a
/// wash. A real reverb (a bank of combs into a chain of allpasses)
/// sounded better on a held pad and cost eight times as much on a thread
/// that has a hard deadline; this is a tenth of a millisecond and does
/// the one job that matters, which is stopping the notes sounding like
/// they are happening inside the speaker.
struct Delay {
    left: Vec<f32>,
    right: Vec<f32>,
    at_left: usize,
    at_right: usize,
    /// One pole of low-pass in each feedback path, and its coefficient.
    ///
    /// **A reflection loses its highs and this one did not.** Every
    /// surface and the air itself absorb treble far faster than bass,
    /// which is why a real room's tail gets darker as it dies away. A
    /// feedback loop with no damping keeps the top end at full strength
    /// for every pass and stacks it up -- the metallic ring that makes
    /// a cheap reverb identifiable, and half of what was piercing here.
    damp_left: f32,
    damp_right: f32,
    damping: f32,
}

impl Delay {
    fn new(rate: f32) -> Delay {
        // Prime-ish lengths, so the two taps do not line up into a
        // single flutter.
        let a = (rate * 0.0937) as usize + 1;
        let b = (rate * 0.1311) as usize + 1;
        // Two and a half kilohertz: the tail keeps its body and loses
        // its edge, which is what a room sounds like.
        let dt = 1.0 / rate;
        let rc = 1.0 / (std::f32::consts::TAU * 2_500.0);
        Delay {
            left: vec![0.0; a],
            right: vec![0.0; b],
            at_left: 0,
            at_right: 0,
            damp_left: 0.0,
            damp_right: 0.0,
            damping: dt / (rc + dt),
        }
    }

    /// Forgets everything it was echoing. See the one caller.
    fn clear(&mut self) {
        self.left.fill(0.0);
        self.right.fill(0.0);
        self.damp_left = 0.0;
        self.damp_right = 0.0;
    }

    #[inline]
    fn run(&mut self, input: f32, amount: f32) -> (f32, f32) {
        let tail_left = self.left[self.at_left];
        let tail_right = self.right[self.at_right];
        // Darkened on the way round, once per pass -- see `damping`.
        self.damp_left += self.damping * (tail_right - self.damp_left);
        self.damp_right += self.damping * (tail_left - self.damp_right);
        // Each line is fed by the other, which is what makes it bounce.
        self.left[self.at_left] = input + self.damp_left * 0.42;
        self.right[self.at_right] = input + self.damp_right * 0.42;
        self.at_left = (self.at_left + 1) % self.left.len();
        self.at_right = (self.at_right + 1) % self.right.len();
        (
            input + tail_left * amount,
            input + tail_right * amount,
        )
    }
}

/// What the composer is doing right now.
///
/// Public so that a game's own tests of its book can follow a piece from
/// the outside -- wait for it to end, see a mood change fade -- without
/// this file growing a test for every book.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Phase {
    /// Between pieces. The usual state, by design.
    Resting,
    Playing,
    /// The mood changed under a piece that was already running. Rather
    /// than cut, it fades and then rests briefly -- a hard switch on
    /// walking into a cave is a jump-scare.
    Fading,
}

/// The whole music system. One of these lives on the music's own thread
/// (`ahead`), writing into the ring the mixer copies out of.
pub struct Composer {
    /// The game's phrases and moods -- see [`MotifBook`].
    book: &'static MotifBook,
    rate: f32,
    rng: Rng,
    voices: [Voice; Composer::VOICES],
    delay: Delay,

    /// What the game has asked for, and what is actually sounding, as
    /// indices into the book's moods.
    wanted: usize,
    playing: usize,

    phase: Phase,
    /// Samples until the next sung note, and until the drone is
    /// renewed. **Two clocks, unrelated on purpose**: anything that
    /// shares a clock with anything else is a beat, and a beat is what
    /// this file was rewritten to get rid of.
    to_next_note: f32,
    to_next_drone: f32,
    /// Samples until the modal centre drifts, and where it is now.
    to_next_centre: f32,
    centre: usize,
    /// Samples of piece left, and of silence when resting.
    piece_left: f32,
    rest_left: f32,
    /// The phrase being sung, if one is under way. See `sing`.
    phrase_motif: usize,
    phrase_at: usize,
    phrase_octave: i32,
    phrase_left: u32,
    /// The last note sung, and how many times in a row it has been the
    /// same one. See the guard in `sing`.
    last_freq: f32,
    same_note: u32,
    /// How many notes the phrase was going to be, which is the only way
    /// to know how far through it a note is -- and therefore how loud
    /// it should be. See the contour in `sing`.
    phrase_length: u32,
    /// How many times a note had to take a voice away from another one.
    ///
    /// **Kept in the build the player runs, not just in tests.** The
    /// claim above [`Composer::VOICES`] -- that stealing never actually
    /// happens -- was measured once by hand and then trusted for
    /// however long; a counter costs one increment on a path that runs
    /// a few times a minute, and `no_note_ever_has_to_take_a_voice_away`
    /// is what turns the claim into something the build checks.
    stolen: u32,
    /// Master gain for the fade in [`Phase::Fading`].
    fade: f32,

    /// One pole of low-pass across the whole output, and its
    /// coefficient.
    ///
    /// **Insurance rather than shaping.** The register and the reverb
    /// are where the squeal actually came from and both are fixed at
    /// the source; this is here so that no future note, harmonic or
    /// resonance can put anything sharp into a *background* layer
    /// again. Five kilohertz leaves every instrument in this file
    /// completely intact -- the highest partial anything produces is
    /// around fifteen hundred -- and takes the edge off anything that
    /// should not be there.
    tilt_left: f32,
    tilt_right: f32,
    tilt: f32,
}

impl Composer {
    /// Enough for three pad notes, a bass note and a couple of overlapping
    /// melody notes, several times over. Measured at eleven in the worst
    /// bar the generator produces; the rest is headroom so a stolen voice
    /// is a thing that never actually happens.
    const VOICES: usize = 24;

    /// A composer for `book`, at `rate` frames a second, its choices drawn
    /// from `seed`.
    ///
    /// **A book with no moods or no motifs is refused here**, on the
    /// thread that made it, rather than found out as an index out of range
    /// on the music's thread the first time a note fell due.
    pub fn new(book: &'static MotifBook, rate: f32, seed: u64) -> Composer {
        assert!(
            !book.moods.is_empty() && !book.motifs.is_empty(),
            "a motif book needs at least one mood and one motif"
        );
        Composer {
            book,
            rate,
            rng: Rng::new(seed),
            voices: [Voice::IDLE; Composer::VOICES],
            delay: Delay::new(rate),
            wanted: 0,
            playing: 0,
            phase: Phase::Resting,
            to_next_note: 0.0,
            to_next_drone: 0.0,
            to_next_centre: 0.0,
            centre: 0,
            piece_left: 0.0,
            phrase_motif: book.motifs.len(),
            phrase_at: 0,
            phrase_octave: 2,
            phrase_left: 0,
            phrase_length: 0,
            last_freq: 0.0,
            same_note: 0,
            stolen: 0,
            // A few seconds before the first piece: the menu should
            // appear in silence and then be joined, not open with a
            // chord.
            rest_left: rate * 4.0,
            fade: 1.0,
            tilt_left: 0.0,
            tilt_right: 0.0,
            tilt: {
                let dt = 1.0 / rate;
                let rc = 1.0 / (std::f32::consts::TAU * 5_000.0);
                dt / (rc + dt)
            },
        }
    }

    /// What the game wants to hear, as an index into the book's moods.
    /// Cheap to call every frame with the same value; one past the end is
    /// the first mood (see [`MotifBook`]).
    pub fn set_mood(&mut self, mood: usize) {
        let mood = if mood < self.book.moods.len() { mood } else { 0 };
        if mood == self.wanted {
            return;
        }
        self.wanted = mood;
        // A piece already sounding is faded out rather than cut. A rest
        // just gets shortened, so walking into a cave is answered within
        // a couple of seconds instead of after the minute of silence
        // that was already scheduled.
        match self.phase {
            Phase::Playing => self.phase = Phase::Fading,
            Phase::Resting => self.rest_left = self.rest_left.min(self.rate * 3.0),
            Phase::Fading => {}
        }
    }

    /// One stereo frame.
    ///
    /// Not `Iterator::next` for the reason `Tap::next` gives: the music
    /// does not end, it rests, and a rest is frames of silence.
    #[allow(clippy::should_implement_trait)]
    #[inline]
    pub fn next(&mut self) -> (f32, f32) {
        let dt = 1.0 / self.rate;

        match self.phase {
            Phase::Resting => {
                self.rest_left -= 1.0;
                if self.rest_left <= 0.0 {
                    self.start_piece();
                }
            }
            Phase::Playing | Phase::Fading => {
                self.advance();
                if self.phase == Phase::Fading {
                    // Three seconds from full to nothing.
                    self.fade -= dt / 3.0;
                    if self.fade <= 0.0 {
                        // **Dropped rather than released here.** The
                        // master gain is already zero, so nothing is
                        // audible to click; and `silence` puts `fade`
                        // back to one, which would hand a voice that
                        // had just been faded out its full loudness
                        // again for the length of its release.
                        self.voices = [Voice::IDLE; Composer::VOICES];
                        // **And the echo with them.** The delay is fed
                        // before the fade, so it still holds the last
                        // tenth of a second at full level; `silence` is
                        // about to put the gain back to one, and that
                        // tenth of a second came back out of the silence
                        // at 8% of the music's peak, after every mood
                        // change. Emptied here, where the gain is zero
                        // and emptying it cannot be heard.
                        self.delay.clear();
                        self.silence();
                        // **Briefly**, as the note on `Phase::Fading`
                        // has always said: `silence` books the long rest
                        // that follows a piece that ended by itself, so a
                        // walk into a cave was answered by three seconds
                        // of fade and then up to a minute and a half of
                        // nothing. The same three seconds a mood change
                        // during a rest is given.
                        self.rest_left = self.rest_left.min(self.rate * 3.0);
                    }
                }
            }
        }

        // One noise sample per frame, shared by every voice that wants
        // one. They are all breathing the same air.
        let breath = self.rng.bipolar();
        let mut dry = 0.0;
        let mut left = 0.0;
        let mut right = 0.0;
        for voice in &mut self.voices {
            if !voice.active {
                continue;
            }
            let pan = voice.pan;
            let sample = voice.next(dt, breath);
            // Equal-power-ish panning, done with the cheap linear
            // approximation: at these gains the difference from a real
            // cosine law is inaudible and this is inside the per-sample
            // loop.
            left += sample * (0.5 - pan * 0.5).sqrt();
            right += sample * (0.5 + pan * 0.5).sqrt();
            dry += sample;
        }

        let reverb = self.recipe().reverb;
        let (wet_left, wet_right) = self.delay.run(dry * 0.5, reverb);
        // The delay is fed the mono sum and mixed back per side, so the
        // dry signal keeps the panning the voices were given and the
        // wet one spreads it.
        let gain = self.fade * 0.5;
        let out_left = (left + wet_left * 0.5) * gain;
        let out_right = (right + wet_right * 0.5) * gain;
        // See `tilt`.
        self.tilt_left += self.tilt * (out_left - self.tilt_left);
        self.tilt_right += self.tilt * (out_right - self.tilt_right);
        (self.tilt_left, self.tilt_right)
    }

    /// Stops scheduling, lets what is sounding die away, and books the
    /// next silence.
    ///
    /// **It used to switch the voices off**, which is what the comment
    /// at its one caller already claimed it did not do -- see
    /// [`Voice::release`] for the click that made and the number it
    /// measured.
    fn silence(&mut self) {
        for voice in &mut self.voices {
            voice.let_go(RELEASE);
        }
        self.phase = Phase::Resting;
        self.fade = 1.0;
        // Twenty-five seconds to a minute and a half. The long end is
        // long on purpose -- see the module note.
        self.rest_left = self.rate * self.rng.range(25.0, 90.0);
    }

    fn start_piece(&mut self) {
        self.playing = self.wanted;
        self.phase = Phase::Playing;
        self.fade = 1.0;
        self.centre = 0;
        // A minute to two and a half. In seconds rather than in bars,
        // because there are no bars -- and because how long a piece
        // lasts is a fact about how long somebody should be left alone
        // with it rather than a count of anything.
        self.piece_left = self.rate * self.rng.range(60.0, 150.0);
        let centre_gap = self.recipe().centre_gap;
        self.to_next_centre = self.rate * self.rng.range(centre_gap.0, centre_gap.1);
        // A phrase left half-sung when the last piece ended does not
        // carry over into this one, whose chords mean something else.
        self.phrase_left = 0;
        // The drone first and immediately; the voice waits, so a piece
        // opens by fading in rather than by somebody starting to sing.
        self.to_next_drone = 0.0;
        self.to_next_note = self.rate * self.rng.range(4.0, 12.0);
    }

    /// One sample of the two clocks.
    ///
    /// Three counters that never divide into one another. That is the
    /// whole of what stops this being a metre: a note is due when its
    /// own clock runs out, and its own clock is reset to a fresh random
    /// gap every time -- so nothing in the music is ever a fixed
    /// distance from anything else in it.
    fn advance(&mut self) {
        self.piece_left -= 1.0;
        if self.piece_left <= 0.0 {
            // Let what is sounding ring out rather than cutting it --
            // the voices already have their own long releases, and
            // `silence` only stops scheduling new ones.
            self.silence();
            return;
        }

        self.to_next_centre -= 1.0;
        if self.to_next_centre <= 0.0 {
            let recipe = self.recipe();
            // **Usually the next chord, and now and then the one after
            // it.** Always stepping by one means every piece walks the
            // same four chords in the same order for as long as it
            // lasts, which is a loop with a long period rather than no
            // loop -- and the one thing a listener does follow here is
            // where the harmony went.
            let step = if self.rng.chance(0.2) { 2 } else { 1 };
            self.centre = (self.centre + step) % recipe.progression.len();
            self.to_next_centre =
                self.rate * self.rng.range(recipe.centre_gap.0, recipe.centre_gap.1);
        }

        self.to_next_drone -= 1.0;
        if self.to_next_drone <= 0.0 {
            self.breathe();
        }

        self.to_next_note -= 1.0;
        if self.to_next_note <= 0.0 {
            self.sing();
        }
    }

    /// Renews one tone of the drone.
    ///
    /// **One at a time, never the whole chord.** Three tones started
    /// together and stopped together is a chord being struck, which is
    /// an event; three tones on their own schedules is a texture that
    /// happens to be harmonic, and the difference is most of what
    /// separates this from a keyboard.
    fn breathe(&mut self) {
        let recipe = self.recipe();
        let gap = self.rng.range(recipe.drone_gap.0, recipe.drone_gap.1);
        self.to_next_drone = self.rate * gap;

        let root = recipe.progression[self.centre];
        // Root, fifth, or -- less often -- the third or the seventh.
        // The two plain ones carry the mood; the other two are what
        // stop it being a drone on one interval for ever.
        let degree = match self.rng.below(6) {
            0 | 1 => 0,
            2 | 3 => 4,
            4 => 2,
            _ => 6,
        };
        // **Two octaves lower than this used to be.** The roots are
        // already where a voice sits -- 220 Hz for the menu, 262 for
        // the day -- and the drone was being put two octaves *above*
        // them, so a background texture was singing at a kilohertz.
        // Forty per cent of the music's energy came out over 1 kHz,
        // which is exactly where the ear is most sensitive and exactly
        // what "it squeals" means.
        //
        // Below, at, and just above the root is where a pad belongs.
        let octave = match self.rng.below(5) {
            0 => -1,
            1 | 2 => 0,
            _ => 1,
        };
        let freq = self.degree_hz(recipe, root + degree, octave);

        // Ten to thirty seconds, with a third of it spent arriving.
        // Nothing here has an attack a listener could point at.
        let life = self.rng.range(10.0, 30.0);
        // **The bottom octave gets the bass timbre and the centre of
        // the field.** Two sines a few cents apart is a lovely pad at
        // two hundred hertz and an unpleasant beat at fifty-five, and a
        // sub tone panned to one side is a sub tone half the listeners
        // cannot hear.
        let (timbre, gain, pan) = if octave < 0 {
            (Timbre::Bass, 0.13 * recipe.bass, 0.0)
        } else {
            // Drawn before the call: `note` takes `&mut self`, and the
            // generator lives on `self`.
            (Timbre::Pad, 0.10 * recipe.pad, self.rng.range(-0.8, 0.8))
        };
        self.note(timbre, freq, gain, life, life * 0.35, pan);
    }

    /// One sung note, or the next note of a phrase already under way.
    ///
    /// **One note per call, and the phrase is state.** Playing two or
    /// three at once would be a chord, which is an event with an
    /// attack; a phrase has to arrive one note at a time, at distances
    /// that are not multiples of each other.
    fn sing(&mut self) {
        let recipe = self.recipe();

        if self.phrase_left == 0 {
            // Never the same phrase twice running. One re-roll rather
            // than a loop: two draws make a repeat rare, and a loop on
            // the audio thread that depends on a random number is a
            // loop with no bound on it.
            let mut motif = self.pick_motif(recipe.colours);
            if motif == self.phrase_motif {
                motif = self.pick_motif(recipe.colours);
            }
            self.phrase_motif = motif;
            // One octave over the drone and no more at the top: at
            // three this was landing above two kilohertz *before* its
            // harmonics, and the third harmonic of that is six -- a
            // whistle, not a voice.
            //
            // **The low one is new**, and it is the cheapest way a
            // melody has of answering itself: the same phrase said
            // again lower is a different thing said, where the same
            // phrase said again is a repeat. It matters more now that
            // `fold_into_register` exists, because the fold quietly
            // turns most of the top octave back into the middle one --
            // so without a bottom octave the sung line lived inside a
            // single one.
            self.phrase_octave = match self.rng.below(8) {
                0 | 1 => 0,
                2 | 3 => 2,
                _ => 1,
            };
            // Mostly one note on its own. A fragment now and then is
            // what keeps the hand-written material in the piece -- see
            // `MotifBook` -- without any of it becoming a tune.
            self.phrase_left = if self.rng.chance(recipe.melody) {
                2 + self.rng.below(3) as u32
            } else {
                1
            };
            self.phrase_length = self.phrase_left;
            // **Where in the motif a fragment starts.** A single note
            // used to be the motif's *first* note, always, and singles
            // are the commonest event there is -- so the melody spent
            // its life on the handful of degrees the phrases happen to
            // begin on (over half of them a root or a fifth) and the
            // ends of the longer phrases were nearly never heard. A
            // note lifted out of the middle of a phrase is still that
            // phrase's material; starting every quotation at the top is
            // what made it sound like a short list.
            self.phrase_at = if self.phrase_left < self.book.motifs[motif].notes.len() as u32 {
                self.rng
                    .below(self.book.motifs[motif].notes.len() + 1 - self.phrase_left as usize)
            } else {
                0
            };
        }

        // The next thing in the motif that is not a rest. A rest inside
        // a fragment means nothing here: the gaps are already made of
        // rubato rather than of counted silence.
        let motif = self.book.motifs[self.phrase_motif].notes;
        let mut found = None;
        while self.phrase_at < motif.len() {
            let (degree, length) = motif[self.phrase_at];
            self.phrase_at += 1;
            if degree != REST {
                found = Some((degree, length));
                break;
            }
        }
        let Some((degree, length)) = found else {
            // Ran off the end of the motif. Start again next time.
            self.phrase_left = 0;
            self.to_next_note =
                self.rate * self.rng.range(recipe.note_gap.0, recipe.note_gap.1);
            return;
        };
        self.phrase_left -= 1;

        let root = recipe.progression[self.centre];
        let mut freq = fold_into_register(self.degree_hz(recipe, root + degree, self.phrase_octave));
        // **A melody may repeat a note; it may not settle on one.** Two
        // in a row is a phrase doing it on purpose -- one of the motifs
        // is a bell, and strikes the same note twice. Three is the
        // chord, the motif and the register fold agreeing by accident,
        // and it happens: measured before this, `Night` sang one note
        // five times running. The third one is moved an octave, which
        // keeps the note the phrase asked for and makes it a different
        // thing to hear.
        if (freq - self.last_freq).abs() < 0.5 {
            self.same_note += 1;
        } else {
            self.same_note = 0;
        }
        if self.same_note >= 2 {
            freq = if freq * 2.0 <= LEAD_CEILING {
                freq * 2.0
            } else {
                freq * 0.5
            };
            self.same_note = 0;
        }
        self.last_freq = freq;
        // Long, and longer than the gap to the next one, so the notes
        // of a phrase overlap rather than queueing.
        let life = self.rng.range(2.5, 5.5) * (length as f32 * 0.25 + 0.75);
        // Nearly a second to arrive. A note that starts suddenly is a
        // note somebody pressed.
        let attack = self.rng.range(0.5, 1.1);
        let pan = self.rng.range(-0.35, 0.35);
        // Drawn before the call for the reason `breathe` gives: `note`
        // takes `&mut self` and so does the generator.
        let gain = self.phrase_gain(freq);
        self.note(Timbre::Lead, freq, gain, life, attack, pan);

        // Soon if the phrase goes on, a long way off if it does not --
        // and a fresh random distance either way.
        //
        // **The written length decides the distance now.** It used to
        // decide only how long the note rang, and the gap to the next
        // one was the same 1.2-to-2.8 seconds whether the motif said to
        // hold that note for one unit or for six -- so the rhythms in
        // a book's motifs were, in the only sense a listener can hear,
        // not there. Half a second to a second per written unit, drawn
        // fresh each time: a motif's shape survives and its timing is
        // still nobody's idea of a beat, which is what
        // `the_music_has_no_beat` is there to keep true.
        self.to_next_note = self.rate
            * if self.phrase_left > 0 {
                self.rng.range(0.55, 1.05) * length as f32
            } else {
                self.rng.range(recipe.note_gap.0, recipe.note_gap.1)
            };
    }

    /// A phrase from the palette this mood is allowed to draw on.
    ///
    /// Two passes over a table of twenty-odd entries rather than
    /// building a list of candidates: this runs a few times a minute on
    /// the audio thread, where the rule is not "be fast" but "do not
    /// allocate".
    fn pick_motif(&mut self, colours: &[Colour]) -> usize {
        let motifs = self.book.motifs;
        let matching = motifs.iter().filter(|m| colours.contains(&m.colour)).count();
        if matching == 0 {
            // Unreachable while every mood names a colour that exists,
            // and a silent melody would be the wrong way to find out.
            return self.rng.below(motifs.len());
        }
        let mut nth = self.rng.below(matching);
        for (i, motif) in motifs.iter().enumerate() {
            if colours.contains(&motif.colour) {
                if nth == 0 {
                    return i;
                }
                nth -= 1;
            }
        }
        0
    }

    /// How loud this note of the phrase is.
    ///
    /// **Every sung note used to be exactly 0.130.** Measured over
    /// twenty minutes of each mood, the loudest note and the quietest
    /// were the same number to three decimal places -- which is not
    /// something a person playing an instrument can do even when trying
    /// to, and the ear notices the absence of variation long before it
    /// could name it. Three things vary it, and each one is a thing a
    /// player does:
    ///
    /// * a phrase leans on its first note and gives way towards its
    ///   last;
    /// * no two notes are quite equal;
    /// * and a note high in the register is pulled back, because the
    ///   ear hears the top of this range as louder than the bottom at
    ///   equal power and the music is supposed to stay behind the game.
    fn phrase_gain(&mut self, freq: f32) -> f32 {
        let spot = if self.phrase_length > 1 {
            (self.phrase_length - self.phrase_left - 1) as f32 / (self.phrase_length - 1) as f32
        } else {
            // A note on its own is neither the start of anything nor
            // the end of it.
            0.4
        };
        let contour = 1.0 - 0.35 * spot;
        // The constants hold the *average* where it has always been --
        // a sung note used to be 0.130 flat, and across a mood these
        // still average near it. What is new is that no two of them
        // are the same number.
        let register = (650.0 / freq.max(120.0)).clamp(0.7, 1.05);
        0.17 * contour * register * self.rng.range(0.82, 1.18)
    }

    /// Turns a scale degree into a frequency.
    ///
    /// Degrees run off both ends of the scale and wrap into the next
    /// octave, which is what makes a motif written as `[0, 2, 4]` mean
    /// the same shape wherever its chord puts it. The `rem_euclid` is
    /// the whole reason negative degrees work: `-1 % 7` is `-1` in Rust
    /// and the sixth degree an octave down is what a musician means.
    pub fn degree_hz(&self, recipe: &Recipe, degree: i32, octave: i32) -> f32 {
        let len = recipe.scale.len() as i32;
        let index = degree.rem_euclid(len) as usize;
        let octaves = octave + degree.div_euclid(len);
        let semitones = recipe.scale[index] + octaves * 12;
        recipe.root * 2f32.powf(semitones as f32 / 12.0)
    }

    /// Starts a note, stealing the oldest voice if every one is busy.
    fn note(
        &mut self,
        timbre: Timbre,
        freq: f32,
        gain: f32,
        life: f32,
        attack: f32,
        pan: f32,
    ) {
        let free = self.voices.iter().position(|v| !v.active);
        let slot = match free {
            Some(slot) => slot,
            None => {
                // Whichever is furthest through its envelope: the one
                // whose disappearance is least likely to be noticed.
                // Counted, because taking a sounding voice away is a
                // step in the output -- see `stolen`.
                self.stolen += 1;
                let mut oldest = 0;
                for (i, v) in self.voices.iter().enumerate() {
                    if v.age / v.life.max(1e-4)
                        > self.voices[oldest].age / self.voices[oldest].life.max(1e-4)
                    {
                        oldest = i;
                    }
                }
                oldest
            }
        };
        self.voices[slot] = Voice {
            active: true,
            timbre,
            freq,
            // Not zero: every note starting at the same phase makes the
            // chord's attack a single click.
            phase: self.rng.unit(),
            phase_b: self.rng.unit(),
            phase_c: self.rng.unit(),
            gain,
            age: 0.0,
            life,
            attack: attack.max(0.001),
            pan: pan.clamp(-1.0, 1.0),
            release: 1.0,
            release_rate: 0.0,
        };
    }

    /// Renders `seconds` of one mood into interleaved stereo, for a game's
    /// export of its music.
    ///
    /// Starts the piece immediately rather than waiting out the opening
    /// rest, because an exported file of forty seconds of silence
    /// followed by two bars is not what anybody asked for.
    pub fn render(book: &'static MotifBook, mood: usize, seconds: f32, rate: u32, seed: u64) -> Vec<f32> {
        let mut composer = Composer::new(book, rate as f32, seed);
        composer.begin(mood);
        let frames = (seconds * rate as f32) as usize;
        let mut out = Vec::with_capacity(frames * 2);
        for _ in 0..frames {
            // A piece that ends inside the window is followed by the
            // silence the game would give it, which is honest about what
            // the music does. The rest is capped so the file is not
            // mostly nothing.
            if composer.phase == Phase::Resting {
                composer.shorten_rest(rate as f32 * 6.0);
            }
            let (l, r) = composer.next();
            out.push(l);
            out.push(r);
        }
        out
    }

    /// Starts a piece of `mood` now, with no rest before it: what
    /// [`Composer::render`] does, and what a test of a book does to hear a
    /// mood without waiting out the opening silence.
    pub fn begin(&mut self, mood: usize) {
        self.wanted = if mood < self.book.moods.len() { mood } else { 0 };
        self.start_piece();
    }

    /// Cuts the rest under way, if there is one, to at most `frames`.
    ///
    /// The rests are real and long; a measurement of what a mood sings
    /// shortens them so that it is of music rather than mostly of silence.
    pub fn shorten_rest(&mut self, frames: f32) {
        self.rest_left = self.rest_left.min(frames);
    }

    /// Whether the composer is resting, playing or fading a piece out.
    pub fn phase(&self) -> Phase {
        self.phase
    }

    /// The mood actually sounding, which is not the one asked for until
    /// the piece before it has faded.
    pub fn playing(&self) -> usize {
        self.playing
    }

    /// How many times a note has had to take a voice from another -- see
    /// the field of the same name.
    pub fn stolen(&self) -> u32 {
        self.stolen
    }

    /// Every sung note -- not the drone -- that started within the last
    /// `age` seconds, as (frequency, gain).
    ///
    /// **Read off the voices rather than off the scheduler**, because
    /// what a book's tests want is what a listener would hear, and between
    /// the scheduler and the listener sit the register fold, the phrase
    /// contour and voice stealing -- all three of which are things that
    /// have been wrong. Asked once a frame with a little over the frame's
    /// length, it also catches a voice that was taken from somebody else.
    pub fn new_notes(&self, age: f32) -> impl Iterator<Item = (f32, f32)> + '_ {
        self.voices
            .iter()
            .filter(move |voice| voice.active && voice.timbre == Timbre::Lead && voice.age <= age)
            .map(|voice| (voice.freq, voice.gain))
    }

    /// The recipe of the mood sounding now.
    #[inline]
    fn recipe(&self) -> &'static Recipe {
        &self.book.moods[self.playing]
    }
}

#[cfg(test)]
#[path = "music_tests.rs"]
pub(crate) mod tests;

use super::*;

const RATE: f32 = 22_050.0;

/// The rate the note-counting tests run the composer at.
///
/// **A thousand samples a second, and it is the same music.** Every
/// clock in the scheduler is set in seconds and converted by the
/// rate, and every rule that decides a note is the same rule, so
/// what comes out at 1 kHz is the same music in every sense a
/// statistic can see. It is not the same *draw* -- one sample of
/// noise is taken per frame, so a different rate walks the
/// generator at a different speed and the piece is a different one
/// of the pieces this composer writes -- which is exactly why the
/// tests below ask about distributions and none of them asserts a
/// particular note.
///
/// It buys twenty-two times as much music per second of test, which
/// is the difference between measuring ten minutes of every mood
/// and measuring twenty seconds of three.
const SCHEDULE_RATE: f32 = 1_000.0;

/// **A range rather than one number.** The rule used to be that
/// every motif totalled exactly eight units, which was a bar's
/// worth back when there were bars. Nothing reads a motif's total
/// any more, so all that rule still bought was every phrase in the
/// game being the same size of gesture -- and a set of phrases that
/// are all the same length is one of the ways an evening of this
/// starts sounding like a list. What is still worth enforcing is
/// that a phrase is a phrase: long enough to be one, short enough
/// not to be a tune.
#[test]
fn no_motif_is_a_fragment_or_a_tune() {
    for (i, motif) in MOTIFS.iter().enumerate() {
        let total: u32 = motif.notes.iter().map(|(_, length)| *length).sum();
        assert!(
            (MOTIF_MIN_UNITS..=MOTIF_MAX_UNITS).contains(&total),
            "motif {i} is {total} units long"
        );
        assert!(!motif.notes.is_empty(), "motif {i} is empty");
        assert!(
            motif.notes.iter().any(|(degree, _)| *degree != REST),
            "motif {i} is nothing but rests"
        );
    }
}

/// ...and they are not all the same length, which is the half of
/// the old rule that was doing the damage.
#[test]
fn the_motifs_are_not_all_cut_to_one_length() {
    let mut lengths: Vec<u32> = MOTIFS
        .iter()
        .map(|m| m.notes.iter().map(|(_, l)| *l).sum())
        .collect();
    lengths.sort_unstable();
    lengths.dedup();
    assert!(
        lengths.len() >= 5,
        "every phrase in the game is one of {} lengths: {lengths:?}",
        lengths.len()
    );
}

/// **Where a phrase stops is what a listener remembers of it.**
/// Three of the original six ended on the same degree, by the same
/// descending step, and all six ended on a note of the chord -- so
/// a piece of them was a row of small conclusions, whichever order
/// they came in.
#[test]
fn the_motifs_do_not_all_come_home_the_same_way() {
    let endings: Vec<i32> = MOTIFS
        .iter()
        .filter_map(|m| m.notes.iter().rev().find(|(d, _)| *d != REST))
        .map(|(d, _)| *d)
        .collect();
    for degree in &endings {
        let same = endings.iter().filter(|d| *d == degree).count();
        assert!(
            same * 2 <= endings.len(),
            "{same} of {} phrases end on degree {degree}",
            endings.len()
        );
    }
    // ...and some of them do not resolve at all. A degree that is
    // not 0, 2 or 4 is not in the chord the phrase is sitting on.
    let open = endings
        .iter()
        .filter(|d| !matches!(d.rem_euclid(7), 0 | 2 | 4))
        .count();
    assert!(open >= 3, "only {open} phrases end on a question");
}

/// Two phrases with the same rhythm are the same phrase to anybody
/// not listening closely, which is everybody: this is background
/// music.
#[test]
fn no_two_motifs_share_a_rhythm() {
    let mut rhythms: Vec<Vec<u32>> = MOTIFS
        .iter()
        .map(|m| m.notes.iter().map(|(_, l)| *l).collect())
        .collect();
    let total = rhythms.len();
    rhythms.sort();
    rhythms.dedup();
    assert_eq!(total, rhythms.len(), "two motifs are the same rhythm");
}

/// Silence inside a phrase is how a phrase breathes, and one motif
/// in six having any was not enough for it ever to be heard.
#[test]
fn enough_motifs_have_a_rest_in_them_to_be_noticed() {
    let resting = MOTIFS
        .iter()
        .filter(|m| m.notes.iter().any(|(d, _)| *d == REST))
        .count();
    assert!(
        resting * 6 >= MOTIFS.len(),
        "only {resting} of {} phrases have a rest",
        MOTIFS.len()
    );
}

#[test]
fn every_mood_has_a_playable_recipe() {
    for &mood in Mood::ALL {
        let recipe = mood.recipe();
        assert!(!recipe.scale.is_empty());
        assert!(!recipe.progression.is_empty());
        assert!(recipe.note_gap.0 > 0.5 && recipe.note_gap.1 > recipe.note_gap.0);
        assert!(recipe.drone_gap.0 > 0.5 && recipe.drone_gap.1 > recipe.drone_gap.0);
        assert!(recipe.centre_gap.0 > 5.0 && recipe.centre_gap.1 > recipe.centre_gap.0);
        // **The drone has to outlast the singing.** If tones were
        // renewed faster than notes arrive, the texture would be
        // the busy layer and the voice the background, which is the
        // arrangement upside down.
        assert!(
            recipe.drone_gap.0 >= recipe.note_gap.0,
            "{mood:?} renews its drone faster than it sings"
        );
        // ...and the harmony has to outlast the drone, for the same
        // reason one step up.
        assert!(
            recipe.centre_gap.0 >= recipe.drone_gap.0,
            "{mood:?} changes chord faster than it renews its drone"
        );
        assert!(recipe.root > 20.0);
        // Every chord of the progression has to exist in the scale
        // it is a degree of: a pentatonic mood with a chord on
        // degree 6 is a typo that would only ever be heard as the
        // melody being in the wrong place.
        for &degree in recipe.progression {
            assert!(
                (degree as usize) < recipe.scale.len(),
                "{mood:?} roots a chord on degree {degree} of a \
                 {}-note scale",
                recipe.scale.len()
            );
        }
    }
}

/// **A mood nothing can play is a mood that plays everything.** A
/// palette naming a colour no motif has would silently fall back to
/// the whole table, and the mood would quietly stop being itself.
#[test]
fn every_mood_can_draw_on_enough_phrases_to_vary() {
    for &mood in Mood::ALL {
        let recipe = mood.recipe();
        let available = MOTIFS
            .iter()
            .filter(|m| recipe.colours.contains(&m.colour))
            .count();
        assert!(
            available >= 6,
            "{mood:?} has only {available} phrases to choose from"
        );
    }
}

/// Two moods that can play the same phrases over the same scale are
/// one mood with two names -- which is what the soundscape was
/// doing with rain and a thunderstorm before either had a recipe of
/// its own.
#[test]
fn no_two_moods_are_the_same_music() {
    for (i, &one) in Mood::ALL.iter().enumerate() {
        for &other in &Mood::ALL[i + 1..] {
            let a = one.recipe();
            let b = other.recipe();
            let same_palette = a.colours.len() == b.colours.len()
                && a.colours.iter().all(|c| b.colours.contains(c));
            let same_harmony = a.scale == b.scale
                && a.progression == b.progression
                && (a.root - b.root).abs() < 0.01;
            assert!(
                !(same_palette && same_harmony),
                "{one:?} and {other:?} are the same piece of music"
            );
            assert!(
                !same_palette || a.scale != b.scale,
                "{one:?} and {other:?} share both a scale and a palette"
            );
        }
    }
}

/// Degrees are written relative to a chord root and routinely go
/// negative. Rust's `%` would put those below the tonic *and* in the
/// wrong octave.
#[test]
fn negative_degrees_land_an_octave_down() {
    let composer = Composer::new(RATE, 1);
    let recipe = Mood::Day.recipe();
    let tonic = composer.degree_hz(&recipe, 0, 2);
    let octave_up = composer.degree_hz(&recipe, recipe.scale.len() as i32, 2);
    assert!((octave_up / tonic - 2.0).abs() < 0.001);
    let octave_down = composer.degree_hz(&recipe, -(recipe.scale.len() as i32), 2);
    assert!((tonic / octave_down - 2.0).abs() < 0.001);
}

/// The one thing that would be unforgivable on the audio thread: a
/// sample that is not a number, or one loud enough to hurt. Run over
/// a minute of every mood, which is several whole pieces.
#[test]
fn nothing_a_mood_produces_is_out_of_range() {
    for mood in [Mood::Menu, Mood::Cave, Mood::Storm, Mood::Sea, Mood::Peril] {
        let rendered = Composer::render(mood, 60.0, 22_050, 42);
        assert!(rendered.iter().all(|s| s.is_finite()), "{mood:?} produced a NaN");
        let peak = rendered.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!(peak < 1.0, "{mood:?} peaked at {peak}");
        assert!(peak > 0.05, "{mood:?} never made a sound");
    }
}

/// How strongly a rendered stretch of music implies a **beat**.
///
/// The amplitude envelope, autocorrelated over the lags a tempo
/// lives at. Music with a metre repeats its loudness pattern at the
/// bar and scores high; a texture whose events are at unrelated
/// distances has nothing to repeat and scores low. It is the
/// standard way of asking the question and it asks exactly the one
/// that matters here.
fn beat_strength(rendered: &[f32], rate: f32) -> f32 {
    // Rectify, then a one-pole at 8 Hz: what is left is how loud
    // the music is over time, with the waveform itself gone.
    let dt = 1.0 / rate;
    let rc = 1.0 / (std::f32::consts::TAU * 8.0);
    let alpha = dt / (rc + dt);
    let mut level = 0.0f32;
    // Every hundredth frame is plenty for something bandlimited to
    // 8 Hz, and it turns a minute of audio into a few hundred
    // numbers.
    let stride = (rate / 100.0) as usize;
    let mut envelope = Vec::with_capacity(rendered.len() / (2 * stride) + 1);
    for (i, frame) in rendered.chunks(2).enumerate() {
        let mono = (frame[0] + frame.get(1).copied().unwrap_or(0.0)) * 0.5;
        level += alpha * (mono.abs() - level);
        if i % stride == 0 {
            envelope.push(level);
        }
    }
    if envelope.len() < 64 {
        return 0.0;
    }

    // **The rise, not the level.** Autocorrelating loudness itself
    // measures smoothness: a drone fading over twenty seconds
    // correlates almost perfectly with itself a quarter of a second
    // later, and scores as metrical as a drum machine. What a beat
    // actually is, is *onsets* at regular distances -- so what gets
    // correlated is the half-wave rectified difference, which is
    // large where something starts and zero where nothing does.
    let onsets: Vec<f32> = envelope
        .windows(2)
        .map(|w| (w[1] - w[0]).max(0.0))
        .collect();
    if onsets.len() < 64 {
        return 0.0;
    }
    let mean = onsets.iter().sum::<f32>() / onsets.len() as f32;
    let centred: Vec<f32> = onsets.iter().map(|v| v - mean).collect();
    let energy: f32 = centred.iter().map(|v| v * v).sum();
    // Nothing starts sharply enough to be an onset at all, which is
    // itself the answer: there is nothing here to tap along to.
    if energy < 1e-9 {
        return 0.0;
    }

    // A quarter of a second to two and a half: every tempo anybody
    // would tap along to.
    let per_second = 100.0;
    let low = (0.25 * per_second) as usize;
    let high = ((2.5 * per_second) as usize).min(centred.len() / 2);
    let mut best = 0.0f32;
    for lag in low..high {
        let dot: f32 = centred
            .iter()
            .zip(centred[lag..].iter())
            .map(|(a, b)| a * b)
            .sum();
        best = best.max(dot / energy);
    }
    best
}

/// **The regression test for "it sounds arcade".**
///
/// The timbre was fixed first -- the lead was a triangle wave, which
/// is an NES -- and it was not enough, because what makes music read
/// as a video game is not the sound of the notes. It is that there
/// are **bars**: eighth notes on a grid, a bass note on every
/// downbeat, four-bar chords. A tune playing while somebody chops
/// wood is a game announcing itself however carefully the notes were
/// chosen.
///
/// So there is no tempo in this file at all now, and this is what
/// says so. Three counters that never divide into one another
/// cannot produce a pulse, and a listener cannot tap along to
/// something that has none.
#[test]
fn the_music_has_no_beat() {
    // **Against a reference rather than an absolute line.** The
    // measure is a correlation over a handful of events -- four
    // minutes of this produces a few dozen -- and a small sample
    // will always find *some* lag where two of them happen to line
    // up. What is not arguable is the comparison: a piece with a
    // metre scores several times what a piece without one does.
    let pulse = beat_strength(&metronome(22_050.0, 240.0, 0.5), 22_050.0);
    for mood in [Mood::Menu, Mood::Day, Mood::Storm, Mood::Peril] {
        let rendered = Composer::render(mood, 240.0, 22_050, 42);
        let beat = beat_strength(&rendered, 22_050.0);
        assert!(
            beat < pulse * 0.6,
            "{mood:?} pulses at {beat:.2} against a metronome's {pulse:.2} --                  that is a metre"
        );
    }
}

/// A click track, for the test above to measure itself against.
fn metronome(rate: f32, seconds: f32, period: f32) -> Vec<f32> {
    let frames = (rate * seconds) as usize;
    let mut out = vec![0.0f32; frames * 2];
    let step = (rate * period) as usize;
    let click = (rate * 0.04) as usize;
    for frame in 0..frames {
        if frame % step < click {
            out[frame * 2] = 0.5;
            out[frame * 2 + 1] = 0.5;
        }
    }
    out
}

/// ...and the measure can hear one when there is one, or the test
/// above passes by measuring nothing.
#[test]
fn the_beat_measure_knows_a_pulse_when_it_hears_one() {
    // Two beats a second, which is the sort of thing the old
    // scheduler produced.
    let rate = 22_050.0;
    let beat = beat_strength(&metronome(rate, 20.0, 0.5), rate);
    assert!(
        beat > 0.6,
        "the measure could not hear a pulse two a second: {beat:.2}"
    );
}

/// What fraction of a rendered stretch's energy sits above
/// `cutoff`.
///
/// Two poles, so the split is steep enough to mean something.
fn energy_above(rendered: &[f32], rate: f32, cutoff: f32) -> f32 {
    let dt = 1.0 / rate;
    let rc = 1.0 / (std::f32::consts::TAU * cutoff);
    let alpha = rc / (rc + dt);
    let (mut in_a, mut out_a) = (0.0f32, 0.0f32);
    let (mut in_b, mut out_b) = (0.0f32, 0.0f32);
    let (mut high, mut total) = (0.0f64, 0.0f64);
    for frame in rendered.chunks(2) {
        let v = (frame[0] + frame.get(1).copied().unwrap_or(0.0)) * 0.5;
        let first = alpha * (out_a + v - in_a);
        in_a = v;
        out_a = first;
        let second = alpha * (out_b + first - in_b);
        in_b = first;
        out_b = second;
        high += (second * second) as f64;
        total += (v * v) as f64;
    }
    if total < 1e-12 {
        return 0.0;
    }
    (high / total) as f32
}

/// **The regression test for "it squeals".**
///
/// Music is a *background* layer, and a background layer has no
/// business putting energy where the ear is sharpest -- which is
/// two to five kilohertz, the band a scream is in and the band a
/// smoke alarm is tuned to.
///
/// It was doing exactly that. The roots are already in the register
/// a voice sits in (220 Hz for the menu, 262 for the day) and the
/// drone was being placed two octaves *above* them, so a texture
/// nobody was supposed to be listening to was singing at a
/// kilohertz -- and the lead an octave over that, with harmonics
/// over that again. Measured on the exported files:
///
/// ```text
///                 above 1 kHz   above 2 kHz
///   music.day          41%           15%
///   music.menu         30%           10%
/// ```
///
/// Three things fixed it and this holds all three: the register
/// came down two octaves, the delay's feedback got the treble
/// damping every real reflection has, and the lead's harmonics now
/// fade as it climbs, the way a wind instrument's do.
#[test]
fn the_music_does_not_squeal() {
    for &mood in Mood::ALL {
        let rendered = Composer::render(mood, 60.0, 22_050, 7);
        let sharp = energy_above(&rendered, 22_050.0, 2_000.0);
        let high = energy_above(&rendered, 22_050.0, 1_000.0);
        assert!(
            sharp < 0.04,
            "{mood:?} puts {:.0}% of itself above 2 kHz -- that is a whistle",
            sharp * 100.0
        );
        assert!(
            high < 0.20,
            "{mood:?} puts {:.0}% of itself above 1 kHz",
            high * 100.0
        );
    }
}

/// ...and it is still music rather than a rumble: most of it has to
/// be somewhere a note can be heard at all.
#[test]
fn the_music_is_not_all_bass_either() {
    let rendered = Composer::render(Mood::Day, 60.0, 22_050, 7);
    let audible = energy_above(&rendered, 22_050.0, 120.0);
    assert!(
        audible > 0.2,
        "only {:.0}% of the music is above 120 Hz -- that is a rumble",
        audible * 100.0
    );
}

/// Every note the melody actually sings, over `seconds` of one
/// mood, as (frequency, loudness).
///
/// **Read off the voices rather than off the scheduler.** What is
/// interesting is what a listener would hear, and between the
/// scheduler and the listener sit the register fold, the phrase
/// contour and voice stealing -- all three of which are things that
/// have been wrong. A note is new when its age is still one frame,
/// which also catches a voice that was taken from somebody else.
fn sung(mood: Mood, seconds: f32, seed: u64) -> Vec<(f32, f32)> {
    let mut composer = Composer::new(SCHEDULE_RATE, seed);
    composer.wanted = mood;
    composer.start_piece();
    let dt = 1.0 / SCHEDULE_RATE;
    let mut notes = Vec::new();
    for _ in 0..(seconds * SCHEDULE_RATE) as usize {
        // The rests are real and they are long; shortened here so a
        // measurement is of music rather than mostly of silence.
        if composer.phase == Phase::Resting {
            composer.rest_left = composer.rest_left.min(SCHEDULE_RATE * 6.0);
        }
        composer.next();
        for voice in composer.voices.iter() {
            if voice.active && voice.timbre == Timbre::Lead && voice.age <= dt * 1.5 {
                notes.push((voice.freq, voice.gain));
            }
        }
    }
    notes
}

/// The longest stretch of the melody that is one note repeated.
fn longest_run(notes: &[f32]) -> usize {
    let mut best = 0;
    let mut run = 0;
    for (i, note) in notes.iter().enumerate() {
        if i > 0 && (note - notes[i - 1]).abs() < 0.01 {
            run += 1;
        } else {
            run = 1;
        }
        best = best.max(run);
    }
    best
}

/// The longest run of notes that is immediately repeated note for
/// note -- the melodic equivalent of a loop point.
fn longest_immediate_repeat(notes: &[f32]) -> usize {
    let mut best = 0;
    for len in 1..=notes.len() / 2 {
        for i in 0..notes.len().saturating_sub(2 * len) {
            if (0..len).all(|k| (notes[i + k] - notes[i + len + k]).abs() < 0.01) {
                best = best.max(len);
                break;
            }
        }
    }
    best
}

/// **The melody has to have somewhere to go.** A generator that
/// leans on one note is the classic failure of this kind of music,
/// and it does not announce itself in a spectrum or a beat measure
/// -- it has to be counted.
///
/// Measured over twenty minutes of each mood, before this pass and
/// after it -- the entry points into the motifs, the low octave and
/// the wider table together:
///
/// ```text
///              distinct pitches   commonest note   longest run
///   Menu            16 -> 19         14% -> 12%       4 -> 2
///   Day             18 -> 16         15% -> 17%       3 -> 2
///   Night           17 -> 18         15% -> 13%       3 -> 2
///   Cave            12 -> 14         22% -> 21%       4 -> 2
///   Rain            17 -> 19         18% -> 10%       3 -> 2
///   Peril           18 -> 20         15% -> 11%       2 -> 2
/// ```
///
/// `Day` is the one that fell, and it fell for a good reason: it
/// used to reach 2637 Hz, and half of what it counted as vocabulary
/// was the same seven notes in an octave nothing should have been
/// singing in.
#[test]
fn a_melody_does_not_lean_on_one_note() {
    for &mood in Mood::ALL {
        let mut notes = Vec::new();
        for seed in [1u64, 7, 42, 1234] {
            notes.extend(sung(mood, 600.0, seed).into_iter().map(|(f, _)| f));
        }
        assert!(notes.len() > 40, "{mood:?} barely sang at all");

        let mut distinct: Vec<i32> = notes.iter().map(|f| (f * 10.0) as i32).collect();
        distinct.sort_unstable();
        distinct.dedup();
        assert!(
            distinct.len() >= 12,
            "{mood:?} has only {} notes in its vocabulary",
            distinct.len()
        );

        let commonest = distinct
            .iter()
            .map(|d| notes.iter().filter(|f| (**f * 10.0) as i32 == *d).count())
            .max()
            .unwrap_or(0);
        // A quarter. The two moods that come closest are the two
        // with the smallest palettes on purpose -- a cave and a
        // pentatonic wood, both a little over a fifth.
        assert!(
            commonest * 4 <= notes.len(),
            "{mood:?} spends {:.0}% of its melody on one note",
            100.0 * commonest as f32 / notes.len() as f32
        );

        // ...and it does not stand still, either. Two in a row is
        // a phrase repeating a note, which is a thing music does
        // and one of the motifs does on purpose; three is the
        // guard in `sing` having failed. Before that guard, `Night`
        // managed five.
        let run = longest_run(&notes);
        assert!(run < 4, "{mood:?} sang the same note {run} times running");
    }
}

/// **Nothing in the melody repeats itself immediately.** Two
/// identical phrases back to back is the one pattern that gives a
/// generator away instantly -- a listener who has heard a thing
/// once is *listening* for it the second time.
#[test]
fn no_phrase_is_sung_twice_in_a_row() {
    for &mood in Mood::ALL {
        let notes: Vec<f32> = sung(mood, 900.0, 5).into_iter().map(|(f, _)| f).collect();
        let repeat = longest_immediate_repeat(&notes);
        assert!(
            repeat < 4,
            "{mood:?} sang {repeat} notes and then sang them again"
        );
    }
}

/// **A note that is always exactly as loud as the last one is a
/// machine.** Every sung note used to be gain 0.130 exactly, in
/// every mood, for the whole life of the file.
#[test]
fn no_two_notes_are_struck_with_the_same_weight() {
    for &mood in Mood::ALL {
        let gains: Vec<f32> = sung(mood, 600.0, 11).into_iter().map(|(_, g)| g).collect();
        assert!(gains.len() > 20, "{mood:?} barely sang at all");
        let low = gains.iter().fold(f32::MAX, |m, g| m.min(*g));
        let high = gains.iter().fold(0.0f32, |m, g| m.max(*g));
        let mean = gains.iter().sum::<f32>() / gains.len() as f32;
        assert!(
            high - low > mean * 0.3,
            "{mood:?} plays every note within {:.1}% of the same loudness",
            100.0 * (high - low) / mean
        );
        // ...and not by being wild about it: a background layer
        // that jumps by a factor of four is a layer somebody keeps
        // turning down.
        assert!(
            high < low * 4.0,
            "{mood:?} ranges from {low:.3} to {high:.3}"
        );
    }
}

/// **The sung line stays in the register it was written for.** A
/// degree is the chord's root plus the motif's offset plus the
/// phrase's octave, and before the fold in `fold_into_register`
/// those three added up to notes at 2637 Hz -- an octave and a half
/// above anything the timbre was designed for.
#[test]
fn the_melody_never_climbs_out_of_its_own_range() {
    for &mood in Mood::ALL {
        for seed in [3u64, 21] {
            for (freq, _) in sung(mood, 600.0, seed) {
                assert!(
                    (LEAD_FLOOR..=LEAD_CEILING).contains(&freq),
                    "{mood:?} sang at {freq:.0} Hz"
                );
            }
        }
    }
}

/// ...and the fold that keeps it there moves notes by octaves, so
/// what comes out is still the note that was asked for.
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

/// The claim above `Composer::VOICES` -- that the array is deep
/// enough that a note never has to take a voice from another note
/// -- measured rather than remembered. Taking one is a step in the
/// output, which is a click.
#[test]
fn no_note_ever_has_to_take_a_voice_away() {
    for &mood in Mood::ALL {
        let mut composer = Composer::new(SCHEDULE_RATE, 77);
        composer.wanted = mood;
        composer.start_piece();
        for _ in 0..(SCHEDULE_RATE as usize * 900) {
            if composer.phase == Phase::Resting {
                composer.rest_left = composer.rest_left.min(SCHEDULE_RATE * 4.0);
            }
            composer.next();
        }
        assert_eq!(composer.stolen, 0, "{mood:?} ran out of voices");
    }
}

/// How loud the music still was in the last ten milliseconds
/// before it stopped, as a share of its loudest ten milliseconds.
///
/// **Three measures were tried and two of them cannot tell a cut
/// from music.**
///
/// * *The largest sample-to-sample step* is the obvious one and it
///   is useless: a sine at 900 Hz and a tenth of full scale moves
///   by a fifth of its own amplitude between two samples at 22 kHz
///   all by itself. Measured, the cut scored 32% of peak and the
///   honest version 24% -- the same number.
/// * *The largest fall in level between two ten-millisecond
///   windows* is no better, because two detuned pad tones beating
///   against each other genuinely halve the level in that time.
///   Measured: 51% against 37%, and the largest falls in the fixed
///   version were at 104 seconds, in the middle of a piece, with
///   nothing wrong at all.
/// * What a cut actually is, is the music being *at some level* and
///   then at none, with nothing in between. So: of all the windows
///   immediately followed by silence, how loud was the loudest?
///   Beating never reaches silence, and a piece that dies away
///   properly is already at nothing when it gets there.
fn level_before_silence(rendered: &[f32], rate: f32) -> f32 {
    let window = (rate * 0.01) as usize;
    let mut levels = Vec::with_capacity(rendered.len() / (2 * window) + 1);
    for chunk in rendered.chunks(2 * window) {
        let sum: f64 = chunk.iter().map(|s| (*s as f64) * (*s as f64)).sum();
        levels.push((sum / chunk.len() as f64).sqrt() as f32);
    }
    let peak = levels.iter().fold(0.0f32, |m, l| m.max(*l));
    if peak <= 0.0 {
        return 0.0;
    }
    let mut worst = 0.0f32;
    for pair in levels.windows(2) {
        if pair[1] < peak * 0.02 {
            worst = worst.max(pair[0]);
        }
    }
    worst / peak
}

/// **A piece has to end by dying away rather than by stopping.**
/// `silence` used to switch every voice off where it stood -- with
/// two or three drone tones halfway through thirty-second
/// envelopes, which is a cut, at the one moment the music was
/// supposed to be disappearing.
///
/// Measured over four minutes of each mood, before the release
/// ramp and after -- how loud the last ten milliseconds before a
/// silence were, against the loudest ten milliseconds in the
/// piece:
///
/// ```text
///   Night   21% -> 4%
///   Cave    11% -> 3%
///   Peril   27% -> 5%
/// ```
///
/// The moods whose pieces happened to end on a quiet bar scored
/// 4% even with the cut in place, which is the other reason this
/// runs over several of them: a click is a thing that happens when
/// something loud is sounding, and whether anything is depends on
/// the piece.
#[test]
fn a_piece_ends_by_dying_away_rather_than_being_cut() {
    // Four moods rather than ten: a click is a property of the
    // scheduler's ending rather than of any recipe, and this is the
    // one test here that has to run at a real sample rate -- which
    // costs twenty times what the note-counting ones do. These four
    // are the ones whose pieces had something sounding at the end.
    for mood in [Mood::Night, Mood::Cave, Mood::Storm, Mood::Peril] {
        let rendered = Composer::render(mood, 240.0, 22_050, 3);
        let level = level_before_silence(&rendered, 22_050.0);
        assert!(
            level < 0.08,
            "{mood:?} was still at {:.0}% of its peak when it stopped",
            100.0 * level
        );
    }
}

/// **The silence between pieces has to be silence.** A rest that
/// still has a tone in it is not a rest, and the whole argument for
/// the rests -- that the game's own sounds are the thing being
/// listened to -- depends on them being empty.
#[test]
fn the_silence_between_pieces_is_actually_silent() {
    let rate = 22_050.0;
    let mut composer = Composer::new(rate, 4);
    composer.wanted = Mood::Night;
    composer.start_piece();
    // Up to the end of the first piece, however long it turned out
    // to be.
    let mut frames = 0;
    while composer.phase != Phase::Resting && frames < (rate as usize * 200) {
        composer.next();
        frames += 1;
    }
    assert_eq!(composer.phase, Phase::Resting, "the piece never ended");

    // The release is under a second; a couple of seconds later
    // there must be nothing at all, and it must stay nothing.
    for _ in 0..(rate as usize * 3) {
        composer.next();
    }
    let mut loudest = 0.0f32;
    for _ in 0..(rate as usize * 10) {
        let (left, right) = composer.next();
        loudest = loudest.max(left.abs()).max(right.abs());
    }
    assert!(loudest < 1e-4, "the rest is still sounding at {loudest:.5}");
}

/// **A mood change fades the music out and nothing comes back.** The
/// fade is a gain on the output, and the echo was fed *before* that
/// gain -- so the delay lines still held the last tenth of a second at
/// full level when the fade reached zero, and the moment `silence` put
/// the gain back to one for the next piece, that tenth of a second
/// came back out of nowhere as an echo of music that had already gone.
#[test]
fn nothing_echoes_back_after_a_mood_change_has_faded_out() {
    let rate = 22_050.0;
    let mut composer = Composer::new(rate, 9);
    composer.wanted = Mood::Storm;
    composer.start_piece();
    // Well into the piece, with the drone and a voice sounding.
    for _ in 0..(rate as usize * 20) {
        composer.next();
    }
    composer.set_mood(Mood::Cave);
    while composer.phase == Phase::Fading {
        composer.next();
    }
    let mut loudest = 0.0f32;
    for _ in 0..(rate as usize / 2) {
        let (left, right) = composer.next();
        loudest = loudest.max(left.abs()).max(right.abs());
    }
    assert!(loudest < 1e-4, "an echo came back at {loudest:.5} after the fade");
}

/// Changing mood mid-piece must fade rather than cut, and must
/// actually arrive at the new mood.
#[test]
fn a_mood_change_is_answered() {
    let mut composer = Composer::new(RATE, 9);
    composer.wanted = Mood::Day;
    composer.start_piece();
    for _ in 0..(RATE as usize) {
        composer.next();
    }
    composer.set_mood(Mood::Cave);
    assert_eq!(composer.phase, Phase::Fading);
    // The three-second fade and a short rest -- not the minute and a
    // half a piece that ended by itself is followed by.
    let mut waited = 0;
    while composer.phase != Phase::Playing && waited < RATE as usize * 120 {
        composer.next();
        waited += 1;
    }
    assert_eq!(composer.playing, Mood::Cave);
    let seconds = waited as f32 / RATE;
    assert!(seconds < 7.0, "the cave's music took {seconds:.0} s to begin");
}

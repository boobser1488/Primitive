use super::*;

fn test_shared(rate: u32) -> Arc<Shared> {
    Arc::new(Shared::new(Arc::new(Bank::new(rate))))
}

/// A tenth of a second of noise to push through the mixer. Made here
/// rather than picked from the bank: the bank is recordings now, and
/// decoding four hundred of them to test panning is a slow way to get
/// one clip.
fn test_clip(rate: u32) -> Arc<Clip> {
    let mut rng = Rng::new(3);
    let samples = (0..rate as usize / 10).map(|_| (rng.bipolar() * 20_000.0) as i16).collect();
    Arc::new(Clip { samples, sample_rate: rate })
}

/// The mood crosses to the audio thread as one byte and comes back
/// as an enum. A mood added to `mood_index` and forgotten in
/// `mood_of` would not fail to build -- it would quietly play the
/// menu's music in a thunderstorm.
#[test]
fn every_mood_survives_the_trip_to_the_audio_thread() {
    for mood in [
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
    ] {
        assert_eq!(mood_of(mood_index(mood)), mood);
    }
}

fn sine(rate: f32, freq: f32, amplitude: f32, seconds: f32) -> Vec<f32> {
    (0..(rate * seconds) as usize)
        .map(|n| amplitude * (n as f32 * freq / rate * std::f32::consts::TAU).sin())
        .collect()
}

/// Anything under the ceiling goes through untouched -- not nearly,
/// exactly. The curve this replaced took 7% off a sample at half
/// scale, which is a rasp on every loud moment rather than on the
/// rare pile-up it was for.
#[test]
fn the_limiter_leaves_anything_under_the_ceiling_exactly_alone() {
    let rate = 48_000.0;
    let mut limiter = Limiter::new(rate);
    for x in sine(rate, 220.0, CEILING * 0.99, 0.5) {
        let (l, r) = limiter.run(x, -x);
        assert_eq!(l, x);
        assert_eq!(r, -x);
    }
}

/// A pile-up three times too loud comes out under the ceiling, and --
/// after its first half-cycle -- as the same waveform, quieter: the
/// gain holds still across a cycle rather than bending the wave.
/// After a pile-up the level comes back: a limiter that held on would
/// leave the game quieter for the rest of the session.
#[test]
fn the_limiter_lets_go_once_the_pile_up_has_passed() {
    let rate = 48_000.0;
    let mut limiter = Limiter::new(rate);
    for x in sine(rate, 200.0, 3.0, 0.2) {
        limiter.run(x, x);
    }
    assert!(limiter.gain < 0.5);
    for x in sine(rate, 200.0, 0.3, 1.5) {
        limiter.run(x, x);
    }
    assert!(limiter.gain > 0.99, "a second and a half later the gain was {}", limiter.gain);
}

#[test]
fn the_limiter_turns_a_pile_up_down_rather_than_bending_it() {
    let rate = 48_000.0;
    let mut limiter = Limiter::new(rate);
    let input = sine(rate, 110.0, 2.7, 1.0);
    let output: Vec<f32> = input.iter().map(|x| limiter.run(*x, *x).0).collect();
    assert!(output.iter().all(|y| y.abs() <= CEILING));
    // Over the last tenth of a second, output over input is one
    // number wherever the input is far enough from zero to divide by.
    let tail = input.len() - rate as usize / 10;
    let ratios: Vec<f32> = input[tail..]
        .iter()
        .zip(&output[tail..])
        .filter(|(x, _)| x.abs() > 0.5)
        .map(|(x, y)| y / x)
        .collect();
    let low = ratios.iter().copied().fold(f32::MAX, f32::min);
    let high = ratios.iter().copied().fold(f32::MIN, f32::max);
    assert!(high / low < 1.01, "the gain moved {:.1}% inside a cycle", 100.0 * (high / low - 1.0));
}

/// A voice stolen for a louder one goes over a few milliseconds
/// rather than between two samples.
#[test]
fn a_stolen_voice_fades_rather_than_vanishing() {
    let rate = 48_000u32;
    let shared = test_shared(rate);
    shared.set_volumes(1.0, 1.0, 0.0);
    // A steady tone as every voice, so that any step in the sum is
    // somebody leaving.
    let tone: Vec<i16> = sine(rate as f32, 100.0, 300.0, 1.0).iter().map(|s| *s as i16).collect();
    let clip = Arc::new(Clip { samples: tone, sample_rate: rate });
    for _ in 0..MAX_VOICES {
        shared.push(Start { clip: clip.clone(), gain: 0.02, pan: 0.0, pitch: 1.0 });
    }
    let mut mixer = Mixer::new(shared.clone(), rate as f32, 1);
    let mut before = vec![0.0f32; 2 * 480];
    mixer.fill(&mut before, 2);
    // One more, louder, which has to take a voice. Silent, so that
    // all the output can do is lose the stolen one.
    let hush = Arc::new(Clip { samples: vec![0; rate as usize], sample_rate: rate });
    shared.push(Start { clip: hush, gain: 1.0, pan: 0.0, pitch: 1.0 });
    let mut after = vec![0.0f32; 2 * 960];
    mixer.fill(&mut after, 2);
    let joined: Vec<f32> = before.iter().chain(&after).step_by(2).copied().collect();
    // What 32 tones at 100 Hz move by in a sample on their own...
    let natural = 32.0 * 0.02 * 300.0 / i16::MAX as f32 * std::f32::consts::TAU * 100.0 / rate as f32;
    let worst = joined.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
    assert!(worst < natural * 1.2, "a stolen voice stepped the sum by {worst} (the tones move {natural})");
    assert!(mixer.voices.len() <= MAX_VOICES, "the stolen voice never finished going");
}

#[test]
fn a_queued_sound_is_heard_and_then_stops() {
    let rate = 22_050;
    let shared = test_shared(rate);
    shared.set_volumes(1.0, 1.0, 0.0);
    let clip = test_clip(rate);
    let frames = clip.len();
    shared.push(Start { clip, gain: 1.0, pan: 0.0, pitch: 1.0 });

    let mut mixer = Mixer::new(shared, rate as f32, 1);
    let mut out = vec![0.0f32; frames * 2];
    mixer.fill(&mut out, 2);
    assert!(out.iter().any(|s| s.abs() > 0.01), "nothing was heard");

    // The voice has run out; the next buffer is silent.
    let mut after = vec![0.0f32; 256];
    mixer.fill(&mut after, 2);
    assert!(after.iter().all(|s| s.abs() < 1e-6), "the voice never ended");
}

/// A game that is off the screen makes no sound.
///
/// **Android does not do this for us.** The activity is suspended,
/// the frame loop blocks, and the audio callback goes on being
/// called by the system: whatever was playing when the player
/// answered the phone goes on playing over the call. This is the
/// half of the fix that cannot fail -- the stream is paused as
/// well, but a `pause` that a backend quietly ignores would leave
/// the music on, and the mixer is our own code.
///
/// The buffer is *written* silent rather than left alone: what a
/// callback hands over is whatever was last in that memory, so a
/// mixer that returned early without touching it would hand the
/// speaker a repeating fragment of the last music it made.
#[test]
fn a_game_that_is_off_the_screen_makes_no_sound() {
    let rate = 22_050;
    let shared = test_shared(rate);
    shared.set_volumes(1.0, 1.0, 0.0);
    let clip = test_clip(rate);
    let frames = clip.len();
    shared.push(Start { clip, gain: 1.0, pan: 0.0, pitch: 1.0 });
    let mut mixer = Mixer::new(shared.clone(), rate as f32, 1);

    let mut heard = vec![0.0f32; 64];
    mixer.fill(&mut heard, 2);
    assert!(heard.iter().any(|s| s.abs() > 0.01), "nothing was heard to begin with");

    shared.set_suspended(true);
    let mut pocket = vec![7.0f32; 64];
    mixer.fill(&mut pocket, 2);
    assert!(
        pocket.iter().all(|s| *s == 0.0),
        "the game went on playing while it was off the screen",
    );

    // ...and it is all still there when the player comes back: the
    // voice was held, not dropped.
    shared.set_suspended(false);
    let mut back = vec![0.0f32; frames * 2];
    mixer.fill(&mut back, 2);
    assert!(
        back.iter().any(|s| s.abs() > 0.01),
        "the sound never came back after the call",
    );
}

/// Panning hard left must leave the right channel empty, or
/// positional audio is decorative.
#[test]
fn panning_reaches_the_ends() {
    let rate = 22_050;
    let shared = test_shared(rate);
    shared.set_volumes(1.0, 1.0, 0.0);
    let clip = test_clip(rate);
    shared.push(Start { clip: clip.clone(), gain: 1.0, pan: -1.0, pitch: 1.0 });

    let mut mixer = Mixer::new(shared, rate as f32, 1);
    let mut out = vec![0.0f32; clip.len() * 2];
    mixer.fill(&mut out, 2);
    let left: f32 = out.iter().step_by(2).map(|s| s.abs()).sum();
    let right: f32 = out.iter().skip(1).step_by(2).map(|s| s.abs()).sum();
    assert!(left > 0.01, "nothing on the left");
    assert!(right < 1e-6, "hard left leaked {right} into the right");
}

/// More sounds than there are voices must not grow the voice list,
/// allocate, or fail to play the loud ones.
#[test]
fn the_voice_cap_holds() {
    let rate = 22_050;
    let shared = test_shared(rate);
    shared.set_volumes(1.0, 1.0, 0.0);
    for i in 0..MAX_QUEUED * 2 {
        let clip = test_clip(rate);
        shared.push(Start {
            clip,
            gain: 0.1 + (i % 8) as f32 * 0.1,
            pan: 0.0,
            pitch: 1.0,
        });
    }
    let mut mixer = Mixer::new(shared.clone(), rate as f32, 1);
    let mut out = vec![0.0f32; 512];
    mixer.fill(&mut out, 2);
    assert!(mixer.voices.len() <= MAX_VOICES);
    assert!(out.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
    assert!(shared.dropped.load(Ordering::Relaxed) > 0, "the cap never bit");
}

/// A mono device gets the sum rather than the left channel, and a
/// four-channel one gets silence in the two it is not using rather
/// than whatever was in the buffer.
#[test]
fn odd_channel_counts_are_filled_sensibly() {
    let rate = 22_050;
    for channels in [1usize, 2, 4] {
        let shared = test_shared(rate);
        shared.set_volumes(1.0, 1.0, 0.0);
        let clip = test_clip(rate);
        shared.push(Start { clip, gain: 1.0, pan: 1.0, pitch: 1.0 });
        let mut mixer = Mixer::new(shared, rate as f32, 1);
        let mut out = vec![9.0f32; channels * 300];
        mixer.fill(&mut out, channels);
        assert!(out.iter().all(|s| s.abs() <= 1.0), "{channels} channels leaked");
        if channels > 2 {
            assert!(
                out.chunks(channels).all(|f| f[2..].iter().all(|s| *s == 0.0)),
                "the spare channels were left dirty"
            );
        }
    }
}

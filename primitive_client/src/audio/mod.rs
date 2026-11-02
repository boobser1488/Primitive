//! Sound: everything the player hears, and nothing they see.
//!
//! The fifth layer, and the last one to arrive. Like [`crate::engine`]
//! it is a device and a pipeline in front of it; unlike the engine it
//! has almost no state, because a sound is a thing that happens rather
//! than a thing that is.
//!
//! **The machinery is Bad Engine's** (`bad_engine_audio`, which was most
//! of this folder): the device and its silent fallback, the mixer on the
//! audio thread, the composer and its thread, the underrun watch, thread
//! priority, Vorbis and WAV. The old paths the game still uses work --
//! `audio::mixer`, `audio::clip`, `audio::placement`, `audio::HEARING` are
//! that crate's, re-exported -- and everything that is *this game's*
//! sound stays here:
//!
//! | module   | what it owns                                          |
//! |----------|-------------------------------------------------------|
//! | `bank`   | every sound there is, and what material a block is     |
//! | `recorded` | which recording plays for which sound                |
//! | `music`  | the moods and the motifs the composer is handed        |
//! | `soundscape` | what the *game* sounds like: footsteps, ambience   |
//! | `clip`, `mixer` | the engine's, by their old paths     |
//!
//! ## Recorded effects, generated music
//!
//! **Every effect is a recording, and nothing is generated.** This used
//! to say "nothing is recorded"; then the recordings arrived one by one
//! over recipes that stayed as the floor; then the player ordered every
//! sound to be a CC0 recording and every recipe deleted, and it was. What
//! plays is about 4.6 MB of Vorbis compiled into the game (see `recorded`),
//! decoded once at startup. Every effect has a recording, and a test says
//! so; there is no silent list and no fallback recipe.
//!
//! The music is still generated one bar at a time while it plays (see
//! `music`). The order was about the sounds, and a composer that writes
//! as it plays never repeats where a loop always does.
//!
//! `hound` is what keeps it an open box: `--export-sounds` writes every
//! recording as the game decodes it, and a sample of each of the moods,
//! out as `.wav`, and anything dropped into `assets/sounds` is played
//! instead of the clip of the same name. Same story as `embedded` tells
//! about the textures, and the same rule at the bottom of it: **what is
//! built in is the fallback, and a file on disk wins.**
//!
//! ## Two threads, and the line between them
//!
//! The game thread decides *what* is heard and *from where*; the audio
//! thread decides what the speaker does about it. They share atomics and
//! one small queue, and nothing else. See `mixer` for why that boundary
//! is drawn exactly where it is.
//!
//! ## Failure is silence
//!
//! A machine with no sound card, a device that disappears when a headset
//! is unplugged, a driver that refuses the format -- all of them produce
//! one line on the console and a game that runs. [`Audio::silent`] is a
//! real, working object whose methods do nothing, so there is no
//! `Option<Audio>` threaded through the frame loop and no way to forget
//! to check it.

pub mod bank;
pub mod music;
pub mod recorded;
pub mod soundscape;
#[cfg(test)]
pub mod glitch;
#[cfg(test)]
pub mod scene;

pub use bad_engine_audio::{clip, mixer};
pub use bad_engine_audio::{placement, HEARING};
// What only the tests reach by the old path: the device bench reads the
// callback thread's priority back.
#[cfg(test)]
pub use bad_engine_audio::priority;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use bad_engine_audio::{Device, Speaker};
use glam::Vec3;

pub use bank::{Bank, Impact, Material, Sfx};
pub use music::Mood;
pub use soundscape::Soundscape;

/// The sound layer, as the rest of the client sees it: the engine's
/// [`Speaker`], and the game's bank of what it can play.
///
/// Cloneable-in-spirit but deliberately not `Clone`: the stream must be
/// dropped exactly once, on the thread that made it, and there is
/// exactly one of these.
pub struct Audio {
    speaker: Speaker,
    /// `None` exactly when the speaker is silent -- there is nothing to
    /// pick a clip for.
    bank: Option<Arc<Bank>>,
    /// Every effect asked for, in order -- kept only under test, where the
    /// scenario runner (`crate::scenario`) asserts on what a player would
    /// have *heard*. A silent `Audio` has no mixer to ask, and a sound
    /// that is never requested is exactly the bug a scenario is for: the
    /// chest that opens without a creak because the arm that plays it was
    /// never reached.
    #[cfg(test)]
    pub heard: std::sync::Mutex<Vec<Sfx>>,
    /// ...and with how loud, from where and at what pitch, as the mixer
    /// would have been handed it -- what `scene` renders a place from.
    /// The listener is kept beside it, because a silent `Audio` has no
    /// mixer to keep it and a sound placed in the world is placed against
    /// it.
    #[cfg(test)]
    pub played: std::sync::Mutex<Vec<Played>>,
    #[cfg(test)]
    ears: std::sync::Mutex<(glam::DVec3, Vec3)>,
}

/// One effect as it would have reached the mixer. Test-only: see
/// `Audio::played`.
#[cfg(test)]
#[derive(Debug, Clone, Copy)]
pub struct Played {
    pub sfx: Sfx,
    pub gain: f32,
    pub pan: f32,
    pub pitch: f32,
}

impl Audio {
    /// What the bank holds, in bytes: a resource pack's clips and the
    /// decoded recordings -- or `None` for a silent game, which has no bank.
    /// For the developer console's `mem`.
    pub fn bank_bytes(&self) -> Option<(usize, usize)> {
        self.bank.as_ref().map(|bank| (bank.bytes(), bank.recording_bytes()))
    }

    /// Opens the default output device and starts the mixer on it.
    ///
    /// Never fails: every error path ends in [`Audio::silent`] and a
    /// line on stderr. Sound is not worth refusing to start a game over,
    /// and a player whose headset is unplugged should get their world.
    pub fn start(assets_dir: &Path) -> Audio {
        match Self::try_start(assets_dir) {
            Ok(audio) => audio,
            Err(e) => {
                eprintln!("no sound: {e}");
                Audio::silent()
            }
        }
    }

    /// An `Audio` that does nothing, for a machine with no output.
    pub fn silent() -> Audio {
        Audio {
            speaker: Speaker::silent(),
            bank: None,
            #[cfg(test)]
            heard: Default::default(),
            #[cfg(test)]
            played: Default::default(),
            #[cfg(test)]
            ears: std::sync::Mutex::new((glam::DVec3::ZERO, Vec3::X)),
        }
    }

    fn try_start(assets_dir: &Path) -> Result<Audio, String> {
        let device = Device::default_output()?;
        let rate = device.sample_rate;

        // Made for the device's rate, so every recording is resampled once
        // on the way in and never on the way to the speaker.
        let started = std::time::Instant::now();
        let mut bank = Bank::new(rate);
        bank.load_overrides(&assets_dir.join(bank::SOUNDS_DIR));
        let overridden = bank.overridden;
        let clips = bank.clip_count();
        let bytes = bank.bytes();
        let seconds = bank.seconds();
        let bank = Arc::new(bank);

        // The recordings, on their own thread -- see `Bank::load_recordings`
        // for why they are not decoded here. If the thread cannot even be
        // started the game is silent apart from the music and a resource
        // pack's files, which is a quiet game and not a broken one.
        {
            let bank = bank.clone();
            let assets_dir = assets_dir.to_path_buf();
            let spawned = std::thread::Builder::new()
                .name("sound recordings".to_string())
                .spawn(move || {
                    let started = std::time::Instant::now();
                    bank.load_recordings(&assets_dir);
                    println!(
                        "sound: {} of {} sounds recorded, decoded in {} ms",
                        bank.recorded(),
                        bank::all().len(),
                        started.elapsed().as_millis(),
                    );
                });
            if let Err(e) = spawned {
                eprintln!("sound recordings not loaded: {e}");
            }
        }

        let speaker = device.start(&music::BOOK)?;

        println!(
            "sound: {}, {rate} Hz, {} ch -- \
{clips} pack clips ({seconds:.0} s, {} KiB) read in {} ms{}",
            speaker.device_name,
            speaker.channels,
            bytes / 1024,
            started.elapsed().as_millis(),
            if overridden > 0 {
                format!(", {overridden} replaced from assets/sounds")
            } else {
                String::new()
            }
        );

        Ok(Audio {
            speaker,
            bank: Some(bank),
            #[cfg(test)]
            heard: Default::default(),
            #[cfg(test)]
            played: Default::default(),
            #[cfg(test)]
            ears: std::sync::Mutex::new((glam::DVec3::ZERO, Vec3::X)),
        })
    }

    /// The activity has gone off the screen, or come back -- see
    /// `Speaker::set_suspended` for why the sound has to be told, and why
    /// both the mixer and the stream are.
    pub fn set_suspended(&self, suspended: bool) {
        self.speaker.set_suspended(suspended);
    }

    /// Where the ears are. Called once a frame from the camera.
    pub fn set_listener(&self, position: glam::DVec3, right: Vec3) {
        #[cfg(test)]
        {
            *self.ears.lock().unwrap_or_else(|e| e.into_inner()) = (position, right);
        }
        self.speaker.set_listener(position, right);
    }

    /// The two sliders on the settings screen, as fractions.
    ///
    /// **The effects bus is at full and follows the master.** It was
    /// pinned at zero while the game was music-only. The effects are back,
    /// and until the settings screen grows a slider of its own the master
    /// sets the effects and the music slider sets the music relative to
    /// it -- so footsteps without music is possible and music without
    /// footsteps is not, which is what a third slider is for.
    pub fn set_volumes(&self, master: f32, music: f32) {
        self.speaker.set_volumes(master, 1.0, music);
    }

    /// Whether the player's head is under water, which muffles
    /// everything coming from the world.
    pub fn set_submerged(&self, submerged: bool) {
        self.speaker.set_submerged(submerged);
    }

    /// What the music should be about. Cheap to call every frame.
    pub fn set_mood(&self, mood: Mood) {
        self.speaker.set_mood(mood.index());
    }

    /// Plays a sound that is not anywhere: the interface, and anything
    /// that happens to the player themselves.
    ///
    /// These four are the one door every effect walks through. They were
    /// empty while the game was music-only -- the cut was made here rather
    /// than at the dozens of call sites -- and filling them is what brought
    /// every one of those call sites back at once.
    pub fn play(&self, sfx: Sfx) {
        self.play_flat(sfx, 1.0, 1.0);
    }

    /// The same, with a gain and a playback-rate multiplier.
    pub fn play_flat(&self, sfx: Sfx, gain: f32, pitch: f32) {
        #[cfg(test)]
        {
            self.heard.lock().unwrap_or_else(|e| e.into_inner()).push(sfx);
            self.played.lock().unwrap_or_else(|e| e.into_inner()).push(Played { sfx, gain, pan: 0.0, pitch });
        }
        self.voice(sfx, gain, 0.0, pitch);
    }

    /// Plays a sound at a place in the world, placed against where the
    /// listener was last put -- see [`placement`].
    pub fn play_at(&self, sfx: Sfx, at: glam::DVec3, gain: f32, pitch: f32) {
        #[cfg(test)]
        {
            self.heard.lock().unwrap_or_else(|e| e.into_inner()).push(sfx);
            let (ear, right) = *self.ears.lock().unwrap_or_else(|e| e.into_inner());
            let (distance_gain, pan) = placement((at - ear).as_vec3(), right);
            if distance_gain > 0.0 {
                self.played.lock().unwrap_or_else(|e| e.into_inner()).push(Played {
                    sfx,
                    gain: gain * distance_gain,
                    pan,
                    pitch,
                });
            }
        }
        let Some((ear, right)) = self.speaker.listener() else {
            return;
        };
        let (distance_gain, pan) = placement((at - ear).as_vec3(), right);
        if distance_gain <= 0.0 {
            return;
        }
        self.voice(sfx, gain * distance_gain, pan, pitch);
    }

    /// **A sound that carries further than the mixer's forty blocks**
    /// (`HEARING`): the whistle, heard out to `reach`. Placed against the
    /// listener as `play_at` places, by [`far_placement`].
    pub fn play_at_reach(&self, sfx: Sfx, at: glam::DVec3, reach: f32, gain: f32, pitch: f32) {
        #[cfg(test)]
        {
            self.heard.lock().unwrap_or_else(|e| e.into_inner()).push(sfx);
            let (ear, right) = *self.ears.lock().unwrap_or_else(|e| e.into_inner());
            let (distance_gain, pan) = far_placement((at - ear).as_vec3(), right, reach);
            if distance_gain > 0.0 {
                self.played.lock().unwrap_or_else(|e| e.into_inner()).push(Played {
                    sfx,
                    gain: gain * distance_gain,
                    pan,
                    pitch,
                });
            }
        }
        let Some((ear, right)) = self.speaker.listener() else {
            return;
        };
        let (distance_gain, pan) = far_placement((at - ear).as_vec3(), right, reach);
        if distance_gain <= 0.0 {
            return;
        }
        self.voice(sfx, gain * distance_gain, pan, pitch);
    }

    /// The block at `cell`, heard from its middle rather than its
    /// corner.
    pub fn play_at_block(&self, sfx: Sfx, cell: (i32, i32, i32), gain: f32, pitch: f32) {
        let middle = glam::DVec3::new(f64::from(cell.0) + 0.5, f64::from(cell.1) + 0.5, f64::from(cell.2) + 0.5);
        self.play_at(sfx, middle, gain, pitch);
    }

    /// Picks a variant, shakes it a little, and hands it to the mixer.
    ///
    /// **A small jitter on every sound, on top of whatever the caller
    /// asked for.** The soundscape already varies its footsteps; the
    /// interface, the chest and the eating did not, and five recordings
    /// of a click played at exactly the same pitch and level are five
    /// sounds the ear learns in a minute. Three per cent of pitch and
    /// eight of level is below what anybody hears as "a different sound"
    /// and above what they hear as "the same one".
    fn voice(&self, sfx: Sfx, gain: f32, pan: f32, pitch: f32) {
        let (Some(bank), Some(mut rng)) = (&self.bank, self.speaker.pick_rng()) else {
            return;
        };
        let Some(clip) = bank.pick(sfx, &mut rng) else {
            return;
        };
        let pitch = pitch * (1.0 + 0.03 * rng.bipolar());
        let gain = gain * (1.0 + 0.08 * rng.bipolar());
        self.speaker.push(mixer::Start { clip, gain, pan, pitch });
    }

    /// One line for the debug panel: what the game is playing through,
    /// and whether anything has been lost on the way -- see
    /// `Speaker::status`.
    pub fn status(&self) -> String {
        self.speaker.status()
    }
}

/// Writes every recording as the game decodes it, and a sample of each
/// mood, into `dir`.
///
/// The other half of the resource-pack story: what comes out here is
/// named exactly what the loader looks for, so the way to replace a
/// sound is to export, edit, and drop the file back in.
///
/// At 44.1 kHz rather than at whatever the machine's device runs at,
/// because this may well be run on a machine with no sound card at all,
/// and because 44.1 is what an audio editor expects.
pub fn export(dir: &Path, music_seconds: f32) -> std::io::Result<Vec<PathBuf>> {
    const RATE: u32 = 44_100;

    // The recordings are read from `assets` beside wherever this is run,
    // and from the copies compiled into the game where they are not there.
    let bank = Bank::new(RATE);
    bank.load_recordings(Path::new("assets"));
    let mut written = bank.export(dir)?;

    for (name, mood) in [
        ("music.menu", Mood::Menu),
        ("music.day", Mood::Day),
        ("music.night", Mood::Night),
        ("music.cave", Mood::Cave),
        ("music.rain", Mood::Rain),
        ("music.storm", Mood::Storm),
        ("music.sea", Mood::Sea),
        ("music.forest", Mood::Forest),
        ("music.hearth", Mood::Hearth),
        ("music.peril", Mood::Peril),
    ] {
        let path = dir.join(format!("{name}.wav"));
        let rendered = music::render(mood, music_seconds, RATE, 0x_A110_C0DE);
        bad_engine_audio::wav::write_stereo(&path, RATE, &rendered)?;
        written.push(path);
    }
    Ok(written)
}

/// **Where a far sound sits in the two ears, and how loud**: gain and pan
/// for a sound `offset` from the ear, heard out to `reach` blocks.
///
/// **Not `placement` with a longer reach.** That one is an inverse
/// distance from a metre (`NEAR`), right for a footstep and wrong for a
/// call: at a hundred blocks it is a hundredth, which is silence under the
/// wind, and a whistle across a valley is faint and plain. So the fall is
/// gentler -- the square root of the inverse distance from eight blocks --
/// and the taper to `reach` is softened the same way, so the edge of the
/// reach is quiet rather than a cliff. The pan is `placement`'s: the side
/// it came from, up to eight tenths, which is what the ear is asked.
pub fn far_placement(offset: glam::Vec3, right: glam::Vec3, reach: f32) -> (f32, f32) {
    let distance = offset.length();
    if !distance.is_finite() || distance >= reach || reach <= 0.0 {
        return (0.0, 0.0);
    }
    let falloff = (8.0 / distance.max(8.0)).sqrt();
    let taper = (1.0 - distance / reach).sqrt();
    let pan = if distance > 1e-3 {
        offset.dot(right.normalize_or_zero()) / distance * 0.8 * (distance / 1.5).min(1.0)
    } else {
        0.0
    };
    (falloff * taper, pan)
}

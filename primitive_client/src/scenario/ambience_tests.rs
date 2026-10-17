//! What a meadow, a wood and a cave sound like to a player standing in
//! them and walking through them -- the real soundscape, deciding in the
//! real client, rendered through the real mixer.
//!
//! **Why through a scenario.** "The wood roars" is a sum: the wind, the
//! leaves, every rustle of every body in a bush, every drip, laid over one
//! another by timers in four different places. A unit test of any one of
//! them says that one is fine; only the whole of it, as the frame loop
//! drives it, says what the ear gets.
//!
//! Each scene prints one line -- the bed standing still and the same
//! walking, in dB below full scale, beside the level of a footstep on bare
//! ground -- and, with `PRIMITIVE_SCENE_WAVS=<absolute dir>`, writes what
//! it heard as a WAV (`PRIMITIVE_SCENE_TAG` goes in front of the name, so
//! a before and an after can sit side by side).

use super::*;
use crate::audio::mixer::{Mixer, Shared, Start};
use crate::audio::{scene, Played};
use primitive_shared::types as t;
use std::sync::Arc;

const RATE: u32 = 44_100;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Place {
    /// Bare field: what a footstep is measured on.
    Field,
    /// Tall grass round the player, thirty blocks across.
    Meadow,
    /// Trees every four blocks under one canopy, bushes between them.
    Wood,
    /// A stone room with no way out to the sky.
    Cave,
}

/// One frame of the ear, as `frame::sound::update` gives it -- which the
/// scenario's own frame does not call, having no speaker.
///
/// No critters: the cicadas, the birds and the thaw read the country's
/// warmth from them, and those beds are measured on their own below the
/// scenario (`soundscape`'s tests). What is left is the weather, the
/// wind, the drips, the body and the animals.
fn hear(s: &mut Scenario, sky: &mut crate::engine::sky::Sky) {
    let days = s.server().world_days();
    sky.on_time_sync(days.rem_euclid(1.0), days);
    let weather = s.server().weather();
    let frame = crate::audio::soundscape::Frame {
        dt: FRAME,
        player: &s.player,
        camera: &s.camera,
        chunks: &s.chunks,
        sky,
        weather,
        snowing: false,
        health_fraction: 1.0,
        in_world: true,
        digging: None,
        swinging: false,
        held: None,
        landed: false,
    };
    s.soundscape.update(&s.audio, &frame);
    let heard = s.sim.heard();
    s.soundscape.wildlife(&s.audio, FRAME, &s.chunks, &heard, &[], &[], None);
}

/// Every effect the soundscape asked for over `seconds`, each with the
/// moment it was asked for.
fn listen(s: &mut Scenario, sky: &mut crate::engine::sky::Sky, seconds: f32) -> Vec<(f32, Played)> {
    s.audio.played.lock().unwrap_or_else(|e| e.into_inner()).clear();
    let frames = (seconds / FRAME).round() as usize;
    let mut heard = Vec::new();
    for n in 0..frames {
        s.frame();
        hear(s, sky);
        let t = n as f32 * FRAME;
        for played in s.audio.played.lock().unwrap_or_else(|e| e.into_inner()).drain(..) {
            heard.push((t, played));
        }
    }
    heard
}

/// The events played through the mixer, as interleaved stereo.
fn render(events: &[(f32, Played)], seconds: f32) -> Vec<f32> {
    let shared = Arc::new(Shared::new(Arc::new(scene::loaded_bank(RATE))));
    shared.set_volumes(1.0, 1.0, 0.0);
    let mut mixer = Mixer::new(shared.clone(), RATE as f32, 3);
    let block = (RATE as f32 * FRAME) as usize;
    let mut out = vec![0.0f32; 2 * block * (seconds / FRAME).round() as usize];
    let mut rng = crate::audio::clip::Rng::new(17);
    let mut next = 0;
    for (n, chunk) in out.chunks_mut(2 * block).enumerate() {
        let now = n as f32 * FRAME;
        while next < events.len() && events[next].0 <= now {
            let (_, p) = events[next];
            if let Some(clip) = shared.bank.pick(p.sfx, &mut rng) {
                shared.push(Start { clip, gain: p.gain, pan: p.pan, pitch: p.pitch });
            }
            next += 1;
        }
        mixer.fill(chunk, 2);
    }
    out
}

/// Places every cell and waits a while for them to arrive -- without
/// `Scenario::build`'s insistence that every last one does: a thousand
/// edits in one go lose a handful on the way to the client, and a wood
/// with a leaf missing sounds like a wood.
fn place_all(s: &mut Scenario, cells: &[((i32, i32, i32), BlockId)]) {
    // In batches, each waited for: a few thousand edits sent at once flood
    // the connection, and then half of them and the next teleport are lost.
    for batch in cells.chunks(120) {
        for &((x, y, z), block) in batch {
            s.server().place_block(x, y, z, block);
        }
        s.until(10.0, |s| batch.iter().all(|&((x, y, z), block)| s.chunks.block_at(x, y, z) == Some(block)));
    }
    let missing = cells.iter().filter(|&&((x, y, z), block)| s.chunks.block_at(x, y, z) != Some(block)).count();
    if missing > 0 {
        println!("[scene] {missing} of {} blocks never arrived", cells.len());
    }
}

/// A scene: the place built, the weather set, then `stand` seconds still
/// and `walk` seconds walking forward. Returns the two renders.
fn scene(place: Place, weather: &str, stand: f32, walk: f32) -> (Vec<f32>, Vec<f32>, Vec<(f32, Played)>) {
    let mut s = Scenario::new();
    let (x0, z0) = FIELD;
    let y = GROUND + 1;
    // Standing there first: a block placed in a chunk the client has not
    // loaded is never told to it.
    s.stand_at(feet_on(x0, z0));
    match place {
        Place::Field => {}
        Place::Meadow => {
            let mut cells = Vec::new();
            for x in x0 - 12..=x0 + 12 {
                for z in z0 - 12..=z0 + 30 {
                    cells.push(((x, y, z), t::BLOCK_ELEPHANT_GRASS));
                }
            }
            place_all(&mut s, &cells);
        },
        Place::Wood => {
            let mut cells = Vec::new();
            for dx in (-12..=12).step_by(4) {
                for dz in (-12..=28).step_by(4) {
                    // Trunks either side of the line the player walks.
                    let (x, z) = (x0 + dx + 2, z0 + dz);
                    for h in 0..5 {
                        cells.push(((x, y + h, z), t::BLOCK_LOG));
                    }
                    for lx in -2..=2 {
                        for lz in -2..=2 {
                            for ly in 4..7 {
                                if lx != 0 || lz != 0 || ly > 4 {
                                    cells.push(((x + lx, y + ly, z + lz), t::BLOCK_LEAVES));
                                }
                            }
                        }
                    }
                    cells.push(((x0 + dx, y, z + 2), t::BLOCK_BUSH_LEAVES));
                }
            }
            cells.sort_by_key(|c| c.0);
            cells.dedup_by_key(|c| c.0);
            place_all(&mut s, &cells);
        }
        Place::Cave => {
            // A shell: walls, roof and floor, four blocks of air inside.
            let mut cells = Vec::new();
            for x in x0 - 5..=x0 + 5 {
                for z in z0 - 5..=z0 + 5 {
                    for h in -1..=5 {
                        let inside = (x - x0).abs() < 5 && (z - z0).abs() < 5 && (0..5).contains(&h);
                        if !inside {
                            cells.push(((x, y + h, z), t::BLOCK_STONE));
                        }
                    }
                }
            }
            place_all(&mut s, &cells);
        }
    }
    s.server().console_command(&format!("/weather {weather}"));
    println!(
        "[scene] {weather}: wind {:.2}",
        primitive_shared::raft::wind(s.server().world_days(), s.server().weather()).strength
    );
    s.stand_at(feet_on(x0, z0));
    s.face(std::f32::consts::FRAC_PI_2);
    let mut sky = crate::engine::sky::Sky::new(0.5, 1200.0);
    // The weather arriving, the roof probe, the look around.
    for _ in 0..(4.0 / FRAME) as usize {
        s.frame();
        hear(&mut s, &mut sky);
    }
    let still = listen(&mut s, &mut sky, stand);
    let standing = render(&still, stand);
    let mut walking = Vec::new();
    let mut moved = Vec::new();
    if walk > 0.0 {
        s.hold(Action::Forward);
        moved = listen(&mut s, &mut sky, walk);
        s.release_all();
        walking = render(&moved, walk);
    }
    let mut all = still;
    all.extend(moved.into_iter().map(|(t, p)| (t + stand, p)));
    (standing, walking, all)
}

fn report(name: &str, standing: &[f32], walking: &[f32], events: &[(f32, Played)]) {
    let count = |sfx: crate::audio::Sfx| events.iter().filter(|(_, p)| p.sfx == sfx).count();
    use crate::audio::Sfx;
    println!(
        "[scene] {name}: standing {:.1} dBFS, walking {:.1} dBFS | wind {} breeze {} howl {} rustle {} drip {} rain {} steps {}",
        scene::dbfs(standing.iter().copied()),
        scene::dbfs(walking.iter().copied()),
        count(Sfx::Wind),
        count(Sfx::WindBreeze),
        count(Sfx::WindHowl),
        count(Sfx::Rustle),
        count(Sfx::RainTick),
        count(Sfx::Rain) + count(Sfx::RainSheltered),
        events.iter().filter(|(_, p)| matches!(p.sfx, Sfx::Material(crate::audio::bank::Impact::Step, _))).count(),
    );
    // Each source on its own, over the whole scene, so that what makes a
    // place loud has a name.
    let seconds = events.last().map_or(1.0, |(t, _)| *t + 1.0);
    let alone = |which: &dyn Fn(Sfx) -> bool| {
        let only: Vec<(f32, Played)> = events.iter().filter(|(_, p)| which(p.sfx)).copied().collect();
        if only.is_empty() {
            return f32::NEG_INFINITY;
        }
        scene::dbfs(render(&only, seconds))
    };
    // The loudest half second of the wind alone: a gust is an event, and
    // an event is heard at its top, not averaged over the half minute.
    let wind_only: Vec<(f32, Played)> =
        events.iter().filter(|(_, p)| matches!(p.sfx, Sfx::Wind | Sfx::WindBreeze | Sfx::WindHowl)).copied().collect();
    let wind_top = if wind_only.is_empty() {
        f32::NEG_INFINITY
    } else {
        render(&wind_only, seconds)
            .chunks(RATE as usize)
            .map(|half| scene::dbfs(half.iter().copied()))
            .fold(f32::NEG_INFINITY, f32::max)
    };
    println!("[scene] {name}: wind at its loudest half second {wind_top:.1} dBFS");
    println!(
        "[scene] {name} by source: wind {:.1} | rustle {:.1} | drips {:.1} | rain {:.1} | steps {:.1} dBFS",
        alone(&|s| matches!(s, Sfx::Wind | Sfx::WindBreeze | Sfx::WindHowl)),
        alone(&|s| s == Sfx::Rustle),
        alone(&|s| s == Sfx::RainTick),
        alone(&|s| matches!(s, Sfx::Rain | Sfx::RainSheltered)),
        alone(&|s| matches!(s, Sfx::Material(crate::audio::bank::Impact::Step, _))),
    );
    if let Ok(dir) = std::env::var("PRIMITIVE_SCENE_WAVS") {
        let tag = std::env::var("PRIMITIVE_SCENE_TAG").unwrap_or_default();
        let dir = std::path::PathBuf::from(dir);
        let _ = std::fs::create_dir_all(&dir);
        let spec = hound::WavSpec { channels: 2, sample_rate: RATE, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
        let path = dir.join(format!("{tag}{name}.wav"));
        if let Ok(mut w) = hound::WavWriter::create(&path, spec) {
            for s in standing.iter().chain(walking) {
                let _ = w.write_sample((s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16);
            }
            let _ = w.finalize();
        }
    }
}

macro_rules! measured {
    ($name:ident, $place:expr, $weather:expr, $stand:expr, $walk:expr) => {
        #[test]
        #[ignore = "a measurement, printed; run by hand"]
        fn $name() {
            let (standing, walking, events) = scene($place, $weather, $stand, $walk);
            report(stringify!($name), &standing, &walking, &events);
        }
    };
}

measured!(scene_field_steps, Place::Field, "clear", 2.0, 12.0);
measured!(scene_meadow_calm, Place::Meadow, "clear", 30.0, 6.0);
measured!(scene_meadow_storm, Place::Meadow, "storm", 30.0, 6.0);
measured!(scene_wood_calm, Place::Wood, "clear", 30.0, 6.0);
measured!(scene_wood_rain, Place::Wood, "rain", 30.0, 6.0);
measured!(scene_wood_storm, Place::Wood, "storm", 30.0, 6.0);
measured!(scene_cave_calm, Place::Cave, "clear", 30.0, 0.0);

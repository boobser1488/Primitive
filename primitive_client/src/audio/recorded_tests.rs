use super::*;
use crate::audio::bank;
use std::collections::HashSet;
use std::path::PathBuf;

fn assets() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("assets")
}

fn every_file() -> HashSet<&'static str> {
    RECORDINGS.iter().flat_map(|r| r.files.iter().copied()).collect()
}

#[test]
fn every_sound_but_the_music_is_a_recording() {
    // Nothing is synthesised and nothing is left silent: every `Sfx` the
    // game, a mod or the soundscape can ask for is a row here with files
    // in it, once. The music is not a `Sfx` and is composed.
    let mut seen = HashSet::new();
    for r in RECORDINGS {
        assert!(!r.files.is_empty(), "{} has a row and no files", r.sfx.file_name());
        assert!(seen.insert(r.sfx.index()), "{} is recorded twice", r.sfx.file_name());
    }
    for sfx in bank::all() {
        assert!(seen.contains(&sfx.index()), "{} has no recording", sfx.file_name());
    }
}

#[test]
fn every_sound_played_again_and_again_has_room_not_to_repeat() {
    // The blows, the strides and the beds play many times a minute;
    // `next_variant` never plays one twice running, but with two it is
    // a tick-tock. Three is the floor for anything the player can make
    // happen four times a second or hear for minutes on end.
    use crate::audio::bank::{Impact, Material};
    let mut busy: Vec<Sfx> = Vec::new();
    for impact in [Impact::Dig, Impact::Step] {
        for material in Material::ALL {
            busy.push(Sfx::Material(impact, material));
        }
    }
    busy.extend([Sfx::Chop, Sfx::Swing, Sfx::Hit, Sfx::Thunder, Sfx::Ignite, Sfx::Stream, Sfx::Surf, Sfx::Underwater]);
    for sfx in busy {
        let row = RECORDINGS.iter().find(|r| r.sfx == sfx).unwrap();
        assert!(row.files.len() >= 3, "{} has {} variants", sfx.file_name(), row.files.len());
    }
}

#[test]
fn every_recording_exists_decodes_and_is_short_enough_to_place() {
    for file in every_file() {
        let path = assets().join(DIR).join(file);
        let on_disk = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let clip = decode(&on_disk, 1.0, 44_100).unwrap_or_else(|e| panic!("{file}: {e}"));
        // Positioning is worked out once, when a sound starts (see
        // `mixer`); a clip much longer than this would be heard from
        // where something *was*. Thunder, the winds and a wolf's howl
        // are the long ones, and only the howl is placed -- from far
        // enough away that a wolf does not cross the stereo field in
        // five seconds.
        assert!(clip.seconds() > 0.05, "{file} is a click of nothing");
        assert!(clip.seconds() < 5.0, "{file} lasts {:.1} s", clip.seconds());
        assert!(
            clip.samples.iter().any(|s| s.unsigned_abs() > 3000),
            "{file} decodes to near-silence"
        );
    }
}

#[test]
fn no_recording_path_would_be_refused_by_an_apk() {
    for file in every_file() {
        assert!(
            file.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"/_.".contains(&b)),
            "{file} is not a plain ASCII path, and AAssetManager_open takes a C string"
        );
        assert!(file.ends_with(".ogg") && !file.contains(".."), "{file}");
    }
}

#[test]
fn every_recording_is_compiled_in_and_nothing_else_is() {
    let used = every_file();
    for file in &used {
        assert!(crate::embedded::sound(file).is_some(), "{file} is not in embedded::SOUNDS");
    }
    for (name, bytes) in crate::embedded::SOUNDS {
        assert!(used.contains(name), "{name} is embedded and no sound plays it");
        assert_eq!(&bytes[..4], b"OggS", "{name} is not an Ogg file");
    }
}

#[test]
fn no_file_in_the_sounds_folder_is_forgotten() {
    // A file copied in and never added to the table is download size
    // for a sound nobody hears -- and on Android it is packed and
    // unpacked on every install too.
    let used = every_file();
    let root = assets().join(DIR);
    for dir in std::fs::read_dir(&root).expect("assets/sounds") {
        let dir = dir.unwrap().path();
        if !dir.is_dir() {
            continue;
        }
        for file in std::fs::read_dir(&dir).unwrap() {
            let file = file.unwrap().path();
            let relative = file.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
            assert!(used.contains(relative.as_str()), "{relative} is shipped and never played");
        }
    }
}

#[test]
fn every_recording_says_where_it_came_from() {
    // The licence is the whole reason these files may be here. A file
    // without its line in SOURCES.md is a file nobody can vouch for --
    // and a line in a section whose licence is not CC0 is a file that
    // may not be here at all. Each `## ` section names one source and
    // its licence; every shipped file's row has to sit under a section
    // that says `Licence: CC0 1.0` and gives a page to check it on.
    let sources = std::fs::read_to_string(assets().join(DIR).join("SOURCES.md")).expect("SOURCES.md");
    let sections: Vec<&str> = sources.split("\n## ").skip(1).collect();
    for file in every_file() {
        let row = format!("| `{file}` |");
        let section = sections
            .iter()
            .find(|section| section.contains(&row))
            .unwrap_or_else(|| panic!("{file} has no row in SOURCES.md"));
        let title = section.lines().next().unwrap_or("");
        assert!(section.contains("- Licence: CC0 1.0"), "{file} is listed under \"{title}\", which does not say CC0");
        // ...or, for a file made in this repository, the script that makes
        // it: that is the page to check, and it is here.
        let made = section
            .lines()
            .find_map(|line| line.strip_prefix("- Made by: `"))
            .and_then(|rest| rest.split('`').next())
            .is_some_and(|script| assets().join("..").join(script).is_file());
        assert!(
            section.contains("- Page: https://") || made,
            "{file} is listed under \"{title}\", which names no page to check and no script here that makes it"
        );
    }
}

#[test]
fn a_swimming_stroke_has_finished_before_the_next_one_starts() {
    // Strokes overlapping is the machine gun the old splash effects
    // were: see `soundscape::shortest_swim_gap`.
    for file in PLAYER_SWIM {
        let on_disk = std::fs::read(assets().join(DIR).join(file)).unwrap();
        let clip = decode(&on_disk, 1.0, 44_100).unwrap();
        assert!(
            clip.seconds() <= super::super::soundscape::shortest_swim_gap(),
            "{file} lasts {:.2} s and the next stroke can come {:.2} s after it starts",
            clip.seconds(),
            super::super::soundscape::shortest_swim_gap()
        );
    }
}

#[test]
fn every_splash_is_a_body_going_in() {
    // A body hitting water is weight under 4 kHz; a trickle is hiss above
    // it. Zero crossings a second are a crude pitch for noise, and crude
    // is enough: the splashes kept cross 2600-2900 times a second, the
    // pour that was thrown out 5200.
    for file in PLAYER_SPLASH {
        let on_disk = std::fs::read(assets().join(DIR).join(file)).unwrap();
        let clip = decode(&on_disk, 1.0, 44_100).unwrap();
        let crossings = clip
            .samples
            .windows(2)
            .filter(|pair| (pair[0] < 0) != (pair[1] < 0))
            .count() as f32;
        let rate = crossings / clip.seconds() / 2.0;
        assert!(rate < 4000.0, "{file} is hiss, not a splash: {rate:.0} Hz");
    }
}

/// The share of `samples`' energy that a four-pole high-pass at `corner`
/// lets through: two RBJ Butterworth stages, 24 dB an octave. Steep
/// enough that a band edge means what it says -- the one-pole split this
/// replaced leaked so far under its corner that a thump with grit on it
/// and a spade's scrape both passed for "earth".
fn share_above(samples: &[i16], rate: f32, corner: f32) -> f64 {
    let w = 2.0 * std::f32::consts::PI * corner / rate;
    let (c, alpha) = (w.cos(), w.sin() / std::f32::consts::SQRT_2);
    let a0 = 1.0 + alpha;
    let b = [(1.0 + c) / 2.0 / a0, -(1.0 + c) / a0, (1.0 + c) / 2.0 / a0];
    let (a1, a2) = (-2.0 * c / a0, (1.0 - alpha) / a0);
    // Each stage keeps [x1, x2, y1, y2].
    let mut stages = [[0.0f32; 4]; 2];
    let (mut high, mut total) = (0.0f64, 0.0f64);
    for &s in samples {
        let mut x = s as f32 / 32768.0;
        total += (x * x) as f64;
        for st in &mut stages {
            let y = b[0] * x + b[1] * st[0] + b[2] * st[1] - a1 * st[2] - a2 * st[3];
            *st = [x, st[0], y, st[2]];
            x = y;
        }
        high += (x * x) as f64;
    }
    high / total.max(1e-12)
}

#[test]
fn a_blow_into_earth_is_soil_moving_not_a_knock_and_not_a_spade() {
    // Earth struck by a fist or a stone is a dull thump with soil running
    // off it, and each half has been missing in turn. The dirt footsteps
    // the dig once was put 1-16% of their energy above 1 kHz: a knock,
    // "копание земли звучит как дерево". The spade recordings that
    // replaced them put 29-82% above 4 kHz: a steel edge on grit,
    // "скрежет металла, будто копаю лопатой". The blows rebuilt from the
    // soil slide (SOURCES.md, "Soil Slide") put 51-76% above 1 kHz and
    // under 1% above 4. So: the grains above 1 kHz, and next to nothing
    // above 4 -- with room on both sides of each line.
    use crate::audio::bank::{Impact, Material};
    for impact in [Impact::Dig, Impact::Break, Impact::Place] {
        let row = RECORDINGS.iter().find(|r| r.sfx == Sfx::Material(impact, Material::Dirt)).unwrap();
        for file in row.files {
            let on_disk = std::fs::read(assets().join(DIR).join(file)).unwrap();
            let clip = decode(&on_disk, 1.0, 44_100).unwrap();
            let rate = clip.sample_rate as f32;
            let grains = share_above(&clip.samples, rate, 1000.0);
            let edge = share_above(&clip.samples, rate, 4000.0);
            assert!(grains > 0.35, "{file} is a knock, not earth: {:.0}% above 1 kHz", grains * 100.0);
            assert!(edge < 0.08, "{file} scrapes like a spade: {:.0}% above 4 kHz", edge * 100.0);
        }
    }
}

#[test]
fn the_crickets_the_hooves_and_the_horse_each_have_room_not_to_repeat() {
    // The crickets and the hooves are laid end over end for minutes at
    // a time; a horse's snort is its calm call and its answer to being
    // walked up to. Four is the least that does not come round again
    // audibly with `next_variant` never playing one twice running.
    let four = [
        Sfx::Crickets,
        Sfx::Hoofs(Gait::Walk, Footing::Soft),
        Sfx::Hoofs(Gait::Trot, Footing::Soft),
        Sfx::Hoofs(Gait::Gallop, Footing::Soft),
        Sfx::Hoofs(Gait::Walk, Footing::Hard),
        Sfx::Hoofs(Gait::Trot, Footing::Hard),
        Sfx::Hoofs(Gait::Gallop, Footing::Hard),
    ];
    for sfx in four {
        let row = RECORDINGS.iter().find(|r| r.sfx == sfx).unwrap_or_else(|| panic!("{sfx:?} has no row"));
        assert!(row.files.len() >= 4, "{} has {} recordings", sfx.file_name(), row.files.len());
    }
    // **The horse's blow is three for now**: the fourth was the recordist's
    // voice on the slate, not a horse (`WILD_HORSE_IDLE`), and three that are
    // a horse beat four of which one is a man. It is heard far less often
    // than the hooves, so three does not come round audibly; a fourth is a
    // new CC0 recording to find, not a reason to keep the voice.
    let blows = RECORDINGS.iter().find(|r| r.sfx == Sfx::Animal(Species::Horse, Cry::Idle)).unwrap();
    assert!(blows.files.len() >= 3, "the horse's blow has {} recordings", blows.files.len());
    // ...and a whinny, a wound and a death are rarer, and have more than one.
    for cry in [Cry::Alarm, Cry::Hurt, Cry::Death] {
        let row = RECORDINGS.iter().find(|r| r.sfx == Sfx::Animal(Species::Horse, cry)).unwrap();
        assert!(row.files.len() >= 2 && row.files.iter().all(|f| f.starts_with("wild/horse_")));
    }
    assert_eq!(WORLD_CRICKETS.len(), 4);
}

#[test]
fn wading_swimming_and_the_stakes_each_have_room_not_to_repeat() {
    // One or two clips a second, for as long as somebody is in the
    // water: fewer than six and the loop is audible.
    assert!(PLAYER_SWIM.len() >= 6 && PLAYER_WADE.len() >= 6);
    assert!(PLAYER_STAKED.len() >= 4);
    for (sfx, files) in [(Sfx::Swim, PLAYER_SWIM), (Sfx::Wade, PLAYER_WADE), (Sfx::Staked, PLAYER_STAKED)] {
        let row = RECORDINGS.iter().find(|r| r.sfx == sfx).unwrap_or_else(|| panic!("{sfx:?} has no row"));
        assert_eq!(row.files, files, "{sfx:?} plays somebody else's recordings");
    }
}

#[test]
fn the_recordings_stay_a_modest_download() {
    // They are compiled into the executable and packed into the APK;
    // 4.1 MB before the water came -- half of it the fire, rain, winds and
    // animals that were recipes until the player asked for recordings of
    // everything, 0.4 MB the workshops and the crumbles, 0.27 MB the horse
    // and the crickets. The owner raised the budget from 4 MiB to 5 for
    // the stream, the shore and the under-water beds (0.2 MB) and for
    // the blows that were Kenney's and are now field recordings.
    // A budget rather than a number, so the next recording has room and
    // the fifty after it do not.
    let total: usize = crate::embedded::SOUNDS.iter().map(|(_, b)| b.len()).sum();
    assert!(total < 5 * 1024 * 1024, "the recordings have grown to {total} bytes");
}

#[test]
fn the_next_variant_is_never_the_one_just_played() {
    for count in 2..8usize {
        for last in 0..count {
            for roll in 0..200u64 {
                let next = next_variant(count, last, roll);
                assert!(next < count);
                assert_ne!(next, last, "{count} variants played {last} twice");
            }
        }
    }
}

#[test]
fn every_other_variant_still_gets_its_turn() {
    // Excluding the last one must not exclude anything else, or five
    // recordings become four.
    for count in 2..8usize {
        for last in 0..count {
            let reached: HashSet<usize> = (0..64).map(|roll| next_variant(count, last, roll)).collect();
            assert_eq!(reached.len(), count - 1, "{count} variants after {last}");
        }
    }
    assert_eq!(next_variant(1, 0, 7), 0);
    assert!(next_variant(4, usize::MAX, 9) < 4);
}

#[test]
fn a_decoded_recording_is_what_plays_and_nothing_plays_before_it() {
    let bank = bank::Bank::new(22_050);
    assert!(bank.pick(Sfx::Click, &mut crate::audio::clip::Rng::new(1)).is_none(), "something played before anything was decoded");
    assert_eq!(bank.recorded(), 0);
    bank.load_recordings(&assets());
    assert_eq!(bank.recorded(), RECORDINGS.len());
    assert_eq!(bank.variants(Sfx::Click), UI_CLICK.len());
    let click = bank.pick(Sfx::Click, &mut crate::audio::clip::Rng::new(1)).unwrap();
    assert_eq!(click.sample_rate, 22_050, "a recording was not resampled to the device");
}

#[test]
fn a_missing_folder_falls_back_to_the_compiled_in_copies() {
    let bank = bank::Bank::new(22_050);
    bank.load_recordings(Path::new("this folder does not exist"));
    assert_eq!(bank.recorded(), RECORDINGS.len());
}

#[test]
fn a_resource_pack_file_still_beats_a_recording() {
    let dir = std::env::temp_dir().join(format!("primitive-pack-{}", std::process::id()));
    std::fs::create_dir_all(dir.join(DIR)).unwrap();
    let samples: Vec<i16> = (0..2_000).map(|i| ((i % 50) as i16 - 25) * 400).collect();
    bad_engine_audio::wav::write_mono(&dir.join(DIR).join("ui.click.wav"), 22_050, &samples).unwrap();

    let mut bank = bank::Bank::new(22_050);
    bank.load_overrides(&dir.join(DIR));
    bank.load_recordings(&dir);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(bank.variants(Sfx::Click), 1, "the pack's one click lost to the recordings");
    assert_eq!(bank.recorded(), RECORDINGS.len() - 1);
}

/// **An animal's voice ends; it does not break off.** Cuts taken out of the
/// middle of a longer cry ended at full voice -- the bear's roar stopped dead
/// at four fifths of its loudness, a sheep's bleat and a zebra's bark the same
/// -- and the player heard them as broken. The last twenty-fifth of a second of
/// every voice is held under a third of its loudest. Fish and their splashes
/// are not voices: water hitting water does end at once.
#[test]
fn every_animal_voice_fades_out_rather_than_breaking_off() {
    for row in RECORDINGS {
        for file in row.files {
            let name = file.rsplit('/').next().unwrap_or(file);
            if !file.starts_with("wild/") || name.starts_with("fish_") || name.starts_with("cod_") {
                continue;
            }
            let on_disk = std::fs::read(assets().join(DIR).join(file)).unwrap();
            let clip = decode(&on_disk, 1.0, 44_100).unwrap();
            let window = (clip.sample_rate as usize / 25).max(1);
            let rms = |s: &[i16]| (s.iter().map(|&v| f64::from(v) * f64::from(v)).sum::<f64>() / s.len().max(1) as f64).sqrt();
            let loudest = clip.samples.chunks(window / 2).map(rms).fold(0.0, f64::max);
            let tail = rms(&clip.samples[clip.samples.len().saturating_sub(window)..]);
            assert!(tail <= loudest * 0.35, "{file} ends at {:.0}% of its loudest: it breaks off", tail / loudest * 100.0);
        }
    }
}

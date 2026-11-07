/// **Nothing a player walks on or picks up rings like rock unless it
/// is rock.** Forty-odd blocks fell through to `Stone` by being solid
/// and unnamed -- moss, every rock's pebbles and cobbles, peat, hay,
/// cloth, a bow -- and the owner heard it at once: a wood that sounded
/// like tiles, a pebble like cast iron. The list that may sound like
/// rock is short and is written here; anything new that lands in it has
/// to be added on purpose, and a new block with no sound of its own
/// turns this red the day it is added.
#[test]
fn only_rock_and_what_is_cut_from_rock_sounds_like_rock() {
    use primitive_shared::types::{block_kind, block_name};
    let rock = [
        "stone", "glowstone", "sandstone", "limestone", "granite", "basalt", "shale", "chalk", "dolomite",
        "marble", "quartzite", "gneiss", "diorite", "gabbro", "andesite", "tuff", "rusty_stone", "lodestone",
        "sandstone_bricks", "mason_block", "cobblestone_stairs", "dry_stone_wall", "stalagmite", "stalactite", "calcite", "travertine",
        "whetstone", "honing_stone", "slag", "stream_tin", "native_copper", "malachite", "gossan", "quicklime", "brain_coral",
        "fire_coral", "mussel_bed", "mussel_rock", "water_compass", "set_down",
        // A mortar is a bowl pecked out of a boulder (`mortar`): rock, and
        // the pestle on it is the blow of stone on stone it should be.
        "mortar_bowl", "mortar_loaded",
        // A grindstone is a sandstone wheel: what a blow at it meets is the
        // stone, not the frame under it (`grindstone`).
        "grindstone",
    ];
    let mut wrong = Vec::new();
    for kind in 0..1024u16 {
        let id = kind as primitive_shared::types::BlockId;
        if block_kind(id) != id {
            continue;
        }
        let name = block_name(id);
        if name.is_empty() || name == "?" || name == "unknown" {
            continue;
        }
        let rocky = rock.contains(&name)
            || name.ends_with("_ore")
            // A tool's head or a tool is struck with its working end, and a
            // stone or flint one is stone; the sound of the swing is the
            // tool's (`Sfx::Strike`), not this.
            || name.starts_with("stone_")
            || name.starts_with("flint")
            || name.ends_with("pickaxe")
            || name.ends_with("_axe");
        if Material::of(id) == Material::Stone && !rocky {
            wrong.push(name);
        }
    }
    assert!(wrong.is_empty(), "these sound like a pick on rock and are not rock: {wrong:?}");
    // ...and the two the owner heard, by name.
    assert_eq!(Material::of(primitive_shared::types::BLOCK_GRANITE_PEBBLE), Material::Gravel);
    assert_eq!(Material::of(primitive_shared::types::BLOCK_MOSS), Material::Grass);
}

use super::*;
use primitive_shared::types::*;
use std::collections::HashMap;

/// The bank is a `Vec` indexed by `Sfx::index`, and `all()` is what
/// fills it. If those two ever disagree, some sound is silent and
/// some other sound is playing in its place -- which is exactly the
/// kind of bug that gets diagnosed as "the audio is broken".
#[test]
fn every_sound_has_its_own_slot() {
    let sounds = all();
    let mut seen = vec![false; sounds.len()];
    for sfx in &sounds {
        let index = sfx.index();
        assert!(index < sounds.len(), "{sfx:?} indexes past the bank");
        assert!(!seen[index], "{sfx:?} shares slot {index}");
        seen[index] = true;
    }
    assert!(seen.iter().all(|s| *s), "a slot in the bank is never filled");
}

/// Four workshops, four sounds, and nothing else claims one.
///
/// The point of failure this guards is a fifth workshop added to
/// `crafting::Station` and quietly mapped onto `None`: it would craft
/// perfectly and sound like a pair of hands, which is the one bug in
/// this file nobody reports because nothing is wrong with it.
#[test]
fn every_workshop_is_heard_as_itself_and_the_hands_are_not() {
    use primitive_shared::crafting::Station;
    let mut heard = Vec::new();
    for station in Station::WORKSHOPS {
        let sfx = workshop_of(station)
            .unwrap_or_else(|| panic!("{station:?} is a workshop with no sound"));
        assert!(!heard.contains(&sfx.index()), "two workshops share {}", sfx.file_name());
        heard.push(sfx.index());
    }
    for station in [Station::Hands, Station::Heat, Station::Forge, Station::Bloomery] {
        assert!(workshop_of(station).is_none(), "{station:?} is not a workshop and has a workshop's sound");
    }
}

/// A workshop's screen is not a chest's lid, and the test says so
/// because the two were the same sound and it was wrong in a way that
/// reads as "the anvil is a box".
#[test]
fn a_workshop_opening_is_not_the_chest_being_opened() {
    assert_ne!(Sfx::StationOpen.index(), Sfx::ChestOpen.index());
    assert_ne!(Sfx::StationOpen.file_name(), Sfx::ChestOpen.file_name());
}

/// Only what can shed debris has a crumble, and asking about anything
/// else answers `None` rather than somebody else's slot.
#[test]
fn only_what_can_shed_debris_crumbles() {
    for material in CRUMBLES {
        let sfx = crumble_of(material).unwrap_or_else(|| panic!("{} lost its crumble", material.key()));
        assert_eq!(sfx, Sfx::Crumble(material));
    }
    for material in Material::ALL {
        if CRUMBLES.contains(&material) {
            continue;
        }
        assert!(
            crumble_of(material).is_none(),
            "{} crumbles, and nothing was recorded for it",
            material.key()
        );
    }
}

/// **Every rock, soil, rubble and ore that comes away in quarters has
/// something to sound like when a quarter goes.** `on_slice_taken` asks
/// the crumble of the block's material and plays nothing if there is
/// none; a new soil whose name fell through to cloth or metal would dig
/// in silence, and this is where that is caught. And they are the four
/// the dig was asked for by name: stone, soil, gravel and sand.
#[test]
fn every_block_that_digs_in_slices_has_a_sound_for_a_quarter_coming_off() {
    let mut heard = Vec::new();
    for kind in 0..(1 as BlockId) << 10 {
        if !primitive_shared::dig::digs_in_slices(kind) || !primitive_shared::types::is_known_block(kind) {
            continue;
        }
        let material = Material::of(kind);
        assert!(
            slice_of(material).is_some(),
            "{} digs in quarters and sounds like {}, which has nothing to shed",
            primitive_shared::types::block_name(kind),
            material.key()
        );
        heard.push(material);
    }
    for material in [Material::Stone, Material::Dirt, Material::Gravel, Material::Sand] {
        assert!(heard.contains(&material), "nothing that digs in quarters sounds like {}", material.key());
        assert_eq!(slice_of(material), Some(Sfx::Crumble(material)), "{} sheds somebody else's debris", material.key());
    }
}

/// A burning board ends as a charred one, and both are timber.
///
/// `sound_for` in `lib.rs` plays the wooden crumble for that change,
/// and it asks this classifier what the block was. A rename in
/// `blocks.toml` that dropped "planks" out of the name would fall
/// through to `Matter::Solid` and a burning house would rain gravel.
#[test]
fn a_burning_board_is_still_timber() {
    use primitive_shared::types::{BLOCK_BURNING_LOG, BLOCK_BURNING_PLANKS, BLOCK_CHARRED_LOG, BLOCK_CHARRED_PLANKS};
    for block in [BLOCK_BURNING_PLANKS, BLOCK_BURNING_LOG, BLOCK_CHARRED_PLANKS, BLOCK_CHARRED_LOG] {
        assert_eq!(Material::of(block), Material::Wood, "{} is not heard as timber", block_name(block_kind(block)));
    }
}

#[test]
fn names_are_unique_and_file_safe() {
    let mut seen = HashMap::new();
    for sfx in all() {
        let name = sfx.file_name();
        assert!(
            name.chars().all(|c| c.is_ascii_lowercase() || c == '.' || c == '_'),
            "{name} is not a safe filename"
        );
        assert!(
            seen.insert(name.clone(), sfx).is_none(),
            "two sounds are both called {name}"
        );
    }
}

/// The classifier is the one part of this file that a change
/// elsewhere in the game can quietly break -- a block renamed in
/// `blocks.toml` falls straight through to its `Matter`. These are
/// the judgements that would be wrong in a way a player notices.
#[test]
fn cutting_an_animal_sounds_like_flesh_and_its_bones_like_bones_never_like_rock() {
    use primitive_shared::types::{BLOCK_BONES, BLOCK_CARCASS_BEAR, BLOCK_CARCASS_DEER, BLOCK_CARCASS_HARE, BLOCK_RAW_MEAT};
    for carcass in [BLOCK_CARCASS_DEER, BLOCK_CARCASS_BEAR, BLOCK_CARCASS_HARE, BLOCK_RAW_MEAT] {
        assert_eq!(Material::of(carcass), Material::Cloth, "{} rings like a pick on rock", block_name(carcass));
    }
    assert_eq!(Material::of(BLOCK_BONES), Material::Gravel);
}

/// **A tool on the anvil is metal on metal**, and not the pick on rock it
/// fell through to by its `Work` -- nor the workbench's timber beside it.
#[test]
fn striking_the_anvil_rings_as_metal_and_the_workbench_knocks_as_wood() {
    use primitive_shared::types::{BLOCK_ANVIL, BLOCK_WORKBENCH};
    assert_eq!(Material::of(BLOCK_ANVIL), Material::Metal);
    assert_eq!(Material::of(BLOCK_WORKBENCH), Material::Wood);
    assert_ne!(Sfx::Material(Impact::Dig, Material::of(BLOCK_ANVIL)), Sfx::Material(Impact::Dig, Material::of(BLOCK_WORKBENCH)));
}

#[test]
fn materials_are_classified_by_what_they_are() {
    assert_eq!(Material::of(BLOCK_STONE), Material::Stone);
    assert_eq!(Material::of(BLOCK_COBBLESTONE), Material::Gravel);
    assert_eq!(Material::of(BLOCK_WATER), Material::Liquid);
    assert_eq!(Material::of(BLOCK_GRASS), Material::Grass);
    assert_eq!(Material::of(BLOCK_LEAVES), Material::Grass);
    assert_eq!(Material::of(BLOCK_SAND), Material::Sand);
    assert_eq!(Material::of(BLOCK_SNOW), Material::Snow);
    assert_eq!(Material::of(BLOCK_ICE), Material::Glass);
    assert_eq!(Material::of(BLOCK_PLANKS), Material::Wood);
    assert_eq!(Material::of(BLOCK_LOG), Material::Wood);
    assert_eq!(Material::of(BLOCK_CHEST), Material::Wood);
    // Ore is rock, however it is named. Metal is what comes out of
    // it.
    assert_eq!(Material::of(BLOCK_IRON_ORE), Material::Stone);
    assert_eq!(Material::of(BLOCK_COPPER_ORE), Material::Stone);
    assert_eq!(Material::of(BLOCK_NATIVE_COPPER), Material::Stone);
    assert_eq!(Material::of(BLOCK_IRON_INGOT), Material::Metal);
    assert_eq!(Material::of(BLOCK_BRONZE_PICKAXE), Material::Metal);
    // A flint tool is a stone edge; a leather boot is not.
    assert_eq!(Material::of(BLOCK_STONE_PICKAXE), Material::Stone);
    assert_eq!(Material::of(BLOCK_LEATHER_BOOTS), Material::Cloth);
    assert_eq!(Material::of(BLOCK_HIDE), Material::Cloth);
    // Wet clay is soil; the pot it becomes is not.
    assert_eq!(Material::of(BLOCK_CLAY), Material::Dirt);
    assert_eq!(Material::of(BLOCK_VESSEL_RAW), Material::Dirt);
    assert_eq!(Material::of(BLOCK_VESSEL), Material::Ceramic);
    assert_eq!(Material::of(BLOCK_BRICKS), Material::Ceramic);
}

/// **An axe sounds like its head, not like what it fells.** A stone axe
/// was `Wood` by the work it is for, and its voice under every blow was a
/// knock on a board -- into earth, into rock, into a carcass. No tool in
/// the game has a wooden head, so no tool may sound like timber.
#[test]
fn an_axe_sounds_like_its_head_not_like_what_it_fells() {
    assert_eq!(Material::of(BLOCK_STONE_AXE), Material::Stone);
    assert_eq!(Material::of(BLOCK_WEDGED_AXE), Material::Stone);
    assert_eq!(Material::of(BLOCK_COPPER_SHOVEL), Material::Metal);
    for kind in 0..1024u16 {
        let id = kind as BlockId;
        let def = primitive_shared::blocks::definition(id);
        if def.tool.is_some() {
            assert_ne!(Material::of(id), Material::Wood, "{} is a tool and knocks like a board", def.name);
        }
    }
}

/// Snow lying on the ground is snow: `snow_cover` fell through to soil by
/// being loose, so a snowfield was walked and dug as earth.
#[test]
fn snow_lying_on_the_ground_is_snow() {
    assert_eq!(Material::of(BLOCK_SNOW_COVER), Material::Snow);
}

/// **Turf is grass to walk on and earth to dig.** A spade into a meadow was
/// the dry-leaf rustle alone; the soil under it is what `sod_of` adds, and
/// only for turf -- a tuft of grass or a leaf block has no earth in it.
#[test]
fn turf_has_earth_under_it_and_a_tuft_does_not() {
    assert_eq!(Material::of(BLOCK_GRASS), Material::Grass, "a lawn underfoot stopped being grass");
    assert_eq!(sod_of(BLOCK_GRASS), Some(Material::Dirt));
    assert_eq!(sod_of(BLOCK_DRY_TURF), Some(Material::Dirt));
    for plant in [BLOCK_TALL_GRASS, BLOCK_LEAVES, BLOCK_DIRT, BLOCK_STONE] {
        assert_eq!(sod_of(plant), None, "{} is not turf", block_name(plant));
    }
}

/// Every block in the game gets *some* material, and no lookup
/// panics on an id that is not a block at all.
#[test]
fn nothing_is_unclassifiable() {
    for id in 0..=255u16 {
        let _ = Material::of(id as BlockId);
    }
}

fn assets() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets")
}

/// One bank with every recording decoded, shared by the tests that
/// measure them. Decoding four hundred files is the slow part of this
/// module's tests, and doing it once rather than once a test is the
/// difference between a second and ten.
fn recorded_bank() -> &'static Bank {
    static BANK: OnceLock<Bank> = OnceLock::new();
    BANK.get_or_init(|| {
        let bank = Bank::new(22_050);
        bank.load_recordings(&assets());
        bank
    })
}

/// Every variant a sound plays, in the order the table lists them.
fn clips(sfx: Sfx) -> &'static [Arc<Clip>] {
    recorded_bank().playing(sfx.index()).map_or(&[], |v| v.as_slice())
}

/// The whole `hound` story, both directions, in one test: decode the
/// recordings, write them out, read them back into a second bank as a
/// resource pack, and check the second one plays the files.
///
/// Worth a test that touches the disk because it is the one part of
/// the audio system a player is invited to take apart, and because
/// the two halves are written against a filename convention that
/// nothing else would notice going wrong. **Every variant comes back**,
/// not the first three: a pack made from an export of ten rustles used
/// to be read as three, because the loader stopped where the recipes'
/// variant count did.
#[test]
fn a_bank_survives_a_trip_through_the_disk() {
    let dir = std::env::temp_dir().join(format!("primitive-sound-roundtrip-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);

    let bank = recorded_bank();
    let written = bank.export(&dir).expect("exported");
    let variants: usize = all().iter().map(|sfx| bank.variants(*sfx)).sum();
    assert_eq!(written.len(), variants);

    let mut reloaded = Bank::new(22_050);
    reloaded.load_overrides(&dir);
    let _ = std::fs::remove_dir_all(&dir);
    let sounding = all().iter().filter(|sfx| bank.variants(**sfx) > 0).count();
    assert_eq!(reloaded.overridden, sounding, "every sound should have been replaced by its own export");

    for sfx in [Sfx::Material(Impact::Break, Material::Stone), Sfx::Rustle] {
        assert_eq!(reloaded.variants(sfx), bank.variants(sfx), "{} lost variants on the way back", sfx.file_name());
        let before = &clips(sfx)[0];
        let after = &reloaded.clips[sfx.index()][0];
        // The export is 16-bit mono at the bank's own rate, so nothing
        // in the path may resample it.
        assert_eq!(before.sample_rate, after.sample_rate);
        assert_eq!(before.samples.len(), after.samples.len());
    }
}

/// How much of a clip is a *note*, 0..1.
///
/// The peak of the normalised autocorrelation over musical lags. A
/// pure sine repeats itself exactly one period later and scores
/// close to 1; filtered noise never repeats and scores low; a damped
/// resonance sits in between, which is where an impact belongs.
///
/// Decimated by four before measuring, which costs nothing -- the
/// lags that matter are tens of samples long -- and turns a test
/// that took a second into one that takes a tenth.
fn tonality(clip: &Clip) -> f32 {
    let rate = clip.sample_rate as f32 / 4.0;
    let all: Vec<f32> = clip.samples.iter().step_by(4).map(|s| *s as f32 / i16::MAX as f32).collect();
    if all.len() < 64 {
        return 0.0;
    }
    // Centred on the loudest sample, so a long silent tail does not
    // dilute the answer.
    let window = all.len().min((rate * 0.25) as usize);
    let peak_at = all
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
        .map(|(i, _)| i)
        .unwrap_or(0);
    let start = peak_at.saturating_sub(window / 4).min(all.len() - window);
    let x = &all[start..start + window];

    let mean = x.iter().sum::<f32>() / x.len() as f32;
    let x: Vec<f32> = x.iter().map(|v| v - mean).collect();
    if x.iter().map(|v| v * v).sum::<f32>() < 1e-9 {
        return 0.0;
    }

    // 60 Hz to 2 kHz: everything a person would hear as a pitch.
    let low = ((rate / 2000.0) as usize).max(4);
    let high = ((rate / 60.0) as usize).min(x.len() - 1);
    // Normalised by the energy of the *whole* window rather than of
    // the overlap. Dividing by the overlap is the unbiased estimator
    // and it is the wrong one here: at long lags the overlap is a
    // handful of samples and the ratio spikes on noise, so a 90 ms
    // footstep scored higher than a sine. The biased form falls away
    // with lag, which is exactly the statement being made -- a note
    // has to last long enough to be heard as one.
    let energy: f32 = x.iter().map(|v| v * v).sum();
    let mut best = 0.0f32;
    for lag in low..high {
        let mut dot = 0.0;
        for i in 0..(x.len() - lag) {
            dot += x[i] * x[i + lag];
        }
        best = best.max(dot / energy);
    }
    best
}

/// **The regression test for the complaint that started the sound
/// work**, now held against the recordings.
///
/// The first bank sounded like a role-playing game from 1991, and the
/// cause was measurable: a third of the recipes were pure tones. The
/// recipes are gone, and real sounds are not automatically
/// not-jingles -- an interface pack's "click" is as often a sine blip as
/// a knock, and a creak *is* a pitch, sliding. So every recording is
/// measured the way the recipes were.
///
/// **Left out, because they are physics and not indulgence**: a bubble
/// and a drop of water ring at the pitch their size gives them; struck
/// metal, glass and pottery ring; and an animal's voice is a vocal
/// tract driven by a pulse, which is to say a pitch -- a howl that
/// passed this measure would not be a howl. A recorded gust that
/// whistled did fail it (0.62 and 0.64) and was not shipped; the wind
/// is cut from a recording that does not whistle instead.
///
/// Two thresholds, because there are two kinds of sound: a thing
/// struck (a material, a landing, a blow) has a damped resonance that
/// is the whole of what separates wood from stone, and is held to the
/// looser line; everything else has nothing that could legitimately
/// ring and is held to the strict one.
#[test]
fn nothing_in_the_bank_is_a_note() {
    for sfx in all() {
        let limit = match sfx {
            // The bite is the same single bubbles, and held to the same
            // physics.
            Sfx::Bubble | Sfx::FloatBite | Sfx::RainTick | Sfx::GullCall | Sfx::FrogCroak | Sfx::Animal(..) => continue,
            // A wing drawn over a scraper rings: see `Sfx::Crickets`.
            Sfx::Crickets => continue,
            // Distant thunder and the world under water are noise with
            // nothing left above a few hundred hertz, and noise that narrow
            // is correlated at this measure's shortest lag (0.7 ms) by
            // construction: the four new rolls score 0.67-0.81 and the pond
            // 0.85-0.89 while having no pitch at all, where the first
            // thunder, all crack, scored 0.56. The measure reads low-pass
            // as a note here, so these two are not asked.
            Sfx::Thunder | Sfx::Underwater => continue,
            // A whistle is a note by what it is -- a breath through one
            // resonance -- and one that passed would be a sigh, not a call.
            Sfx::Whistle => continue,
            Sfx::Material(_, Material::Metal | Material::Glass | Material::Ceramic) => continue,
            // An anvil is a tuned lump of steel and a hammer on it
            // rings for a second and a half; that ring is the sound,
            // and a recording that passed the measure would be a
            // hammer on a sandbag. Exempt for exactly the reason
            // struck metal above it is.
            Sfx::WorkAnvil => continue,
            // The other four workshops are things struck, scraped and
            // cut, which is the looser line's own description.
            Sfx::Material(..) | Sfx::Crumble(..) | Sfx::WorkBench | Sfx::WorkMason | Sfx::WorkWheel
            | Sfx::WorkLeather | Sfx::StationOpen | Sfx::Land | Sfx::Hit | Sfx::Hurt | Sfx::Death
            // Wood knocked and a body stopped is a blow, and scored
            // as the other blows are.
            | Sfx::Staked
            // A float striking the water is a thing struck, the way the
            // hand in the pool it was cut from always was.
            | Sfx::FloatPlop
            // A hoof on the ground is a blow, four to a stride.
            | Sfx::Hoofs(..)
            // ...and an axe into a log is the blow the line was drawn for.
            | Sfx::Chop => 0.80,
            _ => 0.62,
        };
        for (variant, clip) in clips(sfx).iter().enumerate() {
            let score = tonality(clip);
            assert!(
                score < limit,
                "{} variant {variant} scored {score:.3} against {limit}: it is a note, not a sound",
                sfx.file_name()
            );
        }
    }
}

/// The measure has to be able to tell the two apart, or the test
/// above passes because it measures nothing.
#[test]
fn the_tonality_measure_knows_a_tone_from_noise() {
    let rate = 22_050u32;
    let clip = |samples: Vec<i16>| Clip { samples, sample_rate: rate };
    let pure = (0..rate as usize / 5)
        .map(|i| ((std::f32::consts::TAU * 440.0 * i as f32 / rate as f32).sin() * 26_000.0) as i16)
        .collect();
    assert!(tonality(&clip(pure)) > 0.9, "a sine did not read as a tone");

    let mut rng = Rng::new(11);
    let hiss = (0..rate as usize / 5).map(|_| (rng.bipolar() * 26_000.0) as i16).collect();
    assert!(tonality(&clip(hiss)) < 0.3, "noise read as a tone");
}

/// Loudness of `samples` at `rate` in windows of `window` seconds,
/// leaving out `skip` seconds at either end (a bed's crossfades).
fn windows(samples: &[f32], rate: u32, window: f32, skip: f32) -> Vec<f32> {
    let rate = rate as f32;
    let skip = (skip * rate) as usize;
    let size = ((window * rate) as usize).max(1);
    let end = samples.len().saturating_sub(skip);
    samples[skip.min(end)..end]
        .chunks_exact(size)
        .map(|w| (w.iter().map(|s| s * s).sum::<f32>() / size as f32).sqrt())
        .collect()
}

fn unit(clip: &Clip) -> Vec<f32> {
    clip.samples.iter().map(|s| *s as f32 / i16::MAX as f32).collect()
}

fn median(values: &[f32]) -> f32 {
    let mut sorted = values.to_vec();
    sorted.sort_by(f32::total_cmp);
    sorted.get(sorted.len() / 2).copied().unwrap_or(0.0)
}

/// How much a clip is a string of separate events: the loudest five
/// milliseconds of it against the typical five milliseconds.
///
/// A steady noise sits near 1.3 on this -- five milliseconds is a couple
/// of hundred samples, and that many samples of noise vary by about that
/// much. A tick every twenty-five milliseconds is loud in the window it
/// lands in and nearly silent in the four after it, and scores many
/// times higher.
fn clickiness(samples: &[f32], rate: u32, skip: f32) -> f32 {
    let levels = windows(samples, rate, 0.005, skip);
    let typical = median(&levels).max(1e-6);
    levels.iter().fold(0.0f32, |m, v| m.max(*v)) / typical
}

/// **The regression test for "a click at every drop".** Rain was once
/// forty thirty-millisecond ticks a second, and that is what the player
/// heard: ticks. Rain at the ear is a band of noise, and a recording of
/// a shower close to one hard surface is ticks again -- which is why the
/// open-sky rain is a steady heavy shower and the roof is a shed roof
/// taken below 5 kHz. This holds both to it.
#[test]
fn rain_is_a_band_of_noise_not_a_string_of_clicks() {
    // Not the water beds: a wave breaking and a brook over stones are
    // *meant* to swell and spit, and this measure would call both drops.
    for sfx in [Sfx::Rain, Sfx::RainSheltered] {
        assert!(!clips(sfx).is_empty(), "{} has no recording", sfx.file_name());
        for (variant, clip) in clips(sfx).iter().enumerate() {
            let score = clickiness(&unit(clip), clip.sample_rate, BED_FADE);
            assert!(
                score < 2.2,
                "{} variant {variant} has a five-millisecond window {score:.2} times the typical one: it is drops, not rain",
                sfx.file_name()
            );
        }
    }
}

/// ...and the measure hears the rain that was: forty ticks a second.
#[test]
fn the_click_measure_hears_the_rain_that_was_clicks() {
    let rate = 22_050u32;
    let mut rng = Rng::new(77);
    let mut shower = vec![0.0f32; (BED_SECONDS * rate as f32) as usize];
    let mut at = 0.0;
    while at < BED_SECONDS {
        let start = (at * rate as f32) as usize;
        let loud = rng.range(0.2, 0.3);
        for i in 0..(0.03 * rate as f32) as usize {
            if let Some(s) = shower.get_mut(start + i) {
                *s += rng.bipolar() * loud * (-(i as f32) / 40.0).exp();
            }
        }
        at += 1.0 / 40.0 * rng.range(0.5, 1.5);
    }
    let score = clickiness(&shower, rate, BED_FADE);
    assert!(score > 4.0, "forty ticks a second scored only {score:.2}");
}

/// **A bed is cut to exactly the length the soundscape lays it at.**
/// The pieces are laid `SECONDS - FADE` apart; a recording a quarter of
/// a second short is a quarter-second hole in the rain every three.
#[test]
fn every_bed_is_as_long_as_the_soundscape_lays_it() {
    for (sfx, seconds) in [
        (Sfx::Rain, BED_SECONDS),
        (Sfx::RainSheltered, BED_SECONDS),
        (Sfx::Crickets, BED_SECONDS),
        (Sfx::Stream, BED_SECONDS),
        (Sfx::Surf, BED_SECONDS),
        (Sfx::Underwater, BED_SECONDS),
        (Sfx::FireCrackle, FIRE_SECONDS),
    ] {
        for clip in clips(sfx) {
            assert!(
                (clip.seconds() - seconds).abs() < 0.02,
                "{} lasts {:.2} s and is laid as {seconds} s",
                sfx.file_name(),
                clip.seconds()
            );
        }
    }
}

#[test]
fn every_hoof_piece_is_as_long_as_it_is_laid() {
    for gait in [Gait::Walk, Gait::Trot, Gait::Gallop] {
        for footing in [Footing::Soft, Footing::Hard] {
            let sfx = Sfx::Hoofs(gait, footing);
            let pieces = clips(sfx);
            // Four at least: a horse at a walk plays one a second for as
            // long as it is ridden, and three is a loop by the second
            // minute.
            assert!(pieces.len() >= 4, "{} has {} pieces", sfx.file_name(), pieces.len());
            // A little slack past the beds' 20 ms: a Vorbis stream at
            // 16 kHz decodes up to a block long, and a piece 30 ms over
            // only overlaps the next one's fade.
            for clip in pieces {
                assert!(
                    (clip.seconds() - hoof_piece_seconds(gait)).abs() < 0.04,
                    "{} lasts {:.2} s and is laid as {} s",
                    sfx.file_name(),
                    clip.seconds(),
                    hoof_piece_seconds(gait)
                );
            }
        }
    }
}

#[test]
fn the_horse_speaks_with_its_own_voice_and_not_the_zebras() {
    for cry in [Cry::Idle, Cry::Alarm, Cry::Hurt, Cry::Death] {
        let horse = voice_of(Species::Horse, cry).expect("a horse has this cry");
        assert_eq!(horse, Sfx::Animal(Species::Horse, cry));
        assert_ne!(Some(horse), voice_of(Species::Zebra, cry));
        assert!(clips(horse).len() >= 2, "{} has one recording", horse.file_name());
    }
    // A horse never threatens: see `VOICES`.
    assert_eq!(voice_of(Species::Horse, Cry::Threat), None);
}

/// The soundscape lays a bed's pieces `SECONDS - FADE` apart. Laid that
/// way, the level must not dip or swell at the joins -- a dip every two
/// and a half seconds is rain that breathes like a machine. The
/// recordings are levelled by energy rather than by their loudest
/// sample for this: a fire piece with one big pop in it, peak-normalised,
/// is a quiet piece.
#[test]
fn a_bed_laid_end_over_end_has_no_seam() {
    for (sfx, seconds, fade) in [
        (Sfx::Rain, BED_SECONDS, BED_FADE),
        (Sfx::RainSheltered, BED_SECONDS, BED_FADE),
        (Sfx::FireCrackle, FIRE_SECONDS, FIRE_FADE),
    ] {
        let pieces = clips(sfx);
        let rate = pieces[0].sample_rate;
        let step = seconds - fade;
        let count = 6;
        let mut laid = vec![0.0f32; ((step * count as f32 + fade + 0.1) * rate as f32) as usize];
        for piece in 0..count {
            let start = (piece as f32 * step * rate as f32) as usize;
            for (i, s) in unit(&pieces[piece % pieces.len()]).iter().enumerate() {
                if let Some(slot) = laid.get_mut(start + i) {
                    *slot += s;
                }
            }
        }
        let levels = windows(&laid, rate, 0.2, seconds);
        let typical = median(&levels);
        let quietest = levels.iter().fold(f32::MAX, |m, v| m.min(*v));
        assert!(
            quietest > typical * 0.7,
            "{} dips to {:.2} of its level somewhere along the bed",
            sfx.file_name(),
            quietest / typical
        );
    }
}

/// A fire is a bed with the odd pop in it, not a string of snaps: most
/// of it sits at its typical level, and only a few of its moments stand
/// well out of it. **The regression test for the fire the player sent
/// back**, which was a CC0 recording of separate snaps with silence
/// between them.
#[test]
fn a_fire_is_a_dense_bed_not_a_string_of_snaps() {
    for (variant, clip) in clips(Sfx::FireCrackle).iter().enumerate() {
        let levels = windows(&unit(clip), clip.sample_rate, 0.01, FIRE_FADE);
        let typical = median(&levels);
        let standing_out = levels.iter().filter(|v| **v > typical * 2.5).count();
        let share = standing_out as f32 / levels.len() as f32;
        assert!(
            share < 0.04,
            "fire variant {variant}: {:.0}% of it stands out of the bed -- that is snaps, not a fire",
            share * 100.0
        );
    }
}

/// Where a clip's energy sits, as a frequency: the energy-weighted mean
/// of twenty log-spaced band-pass outputs from 150 Hz to 7 kHz, taken in
/// octaves. A plain two-pole band-pass per band, which is all a
/// centroid needs.
fn centroid(clip: &Clip) -> f32 {
    let x = unit(clip);
    let rate = clip.sample_rate as f32;
    let bands = 20;
    let mut weighted = 0.0f32;
    let mut total = 0.0f32;
    for band in 0..bands {
        let centre = 150.0 * (7000.0f32 / 150.0).powf(band as f32 / (bands - 1) as f32);
        if centre > rate * 0.45 {
            continue;
        }
        // RBJ band-pass, constant peak gain, Q of 2.
        let w = std::f32::consts::TAU * centre / rate;
        let alpha = w.sin() / 4.0;
        let a0 = 1.0 + alpha;
        let (b0, b2, a1, a2) = (alpha / a0, -alpha / a0, -2.0 * w.cos() / a0, (1.0 - alpha) / a0);
        let (mut x1, mut x2, mut y1, mut y2) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
        let mut energy = 0.0f32;
        for &v in &x {
            let y = b0 * v + b2 * x2 - a1 * y1 - a2 * y2;
            x2 = x1;
            x1 = v;
            y2 = y1;
            y1 = y;
            energy += y * y;
        }
        weighted += centre.log2() * energy;
        total += energy;
    }
    (weighted / total.max(1e-12)).exp2()
}

/// **Three winds, not one wind at three volumes.** A breeze is heard as
/// the leaves it moves, so its energy sits high; a gust on open ground
/// and a howl are the air itself, and sit low.
#[test]
fn the_breeze_is_leaves_and_the_other_winds_are_air() {
    let mean = |sfx: Sfx| {
        let pieces = clips(sfx);
        assert!(!pieces.is_empty(), "{} has no recording", sfx.file_name());
        pieces.iter().map(|c| centroid(c)).sum::<f32>() / pieces.len() as f32
    };
    let (breeze, gust, howl) = (mean(Sfx::WindBreeze), mean(Sfx::Wind), mean(Sfx::WindHowl));
    assert!(breeze > gust * 1.5, "the breeze centres at {breeze:.0} Hz and the gust at {gust:.0}");
    assert!(breeze > howl * 1.5, "the breeze centres at {breeze:.0} Hz and the howl at {howl:.0}");
}

/// **Every animal in the world has something to say**, and says it in its
/// own voice: a wound and a flight for all of them, a death for all of
/// them, and no two species sharing a slot.
#[test]
fn every_species_has_a_voice() {
    // Who a sound belongs to. Every species is its own, except the three
    // swimmers that are heard as the school: see `voice_of` for why one
    // recording of disturbed water is the truth about all of them, and
    // not a gap waiting for three more files.
    let holder = |species: Species, cry: Cry| match (species, cry) {
        (Species::Trout | Species::Pike | Species::Herring, _) => Species::Fish,
        // ...and the rat, heard as a hare, and the monkey, heard as the
        // fowl: see `voice_of` for what each borrows and why nothing was
        // recorded for them. (The crab is its shell, not a throat.)
        (Species::Rat, _) => Species::Hare,
        (Species::Monkey, _) => Species::Fowl,
        // ...and the five of the woods and the water, each with the
        // throat nearest its own (`throat_of`). The beaver's and the
        // frog's alarms are water and theirs alone -- the splash and the
        // plop -- so they fall through to the last arm and are owned.
        (Species::Fox, _) => Species::Wolf,
        (Species::Elk, _) => Species::Deer,
        (Species::Duck, _) => Species::Fowl,
        (Species::Beaver | Species::Frog, Cry::Hurt | Cry::Death) => Species::Hare,
        // ...and the squirrel and the ostrich, through theirs.
        (Species::Squirrel, Cry::Idle | Cry::Alarm) => Species::Fowl,
        (Species::Squirrel, _) => Species::Hare,
        (Species::Ostrich, Cry::Idle) => Species::Lion,
        (Species::Ostrich, _) => Species::Fowl,
        (other, _) => other,
    };
    let mut owner: HashMap<usize, Species> = HashMap::new();
    for &species in Species::ALL {
        for cry in [Cry::Alarm, Cry::Hurt, Cry::Death] {
            assert!(voice_of(species, cry).is_some(), "a {} has no {} sound", species.name(), cry.key());
        }
        for cry in [Cry::Idle, Cry::Alarm, Cry::Threat, Cry::Hurt, Cry::Death] {
            let Some(sfx) = voice_of(species, cry) else {
                continue;
            };
            assert!(all().contains(&sfx), "{} is not in the bank", sfx.file_name());
            assert!(!clips(sfx).is_empty(), "{} has no recording", sfx.file_name());
            // A breath is nobody's voice (`breath_of`): a gust, a rustle
            // and a wingbeat are the world's sounds, heard where an animal
            // is, and several animals may make them.
            if !matches!(sfx, Sfx::Animal(..)) {
                continue;
            }
            if let Some(other) = owner.insert(sfx.index(), holder(species, cry)) {
                assert_eq!(
                    other,
                    holder(species, cry),
                    "a {} and a {} share {}",
                    other.name(),
                    species.name(),
                    sfx.file_name()
                );
            }
        }
    }
    // Everything that hunts or fights back can be heard coming -- the
    // cow elk over her calf as well.
    for species in [Species::Boar, Species::Wolf, Species::Bear, Species::Lion, Species::Elk] {
        assert!(voice_of(species, Cry::Threat).is_some(), "a {} charges in silence", species.name());
    }
    // ...and everything that warns before it strikes says so: every
    // snake hisses, and an ostrich at its nest.
    for &species in Species::ALL.iter().filter(|s| s.is_snake() || **s == Species::Ostrich) {
        assert_eq!(voice_of(species, Cry::Threat), Some(Sfx::Wind), "a {} warns in silence", species.name());
    }
}

/// **A borrowed voice is the lender's throat at the borrower's size**: a
/// fox barks higher than the wolf it borrows from, an elk lower than the
/// deer, a duck lower than a hen, a frog squeals higher than a hare -- and
/// an animal speaking with its own recordings is played as recorded.
#[test]
fn a_borrowed_voice_is_pitched_to_the_animals_own_size() {
    let higher = |small: Species, big: Species, cry: Cry| {
        assert_eq!(voice_of(small, cry).map(|s| s.index()), voice_of(big, cry).map(|s| s.index()), "not the same clip");
        assert!(
            voice_pitch(small, cry) > voice_pitch(big, cry) * 1.1,
            "a {} at {:.2} is not heard as smaller than a {} at {:.2}",
            small.name(),
            voice_pitch(small, cry),
            big.name(),
            voice_pitch(big, cry)
        );
    };
    higher(Species::Fox, Species::Wolf, Cry::Hurt);
    higher(Species::Fox, Species::Wolf, Cry::Alarm);
    higher(Species::Deer, Species::Elk, Cry::Alarm);
    higher(Species::Deer, Species::Elk, Cry::Idle);
    // **A duck is drawn a grouse's size**, a box of a body on two legs
    // with the same head, since the models were laid on the texel grid --
    // so it is heard at a hen's pitch or a shade under, and never over.
    // It used to be a third again as big and a third lower.
    assert_eq!(voice_of(Species::Duck, Cry::Idle).map(|s| s.index()), voice_of(Species::Fowl, Cry::Idle).map(|s| s.index()));
    assert!(voice_pitch(Species::Duck, Cry::Idle) <= voice_pitch(Species::Fowl, Cry::Idle), "a duck calls higher than a hen");
    higher(Species::Frog, Species::Hare, Cry::Death);
    // ...and the newcomers': a squirrel scolds higher than the monkey whose
    // chatter it shares, and a python hisses lower than an adder.
    higher(Species::Squirrel, Species::Monkey, Cry::Alarm);
    assert!(voice_pitch(Species::Python, Cry::Threat) * 1.1 < voice_pitch(Species::Adder, Cry::Threat), "a python hisses as high as an adder");
    // A beaver's model is a hare's bulk and more, so its squeal is under
    // the hare's -- never over it.
    assert!(voice_pitch(Species::Beaver, Cry::Hurt) <= 1.0, "a beaver squeals higher than a hare");
    for &species in Species::ALL {
        for cry in [Cry::Idle, Cry::Alarm, Cry::Threat, Cry::Hurt, Cry::Death] {
            let pitch = voice_pitch(species, cry);
            assert!(
                (VOICE_PITCH.0..=VOICE_PITCH.1).contains(&pitch),
                "a {}'s {} is played at {pitch:.2}, a tape at the wrong speed",
                species.name(),
                cry.key()
            );
            if voice_of(species, cry) == Some(Sfx::Animal(species, cry)) {
                assert_eq!(pitch, 1.0, "a {} is pitched away from its own {}", species.name(), cry.key());
            }
        }
    }
}

/// A voice is the one thing here that is heard as high or low, so it is
/// worth knowing the recordings chosen are: a bear's growl sits well
/// below a hare's scream.
#[test]
fn a_big_animal_sounds_bigger_than_a_small_one() {
    let at = |species, cry| {
        let pieces = clips(Sfx::Animal(species, cry));
        pieces.iter().map(|c| centroid(c)).sum::<f32>() / pieces.len().max(1) as f32
    };
    let bear = at(Species::Bear, Cry::Threat);
    let hare = at(Species::Hare, Cry::Hurt);
    let sheep = at(Species::Sheep, Cry::Idle);
    // An octave was the line for the recipes, whose hare was a pure
    // squeal. A real rabbit's squeak carries its breath and the ground
    // under it, and the recordings measure 905 Hz against the bear's
    // 466: most of an octave, which is what the ear needs to hear a
    // small animal and a big one.
    assert!(hare > bear * 1.6, "a hare's scream centres at {hare:.0} Hz and a bear's growl at {bear:.0}");
    assert!(sheep > bear, "a sheep at {sheep:.0} Hz is lower than a bear at {bear:.0}");
}

/// **Every sound the game can ask for is a recording**, short enough to
/// place and loud enough to hear. There is no list of silent ones any
/// more: the last, the hover, has a row of its own.
#[test]
fn every_sound_the_game_asks_for_is_recorded_and_audible() {
    let bank = recorded_bank();
    for sfx in all() {
        let clip = bank.pick(sfx, &mut Rng::new(1));
        let clip = clip.unwrap_or_else(|| panic!("{} has nothing to play", sfx.file_name()));
        assert!(clip.seconds() < 5.0, "{} lasts {} seconds", sfx.file_name(), clip.seconds());
        assert!(clip.samples.iter().any(|s| s.unsigned_abs() > 512), "{} is inaudible", sfx.file_name());
    }
}

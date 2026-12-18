use super::*;

#[test]
fn a_full_cell_feeding_a_lower_one_sounds_of_flow_but_level_water_does_not() {
    use primitive_shared::fluid::with_depth;
    let flows = |here, east| audible_current((0, 1, 0), with_depth(here), |x, _, z| {
        Some(if (x, z) == (1, 0) { with_depth(east) } else { types::BLOCK_STONE })
    });
    assert!(flows(8, 4));
    assert!(!flows(8, 8));
    assert!(!flows(3, 3));
}

/// **A jump onto rock sounds of rock and a jump into snow of snow.**
/// The landing was a recording of a boot on soil laid over the ground's
/// footstep and trimmed to come out nearly twice as loud as it, so every
/// landing thudded into dirt whatever it landed on (see
/// `landing_sounds`). Weighed the way the mixer weighs them -- the call's
/// gain times the recording's own trim -- at every hardness, because the
/// trim is exactly where the old balance hid.
#[test]
fn a_landing_sounds_like_the_ground_it_lands_on() {
    let trim = |sfx: Sfx| {
        crate::audio::recorded::RECORDINGS
            .iter()
            .find(|row| row.sfx == sfx)
            .map_or(0.0, |row| row.gain)
    };
    let loudest = |material: Material, hardness: f32| {
        landing_sounds(material, hardness)
            .into_iter()
            .map(|(sfx, gain, _)| (sfx, gain * trim(sfx)))
            .fold((Sfx::Land, f32::MIN), |best, next| if next.1 > best.1 { next } else { best })
    };
    for hardness in [0.0, 0.25, 0.5, 0.75, 1.0] {
        for material in [Material::Stone, Material::Snow, Material::Sand, Material::Wood, Material::Gravel] {
            let (sfx, _) = loudest(material, hardness);
            assert!(
                matches!(sfx, Sfx::Material(_, of) if of == material),
                "a landing on {material:?} at hardness {hardness} is loudest as {}",
                sfx.file_name()
            );
        }
        let (stone, _) = loudest(Material::Stone, hardness);
        let (snow, _) = loudest(Material::Snow, hardness);
        assert_ne!(stone, snow, "landing on stone and on snow sound the same at hardness {hardness}");
    }
}

#[test]
fn a_stride_through_water_is_wading_and_never_a_swimming_stroke() {
    for ground in [Material::Dirt, Material::Sand, Material::Stone, Material::Gravel] {
        assert_eq!(stride_sound(true, ground), Sfx::Wade);
        assert_eq!(stride_sound(false, ground), Sfx::Material(Impact::Step, ground));
    }
}

/// **One splash a stroke, at the stroke the figure swims.** A swimmer at a
/// swim's top speed for eighteen seconds strokes ten times on the figure's
/// clock (`player_pose::swim_strokes_per_second`), and is heard ten times,
/// never two splashes nearer than a stroke; one barely moving is not heard
/// at all. It was a splash every 1.05 to 1.45 seconds whatever the arms did.
#[test]
fn a_swimmer_is_heard_once_a_stroke_of_the_figures_and_not_at_all_treading_water() {
    let top = crate::logic::player_pose::SWIM_STROKE_TOP_SPEED;
    let dt = 1.0 / 60.0;
    let mut scape = Soundscape::new();
    let mut heard = Vec::new();
    for frame in 0..(18.0 / dt) as u32 {
        if scape.swim_stroke_due(dt, top) {
            heard.push(frame as f32 * dt);
        }
    }
    let strokes = 18.0 * crate::logic::player_pose::swim_strokes_per_second(top);
    assert!((heard.len() as f32 - strokes).abs() <= 1.0, "{} splashes in 18 s of {strokes} strokes", heard.len());
    for pair in heard.windows(2) {
        assert!(pair[1] - pair[0] >= shortest_swim_gap() - 2.0 * dt, "two splashes {:.2} s apart", pair[1] - pair[0]);
    }
    let mut still = Soundscape::new();
    assert!((0..600).all(|_| !still.swim_stroke_due(dt, 0.1)), "treading water splashes");
}

#[test]
fn a_drain_of_crumbs_is_not_a_punch_a_tick_and_a_blow_is_heard_at_once() {
    let mut scape = Soundscape::new();
    let start = std::time::Instant::now();
    // A sick player: a twentieth of a point twenty times a second, for
    // ten seconds. Heard no more than once in each 0.7 s, and far fewer
    // times than the 200 ticks.
    let mut heard = 0;
    for tick in 0..200u64 {
        if scape.hurt_due(0.05, start + std::time::Duration::from_millis(tick * 50)) {
            heard += 1;
        }
    }
    assert!(heard <= 10, "a drain played the hurt sound {heard} times in ten seconds");
    assert!(heard >= 1, "ten points of health went and nothing was heard");
    // ...and a bite after a quiet second is heard straight away.
    let later = start + std::time::Duration::from_secs(12);
    assert!(scape.hurt_due(2.0, later), "a bite was not heard");
    assert!(!scape.hurt_due(2.0, later + std::time::Duration::from_millis(100)), "two bites 0.1 s apart were both heard");
}
use primitive_shared::types::{ChunkPos, BLOCK_AIR, BLOCK_CAMPFIRE_LIT, BLOCK_STONE};

/// A world one chunk wide, filled to `height` with stone.
fn flat_world(height: usize) -> ChunkManager {
    let mut chunks = ChunkManager::new(4);
    let mut chunk = primitive_shared::types::Chunk::flat(ChunkPos::new(0, 0), primitive_shared::types::BLOCK_GRASS);
    for x in 0..primitive_shared::types::CHUNK_SIZE_X {
        for z in 0..primitive_shared::types::CHUNK_SIZE_Z {
            for y in 0..CHUNK_SIZE_Y {
                chunk.set(x, y, z, if y < height { BLOCK_STONE } else { BLOCK_AIR });
            }
        }
    }
    chunks.insert(chunk);
    chunks
}

#[test]
fn open_sky_is_open_and_a_roof_is_not() {
    let chunks = flat_world(8);
    assert!(sky_visible(&chunks, Vec3::new(4.0, 8.0, 4.0)));

    let mut roofed = flat_world(8);
    let mut chunk = roofed.get(ChunkPos::new(0, 0)).unwrap().clone();
    chunk.set(4, 14, 4, BLOCK_STONE);
    roofed.insert(chunk);
    assert!(!sky_visible(&roofed, Vec3::new(4.5, 8.0, 4.5)));
}

#[test]
fn a_fire_is_found_and_an_unlit_one_is_not() {
    let mut chunks = flat_world(8);
    assert_eq!(nearest_fire(&chunks, Vec3::new(4.5, 8.0, 4.5)), None);

    let mut chunk = chunks.get(ChunkPos::new(0, 0)).unwrap().clone();
    chunk.set(6, 8, 6, BLOCK_CAMPFIRE_LIT);
    chunks.insert(chunk);
    assert_eq!(
        nearest_fire(&chunks, Vec3::new(4.5, 8.0, 4.5)).map(|(cell, _)| cell),
        Some((6, 8, 6))
    );
}

#[test]
fn a_hearth_grows_louder_as_it_catches_and_quiets_again_on_its_last_stick() {
    use primitive_shared::campfire::{flame_for, with_flame};
    let mut chunks = flat_world(8);
    let mut gain = |fuel, degrees, smoky| {
        let mut chunk = chunks.get(ChunkPos::new(0, 0)).unwrap().clone();
        chunk.set(6, 8, 6, with_flame(BLOCK_CAMPFIRE_LIT, flame_for(fuel, degrees, smoky)));
        chunks.insert(chunk);
        nearest_fire(&chunks, Vec3::new(4.5, 8.0, 4.5)).unwrap().1
    };
    let catching = gain(240.0, 30.0, false);
    let steady = gain(220.0, 650.0, false);
    let roaring = gain(620.0, 700.0, false);
    let fading = gain(20.0, 650.0, false);
    assert!(catching > 0.0 && steady > 2.0 * catching && roaring > steady);
    assert!(fading < steady * 0.5 && gain(600.0, 700.0, true) < fading);
}

/// **The owner's `on_blow` is the dig knock**, not a clock beside it: a
/// swing that lands on a block is heard by the hook at the very call the
/// knock is played from, and a swing at the air is not a blow on
/// anything. Here rather than in a scenario because the harness does
/// not run the ear (`frame::sound`) -- it has no sky and no critters.
#[test]
fn a_swing_that_lands_is_heard_by_the_owners_hook_on_the_knock_and_one_at_the_air_is_not() {
    let chunks = flat_world(8);
    let player = crate::logic::physics::Player::new(glam::DVec3::new(4.5, 8.0, 4.5), 4.0);
    let camera = Camera::new(glam::DVec3::new(4.5, 9.6, 4.5), 1.0);
    let sky = Sky::new(0.5, 600.0);
    let audio = Audio::silent();
    let mut ear = Soundscape::new();
    let frame = |digging, swinging, dt| Frame {
        dt,
        player: &player,
        camera: &camera,
        chunks: &chunks,
        sky: &sky,
        weather: Weather::Clear,
        snowing: false,
        health_fraction: 1.0,
        in_world: true,
        digging,
        swinging,
        held: None,
        // A frame this long has a blow come down in it.
        landed: dt > 0.0,
    };
    crate::game::HEARD.with(|h| h.borrow_mut().clear());
    ear.digging(&audio, &frame(None, false, 0.0));
    ear.digging(&audio, &frame(None, true, 10.0));
    assert!(crate::game::HEARD.with(|h| h.borrow().is_empty()), "a swing at the air was a blow on something");
    ear.digging(&audio, &frame(Some((4, 7, 4)), false, 10.0));
    let heard = crate::game::HEARD.with(|h| std::mem::take(&mut *h.borrow_mut()));
    assert_eq!(heard, vec![crate::game::Heard::Blow((4, 7, 4), BLOCK_STONE)]);
}

/// The ground under the feet is the first solid thing *below* them,
/// not whatever shares their cell.
#[test]
fn the_ground_is_what_is_under_the_feet() {
    let chunks = flat_world(8);
    let scape = Soundscape::new();
    assert_eq!(
        scape.ground_material(&chunks, Vec3::new(4.5, 8.0, 4.5)),
        Material::Stone
    );
    // Standing in mid-air over nothing: something plausible rather
    // than a panic.
    assert_eq!(
        scape.ground_material(&chunks, Vec3::new(4.5, 40.0, 4.5)),
        Material::Dirt
    );
}

/// **Rain used to be one steady hiss whatever the wind did.** The
/// drops on the screen already thickened in a squall -- the same
/// `0.65 + 0.5 * strength` this uses -- and the sound of them did
/// not, so the window and the speaker disagreed about the weather.
#[test]
fn rain_thickens_with_the_wind_and_does_not_stop_without_it() {
    let storm = Weather::Storm.intensity();
    let calm = raining(storm, 0.0);
    let squall = raining(storm, 1.0);
    assert!(
        squall.gain > calm.gain * 1.5,
        "a squall is only {:.0}% louder than a dead calm",
        100.0 * (squall.gain / calm.gain - 1.0)
    );
    assert!(squall.drips > calm.drips);
    // ...and the calm end is rain, not silence. Rain with no wind in
    // it is still rain.
    assert!(calm.gain > squall.gain * 0.5, "a calm downpour plays at {:.2}", calm.gain);
    // Heavier weather is heavier at either end of the wind.
    for wind in [0.0f32, 0.5, 1.0] {
        assert!(raining(Weather::Storm.intensity(), wind).gain > raining(Weather::Rain.intensity(), wind).gain);
    }
}

/// **Under a roof the rain is duller, not merely quieter, and in a
/// cave it is gone.** The open bed has the hiss that says "outside";
/// the roof keeps the patter and adds the drip off the eaves; a canopy
/// is the open rain with the leaves dripping on top of it.
#[test]
fn rain_is_heard_by_how_the_player_is_sheltered_from_it() {
    assert_eq!(shelter_from(true, false, 0), Shelter::Open);
    assert_eq!(shelter_from(true, true, 0), Shelter::Canopy);
    assert_eq!(shelter_from(false, false, 3), Shelter::Roofed);
    assert_eq!(shelter_from(false, true, 1), Shelter::Roofed);
    assert_eq!(shelter_from(false, false, 0), Shelter::Enclosed);

    let (open, open_gain, open_drips) = rain_heard(Shelter::Open).unwrap();
    let (roof, roof_gain, roof_drips) = rain_heard(Shelter::Roofed).unwrap();
    let (canopy, _, canopy_drips) = rain_heard(Shelter::Canopy).unwrap();
    assert_eq!(open, Sfx::Rain);
    assert_eq!(canopy, Sfx::Rain);
    assert_eq!(roof, Sfx::RainSheltered, "a roof plays the open-sky rain turned down");
    // A roof drums: the rain is loudest where it lands on something
    // over the player (see `rain_heard`).
    assert!(roof_gain > open_gain);
    assert_eq!(open_drips, 0.0, "the open sky drips off nothing");
    assert!(roof_drips > 0.0 && canopy_drips > 0.0);
    assert!(rain_heard(Shelter::Enclosed).is_none(), "rain is heard at the bottom of a mine");
}

#[test]
fn a_roof_over_the_head_with_sky_beside_it_is_shelter_and_a_cave_is_not() {
    // Open ground.
    let chunks = flat_world(8);
    assert_eq!(shelter_at(&chunks, Vec3::new(8.5, 8.0, 8.5)), Shelter::Open);
    // One slab over the head, sky all round it.
    let mut roofed = flat_world(8);
    let mut chunk = roofed.get(ChunkPos::new(0, 0)).unwrap().clone();
    chunk.set(8, 12, 8, BLOCK_STONE);
    roofed.insert(chunk);
    assert_eq!(shelter_at(&roofed, Vec3::new(8.5, 8.0, 8.5)), Shelter::Roofed);
    // Buried: stone to well over the head everywhere.
    let buried = flat_world(40);
    assert_eq!(shelter_at(&buried, Vec3::new(8.5, 8.0, 8.5)), Shelter::Enclosed);
}

/// **Each wind where it belongs**: the air over open ground, the
/// leaves in a wood, the howl up high or in a storm -- and the storm
/// howls even in a wood. Read off which bed is the largest.
#[test]
fn each_wind_is_heard_where_it_belongs() {
    let meadow = 70.0;
    let loudest = |b: WindBeds| {
        if b.howl >= b.air && b.howl >= b.leaves {
            Sfx::WindHowl
        } else if b.leaves >= b.air {
            Sfx::WindBreeze
        } else {
            Sfx::Wind
        }
    };
    let out = |strength, height, leaves, storm| wind_beds(strength, height, leaves, storm, true, Shelter::Open);
    assert_eq!(loudest(out(0.5, meadow, 0.0, false)), Sfx::Wind, "a fair wind over open ground");
    assert_eq!(loudest(out(0.5, meadow, 0.6, false)), Sfx::WindBreeze, "the same wind among trees");
    assert_eq!(loudest(out(0.6, HIGH_GROUND + 10.0, 0.0, false)), Sfx::WindHowl, "a fair wind on a ridge");
    assert_eq!(loudest(out(0.95, meadow, 0.0, false)), Sfx::WindHowl, "a gale anywhere");
    // A storm in a wood is the leaves roaring *and* the moan over
    // them: the howl has to be there, not on top.
    let storm_wood = out(0.6, meadow, 0.8, true);
    assert!(storm_wood.howl >= storm_wood.leaves * 0.6, "a storm in a wood did not howl: {storm_wood:?}");
}

/// **A calm is quiet**: nothing over open ground, a breath of leaves
/// in a wood, and nothing a gust could be made of in the open.
#[test]
fn a_calm_is_nearly_silent_and_only_a_wood_breathes_in_it() {
    let open = wind_beds(0.05, 70.0, 0.0, false, true, Shelter::Open);
    assert_eq!(open, WindBeds::default(), "a calm meadow had wind in it: {open:?}");
    assert!(gust_for(open, 0.5, 0.5).is_none(), "a gust came out of a calm");
    let wood = wind_beds(0.05, 70.0, 0.8, false, true, Shelter::Canopy);
    assert!(wood.leaves > 0.05 && wood.leaves < 0.3, "a calm wood's leaves at {:.2}", wood.leaves);
    assert_eq!(wood.air, 0.0);
}

/// **A dense wood is no louder than a thin one** -- the bug the owner
/// heard as a roar. The leaves are a level reached by half a ring of
/// trees, not a sum that keeps climbing with every tree there is; and
/// nothing the three beds can add up to passes what a gale in the open
/// is allowed.
#[test]
fn a_dense_wood_is_no_louder_than_a_thin_one() {
    for strength in [0.2f32, 0.5, 0.9] {
        let thin = wind_beds(strength, 70.0, 0.5, false, true, Shelter::Canopy);
        let dense = wind_beds(strength, 70.0, 1.0, false, true, Shelter::Canopy);
        let gale = wind_beds(1.0, 70.0, 0.0, false, true, Shelter::Open);
        let sum = |b: WindBeds| b.air * WIND_BED_GAIN[0] + b.leaves * WIND_BED_GAIN[1] + b.howl * WIND_BED_GAIN[2];
        assert!(sum(dense) <= sum(thin) + 1e-6, "at {strength} the dense wood was louder than the thin one");
        assert!(sum(dense) <= sum(gale) + 1e-6, "at {strength} a wood was louder than a gale in the open");
    }
}

/// **Indoors, the wind is a storm round the walls or nothing.**
#[test]
fn indoors_only_a_storm_is_heard_and_only_through_a_roof() {
    let hut = wind_beds(0.9, 70.0, 0.0, true, false, Shelter::Roofed);
    assert!(hut.howl > 0.0 && hut.air == 0.0 && hut.leaves == 0.0);
    assert_eq!(wind_beds(0.9, 70.0, 0.0, true, false, Shelter::Enclosed), WindBeds::default(), "a mine heard the storm");
    assert_eq!(wind_beds(0.5, 70.0, 0.0, false, false, Shelter::Roofed), WindBeds::default(), "a hut heard a breeze");
}

/// **Several gusts, not one**: across the places and the rolls, the
/// gust comes in at least five different characters -- three
/// recordings at different speeds.
#[test]
fn the_gusts_come_in_several_characters() {
    let mut seen: Vec<(Sfx, i32)> = Vec::new();
    for beds in [
        wind_beds(0.6, 70.0, 0.0, false, true, Shelter::Open),
        wind_beds(0.6, 70.0, 0.9, false, true, Shelter::Canopy),
        wind_beds(0.7, HIGH_GROUND + 10.0, 0.0, false, true, Shelter::Open),
    ] {
        for i in 0..20 {
            for j in 0..10 {
                if let Some(g) = gust_for(beds, i as f32 / 20.0, j as f32 / 10.0) {
                    let character = (g.sfx, (g.pitch * 5.0).round() as i32);
                    if !seen.contains(&character) {
                        seen.push(character);
                    }
                }
            }
        }
    }
    assert!(seen.len() >= 5, "only {} kinds of gust: {seen:?}", seen.len());
}

/// **A drop is water leaving an edge**: none in the open, from a
/// thaw or after a shower; under leaves after rain for a minute and a
/// half and then none.
#[test]
fn nothing_drips_out_of_an_open_sky() {
    let spring_meadow = Air {
        sun: 0.6,
        morning: true,
        warmth: 3.0,
        thaw: 1.0,
        biome: Biome::Plains,
        wet: false,
        shelter: Shelter::Open,
        at_sea: false,
    };
    assert_eq!(eaves_drip(&spring_meadow), 0.0, "a meadow dripped in a thaw");
    assert!(eaves_drip(&Air { shelter: Shelter::Canopy, ..spring_meadow }) > 0.3, "the trees did not drip in a thaw");
    assert_eq!(after_rain(5.0, Shelter::Open), 0.0);
    assert!(after_rain(5.0, Shelter::Canopy) > 0.8);
    assert!(after_rain(60.0, Shelter::Canopy) < 0.15);
    assert_eq!(after_rain(AFTER_RAIN + 1.0, Shelter::Canopy), 0.0, "the leaves dripped for ever");
}

/// **A rustle only for moving through leaves**: nothing standing in a
/// bush, nothing walking in the open, and a run through a thicket both
/// oftener and louder than a creep.
#[test]
fn a_rustle_is_heard_only_when_something_moves_through_foliage() {
    let dt = 1.0 / 60.0;
    let count = |speed: f32, thickness: f32, seconds: f32| {
        let mut brush = Brush::new();
        let mut heard = Vec::new();
        for _ in 0..(seconds / dt) as usize {
            if let Some(gain) = brush.advance(speed * dt, speed, thickness) {
                heard.push(gain);
            }
        }
        heard
    };
    assert!(count(0.0, 1.0, 5.0).is_empty(), "standing in a bush rustled");
    assert!(count(4.0, 0.0, 5.0).is_empty(), "walking in the open rustled");
    let creep = count(1.0, 1.0, 5.0);
    let run = count(4.0, 1.0, 5.0);
    assert!(!creep.is_empty(), "creeping through a bush was silent");
    assert!(run.len() > creep.len() * 2, "a run ({}) is not oftener than a creep ({})", run.len(), creep.len());
    let loudest = |v: &[f32]| v.iter().fold(0.0f32, |m, g| m.max(*g));
    assert!(loudest(&run) > loudest(&creep));
    // Tall stems at the feet are softer than a canopy round the body.
    assert!(loudest(&count(4.0, 0.55, 5.0)) < loudest(&run));
    // Stepping into a bush is heard at once, not a stride later.
    let mut brush = Brush::new();
    assert!(brush.advance(0.05, 2.0, 1.0).is_some(), "the first leaves touched were silent");
}

#[test]
fn leaves_and_tall_stems_brush_and_turf_and_stone_do_not() {
    use primitive_shared::types::{BLOCK_GRASS, BLOCK_LEAVES};
    assert_eq!(brushes(BLOCK_LEAVES), 1.0);
    assert_eq!(brushes(BLOCK_GRASS), 0.0, "turf is walked on, not through");
    assert_eq!(brushes(BLOCK_STONE), 0.0);
    assert_eq!(brushes(BLOCK_AIR), 0.0);
    // **A tuft of meadow grass is silent, a stand of reeds is not.**
    // Every grass-material plant used to rustle, and in a meadow that
    // is nearly every cell: the walk was one long swish that told the
    // player nothing. See `brushes`.
    use primitive_shared::types::{
        BLOCK_BRACKEN, BLOCK_ELEPHANT_GRASS, BLOCK_FEATHER_GRASS, BLOCK_REEDS, BLOCK_TALL_GRASS,
    };
    assert_eq!(brushes(BLOCK_TALL_GRASS), 0.0, "a meadow tuft rustled");
    assert_eq!(brushes(BLOCK_FEATHER_GRASS), 0.0, "a meadow tuft rustled");
    assert!(brushes(BLOCK_BRACKEN) > 0.0, "a two-cell plant went quiet");
    assert!(brushes(BLOCK_REEDS) > 0.0, "reeds went quiet");
    assert!(brushes(BLOCK_ELEPHANT_GRASS) > 0.0, "a grass as tall as a body went quiet");
    let mut chunks = flat_world(8);
    let mut chunk = chunks.get(ChunkPos::new(0, 0)).unwrap().clone();
    chunk.set(4, 9, 4, BLOCK_LEAVES);
    chunks.insert(chunk);
    assert_eq!(foliage_around(&chunks, Vec3::new(4.5, 8.0, 4.5), 1.8), 1.0, "a leaf at chest height");
    assert_eq!(foliage_around(&chunks, Vec3::new(6.5, 8.0, 6.5), 1.8), 0.0);
}

fn animal(id: u32, species: Species, at: Vec3, speed: f32, hurt: f32) -> Heard {
    Heard { id: id as EntityId, species, at: at.as_dvec3(), speed, hurt, attitude: Attitude::Easy }
}

/// Runs `frames` of listening with the same animals, and gathers what
/// was said.
fn listen(voices: &mut Voices, frames: usize, animals: &[Heard], night: bool, rng: &mut Rng) -> Vec<Utterance> {
    (0..frames).flat_map(|_| voices.hear(1.0 / 60.0, animals, (Vec3::ZERO).as_dvec3(), night, rng)).collect()
}

#[test]
fn a_wounded_animal_cries_once_for_each_blow() {
    let mut voices = Voices::new();
    let mut rng = Rng::new(1);
    let at = Vec3::new(5.0, 0.0, 0.0);
    listen(&mut voices, 10, &[animal(1, Species::Boar, at, 0.0, 0.0)], false, &mut rng);
    // The flash goes up and decays over several snapshots.
    let mut cries = Vec::new();
    for hurt in [0.8f32, 0.6, 0.4, 0.2, 0.0] {
        cries.extend(voices.hear(1.0 / 60.0, &[animal(1, Species::Boar, at, 0.0, hurt)], (Vec3::ZERO).as_dvec3(), false, &mut rng));
    }
    let wounds = cries.iter().filter(|c| c.sfx == Sfx::Animal(Species::Boar, Cry::Hurt)).count();
    assert_eq!(wounds, 1, "one blow squealed {wounds} times");
}

#[test]
fn an_animal_gone_just_after_a_blow_dies_aloud_and_one_that_wandered_off_does_not() {
    let at = Vec3::new(6.0, 0.0, 0.0);
    let mut rng = Rng::new(2);

    let mut voices = Voices::new();
    listen(&mut voices, 10, &[animal(7, Species::Deer, at, 0.0, 0.0)], false, &mut rng);
    listen(&mut voices, 2, &[animal(7, Species::Deer, at, 0.0, 1.0)], false, &mut rng);
    let after = listen(&mut voices, 3, &[], false, &mut rng);
    assert!(
        after.iter().any(|c| c.sfx == Sfx::Animal(Species::Deer, Cry::Death)),
        "a deer killed in front of the player died in silence"
    );

    let mut voices = Voices::new();
    listen(&mut voices, 120, &[animal(8, Species::Deer, at, 0.0, 0.0)], false, &mut rng);
    let after = listen(&mut voices, 3, &[], false, &mut rng);
    assert!(after.iter().all(|c| c.sfx != Sfx::Animal(Species::Deer, Cry::Death)), "a deer that left died");
}

#[test]
fn a_herd_that_bolts_raises_one_alarm_not_twenty() {
    let mut voices = Voices::new();
    let mut rng = Rng::new(3);
    let herd: Vec<Heard> = (0..20)
        .map(|i| animal(i, Species::Zebra, Vec3::new(10.0 + i as f32, 0.0, 0.0), 0.5, 0.0))
        .collect();
    // Long enough that every one of them is past its arrival hush.
    listen(&mut voices, 300, &herd, false, &mut rng);
    let bolting: Vec<Heard> = herd
        .iter()
        .map(|h| Heard { speed: Species::Zebra.run_speed(), at: h.at + glam::DVec3::X * 0.2, ..*h })
        .collect();
    let cries = listen(&mut voices, 1, &bolting, false, &mut rng);
    let alarms = cries.iter().filter(|c| c.sfx == Sfx::Animal(Species::Zebra, Cry::Alarm)).count();
    assert_eq!(alarms, 1, "twenty zebras bolting cried {alarms} alarms");
}

#[test]
fn a_boar_running_at_the_player_threatens_and_one_running_off_is_alarmed() {
    let mut rng = Rng::new(4);
    for (towards, expected) in [(true, Cry::Threat), (false, Cry::Alarm)] {
        let mut voices = Voices::new();
        let at = Vec3::new(12.0, 0.0, 0.0);
        listen(&mut voices, 300, &[animal(1, Species::Boar, at, 0.5, 0.0)], false, &mut rng);
        let step = if towards { -0.3 } else { 0.3 };
        let running = animal(1, Species::Boar, at + Vec3::X * step, Species::Boar.run_speed(), 0.0);
        let cries = listen(&mut voices, 1, &[running], false, &mut rng);
        assert!(
            cries.iter().any(|c| c.sfx == Sfx::Animal(Species::Boar, expected)),
            "a boar running {} the player did not {}",
            if towards { "at" } else { "away from" },
            expected.key()
        );
    }
}

/// **A calm meadow is heard now and then, not in chorus**: a flock of a
/// dozen sheep for a minute says something, keeps within the budget, and
/// no one sheep bleats again within a few seconds of itself.
#[test]
fn a_calm_flock_is_heard_now_and_then_not_in_chorus() {
    let mut voices = Voices::new();
    let mut rng = Rng::new(5);
    let flock: Vec<Heard> = (0..12)
        .map(|i| animal(i, Species::Sheep, Vec3::new(4.0 + i as f32, 0.0, 3.0), 0.3, 0.0))
        .collect();
    let dt = 1.0 / 60.0;
    let mut when: Vec<(Vec3, f32)> = Vec::new();
    for frame in 0..3600 {
        for cry in voices.hear(dt, &flock, (Vec3::ZERO).as_dvec3(), false, &mut rng) {
            assert_eq!(cry.sfx, Sfx::Animal(Species::Sheep, Cry::Idle));
            when.push((cry.at.as_vec3(), frame as f32 * dt));
        }
    }
    assert!(when.len() >= 8, "a flock of twelve said {} things in a minute", when.len());
    assert!(
        when.len() as f32 <= 60.0 * CRIES_PER_SECOND + CRY_BURST,
        "a flock of twelve said {} things in a minute",
        when.len()
    );
    for (i, (at, t)) in when.iter().enumerate() {
        for (other_at, other_t) in &when[i + 1..] {
            if at == other_at {
                assert!(other_t - t >= 5.0, "one sheep bleated twice in {:.1} s", other_t - t);
            }
        }
    }
}

#[test]
fn a_pack_circling_in_the_dark_howls_far_oftener_than_one_at_rest() {
    // Two wolves thirty-five blocks off -- past a calm call's reach -- and two
    // at ten: resting, the far pair is never heard and the near pair now
    // and then; walking the ring, both pairs are heard, and the near pair
    // several times as often. The ring is the warning, and a warning
    // that came once a minute would not be one.
    let pack = |stalking: bool| -> Vec<Heard> {
        [(0, 10.0), (1, 11.0), (2, 35.0), (3, 36.0)]
            .iter()
            .map(|&(i, x)| Heard {
                attitude: if stalking { Attitude::Stalking } else { Attitude::Easy },
                ..animal(i, Species::Wolf, Vec3::new(x, 0.0, i as f32), 0.3, 0.0)
            })
            .collect()
    };
    let howls = |stalking: bool| -> (usize, usize) {
        let mut voices = Voices::new();
        let mut rng = Rng::new(9);
        let said = listen(&mut voices, 60 * 60, &pack(stalking), true, &mut rng);
        let is_howl = |c: &&Utterance| c.sfx == Sfx::Animal(Species::Wolf, Cry::Idle);
        let near = said.iter().filter(is_howl).filter(|c| c.at.x < 20.0).count();
        let far = said.iter().filter(is_howl).filter(|c| c.at.x >= 20.0).count();
        (near, far)
    };
    let (resting_near, resting_far) = howls(false);
    let (ringing_near, ringing_far) = howls(true);
    assert_eq!(resting_far, 0, "a resting pack thirty-five blocks off was heard");
    assert!(ringing_far > 0, "a pack circling thirty-five blocks off was never heard");
    assert!(
        ringing_near >= resting_near * 3 && ringing_near >= 6,
        "a circling pack at ten blocks howled {ringing_near} times in a minute, against {resting_near} at rest"
    );
}

#[test]
fn a_wolf_howls_only_after_dark() {
    let pack: Vec<Heard> = (0..4).map(|i| animal(i, Species::Wolf, Vec3::new(10.0, 0.0, i as f32), 0.3, 0.0)).collect();
    let howls = |night: bool| {
        let mut voices = Voices::new();
        let mut rng = Rng::new(6);
        listen(&mut voices, 60 * 120, &pack, night, &mut rng)
            .iter()
            .filter(|c| c.sfx == Sfx::Animal(Species::Wolf, Cry::Idle))
            .count()
    };
    assert_eq!(howls(false), 0, "a wolf howled in daylight");
    assert!(howls(true) > 0, "a pack was silent for two minutes of night");
}

fn frog(attitude: Attitude) -> Heard {
    Heard { attitude, ..animal(1, Species::Frog, Vec3::new(6.0, 0.0, 0.0), 0.0, 0.0) }
}

/// **The hush is the server's, and it is heard**: a frog the server has
/// quietened because something moved near it (`Attitude::Alert`) is a
/// gap in the chorus, and the same frog at ease on a warm night sings.
#[test]
fn a_frog_the_server_has_hushed_does_not_sing_and_one_at_ease_at_night_does() {
    let (night, warm) = (0.9, Some(15.0));
    assert!(calls(&frog(Attitude::Easy), night, false, warm), "a frog at ease on a warm night is silent");
    assert!(calls(&frog(Attitude::Swimming), night, false, warm), "a frog sitting in the water is silent");
    assert!(!calls(&frog(Attitude::Alert), night, false, warm), "a hushed frog sang");
    assert!(!calls(&frog(Attitude::Startled), night, false, warm), "a frog frozen by something near sang");
    // Off for the water is the plop, not the song.
    let going = Heard { speed: Species::Frog.run_speed(), ..frog(Attitude::Easy) };
    assert!(!calls(&going, night, false, warm), "a frog sang on its way into the water");
    // By day it is quiet unless it rains.
    assert!(!calls(&frog(Attitude::Easy), 0.5, false, warm), "a frog sang at noon");
    assert!(calls(&frog(Attitude::Easy), 0.5, true, warm), "a frog was silent in the rain");
    // And nothing else sings in its place.
    let deer = Heard { species: Species::Deer, ..frog(Attitude::Easy) };
    assert!(!calls(&deer, night, false, warm), "a deer croaked");
}

/// **Below eight degrees the marsh is silent**, the night's cooling
/// taken off, whatever the hour -- and before there is any air to ask
/// about there is no chorus either.
#[test]
fn no_frog_sings_in_the_cold() {
    for hour in [0.0, 0.8, 0.95] {
        assert!(!calls(&frog(Attitude::Easy), hour, false, Some(CHORUS_WARMTH_C - 3.0)), "a frog sang at {hour} in a frost");
        assert!(!calls(&frog(Attitude::Easy), hour, true, Some(2.0)), "a frog sang in a cold rain at {hour}");
        assert!(calls(&frog(Attitude::Easy), hour, false, Some(CHORUS_WARMTH_C + 1.0)), "a frog was silent at {hour} on a mild night");
    }
    assert!(!calls(&frog(Attitude::Easy), 0.9, false, None), "a frog sang with no air under the player");
}

/// **A frog is voiced once**: its song is the chorus (`calls`), and a
/// night of frogs at ease says nothing through `Voices` -- no idle, no
/// croak on top of the croak.
#[test]
fn a_frog_at_ease_says_nothing_through_the_voices_because_the_chorus_sings_it() {
    let frogs: Vec<Heard> = (0..4).map(|i| animal(i, Species::Frog, Vec3::new(6.0, 0.0, i as f32), 0.0, 0.0)).collect();
    let mut voices = Voices::new();
    let mut rng = Rng::new(9);
    let said = listen(&mut voices, 60 * 120, &frogs, true, &mut rng);
    assert!(said.is_empty(), "calm frogs said {:?}", said.iter().map(|c| c.sfx.file_name()).collect::<Vec<_>>());
}

/// **Every animal the woods and the water gained is heard at its own
/// size**: the cry `Voices` hands out carries the pitch `bank::voice_pitch`
/// gives it, so a fox's yelp is not the wolf's.
#[test]
fn a_wounded_fox_cries_higher_than_a_wounded_wolf() {
    let cry = |species: Species| {
        let mut voices = Voices::new();
        let mut rng = Rng::new(4);
        let at = Vec3::new(8.0, 0.0, 0.0);
        listen(&mut voices, 10, &[animal(1, species, at, 0.0, 0.0)], false, &mut rng);
        let said = listen(&mut voices, 2, &[animal(1, species, at, 0.0, 1.0)], false, &mut rng);
        *said.iter().find(|c| c.gain > 0.8).expect("no wound cry")
    };
    let (fox, wolf) = (cry(Species::Fox), cry(Species::Wolf));
    assert_eq!(fox.sfx, wolf.sfx, "a fox borrows the wolf's throat");
    assert!(fox.pitch > wolf.pitch * 1.1, "a fox at {:.2} against a wolf at {:.2}", fox.pitch, wolf.pitch);
}

/// A squall is gusts that leave no room between them. Scaling only
/// how loud one is would be a volume knob on a wind that breathes
/// at one rate whatever it is doing.
#[test]
fn the_wind_is_heard_oftener_and_louder_the_harder_it_blows() {
    let (calm_gap, calm_gain) = gusting(0.0);
    let (blowing_gap, blowing_gain) = gusting(1.0);
    assert!(blowing_gap < calm_gap * 0.5, "{blowing_gap:.0}s against {calm_gap:.0}s");
    assert!(blowing_gain > calm_gain * 2.0);
    // Never so often that one gust arrives on top of the last, and
    // never silent: a light air is still air moving.
    assert!(blowing_gap > 7.0, "gusts every {blowing_gap:.0} seconds run together");
    assert!(calm_gain > 0.05, "a calm is silent at {calm_gain:.2}");
    // Monotonic in between, which is the property that makes it a
    // wind rather than three cases.
    let mut last = gusting(0.0);
    for step in 1..=10 {
        let next = gusting(step as f32 / 10.0);
        assert!(next.0 < last.0 && next.1 > last.1, "the wind is not monotonic at {step}");
        last = next;
    }
}

/// Somewhere ordinary, in daylight, in one piece. Every test below
/// changes one thing about it and says what that should sound like.
fn meadow() -> Surroundings {
    Surroundings {
        health_fraction: 1.0,
        outdoors: true,
        height: 70.0,
        weather: Weather::Clear,
        night: false,
        fire_near: false,
        water_share: 0.0,
        leaf_share: 0.0,
        afloat: false,
    }
}

/// **Two states of the game that sound the same are one state as
/// far as the player is concerned.** Rain and a thunderstorm were
/// exactly that until the storm got a recipe of its own, and so
/// were a raft at sea, a wood and a hut with a fire in it, all
/// three of which were `Day`.
#[test]
fn each_place_the_music_knows_about_sounds_like_itself() {
    assert_eq!(mood_for(meadow()), Mood::Day);

    let storm = Surroundings { weather: Weather::Storm, ..meadow() };
    assert_eq!(mood_for(storm), Mood::Storm);
    let rain = Surroundings { weather: Weather::Rain, ..meadow() };
    assert_eq!(mood_for(rain), Mood::Rain);
    assert_ne!(mood_for(storm), mood_for(rain));

    let sea = Surroundings { water_share: 0.9, ..meadow() };
    assert_eq!(mood_for(sea), Mood::Sea);
    // Swimming a channel is being at sea as well, without the ring
    // of probes ever filling up.
    let swimming = Surroundings { afloat: true, water_share: 0.5, ..meadow() };
    assert_eq!(mood_for(swimming), Mood::Sea);
    // ...and a pond in a field is not.
    let pond = Surroundings { water_share: 0.2, ..meadow() };
    assert_eq!(mood_for(pond), Mood::Day);

    let wood = Surroundings { leaf_share: 0.8, ..meadow() };
    assert_eq!(mood_for(wood), Mood::Forest);

    let hut = Surroundings { fire_near: true, outdoors: false, height: 70.0, ..meadow() };
    assert_eq!(mood_for(hut), Mood::Hearth);
    // A fire out in the open is atmosphere rather than a home: the
    // crackle is already playing and the music stays where it was.
    let campfire = Surroundings { fire_near: true, ..meadow() };
    assert_eq!(mood_for(campfire), Mood::Day);
}

/// The order the tests above take for granted, and the two lines in
/// it that were arguments: the sea outranks the night, and the
/// night outranks the forest.
#[test]
fn the_more_specific_place_is_the_one_that_plays() {
    let dying = Surroundings {
        health_fraction: 0.1,
        outdoors: false,
        height: 20.0,
        weather: Weather::Storm,
        fire_near: true,
        ..meadow()
    };
    assert_eq!(mood_for(dying), Mood::Peril, "nearly dying beats everything");

    // A fire with a roof over it beats being underground: a hearth
    // is a place somebody made.
    let camp_in_a_cave = Surroundings {
        outdoors: false,
        height: 20.0,
        fire_near: true,
        ..meadow()
    };
    assert_eq!(mood_for(camp_in_a_cave), Mood::Hearth);

    // ...and a cave without one beats the weather outside it.
    let cave = Surroundings {
        outdoors: false,
        height: 20.0,
        weather: Weather::Storm,
        ..meadow()
    };
    assert_eq!(mood_for(cave), Mood::Cave);

    let night_crossing = Surroundings { night: true, water_share: 0.9, ..meadow() };
    assert_eq!(mood_for(night_crossing), Mood::Sea, "a crossing is still a crossing");

    let wood_at_night = Surroundings { night: true, leaf_share: 0.9, ..meadow() };
    assert_eq!(mood_for(wood_at_night), Mood::Night, "the dark is what changed");
}

/// A mood must survive a few frames of being true before it is sent,
/// or the composer spends the whole session fading.
#[test]
fn a_mood_has_to_hold_before_it_counts() {
    let audio = Audio::silent();
    let mut scape = Soundscape::new();
    scape.mood = Mood::Day;
    scape.push_mood(&audio, Mood::Cave, 1.0);
    assert_eq!(scape.mood, Mood::Day, "one second was enough");
    scape.push_mood(&audio, Mood::Cave, 1.0);
    scape.push_mood(&audio, Mood::Cave, 1.5);
    assert_eq!(scape.mood, Mood::Cave);

    // ...and a flicker resets the clock rather than accumulating.
    scape.push_mood(&audio, Mood::Day, 2.0);
    scape.push_mood(&audio, Mood::Night, 0.1);
    scape.push_mood(&audio, Mood::Day, 2.0);
    assert_eq!(scape.mood, Mood::Cave);
}

fn summer_night() -> Night {
    Night { sun: -0.6, warmth: 20.0, biome: Biome::Plains, wet: false, shelter: Shelter::Open, at_sea: false }
}

#[test]
fn crickets_sing_on_a_warm_night_in_the_grass() {
    assert!(cricket_chorus(&summer_night()) > 0.9);
    for biome in [Biome::Steppe, Biome::Savanna] {
        assert!(cricket_chorus(&Night { biome, ..summer_night() }) > 0.9, "{biome:?} is silent");
    }
}

#[test]
fn crickets_are_silent_by_day_in_the_cold_in_rain_underground_and_at_sea() {
    let night = summer_night();
    let silent = [
        ("noon", Night { sun: 0.9, ..night }),
        ("a frosty night", Night { warmth: 2.0, ..night }),
        ("a winter night", Night { warmth: -10.0, ..night }),
        ("rain", Night { wet: true, ..night }),
        ("a mine", Night { shelter: Shelter::Enclosed, ..night }),
        ("the sea", Night { at_sea: true, ..night }),
        ("the ocean", Night { biome: Biome::Ocean, ..night }),
        ("the tundra", Night { biome: Biome::Tundra, ..night }),
    ];
    for (what, n) in silent {
        assert_eq!(cricket_chorus(&n), 0.0, "crickets sang in {what}");
    }
}

#[test]
fn a_wood_a_desert_and_a_hut_hear_fewer_crickets_than_a_meadow() {
    let meadow = cricket_chorus(&summer_night());
    for (what, n) in [
        ("a forest", Night { biome: Biome::Forest, ..summer_night() }),
        ("a desert", Night { biome: Biome::Desert, ..summer_night() }),
        ("a hut", Night { shelter: Shelter::Roofed, ..summer_night() }),
    ] {
        let there = cricket_chorus(&n);
        assert!(there > 0.0 && there < meadow * 0.6, "{what} heard {there:.2} against a meadow's {meadow:.2}");
    }
}

#[test]
fn the_crickets_fade_in_through_dusk_rather_than_switching_on() {
    let at = |sun: f32| cricket_chorus(&Night { sun, ..summer_night() });
    assert_eq!(at(0.2), 0.0, "singing in the evening sun");
    let dusk = at(0.0);
    assert!(dusk > 0.1 && dusk < 0.9, "at sunset the chorus is {dusk:.2}, not a fade");
    assert!(at(-0.2) > 0.99);
    // ...and a mild night is a thinner chorus than a hot one.
    let mild = cricket_chorus(&Night { warmth: 11.0, ..summer_night() });
    assert!(mild > 0.0 && mild < 0.6);
}

#[test]
fn the_crickets_hush_round_a_moving_player_and_come_back_when_they_stand_still() {
    let dt = 1.0 / 60.0;
    let mut hush = CRICKET_NEAREST;
    hush = cricket_hush(hush, true, dt);
    assert!(hush >= 6.0, "walking through the grass hushed only {hush:.1} blocks");
    for _ in 0..60 {
        hush = cricket_hush(hush, false, dt);
    }
    assert!(hush > 5.0, "the crickets trusted a player who stopped a second ago");
    for _ in 0..(60 * 10) {
        hush = cricket_hush(hush, false, dt);
    }
    assert_eq!(hush, CRICKET_NEAREST, "ten seconds of standing still and the near ones are still quiet");
}

#[test]
fn each_pace_of_a_horse_plays_its_own_hoofbeat() {
    use primitive_shared::horse::{GALLOP, TROT, WALK};
    assert_eq!(pace_of(0.0), None);
    assert_eq!(pace_of(0.3), None, "a horse shifting its weight is striding");
    assert_eq!(pace_of(WALK), Some(Gait::Walk));
    assert_eq!(pace_of(TROT), Some(Gait::Trot));
    assert_eq!(pace_of(GALLOP), Some(Gait::Gallop));
    assert_eq!(pace_of(GALLOP * 0.9), Some(Gait::Gallop), "a gallop slowing a little is still a gallop");

    for (speed, gait) in [(WALK, Gait::Walk), (TROT, Gait::Trot), (GALLOP, Gait::Gallop)] {
        for footing in [Footing::Soft, Footing::Hard] {
            let mut hooves = Hoofbeats::new();
            let horse = Hoof { id: 7, at: glam::DVec3::ZERO, speed, footing };
            let beats = hooves.hear(1.0 / 60.0, &[horse]);
            assert_eq!(beats.len(), 1, "a horse setting off at {speed} played {} pieces", beats.len());
            assert_eq!(beats[0].sfx, Sfx::Hoofs(gait, footing));
        }
    }
}

#[test]
fn hoofbeats_follow_one_another_without_a_gap_or_a_pile_up() {
    let dt = 1.0 / 60.0;
    let mut hooves = Hoofbeats::new();
    let horse = Hoof { id: 1, at: glam::DVec3::ZERO, speed: primitive_shared::horse::TROT, footing: Footing::Soft };
    let mut starts = Vec::new();
    for frame in 0..(60 * 6) {
        if !hooves.hear(dt, &[horse]).is_empty() {
            starts.push(frame as f32 * dt);
        }
    }
    let piece = bank::hoof_piece_seconds(Gait::Trot);
    for pair in starts.windows(2) {
        let gap = pair[1] - pair[0];
        assert!((gap - (piece - 0.03)).abs() < 0.04, "trot pieces {gap:.2} s apart and {piece} s long");
    }
    // Standing: nothing. Breaking into a gallop: at once.
    assert!(hooves.hear(dt, &[Hoof { speed: 0.0, ..horse }]).is_empty());
    let gallop = Hoof { speed: primitive_shared::horse::GALLOP, ..horse };
    hooves.hear(dt, &[Hoof { speed: primitive_shared::horse::TROT, ..horse }]);
    let broke = hooves.hear(dt, &[gallop]);
    assert_eq!(broke.len(), 1, "a horse breaking into a gallop waited for the trot to finish");
    assert_eq!(broke[0].sfx, Sfx::Hoofs(Gait::Gallop, Footing::Soft));
}

#[test]
fn stone_and_boards_ring_under_a_hoof_and_earth_does_not() {
    assert_eq!(Footing::of(Material::Stone), Footing::Hard);
    assert_eq!(Footing::of(Material::Wood), Footing::Hard);
    for soft in [Material::Dirt, Material::Grass, Material::Sand, Material::Snow, Material::Gravel] {
        assert_eq!(Footing::of(soft), Footing::Soft, "{soft:?}");
    }
}

#[test]
fn a_horse_snorts_at_a_player_walking_up_to_it_and_not_again_at_once() {
    let mut voices = Voices::new();
    let mut rng = Rng::new(3);
    let dt = 1.0 / 60.0;
    let far = [animal(1, Species::Horse, Vec3::new(10.0, 0.0, 0.0), 0.0, 0.0)];
    let close = [animal(1, Species::Horse, Vec3::new(2.0, 0.0, 0.0), 0.0, 0.0)];
    // Seen from a distance first. Half a second in all, well inside the
    // second before the first calm call is even considered, so any snort
    // here is the approach.
    voices.hear(dt, &far, glam::DVec3::ZERO, false, &mut rng);
    let said = voices.hear(dt, &close, glam::DVec3::ZERO, false, &mut rng);
    assert!(
        said.iter().any(|u| u.sfx == Sfx::Animal(Species::Horse, Cry::Idle)),
        "a horse walked up to said nothing"
    );
    // Standing beside it is not walking up to it again.
    let after: Vec<Utterance> = (0..30).flat_map(|_| voices.hear(dt, &close, glam::DVec3::ZERO, false, &mut rng)).collect();
    assert!(after.is_empty(), "a horse snorted {} more times at somebody standing still", after.len());
    // A sheep walked up to says nothing for it.
    let mut voices = Voices::new();
    voices.hear(dt, &[animal(2, Species::Sheep, Vec3::new(10.0, 0.0, 0.0), 0.0, 0.0)], glam::DVec3::ZERO, false, &mut rng);
    let sheep = voices.hear(dt, &[animal(2, Species::Sheep, Vec3::new(2.0, 0.0, 0.0), 0.0, 0.0)], glam::DVec3::ZERO, false, &mut rng);
    assert!(sheep.is_empty());
}

// ------------------------------------------- the country's own bed

/// Noon in the middle of summer on the steppe: what the cicadas are
/// for.
fn summer_noon() -> Air {
    Air {
        sun: 0.9,
        morning: false,
        warmth: 28.0,
        thaw: 0.0,
        biome: Biome::Steppe,
        wet: false,
        shelter: Shelter::Open,
        at_sea: false,
    }
}

#[test]
fn the_steppe_rings_with_cicadas_at_noon_in_summer_and_is_silent_in_winter() {
    // The season arrives as a temperature and nothing else -- so
    // this is the same place, the same hour, and the only thing
    // moved is what the year did to the air.
    let summer = cicada_chorus(&summer_noon());
    let winter = cicada_chorus(&Air { warmth: 4.0, ..summer_noon() });
    assert!(summer > 0.9, "a summer steppe at noon heard {summer:.2}");
    assert_eq!(winter, 0.0, "the steppe sang in the snow");
}

#[test]
fn cicadas_and_crickets_hand_over_at_dusk_rather_than_singing_together() {
    // The two beds are mirrors of each other in the sun's height: a
    // cicada is the heat of the day and a cricket is the evening. If
    // both were loud at once a July night would be twice as noisy as
    // a July afternoon, which is the wrong way round.
    let warm = 22.0;
    let air = |sun| Air { sun, warmth: warm, biome: Biome::Plains, ..summer_noon() };
    let night = |sun| Night {
        sun,
        warmth: warm,
        biome: Biome::Plains,
        wet: false,
        shelter: Shelter::Open,
        at_sea: false,
    };
    assert!(cicada_chorus(&air(0.9)) > cricket_chorus(&night(0.9)), "noon belonged to the crickets");
    assert!(cricket_chorus(&night(-0.5)) > cicada_chorus(&air(-0.5)), "midnight belonged to the cicadas");
    // ...and at the horizon neither is at full, so the handover is a
    // fade and not a swap.
    assert!(cicada_chorus(&air(0.0)) < 0.2 && cricket_chorus(&night(0.0)) < 0.8);
}

#[test]
fn cicadas_are_silent_in_the_rain_underground_at_sea_and_on_the_ice() {
    let noon = summer_noon();
    for (what, air) in [
        ("rain", Air { wet: true, ..noon }),
        ("a mine", Air { shelter: Shelter::Enclosed, ..noon }),
        ("the open sea", Air { at_sea: true, ..noon }),
        ("the peaks", Air { biome: Biome::SnowyPeaks, ..noon }),
        ("the tundra", Air { biome: Biome::Tundra, ..noon }),
        ("midnight", Air { sun: -0.8, ..noon }),
    ] {
        assert_eq!(cicada_chorus(&air), 0.0, "cicadas sang in {what}");
    }
}

#[test]
fn the_birds_sing_at_either_end_of_the_day_and_hardest_at_dawn() {
    // The one thing this bed tells a player who has lost the clock
    // underground: which end of the day they have come up into.
    let spring = Air {
        sun: 0.0,
        morning: true,
        warmth: 11.0,
        thaw: 1.0,
        biome: Biome::Forest,
        wet: false,
        shelter: Shelter::Open,
        at_sea: false,
    };
    let dawn = dawn_chorus(&spring);
    let dusk = dawn_chorus(&Air { morning: false, ..spring });
    let noon = dawn_chorus(&Air { sun: 0.9, ..spring });
    let midnight = dawn_chorus(&Air { sun: -0.9, ..spring });
    assert!(dawn > 0.9, "a spring dawn in a wood heard {dawn:.2}");
    assert!(dusk > 0.0 && dusk < dawn * 0.7, "dusk sang {dusk:.2} against dawn's {dawn:.2}");
    assert_eq!(noon, 0.0, "the chorus was still going at noon");
    assert_eq!(midnight, 0.0, "the chorus was going at midnight");
}

#[test]
fn a_frozen_morning_has_no_dawn_chorus() {
    // Winter's silence, stated without the word winter: what stops
    // the birds is the frost, which is what the season *is*.
    let frozen = Air {
        sun: 0.0,
        morning: true,
        warmth: 1.0,
        thaw: 0.0,
        biome: Biome::Taiga,
        wet: false,
        shelter: Shelter::Open,
        at_sea: false,
    };
    assert_eq!(dawn_chorus(&frozen), 0.0);
    // ...and the same morning eight degrees warmer is not silent.
    assert!(dawn_chorus(&Air { warmth: 11.0, ..frozen }) > 0.0);
}

#[test]
fn a_thaw_drips_and_a_wet_autumn_at_the_same_temperature_does_not() {
    // The whole reason `thawing` exists: no temperature can tell a
    // March morning from a November one, and a drip belongs to only
    // one of them.
    use primitive_shared::season::{MIDSUMMER_DAY_OF_YEAR, WORLD_OPENS_ON_DAY, YEAR_DAYS};
    let quarter = YEAR_DAYS / 4.0;
    // Midwinter is half a year from midsummer; a quarter of a year
    // after it is the spring equinox, and a quarter before it is the
    // autumn one. Converted out of the year's own days into a
    // world's, which is what the game counts.
    let midwinter = MIDSUMMER_DAY_OF_YEAR + YEAR_DAYS / 2.0 - WORLD_OPENS_ON_DAY;
    let spring = thawing(midwinter + quarter);
    let autumn = thawing(midwinter - quarter);
    assert!(spring > 0.95, "the spring equinox thawed at {spring:.2}");
    assert_eq!(autumn, 0.0, "the year was thawing in the autumn");

    let air = |thaw| Air {
        sun: 0.4,
        morning: true,
        warmth: 3.0,
        thaw,
        biome: Biome::Taiga,
        wet: false,
        shelter: Shelter::Roofed,
        at_sea: false,
    };
    assert!(eaves_drip(&air(spring)) > 0.5, "nothing ran off the eaves in a thaw");
    assert_eq!(eaves_drip(&air(autumn)), 0.0, "the eaves dripped in October");
}

#[test]
fn nothing_drips_while_it_is_still_frozen_or_once_the_snow_has_gone() {
    let thawing_taiga = Air {
        sun: 0.4,
        morning: true,
        warmth: 3.0,
        thaw: 1.0,
        biome: Biome::Taiga,
        wet: false,
        shelter: Shelter::Roofed,
        at_sea: false,
    };
    assert!(eaves_drip(&thawing_taiga) > 0.0);
    for (what, air) in [
        ("a hard frost", Air { warmth: -4.0, ..thawing_taiga }),
        ("a warm week later", Air { warmth: 14.0, ..thawing_taiga }),
        ("a desert", Air { biome: Biome::Desert, ..thawing_taiga }),
        ("rain", Air { wet: true, ..thawing_taiga }),
        ("a mine", Air { shelter: Shelter::Enclosed, ..thawing_taiga }),
    ] {
        assert_eq!(eaves_drip(&air), 0.0, "the eaves dripped in {what}");
    }
}

#[test]
fn no_bed_ever_jumps_however_fast_the_world_changes() {
    // **The test the whole `Level` type exists for.** Every one of
    // these functions is a product of things a player can change in
    // one step -- walk under a roof, cross a biome edge, step out of
    // the rain -- and a gain that followed them frame for frame
    // would click. The level is what stands between the two.
    let dt = 1.0 / 60.0;
    let mut level = Level::default();
    let mut last = 0.0;
    // Full on, full off, full on again, as abruptly as anything can
    // ask.
    for frame in 0..600 {
        let wanted = if (frame / 100) % 2 == 0 { 1.0 } else { 0.0 };
        let now = level.ease(wanted, dt);
        assert!(
            (now - last).abs() <= BED_SLEW * dt + 1e-6,
            "the bed jumped from {last} to {now}"
        );
        last = now;
    }
    // ...and it actually arrives, rather than approaching for ever:
    // a bed at a millionth of full gain is a voice the mixer has
    // spent on silence.
    for _ in 0..600 {
        level.ease(0.0, dt);
    }
    assert_eq!(level.ease(0.0, dt), 0.0, "the bed never reached silence");
}

#[test]
fn no_bed_ever_jumps_over_a_whole_year() {
    // The season turning must not be audible as an event. `Season`
    // is a step function and none of these beds reads it: they read
    // a temperature and `thawing`, both of which are sines. Walked
    // day by day through four years, with the level easing at its
    // own rate, the envelope has to stay continuous over every
    // boundary -- including the one where `Season::at` changes its
    // answer.
    let dt = 1.0 / 60.0;
    let mut level = Level::default();
    let mut last = 0.0;
    let mut worst = 0.0f32;
    let mut seen_a_thaw = false;
    let mut seen_a_dry_spell = false;
    // A tenth of a day at a time, a frame of easing each: fast
    // enough that a step in the underlying function would show as a
    // jump of the whole step.
    for tenth in 0..1600 {
        let world_time = tenth as f32 * 0.1;
        let air = Air {
            sun: 0.4,
            morning: true,
            // The year's own swing, so the temperature moves the way
            // the world moves it.
            warmth: 8.0 + primitive_shared::season::ambient_offset_c(world_time),
            thaw: thawing(world_time),
            biome: Biome::Taiga,
            wet: false,
            shelter: Shelter::Roofed,
            at_sea: false,
        };
        let wanted = eaves_drip(&air);
        seen_a_thaw |= wanted > 0.3;
        seen_a_dry_spell |= wanted == 0.0;
        let now = level.ease(wanted, dt);
        worst = worst.max((now - last).abs());
        last = now;
    }
    assert!(seen_a_thaw, "four years went by without a thaw");
    assert!(seen_a_dry_spell, "the eaves dripped all year round");
    assert!(
        worst <= BED_SLEW * dt + 1e-6,
        "the year turned with a jump of {worst} in the envelope"
    );
}

#[test]
fn a_roof_muffles_every_bed_by_the_same_amount_and_a_mine_silences_them_all() {
    // One answer to "what is over my head", not three -- three
    // copies is three chances to disagree about what a roof is.
    let noon = summer_noon();
    let open = cicada_chorus(&noon);
    let roofed = cicada_chorus(&Air { shelter: Shelter::Roofed, ..noon });
    assert!(roofed > 0.0 && roofed < open * 0.6);
    assert_eq!(heard_through(Shelter::Enclosed), 0.0);
    assert_eq!(heard_through(Shelter::Canopy), heard_through(Shelter::Open));
}

// ------------------------------------------------ the blow and the step

#[test]
fn a_heavier_tool_knocks_slower_and_lower_than_a_light_one() {
    use crate::logic::hand::dig_seconds;
    use primitive_shared::types::{BLOCK_FLINT_KNIFE, BLOCK_IRON_PICKAXE};
    let flint = Some(BLOCK_FLINT_KNIFE);
    let iron = Some(BLOCK_IRON_PICKAXE);
    assert!(
        dig_seconds(iron) > dig_seconds(flint),
        "an iron pick swung at a flint knife's rate"
    );
    // A knife is quicker than a fist (`combat::KNIFE_COOLDOWN_SECS`); a log
    // is the heave a fist is not.
    assert!(
        dig_seconds(Some(primitive_shared::types::BLOCK_LOG)) > dig_seconds(None),
        "a log swung at a fist's rate"
    );
    let (_, flint_gain, flint_pitch) = tool_voice(flint, Material::Stone).expect("a flint knife has a voice");
    let (_, iron_gain, iron_pitch) = tool_voice(iron, Material::Stone).expect("an iron pick has a voice");
    assert!(iron_gain > flint_gain, "the heavier head was the quieter one");
    assert!(iron_pitch < flint_pitch, "the heavier head was the higher one");
}

#[test]
fn the_blow_carries_the_tool_as_well_as_the_block() {
    use primitive_shared::types::{BLOCK_COPPER_AXE, BLOCK_FLINT_KNIFE, BLOCK_STONE};
    // The failure this exists to stop: a flint axe, a copper one and
    // a fist all made the same noise against the same log, which is
    // the whole of what a tool is, gone.
    let flint = tool_voice(Some(BLOCK_FLINT_KNIFE), Material::Wood).expect("a flint knife has a voice");
    let copper = tool_voice(Some(BLOCK_COPPER_AXE), Material::Wood).expect("a copper axe has a voice");
    assert_eq!(flint.0, Material::Stone, "a knapped edge is not stone");
    assert_eq!(copper.0, Material::Metal, "a cast head is not metal");
    // A fist and a block in the hand are not striking heads: setting
    // a slab of stone against a rock face is not a blow with it.
    assert!(tool_voice(None, Material::Stone).is_none(), "an empty hand rang");
    assert!(tool_voice(Some(BLOCK_STONE), Material::Stone).is_none(), "a carried block rang");
    // ...and the tool never drowns the block. The rock is what the
    // player is working on; the tool is under it.
    assert!(copper.1 < 0.4, "the tool was as loud as the block at {}", copper.1);
}

/// **A tool rings only against something hard enough to ring it.** The
/// head's own sound played under every blow whatever it struck, so a
/// copper shovel in a garden clinked like metal on metal and a stone axe
/// (timber, then, by the work it does) knocked like a board into the
/// earth -- "копание земли звучит как дерево". Soil, sand, snow, turf and
/// gravel take the edge in and are all that is heard.
#[test]
fn a_tool_rings_only_against_what_is_hard_enough_to_ring_it() {
    use primitive_shared::types::{
        BLOCK_COPPER_PICKAXE, BLOCK_COPPER_SHOVEL, BLOCK_DIRT, BLOCK_GRASS, BLOCK_LOG, BLOCK_SAND, BLOCK_STONE,
        BLOCK_STONE_AXE,
    };
    let heard = |block, held| -> Vec<Sfx> { blow_sounds(block, Some(held)).into_iter().flatten().map(|(sfx, _, _)| sfx).collect() };
    for soft in [BLOCK_DIRT, BLOCK_GRASS, BLOCK_SAND] {
        for tool in [BLOCK_COPPER_SHOVEL, BLOCK_STONE_AXE] {
            let sounds = heard(soft, tool);
            assert!(
                !sounds.iter().any(|sfx| matches!(sfx, Sfx::Material(_, Material::Wood | Material::Metal | Material::Stone))),
                "{} into {} rang: {sounds:?}",
                types::block_name(tool),
                types::block_name(soft),
            );
        }
    }
    // ...and against rock and timber the head is still there.
    assert!(heard(BLOCK_STONE, BLOCK_COPPER_PICKAXE).contains(&Sfx::Material(Impact::Dig, Material::Metal)));
    assert!(heard(BLOCK_LOG, primitive_shared::types::BLOCK_STONE_PICKAXE).contains(&Sfx::Material(Impact::Dig, Material::Stone)));
}

/// **An axe into a log is a chop, and only a chop.** It was the knock on a
/// board with the axe's stone head laid under it as a second voice, which
/// the owner heard as "strange": neither a blade biting nor a knock. The
/// chop recording has the head in it. Anything else on timber still
/// knocks, and an axe into earth is still the earth.
#[test]
fn an_axe_into_a_log_is_one_chop() {
    use primitive_shared::types::{BLOCK_COPPER_AXE, BLOCK_DIRT, BLOCK_LOG, BLOCK_PLANKS, BLOCK_STONE_AXE};
    let heard = |block, held: Option<BlockId>| -> Vec<Sfx> {
        blow_sounds(block, held).into_iter().flatten().map(|(sfx, _, _)| sfx).collect()
    };
    for axe in [BLOCK_STONE_AXE, BLOCK_COPPER_AXE] {
        assert_eq!(heard(BLOCK_LOG, Some(axe)), vec![Sfx::Chop], "{} into a log", types::block_name(axe));
        assert_eq!(heard(BLOCK_PLANKS, Some(axe)), vec![Sfx::Chop]);
        assert!(!heard(BLOCK_DIRT, Some(axe)).contains(&Sfx::Chop), "an axe into earth chopped");
    }
    assert_eq!(heard(BLOCK_LOG, None), vec![Sfx::Material(Impact::Dig, Material::Wood)], "a fist on a log chopped");
}

/// **Running water is a stream, broad water is a shore, a swamp's pools are
/// silent.** Rivers were pictures: no water made any sound unless the
/// player was in it. See `water_bed` for why the shape of the water
/// decides and not the generator.
#[test]
fn water_is_heard_as_a_stream_a_shore_or_not_at_all() {
    use primitive_shared::worldgen::Biome;
    assert_eq!(water_bed(0.0, false, None), None, "dry land had water in it");
    assert_eq!(water_bed(0.1, false, Some(Biome::Plains)), None, "a still pond sounded like a river");
    assert_eq!(water_bed(0.7, false, Some(Biome::Forest)), None, "an inland lake played ocean surf");
    assert_eq!(water_bed(0.1, false, Some(Biome::River)), Some(Sfx::Stream));
    assert_eq!(water_bed(0.6, false, Some(Biome::Beach)), Some(Sfx::Surf), "the sea was a brook");
    for coast in [Biome::Ocean, Biome::Beach] {
        assert_eq!(water_bed(0.7, true, Some(coast)), Some(Sfx::Surf));
        assert_eq!(water_bed(0.1, true, Some(coast)), None);
    }
    assert_eq!(water_bed(0.6, true, Some(Biome::Plains)), Some(Sfx::Stream), "running water was a shore");
    assert_eq!(water_bed(0.1, false, Some(Biome::Swamp)), None, "a swamp pool babbled");
    assert_eq!(water_bed(OPEN_WATER - 0.01, false, None), None);
}

/// **A spade into a meadow is earth under the grass.** Every blow into turf
/// was the dry-leaf rustle and nothing else, and the sod coming out shed no
/// soil; a tuft of tall grass still has no earth in it.
#[test]
fn a_blow_into_turf_moves_earth_and_a_tuft_does_not() {
    use primitive_shared::types::{BLOCK_GRASS, BLOCK_TALL_GRASS};
    let blow = |block| -> Vec<Sfx> { blow_sounds(block, None).into_iter().flatten().map(|(sfx, _, _)| sfx).collect() };
    let turf = blow(BLOCK_GRASS);
    assert!(turf.contains(&Sfx::Material(Impact::Dig, Material::Grass)), "the roots stopped tearing: {turf:?}");
    assert!(turf.contains(&Sfx::Material(Impact::Dig, Material::Dirt)), "no earth under the turf: {turf:?}");
    assert!(!blow(BLOCK_TALL_GRASS).contains(&Sfx::Material(Impact::Dig, Material::Dirt)), "a tuft had earth in it");

    let broken = |block| {
        let audio = Audio::silent();
        Soundscape::new().on_block_broken(&audio, (0, 0, 0), block);
        let heard = audio.heard.lock().unwrap().clone();
        heard
    };
    assert!(broken(BLOCK_GRASS).contains(&Sfx::Crumble(Material::Dirt)), "a sod came out with no soil falling off it");
    assert!(!broken(BLOCK_TALL_GRASS).contains(&Sfx::Crumble(Material::Dirt)), "a tuft shed soil");
}

#[test]
fn a_creeping_step_is_far_quieter_than_a_sprinting_one() {
    // There is no crouch key in this game, so going slowly *is*
    // creeping, and this ratio is the whole of the mechanic. Stated
    // on the numbers the footfall is played at rather than through a
    // player and a chunk manager.
    let effort = |speed: f32| {
        (speed / primitive_shared::animals::NOMINAL_SPRINT_SPEED).clamp(CREEP_EFFORT, 1.15)
    };
    let creep = effort(0.8);
    let sprint = effort(primitive_shared::animals::NOMINAL_SPRINT_SPEED);
    assert_eq!(creep, CREEP_EFFORT, "a creep was not at the floor");
    assert!(
        sprint > creep * 3.5,
        "a sprint is {sprint:.2} against a creep's {creep:.2}, which nobody would hear as an effort"
    );
}

/// The rain exactly as the soundscape lays it -- the real `ambience`
/// run frame by frame, every rain sound it asked for mixed from the
/// real recordings at the gain it asked for -- under `shelter`, for
/// `seconds`. Mono, before the master volume, pitch taken as played
/// at 1.0 (the jitter is a few per cent). Returns the buffer.
fn rain_as_heard(weather: Weather, shelter: Shelter, seconds: f32) -> Vec<f32> {
    use crate::audio::scene::clips;
    const RATE: u32 = 44_100;
    let chunks = flat_world(8);
    let player = crate::logic::physics::Player::new(glam::DVec3::new(4.5, 8.0, 4.5), 4.0);
    let camera = Camera::new(glam::DVec3::new(4.5, 9.6, 4.5), 1.0);
    let sky = Sky::new(0.5, 600.0);
    let audio = Audio::silent();
    let mut scape = Soundscape::new();
    let banks: Vec<(Sfx, Vec<std::sync::Arc<crate::audio::clip::Clip>>)> =
        [Sfx::Rain, Sfx::RainSheltered, Sfx::RainTick].into_iter().map(|sfx| (sfx, clips(sfx, RATE))).collect();
    let mut turn = [0usize; 3];
    let mut out = vec![0.0f32; (seconds * RATE as f32) as usize];
    let dt = 1.0 / 60.0;
    let mut t = 0.0f32;
    while t < seconds {
        scape.shelter = shelter;
        let frame = Frame {
            dt,
            player: &player,
            camera: &camera,
            chunks: &chunks,
            sky: &sky,
            weather,
            snowing: false,
            health_fraction: 1.0,
            in_world: true,
            digging: None,
            swinging: false,
            held: None,
            landed: false,
        };
        scape.ambience(&audio, &frame);
        let played = std::mem::take(&mut *audio.played.lock().unwrap());
        for p in played {
            let Some(which) = banks.iter().position(|(sfx, _)| *sfx == p.sfx) else { continue };
            let list = &banks[which].1;
            if list.is_empty() {
                continue;
            }
            let clip = &list[turn[which] % list.len()];
            turn[which] += 1;
            let start = (t * RATE as f32) as usize;
            for (i, s) in clip.samples.iter().enumerate() {
                let Some(o) = out.get_mut(start + i) else { break };
                *o += f32::from(*s) / 32767.0 * p.gain;
            }
        }
        t += dt;
    }
    out
}

/// How much of a buffer's energy is above about 4 kHz -- the hiss --
/// in dB against the whole. Two one-pole high-passes in a row.
fn hiss_share(samples: &[f32]) -> f32 {
    let a = (-std::f32::consts::TAU * 4000.0 / 44_100.0).exp();
    let (mut x1, mut y1, mut x2, mut y2) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    let (mut high, mut all) = (0.0f64, 0.0f64);
    for &x in samples {
        let h1 = a * (y1 + x - x1);
        x1 = x;
        y1 = h1;
        let h2 = a * (y2 + h1 - x2);
        x2 = h1;
        y2 = h2;
        high += f64::from(h2 * h2);
        all += f64::from(x * x);
    }
    (10.0 * (high / all.max(1e-12)).log10()) as f32
}

/// **The owner: "the rain is too loud and too noisy".** Before: an
/// open-sky shower at -22.5 dBFS with its hiss (above 4 kHz) at
/// -17.9 dB of it, a storm at -20.4, and a roof six dB *quieter* than
/// the meadow. Held now: the open sky well under the old level and
/// duller, and a roof the loudest place to hear it from.
#[test]
fn open_rain_is_a_murmur_with_drops_in_it_and_a_roof_is_where_it_drums() {
    let level = |weather, shelter| {
        let buffer = rain_as_heard(weather, shelter, 20.0);
        let tail = &buffer[44_100 * 4..];
        (crate::audio::scene::dbfs(tail.iter().copied()), hiss_share(tail))
    };
    let (open, open_hiss) = level(Weather::Rain, Shelter::Open);
    let (storm, _) = level(Weather::Storm, Shelter::Open);
    let (roof, _) = level(Weather::Rain, Shelter::Roofed);
    let (leaves, _) = level(Weather::Rain, Shelter::Canopy);
    assert!(open < -30.0, "a shower under open sky plays at {open:.1} dBFS");
    assert!(storm < -28.0, "a storm under open sky plays at {storm:.1} dBFS");
    assert!(open_hiss < -22.0, "the hiss is {open_hiss:.1} dB of the shower");
    assert!(roof > open, "a roof ({roof:.1}) is quieter than the open sky ({open:.1})");
    assert!(leaves > open, "leaves overhead ({leaves:.1}) are no louder than the open sky ({open:.1})");
}

#[test]
#[ignore = "a measurement, printed; run by hand"]
fn measure_the_rain_as_heard() {
    for weather in [Weather::Rain, Weather::Storm] {
        for shelter in [Shelter::Open, Shelter::Canopy, Shelter::Roofed] {
            let buffer = rain_as_heard(weather, shelter, 30.0);
            let tail = &buffer[44_100 * 4..];
            println!(
                "{weather:?} {shelter:?}: rms {:6.1} dBFS, hiss {:6.1} dB",
                crate::audio::scene::dbfs(tail.iter().copied()),
                hiss_share(tail)
            );
        }
    }
}

/// **Snow falls in silence.** Under a snowfall the soundscape played the
/// rain whole -- the bed, the patter round the feet, the drips -- because
/// it asked whether the sky was wet and not what was coming out of it. A
/// storm over a snowfield is the wind and nothing landing.
#[test]
fn a_snowfall_plays_none_of_the_rain() {
    let chunks = flat_world(8);
    let player = crate::logic::physics::Player::new(glam::DVec3::new(4.5, 8.0, 4.5), 4.0);
    let camera = Camera::new(glam::DVec3::new(4.5, 9.6, 4.5), 1.0);
    let sky = Sky::new(0.5, 600.0);
    let audio = Audio::silent();
    for snowing in [false, true] {
        let mut scape = Soundscape::new();
        let mut rain = 0;
        for _ in 0..(20 * 60) {
            scape.shelter = Shelter::Open;
            let frame = Frame {
                dt: 1.0 / 60.0,
                player: &player,
                camera: &camera,
                chunks: &chunks,
                sky: &sky,
                weather: Weather::Rain,
                snowing,
                health_fraction: 1.0,
                in_world: true,
                digging: None,
                swinging: false,
                held: None,
                landed: false,
            };
            scape.ambience(&audio, &frame);
            rain += std::mem::take(&mut *audio.played.lock().unwrap())
                .iter()
                .filter(|p| matches!(p.sfx, Sfx::Rain | Sfx::RainSheltered | Sfx::RainTick))
                .count();
        }
        assert_eq!(rain > 0, !snowing, "snowing {snowing}: {rain} pieces of rain in twenty seconds");
    }
}

#[test]
fn bare_sand_carries_no_chorus_and_anything_growing_does() {
    // «В пустыне, где нет ничего, звук треска деревьев и леса»: the
    // critters sing from what grows, and a dune has none of it.
    use primitive_shared::types as t;
    for bare in [t::BLOCK_AIR, t::BLOCK_SAND, t::BLOCK_STONE, t::BLOCK_GRAVEL, t::BLOCK_KELP] {
        assert!(!grows(bare), "{} counts as somewhere to sing from", t::block_name(bare));
    }
    for green in [t::BLOCK_LEAVES, t::BLOCK_SAXAUL_LEAVES, t::BLOCK_TALL_GRASS, t::BLOCK_BUSH_LEAVES, t::BLOCK_GRASS] {
        assert!(grows(green), "{} is not counted as growing", t::block_name(green));
    }
    assert_eq!(vegetation(0.0), 0.0, "an empty ring still carries a chorus");
    assert_eq!(vegetation(0.25), 1.0, "a quarter of the ring green is not yet a whole chorus");
    assert!(vegetation(0.1) > 0.0 && vegetation(0.1) < 1.0);
}

use super::*;

/// Where a biome sits on the cold-to-hot scale.
///
/// **Temperature only.** Humidity is the other axis and it is
/// allowed to change fast: dry steppe bordering desert is what the
/// edge of a desert looks like, and a wood giving way to open plain
/// over a few paces is a wood ending. The complaint is about
/// *temperature* -- sand against snow -- and mixing the two axes
/// into one number would have this refuse honest terrain while
/// still missing the case it was written for.
///
/// `None` for the ones climate does not choose: the sea and its
/// shore are picked by height alone and may touch anything, and
/// bare rock above the treeline is what a mountain is under the
/// snow -- it belongs between the two rather than on the scale.
fn warmth(biome: Biome) -> Option<i32> {
    Some(match biome {
        // Water and rock are off the scale: a river runs through
        // whatever country it is in, so it may touch any of them.
        Biome::Ocean | Biome::River | Biome::Beach | Biome::Mountains => return None,
        Biome::SnowyPeaks | Biome::IceSheet => 0,
        // A bog is cold country, and belongs on the step with the
        // taiga and the tundra it borders. This scale is four
        // coarse bands and exists to catch sand touching snow, not
        // to rank the cold biomes against each other.
        Biome::Tundra | Biome::Taiga | Biome::Bog => 1,
        // Birch shares the temperate step with the oaks it stands
        // beside. The scale is four coarse bands and exists to catch
        // sand touching snow, not to rank the temperate biomes
        // against each other.
        Biome::DeadForest
        | Biome::Forest
        | Biome::BirchForest
        | Biome::Swamp
        | Biome::Plains
        | Biome::Steppe
        | Biome::Hills => 2,
        Biome::Savanna | Biome::Desert => 3,
    })
}

/// The worst jump between neighbouring columns anywhere in a wide
/// sample, and where it happened.
fn worst_jump(seed: u32, radius: i32) -> (i32, String) {
    let generator = WorldGen::new(seed);
    let mut worst = (0, String::from("nothing"));
    for gz in -radius..radius {
        for gx in -radius..radius {
            let Some(here) = warmth(generator.biome_at(gx, gz)) else {
                continue;
            };
            for (dx, dz) in [(1, 0), (0, 1)] {
                let Some(next) = warmth(generator.biome_at(gx + dx, gz + dz)) else {
                    continue;
                };
                let jump = (here - next).abs();
                if jump > worst.0 {
                    worst = (
                        jump,
                        format!(
                            "{} at ({gx},{gz}) touches {} at ({},{})",
                            generator.biome_at(gx, gz).name(),
                            generator.biome_at(gx + dx, gz + dz).name(),
                            gx + dx,
                            gz + dz
                        ),
                    );
                }
            }
        }
    }
    worst
}

/// **The planet has latitude, and the bands are in order.** The
/// player asked for biomes "как в жизни", and this is what that
/// means in one test: it is hot at the equator, cold at the pole,
/// temperate where a temperate world wakes its player, and the
/// latitudes between them pass through the middle rather than jumping.
///
/// **One planet read row by row**, since a seed became one globe
/// (`PLANET_ORIGIN_DEGREES`). It used to lay a world at each latitude
/// and read every one of them at z = 0, because that was the only way
/// a world's origin could be anywhere but forty-five north. A row of
/// the planet *is* a latitude now, so the fields are asked where they
/// actually are -- which is also what would notice if they stopped
/// being, since two rows of one generator cannot quietly share a
/// number the way two generators could.
#[test]
fn it_is_hot_at_the_equator_cold_at_the_pole_and_temperate_where_a_player_starts() {
    let planet = WorldGen::new(1337);
    // Averaged across x, because the weather noise is still a third
    // of the answer: what is being asserted is the *band*, not any
    // one column of it.
    // **Thirty thousand kilometres of row, not six.** The old form
    // sampled three kilometres either side of x = 0 and got away with
    // it because every world was read at z = 0, where the weather is
    // zero by construction. A row of the planet has real weather on it:
    // a province is about eight hundred kilometres across
    // (`scale::WEATHER_SPACING`), so three kilometres of one is a lobe
    // of noise and not a latitude.
    //
    // The length is set by the *flattest* part of the profile rather
    // than by the steepest. Two degrees of latitude near the pole is
    // twelve thousandths of temperature (`WARMTH_BY_LATITUDE`: -0.85 at
    // sixty-six, -1.0 at ninety), so the weather left in the mean has to
    // be under that or the bands read out of order for no reason but
    // noise -- measured at 0.023 over six thousand kilometres of row and
    // under 0.01 over thirty thousand.
    let band = |degrees: i32| -> f64 {
        let row = planet_row(f64::from(degrees));
        let samples: Vec<f64> =
            (-15_000_000..15_000_000).step_by(9_973).map(|gx| planet.temperature(gx, row)).collect();
        samples.iter().sum::<f64>() / samples.len() as f64
    };
    let equator = band(0);
    let home = band(PLANET_ORIGIN_DEGREES);
    let pole = band(90);
    assert!(
        equator > home && home > pole,
        "the bands are out of order: equator {equator:.2}, home {home:.2}, pole {pole:.2}"
    );
    assert!(equator > 0.4, "the tropics are not hot: {equator:.2}");
    assert!(pole < -0.4, "the pole is not cold: {pole:.2}");
    assert!(
        (FREEZING..=HOT).contains(&home),
        "a temperate world starts its player in {home:.2}, not in temperate country"
    );

    // ...and the whole way between them is ordered: two degrees further
    // from the equator is never warmer, and never colder by more than a
    // tenth -- a quarter of the temperate band.
    //
    // **Two hundredths of slack on "never warmer", and it is the
    // weather's.** The profile is nearly flat over the first ten degrees
    // (`WARMTH_BY_LATITUDE`: 0.95 at the equator, 0.92 at twelve), so two
    // degrees of it is three thousandths of temperature -- less than what
    // is left of the weather after six thousand kilometres of row have
    // been averaged. The exact form of this property is asked of the
    // latitude term alone, degree by degree, in
    // `the_country_cools_the_same_way_on_both_sides_of_the_equator`;
    // what is asked here is that the *ground's* temperature follows it.
    let mut previous = equator;
    for degrees in (2..=90).step_by(2) {
        let here = band(degrees);
        assert!(
            here <= previous + 0.02 && previous - here < 0.10,
            "{degrees} degrees is {here:.3} after {previous:.3} two degrees nearer the equator"
        );
        previous = here;
    }
}

/// **An equator, not the warm end of a slope.** Latitude was described
/// -- in the guide as well as in the code -- as "north is colder and
/// south is warmer, everywhere on the map", and a player who took that
/// at its word would walk south past the equator expecting heat for
/// ever. The far side cools again, through the same bands, and this is
/// the property that makes the equator an equator.
///
/// **Asked of the latitude term, degree by degree, and then of the
/// ground.** At real scale the rows either side of an equator are a
/// hundred and eleven kilometres a degree apart, so the weather at them
/// is unrelated and an average of it is a lobe of noise; the latitude
/// term is what the property is about, and it has to be the same on both
/// sides exactly. The rows averaged over twenty-four kilometres then say
/// the same of what grows: forty-five degrees north and south are one
/// climate, both far cooler than the equator.
#[test]
fn the_country_cools_the_same_way_on_both_sides_of_the_equator() {
    for seed in [1337u32, 7, 99] {
        let gen = WorldGen::new(seed);
        // Rows of the planet, counted from its equator: a generator is
        // one globe now, so a latitude is a place in it rather than a
        // world of its own. See `PLANET_ORIGIN_DEGREES`.
        let degree = |d: i32| planet_row(f64::from(d));
        let mut before = gen.latitude(degree(0));
        for d in 1..=90 {
            let (north, south) = (gen.latitude(degree(d)), gen.latitude(degree(-d)));
            assert!(
                (north - south).abs() < 1e-9,
                "seed {seed}: {d} degrees north is {north:.4} and {d} south is {south:.4}"
            );
            assert!(
                north <= before + 1e-9,
                "seed {seed}: {d} degrees from the equator is warmer ({north:.4}) than one \
                 degree nearer ({before:.4})"
            );
            before = north;
        }
        // **Six thousand kilometres of row, not twenty-four**, since the
        // Earth's scale. A weather province is about eight hundred
        // kilometres across (`scale::WEATHER_SPACING`), and twenty-four
        // of one at forty-five north against twenty-four of another at
        // forty-five south compared two unrelated provinces -- 0.15
        // apart in seed 1337, which says nothing about the equator. Seven
        // or eight provinces a row is what an average of the weather is.
        let row = |gz: i32| -> f64 {
            let samples: Vec<f64> =
                (-3_000_000..3_000_000).step_by(9_973).map(|gx| gen.temperature(gx, gz)).collect();
            samples.iter().sum::<f64>() / samples.len() as f64
        };
        let (equator, north, south, pole) =
            (row(degree(0)), row(degree(45)), row(degree(-45)), row(degree(90)));
        assert!(equator > 0.4, "seed {seed}: the equator is only {equator:.2}");
        assert!(
            (north - south).abs() < 0.15,
            "seed {seed}: forty-five north is {north:.2} and forty-five south is {south:.2}"
        );
        assert!(north < equator - 0.4, "seed {seed}: forty-five north is {north:.2} beside {equator:.2}");
        assert!(pole < -0.4, "seed {seed}: the pole is only {pole:.2}");
    }
}

/// **The bands in order, in the biomes a player actually walks on.**
/// The test above is about the temperature field; this one is about
/// the ground. A world is laid in the middle of each fifth of the way
/// from the equator to the pole, and fifth by fifth the hot biomes
/// have to fall away and the cold ones rise, with temperate country
/// the commonest climate in the middle fifth -- the temperate zone's.
///
/// The bounds are well inside what `what_each_latitude_is_made_of`
/// measures. Mountains and rivers count as land but belong to no band:
/// they are the relief's, and a range crosses every latitude.
#[test]
fn walking_from_the_equator_to_the_pole_goes_through_hot_then_temperate_then_cold_country() {
    const FIFTHS: usize = 5;
    const HOT_BAND: usize = 0;
    const TEMPERATE: usize = 1;
    const COLD: usize = 2;
    const LAND: usize = 3;
    for seed in [1337u32, 7, 99] {
        let mut counts = [[0u32; 4]; FIFTHS];
        let gen = WorldGen::new(seed);
        for (fifth, degrees) in [9, 27, 45, 63, 81].into_iter().enumerate() {
            // The planet's own row for that latitude, for the reason
            // `it_is_hot_at_the_equator...` gives.
            let row = planet_row(f64::from(degrees));
            // **Across the globe along x, not twenty-four kilometres of
            // it.** A latitude of a real planet is mostly ocean at most
            // meridians: at nine degrees north this seed has no land
            // within twenty-four kilometres of x = 0 at all, and the
            // first form of this measured a tropics that was 0% hot
            // because it was 100% sea. Six thousand kilometres crosses
            // several continents.
            for gz in (row - 12_000..row + 12_000).step_by(600) {
                for gx in (-3_000_000..3_000_000).step_by(59_999) {
                    let height = gen.height_on_planet(gx, gz);
                    // Every biome by name, so a new one is a compile
                    // error here rather than a silent "no band".
                    let band = match gen.biome_from(gx, gz, height) {
                        Biome::Ocean | Biome::Beach => continue,
                        Biome::Mountains | Biome::River => None,
                        Biome::Savanna | Biome::Desert => Some(HOT_BAND),
                        Biome::Forest
                        | Biome::BirchForest
                        | Biome::Plains
                        | Biome::Steppe
                        | Biome::Hills
                        | Biome::DeadForest
                        | Biome::Swamp => Some(TEMPERATE),
                        Biome::Tundra | Biome::Taiga | Biome::Bog | Biome::SnowyPeaks | Biome::IceSheet => {
                            Some(COLD)
                        }
                    };
                    if let Some(band) = band {
                        counts[fifth][band] += 1;
                    }
                    counts[fifth][LAND] += 1;
                }
            }
        }
        let share = |fifth: usize, band: usize| {
            counts[fifth][band] as f64 / counts[fifth][LAND].max(1) as f64
        };
        let last = FIFTHS - 1;
        assert!(share(0, HOT_BAND) > 0.6, "seed {seed}: the tropics are {:.0}% hot", share(0, HOT_BAND) * 100.0);
        assert!(share(0, COLD) < 0.01, "seed {seed}: {:.1}% of the tropics is cold", share(0, COLD) * 100.0);
        assert!(share(last, COLD) > 0.85, "seed {seed}: the pole is {:.0}% cold", share(last, COLD) * 100.0);
        assert!(share(last, HOT_BAND) < 0.01, "seed {seed}: {:.1}% of the pole is hot", share(last, HOT_BAND) * 100.0);
        assert!(
            share(2, TEMPERATE) > share(2, HOT_BAND) && share(2, TEMPERATE) > share(2, COLD),
            "seed {seed}: the middle latitudes are {:.0}% hot, {:.0}% temperate, {:.0}% cold",
            share(2, HOT_BAND) * 100.0,
            share(2, TEMPERATE) * 100.0,
            share(2, COLD) * 100.0
        );
        // Two points of slack: a fifth is a mean over noise, and what
        // is being asserted is the direction, not the step.
        for fifth in 1..FIFTHS {
            assert!(
                share(fifth, HOT_BAND) <= share(fifth - 1, HOT_BAND) + 0.02
                    && share(fifth, COLD) + 0.02 >= share(fifth - 1, COLD),
                "seed {seed}: fifth {fifth} is {:.0}% hot and {:.0}% cold after {:.0}% and {:.0}%",
                share(fifth, HOT_BAND) * 100.0,
                share(fifth, COLD) * 100.0,
                share(fifth - 1, HOT_BAND) * 100.0,
                share(fifth - 1, COLD) * 100.0
            );
        }
    }
}

/// **Spawn is the zone's country by construction, and this is what
/// notices if the construction goes.** See `WorldGen::spawn_column`: the
/// weather is zero at the origin in every world, so the temperature there
/// is the zone's latitude and the search for flat dry land near it finds
/// the promised climate without asking for it. That rests on the noise
/// being sampled unshifted, and a seed-dependent offset added one day for
/// any good reason would put some temperate players' first night in a
/// desert or on the ice -- and, now that a player *chooses* the tropics,
/// some tropical players' first night in the snow, which is worse: it is
/// the game breaking a promise the form made.
///
/// Ten seeds a zone. If the origin stopped being neutral, a third of the
/// temperature would be weather again at spawn and a good share of forty
/// would land in the wrong band.
#[test]
fn every_new_world_wakes_its_player_in_the_climate_its_zone_promised() {
    for &zone in Zone::ALL {
        for seed in 0..10u32 {
            let gen = WorldGen::with_zone(seed, Preset::Normal, zone);
            let (gx, gz) = gen.spawn_column();
            let height = gen.height_at(gx, gz);
            // The climate is a fact about the planet, and the spawn a
            // column of the world: see `WorldGen::on_planet`.
            let (px, pz) = gen.on_planet(gx, gz);
            let temperature = gen.surface_temperature(px, pz, height);
            let biome = gen.biome_at(gx, gz);
            let hot = matches!(biome, Biome::Savanna | Biome::Desert);
            let cold = matches!(biome, Biome::Tundra | Biome::Taiga | Biome::Bog | Biome::SnowyPeaks);
            let kept = match zone {
                Zone::Tropics | Zone::DryBelt => temperature > HOT && !cold,
                Zone::Temperate => (FREEZING..=HOT).contains(&temperature) && !hot && !cold,
                Zone::North => temperature < FREEZING && !hot,
            };
            assert!(
                kept,
                "a {} world of seed {seed} wakes its player in {} at {gx},{gz}, temperature {temperature:.2}",
                zone.name(),
                biome.name()
            );
        }
    }
}

/// **A seed is one planet, and two zones of it are two places on that
/// planet.** The player's report was "the choice changes the world
/// rather than where I wake up": the same seed in two zones used to be
/// the same hills and the same coastline with a different climate
/// painted over them, because every field was read at the world's own z
/// and only the latitude term knew about the zone.
///
/// **Chunk for chunk, not a sample of columns.** The bridge between a
/// world's coordinates and the planet's is crossed in a dozen places
/// (`WorldGen::on_planet`), and a private caller that reaches for a
/// public wrapper by mistake offsets twice -- which shows up as a
/// handful of wrong cells in a chunk that is otherwise right. Whole
/// chunks compared block for block is the only form of this that
/// catches that, and it is why `planet_origin_z` rounds to a chunk.
#[test]
fn two_worlds_of_one_seed_are_two_places_on_one_planet() {
    let home = WorldGen::new(1337);
    for &zone in Zone::ALL {
        let away = WorldGen::with_zone(1337, Preset::Normal, zone);
        let (ox, oz) = away.planet_origin();
        assert_eq!(
            (ox.rem_euclid(CHUNK_SIZE_X as i32), oz.rem_euclid(CHUNK_SIZE_Z as i32)),
            (0, 0),
            "a {} world is laid at {ox},{oz}, which is not a chunk boundary",
            zone.name()
        );
        // The same patch of planet, read once as a chunk of the far
        // world and once as a chunk of the world laid at the planet's
        // own origin.
        let shift = (ox.div_euclid(CHUNK_SIZE_X as i32), oz.div_euclid(CHUNK_SIZE_Z as i32));
        for (cx, cz) in [(0, 0), (3, -2), (-7, 5)] {
            let there = away.generate_chunk(ChunkPos::new(cx, cz));
            let here = home.generate_chunk(ChunkPos::new(cx + shift.0, cz + shift.1));
            let mut wrong = 0;
            for y in 0..CHUNK_SIZE_Y {
                for lz in 0..CHUNK_SIZE_Z {
                    for lx in 0..CHUNK_SIZE_X {
                        wrong += usize::from(there.get(lx, y, lz) != here.get(lx, y, lz));
                    }
                }
            }
            assert_eq!(
                wrong, 0,
                "the {} world's chunk {cx},{cz} differs from the planet under it in {wrong} cells",
                zone.name()
            );
        }
    }
    // ...and the zones are not all the same patch: a tropical world has
    // to be somewhere else, or none of the above proves anything.
    let places: std::collections::BTreeSet<(i32, i32)> = Zone::ALL
        .iter()
        .map(|&zone| WorldGen::with_zone(1337, Preset::Normal, zone).planet_origin())
        .collect();
    assert_eq!(places.len(), Zone::ALL.len(), "two zones were laid in the same place: {places:?}");
}

/// **Nothing that already stands on a disk moves a block.** The planet's
/// own row is forty-five degrees north (`PLANET_ORIGIN_DEGREES`), which
/// is where every world made before the zones existed was laid and
/// where every temperate world is laid now -- so a temperate world's
/// offset is exactly zero and its columns are read at exactly the
/// coordinates they were read at before any of this.
///
/// Zero is not a special case anywhere in the code, which is the point:
/// there is no recorded flag saying "this is an old world", because
/// there is nothing for one to say.
#[test]
fn the_planets_origin_is_where_every_old_world_was_laid() {
    assert_eq!(planet_origin_z(PLANET_ORIGIN_DEGREES), 0);
    assert_eq!(Zone::Temperate.degrees(), PLANET_ORIGIN_DEGREES);
    for scale in [Scale::Regional, Scale::Earth] {
        let gen = WorldGen::with_scale(7, Preset::Normal, Zone::Temperate, scale);
        assert_eq!(gen.planet_origin(), (0, 0), "a temperate world at {scale:?} moved");
        assert_eq!(gen.latitude_degrees(0), Some(PLANET_ORIGIN_DEGREES as f32));
    }
    // A world of no zone at all -- which is what `WorldGen::new` is, and
    // what the menu backdrop and most of the tests here use.
    assert_eq!(WorldGen::new(7).planet_origin(), (0, 0));
}

/// **Why the zone moves the world's frame rather than the player.**
///
/// The obvious way to wake a player in the tropics is to put them at
/// the tropics: one frame for the whole planet, the equator at z = 0,
/// and a spawn at the zone's latitude times `BLOCKS_PER_DEGREE`. A
/// player's position is an `f32`, and this is what that costs -- the
/// measurement, not the argument, because the argument had already been
/// written down once and the question was asked again.
///
/// No anchoring of a single frame gets out of it. The zones span
/// fifty-two degrees, which is five and three quarter million blocks,
/// so wherever the frame's zero is put at least one zone is two million
/// blocks away from it -- and two million is already past the point
/// where a walking step is smaller than the gap between two `f32`s.
#[test]
fn a_single_latitude_frame_would_put_a_walking_player_on_a_grid() {
    /// The gap to the next `f32` at this distance from the origin.
    fn step_of(z: f32) -> f32 {
        f32::from_bits(z.to_bits() + 1) - z
    }
    // A second of walking, integrated at the tick rate the server runs
    // at, exactly as the client integrates a player.
    fn walked(from: f32, speed: f32) -> f32 {
        let mut z = from;
        for _ in 0..20 {
            z += speed / 20.0;
        }
        z - from
    }
    // Where each zone would be with the equator at z = 0, and where it
    // would be with the temperate zone there -- the two anchorings
    // worth trying.
    for anchor in [0, PLANET_ORIGIN_DEGREES] {
        for &zone in Zone::ALL {
            let out = (f64::from(zone.degrees() - anchor) * BLOCKS_PER_DEGREE) as f32;
            if out == 0.0 {
                continue; // the anchor's own zone is exact, and only it
            }
            let step = step_of(out.abs());
            let crouch = walked(out, 1.3);
            println!(
                "[f32] anchored at {anchor}N, the {} zone is at z {out:.0}: \
                 an f32 steps {step}, a second of crouching moves {crouch:.3} of 1.3",
                zone.name()
            );
            assert!(
                step > 0.06 || (crouch - 1.3).abs() > 0.05,
                "{} at {out} would have been fine after all: step {step}, crouch {crouch}",
                zone.name()
            );
        }
    }
    // ...and the frame that was chosen: a player's own coordinates stay
    // near zero whichever zone they picked, because the *world* is what
    // moved. An `f32` is exact to a millimetre out to eight kilometres,
    // which is further than a spawn search ever walks.
    for &zone in Zone::ALL {
        let gen = WorldGen::with_zone(1337, Preset::Normal, zone);
        let (sx, sz) = gen.spawn_column();
        assert!(
            sx.abs() < 8_192 && sz.abs() < 8_192,
            "a {} world wakes its player at {sx},{sz}",
            zone.name()
        );
        assert!(
            (walked(sz as f32, 1.3) - 1.3).abs() < 0.001,
            "crouching at the {} spawn moves {}",
            zone.name(),
            walked(sz as f32, 1.3)
        );
    }
}

/// Where each zone actually wakes its player, and on what: the numbers
/// the report asks for, and the one place they are written down.
#[test]
fn every_zone_wakes_its_player_on_dry_land_at_the_latitude_it_promised() {
    for &zone in Zone::ALL {
        for seed in [1337u32, 7, 99] {
            let gen = WorldGen::with_zone(seed, Preset::Normal, zone);
            let (sx, sz) = gen.spawn_column();
            let (px, pz) = gen.on_planet(sx, sz);
            let height = gen.height_on_planet(px, pz);
            let degrees = gen.latitude_degrees(sz).expect("an ordinary world has a latitude");
            println!(
                "[spawn] {} seed {seed}: world {sx},{sz} = planet {px},{pz}, ground {height}, \
                 {degrees:.3}N, {}",
                zone.name(),
                gen.biome_at(sx, sz).name()
            );
            assert!(height > SEA_LEVEL + 2, "a {} spawn stands at {height}", zone.name());
            assert!(
                (degrees - zone.degrees() as f32).abs() < 0.1,
                "a {} world wakes its player at {degrees}N",
                zone.name()
            );
        }
    }
}

/// **The number on the panel and the climate underfoot are one fact.**
/// `latitude` is the warmth the world is generated from and
/// `latitude_degrees` is the readout a player sees; they are written
/// separately, and this is what holds them together. Let either drift
/// and a player reading 45N is standing in the savanna.
///
/// Across three thousand kilometres either way of a temperate origin,
/// which is every latitude from the equator to the pole and back once --
/// asked of `degrees_north` by row, the way a mod asks it, since no
/// `f32` player gets there.
#[test]
fn the_latitude_on_the_panel_is_the_latitude_the_climate_is_made_of() {
    let gen = WorldGen::new(1337);
    let at = |gz: i32| gen.latitude_degrees(gz).expect("an ordinary world has a latitude");
    for gz in (-15_000_000..15_000_000).step_by(9_973) {
        let degrees = f64::from(at(gz));
        assert!((-90.0..=90.0).contains(&degrees), "at z {gz} the panel reads {degrees}");
        let from_degrees = along_latitude(&WARMTH_BY_LATITUDE, degrees);
        assert!(
            (from_degrees - gen.latitude(gz)).abs() < 1e-3,
            "at z {gz} the panel reads {degrees:.2} but the climate is {:.3}",
            gen.latitude(gz)
        );
    }
    let degree = |d: f64| (d * BLOCKS_PER_DEGREE) as i32;
    assert!((at(0) - 45.0).abs() < 0.01, "a temperate spawn reads {}", at(0));
    assert!(at(degree(-45.0)).abs() < 0.01, "the equator reads {}", at(degree(-45.0)));
    assert!((at(degree(45.0)) - 90.0).abs() < 0.01, "the pole north of spawn reads {}", at(degree(45.0)));
    assert!((at(degree(-135.0)) + 90.0).abs() < 0.01, "the south pole reads {}", at(degree(-135.0)));
    // Over a pole the latitude falls again rather than jumping to the
    // other hemisphere's 90.
    assert!(at(degree(44.1)) > 89.0 && at(degree(45.9)) > 89.0);
    // Every zone's origin reads the zone's own latitude -- to within
    // the eight blocks `planet_origin_z` rounds to a chunk boundary,
    // which is seven hundred-thousandths of a degree.
    for &zone in Zone::ALL {
        let world = WorldGen::with_zone(1337, Preset::Normal, zone);
        let here = world.latitude_degrees(0).expect("an ordinary world has a latitude");
        assert!(
            (here - zone.degrees() as f32).abs() < 1e-3,
            "a {} world wakes at {here} and not at {}",
            zone.name(),
            zone.degrees()
        );
    }
    assert_eq!(WorldGen::with_preset(1337, Preset::Test).latitude_degrees(0), None);
}

/// **Rain comes off the sea.** The other half of the realism ask:
/// the deep interior of a continent is drier than its shore, which
/// is what puts the deserts inland. See `WorldGen::humidity`.
#[test]
fn the_middle_of_a_continent_is_drier_than_its_coast() {
    let gen = WorldGen::new(4242);
    let (mut coastal, mut coastal_n) = (0.0f64, 0.0f64);
    let (mut inland, mut inland_n) = (0.0f64, 0.0f64);
    for gx in (-6000..6000).step_by(53) {
        for gz in (-3000..3000).step_by(101) {
            let continent = gen.continent(gx, gz);
            let humidity = gen.humidity(gx, gz);
            // Just inland of the waterline against the deep
            // interior: the two ends of the same field, which runs
            // -1 (deep ocean) to +1 (middle of a continent).
            if (0.0..0.2).contains(&continent) {
                coastal += humidity;
                coastal_n += 1.0;
            } else if continent > 0.6 {
                inland += humidity;
                inland_n += 1.0;
            }
        }
    }
    assert!(coastal_n > 100.0 && inland_n > 100.0, "not enough of either to compare");
    let (coastal, inland) = (coastal / coastal_n, inland / inland_n);
    assert!(
        coastal > inland + 0.12,
        "the coast is {coastal:.2} and the interior {inland:.2} -- rain does not come off the sea"
    );
}

#[test]
fn the_cold_end_of_the_world_still_exists() {
    // The other half of the fix. Making snow harder to reach must
    // not make it unreachable: a colder threshold that quietly
    // deleted every snowfield would pass the gradient test above
    // for the worst possible reason.
    //
    // **Across the zones, since the globe went to real scale.** One
    // world is one latitude, and a temperate world rightly holds no
    // snowfield in its lowlands and no desert at all; what must still be
    // true is that the *planet* has both, and that a player who chooses
    // the north or the dry belt finds them. So every zone of every seed
    // goes into the one set.
    let mut seen = std::collections::BTreeSet::new();
    for seed in [1337u32, 7, 2024, 99] {
        for &zone in Zone::ALL {
            let generator = WorldGen::with_zone(seed, Preset::Normal, zone);
            for gz in (-6000..6000).step_by(23) {
                for gx in (-200..200).step_by(23) {
                    seen.insert(generator.biome_at(gx, gz).name());
                }
            }
        }
    }
    for wanted in ["snowy peaks", "tundra", "taiga", "desert", "savanna"] {
        assert!(seen.contains(wanted), "{wanted} vanished from the world");
    }
}

#[test]
fn no_biome_ever_touches_one_two_climates_away() {
    // One step is a boundary; two is a place where the map skipped
    // a climate. Sampled over a wide area of several seeds, because
    // the failure is rare per column and certain per world.
    for seed in [1337u32, 7, 2024, 99] {
        let (jump, where_) = worst_jump(seed, 140);
        assert!(
            jump <= 1,
            "seed {seed}: climate jumped {jump} bands -- {where_}"
        );
    }
}

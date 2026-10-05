use super::*;

/// The climate's range over **every zone a world can be laid in**.
///
/// **Across zones rather than across one world**, since the globe went
/// to real scale (`BLOCKS_PER_DEGREE`). One world is one latitude with
/// the weather moving about in it, and asking one world to reach the
/// palette's corners is asking a temperate meadow to be a desert
/// somewhere in it -- which is the stripe the climate was slowed down to
/// get rid of. The palette is the planet's, so the planet is what has to
/// reach its corners: every zone, each sampled wide.
///
/// **The steps are sized to the weather**, which is all x or z has left
/// to say inside one world. Its lobes are seven and a half thousand
/// blocks (`CLIMATE_NOISE_FREQUENCY`); at eight blocks a step a sweep
/// once sampled a single warm patch four hundred times over and reported
/// that the world never gets cold. Two hundred and twenty blocks a step
/// over two hundred steps is forty-four kilometres a side, several lobes
/// both ways.
///
/// **Four kilometres a step since the Earth's scale**, for the same
/// reason one scale up. The local lobes keep only a share of the weather
/// now, and the rest is provinces hundreds of kilometres across
/// (`scale::WEATHER_SPACING`): forty-four kilometres of one of them is
/// one warm patch sampled forty thousand times. Eight hundred kilometres
/// a side is the country a world's players can reach.
fn spread(seed: u32) -> (f32, f32, f32, f32) {
    let (mut t_lo, mut t_hi) = (1.0f32, 0.0f32);
    let (mut h_lo, mut h_hi) = (1.0f32, 0.0f32);
    for &zone in Zone::ALL {
        let gen = WorldGen::with_zone(seed, Preset::Normal, zone);
        for x in -100..100 {
            for z in -100..100 {
                let (t, h) = gen.climate_column(x * 4_000, z * 4_000);
                t_lo = t_lo.min(t);
                t_hi = t_hi.max(t);
                h_lo = h_lo.min(h);
                h_hi = h_hi.max(h);
            }
        }
    }
    (t_lo, t_hi, h_lo, h_hi)
}

#[test]
#[ignore = "a measurement, not an assertion"]
fn climate_spread() {
    for seed in [1337u32, 7, 99] {
        let (t_lo, t_hi, h_lo, h_hi) = spread(seed);
        println!(
            "seed {seed}: temperature {t_lo:.3}..{t_hi:.3}, humidity {h_lo:.3}..{h_hi:.3}"
        );
    }
}

#[test]
fn the_climate_reaches_most_of_its_own_range() {
    // The palette the client paints from spans the whole 0..1
    // square. If the game only ever visits the middle of it, every
    // plant comes out the same colour and the palette is an
    // expensive way to multiply by a constant. Asked of the zones
    // together -- see `spread` for why not of one world.
    let (t_lo, t_hi, h_lo, h_hi) = spread(1337);
    assert!(
        t_hi - t_lo > 0.75,
        "temperature only spans {:.2}..{:.2}",
        t_lo,
        t_hi
    );
    assert!(
        h_hi - h_lo > 0.75,
        "humidity only spans {:.2}..{:.2}",
        h_lo,
        h_hi
    );
}

// ---- how big a climate zone is, measured ----
//
// "The taiga is five hundred metres from the desert" is a claim
// about a *distance*, and the only way to answer it is to walk the
// world and count. Everything below is that walk, and the numbers
// it prints are what `CLIMATE_NOISE_FREQUENCY` and
// `HUMIDITY_NOISE_FREQUENCY` were chosen against -- see their
// doc comments for the results.

/// The height every climate probe is taken at.
///
/// Eight above the waterline: over the four the swamp and bog rules
/// want, under the twenty-two the mountain rule wants. So
/// `land_biome` at this height answers with temperature and
/// humidity and nothing else -- which is the point. A transect of
/// `biome_at` would be measuring the *relief*: a river, a lake
/// shore and a hilltop all change the answer without the climate
/// moving an inch, and folding them in would make a smooth world
/// look choppy and a choppy one look fine.
const PROBE_HEIGHT: i32 = SEA_LEVEL + 8;

/// How far apart the probes on a transect are. Four blocks: fine
/// enough that no zone worth the name is stepped over, coarse
/// enough that a twelve-kilometre walk is three thousand samples.
const PROBE_STEP: i32 = 4;

/// The two things a transect can be classified by, and the reason
/// there have to be two.
///
/// **A biome boundary is not a climate boundary.** Forest, plains
/// and dead wood are one climate at three rainfalls: meeting all
/// three on one afternoon's walk is what a temperate country looks
/// like, and counting those changes as "the climate turned over"
/// would say a world was mottled when it was merely varied. What
/// the scale question is about is the *band* -- cold, temperate,
/// hot -- because that is the pair that cannot be neighbours:
/// taiga and desert.
///
/// So the band is measured for the scale and the biome for the
/// variety, and the two numbers are read together. A world where
/// both are large is boring; where both are small it is the
/// barcode the player complained about; the wanted answer is a
/// large band holding small biomes.
#[derive(PartialEq, Eq, Clone, Copy)]
enum Band {
    Cold,
    Temperate,
    Hot,
}

fn band_at(gen: &WorldGen, gx: i32, gz: i32) -> Band {
    // The same two thresholds `land_biome` splits on, read from
    // there rather than copied -- see `FREEZING`.
    let t = gen.surface_temperature(gx, gz, PROBE_HEIGHT);
    if t < FREEZING {
        Band::Cold
    } else if t > HOT {
        Band::Hot
    } else {
        Band::Temperate
    }
}

/// Where a transect starts. Lines a long way apart, so no two of
/// them are looking at the same lobe of the same noise field.
fn line_start(along_x: bool, line: i32) -> (i32, i32) {
    if along_x {
        (-6_000, line * 900)
    } else {
        (line * 900, -6_000)
    }
}

/// One straight walk, sampled by whatever `probe` asks of a column.
fn transect<T>(
    gen: &WorldGen,
    from: (i32, i32),
    along_x: bool,
    blocks: i32,
    probe: impl Fn(&WorldGen, i32, i32) -> T,
) -> Vec<T> {
    (0..blocks / PROBE_STEP)
        .map(|step| {
            let along = step * PROBE_STEP;
            let (gx, gz) = if along_x {
                (from.0 + along, from.1)
            } else {
                (from.0, from.1 + along)
            };
            probe(gen, gx, gz)
        })
        .collect()
}

/// Mean length in blocks of an unbroken run of one answer along a
/// walk -- the characteristic size of whatever `probe` classifies.
fn mean_run<T: PartialEq>(
    gen: &WorldGen,
    along_x: bool,
    probe: impl Fn(&WorldGen, i32, i32) -> T + Copy,
) -> f64 {
    let mut blocks = 0i64;
    let mut runs = 0i64;
    for line in -6..6 {
        let walk = transect(gen, line_start(along_x, line), along_x, 12_000, probe);
        runs += 1 + walk.windows(2).filter(|w| w[0] != w[1]).count() as i64;
        blocks += 12_000;
    }
    blocks as f64 / runs as f64
}

/// How many blocks a climate band runs for, taken the hard way:
/// the *smaller* of the two directions, because a band that is
/// kilometres long and hundreds of blocks wide is still a stripe.
fn band_size(gen: &WorldGen) -> f64 {
    mean_run(gen, false, band_at).min(mean_run(gen, true, band_at))
}

fn biome_size(gen: &WorldGen) -> f64 {
    let probe = |gen: &WorldGen, gx, gz| gen.land_biome(gx, gz, PROBE_HEIGHT);
    mean_run(gen, false, probe).min(mean_run(gen, true, probe))
}

/// How far a player walks before the country under them changes --
/// the *whole* answer, relief included.
///
/// This is the one the "do not make the world boring" half of the
/// ask is about, and it is deliberately not `biome_size`: the
/// climate fields are only one of the things that decide what you
/// are standing on. A river, a lake shore, a hill that crosses the
/// mountain line and the low ground a marsh needs all change the
/// answer without the climate moving at all, and every one of them
/// turns over in hundreds of blocks rather than thousands. Slowing
/// the climate down is allowed to make a *band* kilometres wide; it
/// is not allowed to make the walk across one featureless.
///
/// **Outside the landforms' open country.** A steppe is flat grass for
/// kilometres and a down country is turf over every crown, and that is
/// what they were asked for ("a wide horizon"): counted here, seed 7's
/// transects went from 186 blocks a run to 320, and that said nothing
/// about whether the rest of the world still changes underfoot. Samples
/// in hill or plain country are taken out -- a wood standing on a plain
/// is as flat as the steppe beside it -- and the edge of that country
/// ends a run as a change of biome does; what is inside it is
/// `landforms_tests`' business.
fn country_size(gen: &WorldGen) -> f64 {
    let run = |along_x: bool| {
        let (mut blocks, mut runs) = (0i64, 0i64);
        for line in -6..6 {
            // Hill or plain country at all, not only where it is a steppe
            // or a down: a wood on plain country stands on a plain too.
            let walk = transect(gen, line_start(along_x, line), along_x, 12_000, |gen: &WorldGen, gx, gz| {
                let (px, pz) = gen.on_planet(gx, gz);
                let (plain, hill) = gen.landform(px, pz, gen.highland(px, pz));
                (plain < 0.1 && hill < 0.1).then(|| gen.biome_at(gx, gz))
            });
            // A run ends at a change of biome and at the edge of open
            // country alike: the meadows either side of a steppe are two
            // meadows, not one run across it.
            let mut last = None;
            for biome in walk {
                let Some(biome) = biome else {
                    last = None;
                    continue;
                };
                if last != Some(biome) {
                    runs += 1;
                }
                last = Some(biome);
                blocks += i64::from(PROBE_STEP);
            }
        }
        blocks as f64 / runs as f64
    };
    run(false).max(run(true))
}

/// The shortest walk, anywhere on the sampled transects, from a
/// column of `a` to a column of `b`.
///
/// Along a line rather than over an area, because that is the
/// player's complaint verbatim: they walked, and the world changed
/// under them too soon.
fn closest_approach(gen: &WorldGen, a: Biome, b: Biome) -> Option<i32> {
    let mut best: Option<i32> = None;
    for along_x in [false, true] {
        for line in -6..6 {
            let start = line_start(along_x, line);
            let walk = transect(gen, start, along_x, 12_000, |gen: &WorldGen, gx, gz| {
                gen.land_biome(gx, gz, PROBE_HEIGHT)
            });
            let (mut last_a, mut last_b) = (None::<i32>, None::<i32>);
            for (step, biome) in walk.iter().enumerate() {
                let at = step as i32 * PROBE_STEP;
                if *biome == a {
                    last_a = Some(at);
                    if let Some(other) = last_b {
                        best = Some(best.map_or(at - other, |b| b.min(at - other)));
                    }
                }
                if *biome == b {
                    last_b = Some(at);
                    if let Some(other) = last_a {
                        best = Some(best.map_or(at - other, |b| b.min(at - other)));
                    }
                }
            }
        }
    }
    best
}

/// ```text
/// cargo test -p primitive_shared --release --lib -- --ignored --nocapture how_big_a_climate_zone_is
/// ```
#[test]
#[ignore = "a measurement, not an assertion"]
fn how_big_a_climate_zone_is() {
    for seed in [1337u32, 7, 99] {
        let gen = WorldGen::new(seed);
        println!(
            "seed {seed}: band {:.0} blocks, biome {:.0} blocks, country {:.0} blocks; \
             taiga to desert {:?}, taiga to savanna {:?}, tundra to savanna {:?}",
            band_size(&gen),
            biome_size(&gen),
            country_size(&gen),
            closest_approach(&gen, Biome::Taiga, Biome::Desert),
            closest_approach(&gen, Biome::Taiga, Biome::Savanna),
            closest_approach(&gen, Biome::Tundra, Biome::Savanna),
        );
    }
}

/// The seeds every assertion below is made against. Three, because
/// one seed is an anecdote and the fields being measured are noise.
const SEEDS: [u32; 3] = [1337, 7, 99];

#[test]
fn crossing_a_climate_band_is_a_journey_of_kilometres() {
    // Three thousand against a measured four thousand: the margin
    // is there because this is a mean over noise and a seed is
    // allowed to be unlucky, not because three is the number that
    // matters. What matters is the order of magnitude -- kilometres
    // rather than the eighteen hundred blocks this replaced.
    for seed in SEEDS {
        let size = band_size(&WorldGen::new(seed));
        assert!(
            size >= 3_000.0,
            "seed {seed}: a climate band is only {size:.0} blocks across"
        );
    }
}

#[test]
fn no_walk_leads_from_a_taiga_to_a_desert_inside_a_kilometre() {
    // The player's complaint, as a test. A conifer forest and a
    // sand sea are the two ends of the temperature range, and
    // nothing on a map puts them within sight of each other -- the
    // one honest exception being height, which this probe excludes
    // by asking every column at the same lowland altitude.
    //
    // Fifteen hundred against a measured eighteen hundred at the
    // worst of three seeds. The pairs are checked in both
    // directions of the transect and for the neighbouring hot
    // biome too, because a desert is only half the hot band and a
    // savanna beside a taiga is the same mistake.
    for seed in SEEDS {
        let gen = WorldGen::new(seed);
        for (cold, hot) in [
            (Biome::Taiga, Biome::Desert),
            (Biome::Taiga, Biome::Savanna),
            (Biome::Tundra, Biome::Savanna),
        ] {
            if let Some(gap) = closest_approach(&gen, cold, hot) {
                assert!(
                    gap >= 1_500,
                    "seed {seed}: {} comes within {gap} blocks of {}",
                    cold.name(),
                    hot.name()
                );
            }
        }
    }
}

#[test]
fn a_slower_climate_did_not_make_the_ground_underfoot_slower() {
    // The other half of the ask, and the one a scale change is most
    // likely to break: a world whose climate is measured in
    // kilometres must not be a world you walk across for kilometres
    // without anything changing.
    //
    // Two hundred blocks against a measured hundred and seven, and
    // against ninety-five before the climate was slowed down at all
    // -- so this asserts that the change cost the world essentially
    // none of its variety, not merely that some is left. See
    // `country_size` for what is being counted and why it is not
    // the climate classification.
    for seed in SEEDS {
        let size = country_size(&WorldGen::new(seed));
        assert!(
            size <= 200.0,
            "seed {seed}: the country only changes every {size:.0} blocks"
        );
    }
}

#[test]
fn one_temperate_country_still_holds_several_kinds_of_ground() {
    // Run length is a mean, and a mean can be held down by a few
    // frantic stretches while the rest of the world is one colour.
    // So this asks the question the other way round: pick the walks
    // that stay inside the temperate band the whole way, and count
    // how many *different* biomes each one meets. Woods, meadows
    // and marshes are one climate at three rainfalls, and a walk
    // through temperate country that meets only one of them is the
    // boring world this change was warned against.
    for seed in SEEDS {
        let gen = WorldGen::new(seed);
        let mut checked = 0;
        for along_x in [false, true] {
            for line in -6..6 {
                let start = line_start(along_x, line);
                let bands = transect(&gen, start, along_x, 3_000, band_at);
                if bands.iter().any(|b| *b != Band::Temperate) {
                    continue;
                }
                let walk = transect(&gen, start, along_x, 3_000, |gen: &WorldGen, gx, gz| gen.biome_at(gx, gz));
                // **A walk on land.** The claim is about temperate
                // *country*, and at the Earth's scale an ocean is
                // thousands of kilometres of water that is temperate by
                // its latitude and one biome by its nature: a line laid
                // out over it is a swim, and it told the test that seed 7
                // held only the sea.
                if walk.iter().filter(|b| **b == Biome::Ocean).count() * 2 > walk.len() {
                    continue;
                }
                // **Nor a walk across a steppe or a down country**, which
                // is one open country for kilometres by design; see
                // `country_size`.
                if walk.iter().filter(|b| matches!(b, Biome::Steppe | Biome::Hills)).count() * 2 > walk.len() {
                    continue;
                }
                let kinds: std::collections::HashSet<Biome> = walk.into_iter().collect();
                assert!(
                    kinds.len() >= 4,
                    "seed {seed}: three kilometres of temperate country hold only {kinds:?}"
                );
                checked += 1;
            }
        }
        assert!(checked > 0, "seed {seed}: no walk stayed temperate throughout");
    }
}

/// Where a new player wakes up, over a hundred seeds of each zone:
/// which biome, which band, and how far from the origin.
///
/// ```text
/// cargo test -p primitive_shared --release --lib -- --ignored --nocapture where_a_new_player_wakes_up
/// ```
#[test]
#[ignore = "a measurement, not an assertion"]
fn where_a_new_player_wakes_up() {
    use std::collections::BTreeMap;
    for &zone in Zone::ALL {
        let mut by_biome: BTreeMap<&str, u32> = BTreeMap::new();
        let mut by_band: BTreeMap<&str, u32> = BTreeMap::new();
        let (mut z_lo, mut z_hi) = (i32::MAX, i32::MIN);
        let (mut t_lo, mut t_hi, mut t_sum) = (f64::MAX, f64::MIN, 0.0);
        let seeds = 0..100u32;
        let count = seeds.len();
        for seed in seeds {
            let gen = WorldGen::with_zone(seed, Preset::Normal, zone);
            let (gx, gz) = gen.spawn_column();
            let height = gen.height_at(gx, gz);
            *by_biome.entry(gen.biome_at(gx, gz).name()).or_default() += 1;
            let t = gen.surface_temperature(gx, gz, height);
            let band = if t < FREEZING {
                "cold"
            } else if t > HOT {
                "hot"
            } else {
                "temperate"
            };
            *by_band.entry(band).or_default() += 1;
            z_lo = z_lo.min(gz);
            z_hi = z_hi.max(gz);
            t_lo = t_lo.min(t);
            t_hi = t_hi.max(t);
            t_sum += t;
        }
        println!("{}: {count} seeds, spawn z {z_lo}..{z_hi}", zone.name());
        println!(
            "  surface temperature at spawn {t_lo:.2}..{t_hi:.2}, mean {:.2}",
            t_sum / count as f64
        );
        println!("  bands: {by_band:?}");
        println!("  biomes: {by_biome:?}");
    }
}

/// What each latitude is made of: a world laid every ten degrees from
/// the equator to the pole, and for each the share of its land that is
/// hot, temperate and cold country, and its commonest biomes.
///
/// **A world per latitude rather than one world walked**, because at
/// real scale the walk is ten thousand kilometres and no world holds it
/// (`BLOCKS_PER_DEGREE`). What a world at a latitude is made of is the
/// honest question now: it is what a player who chose that place lives
/// among.
///
/// ```text
/// cargo test -p primitive_shared --release --lib -- --ignored --nocapture what_each_latitude_is_made_of
/// ```
#[test]
#[ignore = "a measurement, not an assertion"]
fn what_each_latitude_is_made_of() {
    use std::collections::HashMap;
    for seed in SEEDS {
        let mut buckets: Vec<HashMap<Biome, u32>> = vec![HashMap::new(); 10];
        let mut whole: HashMap<Biome, u32> = HashMap::new();
        for (bucket, degrees) in (0..90).step_by(10).enumerate() {
            let gen = WorldGen::at_latitude(seed, degrees + 5);
            for gz in (-12_000..12_000).step_by(480) {
                for gx in (-24_000..24_000).step_by(480) {
                    let height = gen.height_at(gx, gz);
                    let biome = gen.biome_from(gx, gz, height);
                    if matches!(biome, Biome::Ocean | Biome::Beach) {
                        continue;
                    }
                    *buckets[bucket].entry(biome).or_default() += 1;
                    *whole.entry(biome).or_default() += 1;
                }
            }
        }
        let describe = |counts: &HashMap<Biome, u32>| {
            let land: u32 = counts.values().sum();
            let share = |pick: &dyn Fn(Biome) -> bool| {
                counts.iter().filter(|(b, _)| pick(**b)).map(|(_, n)| *n).sum::<u32>() as f32
                    / land.max(1) as f32
                    * 100.0
            };
            let hot = share(&|b| matches!(b, Biome::Savanna | Biome::Desert));
            let cold = share(&|b| {
                matches!(b, Biome::Tundra | Biome::Taiga | Biome::Bog | Biome::SnowyPeaks)
            });
            let temperate = share(&|b| {
                matches!(
                    b,
                    Biome::Forest
                        | Biome::BirchForest
                        | Biome::Plains
                        | Biome::DeadForest
                        | Biome::Swamp
                )
            });
            let mut top: Vec<(Biome, u32)> = counts.iter().map(|(b, n)| (*b, *n)).collect();
            top.sort_by_key(|&(_, n)| std::cmp::Reverse(n));
            let top: Vec<String> = top
                .iter()
                .take(4)
                .map(|(b, n)| format!("{} {:.0}%", b.name(), *n as f32 / land.max(1) as f32 * 100.0))
                .collect();
            format!(
                "hot {hot:.0}% temperate {temperate:.0}% cold {cold:.0}% | {}",
                top.join(", ")
            )
        };
        println!("seed {seed}, every latitude: {}", describe(&whole));
        for (tenth, counts) in buckets.iter().enumerate() {
            println!("  {:>2}5 degrees: {}", tenth, describe(counts));
        }
    }
}

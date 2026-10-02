//! The names of places: continents, seas, ranges, rivers and countries,
//! invented, in the four languages the game is read in, and laid on a
//! planet's overview so the view from orbit can say what it is looking at.
//!
//! ## Hand-made roots, spelled four ways by rule
//!
//! Every name is a *root* written here by hand -- `Kessavar`, `Ilmara`,
//! `Torkun` -- and each language spells the root by a rule (`spell`):
//! Russian in Cyrillic, Polish with its own `sz`, `cz`, `w` and `j`,
//! English as written. Three alternatives were weighed and refused:
//!
//! * **Four hand-written columns per name**, the way `ui::lang` holds a
//!   line. For a word that means something that is the only honest way;
//!   for an invented name it is four chances to drift, and a Russian
//!   player and a Polish one on one server would call the same sea two
//!   unrelated things. A rule makes them one name said in two mouths.
//! * **Names strung from syllables by a generator.** Cheap and unbounded,
//!   and what it makes reads as what it is: `Ka-ru-ka-ru`. The owner asked
//!   for names, not noise, and a person picked every root below for the
//!   sound of the thing it names -- seas soft (`l`, `m`, `n`, vowels),
//!   ranges hard (`k`, `g`, `r`), rivers running (`v`, `sh`, doubled
//!   letters).
//! * **Real names**, the Earth's or old languages'. Refused because this is
//!   not the Earth, and a player who knows a Volga expects one river and
//!   not a planet's worth. Every root was checked against the places a
//!   reader of the four languages would know, and the ones that turned out
//!   to be a town somewhere were changed; the test
//!   `no_name_says_something_rude_in_any_language` keeps the worst accidents
//!   of transliteration out.
//!
//! The roots are written in a small fixed alphabet so the rule has nothing
//! to guess: `a b d e f g h i k l m n o p r s t u v y z` and the pairs
//! `sh ch kh zh ts`. `y` is always a consonant.
//!
//! ## What a planet gets
//!
//! `label_planet` reads an overview (`WorldGen::planet_overview`) and names
//! every landmass worth a name, the biggest mountain belts, the open seas
//! and the great deserts, forests, marshes and ice. The names are dealt
//! from a shuffle of each list keyed by the world's seed, so one seed is
//! one atlas, every time and for every player, and no two continents of one
//! planet share a name (`continents_of_one_planet_never_share_a_name`).

use crate::worldgen::{Biome, PlanetMap};

/// A language a name can be said in. The client's `Language`, without the
/// client: the shared crate has no interface and should not learn one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tongue {
    English,
    /// English with the jargon taken out: "mountains" rather than "range".
    Simple,
    Russian,
    Polish,
}

impl Tongue {
    pub const ALL: [Tongue; 4] = [Tongue::English, Tongue::Simple, Tongue::Russian, Tongue::Polish];
}

/// What kind of place a name is for. Each has its own list of roots.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Continent,
    Sea,
    Range,
    River,
    /// A country named for what covers it; which word goes with it is the
    /// `Country`.
    Region(Country),
}

/// What covers a named region, and so the word its name is said with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Country {
    Desert,
    Ice,
    Forest,
    Marsh,
}

/// Sixty continents, the one list the owner asked to be long: a planet of
/// the Earth's size shows a few dozen landmasses big enough to name, and a
/// name that comes round again on the next seed is a name a player notices.
pub const CONTINENTS: &[&str] = &[
    "Aranu", "Belhor", "Kessavar", "Dunmara", "Ombresh", "Tavrun", "Ilunda", "Morrakai", "Senhavo", "Urdessa",
    "Valgorra", "Ezmeri", "Halunor", "Kirravan", "Nodumar", "Pellasur", "Rudavi", "Saldoran", "Tirruma", "Unhessa",
    "Vorrakel", "Yaldari", "Zemarun", "Arkovel", "Bremmaru", "Gundrasi", "Hessavol", "Ishtemar", "Korrovan", "Lumirra",
    "Maravesh", "Nuvahel", "Ostrugan", "Peshkaro", "Raunavi", "Sorrovad", "Tondessa", "Uvarrin", "Velkessa", "Zoravunt",
    "Abrakhel", "Dremmovar", "Elanzhi", "Furrasko", "Gavrelun", "Hornavei", "Ildassor", "Kavunesh", "Merrodai", "Nashavir",
    "Orrumvel", "Prasumai", "Ristavon", "Shennevar", "Tolmaruk", "Ushkavel", "Verrandu", "Yeskarra", "Zhelmoran", "Akkunessa",
];

/// Seas: soft names, for water.
pub const SEAS: &[&str] = &[
    "Ilmara", "Sennu", "Lavessa", "Merrin", "Olunna", "Tessal", "Vennamar", "Ushel", "Nimmeru", "Alessun",
    "Heluna", "Sammaro", "Ostemi", "Rellun", "Pomarel", "Imbeshi", "Lunnavel", "Essiru", "Marrova", "Selmun",
    "Anuvar", "Omessi", "Tallemi", "Nerrisa", "Ulvara", "Semmoli", "Avennu", "Isolmar", "Hallimar", "Venessu",
    "Morenu", "Liravel", "Suvanna", "Elmossa", "Ranuvi", "Ommeral", "Nalissa", "Tuvessa", "Imrahel", "Selvanna",
    "Orlumi", "Vallessa", "Nemmaru", "Assiru", "Lomeni", "Havessa", "Ilunsar", "Merrovi", "Sallunu", "Evanor",
    "Pellumi", "Rossavel", "Unnamar", "Kelluma", "Ossanda", "Tirrasu", "Nivellu", "Amorrei", "Sullavi", "Hennamar",
    "Lossumi", "Varunne", "Olimmar", "Esserun", "Mallovi", "Nurrasa", "Ivessel", "Rummali", "Sevvaru", "Allumar",
    "Temmisa", "Uvvalen", "Narrimo", "Ollessa", "Simmaru", "Vanulle", "Errasi", "Lunnemar", "Hassuvi", "Molleni",
    "Pirrasu", "Ennoval", "Sallemi", "Rivvanu", "Omullar", "Tessavi", "Ilvarre", "Nemmossa", "Avvaru", "Lessumar",
    "Orrami", "Venulla", "Sammenu", "Kivessa", "Ullomar", "Hirrasa", "Mennuvi", "Lavvoro", "Essemar", "Nuvvalla",
    "Rellosa", "Imaru", "Tavvessi", "Sommaru", "Allevi", "Onnessa", "Murrali", "Vessamo", "Ilossu", "Pannavel",
    "Herrumi", "Lommessa", "Ivvaru", "Sennavi", "Ulleri", "Morrassa", "Nalumar", "Tiunna", "Evessal", "Rammuvi",
];

/// Mountain ranges: hard names, for rock.
pub const RANGES: &[&str] = &[
    "Torkun", "Kragmar", "Durrek", "Brogat", "Garrok", "Skelmar", "Hurzan", "Dravok", "Kolgur", "Varrak",
    "Grumhal", "Taggor", "Zorkan", "Bektor", "Krossa", "Dumrak", "Gorrasht", "Stakkur", "Ruvgar", "Haldrok",
    "Brekka", "Gundak", "Torvash", "Kargun", "Odrak", "Zhagar", "Pektun", "Grovak", "Mordask", "Tusskar",
    "Barkul", "Krimmor", "Dorgash", "Skarru", "Vardek", "Hrogan", "Tazgul", "Gremdor", "Kuzdor", "Brodmar",
    "Agrak", "Zurdak", "Kebrak", "Drussa", "Gorvun", "Stornek", "Tarkash", "Rugdal", "Mekkor", "Hazkar",
    "Bordun", "Kraggen", "Dekkar", "Skardun", "Volgrak", "Turgen", "Gradmor", "Korrask", "Bugrun", "Razdek",
    "Ostrak", "Dargul", "Krenmar", "Torgast", "Hekkar", "Brazgor", "Gulmek", "Skordan", "Vekrun", "Druggan",
    "Karvesk", "Zogmar", "Bakrun", "Treggor", "Hurdak", "Grashkar", "Kodrun", "Durvash", "Pragmor", "Stukkar",
    "Rovgar", "Gorkesh", "Brannok", "Kuzgar", "Tekmor", "Hargun", "Zevrak", "Dolgrek", "Skavvar", "Murdak",
    "Krask", "Ordun", "Bragnar", "Tuzgur", "Gekkar", "Vordask", "Hakmor", "Drekkun", "Kalgrim", "Strogun",
    "Borrak", "Zagrun", "Kermash", "Tavgor", "Gruzdak", "Hokkar", "Dremnak", "Skurrun", "Varkosh", "Bolgrek",
    "Kordak", "Trannug", "Gezmor", "Rakkesh", "Dosgar", "Hrubek", "Zarnok", "Krugal", "Tegdar", "Morgrun",
];

/// Rivers: running names. Not drawn from orbit -- the overview leaves the
/// rivers out (`planet_overview`) -- but a world's name can be one, and a
/// river is the first thing a stone-age people would have named.
pub const RIVERS: &[&str] = &[
    "Ashlu", "Vennel", "Tarrel", "Olva", "Imsha", "Ruvel", "Sullo", "Narro", "Evvin", "Lusha",
    "Merran", "Ottel", "Silvu", "Brennu", "Aldra", "Kessu", "Yuvel", "Davva", "Innesh", "Pollun",
    "Rissa", "Tuvel", "Hollin", "Ivra", "Semmel", "Alvu", "Nolla", "Vashu", "Ennor", "Lissun",
    "Morvu", "Rellis", "Ussel", "Kavvi", "Yolla", "Danvu", "Oshel", "Lerru", "Bimmel", "Tavva",
    "Shennu", "Arlu", "Vissen", "Hevvu", "Nisso", "Rumvel", "Ollan", "Ezvu", "Tillu", "Massen",
    "Iluva", "Bessun", "Orra", "Galvu", "Pennel", "Sivvu", "Annosh", "Lovven", "Rudda", "Ivvel",
    "Kollu", "Semra", "Ullin", "Vavvu", "Teshel", "Ammu", "Hessu", "Norvel", "Biluna", "Essun",
    "Lurran", "Ovvel", "Dessu", "Kirru", "Yavvel", "Mallin", "Sudva", "Ennas", "Poshel", "Rivva",
    "Tulla", "Aunna", "Vosha", "Ildu", "Messur", "Hannel", "Oruv", "Selvu", "Gemmu", "Lannu",
    "Zhivva", "Ruvvan", "Ittel", "Novva", "Keshu", "Allun", "Bravvu", "Umsha", "Divel", "Toshva",
    "Venshu", "Ollur", "Saffu", "Ilvan", "Rennish", "Duvva", "Ashlen", "Morrel", "Kivvin", "Lollu",
    "Evvu", "Uskel", "Navvan", "Pellu", "Sorra", "Halven", "Immun", "Zuvel", "Tevven", "Orlu",
];

/// Countries: the deserts, forests, marshes and ice big enough to see from
/// orbit. Plain, settled names -- these are what a people calls home.
pub const REGIONS: &[&str] = &[
    "Ombar", "Haldis", "Kerran", "Vustav", "Seldo", "Trevan", "Ardu", "Mekkin", "Ostrel", "Burvo",
    "Gessan", "Lodmir", "Renvar", "Tuvos", "Iskal", "Varod", "Hemmer", "Zelan", "Pordu", "Askir",
    "Dovel", "Nurrek", "Talvo", "Bresk", "Ommel", "Gravun", "Siltar", "Kelvo", "Udran", "Fennor",
    "Haddu", "Mirrek", "Olsten", "Rakvo", "Drevan", "Essur", "Tamvor", "Bolrik", "Yardun", "Kovrin",
    "Lesdar", "Pavvo", "Ruskan", "Hivvel", "Ondrak", "Saltu", "Mervo", "Ulvan", "Tessik", "Gorrun",
    "Brevvo", "Isdan", "Kallor", "Nedrim", "Oskil", "Vemmur", "Haltrin", "Duskan", "Zorrel", "Arvok",
    "Belvar", "Kudmir", "Sennek", "Torvi", "Ravlen", "Imbor", "Gesko", "Lavrin", "Ostav", "Muldor",
    "Pellik", "Hasvan", "Drimmo", "Uskav", "Telvar", "Bramvo", "Kessik", "Olmar", "Ruvdan", "Zennik",
    "Varlo", "Iddan", "Morsk", "Hadvo", "Senvar", "Kulmo", "Trevvik", "Assar", "Dovrin", "Belko",
    "Nisvan", "Ordel", "Kavrin", "Svelto", "Gudmar", "Ellik", "Torsel", "Vudran", "Hemvo", "Raskel",
    "Ilmor", "Burvan", "Tesmo", "Kodvar", "Sallik", "Vendo", "Orvik", "Halmun", "Ziddar", "Persk",
    "Mavrel", "Ukko", "Dalven", "Sorvik", "Imvar", "Krendo", "Lusvar", "Hevrin", "Ostik", "Bandu",
];

/// The roots a kind of place is named from.
pub fn roots(kind: Kind) -> &'static [&'static str] {
    match kind {
        Kind::Continent => CONTINENTS,
        Kind::Sea => SEAS,
        Kind::Range => RANGES,
        Kind::River => RIVERS,
        Kind::Region(_) => REGIONS,
    }
}

fn is_vowel(c: char) -> bool {
    matches!(c, 'a' | 'e' | 'i' | 'o' | 'u')
}

/// A root in a language's own letters. See the module note for the alphabet
/// the roots are written in; anything outside it is copied as it is.
pub fn spell(root: &str, tongue: Tongue) -> String {
    let chars: Vec<char> = root.to_lowercase().chars().collect();
    let mut out = String::new();
    let mut at = 0;
    while at < chars.len() {
        let c = chars[at];
        let next = chars.get(at + 1).copied();
        let prev = at.checked_sub(1).map(|i| chars[i]);
        let pair = next.map(|n| [c, n]);
        let digraph = match pair {
            Some(['s', 'h']) => Some(("ш", "sz", "sh")),
            Some(['c', 'h']) => Some(("ч", "cz", "ch")),
            Some(['k', 'h']) => Some(("х", "ch", "kh")),
            Some(['z', 'h']) => Some(("ж", "ż", "zh")),
            Some(['t', 's']) => Some(("ц", "c", "ts")),
            _ => None,
        };
        if let Some((ru, pl, en)) = digraph {
            out.push_str(match tongue {
                Tongue::Russian => ru,
                Tongue::Polish => pl,
                _ => en,
            });
            at += 2;
            continue;
        }
        // An `i` that closes a vowel -- `Merrodai`, `Hornavei` -- is the
        // glide both other alphabets write with a letter of its own:
        // "Мерродаи" reads as four syllables where the name has three.
        let glide = c == 'i' && prev.is_some_and(is_vowel) && !next.is_some_and(is_vowel);
        match tongue {
            Tongue::English | Tongue::Simple => out.push(c),
            Tongue::Polish => match c {
                'v' => out.push('w'),
                'y' => out.push('j'),
                'i' if glide => out.push('j'),
                other => out.push(other),
            },
            Tongue::Russian => {
                if c == 'y' {
                    // `ya`, `yu`, `yo`, `ye` are one letter each in Cyrillic.
                    let joined = match next {
                        Some('a') => Some("я"),
                        Some('u') => Some("ю"),
                        Some('o') => Some("ё"),
                        Some('e') => Some("е"),
                        _ => None,
                    };
                    if let Some(letter) = joined {
                        out.push_str(letter);
                        at += 2;
                        continue;
                    }
                    out.push('й');
                } else {
                    let letter = match c {
                        'a' => "а",
                        'b' => "б",
                        'd' => "д",
                        // A word-initial `e`, or one after a vowel, is `э`:
                        // "Езмери" would be said "Yezmeri".
                        'e' if prev.is_none_or(is_vowel) => "э",
                        'e' => "е",
                        'f' => "ф",
                        'g' => "г",
                        'h' => "х",
                        'i' if glide => "й",
                        'i' => "и",
                        'k' => "к",
                        // A closing `l` is soft, the way a Russian reader
                        // hears an invented name: "Таль", not "Тал".
                        'l' if !next.is_some_and(is_vowel) && next != Some('l') => "ль",
                        'l' => "л",
                        'm' => "м",
                        'n' => "н",
                        'o' => "о",
                        'p' => "п",
                        'r' => "р",
                        's' => "с",
                        't' => "т",
                        'u' => "у",
                        'v' => "в",
                        'z' => "з",
                        // Outside the roots' alphabet: copied as it is.
                        _ => "",
                    };
                    if letter.is_empty() {
                        out.push(c);
                    } else {
                        out.push_str(letter);
                    }
                }
            }
        }
        at += 1;
    }
    let mut letters = out.chars();
    match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).collect(),
        None => out,
    }
}

/// The whole name of one place: the root spelled, with the word that says
/// what kind of place it is, the way each language puts it.
///
/// **The kind word stands beside the name, never declined into it**:
/// "море Ильмара", not "Ильмарское море". A derived adjective is how
/// Russian and Polish name a real sea, and it is the one thing a rule
/// cannot make from an invented root without making some of them wrong.
pub fn name(kind: Kind, index: usize, tongue: Tongue) -> String {
    let list = roots(kind);
    let root = spell(list[index % list.len()], tongue);
    let (en, simple, ru, pl) = match kind {
        Kind::Continent => return root,
        Kind::Sea => ("{} Sea", "{} Sea", "море {}", "Morze {}"),
        Kind::Range => ("{} Range", "{} Mountains", "хребет {}", "Góry {}"),
        Kind::River => ("{} River", "{} River", "река {}", "rzeka {}"),
        Kind::Region(Country::Desert) => ("{} Desert", "{} Desert", "пустыня {}", "Pustynia {}"),
        Kind::Region(Country::Ice) => ("{} Ice", "{} Ice", "льды {}", "Lody {}"),
        Kind::Region(Country::Forest) => ("{} Forest", "{} Woods", "леса {}", "Puszcza {}"),
        Kind::Region(Country::Marsh) => ("{} Fens", "{} Marshes", "топи {}", "Bagna {}"),
    };
    let pattern = match tongue {
        Tongue::English => en,
        Tongue::Simple => simple,
        Tongue::Russian => ru,
        Tongue::Polish => pl,
    };
    pattern.replace("{}", &root)
}

/// A name for a new world: one to three roots of any kind, rolled from
/// `roll`. What the new-world form's die fills the box with, and the name
/// the box opens with.
///
/// **Out of the same roots as the planet's own places**, so the name a
/// player gives their world sounds like it belongs on the globe they will
/// see from orbit -- and because a list of fun words would have been a
/// second vocabulary to keep in four languages.
pub fn world_name(roll: u64, tongue: Tongue) -> String {
    let mut state = roll;
    let pools = [CONTINENTS, SEAS, RANGES, RIVERS, REGIONS];
    let total: usize = pools.iter().map(|pool| pool.len()).sum();
    // Mostly one or two words: three is a mouthful in a list of worlds.
    let words = match next(&mut state) % 20 {
        0..=7 => 1,
        8..=16 => 2,
        _ => 3,
    };
    let mut chosen: Vec<&str> = Vec::new();
    while chosen.len() < words {
        let mut pick = (next(&mut state) % total as u64) as usize;
        let root = pools
            .iter()
            .find_map(|pool| {
                if pick < pool.len() {
                    Some(pool[pick])
                } else {
                    pick -= pool.len();
                    None
                }
            })
            .expect("the pick is under the total");
        if !chosen.contains(&root) {
            chosen.push(root);
        }
    }
    chosen.iter().map(|root| spell(root, tongue)).collect::<Vec<_>>().join(" ")
}

/// splitmix64: one step of a small, well-mixed generator. Here rather than
/// a crate's because the atlas of a seed has to be the same atlas in every
/// build of the game, and a dependency's generator is free to change.
fn next(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// The order a seed deals a list's names out in.
fn shuffled(seed: u32, salt: u64, len: usize) -> Vec<usize> {
    let mut state = u64::from(seed) ^ salt.wrapping_mul(0xA24B_AED4_963E_E407);
    let mut order: Vec<usize> = (0..len).collect();
    for i in (1..len).rev() {
        let j = (next(&mut state) % (i as u64 + 1)) as usize;
        order.swap(i, j);
    }
    order
}

/// One named place on a planet's overview.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Label {
    pub kind: Kind,
    /// Which root of `kind`'s list. `name(kind, index, tongue)` says it.
    pub index: usize,
    /// Where the name is written: degrees north and east.
    pub latitude: f32,
    pub longitude: f32,
    /// How much of the planet the place covers, in overview cells weighted
    /// by their area. The bigger a place, the bigger its name is written
    /// and the earlier it wins a crowded patch of globe.
    pub area: f32,
}

impl Label {
    pub fn name(&self, tongue: Tongue) -> String {
        name(self.kind, self.index, tongue)
    }
}

/// How much of the planet's surface a landmass must cover to be named: a
/// thousandth. Smaller is an island, and an Earth-size planet has hundreds
/// of them -- a globe written over with names is a globe nobody can read.
const MIN_LANDMASS: f32 = 0.001;
/// The same for a range, a desert, a forest, a marsh.
const MIN_COUNTRY: f32 = 0.0015;
/// How many ranges and how many countries one planet names at the most.
const MOST_RANGES: usize = 16;
const MOST_COUNTRIES: usize = 16;
const MOST_SEAS: usize = 24;
/// How far apart two named seas are at the least, in degrees of arc: about
/// the width of a real ocean basin's own sea.
const SEA_SPACING: f32 = 32.0;
/// How far from land, in cells, a point must be to be a named open sea
/// rather than a strait.
const SEA_OFFSHORE: u32 = 3;

/// The names of a planet's places, laid on its overview.
///
/// Landmasses are the connected land of the overview, ice sheet left out
/// (the polar ice is named as ice, not as a continent ringed round a pole);
/// the name is written at the point furthest from its coast, which is
/// always on it -- a centroid of a crescent is in the sea. Ranges and
/// countries are connected cells of one kind of ground, the range's name at
/// its highest cell. Seas are the points of the ocean furthest from any
/// land, taken greedily and kept `SEA_SPACING` apart.
///
/// The same seed and the same overview answer the same atlas: the walk is in
/// cell order and the names come from `shuffled`.
pub fn label_planet(seed: u32, map: &PlanetMap) -> Vec<Label> {
    let (columns, rows) = (map.columns, map.rows);
    let area_of = |index: usize| map.cells[index].latitude.to_radians().cos().max(0.0);
    let whole: f32 = (0..map.cells.len()).map(area_of).sum();
    let neighbours = |index: usize| {
        let (column, row) = (index % columns, index / columns);
        let mut out = [None; 4];
        out[0] = Some(row * columns + (column + 1) % columns);
        out[1] = Some(row * columns + (column + columns - 1) % columns);
        if row > 0 {
            out[2] = Some(index - columns);
        }
        if row + 1 < rows {
            out[3] = Some(index + columns);
        }
        out
    };
    // Every cell's distance from the nearest cell of the other kind (land
    // from sea, sea from land), in steps: the coast is one.
    let distance = {
        let mut distance = vec![u32::MAX; map.cells.len()];
        let mut queue = std::collections::VecDeque::new();
        for (index, cell) in map.cells.iter().enumerate() {
            let across = neighbours(index).into_iter().flatten().any(|n| map.cells[n].land != cell.land);
            if across {
                distance[index] = 1;
                queue.push_back(index);
            }
        }
        while let Some(index) = queue.pop_front() {
            for n in neighbours(index).into_iter().flatten() {
                if map.cells[n].land == map.cells[index].land && distance[n] == u32::MAX {
                    distance[n] = distance[index] + 1;
                    queue.push_back(n);
                }
            }
        }
        distance
    };
    // Connected pieces of the cells `belongs` says yes to, biggest first.
    let pieces = |belongs: &dyn Fn(usize) -> bool| {
        let mut seen = vec![false; map.cells.len()];
        let mut out: Vec<(f32, Vec<usize>)> = Vec::new();
        for start in 0..map.cells.len() {
            if seen[start] || !belongs(start) {
                continue;
            }
            seen[start] = true;
            let mut piece = vec![start];
            let mut at = 0;
            while at < piece.len() {
                for n in neighbours(piece[at]).into_iter().flatten() {
                    if !seen[n] && belongs(n) {
                        seen[n] = true;
                        piece.push(n);
                    }
                }
                at += 1;
            }
            let area = piece.iter().map(|&i| area_of(i)).sum::<f32>() / whole;
            out.push((area, piece));
        }
        // Biggest first; a tie keeps the order found, which is cell order.
        out.sort_by(|a, b| b.0.total_cmp(&a.0));
        out
    };
    let at = |index: usize| (map.cells[index].latitude, map.cells[index].longitude);
    let mut labels = Vec::new();

    let land = pieces(&|i| map.cells[i].land && map.cells[i].biome != Biome::IceSheet);
    let order = shuffled(seed, 1, CONTINENTS.len());
    for (n, (area, piece)) in land.iter().filter(|(area, _)| *area >= MIN_LANDMASS).take(CONTINENTS.len()).enumerate() {
        let inland = *piece.iter().max_by_key(|&&i| (distance[i], std::cmp::Reverse(i))).expect("a piece has a cell");
        let (latitude, longitude) = at(inland);
        labels.push(Label { kind: Kind::Continent, index: order[n], latitude, longitude, area: *area });
    }

    let ranges = pieces(&|i| matches!(map.cells[i].biome, Biome::Mountains | Biome::SnowyPeaks));
    let order = shuffled(seed, 2, RANGES.len());
    for (n, (area, piece)) in ranges.iter().filter(|(area, _)| *area >= MIN_COUNTRY).take(MOST_RANGES).enumerate() {
        let top = *piece.iter().max_by_key(|&&i| (map.cells[i].height, std::cmp::Reverse(i))).expect("a piece has a cell");
        let (latitude, longitude) = at(top);
        labels.push(Label { kind: Kind::Range, index: order[n], latitude, longitude, area: *area });
    }

    let country = |biome: Biome| match biome {
        Biome::Desert => Some(Country::Desert),
        Biome::IceSheet => Some(Country::Ice),
        Biome::Taiga | Biome::Forest => Some(Country::Forest),
        Biome::Swamp | Biome::Bog => Some(Country::Marsh),
        _ => None,
    };
    let mut countries: Vec<(f32, Country, usize)> = Vec::new();
    for kind in [Country::Desert, Country::Ice, Country::Forest, Country::Marsh] {
        for (area, piece) in pieces(&|i| country(map.cells[i].biome) == Some(kind)) {
            if area >= MIN_COUNTRY {
                let middle = *piece.iter().max_by_key(|&&i| (distance[i], std::cmp::Reverse(i))).expect("a piece has a cell");
                countries.push((area, kind, middle));
            }
        }
    }
    countries.sort_by(|a, b| b.0.total_cmp(&a.0));
    let order = shuffled(seed, 3, REGIONS.len());
    for (n, (area, kind, middle)) in countries.into_iter().take(MOST_COUNTRIES).enumerate() {
        let (latitude, longitude) = at(middle);
        labels.push(Label { kind: Kind::Region(kind), index: order[n], latitude, longitude, area });
    }

    // The open seas, furthest from land first.
    let mut open: Vec<usize> = (0..map.cells.len())
        .filter(|&i| !map.cells[i].land && distance[i] >= SEA_OFFSHORE && map.cells[i].latitude.abs() < 70.0)
        .collect();
    open.sort_by_key(|&i| (std::cmp::Reverse(distance[i]), i));
    let order = shuffled(seed, 4, SEAS.len());
    let mut seas: Vec<(f32, f32)> = Vec::new();
    for i in open {
        if seas.len() >= MOST_SEAS {
            break;
        }
        let here = at(i);
        if seas.iter().all(|&there| arc_degrees(here, there) >= SEA_SPACING) {
            labels.push(Label {
                kind: Kind::Sea,
                index: order[seas.len()],
                latitude: here.0,
                longitude: here.1,
                area: distance[i] as f32 / rows as f32,
            });
            seas.push(here);
        }
    }
    labels
}

/// The angle between two points of a sphere, in degrees.
pub fn arc_degrees((lat_a, lon_a): (f32, f32), (lat_b, lon_b): (f32, f32)) -> f32 {
    let (a, b) = (lat_a.to_radians(), lat_b.to_radians());
    let dl = (lon_a - lon_b).to_radians();
    let cos = a.sin() * b.sin() + a.cos() * b.cos() * dl.cos();
    cos.clamp(-1.0, 1.0).acos().to_degrees()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::worldgen::{PlanetSize, Preset, Scale, WorldGen, Zone};
    use std::collections::HashSet;

    fn every_name(tongue: Tongue) -> Vec<String> {
        let mut out = Vec::new();
        for kind in [Kind::Continent, Kind::Sea, Kind::Range, Kind::River, Kind::Region(Country::Desert)] {
            for index in 0..roots(kind).len() {
                out.push(name(kind, index, tongue));
            }
        }
        out
    }

    #[test]
    fn there_are_more_than_five_hundred_different_names_in_every_language() {
        for tongue in Tongue::ALL {
            let names = every_name(tongue);
            let unique: HashSet<&String> = names.iter().collect();
            assert!(unique.len() >= 500, "{tongue:?} has {} different names", unique.len());
            assert_eq!(unique.len(), names.len(), "{tongue:?} says two places the same way");
        }
        assert_eq!(CONTINENTS.len(), 60, "the owner asked for about sixty continents");
    }

    #[test]
    fn no_root_is_in_two_lists() {
        let mut seen = HashSet::new();
        for list in [CONTINENTS, SEAS, RANGES, RIVERS, REGIONS] {
            for root in list {
                assert!(seen.insert(root.to_lowercase()), "{root} is in two lists, so two places share it");
            }
        }
    }

    #[test]
    fn every_root_is_written_in_the_alphabet_the_rule_can_spell() {
        for list in [CONTINENTS, SEAS, RANGES, RIVERS, REGIONS] {
            for root in list {
                assert!(
                    root.to_lowercase().chars().all(|c| "abdefghiklmnoprstuvyz".contains(c)),
                    "{root} has a letter `spell` would copy through untouched"
                );
            }
        }
    }

    #[test]
    fn a_name_is_spelled_by_rule_in_every_alphabet() {
        assert_eq!(spell("Kessavar", Tongue::Russian), "Кессавар");
        assert_eq!(spell("Shennevar", Tongue::Polish), "Szennewar");
        assert_eq!(spell("Merrodai", Tongue::Russian), "Мерродай");
        assert_eq!(spell("Merrodai", Tongue::Polish), "Merrodaj");
        assert_eq!(spell("Ezmeri", Tongue::Russian), "Эзмери");
        assert_eq!(spell("Yaldari", Tongue::Russian), "Яльдари");
        assert_eq!(spell("Tessal", Tongue::Russian), "Тессаль");
        assert_eq!(spell("Zhelmoran", Tongue::Polish), "Żelmoran");
        assert_eq!(spell("Abrakhel", Tongue::English), "Abrakhel");
        assert_eq!(name(Kind::Sea, 0, Tongue::Russian), "море Ильмара");
        assert_eq!(name(Kind::Range, 0, Tongue::Simple), "Torkun Mountains");
    }

    /// The accidents a rule can make out of innocent roots: the words a
    /// reader of Russian or Polish would laugh at, or wince at, on a map.
    #[test]
    fn no_name_says_something_rude_in_any_language() {
        let rude = [
            "хуй", "хуе", "хуи", "пизд", "жоп", "бля", "ебл", "ебу", "сук", "сра", "говн", "дерьм", "залуп", "мудак", "тошн",
            "chuj", "kurw", "pizd", "dup", "jeb", "gówn", "sra", "kutas", "pierd", "cip", "huj", "zjeb",
            "fuck", "shit", "cunt", "piss", "dick", "cock", "merde", "pillu",
        ];
        for tongue in Tongue::ALL {
            for name in every_name(tongue).iter().chain(
                [Kind::Region(Country::Ice), Kind::Region(Country::Forest), Kind::Region(Country::Marsh)]
                    .iter()
                    .flat_map(|&kind| (0..REGIONS.len()).map(move |i| super::name(kind, i, tongue)))
                    .collect::<Vec<_>>()
                    .iter(),
            ) {
                let lower = name.to_lowercase();
                for word in rude {
                    assert!(!lower.contains(word), "{name:?} ({tongue:?}) has {word:?} in it");
                }
            }
        }
    }

    #[test]
    fn every_name_is_in_the_font() {
        // The font's letters, copied from `engine::font::ORDER` on the
        // client, which this crate cannot see; the client's own test holds
        // every interface string to the real table.
        let font = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz \
            АБВГДЕЖЗИЙКЛМНОПРСТУФХЦЧШЩЪЫЬЭЮЯЁабвгдежзийклмнопрстуфхцчшщъыьэюяёĄąĆćĘęŁłŃńÓóŚśŹźŻż";
        for tongue in Tongue::ALL {
            for name in every_name(tongue) {
                assert!(name.chars().all(|c| font.contains(c)), "{name:?} has a letter the font cannot draw");
            }
        }
    }

    #[test]
    fn a_world_name_is_one_to_three_words_and_the_same_roll_is_the_same_name() {
        for roll in 0..200u64 {
            for tongue in Tongue::ALL {
                let one = world_name(roll, tongue);
                assert_eq!(one, world_name(roll, tongue));
                let words = one.split(' ').count();
                assert!((1..=3).contains(&words), "{one:?}");
            }
        }
        let names: HashSet<String> = (0..200u64).map(|roll| world_name(roll, Tongue::English)).collect();
        assert!(names.len() > 190, "two hundred rolls gave only {} names", names.len());
    }

    fn small_planet(seed: u32) -> PlanetMap {
        WorldGen::with_planet(seed, Preset::Normal, Zone::Temperate, Scale::Planet, PlanetSize::Small)
            .planet_overview(72, 36)
            .expect("a planet")
    }

    #[test]
    fn continents_of_one_planet_never_share_a_name_and_one_seed_is_one_atlas() {
        for seed in [1u32, 7, 1337] {
            let map = small_planet(seed);
            let labels = label_planet(seed, &map);
            assert_eq!(labels, label_planet(seed, &map), "seed {seed} named its planet two ways");
            let continents: Vec<usize> =
                labels.iter().filter(|l| l.kind == Kind::Continent).map(|l| l.index).collect();
            assert!(!continents.is_empty(), "seed {seed} has no continent to name");
            let unique: HashSet<usize> = continents.iter().copied().collect();
            assert_eq!(unique.len(), continents.len(), "seed {seed} named two continents alike");
            assert!(labels.iter().any(|l| l.kind == Kind::Sea), "seed {seed} has no sea to name");
        }
    }

    #[test]
    fn a_continent_is_named_on_its_own_land() {
        let map = small_planet(7);
        for label in label_planet(7, &map).iter().filter(|l| l.kind == Kind::Continent) {
            let row = ((90.0 - label.latitude) / 180.0 * map.rows as f32) as usize;
            let column = ((label.longitude + 180.0) / 360.0 * map.columns as f32) as usize;
            assert!(map.at(column.min(map.columns - 1), row.min(map.rows - 1)).land, "{label:?} is written in the sea");
        }
    }
}

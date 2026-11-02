//! What a long load says while it lasts: one short, true thing about the
//! game at a time, in the player's language.
//!
//! ## Why tips, and why these
//!
//! A world being made, a server being joined and the first ring of chunks
//! arriving are the seconds a player has nothing to do but read. A bar says
//! only "wait"; a line that says flint is in the river gravel is the first
//! decision of the next hour, made before the world is up.
//!
//! **Every tip was checked against the code that makes it true**, and the
//! place is written beside it. A tip is a promise the game makes in its own
//! voice, and one that was true two versions ago is worse than none: the
//! player plans on it. When a mechanic changes, the line beside its tip is
//! where to look.
//!
//! ## Why a table here and not rows of `ui::lang`
//!
//! Forty lines that are only ever shown one at a time, picked by a clock,
//! are a list, not forty names the interface asks for. A `Msg` per tip
//! would be forty variants nobody refers to by name. The four languages
//! still sit side by side for `lang`'s reason: a stale translation is
//! visible next to the one being edited.

use crate::ui::lang::Language;

/// One tip in the four languages.
pub struct Tip {
    pub en: &'static str,
    pub simple: &'static str,
    pub ru: &'static str,
    pub pl: &'static str,
}

impl Tip {
    pub fn text(&self, language: Language) -> &'static str {
        match language {
            Language::English => self.en,
            Language::SimpleEnglish => self.simple,
            Language::Russian => self.ru,
            Language::Polish => self.pl,
        }
    }
}

/// How long one tip stays up, in seconds: long enough to read twice at a
/// child's pace, short enough that a load of half a minute shows several.
pub const SECONDS_EACH: f64 = 7.0;

/// The tip showing at a moment of a load. `seed` shuffles where the list
/// starts, so the third load of an evening does not open on the same line
/// as the first two.
pub fn tip_at(seconds: f64, seed: u32) -> &'static Tip {
    let step = (seconds.max(0.0) / SECONDS_EACH) as usize;
    // A stride coprime with the list's length walks the whole list before
    // it repeats one, in an order that does not read as the file's.
    let stride = stride_for(TIPS.len());
    &TIPS[(seed as usize).wrapping_add(step.wrapping_mul(stride)) % TIPS.len()]
}

fn stride_for(len: usize) -> usize {
    let gcd = |mut a: usize, mut b: usize| {
        while b != 0 {
            (a, b) = (b, a % b);
        }
        a
    };
    (7..len.max(8)).find(|&s| gcd(s, len) == 1).unwrap_or(1)
}

/// Which tip is up, as a number the interface's rebuild key can carry: the
/// screen is drawn again when it changes and not otherwise.
pub fn index_at(seconds: f64) -> u64 {
    (seconds.max(0.0) / SECONDS_EACH) as u64
}

/// The seconds the process has been up: the clock every load's tips are
/// read off, so a load that starts in the menu and ends in the world goes on
/// with the tip it was showing rather than starting again.
pub fn clock() -> f64 {
    // A test's screens are drawn at the first tip, always: a golden
    // fingerprint of the connecting screen taken at whatever second the
    // test binary had reached would be a different screen every run.
    if cfg!(test) {
        return 0.0;
    }
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_secs_f64()
}

/// A tip, wrapped to `width` and centred under `top`, with the small word
/// that says what it is. Answers the height it took.
pub fn paint(
    p: &mut crate::ui::widgets::Painter,
    tip: &Tip,
    language: Language,
    centre_x: f32,
    top: f32,
    width: f32,
    size: f32,
) -> f32 {
    use crate::ui::widgets;
    let text = tip.text(language);
    let per_char = widgets::measure("x", size).max(1e-4);
    let lines = widgets::wrap(text, ((width / per_char) as usize).max(12));
    let line = widgets::line_height(size);
    let mut y = top;
    for row in &lines {
        // A hard dark edge, the orbit's names' outline: a load is drawn
        // over a planet, a dimmed world or the menu's ground, any of them.
        let one = widgets::PIXEL * size;
        for (dx, dy) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)] {
            p.text_centred(row, centre_x + dx * one, y + dy * one, size, [0.0, 0.0, 0.0, 0.9]);
        }
        p.text_centred(row, centre_x, y, size, TIP_INK);
        y -= line;
    }
    top - y
}

/// The ink a tip is written in: warm, so it reads as the game talking and
/// not as a status line.
pub const TIP_INK: [f32; 4] = [0.96, 0.90, 0.74, 1.0];

/// The tips. See the module note: each is true in the code at the place
/// written beside it.
#[rustfmt::skip]
pub const TIPS: &[Tip] = &[
    Tip { en: "Lost your friend? Whistle with H: they hear which way. So does every deer near you", simple: "Press H to whistle so a friend can find you. Animals hear it too", ru: "Потеряли друга? Свистните на H — он услышит, откуда. И все олени рядом тоже", pl: "Zgubiłeś przyjaciela? Gwizdnij klawiszem H — usłyszy, skąd. Jelenie w pobliżu też" }, // whistle.rs: REACH, LOUDNESS_TO_AN_ANIMAL
    Tip { en: "Crouch with C to stalk: slow, quiet, and under a gap a block and a half high", simple: "Press C to crouch: slow and quiet", ru: "Присядьте на C, чтобы подкрасться: медленно, тихо и под щель в полтора блока", pl: "Kucnij klawiszem C, by się podkraść: wolno, cicho i pod szparą na półtora bloku" }, // geometry.rs: CROUCH_HEIGHT, CROUCH_SPEED_SHARE
    Tip { en: "Flint lies on the stony shores of rivers and lakes, not out in the meadow", simple: "Look for flint on stony river and lake shores", ru: "Кремень лежит на каменистых берегах рек и озёр, а не посреди луга", pl: "Krzemień leży na kamienistych brzegach rzek i jezior, nie na łące" }, // worldgen/tells_tests.rs: flint thick at fresh water, not inland
    Tip { en: "Pull up tall grass to get fibre for cord and bandages", simple: "Pick tall grass to get fibre", ru: "Рвите высокую траву — из неё волокно для верёвки и бинтов", pl: "Rwij wysoką trawę — daje włókno na sznurek i bandaże" }, // types.rs: tall grass drops fibre; crafting.rs: cord, bandage
    Tip { en: "A lashed stone axe only cuts brush; wedge the head to fell trees", simple: "A tied stone axe cannot cut down trees. Make a wedged axe", ru: "Каменный топор на одной обвязке рубит лишь кусты; дерево валит топор на клину", pl: "Kamienna siekiera na samym wiązaniu tnie tylko krzaki; drzewo zetnie dopiero ta z klinem" }, // types.rs: the wedged axe is the first tool that fells a tree
    Tip { en: "A deep cut bleeds until you bandage it, and a bleeding body won't heal", simple: "Put a bandage on a deep cut, or it keeps bleeding", ru: "Глубокий порез кровит, пока его не перевяжешь, и раны при этом не заживают", pl: "Głęboka rana krwawi, dopóki jej nie opatrzysz, a krwawiące ciało się nie leczy" }, // injury.rs: a deep cut bleeds until bandaged
    Tip { en: "Strike a flint on a laid fire to light it; wet fuel will not catch", simple: "Hit flint on the fire to light it. Wet wood will not burn", ru: "Огонь зажигают ударом кремня по очагу; мокрое топливо не займётся", pl: "Ogień rozpalisz, uderzając krzemieniem o palenisko; mokre paliwo się nie zajmie" }, // primitive_server/src/lib.rs: the flint strike lights, wet fuel refused
    Tip { en: "Fresh-cut logs burn cool and smoky: fine for supper, never for pots", simple: "New-cut wood burns weak and smoky. It can cook, but not fire clay", ru: "Свежесрубленные дрова горят холодно и дымно: еду сварят, посуду не обожгут", pl: "Świeżo ścięte drewno pali się chłodno i dymi: ugotujesz, ale garnka nie wypalisz" }, // hearth.rs: green wood cooks and fires no pot; wildfire.rs: smoke
    Tip { en: "Stack logs in a woodpile to dry them; logs left in the grass never dry", simple: "Put logs in a woodpile to dry. Logs on the ground stay wet", ru: "Сложите брёвна в поленницу, чтобы высохли; брошенные в траве не сохнут", pl: "Ułóż kłody w stos, by wyschły; leżące w trawie nigdy nie wyschną" }, // wood.rs: a pile seasons, a log in the grass not at all
    Tip { en: "Cooked meat fills you four times as much as raw meat", simple: "Cook your meat. It feeds you much more than raw", ru: "Жареное мясо сытнее сырого вчетверо", pl: "Pieczone mięso syci cztery razy bardziej niż surowe" }, // food.rs: raw meat 2.5, cooked 10
    Tip { en: "Drink from running water; a still pond can make you ill", simple: "Drink from rivers and streams. Pond water can make you sick", ru: "Пейте из того, что течёт: стоячая вода может вас отравить", pl: "Pij z płynącej wody; stojąca w stawie może cię rozchorować" }, // body.rs: fresh, standing and salt water
    Tip { en: "Sea water leaves you thirstier than before you drank it", simple: "Do not drink sea water. It makes you more thirsty", ru: "От морской воды пить хочется сильнее, чем до глотка", pl: "Po morskiej wodzie pragnienie jest większe niż przed łykiem" }, // body.rs: salt water's hydration is negative
    Tip { en: "Boil a jug of pond water on the fire to make it safe; salt never boils out", simple: "Boil pond water to make it safe. Boiling does not fix sea water", ru: "Кувшин воды из пруда вскипятите на огне — станет чистой; соль не выкипает", pl: "Zagotuj dzban wody ze stawu, a będzie bezpieczna; soli nie wygotujesz" }, // hearth.rs: boiling makes standing water safe, not salt
    Tip { en: "Bad water and bad food make you ill a couple of minutes later, not at once", simple: "Bad food or water makes you sick after two minutes", ru: "Плохая вода и еда бьют не сразу, а через пару минут", pl: "Zła woda i jedzenie szkodzą nie od razu, lecz po paru minutach" }, // body.rs: DIGESTION_SECONDS
    Tip { en: "Wool is the warmest clothing, but it is nearly useless in the rain", simple: "Wool keeps you warmest, but not when it rains", ru: "Шерсть — самая тёплая одежда, но под дождём от неё почти нет толку", pl: "Wełna grzeje najlepiej, ale w deszczu prawie nic nie daje" }, // equipment.rs: warmest clothing, worst in the rain
    Tip { en: "In hot lands, cloth keeps you cooler than bare skin", simple: "In hot places, wear cloth. It keeps the sun off", ru: "В жарких краях в ткани прохладнее, чем голышом", pl: "W gorących krainach w tkaninie jest chłodniej niż nago" }, // equipment.rs: cloth cooler than bare skin in heat
    Tip { en: "Swim a river and your firewood and torch come out the other side wet", simple: "If you swim, your wood and torch get wet", ru: "Переплыли реку — дрова и факел на том берегу мокрые", pl: "Przepłyniesz rzekę, a drewno i pochodnia będą mokre na drugim brzegu" }, // wet.rs: tinder, torch and firewood wet on the far bank
    Tip { en: "Under water a grass torch drowns to the stick; a tarred one only goes out and lights again", simple: "Under water a grass torch is lost. A tarred torch can be lit again", ru: "Под водой травяной факел тонет до палки, а просмолённый только гаснет и загорится снова", pl: "Pod wodą pochodnia z trawy tonie do kija, a smołowana tylko gaśnie i zapali się znowu" }, // types::doused_torch: fibre drowns, tar sheds the water
    Tip { en: "A tarred coat sheds the rain, but deer can smell it from far away", simple: "A tar coat keeps you dry, but animals smell it", ru: "Просмолённая куртка не мокнет, но олень учует её издалека", pl: "Smołowana kurtka nie przemaka, ale jeleń wyczuje ją z daleka" }, // equipment.rs: the tarred tunic sheds rain and stinks
    Tip { en: "Frost keeps food from spoiling; a cool cellar makes it last twice as long", simple: "Food does not go bad in frost. A cool cellar keeps it longer", ru: "На морозе еда не портится, а в прохладном погребе хранится вдвое дольше", pl: "Na mrozie jedzenie się nie psuje, a w chłodnej piwnicy trwa dwa razy dłużej" }, // primitive_server/src/logic/rot.rs: frozen no ageing, cool half pace
    Tip { en: "Wounds stop healing once you get hungry; eat before the bar runs low", simple: "When you are hungry, wounds do not heal", ru: "Проголодались — раны перестают заживать; ешьте, пока полоска не опустела", pl: "Gdy jesteś głodny, rany przestają się goić; jedz, zanim pasek opadnie" }, // food.rs: REGEN_THRESHOLD
    Tip { en: "Planks under open sky grey and rot over the years; a roof keeps them sound", simple: "Planks left in the rain rot. Put a roof over them", ru: "Доски под открытым небом с годами сереют и гниют; под крышей — целы", pl: "Deski pod gołym niebem z latami szarzeją i gniją; pod dachem są całe" }, // weathering.rs: boards in the rain rot, a roof keeps them
    Tip { en: "Planks blackened by smoke over a hearth never rot", simple: "Smoke-black planks over a fire do not rot", ru: "Доски, закопчённые над очагом, не гниют", pl: "Deski okopcone nad paleniskiem nie gniją" }, // weathering.rs: smoke cures wood
    Tip { en: "You heal faster at home: roof, bed, fire and dry clothes all help", simple: "You get better faster in a warm, dry home", ru: "Дома заживает быстрее: крыша, кровать, огонь и сухая одежда помогают", pl: "W domu goisz się szybciej: pomaga dach, łóżko, ogień i sucha odzież" }, // comfort.rs: a wound closes faster at home
    Tip { en: "Sleep by a fire or behind a shut door and night hunters won't find you", simple: "Sleep near a fire or behind a closed door to stay safe at night", ru: "Спите у огня или за закрытой дверью — ночные хищники вас не найдут", pl: "Śpij przy ogniu lub za zamkniętymi drzwiami — nocne drapieżniki cię nie znajdą" }, // animals.rs: fire or a shut door, no odds of being found
    Tip { en: "Raw clay must dry before firing, or it may crack in the kiln", simple: "Let clay dry first, or it breaks in the fire", ru: "Сырая глина должна высохнуть до обжига, иначе может треснуть", pl: "Surowa glina musi wyschnąć przed wypałem, inaczej może pęknąć" }, // clay.rs: a wet piece fires or cracks
    Tip { en: "Clay lies where still water stood: on river flats and lake shores", simple: "Find clay on flat land by rivers and lakes", ru: "Глина там, где стояла вода: в поймах рек и на берегах озёр", pl: "Glina leży tam, gdzie stała woda: w dolinach rzek i nad jeziorami" }, // worldgen/clay_tests.rs: clay is what still water dropped
    Tip { en: "Copper is melted from ore in a clay pot, with charcoal and a mould", simple: "To make copper, heat ore with charcoal in a pot and mould", ru: "Медь выплавляют из руды в глиняном горшке, с углём и формой", pl: "Miedź wytapia się z rudy w glinianym tyglu, z węglem i formą" }, // crafting.rs: ore, coal, vessel and mould
    Tip { en: "Bronze is four parts copper to one part tin", simple: "Mix four copper with one tin to make bronze", ru: "Бронза — это четыре части меди на одну часть олова", pl: "Brąz to cztery części miedzi na jedną część cyny" }, // crafting.rs: four copper and one tin ingot
    Tip { en: "Iron never melts in a pot; it is won from ore in a bloomery", simple: "Iron needs a bloomery, not a pot", ru: "Железо в горшке не плавится — его добывают из руды в домнице", pl: "Żelazo nie topi się w tyglu; wytapia się je z rudy w dymarce" }, // crafting.rs: iron does not go through the pot
    Tip { en: "Rusty stones on river banks and in bogs can be smelted into iron", simple: "Rusty stones by rivers and bogs give iron", ru: "Ржавые камни на берегах рек и в болотах — это железо", pl: "Rdzawe kamienie z brzegów rzek i bagien dają żelazo" }, // worldgen.rs: rusty stones on banks and in bogs; crafting.rs: bog iron
    Tip { en: "A boar is slower than a sprinting player", simple: "You can run away from a boar", ru: "Кабан медленнее бегущего игрока", pl: "Dzik jest wolniejszy od biegnącego gracza" }, // animals.rs: boar 6.1 against a sprint of 6.45
    Tip { en: "You cannot outrun a bear; break its line of sight or put water between you", simple: "A bear runs faster than you. Hide or cross water", ru: "От медведя не убежать: скройтесь из виду или уйдите за воду", pl: "Przed niedźwiedziem nie uciekniesz: zniknij mu z oczu albo przejdź za wodę" }, // animals.rs: a bear is faster than a sprint
    Tip { en: "Come at game from downwind; a deer smells you far off if the wind is wrong", simple: "Walk toward animals with the wind in your face", ru: "Подходите к дичи против ветра: по ветру олень учует вас издалека", pl: "Podchodź zwierzynę pod wiatr: z wiatrem jeleń wyczuje cię z daleka" }, // animals.rs: scent carried by the wind
    Tip { en: "Sheep and boars are tamed by feeding them a few times over a day", simple: "Feed a sheep or boar a few times to tame it", ru: "Овцу и кабана приручают, подкармливая несколько раз за день", pl: "Owcę i dzika oswoisz, karmiąc je kilka razy w ciągu dnia" }, // husbandry.rs: three feeds, spaced apart
    Tip { en: "A map only fills in where you walk while carrying it", simple: "Your map draws only the places you walk with it", ru: "Карта заполняется только там, где вы прошли с ней в рюкзаке", pl: "Mapa wypełnia się tylko tam, gdzie przeszedłeś, mając ją przy sobie" }, // trail.rs: only while a map is carried
    Tip { en: "Look at the sun to tell where north is; cloud hides the answer", simple: "Look at the sun to find north. Clouds hide it", ru: "Взгляд на солнце подскажет, где север; в пасмурный день — нет", pl: "Spójrz na słońce, a dowiesz się, gdzie północ; chmury to zasłaniają" }, // primitive_client/src/logic/bearing.rs: a sky hint, not under cloud
    Tip { en: "Moss grows on the north side of stones and trunks", simple: "Moss shows which way is north", ru: "Мох растёт на северной стороне камней и стволов", pl: "Mech rośnie na północnej stronie kamieni i pni" }, // ground.rs: moss on the north face
    Tip { en: "When you die, everything you carried stays in your body where you fell", simple: "If you die, go back to your body to get your things", ru: "После смерти всё, что было при вас, остаётся в теле там, где вы упали", pl: "Po śmierci wszystko, co miałeś, zostaje w twoim ciele tam, gdzie padłeś" }, // primitive_server/src/logic/carrion.rs: the body holds what was carried
    Tip { en: "A body rots in two days and loses cloth and food; frost keeps it whole", simple: "Go back fast. After two days your body rots, unless it is frozen", ru: "Тело за двое суток гниёт и теряет ткань и еду; мороз его сохраняет", pl: "Ciało gnije w dwa dni i traci tkaniny i jedzenie; mróz je zachowuje" }, // primitive_server/src/logic/carrion.rs: two days, frost keeps it
    Tip { en: "A season lasts ten days; lay in fuel, food and warm clothes before winter", simple: "Each season is ten days. Get ready for winter early", ru: "Время года длится десять дней; запасите дрова, еду и тёплую одежду к зиме", pl: "Pora roku trwa dziesięć dni; przed zimą zgromadź opał, jedzenie i ciepłe ubrania" }, // season.rs: a season is ten days
    Tip { en: "In a storm, lightning seeks high ground, open places and metal", simple: "In a storm, stay off open hills and put metal away", ru: "В грозу молния ищет высоту, открытое место и металл", pl: "W czasie burzy piorun szuka wzniesień, otwartej przestrzeni i metalu" }, // lightning.rs: height, exposure and metal
    Tip { en: "A sail cannot take you straight into the wind; row instead", simple: "To go against the wind, use the oars", ru: "Парус не повезёт прямо против ветра — садитесь на вёсла", pl: "Żagiel nie popłynie prosto pod wiatr — chwyć za wiosła" }, // raft.rs: no push straight into the wind
    Tip { en: "Walk east long enough and you come back from the west", simple: "The world is round: go east and you return from the west", ru: "Идите на восток достаточно долго — и вернётесь с запада", pl: "Idź dość długo na wschód, a wrócisz od zachodu" }, // worldgen/planet.rs: x closes round the planet
    Tip { en: "Past about 76 degrees lies the polar ice, and nothing there will burn", simple: "Far north and south is ice. There is no wood there", ru: "За 76° начинается полярный лёд, и гореть там нечему", pl: "Za 76° zaczyna się lód polarny i nie ma tam nic, co by się paliło" }, // worldgen/planet.rs: POLAR_CAP; worldgen.rs: nothing burns on the ice
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_are_about_forty_tips_and_every_one_is_short_and_in_the_font() {
        assert!(TIPS.len() >= 36, "only {} tips", TIPS.len());
        for tip in TIPS {
            for language in Language::ALL.iter().copied() {
                let text = tip.text(language);
                assert!(!text.is_empty() && text.chars().count() <= 120, "{language:?}: {text:?}");
                assert!(
                    text.chars().all(crate::engine::texture::has_glyph),
                    "{language:?}: {text:?} has a letter the font cannot draw"
                );
            }
        }
    }

    #[test]
    fn a_long_load_walks_the_whole_list_before_it_repeats_a_tip() {
        let shown: std::collections::HashSet<*const Tip> =
            (0..TIPS.len()).map(|i| tip_at(i as f64 * SECONDS_EACH + 0.5, 3) as *const Tip).collect();
        assert_eq!(shown.len(), TIPS.len());
    }
}

//! What the server tells a player, as a code the client says in their
//! language (`ServerMessage::Notice`).
//!
//! ## Why codes
//!
//! Every refusal and notice the server sent used to be an English sentence
//! in `ServerMessage::Error` or a server chat line -- "the wood is wet", "it
//! will not stand for the knife" -- and a game that ships in Russian and
//! Polish told a Russian player why their fire would not light in English.
//! The words belong to the player's language, which only the client knows;
//! the server knows only *which* thing happened. `rack::Trade`, the barter
//! stall's refusals (the stall is gone) and `ServerMessage::Caught` already
//! worked this way, each
//! with a message of its own; this is the one message for everything else,
//! so a new refusal is one variant here and one row in the client's
//! `ui::lang` rather than a new message on the wire.
//!
//! ## Rejected
//!
//! * *The client translating the English it is sent.* A table keyed by the
//!   sentence breaks silently the day somebody fixes a typo on the server.
//! * *A message per subject* (`HorseRefused`, `WetRefused`, ...), the way the
//!   rack and the stall went. Each would be an arm in the client's match that
//!   does the same thing -- put the words in the banner -- and a protocol
//!   change every time a subject is added.
//! * *The English kept here beside the code.* It would be a second copy of the
//!   client's English row, and the two would drift; the server's own tests
//!   compare codes, which is the stronger check anyway.
//!
//! **Appended only.** bincode sends a variant as its index, so a variant put
//! in the middle would make every later one say something else to a client a
//! version behind.

use serde::{Deserialize, Serialize};

/// Something the server tells one player. See the module note.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Notice {
    // ---- tending an animal (`Animals::tend`) ----
    NothingInHand,
    AnimalGone,
    TooFarAway,
    CannotBeKept,
    NothingToShear,
    TameItFirst,
    FleeceNotGrown,
    OnlyEweGivesMilk,
    NoMilkYet,
    ShiesAway,
    NotHungry,
    DoesNotEatThat,
    // ---- horses (`Animals::saddle_up`, `Animals::mount`, `horses`) ----
    GoesOnAHorse,
    BreakItFirst,
    TooYoungToCarry,
    AlreadySaddled,
    AlreadyBagged,
    AlreadyRiding,
    CannotRideThat,
    SomebodyOnIt,
    TooYoungToRide,
    GentleItFirst,
    LetItSettle,
    HorseThrowsYou,
    HorseIsYours,
    HorseTakesFood,
    NoBagsInReach,
    HorseGone,
    NothingToUnbuckle,
    PackCannotTakeBags,
    // ---- the wet (`wet`) ----
    WoodWet,
    FuelWet,
    TorchWet,
    // ---- the pack and the vessels ----
    PackFull,
    JugNotEmpty,
    BarrelFull,
    BarrelEmpty,
    EmptyRucksackFirst,
    NowhereForBowl,
    // ---- tools and stations ----
    ToolBroke,
    NeedsAKnife,
    NeedHammerAtAnvil,
    NeedSawAtSawhorse,
    HoldBladeToSharpen,
    NotAtStation,
    NotARun,
    NothingOnAnvil,
    PieceWentCold,
    // ---- the field ----
    FurrowHasAsh,
    AshDugIn,
    // ---- sleeping and sitting ----
    AlreadyAsleep,
    HurtCannotSleep,
    TooHungryToSleep,
    TooThirstyToSleep,
    BedTaken,
    SeatTaken,
    NoRoomToSit,
    // ---- rafts, traps, lines, lids ----
    StepAboardForOars,
    RaftAlreadyThere,
    TrapEmpty,
    LineParted,
    WillNotOpen,
    // ---- appended ----
    NoRoomToTakeOff,
    TooMuchLyingAround,
    SetDownOnSolidGround,
    RaftNeedsOpenWater,
    // ---- the shore and the grove ----
    /// **A monkey has taken what was in your hand.** Appended, like every
    /// notice before it, because the index is on the wire.
    MonkeyTakesIt,
    // ---- the last six English sentences the server was sending ----
    //
    // These were `ServerMessage::Error(String)` with the words written into
    // the server in English, which is a Russian player being answered in a
    // language they did not choose. Four of them the client could already
    // say in four languages -- it refuses the same gestures itself, before
    // asking (`logic::fishing::Notice`) -- and it only ever saw the English
    // when its guess and the server's disagreed, which is exactly the
    // moment nobody is looking for a translation bug.
    /// A snare that is set and has caught nothing.
    SnareEmpty,
    /// A salt pan of sea water that has not finished drying.
    PanDrying,
    /// An empty salt pan, and no jug of water in the hand.
    PanWantsSea,
    /// An empty salt pan, and a jug of fresh water in the hand.
    PanFreshWater,
    /// **Said once, at the swallow.** Drinking from the sea.
    SeaWaterIsSalt,
    /// The same, for standing water.
    StaleWater,
    // ---- home ----
    /// **Woken rested**: the night was slept in a bed in a shut room by a
    /// lit fire (`comfort::rests_at_home`), and the half day ahead costs less
    /// food. Said at the waking, because a buff nobody is told about is a
    /// buff nobody goes home for.
    SleptAtHome,
    // ---- the rest of the English the server was sending ----
    //
    // Every `ServerMessage::Error` that was still an English sentence, and
    // the pit's and the charcoal pile's words, which went out as chat lines
    // in English too. The ones that carry a number are sent as
    // `ServerMessage::Said` with the numbers beside the code (`Said`), and
    // the client's row has `{0}`, `{1}` where they go.
    /// The anticheat refused an edit. The reason stays in the server's log:
    /// it is for an operator, not a player.
    EditPutBack,
    PluginRefused,
    NotInsideYourself,
    /// A block or a course laid where another player stands. Their name is
    /// not said: a refusal is about the gesture.
    NotInsideSomebody,
    NeedBetterTool,
    NeedsSolidGround,
    LeanToNeedsRoom,
    BedNeedsRoom,
    RackNeedsRoom,
    DoorNeedsRoom,
    TorchNeedsRoom,
    DoesNotGoThere,
    NotCarryingThat,
    /// A block edit the world could not write: past the top or the bottom of it.
    PastTheEdge,
    CannotMakeThat,
    NotCarryingEnough,
    WallWantsMortar,
    WallFinished,
    LiftStillWet,
    HeadArmourFell,
    ChestArmourFell,
    LegsArmourFell,
    FeetArmourFell,
    BackArmourFell,
    FlintShattered,
    /// `{0}` is how many.
    FlintsShattered,
    TrunkScored,
    BarrelHoldsWater,
    BarrelHoldsGrain,
    BarrelHoldsOtherGrain,
    BarrelWantsFullJug,
    OnlyGrainInBarrel,
    /// Said at the swallow, like `StaleWater`.
    WrongCap,
    MeatTurned,
    RawFlesh,
    /// A dressing offered to a part with nothing on it that the dressing
    /// treats.
    NothingItWouldHelp,
    EdgeAlreadySharp,
    ShortOfMaterials,
    NoRoomForIt,
    StruckEarly,
    OutOfTurn,
    Rushed,
    RunNotYet,
    CastShort,
    TooShallowToFish,
    NoFishHere,
    /// `{0}` sticks and `{1}` log make a firepit; `{2}` sticks and `{3}` logs
    /// are lying here.
    FirepitWants,
    NoRaftThere,
    SomebodyAtOars,
    PitNeedsFloor,
    PitOpenAtSide,
    PitSmothered,
    TakePotteryOut,
    PitHoldsEight,
    /// `{0}` fibre, then `{1}` logs.
    PitFibreFirst,
    /// `{0}` logs.
    PitFibrePacked,
    /// `{0}` needed, `{1}` there.
    PitFibreBeforeLogs,
    /// `{0}` fibre and `{1}` logs; `{2}` fibre there.
    PitLitWithFibreAndLogs,
    PitFull,
    /// `{0}` needed, `{1}` there.
    PitLitWithLogs,
    /// `{0}` of `{1}`.
    PitLogs,
    /// `{0}` minutes.
    PitBurning,
    RainOnPit,
    NothingToFire,
    PitAlight,
    PileNeedsFloor,
    PileOpen,
    /// `{0}` minutes.
    CharcoalBurning,
    /// `{0}` logs.
    PileHolds,
    /// `{0}` seconds.
    PileAlight,
    // ---- the field, turned (`lib.rs`, `field_note`) ----
    RichSoilWatered,
    RichSoilDry,
    ThinSoilWatered,
    ThinSoilDry,
    SoilWatered,
    SoilDry,
    // ---- a death, told to everybody (`report_vitals`) ----
    /// `{who}` `{cause}`: see `Said::death`.
    PlayerDied,
    // ---- the night ----
    /// **Woken by wolves.** The night was asked whether it found a sleeper
    /// out in the open with no fire (`animals::found_asleep_odds`), and it
    /// did: the clock stops where they came, the sleeper is on their feet,
    /// and the pack is at the edge of a lunge. Said at once, because it is
    /// the only warning there is.
    WokenByWolves,
    // ---- appended: the body, which is not a blow ----
    //
    // **The bed used to answer all of these with `HurtCannotSleep`.** Hunger,
    // thirst, the cold, the heat, bad water and a bad mushroom all went down
    // the same path a wolf's teeth did (`survival::Harm`), so a player who
    // crawled in out of a blizzard was told something was still hitting them
    // and went looking for the animal. Two of the six needed words of their
    // own; the rest either had them already (`TooHungryToSleep`,
    // `TooThirstyToSleep`) or are no longer a reason to keep anybody up.
    /// **Too cold to sleep**: past `body::FREEZING`, where the cold is
    /// taking health. Said instead of letting the player lie down and be
    /// billed for the night in one step, which is the rule
    /// `TooHungryToSleep` was written for.
    TooColdToSleep,
    /// The other end: past `body::SCALDING`.
    TooHotToSleep,
    // ---- appended: the garden (`garden`) ----
    /// **A cut plant has no root.** Refused when a flower, a herb or a bush's
    /// brushwood picked the ordinary way is put in the ground: only one dug
    /// up whole with the sprint key held takes (`garden::plantable`). Said,
    /// because otherwise the careful dig is a thing nobody finds.
    NoRootToPlant,
    /// News: feed went into a pot's earth and it is richer for it.
    PotFed,
    /// News: feed went into a pot's earth and it is too much -- burnt,
    /// slower and poorer until a harvest or two has taken it down
    /// (`garden::OVERFED`).
    PotOverfed,
    /// Refused: the pot's earth holds all it can (`garden::MOST_FERTILITY`).
    PotTakesNoMore,
    /// Refused: a pot carried with its plant is put down only where the
    /// plant has the cell over the pot to stand in.
    PotNeedsRoom,
    // ---- appended: the seal and the cache (`seal`, `cache`) ----
    /// Refused: an empty jug is not sealed -- there is nothing to keep.
    NothingToSeal,
    /// Refused: a must is still working, and a seal on it would burst.
    MustStillWorking,
    /// News: the river got to a clay seal and it is mud; the jug is open.
    ClaySealSoftened,
    /// News: the heat got to a wax seal and it ran; the jug is open.
    WaxSealRan,
    /// News: a fall that hurt tipped out an open jug of something that runs.
    JugTippedOut,
    /// News: an open jug in the heat has given its water to the air.
    JugDriedOut,
    // ---- appended: the dry summer (`drought`) ----
    /// News: the signs -- hot days running, no cloud coming, the bare earth
    /// starting to crack (`drought::Stage::Signs`). Said once, to a player
    /// standing where it is so, the moment it becomes so: the warning that
    /// there is a day and a half to dig the channel.
    DroughtSigns,
    /// News: the drought proper -- the turf yellowing, a field without water
    /// dying, the ponds going down (`drought::Stage::Drought`).
    DroughtBites,
    /// News: it has broken. Said when the spell ends over a player who was
    /// told it had begun.
    DroughtBroke,
    /// Refused: a hide bundle or a lidded pot goes into a hole -- earth or
    /// stone under it and on all four sides -- and nowhere else (`cache`).
    CacheGoesInAHole,
    // ---- appended: the load (`load::Burden`) ----
    /// News: the pack has gone past what a body can move under
    /// (`load::Burden::Immovable`). Said once as the line is crossed, so a
    /// player who cannot walk knows why and that putting something down is
    /// the way out.
    TooHeavyToMove,
    // ---- appended: keeping (`Animals::tend`) ----
    /// News: the feed just taken was the one that made the animal tame.
    ///
    /// **A ewe fed tame used to say nothing.** The grain left the hand three
    /// times and the third time was like the first two, so the one moment a
    /// keeper waits a day and a half for went by unmarked, and the only way
    /// to learn it had happened was to walk away and see whether she ran.
    /// The horse always had its word (`HorseTakesFood`); this is the sheep's
    /// and the boar's.
    AnimalTamed,
    // ---- appended: things that stand on a slope (`geometry::standing_level`) ----
    /// Refused: the two halves of a bed would stand at two heights -- one on
    /// a lip, one on the whole ground beside it. Said, because the cell that
    /// is wrong is the one the player is not looking at.
    BedUneven,
    /// Refused: the two columns of a drying rack would stand at two heights.
    RackUneven,
    // ---- appended: the dairy (`dairy`) ----
    /// Refused: the rennet is in and the milk is setting; nothing goes in or
    /// comes out until it has.
    MilkSetting,
    /// Refused: the curd is lifted out with salt in the hand -- it is the
    /// salt that makes it a cheese.
    CurdWantsSalt,
    /// Refused: the barrel holds milk, curd or whey, and the thing offered
    /// is not for it.
    BarrelHoldsMilk,
    /// Refused: the jug already holds all the milk it can.
    JugFullOfMilk,
    /// Refused: whey in the barrel; tip it out with a bare hand first.
    BarrelHoldsWhey,
    /// Refused: rennet into a barrel with no milk in it.
    RennetWantsMilk,
    // ---- appended: the mortar (`mortar`) ----
    /// Refused: what is in the hand is nothing a pestle makes anything of.
    MortarWillNotGrind,
    /// Refused: four handfuls are in the bowl, which is all it holds.
    MortarFull,
    /// Refused: another thing is in the bowl, and two pounded together is
    /// a mess nobody asked for.
    MortarHoldsOther,
    /// Refused: what is in the bowl is paste, and comes out before anything
    /// goes in.
    MortarTakePasteFirst,
    /// News: the last stroke went home and the bowl is paste.
    MortarGround,
    // ---- appended: the churn (`churn`) ----
    /// Refused: only milk goes in a churn, and a bowl or a jug dips out.
    ChurnWillNotTake,
    /// Refused: four milkings are in the churn, which is all it holds.
    ChurnFull,
    /// Refused: milk poured onto butter or buttermilk; empty it first.
    ChurnEmptyItFirst,
    /// Refused: the butter floats over the buttermilk; lift it out (an
    /// empty hand) before a bowl goes in.
    ChurnLiftButterFirst,
    /// Refused: buttermilk is dipped with a bowl, or tipped out crouched.
    ChurnDipOrTip,
    /// News: the last stroke went home and the butter has come.
    ChurnButterCome,
    // ---- appended: the spit (`spit`) ----
    /// Refused: a spit goes over a fire, in the cell above a campfire or a
    /// fire pit.
    SpitWantsFire,
    /// Refused: what is in the hand is not a piece of meat or a fish.
    SpitWillNotTake,
    /// Refused: something is on the spit already.
    SpitHoldsMeat,
    /// Refused: a loaded spit is turned with an empty hand, and the meat
    /// taken off crouched.
    SpitTurnOrTake,
    // ---- appended: scraping a hide (scraping, handwork) ----
    /// Refused: a stroke that left the skin, or jumped across it.
    StrokeOffThePiece,
    /// Refused: work claimed on a skin that had already stiffened.
    PieceHasSet,
    /// Refused: a knife at an empty frame with no fresh skin in the pack.
    NoSkinToScrape,
    /// Refused: more than one skin on the frame; it is scraped one at a time.
    OneSkinToScrape,
    /// Refused: the skin on the frame has been scraped already.
    SkinAlreadyScraped,
    /// Refused: somebody else is working at that frame.
    FrameInUse,
    /// Refused: the skin was taken off the frame while it was being worked.
    SkinTakenOff,
    /// News: a blow knocked the knife off the hide, and the work stops where
    /// it was.
    KnockedOffTheHide,
}

impl Notice {
    /// Every notice, for the client's test that each has its words in every
    /// language: a notice with no row prints `???`.
    pub const ALL: &'static [Notice] = &[
        Notice::NothingInHand,
        Notice::AnimalGone,
        Notice::TooFarAway,
        Notice::CannotBeKept,
        Notice::NothingToShear,
        Notice::TameItFirst,
        Notice::FleeceNotGrown,
        Notice::OnlyEweGivesMilk,
        Notice::NoMilkYet,
        Notice::ShiesAway,
        Notice::NotHungry,
        Notice::DoesNotEatThat,
        Notice::GoesOnAHorse,
        Notice::BreakItFirst,
        Notice::TooYoungToCarry,
        Notice::AlreadySaddled,
        Notice::AlreadyBagged,
        Notice::AlreadyRiding,
        Notice::CannotRideThat,
        Notice::SomebodyOnIt,
        Notice::TooYoungToRide,
        Notice::GentleItFirst,
        Notice::LetItSettle,
        Notice::HorseThrowsYou,
        Notice::HorseIsYours,
        Notice::HorseTakesFood,
        Notice::NoBagsInReach,
        Notice::HorseGone,
        Notice::NothingToUnbuckle,
        Notice::PackCannotTakeBags,
        Notice::WoodWet,
        Notice::FuelWet,
        Notice::TorchWet,
        Notice::PackFull,
        Notice::JugNotEmpty,
        Notice::BarrelFull,
        Notice::BarrelEmpty,
        Notice::EmptyRucksackFirst,
        Notice::NowhereForBowl,
        Notice::ToolBroke,
        Notice::NeedsAKnife,
        Notice::NeedHammerAtAnvil,
        Notice::NeedSawAtSawhorse,
        Notice::HoldBladeToSharpen,
        Notice::NotAtStation,
        Notice::NotARun,
        Notice::NothingOnAnvil,
        Notice::PieceWentCold,
        Notice::FurrowHasAsh,
        Notice::AshDugIn,
        Notice::AlreadyAsleep,
        Notice::HurtCannotSleep,
        Notice::TooHungryToSleep,
        Notice::TooThirstyToSleep,
        Notice::BedTaken,
        Notice::SeatTaken,
        Notice::NoRoomToSit,
        Notice::StepAboardForOars,
        Notice::RaftAlreadyThere,
        Notice::TrapEmpty,
        Notice::LineParted,
        Notice::WillNotOpen,
        Notice::NoRoomToTakeOff,
        Notice::TooMuchLyingAround,
        Notice::SetDownOnSolidGround,
        Notice::RaftNeedsOpenWater,
        Notice::MonkeyTakesIt,
        Notice::SnareEmpty,
        Notice::PanDrying,
        Notice::PanWantsSea,
        Notice::PanFreshWater,
        Notice::SeaWaterIsSalt,
        Notice::StaleWater,
        Notice::SleptAtHome,
        Notice::EditPutBack,
        Notice::PluginRefused,
        Notice::NotInsideYourself,
        Notice::NotInsideSomebody,
        Notice::NeedBetterTool,
        Notice::NeedsSolidGround,
        Notice::LeanToNeedsRoom,
        Notice::BedNeedsRoom,
        Notice::RackNeedsRoom,
        Notice::DoorNeedsRoom,
        Notice::TorchNeedsRoom,
        Notice::DoesNotGoThere,
        Notice::NotCarryingThat,
        Notice::PastTheEdge,
        Notice::CannotMakeThat,
        Notice::NotCarryingEnough,
        Notice::WallWantsMortar,
        Notice::WallFinished,
        Notice::LiftStillWet,
        Notice::HeadArmourFell,
        Notice::ChestArmourFell,
        Notice::LegsArmourFell,
        Notice::FeetArmourFell,
        Notice::BackArmourFell,
        Notice::FlintShattered,
        Notice::FlintsShattered,
        Notice::TrunkScored,
        Notice::BarrelHoldsWater,
        Notice::BarrelHoldsGrain,
        Notice::BarrelHoldsOtherGrain,
        Notice::BarrelWantsFullJug,
        Notice::OnlyGrainInBarrel,
        Notice::WrongCap,
        Notice::MeatTurned,
        Notice::RawFlesh,
        Notice::NothingItWouldHelp,
        Notice::EdgeAlreadySharp,
        Notice::ShortOfMaterials,
        Notice::NoRoomForIt,
        Notice::StruckEarly,
        Notice::OutOfTurn,
        Notice::Rushed,
        Notice::RunNotYet,
        Notice::CastShort,
        Notice::TooShallowToFish,
        Notice::NoFishHere,
        Notice::FirepitWants,
        Notice::NoRaftThere,
        Notice::SomebodyAtOars,
        Notice::PitNeedsFloor,
        Notice::PitOpenAtSide,
        Notice::PitSmothered,
        Notice::TakePotteryOut,
        Notice::PitHoldsEight,
        Notice::PitFibreFirst,
        Notice::PitFibrePacked,
        Notice::PitFibreBeforeLogs,
        Notice::PitLitWithFibreAndLogs,
        Notice::PitFull,
        Notice::PitLitWithLogs,
        Notice::PitLogs,
        Notice::PitBurning,
        Notice::RainOnPit,
        Notice::NothingToFire,
        Notice::PitAlight,
        Notice::PileNeedsFloor,
        Notice::PileOpen,
        Notice::CharcoalBurning,
        Notice::PileHolds,
        Notice::PileAlight,
        Notice::RichSoilWatered,
        Notice::RichSoilDry,
        Notice::ThinSoilWatered,
        Notice::ThinSoilDry,
        Notice::SoilWatered,
        Notice::SoilDry,
        Notice::PlayerDied,
        Notice::WokenByWolves,
        Notice::TooColdToSleep,
        Notice::TooHotToSleep,
        Notice::NoRootToPlant,
        Notice::PotFed,
        Notice::PotOverfed,
        Notice::PotTakesNoMore,
        Notice::PotNeedsRoom,
        Notice::NothingToSeal,
        Notice::MustStillWorking,
        Notice::ClaySealSoftened,
        Notice::WaxSealRan,
        Notice::JugTippedOut,
        Notice::JugDriedOut,
        Notice::DroughtSigns,
        Notice::DroughtBites,
        Notice::DroughtBroke,
        Notice::CacheGoesInAHole,
        Notice::TooHeavyToMove,
        Notice::AnimalTamed,
        Notice::BedUneven,
        Notice::RackUneven,
        Notice::MilkSetting,
        Notice::CurdWantsSalt,
        Notice::BarrelHoldsMilk,
        Notice::JugFullOfMilk,
        Notice::BarrelHoldsWhey,
        Notice::RennetWantsMilk,
        Notice::MortarWillNotGrind,
        Notice::MortarFull,
        Notice::MortarHoldsOther,
        Notice::MortarTakePasteFirst,
        Notice::MortarGround,
        Notice::ChurnWillNotTake,
        Notice::ChurnFull,
        Notice::ChurnEmptyItFirst,
        Notice::ChurnLiftButterFirst,
        Notice::ChurnDipOrTip,
        Notice::ChurnButterCome,
        Notice::SpitWantsFire,
        Notice::SpitWillNotTake,
        Notice::SpitHoldsMeat,
        Notice::SpitTurnOrTake,
        Notice::StrokeOffThePiece,
        Notice::PieceHasSet,
        Notice::NoSkinToScrape,
        Notice::OneSkinToScrape,
        Notice::SkinAlreadyScraped,
        Notice::FrameInUse,
        Notice::SkinTakenOff,
        Notice::KnockedOffTheHide,
    ];

    /// Whether this is news rather than a refusal: said the same way, but
    /// it does not end a run at a station the way a refusal does (the
    /// client's `ServerMessage::Notice` arm).
    pub fn is_news(self) -> bool {
        matches!(
            self,
            Notice::HorseIsYours
                | Notice::HorseTakesFood
                | Notice::AshDugIn
                | Notice::HorseThrowsYou
                // News, and the worst news the shore has: nothing was
                // refused, something was taken.
                | Notice::MonkeyTakesIt
                // Nothing was refused: the water went down. What these say
                // is what it will cost, said at the swallow rather than an
                // hour later when the sickness starts.
                | Notice::SeaWaterIsSalt
                | Notice::StaleWater
                | Notice::SleptAtHome
                // Nothing refused: something broke, went down wrong, or a
                // pit moved on a stage -- the player did the thing.
                | Notice::HeadArmourFell
                | Notice::ChestArmourFell
                | Notice::LegsArmourFell
                | Notice::FeetArmourFell
                | Notice::BackArmourFell
                | Notice::FlintShattered
                | Notice::FlintsShattered
                | Notice::WrongCap
                | Notice::MeatTurned
                // Somebody else's death refused nothing of yours.
                | Notice::PlayerDied
                | Notice::RawFlesh
                | Notice::PitFibreFirst
                | Notice::PitFibrePacked
                | Notice::PitFull
                | Notice::PitLogs
                | Notice::PitBurning
                | Notice::PitAlight
                | Notice::PileOpen
                | Notice::CharcoalBurning
                | Notice::PileAlight
                | Notice::RichSoilWatered
                | Notice::RichSoilDry
                | Notice::ThinSoilWatered
                | Notice::ThinSoilDry
                | Notice::SoilWatered
                | Notice::SoilDry
                // Nothing refused: something came.
                | Notice::WokenByWolves
                // Nothing refused: the feed went in, and this is what it did.
                | Notice::PotFed
                | Notice::PotOverfed
                // Nothing refused: the weather turned.
                | Notice::DroughtSigns
                | Notice::DroughtBites
                | Notice::DroughtBroke
                // Nothing refused: the pack got heavier.
                | Notice::TooHeavyToMove
                // Nothing refused: the feed went in, and this is what it did.
                | Notice::AnimalTamed
                // Nothing refused: a blow came, and the work stopped.
                | Notice::KnockedOffTheHide
        )
    }
}

/// A notice with the numbers it says: "3 of 6 logs on the pit kiln".
///
/// **The numbers beside the code, never in it.** A variant carrying its
/// count would not be a unit variant, and `ALL` -- what the client's rows are
/// checked against, by index -- only works for unit ones; and a count folded
/// into the words on the server is English again. So the code names the
/// sentence, the client's row has `{0}`, `{1}` where the numbers go, and
/// these fill them in order (`ui::lang::said`). A row asking for a number
/// that is not here prints the placeholder, which a test would see.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Said {
    pub what: Notice,
    pub numbers: Vec<u32>,
    /// A player's name, for the row's `{who}`. Never translated: a name is
    /// the one word in a sentence that is the same in every language.
    pub who: Option<String>,
    /// How somebody died, for the row's `{cause}`, **as the server's own
    /// English** -- the same string `ServerMessage::Died` carries, which the
    /// client already knows how to say in every language
    /// (`ui::names::death_cause`). A second code list for causes would be
    /// a second place a new way to die had to be added and could be
    /// forgotten; this way a cause with words on the death screen has
    /// words in the chat too.
    pub cause: Option<String>,
}

impl Said {
    pub fn new(what: Notice, numbers: &[u32]) -> Said {
        Said { what, numbers: numbers.to_vec(), who: None, cause: None }
    }

    /// **Somebody died, told to everyone** -- the chat line a small server
    /// reads most.
    ///
    /// It was `format!("{name} {cause}")` on the server, in English, into
    /// `ServerMessage::Chat`, so a Russian player read "Vasya drowned"
    /// under a Russian interface. Sent as a code with the name and the
    /// cause beside it, the words around them are the reader's.
    pub fn death(who: &str, cause: &str) -> Said {
        Said {
            what: Notice::PlayerDied,
            numbers: Vec::new(),
            who: Some(who.to_string()),
            cause: Some(cause.to_string()),
        }
    }
}

impl From<Notice> for Said {
    fn from(what: Notice) -> Said {
        Said { what, numbers: Vec::new(), who: None, cause: None }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `ALL` is what the client's rows are checked against, so a notice left
    /// out of it is a notice nobody checks has any words.
    #[test]
    fn every_notice_is_in_the_list_the_translations_are_checked_against() {
        // The last variant's index is the count: the list must be as long,
        // and hold no notice twice. **Name the last one here when you
        // append one** -- that is the whole check, and a notice appended
        // to the enum and forgotten in `ALL` is a notice the client is
        // never asked to have words for.
        assert_eq!(Notice::ALL.len(), Notice::KnockedOffTheHide as usize + 1);
        for (i, notice) in Notice::ALL.iter().enumerate() {
            assert_eq!(*notice as usize, i, "{notice:?} is out of place in `ALL`");
        }
    }
}

//! The catalogue: every sound the game can make, and which block sounds
//! like what.
//!
//! ## Every sound is a recording
//!
//! Twelve materials, four things that can happen to each of them
//! (digging, breaking, placing, walking on) plus a fifth that only five of
//! them can do ([`crumble_of`] -- giving way), six workshop sounds, about
//! thirty sounds that belong to nothing in particular, and fifty animal
//! cries. **Every one of them is a CC0 recording** (see
//! [`super::recorded`]), decoded at startup into the clips the mixer
//! plays.
//!
//! This file used to be two thousand lines of recipes -- noise through
//! modal resonances, a pulse train through a vocal tract for each animal,
//! crossfaded beds of drops and embers -- and the recordings were laid over
//! them one sound at a time. The player's order was "all sounds downloaded,
//! with no strings attached, and delete everything generated", so the
//! recipes and the synthesiser under them are gone. Every sound has a
//! recording (`every_sound_but_the_music_is_a_recording`); nothing is
//! quietly made up in its place.
//!
//! The materials are *acoustic* categories, not the game's own. Coal ore
//! is rock and coal is a handful of loose lumps; a flint knife is stone
//! and a bronze one is metal; a fired pot is ceramic and the wet clay it
//! was made from is soil. [`Material::of`] is where that judgement
//! lives, and it is deliberately the only place: adding a block to the
//! game means adding at most one line here, and forgetting to means the
//! block sounds like whatever its `Matter` says, which is always
//! plausible and never silent.
//!
//! ## Nothing here is allowed to be a note
//!
//! The first version of the sound sounded like a role-playing game from
//! 1991: a third of it was pure tones, some a musical interval apart. The
//! rule that came out of it outlived the recipes -- **a sound is an object
//! being disturbed, not a note being sounded** -- and
//! `nothing_in_the_bank_is_a_note` holds every recording to it, except
//! where a pitch is physics (a bubble, struck metal, an animal's voice).
//!
//! ## `hound` earns its place twice
//!
//! * **Out.** `--export-sounds <dir>` writes every recording, as the game
//!   decodes it, as `.wav` -- a file of the right length and shape for
//!   anybody who wants to replace one.
//! * **In.** Anything in `assets/sounds` named for a sound replaces its
//!   recordings. Exactly the story `embedded` tells about textures: what is
//!   built in is the fallback, and a file on disk wins.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};

use primitive_shared::animals::Species;
use primitive_shared::horse::Gait;
use primitive_shared::blocks::{self, Matter, Work};
use primitive_shared::types::{block_kind, block_name, BlockId};

use super::clip::{Clip, Rng};

/// The most numbered files a resource pack may give one sound
/// (`dig.stone.0.wav` ... `dig.stone.63.wav`). A cap only so a folder of
/// junk cannot make startup walk forever; the recordings have at most ten.
const MAX_PACK_VARIANTS: usize = 64;

/// How long one piece of the rain lasts, and how much of it is the
/// crossfade into the next.
///
/// **The soundscape lays the recorded pieces end over end, `BED_SECONDS -
/// BED_FADE` apart**, and reads both numbers from here. The recordings are
/// cut to exactly this length with an equal-power fade of this length at
/// each end, so the two numbers and the files are one decision --
/// `every_bed_is_as_long_as_the_soundscape_lays_it` holds them together.
pub const BED_SECONDS: f32 = 3.2;
pub const BED_FADE: f32 = 0.8;

/// The same two numbers for the fire, which is shorter because it is
/// placed at a block and the placement is worked out once per piece.
pub const FIRE_SECONDS: f32 = 2.4;
pub const FIRE_FADE: f32 = 0.6;

/// Where a resource pack puts its `.wav` files, under the assets folder.
pub const SOUNDS_DIR: &str = "sounds";

/// How long one piece of a horse's pace is: a walk's four beats, a trot's
/// two strides, a gallop's two. The soundscape starts the next piece as
/// this one ends (`soundscape::Hoofbeats`), so the files and these numbers
/// are one decision -- `every_hoof_piece_is_as_long_as_it_is_laid` holds
/// them together, as the rain's test holds its beds.
pub fn hoof_piece_seconds(gait: Gait) -> f32 {
    match gait {
        Gait::Walk => 1.0,
        Gait::Trot => 0.75,
        Gait::Gallop => 0.96,
    }
}

/// What a thing sounds like when it is struck.
///
/// Twelve, and each one is a genuinely different physical event rather
/// than a different loudness of the same one -- which is the test a
/// candidate has to pass to get in here. Ceramic is the newest and the
/// clearest illustration: it started as glass with a lower band, sounded
/// like a thin wine glass, and a game with a whole pottery tree in it
/// deserved better than that.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Material {
    /// Rock, ore, worked stone. The default for anything solid.
    Stone,
    /// Soil, clay, ash: a dull thud with no ring in it.
    Dirt,
    /// Turf, leaves, stems -- anything growing. A swish rather than a
    /// knock.
    Grass,
    /// Timber, standing or worked. The one material with a real
    /// resonance to it.
    Wood,
    Sand,
    /// Loose stones: gravel, pebbles, flint, lumps of coal. Several
    /// small impacts rather than one.
    Gravel,
    Snow,
    /// Ingots, metal tools, plate armour.
    Metal,
    /// Ice, and anything else that would shatter.
    Glass,
    /// Fired pottery and brick.
    Ceramic,
    /// Hide, leather, fibre, cloth, food. Almost nothing: a soft
    /// rustle.
    Cloth,
    /// Water.
    Liquid,
}

impl Material {
    pub const ALL: [Material; 12] = [
        Material::Stone,
        Material::Dirt,
        Material::Grass,
        Material::Wood,
        Material::Sand,
        Material::Gravel,
        Material::Snow,
        Material::Metal,
        Material::Glass,
        Material::Ceramic,
        Material::Cloth,
        Material::Liquid,
    ];

    /// What it is called in a filename.
    pub fn key(self) -> &'static str {
        match self {
            Material::Stone => "stone",
            Material::Dirt => "dirt",
            Material::Grass => "grass",
            Material::Wood => "wood",
            Material::Sand => "sand",
            Material::Gravel => "gravel",
            Material::Snow => "snow",
            Material::Metal => "metal",
            Material::Glass => "glass",
            Material::Ceramic => "ceramic",
            Material::Cloth => "cloth",
            Material::Liquid => "liquid",
        }
    }

    fn index(self) -> usize {
        Material::ALL.iter().position(|m| *m == self).unwrap_or(0)
    }

    /// What a block sounds like.
    ///
    /// Read on the *kind* rather than the id, so a log lying on its side
    /// and a campfire facing north are the same material as the ones
    /// facing the other way -- orientation is a rendering fact, and a
    /// table keyed on the oriented id would need four rows for every
    /// block that can turn.
    ///
    /// The order of the tests is the whole of the logic: the specific
    /// names first, then the tool and foliage questions the shared crate
    /// can answer, then `Matter` as the backstop. An ore is tested
    /// before a metal because `iron_ore` starts with `iron` and is a
    /// rock.
    pub fn of(id: BlockId) -> Material {
        let kind = block_kind(id);
        let def = blocks::definition(kind);
        let name = block_name(kind);

        if def.matter == Matter::Liquid {
            return Material::Liquid;
        }

        // ---- named exceptions, in the order they have to be asked ----
        // Rock that is named after a metal.
        // ...and the lump of malachite lying over a lode, which is ore.
        if name.ends_with("_ore") || name == "native_copper" || name == "malachite" {
            return Material::Stone;
        }
        // Anything smelted, forged, or worn as plate.
        //
        // ...and the anvil, which is bronze cast on a stump. It fell through
        // to `Stone` by its `Work` (it wants a pick), so a hammer or a pick
        // on it was the recorded pick on rock -- and setting it down was a
        // slab of stone put on the floor. Bronze is what the tool meets, and
        // the metal's recordings are a blow on metal, which is the strike an
        // anvil is for; the workbench beside it stays wood.
        if name.starts_with("copper")
            || name.starts_with("tin")
            || name.starts_with("bronze")
            || name.starts_with("iron")
            || name == "anvil"
        {
            return Material::Metal;
        }
        // Fired earth. `_raw` is the unfired form and is still clay.
        if name.ends_with("_raw") || name == "clay" {
            return Material::Dirt;
        }
        if matches!(name, "vessel" | "jug" | "jug_water" | "mould" | "brick" | "bricks" | "bowl")
            || name.starts_with("kiln")
            // ...and a jug under a seal and the cache's lidded pot (`seal`,
            // `cache`): the same fired clay, whatever is stopping its mouth.
            || matches!(name, "jug_sealed" | "jug_water_sealed" | "jug_mead_sealed" | "cache_pot")
        {
            return Material::Ceramic;
        }
        // The cache's hide bundle is a hide.
        if name == "cache_bundle" {
            return Material::Cloth;
        }
        if name == "ice" {
            return Material::Glass;
        }
        // ...and the thin layer of it lying on the ground. `snow_cover` is
        // `Matter::Loose` with no name here, so it fell through to `Dirt`:
        // walking across a snowfield or scraping the cover off a meadow
        // was a boot on soil.
        if matches!(name, "snow" | "snow_cover") {
            return Material::Snow;
        }
        if name == "sand" {
            return Material::Sand;
        }
        // **Every rock's loose forms, not only the generic ones.** The test
        // below asked for `pebble`, `gravel` and `cobblestone` by name, and
        // the world lays a pebble, a cobble and a gravel of each of its
        // fifteen rocks -- `granite_pebble`, `basalt_cobble` and the rest.
        // None of them matched, they fell through to `Matter::Solid`, and
        // `Stone`'s recorded blow is a pick on bedrock: picking a pebble up
        // off a riverbank rang "like hitting cast iron" (the owner's words).
        if name.ends_with("_pebble")
            || name.ends_with("_cobble")
            || name.ends_with("_gravel")
            || matches!(name, "stone_chips" | "handful_gravel" | "cairn" | "salt" | "salt_pan" | "salt_pan_salt")
        {
            return Material::Gravel;
        }
        if name.ends_with("_sand") || matches!(name, "handful_sand" | "flour") {
            return Material::Sand;
        }
        // **The forest floor is soft.** Moss lies on the ground under
        // trees and on stones, and it is `Matter::Solid` so it can be stood
        // on: with no name here it was rock, and a walk through a wood
        // sounded like a walk across a tiled floor. Hay, dried seagrass, a
        // tumbleweed and the litter of leaves and needles are the same kind
        // of thing. ...and a crown or a tuft alight (`wildfire`), which are
        // still the leaves and the grass they were: a hand through a burning
        // bush was the pick on rock.
        if matches!(
            name,
            "moss" | "leaf_litter" | "fir_needles" | "hay" | "dried_seagrass" | "tumbleweed" | "burning_leaves"
                | "burning_grass"
        ) {
            return Material::Grass;
        }
        // Earth in its worked and wet forms, and the things made of it:
        // the ground a hoe has turned, peat cut from a bog, a termite
        // mound, cob and daub. All of them `Solid` so they hold a shape,
        // none of them rock.
        if matches!(
            name,
            "farmland" | "peat" | "dried_peat" | "drying_peat" | "termite_mound" | "handful_earth"
                | "handful_clay" | "cob" | "cob_wall" | "daub" | "mortar" | "charcoal_pile"
        ) || name.starts_with("pit_kiln")
        {
            return Material::Dirt;
        }
        // Fired clay that is not on the list below: a planter, a roof of
        // tiles, bricks laid or drying, and an ostrich's egg, whose shell
        // is the nearest thing in the bank to a pot.
        if matches!(
            name,
            "planter" | "potted_plant" | "tile_roof" | "tile_slab" | "brick_courses" | "dry_bricks" | "ostrich_egg"
                | "jug_must" | "salt_pan_brine"
        ) {
            return Material::Ceramic;
        }
        // Bone and shell: dry, light, and they rattle -- the bank's
        // `Gravel`, as the skeleton below already is.
        if name == "bone" || name.starts_with("bone_") || name == "turtle_shell" {
            return Material::Gravel;
        }
        // Worn, woven, tied and living-and-soft: every one of these was
        // `Solid` with no name, so a wool cap set down, a bandage, a sail,
        // a saddle or a worm on a hook made the sound of a pick on rock.
        if name.starts_with("wool_")
            || name.starts_with("fur_")
            || name.starts_with("cloth")
            || matches!(
                name,
                "cotton" | "cord" | "bandage" | "splint" | "poultice" | "rucksack" | "saddle" | "saddlebags"
                    | "sail" | "nettle_bast" | "worm" | "grub" | "frog" | "fishing_fly" | "map" | "snowshoes"
                    | "roasted_grubs" | "rotten" | "tarred_tunic" | "resin" | "tar"
            )
        {
            return Material::Cloth;
        }
        // Wood that does not say so in its name: a torch is a stick, a bow
        // is a stave, a shield is boards, a club is a log end.
        if name.contains("torch")
            || name.starts_with("firepit")
            || matches!(
                name,
                "peg" | "oar" | "raft" | "frame" | "cane" | "fishing_rod" | "bow" | "composite_bow" | "club"
                    | "wooden_shield" | "hide_shield" | "bound_shield" | "birch_bark" | "willow_bark"
            )
        {
            return Material::Wood;
        }
        if name.starts_with("steel") || name == "nails" {
            return Material::Metal;
        }
        // Loose stone: several small impacts rather than one big one.
        // ...and a skeleton, which the comment below has always said and
        // this list never did: bones fell through to rock.
        if matches!(name, "gravel" | "pebble" | "flint" | "flint_flake" | "coal" | "cobblestone" | "remains")
            || name.starts_with("bones")
        {
            return Material::Gravel;
        }
        // **An animal is flesh, whatever the table calls its matter.** A
        // carcass is `Matter::Solid` so it can be stood on and cut, and a
        // solid block with no name here fell through to `Stone` -- whose
        // recorded blow is a pick on rock. Every cut into a deer rang like
        // metal ("животные ломаются со звуком метала"). Everything eaten,
        // and everything taken off an animal, is the soft sound.
        if name.starts_with("carcass")
            || primitive_shared::food::group(kind).is_some()
            || matches!(name, "pelt" | "bear_hide" | "wool" | "feather" | "sinew" | "fat" | "honey" | "beeswax")
        {
            return Material::Cloth;
        }
        // Soft things -- worn, carried, or eaten.
        if matches!(
            name,
            // A body is the soft one; its bones are under `Gravel` below,
            // which is the closest this bank has to something dry that
            // rattles.
            "hide" | "leather" | "fiber" | "leaf_handful" | "backpack" | "corpse" | "raw_meat" | "cooked_meat"
                | "bread" | "dough" | "grain" | "seeds" | "berries" | "root" | "roasted_root"
        ) || name.starts_with("leather_")
        {
            return Material::Cloth;
        }
        // Timber, worked or standing, and everything built out of it.
        if name.contains("log")
            || name.contains("planks")
            || name.contains("stick")
            // ...and a tree's pieces alight or charred (`burning_twig`,
            // `charred_bough`), whose work is any hand's and not the axe's,
            // so they did not reach the `Work::Wood` below: a burnt tree
            // broken by hand rang like rock.
            || name.ends_with("_twig")
            || name.ends_with("_bough")
            || matches!(name, "chest" | "drying_rack" | "hide_frame" | "hoe")
            || name.starts_with("campfire")
            || name.starts_with("bloomery")
        {
            return Material::Wood;
        }
        // Flint tools: a stone edge on a wooden haft, and the edge is
        // what meets whatever is being hit.
        if name.starts_with("flint") {
            return Material::Stone;
        }
        // **Every other tool is a stone head on a haft.** The metal ones
        // are named above; what is left (`stone_axe`, `wedged_axe`,
        // `wedged_pickaxe`, `stone_pickaxe`) is a knapped or ground stone
        // lashed to wood. The axes fell through to `Work::Wood` below --
        // the work an axe is *for* -- so a stone axe was timber, and its
        // voice under every blow (`soundscape::tool_voice`) was a knock on
        // a board: an axe into earth sounded like wood.
        if def.tool.is_some() {
            return Material::Stone;
        }

        // ---- what the shared crate already knows ----
        // Dry turf is turf, and sounds like it underfoot -- it is not
        // foliage (it is untinted) and not worked as a plant, so it has to
        // be named here or it would crunch like bare dirt.
        if primitive_shared::types::is_foliage(kind)
            || def.work == Work::Plant
            || name == "grass"
            || name == "dry_turf"
        {
            return Material::Grass;
        }
        if def.work == Work::Wood {
            return Material::Wood;
        }

        match def.matter {
            Matter::Solid => Material::Stone,
            Matter::Loose => Material::Dirt,
            Matter::Liquid => Material::Liquid,
        }
    }
}

/// What is happening to the material.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Impact {
    /// One blow of a swing that has not finished yet. The quietest of
    /// the four, because it repeats several times a second.
    Dig,
    /// The blow that finished it, plus the block coming apart.
    Break,
    /// Setting one down.
    Place,
    /// A foot on it.
    Step,
}

impl Impact {
    const ALL: [Impact; 4] = [Impact::Dig, Impact::Break, Impact::Place, Impact::Step];

    fn key(self) -> &'static str {
        match self {
            Impact::Dig => "dig",
            Impact::Break => "break",
            Impact::Place => "place",
            Impact::Step => "step",
        }
    }

    fn index(self) -> usize {
        Impact::ALL.iter().position(|i| *i == self).unwrap_or(0)
    }
}

/// One sound the game can ask for.
///
/// A flat enum rather than strings at the call site: a typo in
/// `audio.play(Sfx::Clik)` should not compile, and the mixer should not
/// be hashing a string on a path that runs on every footfall. Names only
/// exist for the two things that genuinely need them -- files on disk,
/// and the mod API, which cannot share a Rust enum across a `dlopen`
/// boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sfx {
    /// Something happening to a material. Four by twelve of them.
    Material(Impact, Material),

    // ---- the player's own body ----
    Jump,
    Land,
    /// Hitting water from above.
    Splash,
    /// A stroke, while swimming.
    Swim,
    /// A step through water that is not deep enough to swim in.
    ///
    /// **Its own sound, not a quiet stroke.** Wading played `Swim` at a
    /// lower gain, and a swimmer's arm hitting the surface turned down is
    /// still an arm hitting the surface: every stride along a shore was a
    /// slap. A leg pushed through the water and lifted out is a drag and a
    /// drip, and nothing but a different recording sounds like one.
    Wade,
    /// Air running out.
    Bubble,
    Hurt,
    /// A body driven onto sharpened stakes: poles knocked and shoved, a
    /// twig or a sleeve giving, and the body stopping -- not a knife.
    ///
    /// On top of `Hurt`, not instead of it, and placed where it happened:
    /// the victim hears their own leg taken, and everybody near hears it
    /// happen to a player or an animal that is not them. See
    /// `ServerMessage::Staked`.
    Staked,
    Death,
    Eat,
    Drink,

    // ---- what the player does to the world ----
    /// A swing that connects with nothing.
    Swing,
    /// One that lands on something alive.
    Hit,
    Pickup,
    Drop,
    Equip,
    Craft,
    ChestOpen,
    ChestClose,
    /// Flint on stone.
    Ignite,

    // ---- the interface ----
    Click,
    Hover,
    Back,
    /// A line arriving in chat.
    Message,

    // ---- the world itself ----
    FireCrackle,
    RainTick,
    Thunder,
    Wind,

    // ---- what lives in it ----
    //
    // **Decided on the client, from what the client already knows**: a
    // gull's position and speed came in a snapshot, and a frog is the
    // client's own (`engine::critters`). A call is a drawing of something,
    // like blood is -- nothing about the world is decided by a sound.
    /// A gull: a string of two or three harsh, falling "kyow"s.
    GullCall,
    /// A bird going up: the clatter of its first wingbeats. The sound of
    /// a covey flushed by something the player has not seen yet -- see
    /// `Soundscape::wildlife`.
    WingBeats,
    /// A frog: a quick ratchet of clicks through a throat that rings.
    FrogCroak,
    /// Bees round a hive: the hum of many wings, none of them a note. See
    /// `Soundscape::wildlife`.
    Swarm,

    // ---- the weather as a bed, not as events ----
    /// Rain under open sky: a continuous band of noise, laid end over end
    /// by the soundscape: see `BED_SECONDS`. It was once a shower of drops,
    /// and a shower of drops is heard as ticks.
    Rain,
    /// The same rain heard from under a roof or an overhang: the hiss
    /// gone, the patter on the roof left.
    RainSheltered,
    /// A light air in grass and leaves: a rustle, not a whoosh.
    WindBreeze,
    /// Wind on high ground and in a storm: a hollow moan with no note in
    /// it. `Sfx::Wind` is the third, the gust on open ground.
    WindHowl,

    // ---- something pushing through a bush ----
    /// A body moving through leaves or tall stems. The player's and an
    /// animal's are the same sound, played at their own size.
    Rustle,

    // ---- the workshops ----
    //
    // **One sound a workshop, and it is the work and not the making.**
    // `Sfx::Craft` is a generic rustle of things coming together, and it
    // is what the pack's own crafting column still plays; what these are
    // is the *place* -- a player who crafts a plank at a bench hears the
    // saw, and the same recipe run somewhere else does not, which is the
    // whole reason to carry a bench into the woods. The alternative
    // considered was one sound per recipe, and it is a hundred and fifty
    // downloads for a distinction nobody could name.
    /// The joiner's bench: a saw through a board, and a plane along one.
    WorkBench,
    /// The mason's block: a chisel and a mallet on stone.
    WorkMason,
    /// The potter's wheel: the head turning, and wet clay under a hand.
    WorkWheel,
    /// The currier's bench: leather cut with a round knife and punched.
    WorkLeather,
    /// The anvil: the hammer on hot iron, which rings -- see
    /// `nothing_in_the_bank_is_a_note`, where it is an exception for the
    /// same reason struck metal is.
    WorkAnvil,
    /// A workshop's screen opening.
    ///
    /// **Not the chest's lid.** A chest is a thing with a lid and the
    /// sound of opening one is the lid; a bench has no lid, and playing
    /// the chest's meant that stepping up to the anvil sounded like
    /// finding a box. This is tools taken up off the bench instead.
    StationOpen,

    /// Something giving way: scree off a rock face, soil off a bank, a
    /// board cracking through. See [`crumble_of`] for which materials
    /// have one and why the rest do not.
    Crumble(Material),

    // ---- the float ----
    //
    // **Its own two sounds, and not the water's.** The bite used to play
    // `Material(Dig, Liquid)`, which is a hand going into a pool -- the
    // sound of the player, at the player's own gain, for something happening
    // twelve blocks away to a cork. A float has two things to say: that it
    // is down, and that something has it.
    /// The float landing: a small plop, placed where it came down.
    FloatPlop,
    /// A fish taking the bait: the float drawn under, and the one soft
    /// bubble that comes up where it was.
    FloatBite,

    /// What an animal says, and when. See [`Cry`] and [`VOICES`].
    Animal(Species, Cry),

    /// Crickets in the grass on a warm night: a bed, laid end over end
    /// like the rain (`BED_SECONDS`), from somewhere a little way off in
    /// the grass rather than in the player's ears. When and where is
    /// `soundscape::cricket_chorus`.
    ///
    /// **A voice held to no note measure**, like the frog's: a cricket's
    /// song is a file on one wing drawn across a scraper on the other --
    /// a thing disturbed, which is this bank's whole rule -- and what
    /// comes of it is nearly one pitch, because the wing rings. Scored as
    /// a hiss it would fail for being what it is.
    Crickets,
    /// A horse's hooves: a piece of the walk, the trot or the gallop, laid
    /// end over end for as long as the horse keeps that pace. See
    /// `soundscape::Hoofbeats`.
    Hoofs(Gait, Footing),

    /// An axe biting into timber. Played *instead of* the wood's knock when
    /// the thing swung is an axe (`soundscape::blow_sounds`): the head is in
    /// the recording, where the knock had a stone laid under it and sounded
    /// like neither.
    Chop,
    /// Running water nearby -- a stream, a river's edge, a fall. A bed laid
    /// from the nearest water the soundscape found (`soundscape::water_bed`).
    Stream,
    /// A broad water's edge: waves on shingle, the lap of a lake. A bed,
    /// like the stream.
    Surf,
    /// The world with the player's head under the surface: everything above
    /// a low murmur taken away. A bed in the ears, not placed.
    Underwater,
}

/// What a hoof lands on, as far as the ear can tell.
///
/// **Two, not the twelve materials a boot has.** A hoof is one hard
/// thing, and what a listener hears of the ground under it is whether it
/// gives: a thud on earth, turf, sand or snow, a clop on stone, a road or
/// boards. Twelve would be a dozen downloads of the same horse for
/// distinctions nobody on its back could name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Footing {
    Soft,
    Hard,
}

impl Footing {
    /// Which footing a material under a hoof is.
    pub fn of(material: Material) -> Footing {
        match material {
            Material::Stone | Material::Wood | Material::Metal | Material::Glass | Material::Ceramic => Footing::Hard,
            _ => Footing::Soft,
        }
    }
}

/// What an animal is doing when it makes a sound.
///
/// **Five, and each is a thing the client can actually see happen.** The
/// server does not send an animal's state of mind, and a sound is not a
/// reason to start sending it: `soundscape::Voices` reads a calm animal
/// from a slow one, an alarm from the moment it breaks into a run, a
/// threat from a hunter breaking into a run *at you*, a wound from the
/// flash going up, and a death from an animal that was just wounded and
/// is no longer there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cry {
    /// Grazing, pecking, calling to the rest of the herd.
    Idle,
    /// Something was seen and it is leaving.
    Alarm,
    /// Something was seen and it is coming.
    Threat,
    Hurt,
    Death,
}

impl Cry {
    pub fn key(self) -> &'static str {
        match self {
            Cry::Idle => "idle",
            Cry::Alarm => "alarm",
            Cry::Threat => "threat",
            Cry::Hurt => "hurt",
            Cry::Death => "death",
        }
    }
}

/// Every animal sound there is, species by species.
///
/// **A table of the pairs that exist rather than every species times every
/// cry**, because the gaps are facts and not omissions:
///
/// * a hare is silent until it is caught -- what it does when alarmed is
///   drum the ground with a hind foot, which is its `Alarm` here, and it
///   has no idle call at all;
/// * nothing that eats grass threatens, so only the four that fight
///   (boar, wolf, bear, lion) have a `Threat`;
/// * a fish says nothing a person above the water hears -- what it has is
///   the flick of its tail as a school scatters, and the thrash on a
///   spear;
/// * a gull's calm call and its alarm are the recordings it already had
///   (`Sfx::GullCall`), so only its wound and death are here;
/// * the rat, the monkey, the crab, the three river and sea fish and the
///   five of the woods and the water (fox, elk, beaver, duck, frog) have no
///   rows at all: each speaks with somebody else's recording, at its own
///   size, and [`voice_of`] and [`throat_of`] say whose and why.
///
/// Appended to the bank after everything else, so every other sound keeps
/// its slot. `every_species_has_a_voice` holds this to `Species::ALL`.
pub const VOICES: &[(Species, Cry)] = &[
    (Species::Hare, Cry::Alarm),
    (Species::Hare, Cry::Hurt),
    (Species::Hare, Cry::Death),
    (Species::Deer, Cry::Idle),
    (Species::Deer, Cry::Alarm),
    (Species::Deer, Cry::Hurt),
    (Species::Deer, Cry::Death),
    (Species::Boar, Cry::Idle),
    (Species::Boar, Cry::Alarm),
    (Species::Boar, Cry::Threat),
    (Species::Boar, Cry::Hurt),
    (Species::Boar, Cry::Death),
    (Species::Wolf, Cry::Idle),
    (Species::Wolf, Cry::Alarm),
    (Species::Wolf, Cry::Threat),
    (Species::Wolf, Cry::Hurt),
    (Species::Wolf, Cry::Death),
    (Species::Sheep, Cry::Idle),
    (Species::Sheep, Cry::Alarm),
    (Species::Sheep, Cry::Hurt),
    (Species::Sheep, Cry::Death),
    (Species::Bear, Cry::Idle),
    (Species::Bear, Cry::Alarm),
    (Species::Bear, Cry::Threat),
    (Species::Bear, Cry::Hurt),
    (Species::Bear, Cry::Death),
    (Species::Fowl, Cry::Idle),
    (Species::Fowl, Cry::Alarm),
    (Species::Fowl, Cry::Hurt),
    (Species::Fowl, Cry::Death),
    (Species::Zebra, Cry::Idle),
    (Species::Zebra, Cry::Alarm),
    (Species::Zebra, Cry::Hurt),
    (Species::Zebra, Cry::Death),
    (Species::Antelope, Cry::Idle),
    (Species::Antelope, Cry::Alarm),
    (Species::Antelope, Cry::Hurt),
    (Species::Antelope, Cry::Death),
    (Species::Lion, Cry::Idle),
    (Species::Lion, Cry::Alarm),
    (Species::Lion, Cry::Threat),
    (Species::Lion, Cry::Hurt),
    (Species::Lion, Cry::Death),
    (Species::Fish, Cry::Alarm),
    (Species::Fish, Cry::Hurt),
    (Species::Fish, Cry::Death),
    (Species::Cod, Cry::Alarm),
    (Species::Cod, Cry::Hurt),
    (Species::Cod, Cry::Death),
    (Species::Gull, Cry::Hurt),
    (Species::Gull, Cry::Death),
    // **Last, after the gull**, so every pair above keeps its place in the
    // bank. A horse snorts and blows at rest, whinnies when it bolts,
    // squeals at a blow and goes down on a long breath out; it does not
    // threaten -- a horse that kicks is a horse getting away.
    (Species::Horse, Cry::Idle),
    (Species::Horse, Cry::Alarm),
    (Species::Horse, Cry::Hurt),
    (Species::Horse, Cry::Death),
];

/// Which sound an animal makes for a cry, if it makes one.
///
/// **The one door the soundscape asks through**, so the gull's borrowed
/// recording and the pairs [`VOICES`] leaves out are decided here and not
/// at a call site. A pair that is not in the table answers `None` rather
/// than a slot, because `Sfx::index` of a pair it does not know is somebody
/// else's sound.
pub fn voice_of(species: Species, cry: Cry) -> Option<Sfx> {
    if species == Species::Gull && matches!(cry, Cry::Idle | Cry::Alarm) {
        return Some(Sfx::GullCall);
    }
    // **The trout, the pike and the herring are heard as the school is**,
    // and that is not a saving deferred until somebody records three more
    // splashes: a fish has no voice. What these clips are is *water* -- a
    // surface broken, a body thrashing in the shallows -- and one recording
    // of that is as true of a pike as of a minnow. The cod keeps its own
    // because it is heavier water for a much heavier fish, which is the one
    // difference an ear could name.
    if matches!(species, Species::Trout | Species::Pike | Species::Herring) {
        return voice_of(Species::Fish, cry);
    }
    // **A crab has no voice, and nothing on a beach squeals when it is
    // trodden on.** It was heard as a hare -- the smallest squeal in the
    // bank -- and a shell giving out a mammal's cry was the "cubes with
    // growling" the rework was asked to end. What a crab sounds like is its
    // shell: a scuttle over sand when it runs, and a crunch of small hard
    // pieces when it is struck or broken, which is gravel coming apart.
    // `idle_chance` still gives it no calm voice at all: a beach at night is
    // the surf, not a chorus. Not a throat, so not in [`throat_of`].
    if species == Species::Crab {
        return match cry {
            Cry::Alarm => Some(Sfx::Material(Impact::Step, Material::Sand)),
            Cry::Hurt | Cry::Death => Some(Sfx::Material(Impact::Break, Material::Gravel)),
            Cry::Idle | Cry::Threat => None,
        };
    }
    // **What a beaver and a frog say when they go is water, not a voice.**
    //
    // A beaver's alarm is its tail brought down flat on the pond -- the
    // crack every beaver within earshot dives at (`Species::Beaver`) -- and
    // the bank's `Splash` is a body hitting water hard, which is that. It
    // is the player's own splash, played where the beaver is and higher
    // (`voice_pitch`), and it is what a player hears of a beaver more often
    // than the animal: a slap round the bend of a stream is a pond with a
    // beaver on it.
    //
    // A frog's is the plop of it going in off the bank, and `FloatPlop` is
    // a small thing dropping into still water -- a float, a frog: the same
    // size of thing in the same water, so it is played as it was recorded.
    // Rejected: the school's flick (`Species::Fish`'s alarm), which is a
    // tail at the surface and not a body going under, and which the fish
    // own.
    match (species, cry) {
        (Species::Beaver, Cry::Alarm) => return Some(Sfx::Splash),
        (Species::Frog, Cry::Alarm) => return Some(Sfx::FloatPlop),
        _ => {}
    }
    if let Some(sfx) = breath_of(species, cry) {
        return Some(sfx);
    }
    if let Some((lender, as_cry)) = throat_of(species, cry) {
        return voice_of(lender, as_cry);
    }
    VOICES
        .contains(&(species, cry))
        .then_some(Sfx::Animal(species, cry))
}

/// Whose throat a species with no recording of its own speaks a cry with,
/// and which of that animal's cries it takes.
///
/// **One table for [`voice_of`] and [`voice_pitch`] both**, because they
/// are one decision: which animal is making the noise decides which clip
/// plays *and* how far it is pitched, and a borrow written down in two
/// places is a fox that barks with the wolf's clip at the fox's pitch until
/// somebody edits one of them.
///
/// * **A rat is heard as a hare**, and for the same kind of reason the three
///   fish are heard as the school: these recordings are not a *hare*, they
///   are a small mammal squealing, and a rat squealing is the same throat.
///   Borrowed rather than left as a gap waiting for a file, because a rat
///   with no voice is the one animal in this game whose whole job is to be
///   heard before it is seen -- you are asleep, the room is dark, and the
///   noise is the mechanic. It gets the alarm squeal for its *idle* as well,
///   which the hare has no sound for and does not need: a hare at rest is
///   silent and a rat in your storeroom is not. It is the same clip either
///   way; what differs is when the soundscape asks for it (`idle_chance`).
/// * **A monkey is heard as the fowl**, and nothing was downloaded for it:
///   what these clips *are* is a small warm-blooded thing calling in short
///   repeated bursts -- which is what a troop in a crown is, and a bird is
///   the only animal already recorded doing it. A hare's squeal is one long
///   note and would have read as a wounded animal every time the troop
///   merely saw somebody. Its idle and its alarm are deliberately the
///   *same* clip, because for this animal they are the same event: a troop
///   chattering is a troop saying something is there, and whether that is
///   you or a branch is not a distinction a chatter makes.
/// * **A fox is heard as the wolf** -- the dog's bark, yelp and whine the
///   wolf is recorded with (`SOURCES.md`), which is what a fox is: a small
///   dog. Its calm voice at night is the *bark*, the wolf's alarm, and not
///   the scream a vixen is known for. The scream in this bank would be the
///   wolf's yelp, which is its wound; a fox that sounded wounded every night
///   would teach a player that the wound cry means nothing -- the argument
///   the monkey's chatter was chosen on. It has no threat: a fox has no
///   blow for a person (`Species::damage`), and it does not howl.
/// * **An elk is heard as the deer**, lower: the same bleat at rest, the
///   same bark when it goes. And an elk, unlike a deer, *comes at* people --
///   a cow between a player and her calf (the server's `defends`) -- so it
///   has a threat, and the threat is the bark. Rejected: the rut's bellow,
///   which is in the deer's recordings but as one of three death cries, and
///   a slot plays its variants at random; an elk charging that sometimes
///   bellowed and sometimes bleated would be worse than one that barks.
/// * **A duck is heard as the fowl**, at its own size: a bird calling on the water in
///   short bursts all day, and a flock going up in alarm. Not the gull's,
///   which is the gull's own calm voice and alarm (`Sfx::GullCall`), and one
///   sound two species own is a gull on a pond in the woods.
/// * **A beaver and a frog take the hare's wound and death**: a small mammal
///   squealing and a small thing squealing, at their own sizes -- a beaver
///   a little lower, a frog much higher. Their alarms are water, not a
///   throat: see [`voice_of`].
fn throat_of(species: Species, cry: Cry) -> Option<(Species, Cry)> {
    match (species, cry) {
        (Species::Rat, Cry::Idle) => Some((Species::Hare, Cry::Alarm)),
        (Species::Rat, cry) => Some((Species::Hare, cry)),
        (Species::Monkey, Cry::Idle) => Some((Species::Fowl, Cry::Alarm)),
        (Species::Monkey, cry) => Some((Species::Fowl, cry)),
        (Species::Fox, Cry::Idle) => Some((Species::Wolf, Cry::Alarm)),
        (Species::Fox, Cry::Threat) => None,
        (Species::Fox, cry) => Some((Species::Wolf, cry)),
        (Species::Elk, Cry::Threat) => Some((Species::Deer, Cry::Alarm)),
        (Species::Elk, cry) => Some((Species::Deer, cry)),
        (Species::Duck, cry) => Some((Species::Fowl, cry)),
        (Species::Beaver | Species::Frog, Cry::Hurt | Cry::Death) => Some((Species::Hare, cry)),
        // **A squirrel scolds as the monkey chatters**, through the fowl's
        // short bursts, higher: its calm voice and its alarm are one clip for
        // the monkey's reason. Its wound and death are the hare's squeal, a
        // small mammal's, at a squirrel's size.
        (Species::Squirrel, Cry::Idle | Cry::Alarm) => Some((Species::Fowl, Cry::Alarm)),
        (Species::Squirrel, Cry::Hurt | Cry::Death) => Some((Species::Hare, cry)),
        // **The ostrich booms like a lion**: the cock's call is a deep roar
        // with no breath in it, and people on the savanna have taken one for
        // the other for as long as both have been heard -- so the ostrich
        // borrows the lion's calm voice, higher for a smaller chest. Its
        // wound and death are a bird's, the fowl's at an ostrich's size, which
        // is as low as a borrowed voice goes.
        (Species::Ostrich, Cry::Idle) => Some((Species::Lion, Cry::Idle)),
        (Species::Ostrich, Cry::Hurt | Cry::Death) => Some((Species::Fowl, cry)),
        _ => None,
    }
}

/// **What a snake, a turtle and an ostrich say that is not a throat**: breath,
/// and the grass they go into.
///
/// * **The hiss is air**, forced out past a tongue -- a gust with no note in
///   it, which is what `Sfx::Wind`'s short gust is, at a snake's size
///   (`voice_pitch`). It is every snake's warning (`Cry::Threat`), the
///   turtle's going into its shell (it breathes out to make room), and the
///   ostrich's, which hisses at whoever is at its nest. Nothing was
///   recorded or made for it: "a thing disturbed" is this bank's whole rule,
///   and a hiss is the least of a thing disturbed there is.
/// * **A snake going, and a snake struck, is the grass it moves through**:
///   `Sfx::Rustle` played where it is, at its own size -- a snake has no
///   voice to squeal with, and what a person hears of one leaving is the
///   rustle off to the side.
/// * **An ostrich bolting is its wings**: it runs with them half open for the
///   turns, and the clatter of a bird's first wingbeats (`Sfx::WingBeats`) is
///   that at a size nobody has heard a covey go up at.
///
/// Rejected: *a hiss made for the purpose*. The bank is recordings only, and
/// it was made so by an order to delete everything synthesised (`SOURCES.md`);
/// a gust of wind is a recording of air moving, which is what a hiss is.
fn breath_of(species: Species, cry: Cry) -> Option<Sfx> {
    match (species, cry) {
        (s, Cry::Threat) if s.is_snake() => Some(Sfx::Wind),
        (s, Cry::Alarm | Cry::Hurt | Cry::Death) if s.is_snake() => Some(Sfx::Rustle),
        (Species::Turtle, Cry::Alarm | Cry::Hurt | Cry::Death) => Some(Sfx::Wind),
        (Species::Ostrich, Cry::Threat) => Some(Sfx::Wind),
        (Species::Ostrich, Cry::Alarm) => Some(Sfx::WingBeats),
        _ => None,
    }
}

/// The animal each borrowed breath was "recorded" at the size of, for
/// `voice_pitch`: a gust and a rustle have no throat to scale, so they are
/// scaled from the cobra's size, the middle of the snakes, and the wingbeats
/// from the grouse's, whose sound they are.
fn breath_size_of(sfx: Sfx) -> Species {
    match sfx {
        Sfx::WingBeats => Species::Fowl,
        _ => Species::Cobra,
    }
}

/// How far a borrowed voice is pitched from the recording it borrows, as a
/// playback rate: above one is higher and shorter, below it lower and longer.
///
/// **A borrowed throat at the animal's own size.** A voice is a tube, and
/// what it rings at goes as one over how long it is; how long it is goes as
/// the animal, and the animal's size here is its bulk: every box of its model
/// standing, added up. So a borrowed cry is
/// played at the cube root of the lender's bulk over the borrower's -- a
/// fox, under half the wolf's bulk, barks at 1.3 times the wolf's rate; an
/// elk, near enough three deer in one, bleats at 0.7 of the deer's. The
/// rustle through a bush already scales its pitch by the animal's size the
/// same way (`Soundscape::wildlife`), and a fox whose bark was the wolf's
/// own would be a wolf at the edge of the firelight -- the one mistake a
/// player at night must not be able to make, in either direction.
///
/// **Held to [`VOICE_PITCH`]**, because a resampled recording is a tape at
/// the wrong speed past a point: its length and its breath give it away as
/// the lender's clip played fast, and a frog's squeal at the full ratio
/// (1.75, and a rat's near two) would be a cartoon. Inside the range the ear
/// hears a smaller or bigger animal; past it, a trick.
///
/// Rejected: a pitch per species written by hand. It is the same number for
/// every cry an animal borrows, and a table of them is a table that says
/// nothing about why an elk is lower than a deer -- where this says it is
/// three deer's worth of animal.
///
/// **The bulk and not the box a blow lands in**, which it was: the hit box is
/// the animal's furthest reach, and a hare's is two thirds ears. Measured
/// that way a beaver -- five times a hare's weight -- squealed higher than
/// the hare, the day the hit boxes were measured off the voxel models. Nor
/// the trunk alone, which was tried and gives a grouse with a long tail and
/// a short body the voice of a bird half its size.
pub fn voice_pitch(species: Species, cry: Cry) -> f32 {
    // A tail brought down flat is a smaller, sharper blow than the body
    // `Splash` was recorded as: higher, and over sooner.
    if (species, cry) == (Species::Beaver, Cry::Alarm) {
        return BEAVER_SLAP_PITCH;
    }
    let volume = |s: Species| -> f32 {
        crate::logic::animal_model::parts(s)
            .iter()
            .filter(|part| part.gait.shown(false))
            .map(|part| part.size[0] * part.size[1] * part.size[2])
            .sum()
    };
    // A breath at the animal's size, from the size it stands for
    // (`breath_size_of`).
    if let Some(sfx) = breath_of(species, cry) {
        let at = breath_size_of(sfx);
        return (volume(at) / volume(species)).cbrt().clamp(VOICE_PITCH.0, VOICE_PITCH.1);
    }
    let Some((lender, _)) = throat_of(species, cry) else {
        return 1.0;
    };
    (volume(lender) / volume(species)).cbrt().clamp(VOICE_PITCH.0, VOICE_PITCH.1)
}

/// The range [`voice_pitch`] keeps a borrowed voice inside: a little over
/// two thirds of an octave either way.
pub const VOICE_PITCH: (f32, f32) = (0.65, 1.75);

/// How much higher a beaver's tail is than the player's own splash. See
/// [`voice_pitch`].
const BEAVER_SLAP_PITCH: f32 = 1.3;

/// The sounds that are not a material times an impact, in the order they
/// are indexed. Adding one means adding it here, to `file_name`, and a
/// row to `recorded::RECORDINGS`.
const LOOSE: [Sfx; 24] = [
    Sfx::Jump,
    Sfx::Land,
    Sfx::Splash,
    Sfx::Swim,
    Sfx::Wade,
    Sfx::Bubble,
    Sfx::Hurt,
    Sfx::Staked,
    Sfx::Death,
    Sfx::Eat,
    Sfx::Drink,
    Sfx::Swing,
    Sfx::Hit,
    Sfx::Pickup,
    Sfx::Drop,
    Sfx::Equip,
    Sfx::Craft,
    Sfx::ChestOpen,
    Sfx::ChestClose,
    Sfx::Ignite,
    Sfx::Click,
    Sfx::Hover,
    Sfx::Back,
    Sfx::Message,
    // FireCrackle, RainTick, Thunder and Wind are appended by `ALL`
    // below rather than listed here -- see the note there.
];

/// The four ambient sounds, kept apart from [`LOOSE`] only because a
/// 26-long array literal is harder to read than 22 and 4.
const AMBIENT: [Sfx; 4] = [Sfx::FireCrackle, Sfx::RainTick, Sfx::Thunder, Sfx::Wind];

/// The animals' calls, appended after [`AMBIENT`] rather than into it so
/// that every sound already in a player's `assets/sounds` keeps its index.
const WILDLIFE: [Sfx; 4] = [Sfx::GullCall, Sfx::WingBeats, Sfx::FrogCroak, Sfx::Swarm];

/// The rain beds, the two winds that joined the gust, and a body in a
/// bush -- appended after [`WILDLIFE`] for the same reason it was appended
/// after [`AMBIENT`].
const WEATHER: [Sfx; 5] = [Sfx::Rain, Sfx::RainSheltered, Sfx::WindBreeze, Sfx::WindHowl, Sfx::Rustle];

/// The four workshops of `crafting::Station`, the anvil (which is not one
/// of them -- it is a mini-game, see [`station_blow`]), and the sound of a
/// station's screen opening. Appended after [`WEATHER`] for the reason
/// that list was appended after [`WILDLIFE`].
const WORKSHOP: [Sfx; 6] = [
    Sfx::WorkBench,
    Sfx::WorkMason,
    Sfx::WorkWheel,
    Sfx::WorkLeather,
    Sfx::WorkAnvil,
    Sfx::StationOpen,
];

/// The materials that have a sound for *giving way*, in the order they
/// are indexed.
///
/// **Five out of twelve, and the seven gaps are the answer rather than a
/// backlog.** A crumble is loose debris leaving the place it was resting
/// in: scree off a face, soil off a bank, gravel raining down, sand
/// pouring, a board cracking through. Metal bends, glass and pottery
/// shatter (which is their break, and already recorded), cloth and turf
/// have nothing to shed, snow has its own soft collapse nobody has
/// recorded, and water does not crumble. A row for each of those would be
/// seven downloads whose only job is to make a table square.
pub const CRUMBLES: [Material; 5] =
    [Material::Stone, Material::Dirt, Material::Gravel, Material::Sand, Material::Wood];

/// What a recipe sounds like being made, if it is made at a workshop.
///
/// **The station decides, not the recipe.** A plank and a haft are two
/// rows of `crafting::RECIPES` and one saw; asking the station is one
/// line here instead of a table that has to grow with every recipe
/// anybody adds. `None` is the hand, the fire and the kiln -- a fire has
/// its own sound already and a pair of hands is `Sfx::Craft`.
pub fn workshop_of(station: primitive_shared::crafting::Station) -> Option<Sfx> {
    use primitive_shared::crafting::Station;
    match station {
        Station::Bench => Some(Sfx::WorkBench),
        Station::Mason => Some(Sfx::WorkMason),
        Station::Wheel => Some(Sfx::WorkWheel),
        Station::Leather => Some(Sfx::WorkLeather),
        Station::Hands | Station::Heat | Station::Forge | Station::Bloomery => None,
    }
}

/// One blow of the mini-game at a station: the hammer, or the potter's
/// hands closing on the wall of a pot.
///
/// Every blow has a sound and not only the ones that land. The marker
/// and the sweet spot are what tell a player how they did; a hammer that
/// rang only on a good blow would answer the question the bar is asking,
/// and a miss would be the smith's arm passing through the iron.
pub fn station_blow(game: primitive_shared::minigame::Game) -> Sfx {
    use primitive_shared::minigame::Game;
    match game {
        Game::Anvil => Sfx::WorkAnvil,
        Game::Wheel => Sfx::WorkWheel,
        // **Recordings the bank already has, and nothing drawn for the
        // occasion.** A saw's stroke is the joiner's bench -- wood worked
        // with an edge -- and a blade drawn along a slab of sandstone is the
        // mason's block, stone rubbed on stone. A synthesised rasp would be
        // the chiptune this game's sound refuses: a note taken, not a thing
        // disturbed.
        Game::Saw => Sfx::WorkBench,
        Game::Whet => Sfx::WorkMason,
    }
}

/// The sound of `material` giving way, if it has one.
///
/// **The one door**, like [`voice_of`]: a caller asks about a material and
/// gets `None` for the ones that do not crumble, rather than reaching for
/// `Sfx::Crumble` of something that has no slot.
pub fn crumble_of(material: Material) -> Option<Sfx> {
    CRUMBLES.contains(&material).then_some(Sfx::Crumble(material))
}

/// The sound of a quarter coming off a block being dug in slices
/// (`dig::took_a_slice`): the crumble of its material, and **soil's for
/// turf** -- a quarter cut out of a sod is roots and earth falling off a
/// spade, and grass has no crumble of its own because a lawn does not give
/// way. `None` for anything else with no crumble, which then digs silently
/// rather than borrowing something wrong.
pub fn slice_of(material: Material) -> Option<Sfx> {
    crumble_of(material).or_else(|| (material == Material::Grass).then_some(Sfx::Crumble(Material::Dirt)))
}

/// The soil under a turf, which a blow into it goes through -- `None` for
/// anything that is not turf.
///
/// **Turf is grass to walk on and earth to dig.** [`Material::of`] has one
/// answer a block, and for the meadow's turf that answer is `Grass`, which
/// is right underfoot (a boot on a lawn) and was wrong under a spade: every
/// blow into the most common ground in the game was the dry-leaf rustle and
/// nothing else, and the block coming apart had no soil falling off it. The
/// rustle stays -- the roots and the blades do tear -- and the earth is
/// laid under it. Rejected: a thirteenth material for turf, which would be
/// a fifth set of rows in every table for a block whose two halves the bank
/// already has.
pub fn sod_of(block: BlockId) -> Option<Material> {
    primitive_shared::ground::is_turf(block).then_some(Material::Dirt)
}

/// How many material-and-impact combinations there are.
const MATERIAL_SOUNDS: usize = Impact::ALL.len() * Material::ALL.len();

/// Where the crumbles begin. The one place the lists before them are
/// summed, so [`Sfx::index`] and [`slot_count`] cannot drift apart.
fn crumble_base() -> usize {
    MATERIAL_SOUNDS + LOOSE.len() + AMBIENT.len() + WILDLIFE.len() + WEATHER.len() + WORKSHOP.len()
}

/// Where the animals' voices begin.
fn voice_base() -> usize {
    crumble_base() + CRUMBLES.len()
}

/// The float's two sounds, appended after the voices for the reason every
/// list here was appended after the one before it: a slot's index is kept.
const FLOAT: [Sfx; 2] = [Sfx::FloatPlop, Sfx::FloatBite];

/// Where the float's sounds begin.
fn float_base() -> usize {
    voice_base() + VOICES.len()
}

/// The crickets and the six hoofbeats, appended after the float for the
/// reason every list here was appended after the one before it.
const NIGHT_AND_HOOVES: [Sfx; 7] = [
    Sfx::Crickets,
    Sfx::Hoofs(Gait::Walk, Footing::Soft),
    Sfx::Hoofs(Gait::Trot, Footing::Soft),
    Sfx::Hoofs(Gait::Gallop, Footing::Soft),
    Sfx::Hoofs(Gait::Walk, Footing::Hard),
    Sfx::Hoofs(Gait::Trot, Footing::Hard),
    Sfx::Hoofs(Gait::Gallop, Footing::Hard),
];

/// Where they begin.
fn hoof_base() -> usize {
    float_base() + FLOAT.len()
}

/// The axe and the water, appended after the hooves for the reason every
/// list here was appended after the one before it.
const CHOP_AND_WATER: [Sfx; 4] = [Sfx::Chop, Sfx::Stream, Sfx::Surf, Sfx::Underwater];

/// Where they begin.
fn water_base() -> usize {
    hoof_base() + NIGHT_AND_HOOVES.len()
}

/// How many slots the bank has.
fn slot_count() -> usize {
    water_base() + CHOP_AND_WATER.len()
}

/// Every sound, exactly once. The bank is a `Vec` indexed by
/// [`Sfx::index`], so this and that function are two readings of one
/// numbering and the test at the bottom of the file checks they agree.
pub fn all() -> Vec<Sfx> {
    let mut out = Vec::with_capacity(slot_count());
    for impact in Impact::ALL {
        for material in Material::ALL {
            out.push(Sfx::Material(impact, material));
        }
    }
    out.extend_from_slice(&LOOSE);
    out.extend_from_slice(&AMBIENT);
    out.extend_from_slice(&WILDLIFE);
    out.extend_from_slice(&WEATHER);
    out.extend_from_slice(&WORKSHOP);
    out.extend(CRUMBLES.iter().map(|&material| Sfx::Crumble(material)));
    out.extend(VOICES.iter().map(|&(species, cry)| Sfx::Animal(species, cry)));
    out.extend_from_slice(&FLOAT);
    out.extend_from_slice(&NIGHT_AND_HOOVES);
    out.extend_from_slice(&CHOP_AND_WATER);
    out
}

impl Sfx {
    /// Where this sound's clips live in the bank.
    #[inline]
    pub fn index(self) -> usize {
        match self {
            Sfx::Material(impact, material) => {
                impact.index() * Material::ALL.len() + material.index()
            }
            Sfx::Crumble(material) => {
                // Asked only for what `crumble_of` handed out; the
                // fallback is the first crumble rather than slot zero, on
                // the animals' reasoning below.
                let crumble = CRUMBLES.iter().position(|m| *m == material).unwrap_or(0);
                crumble_base() + crumble
            }
            Sfx::Animal(species, cry) => {
                // Only ever asked for a pair `voice_of` handed out; the
                // fallback is the first voice rather than slot zero, so a
                // mistake is at least an animal.
                let voice = VOICES.iter().position(|v| *v == (species, cry)).unwrap_or(0);
                voice_base() + voice
            }
            Sfx::FloatPlop | Sfx::FloatBite => {
                float_base() + FLOAT.iter().position(|s| *s == self).unwrap_or(0)
            }
            Sfx::Crickets | Sfx::Hoofs(..) => {
                hoof_base() + NIGHT_AND_HOOVES.iter().position(|s| *s == self).unwrap_or(0)
            }
            Sfx::Chop | Sfx::Stream | Sfx::Surf | Sfx::Underwater => {
                water_base() + CHOP_AND_WATER.iter().position(|s| *s == self).unwrap_or(0)
            }
            other => {
                let loose = LOOSE
                    .iter()
                    .chain(AMBIENT.iter())
                    .chain(WILDLIFE.iter())
                    .chain(WEATHER.iter())
                    .chain(WORKSHOP.iter())
                    .position(|s| *s == other)
                    .unwrap_or(0);
                MATERIAL_SOUNDS + loose
            }
        }
    }

    /// What the `.wav` beside the game is called, without the extension
    /// or the variant number.
    ///
    /// Dotted rather than nested in folders, so a resource pack is one
    /// flat directory and `ls` sorts it into families. The textures went
    /// the other way (`terrain/`, `plants/`) because there are two
    /// hundred of them and they are looked at one at a time; these are
    /// looked at as a set.
    pub fn file_name(self) -> String {
        match self {
            Sfx::Material(impact, material) => {
                format!("{}.{}", impact.key(), material.key())
            }
            Sfx::Jump => "player.jump".into(),
            Sfx::Land => "player.land".into(),
            Sfx::Splash => "player.splash".into(),
            Sfx::Swim => "player.swim".into(),
            Sfx::Wade => "player.wade".into(),
            Sfx::Staked => "player.staked".into(),
            Sfx::Bubble => "player.bubble".into(),
            Sfx::Hurt => "player.hurt".into(),
            Sfx::Death => "player.death".into(),
            Sfx::Eat => "player.eat".into(),
            Sfx::Drink => "player.drink".into(),
            Sfx::Swing => "hand.swing".into(),
            Sfx::Hit => "hand.hit".into(),
            Sfx::Pickup => "item.pickup".into(),
            Sfx::Drop => "item.drop".into(),
            Sfx::Equip => "item.equip".into(),
            Sfx::Craft => "item.craft".into(),
            Sfx::ChestOpen => "chest.open".into(),
            Sfx::ChestClose => "chest.close".into(),
            Sfx::Ignite => "fire.ignite".into(),
            Sfx::Click => "ui.click".into(),
            Sfx::Hover => "ui.hover".into(),
            Sfx::Back => "ui.back".into(),
            Sfx::Message => "ui.message".into(),
            Sfx::FireCrackle => "world.fire".into(),
            // **A drip now, and named for it.** This was `world.rain` when
            // the rain was a shower of these; a resource pack's file of
            // that name was a drop, and would now be taken for the whole
            // downpour.
            Sfx::RainTick => "world.drip".into(),
            Sfx::Thunder => "world.thunder".into(),
            Sfx::Wind => "world.wind".into(),
            Sfx::GullCall => "wild.gull".into(),
            Sfx::WingBeats => "wild.wings".into(),
            Sfx::FrogCroak => "wild.frog".into(),
            Sfx::Swarm => "wild.bees".into(),
            Sfx::Rain => "world.rain".into(),
            Sfx::RainSheltered => "world.rain_roof".into(),
            Sfx::WindBreeze => "world.wind_leaves".into(),
            Sfx::WindHowl => "world.wind_howl".into(),
            Sfx::Rustle => "player.rustle".into(),
            Sfx::WorkBench => "work.bench".into(),
            Sfx::WorkMason => "work.mason".into(),
            Sfx::WorkWheel => "work.wheel".into(),
            Sfx::WorkLeather => "work.leather".into(),
            Sfx::WorkAnvil => "work.anvil".into(),
            Sfx::StationOpen => "work.open".into(),
            Sfx::Crumble(material) => format!("crumble.{}", material.key()),
            Sfx::FloatPlop => "fishing.plop".into(),
            Sfx::FloatBite => "fishing.bite".into(),
            Sfx::Crickets => "world.crickets".into(),
            Sfx::Chop => "dig.chop".into(),
            Sfx::Stream => "world.stream".into(),
            Sfx::Surf => "world.surf".into(),
            Sfx::Underwater => "world.underwater".into(),
            Sfx::Hoofs(gait, footing) => format!(
                "step.hoof_{}{}",
                match gait {
                    Gait::Walk => "walk",
                    Gait::Trot => "trot",
                    Gait::Gallop => "gallop",
                },
                if footing == Footing::Hard { "_hard" } else { "" }
            ),
            Sfx::Animal(species, cry) => format!("wild.{}.{}", species.name(), cry.key()),
        }
    }
}

/// Everything the mixer can play, decoded once and shared.
pub struct Bank {
    /// A resource pack's files, indexed by [`Sfx::index`]. Empty for every
    /// sound the player has not replaced: there is nothing generated behind
    /// the recordings any more.
    clips: Vec<Vec<Arc<Clip>>>,
    pub sample_rate: u32,
    /// How many sounds a resource pack replaced. Only used for the line
    /// printed at startup, which is the one place a player finds out their
    /// pack was seen.
    pub overridden: usize,
    /// The recordings, indexed like `clips`, once they have been decoded
    /// -- see [`Bank::load_recordings`] for why that is later than the rest.
    /// An empty entry is a sound with no recording.
    recordings: OnceLock<Vec<Vec<Arc<Clip>>>>,
    /// Slots a resource pack replaced. A recording never plays over one of
    /// these: the player's file wins over everything built in.
    pinned: Vec<bool>,
    /// Which variant of each sound played last, indexed like `clips`.
    ///
    /// Atomics because the bank is shared behind an `Arc` and picked from
    /// the game thread without a lock; a lost update between two threads
    /// would at worst allow one repeat, which is what there was before.
    last: Vec<AtomicUsize>,
}

impl Bank {
    /// An empty bank for a device running at `sample_rate`: a slot for
    /// every sound, and nothing in any of them until the recordings are
    /// decoded or a resource pack is read.
    pub fn new(sample_rate: u32) -> Bank {
        let rate = sample_rate.max(8_000);
        let slots = slot_count();
        let last = (0..slots).map(|_| AtomicUsize::new(usize::MAX)).collect();
        Bank {
            clips: vec![Vec::new(); slots],
            sample_rate: rate,
            overridden: 0,
            recordings: OnceLock::new(),
            pinned: vec![false; slots],
            last,
        }
    }

    /// Decodes the recordings in [`super::recorded`], at the device's rate.
    ///
    /// **Through `&self`, so it can run on its own thread while the game
    /// is already starting.** Decoding all of them is 0.74 s on a desktop
    /// in release (236 Vorbis files, 4.5 million samples through `lewton`)
    /// and several times that on a phone -- and a phone whose startup does
    /// not service the activity loop is killed by the watchdog at five
    /// seconds (see CLAUDE.md, "Startup must service the loop"). So the
    /// bank starts empty, is handed to the mixer at once, and the
    /// recordings arrive when they are ready: the menu's first click may
    /// be silent, and nothing in a world is. Decoding lazily on first
    /// play was the other option and was rejected: the first footstep on
    /// sand would be a 20 ms hitch in the frame, on every launch.
    ///
    /// Each file is read from `assets_dir/sounds` if it is there and from
    /// the copy compiled into the game if not. A file that will not decode
    /// costs that one variant and a line on stderr; a sound all of whose
    /// files fail is silent, and the test that decodes every file is what
    /// keeps that from shipping. A second call does nothing.
    pub fn load_recordings(&self, assets_dir: &Path) {
        if self.recordings.get().is_some() {
            return;
        }
        let mut decoded = vec![Vec::new(); self.clips.len()];
        for recording in super::recorded::RECORDINGS {
            let slot = &mut decoded[recording.sfx.index()];
            for file in recording.files {
                let Some(bytes) = super::recorded::bytes(assets_dir, file) else {
                    eprintln!("sound {file}: neither on disk nor built in");
                    continue;
                };
                match super::recorded::decode_recording(recording, &bytes, self.sample_rate) {
                    Ok(clip) => slot.push(Arc::new(clip)),
                    Err(e) => eprintln!("sound {file}: {e}"),
                }
            }
        }
        let _ = self.recordings.set(decoded);
    }

    /// How many sounds have a recording to play -- zero until
    /// [`Bank::load_recordings`] has finished.
    pub fn recorded(&self) -> usize {
        (0..self.clips.len())
            .filter(|&slot| self.recording_at(slot).is_some())
            .count()
    }

    /// The recordings for a slot, if it has any and a resource pack has
    /// not replaced it.
    fn recording_at(&self, slot: usize) -> Option<&Vec<Arc<Clip>>> {
        if self.pinned.get(slot).copied().unwrap_or(false) {
            return None;
        }
        self.recordings.get()?.get(slot).filter(|clips| !clips.is_empty())
    }

    /// What a slot plays now: a resource pack's files if it has any, else
    /// the recordings, else nothing.
    fn playing(&self, slot: usize) -> Option<&Vec<Arc<Clip>>> {
        self.recording_at(slot).or_else(|| self.clips.get(slot).filter(|clips| !clips.is_empty()))
    }

    /// How many variants a sound has now -- recordings, or a resource
    /// pack's files. Only the tests ask.
    #[cfg(test)]
    pub fn variants(&self, sfx: Sfx) -> usize {
        self.playing(sfx.index()).map_or(0, Vec::len)
    }

    /// Replaces a sound's recordings with `.wav` files from `dir`.
    ///
    /// Two spellings, matching the textures: `dig.stone.wav` replaces
    /// every variant with one sound, and `dig.stone.0.wav`,
    /// `dig.stone.1.wav`, ... replace them with as many as there are,
    /// read until the first number missing. The numbered form is what
    /// `--export-sounds` writes, so a pack made by editing an export keeps
    /// its variety -- all ten rustles, not the three a recipe used to make.
    ///
    /// Missing folder is not an error -- almost nobody has one. A file
    /// that is there and unreadable *is* worth a line on stderr: the
    /// player put it there on purpose.
    pub fn load_overrides(&mut self, dir: &Path) {
        if !dir.is_dir() {
            return;
        }
        for sfx in all() {
            let base = sfx.file_name();
            let slot = sfx.index();

            let single = dir.join(format!("{base}.wav"));
            if single.is_file() {
                match read_wav(&single, self.sample_rate) {
                    Ok(clip) => {
                        self.clips[slot] = vec![Arc::new(clip)];
                        self.pinned[slot] = true;
                        self.overridden += 1;
                        continue;
                    }
                    Err(e) => eprintln!("sound {}: {e}", single.display()),
                }
            }

            let mut replaced = false;
            for variant in 0..MAX_PACK_VARIANTS {
                let path = dir.join(format!("{base}.{variant}.wav"));
                if !path.is_file() {
                    break;
                }
                match read_wav(&path, self.sample_rate) {
                    Ok(clip) => {
                        if !replaced {
                            // The first file found takes the whole slot,
                            // so a pack that supplies one variant does not
                            // leave the recordings alternating with it --
                            // which sounds like a bug rather than variety.
                            self.clips[slot].clear();
                            replaced = true;
                        }
                        self.clips[slot].push(Arc::new(clip));
                    }
                    Err(e) => eprintln!("sound {}: {e}", path.display()),
                }
            }
            if replaced {
                self.pinned[slot] = true;
                self.overridden += 1;
            }
        }
    }

    /// One of this sound's variants, at random -- and never the one that
    /// played last, when there is another. See
    /// [`super::recorded::next_variant`] for why.
    #[inline]
    pub fn pick(&self, sfx: Sfx, rng: &mut Rng) -> Option<Arc<Clip>> {
        let slot = sfx.index();
        let variants = self.playing(slot)?;
        if variants.is_empty() {
            return None;
        }
        let last = &self.last[slot];
        let chosen = super::recorded::next_variant(variants.len(), last.load(Ordering::Relaxed), rng.next_u64());
        last.store(chosen, Ordering::Relaxed);
        Some(variants[chosen].clone())
    }

    /// Writes every sound the bank plays out as `.wav`, one file per
    /// variant; a silent sound writes nothing.
    ///
    /// Answers the paths written, so `--export-sounds` can print them.
    pub fn export(&self, dir: &Path) -> std::io::Result<Vec<PathBuf>> {
        std::fs::create_dir_all(dir)?;
        let mut written = Vec::new();
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: self.sample_rate,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        for sfx in all() {
            let base = sfx.file_name();
            for (variant, clip) in self.playing(sfx.index()).into_iter().flatten().enumerate() {
                let path = dir.join(format!("{base}.{variant}.wav"));
                let mut writer = hound::WavWriter::create(&path, spec)
                    .map_err(|e| std::io::Error::other(format!("{}: {e}", path.display())))?;
                for sample in &clip.samples {
                    writer
                        .write_sample(*sample)
                        .map_err(|e| std::io::Error::other(format!("{}: {e}", path.display())))?;
                }
                writer
                    .finalize()
                    .map_err(|e| std::io::Error::other(format!("{}: {e}", path.display())))?;
                written.push(path);
            }
        }
        Ok(written)
    }

    /// Total memory a resource pack's clips occupy, for the startup line.
    pub fn bytes(&self) -> usize {
        self.clips
            .iter()
            .flatten()
            .map(|clip| clip.len() * std::mem::size_of::<i16>())
            .sum()
    }

    pub fn clip_count(&self) -> usize {
        self.clips.iter().map(Vec::len).sum()
    }

    /// How much audio a resource pack gave, in seconds. Printed at startup
    /// beside the byte count, because the two together say what was read --
    /// a file that has quietly become ten times too long shows up here.
    pub fn seconds(&self) -> f32 {
        self.clips.iter().flatten().map(|clip| clip.seconds()).sum()
    }
}

/// Reads one `.wav` and converts it to what the mixer plays: mono,
/// 16-bit, at the device's rate.
///
/// Every format `hound` can open is accepted, because the whole point of
/// the folder is that somebody drops a file in it, and "unsupported bit
/// depth" is a worse answer than a conversion. Stereo is summed rather
/// than taking the left channel -- a file whose two channels are
/// opposite phases would otherwise cancel to nothing, and someone would
/// spend an evening on it.
fn read_wav(path: &Path, device_rate: u32) -> Result<Clip, String> {
    let mut reader = hound::WavReader::open(path).map_err(|e| e.to_string())?;
    let spec = reader.spec();
    let channels = spec.channels.max(1) as usize;

    let raw: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Float => reader
            .samples::<f32>()
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?,
        hound::SampleFormat::Int => {
            // The full-scale value for this depth, so 8-, 16-, 24- and
            // 32-bit files all arrive at the same loudness.
            let scale = 1.0 / (1i64 << (spec.bits_per_sample.max(2) - 1)) as f32;
            reader
                .samples::<i32>()
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| e.to_string())?
                .into_iter()
                .map(|s| s as f32 * scale)
                .collect()
        }
    };

    let mono: Vec<i16> = raw
        .chunks(channels)
        .map(|frame| {
            let sum: f32 = frame.iter().sum();
            ((sum / channels as f32).clamp(-1.0, 1.0) * i16::MAX as f32) as i16
        })
        .collect();

    let clip = Clip { samples: mono, sample_rate: spec.sample_rate.max(1) };
    Ok(clip.ready_for(device_rate))
}

#[cfg(test)]
#[path = "bank_tests.rs"]
mod tests;


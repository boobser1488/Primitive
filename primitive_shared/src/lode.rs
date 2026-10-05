//! **Ore in its host rock**: which rock a lode sits in, which rocks each ore
//! will sit in, and the signs a lode leaves at the surface for a prospector.
//!
//! ## Why the host is in the id
//!
//! A lode used to be four kinds of block, each one picture of grey stone with
//! a mineral stamped on it -- so a seam of copper in a pink granite cliff was
//! a grey square in a pink wall, and the eye read it as a hole in the world
//! rather than as copper. The rock a lode is in is what makes it look like
//! ore at all, so it is drawn in that rock.
//!
//! Weighed:
//!
//! * **A kind per ore per rock.** Four ores in six rocks is twenty-four
//!   kinds that drop, smelt, stack and dig identically -- every `match` on
//!   an ore in the crate would have to list all of them, and the first one
//!   somebody forgets is a granite copper that the crucible refuses.
//! * **The mesher reading the neighbours.** A lode does not know which of
//!   six neighbours is its host, and a lode wholly inside a body of ore has
//!   none.
//! * **The variant field (chosen)**: three bits nothing reads on an ore,
//!   `block_kind` already strips them, so every rule that asks "is this
//!   copper ore" keeps answering by kind. Host 0 is the plain stone, which
//!   is what every lode written before this was in -- so no saved world,
//!   and no older world's new chunk, changes by one bit.
//!
//! What it costs is the dig's slices (`dig`), which spend the same field on
//! the face a bite came in from. A lode in a named rock comes away whole
//! rather than a slice at a time (`dig::digs_in_slices`): the alternative is
//! the first swing turning a pink granite lode into a grey one, which reads
//! as the picture breaking rather than the rock.
//!
//! ## Which ore in which rock
//!
//! Only on a planet (`worldgen::Scale::Planet`); every older scale is held to
//! its old ground by fingerprints (`landforms_tests`, `planet_tests`), and
//! its rock under the hills is mostly the plain stone anyway. See [`fits`].

use crate::types::{
    block_kind, BlockId, BLOCK_ANDESITE, BLOCK_BASALT, BLOCK_CHALK, BLOCK_COAL_ORE, BLOCK_COPPER_ORE, BLOCK_DIORITE,
    BLOCK_DOLOMITE, BLOCK_GABBRO, BLOCK_GNEISS, BLOCK_GOSSAN, BLOCK_GRANITE, BLOCK_IRON_ORE, BLOCK_LIMESTONE,
    BLOCK_MARBLE, BLOCK_QUARTZITE, BLOCK_SANDSTONE, BLOCK_SHALE, BLOCK_STONE, BLOCK_TIN_ORE, BLOCK_TUFF,
    VARIANT_MASK, VARIANT_SHIFT,
};

/// The rock a lode is drawn in: six families, because the variant field has
/// eight values and each family is one picture per ore (`texture`'s lode
/// run). Thirteen rocks would be thirteen pictures per ore, and nobody tells
/// a gneiss lode from a granite one at the distance a lode is found from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Host {
    /// The plain grey stone, and what every lode before this was in.
    Stone = 0,
    /// Granite, gneiss and diorite: the crystalline rock tin comes out of.
    Granite = 1,
    /// Limestone, dolomite, marble and chalk.
    Limestone = 2,
    /// Sandstone and quartzite.
    Sandstone = 3,
    /// Shale: the mud the coal measures lie in.
    Shale = 4,
    /// Andesite, tuff, basalt and gabbro: the lavas and their roots.
    Volcanic = 5,
}

impl Host {
    pub const ALL: [Host; 6] = [Host::Stone, Host::Granite, Host::Limestone, Host::Sandstone, Host::Shale, Host::Volcanic];
}

/// The four ores, in the order the client lays their pictures.
pub const ORES: [BlockId; 4] = [BLOCK_COAL_ORE, BLOCK_COPPER_ORE, BLOCK_TIN_ORE, BLOCK_IRON_ORE];

/// The green stain on a gossan: the cap over a copper lode, where the
/// malachite has come up through the rust (variant field, as `Host` is).
pub const GOSSAN_GREEN: BlockId = 1 << VARIANT_SHIFT;

/// How far under the top of the rock a lode still shows at the surface, as
/// a gossan over it and as float lying on it. Eight: deeper than a
/// shovelful of soil and a hand's worth of rock, shallower than the shaft a
/// player sinks without a reason -- so a sign is always a lode a short dig
/// away, never a promise the next twenty blocks keep.
pub const SIGN_REACH: i32 = 8;

/// Is this one of the four ores?
#[inline]
pub fn is_ore(id: BlockId) -> bool {
    matches!(block_kind(id), BLOCK_COAL_ORE | BLOCK_COPPER_ORE | BLOCK_TIN_ORE | BLOCK_IRON_ORE)
}

/// The family a rock belongs to, or `None` for anything that is not a rock
/// a lode can lie in.
pub fn host_of_rock(rock: BlockId) -> Option<Host> {
    Some(match block_kind(rock) {
        BLOCK_STONE => Host::Stone,
        BLOCK_GRANITE | BLOCK_GNEISS | BLOCK_DIORITE => Host::Granite,
        BLOCK_LIMESTONE | BLOCK_DOLOMITE | BLOCK_MARBLE | BLOCK_CHALK => Host::Limestone,
        BLOCK_SANDSTONE | BLOCK_QUARTZITE => Host::Sandstone,
        BLOCK_SHALE => Host::Shale,
        BLOCK_ANDESITE | BLOCK_TUFF | BLOCK_BASALT | BLOCK_GABBRO => Host::Volcanic,
        _ => return None,
    })
}

/// The rock an ore is drawn in. A bitten ore (`dig::DUG`) has spent the
/// field on its bite and is the plain stone's, as is a code no family has.
#[inline]
pub fn host(id: BlockId) -> Host {
    if id & crate::dig::DUG != 0 {
        return Host::Stone;
    }
    let code = ((id & VARIANT_MASK) >> VARIANT_SHIFT) as usize;
    Host::ALL.get(code).copied().unwrap_or(Host::Stone)
}

/// Is this a lode the world can hold -- a family, and one its ore lies in?
/// What `is_known_block` asks, because a client is free to invent the two
/// codes no family has, and tin in limestone, which no world ever wrote and
/// no picture is drawn for.
#[inline]
pub fn is_valid_lode(id: BlockId) -> bool {
    let code = ((id & VARIANT_MASK) >> VARIANT_SHIFT) as usize;
    Host::ALL.get(code).is_some_and(|&host| fits(id, host))
}

/// **Which rock each ore will lie in.** Each answer is a place to look and a
/// place not to bother, which is what turns the rock under a player's feet
/// into a reason to go somewhere:
///
/// * **Coal in the sediments** -- stone, shale, sandstone, limestone. It is
///   buried forest, and a forest is never buried in granite or in lava.
/// * **Copper where the hot rock is** -- granite, the lavas, and the
///   limestone they baked (a skarn). Not in sandstone or shale: a hill of
///   sandstone is a barren hill, and that is a thing a player can see from
///   across a valley.
/// * **Tin in granite and nowhere else of the named rocks.** Tin has always
///   been the granite's metal, and it is what makes a pink cliff in tin
///   country the place to dig.
/// * **Iron in anything.** It is deep and plentiful; the depth is its rule.
///
/// The plain stone takes every ore: it is the rock every older world is
/// made of, and the undifferentiated basement under a planet's named beds --
/// a host that says nothing, which is the honest thing for grey stone to say.
pub fn fits(ore: BlockId, host: Host) -> bool {
    use Host::*;
    match block_kind(ore) {
        BLOCK_COAL_ORE => matches!(host, Stone | Shale | Sandstone | Limestone),
        BLOCK_COPPER_ORE => matches!(host, Stone | Granite | Volcanic | Limestone),
        BLOCK_TIN_ORE => matches!(host, Stone | Granite),
        BLOCK_IRON_ORE => true,
        _ => false,
    }
}

/// The ore written into this rock, drawn in it -- or `None` where the rock
/// will not hold it, and the rock stays rock.
pub fn lode_in(ore: BlockId, rock: BlockId) -> Option<BlockId> {
    let host = host_of_rock(rock)?;
    fits(ore, host).then_some(block_kind(ore) | ((host as BlockId) << VARIANT_SHIFT))
}

/// Does a lode of this ore show at the surface? The metals do: their
/// sulphides weather to rust and green and leave a gossan and float. Coal
/// does not -- it is everywhere, and a sign for it would be a sign on every
/// hill (`worldgen::ore_at`).
#[inline]
pub fn shows_at_surface(ore: BlockId) -> bool {
    matches!(block_kind(ore), BLOCK_COPPER_ORE | BLOCK_TIN_ORE | BLOCK_IRON_ORE)
}

/// The gossan over a lode of this ore: green-stained over copper, rust over
/// the rest.
#[inline]
pub fn gossan_over(ore: BlockId) -> BlockId {
    if block_kind(ore) == BLOCK_COPPER_ORE { BLOCK_GOSSAN | GOSSAN_GREEN } else { BLOCK_GOSSAN }
}

/// The piece of a lode that weathers out and lies on the ground over it:
/// a lump of malachite over copper, a pebble of cassiterite over tin, a
/// rusty stone over iron -- each one picked up by hand and each one the
/// ore it came out of (`blocks`).
#[inline]
pub fn float_of(ore: BlockId) -> Option<BlockId> {
    match block_kind(ore) {
        BLOCK_COPPER_ORE => Some(crate::types::BLOCK_MALACHITE),
        BLOCK_TIN_ORE => Some(crate::types::BLOCK_STREAM_TIN),
        BLOCK_IRON_ORE => Some(crate::types::BLOCK_RUSTY_STONE),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lode_in_plain_stone_is_the_same_id_it_always_was() {
        for ore in ORES {
            assert_eq!(lode_in(ore, BLOCK_STONE), Some(ore), "{ore} in plain stone changed id");
            assert_eq!(host(ore), Host::Stone);
        }
    }

    #[test]
    fn every_lode_is_still_its_ore_by_kind_and_reads_back_its_host() {
        for ore in ORES {
            for rock in [BLOCK_GRANITE, BLOCK_LIMESTONE, BLOCK_SANDSTONE, BLOCK_SHALE, BLOCK_ANDESITE, BLOCK_GNEISS] {
                if let Some(lode) = lode_in(ore, rock) {
                    assert_eq!(block_kind(lode), ore);
                    assert_eq!(Some(host(lode)), host_of_rock(rock));
                    assert!(crate::types::is_known_block(lode), "{lode:#x} is called invented");
                    assert_eq!(crate::blocks::definition(lode).drop, crate::blocks::definition(ore).drop);
                }
            }
        }
    }

    #[test]
    fn tin_lies_in_granite_and_never_in_sandstone_limestone_shale_or_lava() {
        assert!(lode_in(BLOCK_TIN_ORE, BLOCK_GRANITE).is_some());
        for rock in [BLOCK_SANDSTONE, BLOCK_LIMESTONE, BLOCK_SHALE, BLOCK_ANDESITE] {
            assert_eq!(lode_in(BLOCK_TIN_ORE, rock), None, "tin in {rock}");
        }
        assert_eq!(lode_in(BLOCK_COPPER_ORE, BLOCK_SANDSTONE), None, "copper in a sandstone hill");
        assert_eq!(lode_in(BLOCK_COAL_ORE, BLOCK_GRANITE), None, "coal in granite");
        assert_eq!(lode_in(BLOCK_COAL_ORE, BLOCK_TUFF), None, "coal in lava");
    }

    #[test]
    fn a_code_no_family_has_is_refused_and_a_bite_reads_as_plain_stone() {
        assert!(!crate::types::is_known_block(BLOCK_COPPER_ORE | (6 << VARIANT_SHIFT)));
        assert!(!crate::types::is_known_block(BLOCK_COPPER_ORE | (7 << VARIANT_SHIFT)));
        assert!(!crate::types::is_known_block(BLOCK_TIN_ORE | ((Host::Limestone as BlockId) << VARIANT_SHIFT)));
        let bitten = BLOCK_IRON_ORE | crate::dig::DUG | (1 << VARIANT_SHIFT);
        assert_eq!(host(bitten), Host::Stone);
    }

    #[test]
    fn a_lode_in_a_named_rock_comes_away_whole_and_one_in_stone_by_slices() {
        assert!(crate::dig::digs_in_slices(BLOCK_COPPER_ORE));
        let granite = lode_in(BLOCK_COPPER_ORE, BLOCK_GRANITE).expect("copper in granite");
        assert!(!crate::dig::digs_in_slices(granite));
        assert!(crate::dig::may_be_bitten(BLOCK_COPPER_ORE), "a stone lode's bites must stay readable");
    }

    #[test]
    fn every_float_is_picked_up_by_hand_and_comes_up_as_its_ore() {
        use crate::blocks::{definition, Tier};
        for ore in [BLOCK_COPPER_ORE, BLOCK_TIN_ORE] {
            let float = float_of(ore).expect("a float");
            assert_eq!(definition(float).needs, Tier::Hand, "{} needs a tool", definition(float).name);
            assert_eq!(definition(float).drop, Some(ore), "{} does not come up as its ore", definition(float).name);
        }
        // Bog iron is iron by way of the dust (`BLOCK_IRON_DUST`), as it was.
        assert_eq!(definition(float_of(BLOCK_IRON_ORE).unwrap()).needs, Tier::Hand);
    }

    #[test]
    fn both_gossans_are_known_and_drop_one_gossan() {
        for g in [BLOCK_GOSSAN, BLOCK_GOSSAN | GOSSAN_GREEN] {
            assert!(crate::types::is_known_block(g));
            assert_eq!(crate::blocks::definition(g).drop, Some(BLOCK_GOSSAN));
        }
        assert!(!crate::types::is_known_block(BLOCK_GOSSAN | (2 << VARIANT_SHIFT)));
    }
}

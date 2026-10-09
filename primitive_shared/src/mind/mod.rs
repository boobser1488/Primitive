//! What a player has become by living: what they are good at, what they
//! know of the living world, and what they are turning over in their head.
//!
//! | module      | what it settles |
//! |-------------|-----------------|
//! | `aptitude`  | the traits a player starts with and grows by practice, and what they are called |
//! | `bestiary`  | how well a player knows each beast, plant, stone and ore, and what raises it |
//! | `pondering` | the one unknown recipe a player is thinking over, and how far they have got |
//!
//! **Foundations, not mechanics yet.** Everything here is stored, saved and
//! tested, and the server writes into it where an event it already has
//! says something true (a kill, an ore broken, a plant picked) -- but
//! nothing here changes what a player *can do*. The screens, the mini-games
//! and the effects arrive separately, each one deciding what these numbers
//! are worth, against data that has by then been collected honestly.
//!
//! ## Why one `Mind` and not three fields of the profile
//!
//! The server's profile is a positional bincode record whose every new
//! field is a format version and a frozen copy of the old shape (see
//! `primitive_server::logic::profiles`). Three fields would have cost that
//! three times over the life of these mechanics. One bundle costs it once,
//! and inside it every collection is a *list of pairs* rather than a fixed
//! row of numbers, so a trait or a kind of knowledge added later is a new
//! enum variant appended at the end -- read from an old file as simply
//! absent -- and not another version.
//!
//! Rejected: **a self-describing blob** (a map serialised as text inside
//! the bincode). It would make even a reordered enum harmless, but it puts
//! a second encoding in a file that has one, and a reordered enum is
//! already a broken protocol here (`Species` is on the wire by index).

use serde::{Deserialize, Serialize};

pub mod aptitude;
pub mod bestiary;
pub mod pondering;

/// Everything this module keeps about one player, as one saved value.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Mind {
    pub aptitudes: aptitude::Aptitudes,
    pub bestiary: bestiary::Bestiary,
    /// `None` is thinking about nothing in particular. One at a time -- see
    /// `pondering`.
    pub pondering: Option<pondering::Pondering>,
}

impl Mind {
    /// Repairs a mind read off a file: every number in range, nothing a
    /// rule could not have written. A file is not a promise.
    pub fn sanitize(&mut self) {
        self.aptitudes.sanitize();
        self.bestiary.sanitize();
        if let Some(thought) = &mut self.pondering {
            if !thought.sanitize() {
                self.pondering = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mind_comes_back_from_bincode_as_it_went_in() {
        let mut mind = Mind { aptitudes: aptitude::Aptitudes::rolled(7), ..Mind::default() };
        mind.aptitudes.practise(aptitude::Aptitude::Clay, 3.0);
        mind.bestiary.learn(bestiary::Subject::Creature(crate::animals::Species::Hare), bestiary::Knowledge::Handled);
        mind.pondering = Some(pondering::Pondering::new(crate::types::BLOCK_STONE));
        let bytes = bincode::serialize(&mind).expect("serialize");
        let back: Mind = bincode::deserialize(&bytes).expect("deserialize");
        assert_eq!(back, mind);
    }

    #[test]
    fn a_damaged_thought_is_dropped_rather_than_kept_half_read() {
        let mut mind = Mind {
            pondering: Some(pondering::Pondering { recipe: crate::types::BLOCK_STONE, progress: f32::NAN }),
            ..Mind::default()
        };
        mind.sanitize();
        assert_eq!(mind.pondering, None);
    }
}

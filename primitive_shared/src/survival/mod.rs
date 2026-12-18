//! The body and what being alive costs where it is: warmth, water, hunger,
//! wounds, a soaking, a load, and comfort.
//!
//! | module    | what it settles |
//! |-----------|-----------------|
//! | `body`    | warmth and water: the two meters the world drives |
//! | `breath`  | what a blow and a throw take out of the stamina tank, and what an empty one leaves of them |
//! | `food`    | hunger: what it costs to be alive, and what fills it back up |
//! | `comfort` | how well a body is doing where it is, and what that is worth |
//! | `shelter` | what a room does to the warmth in it |
//! | `wet`     | what a soaking does to the pack, and what dries it |
//! | `injury`  | what a blow, a fall or a fire leaves on a body |
//! | `downed`  | the minute between a body giving out and a body being dead |
//! | `load`    | what carrying a heavy pack costs |
//! | `haunt`   | where a player actually lives, as opposed to where they have been |
//! | `corpse`  | how a dead player's body lies, and so where it is walked into |

pub mod body;
pub mod breath;
pub mod food;
pub mod comfort;
pub mod shelter;
pub mod wet;
pub mod injury;
pub mod downed;
pub mod load;
pub mod haunt;
pub mod corpse;

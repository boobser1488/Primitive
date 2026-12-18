//! Fire: what is inside a hearth, the fires dug into the ground, and fire
//! that gets loose.
//!
//! | module     | what it settles |
//! |------------|-----------------|
//! | `campfire` | what an open fire looks like: its ring's rock, its state, its flame |
//! | `hearth`   | what is inside a fire: its slots, and what it cooks |
//! | `pit`      | fires in the ground: pit kiln, charcoal pit, firepit |
//! | `snag`   | what a wood fire leaves of a tree: a snag with bare branches, or a trunk down by its stump |
//! | `wildfire` | fire that spreads, smoke in a room, soot, the standing torch |
//! | `spit`     | a spit over a campfire: a piece on it, turned a quarter at a time, every side roasted |

pub mod campfire;
pub mod spit;
pub mod hearth;
pub mod pit;
pub mod snag;
pub mod wildfire;

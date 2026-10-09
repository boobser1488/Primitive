//! How thick a world's meadow grows: a choice made once, on the form that
//! makes the world, and kept with it.
//!
//! The blades themselves are the client's mesher's and nobody else's
//! (`primitive_client::engine::meadow`): they cannot be pulled up, walked
//! into or aimed at. What lives here is only the *step*, because it is
//! written into `world.toml`, read by the server and sent in `Welcome` --
//! and the server does not depend on the client.
//!
//! ## Why a world's and not a graphics setting
//!
//! It was a graphics step, and the step said two things at once: how many
//! blades a cell holds and how far from the eye they are drawn. The owner
//! asked for the first to be fixed when the world is made («густота травы
//! при создании мира») and the second kept with the graphics: how thick a
//! meadow is, is what that country looks like, and a player who turned it
//! down for frames saw a different world from a friend on the same server.
//! How far it is drawn is what a machine can afford, and stays the
//! player's (`engine::meadow::Reach`). The cost a step was measured at is
//! paid inside the reach, so a phone that draws no blades pays nothing
//! whatever the world says.

use serde::{Deserialize, Serialize};

/// How thick the turf's own blades grow in this world.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Density {
    /// The tufts alone, as the game drew grass before there were blades.
    Off,
    Sparse,
    #[default]
    Thick,
    Lush,
}

impl Density {
    pub const ALL: [Density; 4] = [Density::Off, Density::Sparse, Density::Thick, Density::Lush];

    /// One step along, held at both ends.
    pub fn step(self, delta: i32) -> Density {
        let at = Self::ALL.iter().position(|d| *d == self).unwrap_or(2) as i32;
        Self::ALL[(at + delta).clamp(0, Self::ALL.len() as i32 - 1) as usize]
    }

    /// How many blade clumps an open cell of turf holds, on average.
    ///
    /// **Measured, not guessed** (`CHANGELOG.md`, "Луг стал лугом"): on a
    /// GTX 1050 Ti at 1920x1080, world `night`, the cut-out pass is 1.25 ms
    /// with the blades off, 1.44 sparse, 1.69 thick and 1.96 lush -- the
    /// cost grows faster than the triangles, because what is paid for is
    /// the alpha-cut pixels near the eye. `Sparse` is a lawn with the ground
    /// showing through it, `Thick` a hayfield, `Lush` a meadow nobody has
    /// grazed.
    pub fn clumps(self) -> f32 {
        match self {
            Density::Off => 0.0,
            Density::Sparse => 1.0,
            Density::Thick => 2.2,
            Density::Lush => 3.5,
        }
    }
}

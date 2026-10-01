//! The world closed east to west, as the server and the client see it.
//!
//! A planet's world (`worldgen::Scale::Planet`) is a lap: block x and block
//! x plus the circumference are the same block. The generator closes its own
//! fields round the lap (`worldgen::planet`); this is what everyone else needs
//! to know about it -- one number and the range positions are kept in.
//!
//! ## Who keeps which x
//!
//! **The server keeps every x in one range** (`Wrap::wrap`): a player, an
//! animal, an item, a chest, a fire, a mark. Anything that arrives from a
//! client is taken into it at the door (`protocol::ClientMessage::wrap_into`),
//! and anything that moves is taken back into it after it moves. That is what
//! makes a chest one chest: every table the server keeps by block position --
//! and there are dozens -- is keyed by the one x a block has.
//!
//! **The client keeps its own player's x as it walked it**, a lap east of the
//! range if that is where its feet took it, and lives in an unbroken plane
//! round itself: every position the server sends is moved to the copy nearest
//! the player before anything reads it (`protocol::ServerMessage::unwrap_near`).
//! The mesher, the physics, the camera, the particles, the sounds and the
//! interpolation of every entity then never see a jump of a lap, because there
//! is none in the numbers they are handed.
//!
//! Rejected: **the client keeping its x in the range too, and stepping it back
//! a lap at the seam.** Every client-side buffer that holds a position -- the
//! chunks by their key, the meshes by their origin, the interpolation of every
//! other player and animal, the particles, the sound sources, the last
//! transform sent -- would have to be stepped back with it in the same frame,
//! and any one forgotten is a jump of forty million blocks drawn for a frame.
//! Moving the numbers at the one door they come in by is a function; moving
//! every buffer is a hunt.
//!
//! Rejected too: **the server relabelling what it sends for each client.**
//! Broadcasts are serialised once for every recipient (`PlayerRegistry::
//! broadcast`), and a message that has to be rewritten per client is a message
//! that has to be serialised per client.
//!
//! ## What does not need it
//!
//! A plane: every world but a planet's is `Wrap::PLANE`, whose every method
//! is the identity, so no older world moves a block.

/// The east-west closure of a world: its circumference and where its x range
/// begins, or nothing for a plane.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Wrap {
    /// The circumference in blocks, as a float for positions.
    lap: Option<f64>,
    /// The circumference in blocks.
    blocks: i32,
    /// The west end of the range every x is kept in: the date line in the
    /// world's own coordinates (`WorldGen::wrap_world_x`).
    west: i32,
}

impl Default for Wrap {
    fn default() -> Self {
        Wrap::PLANE
    }
}

impl Wrap {
    /// A world that does not close: every method answers its input.
    pub const PLANE: Wrap = Wrap { lap: None, blocks: 0, west: 0 };

    /// A world closed round `circumference` blocks, whose range runs from
    /// `west` to one short of `west + circumference`. Both whole chunks.
    pub fn round(circumference: i32, west: i32) -> Wrap {
        debug_assert!(circumference > 0 && circumference % crate::types::CHUNK_SIZE_X as i32 == 0);
        Wrap { lap: Some(f64::from(circumference)), blocks: circumference, west }
    }

    /// Whether the world closes at all.
    pub fn is_planet(self) -> bool {
        self.lap.is_some()
    }

    /// The circumference in blocks, or `None` for a plane.
    pub fn circumference(self) -> Option<i32> {
        self.lap.map(|_| self.blocks)
    }

    /// A position's x taken into the range.
    pub fn wrap(self, x: f64) -> f64 {
        match self.lap {
            Some(lap) => {
                let west = f64::from(self.west);
                (x - west).rem_euclid(lap) + west
            }
            None => x,
        }
    }

    /// A block column's x taken into the range. In `i64` on the way, so a
    /// column a few laps out is not an overflow.
    pub fn wrap_block(self, x: i32) -> i32 {
        match self.lap {
            Some(_) => {
                let west = i64::from(self.west);
                ((i64::from(x) - west).rem_euclid(i64::from(self.blocks)) + west) as i32
            }
            None => x,
        }
    }

    /// A chunk's x taken into the range.
    pub fn wrap_chunk(self, cx: i32) -> i32 {
        match self.lap {
            Some(_) => {
                let size = crate::types::CHUNK_SIZE_X as i32;
                let (west, round) = (i64::from(self.west / size), i64::from(self.blocks / size));
                ((i64::from(cx) - west).rem_euclid(round) + west) as i32
            }
            None => cx,
        }
    }

    /// The copy of `x` nearest `to`: `x` plus whole laps. What the client
    /// does to every x the server sends it, with its own player's x for `to`.
    pub fn near(self, x: f64, to: f64) -> f64 {
        match self.lap {
            Some(lap) => x + ((to - x) / lap).round() * lap,
            None => x,
        }
    }

    /// `near` for a block column.
    pub fn near_block(self, x: i32, to: i32) -> i32 {
        match self.lap {
            Some(_) => {
                let lap = i64::from(self.blocks);
                let (x, to) = (i64::from(x), i64::from(to));
                let laps = (to - x + lap / 2).div_euclid(lap);
                (x + laps * lap) as i32
            }
            None => x,
        }
    }

    /// `near` for a chunk's x.
    pub fn near_chunk(self, cx: i32, to: i32) -> i32 {
        match self.lap {
            Some(_) => {
                let round = i64::from(self.blocks / crate::types::CHUNK_SIZE_X as i32);
                let (cx, to) = (i64::from(cx), i64::from(to));
                let laps = (to - cx + round / 2).div_euclid(round);
                (cx + laps * round) as i32
            }
            None => cx,
        }
    }

    /// How far east `to` is of `from`, the short way round: what a distance
    /// between two kept positions is measured with. Between minus and plus
    /// half a lap on a planet.
    pub fn east_of(self, from: f64, to: f64) -> f64 {
        self.near(to, from) - from
    }

    /// A whole position moved to the copy nearest another: x through `near`,
    /// y and z as they are.
    pub fn beside(self, p: (f64, f64, f64), to: (f64, f64, f64)) -> (f64, f64, f64) {
        (self.near(p.0, to.0), p.1, p.2)
    }

    /// The Chebyshev distance between two chunks, the short way round.
    pub fn chunk_distance(self, a: crate::types::ChunkPos, b: crate::types::ChunkPos) -> i32 {
        let near = crate::types::ChunkPos::new(self.near_chunk(b.x, a.x), b.z);
        a.chebyshev_distance(near)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LAP: i32 = 65_536;
    const WEST: i32 = -32_768 - 2_048;

    fn round() -> Wrap {
        Wrap::round(LAP, WEST)
    }

    #[test]
    fn a_plane_answers_every_question_with_its_input() {
        let plane = Wrap::PLANE;
        assert_eq!(plane.wrap(1.0e9), 1.0e9);
        assert_eq!(plane.wrap_block(-77), -77);
        assert_eq!(plane.near(5.0, 1.0e7), 5.0);
        assert_eq!(plane.east_of(10.0, 3.0), -7.0);
    }

    #[test]
    fn every_copy_of_a_column_wraps_to_the_one_in_the_range() {
        let w = round();
        for x in [WEST, WEST + 1, 0, 17, WEST + LAP - 1] {
            for laps in -3..=3 {
                let copy = x + laps * LAP;
                assert_eq!(w.wrap_block(copy), x, "{copy}");
                assert_eq!(w.wrap(f64::from(copy) + 0.25), f64::from(x) + 0.25, "{copy}");
            }
        }
        assert_eq!(w.wrap_chunk(WEST / 16 - 1), (WEST + LAP) / 16 - 1);
    }

    #[test]
    fn the_copy_nearest_a_player_across_the_date_line_is_beside_them() {
        let w = round();
        let east_edge = f64::from(WEST + LAP) - 0.5;
        // A player just west of the date line, an animal just east of it.
        let animal = f64::from(WEST) + 1.5;
        assert!((w.near(animal, east_edge) - (east_edge + 2.0)).abs() < 1e-9);
        assert!((w.east_of(east_edge, animal) - 2.0).abs() < 1e-9);
        assert_eq!(w.near_block(WEST, WEST + LAP - 1), WEST + LAP);
        assert_eq!(w.near_chunk(WEST / 16, (WEST + LAP) / 16 - 1), (WEST + LAP) / 16);
        // A player a lap and more east of the range, as a client's walk can
        // leave it, still has the copy beside them.
        let far = east_edge + 3.0 * f64::from(LAP);
        assert!((w.near(animal, far) - (far + 2.0)).abs() < 1e-6);
    }

    #[test]
    fn two_chunks_either_side_of_the_date_line_are_neighbours() {
        let w = round();
        let a = crate::types::ChunkPos::new((WEST + LAP) / 16 - 1, 5);
        let b = crate::types::ChunkPos::new(WEST / 16, 6);
        assert_eq!(w.chunk_distance(a, b), 1);
    }
}

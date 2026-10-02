//! The curve of a planet's horizon, for the eye alone.
//!
//! A planet is a lap from east to west (`worldgen::planet`), and its ground
//! is drawn flat: every block is a block, "up" is +y everywhere, and the
//! physics, the light and the water never learn the world is round. What a
//! person standing on a round world sees that a flat one cannot show is the
//! far country falling away under the horizon -- so the vertex shader lowers
//! everything it draws by the drop a sphere of the planet's radius would put
//! between the eye and it: `d² / 2R` at a horizontal distance `d`
//! (`curved` in shader.wgsl). Nothing that collides, aims or casts a
//! shadow reads it; the shadow map is drawn of the flat world and looked up
//! at the flat position, which is what a shadow on curved ground would show
//! the eye anyway at the distances a shadow is drawn to.
//!
//! ## What the steps are
//!
//! * **As it is**: the planet's own radius. On the Earth's lap that is two
//!   centimetres at the edge of sight, which is the truth -- the Earth looks
//!   flat from a hill -- and on the smallest planet it is a dozen blocks at
//!   five hundred, a horizon you can see bend.
//! * **Stronger**, for the picture: the curve of a world three thousand
//!   blocks in radius whatever the planet, ten blocks of drop at the edge of
//!   a sixteen-chunk view. A lie about the planet's size told on purpose,
//!   which is why it is a step a player chooses and not the default.
//! * **Off**: the flat picture the game always drew.
//!
//! On a world that is not a planet, "as it is" is flat, because it is; the
//! stronger step still bends, being a choice about the picture.
//!
//! Rejected: **bending in the mesher.** A chunk's mesh is built once and
//! drawn from wherever the player stands, so a drop baked into it is a drop
//! measured from where the player was when it was meshed; the curve is about
//! the eye, and the eye moves every frame.

/// How much of the curve a player has asked for. A graphics setting
/// (`settings::Graphics`), so the presets carry it and a player who steps it
/// reads СВОЙ.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Curvature {
    Off,
    #[default]
    AsIs,
    Strong,
}

/// The radius the stronger step draws every world at, in blocks. See the
/// module note.
pub const STRONG_RADIUS: f64 = 3_000.0;

impl Curvature {
    /// One step along, held at both ends, for the reason `Setting::Lighting`
    /// walks rather than wraps.
    pub fn step(self, delta: i32) -> Curvature {
        const ALL: [Curvature; 3] = [Curvature::Off, Curvature::AsIs, Curvature::Strong];
        let at = ALL.iter().position(|c| *c == self).unwrap_or(1) as i32;
        ALL[(at + delta).clamp(0, 2) as usize]
    }

    /// How far a point is lowered per square block of horizontal distance
    /// from the eye: `1 / 2R`, or nought. `radius` is the planet's, or
    /// `None` on a world that is not one. What the shader is handed
    /// (`Globals::weather.y`).
    pub fn drop_per_square_block(self, radius: Option<f64>) -> f32 {
        let radius = match self {
            Curvature::Off => None,
            Curvature::AsIs => radius,
            Curvature::Strong => Some(radius.map_or(STRONG_RADIUS, |r| r.min(STRONG_RADIUS))),
        };
        radius.map_or(0.0, |r| (0.5 / r) as f32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use primitive_shared::worldgen::PlanetSize;

    #[test]
    fn the_earth_looks_flat_from_a_hill_and_a_small_planet_does_not() {
        let at = |curve: Curvature, size: PlanetSize, d: f64| f64::from(curve.drop_per_square_block(Some(size.radius()))) * d * d;
        assert!(at(Curvature::AsIs, PlanetSize::Earth, 512.0) < 0.05, "the Earth bent within sight");
        let small = at(Curvature::AsIs, PlanetSize::Small, 512.0);
        assert!((10.0..15.0).contains(&small), "the small planet drops {small} blocks at 512");
        assert!(at(Curvature::Strong, PlanetSize::Earth, 256.0) > 8.0, "the stronger step is not a visible curve");
        assert_eq!(Curvature::Off.drop_per_square_block(Some(1_000.0)), 0.0);
        assert_eq!(Curvature::AsIs.drop_per_square_block(None), 0.0, "a plane is flat as it is");
    }

    #[test]
    fn the_curve_steps_and_stops_at_both_ends() {
        assert_eq!(Curvature::AsIs.step(1), Curvature::Strong);
        assert_eq!(Curvature::Strong.step(1), Curvature::Strong);
        assert_eq!(Curvature::Off.step(-1), Curvature::Off);
    }
}

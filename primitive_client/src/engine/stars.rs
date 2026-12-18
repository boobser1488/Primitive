//! The night sky of one world: Bad Engine's since step 8a
//! (`bad_engine_render::stars` -- the seeded field, its figures, the band,
//! the cube the shader reads and how the sphere stands at a latitude),
//! re-exported here under the name it always had.
//!
//! What stayed is the calendar. The engine turns the sky one turn a day
//! plus one a year and takes the year as a share; how long this game's
//! year is and which day of it a world is on is `season`'s, so the two
//! functions below read it and hand the engine the share. They shadow the
//! engine's of the same name, which is what keeps every call site
//! (`Sky::star_rows`, the bearing hint) the call it was.

pub use bad_engine_render::stars::*;

use glam::Mat3;

/// How much of the game's year has gone on `world_days`, 0..1: the share
/// the engine's sky turns by.
///
/// **The same division the sky made before it moved**, in the same order
/// (`day_of_year / YEAR_DAYS`, then added to the hour in the engine), so
/// the frame's arithmetic is the frame it was to the last bit and no star
/// moves a pixel.
pub fn year_share(world_days: f32) -> f32 {
    primitive_shared::season::day_of_year(world_days) / primitive_shared::season::YEAR_DAYS
}

/// How far round the sky has turned, in turns, on this game's calendar:
/// the engine's [`bad_engine_render::stars::sky_turn`] with the year read
/// from `world_days`.
pub fn sky_turn(time_of_day: f32, world_days: f32) -> f32 {
    bad_engine_render::stars::sky_turn(time_of_day, year_share(world_days))
}

/// The rotation from the world into the sky's frame at this hour, day and
/// latitude: the engine's [`bad_engine_render::stars::sky_frame`] with the
/// year read from `world_days`.
pub fn sky_frame(time_of_day: f32, world_days: f32, latitude_degrees: f32) -> Mat3 {
    bad_engine_render::stars::sky_frame(time_of_day, year_share(world_days), latitude_degrees)
}

#[cfg(test)]
#[path = "stars_tests.rs"]
mod tests;

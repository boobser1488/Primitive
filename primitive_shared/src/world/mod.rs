//! The ground and the sky: what a seed makes, and what time and weather do to
//! it afterwards.
//!
//! | module       | what it settles |
//! |--------------|-----------------|
//! | `worldgen`   | the terrain, biomes and climate a seed produces |
//! | `ground`     | which rock a column is made of and what it breaks into |
//! | `lode`       | ore in its host rock: which rock a lode sits in |
//! | `fluid`      | how deep water is, and where it will flow when it can |
//! | `dripstone`  | stalagmites and stalactites: what dripping water leaves in a cave |
//! | `shore`      | the shore between sand and deep water: mussel beds and what washes up |
//! | `placenames` | the names of continents, seas, ranges, rivers and countries |
//! | `wrap`       | the world closed east to west |
//! | `season`     | the year: which season it is, and what that does to the air |
//! | `ice`        | ice in layers: how thick the cold makes it, and what breaks it |
//! | `weather`    | what is falling out of the sky, and how hard |
//! | `moon`       | where in its month the moon is, and how much of it is lit |
//! | `lightning`  | what a bolt is drawn to, and what it does where it lands |
//! | `drought`    | the dry summer: when it comes, where it bites, what it does to fire, field and herd |
//! | `upheaval`   | the ground moving on its own: slides, sagging roofs, quakes |
//! | `meadow`     | how thick a world's meadow grows, chosen when it is made |
//! | `showcase`   | the test world: a flat field with one of everything on it |
//! | `tracks`     | what a foot leaves in soft ground, and how long the ground keeps it |
//! | `held`       | water held in a cell beside the block in it: a hollow log full of its pool |

pub mod worldgen;
pub mod ground;
pub mod lode;
pub mod fluid;
pub mod dripstone;
pub mod shore;
pub mod placenames;
pub mod wrap;
pub mod season;
pub mod ice;
pub mod weather;
pub mod moon;
pub mod lightning;
pub mod drought;
pub mod upheaval;
pub mod meadow;
pub mod held;
pub mod showcase;
pub mod tracks;

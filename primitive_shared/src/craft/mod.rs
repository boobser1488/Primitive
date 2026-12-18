//! Making things: the recipe table, what a player knows, how well a thing was
//! made, and the tools and the timing games that make it.
//!
//! | module      | what it settles |
//! |-------------|-----------------|
//! | `crafting`  | the recipe table, read by the menu and by the server |
//! | `discovery` | what a player has come across, and therefore which recipes they know |
//! | `ladder`    | the seven ages from bare hands to steel, as the player can see them |
//! | `quality`   | how well a thing was made, and what that is worth afterwards |
//! | `minigame`  | the anvil's blows and the wheel's pulls: timing, and what a run is worth |
//! | `tools`     | what a tool is like to use, as against what it can open |
//! | `clay`      | raw pottery drying before it is fired |
//! | `ferment`   | what works in a pot by itself: cheese ripening, must turning to wine |
//! | `dairy`     | milk in a jug and a barrel, set with rennet, the curd salted into cheese |
//! | `seal`      | a jug stopped with wax, resin or clay, and what the seal keeps |
//! | `butchery`  | the butcher's table and the cleaver: what a carcass is worth cut on one |
//! | `mortar`    | the mortar and pestle: what goes in, how many strokes, what comes out |
//! | `dye`       | the six dyes the mortar makes, and the wool and cloth they colour |
//! | `churn`     | the plunge churn: milk in, the dasher worked, butter and buttermilk out |
//! | `handwork`  | a piece worked by hand cell by cell: the grid, the strokes, the replay and the cheat rules every grid craft shares |
//! | `scraping`  | the first of them: a fresh skin on its frame, fleshed with a knife |

pub mod crafting;
pub mod discovery;
pub mod ladder;
pub mod quality;
pub mod minigame;
pub mod tools;
pub mod clay;
pub mod ferment;
pub mod dairy;
pub mod seal;
pub mod butchery;
pub mod mortar;
pub mod dye;
pub mod churn;
pub mod handwork;
pub mod scraping;
/// The ladder from bare hands to steel, walked and totalled. Test-only: it is
/// a measurement of the recipe table, not a part of the game.
#[cfg(test)]
mod progression;

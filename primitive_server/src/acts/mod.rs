//! What players do, and what happens to them, as the server settles it.
//!
//! `logic` holds the rules and `net` holds the wire; these are the
//! handlers between the two -- the functions `net::connection` calls when
//! a message arrives and the tick loop calls when the world moves on.
//! Each takes the whole `Context`, because a gesture is rarely about one
//! rule: opening a chest is reach, a lid, a lock on the containers and a
//! message to everybody standing there.
//!
//! They were all one file, `lib.rs`, until it passed twenty thousand
//! lines. They still share one namespace on purpose: every module here
//! starts with `use crate::*`, and the crate root re-exports every module
//! with a glob, so `crate::open_chest` is where `net` has always called
//! it and a handler can call one in another module without a path. What
//! changed is only where a reader finds them:
//!
//! | module | what it settles |
//! |---|---|
//! | `vitals` | a body: blows and arrows, healing, the meters, going down and being helped up, respawning, nettles, bees, snakes, kicks and coils |
//! | `breaking` | what follows a block changing: support, quakes and drought, felling, drops, spilt water, the broadcasts and the cells a client is owed |
//! | `crafting` | whose hands and which fire make a recipe; the anvil and the potter's wheel |
//! | `hands` | the right click and all it becomes: drinking, eating, picking, filling, setting down, picking up, the harvest |
//! | `wearing` | putting clothes and tools on and off, and what a jug holds besides water |
//! | `creatures` | animals meeting the world: dung, tending, hunting, carcasses, butchering, rats |
//! | `chests` | containers -- chests, trays, racks -- and every gesture inside one |
//! | `burning` | wildfire, lightning, the pit kilns, the firepit |
//! | `fishing` | the line, and the traps that fish while nobody watches |
//! | `grinding` | the mortar: a handful in, a stroke of the pestle, the paste out; and a dye worked into a garment |
//! | `churning` | the churn: milk in, a stroke of the dasher, the butter lifted and the buttermilk dipped |
//! | `roasting` | the spit: a piece on, a quarter turn, the fire roasting the side down, the piece off |
//! | `sharpening` | the grindstone: water in the trough, an edge ground back a turn of the crank at a time |
//! | `corpses` | a death: the body, what it holds, and the bags shown on the way back |
//! | `trail` | the road a player walked and the marks and blazes on it |
//! | `sleep` | beds, the lean-to, sitting, doors, a structure's rest, and the night that passes |
//! | `calls` | a body's signals to the others: the whistle, and the crouch that is its opposite |
//!
//! A module's tests are beside it, a file each (`foo_tests.rs`); the
//! gesture tests share one harness, a world with a player standing in it,
//! which lives in `butchering_tests` under `creatures` because the
//! butchering tests were the first to need it.

pub(crate) mod breaking;
pub(crate) mod burning;
pub(crate) mod calls;
pub(crate) mod churning;
pub(crate) mod chests;
pub(crate) mod corpses;
pub(crate) mod crafting;
pub(crate) mod creatures;
pub(crate) mod fishing;
pub(crate) mod grinding;
pub(crate) mod hands;
pub(crate) mod roasting;
pub(crate) mod sharpening;
pub(crate) mod sleep;
pub(crate) mod trail;
pub(crate) mod vitals;
pub(crate) mod wearing;

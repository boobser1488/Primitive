//! The connection: every message, how it is framed and encrypted, and what
//! the server says and shows.
//!
//! | module     | what it settles |
//! |------------|-----------------|
//! | `protocol` | every message, and the version they are checked against |
//! | `net`      | length-prefixed framing over a stream |
//! | `secure`   | the connection's encryption |
//! | `notice`   | what the server tells a player, as a code the client words |
//! | `form`     | a window the server opens on a player's screen |
//! | `whistle`  | how far a whistle carries, how often one may be blown, and whose it is |

pub mod protocol;
pub mod net;
pub mod secure;
pub mod notice;
pub mod form;
pub mod whistle;

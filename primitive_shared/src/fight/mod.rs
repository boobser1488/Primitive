//! Blows and arrows: what a punch reaches, where a hit lands, the bow and the
//! shield.
//!
//! | module    | what it settles |
//! |-----------|-----------------|
//! | `combat`  | what a punch reaches, costs and is allowed to do |
//! | `hit`     | where on a body a blow or an arrow lands |
//! | `archery` | how an arrow flies: the arc, the drag, the wind, and what stops it |
//! | `arms`    | the bow and what it shoots, the shield, and the club |
//! | `throwing` | what a hand can throw, how fast it leaves, and what it lands for |

pub mod combat;
pub mod hit;
pub mod archery;
pub mod arms;
pub mod throwing;

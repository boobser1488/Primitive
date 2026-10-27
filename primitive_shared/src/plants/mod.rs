//! What grows: where a plant stands and what shape it is drawn in, the woods
//! a tree is made of, and the garden.
//!
//! | module       | what it settles |
//! |--------------|-----------------|
//! | `plant_spot` | where in its cell a plant stands, for the mesher and the aim |
//! | `plant_form` | what shape a plant is drawn in: a cross, a fern, a head, a clump, a vine |
//! | `garden`     | mown turf, a plant dug up with its root, a pot fed and overfed |
//! | `wood`       | which blocks are one tree's timber, and what stands in for what |
//! | `branch`     | where the wood of a piece of branch is |
//! | `palm`       | where a palm's trunk is |
//! | `opuntia`    | the prickly pear: grown, picked and planted |
//! | `fall`       | a felled tree coming down, as both sides draw it |
//! | `hollow`     | a lying log rotted out to a tube: its walls, its wood, how it lies |

pub mod plant_spot;
pub mod plant_form;
pub mod garden;
pub mod wood;
pub mod branch;
pub mod palm;
pub mod opuntia;
pub mod fall;
pub mod hollow;

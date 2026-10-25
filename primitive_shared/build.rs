// The one thing this crate builds before itself: the fingerprint a native
// Rust mod is checked against. The file that works it out is the engine's
// now (`engine/bad_engine_core/abi_stamp.rs`), shared by every crate that
// has a fingerprint, so the game's and the engine's are worked out one way;
// the variables keep the names this crate has always read.
include!("../engine/bad_engine_core/abi_stamp.rs");

fn main() {
    println!("cargo:rerun-if-changed=../engine/bad_engine_core/abi_stamp.rs");
    stamp_abi("PRIMITIVE");
}

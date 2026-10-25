// The fingerprint a native Rust mod is checked against -- worked out by the
// same file for all three crates and for the engine's crates. See
// `engine/bad_engine_core/abi_stamp.rs`.
include!("../engine/bad_engine_core/abi_stamp.rs");

fn main() {
    println!("cargo:rerun-if-changed=../engine/bad_engine_core/abi_stamp.rs");
    stamp_abi("PRIMITIVE");
}

// The one thing this crate builds before itself: the fingerprint a native
// mod's layout is checked against, worked out by the file every Bad Engine
// crate shares.
include!("../bad_engine_core/abi_stamp.rs");

fn main() {
    println!("cargo:rerun-if-changed=../bad_engine_core/abi_stamp.rs");
    stamp_abi("BAD_ENGINE");
}

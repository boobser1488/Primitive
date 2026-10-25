// The one thing this crate builds before itself: the fingerprint a native
// mod's layout is checked against. See `abi_stamp.rs` for what goes into it.
include!("abi_stamp.rs");

fn main() {
    println!("cargo:rerun-if-changed=abi_stamp.rs");
    stamp_abi("BAD_ENGINE");
}

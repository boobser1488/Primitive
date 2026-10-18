// The fingerprint a native Rust mod is checked against -- worked out by the
// same file for all three crates. See `primitive_shared/abi_stamp.rs`.
include!("../primitive_shared/abi_stamp.rs");

fn main() {
    println!("cargo:rerun-if-changed=../primitive_shared/abi_stamp.rs");
    stamp_abi();
}

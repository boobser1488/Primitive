//! **One number that changes whenever a layout can.** A native mod is
//! compiled against the very crates it is loaded into and handed `&mut` to
//! their structures, which is only sound if its idea of every layout is the
//! host's -- and Rust promises no layout across compilers, sources or
//! feature sets. So every crate carries a fingerprint (`bad_engine_build::stamp_abi`
//! beside this crate's `Cargo.toml` says what goes into it), and a loader
//! compares a mod's copy with its own before it calls anything.
//!
//! **Each crate hashes its own `src/` and nothing else**, so a game that
//! links an engine crate must fold that crate's number into its own
//! ([`fold`]). Without it a `Chunk` that moved from the game into the
//! engine would change shape under a mod while the game's number stood
//! still -- the one failure this whole check exists to refuse. The fold is
//! the game's to do, not the engine's: the stamp a loader reads, and how
//! many numbers are in it, is the game's frozen layout, and the engine
//! does not get to add a field to it.

/// This crate's own fingerprint, as compiled into whoever links it.
pub const FINGERPRINT: u64 = hex(env!("BAD_ENGINE_ABI_FINGERPRINT"));

/// The compiler that built this copy: `release commit-hash`.
pub const RUSTC: &str = env!("BAD_ENGINE_ABI_RUSTC");

/// Parses the build script's sixteen hex digits at compile time.
///
/// Anything that is not a lowercase hex digit counts as zero rather than
/// failing the build: the build script is the only writer, and it writes
/// `{:016x}`.
pub const fn hex(text: &str) -> u64 {
    let bytes = text.as_bytes();
    let mut value = 0u64;
    let mut i = 0;
    while i < bytes.len() {
        let digit = match bytes[i] {
            b'0'..=b'9' => bytes[i] - b'0',
            b'a'..=b'f' => bytes[i] - b'a' + 10,
            _ => 0,
        };
        value = value << 4 | digit as u64;
        i += 1;
    }
    value
}

/// `part` folded into `into`: the same FNV-1a step the build script hashes
/// sources with, over the eight bytes of `part`.
///
/// **Order matters, on purpose**: `fold(fold(a, b), c)` and
/// `fold(fold(a, c), b)` differ, so a game must fold its engine crates in
/// one fixed order -- and does, written once beside its own fingerprint.
/// Rejected: **XOR**, which needs no order and is the identity when a part
/// is zero, and cancels two parts that happen to be equal.
pub const fn fold(into: u64, part: u64) -> u64 {
    let bytes = part.to_le_bytes();
    let mut hash = into;
    let mut i = 0;
    while i < bytes.len() {
        hash ^= bytes[i] as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        i += 1;
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_build_script_wrote_a_fingerprint() {
        assert_ne!(FINGERPRINT, 0);
        assert_eq!(env!("BAD_ENGINE_ABI_FINGERPRINT").len(), 16);
        assert!(!RUSTC.trim().is_empty());
    }

    #[test]
    fn hex_reads_what_the_build_script_writes() {
        assert_eq!(hex("00000000000000ff"), 0xff);
        assert_eq!(hex(&format!("{:016x}", 0xdead_beef_0123_4567u64)), 0xdead_beef_0123_4567);
    }

    /// **A folded part always moves the number**, whichever part changed --
    /// the property that makes a change inside an engine crate refuse a mod
    /// built before it.
    #[test]
    fn folding_a_different_part_gives_a_different_fingerprint() {
        let game = 0x1234_5678_9abc_def0;
        assert_ne!(fold(game, FINGERPRINT), game);
        assert_ne!(fold(game, 1), fold(game, 2));
        assert_ne!(fold(game, 0), game, "a zero part must still count");
        assert_ne!(fold(fold(game, 1), 2), fold(fold(game, 2), 1), "the order is part of it");
    }
}

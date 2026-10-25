// The fingerprint a native Rust mod is checked against. Included by the
// build script of every crate that has one (`include!`) -- each engine
// crate, and each crate of a game built on them -- so they are all worked
// out one way. A game folds the fingerprint of every engine crate it links
// into its own (`bad_engine_core::fingerprint::fold`), because its own
// hash covers its own `src/` and nothing else: a `Chunk` that moved into
// the engine would otherwise change shape without the game's number
// noticing.
//
// **What it is for.** A Rust mod is not a C library
// talking through a frozen table: it is compiled against the game's own
// crates and handed `&mut` to the game's own structures. That only works
// if the mod's idea of every struct's layout is the host's, and Rust
// promises no layout across compilers, sources or feature sets. So each
// crate carries one number that changes whenever anything that can move a
// layout changes, and the loader compares the mod's copy of it with its
// own before it calls a single Rust function in the library.
//
// **What goes into it**, and why each:
//
// * the compiler's commit hash -- `rustc` reorders fields as it likes, and
//   the order is only stable for one compiler;
// * the target, the `panic` strategy and whether debug assertions are on --
//   the second because a mod that unwinds into a host built with
//   `panic = "abort"` unwinds through frames with no tables, and the third
//   because `#[cfg(debug_assertions)]` can add fields;
// * the target features -- `glam`'s aligned vectors change size with SSE;
// * the crate's enabled features -- the client's server has no `plugins`,
//   the standalone server has them, and the `Context` the two hand a mod is
//   not the same shape;
// * **every byte of the crate's `src/`** -- the game version alone is not
//   enough, because a field added on a branch moves everything after it and
//   leaves the version alone. A hash of the source is what "the same game"
//   actually means here.
//
// Rejected: **the opt level and LTO**. Neither moves a layout, and keeping
// them out is what lets a mod be built in a lighter profile than the fat-LTO
// release the game ships in without being refused for it.
//
// Rejected too: **hashing `Cargo.lock`**. A mod outside the workspace
// resolves its own dependencies and the lock the build script could find is
// the game's, not the mod's -- the check would pass while `glam` differed.
// A game's modding guide says to build a mod inside its workspace instead,
// which is the one arrangement under which the lock *is* shared.

fn fnv(hash: &mut u64, bytes: &[u8]) {
    for &b in bytes {
        *hash ^= u64::from(b);
        *hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
}

fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk(&path, out);
        } else {
            out.push(path);
        }
    }
}

fn rustc_commit() -> String {
    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_string());
    let text = std::process::Command::new(rustc)
        .arg("-vV")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default();
    let field = |name: &str| {
        text.lines()
            .find_map(|l| l.strip_prefix(name))
            .map(|v| v.trim().to_string())
            .unwrap_or_default()
    };
    // `commit-hash` is "unknown" on a compiler built without git; the
    // release string is then the best there is.
    format!("{} {}", field("release:"), field("commit-hash:"))
}

/// Works out the fingerprint and hands it to the crate as
/// `{prefix}_ABI_FINGERPRINT` (sixteen hex digits) and the compiler as
/// `{prefix}_ABI_RUSTC`.
///
/// **The prefix is the caller's**, so a game keeps the names its crates
/// have always read and the engine's crates read `BAD_ENGINE_ABI_*`. Two
/// crates of one build saying the same name would not collide -- a
/// `rustc-env` belongs to the crate whose script printed it -- but a reader
/// of the engine should not find the name of a game in it.
fn stamp_abi(prefix: &str) {
    let manifest = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default());
    let src = manifest.join("src");
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-changed=build.rs");

    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let rustc = rustc_commit();
    fnv(&mut hash, rustc.as_bytes());
    for var in ["TARGET", "CARGO_CFG_PANIC", "CARGO_CFG_TARGET_FEATURE", "CARGO_PKG_VERSION"] {
        fnv(&mut hash, var.as_bytes());
        fnv(&mut hash, std::env::var(var).unwrap_or_default().as_bytes());
    }
    fnv(&mut hash, if std::env::var_os("CARGO_CFG_DEBUG_ASSERTIONS").is_some() { b"debug" } else { b"nodebug" });

    // Not `default`: it is a name for a set, and the set is what moves a
    // layout. The standalone server is built with its defaults and a mod
    // asks for the same two features by name with `default-features =
    // false` -- the same crate, refused for the spelling had this counted.
    let mut features: Vec<String> = std::env::vars()
        .filter_map(|(k, _)| k.strip_prefix("CARGO_FEATURE_").map(str::to_string))
        .filter(|f| f != "DEFAULT")
        .collect();
    features.sort();
    for feature in &features {
        fnv(&mut hash, feature.as_bytes());
    }

    let mut files = Vec::new();
    walk(&src, &mut files);
    // Sorted, and named relative to the crate, so the same source in two
    // checkouts hashes the same.
    let mut named: Vec<(String, std::path::PathBuf)> = files
        .into_iter()
        .map(|p| (p.strip_prefix(&manifest).unwrap_or(&p).to_string_lossy().replace('\\', "/"), p))
        .collect();
    named.sort();
    for (name, path) in named {
        fnv(&mut hash, name.as_bytes());
        // Line endings normalised: a checkout with `autocrlf` is the same
        // source as one without, and refusing a mod over it would be a
        // refusal nobody could explain.
        let bytes = std::fs::read(&path).unwrap_or_default();
        let text: Vec<u8> = bytes.into_iter().filter(|&b| b != b'\r').collect();
        fnv(&mut hash, &text);
    }

    println!("cargo:rustc-env={prefix}_ABI_FINGERPRINT={hash:016x}");
    println!("cargo:rustc-env={prefix}_ABI_RUSTC={rustc}");
}

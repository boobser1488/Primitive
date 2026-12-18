//! **Nothing under `engine/` names the game.**
//!
//! Bad Engine is the half of this repository that knows nothing about the
//! stone age, and the only way that stays true while code moves into it a
//! file at a time is a check that fails the build the first time a moved
//! file still says `use primitive_shared::...`, still matches on a
//! `BLOCK_STONE`, or a crate under `engine/` still lists a `primitive_*`
//! crate among its dependencies. Each of those compiles -- the workspace
//! has every crate in it -- and each of them is the engine depending on
//! the game, which is the one direction the plan's graph forbids. Found at
//! step 11, when the engine leaves for its own repository, it would be a
//! hundred of them at once.
//!
//! What it looks for, and why each:
//!
//! - **`primitive`, any case.** A crate path (`primitive_shared`), an
//!   environment switch (`PRIMITIVE_OPT_*` -- the engine takes its prefix
//!   from the game, plan section 2m) or the game's name in a doc comment.
//!   wgpu's own `PrimitiveState`, `PrimitiveTopology` and the `primitive:`
//!   field of a pipeline descriptor are let through by name, because the
//!   renderer cannot be written without them; the English word ("a
//!   primitive") is not, and should be said another way.
//! - **`BLOCK_` and a capital letter.** The game's 558 block constants.
//!   The engine learns about blocks from a table the game fills
//!   (`BlockTable`, plan section 2a), never by naming one.
//! - **A `primitive_*` dependency in any `Cargo.toml`**, read as TOML
//!   rather than as text, so that `stone = { package = "primitive_shared" }`
//!   is caught for what it is and not only because the word appears.
//!
//! `engine/LICENSE` is the one file not read: its copyright line names the
//! authors -- "the Primitive authors" -- which is a fact about who wrote
//! the engine, not a dependency of it.

use std::path::{Path, PathBuf};

fn engine_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../engine")
}

/// wgpu's names that contain the word and are not about the game.
const WGPU_NAMES: [&str; 2] = ["primitivestate", "primitivetopology"];

/// Every place `text` names the game, as `(line, what)`.
fn names_the_game(text: &str) -> Vec<(usize, String)> {
    let mut found = Vec::new();
    for (number, line) in text.lines().enumerate() {
        let lower = line.to_ascii_lowercase();
        let mut from = 0;
        while let Some(at) = lower[from..].find("primitive") {
            let start = from + at;
            let rest = &lower[start..];
            let after = &rest["primitive".len()..];
            let wgpu = WGPU_NAMES.iter().any(|name| rest.starts_with(name))
                // `primitive: wgpu::PrimitiveState { .. }` -- one colon,
                // a field; two would be a path, `primitive::...`.
                || (after.starts_with(':') && !after.starts_with("::"));
            if !wgpu {
                found.push((number + 1, line.trim().to_string()));
                break;
            }
            from = start + "primitive".len();
        }
        let bytes = line.as_bytes();
        let mut from = 0;
        while let Some(at) = line[from..].find("BLOCK_") {
            let next = from + at + "BLOCK_".len();
            if bytes.get(next).is_some_and(u8::is_ascii_uppercase) {
                found.push((number + 1, line.trim().to_string()));
                break;
            }
            from = next;
        }
    }
    found
}

/// Every dependency of a manifest whose crate is one of the game's.
fn game_dependencies(manifest: &str) -> Vec<String> {
    let value: toml::Value = toml::from_str(manifest).expect("a Cargo.toml under engine/ that parses");
    let mut tables: Vec<&toml::Table> = Vec::new();
    let Some(root) = value.as_table() else {
        return Vec::new();
    };
    for key in ["dependencies", "dev-dependencies", "build-dependencies"] {
        if let Some(table) = root.get(key).and_then(toml::Value::as_table) {
            tables.push(table);
        }
    }
    // `[target.'cfg(...)'.dependencies]`, which is where a platform crate
    // would hide one.
    if let Some(targets) = root.get("target").and_then(toml::Value::as_table) {
        for target in targets.values().filter_map(toml::Value::as_table) {
            for key in ["dependencies", "dev-dependencies", "build-dependencies"] {
                if let Some(table) = target.get(key).and_then(toml::Value::as_table) {
                    tables.push(table);
                }
            }
        }
    }
    let mut found = Vec::new();
    for table in tables {
        for (name, spec) in table {
            let package = spec.get("package").and_then(toml::Value::as_str).unwrap_or(name);
            if package.starts_with("primitive") {
                found.push(format!("{name} (the crate {package})"));
            }
        }
    }
    found
}

fn files_under(dir: &Path, into: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("a readable directory under engine/") {
        let path = entry.expect("a directory entry").path();
        if path.is_dir() {
            // A build's output is not the engine's source.
            if path.file_name().is_some_and(|name| name == "target") {
                continue;
            }
            files_under(&path, into);
        } else {
            into.push(path);
        }
    }
}

#[test]
fn nothing_under_the_engine_names_the_game() {
    let root = engine_dir();
    // Not `if exists`: a test that passed because the folder was missing
    // would pass for ever after somebody renamed it.
    assert!(root.join("README.md").is_file(), "{} has no README.md -- is the engine still there?", root.display());
    let mut files = Vec::new();
    files_under(&root, &mut files);
    let mut faults = Vec::new();
    for path in &files {
        let shown = path.strip_prefix(&root).unwrap_or(path).display().to_string().replace('\\', "/");
        if shown == "LICENSE" {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(path) else {
            // A picture or another binary. The engine ships with no art
            // (plan section 0), so one being here at all is worth a look,
            // but it cannot import a crate.
            continue;
        };
        for (line, what) in names_the_game(&text) {
            faults.push(format!("engine/{shown}:{line}: {what}"));
        }
        if path.file_name().is_some_and(|name| name == "Cargo.toml") {
            for dependency in game_dependencies(&text) {
                faults.push(format!("engine/{shown}: depends on {dependency}"));
            }
        }
    }
    assert!(
        faults.is_empty(),
        "the engine reaches into the game in {} place(s):\n{}",
        faults.len(),
        faults.join("\n")
    );
}

/// The scanner is held to the things it is for, so that the test above
/// passing on an empty folder today says something: a check that could
/// not have failed is not a gate.
#[test]
fn the_boundary_check_catches_a_crate_path_a_block_a_switch_and_a_dependency() {
    assert_eq!(names_the_game("use primitive_shared::types::Chunk;").len(), 1);
    assert_eq!(names_the_game("if id == BLOCK_STONE { }").len(), 1);
    assert_eq!(names_the_game("std::env::var(\"PRIMITIVE_OPT_LOD\")").len(), 1);
    assert_eq!(names_the_game("//! The renderer of Primitive.").len(), 1);
    // ...and not wgpu's own names, nor a constant that merely ends in it.
    assert!(names_the_game("primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleList, ..Default::default() },").is_empty());
    assert!(names_the_game("const MAX_BLOCK_: u32 = 1; let b = SUB_BLOCK_size;").is_empty());

    let manifest = r#"
        [package]
        name = "bad_engine_core"
        [dependencies]
        glam = "0.25"
        stone = { package = "primitive_shared", path = "../../primitive_shared" }
        [target.'cfg(target_os = "android")'.dependencies]
        primitive_client = { path = "../../primitive_client" }
    "#;
    assert_eq!(game_dependencies(manifest).len(), 2, "{:?}", game_dependencies(manifest));
}

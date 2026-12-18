//! Blockbench projects: read, and written.
//!
//! ## Why the game reads them now
//!
//! This module began as an exporter -- the animals written out so somebody
//! could open them. The models live in `assets/models` as `.bbmodel` files
//! now (see `logic::models`), so the format is the source rather than a
//! copy, and the same code has to go both ways: the file the game ships
//! is the file Blockbench saves, and `--export-models` writes what the
//! game has loaded.
//!
//! ## Why a JSON reader of its own
//!
//! The workspace has no JSON crate -- `serde` is there for the wire and
//! `toml` for the config -- and a `.bbmodel` is read a couple of dozen
//! times at start-up. Two hundred lines of recursive descent against a
//! dependency compiled into every build for that: the grammar has not
//! changed since 2006, and an error here can name the line in the file
//! a person just saved, which is the one thing a player editing a model
//! needs from it.
//!
//! Rejected: `serde_json` with derived structs. It would also silently
//! drop every field the structs did not name, and Blockbench writes
//! dozens -- the reader here keeps the whole tree and each caller takes
//! what it understands.
//!
//! ## What is read
//!
//! Only what decides geometry: `resolution`, each cube's `name`, `from`,
//! `to`, `origin`, `rotation` and its six faces' `uv` and `texture`, the
//! `outliner`'s groups (a name and an `origin` -- or, from Blockbench 5,
//! the same two in the `groups` list -- and which cubes are
//! inside), each texture's `name`, and each locator's (or null object's)
//! `name` and `position` -- a point in a bone, which is how the player's
//! fist and its spreading joints are said. What those *mean* for an
//! animal, a stool or a player is `logic::models`' and `logic::player_file`'s
//! business, not this file's: this reader is the one every model goes
//! through.

use std::path::{Path, PathBuf};

use primitive_shared::animals::Species;

pub use bad_engine_render::bbmodel::*;

/// Writes every animal, the player, the stallion, the tack and the skeletons
/// as Blockbench projects into
/// `dir`, for `--export-models`.
///
/// **Self-contained**, unlike the files in `assets/models`: the sheet is
/// carried inside as base64, so a file handed to somebody on its own opens
/// with its textures on. The shipped files point at the sheet instead, so
/// that painting in Blockbench paints the picture the game loads.
pub fn write_models(dir: &Path) -> anyhow::Result<Vec<PathBuf>> {
    std::fs::create_dir_all(dir)?;
    let mut written = Vec::new();
    for &species in Species::ALL {
        let path = dir.join(format!("{}.bbmodel", species.name()));
        let sheet = crate::logic::obj_export::sheet_of(species);
        let source = format!("data:image/png;base64,{}", read_sheet(sheet)?);
        let json = crate::logic::models::animal_project(species, crate::logic::animal_model::parts(species), Some(source));
        std::fs::write(&path, json.pretty())?;
        written.push(path);
    }
    // ...and the player, as the game has loaded it: the file that starts a
    // new figure, written by the same hand as the shipped one.
    let path = dir.join(crate::logic::player_file::FILE);
    std::fs::write(&path, crate::logic::models::player().project().pretty())?;
    written.push(path);
    // ...and what the game draws of an animal besides the animal: the herd
    // stallion, a horse's tack and every skeleton, as loaded.
    let horse = crate::logic::animal_model::parts(Species::Horse);
    let source = format!("data:image/png;base64,{}", read_sheet(crate::logic::obj_export::sheet_of(Species::Horse))?);
    let path = dir.join("horse_stallion.bbmodel");
    std::fs::write(&path, crate::logic::models::stallion_project(crate::logic::models::stallion(), Some(source)).pretty())?;
    written.push(path);
    let path = dir.join("horse_tack.bbmodel");
    std::fs::write(&path, crate::logic::models::tack_project(crate::logic::models::tack(), horse).pretty())?;
    written.push(path);
    std::fs::create_dir_all(dir.join("skeletons"))?;
    for &species in Species::ALL {
        let path = dir.join("skeletons").join(format!("{}.bbmodel", species.name()));
        let source = format!("data:image/png;base64,{}", read_sheet(crate::logic::obj_export::sheet_of(species))?);
        let bones = crate::logic::models::skeleton(species);
        std::fs::write(&path, crate::logic::models::skeleton_project(species, bones, Some(source)).pretty())?;
        written.push(path);
    }
    Ok(written)
}

/// The sheet, as base64, so the project carries its own texture.
fn read_sheet(file: &str) -> anyhow::Result<String> {
    let on_disk = Path::new("assets/textures").join(file);
    let bytes = if on_disk.exists() {
        std::fs::read(&on_disk)?
    } else if let Some(bytes) = crate::embedded::texture(file) {
        bytes.to_vec()
    } else {
        anyhow::bail!("no picture called {file}");
    };
    Ok(base64(&bytes))
}

/// Base64, written out rather than pulled in.
///
/// Twenty lines against a dependency that would be compiled into every
/// build of the game for the sake of a developer command that writes
/// four files. The encoding is fixed and has not changed since 1987.
fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] =
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            chunk.get(1).copied().unwrap_or(0),
            chunk.get(2).copied().unwrap_or(0),
        ];
        let triple = (b[0] as u32) << 16 | (b[1] as u32) << 8 | b[2] as u32;
        for i in 0..4 {
            // The tail is padded with '=' rather than with the zeroes
            // the bytes above were padded with: a decoder has to be able
            // to tell one trailing zero byte from none.
            if i <= chunk.len() {
                out.push(ALPHABET[(triple >> (18 - i * 6) & 0x3F) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_the_encoding_everything_else_uses() {
        // The three cases: a whole triple, one byte over, two over.
        assert_eq!(base64(b"Man"), "TWFu");
        assert_eq!(base64(b"Ma"), "TWE=");
        assert_eq!(base64(b"M"), "TQ==");
        assert_eq!(base64(b""), "");
        // A PNG's first eight bytes, which is what actually goes through
        // here.
        assert_eq!(base64(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]), "iVBORw0KGgo=");
    }

    #[test]
    fn every_animal_is_a_project_that_names_its_boxes_and_carries_its_sheet() {
        let dir = std::env::temp_dir().join("primitive-bbmodel-test");
        let _ = std::fs::remove_dir_all(&dir);
        let written = write_models(&dir).expect("exported");
        // Every animal, the player after them, which reads back as the
        // figure the game draws, then the stallion, the tack and a skeleton
        // a species.
        assert_eq!(written.len(), 2 * Species::ALL.len() + 3);
        let player = std::fs::read_to_string(&written[Species::ALL.len()]).expect("readable");
        let player = crate::logic::player_file::PlayerModel::parse(&player).expect("the player reads back");
        assert_eq!(format!("{player:?}"), format!("{:?}", crate::logic::models::player()));

        for (&species, path) in Species::ALL.iter().zip(&written) {
            let text = std::fs::read_to_string(path).expect("readable");
            let doc = Document::parse(&text).expect("the export reads back");
            let parts = crate::logic::animal_model::parts(species);
            let names: Vec<&str> = doc.elements.iter().map(|e| e.name.as_str()).collect();
            let expected: Vec<&str> = parts.iter().map(|p| p.name).collect();
            assert_eq!(names, expected, "{} is not named box for box", species.name());
            // Self-contained: the sheet rides along.
            assert!(
                text.contains("data:image/png;base64,iVBORw0KGgo"),
                "{} does not carry its texture",
                species.name()
            );
            assert!(
                doc.elements.iter().all(|e| e.faces.iter().all(|f| matches!(f, Some(Face { texture: Some(0), .. })))),
                "{} has faces with no picture",
                species.name()
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

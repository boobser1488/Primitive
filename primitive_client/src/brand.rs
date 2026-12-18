//! What the game calls itself, in the one place it is decided.
//!
//! **Two builds of one game.** The normal one is Primitive. The other --
//! `--features unbranded`, packaged by `package.ps1 -Unbranded` and
//! `package-android.sh --unbranded` -- is the same game handed out with no
//! title and no authors on it: "Voxel Game" wherever the player would read
//! "Primitive", and no credits screen at all. The owner asked for it in
//! those words, so the substitute is a plain description rather than a
//! second brand.
//!
//! Everything a player reads that names the game goes through here: the
//! window title, the main menu's title, the F3 title line, the crash
//! banner, an exported model's header, and (through the server's
//! `DEFAULT_SERVER_NAME`, which the same feature switches) an unnamed
//! server. A literal "Primitive" anywhere else in a string the player sees
//! is a leak in the unbranded build; `tests` below walks every line of
//! interface text and every tip to say there is none.
//!
//! What deliberately still says primitive, because no player reads it:
//! the crate and library names (`libprimitive.so` is what Android's
//! loader is told to find), the `PRIMITIVE_*` environment switches, the
//! Java class `com.primitive.game.PrimitiveActivity`, the logcat tag, the
//! font sheet's file name and the handshake's prologue. Renaming those
//! would be a second codebase, not a second build.
//!
//! Rejected: a runtime setting. A name read from a file is a name anyone
//! can put back, and the point of this build is a binary with only one
//! name in it -- `cfg!` makes the other arm dead code the optimiser drops.

/// True in the build with no name on it.
pub const UNBRANDED: bool = cfg!(feature = "unbranded");

/// The game's name as a sentence says it: the window, the crash banner.
pub const NAME: &str = if UNBRANDED { "Voxel Game" } else { "Primitive" };

/// What follows the name wherever someone outside the game reads it: the
/// window title, the site, the itch page, the repository.
///
/// **Why a subtitle at all.** "Primitive" is an ordinary English word, and
/// a stone-age survival game of that very name is announced on Steam
/// (Games Box S.A.), so a search for it finds everything but this game. The
/// owner chose plain words, 2026-10-30: "Stone to Iron" says what the game
/// is, and "primitive stone to iron" finds nothing else. Rejected: renaming
/// the game outright -- the crates, the Android package (a new package is a
/// new app, and the old one's worlds go with its uninstall), the
/// repository, the itch page and every shared link would all move.
///
/// Not in `NAME`: a crash banner reads "Primitive has stopped", and a
/// server is called Primitive, and neither is a place anyone searches from.
pub const SUBTITLE: &str = if UNBRANDED { "" } else { "Stone to Iron" };

/// The name with its subtitle, for the window's title bar.
pub fn full_name() -> String {
    if SUBTITLE.is_empty() {
        NAME.to_string()
    } else {
        format!("{NAME}: {SUBTITLE}")
    }
}

/// The game's name as the main menu letters it, in capitals.
pub const TITLE: &str = if UNBRANDED { "VOXEL GAME" } else { "PRIMITIVE" };

/// Whether the main menu has a CREDITS button and the screen behind it.
/// The credits *are* the authors' names, so the unbranded build has none.
pub const CREDITS: bool = !UNBRANDED;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::lang::{Language, COUNTED, STRINGS};

    fn names_the_game(text: &str) -> bool {
        text.to_lowercase().contains("primitive")
    }

    /// **The one test the unbranded build exists to pass**, and it runs in
    /// both: interface text is the same in either build, so a row that
    /// names the game would be a leak the moment it was written, whichever
    /// build the person writing it happened to be running.
    #[test]
    fn no_line_of_interface_text_and_no_tip_names_the_game() {
        for line in STRINGS {
            for text in [line.en, line.simple, line.ru, line.pl] {
                assert!(!names_the_game(text), "{:?} says {text:?}", line.msg);
            }
        }
        for counted in COUNTED {
            for text in counted.ru.iter().chain(counted.pl.iter()) {
                assert!(!names_the_game(text), "{:?} says {text:?}", counted.msg);
            }
        }
        for tip in crate::ui::tips::TIPS {
            for language in Language::ALL {
                let text = tip.text(*language);
                assert!(!names_the_game(text), "a tip says {text:?}");
            }
        }
        for language in Language::ALL {
            assert!(!names_the_game(language.name()));
        }
    }

    /// The menu letters the title in the font's own glyphs; a letter the
    /// font has not got is a box where the name should be.
    #[test]
    fn the_title_can_be_drawn_in_the_font() {
        for title in ["PRIMITIVE", "VOXEL GAME", TITLE, NAME] {
            for c in title.chars() {
                assert!(crate::engine::texture::GLYPHS.contains(c), "{title:?} needs a glyph for {c:?}");
            }
        }
    }

    /// The client's name and the in-process server's default name are one
    /// word, because the feature that switches them is one feature.
    #[test]
    fn the_server_is_called_what_the_game_is_called() {
        assert_eq!(primitive_server::settings::DEFAULT_SERVER_NAME, NAME);
        assert_eq!(primitive_server::settings::ServerSettings::default().server_name, NAME);
    }

    #[cfg(not(feature = "unbranded"))]
    #[test]
    fn the_normal_build_is_still_primitive_with_its_credits() {
        assert_eq!(NAME, "Primitive");
        assert_eq!(TITLE, "PRIMITIVE");
        assert!(!crate::ui::menu::CREDITS.is_empty(), "the credits name nobody");
    }

    /// The title bar is where the subtitle earns its place (see `SUBTITLE`);
    /// the bare name stays the crash report's and the server's.
    #[cfg(not(feature = "unbranded"))]
    #[test]
    fn the_window_says_stone_to_iron_and_the_name_itself_stays_primitive() {
        assert_eq!(crate::window_title(), "Primitive: Stone to Iron");
        assert!(crate::window_title_with_version().starts_with("Primitive: Stone to Iron "));
        assert_eq!(NAME, "Primitive");
    }

    #[cfg(feature = "unbranded")]
    #[test]
    fn the_unbranded_build_says_voxel_game_and_names_nobody() {
        assert_eq!(NAME, "Voxel Game");
        assert_eq!(TITLE, "VOXEL GAME");
        assert!(crate::ui::menu::CREDITS.is_empty(), "a name left in the table is a name in the binary");
        assert!(!crate::ui::preview::Shot::ALL.contains(&crate::ui::preview::Shot::Credits));
        assert!(!names_the_game(NAME) && !names_the_game(TITLE));
        assert!(!names_the_game(&crate::window_title()));
        assert!(!names_the_game(&crate::window_title_with_version()));
        // The first line only: the rest is where the log was written,
        // which is a path on whoever's machine runs the test.
        let banner = crate::crash::banner("x");
        assert_eq!(banner.lines().next(), Some("Voxel Game has stopped."));
    }
}

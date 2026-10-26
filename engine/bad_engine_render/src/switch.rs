//! **Switches in the environment, under the name of the game that set
//! them.**
//!
//! The engine is driven unattended through environment variables -- where
//! to stand the camera, when to take a picture, which half of a frame-cost
//! comparison this run is -- because a phone cannot be driven by hand and a
//! menu a device cannot reach is a measurement nobody can repeat. A game
//! already has a vocabulary of those variables under its own name, written
//! into scripts, env files on devices and a year of notes, and renaming
//! them to suit the engine would break every one of them.
//!
//! So the engine never spells a prefix. An [`Env`] carries the game's
//! (`Env::with_prefix`), and a switch is asked for by the rest of its name:
//! `env.var("SHOT")` reads the game's `<PREFIX>SHOT` first and the engine's
//! own [`DEFAULT_PREFIX`] (`BAD_SHOT`) after it, so a game's old names keep
//! working and a script written for the engine works under any game.
//!
//! ## Why a value handed in, and not a prefix set once for the process
//!
//! Rejected: `set_prefix` at startup, read from a static by every switch.
//! Every switch is read once and remembered (`OnceLock`), so a switch read
//! *before* the game got round to naming itself -- by a test, by a tool,
//! by an earlier line of startup -- would remember the wrong variable for
//! the rest of the run, and nothing would say so: the run would simply
//! not be the run that was asked for. A prefix carried in the value that
//! does the reading cannot be early or late.
//!
//! ## How a value reads
//!
//! Anything but `0`, `false`, `off`, `no` and the empty string is on, so
//! `=1`, `=yes` and a bare `=` that an env file wrote as an empty value all
//! read the way they look. A number that does not parse is *said* and
//! ignored -- not a panic, which would kill a phone at startup over a
//! typo in a file, and not silently a default, which would measure the
//! wrong thing with nothing in the log to say so.

/// The engine's own prefix, read after the game's.
pub const DEFAULT_PREFIX: &str = "BAD_";

/// Where a game's switches live in the environment. See the module.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Env {
    prefix: &'static str,
}

impl Default for Env {
    fn default() -> Self {
        Self::BAD
    }
}

impl Env {
    /// The engine's own names only: `BAD_SHOT`, `BAD_OPT_...`.
    pub const BAD: Env = Env { prefix: DEFAULT_PREFIX };

    /// A game's names, `prefix` and then the rest -- `"MYGAME_"` reads
    /// `MYGAME_SHOT` -- with the engine's own read after them.
    pub const fn with_prefix(prefix: &'static str) -> Env {
        Env { prefix }
    }

    /// The game's spelling of `name`, for a message that has to tell a
    /// person which variable to fix.
    pub fn name(self, name: &str) -> String {
        format!("{}{name}", self.prefix)
    }

    /// The variable's value: the game's spelling first, the engine's after.
    pub fn var(self, name: &str) -> Option<String> {
        std::env::var(self.name(name)).ok().or_else(|| {
            if self.prefix == DEFAULT_PREFIX {
                None
            } else {
                std::env::var(format!("{DEFAULT_PREFIX}{name}")).ok()
            }
        })
    }

    /// Whether a switch is on, given what it is when nobody sets it.
    ///
    /// **The default is a parameter because a switch that wins becomes the
    /// game.** A setting measured on a device, found free and made the
    /// default still has to be reachable switched *off*, or the next device
    /// cannot take the comparison again.
    pub fn flag_or(self, name: &str, default: bool) -> bool {
        match self.var(name) {
            Some(value) => is_on(&value),
            None => default,
        }
    }

    /// A switch with three answers: on, off, and "nobody said".
    ///
    /// `flag_or` cannot express the third, because it takes the default
    /// *for* the caller, and an unset variable and a variable set to the
    /// default are then the same thing. Here they are not: one means a
    /// settings file decides and the other means it does not.
    pub fn tristate(self, name: &str) -> Option<bool> {
        self.var(name).map(|value| is_on(&value))
    }

    /// A number, or `None` where the variable is absent or is not one --
    /// in which case a line in the log says so (`tag` is that line's
    /// opening word, `opt` or `eye`, so it is found among the others).
    pub fn number<T: std::str::FromStr>(self, tag: &str, name: &str) -> Option<T> {
        let raw = self.var(name)?;
        match raw.trim().parse() {
            Ok(value) => Some(value),
            Err(_) => {
                println!("[{tag}] {}={raw:?} is not a number, ignored", self.name(name));
                None
            }
        }
    }
}

/// The one reading of "on" every switch shares.
fn is_on(value: &str) -> bool {
    !matches!(value.trim().to_ascii_lowercase().as_str(), "" | "0" | "false" | "off" | "no")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **A game's old name and the engine's own both reach a switch**,
    /// and the game's wins where both are set -- the property that lets a
    /// game keep a year of scripts and env files while the engine has a
    /// name of its own. Each test owns its variable names, so the tests
    /// running beside it cannot see them.
    #[test]
    fn a_switch_answers_to_the_games_name_first_and_the_engines_after() {
        let game = Env::with_prefix("SWITCH_TEST_GAME_");
        std::env::remove_var("SWITCH_TEST_GAME_UNSET");
        assert_eq!(game.var("UNSET"), None);

        std::env::set_var("BAD_SWITCH_TEST_ENGINE", "7");
        assert_eq!(game.number::<u32>("opt", "SWITCH_TEST_ENGINE"), Some(7), "the engine's name was not read");

        std::env::set_var("SWITCH_TEST_GAME_OWN", "1");
        assert!(game.flag_or("OWN", false), "the game's own name was not read");

        std::env::set_var("SWITCH_TEST_GAME_BOTH", "off");
        std::env::set_var("BAD_BOTH", "on");
        assert!(!game.flag_or("BOTH", true), "the engine's name beat the game's");
        std::env::remove_var("BAD_BOTH");
    }

    /// The readings a person writes into an env file by hand, and the
    /// three answers of a tristate.
    #[test]
    fn on_off_and_nobody_said_read_the_way_they_look() {
        for value in ["1", "yes", "on", "true", " 2 "] {
            assert!(is_on(value), "{value:?} read as off");
        }
        for value in ["", "0", "false", "OFF", " no "] {
            assert!(!is_on(value), "{value:?} read as on");
        }
        let env = Env::with_prefix("SWITCH_TEST_TRI_");
        std::env::remove_var("SWITCH_TEST_TRI_UNSET");
        assert_eq!(env.tristate("UNSET"), None);
        std::env::set_var("SWITCH_TEST_TRI_SET", "0");
        assert_eq!(env.tristate("SET"), Some(false));
        std::env::set_var("SWITCH_TEST_TRI_NUMBER", "seven");
        assert_eq!(env.number::<f32>("opt", "NUMBER"), None, "a word was taken for a number");
    }
}

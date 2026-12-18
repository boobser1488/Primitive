//! Singleplayer worlds: what exists on disk, and how to make and remove
//! one.
//!
//! A world is a directory under `saves/` containing a `world.toml` with
//! its name and seed, alongside whatever the server writes there (the
//! block-edit overlay). The seed lives with the world rather than in the
//! client's settings because it *is* the world: change it and the same
//! saved edits land on completely different terrain.
//!
//! ## Why a metadata file and not just the folder name
//!
//! The folder name has to be safe for a filesystem; the world's name
//! should not have to be. Keeping them apart means a world can be called
//! `My World #2` and live in `my-world-2`, and renaming one later doesn't
//! have to move the other.
//!
//! ## Deleting
//!
//! `delete` removes a directory tree, so it refuses to touch anything
//! that isn't a direct child of the saves root *and* doesn't contain a
//! `world.toml`. A path traversal or a stale entry should fail loudly
//! rather than recursively deleting whatever it happens to point at. The
//! UI asks for confirmation on top of that.
//!
//! ## Copying
//!
//! `copy` is the answer to "I am about to dig under my own house". It is
//! a plain file-by-file duplicate of the directory with a new name and a
//! new folder, and it is **not** a link, a snapshot or a diff: a save is
//! a handful of files a few megabytes at most, and anything cleverer
//! would be a second on-disk format to keep working. The copy keeps the
//! seed, the preset, the zone and the scale -- it has to, or it would be
//! a different world wearing the same name -- and it keeps the clock, so
//! the backup opens on the day it was taken rather than at dawn of day
//! one.
//!
//! ## What the list says about a world
//!
//! The row a player reads is four facts, and three of them are not in
//! `world.toml`: how far the world's own calendar has got, which season
//! that is, and how much disk it takes. The first two come from
//! `clock.txt`, which the *server* writes beside the save (see
//! `primitive_server`'s `save_time_of_day`); the third is a walk of the
//! directory. Both are read at `load` and refreshed by `refresh_facts`
//! rather than measured while the screen is being drawn -- a `build`
//! that touches the filesystem is a frame that stutters when a disk is
//! busy, and this one runs sixty times a second.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use primitive_shared::meadow::Density;
use primitive_shared::season::{self, Season};
use primitive_shared::upheaval::Frequency;
use primitive_shared::worldgen::{PlanetSize, Preset, Scale, Zone};

use crate::ui::journal::Pages;
use crate::ui::lang::{Language, Msg};

/// What `world.toml` holds.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
struct WorldMeta {
    name: String,
    /// Absent for a world carried over from before worlds recorded one.
    ///
    /// An `Option` rather than a sentinel because 0 is a perfectly good
    /// seed: someone who types it into the new-world form means it, and
    /// treating it as "unknown" would quietly generate a different
    /// world than the one they asked for.
    #[serde(skip_serializing_if = "Option::is_none")]
    seed: Option<u32>,
    /// Which generator built it. See `worldgen::Preset`.
    ///
    /// Not an `Option`, unlike the seed: a world written before presets
    /// existed was made by the only generator there was, and `Normal` is
    /// exactly that answer. The seed cannot say the same, because the
    /// seed it was made with is genuinely unknown.
    #[serde(default)]
    preset: Preset,
    /// Where on the planet it was laid. See `worldgen::Zone`.
    ///
    /// Not an `Option`, for the preset's reason: a world written before
    /// zones existed woke its player at forty-five degrees, and `Temperate`
    /// is that answer. Its explored chunks keep the banded climate they
    /// were generated in; the country beyond them is the real-scale
    /// temperate zone, and where the two meet a far edge of the old world
    /// can show a seam -- a savanna chunk against a meadow -- which is the
    /// price of a planet that is not twenty kilometres round.
    #[serde(default)]
    zone: Zone,
    /// Which scale its country is drawn at. See `worldgen::Scale`.
    ///
    /// **Absent means regional**, and that is not `Scale::default()`: every
    /// world written before the field existed was drawn at the regional
    /// scale, and its edits -- the only thing a save keeps -- stand on that
    /// ground. Reading it as the Earth's would regenerate every chunk under
    /// the player's buildings. A new world writes `earth` (`create_in`).
    #[serde(default = "Scale::unrecorded")]
    scale: Scale,
    /// How big its planet is, for a world at `Scale::Planet`. See
    /// `worldgen::PlanetSize`. Absent is the Earth's, which every world that
    /// never wrote one -- a plane -- ignores, and which is the default size
    /// of a new planet.
    planet: PlanetSize,
    /// How often the ground moves on its own (`upheaval::Frequency`).
    /// Absent is `rare`, the owner's default -- and, unlike the four above,
    /// a thing that may change under a world with edits in it.
    #[serde(default)]
    ground_events: Frequency,
    /// How thick its meadow grows (`primitive_shared::meadow::Density`),
    /// chosen on the new-world form and never changed after: it is what the
    /// country looks like. **Absent is thick**, which is what a desktop drew
    /// every world in before the choice moved here from the graphics.
    #[serde(default)]
    grass: Density,
    /// Whether the chat's commands work here -- `/time`, `/give`, `/tp`,
    /// `/fly`: everything an operator may do. See `World::commands`.
    ///
    /// **Absent is on**, through `Default` below, and that is the opposite
    /// of what a new world gets. Every world written before the switch
    /// existed had its commands, and a player who used `/time` in it
    /// yesterday would otherwise find it refused today with nothing on
    /// the screen to say why. A new world writes `false` (`create_at`).
    commands: bool,
    /// Which pages of the book it keeps (`journal::Pages`). **Absent is
    /// both**, which is what every world had before the switches.
    #[serde(default)]
    pages: Pages,
    /// Where it was landed from orbit, degrees north and east, or nothing
    /// for the zone's own landing. Written once, before the world is first
    /// played (`set_landing`), because it is where the world is cut from the
    /// planet (`WorldGen::landed_at`).
    #[serde(default)]
    landing: Option<(f64, f64)>,
    /// Unix seconds, for sorting most-recent-first.
    last_played: u64,
}

impl Default for WorldMeta {
    fn default() -> Self {
        Self {
            name: "World".to_string(),
            seed: None,
            preset: Preset::Normal,
            zone: Zone::Temperate,
            scale: Scale::unrecorded(),
            planet: PlanetSize::default(),
            ground_events: Frequency::default(),
            grass: Density::default(),
            commands: true,
            pages: Pages::default(),
            landing: None,
            last_played: 0,
        }
    }
}

/// **`Eq` went when the clock arrived**, and nothing missed it: the
/// world's age is a `f32`, and a float has no total equality. Two worlds
/// are told apart by their directory everywhere it matters.
#[derive(Debug, Clone, PartialEq)]
pub struct World {
    pub name: String,
    /// `None` for a world from before seeds were recorded; the caller
    /// supplies its configured default in that case.
    pub seed: Option<u32>,
    /// Which generator built it: the other half of what makes a world a
    /// world. See `worldgen::Preset`.
    pub preset: Preset,
    /// Where on the planet it was laid: the third thing, beside the seed
    /// and the preset, that its saved edits were written against.
    pub zone: Zone,
    /// Which scale its country is drawn at: the fourth. See `worldgen::Scale`.
    pub scale: Scale,
    /// How big its planet is, read only at `Scale::Planet`: the fifth.
    pub planet: PlanetSize,
    /// How often the ground moves on its own: a world setting, chosen on
    /// the new-world form. See `upheaval::Frequency`.
    pub ground_events: Frequency,
    /// How thick its meadow grows: chosen on the new-world form and sent to
    /// whoever plays it (`Welcome::grass`). See `WorldMeta::grass`.
    pub grass: Density,
    /// «Команды и тестирование»: whether this world's one player is its
    /// operator. Off for a new world, so that a survival game is not one
    /// `/give` away from not being one; the form and the world's settings
    /// turn it on. Off, the server is started without
    /// `RunOptions::local_operator` and refuses every operator command the
    /// way a shared server refuses a guest's.
    pub commands: bool,
    /// Whether the recipe book and the give page are in its journal: the
    /// world's settings, beside the commands. See `journal::Pages`.
    pub pages: Pages,
    /// Where it was landed from orbit, degrees north and east, or nothing
    /// for the zone's own landing. Written once, before the world is first
    /// played (`set_landing`), because it is where the world is cut from the
    /// planet (`WorldGen::landed_at`).
    pub landing: Option<(f64, f64)>,
    pub directory: PathBuf,
    pub last_played: u64,
    /// How far the world's own calendar has got: its age in days, with
    /// the hour in the fraction. `None` for a world that has never been
    /// entered, or one saved before the server wrote a clock down.
    ///
    /// **Read off the server's `clock.txt`, and deliberately not stored
    /// in `world.toml`.** The clock belongs to the running world and is
    /// rewritten on every autosave; a second copy in the client's own
    /// metadata would be a number that is right on the frame it is
    /// written and stale for ever after.
    pub world_time: Option<f32>,
    /// What the save takes on disk, in bytes. Zero for a world whose
    /// directory could not be read, which reads as "nothing to say"
    /// rather than as "empty".
    pub bytes: u64,
}

impl World {
    /// Which day of the world the player left on, counting from one --
    /// what the list calls the time they have lived there.
    ///
    /// `None` rather than "day 1" for a world nobody has opened: a world
    /// with no history should say so, and saying "day 1" about a folder
    /// that has never been entered is a small lie the player has no way
    /// to check.
    pub fn day(&self) -> Option<u32> {
        self.world_time.map(season::day_number)
    }

    /// The season it was left in. See `season::Season`.
    pub fn season(&self) -> Option<Season> {
        self.world_time.map(Season::at)
    }

    /// The calendar date it was last played on, as `dd.mm.yyyy`, or
    /// `None` for a world nobody has opened.
    ///
    /// **A date as well as "3 days ago", because the two answer
    /// different questions.** The age answers "which of these was I last
    /// in", which is why it is what the row leads with; the date answers
    /// "is the backup I took the one from before the flood", which is the
    /// question somebody asks once and needs an exact answer to. A list
    /// of five worlds all saying "2 d ago" is a list that cannot answer
    /// the second one at all.
    ///
    /// UTC, and it is worth saying why rather than leaving it to be
    /// discovered: a local time needs the platform's timezone database,
    /// which on Android means JNI and on a desktop means a crate, for a
    /// line that is read to tell two saves apart. The date can be a day
    /// out for somebody who played near midnight; the ordering it is
    /// read for cannot.
    pub fn played_on(&self) -> Option<String> {
        (self.last_played != 0).then(|| {
            let (year, month, day) = civil_from_unix(self.last_played);
            format!("{day:02}.{month:02}.{year:04}")
        })
    }
}

/// Year, month and day from Unix seconds, in UTC.
///
/// Howard Hinnant's `civil_from_days`, which is the short exact one: no
/// table of month lengths and no loop over years, and correct across the
/// leap rules because it counts from a March-based era. Written out here
/// rather than pulled in, because a date crate is a dependency tree for
/// one line of one screen.
fn civil_from_unix(seconds: u64) -> (u64, u64, u64) {
    let days = seconds / 86_400 + 719_468;
    let era = days / 146_097;
    let day_of_era = days - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    // The era starts in March, so months 0..=9 are March..December and
    // 10, 11 are the January and February of the *next* year.
    let month = if shifted_month < 10 { shifted_month + 3 } else { shifted_month - 9 };
    (if month <= 2 { year + 1 } else { year }, month, day)
}

/// What a save takes on disk, as a person would say it.
///
/// Two digits of precision and no more: the question is "is this the big
/// one" rather than "how many bytes", and `3.1 MB` answers it where
/// `3 284 129 B` does not. Bytes only under a kilobyte, which is a world
/// nobody has walked in yet.
///
/// The unit is not translated, and that is deliberate: `MB` is what the
/// same number is labelled in every file manager a player has, in all
/// four of these languages, and a translated unit would be the one place
/// in the interface where a familiar number came out in unfamiliar
/// letters.
pub fn size_description(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    let bytes = bytes as f64;
    if bytes < KB {
        return format!("{bytes:.0} B");
    }
    for (limit, unit) in [(KB * KB, "kB"), (KB * KB * KB, "MB")] {
        if bytes < limit {
            let value = bytes / (limit / KB);
            // One decimal under ten, none above: `9.4 MB` and `132 MB`
            // are both three characters of information, and `132.4 MB`
            // is one of them padded out.
            return if value < 10.0 {
                format!("{value:.1} {unit}")
            } else {
                format!("{value:.0} {unit}")
            };
        }
    }
    format!("{:.1} GB", bytes / (KB * KB * KB))
}

impl World {
    /// "never", or a rough age like "3 days ago". Rough on purpose: the
    /// question this answers is "which of these was I last in", and a
    /// timestamp makes that harder to see, not easier.
    ///
    /// Takes the language because the row is read by a player, not a
    /// log: the number is universal, the words around it are not.
    pub fn played_description(&self, now: u64, language: Language) -> String {
        if self.last_played == 0 {
            return language.text(Msg::NeverPlayed).to_string();
        }
        let seconds = now.saturating_sub(self.last_played);
        match seconds {
            0..=59 => language.text(Msg::JustNow).to_string(),
            60..=3599 => format!("{} {}", seconds / 60, language.text(Msg::MinutesAgo)),
            3600..=86_399 => format!("{} {}", seconds / 3600, language.text(Msg::HoursAgo)),
            _ => format!("{} {}", seconds / 86_400, language.text(Msg::DaysAgo)),
        }
    }
}

const META: &str = "world.toml";

pub struct Worlds {
    root: PathBuf,
    worlds: Vec<World>,
}

impl Worlds {
    /// Scans the saves root. A missing root is not an error -- it just
    /// means no worlds yet, which is the state every new install is in.
    pub fn load(root: impl Into<PathBuf>) -> Self {
        let root = root.into();
        let mut worlds = Vec::new();

        // The saves root used to *be* the world -- a single folder,
        // configured by path, with no list around it. Someone upgrading
        // still has that path in their settings, and scanning inside it
        // for subfolders would find none: their world would silently
        // vanish from a screen that says it lists every world they have.
        // So a root that is itself a world counts as one.
        if let Some(adopted) = adopt(&root) {
            worlds.push(adopted);
        }

        if let Ok(entries) = std::fs::read_dir(&root) {
            for entry in entries.flatten() {
                let directory = entry.path();
                if !directory.is_dir() {
                    continue;
                }
                match read_meta(&directory) {
                    Some(meta) => worlds.push(World {
                        name: meta.name,
                        seed: meta.seed,
                        preset: meta.preset,
                        zone: meta.zone,
                        scale: meta.scale,
                        planet: meta.planet,
                        ground_events: meta.ground_events,
                        grass: meta.grass,
                        commands: meta.commands,
                        pages: meta.pages,
                        landing: meta.landing,
                        world_time: read_clock(&directory),
                        bytes: directory_bytes(&directory),
                        directory,
                        last_played: meta.last_played,
                    }),
                    // A directory with no metadata is either from before
                    // worlds had any, or something that isn't ours.
                    // Adopting it beats hiding a world someone can see in
                    // their file manager.
                    None => {
                        if let Some(adopted) = adopt(&directory) {
                            worlds.push(adopted);
                        }
                    }
                }
            }
        }

        worlds.sort_by(|a, b| {
            b.last_played
                .cmp(&a.last_played)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });

        Self { root, worlds }
    }

    pub fn list(&self) -> &[World] {
        &self.worlds
    }

    pub fn get(&self, index: usize) -> Option<&World> {
        self.worlds.get(index)
    }

    /// **The world `PRIMITIVE_AUTOSTART` names**: by its folder under
    /// `saves/` first, then by the name the list shows, either ignoring
    /// case.
    ///
    /// By the name alone it could not open a copy. A world copied for a
    /// photograph keeps the original's `world.toml`, name and all, so the
    /// folder the owner made -- `saves/winter-test` -- was "no world called
    /// winter-test", and of two worlds with one name the hook opened
    /// whichever the list happened to sort first, which is the original:
    /// the world the copy was made to protect. **The folder first**,
    /// because a folder is unique and a name is not; a name that is also
    /// somebody else's folder is a coincidence the folder wins.
    pub fn find_for_autostart(&self, wanted: &str) -> Option<usize> {
        let wanted = wanted.trim();
        let folder = |world: &World| {
            world.directory.file_name().and_then(|name| name.to_str()).is_some_and(|name| name.eq_ignore_ascii_case(wanted))
        };
        self.worlds
            .iter()
            .position(folder)
            .or_else(|| self.worlds.iter().position(|world| world.name.eq_ignore_ascii_case(wanted)))
    }

    /// Creates a world and returns its index.
    ///
    /// The directory is derived from the name but never collides: a
    /// second "My World" becomes `my-world-2`, so two worlds with the
    /// same name are two worlds rather than one shared save.
    ///
    /// Tests only: the new-world form always says where the world is laid,
    /// and a second way in that quietly picks the zone is a way for a later
    /// caller to forget to ask.
    #[cfg(test)]
    pub fn create(&mut self, name: &str, seed: u32, preset: Preset) -> Result<usize, String> {
        self.create_in(name, seed, preset, Zone::default())
    }

    /// Creates a world laid in a zone at the newest generator's scale.
    ///
    /// Tests only, like `create` above it and for the same reason: the
    /// new-world form asks for all five things now (`create_at`), and a
    /// second way in that quietly picks one of them is a way for a later
    /// caller to forget to ask. It kept its name because a dozen tests
    /// say it.
    #[cfg(test)]
    pub fn create_in(&mut self, name: &str, seed: u32, preset: Preset, zone: Zone) -> Result<usize, String> {
        self.create_at(name, seed, preset, zone, Scale::default(), PlanetSize::default())
    }

    /// The whole of what a new world is: a name, a seed, a generator, a
    /// place on the planet and the scale its country is drawn at.
    ///
    /// **The scale is on the form now**, and it is the one choice here
    /// that cannot be described as better or worse: the landforms are the
    /// planet at the Earth's size, and the regional world is an
    /// archipelago whose next island is a walk rather than a voyage.
    /// Which of those a player wants is a question about the game they
    /// mean to play, which is exactly what this form is for. The default
    /// is `Scale::default` -- the newest -- so nobody has to answer it.
    pub fn create_at(
        &mut self,
        name: &str,
        seed: u32,
        preset: Preset,
        zone: Zone,
        scale: Scale,
        planet: PlanetSize,
    ) -> Result<usize, String> {
        let seed = Some(seed);
        let name = name.trim();
        if name.is_empty() {
            return Err("a name is required".to_string());
        }

        let directory = self.root.join(self.unique_folder(name));
        std::fs::create_dir_all(&directory)
            .map_err(|e| format!("could not create {}: {e}", directory.display()))?;

        let meta = WorldMeta {
            name: name.to_string(),
            seed,
            preset,
            zone,
            scale,
            planet,
            ground_events: Frequency::default(),
            grass: Density::default(),
            commands: false,
            pages: Pages::default(),
            landing: None,
            last_played: 0,
        };
        write_meta(&directory, &meta)?;

        self.worlds.insert(
            0,
            World {
                name: meta.name,
                seed,
                preset,
                zone,
                scale,
                planet,
                ground_events: Frequency::default(),
                grass: Density::default(),
                commands: false,
                pages: Pages::default(),
                landing: None,
                world_time: None,
                bytes: directory_bytes(&directory),
                directory,
                last_played: 0,
            },
        );
        Ok(0)
    }

    /// Gives a world a new name, and returns the name it now has.
    ///
    /// **The folder does not move.** A world's name and its folder were
    /// separated on purpose (see the module note), and renaming is the
    /// moment that pays: the save stays exactly where the running server
    /// left it, so a rename cannot be the thing that loses a world. What
    /// it costs is a folder called `my-world` holding a world called
    /// `Дом`, which nobody but the person reading the saves folder ever
    /// sees.
    pub fn rename(&mut self, index: usize, name: &str) -> Result<String, String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("a name is required".to_string());
        }
        let world = self.worlds.get_mut(index).ok_or_else(|| "no such world".to_string())?;
        world.name = name.to_string();
        let meta = WorldMeta {
            name: world.name.clone(),
            seed: world.seed,
            preset: world.preset,
            zone: world.zone,
            scale: world.scale,
            planet: world.planet,
            ground_events: world.ground_events,
            grass: world.grass,
            commands: world.commands,
            pages: world.pages,
            landing: world.landing,
            last_played: world.last_played,
        };
        write_meta(&world.directory, &meta)?;
        Ok(name.to_string())
    }

    /// Duplicates a world into a folder of its own, and returns the index
    /// of the copy.
    ///
    /// The insurance a player takes out before flooding their own mine.
    /// See the module note for why it is a plain file copy.
    ///
    /// The copy is *not* marked as played, so it sorts under the original
    /// rather than above it: a backup that jumped to the top of the list
    /// would be the row a thumb lands on next time, which is the one way
    /// this feature could lose somebody their world.
    pub fn copy(&mut self, index: usize, name: &str) -> Result<usize, String> {
        let source = self
            .worlds
            .get(index)
            .ok_or_else(|| "no such world".to_string())?
            .clone();
        let name = name.trim();
        if name.is_empty() {
            return Err("a name is required".to_string());
        }
        let directory = self.root.join(self.unique_folder(name));
        copy_tree(&source.directory, &directory)?;

        let meta = WorldMeta {
            name: name.to_string(),
            seed: source.seed,
            preset: source.preset,
            zone: source.zone,
            scale: source.scale,
            planet: source.planet,
            ground_events: source.ground_events,
            grass: source.grass,
            commands: source.commands,
            pages: source.pages,
            landing: source.landing,
            last_played: source.last_played,
        };
        write_meta(&directory, &meta)?;

        let copy = World {
            name: name.to_string(),
            seed: source.seed,
            preset: source.preset,
            zone: source.zone,
            scale: source.scale,
            planet: source.planet,
            ground_events: source.ground_events,
            grass: source.grass,
            commands: source.commands,
            pages: source.pages,
            landing: source.landing,
            world_time: read_clock(&directory),
            bytes: directory_bytes(&directory),
            directory,
            last_played: source.last_played,
        };
        // Straight after the world it was taken from, which is where the
        // eye is already looking.
        let at = (index + 1).min(self.worlds.len());
        self.worlds.insert(at, copy);
        Ok(at)
    }

    /// Re-reads the two facts that change while a world is being played:
    /// its calendar and its size on disk.
    ///
    /// **In place, and that is the point.** Reloading the list would be
    /// simpler and would re-sort it -- and the menu addresses worlds by
    /// index, so a list that re-sorted under a highlighted row would aim
    /// DELETE at a different world than the one the player is looking at.
    /// Nothing here adds, removes or reorders anything.
    pub fn refresh_facts(&mut self) {
        for world in &mut self.worlds {
            world.world_time = read_clock(&world.directory);
            world.bytes = directory_bytes(&world.directory);
        }
    }

    /// Sets how often the ground moves in a world, and writes it down.
    ///
    /// Its own door rather than one more argument to `create_at`, which the
    /// form calls straight after it: the things `create_at` takes are
    /// what the world's ground *is*, and this is what happens on it -- a
    /// setting a later screen may want to change without making a world.
    pub fn set_ground_events(&mut self, index: usize, frequency: Frequency) -> Result<(), String> {
        let world = self.worlds.get_mut(index).ok_or_else(|| "no such world".to_string())?;
        world.ground_events = frequency;
        let meta = WorldMeta {
            name: world.name.clone(),
            seed: world.seed,
            preset: world.preset,
            zone: world.zone,
            scale: world.scale,
            planet: world.planet,
            ground_events: frequency,
            grass: world.grass,
            commands: world.commands,
            pages: world.pages,
            landing: world.landing,
            last_played: world.last_played,
        };
        write_meta(&world.directory, &meta)
    }

    /// Writes how thick a new world's meadow grows. See `World::grass`.
    ///
    /// Its own door for `set_ground_events`' reason, and called only by the
    /// form that made the world: there is no screen that changes it after,
    /// because the owner asked for it to be fixed when the world is made.
    pub fn set_grass(&mut self, index: usize, density: Density) -> Result<(), String> {
        let world = self.worlds.get_mut(index).ok_or_else(|| "no such world".to_string())?;
        world.grass = density;
        let meta = WorldMeta {
            name: world.name.clone(),
            seed: world.seed,
            preset: world.preset,
            zone: world.zone,
            scale: world.scale,
            planet: world.planet,
            ground_events: world.ground_events,
            grass: density,
            commands: world.commands,
            pages: world.pages,
            landing: world.landing,
            last_played: world.last_played,
        };
        write_meta(&world.directory, &meta)
    }

    /// Turns «команды и тестирование» on or off, and writes it down. See
    /// `World::commands`. Read when the world is next opened: a running
    /// server's operator is decided at its start.
    pub fn set_commands(&mut self, index: usize, on: bool) -> Result<(), String> {
        let world = self.worlds.get_mut(index).ok_or_else(|| "no such world".to_string())?;
        world.commands = on;
        let meta = WorldMeta {
            name: world.name.clone(),
            seed: world.seed,
            preset: world.preset,
            zone: world.zone,
            scale: world.scale,
            planet: world.planet,
            ground_events: world.ground_events,
            grass: world.grass,
            commands: on,
            pages: world.pages,
            landing: world.landing,
            last_played: world.last_played,
        };
        write_meta(&world.directory, &meta)
    }

    /// Keeps or takes away the recipe book and the give page, and writes
    /// it down. See `journal::Pages`. Read when the world is next entered.
    pub fn set_pages(&mut self, index: usize, pages: Pages) -> Result<(), String> {
        let world = self.worlds.get_mut(index).ok_or_else(|| "no such world".to_string())?;
        world.pages = pages;
        let meta = WorldMeta {
            name: world.name.clone(),
            seed: world.seed,
            preset: world.preset,
            zone: world.zone,
            scale: world.scale,
            planet: world.planet,
            ground_events: world.ground_events,
            grass: world.grass,
            commands: world.commands,
            pages,
            landing: world.landing,
            last_played: world.last_played,
        };
        write_meta(&world.directory, &meta)
    }

    /// Writes where a new world was landed from orbit. See `World::landing`.
    pub fn set_landing(&mut self, index: usize, landing: (f64, f64)) -> Result<(), String> {
        let world = self.worlds.get_mut(index).ok_or_else(|| "no such world".to_string())?;
        world.landing = Some(landing);
        let meta = WorldMeta {
            name: world.name.clone(),
            seed: world.seed,
            preset: world.preset,
            zone: world.zone,
            scale: world.scale,
            planet: world.planet,
            ground_events: world.ground_events,
            grass: world.grass,
            commands: world.commands,
            pages: world.pages,
            landing: world.landing,
            last_played: world.last_played,
        };
        write_meta(&world.directory, &meta)
    }

    /// Records that a world was just opened, so it sorts to the top next
    /// time.
    pub fn mark_played(&mut self, index: usize) {
        let now = unix_now();
        let Some(world) = self.worlds.get_mut(index) else {
            return;
        };
        world.last_played = now;
        let meta = WorldMeta {
            name: world.name.clone(),
            seed: world.seed,
            preset: world.preset,
            zone: world.zone,
            scale: world.scale,
            planet: world.planet,
            ground_events: world.ground_events,
            grass: world.grass,
            commands: world.commands,
            pages: world.pages,
            landing: world.landing,
            last_played: now,
        };
        if let Err(e) = write_meta(&world.directory, &meta) {
            eprintln!("could not update {}: {e}", world.directory.display());
        }
    }

    /// Deletes a world's directory, permanently.
    ///
    /// Refuses anything that isn't a direct child of the saves root, or
    /// that has no `world.toml` in it. This function removes a directory
    /// tree; it should be impossible to aim it at something that isn't a
    /// world, whatever the caller passes.
    pub fn delete(&mut self, index: usize) -> Result<String, String> {
        let world = self
            .worlds
            .get(index)
            .ok_or_else(|| "no such world".to_string())?
            .clone();

        if world.directory.parent() != Some(self.root.as_path()) {
            return Err(format!(
                "{} is not inside the saves folder",
                world.directory.display()
            ));
        }
        if !world.directory.join(META).is_file() {
            return Err(format!(
                "{} has no {META}; refusing to delete it",
                world.directory.display()
            ));
        }

        std::fs::remove_dir_all(&world.directory)
            .map_err(|e| format!("could not delete {}: {e}", world.directory.display()))?;
        self.worlds.remove(index);
        Ok(world.name)
    }

    fn unique_folder(&self, name: &str) -> String {
        let base = slug(name);
        let mut candidate = base.clone();
        let mut suffix = 2;
        while self.root.join(&candidate).exists() {
            candidate = format!("{base}-{suffix}");
            suffix += 1;
        }
        candidate
    }
}

/// Filesystem-safe folder name: lowercase, ASCII letters and digits,
/// everything else collapsed to a single dash.
fn slug(name: &str) -> String {
    let mut out = String::new();
    let mut pending_dash = false;
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            if pending_dash && !out.is_empty() {
                out.push('-');
            }
            pending_dash = false;
            out.push(c.to_ascii_lowercase());
        } else {
            pending_dash = true;
        }
        if out.len() >= 40 {
            break;
        }
    }
    if out.is_empty() {
        "world".to_string()
    } else {
        out
    }
}

/// Copies a directory's files and subdirectories into a new one.
///
/// **Files only, and no links followed.** `std::fs::copy` on a symbolic
/// link copies what it points at, so a save folder with a link in it
/// would otherwise pull the whole of whatever that is into the copy --
/// and a link pointing at its own parent would not stop. What a world is
/// made of is plain files, so anything that is not one is skipped rather
/// than chased.
fn copy_tree(from: &Path, to: &Path) -> Result<(), String> {
    std::fs::create_dir_all(to).map_err(|e| format!("could not create {}: {e}", to.display()))?;
    let entries = std::fs::read_dir(from)
        .map_err(|e| format!("could not read {}: {e}", from.display()))?;
    for entry in entries.flatten() {
        let source = entry.path();
        let target = to.join(entry.file_name());
        // `file_type` does not follow a link; `is_dir`/`is_file` do,
        // which is the difference this is relying on.
        match entry.file_type() {
            Ok(kind) if kind.is_dir() => copy_tree(&source, &target)?,
            Ok(kind) if kind.is_file() => {
                std::fs::copy(&source, &target)
                    .map_err(|e| format!("could not copy {}: {e}", source.display()))?;
            }
            _ => {}
        }
    }
    Ok(())
}

/// **Which edition a saved planet is drawn in** (`worldgen::Edition`), for
/// the view from orbit that forms behind its load: the `edition <name>`
/// line of the server's origin file, read and never written here.
///
/// A world with no origin file has never been started, and the server that
/// starts it now lays it in `Edition::for_new_worlds` -- the same process,
/// so the same answer. A file with no such line is the first edition, as
/// the server reads it (`an_origin_file_without_an_edition_is_still_waves`).
///
/// **Any line beginning `edition`, not the third**: the server's file
/// grows (the seam is to be kept in it), and a reader that counted lines
/// would be the first thing a new line broke. Rejected: asking the server,
/// which has not started yet when the load's globe is first drawn.
pub fn edition_of(directory: &Path) -> primitive_shared::worldgen::Edition {
    use primitive_shared::worldgen::Edition;
    let Ok(text) = std::fs::read_to_string(directory.join(primitive_server::logic::world::ORIGIN_FILE)) else {
        return Edition::for_new_worlds();
    };
    text.lines()
        .filter_map(|line| line.trim().strip_prefix("edition"))
        .find_map(|name| Edition::parse(name.trim()))
        .unwrap_or(Edition::Waves)
}

fn read_meta(directory: &Path) -> Option<WorldMeta> {
    let text = std::fs::read_to_string(directory.join(META)).ok()?;
    toml::from_str(&text).ok()
}

fn write_meta(directory: &Path, meta: &WorldMeta) -> Result<(), String> {
    let text = toml::to_string_pretty(meta).map_err(|e| e.to_string())?;
    std::fs::write(directory.join(META), text)
        .map_err(|e| format!("could not write {}: {e}", directory.join(META).display()))
}

/// Takes ownership of a directory that looks like a world but has no
/// metadata -- the layout used before worlds were a thing, where there
/// was exactly one and its seed lived in the client's settings.
///
/// The seed is unknowable from here, so it is left at 0 and the caller's
/// configured default is used. That is the honest answer: the old layout
/// genuinely didn't record it.
fn adopt(directory: &Path) -> Option<World> {
    if !directory.join("edits.bin").is_file() {
        return None;
    }
    let name = directory
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("World")
        .to_string();
    Some(World {
        name,
        seed: None,
        // The only generator there was when this layout was in use.
        preset: Preset::Normal,
        // ...laid where every world then was.
        zone: Zone::Temperate,
        // ...and drawn at the only scale there was.
        scale: Scale::unrecorded(),
        planet: PlanetSize::default(),
        ground_events: Frequency::default(),
        grass: Density::default(),
        // From before the switch, so it keeps what it had. See `WorldMeta::commands`.
        commands: true,
        pages: Pages::default(),
        landing: None,
        world_time: read_clock(directory),
        bytes: directory_bytes(directory),
        directory: directory.to_path_buf(),
        last_played: 0,
    })
}

/// What the server left its clock at, in days. See the module note.
///
/// Anything unreadable, missing or nonsensical is `None` rather than a
/// number: the list would rather say nothing about the calendar than say
/// "day 1" about a world that is on day two hundred. The same tolerance
/// the server's own reader has -- a bad clock must never be the reason a
/// save cannot be looked at.
fn read_clock(directory: &Path) -> Option<f32> {
    let text = std::fs::read_to_string(directory.join("clock.txt")).ok()?;
    let days: f32 = text.trim().parse().ok()?;
    (days.is_finite() && days >= 0.0).then_some(days)
}

/// How much disk a save takes, following the directories inside it.
///
/// **Bounded, and that is the whole of the care this needs.** It runs
/// over a folder a player owns, and a player can put anything in a
/// folder -- a symbolic link back to its own parent among them. A walk
/// with no ceiling on it is then a menu that never opens. Ten thousand
/// entries is far past any real save and far short of a hang.
fn directory_bytes(directory: &Path) -> u64 {
    let mut total = 0;
    let mut seen = 0usize;
    let mut stack = vec![directory.to_path_buf()];
    while let Some(next) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&next) else {
            continue;
        };
        for entry in entries.flatten() {
            seen += 1;
            if seen > 10_000 {
                return total;
            }
            match entry.file_type() {
                Ok(kind) if kind.is_dir() => stack.push(entry.path()),
                Ok(kind) if kind.is_file() => {
                    total += entry.metadata().map(|m| m.len()).unwrap_or(0);
                }
                _ => {}
            }
        }
    }
    total
}

pub fn unix_now() -> u64 {
    #[cfg(test)]
    if let Some(now) = FROZEN_NOW.with(std::cell::Cell::get) {
        return now;
    }
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
thread_local! {
    /// **The "now" a snapshot of the worlds screen is taken at**, so its
    /// picture is the same every day. The screen prints the date a world
    /// was last played (`played_on`), and with the fixture's worlds dated
    /// from the wall clock the golden hashes of three screens went stale
    /// at every midnight -- read as a regression by whoever checked them
    /// the next morning. Per thread, because a test that sets it must not
    /// move the clock under another one running beside it.
    pub static FROZEN_NOW: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) };
}

#[cfg(test)]
#[path = "worlds_tests.rs"]
mod tests;

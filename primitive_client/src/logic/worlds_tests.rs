use super::*;

/// A temp directory that cleans itself up. Small enough not to be
/// worth a dev-dependency.
struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "primitive-worlds-{label}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_missing_saves_folder_is_no_worlds_rather_than_an_error() {
    // The state every fresh install is in.
    let worlds = Worlds::load(std::env::temp_dir().join("primitive-definitely-not-here"));
    assert!(worlds.list().is_empty());
}

#[test]
fn a_created_world_can_be_found_again() {
    let dir = TempDir::new("roundtrip");
    let mut worlds = Worlds::load(dir.path());
    worlds.create("My World", 4242, Preset::Normal).unwrap();

    let reloaded = Worlds::load(dir.path());
    assert_eq!(reloaded.list().len(), 1);
    assert_eq!(reloaded.list()[0].name, "My World");
    assert_eq!(reloaded.list()[0].seed, Some(4242));
}

#[test]
fn the_world_type_survives_a_round_trip_to_disk() {
    // The preset is written into `world.toml` beside the seed, and
    // it has to come back: a test world that reloaded as an ordinary
    // one would drop the player's buildings onto terrain that never
    // existed, which is the same failure a forgotten seed causes.
    let dir = TempDir::new("presets");
    let mut worlds = Worlds::load(dir.path());
    worlds.create("Lab", 5, Preset::Test).unwrap();
    worlds.create("Home", 5, Preset::Normal).unwrap();

    let reloaded = Worlds::load(dir.path());
    let preset_of = |name: &str| {
        reloaded
            .list()
            .iter()
            .find(|w| w.name == name)
            .unwrap()
            .preset
    };
    assert_eq!(preset_of("Lab"), Preset::Test);
    assert_eq!(preset_of("Home"), Preset::Normal);
}

#[test]
fn a_world_remembers_where_on_the_planet_it_was_laid() {
    // At real scale nobody walks from one zone into another, so the
    // zone a world was made in is its climate for ever -- and a world
    // that forgot it on the next launch would put a tropical player's
    // hut in the snow.
    let dir = TempDir::new("zones");
    let mut worlds = Worlds::load(dir.path());
    worlds.create_in("Coast", 5, Preset::Normal, Zone::Tropics).unwrap();
    worlds.create_in("Home", 5, Preset::Normal, Zone::Temperate).unwrap();
    let zone_of = |name: &str| {
        Worlds::load(dir.path()).list().iter().find(|w| w.name == name).unwrap().zone
    };
    assert_eq!(zone_of("Coast"), Zone::Tropics);
    assert_eq!(zone_of("Home"), Zone::Temperate);
}

#[test]
fn a_world_from_before_zones_reads_as_temperate() {
    // Every world made before the zone existed woke its player at
    // forty-five degrees.
    let dir = TempDir::new("before-zones");
    let old = dir.path().join("old");
    std::fs::create_dir_all(&old).unwrap();
    std::fs::write(old.join(META), "name = \"Old\"\nseed = 3\npreset = \"normal\"\nlast_played = 0\n").unwrap();
    assert_eq!(Worlds::load(dir.path()).list()[0].zone, Zone::Temperate);
}

#[test]
fn a_world_from_before_the_earth_scale_stays_on_the_ground_its_buildings_stand_on() {
    // A save is edits over regenerated chunks. A world that never wrote
    // a scale down was drawn at the regional one, and reading it as the
    // Earth's would put every house in it inside a new hillside -- while
    // a world made now writes the planet and keeps it over a reload.
    let dir = TempDir::new("before-scale");
    let old = dir.path().join("old");
    std::fs::create_dir_all(&old).unwrap();
    std::fs::write(old.join(META), "name = \"Old\"\nseed = 3\npreset = \"normal\"\nzone = \"temperate\"\nlast_played = 0\n")
        .unwrap();
    assert_eq!(Worlds::load(dir.path()).list()[0].scale, Scale::Regional);

    let mut worlds = Worlds::load(dir.path());
    worlds.create_in("New", 3, Preset::Normal, Zone::Temperate).unwrap();
    let reloaded = Worlds::load(dir.path());
    let scale_of = |name: &str| reloaded.list().iter().find(|w| w.name == name).unwrap().scale;
    assert_eq!(scale_of("New"), Scale::Planet);
    assert_eq!(scale_of("Old"), Scale::Regional);
}

#[test]
fn a_world_from_before_the_landforms_keeps_the_earth_generator_over_a_reload() {
    // The same promise one generator later: a world that wrote `earth`
    // was drawn without hills and steppe, and its unexplored chunks have
    // to come out of that generator or they meet the explored ones at a
    // seam (`worldgen::landforms`).
    let dir = TempDir::new("before-landforms");
    let earth = dir.path().join("earth");
    std::fs::create_dir_all(&earth).unwrap();
    std::fs::write(
        earth.join(META),
        "name = \"Earth\"\nseed = 3\npreset = \"normal\"\nzone = \"temperate\"\nscale = \"earth\"\nlast_played = 0\n",
    )
    .unwrap();
    assert_eq!(Worlds::load(dir.path()).list()[0].scale, Scale::Earth);
    let mut worlds = Worlds::load(dir.path());
    worlds.mark_played(0);
    assert_eq!(Worlds::load(dir.path()).list()[0].scale, Scale::Earth, "a reload moved it to the new generator");
}

#[test]
fn a_small_planet_is_still_a_small_planet_after_a_reload() {
    // The size is the fifth key of the ground: the same seed on a
    // planet four times as wide is another planet, and a save read back
    // at the default size would meet its own explored chunks at a cliff.
    let dir = TempDir::new("small-planet");
    let mut worlds = Worlds::load(dir.path());
    worlds.create_at("Small", 3, Preset::Normal, Zone::Temperate, Scale::Planet, PlanetSize::Small).unwrap();
    // ...through every door that writes `world.toml` again: the form
    // sets the ground's events straight after making the world, and
    // that door rebuilt the file without the size once.
    worlds.set_ground_events(0, Frequency::Off).unwrap();
    worlds.mark_played(0);
    let reloaded = Worlds::load(dir.path());
    let world = &reloaded.list()[0];
    assert_eq!((world.scale, world.planet), (Scale::Planet, PlanetSize::Small));
}

#[test]
fn a_landing_chosen_from_orbit_survives_every_rewrite_of_world_toml() {
    // The landing is where the world is cut from the planet: a door that
    // rewrote `world.toml` without it would move every chunk the next
    // time the world was opened.
    let dir = TempDir::new("landed");
    let mut worlds = Worlds::load(dir.path());
    worlds.create_at("Landed", 3, Preset::Normal, Zone::Temperate, Scale::Planet, PlanetSize::Small).unwrap();
    worlds.set_ground_events(0, Frequency::Off).unwrap();
    worlds.set_landing(0, (12.5, -140.25)).unwrap();
    worlds.mark_played(0);
    worlds.set_ground_events(0, Frequency::Rare).unwrap();
    let reloaded = Worlds::load(dir.path());
    assert_eq!(reloaded.list()[0].landing, Some((12.5, -140.25)));
    // ...and a world nobody landed has none, so it lands where it always did.
    worlds.create_at("Unlanded", 4, Preset::Normal, Zone::Temperate, Scale::Planet, PlanetSize::Small).unwrap();
    let reloaded = Worlds::load(dir.path());
    let unlanded = reloaded.list().iter().find(|w| w.name == "Unlanded").expect("the second world");
    assert_eq!(unlanded.landing, None);
}

#[test]
fn a_world_from_before_presets_reads_as_an_ordinary_one() {
    // There was one generator when those worlds were written, and
    // `Normal` is exactly what they were made with -- unlike the
    // seed, which such a world genuinely does not record.
    let dir = TempDir::new("oldworld");
    let directory = dir.path().join("old");
    std::fs::create_dir_all(&directory).unwrap();
    std::fs::write(directory.join(META), "name = \"Old\"
seed = 3
").unwrap();
    assert_eq!(Worlds::load(dir.path()).list()[0].preset, Preset::Normal);
}

#[test]
fn the_seed_belongs_to_the_world_not_the_settings() {
    // Two worlds side by side must keep their own terrain. If the
    // seed lived in the client config, opening the second would
    // regenerate the first one's landscape under its saved edits.
    let dir = TempDir::new("seeds");
    let mut worlds = Worlds::load(dir.path());
    worlds.create("Alpha", 1, Preset::Normal).unwrap();
    worlds.create("Beta", 2, Preset::Normal).unwrap();

    let reloaded = Worlds::load(dir.path());
    let alpha = reloaded.list().iter().find(|w| w.name == "Alpha").unwrap();
    let beta = reloaded.list().iter().find(|w| w.name == "Beta").unwrap();
    assert_eq!(alpha.seed, Some(1));
    assert_eq!(beta.seed, Some(2));
    assert_ne!(alpha.directory, beta.directory);
}

#[test]
fn two_worlds_with_the_same_name_get_separate_folders() {
    // Otherwise the second one silently opens the first one's save.
    let dir = TempDir::new("collide");
    let mut worlds = Worlds::load(dir.path());
    worlds.create("My World", 1, Preset::Normal).unwrap();
    worlds.create("My World", 2, Preset::Normal).unwrap();

    let dirs: Vec<_> = worlds.list().iter().map(|w| w.directory.clone()).collect();
    assert_eq!(dirs.len(), 2);
    assert_ne!(dirs[0], dirs[1]);
}

#[test]
fn awkward_names_still_produce_a_usable_folder() {
    assert_eq!(slug("My World"), "my-world");
    assert_eq!(slug("  spaced  out  "), "spaced-out");
    assert_eq!(slug("../../etc"), "etc");
    assert_eq!(slug("!!!"), "world");
    assert_eq!(slug(""), "world");
    assert!(slug(&"x".repeat(200)).len() <= 40);
}

#[test]
fn a_name_that_is_only_punctuation_does_not_escape_the_saves_folder() {
    // The folder name is derived from user input, so this is the
    // check that matters most.
    let dir = TempDir::new("traversal");
    let mut worlds = Worlds::load(dir.path());
    worlds.create("../../../evil", 1, Preset::Normal).unwrap();
    let created = &worlds.list()[0].directory;
    assert_eq!(created.parent(), Some(dir.path()));
}

#[test]
fn an_empty_name_is_refused() {
    let dir = TempDir::new("noname");
    let mut worlds = Worlds::load(dir.path());
    assert!(worlds.create("   ", 1, Preset::Normal).is_err());
    assert!(worlds.list().is_empty());
}

#[test]
fn deleting_removes_the_folder_and_the_entry() {
    let dir = TempDir::new("delete");
    let mut worlds = Worlds::load(dir.path());
    worlds.create("Doomed", 1, Preset::Normal).unwrap();
    let path = worlds.list()[0].directory.clone();
    assert!(path.is_dir());

    let name = worlds.delete(0).unwrap();
    assert_eq!(name, "Doomed");
    assert!(!path.exists());
    assert!(worlds.list().is_empty());
}

#[test]
fn delete_refuses_a_directory_that_is_not_a_world() {
    // This function removes a tree. Pointing it at something without
    // a world.toml must fail rather than take the folder with it.
    let dir = TempDir::new("guard");
    let stray = dir.path().join("not-a-world");
    std::fs::create_dir_all(&stray).unwrap();
    std::fs::write(stray.join("important.txt"), "keep me").unwrap();

    let mut worlds = Worlds::load(dir.path());
    // Force an entry pointing at it, as a corrupted list would.
    worlds.worlds.push(World {
        name: "fake".to_string(),
        seed: None,
        preset: Preset::Normal,
        zone: Zone::Temperate,
        scale: Scale::Earth,
        planet: PlanetSize::default(),
        ground_events: Frequency::Rare,
        grass: primitive_shared::meadow::Density::default(),
        commands: true,
        pages: Default::default(),
        landing: None,
        world_time: None,
        bytes: 0,
        directory: stray.clone(),
        last_played: 0,
    });

    assert!(worlds.delete(worlds.list().len() - 1).is_err());
    assert!(stray.join("important.txt").is_file(), "it deleted the folder");
}

#[test]
fn delete_refuses_a_path_outside_the_saves_root() {
    let dir = TempDir::new("outside");
    let elsewhere = TempDir::new("elsewhere");
    std::fs::write(elsewhere.path().join(META), "name = \"x\"\nseed = 1\n").unwrap();

    let mut worlds = Worlds::load(dir.path());
    worlds.worlds.push(World {
        name: "escape".to_string(),
        seed: None,
        preset: Preset::Normal,
        zone: Zone::Temperate,
        scale: Scale::Earth,
        planet: PlanetSize::default(),
        ground_events: Frequency::Rare,
        grass: primitive_shared::meadow::Density::default(),
        commands: true,
        pages: Default::default(),
        landing: None,
        world_time: None,
        bytes: 0,
        directory: elsewhere.path().to_path_buf(),
        last_played: 0,
    });

    assert!(worlds.delete(0).is_err());
    assert!(elsewhere.path().is_dir(), "it deleted a folder outside saves");
}

#[test]
fn deleting_an_index_that_does_not_exist_is_an_error_not_a_panic() {
    let dir = TempDir::new("oob");
    let mut worlds = Worlds::load(dir.path());
    assert!(worlds.delete(7).is_err());
}

#[test]
fn the_most_recently_played_world_comes_first() {
    let dir = TempDir::new("order");
    let mut worlds = Worlds::load(dir.path());
    worlds.create("Old", 1, Preset::Normal).unwrap();
    worlds.create("New", 2, Preset::Normal).unwrap();
    let new_index = worlds.list().iter().position(|w| w.name == "New").unwrap();
    worlds.mark_played(new_index);

    let reloaded = Worlds::load(dir.path());
    assert_eq!(reloaded.list()[0].name, "New");
}

#[test]
fn zero_is_a_real_seed_and_not_a_missing_one() {
    // The obvious shortcut -- 0 means "unknown" -- would silently
    // generate a different world for anyone who types 0 in.
    let dir = TempDir::new("zeroseed");
    let mut worlds = Worlds::load(dir.path());
    worlds.create("Zero", 0, Preset::Normal).unwrap();
    assert_eq!(Worlds::load(dir.path()).list()[0].seed, Some(0));
}

#[test]
fn an_adopted_world_still_has_no_seed_after_being_played() {
    // `mark_played` rewrites the metadata; it must not invent a
    // seed for a world whose seed genuinely isn't known.
    let dir = TempDir::new("adopted-played");
    let legacy = dir.path().join("old");
    std::fs::create_dir_all(&legacy).unwrap();
    std::fs::write(legacy.join("edits.bin"), [0u8; 4]).unwrap();

    let mut worlds = Worlds::load(dir.path());
    worlds.mark_played(0);
    assert_eq!(Worlds::load(dir.path()).list()[0].seed, None);
}

#[test]
fn a_world_folder_from_before_this_existed_is_adopted() {
    // The old layout was a single `saves/singleplayer` with no
    // metadata. Hiding it would look like the player's world had
    // been deleted.
    let dir = TempDir::new("legacy");
    let legacy = dir.path().join("singleplayer");
    std::fs::create_dir_all(&legacy).unwrap();
    std::fs::write(legacy.join("edits.bin"), [0u8; 4]).unwrap();

    let worlds = Worlds::load(dir.path());
    assert_eq!(worlds.list().len(), 1);
    assert_eq!(worlds.list()[0].name, "singleplayer");
}

#[test]
fn a_saves_root_that_is_itself_the_old_single_world_is_not_lost() {
    // Someone upgrading still has `saves/singleplayer` in their
    // settings, pointing at the world folder rather than at a folder
    // of worlds. Scanning inside it finds nothing, and the screen
    // would claim they have no worlds at all.
    let dir = TempDir::new("root-world");
    std::fs::write(dir.path().join("edits.bin"), [0u8; 4]).unwrap();

    let worlds = Worlds::load(dir.path());
    assert_eq!(worlds.list().len(), 1);
    assert_eq!(worlds.list()[0].directory, dir.path());
}

#[test]
fn a_normal_saves_root_is_not_adopted_as_a_world_itself() {
    let dir = TempDir::new("normal-root");
    let mut worlds = Worlds::load(dir.path());
    worlds.create("Only", 1, Preset::Normal).unwrap();
    assert_eq!(Worlds::load(dir.path()).list().len(), 1);
}

#[test]
fn an_unrelated_folder_is_not_mistaken_for_a_world() {
    let dir = TempDir::new("unrelated");
    std::fs::create_dir_all(dir.path().join("screenshots")).unwrap();
    assert!(Worlds::load(dir.path()).list().is_empty());
}

#[test]
fn ages_read_as_something_a_person_would_say() {
    let world = World {
        name: "w".to_string(),
        seed: None,
        preset: Preset::Normal,
        zone: Zone::Temperate,
        scale: Scale::Earth,
        planet: PlanetSize::default(),
        ground_events: Frequency::Rare,
        grass: primitive_shared::meadow::Density::default(),
        commands: true,
        pages: Default::default(),
        landing: None,
        world_time: None,
        bytes: 0,
        directory: PathBuf::new(),
        last_played: 1_000_000,
    };
    assert_eq!(world.played_description(1_000_010, Language::English), "just now");
    assert_eq!(
        world.played_description(1_000_000 + 3 * 3600, Language::English),
        "3 h ago"
    );
    assert_eq!(
        world.played_description(1_000_000 + 5 * 86_400, Language::English),
        "5 d ago"
    );
    // ...in whichever language the interface is in.
    assert_eq!(
        world.played_description(1_000_010, Language::Russian),
        "только что"
    );

    let never = World {
        last_played: 0,
        ..world
    };
    assert_eq!(never.played_description(9_999_999, Language::English), "never played");
}

#[test]
fn a_clock_that_went_backwards_does_not_produce_nonsense() {
    let world = World {
        name: "w".to_string(),
        seed: None,
        preset: Preset::Normal,
        zone: Zone::Temperate,
        scale: Scale::Earth,
        planet: PlanetSize::default(),
        ground_events: Frequency::Rare,
        grass: primitive_shared::meadow::Density::default(),
        commands: true,
        pages: Default::default(),
        landing: None,
        world_time: None,
        bytes: 0,
        directory: PathBuf::new(),
        last_played: 5_000,
    };
    // `saturating_sub` keeps this at "just now" rather than
    // underflowing into several hundred billion years ago.
    assert_eq!(world.played_description(1_000, Language::English), "just now");
}

#[test]
fn the_list_reads_the_day_and_the_season_off_the_clock_the_server_left() {
    // The calendar is the one thing a player remembers a world by
    // -- "the one where I had just got through the first winter" --
    // and it is in the server's file, not in the client's metadata.
    let dir = TempDir::new("clock");
    let mut worlds = Worlds::load(dir.path());
    worlds.create("Farm", 1, Preset::Normal).unwrap();
    let path = worlds.list()[0].directory.clone();
    // Day 94 with the hour in the fraction: past the first winter
    // and into the second spring, which is what the row should say.
    std::fs::write(path.join("clock.txt"), "93.5\n").unwrap();

    let reloaded = Worlds::load(dir.path());
    assert_eq!(reloaded.list()[0].day(), Some(94));
    assert_eq!(reloaded.list()[0].season(), Some(Season::at(93.5)));
}

#[test]
fn a_world_nobody_has_opened_says_nothing_about_a_calendar() {
    // Rather than "day 1", which is a claim about a world that has
    // not been entered -- see `World::day`.
    let dir = TempDir::new("no-clock");
    let mut worlds = Worlds::load(dir.path());
    worlds.create("Fresh", 1, Preset::Normal).unwrap();
    let reloaded = Worlds::load(dir.path());
    assert_eq!(reloaded.list()[0].day(), None);
    assert_eq!(reloaded.list()[0].season(), None);
    assert_eq!(reloaded.list()[0].played_on(), None);
}

#[test]
fn a_nonsense_clock_is_no_calendar_rather_than_a_refusal_to_list_the_world() {
    // The server's own reader is this forgiving, and for the same
    // reason: a bad clock must never be why a save cannot be seen.
    let dir = TempDir::new("bad-clock");
    let mut worlds = Worlds::load(dir.path());
    worlds.create("Odd", 1, Preset::Normal).unwrap();
    let path = worlds.list()[0].directory.clone();
    std::fs::write(path.join("clock.txt"), "полдень\n").unwrap();
    let reloaded = Worlds::load(dir.path());
    assert_eq!(reloaded.list().len(), 1);
    assert_eq!(reloaded.list()[0].day(), None);
}

#[test]
fn the_size_of_a_save_is_what_is_actually_in_its_folder() {
    let dir = TempDir::new("size");
    let mut worlds = Worlds::load(dir.path());
    worlds.create("Heavy", 1, Preset::Normal).unwrap();
    let path = worlds.list()[0].directory.clone();
    std::fs::write(path.join("edits.bin"), vec![0u8; 4096]).unwrap();
    std::fs::create_dir_all(path.join("chunks")).unwrap();
    std::fs::write(path.join("chunks/a.bin"), vec![0u8; 2048]).unwrap();

    let reloaded = Worlds::load(dir.path());
    // The metadata file is in there too, so this is a floor rather
    // than an equality -- what matters is that the subdirectory was
    // followed and that nothing was counted twice.
    let bytes = reloaded.list()[0].bytes;
    assert!(bytes >= 6144, "the walk missed a file: {bytes}");
    assert!(bytes < 6144 + 1024, "the walk counted something twice: {bytes}");
}

#[test]
fn a_size_reads_as_a_person_would_say_it() {
    assert_eq!(size_description(0), "0 B");
    assert_eq!(size_description(900), "900 B");
    assert_eq!(size_description(4096), "4.0 kB");
    assert_eq!(size_description(3_300_000), "3.1 MB");
    assert_eq!(size_description(140_000_000), "134 MB");
}

#[test]
fn a_date_is_the_day_it_actually_was() {
    // Three dates chosen to catch the two things a hand-written
    // calendar gets wrong: the leap day, and the January that
    // belongs to the year after the March the era counts from.
    assert_eq!(civil_from_unix(0), (1970, 1, 1));
    assert_eq!(civil_from_unix(951_782_400), (2000, 2, 29));
    assert_eq!(civil_from_unix(1_735_689_600), (2025, 1, 1));
}

#[test]
fn renaming_keeps_the_world_where_the_server_left_it() {
    // The folder is what a running server has open. A rename that
    // moved it would be the one edit to a save that could lose one.
    let dir = TempDir::new("rename");
    let mut worlds = Worlds::load(dir.path());
    worlds.create("Before", 7, Preset::Normal).unwrap();
    let path = worlds.list()[0].directory.clone();

    worlds.rename(0, "  После  ").unwrap();
    assert_eq!(worlds.list()[0].name, "После");
    assert_eq!(worlds.list()[0].directory, path);

    let reloaded = Worlds::load(dir.path());
    assert_eq!(reloaded.list()[0].name, "После");
    assert_eq!(reloaded.list()[0].seed, Some(7), "the rename rewrote the seed");
}

#[test]
fn an_empty_rename_is_refused_and_changes_nothing() {
    let dir = TempDir::new("rename-empty");
    let mut worlds = Worlds::load(dir.path());
    worlds.create("Keep", 1, Preset::Normal).unwrap();
    assert!(worlds.rename(0, "   ").is_err());
    assert_eq!(worlds.list()[0].name, "Keep");
}

#[test]
fn a_copy_is_the_same_world_in_a_folder_of_its_own() {
    // The insurance: everything about the world has to survive, or
    // the backup is a different world with the same name in it.
    let dir = TempDir::new("copy");
    let mut worlds = Worlds::load(dir.path());
    worlds.create_at("Mine", 4242, Preset::Test, Zone::Tropics, Scale::Earth, PlanetSize::default()).unwrap();
    let source = worlds.list()[0].directory.clone();
    std::fs::write(source.join("edits.bin"), vec![9u8; 64]).unwrap();
    std::fs::write(source.join("clock.txt"), "40.25\n").unwrap();

    let at = worlds.copy(0, "Mine (backup)").unwrap();
    let copy = worlds.list()[at].clone();
    assert_ne!(copy.directory, source, "the copy shares the original's folder");
    assert_eq!(copy.seed, Some(4242));
    assert_eq!(copy.preset, Preset::Test);
    assert_eq!(copy.zone, Zone::Tropics);
    assert_eq!(copy.scale, Scale::Earth, "the copy moved to a different generator");
    assert_eq!(copy.day(), Some(41), "the backup opened at dawn of day one");
    assert_eq!(std::fs::read(copy.directory.join("edits.bin")).unwrap(), vec![9u8; 64]);

    // ...and it is still there on the next launch, under its own name.
    let reloaded = Worlds::load(dir.path());
    assert_eq!(reloaded.list().len(), 2);
    assert!(reloaded.list().iter().any(|w| w.name == "Mine (backup)"));
    assert!(reloaded.list().iter().any(|w| w.name == "Mine"));
}

#[test]
fn a_copy_does_not_jump_above_the_world_it_was_taken_from() {
    // A backup that sorted to the top of the list would be the row a
    // thumb lands on next time, which is how this feature could lose
    // somebody the world it was meant to protect.
    let dir = TempDir::new("copy-order");
    let mut worlds = Worlds::load(dir.path());
    worlds.create("Home", 1, Preset::Normal).unwrap();
    worlds.mark_played(0);
    let at = worlds.copy(0, "Home 2").unwrap();
    assert_eq!(at, 1);
    assert_eq!(worlds.list()[0].name, "Home");
}

#[test]
fn refreshing_the_facts_moves_no_row() {
    // The menu addresses worlds by index. A refresh that re-sorted
    // would aim DELETE at a world the player is not looking at.
    let dir = TempDir::new("refresh");
    let mut worlds = Worlds::load(dir.path());
    worlds.create("First", 1, Preset::Normal).unwrap();
    worlds.create("Second", 2, Preset::Normal).unwrap();
    let order: Vec<String> = worlds.list().iter().map(|w| w.name.clone()).collect();

    let path = worlds.list()[1].directory.clone();
    std::fs::write(path.join("clock.txt"), "12.0\n").unwrap();
    worlds.mark_played(0);
    worlds.refresh_facts();

    assert_eq!(
        worlds.list().iter().map(|w| w.name.clone()).collect::<Vec<_>>(),
        order,
        "a refresh reordered the list under the selection"
    );
    assert_eq!(worlds.list()[1].day(), Some(13));
}

#[test]
fn a_new_world_has_its_commands_off_and_one_from_before_the_switch_keeps_them() {
    // «Команды и тестирование»: off for what is made now, so survival is
    // not one `/give` away -- and on for a world.toml that never said,
    // because its player used `/time` in it yesterday and would find it
    // refused today with nothing on the screen to say why.
    let dir = TempDir::new("commands");
    let mut worlds = Worlds::load(dir.path());
    let made = worlds.create("Fresh", 1, Preset::Normal).unwrap();
    assert!(!worlds.get(made).unwrap().commands);
    let old = dir.path().join("old");
    std::fs::create_dir_all(&old).unwrap();
    std::fs::write(old.join(META), "name = \"Old\"
seed = 3
preset = \"normal\"
last_played = 0
").unwrap();
    let reloaded = Worlds::load(dir.path());
    let by_name = |name: &str| reloaded.list().iter().find(|w| w.name == name).unwrap().commands;
    assert!(!by_name("Fresh"));
    assert!(by_name("Old"));
}

#[test]
fn the_commands_switch_survives_a_reload_and_every_other_rewrite_of_world_toml() {
    let dir = TempDir::new("commands-kept");
    let mut worlds = Worlds::load(dir.path());
    let index = worlds.create("Mine", 1, Preset::Normal).unwrap();
    worlds.set_commands(index, true).unwrap();
    // Each of these writes world.toml whole; any one that forgot the
    // field would quietly switch the commands back off.
    worlds.mark_played(index);
    worlds.rename(index, "Still mine").unwrap();
    worlds.set_ground_events(index, Frequency::Off).unwrap();
    assert!(Worlds::load(dir.path()).list()[0].commands);
    worlds.set_commands(index, false).unwrap();
    assert!(!Worlds::load(dir.path()).list()[0].commands);
}

/// The recipe book and the give page are kept by every world that never
/// said -- old ones, new ones -- and a world's choice survives a reload and
/// every other rewrite of world.toml, the commands' test's reason.
#[test]
fn the_book_and_the_give_page_are_kept_unless_a_world_says_otherwise_and_its_word_survives_a_reload() {
    use crate::ui::journal::Pages;
    let dir = TempDir::new("pages");
    let mut worlds = Worlds::load(dir.path());
    let index = worlds.create("Mine", 1, Preset::Normal).unwrap();
    assert_eq!(worlds.get(index).unwrap().pages, Pages::default());
    let old = dir.path().join("old");
    std::fs::create_dir_all(&old).unwrap();
    std::fs::write(old.join(META), "name = \"Old\"
seed = 3
last_played = 0
").unwrap();
    let reloaded = Worlds::load(dir.path());
    let old = reloaded.list().iter().find(|w| w.name == "Old").unwrap();
    assert_eq!(old.pages, Pages { recipes: true, give: true }, "a world from before the switches lost a page");

    let index = Worlds::load(dir.path()).list().iter().position(|w| w.name == "Mine").unwrap();
    let mut worlds = Worlds::load(dir.path());
    let without = Pages { recipes: false, give: false };
    worlds.set_pages(index, without).unwrap();
    worlds.mark_played(index);
    let index = worlds.list().iter().position(|w| w.name == "Mine").unwrap();
    worlds.rename(index, "Still mine").unwrap();
    worlds.set_commands(index, true).unwrap();
    worlds.set_ground_events(index, Frequency::Off).unwrap();
    let reloaded = Worlds::load(dir.path());
    assert_eq!(reloaded.list().iter().find(|w| w.name == "Still mine").unwrap().pages, without);
}

/// "Мир-копия не нашёлся": a world copied for a photograph keeps the
/// original's `world.toml`, name and all, so `PRIMITIVE_AUTOSTART=<folder>`
/// found nothing, and the name found the original. The folder is asked
/// first, the name after it.
#[test]
fn autostart_finds_a_copied_world_by_its_folder_and_a_world_by_its_name() {
    let dir = TempDir::new("autostart");
    let mut worlds = Worlds::load(dir.path());
    worlds.create("My World", 4242, Preset::Normal).unwrap();
    let original = Worlds::load(dir.path()).list()[0].directory.clone();
    let copy = dir.path().join("winter-test");
    std::fs::create_dir_all(&copy).unwrap();
    std::fs::copy(original.join("world.toml"), copy.join("world.toml")).unwrap();

    let worlds = Worlds::load(dir.path());
    assert_eq!(worlds.list().len(), 2, "the copy is a world of its own");
    let found = |wanted: &str| worlds.find_for_autostart(wanted).map(|i| worlds.list()[i].directory.clone());
    assert_eq!(found("winter-test"), Some(copy.clone()), "the copy by its folder");
    assert_eq!(found(" WINTER-TEST "), Some(copy), "the folder, ignoring case and spaces");
    assert!(found("my world").is_some(), "a world by the name the list shows");
    assert_eq!(found("no such world"), None);
}

/// **The globe that forms behind a load is drawn in the world's own
/// edition**, read off the server's origin file: a third line naming it,
/// none for the first edition, and a line further down still found -- the
/// file is to grow a seam.
#[test]
fn a_saved_planets_edition_is_read_off_its_origin_file_whatever_follows_it() {
    use primitive_shared::worldgen::Edition;
    let dir = TempDir::new("edition");
    let origin = dir.path().join(primitive_server::logic::world::ORIGIN_FILE);
    std::fs::write(&origin, "0 -1024 45\n").unwrap();
    assert_eq!(edition_of(dir.path()), Edition::Waves, "no edition line is the first edition");
    std::fs::write(&origin, "0 -1024 45\n12.5 -40.25\nedition globe\n").unwrap();
    assert_eq!(edition_of(dir.path()), Edition::Globe);
    std::fs::write(&origin, "0 -1024 45\n\nedition catchments\nseam 1 2 3\n").unwrap();
    assert_eq!(edition_of(dir.path()), Edition::Catchments);
    std::fs::remove_file(&origin).unwrap();
    assert_eq!(edition_of(dir.path()), Edition::for_new_worlds(), "a world never started is made now");
}

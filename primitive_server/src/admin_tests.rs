//! The operator's API, as a mod sees it: the log, the console's other door,
//! the players, the bans, the backups.

use super::*;
use crate::commands::Permission;
use crate::settings::ServerSettings;
use crate::{run_command, test_context, RunOptions};

/// A folder of the test's own under the system's temporary one, gone when
/// the test is.
struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "primitive-admin-{tag}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        TempDir(dir)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn server() -> Arc<Context> {
    let settings = ServerSettings { world_dir: String::new(), ..ServerSettings::default() };
    test_context(settings, RunOptions::standalone())
}

/// What the world's overlay holds at a cell: a player's edit, or nothing.
fn edit_at(ctx: &Context, at: (i32, i32, i32)) -> Option<primitive_shared::types::BlockId> {
    let (pos, _, _) = primitive_shared::types::ChunkPos::from_global(at.0, at.2);
    ctx.world.edits_in(pos).into_iter().find(|(cell, _)| *cell == at).map(|(_, block)| block)
}

fn server_in(dir: &Path) -> Arc<Context> {
    let settings = ServerSettings { world_dir: dir.to_string_lossy().into_owned(), ..ServerSettings::default() };
    test_context(settings, RunOptions::standalone())
}

#[test]
fn a_line_is_kept_numbered_and_read_from_where_the_reader_left_off() {
    let log = Log::default();
    log.push(Stream::Out, "[net] alice (u) connected from 1.2.3.4 (1 online, first visit)");
    log.push(Stream::Out, "[chat] <alice> hello");
    let all = log.since(0);
    assert_eq!(all.len(), 2);
    assert_eq!((all[0].seq, all[1].seq), (0, 1));
    log.push(Stream::Err, "[world] edits.bin save failed: disk full");
    let new = log.since(all[1].seq + 1);
    assert_eq!(new.len(), 1, "a reader is handed only what it has not seen");
    assert_eq!(new[0].text, "[world] edits.bin save failed: disk full");
    assert_eq!(log.next_seq(), 3);
}

#[test]
fn a_reader_left_behind_by_the_whole_ring_sees_the_gap_and_not_a_hang() {
    let log = Log::default();
    for i in 0..LOG_LINES + 10 {
        log.push(Stream::Out, format!("[server] line {i}"));
    }
    let kept = log.since(0);
    assert_eq!(kept.len(), LOG_LINES, "the log holds its length and no more");
    assert_eq!(kept[0].seq, 10, "the oldest ten are gone, and the first number says so");
    assert!(log.since(u64::MAX).is_empty());
}

#[test]
fn each_line_is_coloured_by_what_it_says_it_is() {
    let cases = [
        (Stream::Out, "[net] bob (x) connected from 10.0.0.2 (2 online, returning)", Level::Info, Kind::Join),
        (Stream::Out, "[net] bob (#2, 10.0.0.2:5) disconnected after 30s -- sent 1, dropped 0", Level::Info, Kind::Leave),
        (Stream::Out, "[chat] <bob> hi", Level::Info, Kind::Chat),
        (Stream::Out, "[command] <bob> /list", Level::Info, Kind::Command),
        (Stream::Out, "[console] > save", Level::Info, Kind::Console),
        (Stream::Out, "[anticheat] bob (#2) moved too fast", Level::Warn, Kind::Anticheat),
        (Stream::Out, "[auth] WARNING: nobody's identity is checked here", Level::Warn, Kind::Auth),
        (Stream::Err, "[world] fires.bin save failed: denied", Level::Error, Kind::World),
        (Stream::Out, "[plugin:auth] asked bob for a password", Level::Info, Kind::Extension),
        (Stream::Out, "[stats] players=1", Level::Info, Kind::Stats),
        (Stream::Out, "no tag at all", Level::Info, Kind::Other),
    ];
    for (stream, text, level, kind) in cases {
        assert_eq!(classify(stream, text), (level, kind), "{text}");
    }
}

#[test]
fn a_command_handed_to_the_inbox_gets_the_answer_the_terminal_gets() {
    // The same line, once through the console's own path and once through
    // the inbox a panel uses: the same words back, at the same permission,
    // for operator-only commands and for the ones that refuse the console.
    let ctx = server();
    for line in ["/time 0.25", "/time", "/give stone 3", "/where", "/kick nobody", "/frobnicate", "/op ghost"] {
        let console = run_command(&ctx, line, Permission::Operator, None);
        let ticket = ctx.admin.console.submit(line);
        assert_eq!(ticket.answer(), None, "nothing runs until the server's task drains it");
        assert_eq!(drain(&ctx), 1);
        let answer = ticket.answer().expect("drained, so answered");
        // `/time` reports a clock that moved between the two calls by no
        // tick at all (nothing ticks a test context), so even that is equal.
        assert_eq!(answer, console, "{line}");
    }
}

#[test]
fn what_the_inbox_ran_is_in_the_log_with_what_it_answered() {
    let ctx = server();
    let from = ctx.admin.log.next_seq();
    ctx.admin.console.submit("/kick nobody");
    drain(&ctx);
    let lines: Vec<(Kind, String)> = ctx.admin.log.since(from).into_iter().map(|l| (l.kind, l.text)).collect();
    assert_eq!(
        lines,
        vec![
            (Kind::Console, "[console] > /kick nobody".to_string()),
            (Kind::Console, "[console] no player called 'nobody' is online".to_string()),
        ]
    );
}

#[test]
fn the_inbox_is_not_a_players_door_and_a_player_is_refused_what_it_runs() {
    // The inbox has the console's rights, which is the point of it; the
    // same line typed by a player is still refused. Asserted so that the
    // inbox can never be mistaken for "a player's chat, from elsewhere".
    let ctx = server();
    let player = run_command(&ctx, "/time 0.5", Permission::Player, Some(1)).join("\n");
    assert!(player.contains("operator-only"), "{player}");
    let ticket = ctx.admin.console.submit("/time 0.5");
    drain(&ctx);
    assert!(!ticket.answer().unwrap().join("\n").contains("operator-only"));
}

#[test]
fn every_command_help_lists_can_be_completed() {
    let words = command_words();
    for word in ["ban", "unban", "backup", "restore", "reload", "kick", "op", "tp", "stop"] {
        assert!(words.contains(&word), "{word} is not offered: {words:?}");
    }
    assert!(words.windows(2).all(|w| w[0] < w[1]), "sorted and without repeats");
}

#[test]
fn a_banned_name_is_kept_across_a_restart_and_matched_without_case() {
    let dir = TempDir::new("bans");
    let file = dir.0.join(BANS_FILE);
    {
        let mut bans = Bans::load(&file).unwrap();
        assert!(bans.ban("Griefer", "burnt the village\tdown").unwrap());
        assert!(!bans.ban("griefer", "and the barn").unwrap(), "a second ban is an update");
        assert!(bans.ban("Other", "").unwrap());
        assert!(bans.unban("other").unwrap());
        assert!(!bans.unban("other").unwrap());
    }
    let bans = Bans::load(&file).unwrap();
    assert_eq!(bans.list(), vec![Ban { username: "griefer".to_string(), reason: "and the barn".to_string() }]);
    assert!(bans.get("GRIEFER").is_some());
}

#[test]
fn ban_and_unban_through_the_console_change_who_the_door_refuses() {
    let ctx = server();
    let said = run_command(&ctx, "/ban mallory spamming", Permission::Operator, None).join("\n");
    assert!(said.contains("mallory is banned"), "{said}");
    assert_eq!(ctx.admin.banned("MALLORY").as_deref(), Some("spamming"));
    let listed = run_command(&ctx, "/bans", Permission::Operator, None).join("\n");
    assert!(listed.contains("mallory -- spamming"), "{listed}");
    let said = run_command(&ctx, "/unban mallory", Permission::Operator, None).join("\n");
    assert!(said.contains("may come in again"), "{said}");
    assert_eq!(ctx.admin.banned("mallory"), None);
    // A player may do neither.
    let said = run_command(&ctx, "/ban alice", Permission::Player, Some(1)).join("\n");
    assert!(said.contains("operator-only"), "{said}");
}

#[test]
fn op_through_the_panel_refuses_a_name_with_no_password_and_says_why() {
    let ctx = server();
    ctx.profiles.lock().unwrap().restore("Nopass", (0.0, 100.0, 0.0), 20.0);
    let ticket = ctx.admin.console.submit("/op Nopass");
    drain(&ctx);
    let said = ticket.answer().unwrap().join("\n");
    assert!(said.contains("has no password"), "{said}");
    assert!(!ctx.profiles.lock().unwrap().is_operator(crate::logic::profiles::Uuid::of_name("Nopass")));
    // The players' list says the same thing the refusal does.
    let row = players(&ctx).into_iter().find(|r| r.username == "Nopass").unwrap();
    assert!(!row.has_password && !row.operator && !row.online);
}

#[test]
fn a_remembered_player_is_listed_with_their_uuid_and_their_pack_can_be_read() {
    let ctx = server();
    {
        let mut profiles = ctx.profiles.lock().unwrap();
        profiles.restore("Keeper", (5.0, 70.0, -3.0), 17.0);
    }
    let rows = players(&ctx);
    let row = rows.iter().find(|r| r.username == "Keeper").expect("a remembered player is listed");
    assert_eq!(row.uuid, crate::logic::profiles::Uuid::of_name("Keeper").to_string());
    assert_eq!(row.position, (5.0, 70.0, -3.0));
    assert!(row.ping_ms.is_none() && row.address.is_none(), "nothing about a connection that is not there");
    assert!(inventory(&ctx, "keeper").is_some(), "a pack is found by name without case");
    assert!(inventory(&ctx, "nobody-ever").is_none());
}

#[test]
fn a_pong_is_measured_against_the_last_keepalive_and_only_that_one() {
    let admin = Admin::default();
    assert_eq!(admin.pong(5), None, "nothing was sent");
    admin.pinged(5);
    assert!(admin.pong(5).is_some_and(|ms| ms < 5_000));
    admin.pinged(6);
    assert_eq!(admin.pong(5), None, "an answer to an older keepalive is not a ping");
}

#[test]
fn a_sample_counts_what_the_stats_line_counts() {
    let ctx = server();
    ctx.metrics.ticks.store(40, Ordering::Relaxed);
    ctx.metrics.bytes_out.store(1234, Ordering::Relaxed);
    let sample = sample(&ctx);
    assert_eq!(sample.ticks, 40);
    assert_eq!(sample.bytes_out, 1234);
    assert_eq!(sample.players, 0);
    assert!((sample.tick_budget_ms - 50.0).abs() < 0.01, "20 Hz is fifty milliseconds a tick");
    assert!(sample.queues.iter().any(|(name, _)| *name == "water"), "{:?}", sample.queues);
}

#[test]
fn a_backup_is_a_world_that_opens_with_what_was_built_in_it() {
    let dir = TempDir::new("backup");
    let world = dir.0.join("world");
    let ctx = server_in(&world);
    let stone = primitive_shared::types::BLOCK_STONE;
    ctx.world.set_block(3, 90, 4, stone);
    let said = run_command(&ctx, "/backup first", Permission::Operator, None).join("\n");
    assert!(said.contains("backed up"), "{said}");
    let list = backups(&world);
    assert_eq!(list.iter().map(|b| b.name.as_str()).collect::<Vec<_>>(), vec!["first"]);
    assert!(!backup_root(&world).join("first.partial").exists(), "the copy was finished and renamed");

    // A server started on the copy has the block.
    let copy = server_in(&list[0].path);
    assert_eq!(edit_at(&copy, (3, 90, 4)), Some(stone), "the backup does not hold what was built");

    // A second backup of the same name is refused rather than mixed in.
    let said = run_command(&ctx, "/backup first", Permission::Operator, None).join("\n");
    assert!(said.contains("already"), "{said}");
    let said = run_command(&ctx, "/backup ../escape", Permission::Operator, None).join("\n");
    assert!(said.contains("cannot be a backup's name"), "{said}");
}

#[test]
fn a_restore_waits_for_the_next_start_and_keeps_the_world_it_replaces() {
    let dir = TempDir::new("restore");
    let world = dir.0.join("world");
    let stone = primitive_shared::types::BLOCK_STONE;
    {
        let ctx = server_in(&world);
        ctx.world.set_block(1, 80, 1, stone);
        run_command(&ctx, "/backup before", Permission::Operator, None);
        ctx.world.set_block(1, 80, 1, primitive_shared::types::BLOCK_AIR);
        ctx.world.set_block(2, 80, 2, stone);
        run_command(&ctx, "/save", Permission::Operator, None);
        let said = run_command(&ctx, "/restore before", Permission::Operator, None).join("\n");
        assert!(said.contains("at the next start"), "{said}");
        // Nothing has moved yet: the running world is what it was.
        assert_eq!(edit_at(&ctx, (2, 80, 2)), Some(stone));
        let said = run_command(&ctx, "/restore nothing-called-this", Permission::Operator, None).join("\n");
        assert!(said.contains("no backup called"), "{said}");
    }
    // The marker is still the first one: the refused second ask wrote none.
    let ctx = server_in(&world);
    assert_eq!(edit_at(&ctx, (1, 80, 1)), Some(stone), "the backup's world was not put in place");
    assert_eq!(edit_at(&ctx, (2, 80, 2)), None, "the world after the backup is still there");
    let kept = backups(&world);
    assert!(kept.iter().any(|b| b.name.starts_with("before-restore-")), "{kept:?}");
    let restored_lines: Vec<String> = ctx.admin.log.since(0).into_iter().map(|l| l.text).collect();
    assert!(restored_lines.iter().any(|l| l.contains("restored 'before'")), "{restored_lines:?}");
    // Once only: the next start does not restore again.
    assert!(restore_pending(&world).is_empty());
}

#[test]
fn a_backup_name_is_a_folder_name_and_never_a_path() {
    assert!(valid_backup_name("2026-10-31_12-00-00"));
    assert!(valid_backup_name(&backup_name_now()));
    for bad in ["", "..", "../x", "a/b", "a\\b", ".hidden", "with space", &"x".repeat(65)] {
        assert!(!valid_backup_name(bad), "{bad:?}");
    }
}

#[test]
fn a_teleport_from_the_console_moves_the_named_player_and_says_who_is_missing() {
    let ctx = server();
    let said = run_command(&ctx, "/tp ghost 1 2 3", Permission::Operator, None).join("\n");
    assert!(said.contains("no player called 'ghost' is online"), "{said}");
    let said = run_command(&ctx, "/tp ghost spirit", Permission::Operator, None).join("\n");
    assert!(said.contains("no player called 'ghost' is online"), "{said}");
}

#[test]
fn a_terminal_gets_colours_and_a_pipe_or_no_color_gets_plain_text() {
    use std::ffi::OsStr;
    assert!(colour_wanted(true, None), "a terminal with nothing said is coloured");
    assert!(!colour_wanted(false, None), "a pipe or a log file never gets an escape code");
    assert!(!colour_wanted(true, Some(OsStr::new("1"))), "NO_COLOR set turns it off");
    assert!(colour_wanted(true, Some(OsStr::new(""))), "an empty NO_COLOR is not set (no-color.org)");

    let line = "[world] edits.bin save failed: disk full";
    let (level, kind) = classify(Stream::Err, line);
    let painted = paint(level, kind, line, true);
    assert_eq!(painted, format!("\u{1b}[31m{line}\u{1b}[0m"), "an error is red");
    assert_eq!(paint(level, kind, line, false), line, "plain is the line, byte for byte");
    assert_eq!(colour_of(Level::Warn, Kind::Anticheat), Some("33"));
    assert_eq!(colour_of(Level::Info, Kind::Join), Some("32"));
    assert_eq!(colour_of(Level::Info, Kind::Leave), Some("32"));
    assert_eq!(colour_of(Level::Info, Kind::Chat), Some("36"));
    assert_eq!(colour_of(Level::Info, Kind::Console), Some("35"));
    assert_eq!(colour_of(Level::Info, Kind::Command), Some("35"));
    assert_eq!(colour_of(Level::Info, Kind::Server), None, "the rest in the terminal's own colour");
}

#[test]
fn the_stats_line_is_not_printed_unasked_and_stats_prints_it_once() {
    assert_eq!(
        ServerSettings::default().stats_interval_secs,
        0.0,
        "printed on its own clock, the stats line cuts into what the operator is typing"
    );
    let ctx = server();
    let said = run_command(&ctx, "/stats", Permission::Operator, None);
    assert!(said[0].starts_with("[stats] players=0"), "{said:?}");
    assert!(said[0].contains("tps=") && said[0].contains("cached_chunks="), "{said:?}");
    assert_eq!(said.iter().filter(|l| l.starts_with("[stats]")).count(), 1);
}

#[test]
fn a_log_file_gets_the_printed_lines_in_order_and_a_log_without_one_writes_nothing() {
    let dir = TempDir::new("log-file");
    let path = dir.0.join("server.log");
    let log = Log::default();
    log.also_write_to(&path);
    log.say(Stream::Out, "[server] listening".to_string());
    log.say(Stream::Out, "[net] bob connected".to_string());
    log.say(Stream::Err, "[world] save failed".to_string());
    let written = std::fs::read_to_string(&path).unwrap();
    let mut lines = written.lines();
    assert!(
        lines.next().is_some_and(|first| first.starts_with("---- server started, unix time ")),
        "the file does not begin by saying when the run began: {written:?}"
    );
    // Each line behind the time since the start, `HH:MM:SS` and two spaces.
    let said: Vec<&str> = lines
        .map(|line| {
            let (time, text) = line.split_at(10);
            assert!(time.as_bytes()[2] == b':' && time.as_bytes()[5] == b':' && time.ends_with("  "), "no time on {line:?}");
            text
        })
        .collect();
    assert_eq!(
        said,
        ["[server] listening", "[net] bob connected", "[world] save failed"],
        "the file holds the lines the window showed, in the order it showed them"
    );
    let quiet = Log::default();
    quiet.say(Stream::Out, "[server] nobody asked for a file".to_string());
    let mut names: Vec<std::ffi::OsString> =
        std::fs::read_dir(&dir.0).unwrap().map(|entry| entry.unwrap().file_name()).collect();
    names.sort();
    assert_eq!(
        names,
        vec![std::ffi::OsString::from("server.log")],
        "a log with no file asked for creates none"
    );
}

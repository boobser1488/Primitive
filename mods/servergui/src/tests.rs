//! The panel, headless: every rule through the panel's own methods, every
//! page drawn by egui without a window, and the mod in a real server on a
//! machine with "no display" -- which, under `cfg(test)`, is every machine
//! (`window::preflight`). No test here opens a window.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use primitive_server::admin::{self, BackupInfo, Inbox, LogLine, PlayerRow, Sample, SlotRow, Stream, Ticket};
use primitive_server::settings::ServerSettings;
use primitive_server::{RunOptions, Context};
use primitive_shared::protocol::{ExtensionInfo, ExtensionKind, ExtensionList};

use crate::panel::console::Console;
use crate::panel::files::{highlight, Editors, Language, Token};
use crate::panel::players::{why_not_op, Action, PlayersPanel};
use crate::panel::settings::SettingsPanel;
use crate::panel::stats::{Series, Stats};
use crate::panel::{Panel, Tab};
use crate::source::{RustModRow, Source};

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "servergui-{tag}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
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

/// A server made of canned answers, which remembers every line it was sent.
struct Fake {
    dir: PathBuf,
    log: admin::Log,
    inbox: Inbox,
    sent: RefCell<Vec<String>>,
    players: Vec<PlayerRow>,
    sample: RefCell<Sample>,
}

fn row(name: &str, online: bool, operator: bool, has_password: bool) -> PlayerRow {
    PlayerRow {
        username: name.to_string(),
        uuid: primitive_server::logic::profiles::Uuid::of_name(name).to_string(),
        online,
        id: online.then_some(1),
        position: (120.5, 71.0, -340.25),
        health: 17.0,
        ping_ms: online.then_some(42),
        address: online.then(|| "192.168.1.20".to_string()),
        operator,
        proven: online && has_password,
        has_password,
        banned: false,
    }
}

impl Fake {
    fn new(dir: &Path) -> Fake {
        let log = admin::Log::default();
        for line in [
            "[server] \"Primitive\" listening on 0.0.0.0:7878 | seed 1337 | tick 20 Hz",
            "[plugins] loaded plugin 'auth'",
            "[net] Ольга (1f..) connected from 192.168.1.20 (1 online, returning)",
            "[chat] <Ольга> всем привет",
            "[command] <Ольга> /list",
            "[anticheat] Bob (#2) moved too fast",
            "[world] autosaved 12 block edit(s)",
            "[net] Bob (#2, 10.0.0.7:5100) disconnected after 310s -- sent 9000, dropped 0",
            "[console] > save",
            "[console] saved 12 block edit(s), 3 chest(s), 1 fire(s)",
        ] {
            log.push(Stream::Out, line);
        }
        log.push(Stream::Err, "[world] fires.bin save failed: access denied");
        Fake {
            dir: dir.to_path_buf(),
            log,
            inbox: Inbox::default(),
            sent: RefCell::new(Vec::new()),
            players: vec![row("Ольга", true, true, true), row("Bob", true, false, false), row("Keeper", false, false, true)],
            sample: RefCell::new(Sample { tick_budget_ms: 50.0, ..Sample::default() }),
        }
    }

    fn sent(&self) -> Vec<String> {
        self.sent.borrow().clone()
    }
}

impl Source for Fake {
    fn log_since(&self, cursor: u64) -> Vec<LogLine> {
        self.log.since(cursor)
    }
    fn submit(&self, line: &str) -> Ticket {
        self.sent.borrow_mut().push(line.to_string());
        self.inbox.submit(line)
    }
    fn players(&self) -> Vec<PlayerRow> {
        self.players.clone()
    }
    fn inventory(&self, username: &str) -> Option<Vec<SlotRow>> {
        (username == "Ольга").then(|| {
            vec![
                SlotRow { slot: 0, name: "flint_axe", count: 1, damage: 12 },
                SlotRow { slot: 1, name: "pebble", count: 23, damage: 0 },
                SlotRow { slot: 4, name: "bread", count: 2, damage: 0 },
            ]
        })
    }
    fn sample(&self) -> Sample {
        let mut s = self.sample.borrow_mut();
        s.secs += 1.0;
        s.ticks += 20;
        s.tick_busy_micros += 20 * 3_100;
        s.players = 2;
        s.loaded_chunks = 420 + (s.secs as usize % 7) * 3;
        s.animals = 35;
        s.items = 6;
        s.bytes_in += 4_000;
        s.bytes_out += 90_000;
        s.queues = vec![("water", (s.secs as usize * 13) % 40)];
        s.clone()
    }
    fn extensions(&self) -> ExtensionList {
        let item = |kind, name: &str, enabled| ExtensionInfo {
            kind,
            name: name.to_string(),
            version: "1.0".to_string(),
            description: String::new(),
            authors: Vec::new(),
            enabled,
            reason: if enabled { String::new() } else { "disabled".to_string() },
            built_for: None,
            settings: Vec::new(),
        };
        ExtensionList {
            native_api: Some((1, 4)),
            scripts_supported: true,
            items: vec![item(ExtensionKind::Script, "auth", true), item(ExtensionKind::Script, "welcome", true), item(ExtensionKind::Native, "greeter", false)],
        }
    }
    fn rust_mods(&self) -> Vec<RustModRow> {
        vec![RustModRow { name: "servergui".into(), version: "1.0.0".into(), side: "Server".into() }]
    }
    fn settings(&self) -> ServerSettings {
        ServerSettings::default()
    }
    fn settings_path(&self) -> PathBuf {
        self.dir.join("server_settings.toml")
    }
    fn world_dir(&self) -> Option<PathBuf> {
        Some(self.dir.join("world"))
    }
    fn plugin_dir(&self) -> PathBuf {
        self.dir.join("plugins")
    }
    fn backups(&self) -> Vec<BackupInfo> {
        vec![BackupInfo { name: "2026-10-31_12-00-00".into(), path: self.dir.join("b"), made: std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() - 7_200, bytes: 3 << 20 }]
    }
    fn stopping(&self) -> bool {
        false
    }
    fn server_name(&self) -> String {
        "Primitive".to_string()
    }
}

fn plugin(dir: &Path, folder: &str, name: &str, script: &str) {
    let folder = dir.join("plugins").join(folder);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("plugin.toml"), format!("name = \"{name}\"\nversion = \"1.0\"\n")).unwrap();
    std::fs::write(folder.join("main.rhai"), script).unwrap();
}

// ------------------------------------------------------------- console

#[test]
fn the_console_shows_what_the_filters_and_the_search_let_through() {
    let dir = TempDir::new("filters");
    let fake = Fake::new(&dir.0);
    let mut c = Console::default();
    c.pull(&fake);
    assert_eq!(c.visible().len(), 11);
    c.toggle_kind(admin::Kind::Chat);
    assert!(c.visible().iter().all(|l| l.kind != admin::Kind::Chat));
    c.min_level = admin::Level::Warn;
    let texts: Vec<_> = c.visible().iter().map(|l| l.text.clone()).collect();
    assert_eq!(texts.len(), 2, "{texts:?}");
    c.min_level = admin::Level::Info;
    c.search = "BOB".to_string();
    assert_eq!(c.visible().len(), 2, "searched without case");
    // A second read takes only what is new.
    fake.log.push(Stream::Out, "[chat] <Bob> later");
    c.pull(&fake);
    assert_eq!(c.lines.len(), 12);
    assert_eq!(c.missed, 0);
}

#[test]
fn up_and_down_walk_the_history_and_come_back_to_the_line_being_typed() {
    let dir = TempDir::new("history");
    let fake = Fake::new(&dir.0);
    let mut c = Console::default();
    for line in ["/list", "/save", "/save", "/time"] {
        c.input = line.to_string();
        c.submit(&fake);
    }
    assert_eq!(c.history(), ["/list", "/save", "/time"], "the same line twice running is one entry");
    assert_eq!(fake.sent(), vec!["/list", "/save", "/save", "/time"], "every Enter is sent");
    c.input = "/ki".to_string();
    c.history_back();
    assert_eq!(c.input, "/time");
    c.history_back();
    c.history_back();
    c.history_back();
    assert_eq!(c.input, "/list", "the oldest is as far as it goes");
    c.history_forward();
    assert_eq!(c.input, "/save");
    c.history_forward();
    c.history_forward();
    assert_eq!(c.input, "/ki", "past the newest is the line that was being typed");
    c.input = "   ".to_string();
    assert_eq!(c.submit(&fake), None, "an empty line sends nothing");
}

#[test]
fn tab_completes_a_command_then_a_players_name_and_a_second_tab_offers_the_next() {
    let words = admin::command_words();
    let players = vec!["alice".to_string(), "Adam".to_string(), "bob".to_string()];
    let mut c = Console::default();
    c.input = "/ki".to_string();
    c.complete(&words, &players);
    assert_eq!(c.input, "/kick ");
    c.input.push('a');
    c.complete(&words, &players);
    assert_eq!(c.input, "/kick Adam", "two names start so: the first, by name");
    c.complete(&words, &players);
    assert_eq!(c.input, "/kick alice");
    c.complete(&words, &players);
    assert_eq!(c.input, "/kick Adam", "round again");
    c.input = "op B".to_string();
    c.complete(&words, &players);
    assert_eq!(c.input, "op bob ", "matched without case, put in as spelt");
    c.input = "/zz".to_string();
    c.complete(&words, &players);
    assert_eq!(c.input, "/zz", "no match changes nothing");
}

#[test]
fn a_line_typed_into_the_panel_gets_the_answer_the_servers_own_console_gets() {
    let settings = ServerSettings { world_dir: String::new(), ..ServerSettings::default() };
    let ctx = primitive_server::test_context(settings, RunOptions::standalone());
    let mut c = Console::default();
    for line in ["/time 0.75", "/kick nobody", "/op nobody-at-all", "/give stone 1"] {
        let console = primitive_server::run_command(&ctx, line, primitive_server::commands::Permission::Operator, None);
        c.input = line.to_string();
        let from = ctx.admin.log.next_seq();
        c.submit(&ctx);
        admin::drain(&ctx);
        let answered: Vec<String> = ctx
            .admin
            .log
            .since(from)
            .into_iter()
            .filter_map(|l| l.text.strip_prefix("[console] ").map(str::to_string))
            .filter(|t| !t.starts_with("> "))
            .collect();
        assert_eq!(answered, console, "{line}");
    }
}

// ------------------------------------------------------------- settings

#[test]
fn a_setting_the_server_would_not_use_is_refused_and_nothing_is_written() {
    let dir = TempDir::new("refused");
    let fake = Fake::new(&dir.0);
    std::fs::write(fake.settings_path(), "# mine\ntick_rate_hz = 20.0\n").unwrap();
    let mut s = SettingsPanel::load(&fake);
    let i = s.rows.iter().position(|r| r.field.key == "tick_rate_hz").unwrap();
    s.rows[i].edit = "500".to_string();
    let why = s.save(i).unwrap_err();
    assert!(why.contains("120"), "{why}");
    assert_eq!(s.rows[i].error.as_deref(), Some(why.as_str()));
    assert_eq!(std::fs::read_to_string(fake.settings_path()).unwrap(), "# mine\ntick_rate_hz = 20.0\n");
    s.rows[i].edit = "fast".to_string();
    assert!(s.save(i).is_err());
}

#[test]
fn save_writes_the_file_the_server_reads_and_marks_the_row_as_waiting_for_a_restart() {
    let dir = TempDir::new("save");
    let fake = Fake::new(&dir.0);
    std::fs::write(fake.settings_path(), "# mine\nmax_players = 256\n\n[anticheat]\nenabled = true\n").unwrap();
    let mut s = SettingsPanel::load(&fake);
    let i = s.rows.iter().position(|r| r.field.key == "max_players").unwrap();
    assert!(!s.rows[i].is_live(), "a restart setting");
    s.rows[i].edit = "12".to_string();
    assert!(s.rows[i].is_edited());
    s.save(i).unwrap();
    let text = std::fs::read_to_string(fake.settings_path()).unwrap();
    assert!(text.starts_with("# mine\nmax_players = 12\n"), "{text}");
    let back: ServerSettings = toml::from_str(&text).unwrap();
    assert_eq!(back.max_players, 12);
    assert!(s.rows[i].waits_for_restart(), "the server still runs with 256");
    assert!(fake.sent().is_empty(), "Save sends nothing to the server");
    // Apply is not a way round it.
    assert!(s.apply(i, &fake).unwrap_err().contains("restart"));
}

#[test]
fn apply_writes_the_file_and_changes_the_running_server_through_its_command() {
    let dir = TempDir::new("apply");
    let fake = Fake::new(&dir.0);
    let mut s = SettingsPanel::load(&fake);
    let i = s.rows.iter().position(|r| r.field.key == "ground_events").unwrap();
    assert!(s.rows[i].is_live());
    s.rows[i].edit = "\"lifelike\"".to_string();
    s.apply(i, &fake).unwrap();
    assert_eq!(fake.sent(), vec!["/events lifelike"]);
    let back: ServerSettings = toml::from_str(&std::fs::read_to_string(fake.settings_path()).unwrap()).unwrap();
    assert_eq!(back.ground_events, primitive_shared::upheaval::Frequency::Lifelike);
    assert!(!s.rows[i].waits_for_restart());
    s.rows[i].edit = "\"sometimes\"".to_string();
    assert!(s.apply(i, &fake).is_err(), "a frequency nobody wrote");
    assert_eq!(fake.sent().len(), 1, "a refused Apply sends nothing");
}

// ------------------------------------------------------------- players

#[test]
fn op_is_not_offered_for_a_name_with_no_password_and_the_panel_says_why() {
    let dir = TempDir::new("op");
    let fake = Fake::new(&dir.0);
    let mut p = PlayersPanel::default();
    p.refresh(&fake);
    p.selected = Some("Bob".to_string());
    let why = p.line_for(Action::Op).unwrap_err();
    assert!(why.contains("no password"), "{why}");
    assert_eq!(why_not_op(p.selected_row().unwrap()), Some(why.clone()));
    assert!(p.act(Action::Op, &fake).is_err());
    assert!(fake.sent().is_empty(), "nothing was sent for a refused op");
    p.selected = Some("Keeper".to_string());
    assert_eq!(p.line_for(Action::Op), Ok("/op Keeper".to_string()), "a password, so it goes to the server");
}

#[test]
fn each_player_action_is_the_console_line_an_operator_would_type() {
    let dir = TempDir::new("actions");
    let fake = Fake::new(&dir.0);
    let mut p = PlayersPanel::default();
    p.refresh(&fake);
    p.selected = Some("Bob".to_string());
    p.reason = "griefing".to_string();
    p.send_to = "Ольга".to_string();
    assert_eq!(p.line_for(Action::Kick), Ok("/kick Bob griefing".to_string()));
    assert_eq!(p.line_for(Action::Ban), Ok("/ban Bob griefing".to_string()));
    assert_eq!(p.line_for(Action::Unban), Ok("/unban Bob".to_string()));
    assert_eq!(p.line_for(Action::SendTo), Ok("/tp Bob Ольга".to_string()));
    assert_eq!(p.line_for(Action::Bring), Ok("/tp Ольга Bob".to_string()));
    p.selected = Some("Keeper".to_string());
    assert!(p.line_for(Action::Kick).is_err(), "nobody to kick offline");
    p.selected = Some("Ольга".to_string());
    p.open_inventory(&fake);
    let (who, slots) = p.inventory.clone().unwrap();
    assert_eq!((who.as_str(), slots.len()), ("Ольга", 3));
    for line in ["/ban Bob x", "/tp a b"] {
        assert!(primitive_server::commands::parse(line).is_ok(), "{line}");
    }
}

// ------------------------------------------------------------- stats

#[test]
fn two_samples_make_a_point_with_rates_and_the_series_keep_ten_minutes() {
    let dir = TempDir::new("stats");
    let fake = Fake::new(&dir.0);
    let mut stats = Stats::default();
    stats.push(fake.sample(), Some(64 << 20));
    assert!(stats.points.is_empty(), "one sample is no rate");
    stats.push(fake.sample(), Some(64 << 20));
    let p = *stats.latest().unwrap();
    assert!((p.tps - 20.0).abs() < 1e-3);
    assert!((p.tick_ms - 3.1).abs() < 1e-3);
    assert!((p.net_out_kbs - 90_000.0 / 1024.0).abs() < 1e-2);
    assert_eq!(p.memory_mb, Some(64.0));
    for _ in 0..700 {
        stats.push(fake.sample(), None);
    }
    assert_eq!(stats.points.len(), crate::panel::stats::POINTS);
    assert!(stats.series(Series::MemoryMb).len() < stats.series(Series::Tps).len(), "unmeasured memory is no point");
}

// ------------------------------------------------------------- files

#[test]
fn the_editors_list_the_settings_and_every_plugin_script_and_name_the_welcome() {
    let dir = TempDir::new("editors");
    let fake = Fake::new(&dir.0);
    plugin(&dir.0, "welcome", "welcome", "fn on_join(p) { broadcast(\"hi\"); }");
    plugin(&dir.0, "auth", "auth", "// auth\n");
    let e = Editors::scan(&fake);
    let labels: Vec<_> = e.files.iter().map(|f| f.label.clone()).collect();
    assert!(labels[0].starts_with("server settings"), "{labels:?}");
    assert!(labels.iter().any(|l| l == "welcome/main.rhai  -- the welcome message"), "{labels:?}");
    assert!(labels.iter().any(|l| l == "auth/main.rhai"), "{labels:?}");
}

#[test]
fn an_editor_refuses_to_save_a_settings_file_the_server_could_not_read() {
    let dir = TempDir::new("settings-text");
    let fake = Fake::new(&dir.0);
    std::fs::write(fake.settings_path(), "max_players = 4\n").unwrap();
    let mut e = Editors::scan(&fake);
    e.open(0).unwrap();
    e.text = "max_players = \"four\"\n".to_string();
    assert!(e.save().unwrap_err().contains("would not read"));
    assert_eq!(std::fs::read_to_string(fake.settings_path()).unwrap(), "max_players = 4\n");
    e.text = "max_players = 5\n".to_string();
    e.save().unwrap();
    assert!(!e.is_dirty());
    assert_eq!(std::fs::read_to_string(fake.settings_path()).unwrap(), "max_players = 5\n");
}

#[test]
fn a_saved_script_offers_its_plugins_reload_and_unsaved_work_is_never_dropped() {
    let dir = TempDir::new("script");
    let fake = Fake::new(&dir.0);
    plugin(&dir.0, "welcome", "welcome", "// old\n");
    let mut e = Editors::scan(&fake);
    let script = e.files.iter().position(|f| f.label.contains("main.rhai")).unwrap();
    e.open(script).unwrap();
    assert_eq!(e.plugin(), Some("welcome"));
    e.text = "// new\n".to_string();
    assert!(e.open(0).is_err(), "another file would drop the changes");
    e.save().unwrap();
    e.reload(&fake);
    assert_eq!(fake.sent(), vec!["/reload welcome"]);
    assert_eq!(std::fs::read_to_string(dir.0.join("plugins/welcome/main.rhai")).unwrap(), "// new\n");
    assert!(e.open(0).is_ok(), "saved, so free to move on");
}

#[test]
fn the_colours_know_comments_strings_numbers_and_keywords_and_cover_every_byte() {
    let rhai = "fn on_join(p) { // hello\n  let n = 42; broadcast(\"привет \\\"друг\\\"\"); }\n";
    let spans = highlight(rhai, Language::Rhai);
    let of = |needle: &str| spans.iter().find(|(r, _)| rhai[r.clone()].contains(needle)).map(|(_, t)| *t);
    assert_eq!(of("fn"), Some(Token::Keyword));
    assert_eq!(of("// hello"), Some(Token::Comment));
    assert_eq!(of("42"), Some(Token::Number));
    assert_eq!(of("привет"), Some(Token::String));
    let covered: usize = spans.iter().map(|(r, _)| r.len()).sum();
    assert_eq!(covered, rhai.len(), "a byte left out is a character the editor does not draw");
    let toml = "# note\n[anticheat]\nenabled = true\nmax_reach = 5.5\n";
    let spans = highlight(toml, Language::Toml);
    let of = |needle: &str| spans.iter().find(|(r, _)| toml[r.clone()].contains(needle)).map(|(_, t)| *t);
    assert_eq!(of("# note"), Some(Token::Comment));
    assert_eq!(of("[anticheat]"), Some(Token::Name));
    assert_eq!(of("enabled"), Some(Token::Name));
    assert_eq!(of("true"), Some(Token::Keyword));
    assert_eq!(of("5.5"), Some(Token::Number));
}

#[test]
fn backups_saves_restores_and_reloads_go_to_the_server_as_its_own_commands() {
    let dir = TempDir::new("world");
    let fake = Fake::new(&dir.0);
    let mut panel = Panel::new(&fake);
    panel.world.save(&fake);
    panel.world.backup(&fake);
    panel.world.name = "before-the-flood".to_string();
    panel.world.backup(&fake);
    panel.world.restore("2026-10-31_12-00-00", &fake);
    panel.extensions.reload("auth", &fake);
    assert_eq!(
        fake.sent(),
        vec!["/save", "/backup", "/backup before-the-flood", "/restore 2026-10-31_12-00-00", "/reload auth"]
    );
    for line in fake.sent() {
        assert!(primitive_server::commands::parse(&line).is_ok(), "{line} is not a command the server knows");
    }
}

// ------------------------------------------------------------- the mod

#[test]
fn the_panel_is_off_until_its_config_says_otherwise_and_the_file_says_where() {
    let dir = TempDir::new("config");
    let path = dir.0.join("servergui").join(crate::hooks::CONFIG_FILE);
    assert_eq!(crate::hooks::enabled(&path), Ok(false));
    let written = std::fs::read_to_string(&path).unwrap();
    assert!(written.contains("enabled = false") && written.contains("network port"), "{written}");
    std::fs::write(&path, "enabled = true\n").unwrap();
    assert_eq!(crate::hooks::enabled(&path), Ok(true));
    std::fs::write(&path, "enabled = \"yes\"\n").unwrap();
    assert!(crate::hooks::enabled(&path).is_err());
}

#[test]
fn with_no_display_the_mod_says_one_line_and_the_server_runs_as_before() {
    let dir = TempDir::new("headless");
    let mods = dir.0.join("mods");
    std::fs::create_dir_all(mods.join("servergui")).unwrap();
    std::fs::write(mods.join("servergui").join(crate::hooks::CONFIG_FILE), "enabled = true\n").unwrap();
    let set = primitive_server::rustmod::RustModSet::in_process(vec![primitive_server::in_process_mod!(
        name: "servergui",
        version: "1.0.0",
        side: Server,
        server: crate::hooks::server,
    )]);
    let settings = ServerSettings {
        bind_addr: "127.0.0.1:0".to_string(),
        world_dir: String::new(),
        plugin_dir: String::new(),
        mod_dir: mods.to_string_lossy().into_owned(),
        pregenerate_radius_chunks: 0,
        ..ServerSettings::default()
    };
    let options = RunOptions { console: false, plugins: false, rust_mods: Some(set), ..RunOptions::standalone() };
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
    runtime.block_on(async move {
        let server = primitive_server::start(settings, options).await.expect("the server starts with the mod in it");
        let ctx: Arc<Context> = Arc::clone(server.context());
        // Ticks on the wall's clock: wait for a few, which is when the mod
        // has had its first and tried to open the window.
        let started = std::time::Instant::now();
        while ctx.metrics.ticks.load(std::sync::atomic::Ordering::Relaxed) < 5 {
            assert!(started.elapsed().as_secs() < 30, "the server stopped ticking");
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        let said: Vec<String> =
            ctx.admin.log.since(0).into_iter().map(|l| l.text).filter(|t| t.starts_with("[servergui]")).collect();
        assert_eq!(said, vec!["[servergui] no window: tests never open a window; the server runs as it would without it"]);
        // And it still answers its console.
        let ticket = ctx.admin.console.submit("/time 0.5");
        while ticket.answer().is_none() {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        assert!(!ctx.is_shutting_down());
        server.stop().await;
    });
}

// ------------------------------------------------------------- drawing

/// Draws a page headless twice (the first frame lays out, the second is the
/// picture), and hands back what egui made of it.
fn frame(ctx: &eframe::egui::Context, panel: &mut Panel, src: &dyn Source, size: (f32, f32)) -> eframe::egui::FullOutput {
    let input = || eframe::egui::RawInput {
        screen_rect: Some(eframe::egui::Rect::from_min_size(eframe::egui::Pos2::ZERO, eframe::egui::vec2(size.0, size.1))),
        ..Default::default()
    };
    let first = ctx.run(input(), |ctx| crate::ui::draw(ctx, panel, src));
    let mut second = ctx.run(input(), |ctx| crate::ui::draw(ctx, panel, src));
    // The font atlas is handed over once, in the first frame's delta; a
    // painter shown only the second frame draws every glyph from nothing,
    // which is a black picture.
    let mut textures = first.textures_delta;
    textures.append(std::mem::take(&mut second.textures_delta));
    second.textures_delta = textures;
    second
}

fn dressed_panel(fake: &Fake, dir: &Path) -> Panel {
    plugin(dir, "welcome", "welcome", "// Greets whoever comes in.\nfn on_join(player) {\n    let name = player_name(player);\n    broadcast(\"Welcome, \" + name + \"!\");\n    return 1;\n}\n");
    std::fs::write(fake.settings_path(), "# Настройки сервера Primitive.\nserver_name = \"Primitive\"\nmax_players = 256\nground_events = \"rare\"\n\n[anticheat]\nenabled = true\n").unwrap();
    let mut panel = Panel::new(fake);
    for second in 0..120 {
        panel.refresh(fake, f64::from(second) * 1.01);
    }
    panel.players.selected = Some("Bob".to_string());
    panel.players.reason = "griefing".to_string();
    panel.players.open_inventory(fake);
    panel.players.selected = Some("Ольга".to_string());
    panel.players.open_inventory(fake);
    panel.console.input = "/kick B".to_string();
    let script = panel.editors.files.iter().position(|f| f.label.contains("welcome/main.rhai")).unwrap();
    panel.editors.open(script).unwrap();
    let i = panel.settings.rows.iter().position(|r| r.field.key == "tick_rate_hz").unwrap();
    panel.settings.rows[i].edit = "500".to_string();
    let _ = panel.settings.save(i);
    panel
}

#[test]
fn every_page_draws_without_a_window_and_without_a_panic() {
    let dir = TempDir::new("draw");
    let fake = Fake::new(&dir.0);
    let mut panel = dressed_panel(&fake, &dir.0);
    let ctx = eframe::egui::Context::default();
    crate::ui::style(&ctx);
    for tab in Tab::ALL {
        panel.tab = tab;
        let out = frame(&ctx, &mut panel, &fake, (1180.0, 760.0));
        let shapes = ctx.tessellate(out.shapes, out.pixels_per_point);
        // Counted in vertices: egui batches a clip rectangle's text into
        // one mesh, so the number of primitives says little.
        let vertices: usize = shapes
            .iter()
            .map(|p| match &p.primitive {
                eframe::egui::epaint::Primitive::Mesh(mesh) => mesh.vertices.len(),
                _ => 0,
            })
            .sum();
        assert!(vertices > 2_000, "{} drew almost nothing ({vertices} vertices)", tab.name());
        // A narrow window too: nothing in the layout may assume room.
        let _ = frame(&ctx, &mut panel, &fake, (520.0, 420.0));
    }
}

/// **The pages as pictures**, through egui's own wgpu painter into a
/// texture -- no window, no surface. Only when `SERVERGUI_SHOTS` names a
/// folder: a picture is for a person to look at, and a test run on a machine
/// without a card should not fail for want of one.
#[test]
fn the_pages_are_photographed_when_asked() {
    let Some(out_dir) = std::env::var_os("SERVERGUI_SHOTS").map(PathBuf::from) else { return };
    std::fs::create_dir_all(&out_dir).unwrap();
    let dir = TempDir::new("shots");
    let fake = Fake::new(&dir.0);
    let mut panel = dressed_panel(&fake, &dir.0);
    let ctx = eframe::egui::Context::default();
    crate::ui::style(&ctx);
    let Some(mut painter) = shots::Painter::new() else {
        eprintln!("no adapter: no pictures");
        return;
    };
    for tab in Tab::ALL {
        panel.tab = tab;
        let out = frame(&ctx, &mut panel, &fake, (1180.0, 760.0));
        let name = tab.name().to_lowercase().replace([' ', '&'], "_").replace("__", "_");
        painter.shoot(&ctx, out, (1180, 760), &out_dir.join(format!("{name}.png")));
    }
}

mod shots {
    use eframe::egui;
    use eframe::egui_wgpu::{Renderer, ScreenDescriptor};
    use eframe::wgpu;
    use std::path::Path;

    pub struct Painter {
        device: wgpu::Device,
        queue: wgpu::Queue,
        renderer: Renderer,
    }

    const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

    impl Painter {
        pub fn new() -> Option<Painter> {
            let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
                backends: wgpu::Backends::PRIMARY,
                flags: wgpu::InstanceFlags::empty(),
                ..Default::default()
            });
            let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))?;
            let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default(), None)).ok()?;
            let renderer = Renderer::new(&device, FORMAT, None, 1);
            Some(Painter { device, queue, renderer })
        }

        pub fn shoot(&mut self, ctx: &egui::Context, out: egui::FullOutput, size: (u32, u32), path: &Path) {
            for (id, delta) in &out.textures_delta.set {
                self.renderer.update_texture(&self.device, &self.queue, *id, delta);
            }
            let jobs = ctx.tessellate(out.shapes, out.pixels_per_point);
            let screen = ScreenDescriptor { size_in_pixels: [size.0, size.1], pixels_per_point: out.pixels_per_point };
            let target = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("shot"),
                size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            });
            let view = target.create_view(&wgpu::TextureViewDescriptor::default());
            let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            let commands = self.renderer.update_buffers(&self.device, &self.queue, &mut encoder, &jobs, &screen);
            {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("shot"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &view,
                        resolve_target: None,
                        ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });
                self.renderer.render(&mut pass, &jobs, &screen);
            }
            let row = (size.0 * 4).div_ceil(256) * 256;
            let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("shot"),
                size: u64::from(row * size.1),
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            encoder.copy_texture_to_buffer(
                target.as_image_copy(),
                wgpu::ImageCopyBuffer {
                    buffer: &buffer,
                    layout: wgpu::ImageDataLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None },
                },
                target.size(),
            );
            self.queue.submit(commands.into_iter().chain([encoder.finish()]));
            buffer.slice(..).map_async(wgpu::MapMode::Read, |_| {});
            self.device.poll(wgpu::Maintain::Wait);
            let data = buffer.slice(..).get_mapped_range();
            let mut pixels = Vec::with_capacity((size.0 * size.1 * 4) as usize);
            for y in 0..size.1 {
                let start = (y * row) as usize;
                pixels.extend_from_slice(&data[start..start + (size.0 * 4) as usize]);
            }
            drop(data);
            buffer.unmap();
            for id in &out.textures_delta.free {
                self.renderer.free_texture(id);
            }
            image::RgbaImage::from_raw(size.0, size.1, pixels).unwrap().save(path).unwrap();
        }
    }
}

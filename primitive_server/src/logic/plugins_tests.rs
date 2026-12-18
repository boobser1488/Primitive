use super::*;

pub(super) fn host_with(script: &str) -> (PluginHost, tempdir::TempDir) {
    let dir = tempdir::TempDir::new();
    let folder = dir.path().join("test_plugin");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(
        folder.join("plugin.toml"),
        "name = \"test\"\nversion = \"1.0\"\n",
    )
    .unwrap();
    std::fs::write(folder.join("main.rhai"), script).unwrap();

    let mut host = PluginHost::new();
    let report = host.load_dir(dir.path());
    assert!(
        report.iter().any(|line| line.contains("loaded")),
        "plugin failed to load: {report:?}"
    );
    (host, dir)
}

#[test]
fn two_plugin_folders_made_at_the_same_moment_are_never_the_same_folder() {
    // The tests run on parallel threads, and every one of them asks
    // for a folder the moment it starts. Sixteen at once, released
    // together, is that moment made on purpose.
    let barrier = std::sync::Arc::new(std::sync::Barrier::new(16));
    let makers: Vec<_> = (0..16)
        .map(|_| {
            let barrier = std::sync::Arc::clone(&barrier);
            std::thread::spawn(move || {
                barrier.wait();
                tempdir::TempDir::new()
            })
        })
        .collect();
    let dirs: Vec<tempdir::TempDir> =
        makers.into_iter().map(|maker| maker.join().unwrap()).collect();
    let mut paths: Vec<_> = dirs.iter().map(|dir| dir.path().to_path_buf()).collect();
    paths.sort();
    paths.dedup();
    assert_eq!(paths.len(), dirs.len(), "two tests were handed the same folder");
}

/// Minimal temp directory helper -- no dev-dependency needed for
/// something this small.
pub(crate) mod tempdir {
    use std::path::{Path, PathBuf};
    pub struct TempDir(PathBuf);
    impl TempDir {
        pub fn new() -> Self {
            // **A counter as well as the clock.** The name was the
            // process and the time, and the tests run on parallel
            // threads that all ask for a folder as they start: two in
            // the same tick were handed one folder, wrote their
            // scripts over each other's, and the first to finish
            // deleted it under the second. It showed up as
            // `fill_reports_how_much_it_actually_did` logging nothing
            // and its neighbour failing to find its own `main.rhai`.
            static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let base = std::env::temp_dir().join(format!(
                "primitive-plugin-test-{}-{:?}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos(),
                NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            ));
            std::fs::create_dir_all(&base).unwrap();
            Self(base)
        }
        pub fn path(&self) -> &Path {
            &self.0
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}

#[test]
fn a_reloaded_plugin_runs_its_new_text_keeps_its_store_and_survives_a_typo() {
    let (mut host, dir) = host_with(
        r#"fn on_tick(t) { store.seen = "yes"; broadcast("old"); }"#,
    );
    host.fire("on_tick", vec![Value::Int(1)], &HostView::default());
    let script = dir.path().join("test_plugin").join("main.rhai");
    std::fs::write(&script, r#"fn on_tick(t) { broadcast("new " + store.seen); }"#).unwrap();
    assert_eq!(host.reload("TEST"), Ok("reloaded plugin 'test'".to_string()), "found by name, without case");
    let (_, effects) = host.fire("on_tick", vec![Value::Int(2)], &HostView::default());
    assert_eq!(effects, vec![Effect::Broadcast("new yes".to_string())], "the store went with the old text");

    // A typo saved in an editor: refused, and the plugin keeps running
    // what it ran.
    std::fs::write(&script, "fn on_tick(t) { broadcast(").unwrap();
    assert!(host.reload("test").unwrap_err().contains("script error"));
    let (_, effects) = host.fire("on_tick", vec![Value::Int(3)], &HostView::default());
    assert_eq!(effects, vec![Effect::Broadcast("new yes".to_string())]);
    assert!(host.reload("nobody").is_err());
}

#[test]
fn a_plugin_can_broadcast_on_join() {
    let (mut host, _dir) = host_with(
        r#"fn on_join(player) { broadcast("welcome, player " + player); }"#,
    );
    let (allowed, effects) =
        host.fire("on_join", vec![Value::Int(7)], &HostView::default());
    assert!(allowed);
    assert_eq!(
        effects,
        vec![Effect::Broadcast("welcome, player 7".to_string())]
    );
}

#[test]
fn returning_false_cancels_the_action() {
    // This is the whole point of the cancellable hooks: a protection
    // plugin must be able to refuse an edit before it happens.
    let (mut host, _dir) = host_with(
        r#"fn on_block_break(player, x, y, z) { if y < 5 { return false; } return true; }"#,
    );

    let deep = vec![
        Value::Int(1),
        Value::Int(0),
        Value::Int(3),
        Value::Int(0),
    ];
    let (allowed, _) = host.fire("on_block_break", deep, &HostView::default());
    assert!(!allowed, "the plugin should have vetoed this break");

    let shallow = vec![
        Value::Int(1),
        Value::Int(0),
        Value::Int(40),
        Value::Int(0),
    ];
    let (allowed, _) = host.fire("on_block_break", shallow, &HostView::default());
    assert!(allowed);
}

#[test]
fn a_missing_hook_is_not_an_error() {
    let (mut host, _dir) = host_with(r#"fn on_join(player) { }"#);
    let (allowed, effects) = host.fire("on_tick", vec![Value::Int(1)], &HostView::default());
    assert!(allowed);
    assert!(effects.is_empty(), "got unexpected effects: {effects:?}");
}

#[test]
fn a_runaway_script_is_stopped_rather_than_hanging_the_server() {
    let (mut host, _dir) = host_with(r#"fn on_tick(t) { let i = 0; while true { i += 1; } }"#);
    let (_, effects) = host.fire("on_tick", vec![Value::Int(1)], &HostView::default());
    assert!(
        effects.iter().any(|e| matches!(e, Effect::Log { text, .. } if text.contains("failed"))),
        "the operation limit should have aborted the loop: {effects:?}"
    );
}

#[test]
fn a_persistently_broken_plugin_gets_disabled() {
    let (mut host, _dir) = host_with(r#"fn on_tick(t) { throw "boom"; }"#);
    for _ in 0..MAX_ERRORS {
        host.fire("on_tick", vec![Value::Int(1)], &HostView::default());
    }
    assert_eq!(host.active_count(), 0, "should have been disabled by now");

    // And it stops being called at all.
    let (_, effects) = host.fire("on_tick", vec![Value::Int(1)], &HostView::default());
    assert!(effects.is_empty());
}

#[test]
fn scripts_cannot_place_unknown_blocks() {
    let (mut host, _dir) = host_with(r#"fn on_tick(t) { set_block(1, 2, 3, 9999); }"#);
    let (_, effects) = host.fire("on_tick", vec![Value::Int(1)], &HostView::default());
    assert!(
        effects.is_empty(),
        "an invalid block id must be rejected at the boundary: {effects:?}"
    );
}

#[test]
fn a_plugin_keeps_state_between_calls() {
    let (mut host, _dir) = host_with(
        r#"
            fn on_tick(t) {
                let count = 0;
                if store.contains("count") { count = parse_int(store.count); }
                count += 1;
                store.count = "" + count;
                if count == 3 { broadcast("third tick"); }
            }
            "#,
    );
    for _ in 0..3 {
        let (_, effects) = host.fire("on_tick", vec![Value::Int(1)], &HostView::default());
        if !effects.is_empty() {
            assert_eq!(effects, vec![Effect::Broadcast("third tick".to_string())]);
            return;
        }
    }
    panic!("the store did not persist across calls");
}

#[test]
fn a_plugin_can_read_the_world_snapshot() {
    let (mut host, _dir) = host_with(
        r#"fn on_tick(t) { broadcast("block is " + block_name(get_block(1, 2, 3))); }"#,
    );
    let mut view = HostView::default();
    view.blocks
        .insert((1, 2, 3), primitive_shared::types::BLOCK_STONE);
    let (_, effects) = host.fire("on_tick", vec![Value::Int(1)], &view);
    assert_eq!(effects, vec![Effect::Broadcast("block is stone".to_string())]);
}

#[test]
fn a_broken_plugin_does_not_stop_the_others_loading() {
    let dir = tempdir::TempDir::new();
    for (name, script) in [("aaa_broken", "fn on_join( {"), ("zzz_good", "fn on_join(p) { }")] {
        let folder = dir.path().join(name);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(
            folder.join("plugin.toml"),
            format!("name = \"{name}\"\n"),
        )
        .unwrap();
        std::fs::write(folder.join("main.rhai"), script).unwrap();
    }

    let mut host = PluginHost::new();
    let report = host.load_dir(dir.path());
    assert!(report.iter().any(|l| l.contains("failed")), "{report:?}");
    assert_eq!(host.active_count(), 1, "the good plugin should still load");
}

#[test]
fn a_disabled_plugin_is_skipped() {
    let dir = tempdir::TempDir::new();
    let folder = dir.path().join("off");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(
        folder.join("plugin.toml"),
        "name = \"off\"\nenabled = false\n",
    )
    .unwrap();
    std::fs::write(folder.join("main.rhai"), "fn on_join(p) { }").unwrap();

    let mut host = PluginHost::new();
    host.load_dir(dir.path());
    assert_eq!(host.active_count(), 0);
}

#[test]
fn plugins_load_in_a_deterministic_order() {
    // Load order decides which plugin sees an event first, so it
    // must not depend on the filesystem's whim.
    let dir = tempdir::TempDir::new();
    for name in ["ccc", "aaa", "bbb"] {
        let folder = dir.path().join(name);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("plugin.toml"), format!("name = \"{name}\"\n")).unwrap();
        std::fs::write(folder.join("main.rhai"), "fn on_join(p) { }").unwrap();
    }
    let mut host = PluginHost::new();
    host.load_dir(dir.path());
    let names: Vec<&str> = host.plugins().iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, vec!["aaa", "bbb", "ccc"]);
}

/// Loads one script without insisting it loads, and fires `on_tick` once.
fn tick_once(script: &str) -> Vec<Effect> {
    let dir = tempdir::TempDir::new();
    let folder = dir.path().join("limits");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("plugin.toml"), "name = \"limits\"\nversion = \"1.0\"\n").unwrap();
    std::fs::write(folder.join("main.rhai"), script).unwrap();
    let mut host = PluginHost::new();
    host.load_dir(dir.path());
    host.fire("on_tick", vec![Value::Int(1)], &HostView::default()).1
}

fn logged(effects: &[Effect]) -> Vec<String> {
    effects
        .iter()
        .filter_map(|e| match e {
            Effect::Log { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_script_cannot_run_text_as_a_script() {
    // `eval` runs a string as code: a plugin that ever passed a player's
    // words to it would run whatever the player typed, with every function
    // the plugin has.
    let effects = tick_once(r#"fn on_tick(t) { eval("log(\"ran\")"); }"#);
    assert!(!logged(&effects).iter().any(|l| l == "ran"), "{effects:?}");
}

#[test]
fn a_script_cannot_grow_a_string_without_end() {
    // Doubled twenty-six times, a letter is sixty-four megabytes in a few
    // dozen operations: the operation limit never sees it coming.
    let effects = tick_once(r#"fn on_tick(t) { let s = "x"; for i in 0..26 { s += s; } log("grew " + s.len()); }"#);
    assert!(!logged(&effects).iter().any(|l| l.starts_with("grew")), "{:?}", logged(&effects));
}

//! A password being hashed holds up nobody else.
//!
//! Against the real context, the real plugin host and the login plugin that
//! ships: one player changes their password over and over -- each change is
//! two argon2id runs, a check of the old one and a hash of the new -- while
//! the server goes on firing an ordinary hook for everybody else.

use super::*;
use crate::logic::plugins::tests::tempdir::TempDir;
use crate::logic::plugins::Value;
use std::time::{Duration, Instant};

/// A folder holding the shipped login plugin and one that only listens to
/// blocks being broken, both switched on.
fn plugins_folder() -> TempDir {
    let dir = TempDir::new();
    let auth = dir.path().join("auth");
    std::fs::create_dir_all(&auth).unwrap();
    let shipped = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../plugins/auth");
    std::fs::copy(shipped.join("main.rhai"), auth.join("main.rhai")).unwrap();
    let manifest = std::fs::read_to_string(shipped.join("plugin.toml"))
        .unwrap()
        .replace("enabled = false", "enabled = true");
    std::fs::write(auth.join("plugin.toml"), manifest).unwrap();
    let watch = dir.path().join("watch");
    std::fs::create_dir_all(&watch).unwrap();
    std::fs::write(watch.join("plugin.toml"), "name = \"watch\"\nversion = \"1.0\"\n").unwrap();
    std::fs::write(watch.join("main.rhai"), "fn on_block_break(p, x, y, z, b) { true }").unwrap();
    dir
}

fn joined(
    ctx: &Arc<Context>,
    id: PlayerId,
    name: &str,
) -> (Arc<players::PlayerHandle>, tokio::sync::mpsc::Receiver<players::Outgoing>) {
    let (tx, rx) = tokio::sync::mpsc::channel(4096);
    let (chunk_tx, chunk_rx) = tokio::sync::mpsc::channel(8);
    std::mem::forget(chunk_rx);
    let feet = (0.5, 80.0, 0.5);
    let handle = Arc::new(players::PlayerHandle::new(
        id,
        name.to_string(),
        "127.0.0.1:1".parse().unwrap(),
        tx,
        chunk_tx,
        10_000,
        feet,
        crate::logic::anticheat::AntiCheat::new(crate::settings::AntiCheatSettings::default(), 8, feet),
    ));
    assert!(ctx.registry.insert_unique(Arc::clone(&handle)));
    (handle, rx)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_player_changing_a_password_over_and_over_does_not_hold_up_anybody_elses_hooks() {
    let folder = plugins_folder();
    // No world folder: the passwords set here must not land in one.
    let settings = ServerSettings { world_dir: String::new(), ..ServerSettings::default() };
    let ctx = test_context(settings, RunOptions { plugins: true, ..RunOptions::standalone() });
    let report = ctx.plugins.lock().unwrap().load_dir(folder.path());
    assert_eq!(ctx.plugins.lock().unwrap().active_count(), 2, "{report:?}");

    let password = "the-same-one-every-time";
    ctx.credentials.set_password("changer", password).unwrap();
    let (_changer, mut heard) = joined(&ctx, 1, "changer");
    let _miner = joined(&ctx, 2, "miner");

    // **The bound: one hash.** What a hook waits for when a password is
    // hashed under the plugins' lock is whatever is left of the hash in
    // progress, up to two of them for a change; over thirty samples the
    // worst comes close to the whole of that. A hook that never meets a
    // hash costs a Rhai call and a snapshot, well under a millisecond.
    // Measured here rather than written down, because argon2 in a debug
    // build and on a busy machine is several times its release cost.
    let started = Instant::now();
    crate::logic::credentials::hash_password(password);
    let one_hash = started.elapsed();

    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let changing = {
        let ctx = Arc::clone(&ctx);
        let stop = Arc::clone(&stop);
        std::thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                let secret = || Value::Secret(password.to_string());
                fire_plugin_hook(
                    &ctx,
                    "on_form_submit",
                    vec![
                        Value::Int(1),
                        Value::Text("auth_change".into()),
                        Value::Int(3),
                        Value::List(vec![secret(), secret(), secret(), Value::Unit]),
                    ],
                    None,
                );
            }
        })
    };

    // Let the first change get going.
    tokio::time::sleep(Duration::from_millis(50)).await;
    let mut worst = Duration::ZERO;
    for i in 0..30 {
        let started = Instant::now();
        fire_plugin_hook(
            &ctx,
            "on_block_break",
            vec![Value::Int(2), Value::Int(i), Value::Int(80), Value::Int(0), Value::Int(1)],
            Some(vec![(i as i32, 80, 0)]),
        );
        worst = worst.max(started.elapsed());
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    stop.store(true, Ordering::Relaxed);
    changing.join().unwrap();
    assert!(
        worst < one_hash,
        "a block broken while somebody changed their password waited {worst:?} for its hook; one hash is {one_hash:?}"
    );
    // ...and the changes did happen, so the hooks above were measured
    // against hashing rather than against nothing.
    let mut changed = 0;
    while let Ok(players::Outgoing::Message(message)) = heard.try_recv() {
        if matches!(&message, ServerMessage::Chat { text, .. } if text.contains("Пароль изменён")) {
            changed += 1;
        }
    }
    assert!(changed > 0, "no password was ever changed");
    assert_eq!(
        ctx.credentials.check_password("changer", std::net::IpAddr::from([127, 0, 0, 1]), password),
        crate::logic::credentials::Check::Right
    );
}

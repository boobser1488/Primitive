use super::*;

fn manifest(text: &str) -> (PathBuf, ModManifest) {
    (
        PathBuf::from("."),
        ModManifest::parse(text).expect("manifest"),
    )
}

#[test]
fn a_mod_is_loaded_after_what_it_depends_on() {
    // Declared in the wrong order on purpose: the sort is the whole
    // point, and a test whose input is already sorted proves
    // nothing.
    let found = vec![
        manifest(r#"(name: "top", version: "1", dependencies: [(name: "middle")])"#),
        manifest(r#"(name: "middle", version: "1", dependencies: [(name: "base")])"#),
        manifest(r#"(name: "base", version: "1")"#),
    ];
    let (order, cycles) = topological_order(&found);
    assert!(cycles.is_empty());
    let names: Vec<&str> = order.iter().map(|&i| found[i].1.name.as_str()).collect();
    assert_eq!(names, ["base", "middle", "top"]);
}

#[test]
fn load_after_orders_without_requiring() {
    let found = vec![
        manifest(r#"(name: "second", version: "1", load_after: ["first"])"#),
        manifest(r#"(name: "first", version: "1")"#),
    ];
    let (order, _) = topological_order(&found);
    let names: Vec<&str> = order.iter().map(|&i| found[i].1.name.as_str()).collect();
    assert_eq!(names, ["first", "second"]);
}

#[test]
fn a_cycle_is_reported_and_nothing_in_it_is_loaded() {
    // The alternative is picking an arbitrary order, which produces
    // a load that works on one machine and not another -- the worst
    // possible way for a dependency mistake to present.
    let found = vec![
        manifest(r#"(name: "a", version: "1", dependencies: [(name: "b")])"#),
        manifest(r#"(name: "b", version: "1", dependencies: [(name: "a")])"#),
        manifest(r#"(name: "c", version: "1")"#),
    ];
    let (order, cycles) = topological_order(&found);
    let names: Vec<&str> = order.iter().map(|&i| found[i].1.name.as_str()).collect();
    assert_eq!(names, ["c"], "a cycle took an unrelated mod down with it");
    let mut cycles = cycles;
    cycles.sort();
    assert_eq!(cycles, ["a", "b"]);
}

#[test]
fn a_reference_to_something_not_installed_does_not_stall_the_sort() {
    // Missing dependencies are refused earlier, in `load_dir`. What
    // reaches the sort may still name something absent -- an
    // optional dependency, or a `load_after` for a mod nobody has --
    // and the sort has to ignore it rather than wait for it forever.
    let found = vec![
        manifest(r#"(name: "solo", version: "1", load_after: ["ghost"])"#),
        manifest(
            r#"(name: "hopeful", version: "1", dependencies: [(name: "ghost", optional: true)])"#,
        ),
    ];
    let (order, cycles) = topological_order(&found);
    assert!(cycles.is_empty());
    assert_eq!(order.len(), 2);
}

#[test]
fn the_order_is_stable_for_the_same_install() {
    // Two servers with the same mods have to load them the same way
    // round, or the day a mod's behaviour turns out to depend on the
    // order is the day one of them is unreproducible.
    let found = vec![
        manifest(r#"(name: "alpha", version: "1")"#),
        manifest(r#"(name: "beta", version: "1")"#),
        manifest(r#"(name: "gamma", version: "1")"#),
    ];
    let first = topological_order(&found).0;
    let again = topological_order(&found).0;
    assert_eq!(first, again);
    assert_eq!(first, vec![0, 1, 2]);
}

// ---- the gate (see `Gate`) ----

#[test]
fn the_libraries_are_not_closed_while_a_hook_still_runs_on_another_thread() {
    // A connection's task inside a mod's `PlayerLeft` while the main
    // thread shuts the server down: the leave that crashed.
    let gate = std::sync::Arc::new(Gate::default());
    let pass = Gate::enter(&gate).expect("the door is open");
    let finished = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let hook = {
        let finished = std::sync::Arc::clone(&finished);
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(150));
            finished.store(true, std::sync::atomic::Ordering::SeqCst);
            drop(pass);
        })
    };
    assert!(gate.shut_and_wait(std::time::Duration::from_secs(10)));
    assert!(
        finished.load(std::sync::atomic::Ordering::SeqCst),
        "the shutdown went on while the hook was still inside the mod"
    );
    hook.join().unwrap();
}

#[test]
fn nothing_goes_into_a_mod_once_the_door_is_shut() {
    let gate = std::sync::Arc::new(Gate::default());
    assert!(gate.shut_and_wait(std::time::Duration::ZERO));
    assert!(Gate::enter(&gate).is_none());
    // ...and a refused caller is not counted, or the next wait would
    // wait for somebody who never came in.
    assert!(gate.shut_and_wait(std::time::Duration::ZERO));
}

#[test]
fn a_hook_that_never_returns_costs_the_shutdown_its_patience_and_no_more() {
    let gate = std::sync::Arc::new(Gate::default());
    let _stuck = Gate::enter(&gate).expect("the door is open");
    let started = std::time::Instant::now();
    assert!(!gate.shut_and_wait(std::time::Duration::from_millis(100)));
    assert!(started.elapsed() < std::time::Duration::from_secs(5));
}

#[test]
fn a_hook_that_fires_another_event_inside_itself_is_counted_out_twice() {
    // A mod that runs a command from a hook, and the command breaks a
    // block: two passes on one thread. A read lock would deadlock here
    // the moment a shutdown queued between them; a count does not.
    let gate = std::sync::Arc::new(Gate::default());
    let outer = Gate::enter(&gate).expect("open");
    let inner = Gate::enter(&gate).expect("still open");
    drop(inner);
    drop(outer);
    assert!(gate.shut_and_wait(std::time::Duration::ZERO));
}

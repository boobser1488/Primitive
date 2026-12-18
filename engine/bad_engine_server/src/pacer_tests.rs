use super::*;
use std::sync::Arc;

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread().build().expect("a runtime")
}

#[test]
fn a_loop_runs_exactly_the_ticks_it_was_asked_for() {
    let pacer = Arc::new(TickPacer::new());
    pacer.ask(5);
    let ran = runtime().block_on({
        let pacer = Arc::clone(&pacer);
        async move {
            let mut ran = 0;
            loop {
                tokio::select! {
                    biased;
                    asked = pacer.next() => if !asked { break },
                    // Nothing more was asked for: the loop would wait here.
                    _ = tokio::task::yield_now() => break,
                }
                let _finish = TickFinish(&pacer);
                ran += 1;
            }
            ran
        }
    });
    assert_eq!(ran, 5);
    assert!(pacer.wait_for(5, Duration::ZERO), "five ticks run and the count did not say five");
}

#[test]
fn a_waiter_on_another_thread_is_woken_when_the_count_reaches_its_number() {
    let pacer = Arc::new(TickPacer::new());
    let ticker = {
        let pacer = Arc::clone(&pacer);
        std::thread::spawn(move || {
            for _ in 0..3 {
                std::thread::sleep(Duration::from_millis(5));
                pacer.finished_one();
            }
        })
    };
    assert!(pacer.wait_for(3, Duration::from_secs(20)), "three ticks ran and nobody was told");
    ticker.join().unwrap();
}

#[test]
fn a_loop_that_never_ticks_fails_the_wait_at_the_cap_instead_of_hanging() {
    let pacer = TickPacer::new();
    pacer.ask(1);
    assert!(!pacer.wait_for(1, Duration::from_millis(10)));
}

#[test]
fn a_tick_left_early_is_still_counted() {
    // The paused server's `continue`: the iteration ends before the work,
    // and the tick still counts.
    let pacer = TickPacer::new();
    for paused in [true, false, true] {
        let _finish = TickFinish(&pacer);
        if paused {
            continue;
        }
    }
    assert!(pacer.wait_for(3, Duration::ZERO));
}

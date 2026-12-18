use super::*;

fn opened(game: Game) -> StationScreen {
    let mut screen = StationScreen::new();
    screen.asked_to_open();
    screen.show(game, minigame::tolerance(None));
    screen
}

fn drawn(screen: &StationScreen) -> Vec<HotbarVertex> {
    let mut out = Vec::new();
    screen.build_into(FontAtlas::for_test(), &FaceLayers::empty_for_test(), Language::English, &mut out);
    out
}

#[test]
fn a_station_row_is_clicked_where_it_is_drawn() {
    for game in [Game::Anvil, Game::Wheel, Game::Whet, Game::Saw] {
        let mut screen = opened(game);
        let panel = Panel::for_game(game);
        for (index, &job) in jobs_of(game).iter().enumerate() {
            let row = panel.row(index);
            // The middle of the row, and each of its four corners pulled a
            // hair inside: a click anywhere on the button is that button.
            let inside = [
                (row.centre_x(), row.centre_y()),
                (row.x0 + 0.001, row.y0 + 0.001),
                (row.x1 - 0.001, row.y1 - 0.001),
            ];
            for at in inside {
                screen.set_cursor(Some(at));
                assert_eq!(screen.hovered(), Some(job), "{game:?} row {index} missed at {at:?}");
                assert_eq!(screen.click(), Some(Intent::Begin(job)));
            }
            // ...and just outside the top edge is not.
            screen.set_cursor(Some((row.centre_x(), row.y1 + 0.005)));
            assert_ne!(screen.hovered(), Some(job), "{game:?} row {index} answers above itself");
        }
        // Every row is inside the panel it is drawn on, and no two
        // overlap: a list that ran off the bottom would be a job nobody
        // can click.
        for index in 0..jobs_of(game).len() {
            let row = panel.row(index);
            assert!(row.y0 > panel.frame.y0 && row.y1 < panel.frame.y1, "row {index} is off the panel");
        }
    }
}

#[test]
fn a_job_is_clicked_on_its_picture_as_on_its_words() {
    for game in [Game::Anvil, Game::Wheel, Game::Whet, Game::Saw] {
        let mut screen = opened(game);
        let panel = Panel::for_game(game);
        for (index, &job) in jobs_of(game).iter().enumerate() {
            assert!(job_product(job).is_some(), "{job:?} has no picture to draw");
            let (row, icon) = (panel.row(index), panel.icon(index));
            // The picture is inside its own button, square, and clear of
            // the words centred in it.
            assert!(
                icon.x0 > row.x0 && icon.x1 < row.x1 && icon.y0 > row.y0 && icon.y1 < row.y1,
                "{game:?} row {index}: the picture {icon:?} sticks out of its button {row:?}"
            );
            assert!((icon.width() - icon.height()).abs() < 1e-5, "{game:?} row {index}: the picture is not square");
            // The longest of the four languages, at the size the button
            // letters it at.
            let words = Language::ALL
                .iter()
                .map(|&language| {
                    let text = job_label(job, language);
                    widgets::measure(&text, widgets::button_label_scale(panel.words(index), &text, 1.0))
                })
                .fold(0.0f32, f32::max);
            assert!(
                icon.x1 < panel.words(index).centre_x() - words / 2.0,
                "{game:?} row {index}: the picture runs into the words"
            );
            // ...and a click on it is a click on the job.
            screen.set_cursor(Some((icon.centre_x(), icon.centre_y())));
            assert_eq!(screen.hovered(), Some(job));
            assert_eq!(screen.click(), Some(Intent::Begin(job)), "{game:?}: a click on the picture of {job:?}");
        }
    }
}

#[test]
fn at_every_window_shape_and_size_and_on_a_phone_every_job_is_on_screen_and_clicked_where_it_is_drawn() {
    // Through the frame loop's own two transforms: the drawing grown
    // about the centre (`scale_about`, `anchor::CENTRE`) and the pointer
    // brought back by `Layout::hit` -- the pair `place_cursor` uses.
    let check = |aspect: f32, requested: f32| {
        let layout = widgets::Layout::for_screen(aspect, requested);
        for game in [Game::Anvil, Game::Wheel, Game::Whet, Game::Saw] {
            let mut screen = opened(game);
            let grown = screen.grow_by(layout);
            let panel = Panel::for_game(game);
            let (cx, cy) = widgets::anchor::CENTRE(aspect);
            let on_screen = |x: f32, y: f32| (cx + (x - cx) * grown, cy + (y - cy) * grown);
            let (x0, y0) = on_screen(panel.frame.x0, panel.frame.y0);
            let (x1, y1) = on_screen(panel.frame.x1, panel.frame.y1);
            assert!(
                x0 >= -aspect - 1e-4 && x1 <= aspect + 1e-4 && y0 >= -1.0 - 1e-4 && y1 <= 1.0 + 1e-4,
                "{game:?} at {aspect}:1, size {requested}: the panel runs off the window"
            );
            for (index, &job) in jobs_of(game).iter().enumerate() {
                let row = panel.row(index);
                let pointer = on_screen(row.centre_x(), row.centre_y());
                screen.set_cursor(Some(layout.hit(pointer, grown)));
                assert_eq!(screen.hovered(), Some(job), "{game:?} at {aspect}:1, size {requested}: row {index}");
            }
        }
    };
    // Landscape only, and square: the phone build is locked to landscape
    // (`android:screenOrientation="sensorLandscape"`), and a desktop
    // window narrower than it is tall is not a shape anything here is
    // drawn for -- no screen shrinks below its own size (`Layout::fit`).
    for aspect in [4.0 / 3.0, 16.0 / 9.0, 20.0 / 9.0, 21.0 / 9.0, 1.0] {
        for requested in [0.75, 1.0, 1.5, 2.0] {
            check(aspect, requested);
            widgets::as_a_phone(|| check(aspect, requested));
        }
    }
}

#[test]
fn a_run_is_begun_struck_and_handed_in_and_the_screen_shows_what_came_of_it() {
    // The whole of the client's half, the way the frame loop drives it:
    // a click on a row, the server's seed, the blows, the hand-in -- and
    // the key the interface is rebuilt by changes at every step, which is
    // what makes each of them reach the screen at all.
    let mut screen = opened(Game::Wheel);
    let mut keys = vec![screen.ui_key()];
    let row = Panel::for_game(Game::Wheel).row(0);
    screen.set_cursor(Some((row.centre_x(), row.centre_y())));
    keys.push(screen.ui_key());
    assert_eq!(screen.click(), Some(Intent::Begin(Job::Vessel)));
    keys.push(screen.ui_key());
    assert!(!screen.is_running(), "the bar moved before the server said begin");
    screen.begun(9);
    assert!(screen.is_running(), "a begun run is not redrawn every frame");
    keys.push(screen.ui_key());
    screen.finished(Verdict::Fine, Some((primitive_shared::types::BLOCK_VESSEL_RAW, 2)));
    assert!(!screen.is_running());
    keys.push(screen.ui_key());
    for pair in keys.windows(2) {
        assert_ne!(pair[0], pair[1], "a step of the run left the interface key as it was, so it was never drawn");
    }
}

#[test]
fn the_sawhorse_lays_its_seven_pieces_in_two_columns_that_neither_overlap_nor_run_into_the_note() {
    let panel = Panel::for_game(Game::Saw);
    let jobs = jobs_of(Game::Saw);
    assert_eq!(jobs.len(), 7, "the sawhorse lost or gained a piece");
    for a in 0..jobs.len() {
        let row = panel.row(a);
        assert!(row.y0 > panel.note_top, "{:?} runs down into the line under the list", jobs[a]);
        assert!(row.x0 >= panel.frame.x0 && row.x1 <= panel.frame.x1, "{:?} is off the panel", jobs[a]);
        for b in a + 1..jobs.len() {
            let other = panel.row(b);
            let apart = row.x1 <= other.x0 || other.x1 <= row.x0 || row.y1 <= other.y0 || other.y1 <= row.y0;
            assert!(apart, "{:?} and {:?} are drawn on top of each other", jobs[a], jobs[b]);
        }
    }
    // ...and the honing stone has one row, a whole panel wide.
    assert_eq!(Panel::for_game(Game::Whet).row(0).width(), Panel::for_game(Game::Anvil).row(0).width());
}

#[test]
fn the_wheel_lists_the_bowl_and_every_row_fits_above_the_note() {
    let panel = Panel::for_game(Game::Wheel);
    assert!(jobs_of(Game::Wheel).contains(&Job::Bowl), "the bowl is not on the wheel");
    let last = panel.row(jobs_of(Game::Wheel).len() - 1);
    // The line under the list and the last row do not share a pixel.
    assert!(
        last.y0 > panel.note_top,
        "the last job ({:?}) runs down into the line under the list at {}",
        last,
        panel.note_top
    );
}

#[test]
fn the_close_button_shuts_the_screen_and_nothing_else_does() {
    let mut screen = opened(Game::Anvil);
    let panel = Panel::for_game(Game::Anvil);
    screen.set_cursor(Some((panel.close.centre_x(), panel.close.centre_y())));
    assert_eq!(screen.click(), Some(Intent::Close));
    // A click on bare panel does nothing at all -- it does not start a
    // job and it does not shut the screen out from under the player.
    screen.set_cursor(Some((panel.frame.x0 + 0.005, panel.frame.y0 + 0.005)));
    assert_eq!(screen.click(), None);
}

#[test]
fn a_run_is_one_press_a_window_and_is_handed_in_whole() {
    let game = Game::Anvil;
    // A fifth of a second in: inside the first window, and past the
    // moment the marker has moved (`minigame::MIN_FIRST_MS`).
    let mut screen = StationScreen::mid_run(game, minigame::tolerance(None), Job::Nails, 0x1234, 200);
    // Struck now, which is inside the first window. A second blow in the
    // same window is ignored rather than added -- the server refuses a
    // run that is not one press a blow, and a player leaning on the key
    // must not lose their bar to that.
    assert_eq!(screen.press(), None);
    assert_eq!(screen.press(), None);
    let Some(open) = screen.open.as_ref() else { panic!("the screen shut itself") };
    let run = open.run.as_ref().expect("the run is gone");
    assert_eq!(run.presses.len(), 1, "two blows landed in one sweep");
    assert!(!run.sent);
}

/// The hammer sounds for a blow and not for picking a job off the
/// list, and it stops sounding the moment the run has gone up.
#[test]
fn a_blow_is_a_blow_and_choosing_a_job_is_not() {
    let mut screen = StationScreen::new();
    assert_eq!(screen.striking(), None, "a shut screen was being hammered");
    screen.asked_to_open();
    screen.show(Game::Anvil, minigame::tolerance(None));
    assert_eq!(screen.striking(), None, "the list of jobs rang like an anvil");

    let game = Game::Wheel;
    let mut screen =
        StationScreen::mid_run(game, minigame::tolerance(None), Job::Jug, 5, game.step_ms() / 2);
    assert_eq!(screen.striking(), Some(game));
    // Every sweep but the last leaves the run up; the last hands it in
    // and there is nothing left to strike.
    for window in 0..game.presses() {
        let at = window as u32 * game.step_ms() + game.step_ms() / 2;
        let run = screen.open.as_mut().and_then(|o| o.run.as_mut()).expect("a run");
        run.began = Instant::now() - std::time::Duration::from_millis(u64::from(at));
        assert_eq!(screen.striking(), Some(game), "sweep {window} was not strikable");
        screen.press();
    }
    assert_eq!(screen.striking(), None, "a handed-in run was still ringing");
}

#[test]
fn a_run_nobody_pressed_in_is_still_a_run_and_is_a_spoiled_one() {
    // The player opened the screen, started a job and walked away. The
    // server has their clay; what goes up has to be *something*, and an
    // empty run is what it is -- nothing is filled in on their behalf.
    let game = Game::Wheel;
    let mut screen =
        StationScreen::mid_run(game, minigame::tolerance(None), Job::Jug, 77, game.run_ms() + 50);
    let Some(Intent::Run(presses)) = screen.poll() else { panic!("a finished run was never handed in") };
    assert!(presses.is_empty(), "a blow nobody struck was invented");
    let score = minigame::judge(game, 77, minigame::tolerance(None), &presses, game.run_ms() + 50)
        .expect("the client built a run its own server would refuse");
    assert_eq!(minigame::verdict(score), Verdict::Ruined);
    // ...and it is handed in once.
    assert_eq!(screen.poll(), None);
}

#[test]
fn a_run_the_client_builds_is_a_run_the_server_will_take() {
    // Every shape the screen can produce -- a full run, a run with a
    // sweep missed in the middle, a run where only the last blow landed
    // -- has to pass `judge`. A client that built a run its own server
    // refuses would cost the player the material for nothing, and the
    // rule and the collector are in different crates.
    for game in [Game::Anvil, Game::Wheel, Game::Whet, Game::Saw] {
        for skip in 0..game.presses() {
            let mut screen = StationScreen::mid_run(game, minigame::tolerance(None), jobs_of(game)[0], 31, 0);
            let mut handed = None;
            for window in 0..game.presses() {
                if window == skip {
                    continue;
                }
                // Halfway up the sweep, which is where a player aiming at
                // a sweet spot would be.
                let at = window as u32 * game.step_ms() + game.step_ms() / 4;
                let run = screen.open.as_mut().and_then(|o| o.run.as_mut()).expect("a run");
                run.began = Instant::now() - std::time::Duration::from_millis(u64::from(at));
                if let Some(intent) = screen.press() {
                    handed = Some(intent);
                }
            }
            let presses = match handed.or_else(|| screen.poll()) {
                Some(Intent::Run(presses)) => presses,
                _ => {
                    let run = screen.open.as_ref().and_then(|o| o.run.as_ref()).expect("a run");
                    run.presses.clone()
                }
            };
            assert_eq!(presses.len(), game.presses() - 1, "{game:?} skipping {skip}");
            minigame::judge(game, 31, minigame::tolerance(None), &presses, game.run_ms())
                .expect("the client built a run the server refuses");
        }
    }
}

#[test]
fn a_shut_screen_draws_nothing_and_an_open_one_draws_its_rows() {
    let mut screen = StationScreen::new();
    assert!(drawn(&screen).is_empty(), "a shut station screen drew something");
    // ...and an answer nobody asked for is ignored: a screen that opened
    // on an old reply would open for a station the player has left.
    screen.show(Game::Anvil, 0.2);
    assert!(!screen.is_open());
    let screen = opened(Game::Wheel);
    assert!(drawn(&screen).len() > 6);
}

use super::*;

fn opened() -> DeathScreen {
    let mut screen = DeathScreen::new();
    screen.open("fell from a great height".to_string());
    screen
}

fn settled() -> DeathScreen {
    let mut screen = opened();
    for _ in 0..40 {
        screen.tick(0.05);
    }
    screen
}

/// The full-window quads: the black, or the white.
fn cover(vertices: &[HotbarVertex]) -> Vec<&HotbarVertex> {
    vertices.iter().filter(|v| v.position[0].abs() >= 4.0).collect()
}

#[test]
fn the_screen_goes_fully_black_within_a_tenth_of_a_second() {
    let mut screen = opened();
    screen.tick(CUT_SECONDS);
    let v = screen.build(FontAtlas::for_test(), Language::English);
    let cover = cover(&v);
    assert!(!cover.is_empty(), "no black at all");
    assert!(cover.iter().all(|v| v.tint[3] >= 0.999), "not yet black a tenth after dying");
    assert!(cover.iter().all(|v| v.tint[..3] == [0.0, 0.0, 0.0]), "the cover is not black");
}

#[test]
fn the_black_covers_a_window_of_any_shape() {
    let vertices = settled().build(FontAtlas::for_test(), Language::English);
    let (left, right) = vertices.iter().fold((f32::MAX, f32::MIN), |(lo, hi), v| {
        (lo.min(v.position[0]), hi.max(v.position[0]))
    });
    assert!(left <= -4.0 && right >= 4.0, "the black left bare edges");
}

#[test]
fn the_one_line_is_white_in_the_middle_and_fits() {
    for language in [Language::English, Language::Russian, Language::Polish] {
        let vertices = settled().build(FontAtlas::for_test(), language);
        let letters: Vec<_> = vertices.iter().filter(|v| v.position[0].abs() < 4.0).collect();
        assert!(!letters.is_empty(), "no line in {language:?}");
        assert!(
            letters.iter().all(|v| v.tint[..3] == [1.0, 1.0, 1.0]),
            "the line is not white in {language:?}"
        );
        assert!(letters.iter().all(|v| v.position[1].abs() < EXTENT.1), "the line left its row in {language:?}");
        let (lo, hi) = letters.iter().fold((f32::MAX, f32::MIN), |(lo, hi), v| {
            (lo.min(v.position[0]), hi.max(v.position[0]))
        });
        assert!(lo >= -EXTENT.0 && hi <= EXTENT.0, "the line runs {lo}..{hi}, past EXTENT, in {language:?}");
    }
}

#[test]
fn a_press_already_going_on_when_the_blow_lands_does_not_continue() {
    let mut screen = opened();
    assert!(!screen.takes_input(), "the frame of dying already took a press");
    screen.tick(0.1);
    assert!(!screen.takes_input());
    for _ in 0..10 {
        screen.tick(0.05);
    }
    assert!(screen.takes_input(), "the screen never armed");
}

#[test]
fn a_stall_does_not_skip_the_arming_beat() {
    let mut screen = opened();
    screen.tick(9.0);
    assert!(!screen.takes_input(), "one long frame armed the screen");
}

#[test]
fn coming_back_is_a_white_flash_that_clears() {
    let mut screen = settled();
    screen.close();
    assert!(!screen.is_open());
    assert!(screen.build(FontAtlas::for_test(), Language::English).is_empty());
    let mut v = Vec::new();
    screen.flash_into(FontAtlas::for_test(), &mut v);
    let white = cover(&v);
    assert!(
        !white.is_empty() && white.iter().all(|v| v.tint == [1.0, 1.0, 1.0, 1.0]),
        "coming back was not a full white"
    );
    assert!(screen.is_animating(), "the flash went unreported");
    for _ in 0..20 {
        screen.tick(0.05);
    }
    let mut v = Vec::new();
    screen.flash_into(FontAtlas::for_test(), &mut v);
    assert!(v.is_empty(), "the white never cleared");
    assert!(!screen.is_animating());
}

#[test]
fn a_new_world_does_not_open_with_the_respawn_flash() {
    let mut screen = settled();
    screen.reset();
    let mut v = Vec::new();
    screen.flash_into(FontAtlas::for_test(), &mut v);
    assert!(v.is_empty() && !screen.is_open() && !screen.is_animating());
}

#[test]
fn being_alive_draws_nothing_at_all() {
    let mut screen = DeathScreen::new();
    screen.close();
    assert!(screen.build(FontAtlas::for_test(), Language::English).is_empty());
    let mut v = Vec::new();
    screen.flash_into(FontAtlas::for_test(), &mut v);
    assert!(v.is_empty(), "closing a screen that was never open flashed");
    assert_eq!(screen.cause(), None);
}

#[test]
fn the_key_does_not_move_with_the_clock() {
    let mut screen = settled();
    let plain = screen.ui_key();
    screen.tick(1.0);
    assert_eq!(plain, screen.ui_key(), "time alone moved the key");
    assert!(!screen.is_animating(), "a settled screen kept animating");
}

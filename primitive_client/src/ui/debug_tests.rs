use super::*;

/// A frame drawn from the same aim as the last one is counted.
///
/// **The measurement that answers "160 fps but it looks like 50".**
/// The frame counter counts frames produced; this counts the ones a
/// player could tell apart. A high rate with a high `still` share is
/// a game drawing the same picture repeatedly -- the look input is
/// sampled more slowly than the frames are drawn -- and a high rate
/// with a low one is a pacing problem instead. The two have opposite
/// fixes, which is the whole reason to measure rather than argue.
#[test]
fn frames_that_repeat_the_last_aim_are_counted_as_repeats() {
    let mut stats = DebugStats::default();
    // Nothing recorded reads as "every frame was new", not as a
    // division by zero.
    assert_eq!(stats.repeated_aim_share(), 0.0);

    // Turning steadily: every frame is a different picture.
    for i in 0..10 {
        stats.record_aim(i as f32 * 0.01, 0.0);
    }
    assert_eq!(stats.repeated_aim_share(), 0.0, "a steady turn repeats nothing");

    // ...and a look sampled half as often as the frames are drawn
    // shows up as half of them repeating.
    let mut sampled = DebugStats::default();
    for i in 0..10 {
        sampled.record_aim((i / 2) as f32 * 0.01, 0.0);
    }
    assert!(
        (sampled.repeated_aim_share() - 0.5).abs() < 1e-6,
        "got {}",
        sampled.repeated_aim_share(),
    );
}

#[test]
fn fps_is_derived_from_recorded_frames() {
    let mut stats = DebugStats::default();
    for _ in 0..10 {
        stats.record_frame(Duration::from_millis(20));
    }
    assert!((stats.fps() - 50.0).abs() < 1.0, "got {}", stats.fps());
}

#[test]
fn frame_history_is_bounded() {
    let mut stats = DebugStats::default();
    for _ in 0..(FRAME_HISTORY * 3) {
        stats.record_frame(Duration::from_millis(16));
    }
    assert_eq!(stats.frame_times.len(), FRAME_HISTORY);
}

#[test]
fn percentiles_do_not_panic_on_an_empty_history() {
    let stats = DebugStats::default();
    assert_eq!(stats.frame_time_percentile(0.99), Duration::ZERO);
    assert_eq!(stats.fps(), 0.0);
}

fn sample_info() -> FrameInfo {
    FrameInfo {
        section_walks: (0, 0.0),
        shadow_pictures: (0, 0),
        position: Vec3::new(1.25, 40.0, -3.5),
        chunk: ChunkPos::new(0, -1),
        grounded: true,
        loaded_chunks: 120,
        surface: (1280, 720),
        anisotropy: 16,
        msaa: 4,
        sky_scale: 1,
        present_mode: "Fifo",
        render_distance: 8,
        pending_chunks: 3,
        queued_meshes: 4,
        queued_arrivals: 1,
        lighting_jobs: 2,
        remote_players: 0,
        entities: 0,
        prints: 0,
        particles: 0,
        clock: "12:00".to_string(),
        season: "spring",
        sun_intensity: 1.0,
        seed: 1337,
        biome: "plains".into(),
        latitude: Some(45.0),
        nourishment: 1.0,
        weather: "clear",
        falling: primitive_shared::weather::Precipitation::None,
        audio: String::new(),
        heat: primitive_shared::crafting::Heat::NONE,
        selected_block: "stone",
        draw_calls: 90,
        solid_indices: 0,
        solid_indices_in_view: 0,
        cutout_indices: 0,
        chunks_culled: 30,
        chunk_levels: [40, 20, 10],
        chunk_bytes: 0,
        light_bytes: 0,
        arena_bytes: (0, 0),
        underwater: false,
        health: 20.0,
        max_health: 20.0,
        held: 12,
        carried: 40,
        mining: None,
    }
}

#[test]
fn the_overlay_says_how_many_samples_the_frame_is_drawn_at() {
    // Next to the anisotropy, on the same line as the GPU time it
    // has to be read against. A frame-time report that leaves it
    // out cannot be compared with one from another machine.
    let mut stats = DebugStats::default();
    stats.record_frame(Duration::from_millis(16));
    let lines = stats.overlay_lines(&sample_info(), true);
    let gpu_line = lines
        .iter()
        .find(|line| line.contains("gpu ") && line.contains("aniso"))
        .expect("a line with the gpu time and the anisotropy");
    assert!(gpu_line.contains("aniso 16x   msaa 4x"), "got {gpu_line:?}");
    let surface_line = lines
        .iter()
        .find(|line| line.starts_with("surface"))
        .expect("the surface line");
    assert!(surface_line.contains("msaa 4x"), "got {surface_line:?}");
}

#[test]
fn the_panel_says_which_side_of_the_equator_the_player_is_on() {
    // On the biome's line: the biome says what is here, the latitude
    // says which way the desert and the snow are.
    let lines = DebugStats::default().overlay_lines(&sample_info(), true);
    assert!(
        lines.iter().any(|line| line.ends_with("biome plains   lat 45N")),
        "got {lines:?}"
    );
    assert_eq!(latitude_label(Some(-12.4)), "   lat 12S");
    assert_eq!(latitude_label(Some(89.7)), "   lat 90N");
    // A hair either side of the equator is the equator, not "0S".
    assert_eq!(latitude_label(Some(-0.3)), "   lat 0");
    assert_eq!(latitude_label(Some(0.3)), "   lat 0");
    // The test world has no latitude, and says nothing rather than
    // print a number that changes while nothing else does.
    assert_eq!(latitude_label(None), "");
}

#[test]
fn the_overlay_reports_position_and_frame_rate_on_the_first_lines() {
    let mut stats = DebugStats::default();
    stats.record_frame(Duration::from_millis(16));
    let lines = stats.overlay_lines(&sample_info(), true);
    assert!(lines[0].contains("fps"), "got {:?}", lines[0]);
    assert!(lines[1].contains("1.2") && lines[1].contains("40.0"), "got {:?}", lines[1]);
}

#[test]
fn a_player_who_is_not_an_operator_is_shown_the_frame_but_not_where_they_stand() {
    let mut info = sample_info();
    info.mining = Some(((11, 12, 13), 0.5));
    let lines = DebugStats::default().overlay_lines(&info, false);
    assert!(lines.iter().any(|line| line.contains("fps")), "the frame rate went too: {lines:?}");
    assert!(lines.iter().any(|line| line.starts_with("chunks ")), "the streaming line went too");
    for line in &lines {
        assert!(!line.contains("40.0") && !line.contains("xyz"), "a coordinate is still shown: {line:?}");
        assert!(!line.contains("lat "), "the latitude is still shown: {line:?}");
        assert!(!line.contains("11, 12, 13"), "the mined cell is a coordinate too: {line:?}");
    }
    assert!(lines.iter().any(|line| line.contains("biome plains")), "the biome is seen by looking");
}

#[test]
fn the_window_title_is_the_game_and_not_a_map() {
    let title = DebugStats::default().title();
    assert!(title.starts_with("Primitive"), "{title}");
    assert!(!title.contains(',') && !title.contains("chunk") && !title.contains("sun"), "{title}");
}

#[test]
fn the_overlay_never_produces_characters_the_font_cannot_draw() {
    // It is rendered with the 5x7 bitmap font, which is ASCII only;
    // anything else comes out as a box.
    let mut stats = DebugStats::default();
    stats.record_frame(Duration::from_millis(16));
    for line in stats.overlay_lines(&sample_info(), true) {
        assert!(
            line.chars().all(|c| c.is_ascii_graphic() || c == ' '),
            "unrenderable line: {line:?}"
        );
    }
}

#[test]
fn the_overlay_survives_a_frame_with_no_history() {
    let stats = DebugStats::default();
    assert!(!stats.overlay_lines(&sample_info(), true).is_empty());
}

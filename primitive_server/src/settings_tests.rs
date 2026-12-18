use super::*;

#[test]
fn defaults_roundtrip_through_toml() {
    let text = toml::to_string_pretty(&ServerSettings::default()).unwrap();
    let parsed: ServerSettings = toml::from_str(&text).unwrap();
    assert_eq!(parsed.bind_addr, ServerSettings::default().bind_addr);
    assert!(parsed.anticheat.enabled);
}

#[test]
fn clamping_rejects_nonsense() {
    let mut s = ServerSettings {
        tick_rate_hz: 0.0,
        view_distance_chunks: 9999,
        max_players: 0,
        ..Default::default()
    };
    s.clamp();
    assert!(s.tick_rate_hz >= 1.0);
    assert!(s.view_distance_chunks <= 32);
    assert!(s.max_players >= 1);
}

#[test]
fn a_plain_password_in_the_file_is_replaced_by_its_hash_and_the_comments_stay() {
    let typed = "test-pw-made-in-this-test";
    let text = format!(
        "# my server\nserver_name = \"Ours\"\nserver_password = \"{typed}\"\n# keep me\nmax_players = 4\n"
    );
    let hash = crate::logic::credentials::hash_password(typed);
    let out = hide_plain_password(&text, &hash);
    assert!(!out.contains(typed), "{out}");
    assert!(out.contains("# my server") && out.contains("# keep me"), "{out}");
    let parsed: ServerSettings = toml::from_str(&out).unwrap();
    assert!(parsed.server_password.is_empty());
    assert!(crate::logic::credentials::verify_password(&parsed.server_password_hash, typed));
    assert_eq!(parsed.max_players, 4);
    // Twice is the same as once: a second start finds nothing to hide
    // and the hash is not duplicated.
    let again = hide_plain_password(&out, &hash);
    assert_eq!(again.matches("server_password_hash").count(), 1, "{again}");
}

#[test]
fn every_key_of_a_new_settings_file_says_what_it_is_and_the_file_still_reads_back() {
    let settings = ServerSettings { server_password_hash: "x".into(), ..ServerSettings::default() };
    let text = annotated(&toml::to_string_pretty(&settings).unwrap());
    let mut section = String::new();
    let mut previous = "";
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(name) = trimmed.strip_prefix('[').and_then(|rest| rest.strip_suffix(']')) {
            section = name.to_string();
        } else if let Some((key, _)) = trimmed.split_once('=').filter(|_| !trimmed.starts_with('#')) {
            let key = key.trim();
            let full = if section.is_empty() { key.to_string() } else { format!("{section}.{key}") };
            assert!(previous.starts_with("# "), "{full} has no line saying what it is");
        }
        previous = line;
    }
    let back: ServerSettings = toml::from_str(&text).expect("the commented file does not read back");
    assert_eq!(back.bind_addr, settings.bind_addr);
    assert_eq!(back.anticheat.max_reach, settings.anticheat.max_reach);
}

#[test]
fn an_old_client_s_settings_file_is_not_taken_for_the_server_s() {
    assert!(is_server_file("bind_addr = \"0.0.0.0:7878\"\ntick_rate_hz = 20.0\n"));
    assert!(!is_server_file("username = \"pat\"\nrender_distance_chunks = 8\n"));
    assert!(!is_server_file("this is not toml ["));
}

#[test]
fn partial_config_keeps_defaults_for_the_rest() {
    // `#[serde(default)]` means an operator can write a two-line
    // settings.toml without losing every other knob.
    let parsed: ServerSettings = toml::from_str("bind_addr = \"0.0.0.0:25565\"").unwrap();
    assert_eq!(parsed.bind_addr, "0.0.0.0:25565");
    assert_eq!(parsed.tick_rate_hz, ServerSettings::default().tick_rate_hz);
}

#[test]
fn every_setting_has_a_note_and_a_box() {
    // Every key a settings file holds, sections opened, is in the table a
    // panel edits -- and nothing is in the table that the file does not hold.
    let defaults = toml::Value::try_from(ServerSettings::default()).unwrap();
    let mut keys = Vec::new();
    for (key, value) in defaults.as_table().unwrap() {
        match value {
            toml::Value::Table(section) => keys.extend(section.keys().map(|k| format!("{key}.{k}"))),
            _ => keys.push(key.clone()),
        }
    }
    let fields = fields();
    for key in &keys {
        assert!(fields.iter().any(|f| f.key == key), "{key} has no line in the settings panel");
    }
    for field in &fields {
        assert!(!field.note.is_empty(), "{} has no note", field.key);
        // `world_landing` and `world_edition` are unset by default and so
        // not in the file.
        assert!(
            keys.contains(&field.key.to_string()) || ["world_landing", "world_edition"].contains(&field.key),
            "{} is not a setting",
            field.key
        );
    }
}

#[test]
fn one_setting_changed_in_the_file_leaves_every_comment_and_every_other_line() {
    let text = annotated(&toml::to_string_pretty(&ServerSettings::default()).unwrap());
    let out = set_in_text(&text, "max_players", &toml::Value::Integer(4));
    let out = set_in_text(&out, "anticheat.max_reach", &toml::Value::Float(6.5));
    let parsed: ServerSettings = toml::from_str(&out).unwrap();
    assert_eq!(parsed.max_players, 4);
    assert!((parsed.anticheat.max_reach - 6.5).abs() < 1e-6);
    assert_eq!(parsed.server_name, ServerSettings::default().server_name);
    assert_eq!(
        text.lines().filter(|l| l.starts_with('#')).collect::<Vec<_>>(),
        out.lines().filter(|l| l.starts_with('#')).collect::<Vec<_>>(),
        "a comment was lost or moved"
    );
    assert_eq!(text.lines().count(), out.lines().count(), "a line was added or lost");
}

#[test]
fn a_setting_the_file_has_no_line_for_goes_into_its_own_section() {
    let text = "# mine\nserver_name = \"Ours\"\n\n[anticheat]\nenabled = true\n";
    let out = set_in_text(text, "max_players", &toml::Value::Integer(9));
    let out = set_in_text(&out, "anticheat.max_chat_per_sec", &toml::Value::Float(1.0));
    let parsed: ServerSettings = toml::from_str(&out).unwrap();
    assert_eq!(parsed.max_players, 9);
    assert!((parsed.anticheat.max_chat_per_sec - 1.0).abs() < 1e-6);
    assert!(out.starts_with("# mine\n"), "{out}");
}

#[test]
fn a_value_the_server_would_not_use_as_given_is_refused_and_says_what_it_would_use() {
    let s = ServerSettings::default();
    let too_fast = s.with_value("tick_rate_hz", toml::Value::Float(500.0)).unwrap_err();
    assert!(too_fast.contains("120"), "{too_fast}");
    assert!(s.with_value("max_players", toml::Value::String("lots".into())).is_err());
    assert!(s.with_value("no_such_setting", toml::Value::Integer(1)).is_err());
    assert!(s.with_value("world_preset", toml::Value::String("no_such_preset".into())).is_err());
    let ok = s.with_value("anticheat.enabled", toml::Value::Boolean(false)).unwrap();
    assert!(!ok.anticheat.enabled);
    let ok = s.with_value("view_distance_chunks", toml::Value::Integer(12)).unwrap();
    assert_eq!(ok.view_distance_chunks, 12);
}

#[test]
fn what_an_editor_types_is_read_as_the_kind_of_value_the_setting_holds() {
    assert_eq!(parse_value(FieldKind::Bool, " true "), Ok(toml::Value::Boolean(true)));
    assert!(parse_value(FieldKind::Bool, "yes").is_err());
    assert_eq!(parse_value(FieldKind::Integer, "12"), Ok(toml::Value::Integer(12)));
    assert!(parse_value(FieldKind::Integer, "1.5").is_err());
    assert!(parse_value(FieldKind::Float, "NaN").is_err());
    assert_eq!(parse_value(FieldKind::Toml, "\"rare\""), Ok(toml::Value::String("rare".into())));
    assert!(parse_value(FieldKind::Toml, "[52.0, 13.0]").is_ok());
    assert!(parse_value(FieldKind::Toml, "[52.0,").is_err());
}

#[test]
fn only_a_setting_a_command_moves_is_offered_live_and_its_command_is_one_the_console_takes() {
    let live: Vec<_> = fields().into_iter().filter(|f| f.live.is_some()).collect();
    assert_eq!(live.iter().map(|f| f.key).collect::<Vec<_>>(), vec!["ground_events"]);
    let line = (live[0].live.unwrap())("\"lifelike\"");
    assert_eq!(line, "/events lifelike");
    assert!(crate::commands::parse(&line).is_ok(), "{line}");
}

/// **A ring a player can see across is a ring they see round**: the same
/// column on both sides of one picture, and their own back across the ice
/// near a globe's pole. The view is `MAX_VIEW_DISTANCE_CHUNKS` either way,
/// so the least ring (`wrap::P_MIN`) has to be more than that whole width
/// -- and twice it, so a player at one side of a polar tube does not stream
/// the chunks the far side of their own view is about to ask for again
/// (`sphere_plan.md`, "the poles").
#[test]
fn the_least_ring_is_wider_than_twice_the_farthest_view() {
    let size = primitive_shared::types::CHUNK_SIZE_X as i32;
    let widest_view = 2 * MAX_VIEW_DISTANCE_CHUNKS * size + size;
    assert!(
        primitive_shared::wrap::P_MIN > 2 * widest_view,
        "the least ring is {} blocks and the widest view {widest_view} across",
        primitive_shared::wrap::P_MIN
    );
    let mut settings = ServerSettings { view_distance_chunks: 1_000, ..ServerSettings::default() };
    settings.clamp();
    assert_eq!(settings.view_distance_chunks, MAX_VIEW_DISTANCE_CHUNKS);
}

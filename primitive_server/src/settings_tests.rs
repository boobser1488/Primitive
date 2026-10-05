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

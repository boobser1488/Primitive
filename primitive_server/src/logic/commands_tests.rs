/// **The rule the give menu is drawn from.** `ui::journal` shows the
/// page to an operator and to nobody else, and it learns which it is
/// facing by asking the server, which answers with this. A rule that
/// said yes where `authorize` says no would be a menu that opens and
/// then refuses -- which is what it did before, and what the player
/// asked to be rid of.
#[test]
fn your_own_world_makes_you_an_operator_and_a_server_that_never_heard_of_you_does_not() {
    use super::{permission_for, Permission};
    assert_eq!(permission_for(true, None), Permission::Operator, "the only player of a local world is not its operator");
    assert_eq!(permission_for(true, Some(false)), Permission::Operator, "a local world outranks the profile file");
    assert_eq!(permission_for(false, Some(true)), Permission::Operator);
    assert_eq!(permission_for(false, Some(false)), Permission::Player);
    assert_eq!(permission_for(false, None), Permission::Player, "a connection with no profile was granted authority");
}

use super::*;

#[test]
fn the_leading_slash_is_optional() {
    assert_eq!(parse("/list"), Ok(Command::List));
    assert_eq!(parse("list"), Ok(Command::List));
    assert_eq!(parse("  /LIST  "), Ok(Command::List));
}

#[test]
fn aliases_work() {
    assert_eq!(parse("who"), Ok(Command::List));
    assert_eq!(parse("?"), Ok(Command::Help));
    assert_eq!(parse("quit"), Ok(Command::Stop));
}

#[test]
fn give_takes_a_block_and_an_optional_count() {
    assert_eq!(
        parse("/give chest"),
        Ok(Command::Give {
            block: "chest".to_string(),
            count: 1,
        })
    );
    assert_eq!(
        parse("/give COBBLESTONE 40"),
        Ok(Command::Give {
            block: "cobblestone".to_string(),
            count: 40,
        })
    );
    assert!(matches!(parse("/give"), Err(ParseError::Usage(_))));
    assert!(matches!(parse("/give chest lots"), Err(ParseError::BadNumber(_))));
}

#[test]
fn give_is_operator_only_and_needs_somewhere_to_put_it() {
    // The one command that makes something out of nothing, so it is
    // the one a player must not be able to run -- and the console,
    // which is nobody, has no pack for it to go into.
    let command = Command::Give {
        block: "chest".to_string(),
        count: 1,
    };
    assert_eq!(command.required_permission(), Permission::Operator);
    assert!(matches!(
        authorize(command.clone(), Permission::Player, Some(1)),
        Response::Denied(_)
    ));
    assert!(matches!(
        authorize(command, Permission::Operator, None),
        Response::Reply(_)
    ));
}

#[test]
fn unknown_commands_say_so_instead_of_being_ignored() {
    match parse("/fly") {
        Err(ParseError::Unknown(name)) => assert_eq!(name, "fly"),
        other => panic!("expected Unknown, got {other:?}"),
    }
}

#[test]
fn teleport_needs_three_finite_numbers() {
    assert_eq!(
        parse("/tp 1 2 3"),
        Ok(Command::Teleport {
            x: 1.0,
            y: 2.0,
            z: 3.0
        })
    );
    assert!(matches!(parse("/tp 1 2"), Err(ParseError::Usage(_))));
    assert!(matches!(parse("/tp a b c"), Err(ParseError::BadNumber(_))));
}

#[test]
fn time_accepts_names_and_fractions() {
    assert_eq!(parse("/time"), Ok(Command::Time(None)));
    assert_eq!(parse("/time noon"), Ok(Command::Time(Some(0.5))));
    assert_eq!(parse("/time midnight"), Ok(Command::Time(Some(0.0))));
    assert_eq!(parse("/time 0.25"), Ok(Command::Time(Some(0.25))));
}

#[test]
fn out_of_range_times_wrap_instead_of_breaking_the_sky() {
    // 1.25 is a quarter past the start of the next day.
    assert_eq!(parse("/time 1.25"), Ok(Command::Time(Some(0.25))));
    assert_eq!(parse("/time -0.25"), Ok(Command::Time(Some(0.75))));
    assert!(matches!(parse("/time nan"), Err(ParseError::BadNumber(_))));
    assert!(matches!(parse("/time inf"), Err(ParseError::BadNumber(_))));
}

#[test]
fn say_keeps_the_whole_message_together() {
    assert_eq!(
        parse("/say hello there everyone"),
        Ok(Command::Say("hello there everyone".to_string()))
    );
    assert!(matches!(parse("/say"), Err(ParseError::Usage(_))));
}

#[test]
fn kick_defaults_its_reason() {
    match parse("/kick alice") {
        Ok(Command::Kick { username, reason }) => {
            assert_eq!(username, "alice");
            assert!(!reason.is_empty(), "a kicked player deserves a reason");
        }
        other => panic!("unexpected {other:?}"),
    }
    assert_eq!(
        parse("/kick bob being rude"),
        Ok(Command::Kick {
            username: "bob".to_string(),
            reason: "being rude".to_string()
        })
    );
}

#[test]
fn op_and_deop_take_exactly_one_name() {
    assert_eq!(
        parse("/op alice"),
        Ok(Command::Op {
            username: "alice".to_string()
        })
    );
    assert_eq!(
        parse("/deop alice"),
        Ok(Command::Deop {
            username: "alice".to_string()
        })
    );
    // The name is kept as typed: case is not identity here (see
    // `profiles::Uuid::of_name`), but the reply should say the name
    // back the way a person would recognise it.
    assert_eq!(
        parse("/op Alice"),
        Ok(Command::Op {
            username: "Alice".to_string()
        })
    );
    for line in ["/op", "/deop", "/op alice bob", "/deop alice bob"] {
        assert!(
            matches!(parse(line), Err(ParseError::Usage(_))),
            "{line} should have been refused with a usage line"
        );
    }
}

#[test]
fn a_player_cannot_make_themselves_an_operator() {
    // The whole point of the permission check: if this were allowed,
    // every other operator-only command would be too.
    for line in ["/op alice", "/deop alice"] {
        let command = parse(line).unwrap();
        assert_eq!(command.required_permission(), Permission::Operator);
        assert!(
            matches!(
                authorize(command, Permission::Player, Some(1)),
                Response::Denied(_)
            ),
            "{line} must be refused for a plain player"
        );
    }
}

#[test]
fn an_operator_op_becomes_a_grant_and_a_deop_a_revocation() {
    assert_eq!(
        authorize(parse("/op alice").unwrap(), Permission::Operator, None),
        Response::SetOperator {
            username: "alice".to_string(),
            operator: true,
        }
    );
    assert_eq!(
        authorize(parse("/deop alice").unwrap(), Permission::Operator, Some(2)),
        Response::SetOperator {
            username: "alice".to_string(),
            operator: false,
        }
    );
}

#[test]
fn players_cannot_run_operator_commands() {
    for line in [
        "/stop",
        "/kick alice",
        "/say hi",
        "/time noon",
        "/tp 0 0 0",
        "/op alice",
        "/deop alice",
    ] {
        let command = parse(line).unwrap();
        let response = authorize(command, Permission::Player, Some(1));
        assert!(
            matches!(response, Response::Denied(_)),
            "{line} must be refused for a plain player, got {response:?}"
        );
    }
}

#[test]
fn a_player_is_not_told_where_they_are_nor_carried_home_nor_given_a_forecast() {
    for line in ["/where", "/spawn", "/weather", "/drought"] {
        let command = parse(line).unwrap();
        match authorize(command.clone(), Permission::Player, Some(1)) {
            Response::Denied(why) => assert!(
                why.contains("operator-only"),
                "{line}: the refusal no longer says whose it is: {why}"
            ),
            other => panic!("{line} answered a plain player: {other:?}"),
        }
        assert!(
            !matches!(authorize(command, Permission::Operator, Some(1)), Response::Denied(_)),
            "{line} was taken from the operator too"
        );
    }
}

#[test]
fn players_can_run_the_harmless_ones() {
    for line in ["/help", "/list", "/stats", "/time", "/events"] {
        let command = parse(line).unwrap();
        let response = authorize(command, Permission::Player, Some(1));
        assert!(
            !matches!(response, Response::Denied(_)),
            "{line} should be allowed for a player"
        );
    }
}

#[test]
fn everyone_who_ever_played_and_where_they_left_is_for_operators_only() {
    // `/profiles` is every name the server has seen and the place each
    // logged out at -- where they sleep, on a server where anybody may
    // walk up to a sleeping body.
    for line in ["/profiles", "/players", "/whois"] {
        let response = authorize(parse(line).unwrap(), Permission::Player, Some(1));
        assert!(matches!(response, Response::Denied(_)), "{line} was open to a player: {response:?}");
        let response = authorize(parse(line).unwrap(), Permission::Operator, Some(1));
        assert!(!matches!(response, Response::Denied(_)), "{line} was taken from the operator");
    }
}

#[test]
fn the_console_is_an_operator_but_has_no_body() {
    let stop = authorize(parse("/stop").unwrap(), Permission::Operator, None);
    assert_eq!(stop, Response::Stop);

    // It can't teleport itself anywhere -- there's nothing to move.
    let tp = authorize(parse("/tp 1 2 3").unwrap(), Permission::Operator, None);
    assert!(matches!(tp, Response::Reply(_)), "got {tp:?}");
}

#[test]
fn an_operator_teleport_from_a_player_moves_that_player() {
    let tp = authorize(parse("/tp 5 6 7").unwrap(), Permission::Operator, Some(3));
    assert_eq!(
        tp,
        Response::TeleportSelf {
            x: 5.0,
            y: 6.0,
            z: 7.0
        }
    );
}

#[test]
fn the_console_moves_a_named_player_to_a_place_or_to_another_player() {
    assert_eq!(
        parse("/tp alice 1 2 3"),
        Ok(Command::TeleportPlayer {
            username: "alice".to_string(),
            to: TeleportTo::Place { x: 1.0, y: 2.0, z: 3.0 }
        })
    );
    assert_eq!(
        parse("/tp alice bob"),
        Ok(Command::TeleportPlayer { username: "alice".to_string(), to: TeleportTo::Player("bob".to_string()) })
    );
    assert!(matches!(parse("/tp alice 1 x 3"), Err(ParseError::BadNumber(_))));
    assert!(matches!(parse("/tp alice"), Err(ParseError::Usage(_))));
    // The console has no body, and this is the teleport it may run.
    assert!(matches!(
        authorize(parse("/tp alice bob").unwrap(), Permission::Operator, None),
        Response::TeleportPlayer { .. }
    ));
}

#[test]
fn bans_backups_restores_and_reloads_are_an_operators_and_take_their_arguments() {
    for line in ["/ban x", "/unban x", "/bans", "/backup", "/backups", "/restore b", "/reload p", "/tp a b"] {
        let command = parse(line).unwrap_or_else(|e| panic!("{line}: {e}"));
        assert!(
            matches!(authorize(command, Permission::Player, Some(1)), Response::Denied(_)),
            "a player ran {line}"
        );
    }
    assert_eq!(
        parse("/ban mallory spam and worse"),
        Ok(Command::Ban { username: "mallory".to_string(), reason: "spam and worse".to_string() })
    );
    assert_eq!(parse("/backup"), Ok(Command::Backup { name: None }));
    assert_eq!(parse("/backup before-the-flood"), Ok(Command::Backup { name: Some("before-the-flood".to_string()) }));
    for bad in ["/unban", "/unban a b", "/restore", "/reload", "/backup a b"] {
        assert!(matches!(parse(bad), Err(ParseError::Usage(_))), "{bad}");
    }
}

#[test]
fn help_lists_every_command() {
    // Guard against adding a command and forgetting to document it.
    let documented = HELP_TEXT.join(" ");
    for name in [
        "/help", "/list", "/where", "/spawn", "/stats", "/time", "/tp", "/biometp", "/lightning",
        "/say", "/save", "/kick", "/op", "/deop", "/stop", "/ban", "/unban", "/bans", "/backup",
        "/backups", "/restore", "/reload",
    ] {
        assert!(documented.contains(name), "{name} is missing from /help");
    }
}

#[test]
fn a_biome_is_named_the_way_the_game_names_it_and_a_two_word_name_survives_a_command_line() {
    use primitive_shared::worldgen::Biome;
    assert_eq!(
        parse("/biometp steppe"),
        Ok(Command::BiomeTeleport { biome: "steppe".to_string() })
    );
    // Both spellings of a two-word name reach the same biome.
    for line in ["/biometp snowy peaks", "/biometp snowy_peaks", "/biometp SNOWY_PEAKS"] {
        let Ok(Command::BiomeTeleport { biome }) = parse(line) else {
            panic!("{line} did not parse");
        };
        assert_eq!(Biome::parse(&biome), Some(Biome::SnowyPeaks), "{line}");
    }
    // Every biome the game has can be asked for by the name it
    // prints, which is what makes the list in the refusal usable.
    for biome in Biome::ALL {
        assert_eq!(Biome::parse(biome.name()), Some(*biome));
    }
    assert_eq!(Biome::parse("mordor"), None);
    // ...and a bare `/biometp` is a usage line, not a walk to
    // wherever chunk zero happens to be.
    assert_eq!(parse("/biometp"), Err(ParseError::Usage("/biometp <biome>")));
}

#[test]
fn biometp_is_an_operators_command_and_the_console_cannot_stand_anywhere() {
    let asked = parse("/biometp bog").unwrap();
    assert!(matches!(
        authorize(asked.clone(), Permission::Player, Some(1)),
        Response::Denied(_)
    ));
    assert_eq!(
        authorize(asked.clone(), Permission::Operator, Some(1)),
        Response::TeleportSelfToBiome { biome: "bog".to_string() }
    );
    assert!(matches!(
        authorize(asked, Permission::Operator, None),
        Response::Reply(_)
    ));
}

#[test]
fn a_bolt_can_be_asked_for_by_column_or_for_wherever_the_storm_would_put_one() {
    assert_eq!(parse("/lightning"), Ok(Command::Lightning { at: None }));
    assert_eq!(parse("/quake"), Ok(Command::Quake { at: None, strength: None }));
    assert_eq!(parse("/quake 10 -4 0.5"), Ok(Command::Quake { at: Some((10, -4)), strength: Some(0.5) }));
    assert!(parse("/quake 10 -4 7").is_err(), "a quake of seven was taken");
    assert_eq!(parse("/drought 0.8"), Ok(Command::Drought(Some(Some(0.8)))));
    assert_eq!(parse("/drought auto"), Ok(Command::Drought(Some(None))));
    assert_eq!(parse("/events off"), Ok(Command::Events(Some(primitive_shared::upheaval::Frequency::Off))));
    assert!(parse("/events sometimes").is_err());
    assert_eq!(parse("/lightning 12 -30"), Ok(Command::Lightning { at: Some((12, -30)) }));
    // A height is refused rather than half obeyed: a bolt picks its
    // own, and `/lightning 1 2 3` is somebody expecting `/tp`.
    assert_eq!(parse("/lightning 1 2 3"), Err(ParseError::Usage("/lightning [<x> <z>]")));
    assert_eq!(parse("/lightning x z"), Err(ParseError::BadNumber("x".to_string())));
    // The console is not standing anywhere, so it must say where.
    assert!(matches!(
        authorize(Command::Lightning { at: None }, Permission::Operator, None),
        Response::Reply(_)
    ));
    assert_eq!(
        authorize(Command::Lightning { at: Some((0, 0)) }, Permission::Operator, None),
        Response::Lightning { at: Some((0, 0)) }
    );
    assert!(matches!(
        authorize(Command::Lightning { at: None }, Permission::Player, Some(1)),
        Response::Denied(_)
    ));
}

#[test]
fn the_search_finds_the_nearest_chunk_of_it_and_the_one_underfoot_first() {
    use primitive_shared::worldgen::Biome;
    // A world that is meadow everywhere except one column of bog and
    // one, nearer, of steppe.
    let field = |x: i32, z: i32| match (x, z) {
        (10, 0) => Biome::Bog,
        (-2, 1) => Biome::Steppe,
        _ => Biome::Plains,
    };
    assert_eq!(nearest_biome((0, 0), Biome::Bog, field), Some(((10, 0), 10)));
    assert_eq!(nearest_biome((0, 0), Biome::Steppe, field), Some(((-2, 1), 2)));
    // Standing in it already is a distance of nothing, not a march
    // to the next one.
    assert_eq!(nearest_biome((10, 0), Biome::Bog, field), Some(((10, 0), 0)));
}

#[test]
fn the_search_gives_up_rather_than_walking_out_of_the_world() {
    use primitive_shared::worldgen::Biome;
    use std::cell::Cell as CountCell;
    // A seed with no snowy peaks in it at all -- which is a seed
    // that exists. An unbounded spiral here is a hung server.
    let looked = CountCell::new(0);
    let counted = |_x: i32, _z: i32| {
        looked.set(looked.get() + 1);
        Biome::Ocean
    };
    assert_eq!(nearest_biome((0, 0), Biome::SnowyPeaks, counted), None);
    let side = (BIOME_SEARCH_CHUNKS * 2 + 1) as i64;
    assert_eq!(looked.get() as i64, side * side, "the rings did not cover the square exactly once");
}

/// **`/season` is the operator's, as `/time` is**: refused for a player in
/// the words the give page reads a refusal by, and for an operator a move of
/// the calendar -- not of the hour.
#[test]
fn season_is_refused_for_a_player_and_granted_to_an_operator() {
    let command = parse("/season 25").unwrap();
    assert_eq!(command, Command::Season(25.0));
    assert_eq!(command.required_permission(), Permission::Operator);
    match authorize(command.clone(), Permission::Player, Some(1)) {
        Response::Denied(why) => assert!(why.contains("operator-only"), "{why}"),
        other => panic!("a player moved the calendar: {other:?}"),
    }
    assert_eq!(authorize(command, Permission::Operator, Some(1)), Response::SetSeasonDay(25.0));
}

/// A day that is not a day of the year is refused, and the refusal says the
/// clock only goes forward -- the one thing about `/season` nobody guesses.
#[test]
fn season_refuses_a_day_outside_the_year_and_says_it_only_goes_forward() {
    for wrong in ["/season", "/season 40", "/season -1", "/season winter", "/season NaN", "/season 3 4"] {
        match parse(wrong) {
            Err(ParseError::Usage(usage)) => assert!(usage.contains("only goes forward"), "{wrong}: {usage}"),
            other => panic!("{wrong} was taken: {other:?}"),
        }
    }
    assert_eq!(parse("/season 0"), Ok(Command::Season(0.0)));
    assert_eq!(parse("/season 39.5"), Ok(Command::Season(39.5)));
}

/// What an operator's `/season` does to a running world: the calendar on to
/// that day of the year, the hour kept, and never backwards -- the
/// `PRIMITIVE_SEASON_DAY` hook's arithmetic, run while the world runs.
#[test]
fn an_operators_season_moves_the_clock_forward_to_that_day_and_keeps_the_hour() {
    use crate::settings::ServerSettings;
    use crate::RunOptions;
    let ctx = crate::test_context(ServerSettings::default(), RunOptions::embedded());
    use primitive_shared::season::day_of_year;
    ctx.clock.set_world_days(12.25);
    let before = ctx.clock.world_days();
    let said = crate::run_command(&ctx, "/season 25", Permission::Operator, Some(1)).join("\n");
    let days = ctx.clock.world_days();
    assert_eq!(day_of_year(days).floor(), 25.0, "landed on day {} of the year: {said}", day_of_year(days));
    assert!((days.fract() - 0.25).abs() < 1e-3, "the hour was not kept: {days}");
    assert!(days >= before, "the clock went back: {before} -> {days}");
    // Day 5 asked for after day 25 is next year's, not a clock run back.
    let before = days;
    crate::run_command(&ctx, "/season 5", Permission::Operator, Some(1));
    let days = ctx.clock.world_days();
    assert_eq!(day_of_year(days).floor(), 5.0);
    assert!(days > before, "the clock went back: {before} -> {days}");
    // And a player is refused on the same context, the clock untouched.
    let said = crate::run_command(&ctx, "/season 30", Permission::Player, Some(1)).join("\n");
    assert!(said.contains("operator-only"), "{said}");
    assert!((ctx.clock.world_days() - days).abs() < 1e-3);
}
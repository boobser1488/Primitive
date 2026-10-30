use std::collections::HashMap;

use super::*;

/// A host made of a log and a few settings: what the language is tested
/// against, so nothing here needs a window, a world or a file system.
#[derive(Default)]
struct Bench {
    ran: Vec<String>,
    said: Vec<(Said, String)>,
    settings: HashMap<String, String>,
    files: HashMap<String, String>,
}

impl Bench {
    fn with_view() -> Self {
        let mut bench = Self::default();
        bench.settings.insert("view".into(), "12".into());
        bench
    }

    fn errors(&self) -> Vec<&str> {
        self.said.iter().filter(|(s, _)| *s == Said::Error).map(|(_, t)| t.as_str()).collect()
    }

    fn replies(&self) -> Vec<&str> {
        self.said.iter().filter(|(s, _)| *s == Said::Reply).map(|(_, t)| t.as_str()).collect()
    }
}

impl Host for Bench {
    fn run(&mut self, name: &str, args: &[String]) -> Result<(), String> {
        match name {
            "view" => {
                let [value] = args else { return Err("usage: view <chunks>".into()) };
                self.settings.insert("view".into(), value.clone());
            }
            "noop" | "ping" => {}
            _ => return Err(format!("unknown command '{name}'")),
        }
        self.ran.push(std::iter::once(name.to_string()).chain(args.iter().cloned()).collect::<Vec<_>>().join(" "));
        Ok(())
    }
    fn is_command(&self, name: &str) -> bool {
        matches!(name, "view" | "noop" | "ping")
    }
    fn var(&self, name: &str) -> Option<String> {
        self.settings.get(name).cloned()
    }
    fn read_cfg(&mut self, path: &str) -> Result<String, String> {
        self.files.get(path).cloned().ok_or_else(|| format!("cfg/{path} does not exist"))
    }
    fn is_key(&self, name: &str) -> bool {
        matches!(name, "f5" | "mouse4" | "k")
    }
    fn say(&mut self, said: Said, text: String) {
        self.said.push((said, text));
    }
}

/// Runs `text` to the end, a frame at a time, and says how many frames it
/// took.
fn run(machine: &mut Machine, bench: &mut Bench, text: &str) -> u32 {
    machine.submit(text, "console").expect("it parses");
    let mut frames = 0;
    while machine.busy() && frames < 10_000 {
        machine.step(bench, 1.0 / 60.0);
        frames += 1;
    }
    frames
}

#[test]
fn statements_are_split_by_semicolons_and_newlines_and_comments_are_dropped() {
    let parsed = parse("view 8; echo hi // a comment; not a statement\n\necho \"a b\"", "console", 1).unwrap();
    let words: Vec<Vec<&str>> =
        parsed.iter().map(|s| s.words.iter().map(|w| w.text.as_str()).collect()).collect();
    assert_eq!(words, vec![vec!["view", "8"], vec!["echo", "hi"], vec!["echo", "a b"]]);
    assert_eq!(parsed[2].origin.line, 3, "the third statement is on the third line");
    assert!(parsed[2].words[1].quoted);
}

#[test]
fn a_quoted_body_carries_its_own_semicolons_and_escaped_quotes() {
    let parsed = parse(r#"alias go "bind k \"echo x\"; view 4""#, "console", 1).unwrap();
    assert_eq!(parsed.len(), 1);
    assert_eq!(parsed[0].words[2].text, r#"bind k "echo x"; view 4"#);
}

#[test]
fn an_unclosed_quote_is_an_error_at_the_line_it_opened_on() {
    let error = parse("echo a\necho \"b\nc", "cfg/x.cfg", 1).unwrap_err();
    assert_eq!(error.origin.line, 2);
    assert_eq!(error.to_string(), "cfg/x.cfg:2: a quote is opened here and never closed");
}

#[test]
fn a_script_longer_than_the_limit_is_refused_before_it_runs() {
    let text = "echo x;".repeat(MAX_SCRIPT_BYTES / 7 + 1);
    assert!(parse(&text, "console", 1).is_err());
}

#[test]
fn a_setting_is_a_variable_and_a_variable_set_and_added_reads_back() {
    let mut machine = Machine::new();
    let mut bench = Bench::with_view();
    run(&mut machine, &mut bench, "set $n 2; add $n 3; echo $n; echo $view");
    assert_eq!(bench.replies(), vec!["5", "12"]);
    assert_eq!(machine.var("n"), Some("5"));
}

#[test]
fn setting_a_settings_variable_goes_through_its_command() {
    let mut machine = Machine::new();
    let mut bench = Bench::with_view();
    run(&mut machine, &mut bench, "set $view 8");
    assert_eq!(bench.ran, vec!["view 8"]);
    assert_eq!(bench.settings["view"], "8");
}

#[test]
fn an_unknown_variable_is_an_error_naming_it() {
    let mut machine = Machine::new();
    let mut bench = Bench::default();
    run(&mut machine, &mut bench, "echo $nothing");
    assert_eq!(bench.errors(), vec!["console:1: there is no variable $nothing"]);
}

#[test]
fn if_compares_numbers_as_numbers_and_takes_its_else() {
    let mut machine = Machine::new();
    let mut bench = Bench::with_view();
    run(
        &mut machine,
        &mut bench,
        r#"if $view >= 10 "echo far"; if 9 < 10 "echo nine"; if $view == 3 "echo near" else "echo not near"; if soft == SOFT "echo same""#,
    );
    assert_eq!(bench.replies(), vec!["far", "nine", "not near", "same"]);
}

#[test]
fn words_cannot_be_ordered_and_saying_so_is_an_error() {
    let mut machine = Machine::new();
    let mut bench = Bench::default();
    run(&mut machine, &mut bench, r#"if soft < off "echo x""#);
    assert_eq!(bench.errors().len(), 1);
    assert!(bench.errors()[0].contains("only numbers are ordered"));
}

#[test]
fn repeat_runs_its_body_that_many_times_in_order() {
    let mut machine = Machine::new();
    let mut bench = Bench::default();
    run(&mut machine, &mut bench, r#"set $i 0; repeat 3 "add $i 1; echo $i"; echo done"#);
    assert_eq!(bench.replies(), vec!["1", "2", "3", "done"]);
}

#[test]
fn a_wait_postpones_the_rest_of_its_script_and_not_the_frame() {
    let mut machine = Machine::new();
    let mut bench = Bench::default();
    machine.submit("echo a; wait 3; echo b", "console").unwrap();
    machine.step(&mut bench, 1.0 / 60.0);
    assert_eq!(bench.replies(), vec!["a"], "the wait held the second echo back");
    machine.step(&mut bench, 1.0 / 60.0);
    machine.step(&mut bench, 1.0 / 60.0);
    assert_eq!(bench.replies(), vec!["a"]);
    machine.step(&mut bench, 1.0 / 60.0);
    assert_eq!(bench.replies(), vec!["a", "b"], "three frames later");
    assert!(!machine.busy());
}

#[test]
fn a_wait_in_seconds_is_counted_in_the_frames_own_time() {
    let mut machine = Machine::new();
    let mut bench = Bench::default();
    machine.submit("wait 0.5s; echo late", "console").unwrap();
    for _ in 0..4 {
        machine.step(&mut bench, 0.1);
    }
    assert!(bench.replies().is_empty());
    machine.step(&mut bench, 0.1);
    machine.step(&mut bench, 0.1);
    assert_eq!(bench.replies(), vec!["late"]);
}

#[test]
fn a_wait_in_one_script_does_not_hold_up_another() {
    let mut machine = Machine::new();
    let mut bench = Bench::default();
    machine.submit("wait 100; echo slow", "console").unwrap();
    machine.submit("echo quick", "bind f5").unwrap();
    machine.step(&mut bench, 1.0 / 60.0);
    machine.step(&mut bench, 1.0 / 60.0);
    assert_eq!(bench.replies(), vec!["quick"]);
}

#[test]
fn an_alias_that_calls_itself_is_stopped_at_the_depth_limit() {
    let mut machine = Machine::new();
    let mut bench = Bench::default();
    let frames = run(&mut machine, &mut bench, r#"alias loop "ping; loop"; loop"#);
    assert!(frames < 10, "stopped at once, not when the frame budget ran out");
    assert_eq!(bench.errors().len(), 1);
    assert!(bench.errors()[0].contains("nested more than 16 deep"), "{:?}", bench.errors());
    assert_eq!(bench.ran.len(), MAX_DEPTH as usize);
}

#[test]
fn a_script_of_a_million_statements_is_stopped_by_the_total_step_limit() {
    let mut machine = Machine::new();
    let mut bench = Bench::default();
    // Two levels deep, so the depth limit never sees it, and a thousand
    // queued at a time, so the queue limit does not either: only the total
    // stands between this and a minute of frames spent pinging.
    run(&mut machine, &mut bench, r#"repeat 1000 "repeat 1000 \"ping\"""#);
    assert!(bench.errors().iter().any(|e| e.contains("statements")), "{:?}", bench.errors());
    assert!(bench.ran.len() < MAX_STEPS as usize);
}

#[test]
fn a_frame_runs_no_more_than_its_budget_and_the_rest_carries_on() {
    let mut machine = Machine::new();
    let mut bench = Bench::default();
    machine.submit(r#"repeat 600 "ping""#, "console").unwrap();
    machine.step(&mut bench, 1.0 / 60.0);
    assert_eq!(bench.ran.len(), STEPS_PER_FRAME as usize - 1, "the repeat itself was one of the steps");
    while machine.busy() {
        machine.step(&mut bench, 1.0 / 60.0);
    }
    assert_eq!(bench.ran.len(), 600);
}

#[test]
fn an_error_in_a_cfg_names_its_file_and_line_and_stops_that_script() {
    let mut machine = Machine::new();
    let mut bench = Bench::default();
    bench.files.insert("autoexec.cfg".into(), "ping\n// two\nveiw 8\nping".into());
    run(&mut machine, &mut bench, "exec autoexec");
    assert_eq!(bench.errors(), vec!["cfg/autoexec.cfg:3: unknown command 'veiw'"]);
    assert_eq!(bench.ran, vec!["ping"], "nothing after the error ran");
}

#[test]
fn an_error_in_an_alias_body_names_the_line_the_alias_was_written_on() {
    let mut machine = Machine::new();
    let mut bench = Bench::default();
    bench.files.insert("a.cfg".into(), "\n\nalias broken \"ping; nope\"".into());
    run(&mut machine, &mut bench, "exec a; broken");
    assert_eq!(bench.errors(), vec!["cfg/a.cfg:3: unknown command 'nope'"]);
}

#[test]
fn exec_refuses_every_way_out_of_the_cfg_folder() {
    for name in [
        "../client_settings.toml",
        "a/../../b",
        "..\\x",
        "/etc/passwd",
        "\\\\server\\share\\x",
        "C:\\Windows\\x",
        "c:x",
        "x:stream",
        "",
        "   ",
    ] {
        assert!(cfg_path(name).is_err(), "{name:?} was let through");
    }
    assert_eq!(cfg_path("autoexec"), Ok("autoexec.cfg".to_string()));
    assert_eq!(cfg_path("bench/night.cfg"), Ok("bench/night.cfg".to_string()));
    assert_eq!(cfg_path("bench\\night"), Ok("bench/night.cfg".to_string()));
    assert_eq!(cfg_path("./notes.txt"), Ok("notes.txt".to_string()));
}

#[test]
fn a_refused_exec_path_is_an_error_in_the_script_not_a_read() {
    let mut machine = Machine::new();
    let mut bench = Bench::default();
    bench.files.insert("../client_settings.toml".into(), "ping".into());
    run(&mut machine, &mut bench, "exec ../client_settings.toml");
    assert!(bench.ran.is_empty());
    assert_eq!(bench.errors().len(), 1);
    assert!(bench.errors()[0].contains("'..' is refused"));
}

#[test]
fn an_alias_may_not_hide_a_command_or_a_word_of_the_language() {
    let mut machine = Machine::new();
    let mut bench = Bench::default();
    run(&mut machine, &mut bench, r#"alias view "ping""#);
    run(&mut machine, &mut bench, r#"alias wait "ping""#);
    assert_eq!(bench.errors().len(), 2);
}

#[test]
fn a_held_bind_runs_plus_on_the_press_and_minus_on_the_release() {
    let mut machine = Machine::new();
    let mut bench = Bench::with_view();
    run(&mut machine, &mut bench, r#"alias +zoom "view 4"; alias -zoom "view 12"; bind MOUSE4 "+zoom""#);
    assert!(machine.key("mouse4", true).unwrap());
    while machine.busy() {
        machine.step(&mut bench, 1.0 / 60.0);
    }
    assert_eq!(bench.settings["view"], "4");
    assert!(machine.key("MOUSE4", false).unwrap());
    while machine.busy() {
        machine.step(&mut bench, 1.0 / 60.0);
    }
    assert_eq!(bench.settings["view"], "12");
}

#[test]
fn a_plain_bind_runs_on_the_press_only_and_an_unbound_key_is_left_alone() {
    let mut machine = Machine::new();
    let mut bench = Bench::default();
    run(&mut machine, &mut bench, r#"bind f5 "ping; echo pressed""#);
    assert!(machine.key("f5", true).unwrap());
    assert!(machine.key("f5", false).unwrap());
    assert!(!machine.key("k", true).unwrap(), "k is not bound");
    while machine.busy() {
        machine.step(&mut bench, 1.0 / 60.0);
    }
    assert_eq!(bench.replies(), vec!["pressed"]);
}

#[test]
fn bind_refuses_a_key_it_does_not_know() {
    let mut machine = Machine::new();
    let mut bench = Bench::default();
    run(&mut machine, &mut bench, r#"bind banana "ping""#);
    assert_eq!(bench.errors().len(), 1);
    assert_eq!(machine.binds().count(), 0);
}

#[test]
fn a_command_name_is_read_in_any_case() {
    let mut machine = Machine::new();
    let mut bench = Bench::with_view();
    run(&mut machine, &mut bench, "VIEW 6");
    assert_eq!(bench.settings["view"], "6");
}

#[test]
fn too_many_scripts_at_once_is_refused_rather_than_queued_for_ever() {
    let mut machine = Machine::new();
    for _ in 0..MAX_TASKS {
        machine.submit("wait 100", "bind k").unwrap();
    }
    assert!(machine.submit("wait 100", "bind k").is_err());
    assert_eq!(machine.stop_all(), MAX_TASKS);
}

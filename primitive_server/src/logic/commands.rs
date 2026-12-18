//! Server commands, from two sources:
//!
//! * the server's own stdin (operator, full permissions)
//! * a player's chat message starting with `/` (player permissions)
//!
//! Both go through the same parser and the same dispatcher, so a command
//! can't accidentally exist for one and not the other, and permissions
//! are checked in exactly one place.
//!
//! Parsing is deliberately separated from execution: `parse` is a pure
//! function over a string, so the whole surface -- unknown commands,
//! missing arguments, bad numbers, permission levels -- is testable
//! without a running server, a socket, or a world.

use std::fmt;

use primitive_shared::protocol::PlayerId;

/// Who is asking. Operators type into the server console; players type
/// into chat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Permission {
    Player,
    Operator,
}

/// Which of the two a caller holds, from the two facts that decide it:
/// whether this is a world of their own, and what the profiles say about
/// their UUID (`None` for a connection that has not got one).
///
/// **One rule, because it is now asked in two places.** It has always been
/// worked out where a chat line arrives; the give menu asks the same
/// question outright before it draws itself
/// (`protocol::ClientMessage::AmIAnOperator`). Written twice, the menu and
/// the command could disagree about who may run `/give` -- a page that
/// opens and then refuses, or worse, one that hides itself from somebody
/// the server would have obeyed.
pub fn permission_for(local_operator: bool, profile_says_operator: Option<bool>) -> Permission {
    // Свой мир: единственный игрок — оператор по построению. См.
    // `RunOptions::local_operator`.
    if local_operator || profile_says_operator == Some(true) {
        return Permission::Operator;
    }
    // No profile, no authority. Unreachable in practice -- the UUID is set
    // before the handle is published -- but the fallback that costs
    // nothing is the one that grants nothing.
    Permission::Player
}

#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    Help,
    /// Who's online.
    List,
    /// Everyone the server has ever seen: names, UUIDs, and where they
    /// left off.
    Profiles,
    /// Broadcast a message to everyone.
    Say(String),
    /// Report or set the time of day (0.0..1.0, or a named phase).
    Time(Option<f32>),
    /// Move the world's calendar on to a day of the year (`0..40`), the
    /// hour kept -- the `PRIMITIVE_SEASON_DAY` hook's own arithmetic
    /// (`season_day_ahead` in `lib.rs`), while the world runs.
    ///
    /// **Forward only**, for the hook's reason: a clock run backwards hands
    /// everything that counts days -- a crop, a drying rack, a herd's
    /// absence -- a negative age. So day 5 asked for on day 12 is day 5 of
    /// next year, and it is saved with the world like any day lived through.
    /// Operator-only like `/time`: it is a much bigger hand on the clock.
    Season(f32),
    /// Report or set the weather.
    ///
    /// The same shape as `/time` and for the same reason: an operator
    /// wants to know what the sky is doing far more often than they want
    /// to change it, so the reporting form is the one without an
    /// argument and the one anybody may run.
    ///
    /// `Some(None)` is `/weather auto`: hand the sky back to the
    /// countdown after it has been held somewhere by hand.
    Weather(Option<Option<primitive_shared::weather::Weather>>),
    /// Where the caller is.
    Where,
    /// Teleport to absolute coordinates.
    Teleport { x: f32, y: f32, z: f32 },
    /// Teleport to the world spawn.
    Spawn,
    /// Teleport to the nearest chunk of a named biome.
    ///
    /// **An operator's command and a test tool before it is anything
    /// else.** "Does the bog look right" and "do wolves spawn in a taiga"
    /// are questions that used to cost twenty minutes of walking or a
    /// world generated until one appeared under the spawn point, and a
    /// scenario cannot walk at all. It carries the name as typed rather
    /// than a parsed `Biome` for one reason: an unknown name has to come
    /// back as a list of the ones that exist, and the list belongs with
    /// the reply rather than with the parser.
    BiomeTeleport { biome: String },
    /// Throw a bolt of lightning: at the top of a named column, or --
    /// with no argument -- wherever the storm would have put one near
    /// the caller (`logic::lightning::Storm::draw`).
    ///
    /// **Because a bolt cannot be waited for.** It falls about once a
    /// minute and only in a storm, which is fine for a player and
    /// useless for everybody who has to *check* what it does: a
    /// scenario cannot wait five minutes, and a phone cannot be driven
    /// at all (see CLAUDE.md on why anything that has to be verified has
    /// to be reachable from a command or an environment variable). The
    /// column form is the deterministic one -- plant a tree, strike it,
    /// assert it burns.
    ///
    /// It does not need a storm overhead, deliberately: an operator
    /// asking for a bolt has said what they want more plainly than the
    /// sky could.
    Lightning { at: Option<(i32, i32)> },
    /// Shake the ground: near the caller, or under a named column, at a
    /// strength from nought to one (`logic::upheaval`).
    ///
    /// **For `/lightning`'s reason**: a quake by the mountains comes a few
    /// times in a long game, and a scenario, a phone under test and an
    /// operator showing a friend what one is cannot wait for it. It comes
    /// with its rumble first, like any other -- a command is not a reason
    /// to skip the warning.
    Quake { at: Option<(i32, i32)>, strength: Option<f32> },
    /// Report or hold the drought: `None` reports what the summer is doing
    /// where the caller stands; `Some(Some(s))` holds a drought of that
    /// severity everywhere; `Some(None)` hands it back to the seed's
    /// calendar (`drought::Drought::held`).
    Drought(Option<Option<f32>>),
    /// Report or set how often the ground moves on its own
    /// (`upheaval::Frequency`).
    Events(Option<primitive_shared::upheaval::Frequency>),
    /// Server counters: uptime, players, chunks, ticks.
    Stats,
    /// What is extending this server: the scripted plugins and the
    /// native mods, with what each of them says about itself.
    ///
    /// One command for both, because from an operator's side they are
    /// one question -- "what is running here" -- and two commands would
    /// mean somebody diagnosing a strange server has to know which kind
    /// of thing to suspect before they can look.
    Extensions,
    /// Flush the world to disk now.
    Save,
    /// Put blocks straight into the caller's pack.
    ///
    /// Operator-only, and the one command that can make something out of
    /// nothing -- which is exactly why it is worth having: testing what
    /// happens to a chest full of stone should not require mining a
    /// chest full of stone.
    Give { block: String, count: u32 },
    /// Disconnect a player by name.
    Kick { username: String, reason: String },
    /// Hand a player the console's permissions, by name.
    ///
    /// The one command that changes who may run commands, which makes
    /// it the one command whose permission check matters most: a player
    /// who could run it would be a player who could grant themselves
    /// everything else in this list. Hence `Operator`, like `give` and
    /// for the same reason -- except that where `give` makes blocks out
    /// of nothing, this makes operators out of nothing.
    Op { username: String },
    /// Take it away again.
    Deop { username: String },
    /// Forget the keys of every device that ever logged in under a name,
    /// so each of them is asked for the password again. Without a name it
    /// is the caller's own -- the thing to do after losing a phone -- and
    /// anybody may; with one it is somebody else's, and only an operator.
    ForgetDevices { username: Option<String> },
    /// Take a player's password and device keys away, for the player who
    /// forgot it. The next login under the name is a first one, which is
    /// why it is an operator's: whoever gets there first chooses the new
    /// password.
    ResetPassword { username: String },
    /// Save and shut down.
    Stop,
    /// Refuse a name at the door from now on, and send it away if it is
    /// here (`admin::Bans`).
    Ban { username: String, reason: String },
    /// Let a banned name in again.
    Unban { username: String },
    /// The names refused at the door.
    Bans,
    /// Move a player: to a place, or to another player.
    ///
    /// **The console's teleport.** `/tp x y z` moves whoever typed it, and
    /// the console is not standing anywhere, so an operator at the server's
    /// own terminal -- or at a panel driving it -- had no way to fetch a
    /// player who fell into a cave or to send one home. Two forms, told
    /// apart by their arguments: four is a name and a place, two is a name
    /// and the name of whoever to stand them beside.
    TeleportPlayer { username: String, to: TeleportTo },
    /// Save, then copy the world folder into its backups
    /// (`admin::backup_root`), as one moment: see `stores::backup`.
    Backup { name: Option<String> },
    /// The backups there are.
    Backups,
    /// Put a backup in the world's place at the next start
    /// (`admin::schedule_restore` says why not now).
    Restore { name: String },
    /// Compile one plugin's script again from its file, keeping what it
    /// stored (`plugins::PluginHost::reload`).
    Reload { plugin: String },
}

/// Where `/tp <player> ...` sends them.
#[derive(Debug, Clone, PartialEq)]
pub enum TeleportTo {
    Place { x: f32, y: f32, z: f32 },
    Player(String),
}

impl Command {
    /// Minimum permission needed to run it.
    pub fn required_permission(&self) -> Permission {
        match self {
            // Read-only or self-affecting: anyone.
            Command::Help
            // Names only, for a player: where everybody stands is the
            // operator's (`run_command`'s `__LIST__`).
            | Command::List
            | Command::Stats
            // Read-only, and worth being open: "what is running on this
            // server" is a question a player is entitled to an answer
            // to, and a server that hid it would be a server where
            // nobody can tell a mod's behaviour from a bug.
            | Command::Extensions
            | Command::Time(None)
            // How often the ground moves is a setting of the server, not a
            // secret of the world.
            | Command::Events(None)
            | Command::ForgetDevices { username: None } => Permission::Player,
            // What nobody in the stone age could know. A player used to
            // read their exact position off `/where`, walk home with all
            // they carried through `/spawn`, and ask `/weather` and
            // `/drought` for a forecast -- and then a coast was never
            // lost, a load never had to be hauled and a sky never had to
            // be read. The world is found by landmarks and the weather by
            // looking up; the operator keeps these as tools for running
            // a server (the host of a singleplayer world is one).
            Command::Where
            // Everyone the server has ever seen and the place each of them
            // logged out at -- which is where they sleep, on a server where
            // anybody may walk up to a sleeping body and empty it. It was
            // a player's command, and it was a map to every bed.
            | Command::Profiles
            | Command::Spawn
            | Command::Weather(None)
            | Command::Drought(None)
            // Anything that affects other people or the world.
            | Command::Say(_)
            | Command::Time(Some(_))
            | Command::Season(_)
            | Command::Weather(Some(_))
            | Command::Teleport { .. }
            // It is a teleport, and it searches: a player who could run
            // it could put themselves anywhere and make the server
            // generate a few thousand columns while they thought about
            // it.
            | Command::BiomeTeleport { .. }
            // It sets fire to things.
            | Command::Lightning { .. }
            // It moves the ground.
            | Command::Quake { .. }
            | Command::Drought(Some(_))
            | Command::Events(Some(_))
            | Command::Save
            | Command::Give { .. }
            | Command::Kick { .. }
            | Command::Op { .. }
            | Command::Deop { .. }
            | Command::ForgetDevices { username: Some(_) }
            | Command::ResetPassword { .. }
            | Command::Stop
            // Who may come in, and where the world's copies are: the
            // server's, not a player's.
            | Command::Ban { .. }
            | Command::Unban { .. }
            | Command::Bans
            | Command::TeleportPlayer { .. }
            | Command::Backup { .. }
            | Command::Backups
            | Command::Restore { .. }
            | Command::Reload { .. } => Permission::Operator,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum ParseError {
    Empty,
    Unknown(String),
    /// Wrong or missing arguments; carries the usage line.
    Usage(&'static str),
    BadNumber(String),
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParseError::Empty => write!(f, "empty command"),
            ParseError::Unknown(name) => {
                write!(f, "unknown command '{name}' -- try /help")
            }
            ParseError::Usage(usage) => write!(f, "usage: {usage}"),
            ParseError::BadNumber(s) => write!(f, "'{s}' is not a number"),
        }
    }
}

pub const HELP_TEXT: &[&str] = &[
    "/help                 - this list",
    "/list                 - who is online",
    "/players              - everyone ever seen, with UUIDs (operator)",
    "/where                - your position (operator)",
    "/spawn                - teleport to spawn (operator)",
    "/stats                - server counters",
    "/mods                 - the plugins and mods that are loaded",
    "/time                 - show the time of day",
    "/time <0..1|day|night|noon|midnight>  - set it (operator)",
    "/season <day 0..40>   - on to that day of the year, forward only (operator)",
    "/weather              - what the sky is doing (operator)",
    "/weather <clear|rain|storm|auto>  - set it (operator)",
    "/tp <x> <y> <z>       - teleport (operator)",
    "/tp <player> <x> <y> <z>  - move a player to a place (operator)",
    "/tp <player> <other>  - move a player to another player (operator)",
    "/biometp <biome>      - teleport to the nearest chunk of it (operator)",
    "/lightning [<x> <z>]  - throw a bolt, here or at a column (operator)",
    "/quake [<x> <z> [0..1]]  - shake the ground, here or at a column (operator)",
    "/drought              - what the summer is doing here (operator)",
    "/drought <0..1|auto>  - hold a drought everywhere, or hand it back (operator)",
    "/events               - how often the ground moves on its own",
    "/events <off|rare|lifelike>  - set it (operator)",
    "/say <message>        - broadcast (operator)",
    "/save                 - flush world, chests and players to disk (operator)",
    "/give <block> [n]     - put blocks in your pack (operator)",
    "/kick <player> [why]  - disconnect someone (operator)",
    "/op <player>          - make someone an operator (operator)",
    "/deop <player>        - take it back (operator)",
    "/forgetdevices        - every device of yours asks for the password again",
    "/forgetdevices <player>  - the same for someone else (operator)",
    "/resetpassword <player>  - take a forgotten password away (operator)",
    "/ban <player> [why]   - refuse a name at the door, and send it away (operator)",
    "/unban <player>       - let a banned name in again (operator)",
    "/bans                 - the names refused at the door (operator)",
    "/backup [name]        - save, then copy the world into its backups (operator)",
    "/backups              - the backups there are (operator)",
    "/restore <name>       - put a backup in the world's place at the next start (operator)",
    "/reload <plugin>      - compile a plugin's script again, keeping what it stored (operator)",
    "/stop                 - save and shut down (operator)",
];

/// Parses one command line. A leading `/` is optional, so the same text
/// works from chat (`/list`) and from the console (`list`).
pub fn parse(line: &str) -> Result<Command, ParseError> {
    let line = line.trim();
    let line = line.strip_prefix('/').unwrap_or(line);
    if line.is_empty() {
        return Err(ParseError::Empty);
    }

    let mut parts = line.split_whitespace();
    let name = parts.next().ok_or(ParseError::Empty)?.to_ascii_lowercase();
    let rest: Vec<&str> = parts.collect();

    match name.as_str() {
        "help" | "?" => Ok(Command::Help),
        "list" | "who" => Ok(Command::List),
        "players" | "profiles" | "whois" => Ok(Command::Profiles),
        "where" | "pos" => Ok(Command::Where),
        "spawn" => Ok(Command::Spawn),
        "stats" | "tps" => Ok(Command::Stats),
        "mods" | "plugins" | "extensions" => Ok(Command::Extensions),
        "save" => Ok(Command::Save),
        "stop" | "quit" | "shutdown" => Ok(Command::Stop),

        "say" | "broadcast" => {
            if rest.is_empty() {
                return Err(ParseError::Usage("/say <message>"));
            }
            Ok(Command::Say(rest.join(" ")))
        }

        "time" => match rest.first() {
            None => Ok(Command::Time(None)),
            Some(arg) => Ok(Command::Time(Some(parse_time(arg)?))),
        },

        "season" => match rest.as_slice() {
            [day] => match day.parse::<f32>() {
                Ok(day) if day.is_finite() && (0.0..primitive_shared::season::YEAR_DAYS).contains(&day) => {
                    Ok(Command::Season(day))
                }
                _ => Err(ParseError::Usage(SEASON_USAGE)),
            },
            _ => Err(ParseError::Usage(SEASON_USAGE)),
        },

        "weather" => match rest.first() {
            None => Ok(Command::Weather(None)),
            Some(arg) if arg.eq_ignore_ascii_case("auto") => Ok(Command::Weather(Some(None))),
            Some(arg) => match primitive_shared::weather::Weather::parse(arg) {
                Some(weather) => Ok(Command::Weather(Some(Some(weather)))),
                // A typo is a refusal rather than silently a clear sky,
                // which is the same rule `Weather::parse` follows and
                // for the same reason: an operator who mistyped "rian"
                // should be told, not quietly given sunshine.
                None => Err(ParseError::Usage("/weather <clear|rain|storm|auto>")),
            },
        },

        "tp" | "teleport" => {
            let coord = |s: &str| {
                s.parse::<f32>()
                    .map_err(|_| ParseError::BadNumber(s.to_string()))
            };
            match rest.len() {
                3 => Ok(Command::Teleport {
                    x: coord(rest[0])?,
                    y: coord(rest[1])?,
                    z: coord(rest[2])?,
                }),
                4 => Ok(Command::TeleportPlayer {
                    username: rest[0].to_string(),
                    to: TeleportTo::Place { x: coord(rest[1])?, y: coord(rest[2])?, z: coord(rest[3])? },
                }),
                // Two numbers are a place with a coordinate missing, not
                // a player called "1" sent to one called "2": refused as
                // the short teleport it is.
                2 if rest.iter().all(|a| a.parse::<f32>().is_ok()) => {
                    Err(ParseError::Usage("/tp <x> <y> <z> | /tp <player> <x> <y> <z> | /tp <player> <other>"))
                }
                2 => Ok(Command::TeleportPlayer {
                    username: rest[0].to_string(),
                    to: TeleportTo::Player(rest[1].to_string()),
                }),
                _ => Err(ParseError::Usage("/tp <x> <y> <z> | /tp <player> <x> <y> <z> | /tp <player> <other>")),
            }
        }

        // A reason's tail is joined, as `/kick`'s is.
        "ban" => {
            if rest.is_empty() {
                return Err(ParseError::Usage("/ban <player> [reason]"));
            }
            Ok(Command::Ban {
                username: rest[0].to_string(),
                reason: if rest.len() > 1 { rest[1..].join(" ") } else { "banned by an operator".to_string() },
            })
        }
        "unban" | "pardon" => match rest.as_slice() {
            [name] => Ok(Command::Unban { username: name.to_string() }),
            _ => Err(ParseError::Usage("/unban <player>")),
        },
        "bans" | "banlist" => Ok(Command::Bans),
        "backup" => match rest.as_slice() {
            [] => Ok(Command::Backup { name: None }),
            [name] => Ok(Command::Backup { name: Some(name.to_string()) }),
            _ => Err(ParseError::Usage("/backup [name]")),
        },
        "backups" => Ok(Command::Backups),
        "restore" => match rest.as_slice() {
            [name] => Ok(Command::Restore { name: name.to_string() }),
            _ => Err(ParseError::Usage("/restore <backup>")),
        },
        "reload" => match rest.as_slice() {
            [plugin] => Ok(Command::Reload { plugin: plugin.to_string() }),
            _ => Err(ParseError::Usage("/reload <plugin>")),
        },

        // The tail is joined rather than refused, so `/biometp snowy
        // peaks` works as well as `/biometp snowy_peaks`: a biome whose
        // name is two words is one a player will type as two words, and
        // a usage error for a name that is on the list the command
        // itself prints would be a command arguing with its own help.
        "biometp" | "biome" => {
            if rest.is_empty() {
                return Err(ParseError::Usage("/biometp <biome>"));
            }
            Ok(Command::BiomeTeleport {
                biome: rest.join(" "),
            })
        }

        "lightning" | "bolt" => match rest.len() {
            0 => Ok(Command::Lightning { at: None }),
            2 => {
                let coord = |s: &str| {
                    s.parse::<i32>()
                        .map_err(|_| ParseError::BadNumber(s.to_string()))
                };
                Ok(Command::Lightning {
                    at: Some((coord(rest[0])?, coord(rest[1])?)),
                })
            }
            // Two, not three: a bolt picks its own height -- the top of
            // the column -- because that is what lightning does and a
            // `y` would only be a way to ask for one inside a hill.
            _ => Err(ParseError::Usage("/lightning [<x> <z>]")),
        },

        "quake" | "earthquake" => {
            let coord = |s: &str| s.parse::<i32>().map_err(|_| ParseError::BadNumber(s.to_string()));
            let strength = |s: &str| {
                s.parse::<f32>()
                    .ok()
                    .filter(|v| v.is_finite() && (0.0..=1.0).contains(v))
                    .ok_or_else(|| ParseError::BadNumber(s.to_string()))
            };
            match rest.len() {
                0 => Ok(Command::Quake { at: None, strength: None }),
                1 => Ok(Command::Quake { at: None, strength: Some(strength(rest[0])?) }),
                2 => Ok(Command::Quake { at: Some((coord(rest[0])?, coord(rest[1])?)), strength: None }),
                3 => Ok(Command::Quake { at: Some((coord(rest[0])?, coord(rest[1])?)), strength: Some(strength(rest[2])?) }),
                _ => Err(ParseError::Usage("/quake [<x> <z>] [0..1]")),
            }
        }

        "drought" => match rest.first() {
            None => Ok(Command::Drought(None)),
            Some(arg) if arg.eq_ignore_ascii_case("auto") => Ok(Command::Drought(Some(None))),
            Some(arg) => match arg.parse::<f32>() {
                Ok(v) if v.is_finite() && (0.0..=1.0).contains(&v) => Ok(Command::Drought(Some(Some(v)))),
                _ => Err(ParseError::Usage("/drought <0..1|auto>")),
            },
        },

        "events" | "ground" => match rest.first() {
            None => Ok(Command::Events(None)),
            Some(arg) => match primitive_shared::upheaval::Frequency::parse(arg) {
                Some(f) => Ok(Command::Events(Some(f))),
                None => Err(ParseError::Usage("/events <off|rare|lifelike>")),
            },
        },

        "give" => {
            if rest.is_empty() || rest.len() > 2 {
                return Err(ParseError::Usage("/give <block> [count]"));
            }
            let count = match rest.get(1) {
                None => 1,
                Some(n) => n
                    .parse::<u32>()
                    .map_err(|_| ParseError::BadNumber(n.to_string()))?,
            };
            Ok(Command::Give {
                block: rest[0].to_ascii_lowercase(),
                count,
            })
        }

        "kick" => {
            if rest.is_empty() {
                return Err(ParseError::Usage("/kick <player> [reason]"));
            }
            Ok(Command::Kick {
                username: rest[0].to_string(),
                reason: if rest.len() > 1 {
                    rest[1..].join(" ")
                } else {
                    "kicked by an operator".to_string()
                },
            })
        }

        // Exactly one argument, unlike `kick`, whose tail is a reason:
        // there is no tail here, and `/op alice bob` is far more likely
        // to be someone expecting two promotions than someone naming a
        // player "alice bob" -- so it is refused rather than half done.
        "op" => {
            if rest.len() != 1 {
                return Err(ParseError::Usage("/op <player>"));
            }
            Ok(Command::Op {
                username: rest[0].to_string(),
            })
        }

        "deop" => {
            if rest.len() != 1 {
                return Err(ParseError::Usage("/deop <player>"));
            }
            Ok(Command::Deop {
                username: rest[0].to_string(),
            })
        }

        "forgetdevices" => match rest.len() {
            0 => Ok(Command::ForgetDevices { username: None }),
            1 => Ok(Command::ForgetDevices {
                username: Some(rest[0].to_string()),
            }),
            _ => Err(ParseError::Usage("/forgetdevices [player]")),
        },

        "resetpassword" => {
            if rest.len() != 1 {
                return Err(ParseError::Usage("/resetpassword <player>"));
            }
            Ok(Command::ResetPassword {
                username: rest[0].to_string(),
            })
        }

        other => Err(ParseError::Unknown(other.to_string())),
    }
}

/// How far `/biometp` looks, in chunks of sixteen columns.
///
/// **Ninety-six chunks is a kilometre and a half each way**, which is far
/// enough to find anything the generator makes at the scale it makes it
/// -- a desert and a taiga are never more than fifteen hundred blocks
/// apart (`no_walk_leads_from_a_taiga_to_a_desert_inside_a_kilometre`),
/// and the rarest biome there is, a bog, is a third of a percent of the
/// world and so has about forty of them in this square.
///
/// And it is bounded because **an unbounded search is a hung server**:
/// `biome_at` is noise rather than a chunk, so it costs no generation,
/// but a spiral with no end asked for a biome the seed does not contain
/// -- and some seeds contain no snowy peaks at all -- would walk until
/// the coordinates overflowed. The reply says how far it looked, so a
/// refusal reads as "not near here" rather than as "no such place".
pub const BIOME_SEARCH_CHUNKS: i32 = 96;

/// Which chunk of `wanted` is nearest, and how many chunks away it is.
///
/// Rings outward from the caller's own chunk, testing the middle column
/// of each: the biome field is smooth (see `worldgen::Biome`, which is
/// derived from three smooth fields), so a chunk whose middle is a bog
/// is a bog, and sampling four corners would cost four times as much to
/// find the same chunk half a ring sooner.
///
/// Ring by ring rather than a square scan sorted afterwards, because the
/// answer is wanted *nearest first* and the far half of a square is
/// thousands of columns that are only looked at to be thrown away.
///
/// A closure rather than a `&World`, so the whole of the search --
/// including that it stops, and including what it does when the biome is
/// under the caller's feet -- is testable against a field somebody drew
/// by hand.
pub fn nearest_biome(
    from_chunk: (i32, i32),
    wanted: primitive_shared::worldgen::Biome,
    biome_at_chunk: impl Fn(i32, i32) -> primitive_shared::worldgen::Biome,
) -> Option<((i32, i32), i32)> {
    for ring in 0..=BIOME_SEARCH_CHUNKS {
        // The edge of the square at this distance. `ring == 0` is the
        // caller's own chunk, which is the answer to `/biometp forest`
        // typed in a forest -- and it has to be, or the command would
        // march somebody out of the place they were asking about.
        for dz in -ring..=ring {
            for dx in -ring..=ring {
                if dx.abs() != ring && dz.abs() != ring {
                    continue;
                }
                let at = (from_chunk.0 + dx, from_chunk.1 + dz);
                if biome_at_chunk(at.0, at.1) == wanted {
                    return Some((at, ring));
                }
            }
        }
    }
    None
}

/// What `/season` says to a day it cannot take: the range, and that the
/// calendar only goes forward -- so nobody asks for day 3 on day 7 expecting
/// to go back four.
const SEASON_USAGE: &str = "/season <day of the year, 0 to 40> -- the clock only goes forward, to the next time the year reaches that day";

/// Accepts either a raw 0..1 fraction or a named phase. Named phases
/// exist because "0.75" is not how anyone thinks about sunset.
fn parse_time(arg: &str) -> Result<f32, ParseError> {
    match arg.to_ascii_lowercase().as_str() {
        "midnight" => Ok(0.0),
        "sunrise" | "dawn" => Ok(0.25),
        "day" | "noon" => Ok(0.5),
        "sunset" | "dusk" => Ok(0.75),
        "night" => Ok(0.85),
        other => {
            let value: f32 = other
                .parse()
                .map_err(|_| ParseError::BadNumber(other.to_string()))?;
            if !value.is_finite() {
                return Err(ParseError::BadNumber(other.to_string()));
            }
            Ok(value.rem_euclid(1.0))
        }
    }
}

/// What the caller should do with the result. Kept as data rather than
/// having the command mutate the world directly, so dispatch stays
/// testable and the side effects all happen in one place in `main.rs`.
#[derive(Debug, Clone, PartialEq)]
pub enum Response {
    /// Text back to whoever asked.
    Reply(Vec<String>),
    /// Text to everyone.
    Broadcast(String),
    SetTime(f32),
    /// Move the calendar on to this day of the year. See `Command::Season`.
    SetSeasonDay(f32),
    /// Set the weather, or -- for `None` -- hand it back to the
    /// countdown. See `Command::Weather`.
    SetWeather(Option<primitive_shared::weather::Weather>),
    TeleportSelf { x: f32, y: f32, z: f32 },
    TeleportSelfToSpawn,
    /// Find the nearest chunk of this biome and stand the caller in it.
    /// The name is still unparsed here: see `Command::BiomeTeleport`.
    TeleportSelfToBiome { biome: String },
    /// Throw a bolt at a column, or near the caller. See
    /// `Command::Lightning`.
    Lightning { at: Option<(i32, i32)> },
    /// Shake the ground here or at a column. See `Command::Quake`.
    Quake { at: Option<(i32, i32)>, strength: f32 },
    /// Hold a drought, or hand it back. See `Command::Drought`.
    SetDrought(Option<f32>),
    /// How often the ground moves. See `Command::Events`.
    SetEvents(primitive_shared::upheaval::Frequency),
    Kick { username: String, reason: String },
    /// Grant (`operator`) or revoke operator rights for a named player.
    ///
    /// One variant with a flag rather than two, because everything the
    /// caller then has to do -- find the profile, refuse an unknown
    /// name, notice it was already so, tell both parties -- is the same
    /// work in both directions, and splitting it would only duplicate
    /// that.
    SetOperator { username: String, operator: bool },
    /// Forget a name's device keys -- the caller's own for `None`.
    ForgetDevices { username: Option<String> },
    /// Take a name's password and device keys away.
    ResetPassword { username: String },
    /// Put `count` of a block, named as `types::block_name` names it,
    /// into the caller's pack.
    Give { block: String, count: u32 },
    Save,
    Stop,
    Ban { username: String, reason: String },
    Unban { username: String },
    TeleportPlayer { username: String, to: TeleportTo },
    Backup { name: Option<String> },
    Restore { name: String },
    Reload { plugin: String },
    Denied(String),
}

/// Turns a parsed command into an action, enforcing permissions.
/// `caller` is `None` for the console.
pub fn authorize(command: Command, permission: Permission, caller: Option<PlayerId>) -> Response {
    if permission < command.required_permission() {
        // "operator-only" is the phrase the give page reads a refusal by;
        // the second half says why a player is not told, so a refusal of
        // `/where` reads as the world's rule rather than a broken command.
        let why = match command {
            Command::Where => " -- find your way by landmarks",
            Command::Spawn => " -- the way home is walked",
            Command::Weather(None) | Command::Drought(None) => " -- read the sky",
            _ => "",
        };
        return Response::Denied(format!(
            "'{}' is operator-only{why}",
            command_name(&command)
        ));
    }

    match command {
        Command::Help => Response::Reply(HELP_TEXT.iter().map(|s| s.to_string()).collect()),
        Command::List => Response::Reply(vec!["__LIST__".to_string()]),
        Command::Profiles => Response::Reply(vec!["__PROFILES__".to_string()]),
        Command::Stats => Response::Reply(vec!["__STATS__".to_string()]),
        Command::Extensions => Response::Reply(vec!["__EXTENSIONS__".to_string()]),
        Command::Where => {
            if caller.is_none() {
                // The console isn't standing anywhere.
                Response::Reply(vec!["the console has no position".to_string()])
            } else {
                Response::Reply(vec!["__WHERE__".to_string()])
            }
        }
        Command::Spawn => {
            if caller.is_none() {
                Response::Reply(vec!["the console can't teleport".to_string()])
            } else {
                Response::TeleportSelfToSpawn
            }
        }
        Command::Teleport { x, y, z } => {
            if caller.is_none() {
                Response::Reply(vec!["the console can't teleport".to_string()])
            } else {
                Response::TeleportSelf { x, y, z }
            }
        }
        Command::BiomeTeleport { biome } => {
            if caller.is_none() {
                Response::Reply(vec!["the console can't teleport".to_string()])
            } else {
                Response::TeleportSelfToBiome { biome }
            }
        }
        // The console may throw one at a named column; it may not throw
        // one "here", because it is not standing anywhere.
        Command::Lightning { at } => match (at, caller) {
            (None, None) => Response::Reply(vec!["the console is not standing anywhere: /lightning <x> <z>".to_string()]),
            (at, _) => Response::Lightning { at },
        },
        // The console has nowhere to stand for a quake "here".
        Command::Quake { at, strength } => match (at, caller) {
            (None, None) => Response::Reply(vec!["the console is not standing anywhere: /quake <x> <z>".to_string()]),
            (at, _) => Response::Quake { at, strength: strength.unwrap_or(0.7) },
        },
        Command::Drought(None) => Response::Reply(vec!["__DROUGHT__".to_string()]),
        Command::Drought(Some(held)) => Response::SetDrought(held),
        Command::Events(None) => Response::Reply(vec!["__EVENTS__".to_string()]),
        Command::Events(Some(f)) => Response::SetEvents(f),
        Command::Give { block, count } => {
            if caller.is_none() {
                // The console has no pack to put anything in.
                Response::Reply(vec!["the console cannot carry anything".to_string()])
            } else {
                Response::Give { block, count }
            }
        }
        Command::Say(text) => Response::Broadcast(text),
        Command::Time(None) => Response::Reply(vec!["__TIME__".to_string()]),
        Command::Time(Some(t)) => Response::SetTime(t),
        Command::Season(day) => Response::SetSeasonDay(day),
        Command::Weather(None) => Response::Reply(vec!["__WEATHER__".to_string()]),
        Command::Weather(Some(weather)) => Response::SetWeather(weather),
        Command::Save => Response::Save,
        Command::Kick { username, reason } => Response::Kick { username, reason },
        Command::Op { username } => Response::SetOperator {
            username,
            operator: true,
        },
        Command::Deop { username } => Response::SetOperator {
            username,
            operator: false,
        },
        Command::ForgetDevices { username: None } if caller.is_none() => {
            Response::Reply(vec!["the console has no devices: /forgetdevices <player>".to_string()])
        }
        Command::ForgetDevices { username } => Response::ForgetDevices { username },
        Command::ResetPassword { username } => Response::ResetPassword { username },
        Command::Stop => Response::Stop,
        Command::Ban { username, reason } => Response::Ban { username, reason },
        Command::Unban { username } => Response::Unban { username },
        Command::Bans => Response::Reply(vec!["__BANS__".to_string()]),
        Command::TeleportPlayer { username, to } => Response::TeleportPlayer { username, to },
        Command::Backup { name } => Response::Backup { name },
        Command::Backups => Response::Reply(vec!["__BACKUPS__".to_string()]),
        Command::Restore { name } => Response::Restore { name },
        Command::Reload { plugin } => Response::Reload { plugin },
    }
}

fn command_name(command: &Command) -> &'static str {
    match command {
        Command::Help => "help",
        Command::List => "list",
        Command::Profiles => "players",
        Command::Say(_) => "say",
        Command::Time(_) => "time",
        Command::Season(_) => "season",
        Command::Weather(_) => "weather",
        Command::Where => "where",
        Command::Teleport { .. } => "tp",
        Command::Spawn => "spawn",
        Command::BiomeTeleport { .. } => "biometp",
        Command::Lightning { .. } => "lightning",
        Command::Quake { .. } => "quake",
        Command::Drought(_) => "drought",
        Command::Events(_) => "events",
        Command::Stats => "stats",
        Command::Extensions => "mods",
        Command::Save => "save",
        Command::Give { .. } => "give",
        Command::Kick { .. } => "kick",
        Command::Op { .. } => "op",
        Command::Deop { .. } => "deop",
        Command::ForgetDevices { .. } => "forgetdevices",
        Command::ResetPassword { .. } => "resetpassword",
        Command::Stop => "stop",
        Command::Ban { .. } => "ban",
        Command::Unban { .. } => "unban",
        Command::Bans => "bans",
        Command::TeleportPlayer { .. } => "tp",
        Command::Backup { .. } => "backup",
        Command::Backups => "backups",
        Command::Restore { .. } => "restore",
        Command::Reload { .. } => "reload",
    }
}

#[cfg(test)]
#[path = "commands_tests.rs"]
mod tests;

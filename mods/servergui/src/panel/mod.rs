//! **What the panel knows**, with no egui in it.
//!
//! Every rule of the window lives here -- what the log shows under a filter,
//! what Tab completes to, which settings may be applied now and which wait
//! for a restart, what a button's console line is and why a button is not
//! offered -- so that it is tested by calling methods, headless. `ui` only
//! draws this and calls back into it; a test that finds a rule there has
//! found a rule in the wrong place.
//!
//! Rejected: **egui's own state as the model** (an `egui::Memory` id per
//! field, the strings held by the widgets). It is what an egui program
//! usually does and it would have made every test a frame of a real egui
//! context with simulated key presses -- possible, and a test of egui's
//! input handling rather than of the panel.

pub mod console;
pub mod files;
pub mod players;
pub mod settings;
pub mod stats;

use crate::source::Source;

/// The panel's tabs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Console,
    Settings,
    Players,
    Statistics,
    Extensions,
    World,
    Editors,
}

impl Tab {
    pub const ALL: [Tab; 7] =
        [Tab::Console, Tab::Settings, Tab::Players, Tab::Statistics, Tab::Extensions, Tab::World, Tab::Editors];

    pub fn name(self) -> &'static str {
        match self {
            Tab::Console => "Console",
            Tab::Settings => "Settings",
            Tab::Players => "Players",
            Tab::Statistics => "Statistics",
            Tab::Extensions => "Plugins & mods",
            Tab::World => "World & backups",
            Tab::Editors => "Editors",
        }
    }
}

/// Everything the window shows, and what it is doing.
pub struct Panel {
    pub tab: Tab,
    pub console: console::Console,
    pub settings: settings::SettingsPanel,
    pub players: players::PlayersPanel,
    pub stats: stats::Stats,
    pub extensions: files::ExtensionsPanel,
    pub world: files::WorldPanel,
    pub editors: files::Editors,
    /// When the slow things (players, counters, the lists) were last asked
    /// for, in the window's seconds.
    last_slow: Option<f64>,
}

/// How often the slow things are asked for. The log is read every frame --
/// it is one lock and the lines since the last read -- and everything else
/// once a second, which is how often anything on those pages changes.
pub const SLOW_EVERY: f64 = 1.0;

impl Panel {
    pub fn new(src: &dyn Source) -> Panel {
        let mut panel = Panel {
            tab: Tab::Console,
            console: console::Console::default(),
            settings: settings::SettingsPanel::load(src),
            players: players::PlayersPanel::default(),
            stats: stats::Stats::default(),
            extensions: files::ExtensionsPanel::default(),
            world: files::WorldPanel::default(),
            editors: files::Editors::scan(src),
            last_slow: None,
        };
        panel.console.pull(src);
        panel
    }

    /// Brings the panel up to date: the log every call, the rest once a
    /// [`SLOW_EVERY`]. `now` is the window's clock in seconds.
    pub fn refresh(&mut self, src: &dyn Source, now: f64) {
        self.console.pull(src);
        self.players.collect_answers();
        self.world.collect_answers();
        self.extensions.collect_answers();
        self.settings.collect_answers();
        if self.last_slow.is_some_and(|at| now - at < SLOW_EVERY) {
            return;
        }
        self.last_slow = Some(now);
        self.players.refresh(src);
        self.stats.push(src.sample(), crate::memory::resident_bytes());
        self.extensions.refresh(src);
        self.world.refresh(src);
    }
}

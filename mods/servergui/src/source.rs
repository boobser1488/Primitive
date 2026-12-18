//! Everything the panel asks of the server, in one place.
//!
//! A trait rather than the `Context` itself so the panel and its drawing can
//! be driven by a test with canned players and a log -- and so the list of
//! what the window reaches into is one screen long. The real one is
//! `Arc<Context>`, below, and every method of it is a call into
//! `primitive_server::admin` that takes its locks for the call and no longer
//! (see that module for why a mod's copy of the server's code can make them).

use std::path::PathBuf;
use std::sync::Arc;

use primitive_server::admin::{self, BackupInfo, LogLine, PlayerRow, Sample, SlotRow, Ticket};
use primitive_server::settings::ServerSettings;
use primitive_server::Context;
use primitive_shared::protocol::ExtensionList;

/// A Rust mod the server loaded, as the panel lists it.
#[derive(Clone, Debug, PartialEq)]
pub struct RustModRow {
    pub name: String,
    pub version: String,
    pub side: String,
}

pub trait Source {
    /// Log lines numbered `cursor` or later.
    fn log_since(&self, cursor: u64) -> Vec<LogLine>;
    /// A console line, run by the server as if typed into its terminal.
    fn submit(&self, line: &str) -> Ticket;
    fn players(&self) -> Vec<PlayerRow>;
    fn inventory(&self, username: &str) -> Option<Vec<SlotRow>>;
    fn sample(&self) -> Sample;
    fn extensions(&self) -> ExtensionList;
    fn rust_mods(&self) -> Vec<RustModRow>;
    /// The settings the server is running with -- not the file, which may
    /// have been saved since.
    fn settings(&self) -> ServerSettings;
    /// The file the server reads its settings from.
    fn settings_path(&self) -> PathBuf;
    fn world_dir(&self) -> Option<PathBuf>;
    fn plugin_dir(&self) -> PathBuf;
    fn backups(&self) -> Vec<BackupInfo>;
    /// The server has been asked to stop: the window goes.
    fn stopping(&self) -> bool;
    fn server_name(&self) -> String;
}

impl Source for Arc<Context> {
    fn log_since(&self, cursor: u64) -> Vec<LogLine> {
        self.admin.log.since(cursor)
    }

    fn submit(&self, line: &str) -> Ticket {
        self.admin.console.submit(line)
    }

    fn players(&self) -> Vec<PlayerRow> {
        admin::players(self)
    }

    fn inventory(&self, username: &str) -> Option<Vec<SlotRow>> {
        admin::inventory(self, username)
    }

    fn sample(&self) -> Sample {
        admin::sample(self)
    }

    fn extensions(&self) -> ExtensionList {
        primitive_server::extension_list(self)
    }

    fn rust_mods(&self) -> Vec<RustModRow> {
        self.options
            .rust_mods
            .map(|set| {
                set.mods
                    .iter()
                    .map(|m| RustModRow {
                        name: m.tag.name.clone(),
                        version: m.tag.version.clone(),
                        side: format!("{:?}", m.side),
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    fn settings(&self) -> ServerSettings {
        self.settings.clone()
    }

    fn settings_path(&self) -> PathBuf {
        primitive_server::settings::path().to_path_buf()
    }

    fn world_dir(&self) -> Option<PathBuf> {
        self.world_dir.clone()
    }

    fn plugin_dir(&self) -> PathBuf {
        PathBuf::from(&self.settings.plugin_dir)
    }

    fn backups(&self) -> Vec<BackupInfo> {
        self.world_dir.as_deref().map(admin::backups).unwrap_or_default()
    }

    fn stopping(&self) -> bool {
        self.is_shutting_down()
    }

    fn server_name(&self) -> String {
        self.settings.server_name.clone()
    }
}

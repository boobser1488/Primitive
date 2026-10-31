//! The settings: every field of the server's file, its note, a box for it,
//! and the two ways a change goes out.
//!
//! **Apply** is for the few settings a running server takes from a command
//! (`settings::Field::live`): the file is written and the command run, so the
//! server and the file agree at once. **Save, needs restart** is everything
//! else: the file is written, the server goes on with what it read at its
//! start, and the row says so until it is restarted. Both refuse a value the
//! server would not use as given (`ServerSettings::with_value`), with the
//! reason under the box, and neither writes anything then.

use std::path::PathBuf;

use primitive_server::admin::Ticket;
use primitive_server::settings::{self, Field, FieldKind, ServerSettings};

use crate::source::Source;

pub struct SettingRow {
    pub field: Field,
    /// What the running server uses.
    pub running: String,
    /// What the file says now.
    pub saved: String,
    /// What is in the box.
    pub edit: String,
    /// Why the last Apply or Save was refused.
    pub error: Option<String>,
}

impl SettingRow {
    pub fn is_live(&self) -> bool {
        self.field.live.is_some()
    }

    /// The box differs from the file.
    pub fn is_edited(&self) -> bool {
        self.edit.trim() != self.saved
    }

    /// The file differs from what the server runs with: saved, and waiting
    /// for a restart.
    pub fn waits_for_restart(&self) -> bool {
        self.saved != self.running
    }
}

pub struct SettingsPanel {
    pub rows: Vec<SettingRow>,
    pub path: PathBuf,
    /// The file as it was last read or written, for writing the next change
    /// into without losing a comment.
    text: String,
    /// What the last action said, and whether it went well.
    pub message: Option<(bool, String)>,
    /// Answers to live commands, still coming.
    pending: Vec<(String, Ticket)>,
    /// Only rows whose key or note contains this.
    pub search: String,
}

/// How a value is shown in a box: as the file writes it, strings without
/// their quotes for a plain text box.
pub fn show(kind: FieldKind, value: Option<&toml::Value>) -> String {
    match (kind, value) {
        (_, None) => String::new(),
        (FieldKind::Text, Some(toml::Value::String(s))) => s.clone(),
        (_, Some(v)) => v.to_string(),
    }
}

impl SettingsPanel {
    pub fn load(src: &dyn Source) -> SettingsPanel {
        let path = src.settings_path();
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let running = src.settings();
        let mut panel = SettingsPanel {
            rows: Vec::new(),
            path,
            text,
            message: None,
            pending: Vec::new(),
            search: String::new(),
        };
        panel.rebuild(&running);
        panel
    }

    /// The file's settings: what a change is checked against, so that the
    /// other values in the file -- not the running ones -- decide whether
    /// it makes sense (`client_timeout_secs` is clamped against the
    /// keepalive the file says).
    fn file_settings(&self) -> Result<ServerSettings, String> {
        if self.text.trim().is_empty() {
            return Ok(ServerSettings::default());
        }
        toml::from_str(&self.text).map_err(|e| format!("{} does not read: {}", self.path.display(), e.message()))
    }

    fn rebuild(&mut self, running: &ServerSettings) {
        let file = self.file_settings().unwrap_or_else(|_| running.clone());
        self.rows = settings::fields()
            .into_iter()
            .map(|field| {
                let saved = show(field.kind, file.value_of(field.key).as_ref());
                SettingRow {
                    running: show(field.kind, running.value_of(field.key).as_ref()),
                    edit: saved.clone(),
                    saved,
                    error: None,
                    field,
                }
            })
            .collect();
    }

    /// Rows the search lets through, by index.
    pub fn visible(&self) -> Vec<usize> {
        let search = self.search.trim().to_lowercase();
        (0..self.rows.len())
            .filter(|&i| {
                search.is_empty()
                    || self.rows[i].field.key.to_lowercase().contains(&search)
                    || self.rows[i].field.note.to_lowercase().contains(&search)
            })
            .collect()
    }

    /// The value in row `i`'s box, checked: read as its kind, and accepted
    /// by the server's own rules. The settings it would make, or why not.
    pub fn check(&self, i: usize) -> Result<(toml::Value, ServerSettings), String> {
        let row = &self.rows[i];
        let value = settings::parse_value(row.field.kind, &row.edit)?;
        let changed = self.file_settings()?.with_value(row.field.key, value.clone())?;
        Ok((value, changed))
    }

    /// Writes row `i`'s value into the file, keeping every other line.
    fn write(&mut self, i: usize) -> Result<toml::Value, String> {
        let (value, _) = self.check(i)?;
        let text = settings::set_in_text(&self.text, self.rows[i].field.key, &value);
        // Read back before it is written: whatever `set_in_text` did, the
        // file on disk must stay a file the server can read.
        toml::from_str::<ServerSettings>(&text).map_err(|e| format!("the file would not read: {}", e.message()))?;
        write_whole(&self.path, &text)?;
        self.text = text;
        let row = &mut self.rows[i];
        row.saved = show(row.field.kind, Some(&value));
        row.edit = row.saved.clone();
        row.error = None;
        Ok(value)
    }

    /// **Save, needs restart**: the file only.
    pub fn save(&mut self, i: usize) -> Result<String, String> {
        let said = match self.write(i) {
            Ok(_) => Ok(format!(
                "{} saved to {}; the server uses it from its next start",
                self.rows[i].field.key,
                self.path.display()
            )),
            Err(why) => {
                self.rows[i].error = Some(why.clone());
                Err(why)
            }
        };
        self.message = Some((said.is_ok(), said.clone().unwrap_or_else(|e| e)));
        said
    }

    /// **Apply**: the file, and the command that changes the running
    /// server. Refused for a row that is not live -- the button is not
    /// offered for one, and this says why if it is asked anyway.
    pub fn apply(&mut self, i: usize, src: &dyn Source) -> Result<String, String> {
        let Some(command) = self.rows[i].field.live else {
            let why = format!("{} is read only at the start: Save, then restart the server", self.rows[i].field.key);
            self.message = Some((false, why.clone()));
            return Err(why);
        };
        let said = match self.write(i) {
            Ok(value) => {
                let line = command(&value.to_string());
                let ticket = src.submit(&line);
                self.pending.push((line.clone(), ticket));
                let row = &mut self.rows[i];
                row.running = row.saved.clone();
                Ok(format!("{} saved and applied: {line}", row.field.key))
            }
            Err(why) => {
                self.rows[i].error = Some(why.clone());
                Err(why)
            }
        };
        self.message = Some((said.is_ok(), said.clone().unwrap_or_else(|e| e)));
        said
    }

    /// The server's answer to an Apply, once it has one.
    pub fn collect_answers(&mut self) {
        self.pending.retain(|(line, ticket)| match ticket.answer() {
            Some(answer) => {
                self.message = Some((true, format!("{line}: {}", answer.join(" "))));
                false
            }
            None => true,
        });
    }

    /// The box back to what the file says.
    pub fn revert(&mut self, i: usize) {
        let row = &mut self.rows[i];
        row.edit = row.saved.clone();
        row.error = None;
    }

    /// The file read again -- after the text editor saved it, say.
    pub fn reload(&mut self, src: &dyn Source) {
        self.text = std::fs::read_to_string(&self.path).unwrap_or_default();
        self.rebuild(&src.settings());
    }
}

/// A file written whole or not at all: a `.tmp` beside it, then a rename.
/// The server's own rule for its files (`stores::put_now`), for the same
/// reason -- a settings file cut in half by a full disk is a server that
/// starts on defaults.
pub fn write_whole(path: &std::path::Path, text: &str) -> Result<(), String> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    std::fs::write(&tmp, text).map_err(|e| format!("{}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("{}: {e}", path.display()))
}

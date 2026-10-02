//! The style sheet as a document: edited in place, undone exactly, saved
//! as the smallest change.
//!
//! ## Why `toml_edit` and not `toml` + serde
//!
//! `assets/ui/style.toml` is read by a person as much as by the game: every
//! number carries a comment saying what it is for. Deserialising it into
//! `style::Style` and serialising that back would write a file with every
//! comment gone and every key reordered -- and the first save from the
//! editor would be a diff of the whole file, which nobody can review. A
//! `toml_edit` document keeps the text it was read from and changes only
//! the values it is told to, so a save that moved one button is a diff of
//! one table.
//!
//! ## Why undo keeps text and not operations
//!
//! Every step back is the document's *text* as it was. Inverting operations
//! would be shorter to store and would be one more thing to get wrong; a
//! sheet is three kilobytes and a session of editing is a few hundred
//! steps. "Undo restores the file exactly" is then true by construction,
//! which is the property worth having.

use std::path::{Path, PathBuf};

use primitive::editor_api::style::{Override, Style};
use toml_edit::{Array, DocumentMut, Item, Table, Value};

pub struct Sheet {
    pub path: PathBuf,
    doc: DocumentMut,
    /// What is on disk, so the window can say whether there is anything
    /// to save.
    saved: String,
    undo: Vec<String>,
    redo: Vec<String>,
    /// The text when the gesture under way began (`begin`), so a drag that
    /// ended where it started leaves nothing on the undo stack.
    pending: Option<String>,
    /// The file on disk ends its lines `\r\n` (a Windows checkout). The
    /// document is edited with `\n` and written back the way it came: a
    /// save that turned every line ending over would be a diff of the
    /// whole file for one moved button.
    crlf: bool,
}

/// Four decimals: a hundredth of an interface pixel at 1080 lines, and
/// what keeps `0.03` from being written `0.029999999329447746` because it
/// passed through an `f32`.
pub fn tidy(value: f64) -> f64 {
    let v = (value * 10_000.0).round() / 10_000.0;
    if v == 0.0 { 0.0 } else { v }
}

impl Sheet {
    pub fn open(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut sheet = Self::from_text(&text)?;
        sheet.path = path.to_path_buf();
        Ok(sheet)
    }

    pub fn from_text(text: &str) -> Result<Self, String> {
        let crlf = text.contains("\r\n");
        let doc: DocumentMut = text.replace("\r\n", "\n").parse().map_err(|e: toml_edit::TomlError| e.to_string())?;
        Style::parse(text)?;
        Ok(Self {
            path: PathBuf::new(),
            doc,
            saved: text.to_string(),
            undo: Vec::new(),
            redo: Vec::new(),
            pending: None,
            crlf,
        })
    }

    pub fn text(&self) -> String {
        let text = self.doc.to_string();
        if self.crlf {
            text.replace('\n', "\r\n")
        } else {
            text
        }
    }

    /// The sheet as the game would read it.
    pub fn style(&self) -> Result<Style, String> {
        Style::parse(&self.text())
    }

    pub fn dirty(&self) -> bool {
        self.text() != self.saved
    }

    #[cfg(test)]
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    // ---- gestures ----

    /// A change is about to start: a click, or the press of a drag.
    pub fn begin(&mut self) {
        if self.pending.is_none() {
            self.pending = Some(self.text());
        }
    }

    /// The change is finished. One undo step, if it changed anything.
    pub fn commit(&mut self) {
        if let Some(before) = self.pending.take() {
            if before != self.text() {
                self.undo.push(before);
                self.redo.clear();
            }
        }
    }

    /// A one-shot edit: `begin`, `change`, `commit`.
    pub fn edit(&mut self, change: impl FnOnce(&mut Self)) {
        self.begin();
        change(self);
        self.commit();
    }

    pub fn undo(&mut self) -> bool {
        self.commit();
        let Some(text) = self.undo.pop() else { return false };
        self.redo.push(self.text());
        self.replace(&text);
        true
    }

    pub fn redo(&mut self) -> bool {
        self.commit();
        let Some(text) = self.redo.pop() else { return false };
        self.undo.push(self.text());
        self.replace(&text);
        true
    }

    fn replace(&mut self, text: &str) {
        if let Ok(doc) = text.replace("\r\n", "\n").parse() {
            self.doc = doc;
        }
    }

    /// Writes the sheet. A running game re-reads it within half a second.
    pub fn save(&mut self) -> Result<(), String> {
        self.commit();
        let text = self.text();
        Style::parse(&text).map_err(|e| format!("not saved, the sheet would not load: {e}"))?;
        std::fs::write(&self.path, &text).map_err(|e| format!("{}: {e}", self.path.display()))?;
        self.saved = text;
        Ok(())
    }

    /// Back to what is on disk -- itself a step that can be undone.
    pub fn revert(&mut self) -> Result<(), String> {
        let text = std::fs::read_to_string(&self.path).map_err(|e| e.to_string())?;
        Style::parse(&text)?;
        self.edit(|s| s.replace(&text));
        self.saved = text;
        Ok(())
    }

    // ---- values ----

    pub fn number(&self, table: &str, key: &str) -> Option<f64> {
        let item = self.doc.get(table)?.get(key)?;
        item.as_float().or_else(|| item.as_integer().map(|i| i as f64))
    }

    pub fn set_number(&mut self, table: &str, key: &str, value: f64) {
        self.set_in(&[table], key, Value::from(tidy(value)));
    }

    pub fn string(&self, path: &[&str], key: &str) -> Option<String> {
        let mut item = self.doc.as_item();
        for part in path {
            item = item.get(part)?;
        }
        item.get(key)?.as_str().map(str::to_string)
    }

    pub fn set_string(&mut self, path: &[&str], key: &str, value: &str) {
        self.set_in(path, key, Value::from(value));
    }

    /// Sets `key` under the tables `path`, keeping the comment that was
    /// beside the old value -- `body = 0.90  # anything read as language`
    /// stays a line with its comment on it.
    fn set_in(&mut self, path: &[&str], key: &str, mut value: Value) {
        let mut table = self.doc.as_table_mut();
        for part in path {
            if !table.contains_key(part) {
                let mut fresh = Table::new();
                fresh.set_implicit(true);
                table.insert(part, Item::Table(fresh));
            }
            let Some(next) = table.get_mut(part).and_then(Item::as_table_mut) else { return };
            table = next;
        }
        if let Some(old) = table.get(key).and_then(Item::as_value) {
            *value.decor_mut() = old.decor().clone();
        }
        table.insert(key, Item::Value(value));
    }

    // ---- elements ----

    /// The override the sheet holds for `id`, as the game reads it.
    pub fn element(&self, id: &str) -> Override {
        self.style().ok().and_then(|s| s.element.get(id).cloned()).unwrap_or_default()
    }

    fn element_table(&mut self, id: &str) -> &mut Table {
        if !self.doc.contains_key("element") {
            let mut element = Table::new();
            // `[element."main.play"]` rather than an empty `[element]`
            // header standing over it.
            element.set_implicit(true);
            self.doc.insert("element", Item::Table(element));
        }
        let trailing = self.doc.trailing().as_str().unwrap_or("").to_string();
        let element = self.doc["element"].as_table_mut().expect("element is a table");
        if !element.contains_key(id) {
            let mut table = Table::new();
            // The sheet ends in a comment explaining overrides. A new table
            // goes *under* it, carrying it as its own prefix, rather than
            // between the materials and the explanation of what follows.
            let first = element.is_empty() && !trailing.trim().is_empty();
            if first {
                table.decor_mut().set_prefix(format!("{}\n", trailing.trim_end()) + "\n");
            }
            element.insert(id, Item::Table(table));
            if first {
                self.doc.set_trailing("");
            }
        }
        self.doc["element"][id].as_table_mut().expect("an element is a table")
    }

    pub fn set_pair(&mut self, id: &str, key: &str, pair: Option<[f64; 2]>) {
        match pair {
            Some([a, b]) if tidy(a) != 0.0 || tidy(b) != 0.0 => {
                let mut array = Array::new();
                array.push(tidy(a));
                array.push(tidy(b));
                self.element_table(id).insert(key, toml_edit::value(array));
            }
            // A zero offset is no offset: written down it would be a line
            // in the file that says nothing.
            _ => self.remove_field(id, key),
        }
    }

    pub fn set_scale(&mut self, id: &str, scale: Option<f64>) {
        match scale {
            Some(s) if (tidy(s) - 1.0).abs() > 1e-9 => {
                self.element_table(id).insert("scale", toml_edit::value(tidy(s)));
            }
            _ => self.remove_field(id, "scale"),
        }
    }

    pub fn set_colour(&mut self, id: &str, hex: Option<&str>) {
        match hex {
            Some(h) => {
                self.element_table(id).insert("colour", toml_edit::value(h));
            }
            None => self.remove_field(id, "colour"),
        }
    }

    pub fn set_hidden(&mut self, id: &str, hidden: bool) {
        if hidden {
            self.element_table(id).insert("hidden", toml_edit::value(true));
        } else {
            self.remove_field(id, "hidden");
        }
    }

    fn remove_field(&mut self, id: &str, key: &str) {
        let Some(element) = self.doc.get_mut("element").and_then(Item::as_table_mut) else { return };
        let empty = match element.get_mut(id).and_then(Item::as_table_mut) {
            Some(table) => {
                table.remove(key);
                table.is_empty()
            }
            None => return,
        };
        if empty {
            self.reset(id);
        }
    }

    /// Every override `id` has, gone.
    pub fn reset(&mut self, id: &str) {
        let Some(element) = self.doc.get_mut("element").and_then(Item::as_table_mut) else { return };
        let Some(Item::Table(gone)) = element.remove(id) else { return };
        // The explanation it carried (see `element_table`) passes to the
        // next table, or back to the end of the file.
        let prefix = gone.decor().prefix().and_then(|p| p.as_str()).unwrap_or("").to_string();
        if prefix.trim().is_empty() {
            return;
        }
        if let Some((_, Item::Table(next))) = element.iter_mut().next() {
            next.decor_mut().set_prefix(prefix);
            return;
        }
        self.doc.set_trailing(format!("\n{}", prefix.trim_end_matches('\n').trim_start_matches('\n')) + "\n");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn the_sheet() -> Sheet {
        Sheet::from_text(primitive::editor_api::style::DEFAULT_SHEET).expect("the shipped sheet opens")
    }

    #[test]
    fn moving_an_element_keeps_every_comment_and_changes_nothing_else() {
        let mut sheet = the_sheet();
        sheet.edit(|s| s.set_pair("main.open_worlds", "offset", Some([0.05, -0.02])));
        let after = sheet.text();
        let before = primitive::editor_api::style::DEFAULT_SHEET;
        for line in before.lines().filter(|l| l.trim_start().starts_with('#')) {
            assert!(after.contains(line), "the comment {line:?} did not survive a save");
        }
        assert!(after.starts_with(before.trim_end()), "something above the new table changed:\n{after}");
        assert!(
            after.replace("\r\n", "\n").ends_with("[element.\"main.open_worlds\"]\noffset = [0.05, -0.02]\n"),
            "the new table is not under the comment that explains it:\n{after}"
        );
        assert_eq!(sheet.element("main.open_worlds").offset, Some([0.05, -0.02]));
    }

    #[test]
    fn a_windows_checkout_keeps_its_line_endings_and_a_unix_one_keeps_its_own() {
        let unix = primitive::editor_api::style::DEFAULT_SHEET.replace("\r\n", "\n");
        let windows = unix.replace('\n', "\r\n");
        for text in [unix, windows] {
            let mut sheet = Sheet::from_text(&text).unwrap();
            sheet.edit(|s| s.set_number("space", "gap", 0.02));
            let after = sheet.text();
            assert_eq!(after.lines().count(), text.lines().count());
            assert_eq!(after.matches("\r\n").count(), text.matches("\r\n").count(), "the line endings were turned over");
        }
    }

    #[test]
    fn a_changed_size_keeps_the_comment_beside_it() {
        let mut sheet = the_sheet();
        sheet.edit(|s| s.set_number("type", "body", 0.95));
        assert!(sheet.text().contains("body = 0.95        # anything read as language -- the default"), "{}", sheet.text());
    }

    #[test]
    fn undo_restores_the_file_exactly_and_redo_puts_the_change_back() {
        let mut sheet = the_sheet();
        let original = sheet.text();
        sheet.edit(|s| s.set_pair("main.open_worlds", "offset", Some([0.1, 0.0])));
        sheet.edit(|s| s.set_number("space", "pad", 0.05));
        sheet.edit(|s| s.set_hidden("main.quit", true));
        let changed = sheet.text();
        while sheet.undo() {}
        assert_eq!(sheet.text(), original, "undo did not put the file back byte for byte");
        while sheet.redo() {}
        assert_eq!(sheet.text(), changed);
    }

    #[test]
    fn a_drag_that_ends_where_it_began_is_not_an_undo_step() {
        let mut sheet = the_sheet();
        sheet.begin();
        sheet.set_pair("main.play", "offset", Some([0.2, 0.0]));
        sheet.set_pair("main.play", "offset", None);
        sheet.commit();
        assert!(!sheet.can_undo());
    }

    #[test]
    fn resetting_an_element_takes_its_table_out_of_the_file() {
        let mut sheet = the_sheet();
        let original = sheet.text();
        sheet.edit(|s| {
            s.set_pair("main.play", "offset", Some([0.2, 0.0]));
            s.set_scale("main.play", Some(1.2));
        });
        sheet.edit(|s| s.reset("main.play"));
        assert_eq!(sheet.element("main.play"), Override::default());
        assert!(!sheet.text().contains("main.play"), "{}", sheet.text());
        // The empty `element` table it was in is implicit, so it writes nothing.
        assert_eq!(sheet.text(), original);
    }

    #[test]
    fn saving_writes_what_the_game_reads_and_revert_reads_it_back() {
        let dir = std::env::temp_dir().join(format!("primitive-ui-editor-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("style.toml");
        std::fs::write(&path, primitive::editor_api::style::DEFAULT_SHEET).unwrap();
        let mut sheet = Sheet::open(&path).unwrap();
        sheet.edit(|s| s.set_colour("main.title", Some("#ff8800")));
        assert!(sheet.dirty());
        sheet.save().unwrap();
        assert!(!sheet.dirty());
        let on_disk = std::fs::read_to_string(&path).unwrap();
        let read = Style::parse(&on_disk).expect("the game reads what the editor saved");
        assert!(read.element.contains_key("main.title"));
        sheet.edit(|s| s.set_number("type", "title", 2.0));
        sheet.revert().unwrap();
        assert_eq!(sheet.text(), on_disk);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

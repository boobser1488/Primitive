//! **A shader specialised by text**: the two edits a game makes to one of
//! this crate's shaders before compiling it -- a block between two marker
//! lines swapped for its own, and the value of one named declaration
//! written over.
//!
//! The way `atlas::AtlasSplit::specialise` already rewrites the fetch, and
//! for the same reason: a WGSL module in wgpu 0.19 has no specialisation
//! constants a pipeline can set (overrides arrived later and are not on
//! GLES), and a shader that reads its look out of a uniform pays a load on
//! every fragment for numbers that never change in a session. Text is
//! rewritten once, at pipeline creation, and the compiled module is the one
//! a hand-edited file would have given.
//!
//! **Each edit is checked, not hoped for.** A marker or a name that is not
//! in the text exactly once panics with its name: an edit that silently
//! matched nothing is a game drawn in the engine's defaults with nobody
//! told, and one that matched twice is a shader nobody wrote.
//!
//! **Line endings are the source's.** A checkout on Windows reads every
//! included shader with CRLF; a block handed in with LF (`grade::shared_block`
//! makes them one) is written back with the source's, so the text a test
//! reads round the edit is the text it would have read in the file.

/// `source` with the text from the line `from` up to (not including) the
/// line `to` replaced by `block`, which starts with `from` itself -- what
/// `grade::shared_block` returns for the same markers.
pub fn splice(source: &str, from: &str, to: &str, block: &str) -> String {
    assert!(block.starts_with(from), "the block handed in does not start with its marker `{from}`");
    let start = only(source, from);
    let end = start + only(&source[start..], to);
    let block = in_endings_of(source, block);
    let mut out = String::with_capacity(source.len() + block.len());
    out.push_str(&source[..start]);
    out.push_str(&block);
    out.push_str(&source[end..]);
    out
}

/// `source` with the value of the declaration `name` -- a `const name:` or
/// a `var<private> name:` at the start of a line -- replaced by `value`,
/// the text between `=` and `;`.
pub fn set_value(source: &str, name: &str, value: &str) -> String {
    let mut found = 0;
    let mut out = String::with_capacity(source.len() + value.len());
    for line in source.split_inclusive('\n') {
        let declares = [format!("const {name}:"), format!("var<private> {name}:")].iter().any(|head| line.starts_with(head.as_str()));
        if declares {
            found += 1;
            let equals = line.find('=').unwrap_or_else(|| panic!("`{name}` is declared without a value"));
            let semicolon = line.rfind(';').unwrap_or_else(|| panic!("`{name}`'s declaration does not end on its line"));
            out.push_str(&line[..equals + 1]);
            out.push(' ');
            out.push_str(value);
            out.push_str(&line[semicolon..]);
        } else {
            out.push_str(line);
        }
    }
    assert_eq!(found, 1, "`{name}` is declared {found} times, not once");
    out
}

/// Where `marker` starts in `text`, which has to hold it exactly once.
fn only(text: &str, marker: &str) -> usize {
    let at = text.find(marker).unwrap_or_else(|| panic!("the shader has no `{marker}`"));
    assert!(text[at + marker.len()..].find(marker).is_none(), "the shader has `{marker}` twice");
    at
}

/// `block` with the line endings `source` uses.
fn in_endings_of(source: &str, block: &str) -> String {
    let plain = block.replace("\r\n", "\n");
    if source.contains("\r\n") {
        plain.replace('\n', "\r\n")
    } else {
        plain
    }
}

#[cfg(test)]
#[path = "wgsl_tests.rs"]
mod tests;

//! The desktop program.
//!
//! Three lines, and that is the whole of it. The game is a library --
//! see `lib.rs` -- because Android does not run programs: it loads a
//! shared object into a process the system already started and calls
//! `android_main` inside it. Rather than keep two arrangements of the
//! same code, there is one library and two thin ways in, and this is
//! the one a desktop uses.

// **A window program, not a console program**: no black window of log
// lines opens beside the game. The console is a setting now -- see
// `platform::console` for why, and for why a pipe or a file still gets
// every line.
#![windows_subsystem = "windows"]

fn main() -> std::process::ExitCode {
    #[cfg(target_os = "macos")]
    if let Err(error) = enter_bundle_data_dir() {
        eprintln!("Cannot open Primitive's data directory: {error}");
        return std::process::ExitCode::FAILURE;
    }
    primitive::desktop_main()
}

// Finder starts bundles in /. Keep saves across upgrades and leave
// non-bundled (cargo/command-line) launches in their working directory.
#[cfg(target_os = "macos")]
fn enter_bundle_data_dir() -> std::io::Result<()> {
    let exe = std::env::current_exe()?;
    if exe.ends_with("Contents/MacOS/primitive_client") {
        let home = std::env::var_os("HOME").filter(|v| !v.is_empty())
            .ok_or_else(|| std::io::Error::other("HOME is not set"))?;
        let data = std::path::PathBuf::from(home).join("Library/Application Support/Primitive");
        std::fs::create_dir_all(&data)?;
        std::env::set_current_dir(data)?;
    }
    Ok(())
}

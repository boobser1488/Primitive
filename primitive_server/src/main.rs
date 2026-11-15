//! The standalone `primitive_server` binary.
//!
//! Deliberately thin. Everything the server does lives in the library
//! next to this file, because the game client runs the same code
//! in-process for singleplayer -- see the crate docs for why that is one
//! implementation rather than two.

use primitive_server::settings::ServerSettings;
use primitive_server::RunOptions;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // A dedicated server only: see the function for why not the embedded one.
    primitive_server::ask_for_a_dedicated_servers_share();
    let settings = ServerSettings::load_or_default();
    // **Each stage of a new world's making in the log**, as it begins
    // (`worldgen::making`): a new globe is seconds of work before the
    // server listens, and a console that says nothing for that long reads
    // as a server that hung. Here and not in the library: the game's own
    // server, inside the client, has a screen for this instead.
    primitive_shared::worldgen::making::listen(|stage| println!("[world] making a new world: {}...", stage.name()));
    // **The window is not a record**: an operator who catches a bug on the
    // screen has to photograph it. The same lines go to server.log here,
    // and only this binary asks for that -- a test run or the game's own
    // server must not leave a file behind.
    primitive_server::run(settings, RunOptions::standalone().also_logging_to("server.log")).await
}

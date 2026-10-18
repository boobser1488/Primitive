//! A ping from the client every two seconds, a pong back from the server.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use primitive::rustmod::{ClientRegistrar, Frame, Heard};
use primitive_server::rustmod::ServerRegistrar;
use primitive_server::Context;
use primitive_shared::protocol::PlayerId;

pub const PING: &str = "ping_pong:ping";
pub const PONG: &str = "ping_pong:pong";

/// How often the client asks, in seconds.
const EVERY: f32 = 2.0;

/// Pings the server has heard, and pongs the client has heard back.
///
/// **A mod's state is its own statics**, which is the one kind of static a
/// mod may keep: the game's statics in a mod are copies nobody else reads
/// (`primitive_shared::rustmod`), but these are the mod's, and in a
/// singleplayer world both halves are the one library and see one count.
pub static PINGS_HEARD: AtomicU32 = AtomicU32::new(0);
pub static PONGS_HEARD: AtomicU32 = AtomicU32::new(0);

/// Seconds since the last ping, and the number of the next.
static CLOCK: Mutex<(f32, u32)> = Mutex::new((EVERY, 0));

pub fn client(registrar: &mut ClientRegistrar) {
    registrar.on_frame(frame);
    if let Err(why) = registrar.on_message(PONG, pong) {
        eprintln!("[ping_pong] {why}");
    }
}

pub fn server(registrar: &mut ServerRegistrar) {
    if let Err(why) = registrar.on_message(PING, ping) {
        eprintln!("[ping_pong] {why}");
    }
}

fn frame(frame: &mut Frame) {
    let mut clock = CLOCK.lock().unwrap_or_else(|e| e.into_inner());
    clock.0 += frame.dt;
    if clock.0 < EVERY {
        return;
    }
    clock.0 = 0.0;
    let number = clock.1;
    clock.1 += 1;
    primitive::rustmod::send(frame.net, PING, number.to_le_bytes().to_vec());
}

/// The server's half: count it, and send the same number back.
fn ping(ctx: &Arc<Context>, from: PlayerId, bytes: &[u8]) {
    PINGS_HEARD.fetch_add(1, Ordering::Relaxed);
    primitive_server::rustmod::send_to(ctx, from, PONG, bytes.to_vec());
}

/// The client's half: count it, and say the first one out loud.
fn pong(_heard: &mut Heard, bytes: &[u8]) {
    let n = PONGS_HEARD.fetch_add(1, Ordering::Relaxed);
    if n == 0 {
        let number = bytes.get(..4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).unwrap_or(0);
        println!("[ping_pong] pong {number} came back from the server");
    }
}

//! A plugin's password errands, run after the plugins' lock is let go.
//!
//! A script asks (`check_player_password`, `set_player_password`,
//! `change_player_password`) and is answered later in `on_password(player,
//! then, ok)`; see `plugins::PasswordJob` for why it is not answered on the
//! spot. Here is everything between: who is asking, whether they may, the
//! argon2 run in the process-wide queue, and the answer.
//!
//! **What may be done is decided here, by the core**, whatever the script
//! that asked believes:
//!
//! * Somebody at the door may not set a password on a name that has one.
//!   The plugin that ships offers "choose a password" only to a name
//!   without one, but a plugin with that check backwards would let anybody
//!   who typed a name take it over.
//! * Nobody may give an **operator's** name a password unless they already
//!   proved that name (`PlayerHandle::proven`). An operator whose name has
//!   no password -- one from before passwords, or one an operator reset --
//!   was otherwise anybody's: the login plugin offers a name without a
//!   password "choose one", and whoever arrived first chose it and came in
//!   with the operator's rights, by password, which is exactly what the
//!   rights are believed on.

use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use primitive_shared::protocol::{DisconnectReason, PlayerId};

use crate::logic::credentials::Check;
use crate::logic::plugins::{PasswordJob, Value};
use crate::Context;

/// Players with an errand under way.
///
/// **One at a time each.** A person waits for the answer before they type
/// again; a client that does not is asking for argon2 runs, and the queue
/// they wait in is everybody's -- one player's backlog would be every
/// login's wait. A second errand while the first is running is dropped.
#[derive(Default)]
pub struct InFlight(Mutex<HashSet<PlayerId>>);

impl InFlight {
    fn claim(&self, player: PlayerId) -> bool {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).insert(player)
    }

    fn release(&self, player: PlayerId) {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).remove(&player);
    }
}

/// Who is asking: their name, and whether they are still at the door.
fn who(ctx: &Context, player: PlayerId) -> Option<(String, bool, bool)> {
    if let Some(pending) = ctx.gate.get(player) {
        return Some((pending.username.clone(), true, false));
    }
    ctx.registry.get(player).map(|h| (h.username.clone(), false, h.proven))
}

/// What the errand came to, before the plugin is told.
struct Outcome {
    ok: bool,
    /// The core's own word on it, for the log: never a password.
    note: Option<String>,
    /// Too many wrong answers in a row: the wait, in seconds.
    shut: Option<u32>,
}

impl Outcome {
    fn no(note: impl Into<String>) -> Self {
        Self { ok: false, note: Some(note.into()), shut: None }
    }
}

fn checked(check: Check) -> Outcome {
    match check {
        Check::Right => Outcome { ok: true, note: None, shut: None },
        Check::Wrong | Check::NoPassword => Outcome { ok: false, note: None, shut: None },
        Check::Shut(wait) => Outcome { ok: false, note: None, shut: Some(wait) },
    }
}

/// Starts an errand. Returns at once; the plugin hears in `on_password`.
pub(crate) fn begin(ctx: &Arc<Context>, player: PlayerId, job: PasswordJob, then: String) {
    let Some((name, at_door, proven)) = who(ctx, player) else { return };

    // The rules, first and cheaply: an errand refused here never costs a
    // hash, and its answer goes back on the same footing as any other.
    let refused = match &job {
        PasswordJob::Set(_) if at_door && ctx.credentials.has_password(&name) => {
            Some("they have one and are not let in yet")
        }
        PasswordJob::Set(_) | PasswordJob::Change { .. } if !proven && is_operator(ctx, &name) => {
            Some("an operator's name gets a password only from a session that proved it")
        }
        _ => None,
    };
    if let Some(why) = refused {
        answer(ctx, player, &name, then, Outcome::no(format!("set_player_password refused for {name}: {why}")));
        return;
    }
    if !ctx.password_jobs.claim(player) {
        return;
    }

    let credentials = Arc::clone(&ctx.credentials);
    let who_for = name.clone();
    let run = move || -> Outcome {
        let name = who_for;
        match job {
            PasswordJob::Check(password) => checked(credentials.check_password(&name, &password.0)),
            // At the door it is a *first* password, decided under the
            // table's own lock (`set_first_password`).
            PasswordJob::Set(password) if at_door => match credentials.set_first_password(&name, &password.0) {
                Ok(()) => Outcome { ok: true, note: None, shut: None },
                Err(problem) => Outcome::no(format!("set_player_password for {name}: {problem}")),
            },
            PasswordJob::Set(password) => match credentials.set_password(&name, &password.0) {
                Ok(()) => Outcome { ok: true, note: None, shut: None },
                Err(problem) => Outcome::no(format!("set_player_password for {name}: {problem}")),
            },
            PasswordJob::Change { old, new } => {
                let old = checked(credentials.check_password(&name, &old.0));
                if !old.ok {
                    return old;
                }
                match credentials.set_password(&name, &new.0) {
                    Ok(()) => Outcome { ok: true, note: None, shut: None },
                    Err(problem) => Outcome::no(format!("change_player_password for {name}: {problem}")),
                }
            }
        }
    };

    // On the runtime when there is one -- the door and every hook a
    // connection fires are -- so nothing waits for the hash but the
    // errand. A caller with no runtime (a tool, a test's plain thread)
    // runs it where it is: still after the plugins' lock was let go.
    match tokio::runtime::Handle::try_current() {
        Ok(runtime) => {
            let ctx = Arc::clone(ctx);
            runtime.spawn(async move {
                let outcome = crate::logic::credentials::off_the_runtime(run)
                    .await
                    .unwrap_or_else(|| Outcome::no("the password errand failed"));
                ctx.password_jobs.release(player);
                answer(&ctx, player, &name, then, outcome);
            });
        }
        Err(_) => {
            let outcome = run();
            ctx.password_jobs.release(player);
            answer(ctx, player, &name, then, outcome);
        }
    }
}

fn is_operator(ctx: &Context, name: &str) -> bool {
    let uuid = crate::logic::profiles::Uuid::of_name(name);
    ctx.profiles.lock().unwrap_or_else(|e| e.into_inner()).is_operator(uuid)
}

/// Tells the door and the plugin what the errand came to.
fn answer(ctx: &Arc<Context>, player: PlayerId, name: &str, then: String, outcome: Outcome) {
    if let Some(note) = &outcome.note {
        if ctx.options.logging {
            println!("[auth] {note}");
        }
    }
    if let Some(pending) = ctx.gate.get(player) {
        // Typing it, or choosing it, is as good as knowing it: the device
        // that did is the device handed a key on the way in.
        if outcome.ok && pending.username == name {
            pending.password_ok.store(true, std::sync::atomic::Ordering::Release);
        }
        if let Some(wait_secs) = outcome.shut {
            pending.tell(crate::net::gate::Word::Refuse(DisconnectReason::TooManyAttempts { wait_secs }));
        }
    }
    crate::fire_plugin_hook(
        ctx,
        "on_password",
        vec![Value::Int(player as i64), Value::Text(then), Value::Bool(outcome.ok)],
        None,
    );
}

#[cfg(test)]
#[path = "password_jobs_tests.rs"]
mod tests;

//! The door: players who have connected and not yet been let in.
//!
//! ## Why "not let in" means *not in the world at all*
//!
//! Somebody who has said a name and not yet proved it is held here, in
//! the lobby, and not in the registry. They have no handle, no position,
//! no pack and no chunk subscriptions -- so there is nothing for any of
//! the four hundred paths that act on a player to act on, and nothing any
//! of them must remember to check. The only messages read from them are
//! the answers to a window and the keepalive (`allowed_before_entry`);
//! everything else is dropped unread.
//!
//! Rejected: **a flag on an ordinary player** -- in the world, at their
//! saved place, with a check at the top of every action. It was the
//! obvious shape and it leaks in two ways before a single action is tried.
//! The world they are standing in is the *owner's* world around the
//! owner's last position: `Welcome` carries that position, and the chunks
//! streamed to fill it show it, so anybody who types a name learns where
//! its owner sleeps. And every new action written after the gate would be
//! a new place to forget the check -- a gate that is right today and
//! wrong after the next feature. Here there is nothing to forget: the
//! profile is not even read until the player is let in.
//!
//! ## Who decides
//!
//! The core holds the door; a plugin says when to open it. `on_join_unverified`
//! hands a plugin the newcomer, the plugin opens windows and checks
//! passwords through the core's functions, and `mark_verified` is the
//! word that lets them through. The core alone decides that nobody gets
//! in *without* the word when the server asks for one, and that somebody
//! who never gets it is shown out after `verification_timeout_secs`.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use tokio::sync::mpsc;

use primitive_shared::form::{self, Allowance, FormElement, FormId, FormValue};
use primitive_shared::protocol::{ClientMessage, DisconnectReason, PlayerId, ServerMessage};

/// Whether a message from somebody still at the door is read at all.
///
/// A short list, and that is the design: what is not on it cannot do
/// anything, whatever it is and whenever it was added to the protocol.
pub fn allowed_before_entry(message: &ClientMessage) -> bool {
    matches!(
        message,
        ClientMessage::FormSubmit { .. }
            | ClientMessage::FormClosed { .. }
            | ClientMessage::Pong { .. }
            | ClientMessage::Disconnect
    )
}

/// The window a player has open, as the server sent it, and the two
/// allowances that keep both sides of it from flooding the other.
///
/// The same slot for somebody at the door and somebody in the world:
/// a window is a window wherever the player is standing.
pub struct FormSlot {
    open: Option<(FormId, Vec<FormElement>)>,
    sends: Allowance,
    answers: Allowance,
    last: Instant,
    /// Answers refused so far, for the log: see `connection::answer_form`.
    pub refused: u32,
}

impl Default for FormSlot {
    fn default() -> Self {
        Self {
            open: None,
            sends: Allowance::new(form::FORMS_PER_SECOND, form::FORM_BURST),
            answers: Allowance::new(form::SUBMITS_PER_SECOND, form::SUBMIT_BURST),
            last: Instant::now(),
            refused: 0,
        }
    }
}

/// What a client sent back, once it has been checked against the window.
pub struct Answer {
    pub id: FormId,
    pub button: Option<u16>,
    pub values: Vec<FormValue>,
    /// The window it answered, for masking the passwords in it.
    pub elements: Vec<FormElement>,
}

impl FormSlot {
    fn elapsed(&mut self) -> f32 {
        let now = Instant::now();
        let dt = now.duration_since(self.last).as_secs_f32();
        self.last = now;
        dt
    }

    /// The message that opens a window, or why it may not be opened.
    pub fn open(&mut self, id: FormId, title: String, elements: Vec<FormElement>) -> Result<ServerMessage, String> {
        form::check(&id, &title, &elements).map_err(|e| e.to_string())?;
        let dt = self.elapsed();
        if !self.sends.take(dt) {
            return Err(format!(
                "more than {} windows a second for one player",
                form::FORMS_PER_SECOND
            ));
        }
        self.open = Some((id.clone(), elements.clone()));
        Ok(ServerMessage::OpenForm { id, title, elements })
    }

    /// The message that changes the open window, if it is the one named.
    pub fn update(&mut self, id: FormId, elements: Vec<FormElement>) -> Result<ServerMessage, String> {
        if self.open.as_ref().map(|(open, _)| open) != Some(&id) {
            return Err(format!("window {id:?} is not open"));
        }
        form::check(&id, "-", &elements).map_err(|e| e.to_string())?;
        let dt = self.elapsed();
        if !self.sends.take(dt) {
            return Err(format!(
                "more than {} windows a second for one player",
                form::FORMS_PER_SECOND
            ));
        }
        self.open = Some((id.clone(), elements.clone()));
        Ok(ServerMessage::UpdateForm { id, elements })
    }

    /// The message that closes the window, if it is the one open.
    pub fn close(&mut self, id: &str) -> Option<ServerMessage> {
        if self.open.as_ref().map(|(open, _)| open.as_str()) == Some(id) {
            self.open = None;
            Some(ServerMessage::CloseForm { id: id.to_string() })
        } else {
            None
        }
    }

    /// The window's id, if one is open.
    pub fn open_id(&self) -> Option<&str> {
        self.open.as_ref().map(|(id, _)| id.as_str())
    }

    /// Checks an answer against the window it claims to answer. The window
    /// stays open: the plugin closes it, opens the next one or changes it.
    pub fn answer(&mut self, id: FormId, button: Option<u16>, values: Vec<FormValue>) -> Result<Answer, String> {
        let answer = self.check_answer(id, button, values);
        if answer.is_err() {
            self.refused = self.refused.saturating_add(1);
        }
        answer
    }

    fn check_answer(&mut self, id: FormId, button: Option<u16>, values: Vec<FormValue>) -> Result<Answer, String> {
        let dt = self.elapsed();
        if !self.answers.take(dt) {
            return Err("answers are arriving faster than anybody types".into());
        }
        let Some((open, elements)) = &self.open else {
            return Err("an answer to a window that is not open".into());
        };
        if *open != id {
            return Err(format!("an answer to {id:?} while {open:?} is open"));
        }
        form::check_answer(elements, button, &values).map_err(|e| e.to_string())?;
        Ok(Answer { id, button, values, elements: elements.clone() })
    }

    /// The player closed the window. True if it was the one open.
    pub fn closed_by_player(&mut self, id: &str) -> bool {
        if self.open_id() == Some(id) {
            self.open = None;
            true
        } else {
            false
        }
    }
}

/// What the rest of the server can tell a connection waiting at the door.
#[derive(Debug)]
pub enum Word {
    /// Put this on the wire: a window, its change, its closing.
    Send(ServerMessage),
    /// Let them in.
    Verified,
    /// Show them out, with this reason.
    Refuse(DisconnectReason),
}

/// One connection at the door.
pub struct Pending {
    pub id: PlayerId,
    pub username: String,
    pub addr: SocketAddr,
    pub form: Mutex<FormSlot>,
    /// Set when the core checked this connection's password and it was
    /// right. What decides, on the way in, whether this device is handed a
    /// key: a plugin that lets somebody in on its own say-so (a list of
    /// friends, a word in chat) has not seen a password, and a device let
    /// in that way has nothing a key should remember.
    pub password_ok: AtomicBool,
    words: mpsc::UnboundedSender<Word>,
}

impl Pending {
    pub fn tell(&self, word: Word) {
        let _ = self.words.send(word);
    }
}

/// Everybody at the door.
#[derive(Default)]
pub struct Gate {
    pending: Mutex<HashMap<PlayerId, Arc<Pending>>>,
}

impl Gate {
    pub fn new() -> Self {
        Self::default()
    }

    /// Puts a connection at the door and hands back what it will be told.
    pub fn arrive(
        &self,
        id: PlayerId,
        username: String,
        addr: SocketAddr,
    ) -> (Arc<Pending>, mpsc::UnboundedReceiver<Word>) {
        let (words, heard) = mpsc::unbounded_channel();
        let pending = Arc::new(Pending {
            id,
            username,
            addr,
            form: Mutex::new(FormSlot::default()),
            password_ok: AtomicBool::new(false),
            words,
        });
        self.pending
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(id, Arc::clone(&pending));
        (pending, heard)
    }

    pub fn leave(&self, id: PlayerId) {
        self.pending.lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
    }

    pub fn get(&self, id: PlayerId) -> Option<Arc<Pending>> {
        self.pending.lock().unwrap_or_else(|e| e.into_inner()).get(&id).cloned()
    }

    /// Everybody at the door, by id and name, for a plugin's snapshot.
    pub fn names(&self) -> Vec<(PlayerId, String)> {
        let mut names: Vec<_> = self
            .pending
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .values()
            .map(|p| (p.id, p.username.clone()))
            .collect();
        names.sort();
        names
    }

    pub fn len(&self) -> usize {
        self.pending.lock().unwrap_or_else(|e| e.into_inner()).len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Marks a waiting connection's password as checked and right.
    pub fn password_was_right(&self, id: PlayerId) {
        if let Some(pending) = self.get(id) {
            pending.password_ok.store(true, Ordering::Release);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use primitive_shared::form::InputKind;

    fn login() -> Vec<FormElement> {
        vec![
            FormElement::Input {
                label: "Password".into(),
                kind: InputKind::Secret,
                value: String::new(),
                max_chars: 64,
            },
            FormElement::Button { label: "Enter".into() },
        ]
    }

    #[test]
    fn only_window_answers_and_the_keepalive_get_past_the_door() {
        assert!(allowed_before_entry(&ClientMessage::FormClosed { id: "x".into() }));
        assert!(allowed_before_entry(&ClientMessage::Pong { nonce: 1 }));
        assert!(!allowed_before_entry(&ClientMessage::Chat("hello".into())));
        assert!(!allowed_before_entry(&ClientMessage::AmIAnOperator));
        assert!(!allowed_before_entry(&ClientMessage::RequestChunks(Vec::new())));
        assert!(!allowed_before_entry(&ClientMessage::SetBlock {
            global_x: 0,
            global_y: 0,
            global_z: 0,
            block_id: 1,
        }));
    }

    #[test]
    fn an_answer_to_a_window_that_was_never_opened_is_refused() {
        let mut slot = FormSlot::default();
        assert!(slot.answer("login".into(), Some(1), vec![FormValue::Text("x".into()), FormValue::None]).is_err());
        slot.open("login".into(), "Sign in".into(), login()).unwrap();
        assert!(slot
            .answer("other".into(), Some(1), vec![FormValue::Text("x".into()), FormValue::None])
            .is_err());
        assert!(slot
            .answer("login".into(), Some(1), vec![FormValue::Text("x".into()), FormValue::None])
            .is_ok());
    }

    #[test]
    fn a_plugin_cannot_open_windows_faster_than_the_limit() {
        let mut slot = FormSlot::default();
        let opened = (0..50)
            .filter(|i| slot.open(format!("w{i}"), "t".into(), login()).is_ok())
            .count();
        assert_eq!(opened, form::FORM_BURST as usize);
    }

    #[test]
    fn answers_faster_than_anybody_types_are_dropped() {
        let mut slot = FormSlot::default();
        slot.open("login".into(), "Sign in".into(), login()).unwrap();
        let accepted = (0..50)
            .filter(|_| {
                slot.answer("login".into(), Some(1), vec![FormValue::Text("x".into()), FormValue::None])
                    .is_ok()
            })
            .count();
        assert_eq!(accepted, form::SUBMIT_BURST as usize);
    }

    #[test]
    fn closing_a_window_that_is_not_open_says_nothing() {
        let mut slot = FormSlot::default();
        assert!(slot.close("login").is_none());
        slot.open("login".into(), "Sign in".into(), login()).unwrap();
        assert!(slot.close("other").is_none());
        assert!(matches!(slot.close("login"), Some(ServerMessage::CloseForm { .. })));
    }
}

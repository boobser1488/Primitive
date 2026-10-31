//! The players: who is here, who has been, and what an operator does to
//! them -- each action a console line, its answer shown beside it.

use primitive_server::admin::{PlayerRow, SlotRow, Ticket};

use crate::source::Source;

#[derive(Default)]
pub struct PlayersPanel {
    pub rows: Vec<PlayerRow>,
    /// The name of the row picked, kept across refreshes by name.
    pub selected: Option<String>,
    pub show_offline: bool,
    /// The reason typed for a kick or a ban.
    pub reason: String,
    /// Where "Send to" goes: another player's name.
    pub send_to: String,
    /// A pack being looked at: whose, and what was in it when asked.
    pub inventory: Option<(String, Vec<SlotRow>)>,
    /// Lines sent and not yet answered.
    pending: Vec<(String, Ticket)>,
    /// The last answers, newest last.
    pub answers: Vec<String>,
}

/// Why `/op` would be refused for this player, said before the button is
/// pressed: the server's own rule (`run_command`'s `SetOperator`), that an
/// operator record is believed only for a name somebody can prove, so a
/// name with no password is refused. `None` when `/op` would go through.
pub fn why_not_op(row: &PlayerRow) -> Option<String> {
    if row.operator {
        return Some(format!("{} is an operator already", row.username));
    }
    if !row.has_password {
        return Some(format!(
            "{} has no password, and an operator without one is an operator for whoever types the name -- \
             they must choose a password first (the login plugin asks for one at the door)",
            row.username
        ));
    }
    None
}

impl PlayersPanel {
    pub fn refresh(&mut self, src: &dyn Source) {
        self.rows = src.players();
        if let Some(name) = &self.selected {
            if !self.rows.iter().any(|r| &r.username == name) {
                self.selected = None;
            }
        }
    }

    pub fn shown(&self) -> Vec<&PlayerRow> {
        self.rows.iter().filter(|r| r.online || self.show_offline).collect()
    }

    pub fn selected_row(&self) -> Option<&PlayerRow> {
        let name = self.selected.as_ref()?;
        self.rows.iter().find(|r| &r.username == name)
    }

    pub fn online_names(&self) -> Vec<String> {
        self.rows.iter().filter(|r| r.online).map(|r| r.username.clone()).collect()
    }

    pub fn all_names(&self) -> Vec<String> {
        self.rows.iter().map(|r| r.username.clone()).collect()
    }

    fn reason_or(&self, default: &str) -> String {
        let reason = self.reason.trim();
        if reason.is_empty() { default.to_string() } else { reason.to_string() }
    }

    /// The console line for an action on the selected player, or why there
    /// is none. What the buttons send, so a test reads what a click does.
    pub fn line_for(&self, action: Action) -> Result<String, String> {
        let row = self.selected_row().ok_or("nobody is selected")?;
        let name = &row.username;
        Ok(match action {
            Action::Kick => {
                if !row.online {
                    return Err(format!("{name} is not online"));
                }
                format!("/kick {name} {}", self.reason_or("kicked by an operator"))
            }
            Action::Ban => format!("/ban {name} {}", self.reason_or("banned by an operator")),
            Action::Unban => format!("/unban {name}"),
            Action::Op => {
                if let Some(why) = why_not_op(row) {
                    return Err(why);
                }
                format!("/op {name}")
            }
            Action::Deop => format!("/deop {name}"),
            Action::SendTo => {
                let other = self.send_to.trim();
                if other.is_empty() {
                    return Err("whom to send them to?".to_string());
                }
                format!("/tp {name} {other}")
            }
            Action::Bring => {
                let other = self.send_to.trim();
                if other.is_empty() {
                    return Err("whom to bring?".to_string());
                }
                format!("/tp {other} {name}")
            }
        })
    }

    /// Sends an action's line, or says why not.
    pub fn act(&mut self, action: Action, src: &dyn Source) -> Result<String, String> {
        match self.line_for(action) {
            Ok(line) => {
                self.pending.push((line.clone(), src.submit(&line)));
                Ok(line)
            }
            Err(why) => {
                self.say(why.clone());
                Err(why)
            }
        }
    }

    /// The selected player's pack, as it is now. Read-only: a copy.
    pub fn open_inventory(&mut self, src: &dyn Source) {
        if let Some(name) = self.selected.clone() {
            self.inventory = src.inventory(&name).map(|slots| (name, slots));
        }
    }

    pub fn collect_answers(&mut self) {
        let mut said = Vec::new();
        self.pending.retain(|(line, ticket)| match ticket.answer() {
            Some(answer) => {
                said.push(format!("{line} -- {}", answer.join(" ")));
                false
            }
            None => true,
        });
        for line in said {
            self.say(line);
        }
    }

    fn say(&mut self, line: String) {
        self.answers.push(line);
        if self.answers.len() > 8 {
            self.answers.remove(0);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Kick,
    Ban,
    Unban,
    Op,
    Deop,
    /// The selected player to `send_to`.
    SendTo,
    /// `send_to` to the selected player.
    Bring,
}

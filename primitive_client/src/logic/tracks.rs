//! **The prints this client has been told about**, aged here between the
//! server's messages and handed to the renderer (`engine::tracks`) freshest
//! first.
//!
//! The server stamps them and sends each with the wear it already has
//! (`primitive_shared::tracks::Print::age`); from then on they wear here by
//! the same rule (`tracks::wear_rate` under the sky the server last named),
//! so a print the server forgets at five minutes is gone here at five
//! minutes too, without a message to say so.

use std::collections::HashSet;

use primitive_shared::tracks::{strength, wear_rate, Print, LIFETIME};

/// **The most prints drawn at once.** The owner's number, and an honest one
/// for a phone: each is a quad of four vertices drawn over the ground, so
/// five hundred is two thousand vertices and one draw -- nothing next to a
/// chunk -- but it is also five hundred patches of fragments shaded twice,
/// and the frame is paid for in fragments on the phones this game is
/// measured on (CLAUDE.md, "Where the frame goes"). Past it the **oldest go
/// first**: a pale print that is about to melt is the one a player would
/// miss least, and the fresh one is the one being followed.
pub const MAX_DRAWN: usize = 500;

/// **The most prints held**, drawn or not. More than are drawn, because what
/// is drawn is chosen by distance as well as age: the prints in the chunks
/// behind the player stay in hand for when they turn round, rather than
/// waiting for the chunk to be sent again. Past it the oldest go.
pub const MAX_HELD: usize = 4096;

/// **How far from the eye a print is drawn**, in blocks. A deer's print is a
/// sixth of a block across: at sixty-four it is under a pixel, and a quad
/// that is a pixel of slightly darker snow is a quad spent on nothing.
pub const DRAW_REACH: f64 = 64.0;

/// What makes two prints the same print, for one sent twice: once as it was
/// stamped and again behind its chunk.
type Key = (i32, i32, i32, u8, u8, u8, u8, u8);

fn key(print: &Print) -> Key {
    (print.x, print.y, print.z, print.fx, print.fz, print.yaw, print.shape, print.foot)
}

#[derive(Debug, Clone, Copy)]
struct Held {
    /// The wear clock's reading the print was made at: its age is the clock
    /// less this.
    born: f64,
    print: Print,
}

#[derive(Default)]
pub struct Prints {
    held: Vec<Held>,
    keys: HashSet<Key>,
    /// Seconds of still air's wear since the session began, run faster in
    /// weather: the server's clock, kept in step by the same rule.
    wear: f64,
    /// Bumped whenever the set changes, so the geometry is rebuilt on the
    /// frame a print arrives or goes (`frame::scene`).
    generation: u64,
    /// Where the world's date line is, so a print over it is drawn on the
    /// eye's side (`NetworkHandle::wrap`).
    wrap: primitive_shared::wrap::Wrap,
}

impl Prints {
    /// Takes in a batch from the server, in a world closed at `wrap`. One
    /// already held is not taken twice.
    pub fn receive(&mut self, prints: &[Print], wrap: primitive_shared::wrap::Wrap) {
        self.wrap = wrap;
        for print in prints {
            if print.shape().is_none() || !self.keys.insert(key(print)) {
                continue;
            }
            let born = self.wear - f64::from(print.age_seconds());
            self.held.push(Held { born, print: Print { age: 0, ..*print } });
        }
        if self.held.len() > MAX_HELD {
            // Oldest first: the earliest born.
            self.held.sort_by(|a, b| b.born.total_cmp(&a.born));
            for gone in self.held.drain(MAX_HELD..) {
                self.keys.remove(&key(&gone.print));
            }
        }
        self.generation += 1;
    }

    /// Wears every print by `seconds` under `weather`, and lets the worn-out
    /// ones go.
    pub fn wear(&mut self, seconds: f32, weather: primitive_shared::weather::Weather) {
        self.wear += f64::from(seconds.max(0.0) * wear_rate(weather));
        self.expire();
    }

    /// **Moves time on for the prints alone**, by `seconds` of still air: the
    /// client's half of `Server::advance_tracks`, for a scenario that wants
    /// five minutes of melting without playing them.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn advance(&mut self, seconds: f32) {
        self.wear += f64::from(seconds.max(0.0));
        self.expire();
        self.generation += 1;
    }

    fn expire(&mut self) {
        let now = self.wear;
        let before = self.held.len();
        let keys = &mut self.keys;
        self.held.retain(|held| {
            let alive = now - held.born < f64::from(LIFETIME);
            if !alive {
                keys.remove(&key(&held.print));
            }
            alive
        });
        if self.held.len() != before {
            self.generation += 1;
        }
    }

    /// The world's date line, as the last batch was sent in.
    pub fn wrap(&self) -> primitive_shared::wrap::Wrap {
        self.wrap
    }

    /// What changes whenever the set does.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn len(&self) -> usize {
        self.held.len()
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn is_empty(&self) -> bool {
        self.held.is_empty()
    }

    /// Every print held, with its age in seconds of wear.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn all(&self) -> impl Iterator<Item = (Print, f32)> + '_ {
        self.held.iter().map(|held| (held.print, (self.wear - held.born) as f32))
    }

    /// **What is drawn**: the prints within [`DRAW_REACH`] of `eye`, at most
    /// [`MAX_DRAWN`] of them, the freshest kept when there are more -- with
    /// their ages, so the renderer can draw how plain each still is
    /// (`tracks::strength`). A print over a planet's date line is measured
    /// on the eye's side of it.
    pub fn drawn(&self, eye: (f64, f64)) -> Vec<(Print, f32)> {
        let wrap = self.wrap;
        let reach2 = DRAW_REACH * DRAW_REACH;
        let mut near: Vec<(Print, f32)> = self
            .held
            .iter()
            .filter_map(|held| {
                let (x, z) = held.print.centre();
                let x = wrap.near(x, primitive_shared::wrap::Row::of(z), eye.0);
                let (dx, dz) = (x - eye.0, z - eye.1);
                let age = (self.wear - held.born) as f32;
                (dx * dx + dz * dz <= reach2 && strength(age) > 0.0).then_some((held.print, age))
            })
            .collect();
        // The geometry keeps the first print on contested ground, even on
        // a quiet trail that has not reached the draw limit.
        near.reverse();
        near.sort_by(|a, b| a.1.total_cmp(&b.1));
        near.truncate(MAX_DRAWN);
        near
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use primitive_shared::tracks::Shape;
    use primitive_shared::weather::Weather;
    use primitive_shared::wrap::Wrap;

    fn print(i: i32, age: f32) -> Print {
        Print::at((f64::from(i % 40) + 0.5, f64::from(i / 40) + 0.5), 63, (1.0, 0.0), Shape::Cloven, 0.16, (i % 4) as u8, age)
    }

    #[test]
    fn no_more_than_five_hundred_are_drawn_and_the_oldest_are_the_ones_left_out() {
        let mut prints = Prints::default();
        let batch: Vec<Print> = (0..800).map(|i| print(i, i as f32 * 0.3)).collect();
        prints.receive(&batch, Wrap::default());
        let drawn = prints.drawn((20.0, 10.0));
        assert_eq!(drawn.len(), MAX_DRAWN);
        let oldest_drawn = drawn.iter().map(|d| d.1).fold(0.0, f32::max);
        let left_out = prints.all().filter(|(p, _)| !drawn.iter().any(|d| d.0 == *p));
        for (_, age) in left_out {
            assert!(age >= oldest_drawn, "a print aged {age} was left out for one aged {oldest_drawn}");
        }
    }

    #[test]
    fn a_print_sent_twice_is_held_once_and_carries_on_ageing_from_what_it_was_sent_with() {
        let mut prints = Prints::default();
        prints.receive(&[print(3, 100.0)], Wrap::default());
        prints.receive(&[print(3, 100.0)], Wrap::default());
        assert_eq!(prints.len(), 1);
        prints.wear(20.0, Weather::Rain);
        let (_, age) = prints.all().next().expect("held");
        assert!((age - 160.0).abs() < 0.2, "aged {age}");
        prints.wear(140.0, Weather::Clear);
        assert!(prints.is_empty(), "a print outlived five minutes");
    }
}

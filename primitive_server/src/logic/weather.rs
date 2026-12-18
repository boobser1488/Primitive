//! The sky, as a state machine.
//!
//! ## What is here and what is in `primitive_shared::weather`
//!
//! There: what weather *is* -- the three states, how heavy each one is,
//! how much daylight it leaves, how long a spell lasts. Both sides read
//! that, because the client draws the rain and the server decides what
//! it does to a fire, and a disagreement between the two is a player
//! sheltering from weather nobody else can see.
//!
//! Here: the clock. One value for the world, a countdown, and a roll
//! when it runs out.
//!
//! ## Why it is this small
//!
//! Because the alternative -- a pressure field over the map, fronts that
//! move, rain that arrives from the west -- is a simulation, and what a
//! player wants from weather is that it arrives, changes what they can
//! do, and stops. Every one of those is delivered by a countdown and a
//! coin, and none of them is delivered any better by a model of the
//! atmosphere.
//!
//! The one thing that *is* local is what falls: the same storm is rain
//! over a valley and snow over the peak above it, decided per column
//! from the temperature the world generator already computed. That is
//! the cheap half of a regional system and it is the half that shows.
//! See `weather::falls_as_snow` -- and `season::falls_as_snow`, which
//! is the same line moved by the time of year: the storm that is rain
//! over the valley in July is snow over it in January, and the valley
//! itself was never changed. The season is the other thing that is not
//! decided here: it is a function of the world's clock
//! (`season::ambient_offset_c`), not a state the sky rolls for, because
//! a season that arrived on a coin would be one nobody could prepare
//! for.

use primitive_shared::weather::{Weather, CHANCE_OF_STORM, CHANCE_OF_WEATHER, SPELL_SECONDS};

use crate::logic::rng::Rng;

/// How soon a drought's end brings its storm, in seconds at most.
const BREAKS_WITHIN_SECONDS: f32 = 90.0;

/// The world's sky.
pub struct Sky {
    weather: Weather,
    /// Seconds until this spell ends.
    remaining: f32,
    /// **What comes after it**, rolled when this spell began.
    ///
    /// The roll used to be made when a spell *ended*, which is the same
    /// odds and the same weather and meant the server could not know rain
    /// was coming until it was falling -- and fishing wants to know
    /// (`fishing::front_factor`: the fish feed in the last minutes before
    /// the rain, and jump). Rolling one spell sooner changes nothing about
    /// what the sky does: `roll` asks only what the weather is now, and it
    /// is asked of the spell the new one follows, exactly as before. What
    /// moves is the moment the coin is tossed, and so the stream a seeded
    /// sky draws from -- a seed gives a different sky than it did, and the
    /// same one every run.
    next: Weather,
    /// Set by `/weather`, and what makes it different from the same
    /// weather arriving on its own: an operator's choice is not
    /// overwritten thirty seconds later by the countdown that was
    /// already running.
    held: bool,
    /// **A drought's dry spell is over the world** (`drought::spell_active`):
    /// the sky rolls no rain while it lasts, and breaks it with a storm.
    /// Told once a tick by whoever keeps the calendar; the sky itself knows
    /// no dates, for the reason the module note gives about seasons.
    dry: bool,
    /// **A drought ended while an operator held the sky**, and its storm is
    /// owed: given when the hold is let go (`release`). Without it, a sky
    /// held through the end of a dry spell came back to an ordinary clear
    /// afternoon -- a drought that ended without the rain that greens the
    /// land, which is the thing `set_dry_spell` exists to prevent.
    storm_owed: bool,
    rng: Rng,
}

impl Default for Sky {
    fn default() -> Self {
        Self::new()
    }
}

impl Sky {
    /// A fresh sky. Clear, and clear for a while.
    ///
    /// **A world does not open in the rain**, deliberately. The first
    /// minutes of a new world are the ones where a player is learning
    /// what everything is, and a downpour teaches them the rain before
    /// it teaches them the game -- and puts out the first fire they
    /// manage to light.
    pub fn new() -> Self {
        let mut rng = Rng::from_clock();
        let first = rng.range(SPELL_SECONDS.start, SPELL_SECONDS.end);
        let mut sky = Self {
            weather: Weather::Clear,
            remaining: first,
            next: Weather::Clear,
            held: false,
            dry: false,
            storm_owed: false,
            rng,
        };
        sky.next = sky.roll_after(Weather::Clear);
        sky
    }

    /// The same, repeatable. For tests, and for anybody who wants a
    /// server whose weather is the same every run.
    pub fn seeded(seed: u64) -> Self {
        let mut sky = Self::new();
        sky.rng = Rng::seeded(seed);
        sky.remaining = sky.rng.range(SPELL_SECONDS.start, SPELL_SECONDS.end);
        sky.next = sky.roll_after(sky.weather);
        sky
    }

    pub fn weather(&self) -> Weather {
        self.weather
    }

    /// Seconds until this spell ends. Shown by `/weather` with no
    /// argument, which is the only way for an operator to find out
    /// whether the rain they are standing in is nearly over.
    pub fn remaining(&self) -> f32 {
        self.remaining
    }

    /// **What the sky does next, and in how many seconds**: `None` while an
    /// operator is holding it, because a held sky has no next spell -- it
    /// changes when somebody says so, and a forecast of it would be a guess
    /// dressed as a fact.
    ///
    /// Only fishing reads it (`fishing::Moment::coming`), and only as the
    /// fish do: nothing tells a player the weather that is coming, and the
    /// fish jumping is the whole of the forecast.
    pub fn coming(&self) -> Option<(Weather, f32)> {
        (!self.held).then_some((self.next, self.remaining.max(0.0)))
    }

    /// Is the weather being held where an operator put it?
    pub fn is_held(&self) -> bool {
        self.held
    }

    /// One tick. Returns the new weather if it changed, so the caller
    /// can broadcast -- and nothing at all the rest of the time, which
    /// is almost every tick.
    pub fn step(&mut self, dt: f32) -> Option<Weather> {
        if self.held || dt <= 0.0 {
            return None;
        }
        self.remaining -= dt;
        if self.remaining > 0.0 {
            return None;
        }
        let next = self.next;
        self.remaining = self.rng.range(SPELL_SECONDS.start, SPELL_SECONDS.end);
        // The spell after this one, from this one -- see `next`.
        self.next = self.roll_after(next);
        if next == self.weather {
            // The same weather again is not a change and must not be a
            // broadcast: two spells of rain in a row are one spell of
            // rain as far as anybody watching the sky is concerned.
            return None;
        }
        self.weather = next;
        Some(next)
    }

    /// What the sky does next.
    ///
    /// What the sky does after `now`.
    ///
    /// Weather always gives way to clear, and clear rolls for weather.
    /// That asymmetry is what keeps most of a session dry: without it,
    /// two in five spells are wet from *any* state and it rains nearly
    /// half the time.
    fn roll_after(&mut self, now: Weather) -> Weather {
        if now.is_wet() || self.dry {
            return Weather::Clear;
        }
        if !self.rng.chance(CHANCE_OF_WEATHER) {
            return Weather::Clear;
        }
        if self.rng.chance(CHANCE_OF_STORM) {
            Weather::Storm
        } else {
            Weather::Rain
        }
    }

    /// Whether a drought's dry spell is over the world, once a tick.
    ///
    /// **Starting one** takes the rain out of the forecast: whatever spell
    /// was rolled next is clear instead -- the low clouds that do not come,
    /// which is the sign a player is meant to read. A shower already falling
    /// is let finish; a drought begins after the last rain, not in it.
    ///
    /// **Ending one breaks it**: the next spell is a storm, and it comes
    /// within a minute and a half. A drought that petered out into an
    /// ordinary clear afternoon would be a drought nobody saw end, and the
    /// storm is what greens the land again (`logic::drought`).
    pub fn set_dry_spell(&mut self, dry: bool) {
        if dry == self.dry {
            return;
        }
        self.dry = dry;
        // **Held, the change to the forecast waits for the hold to go**
        // (`release`) rather than being dropped: a dry spell that began
        // under a held sky must not leave a shower queued for when it is
        // let go, and one that ended under it still owes its storm.
        if self.held {
            self.storm_owed = !dry;
            return;
        }
        self.storm_owed = false;
        self.follow_the_spell();
    }

    /// The forecast made to agree with the dry spell: no rain queued while it
    /// lasts, and the storm that breaks it once it has ended.
    fn follow_the_spell(&mut self) {
        if self.dry {
            if self.next.is_wet() {
                self.next = Weather::Clear;
            }
        } else {
            self.next = Weather::Storm;
            self.remaining = self.remaining.min(BREAKS_WITHIN_SECONDS);
        }
    }

    /// Is the sky held dry by a drought?
    pub fn is_dry_spell(&self) -> bool {
        self.dry
    }

    /// What `/weather` does.
    ///
    /// Sets the weather and **holds it**, until an operator hands it
    /// back with `release`. Anything else makes the command a suggestion:
    /// an operator who clears the sky for a screenshot and has it start
    /// raining again forty seconds later has not been given a command,
    /// they have been given a coin flip.
    pub fn set(&mut self, weather: Weather) -> bool {
        self.held = true;
        if self.weather == weather {
            return false;
        }
        self.weather = weather;
        // What follows an operator's rain is what follows rain: the rule
        // that weather gives way to clear is `roll_after`'s, and a spell
        // rolled for the sky that was there before would put rain after
        // rain the moment the hold is let go.
        self.next = self.roll_after(weather);
        true
    }

    /// Hands the sky back to the countdown.
    pub fn release(&mut self) {
        self.held = false;
        if self.remaining <= 0.0 {
            self.remaining = self.rng.range(SPELL_SECONDS.start, SPELL_SECONDS.end);
        }
        // What a drought did to the forecast while the sky was held is done
        // now: no rain queued in a dry spell, and an ended one's storm.
        let owed = std::mem::take(&mut self.storm_owed);
        if self.dry || owed {
            self.follow_the_spell();
        }
    }
}

#[cfg(test)]
#[path = "weather_tests.rs"]
mod tests;

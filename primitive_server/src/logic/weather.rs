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
mod tests {
    use super::*;

    /// Runs the sky forward, collecting every change it announces.
    fn run(sky: &mut Sky, seconds: f32) -> Vec<Weather> {
        let mut changes = Vec::new();
        let mut elapsed = 0.0;
        while elapsed < seconds {
            if let Some(next) = sky.step(1.0) {
                changes.push(next);
            }
            elapsed += 1.0;
        }
        changes
    }

    #[test]
    fn a_new_world_opens_dry() {
        // The first minutes are the ones where a player is learning what
        // everything is. A downpour teaches them the rain first.
        let sky = Sky::seeded(1);
        assert_eq!(sky.weather(), Weather::Clear);
        assert!(sky.remaining() >= SPELL_SECONDS.start);
    }

    #[test]
    fn the_weather_eventually_changes_and_eventually_stops() {
        let mut sky = Sky::seeded(20260817);
        let changes = run(&mut sky, 12.0 * 3600.0);
        assert!(!changes.is_empty(), "half a day and the sky never moved");
        assert!(
            changes.iter().any(|w| w.is_wet()),
            "half a day and it never rained"
        );
        assert!(
            changes.iter().any(|w| !w.is_wet()),
            "it started raining and never stopped"
        );
    }

    #[test]
    fn most_of_a_session_is_dry() {
        // The asymmetry in `roll` stated as the thing it is for. A world
        // that rains half the time makes the fire unbuildable and the
        // weather background noise rather than an event.
        let mut sky = Sky::seeded(7);
        let mut wet_seconds = 0.0;
        for _ in 0..(6 * 3600) {
            sky.step(1.0);
            if sky.weather().is_wet() {
                wet_seconds += 1.0;
            }
        }
        let fraction = wet_seconds / (6.0 * 3600.0);
        assert!(
            fraction < 0.45,
            "it rained {}% of six hours",
            (fraction * 100.0) as i32
        );
        assert!(fraction > 0.0, "six hours without a drop");
    }

    #[test]
    fn the_same_weather_twice_is_not_announced_twice() {
        // Two spells of clear in a row are one clear sky as far as
        // anybody watching is concerned, and a broadcast for it is a
        // message that says nothing.
        let mut sky = Sky::seeded(3);
        let changes = run(&mut sky, 6.0 * 3600.0);
        for pair in changes.windows(2) {
            assert_ne!(pair[0], pair[1], "the same weather was announced twice running");
        }
    }

    #[test]
    fn rain_gives_way_to_clear_rather_than_to_more_rain() {
        let mut sky = Sky::seeded(11);
        sky.set(Weather::Storm);
        sky.release();
        // Wind it to the end of the spell.
        while sky.step(1.0).is_none() {}
        assert_eq!(sky.weather(), Weather::Clear);
    }

    #[test]
    fn an_operator_gets_the_sky_they_asked_for_and_keeps_it() {
        // The whole point of holding it. A command that is overwritten
        // forty seconds later by a countdown that was already running is
        // not a command, it is a suggestion.
        let mut sky = Sky::seeded(99);
        assert!(sky.set(Weather::Storm));
        assert!(sky.is_held());
        run(&mut sky, 4.0 * 3600.0);
        assert_eq!(sky.weather(), Weather::Storm, "the countdown overrode the operator");

        // ...and setting the same weather again is not a change worth
        // telling anybody about.
        assert!(!sky.set(Weather::Storm));

        sky.release();
        assert!(!sky.is_held());
        let changes = run(&mut sky, 6.0 * 3600.0);
        assert!(!changes.is_empty(), "releasing it left the sky stuck");
    }

    #[test]
    fn a_zero_or_negative_tick_changes_nothing() {
        // A server that hitches, or a test that steps by nothing.
        let mut sky = Sky::seeded(5);
        let before = sky.remaining();
        assert!(sky.step(0.0).is_none());
        assert!(sky.step(-4.0).is_none());
        assert_eq!(sky.remaining(), before);
    }

    #[test]
    fn a_dry_spell_holds_the_rain_off_and_ends_in_a_storm() {
        let mut sky = Sky::seeded(31);
        sky.set_dry_spell(true);
        let changes = run(&mut sky, 12.0 * 3600.0);
        assert!(changes.iter().all(|w| !w.is_wet()), "it rained in a drought: {changes:?}");
        assert!(!sky.weather().is_wet());
        sky.set_dry_spell(false);
        assert_eq!(sky.coming().map(|(w, _)| w), Some(Weather::Storm), "the drought did not break in a storm");
        assert!(sky.coming().is_some_and(|(_, s)| s <= BREAKS_WITHIN_SECONDS));
        let changes = run(&mut sky, BREAKS_WITHIN_SECONDS + 1.0);
        assert_eq!(changes.first(), Some(&Weather::Storm));
    }

    #[test]
    fn a_drought_that_starts_or_ends_under_a_held_sky_is_kept_when_the_hold_goes() {
        // Started while held: the shower that was queued is not let fall in
        // the drought when the operator lets go.
        let mut sky = Sky::seeded(41);
        sky.set(Weather::Rain);
        // A storm in the queue, as the countdown could have left one.
        sky.next = Weather::Storm;
        sky.set_dry_spell(true);
        sky.release();
        assert_ne!(sky.coming().map(|(w, _)| w), Some(Weather::Storm), "a storm was left queued in a drought");
        assert!(sky.coming().is_some_and(|(w, _)| !w.is_wet()));

        // Ended while held: the storm that breaks it comes when the hold goes.
        let mut sky = Sky::seeded(42);
        sky.set_dry_spell(true);
        sky.set(Weather::Clear);
        sky.set_dry_spell(false);
        sky.release();
        assert_eq!(sky.coming().map(|(w, _)| w), Some(Weather::Storm), "the drought ended under a held sky and no storm came");
        assert!(sky.coming().is_some_and(|(_, s)| s <= BREAKS_WITHIN_SECONDS));
    }

    #[test]
    fn a_seeded_sky_is_the_same_sky_twice() {
        let mut a = Sky::seeded(1234);
        let mut b = Sky::seeded(1234);
        assert_eq!(run(&mut a, 3.0 * 3600.0), run(&mut b, 3.0 * 3600.0));
    }

    #[test]
    fn the_weather_that_was_coming_is_the_weather_that_comes() {
        // The forecast fishing reads is not a guess about the sky: it is
        // the sky's own next spell, and it arrives when it said it would.
        let mut sky = Sky::seeded(424242);
        for _ in 0..40 {
            let (next, in_seconds) = sky.coming().expect("a free sky knows what is next");
            // Stepped until the spell turns over, which is the countdown
            // jumping back up.
            let mut waited = 0.0;
            loop {
                let before = sky.remaining();
                sky.step(1.0);
                waited += 1.0;
                if sky.remaining() > before || waited > in_seconds + 2.0 {
                    break;
                }
            }
            assert!((waited - in_seconds).abs() <= 1.0, "the spell was due in {in_seconds} s and ended after {waited}");
            assert_eq!(sky.weather(), next, "the forecast said {next:?}");
        }
        // Rain is never forecast after rain, which is `roll_after`'s rule
        // asked one spell early.
        let mut wet = Sky::seeded(8);
        wet.set(Weather::Rain);
        wet.release();
        assert_eq!(wet.coming().map(|(w, _)| w), Some(Weather::Clear));
        // ...and an operator's sky has no forecast.
        wet.set(Weather::Storm);
        assert_eq!(wet.coming(), None);
    }
}

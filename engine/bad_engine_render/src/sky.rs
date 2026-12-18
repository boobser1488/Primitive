//! What a sky stands on, in plain numbers: the hour a networked world is at
//! (and how a client keeps it without the sun lurching), where the sun and
//! the moon are for an hour, and how a cover of cloud eases toward the
//! weather it was told.
//!
//! **This is the half of a sky that has no colour in it.** The other half
//! -- which blue, which orange, how dark a storm is, what the moon looks
//! like, the cloud deck's three tones -- is a game's look, and so is the
//! WGSL that draws it; a game keeps both and asks this module only where
//! the sun is and what the clock reads. It knows no calendar and no weather
//! type: the hour arrives as a fraction of a day, the server's sync period
//! as seconds, the moon's phase as a share of a turn, the weather as the
//! number its cover is heading for.
//!
//! Moved out of a game's `Sky` at Bad Engine step 8b-1 without a change of
//! arithmetic -- the same `f64` for the world's age, the same order of
//! operations -- so the sun stands where it stood, to the last bit, and a
//! game's golden frames are the frames they were.

use glam::Vec3;

/// How much the sun's circle leans toward the south, as the `z` of the
/// direction before it is normalised.
///
/// **A little tilt, so that faces on the north-south axis are not lit
/// perfectly evenly all day, which reads as flat.** The moon rides the same
/// circle (`moon_direction`) and the sky's stars turn about the same pole
/// (`stars::sky_frame`), so the three agree on it by reading this one
/// number rather than each holding a `0.25`.
pub const SUN_TILT: f32 = 0.25;

/// Height of the sun above the horizon at `time_of_day` (0 = midnight,
/// 0.5 = noon), -1..1: 0 exactly at the horizon, 1 directly overhead.
pub fn sun_elevation(time_of_day: f32) -> f32 {
    ((time_of_day - 0.25) * std::f32::consts::TAU).sin()
}

/// The direction the sunlight *travels* at `time_of_day` -- from the sun
/// toward the ground, which is what a shader wants for a dot product
/// against a face normal.
pub fn sun_direction(time_of_day: f32) -> Vec3 {
    let angle = (time_of_day - 0.25) * std::f32::consts::TAU;
    let to_sun = Vec3::new(angle.cos(), angle.sin(), SUN_TILT).normalize();
    -to_sun
}

/// The direction the moonlight travels, as [`sun_direction`] is for the
/// sun, with the moon `phase` of a turn behind the sun on the same circle:
/// beside it at 0 (the new moon, up by day), opposite it at 0.5 (the full
/// moon, up all night), high in the evening at a quarter and in the morning
/// at three.
pub fn moon_direction(time_of_day: f32, phase: f32) -> Vec3 {
    let angle = (time_of_day - 0.25) * std::f32::consts::TAU - phase * std::f32::consts::TAU;
    -Vec3::new(angle.cos(), angle.sin(), SUN_TILT).normalize()
}

/// One step of `current` toward `wanted` at `rate` a second, over `dt`
/// seconds, and no further than `wanted`.
///
/// **A step toward the weather rather than at it.** Weather arrives over a
/// socket as a step -- one message, and it was clear and now it is a storm
/// -- and a sky that took the step literally would go from blue to slate
/// between two frames, which no weather has ever done and which reads as
/// the renderer glitching rather than as a front coming in. Eased at a
/// twelfth a second, a clear sky takes about twelve seconds to become a
/// full storm; the game's `OVERCAST_RATE` is where that number lives.
pub fn ease_toward(current: f32, wanted: f32, rate: f32, dt: f32) -> f32 {
    let step = rate * dt.max(0.0);
    if current < wanted {
        (current + step).min(wanted)
    } else {
        (current - step).max(wanted)
    }
}

/// How far out a client has to be before a sync nobody set the clock for
/// is a jump rather than a glide.
///
/// Two hundredths of a day, which at the thirty-minute day the game this
/// was written for runs is thirty-six seconds -- far more than a hitch
/// leaves behind and far less than the difference between a menu at dusk
/// and a world at noon. Midnight needs no care of its own: the hours
/// compared are the world's age in days (`SkyClock::shown`), in which a
/// hundredth before midnight is a hundredth away, not most of a day.
pub const SNAP_BEYOND: f32 = 0.02;

/// How fast a client's clock closes a gap behind the server's, as a share
/// of the gap a second: the gap halves in about a third of a second. See
/// [`SkyClock::tick`].
pub const CATCH_UP: f32 = 2.0;

/// The server's word on the clock, as a client holds it.
struct Told {
    /// What the clock read, in days.
    days: f64,
    /// Seconds of this side's frames since it was taken.
    since: f32,
    /// How many times the server's clock had been set, when it said so;
    /// `None` until a sync off the wire has said (a welcome does not).
    jumps: Option<u32>,
}

impl Told {
    /// The world's age in days from a sync's two numbers: the day from
    /// `world_days`, the hour from `time_of_day`. The hour is the finer of
    /// the two -- `world_days` is an `f32` carrying the whole calendar, a
    /// twentieth of a second coarse a year in -- and near midnight the two
    /// can round to different days, so the day is the one nearest to
    /// both rather than `world_days`' floor.
    fn read(time_of_day: f32, world_days: f32) -> f64 {
        let hour = f64::from(time_of_day.rem_euclid(1.0));
        (f64::from(world_days) - hour).round() + hour
    }
}

/// A sync waiting for the frame's step.
struct News {
    days: f64,
    jumps: Option<u32>,
    /// Somebody set the clock: the count moved since the last word.
    set: bool,
}

/// The hour a client draws its sky at, kept in step with a server's clock.
///
/// The time of day is *server state*, not a local animation: the server
/// sends its clock now and then and the client interpolates between those
/// messages at the day length it was told. Two players standing next to
/// each other therefore see the same sunset at the same moment, which is
/// the whole point of syncing it rather than each client running its own
/// clock.
pub struct SkyClock {
    /// The hour the sky is drawn at, as the world's age in days with the
    /// hour in the fraction -- the calendar and the clock in one number, so
    /// a season and an hour cannot disagree about which day it is. `f64`
    /// because an `f32` a year into a world is a twentieth of a second
    /// coarse.
    shown: f64,
    /// 0.0 = midnight, 0.5 = noon: `shown` wrapped, kept beside it for the
    /// many readers that want only the hour.
    time_of_day: f32,
    day_length_seconds: f32,
    /// How far ahead of the server's last word the clock may run: one sync
    /// period, which the game's protocol decides.
    sync_seconds: f32,
    /// What the server last said the clock read, and how long ago by this
    /// side's frames; `None` for a clock no server has spoken to, which
    /// runs on its own. See [`tick`](Self::tick).
    told: Option<Told>,
    /// A sync read off the socket this frame and not yet taken: see
    /// [`on_server_sync`](Self::on_server_sync).
    news: Option<News>,
}

impl SkyClock {
    /// A clock at `time_of_day` (any number: its fraction is taken) with a
    /// day of `day_length_seconds`, which a server will sync every
    /// `sync_seconds`.
    pub fn new(time_of_day: f32, day_length_seconds: f32, sync_seconds: f32) -> Self {
        let hour = time_of_day.rem_euclid(1.0);
        Self {
            shown: f64::from(hour),
            time_of_day: hour,
            day_length_seconds: day_length_seconds.max(1.0),
            sync_seconds,
            told: None,
            news: None,
        }
    }

    /// 0.0 = midnight, 0.5 = noon.
    pub fn time_of_day(&self) -> f32 {
        self.time_of_day
    }

    /// The world's age in days with the hour in the fraction: the hour the
    /// sky is drawn at and the calendar it is in, which are one number here
    /// as they are on the server.
    pub fn world_days(&self) -> f32 {
        self.shown as f32
    }

    /// `world_days` at the clock's own precision, for what must land on the
    /// same frame for two players a year into a world -- a shooting star
    /// half a second long (`stars::meteor_at`) -- where an `f32` of days is a
    /// twentieth of a second coarse.
    pub fn world_days_exact(&self) -> f64 {
        self.shown
    }

    /// How many seconds a day of this clock lasts.
    pub fn day_length_seconds(&self) -> f32 {
        self.day_length_seconds
    }

    /// What the clock reads, taken at once: a session's first word, and
    /// every tool or test that wants a sky at an hour. A sync off the wire
    /// goes through [`on_server_sync`](Self::on_server_sync).
    pub fn on_time_sync(&mut self, time_of_day: f32, world_days: f32) {
        self.take(Told::read(time_of_day, world_days), None, false);
    }

    /// The clock as a handshake has it, taken at once, with how many times
    /// it had been set -- so the first `/time` after joining is known for
    /// one.
    pub fn on_welcome(&mut self, time_of_day: f32, world_days: f32, clock_jumps: u32) {
        self.take(Told::read(time_of_day, world_days), Some(clock_jumps), false);
    }

    /// A sync off the wire, with the count of times the server's clock has
    /// been set.
    ///
    /// **Kept for the frame's step, not taken here.** The socket is drained
    /// at the top of the frame, and the frame's length is the time *before*
    /// that: a sync read now is news of the end of the step
    /// [`tick`](Self::tick) is about to take. Taken first and stepped after,
    /// a frame three seconds long ran the sun three seconds past what the
    /// server had just said -- the client ahead of the server by however
    /// long its last frame was.
    pub fn on_server_sync(&mut self, time_of_day: f32, world_days: f32, jumps: u32) {
        let counted = |before: Option<u32>| before.is_some_and(|before| before != jumps);
        let set = self.news.as_ref().is_some_and(|news| news.set || counted(news.jumps))
            || counted(self.told.as_ref().and_then(|told| told.jumps));
        self.news = Some(News { days: Told::read(time_of_day, world_days), jumps: Some(jumps), set });
    }

    /// The server's word taken.
    ///
    /// **Jumped onto when somebody set the clock, or when the two are too
    /// far apart to be drift**; otherwise the clock stays where it is and
    /// [`tick`](Self::tick) closes the gap. A *large* gap is not drift -- it
    /// is a session that has just begun, or a client that was asleep -- and
    /// easing onto that is the sun visibly sliding across the sky, which a
    /// player reported once. And a `/time`, however small, is somebody
    /// putting the sun somewhere: it used to be told from drift by size
    /// alone, so a `/time` of a few minutes slid there over a second or
    /// two. The server says when its clock was set (`jumps`), and that is
    /// taken at once.
    fn take(&mut self, days: f64, jumps: Option<u32>, set: bool) {
        if self.told.is_none() {
            // The first word: until now this clock knew the hour and not
            // the day. The hour is kept and the day is the server's, the
            // one nearest -- so an hour a little before midnight against a
            // server just past it is a little behind, not most of a day.
            let hour = self.shown.rem_euclid(1.0);
            self.shown = (days - hour).round() + hour;
        }
        if set || (days - self.shown).abs() > f64::from(SNAP_BEYOND) {
            self.shown = days;
        }
        let jumps = jumps.or(self.told.as_ref().and_then(|told| told.jumps));
        self.told = Some(Told { days, since: 0.0, jumps });
        self.time_of_day = self.shown.rem_euclid(1.0) as f32;
    }

    /// The frame's step: the hour moved on by `dt` seconds of this side's
    /// frames, and then the word that came in this frame taken.
    ///
    /// A clock no server has spoken to (a menu's backdrop, a tool's
    /// picture) runs on its own at the day's pace. One a server has spoken
    /// to runs toward what the server last said plus the time since,
    /// **never further past it than one sync** (`sync_seconds`), and never
    /// backwards:
    ///
    /// * *behind* -- a hitch, a long frame, a sync that came late -- it runs
    ///   a little faster than the day until it is there ([`CATCH_UP`]): fast
    ///   enough that nobody waits on it, slow enough that a sun a few seconds
    ///   behind is not seen to leap;
    /// * *ahead* -- a server held still, stalled, or slower than its own tick
    ///   rate -- it stands until the server's word passes it.
    ///
    /// **It used to run freely and be pulled back.** The sky stepped itself
    /// by the client's frames and eased onto each sync from wherever that
    /// had got it, so the day ran on the client: a server held for twenty
    /// seconds had a client twenty seconds of sun ahead of it, and a server
    /// at half its pace had a client whose sun went forward and was drawn
    /// back every two seconds. Rejected: drawing the sky a sync behind and
    /// interpolating between the last two, as remote players are drawn. It
    /// is never ahead by construction, but it is always two seconds late --
    /// a `/time` included, unless special-cased -- and a late sync stops it
    /// all the same, which this does no worse.
    pub fn tick(&mut self, dt: f32) {
        let dt = dt.max(0.0);
        let day = f64::from(self.day_length_seconds);
        let pace = f64::from(dt) / day;
        if let Some(told) = self.told.as_mut() {
            told.since += dt;
            let reach = told.days + f64::from(told.since.min(self.sync_seconds)) / day;
            let mut next = self.shown + pace;
            if next < reach {
                next += (reach - next) * f64::from((dt * CATCH_UP).min(1.0));
            }
            self.shown = next.min(reach).max(self.shown);
        } else {
            self.shown += pace;
        }
        self.time_of_day = self.shown.rem_euclid(1.0) as f32;
        if let Some(news) = self.news.take() {
            self.take(news.days, news.jumps, news.set);
        }
    }
}

#[cfg(test)]
#[path = "sky_tests.rs"]
mod tests;
